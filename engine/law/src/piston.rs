//! Mojang 26.2 piston law (`PistonBaseBlock`, `PistonStructureResolver`,
//! `PistonMovingBlockEntity`, `PistonMath`, `MovingPistonBlock`).
//!
//! Ported from `lab/results/local-20261118-2327-1-0-port-piston-extend-retract-motion/dossier.md`.
//!
//! The settle behaviour is four parts, and this file names each of them: the edit's **candidate
//! set** (`Set`, with `MAX_PUSH_DEPTH` as its cap), the **order** it is committed in (runs along the
//! push direction, spliced where a run closes on a cell already collected), the **refusal**
//! predicate (`pushable` for one cell, `Refusal` for the set), and the **write**, whose two passes
//! are the flags `set_block_flags` holds: every pushed cell becomes a moving block now, and the
//! moving block writes what it carried back on its final tick.

pub use crate::neighbor::{update_flags as update, Direction};
use crate::{Aabb, BlockPos, Vec3};

/// `PushReaction`, in class declaration order (ordinals 0..=4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushReaction {
    Normal = 0,
    Destroy = 1,
    Block = 2,
    Ignore = 3,
    PushOnly = 4,
}

/// Block identities tested by `PistonBaseBlock.isPushable` and `PistonStructureResolver`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Other,
    Obsidian,
    CryingObsidian,
    RespawnAnchor,
    ReinforcedDeepslate,
    Piston { extended: bool },
    StickyPiston { extended: bool },
    PistonHead,
    MovingPiston,
    SlimeBlock,
    HoneyBlock,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PistonBlock {
    pub air: bool,
    pub destroy_speed: f32,
    pub has_block_entity: bool,
    pub push_reaction: PushReaction,
    pub kind: BlockKind,
}

impl PistonBlock {
    #[inline]
    pub const fn air() -> Self {
        Self { air: true, destroy_speed: 0.0, has_block_entity: false, push_reaction: PushReaction::Normal, kind: BlockKind::Other }
    }

    /// An ordinary pushable full block (stone: destroy speed 1.5).
    #[inline]
    pub const fn pushable() -> Self {
        Self { air: false, destroy_speed: 1.5, ..Self::air() }
    }
}

pub trait PistonWorld {
    fn block(&self, position: BlockPos) -> PistonBlock;
    fn min_y(&self) -> i32 {
        -64
    }
    fn max_y(&self) -> i32 {
        319
    }
    fn within_world_border(&self, _position: BlockPos) -> bool {
        true
    }
}

/// `PistonStructureResolver.MAX_PUSH_DEPTH` and `bipush 12` comparisons:
/// 12 pushed blocks succeed, 13 fail.
pub const MAX_PUSH_DEPTH: usize = if cfg!(feature = "mutant-piston-push-limit") { 11 } else { 12 };

/// Upper bound on destroyed frontier blocks per resolve (bounded by `<= 1 + 4 * MAX_PUSH_DEPTH`).
pub const MAX_DESTROY_DEPTH: usize = 64;

/// The level a cell is judged in: its floor, its ceiling, and whether the cell sits inside the
/// world border. `PistonWorld` answers the three; so does a `TriggerView`, which knows one cell
/// and nothing about a level.
#[derive(Clone, Copy)]
struct Bounds {
    min_y: i32,
    max_y: i32,
    inside_border: bool,
}

impl Bounds {
    /// A `TriggerView` carries no level, so its cell is judged in the default one.
    const DEFAULT: Self = Self { min_y: -64, max_y: 319, inside_border: true };
}

/// `PistonBaseBlock.isPushable(state, level, pos, moveDirection, destroy, pistonDirection)`.
pub fn is_pushable(
    world: &impl PistonWorld,
    position: BlockPos,
    move_direction: Direction,
    destroy: bool,
    piston_direction: Direction,
) -> bool {
    let bounds = Bounds {
        min_y: world.min_y(),
        max_y: world.max_y(),
        inside_border: world.within_world_border(position),
    };
    pushable(world.block(position), position[1], bounds, move_direction, destroy, piston_direction)
}

/// One cell's refusal: the whole predicate, so a level and a `TriggerView` ask the same question.
fn pushable(
    state: PistonBlock,
    y: i32,
    bounds: Bounds,
    move_direction: Direction,
    destroy: bool,
    piston_direction: Direction,
) -> bool {
    if y < bounds.min_y || y > bounds.max_y || !bounds.inside_border {
        return false;
    }
    if state.air {
        return true;
    }
    match state.kind {
        BlockKind::Obsidian
        | BlockKind::CryingObsidian
        | BlockKind::RespawnAnchor
        | BlockKind::ReinforcedDeepslate => return false,
        BlockKind::Piston { extended: true } | BlockKind::StickyPiston { extended: true } => {
            return false
        }
        _ => {}
    }
    if move_direction == Direction::Down && y == bounds.min_y {
        return false;
    }
    if move_direction == Direction::Up && y == bounds.max_y {
        return false;
    }
    if state.destroy_speed == -1.0 {
        return false;
    }
    match state.push_reaction {
        PushReaction::Block => false,
        PushReaction::Destroy => destroy,
        PushReaction::PushOnly => move_direction == piston_direction,
        PushReaction::Normal | PushReaction::Ignore => !state.has_block_entity,
    }
}

#[inline]
const fn is_sticky(kind: BlockKind) -> bool {
    matches!(kind, BlockKind::SlimeBlock | BlockKind::HoneyBlock)
}

#[inline]
pub const fn can_stick_to_each_other(a: BlockKind, b: BlockKind) -> bool {
    let mixed = (matches!(a, BlockKind::HoneyBlock) && matches!(b, BlockKind::SlimeBlock))
        || (matches!(a, BlockKind::SlimeBlock) && matches!(b, BlockKind::HoneyBlock));
    !mixed && (is_sticky(a) || is_sticky(b))
}

/// Why a resolve refused. The `bool` that `resolve` reports is this, worn down to one bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The set would pass `MAX_PUSH_DEPTH`.
    TooDeep,
    /// A cell in the way refuses to move: its push reaction, a block entity, a hardness of -1, an
    /// extended piston, or the level's own edge.
    Blocked,
    /// The line reached the piston that is pushing it.
    OwnBody,
}

/// The candidate set: the cells the edit pushes, in the one order the edit commits them in.
///
/// The cells are a flat buffer, and the order is a concatenation of **runs**: a run is a straight
/// segment along the push direction, nearest the piston first, and it is one sticky pull. Two
/// operations build the set — `push_run` appends a whole segment (the line a pull covers),
/// `extend` adds the frontier's next cell to the run being walked — and one bends it: `splice`,
/// for a run whose frontier closes on a cell already collected. The splice puts the closing run's
/// cells where the cell it closed on sits, which is why the order is not a sort on position: two
/// cells the same distance out can stand in different runs, and a later run can precede an
/// earlier one.
#[derive(Clone, Copy)]
struct Set {
    cells: [BlockPos; MAX_PUSH_DEPTH],
    len: u8,
}

impl Set {
    const EMPTY: Self = Self { cells: [[0; 3]; MAX_PUSH_DEPTH], len: 0 };

    #[inline]
    fn clear(&mut self) {
        self.len = 0;
    }

    #[inline]
    fn len(&self) -> usize {
        self.len as usize
    }

    #[inline]
    fn cells(&self) -> &[BlockPos] {
        &self.cells[..self.len()]
    }

    /// The frontier's next cell: it continues the run being walked.
    fn extend(&mut self, cell: BlockPos) -> Result<(), Refusal> {
        let end = self.len();
        if end >= MAX_PUSH_DEPTH {
            return Err(Refusal::TooDeep);
        }
        self.cells[end] = cell;
        self.len = (end + 1) as u8;
        Ok(())
    }

    /// `PistonStructureResolver.reorderListAtCollision`: the `added` cells just collected take
    /// their place at `seam`, where the walk closed on a cell already in the set.
    #[inline]
    fn splice(&mut self, added: usize, seam: usize) {
        let len = self.len();
        self.cells[seam..len].rotate_right(added);
    }

    /// The runs the order is made of: every maximal segment that steps one cell along `step`.
    /// Derived from the cells, never stored beside them.
    fn runs(&self, step: [i32; 3]) -> impl Iterator<Item = &[BlockPos]> {
        let cells = self.cells();
        let mut start = 0;
        std::iter::from_fn(move || {
            if start == cells.len() {
                return None;
            }
            let next = |i: usize| [cells[i][0] + step[0], cells[i][1] + step[1], cells[i][2] + step[2]];
            let mut end = start + 1;
            while end < cells.len() && cells[end] == next(end - 1) {
                end += 1;
            }
            let run = &cells[start..end];
            start = end;
            Some(run)
        })
    }
}

/// One write a resolved edit commits, in the order it must happen. `Destroy` clears the frontier
/// before anything moves into it; `Move` carries a pushed cell one step along the push direction.
/// The two write passes the block flags describe are this enum, walked backwards over the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Write {
    Destroy(BlockPos),
    Move { from: BlockPos, to: BlockPos },
}

/// Stack-allocated zero-heap `PistonStructureResolver`: the candidate set, the destroy list and
/// the refusal, decided before one cell is written.
pub struct Resolver {
    piston_pos: BlockPos,
    piston_direction: Direction,
    extending: bool,
    push_direction: Direction,
    step: [i32; 3],
    start_pos: BlockPos,
    set: Set,
    to_destroy_buf: [BlockPos; MAX_DESTROY_DEPTH],
    to_destroy_len: usize,
    refusal: Option<Refusal>,
    splices: u8,
}

impl Resolver {
    pub fn new(piston_pos: BlockPos, piston_direction: Direction, extending: bool) -> Self {
        let (push_direction, start_pos) = if extending {
            (piston_direction, piston_direction.relative_by(piston_pos, 1))
        } else {
            (
                piston_direction.opposite(),
                piston_direction.relative_by(piston_pos, 2),
            )
        };
        let step = push_direction.relative_by([0, 0, 0], 1);
        Self {
            piston_pos,
            piston_direction,
            extending,
            push_direction,
            step,
            start_pos,
            set: Set::EMPTY,
            to_destroy_buf: [[0; 3]; MAX_DESTROY_DEPTH],
            to_destroy_len: 0,
            refusal: None,
            splices: 0,
        }
    }

    #[inline]
    pub const fn push_direction(&self) -> Direction {
        self.push_direction
    }

    /// The cells to push, in the order the edit commits them: the runs of the candidate set,
    /// concatenated.
    #[inline]
    pub fn to_push(&self) -> &[BlockPos] {
        self.set.cells()
    }

    /// The runs `to_push()` is made of, nearest the piston first inside each.
    #[inline]
    pub fn runs(&self) -> impl Iterator<Item = &[BlockPos]> {
        self.set.runs(self.step)
    }

    #[inline]
    pub fn to_destroy(&self) -> &[BlockPos] {
        &self.to_destroy_buf[..self.to_destroy_len]
    }

    /// Why the last resolve refused, `None` when it did not.
    #[inline]
    pub const fn refusal(&self) -> Option<Refusal> {
        self.refusal
    }

    /// How many splices the last resolve made. One is what the seam rows were found by; two is
    /// what the `nest` rows are.
    pub const fn splices(&self) -> u8 {
        self.splices
    }

    /// The writes the edit commits, in order: the destroy list backwards, then the pushed cells
    /// backwards, each into the cell one step along `push_direction`. Two passes, one traversal —
    /// both walk the answer the other way round, so the cell nearest the piston is written last and
    /// no cell is overwritten before it has been read. The head is placed after these, by the
    /// caller, because it is the body's own cell and not part of the set.
    pub fn writes(&self) -> impl Iterator<Item = Write> + '_ {
        let step = self.step;
        let destroy = self.to_destroy().iter().rev().copied().map(Write::Destroy);
        let moves = self.to_push().iter().rev().copied().map(move |from| Write::Move {
            from,
            to: [from[0] + step[0], from[1] + step[1], from[2] + step[2]],
        });
        destroy.chain(moves)
    }

    #[inline]
    fn push_destroy(&mut self, pos: BlockPos) {
        if self.to_destroy_len < MAX_DESTROY_DEPTH {
            self.to_destroy_buf[self.to_destroy_len] = pos;
            self.to_destroy_len += 1;
        }
    }

    /// `PistonStructureResolver.resolve`
    pub fn resolve(&mut self, world: &impl PistonWorld) -> bool {
        match self.collect(world) {
            Ok(()) => true,
            Err(refusal) => {
                self.refusal = Some(refusal);
                false
            }
        }
    }

    /// The refusal predicate, in the order it is asked: the cell the edit starts on, then the
    /// set's own size, then each cell the walk meets.
    fn collect(&mut self, world: &impl PistonWorld) -> Result<(), Refusal> {
        self.set.clear();
        self.to_destroy_len = 0;
        self.refusal = None;
        self.splices = 0;
        let state = world.block(self.start_pos);
        if !is_pushable(
            world,
            self.start_pos,
            self.push_direction,
            false,
            self.piston_direction,
        ) {
            if self.extending && state.push_reaction == PushReaction::Destroy {
                self.push_destroy(self.start_pos);
                return Ok(());
            }
            return Err(Refusal::Blocked);
        }
        self.add_block_line(world, self.start_pos)?;
        let mut i = 0;
        while i < self.set.len() {
            let pos = self.set.cells[i];
            if is_sticky(world.block(pos).kind) {
                self.add_branching_blocks(world, pos)?;
            }
            i += 1;
        }
        self.check_once();
        Ok(())
    }

    /// One pull: the sticky run behind `front`, then the frontier ahead of it, then — if the
    /// frontier closes on a cell already collected — the splice.
    fn add_block_line(&mut self, world: &impl PistonWorld, front: BlockPos) -> Result<(), Refusal> {
        let mut state = world.block(front);
        if state.air {
            return Ok(());
        }
        if !is_pushable(world, front, self.push_direction, false, self.piston_direction) {
            return Ok(());
        }
        if front == self.piston_pos {
            return Ok(());
        }
        if self.set.cells().contains(&front) {
            return Ok(());
        }
        let mut line = 1usize;
        if line + self.set.len() > MAX_PUSH_DEPTH {
            return Err(Refusal::TooDeep);
        }
        let back = self.push_direction.opposite();
        while is_sticky(state.kind) {
            let behind = back.relative_by(front, line as i32);
            let previous = state;
            state = world.block(behind);
            if state.air {
                break;
            }
            if !can_stick_to_each_other(previous.kind, state.kind) {
                break;
            }
            if !is_pushable(world, behind, self.push_direction, false, back) {
                break;
            }
            if behind == self.piston_pos {
                break;
            }
            line += 1;
            if line + self.set.len() > MAX_PUSH_DEPTH {
                return Err(Refusal::TooDeep);
            }
        }
        // farthest cell behind `front` first, so the run reads nearest-first from the piston
        for offset in (0..line).rev() {
            self.set.extend(back.relative_by(front, offset as i32))?;
        }
        let mut frontier = front;
        loop {
            frontier = self.push_direction.relative_by(frontier, 1);
            if let Some(seam) = self.set.cells().iter().position(|p| *p == frontier) {
                self.splices += 1;
                self.set.splice(line, seam);
                let mut j = 0;
                while j <= seam + line {
                    let pos = self.set.cells[j];
                    if is_sticky(world.block(pos).kind) {
                        self.add_branching_blocks(world, pos)?;
                    }
                    j += 1;
                }
                return Ok(());
            }
            let frontier_state = world.block(frontier);
            if frontier_state.air {
                return Ok(());
            }
            if !is_pushable(
                world,
                frontier,
                self.push_direction,
                true,
                self.push_direction,
            ) {
                return Err(Refusal::Blocked);
            }
            if frontier == self.piston_pos {
                return Err(Refusal::OwnBody);
            }
            if frontier_state.push_reaction == PushReaction::Destroy {
                self.push_destroy(frontier);
                return Ok(());
            }
            self.set.extend(frontier)?;
        }
    }

    fn add_branching_blocks(
        &mut self,
        world: &impl PistonWorld,
        origin: BlockPos,
    ) -> Result<(), Refusal> {
        let state = world.block(origin);
        for direction in Direction::ALL {
            if direction.axis() == self.push_direction.axis() {
                continue;
            }
            let side = direction.relative_by(origin, 1);
            let side_state = world.block(side);
            if !can_stick_to_each_other(side_state.kind, state.kind) {
                continue;
            }
            self.add_block_line(world, side)?;
        }
        Ok(())
    }

    /// The set's promise to the write: a cell enters it once, so the edit never writes a cell
    /// twice.
    fn check_once(&self) {
        let cells = self.set.cells();
        debug_assert!(
            (0..cells.len()).all(|i| !cells[i + 1..].contains(&cells[i])),
            "a cell must not enter the set twice"
        );
    }
}
/// Exact `setBlock` flags at each piston call site in Mojang 26.2.
pub mod set_block_flags {
    use super::update;
    pub const EXTEND_BODY: i32 = update::MOVE_BY_PISTON | update::CLIENTS | update::NEIGHBORS; // 67
    pub const RETRACT_BODY_TO_MOVING: i32 =
        update::SKIP_BLOCK_ENTITY_SIDEEFFECTS | update::KNOWN_SHAPE | update::INVISIBLE; // 276
    pub const RETRACT_HEAD_TO_AIR: i32 =
        update::SKIP_BLOCK_ENTITY_SIDEEFFECTS | update::KNOWN_SHAPE | update::INVISIBLE; // 276
    /// `triggerEvent`'s head removal is not `moveBlocks`' clear: it is `Level.removeBlock(pos, false)`,
    /// which is `setBlock(..., NEIGHBORS | CLIENTS)`, so the cell it empties tells its neighbours —
    /// the sand a head was holding up takes its fall schedule from here (`up_under_sand`).
    pub const REMOVE_HEAD: i32 = update::NEIGHBORS | update::CLIENTS; // 3
    pub const DESTROYED_TO_AIR: i32 = update::KNOWN_SHAPE | update::CLIENTS; // 18
    pub const PUSHED_TO_MOVING: i32 =
        update::SKIP_BLOCK_ENTITY_SIDEEFFECTS | update::MOVE_BY_PISTON | update::INVISIBLE; // 324
    pub const LEFTOVER_TO_AIR: i32 =
        update::MOVE_BY_PISTON | update::KNOWN_SHAPE | update::CLIENTS; // 82
    pub const FINAL_RESTORE: i32 = update::MOVE_BY_PISTON | update::CLIENTS | update::NEIGHBORS; // 67
    pub const FINAL_RESTORE_ORPHAN: i32 = update::SKIP_BLOCK_ENTITY_SIDEEFFECTS
        | update::MOVE_BY_PISTON
        | update::KNOWN_SHAPE
        | update::INVISIBLE; // 340
    pub const EVENT_CANCEL: i32 = update::CLIENTS; // 2
}

pub mod trigger {
    pub const EXTEND: i32 = 0;
    pub const CONTRACT: i32 = 1;
    pub const DROP: i32 = 2;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriggerView {
    pub neighbor_signal: bool,
    pub front_moving_piston: bool,
    pub front2_moving_piston_extending_same_direction: bool,
    pub front2_block: PistonBlock,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TriggerAction {
    MoveBlocks { extending: bool },
    SetBlock { flags: i32 },
    StickyPull,
    RemoveHead,
    FinalTick { position: BlockPos },
}

/// Inline zero-alloc sequence of `TriggerAction`s returned by `trigger_event`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriggerActions {
    items: [TriggerAction; 4],
    len: u8,
}

impl TriggerActions {
    const EMPTY: Self = Self { items: [TriggerAction::RemoveHead; 4], len: 0 };

    /// The one action an event answers with when nothing about it is in doubt.
    const fn single(action: TriggerAction) -> Self {
        Self { items: [action; 4], len: 1 }
    }

    #[inline]
    pub fn as_slice(&self) -> &[TriggerAction] {
        &self.items[..self.len as usize]
    }

    #[inline]
    fn push(&mut self, action: TriggerAction) {
        let i = self.len as usize;
        self.items[i] = action;
        self.len += 1;
    }
}

/// Server-side `PistonBaseBlock.triggerEvent`.
pub fn trigger_event(
    sticky: bool,
    facing: Direction,
    piston_pos: BlockPos,
    event: i32,
    view: TriggerView,
) -> Option<TriggerActions> {
    if view.neighbor_signal {
        if event == trigger::CONTRACT || event == trigger::DROP {
            return Some(TriggerActions::single(TriggerAction::SetBlock { flags: set_block_flags::EVENT_CANCEL }));
        }
    } else if event == trigger::EXTEND {
        return None;
    }
    let mut actions = TriggerActions::EMPTY;
    match event {
        trigger::EXTEND => {
            actions.push(TriggerAction::MoveBlocks { extending: true });
            actions.push(TriggerAction::SetBlock {
                flags: set_block_flags::EXTEND_BODY,
            });
            Some(actions)
        }
        trigger::CONTRACT | trigger::DROP => {
            let head = facing.relative_by(piston_pos, 1);
            if view.front_moving_piston {
                actions.push(TriggerAction::FinalTick { position: head });
            }
            actions.push(TriggerAction::SetBlock {
                flags: set_block_flags::RETRACT_BODY_TO_MOVING,
            });
            if sticky {
                let front2 = facing.relative_by(head, 1);
                if view.front2_moving_piston_extending_same_direction {
                    actions.push(TriggerAction::FinalTick { position: front2 });
                } else if event == trigger::CONTRACT
                    && !view.front2_block.air
                    && pushable(view.front2_block, front2[1], Bounds::DEFAULT, facing.opposite(), false, facing)
                    && (view.front2_block.push_reaction == PushReaction::Normal
                        || matches!(
                            view.front2_block.kind,
                            BlockKind::Piston { .. } | BlockKind::StickyPiston { .. }
                        ))
                {
                    actions.push(TriggerAction::StickyPull);
                } else {
                    actions.push(TriggerAction::RemoveHead);
                }
            } else {
                actions.push(TriggerAction::RemoveHead);
            }
            Some(actions)
        }
        _ => None,
    }
}

pub const TICKS_TO_EXTEND: i32 = 2;
pub const PUSH_OFFSET: f64 = crate::shapes::ENTITY_PUSH_PADDING;
pub const TICK_MOVEMENT: f64 = 0.51;
pub const PROGRESS_STEP: f32 = 0.5;
pub const STUCK_BOX_HEIGHT: f64 = 1.500001;

#[inline]
pub const fn extended_progress(extending: bool, progress: f32) -> f32 {
    if extending {
        progress - 1.0
    } else {
        1.0 - progress
    }
}

#[inline]
pub const fn movement_direction(extending: bool, direction: Direction) -> Direction {
    if extending {
        direction
    } else {
        direction.opposite()
    }
}

#[inline]
pub fn movement_area(box_: Aabb, direction: Direction, distance: f64) -> Aabb {
    box_.expand_axis(direction.axis(), distance * direction.axis_step() as f64)
}

#[inline]
pub fn get_movement(area: Aabb, direction: Direction, entity: Aabb) -> f64 {
    let axis = direction.axis();
    if direction.axis_step() > 0 {
        area.max.get(axis) - entity.min.get(axis)
    } else {
        entity.max.get(axis) - area.min.get(axis)
    }
}

#[inline]
pub fn box_at(
    position: BlockPos,
    box_: Aabb,
    extending: bool,
    direction: Direction,
    progress: f32,
) -> Aabb {
    let offset = extended_progress(extending, progress) as f64;
    box_.moved(Vec3::block_corner(position).plus(direction.vector(offset)))
}

#[derive(Clone, Copy, Debug)]
pub struct PistonEntity {
    pub aabb: Aabb,
    pub position: Vec3,
    pub delta_movement: Vec3,
    pub push_reaction: PushReaction,
    pub on_ground: bool,
    pub server_player: bool,
    pub supported_by_block: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    pub entity: usize,
    pub direction: Direction,
    pub distance: f64,
    pub velocity_snap: Option<Vec3>,
}

pub(crate) struct Stroke {
    pub position: BlockPos,
    pub direction: Direction,
    pub extending: bool,
    pub progress: f32,
    pub distance: f64,
}

impl Stroke {
    pub fn movement(&self) -> Direction {
        movement_direction(self.extending, self.direction)
    }

    pub fn bounds(&self, local: Aabb) -> Aabb {
        box_at(self.position, local, self.extending, self.direction, self.progress)
    }

    pub fn swept(&self, bounds: Aabb) -> Aabb {
        movement_area(bounds, self.movement(), self.distance)
    }

    pub fn push(
        &self,
        index: usize,
        entity: &mut PistonEntity,
        areas: impl IntoIterator<Item = Aabb>,
        slime: bool,
        source: bool,
        out: &mut Vec<Push>,
    ) {
        if entity.push_reaction == PushReaction::Ignore || (slime && entity.server_player) {
            return;
        }
        let movement = self.movement();
        let velocity_snap = slime.then(|| {
            entity.delta_movement = entity.delta_movement.with(movement.axis(), movement.axis_step() as f64);
            entity.delta_movement
        });
        let mut overlap: f64 = 0.0;
        for area in areas {
            if entity.aabb.intersects(area) {
                overlap = overlap.max(get_movement(area, movement, entity.aabb));
                if overlap >= self.distance {
                    break;
                }
            }
        }
        if overlap <= 0.0 && velocity_snap.is_none() {
            return;
        }
        let distance = if overlap <= 0.0 { 0.0 } else { overlap.min(self.distance) + PUSH_OFFSET };
        out.push(Push { entity: index, direction: movement, distance, velocity_snap });
        if overlap > 0.0 && !self.extending && source {
            if let Some(distance) = fix_entity_within_piston_base(self.position, &entity.aabb, movement, self.distance) {
                out.push(Push { entity: index, direction: movement.opposite(), distance, velocity_snap: None });
            }
        }
    }
}

/// The pushes one moving block hands back for the entities it sweeps, in entity order.
pub fn move_collided_entities(
    position: BlockPos,
    boxes: &[Aabb],
    entities: &mut [PistonEntity],
    extending: bool,
    direction: Direction,
    is_source_piston: bool,
    old_progress: f32,
    new_progress: f32,
    slime_moved_state: bool,
) -> Vec<Push> {
    let mut out = Vec::new();
    if boxes.is_empty() {
        return out;
    }
    let stroke = Stroke { position, direction, extending, progress: old_progress, distance: (new_progress - old_progress) as f64 };
    for (index, entity) in entities.iter_mut().enumerate() {
        let areas = boxes.iter().map(|&local| stroke.swept(stroke.bounds(local)));
        stroke.push(index, entity, areas, slime_moved_state, is_source_piston, &mut out);
    }
    out
}

pub fn fix_entity_within_piston_base(
    position: BlockPos,
    entity_aabb: &Aabb,
    movement: Direction,
    delta: f64,
) -> Option<f64> {
    let base = Aabb::UNIT.moved(Vec3::block_corner(position));
    if !entity_aabb.intersects(base) {
        return None;
    }
    let back = movement.opposite();
    let intersection = entity_aabb.overlap(base);
    let to_face = get_movement(base, back, *entity_aabb) + PUSH_OFFSET;
    let through = get_movement(base, back, intersection) + PUSH_OFFSET;
    if (to_face - through).abs() < PUSH_OFFSET {
        Some(to_face.min(delta) + PUSH_OFFSET)
    } else {
        None
    }
}

#[inline]
pub fn stuck_entity(
    honey_moved_state: bool,
    horizontal: bool,
    stuck_box: Aabb,
    entity: &PistonEntity,
) -> bool {
    if !honey_moved_state || !horizontal {
        return false;
    }
    entity.push_reaction == PushReaction::Normal
        && entity.on_ground
        && (entity.supported_by_block
            || (entity.position.x >= stuck_box.min.x
                && entity.position.x <= stuck_box.max.x
                && entity.position.z >= stuck_box.min.z
                && entity.position.z <= stuck_box.max.z))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovingPiston {
    pub direction: Direction,
    pub extending: bool,
    pub is_source_piston: bool,
    pub progress: f32,
    pub progress_o: f32,
    pub death_ticks: i32,
}

impl MovingPiston {
    pub const fn new(direction: Direction, extending: bool, is_source_piston: bool) -> Self {
        Self { direction, extending, is_source_piston, progress: 0.0, progress_o: 0.0, death_ticks: 0 }
    }

    #[inline]
    pub fn next_progress(&self) -> f32 {
        crate::basis::clock::Crossing { step: PROGRESS_STEP, at: 1.0, land: 1.0 }.next(self.progress).0.min(1.0)
    }

    pub fn advance(&mut self, client_side: bool) -> bool {
        self.progress_o = self.progress;
        if self.progress_o >= 1.0 {
            if client_side && self.death_ticks < 5 {
                self.death_ticks += 1;
                return false;
            }
            return true;
        }
        self.progress = self.next_progress();
        false
    }
}

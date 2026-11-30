//! The world's edits and the unified Mojang 26.2 world-tick simulator.
//!
//! Wires the standalone ported 26.2 subsystems together without duplicating their rules:
//! - [`WorldDelta`] holds each edited cell's canonical state over any immutable `&'a W: World`,
//!   journaled so edits undo and certificates their footprint meets can be found.
//! - [`SimWorld`] executes [`SERVER_TICK_PHASES`] (`ticks::LevelTicks`, `fluid`, `neighbor`,
//!   `piston`, `falling`, `entity_contact`, `boat`, `pearl`, `place`, `mining`, `interact`,
//!   `world_hooks`, `explosion`, `combat`) against the cells' canonical states.
//! - [`SimWorld`] holds its own **calendar** ([`crate::certificate::Wheel`]): one entry per turn a
//!   cell owes ([`CellTurn`]), in the jar's two columns — the cells' turns and the fluid's. The tick
//!   reads one column per phase and nothing else, so the world's per-tick cost follows its phases
//!   and never its machines: an undisturbed world wakes nothing (`Wheel::wakes`), materialises only
//!   what came due (`Wheel::looked`), and a player's edit reaches exactly the entries that named the
//!   cell ([`SimWorld::player_edit`]).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use crate::boat::{self, BoatBody, Controls as BoatControls};
use crate::entity_contact::{ContactEntity, ContactKind, SpatialCrowdIndex, TeamCollisionRule};
use crate::falling::{self, AnvilStage, LandingContext, LandingOutcome};
use crate::fluid::{
    self, FlowKind, FluidCell, LavaContact, SpreadWrite, TargetBlock, TargetCell,
};
use crate::footprint::Footprint;
use crate::interact::{
    self, BlockHitResult, BlockId, DoorHalf,
    RedstoneEvent,
};
use crate::neighbor::{
    self, Direction, DrainStats, NeighborQueue, UpdateEvent,
    UpdateOrDestroyAction, UPDATE_SHAPE_ORDER, update_flags,
};
use crate::pearl::{
    self, PearlEntityTarget, PearlState,
};
use crate::piston::{
    self, BlockKind as PistonBlockKind, MovingPiston, PistonBlock, PistonEntity, PistonWorld,
    Push, PushReaction, Resolver, TriggerAction, set_block_flags, trigger as piston_trigger,
};
use crate::place;
use crate::portal::DimensionHeightBounds;
use crate::basis::cell::{DIRECTION, StateId};
use crate::basis::sweep::shapes as collide_with_shapes;
use crate::certificate::{
    Certificate, Class, Crossing, Dep, Deps, Edit, Evidence, Form, Generator, Kind, Local, Seat,
    Table, Wheel,
};
use crate::ticks::{MAX_TICKS_PER_TICK, SubTickCounter, TickPriority};
use crate::world::block_pos;
use crate::world_hooks::{
    self, BucketContent, BucketSound, BucketStack, BucketUseResult, CellEvent,
    ButtonUseResult, SensorInput, TriggerEntity,
    WATER_TICK_DELAY,
};
use crate::{
    Aabb, Block, BlockPos, CollisionContext, FluidKind, Inside, Vec3, VoxelShape, World,
};
// ============================================================================
// 2. WorldDelta<'a, W: World>: canonical states over a read-only world, journaled
// ============================================================================

/// The edits over a read-only world: each edited cell's canonical state, kept in the law's z, y,
/// x order, and a journal of what each edit replaced, so any run of edits undoes. The hooks the
/// edited cells bring (a collision leaving its cell, a fluid, an inside effect) are counted, so
/// undoing the last one gives the base's certificate back.
pub struct WorldDelta<'a, W: World> {
    base: &'a W,
    cells: BTreeMap<(i32, i32, i32), StateId>,
    journal: Vec<(BlockPos, Option<StateId>, Option<(BlockPos, BlockPos)>)>,
    bounds: Option<(BlockPos, BlockPos)>,
    hooks: [u32; 3],
}

#[inline]
fn zyx(p: BlockPos) -> (i32, i32, i32) {
    (p[2], p[1], p[0])
}

impl<'a, W: World> WorldDelta<'a, W> {
    pub fn new(base: &'a W) -> Self {
        Self { base, cells: BTreeMap::new(), journal: Vec::new(), bounds: None, hooks: [0; 3] }
    }

    #[inline]
    pub fn base(&self) -> &'a W {
        self.base
    }

    /// Edits the cell at `pos` to `state`.
    pub fn set(&mut self, pos: BlockPos, state: StateId) {
        let prev_bounds = self.bounds;
        let (lo, hi) = self.bounds.get_or_insert((pos, pos));
        for a in 0..3 {
            lo[a] = lo[a].min(pos[a]);
            hi[a] = hi[a].max(pos[a]);
        }
        let before = self.cells.insert(zyx(pos), state);
        self.count(before, Some(state));
        self.journal.push((pos, before, prev_bounds));
    }

    fn count(&mut self, gone: Option<StateId>, come: Option<StateId>) {
        let hooks = |s: Option<StateId>| s.map_or([false; 3], |s| {
            let (b, fluid) = (s.model_block(), s.model_block().fluid.kind != FluidKind::Empty);
            [!b.collision_within_cell(), fluid, fluid || b.inside != Inside::None || b.stuck_multiplier.is_some()]
        });
        for ((n, g), c) in self.hooks.iter_mut().zip(hooks(gone)).zip(hooks(come)) {
            *n = *n + c as u32 - g as u32;
        }
    }

    /// A mark to undo to.
    pub fn checkpoint(&self) -> usize {
        self.journal.len()
    }

    /// Undoes every edit since `mark`, the last first.
    pub fn rollback(&mut self, mark: usize) {
        while self.journal.len() > mark {
            let (pos, before, prev_bounds) = self.journal.pop().expect("an edit");
            let after = match before {
                Some(s) => self.cells.insert(zyx(pos), s),
                None => self.cells.remove(&zyx(pos)),
            };
            self.count(after, before);
            self.bounds = prev_bounds;
        }
    }

    /// The cells edited since `mark`, in edit order.
    pub fn edited_since(&self, mark: usize) -> impl Iterator<Item = BlockPos> + '_ {
        self.journal[mark..].iter().map(|e| e.0)
    }

    /// Whether an edit since `mark` touches what `footprint` read or swept.
    pub fn invalidates(&self, mark: usize, footprint: &Footprint) -> bool {
        self.edited_since(mark).any(|p| footprint.contains(p))
    }

    /// The box of edited cells a collision query over `bounds` within `lo..=hi` can meet.
    fn edited_cell_bounds(&self, bounds: Aabb, lo: BlockPos, hi: BlockPos) -> Option<(BlockPos, BlockPos)> {
        let (mut min, mut max) = self.bounds?;
        let (tight_lo, tight_hi) = (block_pos(bounds.min), block_pos(bounds.max));
        for a in 0..3 {
            if self.hooks[0] == 0 {
                min[a] = min[a].max(tight_lo[a]);
                max[a] = max[a].min(tight_hi[a]);
            }
            min[a] = min[a].max(lo[a]);
            max[a] = max[a].min(hi[a]);
        }
        (0..3).all(|a| min[a] <= max[a]).then_some((min, max))
    }
}

impl<W: World> World for WorldDelta<'_, W> {
    #[inline]
    fn block(&self, p: BlockPos) -> &Block {
        self.cells.get(&zyx(p)).map_or_else(|| self.base.block(p), |s| s.block_at(p))
    }
    #[inline]
    fn state_id(&self, p: BlockPos) -> Option<StateId> {
        self.cells.get(&zyx(p)).copied().or_else(|| self.base.state_id(p))
    }
    fn uniform(&self, lo: BlockPos, hi: BlockPos) -> Option<&Block> {
        let edited = self.bounds.is_some_and(|(a, b)| (0..3).all(|i| a[i] <= hi[i] && b[i] >= lo[i]));
        if edited { None } else { self.base.uniform(lo, hi) }
    }
    fn raw_fluid_block(&self, p: BlockPos) -> Option<&Block> {
        match self.cells.get(&zyx(p)) {
            Some(s) => self.base.loaded(p).then(|| s.block_at(p)),
            None => self.base.raw_fluid_block(p),
        }
    }
    fn has_fluid(&self) -> bool { self.hooks[1] > 0 || self.base.has_fluid() }
    fn has_inside_effects(&self) -> bool { self.hooks[2] > 0 || self.base.has_inside_effects() }
    fn has_fluid_in(&self, lo: BlockPos, hi: BlockPos) -> bool {
        self.hooks[1] > 0 || self.base.has_fluid_in(lo, hi)
    }
    fn has_inside_effects_in(&self, lo: BlockPos, hi: BlockPos) -> bool {
        self.hooks[2] > 0 || self.base.has_inside_effects_in(lo, hi)
    }
    fn loaded(&self, p: BlockPos) -> bool { self.base.loaded(p) }
    fn min_y(&self) -> i32 { self.base.min_y() }
    fn fast_lava(&self) -> bool { self.base.fast_lava() }
    fn difficulty(&self) -> u8 { self.base.difficulty() }
    fn natural_regeneration(&self) -> bool { self.base.natural_regeneration() }
    fn extra_collisions(&self, b: Aabb, c: CollisionContext) -> Vec<VoxelShape> { self.base.extra_collisions(b, c) }
    fn visit_extra_collisions(&self, b: Aabb, c: CollisionContext, v: impl FnMut(crate::shapes::ShapeView<'_>) -> bool) -> bool {
        self.base.visit_extra_collisions(b, c, v)
    }

    fn collision_cell_bounds(&self, bounds: Aabb, lo: BlockPos, hi: BlockPos) -> Option<(BlockPos, BlockPos)> {
        match (self.base.collision_cell_bounds(bounds, lo, hi), self.edited_cell_bounds(bounds, lo, hi)) {
            (None, None) => None,
            (Some(b), None) | (None, Some(b)) => Some(b),
            (Some((mut alo, mut ahi)), Some((blo, bhi))) => {
                for a in 0..3 {
                    alo[a] = alo[a].min(blo[a]);
                    ahi[a] = ahi[a].max(bhi[a]);
                }
                Some((alo, ahi))
            }
        }
    }

    /// The base's visits with the edited cells that may collide merged in, in z, y, x order.
    fn visit_collision_cells(&self, bounds: Aabb, lo: BlockPos, hi: BlockPos, mut visit: impl FnMut(BlockPos) -> bool) -> bool {
        let Some((a, b)) = self.edited_cell_bounds(bounds, lo, hi) else {
            return self.base.visit_collision_cells(bounds, lo, hi, visit);
        };
        let mut edits = self.cells.range(zyx(a)..=zyx(b)).map(|(&(z, y, x), &s)| ([x, y, z], s))
            .filter(|&(p, s)| (0..3).all(|i| p[i] >= a[i] && p[i] <= b[i]) && !s.block_at(p).never_collides())
            .map(|(p, _)| p).peekable();
        if edits.peek().is_none() {
            return self.base.visit_collision_cells(bounds, lo, hi, visit);
        }
        let mut stopped = false;
        let finished = self.base.visit_collision_cells(bounds, lo, hi, |p| {
            while let Some(&e) = edits.peek().filter(|&&e| zyx(e) <= zyx(p)) {
                edits.next();
                if zyx(e) < zyx(p) && !visit(e) {
                    stopped = true;
                    return false;
                }
            }
            stopped = !visit(p);
            !stopped
        });
        finished && !stopped && edits.all(&mut visit)
    }
}


// ============================================================================
// 3. The cell (`basis::cell`): a block id, the family's state, the table's rows
// ============================================================================

pub use crate::basis::cell::{CellState, FallingKind, Rules as CellProps, SurviveRule, WorldMut};

// ============================================================================
// 4. Tick keys, BlockEvents, MovingPistons, and Entity states
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockTickKind {
    FallingBlock,
    Button,
    PressurePlate,
    TripwireWire,
    TripwireHook,
    Scaffolding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FluidTickKind {
    Water,
    Lava,
}

impl From<FlowKind> for FluidTickKind {
    fn from(k: FlowKind) -> Self {
        match k {
            FlowKind::Water => Self::Water,
            FlowKind::Lava { .. } => Self::Lava,
        }
    }
}

/// The world's machines: the two kinds of turn a cell can owe the world. One enum, because the
/// calendar's locator is keyed by `(machine, cell)` and a machine's column is a function of it.
///
/// This is not a Mojang class and is not named after one: a machine is "a cell will do something at
/// `t`", and the jar's `blockTicks` and `fluidTicks` are that one machine drained in two phases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Machine {
    Block(BlockTickKind),
    Fluid(FluidTickKind),
}

impl Machine {
    /// The column it sits in. `ServerLevel.tick` drains every block tick before it drains a fluid
    /// tick, so the two queues are two columns and the calendar's drain order is that order.
    #[inline]
    pub const fn class(self) -> Class {
        match self {
            Machine::Block(_) => Class::Cell,
            Machine::Fluid(_) => Class::Fluid,
        }
    }

    /// The event's [`Kind`] in the key's last slot. One cell can owe two machines on one tick — a
    /// waterlogged cell owes its block turn and its fluid turn — and those are two events.
    ///
    /// The integers are written down here, not read off an enum's discriminant: a variant added or
    /// moved must not silently move a key's fourth slot, so the match is total and adding a machine
    /// is a compile error at this line.
    #[inline]
    pub const fn kind(self) -> i64 {
        match self {
            Machine::Block(BlockTickKind::FallingBlock) => 0,
            Machine::Block(BlockTickKind::Button) => 1,
            Machine::Block(BlockTickKind::PressurePlate) => 2,
            Machine::Block(BlockTickKind::TripwireWire) => 3,
            Machine::Block(BlockTickKind::TripwireHook) => 4,
            Machine::Block(BlockTickKind::Scaffolding) => 5,
            Machine::Fluid(FluidTickKind::Water) => 8,
            Machine::Fluid(FluidTickKind::Lava) => 9,
        }
    }
}

/// What a turn carries into the tick that runs it: which cell, and which machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellCause {
    pub pos: BlockPos,
    pub machine: Machine,
}

impl Kind for CellCause {
    /// A turn's kind is its machine's: two turns of one cell on one tick differ by what they do.
    #[inline]
    fn kind(&self) -> i64 {
        self.machine.kind()
    }
}

/// A machine's own facts: the cell, the machine, and the tick the turn is owed. The calendar's entry
/// is the *derivation* of these, so the schedule is held once and the claim is rebuilt from it —
/// which is the shape [`Certificate::derive`] exists for, and what an edit's wake re-runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellTurn {
    pub pos: BlockPos,
    pub machine: Machine,
    pub at: u64,
    pub priority: TickPriority,
    pub order: i64,
}

impl CellTurn {
    /// The cell's own seat: the column its machine names, the jar's priority, its sub-tick order in
    /// the key's tie slot, this generator as owner. No row: a scheduled tick has no witness table,
    /// and `Table::Unwitnessed` exists so that the entry without one can be found rather than hidden
    /// — this lane's witness is the test that drives the world's own tick.
    fn seat(&self) -> Seat {
        Seat {
            class: self.machine.class(),
            priority: self.priority,
            id: self.order,
            owner: Generator::Cell,
            evidence: Evidence { table: Table::Unwitnessed, row: 0 },
            local: Local::ROOT,
        }
    }
}

/// One turn as an entry on the world's calendar: a crossing list of one, and the cell it names. A
/// machine that repeats on a fixed period is [`Certificate::gait`] instead; no machine in this world
/// is one yet, because every turn here is decided at the previous turn, which is the jar's own rule.
fn cell_calendar(t: &CellTurn) -> Certificate<CellCause, CellTurn> {
    Certificate::new(
        t.seat(),
        Box::new([Crossing { at: t.at, cause: CellCause { pos: t.pos, machine: t.machine } }]),
        Deps::of(&[Dep::Cell(t.pos)]),
        u64::MAX,
        cell_calendar,
    )
}

/// The facts behind a placed entry: the whole of what an edit's wake needs to re-derive the claim.
/// `None` for an entry that owes nothing, which has no claim left to re-derive.
fn turn_of(entry: &Certificate<CellCause, CellTurn>) -> Option<CellTurn> {
    let (at, cause) = match entry.form() {
        Form::Crossings(list) => {
            let first = list.first()?;
            (first.at, first.cause)
        }
        Form::Gait { first, cause, .. } => (*first, *cause),
        Form::Settled => return None,
    };
    let seat = entry.seat();
    Some(CellTurn { pos: cause.pos, machine: cause.machine, at, priority: seat.priority, order: seat.id })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockEvent {
    pub pos: BlockPos,
    pub block_id: BlockId,
    pub event_id: i32,
    pub param: i32,
}

#[derive(Clone, Debug)]
pub struct MovingPistonEntry {
    pub pos: BlockPos,
    pub moving: MovingPiston,
    pub carried: StateId,
    pub last_ticked: i64,
}

#[derive(Clone, Debug)]
pub struct FallingEntity {
    pub pos: Vec3,
    pub vel: Vec3,
    pub time: i32,
    pub fall_distance: f64,
    pub on_ground: bool,
    pub cell: StateId,
    pub drop_item: bool,
    pub cancel_drop: bool,
    pub hurt_entities: bool,
    pub fall_damage_per_distance: f32,
    pub fall_damage_max: i32,
    pub removed: bool,
}

impl FallingEntity {
    pub fn aabb(&self) -> Aabb {
        let half = (0.98f32 * 0.5f32) as f64;
        let h = 0.98f32 as f64;
        Aabb::new(
            self.pos.x - half,
            self.pos.y,
            self.pos.z - half,
            self.pos.x + half,
            self.pos.y + h,
            self.pos.z + half,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SimBoat {
    pub body: BoatBody,
    pub controls: BoatControls,
    pub player_controlling: bool,
    pub apply_controls: bool,
    pub server_side: bool,
    pub removed: bool,
}

impl Default for SimBoat {
    fn default() -> Self {
        Self {
            body: BoatBody::default(),
            controls: BoatControls::default(),
            player_controlling: false,
            apply_controls: false,
            server_side: true,
            removed: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SimPearl {
    pub state: PearlState,
    pub owner_idx: Option<usize>,
    pub removed: bool,
}

#[derive(Clone, Debug)]
pub struct SimLivingEntity {
    pub position: Vec3,
    pub velocity: Vec3,
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub alive: bool,
    pub spectator: bool,
    pub creative_flying: bool,
    pub flying_ability: bool,
    pub no_physics: bool,
    pub is_player: bool,
    pub is_server_player: bool,
    pub pushable: bool,
    pub on_climbable: bool,
    pub sleeping: bool,
    pub is_passenger: bool,
    pub push_reaction: PushReaction,
    pub team_id: Option<u32>,
    pub team_rule: TeamCollisionRule,
    pub health: f32,
    pub fall_distance: f64,
    pub knockback_resistance: f64,
    pub explosion_knockback_resistance: f64,
    pub supported_by_block: Option<BlockPos>,
    pub apply_gravity: bool,
}

impl Default for SimLivingEntity {
    fn default() -> Self {
        Self {
            position: Vec3::default(),
            velocity: Vec3::default(),
            width: 0.6,
            height: 1.8,
            eye_height: 1.62,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
            alive: true,
            spectator: false,
            creative_flying: false,
            flying_ability: false,
            no_physics: false,
            is_player: false,
            is_server_player: false,
            pushable: true,
            on_climbable: false,
            sleeping: false,
            is_passenger: false,
            push_reaction: PushReaction::Normal,
            team_id: None,
            team_rule: TeamCollisionRule::Always,
            health: 20.0,
            fall_distance: 0.0,
            knockback_resistance: 0.0,
            explosion_knockback_resistance: 0.0,
            supported_by_block: None,
            apply_gravity: true,
        }
    }
}

impl SimLivingEntity {
    pub fn aabb(&self) -> Aabb {
        let half = (self.width as f64) * 0.5;
        Aabb::new(
            self.position.x - half,
            self.position.y,
            self.position.z - half,
            self.position.x + half,
            self.position.y + self.height as f64,
            self.position.z + half,
        )
    }

    fn piston_body(&self, piston: BlockPos) -> PistonEntity {
        PistonEntity {
            aabb: self.aabb(),
            position: self.position,
            delta_movement: self.velocity,
            push_reaction: self.push_reaction,
            on_ground: self.on_ground,
            server_player: self.is_server_player,
            supported_by_block: self.supported_by_block == Some(piston),
        }
    }

    pub fn as_contact_entity(&self) -> ContactEntity {
        ContactEntity {
            position: self.position,
            velocity: self.velocity,
            aabb: self.aabb(),
            no_physics: self.no_physics,
            vehicle: false,
            pushable: self.pushable,
            kind: ContactKind::Living,
            is_passenger: self.is_passenger,
            alive: self.alive,
            spectator: self.spectator,
            on_climbable: self.on_climbable,
            sleeping: self.sleeping,
            team_id: self.team_id,
            team_rule: self.team_rule,
        }
    }

    pub fn as_trigger_entity(&self) -> TriggerEntity {
        TriggerEntity {
            bbox: self.aabb(),
            is_living: true,
            is_spectator: self.spectator,
            is_ignoring_block_triggers: false,
        }
    }

}

/// Summary returned by [`SimWorld::step_tick`] for one full Mojang 26.2 server tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorldTick {
    pub game_time: i64,
    pub block_ticks_ran: usize,
    pub fluid_ticks_ran: usize,
    pub block_events_ran: usize,
    pub block_entities_ticked: usize,
    pub falling_blocks_ticked: usize,
    pub boats_ticked: usize,
    pub pearls_ticked: usize,
    pub crowd_cram_damage_events: usize,
    pub neighbor_stats: DrainStats,
}

// ============================================================================
// 5. SimWorld<'a, W: World>
// ============================================================================

pub struct SimWorld<'a, W: World> {
    world: WorldDelta<'a, W>,
    pub game_time: i64,
    pub min_y: i32,
    pub max_y: i32,
    pub fast_lava: bool,
    pub lava_source_conversion: bool,
    pub entity_drops: bool,
    pub max_entity_cramming: i32,
    pub water_evaporates: bool,
    handling_tick: bool,
    sub_tick_counter: SubTickCounter,
    /// The world's calendar: one entry per turn a cell owes, in the jar's two columns. An
    /// undisturbed world reads the two columns and wakes nothing; this is where `blockTicks` and
    /// `fluidTicks` used to be two heaps.
    calendar: Wheel<CellCause, CellTurn>,
    /// Where a machine's entry sits. One machine per `(machine, cell)` — the jar's own key, the one
    /// `LevelChunkTicks.ticksPerPosition` dedupes by — so the refusal and the schedule are one fact.
    machines: HashMap<(Machine, BlockPos), u32>,
    /// One buffer, reused: the turns a phase handed over, before any of them runs.
    turn_scratch: Vec<Crossing<CellCause>>,
    neighbor_updater: NeighborQueue<BlockId>,
    block_events: VecDeque<BlockEvent>,
    block_events_set: HashSet<BlockEvent>,
    moving_pistons: HashMap<BlockPos, MovingPistonEntry>,
    moving_piston_order: Vec<BlockPos>,
    pub falling_blocks: Vec<FallingEntity>,
    pub boats: Vec<SimBoat>,
    pub pearls: Vec<SimPearl>,
    pub living_entities: Vec<SimLivingEntity>,
    pub pressure_plate_positions: BTreeSet<BlockPos>,
    pub tripwire_positions: BTreeSet<BlockPos>,
    crowd_index: SpatialCrowdIndex,
    piston_push_scratch: Vec<Push>,
    rng_state: u64,
}

impl<'a, W: World> SimWorld<'a, W> {
    pub fn new(base: &'a W) -> Self {
        Self {
            min_y: base.min_y(),
            fast_lava: base.fast_lava(),
            world: WorldDelta::new(base),
            game_time: 0,
            max_y: 319,
            lava_source_conversion: false,
            entity_drops: true,
            max_entity_cramming: crate::entity_contact::CRAMMING_DEFAULT_MAX,
            water_evaporates: false,
            handling_tick: false,
            sub_tick_counter: SubTickCounter::default(),
            calendar: Wheel::new(),
            machines: HashMap::new(),
            turn_scratch: Vec::new(),
            neighbor_updater: NeighborQueue::new(1_000_000),
            block_events: VecDeque::new(),
            block_events_set: HashSet::new(),
            moving_pistons: HashMap::new(),
            moving_piston_order: Vec::new(),
            falling_blocks: Vec::new(),
            boats: Vec::new(),
            pearls: Vec::new(),
            living_entities: Vec::new(),
            pressure_plate_positions: BTreeSet::new(),
            tripwire_positions: BTreeSet::new(),
            crowd_index: SpatialCrowdIndex::new(),
            piston_push_scratch: Vec::new(),
            rng_state: 0x517c_c1b7_2722_0a95,
        }
    }


    #[inline]
    pub fn world(&self) -> &WorldDelta<'a, W> {
        &self.world
    }

    pub fn set_rng_seed(&mut self, seed: u64) {
        self.rng_state = if seed == 0 { 1 } else { seed };
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    fn next_int_4(&mut self) -> i32 {
        (self.next_u64() >> 62) as i32 & 3
    }

    fn next_float(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    /// The rule's view of the cell at `pos`: its canonical state, edited or the base's. A base
    /// that holds no states is read by its model: air, a fluid, slime, honey, else stone.
    pub fn cell(&self, pos: BlockPos) -> StateId {
        if let Some(state) = self.world.state_id(pos) {
            return state;
        }
        let b = self.world.base().block(pos);
        let amount = b.fluid.raw_amount.unwrap_or(8);
        let falling = b.fluid.raw_falling.unwrap_or(false);
        let fluid = FluidCell { amount, falling, source: amount == 8 && !falling };
        match b.fluid.kind {
            _ if b.air => StateId::AIR,
            FluidKind::Water => StateId::liquid("water", fluid),
            FluidKind::Lava => StateId::liquid("lava", fluid),
            _ if b.slime => BlockId::of("slime_block").default_state(),
            _ if b.inside == Inside::Honey => BlockId::of("honey_block").default_state(),
            _ => BlockId::of("stone").default_state(),
        }
    }

    pub fn moving_piston(&self, pos: BlockPos) -> Option<&MovingPistonEntry> {
        self.moving_pistons.get(&pos)
    }

    /// Direct setup write without triggering neighbor/shape updates (for building fixtures).
    pub fn set_cell_raw(&mut self, pos: BlockPos, cell: StateId) {
        self.update_hook_tracking(pos, &cell);
        self.world.set(pos, cell);
    }

    fn update_hook_tracking(&mut self, pos: BlockPos, cell: &StateId) {
        match cell.kind() {
            CellState::PressurePlate(_) => {
                self.pressure_plate_positions.insert(pos);
                self.tripwire_positions.remove(&pos);
            }
            CellState::TripwireWire(_) => {
                self.tripwire_positions.insert(pos);
                self.pressure_plate_positions.remove(&pos);
            }
            _ => {
                self.pressure_plate_positions.remove(&pos);
                self.tripwire_positions.remove(&pos);
            }
        }
    }

    #[inline]
    pub fn in_world_bounds(&self, pos: BlockPos) -> bool {
        pos[1] >= self.min_y && pos[1] <= self.max_y
    }

    pub fn schedule_block_tick(&mut self, pos: BlockPos, kind: BlockTickKind, delay: u32) -> bool {
        self.schedule_block_tick_prio(pos, kind, delay, TickPriority::Normal)
    }

    pub fn schedule_block_tick_prio(
        &mut self,
        pos: BlockPos,
        kind: BlockTickKind,
        delay: u32,
        priority: TickPriority,
    ) -> bool {
        self.schedule_turn(pos, Machine::Block(kind), delay, priority)
    }

    pub fn schedule_fluid_tick(&mut self, pos: BlockPos, kind: FluidTickKind, delay: u32) -> bool {
        self.schedule_turn(pos, Machine::Fluid(kind), delay, TickPriority::Normal)
    }

    /// The jar's `LevelChunkTicks.schedule`, over the calendar: a machine the world already owes at
    /// that cell **refuses** the second request, whatever its due time or priority — first wins —
    /// and otherwise the turn is placed, or the machine's own entry is re-derived in place. A
    /// re-schedule therefore costs one slot for the whole life of the machine, not one per turn.
    ///
    /// "Owed" is read off the entry (`first_tick`), so the refusal and the schedule are one fact and
    /// not a set beside a queue.
    fn schedule_turn(
        &mut self,
        pos: BlockPos,
        machine: Machine,
        delay: u32,
        priority: TickPriority,
    ) -> bool {
        let order = self.sub_tick_counter.next();
        // The jar's `triggerTick` is `gameTime + delay` in a signed clock; a calendar root tick is
        // unsigned, so the sum is taken in the jar's own type and clamped once, where a sign can
        // exist at all.
        let at = (self.game_time + delay as i64).max(0) as u64;
        let turn = CellTurn { pos, machine, at, priority, order };
        match self.machines.get(&(machine, pos)) {
            Some(&handle) if self.owed(handle) => false,
            // The entry is spent or was never filled: re-derive it under the handle it was placed
            // with, so one machine costs one slot for the whole life of the cell.
            Some(&handle) => self.calendar.renew(handle, &turn),
            None => {
                let handle = self.calendar.place(cell_calendar(&turn));
                self.machines.insert((machine, pos), handle);
                true
            }
        }
    }

    /// Does the machine at this handle still owe a turn? The entry's own key answers.
    fn owed(&self, handle: u32) -> bool {
        self.calendar.entry(handle).is_some_and(|e| e.first_tick() != u64::MAX)
    }

    /// The world's calendar, read-only: the wake-up, look-up and fire counts an undisturbed world is
    /// judged by.
    pub fn calendar(&self) -> &Wheel<CellCause, CellTurn> {
        &self.calendar
    }

    /// The handle a machine's turn sits under, if the cell has ever owed that machine a turn.
    pub fn machine_handle(&self, pos: BlockPos, machine: Machine) -> Option<u32> {
        self.machines.get(&(machine, pos)).copied()
    }

    /// A **player's** edit: the one footprint outside the law. The cell is written as any edit is,
    /// and then the calendar is asked which entry named it — one hash, one AND per handle in that
    /// section, no scan of the world.
    ///
    /// Each woken entry is re-derived from its own facts and put back under the same handle
    /// ([`Wheel::renew`]). For a scheduled turn that re-derivation is the same claim, and that is a
    /// fact about the jar, not a shortcut: `LevelChunkTicks` is not touched by `setBlock`, so a turn
    /// an edit lands on still runs, and the block re-reads itself when it does. The wake is what the
    /// world must not lose — the outcome is decided at the turn.
    pub fn player_edit(&mut self, pos: BlockPos, cell: StateId) -> Vec<u32> {
        self.set_cell_with_flags(pos, cell, update_flags::ALL);
        let woken = self.calendar.wake(Edit::Player(pos));
        for &handle in &woken {
            if let Some(turn) = self.calendar.entry(handle).and_then(turn_of) {
                self.calendar.renew(handle, &turn);
            }
        }
        woken
    }

    pub fn queue_block_event(&mut self, pos: BlockPos, block_id: BlockId, event_id: i32, param: i32) {
        let ev = BlockEvent {
            pos,
            block_id,
            event_id,
            param,
        };
        if self.block_events_set.insert(ev) {
            self.block_events.push_back(ev);
        }
    }

    // ------------------------------------------------------------------------
    // Block mutation with Mojang `Level.setBlock` flags & neighbor cascades
    // ------------------------------------------------------------------------

    pub fn set_cell_with_flags(&mut self, pos: BlockPos, cell: StateId, flags: i32) -> DrainStats {
        self.set_cell_with_flags_limit(pos, cell, flags, update_flags::DEFAULT_LIMIT)
    }

    pub fn set_cell_with_flags_limit(
        &mut self,
        pos: BlockPos,
        cell: StateId,
        flags: i32,
        recursion_limit: i32,
    ) -> DrainStats {
        let mut changed = false;
        let stats = self.with_neighbor_queue(|sim, queue| {
            changed = sim.apply_set_cell(Some(queue), pos, cell, flags, recursion_limit);
        });
        if changed { stats } else { DrainStats::default() }
    }

    fn with_neighbor_queue(
        &mut self, seed: impl FnOnce(&mut Self, &mut NeighborQueue<BlockId>),
    ) -> DrainStats {
        let mut queue = std::mem::take(&mut self.neighbor_updater);
        seed(self, &mut queue);
        let stats = queue.drain_with(|_| {}, |queue, event| self.handle_neighbor_event(queue, event));
        self.neighbor_updater = queue;
        stats
    }
    fn apply_set_cell(
        &mut self,
        mut queue: Option<&mut NeighborQueue<BlockId>>,
        pos: BlockPos,
        new_cell: StateId,
        flags: i32,
        recursion_limit: i32,
    ) -> bool {
        if !self.in_world_bounds(pos) {
            return false;
        }
        let old_cell = self.cell(pos);
        if old_cell == new_cell {
            return false;
        }

        self.update_hook_tracking(pos, &new_cell);
        self.world.set(pos, new_cell);

        let moved_by_piston = (flags & update_flags::MOVE_BY_PISTON) != 0;
        if old_cell.block() != new_cell.block() {
            self.on_remove(queue.as_deref_mut(), pos, &old_cell, moved_by_piston);
        }
        if update_flags::triggers_on_place(flags) {
            self.on_place(queue.as_deref_mut(), pos, &new_cell, &old_cell, moved_by_piston);
        }

        let mut enqueued = false;
        if update_flags::triggers_neighbor_updates(flags) {
            if let Some(q) = queue.as_deref_mut() {
                q.update_neighbors_except(pos, old_cell.block(), None);
                enqueued = true;
            }
        }
        if update_flags::triggers_shape_updates(flags, recursion_limit) {
            let prop_flags = update_flags::propagated_shape_flags(flags);
            if let Some(q) = queue {
                for dir in UPDATE_SHAPE_ORDER {
                    let neighbor_pos = dir.relative_by(pos, 1);
                    let neighbor = self.cell(neighbor_pos);
                    if update_flags::skip_shape_update_on_wire(
                        prop_flags,
                        matches!(neighbor.kind(), CellState::RedstoneWire { .. }),
                    ) {
                        continue;
                    }
                    q.shape_update(
                        dir.opposite(),
                        new_cell.block(),
                        neighbor_pos,
                        pos,
                        prop_flags,
                        recursion_limit - 1,
                    );
                    enqueued = true;
                }
            }
        }
        enqueued
    }

    pub fn destroy_block(&mut self, pos: BlockPos, _drop_resources: bool) -> bool {
        let old = self.cell(pos);
        if old.is_air() {
            return false;
        }
        let replacement = match old.fluid_info(self.fast_lava) {
            Some((FlowKind::Water, _)) => {
                StateId::liquid("water", FluidCell::WATER_SOURCE)
            }
            _ => StateId::AIR,
        };
        self.set_cell_with_flags(pos, replacement, update_flags::ALL);
        true
    }

    fn on_remove(
        &mut self,
        mut queue: Option<&mut NeighborQueue<BlockId>>,
        pos: BlockPos,
        old_cell: &StateId,
        moved_by_piston: bool,
    ) {
        match old_cell.kind() {
            CellState::Lever(lever) if !moved_by_piston && lever.powered => {
                for target in [pos, lever.support_pos(pos)] {
                    self.enqueue_update_neighbors(queue.as_deref_mut(), target, lever.block_id, None);
                }
            }
            sensor @ (CellState::Button(_) | CellState::PressurePlate(_) |
            CellState::TripwireWire(_) | CellState::TripwireHook(_)) => {
                let mut events = Vec::new();
                match sensor {
                    CellState::Button(button) => world_hooks::button_after_removal(button, pos, moved_by_piston, &mut events),
                    CellState::PressurePlate(plate) => world_hooks::pressure_plate_after_removal(plate, pos, moved_by_piston, &mut events),
                    CellState::TripwireWire(wire) => world_hooks::tripwire_after_removal(&mut Pending::new(self), pos, wire, moved_by_piston, &mut events),
                    CellState::TripwireHook(hook) => world_hooks::tripwire_hook_after_removal(&mut Pending::new(self), pos, hook, moved_by_piston, &mut events),
                    _ => unreachable!(),
                }
                self.apply_cell_events(queue, &events);
            }
            CellState::RedstoneWire { .. } if !moved_by_piston => {
                for dir in Direction::ALL {
                    self.enqueue_update_neighbors(
                        queue.as_deref_mut(),
                        dir.relative_by(pos, 1),
                        old_cell.block(),
                        None,
                    );
                }
                self.update_wire_neighbors(queue, pos, old_cell.block());
            }
            CellState::MovingPiston { .. } => {
                self.moving_pistons.remove(&pos);
            }
            _ => {}
        }
    }

    fn on_place(
        &mut self,
        mut queue: Option<&mut NeighborQueue<BlockId>>,
        pos: BlockPos,
        new_cell: &StateId,
        old_cell: &StateId,
        _moved_by_piston: bool,
    ) {
        match new_cell.kind() {
            CellState::Fluid { kind, cell } => {
                self.handle_liquid_block_place_or_neighbor(queue, pos, kind, cell);
            }
            CellState::Falling(_) => {
                self.schedule_block_tick(pos, BlockTickKind::FallingBlock, 2);
            }
            CellState::RedstoneWire { .. } if old_cell.block() != new_cell.block() => {
                self.update_redstone_wire(queue.as_deref_mut(), pos);
                for dir in [Direction::Up, Direction::Down] {
                    self.enqueue_update_neighbors(
                        queue.as_deref_mut(),
                        dir.relative_by(pos, 1),
                        new_cell.block(),
                        None,
                    );
                }
                self.update_wire_neighbors(queue, pos, new_cell.block());
            }
            CellState::Piston {
                sticky,
                facing,
                extended,
            } if old_cell.block() != new_cell.block() => {
                self.piston_check_if_extend(pos, new_cell.block(), sticky, facing, extended);
            }
            _ => {}
        }
    }

    fn enqueue_update_neighbors(
        &mut self,
        queue: Option<&mut NeighborQueue<BlockId>>,
        center: BlockPos,
        source_id: BlockId,
        skip: Option<Direction>,
    ) {
        if let Some(q) = queue {
            q.update_neighbors_except(center, source_id, skip);
        } else {
            self.with_neighbor_queue(|_, queue| {
                queue.update_neighbors_except(center, source_id, skip);
            });
        }
    }

    fn update_wire_neighbors(
        &mut self,
        mut queue: Option<&mut NeighborQueue<BlockId>>,
        pos: BlockPos,
        wire_id: BlockId,
    ) {
        for dir in Direction::HORIZONTAL {
            let side = dir.relative_by(pos, 1);
            self.enqueue_update_neighbors(queue.as_deref_mut(), side, wire_id, None);
            let target = if self.cell(side).is_redstone_conductor() {
                Direction::Up.relative_by(side, 1)
            } else {
                Direction::Down.relative_by(side, 1)
            };
            self.enqueue_update_neighbors(queue.as_deref_mut(), target, wire_id, None);
        }
    }

    fn handle_neighbor_event(
        &mut self,
        queue: &mut NeighborQueue<BlockId>,
        event: UpdateEvent<BlockId>,
    ) {
        match event {
            UpdateEvent::Simple {
                pos,
                source_block,
                moved_by_piston: _,
            } => {
                let cell = self.cell(pos);
                match cell.kind() {
                    CellState::RedstoneWire { .. } => {
                        if !self.can_survive(pos, cell) {
                            let air = StateId::AIR;
                            self.apply_set_cell(
                                Some(queue),
                                pos,
                                air,
                                update_flags::ALL,
                                update_flags::DEFAULT_LIMIT,
                            );
                        } else {
                            self.update_redstone_wire(Some(queue), pos);
                        }
                    }
                    CellState::Door(_) | CellState::TrapDoor { .. } | CellState::FenceGate { .. } => {
                        let events = interact::openable_events(cell, pos, source_block, |p| self.has_neighbor_signal(p));
                        for event in events.into_iter().flatten() {
                            self.apply_redstone_event(queue, event);
                        }
                    }
                    CellState::Piston {
                        sticky,
                        facing,
                        extended,
                    } => {
                        self.piston_check_if_extend(pos, cell.block(), sticky, facing, extended);
                    }
                    CellState::Fluid { kind, cell: fcell } => {
                        self.handle_liquid_block_place_or_neighbor(
                            Some(queue),
                            pos,
                            kind,
                            fcell,
                        );
                    }
                    _ => {}
                }
            }
            UpdateEvent::Shape {
                pos,
                direction,
                neighbor_pos,
                neighbor_state: _,
                flags,
                recursion_left,
            } => {
                if recursion_left < 0 {
                    return;
                }
                let cell = self.cell(pos);
                match cell.kind() {
                    CellState::Door(door) => {
                        let other_dir = match door.half {
                            DoorHalf::Lower => Direction::Up,
                            DoorHalf::Upper => Direction::Down,
                        };
                        if direction == Direction::Down && door.half == DoorHalf::Lower {
                            if !self.cell(neighbor_pos).is_sturdy(Direction::Up) {
                                let action = neighbor::decide_update_or_destroy(
                                    true,
                                    true,
                                    flags,
                                    recursion_left,
                                );
                                self.execute_update_or_destroy(Some(queue), pos, action, None);
                            }
                        } else if direction == other_dir {
                            let neighbor = self.cell(neighbor_pos);
                            if let CellState::Door(other) = neighbor.kind() {
                                if other.half != door.half {
                                    let next = ["facing", "hinge", "open", "powered"]
                                        .into_iter().fold(cell, |state, name| state.with(name, neighbor.get(name).unwrap()));
                                    let changed = next != cell;
                                    let action = neighbor::decide_update_or_destroy(
                                        changed,
                                        false,
                                        flags,
                                        recursion_left,
                                    );
                                    self.execute_update_or_destroy(
                                        Some(queue),
                                        pos,
                                        action,
                                        Some(next),
                                    );
                                    return;
                                }
                            }
                            let action = neighbor::decide_update_or_destroy(
                                true,
                                true,
                                flags,
                                recursion_left,
                            );
                            self.execute_update_or_destroy(Some(queue), pos, action, None);
                        }
                    }
                    CellState::Fluid { kind, cell: fcell } => {
                        let nf_source = self
                            .cell(neighbor_pos)
                            .fluid_info(self.fast_lava)
                            .is_some_and(|(_, nf)| nf.source);
                        if fcell.source || nf_source {
                            self.schedule_fluid_tick(
                                pos,
                                FluidTickKind::from(kind),
                                kind.tick_delay() as u32,
                            );
                        }
                    }
                    CellState::Falling(_) => {
                        self.schedule_block_tick(pos, BlockTickKind::FallingBlock, 2);
                    }
                    CellState::Scaffolding(_) => {
                        self.schedule_block_tick(
                            pos,
                            BlockTickKind::Scaffolding,
                            place::SCAFFOLDING_TICK_DELAY,
                        );
                    }
                    _ => {
                        if cell.survive_rule() != SurviveRule::Always && !self.can_survive(pos, cell)
                        {
                            let action = neighbor::decide_update_or_destroy(
                                true,
                                true,
                                flags,
                                recursion_left,
                            );
                            self.execute_update_or_destroy(Some(queue), pos, action, None);
                        } else if matches!(
                            cell.fluid_info(self.fast_lava),
                            Some((FlowKind::Water, FluidCell { source: true, .. }))
                        ) {
                            self.schedule_fluid_tick(pos, FluidTickKind::Water, WATER_TICK_DELAY);
                        }
                    }
                }
            }
        }
    }

    fn execute_update_or_destroy(
        &mut self,
        queue: Option<&mut NeighborQueue<BlockId>>,
        pos: BlockPos,
        action: UpdateOrDestroyAction,
        replacement: Option<StateId>,
    ) {
        match action {
            UpdateOrDestroyAction::NoOp => {}
            UpdateOrDestroyAction::Destroy {
                drop_resources: _,
                recursion_left,
            } => {
                let air = StateId::AIR;
                self.apply_set_cell(queue, pos, air, update_flags::ALL, recursion_left);
            }
            UpdateOrDestroyAction::SetBlock {
                flags,
                recursion_left,
            } => {
                if let Some(cell) = replacement {
                    self.apply_set_cell(queue, pos, cell, flags, recursion_left);
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // Redstone signals & wire evaluation (reusing interact.rs & neighbor.rs)
    // ------------------------------------------------------------------------

    fn wire_has_connections(&self, pos: BlockPos) -> [bool; 4] {
        let above_conductor = self
            .cell(Direction::Up.relative_by(pos, 1))
            .is_redstone_conductor();
        let mut conn = [false; 4];
        for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
            let side = dir.relative_by(pos, 1);
            let sc = self.cell(side);
            let flat = matches!(sc.kind(), CellState::RedstoneWire { .. }) || sc.rules().is_signal_source;
            if flat {
                conn[i] = true;
            } else if sc.is_redstone_conductor() {
                if !above_conductor {
                    let up = Direction::Up.relative_by(side, 1);
                    conn[i] = matches!(self.cell(up).kind(), CellState::RedstoneWire { .. });
                }
            } else {
                let down = Direction::Down.relative_by(side, 1);
                conn[i] = matches!(self.cell(down).kind(), CellState::RedstoneWire { .. });
            }
        }
        // Straight-line and cross connection rules (`RedStoneWireBlock.getConnectionState`):
        let [n, e, s, w] = conn;
        let ns_empty = !n && !s;
        let ew_empty = !e && !w;
        [
            n || ew_empty,
            e || ns_empty,
            s || ew_empty,
            w || ns_empty,
        ]
    }

    pub fn get_signal(&self, pos: BlockPos, dir: Direction, wire_should_signal: bool) -> u8 {
        let cell = self.cell(pos);
        let own = match cell.kind() {
            CellState::RedstoneWire { power } => {
                if !wire_should_signal || dir == Direction::Down {
                    0
                } else if dir == Direction::Up {
                    power
                } else {
                    let conn = self.wire_has_connections(pos);
                    let idx = match dir.opposite() {
                        Direction::North => 0,
                        Direction::East => 1,
                        Direction::South => 2,
                        Direction::West => 3,
                        _ => unreachable!(),
                    };
                    if conn[idx] { power } else { 0 }
                }
            }
            CellState::Lever(l) => l.signal(),
            CellState::Button(b) => b.own_signal(),
            CellState::PressurePlate(p) => p.own_signal(),
            CellState::TripwireHook(h) => h.own_signal(),
            _ => 0,
        };
        if cell.is_redstone_conductor() {
            own.max(self.get_direct_signal_to(pos, wire_should_signal))
        } else {
            own
        }
    }

    pub fn get_direct_signal(&self, pos: BlockPos, dir: Direction, wire_should_signal: bool) -> u8 {
        let cell = self.cell(pos);
        match cell.kind() {
            CellState::RedstoneWire { .. } => {
                if wire_should_signal {
                    self.get_signal(pos, dir, true)
                } else {
                    0
                }
            }
            CellState::Lever(l) => l.direct_signal(dir),
            CellState::Button(b) => b.direct_signal(dir),
            CellState::PressurePlate(p) => p.direct_signal(dir),
            CellState::TripwireHook(h) => h.direct_signal(dir),
            _ => 0,
        }
    }

    fn neighbor_signal(
        pos: BlockPos,
        except: Option<Direction>,
        limit: u8,
        mut signal: impl FnMut(BlockPos, Direction) -> u8,
    ) -> u8 {
        let mut best = 0;
        for dir in Direction::ALL {
            if Some(dir) != except {
                best = best.max(signal(dir.relative(pos), dir));
                if best >= limit {
                    return limit;
                }
            }
        }
        best
    }

    pub fn get_direct_signal_to(&self, pos: BlockPos, wire_should_signal: bool) -> u8 {
        Self::neighbor_signal(pos, None, 15, |p, d| self.get_direct_signal(p, d, wire_should_signal))
    }

    pub fn get_best_neighbor_signal(&self, pos: BlockPos, wire_should_signal: bool) -> u8 {
        Self::neighbor_signal(pos, None, 15, |p, d| self.get_signal(p, d, wire_should_signal))
    }

    pub fn has_neighbor_signal(&self, pos: BlockPos) -> bool {
        Self::neighbor_signal(pos, None, 1, |p, d| self.get_signal(p, d, true)) != 0
    }

    fn piston_has_neighbor_signal(&self, pos: BlockPos, facing: Direction) -> bool {
        let signal = |p, d| self.get_signal(p, d, true);
        Self::neighbor_signal(pos, Some(facing), 1, signal) != 0
            || signal(pos, Direction::Down) != 0
            || Self::neighbor_signal(Direction::Up.relative(pos), Some(Direction::Down), 1, signal) != 0
    }

    fn update_redstone_wire(
        &mut self,
        mut queue: Option<&mut NeighborQueue<BlockId>>,
        pos: BlockPos,
    ) {
        let wire = self.cell(pos);
        let CellState::RedstoneWire { power } = wire.kind() else {
            return;
        };
        let block_sig = self.get_best_neighbor_signal(pos, false);
        let above_conductor = self
            .cell(Direction::Up.relative_by(pos, 1))
            .is_redstone_conductor();
        let mut incoming = [0u8; 4];
        for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
            let side = dir.relative_by(pos, 1);
            let side_cell = self.cell(side);
            let flat = match side_cell.kind() {
                CellState::RedstoneWire { power: p } => Some(p),
                _ => None,
            };
            let up_wire = match self.cell(Direction::Up.relative_by(side, 1)).kind() {
                CellState::RedstoneWire { power: p } => Some(p),
                _ => None,
            };
            let down_wire = match self.cell(Direction::Down.relative_by(side, 1)).kind() {
                CellState::RedstoneWire { power: p } => Some(p),
                _ => None,
            };
            incoming[i] = neighbor::redstone_wire_side_signal(
                flat,
                side_cell.is_redstone_conductor(),
                above_conductor,
                up_wire,
                down_wire,
            );
        }
        let target = neighbor::redstone_wire_target_strength(block_sig, incoming);
        if target != power {
            let wire_id = wire.block();
            let next = wire.with("power", &target.to_string());
            self.apply_set_cell(
                queue.as_deref_mut(),
                pos,
                next,
                update_flags::CLIENTS,
                update_flags::DEFAULT_LIMIT,
            );
            let mut fan = Vec::with_capacity(7);
            fan.push(pos);
            for dir in Direction::ALL {
                let np = dir.relative_by(pos, 1);
                if !fan.contains(&np) {
                    fan.push(np);
                }
            }
            for target_pos in fan {
                self.enqueue_update_neighbors(queue.as_deref_mut(), target_pos, wire_id, None);
            }
        }
    }

    // ------------------------------------------------------------------------
    // Liquid block & FlowingFluid spread (reusing fluid.rs)
    // ------------------------------------------------------------------------

    fn handle_liquid_block_place_or_neighbor(
        &mut self,
        queue: Option<&mut NeighborQueue<BlockId>>,
        pos: BlockPos,
        kind: FlowKind,
        cell: FluidCell,
    ) {
        let is_lava = matches!(kind, FlowKind::Lava { .. });
        let mut water_above_or_beside = false;
        let mut blue_ice_above_or_beside = false;
        if is_lava {
            for dir in [
                Direction::Up,
                Direction::North,
                Direction::South,
                Direction::East,
                Direction::West,
            ] {
                let nc = self.cell(dir.relative_by(pos, 1));
                if nc.fluid_info(self.fast_lava).is_some_and(|(k, _)| matches!(k, FlowKind::Water)) {
                    water_above_or_beside = true;
                }
                if nc.block() == BlockId::of("blue_ice") {
                    blue_ice_above_or_beside = true;
                }
            }
        }
        let soul_soil_below = self.cell(Direction::Down.relative_by(pos, 1)).block() == BlockId::of("soul_soil");
        let (contact, should_sched) = fluid::should_spread_liquid(
            is_lava,
            cell.source,
            water_above_or_beside,
            soul_soil_below,
            blue_ice_above_or_beside,
        );
        match contact {
            LavaContact::Obsidian => {
                let obs = BlockId::of("obsidian").default_state();
                self.apply_set_cell(
                    queue,
                    pos,
                    obs,
                    update_flags::ALL,
                    update_flags::DEFAULT_LIMIT,
                );
            }
            LavaContact::Cobblestone => {
                let cobble = BlockId::of("cobblestone").default_state();
                self.apply_set_cell(
                    queue,
                    pos,
                    cobble,
                    update_flags::ALL,
                    update_flags::DEFAULT_LIMIT,
                );
            }
            LavaContact::Basalt => {
                let basalt = BlockId::of("basalt").default_state();
                self.apply_set_cell(
                    queue,
                    pos,
                    basalt,
                    update_flags::ALL,
                    update_flags::DEFAULT_LIMIT,
                );
            }
            LavaContact::None => {}
        }
        if should_sched {
            self.schedule_fluid_tick(pos, FluidTickKind::from(kind), kind.tick_delay() as u32);
        }
    }

    fn fluid_can_convert_to_source(&self, kind: FlowKind) -> bool {
        match kind {
            FlowKind::Water => true,
            FlowKind::Lava { .. } => self.lava_source_conversion,
        }
    }

    fn same_fluid_kind(a: FlowKind, b: FlowKind) -> bool {
        matches!(
            (a, b),
            (FlowKind::Water, FlowKind::Water) | (FlowKind::Lava { .. }, FlowKind::Lava { .. })
        )
    }

    fn can_pass_through_wall(&self, _dir: Direction, from: BlockPos, to: BlockPos) -> bool {
        let a = self.cell(from);
        let b = self.cell(to);
        !a.rules().blocks_motion && !b.rules().blocks_motion
            || (a.is_waterlogged_container() || b.is_waterlogged_container())
                && !b.model_block().shape.is_block()
    }

    fn can_hold_any_fluid(cell: &StateId) -> bool {
        let rules = cell.rules();
        use crate::basis::cell::WaterContainer;
        match rules.fluid_boundary {
            Some(boundary) => rules.water_container != WaterContainer::None || boundary.washed_away,
            None => rules.is_air || rules.replaceable_by_water || rules.replaceable_by_lava
                || rules.water_container == WaterContainer::Accepts || !rules.blocks_motion,
        }
    }

    fn can_hold_specific_fluid(cell: &StateId, kind: FlowKind) -> bool {
        use crate::basis::cell::WaterContainer;
        let rules = cell.rules();
        match rules.water_container {
            WaterContainer::Accepts => matches!(kind, FlowKind::Water),
            WaterContainer::Rejects | WaterContainer::Other if rules.fluid_boundary.is_some() => false,
            _ => Self::can_hold_any_fluid(cell),
        }
    }

    fn fluid_can_be_replaced_with(
        existing: Option<(FlowKind, FluidCell)>,
        incoming: FlowKind,
        dir: Direction,
    ) -> bool {
        let Some((ex_kind, ex_cell)) = existing else {
            return true;
        };
        match ex_kind {
            FlowKind::Water => fluid::water_replaced_by(dir, matches!(incoming, FlowKind::Water)),
            FlowKind::Lava { .. } => {
                if matches!(incoming, FlowKind::Water) {
                    fluid::water_replaces_lava(ex_cell.own_height())
                } else {
                    false
                }
            }
        }
    }

    fn compute_new_liquid(&self, pos: BlockPos, kind: FlowKind) -> FluidCell {
        let mut max_neighbor = 0u8;
        let mut source_neighbors = 0u8;
        for dir in Direction::HORIZONTAL {
            let np = dir.relative_by(pos, 1);
            let nc = self.cell(np);
            if let Some((nk, nfluid)) = nc.fluid_info(self.fast_lava) {
                if Self::same_fluid_kind(kind, nk) && self.can_pass_through_wall(dir, pos, np) {
                    if nfluid.source {
                        source_neighbors += 1;
                    }
                    max_neighbor = max_neighbor.max(nfluid.amount);
                }
            }
        }
        let above = Direction::Up.relative_by(pos, 1);
        let fed_from_above = self
            .cell(above)
            .fluid_info(self.fast_lava)
            .is_some_and(|(ak, _)| Self::same_fluid_kind(kind, ak))
            && self.can_pass_through_wall(Direction::Up, pos, above);

        let below_pos = Direction::Down.relative_by(pos, 1);
        let below_cell = self.cell(below_pos);
        let below_rules = below_cell.rules();
        let below_solid = below_rules.fluid_boundary.map_or(!below_rules.is_air && below_rules.blocks_motion, |b| b.solid);
        let below_solid_or_same_source = below_solid
            || below_cell
                .fluid_info(self.fast_lava)
                .is_some_and(|(bk, bf)| Self::same_fluid_kind(kind, bk) && bf.source);

        fluid::get_new_liquid(
            kind,
            max_neighbor,
            source_neighbors,
            fed_from_above,
            self.fluid_can_convert_to_source(kind),
            below_solid_or_same_source,
        )
    }

    fn source_neighbor_count(&self, pos: BlockPos, kind: FlowKind) -> u8 {
        let mut count = 0u8;
        for dir in Direction::HORIZONTAL {
            let np = dir.relative_by(pos, 1);
            if let Some((nk, nf)) = self.cell(np).fluid_info(self.fast_lava) {
                if Self::same_fluid_kind(kind, nk) && nf.source {
                    count += 1;
                }
            }
        }
        count
    }

    fn fluid_cell_from_kind(&self, kind: FlowKind, fcell: FluidCell) -> StateId {
        match kind {
            FlowKind::Water => StateId::liquid("water", fcell),
            FlowKind::Lava { .. } => StateId::liquid("lava", fcell),
        }
    }

    fn spread_fluid_to(&mut self, pos: BlockPos, dir: Direction, kind: FlowKind, new_fluid: FluidCell) {
        let target_cell = self.cell(pos);
        let existing_fluid = target_cell.fluid_info(self.fast_lava);
        let target_block = if target_cell.is_air() {
            TargetBlock::Air
        } else if target_cell.is_waterlogged_container() {
            TargetBlock::Container
        } else if target_cell.rules().replaces_with(kind) {
            TargetBlock::Destroyable
        } else {
            TargetBlock::Solid
        };
        let tcell = TargetCell {
            block: target_block,
            fluid_is_water: existing_fluid.is_some_and(|(k, _)| matches!(k, FlowKind::Water)),
            block_is_liquid: matches!(target_cell.kind(), CellState::Fluid { .. }),
            new_legacy_level: new_fluid.legacy_level(),
        };
        let is_lava = matches!(kind, FlowKind::Lava { .. });
        match fluid::spread_write(is_lava, dir, tcell) {
            SpreadWrite::Stone => {
                let stone = BlockId::of("stone").default_state();
                self.set_cell_with_flags(pos, stone, update_flags::ALL);
            }
            SpreadWrite::FizzOnly => {}
            SpreadWrite::PlaceLiquid => {
                if fluid::can_waterlog_container(matches!(kind, FlowKind::Water) && new_fluid.source) {
                    self.set_cell_with_flags(pos, target_cell.with_bool("waterlogged", true), update_flags::ALL);
                    self.schedule_fluid_tick(pos, FluidTickKind::Water, WATER_TICK_DELAY);
                }
            }
            SpreadWrite::ReplaceFluid { .. } => {
                let next = self.fluid_cell_from_kind(kind, new_fluid);
                self.set_cell_with_flags(pos, next, update_flags::ALL);
            }
        }
    }

    fn run_fluid_tick(&mut self, pos: BlockPos, tick_kind: FluidTickKind) {
        let current = self.cell(pos);
        let Some((kind, mut fcell)) = current.fluid_info(self.fast_lava) else {
            return;
        };
        if FluidTickKind::from(kind) != tick_kind {
            return;
        }
        if !fcell.source {
            let new_liquid = self.compute_new_liquid(pos, kind);
            let r4 = self.next_int_4();
            let delay = kind.spread_delay(fcell, new_liquid, r4) as u32;
            if new_liquid.amount == 0 {
                fcell = FluidCell::EMPTY;
                let air = StateId::AIR;
                self.set_cell_with_flags(pos, air, update_flags::ALL);
            } else if new_liquid != fcell {
                fcell = new_liquid;
                let next = self.fluid_cell_from_kind(kind, fcell);
                self.set_cell_with_flags(pos, next, update_flags::ALL);
                self.schedule_fluid_tick(pos, FluidTickKind::from(kind), delay);
            }
        }
        if fcell.amount == 0 {
            return;
        }

        // `FlowingFluid.spread`: check downward first
        let below_pos = Direction::Down.relative_by(pos, 1);
        let below_cell = self.cell(below_pos);
        let below_fluid = below_cell.fluid_info(self.fast_lava);
        let can_maybe_down = !below_fluid
            .is_some_and(|(bk, bf)| Self::same_fluid_kind(kind, bk) && bf.source)
            && Self::can_hold_any_fluid(&below_cell)
            && self.can_pass_through_wall(Direction::Down, pos, below_pos);

        let mut down_spread = false;
        if can_maybe_down {
            let below_new = self.compute_new_liquid(below_pos, kind);
            if Self::fluid_can_be_replaced_with(below_fluid, kind, Direction::Down)
                && Self::can_hold_specific_fluid(&below_cell, kind)
            {
                self.spread_fluid_to(below_pos, Direction::Down, kind, below_new);
                down_spread = true;
            }
        }

        let down_is_hole = self.can_pass_through_wall(Direction::Down, pos, below_pos)
            && (below_fluid.is_some_and(|(bk, _)| Self::same_fluid_kind(kind, bk))
                || Self::can_hold_specific_fluid(&below_cell, kind));
        let src_neighbors = self.source_neighbor_count(pos, kind);

        if fluid::spreads_to_sides(fcell.source, down_spread, down_is_hole, src_neighbors) {
            if fluid::side_amount(fcell, kind).is_none() {
                return;
            }
            let mut side_targets = [FluidCell::EMPTY; 4];
            let mut side_eligible = [false; 4];
            let mut side_replaceable = [false; 4];
            for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
                let np = dir.relative_by(pos, 1);
                let nc = self.cell(np);
                let nf = nc.fluid_info(self.fast_lava);
                let maybe = !nf
                    .is_some_and(|(nk, nfl)| Self::same_fluid_kind(kind, nk) && nfl.source)
                    && Self::can_hold_any_fluid(&nc)
                    && self.can_pass_through_wall(dir, pos, np);
                if maybe {
                    let cand = self.compute_new_liquid(np, kind);
                    if cand.amount > 0 && Self::can_hold_specific_fluid(&nc, kind) {
                        side_eligible[i] = true;
                        side_targets[i] = cand;
                        side_replaceable[i] = Self::fluid_can_be_replaced_with(nf, kind, dir);
                    }
                }
            }

            let y = pos[1];
            let (mask, _min_dist) = fluid::compute_spread_directions(
                kind,
                (pos[0], pos[2]),
                |x, z| {
                    if x == pos[0] && z == pos[2] {
                        return true;
                    }
                    let c = self.cell([x, y, z]);
                    let f = c.fluid_info(self.fast_lava);
                    !f.is_some_and(|(fk, fl)| Self::same_fluid_kind(kind, fk) && fl.source)
                        && Self::can_hold_specific_fluid(&c, kind)
                },
                |x, z| {
                    let here = [x, y, z];
                    let below = [x, y - 1, z];
                    let bc = self.cell(below);
                    let bf = bc.fluid_info(self.fast_lava);
                    self.can_pass_through_wall(Direction::Down, here, below)
                        && (bf.is_some_and(|(fk, _)| Self::same_fluid_kind(kind, fk))
                            || Self::can_hold_specific_fluid(&bc, kind))
                },
                |dir| {
                    let idx = match dir {
                        Direction::North => 0,
                        Direction::East => 1,
                        Direction::South => 2,
                        Direction::West => 3,
                        _ => return false,
                    };
                    side_eligible[idx] && side_replaceable[idx]
                },
            );

            for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
                if (mask & (1 << i)) != 0 {
                    let np = dir.relative_by(pos, 1);
                    self.spread_fluid_to(np, dir, kind, side_targets[i]);
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // Pistons & MovingPistonBlockEntity (reusing piston.rs)
    // ------------------------------------------------------------------------

    fn piston_check_if_extend(
        &mut self,
        pos: BlockPos,
        block_id: BlockId,
        sticky: bool,
        facing: Direction,
        extended: bool,
    ) {
        let has_signal = self.piston_has_neighbor_signal(pos, facing);
        if has_signal && !extended {
            let mut resolver = Resolver::new(pos, facing, true);
            if resolver.resolve(&*self) {
                self.queue_block_event(pos, block_id, piston_trigger::EXTEND, facing as i32);
            }
        } else if !has_signal && extended {
            let front2 = facing.relative_by(pos, 2);
            let mut event = piston_trigger::CONTRACT;
            if let Some(entry) = self.moving_pistons.get(&front2) {
                if entry.moving.direction == facing
                    && entry.moving.extending
                    && (entry.moving.progress < 0.5
                        || self.game_time == entry.last_ticked
                        || self.handling_tick)
                {
                    event = piston_trigger::DROP;
                }
            }
            let _ = sticky;
            self.queue_block_event(pos, block_id, event, facing as i32);
        }
    }

    fn run_block_events(&mut self) -> usize {
        let mut ran = 0usize;
        while let Some(ev) = self.block_events.pop_front() {
            self.block_events_set.remove(&ev);
            let cell = self.cell(ev.pos);
            if cell.block() != ev.block_id {
                continue;
            }
            if let CellState::Piston {
                sticky,
                facing: _,
                extended: _,
            } = cell.kind()
            {
                let dir = Direction::from_3d_data(ev.param as u8);
                let head_pos = dir.relative_by(ev.pos, 1);
                let front2_pos = dir.relative_by(ev.pos, 2);
                let front_moving_piston =
                    matches!(self.cell(head_pos).kind(), CellState::MovingPiston { .. });
                let front2_moving_piston_extending_same_direction =
                    self.moving_pistons.get(&front2_pos).is_some_and(|e| {
                        e.moving.extending && e.moving.direction == dir
                    });
                let front2_block = self.cell(front2_pos).as_piston_block();
                let view = piston::TriggerView {
                    neighbor_signal: self.piston_has_neighbor_signal(ev.pos, dir),
                    front_moving_piston,
                    front2_moving_piston_extending_same_direction,
                    front2_block,
                };
                if let Some(actions) =
                    piston::trigger_event(sticky, dir, ev.pos, ev.event_id, view)
                {
                    let mut ok = true;
                    for &action in actions.as_slice() {
                        match action {
                            TriggerAction::MoveBlocks { extending } => {
                                if !self.execute_piston_move(ev.pos, cell.block(), sticky, dir, extending) {
                                    ok = false;
                                    break;
                                }
                            }
                            TriggerAction::SetBlock { flags } => {
                                let new_extended = ev.event_id == piston_trigger::EXTEND;
                                if flags == set_block_flags::RETRACT_BODY_TO_MOVING {
                                    self.install_moving_piston(ev.pos, MovingPiston::new(dir, false, true),
                                        cell.with_bool("extended", false), sticky, flags);
                                } else {
                                    let next =
                                        cell.with_bool("extended", new_extended);
                                    self.set_cell_with_flags(ev.pos, next, flags);
                                }
                            }
                            TriggerAction::StickyPull => {
                                self.execute_piston_move(ev.pos, cell.block(), sticky, dir, false);
                            }
                            TriggerAction::RemoveHead => {
                                let air = StateId::AIR;
                                self.set_cell_with_flags(
                                    head_pos,
                                    air,
                                    set_block_flags::RETRACT_HEAD_TO_AIR,
                                );
                            }
                            TriggerAction::FinalTick { position } => {
                                self.final_tick_moving_piston(position);
                            }
                        }
                    }
                    if ok {
                        ran += 1;
                    }
                }
            }
        }
        ran
    }

    fn install_moving_piston(&mut self, pos: BlockPos, moving: MovingPiston, carried: StateId, sticky: bool, flags: i32) {
        let state = Self::piston_part("moving_piston", moving.direction, sticky);
        self.set_cell_with_flags(pos, state, flags);
        if !self.moving_pistons.contains_key(&pos) {
            self.moving_piston_order.push(pos);
        }
        self.moving_pistons.insert(
            pos,
            MovingPistonEntry {
                pos,
                moving,
                carried,
                last_ticked: self.game_time,
            },
        );
    }

    fn piston_part(name: &str, facing: Direction, sticky: bool) -> StateId {
        let material = if sticky { "sticky" } else { "normal" };
        StateId::of(BlockId::of(name), &[("type", material), ("facing", DIRECTION[facing as usize])])
    }

    fn execute_piston_move(
        &mut self,
        piston_pos: BlockPos,
        _piston_id: BlockId,
        sticky: bool,
        facing: Direction,
        extending: bool,
    ) -> bool {
        let head_pos = facing.relative_by(piston_pos, 1);
        if !extending && matches!(self.cell(head_pos).kind(), CellState::PistonHead { .. }) {
            let air = StateId::AIR;
            self.set_cell_with_flags(head_pos, air, set_block_flags::RETRACT_HEAD_TO_AIR);
        }

        let mut resolver = Resolver::new(piston_pos, facing, extending);
        if !resolver.resolve(&*self) {
            return false;
        }
        let to_push = resolver.to_push();
        let to_destroy = resolver.to_destroy();
        let push_dir = resolver.push_direction();

        let mut map: HashMap<BlockPos, StateId> = HashMap::with_capacity(to_push.len());
        let mut orig_push_cells = Vec::with_capacity(to_push.len());
        for &p in to_push {
            let c = self.cell(p);
            orig_push_cells.push(c.clone());
            map.insert(p, c);
        }

        let mut notifications = Vec::with_capacity(to_push.len() + to_destroy.len());

        // Destroy frontier blocks first (reverse order)
        for &dpos in to_destroy.iter().rev() {
            let old = self.cell(dpos);
            let air = StateId::AIR;
            self.set_cell_with_flags(dpos, air, set_block_flags::DESTROYED_TO_AIR);
            notifications.push((dpos, old.block()));
        }

        // Move pushed blocks in reverse order into MovingPiston destinations
        for (idx, &src_pos) in to_push.iter().enumerate().rev() {
            let old_state = orig_push_cells[idx].clone();
            let dst_pos = push_dir.relative_by(src_pos, 1);
            map.remove(&dst_pos);
            self.install_moving_piston(dst_pos, MovingPiston::new(facing, extending, false),
                old_state, sticky, set_block_flags::PUSHED_TO_MOVING);
            notifications.push((dst_pos, old_state.block()));
        }

        if extending {
            map.remove(&head_pos);
            let carried = Self::piston_part("piston_head", facing, sticky);
            self.install_moving_piston(head_pos, MovingPiston::new(facing, true, true),
                carried, sticky, set_block_flags::PUSHED_TO_MOVING);
        }

        // Leftover source positions become Air
        let air = StateId::AIR;
        for (&leftover, _) in &map {
            self.set_cell_with_flags(leftover, air.clone(), set_block_flags::LEFTOVER_TO_AIR);
        }

        for (pos, block) in notifications {
            self.enqueue_update_neighbors(None, pos, block, None);
        }
        if extending {
            self.enqueue_update_neighbors(
                None,
                head_pos,
                BlockId::of("piston_head"),
                None,
            );
        }
        true
    }

    fn final_tick_moving_piston(&mut self, pos: BlockPos) {
        let Some(entry) = self.moving_pistons.remove(&pos) else {
            return;
        };
        if matches!(self.cell(pos).kind(), CellState::MovingPiston { .. }) {
            let restored = entry.carried;
            self.set_cell_with_flags(pos, restored, set_block_flags::FINAL_RESTORE);
        }
    }

    fn tick_block_entities(&mut self) -> usize {
        let order = std::mem::take(&mut self.moving_piston_order);
        let mut next_order = Vec::with_capacity(order.len());
        let mut ticked = 0usize;

        for pos in order {
            let Some(mut entry) = self.moving_pistons.remove(&pos) else {
                continue;
            };
            ticked += 1;
            entry.last_ticked = self.game_time;
            if entry.moving.progress_o < 1.0 {
                let new_progress = entry.moving.next_progress();
                self.apply_moving_piston_entity_motion(&entry, new_progress);
            }
            let finished = entry.moving.advance(false);
            if finished {
                if matches!(self.cell(pos).kind(), CellState::MovingPiston { .. }) {
                    let mut restored = entry.carried;
                    if restored.is_waterlogged_container() {
                        restored = restored.with_bool("waterlogged", false);
                    }
                    let id = restored.block();
                    self.set_cell_with_flags(pos, restored, set_block_flags::FINAL_RESTORE);
                    self.enqueue_update_neighbors(None, pos, id, None);
                }
            } else {
                next_order.push(pos);
                self.moving_pistons.insert(pos, entry);
            }
        }
        self.moving_piston_order = next_order;
        ticked
    }

    fn moving_piston_boxes(entry: &MovingPistonEntry) -> ([Aabb; 2], usize) {
        if entry.moving.is_source_piston {
            return (piston_head_boxes(entry.moving.direction), 2);
        }
        let mut boxes = [Aabb::default(); 2];
        let shape = &entry.carried.model_block().shape;
        let mut count = 0;
        for (slot, bounds) in boxes.iter_mut().zip(shape.view().grid_cells().filter_map(|(b, full)| full.then_some(b))) {
            *slot = bounds;
            count += 1;
        }
        (boxes, count)
    }

    fn collect_world_collisions(&self, bounds: Aabb, ctx: CollisionContext) -> Vec<VoxelShape> {
        let mut shapes = self.world.collisions(bounds, ctx);
        for entry in self.moving_pistons.values() {
            if !entry.moving.extending
                && entry.moving.is_source_piston
                && matches!(
                    entry.carried.piston_kind(),
                    PistonBlockKind::Piston { .. } | PistonBlockKind::StickyPiston { .. }
                )
            {
                let base = StateId::of(BlockId::of("piston"), &[("extended", "true"), ("facing", crate::basis::cell::DIRECTION[entry.moving.direction as usize])]).model_block();
                let c = &base.shape.coords;
                let base_box = Aabb::new(c[0][0], c[1][0], c[2][0], c[0][1], c[1][1], c[2][1]).moved(Vec3::new(
                    entry.pos[0] as f64,
                    entry.pos[1] as f64,
                    entry.pos[2] as f64,
                ));
                if base_box.intersects(bounds) {
                    shapes.push(VoxelShape::boxes(&[base_box]));
                }
            }
            let (local_boxes, nboxes) = Self::moving_piston_boxes(entry);
            for &lb in &local_boxes[..nboxes] {
                let shifted = piston::box_at(
                    entry.pos,
                    lb,
                    entry.moving.extending,
                    entry.moving.direction,
                    entry.moving.progress,
                );
                if shifted.intersects(bounds) {
                    shapes.push(VoxelShape::boxes(&[shifted]));
                }
            }
        }
        shapes
    }

    fn apply_moving_piston_entity_motion(
        &mut self,
        entry: &MovingPistonEntry,
        new_progress: f32,
    ) {
        let (boxes, nboxes) = Self::moving_piston_boxes(entry);
        if nboxes == 0 {
            return;
        }
        let stroke = piston::Stroke {
            position: entry.pos,
            direction: entry.moving.direction,
            extending: entry.moving.extending,
            progress: entry.moving.progress,
            distance: (new_progress - entry.moving.progress) as f64,
        };
        let moved = boxes.map(|b| stroke.bounds(b));
        let swept = moved.map(|b| stroke.swept(b));
        let query = moved[..nboxes].iter().zip(&swept).map(|(&b, &area)| b.hull(area))
            .reduce(Aabb::hull).unwrap();
        let slime = entry.carried.piston_kind() == PistonBlockKind::SlimeBlock;
        let pushes = &mut self.piston_push_scratch;
        pushes.clear();
        for (index, entity) in self.living_entities.iter().enumerate() {
            let mut body = entity.piston_body(entry.pos);
            if body.aabb.intersects(query) {
                stroke.push(index, &mut body, swept[..nboxes].iter().copied(), slime, entry.moving.is_source_piston, pushes);
            }
        }
        for push in pushes {
            let body = &mut self.living_entities[push.entity];
            if let Some(vel) = push.velocity_snap {
                body.velocity = vel;
            }
            if push.distance > 0.0 {
                body.position = body.position.plus(push.direction.vector(push.distance));
            }
        }

        // Honey block sticky drag (`moveStuckEntities`)
        let move_dir = stroke.movement();
        if entry.carried.piston_kind() == PistonBlockKind::HoneyBlock && move_dir.is_horizontal() {
            let max_y = boxes[..nboxes]
                .iter()
                .map(|b| b.max.y)
                .fold(0.0f64, f64::max);
            let stuck_box = stroke.bounds(Aabb::new(0.0, max_y, 0.0, 1.0, piston::STUCK_BOX_HEIGHT, 1.0));
            for entity in &mut self.living_entities {
                if piston::stuck_entity(true, true, stuck_box, &entity.piston_body(entry.pos)) {
                    entity.position = entity.position.plus(move_dir.vector(stroke.distance));
                }
            }
        }
    }

    pub fn spawn_falling_block(&mut self, pos: BlockPos, cell: StateId) -> usize {
        let (x, y, z) = falling::spawn(pos[0], pos[1], pos[2]);
        let (hurt, per_dist, max_dmg) = match cell.kind() {
            CellState::Falling(FallingKind::Anvil { .. }) => (
                true,
                falling::ANVIL_PER_DISTANCE,
                falling::ANVIL_MAX_DAMAGE,
            ),
            _ => (false, 0.0, 0),
        };
        let idx = self.falling_blocks.len();
        self.falling_blocks.push(FallingEntity {
            pos: Vec3::new(x, y, z),
            vel: Vec3::default(),
            time: 0,
            fall_distance: 0.0,
            on_ground: false,
            cell,
            drop_item: true,
            cancel_drop: false,
            hurt_entities: hurt,
            fall_damage_per_distance: per_dist,
            fall_damage_max: max_dmg,
            removed: false,
        });
        idx
    }

    fn run_block_tick(&mut self, pos: BlockPos, kind: BlockTickKind) {
        let cell = self.cell(pos);
        match kind {
            BlockTickKind::FallingBlock => {
                if !matches!(cell.kind(), CellState::Falling(_)) {
                    return;
                }
                let below = self.cell(Direction::Down.relative_by(pos, 1));
                let below_is_free = falling::is_free(
                    below.is_air(),
                    false,
                    matches!(below.kind(), CellState::Fluid { .. }),
                    below.rules().can_be_replaced,
                );
                if below_is_free && pos[1] >= self.min_y {
                    self.spawn_falling_block(pos, cell);
                    let air = StateId::AIR;
                    self.set_cell_with_flags(pos, air, update_flags::ALL);
                }
            }
            BlockTickKind::Button if matches!(cell.kind(), CellState::Button(_)) => {
                self.sensor_input(pos, SensorInput::Scheduled { bodies: &[], arrows: &[] });
            }
            BlockTickKind::PressurePlate if matches!(cell.kind(), CellState::PressurePlate(_)) => {
                let bodies = self.trigger_entities();
                self.sensor_input(pos, SensorInput::Scheduled { bodies: &bodies, arrows: &[] });
            }
            BlockTickKind::Button | BlockTickKind::PressurePlate => {}

            BlockTickKind::TripwireWire => {
                let triggers = self.trigger_entities();
                let mut tw =
                    Pending::new(self);
                let mut evs = Vec::new();
                world_hooks::tripwire_tick(&mut tw, pos, &triggers, &mut evs);
                self.apply_cell_events(None, &evs);
            }
            BlockTickKind::TripwireHook => {
                let mut tw =
                    Pending::new(self);
                let mut evs = Vec::new();
                world_hooks::tripwire_hook_tick(&mut tw, pos, &mut evs);
                self.apply_cell_events(None, &evs);
            }
            BlockTickKind::Scaffolding => {
                if matches!(cell.kind(), CellState::Scaffolding(_)) {
                    let next = place::scaffolding_state(self, pos, cell);
                    if !place::scaffolding_supported(next) {
                        self.spawn_falling_block(pos, cell);
                        self.set_cell_with_flags(pos, StateId::AIR, update_flags::ALL);
                    } else if next != cell {
                        self.set_cell_with_flags(pos, next, update_flags::ALL);
                    }
                }
            }
        }
    }
    fn tick_falling_blocks(&mut self) -> usize {
        let mut ticked = 0usize;
        let len = self.falling_blocks.len();
        for i in 0..len {
            if self.falling_blocks[i].removed {
                continue;
            }
            ticked += 1;
            let mut fb = self.falling_blocks[i].clone();
            if fb.cell.is_air() {
                fb.removed = true;
                self.falling_blocks[i] = fb;
                continue;
            }
            fb.time += 1;
            crate::basis::body::ITEM.gravity(&mut fb.vel, false);

            let bounds = fb.aabb();
            let wanted = fb.vel;
            let moved = if wanted.length_sqr() == 0.0 {
                wanted
            } else {
                let ctx = CollisionContext {
                    feet_y: bounds.min.y,
                    descending: false,
                    fall_distance: fb.fall_distance,
                    leather_boots: false,
                };
                let shapes = self.collect_world_collisions(bounds.expand(wanted), ctx);
                collide_with_shapes(wanted, bounds, &shapes)
            };
            fb.on_ground = crate::basis::body::settle(&mut fb.pos, &mut fb.vel, moved).below();

            let bpos = block_pos(fb.pos);
            let is_concrete_powder =
                matches!(fb.cell.kind(), CellState::Falling(FallingKind::ConcretePowder));
            let in_water = self
                .cell(bpos)
                .fluid_info(self.fast_lava)
                .is_some_and(|(k, _)| matches!(k, FlowKind::Water));

            // Entity.checkFallDamage (`(float) moved.y` cast before subtraction!)
            if !in_water && moved.y < 0.0 {
                fb.fall_distance -= (moved.y as f32) as f64;
            }
            if fb.on_ground {
                if fb.fall_distance > 0.0 && fb.hurt_entities {
                    let cells = falling::fall_distance_cells(fb.fall_distance);
                    let dmg = falling::fall_damage(cells, fb.fall_damage_per_distance, fb.fall_damage_max);
                    if dmg > 0.0 {
                        let fbb = fb.aabb();
                        for ent in &mut self.living_entities {
                            if ent.alive && !ent.spectator && ent.aabb().intersects(fbb) {
                                ent.health = (ent.health - dmg).max(0.0);
                                if ent.health == 0.0 {
                                    ent.alive = false;
                                }
                            }
                        }
                        if let CellState::Falling(FallingKind::Anvil {
                            facing_x_axis: _,
                            stage,
                        }) = fb.cell.kind()
                        {
                            let r = self.next_float();
                            if falling::anvil_degrades(cells, r) {
                                let next_stage = stage.damage();
                                if next_stage == AnvilStage::Broken {
                                    fb.cancel_drop = true;
                                } else {
                                    let next_id = match next_stage {
                                        AnvilStage::Intact => BlockId::of("anvil"),
                                        AnvilStage::Chipped => BlockId::of("chipped_anvil"),
                                        AnvilStage::Damaged => BlockId::of("damaged_anvil"),
                                        AnvilStage::Broken => BlockId::of("air"),
                                    };
                                    fb.cell = next_id.default_state().with("facing", fb.cell.get("facing").unwrap());
                                }
                            }
                        }
                    }
                }
                fb.fall_distance = 0.0;
            }

            let solidify_powder = if is_concrete_powder {
                let mut neigh_water = [false; 6];
                let dirs = [
                    Direction::Down,
                    Direction::Up,
                    Direction::North,
                    Direction::South,
                    Direction::West,
                    Direction::East,
                ];
                for (di, d) in dirs.into_iter().enumerate() {
                    let nc = self.cell(d.relative_by(bpos, 1));
                    let has_w = nc
                        .fluid_info(self.fast_lava)
                        .is_some_and(|(k, _)| matches!(k, FlowKind::Water));
                    neigh_water[di] = has_w && !nc.is_sturdy(d.opposite());
                }
                falling::concrete_powder_should_solidify(in_water, neigh_water)
            } else {
                false
            };

            let landing_cell = self.cell(bpos);
            let below_cell = self.cell(Direction::Down.relative_by(bpos, 1));
            let below_is_free = falling::is_free(
                below_cell.is_air(),
                false,
                matches!(below_cell.kind(), CellState::Fluid { .. }),
                below_cell.rules().can_be_replaced,
            );
            let ctx = LandingContext {
                on_ground: fb.on_ground,
                in_water,
                landing_is_moving_piston: matches!(
                    landing_cell.kind(),
                    CellState::MovingPiston { .. }
                ),
                cancel_drop: fb.cancel_drop,
                landing_can_be_replaced: landing_cell.is_air() || landing_cell.rules().can_be_replaced,
                carried_can_survive: self.can_survive(bpos, fb.cell),
                below_is_free,
                is_concrete_powder,
                carried_has_waterlogged: fb.cell.is_waterlogged_container(),
                landing_fluid_is_water: landing_cell
                    .fluid_info(self.fast_lava)
                    .is_some_and(|(k, _)| matches!(k, FlowKind::Water)),
                drop_item: fb.drop_item,
                entity_drops_gamerule: self.entity_drops,
                set_block_succeeded: self.in_world_bounds(bpos),
            };
            if fb.on_ground || in_water {
                fb.vel = falling::damp_landing_velocity(fb.vel);
            }
            match falling::resolve_landing(ctx) {
                LandingOutcome::Placed { flags, waterlogged } => {
                    let mut placed = if solidify_powder {
                        BlockId::of("stone").default_state()
                    } else {
                        fb.cell.clone()
                    };
                    if waterlogged && !solidify_powder {
                        placed = placed.with_bool("waterlogged", true);
                    }
                    self.set_cell_with_flags(bpos, placed, flags);
                    fb.removed = true;
                }
                LandingOutcome::DiscardCancelledNoDrop
                | LandingOutcome::PreconditionRefuse { .. }
                | LandingOutcome::SetBlockRejectedDiscard { .. } => {
                    fb.removed = true;
                }
                LandingOutcome::Airborne
                | LandingOutcome::SurviveMovingPiston
                | LandingOutcome::SetBlockRejectedRetry => {
                    if falling::discards(fb.time, bpos[1], self.min_y, self.max_y) {
                        fb.removed = true;
                    } else {
                        fb.vel = crate::basis::body::ITEM.friction_drag(fb.vel, fb.vel.y, 1.0);
                    }
                }
            }
            self.falling_blocks[i] = fb;
        }
        ticked
    }

    // ------------------------------------------------------------------------
    // Boats, Pearls, Living Entities, Crowd Push, Explosion, Combat, Player
    // ------------------------------------------------------------------------

    pub fn spawn_boat(&mut self, position: Vec3, yaw: f32) -> usize {
        let mut b = SimBoat::default();
        b.body.boat.position = position;
        b.body.boat.yaw = yaw;
        let idx = self.boats.len();
        self.boats.push(b);
        idx
    }

    pub fn spawn_living(&mut self, entity: SimLivingEntity) -> usize {
        let idx = self.living_entities.len();
        self.living_entities.push(entity);
        idx
    }

    fn tick_boats(&mut self) -> usize {
        let mut ticked = 0usize;
        let query = &self.world;
        for boat in &mut self.boats {
            if boat.removed {
                continue;
            }
            ticked += 1;
            boat::tick_body(
                &mut boat.body,
                query,
                boat.controls,
                boat.server_side,
                boat.player_controlling,
                boat.apply_controls,
            );
            // `AbstractBoat.controlBoat` calls `delta.add(dx, 0.0, dz)`, turning `-0.0 + 0.0` -> `+0.0`.
            if boat.apply_controls && boat.body.boat.velocity.y == 0.0 {
                boat.body.boat.velocity.y += 0.0;
            }
        }
        ticked
    }

    fn tick_pearls(&mut self) -> usize {
        let mut ticked = 0usize;
        let targets: Vec<PearlEntityTarget> = self
            .living_entities
            .iter()
            .enumerate()
            .filter(|(_, e)| e.alive && !e.spectator)
            .map(|(i, e)| PearlEntityTarget {
                id: i as u64,
                aabb: e.aabb(),
                can_hit: true,
            })
            .collect();
        for p in &mut self.pearls {
            if p.removed {
                continue;
            }
            ticked += 1;
            let owner_ok = p
                .owner_idx
                .is_some_and(|idx| self.living_entities.get(idx).is_some_and(|e| e.alive));
            if let Some(landing) = pearl::pearl_tick(&self.world, &mut p.state, &targets, owner_ok)
            {
                if let Some(idx) = p.owner_idx {
                    if let Some(owner) = self.living_entities.get_mut(idx) {
                        owner.position = landing.teleport_pos;
                        owner.velocity = landing.owner_velocity(owner.velocity);
                        if landing.reset_fall_distance {
                            owner.fall_distance = 0.0;
                        }
                        owner.health = (owner.health - landing.damage).max(0.0);
                        if owner.health == 0.0 {
                            owner.alive = false;
                        }
                    }
                }
                p.removed = true;
            }
        }
        ticked
    }

    fn tick_living_and_crowd_push(&mut self) -> usize {
        let living_len = self.living_entities.len();
        let active_boats: Vec<usize> = self
            .boats
            .iter()
            .enumerate()
            .filter_map(|(bi, b)| (!b.removed).then_some(bi))
            .collect();
        if living_len == 0 {
            return 0;
        }

        let mut cram_events = 0usize;
        let max_cram = self.max_entity_cramming;
        let mut crowd_idx = std::mem::take(&mut self.crowd_index);
        let mut contacts = Vec::with_capacity(living_len + active_boats.len());
        let mut neighbor_idx_scratch = Vec::new();
        let mut neighbor_pairs = Vec::new();

        for i in 0..living_len {
            {
                let e = &self.living_entities[i];
                if !e.alive || e.spectator {
                    continue;
                }
                if !e.no_physics && e.apply_gravity {
                    let was_on_ground = e.on_ground;
                    let bounds = e.aabb();
                    let wanted = e.velocity;
                    let moved = if wanted.length_sqr() == 0.0 {
                        wanted
                    } else {
                        let ctx = CollisionContext {
                            feet_y: bounds.min.y,
                            descending: false,
                            fall_distance: e.fall_distance,
                            leather_boots: false,
                        };
                        let shapes = self.collect_world_collisions(bounds.expand(wanted), ctx);
                        collide_with_shapes(wanted, bounds, &shapes)
                    };
                    let em = &mut self.living_entities[i];
                    em.on_ground = crate::basis::body::settle(&mut em.position, &mut em.velocity, moved).below();
                    // The default block friction 0.6 under it.
                    let row = crate::basis::body::LIVING;
                    em.velocity = row.after_move(em.velocity, if was_on_ground { 0.6 } else { 1.0 }, |v| v.y -= row.gravity);
                }
            }

            // Per-entity `pushEntities` in spawn order (matching `ServerLevel` sequential tick).
            contacts.clear();
            for e in &self.living_entities {
                contacts.push(e.as_contact_entity());
            }
            for &bi in &active_boats {
                let b = &self.boats[bi].body.boat;
                contacts.push(ContactEntity::boat(b.position, b.velocity));
            }
            crowd_idx.rebuild(&contacts);
            crowd_idx.query_pushable(&contacts, i, &mut neighbor_idx_scratch);
            if !neighbor_idx_scratch.is_empty() {
                neighbor_pairs.clear();
                for &j in &neighbor_idx_scratch {
                    neighbor_pairs.push((contacts[j], false));
                }
                let rand4 = self.next_int_4();
                let mut me = contacts[i];
                if let Some(dmg) = crate::entity_contact::push_entities(
                    &mut me,
                    &mut neighbor_pairs,
                    max_cram,
                    rand4,
                ) {
                    let e = &mut self.living_entities[i];
                    e.health = (e.health - dmg).max(0.0);
                    if e.health == 0.0 {
                        e.alive = false;
                    }
                    cram_events += 1;
                }
                self.living_entities[i].velocity = me.velocity;
                for (k, &j) in neighbor_idx_scratch.iter().enumerate() {
                    if j < living_len {
                        self.living_entities[j].velocity = neighbor_pairs[k].0.velocity;
                    } else {
                        let bi = active_boats[j - living_len];
                        self.boats[bi].body.boat.velocity = neighbor_pairs[k].0.velocity;
                    }
                }
            }
        }

        self.crowd_index = crowd_idx;
        cram_events
    }

    // ------------------------------------------------------------------------
    // Interactive & placement entry points (reusing place, interact, world_hooks, mining)
    // ------------------------------------------------------------------------

    pub fn pull_lever(&mut self, pos: BlockPos) -> (bool, DrainStats) {
        let CellState::Lever(lever) = self.cell(pos).kind() else {
            return (false, DrainStats::default());
        };
        let stats = self.with_neighbor_queue(|sim, queue| {
            for event in interact::lever_events(pos, lever) {
                sim.apply_redstone_event(queue, event);
            }
        });
        (!lever.powered, stats)
    }

    fn apply_redstone_event(&mut self, queue: &mut NeighborQueue<BlockId>, event: RedstoneEvent) {
        match event {
            RedstoneEvent::SetBlock { pos, flags, open, powered, .. } => {
                let mut next = self.cell(pos).with_bool("powered", powered);
                if let Some(open) = open {
                    next = next.with_bool("open", open);
                }
                self.apply_set_cell(Some(queue), pos, next, i32::from(flags), update_flags::DEFAULT_LIMIT);
            }
            RedstoneEvent::UpdateNeighborsAt { pos, source_id } => {
                queue.update_neighbors_except(pos, source_id, None);
            }
            RedstoneEvent::ScheduleWaterTick { pos, delay } => {
                self.schedule_fluid_tick(pos, FluidTickKind::Water, delay);
            }
            _ => {}
        }
    }
    pub fn sensor_input(
        &mut self, pos: BlockPos, input: SensorInput<'_>,
    ) -> (Option<ButtonUseResult>, Vec<CellEvent>) {
        let mut events = Vec::new();
        let result = world_hooks::sensor_events(self.cell(pos), pos, input, &mut events);
        self.apply_cell_events(None, &events);
        (result, events)
    }
    fn apply_cell_events(
        &mut self, mut queue: Option<&mut NeighborQueue<BlockId>>, events: &[CellEvent],
    ) {
        for &event in events {
            match event {
                CellEvent::SetBlock { pos, flags, state } => {
                    if let Some(queue) = queue.as_deref_mut() {
                        self.apply_set_cell(Some(queue), pos, state, flags, update_flags::DEFAULT_LIMIT);
                    } else {
                        self.set_cell_with_flags(pos, state, flags);
                    }
                }
                CellEvent::DestroyBlock { pos, drop } => {
                    self.destroy_block(pos, drop);
                }
                CellEvent::UpdateNeighborsAt { pos, source_id } => {
                    self.enqueue_update_neighbors(queue.as_deref_mut(), pos, source_id, None);
                }
                CellEvent::ScheduleTick { pos, block_id, delay } => {
                    let kind = match block_id.name() {
                        "tripwire_hook" => BlockTickKind::TripwireHook,
                        "tripwire" => BlockTickKind::TripwireWire,
                        name if name.ends_with("_button") => BlockTickKind::Button,
                        name if name.ends_with("_pressure_plate") => BlockTickKind::PressurePlate,
                        other => unreachable!("unsupported scheduled cell event: {other}"),
                    };
                    self.schedule_block_tick(pos, kind, delay);
                }
                CellEvent::ScheduleFluidTick { pos, fluid, delay } => {
                    let kind = if fluid == BucketContent::Lava { FluidTickKind::Lava } else { FluidTickKind::Water };
                    self.schedule_fluid_tick(pos, kind, delay);
                }
                _ => {}
            }
        }
    }

    pub fn empty_bucket_at(
        &mut self,
        content: BucketContent,
        pos: BlockPos,
        hit: Option<(BlockPos, Direction)>,
        is_sneaking: bool,
    ) -> bool {
        self.empty_bucket(pos, content, hit, is_sneaking).0
    }

    pub fn empty_bucket(
        &mut self, pos: BlockPos, content: BucketContent,
        hit: Option<(BlockPos, Direction)>, is_sneaking: bool,
    ) -> (bool, Vec<CellEvent>) {
        let mut events = Vec::new();
        let ok = world_hooks::bucket_empty_contents(self, self.water_evaporates, content, pos, hit, is_sneaking, false, &mut events);
        self.apply_cell_events(None, &events);
        (ok, events)
    }

    pub fn pickup_bucket(&mut self, pos: BlockPos) -> (Option<(BucketStack, BucketSound)>, Vec<CellEvent>) {
        let mut events = Vec::new();
        let result = world_hooks::bucket_pickup_block(self, pos, &mut events);
        self.apply_cell_events(None, &events);
        (result, events)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn use_bucket(
        &mut self, held: BucketStack, hit: BlockHitResult, may_interact: bool,
        may_use_item_at_offset: bool, is_sneaking: bool, has_infinite_materials: bool,
        inventory_contains_result: bool, inventory_can_add_result: bool, is_client_side: bool,
    ) -> (BucketUseResult, Vec<CellEvent>) {
        let mut events = Vec::new();
        let result = world_hooks::bucket_use(self, self.water_evaporates, held, hit, may_interact,
            may_use_item_at_offset, is_sneaking, has_infinite_materials, inventory_contains_result,
            inventory_can_add_result, is_client_side, &mut events);
        self.apply_cell_events(None, &events);
        (result, events)
    }


    fn trigger_entities(&self) -> Vec<TriggerEntity> {
        self.living_entities.iter().filter(|entity| entity.alive)
            .map(SimLivingEntity::as_trigger_entity).collect()
    }

    fn check_world_hooks(&mut self) {
        let triggers = self.trigger_entities();
        if !triggers.is_empty() {
            let plates: Vec<BlockPos> = self.pressure_plate_positions.iter().copied().collect();
            for p in plates {
                self.sensor_input(p, SensorInput::Contact { bodies: &triggers, arrows: &[], client: false });
            }

            let wires: Vec<BlockPos> = self.tripwire_positions.iter().copied().collect();
            for w in wires {
                if let CellState::TripwireWire(wire_st) = self.cell(w).kind() {
                    let box_w = wire_st
                        .shape()
                        .moved(Vec3::block_corner(w));
                    for &tr in &triggers {
                        if tr.bbox.intersects(box_w) {
                            let mut tw = Pending::new(self);
                            let mut evs = Vec::new();
                            world_hooks::tripwire_entity_inside(&mut tw, w, false, tr, &mut evs);
                            self.apply_cell_events(None, &evs);
                        }
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // Unified `ServerLevel.tick` phase loop
    // ------------------------------------------------------------------------

    /// Executes one full Mojang 26.2 server tick in exact `SERVER_TICK_PHASES` order:
    /// 1. `game_time += 1` (`tickTime`)
    /// 2. `BlockTicks` (`MAX_TICKS_PER_TICK` cap)
    /// 3. `FluidTicks` (`MAX_TICKS_PER_TICK` cap)
    /// 4. `BlockEvents` (pistons)
    /// 5. `Entities` (falling blocks, boats, pearls, living/crowd push, plate/tripwire hooks)
    /// 6. `BlockEntities` (moving pistons)
    ///
    /// Phases 2 and 3 are the world's own calendar read once each: `collect_due` gathered a whole
    /// phase before any of its ticks ran, so a turn scheduled *by* a tick — even with a delay of
    /// zero — waits for the next tick, exactly as the jar's two `collect_due` calls did.
    pub fn step_tick(&mut self) -> WorldTick {
        self.game_time += 1;
        let gt = self.game_time;
        let now = gt.max(0) as u64;

        self.handling_tick = true;
        let mut scratch = std::mem::take(&mut self.turn_scratch);

        // Phase 1: the cells' own turns (the jar's `blockTicks` column).
        self.calendar.due_class_into(Class::Cell, now, MAX_TICKS_PER_TICK, &mut scratch);
        let block_ticks_ran = scratch.len();
        for c in &scratch {
            self.run_turn(c.cause);
        }

        // Phase 2: the fluid's turns (the jar's `fluidTicks` column).
        self.calendar.due_class_into(Class::Fluid, now, MAX_TICKS_PER_TICK, &mut scratch);
        let fluid_ticks_ran = scratch.len();
        for c in &scratch {
            self.run_turn(c.cause);
        }
        self.turn_scratch = scratch;
        self.handling_tick = false;

        // Phase 3: BlockEvents (pistons)
        let block_events_ran = self.run_block_events();

        // Phase 4: Entities
        let falling_blocks_ticked = self.tick_falling_blocks();
        let boats_ticked = self.tick_boats();
        let pearls_ticked = self.tick_pearls();
        let crowd_cram_damage_events = self.tick_living_and_crowd_push();
        self.check_world_hooks();

        // Phase 5: BlockEntities (moving pistons)
        let block_entities_ticked = self.tick_block_entities();

        WorldTick {
            game_time: gt,
            block_ticks_ran,
            fluid_ticks_ran,
            block_events_ran,
            block_entities_ticked,
            falling_blocks_ticked,
            boats_ticked,
            pearls_ticked,
            crowd_cram_damage_events,
            neighbor_stats: DrainStats::default(),
        }
    }

    /// One turn the calendar handed over. The entry has already left its column (the wheel spends it
    /// as it drains), so a rule that re-schedules the same cell inside this call is accepted — the
    /// jar's own order, where `LevelChunkTicks.poll` releases the `(kind, pos)` key before the tick
    /// body runs.
    fn run_turn(&mut self, cause: CellCause) {
        match cause.machine {
            Machine::Block(kind) => self.run_block_tick(cause.pos, kind),
            Machine::Fluid(kind) => self.run_fluid_tick(cause.pos, kind),
        }
    }

    /// Nothing in this world is observed per tick: no body in flight, no piston moving, no queued
    /// block event, no plate or tripwire asked. Only then is a tick *derived* instead of run — a
    /// tick is where a body's motion is observed (`map/detail/engine.md`, ES 14), and a run of them
    /// with nothing in it is one comparison on the calendar, not a tick.
    pub fn quiescent(&self) -> bool {
        self.falling_blocks.is_empty()
            && self.boats.is_empty()
            && self.pearls.is_empty()
            && self.living_entities.is_empty()
            && self.moving_pistons.is_empty()
            && self.block_events.is_empty()
    }

    /// Advance to `game_time == tick` and report how many ticks were actually **stepped**.
    ///
    /// This is the calendar's `k = Δt` face, and the reason to hold a calendar at all: while the
    /// world is [`quiescent`](SimWorld::quiescent) the ticks before the next turn change nothing but
    /// the clock, so the clock goes to the turn and the turns run exactly once. The number returned
    /// is the cost — it follows the world's events, never its span, and the caller can hold it to
    /// that.
    ///
    /// A world that is not quiescent steps every tick, because there the tick *is* the behaviour
    /// being observed. That is the exactness class talking, not a fallback.
    pub fn run_to(&mut self, tick: i64) -> u64 {
        let mut stepped = 0;
        while self.game_time < tick {
            if self.quiescent() {
                match self.calendar.earliest().map(|(_, c)| c.at as i64) {
                    // Nothing owed, ever: the state at `tick` is the state now.
                    None => {
                        self.game_time = tick;
                        break;
                    }
                    // Nothing owed before `tick`: likewise.
                    Some(at) if at > tick => {
                        self.game_time = tick;
                        break;
                    }
                    // A turn at `at`: the ticks in between change nothing, so go to the tick before
                    // it and let `step_tick` be the one that reaches it.
                    Some(at) if at > self.game_time => self.game_time = at - 1,
                    // A turn owed now or in the past (a capped phase left it owed): run it.
                    Some(_) => {}
                }
            }
            self.step_tick();
            stepped += 1;
        }
        stepped
    }
}

// ============================================================================
// 6. Subsystems sharing the canonical world
// ============================================================================

impl<W: World> WorldMut for SimWorld<'_, W> {
    fn cell(&self, pos: BlockPos) -> StateId { SimWorld::cell(self, pos) }

    fn set_flags(&mut self, pos: BlockPos, state: StateId, flags: i32) {
        self.set_cell_with_flags(pos, state, flags);
    }

    /// The edit a rule makes: shape and neighbours.
    fn set(&mut self, pos: BlockPos, state: StateId) {
        self.set_flags(pos, state, update_flags::ALL);
    }

    /// `Level.getMinY`/`getMaxY`/`getLogicalHeight`: a vanilla dimension's logical height is its
    /// height span, and the base world carries only `getMinY`.
    fn dims(&self) -> DimensionHeightBounds {
        DimensionHeightBounds { min_y: self.min_y, max_y: self.max_y, logical_height: self.max_y - self.min_y + 1 }
    }

    fn has_scheduled_tick(&self, pos: BlockPos, block: BlockId) -> bool {
        let kind = match block.name() {
            "tripwire_hook" => BlockTickKind::TripwireHook,
            "tripwire" => BlockTickKind::TripwireWire,
            _ => return false,
        };
        // The entry is the queue: a machine that still owes a turn is a machine that is scheduled.
        self.machine_handle(pos, Machine::Block(kind)).is_some_and(|h| self.owed(h))
    }
}

impl<W: World> PistonWorld for SimWorld<'_, W> {
    fn block(&self, position: BlockPos) -> PistonBlock {
        self.cell(position).as_piston_block()
    }
    fn min_y(&self) -> i32 {
        self.min_y
    }
    fn max_y(&self) -> i32 {
        self.max_y
    }
}

/// The world a rule edits while it runs: its own writes,
/// over the sim's cells. The sim then applies the rule's events with their update flags.
struct Pending<'s, 'a, W: World> {
    sim: &'s SimWorld<'a, W>,
    pending: HashMap<BlockPos, StateId>,
}

impl<'s, 'a, W: World> Pending<'s, 'a, W> {
    fn new(sim: &'s SimWorld<'a, W>) -> Self {
        Self { sim, pending: HashMap::new() }
    }
}

impl<W: World> WorldMut for Pending<'_, '_, W> {
    fn cell(&self, pos: BlockPos) -> StateId {
        self.pending.get(&pos).copied().unwrap_or_else(|| self.sim.cell(pos))
    }
    fn set(&mut self, pos: BlockPos, cell: StateId) {
        self.pending.insert(pos, cell);
    }
    fn has_scheduled_tick(&self, pos: BlockPos, block: BlockId) -> bool {
        self.sim.has_scheduled_tick(pos, block)
    }
}

fn piston_head_boxes(facing: Direction) -> [Aabb; 2] {
    let plate = Aabb::unit_face(facing, 0.25);
    let arm = match facing {
        Direction::Down => Aabb::new(0.375, 0.25, 0.375, 0.625, 1.25, 0.625),
        Direction::Up => Aabb::new(0.375, -0.25, 0.375, 0.625, 0.75, 0.625),
        Direction::North => Aabb::new(0.375, 0.375, 0.25, 0.625, 0.625, 1.25),
        Direction::South => Aabb::new(0.375, 0.375, -0.25, 0.625, 0.625, 0.75),
        Direction::West => Aabb::new(0.25, 0.375, 0.375, 1.25, 0.625, 0.625),
        Direction::East => Aabb::new(-0.25, 0.375, 0.375, 0.75, 0.625, 0.625),
    };
    [plate, arm]
}

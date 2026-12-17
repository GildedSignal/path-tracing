//! Interaction reach, eye ray / clip, and synchronous redstone interaction laws (26.2).
//!
//! Three generators and no kernel of its own: `body` is the eye and the box it sits on (the poses'
//! dimensions, the eye height, the interpolation that is not the position), `ray` is the look (a
//! direction's order by nearest, the reach's box-to-point distance, the clip), and `cell` is what
//! the hand meets (the direction algebra on the grid, the attachment faces, a source's `Power`
//! row, and the four openables as one rule with a class column).
//!
//! A fourth section is the hand itself, `use on`: [`UseOnContext`] is the click and the two player
//! facts a use rule reads, and [`HandUse`] is what the click answers — refused, answered, a
//! mechanism the law already holds (a lever's pull, a trigger's press), or the one write a family
//! makes with its own flags, its own tick and its own draw. A bed and a respawn anchor are not
//! `CellState` families yet, so their rows are their own functions and a caller picks by block.
//!
//! A fifth is the hand in the air, `use`: [`HeldItem`] is the components of the stack and
//! [`UseStart`] is what the click starts — the countdown `items` counts, the item's own instant
//! answer, or nothing at all. The block the hand is on answers first (`ServerPlayerGameMode`), then
//! the item does, and the two never read each other.

use crate::basis::cell::{StateId, DIRECTION};
use crate::cell_state::CellState;
use crate::{Aabb, BlockPos, Vec3};

/// `Player.DEFAULT_BLOCK_INTERACTION_RANGE` (`Attributes.BLOCK_INTERACTION_RANGE` base).
pub const DEFAULT_BLOCK_INTERACTION_RANGE: f64 = 4.5;
/// `ServerPlayer.CREATIVE_BLOCK_INTERACTION_RANGE_MODIFIER` (`ADD_VALUE`).
pub const CREATIVE_BLOCK_INTERACTION_RANGE_MODIFIER: f64 = 0.5;
/// Server-side tolerance passed to `isWithinBlockInteractionRange` by both
/// `ServerGamePacketListenerImpl.handleUseItemOn` and `ServerPlayerGameMode.handleBlockBreakAction`.
pub const SERVER_INTERACTION_RANGE_TOLERANCE: f64 = 1.0;

pub use crate::neighbor::Direction;

impl Direction {
    /// `Direction.BY_2D_DATA` order (`[SOUTH, WEST, NORTH, EAST]`).
    pub const BY_2D: [Self; 4] = [Self::South, Self::West, Self::North, Self::East];

    pub const fn clock_wise(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
            Self::Down | Self::Up => panic!("unable to get Y-rotated facing of vertical direction"),
        }
    }

    pub const fn counter_clock_wise(self) -> Self {
        match self {
            Self::North => Self::West,
            Self::West => Self::South,
            Self::South => Self::East,
            Self::East => Self::North,
            Self::Down | Self::Up => panic!("unable to get CCW facing of vertical direction"),
        }
    }

    pub const fn relative(self, pos: BlockPos) -> BlockPos {
        let [dx, dy, dz] = self.step();
        [pos[0] + dx, pos[1] + dy, pos[2] + dz]
    }

    /// `Direction.fromYRot(double)`.
    pub fn from_y_rot(yaw: f64) -> Self {
        let idx = ((yaw / 90.0 + 0.5).floor() as i32) & 3;
        Self::BY_2D[idx as usize]
    }

    /// `Direction.getApproximateNearest(double, double, double)`.
    pub fn get_approximate_nearest(x: f64, y: f64, z: f64) -> Self {
        Self::get_approximate_nearest_f32(x as f32, y as f32, z as f32)
    }

    /// `Direction.getApproximateNearest(float, float, float)` (`@0-95`).
    pub fn get_approximate_nearest_f32(x: f32, y: f32, z: f32) -> Self {
        let mut best = Self::North;
        let mut best_dot = f32::from_bits(1); // Float.MIN_VALUE = 1.4E-45f
        for dir in Self::ALL {
            let [nx, ny, nz] = dir.step();
            let dot = x * (nx as f32) + y * (ny as f32) + z * (nz as f32);
            if dot > best_dot {
                best_dot = dot;
                best = dir;
            }
        }
        best
    }

    /// `Direction.orderedByNearest(Entity)` (`@0-291`) using `Mth.sin`/`cos` table.
    pub fn ordered_by_nearest(pitch: f32, yaw: f32) -> [Self; 6] {
        let f = pitch * 0.017453292f32;
        let g = -yaw * 0.017453292f32;
        let h = crate::math::sin(f as f64);
        let i = crate::math::cos(f as f64);
        let j = crate::math::sin(g as f64);
        let k = crate::math::cos(g as f64);
        let flag = j > 0.0f32;
        let flag1 = h < 0.0f32;
        let flag2 = k > 0.0f32;
        let f2 = if flag { j } else { -j };
        let f3 = if flag1 { -h } else { h };
        let f4 = if flag2 { k } else { -k };
        let f5 = f2 * i;
        let f6 = f4 * i;
        let dx = if flag { Self::East } else { Self::West };
        let dy = if flag1 { Self::Up } else { Self::Down };
        let dz = if flag2 { Self::South } else { Self::North };
        let make = |a: Self, b: Self, c: Self| [a, b, c, c.opposite(), b.opposite(), a.opposite()];
        if f2 > f4 {
            if f3 > f5 {
                make(dy, dx, dz)
            } else if f6 > f3 {
                make(dx, dz, dy)
            } else {
                make(dx, dy, dz)
            }
        } else if f3 > f6 {
            make(dy, dz, dx)
        } else if f5 > f3 {
            make(dz, dx, dy)
        } else {
            make(dz, dy, dx)
        }
    }
}

/// All `Avatar.POSES` entries in 26.2 (`Pose.CRAWLING` does not exist; dry-land crawl is `Swimming`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityPose {
    Standing,
    Sleeping,
    FallFlying,
    Swimming,
    SpinAttack,
    Crouching,
    Dying,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoseDimensions {
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
}

/// `Avatar.POSES` (`@21-177`) + `SLEEPING_DIMENSIONS`.
pub const fn pose_dimensions(pose: EntityPose) -> PoseDimensions {
    match pose {
        EntityPose::Standing => PoseDimensions { width: 0.6, height: 1.8, eye_height: 1.62 },
        EntityPose::Sleeping => PoseDimensions { width: 0.2, height: 0.2, eye_height: 0.2 },
        EntityPose::FallFlying | EntityPose::Swimming | EntityPose::SpinAttack => {
            PoseDimensions { width: 0.6, height: 0.6, eye_height: 0.4 }
        }
        EntityPose::Crouching => PoseDimensions { width: 0.6, height: 1.5, eye_height: 1.27 },
        EntityPose::Dying => PoseDimensions { width: 0.2, height: 0.2, eye_height: 1.62 },
    }
}

/// `Entity.getEyePosition()` (`@0-19`): uses the cached `eye_height` field.
pub fn get_eye_position(pos: Vec3, eye_height: f32) -> Vec3 {
    Vec3::new(pos.x, pos.y + eye_height as f64, pos.z)
}

/// `Entity.getEyePosition(float partial)` (`@0-62`).
pub fn get_eye_position_lerp(prev_pos: Vec3, pos: Vec3, eye_height: f32, partial: f32) -> Vec3 {
    let p = partial as f64;
    let x = prev_pos.x + p * (pos.x - prev_pos.x);
    let y = prev_pos.y + p * (pos.y - prev_pos.y) + eye_height as f64;
    let z = prev_pos.z + p * (pos.z - prev_pos.z);
    Vec3::new(x, y, z)
}

/// `AABB.distanceToSqr(Vec3)` (`@0-86`): per-axis `max(max(min - c, c - max), 0)` then sum of squares.
pub fn aabb_distance_to_sqr(aabb: Aabb, point: Vec3) -> f64 {
    let dx = (aabb.min.x - point.x).max(point.x - aabb.max.x).max(0.0);
    let dy = (aabb.min.y - point.y).max(point.y - aabb.max.y).max(0.0);
    let dz = (aabb.min.z - point.z).max(point.z - aabb.max.z).max(0.0);
    dx * dx + dy * dy + dz * dz
}

/// `Player.isWithinBlockInteractionRange(BlockPos, double)` (`@0-37`):
/// strict `<` after adding `tolerance` before squaring.
pub fn is_within_block_interaction_range(
    eye_pos: Vec3,
    block_interaction_range: f64,
    pos: BlockPos,
    tolerance: f64,
) -> bool {
    let d = block_interaction_range + tolerance;
    let box_pos = Aabb::new(
        pos[0] as f64,
        pos[1] as f64,
        pos[2] as f64,
        (pos[0] + 1) as f64,
        (pos[1] + 1) as f64,
        (pos[2] + 1) as f64,
    );
    aabb_distance_to_sqr(box_pos, eye_pos) < d * d
}

pub use crate::basis::ray::{clip as clip_blocks, clip_shape as clip_voxel_shape, BlockHitResult, ClipFluidMode};

/// `BlockPlaceContext.getNearestLookingDirections()` (`@0-69`):
/// `Direction.orderedByNearest`, rotating `clicked_face.opposite()` to index 0 when `!replace_clicked`.
pub fn nearest_looking_directions(
    pitch: f32,
    yaw: f32,
    clicked_face: Direction,
    replace_clicked: bool,
) -> [Direction; 6] {
    let mut dirs = Direction::ordered_by_nearest(pitch, yaw);
    if replace_clicked {
        return dirs;
    }
    let opp = clicked_face.opposite();
    let mut idx = 0;
    while idx < dirs.len() && dirs[idx] != opp {
        idx += 1;
    }
    if idx > 0 && idx < dirs.len() {
        dirs.copy_within(0..idx, 1);
        dirs[0] = opp;
    }
    dirs
}

pub use crate::basis::cell::BlockId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachFace {
    Floor,
    Wall,
    Ceiling,
}

impl AttachFace {
    pub(crate) const fn connected_direction(self, facing: Direction) -> Direction {
        match self {
            Self::Ceiling => Direction::Down,
            Self::Floor => Direction::Up,
            Self::Wall => facing,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorHalf {
    Lower,
    Upper,
}

/// A redstone source row: `.0` is the signal every side sees (`getSignal`/`ownSignal`), `.1` the
/// one face `getDirectSignal` answers on (`None`: no face, so no direct signal). A lever, a
/// button, a pressure plate and a tripwire hook are this row with a different `(signal, face)`;
/// only the face expression is theirs.
pub type Power = (u8, Option<Direction>);

/// `getDirectSignal(d)` of a [`Power`] row: `.0` when `Some(d) == .1`, otherwise `0`.
pub const fn direct(power: Power, dir: Direction) -> u8 {
    match power.1 {
        Some(face) => crate::redstone::signal_on_face(power.0, face, dir),
        None => 0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeverState {
    pub block_id: BlockId,
    pub face: AttachFace,
    pub facing: Direction,
    pub powered: bool,
}

impl LeverState {
    /// `FaceAttachedHorizontalDirectionalBlock.getConnectedDirection` (`@132-154`).
    pub const fn connected_direction(self) -> Direction {
        self.face.connected_direction(self.facing)
    }

    /// `LeverBlock.updateNeighbours`: support cell is `pos.relative(getConnectedDirection(state).opposite())`.
    pub const fn support_pos(self, pos: BlockPos) -> BlockPos {
        self.connected_direction().opposite().relative(pos)
    }

    /// `LeverBlock`'s row: `15` when powered, from `getConnectedDirection`.
    pub const fn power(self) -> Power {
        (crate::redstone::binary_signal(self.powered), Some(self.connected_direction()))
    }

    /// `LeverBlock.getSignal` (`@0-22`): `15` to all sides when powered.
    pub const fn signal(self) -> u8 { self.power().0 }

    /// `LeverBlock.getDirectSignal` (`@0-29`): `15` only toward `getConnectedDirection`.
    pub const fn direct_signal(self, dir: Direction) -> u8 { direct(self.power(), dir) }
}

/// The four openables, which are one rule with four rows: a cell, a cause, and an ordered
/// write. The class names the sound a change makes; it is also the fence gate alone that
/// writes before it plays (`FenceGateBlock.neighborChanged` against `DoorBlock` and
/// `TrapDoorBlock`, which play first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenableClass {
    Door,
    TrapDoor,
    FenceGate,
    Lever,
}

/// Whether a change's own sound costs the level's random: `DoorBlock`, `TrapDoorBlock` and
/// `FenceGateBlock` `playSound` pass `0.9f + 0.1f * level.getRandom().nextFloat()` as the pitch,
/// one `nextFloat` (one LCG step) every time they open or close; `LeverBlock.playSound` passes a
/// constant and draws nothing. Nothing on the server hears the pitch — the trace reads the draw.
#[inline]
pub const fn sound_draws(class: OpenableClass) -> bool {
    !matches!(class, OpenableClass::Lever)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedstoneEvent {
    SetBlock {
        pos: BlockPos,
        flags: u8,
        open: Option<bool>,
        powered: bool,
        waterlogged: Option<bool>,
    },
    UpdateNeighborsAt {
        pos: BlockPos,
        source_id: BlockId,
    },
    /// `open` is the state's own field under the class's name: `OPEN` for a door, trapdoor
    /// or gate, `ACTIVATED` for a lever. `apply_redstone_event` spends the level's random on
    /// the class's pitch ([`sound_draws`]) and nothing else; the sound itself
    /// leaves no output the trace carries.
    Sound {
        pos: BlockPos,
        class: OpenableClass,
        open: bool,
    },
    ScheduleWaterTick {
        pos: BlockPos,
        delay: u32,
    },
}

/// Door, gate and trapdoor share the powered/open write. Their feedback and
/// trapdoor water tick keep the order of the individual Mojang calls.
pub(crate) fn openable_events(
    cell: StateId, pos: BlockPos, source: BlockId, has_signal: impl Fn(BlockPos) -> bool,
) -> [Option<RedstoneEvent>; 3] {
    let (class, old_power, old_open, waterlogged, other_half) = match cell.kind() {
        CellState::Door(door) if source != door.block_id => {
            let side = if door.half == DoorHalf::Lower { Direction::Up } else { Direction::Down };
            (OpenableClass::Door, door.powered, door.open, None, Some(side.relative(pos)))
        }
        CellState::TrapDoor { powered, open, waterlogged, .. } => {
            (OpenableClass::TrapDoor, powered, open, Some(waterlogged), None)
        }
        CellState::FenceGate { powered, open, .. } => (OpenableClass::FenceGate, powered, open, None, None),
        _ => return [None; 3],
    };
    let powered = has_signal(pos) || other_half.is_some_and(has_signal);
    if powered == old_power {
        return [None; 3];
    }
    let sound = (old_open != powered).then_some(RedstoneEvent::Sound { pos, class, open: powered });
    let write = Some(RedstoneEvent::SetBlock { pos, flags: 2, open: Some(powered), powered, waterlogged });
    let water = (waterlogged == Some(true)).then_some(RedstoneEvent::ScheduleWaterTick {
        pos, delay: crate::world_hooks::WATER_TICK_DELAY,
    });
    if class == OpenableClass::FenceGate { [write, sound, water] } else { [sound, write, water] }
}

pub(crate) fn lever_events(pos: BlockPos, lever: LeverState) -> [RedstoneEvent; 4] {
    let powered = !lever.powered;
    let source_id = lever.block_id;
    [
        RedstoneEvent::SetBlock { pos, flags: 3, open: None, powered, waterlogged: None },
        RedstoneEvent::UpdateNeighborsAt { pos, source_id },
        RedstoneEvent::UpdateNeighborsAt { pos: lever.support_pos(pos), source_id },
        RedstoneEvent::Sound { pos, class: OpenableClass::Lever, open: powered },
    ]
}

// ============================================================================
// 5. The hand on a block (`use on`)
// ============================================================================

/// `InteractionHand`: the two hands a click comes out of. Only a respawn anchor reads the
/// difference — it passes the click to the off hand rather than spend it ([`anchor_use_item_on`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    Main,
    Off,
}

/// `UseOnContext` (`<init> @0-31`, and the three reads a use rule makes of it): the cell the ray
/// hit, the hand it came out of, and the side (`Level.isClientSide` — the lever's first line and the
/// bed's first line).
///
/// It is not a placement context: `BlockPlaceContext extends UseOnContext` in the jar, and the law
/// keeps the two apart because a placement reads six facets of the click and a use reads none of
/// them. `look` is `getHorizontalDirection` (`@0-20`) — `Player.getDirection`, and `NORTH` for the
/// null player that method answers for (the same row [`crate::place::PlaceContext`] holds). The two
/// diode families also read `Player.getAbilities().mayBuild`, and their rows are
/// [`crate::redstone::repeater::delay_cycle`] and [`crate::redstone::comparator::cycle_mode`], which
/// take that gate as their own argument rather than keeping a second copy of it here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UseOnContext {
    pub pos: BlockPos,
    pub hand: Hand,
    pub is_client_side: bool,
    pub look: Direction,
}

impl UseOnContext {
    /// A server click out of the main hand: the ordinary case, named once.
    pub const fn server(pos: BlockPos, look: Direction) -> Self {
        Self { pos, hand: Hand::Main, is_client_side: false, look }
    }
}

/// What a cell does with a hand, `InteractionResult` reduced to the five outcomes a replay must
/// tell apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandUse {
    /// `InteractionResult.PASS`: the class refused the hand, nothing was written, and the click
    /// goes on to the item.
    Pass,
    /// `InteractionResult.CONSUME`/`SUCCESS` with nothing written: a button that is already pressed.
    Answered,
    /// `LeverBlock.pull` (`@0-66`): the toggle, both announcements and the pitchless click are
    /// [`lever_events`], so the click's whole share is to name it.
    Pull,
    /// `ButtonBlock.press` (`@0-57`) on an idle button: `world_hooks`'s trigger pulse owns the
    /// write, the announcement and the `ticksToStayPressed` it schedules.
    Press,
    /// The click's own write: `state` with `flags`, the water tick a waterlogged trapdoor now
    /// owes, and `draws` — the one `nextFloat` the class's sound spends (a door, a trapdoor and a
    /// gate pitch their click; a lever, a button, a diode and an anchor do not).
    Wrote { state: StateId, flags: u8, water_tick: Option<u32>, draws: bool },
}

/// `BlockSetType.canOpenByHand` (`@0-26`) for the members of the one set type that answers `false`:
/// `BlockSetType.IRON` (`static {} @34-79`, `canOpenByHand = 0`) is the iron door and the iron
/// trapdoor, and every other door and trapdoor in the tables is a wood or copper (`COPPER`,
/// `@82-127`, `canOpenByHand = 1`). `GOLD` is the other `false` type and no door or trapdoor uses it.
pub fn can_open_by_hand(block_id: BlockId) -> bool {
    !matches!(block_id.name(), "iron_door" | "iron_trapdoor")
}

/// `DoorBlock.useWithoutItem` (`@0-82`): a hand that may open the material toggles `OPEN` with
/// flags `10` and pitches its click; an iron door answers `PASS` before it looks at anything.
pub fn door_use(state: StateId, door: crate::place::DoorPlaceState) -> HandUse {
    if !can_open_by_hand(door.block_id) {
        return HandUse::Pass;
    }
    HandUse::Wrote { state: state.with_bool("open", !door.open), flags: 10, water_tick: None, draws: true }
}

/// `TrapDoorBlock.useWithoutItem` (`@0-26`) and its `toggle` (`@0-75`): the same material gate,
/// then the `OPEN` cycle with flags `2` — flags `2` because nothing beside a trapdoor is told, the
/// shape update is what carries the half — the water a waterlogged cell now owes
/// (`@38-50`, `Fluids.WATER.getTickDelay` = [`crate::world_hooks::WATER_TICK_DELAY`]), and the
/// pitched click.
pub fn trapdoor_use(state: StateId, open: bool, waterlogged: bool) -> HandUse {
    if !can_open_by_hand(state.block()) {
        return HandUse::Pass;
    }
    HandUse::Wrote {
        state: state.with_bool("open", !open),
        flags: 2,
        water_tick: waterlogged.then_some(crate::world_hooks::WATER_TICK_DELAY),
        draws: true,
    }
}

/// `FenceGateBlock.useWithoutItem` (`@0-186`): an open gate closes with flags `10`; a closed one
/// first turns to the player's own direction when it faces away (`@43-77`) — a gate opens away from
/// the hand that pushed it — and then opens. Either way the click is pitched, and a gate never
/// refuses a hand.
pub fn fence_gate_use(state: StateId, facing: Direction, open: bool, look: Direction) -> HandUse {
    let state = if open {
        state.with_bool("open", false)
    } else {
        let state = if facing == look.opposite() { state.with("facing", DIRECTION[look as usize]) } else { state };
        state.with_bool("open", true)
    };
    HandUse::Wrote { state, flags: 10, water_tick: None, draws: true }
}

/// The hand's table over the families `CellState` decodes. A lever pulls whatever the hand holds
/// (`LeverBlock.useWithoutItem` `@0-58` — the server pulls, the client only draws the spark), a
/// button refuses while pressed and presses when idle (`@0-32`), a door and a trapdoor answer only
/// for a material that opens by hand, and a gate answers always. Every other cell — a fence, a
/// slab, a bed, an anchor, a diode — answers nothing here and is the caller's row.
pub fn use_without_item(cell: StateId, ctx: &UseOnContext) -> HandUse {
    match cell.kind() {
        CellState::Lever(_) => HandUse::Pull,
        CellState::Button(button) if button.powered => HandUse::Answered,
        CellState::Button(_) => HandUse::Press,
        CellState::Door(door) => door_use(cell, door),
        CellState::TrapDoor { open, waterlogged, .. } => trapdoor_use(cell, open, waterlogged),
        CellState::FenceGate { facing, open, .. } => fence_gate_use(cell, facing, open, ctx.look),
        _ => HandUse::Pass,
    }
}

/// `BedPart`: the foot keeps the `FACING` and is the cell the item was used on; the head is the
/// cell that facing names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BedPart {
    Foot,
    Head,
}

/// The three fields of a bed a use reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BedState {
    pub part: BedPart,
    pub facing: Direction,
    pub occupied: bool,
}

/// The two level facts a bed's use reads off the cell it lands on, and the one body in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BedLevel {
    /// `state.is(this)` (`@45-50`): the half `FACING` names is the same bed.
    pub other_half_is_bed: bool,
    /// `EnvironmentAttributes.BED_RULE` (`@57-78`) — the level's own row, a
    /// [`crate::player::death::BedRule`] a [`crate::entity_contact::DimensionSurface`] carries; the
    /// Nether and the End explode and the overworld does not.
    pub bed_rule: crate::player::death::BedRule,
    /// `kickVillagerOutOfBed` (`@198-203`): a villager is asleep in the head's cell.
    pub villager_in_bed: bool,
}

/// `BedBlock.useWithoutItem` (`@0-240`): four answers, and the block writes nothing of its own —
/// the `OCCUPIED` bit belongs to the sleep chain, not to the click.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BedUse {
    /// `SUCCESS_SERVER`/`CONSUME` and no cell read further: the client's own line (`@4-10`) and a
    /// foot whose head is not this bed (`@45-50`).
    Nothing,
    /// `@73-180`: both halves go and a `5.0f` blast lands on the head's centre.
    Explodes { head: BlockPos, foot: BlockPos, power: f32 },
    /// `@181-219`: `OCCUPIED` — the villager in the head's box is woken, or the player is told.
    Occupied { head: BlockPos, kicked: bool },
    /// `@220-236`: `Player.startSleepInBed(head)`, and the sleep chain owns everything after it.
    Sleep { head: BlockPos },
}

/// `BedBlock.useWithoutItem` (`@0-240`), one row: the click folds to the head first, then the
/// level's bed rule explodes, then an occupied bed refuses the player, then the sleep starts.
pub fn bed_use(state: BedState, level: BedLevel, ctx: &UseOnContext) -> BedUse {
    if ctx.is_client_side {
        return BedUse::Nothing;
    }
    let head = if state.part == BedPart::Foot { state.facing.relative(ctx.pos) } else { ctx.pos };
    if state.part == BedPart::Foot && !level.other_half_is_bed {
        return BedUse::Nothing;
    }
    if level.bed_rule.explodes {
        return BedUse::Explodes {
            head,
            foot: state.facing.opposite().relative(head),
            power: crate::player::death::BAD_RESPAWN_EXPLOSION_RADIUS,
        };
    }
    if state.occupied {
        return BedUse::Occupied { head, kicked: level.villager_in_bed };
    }
    BedUse::Sleep { head }
}

/// `RespawnAnchorBlock.isRespawnFuel` (`@0-7`): glowstone, and nothing else.
pub fn anchor_is_fuel(item: &str) -> bool {
    item == "minecraft:glowstone"
}

/// `RespawnAnchorBlock.useItemOn` (`@0-70`): three answers for one click. The fuel charges the cell
/// while `canBeCharged` (`@8-11`) has room; a main hand with no fuel of its own hands the click to
/// the off hand when that one is fuel and the cell has room (`@34-66`, `PASS`); everything else is
/// `TRY_WITH_EMPTY_HAND` (`@67-70`), and the click becomes the cell's own `useWithoutItem`, which is
/// `player::death::respawn_anchor_use` — the crate's row, not a second one here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorClick {
    /// `charge` (`@0-93`): `CHARGE + 1` written with flags `3`, a `1.0` pitch and a `BLOCK_CHANGE`,
    /// and the stack spent by the caller. `player::death::respawn_anchor_charge` names the next charge.
    Charge { charges: u8 },
    /// `PASS`: the off hand is fuel and the cell has room, so its own click is asked next.
    OffHandFuel,
    /// `TRY_WITH_EMPTY_HAND`: the click becomes the anchor's own `useWithoutItem`.
    EmptyHand,
}

pub fn anchor_use_item_on(charges: u8, held_fuel: bool, off_hand_fuel: bool, ctx: &UseOnContext) -> AnchorClick {
    let next = crate::player::death::respawn_anchor_charge(charges);
    if held_fuel {
        if let Some(charges) = next {
            return AnchorClick::Charge { charges };
        }
    }
    if ctx.hand == Hand::Main && off_hand_fuel && next.is_some() {
        return AnchorClick::OffHandFuel;
    }
    AnchorClick::EmptyHand
}

// ============================================================================
// 6. The hand in the air (`use`)
// ============================================================================

/// The item components a right click reads, one field per component `Item.use` asks about:
/// `DataComponents.CONSUMABLE` (with the `FOOD` component, which `items::Consumable` carries beside
/// its countdown), `EQUIPPABLE.swappable`, `BLOCKS_ATTACKS` and `KINETIC_WEAPON`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldItem {
    pub consumable: Option<crate::items::Consumable>,
    pub swappable_equipment: bool,
    pub blocks_attacks: bool,
    pub kinetic_weapon: bool,
}

/// `Item.getUseDuration`'s one literal for an item that holds while it is raised (`@40-43`): a
/// `BLOCKS_ATTACKS` item — a shield — and a `KINETIC_WEAPON` one. It is the length of the hold, and
/// the number `LivingEntity.getTicksUsingItem` counts the warm-up of a block from.
pub const HELD_USE_TICKS: i32 = 72000;

/// What a right click in the air answers, `InteractionResult` reduced to the five outcomes a replay
/// writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseStart {
    /// `InteractionResult.FAIL` (`Consumable.startConsuming @9-12`): `items::can_consume` refused —
    /// a full belly in survival — so nothing is written and the click is spent.
    Refused,
    /// `LivingEntity.startUsingItem` (`@32`): `useItemRemaining` starts at this many ticks and
    /// `items::use_item_tick` spends one a tick. A consumable's length is its `consume_ticks`
    /// (`Item.getUseDuration @0-19`); a raised item's is [`HELD_USE_TICKS`].
    Holding { ticks: i32 },
    /// `Consumable.startConsuming`'s no-countdown branch (`@41-61`): the item is consumed on the
    /// click itself, and the finish is `items::eat`'s row.
    Consumed,
    /// `Equippable.swapWithEquipmentSlot` (`@61-69`): the click puts the item on.
    Equipped,
    /// `InteractionResult.PASS` (`@123-126`): the item has no answer and the click goes on.
    Pass,
}

/// `Item.use` (`@0-126`): the component table in the jar's order — a consumable first, behind
/// `items::can_consume`; the swappable equipment second; the two items that hold third — over
/// `Item.getUseDuration` (`@0-45`) for the hold's length. The two gates in front of the item are
/// `ServerPlayerGameMode.useItem`'s (`@0-28`): a spectator and an item whose cooldown group is
/// running both answer `PASS` before the item is asked, and both are the caller's facts.
pub fn item_use(item: HeldItem, food_level: i32, invulnerable: bool) -> UseStart {
    if let Some(consumable) = item.consumable {
        if !crate::items::can_consume(&consumable, food_level, invulnerable) {
            return UseStart::Refused;
        }
        return if consumable.consume_ticks > 0 {
            UseStart::Holding { ticks: consumable.consume_ticks }
        } else {
            UseStart::Consumed
        };
    }
    if item.swappable_equipment {
        UseStart::Equipped
    } else if item.blocks_attacks || item.kinetic_weapon {
        UseStart::Holding { ticks: HELD_USE_TICKS }
    } else {
        UseStart::Pass
    }
}

#[cfg(test)]
mod part1_tests {
    use super::*;
    use crate::FluidKind;
    use crate::world::{Block, BoxWorld, Fluid, World};

    #[test]
    fn reach_boundaries_and_pose_eye_basis() {
        // witness-run.txt:2-8 (Avatar.POSES)
        assert_eq!(pose_dimensions(EntityPose::Standing), PoseDimensions { width: 0.6, height: 1.8, eye_height: 1.62 });
        assert_eq!(pose_dimensions(EntityPose::Sleeping), PoseDimensions { width: 0.2, height: 0.2, eye_height: 0.2 });
        assert_eq!(pose_dimensions(EntityPose::FallFlying), PoseDimensions { width: 0.6, height: 0.6, eye_height: 0.4 });
        assert_eq!(pose_dimensions(EntityPose::Swimming), PoseDimensions { width: 0.6, height: 0.6, eye_height: 0.4 });
        assert_eq!(pose_dimensions(EntityPose::SpinAttack), PoseDimensions { width: 0.6, height: 0.6, eye_height: 0.4 });
        assert_eq!(pose_dimensions(EntityPose::Crouching), PoseDimensions { width: 0.6, height: 1.5, eye_height: 1.27 });
        assert_eq!(pose_dimensions(EntityPose::Dying), PoseDimensions { width: 0.2, height: 0.2, eye_height: 1.62 });

        // witness-run.txt:10-17 (Runner.java:109-147)
        let target = [0, 65, 1];
        let eye_exact = get_eye_position(Vec3::new(0.5, 64.0, -4.5), 1.62f32);
        assert!(!is_within_block_interaction_range(eye_exact, 4.5, target, 1.0));
        let eye_inside = get_eye_position(Vec3::new(0.5, 64.0, f64::from_bits(0xc011_ffff_ffff_fffc)), 1.62f32);
        assert!(is_within_block_interaction_range(eye_inside, 4.5, target, 1.0));

        // Bisection boundaries (witness-run.txt:13-15)
        for (eh, first_true, last_false) in [
            (1.62f32, 0xc011_ffff_ffff_ffffu64, 0xc012_0000_0000_0000u64),
            (1.27f32, 0xc011_ffff_ffff_ffffu64, 0xc012_0000_0000_0000u64),
            (0.4f32, 0xc011_de63_105b_c19bu64, 0xc011_de63_105b_c19cu64),
        ] {
            assert!(is_within_block_interaction_range(
                get_eye_position(Vec3::new(0.5, 64.0, f64::from_bits(first_true)), eh),
                4.5,
                target,
                1.0,
            ));
            assert!(!is_within_block_interaction_range(
                get_eye_position(Vec3::new(0.5, 64.0, f64::from_bits(last_false)), eh),
                4.5,
                target,
                1.0,
            ));
        }

        // Creative +0.5 -> 5.0 + 1.0 = 6.0 exact tie false (witness-run.txt:16-17)
        let creative_eye = get_eye_position(Vec3::new(0.5, 64.0, -5.0), 1.62f32);
        assert!(!is_within_block_interaction_range(
            creative_eye,
            DEFAULT_BLOCK_INTERACTION_RANGE + CREATIVE_BLOCK_INTERACTION_RANGE_MODIFIER,
            target,
            SERVER_INTERACTION_RANGE_TOLERANCE,
        ));

        // Vertical exact tie with tol=0 (check2-out.txt:2-3)
        let block_y = [0, 64, 0];
        let eye_y_tie = Vec3::new(0.5, 69.5, 0.5);
        assert!(!is_within_block_interaction_range(eye_y_tie, 4.5, block_y, 0.0));
        let eye_y_in = Vec3::new(0.5, f64::from_bits(0x4051_5fff_ffff_ffff), 0.5);
        assert!(is_within_block_interaction_range(eye_y_in, 4.5, block_y, 0.0));

        // Eye-basis divergence on below-band block (check2-out.txt:4-5)
        let below = [0, 61, 1];
        assert!(!is_within_block_interaction_range(
            get_eye_position(Vec3::new(0.5, 64.0, -3.5), 1.62f32),
            4.5,
            below,
            1.0,
        ));
        assert!(is_within_block_interaction_range(
            get_eye_position(Vec3::new(0.5, 64.0, -3.5), 0.4f32),
            4.5,
            below,
            1.0,
        ));
    }

    #[test]
    fn view_math_directions_and_clip_witnesses() {
        // witness-run.txt:21-27
        let v00 = crate::math::calculate_view_vector(0.0, 0.0);
        assert_eq!(v00.x.to_bits(), 0);
        assert_eq!(v00.y.to_bits(), 0x8000_0000_0000_0000); // -0.0
        assert_eq!(v00.z.to_bits(), 0x3ff0_0000_0000_0000);
        let ep = get_eye_position_lerp(Vec3::new(0.5, 64.0, 0.5), Vec3::new(0.5, 64.0, 0.5), 1.62f32, 1.0);
        assert_eq!(ep.y.to_bits(), 0x4050_67ae_1480_0000);

        // Table trig truncation at 45 deg (witness-run.txt:26, check2-out.txt:6-13)
        let d45 = -(45.0f32 * 0.017453292f32) as f64;
        assert_eq!(crate::math::sin(d45).to_bits(), 0xbf35_04f3);
        assert_eq!(crate::math::cos(d45).to_bits(), 0x3f35_0082);

        // orderedByNearest (witness-run.txt:24,27; check-adversarial.txt:25)
        // Note: LivingEntity.getViewYRot(1.0f) reads yHeadRot (`ev/bc-LivingEntity.txt:9114-9129`);
        // Runner.java:182 and Check.java set only Entity.yRot on Unsafe-allocated ServerPlayer,
        // so yHeadRot remained 0.0f in those non-zero-yaw witness rows.
        assert_eq!(
            Direction::ordered_by_nearest(0.0, 0.0),
            [Direction::South, Direction::Down, Direction::West, Direction::East, Direction::Up, Direction::North]
        );
        assert_eq!(
            Direction::ordered_by_nearest(-90.0, 0.0),
            [Direction::Up, Direction::South, Direction::West, Direction::East, Direction::North, Direction::Down]
        );
        assert_eq!(
            Direction::ordered_by_nearest(90.0, 0.0),
            [Direction::Down, Direction::South, Direction::West, Direction::East, Direction::North, Direction::Up]
        );
        // When view_yaw = 45.0, |sin(-45°)| = 0.70710677 > |cos(-45°)| = 0.707039 (`witness-run.txt:26`),
        // so orderedByNearest puts West first:
        assert_eq!(
            Direction::ordered_by_nearest(0.0, 45.0),
            [Direction::West, Direction::South, Direction::Down, Direction::Up, Direction::North, Direction::East]
        );

        // getDirection(yaw) (witness-run.txt:28-35)
        assert_eq!(Direction::from_y_rot(0.0), Direction::South);
        assert_eq!(Direction::from_y_rot(44.9f32 as f64), Direction::South);
        assert_eq!(Direction::from_y_rot(45.0), Direction::West);
        assert_eq!(Direction::from_y_rot(45.1f32 as f64), Direction::West);
        assert_eq!(Direction::from_y_rot(90.0), Direction::West);
        assert_eq!(Direction::from_y_rot(179.0), Direction::North);
        assert_eq!(Direction::from_y_rot(180.0), Direction::North);
        assert_eq!(Direction::from_y_rot(-90.0), Direction::East);

        // Clip witnesses (witness-run.txt:39-45, check-adversarial.txt:14-20)
        let mut w = BoxWorld::default();
        w.blocks.insert([0, 0, 0], Block::full());
        w.blocks.insert([1, 0, 0], Block::full());

        let clip_w = |world: &BoxWorld, from: Vec3, to: Vec3, fluid: ClipFluidMode| {
            clip_blocks(from, to, fluid, |pos| {
                let b = world.block(pos);
                let fh = if b.fluid.kind != FluidKind::Empty {
                    b.fluid.surface_height(world, pos)
                } else {
                    0.0
                };
                (&b.shape, None, fh, b.fluid.raw_amount == Some(8))
            })
        };

        assert_eq!(
            clip_w(&w, Vec3::new(0.5, 0.5, -5.0), Vec3::new(0.5, 0.5, 5.0), ClipFluidMode::None),
            BlockHitResult::Hit { pos: [0, 0, 0], face: Direction::North, location: Vec3::new(0.5, 0.5, 0.0), inside: false }
        );
        // exact shared edge x=1.0 -> (1, 0, 0) (witness-run.txt:40)
        let r2 = clip_w(&w, Vec3::new(1.0, 0.5, -5.0), Vec3::new(1.0, 0.5, 5.0), ClipFluidMode::None);
        assert_eq!(
            r2,
            BlockHitResult::Hit {
                pos: [1, 0, 0],
                face: Direction::North,
                location: Vec3::new(f64::from_bits(0x3ff0_0000_0000_0000), 0.5, 0.0),
                inside: false,
            }
        );
        // corner diagonal (witness-run.txt:42)
        assert_eq!(
            clip_w(&w, Vec3::new(-0.5, -0.5, -0.5), Vec3::new(3.5, 3.5, 3.5), ClipFluidMode::None),
            BlockHitResult::Hit { pos: [0, 0, 0], face: Direction::West, location: Vec3::new(0.0, 0.0, 0.0), inside: false }
        );
        // true miss -> backward direction (witness-run.txt:43)
        let empty_w = BoxWorld::default();
        assert_eq!(
            clip_w(&empty_w, Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0), ClipFluidMode::None),
            BlockHitResult::Miss { pos: [10, 0, 0], face: Direction::West, location: Vec3::new(10.0, 0.0, 0.0) }
        );
        // on_corner +X -> 0.001 nudge (witness-run.txt:44)
        let r6 = clip_w(&w, Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0), ClipFluidMode::None);
        assert_eq!(
            r6,
            BlockHitResult::Hit {
                pos: [0, 0, 0],
                face: Direction::West,
                location: Vec3::new(f64::from_bits(0x3f84_7ae1_47ae_147b), 0.0, 0.0),
                inside: true,
            }
        );
        // check-adversarial.txt:17-20
        let diag = Vec3::new(1.0, 0.0, 1.0).normalize();
        let miss_from = Vec3::new(0.5, 0.5, 0.5).plus(diag.scale(10.0)).scale(-1.0).plus(Vec3::new(0.5, 0.0, 0.5));
        let miss_to = Vec3::new(0.5, 0.5, 0.5).plus(diag.scale(10.0));
        assert!(matches!(
            clip_w(&empty_w, miss_from, miss_to, ClipFluidMode::None),
            BlockHitResult::Miss { face: Direction::North, .. }
        ));
        let mut w_corner = BoxWorld::default();
        w_corner.blocks.insert([0, 0, 0], Block::full());
        let len5 = clip_w(&w_corner, Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0, 0.0, 0.0), ClipFluidMode::None);
        assert_eq!(len5.location().x.to_bits(), 0x3f74_7ae1_47ae_147b);
        assert_eq!(
            clip_w(&w_corner, Vec3::new(0.0, 0.0, 0.0), Vec3::new(-5.0, 0.0, 0.0), ClipFluidMode::None),
            BlockHitResult::Miss { pos: [-5, 0, 0], face: Direction::East, location: Vec3::new(-5.0, 0.0, 0.0) }
        );
        w_corner.blocks.insert([-1, 0, 0], Block::full());
        assert!(matches!(
            clip_w(&w_corner, Vec3::new(-1.0, 0.5, -5.0), Vec3::new(-1.0, 0.5, 5.0), ClipFluidMode::None),
            BlockHitResult::Hit { pos: [-1, 0, 0], face: Direction::North, .. }
        ));

        // water_cell NONE vs ANY (witness-run.txt:45)
        let mut w_water = BoxWorld::default();
        w_water.blocks.insert([0, 0, 0], Block {
            fluid: Fluid { kind: FluidKind::Water, raw_amount: Some(8), raw_falling: Some(false), ..Fluid::default() },
            ..Block::default()
        });
        assert!(matches!(
            clip_w(&w_water, Vec3::new(0.5, 2.0, 0.5), Vec3::new(0.5, -1.0, 0.5), ClipFluidMode::None),
            BlockHitResult::Miss { face: Direction::Up, .. }
        ));
        let f_any = clip_w(&w_water, Vec3::new(0.5, 2.0, 0.5), Vec3::new(0.5, -1.0, 0.5), ClipFluidMode::Any);
        assert!(matches!(
            f_any,
            BlockHitResult::Hit { pos: [0, 0, 0], face: Direction::Up, .. }
        ));
        assert_eq!(f_any.location().y.to_bits(), 0x3fec_71c7_2000_0000);
    }
}

#[cfg(test)]
mod part6_tests {
    use super::*;
    use crate::basis::cell::DIRECTION;
    use crate::cell_state::FACE;
    use crate::{BoxWorld, sim::SimWorld};

    fn apply_openable(world: &mut SimWorld<'_, BoxWorld>, pos: BlockPos, source: BlockId, events: &mut Vec<RedstoneEvent>) {
        let cell = world.cell(pos);
        for event in openable_events(cell, pos, source, |pos| world.has_neighbor_signal(pos)).into_iter().flatten() {
            if let RedstoneEvent::SetBlock { powered, .. } = event {
                world.set_cell_raw(pos, cell.with_bool("powered", powered).with_bool("open", powered));
            }
            events.push(event);
        }
    }

    // Observe the immediate rule output before the shape wave copies a door half.
    fn pull(world: &mut SimWorld<'_, BoxWorld>, pos: BlockPos, events: &mut Vec<RedstoneEvent>) -> bool {
        let cell = world.cell(pos);
        let CellState::Lever(lever) = cell.kind() else { return false };
        for event in lever_events(pos, lever) {
            events.push(event);
            match event {
                RedstoneEvent::SetBlock { powered, .. } => {
                    world.set_cell_raw(pos, cell.with_bool("powered", powered));
                }
                RedstoneEvent::UpdateNeighborsAt { pos, source_id } => {
                    for direction in crate::neighbor::UPDATE_ORDER {
                        apply_openable(world, direction.relative(pos), source_id, events);
                    }
                }
                _ => {}
            }
        }
        !lever.powered
    }
    fn id(name: &str) -> BlockId {
        BlockId::of(name)
    }

    fn conductor() -> StateId {
        id("stone").default_state()
    }

    fn lever(face: AttachFace, facing: Direction, powered: bool) -> StateId {
        StateId::of(id("lever"), &[("face", FACE[face as usize]), ("facing", DIRECTION[facing as usize])]).with_bool("powered", powered)
    }

    fn door(block_id: BlockId, half: DoorHalf, open: bool, powered: bool) -> StateId {
        StateId::of(block_id, &[("facing", "north"), ("hinge", "left"), ("half", if half == DoorHalf::Lower { "lower" } else { "upper" })])
            .with_bool("open", open).with_bool("powered", powered)
    }

    fn trapdoor(open: bool, powered: bool, waterlogged: bool) -> StateId {
        id("iron_trapdoor").default_state().with_bool("open", open).with_bool("powered", powered).with_bool("waterlogged", waterlogged)
    }

    fn gate(open: bool, powered: bool) -> StateId {
        id("oak_fence_gate").default_state().with_bool("open", open).with_bool("powered", powered)
    }

    #[test]
    fn lever_pull_support_cells_and_signal_table() {
        // expected-harness-output.txt:10-27 (E1 wall, E1b floor) & checker-output.txt:12-25 (X3 ceiling, X7 signals)
        let base = BoxWorld::default();
        let mut w = SimWorld::new(&base);
        w.set_cell_raw([0, 64, 0], lever(AttachFace::Wall, Direction::East, false));
        let mut ev = Vec::new();
        assert!(pull(&mut w, [0, 64, 0], &mut ev));
        assert_eq!(
            ev,
            vec![
                RedstoneEvent::SetBlock { pos: [0, 64, 0], flags: 3, open: None, powered: true, waterlogged: None },
                RedstoneEvent::UpdateNeighborsAt { pos: [0, 64, 0], source_id: id("lever") },
                RedstoneEvent::UpdateNeighborsAt { pos: [-1, 64, 0], source_id: id("lever") },
                RedstoneEvent::Sound { pos: [0, 64, 0], class: OpenableClass::Lever, open: true },
            ]
        );
        // X7 signal table (checker-output.txt:18-25)
        let CellState::Lever(l_on) = w.cell([0, 64, 0]).kind() else { unreachable!() };
        assert_eq!(l_on.signal(), 15);
        for d in Direction::ALL {
            assert_eq!(l_on.direct_signal(d), if d == Direction::East { 15 } else { 0 });
        }
        ev.clear();
        assert!(!pull(&mut w, [0, 64, 0], &mut ev));
        assert_eq!(ev[0], RedstoneEvent::SetBlock { pos: [0, 64, 0], flags: 3, open: None, powered: false, waterlogged: None });

        // Floor lever (expected-harness-output.txt:23-27)
        w.set_cell_raw([5, 64, 0], lever(AttachFace::Floor, Direction::North, false));
        ev.clear();
        pull(&mut w, [5, 64, 0], &mut ev);
        assert_eq!(ev[1], RedstoneEvent::UpdateNeighborsAt { pos: [5, 64, 0], source_id: id("lever") });
        assert_eq!(ev[2], RedstoneEvent::UpdateNeighborsAt { pos: [5, 63, 0], source_id: id("lever") });

        // Ceiling lever (checker-output.txt:13-17)
        w.set_cell_raw([7, 64, 0], lever(AttachFace::Ceiling, Direction::North, false));
        ev.clear();
        pull(&mut w, [7, 64, 0], &mut ev);
        assert_eq!(ev[2], RedstoneEvent::UpdateNeighborsAt { pos: [7, 65, 0], source_id: id("lever") });
    }

    #[test]
    fn synchronous_lever_to_door_and_trapdoor_interleaving() {
        // expected-harness-output.txt:28-49 (E2)
        let base = BoxWorld::default();
        let mut w = SimWorld::new(&base);
        w.set_cell_raw([0, 64, 0], lever(AttachFace::Wall, Direction::East, false));
        w.set_cell_raw([-1, 64, 0], conductor());
        w.set_cell_raw([-2, 64, 0], door(id("iron_door"), DoorHalf::Lower, false, false));
        w.set_cell_raw([-2, 65, 0], door(id("iron_door"), DoorHalf::Upper, false, false));

        let mut ev = Vec::new();
        pull(&mut w, [0, 64, 0], &mut ev);
        assert_eq!(
            ev,
            vec![
                RedstoneEvent::SetBlock { pos: [0, 64, 0], flags: 3, open: None, powered: true, waterlogged: None },
                RedstoneEvent::UpdateNeighborsAt { pos: [0, 64, 0], source_id: id("lever") },
                RedstoneEvent::UpdateNeighborsAt { pos: [-1, 64, 0], source_id: id("lever") },
                RedstoneEvent::Sound { pos: [-2, 64, 0], class: OpenableClass::Door, open: true },
                RedstoneEvent::SetBlock { pos: [-2, 64, 0], flags: 2, open: Some(true), powered: true, waterlogged: None },
                RedstoneEvent::Sound { pos: [0, 64, 0], class: OpenableClass::Lever, open: true },
            ]
        );
        // Only lower half written by neighborChanged; upper stays unchanged until shape wave (expected-harness-output.txt:38-39)
        assert_eq!(w.cell([-2, 65, 0]).kind(), door(id("iron_door"), DoorHalf::Upper, false, false).kind());

        ev.clear();
        pull(&mut w, [0, 64, 0], &mut ev);
        assert_eq!(
            ev,
            vec![
                RedstoneEvent::SetBlock { pos: [0, 64, 0], flags: 3, open: None, powered: false, waterlogged: None },
                RedstoneEvent::UpdateNeighborsAt { pos: [0, 64, 0], source_id: id("lever") },
                RedstoneEvent::UpdateNeighborsAt { pos: [-1, 64, 0], source_id: id("lever") },
                RedstoneEvent::Sound { pos: [-2, 64, 0], class: OpenableClass::Door, open: false },
                RedstoneEvent::SetBlock { pos: [-2, 64, 0], flags: 2, open: Some(false), powered: false, waterlogged: None },
                RedstoneEvent::Sound { pos: [0, 64, 0], class: OpenableClass::Lever, open: false },
            ]
        );

        // X10 pull -> stone -> iron trapdoor (checker-output.txt:37-54) & X11 door far at -3 (checker-output.txt:56-62)
        let mut wt = SimWorld::new(&base);
        wt.set_cell_raw([0, 64, 0], lever(AttachFace::Wall, Direction::East, false));
        wt.set_cell_raw([-1, 64, 0], conductor());
        wt.set_cell_raw([-2, 64, 0], trapdoor(false, false, false));
        wt.set_cell_raw([-3, 64, 0], door(id("iron_door"), DoorHalf::Lower, false, false));
        ev.clear();
        pull(&mut wt, [0, 64, 0], &mut ev);
        assert_eq!(
            ev,
            vec![
                RedstoneEvent::SetBlock { pos: [0, 64, 0], flags: 3, open: None, powered: true, waterlogged: None },
                RedstoneEvent::UpdateNeighborsAt { pos: [0, 64, 0], source_id: id("lever") },
                RedstoneEvent::UpdateNeighborsAt { pos: [-1, 64, 0], source_id: id("lever") },
                RedstoneEvent::Sound { pos: [-2, 64, 0], class: OpenableClass::TrapDoor, open: true },
                RedstoneEvent::SetBlock { pos: [-2, 64, 0], flags: 2, open: Some(true), powered: true, waterlogged: Some(false) },
                RedstoneEvent::Sound { pos: [0, 64, 0], class: OpenableClass::Lever, open: true },
            ]
        );
        // X11: door at -3 untouched
        assert_eq!(wt.cell([-3, 64, 0]).kind(), door(id("iron_door"), DoorHalf::Lower, false, false).kind());
    }

    #[test]
    fn door_trapdoor_fence_gate_neighbor_changed_matrix() {
        // expected-harness-output.txt:50-92 (E3a..E3h2) and checker-output.txt:1-36 (X1, X6, X4, X5, X5b)
        let mut ev = Vec::new();

        // 3b: upper updates from lower signal; X6: lower updates from upper signal
        let base = BoxWorld::default();
        let mut w = SimWorld::new(&base);
        w.set_cell_raw([2, 64, 0], door(id("iron_door"), DoorHalf::Lower, false, false));
        w.set_cell_raw([2, 65, 0], door(id("iron_door"), DoorHalf::Upper, false, false));
        w.set_cell_raw([3, 64, 0], lever(AttachFace::Floor, Direction::North, true));
        apply_openable(&mut w, [2, 65, 0], id("stone"), &mut ev);
        assert_eq!(ev, vec![
            RedstoneEvent::Sound { pos: [2, 65, 0], class: OpenableClass::Door, open: true },
            RedstoneEvent::SetBlock { pos: [2, 65, 0], flags: 2, open: Some(true), powered: true, waterlogged: None },
        ]);

        // 3d: same-door skip; X1: cross-material (oak_door) does NOT skip
        ev.clear();
        apply_openable(&mut w, [2, 64, 0], id("iron_door"), &mut ev);
        assert!(ev.is_empty());
        apply_openable(&mut w, [2, 64, 0], id("oak_door"), &mut ev);
        assert_eq!(ev.len(), 2);

        // 3e: pre-opened copper door + signal ON -> no sound, write open=true powered=true
        let mut wc = SimWorld::new(&base);
        wc.set_cell_raw([2, 64, 0], door(id("copper_door"), DoorHalf::Lower, true, false));
        wc.set_cell_raw([3, 64, 0], lever(AttachFace::Floor, Direction::North, true));
        ev.clear();
        apply_openable(&mut wc, [2, 64, 0], id("stone"), &mut ev);
        assert_eq!(ev, vec![
            RedstoneEvent::SetBlock { pos: [2, 64, 0], flags: 2, open: Some(true), powered: true, waterlogged: None },
        ]);

        // 3g3 & X5/X5b: waterlogged trapdoor ON, held (noop), OFF
        let mut wt = SimWorld::new(&base);
        wt.set_cell_raw([4, 64, 0], trapdoor(false, false, true));
        wt.set_cell_raw([5, 64, 0], lever(AttachFace::Floor, Direction::North, true));
        ev.clear();
        apply_openable(&mut wt, [4, 64, 0], id("stone"), &mut ev);
        assert_eq!(ev, vec![
            RedstoneEvent::Sound { pos: [4, 64, 0], class: OpenableClass::TrapDoor, open: true },
            RedstoneEvent::SetBlock { pos: [4, 64, 0], flags: 2, open: Some(true), powered: true, waterlogged: Some(true) },
            RedstoneEvent::ScheduleWaterTick { pos: [4, 64, 0], delay: 5 },
        ]);
        // X5: held signal -> empty (no scheduleTick)
        ev.clear();
        apply_openable(&mut wt, [4, 64, 0], id("stone"), &mut ev);
        assert!(ev.is_empty());
        // X5b: signal OFF -> close sound, write, scheduleTick delay=5
        wt.set_cell_raw([5, 64, 0], lever(AttachFace::Floor, Direction::North, false));
        apply_openable(&mut wt, [4, 64, 0], id("stone"), &mut ev);
        assert_eq!(ev, vec![
            RedstoneEvent::Sound { pos: [4, 64, 0], class: OpenableClass::TrapDoor, open: false },
            RedstoneEvent::SetBlock { pos: [4, 64, 0], flags: 2, open: Some(false), powered: false, waterlogged: Some(true) },
            RedstoneEvent::ScheduleWaterTick { pos: [4, 64, 0], delay: 5 },
        ]);

        // 3h & X4: fence gate writes BEFORE sound, and skips sound when pre-opened
        let mut wg = SimWorld::new(&base);
        wg.set_cell_raw([6, 64, 0], gate(false, false));
        wg.set_cell_raw([7, 64, 0], lever(AttachFace::Floor, Direction::North, true));
        ev.clear();
        apply_openable(&mut wg, [6, 64, 0], id("stone"), &mut ev);
        assert_eq!(ev, vec![
            RedstoneEvent::SetBlock { pos: [6, 64, 0], flags: 2, open: Some(true), powered: true, waterlogged: None },
            RedstoneEvent::Sound { pos: [6, 64, 0], class: OpenableClass::FenceGate, open: true },
        ]);
        // X4: pre-opened fence gate + signal ON -> write only, no sound
        wg.set_cell_raw([6, 64, 0], gate(true, false));
        ev.clear();
        apply_openable(&mut wg, [6, 64, 0], id("stone"), &mut ev);
        assert_eq!(ev, vec![
            RedstoneEvent::SetBlock { pos: [6, 64, 0], flags: 2, open: Some(true), powered: true, waterlogged: None },
        ]);
    }

    #[test]
    fn the_toggle_sound_prices_the_levels_random() {
        // The pitch the class passes: `level.getRandom().nextFloat() * 0.1F + 0.9F` for the three
        // blocks, a constant for the lever. Nature's trace of `door/` prices the draw: the `L` row
        // parts by exactly one step at the tick a door, a trapdoor or a gate moves, and a door that
        // is only re-powered (built open, a signal arrives) spends nothing at that tick.
        assert!(sound_draws(OpenableClass::Door));
        assert!(sound_draws(OpenableClass::TrapDoor));
        assert!(sound_draws(OpenableClass::FenceGate));
        assert!(!sound_draws(OpenableClass::Lever));
    }
}


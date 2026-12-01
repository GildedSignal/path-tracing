//! Position-offset collision shapes (`BambooStalkBlock`, `SpeleothemBlock`), ShulkerBox
//! shape/animation/open/break rules, and non-player/world block hooks (Mojang 26.2).
//!
//! Block identity is strictly data-driven (`BlockId` and properties, never block-name strings).

use crate::basis::cell::StateId;
use crate::interact::{BlockId, Direction};
use crate::neighbor::update_flags;
use crate::{Aabb, BlockPos, CollisionContext, Vec3, World};

// ============================================================================
// 1. Position-offset XZ collision (Mth.getSeed, Bamboo, Speleothem / SulfurSpike)
// ============================================================================

/// `BlockBehaviour.getMaxHorizontalOffset()` default (`0.25f`), used by `BambooStalkBlock`.
pub const BAMBOO_MAX_HORIZONTAL_OFFSET: f32 = 0.25;
/// `SpeleothemBlock.MAX_HORIZONTAL_OFFSET` (`0.125f`), shared by `SulfurSpikeBlock` and
/// `PointedDripstoneBlock`.
pub const SPELEOTHEM_MAX_HORIZONTAL_OFFSET: f32 = 0.125;

/// `Mth.getSeed(int x, int y, int z)` (`@0-33`):
/// `x * 3129871` is a 32-bit `imul` widened via `i2l` AFTER multiplication, while `z` uses
/// 64-bit multiplication (`i2l; ldc 116129781L; lmul`).
#[inline]
pub fn get_seed(x: i32, y: i32, z: i32) -> i64 {
    let mut l = (x.wrapping_mul(3129871) as i64) ^ (z as i64).wrapping_mul(116129781) ^ y as i64;
    l = l
        .wrapping_mul(l)
        .wrapping_mul(42317861)
        .wrapping_add(l.wrapping_mul(11));
    l >> 16
}

/// `Mth.clamp(double v, double min, double max)`: `v < min ? min : Math.min(v, max)`.
#[inline]
fn clamp_axis(k: i64, max: f64) -> f64 {
    let v = (((k as f32) / 15.0f32) as f64 - 0.5) * 0.5;
    if v < -max {
        -max
    } else {
        v.min(max)
    }
}

/// Computes the XZ offset directly from 4-bit seed nibbles `(kx, kz)` (`kx = l & 15`, `kz = (l >> 8) & 15`).
#[inline]
pub fn xz_offset_from_keys(kx: u8, kz: u8, max_horizontal_offset: f32) -> Vec3 {
    let max = max_horizontal_offset as f64;
    Vec3::new(
        clamp_axis((kx & 15) as i64, max),
        0.0,
        clamp_axis((kz & 15) as i64, max),
    )
}

/// `BlockBehaviour$Properties.lambda$offsetType$1` (`OffsetType.XZ`):
/// computes `BlockStateBase.getOffset(BlockPos)` for `bamboo` (`0.25f`), `sulfur_spike` (`0.125f`),
/// and `pointed_dripstone` (`0.125f`).
#[inline]
pub fn get_xz_offset(x: i32, z: i32, max_horizontal_offset: f32) -> Vec3 {
    let l = get_seed(x, 0, z);
    xz_offset_from_keys((l & 15) as u8, ((l >> 8) & 15) as u8, max_horizontal_offset)
}

/// `BambooLeaves` property (`BambooStalkBlock.getShape`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BambooLeaves {
    None,
    Small,
    Large,
}

/// `BambooStalkBlock.getShape`: `SHAPE_LARGE` (`width=10`) when `Large`, else `SHAPE_SMALL` (`width=6`).
#[inline]
pub fn bamboo_outline_aabb(pos: BlockPos, leaves: BambooLeaves) -> Aabb {
    let width = if leaves == BambooLeaves::Large {
        10.0
    } else {
        6.0
    };
    Aabb::block_column(width, 0.0, 16.0).moved(get_xz_offset(
        pos[0],
        pos[2],
        BAMBOO_MAX_HORIZONTAL_OFFSET,
    ))
}

// ============================================================================
// 2. ShulkerBox shape, animation, open obstruction, placement, and break
// ============================================================================

pub const SHULKER_ANIMATION_STEP: f32 = 0.1;
pub const SHULKER_CAN_OPEN_DEFLATE: f64 = 1.0e-6;
pub const SHULKER_ENTITY_PUSH_PADDING: f64 = crate::shapes::ENTITY_PUSH_PADDING;
/// The shape's own frame, `Shulker.getProgressAabb` at `width = 1` with the pivot not yet added:
/// the cell's unit cube about its bottom centre, which the lid slides out of along `facing`.
const SHULKER_FRAME: Aabb = Aabb::ordered(-0.5, 0.0, -0.5, 0.5, 1.0, 0.5);

/// `ShulkerBoxBlockEntity$AnimationStatus` ordinals (`0..=3`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ShulkerAnimationStatus {
    #[default]
    Closed = 0,
    Opening = 1,
    Opened = 2,
    Closing = 3,
}

/// `ShulkerBoxBlockEntity` animation state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShulkerBoxEntityState {
    pub status: ShulkerAnimationStatus,
    pub progress: f32,
    pub progress_old: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShulkerAnimationTickResult {
    pub do_neighbor_updates: bool,
    /// Non-`None` during `Opening`: swept `getProgressDeltaAabb(1.0, facing, progress_old, progress, pivot)`.
    pub move_collided_sweep: Option<Aabb>,
}

/// `AABB.contract(double, double, double)` in 26.2 (`AABB.txt:496-576`):
/// per-side shrink (`d < 0 -> min -= d`, `d > 0 -> max -= d`), NOT symmetric.
pub fn aabb_contract(box_: Aabb, x: f64, y: f64, z: f64) -> Aabb {
    box_.contract(Vec3::new(x, y, z))
}

/// The shape in its own frame: the lid slides `progress` of a cell along `facing` out of
/// `SHULKER_FRAME`, so `progress = 0` is the cell's unit cube and `progress = 1` overhangs by one.
#[inline]
fn shulker_frame(facing: Direction, progress: f32) -> Aabb {
    let [sx, sy, sz] = facing.step();
    let p = progress as f64;
    SHULKER_FRAME.expand(Vec3::new(sx as f64 * p, sy as f64 * p, sz as f64 * p))
}

/// `Shulker.getProgressAabb(1.0f, dir, progress, bottomCentre(cell))` — **the one shape**: how far
/// the lid has slid, in the cell it belongs to. The collision box, the box a closed box needs to
/// open into and the animation sweep are all this function at one or two progresses; the shape
/// belongs to the block entity, not the cell, so `progress` is what places it.
#[inline]
pub fn shulker_shape(facing: Direction, progress: f32, cell: BlockPos) -> Aabb {
    shulker_frame(facing, progress).moved(Vec3::block_bottom_center(cell))
}

/// `Shulker.getProgressDeltaAabb(1.0f, dir, from, to, bottomCentre(cell))`: the band the lid's face
/// sweeps between two progresses — the shape at the further progress, less the part the nearer
/// progress already covers. `from = -1` contracts nothing, so that is the closed-to-`to` shape.
pub fn shulker_sweep(facing: Direction, from: f32, to: f32, cell: BlockPos) -> Aabb {
    let [sx, sy, sz] = facing.step();
    let covered = 1.0 + from.min(to) as f64;
    aabb_contract(
        shulker_frame(facing, from.max(to)),
        -(sx as f64) * covered,
        -(sy as f64) * covered,
        -(sz as f64) * covered,
    )
    .moved(Vec3::block_bottom_center(cell))
}

impl ShulkerBoxEntityState {
    /// `ShulkerBoxBlockEntity.getProgress(float partialTick)`: `Mth.lerp(partialTick, progressOld, progress)`,
    /// in f32 as in the jar (`math::lerp` rounds in f64 and would move the box).
    #[inline]
    pub fn get_progress(&self, partial_tick: f32) -> f32 {
        self.progress_old + partial_tick * (self.progress - self.progress_old)
    }

    /// `ShulkerBoxBlockEntity.getBoundingBox(BlockState)` (`@192-213`): the one shape at half the
    /// entity's progress (the lid is drawn across two cells) in the cell's own coordinates.
    pub fn local_bounding_box(&self, facing: Direction) -> Aabb {
        shulker_shape(facing, 0.5f32 * self.get_progress(1.0), [0, 0, 0])
    }

    /// `ShulkerBoxBlockEntity.updateAnimation` (`@94-184`): exact f32 step, neighbor-update
    /// points, and `moveCollidedEntities` sweep box.
    pub fn tick_animation(
        &mut self,
        pos: BlockPos,
        facing: Direction,
    ) -> ShulkerAnimationTickResult {
        self.progress_old = self.progress;
        use ShulkerAnimationStatus::*;
        let (step, start, end, settled) = match self.status {
            Closed | Opened => {
                self.progress = if self.status == Closed { 0.0 } else { 1.0 };
                return ShulkerAnimationTickResult {
                    do_neighbor_updates: false,
                    move_collided_sweep: None,
                };
            }
            Opening => (SHULKER_ANIMATION_STEP, 0.0, 1.0, Opened),
            Closing => (-SHULKER_ANIMATION_STEP, 1.0, 0.0, Closed),
        };
        let (next, reached) = crate::basis::clock::Crossing { step, at: end, land: end }.next(self.progress);
        self.progress = next;
        if reached {
            self.status = settled;
        }
        ShulkerAnimationTickResult {
            do_neighbor_updates: self.progress_old == start || reached,
            move_collided_sweep: (step > 0.0)
                .then(|| shulker_sweep(facing, self.progress_old, next, pos)),
        }
    }
}

/// `ShulkerBoxBlock.getShape` / `getCollisionShape`:
/// full unit cube when the block entity is absent or `Closed`, else `be.local_bounding_box(facing)`.
#[inline]
pub fn shulker_collision_aabb(facing: Direction, be: Option<ShulkerBoxEntityState>) -> Aabb {
    be.map_or(Aabb::UNIT, |entity| entity.local_bounding_box(facing))
}

/// `ShulkerBoxBlock.getBlockSupportShape`: the block's own shape while closed — the one shape at
/// `progress = 0` — else `SHAPES_OPEN_SUPPORT[facing.opposite()]`, a 1/16 plate on the back face.
#[inline]
pub fn shulker_open_support_aabb(facing: Direction, closed: bool) -> Aabb {
    if closed { shulker_shape(facing, 0.0, [0, 0, 0]) } else { Aabb::unit_face(facing.opposite(), 1.0 / 16.0) }
}

/// `ShulkerBoxBlock.canOpen` (`@12-39`): the band from closed to half open
/// (`getProgressDeltaAabb(1.0, facing, 0.0, 0.5, bottomCenter).deflate(1.0e-6)`).
#[inline]
pub fn shulker_can_open_box(pos: BlockPos, facing: Direction) -> Aabb {
    shulker_sweep(facing, 0.0, 0.5, pos).deflate(SHULKER_CAN_OPEN_DEFLATE)
}

/// `ShulkerBoxBlock.canOpen`: returns `true` unconditionally if `status != Closed`, otherwise
/// requires `world.no_collision(box, empty)` AND no intersecting entity `AABB` (note: border ignored
/// since `Level.noCollision(AABB)` passes `entity = null`).
pub fn shulker_can_open(
    world: &(impl World + ?Sized),
    pos: BlockPos,
    facing: Direction,
    status: ShulkerAnimationStatus,
    entity_aabbs: &[Aabb],
) -> bool {
    if status != ShulkerAnimationStatus::Closed {
        return true;
    }
    let probe = shulker_can_open_box(pos, facing);
    crate::entity_contact::clearance(
        world, probe, CollisionContext::empty(f64::NEG_INFINITY), entity_aabbs.iter().copied(),
    )
}

/// `ShulkerBoxBlockEntity.moveCollidedEntities` (`@263-290`): push vector applied with
/// `MoverType.SHULKER_BOX` for entities in `sweep` whose `PushReaction != IGNORE`.
#[inline]
pub fn shulker_entity_push_vector(facing: Direction, sweep: Aabb) -> Vec3 {
    let [sx, sy, sz] = facing.step();
    let x_size = sweep.max.x - sweep.min.x;
    let y_size = sweep.max.y - sweep.min.y;
    let z_size = sweep.max.z - sweep.min.z;
    Vec3::new(
        (x_size + SHULKER_ENTITY_PUSH_PADDING) * sx as f64,
        (y_size + SHULKER_ENTITY_PUSH_PADDING) * sy as f64,
        (z_size + SHULKER_ENTITY_PUSH_PADDING) * sz as f64,
    )
}

/// `ShulkerBoxBlock.getStateForPlacement` (`@121-130`): sets `FACING = clicked_face` (default `Up`).
#[inline]
pub const fn shulker_placement_facing(clicked_face: Direction) -> Direction {
    clicked_face
}

/// Outcome of `ShulkerBoxBlock.playerWillDestroy` (`@145-213`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShulkerBreakOutcome {
    /// `!client && preventsBlockDrops && !isEmpty`: spawns `ItemEntity` at `pos + 0.5` carrying
    /// container components even in Creative mode.
    CreativeDropWithComponents,
    /// `!client && preventsBlockDrops && isEmpty`: drops nothing.
    CreativeEmptyNoDrop,
    /// Survival or client break: unpacks loot table and delegates to loot drops (`copy_components`).
    NormalDrop,
}

/// `ShulkerBoxBlock.playerWillDestroy` (`@22-129`).
#[inline]
pub const fn shulker_break_outcome(
    is_client_side: bool,
    prevents_block_drops: bool,
    container_is_empty: bool,
) -> ShulkerBreakOutcome {
    if !is_client_side && prevents_block_drops {
        if !container_is_empty {
            ShulkerBreakOutcome::CreativeDropWithComponents
        } else {
            ShulkerBreakOutcome::CreativeEmptyNoDrop
        }
    } else {
        ShulkerBreakOutcome::NormalDrop
    }
}

// ============================================================================
// 3. Non-player and world block hooks (13 refused census classes -> none / world)
// ============================================================================

/// Entity types discriminated by the 12 hook classes (players never trigger any non-world hook).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HookEntityKind {
    Player,
    Ravager,
    Bee { has_poison: bool },
    Boat,
    FallingBlock,
    Item { non_empty: bool },
    Minecart,
    Warden,
    Zombie,
    Turtle,
    Bat,
    OtherLiving,
    OtherNonLiving,
}

/// Data-driven block hook family (never keyed by block-name string; keyed by `BlockId` + state).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NonPlayerHookBlock {
    Crop {
        block_id: BlockId,
    },
    PitcherCrop {
        block_id: BlockId,
    },
    Eyeblossom {
        block_id: BlockId,
        attracts_bees: bool,
    },
    LilyPad {
        block_id: BlockId,
    },
    Frogspawn {
        block_id: BlockId,
    },
    Hopper {
        block_id: BlockId,
        has_block_entity: bool,
    },
    DetectorRail {
        block_id: BlockId,
        powered: bool,
        can_survive: bool,
    },
    SculkSensor {
        block_id: BlockId,
        phase_inactive: bool,
        has_block_entity: bool,
        can_receive_step: bool,
    },
    SculkShrieker {
        block_id: BlockId,
        shrieking: bool,
        can_respond: bool,
        has_block_entity: bool,
    },
    RedStoneOre {
        block_id: BlockId,
        lit: bool,
    },
    TurtleEgg {
        block_id: BlockId,
        eggs: u8,
    },
}


/// `SculkShriekerBlockEntity.shriek` tick delay (`90` ticks).
pub const SCULK_SHRIEKER_DELAY: u32 = 90;

/// `Hopper.SUCK_AABB` (`Block.column(16, 11, 32)`) moved to block `pos`:
/// `[x, y + 0.6875, z, x + 1.0, y + 2.0, z + 1.0]`.
#[inline]
pub fn hopper_suck_aabb(pos: BlockPos) -> Aabb {
    Aabb::block_column(16.0, 11.0, 32.0).moved(Vec3::block_corner(pos))
}

/// `DetectorRailBlock.getSearchBB(BlockPos)` (`@356-398`):
/// `[x + 0.2, y, z + 0.2, x + 0.8, y + 0.8, z + 0.8]`.
#[inline]
pub fn detector_rail_search_bb(pos: BlockPos) -> Aabb {
    const D: f64 = 0.2;
    Aabb::ordered(
        pos[0] as f64 + D,
        pos[1] as f64,
        pos[2] as f64 + D,
        (pos[0] + 1) as f64 - D,
        (pos[1] + 1) as f64 - D,
        (pos[2] + 1) as f64 - D,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DetectorRailResult {
    pub new_powered: bool,
    pub set_block_flags: Option<i32>,
    pub update_power_to_connected: bool,
    pub update_neighbors_here_and_below: bool,
    pub schedule_tick_delay: Option<u32>,
    pub update_comparator_output: bool,
}

/// The certificate a rail's crossing starts, and what ends it.
///
/// `POWERED` is not a stored sense; it is the field the row already holds (`was`). A cart entering
/// `getSearchBB` is the cause, and the cause does not stand forever: it owes one re-derivation
/// `sensors::DETECTOR_RAIL.press` ticks on, and that deadline is the whole of the certificate —
/// [`sensors::Until::Deadline`]. `HOOK_DETECTOR_STEP` row `1 0 1 0 0 0` is what proves the leave is
/// not the cancelling event: a powered rail whose cart has gone answers `NoOp`, so only an edit of
/// the cell ends the certificate early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailCertificate {
    /// The field the cell holds after the cause.
    pub field: bool,
    /// Whether it moved — the only thing that makes a write.
    pub moved: bool,
    /// The deadline the crossing owes, in ticks. `None` when nothing is owed beyond an edit.
    pub owed: Option<u32>,
}

/// The rail's certificate, read off the row rather than a flag.
pub fn detector_rail_certificate(powered: bool, has_minecart: bool) -> RailCertificate {
    let row = crate::sensors::DETECTOR_RAIL;
    RailCertificate {
        field: has_minecart,
        moved: has_minecart != powered,
        owed: if has_minecart { row.press } else { None },
    }
}

/// `DetectorRailBlock.checkPressed(Level, BlockPos, BlockState)` (`@116-231`):
/// ignores passing entity, checks `canSurvive`, polls `AbstractMinecart` in `getSearchBB`,
/// updates `POWERED` (`flags = 3`), neighbors (`pos` and `pos.below()`), schedules tick `20`,
/// and always calls `updateNeighbourForOutputSignal`.
///
/// Every number here is the row's: the field, the move, the deadline and the flags come from
/// `sensors::DETECTOR_RAIL`, so the rail states nothing twice.
pub fn detector_rail_check_pressed(
    powered: bool,
    can_survive: bool,
    has_minecart: bool,
) -> DetectorRailResult {
    if !can_survive {
        return DetectorRailResult {
            new_powered: powered,
            set_block_flags: None,
            update_power_to_connected: false,
            update_neighbors_here_and_below: false,
            schedule_tick_delay: None,
            update_comparator_output: false,
        };
    }
    let certificate = detector_rail_certificate(powered, has_minecart);
    let flags = crate::sensors::DETECTOR_RAIL.flags.unwrap_or(0);
    DetectorRailResult {
        new_powered: certificate.field,
        set_block_flags: certificate.moved.then_some(flags),
        update_power_to_connected: certificate.moved,
        update_neighbors_here_and_below: certificate.moved,
        schedule_tick_delay: certificate.owed,
        update_comparator_output: true,
    }
}

/// `DetectorRailBlock.entityInside` (`@0-29`): returns `None` immediately when already `powered`;
/// otherwise delegates to `checkPressed` (never inspects the passing entity).
///
/// The `powered` guard is the certificate: a field that is already up has a deadline outstanding, so
/// a second crossing recomputes nothing and the emptiness is the proof. The jar agrees — row
/// `1 0 1 0 0 0` is `NoOp`.
#[inline]
pub fn detector_rail_entity_inside(
    powered: bool,
    can_survive: bool,
    has_minecart: bool,
) -> Option<DetectorRailResult> {
    if powered {
        None
    } else {
        Some(detector_rail_check_pressed(false, can_survive, has_minecart))
    }
}

/// The sculk sensor's phase as a certificate rather than a stored flag.
///
/// `phase_inactive` is a sense with no expiry: it says the last step was handled and nothing says
/// when that stops being true. The certificate form is `active_until` — a step in the inactive phase
/// **enqueues** the phase's end, and a later step that re-arms the phase **cancels** the pending end
/// (the one event a bare flag cannot express). `sensors::SCULK_SENSOR.until` is
/// [`crate::sensors::Until::Timer`] for exactly that reason.
///
/// The port does not carry `SculkSensorBlock.getActiveTime()`, so `sensors::SCULK_SENSOR.press` is
/// `None` and this answers `None`: the timestamp now has a home, and the number is the table's
/// declared hole — `daylight_detector`'s `flags` is the first one, and no column here is a guess.
pub const fn sculk_phase_until(step_starts_phase: bool) -> Option<u32> {
    if step_starts_phase {
        crate::sensors::SCULK_SENSOR.press
    } else {
        None
    }
}

/// `TurtleEggBlock.canDestroyEgg` (`@0-56`):
/// `Turtle | Bat -> false`; `Player -> true`; other `LivingEntity -> mob_griefing`; non-living -> `false`.
#[inline]
pub const fn turtle_egg_can_destroy(entity: HookEntityKind, mob_griefing: bool) -> bool {
    match entity {
        HookEntityKind::Turtle | HookEntityKind::Bat => false,
        HookEntityKind::Player => true,
        HookEntityKind::Ravager
        | HookEntityKind::Bee { .. }
        | HookEntityKind::Zombie
        | HookEntityKind::OtherLiving => mob_griefing,
        HookEntityKind::Boat
        | HookEntityKind::FallingBlock
        | HookEntityKind::Item { .. }
        | HookEntityKind::Minecart
        | HookEntityKind::Warden
        | HookEntityKind::OtherNonLiving => false,
    }
}

/// World-side effect produced when evaluating one of the 12 non-player / world hooks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldHookAction {
    NoOp,
    DestroyBlock { drop: bool },
    PoisonBee,
    HopperTryMoveItems,
    DetectorRailCheck(DetectorRailResult),
    SculkScheduleVibration,
    SculkShriek { schedule_delay: u32, try_warn: bool },
    SetRedstoneOreLit { flags: i32 },
    TurtleEggDecrease { remaining_eggs: u8, flags: i32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HookEvaluation {
    pub player_mutated: bool,
    pub action: WorldHookAction,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HookContext {
    pub is_client_side: bool,
    pub is_server_level: bool,
    pub peaceful_difficulty: bool,
    pub mob_griefing: bool,
    pub stepping_carefully: bool,
    pub entity_intersects_suck_aabb: bool,
    pub detector_has_minecart: bool,
    pub shrieker_has_player_source: bool,
    pub random_hit_chance: bool,
}

impl Default for HookContext {
    fn default() -> Self {
        Self {
            is_client_side: false,
            is_server_level: true,
            peaceful_difficulty: false,
            mob_griefing: true,
            stepping_carefully: false,
            entity_intersects_suck_aabb: false,
            detector_has_minecart: false,
            shrieker_has_player_source: false,
            random_hit_chance: false,
        }
    }
}

/// What a row reads: the block's own state, the entity, and the context's flags.
struct Ask<'a> {
    block: &'a NonPlayerHookBlock,
    entity: HookEntityKind,
    ctx: &'a HookContext,
}

/// One hook row: the guard over what it reads, and the action the guard's answer selects.
/// `None` is `NoOp`, so a row that does not own the block answers nothing.
type Fire = fn(&Ask<'_>) -> Option<WorldHookAction>;

/// The `entityInside` hooks, one row per block class. No two rows read the same class, so the
/// order carries nothing: a new hook is a line here, not a branch in the evaluator.
const INSIDE: &[Fire] = &[
    crop_inside,
    eyeblossom_inside,
    lily_pad_inside,
    frogspawn_inside,
    hopper_inside,
    detector_rail_inside,
];

/// The `stepOn` hooks, one row per block class. The stage is which table a row is in.
const STEP_ON: &[Fire] = &[
    sculk_sensor_step,
    sculk_shrieker_step,
    redstone_ore_step,
    turtle_egg_step,
];

/// The one evaluator: the first row whose guard holds answers, and no row is `NoOp`.
/// `player_mutated` is unconditionally `false`.
fn evaluate(
    rows: &[Fire],
    block: NonPlayerHookBlock,
    entity: HookEntityKind,
    ctx: HookContext,
) -> HookEvaluation {
    let ask = Ask { block: &block, entity, ctx: &ctx };
    let action = rows
        .iter()
        .find_map(|fire| fire(&ask))
        .unwrap_or(WorldHookAction::NoOp);
    HookEvaluation {
        player_mutated: false,
        action,
    }
}

/// Evaluates `entityInside` for the 7 `entityInside` classes (`CropBlock`, `PitcherCropBlock`,
/// `EyeblossomBlock`, `LilyPadBlock`, `FrogspawnBlock`, `HopperBlock`, `DetectorRailBlock`).
/// The jar calls the hook on both sides and all seven read server state, so the client side is
/// the stage's answer and not a fact of a row.
pub fn evaluate_entity_inside(
    block: NonPlayerHookBlock,
    entity: HookEntityKind,
    ctx: HookContext,
) -> HookEvaluation {
    if ctx.is_client_side {
        return HookEvaluation {
            player_mutated: false,
            action: WorldHookAction::NoOp,
        };
    }
    evaluate(INSIDE, block, entity, ctx)
}

/// Evaluates `stepOn` for `SculkSensorBlock` / `CalibratedSculkSensorBlock`, `SculkShriekerBlock`,
/// `RedStoneOreBlock`, and `TurtleEggBlock`. These four disagree about the client side, so each
/// row carries its own check.
pub fn evaluate_step_on(
    block: NonPlayerHookBlock,
    entity: HookEntityKind,
    ctx: HookContext,
) -> HookEvaluation {
    evaluate(STEP_ON, block, entity, ctx)
}

/// `CropBlock` / `PitcherCropBlock.entityInside`: a ravager eating, server side, griefing on.
fn crop_inside(a: &Ask<'_>) -> Option<WorldHookAction> {
    let owns = matches!(a.block, NonPlayerHookBlock::Crop { .. } | NonPlayerHookBlock::PitcherCrop { .. });
    let eats = a.ctx.is_server_level && a.entity == HookEntityKind::Ravager && a.ctx.mob_griefing;
    (owns && eats).then_some(WorldHookAction::DestroyBlock { drop: true })
}

/// `EyeblossomBlock.entityInside`: an unpollinated bee on a bee-attracting blossom, off peaceful.
fn eyeblossom_inside(a: &Ask<'_>) -> Option<WorldHookAction> {
    let NonPlayerHookBlock::Eyeblossom { attracts_bees, .. } = a.block else { return None };
    let bee = matches!(a.entity, HookEntityKind::Bee { has_poison: false });
    (!a.ctx.peaceful_difficulty && *attracts_bees && bee).then_some(WorldHookAction::PoisonBee)
}

/// `LilyPadBlock.entityInside`: a boat breaks the pad, on the server.
fn lily_pad_inside(a: &Ask<'_>) -> Option<WorldHookAction> {
    let owns = matches!(a.block, NonPlayerHookBlock::LilyPad { .. });
    let boat = a.ctx.is_server_level && a.entity == HookEntityKind::Boat;
    (owns && boat).then_some(WorldHookAction::DestroyBlock { drop: true })
}

/// `FrogspawnBlock.entityInside`: a falling block takes the spawn, and drops nothing.
fn frogspawn_inside(a: &Ask<'_>) -> Option<WorldHookAction> {
    let owns = matches!(a.block, NonPlayerHookBlock::Frogspawn { .. });
    (owns && a.entity == HookEntityKind::FallingBlock).then_some(WorldHookAction::DestroyBlock { drop: false })
}

/// `HopperBlock.entityInside`: a non-empty item in the suck box of a hopper with a block entity.
fn hopper_inside(a: &Ask<'_>) -> Option<WorldHookAction> {
    let NonPlayerHookBlock::Hopper { has_block_entity, .. } = a.block else { return None };
    let item = matches!(a.entity, HookEntityKind::Item { non_empty: true });
    (*has_block_entity && item && a.ctx.entity_intersects_suck_aabb).then_some(WorldHookAction::HopperTryMoveItems)
}

/// `DetectorRailBlock.entityInside`: the press check, which itself decides whether anything moves.
fn detector_rail_inside(a: &Ask<'_>) -> Option<WorldHookAction> {
    let NonPlayerHookBlock::DetectorRail { powered, can_survive, .. } = a.block else { return None };
    detector_rail_entity_inside(*powered, *can_survive, a.ctx.detector_has_minecart).map(WorldHookAction::DetectorRailCheck)
}

/// `SculkSensorBlock.stepOn`: an inactive sensor with a block entity, and never the warden.
fn sculk_sensor_step(a: &Ask<'_>) -> Option<WorldHookAction> {
    let NonPlayerHookBlock::SculkSensor { phase_inactive, has_block_entity, can_receive_step, .. } = a.block else { return None };
    let steps = !a.ctx.is_client_side && a.ctx.is_server_level && *phase_inactive && a.entity != HookEntityKind::Warden;
    (steps && *has_block_entity && *can_receive_step).then_some(WorldHookAction::SculkScheduleVibration)
}

/// `SculkShriekerBlock.stepOn`: a player (or a player source) on a silent shrieker with a block
/// entity; `can_respond` is the warning it may raise.
fn sculk_shrieker_step(a: &Ask<'_>) -> Option<WorldHookAction> {
    let NonPlayerHookBlock::SculkShrieker { shrieking, can_respond, has_block_entity, .. } = a.block else { return None };
    let player = a.entity == HookEntityKind::Player || a.ctx.shrieker_has_player_source;
    let silent = a.ctx.is_server_level && !a.ctx.is_client_side && *has_block_entity && !*shrieking && player;
    silent.then_some(WorldHookAction::SculkShriek { schedule_delay: SCULK_SHRIEKER_DELAY, try_warn: *can_respond })
}

/// `RedStoneOreBlock.stepOn`: an unlit ore lights, unless the stepper is careful.
fn redstone_ore_step(a: &Ask<'_>) -> Option<WorldHookAction> {
    let NonPlayerHookBlock::RedStoneOre { lit, .. } = a.block else { return None };
    (!a.ctx.stepping_carefully && !*lit).then_some(WorldHookAction::SetRedstoneOreLit { flags: update_flags::ALL })
}

/// `TurtleEggBlock.stepOn`: a permitted body takes one egg, or the block on the last.
fn turtle_egg_step(a: &Ask<'_>) -> Option<WorldHookAction> {
    let NonPlayerHookBlock::TurtleEgg { eggs, .. } = a.block else { return None };
    let fires = !a.ctx.stepping_carefully && a.ctx.is_server_level && a.ctx.random_hit_chance
        && turtle_egg_can_destroy(a.entity, a.ctx.mob_griefing);
    if *eggs > 1 {
        fires.then_some(WorldHookAction::TurtleEggDecrease { remaining_eggs: *eggs - 1, flags: update_flags::CLIENTS })
    } else {
        fires.then_some(WorldHookAction::DestroyBlock { drop: false })
    }
}

// ============================================================================
// 4. Cauldron, BigDripleaf, WitherRose, and Portal block hooks (Mojang 26.2)
// ============================================================================

/// `LayeredCauldronBlock.MIN_FILL_LEVEL` and `MAX_FILL_LEVEL`.
pub const CAULDRON_MIN_FILL_LEVEL: u8 = 1;
pub const CAULDRON_MAX_FILL_LEVEL: u8 = 3;

/// `LayeredCauldronBlock.getPixelContentHeight(level) / 16.0`: `(6.0 + 3.0 * level) / 16.0`.
#[inline]
pub fn layered_cauldron_content_height(level: u8) -> f64 {
    (6.0 + 3.0 * (level as f64)) / 16.0
}

/// `LavaCauldronBlock.getContentHeight`: constant `0.9375` (`15.0 / 16.0`).
pub const LAVA_CAULDRON_CONTENT_HEIGHT: f64 = 0.9375;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CauldronKind {
    Water,
    PowderSnow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CauldronFireInsideResult {
    NoChange,
    /// `WATER_CAULDRON` (or melted `POWDER_SNOW_CAULDRON`) with `LEVEL = level` (`1..=2`).
    SetWaterLevel { level: u8 },
    /// Level reached 0 -> `Blocks.CAULDRON` (`defaultBlockState()`).
    EmptyCauldron,
}

/// `LayeredCauldronBlock.lambda$entityInside$0` + `handleEntityOnFireInside` + `lowerFillLevel`:
/// executes inside `ServerLevel` before `EXTINGUISH` only when `entity.isOnFire() && mayInteract`.
/// `SNOW` melts to `WATER_CAULDRON` at the same level, then both decrement via `lowerFillLevel`.
#[inline]
pub const fn layered_cauldron_fire_inside(
    is_server_level: bool,
    entity_is_on_fire: bool,
    entity_may_interact: bool,
    _kind: CauldronKind,
    level: u8,
) -> CauldronFireInsideResult {
    if !is_server_level || !entity_is_on_fire || !entity_may_interact {
        return CauldronFireInsideResult::NoChange;
    }
    if level <= 1 {
        CauldronFireInsideResult::EmptyCauldron
    } else {
        CauldronFireInsideResult::SetWaterLevel { level: level - 1 }
    }
}

/// `net.minecraft.world.level.block.state.properties.Tilt` (`BigDripleafBlock`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BigDripleafTilt {
    None,
    Unstable,
    Partial,
    Full,
}

impl BigDripleafTilt {
    /// `BigDripleafBlock.DELAY_UNTIL_NEXT_TILT_STATE` (`UNSTABLE=10`, `PARTIAL=10`, `FULL=100`, `NONE=-1`).
    #[inline]
    pub const fn delay_until_next_state(self) -> i32 {
        match self {
            Self::None => -1,
            Self::Unstable | Self::Partial => 10,
            Self::Full => 100,
        }
    }

    /// `Tilt.causesVibration()` (`NONE=true`, `UNSTABLE=false`, `PARTIAL=true`, `FULL=true`).
    #[inline]
    pub const fn causes_vibration(self) -> bool {
        !matches!(self, Self::Unstable)
    }
}

/// `BigDripleafBlock.ENTITY_DETECTION_MIN_Y = 11` (`11.0f / 16.0f == 0.6875f`).
pub const BIG_DRIPLEAF_ENTITY_DETECTION_MIN_Y: f32 = 0.6875;

/// `BigDripleafBlock.canEntityTilt` (`@0-33`):
/// `entity.onGround() && entity.position().y > (double)((float)pos.getY() + 0.6875f)`.
#[inline]
pub fn big_dripleaf_can_entity_tilt(on_ground: bool, feet_y: f64, block_y: i32) -> bool {
    on_ground && feet_y > (block_y as f32 + BIG_DRIPLEAF_ENTITY_DETECTION_MIN_Y) as f64
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BigDripleafTransition {
    pub tilt: BigDripleafTilt,
    pub schedule_delay: Option<i32>,
    pub emit_block_change: bool,
}

fn schedule_tilt(old_tilt: BigDripleafTilt, new_tilt: BigDripleafTilt) -> BigDripleafTransition {
    let delay = new_tilt.delay_until_next_state();
    BigDripleafTransition {
        tilt: new_tilt,
        schedule_delay: (delay != -1).then_some(delay),
        emit_block_change: new_tilt.causes_vibration() && new_tilt != old_tilt,
    }
}

/// `BigDripleafBlock.entityInside` (`@0-49`): never mutates player; server-only tilt `NONE -> UNSTABLE`.
#[inline]
pub fn big_dripleaf_entity_inside(
    is_client_side: bool,
    tilt: BigDripleafTilt,
    has_neighbor_signal: bool,
    on_ground: bool,
    feet_y: f64,
    block_y: i32,
) -> Option<BigDripleafTransition> {
    if !is_client_side
        && tilt == BigDripleafTilt::None
        && big_dripleaf_can_entity_tilt(on_ground, feet_y, block_y)
        && !has_neighbor_signal
    {
        Some(schedule_tilt(tilt, BigDripleafTilt::Unstable))
    } else {
        None
    }
}

/// `BigDripleafBlock.tick` (`@0-89`): neighbor redstone signal resets to `NONE`; otherwise steps
/// `UNSTABLE -> PARTIAL (10t) -> FULL (100t) -> NONE (-1)`.
#[inline]
pub fn big_dripleaf_tick(tilt: BigDripleafTilt, has_neighbor_signal: bool) -> BigDripleafTransition {
    if has_neighbor_signal {
        return schedule_tilt(tilt, BigDripleafTilt::None);
    }
    match tilt {
        BigDripleafTilt::Unstable => schedule_tilt(tilt, BigDripleafTilt::Partial),
        BigDripleafTilt::Partial => schedule_tilt(tilt, BigDripleafTilt::Full),
        BigDripleafTilt::Full => schedule_tilt(tilt, BigDripleafTilt::None),
        BigDripleafTilt::None => BigDripleafTransition {
            tilt: BigDripleafTilt::None,
            schedule_delay: None,
            emit_block_change: false,
        },
    }
}

/// `EndPortalBlock.SHAPE` / `getEntityInsideCollisionShape` (`Block.column(16.0, 6.0, 12.0)`).
#[inline]
pub const fn end_portal_inside_aabb() -> Aabb {
    Aabb::block_column(16.0, 6.0, 12.0)
}

/// `Portal.getPortalTransitionTime()` default (`0` ticks for `EndPortalBlock` and `EndGatewayBlock`).
pub const END_PORTAL_TRANSITION_TICKS: i32 = 0;

/// `WitherRoseBlock.getBeeInteractionEffect` (`MobEffects.WITHER`, `40` ticks, amplifier `0`).
pub const WITHER_ROSE_EFFECT_DURATION_TICKS: i32 = 40;
pub const WITHER_ROSE_EFFECT_AMPLIFIER: i32 = 0;

/// `WitherRoseBlock.entityInside` (`@0-64`): server-only, non-peaceful, living, not wither-invulnerable.
#[inline]
pub const fn wither_rose_applies_effect(
    is_server_level: bool,
    difficulty: u8,
    is_living: bool,
    is_invulnerable_to_wither: bool,
) -> bool {
    is_server_level && difficulty != 0 && is_living && !is_invulnerable_to_wither
}

// ============================================================================
// 4. The five scheduled devices: what a scheduled turn makes of a crossing
// ============================================================================
//
// A redstone device holds a **field**; while the field and what feeds it disagree a crossing is
// owed (`redstone::owes`), and the crossing writes the field and names the tick its output next
// changes at. `redstone` owns the rules and the delays; this module is what a *world* does with one
// crossing — the write, the tick owed next, and the cell that hears it — so a world's turn is one
// struct per device and the calendar gains no rule. Every number is the rule's row; the caller
// supplies only the cell and the two reads a device makes of its neighbours.

pub mod scheduled {
    use super::*;
    use crate::redstone::{
        comparator, diode_tick, observer_tick, repeater_game_delay, torch, DiodeTick, ObserverTick,
        OBSERVER,
    };
    use crate::ticks::TickPriority;

    /// Where a crossing is announced. A device's field is read by its neighbours, so a write is
    /// only half the crossing: the cell that reads it must re-read itself, and that is a rule, not
    /// a side effect.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Announce {
        /// No cell hears it: the write changes nothing another rule reads.
        Nothing,
        /// The one cell the output leaves by, and its neighbours except the device itself —
        /// `DiodeBlock.updateNeighborsInFront`, which is `FACING.getOpposite()`.
        Front(Direction),
        /// Every neighbour of the cell — a torch answers on every face but one, so every face
        /// hears the change.
        Around,
    }

    /// One scheduled turn: the field it writes, the tick it owes next, and who hears it. The three
    /// are what every device in the jar's `blockTicks` queue has in common, so a device is a row of
    /// this and never a code path in the world.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Turn {
        pub write: Option<StateId>,
        pub next: Option<(u32, TickPriority)>,
        pub announce: Announce,
    }

    impl Turn {
        /// The turn of a row whose field did not move and whose queue is empty: silence, which is a
        /// result and not a miss.
        pub const QUIET: Turn = Turn { write: None, next: None, announce: Announce::Nothing };

        /// A field written with no tick owed after it.
        fn wrote(state: StateId) -> Turn {
            Turn { write: Some(state), ..Turn::QUIET }
        }

        /// The delay as the calendar's own type: `Option<(i32, TickPriority)>` is `redstone::Delay`.
        fn owing(due: Option<(i32, TickPriority)>, mut turn: Turn) -> Turn {
            turn.next = due.map(|(ticks, priority)| (ticks.max(0) as u32, priority));
            turn
        }
    }

    /// A state's boolean property, with the jar's own default for the devices that always carry it.
    #[inline]
    fn on(state: StateId, property: &str) -> bool {
        state.get(property) == Some("true")
    }

    /// `DiodeBlock`: a repeater or a comparator — `powered` is the field, `FACING` is the **input**
    /// side, so the output leaves at `FACING.getOpposite()`. The repeater's delay is its `DELAY`
    /// setting doubled (`repeater_game_delay`); a comparator has no setting, so it reads the same
    /// row at setting `1` — `COMPARATOR`'s own two-tick delay, held once in `redstone`.
    ///
    /// `locked` (`isLocked`) and `should_turn_on` (`shouldTurnOn`) are the world's reads and the
    /// caller's; everything else is the state's.
    pub fn diode(state: StateId, locked: bool, should_turn_on: bool) -> Turn {
        let powered = on(state, "powered");
        let setting = state.get("delay").and_then(|d| d.parse().ok()).unwrap_or(1);
        let facing = state.direction("facing").opposite();
        let tick = diode_tick(locked, powered, should_turn_on, repeater_game_delay(setting));
        let field = |powered: bool| state.with_bool("powered", powered);
        match tick {
            // `isLocked`: the queued tick is dropped and the field does not move.
            DiodeTick::IgnoredLocked | DiodeTick::NoChange => Turn::QUIET,
            DiodeTick::TurnOn { held_off_after } => {
                let turn = Turn::owing(held_off_after, Turn::wrote(field(true)));
                Turn { announce: Announce::Front(facing), ..turn }
            }
            DiodeTick::TurnOff => {
                Turn { announce: Announce::Front(facing), ..Turn::wrote(field(false)) }
            }
        }
    }

    /// `ObserverBlock.tick`: `POWERED` moves and the cell out of the back of it hears the change;
    /// a pulse that turned on owes its off at `OBSERVER` (`ObserverTick::PowerOn`'s `off_after`).
    pub fn observer(state: StateId) -> Turn {
        let facing = state.direction("facing").opposite();
        let turn = match observer_tick(on(state, "powered")) {
            ObserverTick::PowerOff => Turn::wrote(state.with_bool("powered", false)),
            ObserverTick::PowerOn { off_after } => Turn::owing(
                Some((off_after, OBSERVER.1)),
                Turn::wrote(state.with_bool("powered", true)),
            ),
        };
        Turn { announce: Announce::Front(facing), ..turn }
    }

    /// `DispenserBlock.tick`: the scheduled turn runs `dispenseFrom` and clears `TRIGGERED`; the
    /// neighbours hear the clear. The dispense itself is `containers`' row — a loot table and an
    /// inventory — and is not this module's: what a **calendar** does with the turn is the field's
    /// end, which is here.
    pub fn dispenser(state: StateId) -> Turn {
        if !on(state, "triggered") {
            return Turn::QUIET;
        }
        Turn { announce: Announce::Around, ..Turn::wrote(state.with_bool("triggered", false)) }
    }

    /// `RedstoneTorchBlock.tick` (and its wall form): the field is `LIT`, the input is the
    /// neighbour signal **inverted** (`owes(lit, !signal)`), and the window that ends a fit of
    /// toggling lives in `Toggles` — the jar's per-torch list, which the caller keeps per cell.
    ///
    /// A burnt-out torch owes its restart at `TORCH_RESTART`; a toggle owes nothing after itself,
    /// because the next crossing is the one a neighbour's change schedules (`neighborChanged`),
    /// which is exactly why a torch loop is a *chain* and not a period the wheel has to hold.
    pub fn torch(state: StateId, signal: bool, toggles: &mut torch::Toggles, now: i64) -> Turn {
        let lit = on(state, "lit");
        let tick = torch::tick(lit, signal, toggles, now);
        let moved = tick.lit != lit;
        let turn = if moved {
            Turn::owing(tick.restart_after, Turn::wrote(state.with_bool("lit", tick.lit)))
        } else {
            Turn::owing(tick.restart_after, Turn::QUIET)
        };
        Turn {
            announce: if moved { Announce::Around } else { Announce::Nothing },
            ..turn
        }
    }

    /// `RedstoneLampBlock.tick` @0-41: the turn is only the **darkening** half of `lamp_edge` — a
    /// lit lamp whose signal came back while its turn was owed stays lit — and the write carries
    /// `CLIENTS` alone (@36-37: `setBlock(…, 2)`), so nothing hears it: a lamp is the end of a wire.
    pub fn lamp(state: StateId, signal: bool) -> Turn {
        match crate::redstone::lamp_edge(on(state, "lit"), signal) {
            crate::redstone::LampEdge::Darken => Turn::wrote(state.with_bool("lit", false)),
            _ => Turn::QUIET,
        }
    }

    /// The strips a comparator's turn needs that are *not* the diode's: its output is analog, so
    /// "should it turn on" is `calculate_output_signal` read as a bit — one rule, `redstone`'s.
    pub const fn comparator_turns_on(input: i32, side: i32, mode: comparator::Mode) -> bool {
        comparator::should_turn_on(input, side, mode)
    }
}

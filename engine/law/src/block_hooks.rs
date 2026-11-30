//! Position-offset collision shapes (`BambooStalkBlock`, `SpeleothemBlock`), ShulkerBox
//! shape/animation/open/break rules, and the world's non-player block hooks. Every rule here is a
//! row of one generator, and the table names which:
//!
//! | rule | generator | parameters |
//! |---|---|---|
//! | `get_xz_offset`, `bamboo_outline_aabb` | `cell` | the seed nibbles and the cap (`1/4`, `1/8`) |
//! | ShulkerBox shape, sweep, `canOpen`, push | `sweep` | the progress band and the facing |
//! | ShulkerBox animation | `clock` | `Crossing<f32>`: step `0.1`, from `0`/`1`, land on the bound |
//! | `evaluate_entity_inside`, `evaluate_step_on` | `contact` | the entity kind, the gates, the action |
//! | `detector_rail_*` | `contact` + `clock` + `cell` | the row's field and deadline; `owes` |
//! | `hopper_suck_aabb`, `detector_rail_search_bb` | `contact` | the box a body must meet |
//! | cauldron, `big_dripleaf_*` | `cell` + `clock` | the fill level; the tilt's `10`/`100` |
//! | `wither_rose_applies_effect` | `contact` | difficulty, living, invulnerable |
//!
//! Block identity is strictly data-driven (`BlockId` and properties, never block-name strings).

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
    pub schedule_tick_delay: Option<u32>,
    pub update_comparator_output: bool,
}

/// What a crossing writes, in the row's own columns: the field the cell now holds, whether it moved,
/// and the deadline the crossing owes.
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

/// The rail's certificate, read off the row rather than a flag: the field is the row's map of the
/// trigger, the move is [`crate::redstone::owes`] against the field it held, and the deadline is the
/// row's own press.
pub fn detector_rail_certificate(powered: bool, has_minecart: bool) -> RailCertificate {
    let row = crate::sensors::DETECTOR_RAIL;
    let field = row.field(has_minecart as i32) > 0;
    RailCertificate {
        field,
        moved: crate::redstone::owes(powered, field),
        owed: row.owed(field),
    }
}

/// `DetectorRailBlock.entityInside` (`@0-29`) and `checkPressed` (`@116-231`) in one rule: a cell
/// whose field is already up has a deadline outstanding, so a second crossing recomputes nothing —
/// the emptiness is the proof ([`RailCertificate`]). A fresh crossing checks `canSurvive`, writes the
/// row's field with the row's flags, owes the row's deadline and always updates the comparator; the
/// passing entity is never inspected.
#[inline]
pub fn detector_rail_entity_inside(
    powered: bool,
    can_survive: bool,
    has_minecart: bool,
) -> Option<DetectorRailResult> {
    if powered {
        return None;
    }
    if !can_survive {
        return Some(DetectorRailResult {
            new_powered: powered,
            set_block_flags: None,
            schedule_tick_delay: None,
            update_comparator_output: false,
        });
    }
    let certificate = detector_rail_certificate(powered, has_minecart);
    let flags = crate::sensors::DETECTOR_RAIL.flags.unwrap_or(0);
    Some(DetectorRailResult {
        new_powered: certificate.field,
        set_block_flags: certificate.moved.then_some(flags),
        schedule_tick_delay: certificate.owed,
        update_comparator_output: true,
    })
}

/// The sculk sensor's phase as a certificate rather than a stored flag: a step in the inactive phase
/// enqueues the phase's end and a later step that re-arms it cancels that end
/// ([`crate::sensors::SCULK_SENSOR`], whose `press` is the table's declared hole, so this is `None`).
pub const fn sculk_phase_until(step_starts_phase: bool) -> Option<u32> {
    if step_starts_phase { crate::sensors::SCULK_SENSOR.press } else { None }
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

/// One row of the contact census: what a body touching the cell does. `holds` is the row's gates —
/// the entity kind and the contexts that must hold — and `action` is what the row writes. A row whose
/// gates do not hold writes nothing, so every arm below is the row and no arm owns a branch.
#[inline]
fn when(holds: bool, action: WorldHookAction) -> WorldHookAction {
    if holds { action } else { WorldHookAction::NoOp }
}

impl HookEvaluation {
    /// A hook never mutates the player; `HOOK_PLAYER_AUDIT` is the row that says so.
    #[inline]
    const fn of(action: WorldHookAction) -> Self {
        Self { player_mutated: false, action }
    }
}

/// Evaluates `entityInside` for the 7 `entityInside` classes (`CropBlock`, `PitcherCropBlock`,
/// `EyeblossomBlock`, `LilyPadBlock`, `FrogspawnBlock`, `HopperBlock`, `DetectorRailBlock`): one row
/// per class — its entity kind, its gates, its action — and no arm of its own.
pub fn evaluate_entity_inside(
    block: NonPlayerHookBlock,
    entity: HookEntityKind,
    ctx: HookContext,
) -> HookEvaluation {
    use HookEntityKind as Kind;
    use NonPlayerHookBlock as Block;
    let action = if ctx.is_client_side {
        WorldHookAction::NoOp
    } else {
        match block {
            Block::Crop { .. } | Block::PitcherCrop { .. } => when(
                ctx.is_server_level && entity == Kind::Ravager && ctx.mob_griefing,
                WorldHookAction::DestroyBlock { drop: true },
            ),
            Block::Eyeblossom { attracts_bees, .. } => when(
                !ctx.peaceful_difficulty && attracts_bees && matches!(entity, Kind::Bee { has_poison: false }),
                WorldHookAction::PoisonBee,
            ),
            Block::LilyPad { .. } => when(
                ctx.is_server_level && entity == Kind::Boat,
                WorldHookAction::DestroyBlock { drop: true },
            ),
            Block::Frogspawn { .. } => when(
                entity == Kind::FallingBlock,
                WorldHookAction::DestroyBlock { drop: false },
            ),
            Block::Hopper { has_block_entity, .. } => when(
                has_block_entity
                    && matches!(entity, Kind::Item { non_empty: true })
                    && ctx.entity_intersects_suck_aabb,
                WorldHookAction::HopperTryMoveItems,
            ),
            Block::DetectorRail { powered, can_survive, .. } => {
                detector_rail_entity_inside(powered, can_survive, ctx.detector_has_minecart)
                    .map_or(WorldHookAction::NoOp, WorldHookAction::DetectorRailCheck)
            }
            _ => WorldHookAction::NoOp,
        }
    };
    HookEvaluation::of(action)
}

/// Evaluates `stepOn` for `SculkSensorBlock` / `CalibratedSculkSensorBlock`, `SculkShriekerBlock`,
/// `RedStoneOreBlock`, and `TurtleEggBlock` — rows of the same census, on the other trigger.
pub fn evaluate_step_on(
    block: NonPlayerHookBlock,
    entity: HookEntityKind,
    ctx: HookContext,
) -> HookEvaluation {
    use HookEntityKind as Kind;
    use NonPlayerHookBlock as Block;
    let action = match block {
        Block::SculkSensor { phase_inactive, has_block_entity, can_receive_step, .. } => when(
            !ctx.is_client_side
                && ctx.is_server_level
                && phase_inactive
                && entity != Kind::Warden
                && has_block_entity
                && can_receive_step,
            WorldHookAction::SculkScheduleVibration,
        ),
        Block::SculkShrieker { shrieking, can_respond, has_block_entity, .. } => when(
            ctx.is_server_level
                && !ctx.is_client_side
                && has_block_entity
                && !shrieking
                && (entity == Kind::Player || ctx.shrieker_has_player_source),
            WorldHookAction::SculkShriek {
                schedule_delay: SCULK_SHRIEKER_DELAY,
                try_warn: can_respond,
            },
        ),
        Block::RedStoneOre { lit, .. } => when(
            !ctx.stepping_carefully && !lit,
            WorldHookAction::SetRedstoneOreLit { flags: update_flags::ALL },
        ),
        Block::TurtleEgg { eggs, .. } => when(
            !ctx.stepping_carefully
                && ctx.is_server_level
                && turtle_egg_can_destroy(entity, ctx.mob_griefing)
                && ctx.random_hit_chance,
            if eggs <= 1 {
                WorldHookAction::DestroyBlock { drop: false }
            } else {
                WorldHookAction::TurtleEggDecrease {
                    remaining_eggs: eggs - 1,
                    flags: update_flags::CLIENTS,
                }
            },
        ),
        _ => WorldHookAction::NoOp,
    };
    HookEvaluation::of(action)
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


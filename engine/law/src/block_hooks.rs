//! Position-offset collision shapes (`BambooStalkBlock`, `SpeleothemBlock`), ShulkerBox
//! shape/animation/open/break rules, and non-player/world block hooks (Mojang 26.2).
//!
//! Block identity is strictly data-driven (`BlockId` and properties, never block-name strings).

use crate::basis::cell::{Hook, StateId};
use crate::interact::Direction;
use crate::neighbor::update_flags;
use crate::{Aabb, Axis, BlockPos, CollisionContext, Vec3, World};

/// A state's boolean property, `false` where the block does not carry it: the one spelling of the
/// read every guard, every scheduled turn and every rail makes of a row.
#[inline]
fn on(state: StateId, property: &str) -> bool {
    state.get(property) == Some("true")
}

// ============================================================================
// 1. Position-offset XZ collision (Mth.getSeed, Bamboo, Speleothem / SulfurSpike)
// ============================================================================

// The offset is a shape over a position, so its arithmetic is the cell generator's: a cell's
// `Block` row is shifted by it once, in `cell::models`. These are re-exports, not a second copy.
pub use crate::basis::cell::{
    get_seed, xz_offset_from_keys, BAMBOO_MAX_HORIZONTAL_OFFSET, SPELEOTHEM_MAX_HORIZONTAL_OFFSET,
};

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
    let contract = |step: i32| -(step as f64) * covered;
    aabb_contract(shulker_frame(facing, from.max(to)), contract(sx), contract(sy), contract(sz))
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
    let size = sweep.max.minus(sweep.min);
    let push = |size: f64, step: i32| (size + SHULKER_ENTITY_PUSH_PADDING) * step as f64;
    Vec3::new(push(size.x, sx), push(size.y, sy), push(size.z, sz))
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    // `!canSurvive`: the field stays and no effect follows it — the row's silence.
    if !can_survive {
        return DetectorRailResult { new_powered: powered, ..Default::default() };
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
        HookEntityKind::Player => true,
        HookEntityKind::Ravager | HookEntityKind::Bee { .. } | HookEntityKind::Zombie
        | HookEntityKind::OtherLiving => mob_griefing,
        HookEntityKind::Turtle | HookEntityKind::Bat | HookEntityKind::Boat | HookEntityKind::FallingBlock
        | HookEntityKind::Item { .. } | HookEntityKind::Minecart | HookEntityKind::Warden
        | HookEntityKind::OtherNonLiving => false,
    }
}

/// World-side effect produced when evaluating one of the 12 non-player / world hooks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldHookAction {
    NoOp,
    /// The row names a body that reads a world, so the answer is not this struct's: `world_hooks`'
    /// sensor trampolines, `big_dripleaf_entity_inside`, `farmland_trample_threshold`. The row is
    /// what tells them they own the cell, and `Hook::None` is what tells them they do not.
    WorldOnly,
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
    /// The three facts a row cannot hold: they live in a block entity or in the level's edit, not
    /// in the cell's state. A detector rail's support, and the two sculk answers the entities carry.
    pub detector_can_survive: bool,
    pub sculk_can_receive_step: bool,
    pub shrieker_can_respond: bool,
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
            detector_can_survive: true,
            sculk_can_receive_step: true,
            shrieker_can_respond: true,
        }
    }
}

/// The one `entityInside` evaluator: the row names the family, the family's guard answers, and a
/// guard that does not hold answers nothing. `player_mutated` is unconditionally `false`.
///
/// The jar calls the hook on both sides; the seven `entityInside` bodies that read only server
/// state answer the client the same way a guard that fails does, so the client check is the
/// evaluator's and not a fact of a row.
pub fn evaluate_entity_inside(state: StateId, entity: HookEntityKind, ctx: HookContext) -> HookEvaluation {
    if ctx.is_client_side {
        return HookEvaluation { player_mutated: false, action: WorldHookAction::NoOp };
    }
    let fired = match state.hooks().inside {
        // `CropBlock` / `PitcherCropBlock`: a ravager eating, server side, griefing on.
        Hook::Crop | Hook::PitcherCrop => {
            (ctx.is_server_level && entity == HookEntityKind::Ravager && ctx.mob_griefing)
                .then_some(WorldHookAction::DestroyBlock { drop: true })
        }
        // `EyeblossomBlock`: an unpollinated bee on the open blossom, off peaceful.
        Hook::Eyeblossom => {
            let bee = matches!(entity, HookEntityKind::Bee { has_poison: false });
            (!ctx.peaceful_difficulty && state.block().name() == "open_eyeblossom" && bee)
                .then_some(WorldHookAction::PoisonBee)
        }
        // `LilyPadBlock`: a boat breaks the pad, on the server.
        Hook::LilyPad => (ctx.is_server_level && entity == HookEntityKind::Boat)
            .then_some(WorldHookAction::DestroyBlock { drop: true }),
        // `FrogspawnBlock`: a falling block takes the spawn, and drops nothing.
        Hook::Frogspawn => (entity == HookEntityKind::FallingBlock)
            .then_some(WorldHookAction::DestroyBlock { drop: false }),
        // `HopperBlock`: a non-empty item in the suck box of a hopper with a block entity.
        Hook::Hopper => {
            let item = matches!(entity, HookEntityKind::Item { non_empty: true });
            (state.rules().has_block_entity && item && ctx.entity_intersects_suck_aabb)
                .then_some(WorldHookAction::HopperTryMoveItems)
        }
        // `DetectorRailBlock`: the press check, which itself decides whether anything moves.
        Hook::DetectorRail => detector_rail_entity_inside(
            on(state, "powered"), ctx.detector_can_survive, ctx.detector_has_minecart,
        ).map(WorldHookAction::DetectorRailCheck),
        // The four bodies that read a world rather than a row: `world_hooks`' three sensor
        // trampolines and `big_dripleaf_entity_inside`. The row is what tells each of them it owns
        // the cell; what it does with it is a function of the world and stays there.
        Hook::Button | Hook::PressurePlate | Hook::Tripwire | Hook::BigDripleaf => {
            Some(WorldHookAction::WorldOnly)
        }
        Hook::None | Hook::SculkSensor | Hook::SculkShrieker | Hook::RedStoneOre | Hook::TurtleEgg | Hook::Farmland => None,
    };
    HookEvaluation { player_mutated: false, action: fired.unwrap_or(WorldHookAction::NoOp) }
}

/// The one `stepOn` evaluator. These four disagree about the client side, which is why each guard
/// carries its own check rather than the evaluator's.
pub fn evaluate_step_on(state: StateId, entity: HookEntityKind, ctx: HookContext) -> HookEvaluation {
    let fired = match state.hooks().step {
        // `SculkSensorBlock`: an inactive sensor with a block entity, and never the warden.
        Hook::SculkSensor => {
            let steps = !ctx.is_client_side && ctx.is_server_level && ctx.sculk_can_receive_step
                && state.get("sculk_sensor_phase") == Some("inactive") && entity != HookEntityKind::Warden;
            (steps && state.rules().has_block_entity).then_some(WorldHookAction::SculkScheduleVibration)
        }
        // `SculkShriekerBlock`: a player (or a player source) on a silent shrieker with a block
        // entity; `can_respond` is the warning it may raise.
        Hook::SculkShrieker => {
            let player = entity == HookEntityKind::Player || ctx.shrieker_has_player_source;
            let silent = ctx.is_server_level && !ctx.is_client_side && state.rules().has_block_entity
                && !on(state, "shrieking") && player;
            silent.then_some(WorldHookAction::SculkShriek {
                schedule_delay: SCULK_SHRIEKER_DELAY,
                try_warn: ctx.shrieker_can_respond,
            })
        }
        // `RedStoneOreBlock`: an unlit ore lights, unless the stepper is careful.
        Hook::RedStoneOre => (!ctx.stepping_carefully && !on(state, "lit"))
            .then_some(WorldHookAction::SetRedstoneOreLit { flags: update_flags::ALL }),
        // `TurtleEggBlock`: a permitted body takes one egg, or the block on the last.
        Hook::TurtleEgg => {
            let eggs: u8 = state.get("eggs").and_then(|e| e.parse().ok()).unwrap_or(1);
            let fires = !ctx.stepping_carefully && ctx.is_server_level && ctx.random_hit_chance
                && turtle_egg_can_destroy(entity, ctx.mob_griefing);
            if fires && eggs > 1 {
                Some(WorldHookAction::TurtleEggDecrease { remaining_eggs: eggs - 1, flags: update_flags::CLIENTS })
            } else {
                fires.then_some(WorldHookAction::DestroyBlock { drop: false })
            }
        }
        Hook::None | Hook::Crop | Hook::PitcherCrop | Hook::Eyeblossom | Hook::LilyPad | Hook::Frogspawn
        | Hook::Hopper | Hook::DetectorRail | Hook::Button | Hook::PressurePlate | Hook::Tripwire
        | Hook::BigDripleaf | Hook::Farmland => None,
    };
    HookEvaluation { player_mutated: false, action: fired.unwrap_or(WorldHookAction::NoOp) }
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
        BigDripleafTilt::Full | BigDripleafTilt::None => schedule_tilt(tilt, BigDripleafTilt::None),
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

    /// Canonical `basis::clock::CellDeadline` for a scheduled turn's `(delay, priority)`.
    #[inline]
    pub const fn deadline(delay: i64, priority: TickPriority) -> crate::basis::clock::CellDeadline {
        crate::basis::clock::CellDeadline::new(delay, priority)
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

// ---- 5. Gameplay blocks (Mojang 26.2): one law per entry point, at its bytecode offsets. Four are
// ---- another file's and only named: the powder's `shouldSolidify` (`falling`), the composter's
// ---- `addItem`/`tick` (`place`), the bulb's crossing (`redstone::copper_bulb`), the bed's blast.

/// `BedBlock.useWithoutItem` (`@0-241`), in the jar's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BedUse {
    /// `@0-10`: `SUCCESS_SERVER` before anything is read.
    Client,
    /// `@45-56`: the foot's `FACING` cell is not a bed, so the click is `CONSUME`.
    HeadMissing,
    /// `@73-180`: the error overlay, both halves removed, then `Blast::BED` at the head's centre.
    Explodes,
    /// `@197-203`: `OCCUPIED` and a villager woke (`kickVillagerOutOfBed`, `AABB(pos)`).
    OccupiedKicked,
    /// `@206-213`: `OCCUPIED`, and the overlay says `"block.minecraft.bed.occupied"` (`@208-210`).
    OccupiedShown,
    /// `@220-236`: `player.startSleepInBed`.
    Sleep,
}
/// `BedBlock.useWithoutItem` (`@0-241`): the `BedRule` is read at the **head** (`@57-71`), which is
/// why the foot's half is resolved first; `other_half_is_bed` is that read.
pub const fn bed_use(
    is_client: bool,
    is_head: bool,
    other_half_is_bed: bool,
    explodes: bool,
    occupied: bool,
    villager_woken: bool,
) -> BedUse {
    if is_client {
        return BedUse::Client;
    }
    if !is_head && !other_half_is_bed {
        return BedUse::HeadMissing;
    }
    if explodes {
        return BedUse::Explodes;
    }
    if occupied {
        return if villager_woken { BedUse::OccupiedKicked } else { BedUse::OccupiedShown };
    }
    BedUse::Sleep
}
/// `BedBlock.useWithoutItem @108-125`: the half that goes with the head is
/// `pos.relative(FACING.getOpposite())`; `@24-38` walks a foot to `pos.relative(FACING)`.
#[inline]
pub fn bed_other_half(pos: BlockPos, facing: Direction) -> BlockPos {
    let step = facing.opposite().step();
    [pos[0] + step[0], pos[1] + step[1], pos[2] + step[2]]
}
/// `BedBlock.getStateForPlacement @0-67`: the head's cell must be replaceable and inside the border.
#[inline]
pub const fn bed_placement_allowed(other_half_replaceable: bool, within_border: bool) -> bool {
    other_half_replaceable && within_border
}

/// `BedBlock.getNeighbourDirection @261-270`: the side the partner half sits on — the foot's
/// `FACING`, the head's opposite. `updateShape` answers only a change from this side.
#[inline]
pub const fn bed_partner_direction(part_is_foot: bool, facing: Direction) -> Direction {
    if part_is_foot { facing } else { facing.opposite() }
}

/// The bed a bed head drops: `data/minecraft/loot_table/blocks/<color>_bed.json` (all sixteen the
/// same shape) — the pool's `survives_explosion` passes in every context that reaches a drop here
/// (no explosion radius is written for the interactions the law plays), and the entry's
/// `block_state_property part=head` lets only the head drop, one bed item of its own color; the
/// foot drops nothing. `loot.tsv` refuses the row (`condition block_state_property`), so the rule
/// is here, as the sixteen rows the jar's tables state.
pub fn bed_drop(block: &str, part: Option<&str>) -> Option<&'static str> {
    if part != Some("head") {
        return None;
    }
    Some(match block {
        "white_bed" => "minecraft:white_bed",
        "orange_bed" => "minecraft:orange_bed",
        "magenta_bed" => "minecraft:magenta_bed",
        "light_blue_bed" => "minecraft:light_blue_bed",
        "yellow_bed" => "minecraft:yellow_bed",
        "lime_bed" => "minecraft:lime_bed",
        "pink_bed" => "minecraft:pink_bed",
        "gray_bed" => "minecraft:gray_bed",
        "light_gray_bed" => "minecraft:light_gray_bed",
        "cyan_bed" => "minecraft:cyan_bed",
        "purple_bed" => "minecraft:purple_bed",
        "blue_bed" => "minecraft:blue_bed",
        "brown_bed" => "minecraft:brown_bed",
        "green_bed" => "minecraft:green_bed",
        "red_bed" => "minecraft:red_bed",
        "black_bed" => "minecraft:black_bed",
        _ => return None,
    })
}

/// `BITES` is `BITES_0_6`; `getOutputSignal @0-6` is `(7 - bites) * 2` — `14` uncut, `2` at the end.
pub const CAKE_MAX_BITES: u8 = 6;
#[inline]
pub const fn cake_output_signal(bites: u8) -> i32 {
    (7 - bites as i32) * 2
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CakeEat {
    /// `@62-87`: the next slice, `setBlock(..., 3)`.
    Slice(u8),
    /// `@91-106`: `removeBlock(pos, false)` and `BLOCK_DESTROY`, no drop.
    Finished,
}
/// `CakeBlock.eat` (`@0-115`): `!player.canEat(false)` is `PASS` (`@0-11`); else `2` food, `0.1f`
/// saturation and the `EAT` event, then `BITES + 1` — or the cake goes at its last value.
pub const fn cake_eat(can_eat: bool, bites: u8) -> Option<CakeEat> {
    if !can_eat {
        return None;
    }
    if bites < CAKE_MAX_BITES {
        Some(CakeEat::Slice(bites + 1))
    } else {
        Some(CakeEat::Finished)
    }
}
/// `CakeBlock.canSurvive @0-13` is `getBlockState(pos.below()).isSolid()`; `updateShape @0-42`
/// answers `AIR` on a `DOWN` change when it fails.
#[inline]
pub const fn cake_shape_becomes_air(dir: Direction, below_solid: bool) -> bool {
    matches!(dir, Direction::Down) && !below_solid
}

/// `Blocks` builds `CampfireBlock(true, 1, …)` (`lambda$static$310`) and `(false, 2, …)`
/// (`lambda$static$311`); `<init>@10-12` stores the number `entityInside` hurts by.
pub const CAMPFIRE_FIRE_DAMAGE: i32 = 1;
pub const SOUL_CAMPFIRE_FIRE_DAMAGE: i32 = 2;
/// `CampfireBlock.entityInside @0-55`: `LIT` and a living body take `(float) fireDamage` with
/// `damageSources().campfire()`, and the parent's hook runs on every path.
#[inline]
pub const fn campfire_burns(lit: bool, fire_damage: i32, living: bool) -> Option<f32> {
    if lit && living { Some(fire_damage as f32) } else { None }
}
/// `CampfireBlock.onProjectileHit @0-95`: server, burning, `mayInteract`, not lit, not waterlogged —
/// then `LIT = true` with flags `11` (`@88-90`).
#[inline]
pub const fn campfire_projectile_lights(
    server: bool,
    projectile_on_fire: bool,
    may_interact: bool,
    lit: bool,
    waterlogged: bool,
) -> bool {
    server && projectile_on_fire && may_interact && !lit && !waterlogged
}
/// `CampfireBlock.placeLiquid @0-140`: a water source floods a campfire that is not waterlogged; the
/// flame it had is extinguished first (`@42-78`, sound then `dowse`), then `WATERLOGGED = true,
/// LIT = false` with flags `3` and the fluid's own tick. `Some(lit_before)` is that flame.
#[inline]
pub const fn campfire_place_liquid(waterlogged: bool, is_water: bool, lit: bool) -> Option<bool> {
    if waterlogged || !is_water { None } else { Some(lit) }
}
/// `CampfireBlock.isSmokeyPos @0-80` (a bee's sedation): down `1..=5`, a lit campfire is smoke; a
/// cell meeting `SHAPE_VIRTUAL_POST` (`Block.column(4.0, 0.0, 16.0)`) ends it with the cell below.
/// Each answer is `(lit, blocks_post, lit_below)`; `getTicker @0-98` cooks while `lit`.
pub fn campfire_sedates(mut column: impl FnMut(i32) -> (bool, bool, bool)) -> bool {
    for i in 1..=5 {
        let (lit, blocks_post, lit_below) = column(i);
        if lit {
            return true;
        }
        if blocks_post {
            return lit_below;
        }
    }
    false
}

/// `Vec3.offsetRandomXZ @0-29` is `(nextFloat() - 0.5f) * 0.7f` on x and z, in f32 then widened;
/// `extractProduce @7-17` starts at `atLowerCornerWithOffset(pos, 0.5, 1.01, 0.5)`, and the entity's `setDefaultPickUpDelay` is `10`.
pub const COMPOSTER_PRODUCE_SPREAD: f32 = 0.7;
pub const COMPOSTER_PRODUCE_XZ: f64 = 0.5;
pub const COMPOSTER_PRODUCE_Y: f64 = 1.01;
/// `ComposterBlock.extractProduce @0-105`: the bone meal's position from the two `nextFloat` draws,
/// `first` then `second`.
#[inline]
pub fn composter_produce_pos(pos: BlockPos, first: f32, second: f32) -> Vec3 {
    let spread = |f: f32| f64::from((f - 0.5) * COMPOSTER_PRODUCE_SPREAD);
    Vec3::new(
        f64::from(pos[0]) + COMPOSTER_PRODUCE_XZ + spread(first),
        f64::from(pos[1]) + COMPOSTER_PRODUCE_Y,
        f64::from(pos[2]) + COMPOSTER_PRODUCE_XZ + spread(second),
    )
}
/// `ComposterBlock.useItemOn @0-125`, which gates `addItem` (`place::composter_add_item`) only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposterUse {
    /// `@15-34`, `@109-124`: `READY` (`8`) or not compostable — the parent's answer.
    Pass,
    /// `@37-41`, and the client at `@44-48`: full but not ready (`7`), `SUCCESS`, nothing written.
    Holds,
    /// `@51-102`: the server runs `addItem` and `levelEvent(1500, pos, moved ? 1 : 0)`, awards
    /// `ITEM_USED` and shrinks the stack.
    Fills,
}
#[inline]
pub const fn composter_use_item_on(level: u8, in_table: bool) -> ComposterUse {
    if level >= crate::place::COMPOSTER_READY || !in_table {
        ComposterUse::Pass
    } else if level >= crate::place::COMPOSTER_MAX_LEVEL {
        ComposterUse::Holds
    } else {
        ComposterUse::Fills
    }
}

/// `ConcretePowderBlock.onLand @0-24`: `shouldSolidify` (`falling::concrete_powder_should_solidify`)
/// decides whether the landed cell becomes concrete with flags `3`; `getStateForPlacement @0-42`
/// asks it of the **replaced** cell, so powder placed into water is concrete at once.
#[inline]
pub const fn concrete_powder_on_land(should_solidify: bool) -> Option<i32> {
    if should_solidify { Some(update_flags::ALL) } else { None }
}

/// `CopperBulbBlock.checkAndFlip @0-117`: the crossing is `redstone::copper_bulb`'s (`@7-25` no-op
/// when `flag == POWERED`, `@29-56` the falling-edge `LIT` cycle); the sound is the **new** light's
/// (`@58-90`, `SoundSource.BLOCKS`) and the write is `POWERED = flag`, flags `3` (`@93-115`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopperBulbSound {
    TurnOn,
    TurnOff,
}
/// `checkAndFlip @0-117`: `Some((lit, powered, sound))` is the state to write and the sound to play.
#[inline]
pub const fn copper_bulb_flip(
    lit: bool,
    powered: bool,
    signal: bool,
) -> Option<(bool, bool, CopperBulbSound)> {
    match crate::redstone::copper_bulb::check_and_flip(lit, powered, signal) {
        None => None,
        Some((lit, powered)) => Some((
            lit,
            powered,
            if lit { CopperBulbSound::TurnOn } else { CopperBulbSound::TurnOff },
        )),
    }
}
/// `CopperBulbBlock.onPlace @0-34`: only when the block changed (`!state.is(oldState.getBlock())`)
/// and on a server; `neighborChanged @0-22`: a server only.
#[inline]
pub const fn copper_bulb_runs(block_changed: bool, is_server: bool) -> bool {
    block_changed && is_server
}

/// `AGE`'s last value: a flower at `5` is dead and its random tick returns at `@43-49`.
pub const CHORUS_DEAD_AGE: i32 = 5;
/// `placeGrownFlower @24-30` / `placeDeadFlower @24-30`, both written with flags `2`.
pub const CHORUS_GROWN_EVENT: i32 = 1033;
pub const CHORUS_DEAD_EVENT: i32 = 1034;
/// What the cell below a chorus flower is, as the flower reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChorusBelow {
    /// `BlockTags.SUPPORTS_CHORUS_FLOWER`.
    Support,
    /// `ChorusFlowerBlock.plant`.
    Plant,
    Air,
    Other,
}
/// `ChorusFlowerBlock.randomTick @95-159`: `i` starts at `1` and grows per plant walking down (four
/// steps, `@101-104`); `supported` (`@150`) is set when the walk stops on the support tag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChorusRun {
    pub plants: i32,
    pub supported: bool,
}
#[inline]
pub fn chorus_run(mut below: impl FnMut(i32) -> ChorusBelow) -> ChorusRun {
    let mut run = ChorusRun { plants: 1, supported: false };
    for _ in 0..4 {
        match below(run.plants + 1) {
            ChorusBelow::Plant => run.plants += 1,
            ChorusBelow::Support => {
                run.supported = true;
                return run;
            }
            _ => return run,
        }
    }
    run
}
/// `ChorusFlowerBlock.randomTick @50-207`: whether this tick grows. `age >= 5` returns (`@43-49`);
/// a support below grows without a draw (`@66-80`); a plant below grows when
/// `j < 2 || j <= nextInt(supported ? 5 : 4)` (`@162-191`, `@187` skips the flag when `j > draw`);
/// air below grows (`@196-205`); anything else does not. `draw` is that `nextInt`.
pub const fn chorus_can_grow(age: i32, below: ChorusBelow, run: ChorusRun, draw: i32) -> bool {
    if age >= CHORUS_DEAD_AGE {
        return false;
    }
    match below {
        ChorusBelow::Support | ChorusBelow::Air => true,
        ChorusBelow::Plant => run.plants < 2 || run.plants <= draw,
        ChorusBelow::Other => false,
    }
}
/// `randomTick @0-27`: `isEmptyBlock(pos.above()) && above.getY() <= level.getMaxY()`.
#[inline]
pub const fn chorus_flower_ticks(above_empty: bool, y: i32, max_y: i32) -> bool {
    above_empty && y <= max_y
}
/// `randomTick @271-286`: `k = nextInt(4)`, plus one when the walk found support.
#[inline]
pub const fn chorus_sideways_attempts(supported: bool, draw: i32) -> i32 {
    draw + supported as i32
}
/// `randomTick @320-352`: the sideways cell, its floor and its other horizontal neighbours are
/// empty (`@341-349` excludes the direction's opposite). `@375-408`: a grown attempt leaves a
/// plant in the flower's own cell (`@380-398`); no grown attempt kills it (`@402-405`).
#[inline]
pub const fn chorus_sideways_ok(cell_empty: bool, below_empty: bool, others_empty: bool) -> bool {
    cell_empty && below_empty && others_empty
}
/// A cell as `ChorusPlantBlock` classifies it, and as the flower's neighbours read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChorusCell {
    /// `state.is(this)`.
    Plant,
    /// `state.is(Blocks.CHORUS_FLOWER)`.
    Flower,
    /// `state.is(BlockTags.SUPPORTS_CHORUS_PLANT)`.
    Support,
    Air,
    Other,
}
/// `ChorusFlowerBlock.canSurvive @0-135`: a plant or the support tag below is enough; air below
/// survives only with exactly one plant neighbour and every other neighbour air (a second plant
/// `@106-112`, a non-air non-plant `@127-128`, the answer `@132-134`).
pub fn chorus_flower_can_survive(below: ChorusBelow, sides: [ChorusCell; 4]) -> bool {
    match below {
        ChorusBelow::Plant | ChorusBelow::Support => return true,
        ChorusBelow::Other => return false,
        ChorusBelow::Air => {}
    }
    let mut seen = false;
    for side in sides {
        match side {
            ChorusCell::Plant if seen => return false,
            ChorusCell::Plant => seen = true,
            ChorusCell::Air => {}
            _ => return false,
        }
    }
    seen
}
/// `ChorusFlowerBlock.updateShape @0-45`: any face but `UP` on a cell that no longer survives owes
/// `scheduleTick(pos, this, 1)`; `UP` never asks. `tick @0-16` and `ChorusPlantBlock.tick @0-16`
/// are one body: a cell that no longer survives is `destroyBlock(pos, true)`.
#[inline]
pub const fn chorus_flower_update_shape(dir: Direction, can_survive: bool) -> Option<u32> {
    if !matches!(dir, Direction::Up) && !can_survive { Some(1) } else { None }
}

/// `ChorusPlantBlock.getStateWithConnections @0-315`, as `[down, up, north, east, south, west]`:
/// `DOWN` also accepts the support tag (`@77-110`); `UP` and the sides accept the plant or the flower (`@124-308`).
pub fn chorus_plant_connections(
    below: ChorusCell,
    above: ChorusCell,
    sides: [ChorusCell; 4],
) -> [bool; 6] {
    let cell = |c: ChorusCell| matches!(c, ChorusCell::Plant | ChorusCell::Flower);
    let [north, east, south, west] = sides;
    [
        cell(below) || below == ChorusCell::Support,
        cell(above),
        cell(north),
        cell(east),
        cell(south),
        cell(west),
    ]
}
/// One horizontal neighbour from `ChorusPlantBlock.canSurvive` (`@73-142`): this plant (and whether
/// the cell below it is a plant or the support tag), or air. Anything else ends the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChorusSide {
    pub plant: bool,
    pub supported_below: bool,
    pub air: bool,
}
/// `ChorusPlantBlock.canSurvive @0-171`: `both = !above.isAir() && !below.isAir()`; a plant
/// neighbour with `both` fails (`@100-106`), one supported from below succeeds (`@107-141`), a
/// non-plant neighbour that is not air fails (`@119-128`); after the loop the answer is the cell below (`@145-170`).
pub fn chorus_plant_can_survive(
    below: ChorusCell,
    above_is_air: bool,
    sides: [ChorusSide; 4],
) -> bool {
    let both = !above_is_air && below != ChorusCell::Air;
    for side in sides {
        if side.plant {
            if both {
                return false;
            }
            if side.supported_below {
                return true;
            }
        } else if !side.air {
            return false;
        }
    }
    matches!(below, ChorusCell::Plant | ChorusCell::Support)
}
/// `ChorusPlantBlock.updateShape @0-110`: a doomed cell owes `scheduleTick(pos, this, 1)` (`@10-15`)
/// and keeps `PipeBlock.updateShape`'s answer; a surviving one writes the changed face's property
/// (`@84-109`) to `neighborState.is(this) || neighborState.is(CHORUS_FLOWER) || (dir == DOWN && neighborState.is(SUPPORTS_CHORUS_PLANT))`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChorusPlantShape {
    Schedule(u32),
    Set(bool),
}
#[inline]
pub const fn chorus_plant_update_shape(
    can_survive: bool,
    dir: Direction,
    neighbour: ChorusCell,
) -> ChorusPlantShape {
    if !can_survive {
        return ChorusPlantShape::Schedule(1);
    }
    let value = matches!(neighbour, ChorusCell::Plant | ChorusCell::Flower)
        || (matches!(dir, Direction::Down) && matches!(neighbour, ChorusCell::Support));
    ChorusPlantShape::Set(value)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GolemKind {
    Snow,
    Iron,
    Copper,
}
/// One golem pattern: the aisle rows top first (`BlockPatternBuilder.aisle`, whose first string is
/// height `0` — `translateAndRotate` moves `up * -y`), the cell the golem snaps to (`match.getBlock(x, y, z)`), and the copper golem's chest cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GolemPattern {
    pub golem: GolemKind,
    pub aisle: &'static [&'static str],
    /// `trySpawnGolem@39-42`, `@101-104`, `@157-160`.
    pub spawn: (i32, i32, i32),
    /// `replaceCopperBlockWithChest @1-3`: `(0, 1, 0)`, the copper block under the pumpkin.
    pub chest: Option<(i32, i32, i32)>,
}
/// `getOrCreate*GolemFull` (`@0-72`, `@0-85`, `@0-65`) in `trySpawnGolem`'s order (`@1-51`,
/// `@52-113`, `@114-187`): `^` pumpkin, `#` the material, `~` air.
pub const GOLEM_PATTERNS: [GolemPattern; 3] = [
    GolemPattern { golem: GolemKind::Snow, aisle: &["^", "#", "#"], spawn: (0, 2, 0), chest: None },
    GolemPattern { golem: GolemKind::Iron, aisle: &["~^~", "###", "~#~"], spawn: (1, 2, 0), chest: None },
    GolemPattern { golem: GolemKind::Copper, aisle: &["^", "#"], spawn: (0, 0, 0), chest: Some((0, 1, 0)) },
];
/// A cell of a golem pattern, as its material predicates read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GolemCell {
    Pumpkin,
    Snow,
    Iron,
    Copper,
    Air,
    Other,
}
/// What `trySpawnGolem` does when a pattern matched: `clearPatternBlocks @0-79` sets every pattern
/// cell to air with flags `2` and `levelEvent(2001, pos, id)`; `spawnGolemInWorld @0-107` snaps the
/// entity to `at + (0.5, 0.05, 0.5)`, triggers `SUMMONED_ENTITY` on players within `boundingBox.inflate(5.0)`, and calls `updatePatternBlocks @0-54`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GolemSpawn {
    pub golem: GolemKind,
    /// `IronGolem.setPlayerCreated(true)` (`@88-93`).
    pub player_created: bool,
    pub at: BlockPos,
    pub clear: Vec<BlockPos>,
    /// `replaceCopperBlockWithChest @0-65`: the cell that becomes the chest, facing the pumpkin.
    pub chest: Option<BlockPos>,
}
/// `CarvedPumpkinBlock.trySpawnGolem @0-188`, called from `onPlace @0-20` only when the block
/// changed. `cell(x, y, z)` answers in the pattern's frame — `(0, 0, 0)` the pumpkin, `+x` the
/// width, `+y` **down** from the top row, `+z` the depth the patterns never use, so neither the pumpkin's `FACING` nor the match's forwards moves a cell.
pub fn golem_trigger(
    pumpkin: BlockPos,
    cell: impl Fn(i32, i32, i32) -> GolemCell,
) -> Option<GolemSpawn> {
    for pattern in GOLEM_PATTERNS {
        let matched = pattern.aisle.iter().enumerate().all(|(y, row)| {
            row.chars().enumerate().all(|(x, key)| {
                let want = match key {
                    '^' => GolemCell::Pumpkin,
                    '#' => match pattern.golem {
                        GolemKind::Snow => GolemCell::Snow,
                        GolemKind::Iron => GolemCell::Iron,
                        GolemKind::Copper => GolemCell::Copper,
                    },
                    _ => GolemCell::Air,
                };
                cell(x as i32, y as i32, 0) == want
            })
        });
        if !matched {
            continue;
        }
        let at = |(x, y, z): (i32, i32, i32)| [pumpkin[0] + x, pumpkin[1] - y, pumpkin[2] + z];
        let clear = pattern
            .aisle
            .iter()
            .enumerate()
            .flat_map(|(y, row)| (0..row.chars().count()).map(move |x| (x as i32, y as i32, 0)))
            .map(at)
            .collect();
        return Some(GolemSpawn {
            golem: pattern.golem,
            player_created: pattern.golem == GolemKind::Iron,
            at: at(pattern.spawn),
            clear,
            chest: pattern.chest.map(at),
        });
    }
    None
}

/// `DirtPathBlock.canSurvive @0-36`: `!above.isSolid() || above.getBlock() instanceof FenceGateBlock`.
/// `updateShape @0-45`: only `UP` asks, and a `UP` that broke the survival owes
/// `scheduleTick(pos, this, 1)`; `tick @0-7` then runs `FarmlandBlock.turnToDirt(null, ...)`.
/// `getStateForPlacement @0-46` places dirt with its entities pushed up instead of a path.
#[inline]
pub const fn dirt_path_can_survive(above_solid: bool, above_fence_gate: bool) -> bool {
    !above_solid || above_fence_gate
}
#[inline]
pub const fn dirt_path_update_shape(dir: Direction, can_survive: bool) -> Option<u32> {
    if matches!(dir, Direction::Up) && !can_survive { Some(1) } else { None }
}

/// `BuddingAmethystBlock.randomTick @0-11`: `if (random.nextInt(5) != 0) return`; `@203-211` writes
/// with `setBlockAndUpdate` (flags `3`). `DIRECTIONS = Direction.values()` (`<clinit>@11-14`), so
/// the second draw indexes the enum order, `Direction::ALL`.
pub const BUDDING_AMETHYST_GATE: i32 = 5;
#[inline]
pub const fn budding_direction(draw: i32) -> Direction {
    Direction::ALL[(draw.rem_euclid(6)) as usize]
}
/// The neighbour a bud grows into, as `randomTick` (`@37-155`) reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmethystCell {
    Air,
    /// `Blocks.WATER` with a full fluid state (`canClusterGrowAtState @7-24`); flowing water is
    /// `Other` to that test.
    Water,
    /// A bud or cluster: its size, its `FACING`, and whether its fluid state is water.
    Bud { size: AmethystSize, facing: Direction, fluid_is_water: bool },
    Other,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmethystSize {
    Small,
    Medium,
    Large,
    Cluster,
}
/// What one random tick writes into the neighbour cell: the block, at its default state with
/// `FACING` set, and `WATERLOGGED = state.getFluidState().is(Fluids.WATER)` (`@178-195`) — the **neighbour's** fluid, read before the write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuddingGrowth {
    pub bud: &'static str,
    pub waterlogged: bool,
}
/// `BuddingAmethystBlock.randomTick @48-155`: air grows a small bud, and each size grows one step
/// only when its `FACING` is the drawn direction; anything else writes nothing.
pub fn budding_growth(cell: AmethystCell, dir: Direction) -> Option<BuddingGrowth> {
    let (bud, waterlogged) = match cell {
        AmethystCell::Air => ("small_amethyst_bud", false),
        AmethystCell::Water => ("small_amethyst_bud", true),
        AmethystCell::Bud { size: AmethystSize::Small, facing, fluid_is_water } if facing == dir => {
            ("medium_amethyst_bud", fluid_is_water)
        }
        AmethystCell::Bud { size: AmethystSize::Medium, facing, fluid_is_water } if facing == dir => {
            ("large_amethyst_bud", fluid_is_water)
        }
        AmethystCell::Bud { size: AmethystSize::Large, facing, fluid_is_water } if facing == dir => {
            ("amethyst_cluster", fluid_is_water)
        }
        _ => return None,
    };
    Some(BuddingGrowth { bud, waterlogged })
}

// ============================================================================
// 6. The block gaps: candle, coral, shelf, pot, container and support shells (Mojang 26.2)
// ============================================================================
//
// One law per hook the census row overrides, at the offsets `javap -p -c -constants` prints for 26.2.
// A row whose content is another module's is named, never copied: the brushable block's fall is
// `falling`'s, a beetroot's growth is `growth`'s (`CROP_AGE_3`), a hive's occupants are
// `population`'s, a container's redstone output is `containers`', and a shape belongs to the shape
// generator — which is why none of these classes' `getShape` bodies is here.

/// `Block.canSupportCenter@0-37`: a `DOWN` read of a cell in `#unstable_bottom_center` answers `false`
/// before any face is asked (`@8-26`); every other read is that cell's sturdy face for
/// `SupportType.CENTER` (`@27-37`). `CandleBlock.canSurvive@0-11` is this at `UP`.
#[inline]
pub const fn can_support_center(dir: Direction, unstable_bottom_center: bool, face_sturdy: bool) -> bool {
    !(matches!(dir, Direction::Down) && unstable_bottom_center) && face_sturdy
}

// ---- 6.1 CandleBlock, CandleCakeBlock, AbstractCandleBlock --------------------------------------

/// `AbstractCandleBlock.LIGHT_PER_CANDLE = 3`; `CandleBlock.MIN_CANDLES = 1`, `MAX_CANDLES = 4`.
/// `AbstractCandleBlock.setLit@16` writes with `bipush 11`.
pub const CANDLE_LIGHT_PER_CANDLE: i32 = 3;
pub const CANDLE_MIN_CANDLES: u8 = 1;
pub const CANDLE_MAX_CANDLES: u8 = 4;
pub const CANDLE_SET_LIT_FLAGS: i32 = update_flags::ALL_IMMEDIATE;

/// `CandleBlock.lambda$static$0` (the `LIGHT_EMISSION` function, `@0-35`): `LIT ? 3 * CANDLES : 0`.
pub const fn candle_light_emission(lit: bool, candles: u8) -> i32 {
    if lit { CANDLE_LIGHT_PER_CANDLE * candles as i32 } else { 0 }
}

/// `CandleBlock.getStateForPlacement@0-71`: the cell already holds this candle, so
/// `state.cycle(CANDLES)` (`@12-30`, the fourth wrapping to the first and the water kept), or a fresh
/// candle whose `WATERLOGGED` is the cell's own fluid (`@31-71`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandlePlacement {
    Stacked(u8),
    Fresh { waterlogged: bool },
}

pub const fn candle_placement(same_block: bool, candles: u8, fluid_is_water: bool) -> CandlePlacement {
    if same_block {
        let next = if candles >= CANDLE_MAX_CANDLES { CANDLE_MIN_CANDLES } else { candles + 1 };
        CandlePlacement::Stacked(next)
    } else {
        CandlePlacement::Fresh { waterlogged: fluid_is_water }
    }
}

/// `CandleBlock.canBeReplaced@0-46`: not a secondary use, the held item is this candle, the cell is
/// below `MAX_CANDLES` (`@34` is `iconst_4`).
pub const fn candle_can_be_replaced(secondary_use: bool, same_item: bool, candles: u8) -> bool {
    !secondary_use && same_item && candles < CANDLE_MAX_CANDLES
}

/// `CandleBlock.useItemOn@0-62`: an empty hand with build rights on a lit candle blows it out
/// (`extinguish @34-40`, `SUCCESS @43-46`); anything else is the parent's click (`@47-62`).
pub const fn candle_extinguishes(empty_hand: bool, may_build: bool, lit: bool) -> bool {
    empty_hand && may_build && lit
}

/// `CandleBlock.placeLiquid@0-105`: a water source floods a dry candle — a lit one is dowsed first
/// (`@45-69`, the `Some(true)`), the write then flags `3` (`@76`) and the fluid tick is scheduled
/// (`@83-99`). `None` is no flood (`@13-28`).
pub const fn candle_place_liquid(waterlogged: bool, is_water: bool, lit: bool) -> Option<bool> {
    if waterlogged || !is_water { None } else { Some(lit) }
}

/// `AbstractCandleBlock.onProjectileHit@0-33`: a burning projectile on the server lights a candle that
/// is `canBeLit` — `!WATERLOGGED && !LIT` (`CandleBlock.canBeLit@0-29`), written with `setLit(true)` at
/// flags `11`. `onExplosionHit@0-44` reads the same field the other way.
pub const fn candle_lit_by_projectile(is_client_side: bool, projectile_on_fire: bool, waterlogged: bool, lit: bool) -> bool {
    !is_client_side && projectile_on_fire && !waterlogged && !lit
}

/// `AbstractCandleBlock.onExplosionHit@0-44`: an explosion that may trigger blocks blows out a lit
/// candle (`@7-32`) before the parent runs; `LIT` is the state's, so a cake answers here too.
pub const fn candle_blown_out(can_trigger_blocks: bool, lit: bool) -> bool {
    can_trigger_blocks && lit
}

/// `CandleCakeBlock.candleHit@0-28`: `hit.getLocation().y - hit.getBlockPos().getY() > 0.5`.
pub const fn candle_cake_candle_hit(hit_y: f64, block_y: i32) -> bool {
    hit_y - block_y as f64 > 0.5
}

/// `CandleCakeBlock.useItemOn@0-83`, in the jar's order: flint and steel or a fire charge never lights
/// a cake (`@0-23`); the candle, an empty hand and a flame extinguish it (`@24-67`); anything else is
/// the parent's click (`@68-83`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandleCakeUse {
    Pass,
    Extinguish,
    Parent,
}

pub const fn candle_cake_use(fire_item: bool, candle_hit: bool, empty_hand: bool, lit: bool) -> CandleCakeUse {
    if fire_item {
        CandleCakeUse::Pass
    } else if candle_hit && empty_hand && lit {
        CandleCakeUse::Extinguish
    } else {
        CandleCakeUse::Parent
    }
}

/// `CandleCakeBlock.getAnalogOutputSignal@0-3`: `CakeBlock.FULL_CAKE_SIGNAL`, built in
/// `CakeBlock.<clinit>@17-21` as `getOutputSignal(0)` — an uncut cake's `14`.
pub const CANDLE_CAKE_SIGNAL: i32 = 14;

/// `CandleCakeBlock.useWithoutItem@0-33`: the cake under the candle is eaten through `CakeBlock.eat`
/// at `Blocks.CAKE.defaultBlockState()` (`@8-13`), so the bites read is always `0` — a whole cake,
/// always one slice — and a click that consumed anything spills the candle in this cell (`@15-28`).
pub fn candle_cake_eat(can_eat: bool) -> Option<CakeEat> {
    cake_eat(can_eat, 0)
}

// ---- 6.2 CoralBlock, CoralFanBlock, CoralPlantBlock ---------------------------------------------

/// `CoralBlock.updateShape@14-26` and `BaseCoralPlantTypeBlock.tryScheduleDieTick@14-26`: a drained
/// coral owes its death at `60 + random.nextInt(40)` (`bipush 60`, `bipush 40`).
pub const CORAL_DIE_DELAY: u32 = 60;
pub const CORAL_DIE_SPREAD: i32 = 40;

/// The one thing the family disagrees about: how a drained coral's dead block is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoralForm {
    /// `CoralBlock`: the dead block's default state (`tick@12-19`).
    Full,
    /// `CoralPlantBlock` / `CoralFanBlock`: the dead block with `WATERLOGGED = false` (`@18-28`).
    Plant,
}

/// `CoralBlock.scanForWater@0-58` over `BaseCoralPlantTypeBlock.scanForWater@0-72`: any of the six
/// neighbours' fluid is in `#water` (`Direction.values()` order, `@18-54`), after the plant form's own
/// `WATERLOGGED` (`@1-17`). The full block has no such property, so it passes `false`.
pub fn coral_scan_for_water(waterlogged: bool, neighbour_is_water: impl Fn(Direction) -> bool) -> bool {
    waterlogged || Direction::ALL.into_iter().any(neighbour_is_water)
}

/// `CoralBlock.tick@0-23`, `CoralPlantBlock.tick@0-36` and `CoralFanBlock.tick@0-36`: a coral that
/// still touches water writes nothing; a drained one dies into its form, flags `2` (`iconst_2` —
/// `CoralBlock@18`, `CoralPlantBlock@31`). Three bodies, one rule, two endings.
#[inline]
pub const fn coral_tick(scan_for_water: bool, form: CoralForm) -> Option<CoralForm> {
    if scan_for_water { None } else { Some(form) }
}

/// `CoralBlock.updateShape@4-26` and `BaseCoralPlantTypeBlock.tryScheduleDieTick@4-26`: a drained
/// coral owes the death tick, and a wet one keeps the random it did not use.
pub const fn coral_die_tick(scan_for_water: bool, draw: i32) -> Option<u32> {
    if scan_for_water { None } else { Some(CORAL_DIE_DELAY + draw as u32) }
}

/// `CoralPlantBlock.updateShape@0-87`, in the jar's order: the `DOWN` face that breaks the plant's
/// floor turns it to air outright (`@2-24`); otherwise the death tick is owed (`@33`), a `WATERLOGGED`
/// cell schedules its fluid (`@37-65`), and the shape is the parent's. The floor read is
/// `canSurvive@0-23`, `getBlockState(pos.below()).isFaceSturdy(level, below, UP)` —
/// `place::Support::SturdyOn(Down)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoralPlantShape {
    Air,
    Owed { die: Option<u32>, water: Option<u32> },
}

pub fn coral_plant_update_shape(
    dir: Direction,
    can_survive: bool,
    scan_for_water: bool,
    draw: i32,
    waterlogged: bool,
) -> CoralPlantShape {
    if dir == Direction::Down && !can_survive {
        return CoralPlantShape::Air;
    }
    CoralPlantShape::Owed {
        die: coral_die_tick(scan_for_water, draw),
        water: waterlogged.then_some(crate::world_hooks::WATER_TICK_DELAY),
    }
}

// ---- 6.3 AmethystClusterBlock -------------------------------------------------------------------

/// `AmethystClusterBlock.updateShape@0-86`, in the jar's order: `WATERLOGGED` schedules its fluid
/// (`@0-33`); the face the bud hangs from is the only one that can kill it (`@34-68`, the `if_acmpne`
/// at `@49`); anything else is `AmethystBlock.updateShape`'s. `canSurvive@0-39` is
/// `isFaceSturdy(level, pos.relative(FACING.getOpposite()), FACING)` — a bud grows out of the face it
/// looks at, not off a floor — and `getStateForPlacement@0-52` sets `FACING = clickedFace`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmethystClusterShape {
    Air,
    Owed { water: Option<u32> },
}

pub fn amethyst_cluster_update_shape(
    dir: Direction,
    facing: Direction,
    can_survive: bool,
    waterlogged: bool,
) -> AmethystClusterShape {
    if dir == facing.opposite() && !can_survive {
        return AmethystClusterShape::Air;
    }
    AmethystClusterShape::Owed { water: waterlogged.then_some(crate::world_hooks::WATER_TICK_DELAY) }
}

// ---- 6.4 BarrelBlock ----------------------------------------------------------------------------

/// The four hooks a barrel answers, one condition: `useWithoutItem@0-62` on the server with a barrel
/// block entity opens its own menu (`@39`), awards `Stats.OPEN_BARREL` (`@45`) and angers nearby
/// piglins (`@55-56`); `tick@0-27` runs `BarrelBlockEntity.recheckOpen` (`@24`); the click answers
/// `SUCCESS` on every path (`@59`); a client serves none of it. `getAnalogOutputSignal@0-8` is
/// `AbstractContainerMenu.getRedstoneSignalFromBlockEntity` — `containers`' row — and
/// `getStateForPlacement@0-20` is `FACING = ctx.getNearestLookingDirection().getOpposite()`.
pub const fn barrel_serves(is_client: bool, has_block_entity: bool) -> bool {
    !is_client && has_block_entity
}

// ---- 6.5 BeehiveBlock ---------------------------------------------------------------------------

/// `BeehiveBlock.MAX_HONEY_LEVELS = 5`: the property's last value, and the level below which a shear or
/// a bottle is worth nothing (`useItemOn@15-21`). `angerNearbyBees@0-17` looks for the bees in
/// `new AABB(pos).inflate(8, 6, 8)`.
pub const BEEHIVE_MAX_HONEY_LEVELS: u8 = 5;
pub const BEEHIVE_ANGER_BOX: [f64; 3] = [8.0, 6.0, 8.0];

/// `BeehiveBlock.useItemOn@15-247`: the harvest a full hive offers — shears on the **server**
/// (`@31-124`, the comb, `BEEHIVE_SHEAR`, one point of the tool, `GameEvent.SHEAR`), or a glass bottle
/// into a honey bottle (`@128-247`, `BOTTLE_FILL`, `GameEvent.FLUID_PICKUP`). A shears held on the
/// client falls through to the bottle test (`@127-134`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HiveHarvest {
    Shears,
    Bottle,
}

pub const fn hive_harvest(honey_level: u8, is_server: bool, has_shears: bool, has_bottle: bool) -> Option<HiveHarvest> {
    if honey_level < BEEHIVE_MAX_HONEY_LEVELS {
        None
    } else if is_server && has_shears {
        Some(HiveHarvest::Shears)
    } else if has_bottle {
        Some(HiveHarvest::Bottle)
    } else {
        None
    }
}

/// `BeehiveBlock.useItemOn@275-349`: nothing harvested is the parent's click (`@334-349`); smoke only
/// resets `HONEY_LEVEL = 0` (`@280-327`, `resetHoneyLevel@0-21`, flags `3`) and the bees stay in;
/// otherwise the bees are angered first (`angerNearbyBees`, only when `hiveContainsBees`) and released
/// with `BeeReleaseStatus.EMERGENCY` — `population::Release::Emergency` (`@289-319`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HiveClick {
    Parent,
    SmokeReset,
    AngerAndRelease,
}

pub const fn hive_click(harvested: bool, smokey: bool) -> HiveClick {
    if !harvested {
        HiveClick::Parent
    } else if smokey {
        HiveClick::SmokeReset
    } else {
        HiveClick::AngerAndRelease
    }
}

/// `BeehiveBlock.updateShape@0-69`: the cell that changed is read, and a `FireBlock` beside the hive
/// empties it at once (`emptyAllLivingFromHive(null, state, EMERGENCY)`, `@35-49`) before the parent
/// answers.
pub const fn hive_emptied_by(neighbour_is_fire: bool, has_block_entity: bool) -> bool {
    neighbour_is_fire && has_block_entity
}

/// `BeehiveBlock.playerWillDestroy@0-194`: a hive whose drops are withheld spills its bees with the
/// block — the cell's state goes into the stack's `BLOCK_STATE` component (`@125-142`) — and only when
/// it holds a bee or honey (`@80-100`).
pub const fn hive_drops_itself(
    is_server: bool,
    prevents_block_drops: bool,
    block_drops_rule: bool,
    has_bees: bool,
    honey_level: u8,
) -> bool {
    is_server && prevents_block_drops && block_drops_rule && (has_bees || honey_level > 0)
}

// ---- 6.6 BrushableBlock -------------------------------------------------------------------------

/// `BrushableBlock.TICK_DELAY = 2`, spent by `onPlace@0-7` and by `updateShape@0-5`: a suspicious block
/// re-reads itself two ticks after anything touches it. Its fall is `falling`'s (`FallingBlock.isFree`,
/// `disableDrop`, `breaks_on_landing`).
pub const BRUSHABLE_TICK_DELAY: u32 = 2;

/// `BrushableBlock.onBrokenAfterFall@0-38`: the block is gone where the **body** came to rest — its
/// box's centre names the cell that takes the `2001` break event with the block id of the state it
/// carried (`@1-25`) — and `GameEvent.BLOCK_DESTROY` fires at that same centre (`@28-35`).
pub fn brushable_broken_after_fall(centre: Vec3) -> (BlockPos, i32) {
    (crate::world::block_pos(centre), 2001)
}

// ---- 6.7 CarpetBlock, ChainBlock ----------------------------------------------------------------

/// `CarpetBlock.updateShape@0-34`: the sheet asks `canSurvive` on **every** face and turns to air on any
/// that fails — unlike the cake, whose `DOWN` is the only face it hears. `canSurvive@0-18` is
/// `!level.isEmptyBlock(pos.below())`: `place::Support::NotEmptyBelow`.
pub const fn carpet_becomes_air(can_survive: bool) -> bool {
    !can_survive
}

/// `ChainBlock.updateShape@0-51`: a waterlogged chain schedules its fluid (`@0-33`, its `getTickDelay`)
/// and everything else is `RotatedPillarBlock`'s parent (`@34-51`) — a chain hangs on nothing, dies on
/// no face, and `isPathfindable@0-1` is `false`. Its placement is `place::pillar_axis` (`@20-38`).
#[inline]
pub const fn chain_update_shape(waterlogged: bool) -> Option<u32> {
    if waterlogged { Some(crate::world_hooks::WATER_TICK_DELAY) } else { None }
}

// ---- 6.8 ChiseledBookShelfBlock -----------------------------------------------------------------

/// `ChiseledBookShelfBlock.MAX_BOOKS_IN_STORAGE = 6`, `BOOKS_PER_ROW = 3`, and
/// `SelectableSlotContainer`'s two counts: `getRows@0-1` is `2`, `getColumns@0-1` is `3`.
pub const SHELF_ROWS: i32 = 2;
pub const SHELF_COLUMNS: i32 = 3;
pub const SHELF_MAX_BOOKS: i32 = 6;

/// `SelectableSlotContainer.getSection@0-24`: `Mth.clamp(Mth.floor(f * 16.0F / (16.0F / count)), 0,
/// count - 1)` — the jar's two locals are `f * 16` and `16 / count`, in that order.
fn shelf_section(f: f32, count: i32) -> i32 {
    let scaled = f * 16.0;
    let step = 16.0 / count as f32;
    (scaled / step).floor().clamp(0.0, (count - 1) as f32) as i32
}

/// `SelectableSlotContainer.getRelativeHitCoordinatesForBlockFace@0-209`: the ray's face must be the
/// state's own `FACING` (`@5-13`), the offsets are taken from the corner of the cell **in front of**
/// that face (`@14-45`), and `tableswitch@76` reads its synthetic map's order — `NORTH, SOUTH, WEST,
/// EAST, DOWN, UP` as cases `1..6` — as `(1 - x, y)`, `(x, y)`, `(z, y)`, `(1 - z, y)` and *no slot*
/// from above or below (`@206`). The `1 - x` is computed in `double` and narrowed (`@130-134`).
#[inline]
pub fn shelf_hit_uv(facing: Direction, local: Vec3) -> Option<[f32; 2]> {
    let y = local.y as f32;
    match facing {
        Direction::North => Some([(1.0 - local.x) as f32, y]),
        Direction::South => Some([local.x as f32, y]),
        Direction::West => Some([local.z as f32, y]),
        Direction::East => Some([(1.0 - local.z) as f32, y]),
        Direction::Down | Direction::Up => None,
    }
}

/// `SelectableSlotContainer.lambda$getHitSlot$0@0-43` over `getHitSlot@0-25`: the row counts down from
/// the top (`getSection(1 - v, rows)`), the column across (`getSection(u, columns)`), and the slot is
/// `column + row * columns`.
#[inline]
pub fn shelf_slot(facing: Direction, local: Vec3) -> Option<u8> {
    let [u, v] = shelf_hit_uv(facing, local)?;
    let row = shelf_section(1.0 - v, SHELF_ROWS);
    let column = shelf_section(u, SHELF_COLUMNS);
    Some((column + row * SHELF_COLUMNS) as u8)
}

/// `ChiseledBookShelfBlock.useItemOn@0-126` and `useWithoutItem@0-109`, which share one ladder: the
/// shelf's own block entity (`@8-13`, `@7-12`), a slot under the ray (`@57-73`, `@42-58`), that slot's
/// `SLOT_n_OCCUPIED` (`@74-106`, `@60-91`) — then `addBook`/`removeBook` and `SUCCESS`, or the `PASS`
/// / `TRY_WITH_EMPTY_HAND` / `CONSUME` the client swings differently on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfClick {
    Pass,
    EmptyHand,
    Insert(u8),
    Consume,
    Remove(u8),
}

/// `ChiseledBookShelfBlock.useItemOn@0-126`, in the jar's order: a held thing must be in
/// `#bookshelf_books` (`@30-43`) before the slot is even asked for, and an occupied slot is handed to
/// the empty hand (`@94-106`).
pub const fn shelf_use_item_on(has_block_entity: bool, is_book: bool, slot: Option<u8>, occupied: bool) -> ShelfClick {
    if !has_block_entity {
        return ShelfClick::Pass;
    }
    if !is_book {
        return ShelfClick::EmptyHand;
    }
    if slot.is_none() {
        return ShelfClick::Pass;
    }
    if occupied {
        return ShelfClick::EmptyHand;
    }
    match slot {
        Some(slot) => ShelfClick::Insert(slot),
        None => ShelfClick::Pass,
    }
}

/// `ChiseledBookShelfBlock.useWithoutItem@0-109`: an empty slot is `CONSUME` (`@85-91`) and nothing is
/// written; an occupied one is taken (`@92-106`).
pub const fn shelf_use_without_item(has_block_entity: bool, slot: Option<u8>, occupied: bool) -> ShelfClick {
    if !has_block_entity || slot.is_none() {
        return ShelfClick::Pass;
    }
    if !occupied {
        return ShelfClick::Consume;
    }
    match slot {
        Some(slot) => ShelfClick::Remove(slot),
        None => ShelfClick::Pass,
    }
}

/// `ChiseledBookShelfBlock.getAnalogOutputSignal@0-40`: a client answers `0` (`@1-8`) and the server the
/// block entity's `lastInteractedSlot + 1` (`@31-38`) — slot `0` is a signal of `1`. `addBook@23-43` and
/// `removeBook@17-37` are the server's alone and sound on the book being enchanted.
pub const fn shelf_output_signal(is_client: bool, last_interacted_slot: u8) -> i32 {
    if is_client { 0 } else { last_interacted_slot as i32 + 1 }
}

// ---- 6.9 CraftingTableBlock ---------------------------------------------------------------------

/// `CraftingTableBlock.useWithoutItem@0-30`: the server opens the menu and awards
/// `Stats.INTERACT_WITH_CRAFTING_TABLE` (`@6-24`), the client does neither (`@0-4`), and both answer
/// `SUCCESS` (`@27-30`) — the client's optimism is what lets it swing. Its title is
/// `"container.crafting"` (`<clinit>@11-16`), and `SmithingTableBlock` is this with another:
/// `CartographyTableBlock.useWithoutItem@0-30` is the same span with
/// `Stats.INTERACT_WITH_CARTOGRAPHY_TABLE` (`@12-24`) and `"container.cartography_table"`
/// (`<clinit>@11-16`), and it is this row's second name, not a law of its own.
pub const fn crafting_table_serves(is_client: bool) -> bool {
    !is_client
}

// ---- 6.10 CryingObsidianBlock -------------------------------------------------------------------

/// `CryingObsidianBlock.animateTick@0-3`: one draw in five. `@86-95` and its two twins: `0.5` along a
/// step, plus `0.6 * step`.
pub const CRYING_TEAR_GATE: i32 = 5;
pub const CRYING_TEAR_STEP: f64 = 0.6;
pub const CRYING_TEAR_HALF: f64 = 0.5;

/// `CryingObsidianBlock.animateTick@0-68`: the draw, the `UP` refusal (`@21-27`), and the neighbour
/// that both occludes and is sturdy behind (`@45-67`) — the three gates a tear passes.
pub const fn crying_tear_place(draw: i32, dir: Direction, neighbour_occludes: bool, neighbour_sturdy_back: bool) -> bool {
    draw == 0 && !matches!(dir, Direction::Up) && !(neighbour_occludes && neighbour_sturdy_back)
}

/// `CryingObsidianBlock.animateTick@68-168`: `step == 0 ? nextDouble() : 0.5 + 0.6 * step`, per axis, in
/// `double` — the three draws are spent on the axes the face does not move along.
pub fn crying_tear_offset(dir: Direction, draws: [f64; 3]) -> Vec3 {
    let [sx, sy, sz] = dir.step();
    let axis = |step: i32, draw: f64| if step == 0 { draw } else { CRYING_TEAR_HALF + step as f64 * CRYING_TEAR_STEP };
    Vec3::new(axis(sx, draws[0]), axis(sy, draws[1]), axis(sz, draws[2]))
}

// ---- 6.11 DecoratedPotBlock ---------------------------------------------------------------------

/// `DecoratedPotBlock.playerWillDestroy@52` and `onProjectileHit@58`: the pot is **cracked in place** with
/// `sipush 260` — no neighbour update (`1`), no client update (`2`), no shape update (`4`), no block-entity
/// side effects (`256`) — and `CRACKED = true` is the state the shatter sound and the loot's predicate read.
pub const POT_SHATTER_FLAGS: i32 = update_flags::INVISIBLE | update_flags::SKIP_BLOCK_ENTITY_SIDEEFFECTS;

/// `DecoratedPotBlock.useItemOn@0-274`: no block entity is `PASS` (`@8-29`), the client answers `SUCCESS`
/// before the pot is read (`@30-40`), an accepted thing goes in (`@42-270`), and anything else is
/// `TRY_WITH_EMPTY_HAND` (`@271-274`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PotUse {
    Pass,
    Client,
    Insert { pitch: f32 },
    EmptyHand,
}

/// `DecoratedPotBlock.useItemOn@48-82`: the pot takes a thing when the hand holds one and the pot is
/// either empty or holds the same item with room (`theItem.getCount() < theItem.getMaxStackSize()`).
/// Its `useWithoutItem@0-64` is the empty hand's rattle — the fail sound, the negative wobble,
/// `GameEvent.BLOCK_CHANGE`, `SUCCESS`: the pot's item comes out by breaking it, not by a click.
pub const fn pot_accepts(hand_empty: bool, pot_empty: bool, same_item: bool, room: bool) -> bool {
    !hand_empty && (pot_empty || (same_item && room))
}

/// `DecoratedPotBlock.useItemOn@181-189`: `1.0F` volume and `0.7F + 0.5F * fill` pitch, `fill` being the
/// pot's stack over its own maximum — `i2f`, `fdiv`, `fmul`, `fadd`, in that order.
pub const fn pot_use(
    has_block_entity: bool,
    is_client: bool,
    hand_empty: bool,
    pot_empty: bool,
    same_item: bool,
    room: bool,
    fill: f32,
) -> PotUse {
    if !has_block_entity {
        PotUse::Pass
    } else if is_client {
        PotUse::Client
    } else if pot_accepts(hand_empty, pot_empty, same_item, room) {
        PotUse::Insert { pitch: 0.7 + 0.5 * fill }
    } else {
        PotUse::EmptyHand
    }
}

/// `DecoratedPotBlock.playerWillDestroy@12-56`: a tool in `#breaks_decorated_pots` that carries no
/// `#prevents_decorated_pot_shattering` enchantment cracks the pot instead of dropping it whole.
pub const fn pot_shatters(player_stack_breaks_pots: bool, has_shatter_protection: bool) -> bool {
    player_stack_breaks_pots && !has_shatter_protection
}

/// `DecoratedPotBlock.onProjectileHit@0-75`: a server projectile that may interact and may break cracks the
/// pot (flags `260`) and then destroys it **with** its drops (`@71`).
pub const fn pot_shattered_by_projectile(is_server: bool, may_interact: bool, may_break: bool) -> bool {
    is_server && may_interact && may_break
}

// ---- 6.12 DoublePlantBlock ----------------------------------------------------------------------

/// `DoublePlantBlock.updateShape@0-131`, in the jar's order: the face that points at the other half
/// (`dir.getAxis() == Y && (HALF == LOWER) == (dir == UP)`, `@12-49`) must hold **this** plant's *other*
/// half — a foreign neighbour and one of the same half both turn the cell to air (`@52-80`) — and a
/// `LOWER` half whose floor fails `canSurvive` dies on the `DOWN` face (`@81-113`). `canSurvive@0-61` is
/// that half check for the head and `VegetationBlock.mayPlaceOn` for the foot.
pub fn double_plant_becomes_air(
    dir: Direction,
    is_lower: bool,
    neighbour_is_this: bool,
    neighbour_is_lower: bool,
    can_survive: bool,
) -> bool {
    let points_at_the_other_half = matches!(dir.axis(), Axis::Y) && is_lower == matches!(dir, Direction::Up);
    if points_at_the_other_half {
        return !neighbour_is_this || neighbour_is_lower == is_lower;
    }
    is_lower && matches!(dir, Direction::Down) && !can_survive
}

/// `DoublePlantBlock.setPlacedBy@0-35`: the foot writes its own head —
/// `defaultBlockState().setValue(HALF, UPPER)` with `copyWaterloggedFrom(level, pos, state)` (`@13-28`)
/// — through `setBlockAndUpdate` (`@31`), i.e. flags `3`. `getStateForPlacement@0-43` needs a cell
/// inside the world (`@11-18`) and air above the click can replace (`@23-33`).
pub const DOUBLE_PLANT_UPPER_FLAGS: i32 = update_flags::ALL;

/// `DoublePlantBlock.preventDropFromBottomPart@0-117`: only the **upper** half acts (`@0-17`), and only
/// when the cell below is the same plant's `LOWER` half (`@20-58`): that cell becomes water if it held
/// water, else air (`@60-88`), written with `bipush 35` — neighbours, clients, no drops — and the break
/// particles are `levelEvent(2001, below, Block.getId(belowState))` (`@102-114`). `playerWillDestroy@0-49`
/// is its only caller, and only when the player prevents block drops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoublePlantDrop {
    Nothing,
    Replace { water: bool, flags: i32, event: i32 },
}

pub const fn double_plant_drop(
    is_upper: bool,
    below_is_this: bool,
    below_is_lower: bool,
    below_fluid_is_water: bool,
) -> DoublePlantDrop {
    if is_upper && below_is_this && below_is_lower {
        DoublePlantDrop::Replace {
            water: below_fluid_is_water,
            flags: update_flags::NEIGHBORS | update_flags::CLIENTS | update_flags::SUPPRESS_DROPS,
            event: 2001,
        }
    } else {
        DoublePlantDrop::Nothing
    }
}

/// `DoublePlantBlock.getSeed@0-36`: `Mth.getSeed(x, pos.below(HALF == LOWER ? 0 : 1).getY(), z)` — the
/// head seeds from the cell below, so a head broken alone scatters where its foot stands.
pub const fn double_plant_seed_y_offset(is_lower: bool) -> i32 {
    if is_lower { 0 } else { -1 }
}

// ---- 6.13 BeetrootBlock -------------------------------------------------------------------------

/// `BeetrootBlock.randomTick@0-20`: three ticks in four hand the tick to `CropBlock.randomTick`
/// (`nextInt(3) != 0`, so only a zero draw can grow), and `getMaxAge@0-1` is `3` — the row `growth`
/// already carries as `CROP_AGE_3`, so only the gate is here.
pub const BEETROOT_MAX_AGE: i32 = 3;

pub const fn beetroot_ticks_parent(draw: i32) -> bool {
    draw != 0
}

/// `BeetrootBlock.getBonemealAgeIncrease@0-7`: `super.getBonemealAgeIncrease(level) / 3` — meal on a
/// beetroot pays a third of what it pays on wheat, rounded down.
pub const fn beetroot_bonemeal_increase(parent: i32) -> i32 {
    parent / 3
}

// ============================================================================
// 7. The block gaps, wave 6a: the waterlogged shells, the segmentables and the
//    placement rows (Mojang 26.2)
// ============================================================================
//
// One law per hook the census row overrides, at the offsets `javap -p -c` prints for 26.2. A row
// whose content is another module's is named, never copied: a pillar's axis is `place::pillar_axis`
// (`InfestedRotatedPillarBlock.getStateForPlacement@0-21` is `AXIS = clickedFace.getAxis()`), a
// double plant's halves are `double_plant_*`'s, a workstation's menu is `crafting_table_serves` and
// `place::workstation_facing`, a block's shape is the shape generator's, and a mushroom's feature is
// worldgen's.

// ---- 7.1 The waterlogged shell: Barrier, HeavyCore, MangroveRoots, WaterloggedTransparent, HangingRoots

/// `SimpleWaterloggedBlock.updateShape@0-33`, the shell five classes write once: a `WATERLOGGED` cell
/// schedules its fluid (`scheduleTick(pos, WATER, getTickDelay)`, `@0-33`) and the parent answers the
/// rest. `BarrierBlock@0-51`, `HeavyCoreBlock@0-51`, `MangroveRootsBlock@0-51` and
/// `WaterloggedTransparentBlock@0-51` have no other face; `HangingRootsBlock@0-77` reads `UP` first
/// (`@0-25`) and turns to air there — the row's one variable, and the same face its
/// `canSurvive@0-27` reads (`above.isFaceSturdy(DOWN)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellShape {
    Air,
    Owed { water: Option<u32> },
}

pub fn waterlogged_shell_update(
    refusing: Option<Direction>,
    dir: Direction,
    can_survive: bool,
    waterlogged: bool,
) -> ShellShape {
    if refusing == Some(dir) && !can_survive {
        return ShellShape::Air;
    }
    ShellShape::Owed { water: waterlogged.then_some(crate::world_hooks::WATER_TICK_DELAY) }
}

/// `WATERLOGGED = level.getFluidState(pos).is(Fluids.WATER)` — the one placement read of
/// `WaterloggedTransparentBlock@12-36`, `MangroveRootsBlock@12-38`, `HangingRootsBlock@22-42`,
/// `BarrierBlock@4-33`, `HeavyCoreBlock@12-35` and `CopperGolemStatueBlock@32-48`.
pub const fn waterlogged_placement(fluid_is_water: bool) -> bool {
    fluid_is_water
}

/// `getStateForPlacement`'s horizontal row — `getHorizontalDirection().getOpposite()`, the block
/// facing the player who placed it: `GlazedTerracottaBlock@0-20`, `VaultBlock@0-20`,
/// `CopperGolemStatueBlock@16-32` and `SegmentableBlock@53-72`. The same read `place::workstation_facing`
/// makes for the menu-only workstations, stated here without a `PlaceContext` because these four
/// rows take no click beyond the direction they were placed from.
pub const fn faces_the_player(horizontal: Direction) -> Direction {
    horizontal.opposite()
}

/// `BarrierBlock.pickupBlock@0-34` and `canPlaceLiquid@0-34`: a creative player gets the parent's
/// answer (a bucket of the fluid), everyone else gets `ItemStack.EMPTY` / `false` before the fluid is
/// read — the barrier is the one block whose water cannot be taken by a survival player.
pub const fn barrier_fluid_needs_creative(is_player: bool, creative: bool) -> bool {
    is_player && creative
}

// ---- 7.2 LanternBlock ---------------------------------------------------------------------------

/// `LanternBlock.getConnectedDirection@0-25`: `HANGING ? DOWN : UP`.
pub const fn lantern_connected(hanging: bool) -> Direction {
    if hanging { Direction::Down } else { Direction::Up }
}

/// `LanternBlock.canSurvive@0-24` and `updateShape@34-62` turn on one pair: with
/// `d = getConnectedDirection(state).getOpposite()`, the support is `pos.relative(d)` and the face it
/// must be sturdy on is `d.getOpposite()` — which is the connected direction itself. A hanging
/// lantern therefore reads the cell above's `DOWN` face, a standing one the cell below's `UP`.
/// Returns `(offset, face)`.
pub const fn lantern_support(hanging: bool) -> (Direction, Direction) {
    let connected = lantern_connected(hanging);
    (connected.opposite(), connected)
}

/// `LanternBlock.updateShape@0-80`: the fluid first (`@0-33`), then the connected face the lantern
/// hangs from (`@34-62`) — a face that fails kills it — and the rest is `Block.updateShape`'s.
pub fn lantern_update_shape(
    hanging: bool,
    dir: Direction,
    can_survive: bool,
    waterlogged: bool,
) -> ShellShape {
    let (offset, _) = lantern_support(hanging);
    waterlogged_shell_update(Some(offset), dir, can_survive, waterlogged)
}

/// `LanternBlock.getStateForPlacement@0-124`: the first looking direction on the Y axis whose
/// `HANGING = (dir == UP)` state survives — the `canSurvive` call at `@79-92` is the loop's own test —
/// and every other direction is skipped (`@37-46`, `@117`). `None` is the jar's `aconst_null@123`.
pub fn lantern_placement(
    looking: &[Direction],
    can_survive: impl Fn(bool) -> bool,
) -> Option<bool> {
    looking
        .iter()
        .copied()
        .filter(|dir| dir.axis() == Axis::Y)
        .find(|dir| can_survive(*dir == Direction::Up))
        .map(|dir| dir == Direction::Up)
}

// ---- 7.3 CopperGolemStatueBlock ----------------------------------------------------------------

/// `CopperGolemStatueBlock$Pose` in the jar's order (`<clinit>@0-59`: STANDING, SITTING, RUNNING,
/// STAR). `getNextPose@0-17` is `BY_ID.apply(ordinal + 1)` over
/// `ByIdMap.continuous(..., OutOfBoundsStrategy.ZERO)` (`Pose.<clinit>@66-80`), so the last pose turns
/// back into the first; `getAnalogOutputSignal@0-15` is `ordinal + 1`, one signal per pose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopperGolemPose {
    Standing,
    Sitting,
    Running,
    Star,
}

pub const fn statue_next_pose(pose: CopperGolemPose) -> CopperGolemPose {
    match pose {
        CopperGolemPose::Standing => CopperGolemPose::Sitting,
        CopperGolemPose::Sitting => CopperGolemPose::Running,
        CopperGolemPose::Running => CopperGolemPose::Star,
        CopperGolemPose::Star => CopperGolemPose::Standing,
    }
}

/// `CopperGolemStatueBlock.getAnalogOutputSignal@0-15`: `POSE.ordinal() + 1`, so `STANDING` is `1`
/// and `STAR` is `4` — the pose is the signal, and nothing else in the block drives it.
pub const fn statue_output_signal(pose: CopperGolemPose) -> i32 {
    match pose {
        CopperGolemPose::Standing => 1,
        CopperGolemPose::Sitting => 2,
        CopperGolemPose::Running => 3,
        CopperGolemPose::Star => 4,
    }
}

/// `CopperGolemStatueBlock.useItemOn@0-27`: an axe on the statue is `PASS` (unwaxing is the axe row's),
/// every other item turns the pose — `updatePose@0-52`: the statue sound, `flags = 3`, then
/// `GameEvent.BLOCK_CHANGE` — and answers `SUCCESS` on both sides (`updatePose` reads no side).
pub const fn statue_use_item_on(has_axe: bool) -> bool {
    !has_axe
}

// ---- 7.4 SeaPickleBlock -------------------------------------------------------------------------

/// `SeaPickleBlock.PICKLES` runs `1..=4` (`getStateForPlacement@20-25`'s `iconst_4`).
pub const SEA_PICKLE_MAX: u8 = 4;

/// `SeaPickleBlock.isDead@0-21`: `!WATERLOGGED` — a pickle out of water is dead and lights nothing.
pub const fn sea_pickle_dead(waterlogged: bool) -> bool {
    !waterlogged
}

/// `SeaPickleBlock.getStateForPlacement@0-93`: a cell already holding pickles takes one more
/// (`Math.min(4, PICKLES + 1)`, `@20-52`, the old `WATERLOGGED` kept); anything else is a fresh
/// pickle whose `WATERLOGGED` is the fluid it is placed in (`@53-93`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PicklePlacement {
    Stack { pickles: u8 },
    Fresh { waterlogged: bool },
}

pub const fn sea_pickle_placement(
    same_block: bool,
    pickles: u8,
    fluid_is_water: bool,
) -> PicklePlacement {
    if same_block {
        let next = pickles + 1;
        PicklePlacement::Stack {
            pickles: if next < SEA_PICKLE_MAX { next } else { SEA_PICKLE_MAX },
        }
    } else {
        PicklePlacement::Fresh { waterlogged: fluid_is_water }
    }
}

/// `SeaPickleBlock.mayPlaceOn@0-35`, and `canSurvive@0-21` is it on the cell below: the floor's top
/// face is empty (`getCollisionShape(below).getFaceShape(UP).isEmpty()`, `@0-15`) or otherwise sturdy
/// on `UP` (`@16-29`) — either answer stands a pickle on it.
pub const fn sea_pickle_can_survive(top_face_empty: bool, sturdy_up: bool) -> bool {
    top_face_empty || sturdy_up
}

// ---- 7.5 HayBlock -------------------------------------------------------------------------------

/// `HayBlock.fallOn@0-7` is `Block`'s own with one number: `causeFallDamage(distance, 0.2F, fall())`
/// (`ldc float 0.200000002980232`). The hay keeps the fall's distance and pays a fifth of it.
pub const HAY_FALL_DAMAGE_MULTIPLIER: f32 = 0.2;

// ---- 7.6 FlowerPotBlock -------------------------------------------------------------------------

/// `FlowerPotBlock.useItemOn@0-113`, in the jar's order: the held item's potted form decides first —
/// `POTTED_BY_CONTENT.getOrDefault(item instanceof BlockItem ? its block : AIR, AIR)` (`@0-50`) — so
/// an unpottable item is `TRY_WITH_EMPTY_HAND` (`@51-62`) and a filled pot is `CONSUME` (`@63-73`);
/// only an empty pot with a potted content plants it (`setBlock(..., 3)`, `BLOCK_CHANGE`,
/// `Stats.POT_FLOWER`, one item consumed, `SUCCESS`). No branch reads the side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PotPlant {
    TryEmptyHand,
    Consume,
    Plant,
}

pub const fn pot_plant(content_is_air: bool, pot_empty: bool) -> PotPlant {
    if content_is_air {
        PotPlant::TryEmptyHand
    } else if pot_empty {
        PotPlant::Plant
    } else {
        PotPlant::Consume
    }
}

/// `FlowerPotBlock.useWithoutItem@0-63`: an empty pot consumes the click (`@0-10`); otherwise the
/// potted block is handed to the player (`addItem`, else `drop(@38)`) and the cell goes back to
/// `FLOWER_POT` with flags `3` (`@43-55`) — no side is read here either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PotEmpty {
    Consume,
    Take,
}

pub const fn pot_click_without_item(pot_empty: bool) -> PotEmpty {
    if pot_empty { PotEmpty::Consume } else { PotEmpty::Take }
}

/// `FlowerPotBlock.randomTick@0-109`: the gate is `isRandomlyTicking` (the pot holds an eyeblossom),
/// then `EYEBLOSSOM_OPEN.toBoolean(open)` (`@25-44`) and a bloom that disagrees flips to
/// `opposite(state)` (`@53-64`, flags `3`) with the transform particle and `longSwitchSound`
/// (`@65-97`). `opposite@0-38` swaps the two potted eyeblossoms and answers the state unchanged for
/// every other pot.
pub const fn pot_eyeblossom_flip(
    randomly_ticking: bool,
    open: bool,
    should_be_open: bool,
) -> Option<bool> {
    if randomly_ticking && open != should_be_open { Some(!open) } else { None }
}

// ---- 7.7 MyceliumBlock and the spreading snowy floor --------------------------------------------

/// `SpreadingSnowyBlock.canStayAlive@0-86`: a one-layer snow above keeps the floor alive whatever the
/// light (`@14-44`); a full fluid above kills it (`@45-57`); otherwise the light that reaches the
/// floor through the cell above must be under `15` (`@58-86`).
pub const fn spreading_snowy_can_stay(
    above_is_snow_layer: bool,
    above_snow_layers: i32,
    above_fluid_full: bool,
    dampening_into: i32,
) -> bool {
    if above_is_snow_layer && above_snow_layers == 1 {
        true
    } else if above_fluid_full {
        false
    } else {
        dampening_into < 15
    }
}

/// `SpreadingSnowyBlock.canPropagate@0-35`: the target cell must stay alive and must not stand under
/// water (`level.getFluidState(pos.above()).is(FluidTags.WATER)`, `@14-27`).
pub const fn spreading_snowy_can_propagate(can_stay_alive: bool, above_is_water: bool) -> bool {
    can_stay_alive && !above_is_water
}

/// `SpreadingSnowyBlock.randomTick@36-197` in the jar's order: a floor that cannot stay alive goes to
/// its `baseBlock` (`@36-62`); otherwise, from light `9` up (`@63-76`) it spreads at most four times
/// (`@82-88`), each try offset by `(nextInt(3) - 1, nextInt(5) - 3, nextInt(3) - 1)` (`@91-125`),
/// and lands the floor's own state with `SNOWY = isSnowySetting(above)` on a target that is the base
/// block and can propagate (`@127-190`).
pub const SNOWY_SPREAD_LIGHT: i32 = 9;
pub const SNOWY_SPREAD_TRIES: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpreadingTick {
    ToBase,
    Spread,
    Nothing,
}

pub const fn spreading_snowy_tick(can_stay_alive: bool, brightness_above: i32) -> SpreadingTick {
    if !can_stay_alive {
        SpreadingTick::ToBase
    } else if brightness_above >= SNOWY_SPREAD_LIGHT {
        SpreadingTick::Spread
    } else {
        SpreadingTick::Nothing
    }
}

/// The one try's offset (`@91-122`), its three draws already bounded by `nextInt(3)`, `nextInt(5)`
/// and `nextInt(3)`. The order is x, y, z, and the y draw is the wide one.
pub const fn spreading_snowy_offset(draws: [i32; 3]) -> BlockPos {
    [draws[0] - 1, draws[1] - 3, draws[2] - 1]
}

/// `MyceliumBlock.animateTick@0-66`: one draw in ten (`nextInt(10)`, `@9-18`), a spore at
/// `(x + nextDouble, y + 1.1, z + nextDouble)` (`@21-63`) — the parent's snowfall particle runs
/// first and is `SpreadingSnowyBlock`'s.
pub const MYCELIUM_PARTICLE_GATE: i32 = 10;
pub const MYCELIUM_PARTICLE_HEIGHT: f64 = 1.1;

pub fn mycelium_particle(draw: i32, dx: f64, dz: f64, pos: BlockPos) -> Option<Vec3> {
    (draw == 0).then(|| {
        Vec3::new(
            pos[0] as f64 + dx,
            pos[1] as f64 + MYCELIUM_PARTICLE_HEIGHT,
            pos[2] as f64 + dz,
        )
    })
}

// ---- 7.8 NyliumBlock ----------------------------------------------------------------------------

/// `NyliumBlock.canBeNylium@0-42` and `randomTick@0-21`: the light that reaches the nylium through
/// the cell above must be under `15` (`LightEngine.getLightDampeningInto(above, above, UP,
/// above.getLightDampening())`, `@14-42`); a nylium that fails goes back to `NETHERRACK`
/// (`setBlockAndUpdate`, `@9-20`). 26.2 has no spread: the four neighbours of older versions are gone.
pub const fn nylium_can_stay(dampening_into: i32) -> bool {
    dampening_into < 15
}

/// `NyliumBlock.randomTick@0-20`: only the failing cell is replaced, and the replacement is
/// unconditional — no draw, no chance.
pub const fn nylium_random_tick(can_stay: bool) -> bool {
    !can_stay
}

// ---- 7.9 HangingMossBlock -----------------------------------------------------------------------

/// `HangingMossBlock.canStayAtPosition@0-44`: the cell above `MultifaceBlock.canAttachTo(UP)` (`@17-27`)
/// or is another hanging moss (`@30-36`). `updateShape@0-56` owes a tick of `1` when it cannot
/// (`@10-15`) and sets `TIP = !below.is(this)` (`@20-47`) on every path; `tick@0-16` then destroys the
/// block with `drop = true`.
pub const HANGING_MOSS_TICK_DELAY: u32 = 1;

pub const fn hanging_moss_can_stay(above_attachable: bool, above_is_self: bool) -> bool {
    above_attachable || above_is_self
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HangingMossUpdate {
    pub vote: Option<u32>,
    pub tip: bool,
}

pub const fn hanging_moss_update(can_stay: bool, below_is_self: bool) -> HangingMossUpdate {
    HangingMossUpdate {
        vote: if can_stay { None } else { Some(HANGING_MOSS_TICK_DELAY) },
        tip: !below_is_self,
    }
}

// ---- 7.10 The segmentables: LeafLitterBlock and FlowerBedBlock -----------------------------------

/// `SegmentableBlock` is one placement generator with two rows: `LeafLitterBlock` (`getShapeHeight`
/// `@0-1` is `1.0`) and `FlowerBedBlock` (`@0-3` is `3.0`). `getStateForPlacement@0-72`: a cell
/// already holding the row stacks one more, `Math.min(4, AMOUNT + 1)` (`@22-52`, the literal `4`),
/// anything else a fresh block facing the player (`@53-72`); `canBeReplaced@0-44` is the same stack
/// question from the item's side.
pub const SEGMENT_MAX_AMOUNT: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentKind {
    LeafLitter,
    FlowerBed,
}

impl SegmentKind {
    /// `SegmentableBlock.getShapeHeight@0-1` is `1.0`; `FlowerBedBlock.getShapeHeight@0-3` is `3.0`.
    pub const fn shape_height(self) -> f64 {
        match self {
            SegmentKind::LeafLitter => 1.0,
            SegmentKind::FlowerBed => 3.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentPlacement {
    Stack { amount: u8 },
    Fresh { facing: Direction },
}

pub const fn segment_placement(
    same_block: bool,
    amount: u8,
    horizontal: Direction,
) -> SegmentPlacement {
    if same_block {
        let next = amount + 1;
        SegmentPlacement::Stack {
            amount: if next < SEGMENT_MAX_AMOUNT { next } else { SEGMENT_MAX_AMOUNT },
        }
    } else {
        SegmentPlacement::Fresh { facing: faces_the_player(horizontal) }
    }
}

/// `SegmentableBlock.canBeReplaced@0-44`: not a secondary use, the held stack is the row's own item
/// (`stack.is(state.getBlock().asItem())`, `@7-23`), and the amount is under `4` (`@24-40`).
pub const fn segment_replaceable(secondary_use: bool, same_item: bool, amount: u8) -> bool {
    !secondary_use && same_item && amount < SEGMENT_MAX_AMOUNT
}

/// `LeafLitterBlock.canSurvive@0-23` is the floor's `isFaceSturdy(UP)` — not the flower bed's tag
/// read: a leaf litter sits on a sturdy face, a flower bed on `SUPPORTS_VEGETATION`
/// (`VegetationBlock.canSurvive`, inherited).
pub const fn leaf_litter_can_survive(floor_sturdy_up: bool) -> bool {
    floor_sturdy_up
}

// ---- 7.11 SporeBlossomBlock, SmallDripleafBlock, the seagrasses --------------------------------

/// `SporeBlossomBlock.canSurvive@0-29`: the ceiling above is sturdy on `DOWN` (`Block.canSupportCenter`,
/// `@0-11`) and the cell itself is not water (`level.isWaterAt`, `@14-21`).
/// `updateShape@0-43` turns the blossom to air on the `UP` face only (`@0-25`).
pub const fn spore_blossom_can_survive(ceiling_sturdy_down: bool, water_at_pos: bool) -> bool {
    ceiling_sturdy_down && !water_at_pos
}

pub const fn spore_blossom_becomes_air(dir: Direction, can_survive: bool) -> bool {
    matches!(dir, Direction::Up) && !can_survive
}

/// `SmallDripleafBlock.canSurvive@0-46`: the head asks `DoublePlantBlock.canSurvive` (`@13-20`, the
/// cell below is the same block's foot), the foot asks `mayPlaceOn(below)` (`@21-46`). `mayPlaceOn
/// @0-44` is `SUPPORTS_SMALL_DRIPLEAF` (`@0-7`) or a water source in the cell itself *and*
/// `VegetationBlock.mayPlaceOn` on the floor (`@10-36`) — a small dripleaf stands in water or on its
/// own tag, and on nothing else.
pub const fn small_dripleaf_can_survive(upper: bool, lower_half_below: bool, floor_ok: bool) -> bool {
    if upper { lower_half_below } else { floor_ok }
}

pub const fn small_dripleaf_may_place_on(
    floor_tagged: bool,
    water_source_here: bool,
    floor_supports_vegetation: bool,
) -> bool {
    floor_tagged || (water_source_here && floor_supports_vegetation)
}

/// `SeagrassBlock.mayPlaceOn@0-27`: the floor is sturdy on `UP` (`@0-9`) and is not
/// `CANNOT_SUPPORT_SEAGRASS` (`@12-19`). `getStateForPlacement@0-36` wants a full water fluid
/// (`WATER` tag and `isFull`, `@12-26`). `placeLiquid@0-1` is `false` for both seagrasses: neither
/// takes a fluid, and the refused placement is the whole body.
pub const fn seagrass_may_place_on(face_sturdy_up: bool, cannot_support_seagrass: bool) -> bool {
    face_sturdy_up && !cannot_support_seagrass
}

pub const fn seagrass_placement(fluid_is_water: bool, fluid_full: bool) -> bool {
    fluid_is_water && fluid_full
}

pub const SEAGRASS_PLACE_LIQUID: bool = false;

/// `TallSeagrassBlock.canSurvive@0-97`: the head needs the same block's foot below (`@13-53`); the
/// foot is `DoublePlantBlock.canSurvive` (the floor supports vegetation) in a full water cell
/// (`@54-97`). Its `getCloneItemStack` hands out nothing, which is `pickupBlock`'s row.
pub const fn tall_seagrass_can_survive(
    upper: bool,
    lower_half_below: bool,
    floor_ok: bool,
    water_full: bool,
) -> bool {
    if upper { lower_half_below } else { floor_ok && water_full }
}

// ---- 7.12 PoweredBlock, StructureBlock, VaultBlock ----------------------------------------------

/// `PoweredBlock.isSignalSource@0-1` is `true` and `ownSignal@0-2` is `15`: the block is a source that
/// always answers full power, in every state and from every face — the row `redstone` reads for it.
pub const POWERED_SIGNAL: i32 = 15;
pub const POWERED_IS_SIGNAL_SOURCE: bool = true;

/// `StructureBlock.neighborChanged@0-100`, server only (`@0-16` returns on a client): a rising signal
/// triggers the block entity — `setPowered(true)` then `trigger` (`@57-81`) — a falling one only
/// clears the flag (`@84-99`), and an unchanged signal does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureNeighbor {
    Trigger,
    Unpower,
    Nothing,
}

pub const fn structure_neighbor_changed(has_signal: bool, was_powered: bool) -> StructureNeighbor {
    match (has_signal, was_powered) {
        (true, false) => StructureNeighbor::Trigger,
        (false, true) => StructureNeighbor::Unpower,
        _ => StructureNeighbor::Nothing,
    }
}

/// `StructureMode` in the jar's order (`<clinit>@4-49`: SAVE, LOAD, CORNER, DATA) and
/// `StructureBlock.trigger@0-67`'s `tableswitch`: `SAVE@40` is `saveStructure(false)`, `LOAD@49`
/// `placeStructure`, `CORNER@57` `unloadStructure`, `DATA@64` nothing — a template's state is not a
/// world edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureMode {
    Save,
    Load,
    Corner,
    Data,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureTrigger {
    Save,
    Place,
    Unload,
    Nothing,
}

pub const fn structure_trigger(mode: StructureMode) -> StructureTrigger {
    match mode {
        StructureMode::Save => StructureTrigger::Save,
        StructureMode::Load => StructureTrigger::Place,
        StructureMode::Corner => StructureTrigger::Unload,
        StructureMode::Data => StructureTrigger::Nothing,
    }
}

/// `VaultBlock.useItemOn@0-23`: an empty hand or a vault that is not `ACTIVE` answers
/// `TRY_WITH_EMPTY_HAND` before the cell is read, on both sides (`@24-28`); only a key in an active
/// vault reaches the block entity. `getStateForPlacement@0-20` is `faces_the_player`.
pub const fn vault_accepts_key(hand_empty: bool, active: bool) -> bool {
    !hand_empty && active
}

// ---- 7.13 MushroomBlock -------------------------------------------------------------------------

/// `MushroomBlock.randomTick@0-242` in the jar's order: one draw in twenty-five (`@0-9`) or nothing;
/// a fifth mushroom in the box `pos + (-4,-1,-4)..=(4,1,4)` refuses (`@18-90`, the counter starts at
/// `5`); four tries of `(nextInt(3) - 1, nextInt(2) - nextInt(2), nextInt(3) - 1)` (`@91-206`), each
/// kept when the cell is empty and the mushroom could survive there; the last kept cell becomes the
/// mushroom with flags `2` (`@233-240`).
pub const MUSHROOM_GROWTH_GATE: i32 = 25;
pub const MUSHROOM_NEARBY_LIMIT: i32 = 5;
pub const MUSHROOM_SPREAD_TRIES: i32 = 4;
pub const MUSHROOM_SPREAD_FLAGS: i32 = update_flags::CLIENTS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MushroomTick {
    Refused,
    Full,
    Try,
}

pub const fn mushroom_tick(draw: i32, nearby: i32) -> MushroomTick {
    if draw != 0 {
        MushroomTick::Refused
    } else if nearby >= MUSHROOM_NEARBY_LIMIT {
        MushroomTick::Full
    } else {
        MushroomTick::Try
    }
}

/// One try's offset (`@91-129`): `(a - 1, b - c, d - 1)` with `a`, `d` from `nextInt(3)` and `b`,
/// `c` from `nextInt(2)` — the y axis is a difference of two draws, so it is `-1..=1` and not a
/// `nextInt(3) - 1`.
pub const fn mushroom_offset(draws: [i32; 4]) -> BlockPos {
    [draws[0] - 1, draws[1] - draws[2], draws[3] - 1]
}

/// `MushroomBlock.canSurvive@0-59`: `OVERRIDES_MUSHROOM_LIGHT_REQUIREMENT` on the floor is enough
/// (`@16-28`); otherwise `getRawBrightness(pos, 0) < 13` (`@29-41`) and `mayPlaceOn`, which is
/// `isSolidRender` (`@0-4`) — a mushroom grows in the dark on an opaque floor.
pub const fn mushroom_can_survive(
    floor_overrides_light: bool,
    raw_brightness: i32,
    floor_solid_render: bool,
) -> bool {
    floor_overrides_light || (raw_brightness < 13 && floor_solid_render)
}

// ============================================================================
// 8. The last block gaps: two squishy floors, two hanging signs, the ore, the multiface
// ============================================================================
//
// The census rows the port carried nowhere, at the offsets `javap -p -c -constants` prints for 26.2.
// A row whose content is another module's is named, never copied: the slime's and the honey's fall
// price is `core::fall_on`'s (`Block.slime`, `Block.fall_on_multiplier`), the ore's `stepOn` is the
// hook engine's (`Hook::RedStoneOre`), the signs' `ROTATION` arithmetic is `place::rotation_segment`
// and `place::rotation_degrees`, and a multiface's six faces are its state's properties.

// ---- 8.1 SlimeBlock ------------------------------------------------------------------------------

/// The three literals `SlimeBlock.stepOn@0-69` carries with no constant of its own: the speed gate
/// `0.1` (`@15`), and the multiplier's two numbers, `0.4 + 0.2 * dy` (`@30-39`).
pub const SLIME_STEP_ON_BELOW: f64 = 0.1;
pub const SLIME_STEP_ON_BASE: f64 = 0.4;
pub const SLIME_STEP_ON_PER_SPEED: f64 = 0.2;

/// `SlimeBlock.stepOn@0-69`: `dy = |deltaMovement.y|` (`@0-11`); a body that is not stepping
/// carefully and moves slower than `0.1` has its **horizontal** speed multiplied by
/// `0.4 + 0.2 * dy` and its vertical speed left alone (`Vec3.multiply(f, 1.0, f)`, `@42-57`).
/// `super.stepOn@60-66` is the sound. The bounce a landing gets is `core`'s restitution row, not
/// this one: this is what a body standing on the slime keeps.
pub const fn slime_step_on(dy: f64, stepping_carefully: bool) -> Option<f64> {
    if dy < SLIME_STEP_ON_BELOW && !stepping_carefully {
        Some(SLIME_STEP_ON_BASE + SLIME_STEP_ON_PER_SPEED * dy)
    } else {
        None
    }
}

// ---- 8.2 HoneyBlock ------------------------------------------------------------------------------

/// `HoneyBlock`'s four constant fields — `SLIDE_STARTS_WHEN_VERTICAL_SPEED_IS_AT_LEAST = 0.13`,
/// `MIN_FALL_SPEED_TO_BE_CONSIDERED_SLIDING = 0.08`, `THROTTLE_SLIDE_SPEED_TO = 0.05`,
/// `SLIDE_ADVANCEMENT_CHECK_INTERVAL = 20` — and the multiplier `fallOn@25-41` pays a landing with
/// (`ldc 0.2f` before `causeFallDamage`). The fall itself is `core::fall_on`'s row; the sound and the
/// entity event are [`honey_slide_effects`]'s.
pub const HONEY_SLIDE_STARTS: f64 = 0.13;
pub const HONEY_MIN_FALL_SPEED: f64 = 0.08;
pub const HONEY_THROTTLE: f64 = 0.05;
pub const HONEY_SLIDE_ADVANCEMENT_INTERVAL: i64 = 20;
pub const HONEY_FALL_DAMAGE_MULTIPLIER: f32 = 0.2;
/// The drag both delta helpers divide and multiply by (`ldc2_w 0.9800000190734863`): the body's own
/// per-tick `0.98`, which is why it is a `f32` widened and not a `f64` `0.98`.
pub const HONEY_DRAG: f64 = 0.98f32 as f64;
/// `1.0E-7`, the grace the drop test and the two offsets each carry.
pub const HONEY_EPSILON: f64 = 1.0e-7;
/// `0.4375`, the half the reach adds the body's own half-width to (`@88-99`).
pub const HONEY_SLIDE_REACH: f64 = 0.4375;

/// `HoneyBlock.getOldDeltaY@0-9`: `y / 0.98 + 0.08` — the vertical speed the tick began with.
pub fn honey_old_delta_y(y: f64) -> f64 {
    y / HONEY_DRAG + HONEY_MIN_FALL_SPEED
}
/// `HoneyBlock.getNewDeltaY@0-9`: `(y - 0.08) * 0.98` — the speed a throttled slide leaves.
pub fn honey_new_delta_y(y: f64) -> f64 {
    (y - HONEY_MIN_FALL_SPEED) * HONEY_DRAG
}

/// `HoneyBlock.isSlidingDown@0-129`: never on the ground (`@0-8`); the body below
/// `cellY + 0.9375 - 1.0E-7` (`@9-31`); the tick's vertical speed, read back through
/// [`honey_old_delta_y`], under `-0.08` (`@32-50`); and the body's centre more than
/// `0.4375 + width / 2` from the cell's centre along **either** horizontal axis, each with the grace
/// (`@101-129`). The two offsets are `|cell + 0.5 - entity|`; `half_width` is the body's own
/// `bbWidth / 2`.
pub const fn honey_is_sliding_down(
    on_ground: bool,
    feet_y: f64,
    cell_y: i32,
    delta_y: f64,
    abs_dx: f64,
    abs_dz: f64,
    half_width: f64,
) -> bool {
    if on_ground || feet_y > cell_y as f64 + 0.9375 - HONEY_EPSILON {
        return false;
    }
    if delta_y / HONEY_DRAG + HONEY_MIN_FALL_SPEED >= -HONEY_MIN_FALL_SPEED {
        return false;
    }
    let reach = HONEY_SLIDE_REACH + half_width;
    abs_dx + HONEY_EPSILON > reach || abs_dz + HONEY_EPSILON > reach
}

/// One slide's write: the velocity the tick leaves, and whether the fall distance is reset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoneySlide {
    pub velocity: Vec3,
    pub reset_fall_distance: bool,
}

/// `HoneyBlock.doSlideMovement@0-98`: a slide that began faster than `-0.13` (through
/// `getOldDeltaY`) keeps its horizontal speed scaled by `-0.05 / old` and takes
/// `getNewDeltaY(-0.05)` vertically, resetting nothing (`@19-66`); a slower one takes the same
/// vertical speed with its horizontal speed untouched and resets the fall distance (`@69-97`).
pub fn honey_slide(v: Vec3) -> HoneySlide {
    let old = honey_old_delta_y(v.y);
    let y = honey_new_delta_y(-HONEY_THROTTLE);
    if old < -HONEY_SLIDE_STARTS {
        let f = -HONEY_THROTTLE / old;
        HoneySlide { velocity: Vec3::new(v.x * f, y, v.z * f), reset_fall_distance: false }
    } else {
        HoneySlide { velocity: Vec3::new(v.x, y, v.z), reset_fall_distance: true }
    }
}

/// `HoneyBlock.doesEntityDoHoneyBlockSlideEffects@0-33`: a living body, a minecart, a primed TNT or
/// a boat — the four kinds that throw the honey's particles at all.
pub const fn honey_slide_effects_for(living: bool, minecart: bool, primed_tnt: bool, boat: bool) -> bool {
    living || minecart || primed_tnt || boat
}

/// The gate `maybeDoSlideEffects@0-55` rolls twice: `nextInt(5) == 0` for the sound (`@12-30`), and
/// again for the entity event, which only the server broadcasts (`@38-55`).
pub const HONEY_SLIDE_EFFECT_GATE: i32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoneySlideEffects {
    pub sound: bool,
    pub event: bool,
}

/// `HoneyBlock.maybeDoSlideEffects@0-55`: two draws of the level's random, in that order, spent only
/// for a body [`honey_slide_effects_for`] names — the sound at the first zero, the event at the
/// second and never on the client.
pub const fn honey_slide_effects(draws: [i32; 2], is_client_side: bool) -> HoneySlideEffects {
    HoneySlideEffects {
        sound: draws[0] == 0,
        event: !is_client_side && draws[1] == 0,
    }
}

/// `HoneyBlock.maybeDoSlideAchievement@0-43`: a server player whose slide lands on a game time that
/// is a multiple of `20` is the advancement's. No counter is kept: the clock is the level's.
pub const fn honey_slide_advancement(game_time: i64, is_server_player: bool) -> bool {
    is_server_player && game_time % HONEY_SLIDE_ADVANCEMENT_INTERVAL == 0
}

// ---- 8.3 The hanging signs: CeilingHangingSignBlock and WallHangingSignBlock ----------------------

/// `HangingSignBlock$Attachment`: what the sign's block entity reads its shape from — a wall sign is
/// always [`HangingSignAttachment::Wall`], a ceiling sign the other two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HangingSignAttachment {
    Wall,
    Ceiling,
    CeilingMiddle,
}

/// `Direction.fromYRot@0-17`: `from2DDataValue(Mth.floor(yRot / 90 + 0.5) & 3)`, whose 2D values are
/// `SOUTH 0, WEST 1, NORTH 2, EAST 3` — so a yaw of zero looks south and the quarter turns follow
/// `Direction.HORIZONTAL`. A click with no player reads `0.0f` (`UseOnContext.getRotation`).
pub const fn look_direction(y_rot: f32) -> Direction {
    const BY_2D: [Direction; 4] =
        [Direction::South, Direction::West, Direction::North, Direction::East];
    BY_2D[((y_rot as f64 / 90.0 + 0.5).floor() as i32 & 3) as usize]
}

/// `RotationSegment.convertToSegment(Direction)` through `SegmentedAnglePrecision.fromDirection@0-25`:
/// a vertical direction is segment `0`; a horizontal one is its 2D value shifted by
/// `precision - 2 = 2`, so `SOUTH 0`, `WEST 4`, `NORTH 8`, `EAST 12`.
pub const fn direction_segment(dir: Direction) -> u8 {
    if !dir.is_horizontal() {
        return 0;
    }
    let by_2d = match dir {
        Direction::South => 0,
        Direction::West => 1,
        Direction::North => 2,
        _ => 3,
    };
    by_2d << 2
}

/// `RotationSegment.convertToDirection@0-74`: `NORTH 0`, `EAST 4`, `SOUTH 8`, `WEST 12`, and nothing
/// for the twelve segments between. The jar's own table, and deliberately **not**
/// [`direction_segment`]'s: the two disagree at `NORTH`, which `convertToSegment` writes `8`.
pub const fn segment_direction(segment: u8) -> Option<Direction> {
    match segment & 15 {
        0 => Some(Direction::North),
        4 => Some(Direction::East),
        8 => Some(Direction::South),
        12 => Some(Direction::West),
        _ => None,
    }
}

/// The cell above a ceiling hanging sign, as `getStateForPlacement@82-195` reads it: the
/// `#all_hanging_signs` tag first, then whichever of the two signs' properties names its axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AboveSign {
    /// Not a hanging sign: the tag test fails and nothing above is read.
    Other,
    /// A `WallHangingSignBlock`, whose own `FACING` names the direction (`@94-134`).
    Wall(Direction),
    /// A `CeilingHangingSignBlock`, whose `ROTATION` names it (`@137-195`).
    Ceiling(u8),
}

/// One ceiling hanging sign's placement: the three properties the state is written with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CeilingSignPlacement {
    pub attached: bool,
    pub rotation: u8,
    pub waterlogged: bool,
}

/// `CeilingHangingSignBlock.getStateForPlacement@0-276`, in the jar's order. `attached` starts as
/// `!isFaceFull(above.getCollisionShape, DOWN) || isSecondaryUseActive` (`@51-80`): a ceiling that is
/// not a full face down, or a sneaking placer, hangs the sign by its chains. A hanging sign above
/// that is not being placed into (`@82-91`) then clears `attached` when that sign's axis is the
/// look's (`@94-195`). `ROTATION` is the opposite look's segment when the sign hangs (`@197-210`)
/// and the yaw turned half around when it stands (`@213-220`) — two reads that agree on the axis and
/// nowhere else. `WATERLOGGED` is the fluid's (`@257-273`).
pub fn ceiling_hanging_sign_placement(
    above_is_full_down: bool,
    secondary_use: bool,
    above: AboveSign,
    look: Direction,
    look_yaw: f32,
    fluid_is_water: bool,
) -> CeilingSignPlacement {
    let mut attached = !above_is_full_down || secondary_use;
    if above != AboveSign::Other && !secondary_use {
        let above_axis = match above {
            AboveSign::Wall(facing) => Some(facing.axis()),
            AboveSign::Ceiling(rotation) => segment_direction(rotation).map(Direction::axis),
            AboveSign::Other => None,
        };
        if above_axis == Some(look.axis()) {
            attached = false;
        }
    }
    let rotation = if attached {
        crate::place::rotation_segment(look_yaw + 180.0)
    } else {
        direction_segment(look.opposite())
    };
    CeilingSignPlacement { attached, rotation, waterlogged: fluid_is_water }
}

/// `CeilingHangingSignBlock.getYRotationDegrees@0-16` through `RotationSegment.convertToDegrees`:
/// the segment's own angle, which is `place::rotation_degrees`' one table.
pub fn ceiling_hanging_sign_y_rotation(rotation: u8) -> f32 {
    crate::place::rotation_degrees(rotation)
}

/// `CeilingHangingSignBlock.getAttachmentPoint@0-13` and `attachmentPoint@0-16`: the chains when
/// `ATTACHED` holds, the ceiling otherwise.
pub const fn ceiling_hanging_sign_attachment(attached: bool) -> HangingSignAttachment {
    if attached { HangingSignAttachment::CeilingMiddle } else { HangingSignAttachment::Ceiling }
}

/// `WallHangingSignBlock.canAttachTo@0-60`: a neighbour that is itself a wall hanging sign holds when
/// the two `FACING`s share an axis (`@9-47`); any other neighbour holds when its face is sturdy
/// `FULL` in the given direction (`@48-60`).
pub const fn wall_hanging_sign_can_attach(
    neighbour_is_wall_hanging_sign: bool,
    same_axis: bool,
    face_sturdy_full: bool,
) -> bool {
    if neighbour_is_wall_hanging_sign { same_axis } else { face_sturdy_full }
}

/// `WallHangingSignBlock.canPlace@0-69`: the sign hangs when **either** cell beside it holds it —
/// the quarter turn and the counter turn of its `FACING`, each read in the direction of the other
/// (`pos.relative(cw)` asked along `ccw`, and the pair the other way).
pub fn wall_hanging_sign_can_place(
    facing: Direction,
    pos: BlockPos,
    mut attaches: impl FnMut(BlockPos, Direction) -> bool,
) -> bool {
    let clockwise = facing.clockwise();
    let counter = clockwise.opposite();
    attaches(clockwise.relative_by(pos, 1), counter) || attaches(counter.relative_by(pos, 1), clockwise)
}

/// `WallHangingSignBlock.getStateForPlacement@0-157`: the click's looking directions in order; one
/// that is horizontal and **not** on the clicked face's axis (`@57-80`) gives
/// `FACING = dir.getOpposite()` (`@86-105`), kept when the state survives and `canPlace` holds
/// (`@106-126`); the first kept one answers, and no other does (`@156-157`).
pub fn wall_hanging_sign_placement(
    looks: impl IntoIterator<Item = Direction>,
    clicked_axis: Axis,
    mut survives: impl FnMut(Direction) -> bool,
    mut can_place: impl FnMut(Direction) -> bool,
) -> Option<Direction> {
    let facing = looks.into_iter().find(|dir| {
        dir.is_horizontal()
            && dir.axis() != clicked_axis
            && survives(dir.opposite())
            && can_place(dir.opposite())
    })?;
    Some(facing.opposite())
}

/// `WallHangingSignBlock.updateShape@0-58`: the neighbour on the sign's own quarter-turn axis
/// (`dir.getAxis() == FACING.getClockWise().getAxis()`, `@0-21`) that no longer lets it stand turns
/// it to air (`@24-40`); every other face owes the waterlogged shell's tick and nothing else.
pub fn wall_hanging_sign_update(
    dir: Direction,
    facing: Direction,
    can_survive: bool,
    waterlogged: bool,
) -> ShellShape {
    if dir.axis() == facing.clockwise().axis() && !can_survive {
        return ShellShape::Air;
    }
    ShellShape::Owed { water: if waterlogged { Some(crate::world_hooks::WATER_TICK_DELAY) } else { None } }
}

/// `CeilingHangingSignBlock.updateShape@0-43` and `canSurvive@0-24`: only `UP` asks, the ceiling
/// above must be face-sturdy `DOWN` for `SupportType.CENTER`, and a broken `UP` turns the sign to
/// air — the shell `HangingRootsBlock` writes (`7.1`), with the same face.
pub fn ceiling_hanging_sign_update(dir: Direction, can_survive: bool, waterlogged: bool) -> ShellShape {
    waterlogged_shell_update(Some(Direction::Up), dir, can_survive, waterlogged)
}

/// `WallHangingSignBlock.attachmentPoint@0-3`: a wall sign always answers `WALL`.
pub const fn wall_hanging_sign_attachment() -> HangingSignAttachment {
    HangingSignAttachment::Wall
}

// ---- 8.4 RedStoneOreBlock ------------------------------------------------------------------------

/// `RedStoneOreBlock.<init>@5-26`: `LIT` is `RedstoneTorchBlock.LIT` — the same property, defaulting
/// `false` — and every write is `setBlock(pos, state, 3)`, `update_flags::ALL`.
pub const REDSTONE_ORE_WRITE_FLAGS: i32 = update_flags::ALL;

/// `RedStoneOreBlock.interact@0-42`: the particles go out either way (`@0-4`); a lit cell writes
/// nothing, an unlit one writes `LIT = true`.
pub const fn redstone_ore_interact(lit: bool) -> Option<bool> {
    if lit { None } else { Some(true) }
}

/// `RedStoneOreBlock.attack@0-15` and `stepOn@0-23` are that one body: a left click always
/// (`@3-6`), a step unless the stepper is careful (`@0-11`). `useItemOn@0-20` is the same on the
/// server and the particles alone on the client — the client never writes a block.
pub const fn redstone_ore_touched(
    lit: bool,
    stepping_carefully: bool,
    is_client_side: bool,
) -> Option<bool> {
    if is_client_side || stepping_carefully { None } else { redstone_ore_interact(lit) }
}

/// `RedStoneOreBlock.isRandomlyTicking@0-13`: only a lit ore ticks, and `randomTick@0-37` is the
/// unlit write — the clock that ends the glow `interact` started.
pub const fn redstone_ore_randomly_ticks(lit: bool) -> bool {
    lit
}

pub const fn redstone_ore_random_tick(lit: bool) -> Option<bool> {
    if lit { Some(false) } else { None }
}

/// `RedStoneOreBlock.useItemOn@23-60`: the click passes to the item only when the held thing is a
/// `BlockItem` and its `BlockPlaceContext.canPlace` holds (`@53-56`); everything else — a pickaxe
/// included — answers `SUCCESS` (`@57-60`).
pub const fn redstone_ore_use_passes(holds_block_item: bool, can_place: bool) -> bool {
    holds_block_item && can_place
}

/// `RedStoneOreBlock.spawnAfterBreak@16-26`: with drops on, one `tryDropExperience` of
/// `UniformInt.of(1, 5)` — five values, so `1 + nextInt(5)`.
pub const REDSTONE_ORE_EXPERIENCE: (i32, i32) = (1, 5);
pub const REDSTONE_ORE_EXPERIENCE_SPREAD: i32 = 5;

pub const fn redstone_ore_experience(draw: i32) -> i32 {
    REDSTONE_ORE_EXPERIENCE.0 + draw.rem_euclid(REDSTONE_ORE_EXPERIENCE_SPREAD)
}

// ---- 8.5 MultifaceBlock: the sculk vein, the glow lichen, the resin clump -------------------------

/// `MultifaceBlock.pack@0-42` and `unpack@0-57`: the six faces are one bit each, `1 << ordinal`, and
/// `Direction.values()` is `Direction::ALL`'s order — so the mask and the enum are one table.
pub const MULTIFACE_ALL: u8 = 0x3f;

pub const fn multiface_bit(dir: Direction) -> u8 {
    1 << (dir as u8)
}

pub const fn multiface_has_face(faces: u8, dir: Direction) -> bool {
    faces & multiface_bit(dir) != 0
}

/// `MultifaceBlock.hasAnyFace@0-37` and `hasAnyVacantFace@0-37`, as the mask rather than the scan.
pub const fn multiface_has_any_face(faces: u8) -> bool {
    faces & MULTIFACE_ALL != 0
}

pub const fn multiface_has_any_vacant_face(faces: u8) -> bool {
    faces & MULTIFACE_ALL != MULTIFACE_ALL
}

/// `MultifaceBlock.removeFace@0-28`: the one face's property set `false`.
pub const fn multiface_remove_face(faces: u8, dir: Direction) -> u8 {
    faces & !multiface_bit(dir)
}

/// `MultifaceBlock.canAttachTo@0-37`: the neighbour's **block support** face read full, or else its
/// **collision** face — both on the neighbour, facing back at the lichen (`dir.getOpposite()`,
/// `@6-29`).
pub const fn multiface_attaches(support_face_full: bool, collision_face_full: bool) -> bool {
    support_face_full || collision_face_full
}

/// `MultifaceBlock.canSurvive@0-65`: every face the state holds must attach and at least one must
/// hold — a multiface with no face left is air, and a single failed face ends the read (`@42-53`)
/// before the later ones are asked.
pub fn multiface_can_survive(faces: u8, mut attaches: impl FnMut(Direction) -> bool) -> bool {
    let mut any = false;
    for dir in Direction::ALL {
        if !multiface_has_face(faces, dir) {
            continue;
        }
        if !attaches(dir) {
            return false;
        }
        any = true;
    }
    any
}

/// `MultifaceBlock.isValidStateForPlacement@0-52`: the face is one the block carries
/// (`isFaceSupported@0-1`, a constant `true` here and narrowed by a subclass), the cell is not
/// already this block holding that face (`@9-23`), and the neighbour holds it (`@36-52`).
pub const fn multiface_face_is_placeable(
    face_supported: bool,
    same_block: bool,
    already_that_face: bool,
    neighbour_attaches: bool,
) -> bool {
    face_supported && !(same_block && already_that_face) && neighbour_attaches
}

/// `MultifaceBlock.canBeReplaced@0-26`: a click holding the same item may fill a vacant face; any
/// other click replaces the cell whether or not a face is free.
pub const fn multiface_can_be_replaced(same_item: bool, any_vacant_face: bool) -> bool {
    !same_item || any_vacant_face
}

/// What `getStateForPlacement(state, level, pos, dir)@14-67` starts from: the state itself when the
/// cell already holds this block, a water source's waterlogged default, or a dry default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultifaceBase {
    SelfState,
    Dry,
    Waterlogged,
}

pub const fn multiface_base(same_block: bool, cell_is_water_source: bool) -> MultifaceBase {
    if same_block {
        MultifaceBase::SelfState
    } else if cell_is_water_source {
        MultifaceBase::Waterlogged
    } else {
        MultifaceBase::Dry
    }
}

/// `MultifaceBlock.updateShape@0-81`: the waterlogged shell's tick first and on every path
/// (`@0-29`), then air when no face is left (`@34-47`), then the one face whose neighbour stopped
/// holding is removed (`@48-81`). This is the write `growth`'s vine tick hands in as
/// `MultifaceBlock.canAttachTo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultifaceUpdate {
    pub faces: u8,
    pub air: bool,
    pub water: Option<u32>,
}

pub const fn multiface_update(
    faces: u8,
    waterlogged: bool,
    dir: Direction,
    neighbour_attaches: bool,
) -> MultifaceUpdate {
    let water = if waterlogged { Some(crate::world_hooks::WATER_TICK_DELAY) } else { None };
    if !multiface_has_any_face(faces) {
        return MultifaceUpdate { faces, air: true, water };
    }
    if multiface_has_face(faces, dir) && !neighbour_attaches {
        return MultifaceUpdate { faces: multiface_remove_face(faces, dir), air: false, water };
    }
    MultifaceUpdate { faces, air: false, water }
}

// ---- 8.6 SculkShriekerBlock: the half cell, the turn it owes and the summon's search ---------------

/// `SculkShriekerBlock.<clinit>@29-36` and `@42-51`: `SHAPE_COLLISION = Block.column(16.0, 0.0, 8.0)` —
/// a whole cell wide and half of one tall — and `TOP_Y` is that shape's `max(Axis.Y)`, `0.5`.
pub const SCULK_SHRIEKER_TOP_Y: f64 = 0.5;

/// `getCollisionShape@0-3`, `getOcclusionShape@0-3` and `useShapeForLightOcclusion@0-1` are that one
/// constant shape: a body walks onto a half cell, and light is shaded by the same half.
#[inline]
pub fn sculk_shrieker_box(cell: BlockPos) -> Aabb {
    Aabb::block_column(16.0, 0.0, 8.0).moved(Vec3::block_corner(cell))
}

/// `createBlockStateDefinition@0-45` and `<init>@5-58`: the three booleans a registered shrieker
/// starts with — `SHRIEKING`, `WATERLOGGED` and `CAN_SUMMON`, each `BlockStateProperties`' own
/// property, each `false` in the default state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShriekerState {
    pub shrieking: bool,
    pub waterlogged: bool,
    pub can_summon: bool,
}

pub const SCULK_SHRIEKER_DEFAULT: ShriekerState =
    ShriekerState { shrieking: false, waterlogged: false, can_summon: false };

/// `getStateForPlacement@0-33`: the default state with `WATERLOGGED` taken from the fluid in the
/// clicked cell, which is why a shrieker placed in a pool reads `getFluidState@0-23` as the water
/// source and every other one reads `BaseEntityBlock`'s empty fluid.
#[inline]
pub const fn shrieker_placement(cell_holds_water: bool) -> ShriekerState {
    ShriekerState { waterlogged: cell_holds_water, ..SCULK_SHRIEKER_DEFAULT }
}

/// `updateShape@0-16`: a waterlogged shell owes the water's own tick and nothing else here — the
/// `BaseEntityBlock` tail (`@34-48`) answers the state unchanged.
#[inline]
pub const fn shrieker_update_shape(waterlogged: bool) -> Option<u32> {
    if waterlogged { Some(crate::world_hooks::WATER_TICK_DELAY) } else { None }
}

/// The four sources `SculkShriekerBlockEntity.tryGetPlayer@0-100` asks about, in the order it asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerSource {
    /// `@1-13`: the entity itself is a `ServerPlayer`.
    ThisBody,
    /// `@14-36`: the body it drives — `getControllingPassenger` — is one.
    Passenger,
    /// `@37-67`: the owner of a `Projectile` is one.
    ProjectileOwner,
    /// `@68-98`: the owner of an `ItemEntity` is one.
    ItemOwner,
    /// `@99-100`: nothing the shrieker may scream at, and `tryShriek@0-4` then returns at once.
    None,
}

/// What `tryGetPlayer` was handed, as the four questions it asks of it (`@1`, `@18-27`, `@38-58`,
/// `@69-89`): a player on the shrieker, a body that drives one, a projectile's owner, an item's owner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stepping {
    pub player: bool,
    pub passenger_player: bool,
    pub projectile: bool,
    pub item: bool,
    pub owner_player: bool,
}

/// `tryGetPlayer@0-100`: the first source that answers wins, in the jar's order — a rider is asked
/// after the body itself, and a projectile's owner before an item's, so a player sitting on a thrown
/// item is found by the item's branch and not by the seat's.
pub const fn shrieker_player_source(who: Stepping) -> PlayerSource {
    if who.player {
        PlayerSource::ThisBody
    } else if who.passenger_player {
        PlayerSource::Passenger
    } else if who.projectile && who.owner_player {
        PlayerSource::ProjectileOwner
    } else if who.item && who.owner_player {
        PlayerSource::ItemOwner
    } else {
        PlayerSource::None
    }
}

/// `stepOn@0-55`: the client writes nothing (`@1-4`); on the server the entity is resolved by
/// `tryGetPlayer` and handed to `tryShriek` only while the cell carries a block entity (`@28-31`)
/// and the state is not already `SHRIEKING` (`tryShriek@10-26`). What the warning then owes is
/// [`crate::containers::Shrieker::try_shriek`]'s, and the warning level that may summon is
/// [`crate::containers::can_respond`]'s.
#[inline]
pub const fn shrieker_step_on(
    is_server: bool,
    stepped_by: PlayerSource,
    has_block_entity: bool,
    shrieking: bool,
) -> bool {
    is_server && has_block_entity && !shrieking && !matches!(stepped_by, PlayerSource::None)
}

/// `shriek@11-63`: the write is `SHRIEKING = true` at `flags = 2` — the clients are told and the
/// neighbours are not — the block's own turn is owed [`SCULK_SHRIEKER_DELAY`] ticks on, and the cell
/// raises level event `3007` and the `SHRIEK` game event in the same call.
pub const SCULK_SHRIEKER_WRITE_FLAGS: i32 = update_flags::CLIENTS;
pub const SCULK_SHRIEKER_LEVEL_EVENT: i32 = 3007;

/// What one scheduled turn of a shrieker owes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShriekerTurn {
    /// `tick@0-13`: `SHRIEKING` is `false` and the tick returns before the block entity is read.
    Silent,
    /// `tick@16-51`: `SHRIEKING = false` at `flags = 3` and the block entity then `tryRespond`s — one
    /// turn, so the clear and the answer cannot be separated.
    Cleared { flags: i32 },
}

#[inline]
pub const fn shrieker_turn(shrieking: bool) -> ShriekerTurn {
    if shrieking { ShriekerTurn::Cleared { flags: update_flags::ALL } } else { ShriekerTurn::Silent }
}

/// `preRemoveSideEffects@0-41` — the block entity's `onRemove`: a `SHRIEKING` cell hands its warning
/// to `tryRespond` while it is removed, so a shrieker broken mid-warning still summons; a silent one
/// goes quietly, and the client never answers (`@22-27`).
#[inline]
pub const fn shrieker_removal_responds(shrieking: bool, is_server: bool) -> bool { shrieking && is_server }

/// `tryRespond@28-39`: the darkness is laid about the cell's centre at radius `40` whether the summon
/// was attempted or not. `Warden.applyDarknessAround@18-28` reads that number as the reach of a
/// `DARKNESS` of `260` ticks that lasts `200` ticks on the client — the effect's own row is
/// [`crate::world_hooks::WARDEN_DARKNESS_DURATION`]'s, and `WARDEN_DARKNESS_RADIUS` there is the
/// warden's periodic call site, not this one.
pub const SHRIEK_DARKNESS_RADIUS: i32 = 40;

/// `playWardenReplySound@16-23`: `SOUND_BY_LEVEL` holds `1..=4`, so a shrieker at level `0` returns
/// before the three draws are spent; `@79-98` plays the sound at volume `5.0f` and pitch `1.0f` from
/// the cell [`crate::containers::warden_reply`] moves.
pub const WARDEN_REPLY_VOLUME: f32 = 5.0;
pub const WARDEN_REPLY_PITCH: f32 = 1.0;

#[inline]
pub const fn warden_reply_heard(warning: i32) -> bool { warning >= 1 && warning <= crate::containers::WARNING_MAX }

/// `SpawnUtil.trySpawnMob@22-55`: one attempt's two draws, `dx` then `dz`, each
/// `randomBetweenInclusive(-5, 5)` on the level's stream, and the walk starts
/// [`crate::containers::WARDEN_SPAWN_RANGE_Y`] above the shrieker.
#[inline]
pub fn summon_walk_start(origin: BlockPos, dx: i32, dz: i32) -> BlockPos {
    [origin[0] + dx, origin[1] + crate::containers::WARDEN_SPAWN_RANGE_Y, origin[2] + dz]
}

/// `SpawnUtil.moveToPossibleSpawnPosition@21-93`: from one cell below the start down through
/// `2 * WARDEN_SPAWN_RANGE_Y + 1` cells, the first cell that `SpawnUtil$Strategy.ON_TOP_OF_COLLIDER`
/// accepts — its own `UP` face full and the cell above it empty (`Strategy@0-33`) — takes the body
/// into that empty cell (`@73-82`). The jar caches the upper read between steps; the law asks about
/// the candidate alone, which is the same answer in the same order.
pub fn summon_cell(start: BlockPos, mut stands_on: impl FnMut(BlockPos) -> bool) -> Option<BlockPos> {
    let walked = 2 * crate::containers::WARDEN_SPAWN_RANGE_Y + 1;
    (1..=walked).find_map(|step| {
        let cell = [start[0], start[1] - step, start[2]];
        stands_on(cell).then(|| [cell[0], cell[1] + 1, cell[2]])
    })
}

/// `trySummonWarden@0-36`: a warning below `WARNING_MAX` returns `false` before a cell is read
/// (`@0-9`), which is why a level `1..=3` shrieker answers with a sound; at the top the whole summon
/// is one `SpawnUtil.trySpawnMob` of `WARDEN_SPAWN_ATTEMPTS` attempts in a `WARDEN_SPAWN_RANGE_XZ`
/// box `WARDEN_SPAWN_RANGE_Y` tall, `ON_TOP_OF_COLLIDER`, with the spawn's own AABB check off.
#[inline]
pub const fn warden_summon_reached(warning: i32) -> bool { warning >= crate::containers::WARNING_MAX }

// ---- 8.7 ConduitBlockEntity: the shape that makes it active, and the clock that draws -----------

/// `ConduitBlockEntity.serverTick@22-30`: the shape work runs when the game time turns forty.
pub const CONDUIT_SHAPE_EVERY: i64 = 40;
/// `serverTick@138-146`: the long ambient sound plays on the eightieth tick while active.
pub const CONDUIT_AMBIENT_EVERY: i64 = 80;
/// `serverTick@173-193`: the short ambient sound is due `60 + nextInt(40)` ticks on, and that
/// `nextInt` is the level's one draw of the whole tick.
pub const CONDUIT_AMBIENT_DELAY: i64 = 60;
pub const CONDUIT_AMBIENT_BOUND: i32 = 40;
/// `updateShape@279-295`: sixteen frame blocks make the conduit active.
pub const CONDUIT_ACTIVE_MIN: usize = 16;
/// `updateHunting@0-17`: forty-two — the whole frame — makes it hunt.
pub const CONDUIT_HUNTING_MIN: usize = 42;
/// `ConduitBlockEntity.VALID_BLOCKS` (`<clinit>`): the four blocks a frame cell may be.
pub const CONDUIT_FRAME_BLOCKS: [&str; 4] =
    ["prismarine", "prismarine_bricks", "sea_lantern", "dark_prismarine"];

/// One conduit's body: whether the last shape read made it active (`isActive`), and the tick the
/// next short ambient sound is due (`nextAmbientSoundActivation`, `0` until the first draw).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConduitBody {
    pub active: bool,
    pub next_ambient: i64,
}

/// `ConduitBlockEntity.updateShape@0-295`: the twenty-seven cells around the conduit must all hold
/// water (`Level.isWaterAt` — the conduit's own waterlogged cell counts), or the answer is `None`;
/// then the frame cells are counted where they are one of [`CONDUIT_FRAME_BLOCKS`]. The kept set
/// is the bytecode's fall-through read as one predicate: of the shell at distance two (the inner
/// twenty-seven skipped first), a cell is kept when one of its offsets is zero and another is two
/// — the three axial planes through the conduit, at distance two.
pub fn conduit_shape(
    pos: BlockPos,
    mut water_at: impl FnMut(BlockPos) -> bool,
    mut frame_at: impl FnMut(BlockPos) -> bool,
) -> Option<usize> {
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if !water_at([pos[0] + dx, pos[1] + dy, pos[2] + dz]) {
                    return None;
                }
            }
        }
    }
    let mut count = 0;
    for dx in -2i32..=2 {
        for dy in -2i32..=2 {
            for dz in -2i32..=2 {
                let (ax, ay, az) = (dx.abs(), dy.abs(), dz.abs());
                if ax <= 1 && ay <= 1 && az <= 1 {
                    continue;
                }
                let kept = (dx == 0 && (ay == 2 || az == 2))
                    || (dy == 0 && (ax == 2 || az == 2))
                    || (dz == 0 && (ax == 2 || ay == 2));
                if kept && frame_at([pos[0] + dx, pos[1] + dy, pos[2] + dz]) {
                    count += 1;
                }
            }
        }
    }
    Some(count)
}

// ---- 8.8 BrushableBlockEntity: the stroke window, the completion states, and the reset ----------

/// `BrushItem.getUseDuration@39-42`: a brush is held down two hundred ticks.
pub const BRUSH_USE_TICKS: i32 = 200;
/// `BrushItem.onUseTick@78-92`: a stroke lands when `i % 10 == 5`, `i` the tick of the use.
pub const BRUSH_STROKE_EVERY: i32 = 10;
pub const BRUSH_STROKE_PHASE: i32 = 5;
/// `BrushItem.spawnDustParticles@20-33`: the particle count is `nextInt(7, 12)` on the level's
/// random, then two `nextDouble` per particle — `1 + 4 * count` LCG steps a stroke.
pub const DUST_COUNT_MIN: i32 = 7;
pub const DUST_COUNT_BOUND: i32 = 12;
/// `BrushableBlockEntity.brush@68-70`: ten strokes break the block.
pub const BRUSHES_TO_BREAK: i32 = 10;
/// `brush@33-39`: a counted stroke rests the next one for ten ticks.
pub const BRUSH_COOLDOWN: i64 = 10;
/// `brush@13-19`: every stroke — counted or refused — pushes the reset forty ticks on.
pub const BRUSH_RESET_AFTER: i64 = 40;
/// `checkReset@75-87`: a reset that bit pushes the next read four ticks on.
pub const BRUSH_RESET_DELAY: i64 = 4;
/// `brush@84-97` and `checkReset@115-128`: the block's own tick is scheduled two ticks on.
pub const BRUSH_RESET_TICK: u32 = 2;

/// One brushable block's body: the stroke count, the tick the cooldown ends, the tick the count
/// resets at, and the face the first stroke hit (`hitDirection`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BrushableBody {
    pub brush_count: i32,
    pub cool_down_ends_at: i64,
    pub resets_at: i64,
    pub hit_direction: Option<Direction>,
}

/// `BrushableBlockEntity.getCompletionState@0-31`: the `DUSTED` value a count reads as — nothing,
/// then one below three strokes, two below six, three from six on.
pub const fn brush_completion(brush_count: i32) -> i32 {
    if brush_count == 0 {
        0
    } else if brush_count < 3 {
        1
    } else if brush_count < 6 {
        2
    } else {
        3
    }
}

/// What one stroke call did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrushStep {
    /// `brush@22-32`: the cooldown window has not passed — the stroke is refused (the reset
    /// deadline still moved).
    TooSoon,
    /// A counted stroke: the `DUSTED` value to write when the completion moved, and whether the
    /// count reached [`BRUSHES_TO_BREAK`] (the caller pays the completion then).
    Stroked { wrote: Option<i32>, completed: bool },
}

/// `BrushableBlockEntity.brush` @0-150, without the world writes: the hit face is remembered, the
/// reset deadline moves on every call, the cooldown window gates the count, and the completion is
/// read before and after the count grows.
pub fn brush_step(body: &mut BrushableBody, now: i64, hit: Direction) -> BrushStep {
    if body.hit_direction.is_none() {
        body.hit_direction = Some(hit);
    }
    body.resets_at = now + BRUSH_RESET_AFTER;
    if now < body.cool_down_ends_at {
        return BrushStep::TooSoon;
    }
    body.cool_down_ends_at = now + BRUSH_COOLDOWN;
    let before = brush_completion(body.brush_count);
    body.brush_count += 1;
    if body.brush_count >= BRUSHES_TO_BREAK {
        return BrushStep::Stroked { wrote: None, completed: true };
    }
    let after = brush_completion(body.brush_count);
    BrushStep::Stroked { wrote: (before != after).then_some(after), completed: false }
}

/// What one reset tick did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrushReset {
    /// The `DUSTED` value to write when the completion moved.
    pub wrote: Option<i32>,
    /// Whether the block's own tick is scheduled again (the count is not zero).
    pub reschedule: bool,
}

/// `BrushableBlockEntity.checkReset@0-131`: when the deadline has passed, the count falls by two
/// (floor zero) and the completion is re-read; a count at zero clears the body's fields, any other
/// count re-arms the block's own tick two ticks on.
pub fn brush_check_reset(body: &mut BrushableBody, now: i64) -> BrushReset {
    let mut wrote = None;
    if body.brush_count != 0 && now >= body.resets_at {
        let before = brush_completion(body.brush_count);
        body.brush_count = (body.brush_count - 2).max(0);
        let after = brush_completion(body.brush_count);
        if before != after {
            wrote = Some(after);
        }
        body.resets_at = now + BRUSH_RESET_DELAY;
    }
    if body.brush_count == 0 {
        body.hit_direction = None;
        body.resets_at = 0;
        body.cool_down_ends_at = 0;
    }
    BrushReset { wrote, reschedule: body.brush_count != 0 }
}

/// `BrushableBlock.getTurnsInto` for the two brushable blocks (`Blocks.<clinit>`: suspicious sand
/// turns into sand, suspicious gravel into gravel); any other block turns into air.
pub fn brushable_turns_into(name: &str) -> Option<&'static str> {
    match name {
        "suspicious_sand" => Some("sand"),
        "suspicious_gravel" => Some("gravel"),
        _ => None,
    }
}

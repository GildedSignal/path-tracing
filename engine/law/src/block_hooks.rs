//! Position-offset collision shapes (`BambooStalkBlock`, `SpeleothemBlock`), ShulkerBox
//! shape/animation/open/break rules, and non-player/world block hooks (Mojang 26.2).
//!
//! Block identity is strictly data-driven (`BlockId` and properties, never block-name strings).

use crate::basis::cell::{Hook, StateId};
use crate::interact::Direction;
use crate::neighbor::update_flags;
use crate::{Aabb, BlockPos, CollisionContext, Vec3, World};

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

//! Mojang 26.2 world-hook and world-edit laws:
//! 1. Water/lava bucket place, waterlog, sneak redirect, evaporation, and pickup
//!    (`BucketItem`, `LiquidBlock`, `SimpleWaterloggedBlock`, `ItemUtils.createFilledResult`).
//! 2. Pressure plate press, entity/mob filtering, weighted ceiling, and scheduled release
//!    (`BasePressurePlateBlock`, `PressurePlateBlock`, `WeightedPressurePlateBlock`).
//! 3. Button press, support-cell neighbor updates, arrow hold re-arm, and exact shapes
//!    (`ButtonBlock`, `FaceAttachedHorizontalDirectionalBlock`).
//! 4. Tripwire hook & string line scan, one walk per line in `SOUTH`/`WEST` and in the hook's
//!    facing (`i < 42`), `farDist > 1`, a gap clearing `ATTACHED`, shears disarm (`flags = 260`),
//!    delay-0 echo, and removal phantom-powered trigger (`TripWireBlock`, `TripWireHookBlock`).
//!
//! Block identity is strictly data-driven (`BlockId` and properties, never block-name strings).

use std::sync::OnceLock;
use crate::interact::{AttachFace, BlockHitResult, BlockId, ClipFluidMode, Direction, Power, direct};
use crate::basis::cell::{CellState, StateId, WaterContainer, WorldMut, DIRECTION};
use crate::fluid::FlowKind;
use crate::neighbor::update_flags;
use crate::{Aabb, BlockPos, Vec3};

/// `pos.relative(dir, n)`.
#[inline]
pub const fn step_n(dir: Direction, [x, y, z]: BlockPos, n: i32) -> BlockPos {
    let [dx, dy, dz] = dir.step();
    [x + dx * n, y + dy * n, z + dz * n]
}

// ============================================================================
// 1. Bucket place / waterlog / evaporation / pickup
// ============================================================================

/// `Block.UPDATE_ALL` (`3`): used by `SimpleWaterloggedBlock.{placeLiquid,pickupBlock}`,
/// `ButtonBlock`, `TripWireBlock` (normal writes), and `TripWireHookBlock`.
pub const UPDATE_ALL: i32 = update_flags::ALL;
/// `Block.UPDATE_CLIENTS` (`2`): used by `BasePressurePlateBlock.checkPressed`.
pub const UPDATE_CLIENTS: i32 = update_flags::CLIENTS;
/// `Block.UPDATE_ALL_IMMEDIATE` (`11`): used by `BucketItem.emptyContents` and `LiquidBlock.pickupBlock`.
pub const UPDATE_ALL_IMMEDIATE: i32 = update_flags::ALL_IMMEDIATE;
/// `Block.UPDATE_NONE` (`260 = 4 | 256`): used by `TripWireBlock.playerWillDestroy` (shears disarm).
pub const UPDATE_NONE: i32 = update_flags::INVISIBLE | update_flags::SKIP_BLOCK_ENTITY_SIDEEFFECTS;

/// `Fluids.WATER.getTickDelay(level)`.
pub const WATER_TICK_DELAY: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BucketContent {
    Empty,
    Water,
    Lava,
}

impl BucketContent {
    #[inline]
    pub const fn is_flowing_fluid(self) -> bool {
        !matches!(self, Self::Empty)
    }

    /// `BucketItem.getFluidContext` (`@0-19`).
    #[inline]
    pub const fn fluid_context(self) -> ClipFluidMode {
        match self {
            Self::Empty => ClipFluidMode::SourceOnly,
            Self::Water | Self::Lava => ClipFluidMode::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BucketStack {
    pub content: BucketContent,
    pub count: u32,
}

impl BucketStack {

    #[inline]
    pub const fn new(content: BucketContent, count: u32) -> Self {
        Self { content, count }
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.count == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilledResult {
    pub hand_stack: BucketStack,
    pub added_to_inventory: Option<BucketStack>,
    pub dropped: Option<BucketStack>,
}

/// `BucketItem.getEmptySuccessItem(ItemStack, Player)` (`@0-19`).
#[inline]
pub const fn bucket_empty_success_item(held: BucketStack, has_infinite_materials: bool) -> BucketStack {
    if !has_infinite_materials {
        BucketStack::new(BucketContent::Empty, 1)
    } else {
        held
    }
}

/// `ItemUtils.createFilledResult(held, player, filled, limitCreative=true)` (`@0-71`).
pub const fn create_filled_result(
    mut held: BucketStack,
    filled: BucketStack,
    has_infinite_materials: bool,
    inventory_contains_filled: bool,
    inventory_can_add_filled: bool,
) -> FilledResult {
    if has_infinite_materials {
        let added = if !inventory_contains_filled {
            Some(filled)
        } else {
            None
        };
        return FilledResult {
            hand_stack: held,
            added_to_inventory: added,
            dropped: None,
        };
    }
    held.count = held.count.saturating_sub(1);
    if held.is_empty() {
        return FilledResult {
            hand_stack: filled,
            added_to_inventory: None,
            dropped: None,
        };
    }
    if inventory_can_add_filled {
        FilledResult {
            hand_stack: held,
            added_to_inventory: Some(filled),
            dropped: None,
        }
    } else {
        FilledResult {
            hand_stack: held,
            added_to_inventory: None,
            dropped: Some(filled),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BucketSound {
    EmptyWater,
    EmptyLava,
    FireExtinguish,
    PickupWater,
    PickupLava,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BucketGameEvent {
    FluidPlace,
    FluidPickup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellEvent {
    SetBlock { pos: BlockPos, state: StateId, flags: i32 },
    DestroyBlock { pos: BlockPos, drop: bool },
    UpdateNeighborsAt { pos: BlockPos, source_id: BlockId },
    ScheduleTick { pos: BlockPos, block_id: BlockId, delay: u32 },
    ScheduleFluidTick { pos: BlockPos, fluid: BucketContent, delay: u32 },
    SensorFeedback { pos: BlockPos, activated: bool },
    HookFeedback { pos: BlockPos, feedback: TripwireHookFeedback },
    GameEventShear { pos: BlockPos },
    PlaySound { pos: BlockPos, sound: BucketSound },
    GameEvent { pos: BlockPos, event: BucketGameEvent },
    EvaporateSmokeParticles { pos: BlockPos, count: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BucketUseResult {
    Pass,
    Fail,
    Success(FilledResult),
}

/// `BucketItem`'s source state per content, resolved once. `BlockId::of` formats its key
/// (`minecraft:water`) and hashes it, so a per-use lookup is an allocation per bucket; the row
/// here is the state itself, indexed by the content's ordinal.
fn bucket_source(content: BucketContent) -> StateId {
    static SOURCES: [OnceLock<StateId>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    *SOURCES[content as usize].get_or_init(|| match content {
        BucketContent::Water => BlockId::of("water").default_state(),
        BucketContent::Lava => BlockId::of("lava").default_state(),
        BucketContent::Empty => StateId::AIR,
    })
}

/// `BucketPickup.pickupBlock` for liquid blocks and waterlogged blocks.
pub(crate) fn bucket_pickup_block(
    world: &impl WorldMut,
    pos: BlockPos,
    events: &mut Vec<CellEvent>,
) -> Option<(BucketStack, BucketSound)> {
    let cell = world.cell(pos);
    // The state's own fluid row (kind + amount), not its name: a source is `amount.source`.
    let (content, sound) = match cell.kind() {
        CellState::Fluid { kind, cell: amount } if amount.source => match kind {
            FlowKind::Water => (BucketContent::Water, BucketSound::PickupWater),
            FlowKind::Lava { .. } => (BucketContent::Lava, BucketSound::PickupLava),
        },
        _ if cell.is_waterlogged_container() && cell.get("waterlogged") == Some("true") => {
            let dry = cell.with_bool("waterlogged", false);
            events.push(CellEvent::SetBlock { pos, state: dry, flags: UPDATE_ALL });
            if !world.can_survive(pos, dry) {
                events.push(CellEvent::DestroyBlock { pos, drop: true });
            }
            return Some((BucketStack::new(BucketContent::Water, 1), BucketSound::PickupWater));
        }
        _ => return None,
    };
    events.push(CellEvent::SetBlock { pos, state: StateId::AIR, flags: UPDATE_ALL_IMMEDIATE });
    Some((BucketStack::new(content, 1), sound))
}

fn emit_empty_sound_and_event(pos: BlockPos, content: BucketContent, events: &mut Vec<CellEvent>) {
    let sound = match content {
        BucketContent::Lava => BucketSound::EmptyLava,
        BucketContent::Water | BucketContent::Empty => BucketSound::EmptyWater,
    };
    events.push(CellEvent::PlaySound { pos, sound });
    events.push(CellEvent::GameEvent {
        pos,
        event: BucketGameEvent::FluidPlace,
    });
}

/// `BucketItem.emptyContents(LivingEntity, Level, BlockPos, BlockHitResult)` (`@0-463`).
pub(crate) fn bucket_empty_contents(
    world: &impl WorldMut,
    water_evaporates: bool,
    content: BucketContent,
    pos: BlockPos,
    hit: Option<(BlockPos, Direction)>,
    is_sneaking: bool,
    is_client_side: bool,
    events: &mut Vec<CellEvent>,
) -> bool {
    if !content.is_flowing_fluid() {
        return false;
    }
    let state = world.cell(pos);
    let rules = state.rules();
    let water = content == BucketContent::Water;
    let can_replace = if water { rules.replaceable_by_water } else { rules.replaceable_by_lava };
    let accepts_water = water && rules.water_container == WaterContainer::Accepts;
    let proceed = rules.is_air || ((can_replace || accepts_water) && (!is_sneaking || hit.is_none()));
    if !proceed {
        return hit.is_some_and(|(hit_pos, face)| bucket_empty_contents(
            world, water_evaporates, content, face.relative(hit_pos), None, is_sneaking, is_client_side, events,
        ));
    }

    if water && water_evaporates {
        events.push(CellEvent::PlaySound { pos, sound: BucketSound::FireExtinguish });
        events.push(CellEvent::EvaporateSmokeParticles { pos, count: 8 });
        return true;
    }

    if water && rules.water_container != WaterContainer::None {
        // BucketItem ignores placeLiquid's return value, including for an already wet block.
        if accepts_water && state.get("waterlogged") == Some("false") && !is_client_side {
            events.push(CellEvent::SetBlock { pos, state: state.with_bool("waterlogged", true), flags: UPDATE_ALL });
            events.push(CellEvent::ScheduleFluidTick { pos, fluid: content, delay: WATER_TICK_DELAY });
        }
    } else {
        if !is_client_side && can_replace && !rules.is_air && !matches!(state.kind(), CellState::Fluid { .. }) {
            events.push(CellEvent::DestroyBlock { pos, drop: true });
        }
        let source = bucket_source(content);
        if state != source {
            events.push(CellEvent::SetBlock { pos, state: source, flags: UPDATE_ALL_IMMEDIATE });
        }
    }
    emit_empty_sound_and_event(pos, content, events);
    true
}

/// `BucketItem.use(Level, Player, InteractionHand)` (`@0-369`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn bucket_use(
    world: &impl WorldMut,
    water_evaporates: bool,
    held: BucketStack,
    hit: BlockHitResult,
    may_interact: bool,
    may_use_item_at_offset: bool,
    is_sneaking: bool,
    has_infinite_materials: bool,
    inventory_contains_result: bool,
    inventory_can_add_result: bool,
    is_client_side: bool,
    events: &mut Vec<CellEvent>,
) -> BucketUseResult {
    let BlockHitResult::Hit { pos, face, .. } = hit else {
        return BucketUseResult::Pass;
    };
    let offset_pos = face.relative(pos);
    if !may_interact || !may_use_item_at_offset {
        return BucketUseResult::Fail;
    }

    let hit_state = world.cell(pos);
    let target = if hit_state.rules().water_container != WaterContainer::None && matches!(held.content, BucketContent::Water) {
        pos
    } else {
        offset_pos
    };

    if bucket_empty_contents(
        world,
        water_evaporates,
        held.content,
        target,
        Some((pos, face)),
        is_sneaking,
        is_client_side,
        events,
    ) {
        let empty_item = bucket_empty_success_item(held, has_infinite_materials);
        let swap = create_filled_result(
            held,
            empty_item,
            has_infinite_materials,
            inventory_contains_result,
            inventory_can_add_result,
        );
        return BucketUseResult::Success(swap);
    }

    if matches!(held.content, BucketContent::Empty) {
        if let Some((picked, sound)) = bucket_pickup_block(world, pos, events) {
            events.push(CellEvent::PlaySound { pos, sound });
            events.push(CellEvent::GameEvent {
                pos,
                event: BucketGameEvent::FluidPickup,
            });
            let swap = create_filled_result(
                held,
                picked,
                has_infinite_materials,
                inventory_contains_result,
                inventory_can_add_result,
            );
            return BucketUseResult::Success(swap);
        }
    }

    BucketUseResult::Fail
}

// ============================================================================
// 2. Pressure plates (`BasePressurePlateBlock`, `PressurePlateBlock`, `WeightedPressurePlateBlock`)
// ============================================================================

/// `BasePressurePlateBlock.getPressedTime`: 20 ticks (wood, stone, polished blackstone).
pub const PRESSURE_PLATE_PRESSED_TIME_STANDARD: u32 = 20;
/// `WeightedPressurePlateBlock.getPressedTime`: 10 ticks (light/gold, heavy/iron).
pub const PRESSURE_PLATE_PRESSED_TIME_WEIGHTED: u32 = 10;

/// `BasePressurePlateBlock.TOUCH_AABB`: `Block.column(14.0, 0.0, 4.0)`.
pub const PRESSURE_PLATE_TOUCH_AABB: Aabb = Aabb::block_column(14.0, 0.0, 4.0);

/// `BasePressurePlateBlock.SHAPE` (unpressed).
pub const PRESSURE_PLATE_SHAPE: Aabb = Aabb::block_column(14.0, 0.0, 1.0);

/// `BasePressurePlateBlock.SHAPE_PRESSED` (signal > 0).
pub const PRESSURE_PLATE_SHAPE_PRESSED: Aabb = Aabb::block_column(14.0, 0.0, 0.5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressurePlateKind {
    /// Wooden (`mobs_only: false`, `Sensitivity.EVERYTHING`) and Stone / Polished Blackstone
    /// (`mobs_only: true`, `Sensitivity.MOBS`).
    Binary { mobs_only: bool },
    /// Light weighted (`max_weight: 15`) and Heavy weighted (`max_weight: 150`).
    Weighted { max_weight: i32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PressurePlateState {
    pub block_id: BlockId,
    pub kind: PressurePlateKind,
    pub signal: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriggerEntity {
    pub bbox: Aabb,
    pub is_living: bool,
    pub is_spectator: bool,
    pub is_ignoring_block_triggers: bool,
}


fn notify_attached(pos: BlockPos, support: Direction, source_id: BlockId, events: &mut Vec<CellEvent>) {
    events.extend([pos, support.relative(pos)].map(|pos| CellEvent::UpdateNeighborsAt { pos, source_id }));
}

struct SensorPulse {
    pos: BlockPos,
    support: Direction,
    state: StateId,
    signal: u8,
    delay: u32,
    flags: i32,
}

impl SensorPulse {
    /// The state the row's signal composes: `power` on a weighted plate, `powered` on everything
    /// else. The plate, the button and the hook differ in nothing here.
    fn pressed(&self) -> StateId {
        if self.state.get("power").is_some() {
            self.state.with("power", &self.signal.to_string())
        } else {
            self.state.with_bool("powered", self.signal != 0)
        }
    }

    /// The row's write and its two neighbours: the composed state, then `pos` and its support.
    fn write(&self, next: StateId, events: &mut Vec<CellEvent>) {
        events.push(CellEvent::SetBlock { pos: self.pos, flags: self.flags, state: next });
        notify_attached(self.pos, self.support, self.state.block(), events);
    }

    /// A block whose state is its own signal: write on an edge, one feedback, a recheck while pressed.
    fn emit(self, previous: u8, hand_press: bool, events: &mut Vec<CellEvent>) {
        if self.signal != previous || hand_press {
            self.write(self.pressed(), events);
        }
        let activated = self.signal > 0;
        let feedback = CellEvent::SensorFeedback { pos: self.pos, activated };
        let edge = activated != (previous > 0);
        if edge && !hand_press {
            events.push(feedback);
        }
        if activated {
            events.push(CellEvent::ScheduleTick { pos: self.pos, block_id: self.state.block(), delay: self.delay });
        }
        if hand_press {
            events.push(feedback);
        }
    }
}

impl PressurePlateState {
    #[inline]
    pub const fn pressed_time(self) -> u32 {
        match self.kind {
            PressurePlateKind::Binary { .. } => PRESSURE_PLATE_PRESSED_TIME_STANDARD,
            PressurePlateKind::Weighted { .. } => PRESSURE_PLATE_PRESSED_TIME_WEIGHTED,
        }
    }


    /// `BasePressurePlateBlock`'s row: `ownSignal` on its one emitting face, `Direction::Up`.
    pub const fn power(self) -> Power {
        (self.signal, Some(Direction::Up))
    }

    /// `BasePressurePlateBlock.ownSignal`: `.0` of the row.
    pub const fn own_signal(self) -> u8 { self.power().0 }

    /// `BasePressurePlateBlock.getDirectSignal` (`@0-15`): `signal` only for `Direction::Up`.
    pub const fn direct_signal(self, dir: Direction) -> u8 { direct(self.power(), dir) }

    /// `BasePressurePlateBlock.getEntityCount` (`@0-24`) + `PressurePlateBlock`/`WeightedPressurePlateBlock.getSignalStrength`.
    pub fn compute_signal_strength(self, pos: BlockPos, entities: &[TriggerEntity]) -> u8 {
        let touch = PRESSURE_PLATE_TOUCH_AABB.moved(Vec3::block_corner(pos));
        let mobs_only = matches!(self.kind, PressurePlateKind::Binary { mobs_only: true });
        let count = entities.iter().filter(|e| counts_on_plate(e, touch, mobs_only)).count() as i32;
        weighted_or_binary_signal(self.kind, count)
    }
}

/// `BasePressurePlateBlock.getEntityCount`'s one predicate: not a spectator, not ignoring block
/// triggers, a mob if the plate only senses mobs, and the box touching the plate's touch box.
///
/// The poll and the occupancy set both call this, so a fast path cannot drift from its oracle.
#[inline]
pub fn counts_on_plate(entity: &TriggerEntity, touch: Aabb, mobs_only: bool) -> bool {
    !entity.is_spectator
        && !entity.is_ignoring_block_triggers
        && (!mobs_only || entity.is_living)
        && entity.bbox.intersects(touch)
}

/// What a pressure plate can count, kept as the set the movement path edits.
///
/// `compute_signal_strength` filters **every entity in the world** on every step, which makes a
/// plate world-proportional per bot tick. The count can change only when an entity crosses the
/// plate's touch box, or when the set changes (a spawn, a despawn): so the plate holds the indices
/// of the bodies whose box touches it, and a step reads those bodies only.
///
/// The flags are read **live** off `entities`, so a flag flip on a body already inside needs no
/// edit. A body that *moved* does, because its box may have left — that is the one thing the write
/// path must report, and it already knows it (it is moving the box).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlateOccupancy {
    /// Indices into the caller's entity slice, ascending. An index means "this body's box touched
    /// the plate's box at its last edit".
    touching: Vec<u32>,
}

impl PlateOccupancy {
    /// An entity crossed into the box, or a body spawned inside it.
    #[inline]
    pub fn enter(&mut self, i: u32) {
        if let Err(at) = self.touching.binary_search(&i) {
            self.touching.insert(at, i);
        }
    }

    /// An entity crossed out of the box, or left the world.
    #[inline]
    pub fn leave(&mut self, i: u32) {
        if let Ok(at) = self.touching.binary_search(&i) {
            self.touching.remove(at);
        }
    }

    /// A whole set changed at once — a section load, a dimension change, a spawn batch. The caller
    /// passes everything that touches the box now.
    pub fn cleared_to(&mut self, indices: impl IntoIterator<Item = u32>) {
        self.touching = indices.into_iter().collect();
        self.touching.sort_unstable();
        self.touching.dedup();
    }

    /// How many occupants the plate counts. `O(occupants)`, and the same predicate the poll uses.
    pub fn count(&self, kind: PressurePlateKind, pos: BlockPos, entities: &[TriggerEntity]) -> i32 {
        let touch = PRESSURE_PLATE_TOUCH_AABB.moved(Vec3::block_corner(pos));
        let mobs_only = matches!(kind, PressurePlateKind::Binary { mobs_only: true });
        self.touching
            .iter()
            .filter_map(|&i| entities.get(i as usize))
            .filter(|e| counts_on_plate(e, touch, mobs_only))
            .count() as i32
    }

    /// `BasePressurePlateBlock.getSignalStrength` over the occupants — equal to
    /// `compute_signal_strength` whenever the set is current, which is the certificate.
    pub fn signal(&self, kind: PressurePlateKind, pos: BlockPos, entities: &[TriggerEntity]) -> u8 {
        weighted_or_binary_signal(kind, self.count(kind, pos, entities))
    }

    /// The indices this plate believes are inside, for the write path to diff against.
    pub fn touching(&self) -> &[u32] { &self.touching }
}

/// Exact `PressurePlateBlock` (`> 0 ? 15 : 0`) and `WeightedPressurePlateBlock`
/// (`Mth.ceil((float) min(count, maxWeight) / (float) maxWeight * 15.0F)`) signal formula.
#[inline]
pub fn weighted_or_binary_signal(kind: PressurePlateKind, count: i32) -> u8 {
    match kind {
        PressurePlateKind::Binary { .. } => {
            if count > 0 { 15 } else { 0 }
        }
        PressurePlateKind::Weighted { max_weight } => {
            let i = count.min(max_weight);
            if i > 0 {
                let f = (max_weight.min(i) as f32) / (max_weight as f32);
                (f * 15.0f32).ceil() as u8
            } else {
                0
            }
        }
    }
}

/// `BasePressurePlateBlock.checkPressed`.
fn pressure_plate_check_pressed(
    state: StateId, plate: PressurePlateState, pos: BlockPos, entities: &[TriggerEntity],
    events: &mut Vec<CellEvent>,
) {
    let pulse = SensorPulse {
        pos,
        support: Direction::Down,
        state,
        signal: plate.compute_signal_strength(pos, entities),
        delay: plate.pressed_time(),
        flags: UPDATE_CLIENTS,
    };
    pulse.emit(plate.signal, false, events);
}



/// `BasePressurePlateBlock.affectNeighborsAfterRemoval` (`@0-19`).
pub fn pressure_plate_after_removal(
    plate: PressurePlateState,
    pos: BlockPos,
    moved_by_piston: bool,
    events: &mut Vec<CellEvent>,
) {
    if !moved_by_piston && plate.own_signal() > 0 {
        notify_attached(pos, Direction::Down, plate.block_id, events);
    }
}

// ============================================================================
// 3. Buttons (`ButtonBlock`, `FaceAttachedHorizontalDirectionalBlock`)
// ============================================================================

/// Stone and polished blackstone buttons (`ticksToStayPressed = 20`).
pub const BUTTON_STAY_STONE: u32 = 20;
/// All 12 wooden buttons (`ticksToStayPressed = 30`).
pub const BUTTON_STAY_WOOD: u32 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonState {
    pub block_id: BlockId,
    pub face: AttachFace,
    pub facing: Direction,
    pub powered: bool,
    pub ticks_to_stay_pressed: u32,
    pub arrow_activatable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonUseResult {
    Consume,
    Success,
}



impl ButtonState {
    /// `FaceAttachedHorizontalDirectionalBlock.getConnectedDirection` (`CEILING->DOWN, FLOOR->UP, WALL->FACING`).
    #[inline]
    pub const fn connected_direction(self) -> Direction {
        self.face.connected_direction(self.facing)
    }

    /// `ButtonBlock.updateNeighbours` secondary cell (`pos.relative(getConnectedDirection(state).opposite())`).
    #[inline]
    pub const fn support_pos(self, pos: BlockPos) -> BlockPos {
        self.connected_direction().opposite().relative(pos)
    }

    /// `ButtonBlock`'s row: `15` when powered, from `getConnectedDirection(state)`.
    pub const fn power(self) -> Power {
        (crate::redstone::binary_signal(self.powered), Some(self.connected_direction()))
    }

    /// `ButtonBlock.ownSignal` (`@0-22`): `.0` of the row.
    pub const fn own_signal(self) -> u8 { self.power().0 }

    /// `ButtonBlock.getDirectSignal` (`@0-29`): 15 toward `getConnectedDirection(state)`.
    pub const fn direct_signal(self, dir: Direction) -> u8 { direct(self.power(), dir) }

    /// `ButtonBlock.getShape` (`@0-13`, `makeShapes` `@0-45`).
    pub const fn shape(self) -> Aabb {
        let depth = if self.powered { 1.0 / 16.0 } else { 2.0 / 16.0 };
        let w_lo = 5.0 / 16.0;
        let w_hi = 11.0 / 16.0;
        let h_lo = 6.0 / 16.0;
        let h_hi = 10.0 / 16.0;
        if matches!(self.face, AttachFace::Wall) {
            return wall_sensor_shape(self.facing, h_lo, h_hi, depth);
        }
        let (x0, x1, z0, z1) = if matches!(self.facing, Direction::North | Direction::South) {
            (w_lo, w_hi, h_lo, h_hi)
        } else {
            (h_lo, h_hi, w_lo, w_hi)
        };
        Aabb::ordered(x0, 0.0, z0, x1, 1.0, z1)
            .on_unit_face(self.connected_direction().opposite(), depth)
    }
}

const fn wall_sensor_shape(facing: Direction, bottom: f64, top: f64, depth: f64) -> Aabb {
    let support = if facing.is_horizontal() { facing.opposite() } else { Direction::South };
    Aabb::ordered(5.0 / 16.0, bottom, 5.0 / 16.0, 11.0 / 16.0, top, 11.0 / 16.0)
        .on_unit_face(support, depth)
}

fn update_button(
    state: StateId, button: ButtonState, pos: BlockPos, pressed: bool, hand_press: bool,
    events: &mut Vec<CellEvent>,
) {
    let pulse = SensorPulse {
        pos,
        support: button.connected_direction().opposite(),
        state,
        signal: crate::redstone::binary_signal(pressed),
        delay: button.ticks_to_stay_pressed,
        flags: UPDATE_ALL,
    };
    pulse.emit(button.own_signal(), hand_press, events);
}

pub enum SensorInput<'a> {
    Use,
    Contact { bodies: &'a [TriggerEntity], arrows: &'a [Aabb], client: bool },
    Scheduled { bodies: &'a [TriggerEntity], arrows: &'a [Aabb] },
}

/// Which bodies a trigger's recheck reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reads {
    /// `BasePressurePlateBlock`: the entity count through its sensitivity and weight.
    Bodies,
    /// `ButtonBlock`: only arrows that are activatable.
    Arrows,
}

/// One row per trigger class: what `Use` does to it and what its recheck reads. The write
/// itself is `SensorPulse` for every row, so a new trigger class (a diode, a lever) is a line
/// here plus its payload case, and `sensor_events` grows no arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerRow {
    /// `Use` on an idle trigger presses it by hand (`ButtonBlock.use`); a plate has no `Use`.
    pub hand_press: bool,
    pub reads: Reads,
}

const TRIGGER_ROWS: [TriggerRow; 2] = [
    TriggerRow { hand_press: false, reads: Reads::Bodies },
    TriggerRow { hand_press: true, reads: Reads::Arrows },
];

/// The payload a trigger class carries, classified once from the cell.
#[derive(Clone, Copy)]
pub enum Trigger {
    Plate(PressurePlateState),
    Button(ButtonState),
}

impl CellState {
    /// The trigger row and payload, or `None` for a cell that answers no sensor input.
    pub const fn trigger(self) -> Option<Trigger> {
        match self {
            CellState::PressurePlate(plate) => Some(Trigger::Plate(plate)),
            CellState::Button(button) => Some(Trigger::Button(button)),
            _ => None,
        }
    }
}

impl Trigger {
    pub const fn row(self) -> TriggerRow {
        match self {
            Trigger::Plate(_) => TRIGGER_ROWS[0],
            Trigger::Button(_) => TRIGGER_ROWS[1],
        }
    }

    /// The signal it is already emitting: the plate's `signal`, the button's `powered`.
    pub const fn own_signal(self) -> u8 {
        match self {
            Trigger::Plate(plate) => plate.own_signal(),
            Trigger::Button(button) => button.own_signal(),
        }
    }

    /// What a recheck writes, chosen by the row's `reads`: bodies for a plate, arrows for a button.
    fn recheck(
        self, state: StateId, pos: BlockPos, input: SensorInput<'_>, events: &mut Vec<CellEvent>,
    ) {
        let (bodies, arrows) = match input {
            SensorInput::Contact { bodies, arrows, .. } | SensorInput::Scheduled { bodies, arrows } => (bodies, arrows),
            SensorInput::Use => return,
        };
        match (self.row().reads, self) {
            (Reads::Bodies, Trigger::Plate(plate)) => {
                pressure_plate_check_pressed(state, plate, pos, bodies, events)
            }
            (Reads::Arrows, Trigger::Button(button)) => {
                let bounds = button.shape().moved(Vec3::block_corner(pos));
                let pressed = button.arrow_activatable && arrows.iter().any(|arrow| arrow.intersects(bounds));
                update_button(state, button, pos, pressed, false, events);
            }
            _ => {}
        }
    }

    /// `ButtonBlock.use` on an idle trigger: the row says whether this class has a `Use` at all.
    fn press(self, state: StateId, pos: BlockPos, events: &mut Vec<CellEvent>) -> Option<ButtonUseResult> {
        let Trigger::Button(button) = self else { return None };
        update_button(state, button, pos, true, true, events);
        Some(ButtonUseResult::Success)
    }
}

pub(crate) fn sensor_events(
    state: StateId, pos: BlockPos, input: SensorInput<'_>, events: &mut Vec<CellEvent>,
) -> Option<ButtonUseResult> {
    let sensor = state.kind().trigger()?;
    let active = sensor.own_signal() > 0;
    match input {
        SensorInput::Use => {
            // A class with no `Use` answers nothing, active or not (the button's own test).
            if !sensor.row().hand_press {
                return None;
            }
            if active {
                return Some(ButtonUseResult::Consume);
            }
            return sensor.press(state, pos, events);
        }
        SensorInput::Contact { client: false, .. } if !active => {}
        SensorInput::Scheduled { .. } if active => {}
        _ => return None,
    }
    sensor.recheck(state, pos, input, events);
    None
}

/// `ButtonBlock.affectNeighborsAfterRemoval` (`@0-28`).
pub fn button_after_removal(
    btn: ButtonState,
    pos: BlockPos,
    moved_by_piston: bool,
    events: &mut Vec<CellEvent>,
) {
    if !moved_by_piston && btn.own_signal() > 0 {
        notify_attached(pos, btn.connected_direction().opposite(), btn.block_id, events);
    }
}

// ============================================================================
// 4. Tripwire Hook & String (`TripWireBlock`, `TripWireHookBlock`)
// ============================================================================

/// `TripWireHookBlock.WIRE_DIST_MIN`.
pub const TRIPWIRE_DIST_MIN: i32 = 1;
/// `TripWireHookBlock.WIRE_DIST_MAX` (`i < 42` in `updateSource` & `calculateState`, max 40 wires).
pub const TRIPWIRE_DIST_MAX: i32 = 42;
/// `TripWireBlock.RECHECK_PERIOD` / `TripWireHookBlock.RECHECK_PERIOD`.
pub const TRIPWIRE_RECHECK_PERIOD: u32 = 10;

/// `TripWireBlock.SHAPE_ATTACHED` (`Block.column(16, 1, 2.5)`).
pub const TRIPWIRE_SHAPE_ATTACHED: Aabb = Aabb::block_column(16.0, 1.0, 2.5);

/// `TripWireBlock.SHAPE_NOT_ATTACHED` (`Block.column(16, 0, 8)`).
pub const TRIPWIRE_SHAPE_UNATTACHED: Aabb = Aabb::block_column(16.0, 0.0, 8.0);

/// `TripWireHookBlock.getShape` (`boxZ(6, 0, 10, 10, 16)` rotated horizontally).
pub const fn tripwire_hook_shape(facing: Direction) -> Aabb {
    wall_sensor_shape(facing, 0.0, 10.0 / 16.0, 6.0 / 16.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TripwireWireState {
    pub block_id: BlockId,
    pub powered: bool,
    pub attached: bool,
    pub disarmed: bool,
}

impl TripwireWireState {
    #[inline]
    pub const fn shape(self) -> Aabb {
        if self.attached {
            TRIPWIRE_SHAPE_ATTACHED
        } else {
            TRIPWIRE_SHAPE_UNATTACHED
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TripwireHookState {
    pub block_id: BlockId,
    pub facing: Direction,
    pub powered: bool,
    pub attached: bool,
}

impl TripwireHookState {
    /// `TripWireHookBlock`'s row: `15` when powered, from `FACING`.
    pub const fn power(self) -> Power {
        (crate::redstone::binary_signal(self.powered), Some(self.facing))
    }

    /// `TripWireHookBlock.ownSignal` (`@0-22`): `.0` of the row.
    pub const fn own_signal(self) -> u8 { self.power().0 }

    /// `TripWireHookBlock.getDirectSignal` (`@0-34`): 15 only toward `FACING` when `POWERED`.
    pub const fn direct_signal(self, dir: Direction) -> u8 { direct(self.power(), dir) }

    /// The hook's row of the pressed-block generator: its signal, the cell it hangs on
    /// (`FACING.opposite()`), the recheck delay, and the flags every hook write carries.
    fn pulse(self, pos: BlockPos, cell: StateId) -> SensorPulse {
        SensorPulse {
            pos,
            support: self.facing.opposite(),
            state: cell,
            signal: self.own_signal(),
            delay: TRIPWIRE_RECHECK_PERIOD,
            flags: UPDATE_ALL,
        }
    }
}

/// A cell's role on the line a hook owns, with the payload the walkers need.
#[derive(Clone, Copy)]
pub enum LineRole {
    /// Carries the line.
    Wire(TripwireWireState),
    /// Ends the line: the far hook.
    Hook(TripwireHookState),
    /// Anything else: the line stops here.
    Off,
}

/// What a role answers. The hook's write set, in `writeHook` order, is: the recheck tick, the far
/// hook, its neighbour notify, the far feedback, this feedback, this hook, then every wire whose
/// `attached` moved — so `takes_attached` is the last of those, and only a wire takes it.
/// A new cell class that joins a line is one line here plus its payload case, not a new arm at
/// the seven walkers.
#[derive(Clone, Copy)]
pub struct LineRow {
    /// the walk stops here (a hook)
    pub ends: bool,
    /// takes the hook's `attached` write
    pub takes_attached: bool,
}

const LINE_ROWS: [LineRow; 3] = [
    LineRow { ends: false, takes_attached: true },
    LineRow { ends: true, takes_attached: false },
    LineRow { ends: false, takes_attached: false },
];

impl LineRole {
    pub const fn row(self) -> LineRow {
        match self {
            LineRole::Wire(_) => LINE_ROWS[0],
            LineRole::Hook(_) => LINE_ROWS[1],
            LineRole::Off => LINE_ROWS[2],
        }
    }

    pub const fn hook(self) -> Option<TripwireHookState> {
        match self {
            LineRole::Hook(hook) => Some(hook),
            _ => None,
        }
    }

    pub const fn wire(self) -> Option<TripwireWireState> {
        match self {
            LineRole::Wire(wire) => Some(wire),
            _ => None,
        }
    }
}

impl CellState {
    /// The line role. The only place a cell name becomes a walker's behaviour.
    pub const fn line_role(self) -> LineRole {
        match self {
            CellState::TripwireHook(hook) => LineRole::Hook(hook),
            CellState::TripwireWire(wire) => LineRole::Wire(wire),
            _ => LineRole::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TripwireHookFeedback {
    ClickOn,
    ClickOff,
    Attach,
    Detach,
}

/// The line a hook owns, as one walk reads it: the far hook's distance (`0` = none in range, or a
/// hook facing away), whether every cell on the line is a wire, and whether the cell this update is
/// about resolved to a wire — which is what asks for the recheck tick and re-arms the line.
#[derive(Clone, Copy)]
struct TripwireLine {
    far: i32,
    powered: bool,
    attached: bool,
    recheck: bool,
}

impl TripwireLine {
    /// `TripWireHookBlock.calculateState`'s scan, continued from `from`: the cells before it are
    /// already folded in, which is where `update_source`'s own walk to the hook hands over.
    fn walk(
        mut self, world: &impl WorldMut, pos: BlockPos, dir: Direction, from: i32,
        changed_dist: i32, changed: Option<TripwireWireState>,
    ) -> Self {
        for i in from..TRIPWIRE_DIST_MAX {
            let role = world.cell(step_n(dir, pos, i)).kind().line_role();
            if let Some(hook) = role.hook() {
                self.far = if hook.facing == dir.opposite() { i } else { 0 };
                break;
            }
            let wire = role.wire();
            let Some(wire) = (if i == changed_dist { changed.or(wire) } else { wire }) else {
                self.attached = false;
                continue;
            };
            self.powered |= !wire.disarmed && wire.powered;
            if i == changed_dist {
                self.recheck = true;
                self.attached &= !wire.disarmed;
            }
        }
        self.attached &= self.far > TRIPWIRE_DIST_MIN;
        self.powered &= self.attached;
        self
    }
}

fn wire_state(state: StateId, wire: TripwireWireState) -> StateId {
    let base = if state.block() == wire.block_id { state } else { wire.block_id.default_state() };
    base.with_bool("powered", wire.powered).with_bool("attached", wire.attached).with_bool("disarmed", wire.disarmed)
}

/// `TripWireHookBlock.emitState`: the edge of the two bits, `POWERED` before `ATTACHED`.
fn emit_hook_state(
    pos: BlockPos, hook_new: TripwireHookState, hook_old: TripwireHookState,
    events: &mut Vec<CellEvent>,
) {
    let feedback = if hook_new.powered != hook_old.powered {
        if hook_new.powered { TripwireHookFeedback::ClickOn } else { TripwireHookFeedback::ClickOff }
    } else if hook_new.attached != hook_old.attached {
        if hook_new.attached { TripwireHookFeedback::Attach } else { TripwireHookFeedback::Detach }
    } else {
        return;
    };
    events.push(CellEvent::HookFeedback { pos, feedback });
}

fn set_tripwire_state(
    world: &mut impl WorldMut, pos: BlockPos, next: StateId, flags: i32, events: &mut Vec<CellEvent>,
) {
    if world.cell(pos) != next {
        world.set(pos, next);
        events.push(CellEvent::SetBlock { pos, flags, state: next });
    }
}

fn set_wire(
    world: &mut impl WorldMut, pos: BlockPos, wire: TripwireWireState, flags: i32,
    events: &mut Vec<CellEvent>,
) {
    set_tripwire_state(world, pos, wire_state(world.cell(pos), wire), flags, events);
}

/// The hook's write through its row: the signal, then the hook's second bit (`attached`).
fn set_hook(
    world: &mut impl WorldMut, pos: BlockPos, hook: TripwireHookState, events: &mut Vec<CellEvent>,
) {
    let cell = world.cell(pos);
    let row = hook.pulse(pos, if cell.block() == hook.block_id { cell } else { hook.block_id.default_state() });
    let next = row.pressed().with("facing", DIRECTION[hook.facing as usize]).with_bool("attached", hook.attached);
    set_tripwire_state(world, pos, next, row.flags, events);
}

/// `TripWireHookBlock.affectNeighborsAfterRemoval` (`@0-12`).
fn hook_on_removed(
    hook: TripwireHookState, world: &mut impl WorldMut, pos: BlockPos, events: &mut Vec<CellEvent>,
) {
    if hook.attached || hook.powered {
        tripwire_hook_calculate_state(world, pos, hook, true, false, -1, None, events);
    }
    if hook.powered {
        notify_attached(pos, hook.facing.opposite(), hook.block_id, events);
    }
}

/// `TripWireHookBlock.calculateState` (`@0-609`).
#[allow(clippy::too_many_arguments)]
pub fn tripwire_hook_calculate_state(
    world: &mut impl WorldMut, pos: BlockPos, state: TripwireHookState, is_being_destroyed: bool,
    notify_neighbors: bool, changed_dist: i32, changed_wire_state: Option<TripwireWireState>,
    events: &mut Vec<CellEvent>,
) {
    let dir = state.facing;
    if !dir.is_horizontal() {
        return;
    }
    let line = TripwireLine { far: 0, powered: false, attached: !is_being_destroyed, recheck: false }
        .walk(world, pos, dir, 1, changed_dist, changed_wire_state);
    write_hook_line(world, pos, state, line, is_being_destroyed, notify_neighbors, events);
}

/// `calculateState`'s writes, in its order: the recheck tick, the far hook, its feedback, this
/// hook's feedback, this hook, then every wire whose `attached` moved.
fn write_hook_line(
    world: &mut impl WorldMut, pos: BlockPos, state: TripwireHookState, line: TripwireLine,
    is_being_destroyed: bool, notify_neighbors: bool, events: &mut Vec<CellEvent>,
) {
    let dir = state.facing;
    let hook_new = TripwireHookState {
        block_id: state.block_id, facing: dir, powered: line.powered, attached: line.attached,
    };
    if line.recheck {
        events.push(CellEvent::ScheduleTick { pos, block_id: state.block_id, delay: TRIPWIRE_RECHECK_PERIOD });
    }
    if line.far > 0 {
        let far_pos = step_n(dir, pos, line.far);
        set_hook(world, far_pos, TripwireHookState { facing: dir.opposite(), ..hook_new }, events);
        notify_attached(far_pos, dir, state.block_id, events);
        if !matches!(world.cell(pos).kind().line_role(), LineRole::Hook(_)) {
            return hook_on_removed(hook_new, world, pos, events);
        }
        emit_hook_state(far_pos, hook_new, state, events);
    }
    emit_hook_state(pos, hook_new, state, events);
    if !is_being_destroyed {
        set_hook(world, pos, hook_new, events);
        if notify_neighbors {
            notify_attached(pos, dir.opposite(), state.block_id, events);
        }
    }
    if state.attached != hook_new.attached {
        for j in 1..line.far {
            let role = world.cell(step_n(dir, pos, j)).kind().line_role();
            if !role.row().takes_attached {
                continue;
            }
            if let Some(mut wire) = role.wire() {
                wire.attached = hook_new.attached;
                set_wire(world, step_n(dir, pos, j), wire, UPDATE_ALL, events);
            }
        }
    }
}

/// The hook that owns the line through `pos`: the first hook in `dir` facing back, over an unbroken
/// run of wires. `line` takes the signal those wires carry, so the hook's walk starts where this one
/// stopped and no cell of the line is read twice.
fn owning_hook(
    world: &impl WorldMut, pos: BlockPos, dir: Direction, line: &mut TripwireLine,
) -> Option<(BlockPos, TripwireHookState, i32)> {
    for i in 1..TRIPWIRE_DIST_MAX {
        let role = world.cell(step_n(dir, pos, i)).kind().line_role();
        if role.row().ends {
            let Some(hook) = role.hook() else { return None };
            return (hook.facing == dir.opposite()).then_some((step_n(dir, pos, i), hook, i));
        }
        match role.wire() {
            Some(wire) => line.powered |= !wire.disarmed && wire.powered,
            None => return None,
        }
    }
    None
}

/// `TripWireBlock.updateSource` (`@0-136`): walks `SOUTH` and `WEST` rays only, `i < 42`.
pub fn tripwire_update_source(
    world: &mut impl WorldMut, pos: BlockPos, changed_wire_state: TripwireWireState,
    events: &mut Vec<CellEvent>,
) {
    for dir in [Direction::South, Direction::West] {
        let mut line = TripwireLine { far: 0, powered: false, attached: true, recheck: false };
        let Some((hook_pos, hook, at)) = owning_hook(world, pos, dir, &mut line) else { continue };
        let line = line.walk(world, hook_pos, hook.facing, at, at, Some(changed_wire_state));
        write_hook_line(world, hook_pos, hook, line, false, true, events);
    }
}

/// `TripWireBlock.checkPressed`: release leaves a delay-0 echo pending.
fn update_tripwire(
    world: &mut impl WorldMut, pos: BlockPos, mut wire: TripwireWireState, occupied: bool,
    events: &mut Vec<CellEvent>,
) {
    if occupied != wire.powered {
        wire.powered = occupied;
        set_wire(world, pos, wire, UPDATE_ALL, events);
        tripwire_update_source(world, pos, wire, events);
    } else if !occupied {
        return;
    }
    let delay = if occupied { TRIPWIRE_RECHECK_PERIOD } else { 0 };
    events.push(CellEvent::ScheduleTick { pos, block_id: wire.block_id, delay });
}

/// `TripWireBlock.entityInside` (`@0-50`).
pub fn tripwire_entity_inside(
    world: &mut impl WorldMut,
    pos: BlockPos,
    is_client_side: bool,
    entity: TriggerEntity,
    events: &mut Vec<CellEvent>,
) {
    if is_client_side {
        return;
    }
    let Some(wire_st) = world.cell(pos).kind().line_role().wire() else {
        return;
    };
    if wire_st.powered || world.has_scheduled_tick(pos, wire_st.block_id) {
        return;
    }
    update_tripwire(world, pos, wire_st, !entity.is_ignoring_block_triggers, events);
}

/// `TripWireBlock.tick` (`@0-27`) + `TripWireBlock.checkPressed(Level, BlockPos)` (`@0-34`).
pub fn tripwire_tick(
    world: &mut impl WorldMut,
    pos: BlockPos,
    entities: &[TriggerEntity],
    events: &mut Vec<CellEvent>,
) {
    let Some(wire_st) = world.cell(pos).kind().line_role().wire() else {
        return;
    };
    if !wire_st.powered {
        return;
    }
    let shape = wire_st
        .shape()
        .moved(Vec3::block_corner(pos));
    // Spectators count unless they ignore block triggers.
    let occupied = entities.iter().any(|entity| !entity.is_ignoring_block_triggers && entity.bbox.intersects(shape));
    update_tripwire(world, pos, wire_st, occupied, events);
}

/// `TripWireHookBlock.tick` (`@0-10`).
pub fn tripwire_hook_tick(
    world: &mut impl WorldMut,
    pos: BlockPos,
    events: &mut Vec<CellEvent>,
) {
    let Some(hook_st) = world.cell(pos).kind().line_role().hook() else {
        return;
    };
    tripwire_hook_calculate_state(world, pos, hook_st, false, true, -1, None, events);
}

/// `TripWireBlock.playerWillDestroy` (`@0-74`): shears disarm sets `DISARMED=true` with `flags = 260`.
pub fn tripwire_player_will_destroy(
    world: &mut impl WorldMut,
    pos: BlockPos,
    is_client_side: bool,
    main_hand_is_shears: bool,
    events: &mut Vec<CellEvent>,
) {
    if is_client_side || !main_hand_is_shears {
        return;
    }
    let Some(mut wire_st) = world.cell(pos).kind().line_role().wire() else {
        return;
    };
    wire_st.disarmed = true;
    set_wire(world, pos, wire_st, UPDATE_NONE, events);
    events.push(CellEvent::GameEventShear { pos });
}

/// `TripWireBlock.affectNeighborsAfterRemoval` (`@0-25`): phantom `POWERED = true` copy.
pub fn tripwire_after_removal(
    world: &mut impl WorldMut,
    pos: BlockPos,
    old_wire: TripwireWireState,
    moved_by_piston: bool,
    events: &mut Vec<CellEvent>,
) {
    if !moved_by_piston {
        let phantom = TripwireWireState {
            powered: true,
            ..old_wire
        };
        tripwire_update_source(world, pos, phantom, events);
    }
}

/// `TripWireHookBlock.affectNeighborsAfterRemoval` (`@0-12`).
pub fn tripwire_hook_after_removal(
    world: &mut impl WorldMut,
    pos: BlockPos,
    old_hook: TripwireHookState,
    moved_by_piston: bool,
    events: &mut Vec<CellEvent>,
) {
    if !moved_by_piston {
        hook_on_removed(old_hook, world, pos, events);
    }
}

/// The plate's certificate, as a row: a set edited only on a crossing answers exactly as the poll.
///
/// `compute_signal_strength` is the oracle here — it filters every entity, so it cannot be wrong
/// about the rule. The row walks a sequence of edits a tick really makes (a body walks in, a second
/// follows, one flips a flag while standing on it, one leaves, one spawns inside, one despawns) and
/// asserts after **every** step that `PlateOccupancy::signal` equals the poll. That is the whole
/// claim: the count changes only on a crossing or a set change, so the edits are enough.
///
/// Provenance: **ours** — an equality between the law's fast path and the law's own slow path.
/// `world_hooks.tsv` is the Mojang evidence for the *signal formula* (`weighted_or_binary_signal`),
/// The plate's certificate, as a row: a set edited only on a crossing answers exactly as the poll.
///
/// `compute_signal_strength` is the oracle here — it filters every entity, so it cannot be wrong
/// about the rule. The row starts with nobody on the plate, then walks the edits a tick really
/// makes (two bodies step on, a spectator steps on, one flips a flag while standing there, one
/// stops being a mob, one steps off, one spawns inside, one despawns, a section reload) and after
/// **every** step asserts three things: the set's count is the hardcoded number the edit predicts,
/// its signal is that count through the formula, and the poll agrees. The hardcoded count keeps the
/// equality from being vacuous — two empty sets agree for free, and a body at y = 0 misses the
/// quarter-block touch box, so every count would be a free zero.
///
/// Provenance: **ours** — an equality between the law's fast path and the law's own slow path.
/// `world_hooks.tsv` is the Mojang evidence for the *signal formula* (`weighted_or_binary_signal`),
/// not for the occupancy; the two rows answer different questions and neither replaces the other.
#[cfg(test)]
mod plate_occupancy {
    use super::*;

    /// A standing body on the plate's own layer, at a box whose low corner is `x, z`.
    fn at(x: f64, z: f64) -> TriggerEntity {
        TriggerEntity {
            bbox: Aabb::ordered(x, 64.0, z, x + 0.6, 65.8, z + 0.6),
            is_living: true,
            is_spectator: false,
            is_ignoring_block_triggers: false,
        }
    }

    #[test]
    fn occupancy_signal_equals_the_poll_after_every_edit() {
        let pos = [10, 64, 10];
        let heavy = PressurePlateState { block_id: BlockId::of("heavy_weighted_pressure_plate"), kind: PressurePlateKind::Weighted { max_weight: 150 }, signal: 0 };
        let stone = PressurePlateState { block_id: BlockId::of("stone_pressure_plate"), kind: PressurePlateKind::Binary { mobs_only: true }, signal: 0 };

        // Nobody on the plate yet: two bodies nearby, one far off, one spectator nearby. Each plate
        // gets its own copy, because the edits mutate the world as they go.
        let nobody_on_it = || vec![at(13.4, 10.4), at(13.5, 10.6), at(16.5, 10.5), {
            let mut s = at(13.45, 10.45);
            s.is_spectator = true;
            s
        }];

        // (heavy's count, stone's count) after each edit. The two differ only once a body stops
        // being a mob, which is the whole of `mobs_only`.
        let steps: [(&str, i32, i32); 9] = [
            ("nobody on it", 0, 0),
            ("two walked on", 2, 2),
            ("a spectator walked on", 2, 2),
            ("a flag flipped while standing", 1, 1),
            ("no longer a mob", 2, 1),
            ("one walked off", 1, 0),
            ("spawned on the plate", 2, 1),
            ("gone again", 1, 0),
            ("cleared to one", 1, 0),
        ];
        // The edit that runs before each observation, in order; `None` is the untouched start.
        let edits: [Option<fn(&mut PlateOccupancy, &mut Vec<TriggerEntity>)>; 9] = [
            None,
            Some(|occ, e| { e[0].bbox = at(10.4, 10.4).bbox; e[1].bbox = at(10.5, 10.6).bbox; occ.enter(0); occ.enter(1); }),
            Some(|occ, e| { e[3].bbox = at(10.45, 10.45).bbox; occ.enter(3); }),
            Some(|_, e| e[1].is_ignoring_block_triggers = true),
            Some(|_, e| { e[1].is_ignoring_block_triggers = false; e[1].is_living = false; }),
            Some(|occ, e| { occ.leave(0); e[0].bbox = at(13.0, 13.0).bbox; }),
            Some(|occ, e| { e.push(at(10.2, 10.2)); occ.enter(4); }),
            Some(|occ, e| { e[4].bbox = at(0.0, 0.0).bbox; occ.leave(4); }),
            Some(|occ, _| occ.cleared_to([1])),
        ];

        for (plate, heavy_row) in [(heavy, true), (stone, false)] {
            let mut occ = PlateOccupancy::default();
            let mut entities = nobody_on_it();
            for (k, (step, heavy_count, stone_count)) in steps.iter().enumerate() {
                if let Some(edit) = edits[k] {
                    edit(&mut occ, &mut entities);
                }
                let want = if heavy_row { *heavy_count } else { *stone_count };
                assert_eq!(
                    occ.count(plate.kind, pos, &entities),
                    want,
                    "{step}: the set has the wrong number of counted occupants"
                );
                let expected = weighted_or_binary_signal(plate.kind, want);
                assert_eq!(occ.signal(plate.kind, pos, &entities), expected, "{step}: fast path");
                assert_eq!(
                    plate.compute_signal_strength(pos, &entities),
                    expected,
                    "{step}: the poll disagrees with the prediction"
                );
            }
        }
    }

    /// The write path's job, stated as the diff a move already gives it: the one predicate answers
    /// "inside before" and "outside after", so nothing new is needed to drive `enter`/`leave`.
    #[test]
    fn the_crossing_diff_is_the_write_paths_whole_job() {
        let pos = [10, 64, 10];
        let touch = PRESSURE_PLATE_TOUCH_AABB.moved(Vec3::block_corner(pos));
        let before = at(10.4, 10.4);
        let after = at(10.4, 14.4);
        assert!(counts_on_plate(&before, touch, false));
        assert!(!counts_on_plate(&after, touch, false));
        let mut occ = PlateOccupancy::default();
        occ.enter(0);
        assert_eq!(occ.touching(), &[0]);
        occ.leave(0);
        assert!(occ.touching().is_empty());
    }
}

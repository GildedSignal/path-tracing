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

use crate::interact::{AttachFace, BlockHitResult, BlockId, ClipFluidMode, Direction, Power, direct};
use crate::basis::cell::{CellState, StateId, WaterContainer, WorldMut, DIRECTION};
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

fn bucket_source(content: BucketContent) -> StateId {
    match content {
        BucketContent::Water => BlockId::of("water").default_state(),
        BucketContent::Lava => BlockId::of("lava").default_state(),
        BucketContent::Empty => StateId::AIR,
    }
}

/// `BucketPickup.pickupBlock` for liquid blocks and waterlogged blocks.
pub(crate) fn bucket_pickup_block(
    world: &impl WorldMut,
    pos: BlockPos,
    events: &mut Vec<CellEvent>,
) -> Option<(BucketStack, BucketSound)> {
    let cell = world.cell(pos);
    let (content, sound) = match cell.block().name() {
        "water" if cell.get("level") == Some("0") => (BucketContent::Water, BucketSound::PickupWater),
        "lava" if cell.get("level") == Some("0") => (BucketContent::Lava, BucketSound::PickupLava),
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
        if !is_client_side && can_replace && !rules.is_air && !matches!(state.block().name(), "water" | "lava") {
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
/// The read half of a sensor row: which bodies its box counts. `sensors::Sensor` states the rest —
/// the sense's kind, the map, the face, the announcement, the two delays, the flags and the
/// certificate — and `sensors` leaves the geometry to the caller because a box needs a shape in
/// level space and a run needs a direction.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// `Sensitivity.EVERYTHING` (wooden and weighted plates): everything that can stand on a block.
    Presses,
    /// `Sensitivity.MOBS` (stone and polished blackstone plates): the same, living only.
    LivingPresses,
    /// `entityInside` (the tripwire): everything but what ignores block triggers. A spectator counts.
    Triggers,
}

impl Keep {
    fn counts(self, body: &TriggerEntity) -> bool {
        let eligible = !body.is_ignoring_block_triggers;
        match self {
            Self::Presses => eligible && !body.is_spectator,
            Self::LivingPresses => body.is_living && !body.is_spectator && eligible,
            Self::Triggers => eligible,
        }
    }
}

/// The write log of one sensor cell: the row it reads, the cell it acts on, and the field.
///
/// `support` is the announcement *resolved* by the row's caller — `sensors::Support::Below` is
/// `Direction::Down`, `Attached` is the cell the state names — and is `None` for a row that
/// announces by its own rule (the wire's `updateSource`).
struct SensorPulse {
    pos: BlockPos,
    state: StateId,
    row: crate::sensors::Sensor,
    support: Option<Direction>,
    signal: u8,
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

    /// A block whose state is its own signal: write on an edge with the row's flags, announce
    /// through the cell it hangs off, report the row's feedback, hold the row's tick.
    fn emit(self, previous: u8, hand_press: bool, events: &mut Vec<CellEvent>) {
        if self.signal != previous || hand_press {
            let flags = self.row.flags.unwrap_or(0);
            events.push(CellEvent::SetBlock { pos: self.pos, flags, state: self.pressed() });
            if let Some(support) = self.support {
                notify_attached(self.pos, support, self.state.block(), events);
            }
        }
        let activated = self.signal > 0;
        let feedback = CellEvent::SensorFeedback { pos: self.pos, activated };
        let edge = activated != (previous > 0);
        let reports = self.row.feedback == crate::sensors::Feedback::Level;
        if reports && edge && !hand_press {
            events.push(feedback);
        }
        if let (true, Some(delay)) = (activated, self.row.press) {
            events.push(CellEvent::ScheduleTick { pos: self.pos, block_id: self.state.block(), delay });
        }
        if hand_press {
            events.push(feedback);
        }
    }
}

/// `affectNeighborsAfterRemoval` for the cells that report a field: a sensor that was reporting a
/// non-zero field announces its support cell once, unless a piston carried it away.
fn sensor_after_removal(
    pos: BlockPos, signal: u8, support: Direction, block_id: BlockId, moved_by_piston: bool,
    events: &mut Vec<CellEvent>,
) {
    if !moved_by_piston && signal > 0 {
        notify_attached(pos, support, block_id, events);
    }
}

impl PressurePlateState {
    /// The plate's row, from the table: the bound, the hold, the flags and the announcement. Only
    /// the source set is the plate's own, because `sensors` leaves the geometry to the caller.
    const fn row(self) -> crate::sensors::Sensor {
        match self.kind {
            PressurePlateKind::Binary { .. } => crate::sensors::PLATE_STANDARD,
            PressurePlateKind::Weighted { max_weight: 15 } => crate::sensors::PLATE_WEIGHTED_LIGHT,
            PressurePlateKind::Weighted { .. } => crate::sensors::PLATE_WEIGHTED_HEAVY,
        }
    }

    /// The count `BasePressurePlateBlock.getEntityCount` (`@0-24`) takes.
    fn source(self) -> Keep {
        if matches!(self.kind, PressurePlateKind::Binary { mobs_only: true }) {
            Keep::LivingPresses
        } else {
            Keep::Presses
        }
    }

    #[inline]
    pub const fn pressed_time(self) -> u32 {
        crate::sensors::press_of(self.row())
    }

    /// `BasePressurePlateBlock`'s row: `ownSignal` on its one emitting face, `Direction::Up`.
    pub const fn power(self) -> Power {
        (self.signal, Some(Direction::Up))
    }

    /// `BasePressurePlateBlock.ownSignal`: `.0` of the row.
    pub const fn own_signal(self) -> u8 { self.power().0 }

    /// `BasePressurePlateBlock.getDirectSignal` (`@0-15`): `signal` only for `Direction::Up`.
    pub const fn direct_signal(self, dir: Direction) -> u8 { direct(self.power(), dir) }
}

/// `BasePressurePlateBlock.checkPressed`.
fn pressure_plate_check_pressed(
    state: StateId, plate: PressurePlateState, pos: BlockPos, entities: &[TriggerEntity],
    events: &mut Vec<CellEvent>,
) {
    let row = plate.row();
    let touch = PRESSURE_PLATE_TOUCH_AABB.moved(Vec3::block_corner(pos));
    let keep = plate.source();
    let count = entities.iter().filter(|b| keep.counts(b) && b.bbox.intersects(touch)).count() as i32;
    let pulse = SensorPulse { pos, state, row, support: Some(Direction::Down), signal: row.map.of(count) };
    pulse.emit(plate.signal, false, events);
}



/// `BasePressurePlateBlock.affectNeighborsAfterRemoval` (`@0-19`).
pub fn pressure_plate_after_removal(
    plate: PressurePlateState,
    pos: BlockPos,
    moved_by_piston: bool,
    events: &mut Vec<CellEvent>,
) {
    sensor_after_removal(pos, plate.own_signal(), Direction::Down, plate.block_id, moved_by_piston, events);
}

// ============================================================================
// 3. Buttons (`ButtonBlock`, `FaceAttachedHorizontalDirectionalBlock`)
// ============================================================================

/// Stone and polished blackstone buttons (`ticksToStayPressed = 20`).
pub const BUTTON_STAY_STONE: u32 = crate::sensors::press_of(crate::sensors::BUTTON_STONE);
/// All 12 wooden buttons (`ticksToStayPressed = 30`).
pub const BUTTON_STAY_WOOD: u32 = crate::sensors::press_of(crate::sensors::BUTTON_WOOD);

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
    /// The button's row, from the table: the material picks it, and `ticks_to_stay_pressed` is
    /// the material. The flags, the hold and the announcement are the row's.
    const fn row(self) -> crate::sensors::Sensor {
        if self.ticks_to_stay_pressed == crate::sensors::press_of(crate::sensors::BUTTON_WOOD) {
            crate::sensors::BUTTON_WOOD
        } else {
            crate::sensors::BUTTON_STONE
        }
    }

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
    let row = button.row();
    let support = Some(button.connected_direction().opposite());
    let pulse = SensorPulse { pos, state, row, support, signal: row.map.of(pressed as i32) };
    pulse.emit(button.own_signal(), hand_press, events);
}

pub enum SensorInput<'a> {
    Use,
    Contact { bodies: &'a [TriggerEntity], arrows: &'a [Aabb], client: bool },
    Scheduled { bodies: &'a [TriggerEntity], arrows: &'a [Aabb] },
}

pub(crate) fn sensor_events(
    state: StateId, pos: BlockPos, input: SensorInput<'_>, events: &mut Vec<CellEvent>,
) -> Option<ButtonUseResult> {
    let sensor = state.kind();
    let active = match sensor {
        CellState::Button(button) => button.powered,
        CellState::PressurePlate(plate) => plate.signal > 0,
        _ => return None,
    };
    let (bodies, arrows) = match input {
        SensorInput::Use => {
            let CellState::Button(button) = sensor else { return None };
            if active {
                return Some(ButtonUseResult::Consume);
            }
            update_button(state, button, pos, true, true, events);
            return Some(ButtonUseResult::Success);
        }
        SensorInput::Contact { bodies, arrows, client: false } if !active => (bodies, arrows),
        SensorInput::Scheduled { bodies, arrows } if active => (bodies, arrows),
        _ => return None,
    };
    match sensor {
        CellState::PressurePlate(plate) => pressure_plate_check_pressed(state, plate, pos, bodies, events),
        CellState::Button(button) => {
            let bounds = button.shape().moved(Vec3::block_corner(pos));
            let pressed = button.arrow_activatable && arrows.iter().any(|arrow| arrow.intersects(bounds));
            update_button(state, button, pos, pressed, false, events);
        }
        _ => unreachable!(),
    }
    None
}

/// `ButtonBlock.affectNeighborsAfterRemoval` (`@0-28`).
pub fn button_after_removal(
    btn: ButtonState,
    pos: BlockPos,
    moved_by_piston: bool,
    events: &mut Vec<CellEvent>,
) {
    let support = btn.connected_direction().opposite();
    sensor_after_removal(pos, btn.own_signal(), support, btn.block_id, moved_by_piston, events);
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
    /// (`FACING.opposite()`), and the table's hold and flags — `sensors::TRIPWIRE_HOOK`.
    fn pulse(self, pos: BlockPos, cell: StateId) -> SensorPulse {
        SensorPulse {
            pos,
            support: Some(self.facing.opposite()),
            state: cell,
            signal: self.own_signal(),
            row: crate::sensors::TRIPWIRE_HOOK,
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
            let wire = match world.cell(step_n(dir, pos, i)).kind() {
                CellState::TripwireHook(hook) => {
                    self.far = if hook.facing == dir.opposite() { i } else { 0 };
                    break;
                }
                CellState::TripwireWire(wire) => Some(wire),
                _ => None,
            };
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
    let pulse = hook.pulse(pos, if cell.block() == hook.block_id { cell } else { hook.block_id.default_state() });
    let next = pulse.pressed().with("facing", DIRECTION[hook.facing as usize]).with_bool("attached", hook.attached);
    set_tripwire_state(world, pos, next, pulse.row.flags.unwrap_or(0), events);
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
        if !matches!(world.cell(pos).kind(), CellState::TripwireHook(_)) {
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
            if let CellState::TripwireWire(mut wire) = world.cell(step_n(dir, pos, j)).kind() {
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
        match world.cell(step_n(dir, pos, i)).kind() {
            CellState::TripwireHook(hook) => {
                return (hook.facing == dir.opposite()).then_some((step_n(dir, pos, i), hook, i));
            }
            CellState::TripwireWire(wire) => line.powered |= !wire.disarmed && wire.powered,
            _ => return None,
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
    // The wire's row, from the table: the flags it writes with, and the countdown it owes — `press`
    // while it holds, `release` (the delay-0 echo) when it falls.
    let row = crate::sensors::TRIPWIRE_WIRE;
    if occupied != wire.powered {
        wire.powered = occupied;
        set_wire(world, pos, wire, row.flags.unwrap_or(0), events);
        tripwire_update_source(world, pos, wire, events);
    } else if !occupied {
        return;
    }
    if let Some(delay) = crate::sensors::owed(row, occupied) {
        events.push(CellEvent::ScheduleTick { pos, block_id: wire.block_id, delay });
    }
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
    let CellState::TripwireWire(wire_st) = world.cell(pos).kind() else {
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
    let CellState::TripwireWire(wire_st) = world.cell(pos).kind() else {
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
    let CellState::TripwireHook(hook_st) = world.cell(pos).kind() else {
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
    let CellState::TripwireWire(mut wire_st) = world.cell(pos).kind() else {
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

//! Mojang 26.2 world-hook and world-edit laws, each a row of a generator:
//!
//! 1. Bucket place, waterlog, sneak redirect, evaporation and pickup (`BucketItem`, `LiquidBlock`,
//!    `SimpleWaterloggedBlock`): the `cell` generator's write plus `step`'s saturating decrement of
//!    the held stack. Parameters: the fluid's `WaterContainer` column, the replace tags, the
//!    dimension's water-evaporates bit, the game mode's infinite materials.
//! 2. Pressure plate and 3. button, 4. tripwire wire and hook: **one** sensor row each in
//!    `sensors::SENSORS` (map, face, announcement, press, release, flags, feedback), plus the two
//!    columns only a trigger has — whether a hand presses it and what its recheck reads
//!    (`TRIGGER_ROWS`). `SensorPulse` is the one writer those rows drive; a class adds a payload and
//!    picks its row from its decoded column (the plate its weight), never a write.
//! 5. The tripwire line (`TripWireBlock`, `TripWireHookBlock`): the `ray` generator's `1..42` walk
//!    over cells, two walks per update (`SOUTH`/`WEST` in the fixed order), with the hook's two-bit
//!    feedback as its only event beyond a cell write, shears disarm at `flags = 260`, the delay-0
//!    echo, and the phantom-powered removal.
//! 6. Beacon, 7. conduit, 8. bell, 9. command block: four block entities whose whole law is a tier
//!    table, a tick state machine or a clock — no world scan the law does not already hold. The
//!    beacon's pyramid is its four rings (`BEACON_TIERS`), its reach and duration are two formulas
//!    of the level, and its turn is one `% 80`; the bell is four counters and two radii; the
//!    conduit's 42-cell frame is a predicate on an offset, its reach a division of the block count,
//!    and its one server draw the ambient sound's delay; the command block books every tick one
//!    tick ahead and walks its chain in the facing it holds.
//!
//! Block identity is strictly data-driven (`BlockId` and properties, never block-name strings), and
//! so is every pressed-block answer: the numbers live in the rows, the code reads them.

use std::sync::OnceLock;
use crate::interact::{AttachFace, BlockHitResult, BlockId, ClipFluidMode, Direction, Power, direct};
use crate::basis::cell::{StateId, WaterContainer, WorldMut, DIRECTION};
use crate::cell_state::CellState;
use crate::fluid::FlowKind;
use crate::neighbor::update_flags;
use crate::sensors::{self, Map, Sensor, Support};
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

/// `Block.UPDATE_ALL` (`3`): the waterlogged and tripwire writes; the pressed blocks name their
/// own flags in `sensors::SENSORS` (`ButtonBlock` and the tripwire rows write `3`, the plate `2`).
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

/// `ItemUtils.createFilledResult(held, player, filled, limitCreative=true)` (`@0-71`): where the
/// result goes once the use has taken one from the hand — the hand itself, the inventory, or the
/// floor. One branch chooses, and the three placements are its three answers.
pub const fn create_filled_result(
    mut held: BucketStack,
    filled: BucketStack,
    has_infinite_materials: bool,
    inventory_contains_filled: bool,
    inventory_can_add_filled: bool,
) -> FilledResult {
    if has_infinite_materials {
        let added_to_inventory = if inventory_contains_filled { None } else { Some(filled) };
        return FilledResult { hand_stack: held, added_to_inventory, dropped: None };
    }
    held.count = held.count.saturating_sub(1);
    let (hand_stack, added_to_inventory, dropped) = if held.is_empty() {
        (filled, None, None)
    } else if inventory_can_add_filled {
        (held, Some(filled), None)
    } else {
        (held, None, Some(filled))
    };
    FilledResult { hand_stack, added_to_inventory, dropped }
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
    // Both halves of the use end the same way: the stack the hand keeps, and where the result goes.
    let swap = |hand: BucketStack| BucketUseResult::Success(create_filled_result(
        held, hand, has_infinite_materials, inventory_contains_result, inventory_can_add_result,
    ));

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
        return swap(bucket_empty_success_item(held, has_infinite_materials));
    }

    if matches!(held.content, BucketContent::Empty) {
        if let Some((picked, sound)) = bucket_pickup_block(world, pos, events) {
            events.push(CellEvent::PlaySound { pos, sound });
            events.push(CellEvent::GameEvent {
                pos,
                event: BucketGameEvent::FluidPickup,
            });
            return swap(picked);
        }
    }

    BucketUseResult::Fail
}

// ============================================================================
// 2. Pressure plates (`BasePressurePlateBlock`, `PressurePlateBlock`, `WeightedPressurePlateBlock`)
// ============================================================================

/// `BasePressurePlateBlock.getPressedTime`: the plate row's `press` (20 ticks), not a second copy
/// of the number.
pub const PRESSURE_PLATE_PRESSED_TIME_STANDARD: u32 = sensors::press_of(sensors::PLATE_STANDARD);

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

impl PressurePlateKind {
    /// The plate's row in `sensors::SENSORS`: every plate answers `Up`, announces the cell below,
    /// writes with the client flag and rechecks itself on `press`. The two columns a class owns —
    /// the signal `map` and the hold — are the row's, with the state's weight substituted.
    pub const fn row(self) -> Sensor {
        match self {
            Self::Binary { .. } => sensors::PLATE_STANDARD,
            Self::Weighted { max_weight } => Sensor {
                map: Map::Weighted { max: max_weight },
                press: sensors::PLATE_WEIGHTED_LIGHT.press,
                ..sensors::PLATE_STANDARD
            },
        }
    }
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

/// The write a pressed block makes: its own cell, the cell it announces beside itself, and the one
/// tick it owes while the field stands. Every column is the class's row in `sensors::SENSORS`; only
/// the position, the cell and the field are the call's.
struct SensorPulse {
    pos: BlockPos,
    row: Sensor,
    state: StateId,
    field: u8,
    /// The cell the state is attached to, read by the rows that announce `Support::Attached`.
    attached: Direction,
}

impl SensorPulse {
    /// The state the row's field composes: `power` where the block has it, `powered` everywhere
    /// else. The plate, the button and the hook differ in nothing here.
    fn pressed(&self) -> StateId {
        if self.state.get("power").is_some() {
            self.state.with("power", &self.field.to_string())
        } else {
            self.state.with_bool("powered", self.field != 0)
        }
    }

    /// The flags the row's write carries.
    fn flags(&self) -> i32 {
        self.row.flags.expect("a pressed block's row names its write flags")
    }

    /// The cell a row announces beside itself: `Support::Below` is the block under it, and
    /// `Support::Attached` the cell its state names. A row with no support announces nothing.
    fn support(&self) -> Option<Direction> {
        match self.row.support? {
            Support::Below => Some(Direction::Down),
            Support::Attached => Some(self.attached),
        }
    }

    /// The row's write and its two neighbours: the composed state, then `pos` and its support.
    fn write(&self, next: StateId, events: &mut Vec<CellEvent>) {
        events.push(CellEvent::SetBlock { pos: self.pos, flags: self.flags(), state: next });
        if let Some(support) = self.support() {
            notify_attached(self.pos, support, self.state.block(), events);
        }
    }

    /// `Feedback::Level`: write on an edge, one feedback, a recheck while the field stands.
    fn emit(self, previous: u8, hand_press: bool, events: &mut Vec<CellEvent>) {
        if self.field != previous || hand_press {
            self.write(self.pressed(), events);
        }
        let activated = self.field > 0;
        let feedback = CellEvent::SensorFeedback { pos: self.pos, activated };
        if activated != (previous > 0) && !hand_press {
            events.push(feedback);
        }
        if activated {
            events.push(CellEvent::ScheduleTick { pos: self.pos, block_id: self.state.block(), delay: sensors::press_of(self.row) });
        }
        if hand_press {
            events.push(feedback);
        }
    }
}

impl PressurePlateState {
    /// `BasePressurePlateBlock.getPressedTime`, from the plate's row.
    #[inline]
    pub const fn pressed_time(self) -> u32 {
        sensors::press_of(self.kind.row())
    }

    /// `BasePressurePlateBlock`'s row: `ownSignal` on its one emitting face, `Direction::Up`.
    pub const fn power(self) -> Power {
        self.kind.row().power(self.signal, Direction::Up)
    }

    /// `BasePressurePlateBlock.ownSignal`: `.0` of the row.
    pub const fn own_signal(self) -> u8 { self.power().0 }

    /// `BasePressurePlateBlock.getDirectSignal` (`@0-15`): `signal` only for `Direction::Up`.
    pub const fn direct_signal(self, dir: Direction) -> u8 { direct(self.power(), dir) }

    /// `BasePressurePlateBlock.getEntityCount` (`@0-24`) + the signal `Map` of the plate's row.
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

/// The plate's signal: its row's `Map` applied to the count — `Binary` (`> 0 ? 15 : 0`) for the
/// wooden, stone and polished blackstone plates, `Weighted` (`ceil(min(count, max) / max * 15)`) for
/// the light and heavy ones, which is one formula with the weight as its parameter.
#[inline]
pub fn weighted_or_binary_signal(kind: PressurePlateKind, count: i32) -> u8 {
    kind.row().map.of(count)
}

/// `BasePressurePlateBlock.checkPressed`.
fn pressure_plate_check_pressed(
    state: StateId, plate: PressurePlateState, pos: BlockPos, entities: &[TriggerEntity],
    events: &mut Vec<CellEvent>,
) {
    let field = plate.compute_signal_strength(pos, entities);
    Trigger::Plate(plate).pulse(state, pos, field).emit(plate.signal, false, events);
}

/// `BasePressurePlateBlock.affectNeighborsAfterRemoval` (`@0-19`).
pub fn pressure_plate_after_removal(
    plate: PressurePlateState,
    pos: BlockPos,
    moved_by_piston: bool,
    events: &mut Vec<CellEvent>,
) {
    Trigger::Plate(plate).after_removal(pos, moved_by_piston, events);
}

// ============================================================================
// 3. Buttons (`ButtonBlock`, `FaceAttachedHorizontalDirectionalBlock`)
// ============================================================================

/// Stone and polished blackstone buttons (`ticksToStayPressed = 20`), from the stone row.
pub const BUTTON_STAY_STONE: u32 = sensors::press_of(sensors::BUTTON_STONE);
/// All 12 wooden buttons (`ticksToStayPressed = 30`), from the wooden row.
pub const BUTTON_STAY_WOOD: u32 = sensors::press_of(sensors::BUTTON_WOOD);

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

    /// `ButtonBlock`'s row in `sensors::SENSORS`: the stone and wooden classes differ in the hold
    /// alone, and the arrow flag the cell carries is which of the two it is.
    pub const fn sensor(self) -> Sensor {
        if self.arrow_activatable { sensors::BUTTON_WOOD } else { sensors::BUTTON_STONE }
    }

    /// `ButtonBlock`'s row: `15` when powered, from `getConnectedDirection(state)`.
    pub const fn power(self) -> Power {
        self.sensor().power(crate::redstone::binary_signal(self.powered), self.connected_direction())
    }

    /// `ButtonBlock.ownSignal` (`@0-22`): `.0` of the row.
    pub const fn own_signal(self) -> u8 { self.power().0 }

    /// `ButtonBlock.getDirectSignal` (`@0-29`): 15 toward `getConnectedDirection(state)`.
    pub const fn direct_signal(self, dir: Direction) -> u8 {
        self.sensor().direct(crate::redstone::binary_signal(self.powered), self.connected_direction(), dir)
    }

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
    let field = crate::redstone::binary_signal(pressed);
    Trigger::Button(button).pulse(state, pos, field).emit(button.own_signal(), hand_press, events);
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

    /// The class's row in `sensors::SENSORS`, with the state's own column substituted: the plate's
    /// weight and hold, the button's class.
    pub const fn sensor(self) -> Sensor {
        match self {
            Trigger::Plate(plate) => plate.kind.row(),
            Trigger::Button(button) => button.sensor(),
        }
    }

    /// The block the write is sourced from.
    pub const fn block_id(self) -> BlockId {
        match self {
            Trigger::Plate(plate) => plate.block_id,
            Trigger::Button(button) => button.block_id,
        }
    }

    /// The cell the state is attached to: the button's connected cell; a plate lies on the ground,
    /// so its row's `Support::Below` is what it announces.
    pub const fn attached(self) -> Direction {
        match self {
            Trigger::Plate(_) => Direction::Down,
            Trigger::Button(button) => button.connected_direction().opposite(),
        }
    }

    /// The write the class makes at `pos` for `field`.
    fn pulse(self, state: StateId, pos: BlockPos, field: u8) -> SensorPulse {
        SensorPulse { pos, row: self.sensor(), state, field, attached: self.attached() }
    }

    /// The signal it is already emitting: the plate's `signal`, the button's `powered`.
    pub const fn own_signal(self) -> u8 {
        match self {
            Trigger::Plate(plate) => plate.own_signal(),
            Trigger::Button(button) => button.own_signal(),
        }
    }

    /// `affectNeighborsAfterRemoval`: a field that stood announces its support as it goes; a cell
    /// a piston moved announced already.
    fn after_removal(self, pos: BlockPos, moved_by_piston: bool, events: &mut Vec<CellEvent>) {
        if !moved_by_piston && self.own_signal() > 0 {
            notify_attached(pos, self.attached(), self.block_id(), events);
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
    Trigger::Button(btn).after_removal(pos, moved_by_piston, events);
}

// ============================================================================
// 4. Tripwire Hook & String (`TripWireBlock`, `TripWireHookBlock`)
// ============================================================================

/// `TripWireHookBlock.WIRE_DIST_MIN`.
pub const TRIPWIRE_DIST_MIN: i32 = 1;
/// `TripWireHookBlock.WIRE_DIST_MAX` (`i < 42` in `updateSource` & `calculateState`, max 40 wires).
pub const TRIPWIRE_DIST_MAX: i32 = 42;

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
    /// `TripWireBlock`'s row in `sensors::SENSORS`: a body in its own shape, every face, and the
    /// delay-0 echo a release leaves pending.
    pub const fn sensor(self) -> Sensor { sensors::TRIPWIRE_WIRE }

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
    /// The hook's row in `sensors::SENSORS`: the run of cells it reads, its face, the cell it
    /// hangs on, and the recheck every hook write carries.
    pub const fn sensor(self) -> Sensor { sensors::TRIPWIRE_HOOK }

    /// `TripWireHookBlock`'s row: `15` when powered, from `FACING`.
    pub const fn power(self) -> Power {
        self.sensor().power(crate::redstone::binary_signal(self.powered), self.facing)
    }

    /// `TripWireHookBlock.ownSignal` (`@0-22`): `.0` of the row.
    pub const fn own_signal(self) -> u8 { self.power().0 }

    /// `TripWireHookBlock.getDirectSignal` (`@0-34`): 15 only toward `FACING` when `POWERED`.
    pub const fn direct_signal(self, dir: Direction) -> u8 {
        self.sensor().direct(crate::redstone::binary_signal(self.powered), self.facing, dir)
    }

    /// The cell the hook hangs on, which its row's `Support::Attached` announces.
    fn support(self) -> Direction { self.facing.opposite() }

    fn pulse(self, pos: BlockPos, cell: StateId) -> SensorPulse {
        SensorPulse { pos, row: self.sensor(), state: cell, field: self.own_signal(), attached: self.support() }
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

/// The wire a rule is about, or `None` for a cell that is not one: the one decode every entry point
/// does before its own rule runs.
fn wire_at(world: &impl WorldMut, pos: BlockPos) -> Option<TripwireWireState> {
    match world.cell(pos).kind() {
        CellState::TripwireWire(wire) => Some(wire),
        _ => None,
    }
}

/// The cell a write composes its bits onto: the state itself when it is already the block, else that
/// block's default. Both a wire and a hook are written through it.
fn base_state(cell: StateId, block_id: BlockId) -> StateId {
    if cell.block() == block_id { cell } else { block_id.default_state() }
}

fn wire_state(state: StateId, wire: TripwireWireState) -> StateId {
    base_state(state, wire.block_id)
        .with_bool("powered", wire.powered).with_bool("attached", wire.attached).with_bool("disarmed", wire.disarmed)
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
    let row = hook.pulse(pos, base_state(cell, hook.block_id));
    let next = row.pressed().with("facing", DIRECTION[hook.facing as usize]).with_bool("attached", hook.attached);
    set_tripwire_state(world, pos, next, row.flags(), events);
}

/// `TripWireHookBlock.affectNeighborsAfterRemoval` (`@0-12`).
fn hook_on_removed(
    hook: TripwireHookState, world: &mut impl WorldMut, pos: BlockPos, events: &mut Vec<CellEvent>,
) {
    if hook.attached || hook.powered {
        tripwire_hook_calculate_state(world, pos, hook, true, false, -1, None, events);
    }
    if hook.powered {
        notify_attached(pos, hook.support(), hook.block_id, events);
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
        events.push(CellEvent::ScheduleTick { pos, block_id: state.block_id, delay: sensors::press_of(state.sensor()) });
    }
    if line.far > 0 {
        let far_pos = step_n(dir, pos, line.far);
        let far = TripwireHookState { facing: dir.opposite(), ..hook_new };
        set_hook(world, far_pos, far, events);
        notify_attached(far_pos, far.support(), state.block_id, events);
        if !matches!(world.cell(pos).kind(), CellState::TripwireHook(_)) {
            return hook_on_removed(hook_new, world, pos, events);
        }
        emit_hook_state(far_pos, hook_new, state, events);
    }
    emit_hook_state(pos, hook_new, state, events);
    if !is_being_destroyed {
        set_hook(world, pos, hook_new, events);
        if notify_neighbors {
            notify_attached(pos, hook_new.support(), state.block_id, events);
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
    if occupied != wire.powered {
        wire.powered = occupied;
        set_wire(world, pos, wire, UPDATE_ALL, events);
        tripwire_update_source(world, pos, wire, events);
    } else if !occupied {
        return;
    }
    let delay = wire.sensor().owed(occupied).expect("the wire's row owes a press and a release");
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
    let Some(wire_st) = wire_at(world, pos) else {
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
    let Some(wire_st) = wire_at(world, pos) else {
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
    let Some(mut wire_st) = wire_at(world, pos) else {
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

// ============================================================================
// 6. Beacon: the pyramid's tier, and one turn every eighty ticks
// ============================================================================

/// `BeaconBlockEntity.MAX_LEVELS`: the four rings a pyramid holds.
pub const BEACON_MAX_LEVELS: i32 = 4;
/// `BeaconBlockEntity.LEVELS_NEEDED_FOR_SECONDARY`: only the full pyramid takes a second power.
pub const BEACON_LEVELS_NEEDED_FOR_SECONDARY: i32 = 4;
/// `BeaconBlockEntity.BLOCKS_CHECK_PER_TICK`: the beam's cursor walks ten cells a tick.
pub const BEACON_BLOCKS_CHECK_PER_TICK: i32 = 10;
/// `BeaconBlockEntity.tick@366-376`: `gameTime % 80 == 0` is the beacon's one turn.
pub const BEACON_TURN_TICKS: u64 = 80;

/// `BEACON_EFFECTS`' six powers. A power's tier is the pyramid level that unlocks it
/// (`getRequiredLevelsFor@0-56`), so the table below is the whole of which effect at which level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeaconPower {
    Speed,
    Haste,
    Resistance,
    JumpBoost,
    Strength,
    Regeneration,
}

/// `BeaconBlockEntity.BEACON_EFFECTS` (`<clinit>@0-33`), one row per pyramid level. `VALID_EFFECTS`
/// (`<clinit>@36-65`) is this table flattened, so the menu cannot offer a power before its tier.
pub const BEACON_TIERS: [&[BeaconPower]; 4] = [
    &[BeaconPower::Speed, BeaconPower::Haste],
    &[BeaconPower::Resistance, BeaconPower::JumpBoost],
    &[BeaconPower::Strength],
    &[BeaconPower::Regeneration],
];

/// `BeaconBlockEntity.getRequiredLevelsFor` (`@0-56`): the tier a power sits in, plus one;
/// `Integer.MAX_VALUE` for a power in no tier, and zero for no power at all.
pub fn beacon_required_levels(power: Option<BeaconPower>) -> i32 {
    let Some(power) = power else { return 0 };
    for (tier, row) in BEACON_TIERS.iter().enumerate() {
        if row.contains(&power) {
            return tier as i32 + 1;
        }
    }
    i32::MAX
}

/// `BeaconBlockEntity.validateEffects` (`@0-66`): what the menu refuses — a secondary below the
/// full pyramid, a power above the pyramid, `Regeneration` as the primary, and a secondary that
/// repeats the primary. `applyEffects` reads the pair itself, so this is the menu's rule and not the
/// block's: a duplicate written through NBT still lands (see `beacon_doses`).
pub fn beacon_validate_effects(primary: Option<BeaconPower>, secondary: Option<BeaconPower>, levels: i32) -> bool {
    if secondary.is_some() && levels < BEACON_LEVELS_NEEDED_FOR_SECONDARY {
        return false;
    }
    let first = beacon_required_levels(primary);
    let second = beacon_required_levels(secondary);
    if first > levels || second > levels {
        return false;
    }
    if first >= BEACON_LEVELS_NEEDED_FOR_SECONDARY {
        return false;
    }
    if second != 0 && second < BEACON_LEVELS_NEEDED_FOR_SECONDARY && primary == secondary {
        return false;
    }
    true
}

/// `applyEffects@12-19`: `levels * 10 + 10` blocks of reach — 20 at one ring, 50 at four.
pub fn beacon_range(levels: i32) -> f64 {
    (levels * 10 + 10) as f64
}

/// `applyEffects@42-51`: `(9 + levels * 2) * 20` ticks — 220 at one ring, 340 at four.
pub fn beacon_duration(levels: i32) -> i32 {
    (9 + levels * 2) * 20
}

/// One effect instance `applyEffects` lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BeaconDose {
    pub power: BeaconPower,
    pub duration: i32,
    pub amplifier: i32,
}

/// `applyEffects` (`@0-216`): the two doses a turn lands on every player in the box. The amplifier
/// is one only at the full pyramid whose two slots hold the same power — the jar compares the pair
/// with `Objects.equals`, so a duplicate stored through NBT doubles the primary even though the menu
/// refuses that pair (`validateEffects@42-64`). The secondary lands at amplifier zero, only at the
/// full pyramid, and only when it is not the primary; a secondary stored below four lands nothing.
pub fn beacon_doses(levels: i32, primary: Option<BeaconPower>, secondary: Option<BeaconPower>) -> [Option<BeaconDose>; 2] {
    let Some(primary) = primary else { return [None, None] };
    let duration = beacon_duration(levels);
    let full = levels >= BEACON_LEVELS_NEEDED_FOR_SECONDARY;
    let amplifier = if full && secondary == Some(primary) { 1 } else { 0 };
    let second = match secondary {
        Some(power) if full && power != primary => Some(BeaconDose { power, duration, amplifier: 0 }),
        _ => None,
    };
    [Some(BeaconDose { power: primary, duration, amplifier }), second]
}

/// `applyEffects@53-76` and `ConduitBlockEntity.applyEffects@56-81`: one box for both — the block's
/// own cube, inflated by the reach, then extended upward by the world's height
/// (`expandTowards(0, level.getHeight(), 0)`), which is why neither effect stops at the build limit
/// but both stop at the box's sides.
pub fn block_reach_box(pos: BlockPos, range: f64, height: i32) -> Aabb {
    let [x, y, z] = pos;
    let (x, y, z) = (x as f64, y as f64, z as f64);
    Aabb::new(x - range, y - range, z - range, x + 1.0 + range, y + 1.0 + range, z + 1.0 + range)
        .expand(Vec3::new(0.0, height as f64, 0.0))
}

/// `BeaconBlockEntity.updateBase` (`@0-129`): the pyramid's level. Layer `i` stands while `y - i`
/// is inside the world and every cell of its `(2i+1)²` layer is a `#beacon_base_blocks` block; the
/// first layer that fails stops the count, so a hole in the first ring costs every level above it.
/// `layer_full` is the world's answer for one layer — the law holds the count, not the tag.
pub fn beacon_base_levels(min_y: i32, y: i32, mut layer_full: impl FnMut(i32) -> bool) -> i32 {
    let mut levels = 0;
    for ring in 1..=BEACON_MAX_LEVELS {
        if y - ring < min_y || !layer_full(ring) {
            break;
        }
        levels = ring;
    }
    levels
}

/// Where the beam's cursor starts (`tick@18-70`): a scan restarts at the beacon's own cell when
/// `lastCheckY` is below it, and resumes one cell above `lastCheckY` otherwise. The restart leaves
/// `lastCheckY = y - 1`, below the beacon, which is what asks the next tick to scan again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BeaconScan {
    pub from: i32,
    pub last_check_y: i32,
    pub restart: bool,
}

/// `BeaconBlockEntity.tick@18-70`.
pub fn beacon_scan_start(last_check_y: i32, y: i32) -> BeaconScan {
    if last_check_y < y {
        BeaconScan { from: y, last_check_y: y - 1, restart: true }
    } else {
        BeaconScan { from: last_check_y + 1, last_check_y, restart: false }
    }
}

/// `BeaconBlockEntity.tick@127-141`: the cells this tick reads — the ten-cell budget, cut by the
/// surface. A scan therefore commits `ceil(cells / 10)` ticks after it starts.
pub fn beacon_scan_cells(cursor_y: i32, top: i32) -> i32 {
    (top - cursor_y + 1).clamp(0, BEACON_BLOCKS_CHECK_PER_TICK)
}

/// `BeaconBeamOwner.Section` (`<init>@0-14`, `increaseHeight@0-10`): a colour and the cells it spans.
/// A section starts at height one, so the heights count the cells the scan accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BeamSection {
    pub color: u32,
    pub height: i32,
}

/// `ARGB.average` (`@0-47`): the four channels halved one at a time, then recombined — integer
/// division, so white over black is `#7f7f7f` and not `#808080`.
pub fn argb_average(a: u32, b: u32) -> u32 {
    let half = |shift: u32| (((a >> shift) & 0xff) + ((b >> shift) & 0xff)) / 2;
    half(24) << 24 | half(16) << 16 | half(8) << 8 | half(0)
}

/// One cell of the beam's scan, as `BeaconBlockEntity.tick@147-334` tests it. `Clear` is the jar's
/// second test — `getLightDampening() < 15 || is(Blocks.BEDROCK)` (`@290-310`), a cell that lets the
/// last section grow without naming a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeamCell {
    /// `block instanceof BeaconBeamBlock` (`@162-167`): the `getTextureDiffuseColor` it names.
    Beam(u32),
    /// It does not damp the light, or it is bedrock.
    Clear,
    /// Anything else: the scan clears its list, sets `lastCheckY` to the surface and stops.
    Blocked,
}

/// `BeaconBlockEntity.tick@147-357`, one cell: `false` when the scan stops here. The jar reads the
/// list's **size** before the last section (`size() <= 1`, `@189-199`), so the first two beam cells
/// are two sections even when they share a colour and only from the third does a matching colour grow
/// the last one; a different colour pushes the average of the two (`@251-276`). A non-beam cell with
/// no section yet stops the scan exactly as a solid one does (`@285-334`), so the list the commit
/// keeps is non-empty only when the first cell the scan read was a beam — the beacon's own cell, on a
/// restart, is one.
pub fn beacon_beam_cell(sections: &mut Vec<BeamSection>, cell: BeamCell) -> bool {
    match cell {
        BeamCell::Beam(color) => {
            let last = sections.last().copied();
            if sections.len() <= 1 {
                sections.push(BeamSection { color, height: 1 });
            } else if let Some(section) = last {
                if section.color == color {
                    if let Some(grown) = sections.last_mut() {
                        grown.height += 1;
                    }
                } else {
                    sections.push(BeamSection { color: argb_average(section.color, color), height: 1 });
                }
            }
            true
        }
        BeamCell::Clear => match sections.last_mut() {
            Some(section) => {
                section.height += 1;
                true
            }
            None => false,
        },
        BeamCell::Blocked => {
            sections.clear();
            false
        }
    }
}

/// What one beacon turn does (`tick@360-449`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BeaconTurn {
    /// `@379-402`: the pyramid is re-read only once a beam list has been committed, and the jar
    /// reads `!beamSections.isEmpty()` there (`@388` jumps over the read when the list is empty).
    pub rereads_base: bool,
    /// `@405-446`: the effects and `BEACON_AMBIENT` land only while a beam list is committed and
    /// the level read before this turn is above zero.
    pub lands_effects: bool,
}

/// The turn: `gameTime % 80 == 0`, gated twice on the committed beam list. The list is a client
/// render list the server fills too, and `BeaconBlock implements BeaconBeamBlock`, so a scan that
/// starts at the beacon already holds one section: `beam_committed` is false only while the first
/// scan runs, and the gate is then "the pyramid was read at least once".
///
/// `levels` is the field after the re-read — `@405` loads what `@402` stored — so a pyramid that
/// rises on a turn lands its effects on that same turn, and the caller that does not re-read passes
/// the level it holds. The edge the commit plays is the other reading: the level the tick began with
/// (`@360-364`), which is what `beacon_commit` takes apart.
pub fn beacon_turn(game_time: u64, beam_committed: bool, levels: i32) -> BeaconTurn {
    let turn = game_time % BEACON_TURN_TICKS == 0;
    BeaconTurn {
        rereads_base: turn && beam_committed,
        lands_effects: turn && beam_committed && levels > 0,
    }
}

/// What a finished scan owes (`tick@449-634`): `lastCheckY >= top` commits the scanned list over the
/// committed one and drops the cursor back to `minY - 1`, and the level's edge plays one sound — the
/// activation also fires `CONSTRUCT_BEACON` at the players in `beacon_construct_box`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BeaconCommit {
    /// `@449-467`: the scan reached the surface, so this tick ends one.
    pub commits: bool,
    /// `@509-616`: `!was && is`: not active before, active now.
    pub activates: bool,
    /// `@619-634`: `was && !is`.
    pub deactivates: bool,
}

/// `BeaconBlockEntity.tick@449-634`: the commit and its edge. `before` is the level the tick read at
/// its start, `after` the level this turn's re-read left; only the server writes the sound, the
/// client's tick plays its own straight from the state.
pub fn beacon_commit(last_check_y: i32, top: i32, levels_before: i32, levels_after: i32, client_side: bool) -> BeaconCommit {
    let commits = last_check_y >= top;
    let server = commits && !client_side;
    BeaconCommit {
        commits,
        activates: server && levels_before <= 0 && levels_after > 0,
        deactivates: server && levels_before > 0 && levels_after <= 0,
    }
}

/// `tick@530-566`: the box the activation triggers `CONSTRUCT_BEACON` in — `AABB(pos, pos.below(4))`
/// inflated by ten across and five up, so it reaches `y - 9` to `y + 5` around the beacon's cell.
pub fn beacon_construct_box(pos: BlockPos) -> Aabb {
    let [x, y, z] = pos;
    let (x, y, z) = (x as f64, y as f64, z as f64);
    Aabb::ordered(x - 10.0, y - 9.0, z - 10.0, x + 10.0, y + 5.0, z + 10.0)
}

// ============================================================================
// 7. Conduit: the 42-cell frame, and the two clocks that read it
// ============================================================================

/// `ConduitBlockEntity.MIN_ACTIVE_SIZE`: the frame blocks that make the conduit active.
pub const CONDUIT_MIN_ACTIVE_SIZE: usize = 16;
/// `ConduitBlockEntity.MIN_KILL_SIZE`: the frame size that hunts — the whole 42-cell frame.
pub const CONDUIT_MIN_KILL_SIZE: usize = 42;
/// `ConduitBlockEntity.KILL_RANGE`: the hunting reach, from the conduit's own cell.
pub const CONDUIT_KILL_RANGE: f64 = 8.0;
/// `ConduitBlockEntity.BLOCK_REFRESH_RATE`: the frame is re-read on `gameTime % 40 == 0`
/// (`serverTick@22-30`; the constant is `2` seconds).
pub const CONDUIT_REFRESH_TICKS: u64 = 40;
/// `ConduitBlockEntity.EFFECT_DURATION`: 13 seconds. The tick writes the number out as `260`
/// (`applyEffects@167`), so the constant and the effect are one fact in two places.
pub const CONDUIT_EFFECT_SECONDS: i32 = 13;
/// The ticks the conduit power effect carries: `EFFECT_DURATION * 20`.
pub const CONDUIT_POWER_TICKS: i32 = CONDUIT_EFFECT_SECONDS * 20;
/// `serverTick@138-146`: an active conduit's ambient sound every `gameTime % 80 == 0`.
pub const CONDUIT_AMBIENT_TICKS: u64 = 80;
/// `serverTick@173-193`: the short ambient sound lands `60` ticks after the last one, plus a draw.
pub const CONDUIT_AMBIENT_GAP: u64 = 60;
/// The draw's bound: `random.nextInt(40)`. The conduit's only server RNG.
pub const CONDUIT_AMBIENT_JITTER: u32 = 40;

/// `ConduitBlockEntity.updateShape@99-258`: the cells of the 5×5×5 shell that sit on an axial plane
/// (`x`, `y` or `z` zero) and reach ±2 on another axis — 42 cells, the `MIN_KILL_SIZE`. The inner
/// 3×3×3 is skipped (the twenty-seven cells the water test owns), and the three planes are one
/// condition rather than three passes, so a cell on two planes at once is still one entry: the list
/// the jar counts is the cells' count.
pub fn conduit_is_frame([x, y, z]: BlockPos) -> bool {
    let (ax, ay, az) = (x.abs(), y.abs(), z.abs());
    if ax <= 1 && ay <= 1 && az <= 1 {
        return false;
    }
    (x == 0 && (ay == 2 || az == 2)) || (y == 0 && (ax == 2 || az == 2)) || (z == 0 && (ax == 2 || ay == 2))
}

/// `updateShape@279-295`: the conduit is active once the frame holds `MIN_ACTIVE_SIZE` blocks.
pub fn conduit_active(size: usize) -> bool {
    size >= CONDUIT_MIN_ACTIVE_SIZE
}

/// `updateHunting@0-20`: it hunts (and so attacks) once the frame holds all `MIN_KILL_SIZE`.
pub fn conduit_hunting(size: usize) -> bool {
    size >= CONDUIT_MIN_KILL_SIZE
}

/// `applyEffects@1-14`: `size / 7 * 16` — integer division, so 16..20 blocks reach 32, 21..27 reach
/// 48, and the full frame reaches 96.
pub fn conduit_effect_range(size: usize) -> i32 {
    (size / 7 * 16) as i32
}

/// `ConduitBlockEntity.updateShape` (`@0-295`): the frame's count. The twenty-seven cells inside the
/// shell are read first (`isWaterAt`, `@8-71`) and one dry cell answers `false` before a frame cell is
/// looked at — a frame of nothing. Then the 42 shell cells are counted, one entry per `VALID_BLOCKS`
/// match (`@190-258`): a state names one block, so the entries are the matching cells, at most 42.
pub fn conduit_frame_size(all_flooded: bool, frame_blocks: usize) -> usize {
    if all_flooded {
        frame_blocks
    } else {
        0
    }
}

/// `applyEffects@135-155`: the last gate before the power lands — `pos.closerThan(player.blockPosition(),
/// range)` (`@135-147`) and `isInWaterOrRain` (`@150-155`). `closerThan` compares the squared
/// integer distance as a double against `range * range`, strictly, so the corner of the reach is out.
pub fn conduit_powers_player(range: i32, distance_sqr: f64, in_water_or_rain: bool) -> bool {
    in_water_or_rain && distance_sqr < (range as f64) * (range as f64)
}

/// `updateAndAttackTarget@54-70`: the blow is `4.0F` of `damageSources().magic()` — no armor term
/// enters the call, the hurt chain reads it.
pub const CONDUIT_ATTACK_DAMAGE: f32 = 4.0;

/// What one hunting turn owes (`updateAndAttackTarget@0-97`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConduitStrike {
    /// `@26-70`: `CONDUIT_ATTACK_TARGET` at the body, then `hurtServer(..., magic(), 4.0F)`.
    pub damage: f32,
    /// `@71-94`: the reference moved, so `sendBlockUpdated(pos, state, state, 2)` tells the clients.
    pub announces: bool,
}

/// `updateAndAttackTarget` (`@0-97`): `before` and `after` are the reference's body as
/// `EntityReference.equals` reads it — the id, `None` for no reference. The reference moves on a fresh
/// pick, on a body that died or left the eight-block cube (`updateDestroyTarget@23-52`), and on a
/// frame that stopped hunting, which answers `null` before it reads anything (`@0-5`).
pub fn conduit_strike(before: Option<u32>, after: Option<u32>) -> ConduitStrike {
    ConduitStrike {
        damage: if after.is_some() { CONDUIT_ATTACK_DAMAGE } else { 0.0 },
        announces: before != after,
    }
}

/// `selectNewTarget@0-42` and its predicate (`lambda$selectNewTarget$0@0-19`): the body a hunting
/// conduit may take is a `monster/Enemy` standing in water or rain, and the one it takes is
/// `Util.getRandom` over them — one draw on the level's random, only when the list is not empty.
pub fn conduit_huntable(enemy: bool, in_water_or_rain: bool) -> bool {
    enemy && in_water_or_rain
}

/// The conduit's clocks (`serverTick@0-210`): the frame on `gameTime % 40 == 0`, the ambient sound
/// on `gameTime % 80 == 0` while active, and the short sound whenever the game has passed
/// `next_ambient` — which is the one draw, re-arming through `conduit_next_ambient`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConduitTurn {
    pub rereads_frame: bool,
    pub ambient: bool,
    pub short_ambient: bool,
}

/// `ConduitBlockEntity.serverTick@0-210`.
pub fn conduit_turn(game_time: u64, active: bool, next_ambient: u64) -> ConduitTurn {
    ConduitTurn {
        rereads_frame: game_time % CONDUIT_REFRESH_TICKS == 0,
        ambient: active && game_time % CONDUIT_AMBIENT_TICKS == 0,
        short_ambient: active && game_time > next_ambient,
    }
}

/// `serverTick@173-193`: `gameTime + 60 + random.nextInt(40)`. `draw` is that draw's value.
pub fn conduit_next_ambient(game_time: u64, draw: u32) -> u64 {
    game_time + CONDUIT_AMBIENT_GAP + draw as u64
}

/// `updateDestroyTarget@0-54`: the hunted body is kept while it is alive and its square distance is
/// under `KILL_RANGE²` (`BlockPos.closerThan` is strict); a hunting conduit with no reference picks
/// one with `Util.getRandom` (the draw `selectNewTarget@28-36` takes).
pub fn conduit_keeps_target(hunting: bool, present: bool, alive: bool, distance_sqr: f64) -> bool {
    hunting && present && alive && distance_sqr < CONDUIT_KILL_RANGE * CONDUIT_KILL_RANGE
}

// ============================================================================
// 8. Bell: a fifty-tick ring, and the forty-tick resonation it can carry
// ============================================================================

/// `BellBlockEntity.DURATION`: the ring's fifty ticks.
pub const BELL_RING_TICKS: u32 = 50;
/// `BellBlockEntity.GLOW_DURATION`: the ticks the server's end action glows a raider.
pub const BELL_GLOW_TICKS: i32 = 60;
/// `BellBlockEntity.MIN_TICKS_BETWEEN_SEARCHES`: the nearby list's sixty-tick life.
pub const BELL_SEARCH_TICKS: u64 = 60;
/// `BellBlockEntity.MAX_RESONATION_TICKS`: the resonation's forty ticks before the action runs.
pub const BELL_RESONATION_TICKS: u32 = 40;
/// `BellBlockEntity.TICKS_BEFORE_RESONATION`: five ticks of ring before a raider can resonate it.
pub const BELL_TICKS_BEFORE_RESONATION: u32 = 5;
/// `BellBlockEntity.SEARCH_RADIUS`.
pub const BELL_SEARCH_RADIUS: f64 = 48.0;
/// `BellBlockEntity.HEAR_BELL_RADIUS`: what a brain remembers as `HEARD_BELL_TIME`.
pub const BELL_HEAR_RADIUS: f64 = 32.0;
/// `BellBlockEntity.HIGHLIGHT_RAIDERS_RADIUS`: what the end action glows.
pub const BELL_GLOW_RADIUS: f64 = 48.0;

/// The bell's four ticking fields. `clickDirection` is the write's, not the tick's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BellState {
    pub shaking: bool,
    pub ticks: u32,
    pub resonating: bool,
    pub resonation_ticks: u32,
}

/// What the bell's tick asks for, beyond the state it leaves: the resonation's start sound, and its
/// end action — the client shows particles, the server glows the raiders for `GLOW_DURATION`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BellRing {
    Nothing,
    Resonate,
    EndAction,
}

/// `BellBlockEntity.tick` (`@0-128`), the same row on both sides. The order is the jar's: the ring
/// is stepped and reset first, so the tick that ends a fifty-tick ring cannot also resonate it.
pub fn bell_tick(state: BellState, raiders_nearby: bool) -> (BellState, BellRing) {
    let mut state = state;
    let mut ring = BellRing::Nothing;
    if state.shaking {
        state.ticks += 1;
    }
    if state.ticks >= BELL_RING_TICKS {
        state.shaking = false;
        state.ticks = 0;
    }
    if state.ticks >= BELL_TICKS_BEFORE_RESONATION && state.resonation_ticks == 0 && raiders_nearby {
        state.resonating = true;
        ring = BellRing::Resonate;
    }
    if state.resonating {
        if state.resonation_ticks < BELL_RESONATION_TICKS {
            state.resonation_ticks += 1;
        } else {
            state.resonating = false;
            ring = BellRing::EndAction;
        }
    }
    (state, ring)
}

/// `BellBlockEntity.onHit` (`@5-47`): a hit takes the direction and either rewinds a ring already
/// running or starts one. The two branches differ only while `ticks` is non-zero with `shaking`
/// false, which the tick above never leaves.
pub fn bell_hit(state: BellState) -> BellState {
    BellState {
        shaking: true,
        ticks: if state.shaking { 0 } else { state.ticks },
        ..state
    }
}

/// `BellBlockEntity.triggerEvent` (`@0-33`), the server's block event 1: `updateEntities` is called
/// (which rebuilds the nearby list when `bell_search_due` says so), the resonation is rewound, and
/// the ring restarts. `resonating` is not cleared — the jar leaves a resonation running into the new
/// ring.
pub fn bell_ring_event(state: BellState) -> BellState {
    BellState { shaking: true, ticks: 0, resonation_ticks: 0, ..state }
}

/// `BellBlockEntity.updateEntities@5-30`: the nearby list is rebuilt when the game has passed
/// `lastRing + 60`, or when there is no list yet.
pub fn bell_search_due(game_time: u64, last_ring: u64, has_list: bool) -> bool {
    game_time > last_ring + BELL_SEARCH_TICKS || !has_list
}

// ============================================================================
// 9. Command block: every tick booked one tick ahead, and the chain it walks
// ============================================================================

/// The delay every command-block tick is booked at: `Level.scheduleTick(pos, block, 1)`
/// (`CommandBlock.setPoweredAndUpdate@48-55`, `tick@124-131`, `CommandBlockEntity.scheduleTick@20-30`).
pub const COMMAND_BLOCK_DELAY: i32 = 1;
/// `GameRules.MAX_COMMAND_SEQUENCE_LENGTH`'s default: the chain's budget. It is a game rule
/// (`CommandBlock.executeChain@5-25`, `@184-207`), not a constant of the block.
pub const COMMAND_SEQUENCE_LENGTH: i32 = 65536;

/// `CommandBlockEntity.getMode` (`@0-50`): which of the three blocks a state is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandMode {
    /// `COMMAND_BLOCK`: runs on the signal's edge only.
    Redstone,
    /// `REPEATING_COMMAND_BLOCK`: runs every tick while powered or automatic.
    Auto,
    /// `CHAIN_COMMAND_BLOCK`: never ticks; `executeChain` walks it.
    Sequence,
}

/// One scheduled tick's decision, `CommandBlock.tick` (`@0-181`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandTick {
    /// `execute(...)` runs: the command, if any, then the chain in the facing.
    pub executes: bool,
    /// `setSuccessCount(0)`: a conditional block whose condition failed.
    pub zero_success: bool,
    /// `scheduleTick(pos, this, 1)`: an automatic block keeps running, powered or not.
    pub reschedules: bool,
    /// The condition flag the turn leaves (`markConditionMet` in `AUTO`, unchanged otherwise).
    pub condition_met: bool,
}

/// `CommandBlock.tick` (`@0-181`): the tick reads `wasConditionMet()` — never the flag it writes in
/// the same turn — and `AUTO` re-books itself while it is powered or automatic; `REDSTONE` runs on
/// the edge that scheduled it; `SEQUENCE` does nothing, because only the chain walk runs it. Every
/// tick ends by asking the comparator to re-read (`@175-178`) whichever mode ran, and
/// `getAnalogOutputSignal@22-30` answers the raw success count.
pub fn command_block_tick(
    mode: CommandMode,
    condition_met: bool,
    powered: bool,
    automatic: bool,
    conditional: bool,
    mark_condition_met: bool,
) -> CommandTick {
    let zero_success = !condition_met && conditional;
    match mode {
        CommandMode::Auto => CommandTick {
            executes: condition_met,
            zero_success,
            reschedules: powered || automatic,
            condition_met: mark_condition_met,
        },
        CommandMode::Redstone => CommandTick { executes: condition_met, zero_success, reschedules: false, condition_met },
        CommandMode::Sequence => CommandTick { executes: false, zero_success: false, reschedules: false, condition_met },
    }
}

/// `BaseCommandBlock`'s one command it answers itself (`performCommand@14-41`): the text, and the
/// output it leaves behind.
pub const COMMAND_SEARGE: &str = "Searge";
pub const COMMAND_SEARGE_OUTPUT: &str = "#itzlipofutzli";

/// What the tick hands `performCommand` (`CommandBlock.tick@29-45`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandText {
    /// `StringUtil.isNullOrEmpty(command)`: the count is zeroed and the chain still walks.
    Empty,
    /// `"Searge".equalsIgnoreCase(command)`.
    Searge,
    /// Any other command: its report is the count.
    Plain,
}

/// The three fields one `performCommand` writes. `success` is also the analog signal (`@22-30`);
/// `last_output` is the command's feedback, which this row only ever clears or answers itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandBook {
    pub success: i32,
    pub last_execution: i64,
    pub last_output: Option<&'static str>,
}

/// `BaseCommandBlock.performCommand` (`@0-233`): `None` is the tick guard's refusal
/// (`gameTime == lastExecution`, `@0-13`) — nothing moves and the chain stops there. `Searge` answers
/// `true` from `@40`, before `lastExecution` is written, so the guard never trips on it and it runs
/// again every tick. Otherwise the count is zeroed and re-earned: an empty or disabled command keeps
/// zero, a real one reports its result through the callback (`@93-98`, `successCount += n`) and
/// clears the output first (`@65-66`), and the stamp is `updateLastExecution ? gameTime : -1`
/// (`@208-233`) — `-1` never equals a game time.
pub fn command_run(
    book: CommandBook,
    game_time: i64,
    update_last_execution: bool,
    enabled: bool,
    text: CommandText,
    reported: i32,
) -> Option<CommandBook> {
    if game_time == book.last_execution {
        return None;
    }
    let last_execution = if update_last_execution { game_time } else { -1 };
    Some(match text {
        CommandText::Searge => CommandBook { success: 1, last_output: Some(COMMAND_SEARGE_OUTPUT), ..book },
        CommandText::Plain if enabled => CommandBook { success: reported, last_execution, last_output: None },
        CommandText::Empty | CommandText::Plain => CommandBook { success: 0, last_execution, last_output: book.last_output },
    })
}

/// `CommandBlockEntity.setAutomatic` (`@10-46`): turning the automatic flag on while the block is
/// unpowered banks a delay-1 tick through `scheduleTick()` (`@0-33`), which marks the condition first;
/// a chain block never does, because only the walk runs it. `CommandBlock.setPlacedBy@79-86` is the
/// first such turn — a repeating block placed unpowered is set automatic and books its tick — and the
/// jar's `level != null` test guards a block entity built from NBT, which one in a world always passes.
pub fn command_auto_schedules(was_automatic: bool, automatic: bool, powered: bool, mode: CommandMode) -> bool {
    !was_automatic && automatic && !powered && mode != CommandMode::Sequence
}

/// `CommandBlockEntity.onModeSwitch` (`@5-33`): switching a block to `AUTO` while it is powered or
/// automatic banks the same tick, so a repeating block runs the moment it is switched to.
pub fn command_mode_switch_schedules(mode: CommandMode, powered: bool, automatic: bool) -> bool {
    mode == CommandMode::Auto && (powered || automatic)
}

/// What a chain walk cost (`CommandBlock.executeChain@27-224`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChainWalk {
    /// The cells the walk read: one `move(facing)` and one lookup each.
    pub steps: i32,
    /// `@184-224`: `n <= 0`, the logger's "tried to execute more than {} steps!".
    pub warned: bool,
}

/// `CommandBlock.executeChain@27-224`: the budget. The loop's condition is `n-- > 0`, so the counter
/// is tested before it drops: a walk that stopped on its last allowed cell leaves `n == 0` and warns
/// anyway, a rule of zero warns before the first cell is read, and only a walk with budget to spare
/// ends quietly. Each cell the walk reads also names the facing the next one is found along
/// (`@169-180`), so the chain turns where its cells turn.
pub fn command_chain_walk(rule: i32, steps: i32) -> ChainWalk {
    ChainWalk { steps, warned: rule - steps <= 0 }
}

/// `CommandBlockEntity.markConditionMet` (`@0-112`): the flag a turn leaves — always true unless
/// the block is conditional, and then the block behind's success count beating zero. `behind` is
/// that answer, or `None` when the cell behind is not a command block at all.
pub fn command_mark_condition(conditional: bool, behind: Option<bool>) -> bool {
    if conditional {
        behind == Some(true)
    } else {
        true
    }
}

/// `CommandBlock.setPoweredAndUpdate` (`@0-55`): a neighbour's signal edge. `true` is the delay-1
/// booking; a block that has just become powered and is automatic or a chain block runs by itself
/// and is not scheduled here.
pub fn command_set_powered(mode: CommandMode, automatic: bool, was_powered: bool, powered: bool) -> bool {
    if powered == was_powered {
        return false;
    }
    !(powered && (automatic || mode == CommandMode::Sequence))
}

/// How the chain's walk leaves one cell, `CommandBlock.executeChain` (`@27-181`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainStep {
    /// Not a chain command block in sequence mode: the walk stops here.
    Stops,
    /// Passed through: an unpowered chain cell, or a condition that failed on a cell that is not
    /// conditional. The walk goes on to the next cell.
    Continues,
    /// The cell's command returned false: the walk ends after this cell.
    Breaks,
}

/// One cell as the walk reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChainCell {
    pub chain: bool,
    pub sequence: bool,
    pub powered: bool,
    pub automatic: bool,
    pub conditional: bool,
    /// `markConditionMet()`'s answer at this cell.
    pub condition_met: bool,
    /// `BaseCommandBlock.performCommand`, when the condition stands.
    pub performed: bool,
}

/// `CommandBlock.executeChain` (`@27-181`): the whole walk in one cell — an unpowered chain cell is
/// passed through rather than ending the chain, and only a command that returns false ends it.
pub fn command_chain_step(cell: ChainCell) -> ChainStep {
    if !cell.chain || !cell.sequence {
        return ChainStep::Stops;
    }
    if !(cell.powered || cell.automatic) {
        return ChainStep::Continues;
    }
    match (cell.condition_met, cell.performed) {
        (true, true) => ChainStep::Continues,
        (true, false) => ChainStep::Breaks,
        (false, _) => ChainStep::Continues,
    }
}


//! Redstone: every device here is a **crossing on `clock`** and a **reading of `cell`**, never a tick
//! of its own. A device holds a field; while the field and what feeds it disagree, a crossing is owed
//! ([`owes`]); the crossing writes the field and names the tick its output next changes at. A device
//! whose field agrees owes nothing, and that emptiness is its certificate.
//!
//! One generator per rule, with its parameters:
//!
//! | rule | generator | parameters |
//! |---|---|---|
//! | `Delay` and its five rows | `clock` | `(ticks, priority)` — when an output next changes |
//! | `repeater_game_delay`, `DIODE_PRIORITY` | `clock` | period `2 · setting`; the entry's priority |
//! | `diode_neighbor_schedule`, `diode_tick` | `clock` | the crossing `owes`, its `game_delay`, its hold |
//! | `observer_arms`, `observer_tick` | `clock` | a pulse: arm at `OBSERVER`, off at `OBSERVER` |
//! | `dispenser_neighbor_changed` | `clock` + `cell` | `DISPENSER`; the quasi-connectivity read |
//! | `torch` | `clock` + `cell` | toggle `2`, window `8 in 60`, restart `160`; the blanked face |
//! | `lamp_edge` | `cell` + `clock` | the darkening owes `4`; the lighting is the same tick, no turn |
//! | `comparator` | `cell` + `clock` | the analog read; `COMPARATOR`'s priority |
//! | `comparator::output_signal` | `cell` | a *level* carried where a repeater carries a bit |
//! | `comparator::neighbor_schedule` | `clock` | a queue entry keyed on the level, `COMPARATOR`'s row |
//! | `comparator::refresh` | `cell` + `clock` | the stored level, the `POWERED` write, the notify |
//! | `comparator::cycle_mode` | `cell` | `COMPARE` / `SUBTRACT` on a use |
//! | `Control`, `control_input` | `cell` | what a cell answers a control query: five branches |
//! | `diode` | `cell` + `clock` | the two side cells, the front read, the face it answers on, its lock |
//! | `copper_bulb` | `clock` | a crossing whose delay is zero |
//! | `target` | `ray` + `clock` | the hit's radial offset; `20` / `8` |
//! | `daylight` | `clock` + `cell` | the sun's phase; the level map |
//! | `note` | `cell` + `clock` | the instrument above/below, the pitch `2^((n-12)/12)`, the `POWERED` edge |
//! | `crafter` | `clock` + `cell` + `body` | the `4`-tick arm, the `6`-tick hold, the front it spits through |
//! | `openable::door`, `openable::fence_gate`, `openable::trapdoor` | `cell` | the placement's `POWERED = OPEN`; the hand's `10`; the wind charge's toggle; the gate's `IN_WALL` |
//! | `lectern` | `clock` + `cell` | the `2`-tick page pulse; the page's analog level |
//! | `lightning_rod` | `clock` + `cell` | the `8`-tick strike; the `FACING` announcement; `3002 + axis` |
//! | `bell` | `clock` + `cell` | the `50`-tick ring, the `5`-tick search, the `40`-tick resonation |
//! | `detector_rail` | `cell` | the pressed rail's `15` on `UP`; the cart's analog |
//!
//! `LevelTicks` scheduling and neighbor-update drain ordering live in `crate::ticks` and
//! `crate::neighbor`; the wheel these crossings are placed on is `crate::certificate`.

pub use crate::ticks::TickPriority;

pub(crate) const fn binary_signal(active: bool) -> u8 {
    if active { 15 } else { 0 }
}

/// The one test a redstone field makes: `true` when the field and what feeds it disagree, which is
/// exactly when a crossing is owed. Seven rules are rows of this one predicate and a delay — the
/// repeater's arm and its landing, the observer's arm, the dispenser's edge, the copper bulb's
/// flip, the torch (which reads its input inverted), the note block's `POWERED` edge and the
/// crafter's arm — and they differ in the delay, the priority, and whether the write is held, and
/// in nothing else. The comparator is the one device that does not read it: its queue entry is keyed
/// on the *level* it computes ([`comparator::neighbor_schedule`]), so a comparator whose level moved
/// while its bit stood still still fires.
#[inline]
pub const fn owes(field: bool, input: bool) -> bool {
    field != input
}

/// What a cell answers a **control input** query with — the read a diode's side input and a
/// repeater's lock are both made of (`DiodeBlock.getAlternateSignal` @0-67 asks it twice).
/// `SignalGetter.getControlInputSignal` @0-92 is five branches, and this is them:
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// `DiodeBlock.isDiode`: a repeater or a comparator, carrying its `getDirectSignal`.
    Diode(i32),
    /// `Blocks.REDSTONE_BLOCK`, which answers `15` whatever feeds it.
    RedstoneBlock,
    /// `Blocks.REDSTONE_WIRE`, which answers its own `POWER` — not what `getSignal` would say.
    Wire(i32),
    /// `BlockState.isSignalSource` (a lever, a button, a plate, a hook, a torch), carrying its
    /// `getDirectSignal`.
    Source(i32),
    /// Everything else: nothing, however loud it may be in another query.
    Block,
}

/// `Blocks.REDSTONE_BLOCK.getSignal 0-9`: fifteen on every face, whatever feeds it, and the level its
/// control query answers. One number, because the signal query and the control query are the same
/// block's rule.
pub const REDSTONE_BLOCK_SIGNAL: u8 = 15;

/// `SignalGetter.getControlInputSignal` @0-92. `diodes_only` is the caller's
/// `sideInputDiodesOnly` (`@0-3`): the repeater's lock reads diodes and nothing else, the
/// comparator's side input reads every source — which is why a redstone block beside a repeater
/// does not lock it and the same block beside a comparator feeds its side.
#[inline]
pub const fn control_input(cell: Control, diodes_only: bool) -> i32 {
    match cell {
        Control::Diode(direct) => direct,
        _ if diodes_only => 0,
        Control::RedstoneBlock => REDSTONE_BLOCK_SIGNAL as i32,
        Control::Wire(power) => power,
        Control::Source(direct) => direct,
        Control::Block => 0,
    }
}

pub(crate) const fn signal_on_face(signal: u8, face: crate::neighbor::Direction, query: crate::neighbor::Direction) -> u8 {
    if face as u8 == query as u8 { signal } else { 0 }
}

/// `TickPriority.getValue` (`TickPriority` static init `-3..=3`).
#[inline]
pub const fn tick_priority_value(priority: TickPriority) -> i32 {
    priority as i32
}

/// One scheduling law: a delayed block tick is a delay in game ticks and the priority its queue
/// entry drains at — `LevelTicks.schedule(now + ticks, priority)`, the entry a witness reads back
/// as `(delay, priority)`. A block names its row, and no rule carries a delay of its own.
pub type Delay = (i32, TickPriority);

/// The rows, one per delayed block tick redstone schedules, `NORMAL` unless a device ranks it:
/// `OBSERVER` (`updateShape`/`startSignal`, `tick @64`), `DISPENSER` (`neighborChanged @54-55`),
/// `COMPARATOR` (`checkTickOnNeighbor @91-114`, `HIGH` when it prioritizes), `TORCH` (`tick`
/// toggle), `TORCH_RESTART` (a burnt-out torch) and `CRAFTER` (`neighborChanged @39-46`). The
/// repeater's delay is its own setting (`repeater_game_delay`), so its two entries are built at the
/// call: its neighbor tick from `DIODE_PRIORITY`, its pulse-hold at `VERY_HIGH` (`@95-111`).
pub const OBSERVER: Delay = (2, TickPriority::Normal);
pub const DISPENSER: Delay = (4, TickPriority::Normal);
pub const COMPARATOR: [Delay; 2] = [(2, TickPriority::Normal), (2, TickPriority::High)];
pub const TORCH: Delay = (2, TickPriority::Normal);
pub const TORCH_RESTART: Delay = (160, TickPriority::Normal);
/// `CrafterBlock.neighborChanged` @39-46: `scheduleTick(pos, this, 4)` — no priority, so `NORMAL`.
pub const CRAFTER: Delay = (4, TickPriority::Normal);
/// `RedstoneLampBlock.neighborChanged @38-45`: a lit lamp that lost its signal is darkened by a
/// turn 4 game ticks later, never by a write in the tick that hears it.
pub const LAMP: Delay = (4, TickPriority::Normal);
/// `LecternBlock.signalPageChange @7-14`: a page turn pulses `POWERED` for
/// `PAGE_CHANGE_IMPULSE_TICKS` (`2`, `<clinit> @15`) and `tick @0-4` clears it — no priority, so
/// `NORMAL`. The lectern is the only device whose pulse is a page rather than an edge.
pub const LECTERN: Delay = (2, TickPriority::Normal);
/// `LightningRodBlock.onLightningStrike @28-33`: a strike powers the rod for `ACTIVATION_TICKS`
/// (`8`, `<clinit> @9`); `tick @0-25` clears it. `NORMAL`, like every other plain entry.
pub const LIGHTNING_ROD: Delay = (8, TickPriority::Normal);

/// What a **redstone lamp** owes on hearing a neighbour (`RedstoneLampBlock.neighborChanged @8-64`):
/// it follows `hasNeighborSignal` the only way a two-field row can — a dark lamp with a signal
/// lights in the same tick, a lit lamp that lost it owes [`LAMP`]'s turn, and agreement owes
/// nothing. `tick` is the same row read once more (`@0-40`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LampEdge {
    Light,
    Darken,
    NoChange,
}

#[inline]
pub const fn lamp_edge(lit: bool, signal: bool) -> LampEdge {
    match (lit, signal) {
        (false, true) => LampEdge::Light,
        (true, false) => LampEdge::Darken,
        _ => LampEdge::NoChange,
    }
}

/// `RepeaterBlock.getDelay` (`@0-15`): `DELAY * 2` game ticks (setting `1..=4` → `2..=8`).
#[inline]
pub const fn repeater_game_delay(delay_setting: i32) -> i32 {
    // `mutant-repeater-delay`: one game tick longer than the setting says.
    delay_setting * 2 + if cfg!(feature = "mutant-repeater-delay") { 1 } else { 0 }
}

/// `DiodeBlock.checkTickOnNeighbor`'s priority (`@56..88`): `prioritize` beats `powered` beats the
/// default — `[prioritize][powered]`, the order the three branches had.
pub const DIODE_PRIORITY: [[TickPriority; 2]; 2] = [
    [TickPriority::High, TickPriority::VeryHigh],
    [TickPriority::ExtremelyHigh, TickPriority::ExtremelyHigh],
];

/// `DiodeBlock.shouldPrioritize` (`@0-55`): the cell our arrow points into
/// (`pos.relative(FACING.getOpposite())`; blockstate `FACING` is the input side)
/// holds a diode whose `FACING` is not our output direction — practically, a
/// chained diode we feed gets `EXTREMELY_HIGH`.
#[inline]
pub const fn feeds_into_diode(front_is_diode: bool, front_facing_not_my_output: bool) -> bool {
    front_is_diode && front_facing_not_my_output
}

/// `DiodeBlock.checkTickOnNeighbor` (`@0-102`). Returns the `(delay, priority)` it schedules, or
/// `None` when nothing is scheduled.
/// Guards: `locked` (`@7`), the crossing ([`owes`]: `powered == should_turn_on` is settled),
/// `will_tick_this_tick` (`@53`), priority (`@56..88`, `DIODE_PRIORITY`).
#[allow(clippy::too_many_arguments)]
#[inline]
pub const fn diode_neighbor_schedule(
    game_delay: i32,
    locked: bool,
    powered: bool,
    should_turn_on: bool,
    will_tick_this_tick: bool,
    prioritize: bool,
) -> Option<(i32, TickPriority)> {
    if locked || will_tick_this_tick || !owes(powered, should_turn_on) {
        return None;
    }
    Some((game_delay, DIODE_PRIORITY[prioritize as usize][powered as usize]))
}

/// `DiodeBlock.tick` (`@0-114`): the queued crossing lands on the field's other value, and a field
/// that still disagrees with its input queues the return at once (`@95-111`) — a pulse the delay has
/// already outlived is held, not lost. The hold's priority is the diode's own row, read with
/// `prioritize = false, powered = true`, so the two crossings cannot disagree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiodeTick {
    /// `isLocked` (`@7`): scheduled tick is dropped, no state change.
    IgnoredLocked,
    /// `POWERED=true` written with `setBlock(..., flags = 2)` (`@78, 92`);
    /// `held_off_after` is set when input is already gone (`@95-111`).
    TurnOn {
        held_off_after: Option<(i32, TickPriority)>,
    },
    /// `POWERED=false` written with `flags = 2` (`@62`).
    TurnOff,
    /// `powered && should_turn_on` (`@37-42`): no state change.
    NoChange,
}

#[inline]
pub const fn diode_tick(
    locked: bool,
    powered: bool,
    should_turn_on: bool,
    game_delay: i32,
) -> DiodeTick {
    if locked {
        return DiodeTick::IgnoredLocked;
    }
    if owes(powered, should_turn_on) {
        return if powered {
            DiodeTick::TurnOff
        } else {
            DiodeTick::TurnOn { held_off_after: None }
        };
    }
    if powered {
        return DiodeTick::NoChange;
    }
    DiodeTick::TurnOn {
        held_off_after: Some((game_delay, DIODE_PRIORITY[false as usize][true as usize])),
    }
}

/// The two devices that are one `DiodeBlock` in the jar: a repeater carries a bit and can be
/// locked, a comparator carries a level and cannot. Both answer on their `FACING` face only, both
/// read the cell in front, and both take the *greater* of two cells beside them.
pub mod diode {
    use crate::neighbor::Direction;

    /// `DiodeBlock.getAlternateSignal` @0-67: the two cells a diode reads at its sides, in the jar's
    /// order — `facing.getClockWise()` first, `facing.getCounterClockWise()` second.
    /// `Direction.getClockWise()` @0-77 is `North->East, South->West, West->North, East->South`
    /// and `getCounterClockWise()` @0-77 the mirror; both throw for a vertical direction (`@60-76`),
    /// which is `None` here. A diode's `FACING` is always horizontal
    /// (`getStateForPlacement` @0-20 takes `getHorizontalDirection()`), so `None` is the throw the
    /// jar keeps for a state no item can place.
    #[inline]
    pub const fn sides(facing: Direction) -> Option<(Direction, Direction)> {
        match facing {
            Direction::North => Some((Direction::East, Direction::West)),
            Direction::South => Some((Direction::West, Direction::East)),
            Direction::West => Some((Direction::North, Direction::South)),
            Direction::East => Some((Direction::South, Direction::North)),
            Direction::Up | Direction::Down => None,
        }
    }

    /// `DiodeBlock.getAlternateSignal` @0-67's answer: the greater of the two sides' control reads —
    /// a comparator's *side input*, and (asked through [`super::control_input`] with `diodes_only`)
    /// a repeater's *lock*.
    #[inline]
    pub const fn alternate(clock_wise: i32, counter_clock_wise: i32) -> i32 {
        if clock_wise > counter_clock_wise { clock_wise } else { counter_clock_wise }
    }

    /// `DiodeBlock.getSignal` @0-23: a diode answers on the face it points at and nowhere else —
    /// [`super::signal_on_face`], which is the same rule the lever's `u8` answer reads. A signal is
    /// `0..=15` ([`super::binary_signal`] and [`super::comparator::calculate_output_signal`] both
    /// stay inside it), so the narrowing is exact rather than a clamp.
    #[inline]
    pub const fn get_signal(facing: Direction, query: Direction, own: i32) -> i32 {
        super::signal_on_face(own as u8, facing, query) as i32
    }

    /// `DiodeBlock.getDirectSignal` @0-8 is `getSignal`: unlike a torch, a diode's direct signal is
    /// its ordinary one, so a comparator reading a repeater through a block sees the same 15.
    #[inline]
    pub const fn get_direct_signal(facing: Direction, query: Direction, own: i32) -> i32 {
        get_signal(facing, query, own)
    }

    /// `DiodeBlock.getInputSignal` @0-82, the read in front of a repeater: the cell's `getSignal`,
    /// and — because a wire answers `getSignal` only on the faces it points at — a wire in front
    /// also reports its own `POWER`. A signal already at `15` returns before the wire is looked at.
    #[inline]
    pub const fn input_signal(front_signal: i32, front_is_wire: bool, front_wire_power: i32) -> i32 {
        if front_signal >= 15 {
            return front_signal;
        }
        let wire = if front_is_wire { front_wire_power } else { 0 };
        if front_signal > wire { front_signal } else { wire }
    }

    /// `RepeaterBlock.isLocked` @0-15: any reading at all, from either side, through
    /// [`super::control_input`] with `diodes_only = true` (`sideInputDiodesOnly` @0-3). `DiodeBlock`'s
    /// own `isLocked` @0-3 is `false`, which is the comparator: it has no `LOCKED` property to write.
    #[inline]
    pub const fn locked(alternate: i32) -> bool {
        alternate > 0
    }

    /// `RepeaterBlock.updateShape` @27-96: the `LOCKED` property is written **only** by a lateral
    /// shape update, server side — a comparator ticking beside a repeater rewrites nothing here, and
    /// a client's shape update is dropped, so the bit a witness reads is not simply `isLocked`.
    #[inline]
    pub const fn lock_write(changed_axis_is_lateral: bool, client_side: bool, locked: bool) -> Option<bool> {
        if changed_axis_is_lateral && !client_side { Some(locked) } else { None }
    }

    /// `RepeaterBlock.getOutputSignal` is `DiodeBlock`'s @0-2, `15`: a repeater's `ownSignal` is a
    /// bit wearing a level's clothes. A comparator's is the block entity's stored level instead
    /// ([`super::comparator::output_signal`]), which is the whole difference between the two.
    #[inline]
    pub const fn repeater_own_signal(powered: bool) -> i32 {
        if powered { 15 } else { 0 }
    }

    /// `RepeaterBlock.useWithoutItem` @0-35: the `DELAY` property cycles `1 -> 2 -> 3 -> 4 -> 1`,
    /// and only a player who may build can turn it. `RepeaterBlock.getDelay` @0-15 is that setting
    /// doubled ([`super::repeater_game_delay`]).
    #[inline]
    pub const fn delay_cycle(may_build: bool, delay_setting: i32) -> Option<i32> {
        if !may_build {
            return None;
        }
        Some(if delay_setting >= 4 { 1 } else { delay_setting + 1 })
    }
}

/// `ObserverBlock.updateShape` (`@0-36`) + `startSignal` (`@0-34`): the observer's field is its
/// output, and its input is the cell on its `FACING` side — but what arms it is an **edge**, not a
/// level: the observed cell changed and the output is still low. That is [`owes`] with the field
/// held low (`owes(powered, change) && !powered` ≡ `change && !powered`), server-side only, once per
/// pending tick, at `OBSERVER`.
#[inline]
pub const fn observer_arms(
    change_on_observed_side: bool,
    powered: bool,
    has_scheduled_tick: bool,
    client_side: bool,
) -> Option<(i32, TickPriority)> {
    if !change_on_observed_side || powered || has_scheduled_tick || client_side {
        return None;
    }
    Some(OBSERVER)
}

/// `ObserverBlock.tick` (`@0-75`): `POWERED` `true -> false` (`@32`, `flags=2`);
/// `false -> true` (`@57`, `flags=2`) + reschedules off at `+2 NORMAL` (`@64`).
/// Both branches notify the output cell `pos.relative(FACING.getOpposite())`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObserverTick {
    PowerOff,
    PowerOn { off_after: i32 },
}

#[inline]
pub const fn observer_tick(powered: bool) -> ObserverTick {
    if powered {
        ObserverTick::PowerOff
    } else {
        ObserverTick::PowerOn { off_after: OBSERVER.0 }
    }
}

/// `DispenserBlock.neighborChanged` (`@0-113`): the dispenser's input is read at `pos` and at
/// `pos.above()` (quasi-connectivity `@10-16`), which is the `cell` query; the edge is the same
/// [`owes`] as the repeater's, at `+4 NORMAL` (`@54-55`), and it writes `TRIGGERED` (`flags=2`,
/// `@75`, `@109`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DispenserEdge {
    Arm { dispense_after: i32 },
    Disarm,
    NoChange,
}

#[inline]
pub const fn dispenser_neighbor_changed(
    triggered: bool,
    signal_at_dispenser: bool,
    signal_at_cell_above: bool,
) -> DispenserEdge {
    let powered = signal_at_dispenser || signal_at_cell_above;
    match owes(triggered, powered) {
        false => DispenserEdge::NoChange,
        true if powered => DispenserEdge::Arm { dispense_after: DISPENSER.0 },
        true => DispenserEdge::Disarm,
    }
}

/// `RedstoneTorchBlock` / `RedstoneWallTorchBlock` (`2`-tick delay, `8`-in-`60` burnout, `160`-tick restart).
pub mod torch {
    use super::{binary_signal, TickPriority, TORCH, TORCH_RESTART};
    use crate::neighbor::Direction;

    pub const TOGGLE_DELAY: i32 = TORCH.0;
    pub const RECENT_TOGGLE_TIMER: i64 = 60;
    pub const MAX_RECENT_TOGGLES: i32 = 8;
    pub const RESTART_DELAY: i32 = TORCH_RESTART.0;

    /// Per-torch `RedstoneTorchBlock$Toggle` timestamps; entries are added on turn-offs only.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Toggles {
        pub off_times: Vec<i64>,
    }

    impl Toggles {
        /// The turn-offs inside the last `60` ticks, after dropping the ones that have aged out;
        /// `record` adds this tick's turn-off first (`RedstoneTorchBlock.tick @23-73`, and
        /// `isToggledTooFrequently @18-105`, which is this count against `MAX_RECENT_TOGGLES`).
        pub fn recent(&mut self, game_time: i64, record_turn_off: bool) -> usize {
            self.off_times.retain(|&when| game_time - when <= RECENT_TOGGLE_TIMER);
            if record_turn_off {
                self.off_times.push(game_time);
            }
            self.off_times.len()
        }

        /// `RedstoneTorchBlock.isToggledTooFrequently @18-105`: 8 turn-offs inside the window is one
        /// too many, so the torch burns out instead of toggling.
        #[inline]
        pub fn toggled_too_frequently(&mut self, game_time: i64, record_turn_off: bool) -> bool {
            self.recent(game_time, record_turn_off) as i32 >= MAX_RECENT_TOGGLES
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct TorchTick {
        pub lit: bool,
        pub burnt_out: bool,
        pub restart_after: Option<(i32, TickPriority)>,
    }

    /// `RedstoneTorchBlock.tick @0-193`: a torch is one [`owes`] against an **inverted** input — it
    /// lights when nothing feeds it — plus the window that ends a fit of toggling. A lit torch with
    /// a signal turns off (and burns out, with a `+160 NORMAL` restart, on its 8th turn-off inside
    /// `60`); a dark one whose signal is gone relights unless the window has filled. Anything else
    /// owes nothing.
    pub fn tick(
        lit: bool,
        has_neighbor_signal: bool,
        toggles: &mut Toggles,
        game_time: i64,
    ) -> TorchTick {
        if !super::owes(lit, !has_neighbor_signal) {
            toggles.recent(game_time, false);
            return TorchTick { lit, burnt_out: false, restart_after: None };
        }
        if !lit {
            if toggles.toggled_too_frequently(game_time, false) {
                return TorchTick { lit, burnt_out: false, restart_after: None };
            }
            return TorchTick { lit: true, burnt_out: false, restart_after: None };
        }
        let burnt_out = toggles.toggled_too_frequently(game_time, true);
        TorchTick { lit: false, burnt_out, restart_after: burnt_out.then_some(TORCH_RESTART) }
    }

    /// `RedstoneTorchBlock.ownSignal @0-22`: `15` if `lit`, `0` otherwise.
    #[inline]
    pub const fn own_signal(lit: bool) -> i32 {
        binary_signal(lit) as i32
    }

    /// One rule: a torch answers on every face but its own — `Direction::Up` for a standing torch
    /// (`RedstoneTorchBlock.getSignal @0-19`), `FACING` for a wall one
    /// (`RedstoneWallTorchBlock.getSignal @0-23`).
    #[inline]
    pub const fn standing_get_signal(lit: bool, query_dir: Direction) -> i32 {
        wall_get_signal(lit, Direction::Up, query_dir)
    }

    /// A torch answers on every face but one — the complement of `signal_on_face`, which is why it is
    /// not `Face::Fixed`: the blanked face is `Direction::Up` standing, `FACING` on a wall.
    #[inline]
    pub const fn wall_get_signal(
        lit: bool,
        torch_facing: Direction,
        query_dir: Direction,
    ) -> i32 {
        if (torch_facing as u8) == (query_dir as u8) {
            0
        } else {
            own_signal(lit)
        }
    }

    /// `RedstoneTorchBlock.getDirectSignal @0-18`: delegates to `getSignal` for `Direction::Down` only.
    #[inline]
    pub const fn get_direct_signal(
        lit: bool,
        wall_facing: Option<Direction>,
        query_dir: Direction,
    ) -> i32 {
        if !matches!(query_dir, Direction::Down) {
            return 0;
        }
        match wall_facing {
            None => standing_get_signal(lit, query_dir),
            Some(facing) => wall_get_signal(lit, facing, query_dir),
        }
    }

}

/// `ComparatorBlock` (extends `DiodeBlock`): `2`-tick delay, `HIGH` when facing a diode,
/// `COMPARE` / `SUBTRACT`, analog container & solid-conductor read-through inputs.
pub mod comparator {
    use super::TickPriority;
    use crate::math;

    pub const DELAY: i32 = super::COMPARATOR[0].0;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Mode {
        Compare,
        Subtract,
    }

    /// `ComparatorBlock.checkTickOnNeighbor @91-114`: the row `shouldPrioritize` picks.
    #[inline]
    pub const fn priority(should_prioritize: bool) -> TickPriority {
        super::COMPARATOR[should_prioritize as usize].1
    }

    /// `ComparatorBlock.getOutputSignal` @0-31: the *level* the comparator last computed, kept on
    /// its `ComparatorBlockEntity` (`getOutputSignal`/`setOutputSignal` — there is no `OUTPUT`
    /// property on the blockstate, which is why a comparator's state in the world says only
    /// `mode` and `powered`), and `DiodeBlock.ownSignal` @0-27 gates it on `POWERED`. That level is
    /// the one thing a comparator has that a repeater does not: a repeater's own signal is `15`.
    #[inline]
    pub const fn output_signal(powered: bool, stored: i32) -> i32 {
        if powered { stored } else { 0 }
    }

    /// `ComparatorBlock.checkTickOnNeighbor` @0-117: the comparator's queue entry. It is **not**
    /// [`super::owes`] — the entry is keyed on the level it computes against the level it stored,
    /// *or* on `POWERED` against `shouldTurnOn`, so a comparator whose signal level moved while its
    /// on/off bit stood still still fires. `willTickThisTick` wins first, and the row's priority is
    /// [`priority`] — `NORMAL` unless it feeds a diode it should get in front of.
    #[inline]
    pub const fn neighbor_schedule(
        will_tick_this_tick: bool,
        output: i32,
        stored: i32,
        powered: bool,
        should_turn_on: bool,
        should_prioritize: bool,
    ) -> Option<super::Delay> {
        if will_tick_this_tick || (output == stored && powered == should_turn_on) {
            return None;
        }
        Some((DELAY, priority(should_prioritize)))
    }

    /// One queued comparator tick: `ComparatorBlock.tick` @0-7 is `refreshOutputState` @0-164 and
    /// nothing else, so this is the whole of the device's landing.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Refresh {
        /// `setOutputSignal` @34-45: the newly computed level, written back every time — before any
        /// of the guards below, so even a tick that writes nothing else carries the level.
        pub stored: i32,
        /// The `POWERED` write on the edge: `@102-122` clears it when the field was on and the
        /// input has gone, `@136-156` sets it on the rise. `None` when the bit already agrees.
        pub write: Option<bool>,
        /// `updateNeighborsInFront` @157-161. The early return @48-67 skips it only when the level
        /// stands **and** the mode is `COMPARE` — so a `SUBTRACT` comparator notifies its front on
        /// every queued tick, even one that changed nothing. That is the jar's own quirk, not a
        /// reading of it.
        pub notify: bool,
    }

    /// `ComparatorBlock.refreshOutputState` @0-164.
    #[inline]
    pub const fn refresh(output: i32, stored: i32, mode: Mode, powered: bool, should_turn_on: bool) -> Refresh {
        let settled = output == stored && matches!(mode, Mode::Compare);
        let write = if powered && !should_turn_on {
            Some(false)
        } else if !powered && should_turn_on {
            Some(true)
        } else {
            None
        };
        Refresh { stored: output, write, notify: !settled }
    }

    /// `ComparatorBlock.useWithoutItem` @0-95: a use cycles `MODE` between `COMPARE` and
    /// `SUBTRACT` when the player may build, and then refreshes the output — twice in a row on a
    /// comparator leaves it where it started with its level recomputed.
    #[inline]
    pub const fn cycle_mode(may_build: bool, mode: Mode) -> Option<Mode> {
        if !may_build {
            return None;
        }
        Some(match mode {
            Mode::Compare => Mode::Subtract,
            Mode::Subtract => Mode::Compare,
        })
    }

    /// `ComparatorBlock.calculateOutputSignal @0-55`.
    #[inline]
    pub const fn calculate_output_signal(input: i32, side: i32, mode: Mode) -> i32 {
        if input == 0 || side > input {
            return 0;
        }
        match mode {
            Mode::Subtract => input - side,
            Mode::Compare => input,
        }
    }

    /// `ComparatorBlock.shouldTurnOn @0-59`: the comparator turns its output on exactly when the
    /// signal it computes is not zero — the same rule as `calculate_output_signal`, read as a bit.
    #[inline]
    pub const fn should_turn_on(input: i32, side: i32, mode: Mode) -> bool {
        calculate_output_signal(input, side, mode) > 0
    }

    /// `ComparatorBlock.getInputSignal @0-168`:
    /// - direct analog block behind overrides `behind_diode_signal`;
    /// - else if `behind_diode_signal < 15 && behind_is_conductor`, reads one further back
    ///   (`max(far_item_frame, far_analog)`) and overrides if either is `Some`.
    #[inline]
    pub fn input_signal(
        behind_diode_signal: i32,
        behind_analog: Option<i32>,
        behind_is_conductor: bool,
        far_item_frame: Option<i32>,
        far_analog: Option<i32>,
    ) -> i32 {
        if let Some(analog) = behind_analog {
            return analog;
        }
        if behind_diode_signal < 15 && behind_is_conductor {
            if let Some(value) = far_item_frame.max(far_analog) {
                return value;
            }
        }
        behind_diode_signal
    }

    /// `Mth.lerpDiscrete(fill, 0, 15)` (`@0-27`):
    /// `Mth.floor(fill * 14.0f) + (fill > 0.0f ? 1 : 0)`.
    #[inline]
    pub fn container_analog_from_fill(fill: f32) -> i32 {
        math::floor_f32(fill * 14.0f32) + i32::from(fill > 0.0f32)
    }

    /// `AbstractContainerMenu.getRedstoneSignalFromContainer @0-75`:
    /// `slots` is `(count, max_stack_size)` for non-empty slots.
    pub fn container_analog_from_slots(container_size: usize, slots: &[(i32, i32)]) -> i32 {
        if container_size == 0 {
            return 0;
        }
        let mut fill = 0.0f32;
        for &(count, max_stack) in slots {
            if count > 0 && max_stack > 0 {
                fill += (count as f32) / (max_stack as f32);
            }
        }
        fill /= container_size as f32;
        container_analog_from_fill(fill)
    }
}

/// `NoteBlock`: a cell that answers a `POWERED` edge and holds two properties — which instrument it
/// speaks with, taken from the cell above or below, and which of the 25 notes.
///
/// The instrument is not the note block's own fact: `NoteBlock.setInstrument` reads the *neighbour's*
/// instrument, so the row is a `cell` read of two cells and a choice between them. Three voices exist
/// (`NoteBlockInstrument$Type`), and only a base-block voice is tunable, so a cell holding a mob head
/// above a note block is heard with the head's voice and ignores the note entirely — which is why the
/// `HARP` fallback below exists at all.
///
/// The pitch is `(float) Math.pow(2.0, (note - 12) / 12.0)` — sound, which the law keeps out of T but
/// keeps *exact*, because a note is state a bot can set and a witness can read.
pub mod note {
    /// `NoteBlockInstrument$Type`: the three kinds of voice the jar's enum declares.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Voice {
        /// `BASE_BLOCK`: a block's own material voice. Tunable; audible only *below* the note block.
        BaseBlock,
        /// `MOB_HEAD`: a head's voice. Not tunable; audible only *above* the note block.
        MobHead,
        /// `CUSTOM`: a head whose sound comes from the item (`hasCustomSound`). Not tunable.
        Custom,
    }

    /// `NoteBlockInstrument`'s constants, in the enum's order, each with the voice its constructor was
    /// given (`static {}` @25-591: 27 `new NoteBlockInstrument(name, sound, Type.X)`). The index is
    /// the ordinal, which is also `note_block`'s `instrument` property's value order
    /// (`engine/world/data/states.tsv:110`), so a row's index *is* the state's property value.
    pub const VOICES: [(&str, Voice); 27] = [
        ("harp", Voice::BaseBlock),
        ("basedrum", Voice::BaseBlock),
        ("snare", Voice::BaseBlock),
        ("hat", Voice::BaseBlock),
        ("bass", Voice::BaseBlock),
        ("flute", Voice::BaseBlock),
        ("bell", Voice::BaseBlock),
        ("guitar", Voice::BaseBlock),
        ("chime", Voice::BaseBlock),
        ("xylophone", Voice::BaseBlock),
        ("iron_xylophone", Voice::BaseBlock),
        ("cow_bell", Voice::BaseBlock),
        ("didgeridoo", Voice::BaseBlock),
        ("bit", Voice::BaseBlock),
        ("banjo", Voice::BaseBlock),
        ("pling", Voice::BaseBlock),
        ("trumpet", Voice::BaseBlock),
        ("trumpet_exposed", Voice::BaseBlock),
        ("trumpet_oxidized", Voice::BaseBlock),
        ("trumpet_weathered", Voice::BaseBlock),
        ("zombie", Voice::MobHead),
        ("skeleton", Voice::MobHead),
        ("creeper", Voice::MobHead),
        ("dragon", Voice::MobHead),
        ("wither_skeleton", Voice::MobHead),
        ("piglin", Voice::MobHead),
        ("custom_head", Voice::Custom),
    ];

    /// `HARP`'s ordinal: the instrument a note block falls back to when the cell below it is a voice
    /// that only sounds from above.
    pub const HARP: usize = 0;
    /// `BlockStateProperties` @902-908: `IntegerProperty.create("note", 0, 24)`.
    pub const MIN_NOTE: i32 = 0;
    pub const MAX_NOTE: i32 = 24;

    /// The ordinal of an instrument's serialized name, or `None` when the jar has no such voice.
    pub fn index(name: &str) -> Option<usize> {
        VOICES.iter().position(|(known, _)| *known == name)
    }

    /// The voice of an instrument's ordinal.
    #[inline]
    pub const fn voice(instrument: usize) -> Voice {
        VOICES[instrument].1
    }

    /// `NoteBlockInstrument.worksAboveNoteBlock` @0-16: every voice but a base-block one sounds only
    /// from above the note block.
    #[inline]
    pub const fn works_above(voice: Voice) -> bool {
        !matches!(voice, Voice::BaseBlock)
    }

    /// `NoteBlockInstrument.isTunable` @0-11: only a base-block voice takes the note's pitch — the
    /// others play one fixed sound.
    #[inline]
    pub const fn tunable(voice: Voice) -> bool {
        matches!(voice, Voice::BaseBlock)
    }

    /// `NoteBlockInstrument.hasCustomSound` @0-16: a head whose sound is its item's.
    #[inline]
    pub const fn custom_sound(voice: Voice) -> bool {
        matches!(voice, Voice::Custom)
    }

    /// `NoteBlock.setInstrument` @0-81: the cell above wins when its voice works from above;
    /// otherwise the cell below's, and a voice that works *from* above becomes `HARP` — a head under
    /// a note block is not heard through it.
    #[inline]
    pub const fn instrument(above: usize, below: usize) -> usize {
        if works_above(voice(above)) {
            above
        } else if works_above(voice(below)) {
            HARP
        } else {
            below
        }
    }

    /// `NoteBlock.getPitchFromNote` @0-16: `(float) Math.pow(2.0, (note - 12) / 12.0)` — the double
    /// taken by the jar's `Math.pow`, then narrowed to `float`. The witness pins the 25 bits; a
    /// `pow` that moves by an ulp in the double cannot move the `float` unless the exact value sits
    /// within `2^-29` of a `float` boundary, which it does not for any note.
    #[inline]
    pub fn pitch(note: i32) -> f32 {
        (2.0f64).powf((note - 12) as f64 / 12.0) as f32
    }

    /// `NoteBlock.useWithoutItem` @0-43: the note cycles `0 -> 1 -> … -> 24 -> 0`
    /// (`BlockState.cycle` on the property above).
    #[inline]
    pub const fn cycle(note: i32) -> i32 {
        if note < MAX_NOTE { note + 1 } else { MIN_NOTE }
    }

    /// `NoteBlock.neighborChanged` @0-59: the `POWERED` edge is [`super::owes`] with no delay at all,
    /// the note plays on the rising edge only, and `POWERED` is written with flags `3` on both. The
    /// answer is `(the value written, whether it sounds)`, and `None` is a settled cell.
    #[inline]
    pub const fn power_edge(powered: bool, has_signal: bool) -> Option<(bool, bool)> {
        if super::owes(powered, has_signal) {
            Some((has_signal, has_signal))
        } else {
            None
        }
    }
}

/// `CopperBulbBlock` (and `WeatheringCopperBulbBlock`): zero-delay rising-edge toggle,
/// synchronous in `neighborChanged` / `onPlace`.
pub mod copper_bulb {
    /// `CopperBulbBlock.checkAndFlip @0-122`: the same crossing as every other device, at a delay of
    /// zero — the write happens in the tick the disagreement arrives. Returns
    /// `Some((new_lit, new_powered))` to write with `setBlock(..., 3)`, or `None` when settled. Only
    /// the rising edge (`!powered && signal`) flips `LIT`.
    #[inline]
    pub const fn check_and_flip(lit: bool, powered: bool, signal: bool) -> Option<(bool, bool)> {
        if !super::owes(powered, signal) {
            return None;
        }
        Some((if powered { lit } else { !lit }, signal))
    }

    /// `CopperBulbBlock.getAnalogOutputSignal @0-26`: `15` when `lit`, `0` when dark.
    #[inline]
    pub const fn analog_output(lit: bool) -> i32 {
        super::binary_signal(lit) as i32
    }
}

/// `CrafterBlock`: a cell with nine seats that, on a `TRIGGERED` rising edge, waits four ticks, crafts
/// once, and throws what it made out of its front face.
///
/// It is four existing rows and one new shape. The arm is [`super::owes`] with `CRAFTER`'s delay; the
/// disarm writes **two** properties, because a crafter that loses its signal while `CRAFTING` must not
/// be left looking busy; the craft sets a six-tick hold that [`basis::clock::Crossing`] already reads;
/// and the throw is a body's first position and velocity, [`basis::body::triangle`]'s spread with the
/// jar's three constants. What is *not* here is the recipe: which grid makes what is the game's recipe
/// data, not a generator, and the law reads it as a table when the lane that needs it lands.
pub mod crafter {
    use crate::basis::body::triangle;
    use crate::basis::clock::Cooldown;
    use crate::neighbor::Direction;
    use crate::shapes::Axis;
    use crate::Vec3;

    /// `CrafterBlock.neighborChanged` @0-128: the same edge as every other device, and the only one
    /// whose disarm writes two properties.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Edge {
        /// `@39-74`: `scheduleTick(pos, this, 4)` first, then `TRIGGERED=true` (flags `2`) and the
        /// block entity's own triggered bit — the entry is queued before the state is written.
        Arm { after: i32 },
        /// `@87-125`: `TRIGGERED=false` **and** `CRAFTING=false` (flags `2`); the block entity is
        /// cleared too. A crafter disarmed mid-craft drops the craft.
        Disarm,
        /// The field already agrees with its input.
        NoChange,
    }

    /// `CrafterBlock.neighborChanged` @0-128.
    #[inline]
    pub const fn edge(triggered: bool, has_signal: bool) -> Edge {
        match super::owes(triggered, has_signal) {
            false => Edge::NoChange,
            true if has_signal => Edge::Arm { after: super::CRAFTER.0 },
            true => Edge::Disarm,
        }
    }

    /// `CrafterBlock.dispenseFrom` @104-108: `setCraftingTicksRemaining(6)` — the craft is *shown*
    /// for six ticks.
    pub const CRAFTING_TICKS: i32 = 6;

    /// `CrafterBlockEntity.serverTick` @0-46: one less a tick, down to a pin at zero where nothing
    /// happens, and the tick that *lands* on the pin writes `CRAFTING=false`. That is `clock`'s
    /// cooldown — a step onto a pin that does nothing when it gets there — read for its arrival,
    /// which is why the crafter needs no clock of its own.
    pub const HOLD: Cooldown = Cooldown { step: -1, pin: 0 };

    /// One tick of the hold: cool it, and report the arrival. A value already on the pin (or past it)
    /// is the jar's `i < 0 -> return`: it does not move and nothing fires.
    pub fn hold(remaining: &mut i32) -> bool {
        let before = *remaining;
        HOLD.cool(remaining);
        before > HOLD.pin && *remaining == HOLD.pin
    }

    /// What one queued crafter tick does (`CrafterBlock.dispenseFrom` @0-235).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Craft {
        /// `@104-131`: the `CRAFTING` write and the hold's length. `None` is the fail path.
        pub crafting: Option<i32>,
        /// `@132-214`: the result thrown, and every non-empty remaining item after it.
        pub eject: bool,
        /// `@217-229`: the grid emptied.
        pub clear: bool,
        /// `@49-57`, `@94-103`: `levelEvent(1050)` and nothing else — no write, no throw, no clear.
        pub failed: bool,
    }

    /// `CrafterBlock.dispenseFrom` @0-235: a recipe is looked up on the nine seats; with no recipe, or
    /// a recipe that assembles nothing, the crafter only reports the failure to the client.
    #[inline]
    pub const fn craft(recipe: bool, result_empty: bool) -> Craft {
        let crafted = recipe && !result_empty;
        Craft {
            crafting: if crafted { Some(CRAFTING_TICKS) } else { None },
            eject: crafted,
            clear: crafted,
            failed: !crafted,
        }
    }

    /// One seat of the crafter, as its redstone read sees it (`CrafterBlockEntity.getRedstoneSignal`
    /// @0-43).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Slot {
        /// Empty and enabled: not counted.
        Empty,
        /// Holding a stack: counted.
        Filled,
        /// A slot the player disabled (`setSlotState`): counted, though it holds nothing.
        Disabled,
    }

    /// `CrafterBlockEntity.getRedstoneSignal` @0-43 is a **count** — of the seats that are filled or
    /// disabled, `0..=9` — and not the fill formula a container answers
    /// ([`super::comparator::container_analog_from_slots`]). A crafter and a chest with the same
    /// contents read different levels.
    pub fn analog(slots: impl IntoIterator<Item = Slot>) -> i32 {
        slots.into_iter().filter(|slot| !matches!(slot, Slot::Empty)).count() as i32
    }

    /// `FrontAndTop.front`, for the twelve orientations a crafter can hold, in the enum's order —
    /// which is `crafter`'s `orientation` property's value order
    /// (`engine/world/data/states.tsv:1185`). The front is the face the result is thrown through.
    pub const FRONTS: [(&str, Direction); 12] = [
        ("down_east", Direction::Down),
        ("down_north", Direction::Down),
        ("down_south", Direction::Down),
        ("down_west", Direction::Down),
        ("up_east", Direction::Up),
        ("up_north", Direction::Up),
        ("up_south", Direction::Up),
        ("up_west", Direction::Up),
        ("west_up", Direction::West),
        ("east_up", Direction::East),
        ("north_up", Direction::North),
        ("south_up", Direction::South),
    ];

    /// The front of an orientation's serialized name.
    pub fn front(orientation: &str) -> Option<Direction> {
        FRONTS.iter().find(|(known, _)| *known == orientation).map(|(_, front)| *front)
    }

    /// `CrafterBlock.dispenseItem` @167-297 with `DefaultDispenseItemBehavior.spawnItem` @0-166: the
    /// item is spawned centred on the cell, pushed `0.7` along the front, then dropped `0.125` for a
    /// vertical front and `0.15625` for a horizontal one; its velocity is `0.2 + 0.1 · draw` along the
    /// front, the jar's `triangle` spread of `0.0172275 · speed` on every axis, and `0.2` on `y`.
    ///
    /// Seven draws, in the jar's order: the speed's, then the two of each axis's triangle. `speed` is
    /// the jar's own argument — a crafter passes `6`.
    pub fn eject(center: Vec3, front: Direction, speed: i32, draws: [f64; 7]) -> (Vec3, Vec3) {
        let [step_x, step_y, step_z] = front.step();
        let mut at = Vec3::new(
            center.x + 0.7 * f64::from(step_x),
            center.y + 0.7 * f64::from(step_y),
            center.z + 0.7 * f64::from(step_z),
        );
        at.y -= if matches!(front.axis(), Axis::Y) { 0.125 } else { 0.15625 };
        let power = draws[0] * 0.1 + 0.2;
        let extent = 0.0172275 * f64::from(speed);
        let v = Vec3::new(
            f64::from(step_x) * power + triangle(extent, extent, [draws[1], draws[2]]),
            triangle(0.2, extent, [draws[3], draws[4]]),
            f64::from(step_z) * power + triangle(extent, extent, [draws[5], draws[6]]),
        );
        (at, v)
    }
}

/// `TargetBlock`: radial hit offset -> `1..=15`, `20`/`8`-tick reset pulse.
pub mod target {
    use crate::math;
    use crate::shapes::Axis;

    pub const ACTIVATION_TICKS_ARROWS: i32 = 20;
    pub const ACTIVATION_TICKS_OTHER: i32 = 8;

    /// `Mth.frac(double) @0-7`: `v - (double) Mth.lfloor(v)`.
    #[inline]
    fn frac(v: f64) -> f64 { v - (math::lfloor(v) as f64) }

    /// `TargetBlock.getRedstoneStrength @0-131`:
    /// `max(1, Mth.ceil(15.0 * Mth.clamp((0.5 - offset) / 0.5, 0.0, 1.0)))`.
    pub fn redstone_strength(hit_x: f64, hit_y: f64, hit_z: f64, face_axis: Axis) -> i32 {
        let d = (frac(hit_x) - 0.5).abs();
        let e = (frac(hit_y) - 0.5).abs();
        let f = (frac(hit_z) - 0.5).abs();
        let offset = match face_axis {
            Axis::Y => d.max(f),
            Axis::Z => d.max(e),
            Axis::X => e.max(f),
        };
        let ratio = ((0.5 - offset) / 0.5).clamp(0.0, 1.0);
        math::ceil(15.0 * ratio).max(1)
    }

}

/// `DaylightDetectorBlock`: effective sky brightness, sun angle `0.2` blend + cosine,
/// inverted `15 - i`, and `20`-tick cadence.
pub mod daylight {
    use crate::math;

    /// `DaylightDetectorBlock.updateSignalStrength @0-127`:
    /// `sky_brightness` is `Level.getEffectiveSkyBrightness(pos)` (`skyLight - skyDarken`),
    /// `sun_angle_deg` is `EnvironmentAttributes.SUN_ANGLE` in degrees.
    pub fn update_signal_strength(sky_brightness: i32, sun_angle_deg: f32, inverted: bool) -> i32 {
        let mut i = sky_brightness;
        let mut angle = sun_angle_deg * 0.017453292f32;
        if inverted {
            i = 15 - i;
        } else if i > 0 {
            let target = if angle < 3.1415927f32 {
                0.0f32
            } else {
                6.2831855f32
            };
            angle += (target - angle) * 0.2f32;
            i = math::round((i as f32) * math::cos(angle as f64));
        }
        i.clamp(0, 15)
    }

}

/// `DaylightDetectorBlock`'s schedule: the sun angles at which the output next changes, computed
/// forward once, and the emptiness that says nothing can happen until an edit.
///
/// The detector does not sense. At placement, and again at every edit that breaks its key, the law
/// marches `updateSignalStrength` forward through one full turn of the sun and hands back each
/// change as a cause. Between two changes the output is a constant, so there is nothing to poll;
/// and when the march finds no change at all the certificate is *empty*, which is the proof that
/// nothing happens for the whole turn.
///
/// The march steps one entry of the sine table, which is the primitive's own quantum: the level
/// cannot change between two steps without showing it at one of them. The cost is one turn's
/// entries, paid at placement and at each edit, never per tick.
pub mod daylight_schedule {
    use super::daylight::update_signal_strength;

    /// The angle domain a certificate covers: one full turn of the sun.
    pub const TURN_DEG: f32 = 360.0;
    /// The march's step: one entry of `sin.bin` (65,536 to the turn).
    pub const STEP_DEG: f32 = TURN_DEG / 65536.0;
    /// The most changes one turn can hold. A turn visits 16 levels at most, so 32 changes; the
    /// full-sky detector's turn is 30.
    pub const MAX_CHANGES: usize = 34;

    /// The facts a certificate is computed from: the sky's access and the weather's darken (the two
    /// `sky_brightness` is the difference of, kept apart so either edit is seen), and the block's
    /// own `inverted` property.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Key {
        pub sky_access: i32,
        pub darken: i32,
        pub inverted: bool,
    }

    impl Key {
        /// `Level.getEffectiveSkyBrightness(pos)`: `skyLight - skyDarken`.
        pub const fn brightness(self) -> i32 { self.sky_access - self.darken }
        pub fn strength(self, angle_deg: f32) -> i32 {
            update_signal_strength(self.brightness(), angle_deg, self.inverted)
        }
    }

    /// What ends a certificate. `Time` is the dimension's time row (the phase's origin and rate):
    /// the schedule still stands as the phase advances, because the next change is the one it
    /// already names. Any of the others re-derives it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Edit {
        /// The sky's access to the detector changed (a block placed or broken above it).
        SkyAccess,
        /// The weather's darken changed.
        Weather,
        /// The dimension's time row changed.
        Time,
        /// The block's own state changed (`inverted`, or the block replaced).
        State,
    }

    /// One change of the output: the sun angle at which it happens, and the level it changes to.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Change {
        pub angle_deg: f32,
        pub level: i32,
    }

    /// The schedule: every change in the turn ahead, in order. Empty is a proof, not a gap.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Certificate {
        pub key: Key,
        changes: [Change; MAX_CHANGES],
        len: usize,
    }

    impl Certificate {
        pub fn changes(&self) -> &[Change] { &self.changes[..self.len] }
        /// The next cause to enqueue; `None` when the certificate is empty.
        pub fn next(&self) -> Option<Change> { self.changes().first().copied() }
        pub fn is_empty(&self) -> bool { self.len == 0 }
        /// Whether the schedule still stands under `edit`.
        pub fn survives(&self, edit: Edit) -> bool { edit == Edit::Time }
        /// The level the output holds at `angle_deg`, which is also the one the turn returns to.
        pub fn level_at(&self, angle_deg: f32) -> i32 { self.key.strength(angle_deg) }
    }

    /// Computes the schedule forward from `from_deg` over one turn, one sine-table entry apart.
    pub fn schedule(key: Key, from_deg: f32) -> Certificate {
        let mut changes = [Change { angle_deg: 0.0, level: 0 }; MAX_CHANGES];
        let mut len = 0;
        let mut level = key.strength(from_deg);
        for i in 1..=65536u32 {
            let angle = wrap_turn(from_deg + (i as f32) * STEP_DEG);
            let next = key.strength(angle);
            if next != level {
                debug_assert!(len < MAX_CHANGES, "daylight: more changes than a turn can hold");
                changes[len] = Change { angle_deg: angle, level: next };
                len += 1;
                level = next;
            }
        }
        Certificate { key, changes, len }
    }

    /// The next change only; `None` when the certificate is empty.
    pub fn next_change(key: Key, from_deg: f32) -> Option<Change> { schedule(key, from_deg).next() }

    pub(crate) fn wrap_turn(mut angle: f32) -> f32 {
        while angle >= TURN_DEG { angle -= TURN_DEG; }
        while angle < 0.0 { angle += TURN_DEG; }
        angle
    }
}

/// The three openables — a door, a fence gate and a trapdoor — as three rows of one write: a
/// `POWERED` field, an `OPEN` field, and three causes, a hand, a wind charge and a signal.
///
/// The signal cause is not here: it is `crate::interact::openable_events`, the row that plays the
/// sound (one `nextFloat` for the pitch, [`sound_pitch`]), writes `POWERED = OPEN` with
/// [`SIGNAL_FLAGS`] and owes the trapdoor's water tick. This module carries what that row does not:
/// the placement's `POWERED = OPEN`, the door's two-cell survival, the hand's write with
/// [`HAND_FLAGS`], the gate's `IN_WALL` and re-facing, and the wind-charge edge whose flags are the
/// class's own (`10` through `setOpen`, `2` through `toggle`, `3` through `setBlockAndUpdate`).
///
/// The wind charge is where the classes stop being one row: a door's is gated on
/// `type.canOpenByWindCharge` and on the lower half, a trapdoor's on the same set flag, a gate's on
/// neither.
pub mod openable {

    /// `DoorBlock.useWithoutItem @28` and `FenceGateBlock.useWithoutItem @34`: a hand's write sets
    /// `OPEN` with flags `10` — neighbours and clients, no shape update. `DoorBlock.setOpen @45`
    /// (a wind charge, an entity) uses the same number.
    pub const HAND_FLAGS: i32 = 10;
    /// `DoorBlock.neighborChanged @156` and `TrapDoorBlock.neighborChanged @93`: a signal's write sets
    /// `POWERED` (and `OPEN`) with flags `2` — the write `crate::interact::openable_events` makes,
    /// read here only because a trapdoor's hand path reuses it.
    pub const SIGNAL_FLAGS: i32 = 2;
    /// `FenceGateBlock.onExplosionHit @66` is `setBlockAndUpdate`, which is flag `3`.
    pub const WIND_FLAGS: i32 = SET_AND_UPDATE_FLAGS;
    /// `Level.setBlockAndUpdate` is `setBlock(..., 3)`: the flag `DoorBlock.setPlacedBy @18` and
    /// `FenceGateBlock.onExplosionHit @66` both pass.
    pub const SET_AND_UPDATE_FLAGS: i32 = 3;

    /// `DoorBlock.playSound @28-46`, `TrapDoorBlock.playSound @30-43` and
    /// `FenceGateBlock.useWithoutItem @147-161`: `0.1f * nextFloat + 0.9f` — one draw of the level's
    /// random, taken on both sides, which is why the trace can read a change's price.
    #[inline]
    pub fn sound_pitch(draw: f32) -> f32 { draw * 0.1f32 + 0.9f32 }

    /// `DoorBlock`.
    pub mod door {
        use super::HAND_FLAGS;

        /// `DoorBlock.getStateForPlacement @36-60, @93-118`: `POWERED` and `OPEN` are one bit,
        /// `hasNeighborSignal(pos) || hasNeighborSignal(above)`. Placement is always the lower half
        /// (`HALF = LOWER @121-127`), so the second read is the cell the door is about to fill; the
        /// jar's `null` branch (no room above, or the world's top) is the placement's own refusal.
        #[inline]
        pub const fn placed(has_signal: bool, has_signal_above: bool) -> (bool, bool) {
            let flag = has_signal || has_signal_above;
            (flag, flag)
        }

        /// `DoorBlock.setPlacedBy @18`: the upper half is `setBlockAndUpdate` — flag `3`.
        pub const UPPER_FLAGS: i32 = super::SET_AND_UPDATE_FLAGS;

        /// `DoorBlock.canSurvive @0-47`: the lower half stands on a face sturdy upward, the upper half
        /// on its own lower half and nothing else.
        #[inline]
        pub const fn can_survive(lower: bool, below_sturdy_up: bool, below_is_this_door: bool) -> bool {
            if lower { below_sturdy_up } else { below_is_this_door }
        }

        /// `DoorBlock.useWithoutItem @0-82`: a hand that cannot open the class (`type.canOpenByHand()`
        /// is false for iron) is refused before anything is written; otherwise `OPEN` cycles and the
        /// write is [`HAND_FLAGS`].
        #[inline]
        pub const fn hand(can_open_by_hand: bool, open: bool) -> Option<(bool, i32)> {
            if !can_open_by_hand {
                return None;
            }
            Some((!open, HAND_FLAGS))
        }

        /// `DoorBlock.onExplosionHit @0-81`: a wind charge opens the **lower** half of a door it may
        /// touch, through `setOpen(..., !OPEN) @49-67`, so a door already open closes. The upper half
        /// is skipped; its own `updateShape` follows its pair.
        #[inline]
        pub const fn wind_charge_open(
            can_trigger_blocks: bool,
            lower: bool,
            can_open_by_wind_charge: bool,
            powered: bool,
            open: bool,
        ) -> Option<(bool, i32)> {
            if !(can_trigger_blocks && lower && can_open_by_wind_charge && !powered) {
                return None;
            }
            Some((!open, HAND_FLAGS))
        }
    }

    /// `FenceGateBlock`.
    pub mod fence_gate {
        use super::{HAND_FLAGS, WIND_FLAGS};
        use crate::neighbor::Direction;
        use crate::shapes::Axis;

        /// What a gate is placed as: `FenceGateBlock.getStateForPlacement @17-170` writes `OPEN`,
        /// `POWERED` (one bit, `@128-164`) and `IN_WALL` (`@156-167`).
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct Placed {
            pub open: bool,
            pub powered: bool,
            pub in_wall: bool,
        }

        /// `FenceGateBlock.getStateForPlacement @17-170`: the signal is the gate's, and a wall beside
        /// the gate's own axis buries it — `axis == Z` reads west and east (`@30-68`), `axis == X`
        /// north and south (`@68-103`), and any other axis is never in a wall.
        #[inline]
        pub const fn placed(
            has_signal: bool,
            facing_axis: Axis,
            west: bool,
            east: bool,
            north: bool,
            south: bool,
        ) -> Placed {
            let in_wall = match facing_axis {
                Axis::Z => west || east,
                Axis::X => north || south,
                Axis::Y => false,
            };
            Placed { open: has_signal, powered: has_signal, in_wall }
        }

        /// `FenceGateBlock.useWithoutItem @0-189`: an open gate closes; a closed one opens, and turns
        /// to face the player when the player stands on its far side (`FACING == player.dir.opposite`
        /// `@50-77`). Both writes are [`HAND_FLAGS`].
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct Hand {
            pub open: bool,
            pub facing: Direction,
            pub flags: i32,
        }

        #[inline]
        pub const fn hand(open: bool, facing: Direction, player_dir: Direction) -> Hand {
            if open {
                return Hand { open: false, facing, flags: HAND_FLAGS };
            }
            let facing = if (facing as u8) == (player_dir.opposite() as u8) { player_dir } else { facing };
            Hand { open: true, facing, flags: HAND_FLAGS }
        }

        /// `FenceGateBlock.onExplosionHit @0-151`: the wind charge's row is **not** gated on
        /// `canOpenByWindCharge` — the jar reads `canTriggerBlocks` and `POWERED` only (`@10-25`) —
        /// and it toggles `OPEN` with `setBlockAndUpdate` ([`WIND_FLAGS`]).
        #[inline]
        pub const fn wind_charge_open(
            can_trigger_blocks: bool,
            powered: bool,
            open: bool,
        ) -> Option<(bool, i32)> {
            if !can_trigger_blocks || powered {
                return None;
            }
            Some((!open, WIND_FLAGS))
        }
    }

    /// `TrapDoorBlock`.
    pub mod trapdoor {
        use super::SIGNAL_FLAGS;

        /// One toggle (`TrapDoorBlock.toggle @0-75`): `OPEN` cycles with [`SIGNAL_FLAGS`], and a
        /// waterlogged trapdoor owes the water's tick
        /// ([`crate::world_hooks::WATER_TICK_DELAY`]) before it plays its sound.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct Toggle {
            pub open: bool,
            pub flags: i32,
            pub water_tick: Option<u32>,
        }

        #[inline]
        pub fn toggle(open: bool, waterlogged: bool) -> Toggle {
            Toggle {
                open: !open,
                flags: SIGNAL_FLAGS,
                water_tick: waterlogged.then_some(crate::world_hooks::WATER_TICK_DELAY),
            }
        }

        /// `TrapDoorBlock.useWithoutItem @0-26`: a hand that cannot open the class is refused, and
        /// otherwise the same [`toggle`] runs — a hand write and a signal write differ in who asked,
        /// not in the flags, because `toggle` carries the only pair the class writes.
        #[inline]
        pub const fn hand(can_open_by_hand: bool) -> bool { can_open_by_hand }

        /// `TrapDoorBlock.onExplosionHit @0-55`: a wind charge toggles a trapdoor that is not powered
        /// and whose set allows it.
        #[inline]
        pub const fn wind_charge_toggles(
            can_trigger_blocks: bool,
            can_open_by_wind_charge: bool,
            powered: bool,
        ) -> bool {
            can_trigger_blocks && can_open_by_wind_charge && !powered
        }
    }
}

/// `LecternBlock`: a cell with one redstone property — `POWERED` — held for two ticks after a page
/// turns, answering upward with it, and to a comparator with the page it stands open at.
///
/// The odd read in the class is its direct signal's face: `updateBelow` (`@0-34`) notifies the cell
/// **below**, but `getDirectSignal @0-30` compares the query against `Direction.UP` (`@2`), so the
/// pulse leaves through the top and a comparator under the lectern reads `0` through the block.
pub mod lectern {
    use crate::neighbor::Direction;

    /// `LecternBlock.PAGE_CHANGE_IMPULSE_TICKS` (`<clinit> @15`: `bipush 2`), read as
    /// [`super::LECTERN`]'s delay so the constant and the entry cannot drift.
    pub const PULSE_TICKS: i32 = super::LECTERN.0;
    /// `LecternBlock.signalPageChange @17-23`: `levelEvent(1043, pos, 0)`, after the schedule.
    pub const PAGE_CHANGE_EVENT: i32 = 1043;
    /// `LecternBlock.changePowered @16`: `setBlock(..., 3)`.
    pub const WRITE_FLAGS: i32 = 3;

    /// What one half of the pulse writes.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Pulse {
        pub powered: bool,
        pub flags: i32,
        /// The tick the same row queues; `None` for the tick that lands it.
        pub after: Option<i32>,
        /// The client event the write announces; `None` on the landing tick.
        pub level_event: Option<i32>,
    }

    /// `LecternBlock.signalPageChange @0-26`, in the jar's order: `changePowered(true)` (the write,
    /// then `updateBelow`), `scheduleTick(pos, this, 2)`, `levelEvent(1043)`.
    #[inline]
    pub const fn signal_page_change() -> Pulse {
        Pulse {
            powered: true,
            flags: WRITE_FLAGS,
            after: Some(PULSE_TICKS),
            level_event: Some(PAGE_CHANGE_EVENT),
        }
    }

    /// `LecternBlock.tick @0-4`: the queued tick clears `POWERED` with the same flags and the same
    /// `updateBelow`, and nothing else.
    #[inline]
    pub const fn tick() -> Pulse {
        Pulse { powered: false, flags: WRITE_FLAGS, after: None, level_event: None }
    }

    /// `LecternBlock.ownSignal @0-22`: `POWERED ? 15 : 0`.
    #[inline]
    pub const fn own_signal(powered: bool) -> i32 { super::binary_signal(powered) as i32 }

    /// `LecternBlock.getDirectSignal @0-30`: the pulse on the **up** face only.
    #[inline]
    pub const fn get_direct_signal(powered: bool, query: Direction) -> i32 {
        super::signal_on_face(super::binary_signal(powered), Direction::Up, query) as i32
    }

    /// `LecternBlockEntity.getRedstoneSignal @0-46`:
    /// `Mth.floor(page / (pageCount - 1) * 14.0f) + (hasBook ? 1 : 0)`, with the factor `1.0f` when
    /// the book holds one page or none (`@0-25`), so page `0` of a one-page book reads `15`.
    pub fn page_signal(page: i32, page_count: i32, has_book: bool) -> i32 {
        let ratio = if page_count > 1 { page as f32 / (page_count - 1) as f32 } else { 1.0f32 };
        crate::math::floor_f32(ratio * 14.0f32) + i32::from(has_book)
    }

    /// `LecternBlock.getAnalogOutputSignal @0-45`: `HAS_BOOK` gates the block entity's read, so a
    /// lectern without a book answers `0` however its page stands.
    #[inline]
    pub fn analog_output(has_book: bool, page: i32, page_count: i32) -> i32 {
        if has_book { page_signal(page, page_count, has_book) } else { 0 }
    }

    /// `LecternBlock.resetBookState @0-59`: `POWERED=false` and `HAS_BOOK` written together with flags
    /// `3`, then `BLOCK_CHANGE` and `updateBelow`. The answer is the pair the state carries.
    #[inline]
    pub const fn reset_book_state(has_book: bool) -> (bool, bool) { (false, has_book) }
}

/// `LightningRodBlock`: a rod is a strike's memory — eight ticks of `POWERED`, announced through the
/// cell it hangs on, and a signal that leaves on its own `FACING` face.
pub mod lightning_rod {
    use crate::neighbor::Direction;

    /// `LightningRodBlock.ACTIVATION_TICKS` (`<clinit> @9`), read as [`super::LIGHTNING_ROD`].
    pub const ACTIVATION_TICKS: i32 = super::LIGHTNING_ROD.0;
    /// `LightningRodBlock.RANGE` (`<clinit> @11`): how far a rod reaches for a strike.
    pub const RANGE: i32 = 128;
    /// `LightningRodBlock.onLightningStrike @36-57`: `levelEvent(3002 + FACING.getAxis().ordinal())`.
    pub const STRIKE_EVENT: i32 = 3002;
    /// The write both ends use: `setBlock(..., 3)` (`@16`, `tick @16`).
    pub const WRITE_FLAGS: i32 = 3;

    /// What one end of the strike writes.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Strike {
        pub powered: bool,
        pub flags: i32,
        /// The neighbours announced: `pos.relative(FACING.getOpposite())` (`@0-33`).
        pub announced: Direction,
        /// The level event, `3002 + FACING.axis.ordinal()` (`@36-57`).
        pub level_event: i32,
        /// The rod's own 8-tick tick.
        pub after: Option<i32>,
    }

    /// `LightningRodBlock.onLightningStrike @0-60`: `POWERED=true` with flags `3`, `updateNeighbours`,
    /// `scheduleTick(pos, this, 8)`, `levelEvent(3002 + axis)`.
    #[inline]
    pub const fn strike(facing: Direction) -> Strike {
        Strike {
            powered: true,
            flags: WRITE_FLAGS,
            announced: facing.opposite(),
            level_event: STRIKE_EVENT + facing.axis() as i32,
            after: Some(ACTIVATION_TICKS),
        }
    }

    /// `LightningRodBlock.tick @0-25`: `POWERED=false` with flags `3`, then the same announcement.
    #[inline]
    pub const fn tick(facing: Direction) -> Strike {
        Strike {
            powered: false,
            flags: WRITE_FLAGS,
            announced: facing.opposite(),
            level_event: 0,
            after: None,
        }
    }

    /// `LightningRodBlock.onPlace @13-51`: a rod placed already powered queues the clear it lost when
    /// it was broken, unless the queue still holds it.
    #[inline]
    pub const fn on_place(powered: bool, has_scheduled_tick: bool) -> Option<i32> {
        if powered && !has_scheduled_tick { Some(ACTIVATION_TICKS) } else { None }
    }

    /// `LightningRodBlock.affectNeighborsAfterRemoval @0-23`: a powered rod announces its cell when it
    /// goes, because the neighbours no longer see it.
    #[inline]
    pub const fn removal_announces(powered: bool) -> bool { powered }

    /// `LightningRodBlock.ownSignal @0-22`: `POWERED ? 15 : 0`, on every face.
    #[inline]
    pub const fn own_signal(powered: bool) -> i32 { super::binary_signal(powered) as i32 }

    /// `LightningRodBlock.getDirectSignal @0-32`: the strike's `15` on `FACING` and nowhere else.
    #[inline]
    pub const fn get_direct_signal(powered: bool, facing: Direction, query: Direction) -> i32 {
        super::signal_on_face(super::binary_signal(powered), facing, query) as i32
    }
}

/// `BellBlock` and the phase its block entity holds: a bell is rung by a hand, a projectile, a wind
/// charge or a rising `POWERED`, and it is the phase — fifty shaking ticks, a search after five, a
/// resonation of forty — that a bot hears.
pub mod bell {
    use crate::neighbor::Direction;

    /// `BellBlockEntity.DURATION` (`<clinit> @3`): how long a ring shakes.
    pub const RING_TICKS: i32 = 50;
    /// `BellBlockEntity.TICKS_BEFORE_RESONATION` (`<clinit> @11`): the first search.
    pub const RESONATE_AFTER: i32 = 5;
    /// `BellBlockEntity.MAX_RESONATION_TICKS` (`<clinit> @9`): the resonation's length.
    pub const RESONATION_TICKS: i32 = 40;
    /// `BellBlockEntity.MIN_TICKS_BETWEEN_SEARCHES` (`<clinit> @7`) and its two radii (`@13`, `@15`).
    pub const SEARCH_INTERVAL: i32 = 60;
    pub const SEARCH_RADIUS: i32 = 48;
    pub const HEAR_RADIUS: i32 = 32;
    /// `BellBlockEntity.GLOW_DURATION` (`<clinit> @5`): how long the raiders the server glows stay so.
    pub const GLOW_TICKS: i32 = 60;
    /// `BellBlock.isProperHit @11-15`: the hit's height above the bell's own `y`.
    pub const PROPER_HIT_Y: f64 = 0.812_399_983_406_066_9;
    /// `BellBlock.neighborChanged @55` and `@16` (`setBlock(..., 3)` on both edges).
    pub const WRITE_FLAGS: i32 = 3;
    /// `BellBlock.EVENT_BELL_RING` (`@21`): the block event `onHit` queues.
    pub const RING_EVENT: i32 = 1;

    /// `BellAttachType`'s four rows, in the enum's order — the order the state's property value uses.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Attachment {
        Floor,
        Ceiling,
        SingleWall,
        DoubleWall,
    }

    /// `BellBlock.neighborChanged @0-60`: `flag = hasNeighborSignal`; on a disagreement a rise rings
    /// (`attemptToRing(null, ...) @25-37`, which only the server does) and `POWERED` is written with
    /// flags `3`. The ring is queued **before** the write, so a watcher sees the block event first.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Edge {
        pub ring: bool,
        pub powered: bool,
        pub flags: i32,
    }

    #[inline]
    pub const fn neighbor_changed(powered: bool, has_signal: bool) -> Option<Edge> {
        if !super::owes(powered, has_signal) {
            return None;
        }
        Some(Edge { ring: has_signal, powered: has_signal, flags: WRITE_FLAGS })
    }

    /// `BellBlock.onExplosionHit @2-17`: a wind charge that may trigger blocks rings the bell, and then
    /// the block breaks as any block does.
    #[inline]
    pub const fn explosion_rings(can_trigger_blocks: bool) -> bool { can_trigger_blocks }

    /// `BellBlock.isProperHit @0-129`: a hit is proper when it does not come from above
    /// (`hit_dir.axis() != Y`), lands no higher than [`PROPER_HIT_Y`] above the bell's `y`, and
    /// reaches the bell's face — the floor's and the ceiling's answer by axis, the wall's by the
    /// opposite of it, and a ceiling bell takes any hit that passes the height.
    #[inline]
    pub fn proper_hit(
        attachment: Attachment,
        facing: Direction,
        hit_dir: Direction,
        hit_y_offset: f64,
    ) -> bool {
        if hit_dir.axis() == crate::shapes::Axis::Y || !(hit_y_offset <= PROPER_HIT_Y) {
            return false;
        }
        match attachment {
            Attachment::Floor => facing.axis() == hit_dir.axis(),
            Attachment::Ceiling => true,
            Attachment::SingleWall | Attachment::DoubleWall => facing.axis() != hit_dir.axis(),
        }
    }

    /// The bell's own phase (`BellBlockEntity`), the fields the jar keeps between ticks: `shaking`,
    /// `ticks`, `resonating`, `resonation_ticks` and the face that was struck.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Ring {
        pub shaking: bool,
        pub ticks: i32,
        pub resonating: bool,
        pub resonation_ticks: i32,
        pub click_direction: Option<Direction>,
    }

    /// What one tick of the phase reports.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RingTick {
        /// `@36-81`: the search ran, found raiders, and the resonation started (`BELL_RESONATE`).
        pub resonated: bool,
        /// `@110-127`: the resonation reached [`RESONATION_TICKS`], so the end action ran
        /// (`makeRaidersGlow` on the server, `showBellParticles` on the client) and the flag cleared.
        pub ended: bool,
    }

    impl Ring {
        /// `BellBlockEntity.onHit @0-50` and `triggerEvent @0-33` (event `1`, the one `onHit` queues):
        /// the struck face is kept, `resonation_ticks` and `ticks` restart, and the bell shakes. The jar
        /// queues the block event, so a caller plays this where the event lands — the tick after the
        /// hit.
        pub fn hit(&mut self, struck: Direction) {
            self.click_direction = Some(struck);
            self.resonation_ticks = 0;
            self.ticks = 0;
            self.shaking = true;
        }

        /// `BellBlockEntity.tick @0-128`, one tick of the phase. `raiders_nearby` is the search's
        /// answer — `areRaidersNearby` over the entities `updateEntities @189-263` gathered once per
        /// [`SEARCH_INTERVAL`] inside [`SEARCH_RADIUS`].
        pub fn tick(&mut self, raiders_nearby: bool) -> RingTick {
            if self.shaking {
                self.ticks += 1;
            }
            if self.ticks >= RING_TICKS {
                self.shaking = false;
                self.ticks = 0;
            }
            let mut answer = RingTick::default();
            if self.ticks >= RESONATE_AFTER && self.resonation_ticks == 0 && raiders_nearby {
                self.resonating = true;
                answer.resonated = true;
            }
            if self.resonating {
                if self.resonation_ticks < RESONATION_TICKS {
                    self.resonation_ticks += 1;
                } else {
                    answer.ended = true;
                    self.resonating = false;
                }
            }
            answer
        }
    }
}

/// `DetectorRailBlock`'s redstone reads, the half `crate::block_hooks`' press machinery does not
/// carry: what a neighbour and a comparator see of a pressed rail.
pub mod detector_rail {
    use crate::neighbor::Direction;

    /// `DetectorRailBlock.PRESSED_CHECK_PERIOD` (`<clinit> @9`) is the `20` `crate::sensors` states
    /// as the rail's `press`, read from that row so the two cannot drift.
    pub const PRESSED_CHECK_PERIOD: i32 = match crate::sensors::DETECTOR_RAIL.press {
        Some(press) => press as i32,
        None => 20,
    };

    /// `DetectorRailBlock.ownSignal @0-22`: `POWERED ? 15 : 0`, on every face.
    #[inline]
    pub const fn own_signal(powered: bool) -> i32 { super::binary_signal(powered) as i32 }

    /// `DetectorRailBlock.getDirectSignal @0-28`: the pressed rail's `15` on its **up** face only, so a
    /// wire beside it reads the block's signal and not its direct one.
    #[inline]
    pub const fn get_direct_signal(powered: bool, query: Direction) -> i32 {
        super::signal_on_face(super::binary_signal(powered), Direction::Up, query) as i32
    }

    /// What a pressed rail carries, if anything: `getAnalogOutputSignal @0-98` reads a command cart's
    /// success count first, then a container cart's fill, and answers `0` for anything else.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Cargo {
        /// Nothing in `getSearchBB`, or a cart that is neither a command block nor a container.
        None,
        /// `MinecartCommandBlock.getCommandBlock().getSuccessCount()` — a raw count, not a `0..=15`.
        Command { success_count: i32 },
        /// `AbstractContainerMenu.getRedstoneSignalFromContainer(cart)` — a `0..=15` level.
        Container { level: i32 },
    }

    /// `DetectorRailBlock.getAnalogOutputSignal @0-98`: `POWERED` gates the read, a command cart's
    /// success count wins, a container's fill is second, and nothing else answers `0`.
    #[inline]
    pub const fn analog_output(powered: bool, cargo: Cargo) -> i32 {
        if !powered {
            return 0;
        }
        match cargo {
            Cargo::None => 0,
            Cargo::Command { success_count } => success_count,
            Cargo::Container { level } => level,
        }
    }
}

#[cfg(test)]
mod daylight_certificate {
    use super::daylight::update_signal_strength;
    use super::daylight_schedule::*;

    fn from_bits(s: &str) -> f32 { f64::from_bits(u64::from_str_radix(s, 16).unwrap()) as f32 }

    /// `engine/law/tests/data/daylight.tsv`: the certificate, re-derived from `sin.bin` and the
    /// Mojang expression rather than from the code under test.
    #[test]
    fn witnessed_daylight_certificate() {
        let mut count = 0usize;
        for (line, row) in include_str!("../tests/data/daylight.tsv").lines().enumerate() {
            if row.starts_with('#') || row.trim().is_empty() { continue; }
            let c: Vec<&str> = row.split('\t').collect();
            assert_eq!(c.len(), 8, "line {line}: eight columns");
            let key = Key { sky_access: c[0].parse().unwrap(), darken: c[1].parse().unwrap(), inverted: c[2] == "1" };
            let from = from_bits(c[3]);
            let expected: usize = c[4].parse().unwrap();
            let certificate = schedule(key, from);
            assert_eq!(certificate.key, key, "line {line} key");
            assert_eq!(certificate.changes().len(), expected, "line {line} count from {from} deg");
            match (certificate.next(), c[5]) {
                (None, "-") => {}
                (None, angle) => panic!("line {line}: empty certificate, row says {angle}"),
                (Some(change), "-") => panic!("line {line}: certificate starts at {}, row says empty", change.angle_deg),
                (Some(change), angle) => {
                    assert_eq!(change.angle_deg.to_bits(), from_bits(angle).to_bits(), "line {line} first angle");
                    assert_eq!(change.level, c[6].parse::<i32>().unwrap(), "line {line} first level");
                    assert_eq!(change.level, key.strength(change.angle_deg), "line {line}: the level it changes to");
                }
            }
            let held = certificate.changes().last().map_or(key.strength(from), |change| change.level);
            assert_eq!(held, c[7].parse::<i32>().unwrap(), "line {line} last level");
            for change in certificate.changes() {
                let before = wrap_turn(change.angle_deg - STEP_DEG);
                assert_ne!(key.strength(before), change.level, "line {line}: no change at {} deg", change.angle_deg);
            }
            count += 1;
        }
        assert_eq!(count, 29, "daylight certificate rows");
    }

    /// The schedule is the tick law: stepping the angle one entry at a time never disagrees with
    /// it, and an empty certificate means one level for the whole turn.
    #[test]
    fn certificate_agrees_with_the_strength_law() {
        for sky_access in 0..=15 {
            for inverted in [false, true] {
                let key = Key { sky_access, darken: 0, inverted };
                let from = 17.5f32;
                let certificate = schedule(key, from);
                let mut level = key.strength(from);
                let mut seen = 0;
                for i in 1..=65536u32 {
                    let angle = wrap_turn(from + (i as f32) * STEP_DEG);
                    let next = key.strength(angle);
                    if next != level {
                        assert_eq!(certificate.changes()[seen].level, next, "sky {sky_access} inverted {inverted} at {angle} deg");
                        seen += 1;
                        level = next;
                    }
                }
                assert_eq!(seen, certificate.changes().len(), "sky {sky_access} inverted {inverted}");
                assert_eq!(certificate.is_empty(), seen == 0);
            }
        }
    }

    /// A certificate is broken by an edit to its key and by nothing else; the phase advancing is
    /// what the schedule already answers.
    #[test]
    fn only_the_phase_advance_keeps_a_certificate() {
        let certificate = schedule(Key { sky_access: 15, darken: 0, inverted: false }, 0.0);
        assert!(!certificate.is_empty());
        assert!(certificate.survives(Edit::Time));
        for edit in [Edit::SkyAccess, Edit::Weather, Edit::State] {
            assert!(!certificate.survives(edit), "{edit:?} re-derives the schedule");
        }
        let dark = schedule(Key { sky_access: 0, darken: 0, inverted: false }, 0.0);
        assert!(dark.is_empty());
        assert_eq!(dark.level_at(0.0), update_signal_strength(0, 0.0, false));
        let inverted_full = schedule(Key { sky_access: 15, darken: 0, inverted: true }, 0.0);
        assert!(inverted_full.is_empty());
        assert_eq!(inverted_full.level_at(123.0), 0);
        assert!(schedule(Key { sky_access: 15, darken: 15, inverted: false }, 0.0).is_empty());
    }
}

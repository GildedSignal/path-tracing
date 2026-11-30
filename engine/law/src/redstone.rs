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
//! | `comparator` | `cell` + `clock` | the analog read; `COMPARATOR`'s priority |
//! | `copper_bulb` | `clock` | a crossing whose delay is zero |
//! | `target` | `ray` + `clock` | the hit's radial offset; `20` / `8` |
//! | `daylight` | `clock` + `cell` | the sun's phase; the level map |
//!
//! `LevelTicks` scheduling and neighbor-update drain ordering live in `crate::ticks` and
//! `crate::neighbor`; the wheel these crossings are placed on is `crate::certificate`.

pub use crate::ticks::TickPriority;

pub(crate) const fn binary_signal(active: bool) -> u8 {
    if active { 15 } else { 0 }
}

/// The one test a redstone field makes: `true` when the field and what feeds it disagree, which is
/// exactly when a crossing is owed. Five rules are rows of this one predicate and a delay — the
/// repeater's arm and its landing, the observer's arm, the dispenser's edge, the copper bulb's
/// flip, and the torch (which reads its input inverted) — and they differ in the delay, the
/// priority, and whether the write is held, and in nothing else.
#[inline]
pub const fn owes(field: bool, input: bool) -> bool {
    field != input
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
/// toggle) and `TORCH_RESTART` (a burnt-out torch). The repeater's delay is its own setting
/// (`repeater_game_delay`), so its two entries are built at the call: its neighbor tick from
/// `DIODE_PRIORITY`, its pulse-hold at `VERY_HIGH` (`@95-111`).
pub const OBSERVER: Delay = (2, TickPriority::Normal);
pub const DISPENSER: Delay = (4, TickPriority::Normal);
pub const COMPARATOR: [Delay; 2] = [(2, TickPriority::Normal), (2, TickPriority::High)];
pub const TORCH: Delay = (2, TickPriority::Normal);
pub const TORCH_RESTART: Delay = (160, TickPriority::Normal);

/// `RepeaterBlock.getDelay` (`@0-15`): `DELAY * 2` game ticks (setting `1..=4` → `2..=8`).
#[inline]
pub const fn repeater_game_delay(delay_setting: i32) -> i32 {
    delay_setting * 2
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

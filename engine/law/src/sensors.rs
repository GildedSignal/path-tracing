//! The sensor cell: a bounded integer field that a trigger set sets, announced through the cell it
//! is attached to, and released by the one tick it owes.
//!
//! Six behaviours are one row each here, and today they are written in five files: the pressure
//! plate, the button and the tripwire (`world_hooks`), the observer and the daylight detector
//! (`redstone`), the target (`redstone::target`), and the detector rail (`block_hooks`). What
//! separates them is data — a trigger set, a map, a face, an announcement, two delays, two flags —
//! and never a case. Everything a row states is the jar's or the port's, named at the row; the
//! witness (`tests/sensors_witness.rs`) reads those same jar tables back and re-derives every column.
//!
//! | row | trigger set | count → field | face | announces | press / release | flags |
//! |---|---|---|---|---|---|---|
//! | plate | bodies in `TOUCH_AABB` | `> 0 ? 15 : 0`, or `ceil(n/max*15)` | `Up` | block below | 20 / 10, – | 2 |
//! | button | a click, or arrows in its shape | `> 0 ? 15 : 0` | connected | attached cell | 20 or 30 / – | 3 |
//! | tripwire wire | bodies in its shape | `> 0 ? 15 : 0` | every (0) | — | 10 / **0** | 3 |
//! | tripwire hook | a run of ≤ 41 cells on `FACING` | any armed wire | `FACING` | attached cell | 10 / – | 3 |
//! | observer | the cell on `FACING` changed | `> 0 ? 15 : 0` | every | the output cell | 2 / 2 | 2 |
//! | daylight detector | the sky | a level 0..=15 | every | — | – / – | not ported |
//! | target (arrow) | a hit's radial offset | `1..=15` | every | — | 20 / – | 3 |
//! | target (other) | a hit's radial offset | `1..=15` | every | — | 8 / – | 3 |
//! | detector rail | minecarts in `getSearchBB` | `> 0 ? 15 : 0` | every | block below | 20 / – | 3 |
//!
//! The two parameters that make one table hold all of them are `release` and `support`: a falling
//! field owes its own tick (the wire's delay-0 echo, the observer's 2) and a rising one re-reads
//! itself on `press` (the plate's 20, the rail's 20); the announcement is the cell the block is
//! attached to, whether that is the block below (plate, rail) or the cell the state names (button,
//! hook). A row that announces neither states `support: None` and keeps its own announcement.

use crate::interact::{direct, Direction, Power};

/// What a sensor cell counts. The geometry is the caller's — a box needs a shape in level space and
/// a run needs a direction — so the row states only which kind it reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sense {
    /// Bodies meeting a box in the cell's own space: `TOUCH_AABB` (plate), the button's shape, a
    /// rail's `getSearchBB`, the wire's shape.
    Box,
    /// A ray of `1..42` cells along one direction, folded to one answer (the tripwire hook).
    Run,
    /// The single cell on `FACING`: a neighbour change there, nothing else (the observer).
    Neighbour,
    /// The sky: an effective brightness and a sun angle (the daylight detector).
    Sky,
}

/// The bound on the field, and how a count becomes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Map {
    /// `count > 0 ? 15 : 0`.
    Binary,
    /// `Mth.ceil((float) min(count, max) / (float) max * 15.0F)` — the weighted plate's weight.
    Weighted { max: i32 },
    /// The trigger already is the level, clamped to `0..=15` (the detector's brightness, the
    /// target's strength).
    Level,
}

impl Map {
    /// The field this map makes of a trigger count.
    pub fn of(self, trigger: i32) -> u8 {
        match self {
            Self::Binary => {
                if trigger > 0 { 15 } else { 0 }
            }
            Self::Level => trigger.clamp(0, 15) as u8,
            Self::Weighted { max } => {
                let i = if trigger < max { trigger } else { max };
                if i > 0 {
                    let f = (max.min(i) as f32) / (max as f32);
                    (f * 15.0f32).ceil() as u8
                } else {
                    0
                }
            }
        }
    }
}

/// The face a row's signal leaves by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// One fixed direction, whoever asks: the plate's `Up`.
    Fixed(Direction),
    /// The cell's own direction: the button's `getConnectedDirection(state)`, the hook's `FACING`.
    State,
    /// No face: `getSignal` answers on every side and `getDirectSignal` on none — `Power`'s `None`.
    Every,
}

/// The cell a row announces beside itself: the block it is attached to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    /// The one below: the plate and the rail.
    Below,
    /// The cell the state is attached to: the button's `getConnectedDirection(state).opposite()`,
    /// the hook's `FACING.opposite()`.
    Attached,
}

/// What a row says when its field moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feedback {
    /// Nothing: the wire, the rail, the daylight detector, the target.
    None,
    /// `SensorFeedback { activated }` on the field's edge, and again on a hand press: the plate and
    /// the button.
    Level,
    /// `HookFeedback`, the powered edge before the attached edge: the tripwire hook.
    TwoBit,
}

/// The certificate a row carries: what keeps its field as it stands, and the one event that ends
/// that early.
///
/// Nothing is polled (`pipeline.md`: a schedule is computed forward and carries its certificate).
/// A row either owes no deadline — nothing inside the cell moves while nothing crosses it, so the
/// emptiness is the proof — or it owes one, and the certificate names both the deadline and the
/// crossing that re-derives the row before it. A stored sense with no expiry is a missing
/// certificate: that is what `DetectorRail`'s `powered` and `SculkSensor`'s `phase_inactive` were.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Until {
    /// The cell is the size of what it reads, so nothing inside it can move on its own: the plate,
    /// the button, the wire, the hook, the observer, the daylight detector. The
    /// certificate ends at an edit of the cell (or, for the hook, at the run changing under it), and
    /// there is no deadline, because that emptiness is the proof.
    Edit,
    /// A box larger than its cause, with only a deadline to end it: the rail. `HOOK_DETECTOR_STEP`
    /// row `1 0 1 0 0 0` is a powered rail whose cart has gone, and the jar answers `NoOp` — so a
    /// **leave is not an event the port observes** through `entityInside`. What bounds the claim is
    /// the deadline alone: a press owes one re-derivation `press` ticks on
    /// (`PRESSED_CHECK_PERIOD = 20`), and only an edit of the cell ends it early.
    Deadline,
    /// A timed phase: the field's end is the scheduled cause the trigger put in the queue, and
    /// any later event that re-arms the phase **cancels** that pending end. The sculk sensor's
    /// `active_until`, and the target's: a hit schedules the reset (20 ticks for an arrow, 8 for
    /// anything else) and a second hit replaces that end rather than adding one.
    Timer,
}

/// One sensor row: the seven columns the six behaviours differ in.
///
/// `press` is the tick a sense owes and a rising field re-reads itself on; `release` is the tick a
/// falling field owes. Both are `None` where the row owes no tick, and `flags` is `None` where the
/// port carries the field but not the write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sensor {
    pub sense: Sense,
    pub map: Map,
    pub face: Face,
    pub support: Option<Support>,
    pub press: Option<u32>,
    pub release: Option<u32>,
    pub flags: Option<i32>,
    pub feedback: Feedback,
    /// What keeps this row's field as it stands, and what ends that early.
    pub until: Until,
}

impl Sensor {
    /// The field this row holds for a trigger count.
    pub fn field(self, trigger: i32) -> u8 {
        self.map.of(trigger)
    }

    /// The tick a sense owes: an unpressed cell that senses something schedules `press`, which is
    /// the plate's 20, the button's 20 or 30, the wire's and the hook's 10, the rail's 20 and the
    /// observer's 2 (the arm, which is the same number as its hold).
    pub const fn sense_tick(self, pressed: bool, sensed: bool) -> Option<u32> {
        if !pressed && sensed { self.press } else { None }
    }

    /// The tick a pressed cell owes when nothing moved: it re-reads its trigger set on `press`
    /// (`PLATE_TRACE/wood_held_tick`, `BUTTON_TRACE/oak_arrow_hold`).
    pub const fn recheck(self, pressed: bool) -> Option<u32> {
        if pressed { self.press } else { None }
    }

    /// The tick a falling field owes: the wire's delay-0 echo, and nothing for every other row.
    pub const fn fall_tick(self, changed: bool) -> Option<u32> {
        if changed { self.release } else { None }
    }

    /// `getSignal`/`getDirectSignal` as the `Power` row: the field, and the face it leaves by.
    /// `state_face` is the cell's own face — the button's connected direction, the hook's `FACING` —
    /// and is ignored by the rows that fix it or have none.
    pub const fn power(self, field: u8, state_face: Direction) -> Power {
        match self.face {
            Face::Fixed(face) => (field, Some(face)),
            Face::State => (field, Some(state_face)),
            Face::Every => (field, None),
        }
    }

    /// `getDirectSignal(direction)` of the row: the field only toward its face.
    pub const fn direct(self, field: u8, state_face: Direction, dir: Direction) -> u8 {
        direct(self.power(field, state_face), dir)
    }
}

/// Wooden, stone and polished blackstone plates (`BasePressurePlateBlock`, `PressurePlateBlock`).
/// jar: `world_hooks.tsv` `PLATE_TRACE/wood_press` (`SET(...,2,pow=true)`, `NEIGHBOR(0,63,0)` — the
/// cell below — `SCHED(...,20)`), `wood_held_tick` (20 with no write), `wood_release_tick` (a write
/// and no tick), and `PLATE_SIGNALS` (`UP=15`, the other five faces 0).
pub const PLATE_STANDARD: Sensor = Sensor {
    sense: Sense::Box, map: Map::Binary, face: Face::Fixed(Direction::Up), support: Some(Support::Below),
    press: Some(20), release: None, flags: Some(2), feedback: Feedback::Level, until: Until::Edit,
};

/// Light weighted plates (`WeightedPressurePlateBlock`, `max_weight = 15`, pressed 10).
/// jar: `PLATE_WEIGHTED 15 …` (22 rows: the count, the signal and `10`), `PLATE_TRACE/gold_3`
/// (`sig=3`, `SCHED(...,10)`).
pub const PLATE_WEIGHTED_LIGHT: Sensor = Sensor {
    map: Map::Weighted { max: 15 },
    press: Some(10),
    ..PLATE_STANDARD
};

/// Heavy weighted plates (`max_weight = 150`, pressed 10). jar: `PLATE_WEIGHTED 150 …`,
/// `PLATE_TRACE/iron_11`.
pub const PLATE_WEIGHTED_HEAVY: Sensor = Sensor {
    map: Map::Weighted { max: 150 },
    ..PLATE_WEIGHTED_LIGHT
};

/// Stone and polished blackstone buttons (`ButtonBlock`, `ticksToStayPressed = 20`).
/// jar: `BUTTON_TRACE/stone_use_unpowered` (`SET(...,3,pow=true)`, `NEIGHBOR(0,64,1)`,
/// `SCHED(...,20)`), `stone_tick_release` (a write, no tick), `BUTTON_META` (`2` stone buttons, 20).
pub const BUTTON_STONE: Sensor = Sensor {
    sense: Sense::Box, map: Map::Binary, face: Face::State, support: Some(Support::Attached),
    press: Some(20), release: None, flags: Some(3), feedback: Feedback::Level, until: Until::Edit,
};

/// The twelve wooden buttons (`ticksToStayPressed = 30`). jar: `BUTTON_META` (`12`, `30`),
/// `BUTTON_TRACE/oak_arrow_press` and `oak_arrow_hold` (`SCHED(...,30)` with no write).
pub const BUTTON_WOOD: Sensor = Sensor { press: Some(30), ..BUTTON_STONE };

/// The tripwire wire (`TripWireBlock`): a body in its own shape, `UPDATE_ALL`, and the delay-0 echo
/// that leaves a tick pending on release.
/// jar: `TRIPWIRE_TRACE/ew_enter` (`SET(1,64,0,tripwire,3,…)`, `SCHED(1,64,0,tripwire,10)`),
/// `ew_leave_release` (`SCHED(1,64,0,tripwire,0)`), `ew_shears_disarm` (`flags = 260` is the
/// destroy path, not this row's write).
pub const TRIPWIRE_WIRE: Sensor = Sensor {
    sense: Sense::Box, map: Map::Binary, face: Face::Every, support: None,
    press: Some(10), release: Some(0), flags: Some(3), feedback: Feedback::None, until: Until::Edit,
};

/// The tripwire hook (`TripWireHookBlock`): the whole answer of a run of cells, announced through
/// the cell it hangs on, re-checked every 10 ticks.
/// jar: `TRIPWIRE_TRACE/ew_enter` (`SET(0,64,0,tripwire_hook,3,…)`, `NEIGHBOR(-1,64,0)` — the cell
/// its `FACING` points away from — `SCHED(0,64,0,tripwire_hook,10)`), `TRIPWIRE_HOOK_SIGNAL`
/// (`EAST=15`, the other five 0, for `facing = East`), `ew_disarmed_press`/`ew_break_armed`
/// (`HookFeedback`).
pub const TRIPWIRE_HOOK: Sensor = Sensor {
    sense: Sense::Run, map: Map::Binary, face: Face::State, support: Some(Support::Attached),
    press: Some(10), release: None, flags: Some(3), feedback: Feedback::TwoBit, until: Until::Edit,
};

/// The observer (`ObserverBlock`): the cell on `FACING` changed, the field rises two ticks later
/// and falls two ticks after that, announced into the cell it emits at.
/// jar: `cauldron_redstone.tsv` `OBSERVER_ARMS` (16 rows: `2:0` only for a change, unpressed, with
/// no tick pending, server-side — the arm, which is `press`) and `OBSERVER_TICK`
/// (`PowerOn { off_after: 2 }`; `PowerOff` owes nothing, so `release` is empty).
/// derived: `flags = 2` and the announcement into `FACING.opposite()` — `redstone.rs:142`
/// (`ObserverBlock.tick`) and `redstone.rs:129` (`startSignal`), neither in a table.
///
/// `press` is not restated: the arm and the off are one number, and `redstone::OBSERVER` already
/// holds it as its `Delay` (`(2, Normal)`), read by `ObserverTick::PowerOn { off_after }` and by
/// the arm's own schedule. The row projects that constant, so the two cannot drift.
pub const OBSERVER: Sensor = Sensor {
    sense: Sense::Neighbour, map: Map::Binary, face: Face::Every, support: None,
    press: Some(crate::redstone::OBSERVER.0 as u32), release: None, flags: Some(2),
    feedback: Feedback::None, until: Until::Edit,
};

/// The daylight detector (`DaylightDetectorBlock`): the sky's level, on every face, announced
/// nowhere. jar: `projectiles_redstone.tsv` `DAYLIGHT` (140 rows of `(sky, sun angle, inverted) →
/// level`). derived: `flags` — nothing: the port carries the level (`redstone.rs:455`,
/// `daylight::update_signal_strength`) and no write, no tick and no announcement, so this row is
/// the table's one hole rather than a guess.
pub const DAYLIGHT_DETECTOR: Sensor = Sensor {
    sense: Sense::Sky, map: Map::Level, face: Face::Every, support: None,
    press: None, release: None, flags: None, feedback: Feedback::None, until: Until::Edit,
};

/// The target (`TargetBlock`): a hit's radial offset as the field, `1..=15`, ended by the tick the
/// hit put in the queue. The end's delay is the **trigger's**, not the block's — 20 for an arrow,
/// 8 for anything else — so the block is two rows that differ in `press` and in nothing else, the
/// same way the weighted plate is three rows that differ in `map`. A row per trigger kind keeps
/// `press` one column; one row with a second delay column would make every caller choose, which is
/// the case the table exists to avoid.
/// jar: `projectiles_redstone.tsv` `TARGET_STR` (33 rows of the radial offset → strength) and
/// `TARGET_CONST` (`20`, `8`) — one row with both numbers, split here into the two rows it names.
/// derived: `flags = 3` and the announcement — `redstone.rs:423` documents the pulse and the
/// write is not ported; `until = Timer` because the field does move with no edit (see [`Until`]).
pub const TARGET_ARROW: Sensor = Sensor {
    sense: Sense::Box, map: Map::Level, face: Face::Every, support: None,
    press: Some(crate::redstone::target::ACTIVATION_TICKS_ARROWS as u32), release: None,
    flags: Some(3), feedback: Feedback::None, until: Until::Timer,
};

/// The target, hit by anything that is not an arrow: the same row, the shorter end.
/// jar: `TARGET_CONST`'s second column. Every other column is `TARGET_ARROW`'s.
pub const TARGET_OTHER: Sensor = Sensor {
    press: Some(crate::redstone::target::ACTIVATION_TICKS_OTHER as u32), ..TARGET_ARROW
};

/// The detector rail (`DetectorRailBlock`, `PRESSED_CHECK_PERIOD = 20`): minecarts in
/// `getSearchBB`, announced through the block below, `UPDATE_ALL`.
/// jar: `world_items_vehicles.tsv` `HOOK_DETECTOR_STEP` (`0 1 1 3 20 1` — a press writes with 3,
/// schedules 20, updates the comparator) and `HOOK_DETECTOR_BB` (the search box).
/// derived: `release = None` — `block_hooks.rs:431` schedules only `has_minecart.then(20)`, and no
/// table drives a release through `entityInside`.
pub const DETECTOR_RAIL: Sensor = Sensor {
    sense: Sense::Box, map: Map::Binary, face: Face::Every, support: Some(Support::Below),
    press: Some(20), release: None, flags: Some(3), feedback: Feedback::None, until: Until::Deadline,
};

/// The sculk sensor (`SculkSensorBlock`, `CalibratedSculkSensorBlock`): a body stepping on it, the
/// phase as the field, one timed cause and no announcement of its own.
///
/// The port carries `phase_inactive` — a bool with **no expiry**, which is a stored sense and not a
/// schedule: it says "the last step has been handled" and nothing says when that stops being true.
/// The row states the missing half: the phase's end is a **scheduled cause** (`active_until`), and
/// any later event that re-arms the phase cancels the pending end.
/// jar: `world_items_vehicles.tsv` `HOOK_SCULK_SENSOR` (3 rows: a step with the phase inactive, a
/// block entity and `can_receive_step` schedules a vibration; the same step while the phase is
/// active, or by a warden, does not).
/// derived: `press = None` — the port does not carry `SculkSensorBlock.getActiveTime()`, so the
/// held time is this table's **second hole** and is not guessed here; `flags = 3` and the
/// announcement are the phase write the port does not make yet. `until = Timer` is what the row
/// states instead of the bool: the timestamp exists, the number does not.
pub const SCULK_SENSOR: Sensor = Sensor {
    sense: Sense::Box, map: Map::Binary, face: Face::Every, support: None,
    press: None, release: None, flags: Some(3), feedback: Feedback::None, until: Until::Timer,
};

/// The table, by row name: what a call site reads instead of a constant of its own.
pub const SENSORS: [(&str, Sensor); 13] = [
    ("plate_standard", PLATE_STANDARD),
    ("plate_weighted_15", PLATE_WEIGHTED_LIGHT),
    ("plate_weighted_150", PLATE_WEIGHTED_HEAVY),
    ("button_stone", BUTTON_STONE),
    ("button_wood", BUTTON_WOOD),
    ("tripwire_wire", TRIPWIRE_WIRE),
    ("tripwire_hook", TRIPWIRE_HOOK),
    ("observer", OBSERVER),
    ("daylight_detector", DAYLIGHT_DETECTOR),
    ("target_arrow", TARGET_ARROW),
    ("target_other", TARGET_OTHER),
    ("detector_rail", DETECTOR_RAIL),
    ("sculk_sensor", SCULK_SENSOR),
];

/// The row by name, for a state that only knows which block it is.
pub fn row(name: &str) -> Option<Sensor> {
    SENSORS.iter().find(|(n, _)| *n == name).map(|(_, row)| *row)
}

/// The press a row owes, as a plain number. `world_hooks`' jar-facing names
/// (`BUTTON_STAY_WOOD`, `PRESSURE_PLATE_PRESSED_TIME_STANDARD`) project it, so the hold is written
/// once — in the row — and read by the constants the jar harness names.
pub const fn press_of(row: Sensor) -> u32 {
    match row.press {
        Some(press) => press,
        None => 0,
    }
}

/// The tick a cell owes at the field it now holds: `press` while it is up, `release` when it falls.
/// `None` where the row owes nothing — the emptiness is the certificate.
pub const fn owed(row: Sensor, up: bool) -> Option<u32> {
    if up {
        row.press
    } else {
        row.release
    }
}

/// A row's deadline as an **entry on the wheel**: the one cause a press leaves in the calendar, and
/// the silence after it.
///
/// `pipeline.md`: a sensor does not sense. A press computes forward the tick at which its field can
/// next move and hands that tick to the calendar; between those ticks nothing runs. [`crate::certificate`]
/// owns the wheel and the daylight sensor was its first user; this module is the *sensor table's*
/// half of the same shape, so a row that states `Until::Deadline` or `Until::Timer` is expressible
/// as an entry and not only as a field.
///
/// The entry is [`Form::Crossings`](crate::certificate::Form::Crossings) with **one** crossing at
/// `pressed_at + owes` — the re-check for a deadline, the end for a timer — and a horizon of that
/// one period, exactly as the daylight certificate's horizon is one turn of the phase. Past the
/// crossing the answer depends on an event (a cart still in the box, a second hit) and not on
/// arithmetic, so no later tick is predicted. After the crossing the entry is spent: an undisturbed
/// cell therefore owes the wheel nothing at all, which is the zero-wake-up claim measured by
/// `certificate_witness::an_undisturbed_world_owes_zero_wake_ups` for the daylight row.
pub mod deadline {
    use crate::certificate::{Certificate, Crossing, Dep, Deps, Seat};
    use crate::BlockPos;

    /// What the deadline does when it comes due.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Cause {
        /// A `Until::Deadline` row: re-read the trigger set. Occupied again, the entry is placed
        /// again one period on; empty, the field falls and announces.
        Recheck,
        /// A `Until::Timer` row: the field ends here, unless a later trigger replaced the end.
        End,
    }

    /// The kind, in the key's last slot: the two events one cell can owe on one tick have one
    /// order, whatever order they were placed in.
    impl crate::certificate::Kind for Cause {
        fn kind(&self) -> i64 {
            match self {
                Cause::Recheck => 0,
                Cause::End => 1,
            }
        }
    }

    /// The facts an entry is derived from. `owes` is the row's `press` (`press_of`), so the number
    /// is never restated: a row that changes its press changes every entry derived from it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Facts {
        pub seat: Seat,
        pub pos: BlockPos,
        pub pressed_at: u64,
        pub owes: u32,
        /// The last tick the prediction is trusted through. A caller that knows the box will be
        /// read again can extend it; the row itself does not.
        pub horizon: u64,
        /// What the deadline does when it comes due — the row's `until`, as an event.
        pub cause: Cause,
    }

    /// What the entry read, and so what breaks it: the cell itself (a player's edit of the sensor,
    /// or of the state that names it) and the cell the announcement leaves through — a sensor is
    /// re-derived when the block it powers is edited, because `getDirectSignal` reads it. Not the
    /// sky, not the weather, not the time: no row in this table reads them.
    ///
    /// The **body in the box is not here**, and that is the wheel's one gap for a sensor: a
    /// minecart entering or leaving is not a [`Dep`]. `Dep::Prediction` can name it only if the
    /// cart is itself an entry, which it is not yet (`sim.rs` owns its motion).
    pub fn deps(facts: &Facts) -> Deps {
        Deps::of(&[Dep::Cell(facts.pos), Dep::Cell(below(facts.pos))])
    }

    /// The block a sensor announces through, for the rows that announce through one: the plate's
    /// and the rail's `Up.opposite()`.
    #[inline]
    const fn below(pos: BlockPos) -> BlockPos {
        [pos[0], pos[1] - 1, pos[2]]
    }

    /// The entry: one crossing at `pressed_at + owes`, ascending by construction, or silence when
    /// the row owes no tick at all.
    pub fn derive(facts: &Facts) -> Certificate<Cause, Facts> {
        let deps = deps(facts);
        let at = facts.pressed_at.saturating_add(facts.owes as u64);
        if facts.owes == 0 || at > facts.horizon {
            // The row owes nothing, or the tick lies past what the caller trusts: either way the
            // answer inside the horizon is silence, and the emptiness is the certificate.
            return Certificate::nothing(facts.seat, deps, facts.horizon, derive);
        }
        let crossings = [Crossing { at, cause: facts.cause }];
        Certificate::new(facts.seat, Box::new(crossings), deps, facts.horizon, derive)
    }
}

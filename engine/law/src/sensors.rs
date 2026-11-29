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
//! | target | a hit's radial offset | `1..=15` | every | — | 20, 8 / – | 3 |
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
    /// the button, the wire, the hook, the observer, the target, the daylight detector. The
    /// certificate ends at an edit of the cell (or, for the hook, at the run changing under it), and
    /// there is no deadline, because that emptiness is the proof.
    Edit,
    /// A box larger than its cause, with only a deadline to end it: the rail. `HOOK_DETECTOR_STEP`
    /// row `1 0 1 0 0 0` is a powered rail whose cart has gone, and the jar answers `NoOp` — so a
    /// **leave is not an event the port observes** through `entityInside`. What bounds the claim is
    /// the deadline alone: a press owes one re-derivation `press` ticks on
    /// (`PRESSED_CHECK_PERIOD = 20`), and only an edit of the cell ends it early.
    Deadline,
    /// A timed phase: the field's end is the scheduled cause the press put in the queue, and any
    /// later event that re-arms the phase **cancels** that pending end. The sculk sensor's
    /// `active_until`.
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
pub const OBSERVER: Sensor = Sensor {
    sense: Sense::Neighbour, map: Map::Binary, face: Face::Every, support: None,
    press: Some(2), release: None, flags: Some(2), feedback: Feedback::None, until: Until::Edit,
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

/// The target (`TargetBlock`): a hit's radial offset as the field, `1..=15`, reset after 20 ticks
/// for arrows and 8 for anything else.
/// jar: `projectiles_redstone.tsv` `TARGET_STR` (33 rows of the radial offset → strength) and
/// `TARGET_CONST` (`20`, `8`). derived: `flags = 3` and the announcement — `redstone.rs:423`
/// documents the two delays and the pulse, and the write is not ported.
pub const TARGET: Sensor = Sensor {
    sense: Sense::Box, map: Map::Level, face: Face::Every, support: None,
    press: Some(20), release: None, flags: Some(3), feedback: Feedback::None, until: Until::Edit,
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
pub const SENSORS: [(&str, Sensor); 12] = [
    ("plate_standard", PLATE_STANDARD),
    ("plate_weighted_15", PLATE_WEIGHTED_LIGHT),
    ("plate_weighted_150", PLATE_WEIGHTED_HEAVY),
    ("button_stone", BUTTON_STONE),
    ("button_wood", BUTTON_WOOD),
    ("tripwire_wire", TRIPWIRE_WIRE),
    ("tripwire_hook", TRIPWIRE_HOOK),
    ("observer", OBSERVER),
    ("daylight_detector", DAYLIGHT_DETECTOR),
    ("target", TARGET),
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

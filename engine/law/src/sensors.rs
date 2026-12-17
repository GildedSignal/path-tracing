//! The sensor cell: a bounded integer field that a trigger set sets, announced through the cell it
//! is attached to, and released by the one tick it owes.
//!
//! Nine behaviours are thirteen rows of one table, [`SENSORS`] — the plates, the buttons, the
//! tripwire's wire and hook, the observer, the daylight detector, the target, the rail, the sculk
//! sensor — column for column `data/sensors.tsv`, which the witness re-derives from the jar tables
//! each row's provenance cites. The plate, the button and the tripwire are `world_hooks`'; the
//! observer and the daylight detector `redstone`'s; the target `redstone::target`'s; the rail
//! `block_hooks`'; the sculk sensor has no world caller yet. What separates them is data, never a
//! case.
//!
//! `press`/`release` are the `clock`'s one step, [`Sensor::owed`]: a rising field re-reads itself on
//! `press` (the plate's 20, the rail's 20), a falling one owes `release` (the wire's delay-0 echo),
//! and [`Sensor::sense_tick`], [`Sensor::recheck`] and [`Sensor::fall_tick`] are that step gated by
//! the one event that asks it. The announcement is the cell the block is attached to, and a row that
//! announces neither states `support: None`.

use crate::interact::{direct, Direction, Power};
use crate::BlockPos;

/// What a sensor cell counts — which generator reads its trigger set. The geometry is the caller's,
/// so the row states only which kind it reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sense {
    /// `contact`: bodies meeting a box in the cell's own space — `TOUCH_AABB` (plate), the button's
    /// shape, a rail's `getSearchBB`, the wire's shape.
    Box,
    /// `ray`: a run of `1..42` cells along one direction, folded to one answer (the tripwire hook).
    Run,
    /// `cell`: the single cell on `FACING`, a neighbour change there and nothing else (the observer).
    Neighbour,
    /// `clock` over `cell`: the sky's phase read as a level (the daylight detector).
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
    /// The field this map makes of a trigger count: `15`/`0` ([`crate::redstone::binary_signal`]), the
    /// level itself, or the weighted plate's weight. One line of arithmetic, so no row restates it.
    pub fn of(self, trigger: i32) -> u8 {
        match self {
            Self::Binary => crate::redstone::binary_signal(trigger > 0),
            Self::Level => trigger.clamp(0, 15) as u8,
            Self::Weighted { max } => {
                (trigger.max(0).min(max) as f32 / (max as f32) * 15.0f32).ceil() as u8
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

impl Face {
    /// The face a field leaves by, the cell's own direction supplied where the row asks for it:
    /// `None` is `Every`, `getDirectSignal`'s answer on every side.
    pub const fn direction(self, state: Direction) -> Option<Direction> {
        match self {
            Self::Fixed(face) => Some(face),
            Self::State => Some(state),
            Self::Every => None,
        }
    }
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
/// Nothing is polled (`pipeline.md`: a schedule is computed forward and carries its certificate). A
/// row either owes no deadline — nothing inside the cell moves while nothing crosses it, so the
/// emptiness is the proof — or it owes one, and the certificate names both the deadline and the
/// crossing that re-derives the row before it. A stored sense with no expiry is a missing
/// certificate: that is what `DetectorRail`'s `powered` and `SculkSensor`'s `phase_inactive` were.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Until {
    /// The cell is the size of what it reads, so nothing inside it can move on its own: the plate,
    /// the button, the wire, the hook, the observer. The certificate ends at an edit of the cell
    /// (or, for the hook, at the run changing under it), and there is no deadline, because that
    /// emptiness is the proof. The daylight detector is the column's one row whose field *does*
    /// move on its own, and it moves on its block entity's cadence (`% 20` of the game clock,
    /// [`daylight`]) rather than on a deadline this table could place.
    Edit,
    /// A box larger than its cause, with only a deadline to end it: the rail. `HOOK_DETECTOR_STEP`
    /// row `1 0 1 0 0 0` is a powered rail whose cart has gone and the jar answers `NoOp` — a
    /// **leave is not an event the port observes** through `entityInside` — so what bounds the claim
    /// is `PRESSED_CHECK_PERIOD = 20` alone, and only an edit of the cell ends it early.
    Deadline,
    /// A timed phase: the field's end is the scheduled cause the trigger put in the queue, and any
    /// later event that re-arms the phase **cancels** that pending end. The sculk sensor's
    /// `active_until`, and the target's: a hit schedules the reset (20 ticks for an arrow, 8 for
    /// anything else) and a second hit replaces that end rather than adding one.
    Timer,
}

impl Until {
    /// The entry this column makes, as the event it carries: a row whose certificate ends at an
    /// edit owes **no** entry (that emptiness is the proof), a `Deadline` row owes a re-check and a
    /// `Timer` row owes an end. This is the column read as the entry, so a row that says `Timer` is
    /// the only thing that has to say so (`certificate::Cause` ↔ `Until`, one per row).
    pub const fn cause(self) -> Option<deadline::Cause> {
        match self {
            Self::Edit => None,
            Self::Deadline => Some(deadline::Cause::Recheck),
            Self::Timer => Some(deadline::Cause::End),
        }
    }

    /// Is a row's field a timed phase, whose pending end a second trigger **replaces** instead of
    /// being refused a second request? One column read. The wheel's verb for it is
    /// [`crate::certificate::Wheel::replace`]; the rows that state it (`detector_rail`, the two
    /// targets, `sculk_sensor`) have no world caller yet — their blocks' tick arms and their trigger
    /// paths are `block_hooks`' and `projectiles`', not this lane's.
    pub const fn is_timer(self) -> bool {
        matches!(self, Self::Timer)
    }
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

    /// The tick a cell owes at the field it now holds: `press` while it is up, `release` when it
    /// falls, `None` where the row owes nothing — and the emptiness is the certificate.
    ///
    /// This is the one number the three questions below ask, and it is the `clock`'s step: the tick
    /// at which this cell's output next changes. `press` is the plate's 20, the button's 20 or 30,
    /// the wire's and the hook's 10, the rail's 20 and the observer's 2 (an arm, which is the same
    /// number as its hold); `release` is the wire's delay-0 echo and nothing else.
    pub const fn owed(self, up: bool) -> Option<u32> {
        if up { self.press } else { self.release }
    }

    /// The tick a cell owes at the field an event leaves it in, when the event is one it owes: the
    /// one gate the three questions below are. `up` is where the cell now stands and `moved` is
    /// whether the event moved it there, so no caller writes the gate out again.
    pub const fn owed_when(self, up: bool, moved: bool) -> Option<u32> {
        if moved { self.owed(up) } else { None }
    }

    /// The tick a sense owes: an unpressed cell that senses something is about to hold its field up.
    pub const fn sense_tick(self, pressed: bool, sensed: bool) -> Option<u32> {
        self.owed_when(true, sensed && !pressed)
    }

    /// The tick a pressed cell owes when nothing moved: it re-reads its trigger set on `press`
    /// (`PLATE_TRACE/wood_held_tick`, `BUTTON_TRACE/oak_arrow_hold`).
    pub const fn recheck(self, pressed: bool) -> Option<u32> {
        self.owed_when(true, pressed)
    }

    /// The tick a falling field owes.
    pub const fn fall_tick(self, changed: bool) -> Option<u32> {
        self.owed_when(false, changed)
    }

    /// The row's index in [`SENSORS`], 1-based: the evidence a claim derived from it is judged by,
    /// so an entry says which table line it stands on instead of `Table::Unwitnessed`.
    pub fn evidence_row(self) -> u16 {
        SENSORS
            .iter()
            .position(|(_, row)| *row == self)
            .map_or(0, |i| i as u16 + 1)
    }

    /// The facts this row's deadline is derived from, with the row stating **both** numbers a
    /// caller would otherwise have to know: the tick it owes (`press` while the field stands,
    /// `release` when it has fallen — [`Sensor::owed`]) and the kind of entry that tick is (the
    /// `until` column). A caller supplies the cell, the field it holds and the moment; nothing else.
    ///
    /// The seat is the sensor column, `NORMAL` (every `SCHED(…)` the jar rows carry is a plain
    /// block tick), the cell's own hash as the id — two cells at one tick sort by cell, not by the
    /// order they were placed in — the sensor table as the owner and `sensors.tsv` as the evidence.
    pub fn deadline(self, pos: BlockPos, pressed: bool, pressed_at: u64, horizon: u64) -> deadline::Facts {
        deadline::Facts {
            seat: crate::certificate::Seat {
                class: crate::certificate::Class::Sensor,
                priority: crate::ticks::TickPriority::Normal,
                id: (pos[0] as i64) << 40 | (pos[1] as i64) << 20 | pos[2] as i64,
                owner: crate::certificate::Generator::Sensor,
                evidence: crate::certificate::Evidence {
                    table: crate::certificate::Table::Sensors,
                    row: self.evidence_row(),
                },
                local: crate::certificate::Local::ROOT,
            },
            pos,
            pressed_at,
            owes: self.owed(pressed).unwrap_or(0),
            horizon,
            cause: self.until.cause().unwrap_or(deadline::Cause::Recheck),
        }
    }

    /// The tick this row's cell next changes at, and what that change is: [`deadline::at`]'s one
    /// number, the same arithmetic [`deadline::derive`] hands the wheel — no second schedule is
    /// computed here to be read for its first crossing.
    ///
    /// `pressed` is the field the cell holds now, and it is the row's own column that says what the
    /// cell owes next — `press` while the field stands, `release` when it has fallen, nothing where
    /// the row states neither. This is the world's question, answered by the row and never re-asked
    /// per tick; `None` is a result (a cell that owes nothing schedules nothing).
    pub fn next_change(
        self,
        pos: BlockPos,
        pressed: bool,
        pressed_at: u64,
        horizon: u64,
    ) -> Option<deadline::Deadline> {
        let facts = self.deadline(pos, pressed, pressed_at, horizon);
        deadline::at(&facts).map(|at| deadline::Deadline { at, cause: facts.cause })
    }

    /// `getSignal`/`getDirectSignal` as the `Power` row: the field, and the face it leaves by.
    /// `state_face` is the cell's own face — the button's connected direction, the hook's `FACING` —
    /// and is ignored by the rows that fix it or have none.
    pub const fn power(self, field: u8, state_face: Direction) -> Power {
        (field, self.face.direction(state_face))
    }

    /// `getDirectSignal(direction)` of the row: the field only toward its face.
    pub const fn direct(self, field: u8, state_face: Direction, dir: Direction) -> u8 {
        direct(self.power(field, state_face), dir)
    }
}

/// The shape most rows share, written once: a box sense, `> 0 ? 15 : 0`, every face and no
/// announcement of its own, the write's flags 3, no feedback, a certificate that ends at an edit.
/// Each row below states only the columns it changes.
const BOX: Sensor = Sensor {
    sense: Sense::Box, map: Map::Binary, face: Face::Every, support: None,
    press: None, release: None, flags: Some(3), feedback: Feedback::None, until: Until::Edit,
};

/// Wooden, stone and polished blackstone plates (`BasePressurePlateBlock`, `PressurePlateBlock`):
/// a body in `TOUCH_AABB`, the signal out of the top, the cell below announced, pressed 20.
pub const PLATE_STANDARD: Sensor = Sensor {
    face: Face::Fixed(Direction::Up), support: Some(Support::Below), press: Some(20),
    flags: Some(2), feedback: Feedback::Level, ..BOX
};

/// Light weighted plates (`WeightedPressurePlateBlock`, `max_weight = 15`, pressed 10): the same row
/// with the weight as its map — `PLATE_WEIGHTED`'s 22 rows are the count, the signal and the 10.
pub const PLATE_WEIGHTED_LIGHT: Sensor = Sensor { map: Map::Weighted { max: 15 }, press: Some(10), ..PLATE_STANDARD };

/// Heavy weighted plates (`max_weight = 150`, pressed 10): one number differs.
pub const PLATE_WEIGHTED_HEAVY: Sensor = Sensor { map: Map::Weighted { max: 150 }, ..PLATE_WEIGHTED_LIGHT };

/// Stone and polished blackstone buttons (`ButtonBlock`, `ticksToStayPressed = 20`): a click or an
/// arrow in its shape, out of the face it hangs by, into the cell it hangs on.
pub const BUTTON_STONE: Sensor = Sensor {
    face: Face::State, support: Some(Support::Attached), press: Some(20), feedback: Feedback::Level, ..BOX
};

/// The twelve wooden buttons (`BUTTON_META`: 12 buttons, 30 ticks).
pub const BUTTON_WOOD: Sensor = Sensor { press: Some(30), ..BUTTON_STONE };

/// The tripwire wire (`TripWireBlock`): a body in its own shape, and the delay-0 echo — the one
/// `release` in the table, which leaves a tick pending on the fall (`TRIPWIRE_TRACE/ew_leave_release`).
pub const TRIPWIRE_WIRE: Sensor = Sensor { press: Some(10), release: Some(0), ..BOX };

/// The tripwire hook (`TripWireHookBlock`): a `ray` over the run of ≤ 41 cells on its `FACING`,
/// announced through the cell it hangs on, re-read every 10 (`TRIPWIRE_HOOK_SIGNAL` pins the face).
pub const TRIPWIRE_HOOK: Sensor = Sensor {
    sense: Sense::Run, face: Face::State, support: Some(Support::Attached), press: Some(10),
    feedback: Feedback::TwoBit, ..BOX
};

/// The observer (`ObserverBlock`): its field rises two ticks after the cell on `FACING` changes and
/// falls two ticks after that, announced into the cell it emits at.
///
/// `press` is not restated: the arm and the off are one number, and `redstone::OBSERVER` already
/// holds it as its `Delay`, read by `ObserverTick::PowerOn { off_after }` and by the arm's own
/// schedule. The row projects that constant, so the two cannot drift.
pub const OBSERVER: Sensor = Sensor {
    sense: Sense::Neighbour, press: Some(crate::redstone::OBSERVER.0 as u32), flags: Some(2), ..BOX
};

/// The daylight detector (`DaylightDetectorBlock`): the sky's phase read as a level, on every face,
/// announced nowhere, and written with flags `3` (`UPDATE_NEIGHBORS|UPDATE_CLIENTS`) when it moves.
/// Its tick is its **block entity's**, not a schedule ([`daylight`]), so `press` and `release` stay
/// empty and the cadence is the world's block-entity phase.
pub const DAYLIGHT_DETECTOR: Sensor = Sensor { sense: Sense::Sky, map: Map::Level, flags: Some(3), ..BOX };

/// The target (`TargetBlock`): a hit's radial offset as the field, `1..=15`, ended by the tick the
/// hit put in the queue. The end's delay is the **trigger's**, not the block's, so the block is two
/// rows that differ in `press` and in nothing else, the way the weighted plate is rows that differ
/// in `map` — a row per trigger kind keeps `press` one column, where a second delay column would
/// make every caller choose.
///
/// `until = Timer` because the field moves with no edit, and `flags = 3` with the announcement is the
/// pulse write the port does not make yet (`redstone::target` holds the strength).
pub const TARGET_ARROW: Sensor = Sensor {
    map: Map::Level, press: Some(crate::redstone::target::ACTIVATION_TICKS_ARROWS as u32),
    until: Until::Timer, ..BOX
};

/// The target, hit by anything that is not an arrow: the same row, the shorter end.
pub const TARGET_OTHER: Sensor = Sensor {
    press: Some(crate::redstone::target::ACTIVATION_TICKS_OTHER as u32), ..TARGET_ARROW
};

/// The detector rail (`DetectorRailBlock`, `PRESSED_CHECK_PERIOD = 20`): minecarts in `getSearchBB`,
/// announced through the block below. `release = None` is derived: a cart's **leave is not an event**
/// the port observes, so nothing drives a release (`HOOK_DETECTOR_STEP` row `1 0 1 0 0 0` is `NoOp`).
pub const DETECTOR_RAIL: Sensor = Sensor {
    support: Some(Support::Below), press: Some(20), until: Until::Deadline, ..BOX
};

/// The sculk sensor (`SculkSensorBlock`, `CalibratedSculkSensorBlock`): a body stepping on it, the
/// phase as the field, one timed cause and no announcement of its own.
///
/// **The table's second hole**: `press: None` — the port does not carry
/// `SculkSensorBlock.getActiveTime()`, so the held time is not guessed here. `until = Timer` says the
/// timestamp exists and the number does not; `flags = 3` is the phase write the port does not make.
pub const SCULK_SENSOR: Sensor = Sensor { until: Until::Timer, ..BOX };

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
pub const fn press_of(row: Sensor) -> u32 { match row.press { Some(press) => press, None => 0 } }

/// The daylight detector's own turn: the sky read through [`crate::weather::day`], on the one tick
/// its block entity is handed.
///
/// `DaylightDetectorBlock` has no schedule — `getTicker` hands out `tickEntity` where the dimension
/// has sky light, and `tickEntity @0-19` asks `getGameTime() % 20 == 0` before it reads the sky and
/// the clock — so the row's `press` and `release` stay empty and the cadence is the world's: the
/// block-entity phase walks the cells that hold one and asks this module on the beat.
pub mod daylight {
    use super::DAYLIGHT_DETECTOR;

    /// `tickEntity @0-19`: `level.getGameTime() % 20L == 0L`.
    pub const PERIOD: i64 = 20;

    /// Is the detector handed this tick?
    #[inline]
    pub const fn beats(game_time: i64) -> bool { game_time % PERIOD == 0 }

    /// `updateSignalStrength @0-127` as the row's field: `getBrightness(SKY, pos) - getSkyDarken`,
    /// the clock's sun angle and the cell's own `inverted` make the level, and the row maps it.
    #[inline]
    pub fn level(sky_light: u8, sky_darken: i32, sun_angle: f32, inverted: bool) -> u8 {
        let brightness = i32::from(sky_light) - sky_darken;
        DAYLIGHT_DETECTOR.field(crate::redstone::daylight::update_signal_strength(brightness, sun_angle, inverted))
    }

    /// One beat: the field the cell should hold and the flags its write carries
    /// (`setBlock(pos, state, flags)`), or `None` when the level stands and nothing is written.
    /// `held` is the `power` the cell carries now, and the flags are the row's, so no caller
    /// restates the number.
    #[inline]
    pub fn tick(held: u8, sky_light: u8, sky_darken: i32, sun_angle: f32, inverted: bool) -> Option<(u8, i32)> {
        let level = level(sky_light, sky_darken, sun_angle, inverted);
        (level != held).then(|| (level, DAYLIGHT_DETECTOR.flags.expect("the detector's row names its flags")))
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

    /// The crossing a row's deadline names: the tick it moves at, and what the move is.
    pub type Deadline = Crossing<Cause>;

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
    const fn below(pos: BlockPos) -> BlockPos {
        [pos[0], pos[1] - 1, pos[2]]
    }

    /// The one tick a row's deadline names, or `None` when it names none inside the horizon: the
    /// tick the field was set plus the row's `press`, refused when the row owes nothing (a
    /// `press` of `None`) or when the tick lies past what the caller trusts. One arithmetic, read
    /// by [`derive`] and — through [`super::Sensor::next_change`] — by the world.
    pub fn at(facts: &Facts) -> Option<u64> {
        let at = facts.pressed_at.saturating_add(u64::from(facts.owes));
        (facts.owes > 0 && at <= facts.horizon).then_some(at)
    }

    /// The entry: one crossing at `pressed_at + owes`, ascending by construction, or silence when
    /// the row owes no tick at all.
    pub fn derive(facts: &Facts) -> Certificate<Cause, Facts> {
        let deps = deps(facts);
        let Some(at) = at(facts) else {
            // The row owes nothing, or the tick lies past what the caller trusts: either way the
            // answer inside the horizon is silence, and the emptiness is the certificate.
            return Certificate::nothing(facts.seat, deps, facts.horizon, derive);
        };
        let crossings = [Crossing { at, cause: facts.cause }];
        Certificate::new(facts.seat, Box::new(crossings), deps, facts.horizon, derive)
    }
}

//! `brain`: the villager's Mojang Brain, ported from the 26.2 jar (`Brain`, `Behavior`,
//! `OneShot`, `GateBehavior`/`RunOne`, `ShufflingList`, `DoNothing`, `VillagerPanicTrigger`,
//! `SetRaidStatus`, `AcquirePoi`, `SetClosestHomeAsWalkTarget`, `InsideBrownianWalk`,
//! `GoToClosestVillage`, `UpdateActivityFromSchedule`, `Sensor`, `VillagerGoalPackages`).
//!
//! A brain ticks **every** tick (the goal-selector parity gate does not touch it): sensors count
//! down, then every stopped behavior of every active activity is tried in the jar's order —
//! priority ascending, then the activity HashMap's bucket order, then insertion order — and every
//! running behavior is ticked in that same order (`getRunningBehaviors` holds no activity filter).
//!
//! The draws are the trace: `Behavior.tryStart` spends `min + level.random.nextInt(max+1-min)`; a
//! declarative `OneShot` spends whatever its trigger spends and never a duration; a `RunOne`
//! shuffles its children on its **own** `RandomSource.create()` seed (one unseeded-source turn per
//! `ShufflingList`, taken at construction in package order) with `key = -pow(f, 1.0f/weight)` and a
//! stable ascending sort; `DoNothing` draws its duration on the level's random; `GoToClosestVillage`
//! spends its position search on the **body's** random (`LandRandomPos` → `RandomPos`).
//!
//! What this module does not carry is named where it is read: the sensors' `doTick` memory writes
//! (no POI manager and no sensing stack in the law), the POI queries (`isVillage`,
//! `sectionsToVillage`, `findClosest`) answer empty, the navigation and `MoveToTargetSink` are not
//! ported, and the seven non-CORE/REST activity packages are absent — all inert in a world with no
//! POI blocks, no items and no other bodies, which is what the villager scenarios hold.

use crate::math::{JavaRandom, RandomSource};
use crate::mob::Senses;
use crate::world::{Block, BlockPos, World};
use crate::{block_pos, Vec3};

/// `Activity`, in registry order (`Activity.txt` static init). Its `hashCode` is the name's Java
/// String hash — what the brain's per-priority inner HashMaps bucket by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Core,
    Idle,
    Work,
    Play,
    Rest,
    Meet,
    Panic,
    Raid,
    PreRaid,
    Hide,
}

impl Activity {
    fn name(self) -> &'static str {
        match self {
            Activity::Core => "core",
            Activity::Idle => "idle",
            Activity::Work => "work",
            Activity::Play => "play",
            Activity::Rest => "rest",
            Activity::Meet => "meet",
            Activity::Panic => "panic",
            Activity::Raid => "raid",
            Activity::PreRaid => "pre_raid",
            Activity::Hide => "hide",
        }
    }
    fn bit(self) -> u16 {
        1u16 << (self as u8)
    }
}

/// Java `String.hashCode`.
fn java_hash(s: &str) -> i32 {
    let mut h = 0i32;
    for c in s.chars() {
        h = h.wrapping_mul(31).wrapping_add(c as i32);
    }
    h
}

/// HashMap's spread and bucket at the default capacity 16 (at most twelve keys, so no resize).
fn bucket(activity: Activity) -> u32 {
    let h = java_hash(activity.name()) as u32;
    (h ^ (h >> 16)) & 15
}

/// `Behavior$Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Stopped,
    Running,
}

/// One sensor: `scanRate` and the `timeToTick` countdown `randomlyDelayStart` seeded.
#[derive(Clone, Copy, Debug)]
struct Sensor {
    scan_rate: i64,
    time_to_tick: i64,
}

/// A `WalkTarget` memory value: the position, the speed and the close-enough distance.
#[derive(Clone, Copy, Debug, PartialEq)]
struct WalkTarget {
    pos: Vec3,
    speed: f32,
    close_enough: i32,
}

/// A behavior of the CORE or REST package, as the jar builds it (`VillagerGoalPackages`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// `Swim(0.8f)`: gate `isInWater || isInLava`; the water arm is not ported.
    Swim,
    InteractWithDoor,
    LookAtTargetSink,
    /// `VillagerPanicTrigger`: a `Behavior` (min=max=60) that always starts and stops same tick.
    PanicTrigger,
    WakeUp,
    ReactToBell,
    /// `SetRaidStatus.create()`: a `OneShot` whose trigger draws `nextInt(20)` on the level.
    RaidStatus,
    /// `ValidateNearbyPoi.create(pred, memory)`: gate the memory present.
    ValidateNearbyPoi,
    MoveToTargetSink,
    PoiCompetitorScan,
    LookAndFollowTradingPlayerSink,
    GoToWantedItem,
    /// `AcquirePoi.create(...)`: index into [`Brain::acquire_next`] and [`ACQUIRE_MEM`].
    AcquirePoi(usize),
    GoToPotentialJobSite,
    YieldJobSite,
    AssignProfessionFromJobSite,
    ResetProfession,
    SetWalkTargetFromBlockMemory,
    SleepInBed,
    /// `RunOne`: index into [`Brain::runone_order`].
    RunOne(usize),
    /// `UpdateActivityFromSchedule.create()`: a `OneShot` whose trigger re-reads the schedule.
    UpdateActivity,
}

/// One row of the behavior table: priority, activity, kind — in package insertion order.
#[derive(Clone, Copy, Debug)]
struct Entry {
    priority: i32,
    activity: Activity,
    kind: Kind,
}

const fn entry(priority: i32, activity: Activity, kind: Kind) -> Entry {
    Entry { priority, activity, kind }
}

/// The CORE package (`getCorePackage`, profession NONE, speed 0.5) then the REST package
/// (`getRestPackage`), each in its `ImmutableList` order. The other seven packages are not ported.
const TABLE: &[Entry] = &[
    // CORE p0, in order: Swim, InteractWithDoor, LookAtTargetSink(45,90), VillagerPanicTrigger,
    // WakeUp, ReactToBell, SetRaidStatus, ValidateNearbyPoi(JOB_SITE), ValidateNearbyPoi(POTENTIAL_JOB_SITE)
    entry(0, Activity::Core, Kind::Swim),
    entry(0, Activity::Core, Kind::InteractWithDoor),
    entry(0, Activity::Core, Kind::LookAtTargetSink),
    entry(0, Activity::Core, Kind::PanicTrigger),
    entry(0, Activity::Core, Kind::WakeUp),
    entry(0, Activity::Core, Kind::ReactToBell),
    entry(0, Activity::Core, Kind::RaidStatus),
    entry(0, Activity::Core, Kind::ValidateNearbyPoi),
    entry(0, Activity::Core, Kind::ValidateNearbyPoi),
    entry(1, Activity::Core, Kind::MoveToTargetSink),
    entry(2, Activity::Core, Kind::PoiCompetitorScan),
    entry(3, Activity::Core, Kind::LookAndFollowTradingPlayerSink),
    entry(5, Activity::Core, Kind::GoToWantedItem),
    entry(6, Activity::Core, Kind::AcquirePoi(0)), // JOB_SITE
    entry(7, Activity::Core, Kind::GoToPotentialJobSite),
    entry(8, Activity::Core, Kind::YieldJobSite),
    entry(10, Activity::Core, Kind::AcquirePoi(1)), // HOME
    entry(10, Activity::Core, Kind::AcquirePoi(2)), // MEETING_POINT
    entry(10, Activity::Core, Kind::AssignProfessionFromJobSite),
    entry(10, Activity::Core, Kind::ResetProfession),
    // REST: p2 SetWalkTargetFromBlockMemory(HOME), p3 ValidateNearbyPoi(HOME), p3 SleepInBed,
    // p5 RunOne (own), p5 getMinimalLookBehavior's RunOne, p99 UpdateActivityFromSchedule
    entry(2, Activity::Rest, Kind::SetWalkTargetFromBlockMemory),
    entry(3, Activity::Rest, Kind::ValidateNearbyPoi),
    entry(3, Activity::Rest, Kind::SleepInBed),
    entry(5, Activity::Rest, Kind::RunOne(0)),
    entry(5, Activity::Rest, Kind::RunOne(1)),
    entry(99, Activity::Rest, Kind::UpdateActivity),
];

const TABLE_LEN: usize = 26;

/// A `RunOne`'s child, in the package's `ImmutableList` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Child {
    SetClosestHome,
    InsideBrownianWalk,
    GoToClosestVillage,
    /// `DoNothing(20, 40)` (REST-own) or `DoNothing(30, 60)` (minlook) — see [`CHILD_MINMAX`].
    DoNothing(usize),
    LookVillager,
    LookPlayer,
}

/// The two `RunOne`s: children, weights, and which shuffling random is theirs.
/// REST-own gates `{HOME: VALUE_ABSENT}`; the minimal-look `RunOne(List)` gates nothing.
const RUNONE_CHILDREN: [&[Child]; 2] = [
    &[Child::SetClosestHome, Child::InsideBrownianWalk, Child::GoToClosestVillage, Child::DoNothing(0)],
    &[Child::LookVillager, Child::LookPlayer, Child::DoNothing(1)],
];
const RUNONE_WEIGHTS: [&[i32]; 2] = [&[1, 4, 2, 2], &[2, 2, 8]];
/// The `ShufflingList` random of each `RunOne`: creation order #7 (REST-own) and #8 (minlook),
/// i.e. unseeded-source turns #7 and #8 of the brain, 0-based indices 5 and 6.
const RUNONE_RANDOM: [usize; 2] = [5, 6];
/// `DoNothing`'s (min, max) per index: REST-own (20, 40), minlook (30, 60).
const CHILD_MINMAX: [(i32, i32); 2] = [(20, 40), (30, 60)];
/// The `AcquirePoi` memory each index acquires, and its `checkBaby` flag (`create`'s boolean).
const ACQUIRE_MEM: [Mem; 3] = [Mem::JobSite, Mem::Home, Mem::MeetingPoint];
const ACQUIRE_CHECK_BABY: [bool; 3] = [true, false, true];

/// The memories the ported gates read. Sensor-written ones are never set (see the module doc).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mem {
    WalkTarget,
    LookTarget,
    Home,
    JobSite,
    PotentialJobSite,
    MeetingPoint,
    NearestVisibleLiving,
    NearestVisibleItem,
    TradingPlayer,
}

/// What a kind's brain is built from: the sensor scan rates in provider order.
pub struct Def {
    pub sensor_rates: [i64; 9],
}

/// The villager's brain (`Villager` static init: the nine sensors, then `Brain.provider`).
pub static VILLAGER: Def = Def { sensor_rates: [20, 20, 20, 20, 20, 20, 20, 40, 200] };

/// The brain definition a kind carries — a table row, not a case in the tick.
pub fn def(kind: &str) -> Option<&'static Def> {
    let kind = kind.strip_prefix("minecraft:").unwrap_or(kind);
    match kind {
        "villager" => Some(&VILLAGER),
        _ => None,
    }
}

/// The villager's Brain: memories, sensors, the behavior table's state, and the seventeen
/// `ShufflingList` randoms the packages' `RunOne`/`GateBehavior`/`TriggerGate` constructions made.
#[derive(Clone, Debug)]
pub struct Brain {
    /// The seventeen `RandomSource.create()` turns, in package construction order.
    shuffling: [JavaRandom; 17],
    sensors: [Sensor; 9],
    /// Active activities as a bitmask; the constructor leaves `{CORE, IDLE}`.
    active: u16,
    /// `Brain.lastScheduleUpdate`, initialized to -9999.
    last_schedule_update: i64,
    walk_target: Option<WalkTarget>,
    look_target: bool,
    home: bool,
    job_site: bool,
    potential_job_site: bool,
    meeting_point: bool,
    hurt_by: bool,
    nearest_hostile: bool,
    nearest_visible_living: bool,
    nearest_visible_item: bool,
    trading_player: bool,
    /// Per table entry: status, and the `Behavior` end timestamp (only `PanicTrigger` uses it).
    status: [Status; TABLE_LEN],
    end: [i64; TABLE_LEN],
    /// The iteration order: priority ascending, then activity bucket, then insertion order.
    order: Vec<usize>,
    /// `AcquirePoi`'s `nextScheduled` MutableLong, per index.
    acquire_next: [i64; 3],
    /// `SetClosestHomeAsWalkTarget`'s rate-limit MutableLong (child 0 of `RunOne` 0).
    home_last_check: i64,
    /// Per `RunOne`: the current shuffled child order.
    runone_order: [Vec<usize>; 2],
    /// Per `RunOne` child: status, `DoNothing` end timestamp.
    child_status: [[Status; 4]; 2],
    child_end: [[i64; 4]; 2],
}

impl Brain {
    /// The brain a summon builds: the seventeen shuffling randoms (unseeded-source turns #2-#18,
    /// taken in package construction order), then the nine sensor delays drawn on the body's own
    /// random (`Sensor.randomlyDelayStart`), then the constructor's `{CORE}` + default activity,
    /// then `registerBrainGoals`' schedule read at the construction game time.
    pub fn new(
        def: &'static Def,
        next_seed: &mut dyn FnMut() -> i64,
        entity_random: &mut JavaRandom,
        game_time: i64,
        day_time: i64,
    ) -> Brain {
        let mut shuffling = [JavaRandom::new(0); 17];
        for s in shuffling.iter_mut() {
            *s = JavaRandom::new(next_seed());
        }
        let mut sensors = [Sensor { scan_rate: 0, time_to_tick: 0 }; 9];
        for (s, rate) in sensors.iter_mut().zip(def.sensor_rates) {
            s.scan_rate = rate;
            s.time_to_tick = entity_random.next_int(rate as i32) as i64;
        }
        let mut order: Vec<usize> = (0..TABLE.len()).collect();
        order.sort_by_key(|&i| (TABLE[i].priority, bucket(TABLE[i].activity)));
        let mut brain = Brain {
            shuffling,
            sensors,
            active: Activity::Core.bit() | Activity::Idle.bit(),
            last_schedule_update: -9999,
            walk_target: None,
            look_target: false,
            home: false,
            job_site: false,
            potential_job_site: false,
            meeting_point: false,
            hurt_by: false,
            nearest_hostile: false,
            nearest_visible_living: false,
            nearest_visible_item: false,
            trading_player: false,
            status: [Status::Stopped; TABLE_LEN],
            end: [0; TABLE_LEN],
            order,
            acquire_next: [0; 3],
            home_last_check: 0,
            runone_order: [Vec::new(), Vec::new()],
            child_status: [[Status::Stopped; 4]; 2],
            child_end: [[0; 4]; 2],
        };
        // `registerBrainGoals`: setSchedule(VILLAGER_ACTIVITY), then updateActivityFromSchedule at
        // the construction game time — the gate fires (lastScheduleUpdate starts at -9999).
        brain.update_activity_from_schedule(game_time, day_time);
        brain
    }

    fn is_active(&self, activity: Activity) -> bool {
        self.active & activity.bit() != 0
    }

    fn mem(&self, m: Mem) -> bool {
        match m {
            Mem::WalkTarget => self.walk_target.is_some(),
            Mem::LookTarget => self.look_target,
            Mem::Home => self.home,
            Mem::JobSite => self.job_site,
            Mem::PotentialJobSite => self.potential_job_site,
            Mem::MeetingPoint => self.meeting_point,
            Mem::NearestVisibleLiving => self.nearest_visible_living,
            Mem::NearestVisibleItem => self.nearest_visible_item,
            Mem::TradingPlayer => self.trading_player,
        }
    }

    /// `Brain.setActiveActivity`: the core activities plus the one; the other activities' memories
    /// are erased (none are modeled).
    fn set_active(&mut self, activity: Activity) {
        if self.is_active(activity) {
            return;
        }
        self.active = Activity::Core.bit() | activity.bit();
    }

    /// `Brain.activityRequirementsAreMet`: WORK needs JOB_SITE present, MEET needs MEETING_POINT
    /// present, every other registered activity has an empty requirement set.
    fn requirements_met(&self, activity: Activity) -> bool {
        match activity {
            Activity::Work => self.job_site,
            Activity::Meet => self.meeting_point,
            _ => true,
        }
    }

    fn set_active_if_possible(&mut self, activity: Activity) {
        if self.requirements_met(activity) {
            self.set_active(activity);
        } else {
            self.set_active(Activity::Idle); // useDefaultActivity
        }
    }

    /// `Brain.updateActivityFromSchedule`: re-read the schedule when more than twenty game ticks
    /// have passed since the last read.
    fn update_activity_from_schedule(&mut self, game_time: i64, day_time: i64) {
        if game_time - self.last_schedule_update > 20 {
            self.last_schedule_update = game_time;
            let activity = schedule_activity(day_time);
            if !self.is_active(activity) {
                self.set_active_if_possible(activity);
            }
        }
    }

    /// One brain tick: sensors, then start each stopped behavior, then tick each running one.
    /// `body` is the entity's own random, `level` the level's (`ServerLevel.random`).
    pub fn tick(
        &mut self,
        world: &impl World,
        body: &mut (impl RandomSource + ?Sized),
        level: &mut (impl RandomSource + ?Sized),
        game_time: i64,
        day_time: i64,
        pos: Vec3,
        senses: &Senses,
    ) {
        let gt = game_time;
        // `tickSensors`: the countdown; `doTick`'s memory write is not ported (module doc).
        for s in self.sensors.iter_mut() {
            s.time_to_tick -= 1;
            if s.time_to_tick <= 0 {
                s.time_to_tick = s.scan_rate;
            }
        }
        let order = self.order.clone();
        // `startEachNonRunningBehavior`.
        for &i in order.iter() {
            let e = TABLE[i];
            if !self.is_active(e.activity) || self.status[i] != Status::Stopped {
                continue;
            }
            self.try_start(i, world, body, level, gt, day_time, pos, senses);
        }
        // `tickEachRunningBehavior` over `getRunningBehaviors` — no activity filter.
        for &i in order.iter() {
            if self.status[i] == Status::Running {
                self.tick_or_stop(i, world, body, level, gt, pos, senses);
            }
        }
    }

    /// `BehaviorControl.tryStart` for one table entry.
    #[allow(clippy::too_many_arguments)]
    fn try_start(
        &mut self,
        i: usize,
        world: &impl World,
        body: &mut (impl RandomSource + ?Sized),
        level: &mut (impl RandomSource + ?Sized),
        gt: i64,
        day_time: i64,
        pos: Vec3,
        senses: &Senses,
    ) -> bool {
        match TABLE[i].kind {
            Kind::PanicTrigger => {
                // `Behavior.tryStart`: no entry condition, default extra conditions (true).
                self.status[i] = Status::Running;
                let d = level.next_int(60 + 1 - 60); // min=max=60
                self.end[i] = gt + 60 + d as i64;
                // `start`: isHurt || hasHostile — both memories absent here, so nothing.
                true
            }
            Kind::RaidStatus => {
                // `OneShot.tryStart` → trigger `lambda$create$1`.
                if level.next_int(20) != 0 {
                    return false;
                }
                // getRaidAt(blockPosition): no raids exist in the law, so the branch is skipped.
                self.status[i] = Status::Running;
                true
            }
            Kind::UpdateActivity => {
                // trigger `lambda$create$1`: re-read the schedule, then return true.
                self.update_activity_from_schedule(gt, day_time);
                self.status[i] = Status::Running;
                true
            }
            Kind::AcquirePoi(k) => {
                // Declarative gates: the inner OneShot gates absent(mem2), the wrapper (only when
                // mem1 != mem2, i.e. JOB_SITE) gates absent(mem1).
                if self.mem(ACQUIRE_MEM[k]) || (k == 0 && self.potential_job_site) {
                    return false;
                }
                // trigger `lambda$create$3`. The checkBaby flag only matters for a baby; this is
                // an adult villager, so the arm is never taken.
                let _is_baby = false;
                if ACQUIRE_CHECK_BABY[k] && _is_baby {
                    return false;
                }
                if self.acquire_next[k] == 0 {
                    self.acquire_next[k] = gt + level.next_int(20) as i64;
                    return false;
                }
                if gt < self.acquire_next[k] {
                    return false;
                }
                self.acquire_next[k] = gt + 20 + level.next_int(20) as i64;
                // The POI scan and `findPathToPois`: no POI manager in the law, so no path.
                false
            }
            Kind::RunOne(r) => self.runone_try_start(r, world, body, level, gt, pos, senses),
            // The remaining kinds never start in a world whose memories are absent and whose body
            // is dry and sky-open. Each gate is named; the arm behind a passing gate is not ported.
            Kind::Swim => {
                // gate: isInWater || isInLava; the water arm is not ported.
                if !(senses.in_water || senses.in_lava) {
                    return false;
                }
                false
            }
            Kind::InteractWithDoor | Kind::MoveToTargetSink => {
                // gate: WALK_TARGET present; the door / navigation arm is not ported.
                if !self.mem(Mem::WalkTarget) {
                    return false;
                }
                false
            }
            Kind::LookAtTargetSink => {
                // gate: LOOK_TARGET present; the look arm is not ported.
                if !self.mem(Mem::LookTarget) {
                    return false;
                }
                false
            }
            Kind::ValidateNearbyPoi | Kind::SetWalkTargetFromBlockMemory | Kind::SleepInBed => {
                // gate: the block memory present (HOME, or JOB_SITE / POTENTIAL_JOB_SITE for the
                // CORE pair); the POI validation arm is not ported.
                if !self.mem(Mem::Home) && !self.mem(Mem::JobSite) && !self.mem(Mem::PotentialJobSite) {
                    return false;
                }
                false
            }
            Kind::WakeUp | Kind::ReactToBell => false, // gates: sleeping / a bell memory — absent
            Kind::PoiCompetitorScan | Kind::GoToPotentialJobSite | Kind::YieldJobSite
            | Kind::AssignProfessionFromJobSite | Kind::ResetProfession => {
                // gates: JOB_SITE / POTENTIAL_JOB_SITE present; the arms are not ported.
                if !self.mem(Mem::JobSite) && !self.mem(Mem::PotentialJobSite) {
                    return false;
                }
                false
            }
            Kind::LookAndFollowTradingPlayerSink => {
                // gate: TRADING_PLAYER present; the arm is not ported.
                if !self.mem(Mem::TradingPlayer) {
                    return false;
                }
                false
            }
            Kind::GoToWantedItem => {
                // gate: a visible wanted item present; the arm is not ported.
                if !self.mem(Mem::NearestVisibleItem) {
                    return false;
                }
                false
            }
        }
    }

    /// `BehaviorControl.tickOrStop` for one table entry.
    fn tick_or_stop(
        &mut self,
        i: usize,
        world: &impl World,
        body: &mut (impl RandomSource + ?Sized),
        level: &mut (impl RandomSource + ?Sized),
        gt: i64,
        pos: Vec3,
        senses: &Senses,
    ) {
        match TABLE[i].kind {
            Kind::PanicTrigger => {
                // `Behavior.tickOrStop`: timed out, or `canStillUse` (isHurt || hasHostile) false.
                if gt > self.end[i] || !(self.hurt_by || self.nearest_hostile) {
                    self.status[i] = Status::Stopped;
                }
                // The tick arm (`gameTime % 100 == 0` → spawnGolemIfNeeded) never runs while
                // canStillUse is false, which is every tick here.
            }
            Kind::RunOne(r) => self.runone_tick_or_stop(r, world, body, level, gt, pos, senses),
            // Every `OneShot` stops on its first tick; the inert `Behavior`s never run.
            _ => self.status[i] = Status::Stopped,
        }
    }

    /// The table index of a `RunOne` entry.
    fn runone_entry(r: usize) -> usize {
        TABLE.iter().position(|e| e.kind == Kind::RunOne(r)).expect("runone entry")
    }

    /// `GateBehavior.tryStart` for a `RunOne`: gate, shuffle, then RUN_ONE over the children.
    fn runone_try_start(
        &mut self,
        r: usize,
        world: &impl World,
        body: &mut (impl RandomSource + ?Sized),
        level: &mut (impl RandomSource + ?Sized),
        gt: i64,
        pos: Vec3,
        senses: &Senses,
    ) -> bool {
        if r == 0 && self.home {
            return false; // gate {HOME: VALUE_ABSENT}
        }
        self.status[Self::runone_entry(r)] = Status::Running;
        // `ShufflingList.shuffle`: one nextFloat per child in insertion order, then a stable
        // ascending sort by `randWeight = -pow((double) f, (double) (1.0f / (float) weight))`.
        let children = RUNONE_CHILDREN[r];
        let weights = RUNONE_WEIGHTS[r];
        let n = children.len();
        let mut keys = [0.0f64; 4];
        for i in 0..n {
            let f = self.shuffling[RUNONE_RANDOM[r]].next_float();
            keys[i] = -((f as f64).powf((1.0f32 / weights[i] as f32) as f64));
        }
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| keys[a].total_cmp(&keys[b])); // stable; Java Double.compare order
        self.runone_order[r] = order;
        // `RunningPolicy.RUN_ONE`: the first stopped child that starts ends the iteration.
        let order = self.runone_order[r].clone();
        for ci in order {
            if self.child_status[r][ci] == Status::Stopped
                && self.child_try_start(r, ci, world, body, level, gt, pos, senses)
            {
                break;
            }
        }
        true
    }

    /// `GateBehavior.tickOrStop`: tick the running children, then stop when none runs.
    fn runone_tick_or_stop(
        &mut self,
        r: usize,
        world: &impl World,
        body: &mut (impl RandomSource + ?Sized),
        level: &mut (impl RandomSource + ?Sized),
        gt: i64,
        pos: Vec3,
        senses: &Senses,
    ) {
        let order = self.runone_order[r].clone();
        for ci in order {
            if self.child_status[r][ci] == Status::Running {
                self.child_tick_or_stop(r, ci, world, body, level, gt, pos, senses);
            }
        }
        let any_running =
            (0..RUNONE_CHILDREN[r].len()).any(|ci| self.child_status[r][ci] == Status::Running);
        if !any_running {
            // `doStop`: stop the running children (none) and erase the exit memories (none).
            self.status[Self::runone_entry(r)] = Status::Stopped;
        }
    }

    /// One `RunOne` child's `tryStart`.
    #[allow(clippy::too_many_arguments)]
    fn child_try_start(
        &mut self,
        r: usize,
        ci: usize,
        world: &impl World,
        body: &mut (impl RandomSource + ?Sized),
        level: &mut (impl RandomSource + ?Sized),
        gt: i64,
        pos: Vec3,
        senses: &Senses,
    ) -> bool {
        match RUNONE_CHILDREN[r][ci] {
            Child::SetClosestHome => {
                // Gates: absent(WALK_TARGET), absent(HOME).
                if self.walk_target.is_some() || self.home {
                    return false;
                }
                // trigger `lambda$create$2`: the rate gate `gameTime - lastCheck < RATE (20)`.
                if gt - self.home_last_check < 20 {
                    return false;
                }
                // `findClosest(home POI, 48, ANY)`: no POI manager in the law, so the Optional is
                // empty and the trigger returns false **before** the draw that re-arms the rate.
                false
            }
            Child::InsideBrownianWalk => {
                if self.walk_target.is_some() {
                    return false; // gate absent(WALK_TARGET)
                }
                if senses.sky.1 {
                    return false; // canSeeSky(blockPosition)
                }
                // The underground arm shuffles with `Collections.shuffle(List)` — a
                // nanoTime-seeded `java.util.Random` in the jar itself, so it is not ported.
                false
            }
            Child::GoToClosestVillage => {
                if self.walk_target.is_some() {
                    return false; // gate absent(WALK_TARGET)
                }
                // trigger `lambda$create$2`.
                if self.is_village(pos) {
                    return false;
                }
                let dist = self.sections_to_village(block_pos(pos));
                let mut best: Option<Vec3> = None;
                for _ in 0..5 {
                    let Some(p) = self.land_random_pos(world, body, pos, 15, 7) else {
                        continue;
                    };
                    let d = self.sections_to_village(block_pos(p));
                    if d < dist {
                        best = Some(p);
                        break;
                    }
                    if d == dist {
                        best = Some(p);
                    }
                }
                if let Some(p) = best {
                    // `new WalkTarget(pos, speed 0.5f, closeEnough 4)` set into WALK_TARGET.
                    self.walk_target = Some(WalkTarget { pos: p, speed: 0.5, close_enough: 4 });
                }
                self.child_status[r][ci] = Status::Running;
                true // the trigger returns true whether or not a position was found
            }
            Child::LookVillager | Child::LookPlayer => {
                // Gates: absent(LOOK_TARGET), present(NEAREST_VISIBLE_LIVING_ENTITIES).
                if self.mem(Mem::LookTarget) || !self.mem(Mem::NearestVisibleLiving) {
                    return false;
                }
                // The trigger's nearest-entity query: no other bodies in these worlds.
                false
            }
            Child::DoNothing(k) => {
                // `DoNothing.tryStart`: always starts, and draws its duration on the level.
                let (min, max) = CHILD_MINMAX[k];
                self.child_status[r][ci] = Status::Running;
                let d = level.next_int(max + 1 - min);
                self.child_end[r][ci] = gt + min as i64 + d as i64;
                true
            }
        }
    }

    /// One `RunOne` child's `tickOrStop`.
    fn child_tick_or_stop(
        &mut self,
        r: usize,
        ci: usize,
        _world: &impl World,
        _body: &mut (impl RandomSource + ?Sized),
        _level: &mut (impl RandomSource + ?Sized),
        gt: i64,
        _pos: Vec3,
        _senses: &Senses,
    ) {
        match RUNONE_CHILDREN[r][ci] {
            Child::DoNothing(_) => {
                // `DoNothing.tickOrStop`: stop when the game time passes the end timestamp.
                if gt > self.child_end[r][ci] {
                    self.child_status[r][ci] = Status::Stopped;
                }
            }
            // Every other child is a `OneShot`: `tickOrStop` is `doStop`.
            _ => self.child_status[r][ci] = Status::Stopped,
        }
    }

    /// `ServerLevel.isVillage`: no POI manager exists in the law, so no position is a village.
    fn is_village(&self, _pos: Vec3) -> bool {
        false
    }

    /// `PoiManager.sectionsToVillage`: with no POI manager the answer is uniform, which is what
    /// an empty world gives; the value only orders positions, never spends a draw.
    fn sections_to_village(&self, _pos: BlockPos) -> i64 {
        0
    }

    /// `LandRandomPos.getPos(mob, xz, y, score)` → `RandomPos.generateRandomPos`: ten attempts,
    /// each a `generateRandomDirection` (three draws on the **body's** random) then the
    /// toward-direction validation; the best-scoring position or none.
    fn land_random_pos(
        &mut self,
        world: &impl World,
        body: &mut (impl RandomSource + ?Sized),
        mob_pos: Vec3,
        xz: i32,
        y: i32,
    ) -> Option<Vec3> {
        // `GoalUtils.mobRestricted(mob, xz)`: a villager carries no restriction, so the
        // `isRestricted` arm of the toward-direction check is skipped.
        let mut best: Option<BlockPos> = None;
        let mut best_score = f64::NEG_INFINITY;
        for _ in 0..10 {
            // The supplier `lambda$getPos$0`: `generateRandomDirection` first — the draws happen
            // whatever the validation answers.
            let dx = body.next_int(2 * xz + 1) - xz;
            let dy = body.next_int(2 * y + 1) - y;
            let dz = body.next_int(2 * xz + 1) - xz;
            // `LandRandomPos.generateRandomPosTowardDirection(mob, xz, restricted, dir)`: the
            // inner `RandomPos` overload draws jitter only when `mob.hasHome()` (false here), so
            // the target is the mob's position plus the direction.
            let target = block_pos(Vec3::new(
                mob_pos.x + dx as f64,
                mob_pos.y + dy as f64,
                mob_pos.z + dz as f64,
            ));
            // `GoalUtils.isOutsideLimits`: near the origin, inside the border.
            // `GoalUtils.isNotStable` = !`PathNavigation.isStableDestination` = the block below
            // is not solid-render; a failed check makes the supplier return null.
            if !is_solid_render(world.block([target[0], target[1] - 1, target[2]])) {
                continue;
            }
            // `movePosUpOutOfSolid`: walk up while the position itself is solid.
            let mut p = target;
            while is_solid_render(world.block(p)) {
                p = [p[0], p[1] + 1, p[2]];
            }
            // The score is `-sectionsToVillage(p)` — uniform here, so the first best wins.
            let score = -(self.sections_to_village(p) as f64);
            if score > best_score {
                best_score = score;
                best = Some(p);
            }
        }
        // `Vec3.atBottomCenterOf`.
        best.map(|p| Vec3::new(p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5))
    }
}

/// `BlockState.isSolidRender` as the law's cell model answers it: not air, and a collision shape.
/// (Also `GoalUtils.isSolid` for `movePosUpOutOfSolid`'s walk.)
fn is_solid_render(b: &Block) -> bool {
    !b.air && !b.shape.is_empty()
}

/// The adult villager schedule (`data/minecraft/timeline/villager_schedule.json`, track
/// `minecraft:gameplay/villager_activity`, period 24000): keyframes 10→idle, 2000→work,
/// 9000→meet, 11000→idle, 12000→rest, and the wrap segment that holds **rest** from the last
/// keyframe around the period edge up to the first — so `[0, 10)` reads rest.
pub fn schedule_activity(day_time: i64) -> Activity {
    let t = day_time.rem_euclid(24000);
    if t < 10 {
        Activity::Rest
    } else if t < 2000 {
        Activity::Idle
    } else if t < 9000 {
        Activity::Work
    } else if t < 11000 {
        Activity::Meet
    } else if t < 12000 {
        Activity::Idle
    } else {
        Activity::Rest
    }
}

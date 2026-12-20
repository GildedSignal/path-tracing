//! `brain`: the Mojang Brain, ported from the 26.2 jar (`Brain`, `ActivityData`, `Behavior`,
//! `OneShot`, `GateBehavior`/`RunOne`, `ShufflingList`, `DoNothing`, `Sensor`, and the kinds'
//! brain providers — `Villager`'s packages and `WardenAi`). A brain is a **table row per kind**:
//! [`def`] returns the row, and every mechanism — activities with their behavior priorities and
//! entry conditions, sensors with their scan rates, memories, the shuffling randoms, the schedule
//! and the post-tick tail — is data in the row, not a case in the tick. The villager is the first
//! row, the warden the second.
//!
//! A brain ticks **every** tick (the goal-selector parity gate does not touch it; a kind with a
//! brain registers no goals): sensors count down, then every stopped behavior of every active
//! activity is tried in the jar's order — priority ascending (`TreeMap`), then the activity
//! HashMap's bucket order, then insertion order (`LinkedHashSet`) — and every running behavior is
//! ticked in that same order (`getRunningBehaviors` holds no activity filter).
//!
//! The draws are the trace: a `Behavior.tryStart` spends `min + level.random.nextInt(max+1-min)`;
//! a declarative `OneShot` spends whatever its trigger spends and never a duration; a `RunOne`
//! shuffles its children on its **own** `RandomSource.create()` seed (one unseeded-source turn per
//! `ShufflingList`, taken at construction in package order) with `key = -pow(f, 1.0f/weight)` and a
//! stable ascending sort; `DoNothing` draws its duration on the level's random; `RandomStroll` and
//! `GoToClosestVillage` spend their position search on the **body's** random (`LandRandomPos` →
//! `RandomPos`, ten attempts of three `nextInt`s).
//!
//! What a row does not carry is named where it is read: the sensors' `doTick` memory writes (no
//! sensing stack in the law), the POI queries (`isVillage`, `sectionsToVillage`, `findClosest`)
//! answer empty, `MoveToTargetSink`'s start conditions are ported — including the
//! `DefaultRandomPos.getPosTowards` fallback search a null path triggers — but `createPath`
//! itself answers null (no pathfinder), so no behavior ever walks, the warden's vibration
//! listener and anger management are not ported (its own landing vibration is refused by
//! `canTargetEntity` — a warden never targets a warden — so no vibration is ever received in these
//! worlds), and behavior arms behind gates that never pass in the target scenarios are named but
//! not ported.

use crate::math::{JavaRandom, RandomSource};
use crate::mob::Senses;
use crate::world::{Block, BlockPos, World};
use crate::{block_pos, Vec3};

/// `Activity`, in registry order (`Activity` static init). Its `hashCode` is the name's Java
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
    Fight,
    Celebrate,
    AdmireItem,
    Avoid,
    Ride,
    PlayDead,
    LongJump,
    Ram,
    Tongue,
    Swim,
    LaySpawn,
    Sniff,
    Investigate,
    Roar,
    Emerge,
    Dig,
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
            Activity::Fight => "fight",
            Activity::Celebrate => "celebrate",
            Activity::AdmireItem => "admire_item",
            Activity::Avoid => "avoid",
            Activity::Ride => "ride",
            Activity::PlayDead => "play_dead",
            Activity::LongJump => "long_jump",
            Activity::Ram => "ram",
            Activity::Tongue => "tongue",
            Activity::Swim => "swim",
            Activity::LaySpawn => "lay_spawn",
            Activity::Sniff => "sniff",
            Activity::Investigate => "investigate",
            Activity::Roar => "roar",
            Activity::Emerge => "emerge",
            Activity::Dig => "dig",
        }
    }
    fn bit(self) -> u32 {
        1u32 << (self as u32)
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

/// `MemoryStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemStatus {
    Registered,
    Present,
    Absent,
}

/// `MemoryModuleType` — the memories a row's gates and conditions read. Registration (the slot
/// existing) is its own bit: the jar's `Brain.checkMemory` answers **false** for an unregistered
/// memory whatever the status, and the declarative conditions resolve to null the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mem {
    WalkTarget,
    LookTarget,
    Home,
    JobSite,
    PotentialJobSite,
    MeetingPoint,
    NearestVisibleLiving,
    NearestVisibleItem,
    TradingPlayer,
    HurtBy,
    NearestHostile,
    IsEmerging,
    IsSniffing,
    RoarTarget,
    AttackTarget,
    DigCooldown,
    SniffCooldown,
    DisturbanceLocation,
    CantReachWalkTargetSince,
    Path,
    NearestAttackable,
    RoarSoundCooldown,
    RoarSoundDelay,
    SonicBoomCooldown,
    SonicBoomSoundCooldown,
    SonicBoomSoundDelay,
    VibrationCooldown,
    TouchCooldown,
    RecentProjectile,
    NearestVisibleNemesis,
    NearestPlayers,
    NearestVisiblePlayer,
    NearestVisibleAttackablePlayer,
    NearestVisibleAttackablePlayers,
    NearestLivingEntities,
    NearestVisibleLivingEntities,
}

impl Mem {
    fn bit(self) -> u64 {
        1u64 << (self as u32)
    }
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

/// A sensor row: the provider's order, the scan rate, and the memories `requires()` registers.
#[derive(Clone, Debug)]
pub struct SensorRow {
    pub name: &'static str,
    pub rate: i64,
    pub requires: &'static [Mem],
}

/// A `WalkTarget` memory value: the position, the speed and the close-enough distance.
#[derive(Clone, Copy, Debug, PartialEq)]
struct WalkTarget {
    pos: Vec3,
    speed: f32,
    close_enough: i32,
}

/// One behavior of a row: its priority, its kind, and the entry conditions the jar attaches
/// (a `Behavior`'s entry-condition map, or a declarative behavior's memory conditions). The
/// conditions are evaluated with `Brain.checkMemory` semantics before the kind's own arm runs.
#[derive(Clone, Copy, Debug)]
pub struct BehaviorRow {
    pub priority: i32,
    pub kind: Kind,
    pub entry: &'static [(Mem, MemStatus)],
}

/// One activity of a row (`ActivityData`): the behavior-priority pairs in insertion order, the
/// validity `conditions`, and the memories erased when the activity stops.
#[derive(Clone, Debug)]
pub struct ActivityRow {
    pub activity: Activity,
    pub conditions: &'static [(Mem, MemStatus)],
    pub erase: &'static [Mem],
    pub behaviors: &'static [BehaviorRow],
}

/// One `RunOne` child: its weight in the shuffle and its kind.
#[derive(Clone, Copy, Debug)]
pub struct ChildRow {
    pub weight: i32,
    pub kind: Kind,
}

/// A `RunOne` (`GateBehavior` with `SHUFFLED` + `RUN_ONE`): the entry gate, the children in
/// insertion order, and which shuffling random is its `ShufflingList`'s.
#[derive(Clone, Debug)]
pub struct RunOneRow {
    pub gate: &'static [(Mem, MemStatus)],
    pub children: &'static [ChildRow],
    pub random: usize,
}

/// How a row's active activity is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleKind {
    /// The villager: `registerBrainGoals` sets the schedule and reads it at construction; the
    /// `UpdateActivityFromSchedule` behavior re-reads it every twenty ticks.
    VillagerTimeline,
    /// No schedule attribute; the kind's `customServerAiStep` tail picks the activity.
    None,
}

/// What runs after `Brain.tick` in the kind's `customServerAiStep`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TailKind {
    /// `Villager.customServerAiStep`'s raid check: one `nextInt(100)` on the body's random.
    VillagerRaid,
    /// `Warden.customServerAiStep`'s `WardenAi.updateActivity`: `setActiveActivityToFirstValid`.
    WardenUpdate,
    None,
}

/// What a kind's brain is built from: the whole table row.
#[derive(Clone, Debug)]
pub struct Def {
    pub kind: &'static str,
    /// The provider's memory list (registered at construction).
    pub memories: &'static [Mem],
    /// The provider's sensors, in order.
    pub sensors: &'static [SensorRow],
    /// The `ActivitySupplier`'s `ActivityData` list, in provider order.
    pub activities: &'static [ActivityRow],
    /// The `RunOne`s, in construction order (their `ShufflingList` randoms take the unseeded
    /// turns in this order).
    pub runones: &'static [RunOneRow],
    /// How many unseeded-source turns the construction spends on `ShufflingList` randoms.
    pub shuffling: usize,
    /// `Brain.defaultActivity` (`IDLE` for both rows).
    pub default_activity: Activity,
    pub schedule: ScheduleKind,
    pub tail: TailKind,
    /// `WardenAi.updateActivity`'s list, for the `WardenUpdate` tail.
    pub update_order: &'static [Activity],
}

/// A behavior kind. The villager's arms are the verified port; the warden's arms name their
/// gates, and the arm behind a gate that never passes in the target scenarios is not ported.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// `Swim(0.8f)`: gate `shouldSwim`; the water arm is not ported.
    Swim,
    InteractWithDoor,
    /// `LookAtTargetSink(min, max)`: a `Behavior` gated on `LOOK_TARGET` present.
    LookAtTargetSink { min: i32, max: i32 },
    /// `VillagerPanicTrigger`: a `Behavior` (min=max=60) that always starts and stops same tick.
    PanicTrigger,
    WakeUp,
    ReactToBell,
    /// `SetRaidStatus.create()`: a `OneShot` whose trigger draws `nextInt(20)` on the level.
    RaidStatus,
    /// `ValidateNearbyPoi.create(pred, memory)`: gate the memory present.
    ValidateNearbyPoi,
    /// `MoveToTargetSink`: gated on `WALK_TARGET` present; the navigation arm is not ported.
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
    /// `RunOne`: index into [`Def::runones`].
    RunOne(usize),
    /// `UpdateActivityFromSchedule.create()`: a `OneShot` whose trigger re-reads the schedule.
    UpdateActivity,
    /// `SetClosestHomeAsWalkTarget` (a `RunOne` child).
    SetClosestHome,
    /// `InsideBrownianWalk` (a `RunOne` child).
    InsideBrownianWalk,
    /// `GoToClosestVillage` (a `RunOne` child).
    GoToClosestVillage,
    /// `DoNothing(min, max)` (a `RunOne` child): always starts, draws its duration on the level.
    DoNothing { min: i32, max: i32 },
    /// `SetEntityLookTarget(VILLAGER, 8)` (a `RunOne` child).
    LookVillager,
    /// `SetEntityLookTarget(PLAYER, 8)` (a `RunOne` child).
    LookPlayer,
    // ---- the warden's row (`WardenAi`) ----
    /// `SetWardenLookTarget.create()`: declarative `OneShot`; looks at the disturbance location
    /// or roar target.
    SetWardenLookTarget,
    /// `SetRoarTarget.create(...)`: declarative `OneShot`; needs an anger target (none ported).
    SetRoarTarget,
    /// `TryToSniff.create()`: declarative `OneShot`; sets `IS_SNIFFING` and samples the sniff
    /// cooldown on the level's random.
    TryToSniff,
    /// `RandomStroll.stroll(speed)`: declarative `OneShot` (a `RunOne` child); its trigger runs
    /// the `LandRandomPos` search on the body's random, sets or erases `WALK_TARGET`, and returns
    /// true whether or not a position was found.
    RandomStroll { speed: f32 },
    /// `Digging(duration)`: a `Behavior` gated on `ATTACK_TARGET`/`WALK_TARGET` absent and
    /// `onGround || inWater || inLava`; starts the digging pose.
    Digging { duration: i32 },
    /// `ForceUnmount`: a `Behavior` whose extra condition is `isPassenger`.
    ForceUnmount,
    /// `Emerging(duration)`: a `Behavior` gated on `IS_EMERGING` present.
    Emerging { duration: i32 },
    /// `Roar`: a `Behavior` gated on `ROAR_TARGET` present.
    Roar { duration: i32 },
    /// `Sniffing(duration)`: a `Behavior` gated on `IS_SNIFFING` present.
    Sniffing { duration: i32 },
    /// `SonicBoom`: a `Behavior` gated on `ATTACK_TARGET` present.
    SonicBoom,
    /// `WardenAi.DIG_COOLDOWN_SETTER`: declarative `OneShot` that re-arms `DIG_COOLDOWN`.
    DigCooldownSetter,
    /// `StopAttackingIfTargetInvalid.create(...)` (FIGHT only; arm not ported).
    StopAttackingIfTargetInvalid,
    /// `SetEntityLookTarget.create(...)` (FIGHT only; arm not ported).
    SetEntityLookTarget,
    /// `SetWalkTargetFromAttackTargetIfTargetOutOfReach.create(...)` (FIGHT only; not ported).
    SetWalkTargetFromAttackTarget,
    /// `MeleeAttack.create(cooldown)` (FIGHT only; arm not ported).
    MeleeAttack { cooldown: i32 },
    /// `GoToTargetLocation.create(...)` (INVESTIGATE only; arm not ported).
    GoToTargetLocation,
}

const fn row(priority: i32, kind: Kind) -> BehaviorRow {
    BehaviorRow { priority, kind, entry: &[] }
}

const fn row_entry(priority: i32, kind: Kind, entry: &'static [(Mem, MemStatus)]) -> BehaviorRow {
    BehaviorRow { priority, kind, entry }
}

/// `AcquirePoi`'s memory each index acquires, and its `checkBaby` flag (`create`'s boolean).
const ACQUIRE_MEM: [Mem; 3] = [Mem::JobSite, Mem::Home, Mem::MeetingPoint];
const ACQUIRE_CHECK_BABY: [bool; 3] = [true, false, true];

// ---------------------------------------------------------------------------
// The villager row — `Villager`'s provider: the nine sensors, then the packages.
// ---------------------------------------------------------------------------

/// The villager's nine sensors (`SensorType` order in the provider), with their scan rates.
const VILLAGER_SENSORS: &[SensorRow] = &[
    SensorRow { name: "nearest_living_entities", rate: 20, requires: &[] },
    SensorRow { name: "nearest_players", rate: 20, requires: &[] },
    SensorRow { name: "nearest_items", rate: 20, requires: &[] },
    SensorRow { name: "nearest_bed", rate: 20, requires: &[] },
    SensorRow { name: "hurt_by", rate: 20, requires: &[] },
    SensorRow { name: "villager_hostiles", rate: 20, requires: &[] },
    SensorRow { name: "villager_babies", rate: 20, requires: &[] },
    SensorRow { name: "secondary_pois", rate: 40, requires: &[] },
    SensorRow { name: "golem_detected", rate: 200, requires: &[] },
];

/// The villager's CORE package (`getCorePackage`, profession NONE, speed 0.5), in order.
const VILLAGER_CORE: &[BehaviorRow] = &[
    row(0, Kind::Swim),
    row(0, Kind::InteractWithDoor),
    row(0, Kind::LookAtTargetSink { min: 45, max: 90 }),
    row(0, Kind::PanicTrigger),
    row(0, Kind::WakeUp),
    row(0, Kind::ReactToBell),
    row(0, Kind::RaidStatus),
    row(0, Kind::ValidateNearbyPoi),
    row(0, Kind::ValidateNearbyPoi),
    row(1, Kind::MoveToTargetSink),
    row(2, Kind::PoiCompetitorScan),
    row(3, Kind::LookAndFollowTradingPlayerSink),
    row(5, Kind::GoToWantedItem),
    row(6, Kind::AcquirePoi(0)), // JOB_SITE
    row(7, Kind::GoToPotentialJobSite),
    row(8, Kind::YieldJobSite),
    row(10, Kind::AcquirePoi(1)), // HOME
    row(10, Kind::AcquirePoi(2)), // MEETING_POINT
    row(10, Kind::AssignProfessionFromJobSite),
    row(10, Kind::ResetProfession),
];

/// The villager's REST package (`getRestPackage`), in order.
const VILLAGER_REST: &[BehaviorRow] = &[
    row(2, Kind::SetWalkTargetFromBlockMemory),
    row(3, Kind::ValidateNearbyPoi),
    row(3, Kind::SleepInBed),
    row(5, Kind::RunOne(0)),
    row(5, Kind::RunOne(1)),
    row(99, Kind::UpdateActivity),
];

/// The villager's two `RunOne`s. REST-own gates `{HOME: VALUE_ABSENT}`; the minimal-look
/// `RunOne(List)` gates nothing. Their `ShufflingList` randoms are creation turns #7 and #8 of
/// the brain (0-based indices 5 and 6 of the seventeen).
const VILLAGER_RUNONES: &[RunOneRow] = &[
    RunOneRow {
        gate: &[(Mem::Home, MemStatus::Absent)],
        children: &[
            ChildRow { weight: 1, kind: Kind::SetClosestHome },
            ChildRow { weight: 4, kind: Kind::InsideBrownianWalk },
            ChildRow { weight: 2, kind: Kind::GoToClosestVillage },
            ChildRow { weight: 2, kind: Kind::DoNothing { min: 20, max: 40 } },
        ],
        random: 5,
    },
    RunOneRow {
        gate: &[],
        children: &[
            ChildRow { weight: 2, kind: Kind::LookVillager },
            ChildRow { weight: 2, kind: Kind::LookPlayer },
            ChildRow { weight: 8, kind: Kind::DoNothing { min: 30, max: 60 } },
        ],
        random: 6,
    },
];

/// The villager's activity rows. Only CORE and REST carry behaviors (the other packages are not
/// ported — inactive in the target scenarios); the conditions are what the schedule read queries.
const VILLAGER_ACTIVITIES: &[ActivityRow] = &[
    ActivityRow { activity: Activity::Core, conditions: &[], erase: &[], behaviors: VILLAGER_CORE },
    ActivityRow { activity: Activity::Idle, conditions: &[], erase: &[], behaviors: &[] },
    ActivityRow { activity: Activity::Work, conditions: &[(Mem::JobSite, MemStatus::Present)], erase: &[], behaviors: &[] },
    ActivityRow { activity: Activity::Play, conditions: &[], erase: &[], behaviors: &[] },
    ActivityRow { activity: Activity::Rest, conditions: &[], erase: &[], behaviors: VILLAGER_REST },
    ActivityRow { activity: Activity::Meet, conditions: &[(Mem::MeetingPoint, MemStatus::Present)], erase: &[], behaviors: &[] },
    ActivityRow { activity: Activity::Panic, conditions: &[], erase: &[], behaviors: &[] },
    ActivityRow { activity: Activity::Raid, conditions: &[], erase: &[], behaviors: &[] },
    ActivityRow { activity: Activity::PreRaid, conditions: &[], erase: &[], behaviors: &[] },
    ActivityRow { activity: Activity::Hide, conditions: &[], erase: &[], behaviors: &[] },
];

/// The villager's row. The seventeen shuffling turns are the packages' `ShufflingList`
/// constructions in package order; the two `RunOne`s hold turns #7 and #8 (indices 5 and 6).
pub static VILLAGER: Def = Def {
    kind: "minecraft:villager",
    memories: &[
        Mem::WalkTarget,
        Mem::LookTarget,
        Mem::Home,
        Mem::JobSite,
        Mem::PotentialJobSite,
        Mem::MeetingPoint,
        Mem::NearestVisibleLiving,
        Mem::NearestVisibleItem,
        Mem::TradingPlayer,
        Mem::HurtBy,
        Mem::NearestHostile,
    ],
    sensors: VILLAGER_SENSORS,
    activities: VILLAGER_ACTIVITIES,
    runones: VILLAGER_RUNONES,
    shuffling: 17,
    default_activity: Activity::Idle,
    schedule: ScheduleKind::VillagerTimeline,
    tail: TailKind::VillagerRaid,
    update_order: &[],
};

// ---------------------------------------------------------------------------
// The warden row — `Warden.BRAIN_PROVIDER`: four memories, two sensors, and
// `WardenAi.getActivities`' eight `ActivityData`.
// ---------------------------------------------------------------------------

const WARDEN_SENSORS: &[SensorRow] = &[
    SensorRow {
        name: "nearest_players",
        rate: 20,
        requires: &[
            Mem::NearestPlayers,
            Mem::NearestVisiblePlayer,
            Mem::NearestVisibleAttackablePlayer,
            Mem::NearestVisibleAttackablePlayers,
        ],
    },
    SensorRow {
        name: "warden_entity_sensor",
        rate: 20,
        requires: &[Mem::NearestLivingEntities, Mem::NearestVisibleLivingEntities, Mem::NearestAttackable],
    },
];

/// `WardenAi.initCoreActivity`: `ActivityData.create(CORE, 0, list)` — `createPriorityPairs`
/// increments the priority per behavior, so the four sit at 0, 1, 2, 3.
const WARDEN_CORE: &[BehaviorRow] = &[
    row(0, Kind::Swim),
    row_entry(1, Kind::SetWardenLookTarget, &[
        (Mem::LookTarget, MemStatus::Registered),
        (Mem::DisturbanceLocation, MemStatus::Registered),
        (Mem::RoarTarget, MemStatus::Registered),
        (Mem::AttackTarget, MemStatus::Absent),
    ]),
    row_entry(2, Kind::LookAtTargetSink { min: 45, max: 90 }, &[(Mem::LookTarget, MemStatus::Present)]),
    row_entry(3, Kind::MoveToTargetSink, &[
        (Mem::CantReachWalkTargetSince, MemStatus::Registered),
        (Mem::Path, MemStatus::Absent),
        (Mem::WalkTarget, MemStatus::Present),
    ]),
];

/// `WardenAi.initDiggingActivity`: explicit pairs (0, `ForceUnmount`), (1, `Digging(100)`).
const WARDEN_DIG: &[BehaviorRow] = &[
    row_entry(0, Kind::ForceUnmount, &[]),
    row_entry(1, Kind::Digging { duration: 100 }, &[
        (Mem::AttackTarget, MemStatus::Absent),
        (Mem::WalkTarget, MemStatus::Absent),
    ]),
];

/// `WardenAi.initIdleActivity`: `create(IDLE, 10, list)` — priorities 10, 11, 12.
const WARDEN_IDLE: &[BehaviorRow] = &[
    row_entry(10, Kind::SetRoarTarget, &[
        (Mem::RoarTarget, MemStatus::Absent),
        (Mem::AttackTarget, MemStatus::Absent),
        (Mem::CantReachWalkTargetSince, MemStatus::Registered),
    ]),
    row_entry(11, Kind::TryToSniff, &[
        (Mem::IsSniffing, MemStatus::Registered),
        (Mem::WalkTarget, MemStatus::Registered),
        (Mem::SniffCooldown, MemStatus::Absent),
        (Mem::NearestAttackable, MemStatus::Present),
        (Mem::DisturbanceLocation, MemStatus::Absent),
    ]),
    row(12, Kind::RunOne(0)),
];

/// `WardenAi.initRoarActivity`: `create(ROAR, 10, [Roar], ROAR_TARGET)`.
const WARDEN_ROAR: &[BehaviorRow] = &[row_entry(10, Kind::Roar { duration: 84 }, &[
    (Mem::RoarTarget, MemStatus::Present),
    (Mem::AttackTarget, MemStatus::Absent),
    (Mem::RoarSoundCooldown, MemStatus::Registered),
    (Mem::RoarSoundDelay, MemStatus::Registered),
])];

/// `WardenAi.initFightActivity`: `create(FIGHT, 10, list, ATTACK_TARGET)` — priorities 10..15.
const WARDEN_FIGHT: &[BehaviorRow] = &[
    row_entry(10, Kind::DigCooldownSetter, &[(Mem::DigCooldown, MemStatus::Registered)]),
    row(11, Kind::StopAttackingIfTargetInvalid),
    row(12, Kind::SetEntityLookTarget),
    row(13, Kind::SetWalkTargetFromAttackTarget),
    row_entry(14, Kind::SonicBoom, &[
        (Mem::AttackTarget, MemStatus::Present),
        (Mem::SonicBoomCooldown, MemStatus::Absent),
        (Mem::SonicBoomSoundCooldown, MemStatus::Registered),
        (Mem::SonicBoomSoundDelay, MemStatus::Registered),
    ]),
    row(15, Kind::MeleeAttack { cooldown: 18 }),
];

/// `WardenAi.initInvestigateActivity`: `create(INVESTIGATE, 5, list, DISTURBANCE_LOCATION)`.
const WARDEN_INVESTIGATE: &[BehaviorRow] = &[
    row_entry(5, Kind::SetRoarTarget, &[
        (Mem::RoarTarget, MemStatus::Absent),
        (Mem::AttackTarget, MemStatus::Absent),
        (Mem::CantReachWalkTargetSince, MemStatus::Registered),
    ]),
    row(6, Kind::GoToTargetLocation),
];

/// `WardenAi.initSniffingActivity`: `create(SNIFF, 5, list, IS_SNIFFING)`.
const WARDEN_SNIFF: &[BehaviorRow] = &[
    row_entry(5, Kind::SetRoarTarget, &[
        (Mem::RoarTarget, MemStatus::Absent),
        (Mem::AttackTarget, MemStatus::Absent),
        (Mem::CantReachWalkTargetSince, MemStatus::Registered),
    ]),
    row_entry(6, Kind::Sniffing { duration: 84 }, &[
        (Mem::IsSniffing, MemStatus::Present),
        (Mem::AttackTarget, MemStatus::Absent),
        (Mem::WalkTarget, MemStatus::Absent),
        (Mem::LookTarget, MemStatus::Registered),
        (Mem::NearestAttackable, MemStatus::Registered),
    ]),
];

/// `WardenAi.initEmergeActivity`: `create(EMERGE, 5, [Emerging(134)], IS_EMERGING)`.
const WARDEN_EMERGE: &[BehaviorRow] = &[row_entry(5, Kind::Emerging { duration: 134 }, &[
    (Mem::IsEmerging, MemStatus::Present),
    (Mem::WalkTarget, MemStatus::Absent),
    (Mem::LookTarget, MemStatus::Registered),
])];

/// The warden's single `RunOne` (IDLE p12): gate `{IS_SNIFFING: VALUE_ABSENT}`, children
/// `RandomStroll.stroll(0.5f)` weight 2 and `DoNothing(30, 60)` weight 1, and the brain's only
/// `ShufflingList` random (construction turn #2, index 0).
const WARDEN_RUNONES: &[RunOneRow] = &[RunOneRow {
    gate: &[(Mem::IsSniffing, MemStatus::Absent)],
    children: &[
        ChildRow { weight: 2, kind: Kind::RandomStroll { speed: 0.5 } },
        ChildRow { weight: 1, kind: Kind::DoNothing { min: 30, max: 60 } },
    ],
    random: 0,
}];

/// The warden's activity rows, in `getActivities` order. The 4-argument `create` sets the
/// conditions `{mem: VALUE_PRESENT}` and erases the memory when the activity stops; DIG's
/// 3-argument `create` carries its condition set and erases nothing.
const WARDEN_ACTIVITIES: &[ActivityRow] = &[
    ActivityRow { activity: Activity::Core, conditions: &[], erase: &[], behaviors: WARDEN_CORE },
    ActivityRow {
        activity: Activity::Emerge,
        conditions: &[(Mem::IsEmerging, MemStatus::Present)],
        erase: &[Mem::IsEmerging],
        behaviors: WARDEN_EMERGE,
    },
    ActivityRow {
        activity: Activity::Dig,
        conditions: &[(Mem::RoarTarget, MemStatus::Absent), (Mem::DigCooldown, MemStatus::Absent)],
        erase: &[],
        behaviors: WARDEN_DIG,
    },
    ActivityRow { activity: Activity::Idle, conditions: &[], erase: &[], behaviors: WARDEN_IDLE },
    ActivityRow {
        activity: Activity::Roar,
        conditions: &[(Mem::RoarTarget, MemStatus::Present)],
        erase: &[Mem::RoarTarget],
        behaviors: WARDEN_ROAR,
    },
    ActivityRow {
        activity: Activity::Fight,
        conditions: &[(Mem::AttackTarget, MemStatus::Present)],
        erase: &[Mem::AttackTarget],
        behaviors: WARDEN_FIGHT,
    },
    ActivityRow {
        activity: Activity::Investigate,
        conditions: &[(Mem::DisturbanceLocation, MemStatus::Present)],
        erase: &[Mem::DisturbanceLocation],
        behaviors: WARDEN_INVESTIGATE,
    },
    ActivityRow {
        activity: Activity::Sniff,
        conditions: &[(Mem::IsSniffing, MemStatus::Present)],
        erase: &[Mem::IsSniffing],
        behaviors: WARDEN_SNIFF,
    },
];

/// `WardenAi.updateActivity`'s list: the first valid activity wins, every tick.
const WARDEN_UPDATE_ORDER: &[Activity] = &[
    Activity::Emerge,
    Activity::Dig,
    Activity::Roar,
    Activity::Fight,
    Activity::Investigate,
    Activity::Sniff,
    Activity::Idle,
];

/// The warden's row. One `ShufflingList` (the IDLE `RunOne`) takes construction turn #2; the two
/// sensor delays are drawn on the body's own random. `AngerManagement`'s constructor draws on a
/// netty thread-local random (`RandomSource.createThreadLocalInstance`), not the unseeded counter,
/// and its value is unobservable without suspects — the law does not model it.
pub static WARDEN: Def = Def {
    kind: "minecraft:warden",
    memories: &[
        Mem::NearestVisibleNemesis,
        Mem::RecentProjectile,
        Mem::TouchCooldown,
        Mem::VibrationCooldown,
    ],
    sensors: WARDEN_SENSORS,
    activities: WARDEN_ACTIVITIES,
    runones: WARDEN_RUNONES,
    shuffling: 1,
    default_activity: Activity::Idle,
    schedule: ScheduleKind::None,
    tail: TailKind::WardenUpdate,
    update_order: WARDEN_UPDATE_ORDER,
};

/// The brain definition a kind carries — a table row, not a case in the tick.
pub fn def(kind: &str) -> Option<&'static Def> {
    let kind = kind.strip_prefix("minecraft:").unwrap_or(kind);
    match kind {
        "villager" => Some(&VILLAGER),
        "warden" => Some(&WARDEN),
        _ => None,
    }
}

/// One flattened behavior: its activity, priority, kind and entry conditions.
#[derive(Clone, Copy, Debug)]
struct Flat {
    activity: Activity,
    priority: i32,
    kind: Kind,
    entry: &'static [(Mem, MemStatus)],
}

/// A mob's brain: the row's data plus this individual's state — the registered memories, the
/// sensor countdowns, the active activities, and every behavior's status and end time, flattened
/// in the jar's start order.
#[derive(Clone, Debug)]
pub struct Brain {
    def: &'static Def,
    /// The `ShufflingList` randoms, in construction order (`RandomSource.create()` turns).
    shuffling: Vec<JavaRandom>,
    sensors: Vec<Sensor>,
    /// The registered memories: the provider's list, the sensors' `requires()`, every behavior's
    /// required memories (`addActivity` registers `getRequiredMemories()` — a `Behavior`'s entry
    /// map keys, a declarative behavior's condition memories) and every `RunOne` gate's keys.
    registered: u64,
    /// The active activities, as a bitmask over [`Activity`].
    active: u32,
    last_schedule_update: i64,
    // ---- the memory values this port reads (the rest are registered only) ----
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
    is_emerging: bool,
    is_sniffing: bool,
    roar_target: bool,
    attack_target: bool,
    dig_cooldown: bool,
    sniff_cooldown: bool,
    disturbance_location: bool,
    vibration_cooldown: bool,
    /// The warden's pose silences its ambient sound (`Warden.getAmbientSound` answers null while
    /// roaring, digging or emerging): set when such a behavior starts, cleared when digging stops.
    ambient_silenced: bool,
    /// Every behavior, flattened in row order, with its status and end time.
    flat: Vec<Flat>,
    status: Vec<Status>,
    end: Vec<i64>,
    /// `startEachNonRunningBehavior`'s order: indices into `flat`, stably sorted by
    /// (priority, bucket(activity)) — the TreeMap, then the inner HashMap's bucket order.
    order: Vec<usize>,
    /// The flat index of each `RunOne` behavior.
    runone_entry: Vec<usize>,
    /// `AcquirePoi`'s next-try times, one per index.
    acquire_next: [i64; 3],
    home_last_check: i64,
    /// Each `RunOne`'s shuffle order (child indices) and its children's status and end.
    runone_order: Vec<Vec<usize>>,
    child_status: Vec<Vec<Status>>,
    child_end: Vec<Vec<i64>>,
}

impl Brain {
    /// `Provider.makeBrain` → `Brain.<init>`: the activity supplier runs first (its
    /// `ShufflingList` constructions take the unseeded turns, `def.shuffling`), then each sensor
    /// is created and `randomlyDelayStart` draws `nextInt(scanRate)` on the entity's own random,
    /// the memories are registered, `addActivity` registers every behavior's required memories,
    /// and the constructor ends with `setCoreActivities({CORE})` + `useDefaultActivity()` — then,
    /// for a schedule row, `registerBrainGoals`' schedule read at the construction game time.
    pub fn new(
        def: &'static Def,
        next_seed: &mut dyn FnMut() -> i64,
        entity_random: &mut JavaRandom,
        game_time: i64,
        day_time: i64,
    ) -> Brain {
        let mut shuffling = Vec::with_capacity(def.shuffling);
        for _ in 0..def.shuffling {
            shuffling.push(JavaRandom::new(next_seed()));
        }
        let mut sensors = Vec::with_capacity(def.sensors.len());
        for row in def.sensors {
            sensors.push(Sensor {
                scan_rate: row.rate,
                time_to_tick: entity_random.next_int(row.rate as i32) as i64,
            });
        }
        let mut registered = 0u64;
        for m in def.memories {
            registered |= m.bit();
        }
        for s in def.sensors {
            for m in s.requires {
                registered |= m.bit();
            }
        }
        let mut flat = Vec::new();
        for a in def.activities {
            for b in a.behaviors {
                for (m, _) in b.entry {
                    registered |= m.bit();
                }
                flat.push(Flat { activity: a.activity, priority: b.priority, kind: b.kind, entry: b.entry });
            }
        }
        for r in def.runones {
            for (m, _) in r.gate {
                registered |= m.bit();
            }
        }
        let mut order: Vec<usize> = (0..flat.len()).collect();
        order.sort_by_key(|&i| (flat[i].priority, bucket(flat[i].activity)));
        let mut runone_entry = Vec::with_capacity(def.runones.len());
        for r in 0..def.runones.len() {
            runone_entry.push(
                flat.iter().position(|f| f.kind == Kind::RunOne(r)).expect("runone behavior in row"),
            );
        }
        let mut runone_order = Vec::with_capacity(def.runones.len());
        let mut child_status = Vec::with_capacity(def.runones.len());
        let mut child_end = Vec::with_capacity(def.runones.len());
        for r in def.runones {
            runone_order.push((0..r.children.len()).collect());
            child_status.push(vec![Status::Stopped; r.children.len()]);
            child_end.push(vec![0; r.children.len()]);
        }
        let mut brain = Brain {
            def,
            shuffling,
            sensors,
            registered,
            active: Activity::Core.bit() | def.default_activity.bit(),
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
            is_emerging: false,
            is_sniffing: false,
            roar_target: false,
            attack_target: false,
            dig_cooldown: false,
            sniff_cooldown: false,
            disturbance_location: false,
            vibration_cooldown: false,
            ambient_silenced: false,
            status: vec![Status::Stopped; flat.len()],
            end: vec![0; flat.len()],
            flat,
            order,
            runone_entry,
            acquire_next: [0; 3],
            home_last_check: 0,
            runone_order,
            child_status,
            child_end,
        };
        // `registerBrainGoals`: setSchedule, then the schedule read at the construction game time
        // (the gate fires: lastScheduleUpdate starts at -9999). A row without a schedule attribute
        // never reads one — its kind's `customServerAiStep` tail picks the activity instead.
        if def.schedule == ScheduleKind::VillagerTimeline {
            brain.update_activity_from_schedule(game_time, day_time);
        }
        brain
    }

    fn is_active(&self, activity: Activity) -> bool {
        self.active & activity.bit() != 0
    }

    fn activity_row(&self, activity: Activity) -> Option<&'static ActivityRow> {
        self.def.activities.iter().find(|a| a.activity == activity)
    }

    /// `Brain.checkMemory`: an unregistered slot answers **false** whatever the status.
    fn check_memory(&self, mem: Mem, status: MemStatus) -> bool {
        if self.registered & mem.bit() == 0 {
            return false;
        }
        let value = self.mem_value(mem);
        match status {
            MemStatus::Registered => true,
            MemStatus::Present => value,
            MemStatus::Absent => !value,
        }
    }

    /// The value of a memory this port reads. Memories no ported mechanism writes read as absent.
    fn mem_value(&self, mem: Mem) -> bool {
        match mem {
            Mem::WalkTarget => self.walk_target.is_some(),
            Mem::LookTarget => self.look_target,
            Mem::Home => self.home,
            Mem::JobSite => self.job_site,
            Mem::PotentialJobSite => self.potential_job_site,
            Mem::MeetingPoint => self.meeting_point,
            Mem::HurtBy => self.hurt_by,
            Mem::NearestHostile => self.nearest_hostile,
            Mem::NearestVisibleLiving => self.nearest_visible_living,
            Mem::NearestVisibleItem => self.nearest_visible_item,
            Mem::TradingPlayer => self.trading_player,
            Mem::IsEmerging => self.is_emerging,
            Mem::IsSniffing => self.is_sniffing,
            Mem::RoarTarget => self.roar_target,
            Mem::AttackTarget => self.attack_target,
            Mem::DigCooldown => self.dig_cooldown,
            Mem::SniffCooldown => self.sniff_cooldown,
            Mem::DisturbanceLocation => self.disturbance_location,
            Mem::VibrationCooldown => self.vibration_cooldown,
            _ => false,
        }
    }

    fn erase_value(&mut self, mem: Mem) {
        match mem {
            Mem::WalkTarget => self.walk_target = None,
            Mem::LookTarget => self.look_target = false,
            Mem::Home => self.home = false,
            Mem::JobSite => self.job_site = false,
            Mem::PotentialJobSite => self.potential_job_site = false,
            Mem::MeetingPoint => self.meeting_point = false,
            Mem::HurtBy => self.hurt_by = false,
            Mem::NearestHostile => self.nearest_hostile = false,
            Mem::NearestVisibleLiving => self.nearest_visible_living = false,
            Mem::NearestVisibleItem => self.nearest_visible_item = false,
            Mem::TradingPlayer => self.trading_player = false,
            Mem::IsEmerging => self.is_emerging = false,
            Mem::IsSniffing => self.is_sniffing = false,
            Mem::RoarTarget => self.roar_target = false,
            Mem::AttackTarget => self.attack_target = false,
            Mem::DigCooldown => self.dig_cooldown = false,
            Mem::SniffCooldown => self.sniff_cooldown = false,
            Mem::DisturbanceLocation => self.disturbance_location = false,
            Mem::VibrationCooldown => self.vibration_cooldown = false,
            _ => {}
        }
    }

    /// `Brain.setActiveActivity`: erase the other active activities' stop-memories, then activate
    /// `core + activity`.
    fn set_active(&mut self, activity: Activity) {
        if self.is_active(activity) {
            return;
        }
        for row in self.def.activities {
            if row.activity != activity && self.is_active(row.activity) {
                for m in row.erase {
                    self.erase_value(*m);
                }
            }
        }
        self.active = Activity::Core.bit() | activity.bit();
    }

    /// `Brain.activityRequirementsAreMet`: no row for the activity answers false; otherwise every
    /// condition pair must hold.
    fn requirements_met(&self, activity: Activity) -> bool {
        match self.activity_row(activity) {
            None => false,
            Some(row) => row.conditions.iter().all(|(m, s)| self.check_memory(*m, *s)),
        }
    }

    /// `Brain.setActiveActivityIfPossible`: the activity if its requirements are met, else the
    /// default (`useDefaultActivity`).
    fn set_active_if_possible(&mut self, activity: Activity) {
        if self.requirements_met(activity) {
            self.set_active(activity);
        } else {
            self.set_active(self.def.default_activity);
        }
    }

    /// `Brain.setActiveActivityToFirstValid`: the first activity of the list whose requirements
    /// are met wins; none met leaves the active set untouched.
    fn set_active_activity_to_first_valid(&mut self, list: &[Activity]) {
        for a in list {
            if self.requirements_met(*a) {
                self.set_active(*a);
                return;
            }
        }
    }

    /// `Brain.updateActivityFromSchedule`: re-read when more than twenty game ticks have passed;
    /// a null schedule attribute reads IDLE. `setActiveActivityIfPossible` falls back to the
    /// default when the pick's requirements are not met.
    fn update_activity_from_schedule(&mut self, game_time: i64, day_time: i64) {
        if game_time - self.last_schedule_update <= 20 {
            return;
        }
        self.last_schedule_update = game_time;
        let activity = match self.def.schedule {
            ScheduleKind::VillagerTimeline => schedule_activity(day_time),
            ScheduleKind::None => Activity::Idle,
        };
        if !self.is_active(activity) {
            self.set_active_if_possible(activity);
        }
    }

    /// What runs after `Brain.tick` in the kind's `customServerAiStep`.
    pub fn after_tick(&mut self, body: &mut (impl RandomSource + ?Sized), _game_time: i64) {
        match self.def.tail {
            // `Villager.customServerAiStep`'s raid check: one `nextInt(100)` on the body's random
            // every tick, whatever it answers.
            TailKind::VillagerRaid => {
                body.next_int(100);
            }
            // `Warden.customServerAiStep`'s `WardenAi.updateActivity`, after the brain tick.
            TailKind::WardenUpdate => {
                let order = self.def.update_order;
                self.set_active_activity_to_first_valid(order);
            }
            TailKind::None => {}
        }
    }

    /// Whether the kind's pose currently silences its ambient sound.
    pub fn ambient_silenced(&self) -> bool {
        self.ambient_silenced
    }

    /// One brain tick: `forgetOutdatedMemories` (no expiring memory is ported), `tickSensors`
    /// (the countdown; `doTick`'s memory writes are not ported — no sensing stack in the law),
    /// `startEachNonRunningBehavior` (active filter, STOPPED → tryStart), then
    /// `tickEachRunningBehavior` over `getRunningBehaviors` — which holds no activity filter.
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
        for s in self.sensors.iter_mut() {
            s.time_to_tick -= 1;
            if s.time_to_tick <= 0 {
                s.time_to_tick = s.scan_rate;
            }
        }
        let order = self.order.clone();
        for &i in order.iter() {
            if !self.is_active(self.flat[i].activity) || self.status[i] != Status::Stopped {
                continue;
            }
            self.try_start(i, world, body, level, gt, day_time, pos, senses);
        }
        for &i in order.iter() {
            if self.status[i] == Status::Running {
                self.tick_or_stop(i, world, body, level, gt, pos, senses);
            }
        }
    }

    /// `BehaviorControl.tryStart` for one flattened behavior: the entry conditions first (a
    /// `Behavior`'s entry-condition map, or a declarative behavior's memory conditions — both
    /// evaluated with `checkMemory` semantics before anything draws), then the kind's arm.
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
        if !self.flat[i].entry.iter().all(|(m, s)| self.check_memory(*m, *s)) {
            return false;
        }
        match self.flat[i].kind {
            Kind::PanicTrigger => {
                // `Behavior.tryStart`: default extra conditions (true).
                self.status[i] = Status::Running;
                let d = level.next_int(60 + 1 - 60); // min=max=60
                self.end[i] = gt + 60 + d as i64;
                // `start`: isHurt || hasHostile — both memories absent here, so nothing.
                true
            }
            Kind::RaidStatus => {
                // `OneShot.tryStart` → trigger: the raid roll on the level's random.
                if level.next_int(20) != 0 {
                    return false;
                }
                // getRaidAt(blockPosition): no raids exist in the law, so the branch is skipped.
                self.status[i] = Status::Running;
                true
            }
            Kind::UpdateActivity => {
                // trigger: re-read the schedule, then return true.
                self.update_activity_from_schedule(gt, day_time);
                self.status[i] = Status::Running;
                true
            }
            Kind::AcquirePoi(k) => {
                // Declarative gates: the inner OneShot gates absent(mem2), the wrapper (only when
                // mem1 != mem2, i.e. JOB_SITE) gates absent(mem1).
                if self.mem_value(ACQUIRE_MEM[k]) || (k == 0 && self.potential_job_site) {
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
            Kind::InteractWithDoor => {
                // gate: WALK_TARGET present; the door arm is not ported.
                if !self.mem_value(Mem::WalkTarget) {
                    return false;
                }
                false
            }
            Kind::MoveToTargetSink => {
                // `Behavior.tryStart` reached `checkExtraStartConditions` (the entry conditions
                // passed — WALK_TARGET present). The retry cooldown never arms: `stop` is what
                // sets it, and this behavior never starts (below).
                let Some(wt) = self.walk_target else {
                    return false;
                };
                // `reachedTarget`: the manhattan distance to the target within close-enough.
                let target = block_pos(wt.pos);
                let here = block_pos(pos);
                let dist = (target[0] as i64 - here[0] as i64).abs()
                    + (target[1] as i64 - here[1] as i64).abs()
                    + (target[2] as i64 - here[2] as i64).abs();
                if dist <= wt.close_enough as i64 {
                    // Reached: erase WALK_TARGET (and CANT_REACH_WALK_TARGET_SINCE) and fail.
                    self.walk_target = None;
                    return false;
                }
                // `tryComputePath`: `createPath` answers null — the law has no pathfinder, and
                // nature's does too while `GroundPathNavigation.canUpdatePath` is false (not on
                // ground, not in liquid, not a passenger — the warden's state at this brain
                // tick). A null path marks CANT_REACH_WALK_TARGET_SINCE (registered-only in the
                // law) and falls back to `DefaultRandomPos.getPosTowards`, a search on the
                // body's random.
                let towards =
                    Vec3::new(target[0] as f64 + 0.5, target[1] as f64, target[2] as f64 + 0.5);
                let _found = self.default_random_pos_towards(world, body, pos, towards, 10, 7);
                // A found position would be pathfound again — still null — so `tryComputePath`
                // answers false either way; `checkExtraStartConditions` then erases WALK_TARGET
                // and fails, and `Behavior.tryStart` never reaches its duration draw.
                self.walk_target = None;
                false
            }
            Kind::LookAtTargetSink { .. } => {
                // gate: LOOK_TARGET present; the look arm is not ported.
                if !self.mem_value(Mem::LookTarget) {
                    return false;
                }
                false
            }
            Kind::ValidateNearbyPoi | Kind::SetWalkTargetFromBlockMemory | Kind::SleepInBed => {
                // gate: the block memory present (HOME, or JOB_SITE / POTENTIAL_JOB_SITE for the
                // CORE pair); the POI validation arm is not ported.
                if !self.mem_value(Mem::Home) && !self.mem_value(Mem::JobSite) && !self.mem_value(Mem::PotentialJobSite) {
                    return false;
                }
                false
            }
            Kind::WakeUp | Kind::ReactToBell => false, // gates: sleeping / a bell memory — absent
            Kind::PoiCompetitorScan | Kind::GoToPotentialJobSite | Kind::YieldJobSite
            | Kind::AssignProfessionFromJobSite | Kind::ResetProfession => {
                // gates: JOB_SITE / POTENTIAL_JOB_SITE present; the arms are not ported.
                if !self.mem_value(Mem::JobSite) && !self.mem_value(Mem::PotentialJobSite) {
                    return false;
                }
                false
            }
            Kind::LookAndFollowTradingPlayerSink => {
                // gate: TRADING_PLAYER present; the arm is not ported.
                if !self.mem_value(Mem::TradingPlayer) {
                    return false;
                }
                false
            }
            Kind::GoToWantedItem => {
                // gate: a visible wanted item present; the arm is not ported.
                if !self.mem_value(Mem::NearestVisibleItem) {
                    return false;
                }
                false
            }
            // ---- the warden's arms ----
            Kind::SetWardenLookTarget => {
                // trigger: the disturbance location or the roar target, else false.
                if self.disturbance_location || self.roar_target {
                    self.look_target = true;
                    self.status[i] = Status::Running;
                    true
                } else {
                    false
                }
            }
            Kind::SetRoarTarget => {
                // trigger: `getEntityAngryAt` — the anger management is not ported, so no target.
                false
            }
            Kind::TryToSniff => {
                // trigger: set IS_SNIFFING, sample the sniff cooldown on the level's random
                // (`UniformInt(100, 200)`), erase WALK_TARGET, set the SNIFFING pose.
                self.is_sniffing = true;
                self.sniff_cooldown = true;
                level.next_int(101);
                self.walk_target = None;
                self.status[i] = Status::Running;
                true
            }
            Kind::Digging { duration } => {
                // `checkExtraStartConditions`: onGround || isInWater || isInLava.
                if !(senses.on_ground || senses.in_water || senses.in_lava) {
                    return false;
                }
                // `Behavior.tryStart`: min = max = duration, so the draw is nextInt(1).
                self.status[i] = Status::Running;
                let d = level.next_int(1);
                self.end[i] = gt + duration as i64 + d as i64;
                if senses.on_ground {
                    // `start`: setPose(DIGGING) + playSound(WARDEN_DIG, 5, 1) — the pose silences
                    // the ambient sound; the sound itself draws on the level's sound-seed source.
                    self.ambient_silenced = true;
                } else {
                    // `start` in water or lava: playSound(WARDEN_AGITATED) then stop() at once.
                    self.status[i] = Status::Stopped;
                }
                true
            }
            Kind::ForceUnmount => {
                // `checkExtraStartConditions`: isPassenger — never in these worlds.
                false
            }
            Kind::Emerging { duration } => {
                // gate: IS_EMERGING present — never set (no finalizeSpawn in the harness).
                self.status[i] = Status::Running;
                let d = level.next_int(1);
                self.end[i] = gt + duration as i64 + d as i64;
                self.ambient_silenced = true; // setPose(EMERGING)
                true
            }
            Kind::Roar { duration } => {
                // gate: ROAR_TARGET present — never set (no anger target).
                self.status[i] = Status::Running;
                let d = level.next_int(1);
                self.end[i] = gt + duration as i64 + d as i64;
                self.ambient_silenced = true; // setPose(ROARING)
                true
            }
            Kind::Sniffing { duration } => {
                // gate: IS_SNIFFING present — never set (TryToSniff's gate never passes).
                self.status[i] = Status::Running;
                let d = level.next_int(1);
                self.end[i] = gt + duration as i64 + d as i64;
                true
            }
            Kind::DigCooldownSetter => {
                // trigger: re-arm DIG_COOLDOWN when present, and return true either way.
                self.status[i] = Status::Running;
                true
            }
            // FIGHT / INVESTIGATE arms behind gates that never pass in these worlds (no attack
            // target, no disturbance location): named, not ported.
            Kind::SonicBoom | Kind::StopAttackingIfTargetInvalid | Kind::SetEntityLookTarget
            | Kind::SetWalkTargetFromAttackTarget | Kind::MeleeAttack { .. } | Kind::GoToTargetLocation => false,
            // `RunOne` children are only started from `child_try_start`.
            Kind::SetClosestHome | Kind::InsideBrownianWalk | Kind::GoToClosestVillage
            | Kind::LookVillager | Kind::LookPlayer | Kind::DoNothing { .. } | Kind::RandomStroll { .. } => false,
        }
    }

    /// `BehaviorControl.tickOrStop` for one flattened behavior.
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
        match self.flat[i].kind {
            Kind::PanicTrigger => {
                // `Behavior.tickOrStop`: timed out, or `canStillUse` (isHurt || hasHostile) false.
                if gt > self.end[i] || !(self.hurt_by || self.nearest_hostile) {
                    self.status[i] = Status::Stopped;
                }
                // The tick arm (`gameTime % 100 == 0` → spawnGolemIfNeeded) never runs while
                // canStillUse is false, which is every tick here.
            }
            Kind::RunOne(r) => self.runone_tick_or_stop(r, world, body, level, gt, pos, senses),
            Kind::Digging { .. } => {
                // `Behavior.tickOrStop`: timed out → doStop; else `canStillUse`
                // (removalReason == null) → tick, and Digging has no tick override. `stop` removes
                // the warden (remove(DISCARDED)) — not ported, named in the module doc.
                if gt > self.end[i] {
                    self.status[i] = Status::Stopped;
                    self.ambient_silenced = false;
                }
            }
            // Every `OneShot` stops on its first tick (`tickOrStop` is `doStop`); the inert
            // `Behavior`s never run, and the warden's timed behaviors other than Digging keep the
            // default `canStillUse` (false), so they stop on their first tick as well.
            _ => self.status[i] = Status::Stopped,
        }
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
        let def = self.def;
        let row = &def.runones[r];
        if !row.gate.iter().all(|(m, s)| self.check_memory(*m, *s)) {
            return false;
        }
        self.status[self.runone_entry[r]] = Status::Running;
        // `ShufflingList.shuffle`: one nextFloat per child in insertion order, then a stable
        // ascending sort by `randWeight = -pow((double) f, (double) (1.0f / (float) weight))`.
        let n = row.children.len();
        let mut keys = vec![0.0f64; n];
        for ci in 0..n {
            let f = self.shuffling[row.random].next_float();
            keys[ci] = -((f as f64).powf((1.0f32 / row.children[ci].weight as f32) as f64));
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
        let n = self.def.runones[r].children.len();
        let any_running = (0..n).any(|ci| self.child_status[r][ci] == Status::Running);
        if !any_running {
            // `doStop`: stop the running children (none) and erase the exit memories (none).
            self.status[self.runone_entry[r]] = Status::Stopped;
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
        match self.def.runones[r].children[ci].kind {
            Kind::SetClosestHome => {
                // Gates: absent(WALK_TARGET), absent(HOME).
                if self.walk_target.is_some() || self.home {
                    return false;
                }
                // trigger: the rate gate `gameTime - lastCheck < RATE (20)`.
                if gt - self.home_last_check < 20 {
                    return false;
                }
                // `findClosest(home POI, 48, ANY)`: no POI manager in the law, so the Optional is
                // empty and the trigger returns false **before** the draw that re-arms the rate.
                false
            }
            Kind::InsideBrownianWalk => {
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
            Kind::GoToClosestVillage => {
                if self.walk_target.is_some() {
                    return false; // gate absent(WALK_TARGET)
                }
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
            Kind::LookVillager | Kind::LookPlayer => {
                // Gates: absent(LOOK_TARGET), present(NEAREST_VISIBLE_LIVING_ENTITIES).
                if self.mem_value(Mem::LookTarget) || !self.mem_value(Mem::NearestVisibleLiving) {
                    return false;
                }
                // The trigger's nearest-entity query: no other bodies in these worlds.
                false
            }
            Kind::DoNothing { min, max } => {
                // `DoNothing.tryStart`: always starts, and draws its duration on the level.
                self.child_status[r][ci] = Status::Running;
                let d = level.next_int(max + 1 - min);
                self.child_end[r][ci] = gt + min as i64 + d as i64;
                true
            }
            Kind::RandomStroll { speed } => {
                // Declarative condition: absent(WALK_TARGET).
                if self.walk_target.is_some() {
                    return false;
                }
                // trigger: the stroll predicate (always true for `stroll(float)`), then
                // `LandRandomPos.getPos(mob, 10, 7)` — the search spends the body's random.
                let found = self.land_random_pos(world, body, pos, 10, 7);
                // `setOrErase(pos.map(v -> new WalkTarget(v, speed, 0)))`.
                self.walk_target = found.map(|p| WalkTarget { pos: p, speed, close_enough: 0 });
                self.child_status[r][ci] = Status::Running;
                true // the trigger returns true whether or not a position was found
            }
            // No other kind appears as a `RunOne` child in any row.
            _ => false,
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
        match self.def.runones[r].children[ci].kind {
            Kind::DoNothing { .. } => {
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

    /// `LandRandomPos.getPos(mob, xz, y)` → `RandomPos.generateRandomPos`: ten attempts, each a
    /// `generateRandomDirection` (three draws on the **body's** random) then the toward-direction
    /// validation; the best-scoring position or none.
    fn land_random_pos(
        &mut self,
        world: &impl World,
        body: &mut (impl RandomSource + ?Sized),
        mob_pos: Vec3,
        xz: i32,
        y: i32,
    ) -> Option<Vec3> {
        // `GoalUtils.mobRestricted(mob, xz)`: neither row's mob carries a restriction, so the
        // `isRestricted` arm of the toward-direction check is skipped.
        let mut best: Option<BlockPos> = None;
        let mut best_score = f64::NEG_INFINITY;
        for _ in 0..10 {
            // The supplier: `generateRandomDirection` first — the draws happen whatever the
            // validation answers.
            let dx = body.next_int(2 * xz + 1) - xz;
            let dy = body.next_int(2 * y + 1) - y;
            let dz = body.next_int(2 * xz + 1) - xz;
            // `LandRandomPos.generateRandomPosTowardDirection`: the inner `RandomPos` overload
            // draws jitter only when `mob.hasHome()` (false here), so the target is the mob's
            // position plus the direction.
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

    /// `DefaultRandomPos.getPosTowards(mob, xz, y, towards, maxAngle)` — the fallback search
    /// `MoveToTargetSink.tryComputePath` runs when `createPath` answers null. Ten attempts of
    /// `RandomPos.generateRandomDirectionWithinRadians` — a nextFloat, a nextDouble (two LCG
    /// steps), and, when the direction survives the radius check, a nextInt — then
    /// `DefaultRandomPos.generateRandomPosTowardDirection`'s validation; the best-scoring
    /// candidate or none. The score is `getWalkTargetValue`, 0 for both rows, so the first
    /// valid candidate wins. Every attempt spends its draws whatever the validation answers.
    fn default_random_pos_towards(
        &mut self,
        world: &impl World,
        body: &mut (impl RandomSource + ?Sized),
        mob_pos: Vec3,
        towards: Vec3,
        xz: i32,
        y: i32,
    ) -> Option<Vec3> {
        // `getPosTowards` relativizes first: dir = towards - mob.position().
        let dir = towards.minus(mob_pos);
        // `mobRestricted(mob, xz)`: neither row's mob has a home, so false.
        let max_angle = std::f32::consts::FRAC_PI_2 as f64;
        let base = dir.z.atan2(dir.x) - max_angle;
        let sqrt_two = 2.0f32.sqrt() as f64; // `Mth.SQRT_OF_TWO`, a float widened
        let mut best: Option<BlockPos> = None;
        let mut best_score = f64::NEG_INFINITY;
        for _ in 0..10 {
            // `generateRandomDirectionWithinRadians(random, 0, xz, y, 0, dir.x, dir.z, PI/2)`.
            let f = body.next_float();
            let nd = body.next_double();
            let angle = base + (2.0f32 * f - 1.0f32) as f64 * max_angle;
            let radius = nd.sqrt() * xz as f64 * sqrt_two; // `Mth.lerp(sqrt(nd), 0, xz)`
            let dx = -radius * angle.sin();
            let dz = radius * angle.cos();
            if dx.abs() > xz as f64 || dz.abs() > xz as f64 {
                continue; // rejected after the float and the double — three steps spent
            }
            let dy = body.next_int(2 * y + 1) - y; // + yOrigin (0)
            // The direction is a BlockPos — `containing` floors the doubles — and the candidate
            // is the mob's position plus that floored direction.
            let dir_block = block_pos(Vec3::new(dx, dy as f64, dz));
            let cand = block_pos(Vec3::new(
                mob_pos.x + dir_block[0] as f64,
                mob_pos.y + dir_block[1] as f64,
                mob_pos.z + dir_block[2] as f64,
            ));
            // Validated: outside the build height (not modeled — every candidate here is
            // inside), restricted (no home), not stable (the block below not solid-render), or
            // hasMalus (no pathfinding malus is modeled — 0 on stone and air).
            if !is_solid_render(world.block([cand[0], cand[1] - 1, cand[2]])) {
                continue;
            }
            // Score 0 for both rows: the first valid candidate wins (strictly greater replaces).
            if 0.0 > best_score {
                best_score = 0.0;
                best = Some(cand);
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

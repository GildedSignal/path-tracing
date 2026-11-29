//! Sleeping: a body lies down in a bed, the level's clock jumps to its wake-up marker once enough
//! bodies are deep asleep, and every body stands up again carrying the bed as its spawn point.
//!
//! One machine with three states (`SleepState`), one cache of how many bodies the level counts
//! (`Sleepers`), and one clock marker whose period is the whole of the time multiplier.
//!
//! Evidence: `javap -p -c -constants` of `D:/path-tracing-lab/server/versions/26.2/server-26.2.jar`
//! (the dumps `D:/path-tracing-target/w6-sleep-evidence/*.txt`), and `SleepProbe`, which runs the
//! jar's own `SleepStatus` and `ClockTimeMarker` for the arithmetic rows. `Player.tick`'s counter
//! and `Player.tick`'s bed-rule re-check are the only per-tick steps; everything else is an event.

use crate::interact::Direction;
use crate::player::death::BedRule;
use crate::{Aabb, BlockPos, Vec3};

/// `Player.SLEEP_DURATION` (`Player.txt:5`): a body asleep this long is deeply asleep.
pub const SLEEP_DURATION: i32 = 100;
/// `Player.tick`'s waking bound (`Player.txt:142-153`): a body that stopped sleeping keeps its
/// counter counting to this value, then the counter is zero again.
pub const WAKE_TIMER: i32 = 110;
/// `ServerPlayer.isReachableBedBlock` (`ServerPlayer.txt:2809-2845`): how far across and up a bed
/// is reached, from the foot or from the head.
pub const BED_REACH_XZ: f64 = 3.0;
pub const BED_REACH_Y: f64 = 2.0;
/// `ServerPlayer.startSleepInBed`'s monster search (`ServerPlayer.txt:184-192`): 8 across, 5 up,
/// around the bed's bottom centre.
pub const MONSTER_SEARCH_XZ: f64 = 8.0;
pub const MONSTER_SEARCH_Y: f64 = 5.0;

/// The three states of the machine: a body is in a bed, out of it with its counter still running,
/// or out with nothing left of the sleep.
///
/// The jar has no such enum: `Asleep` is a set sleeping position (`LivingEntity.isSleeping`,
/// `LivingEntity.txt:10339-10344`), `Waking` is `!isSleeping() && sleepCounter > 0`
/// (`Player.txt:125-153`) and `Awake` is the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepState {
    Awake,
    Asleep,
    Waking,
}

/// `LevelData$RespawnData`: where the body lay, and the two rotations it had when it lay down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spawn {
    pub pos: BlockPos,
    pub y_rot: f32,
    pub x_rot: f32,
}

/// One body: the sleeping position, the sleep counter and the respawn config (`ServerPlayer.respawnConfig`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sleeper {
    pub sleeping_pos: Option<BlockPos>,
    pub timer: i32,
    pub spawn: Option<Spawn>,
}

impl Sleeper {
    #[inline]
    pub const fn state(&self) -> SleepState {
        if self.sleeping_pos.is_some() {
            SleepState::Asleep
        } else if self.timer > 0 {
            SleepState::Waking
        } else {
            SleepState::Awake
        }
    }

    /// `Player.isSleepingLongEnough` (`Player.txt:3273-3286`): asleep, and the counter has reached
    /// `SLEEP_DURATION`.
    #[inline]
    pub const fn is_deeply_asleep(&self) -> bool {
        matches!(self.state(), SleepState::Asleep) && self.timer >= SLEEP_DURATION
    }

    /// `ServerPlayer.setRespawnPosition` (`ServerPlayer.txt:4843-4855`): keep the config, and say
    /// whether the body was told — only when asked, and only when the position is not the one it
    /// already had (`RespawnConfig.isSamePosition` compares the bed, not the rotation).
    pub fn set_spawn(&mut self, spawn: Spawn, announce: bool) -> bool {
        let announced = announce && !matches!(self.spawn, Some(old) if old.pos == spawn.pos);
        self.spawn = Some(spawn);
        announced
    }
}

/// `Player$BedSleepingProblem` (`Player-BedSleepingProblem.txt:2-16`): the four fixed refusals,
/// plus the one the bed's environment rule supplies (`BedRule.asProblem`, `BedRule.txt:57-71`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BedSleepingProblem {
    OtherProblem,
    TooFarAway,
    Obstructed,
    NotSafe,
    Rule,
}

/// What the world answers when a body asks a bed (`ServerPlayer.startSleepInBed`'s queries).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BedAsk {
    pub bed: BlockPos,
    pub y_rot: f32,
    pub x_rot: f32,
    pub rule: BedRule,
    pub is_dark_outside: bool,
    pub alive: bool,
    pub bed_in_range: bool,
    pub bed_blocked: bool,
    pub creative: bool,
    pub monsters_nearby: bool,
}

/// `ServerPlayer.startSleepInBed` (`ServerPlayer.txt:2623-2776`), guard by guard in the jar's
/// order. Returns whether the spawn-point message is due.
///
/// The order is the law: the spawn point is written at step 5 with the rule's `canSetSpawn`, and
/// the rule's refusal of the *sleep* is step 6 — a body refused a night's sleep can still come
/// back with the bed as its spawn.
pub fn start_sleep(sleeper: &mut Sleeper, ask: &BedAsk) -> Result<bool, BedSleepingProblem> {
    use BedSleepingProblem::*;
    let can_sleep = ask.rule.can_sleep.test(ask.is_dark_outside);
    let can_set_spawn = ask.rule.can_set_spawn.test(ask.is_dark_outside);
    if sleeper.state() == SleepState::Asleep || !ask.alive {
        return Err(OtherProblem);
    }
    if !can_set_spawn && !can_sleep {
        return Err(Rule);
    }
    if !ask.bed_in_range {
        return Err(TooFarAway);
    }
    if ask.bed_blocked {
        return Err(Obstructed);
    }
    let announced = can_set_spawn
        && sleeper.set_spawn(
            Spawn { pos: ask.bed, y_rot: ask.y_rot, x_rot: ask.x_rot },
            true,
        );
    if !can_sleep {
        return Err(Rule);
    }
    if !ask.creative && ask.monsters_nearby {
        return Err(NotSafe);
    }
    sleeper.sleeping_pos = Some(ask.bed);
    sleeper.timer = 0;
    Ok(announced)
}

/// `Player.stopSleepInBed(boolean requestStats, boolean updateSleepers)` (`Player.txt:3242-3264`):
/// stand up and clear the sleeping position; the counter is left at `SLEEP_DURATION` unless the
/// body asked for its stats, which is what makes the walk from `Asleep` to `Awake` take ten ticks.
pub fn stop_sleep(sleeper: &mut Sleeper, request_stats: bool) {
    sleeper.sleeping_pos = None;
    sleeper.timer = if request_stats { 0 } else { SLEEP_DURATION };
}

/// `Player.tick` (`Player.txt:309-355`): one tick of the counter. Returns true when the level must
/// re-count its sleepers, which the jar does only down the `stopSleepInBed(false, true)` branch.
pub fn tick_sleeper(sleeper: &mut Sleeper, bed_rule_allows: bool) -> bool {
    if sleeper.state() == SleepState::Asleep {
        sleeper.timer = (sleeper.timer + 1).min(SLEEP_DURATION);
        if !bed_rule_allows {
            stop_sleep(sleeper, false);
            return true;
        }
        return false;
    }
    if sleeper.timer > 0 {
        sleeper.timer += 1;
        if sleeper.timer >= WAKE_TIMER {
            sleeper.timer = 0;
        }
    }
    false
}

/// What the level's sleep cache reads of one player (`SleepStatus.update`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerSleep {
    pub spectator: bool,
    pub state: SleepState,
}

/// `SleepStatus` (`SleepStatus.txt:2-121`): the level's *cached* count of players and sleepers.
/// Every reader compares a count against `sleepers_needed`, and the cache only moves when
/// `update` is called — that timing is part of the behaviour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sleepers {
    pub active: i32,
    pub sleeping: i32,
}

impl Sleepers {
    /// `Math.max(1, Mth.ceil(activePlayers * percentage / 100.0f))` (`SleepStatus.txt:39-56`).
    pub fn sleepers_needed(self, percentage: i32) -> i32 {
        let ratio = (self.active * percentage) as f32 / 100.0f32;
        1.max(ratio.ceil() as i32)
    }

    /// `SleepStatus.areEnoughSleeping` (`SleepStatus.txt:14-27`).
    #[inline]
    pub fn are_enough_sleeping(self, percentage: i32) -> bool {
        self.sleeping >= self.sleepers_needed(percentage)
    }

    /// `SleepStatus.areEnoughDeepSleeping` (`SleepStatus.txt:29-47`): the same comparison, over the
    /// bodies whose counter has reached `SLEEP_DURATION`.
    #[inline]
    pub fn are_enough_deep_sleeping(self, percentage: i32, deeply_asleep: i32) -> bool {
        deeply_asleep >= self.sleepers_needed(percentage)
    }

    /// `SleepStatus.removeAllSleepers` (`SleepStatus.txt:58-65`).
    pub fn remove_all_sleepers(&mut self) {
        self.sleeping = 0;
    }

    /// `SleepStatus.update` (`SleepStatus.txt:79-121`): re-count every non-spectator, and say
    /// whether the level should announce — it announces when the count moved and either side has a
    /// sleeper.
    pub fn update(&mut self, players: impl IntoIterator<Item = PlayerSleep>) -> bool {
        let (was_active, was_sleeping) = (self.active, self.sleeping);
        self.active = 0;
        self.sleeping = 0;
        for player in players {
            if player.spectator {
                continue;
            }
            self.active += 1;
            if player.state == SleepState::Asleep {
                self.sleeping += 1;
            }
        }
        (was_sleeping > 0 || self.sleeping > 0) && (was_active != self.active || was_sleeping != self.sleeping)
    }
}

/// `ClockTimeMarker` (`ClockTimeMarker.txt:2-19`): a named time on a clock, with the period it
/// comes round on. The level's `WAKE_UP_FROM_SLEEP` marker is one of these, supplied as data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeMarker {
    pub ticks: i32,
    pub period_ticks: Option<i32>,
}

impl TimeMarker {
    /// `ClockTimeMarker.resolveTimeToMoveTo` (`ClockTimeMarker.txt:73-100`): a marker with no
    /// period is an absolute time; with a period it is the next time it comes round.
    pub fn resolve_time_to_move_to(self, now: i64) -> i64 {
        match self.period_ticks {
            None => self.ticks as i64,
            Some(period) => now + duration_to_next(period, now % period as i64, self.ticks as i64),
        }
    }
}

/// `ClockTimeMarker.durationToNext` (`ClockTimeMarker.txt:150-160`): `goal - current`, and a
/// period later when that is not in the future.
fn duration_to_next(period: i32, current: i64, goal: i64) -> i64 {
    let distance = goal - current;
    if distance > 0 { distance } else { period as i64 + distance }
}

/// `ServerLevel.tick`'s sleep block (`ServerLevel.txt:446-505`), which is the whole of the time
/// multiplier: when enough bodies are asleep and deep asleep, the clock is moved to the wake-up
/// marker and every body is woken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelFacts {
    pub players_sleeping_percentage: i32,
    pub advance_time: bool,
    pub advance_weather: bool,
    pub is_raining: bool,
    pub wake_up_marker: Option<TimeMarker>,
}

/// What one level tick did with the night: the time it jumped to, how many bodies it woke, and
/// whether it cleared the rain.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkippedNight {
    pub time: Option<i64>,
    pub woke: usize,
    pub weather_reset: bool,
}

/// `ServerLevel.tick`'s sleep block, with the level as data: `sleepStatus` (`ServerLevel.txt:455-464`),
/// the clock jump (`:113-170`) and the weather (`:175-203`), in the jar's order. The depth the gate
/// reads is counted here, from the bodies, the way `areEnoughDeepSleeping` filters them.
pub fn tick_level(
    sleepers: &mut Sleepers,
    players: &mut [Sleeper],
    facts: LevelFacts,
    now: i64,
) -> SkippedNight {
    let deeply_asleep = players.iter().filter(|player| player.is_deeply_asleep()).count() as i32;
    if !(sleepers.are_enough_sleeping(facts.players_sleeping_percentage)
        && sleepers.are_enough_deep_sleeping(facts.players_sleeping_percentage, deeply_asleep))
    {
        return SkippedNight::default();
    }
    let time = match facts.wake_up_marker {
        Some(marker) if facts.advance_time => Some(marker.resolve_time_to_move_to(now)),
        _ => None,
    };
    let woke = wake_all(sleepers, players);
    SkippedNight { time, woke, weather_reset: facts.advance_weather && facts.is_raining }
}

/// `ServerLevel.wakeUpAllPlayers` (`ServerLevel.txt:712-746`, lambda at `:4661-4667`): clear the
/// cache first, then stand up every body that is in a bed. `ServerLevel.txt:175` calls it whatever
/// the clock did, so a level whose time does not advance still ends the night.
pub fn wake_all(sleepers: &mut Sleepers, players: &mut [Sleeper]) -> usize {
    sleepers.remove_all_sleepers();
    let mut woke = 0;
    for player in players.iter_mut() {
        if player.state() == SleepState::Asleep {
            stop_sleep(player, false);
            woke += 1;
        }
    }
    woke
}

/// `ServerPlayer.isReachableBedBlock` (`ServerPlayer.txt:2809-2845`): the bed is reached from
/// within three blocks across and two up of its bottom centre.
pub fn is_reachable_bed_block(player: Vec3, bed: BlockPos) -> bool {
    let centre = Vec3::block_bottom_center(bed);
    (player.x - centre.x).abs() <= BED_REACH_XZ
        && (player.y - centre.y).abs() <= BED_REACH_Y
        && (player.z - centre.z).abs() <= BED_REACH_XZ
}

/// `ServerPlayer.bedInRange` (`ServerPlayer.txt:2791-2807`): either half of the bed is reached —
/// the block asked, or the one behind it along the bed's facing.
pub fn bed_in_range(player: Vec3, bed: BlockPos, facing: Direction) -> bool {
    let [dx, dy, dz] = facing.opposite().step();
    let head = [bed[0] + dx, bed[1] + dy, bed[2] + dz];
    is_reachable_bed_block(player, bed) || is_reachable_bed_block(player, head)
}

/// `ServerPlayer.startSleepInBed`'s monster search (`ServerPlayer.txt:189-265`): the box a
/// non-creative body needs free of monsters, around the bed's bottom centre.
pub fn monster_search_box(bed: BlockPos) -> Aabb {
    let centre = Vec3::block_bottom_center(bed);
    Aabb::new(
        centre.x - MONSTER_SEARCH_XZ,
        centre.y - MONSTER_SEARCH_Y,
        centre.z - MONSTER_SEARCH_XZ,
        centre.x + MONSTER_SEARCH_XZ,
        centre.y + MONSTER_SEARCH_Y,
        centre.z + MONSTER_SEARCH_XZ,
    )
}

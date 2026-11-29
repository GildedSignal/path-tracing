//! The sleeping witness: every row of `tests/data/sleep.tsv`, with the provenance it names.
//!
//! Every row ends with its PROVENANCE, in one of two forms:
//! - `jar:SleepProbe.txt:<n>` — a value the 26.2 server jar computed. The probe
//!   (`SleepProbe.java`, kept beside the dumps at `D:/path-tracing-target/w6-sleep-evidence`) loads
//!   `SleepStatus`, `ClockTimeMarker` and `BedRule` from
//!   `D:/path-tracing-lab/server/versions/26.2/server-26.2.jar`, feeds the row's inputs and prints
//!   the jar's own answers; `<n>` is the line of that output.
//! - `derived:<Dump>.txt:<a-b>` — a rule read off `javap -p -c -constants` bytecode of the same
//!   jar (dump name and lines on the row), never a number copied from memory.
//!
//! No row is a `lab/results` artifact: `lab/results/` carries no sleep dossier, so nothing here is
//! called `jar` in that sense. The test never reads the dumps; it holds the law against the numbers
//! the table states.

use law::player::death::{BedRule, BedRuleGate};
use law::sleep::{
    BedAsk, BedSleepingProblem, LevelFacts, PlayerSleep, SleepState, Sleeper, Sleepers, SkippedNight,
    Spawn, TimeMarker, bed_in_range, is_reachable_bed_block, monster_search_box, start_sleep,
    stop_sleep, tick_level, tick_sleeper, BED_REACH_XZ, BED_REACH_Y, MONSTER_SEARCH_XZ,
    MONSTER_SEARCH_Y, SLEEP_DURATION, WAKE_TIMER,
};
use law::{Vec3, interact::Direction};
use std::collections::BTreeMap;

#[test]
fn sleep_rows() {
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let mut rows = 0;
    for (index, row) in include_str!("data/sleep.tsv").lines().enumerate() {
        if row.is_empty() || row.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = row.split('\t').collect();
        let provenance = *f.last().unwrap();
        assert!(
            provenance.starts_with("jar:") || provenance.starts_with("derived:"),
            "line {}: every row states provenance, got {provenance:?}",
            index + 1
        );
        let label = format!("line {} ({provenance})", index + 1);
        let mut all = f.clone();
        all.pop();
        let flag = |s: &str| match s {
            "0" => false,
            "1" => true,
            other => panic!("{label}: not a flag: {other}"),
        };
        let state = |s: &str| match s {
            "Awake" => SleepState::Awake,
            "Asleep" => SleepState::Asleep,
            "Waking" => SleepState::Waking,
            other => panic!("{label}: not a state: {other}"),
        };
        let f = all;
        rows += 1;
        *seen.entry(f[0]).or_default() += 1;
        match f[0] {
            "CONST" => {
                let stated: f64 = f[2].parse().unwrap();
                let law_value = match f[1] {
                    "SLEEP_DURATION" => SLEEP_DURATION as f64,
                    "WAKE_TIMER" => WAKE_TIMER as f64,
                    "BED_REACH_XZ" => BED_REACH_XZ,
                    "BED_REACH_Y" => BED_REACH_Y,
                    "MONSTER_SEARCH_XZ" => MONSTER_SEARCH_XZ,
                    "MONSTER_SEARCH_Y" => MONSTER_SEARCH_Y,
                    other => panic!("{label}: unknown constant {other}"),
                };
                assert_eq!(stated, law_value, "{label}");
            }
            "BEDRULE" => {
                let gate = |s: &str| match s {
                    "ALWAYS" => BedRuleGate::Always,
                    "WHEN_DARK" => BedRuleGate::WhenDark,
                    "NEVER" => BedRuleGate::Never,
                    other => panic!("{label}: not a gate: {other}"),
                };
                let stated = (gate(f[1]), gate(f[2]), flag(f[3]));
                let rule = if stated.2 { BedRule::EXPLODES } else { BedRule::CAN_SLEEP_WHEN_DARK };
                assert_eq!((rule.can_sleep, rule.can_set_spawn, rule.explodes), stated, "{label}");
            }
            "BEDRULE_NAMES" => {
                let gate = |s: &str| match s {
                    "ALWAYS" => BedRuleGate::Always,
                    "WHEN_DARK" => BedRuleGate::WhenDark,
                    "NEVER" => BedRuleGate::Never,
                    other => panic!("{label}: not a gate: {other}"),
                };
                // The jar's declaration order is ALWAYS(0), WHEN_DARK(1), NEVER(2); the law's gates
                // answer "is it dark" as that order says.
                let truth = [gate(f[1]), gate(f[2]), gate(f[3])]
                    .map(|g| [g.test(false), g.test(true)]);
                assert_eq!(truth, [[true, true], [false, true], [false, false]], "{label}");
            }
            "NEEDED" => {
                let sleepers = Sleepers { active: f[1].parse().unwrap(), sleeping: 0 };
                assert_eq!(sleepers.sleepers_needed(f[2].parse().unwrap()), f[3].parse::<i32>().unwrap(), "{label}");
            }
            "ENOUGH" => {
                let sleepers = Sleepers { active: f[1].parse().unwrap(), sleeping: f[2].parse().unwrap() };
                assert_eq!(sleepers.are_enough_sleeping(f[3].parse().unwrap()), flag(f[4]), "{label}");
            }
            "DEEPCMP" => {
                let sleepers = Sleepers { active: f[1].parse().unwrap(), sleeping: 0 };
                let deep = f[2].parse().unwrap();
                assert_eq!(sleepers.are_enough_deep_sleeping(f[3].parse().unwrap(), deep), flag(f[4]), "{label}");
            }
            "MARKER" => {
                let period: i32 = f[2].parse().unwrap();
                let marker = TimeMarker { ticks: f[1].parse().unwrap(), period_ticks: (period != -1).then_some(period) };
                let now: i64 = f[3].parse().unwrap();
                assert_eq!(marker.resolve_time_to_move_to(now), f[4].parse::<i64>().unwrap(), "{label}");
            }
            "STATE" => {
                let sleeper = Sleeper { sleeping_pos: flag(f[1]).then_some([0, 64, 0]), timer: f[2].parse().unwrap(), spawn: None };
                assert_eq!(sleeper.state(), state(f[3]), "{label}");
            }
            "DEEP" => {
                let sleeper = Sleeper { sleeping_pos: flag(f[1]).then_some([0, 64, 0]), timer: f[2].parse().unwrap(), spawn: None };
                assert_eq!(sleeper.is_deeply_asleep(), flag(f[3]), "{label}");
            }
            "START" => {
                let bed = [0, 64, 0];
                let spawn = match f[10] {
                    "NONE" => None,
                    "SAME" => Some(Spawn { pos: bed, y_rot: 0.0, x_rot: 0.0 }),
                    "OTHER" => Some(Spawn { pos: [9, 9, 9], y_rot: 0.0, x_rot: 0.0 }),
                    other => panic!("{label}: not a spawn: {other}"),
                };
                let mut sleeper = Sleeper { sleeping_pos: flag(f[1]).then_some(bed), timer: f[2].parse().unwrap(), spawn };
                let ask = BedAsk {
                    bed,
                    y_rot: 90.0,
                    x_rot: 12.5,
                    rule: match f[4] {
                        "DARK" => BedRule::CAN_SLEEP_WHEN_DARK,
                        "EXPLODES" => BedRule::EXPLODES,
                        other => panic!("{label}: not a rule: {other}"),
                    },
                    is_dark_outside: flag(f[5]),
                    alive: flag(f[3]),
                    bed_in_range: flag(f[6]),
                    bed_blocked: flag(f[7]),
                    creative: flag(f[8]),
                    monsters_nearby: flag(f[9]),
                };
                let stated = match f[11] {
                    "OK" => Ok(flag(f[13])),
                    "OtherProblem" => Err(BedSleepingProblem::OtherProblem),
                    "TooFarAway" => Err(BedSleepingProblem::TooFarAway),
                    "Obstructed" => Err(BedSleepingProblem::Obstructed),
                    "NotSafe" => Err(BedSleepingProblem::NotSafe),
                    "Rule" => Err(BedSleepingProblem::Rule),
                    other => panic!("{label}: not a problem: {other}"),
                };
                assert_eq!(start_sleep(&mut sleeper, &ask), stated, "{label}");
                assert_eq!(sleeper.spawn.is_some(), flag(f[12]), "{label} spawn set");
                assert_eq!(sleeper.timer, f[14].parse::<i32>().unwrap(), "{label} timer");
                assert_eq!(sleeper.sleeping_pos.is_some(), flag(f[15]), "{label} asleep");
            }
            "TICK" => {
                let mut sleeper = Sleeper { sleeping_pos: flag(f[1]).then_some([0, 64, 0]), timer: f[2].parse().unwrap(), spawn: None };
                let recount = tick_sleeper(&mut sleeper, flag(f[3]));
                assert_eq!(sleeper.sleeping_pos.is_some(), flag(f[4]), "{label} asleep");
                assert_eq!(sleeper.timer, f[5].parse::<i32>().unwrap(), "{label} timer");
                assert_eq!(recount, flag(f[6]), "{label} recount");
                assert_eq!(sleeper.state(), state(f[7]), "{label} state");
            }
            "STOP" => {
                let mut sleeper = Sleeper { sleeping_pos: Some([0, 64, 0]), timer: f[1].parse().unwrap(), spawn: None };
                stop_sleep(&mut sleeper, flag(f[2]));
                assert_eq!(sleeper.timer, f[3].parse::<i32>().unwrap(), "{label} timer");
                assert_eq!(sleeper.sleeping_pos.is_some(), flag(f[4]), "{label} asleep");
                assert_eq!(sleeper.state(), state(f[5]), "{label} state");
            }
            "UPDATE" => {
                let mut sleepers = Sleepers { active: f[1].parse().unwrap(), sleeping: f[2].parse().unwrap() };
                let players: Vec<PlayerSleep> = f[3]
                    .chars()
                    .map(|c| match c {
                        'A' => PlayerSleep { spectator: false, state: SleepState::Awake },
                        'S' => PlayerSleep { spectator: false, state: SleepState::Asleep },
                        'X' => PlayerSleep { spectator: true, state: SleepState::Asleep },
                        other => panic!("{label}: not a player: {other}"),
                    })
                    .collect();
                let announced = sleepers.update(players);
                assert_eq!((sleepers.active, sleepers.sleeping), (f[4].parse().unwrap(), f[5].parse().unwrap()), "{label}");
                assert_eq!(announced, flag(f[6]), "{label} announce");
            }
            "REACH" => {
                let player = Vec3::new(f[1].parse().unwrap(), f[2].parse().unwrap(), f[3].parse().unwrap());
                let bed = [f[4].parse().unwrap(), f[5].parse().unwrap(), f[6].parse().unwrap()];
                assert_eq!(is_reachable_bed_block(player, bed), flag(f[7]), "{label}");
            }
            "BEDRANGE" => {
                let player = Vec3::new(f[1].parse().unwrap(), f[2].parse().unwrap(), f[3].parse().unwrap());
                let bed = [f[4].parse().unwrap(), f[5].parse().unwrap(), f[6].parse().unwrap()];
                let facing = match f[7] {
                    "EAST" => Direction::East,
                    "WEST" => Direction::West,
                    other => panic!("{label}: not a facing: {other}"),
                };
                assert_eq!(bed_in_range(player, bed, facing), flag(f[8]), "{label}");
            }
            "BEDBOX" => {
                let bed = [f[1].parse().unwrap(), f[2].parse().unwrap(), f[3].parse().unwrap()];
                let box_law = monster_search_box(bed);
                let stated = [box_law.min.x, box_law.min.y, box_law.min.z, box_law.max.x, box_law.max.y, box_law.max.z];
                for (axis, value) in stated.into_iter().enumerate() {
                    assert_eq!(value, f[4 + axis].parse::<f64>().unwrap(), "{label} axis {axis}");
                }
            }
            "SKIP" => {
                let deep: usize = f[10].parse().unwrap();
                let light: usize = f[11].parse().unwrap();
                let awake: usize = f[12].parse().unwrap();
                let mut players: Vec<Sleeper> = (0..deep)
                    .map(|_| Sleeper { sleeping_pos: Some([0, 64, 0]), timer: SLEEP_DURATION, spawn: None })
                    .chain((0..light).map(|_| Sleeper { sleeping_pos: Some([0, 64, 0]), timer: 0, spawn: None }))
                    .chain((0..awake).map(|_| Sleeper::default()))
                    .collect();
                let mut sleepers = Sleepers { active: f[1].parse().unwrap(), sleeping: f[2].parse().unwrap() };
                let ticks: i32 = f[7].parse().unwrap();
                let period: i32 = f[8].parse().unwrap();
                let facts = LevelFacts {
                    players_sleeping_percentage: f[3].parse().unwrap(),
                    advance_time: flag(f[4]),
                    advance_weather: flag(f[5]),
                    is_raining: flag(f[6]),
                    wake_up_marker: (ticks != -1).then(|| TimeMarker { ticks, period_ticks: (period != -1).then_some(period) }),
                };
                let now: i64 = f[9].parse().unwrap();
                let got: SkippedNight = tick_level(&mut sleepers, &mut players, facts, now);
                let time: i64 = f[13].parse().unwrap();
                assert_eq!(got.time, (time != -1).then_some(time), "{label} time");
                assert_eq!(got.woke, f[14].parse::<usize>().unwrap(), "{label} woke");
                assert_eq!(got.weather_reset, flag(f[15]), "{label} weather");
            }
            other => panic!("{label}: unknown row kind {other}"),
        }
    }
    assert_eq!(rows, 186, "every row of the table runs");
    for (kind, count) in [
        ("CONST", 6),
        ("BEDRULE", 2),
        ("BEDRULE_NAMES", 1),
        ("NEEDED", 45),
        ("ENOUGH", 26),
        ("DEEPCMP", 9),
        ("MARKER", 30),
        ("STATE", 7),
        ("DEEP", 5),
        ("START", 12),
        ("TICK", 7),
        ("STOP", 4),
        ("UPDATE", 8),
        ("REACH", 7),
        ("BEDRANGE", 4),
        ("BEDBOX", 2),
        ("SKIP", 11),
    ] {
        assert_eq!(seen.get(kind).copied().unwrap_or(0), count, "{kind} rows");
    }
}

/// The one transition the rows cannot state: a night that is skipped is skipped *through* the
/// bodies, so the whole level step is the machine's fourth edge — `Asleep` bodies seen as `Waking`
/// with the counter at `SLEEP_DURATION`, one per body, and the cache emptied on the way.
#[test]
fn a_skipped_night_wakes_every_body_it_counted() {
    let mut players = [
        Sleeper { sleeping_pos: Some([0, 64, 0]), timer: SLEEP_DURATION, spawn: None },
        Sleeper { sleeping_pos: Some([2, 64, 0]), timer: SLEEP_DURATION, spawn: None },
        Sleeper::default(),
    ];
    let mut sleepers = Sleepers { active: 3, sleeping: 2 };
    assert!(sleepers.are_enough_sleeping(100) == false, "two of three are not all of three");
    assert!(sleepers.are_enough_deep_sleeping(100, 1) == false, "one is deep, three are needed");
    let facts = LevelFacts {
        players_sleeping_percentage: 50,
        advance_time: true,
        advance_weather: true,
        is_raining: false,
        wake_up_marker: Some(TimeMarker { ticks: 24000, period_ticks: Some(24000) }),
    };
    let got = tick_level(&mut sleepers, &mut players, facts, 18000);
    assert_eq!(got, SkippedNight { time: Some(24000), woke: 2, weather_reset: false });
    assert_eq!(players.map(|p| p.state()), [SleepState::Waking, SleepState::Waking, SleepState::Awake]);
    assert_eq!(players.map(|p| p.timer), [SLEEP_DURATION, SLEEP_DURATION, 0]);
    assert_eq!(sleepers, Sleepers { active: 3, sleeping: 0 });
}

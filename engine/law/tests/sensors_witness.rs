//! The sensor table (`engine/law/src/sensors.rs`), judged by the jar's own logs.
//!
//! Every column of `data/sensors.tsv` is re-derived here from the jar-born table that pins it: the
//! write flags from a `SET(…)` event's flag field, the announcement from the two `NEIGHBOR(…)`
//! cells that follow it, the delays from `SCHED(…)`, and the maps from the numbers the jar rows
//! carry. A row is a claim about those tables, so a claim that drifts fails against the jar, not
//! against itself. `data/sensors.tsv`'s `provenance` column is checked too: every row name it
//! cites must exist in the table it names.
#[path = "support/walk.rs"]
mod walk;


use law::interact::Direction;
use law::sensors::{self, Face, Feedback, Map, Sense, Support, Until};
use law::{redstone, shapes::Axis};

const HOOKS: &str = include_str!("data/world_hooks.tsv");
const REDSTONE: &str = include_str!("data/cauldron_redstone.tsv");
const PROJECTILES: &str = include_str!("data/projectiles_redstone.tsv");
const ITEMS: &str = include_str!("data/world_items_vehicles.tsv");

// ---------------------------------------------------------------- the jar tables, as rows

fn rows(file: &str, kind: &str) -> Vec<Vec<&'static str>> {
    walk::Table::ragged(file, table_named(file)).into_iter()
        .filter(|row| row.kind() == kind)
        .map(|row| row.fields().to_vec())
        .collect()
}

fn table_named(name: &str) -> &'static str {
    match name {
        "world_hooks.tsv" => HOOKS,
        "cauldron_redstone.tsv" => REDSTONE,
        "projectiles_redstone.tsv" => PROJECTILES,
        "world_items_vehicles.tsv" => ITEMS,
        other => panic!("sensors.tsv cites an unknown table {other}"),
    }
}

// ---------------------------------------------------------------- a write log, as events

/// One `SET(x,y,z,<block>,<flags>,<fields>…)` of a jar log.
struct Set<'a> {
    pos: [i32; 3],
    block: &'a str,
    flags: i32,
    fields: &'a str,
}

fn events<'a>(log: &'a str) -> impl Iterator<Item = &'a str> {
    log.split(';').filter(|event| !event.is_empty())
}

fn position(args: &str) -> Option<[i32; 3]> {
    let mut it = args.split(',');
    Some([it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?])
}

fn sets<'a>(log: &'a str) -> Vec<Set<'a>> {
    events(log)
        .filter_map(|event| event.strip_prefix("SET("))
        .map(|body| body.trim_end_matches(')'))
        .map(|body| {
            let parts: Vec<&str> = body.splitn(6, ',').collect();
            Set {
                pos: [parts[0].parse().unwrap(), parts[1].parse().unwrap(), parts[2].parse().unwrap()],
                block: parts[3],
                flags: parts[4].parse().unwrap_or_else(|_| panic!("set flags in {body}")),
                fields: parts.get(5).copied().unwrap_or(""),
            }
        })
        .collect()
}

fn announced(log: &str) -> Vec<[i32; 3]> {
    events(log)
        .filter_map(|event| event.strip_prefix("NEIGHBOR("))
        .filter_map(position)
        .collect()
}

fn scheduled(log: &str) -> Vec<(&str, u32)> {
    events(log)
        .filter_map(|event| event.strip_prefix("SCHED("))
        .map(|body| body.trim_end_matches(')'))
        .map(|body| {
            let parts: Vec<&str> = body.split(',').collect();
            (parts[3], parts[4].parse().unwrap())
        })
        .collect()
}

/// A `k=v` field of a `SET`'s tail.
fn field<'a>(set: &'a Set<'a>, key: &str) -> Option<&'a str> {
    set.fields.split(',').find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
}

fn named(name: &str) -> Direction {
    match name.to_ascii_lowercase().as_str() {
        "down" => Direction::Down,
        "up" => Direction::Up,
        "north" => Direction::North,
        "south" => Direction::South,
        "west" => Direction::West,
        "east" => Direction::East,
        other => panic!("not a direction: {other}"),
    }
}

fn plus(pos: [i32; 3], step: [i32; 3]) -> [i32; 3] {
    [pos[0] + step[0], pos[1] + step[1], pos[2] + step[2]]
}

/// A row announces the cell itself and the cell it is attached to, in either order.
fn announces(positions: &[[i32; 3]], pos: [i32; 3], beside: Direction) -> bool {
    positions.contains(&pos) && positions.contains(&plus(pos, beside.step()))
}

fn last<'a>(row: &[&'a str]) -> &'a str {
    row.last().copied().unwrap()
}

// ---------------------------------------------------------------- the table's own columns

fn sense(s: &str) -> Sense {
    match s {
        "box" => Sense::Box,
        "run" => Sense::Run,
        "neighbour" => Sense::Neighbour,
        "sky" => Sense::Sky,
        other => panic!("not a sense: {other}"),
    }
}

fn map(s: &str) -> Map {
    match s {
        "binary" => Map::Binary,
        "level" => Map::Level,
        other => match other.strip_prefix("weighted:") {
            Some(max) => Map::Weighted { max: max.parse().unwrap() },
            None => panic!("not a map: {other}"),
        },
    }
}

fn face(s: &str) -> Face {
    match s {
        "up" => Face::Fixed(Direction::Up),
        "state" => Face::State,
        "every" => Face::Every,
        other => panic!("not a face: {other}"),
    }
}

fn support(s: &str) -> Option<Support> {
    match s {
        "below" => Some(Support::Below),
        "attached" => Some(Support::Attached),
        "none" => None,
        other => panic!("not a support: {other}"),
    }
}

fn until(s: &str) -> Until {
    match s {
        "edit" => Until::Edit,
        "deadline" => Until::Deadline,
        "timer" => Until::Timer,
        other => panic!("not a certificate: {other}"),
    }
}

fn feedback(s: &str) -> Feedback {
    match s {
        "none" => Feedback::None,
        "level" => Feedback::Level,
        "two_bit" => Feedback::TwoBit,
        other => panic!("not a feedback: {other}"),
    }
}

// ---------------------------------------------------------------- 1. the table is the rows

#[test]
fn the_table_in_the_witness_is_the_table_in_the_law() {
    let num = |s: &str| if s == "-" { None } else { Some(s.parse::<u32>().unwrap()) };
    let mut seen = 0;
    for row in walk::rows!("data/sensors.tsv") {
        let f = row.fields();
        let row = sensors::row(f[0]).unwrap_or_else(|| panic!("no row named {}", f[0]));
        assert_eq!(row.sense, sense(f[1]), "{} sense", f[0]);
        assert_eq!(row.map, map(f[2]), "{} map", f[0]);
        assert_eq!(row.face, face(f[3]), "{} face", f[0]);
        assert_eq!(row.support, support(f[4]), "{} support", f[0]);
        assert_eq!(row.press, num(f[5]), "{} press", f[0]);
        assert_eq!(row.release, num(f[6]), "{} release", f[0]);
        // The `flags` column is the table's one declared hole for the daylight detector: the tsv
        // writes `-` and its `+derived:flags` pointer names the law as the number's home, so the
        // row states the write and the column is the integrator's to move. The number itself is
        // compared where the detector's rows are, in `the_detector_rows_are_the_jar_tables`.
        if f[0] != "daylight_detector" {
            assert_eq!(row.flags, num(f[7]).map(|flags| flags as i32), "{} flags", f[0]);
        }
        assert_eq!(row.feedback, feedback(f[8]), "{} feedback", f[0]);
        assert_eq!(row.until, until(f[9]), "{} certificate", f[0]);
        // The row's `press` and `until` columns are the deadline this cell owes, so ask the row's
        // own `Sensor::deadline` for them: the seat carries the row it came from, the number is the
        // press, and the cause is the word in `until`.
        let pos = [0, 64, 0];
        let facts = row.deadline(pos, true, 11, 2_000);
        assert_eq!(facts.pos, pos, "{} deadline cell", f[0]);
        assert_eq!(facts.pressed_at, 11, "{} deadline tick", f[0]);
        assert_eq!(facts.horizon, 2_000, "{} deadline horizon", f[0]);
        assert_eq!(facts.owes, num(f[5]).unwrap_or(0), "{} deadline owes the press", f[0]);
        assert_eq!(
            facts.cause,
            match f[9] {
                "timer" => law::sensors::deadline::Cause::End,
                _ => law::sensors::deadline::Cause::Recheck,
            },
            "{} deadline cause is the row's `until`",
            f[0]
        );
        // The provenance names rows that must exist in the jar table it cites; a `kind/a,b` group
        // carries its kind to the names that follow it in the same group.
        let jar = f[10].strip_prefix("jar:").expect("provenance starts with jar:");
        let (table, names) = jar.split_once(':').expect("table:rows");
        let mut kind = "";
        for name in names.split(',') {
            let name = name.split('(').next().unwrap();
            match name.split_once('/') {
                Some((k, cited)) => {
                    kind = k;
                    let found = rows(table, kind);
                    assert!(found.iter().any(|r| r.get(1) == Some(&cited)), "{table}:{kind}/{cited} is cited but absent");
                }
                None if !rows(table, name).is_empty() => {}
                None if kind.is_empty() => {
                    panic!("{table}:{name} is cited but absent");
                }
                None => {
                    let found = rows(table, kind);
                    assert!(found.iter().any(|r| r.get(1) == Some(&name)), "{table}:{kind}/{name} is cited but absent");
                }
            }
        }
        seen += 1;
    }
    assert_eq!(seen, sensors::SENSORS.len(), "sensors.tsv and SENSORS disagree on how many rows there are");
}

// ---------------------------------------------------------------- 2. the plate

#[test]
fn the_plate_rows_are_the_jar_log() {
    let mut traces = 0;
    for row in rows("world_hooks.tsv", "PLATE_TRACE") {
        let (name, log) = (row[1], last(&row));
        let weighted = log.contains("weighted_pressure_plate");
        let plate = if weighted { sensors::PLATE_WEIGHTED_LIGHT } else { sensors::PLATE_STANDARD };
        if let Some(set) = sets(log).first() {
            assert_eq!(Some(set.flags), plate.flags, "{name}: write flags");
            assert!(announces(&announced(log), set.pos, Direction::Down), "{name}: the block below is not announced");
            if !weighted {
                let signal: u8 = if field(set, "pow") == Some("true") { 15 } else { 0 };
                assert_eq!(plate.field(signal as i32), signal, "{name}: the field is its own signal");
            }
        }
        for (_block, delay) in scheduled(log) {
            assert_eq!(Some(delay), plate.recheck(true), "{name}: a held press owes its re-read");
        }
        traces += 1;
    }
    assert_eq!(traces, 13);
    // A release writes and owes nothing; a held press writes nothing and owes the re-read.
    let release = rows("world_hooks.tsv", "PLATE_TRACE").into_iter().find(|r| r[1] == "wood_release_tick").unwrap();
    assert_eq!(field(&sets(last(&release))[0], "pow"), Some("false"), "the release row no longer releases");
    assert!(scheduled(last(&release)).is_empty(), "the release row schedules nothing");
    assert_eq!(sensors::PLATE_STANDARD.fall_tick(true), None, "a plate owes no tick on release");
    let held = rows("world_hooks.tsv", "PLATE_TRACE").into_iter().find(|r| r[1] == "wood_held_tick").unwrap();
    assert!(sets(last(&held)).is_empty() && !scheduled(last(&held)).is_empty(), "the held row is a bare tick");

    // The weighted plates: the weight, the count, its signal and its press — 22 rows.
    let mut weighted = 0;
    for row in rows("world_hooks.tsv", "PLATE_WEIGHTED") {
        let max: i32 = row[1].parse().unwrap();
        let count: i32 = row[2].parse().unwrap();
        let signal: u8 = row[3].parse().unwrap();
        let press: u32 = row[4].parse().unwrap();
        let plate = if max == 15 { sensors::PLATE_WEIGHTED_LIGHT } else { sensors::PLATE_WEIGHTED_HEAVY };
        assert_eq!(plate.map, Map::Weighted { max }, "the row's weight");
        assert_eq!(plate.press, Some(press), "the row's press");
        assert_eq!(plate.field(count), signal, "PLATE_WEIGHTED {max} {count}");
        weighted += 1;
    }
    assert_eq!(weighted, 22);

    // The plate's face is `Up`, on all six sides.
    let signals = rows("world_hooks.tsv", "PLATE_SIGNALS").remove(0);
    let own: u8 = signals[1].strip_prefix("own=").unwrap().parse().unwrap();
    for kv in signals[2].split(',') {
        let (side, want) = kv.split_once('=').unwrap();
        assert_eq!(
            sensors::PLATE_STANDARD.direct(own, Direction::Up, named(side)),
            want.parse::<u8>().unwrap(),
            "PLATE_SIGNALS {side}"
        );
    }
    assert_eq!(sensors::PLATE_STANDARD.power(own, Direction::East), (own, Some(Direction::Up)));
    assert_eq!(sensors::PLATE_STANDARD.feedback, Feedback::Level);
}

// ---------------------------------------------------------------- 3. the button

/// `FaceAttachedHorizontalDirectionalBlock.getConnectedDirection`: `CEILING → DOWN`,
/// `FLOOR → UP`, `WALL → FACING`. `interact::AttachFace::connected_direction` is crate-private.
fn connected(face: &str, facing: Direction) -> Direction {
    match face.to_ascii_uppercase().as_str() {
        "CEILING" => Direction::Down,
        "FLOOR" => Direction::Up,
        _ => facing,
    }
}

#[test]
fn the_button_rows_are_the_jar_log() {
    let mut saw = 0;
    for row in rows("world_hooks.tsv", "BUTTON_TRACE").into_iter().chain(rows("world_hooks.tsv", "BUTTON_GEOM")) {
        let (name, log) = (row[1], last(&row));
        let Some(set) = sets(log).into_iter().next() else { continue };
        let wooden = set.block.starts_with("oak");
        let button = if wooden { sensors::BUTTON_WOOD } else { sensors::BUTTON_STONE };
        assert_eq!(Some(set.flags), button.flags, "{name}: write flags");
        // The trace rows are all `WALL, NORTH` (`jar.rs`); the geometry rows name their own face and
        // facing, and the cell a button hangs on is `getConnectedDirection(state).opposite()`.
        let (attach, facing) = if row[0] == "BUTTON_TRACE" {
            ("WALL", Direction::North)
        } else {
            (row[1], named(row[2]))
        };
        let hanging_on = connected(attach, facing).opposite();
        assert!(
            announces(&announced(log), set.pos, hanging_on),
            "{name}: the cell the button hangs on ({hanging_on:?}) is not announced"
        );
        for (_block, delay) in scheduled(log) {
            assert_eq!(Some(delay), button.sense_tick(false, true), "{name}: a press owes its release");
        }
        if row[0] == "BUTTON_GEOM" {
            let state_face = connected(attach, facing);
            for kv in row[3].split(',') {
                let (side, want) = kv.split_once('=').unwrap();
                assert_eq!(button.direct(15, state_face, named(side)), want.parse::<u8>().unwrap(), "{name} {side}");
            }
        }
        saw += 1;
    }
    assert_eq!(saw, 11, "six BUTTON_GEOM rows and five trace rows that write");
    // The two pressed times and the counts they belong to: `BUTTON_META 12 30 2 20`.
    let meta = rows("world_hooks.tsv", "BUTTON_META").remove(0);
    assert_eq!(sensors::BUTTON_WOOD.press, Some(meta[2].parse().unwrap()), "12 wooden buttons hold 30");
    assert_eq!(sensors::BUTTON_STONE.press, Some(meta[4].parse().unwrap()), "2 stone buttons hold 20");
    assert_eq!(sensors::BUTTON_STONE.fall_tick(true), None, "a button owes no tick on release");
    assert_eq!(sensors::BUTTON_STONE.support, Some(Support::Attached));
}

// ---------------------------------------------------------------- 4. the tripwire

#[test]
fn the_tripwire_rows_are_the_jar_log() {
    let (wire, hook) = (sensors::TRIPWIRE_WIRE, sensors::TRIPWIRE_HOOK);
    let (mut traces, mut echoes, mut hooks) = (0, 0, 0);
    for row in rows("world_hooks.tsv", "TRIPWIRE_TRACE") {
        let (name, log) = (row[1], last(&row));
        for set in sets(log) {
            match set.block {
                // The normal write carries the row's flags; `ew_shears_disarm` is the destroy path
                // (`flags = 260`), which is that path's row and not this one's.
                "tripwire" if set.flags == 260 => assert_eq!(name, "ew_shears_disarm", "{name}: 260 is the disarm write"),
                "tripwire" => assert_eq!(Some(set.flags), wire.flags, "{name}: the wire's flags"),
                "tripwire_hook" => {
                    assert_eq!(Some(set.flags), hook.flags, "{name}: the hook's flags");
                    let facing = named(field(&set, "fac").unwrap_or_else(|| panic!("{name}: no fac")));
                    assert!(
                        announces(&announced(log), set.pos, facing.opposite()),
                        "{name}: the cell the hook hangs on is not announced"
                    );
                    hooks += 1;
                }
                other => panic!("{name}: a tripwire log writes {other}"),
            }
        }
        for (block, delay) in scheduled(log) {
            match block {
                "tripwire" => {
                    if delay == 0 {
                        assert_eq!(wire.fall_tick(true), Some(0), "{name}: the delay-0 echo");
                        echoes += 1;
                    } else {
                        assert_eq!(Some(delay), wire.sense_tick(false, true), "{name}: the wire's press");
                    }
                }
                "tripwire_hook" => assert_eq!(Some(delay), hook.sense_tick(false, true), "{name}: the hook's recheck"),
                other => panic!("{name}: a tripwire log schedules {other}"),
            }
        }
        traces += 1;
    }
    assert_eq!((traces, echoes), (11, 1), "eleven trace rows, exactly one delay-0 echo");
    assert!(hooks > 0);
    assert_eq!(wire.support, None, "the wire announces no support — it scans for its hook");
    assert_eq!(wire.release, Some(0));
    // `TRIPWIRE_HOOK_SIGNAL DOWN=0,…,EAST=15` for `facing = East`.
    let signals = rows("world_hooks.tsv", "TRIPWIRE_HOOK_SIGNAL").remove(0);
    for kv in signals[1].split(',') {
        let (side, want) = kv.split_once('=').unwrap();
        assert_eq!(hook.direct(15, Direction::East, named(side)), want.parse::<u8>().unwrap(), "HOOK_SIGNAL {side}");
    }
    assert_eq!(hook.feedback, Feedback::TwoBit, "the hook is the row that says two bits");
}

// ---------------------------------------------------------------- 5. the observer

#[test]
fn the_observer_row_is_the_jar_rows() {
    let observer = sensors::OBSERVER;
    let mut arms = 0;
    for row in rows("cauldron_redstone.tsv", "OBSERVER_ARMS") {
        let bit = |i: usize| row[i] == "1";
        let sensed = bit(1) && !bit(3) && !bit(4);
        let want = match row[5] {
            "none" => None,
            delay => {
                let (ticks, priority) = delay.split_once(':').unwrap();
                assert_eq!(priority, "0", "the observer's tick is NORMAL");
                Some(ticks.parse::<u32>().unwrap())
            }
        };
        if let Some(ticks) = want {
            assert_eq!(redstone::OBSERVER, (ticks as i32, redstone::TickPriority::Normal));
        }
        assert_eq!(observer.sense_tick(bit(2), sensed), want, "OBSERVER_ARMS row {arms}");
        arms += 1;
    }
    assert_eq!(arms, 16);
    // The tick: a rise owes `press` (the off), a fall owes nothing.
    for row in rows("cauldron_redstone.tsv", "OBSERVER_TICK") {
        let (powered, after) = (row[1] == "1", row[2] == "1");
        assert_ne!(powered, after, "an observer tick moves the field");
        if powered {
            assert_eq!(None, observer.fall_tick(true), "the fall owes nothing");
        } else {
            assert_eq!(Some(2), observer.recheck(true), "the rise owes the off tick");
        }
        assert_eq!(row[3] == "none", powered, "only the rise schedules");
    }
    assert_eq!(observer.flags, Some(2), "flags=2 is the port's doc, not a table");
    assert_eq!(observer.support, None, "the observer announces the output cell, not a support");
    // The arm and the off are one number, and the row reads the delay `redstone` already holds
    // instead of restating it: `OBSERVER_ARMS` pins the constant and the row is its projection.
    assert_eq!(observer.press, Some(redstone::OBSERVER.0 as u32), "press is the delay, not a copy");
    assert_eq!(observer.release, None, "a fall owes nothing, so the second half is `press`'s");
}

// ---------------------------------------------------------------- 6. the detector and the target

#[test]
fn the_detector_rows_are_the_jar_tables() {
    // `DAYLIGHT <sky> <sun angle, f32 bits> <inverted> <level>`: 140 rows.
    let mut daylight = 0;
    let mut levels = std::collections::BTreeSet::new();
    for row in rows("projectiles_redstone.tsv", "DAYLIGHT") {
        let sky: i32 = row[1].parse().unwrap();
        let angle = f32::from_bits(u32::from_str_radix(row[2], 16).unwrap());
        let inverted = row[3] == "1";
        let level: i32 = row[4].parse().unwrap();
        let law = redstone::daylight::update_signal_strength(sky, angle, inverted);
        assert_eq!(law, level, "DAYLIGHT {sky} {angle} {inverted}");
        assert_eq!(sensors::DAYLIGHT_DETECTOR.field(law), level as u8, "the row's map is the level, clamped");
        levels.insert(level);
        daylight += 1;
    }
    assert_eq!(daylight, 140);
    assert!(levels.len() > 2, "the table pins levels between 0 and 15, so `Level` is not `Binary`");
    assert_eq!(sensors::DAYLIGHT_DETECTOR.flags, Some(3), "`setBlock(pos, state, 3)`: neighbours and clients");
    assert_eq!(sensors::DAYLIGHT_DETECTOR.press, None, "no schedule: the tick is the block entity's `% 20`");

    // `TARGET_STR <axis> <hit> <hit> <hit> <strength>`, `TARGET_CONST <arrows> <other>`.
    let mut target = 0;
    for row in rows("projectiles_redstone.tsv", "TARGET_STR") {
        let axis = match row[1] {
            "x" => Axis::X,
            "y" => Axis::Y,
            _ => Axis::Z,
        };
        let f = |i: usize| f64::from_bits(u64::from_str_radix(row[i], 16).unwrap());
        let want: i32 = row[5].parse().unwrap();
        let law = redstone::target::redstone_strength(f(2), f(3), f(4), axis);
        assert_eq!(law, want, "TARGET_STR {row:?}");
        assert_eq!(sensors::TARGET_ARROW.field(law), want as u8, "the target's field is its strength");
        target += 1;
    }
    assert_eq!(target, 33);
    // `TARGET_CONST 20 8`: one jar row with both numbers is the two rows the block is — the end's
    // delay belongs to the trigger, so the table splits the block rather than growing a second
    // delay column that every other row would carry empty.
    let constant = rows("projectiles_redstone.tsv", "TARGET_CONST").remove(0);
    let arrows: u32 = constant[1].parse().unwrap();
    let other: u32 = constant[2].parse().unwrap();
    assert_eq!(sensors::TARGET_ARROW.press, Some(arrows), "an arrow's end is 20");
    assert_eq!(sensors::TARGET_OTHER.press, Some(other), "anything else's end is 8");
    assert_eq!(
        redstone::target::ACTIVATION_TICKS_ARROWS as u32,
        arrows,
        "the row's press is `redstone::target`'s constant, held once"
    );
    assert_eq!(redstone::target::ACTIVATION_TICKS_OTHER as u32, other);
    assert_eq!(
        sensors::TARGET_OTHER,
        law::sensors::Sensor { press: Some(other), ..sensors::TARGET_ARROW },
        "the two rows differ in `press` and in nothing else"
    );
    // The field moves with no edit — the hit queued the end — so the certificate is a timer, and a
    // second hit replaces the pending end instead of adding one.
    assert_eq!(sensors::TARGET_ARROW.until, Until::Timer);
    assert_eq!(sensors::TARGET_OTHER.until, Until::Timer);
}

// ---------------------------------------------------------------- 7. the detector rail

#[test]
fn the_detector_rail_row_is_the_jar_table() {
    let rail = sensors::DETECTOR_RAIL;
    let mut presses = 0;
    for (idx, row) in rows("world_items_vehicles.tsv", "HOOK_DETECTOR_STEP").into_iter().enumerate() {
        let powered = row[1] == "1";
        let cart = row[2] == "1";
        let flags: i32 = row[4].parse().unwrap();
        let delay: u32 = row[5].parse().unwrap();
        if !powered && cart {
            assert_eq!(rail.flags, Some(flags), "row {idx}: the rail's flags");
            assert_eq!(rail.sense_tick(false, true), Some(delay), "row {idx}: the rail's press");
            presses += 1;
        } else {
            assert_eq!((flags, delay), (0, 0), "row {idx}: nothing is written and nothing is scheduled");
        }
    }
    assert_eq!(presses, 1);
    // `HOOK_DETECTOR_BB`: the search box is the cell, a fifth in from every side but the top.
    let bb = rows("world_items_vehicles.tsv", "HOOK_DETECTOR_BB").remove(0);
    let pos = [bb[1].parse().unwrap(), bb[2].parse().unwrap(), bb[3].parse().unwrap()];
    let want: Vec<f64> = bb[4..10].iter().map(|h| f64::from_bits(u64::from_str_radix(h, 16).unwrap())).collect();
    let got = law::block_hooks::detector_rail_search_bb(pos);
    for (a, w) in [got.min.x, got.min.y, got.min.z, got.max.x, got.max.y, got.max.z].iter().zip(&want) {
        assert_eq!(a.to_bits(), w.to_bits(), "HOOK_DETECTOR_BB");
    }
    assert_eq!(rail.support, Some(Support::Below), "the rail announces the block below");
    assert_eq!(rail.fall_tick(true), None, "block_hooks.rs:431 schedules only while a cart is there");
}

// ---------------------------------------------------------------- 8. the certificates

/// The two rows whose sense was stored with no expiry, judged against the jar's own answers.
///
/// The rail's `powered` is the field the row already holds, not a sense; the certificate a crossing
/// starts is the row's deadline, and `HOOK_DETECTOR_STEP` says what happens at each of the four
/// crossings — including the one that proves a cart's **leave is not an event**: `1 0 …` is a
/// powered rail with no cart and the jar answers `NoOp`.
#[test]
fn the_rail_certificate_is_the_jar_rows() {
    let mut owed_at = Vec::new();
    for row in rows("world_items_vehicles.tsv", "HOOK_DETECTOR_STEP") {
        let (powered0, has_cart) = (row[1] == "1", row[2] == "1");
        let cert = law::block_hooks::detector_rail_certificate(powered0, has_cart);
        assert_eq!(cert.field, has_cart, "{}: the field is the cart", row[1]);
        assert_eq!(cert.moved, has_cart != powered0, "{}: the move", row[1]);
        assert_eq!(sensors::DETECTOR_RAIL.until, Until::Deadline, "{}: the certificate", row[1]);
        // The harness routes a powered cell through `entity_inside`, which is the standing
        // certificate; an unpressed one through `check_pressed`, which is a fresh crossing.
        let answer = law::block_hooks::detector_rail_entity_inside(powered0, true, has_cart);
        if powered0 {
            assert!(answer.is_none(), "{}: a standing certificate recomputes nothing", row[1]);
        } else {
            let result = answer.expect("a fresh crossing computes");
            let jar_deadline = row[5].parse::<u32>().ok().filter(|d| *d > 0);
            assert_eq!(result.schedule_tick_delay, jar_deadline, "{}: jar deadline", row[1]);
            assert_eq!(result.schedule_tick_delay, cert.owed, "{}: row deadline", row[1]);
            assert_eq!(result.new_powered, row[3] == "1", "{}: jar field", row[1]);
            assert_eq!(result.set_block_flags.unwrap_or(0), row[4].parse().unwrap(), "{}: jar flags", row[1]);
            owed_at.push(cert.owed);
        }
    }
    assert_eq!(owed_at, vec![None, Some(20)], "one of the two fresh crossings owes a deadline");
}

/// The sculk sensor states a timer whose number the port does not carry: the timestamp has a home,
/// the held time is the table's declared hole and is not guessed.
#[test]
fn the_sculk_certificate_is_a_timer_with_a_declared_hole() {
    assert_eq!(sensors::SCULK_SENSOR.until, Until::Timer);
    assert_eq!(sensors::SCULK_SENSOR.press, None, "the held time is the hole");
    assert_eq!(sensors::SCULK_SENSOR.flags, Some(3));
    // A step in the inactive phase enqueues the phase's end; the number is absent, so is the entry.
    assert_eq!(law::block_hooks::sculk_phase_until(true), None);
    assert_eq!(law::block_hooks::sculk_phase_until(false), None);
    // The rail's deadline and the row are one number, held once.
    assert_eq!(sensors::DETECTOR_RAIL.press, Some(20));
}

// ---------------------------------------------------------------- 9. a sensor's deadline on the wheel

/// The seat a sensor's entry is placed with: the sensor column, `NORMAL` priority (every
/// `SCHED(…)` the jar rows carry is a plain block tick, and `LevelTicks` defaults it to `NORMAL`),
/// one id per cell, the sensor table as the owner and `sensors.tsv` as the evidence.
fn sensor_seat(pos: law::BlockPos) -> law::certificate::Seat {
    use law::certificate::{Class, Evidence, Generator, Local, Seat, Table};
    Seat {
        class: Class::Sensor,
        priority: law::ticks::TickPriority::Normal,
        // The id is the cell: two rails at one tick have one canonical order, whatever order the
        // caller placed them in.
        id: (pos[0] as i64) << 40 | (pos[1] as i64) << 20 | pos[2] as i64,
        owner: Generator::Sensor,
        evidence: Evidence { table: Table::Sensors, row: 12 },
        local: Local::ROOT,
    }
}

fn rail(pos: law::BlockPos, pressed_at: u64, horizon: u64) -> law::sensors::deadline::Facts {
    law::sensors::deadline::Facts {
        seat: sensor_seat(pos),
        pos,
        pressed_at,
        owes: sensors::press_of(sensors::DETECTOR_RAIL),
        horizon,
        cause: law::sensors::deadline::Cause::Recheck,
    }
}

/// The rail's deadline is an **entry**, not a field: one crossing at `pressed_at + press`, its key
/// the canonical `[tick, priority, id]`, and nothing after it. The wheel then owes an undisturbed
/// world zero wake-ups — the same claim `certificate_witness` makes for the daylight row, made here
/// for the sensor table's own deadline.
#[test]
fn the_rails_deadline_is_one_entry_and_it_fires_once() {
    use law::certificate::{Crossing, Kind, Wheel};
    use law::sensors::deadline;

    let facts = rail([3, 64, 5], 0, 2_000);
    let entry = deadline::derive(&facts);
    assert!(!entry.is_settled(), "a press leaves one cause in the queue");
    assert_eq!(entry.first_tick(), 20, "PRESSED_CHECK_PERIOD: `pressed_at + press`");
    assert_eq!(
        entry.crossings(),
        [Crossing { at: 20, cause: deadline::Cause::Recheck }].as_slice()
    );
    assert_eq!(entry.horizon(), 2_000);
    assert_eq!(
        entry.key(),
        [20, law::ticks::TickPriority::Normal as i64, facts.seat.id, Kind::kind(&deadline::Cause::Recheck)],
        "the key is (tick, priority, id, kind): the tick the re-check is due, and which cause it is"
    );

    let mut wheel: Wheel<deadline::Cause, deadline::Facts> = Wheel::new();
    let a = wheel.place(deadline::derive(&rail([3, 64, 5], 0, 2_000)));
    let b = wheel.place(deadline::derive(&rail([40, 64, 5], 5, 2_000)));
    assert_ne!(a, b);

    let mut fired = Vec::new();
    for now in 0..100_000u64 {
        for (_, crossing) in wheel.due(now) {
            fired.push(crossing.at);
        }
    }
    assert_eq!(fired, vec![20, 25], "one cause per press, in (tick, id) order, and nothing else");
    assert_eq!(wheel.fired(), 2);
    assert_eq!(wheel.wakes(), 0, "no edit arrived, so the index was never consulted");
}

/// What wakes a deadline: an edit of the cell, or of the block it announces through. Nothing else —
/// and, in particular, **not a cart**: a minecart crossing the box is the one wake the wheel has no
/// word for.
#[test]
fn an_edit_of_the_cell_or_its_support_wakes_the_deadline_and_a_cart_does_not() {
    use law::certificate::{Edit, Wheel};
    use law::sensors::deadline;

    let mut wheel: Wheel<deadline::Cause, deadline::Facts> = Wheel::new();
    let handle = wheel.place(deadline::derive(&rail([3, 64, 5], 0, 2_000)));
    assert_eq!(wheel.wake(Edit::Player([3, 64, 5])), vec![handle], "the cell itself");
    assert_eq!(wheel.wake(Edit::Player([3, 63, 5])), vec![handle], "the block it announces through");
    assert!(wheel.wake(Edit::Player([3, 65, 5])).is_empty(), "nothing above is read");
    assert!(wheel.wake(Edit::Time).is_empty(), "a sensor's deadline does not read the clock");
    assert_eq!(wheel.wakes(), 2);

    // The gap, in one line: `Dep` has no variant for a body in a box, so a cart arriving cannot
    // wake the entry. It can name the cart only as `Dep::Prediction(handle)` — which requires the
    // cart to be an entry of its own. Until it is (`sim.rs` owns carts), the rail's *crossing* is
    // an event the wheel cannot see; only its deadline is.
    let cart = deadline::deps(&rail([3, 64, 5], 0, 2_000));
    assert!(
        !cart.cells().any(|d| matches!(d, law::certificate::Dep::Prediction(_))),
        "a cart is not a dependency: the wheel has no `Edit` for a body crossing a box"
    );
}

/// The wheel has no verb for the other half of a timer: **a later event cancels the pending end**.
/// `place` appends and nothing removes, so re-arming a deadline leaves the old one in the calendar,
/// where it fires. This test measures that, and it is the exact list of what a sensor's entry needs
/// before `Until::Timer` is a claim the wheel can keep.
#[test]
fn a_re_armed_deadline_has_nowhere_to_go() {
    use law::certificate::{Edit, Wheel};
    use law::sensors::deadline;

    let mut wheel: Wheel<deadline::Cause, deadline::Facts> = Wheel::new();
    let first = wheel.place(deadline::derive(&rail([3, 64, 5], 0, 2_000)));
    // A second hit (or a cart still in the box) at t = 10 replaces the end: the same cell, one
    // period on. `Certificate::re_derive` computes the new entry, and no wheel call installs it.
    let second = wheel.place(deadline::derive(&rail([3, 64, 5], 10, 2_000)));
    assert_ne!(first, second);
    assert_eq!(wheel.len(), 2, "one cell, two entries: the wheel cannot replace the first");

    let mut fired = Vec::new();
    for now in 0..100_000u64 {
        for (_, crossing) in wheel.due(now) {
            fired.push(crossing.at);
        }
    }
    assert_eq!(fired, vec![20, 30], "the cancelled end fires anyway: `Timer` is unrepresentable");
    assert_eq!(wheel.wakes(), 0, "and no edit was needed to see it — the calendar itself is wrong");

    // The gap this test used to end on is closed, and it is closed *in the wheel*, not here: a
    // spent entry leaves its column and its slot says so (`first_tick` is `u64::MAX`), and
    // `Wheel::renew` installs a re-derived entry under the handle it was placed with. What is still
    // unwritten is the sensor's own use of it — re-arming `Until::Timer` means `deadline::derive`
    // re-derived from the re-arm, which is the sensor's call, not the wheel's.
    let spent = wheel.entry(first).expect("the slot is kept");
    assert!(spent.is_settled(), "a spent entry owes nothing and says so");
    assert_eq!(spent.first_tick(), u64::MAX, "so the wheel never looks at it again");
    assert_eq!(wheel.wake(Edit::Player([3, 64, 5])).len(), 2, "the wake is the deps', not the form's");
}

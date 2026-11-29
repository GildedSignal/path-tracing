// The witness for `env_damage`: what a hit costs, and when the next one is due.
//
// `data/env_damage.tsv` — one observation per row: a body in a state, and what one call to the
// driver does to it. Columns (tab separated), in order:
//   1  tag                the case's name
//   2  sources            the exposure mask: `-`, or comma-separated `Source` names
//   3  tick               `Exposure::tick`
//   4  wall               `-`, or `pre:post` horizontal speed as f64 bits
//   5  health             `PlayerState::health` before, f32 bits
//   6  cooldown           `hurt_cooldown.remaining_ticks` before
//   7  last               `hurt_cooldown.last_raw_hit` before, f32 bits
//   8  absorption         `absorption` before, f32 bits
//   9  profile            `-`, or `invulnerable`
//  10  asked              expected mask of rows that requested a hit
//  11  landed             expected mask of rows the pipeline accepted
//  12  health_after       f32 bits
//  13  cooldown_after
//  14  last_after         f32 bits
//  15  absorption_after   f32 bits
//  16  exhaustion_after   f32 bits
//  17  provenance         see below
//
// `data/env_damage_schedule.tsv` — the schedule: one observation per row, the tick the body's
// presence next lands a hit on. Columns:
//   1  tag   2  sources   3  now (`Exposure::tick`)   4  cooldown   5  last (f32 bits)
//   6  health (f32 bits)   7  wall   8  due (a tick, or `-` for none)   9  mask   10  provenance
//
// **Provenance.** Every row says where its expectation came from, as one or more
// `scheme:path[:line]` items joined by `+`; an item with no scheme inherits the previous one. A
// scheme is `jar` (a row of `tests/data/*.tsv`, captured from the server jar), `recording`,
// `gate` (a frozen capture spec under `oracles/`) or `derived` (reconstructed from code already in
// the crate; the cite is where that code is). Every path must exist. A line number is checked for a
// table (data does not move when code does) and **not** for a `.rs` file, so a citation cannot
// break when another lane inserts a line.

use law::env_damage::{ask, due, Exposure, Source};
use law::{HurtCooldown, PlayerState, Profile};

fn h32(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap())
}

fn h64(s: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(s.trim_start_matches("0x"), 16).unwrap())
}

const NAMES: [(Source, &str); 7] = [
    (Source::Cactus, "cactus"),
    (Source::HotFloor, "hot_floor"),
    (Source::InWall, "in_wall"),
    (Source::OutOfWorld, "out_of_world"),
    (Source::FlyIntoWall, "fly_into_wall"),
    (Source::Drown, "drown"),
    (Source::Freeze, "freeze"),
];

fn source(name: &str) -> Source {
    NAMES.iter().find(|(_, n)| *n == name.trim()).unwrap_or_else(|| panic!("unknown source {name:?}")).0
}

fn mask(field: &str) -> u8 {
    if field == "-" { 0 } else { field.split(',').map(|n| source(n).bit()).fold(0, |a, b| a | b) }
}

fn wall(field: &str) -> Option<(f64, f64)> {
    if field == "-" { return None; }
    let (pre, post) = field.split_once(':').unwrap();
    Some((h64(pre), h64(post)))
}

fn names(mask: u8) -> String {
    let set: Vec<_> = NAMES.iter().filter(|(s, _)| mask & s.bit() != 0).map(|(_, n)| *n).collect();
    if set.is_empty() { "-".into() } else { set.join(",") }
}

fn scheme_name(word: &str) -> bool {
    matches!(word, "gate" | "recording" | "jar" | "derived")
}

/// `derived:src/core.rs:194+src/world.rs:178` and `jar:tests/data/movement_wired.tsv:252+derived:…`
/// are both legal: an item without a scheme inherits the one before it.
fn provenance(field: &str) -> bool {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/");
    let mut seen_scheme = false;
    for item in field.split('+') {
        let cite = match item.split_once(':') {
            Some((word, rest)) if scheme_name(word) => {
                seen_scheme = true;
                rest
            }
            _ if !seen_scheme => return false,
            _ => item,
        };
        let (path, line) = match cite.rsplit_once(':') {
            Some((path, line)) if line.parse::<u32>().is_ok() => (path, Some(line.parse::<u32>().unwrap())),
            _ => (cite, None),
        };
        let full = [format!("{root}{path}"), format!("{root}../../{path}")].into_iter().find(|p| std::path::Path::new(p).exists());
        let Some(full) = full else { return false };
        // A table's line number is data and is pinned; a source line is not.
        if let Some(line) = line.filter(|_| path.ends_with(".tsv")) {
            let rows = std::fs::read_to_string(&full).map(|t| t.lines().count()).unwrap_or(0);
            if line == 0 || line as usize > rows { return false; }
        }
    }
    true
}

#[test]
fn one_row_is_one_observation() {
    let mut count = 0;
    for (line, row) in include_str!("data/env_damage.tsv").lines().enumerate() {
        let f: Vec<&str> = row.split('\t').collect();
        assert_eq!(f.len(), 17, "row {line} has {} fields: {row}", f.len());
        let (sources, asked, landed) = (mask(f[1]), mask(f[9]), mask(f[10]));
        let mut state = PlayerState {
            health: h32(f[4]),
            hurt_cooldown: HurtCooldown { remaining_ticks: f[5].parse().unwrap(), last_raw_hit: h32(f[6]) },
            absorption: h32(f[7]),
            ..PlayerState::default()
        };
        if f[8] != "-" {
            assert_eq!(f[8], "invulnerable", "row {line}: {row}");
            state.profile = Profile { invulnerable: true, ..Profile::default() }.into();
        }
        let exposure = Exposure { sources, wall: wall(f[3]), tick: f[2].parse().unwrap() };

        let actual = ask(&mut state, exposure);

        assert_eq!(actual.0, asked, "row {line} {}: asked {} != {}", f[0], names(actual.0), f[9]);
        assert_eq!(actual.1, landed, "row {line} {}: landed {} != {}", f[0], names(actual.1), f[10]);
        for (what, got, want) in [
            ("health", state.health, h32(f[11])),
            ("last", state.hurt_cooldown.last_raw_hit, h32(f[13])),
            ("absorption", state.absorption, h32(f[14])),
            ("exhaustion", state.exhaustion, h32(f[15])),
        ] {
            assert_eq!(got.to_bits(), want.to_bits(), "row {line} {}: {what} {got:?} != {want:?}", f[0]);
        }
        assert_eq!(state.hurt_cooldown.remaining_ticks, f[12].parse::<i32>().unwrap(), "row {line} {}: cooldown", f[0]);
        assert!(provenance(f[16]), "row {line} {}: provenance {} does not resolve", f[0], f[16]);
        count += 1;
    }
    assert_eq!(count, 16, "rows in env_damage.tsv");
}

#[test]
fn the_schedule_is_the_windows_deadline() {
    let mut count = 0;
    for (line, row) in include_str!("data/env_damage_schedule.tsv").lines().enumerate() {
        let f: Vec<&str> = row.split('\t').collect();
        assert_eq!(f.len(), 10, "schedule row {line} has {} fields: {row}", f.len());
        let state = PlayerState {
            health: h32(f[5]),
            hurt_cooldown: HurtCooldown { remaining_ticks: f[3].parse().unwrap(), last_raw_hit: h32(f[4]) },
            ..PlayerState::default()
        };
        let exposure = Exposure { sources: mask(f[1]), wall: wall(f[6]), tick: f[2].parse().unwrap() };

        let actual = due(&state, exposure);

        let expected = if f[7] == "-" { None } else { Some((f[7].parse::<i32>().unwrap(), mask(f[8]))) };
        assert_eq!(actual, expected, "schedule row {line} {}: due {actual:?} != {expected:?}", f[0]);
        assert!(provenance(f[9]), "schedule row {line} {}: provenance {} does not resolve", f[0], f[9]);
        count += 1;
    }
    assert_eq!(count, 11, "rows in env_damage_schedule.tsv");
}

/// The rate itself, end to end: a per-tick source under the shared window hurts one hit in ten
/// ticks. Every landing below is what the table already states for `hot-floor-at-ten`; the
/// sequence and its four accepted ticks are the frozen gate's `magma-standing` observation
/// (`oracles/1.9a-contact-damage-witness/gate.md`: accepted relative ticks 0, 10, 20, 30; end
/// health 19, 18, 17, 16).
#[test]
fn the_window_makes_a_per_tick_source_a_rate() {
    let mut s = PlayerState::default();
    let mut accepted = Vec::new();
    for tick in 0..32 {
        if ask(&mut s, Exposure { sources: Source::HotFloor.bit(), wall: None, tick }).1 != 0 {
            accepted.push(tick);
        }
        law::basis::clock::COOLDOWN.cool(&mut s.hurt_cooldown.remaining_ticks);
    }
    assert_eq!(accepted, vec![0, 10, 20, 30]);
    assert_eq!(s.health.to_bits(), 16.0f32.to_bits());
}

/// The row that makes the schedule sound: `due` is the inverse of the gate, not a second copy of
/// it. For every cooldown state in a domain that covers the window, the amount and the period, the
/// first tick at which `ask` actually lands a hit is the tick `due` names — so the schedule can
/// never move a hit earlier or later than the pipeline would have put it.
#[test]
fn the_schedule_agrees_with_the_window() {
    let landing = |source: Source, remaining: i32, last: f32, now: i32| -> Option<i32> {
        let mut s = PlayerState {
            hurt_cooldown: HurtCooldown { remaining_ticks: remaining, last_raw_hit: last },
            ..PlayerState::default()
        };
        for tick in now..now + 61 {
            if ask(&mut s, Exposure { sources: source.bit(), wall: None, tick }).1 != 0 { return Some(tick); }
            law::basis::clock::COOLDOWN.cool(&mut s.hurt_cooldown.remaining_ticks);
        }
        None
    };
    let mut checked = 0;
    for source in [Source::HotFloor, Source::Drown, Source::Freeze, Source::OutOfWorld] {
        for remaining in 0..=30 {
            for last in [0.0f32, 1.0, 2.0] {
                for now in [0, 5, 39, 160] {
                    let state = PlayerState {
                        hurt_cooldown: HurtCooldown { remaining_ticks: remaining, last_raw_hit: last },
                        ..PlayerState::default()
                    };
                    let exposure = Exposure { sources: source.bit(), wall: None, tick: now };
                    let scheduled = due(&state, exposure).map(|(tick, _)| tick);
                    assert_eq!(
                        scheduled,
                        landing(source, remaining, last, now),
                        "{} remaining {remaining} last {last} now {now}", names(source.bit())
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 4 * 31 * 3 * 4);
}

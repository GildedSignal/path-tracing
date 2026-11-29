// The witness for `env_damage`: one observation per row.
//
// Columns (tab separated), in order:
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
//  17  provenance         `gate:` `recording:` `jar:` or `derived:`, then one or more
//                         `path[:line]` joined by `+`. `derived` means reconstructed from code
//                         already in the crate, and the cite is where that code is.
//
// A provenance path must exist; a line number is not checked, because a citation that breaks when
// another lane inserts a line would be a witness of the implementation instead of the behaviour.

use law::env_damage::{ask, Exposure, Source};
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

/// `derived:src/core.rs:194+src/world.rs:178` cites two places; every path must exist.
fn provenance(field: &str) -> bool {
    let (scheme, cites) = field.split_once(':').unwrap_or_else(|| panic!("no provenance: {field}"));
    assert!(matches!(scheme, "gate" | "recording" | "jar" | "derived"), "unknown provenance scheme {scheme:?}");
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/");
    cites.split('+').all(|cite| {
        let path = match cite.rsplit_once(':') {
            Some((path, line)) if line.parse::<u32>().is_ok() => path,
            _ => cite,
        };
        [format!("{root}{path}"), format!("{root}../../{path}")].iter().any(|p| std::path::Path::new(p).exists())
    })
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

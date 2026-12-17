#[path = "support/walk.rs"]
mod walk;

// The witness for `env_damage`: what a hit costs, and which of the body's facts may ask for one.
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
// **Provenance.** Every row says where its expectation came from, as one or more
// `scheme:path[:line]` items joined by `+`; an item with no scheme inherits the previous one. A
// scheme is `jar` (a row of `tests/data/*.tsv`, captured from the server jar), `recording`,
// `gate` (a frozen capture spec under `oracles/`) or `derived` (reconstructed from code already in
// the crate; the cite is where that code is). Every path must exist. A line number is checked for a
// table (data does not move when code does) and **not** for a `.rs` file, so a citation cannot
// break when another lane inserts a line.
//
// There is no schedule table: the forward schedule was deleted because nothing in the tree can call
// it (see `src/env_damage.rs`'s module doc). What survives here is the table and the rate.

use law::env_damage::{ask, Exposure, Source};
use law::{HurtCooldown, PlayerState, Profile};

fn h32(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap())
}

fn h64(s: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(s.trim_start_matches("0x"), 16).unwrap())
}

const NAMES: [(Source, &str); 6] = [
    (Source::Cactus, "cactus"),
    (Source::HotFloor, "hot_floor"),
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
    for row in walk::rows!("data/env_damage.tsv") {
        let f = row.fields();
        assert_eq!(f.len(), 17, "{row:?} states {} fields", f.len());
        let (sources, asked, landed) = (mask(f[1]), mask(f[9]), mask(f[10]));
        let mut state = PlayerState {
            health: h32(f[4]),
            hurt_cooldown: HurtCooldown { remaining_ticks: f[5].parse().unwrap(), last_raw_hit: h32(f[6]) },
            absorption: h32(f[7]),
            ..PlayerState::default()
        };
        if f[8] != "-" {
            assert_eq!(f[8], "invulnerable", "row {row}: {row}");
            state.profile = Profile { invulnerable: true, ..Profile::default() }.into();
        }
        let exposure = Exposure { sources, contact: None, wall: wall(f[3]), tick: f[2].parse().unwrap() };

        let actual = ask(&mut state, exposure);

        assert_eq!(actual.0, asked, "row {row} {}: asked {} != {}", f[0], names(actual.0), f[9]);
        assert_eq!(actual.1, landed, "row {row} {}: landed {} != {}", f[0], names(actual.1), f[10]);
        for (what, got, want) in [
            ("health", state.health, h32(f[11])),
            ("last", state.hurt_cooldown.last_raw_hit, h32(f[13])),
            ("absorption", state.absorption, h32(f[14])),
            ("exhaustion", state.exhaustion, h32(f[15])),
        ] {
            assert_eq!(got.to_bits(), want.to_bits(), "row {row} {}: {what} {got:?} != {want:?}", f[0]);
        }
        assert_eq!(state.hurt_cooldown.remaining_ticks, f[12].parse::<i32>().unwrap(), "row {row} {}: cooldown", f[0]);
        assert!(provenance(f[16]), "row {row} {}: provenance {} does not resolve", f[0], f[16]);
        count += 1;
    }
    assert_eq!(count, 15, "rows in env_damage.tsv");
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
        if ask(&mut s, Exposure { sources: Source::HotFloor.bit(), contact: None, wall: None, tick }).1 != 0 {
            accepted.push(tick);
        }
        law::basis::clock::COOLDOWN.cool(&mut s.hurt_cooldown.remaining_ticks);
    }
    assert_eq!(accepted, vec![0, 10, 20, 30]);
    assert_eq!(s.health.to_bits(), 16.0f32.to_bits());
}

/// The table's order is a row too, because the window makes it one: of two sources that ask in the
/// same tick only the first lands at its full amount, and the second is refused or pays its excess.
/// The jar's order is `Entity.baseTick`'s void (`checkBelowWorld@213-217`), `LivingEntity.baseTick`'s
/// air clock (`@206-396`), the glide collision (`handleFallFlyingCollisions@66-70`), the cell walk
/// (`LivingEntity.aiStep@620-638`), and the freeze clock that closes `aiStep` (`@697-768`).
#[test]
fn the_table_runs_in_the_jars_order() {
    // The void before the air clock: a body below the world that is also drowning pays the void's
    // four (`ServerResourceEvent::FellOutOfWorld`), which is the raw hit the window then refuses
    // the drown's two against.
    let mut s = PlayerState::default();
    let (asked, landed) = ask(&mut s, Exposure { sources: Source::OutOfWorld.bit() | Source::Drown.bit(), contact: None, wall: None, tick: 0 });
    assert_eq!((asked, landed), (Source::OutOfWorld.bit() | Source::Drown.bit(), Source::OutOfWorld.bit()), "void then air");
    assert_eq!((s.health, s.hurt_cooldown.last_raw_hit), (16.0, 4.0));

    // The cells' own request before the freeze clock: it is not a row, so it is not in the mask, but
    // the row the window then has no room for says where it landed. A body in soul fire on the
    // freeze beat pays the cells' two first (`data/minecraft/damage_type/in_fire.json`: amount 2,
    // exhaustion 0.1) and the freeze's one is refused inside that window.
    let mut s = PlayerState::default();
    let (asked, landed) = ask(&mut s, Exposure { sources: Source::Freeze.bit(), contact: Some(law::ContactDamage::InFire { soul: true }), wall: None, tick: 0 });
    assert_eq!((asked, landed), (Source::Freeze.bit(), 0), "cells then freeze");
    assert_eq!((s.health, s.exhaustion.to_bits()), (18.0, 0.1f32.to_bits()), "the cells' hit is the one that lands");
}

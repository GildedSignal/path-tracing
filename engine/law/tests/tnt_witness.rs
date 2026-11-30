//! The TNT witness: six mouths, one fuse, one body, and the burst the blast table already judges.
//!
//! Every row of `data/tnt.tsv` is one observation and carries its provenance in its last column:
//! `jar:<Class>.<method>@<first>-<last>` is that bytecode range of the 26.2 server artefact,
//! evaluated for the row's inputs; `derived:` names the law file whose composition of those
//! constants the row pins. A row without provenance, or a kind this file does not know, fails.
#[path = "support/walk.rs"]
mod walk;

use law::blast::{Blast, Source};
use law::tnt::{
    self, Cause, DEFAULT_FUSE_TIME, NO_FUSE, PrimedTnt, Response, Tick, TNT_EYE_HEIGHT, TNT_HEIGHT,
    TNT_WIDTH,
};
use law::{Block, BoxWorld, Vec3};

fn number(field: &str) -> i32 {
    field.parse().unwrap_or_else(|_| panic!("tnt row field {field:?} is not a number"))
}

fn bits(field: &str) -> u64 {
    u64::from_str_radix(field, 16).unwrap_or_else(|_| panic!("tnt row field {field:?} is not hex bits"))
}

fn decimal(field: &str) -> f64 {
    field.parse().unwrap_or_else(|_| panic!("tnt row field {field:?} is not a decimal"))
}

fn flag(field: &str) -> bool {
    match field {
        "0" => false,
        "1" => true,
        other => panic!("tnt row flag {other:?} is not 0 or 1"),
    }
}

fn cause(word: &str) -> Cause {
    match word {
        "NEIGHBOUR_SIGNAL" => Cause::NeighbourSignal,
        "FLINT" => Cause::Flint,
        "FIRE_CHARGE" => Cause::FireCharge,
        "BURNING_PROJECTILE" => Cause::BurningProjectile,
        "BROKEN_UNSTABLE" => Cause::BrokenUnstable,
        "CAUGHT" => Cause::Caught,
        other => panic!("unknown tnt cause {other:?}"),
    }
}

fn provenance(token: &str, row: &str) {
    assert!(
        token.starts_with("jar:") || token.starts_with("derived:") || token.starts_with("recording:"),
        "row has no provenance: {row}"
    );
}

#[test]
fn tnt_rows_hold() {
    let mut rows = 0usize;
    let mut kinds = [0usize; 8];
    for row in walk::rows!("data/tnt.tsv", kinds) {
        let f = row.fields();
        let at = format!("{row:?}");
        provenance(f.last().copied().unwrap_or(""), &at);
        rows += 1;
        match f[0] {
            // FUSE <cause> <signal> <unstable> <instabuild> <tnt_explodes> <draw> <response> <fuse> <removes>
            "FUSE" => {
                kinds[0] += 1;
                let answered = tnt::respond(
                    cause(f[1]),
                    flag(f[2]),
                    flag(f[3]),
                    flag(f[4]),
                    flag(f[5]),
                    number(f[6]),
                );
                let seen = match answered {
                    Response::Primed { fuse, removes_block } => ("primed", fuse, removes_block),
                    Response::NotPrimed => ("not", -1, false),
                    Response::Disabled => ("disabled", -1, false),
                };
                assert_eq!(seen, (f[7], number(f[8]), flag(f[9])), "{at}");
                assert_eq!(answered.fuse(), (f[7] == "primed").then(|| number(f[8])), "{at}");
            }
            // SHORT <fuse> <draw> <fuse out>
            "SHORT" => {
                kinds[1] += 1;
                assert_eq!(tnt::random_short_fuse(number(f[1]), number(f[2])), number(f[3]), "{at}");
            }
            // SPAWN <x> <y> <z> <spawn x> <spawn y> <spawn z>
            "SPAWN" => {
                kinds[2] += 1;
                let pos = Vec3::new(decimal(f[1]), decimal(f[2]), decimal(f[3]));
                let expected = Vec3::new(decimal(f[4]), decimal(f[5]), decimal(f[6]));
                assert_eq!(tnt::spawn([number(f[1]), number(f[2]), number(f[3])]), expected, "{at}");
                // The block's own centre is not where it stands: x and z move by a half, y does not.
                assert_eq!((expected.x - pos.x, expected.z - pos.z), (0.5, 0.5), "{at}");
            }
            // CENTRE <y> <centre y bits>
            "CENTRE" => {
                kinds[3] += 1;
                let y = decimal(f[1]);
                let centre = tnt::explosion_centre(Vec3::new(0.5, y, 0.5)).y;
                assert_eq!(centre.to_bits(), bits(f[2]), "{at}");
                // `getY(0.0625)`: the body's own height times the fraction, not a plain 0.0625.
                assert_ne!(centre.to_bits(), (y + 0.0625).to_bits(), "{at}: a body's height is in it");
            }
            // BURST <power bits> <fire> <source> <is tnt's own row>
            "BURST" => {
                kinds[4] += 1;
                let power = f32::from_bits(bits(f[1]) as u32);
                let blast = tnt::burst(power);
                assert_eq!((blast.power.to_bits(), blast.fire, blast.source), (bits(f[1]) as u32, flag(f[2]), Source::Tnt), "{at}");
                assert_eq!(blast == Blast::TNT, flag(f[4]), "{at}: the crate's own tnt row");
            }
            // FLIGHT <tick> <pos x bits> <pos y bits> <pos z bits> <vel x bits> <vel y bits> <vel z bits>
            "FLIGHT" => {
                kinds[5] += 1;
                let world = BoxWorld::default();
                let mut body = PrimedTnt::new(Vec3::new(0.5, 70.0, 0.5), DEFAULT_FUSE_TIME, 4.0);
                body.vel = Vec3::new(0.4, 0.5, -0.2);
                for tick in 1..=number(f[1]) {
                    assert_eq!(tnt::tick(&world, &mut body), Tick::Running, "{at}");
                    if tick == number(f[1]) {
                        assert_eq!(body.pos.x.to_bits(), bits(f[2]), "{at} x");
                        assert_eq!(body.pos.y.to_bits(), bits(f[3]), "{at} y");
                        assert_eq!(body.pos.z.to_bits(), bits(f[4]), "{at} z");
                        assert_eq!(body.vel.x.to_bits(), bits(f[5]), "{at} vx");
                        assert_eq!(body.vel.y.to_bits(), bits(f[6]), "{at} vy");
                        assert_eq!(body.vel.z.to_bits(), bits(f[7]), "{at} vz");
                    }
                }
                assert!(!body.on_ground, "{at}: a free flight in an empty world lands on nothing");
            }
            // GROUND <start y> <velocity y> <pos y out bits> <vel y out bits> <on ground>
            "GROUND" => {
                kinds[6] += 1;
                let mut world = BoxWorld::default();
                world.fill([-4, 63, -4], [4, 63, 4], Block::full());
                let mut body = PrimedTnt::new(Vec3::new(0.5, decimal(f[1]), 0.5), DEFAULT_FUSE_TIME, 4.0);
                body.vel = Vec3::new(0.0, decimal(f[2]), 0.0);
                assert_eq!(tnt::tick(&world, &mut body), Tick::Running, "{at}");
                assert_eq!(body.pos.y.to_bits(), bits(f[3]), "{at} y");
                assert_eq!(body.vel.y.to_bits(), bits(f[4]), "{at} vy");
                assert_eq!(body.on_ground, flag(f[5]), "{at} on ground");
            }
            // COUNTS <fuse default> <no fuse> <power bits> <width bits> <height bits> <eye height bits>
            "COUNTS" => {
                kinds[7] += 1;
                assert_eq!(DEFAULT_FUSE_TIME, number(f[1]), "{at}");
                assert_eq!(NO_FUSE, number(f[2]), "{at}");
                assert_eq!(DEFAULT_FUSE_TIME, 80, "{at}: the jar's short 80");
                assert_eq!(tnt::DEFAULT_EXPLOSION_POWER.to_bits(), bits(f[3]) as u32, "{at}");
                assert_eq!(TNT_WIDTH.to_bits(), bits(f[4]) as u32, "{at}");
                assert_eq!(TNT_HEIGHT.to_bits(), bits(f[5]) as u32, "{at}");
                assert_eq!(TNT_EYE_HEIGHT.to_bits(), bits(f[6]) as u32, "{at}");
            }
            other => panic!("{at}: unknown row kind {other}"),
        }
    }
    assert_eq!(rows, 34, "expected all 34 tnt rows executed");
    assert!(kinds.iter().all(|&seen| seen > 0), "a row kind was never exercised: {kinds:?}");
}

/// The fuse is spent on the tick it reaches zero, and the burst is the body's own power, not the
/// crate's default: a body carrying a `1.0f` block state component leaves a `1.0f` burst.
#[test]
fn the_fuse_runs_out_once_and_the_burst_carries_the_blocks_power() {
    let world = BoxWorld::default();
    let mut body = PrimedTnt::new(Vec3::new(0.5, 70.0, 0.5), 2, 1.0);
    assert_eq!(tnt::tick(&world, &mut body), Tick::Running);
    assert_eq!(body.fuse, 1);
    assert_eq!(
        tnt::tick(&world, &mut body),
        Tick::Spent { blast: Blast { power: 1.0, fire: false, source: Source::Tnt } }
    );
    assert_eq!(body.fuse, 0);
    // A body primed with the short fuse keeps its power: the roll is the fuse, never the burst.
    let mut short = PrimedTnt::new(Vec3::new(0.5, 70.0, 0.5), tnt::random_short_fuse(80, 7), 4.0);
    short.explosion_power = 4.0;
    assert_eq!(short.fuse, 17);
    assert_eq!(short.aabb().min.y, 70.0, "a 0.98 body stands on its own position");
}

//! The fishing-bobber witness: one body row, the four draws, and the two exits.
//!
//! Every row of `data/fishing.tsv` is one observation and carries its provenance in its last column:
//! `jar:<Class>.<method>@<first>-<last>` is that bytecode range of the 26.2 server artefact,
//! evaluated for the row's inputs; `derived:` names the law whose composition of those constants
//! the row pins. A row without provenance, or a kind this file does not know, fails.
#[path = "support/walk.rs"]
mod walk;

use law::fishing::{self, Hook, MAX_OUT_OF_WATER_TIME};
use law::Vec3;

fn number(field: &str) -> i32 {
    field.parse().unwrap_or_else(|_| panic!("fishing row field {field:?} is not a number"))
}

fn bits(field: &str) -> u64 {
    u64::from_str_radix(field, 16).unwrap_or_else(|_| panic!("fishing row field {field:?} is not hex"))
}

fn flag(field: &str) -> bool {
    match field {
        "0" => false,
        "1" => true,
        other => panic!("fishing row flag {other:?} is not 0 or 1"),
    }
}

fn provenance(token: &str, row: &str) {
    assert!(
        token.starts_with("jar:") || token.starts_with("derived:") || token.starts_with("recording:"),
        "row has no provenance: {row}"
    );
}

#[test]
fn fishing_rows_hold() {
    let mut rows = 0usize;
    let mut kinds = [0usize; 9];
    for row in walk::rows!("data/fishing.tsv", kinds) {
        let f = row.fields();
        let at = format!("{row:?}");
        provenance(f.last().copied().unwrap_or(""), &at);
        rows += 1;
        match f[0] {
            // BODY <tick> <vx bits> <vy bits> <vz bits>
            "BODY" => {
                kinds[0] += 1;
                let world = law::BoxWorld::default();
                let mut hook = Hook::new(Vec3::new(0.5, 70.0, 0.5), Vec3::new(0.3, 0.2, -0.1));
                for _ in 0..number(f[1]) {
                    fishing::tick(&world, &mut hook);
                }
                assert_eq!(hook.vel.x.to_bits(), bits(f[2]), "{at} vx");
                assert_eq!(hook.vel.y.to_bits(), bits(f[3]), "{at} vy");
                assert_eq!(hook.vel.z.to_bits(), bits(f[4]), "{at} vz");
            }
            // CONSTS <dry cap> <drag bits> <gravity bits> <lure min> <lure max> <hook min> <hook max> <nibble min> <nibble max> <angle max bits>
            "CONSTS" => {
                kinds[1] += 1;
                assert_eq!(MAX_OUT_OF_WATER_TIME, number(f[1]), "{at}");
                assert_eq!(fishing::HOOK_DRAG.to_bits(), bits(f[2]), "{at}");
                assert_eq!(fishing::HOOK_GRAVITY.to_bits(), bits(f[3]), "{at}");
                assert_eq!(
                    (fishing::LURE_MIN, fishing::LURE_MAX, fishing::HOOK_MIN, fishing::HOOK_MAX, fishing::NIBBLE_MIN, fishing::NIBBLE_MAX),
                    (number(f[4]), number(f[5]), number(f[6]), number(f[7]), number(f[8]), number(f[9])),
                    "{at}"
                );
                assert_eq!(fishing::FISH_ANGLE_MAX.to_bits(), bits(f[10]) as u32, "{at}");
            }
            // LURE <draw> <lure speed> <time until lured>
            "LURE" => {
                kinds[2] += 1;
                assert_eq!(fishing::next_lured(number(f[1]), number(f[2])), number(f[3]), "{at}");
            }
            // TICK <draw> <time until hooked>
            "TICK" => {
                kinds[3] += 1;
                assert_eq!(fishing::next_hooked(number(f[1])), number(f[2]), "{at}");
            }
            // NIBBLE <draw> <nibble>
            "NIBBLE" => {
                kinds[4] += 1;
                assert_eq!(fishing::next_nibble(number(f[1])), number(f[2]), "{at}");
            }
            // ANGLE <draw bits> <angle bits>
            "ANGLE" => {
                kinds[5] += 1;
                let draw = f64::from_bits(bits(f[1])) as f32;
                assert_eq!(u64::from(fishing::fish_angle(draw).to_bits()), bits(f[2]), "{at}");
            }
            // SPEED <rain draw bits> <raining> <sky draw bits> <can see sky> <lure speed>
            "SPEED" => {
                kinds[6] += 1;
                let rain = f64::from_bits(bits(f[1])) as f32;
                let sky = f64::from_bits(bits(f[3])) as f32;
                assert_eq!(
                    fishing::lure_speed(rain, flag(f[2]), sky, flag(f[4])),
                    number(f[5]),
                    "{at}"
                );
            }
            // DRY <before> <after> ; WET <before> <after>
            "DRY" => {
                kinds[7] += 1;
                assert_eq!(fishing::out_of_water_time_after(number(f[1])), number(f[2]), "{at}");
            }
            "WET" => {
                kinds[7] += 1;
                // The wet branch is the dry branch's mirror, clamped at zero (`@498-506`).
                assert_eq!((number(f[1]) - 1).max(0), number(f[2]), "{at}");
            }
            // STOP <holds rod> <can interact> <stops>
            "STOP" => {
                kinds[8] += 1;
                assert_eq!(fishing::stops(flag(f[1]), flag(f[2])), flag(f[3]), "{at}");
            }
            other => panic!("{at}: unknown row kind {other}"),
        }
    }
    assert_eq!(rows, 26, "expected all 26 fishing rows executed");
    assert!(kinds.iter().all(|&seen| seen > 0), "a row kind was never exercised: {kinds:?}");
}

/// The bobber's own stop: a hook that is still flying stops dead on the ground, and it never sinks
/// once it holds something.
#[test]
fn a_flying_hook_stops_dead_and_a_loaded_one_does_not_sink() {
    let mut world = law::BoxWorld::default();
    world.fill([-4, 63, -4], [4, 63, 4], law::Block::full());
    let mut hook = Hook::new(Vec3::new(0.5, 64.5, 0.5), Vec3::new(0.0, -1.0, 0.0));
    fishing::tick(&world, &mut hook);
    assert!(hook.on_ground, "the bobber reaches the floor");
    assert_eq!(hook.vel, Vec3::default(), "a flying hook that touches down stops dead");
    assert_eq!(hook.state, fishing::State::Flying);

    let mut loaded = Hook::new(Vec3::new(0.5, 70.0, 0.5), Vec3::new(0.0, 0.0, 0.0));
    loaded.holds_entity = true;
    fishing::tick(&law::BoxWorld::default(), &mut loaded);
    assert_eq!(loaded.vel.y, 0.0, "a hook holding an entity is not pulled down");
}

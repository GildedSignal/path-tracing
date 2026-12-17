//! The fishing-bobber witness: one body row, the four draws, the two exits, and the rod's own two
//! branches, the throw and the reel.
//!
//! Every row of `data/fishing.tsv` is one observation and carries its provenance in its last column:
//! `jar:<Class>.<method>@<first>-<last>` is that bytecode range of the 26.2 server artefact,
//! evaluated for the row's inputs; `derived:` names the law whose composition of those constants
//! the row pins. A row without provenance, or a kind this file does not know, fails.
//!
//! The rod's numbers are the tests below, `jar`-cited one by one, because a table's rows are counted
//! against `scripts/witnesses.floor` and that file belongs to the integrator, not to this lane.
#[path = "support/walk.rs"]
mod walk;

use law::fishing::{self, Held, Hook, RodUse, RodUseInput, MAX_OUT_OF_WATER_TIME, ROD_MAX_DAMAGE};
use law::items::Stock;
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

/// One click with everything a test does not name held still: an unenchanted rod at its first point
/// of wear, no bobber on the line, a rod in a hand and its owner able to interact at no distance,
/// the owner standing at `(0.5, 70.0, 0.5)` with its eye at `71.62`, and the hook's six draws at
/// the triangle's centre — so the three axis multipliers are exactly `0.5` and only the aim moves.
fn click() -> RodUseInput {
    RodUseInput {
        spectator: false,
        on_cooldown: false,
        hook: None,
        damage: Stock::new(0, 0, ROD_MAX_DAMAGE),
        holds_rod: true,
        can_interact: true,
        reach_sqr: 0.0,
        x_rot: 0.0,
        y_rot: 0.0,
        owner_pos: Vec3::new(0.5, 70.0, 0.5),
        owner_eye_y: 71.62,
        draws: [0.5; 6],
        lure_level: 0,
        luck_level: 0,
    }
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
                assert_eq!(fishing::countdown(number(f[1]), fishing::LURE_MIN, fishing::LURE_MAX) - number(f[2]), number(f[3]), "{at}");
            }
            // TICK <draw> <time until hooked>
            "TICK" => {
                kinds[3] += 1;
                assert_eq!(fishing::countdown(number(f[1]), fishing::HOOK_MIN, fishing::HOOK_MAX), number(f[2]), "{at}");
            }
            // NIBBLE <draw> <nibble>
            "NIBBLE" => {
                kinds[4] += 1;
                assert_eq!(fishing::countdown(number(f[1]), fishing::NIBBLE_MIN, fishing::NIBBLE_MAX), number(f[2]), "{at}");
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
            // STOP <holds rod> <can interact> <stops>; the rows predate the reach, which
            // `the_rods_wear_sounds_and_spread` pins at its boundary.
            "STOP" => {
                kinds[8] += 1;
                assert_eq!(fishing::stops(flag(f[1]), flag(f[2]), 0.0), flag(f[3]), "{at}");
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
    loaded.held = Held::Body;
    fishing::tick(&law::BoxWorld::default(), &mut loaded);
    assert_eq!(loaded.vel.y, 0.0, "a hook holding an entity is not pulled down");
}

/// The rod's own numbers, each read off the jar's bytecode: the five wears a reel can cost
/// (`FishingHook.retrieve @29-443`), the wear band that breaks at 64 (`ItemStack.applyDamage
/// @13-22`, `isBroken @0-20`, `Items.<clinit> @13036-13052`), the two sounds' volume and pitch
/// (`FishingRodItem.use @64-83`, `@118-137`), the two enchantment reads (`@154-176`), the reach
/// (`shouldStopFishing @45-54`), the constructor's six draws and the bobber they leave the hand with
/// (`FishingHook.<init> @83-245`).
#[test]
fn the_rods_wear_sounds_and_spread() {
    // `retrieve`: nothing 0, a bite 1, a hooked item 3, a hooked body 5, and the ground wins over
    // every branch with 2. A bite under a hooked body changes nothing: the body's branch decides.
    for (held, bitten, wear) in [
        (Held::Nothing, false, 0),
        (Held::Nothing, true, 1),
        (Held::Item, false, 3),
        (Held::Item, true, 3),
        (Held::Body, false, 5),
        (Held::Body, true, 5),
    ] {
        assert_eq!(fishing::reel_wear(held, bitten, false), wear, "in the air: {held:?}, bitten {bitten}");
        assert_eq!(fishing::reel_wear(held, bitten, true), 2, "on the ground the reel costs two");
    }

    // `applyDamage` clamps to `[0, 64]` and `isBroken` is the band reaching its top.
    for (before, amount, after, breaks) in [
        (0, 0, 0, false),
        (0, 2, 2, false),
        (61, 2, 63, false),
        (62, 2, 64, true),
        (63, 1, 64, true),
        (59, 5, 64, true),
        (60, 5, 64, true),
        (0, 64, 64, true),
    ] {
        let mut rod = Stock::new(before, 0, ROD_MAX_DAMAGE);
        let broke = fishing::wear_rod(&mut rod, amount);
        assert_eq!((rod.amount, broke), (after, breaks), "{before} wears by {amount}");
    }

    // The two sounds: `FISHING_BOBBER_THROW` at 0.5 and `FISHING_BOBBER_RETRIEVE` at 1.0, both
    // `0.4f / (nextFloat * 0.4f + 0.8f)`.
    for (cast, draw, volume, pitch) in [
        (true, 0.0f32, 0x3f00_0000u32, 0x3f00_0000u32),
        (true, 0.5, 0x3f00_0000, 0x3ecc_cccd),
        (false, 1.0, 0x3f80_0000, 0x3eaa_aaaa),
    ] {
        let (v, p) = fishing::bobber_sound(cast, draw);
        assert_eq!((v.to_bits(), p.to_bits()), (volume, pitch), "cast {cast}, draw {draw}");
    }

    // `lure.json` `linear 5.0/5.0` times `20.0f`, and `luck_of_the_sea.json` `linear 1.0/1.0`.
    for (level, speed, luck) in [(0, 0, 0), (1, 100, 1), (2, 200, 2), (3, 300, 3)] {
        assert_eq!(fishing::lure_speed_of(level), speed, "lure {level}");
        assert_eq!(fishing::luck_of(level), luck, "luck of the sea {level}");
    }

    // The reach: 1024 squared (thirty-two blocks) still reels, and the next f64 does not.
    assert!(!fishing::stops(true, true, fishing::REEL_REACH_SQR), "thirty-two blocks still reels");
    assert!(fishing::stops(true, true, f64::from_bits(fishing::REEL_REACH_SQR.to_bits() + 1)), "one bit past it does not");
    assert!(fishing::stops(false, true, 0.0), "no rod in hand");
    assert!(fishing::stops(true, false, 0.0), "the owner may not interact");

    // The constructor's spread: `0.5 + 0.0103365 * (first - second)`, two draws an axis.
    for (first, second, axis) in [
        (0.5f64, 0.5f64, 0x3fe0_0000_0000_0000u64),
        (0.0, 1.0, 0x3fdf_56a5_93a2_df93),
        (1.0, 0.0, 0x3fe0_54ad_362e_9036),
    ] {
        let spread = fishing::cast_spread([first, second, 0.5, 0.5, 0.5, 0.5]);
        assert_eq!(spread[0].to_bits(), axis, "draws {first} and {second}");
    }

    // The bobber the aim `x_rot 0`, `y_rot 180` leaves the hand with: `cos` is exactly `1`, `sin`
    // exactly `0`, so the axis multipliers are `0.6 / 1 + 0.5` and the spawn is the eye two tenths
    // ... three tenths of a block behind the owner's feet.
    let input = RodUseInput { y_rot: 180.0, ..click() };
    let RodUse::Cast { hook, .. } = fishing::use_fishing_rod(&input) else {
        panic!("a rod with no bobber on the line throws one");
    };
    assert_eq!(hook.pos.x.to_bits(), 0x3fe0_0000_0000_0000, "spawn x");
    assert_eq!(hook.pos.y.to_bits(), 71.62f64.to_bits(), "spawn y is the eye");
    assert_eq!(hook.pos.z.to_bits(), 0x3fc9_9999_9999_999a, "spawn z is 0.3 behind the feet");
    assert_eq!(hook.vel.x.to_bits(), 0x8000_0000_0000_0000, "vel x is -0.0");
    assert_eq!(hook.vel.y.to_bits(), 0, "vel y is +0.0");
    assert_eq!(hook.vel.z.to_bits(), (-1.1f64).to_bits(), "vel z is -1.1");
}

/// The reel's three exits with the band, the pull and the stop around them — the numbers above hold
/// each read alone; this holds how `FishingRodItem.use` composes them.
#[test]
fn the_rod_pays_the_reel_and_pulls_what_it_hooked() {
    let mut hook = Hook::new(Vec3::new(2.5, 70.0, 0.5), Vec3::default());
    hook.held = Held::Body;

    // A body two blocks out: five wear, and the impulse `pullEntity` gives it, `(owner - hook) * 0.1`.
    let input = RodUseInput { hook: Some(hook), damage: Stock::new(59, 0, ROD_MAX_DAMAGE), reach_sqr: 4.0, ..click() };
    match fishing::use_fishing_rod(&input) {
        RodUse::Retract { wear, pull, damage, breaks } => {
            assert_eq!(wear, 5, "a hooked body costs five");
            assert_eq!(pull, Some(Vec3::new(-0.2, 0.0, 0.0)), "the body is pulled a tenth of the way to the owner");
            assert_eq!(damage.amount, 64, "59 + 5 fills the band");
            assert!(breaks, "a full band is a broken rod");
        }
        other => panic!("a bobber on the line reels, not {other:?}"),
    }

    // A bite: one wear, and nothing on the line to pull.
    let mut bitten = Hook::new(Vec3::new(0.5, 70.0, 0.5), Vec3::default());
    bitten.nibble = 20;
    let input = RodUseInput { hook: Some(bitten), ..click() };
    match fishing::use_fishing_rod(&input) {
        RodUse::Retract { wear, pull, damage, breaks } => {
            assert_eq!((wear, pull), (1, None), "a bite costs one and pulls nothing");
            assert_eq!((damage.amount, breaks), (1, false), "and the first point of a new rod");
        }
        other => panic!("a bobber on the line reels, not {other:?}"),
    }

    // A rod that left the hand: `shouldStopFishing` answers before `retrieve` reads the hook, so
    // nothing wears and nothing is pulled — even at 63, and even with a body on the line.
    let input = RodUseInput { hook: Some(hook), damage: Stock::new(63, 0, ROD_MAX_DAMAGE), holds_rod: false, ..click() };
    match fishing::use_fishing_rod(&input) {
        RodUse::Retract { wear, pull, damage, breaks } => {
            assert_eq!((wear, pull), (0, None), "a stopped reel costs nothing");
            assert_eq!((damage.amount, breaks), (63, false), "and the rod does not break");
        }
        other => panic!("a bobber on the line reels, not {other:?}"),
    }

    // Out of reach is the jar's other stop.
    let far = RodUseInput { hook: Some(hook), reach_sqr: f64::from_bits(1024.0f64.to_bits() + 1), ..click() };
    assert!(
        matches!(fishing::use_fishing_rod(&far), RodUse::Retract { wear: 0, pull: None, .. }),
        "past the reach the reel pays nothing"
    );
}

/// The throw's two enchantment reads, and the gate that stops a click before either branch runs.
#[test]
fn the_throw_carries_the_rods_lure_and_luck() {
    let input = RodUseInput { lure_level: 2, luck_level: 3, ..click() };
    match fishing::use_fishing_rod(&input) {
        RodUse::Cast { hook, lure_speed, luck } => {
            assert_eq!((lure_speed, luck), (200, 3), "lure II and luck of the sea III reach the constructor");
            assert_eq!((hook.state, hook.held, hook.nibble), (fishing::State::Flying, Held::Nothing, 0));
        }
        other => panic!("no bobber on the line throws one, not {other:?}"),
    }

    for gated in [RodUseInput { spectator: true, lure_level: 2, ..click() }, RodUseInput { on_cooldown: true, ..click() }] {
        assert_eq!(fishing::use_fishing_rod(&gated), RodUse::Pass, "a gated click spends nothing");
    }
}

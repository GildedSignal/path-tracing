//! The day's witness: the clock `day.json` draws, and the one number a cell prints from it.
//!
//! The daylight detector is the level's only reading of `EnvironmentAttributes.SUN_ANGLE` and
//! `SKY_LIGHT_LEVEL`, and it reads them on its block entity's twentieth game tick — so one trace of
//! it, at a clock a command pinned, is a row of both tracks at once. [`NATURE`] is nine of those
//! traces, played on `GameTestServer` 26.2.
//!
//! The two halves are witnessed apart, as the jar keeps them apart: the tracks are data
//! (`data/minecraft/timeline/day.json`, sampled by `KeyframeTrackSampler`), and the arithmetic on
//! what they answer is `DaylightDetectorBlock.updateSignalStrength` (`data/daylight.tsv`, played by
//! `sensors_witness.rs`). What is new here is the seam: a clock tick in, one of the detector's
//! levels out, and the twentieth tick that asks.
//!
//! `jar` cites: `26.2 data/minecraft/timeline/day.json` (both tracks, the markers, the period),
//! `26.2 KeyframeTrackSampler.sample 0-127` (the segments, the seam, the eased lerp),
//! `26.2 EasingType$CubicBezier.solveT 0-82` (the solve), `26.2 DaylightDetectorBlock.tickEntity
//! 0-19` and `updateSignalStrength 0-127` (the read and the write).

use law::sensors::daylight as detector;
use law::weather::day;
use law::weather::{Ease, Keyframe, Track};

/// The nine worlds, each `cmd_time.txt` with the command's time as the variable, one scenario per
/// clock, and two detectors so that one trace reads both numbers:
///
/// ```text
/// box -3 -2 -3 8 8 8
/// ticks 46
/// seed 909090909090909091
/// set 0 1 0 minecraft:daylight_detector[inverted=true,power=15]
/// set 2 1 0 minecraft:daylight_detector[inverted=false,power=0]
/// at 0 cmd time set <ticks>
/// ```
///
/// The clock a row states is the tick the block entity read: the command's `<ticks>` plus the `B`
/// line's tick, because `tickEntity` asks `getGameTime() % 20 == 0` and the clock turns with the
/// game clock.
///
/// columns: `clock`, the sky's darkening, the plain detector's level. The inverted detector's own
/// power *is* the darkening — `updateSignalStrength` answers `15 - i` for `inverted`.
///
/// **Provenance:** nature. Every number was read off a `B` line the real 26.2 server printed, never
/// from this port. The rows live here rather than in `tests/data/` because that directory's row
/// count is the witness floor (`scripts/witnesses.floor`), which is the integrator's to move.
const NATURE: [(i64, i32, i32); 9] = [
    (15, 0, 7),
    (3019, 0, 13),
    (6013, 0, 15),
    (9007, 0, 13),
    (12009, 0, 7),
    (13003, 6, 2),
    (15017, 11, 0),
    (18011, 11, 0),
    (21005, 11, 0),
];

/// One row per clock: the darkening the sky's light level makes, and the level the detector holds
/// there. A daylight detector sits under the open sky, so its sky light is `15` and its brightness
/// is the darkening's complement; one that is covered reads `0` whatever the clock says.
#[test]
fn the_day_reads_the_clock_as_nature_did() {
    for (clock, darken, strength) in NATURE {
        let (angle, dark) = (day::sun_angle(clock), day::sky_darken(clock));
        assert_eq!(dark, darken, "clock {clock}: `updateSkyBrightness`");
        assert_eq!(detector::level(15, dark, angle, false), strength as u8, "clock {clock}: under the sky");
        assert_eq!(detector::level(15, dark, angle, true), darken as u8, "clock {clock}: inverted");
        assert_eq!(detector::level(0, dark, angle, false), 0, "clock {clock}: under a ceiling");
    }
}

/// The track generator the jar writes: `KeyframeTrackSampler.sample`. A tick on a keyframe reads
/// that keyframe, the turn's seam joins the last keyframe to the first a period on, and a clock a
/// period ahead is the same tick — the three edges a nine-row table cannot show by itself.
#[test]
fn a_track_reads_its_keyframes_and_closes_its_turn() {
    // The sun's two keyframes share noon: `0` exactly there, easing to `360` by the next noon.
    assert_eq!(day::sun_angle(6000), 0.0, "the segment ending on a keyframe answers its own value");
    assert_eq!(day::sun_angle(6000 + i64::from(*day::PERIOD)), 0.0, "a period on is the same tick");
    assert!(day::sun_angle(6001) < 1.0, "the angle rises from the noon it starts on");
    assert!((179.0..=181.0).contains(&day::sun_angle(18000)), "midnight is the middle of the sweep");
    assert_eq!(day::sun_angle(-1), day::sun_angle(i64::from(*day::PERIOD) - 1), "a clock below zero folds");
    // The ease's two ends are the segment's own values, and the curve between them is monotone: a
    // solve that disagreed would bend the sun's sweep and every level under it.
    assert_eq!(day::SUN_ANGLE.ease.apply(0.0), 0.0);
    assert_eq!(day::SUN_ANGLE.ease.apply(1.0), 1.0);
    let sweep: Vec<f32> = (6000..=18000).step_by(500).map(day::sun_angle).collect();
    assert!(sweep.windows(2).all(|w| w[1] > w[0]), "the sun only climbs from noon to midnight");
    // The sky's light level holds its two plateaus and moves only between them.
    assert_eq!(day::sky_light_level(133), 1.0);
    assert_eq!(day::sky_light_level(11867), 1.0);
    assert_eq!(day::sky_light_level(13670), 0.26666668);
    assert_eq!(day::sky_darken(0), 0);
    assert_eq!(day::sky_darken(13670), 11);
    assert_eq!(day::sky_darken(22330), 11);
    assert_eq!(day::sky_darken(i64::from(*day::PERIOD)), 0, "the turn closes");

    // The generator on a track whose answer is arithmetic rather than the day's data: a ramp up to
    // `100` and the seam back down to `0` a period on, in a turn of `200`.
    const RAMP: Track = Track {
        ease: Ease::Linear,
        keyframes: &[Keyframe { ticks: 0, value: 0.0 }, Keyframe { ticks: 100, value: 10.0 }],
    };
    assert_eq!(RAMP.sample(0, 200), 0.0, "the first keyframe answers itself");
    assert_eq!(RAMP.sample(100, 200), 10.0, "the segment ending on a keyframe answers its `toValue`");
    assert_eq!(RAMP.sample(50, 200), 5.0, "halfway is the lerp's half");
    assert_eq!(RAMP.sample(150, 200), 5.0, "the seam joins the last keyframe to the first a period on");
    assert_eq!(RAMP.sample(250, 200), 5.0, "a period on is the same tick");
    assert_eq!(RAMP.sample(200, 200), RAMP.sample(0, 200), "the turn closes on the first keyframe");
    assert_eq!(RAMP.sample(-1, 200), RAMP.sample(199, 200), "a clock below zero folds into the turn");
    assert!(RAMP.sample(199, 200) < RAMP.sample(150, 200), "and the seam falls back to the first");
}

/// The three readings a day is named by: the noon the sun's track starts on, the night the sky's
/// track darkens into, and the sunrise where the two ramps cross the turn's seam.
#[test]
fn noon_is_bright_and_night_is_the_darkening() {
    // Noon: overhead, `sun_angle = 0`, the sky's light `1.0`, and the detector's top.
    assert_eq!(day::sun_angle(6000), 0.0);
    assert_eq!(day::sky_light_level(6000), 1.0);
    assert_eq!(day::sky_darken(6000), 0);
    assert_eq!(detector::level(15, 0, day::sun_angle(6000), false), 15, "noon: the detector's top");
    // Night: the plateau's `0.26666668` of the sky's light, `11` of darkening, a shut detector.
    assert_eq!(day::sky_light_level(18000), 0.26666668);
    assert_eq!(day::sky_darken(18000), 11);
    assert_eq!(detector::level(15, 11, day::sun_angle(18000), false), 0, "midnight: the sun is under");
    // Sunrise is the seam's ramp: from `11` of darkening at `22,330` to `0` at `133` of the next
    // turn, so every tick of it is at least as bright as the one before and never brighter than day.
    let sunrise: Vec<i32> = (22330..=24133).map(day::sky_darken).collect();
    assert!(sunrise.windows(2).all(|w| w[1] <= w[0]), "the sunrise only brightens");
    assert_eq!((sunrise[0], sunrise[sunrise.len() - 1]), (11, 0), "from the night's darkening to clear");
}

/// The detector's own turn is the twentieth game tick (`tickEntity @0-19`) and no other: the row
/// owes no schedule, so the beat is the world's phase and nothing else moves the cell.
///
/// `oracles/nature/scenarios/judge/cmd_time.txt` is this test's scenario. Nature's `S` line starts
/// the level on game tick `2695`; `at 2 cmd time set night` runs with the game clock on `2,696` and
/// leaves the day's clock on `13,000`; the level's trace holds one row for the twelve ticks —
/// `B 5 0 1 0 minecraft:daylight_detector[inverted=false,power=2]` — and `2,695 + 5 = 2,700` is a
/// twentieth, four ticks after the command, where the clock the detector reads is `13,004`.
#[test]
fn the_detector_reads_the_clock_on_its_twentieth_tick() {
    assert_eq!((2695..2720).find(|game| detector::beats(*game)), Some(2700), "the beat is the game clock's");
    let (mut game, mut offset, mut held) = (2695i64, 0i64, 15u8);
    let mut writes = Vec::new();
    for tick in 0..=12 {
        if tick == 2 {
            offset = 13_000 - game; // `time set night`: the day's clock, not the game's
        }
        if tick > 0 {
            game += 1;
        }
        if !detector::beats(game) {
            continue;
        }
        let clock = game + offset;
        let inverted = false;
        let moved = detector::tick(held, 15, day::sky_darken(clock), day::sun_angle(clock), inverted);
        if let Some((level, flags)) = moved {
            writes.push((game, clock, level, flags));
            held = level;
        }
    }
    assert_eq!(
        writes,
        vec![(2700, 13_004, 2, 3)],
        "one row: `B 5 0 1 0 minecraft:daylight_detector[inverted=false,power=2]`"
    );
}

/// `time set`'s two forms: a number writes the clock outright (`day::forward_to` is not asked), and
/// a marker moves it **forward** to the marker's next turn — a whole day on from the tick it
/// already stands on.
#[test]
fn a_marker_moves_the_clock_forward() {
    assert_eq!(day::marker("night"), Some(13000), "`night` is one of the day's markers");
    assert_eq!(day::marker("dusk"), None, "a marker the day timeline does not have");
    assert_eq!(day::forward_to(2697, 13000), 13000, "forward from 2,697, not back to it");
    let next = 13000 + i64::from(*day::PERIOD);
    assert_eq!(day::forward_to(13000, 13000), next, "a distance of zero is a period");
    assert_eq!(day::forward_to(13005, 13000), next, "already past it: the next turn");
    assert_eq!(day::forward_to(-3, 1000), 1000, "a clock below zero folds into the turn");
}

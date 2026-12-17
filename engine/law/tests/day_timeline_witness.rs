//! The day's witness: the clock the sky reads, and the one cell in the game that prints it.
//!
//! The daylight detector is the level's only reading of `EnvironmentAttributes.SUN_ANGLE` and
//! `SKY_LIGHT_LEVEL`, and it reads them on its block entity's twentieth game tick — so one trace of
//! it, at a clock the command pinned, is a row of both tracks at once. [`NATURE`] is nine of those
//! traces, played by `GameTestServer` 26.2; the tenth is `oracles/nature/scenarios/judge/cmd_time.txt`
//! itself, the scenario this lane was cut for, played in
//! [`the_cmd_time_scenario_is_natures_one_row`].
//!
//! The two halves are witnessed apart, as the jar keeps them apart: the tracks are data
//! (`data/minecraft/timeline/day.json`, sampled by `KeyframeTrackSampler`), and the arithmetic on
//! what they answer is `DaylightDetectorBlock.updateSignalStrength` (`data/daylight.tsv`). What is
//! new here is the seam: a clock tick in, one of the detector's levels out.
//!
//! `jar` cites: `26.2 data/minecraft/timeline/day.json` (both tracks and the clock's period),
//! `26.2 KeyframeTrackSampler.sample 0-127` (segments, the seam, the eased lerp),
//! `26.2 EasingType$CubicBezier.solveT 0-82` (the solve), `26.2 DaylightDetectorBlock.tickEntity
//! 0-19` and `updateSignalStrength 0-127` (the read and the write),
//! `26.2 ServerClockManager.moveToTimeMarker 0-24` with `ClockTimeMarker.resolveTimeToMoveTo`
//! (`time set`).

use law::basis::cell::{BlockId, StateId};
use law::redstone::daylight::update_signal_strength;
use law::sim::SimWorld;
use law::weather::day;
use law::BoxWorld;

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
/// game clock. `cmd_time.txt` itself is the tenth observation: `time set night` at tick 2, the
/// entity's first beat at tick 5, the level 2 — the row the lane was cut for. Its clock is `13,004`
/// and not `13,000 + 3`, because the command runs before its own tick turns (`at` before `step`),
/// and that tick turns the day's clock too.
///
/// columns: `clock`, the sky's darkening, the plain detector's level. The inverted detector's own
/// power *is* the darkening — `updateSignalStrength` answers `15 - i` for `inverted`, so the trace's
/// level is `skyLight - skyDarken` subtracted from 15 twice over.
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
/// is the darkening's complement.
#[test]
fn the_day_reads_the_clock_as_nature_did() {
    for (clock, darken, strength) in NATURE {
        assert_eq!(day::sky_darken(clock), darken, "clock {clock}: `updateSkyBrightness`");
        let brightness = i32::from(15u8) - day::sky_darken(clock);
        assert_eq!(
            update_signal_strength(brightness, day::sun_angle(clock), false),
            strength,
            "clock {clock}: the detector under the open sky"
        );
        assert_eq!(
            update_signal_strength(brightness, day::sun_angle(clock), true),
            darken,
            "clock {clock}: inverted answers `15 - i`, so its level is the darkening"
        );
    }
}

/// The track generator the jar writes: `KeyframeTrackSampler.sample`. A tick on a keyframe reads
/// that keyframe, the turn's seam joins the last keyframe to the first a period on, and a clock a
/// period ahead is the same tick — the three edges a nine-row table cannot show by itself.
#[test]
fn a_track_reads_its_keyframes_and_closes_its_turn() {
    // The sun's two keyframes share noon: `0` exactly there, easing to `360` by the next noon.
    assert_eq!(day::sun_angle(6000), 0.0, "the segment ending on a keyframe answers its own value");
    assert_eq!(day::sun_angle(6000 + i64::from(day::PERIOD)), 0.0, "a period on is the same tick");
    assert!(day::sun_angle(6001) < 1.0, "the angle rises from the noon it starts on");
    assert!(day::sun_angle(18000) > 90.0 && day::sun_angle(18000) < 270.0, "midnight is the middle");
    assert_eq!(day::sun_angle(-1), day::sun_angle(i64::from(day::PERIOD) - 1), "a clock below zero folds");
    // The sky's light level holds its two plateaus and moves only between them.
    assert_eq!(day::sky_darken(0), 0);
    assert_eq!(day::sky_darken(133), 0);
    assert_eq!(day::sky_darken(11867), 0);
    assert_eq!(day::sky_darken(13670), 11);
    assert_eq!(day::sky_darken(22330), 11);
    assert_eq!(day::sky_darken(i64::from(day::PERIOD)), 0, "the turn closes");
}

/// `time set`'s two forms: a number writes the clock outright, and a marker moves it **forward** to
/// the marker's next turn — a whole day on from the tick it already stands on.
#[test]
fn the_command_writes_the_clock_the_jars_way() {
    let base = BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    sim.set_day_time(2697);
    assert!(sim.move_to_time_marker("night"), "`night` is one of the day's markers");
    assert_eq!(sim.day_time(), 13000, "forward from 2697, not back to it");
    assert!(sim.move_to_time_marker("night"), "already there: the next night");
    assert_eq!(sim.day_time(), 13000 + i64::from(day::PERIOD), "a distance of zero is a period");
    assert!(!sim.move_to_time_marker("dusk"), "a marker the day timeline does not have");
    sim.set_day_time(6000);
    assert_eq!(sim.day_time(), 6000, "a number is written, not moved to");
    // A fresh level starts both clocks on the same tick, so a scenario that never moves the day's
    // reads the game clock — which is what makes the detector right without any command at all.
    let mut fresh = SimWorld::new(&base);
    fresh.game_time = 2695;
    assert_eq!(fresh.day_time(), 2695, "no command: the day is the game's own tick");
}

/// The world's half: a placed detector is claimed by the block-entity phase, and its level is
/// written on the game clock's twentieth tick and on no other — `tickEntity`'s `% 20`, not a
/// schedule. `cmd_time.txt` is this test's scenario: the clock stands on `13,000` and the detector
/// falls from `15` to the `2` nature printed.
#[test]
fn the_detector_reads_the_clock_on_the_twentieth_tick() {
    let base = BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    let stone = BlockId::of("stone").default_state();
    let detector = BlockId::of("daylight_detector").default_state().with("power", "15");
    sim.set_cell_raw([0, -1, 0], stone);
    sim.set_cell_raw([0, 0, 0], detector);
    // The clock the entity will read on its beat: `time set` left it on 13,000 twenty ticks back.
    sim.set_day_time(13_000 - 20);
    let mut levels = Vec::new();
    for _ in 0..20 {
        sim.step_tick();
        levels.push(sim.cell([0, 0, 0]).get("power").map(str::to_owned));
    }
    assert!(levels[..19].iter().all(|level| level.as_deref() == Some("15")), "no other tick writes");
    assert_eq!(levels[19].as_deref(), Some("2"), "the twentieth tick is the entity's");
    // The sky's light is the cell's, not the world's: a detector under a ceiling reads `skyLight 0`,
    // and `updateSignalStrength(0, any angle, false)` answers `0`.
    sim.set_cell_raw([2, 1, 0], stone);
    sim.set_cell_raw([2, 0, 0], detector);
    for _ in 0..20 {
        sim.step_tick();
    }
    assert_eq!(sim.cell([2, 0, 0]).get("power"), Some("0"), "covered: no sky to read");
    assert_eq!(sim.cell([2, 0, 0]).block(), BlockId::of("daylight_detector"), "still a detector");
    assert_eq!(sim.cell([0, 0, 0]).get("power"), Some("2"), "the open one is undisturbed");
    // A detector that is taken away leaves the phase's list: nothing ticks the cell it became.
    sim.set_cell_raw([0, 0, 0], StateId::AIR);
    assert!(!sim.daylight_detector_positions.contains(&[0, 0, 0]));
}

/// `oracles/nature/scenarios/judge/cmd_time.txt` as the judge plays it: nature's `S` line starts the
/// level's game clock on `2695`, the floor is the scenario's `fill 0 0 0 15 0 15 minecraft:stone`,
/// one detector stands at `(0,1,0)` holding `power=15`, and `at 2 cmd time set night` is its command.
/// Nature's trace holds one row for the twelve ticks —
/// `B 5 0 1 0 minecraft:daylight_detector[inverted=false,power=2]` — and it is the beat of the
/// **game** clock: `2695 + 5 = 2,700`, a twentieth, four ticks after the command ran with the game
/// clock on `2,696` and left the day's clock on `13,000`. The command's own tick is not the beat,
/// and the beat is not where the command moved: `13,004` is the clock the detector reads.
///
/// This is the law's whole half of the scenario: one clock in, one cell out. The judge's `time` arm
/// validates the command and writes no clock, so the verdict still parts on the number
/// (`nature=power=2 law=power=13`) until the judge plays it as [`SimWorld::move_to_time_marker`];
/// the row asserted below is what that one line buys.
///
/// The day's clock is not in nature's trace and `Nature.java` never writes it back: the pooled level
/// carries it from one scenario to the next, so only a scenario that moves it, as this one does on
/// tick 2, reads a clock the game repeats. The law's level is fresh, and its day starts on the game
/// clock.
#[test]
fn the_cmd_time_scenario_is_natures_one_row() {
    let base = BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    sim.game_time = 2695; // nature's `S cmd_time.txt 2695 8192 0`: the level's clock at tick 0
    let stone = BlockId::of("stone").default_state();
    let detector = BlockId::of("daylight_detector").default_state().with("power", "15");
    for x in 0..=15 {
        for z in 0..=15 {
            sim.set_cell_raw([x, 0, z], stone);
        }
    }
    sim.set_cell_raw([0, 1, 0], detector);
    // A row prints where the cell *moved*, so each tick is compared against the one before it.
    let (mut seen, mut writes) = (detector, Vec::new());
    for t in 0..=12 {
        if t == 2 {
            assert!(sim.move_to_time_marker("night"), "`night` is one of the day's markers");
            assert_eq!(sim.day_time(), 13_000, "the command writes the day's clock, not the game's");
        }
        if t > 0 {
            sim.step_tick();
        }
        let cell = sim.cell([0, 1, 0]);
        if cell != seen {
            writes.push((t, sim.day_time(), cell.get("power").map(str::to_owned)));
            seen = cell;
        }
    }
    assert_eq!(
        writes,
        vec![(5, 13_004, Some("2".to_owned()))],
        "one row and no other: `B 5 0 1 0 minecraft:daylight_detector[inverted=false,power=2]`"
    );
}

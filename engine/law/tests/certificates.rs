//! The crossings, not the polls.
//!
//! Every row here is read from `tests/data/items_rest.tsv` and states an OBSERVABLE: the absolute
//! ticks at which one kind of crossing happens for an item at rest, and the offsets at which an
//! effect's period fires. The rows were written against the per-tick code, so they pin the law
//! independently of how it is computed — which is what lets the same rows be re-run after the
//! polls become a schedule.

use law::effects;
use law::items::{self, Fluid, ItemBody, Rest};
use law::Vec3;
use std::fs;

struct Row {
    section: String,
    fields: Vec<String>,
}

fn rows() -> Vec<Row> {
    let text = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/items_rest.tsv"))
        .expect("tests/data/items_rest.tsv");
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty())
        .map(|line| {
            let mut fields: Vec<String> = line.split('\t').map(str::to_string).collect();
            let section = fields.remove(0);
            Row { section, fields }
        })
        .collect()
}

fn parse_ticks(field: &str) -> Vec<i32> {
    if field == "-" {
        return Vec::new();
    }
    field.split(',').map(|t| t.parse().expect("tick")).collect()
}

fn parse_opt(field: &str) -> Option<i32> {
    if field == "-" { None } else { Some(field.parse().expect("number")) }
}

/// One crossing kind as the law produces it: run the item's ticks and record the tick numbers
/// on which that kind reported.
///
/// `gait` and `merge` are periodic and list every crossing in the window. `pickup` and `despawn`
/// are events and list only the first: today `despawn` re-reports on every tick once the age is
/// past the lifetime, because a dead item is still being ticked here — an event happens once.
fn observe_rest(kind: &str, id: i32, now: i32, pickup_delay: i32, age: i32, window: i32) -> Vec<i32> {
    let mut body = ItemBody {
        position: Vec3::new(0.5, 64.0, 0.5),
        velocity: Vec3::new(0.0, 0.0, 0.0),
        id,
        on_ground: true,
        rest: Rest::at_rest(now, id, pickup_delay, age),
    };
    let mut seen = Vec::new();
    for step in 1..=window {
        let events = items::tick(&mut body, now + step, Fluid::None, Some(64.0), 0.6, 0.0);
        let hit = match kind {
            "gait" => events.moved,
            "merge" => events.try_merge,
            "despawn" => events.despawn,
            "pickup" => events.pickup_opened,
            other => panic!("unknown crossing kind {other}"),
        };
        if hit {
            seen.push(now + step);
            if kind == "despawn" || kind == "pickup" {
                break;
            }
        }
    }
    seen
}

/// The item's four crossings, as ticks. The gait and the pickup gate have no output of their own,
/// so a rest entry state that is not truly at rest shows up here as extra merge ticks.
#[test]
fn an_at_rest_item_crosses_on_the_ticks_the_table_names() {
    let mut seen_rows = 0;
    for row in rows() {
        if row.section != "rest" { continue }
        let [kind, id, now, pickup_delay, age, interval, window, ticks] = &row.fields[..] else {
            panic!("rest row needs 8 fields: {:?}", row.fields)
        };
        let kind = kind.as_str();
        let (id, now, pickup_delay, age, interval, window) = (
            id.parse().expect("id"),
            now.parse().expect("now"),
            pickup_delay.parse().expect("pickup_delay"),
            age.parse().expect("age"),
            interval.parse().expect("interval"),
            window.parse().expect("window"),
        );
        let want = parse_ticks(ticks);
        let got = observe_rest(kind, id, now, pickup_delay, age, window);
        assert_eq!(got, want, "rest {kind} id={id} now={now} delay={pickup_delay} age={age}");

        // The schedule and the per-tick law must name the same ticks, so the row pins BOTH at
        // once and a later change to either side alone fails here.
        let rest = Rest::at_rest(now, id, pickup_delay, age);
        let mut from_schedule = Vec::new();
        for step in 1..=window {
            let at = now + step;
            let hit = match kind {
                "gait" => rest.is_gait(at),
                "merge" => rest.is_merge(at),
                "despawn" => rest.is_despawn(at),
                "pickup" => rest.is_pickup(at),
                other => panic!("unknown crossing kind {other}"),
            };
            if hit {
                from_schedule.push(at);
                if kind == "despawn" || kind == "pickup" {
                    break;
                }
            }
        }
        assert_eq!(
            from_schedule, want,
            "rest {kind} schedule id={id} now={now} delay={pickup_delay} age={age}",
        );
        // The merge cadence is the item's own interval, and at rest it is the resting one.
        if kind == "merge" {
            for pair in got.windows(2) {
                assert_eq!(pair[1] - pair[0], interval, "merge spacing is the row's interval");
            }
            if let Some(first) = got.first() {
                assert_eq!(first % interval, 0, "merge lands on a multiple of the interval");
            }
        }
        seen_rows += 1;
    }
    assert_eq!(seen_rows, 12, "rest rows read");
}

/// The fires of one period row, as offsets from `now`: the countdown asks the period row each
/// tick, exactly as `MobEffectInstance.tickServer` does, and stops when the duration is spent.
fn observe_fires(duration: i32, amplifier: i32, base: i32) -> Vec<i32> {
    assert_ne!(duration, -1, "an infinite duration reads the tick count, not a countdown");
    let mut offsets = Vec::new();
    let mut left = duration;
    let mut offset = 0;
    while left >= 1 {
        if effects::period_fires(left, amplifier, base) {
            offsets.push(offset);
        }
        left -= 1;
        offset += 1;
    }
    offsets
}

#[test]
fn an_effect_period_fires_on_its_schedule_to_the_end() {
    let mut fired = 0;
    let mut periods = 0;
    for row in rows() {
        match row.section.as_str() {
            "fires" => {
                let [duration, amplifier, base, offsets] = &row.fields[..] else {
                    panic!("fires row needs 4 fields")
                };
                let (duration, amplifier, base) = (
                    duration.parse().expect("duration"),
                    amplifier.parse().expect("amplifier"),
                    base.parse().expect("base"),
                );
                assert_eq!(
                    observe_fires(duration, amplifier, base),
                    parse_ticks(offsets),
                    "fires duration={duration} amp={amplifier} base={base}",
                );
                // The certificate must expand to exactly the fires the countdown observes.
                if duration > 0 {
                    let period = effects::Period::of(duration, amplifier, base).expect("finite duration has a schedule");
                    let expanded: Vec<i32> = period.offsets().collect();
                    assert_eq!(expanded, parse_ticks(offsets), "fires certificate duration={duration} amp={amplifier} base={base}");
                }
                fired += 1;
            }
            "period" => {
                let [duration, amplifier, base, first_in, every, ends_in] = &row.fields[..] else {
                    panic!("period row needs 6 fields")
                };
                let (duration, amplifier, base) = (
                    duration.parse().expect("duration"),
                    amplifier.parse().expect("amplifier"),
                    base.parse().expect("base"),
                );
                // The schedule is read off the same countdown, so the two sections must agree.
                let offsets = if duration == -1 { Vec::new() } else { observe_fires(duration, amplifier, base) };
                let want_first = parse_opt(first_in);
                let want_every = parse_opt(every);
                let want_end = parse_opt(ends_in);
                assert_eq!(offsets.first().copied(), want_first, "period first_in duration={duration} amp={amplifier}");
                let spacing = match offsets.len() {
                    0 | 1 => None,
                    _ => {
                        let step = offsets[1] - offsets[0];
                        assert!(offsets.windows(2).all(|w| w[1] - w[0] == step), "period spacing is not uniform: {offsets:?}");
                        Some(step)
                    }
                };
                assert_eq!(spacing, want_every, "period every duration={duration} amp={amplifier}");
                let end = if duration == -1 { None } else { Some(duration) };
                assert_eq!(end, want_end, "period ends_in duration={duration}");
                // A fire must land strictly before the end, or the effect never fires at all.
                if let (Some(first), Some(end)) = (want_first, want_end) {
                    assert!(first < end, "period first_in {first} cannot reach the end {end}");
                }
                periods += 1;
            }
            _ => {}
        }
    }
    assert_eq!(fired, 3, "fires rows read");
    assert_eq!(periods, 7, "period rows read");
}

/// `player.rs` names the wither period at base 40 through `period_fires`; the row that drives it
/// is the same schedule, so the two entry points cannot drift.
#[test]
fn the_within_effect_period_is_the_same_schedule_as_the_effects_row() {
    for duration in [40, 80, 120, 39, 41] {
        for amplifier in [0, 1, 2] {
            assert_eq!(
                law::player::wither_should_apply_effect_tick(duration, amplifier),
                effects::period_fires(duration, amplifier, law::player::WITHER_DAMAGE_BASE_INTERVAL),
                "duration={duration} amp={amplifier}",
            );
        }
    }
}

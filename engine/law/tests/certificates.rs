//! The crossings, not the polls.
//!
//! Every row here is read from `tests/data/items_rest.tsv` and states an OBSERVABLE: the absolute
//! ticks at which one kind of crossing happens for an item at rest, and the offsets at which an
//! effect's period fires. The rows were written against the per-tick code, so they pin the law
//! independently of how it is computed — which is what lets the same rows be re-run after the
//! polls become a schedule.
#[path = "support/walk.rs"]
mod walk;


use law::effects;
use law::items::{self, Fluid, ItemBody, Rest};
use law::Vec3;
use std::fs;

struct Row {
    section: String,
    fields: Vec<String>,
}

/// The scene's ground: a full cube in every cell under `y`, air above it.
struct Ground(f64);
impl law::items::Contacts for Ground {
    fn swept(&self, bounds: law::Aabb, wanted: Vec3) -> Vec3 {
        let lowest = self.0 - bounds.min.y;
        if wanted.y < lowest { Vec3::new(wanted.x, lowest, wanted.z) } else { wanted }
    }
    fn walled(&self, bounds: law::Aabb) -> bool { bounds.min.y < self.0 }
    fn free(&self, pos: law::BlockPos) -> bool { (pos[1] as f64) >= self.0 }
}

fn rows() -> Vec<Row> {
    let text = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/items_rest.tsv"))
        .expect("tests/data/items_rest.tsv");
    walk::Table::kinds("data/items_rest.tsv", &text)
        .into_iter()
        .map(|row| Row {
            section: row.kind().to_string(),
            fields: row.fields()[1..].iter().map(|field| field.to_string()).collect(),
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
    let mut rng = law::math::JavaRandom::new(0x262);
    let mut seen = Vec::new();
    for step in 1..=window {
        let events = items::tick(&mut body, now + step, Fluid::None, 0.6, 0.0, &Ground(64.0), &mut rng);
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

// ---------------------------------------------------------------------------
// The wheel: my rows expressed as entries, judged by neighbour's measure.
// ---------------------------------------------------------------------------

use law::certificate::{Certificate, Class, Dep, Deps, Edit, Form, Generator, Wheel};
use law::effects::{PeriodCause, PeriodFacts};
use law::items::{rest_entries, RestCause, RestFacts};

/// Every row of the table, placed on one wheel. The two acceptance properties are read off it:
/// an undisturbed world owes zero wake-ups, and one player edit wakes exactly what names that cell.
#[test]
fn my_rows_entries_owe_zero_wake_ups_until_a_player_edits_a_named_cell() {
    let mut wheel: Wheel<RestCause, RestFacts> = Wheel::new();
    let mut support_of: Vec<(usize, [i32; 3])> = Vec::new();
    let mut placed = 0;
    let mut horizon = 0u64;

    for (index, row) in rows().into_iter().enumerate() {
        if row.section != "rest" { continue }
        let [kind, id, now, pickup_delay, age, _interval, window, _ticks] = &row.fields[..] else {
            panic!("rest row needs 8 fields")
        };
        let _ = kind;
        let support = [index as i32, 64, 7];
        let facts = RestFacts {
            now: now.parse().expect("now"),
            id: id.parse().expect("id"),
            pickup_delay: pickup_delay.parse().expect("pickup_delay"),
            age: age.parse().expect("age"),
            support,
            row: index as u16 + 1,
            // The horizon is the lifetime measured from the rest entry, which is where it ends.
            horizon: (now.parse::<i32>().expect("now") + items::LIFETIME) as u64,
        };
        horizon = horizon.max(facts.horizon);
        support_of.push((index, support));
        for entry in rest_entries(&facts) {
            wheel.place(entry);
            placed += 1;
        }
    }
    assert_eq!(support_of.len(), 12, "one item per rest row");
    assert_eq!(placed, 48, "four entries per at-rest item: gait, merge, pickup, despawn");

    // The effect rows are entries too, and their dependency set is empty: no player edit can reach
    // an effect's phase, which is its own state.
    let mut effect_entries: Wheel<PeriodCause, PeriodFacts> = Wheel::new();
    let mut effects_placed = 0;
    for (index, row) in rows().into_iter().enumerate() {
        let (duration, amplifier, base) = match row.section.as_str() {
            "period" => (row.fields[0].clone(), row.fields[1].clone(), row.fields[2].clone()),
            "fires" => (row.fields[0].clone(), row.fields[1].clone(), row.fields[2].clone()),
            _ => continue,
        };
        let facts = PeriodFacts {
            duration: duration.parse().expect("duration"),
            amplifier: amplifier.parse().expect("amplifier"),
            base: base.parse().expect("base"),
            row: index as u16 + 1,
        };
        let entry = law::effects::period_certificate(&facts);
        assert!(matches!(entry.class(), Class::Gait | Class::Sensor));
        effect_entries.place(entry);
        effects_placed += 1;
    }
    assert_eq!(effects_placed, 10, "7 period rows and 3 fires rows, all on the wheel");

    // Undisturbed: run past every horizon in the table. Nothing arrives, so nothing wakes.
    let mut due_since = 0usize;
    for now in 0..=horizon {
        due_since += wheel.due(now).len();
    }
    assert_eq!(wheel.wakes(), 0, "an undisturbed world owes zero wake-ups");
    assert!(due_since > 0, "the gaits and crossings do come due on their own ticks");
    assert_eq!(wheel.due(horizon + 1).len(), 0, "and after the horizon, silence");

    // The effect wheel, undisturbed, likewise owes nothing.
    for now in 0..=600u64 {
        effect_entries.due(now);
    }
    assert_eq!(effect_entries.wakes(), 0, "an undisturbed effect owes zero wake-ups");

    // One player edit at a cell the first item names wakes exactly that item's entries.
    let (_, cell) = support_of[0];
    let woken = wheel.wake(Edit::Player(cell));
    assert_eq!(woken.len(), 4, "the four entries that name that cell, and no others");
    for handle in &woken {
        let entry = wheel.entry(*handle).expect("a placed entry");
        assert!(entry.deps().hit(Edit::Player(cell)), "every woken entry names the cell");
        assert_eq!(entry.seat().evidence.table, law::certificate::Table::ItemsRest);
    }
    // A cell no entry names wakes nothing, and costs no wake-up.
    assert!(wheel.wake(Edit::Player([99, 64, 99])).is_empty(), "an unnamed cell wakes nothing");
    // The effect wheel is untouched by a player edit: its deps are empty by construction.
    assert!(effect_entries.wake(Edit::Player(cell)).is_empty(), "a player cannot edit an effect's phase");
}

/// The literal reading too: one entry, one cell, one edit, exactly one wake-up.
#[test]
fn one_entry_one_cell_one_edit_wakes_exactly_one() {
    let mut wheel: Wheel<RestCause, RestFacts> = Wheel::new();
    let support = [3, 64, -2];
    let facts = RestFacts {
        now: 0, id: 0, pickup_delay: 40, age: 0, support, row: 1, horizon: items::LIFETIME as u64,
    };
    let entries = rest_entries(&facts);
    for entry in entries {
        assert!(matches!(entry.form(), Form::Gait { .. } | Form::Crossings(_)));
        wheel.place(entry);
    }
    for now in 0..=items::LIFETIME as u64 {
        wheel.due(now);
    }
    assert_eq!(wheel.wakes(), 0, "undisturbed, nothing wakes");
    let woken = wheel.wake(Edit::Player(support));
    assert_eq!(woken.len(), 4, "the edit reaches the four entries of this one item");
    assert_eq!(wheel.wakes(), 4, "and the wheel counted exactly those");
    assert!(Deps::of(&[Dep::Cell(support)]).hit(Edit::Player(support)));
    let _: Option<&Certificate<RestCause, RestFacts>> = wheel.entry(0);
    let _ = Generator::Gait;
}

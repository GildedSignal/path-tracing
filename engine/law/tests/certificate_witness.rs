//! `certificate` witnesses: the daylight sensor's crossings, pinned row by row, and the wheel's
//! wake-up count on an undisturbed world.
//!
//! Every row of `tests/data/certificate.tsv` is judged twice, and the two must agree:
//!
//! 1. the **certificate** computes the crossings forward — bisecting the law's own
//!    `redstone::daylight::update_signal_strength` inside the two intervals over which it is
//!    monotone, `changes × log2(horizon)` evaluations;
//! 2. the **scan** reads every tick of the horizon, `horizon` evaluations, and records the ticks
//!    at which the value differs from the previous one.
//!
//! The scan is the authority. Columns, in order:
//!
//! ```text
//! sky  inverted  start_deg  step_deg  from  horizon  horizon_eff  current  crossings  label
//! ```
//!
//! `crossings` is `tick:signal` pairs, ascending, comma-separated, or `-` for none — the
//! certificate that finds nothing. `label` is prose for the reader and is not otherwise used.
#[path = "support/walk.rs"]
mod walk;


use law::certificate::{
    daylight, Certificate, Class, Crossing, Dep, Deps, Edit, Evidence, Generator, Local, Phase,
    Seat, Table, Wheel,
};
use law::ticks::{LevelTicks, SubTickCounter, TickPriority};

/// The entry every row is placed as: the sensor column, normal priority, one id, the daylight
/// generator as owner, the certificate table as evidence, the law's own root clock.
const SEAT: Seat = Seat {
    class: Class::Sensor,
    priority: TickPriority::Normal,
    id: 0,
    owner: Generator::Daylight,
    evidence: Evidence { table: Table::Certificate, row: 1 },
    local: Local::ROOT,
};

/// The same seat, but naming the row that judged it: an entry with no evidence is a defect, and
/// [`Table::Unwitnessed`] exists so that it can be found rather than hidden.
fn row_seat(row: u16) -> Seat {
    Seat { evidence: Evidence { table: Table::Certificate, row }, ..SEAT }
}

fn rows() -> Vec<&'static str> {
    walk::rows!("data/certificate.tsv").rows().iter().map(|row| row.written()).collect()
}

struct Row {
    facts: daylight::Facts,
    horizon_eff: u64,
    current: i32,
    crossings: Vec<Crossing<i32>>,
}

fn parse(index: u16, line: &str) -> Row {
    let f: Vec<&str> = line.split('\t').collect();
    assert_eq!(f.len(), 10, "certificate.tsv: ten columns, got {}", f.len());
    let facts = daylight::Facts {
        seat: row_seat(index),
        pos: [2, 64, 5],
        sky_brightness: f[0].parse().expect("sky"),
        inverted: f[1] == "1",
        phase: Phase {
            start_deg: f[2].parse().expect("start"),
            step_deg: f[3].parse().expect("step"),
        },
        from: f[4].parse().expect("from"),
        horizon: f[5].parse().expect("horizon"),
    };
    let crossings = if f[8] == "-" {
        Vec::new()
    } else {
        f[8]
            .split(',')
            .map(|p| {
                let (at, cause) = p.split_once(':').expect("tick:signal");
                Crossing { at: at.parse().expect("tick"), cause: cause.parse().expect("signal") }
            })
            .collect()
    };
    Row { facts, horizon_eff: f[6].parse().expect("horizon_eff"), current: f[7].parse().expect("current"), crossings }
}

/// The authority: one evaluation per tick, no assumptions about monotonicity.
fn scan(facts: &daylight::Facts, horizon: u64) -> Vec<Crossing<i32>> {
    let mut out = Vec::new();
    let mut prev = daylight::at(facts, facts.from);
    for t in facts.from + 1..=horizon {
        let v = daylight::at(facts, t);
        if v != prev {
            out.push(Crossing { at: t, cause: v });
        }
        prev = v;
    }
    out
}

fn facts(from: u64, horizon: u64) -> daylight::Facts {
    daylight::Facts {
        seat: SEAT,
        pos: [2, 64, 5],
        sky_brightness: 6,
        inverted: false,
        phase: Phase { start_deg: 0.0, step_deg: 0.25 },
        from,
        horizon,
    }
}

#[test]
fn every_row_is_the_scan_and_the_certificate() {
    for (i, line) in rows().iter().enumerate() {
        let row = parse(i as u16 + 1, line);
        let label = line.split('\t').nth(9).unwrap_or("?");
        let cert = daylight::derive(&row.facts);

        // The value at the last edit: what the cell reads before the first crossing.
        assert_eq!(daylight::at(&row.facts, row.facts.from), row.current, "row {i} ({label}): current");
        // The horizon reaches as far as the phase allows and no further: the requested horizon or
        // the turn's end. A certificate cannot buy correctness by predicting less.
        assert_eq!(cert.horizon(), row.horizon_eff, "row {i} ({label}): horizon");
        // The certificate's forward computation.
        assert_eq!(cert.crossings(), row.crossings.as_slice(), "row {i} ({label}): certificate");
        // The scan's truth, inside the certificate's own horizon.
        assert_eq!(scan(&row.facts, cert.horizon()), row.crossings, "row {i} ({label}): scan");
        // Nothing beyond the horizon is claimed; the emptiness of a settled row is a result.
        assert!(row.crossings.iter().all(|c| c.at <= cert.horizon()), "row {i} ({label}): inside");
        if row.crossings.is_empty() {
            assert!(cert.is_settled(), "row {i} ({label}): settled");
            assert!(cert.settles_by(cert.horizon()), "row {i} ({label}): settles to its horizon");
            assert_eq!(cert.first_tick(), u64::MAX, "row {i} ({label}): never due");
        } else {
            assert!(!cert.is_settled());
            assert_eq!(cert.first_tick(), row.crossings[0].at, "row {i} ({label}): the wheel's key");
        }

        // Evidence and owner: the claim names the row that judged it and the generator that owns
        // it, so "who re-derives this" and "what says it is right" are both answerable.
        assert_eq!(cert.seat().evidence.table.file(), "tests/data/certificate.tsv", "row {i}: table");
        assert_eq!(cert.seat().evidence.row as usize, i + 1, "row {i} ({label}): evidence row");
        assert_eq!(cert.seat().owner, Generator::Daylight, "row {i} ({label}): owner");
        assert_ne!(cert.seat().evidence.table, Table::Unwitnessed, "row {i} ({label}): witnessed");

        // The key is a root-clock key: `[tick, priority, id]`, the `SchedKey` order `ticks.rs`
        // owns. The law's own clock is identity, so the tick is the first crossing itself.
        let key = cert.key();
        assert_eq!(key[1], TickPriority::Normal as i64, "row {i} ({label}): priority slot");
        assert_eq!(key[2], SEAT.id, "row {i} ({label}): id slot");
        if row.crossings.is_empty() {
            assert_eq!(key[0], i64::MAX, "row {i} ({label}): a settled entry never sorts due");
        } else {
            assert_eq!(key[0], row.crossings[0].at as i64, "row {i} ({label}): root tick");
        }
    }
    assert_eq!(rows().len(), 11, "the table's rows");
}

/// The table's shapes are all represented: a busy row, a long-horizon row, a small sensor, a
/// coarse phase, and the three ways of predicting nothing.
#[test]
fn the_table_covers_the_shapes() {
    let rows: Vec<Row> = rows().iter().enumerate().map(|(i, l)| parse(i as u16 + 1, l)).collect();
    assert!(rows.iter().any(|r| r.crossings.len() >= 10), "a busy row");
    assert!(rows.iter().any(|r| r.crossings.len() == 2), "the smallest live sensor");
    assert_eq!(rows.iter().filter(|r| r.crossings.is_empty()).count(), 5, "the settled rows");
    assert!(rows.iter().any(|r| r.horizon_eff < r.facts.horizon), "a horizon cut by the turn");
    assert!(rows.iter().any(|r| r.facts.from > 0), "a row that starts mid-turn");
}

/// An edit is answered by the dependency set alone: no world read, no tick, no re-derivation. The
/// signature is the proof — `survives` takes no facts — and these are the four ways an edit can
/// break a daylight sensor, plus the ones that cannot.
#[test]
fn an_edit_is_answered_by_the_dependencies_not_by_re_deriving() {
    let cert = daylight::derive(&facts(0, 2000));
    assert!(!cert.is_settled());
    assert!(!cert.survives(Edit::Player([2, 64, 5])), "its own cell");
    assert!(!cert.survives(Edit::Player([2, 200, 5])), "a cell above it: its sky access");
    assert!(!cert.survives(Edit::Time), "the dimension's time");
    assert!(!cert.survives(Edit::Weather), "the weather");
    assert!(cert.survives(Edit::Player([2, 64, 7])), "two blocks east");
    assert!(cert.survives(Edit::Player([2, 64, 6])), "one block east: a different column");
    assert!(cert.survives(Edit::Player([9, 64, 5])), "a different column");
    assert!(cert.survives(Edit::Prediction(0)), "it stands on no prediction");
    assert_eq!(cert.deps().len(), 4, "the sensor read four facts");
}

/// Re-derivation is the same computation, not a stored copy.
#[test]
fn re_derivation_is_the_generator_again() {
    let cert = daylight::derive(&facts(0, 2000));
    assert!(cert.re_derive(&facts(0, 2000)).same_prediction(&cert), "idempotent");
    let darker = daylight::Facts { sky_brightness: 3, ..facts(0, 2000) };
    let moved = cert.re_derive(&darker);
    assert!(!moved.same_prediction(&cert), "a darker sky moves it");
    assert_eq!(scan(&darker, moved.horizon()), moved.crossings());
}

/// The predicted causes enter the engine through the queue that already exists: `LevelTicks`
/// drains them in exactly the certified order, and nothing else is queued.
#[test]
fn the_crossings_are_the_engine_schedule() {
    let facts = daylight::Facts { sky_brightness: 3, phase: Phase { start_deg: 0.0, step_deg: 0.7 }, horizon: 300, ..facts(0, 300) };
    let cert = daylight::derive(&facts);
    let mut order = SubTickCounter::default();
    let mut ticks: LevelTicks<i32> = LevelTicks::new();
    for tick in cert.as_scheduled(facts.pos, &mut order) {
        assert!(ticks.schedule(tick), "one tick per cause");
    }
    assert_eq!(ticks.total_queued(), cert.crossings().len());

    let mut drained: Vec<Crossing<i32>> = Vec::new();
    let mut out = Vec::new();
    for now in 0..=cert.horizon() {
        ticks.collect_due(now as i64, 64, |_| true, &mut out);
        for t in &out {
            drained.push(Crossing { at: t.trigger_tick as u64, cause: t.kind });
        }
    }
    assert_eq!(drained, cert.crossings().to_vec());

    // A certificate that predicts nothing schedules nothing: the emptiness reaches the engine.
    let settled = daylight::derive(&daylight::Facts { inverted: true, ..facts });
    let mut none: LevelTicks<i32> = LevelTicks::new();
    for tick in settled.as_scheduled(facts.pos, &mut order) {
        none.schedule(tick);
    }
    assert_eq!(none.total_queued(), 0);
}

/// The test that matters: with the world undisturbed, the wheel produces **zero** wake-ups for N
/// certificates. A world of gaits gets its first cause once and then nothing, ever; a world of
/// settled certificates gets nothing at all.
#[test]
fn an_undisturbed_world_owes_zero_wake_ups() {
    let n: u32 = 64;
    let mut wheel: Wheel<i32, daylight::Facts> = Wheel::new();
    for i in 0..n {
        // Half the sensors are settled (a dark sky, or inverted), half are gaits: a clock's phase.
        let f = daylight::Facts { inverted: i % 2 == 0, ..facts(0, 2000) };
        let entry = if i % 2 == 0 {
            daylight::derive(&f)
        } else {
            Certificate::gait(
                Seat {
                    class: Class::Gait,
                    id: i as i64,
                    owner: Generator::RedstoneClock,
                    evidence: Evidence { table: Table::WorldSim, row: i as u16 + 1 },
                    ..SEAT
                },
                Deps::of(&[Dep::Cell([i as i32, 64, 1])]),
                100_000,
                daylight::derive as fn(&daylight::Facts) -> Certificate<i32, daylight::Facts>,
                (i as u64) % 4,
                4,
                15,
            )
        };
        wheel.place(entry);
    }
    assert_eq!(wheel.len() as u32, n);

    // Every gait's first cause fires once, and then the world is silent for 100,000 ticks.
    let mut fired = 0;
    for now in 0..100_000u64 {
        fired += wheel.due(now).len();
    }
    assert_eq!(fired, (n / 2) as usize, "one first cause per gait, and no more");
    assert_eq!(wheel.fired(), (n / 2) as u64);

    // No edit arrived, so the index was never consulted.
    assert_eq!(wheel.wakes(), 0, "an undisturbed world of {n} certificates wakes nothing");
    assert_eq!(wheel.resting().len(), (n / 2) as usize, "the gaits rest");

    // And an edit that touches one cell wakes exactly the one handle that read it.
    let woken = wheel.wake(Edit::Player([3, 64, 1]));
    assert_eq!(woken.len(), 1, "one handle, not a scan of {n}");
    assert_eq!(wheel.wakes(), 1);

    // The case a plan must not react to: a player's edit at a cell no entry named. The index
    // narrows to the section, the entries' own deps decide, and the answer is silence — the
    // certificate is untouched, so the plan keeps its time-skip.
    assert!(wheel.wake(Edit::Player([200, 70, 200])).is_empty(), "a cell no entry names");
    assert!(wheel.wake(Edit::Player([3, 66, 1])).is_empty(), "same column, no dep on that cell");
    assert_eq!(wheel.wakes(), 1, "the stranger's edits woke nothing; the named cell woke one");
}

/// The wake-up count is per handle and the index is the spine's grain: the 16^3 section narrows the
/// candidates and each entry's own deps give the exact answer. Reply sorted, deduped, exact.
#[test]
fn the_index_answers_at_the_spine_grain() {
    let mut wheel: Wheel<i32, daylight::Facts> = Wheel::new();
    let a = daylight::derive(&facts(0, 2000));
    let b = daylight::derive(&daylight::Facts { pos: [40, 64, 40], ..facts(0, 2000) });
    let ha = wheel.place(a);
    let hb = wheel.place(b);
    assert_ne!(ha, hb);
    assert!(wheel.wake(Edit::Player([0, 0, 0])).is_empty(), "a section with nothing in it");
    assert_eq!(wheel.wake(Edit::Player([2, 64, 5])), vec![ha], "the cell itself");
    assert_eq!(wheel.wake(Edit::Player([2, 70, 5])), vec![ha], "its column");
    assert_eq!(wheel.wake(Edit::Player([40, 64, 40])), vec![hb], "the other sensor");
    // The index is the coarse filter (a 4x4x4 subcell); the exact deps answer. A cell in the same
    // subcell bit but a different column is a candidate the deps reject: no wake-up.
    assert!(wheel.wake(Edit::Player([3, 64, 5])).is_empty(), "same subcell, a different column");
    assert_eq!(wheel.wake(Edit::Time).len(), 2, "both sensors read the time");
    assert_eq!(wheel.wakes(), 5, "three cell wake-ups and two for the time");
}

/// The cost that decides 10^9 bots: the crossing computation is bounded by the value's range, not
/// by the horizon, and the containment test is one AND.
#[test]
fn the_cost_is_one_and_per_edit_and_log_per_horizon() {
    let cert = daylight::derive(&daylight::Facts { sky_brightness: 15, horizon: 100_000, ..facts(0, 100_000) });
    assert_eq!(cert.horizon(), 1440, "cut at the turn");
    assert!(cert.crossings().len() <= 32, "at most two branches of 16 steps");
    for x in -64..64 {
        assert!(cert.survives(Edit::Player([x, 64, 5 - x])), "a stranger in another column");
    }
}

/// The key is **root-clock**: two entries that are simultaneous in root time sort together even
/// when the doll clocks they were computed in differ (ES: 15-1,400 ticks at a sphere's edge). The
/// local transform is a field the entry carries, never something folded into the key.
#[test]
fn the_key_is_root_clock_so_simultaneous_is_simultaneous() {
    let slow = row_seat(1);
    let fast = Seat { local: Local { origin: -40 }, id: 1, ..row_seat(1) };

    // The same claim in two clocks: `first_tick` is 100 in the slow doll and 140 in the fast one.
    let a = Certificate::gait(
        slow,
        Deps::of(&[Dep::Cell([0, 64, 0])]),
        1000,
        daylight::derive as fn(&daylight::Facts) -> Certificate<i32, daylight::Facts>,
        100,
        4,
        15,
    );
    let b = Certificate::gait(
        fast,
        Deps::of(&[Dep::Cell([1, 64, 0])]),
        1000,
        daylight::derive as fn(&daylight::Facts) -> Certificate<i32, daylight::Facts>,
        140,
        4,
        15,
    );

    assert_eq!(a.key()[0], 100, "the law's own clock is identity");
    assert_eq!(b.key()[0], 100, "140 local in a clock 40 ticks behind root is root 100");
    assert_eq!(a.key()[0], b.key()[0], "simultaneous in root time, and the key says so");
    assert!(a.key() < b.key(), "and the tie is broken by id, not by the doll's clock");

    // The transform is carried, so a caller can read either clock without touching the key.
    assert_eq!(fast.local.to_root(140), 100);
    assert_eq!(fast.local.from_root(100), 140);
    assert_eq!(Local::ROOT.to_root(7), 7);
}

/// The size target: ES measured its class-major calendar at 4.4 bytes per body at 10^6. An entry
/// here is a seat, a form, a dependency set and a function pointer — a few words, not a heap of
/// per-tick state. This asserts the shape, and prints the number the owner asked for.
#[test]
fn an_entry_is_a_few_words() {
    use std::mem::size_of;
    let cert = size_of::<Certificate<i32, daylight::Facts>>();
    let seat = size_of::<Seat>();
    let dep = size_of::<Dep>();
    let crossing = size_of::<Crossing<i32>>();
    println!("certificate = {cert} B, seat = {seat} B, dep = {dep} B, crossing = {crossing} B");
    // The entry is the slot: seat + form + deps + horizon + fn. Nothing per tick, nothing per body.
    assert!(cert <= 96, "an entry is {cert} B; more than a few words means the shape is wrong");
    assert!(seat <= 48, "a seat is {seat} B: class, priority, id, owner, evidence, local");
    assert!(dep <= 24, "a dep is {dep} B: a kind and a position");
    assert!(crossing <= 16, "a crossing is {crossing} B: a tick and its cause");
}

/// The wheel is the world's question and a row is its answer: what a class's column hands back,
/// what the phase reads at a tick, and what releasing a claim leaves behind. The row states the
/// crossings, so every one of the three is checked against the row and not against the wheel.
#[test]
fn the_wheels_drain_hands_back_the_rows_crossings() {
    for (i, line) in rows().iter().enumerate() {
        let row = parse(i as u16 + 1, line);
        let label = line.split('\t').nth(9).unwrap_or("?");
        let cert = daylight::derive(&row.facts);

        // `next_at_or_after(t)` is the same list read from `t`: the first crossing at or after it.
        for t in 0..=row.horizon_eff {
            let want = row.crossings.iter().copied().find(|c| c.at >= t);
            assert_eq!(cert.next_at_or_after(t), want, "row {i} ({label}): next at or after {t}");
        }

        // The drain: one column, read to the row's own horizon, one cause per crossing.
        let mut wheel: Wheel<i32, daylight::Facts> = Wheel::new();
        let handle = wheel.place(cert.clone());
        let mut out = Vec::new();
        wheel.due_class_into(Class::Sensor, row.horizon_eff, row.crossings.len().max(1), &mut out);
        assert_eq!(out, row.crossings, "row {i} ({label}): the drain");
        assert_eq!(wheel.entry(handle).is_some(), true, "row {i} ({label}): still held");

        // A released claim owes nothing: its slot is free and the drain finds nothing.
        assert!(wheel.release(handle), "row {i} ({label}): release");
        assert_eq!(wheel.entry(handle).is_some(), false, "row {i} ({label}): released");
        let mut after = Vec::new();
        wheel.due_class_into(Class::Sensor, row.horizon_eff, row.crossings.len().max(1), &mut after);
        assert!(after.is_empty(), "row {i} ({label}): a released claim owes nothing");
    }
}

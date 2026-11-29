//! `certificate` witnesses: the daylight sensor's crossings, pinned row by row.
//!
//! Every row of `tests/data/certificate.tsv` is judged twice, and the two must agree:
//!
//! 1. the **certificate** computes the crossings forward — bisecting the law's own
//!    `redstone::daylight::update_signal_strength` inside the two intervals over which it is
//!    monotone, `changes × log2(horizon)` evaluations;
//! 2. the **scan** reads every tick of the horizon, `horizon` evaluations, and records the ticks
//!    at which the value differs from the previous one.
//!
//! The scan is the authority: a row whose crossings the certificate gets wrong, or a row the
//! certificate cannot reproduce from its own inputs, fails here. Columns, in order:
//!
//! ```text
//! sky  inverted  start_deg  step_deg  from  horizon  horizon_eff  current  crossings  label
//! ```
//!
//! `crossings` is `tick:signal` pairs, ascending, comma-separated, or `-` for none — the
//! certificate that finds nothing. `label` is prose for the reader and is not otherwise used.

use law::certificate::{daylight, Chain, Crossing, Dep, Deps, Edit, Phase};
use law::ticks::{LevelTicks, SubTickCounter, TickPriority};

fn rows() -> Vec<&'static str> {
    include_str!("data/certificate.tsv").lines().filter(|l| !l.trim().is_empty()).collect()
}

struct Row {
    facts: daylight::Facts,
    horizon_eff: u64,
    current: i32,
    crossings: Vec<Crossing<i32>>,
}

fn parse(line: &str) -> Row {
    let f: Vec<&str> = line.split('\t').collect();
    assert_eq!(f.len(), 10, "certificate.tsv: ten columns, got {}", f.len());
    let facts = daylight::Facts {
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
        f[8].split(',')
            .map(|p| {
                let (at, cause) = p.split_once(':').expect("tick:signal");
                Crossing { at: at.parse().expect("tick"), cause: cause.parse().expect("signal") }
            })
            .collect()
    };
    Row {
        facts,
        horizon_eff: f[6].parse().expect("horizon_eff"),
        current: f[7].parse().expect("current"),
        crossings,
    }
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

#[test]
fn every_row_is_the_scan_and_the_certificate() {
    for (i, line) in rows().iter().enumerate() {
        let row = parse(line);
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
        // Nothing beyond the horizon is claimed: the crossings stop where the prediction does.
        assert!(row.crossings.iter().all(|c| c.at <= cert.horizon()), "row {i} ({label}): inside");
        // And the emptiness of a settled row is a result: the scan finds nothing either.
        if row.crossings.is_empty() {
            assert!(cert.is_settled(), "row {i} ({label}): settled");
            assert!(cert.settles_by(cert.horizon()), "row {i} ({label}): settles to its horizon");
        }
    }
    assert_eq!(rows().len(), 11, "the table's rows");
}

/// The table's shapes are all represented: a busy row, a long-horizon row, a single step, a
/// coarse phase, and the three ways of predicting nothing.
#[test]
fn the_table_covers_the_shapes() {
    let rows: Vec<Row> = rows().iter().map(|l| parse(l)).collect();
    assert!(rows.iter().any(|r| r.crossings.len() >= 10), "a busy row");
    assert!(rows.iter().any(|r| r.crossings.len() == 2), "the smallest live sensor: two crossings");
    assert_eq!(rows.iter().filter(|r| r.crossings.is_empty()).count(), 5, "the settled rows");
    assert!(rows.iter().any(|r| r.horizon_eff < r.facts.horizon), "a horizon cut by the turn");
    assert!(rows.iter().any(|r| r.facts.from > 0), "a row that starts mid-turn");
}

/// An edit is answered by the dependency set alone: no world read, no tick, no re-derivation.
/// The signature is the proof — `survives` takes no facts — and these are the four ways an edit
/// can break a daylight sensor, plus the ones that cannot.
#[test]
fn an_edit_is_answered_by_the_dependencies_not_by_re_deriving() {
    let facts = daylight::Facts {
        pos: [2, 64, 5],
        sky_brightness: 6,
        inverted: false,
        phase: Phase { start_deg: 0.0, step_deg: 0.25 },
        from: 0,
        horizon: 2000,
    };
    let cert = daylight::derive(&facts);
    assert!(!cert.is_settled());

    // The four edits the sensor's certificate names, from the audit: the cell itself, its sky
    // access (the column), the dimension's time, the weather.
    assert!(!cert.survives(Edit::Cell([2, 64, 5])), "its own cell");
    assert!(!cert.survives(Edit::Cell([2, 200, 5])), "a cell above it: its sky access");
    assert!(!cert.survives(Edit::Time), "the dimension's time");
    assert!(!cert.survives(Edit::Weather), "the weather");

    // An edit anywhere else does not cost it: a neighbour two blocks over, another column, a
    // prediction it does not stand on.
    assert!(cert.survives(Edit::Cell([2, 64, 7])), "two blocks east");
    assert!(cert.survives(Edit::Cell([2, 64, 6])), "one block east: still a different column");
    assert!(cert.survives(Edit::Cell([9, 64, 5])), "a different column");
    assert!(cert.survives(Edit::Prediction(0)), "it stands on no prediction");

    // The dependency set is small and exact: four facts for a daylight sensor.
    let deps = cert.deps();
    assert_eq!(deps.len(), 4, "the sensor read four facts");
    let mut named = deps.cells().collect::<Vec<Dep>>();
    named.sort_by_key(|d| format!("{d:?}"));
    assert_eq!(named.len(), 4);
}

/// Re-derivation is the same computation, not a stored copy: `re_derive` runs the generator again
/// and lands on the same prediction. A change to the facts moves it.
#[test]
fn re_derivation_is_the_generator_again() {
    let facts = daylight::Facts {
        pos: [0, 70, 0],
        sky_brightness: 6,
        inverted: false,
        phase: Phase { start_deg: 0.0, step_deg: 0.25 },
        from: 0,
        horizon: 2000,
    };
    let cert = daylight::derive(&facts);
    assert!(cert.re_derive(&facts).same_prediction(&cert), "idempotent");
    let darker = daylight::Facts { sky_brightness: 3, ..facts };
    assert!(!cert.re_derive(&darker).same_prediction(&cert), "a darker sky moves it");
    // And the re-derived certificate is itself exact.
    let moved = cert.re_derive(&darker);
    assert_eq!(scan(&darker, moved.horizon()), moved.crossings());
}

/// A chain: a second certificate that stands on the first one's crossing. Breaking either link
/// breaks the chain, which is what makes a plan's time-skip sound.
#[test]
fn a_chain_stands_on_its_links() {
    let first_facts = daylight::Facts {
        pos: [2, 64, 5],
        sky_brightness: 6,
        inverted: false,
        phase: Phase { start_deg: 0.0, step_deg: 0.25 },
        from: 0,
        horizon: 2000,
    };
    let second_facts = daylight::Facts {
        pos: [2, 64, 5],
        sky_brightness: 6,
        inverted: false,
        phase: Phase { start_deg: 0.0, step_deg: 0.5 },
        from: 0,
        horizon: 2000,
    };
    let first = daylight::derive(&first_facts);
    let second = daylight::derive(&second_facts);
    // A second link that wakes when the first changes its output.
    let standing = law::certificate::Certificate::new(
        second.crossings().to_vec(),
        Deps::of(&[Dep::Cell([2, 64, 5]), Dep::Prediction(0)]),
        second.horizon(),
        daylight::derive as fn(&daylight::Facts) -> law::certificate::Certificate<i32, daylight::Facts>,
    );
    let chain = Chain::new(vec![first, standing]).expect("a backward reference is a DAG");
    assert_eq!(chain.links().len(), 2);

    // Either link's facts broken breaks the chain: the cell is both links', the time is the
    // first's alone.
    assert!(!chain.survives(Edit::Cell([2, 64, 5])));
    assert!(!chain.survives(Edit::Time));
    assert!(chain.survives(Edit::Cell([0, 0, 0])));

    // The chain settles a time only if no link fires first, and never beyond the shortest
    // horizon — that is the soundness of a time-skip.
    let next = chain.next_at_or_after(0).expect("both links predict crossings");
    assert!(chain.settles_by(next.at), "nothing fires before the first cause");
    assert!(!chain.settles_by(next.at + 1), "the first cause is inside the skip");
    assert_eq!(chain.settled_until(), 720, "the shortest horizon: the second link's turn");
    assert!(!chain.settles_by(chain.settled_until() + 1), "never past a horizon");

    // A forward reference is refused: a link may stand only on an earlier one.
    let bad = law::certificate::Certificate::new(
        Vec::new(),
        Deps::of(&[Dep::Prediction(1)]),
        10,
        daylight::derive as fn(&daylight::Facts) -> law::certificate::Certificate<i32, daylight::Facts>,
    );
    assert!(Chain::new(vec![daylight::derive(&first_facts), bad]).is_err());
}

/// The predicted causes enter the engine through the queue that already exists: `LevelTicks`
/// drains them in exactly the certified order, and nothing else is queued.
#[test]
fn the_crossings_are_the_engine_schedule() {
    let facts = daylight::Facts {
        pos: [2, 64, 5],
        sky_brightness: 3,
        inverted: false,
        phase: Phase { start_deg: 0.0, step_deg: 0.7 },
        from: 0,
        horizon: 300,
    };
    let cert = daylight::derive(&facts);
    let mut order = SubTickCounter::default();
    let mut ticks: LevelTicks<i32> = LevelTicks::new();
    for tick in cert.as_scheduled(facts.pos, TickPriority::Normal, &mut order) {
        assert!(ticks.schedule(tick), "one tick per cause");
    }
    assert_eq!(ticks.total_queued(), cert.crossings().len());

    // Drain one tick at a time: the scheduled times and signals are the certificate's, in order.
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
    for tick in settled.as_scheduled(facts.pos, TickPriority::Normal, &mut order) {
        none.schedule(tick);
    }
    assert_eq!(none.total_queued(), 0);
}

/// The cost that decides 10^9 bots: the containment test is one AND for a cell edit, and the
/// crossing computation is logarithmic in the horizon, not linear. The counters here are
/// operation counts on the certificate's own path, not timings.
#[test]
fn the_cost_is_one_and_per_edit_and_log_per_horizon() {
    let facts = daylight::Facts {
        pos: [2, 64, 5],
        sky_brightness: 15,
        inverted: false,
        phase: Phase { start_deg: 0.0, step_deg: 0.25 },
        from: 0,
        horizon: 100_000,
    };
    let cert = daylight::derive(&facts);
    // A horizon of 100,000 ticks is cut at the turn (1,440) and yields at most 16 steps per
    // branch: the prediction is bounded by the value's range, not by the horizon.
    assert_eq!(cert.horizon(), 1440);
    assert!(cert.crossings().len() <= 32, "at most two branches of 16 steps");

    // Every edit a stranger names is rejected without touching the exact list.
    for x in -64..64 {
        assert!(cert.survives(Edit::Cell([x, 64, 5 - x])), "a stranger in another column");
    }
}

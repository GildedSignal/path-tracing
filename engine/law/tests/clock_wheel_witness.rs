//! `clock::next_wake` against the wheel: the seven phase sites, eight entries, zero wake-ups.
//!
//! Every row names a site in the law, the counter it owns, and the period it fires on. The claim is
//! the same for all of them, and it is the one that makes a scheduler free: a phase is a **form**,
//! not a poll. The entry says `first + k*period` up front, so after its first cause the wheel has
//! nothing left to ask, and an undisturbed world wakes it zero times over 100,000 ticks.
//!
//! The seven sites (`in_phase`'s only users, in the law's call order -- the order the id follows):
//!
//! | site | counter | period |
//! |---|---|---|
//! | `core.rs:68` fire | `remaining_fire_ticks`, counted down | 20 |
//! | `core.rs:957` regen | the player's aiStep `tickCount`, counted up | 20 |
//! | `core.rs:961` regen | the same counter | 10 |
//! | `core.rs:969` frost | `tick_count`, counted up (the damage gated by `frozen >= 140`) | 40 |
//! | `effects.rs:49` | the effect's `duration`, or `tickCount` while infinite (`effects.rs:80`) | `base >> amplifier` |
//! | `elytra.rs:499` glide event | `fall_fly_ticks + 1`, counted up | 10 |
//! | `elytra.rs:500` wear | the same count, under a parity gate | 20 |
//! | `items.rs:470` merge | `body.tick_count`, counted up | 40 at rest, 2 while moving |
//!
//! Two of those rows are evidence about the law rather than about the wheel, and both are asserted
//! below: the elytra site's wear is **period 20 written as period 10 with a parity gate**
//! (`in_phase(i, 10) && (i / 10) % 2 == 0` is `in_phase(i, 20)`) while the glide event in the same
//! `if` really is period 10 -- one site, two recurrences; and the effects site's clock is chosen by
//! the instance, so its origin is a fact of the grant while its period is a fact of the amplifier.
//!
//! Provenance: **derived**. Every number is read off the law at the line in the row -- no jar and no
//! recording. The rows that judge what these ticks *do* are the sites' own tables (`env_damage`,
//! `world_sim`, `items_rest`); the phase itself has no row, which is why each seat says
//! `Table::Unwitnessed` and this test is the witness.

use law::basis::clock::{in_phase, next_wake};
use law::certificate::{
    Certificate, Class, Dep, Deps, Evidence, Generator, Local, Seat, Table, Wheel,
};
use law::ticks::TickPriority;

/// The horizon every claim is judged over: 100,000 ticks, the number the wheel lane asked for.
const HORIZON: u64 = 100_000;

/// What a cause is: which of the seven sites fired. The payload of an entry, not a second entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Site {
    Fire,
    Regen20,
    Regen10,
    Frost,
    Effect,
    Glide,
    Wear,
    Items,
}

/// The key's last slot: which of the eight recurrences fired. Two of them can land on one tick
/// (`id` already separates them, but a kind is what the key orders by when two events share a tick,
/// a priority and an id), so the order here is the order the law calls them in.
impl law::certificate::Kind for Site {
    fn kind(&self) -> i64 {
        match self {
            Site::Fire => 0,
            Site::Regen20 => 1,
            Site::Regen10 => 2,
            Site::Frost => 3,
            Site::Effect => 4,
            Site::Glide => 5,
            Site::Wear => 6,
            Site::Items => 7,
        }
    }
}

/// One site's recurrence as a fact: its identity (`id`, in the law's call order), the root tick at
/// which its own counter reads zero (`off`), whether that counter counts up with the world (`dir`
/// +1: a `tickCount`) or down (a body's remaining ticks), the period, and the window the claim runs
/// for. A phase has no other fact -- which is exactly why the entry rests: the wheel never needs
/// the counter's value, only its period and origin.
#[derive(Clone, Copy)]
struct Recur {
    id: i64,
    off: i64,
    dir: i64,
    period: i64,
    horizon: u64,
    cause: Site,
    deps: &'static [Dep],
}

impl Recur {
    /// The site's own count at root tick `t`: what the law's `in_phase` is handed.
    fn count(&self, t: u64) -> i64 {
        self.dir * (t as i64 - self.off)
    }

    /// Where the site sits: the gait column, normal priority, the law's call order as the tie slot,
    /// and no row -- the phase has none of its own.
    fn seat(&self) -> Seat {
        Seat {
            class: Class::Gait,
            priority: TickPriority::Normal,
            id: self.id,
            owner: Generator::Gait,
            evidence: Evidence { table: Table::Unwitnessed, row: 0 },
            local: Local::ROOT,
        }
    }

    /// The site's own predicate, exactly as the law writes it: a counter that must still be
    /// positive (a countdown's `fire > 0`, a duration's `> 0`) and the period test on it.
    fn fires(&self, t: u64) -> bool {
        let c = self.count(t);
        (self.dir > 0 || c > 0) && in_phase(c as i32, self.period as i32)
    }

    /// The first root tick the phase fires on. A countdown runs the other way, so this is the
    /// origin taken modulo the period -- and it is the counter's origin, not a choice.
    fn first(&self) -> u64 {
        self.off.rem_euclid(self.period) as u64
    }

    /// The entry the wheel holds: a gait, which is `first + k*period` and nothing else.
    fn entry(&self) -> Certificate<Site, Recur> {
        Certificate::gait(
            self.seat(),
            Deps::of(self.deps),
            self.horizon,
            derive,
            self.first(),
            self.period as u64,
            self.cause,
        )
    }
}

/// Who re-derives an entry: the site's own facts, which are the entry.
fn derive(f: &Recur) -> Certificate<Site, Recur> {
    f.entry()
}

/// The seven sites as eight entries, in the law's call order (`core` fire, then the resource tick's
/// two regens, the freeze clock, the effect clock, the two elytra recurrences, the item's merge).
fn rows() -> Vec<Recur> {
    vec![
        // A 60-tick fire: the counter reads 60, 40, 20 on the ticks it hurts. The ignition is
        // another entry's write, so this one names it; `fire > 0` ends the claim at root 59.
        Recur { id: 1, off: 60, dir: -1, period: 20, horizon: 59, cause: Site::Fire, deps: &[Dep::Prediction(0)] },
        Recur { id: 2, off: 0, dir: 1, period: 20, horizon: HORIZON, cause: Site::Regen20, deps: &[] },
        // The same counter twice: two entries for one body need two ids, or the tie slot at a
        // multiple of 20 cannot say which one the law ran first.
        Recur { id: 3, off: 0, dir: 1, period: 10, horizon: HORIZON, cause: Site::Regen10, deps: &[] },
        Recur { id: 4, off: 0, dir: 1, period: 40, horizon: HORIZON, cause: Site::Frost, deps: &[] },
        // Poison at amplifier 0: 25 >> 0. The countdown ends at root 300, so the claim does too;
        // `in_phase` is then read against `duration`, whose origin is the grant.
        Recur { id: 5, off: 300, dir: -1, period: 25, horizon: 299, cause: Site::Effect, deps: &[Dep::Prediction(0)] },
        // `i = fall_fly_ticks + 1`, so the count reads zero one tick before root zero.
        Recur { id: 6, off: -1, dir: 1, period: 10, horizon: HORIZON, cause: Site::Glide, deps: &[] },
        Recur { id: 7, off: -1, dir: 1, period: 20, horizon: HORIZON, cause: Site::Wear, deps: &[] },
        // At rest: 40. While moving the site's interval is 2, which divides 40 (asserted below).
        Recur { id: 8, off: 0, dir: 1, period: 40, horizon: HORIZON, cause: Site::Items, deps: &[] },
    ]
}

/// The forward form and the predicate are one arithmetic: `in_phase(n, p)` is "the next wake is
/// now", and a wake is the *first* count in phase, not merely one of them.
#[test]
fn the_forward_form_is_the_predicate() {
    for p in -3..=60i64 {
        for n in -300..=300i64 {
            let now = matches!(next_wake(n, p), Some(m) if m == n);
            assert_eq!(in_phase(n as i32, p as i32), now, "n {n}, period {p}");
            if p > 0 {
                let next = next_wake(n, p).expect("a phase recurs");
                assert!(next >= n && in_phase(next as i32, p as i32), "n {n}, period {p}: {next}");
                assert!(next - n < p, "n {n}, period {p}: {next} is more than one period away");
                for m in n..next {
                    assert!(!in_phase(m as i32, p as i32), "n {n}, period {p}: {m} fires first");
                }
            }
        }
    }
}

/// The only `None` is a tick that does not fit the key's `i64` slot: a phase that recurs always
/// has a next, and a period an amplifier zeroed fires at the count it is already on.
#[test]
fn the_only_none_is_a_tick_that_does_not_fit() {
    assert_eq!(next_wake(i64::MAX, 3), None, "i64::MAX % 3 == 1, and two more does not fit");
    assert_eq!(next_wake(i64::MAX, 1), Some(i64::MAX));
    assert!(!in_phase(i32::MAX, 3), "and the predicate agrees at the edge");
    for n in -5..=5i64 {
        assert_eq!(next_wake(n, 0), Some(n), "an interval of zero fires every tick");
        assert_eq!(next_wake(n, -20), Some(n), "and so does a negative one");
        assert!(in_phase(n as i32, 0));
    }
}

/// Every site is one phase, and its entry knows the whole of it without being asked twice: the
/// entry's causes, the site's own poll, and the forward form agree tick by tick.
#[test]
fn each_site_is_one_phase_and_its_entry_knows_the_whole_of_it() {
    for r in rows() {
        let entry = r.entry();
        assert_eq!(entry.class(), Class::Gait, "{:?}: a recurrence is a gait", r.cause);
        let polled: Vec<u64> = (0..=r.horizon).filter(|t| r.fires(*t)).collect();
        assert!(!polled.is_empty(), "{:?}: a phase fires at least once", r.cause);
        assert_eq!(polled[0], r.first(), "{:?}: the origin is the first firing", r.cause);

        let causes = entry.causes_until(r.horizon + 1);
        let claimed: Vec<u64> = causes.iter().map(|c| c.at).collect();
        assert_eq!(claimed, polled, "{:?}: the entry's list is the site's poll", r.cause);
        assert!(causes.iter().all(|c| c.cause == r.cause), "{:?}: one cause", r.cause);

        // Tick by tick, not just at the crossings: the forward form answers what the poll answers.
        let mut next = 0;
        for t in 0..=r.horizon {
            while next < polled.len() && polled[next] < t {
                next += 1;
            }
            let by_poll = polled.get(next).copied();
            let by_entry = entry.next_at_or_after(t).map(|c| c.at).filter(|at| *at <= r.horizon);
            assert_eq!(by_entry, by_poll, "{:?} at {t}: the next wake", r.cause);
        }
    }
}

/// The test that matters: with the seven sites idle, the wheel produces **zero** wake-ups over
/// 100,000 ticks and one cause per entry -- the phase was known when the entry was placed.
#[test]
fn an_undisturbed_world_of_the_seven_sites_owes_zero_wake_ups() {
    let rows = rows();
    let mut wheel: Wheel<Site, Recur> = Wheel::new();
    for r in &rows {
        wheel.place(r.entry());
    }
    assert_eq!(wheel.len(), 8, "seven sites, eight recurrences: the elytra `if` holds two");

    let mut dues: Vec<u64> = Vec::new();
    for now in 0..HORIZON {
        for (_, c) in wheel.due(now) {
            dues.push(c.at);
        }
    }

    let mut firsts: Vec<u64> = rows.iter().map(|r| r.first()).collect();
    firsts.sort_unstable();
    dues.sort_unstable();
    assert_eq!(dues, firsts, "one first cause per entry, and nothing ever again");
    assert_eq!(wheel.fired(), 8, "eight causes in 100,000 ticks");
    assert_eq!(wheel.resting().len(), 8, "and every gait rests");

    // `wakes()` counts edit-triggered re-derivations, so zero here is the world's silence, not the
    // entry's economy. The number that is not vacuous is this pair: what the same knowledge costs
    // when the world asks the predicate every tick, against the eight causes the wheel computed
    // once when the entries were placed.
    let polls: usize = rows.iter().map(|r| (0..=r.horizon).filter(|t| r.fires(*t)).count()).sum();
    println!("seven sites: {polls} predicate calls in 100,000 ticks, {} causes computed forward", dues.len());
    // 3 + 5001 + 10001 + 2501 + 12 + 10000 + 5000 + 2501, in the rows' order.
    assert_eq!(polls, 35_019, "what asking every tick costs for the same eight answers");
    assert_eq!(wheel.wakes(), 0, "and no edit reached the wheel at all");
}

/// The elytra site is two recurrences in one `if`: the glide event every 10 ticks, and the wear
/// under `(i / 10) % 2 == 0`, which is period 20 -- a period 10 with a parity gate is a period 20.
#[test]
fn the_elytra_site_is_period_ten_and_period_twenty() {
    for i in 1..2_000i32 {
        assert_eq!(in_phase(i, 10) && (i / 10) % 2 == 0, in_phase(i, 20), "i {i}: wear");
        // The gate is not a second clock: it is the half of the 10 that the wear does not use.
        assert!(!in_phase(i, 20) || in_phase(i, 10), "i {i}: a multiple of 20 is a multiple of 10");
    }
    let glide = rows().into_iter().find(|r| r.cause == Site::Glide).expect("the glide row");
    let wear = rows().into_iter().find(|r| r.cause == Site::Wear).expect("the wear row");
    assert_eq!((glide.period, glide.first()), (10, 9), "the event: i = 10 at root 9");
    assert_eq!((wear.period, wear.first()), (20, 19), "the wear: i = 20 at root 19");
}

/// The item's merge cadence is the caller's fact: 2 while crossing block boundaries, 40 at rest.
/// 2 divides 40, so a gait of period 2 *covers* the resting cadence -- sound, and not tight, which
/// is why the period stays a parameter of the site and the entry is re-derived when motion changes.
#[test]
fn the_items_cadence_is_the_callers_fact() {
    for t in 0..2_000i32 {
        assert!(!in_phase(t, 40) || in_phase(t, 2), "t {t}: the resting cadence sits inside the moving one");
        assert_eq!(in_phase(t, 2), t % 2 == 0);
    }
    assert_eq!(40 % 2, 0, "a moving item's phase contains a resting item's");
    let moving = Recur { period: 2, ..rows().into_iter().find(|r| r.cause == Site::Items).expect("the item row") };
    assert_eq!(moving.first(), 0);
    assert!(moving.entry().causes_until(101).len() > 40, "the moving gait is 20x denser than the resting one");
}

/// The one site that is not a phase at all: an amplifier that zeroes `base >> amplifier`
/// (`effects.rs:49`) fires every tick, and a gait cannot hold a period of zero. Such an entry is
/// `Settled` -- the wheel still owes zero wake-ups, but nothing is being predicted.
#[test]
#[should_panic(expected = "a period is a positive number of ticks")]
fn an_interval_an_amplifier_zeroed_is_not_a_gait() {
    assert_eq!(in_phase(7, 0), true, "the site fires every tick at that amplifier");
    let r = rows().into_iter().find(|r| r.cause == Site::Effect).expect("the effect row");
    let _ = Certificate::gait(r.seat(), Deps::of(r.deps), r.horizon, derive, 0, 0, Site::Effect);
}

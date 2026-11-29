//! `certificate`: a schedule computed forward, with what it read and how to re-derive it.
//!
//! Nothing is polled. At placement — and again whenever something invalidates it — a generator
//! computes forward the discrete ticks at which a value changes and hands each back as a cause.
//! Between those ticks nothing runs, and [`Certificate::is_settled`] is the proof that nothing
//! can: no crossing lies inside the horizon. Only an edit breaks it, and an edit is answered by
//! the dependency set, never by re-deriving.
//!
//! Three constraints shaped this type.
//!
//! 1. **What it predicts** is a list of [`Crossing`]s: a tick and the cause it fires. The list is
//!    ascending and bounded by the horizon; an empty list is a result, not a miss.
//! 2. **What it depended on** is a [`Deps`] set — cells, sky columns, the dimension's time, the
//!    weather, another certificate's prediction — with a 64-bit bloom in front of the exact list.
//!    An edit names one cell (or one of the four scalars); the test is a mask AND, and only a hit
//!    walks the list. That is the number that decides 10^9 bots: one AND per certificate per
//!    edit, no allocation, no world read, no generator call.
//! 3. **How it re-derives** is a function pointer to the same computation that produced it, so a
//!    re-derivation is not a second copy of the rule. The certificate never stores the inputs
//!    twice: the caller holds the facts, and [`Certificate::re_derive`] is the call again.
//!
//! Composition is [`Chain`]: one certificate may carry [`Dep::Prediction`] of an earlier one (a
//! hopper standing on a clock), and a chain survives an edit only if every link does — which is
//! exactly what makes a plan's time-skip sound. Forward references are refused by
//! [`Chain::new`], so a chain is a DAG by construction.
//!
//! # What it costs, per edit
//!
//! The edit names one cell (or one of the scalars). Per certificate:
//!
//! | step | cost |
//! |---|---|
//! | bloom reject (`Deps::hit`) | 2 multiplies + 1 shift + 1 AND, no memory beyond the certificate |
//! | exact test, only on a bloom hit | a walk of `deps.len()` — 4 for the daylight sensor |
//! | re-derivation, only when the exact test hits | the generator again, `changes × log2(horizon)` |
//!
//! A world that holds `n` certificates and indexes none of them pays `n` ANDs per edit; the
//! engine's section spine makes that `n` the certificates whose dependencies touch the edited
//! section, which is what makes it affordable for 10^9 bots. The crossing computation is bounded
//! by the *value's* range (≤ 16 steps per monotone branch), never by the horizon: a horizon of
//! 100,000 ticks costs the same as one of 1,440.
//!
//! # The two big polls, and what moving them here takes
//!
//! `items::tick` (`items.rs:426-472`) and the crowd index (`entity_contact.rs:439`) are the same
//! defect at two scales, and both want this type with a different row:
//!
//! - **Items.** A rest body's crossings are its gait (`t + k*4 - id`), its pickup eligibility
//!   (`t + pickup_delay`), its merge cadence (`t + k*interval`) and its despawn (`t + 6000`). The
//!   row is `(gait modulus, gait phase, merge interval, despawn age)`; the deps are the body's own
//!   cell, the cell under it, and the inventory it merges into; the invalidation is any move, a
//!   pickup, a merge, or a block edit under the body. What it needs first is one row per item kind
//!   in `items.rs` — the four numbers exist today only as literals inside the tick — and a
//!   `Dep::Cell` for the ground cell, which the body does not record today.
//! - **The crowd.** The index is not a prediction, so it wants [`Deps`] rather than [`Certificate`]:
//!   a bucket is invalidated by an entity crossing a section plane, so the deps of the *rebuild*
//!   are every entity's cell. Moving it here means the world keeps `cell -> bucket` and the
//!   rebuild becomes the edit path — a change of `entity_contact`'s entry point, not of its order,
//!   which the in-file order witness keeps honest.


use crate::ticks::{ScheduledTick, SubTickCounter, TickPriority};
use crate::BlockPos;

/// A predicted cause: the tick it fires and what it carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crossing<C> {
    pub at: u64,
    pub cause: C,
}

/// One fact a prediction read. An edit names the same shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dep {
    /// A cell whose state it read: its own, or a neighbour's.
    Cell(BlockPos),
    /// The sky access of a column `(x, z)`: any cell of that column can change it.
    Column(i32, i32),
    /// The dimension's time (a phase). Reading the sun is reading this.
    Time,
    /// The weather: rain and thunder move sky brightness.
    Weather,
    /// An earlier certificate's crossing: the index of the link it stands on.
    Prediction(u32),
}

/// An edit: the only thing that re-derives a certificate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    /// A cell was written.
    Cell(BlockPos),
    /// The dimension's time jumped (a command, a different world).
    Time,
    Weather,
    /// A certificate was re-derived and its prediction moved.
    Prediction(u32),
}

impl Dep {
    /// The bloom bit this dependency sets. A cell and its column set the *same* bit, because one
    /// cell edit can break either; the exact list behind the bloom tells them apart.
    /// `Time` and `Weather` carry none: they are one word to compare and an edit naming them is
    /// rare, so they are tested against the list alone.
    #[inline]
    fn bit(self) -> u64 {
        match self {
            Dep::Cell([x, _, z]) => mix(x as i64, z as i64),
            Dep::Column(x, z) => mix(x as i64, z as i64),
            Dep::Time | Dep::Weather => 0,
            Dep::Prediction(i) => mix(i as i64, i64::MIN),
        }
    }
}

/// Two coordinates into one of 64 bits: two multiplies and a shift, no table, no allocation.
#[inline]
fn mix(a: i64, b: i64) -> u64 {
    const K: u64 = 0x9E37_79B9_7F4A_7C15;
    let h = (a as u64).wrapping_mul(K) ^ b as u64;
    (1u64 << (h >> 58)) | 1u64 << ((h >> 32) & 63)
}

/// A dependency set: the bloom that rejects an edit in one AND, and the exact list behind it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Deps {
    mask: u64,
    list: Vec<Dep>,
}

impl Deps {
    pub fn of(deps: &[Dep]) -> Self {
        let mut list: Vec<Dep> = Vec::with_capacity(deps.len());
        for d in deps {
            if !list.contains(d) {
                list.push(*d);
            }
        }
        let mask = deps.iter().fold(0, |m, d| m | d.bit());
        Self { mask, list }
    }

    /// Does this edit touch what the certificate read? `false` costs one AND for a cell edit;
    /// `true` costs the AND plus a walk of the (small) exact list.
    pub fn hit(&self, edit: Edit) -> bool {
        match edit {
            Edit::Cell(pos) => {
                if self.mask & Dep::Cell(pos).bit() == 0 {
                    return false;
                }
                let column = (pos[0], pos[2]);
                self.list.iter().any(|d| match *d {
                    Dep::Cell(p) => p == pos,
                    Dep::Column(x, z) => (x, z) == column,
                    Dep::Time | Dep::Weather | Dep::Prediction(_) => false,
                })
            }
            Edit::Time => self.list.contains(&Dep::Time),
            Edit::Weather => self.list.contains(&Dep::Weather),
            Edit::Prediction(i) => self.list.contains(&Dep::Prediction(i)),
        }
    }

    pub fn cells(&self) -> impl Iterator<Item = Dep> + '_ {
        self.list.iter().copied()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

/// A schedule computed forward: the ticks at which a value changes, what it read, and the call
/// that computes it again.
#[derive(Clone, Debug)]
pub struct Certificate<C, F> {
    crossings: Vec<Crossing<C>>,
    deps: Deps,
    horizon: u64,
    derive: fn(&F) -> Self,
}

impl<C, F> Certificate<C, F> {
    /// A certificate with no crossing inside its horizon: the proof that nothing can happen until
    /// something breaks it.
    pub fn nothing(deps: Deps, horizon: u64, derive: fn(&F) -> Self) -> Self {
        Self { crossings: Vec::new(), deps, horizon, derive }
    }

    /// A certificate with its predicted causes, ascending by tick. `debug_assert`s the order: a
    /// generator that hands them over unsorted has a bug, not a variant.
    pub fn new(crossings: Vec<Crossing<C>>, deps: Deps, horizon: u64, derive: fn(&F) -> Self) -> Self {
        debug_assert!(
            crossings.windows(2).all(|w| w[0].at <= w[1].at),
            "a certificate's crossings are ascending"
        );
        debug_assert!(crossings.iter().all(|c| c.at <= horizon), "a crossing lies inside the horizon");
        Self { crossings, deps, horizon, derive }
    }

    /// No crossing inside the horizon: nothing can happen until an edit.
    pub fn is_settled(&self) -> bool {
        self.crossings.is_empty()
    }

    /// The horizon this prediction covers. Past it the certificate says nothing at all — which is
    /// why a caller re-derives before it, and why a plan may not skip beyond it.
    pub fn horizon(&self) -> u64 {
        self.horizon
    }

    pub fn crossings(&self) -> &[Crossing<C>] {
        &self.crossings
    }

    pub fn deps(&self) -> &Deps {
        &self.deps
    }

    /// The first cause at or after `t`, if the horizon still covers it.
    pub fn next_at_or_after(&self, t: u64) -> Option<Crossing<C>>
    where
        C: Copy,
    {
        self.crossings.iter().copied().find(|c| c.at >= t)
    }

    /// Nothing fires before `t`: the time-skip from now to `t` is sound on this certificate.
    pub fn settles_by(&self, t: u64) -> bool {
        t <= self.horizon && self.crossings.first().is_none_or(|c| c.at >= t)
    }

    /// Does this certificate survive an edit? Only the dependency set is consulted: no world read,
    /// no generator call, no allocation.
    pub fn survives(&self, edit: Edit) -> bool {
        !self.deps.hit(edit)
    }

    /// Re-derivation is the same computation, not a copy of it: the certificate holds the call.
    pub fn re_derive(&self, facts: &F) -> Self {
        (self.derive)(facts)
    }

    pub fn same_prediction(&self, other: &Self) -> bool
    where
        C: PartialEq,
    {
        self.horizon == other.horizon && self.deps == other.deps && self.crossings == other.crossings
    }
}

impl<C: Copy, F> Certificate<C, F> {
    /// Hand the predicted causes to the engine's own schedule as `ScheduledTick`s, so a
    /// certificate enters the cascade through the one queue that already exists.
    pub fn as_scheduled<'a>(
        &'a self,
        pos: BlockPos,
        priority: TickPriority,
        order: &'a mut SubTickCounter,
    ) -> impl Iterator<Item = ScheduledTick<C>> + 'a {
        self.crossings.iter().map(move |c| ScheduledTick {
            kind: c.cause,
            pos,
            trigger_tick: c.at as i64,
            priority,
            sub_tick_order: order.next(),
        })
    }
}

/// Why a chain was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainError {
    /// A link stands on a prediction that does not come before it, so the chain is not a DAG.
    ForwardReference { link: u32, on: u32 },
}

/// Certificates that stand on each other. A chain survives an edit only if every link does, and it
/// settles a time only if no link fires first — which is what makes a plan's time-skip sound.
#[derive(Clone, Debug)]
pub struct Chain<C, F> {
    links: Vec<Certificate<C, F>>,
}

impl<C, F> Chain<C, F> {
    /// Link order is the derivation order: a link may stand only on an earlier one.
    pub fn new(links: Vec<Certificate<C, F>>) -> Result<Self, ChainError> {
        for (i, link) in links.iter().enumerate() {
            for dep in link.deps().cells() {
                if let Dep::Prediction(on) = dep {
                    if on as usize >= i {
                        return Err(ChainError::ForwardReference { link: i as u32, on });
                    }
                }
            }
        }
        Ok(Self { links })
    }

    pub fn links(&self) -> &[Certificate<C, F>] {
        &self.links
    }

    /// Any link broken breaks the chain: a reader of a moved prediction is out of date.
    pub fn survives(&self, edit: Edit) -> bool {
        self.links.iter().all(|l| l.survives(edit))
    }

    /// No cause fires before `t` anywhere in the chain.
    pub fn settles_by(&self, t: u64) -> bool {
        self.links.iter().all(|l| l.settles_by(t))
    }

    /// The chain is settled for as long as its first cause, and no further than its shortest
    /// horizon: the horizon is the conjunction of the links'.
    pub fn settled_until(&self) -> u64 {
        self.links.iter().map(|l| l.horizon()).min().unwrap_or(0)
    }

    pub fn next_at_or_after(&self, t: u64) -> Option<Crossing<C>>
    where
        C: Copy + Ord,
    {
        self.links.iter().filter_map(|l| l.next_at_or_after(t)).min_by_key(|c| c.at)
    }
}

/// The sky as a phase: monotone, read at a tick, never stepped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phase {
    pub start_deg: f32,
    pub step_deg: f32,
}

impl Phase {
    #[inline]
    pub fn deg_at(&self, t: u64) -> f32 {
        self.start_deg + self.step_deg * t as f32
    }

    /// The fractional tick at which the phase passes `deg`. A monotone phase has one.
    #[inline]
    pub fn t_of_deg(&self, deg: f32) -> f64 {
        ((deg - self.start_deg) / self.step_deg) as f64
    }
}

/// `DaylightDetectorBlock` as a certificate: the ticks at which the sensor's signal changes.
///
/// The value is not stored and nothing polls it. `crate::redstone::daylight` already answers the
/// signal for a tick; this module answers *when* the answer changes, by bisecting that exact
/// function inside the two intervals over which it is monotone (the sun's rise and its set), so
/// the crossing computation and the cell law cannot disagree — the certificate calls the law.
pub mod daylight {
    use super::*;
    use crate::redstone::daylight::update_signal_strength;

    /// What the sensor reads, and where the certificate stops being valid.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Facts {
        pub pos: BlockPos,
        pub sky_brightness: i32,
        pub inverted: bool,
        pub phase: Phase,
        /// The first tick the prediction covers (the tick of placement or of the last edit).
        pub from: u64,
        pub horizon: u64,
    }

    /// The cause a daylight crossing carries: the signal the sensor becomes.
    pub type Signal = i32;

    /// The signal at a tick — the cell law's own function, never a copy of it.
    #[inline]
    pub fn at(facts: &Facts, t: u64) -> Signal {
        update_signal_strength(facts.sky_brightness, facts.phase.deg_at(t), facts.inverted)
    }

    /// What the prediction read: the cell (its own `inverted`), the sky above its column, the
    /// dimension's time, the weather.
    pub fn deps(facts: &Facts) -> Deps {
        Deps::of(&[
            Dep::Cell(facts.pos),
            Dep::Column(facts.pos[0], facts.pos[2]),
            Dep::Time,
            Dep::Weather,
        ])
    }

    /// The first tick in `(lo, hi]` whose value differs from `lo`'s, or `None` when the value
    /// cannot change inside the interval. Exact because the value is monotone there: if the ends
    /// agree, every tick between them agrees.
    fn next_change(facts: &Facts, lo: u64, hi: u64) -> Option<u64> {
        if lo >= hi {
            return None;
        }
        let v = at(facts, lo);
        if at(facts, hi) == v {
            return None;
        }
        let (mut lo, mut hi) = (lo, hi);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if at(facts, mid) == v {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Some(hi)
    }

    /// Every change inside `[lo, hi]`, ascending.
    fn changes_in(facts: &Facts, lo: u64, hi: u64, out: &mut Vec<Crossing<Signal>>) {
        let mut t = lo;
        while let Some(tick) = next_change(facts, t, hi) {
            out.push(Crossing { at: tick, cause: at(facts, tick) });
            t = tick;
        }
    }

    /// Compute the certificate: the changes after `from`, up to `horizon`.
    ///
    /// The law's signal is monotone on each side of `sun_angle = 180°` — decreasing while the sun
    /// rises (the blend pulls the angle toward `0`), increasing while it sets (it pulls toward
    /// `2π`) — so the horizon is cut there and each half is bisected. Two branches of at most 16
    /// steps each: the cost is `changes × log2(horizon)`, never `horizon`.
    ///
    /// A prediction covers **at most one turn** of the phase. Past it the certificate's horizon
    /// stops (and [`Certificate::horizon`] says so), because the blend pulls toward `2π` and the
    /// cosine starts falling again — a prediction there would be a guess, and the caller must
    /// re-derive at the wrap.
    pub fn derive(facts: &Facts) -> Certificate<Signal, Facts> {
        let deps = deps(facts);
        let turn = if facts.phase.step_deg > 0.0 {
            facts.phase.t_of_deg(360.0).floor()
        } else {
            f64::NAN
        };
        let horizon = if turn >= facts.from as f64 && turn.is_finite() {
            facts.horizon.min(turn as u64)
        } else {
            facts.from
        };
        if facts.inverted || facts.sky_brightness <= 0 || horizon <= facts.from {
            // `inverted`, a dark sky, and a phase past its turn are all constant in time: nothing
            // will happen, and that emptiness is the answer.
            return Certificate::nothing(deps, horizon, derive);
        }
        let mut crossings = Vec::new();
        // The last tick that still reads the rising branch (`angle < 180°`).
        let rising_end = if turn.is_finite() {
            (facts.phase.t_of_deg(180.0).ceil() as u64).saturating_sub(1).min(horizon)
        } else {
            horizon
        };
        if facts.from < rising_end {
            changes_in(facts, facts.from, rising_end, &mut crossings);
        }
        let setting_from = facts.from.max(rising_end);
        if setting_from < horizon {
            changes_in(facts, setting_from, horizon, &mut crossings);
        }
        Certificate::new(crossings, deps, horizon, derive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(from: u64, horizon: u64) -> daylight::Facts {
        daylight::Facts {
            pos: [3, 64, 7],
            sky_brightness: 6,
            inverted: false,
            phase: Phase { start_deg: 0.0, step_deg: 0.25 },
            from,
            horizon,
        }
    }

    #[test]
    fn the_bloom_rejects_a_stranger_with_one_and_and_never_lies() {
        let deps = Deps::of(&[Dep::Cell([1, 2, 3]), Dep::Column(4, 5), Dep::Time, Dep::Weather]);
        assert!(deps.hit(Edit::Cell([1, 2, 3])), "the cell itself");
        assert!(deps.hit(Edit::Cell([4, 90, 5])), "a cell of the column, any y");
        assert!(!deps.hit(Edit::Cell([1, 9, 3])), "same column as a cell dep, but not the cell");
        assert!(!deps.hit(Edit::Cell([0, 0, 0])), "a stranger");
        assert!(deps.hit(Edit::Time) && deps.hit(Edit::Weather));
        assert!(!deps.hit(Edit::Prediction(0)), "nothing stands on a prediction here");
    }

    #[test]
    fn nothing_is_a_result() {
        let f = daylight::Facts { inverted: true, ..facts(0, 1000) };
        let cert = daylight::derive(&f);
        assert!(cert.is_settled());
        assert!(cert.settles_by(1000));
        assert_eq!(cert.crossings().len(), 0);
        // The dark sky is the other constant: no cosine branch runs.
        let dark = daylight::derive(&daylight::Facts { sky_brightness: 0, ..facts(0, 1000) });
        assert!(dark.is_settled());
    }

    #[test]
    fn a_forward_reference_is_refused() {
        let f = facts(0, 500);
        let first = daylight::derive(&f);
        let stand_on = |on: u32| {
            Certificate::new(
                Vec::new(),
                Deps::of(&[Dep::Cell(f.pos), Dep::Prediction(on)]),
                500,
                daylight::derive as fn(&daylight::Facts) -> Certificate<i32, daylight::Facts>,
            )
        };
        assert_eq!(Chain::new(vec![first.clone(), stand_on(0)]).err(), None);
        assert_eq!(
            Chain::new(vec![first, stand_on(1)]).err(),
            Some(ChainError::ForwardReference { link: 1, on: 1 })
        );
    }
}

/// The grid the rows cannot cover: the certificate against the scan over every shape of phase,
/// sky and window. The table pins eleven cases; this pins eight hundred and ten, and the horizon
/// rule with them (a prediction reaches the requested tick or the turn's end, never less).
#[cfg(test)]
mod grid {
    use super::*;
    use super::daylight::*;

    fn cases() -> Vec<Facts> {
        let mut out = Vec::new();
        for sky in [0, 1, 2, 3, 6, 10, 15, 20, -3] {
            for inv in [false, true] {
                for (start, step) in [
                    (0.0f32, 0.25f32), (0.0, 1.0), (0.0, 45.0), (0.0, 0.7),
                    (200.0, 0.5), (90.0, 7.0), (179.5, 0.25), (350.0, 3.0), (359.0, 0.5),
                ] {
                    for (from, horizon) in [(0u64, 2000u64), (0, 100), (500, 600), (0, 12), (3000, 4000)] {
                        out.push(Facts {
                            pos: [0, 64, 0], sky_brightness: sky, inverted: inv,
                            phase: Phase { start_deg: start, step_deg: step }, from, horizon,
                        });
                    }
                }
            }
        }
        out
    }

    /// The scan: every tick of the certificate's horizon, one evaluation each. The truth the
    /// bisection must reproduce.
    fn scan(f: &Facts, horizon: u64) -> Vec<Crossing<i32>> {
        let mut out = Vec::new();
        let mut prev = at(f, f.from);
        for t in f.from + 1..=horizon {
            let v = at(f, t);
            if v != prev { out.push(Crossing { at: t, cause: v }); }
            prev = v;
        }
        out
    }

    #[test]
    fn the_certificate_is_the_scan_over_the_grid() {
        let mut bad = 0;
        for f in cases() {
            let cert = derive(&f);
            // The horizon must reach as far as the prediction can: the requested horizon or the
            // turn's end, never less. A lazy certificate cannot pass here.
            let turn = (f.phase.t_of_deg(360.0).floor()) as u64;
            let want = f.horizon.min(turn);
            if cert.horizon() != want && !f.inverted && f.sky_brightness > 0 && want > f.from {
                bad += 1;
                if bad < 6 { println!("SHORT horizon sky={} inv={} start={} step={} from={} h={} got={} want={}", f.sky_brightness, f.inverted, f.phase.start_deg, f.phase.step_deg, f.from, f.horizon, cert.horizon(), want); }
            }
            let expect = scan(&f, cert.horizon());
            if cert.crossings() != expect.as_slice() {
                bad += 1;
                if bad < 6 { println!("MISMATCH sky={} inv={} start={} step={} from={} h={}\n  cert={:?}\n  scan={:?}", f.sky_brightness, f.inverted, f.phase.start_deg, f.phase.step_deg, f.from, f.horizon, cert.crossings(), expect); }
            }
        }
        assert_eq!(bad, 0, "{bad} bad");
    }

}

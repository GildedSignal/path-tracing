//! Everything between events is a formula with a certificate saying how long the formula stays exact.
//!
//! This is the ES `calendar::Wheel` shape in the law's own vocabulary, not a new scheduler. The
//! map already said it (`map/detail/engine.md` "Class-major calendar & canonical ties",
//! `map/detail/scales.md` "The slack queue is ES `calendar::Wheel`"), and the crate already holds
//! the two pieces it needs, so both are **reused** here rather than written again:
//!
//! - the canonical key takes `SchedKey`'s first two slots, `(trigger_tick, priority)`, and puts
//!   the entry's own **id** where Mojang spends `sub_tick_order` — a certificate needs an identity,
//!   not an insertion counter — with the event's [`Kind`] after it: ES's `(time, id, kind)`, one
//!   array compare, so a tick, a priority and a cell never tie two different events;
//! - the spine's grain is `x >> 4` for a section (as [`crate::ticks::ChunkPos::from_block_pos`] and
//!   `entity_contact::section_coord` already read it), and a `64`-bit `4x4x4` subcell mask inside
//!   the section is the index's unit.
//!
//! A certificate is an **entry**: a [`Class`] (its column), a key, the [`Deps`] the index can wake
//! it by, and the call that re-derives it. It answers three things, and the third is the one a
//! draining cascade cannot say:
//!
//! | answer | stored as | wheel behaviour |
//! |---|---|---|
//! | nothing happens until an edit | [`Form::Settled`] | no due event, ever |
//! | something at `t` (a list, ascending) | [`Form::Crossings`] | one event per crossing |
//! | **the state returns every `p`** | [`Form::Gait`] | its first cause once, then **zero** wake-ups |
//!
//! The third case is a redstone clock. Two repeaters in a loop never settle; the neighbour cascade
//! drains until its cap stops it, which is the only thing it can do. A gait entry instead carries
//! the **phase** `(t + k*period)`: the period is a fact of the cycle — the sum of its delays — not
//! of any cell, and the law reads the phase at the tick it needs the value.
//!
//! # Determinism: a draw is an input, and only a player is unknown
//!
//! Every generator in the law is deterministic, so a certificate names ticks — not likely ticks.
//! There is no hazard, no expected value, no "assume it changed" re-derivation anywhere in this
//! module: the three answers are exact, and silence is a proof.
//!
//! A **draw is an input, not a hazard** (map principles 7, S230: "the aim, a start speed or a
//! place are inputs, not keys"). `growth`'s `Wait`, `fluid`'s `next_int_4` and `breath`'s
//! `JavaRandom` take the drawn value from the caller and carry it as a fact, so an entry computed
//! from that value is exact given it; a different draw is a re-derivation with different facts,
//! not a guess. Nothing here samples, and nothing here widens a prediction to cover a possibility.
//!
//! The only unknown footprint in the world is a **human player's**. The law's own writes are
//! deterministic *and declared*: an entry that stands on another's write names it
//! ([`Dep::Prediction`], ordered by the canonical key), so no entry can be surprised by the law
//! itself. What remains is a player's write in a cell an entry named — so [`Edit`] is a player's
//! edit, the dependency set is exactly the cells, the phase and the weather word that entry read,
//! and that is the whole invalidation surface: one cell hash, one AND, one exact dep check.
//!
//! # What an edit costs, per handle
//!
//! A player's edit names one cell. [`SpaceTimeIndex`] hashes the cell's `16^3` section, then ANDs
//! the cell's `4x4x4` subcell bit against each `(handle, mask)` in that section: **one multiply +
//! one AND per candidate handle**, no allocation, no scan of the certificates' internals, no
//! generator call. The index only narrows; each candidate then answers for itself from its own
//! [`Deps`], so the wake list is exact and nothing is assumed changed. A `Time` or `Weather` edit
//! is one word per certificate that names it, because those are rare and cheap to compare.
//!
//! # What a world tick costs, per phase
//!
//! A world does not ask "is anything due?" once per entry — it asks it **once per phase**
//! ([`Wheel::due_class`]), and each column answers by draining the prefix of its sorted handle list
//! whose key is `<= now`. When nothing is due that prefix is empty and the answer costs the
//! comparison that finds it; the entries that are *not* due are never touched. The two numbers an
//! undisturbed world must keep are therefore a pair, and neither alone is a proof:
//!
//! - [`Wheel::wakes`] — re-derivations an edit bought. Zero, because nothing was edited.
//! - [`Wheel::looked`] — entries the wheel had to materialise. Zero-wakes with `looked` at
//!   `entries × ticks` is a driver that tested every entry every tick and called the result
//!   silence; the wheel's `looked` is the causes it actually handed over, and it is the number that
//!   says the world is not scanning.
//!
//! [`Wheel::renew`] is the other verb: an entry re-derived in place, under the same handle. It is
//! how a machine that re-schedules itself keeps **one** slot instead of a slot per turn, and how an
//! edit's wake is answered without moving the handle the claim was placed under. It is
//! [`Wheel::replace`] applied to a re-derivation: the same install, for a claim that is *stated*
//! rather than re-derived, which is what a timer's moved `until` is — a second trigger replaces the
//! pending end instead of being refused a slot, and a cancelled end leaves nothing to fire.
//!
//! [`Wheel::release`] is the third: the slot of a machine whose block is gone returns to the free
//! list and the next `place` fills it, so the slot table is the live set and not the history of
//! every machine that ever was.
//!
//! The crossing computation is bounded by the *value's* range, not by the horizon: the daylight
//! sensor has at most 16 steps per monotone branch, so a horizon of 100,000 ticks costs what one
//! of 1,440 does.
//!
//! # Evidence and owner: a claim that says who judged it
//!
//! ES's definition (`docs/method.md` §2) is a claim *plus its conditions, evidence, origin and
//! owner*, valid until a condition breaks — and sight's finding was that 64 of 70 witness tables
//! state no source. So [`Seat`] carries both: [`Evidence`] names the table and the 1-based row that
//! judged the entry ([`Table::Unwitnessed`] exists so an unwitnessed entry is findable, not
//! hidden), and [`Generator`] names the function that owns it, which is the answer to ES's "who
//! re-derives this". Two fields, and the certificate can be audited without reading its generator.
//!
//! # The key is root-clock, and a local clock is carried
//!
//! ES's handoff is explicit that **one tick is not the same time in every doll** (15-1,400 ticks at
//! a sphere's edge) and that fast dolls need root-clock event keys. So [`Certificate::key`] is
//! `[root_tick, priority, id, kind]` — `SchedKey`'s first two slots, this entry's id, ES's kind —
//! and a dimension's own time, or a slowed cell, is the [`Local`] field on the seat: read when a
//! caller wants a local time, **never folded into the key**, because folding it would sort two
//! simultaneous entries apart and move the drain.
//!
//! # What an entry weighs
//!
//! `size_of::<Certificate<i32, daylight::Facts>>()` is **88 bytes** — seat 24, form 24, deps 24 (a
//! bloom word and a boxed list), horizon 8, derive 8 — and each dependency behind it is 16 bytes, so
//! the daylight sensor (four deps) is 152 bytes all in. That is eleven words of entry, not three:
//! the honest comparison with ES's 172 → 4.4 bytes per body at 10^6 is per *body in a column*, and
//! the difference here is the owned dependency list plus the derive pointer. Sharing the dep lists
//! in an arena keyed by handle is the representation change that would close it; shrinking the
//! constants is not, and this note is the measurement, not the licence to skip it.

use crate::ticks::{ScheduledTick, SubTickCounter, TickPriority};
use crate::BlockPos;
use std::collections::HashMap;

/// One predicted cause: the tick it fires and what it carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crossing<C> {
    pub at: u64,
    pub cause: C,
}

/// The calendar's columns, in drain order. A class is a column, never a code path: the lanes the
/// audit found (a sensor's crossings, a cell's own turn, a gait's periods, a fluid's turn, the
/// cascade's writes) differ only in which column they sit in.
///
/// The order is a *phase* order, and it is why the block machinery and the fluid machinery are two
/// columns and not one: `ServerLevel.tick` drains every block tick before it drains a fluid tick,
/// and a single column would interleave them by `sub_tick_order` instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    Sensor,
    /// A cell's own scheduled turn: the world's block machines (`sim::Machine::Block`).
    Cell,
    Gait,
    /// A fluid's turn (`sim::Machine::Fluid`).
    Fluid,
    /// A mob's turn (`crate::mob`): the tick at which its body has somewhere to be, or its AI is
    /// asked. Added because the class **is** the phase: `ServerLevel.tick` ticks entities after it
    /// has drained the fluid column, so a mob's turn sorted into the gait column or the cell column
    /// would drain on the wrong side of the fluids — a different order, and therefore a different
    /// law.
    Mob,
    Cascade,
}

impl Class {
    pub const ALL: [Class; 6] =
        [Class::Sensor, Class::Cell, Class::Gait, Class::Fluid, Class::Mob, Class::Cascade];

    /// The number of columns: one slot per [`Class`].
    pub const COLUMNS: usize = Class::ALL.len();

    #[inline]
    pub const fn column(self) -> usize {
        self as usize
    }
}

/// Where an entry sits: its column, its priority, and its id (the tie slot of the key).
/// What judged this entry, and where the row is: the evidence half of a claim. `Table::Unwitnessed`
/// exists so an entry with no row is *findable*, not so it can hide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub table: Table,
    /// The table's row tag, 1-based, exactly as the table counts it.
    pub row: u16,
}

/// The witness tables a claim can be judged by. The names are the files' own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    Certificate,
    WorldSim,
    WorldHooks,
    Sensors,
    ItemsRest,
    EnvDamage,
    /// `tests/data/mob.tsv`: a kind's rows — its attributes, its box, its goals, and the wander
    /// draw's own numbers. A mob's seat names the row that judges its cadence, and the witness that
    /// walks the table asserts the tag at that line, so the evidence cannot drift onto a stranger.
    Mob,
    /// No row: a defect, named so that it can be found and closed.
    Unwitnessed,
}

impl Table {
    pub const fn file(self) -> &'static str {
        match self {
            Table::Certificate => "tests/data/certificate.tsv",
            Table::WorldSim => "tests/data/world_sim.tsv",
            Table::WorldHooks => "tests/data/world_hooks.tsv",
            Table::Sensors => "tests/data/sensors.tsv",
            Table::ItemsRest => "tests/data/items_rest.tsv",
            Table::EnvDamage => "tests/data/env_damage.tsv",
            Table::Mob => "tests/data/mob.tsv",
            Table::Unwitnessed => "",
        }
    }
}

/// The generator that owns the entry — the answer to "who re-derives this". The deriver is the
/// entry's own function pointer; this is its name, so a registry or a log can say whose it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generator {
    Daylight,
    RedstoneClock,
    Gait,
    /// A row of the sensor table (`crate::sensors::SENSORS`): the press's own deadline, re-derived
    /// by `crate::sensors::deadline::derive`. The daylight detector has its own row above because
    /// it was the wheel's first user, before the table existed.
    Sensor,
    /// A cell's own scheduled turn (`crate::sim`): the jar's `LevelChunkTicks` entry, re-derived by
    /// `sim::cell_calendar`. Its period, when a machine has one, is the machine's, not a cell's.
    Cell,
    /// A mob's turn (`crate::mob::turn`): the parity the AI is asked on, or the tick its body has
    /// somewhere to be. Added because the registry's job is to answer "who re-derives this", and a
    /// mob's cadence is re-derived from the mob's own `Row` and clock — no cell's and no item's
    /// numbers compute it. (`items::rest_seat` borrows `Gait` for the same reason and names it.)
    Mob,
}

/// A local clock, **carried** and never folded into the key: root = `origin + local`. ES's handoff
/// is explicit that one tick is not the same time in every doll (15-1,400 ticks at a sphere's edge)
/// and that fast dolls need root-clock keys; so the key is `[root, priority, id]` and a dimension's
/// time or a slowed cell is this field, read only when a caller wants a local time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Local {
    /// The root tick at which this entry's local time reads zero.
    pub origin: i32,
}

impl Local {
    /// The law's own clock: local and root are the same tick.
    pub const ROOT: Local = Local { origin: 0 };

    #[inline]
    pub const fn to_root(self, local: i64) -> i64 {
        local + self.origin as i64
    }

    #[inline]
    pub const fn from_root(self, root: i64) -> i64 {
        root - self.origin as i64
    }
}

/// Where an entry sits: its column, its priority, its id (the tie slot of the key), the generator
/// that owns it, the row that judged it, and the local clock its ticks are named in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    pub class: Class,
    pub priority: TickPriority,
    pub id: i64,
    pub owner: Generator,
    pub evidence: Evidence,
    pub local: Local,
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
    /// Another entry's crossing: a chain. Its id must come earlier in the key order.
    Prediction(u32),
}

/// A player's edit: the only footprint outside the law, and the only thing that re-derives a
/// certificate. The law's own writes are not edits — they are deterministic and declared, so an
/// entry that stands on another's write names it (`Dep::Prediction`) and the key orders them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    /// A **human player** wrote this cell. No other actor can: every generator is deterministic,
    /// and its draws are inputs the caller supplies.
    Player(BlockPos),
    /// The dimension's time jumped (a command, a different world).
    Time,
    /// The weather changed (a command, or a server that is not the law).
    Weather,
    /// An entry was re-derived and its prediction moved.
    Prediction(u32),
}

impl Dep {
    /// The bloom bit this dependency sets. A cell and its column set the *same* bit, because one
    /// cell edit can break either; the exact list behind the bloom tells them apart. `Time` and
    /// `Weather` carry none: they are one word to compare and an edit naming them is rare.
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

/// Two coordinates into two of 64 bits: two multiplies and a shift, no table, no allocation.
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
    list: Box<[Dep]>,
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
        Self { mask, list: list.into_boxed_slice() }
    }

    /// Does this edit touch what the certificate read? `false` costs one AND for a cell edit;
    /// `true` costs the AND plus a walk of the (small) exact list.
    pub fn hit(&self, edit: Edit) -> bool {
        match edit {
            Edit::Player(pos) => {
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

/// The three answers a schedule can give.
#[derive(Clone, Debug, PartialEq)]
pub enum Form<C> {
    /// No crossing inside the horizon. Nothing can happen until an edit breaks it: the answer that
    /// says *nothing*, which is a result and not a miss.
    Settled,
    /// Discrete causes, ascending, inside the horizon.
    Crossings(Box<[Crossing<C>]>),
    /// The state returns after `period` ticks and the k-th cause is `first + k*period`. The wheel
    /// materialises the first cause and then owes nothing: the law carries the phase.
    Gait { first: u64, period: u64, cause: C },
}

/// A certificate: one entry on the wheel.
#[derive(Clone, Debug)]
pub struct Certificate<C, F> {
    seat: Seat,
    form: Form<C>,
    deps: Deps,
    horizon: u64,
    derive: fn(&F) -> Self,
}

/// The kind of the event an entry carries: the key's last slot.
///
/// A tick, a priority and an id are not an identity for an *event*. One cell can owe two different
/// things on one tick — the detector rail's re-check and a timer's end, a rest's pickup delay
/// running out and its merge attempt — and two events that share the first three slots are still two
/// events. Without this slot their order is the placer's, which is not a law: a schedule, a budget
/// or a thread count would each pop a different sequence. With it, `(tick, priority, id, kind)` is
/// one array compare and every drain agrees.
pub trait Kind {
    /// The kind as the key's integer, so the whole order stays one array of `i64`.
    fn kind(&self) -> i64;
}

/// The level a sensor becomes is its kind: the daylight detector's cause is a signal, and two
/// crossings of one cell can only differ by the level they carry.
impl Kind for i32 {
    #[inline]
    fn kind(&self) -> i64 {
        *self as i64
    }
}

/// The certificate's key: `[root tick, priority, id, kind]`.
///
/// The first two slots are `ticks::SchedKey`'s. The third is the entry's own identity — where
/// Mojang's queue spends `sub_tick_order` on its own insertion counter, a certificate spends it on
/// the id its placer gave it — and the fourth is the [`Kind`] of the event it next carries. Two
/// entries claiming one tick, one priority, one id and one kind are one event placed twice, which is
/// the placer's defect, not the key's.
pub type CertKey = [i64; 4];

impl<C, F> Certificate<C, F> {
    /// Nothing happens inside the horizon. This is the proof that an undisturbed world needs no
    /// wake-up, and it is stored so that the *emptiness* has an owner and a dependency set.
    pub fn nothing(seat: Seat, deps: Deps, horizon: u64, derive: fn(&F) -> Self) -> Self {
        Self { seat, form: Form::Settled, deps, horizon, derive }
    }

    /// Discrete crossings, ascending. `debug_assert`s the order: a generator that hands them over
    /// unsorted has a bug, not a variant.
    pub fn new(
        seat: Seat,
        crossings: Box<[Crossing<C>]>,
        deps: Deps,
        horizon: u64,
        derive: fn(&F) -> Self,
    ) -> Self {
        debug_assert!(
            crossings.windows(2).all(|w| w[0].at <= w[1].at),
            "a certificate's crossings are ascending"
        );
        debug_assert!(crossings.iter().all(|c| c.at <= horizon), "a crossing lies inside the horizon");
        let form = if crossings.is_empty() { Form::Settled } else { Form::Crossings(crossings) };
        Self { seat, form, deps, horizon, derive }
    }

    /// A cycle: the state returns every `period` ticks. The wheel fires `first` once and then owes
    /// zero wake-ups; the period is a fact of the cycle, and the deps are what an edit must break
    /// to end it.
    ///
    /// A period of zero is **refused in every profile**, not only under `cfg(debug_assertions)`.
    /// This is not a tidy-up: `phase_of` takes `(t - first) % period`, so a zero period is a
    /// division by zero, and a guard that a release build does not contain leaves the shipped law
    /// holding the one form it cannot answer. The claim is that a period is a *positive* number of
    /// ticks — an amplifier that zeroes `base >> amplifier` fires every tick, which is no period at
    /// all, and such a site is `Certificate::nothing` (see `effects::period_derived`).
    pub fn gait(
        seat: Seat,
        deps: Deps,
        horizon: u64,
        derive: fn(&F) -> Self,
        first: u64,
        period: u64,
        cause: C,
    ) -> Self {
        assert!(period > 0, "a period is a positive number of ticks");
        debug_assert!(first <= horizon, "the cycle's first cause lies inside the horizon");
        Self { seat, form: Form::Gait { first, period, cause }, deps, horizon, derive }
    }

    pub fn seat(&self) -> Seat {
        self.seat
    }

    pub fn class(&self) -> Class {
        self.seat.class
    }

    pub fn form(&self) -> &Form<C> {
        &self.form
    }

    pub fn is_settled(&self) -> bool {
        matches!(self.form, Form::Settled)
    }

    /// A cycle that never settles: the state returns every [`Certificate::period`] ticks.
    pub fn is_gait(&self) -> bool {
        matches!(self.form, Form::Gait { .. })
    }

    pub fn period(&self) -> Option<u64> {
        match self.form {
            Form::Gait { period, .. } => Some(period),
            _ => None,
        }
    }

    /// Where in the cycle a tick sits: `0` at the first cause. A skip of `k*period` lands on the
    /// same phase; any other skip lands on a phase the law can still name.
    pub fn phase_of(&self, t: u64) -> Option<u64> {
        match self.form {
            Form::Gait { first, period, .. } => Some(if t <= first { 0 } else { (t - first) % period }),
            _ => None,
        }
    }

    /// The first tick this entry asks the wheel for: its first crossing, its gait's first cause, or
    /// [`u64::MAX`] for a settled entry (which therefore never comes due).
    pub fn first_tick(&self) -> u64 {
        match &self.form {
            Form::Settled => u64::MAX,
            Form::Crossings(list) => list.first().map_or(u64::MAX, |c| c.at),
            Form::Gait { first, .. } => *first,
        }
    }

    /// The canonical key, [`CertKey`]: `[root tick, priority, id, kind]`.
    ///
    /// The tick is a **root-clock** tick: the claim is computed in the entry's own `local` clock
    /// and converted here, so two entries that are simultaneous in root time sort together even
    /// when their doll clocks differ (15-1,400 ticks at a sphere's edge). A local transform is
    /// never folded into the key. The kind is the next event's ([`Kind`]), so an entry that spends
    /// one crossing and is re-placed sorts by the event it now owes.
    pub fn key(&self) -> CertKey
    where
        C: Kind,
    {
        let first = self.first_tick();
        // A settled entry never comes due, and `u64::MAX` must not wrap into a small tick.
        let root = if first == u64::MAX {
            i64::MAX
        } else {
            self.seat.local.to_root(first as i64)
        };
        // A settled entry has no cause, so no kind: the root slot has already said it never sorts
        // due, and nothing can tie behind `i64::MAX`.
        let kind = match &self.form {
            Form::Settled => 0,
            Form::Crossings(list) => list.first().map_or(0, |c| c.cause.kind()),
            Form::Gait { cause, .. } => cause.kind(),
        };
        [root, self.seat.priority as i64, self.seat.id, kind]
    }

    pub fn horizon(&self) -> u64 {
        self.horizon
    }

    /// The discrete crossings. Empty for a settled entry, and empty for a gait: a cycle is not a
    /// list, so ask [`Certificate::next_at_or_after`] or [`Certificate::causes_until`].
    pub fn crossings(&self) -> &[Crossing<C>] {
        match &self.form {
            Form::Crossings(list) => list,
            Form::Settled | Form::Gait { .. } => &[],
        }
    }

    /// The causes inside `[0, until)`, whatever the form: a settled certificate yields none, a gait
    /// yields its phases up to `until`. The expansion a caller uses when it needs the events.
    pub fn causes_until(&self, until: u64) -> Vec<Crossing<C>>
    where
        C: Copy,
    {
        let mut out: Vec<Crossing<C>> =
            self.crossings().iter().copied().filter(|c| c.at < until).collect();
        if let Form::Gait { first, period, cause } = self.form {
            if first < until {
                let n = (until - 1 - first) / period + 1;
                out.extend((0..n).map(|k| Crossing { at: first + k * period, cause }));
            }
        }
        out
    }

    pub fn deps(&self) -> &Deps {
        &self.deps
    }

    /// The first cause at or after `t`. For a gait this is `first + k*period` for the smallest `k`
    /// that reaches `t`: the phase, not a list.
    pub fn next_at_or_after(&self, t: u64) -> Option<Crossing<C>>
    where
        C: Copy,
    {
        match self.form {
            Form::Settled => None,
            Form::Crossings(ref list) => list.iter().copied().find(|c| c.at >= t),
            Form::Gait { first, period, cause } => {
                if t > self.horizon {
                    return None;
                }
                // The phase's forward form is the clock's, asked in root ticks: the count at `t` is
                // `t - first`, and the next cause is that count's next wake. One arithmetic, not a
                // second division written here in the wheel's own words.
                let since = t.saturating_sub(first);
                debug_assert!(since <= i64::MAX as u64 && period <= i64::MAX as u64, "a law tick fits i64");
                let next = crate::basis::clock::next_wake(since as i64, period as i64)?;
                Some(Crossing { at: first + next as u64, cause })
            }
        }
    }

    /// Nothing fires before `t`. A settled entry settles; a listed one settles until its first
    /// crossing; a **gait never does** — a clock keeps firing, which is why it answers with a
    /// phase rather than with silence.
    pub fn settles_by(&self, t: u64) -> bool {
        if t > self.horizon {
            return false;
        }
        match self.form {
            Form::Settled => true,
            Form::Crossings(ref list) => list.first().is_none_or(|c| c.at >= t),
            Form::Gait { .. } => false,
        }
    }

    /// The state at `t` is named by the entry, whether that is silence, a list, or a phase.
    pub fn predicts_through(&self, t: u64) -> bool {
        t <= self.horizon
    }

    /// Does this entry survive an edit? Only the dependency set is consulted.
    pub fn survives(&self, edit: Edit) -> bool {
        !self.deps.hit(edit)
    }

    /// Re-derivation is the same computation, not a copy of it: the entry holds the call.
    pub fn re_derive(&self, facts: &F) -> Self {
        (self.derive)(facts)
    }

    pub fn same_prediction(&self, other: &Self) -> bool
    where
        C: PartialEq,
    {
        self.seat == other.seat
            && self.horizon == other.horizon
            && self.deps == other.deps
            && self.form == other.form
    }

    /// The same claim in a **wider alphabet**: one calendar can then hold two generators' turns
    /// without either generator knowing the other exists.
    ///
    /// A wheel is `Wheel<C, F>`, so a column per [`Class`] is not enough to put a cell's machine and
    /// a mob's cadence in one calendar: the cause type itself has to be the world's, not the
    /// generator's. `widen` is the whole of the conversion — one map over the form, with the seat,
    /// the dependencies and the horizon moving across unchanged, because they are facts about *when*
    /// and *what it reads*, and not about which generator wrote them.
    ///
    /// `F` is dropped, and that is the point rather than a loss: an entry stores only its deriver,
    /// so the wider entry stores the wider deriver. `wrap` injects the narrow cause into the wider
    /// alphabet and `derive` is the wider alphabet's re-deriver — it must be the function that
    /// unwraps the wide facts and calls the generator again, or an edit's wake would re-derive a
    /// claim into the narrow alphabet and lose it.
    ///
    /// The key is unchanged, so a widened entry sorts where it sorted. Two generators whose kinds
    /// collide in the key's last slot cannot collide on the wheel either, because a kind is only
    /// ever compared inside one column.
    pub fn widen<D, G>(
        self,
        wrap: fn(C) -> D,
        derive: fn(&G) -> Certificate<D, G>,
    ) -> Certificate<D, G>
    where
        C: Copy,
    {
        let form = match self.form {
            Form::Settled => Form::Settled,
            Form::Crossings(list) => Form::Crossings(
                list.iter().map(|c| Crossing { at: c.at, cause: wrap(c.cause) }).collect(),
            ),
            Form::Gait { first, period, cause } => Form::Gait { first, period, cause: wrap(cause) },
        };
        Certificate { seat: self.seat, form, deps: self.deps, horizon: self.horizon, derive }
    }
}

impl<C: Copy, F> Certificate<C, F> {
    /// Hand this entry's causes to the engine's own schedule, so it enters the cascade through the
    /// queue that already exists. A gait hands over **one** tick — its next phase — because
    /// draining a cycle's future is the poll the phase replaces.
    pub fn as_scheduled<'a>(
        &'a self,
        pos: BlockPos,
        order: &'a mut SubTickCounter,
    ) -> impl Iterator<Item = ScheduledTick<C>> + 'a {
        let until = if self.is_gait() {
            self.first_tick().saturating_add(1)
        } else {
            self.horizon.saturating_add(1)
        };
        self.causes_until(until).into_iter().map(move |c| ScheduledTick {
            kind: c.cause,
            pos,
            trigger_tick: c.at as i64,
            priority: self.seat.priority,
            sub_tick_order: order.next(),
        })
    }
}

/// The inverted index an edit finds its certificates through: `16^3` sections of `64`-bit `4x4x4`
/// subcell masks. A lookup is one hash, one multiply and one AND per handle in that section.
#[derive(Clone, Debug, Default)]
pub struct SpaceTimeIndex {
    cells: HashMap<(i32, i32, i32), Vec<(u32, u64)>>,
    columns: HashMap<(i32, i32), Vec<u32>>,
    scalars: [Vec<u32>; 2],
}

#[inline]
fn section([x, y, z]: BlockPos) -> (i32, i32, i32) {
    (x >> 4, y >> 4, z >> 4)
}

/// The `4x4x4` subcell of a cell inside its section, as one bit of a `u64`.
#[inline]
fn subcell([x, y, z]: BlockPos) -> u64 {
    let (i, j, k) = (((x & 15) >> 2) as u32, ((y & 15) >> 2) as u32, ((z & 15) >> 2) as u32);
    1u64 << (i | (j << 2) | (k << 4))
}

impl SpaceTimeIndex {
    /// Register a handle under every cell and column it read. Two multiplies per cell, no walk.
    pub fn insert(&mut self, handle: u32, deps: &Deps) {
        for dep in deps.cells() {
            match dep {
                Dep::Cell(pos) => {
                    let entry = self.cells.entry(section(pos)).or_default();
                    match entry.iter_mut().find(|(h, _)| *h == handle) {
                        Some((_, mask)) => *mask |= subcell(pos),
                        None => entry.push((handle, subcell(pos))),
                    }
                }
                Dep::Column(x, z) => {
                    let entry = self.columns.entry((x, z)).or_default();
                    if !entry.contains(&handle) {
                        entry.push(handle);
                    }
                }
                Dep::Time => self.scalars[0].push(handle),
                Dep::Weather => self.scalars[1].push(handle),
                Dep::Prediction(_) => {}
            }
        }
    }

    /// The handles an edit wakes: the section's masks ANDed with the cell's subcell bit, the
    /// column's list, and the scalar lists. O(1) per handle, no allocation of its own.
    pub fn hit(&self, edit: Edit, out: &mut Vec<u32>) {
        out.clear();
        match edit {
            Edit::Player(pos) => {
                let bit = subcell(pos);
                if let Some(handles) = self.cells.get(&section(pos)) {
                    for (handle, mask) in handles {
                        if mask & bit != 0 {
                            out.push(*handle);
                        }
                    }
                }
                if let Some(handles) = self.columns.get(&(pos[0], pos[2])) {
                    out.extend_from_slice(handles);
                }
            }
            Edit::Time => out.extend_from_slice(&self.scalars[0]),
            Edit::Weather => out.extend_from_slice(&self.scalars[1]),
            Edit::Prediction(_) => {}
        }
        // A cell hits its own entry twice — once as a cell, once as its column. One handle, one
        // wake-up: the index answers in place order, so sorting is the dedupe.
        out.sort_unstable();
        out.dedup();
    }
}

/// The class-major calendar: one sorted column of handles per [`Class`], drained in class order
/// and then in canonical key order, plus the [`SpaceTimeIndex`] that wakes a handle on an edit.
///
/// The index only narrows (to a `4x4x4` subcell); [`Wheel::wake`] then asks each candidate
/// its own [`Deps`], so the returned list is exact and nothing is assumed changed.
#[derive(Clone, Debug)]
pub struct Wheel<C, F> {
    /// One slot per placed entry, never removed: the handle is the slot.
    slots: Vec<Option<Certificate<C, F>>>,
    /// The slots no entry holds. A released handle lands here and the next [`Wheel::place`] fills
    /// it, so a spent slot comes back instead of the table growing with every machine that ever
    /// was: the slot table is the *live* set, not the set of everything that has ever been placed.
    free: Vec<u32>,
    /// Handles in class order, each column sorted by the entry's canonical key.
    columns: [Vec<u32>; Class::COLUMNS],
    /// Gaits whose first cause has fired: zero wake-ups until an edit reaches them.
    resting: Vec<u32>,
    index: SpaceTimeIndex,
    wakes: u64,
    fired: u64,
    looked: u64,
    consulted: u64,
}

impl<C, F> Default for Wheel<C, F> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C, F> Wheel<C, F> {
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            columns: std::array::from_fn(|_| Vec::new()),
            resting: Vec::new(),
            index: SpaceTimeIndex::default(),
            wakes: 0,
            fired: 0,
            looked: 0,
            consulted: 0,
        }
    }

    /// Place an entry: a slot, a place in its class's column, and its deps in the index. The
    /// returned handle is the way an edit names it.
    ///
    /// A released slot is filled before a fresh one is appended ([`Wheel::release`]), so the handle
    /// table holds the live entries and not the history of them; a wheel that has only ever placed
    /// still hands out `0, 1, 2 …`, which is why a handle is a position and never an identity.
    pub fn place(&mut self, entry: Certificate<C, F>) -> u32
    where
        C: Kind,
    {
        self.install(None, entry).expect("a free or fresh handle")
    }

    /// Put a claim in a slot that already exists, under its own handle: the key, the column, the
    /// kind and the dependencies all move to the new claim, and the handle does not.
    ///
    /// This is the wheel's install verb, and [`Wheel::renew`] is it applied to a re-derivation. It
    /// exists because a *timer* is one entry whose end moves: a second trigger replaces the pending
    /// end rather than being refused a slot (`schedule_turn`'s first-wins rule is the jar's block
    /// tick queue, not a row's `until`), and a cancelled end must leave nothing behind to fire.
    pub fn replace(&mut self, handle: u32, entry: Certificate<C, F>) -> bool
    where
        C: Kind,
    {
        self.install(Some(handle), entry).is_some()
    }

    /// The install both verbs above are: a handle lands in its column at its key, its deps in the
    /// index and its entry in its slot. `slot` is the handle the claim keeps, or `None` for a free or
    /// fresh one; a handle nobody placed is refused rather than silently inserted.
    fn install(&mut self, slot: Option<u32>, entry: Certificate<C, F>) -> Option<u32>
    where
        C: Kind,
    {
        let handle = match slot {
            Some(handle) if self.entry(handle).is_some() => handle,
            Some(_) => return None,
            None => self.free.pop().unwrap_or_else(|| { self.slots.push(None); self.slots.len() as u32 - 1 }),
        };
        let (key, class) = (entry.key(), entry.class());
        self.index.insert(handle, entry.deps());
        self.slots[handle as usize] = Some(entry);
        self.unlink(handle);
        let at = self.insert_at(class.column(), key);
        self.columns[class.column()].insert(at, handle);
        Some(handle)
    }

    /// Take a handle out of every column and out of the resting list, wherever its claim had put it.
    fn unlink(&mut self, handle: u32) {
        for column in &mut self.columns {
            column.retain(|h| *h != handle);
        }
        self.resting.retain(|h| *h != handle);
    }

    /// Take an entry off the wheel: its column, its resting list, and its slot. The handle returns
    /// to the free list, so the slot of a machine whose block is gone is the next machine's.
    ///
    /// The index is not walked: a stale subcell bit names a handle the entry's own [`Deps`] then
    /// reject ([`Wheel::wake`] drops a handle whose slot is empty), so a release costs its column
    /// membership and nothing per section — the same reason [`Wheel::renew`] only ever widens it.
    pub fn release(&mut self, handle: u32) -> bool {
        let Some(slot) = self.slots.get_mut(handle as usize) else {
            return false;
        };
        if slot.take().is_none() {
            return false;
        }
        self.unlink(handle);
        self.free.push(handle);
        true
    }

    fn key_of(&self, handle: u32) -> CertKey
    where
        C: Kind,
    {
        self.slots[handle as usize].as_ref().map_or([i64::MAX; 4], |e| e.key())
    }

    /// Where a key goes in a class's column. A linear scan rather than a binary search because the
    /// key of a handle lives in the slot table, not in the column: the column holds handles, so a
    /// comparison needs the table and the borrow checker wants the two apart.
    fn insert_at(&self, column: usize, key: CertKey) -> usize
    where
        C: Kind,
    {
        let handles = &self.columns[column];
        let mut at = 0;
        while at < handles.len() && self.key_of(handles[at]) <= key {
            at += 1;
        }
        at
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn entry(&self, handle: u32) -> Option<&Certificate<C, F>> {
        self.slots.get(handle as usize)?.as_ref()
    }

    pub fn column(&self, class: Class) -> impl Iterator<Item = u32> + '_ {
        self.columns[class.column()].iter().copied()
    }

    /// Does this column hold a turn? One `is_empty`, whatever the world has in it.
    ///
    /// The world asks this before it reads a column, and the answer is why a world that spawns no
    /// mob reads two columns a tick and not three: iterating an empty collection is not work, so a
    /// world with no mob does not drain the mob column and its [`Wheel::consulted`] says so. The
    /// count of columns read stays a statement about the world's shape, not about the number of
    /// entries — this test is O(1) and never materialises an entry, so it cannot be a scan.
    pub fn holds(&self, class: Class) -> bool {
        !self.columns[class.column()].is_empty()
    }

    pub fn resting(&self) -> &[u32] {
        &self.resting
    }

    /// The edit-triggered wake-ups this wheel has done. The number that decides 10^9 bots: an
    /// undisturbed world must keep this at zero.
    pub fn wakes(&self) -> u64 {
        self.wakes
    }

    /// The causes that fired. An undisturbed world of gaits keeps this at one per gait.
    pub fn fired(&self) -> u64 {
        self.fired
    }

    /// The entries the wheel had to **materialise** to answer a due question: one per entry that
    /// came due, and nothing for the entries that did not.
    ///
    /// This is the number [`Wheel::wakes`] cannot be. `wakes` counts edit-driven re-derivations, so
    /// a driver that walked every entry every tick and tested each one's form itself would still
    /// report zero wakes — silence bought by scanning. `looked` is what such a driver cannot hide:
    /// it is `entries × ticks` for a scan and `causes` for the wheel, so a zero-wake-up claim that
    /// also pins `looked` is a claim about the *shape* of the work, not about the absence of an
    /// edit.
    pub fn looked(&self) -> u64 {
        self.looked
    }

    /// The columns read: one per [`Wheel::due_class`] call, so a world that asks once per phase per
    /// tick reads exactly that many and no more. Work that grows with the number of phases, never
    /// with the number of entries.
    pub fn consulted(&self) -> u64 {
        self.consulted
    }

    /// The wake-up an edit buys: the index's candidates, filtered by each entry's own deps, so the
    /// list is exact. One hash, one multiply and one AND per candidate handle; nothing else moves.
    pub fn wake(&mut self, edit: Edit) -> Vec<u32> {
        let mut hit = Vec::new();
        self.index.hit(edit, &mut hit);
        hit.retain(|h| self.slots[*h as usize].as_ref().is_some_and(|e| !e.survives(edit)));
        self.wakes += hit.len() as u64;
        hit
    }

    /// The entries due at `now`, class-major then canonical key: the only work an undisturbed
    /// world does. A gait fires its **first** cause once and then rests — no further due events,
    /// ever, until an edit wakes it. A settled entry never comes due. A list entry fires every
    /// crossing up to `now` and keeps the rest in its slot.
    pub fn due(&mut self, now: u64) -> Vec<(Class, Crossing<C>)>
    where
        C: Copy + Kind,
    {
        let mut out: Vec<(Class, Crossing<C>)> = Vec::new();
        for class in Class::ALL {
            for c in self.due_class(class, now, usize::MAX) {
                out.push((class, c));
            }
        }
        out
    }

    /// One column, drained to `now`, for at most `cap` causes. This is the world's own question —
    /// `ServerLevel.tick` asks it once per phase, and the jar's cap (`MAX_TICKS_PER_TICK`) is a
    /// property of the *queue*, so it is `cap` here and not a world-wide budget.
    ///
    /// A cause the cap could not reach stays owed in its slot and in its column, exactly as
    /// `LevelChunkTicks` leaves `triggerTick > gameTime` queued for the next tick; its key is still
    /// `<= now`, so the next drain reaches it first.
    ///
    /// An entry whose crossings are spent becomes [`Form::Settled`] and leaves its column: it owes
    /// nothing, and its slot is free for [`Wheel::renew`] to fill again. That is what keeps a
    /// machine that re-schedules itself from costing a slot per turn.
    pub fn due_class(&mut self, class: Class, now: u64, cap: usize) -> Vec<Crossing<C>>
    where
        C: Copy + Kind,
    {
        let mut out = Vec::new();
        self.due_class_into(class, now, cap, &mut out);
        out
    }

    /// The same drain into a caller's buffer, so a world's tick reuses one allocation instead of
    /// buying two per tick. `out` is cleared first: it is the answer, not an accumulation.
    pub fn due_class_into(&mut self, class: Class, now: u64, cap: usize, out: &mut Vec<Crossing<C>>)
    where
        C: Copy + Kind,
    {
        self.consulted += 1;
        out.clear();
        let column = class.column();
        if cap == 0 {
            return;
        }
        // Everything due at `now` or earlier: a sentinel past every event this tick can hold.
        let at = self.insert_at(column, [now as i64, i64::MAX, i64::MAX, i64::MAX]);
        let due: Vec<u32> = self.columns[column].drain(..at).collect();
        let mut unvisited: Vec<u32> = Vec::new();
        let mut i = 0;
        while i < due.len() {
            if out.len() >= cap {
                unvisited.extend_from_slice(&due[i..]);
                break;
            }
            let handle = due[i];
            i += 1;
            self.looked += 1;
            let form = match self.slots[handle as usize].as_ref() {
                Some(entry) => entry.form().clone(),
                None => continue,
            };
            match form {
                Form::Settled => {}
                Form::Gait { first, cause, .. } => {
                    out.push(Crossing { at: first, cause });
                    self.resting.push(handle);
                    self.fired += 1;
                }
                Form::Crossings(list) => {
                    let mut keep = Vec::new();
                    for c in list {
                        if c.at <= now && out.len() < cap {
                            out.push(c);
                            self.fired += 1;
                        } else {
                            keep.push(c);
                        }
                    }
                    let slot = self.slots[handle as usize].as_mut().expect("a live slot");
                    if keep.is_empty() {
                        slot.form = Form::Settled;
                        slot.horizon = 0;
                    } else {
                        slot.form = Form::Crossings(keep.into_boxed_slice());
                    }
                    // A kept entry's next crossing is past `now`, so its key sorts after every
                    // entry the cap left unvisited: the two re-insertions cannot collide.
                    let owed = slot.first_tick() != u64::MAX;
                    let key = slot.key();
                    if owed {
                        let at = self.insert_at(column, key);
                        self.columns[column].insert(at, handle);
                    }
                }
            }
        }
        for handle in unvisited.into_iter().rev() {
            self.columns[column].insert(0, handle);
        }
    }

    /// Re-derive an entry from its facts and put it back where its new key belongs. The handle
    /// never changes, so a machine that re-schedules itself every period costs **one slot**, not one
    /// per period, and an edit's wake reaches the same handle the claim was placed under.
    ///
    /// This is the wheel's other verb, and the one an edit uses: `wake` says what the edit reached,
    /// `renew` says what that entry now claims. It reads `false` for a handle that was never placed.
    ///
    /// The dependency set may have moved, and the index is only ever *widened* — a stale subcell bit
    /// is a candidate the entry's own deps then reject, which is why the index can narrow with one
    /// AND and still be exact. Rebuilding it would cost a walk of every section it sits in, to buy
    /// back an AND.
    pub fn renew(&mut self, handle: u32, facts: &F) -> bool
    where
        C: Kind,
    {
        let Some(fresh) = self.slots.get(handle as usize).and_then(Option::as_ref).map(|e| e.re_derive(facts))
        else {
            return false;
        };
        self.replace(handle, fresh)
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

/// `DaylightDetectorBlock` as an entry on the wheel: the ticks at which the sensor's signal
/// changes. The value is not stored and nothing polls it — `crate::redstone::daylight` already
/// answers the signal for a tick, and this module answers *when* the answer changes by bisecting
/// that exact function, so the certificate and the cell law cannot disagree.
pub mod daylight {
    use super::*;
    use crate::redstone::daylight::update_signal_strength;

    /// What the sensor reads, and where the entry stops being valid.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Facts {
        pub seat: Seat,
        pub pos: BlockPos,
        pub sky_brightness: i32,
        pub inverted: bool,
        pub phase: Phase,
        /// The first tick the prediction covers (placement, or the tick of the last edit).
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
    /// cannot change inside the interval. Exact because the value is monotone there.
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

    /// Compute the entry: the changes after `from`, up to `horizon`.
    ///
    /// The law's signal is monotone on each side of `sun_angle = 180°`, so the horizon is cut there
    /// and each half is bisected: the cost is `changes × log2(horizon)`, never `horizon`. A
    /// prediction covers **at most one turn** of the phase; past it the horizon stops, because the
    /// blend pulls toward `2π` and the cosine starts falling again.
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
            // `inverted`, a dark sky, and a phase past its turn are constant in time: nothing will
            // happen, and that emptiness is the answer.
            return Certificate::nothing(facts.seat, deps, horizon, derive);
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
        Certificate::new(facts.seat, crossings.into_boxed_slice(), deps, horizon, derive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(from: u64, horizon: u64) -> daylight::Facts {
        daylight::Facts {
            seat: SEAT,
            pos: [3, 64, 7],
            sky_brightness: 6,
            inverted: false,
            phase: Phase { start_deg: 0.0, step_deg: 0.25 },
            from,
            horizon,
        }
    }

    /// The identity row every test entry is placed with: sensor column, normal priority, the
    /// daylight generator as owner, the certificate table as evidence, the law's own clock.
    pub(super) const SEAT: Seat = Seat {
        class: Class::Sensor,
        priority: TickPriority::Normal,
        id: 7,
        owner: Generator::Daylight,
        evidence: Evidence { table: Table::Certificate, row: 1 },
        local: Local::ROOT,
    };

    fn seat(class: Class, id: i64) -> Seat {
        Seat { class, id, ..SEAT }
    }

    fn clock(id: i64, first: u64, period: u64) -> Certificate<i32, daylight::Facts> {
        Certificate::gait(
            seat(Class::Gait, id),
            Deps::of(&[Dep::Cell([1, 64, 1]), Dep::Cell([3, 64, 1])]),
            10_000,
            daylight::derive as fn(&daylight::Facts) -> Certificate<i32, daylight::Facts>,
            first,
            period,
            15,
        )
    }

    #[test]
    fn the_bloom_rejects_a_stranger_with_one_and_and_never_lies() {
        let deps = Deps::of(&[Dep::Cell([1, 2, 3]), Dep::Column(4, 5), Dep::Time, Dep::Weather]);
        assert!(deps.hit(Edit::Player([1, 2, 3])), "the cell itself");
        assert!(deps.hit(Edit::Player([4, 90, 5])), "a cell of the column, any y");
        assert!(!deps.hit(Edit::Player([1, 9, 3])), "same column as a cell dep, but not the cell");
        assert!(!deps.hit(Edit::Player([0, 0, 0])), "a stranger");
        assert!(deps.hit(Edit::Time) && deps.hit(Edit::Weather));
        assert!(!deps.hit(Edit::Prediction(0)));
    }

    #[test]
    fn nothing_is_a_result() {
        let quiet = daylight::derive(&daylight::Facts { inverted: true, ..facts(0, 1000) });
        assert!(quiet.is_settled() && quiet.settles_by(1000));
        assert_eq!(quiet.crossings().len(), 0);
        assert_eq!(quiet.first_tick(), u64::MAX, "a settled entry never comes due");
        let dark = daylight::derive(&daylight::Facts { sky_brightness: 0, ..facts(0, 1000) });
        assert!(dark.is_settled());
    }

    #[test]
    fn a_gait_fires_once_and_then_owes_nothing() {
        let gate = clock(1, 2, 4);
        assert!(gate.is_gait() && !gate.is_settled());
        assert_eq!(gate.period(), Some(4));
        assert_eq!(gate.crossings(), &[] as &[Crossing<i32>], "a cycle is not a list");
        assert_eq!(gate.next_at_or_after(0), Some(Crossing { at: 2, cause: 15 }));
        assert_eq!(gate.next_at_or_after(5), Some(Crossing { at: 6, cause: 15 }));
        assert_eq!(gate.next_at_or_after(7), Some(Crossing { at: 10, cause: 15 }));
        assert_eq!(gate.phase_of(2), Some(0));
        assert_eq!(gate.phase_of(6), Some(0), "skipping one period lands on the same phase");
        assert!(!gate.settles_by(0) && !gate.settles_by(9_999), "a clock keeps firing");
        assert!(gate.predicts_through(9_999) && !gate.predicts_through(10_001));
        assert_eq!(gate.causes_until(10).len(), 2);

        // The wheel: the first cause is real and fires once; after that nothing at all.
        let mut wheel: Wheel<i32, daylight::Facts> = Wheel::new();
        let sentinel = daylight::derive(&daylight::Facts { sky_brightness: 0, ..facts(0, 100) });
        wheel.place(clock(1, 2, 4));
        wheel.place(sentinel);
        assert_eq!(wheel.due(0).len(), 0);
        let first = wheel.due(2);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].1, Crossing { at: 2, cause: 15 });
        for now in 3..10_000 {
            assert!(wheel.due(now).is_empty(), "a gait owes no wake-up at {now}");
        }
        assert_eq!(wheel.resting().len(), 1, "the gait rests");
        assert_eq!(wheel.wakes(), 0, "an undisturbed world wakes nothing");
    }

    #[test]
    fn an_edit_wakes_by_lookup_and_the_count_is_per_handle() {
        let mut wheel: Wheel<i32, daylight::Facts> = Wheel::new();
        let a = daylight::derive(&facts(0, 2000));
        let b = daylight::derive(&daylight::Facts { pos: [40, 64, 40], ..facts(0, 2000) });
        let ha = wheel.place(a);
        let hb = wheel.place(b);
        assert_ne!(ha, hb);
        // Two multiplies and one AND per handle: an edit outside both is one lookup, no wakes.
        assert!(wheel.wake(Edit::Player([0, 0, 0])).is_empty());
        assert_eq!(wheel.wakes(), 0);
        // An edit inside one wakes exactly that handle; the other is untouched.
        assert_eq!(wheel.wake(Edit::Player([3, 64, 7])), vec![ha]);
        assert_eq!(wheel.wake(Edit::Player([40, 70, 40])), vec![hb]);
        assert_eq!(wheel.wakes(), 2);
        // The index is the coarse filter; the deps answer. A cell in the same 4x4x4 subcell but a
        // different column is a candidate the deps reject.
        assert!(wheel.wake(Edit::Player([3, 64, 6])).is_empty(), "same subcell, a different column");
        // The scalars are declared by the sensor, so they wake both entries.
        assert_eq!(wheel.wake(Edit::Time).len(), 2);
    }

    /// The wheel's second verb: an entry re-derived **in place**, under the same handle. A machine
    /// that re-schedules itself costs one slot, and an edit's wake reaches the handle the claim was
    /// placed under rather than a fresh one nobody is holding.
    #[test]
    fn a_renewed_entry_keeps_its_handle_and_moves_its_claim() {
        let mut wheel: Wheel<i32, daylight::Facts> = Wheel::new();
        let handle = wheel.place(daylight::derive(&facts(0, 2000)));
        assert_eq!(wheel.len(), 1);
        assert_eq!(wheel.wake(Edit::Player([3, 64, 7])), vec![handle], "its own cell");

        // The same claim re-derived at another cell and at another phase.
        let moved = daylight::Facts {
            pos: [60, 70, 60],
            phase: Phase { start_deg: 180.0, step_deg: 0.25 },
            ..facts(0, 2000)
        };
        let before = wheel.entry(handle).expect("a placed entry").first_tick();
        assert!(wheel.renew(handle, &moved));
        let after = wheel.entry(handle).expect("a placed entry").first_tick();
        assert_eq!(wheel.len(), 1, "a renewal does not buy a slot");
        assert_eq!(wheel.wake(Edit::Player([60, 70, 60])), vec![handle], "the new cell");
        assert!(wheel.wake(Edit::Player([3, 64, 7])).is_empty(), "the old cell is not a dep");
        assert_ne!(after, before, "the key follows the claim");
        assert_eq!(wheel.wakes(), 2, "one wake before the renewal, one after");

        // A handle nobody placed is not an entry, and renewing it is not a silent insert.
        assert!(!wheel.renew(9, &moved));
        assert_eq!(wheel.len(), 1);
    }

    /// An entry that has said everything it owes leaves its column and its slot says so: `first_tick`
    /// is [`u64::MAX`], so the next question about it is answered without touching it. Renewing it
    /// puts it back — the same slot, a new claim. (A **gait** is not this: it fires its first cause
    /// and keeps its phase, which is why it costs nothing yet is never "spent".)
    #[test]
    fn a_spent_entry_owes_nothing_and_its_slot_can_be_filled_again() {
        let mut wheel: Wheel<i32, daylight::Facts> = Wheel::new();
        let once = Certificate::new(
            seat(Class::Cell, 1),
            Box::new([Crossing { at: 2, cause: 15 }]),
            Deps::of(&[Dep::Cell([1, 64, 1])]),
            10_000,
            daylight::derive as fn(&daylight::Facts) -> Certificate<i32, daylight::Facts>,
        );
        let handle = wheel.place(once);
        assert_eq!(wheel.due(1), vec![], "not yet");
        assert_eq!(wheel.due_class(Class::Cell, 2, usize::MAX).len(), 1, "the turn");
        let spent = wheel.entry(handle).expect("a placed entry");
        assert_eq!(spent.first_tick(), u64::MAX, "a spent entry never comes due");
        assert_eq!(wheel.due(3), vec![], "and the wheel does not look at it again");
        assert!(wheel.renew(handle, &facts(0, 2000)), "the slot is not dead");
        assert_ne!(wheel.entry(handle).expect("a placed entry").first_tick(), u64::MAX);
        assert_eq!(wheel.len(), 1, "still one slot");
    }

    /// The jar's cap belongs to the queue, so it is one column's cap: what the cap could not reach
    /// stays owed, and the next drain reaches it first. `looked` is the entries actually
    /// materialised — the number a driver that tested every entry every tick could not keep down.
    #[test]
    fn the_cap_defers_the_excess_and_looked_counts_only_what_was_materialised() {
        let mut wheel: Wheel<i32, daylight::Facts> = Wheel::new();
        for id in 0..5 {
            wheel.place(clock(id, 4, 4));
        }
        assert_eq!(wheel.due_class(Class::Gait, 3, 16).len(), 0, "nothing due");
        assert_eq!(wheel.looked(), 0, "and nothing was even looked at");
        assert_eq!(wheel.consulted(), 1);

        let capped = wheel.due_class(Class::Gait, 4, 2);
        assert_eq!(capped.len(), 2, "the cap bounds the causes");
        assert_eq!(wheel.looked(), 2, "two entries, not five");
        let rest = wheel.due_class(Class::Gait, 5, 16);
        assert_eq!(rest.len(), 3, "the excess waited a tick, exactly as the queue defers it");
        assert_eq!(wheel.looked(), 5);
        assert_eq!(wheel.fired(), 5, "each gait fired its first cause once");
        assert_eq!(wheel.wakes(), 0, "no edit reached the wheel");
    }

    #[test]
    fn a_pattern_of_cycles_is_a_least_common_multiple() {
        let a = clock(1, 2, 4);
        let b = clock(2, 1, 6);
        let gcd = |mut x: u64, mut y: u64| {
            while y != 0 {
                let t = y;
                y = x % y;
                x = t;
            }
            x
        };
        let carried = |a: u64, b: u64| a / gcd(a, b) * b;
        assert_eq!(carried(a.period().unwrap(), b.period().unwrap()), 12);
        assert_eq!(carried(4, 4), 4);
        assert_eq!(carried(3, 5), 15);
    }
}

/// The grid the rows cannot cover: the certificate against the scan over every shape of phase,
/// sky and window. The table pins eleven cases; this pins eight hundred and ten, and the horizon
/// rule with them (a prediction reaches the requested tick or the turn's end, never less).
#[cfg(test)]
mod grid {
    use super::daylight::*;
    use super::tests::SEAT;
    use super::*;

    fn cases() -> Vec<Facts> {
        let mut out = Vec::new();
        let seat = Seat { class: Class::Sensor, id: 0, ..SEAT };
        for sky in [0, 1, 2, 3, 6, 10, 15, 20, -3] {
            for inv in [false, true] {
                for (start, step) in [
                    (0.0f32, 0.25f32), (0.0, 1.0), (0.0, 45.0), (0.0, 0.7),
                    (200.0, 0.5), (90.0, 7.0), (179.5, 0.25), (350.0, 3.0), (359.0, 0.5),
                ] {
                    for (from, horizon) in [(0u64, 2000u64), (0, 100), (500, 600), (0, 12), (3000, 4000)] {
                        out.push(Facts {
                            seat, pos: [0, 64, 0], sky_brightness: sky, inverted: inv,
                            phase: Phase { start_deg: start, step_deg: step }, from, horizon,
                        });
                    }
                }
            }
        }
        out
    }

    /// The scan: every tick of the certificate's horizon, one evaluation each.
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
            let turn = f.phase.t_of_deg(360.0).floor() as u64;
            let want = f.horizon.min(turn);
            if cert.horizon() != want && !f.inverted && f.sky_brightness > 0 && want > f.from {
                bad += 1;
            }
            if cert.crossings() != scan(&f, cert.horizon()).as_slice() {
                bad += 1;
            }
        }
        assert_eq!(bad, 0, "{bad} bad");
    }
}

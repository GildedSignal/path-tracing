//! A place in the world hurts you at a rate. One driver, one row per source.
//!
//! Seven sources exist in 26.2 and the law wrote each where Mojang's class tree put it: a cell
//! walk (`core::inside_block` → `ContactDamage`), a grounded step (`core::step_on_block`), a
//! counter (`core::server_freeze_step`), an air clock (`breath::tick_air`), a world event
//! (`ServerResourceEvent::FellOutOfWorld`), a collision (`elytra::fly_into_wall_damage`) — and
//! suffocation only as a predicate with no damage attached. They are one behaviour: *the body
//! occupies somewhere, the somewhere asks for an amount*.
//!
//! What differs between them is three things, and each is a field of the row:
//!
//! - **the condition** — one bit of [`Exposure::sources`], set by whoever owns the fact. The cell
//!   walk, the counters and the collision test stay with the state that holds them; this file
//!   owns only what each fact *costs*.
//! - **the amount and the damage type** — taken from the crate where the crate already tabulates
//!   it (`ContactDamage::raw_amount`/`exhaustion` through `core::Hit::contact`) and where it
//!   applies it (`elytra::fly_into_wall_damage`, `core.rs`'s `FellOutOfWorld`), stated here once
//!   where the crate states it nowhere reachable.
//! - **which ticks it may land on** — `every`: 0 hands the timing to the shared hurt window, and
//!   `n` asks only on world ticks that are multiples of `n`. The window is the only counter the
//!   pipeline needs, and it already exists: a per-tick source therefore hurts one hit in **ten**
//!   ticks, not one per tick (`core::window`: above 10 remaining ticks the same amount is refused).
//!
//! Nothing here re-implements the pipeline. [`ask`] calls `core::hurt` for six rows and, for
//! `out_of_world`, the window plus the health debit — because that damage type bypasses armour,
//! resistance and invulnerability, creative included (`core.rs` `FellOutOfWorld`).
//!
//! **Nothing is polled.** [`due`] is the schedule: the earliest tick the body's presence may land a
//! hit on, computed forward from the window and the row's period, and empty when nothing is
//! present. Its certificate is the body's presence in the cell, and it needs no invalidation
//! machinery because it stores nothing: a move, an edit of the cell and death are all changes to its
//! inputs, and the caller re-derives. Between two due ticks nothing runs. [`ask`] stays the cause
//! handler, and firing it early changes nothing — the window refuses the same ticks either way,
//! which is what makes the schedule safe to add rather than a second rule.
//!
//! The window's own quantity is the rate: its counter must fall to 10 before the same amount lands
//! again, so a per-tick source hurts one hit in **ten** ticks, not one per tick. A body that leaves
//! the cell and re-enters does not get a hit earlier — the deadline is the body's, never the dwell
//! time's (`left-and-re-entered-early` in `data/env_damage_schedule.tsv`, and the agreement test
//! that makes [`due`] the inverse of the gate rather than a second copy of it).
//!
//! Every amount is joined to its provenance in `tests/data/env_damage.tsv`, and the witness
//! (`tests/env_damage_witness.rs`) fails if a cited path does not exist.

use crate::core::{window, Hit};
use crate::{ContactDamage, HurtCooldown, PlayerState};

/// The seven sources the body's place in the world hurts it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// `CactusBlock.entityInside`, on a crossing.
    Cactus,
    /// `MagmaBlock.stepOn`, `GroundedContact`, while not stepping carefully.
    HotFloor,
    /// `Entity.isInWall` / `LivingEntity.baseTick`, every tick. No applying site yet: the crate
    /// has the predicate (`core.rs` `collides_with_suffocating_block`) and the damage nowhere.
    InWall,
    /// `Entity.checkBelowWorld`, below the minimum Y less 64.
    OutOfWorld,
    /// `LivingEntity.handleFallFlyingCollisions`, on a collided glide tick.
    FlyIntoWall,
    /// The air clock's fire, `breath::tick_air`.
    Drown,
    /// `isFullyFrozen` on the fortieth world tick.
    Freeze,
}

impl Source {
    /// One bit each, so a tick's exposure and its outcome are one `u8` and witnessable as a mask.
    pub const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// An amount and the damage type it carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Damage {
    /// A contact the crate tabulates: `core::Hit::contact` brings the amount, the exhaustion and
    /// the fire/armour/fall flags together (`world.rs` `ContactDamage`).
    Contact(ContactDamage),
    /// A damage type the crate states nowhere reachable, so it is stated here, once.
    Type { amount: f32, exhaustion: f32 },
    /// The horizontal speed a glide lost on a collision. `elytra::fly_into_wall_damage` holds the
    /// `(pre - post) * 10 - 3` rule and its `> 0 || NaN` gate; the flags below are the ones
    /// `core.rs` applies it with.
    WallDrop { exhaustion: f32 },
}

impl Damage {
    /// The hit this row asks for, or `None` when the source's own gate refuses this tick (the
    /// glide did not lose enough speed).
    fn hit(self, wall: Option<(f64, f64)>) -> Option<Hit> {
        match self {
            Damage::Contact(contact) => Some(Hit::contact(contact)),
            Damage::Type { amount, exhaustion } => Some(plain(amount, exhaustion)),
            Damage::WallDrop { exhaustion } => {
                let (pre, post) = wall?;
                // `core.rs` applies this row as `Hit { amount, fall: false, ..Hit::FALL }`, so
                // armour does not apply here. A damage type's data file is not in the tree and
                // this row's witness has armour 0, where the two readings cannot differ.
                let hit = Hit { amount: 0.0, fire: false, armor: false, effects: true, fall: false, exhaustion };
                crate::elytra::fly_into_wall_damage(true, pre, post).map(|amount| Hit { amount, ..hit })
            }
        }
    }
}

/// A damage type with no bypass tag: armour, resistance and protection all apply, nothing burns,
/// and the fall term is off. The two contacts this table uses come through `Hit::contact` and never
/// reach this helper. `in_wall`, `drown` and `freeze` have no applying site in the crate at all, so
/// for those three these flags are the row's own reading of a normal damage type, and no witness
/// here can separate them from a bypassing one.
fn plain(amount: f32, exhaustion: f32) -> Hit {
    Hit { amount, fire: false, armor: true, effects: true, fall: false, exhaustion }
}

/// One row: which source, what one accepted hit carries, when it may land, and where it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rate {
    pub source: Source,
    pub damage: Damage,
    /// `0`: the shared window alone decides. `n`: ask only on world ticks that are multiples of it.
    pub every: i32,
    /// The window and the health debit alone, with no armour, resistance or invulnerability stage
    /// in between. Only `out_of_world` sets it (`core.rs` `FellOutOfWorld`).
    pub window_only: bool,
}

/// The table. The order is the order the sources ask within one tick, and it is the order the jar
/// runs them in: the base-tick rules first (in the wall, then air), then `aiStep`'s freeze clock,
/// then the cell walk of the move, then the two events.
pub const RATES: [Rate; 7] = [
    Rate { source: Source::InWall, damage: Damage::Type { amount: 1.0, exhaustion: 0.0 }, every: 0, window_only: false },
    Rate { source: Source::Drown, damage: Damage::Type { amount: crate::breath::DROWN_DAMAGE, exhaustion: 0.0 }, every: 0, window_only: false },
    Rate { source: Source::Freeze, damage: Damage::Type { amount: 1.0, exhaustion: 0.0 }, every: 40, window_only: false },
    Rate { source: Source::Cactus, damage: Damage::Contact(ContactDamage::Cactus), every: 0, window_only: false },
    Rate { source: Source::HotFloor, damage: Damage::Contact(ContactDamage::HotFloor), every: 0, window_only: false },
    Rate { source: Source::OutOfWorld, damage: Damage::Type { amount: crate::player::death::FELL_OUT_OF_WORLD, exhaustion: 0.0 }, every: 0, window_only: true },
    Rate { source: Source::FlyIntoWall, damage: Damage::WallDrop { exhaustion: 0.0 }, every: 0, window_only: false },
];

/// What the body is exposed to this tick: one bit per source, set by whoever owns the fact, plus
/// the two numbers a row cannot know on its own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Exposure {
    /// The sources whose condition holds this tick, OR'd out of [`Source::bit`].
    pub sources: u8,
    /// `handleFallFlyingCollisions`: `(pre, post)` horizontal speed when the glide collided.
    pub wall: Option<(f64, f64)>,
    /// The world tick (`Entity.tickCount`), read only by a row with `every`.
    pub tick: i32,
}

/// One tick of every environment source.
///
/// Returns `(asked, landed)`: `asked` is the mask of rows whose condition and period were met and
/// whose own gate allowed a request, `landed` the mask of those the pipeline accepted. The two
/// differ exactly where the shared window refused, which is the rate the behaviour is about.
///
/// This is the *cause*, not the poll: a caller schedules [`due`] and fires this when the cause
/// arrives. Firing it off-schedule changes nothing, because the window refuses the same ticks
/// either way — that is what makes the schedule safe to add.
pub fn ask(s: &mut PlayerState, exposure: Exposure) -> (u8, u8) {
    let (mut asked, mut landed) = (0u8, 0u8);
    for row in RATES {
        let bit = row.source.bit();
        if exposure.sources & bit == 0 { continue; }
        if row.every != 0 && exposure.tick % row.every != 0 { continue; }
        let Some(hit) = row.damage.hit(exposure.wall) else { continue };
        asked |= bit;
        let accepted = if row.window_only { window_only(s, hit.amount) } else { crate::core::hurt(s, hit) };
        if accepted { landed |= bit; }
    }
    (asked, landed)
}

/// The hurt window (`core::window`) read as a **deadline** rather than as a gate: it accepts while
/// `remaining_ticks <= 10`, and that counter falls by one a tick until 0, so the first tick it
/// accepts is the crossing of 10. An amount larger than `last_raw_hit` takes the excess at once,
/// so it is due now. This is the inverse of the gate, not a second copy of it: the witness
/// (`the_schedule_agrees_with_the_window`) walks every cooldown state and requires the first tick
/// `ask` lands to be the tick this names.
pub fn next_hit(cooldown: &HurtCooldown, now: i32, amount: f32) -> i32 {
    if cooldown.remaining_ticks <= 10 || amount > cooldown.last_raw_hit { now }
    else { now + cooldown.remaining_ticks - 10 }
}

/// The first tick at or after `at` that a row with `every` may ask on (`every = 0` is any tick).
fn on_beat(at: i32, every: i32) -> i32 {
    if every == 0 { at } else { at + (every - at.rem_euclid(every)) % every }
}

/// The schedule: the earliest tick at which the body's presence may land a hit, and the mask of
/// rows that become due then. `None` when nothing is present or the body is dead.
///
/// **The certificate is the body's presence in the cell**, and this is a pure function of it and of
/// the body's window — so there is nothing stored to invalidate: any move (which changes the mask,
/// and for a cell walk is what re-runs the row), an edit that changes the cell (which changes the
/// mask) and death (which empties it) are all just inputs changing, and the caller re-derives.
/// The empty answer is the certificate: nothing can happen until something breaks it.
///
/// Between two due ticks nothing runs, and the quantity is the window's, so the crossings of a
/// per-tick source are ten ticks apart, not one. A body that leaves the cell and re-enters does
/// **not** get a hit earlier: the deadline is a property of the body's window, never of the time
/// spent in the cell (the witness's `left-and-re-entered-early` row).
pub fn due(s: &PlayerState, exposure: Exposure) -> Option<(i32, u8)> {
    if s.health <= 0.0 { return None; }
    let mut best: Option<(i32, u8)> = None;
    for row in RATES {
        let bit = row.source.bit();
        if exposure.sources & bit == 0 { continue; }
        let Some(hit) = row.damage.hit(exposure.wall) else { continue };
        let at = on_beat(next_hit(&s.hurt_cooldown, exposure.tick, hit.amount), row.every);
        best = Some(match best {
            Some((tick, mask)) if tick < at => (tick, mask),
            Some((tick, mask)) if tick == at => (tick, mask | bit),
            _ => (at, bit),
        });
    }
    best
}

/// `ServerResourceEvent::FellOutOfWorld`: the window, then the health debit, with no armour,
/// resistance, invulnerability or absorption stage in between. False when the window refused.
fn window_only(s: &mut PlayerState, amount: f32) -> bool {
    if s.health <= 0.0 { return false; }
    let Some(debit) = window(&mut s.hurt_cooldown, amount) else { return false };
    s.health = (s.health - debit).max(0.0);
    true
}

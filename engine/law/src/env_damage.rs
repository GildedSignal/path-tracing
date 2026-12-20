//! A place in the world hurts you at a rate. One driver, one row per source.
//!
//! Six sources, each written where Mojang's class tree put it: a cell walk
//! (`core::inside_block` → `ContactDamage`), a grounded step (`core::step_on_block`), a counter
//! (`core::server_freeze_step`), an air clock (`breath::tick_air`), a world event
//! (`ServerResourceEvent::FellOutOfWorld`) and a collision (`elytra::fly_into_wall_damage`). They
//! are one behaviour: *the body occupies somewhere, the somewhere asks for an amount* — a [`Rate`]
//! row's four columns say which somewhere, what the amount is, when it may land, and where it goes.
//! A seventh, suffocation, has a predicate and no amount and is not a row here; the table's doc
//! says why.
//!
//! Nothing here re-implements the pipeline. [`ask`] calls `core::hurt` for five rows and, for
//! `out_of_world`, the window plus the health debit. The contact the move made
//! (`core::Effect::contact`) arrives as [`Exposure::contact`]: it is the cell walk's own request, so
//! it lands in the cell walk's place in the order — as its row where the table keeps one (`cactus`,
//! `hot_floor`), and through `Hit::contact` where it keeps none. `Entity.baseTick`'s fire clock is
//! not here: `core::server_tick` lands it before this table runs, where the base tick runs it.
//!
//! **The chain has a caller now: `core::server_tick`.** It runs one server tick — the movement
//! tick, then the breath clock, the effect book, the freeze counter, this table for the tick's
//! requests, and the resources — in the order `ServerPlayer.doTick` runs them, and it hands the
//! `every` column the tick count it reads (`Entity.tickCount`, raised by
//! `ServerLevel.tickNonPassenger` before every body's tick). What is still missing is the
//! *skipping*: a `calendar::Wheel` entry (class: the body's presence; key: the body; invalidated
//! by any move, an edit inside its box, death) would let a quiet body owe zero evaluations. That
//! is a schedule over this driver, not a second statement of the rate, and it is the wheel's job
//! (`jobs/yarn-ball/pipeline.md`).
//!
//! Every amount is joined to its provenance in `tests/data/env_damage.tsv`, and the witness
//! (`tests/env_damage_witness.rs`) fails if a cited path does not exist.

use crate::basis::clock;
use crate::core::{window, Hit};
use crate::{ContactDamage, PlayerState};

/// A damage type with no bypass tag: armour, resistance and protection all apply, nothing burns,
/// and the fall term is off. The contacts this table uses come through `Hit::contact` and never
/// reach it. `drown` and `freeze` have no applying site in the crate at all, so for those two these
/// flags are the row's own reading of a normal damage type, and no witness here can separate them
/// from a bypassing one.
const NORMAL: Hit = Hit { amount: 0.0, fire: false, armor: true, effects: true, fall: false, exhaustion: 0.0 };

/// The six sources the body's place in the world hurts it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// `CactusBlock.entityInside`, on a crossing.
    Cactus,
    /// `MagmaBlock.stepOn`, `GroundedContact`, while not stepping carefully.
    HotFloor,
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

    /// The row the table keeps for a contact the cells asked for, where it keeps one. Two block
    /// hooks are rows here (`CactusBlock.entityInside`, `MagmaBlock.stepOn`); the rest
    /// (`InFire`, `Campfire`, `SweetBerryBush`) are their own amount, and `core::hurt` prices them
    /// without a row. `OnFire` is not here at all: it is `Entity.baseTick`'s own request, which
    /// `core::server_tick` lands where the base tick runs it, before this table's first row.
    pub fn of(contact: ContactDamage) -> Option<Self> {
        match contact {
            ContactDamage::Cactus => Some(Self::Cactus),
            ContactDamage::HotFloor => Some(Self::HotFloor),
            _ => None,
        }
    }
}

/// What one accepted landing carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Damage {
    /// A contact the crate tabulates: `Hit::contact` brings the amount, the exhaustion and the
    /// fire/armour/fall flags together (`world.rs` `ContactDamage`).
    Contact(ContactDamage),
    /// A damage type the crate states nowhere reachable, so it is stated here, once.
    Fixed(Hit),
    /// The horizontal speed a glide lost on a collision. `elytra::fly_into_wall_damage` holds the
    /// `(pre - post) * 10 - 3` rule and its `> 0 || NaN` gate; only the exposure can price this row.
    Drop,
}

impl Damage {
    /// The hit this row asks for, or `None` when the source's own gate refuses this tick (the
    /// glide did not lose enough speed).
    fn hit(self, wall: Option<(f64, f64)>) -> Option<Hit> {
        match self {
            Damage::Contact(contact) => Some(Hit::contact(contact)),
            Damage::Fixed(hit) => Some(hit),
            // `core.rs` applies this row as `Hit { amount, fall: false, ..Hit::FALL }`, so armour
            // does not apply here. A damage type's data file is not in the tree, so its exhaustion
            // is this row's own reading (0.0, the witness's `wall` row), and this row's witness has
            // armour 0, where the two readings cannot differ.
            Damage::Drop => Some(Hit { amount: crate::elytra::fly_into_wall_damage(true, wall?.0, wall?.1)?, armor: false, ..NORMAL }),
        }
    }
}

/// One row: which source, what one accepted hit carries, when it may land, and where it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rate {
    pub source: Source,
    /// One [`Hit`]: the crate's contact table through `Hit::contact`, a damage type it states
    /// nowhere reachable (stated here, once), or the amount only the exposure knows.
    pub damage: Damage,
    /// The clock's phase: `0` fires at every count, `n` only on the world ticks that are multiples
    /// of it ([`clock::in_phase`]). The shared window is the only counter the pipeline needs and it
    /// already exists, so a per-tick row still lands one hit in **ten** ticks, not one per tick
    /// (`core::window`: above 10 remaining ticks the same amount is refused).
    pub every: i32,
    /// The window and the health debit alone, with no armour, resistance, invulnerability or
    /// absorption stage in between, creative included. Only `out_of_world` sets it, because that
    /// damage type bypasses them all (`core.rs` `FellOutOfWorld`).
    pub window_only: bool,
}

/// The table. The order is the order the sources ask within one tick, and it is the order the jar
/// runs them in: `Entity.baseTick`'s void (`checkBelowWorld@213-217`, after the fire clock),
/// `LivingEntity.baseTick`'s air clock (`@206-396`), the glide collision inside `travel`
/// (`handleFallFlyingCollisions@66-70`), the cell walk of the move (`LivingEntity.aiStep@620-638`,
/// `applyEffectsFromBlocks`), and the freeze clock that closes `aiStep` (`@697-768`).
///
/// `in_wall` is not a row. The crate has the predicate (`collides_with_suffocating_block`, the
/// client push-out) and no amount anywhere; no table names it and nothing in the tree can judge
/// it, so it was unwitnessed law sitting where it looked witnessed (principles 15 and 27). A
/// capture in the `oracles/1.9a` shape with the case's block swapped for a suffocating one is the
/// row that would bring it back, and it would also settle the damage type's flags.
pub const RATES: [Rate; 6] = [
    Rate { source: Source::OutOfWorld, damage: Damage::Fixed(Hit { amount: crate::player::death::FELL_OUT_OF_WORLD, ..NORMAL }), every: 0, window_only: true },
    Rate { source: Source::Drown, damage: Damage::Fixed(Hit { amount: crate::breath::DROWN_DAMAGE, ..NORMAL }), every: 0, window_only: false },
    Rate { source: Source::FlyIntoWall, damage: Damage::Drop, every: 0, window_only: false },
    Rate { source: Source::Cactus, damage: Damage::Contact(ContactDamage::Cactus), every: 0, window_only: false },
    Rate { source: Source::HotFloor, damage: Damage::Contact(ContactDamage::HotFloor), every: 0, window_only: false },
    Rate { source: Source::Freeze, damage: Damage::Fixed(Hit { amount: 1.0, ..NORMAL }), every: 40, window_only: false },
];

/// What the body is exposed to this tick: one bit per source, set by whoever owns the fact — the
/// cell walk, the counters and the collision test stay with the state that holds them — plus the
/// two numbers a row cannot know on its own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Exposure {
    /// The sources whose condition holds this tick, OR'd out of [`Source::bit`].
    pub sources: u8,
    /// The contact the cells asked for this tick (`core::Effect::contact`, `stepOn` and
    /// `entityInside`): the move's own request, so it lands with the cell walk's rows. A request
    /// the table names is its row; one it does not name is priced by `Hit::contact`.
    pub contact: Option<ContactDamage>,
    /// `handleFallFlyingCollisions`: `(pre, post)` horizontal speed when the glide collided.
    pub wall: Option<(f64, f64)>,
    /// The world tick (`Entity.tickCount`), read only by a row with `every`.
    pub tick: i32,
}

/// One tick of every environment source.
///
/// Returns `(asked, landed)`: `asked` is the mask of rows whose condition and period were met and
/// whose own gate allowed a request, `landed` the mask of those the pipeline accepted. The two
/// differ exactly where the shared window refused, which is the rate the behaviour is about. A
/// contact with no row is not in either mask — it is not a row — and its outcome is the state's.
///
/// This is the *cause*, not the poll: a caller schedules [`clock::next_wake`] and fires this when
/// the cause arrives. Firing it off-schedule changes nothing, because the window refuses the same
/// ticks either way — that is what makes the schedule safe to add.
pub fn ask(s: &mut PlayerState, exposure: Exposure) -> (u8, u8) {
    // The cells' request joins the mask where the table names it, and is priced by `Hit::contact`
    // where it does not, so one call answers the whole tick.
    let mut sources = exposure.sources;
    let mut unnamed = None;
    if let Some(contact) = exposure.contact {
        match Source::of(contact) {
            Some(row) => sources |= row.bit(),
            None => unnamed = Some(contact),
        }
    }
    let (mut asked, mut landed) = (0u8, 0u8);
    // A contact the table does not name is not a row, but it keeps its place in the order: the cell
    // walk's (`FireBlock`'s `in_fire`, a campfire, a berry bush), which runs after the glide
    // collision and before the freeze clock that closes `aiStep` (`LivingEntity.aiStep@620-638`).
    let contact_at = RATES.iter().position(|row| row.source == Source::Freeze).unwrap_or(RATES.len());
    for (i, row) in RATES.into_iter().enumerate() {
        if i == contact_at { if let Some(contact) = unnamed { crate::core::hurt(s, Hit::contact(contact)); } }
        let bit = row.source.bit();
        if sources & bit == 0 || !clock::in_phase(exposure.tick, row.every) { continue; }
        let Some(hit) = row.damage.hit(exposure.wall) else { continue };
        asked |= bit;
        let accepted = if row.window_only { window_only(s, hit.amount) } else { crate::core::hurt(s, hit) };
        if accepted { landed |= bit; }
    }
    if contact_at == RATES.len() { if let Some(contact) = unnamed { crate::core::hurt(s, Hit::contact(contact)); } }
    (asked, landed)
}

/// `ServerResourceEvent::FellOutOfWorld`: the window, then the health debit, with no armour,
/// resistance, invulnerability or absorption stage in between. False when the window refused.
pub(crate) fn window_only(s: &mut PlayerState, amount: f32) -> bool {
    if s.health <= 0.0 { return false; }
    let Some(debit) = window(&mut s.hurt_cooldown, amount) else { return false };
    s.health = (s.health - debit).max(0.0);
    true
}

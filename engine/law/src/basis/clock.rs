//! `clock`: one integer recurrence, and the readings the law takes of it.
//!
//! The recurrence is `n <- n * mul + add`, pinned to the width on the way out. Everything temporal in
//! the law is that recurrence read one of four ways, plus a rate the count gives it: a value that
//! **cools** onto a pin does nothing when it gets there; a value that **crosses** fires on the tick
//! it reaches the bound and lands there; a count that is **in phase** fires where it already is, on
//! the multiples of a period it does not own; and a crossing whose step is the count's **rate**
//! reads its value off the count instead of stepping it.
//!
//! - **the value** ([`Step`]): just the number after the step, saturating at the width. A charge that
//!   rides on an item, a grindstone eating enchantments, mending turning experience into damage.
//! - **the cool** ([`Cooldown`]): a step toward a pin that stops on the pin and fires nothing. The
//!   negative grace a cooldown needs (an effect duration of `-1`, a fire count given `-20`).
//! - **the crossing** ([`Crossing`]): a step that fires on the tick it reaches the bound and lands
//!   there. A food timer, a drown timer, a shulker lid.
//! - **the skip** ([`next_wake`]): the same recurrence asked for its `k = Δt` face — the first count
//!   at or after `n` that a phase fires on. The wheel's forward form; [`in_phase`] is the skip asked
//!   at the count it is already on.
//!
//! Which reading a field wants is the field's, so the readings are the types and a row is one
//! `const` of the reading its owner picked. What they share is the step, which is why they are one
//! module: `step` used to be its own, and it was the same recurrence — the same `n * mul + add` with
//! the same width as its bound — differing only in which face it read. A module cannot be a
//! primitive because it is not the other module.
//!
//! `mul` is 1 in every reading but the value's: a cool and a crossing are additive, and the skip's
//! period is the step. The general `mul` is what an amount owed does (the anvil's `2n + 1`, mending's
//! `owed * factor`), and it is the same recurrence, not a second one.

/// A value that cools toward a pin: it steps while it is on the near side and stops on the pin.
/// Nothing fires, and a value already past the pin stays — the negative grace a cooldown needs
/// (an infinite effect duration of `-1`, a fire count given a grace of `-20`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cooldown { pub step: i32, pub pin: i32 }

impl Cooldown {
    /// One tick of cooling.
    #[inline]
    pub fn cool(self, n: &mut i32) { if *n > self.pin { *n += self.step; } }
}

/// A value stepping to a bound: on the tick it reaches the bound it reports the crossing and lands
/// on `land`. An integer counter lands back on its start (`0`); a float ramp lands on the bound
/// itself, which is why the landing is a parameter and not a rule of the type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing<T> { pub step: T, pub at: T, pub land: T }

impl<T: Copy + Default + PartialOrd + std::ops::Add<Output = T>> Crossing<T> {
    /// The next value and whether this step reached the bound. A value that overshoots lands on the
    /// bound rather than one step past it, so the caller's sweep sees an exact `land`; the sign of
    /// the step, against the type's own zero, is the direction of the test.
    #[inline]
    pub fn next(self, value: T) -> (T, bool) {
        let next = value + self.step;
        let reached = if self.step > T::default() { next >= self.at } else { next <= self.at };
        (if reached { self.land } else { next }, reached)
    }
}

impl Crossing<i32> {
    /// One tick of a counter that owns its value: it steps, and on reaching `at` it lands and
    /// reports the crossing.
    #[inline]
    pub fn tick(self, n: &mut i32) -> bool { let (next, fired) = self.next(*n); *n = next; fired }
}

/// A crossing whose step is the count's rate rather than a constant: its value at `count` is
/// `rate * count`, and it fires on the first count the value reaches `at`. This is
/// [`Crossing::next`]'s value read off the count instead of stepped over ticks, and
/// [`Rate::first_count`] is the same row asked forward — a mining progress, a server break gate.
///
/// The product is not a sum: `p * n` and `n` additions of `p` are different `f32` functions
/// (they disagree on 95.8 % of 5,160 sampled progresses, and the summed form breaks
/// `obsidian-hand-ground` one tick late), so the count is bisected on the product, never summed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rate { pub rate: f32, pub at: f32 }

impl Rate {
    /// The crossing's value at `count`; the count is a tick difference and may be negative, which
    /// is a value below the rate's start, not a wrap.
    #[inline]
    fn value(self, count: f32) -> f32 { self.rate * count }

    /// The value at an `i32` count, as the server's arming keeps it.
    #[inline]
    pub fn progress(self, count: i32) -> f32 { self.value(count as f32) }

    /// The first count `n >= 1` whose value reaches `self.at`, bisected on the product. `None` when
    /// the rate does not move, or cannot reach the bound within the law's tick (`u64`).
    #[inline]
    pub fn first_count(self) -> Option<u64> {
        if !(self.value(1.0) > self.value(0.0)) || !(self.value(u64::MAX as f32) >= self.at) { return None; }
        let (mut lo, mut hi) = (1u64, u64::MAX);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.value(mid as f32) >= self.at { hi = mid } else { lo = mid + 1 }
        }
        Some(lo)
    }
}

/// The width every step is pinned to on its way out of the `i64` it grows in.
pub const SATURATED: i32 = i32::MAX;

/// One step of an amount: `owed * mul + add`, taken in `i64`, pinned to `SATURATED`. The value face
/// of the recurrence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub mul: i64,
    pub add: i64,
}

impl Step {
    /// `AnvilMenu.calculateIncreasedRepairCost` @0-15: `min(2n + 1, i32::MAX)`.
    pub const RIDE: Self = Self { mul: 2, add: 1 };

    pub fn once(self, owed: i64) -> i32 {
        (owed * self.mul + self.add).clamp(0, i64::from(SATURATED)) as i32
    }

    /// The step applied `times` times: `GrindstoneMenu.removeNonCursesFrom` @35-57 loops
    /// `enchantments.size()` times from 0, so `RIDE` there reaches `2^k - 1` before it saturates.
    pub fn times(self, owed: i32, times: u32) -> i32 {
        (0..times).fold(owed, |now, _| self.once(i64::from(now)))
    }
}

/// The summed charge: a step with `mul = 1`, `clamp(base + add, 0, i32::MAX)` in `i64`
/// (`AnvilMenu.createResult` @854-865, `lload` then `ldc2_w 2147483647L` then `Mth.clamp`).
pub fn sum(base: i64, add: i32) -> i32 {
    Step { mul: 1, add: i64::from(add) }.once(base)
}

/// A periodic crossing: true on the ticks where the owner's count is a multiple of `period`.
/// Nothing is stepped and nothing is owned: the count belongs to whoever keeps it (a fire counter,
/// a game tick, an effect's remaining duration), and `period <= 0` fires every tick.
///
/// This is [`next_wake`] asked at the count it is already on: the forward form is the rule, and
/// "does it fire now" is the case where the next wake is the count itself.
#[inline]
pub const fn in_phase(n: i32, period: i32) -> bool {
    matches!(next_wake(n as i64, period as i64), Some(m) if m == n as i64)
}

/// The forward form: the next count at or after `n` on which the phase fires, which is `Some(n)`
/// when it fires at `n` itself. `None` only when the next firing does not fit the law's tick
/// (`i64`, the type of the key's first slot) -- never for a phase that recurs, because a phase
/// always recurs. `period <= 0` (an interval an amplifier zeroed) fires at every count, so its next
/// firing is the count it is on.
///
/// This is the wheel's `next_wake`: an entry's `first + k*period` is this arithmetic on the count
/// since `first`, so `certificate::Certificate::next_at_or_after` asks the clock rather than
/// dividing a second time in its own words.
#[inline]
pub const fn next_wake(n: i64, period: i64) -> Option<i64> {
    if period <= 0 {
        return Some(n);
    }
    match n.rem_euclid(period) {
        0 => Some(n),
        off => n.checked_add(period - off),
    }
}

/// A periodic row: the first tick it lands on, the spacing after that, and the tick it stops at
/// (exclusive; [`NEVER`] for a row that does not stop). An item's move gait, its merge cadence and an
/// effect's fire are this row with different numbers; its landings are [`next_wake`] counted from
/// `first`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Period { pub first: i32, pub every: i32, pub ends: i32 }

/// The end of a row that never stops: no tick is past it.
pub const NEVER: i32 = i32::MAX;

impl Period {
    pub const fn new(first: i32, every: i32) -> Self { Self { first, every, ends: NEVER } }

    /// The row on `origin`'s phase whose first landing is the first at or after `now`.
    pub fn after(origin: i32, every: i32, now: i32) -> Self { Self::new(Self::new(origin, every).at(now), every) }

    /// The first landing at or after `now`: the skip, asked from `first`.
    pub fn at(&self, now: i32) -> i32 {
        next_wake(i64::from(now - self.first), i64::from(self.every)).map_or(NEVER, |n| self.first + n as i32)
    }

    /// It lands on `now`, before the row ends.
    pub fn fires(&self, now: i32) -> bool { now < self.ends && self.at(now) == now }

    /// Re-time the row: its next landing is the first one at or after `now` on the new spacing.
    pub fn retime(&mut self, every: i32, now: i32) { *self = Self { ends: self.ends, ..Self::after(self.first, every, now) } }

    /// Every landing, for a witness to read.
    pub fn offsets(&self) -> impl Iterator<Item = i32> + '_ {
        let (mut next, every, ends) = (self.first, self.every, self.ends);
        std::iter::from_fn(move || {
            if next >= ends { return None; }
            let at = next;
            next += every;
            Some(at)
        })
    }
}

/// The cooldowns: `LivingEntity.noJumpDelay` and `invulnerableTime` (baseTick), `Player.jumpTriggerTime`
/// (aiStep @0-14), `LocalPlayer.sprintTriggerTime` (aiStep @0-14): -1 a tick while positive.
pub const COOLDOWN: Cooldown = Cooldown { step: -1, pin: 0 };
/// `Goal.reducedTickDelay`: a goal that does not need an update every tick keeps its interval at
/// `Mth.positiveCeilDiv(period, 2)` — half of it, and never below zero.
#[inline]
pub const fn reduced(period: i32) -> i32 { if period <= 0 { 0 } else { (period + 1) / 2 } }
/// `FoodData.tick`'s timer while saturated at full food: heal by the saturation every 10.
pub const FOOD_SATURATED: Crossing<i32> = Crossing { step: 1, at: 10, land: 0 };
/// `FoodData.tick`'s timer at food >= 18 (heal 1) or at food 0 (starve 1): every 80.
pub const FOOD_FED: Crossing<i32> = Crossing { step: 1, at: 80, land: 0 };
/// `LivingEntity.decreaseAirSupply` / `shouldTakeDrowningDamage`: -1 a tick, at -20 a drown
/// hit and the air back to 0 (`baseTick @306`).
pub const AIR: Crossing<i32> = Crossing { step: -1, at: -20, land: 0 };

/// A lightning bolt flash cadence row (`LightningBolt`): initial life, re-light life, flash draw
/// bound, and per-tick decrement crossing below 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoltClock {
    pub initial_life: i32,
    pub relight_life: i32,
    pub flash_span: i32,
    pub step: Crossing<i32>,
}

impl BoltClock {
    #[inline]
    pub const fn decay(self, life: i32) -> (i32, bool) {
        let next = life + self.step.step;
        (next, next < 0)
    }
}

pub const LIGHTNING_BOLT: BoltClock = BoltClock {
    initial_life: 2,
    relight_life: 1,
    flash_span: 10,
    step: Crossing { step: -1, at: -1, land: -1 },
};

/// A per-cell scheduled deadline row (`LevelTicks` / `ScheduledTick`): delay and priority mapped
/// cleanly onto a canonical `(trigger_tick, priority, sub_tick_order)` drain key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellDeadline {
    pub delay: i64,
    pub priority: crate::ticks::TickPriority,
}

impl CellDeadline {
    #[inline]
    pub const fn new(delay: i64, priority: crate::ticks::TickPriority) -> Self {
        Self { delay, priority }
    }

    #[inline]
    pub const fn trigger_tick(self, now: i64) -> i64 {
        now + self.delay
    }

    #[inline]
    pub const fn sched_key(self, now: i64, sub_tick_order: i64) -> crate::ticks::SchedKey {
        [now + self.delay, self.priority as i64, sub_tick_order]
    }
}

/// World-level section random-tick cadence (`randomTickSpeed` default = 3 draws per 4096-cell section)
/// and cyclic age recurrence (`Property.cycle`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SectionCadence {
    pub draws_per_tick: u32,
    pub cells_per_section: u32,
}

impl SectionCadence {
    #[inline]
    pub const fn next_age(age: i32, values: i32) -> i32 {
        (age + 1) % values
    }
}

pub const RANDOM_TICK_CADENCE: SectionCadence = SectionCadence {
    draws_per_tick: 3,
    cells_per_section: 4096,
};

/// The step's rows, from the jar: the charge that rides on an item
/// (`AnvilMenu.calculateIncreasedRepairCost` @0-15 is `2n + 1`), the grindstone applying it once per
/// surviving enchantment (`GrindstoneMenu.removeNonCursesFrom` @35-57), the mending conversion of
/// experience into damage (`EnchantmentHelper.modifyDurabilityToRepairFromXp` @0-30 multiplies by
/// the enchantment's factor), and the anvil's summed charge (`mul = 1`, `AnvilMenu.createResult`
/// @854-865). Their rows are saturations, not ULPs, which is what separates them from `scale`.
///
/// Jar: 26.2 server (`META-INF/versions/26.2/server-26.2.jar`, sha256
/// `183c0499c5f855570ee487dd38e141a53f0121f83a0b07a3bac2d8b6698823e8`). Offsets are bytecode
/// offsets from `javap -p -c -classpath server-26.2.jar <class>`.
///
/// The value face's rows are already pinned through the crate's own surfaces
/// (`tests/charge_witness.rs` `the_step_grows_to_the_width_and_stops`, `tests/data/charge.tsv`), and
/// the skip's through `tests/clock_wheel_witness.rs` (`the_forward_form_is_the_predicate`,
/// `the_only_none_is_a_tick_that_does_not_fit`). What those two do not say, and what made `step` a
/// module of its own, is that all of it is one recurrence — so that is what is pinned here.
#[cfg(test)]
mod recurrence {
    use super::*;

    /// The **cool** is the **value** on the near side of its pin: `COOLDOWN` from a count at or
    /// above the pin walks exactly where `Step { mul: 1, add: -1 }` walks, and stops there because
    /// the value's clamp and the pin are the same bound. Past the pin they part, and that is the
    /// cooldown's whole point: a negative grace the value cannot express.
    #[test]
    fn the_cool_is_the_value_below_the_pin() {
        for start in 0..40i32 {
            let (mut cooled, mut stepped) = (start, start);
            for _ in 0..48 {
                COOLDOWN.cool(&mut cooled);
                stepped = Step { mul: 1, add: -1 }.once(i64::from(stepped));
                assert_eq!(cooled, stepped, "from {start}");
            }
        }
        let mut past = -5;
        COOLDOWN.cool(&mut past);
        assert_eq!(past, -5, "the grace holds a value already past the pin");
    }

    /// The **crossing** is the **value** plus the fire: the trajectory is the step's, pinned at the
    /// bound, and the only thing the crossing adds is the tick it reports.
    #[test]
    fn the_crossing_is_the_value_that_fires() {
        let bound = 10;
        for start in 0..bound {
            let (mut crossed, mut stepped) = (start, start);
            for _ in 0..24 {
                let fired = Crossing { step: 1, at: bound, land: bound }.tick(&mut crossed);
                stepped = Step { mul: 1, add: 1 }.once(i64::from(stepped)).min(bound);
                assert_eq!(crossed, stepped, "from {start}");
                assert_eq!(fired, stepped == bound, "the fire is the arrival");
            }
        }
    }

    /// The **skip** is the **value** iterated to the phase: `next_wake` is not a second piece of
    /// arithmetic, it is `Step { mul: 1, add: 1 }` applied the least number of times that lands on a
    /// multiple of the period — the same recurrence, asked for its `k = Δt` face instead of its sum.
    #[test]
    fn the_skip_is_the_value_repeated_to_the_phase() {
        for period in 1..17i64 {
            for n in 0..200i64 {
                let at = next_wake(n, period).expect("a phase that recurs always has a next firing");
                let walked = (0..(at - n)).fold(n as i32, |now, _| Step { mul: 1, add: 1 }.once(i64::from(now)));
                assert_eq!(i64::from(walked), at, "n {n} p {period}: {at} is reached in {} steps", at - n);
            }
        }
    }
}

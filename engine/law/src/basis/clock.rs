//! `clock`: one step toward a bound, read three ways.
//!
//! A value that **cools** onto a pin does nothing when it gets there. A value that **crosses**
//! fires on the tick it reaches the bound and lands: stepped a tick at a time ([`Crossing`]), or
//! read off the count as a rate ([`Rate`], its value the rate times the count). A count that is
//! **in phase** fires where it already is, on the multiples of a period it does not own. Which
//! reading a field wants is the field's, so the readings are the types, and a row is one `const` of
//! the reading its owner picked.
//!
//! The one thing all three share is the step: a signed rate toward a bound, compared in the step's
//! direction. That is why the bound (`at`), not the direction, is what a caller supplies.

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

impl Crossing<i32> {
    /// One tick: the value steps, and on reaching `at` it lands and reports the crossing.
    #[inline]
    pub fn tick(self, n: &mut i32) -> bool {
        *n += self.step;
        let fired = if self.step > 0 { *n >= self.at } else { *n <= self.at };
        if fired { *n = self.land; }
        fired
    }
}

impl Crossing<f32> {
    /// The next value and whether this step reached the bound. A ramp that overshoots lands on the
    /// bound rather than one step past it, so the caller's sweep sees an exact `land`.
    #[inline]
    pub fn next(self, value: f32) -> (f32, bool) {
        let next = value + self.step;
        let reached = if self.step > 0.0 { next >= self.at } else { next <= self.at };
        (if reached { self.land } else { next }, reached)
    }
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

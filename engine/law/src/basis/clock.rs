//! `clock`: one step toward a bound, read three ways.
//!
//! A value that **cools** onto a pin does nothing when it gets there. A value that **crosses**
//! fires on the tick it reaches the bound and lands. A count that is **in phase** fires where it
//! already is, on the multiples of a period it does not own. Which reading a field wants is the
//! field's, so the readings are the types, and a row is one `const` of the reading its owner picked.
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

/// A periodic crossing: true on the ticks where the owner's count is a multiple of `period`.
/// Nothing is stepped and nothing is owned: the count belongs to whoever keeps it (a fire counter,
/// a game tick, an effect's remaining duration), and `period <= 0` fires every tick.
///
/// The forward form -- ticks until the next multiple -- is deliberately not here: the count and the
/// period both belong to a caller, so asking "when does it fire next" is the caller's recurrence,
/// not this reading's. That is `calendar::Wheel`'s `next_wake`, keyed `(tick, id, kind)`.
#[inline]
pub const fn in_phase(n: i32, period: i32) -> bool { period <= 0 || n % period == 0 }

/// The cooldowns: `LivingEntity.noJumpDelay` and `invulnerableTime` (baseTick), `Player.jumpTriggerTime`
/// (aiStep @0-14), `LocalPlayer.sprintTriggerTime` (aiStep @0-14): -1 a tick while positive.
pub const COOLDOWN: Cooldown = Cooldown { step: -1, pin: 0 };
/// `FoodData.tick`'s timer while saturated at full food: heal by the saturation every 10.
pub const FOOD_SATURATED: Crossing<i32> = Crossing { step: 1, at: 10, land: 0 };
/// `FoodData.tick`'s timer at food >= 18 (heal 1) or at food 0 (starve 1): every 80.
pub const FOOD_FED: Crossing<i32> = Crossing { step: 1, at: 80, land: 0 };
/// `LivingEntity.decreaseAirSupply` / `shouldTakeDrowningDamage`: -1 a tick, at -20 a drown
/// hit and the air back to 0 (`baseTick @306`).
pub const AIR: Crossing<i32> = Crossing { step: -1, at: -20, land: 0 };

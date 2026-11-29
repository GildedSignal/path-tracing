//! `step`: one affine recurrence on an integer amount, saturating at the width it is stored in.
//!
//! `n -> min(n * mul + add, i32::MAX)`, taken in `i64`, and its repetition count. The fixed point
//! is the width, so a step never wraps and never needs a ceiling of its own: whatever reads the
//! amount afterwards is `charge`. The rows that pin it are the saturations (`2^k - 1` climbing to
//! `i32::MAX` and stopping there).
//!
//! Four users in the jar: the charge that rides on an item (`AnvilMenu
//! .calculateIncreasedRepairCost` @0-15 is `2n + 1`), the grindstone applying it once per
//! surviving enchantment (`GrindstoneMenu.removeNonCursesFrom` @35-57), the mending conversion of
//! experience into damage (`EnchantmentHelper.modifyDurabilityToRepairFromXp` @0-30 multiplies by
//! the enchantment's factor), and the anvil's summed charge (`mul = 1`, `AnvilMenu.createResult`
//! @854-865).
//!
//! It is not `scale`: `scale` sums gated factors in `f64` and has no fixed point; a step is one
//! integer recurrence whose answer is a width, and its rows are saturations, not ULPs.
//!
//! Jar: 26.2 server (`META-INF/versions/26.2/server-26.2.jar`, sha256
//! `183c0499c5f855570ee487dd38e141a53f0121f83a0b07a3bac2d8b6698823e8`). Offsets are bytecode
//! offsets from `javap -p -c -classpath server-26.2.jar <class>`.

/// The width every step is pinned to on its way out of the `i64` it grows in.
pub const SATURATED: i32 = i32::MAX;

/// One step of an amount: `owed * mul + add`, taken in `i64`, pinned to `SATURATED`.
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

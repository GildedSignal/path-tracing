//! Two worn things become one, and what the container charges for it (26.2 `AnvilMenu`,
//! `GrindstoneMenu`).
//!
//! A worn thing is a band: damage in `0..=hi`, carried by `items::Stock`. The merge is one
//! recurrence — the room left in each thing (`hi - damage`), plus the container's share of the
//! capacity, folded back into a damage. The rows that differ are the share, which maximum it
//! measures, and whether a merge that does not improve is refused.
//!
//! The charge is not a band. It is a step per thing paid for, summed, saturated to `i32`, then
//! read against two thresholds that never clamp the number: the payer's ceiling 40 and the
//! rename-only rewrite of 40 to 39. A carrier that clamped the number to the payable band would
//! make "pays 39" and "cannot pay 45" the same state, so `Stock` carries the wear and not the
//! charge (rows `COST 0 45 1` and `COST 60 1 1` are the pair that collide).
//!
//! Jar: 26.2 server (`META-INF/versions/26.2/server-26.2.jar`, sha256
//! `183c0499c5f855570ee487dd38e141a53f0121f83a0b07a3bac2d8b6698823e8`). Every offset is a bytecode
//! offset from `javap -p -c -classpath server-26.2.jar <class>`; reproduce with the rig's
//! `$Jdk\javap.exe` (`scripts/common.ps1`). No row here is a remembered constant.

use crate::items::Stock;

/// Which maximum a container measures the bonus and the fold against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    /// The first thing's own, read twice (`AnvilMenu.createResult` @349-404).
    First,
    /// The wider of the two (`GrindstoneMenu.mergeItems` @15-26).
    Wider,
}

/// One container's merge rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fuse {
    /// The share of the capacity added to the two rooms, in percent, integer division.
    pub share_percent: i32,
    pub extent: Extent,
    /// Whether a merge that does not lower the damage is refused (`AnvilMenu` @406-431) or
    /// written as computed (`GrindstoneMenu` @125-135).
    pub improve_only: bool,
}

/// `AnvilMenu.createResult` @336-431: 12% of the first thing's maximum, 2 levels.
pub const ANVIL: Fuse = Fuse { share_percent: 12, extent: Extent::First, improve_only: true };
/// `GrindstoneMenu.mergeItems` @48-135: 5% of the wider maximum, free, always written.
pub const GRINDSTONE: Fuse = Fuse { share_percent: 5, extent: Extent::Wider, improve_only: false };

/// The payer's ceiling: a level cost of this or more hands out nothing (`AnvilMenu.createResult`
/// @923-948), and a rename alone is rewritten to it (@897-915).
pub const PAYABLE: i32 = 39;

/// Two worn things become one. `wear` is the result (its `hi` is the extent the rule measured),
/// `charge` the levels the merge itself costs, `refused` the anvil's "no improvement".
pub fn fuse(a: Stock, b: Stock, rule: Fuse) -> (Stock, i32, bool) {
    let hi = match rule.extent { Extent::First => a.hi, Extent::Wider => a.hi.max(b.hi) };
    let room = (a.hi - a.amount) + (b.hi - b.amount) + hi * rule.share_percent / 100;
    let merged = Stock::new((hi - room).clamp(0, hi), 0, hi);
    if !rule.improve_only {
        return (merged, 0, false);
    }
    let wrote = merged.amount < a.amount;
    (if wrote { merged } else { a }, if wrote { 2 } else { 0 }, !wrote)
}

/// The material repair: units of `min(damage, max/4)` come out of the wear band, one level each,
/// at most `supply` of them. `None` when the first unit is empty (`AnvilMenu.createResult`
/// @178-219 refuse, @223-255 the loop).
pub fn repair_units(wear: Stock, supply: i32) -> Option<(Stock, i32)> {
    let unit = |damage: i32| damage.min(wear.hi / 4);
    if unit(wear.amount) <= 0 {
        return None;
    }
    let (mut damage, mut units) = (wear.amount, 0);
    while units < supply && unit(damage) > 0 {
        damage -= unit(damage);
        units += 1;
    }
    Some((Stock { amount: damage, ..wear }, units))
}

/// `AnvilMenu.calculateIncreasedRepairCost` @0-15: `min(2n + 1, i32::MAX)`, doubled in `i64` so
/// the growth saturates instead of wrapping. One step rides on the item after a real merge.
pub fn increased_repair_cost(cost: i32) -> i32 {
    let doubled = i64::from(cost) * 2 + 1;
    doubled.min(i64::from(i32::MAX)) as i32
}

/// The same step once per surviving enchantment (`GrindstoneMenu.removeNonCursesFrom` @35-71 loops
/// `enchantments.size()` times, from 0).
pub fn increased_repair_cost_n(cost: i32, times: u32) -> i32 {
    (0..times).fold(cost, |step, _| increased_repair_cost(step))
}

/// One enchantment pair merged (`AnvilMenu.createResult` @511-532 equal levels gain one, else the
/// higher wins; @656-671 clamped to the enchantment's ceiling; @682-711 the charge is
/// `anvil_cost * level`, halved and floored at 1 when the sacrifice is an enchanted book).
pub fn merge_enchant(level_a: i32, level_b: i32, max_level: i32, anvil_cost: i32, from_book: bool) -> (i32, i32) {
    let level = if level_a == level_b { level_b + 1 } else { level_b.max(level_a) }.min(max_level);
    let step = if from_book { (anvil_cost / 2).max(1) } else { anvil_cost };
    (level, step * level)
}

/// What the screen shows: the number, whether it hands out nothing at all, and whether it refuses
/// what it would otherwise show (`AnvilMenu.createResult` @846-866 the sum and the `i64` clamp,
/// @877-884 the empty result, @886-921 the rename rewrite, @923-948 the ceiling).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Charge {
    pub level: i32,
    pub nothing: bool,
    pub refuses: bool,
}

/// The level cost of one anvil operation: `base` is the two things' repair costs summed in `i64`,
/// `steps` the charges summed above, `rename_flag` 1 when the name differs.
pub fn level_cost(base: i64, steps: i32, rename_flag: i32, infinite_materials: bool) -> Charge {
    if steps <= 0 {
        return Charge { level: 0, nothing: true, refuses: false };
    }
    let mut level = (base + i64::from(steps)).clamp(0, i64::from(i32::MAX)) as i32;
    if rename_flag == steps && rename_flag > 0 && level > PAYABLE {
        level = PAYABLE;
    }
    Charge { level, nothing: false, refuses: level > PAYABLE && !infinite_materials }
}

/// The repair cost the result carries away: the higher of the two, grown one step unless the
/// operation only renamed (`AnvilMenu.createResult` @950-1051).
pub fn result_repair_cost(cost_a: i32, cost_b: i32, rename_only: bool) -> i32 {
    let cost = cost_a.max(cost_b);
    if rename_only { cost } else { increased_repair_cost(cost) }
}

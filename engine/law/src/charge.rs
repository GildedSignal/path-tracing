//! `charge`: an amount owed, read against a ceiling that keeps it, refuses it, drops the excess,
//! or hands it back.
//!
//! The growth is `basis::clock`'s value face (a saturating affine recurrence); this file is the
//! read, and the two compositions that use it. They are kept apart because each has a user without the other:
//! the enchanting table withdraws an offer against the player's level and grows nothing
//! (`EnchantmentMenu$lambda$slotsChanged$0` @131-152 sets the offer to 0, `clickMenuButton`
//! @99-125 refuses the click), while the item-borne charge only saturates and is read by nobody
//! (`AnvilMenu.calculateIncreasedRepairCost` @0-15).
//!
//! A clamped carrier cannot hold this: rows `LEVEL 0 45 1` (owed 45, refuses) and `LEVEL 60 1 1`
//! (owed 61, rewritten to 39, pays) become one state `39, full()` under any band whose top is 39,
//! which is why the amount, the rest and the verdict are separate fields.
//!
//! Jar: 26.2 server (`META-INF/versions/26.2/server-26.2.jar`, sha256
//! `183c0499c5f855570ee487dd38e141a53f0121f83a0b07a3bac2d8b6698823e8`). Offsets are bytecode
//! offsets from `javap -p -c -classpath server-26.2.jar <class>`; reproduce with the rig's
//! `$Jdk\javap.exe`. No number here is remembered.

use crate::basis::clock::{sum, Step};
use crate::items::Stock;

/// The ceiling a player can pay: `AnvilMenu.createResult` @904 reads `>= 40` as "nothing"
/// (`bipush 40`), and @913 rewrites an over-ceiling rename to `39`.
pub const PAYABLE: i32 = 39;

/// What a ceiling does to the amount when it is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ceiling {
    /// Not read: the amount stands. No law calls this — the item-borne charge reaches
    /// `basis::clock`'s value face directly and is read by nobody — so the variant is kept by
    /// one row (`READ 45 39 keep`) whose content is that the step has no ceiling at all.
    Keep,
    /// Read, nothing handed over, the number untouched (`AnvilMenu.createResult` @923-948).
    Refuse,
    /// Read, the excess vanishes (`AnvilMenu.createResult` @897-915: 40 -> 39 for a rename).
    Drop,
    /// Read, the excess comes back (`ExperienceOrb.repairPlayerItems` @69-83).
    Return,
}

/// The answer of one read: what the payer pays, what the ceiling gave back, whether anything is
/// handed over, and whether there was no charge at all (`AnvilMenu.createResult` @877-884).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub level: i32,
    pub rest: i32,
    pub refused: bool,
    pub nothing: bool,
}

/// One read of `owed` against `ceiling`.
pub fn read(owed: i32, ceiling: i32, rule: Ceiling) -> Read {
    let over = (owed - ceiling).max(0);
    match rule {
        Ceiling::Keep => Read { level: owed, ..Read::default() },
        Ceiling::Refuse => Read { level: owed, refused: owed > ceiling, ..Read::default() },
        Ceiling::Drop => Read { level: owed - over, ..Read::default() },
        Ceiling::Return => Read { level: owed - over, rest: over, ..Read::default() },
    }
}

/// The anvil's read of a level cost: the summed charge, a rename-only operation over the ceiling
/// rewritten to it, everything else refused above it (`AnvilMenu.createResult` @846-948).
/// `rename_flag` is the rename's own step (1 when the name differs), compared with the step sum
/// as @888 does.
pub fn level(base: i64, steps: i32, rename_flag: i32, ceiling: i32, infinite_materials: bool) -> Read {
    if steps <= 0 {
        return Read { level: 0, nothing: true, ..Read::default() };
    }
    let rule = if rename_flag == steps && rename_flag > 0 { Ceiling::Drop } else { Ceiling::Refuse };
    let mut answer = read(sum(base, steps), ceiling, rule);
    answer.refused &= !infinite_materials;
    answer
}

/// The mending round (`ExperienceOrb.repairPlayerItems` @32-97): `modifyDurabilityToRepairFromXp`
/// @0-30 turns the owed experience into `max(0, (int)(owed * factor))` damage, the wear's own band
/// clamps it (@44-54), and the amount the clamp could not take is recomputed as
/// `owed - repaired * owed / to_repair` (@69-83). `factor` is the effect's data: `mending.json`
/// multiplies by 2.0.
pub fn spend(wear: Stock, owed: i32, factor: i32) -> (Stock, Read) {
    let to_repair = Step { mul: i64::from(factor), add: 0 }.once(i64::from(owed));
    let repaired = to_repair.min(wear.amount);
    let rest = if repaired <= 0 { owed } else { owed - (i64::from(repaired) * i64::from(owed) / i64::from(to_repair)) as i32 };
    let wear = Stock { amount: wear.amount - repaired, ..wear };
    (wear, Read { level: repaired, rest: rest.max(0), ..Read::default() })
}

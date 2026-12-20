//! Mojang 26.2 `TickPriority`, `Level.subTickCount` and the drain key — the pieces of the
//! scheduled-tick law the wheel (`certificate::Wheel`) reads.
//!
//! Ported from:
//! - `lab/results/local-20261118-2247-1-0-port-scheduled-tick-drain-and-cap/dossier.md`
//! - `lab/results/local-20261114-1255-1-0-port-scheduled-tick-dedup/dossier.md`

/// Inline constant `ldc 65536` passed by `ServerLevel.tick` to `blockTicks.tick` (@260)
/// and `fluidTicks.tick` (@287). Excess due ticks remain queued for the next tick.
pub const MAX_TICKS_PER_TICK: usize = 65_536;

/// `TickPriority` in Mojang declaration / ascending drain order (-3 ..= +3).
#[repr(i8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TickPriority {
    ExtremelyHigh = -3,
    VeryHigh = -2,
    High = -1,
    #[default]
    Normal = 0,
    Low = 1,
    VeryLow = 2,
    ExtremelyLow = 3,
}

/// Mojang `Level.subTickCount` monotonic counter (`Level.nextSubTickCount @1907-1916`):
/// never resets per tick and is shared between `blockTicks` and `fluidTicks`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SubTickCounter(i64);

impl SubTickCounter {
    #[inline]
    pub fn next(&mut self) -> i64 { let v = self.0; self.0 += 1; v }
}

/// The drain key: `DRAIN_ORDER`'s fields, in that order, as one comparable value.
pub type SchedKey = [i64; 3];

//! The fluid quantity and its parameters. A fluid is one bounded level (`Amount`), and a kind
//! carries the four numbers that parameterize it (`FlowKind`); every rule that moves the level,
//! converts it to a source or fills a waterlogged container is one turn of
//! [`fluid_flow::relax`](../fluid_flow/index.html).
//!
//! Ported from:
//! - `lab/results/local-20261118-2302-1-0-port-fluid-spread-distance/dossier.md`
//! - `lab/results/local-20261114-2031-1-0-port-fluid-tick-delay/dossier.md`
//! - `lab/results/local-20261114-2033-1-0-port-water-source-neighbor-count/dossier.md`
//! - `lab/results/local-20261114-1013-1-0-port-fluid-rules/dossier.md`

/// One fluid quantity: vanilla's `LEVEL` 0..=15 read as an `amount` in `0..=8` with `falling`
/// (levels 8..=15) and `source` (level 0). Amount 0 is no fluid, not a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Amount {
    pub amount: u8,
    pub falling: bool,
    pub source: bool,
}

/// The name `sim` and `basis::cell` call the same amount; dies when they say `Amount`.
pub type FluidCell = Amount;

impl Amount {
    /// The capacity of a level: the strongest amount, and the cap the relaxation floors and caps at.
    pub const CAP: u8 = 8;
    pub const EMPTY: Self = Self { amount: 0, falling: false, source: false };
    pub const WATER_SOURCE: Self = Self { amount: 8, falling: false, source: true };

    /// `FlowingFluid.getOwnHeight 0-9`: `amount as f32 / 9.0f`.
    #[inline]
    pub fn own_height(self) -> f32 {
        self.amount as f32 / 9.0f32
    }

    /// `FlowingFluid.getLegacyLevel 0-44`: source 0, else `8 - min(8, amount) + 8 * falling`.
    /// The cap is the capacity, so no amount falls outside `0..=8`.
    #[inline]
    pub const fn legacy_level(self) -> u8 {
        if self.source {
            0
        } else {
            Self::CAP.saturating_sub(self.amount) + if self.falling { 8 } else { 0 }
        }
    }
}

/// Kind of flowing fluid (`FAST_LAVA` is the Nether dimension attribute).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlowKind {
    Water,
    Lava { fast: bool },
}

impl FlowKind {
    /// `WaterFluid.getSlopeFindDistance 0-1` (4); `LavaFluid 0-12` (4 fast, 2 else).
    #[inline]
    pub const fn slope_find_distance(self) -> u8 {
        match self {
            Self::Water => 4,
            Self::Lava { fast } => if fast { 4 } else { 2 },
        }
    }

    /// `WaterFluid.getDropOff 0-1` (1); `LavaFluid 0-11` (1 fast, 2 else).
    #[inline]
    pub const fn drop_off(self) -> u8 {
        match self {
            Self::Water => if cfg!(feature = "mutant-fluid-drop-off") { 2 } else { 1 },
            Self::Lava { fast } => if fast { 1 } else { 2 },
        }
    }

    /// `WaterFluid.getTickDelay 0-1` (5); `LavaFluid.getTickDelay 0-14` (10 fast, 30 else).
    #[inline]
    pub const fn tick_delay(self) -> u8 {
        match self {
            Self::Water => if cfg!(feature = "mutant-fluid-tick-delay") { 6 } else { 5 },
            Self::Lava { fast } => if fast { 10 } else { 30 },
        }
    }

    /// `LavaFluid.getSpreadDelay 55-89`: multiplies base delay by `4` with `P = 3/4`
    /// (`next_int_4 != 0`, drawn only once the other conditions hold, as the jar's `&&` does) when both fluids are non-empty, neither is falling, and
    /// `new_cell.amount > old_cell.amount` (drain/rise case).
    #[inline]
    pub fn spread_delay(self, old_cell: Amount, new_cell: Amount, random_next_int_4: impl FnOnce() -> i32) -> u8 {
        let base = self.tick_delay();
        match self {
            Self::Water => base,
            Self::Lava { .. } => {
                if old_cell.amount > 0
                    && new_cell.amount > 0
                    && !old_cell.falling
                    && !new_cell.falling
                    && new_cell.amount > old_cell.amount
                    && random_next_int_4() != 0
                {
                    base * 4
                } else {
                    base
                }
            }
        }
    }
}

/// What a cell holds on the write path, as `sim` classifies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetBlock {
    Air,
    Container,
    Solid,
    Destroyable,
}

#[derive(Clone, Copy, Debug)]
pub struct TargetCell {
    pub block: TargetBlock,
    pub fluid_is_water: bool,
    pub block_is_liquid: bool,
    pub new_legacy_level: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpreadWrite {
    PlaceLiquid,
    ReplaceFluid { legacy_level: u8 },
    Stone,
    FizzOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LavaContact {
    None,
    Cobblestone,
    Obsidian,
    Basalt,
}

/// The rules live next to the relaxation; these are the names `sim`, `basis::cell` and the witness
/// tests import from `fluid`. A wave that owns `sim` re-points them at `fluid_flow` and this block
/// goes.
pub use crate::fluid_flow::{
    can_waterlog_container, compute_spread_directions, should_spread_liquid,
    side_amount, spread_write, spreads_to_sides, water_replaced_by, water_replaces_lava, waterlogs,
    write_lands, FLOWING, NO_HOLE,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fluid_flow::{after_drop, settle_amount, water_replaces_lava, NO_HOLE};
    use crate::neighbor::Direction;

    /// Reproduces `Harness.java` A–F witnesses from `local-20261118-2302-1-0-port-fluid-spread-distance`.
    #[test]
    fn constants_channel_slope_wash_and_contact() {
        // Constants (A)
        assert_eq!(FlowKind::Water.slope_find_distance(), 4);
        assert_eq!(FlowKind::Water.drop_off(), 1);
        assert_eq!(FlowKind::Water.tick_delay(), 5);
        assert_eq!(FlowKind::Lava { fast: false }.slope_find_distance(), 2);
        assert_eq!(FlowKind::Lava { fast: false }.drop_off(), 2);
        assert_eq!(FlowKind::Lava { fast: false }.tick_delay(), 30);
        assert_eq!(FlowKind::Lava { fast: true }.slope_find_distance(), 4);
        assert_eq!(FlowKind::Lava { fast: true }.drop_off(), 1);
        assert_eq!(FlowKind::Lava { fast: true }.tick_delay(), 10);

        // Flat channel length 7 flowing + 1 source (B)
        let flow = |amount| Amount { amount, falling: false, source: false };
        let mut cell = FluidCell::WATER_SOURCE;
        let mut levels = vec![cell.legacy_level()];
        while let Some(next) = side_amount(cell, FlowKind::Water) {
            cell = next;
            levels.push(cell.legacy_level());
        }
        assert_eq!(levels, [0, 1, 2, 3, 4, 5, 6, 7]);

        // `world_sim.tsv` tags a cell `source:amount` and drops `falling`, so the two rules the tag
        // cannot see are pinned here: the fed-from-above cell is the level-8 falling one, and a
        // falling cell spreads sideways at the forced level 7 (lava's `drop_off` 2 would give 6).
        let above = crate::fluid_flow::Neighbours { fed_from_above: true, ..Default::default() };
        let falling = settle_amount(FlowKind::Water, above, false).expect("a fed cell takes a level");
        assert_eq!(falling, Amount { amount: 8, falling: true, source: false });
        assert_eq!(falling.legacy_level(), 8);
        assert_eq!(side_amount(falling, FlowKind::Lava { fast: false }), Some(flow(7)));
        assert_eq!(side_amount(flow(1), FlowKind::Water), None);
        assert_eq!(after_drop(flow(3), 1), Some(flow(2)));
        assert_eq!(after_drop(flow(2), 2), None);

        // Slope distance 1..4 pulls, 5 = NO_HOLE (1000) (C)
        for hole_x in 1..=5i32 {
            let (mask, min_d) = compute_spread_directions(
                FlowKind::Water,
                (0, 0),
                |x, z| z == 0 && (1..=6).contains(&x),
                |x, z| z == 0 && x == hole_x,
                |_| true,
            );
            if hole_x <= 5 {
                // Note: hole at x=1 is 0 steps from neighbor (1,0); hole at x=5 is 4 steps from neighbor (1,0)!
                assert_eq!(min_d, (hole_x - 1) as u16);
                assert_eq!(mask, 1 << 1); // East
            }
        }
        let (mask5, min_d5) = compute_spread_directions(
            FlowKind::Water,
            (0, 0),
            |x, z| z == 0 && (1..=7).contains(&x),
            |x, z| z == 0 && x == 6,
            |_| true,
        );
        assert_eq!(min_d5, NO_HOLE);
        assert_eq!(mask5, 0b10); // still East (only passable neighbor), at min_dist=1000

        // Falling priority + >= 3 source corner
        assert!(!spreads_to_sides(true, true, true, 2));
        assert!(spreads_to_sides(true, true, true, 3));
        assert!(spreads_to_sides(false, false, false, 0));
        assert!(!spreads_to_sides(false, false, true, 0));

        // Source conversion >= 2
        let sources = |n| crate::fluid_flow::Neighbours {
            source_neighbors: n, strongest_side: 7, below_solid_or_same_source: true, ..Default::default()
        };
        assert!(settle_amount(FlowKind::Water, sources(2), true).expect("a source").source);
        assert!(!settle_amount(FlowKind::Water, sources(1), true).expect("a level").source);
        assert!(!can_waterlog_container(false));
        assert!(can_waterlog_container(true));

        // Water-lava height cutoff 4/9 & Lava-into-water stone vs fizz (E/F)
        for amt in 1..=8u8 {
            let h = flow(amt).own_height();
            assert_eq!(water_replaces_lava(h), amt >= 4, "amt={amt}");
        }
        assert_eq!(
            spread_write(true, Direction::Down, TargetCell {
                block: TargetBlock::Air, fluid_is_water: true, block_is_liquid: true, new_legacy_level: 8
            }),
            SpreadWrite::Stone
        );
        assert_eq!(
            spread_write(true, Direction::Down, TargetCell {
                block: TargetBlock::Container, fluid_is_water: true, block_is_liquid: false, new_legacy_level: 8
            }),
            SpreadWrite::FizzOnly
        );
        assert_eq!(should_spread_liquid(true, true, true, false, false), (LavaContact::Obsidian, false));
        assert_eq!(should_spread_liquid(true, false, true, false, false), (LavaContact::Cobblestone, false));
        assert_eq!(should_spread_liquid(true, false, false, true, true), (LavaContact::Basalt, false));
        assert_eq!(should_spread_liquid(true, true, false, false, false), (LavaContact::None, true));
        // `getSpreadDelay` x4 is gated on neither cell falling and on the growth; the falling cell
        // keeps the base delay, and a zero `next_int_4` keeps it too.
        assert_eq!(
            FlowKind::Lava { fast: false }.spread_delay(flow(2), flow(4), || 1),
            120
        );
        assert_eq!(FlowKind::Lava { fast: false }.spread_delay(flow(2), falling, || 1), 30);
        assert_eq!(FlowKind::Lava { fast: false }.spread_delay(flow(2), flow(4), || 0), 30);
    }
}

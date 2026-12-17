//! A flowing fluid is a row of the closure (`basis::closure`): a bounded level (`Amount`) that a
//! kind's [`Row`] lowers by its cost per edge, searches `(min, +)` to its depth, and moves every
//! `delay` ticks. One turn of a cell is three rows the world calls in the jar's order, writing
//! between them: `settle` (the cell), `down_row` (below), `outward_row` (the four sides, read after
//! the `Down` write — the closure's first scar); `contact_row` is lava meeting water.
//!
//! Jar: `FlowingFluid`, `WaterFluid`, `LavaFluid`, `LiquidBlock`, `SimpleWaterloggedBlock`, each
//! row citing its bytecode range. Ported from the four fluid dossiers in `lab/results/`
//! (`local-20261118-2302-1-0-port-fluid-spread-distance`, `-20261114-2031-1-0-port-fluid-tick-delay`,
//! `-20261114-2033-1-0-port-water-source-neighbor-count`, `-20261114-1013-1-0-port-fluid-rules`).

use crate::basis::closure::{step, Row};
use crate::neighbor::Direction;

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
    /// The capacity of a level: the strongest amount, and every fluid row's cap.
    pub const CAP: u8 = 8;
    pub const EMPTY: Self = Self::at(0);
    pub const WATER_SOURCE: Self = Self { amount: 8, falling: false, source: true };
    /// Fed from above: full and falling, never a source — `getNewLiquid`'s early arm, a scar.
    pub const FED: Self = Self { amount: 8, falling: true, source: false };

    /// A flowing amount: what a drop or a side write carries.
    const fn at(amount: u8) -> Self {
        Self { amount, falling: false, source: false }
    }

    /// `FlowingFluid.getOwnHeight 0-9`: `amount as f32 / 9.0f`.
    #[inline]
    pub fn own_height(self) -> f32 {
        self.amount as f32 / 9.0f32
    }

    /// `FlowingFluid.getLegacyLevel 0-44`: source 0, else `8 - min(8, amount) + 8 * falling` — the
    /// closure's step down from the cap.
    #[inline]
    pub const fn legacy_level(self) -> u8 {
        if self.source {
            0
        } else {
            step(Self::CAP, self.amount, Self::CAP) + if self.falling { 8 } else { 0 }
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
    /// The kind's closure row: `getDropOff` the cost (water 1, lava 2 or fast 1),
    /// `getSlopeFindDistance` the depth (4, lava 2 or fast 4), `getTickDelay` the delay (5, lava 30
    /// or fast 10). The mutants move water's cost to 2 and its delay to 6.
    #[inline]
    pub const fn row(self) -> Row {
        let (cost, depth, delay) = match self {
            Self::Water => (if cfg!(feature = "mutant-fluid-drop-off") { 2 } else { 1 }, 4, if cfg!(feature = "mutant-fluid-tick-delay") { 6 } else { 5 }),
            Self::Lava { fast: true } => (1, 4, 10),
            Self::Lava { fast: false } => (2, 2, 30),
        };
        Row { cost, cap: Amount::CAP, depth, delay }
    }

    /// Scar `LavaFluid.getSpreadDelay 55-89`: the delay times `4` with `P = 3/4` (`next_int_4 != 0`,
    /// drawn only once the other conditions hold, as the jar's `&&` does) when both cells hold
    /// fluid, neither falls, and the new amount is greater.
    #[inline]
    pub fn spread_delay(self, old_cell: Amount, new_cell: Amount, random_next_int_4: impl FnOnce() -> i32) -> u8 {
        let base = self.row().delay;
        let rises = matches!(self, Self::Lava { .. })
            && old_cell.amount > 0
            && new_cell.amount > 0
            && !old_cell.falling
            && !new_cell.falling
            && new_cell.amount > old_cell.amount;
        if rises && random_next_int_4() != 0 { base * 4 } else { base }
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

/// What the settle rule decided for the cell itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    /// The cell keeps its level: it is a source, or a contact ended the turn before it settled.
    #[default]
    Keeps,
    /// The cell takes this level.
    Takes(Amount),
    /// The fluid leaves the cell.
    Dries,
}

/// One turn of one cell. A contact conversion ends the turn: nothing settles and nothing flows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turn {
    pub contact: Option<LavaContact>,
    pub level: Level,
    /// What the cell below takes.
    pub down: Option<Amount>,
    /// What each side takes, in `Direction::HORIZONTAL` order. A side is `None` when the gate is
    /// closed, the slope search dropped it, or its own settle is dry — the amount written beside a
    /// cell is that side's level, never the carry's (`spreadToSides`'s carry is a gate).
    pub outward: [Option<Amount>; 4],
}

/// The facts a level row reads for one cell: the cell query's answers, taken once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Neighbours {
    /// The cell above holds the same fluid.
    pub fed_from_above: bool,
    /// How many of the four sides are sources of the same fluid.
    pub source_neighbors: u8,
    /// The strongest of the four sides' amounts.
    pub strongest_side: u8,
    /// Below is solid, or a same-kind source.
    pub below_solid_or_same_source: bool,
}

/// Everything one turn reads: six `Neighbours` and the gates over them. `below_takes` is the
/// conjunction `sim` splits into `can_maybe_down` and its replace/hold test.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Around {
    pub cell: Neighbours,
    pub below: Neighbours,
    /// The four sides, in `Direction::HORIZONTAL` order: what each one would settle to.
    pub side: [Neighbours; 4],
    /// The four sides may take this fluid at all (replaceable, holds this kind, passable wall, not a
    /// same-kind source). The slope search's `can_replace` is this same predicate.
    pub side_takes: [bool; 4],
    /// The cell below can take this fluid, from a non-source, through a passable wall.
    pub below_takes: bool,
    /// Down is passable and holds this fluid, or can hold it.
    pub down_is_hole: bool,
    /// The directions outward flow may take: `closure::slope`'s mask.
    pub sides: u8,
    /// `FluidKind` may convert to a source here (`ultrawarm` and the fluid's own rule).
    pub converts: bool,
    /// `LiquidBlock.shouldSpreadLiquid`: water above or beside a lava cell.
    pub water_touches: bool,
    pub soul_soil_below: bool,
    pub blue_ice_touches: bool,
}

/// The contact row: what a lava cell meets, and the block it becomes. `LiquidBlock`'s
/// `shouldSpreadLiquid` is a place or a neighbour change, not the scheduled tick, so a world that
/// runs this in a tick hands it `false` for the three contact facts. The `lava` the jar's rule asks
/// about is the kind's, so a non-lava row answers `None` there and nowhere else.
pub fn contact_row(kind: FlowKind, cell: Amount, around: &Around) -> Option<LavaContact> {
    let (conversion, _) = should_spread_liquid(matches!(kind, FlowKind::Lava { .. }), cell.source,
        around.water_touches, around.soul_soil_below, around.blue_ice_touches);
    (conversion != LavaContact::None).then_some(conversion)
}

/// The `Down` row: what the cell below takes, when the world's gate over it is open.
pub fn down_row(kind: FlowKind, around: &Around) -> Option<Amount> {
    around.below_takes.then(|| settle_amount(kind, around.below, around.converts)).flatten()
}

/// The `Outward` row: what each side takes, in `Direction::HORIZONTAL` order. `down_taken` and
/// `down_is_hole` are the world's, read after the `Down` write landed; `cell` is the cell as the
/// world holds it after its own settle.
pub fn outward_row(kind: FlowKind, cell: Amount, down_taken: bool, down_is_hole: bool, around: &Around) -> [Option<Amount>; 4] {
    let mut outward = [None; 4];
    if around.sides == 0
        || !spreads_to_sides(cell.source, down_taken, down_is_hole, around.cell.source_neighbors)
        || side_amount(cell, kind).is_none()
    {
        return outward;
    }
    for (i, side) in around.side.into_iter().enumerate() {
        if around.sides & (1 << i) != 0 && around.side_takes[i] {
            outward[i] = settle_amount(kind, side, around.converts);
        }
    }
    outward
}

/// One whole turn — contact, settle, down, outward — each reading what the earlier ones decided.
/// This is the composition a witness drives; a world calls the rows itself, writing between them.
pub fn relax(kind: FlowKind, cell: Amount, around: Around) -> Turn {
    let mut turn = Turn::default();
    if let Some(contact) = contact_row(kind, cell, &around) {
        turn.contact = Some(contact);
        return turn;
    }
    turn.level = settle(kind, cell, around.cell, around.converts);
    let cell = match turn.level {
        Level::Takes(settled) => settled,
        Level::Dries => Amount::EMPTY,
        Level::Keeps => cell,
    };
    if cell.amount == 0 {
        return turn;
    }
    turn.down = down_row(kind, &around);
    turn.outward = outward_row(kind, cell, turn.down.is_some(), around.down_is_hole, &around);
    turn
}

/// `FlowingFluid.getNewLiquid 126-284`: the level a cell settles to.
/// - `source_neighbors >= 2 && converts && below_solid_or_same_source`: it becomes a source;
/// - else `fed_from_above`: full and falling (a scar: not `x - cost`);
/// - else the closure step, the strongest side minus the row's cost (the cell dries at 0).
pub fn settle(kind: FlowKind, cell: Amount, around: Neighbours, converts: bool) -> Level {
    if cell.source {
        return Level::Keeps;
    }
    if around.source_neighbors >= 2 && converts && around.below_solid_or_same_source {
        return Level::Takes(Amount::WATER_SOURCE);
    }
    if around.fed_from_above {
        return Level::Takes(Amount::FED);
    }
    after_drop(Amount::at(around.strongest_side), kind.row()).map_or(Level::Dries, Level::Takes)
}

/// The settle row's answer as the amount written, or `None` when the cell dries: the `Down` and
/// `Outward` form of the same row, asked of another cell.
#[inline]
pub fn settle_amount(kind: FlowKind, around: Neighbours, converts: bool) -> Option<Amount> {
    match settle(kind, Amount::EMPTY, around, converts) { Level::Takes(next) => Some(next), _ => None }
}

/// The closure step on an amount, by the row's cost and cap: `None` when nothing is left to give.
/// Both the level (`settle`) and the outward carry (`side_amount`) are this function.
#[inline]
pub const fn after_drop(amount: Amount, row: Row) -> Option<Amount> {
    match step(amount.amount, row.cost, row.cap) { 0 => None, level => Some(Amount::at(level)) }
}

/// `FlowingFluid.spreadToSides 0-10`: the amount spread sideways into an open cell, or `None` when
/// the cell does not spread. Scar `@28`: a falling cell carries `7` (`bipush 7`), not `8 - cost`.
#[inline]
pub const fn side_amount(from: Amount, kind: FlowKind) -> Option<Amount> {
    if from.falling { Some(Amount::at(7)) } else { after_drop(from, kind.row()) }
}

/// `FlowingFluid.spread 23-149`: downhill before outward. With downhill taken, the sides spread only
/// with three source neighbours; with downhill blocked, a source or a dry downhill cell spreads.
#[inline]
pub const fn spreads_to_sides(source_cell: bool, down_open: bool, down_is_hole: bool, source_neighbors: u8) -> bool {
    if down_open {
        source_neighbors >= 3
    } else {
        source_cell || !down_is_hole
    }
}

/// `FlowingFluid.spreadTo 6-65` / `LavaFluid.spreadTo 0-81` / `SimpleWaterloggedBlock.canPlaceLiquid
/// 0-13`: the shape of one write. Lava falling into water becomes stone on a liquid block and only
/// fizzles otherwise; a container takes the fluid waterlogged; anything else takes a level.
pub fn spread_write(lava: bool, direction: Direction, target: TargetCell) -> SpreadWrite {
    if lava && direction == Direction::Down && target.fluid_is_water {
        return if target.block_is_liquid { SpreadWrite::Stone } else { SpreadWrite::FizzOnly };
    }
    if matches!(target.block, TargetBlock::Container) {
        SpreadWrite::PlaceLiquid
    } else {
        SpreadWrite::ReplaceFluid { legacy_level: target.new_legacy_level }
    }
}

/// `SimpleWaterloggedBlock.canPlaceLiquid 0-13`: only a water **source** waterlogs a container;
/// flowing water never waterlogs dry stairs, slabs or containers.
#[inline]
pub const fn waterlogs(kind: FlowKind, amount: Amount) -> bool {
    matches!(kind, FlowKind::Water) && amount.source
}

/// `FlowingFluid.getFlowing()`'s default state: `water[level=1]`, seven levels and not falling. One
/// gate the jar asks about *a particular* liquid asks about this one: `isWaterHole` hands
/// `getFlowing()` to `canHoldFluid`, which is why a dry waterloggable cell below is not a hole.
/// `getSpread`'s slope search asks the cell's own `getNewLiquid` instead — the amount `spreadTo`
/// would write — so a fence a source would waterlog is a step of the slope and a dry one is not.
pub const FLOWING: Amount = Amount::at(7);

/// `FlowingFluid.spreadTo`'s gate: does the cell take this write **at all**? For a
/// `LiquidBlockContainer` the jar's `canHoldSpecificFluid` is `canPlaceLiquid` — a water source —
/// so the gate and the write cannot part.
#[inline]
pub const fn write_lands(target: TargetBlock, kind: FlowKind, incoming: Amount) -> bool {
    !matches!(target, TargetBlock::Container) || waterlogs(kind, incoming)
}

/// `LavaFluid.canBeReplacedWith 0-28`: water can enter lava only when `lava_height >= 4.0f / 9.0f`.
#[inline]
pub fn water_replaces_lava(lava_height: f32) -> bool {
    lava_height >= 4.0f32 / 9.0f32
}

/// `WaterFluid.canBeReplacedWith 0-24`: water is replaced only by a non-water fluid from `Down`.
#[inline]
pub const fn water_replaced_by(direction: Direction, incoming_is_water: bool) -> bool {
    matches!(direction, Direction::Down) && !incoming_is_water
}

/// `LiquidBlock.shouldSpreadLiquid 0-170`: the cell's conversion from water above or beside (never
/// below) or from soul soil under blue ice, and whether the cell keeps its scheduled tick (`conversion
/// == None`).
#[inline]
pub const fn should_spread_liquid(
    lava: bool,
    lava_is_source: bool,
    water_above_or_beside: bool,
    soul_soil_below: bool,
    blue_ice_above_or_beside: bool,
) -> (LavaContact, bool) {
    let conversion = if !lava {
        LavaContact::None
    } else if water_above_or_beside {
        if lava_is_source { LavaContact::Obsidian } else { LavaContact::Cobblestone }
    } else if soul_soil_below && blue_ice_above_or_beside {
        LavaContact::Basalt
    } else {
        LavaContact::None
    };
    (conversion, matches!(conversion, LavaContact::None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::basis::closure::{slope, NO_HOLE};

    /// Reproduces `Harness.java` A–F witnesses from `local-20261118-2302-1-0-port-fluid-spread-distance`.
    #[test]
    fn constants_channel_slope_wash_and_contact() {
        // Constants (A): cost, depth, delay.
        let row = |kind: FlowKind| (kind.row().cost, kind.row().depth, kind.row().delay);
        assert_eq!(row(FlowKind::Water), (1, 4, 5));
        assert_eq!(row(FlowKind::Lava { fast: false }), (2, 2, 30));
        assert_eq!(row(FlowKind::Lava { fast: true }), (1, 4, 10));

        // Flat channel length 7 flowing + 1 source (B)
        let flow = Amount::at;
        let mut cell = FluidCell::WATER_SOURCE;
        let mut levels = vec![cell.legacy_level()];
        while let Some(next) = side_amount(cell, FlowKind::Water) {
            cell = next;
            levels.push(cell.legacy_level());
        }
        assert_eq!(levels, [0, 1, 2, 3, 4, 5, 6, 7]);

        // `world_sim.tsv` tags a cell `source:amount` and drops `falling`, so the two rules the tag
        // cannot see are pinned here: the fed-from-above cell is the level-8 falling one, and a
        // falling cell spreads sideways at the forced level 7 (lava's cost 2 would give 6).
        let above = Neighbours { fed_from_above: true, ..Default::default() };
        let falling = settle_amount(FlowKind::Water, above, false).expect("a fed cell takes a level");
        assert_eq!(falling, Amount::FED);
        assert_eq!(falling.legacy_level(), 8);
        assert_eq!(side_amount(falling, FlowKind::Lava { fast: false }), Some(flow(7)));
        assert_eq!(side_amount(flow(1), FlowKind::Water), None);
        assert_eq!(after_drop(flow(3), FlowKind::Water.row()), Some(flow(2)));
        assert_eq!(after_drop(flow(2), FlowKind::Lava { fast: false }.row()), None);

        // Slope distance 1..4 pulls, 5 = NO_HOLE (1000) (C); a hole at x is x - 1 steps from (1,0).
        for hole_x in 1..=5i32 {
            let (mask, min_d) = slope(4, (0, 0), |x, z| z == 0 && (1..=6).contains(&x), |x, z| z == 0 && x == hole_x, |_| true);
            assert_eq!(min_d, (hole_x - 1) as u16);
            assert_eq!(mask, 1 << 1); // East
        }
        let (mask5, min_d5) = slope(4, (0, 0), |x, z| z == 0 && (1..=7).contains(&x), |x, z| z == 0 && x == 6, |_| true);
        assert_eq!(min_d5, NO_HOLE);
        assert_eq!(mask5, 0b10); // still East (only passable neighbor), at min_dist=1000

        // Falling priority + >= 3 source corner
        assert!(!spreads_to_sides(true, true, true, 2));
        assert!(spreads_to_sides(true, true, true, 3));
        assert!(spreads_to_sides(false, false, false, 0));
        assert!(!spreads_to_sides(false, false, true, 0));

        // Source conversion >= 2
        let sources = |n| Neighbours { source_neighbors: n, strongest_side: 7, below_solid_or_same_source: true, ..Default::default() };
        assert!(settle_amount(FlowKind::Water, sources(2), true).expect("a source").source);
        assert!(!settle_amount(FlowKind::Water, sources(1), true).expect("a level").source);

        // Water-lava height cutoff 4/9 & Lava-into-water stone vs fizz (E/F)
        for amt in 1..=8u8 {
            assert_eq!(water_replaces_lava(flow(amt).own_height()), amt >= 4, "amt={amt}");
        }
        let into = |block, block_is_liquid| TargetCell { block, fluid_is_water: true, block_is_liquid, new_legacy_level: 8 };
        assert_eq!(spread_write(true, Direction::Down, into(TargetBlock::Air, true)), SpreadWrite::Stone);
        assert_eq!(spread_write(true, Direction::Down, into(TargetBlock::Container, false)), SpreadWrite::FizzOnly);
        assert_eq!(should_spread_liquid(true, true, true, false, false), (LavaContact::Obsidian, false));
        assert_eq!(should_spread_liquid(true, false, true, false, false), (LavaContact::Cobblestone, false));
        assert_eq!(should_spread_liquid(true, false, false, true, true), (LavaContact::Basalt, false));
        assert_eq!(should_spread_liquid(true, true, false, false, false), (LavaContact::None, true));
        // `getSpreadDelay` x4 is gated on neither cell falling and on the growth; the falling cell
        // keeps the base delay, and a zero `next_int_4` keeps it too.
        let lava = FlowKind::Lava { fast: false };
        assert_eq!(lava.spread_delay(flow(2), flow(4), || 1), 120);
        assert_eq!(lava.spread_delay(flow(2), falling, || 1), 30);
        assert_eq!(lava.spread_delay(flow(2), flow(4), || 0), 30);
    }

    /// `SimpleWaterloggedBlock.canPlaceLiquid 0-13` is a **reference comparison with the source
    /// fluid**: `Fluids.WATER` is `WaterFluid$Source` (`Fluids.<clinit> 35-51`), so a container takes
    /// a source and refuses every flowing write. `getSpread 89-116` asks it of `getNewLiquid`'s type,
    /// and `getNewLiquid 259-284` only ever answers `getSource()` through the two-source arm — a dry
    /// fence beside one source gets `getFlowing`, whose type is `FLOWING_WATER`, and stays dry.
    ///
    /// Widening this gate is the trap: water flowing into a bay would waterlog the slabs and stairs
    /// beside it, and nature answers with six scenarios (`water_on_slabs`, `water_on_slabs-min`,
    /// `waterlogged_stairs`, `water_against_doors`, `water_beside_dry_slab`,
    /// `concrete_powder_onto_slab_in_water`), all of which passed before the widening.
    #[test]
    fn only_a_water_source_waterlogs_a_container() {
        assert!(waterlogs(FlowKind::Water, FluidCell::WATER_SOURCE));
        assert!(!waterlogs(FlowKind::Water, FLOWING), "flowing water is no source");
        assert!(!waterlogs(FlowKind::Water, FluidCell::FED), "a cell fed from above is still flowing");
        assert!(!waterlogs(FlowKind::Lava { fast: false }, FluidCell::WATER_SOURCE), "lava never waterlogs");
        // The write and the gate are one answer, so a container cannot take what `write_lands` refuses,
        // and the slope search's ask — `getFlowing()`, always flowing — never finds one there.
        assert!(!write_lands(TargetBlock::Container, FlowKind::Water, FLOWING));
        assert!(write_lands(TargetBlock::Container, FlowKind::Water, FluidCell::WATER_SOURCE));
        assert!(write_lands(TargetBlock::Air, FlowKind::Water, FLOWING));
    }

    /// The turn's order: a lava cell touching water converts and does nothing else, even with a hole
    /// below and three source neighbours beside it.
    #[test]
    fn a_conversion_ends_the_turn() {
        let around = Around { below_takes: true, down_is_hole: true, sides: 0b1111, converts: true, water_touches: true, ..Around::default() };
        let turn = relax(FlowKind::Lava { fast: false }, FluidCell { amount: 8, falling: false, source: true }, around);
        assert_eq!(turn, Turn { contact: Some(LavaContact::Obsidian), ..Turn::default() });
    }
}

//! One relaxation for a flowing fluid: a bounded level that settles, converts to a source, and
//! writes below itself and beside itself.
//!
//! `fluid` holds the quantity (`Amount`) and the kind's parameters (`FlowKind`); every rule that
//! moves or classifies it is a row here. The generator is the **cell row** — a cell reads its
//! neighbourhood (`Around`) and writes cells — and the four rows of `ORDER` are one turn of it:
//! `Contact` is the **contact** row (a cell meets another kind and converts), `Settle`, `Down` and
//! `Outward` are the same cell row applied to the cell, the cell below and the four sides. The
//! level's decrement (`relax_level`) is the **clock**'s step toward a bound with its floor written
//! in; `compute_spread_directions` is one question over the **cell graph** (the basis' `ray` walks
//! a straight segment only — see the job report).
//!
//! Jar: `FlowingFluid`, `WaterFluid`, `LavaFluid`, `LiquidBlock`, `SimpleWaterloggedBlock`, each
//! row citing its bytecode range. Ported from the four fluid dossiers in `lab/results/`
//! (`local-20261118-2302-1-0-port-fluid-spread-distance`, `-20261114-2031-1-0-port-fluid-tick-delay`,
//! `-20261114-2033-1-0-port-water-source-neighbor-count`, `-20261114-1013-1-0-port-fluid-rules`).

use crate::fluid::{Amount, FlowKind, LavaContact, SpreadWrite, TargetBlock, TargetCell};
use crate::neighbor::Direction;

/// Returned by the slope search when no hole lies within `slope_find_distance`.
pub const NO_HOLE: u16 = 1000;

/// The order one turn visits its rules in. A later rule reads what the earlier ones decided:
/// `Down` feeds `Outward`'s gate, and `Settle` decides whether the cell is a source before that
/// gate reads `source`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// `LiquidBlock.shouldSpreadLiquid 0-170`: the cell itself becomes stone-like; the turn ends.
    Contact,
    /// `FlowingFluid.getNewLiquid 126-284`: the level the cell takes.
    Settle,
    /// `FlowingFluid.spread 23-55`: what the cell below takes.
    Down,
    /// `FlowingFluid.spread 56-149`: what the sides take, gated on the source count.
    Outward,
}

pub const ORDER: [Rule; 4] = [Rule::Contact, Rule::Settle, Rule::Down, Rule::Outward];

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

/// One turn of one cell, filled in `ORDER`. A contact conversion ends the turn: nothing settles
/// and nothing flows.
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

/// Everything one turn reads: six `Neighbours` and the gates over them. A caller that can see the
/// world answers these once — `below` is the cell below's four facts, `sides` is
/// `compute_spread_directions`' mask, and `below_takes` is the conjunction `sim` splits into
/// `can_maybe_down` and its replace/hold test.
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
    /// The directions outward flow may take.
    pub sides: u8,
    /// `FluidKind` may convert to a source here (`ultrawarm` and the fluid's own rule).
    pub converts: bool,
    /// `LiquidBlock.shouldSpreadLiquid`: water above or beside a lava cell.
    pub water_touches: bool,
    pub soul_soil_below: bool,
    pub blue_ice_touches: bool,
}

/// One whole turn: the rows of `ORDER`. A row reads what the earlier ones decided — `Settle`
/// decides whether the cell is a source before `Outward`'s gate reads it, and `Down` decides
/// whether outward needs three source neighbours.
pub fn relax(kind: FlowKind, cell: Amount, around: Around) -> Turn {
    let mut cell = cell;
    let mut turn = Turn::default();
    for rule in ORDER {
        match rule {
            Rule::Contact if matches!(kind, FlowKind::Lava { .. }) => {
                let (conversion, _) = should_spread_liquid(true, cell.source, around.water_touches,
                    around.soul_soil_below, around.blue_ice_touches);
                if conversion != LavaContact::None {
                    turn.contact = Some(conversion);
                    return turn;
                }
            }
            Rule::Settle => {
                turn.level = settle(kind, cell, around.cell, around.converts);
                cell = match turn.level {
                    Level::Takes(settled) => settled,
                    Level::Dries => Amount::EMPTY,
                    Level::Keeps => cell,
                };
                if cell.amount == 0 {
                    return turn;
                }
            }
            Rule::Down if around.below_takes => {
                turn.down = settle_amount(kind, around.below, around.converts);
            }
            Rule::Outward if around.sides != 0
                && spreads_to_sides(cell.source, turn.down.is_some(), around.down_is_hole,
                    around.cell.source_neighbors)
                && side_amount(cell, kind).is_some() =>
            {
                for (i, side) in around.side.into_iter().enumerate() {
                    if around.sides & (1 << i) != 0 && around.side_takes[i] {
                        turn.outward[i] = settle_amount(kind, side, around.converts);
                    }
                }
            }
            _ => {}
        }
    }
    turn
}

/// `FlowingFluid.getNewLiquid 126-284`: the level a cell settles to.
/// - `source_neighbors >= 2 && converts && below_solid_or_same_source`: it becomes a source;
/// - else `fed_from_above`: full and falling;
/// - else the strongest side minus `drop_off`, floored at 0 (the cell dries).
pub fn settle(kind: FlowKind, cell: Amount, around: Neighbours, converts: bool) -> Level {
    if cell.source {
        return Level::Keeps;
    }
    if around.source_neighbors >= 2 && converts && around.below_solid_or_same_source {
        return Level::Takes(Amount::WATER_SOURCE);
    }
    if around.fed_from_above {
        return Level::Takes(Amount { amount: 8, falling: true, source: false });
    }
    match after_drop(Amount { amount: around.strongest_side, falling: false, source: false }, kind.drop_off()) {
        Some(next) => Level::Takes(next),
        None => Level::Dries,
    }
}

/// `getNewLiquid` as `sim` asks it for a non-source cell: a dry result is amount 0, which `sim`
/// reads as "the fluid leaves the cell".
#[inline]
pub fn get_new_liquid(
    kind: FlowKind,
    max_neighbor_amount: u8,
    source_neighbors: u8,
    fed_from_above: bool,
    can_convert_to_source: bool,
    below_solid_or_same_source: bool,
) -> Amount {
    let around = Neighbours { fed_from_above, source_neighbors, strongest_side: max_neighbor_amount,
        below_solid_or_same_source };
    settle_amount(kind, around, can_convert_to_source).unwrap_or(Amount::EMPTY)
}

/// The settle row's answer as the amount written, or `None` when the cell dries. This is the
/// `Down` and `Outward` form of the same row: they ask it of another cell and write the answer.
#[inline]
pub fn settle_amount(kind: FlowKind, around: Neighbours, converts: bool) -> Option<Amount> {
    match settle(kind, Amount::EMPTY, around, converts) {
        Level::Takes(next) => Some(next),
        _ => None,
    }
}

/// The clock's step with the floor written in: `value - decay`, floored at 0 and capped at `cap`.
/// Total on `u8`, and the bound is a parameter, not a literal at the use site. Its rows are the
/// fluid's level and carry (`drop_off`, 8) and the redstone wire's `incoming - 1` (1, 15).
#[inline]
pub const fn relax_level(value: u8, decay: u8, cap: u8) -> u8 {
    // Rust has no `min` on integers in a `const fn` yet; this is the same cap as `.min(cap)`.
    let relaxed = value.saturating_sub(decay);
    if relaxed > cap { cap } else { relaxed }
}

/// The fluid's gate on [`relax_level`]: `None` when nothing is left to give. Both the level
/// (`settle`) and the outward carry (`side_amount`) are this function.
#[inline]
pub const fn after_drop(amount: Amount, drop_off: u8) -> Option<Amount> {
    let level = relax_level(amount.amount, drop_off, Amount::CAP);
    if level > 0 {
        Some(Amount { amount: level, falling: false, source: false })
    } else {
        None
    }
}

/// `FlowingFluid.spreadToSides 0-10`: the amount spread sideways into an open cell, or `None` when
/// the cell does not spread. A falling cell spreads at the forced level 7 (`bipush 7`), which is
/// not `8 - drop_off`: lava's `drop_off` 2 would give 6.
#[inline]
pub const fn side_amount(from: Amount, kind: FlowKind) -> Option<Amount> {
    if from.falling {
        Some(Amount { amount: 7, falling: false, source: false })
    } else {
        after_drop(from, kind.drop_off())
    }
}

/// `FlowingFluid.spread 23-149`: downhill before outward. With downhill taken, the sides spread only
/// with three source neighbours; with downhill blocked, a source or a dry downhill cell spreads.
#[inline]
pub const fn spreads_to_sides(
    source_cell: bool,
    down_open: bool,
    down_is_hole: bool,
    source_neighbors: u8,
) -> bool {
    if down_open {
        source_neighbors >= 3
    } else {
        source_cell || !down_is_hole
    }
}

/// `FlowingFluid.spreadTo 6-65` / `LavaFluid.spreadTo 0-81` / `SimpleWaterloggedBlock.canPlaceLiquid
/// 0-13`: the shape of one write, a row of the target cell's class. Lava falling into water becomes
/// stone on a liquid block and only fizzles otherwise; a container takes the fluid waterlogged;
/// anything else takes a level.
pub fn spread_write(lava: bool, direction: Direction, target: TargetCell) -> SpreadWrite {
    if lava && direction == Direction::Down && target.fluid_is_water {
        return if target.block_is_liquid {
            SpreadWrite::Stone
        } else {
            SpreadWrite::FizzOnly
        };
    }
    match target.block {
        TargetBlock::Container => SpreadWrite::PlaceLiquid,
        TargetBlock::Air | TargetBlock::Solid | TargetBlock::Destroyable => SpreadWrite::ReplaceFluid {
            legacy_level: target.new_legacy_level,
        },
    }
}

/// `SimpleWaterloggedBlock.canPlaceLiquid 0-13`: only a water **source** waterlogs a container;
/// flowing water never waterlogs dry stairs, slabs or containers. `sim` hands the conjunction in;
/// [`waterlogs`] is the rule itself, and the day `sim` calls it the identity goes.
#[inline]
pub const fn can_waterlog_container(fluid_is_water_source: bool) -> bool {
    fluid_is_water_source
}

/// `SimpleWaterloggedBlock.canPlaceLiquid` as the write rule reads it: the amount a container takes.
#[inline]
pub const fn waterlogs(kind: FlowKind, amount: Amount) -> bool {
    matches!(kind, FlowKind::Water) && amount.source
}

/// `LavaFluid.canBeReplacedWith 0-28`: water can enter lava only when `lava_height >= 4.0f / 9.0f`
/// (level 4 of 8). The threshold is the height because that is what the rule compares.
#[inline]
pub fn water_replaces_lava(lava_height: f32) -> bool {
    lava_height >= 4.0f32 / 9.0f32
}

/// `WaterFluid.canBeReplacedWith 0-24`: water is replaced only by a non-water fluid arriving from
/// `Direction::Down`.
#[inline]
pub const fn water_replaced_by(direction: Direction, incoming_is_water: bool) -> bool {
    matches!(direction, Direction::Down) && !incoming_is_water
}

/// `LiquidBlock.shouldSpreadLiquid 0-170`: the cell's conversion from water above or beside (never
/// below) or from soul soil under blue ice, and whether the cell keeps its scheduled tick. The flag
/// is `conversion == None` — one fact, spelled out for `sim`. This is the `Contact` rule of the turn.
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

/// 121-byte zero-alloc `SpreadContext` cache (`(dx, dz) in -5..=5`, exact radius for
/// `slope_find_distance <= 4`) storing memoized `passable` and `is_hole` queries without heap
/// allocation.
struct StackSpreadCache<P, H> {
    origin: (i32, i32),
    // Bit 0: pass_known, bit 1: pass_val, bit 2: hole_known, bit 3: hole_val.
    state: [u8; 121],
    passable: P,
    hole: H,
}

impl<P, H> StackSpreadCache<P, H>
where
    P: FnMut(i32, i32) -> bool,
    H: FnMut(i32, i32) -> bool,
{
    #[inline]
    fn idx(&self, x: i32, z: i32) -> Option<usize> {
        let dx = x - self.origin.0;
        let dz = z - self.origin.1;
        if (-5..=5).contains(&dx) && (-5..=5).contains(&dz) {
            Some(((dx + 5) * 11 + (dz + 5)) as usize)
        } else {
            None
        }
    }

    /// One cached question: `hole` picks the half of the byte, so the two queries are one function.
    /// A cell outside the 11×11 the radius can reach is asked straight through.
    #[inline]
    fn ask(&mut self, x: i32, z: i32, hole: bool) -> bool {
        let Some(i) = self.idx(x, z) else {
            return if hole { (self.hole)(x, z) } else { (self.passable)(x, z) };
        };
        let (known, value) = if hole { (4u8, 8u8) } else { (1u8, 2u8) };
        let s = self.state[i];
        if s & known != 0 {
            return s & value != 0;
        }
        let answer = if hole { (self.hole)(x, z) } else { (self.passable)(x, z) };
        self.state[i] = s | known | if answer { value } else { 0 };
        answer
    }

    fn recurse(&mut self, max_dist: u8, from: (i32, i32), came_from: Direction, distance: u8) -> u16 {
        let mut best = NO_HOLE;
        for dir in Direction::HORIZONTAL {
            if dir == came_from {
                continue;
            }
            let [sx, _, sz] = dir.step();
            let next = (from.0 + sx, from.1 + sz);
            if !self.ask(next.0, next.1, false) {
                continue;
            }
            if self.ask(next.0, next.1, true) {
                return distance as u16;
            }
            if distance < max_dist {
                let d = self.recurse(max_dist, next, dir.opposite(), distance + 1);
                if d < best {
                    best = d;
                }
            }
        }
        best
    }
}

/// Zero-alloc memoized `FlowingFluid.getSpread 0-231`: returns `(dir_bitmask, min_distance)` where
/// bit `i` corresponds to `Direction::HORIZONTAL[i]` (`N=0, E=1, S=2, W=3`). The nearest hole wins;
/// ties keep every direction at that distance; `can_replace(dir)` is checked only after minimum
/// distance selection (`@192-207`).
///
/// The one question over the cell graph in this module: `passable` and `hole` are the graph, the
/// radius is the kind's, and the walk may turn (the basis' `ray` walks a straight segment only).
pub fn compute_spread_directions<P, H, R>(
    kind: FlowKind,
    origin: (i32, i32),
    passable: P,
    hole: H,
    mut can_replace: R,
) -> (u8, u16)
where
    P: FnMut(i32, i32) -> bool,
    H: FnMut(i32, i32) -> bool,
    R: FnMut(Direction) -> bool,
{
    let mut cache = StackSpreadCache {
        origin,
        state: [0; 121],
        passable,
        hole,
    };
    let max_dist = kind.slope_find_distance();
    let mut min_dist = NO_HOLE;
    let mut raw_mask = 0u8;

    for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
        let [sx, _, sz] = dir.step();
        let nx = origin.0 + sx;
        let nz = origin.1 + sz;
        if !cache.ask(nx, nz, false) {
            continue;
        }
        let d = if cache.ask(nx, nz, true) {
            0
        } else {
            cache.recurse(max_dist, (nx, nz), dir.opposite(), 1)
        };
        if d < min_dist {
            min_dist = d;
            raw_mask = 1 << i;
        } else if d == min_dist {
            raw_mask |= 1 << i;
        }
    }

    let mut final_mask = 0u8;
    for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
        if (raw_mask & (1 << i)) != 0 && can_replace(dir) {
            final_mask |= 1 << i;
        }
    }
    (final_mask, min_dist)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fluid::FluidCell;

    /// `FlowingFluid.getSlopeDistance 0-150`, unmemoized: the oracle the memoized search is judged
    /// by. Test-only; the law reaches the search through `compute_spread_directions`.
    fn slope_distance<P, H>(
        kind: FlowKind,
        from: (i32, i32),
        came_from_dir: Direction,
        distance: u8,
        passable: &mut P,
        hole: &mut H,
    ) -> u16
    where
        P: FnMut(i32, i32) -> bool,
        H: FnMut(i32, i32) -> bool,
    {
        let mut best = NO_HOLE;
        for dir in Direction::HORIZONTAL {
            if dir == came_from_dir {
                continue;
            }
            let [sx, _, sz] = dir.step();
            let next = (from.0 + sx, from.1 + sz);
            if !passable(next.0, next.1) {
                continue;
            }
            if hole(next.0, next.1) {
                return distance as u16;
            }
            if distance < kind.slope_find_distance() {
                let d = slope_distance(kind, next, dir.opposite(), distance + 1, passable, hole);
                if d < best {
                    best = d;
                }
            }
        }
        best
    }

    #[test]
    fn stack_memoized_spread_matches_unmemoized_dfs_on_mazes() {
        let mut rng = 0x517c_c1b7_2722_0a95u64;
        for trial in 0..40 {
            let mut blocked = [[false; 13]; 13];
            let mut holes = [[false; 13]; 13];
            for x in 0..13 {
                for z in 0..13 {
                    rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                    if (rng >> 60) < 4 {
                        blocked[x][z] = true;
                    } else if (rng >> 56) & 15 == 0 {
                        holes[x][z] = true;
                    }
                }
            }
            blocked[6][6] = false;
            holes[6][6] = false;

            let kind = if trial % 2 == 0 { FlowKind::Water } else { FlowKind::Lava { fast: false } };
            let passable = |x: i32, z: i32| {
                let ix = (x + 6) as usize;
                let iz = (z + 6) as usize;
                ix < 13 && iz < 13 && !blocked[ix][iz]
            };
            let hole = |x: i32, z: i32| {
                let ix = (x + 6) as usize;
                let iz = (z + 6) as usize;
                ix < 13 && iz < 13 && holes[ix][iz]
            };

            let (memo_mask, memo_min) = compute_spread_directions(kind, (0, 0), passable, hole, |_| true);

            let mut ref_min = NO_HOLE;
            let mut ref_mask = 0u8;
            let mut p = passable;
            let mut h = hole;
            for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
                let [sx, _, sz] = dir.step();
                if !p(sx, sz) { continue; }
                let d = if h(sx, sz) { 0 } else { slope_distance(kind, (sx, sz), dir.opposite(), 1, &mut p, &mut h) };
                if d < ref_min {
                    ref_min = d;
                    ref_mask = 1 << i;
                } else if d == ref_min {
                    ref_mask |= 1 << i;
                }
            }
            assert_eq!((memo_mask, memo_min), (ref_mask, ref_min), "trial {trial}");
        }
    }

    /// The relaxation's order: a lava cell touching water converts and does nothing else, even with
    /// a hole below and three source neighbours beside it.
    #[test]
    fn a_conversion_ends_the_turn() {
        let cell = FluidCell { amount: 8, falling: false, source: true };
        let around = Around {
            below_takes: true,
            down_is_hole: true,
            sides: 0b1111,
            converts: true,
            water_touches: true,
            ..Around::default()
        };
        let turn = relax(FlowKind::Lava { fast: false }, cell, around);
        assert_eq!(turn.contact, Some(LavaContact::Obsidian));
        assert_eq!(turn.level, Level::Keeps);
        assert_eq!(turn.down, None);
        assert_eq!(turn.outward, [None; 4]);
    }
}

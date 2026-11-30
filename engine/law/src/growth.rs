//! `growth`: a cell that acts on a random tick. One recurrence — the wait it draws, the predicate
//! over its neighbourhood it must pass, and the cell it becomes — with every kind a row.
//!
//! `CropBlock.randomTick`, `SugarCaneBlock.randomTick`, `CactusBlock.randomTick`,
//! `GrowingPlantHeadBlock.randomTick` (kelp), `IceBlock.randomTick`, `SnowLayerBlock.randomTick`.
//! The stage tables (ages, stage flags, layers) are the cell's own properties, so the row names
//! only its values.
//!
//! What it decomposes into, and what it does not:
//! - **Not `basis::clock`.** A clock counts a fixed step per tick (`Clock { step, at, reset }`).
//!   A random tick draws: `nextInt(n) == 0` (a crop, a sapling, bamboo) and `nextDouble() < p`
//!   (kelp) are memoryless, so no step and no threshold can express them. `Wait` is that row; the
//!   cane's age 0..15 *is* a `clock` row, stepped once per random tick, and it shows where the two
//!   differ: the cane acts on every random tick and counts, the crop draws and does not count.
//! - **`basis::cell` answers the neighbourhood**, except the light. Light is not a cell fact:
//!   `getRawBrightness`, `getMaxLocalRawBrightness` and `getBrightness(BLOCK, …)` are a second
//!   query, so [`around`] reads them from [`crate::light::Brightness`] — the plane a world has, or
//!   a row's own answers — and never from a number handed alongside. The same goes for the
//!   `GROWS_CROPS` tag (farmland) and for the random-tick cadence itself, which is the world
//!   model's (three cells per section per tick), not the cell's.
//! - **The crop's speed is `basis::scale`** over a 3×3 of the cells below: a base under gated
//!   factors (moisture, the same crop beside and around it), then one halving.
//!
//! A row is `(Wait, &[Need], what it becomes, the two flags)`; `act` is the whole recurrence.
//!
//! Not every kind the world grows is this recurrence, and the rows say which are not:
//! - **Ice and snow forming is not a random tick.** `SnowAndFreezeFeature` (and powder snow's
//!   freezing) place them from a worldgen step; the rows here are their random tick, which melts.
//! - **A sapling becomes a tree**, not a cell: that is the structure generator, so no row.
//! - **Vines, mushrooms and grass spread** write a cell they choose from their own draws (a face,
//!   a direction, a random offset), so their `becomes` is a write set over a region, not two
//!   cells; the row shape here would have to grow a set. Bamboo's shoot is a stack with its own
//!   draws for the same reason.

use crate::basis::cell::{BlockId, StateId};
use crate::light::{Brightness, Channel};
use crate::BlockPos;

/// The wait a row draws on each random tick. The draw is the caller's, as every draw in this law
/// is (`fluid::spread_delay`'s `random_next_int_4`): the random tick's RNG is the world model's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wait {
    /// No draw: the predicate alone decides (ice, snow, the cane's age).
    Every,
    /// `random.nextInt(n) == 0`: the caller passes that draw's value.
    NextInt(i32),
    /// `random.nextDouble() < p`: the caller passes that draw's value.
    NextDouble(f64),
}

/// The two draws one random tick hands a cell, whichever the row asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Draw {
    pub next_int: i32,
    pub next_double: f64,
}

impl Wait {
    /// Whether the wait fires on this tick's draw.
    pub fn fires(self, draw: Draw) -> bool {
        match self {
            Wait::Every => true,
            Wait::NextInt(bound) => bound > 0 && draw.next_int == 0,
            Wait::NextDouble(p) => draw.next_double < p,
        }
    }
}

/// The light query's answers, as `around` reads them from the plane: a cell does not hold them
/// (`BlockGetter.getRawBrightness`, `getMaxLocalRawBrightness`, `Level.getBrightness(BLOCK, pos)`
/// and the cell's own `getLightDampening`), so one [`Brightness`] answers all four.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Light {
    /// `getRawBrightness(pos, 0)`: sky light with the ambient floor out to the sides.
    pub own: i32,
    /// `getMaxLocalRawBrightness(pos.above())`: what a shoot sees.
    pub above: i32,
    /// `getBrightness(BlockLight, pos)`: is ice or snow lit.
    pub block: i32,
    /// The cell's `getLightDampening`: ice 1, snow 0.
    pub dampening: i32,
}

/// The neighbourhood's answers, taken once per random tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Around {
    pub light: Light,
    /// The cell's own `age` value, when it has the property.
    pub age: i32,
    /// How many of the cell's own block stand below it.
    pub column: i32,
    /// `isEmptyBlock(pos.above())`.
    pub above_empty: bool,
    /// The cell above can be grown into (kelp: air or water).
    pub above_growable: bool,
}

/// One fact of the neighbourhood a row reads. A row lists the ones it needs; all must hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// `getRawBrightness(pos, 0) >= n` (a crop's own cell).
    OwnLight(i32),
    /// `getMaxLocalRawBrightness(pos.above()) >= n` (a shoot's cell).
    AboveLight(i32),
    /// `getBrightness(BlockLight, pos) > n - getLightDampening()` (ice, snow).
    BlockLight(i32),
    /// The cell above is empty.
    AboveEmpty,
    /// The cell above can be grown into.
    AboveGrowable,
    /// The cell's age is below `n`.
    AgeBelow(i32),
    /// The cell's age is exactly `n`.
    AgeIs(i32),
    /// Fewer than `n` of the cell's own block stand below it.
    ColumnBelow(i32),
    /// At least `n` of the cell's own block stand below it.
    ColumnAtLeast(i32),
}

impl Need {
    pub fn holds(self, around: &Around) -> bool {
        match self {
            Need::OwnLight(n) => around.light.own >= n,
            Need::AboveLight(n) => around.light.above >= n,
            Need::BlockLight(n) => around.light.block > n - around.light.dampening,
            Need::AboveEmpty => around.above_empty,
            Need::AboveGrowable => around.above_growable,
            Need::AgeBelow(n) => around.age < n,
            Need::AgeIs(n) => around.age == n,
            Need::ColumnBelow(n) => around.column < n,
            Need::ColumnAtLeast(n) => around.column >= n,
        }
    }
}

/// The neighbourhood's answers: the cells by the cell query, the light by the plane.
///
/// The cane and the cactus count with `while (level.getBlockState(pos.below(i)).is(this)) i++`,
/// so `column` is every cell of the same block down to the world's floor. The four light numbers are
/// asked of [`Brightness`], never handed in: `own` is `getRawBrightness(pos, 0)` (no sky darken),
/// `above` is `getMaxLocalRawBrightness(pos.above())` (the level's darken), `block` is
/// `getBrightness(BLOCK, pos)` and `dampening` is the cell's own.
pub fn around(
    world: &impl crate::basis::cell::WorldMut,
    pos: BlockPos,
    sky_darken: i32,
    light: &impl Brightness,
) -> Around {
    let cell = world.cell(pos);
    let above_pos = [pos[0], pos[1] + 1, pos[2]];
    let above = world.cell(above_pos);
    let mut column = 0;
    while pos[1] - 1 - column >= world.dims().min_y
        && world.cell([pos[0], pos[1] - 1 - column, pos[2]]).block() == cell.block()
    {
        column += 1;
    }
    Around {
        light: Light {
            own: i32::from(light.brightness(pos, 0)),
            above: i32::from(light.brightness(above_pos, sky_darken)),
            block: i32::from(light.level(Channel::Block, pos)),
            dampening: i32::from(light.dampening(pos)),
        },
        age: age(cell).unwrap_or(0),
        column,
        above_empty: above.is_air(),
        above_growable: above.is_air() || above.fluid_info(false).is_some(),
    }
}

/// Whether every fact a row needs holds.
pub fn holds(needs: &[Need], around: &Around) -> bool {
    needs.iter().all(|need| need.holds(around))
}

/// What the row leaves at the cell itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    /// Nothing: a plant that only extends upward.
    Idle,
    /// Its age one higher; the row's `AgeBelow` names where it stops.
    AgeStep,
    /// Its age back to 0: the counter a cane or a cactus grows on.
    Reset,
    /// Another block (ice becomes water, snow becomes air).
    Block(&'static str),
}

/// What the row leaves at the cell above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Above {
    /// Nothing.
    Idle,
    /// A block, at its default state (a cane, a cactus, a cactus flower).
    Block(&'static str),
    /// The cell's own block with its age cycled at `values` (kelp's head).
    NextAge(i32),
}

/// A growth row: what it becomes, how long, and what must be true, with the flags of its two writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rule {
    pub wait: Wait,
    pub needs: &'static [Need],
    pub own: Own,
    pub above: Above,
    /// `Level.setBlock`'s flag for the cell itself.
    pub own_flag: i32,
    /// `Level.setBlock`'s flag for the cell above.
    pub above_flag: i32,
}

/// The two cells a row writes, and the flags it writes them with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Writes {
    pub own: Option<StateId>,
    pub above: Option<StateId>,
    pub own_flag: i32,
    pub above_flag: i32,
}

/// `BlockState.getValue(AGE)`, as a number: `None` when the cell has no age.
pub fn age(cell: StateId) -> Option<i32> {
    cell.get("age").and_then(|value| value.parse().ok())
}

/// The cell with `age` set to `n`.
pub fn with_age(cell: StateId, n: i32) -> StateId {
    cell.with("age", &n.to_string())
}

/// The cell one age higher. A row's `AgeBelow` stops it at its maximum; without one, the age
/// cycles at the property's last value (`Property.cycle`).
pub fn age_step(cell: StateId) -> StateId {
    match age(cell) {
        Some(age) => with_age(cell, age + 1),
        None => cell,
    }
}

/// The cell whose age cycles at `values` (`Property.cycle`): kelp's head at 25 goes back to 0.
pub fn age_cycle(cell: StateId, values: i32) -> StateId {
    match age(cell) {
        Some(age) if values > 0 => with_age(cell, (age + 1) % values),
        _ => cell,
    }
}

/// One random tick at one cell: the writes the row makes, or nothing.
pub fn act(cell: StateId, around: &Around, rule: &Rule, draw: Draw) -> Option<Writes> {
    if !rule.wait.fires(draw) || !holds(rule.needs, around) {
        return None;
    }
    let own = match rule.own {
        Own::Idle => None,
        Own::AgeStep => Some(age_step(cell)),
        Own::Reset => Some(with_age(cell, 0)),
        Own::Block(name) => Some(BlockId::of(name).default_state()),
    };
    let above = match rule.above {
        Above::Idle => None,
        Above::Block(name) => Some(BlockId::of(name).default_state()),
        Above::NextAge(values) => Some(age_cycle(cell, values)),
    };
    (own.is_some() || above.is_some()).then_some(Writes { own, above, own_flag: rule.own_flag, above_flag: rule.above_flag })
}

// ---------------------------------------------------------------------------
// The crop's speed: `CropBlock.getGrowthSpeed`, a scale chain over the 3x3 below.
// ---------------------------------------------------------------------------

/// One cell of the 3×3 below a crop: whether it is in `BlockTags.GROWS_CROPS` (farmland) and
/// whether its `MOISTURE` is above 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ground {
    pub grows_crops: bool,
    pub moist: bool,
}

/// `CropBlock.getGrowthSpeed`: base 1, plus 1 per dry and 3 per wet `GROWS_CROPS` cell below
/// (a quarter for the eight that are not directly under it), then halved once if the same crop
/// stands on both sides, or failing that on one of the four diagonals.
///
/// `row` is the west-or-east neighbour and `column` the north-or-south one; `diagonal` is any of
/// the four diagonals. The order is the jar's: nine sums, then one halving.
pub fn crop_speed(below: [[Ground; 3]; 3], row: bool, column: bool, diagonal: bool) -> f32 {
    let mut speed = 1.0f32;
    // The jar sums the x offset outermost and the z offset inside it.
    for dx in 0..3 {
        for dz in 0..3 {
            let ground = below[dz][dx];
            let mut g = 0.0f32;
            if ground.grows_crops {
                g = 1.0;
                if ground.moist {
                    g = 3.0;
                }
            }
            if dx != 1 || dz != 1 {
                g /= 4.0;
            }
            speed += g;
        }
    }
    if row && column {
        speed /= 2.0;
    } else if diagonal {
        speed /= 2.0;
    }
    speed
}

/// `(int) (25.0F / getGrowthSpeed(…)) + 1`: the bound of the `nextInt` a crop draws, in `f32`.
pub fn crop_bound(speed: f32) -> i32 {
    (25.0f32 / speed) as i32 + 1
}

/// `CropBlock.randomTick`'s row for a farm of this speed, with the predicate the crop's own
/// maximum age gives it: `nextInt(bound) == 0` after light 9 and an age below that maximum. The
/// age is written with flag 2 (`setBlock`, no shape or neighbour update).
pub fn crop(needs: &'static [Need], speed: f32) -> Rule {
    Rule {
        wait: Wait::NextInt(crop_bound(speed)),
        needs,
        own: Own::AgeStep,
        above: Above::Idle,
        own_flag: 2,
        above_flag: 0,
    }
}

/// `wheat`, `carrots` and `potatoes`: seven ages, light 9 at the cell.
pub const CROP_AGE_7: &[Need] = &[Need::OwnLight(9), Need::AgeBelow(7)];
/// `beetroots`: three ages, light 9 at the cell.
pub const CROP_AGE_3: &[Need] = &[Need::OwnLight(9), Need::AgeBelow(3)];

// ---------------------------------------------------------------------------
// The rows. Ages and layer counts are the block's own property values (`states.tsv`); the
// numbers are the jar's literals, named on each row.
// ---------------------------------------------------------------------------

/// `SugarCaneBlock.randomTick` with the age below 15: the count steps, flag 260
/// (`SKIP_BLOCK_ENTITY_SIDEEFFECTS | INVISIBLE`).
pub const CANE_STEP: Rule = Rule {
    wait: Wait::Every,
    needs: &[Need::AboveEmpty, Need::ColumnBelow(2), Need::AgeBelow(15)],
    own: Own::AgeStep,
    above: Above::Idle,
    own_flag: 260,
    above_flag: 0,
};

/// `SugarCaneBlock.randomTick` at age 15: one cane above at flag 3 (`setBlockAndUpdate`), the age
/// back to 0 at flag 260.
pub const CANE_GROW: Rule = Rule {
    wait: Wait::Every,
    needs: &[Need::AboveEmpty, Need::ColumnBelow(2), Need::AgeIs(15)],
    own: Own::Reset,
    above: Above::Block("sugar_cane"),
    own_flag: 260,
    above_flag: 3,
};

/// `CactusBlock.randomTick` with the age below 15: the count steps, flag 260.
pub const CACTUS_STEP: Rule = Rule {
    wait: Wait::Every,
    needs: &[Need::AboveEmpty, Need::AgeBelow(15)],
    own: Own::AgeStep,
    above: Above::Idle,
    own_flag: 260,
    above_flag: 0,
};

/// `CactusBlock.randomTick` at age 15 under three cactuses or fewer: one cactus above at flag 3,
/// the age back to 0 at flag 260, and the neighbour update replayed by hand (the caller's).
pub const CACTUS_GROW: Rule = Rule {
    wait: Wait::Every,
    needs: &[Need::AboveEmpty, Need::ColumnBelow(2), Need::AgeIs(15)],
    own: Own::Reset,
    above: Above::Block("cactus"),
    own_flag: 260,
    above_flag: 3,
};

/// `CactusBlock.randomTick` at age 8 on a short cactus: a flower above with chance 0.1.
pub const CACTUS_FLOWER_SHORT: Rule = Rule {
    wait: Wait::NextDouble(0.1),
    needs: &[Need::AboveEmpty, Need::ColumnBelow(2), Need::AgeIs(8)],
    own: Own::Idle,
    above: Above::Block("cactus_flower"),
    own_flag: 0,
    above_flag: 3,
};

/// `CactusBlock.randomTick` at age 8 on a cactus three tall or more: a flower with chance 0.25.
pub const CACTUS_FLOWER_TALL: Rule = Rule {
    wait: Wait::NextDouble(0.25),
    needs: &[Need::AboveEmpty, Need::ColumnAtLeast(2), Need::AgeIs(8)],
    own: Own::Idle,
    above: Above::Block("cactus_flower"),
    own_flag: 0,
    above_flag: 3,
};

/// `GrowingPlantHeadBlock.randomTick` for kelp: below age 25, `nextDouble() < 0.14`, and water
/// above; the new head is the same block one age on, at flag 3. The old head becomes `kelp_plant`
/// through its own shape update, not from this row.
pub const KELP: Rule = Rule {
    wait: Wait::NextDouble(0.14),
    needs: &[Need::AgeBelow(25), Need::AboveGrowable],
    own: Own::Idle,
    above: Above::NextAge(26),
    own_flag: 0,
    above_flag: 3,
};

/// `IceBlock.randomTick`: block light above `11 - dampening` melts it to water. `ultraWarm`
/// dimensions remove it instead, which the row does not carry.
pub const ICE_MELT: Rule = Rule {
    wait: Wait::Every,
    needs: &[Need::BlockLight(11)],
    own: Own::Block("water"),
    above: Above::Idle,
    own_flag: 3,
    above_flag: 0,
};

/// `SnowLayerBlock.randomTick`: block light above 11 removes the layer (and drops its items,
/// which is the caller's).
pub const SNOW_MELT: Rule = Rule {
    wait: Wait::Every,
    needs: &[Need::BlockLight(11)],
    own: Own::Block("air"),
    above: Above::Idle,
    own_flag: 3,
    above_flag: 0,
};

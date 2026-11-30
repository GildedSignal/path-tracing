//! `growth`: a cell that acts on a random tick. One **cell** row — the draw it waits for, the facts
//! it needs, the cells it writes — and the age of the plants that count is a **clock** row
//! (`Crossing`) inside it: the crossing is the event that writes the cell above. The crop's speed is
//! **scale** (a base under gated terms) and its bound a closed form.
//!
//! Jar: `CropBlock.randomTick`, `SugarCaneBlock.randomTick`, `CactusBlock.randomTick`,
//! `GrowingPlantHeadBlock.randomTick` (kelp), `IceBlock.randomTick`, `SnowLayerBlock.randomTick`.
//! Not this recurrence, so no row: ice and snow *forming* (`SnowAndFreezeFeature`, a worldgen step);
//! a sapling (the structure generator); vines, mushrooms, grass and bamboo, whose cells are chosen
//! from their own draws. The random-tick cadence is the world model's, not the cell's.

use crate::basis::cell::{BlockId, StateId};
use crate::basis::clock::Crossing;
use crate::basis::scale::{self, Step};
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

/// The neighbourhood's answers, taken once per random tick: the cells by the cell query, the light by
/// the plane (`getRawBrightness(pos, 0)`, `getMaxLocalRawBrightness(pos.above())`,
/// `getBrightness(BLOCK, pos)` and the cell's own `getLightDampening` — a cell does not hold light,
/// so it is asked of one [`Brightness`] and never handed alongside).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Around {
    pub light: Light,
    /// The cell's own `age` value, when it has the property.
    pub age: i32,
    /// `while (level.getBlockState(pos.below(i)).is(this)) i++`: every cell of the same block below,
    /// down to the world's floor.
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

/// The cell query's one call: the cell, the cell above and the column below by
/// [`crate::basis::cell::WorldMut`], the four light numbers by [`Brightness`] (`sky_darken` is the
/// level's darken, which only the "above" question sees).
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
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Own {
    /// Nothing: a plant that only extends upward.
    Idle,
    /// Its age one higher; the row's `AgeBelow` names where it stops.
    AgeStep,
    /// Its age is a counter: [`Crossing`] steps it and reports the crossing, which is the row's
    /// event — the cell above is written only then (`SugarCaneBlock`, `CactusBlock`).
    Counter(Crossing<i32>),
    /// Another block (ice becomes water, snow becomes air).
    Block(&'static str),
}

impl Own {
    /// The cell's own write, and whether this row's event fired on it: a row with no counter is
    /// always at its crossing.
    fn write(self, cell: StateId) -> (Option<StateId>, bool) {
        match self {
            Own::Idle => (None, true),
            Own::AgeStep => (Some(age_step(cell)), true),
            Own::Block(name) => (Some(BlockId::of(name).default_state()), true),
            Own::Counter(counter) => {
                let mut age = age(cell).unwrap_or(0);
                let crossed = counter.tick(&mut age);
                (Some(with_age(cell, age)), crossed)
            }
        }
    }
}

/// What the row leaves at the cell above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Above {
    /// Nothing.
    Idle,
    /// A block at its default state (a cane, a cactus, a cactus flower), written when the row's
    /// event fires and every one of `needs` holds; when one does not, the row writes nothing.
    Block(&'static str, &'static [Need]),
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
    let (own, crossed) = rule.own.write(cell);
    let above = match rule.above {
        Above::Idle => None,
        Above::Block(..) if !crossed => None,
        Above::Block(name, needs) if holds(needs, around) => Some(BlockId::of(name).default_state()),
        Above::Block(..) => return None,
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
/// the four diagonals. The terms are summed in the jar's order (x outermost, z inside it) and the
/// halving is the last term, so the chain is the jar's arithmetic one step at a time.
pub fn crop_speed(below: [[Ground; 3]; 3], row: bool, column: bool, diagonal: bool) -> f32 {
    let mut steps = [Step::Add(0.0f32); 10];
    for dx in 0..3 {
        for dz in 0..3 {
            let ground = below[dz][dx];
            let mut g = 0.0f32;
            if ground.grows_crops {
                g = if ground.moist { 3.0 } else { 1.0 };
            }
            if dx != 1 || dz != 1 {
                g /= 4.0;
            }
            steps[dx * 3 + dz] = Step::Add(g);
        }
    }
    if (row && column) || diagonal {
        steps[9] = Step::Div(2.0);
    }
    scale::chain(1.0f32, &steps)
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
// numbers are the jar's literals, named or cited on each row.
// ---------------------------------------------------------------------------

/// The cane's and the cactus's age: a `clock` counter, one higher a firing, back to 0 past 15.
/// `at` is 16 because the age's band is `0..=15`: the step that would leave it is the crossing.
pub const CLIMB: Crossing<i32> = Crossing { step: 1, at: 16, land: 0 };

/// `SugarCaneBlock.randomTick@0-129`: one row. Below 15 the counter steps (flag 260,
/// `SKIP_BLOCK_ENTITY_SIDEEFFECTS | INVISIBLE`); at the crossing it places one cane above at flag 3
/// (`setBlockAndUpdate`) and starts again — but only with fewer than two canes below it, and then it
/// writes nothing at all (`@37-40`: `iconst_3`; `@0-8`: `isEmptyBlock`).
pub const SUGAR_CANE: Rule = Rule {
    wait: Wait::Every,
    needs: &[Need::AboveEmpty],
    own: Own::Counter(CLIMB),
    above: Above::Block("sugar_cane", &[Need::ColumnBelow(2)]),
    own_flag: 260,
    above_flag: 3,
};

/// `CactusBlock.randomTick@0-228`: the cane's row, one block name apart. Its flower is a draw at
/// age 8 (`@91-133`), not the crossing, so the two flower rows below stand on their own.
pub const CACTUS: Rule = Rule {
    above: Above::Block("cactus", &[Need::ColumnBelow(2)]),
    ..SUGAR_CANE
};

/// `CactusBlock.randomTick` at age 8 on a short cactus: a flower above with chance 0.1.
pub const CACTUS_FLOWER_SHORT: Rule = Rule {
    wait: Wait::NextDouble(0.1),
    needs: &[Need::AboveEmpty, Need::ColumnBelow(2), Need::AgeIs(8)],
    own: Own::Idle,
    above: Above::Block("cactus_flower", &[]),
    own_flag: 0,
    above_flag: 3,
};

/// `CactusBlock.randomTick` at age 8 on a cactus three tall or more: a flower with chance 0.25.
pub const CACTUS_FLOWER_TALL: Rule = Rule {
    wait: Wait::NextDouble(0.25),
    needs: &[Need::AboveEmpty, Need::ColumnAtLeast(2), Need::AgeIs(8)],
    own: Own::Idle,
    above: Above::Block("cactus_flower", &[]),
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

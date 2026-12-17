//! `growth`: a cell that acts on a tick. One **cell event** row — the draw it waits for, the facts it
//! needs, the cells it writes — and the age of the plants that count is a **clock** row
//! (`Crossing`) inside it: the crossing is the event that writes the cell above. The crop's speed is
//! **scale** (a base under gated terms) and its bound a closed form.
//!
//! Three events answer the same row: the **random tick** (`Wait`: one draw of each kind the caller
//! hands), the **tick a cell books on itself** at its place (`Booked`, `Delay`: the draw taken in
//! `onPlace`), and the **item use** bonemeal makes (a row whose wait is a `NextFloat` roll). A row
//! that draws more than once — the weathering cell's gate and its neighbourhood roll, an egg's chance
//! and its sound's pitch — takes the jar's stream (`math::RandomSource`): the draws are taken in the
//! order the level's random is spent in, because a draw the row skips parts the level's stream from
//! the jar's.
//!
//! Jar: `CropBlock.randomTick`, `SugarCaneBlock.randomTick`/`canSurvive`,
//! `CactusBlock.randomTick`/`canSurvive`, `GrowingPlantHeadBlock.randomTick`/`getStateForPlacement`
//! (kelp), `IceBlock.randomTick`, `SnowLayerBlock.randomTick`, `BambooStalkBlock.randomTick`/
//! `growBamboo`/`performBonemeal`, `CocoaBlock.randomTick`, `SaplingBlock.randomTick`/
//! `isBonemealSuccess`, `MangrovePropaguleBlock.randomTick`, `SweetBerryBushBlock.randomTick`/
//! `performBonemeal`/`useWithoutItem`/`entityInside`, `VineBlock.randomTick`,
//! `WildflowersBlock.performBonemeal`, `ShortDryGrassBlock.performBonemeal`,
//! `ChangeOverTimeBlock.changeOverTime` and `WeatheringCopper` (the copper that weathers),
//! `TurtleEggBlock.randomTick`/`stepOn`/`fallOn`, `SnifferEggBlock.onPlace`/`tick`,
//! `FrogspawnBlock.onPlace`/`tick`, `PowderSnowBlock.getCollisionShape`/`fallOn`.
//!
//! The other cells of the same dossier are rows of a module that already answers them, and a second
//! copy is the duplication the law forbids: farmland's moisture, its landing and `turnToDirt` are
//! `entity_contact`'s (its trample threshold `player`'s); a body held in a web, in powder snow or in
//! a berry bush is `climb::Surface::keep_of`'s; the honey slide, the wither rose, the berry bush's
//! hurt and powder snow's freeze are `core`'s `inside_block`; slime's landing and `stepOn` are
//! `core::fall_on` and `core::apply_grounded_step`; scaffolding's field — the distance that relaxes
//! `0..=7` — is `place::scaffolding_state`'s and its tick `sim`'s.
//!
//! Not this recurrence, so no row: ice and snow *forming* (`SnowAndFreezeFeature`, a worldgen step); a
//! sapling's or a propagule's tree (`TreeGrower.growTree`, the structure generator); the cells a
//! mushroom, a chorus flower or a budding amethyst picks from its own draws (a direction and a box
//! walk); a coral's `scheduleTick` at its `updateShape`; bonemeal's *spread*
//! (`findSpreadableNeighbourPos`, a shuffled horizontal list) and a sea pickle's box; the dried
//! ghast's `hydration_level` transformation; and the dragon egg, which does not hatch — it is a
//! `FallingBlock` whose `getDelayAfterPlace` is 5 (a `falling` row) and whose use teleports it (an
//! interaction).

use crate::basis::cell::{BlockId, StateId, WorldMut};
use crate::basis::clock::Crossing;
use crate::basis::scale::{self, Step};
use crate::light::{Brightness, Channel};
use crate::math::{JavaRandom, RandomSource};
use crate::neighbor::Direction;
use crate::{Aabb, BlockPos, Vec3};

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
    /// `random.nextFloat() < p`: the caller passes that draw's value. Java's float draw is its own
    /// stream (`next(24)`), not a double: a row that compares a float reads a float.
    NextFloat(f32),
}

/// The draws one random tick hands a cell, whichever the row asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Draw {
    pub next_int: i32,
    pub next_double: f64,
    pub next_float: f32,
}

impl Wait {
    /// Whether the wait fires on this tick's draw.
    pub fn fires(self, draw: Draw) -> bool {
        match self {
            Wait::Every => true,
            Wait::NextInt(bound) => bound > 0 && draw.next_int == 0,
            Wait::NextDouble(p) => draw.next_double < p,
            Wait::NextFloat(p) => draw.next_float < p,
        }
    }

    /// Whether this wait fires on a draw taken off the stream: the one place a gated row spends its
    /// draw. [`Wait::fires`] answers the same question for a draw the caller spent itself, and a bound
    /// of 0 or less spends nothing at all.
    pub fn fires_on(self, r: &mut impl RandomSource) -> bool {
        match self {
            Wait::Every => true,
            Wait::NextInt(bound) => bound > 0 && r.next_int(bound) == 0,
            Wait::NextDouble(p) => r.next_double() < p,
            Wait::NextFloat(p) => r.next_float() < p,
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
    /// `getRawBrightness(pos.above(), 0)`: the same cell, undarkened — what a bamboo's or a berry
    /// bush's shoot sees.
    pub raw_above: i32,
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
    /// `pos.below()`'s block: the soil a row demands (`TurtleEggBlock.onSand`, and the sniffer egg's
    /// `hatchBoost`). A cell's own properties are not here: they are the cell's, and [`Need`] reads
    /// them off it.
    pub below: &'static str,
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
    /// `getRawBrightness(pos.above(), 0) >= n` (bamboo, a berry bush: the sky's darken is not read).
    AboveRawLight(i32),
    /// `getBrightness(BlockLight, pos) > n - getLightDampening()` (ice, snow).
    BlockLight(i32),
    /// The cell above is empty.
    AboveEmpty,
    /// The cell above can be grown into.
    AboveGrowable,
    /// The block below is one of these: `BlockTags.SAND`, `BlockTags.SNIFFER_EGG_HATCH_BOOST`.
    BelowIn(&'static [&'static str]),
    /// The cell's property is below `n` (`IntegerProperty.getValue() < max`).
    Below(&'static str, i32),
    /// The cell's property is exactly this value (`getValue()` compared to a literal).
    Is(&'static str, &'static str),
    /// Fewer than `n` of the cell's own block stand below it.
    ColumnBelow(i32),
    /// At least `n` of the cell's own block stand below it.
    ColumnAtLeast(i32),
}

impl Need {
    pub fn holds(self, cell: StateId, around: &Around) -> bool {
        match self {
            Need::OwnLight(n) => around.light.own >= n,
            Need::AboveLight(n) => around.light.above >= n,
            Need::AboveRawLight(n) => around.light.raw_above >= n,
            Need::BlockLight(n) => around.light.block > n - around.light.dampening,
            Need::AboveEmpty => around.above_empty,
            Need::AboveGrowable => around.above_growable,
            Need::BelowIn(names) => names.contains(&around.below),
            // A cell without the property is not this row: the table named a property the block
            // does not carry, and reading it as 0 would write a state the jar never writes.
            Need::Below(property, n) => value(cell, property).is_some_and(|value| value < n),
            Need::Is(property, what) => cell.get(property) == Some(what),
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
    let below_pos = [pos[0], pos[1] - 1, pos[2]];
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
            raw_above: i32::from(light.brightness(above_pos, 0)),
            block: i32::from(light.level(Channel::Block, pos)),
            dampening: i32::from(light.dampening(pos)),
        },
        below: world.cell(below_pos).block().name(),
        column,
        above_empty: above.is_air(),
        above_growable: above.is_air() || above.fluid_info(false).is_some(),
    }
}

/// Whether every fact a row needs holds.
pub fn holds(needs: &[Need], cell: StateId, around: &Around) -> bool {
    needs.iter().all(|need| need.holds(cell, around))
}

/// What the row leaves at the cell itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Own {
    /// Nothing: a plant that only extends upward.
    Idle,
    /// Its property one higher (`CropBlock`'s age); the row's `Below` names where it stops.
    Step(&'static str),
    /// Its property cycled at `values` (`Property.cycle`): a sapling's stage, a hanging propagule's
    /// age.
    Cycle(&'static str, i32),
    /// Its property is a counter: [`Crossing`] steps it and reports the crossing, which is the row's
    /// event — the cell above is written only then (`SugarCaneBlock`, `CactusBlock`).
    Counter(&'static str, Crossing<i32>),
    /// Another block at its default state (ice becomes water, snow becomes air, short dry grass
    /// becomes the tall).
    Block(&'static str),
    /// Another block at the cell's own property values (`Block.withPropertiesOf`): the weathering
    /// copper keeps its shape — a slab's `type`, a door's `half` — as it rusts.
    Becomes(&'static str),
}

impl Own {
    /// The cell's own write, and whether this row's event fired on it: a row with no counter is
    /// always at its crossing.
    fn write(self, cell: StateId) -> (Option<StateId>, bool) {
        match self {
            Own::Idle => (None, true),
            Own::Step(property) => (Some(step(cell, property)), true),
            Own::Cycle(property, values) => (Some(cycle(cell, property, values)), true),
            Own::Block(name) => (Some(BlockId::of(name).default_state()), true),
            Own::Becomes(name) => (Some(becoming(cell, name)), true),
            Own::Counter(property, counter) => {
                let mut n = value(cell, property).unwrap_or(0);
                let crossed = counter.tick(&mut n);
                (Some(set(cell, property, n)), crossed)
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

/// `BlockState.getValue(property)`, as a number: `None` when the cell has no such property.
pub fn value(cell: StateId, property: &str) -> Option<i32> {
    cell.get(property).and_then(|value| value.parse().ok())
}

/// The cell with `property` set to `n`.
pub fn set(cell: StateId, property: &str, n: i32) -> StateId {
    cell.with(property, &n.to_string())
}

/// The cell one step on: a row's [`Own::Step`], and `CropBlock`'s age. A row's `Below` stops it at
/// its maximum; without one, the property's last value is the jar's own to clamp.
pub fn step(cell: StateId, property: &str) -> StateId {
    match value(cell, property) {
        Some(n) => set(cell, property, n + 1),
        None => cell,
    }
}

/// The cell whose property cycles at `values` (`Property.cycle`): kelp's head at 25 goes back to 0,
/// a sapling's stage at 1 back to 0.
pub fn cycle(cell: StateId, property: &str, values: i32) -> StateId {
    match value(cell, property) {
        Some(n) if values > 0 => set(cell, property, (n + 1) % values),
        _ => cell,
    }
}

/// The cell whose `age` cycles at `values` (`Property.cycle`): kelp's head at 25 goes back to 0. A row
/// that writes the cell above is this call ([`Above::NextAge`]), so the name stays the age's.
pub fn age_cycle(cell: StateId, values: i32) -> StateId {
    cycle(cell, "age", values)
}

/// `Block.withPropertiesOf(state)`: block `name` at the cell's own property values, the properties it
/// does not have taking the new block's default. `WeatheringCopper.getNext` is this call
/// (`next.withPropertiesOf(state)`), which is how a copper slab stays a slab and a lit bulb keeps its
/// `lit` as it rusts.
pub fn becoming(cell: StateId, name: &str) -> StateId {
    let full = format!("minecraft:{}", BlockId::of(name).name());
    StateId::parse(&full, |property| cell.get(property))
        .unwrap_or_else(|reason| panic!("{name}: {reason}"))
}

/// The cell's `age` value, when it has the property.
pub fn age(cell: StateId) -> Option<i32> {
    value(cell, "age")
}

/// One cell event at one cell: the writes the row makes, or nothing.
pub fn act(cell: StateId, around: &Around, rule: &Rule, draw: Draw) -> Option<Writes> {
    if !rule.wait.fires(draw) || !holds(rule.needs, cell, around) {
        return None;
    }
    let (own, crossed) = rule.own.write(cell);
    let above = match rule.above {
        Above::Idle => None,
        Above::Block(..) if !crossed => None,
        Above::Block(name, needs) if holds(needs, cell, around) => Some(BlockId::of(name).default_state()),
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
    // x outermost as the jar sums it: nothing off the farmland, `1` dry, `3` wet, and a quarter of it
    // for the eight cells the crop does not stand on.
    let mut steps = [Step::Add(0.0f32); 10];
    for dx in 0..3 {
        for dz in 0..3 {
            let ground = below[dz][dx];
            let term = if !ground.grows_crops { 0.0 } else if ground.moist { 3.0 } else { 1.0 };
            steps[dx * 3 + dz] = Step::Add(if dx == 1 && dz == 1 { term } else { term / 4.0 });
        }
    }
    if (row && column) || diagonal { steps[9] = Step::Div(2.0); }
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
    Rule { wait: Wait::NextInt(crop_bound(speed)), needs, own: Own::Step("age"), ..SET }
}

/// `wheat`, `carrots` and `potatoes`: seven ages, light 9 at the cell.
pub const CROP_AGE_7: &[Need] = &[Need::OwnLight(9), Need::Below("age", 7)];
/// `beetroots`: three ages, light 9 at the cell.
pub const CROP_AGE_3: &[Need] = &[Need::OwnLight(9), Need::Below("age", 3)];

// ---------------------------------------------------------------------------
// The rows. Ages and layer counts are the block's own property values (`states.tsv`); the
// numbers are the jar's literals, named or cited on each row.
// ---------------------------------------------------------------------------

/// The cane's and the cactus's age: a `clock` counter, one higher a firing, back to 0 past 15.
/// `at` is 16 because the age's band is `0..=15`: the step that would leave it is the crossing.
pub const CLIMB: Crossing<i32> = Crossing { step: 1, at: 16, land: 0 };

/// The three shapes a row's two `Level.setBlock` flags take: `SET` is `setBlock` at `2` (no shape or
/// neighbour update), `UPDATE` that same write at `3` (`setBlockAndUpdate`), and `GROWS` a row that
/// writes the cell above alone, at flag 3. A row states only what it changes of the shape it stands on.
const SET: Rule = Rule { wait: Wait::Every, needs: &[], own: Own::Idle, above: Above::Idle, own_flag: 2, above_flag: 0 };
const UPDATE: Rule = Rule { own_flag: 3, ..SET };
const GROWS: Rule = Rule { own_flag: 0, above_flag: 3, ..SET };

/// `SugarCaneBlock.randomTick@0-129`: one row. Below 15 the counter steps (flag 260,
/// `SKIP_BLOCK_ENTITY_SIDEEFFECTS | INVISIBLE`); at the crossing it places one cane above at flag 3
/// (`setBlockAndUpdate`) and starts again — but only with fewer than two canes below it, and then it
/// writes nothing at all (`@37-40`: `iconst_3`; `@0-8`: `isEmptyBlock`).
pub const SUGAR_CANE: Rule = Rule {
    wait: Wait::Every,
    needs: &[Need::AboveEmpty],
    own: Own::Counter("age", CLIMB),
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
    needs: &[Need::AboveEmpty, Need::ColumnBelow(2), Need::Is("age", "8")],
    above: Above::Block("cactus_flower", &[]),
    ..GROWS
};

/// `CactusBlock.randomTick` at age 8 on a cactus three tall or more: a flower with chance 0.25.
pub const CACTUS_FLOWER_TALL: Rule = Rule {
    wait: Wait::NextDouble(0.25),
    needs: &[Need::AboveEmpty, Need::ColumnAtLeast(2), Need::Is("age", "8")],
    above: Above::Block("cactus_flower", &[]),
    ..GROWS
};

/// `SugarCaneBlock.canSurvive@0-128`: a cane stands on a cane, or on `#supports_sugar_cane` with one
/// of the four cells beside *that* block — not beside the cane — holding
/// `#supports_sugar_cane_adjacently`, as a block or as a fluid. Its `tick@0-16` destroys the cell when
/// this says no, and its `updateShape` books that tick one tick out.
#[inline]
pub const fn cane_can_survive(below_is_cane: bool, below_supports: bool, beside_supports: bool) -> bool {
    below_is_cane || (below_supports && beside_supports)
}

/// `CactusBlock.canSurvive@0-131`: no solid block and no lava beside the cell (a cactus burns what it
/// touches), a floor of cactus or `#supports_cactus`, and no liquid in the cell above it.
#[inline]
pub const fn cactus_can_survive(beside_solid_or_lava: bool, below_holds: bool, above_liquid: bool) -> bool {
    !beside_solid_or_lava && below_holds && !above_liquid
}

/// `GrowingPlantHeadBlock.randomTick` for kelp: below age 25, `nextDouble() < 0.14`, and water
/// above; the new head is the same block one age on, at flag 3. The old head becomes `kelp_plant`
/// through its own shape update, not from this row.
pub const KELP: Rule = Rule {
    wait: Wait::NextDouble(0.14),
    needs: &[Need::Below("age", 25), Need::AboveGrowable],
    above: Above::NextAge(26),
    ..GROWS
};

/// `GrowingPlantHeadBlock.getStateForPlacement(random)@0-24`: a head enters the world at `nextInt(25)`
/// — the age's twenty-six values less the last, which only the row above can reach.
pub const KELP_PLACEMENT_BOUND: i32 = 25;

/// The head a placement leaves, from that draw's value.
pub fn kelp_placed(draw: i32) -> StateId {
    set(BlockId::of("kelp").default_state(), "age", draw)
}

/// `KelpBlock.getBlocksToGrowWhenBonemealed@0-1` = 1, and no draw is taken for it.
pub const KELP_MEAL_STALKS: i32 = 1;

/// `IceBlock.randomTick`: block light above `11 - dampening` melts it to water. `ultraWarm`
/// dimensions remove it instead, which the row does not carry.
pub const ICE_MELT: Rule = Rule { needs: &[Need::BlockLight(11)], own: Own::Block("water"), ..UPDATE };

/// `SnowLayerBlock.randomTick`: block light above 11 removes the layer (and drops its items,
/// which is the caller's).
pub const SNOW_MELT: Rule = Rule { needs: &[Need::BlockLight(11)], own: Own::Block("air"), ..UPDATE };

/// `CocoaBlock.randomTick@0-54`: `nextInt(5) == 0` and an age below 2 step the pod, at flag 2. No
/// light, no soil: the pod hangs on its log, which `canSurvive` asks elsewhere.
pub const COCOA: Rule = Rule { wait: Wait::NextInt(5), needs: &[Need::Below("age", 2)], own: Own::Step("age"), ..SET };

/// `SaplingBlock.randomTick@0-31` and `advanceTree@0-54`: light 9 above it and `nextInt(7) == 0`
/// take the shoot a stage on, at flag 260 (`SKIP_BLOCK_ENTITY_SIDEEFFECTS | INVISIBLE`). At stage 1
/// the same draw grows the tree (`TreeGrower.growTree`, the structure generator), which writes no
/// cell here: the row stops at the stage the cell can hold.
pub const SAPLING: Rule = Rule {
    wait: Wait::NextInt(7),
    needs: &[Need::AboveLight(9), Need::Is("stage", "0")],
    own: Own::Cycle("stage", 2),
    own_flag: 260,
    ..SET
};

/// `SaplingBlock.isBonemealSuccess@0-22`: `nextFloat() < 0.45` decides whether a bone meal spends the
/// tree at all, and it is the meal's only draw — `performBonemeal@0-9` then runs the same
/// `advanceTree` the random tick does.
pub const SAPLING_MEAL_ODDS: f32 = 0.45;

/// `SaplingBlock.performBonemeal@0-9` through `advanceTree@0-38`: the draw above, then the stage the
/// shoot can hold — one stage on at flag 260. At stage 1 the same call grows the tree
/// (`TreeGrower.growTree`), which writes no cell here, so the row stops at the stage.
pub fn sapling_meal(cell: StateId, r: &mut impl RandomSource) -> Option<Writes> {
    if !(r.next_float() < SAPLING_MEAL_ODDS) || value(cell, "stage") != Some(0) {
        return None;
    }
    Some(Writes { own: Some(cycle(cell, "stage", 2)), above: None, own_flag: 260, above_flag: 0 })
}

/// `MangrovePropaguleBlock.randomTick@29-53`: a hanging propagule that is not fully grown cycles its
/// age at flag 2; a grow draw is not taken at all on that branch (`@4-28`).
pub const MANGROVE_HANGING: Rule = Rule {
    needs: &[Need::Is("hanging", "true"), Need::Below("age", 4)],
    own: Own::Cycle("age", 4),
    ..SET
};

/// `MangrovePropaguleBlock.randomTick@7-28`: a propagule on the ground takes `nextInt(7) == 0` and
/// its parent's `advanceTree`, a stage on at flag 260. The tree at stage 1 is the generator's, as
/// the sapling's is.
pub const MANGROVE_GROUND: Rule = Rule {
    needs: &[Need::Is("hanging", "false"), Need::Is("stage", "0")],
    ..SAPLING
};

/// `WildflowersBlock.performBonemeal@0-60` with `isBonemealSuccess` = `true` (`@145-149`): below four
/// flowers, a bone meal adds one at flag 2, and no draw is taken. At four the jar pops a flower as an
/// item (`popResource`), which writes no cell.
pub const WILDFLOWERS_MEAL: Rule = Rule {
    needs: &[Need::Below("flower_amount", 4)],
    own: Own::Step("flower_amount"),
    ..SET
};

/// `ShortDryGrassBlock.performBonemeal@8` with `isBonemealSuccess` = `true` (`@37-41`): the short
/// grass becomes the tall one's default state, at flag 3 (`setBlockAndUpdate`), and no draw is taken.
pub const SHORT_DRY_GRASS_MEAL: Rule = Rule { own: Own::Block("tall_dry_grass"), ..UPDATE };

// ---------------------------------------------------------------------------
// The tall plants and the bush: a column that climbs, a bush that ripens, a vine that clings.
// ---------------------------------------------------------------------------

/// `BambooStalkBlock`'s ceiling: `getHeightAboveUpToMax` and `getHeightBelowUpToMax` both count to 16,
/// and a stalk never enters the cell that would make a column 17 tall.
pub const BAMBOO_MAX_HEIGHT: i32 = 16;

/// `BambooStalkBlock.randomTick@19-25`: `nextInt(3)`.
pub const BAMBOO_DRAW: i32 = 3;

/// `growBamboo@191-208`: the height at which a stalk draws for its stage — `height >= 11` — and the
/// odds it wins, `0.25`.
pub const BAMBOO_STAGE_HEIGHT: i32 = 11;
pub const BAMBOO_STAGE_ODDS: f32 = 0.25;

/// `growBamboo@211-215`: the column's last height, a `stage` 1 whatever it drew.
pub const BAMBOO_TOP_HEIGHT: i32 = 15;

/// The three cells `growBamboo@0-278` writes, all at flag 3: the two under the new stalk that carry
/// its leaves down (only a `large` stalk costs them) and the stalk itself at `pos.above()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bamboo {
    pub below: Option<StateId>,
    pub below2: Option<StateId>,
    pub above: StateId,
}

/// `BambooStalkBlock.growBamboo@0-278`: the stalk a column of `height` puts above it, and the leaves
/// it costs the two cells below. `cell` is the stalk the tick ran on; `below` and `below2` are the
/// cells the leaves come from, which is why they arrive as states and not names.
pub fn bamboo_grow(cell: StateId, below: StateId, below2: StateId, height: i32, r: &mut impl RandomSource) -> Bamboo {
    let bamboo = BlockId::of("bamboo");
    let stalk = |state: StateId| state.block() == bamboo;
    // `if (height >= 1)`: a stalk off the ground takes its leaves off the cell below it — `small`
    // over bare bamboo, `large` over one that already has leaves.
    let leaves = if height < 1 || !stalk(below) {
        "none"
    } else if below.get("leaves") == Some("none") {
        "small"
    } else {
        "large"
    };
    // The leaves a `large` stalk costs: the cell below keeps `small`, the one below that loses them.
    let (under, under2) = match (leaves, stalk(below2)) {
        ("large", true) => (Some(below.with("leaves", "small")), Some(below2.with("leaves", "none"))),
        _ => (None, None),
    };
    // `AGE`: thick when the old top was thick, or when a stalk stands under it at all.
    let age = if value(cell, "age") == Some(1) || stalk(below) { 1 } else { 0 };
    // `STAGE`: eleven high draws once (the row's only draw), and the column's last cell is a stage 1
    // whatever it drew.
    let stage = if height >= BAMBOO_STAGE_HEIGHT {
        r.next_float() < BAMBOO_STAGE_ODDS || height == BAMBOO_TOP_HEIGHT
    } else {
        height == BAMBOO_TOP_HEIGHT
    };
    let (age, stage) = (age.to_string(), i32::from(stage).to_string());
    Bamboo {
        below: under,
        below2: under2,
        above: StateId::of(bamboo, &[("age", &age), ("leaves", leaves), ("stage", &stage)]),
    }
}

/// `BambooStalkBlock.randomTick@0-80`: a thin stalk (`stage` 0) draws `nextInt(3)` and, under open sky
/// at light 9 with fewer than fifteen stalks below it (`getHeightBelowUpToMax + 1 < 16`), grows one.
/// The stage is asked before the draw, so a thick stalk spends none.
pub fn bamboo_tick(cell: StateId, around: &Around, below: StateId, below2: StateId, r: &mut impl RandomSource) -> Option<Bamboo> {
    if !Need::Is("stage", "0").holds(cell, around) || !Wait::NextInt(BAMBOO_DRAW).fires_on(r) {
        return None;
    }
    let open = [Need::AboveEmpty, Need::AboveRawLight(9), Need::ColumnBelow(BAMBOO_MAX_HEIGHT - 1)];
    holds(&open, cell, around).then(|| bamboo_grow(cell, below, below2, around.column + 1, r))
}

/// `BambooStalkBlock.performBonemeal@0-136`, its `isBonemealSuccess` being `true` (`@0-1`): `1 +
/// nextInt(2)` stalks, the loop climbing the column and stopping at the ceiling of 16 or at a cell
/// that cannot take one — a `stage` 1, a cell above that is not empty, a height outside the build.
/// `takes` answers that last guard, because it reads two cells of the column; each stalk grows with
/// [`bamboo_grow`] at its own height, which is the loop's `i` and climbs with it.
pub fn bamboo_meal(above: i32, below: i32, mut takes: impl FnMut(i32) -> bool, r: &mut impl RandomSource) -> i32 {
    let stalks = 1 + r.next_int(2);
    let mut height = above + below + 1;
    let mut grown = 0;
    for _ in 0..stalks {
        if height >= BAMBOO_MAX_HEIGHT || !takes(height) {
            break;
        }
        grown += 1;
        height += 1;
    }
    grown
}

/// `SweetBerryBushBlock.randomTick@0-87`: an age under 3 draws `nextInt(5)` and, with light 9 above it,
/// ripens one stage at flag 2. The age is read before the draw.
pub const BERRY_BUSH: Rule = Rule {
    wait: Wait::NextInt(5),
    needs: &[Need::Below("age", 3), Need::AboveRawLight(9)],
    own: Own::Step("age"),
    ..SET
};

/// `SweetBerryBushBlock.performBonemeal@0-44` with its `isBonemealSuccess` = `true` (`@0-1`): `min(3,
/// age + 1)` at flag 2, and no draw. [`Need::Below`] stops the step at the third age, which is the
/// same `min`.
pub const BERRY_BUSH_MEAL: Rule = Rule { needs: &[Need::Below("age", 3)], own: Own::Step("age"), ..SET };

/// `SweetBerryBushBlock.entityInside@116-174`: the move a body may still be hurt at, `0.003` as the
/// jar's float widens it (`0.003000000026077032`) — under it on both axes, and the bush's thorns bite.
pub const BERRY_BRUSH: f64 = 0.003000000026077032;

/// `SweetBerryBushBlock.useWithoutItem@0-141`: a bush past its first age is picked — `age` back to 1 at
/// flag 2 — and the sound's pitch is the row's one draw, `0.8 + 0.4 * nextFloat`. A bush at age 1 or 0
/// hands the use to its parent (`VegetationBlock`), which is not this row.
pub fn berry_picked(cell: StateId, r: &mut impl RandomSource) -> Option<Writes> {
    if !value(cell, "age").is_some_and(|age| age > 1) {
        return None;
    }
    let _pitch = r.next_float();
    Some(Writes { own: Some(set(cell, "age", 1)), above: None, own_flag: 2, above_flag: 0 })
}

/// `SweetBerryBushBlock.entityInside@116-174`: a bush past age 0 hurts a body that barely moved —
/// `x² + z² > 0` on the move it was given and both `|dx|` and `|dz|` under [`BERRY_BRUSH`], for `1.0`.
/// The stuck multiplier `(0.8, 0.75, 0.8)` is the body's row (`climb::Surface::keep_of`), answered for
/// every cell the body stands in; the hurt is this cell's own.
pub fn berry_hurts(cell: StateId, moved: Vec3) -> bool {
    value(cell, "age").is_some_and(|age| age != 0)
        && moved.x * moved.x + moved.z * moved.z > 0.0
        && moved.x.abs() < BERRY_BRUSH
        && moved.z.abs() < BERRY_BRUSH
}

/// The stream a vine's tick draws from: [`RandomSource`]'s three and the one bit `nextBoolean` spends,
/// which the law's stream trait does not carry (`BitRandomSource.nextBoolean` is `next(1) != 0`). A row
/// that draws a bit asks for this, so the count and the order of the bits stay the law's.
pub trait Bits: RandomSource {
    fn next_boolean(&mut self) -> bool;
}

impl Bits for JavaRandom {
    fn next_boolean(&mut self) -> bool { JavaRandom::next_boolean(self) }
}

/// `VineBlock.randomTick@22-31`: `nextInt(4)` gates the tick, and `Direction.getRandom` its `nextInt(6)`.
pub const VINE_DRAW: i32 = 4;

/// `VineBlock.canSpread@43-105`: five vines are the box's budget and the fifth ends the spread — the
/// counter starts at 5, a vine takes one off it, and a count at 0 refuses.
pub const VINE_BUDGET: i32 = 5;

/// `VineBlock.randomTick@391-403`: the extra branch's `nextFloat() < 0.05`.
pub const VINE_ODDS: f32 = 0.05;

/// `VineBlock.canSpread@0-105`'s box: `(-4, -1, -4) .. (4, 1, 4)` closed about the cell.
pub const VINE_BOX: i32 = 4;

/// The one cell a vine's tick writes, and the state it leaves there: the vine's own cell (a face turned
/// on), a neighbour (a new vine clinging to that neighbour), or the cell above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spread {
    pub at: BlockPos,
    pub state: StateId,
}

/// `VineBlock.getPropertyForFace@0-30`: a horizontal vine has a property per side, the one above `up`,
/// and nothing for `down` — a vine never hangs from below.
fn face_property(dir: Direction) -> Option<&'static str> {
    match dir {
        Direction::Up => Some("up"),
        Direction::North => Some("north"),
        Direction::South => Some("south"),
        Direction::West => Some("west"),
        Direction::East => Some("east"),
        Direction::Down => None,
    }
}

/// Whether the cell holds a face toward `dir`.
fn face(cell: StateId, dir: Direction) -> bool {
    face_property(dir).is_some_and(|property| cell.get(property) == Some("true"))
}

/// The cell with `dir`'s face turned on.
fn put(cell: StateId, dir: Direction) -> StateId {
    let property = face_property(dir).expect("a vine's face");
    cell.with(property, "true")
}

/// The number of vines in [`VINE_BOX`] about the cell, which is the budget's one query.
pub fn vines_in(world: &impl WorldMut, pos: BlockPos) -> i32 {
    let vine = BlockId::of("vine");
    let mut n = 0;
    for dy in -1..=1 {
        for dz in -VINE_BOX..=VINE_BOX {
            for dx in -VINE_BOX..=VINE_BOX {
                if world.cell([pos[0] + dx, pos[1] + dy, pos[2] + dz]).block() == vine {
                    n += 1;
                }
            }
        }
    }
    n
}

/// `VineBlock.canSpread@0-105`: at most four vines in the box, so the fifth ends the spread.
pub fn vine_spreads(in_box: i32) -> bool { in_box < VINE_BUDGET }

/// `VineBlock.hasHorizontalConnection@0-69`: any of the four side faces.
fn has_side(cell: StateId) -> bool { Direction::HORIZONTAL.iter().any(|side| face(cell, *side)) }

/// `VineBlock.randomTick@0-656`: one tick, one write. The vine climbs the block it holds — the face the
/// direction names, a neighbour's face, or the cell above — and every branch is a write at flag 2.
///
/// `spread` is the `spread_vines` game rule (an off rule spends no draw at all); `accepts` is
/// `MultifaceBlock.canAttachTo`, the one predicate of the row the law does not own, so the world that
/// answers it is handed in: it says whether the block at a cell can hold a vine that faces `dir`.
pub fn vine_tick(
    world: &impl WorldMut,
    pos: BlockPos,
    spread: bool,
    accepts: impl Fn(BlockPos, Direction) -> bool,
    r: &mut impl Bits,
) -> Option<Spread> {
    if !spread || r.next_int(VINE_DRAW) != 0 {
        return None;
    }
    let cell = world.cell(pos);
    // `Direction.getRandom(random)`: one of the six, in the order `Direction.values()` names them.
    let dir = Direction::ALL[r.next_int(Direction::ALL.len() as i32) as usize];
    let above = Direction::Up.relative(pos);
    if dir.is_horizontal() && !face(cell, dir) {
        // Beside the vine: a new one, on the neighbour's face or on the face of the cell beside it.
        if !vine_spreads(vines_in(world, pos)) {
            return None;
        }
        let at = dir.relative(pos);
        if world.cell(at).is_air() {
            let (cw, ccw) = (dir.clockwise(), dir.counter_clock_wise());
            let (beside_cw, beside_ccw) = (cw.relative(at), ccw.relative(at));
            let (on_cw, on_ccw) = (face(cell, cw), face(cell, ccw));
            let fresh = BlockId::of("vine").default_state();
            if on_cw && accepts(beside_cw, cw) {
                return Some(Spread { at, state: put(fresh, cw) });
            }
            if on_ccw && accepts(beside_ccw, ccw) {
                return Some(Spread { at, state: put(fresh, ccw) });
            }
            let opposite = dir.opposite();
            if on_cw && world.cell(beside_cw).is_air() && accepts(cw.relative(pos), opposite) {
                return Some(Spread { at: beside_cw, state: put(fresh, opposite) });
            }
            if on_ccw && world.cell(beside_ccw).is_air() && accepts(ccw.relative(pos), opposite) {
                return Some(Spread { at: beside_ccw, state: put(fresh, opposite) });
            }
            return (r.next_float() < VINE_ODDS && accepts(above, Direction::Up))
                .then(|| Spread { at: above, state: put(fresh, Direction::Up) });
        }
        return accepts(at, dir).then(|| Spread { at: pos, state: put(cell, dir) });
    }
    if dir == Direction::Up && pos[1] < world.dims().max_y {
        // The ceiling branch: the cell above holds, or a vine climbs onto it with the sides it kept.
        if accepts(above, Direction::Up) {
            return Some(Spread { at: pos, state: put(cell, Direction::Up) });
        }
        if world.cell(above).is_air() {
            if !vine_spreads(vines_in(world, pos)) {
                return None;
            }
            let mut climbing = cell;
            for side in Direction::HORIZONTAL {
                if !r.next_boolean() && accepts(side.relative(above), side) {
                    continue;
                }
                climbing = climbing.with(face_property(side).expect("a vine's face"), "false");
            }
            return has_side(climbing).then(|| Spread { at: above, state: climbing });
        }
    }
    // `@656-753`: the cell below, air or a vine of its own, takes the faces the bits keep.
    if pos[1] > world.dims().min_y {
        let below_pos = Direction::Down.relative(pos);
        let below = world.cell(below_pos);
        if below.is_air() || below.block() == cell.block() {
            let target = if below.is_air() { BlockId::of("vine").default_state() } else { below };
            let mut hanging = target;
            for side in Direction::HORIZONTAL {
                if r.next_boolean() && face(cell, side) {
                    hanging = put(hanging, side);
                }
            }
            if hanging != target && has_side(hanging) {
                return Some(Spread { at: below_pos, state: hanging });
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// The weathering cell: `ChangeOverTimeBlock.changeOverTime`, the copper family.
// ---------------------------------------------------------------------------

/// `ChangeOverTimeBlock.SCAN_DISTANCE`: the Manhattan radius the age scan walks.
pub const SCAN: i32 = 4;

/// `ChangeOverTimeBlock.changeOverTime@0-2`: `float f = 0.05688889F`, the gate every weathering cell
/// draws first.
pub const WEATHER_GATE: f32 = 0.05688889;

/// `WeatheringCopper.getChanceModifier@0-16`: `0.75F` at the first age, `1.0F` after it.
pub const UNAFFECTED_CHANCE_MODIFIER: f32 = 0.75;

/// `WeatheringCopper.WeatherState`: the four ages, in the ordinal order the scan compares, one per
/// column of [`WEATHERING`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weather {
    Unaffected,
    Exposed,
    Weathered,
    Oxidized,
}

/// The four ages by column: a family's column is its age.
const AGES: [Weather; 4] = [Weather::Unaffected, Weather::Exposed, Weather::Weathered, Weather::Oxidized];

impl Weather {
    /// `getChanceModifier`.
    pub fn chance_modifier(self) -> f32 {
        if self == Weather::Unaffected { UNAFFECTED_CHANCE_MODIFIER } else { 1.0 }
    }
}

/// `WeatheringCopper.NEXT_BY_BLOCK`, the jar's fifteen collections in its own order
/// (`Blocks.COPPER_BLOCK`, `CUT_COPPER`, `CHISELED_COPPER`, `CUT_COPPER_SLAB`, `CUT_COPPER_STAIRS`,
/// `COPPER_DOOR`, `COPPER_TRAPDOOR`, `COPPER_BARS`, `COPPER_GRATE`, `COPPER_BULB`, `COPPER_LANTERN`,
/// `COPPER_CHEST`, `COPPER_GOLEM_STATUE`, `LIGHTNING_ROD`, `COPPER_CHAIN`), each its four ages,
/// `UNAFFECTED` first. A family's next age is the next column; the last has none.
pub const WEATHERING: [[&str; 4]; 15] = [
    ["copper_block", "exposed_copper", "weathered_copper", "oxidized_copper"],
    ["cut_copper", "exposed_cut_copper", "weathered_cut_copper", "oxidized_cut_copper"],
    ["chiseled_copper", "exposed_chiseled_copper", "weathered_chiseled_copper", "oxidized_chiseled_copper"],
    ["cut_copper_slab", "exposed_cut_copper_slab", "weathered_cut_copper_slab", "oxidized_cut_copper_slab"],
    ["cut_copper_stairs", "exposed_cut_copper_stairs", "weathered_cut_copper_stairs", "oxidized_cut_copper_stairs"],
    ["copper_door", "exposed_copper_door", "weathered_copper_door", "oxidized_copper_door"],
    ["copper_trapdoor", "exposed_copper_trapdoor", "weathered_copper_trapdoor", "oxidized_copper_trapdoor"],
    ["copper_bars", "exposed_copper_bars", "weathered_copper_bars", "oxidized_copper_bars"],
    ["copper_grate", "exposed_copper_grate", "weathered_copper_grate", "oxidized_copper_grate"],
    ["copper_bulb", "exposed_copper_bulb", "weathered_copper_bulb", "oxidized_copper_bulb"],
    ["copper_lantern", "exposed_copper_lantern", "weathered_copper_lantern", "oxidized_copper_lantern"],
    ["copper_chest", "exposed_copper_chest", "weathered_copper_chest", "oxidized_copper_chest"],
    ["copper_golem_statue", "exposed_copper_golem_statue", "weathered_copper_golem_statue", "oxidized_copper_golem_statue"],
    ["lightning_rod", "exposed_lightning_rod", "weathered_lightning_rod", "oxidized_lightning_rod"],
    ["copper_chain", "exposed_copper_chain", "weathered_copper_chain", "oxidized_copper_chain"],
];

/// Where a block stands in [`WEATHERING`]: its family, and its column in it (`UNAFFECTED` first). The
/// one scan [`weather_of`] and [`weathers_to`] read; `None` for a block that does not weather (a waxed
/// copper, an ore).
pub fn weather_column(block: &str) -> Option<(&'static [&'static str; 4], usize)> {
    WEATHERING.iter().find_map(|family| Some((family, family.iter().position(|name| *name == block)?)))
}

/// The age class a block carries (`ChangeOverTimeBlock.getAge`), read off [`WEATHERING`].
pub fn weather_of(block: &str) -> Option<Weather> { weather_column(block).map(|(_, column)| AGES[column]) }

/// `WeatheringCopper.getNext`: the next age of the same family, `None` at `OXIDIZED`.
pub fn weathers_to(block: &str) -> Option<&'static str> {
    let (family, column) = weather_column(block)?;
    family.get(column + 1).copied()
}

/// The scan's counts around a cell: the neighbours that weather in the cell's age class, older or the
/// same, and whether a younger one stands in the box (whose cell ends the scan with no next state).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Aged {
    pub older: i32,
    pub same: i32,
    pub younger: bool,
}

/// `getNextState@17-171`: every cell within [`SCAN`] of `pos` (Manhattan, the cell itself skipped)
/// whose block is a `ChangeOverTimeBlock` of the cell's own age enum class, counted by its ordinal
/// against the cell's. The jar returns early on a younger neighbour; the count is the same answer, so
/// the order `withinManhattan` walks in does not matter.
pub fn aged(world: &impl WorldMut, pos: BlockPos) -> Aged {
    let mine = world.cell(pos).block().name();
    let Some(mine) = weather_of(mine) else { return Aged::default() };
    let mut aged = Aged::default();
    for dx in -SCAN..=SCAN {
        for dy in -SCAN..=SCAN {
            for dz in -SCAN..=SCAN {
                let distance = dx.abs() + dy.abs() + dz.abs();
                if distance == 0 || distance > SCAN { continue; }
                let Some(theirs) = weather_of(world.cell([pos[0] + dx, pos[1] + dy, pos[2] + dz]).block().name()) else { continue; };
                if theirs < mine { aged.younger = true; } else if theirs > mine { aged.older += 1; } else { aged.same += 1; }
            }
        }
    }
    aged
}

/// `ChangeOverTimeBlock.changeOverTime`: the gate draw, then `getNextState`'s scan and its roll,
/// `f = (older + 1) / (older + same + 1)`, `f1 = f * f * getChanceModifier()`, and the cell becomes
/// the next age's block at the cell's own properties, at flag 3 (`setBlockAndUpdate`). The two
/// draws are taken in the jar's order and only as far as the jar takes them: a gate that does not
/// fire spends one draw, not two.
pub fn weathered(world: &impl WorldMut, pos: BlockPos, r: &mut impl RandomSource) -> Option<Writes> {
    let cell = world.cell(pos);
    if !(r.next_float() < WEATHER_GATE) {
        return None;
    }
    let mine = weather_of(cell.block().name())?;
    let aged = aged(world, pos);
    if aged.younger {
        return None;
    }
    let f = (aged.older + 1) as f32 / (aged.older + aged.same + 1) as f32;
    let f1 = f * f * mine.chance_modifier();
    if !(r.next_float() < f1) {
        return None;
    }
    // `getNext` comes last: an `OXIDIZED` cell scans and rolls like every other, and only then finds
    // that its family has no next age — so its tick still spends both draws.
    let next = weathers_to(cell.block().name())?;
    Some(Writes { own: Some(becoming(cell, next)), above: None, own_flag: 3, above_flag: 0 })
}

// ---------------------------------------------------------------------------
// The eggs: the tick a cell books on itself, or the random tick, that cracks `hatch` and hatches.
// ---------------------------------------------------------------------------

/// What books a cell's tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Booked {
    /// `isRandomlyTicking`: the world's random tick, gated by the cell's own `chance` (the level's
    /// `turtle_egg_hatch_chance`), which takes no draw at all when it is 0 or less.
    Random,
    /// `onPlace`'s `scheduleTick(pos, this, delay)`: the cell's own tick, at the delay it drew then.
    Scheduled(Delay),
}

/// The delay a placed cell books on itself, from the one draw its `onPlace` takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delay {
    /// `SnifferEggBlock.onPlace@28-83`: `(boost ? 12000 : 24000) / 3 + nextInt(300)`, the boost being
    /// a `moss_block` below (`BlockTags.SNIFFER_EGG_HATCH_BOOST`).
    Sniffer,
    /// `FrogspawnBlock.onPlace@0-13`: `nextIntBetweenInclusive(3600, 12000)` = `3600 + nextInt(8401)`.
    Frogspawn,
}

impl Delay {
    /// The bound of the draw `onPlace` takes: one `nextInt` of it, whatever the cell below.
    pub fn bound(self) -> i32 {
        match self { Delay::Sniffer => 300, Delay::Frogspawn => 8401 }
    }

    /// The ticks the delay books, from that draw's value and the cell below.
    pub fn ticks(self, boost: bool, draw: i32) -> i32 {
        match self { Delay::Sniffer => (if boost { 12000 } else { 24000 }) / 3 + draw, Delay::Frogspawn => 3600 + draw }
    }
}

/// How many bodies a hatch leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// One (`SnifferEggBlock`).
    One,
    /// The cell's own property (`TurtleEggBlock.EGGS`): one body per egg.
    Property(&'static str),
    /// A draw: `origin + random.nextInt(span)` (`nextIntBetweenInclusive(2, 6)`).
    Draw(i32, i32),
}

/// The bodies a hatching cell leaves (`EntityType.create(level, BREEDING)` + `addFreshEntity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Brood {
    pub kind: &'static str,
    pub count: Count,
    pub baby: bool,
}

/// The bodies a tick leaves, counted: what the world model spawns at the cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bodies {
    pub kind: &'static str,
    pub count: i32,
    pub baby: bool,
}

/// An egg: a cell whose `hatch` counts up and, at `ready`, hatches. The bodies' own placement draws —
/// a tadpole's two clamped doubles and its `nextIntBetweenInclusive(1, 361)` yaw — are the spawned
/// body's, and follow the tick's own draws in the stream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Egg {
    pub booked: Booked,
    /// The property that counts the cracks (`hatch`); `None` for a cell that hatches outright.
    pub hatch: Option<&'static str>,
    /// `MAX_HATCH_LEVEL`: the value that hatches.
    pub ready: i32,
    /// The cell's own predicate at its tick (`onSand`). A booked tick whose predicate fails destroys
    /// the cell (`FrogspawnBlock.tick@0-16`); a random tick that fails does nothing.
    pub needs: &'static [Need],
    pub brood: Brood,
    /// `snapTo`'s yaw is the tick's draw (`Mth.wrapDegrees(nextFloat * 360)`), not zero.
    pub yaw: bool,
}

/// What a hatching tick leaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hatched {
    /// The cell's own write: `hatch + 1` at a crack, air at a hatch (or at a booked tick that cannot
    /// stand).
    pub own: StateId,
    pub own_flag: i32,
    /// The bodies, `None` at a crack.
    pub bodies: Option<Bodies>,
}

impl Hatched {
    fn cleared() -> Self {
        Hatched { own: StateId::AIR, own_flag: 3, bodies: None }
    }
}

/// `BlockTags.SAND`: what a turtle egg must stand on (`TurtleEggBlock.onSand@0-16`).
pub const SAND: &[&str] = &["sand", "red_sand", "suspicious_sand"];

/// `TurtleEggBlock.randomTick@0-268`: the level's `turtle_egg_hatch_chance` gates the tick, sand below
/// holds the nest; below `hatch` 2 the egg cracks (`setBlock`, flag 2), at 2 it hatches one turtle per
/// `eggs`, each a baby at `age -24000` (`snapTo(x + 0.3 + 0.2j, y, z + 0.3, 0, 0)`).
pub const TURTLE_EGG: Egg = Egg {
    booked: Booked::Random,
    hatch: Some("hatch"),
    ready: 2,
    needs: &[Need::BelowIn(SAND)],
    brood: Brood { kind: "turtle", count: Count::Property("eggs"), baby: true },
    yaw: false,
};

/// `SnifferEggBlock.tick@0-172`: below `hatch` 2 the tick cracks the egg (sound at `0.9 + nextFloat *
/// 0.2`, `setBlock`, flag 2); at 2 it is destroyed and one baby sniffer stands at the cell's centre,
/// its yaw the tick's second draw.
pub const SNIFFER_EGG: Egg = Egg {
    booked: Booked::Scheduled(Delay::Sniffer),
    hatch: Some("hatch"),
    ready: 2,
    needs: &[],
    brood: Brood { kind: "sniffer", count: Count::One, baby: true },
    yaw: true,
};

/// `FrogspawnBlock.tick@0-25` and `spawnTadpoles@0-119`: no counter — the booked tick destroys the
/// cell and leaves `nextIntBetweenInclusive(2, 6)` tadpoles, its one draw. `canSurvive` asks the
/// fluid below to be `#supports_frogspawn` (water) and the fluid above to be empty; the law asks the
/// block below, so a waterlogged cell below is not this row.
pub const FROGSPAWN: Egg = Egg {
    booked: Booked::Scheduled(Delay::Frogspawn),
    hatch: None,
    ready: 0,
    needs: &[Need::BelowIn(&["water"])],
    brood: Brood { kind: "tadpole", count: Count::Draw(2, 5), baby: false },
    yaw: false,
};

/// One hatch tick at one cell: the draws it takes in the jar's order, then the cell it leaves and the
/// bodies. `chance` is the level's `turtle_egg_hatch_chance`, read only by a random-tick row.
pub fn egg_tick(
    cell: StateId,
    egg: &Egg,
    around: &Around,
    chance: f32,
    r: &mut impl RandomSource,
) -> Option<Hatched> {
    match egg.booked {
        // `randomTick@0-24`: the chance draw is spent before `onSand` is asked, and a chance of 0 or
        // less spends none.
        Booked::Random => {
            if !(chance > 0.0 && r.next_float() < chance) || !holds(egg.needs, cell, around) {
                return None;
            }
        }
        // `tick@0-16`: a cell that cannot stand is destroyed by its own tick.
        Booked::Scheduled(_) if !holds(egg.needs, cell, around) => return Some(Hatched::cleared()),
        Booked::Scheduled(_) => {}
    }
    if let Some(property) = egg.hatch {
        // `playSound(…, 0.7F, 0.9F + nextFloat() * 0.2F)` at a crack and at a hatch: the pitch is
        // the tick's draw, and it changes no cell.
        let _pitch = r.next_float();
        let hatch = value(cell, property).unwrap_or(0);
        if hatch < egg.ready {
            return Some(Hatched { own: set(cell, property, hatch + 1), own_flag: 2, bodies: None });
        }
    }
    if egg.yaw { let _yaw = r.next_float(); }
    let count = match egg.brood.count {
        Count::One => 1,
        Count::Property(property) => value(cell, property).unwrap_or(1),
        Count::Draw(origin, span) => origin + r.next_int(span),
    };
    Some(Hatched {
        own: StateId::AIR,
        own_flag: 3,
        bodies: Some(Bodies { kind: egg.brood.kind, count, baby: egg.brood.baby }),
    })
}

// ---------------------------------------------------------------------------
// The trampled nest: `TurtleEggBlock.stepOn` and `fallOn`, the body that breaks an egg.
// ---------------------------------------------------------------------------

/// `TurtleEggBlock.stepOn@14`: a step is one chance in a hundred, and a careful one is none at all.
pub const TURTLE_STEP_ON: i32 = 100;

/// `TurtleEggBlock.fallOn@14`: a landing is one chance in three.
pub const TURTLE_FALL_ON: i32 = 3;

/// `TurtleEggBlock.fallOn@0-5`: a zombie lands on a nest without breaking it — `!(entity instanceof
/// Zombie)` — which is the one predicate the landing adds; the rest (`canDestroyEgg`, `mobGriefing`,
/// the server) is `block_hooks::turtle_egg_can_destroy`'s.
#[inline]
pub const fn turtle_fall_tramples(is_zombie: bool) -> bool { !is_zombie }

/// `TurtleEggBlock.destroyEgg@0-56` through `decreaseEggs@0-107`: one `nextInt(chance)` and, when it
/// comes up, the break's pitch draw and one egg fewer at flag 2 — or the nest itself gone at flag 3,
/// without its drop, when that was the last egg. `permitted` is the jar's three gates (the cell is a
/// turtle egg, the level is a server, `canDestroyEgg` answered), so a refused trample spends no draw.
pub fn egg_trampled(cell: StateId, chance: i32, permitted: bool, r: &mut impl RandomSource) -> Option<Writes> {
    if !permitted || chance <= 0 || r.next_int(chance) != 0 {
        return None;
    }
    // `playSound(TURTLE_EGG_BREAK, 0.7F, 0.9F + nextFloat() * 0.2F)`: the pitch is the tick's second
    // draw, and it changes no cell.
    let _pitch = r.next_float();
    let eggs = value(cell, "eggs").unwrap_or(1);
    let (own, flag) = if eggs <= 1 { (StateId::AIR, 3) } else { (set(cell, "eggs", eggs - 1), 2) };
    Some(Writes { own: Some(own), above: None, own_flag: flag, above_flag: 0 })
}

// ---------------------------------------------------------------------------
// The cell a body sinks into: powder snow's shape, who walks on it, and its landing.
// ---------------------------------------------------------------------------

/// `PowderSnowBlock.NUM_BLOCKS_TO_FALL_INTO_BLOCK`: a body already falling this far meets the box the
/// snow catches it with.
pub const POWDER_SNOW_FALL_INTO: f64 = 2.5;

/// `MINIMUM_FALL_DISTANCE_FOR_SOUND` and `MINIMUM_FALL_DISTANCE_FOR_BIG_SOUND`.
pub const POWDER_SNOW_SOUND: f64 = 4.0;
pub const POWDER_SNOW_BIG_SOUND: f64 = 7.0;

/// `PowderSnowBlock.FALLING_COLLISION_SHAPE` (`<clinit>@11-22`) = `Shapes.box(0, 0, 0, 1, 0.9, 1)`: the
/// cell's full footprint, and the height it catches a falling body at, `(double) 0.9f`.
pub const POWDER_SNOW_FALLING_SHAPE: Aabb = Aabb::ordered(0.0, 0.0, 0.0, 1.0, 0.8999999761581421, 1.0);

/// The shape a body meets in a powder snow cell (`getCollisionShape@0-111`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snow {
    /// [`POWDER_SNOW_FALLING_SHAPE`]: it catches a body that is already falling.
    Falling,
    /// `Shapes.block()`: the cell is a floor, to a falling block or to a body that walks on snow.
    Block,
    /// `Shapes.empty()`: the body goes through.
    Empty,
}

/// `PowderSnowBlock.getCollisionShape@0-111`: a placement asks nothing, a body falling more than
/// [`POWDER_SNOW_FALL_INTO`] meets the falling box, a falling block — or a body that walks on powder
/// snow and comes down onto a cell above it — meets the block, and everything else goes through.
/// `getEntityInsideCollisionShape@0-30` is the same answer, a full block where it is empty.
#[inline]
pub const fn powder_snow_shape(placement: bool, fall_distance: f64, falling_block: bool, walks_on: bool, above: bool, descending: bool) -> Snow {
    if placement {
        Snow::Empty
    } else if fall_distance > POWDER_SNOW_FALL_INTO {
        Snow::Falling
    } else if falling_block || (walks_on && above && !descending) {
        Snow::Block
    } else {
        Snow::Empty
    }
}

/// `PowderSnowBlock.canEntityWalkOnPowderSnow@0-39`: a mob of `#powder_snow_walkable_mobs`, or a
/// living body with leather boots on its feet.
#[inline]
pub const fn powder_snow_walks_on(tagged: bool, leather_boots: bool) -> bool { tagged || leather_boots }

/// The sound a landing on powder snow makes (`fallOn@0-68`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    /// Nothing: the fall was shorter than [`POWDER_SNOW_SOUND`], or the body was not living.
    Silent,
    /// The small fall sound, from [`POWDER_SNOW_SOUND`] up.
    Small,
    /// The big one, from [`POWDER_SNOW_BIG_SOUND`] up.
    Big,
}

/// `PowderSnowBlock.fallOn@0-68`: a living body's landing is heard at [`POWDER_SNOW_SOUND`], small
/// below [`POWDER_SNOW_BIG_SOUND`] and big from it. The cell takes no damage of its own: the snow's
/// freeze is the `entityInside` row of `core`.
#[inline]
pub const fn powder_snow_landing(fall_distance: f64, living: bool) -> Landing {
    if !living || fall_distance < POWDER_SNOW_SOUND {
        Landing::Silent
    } else if fall_distance < POWDER_SNOW_BIG_SOUND {
        Landing::Small
    } else {
        Landing::Big
    }
}

//! The growth witness: one recurrence — a wait, a predicate over the cell's neighbourhood, the
//! cells it becomes — against `data/growth.tsv`.
//!
//! Two row kinds. `speed` builds the 3×3 below a crop and reads `CropBlock.getGrowthSpeed` plus
//! its `nextInt` bound; `act` is one random tick at one cell of a row's block. A row states where
//! its numbers came from: the lab harness over `server-26.2.jar` (`GrowthRows.java`), the jar's
//! bytecode, or a fact rebuilt from this crate. Nothing here is invented.
//!
//! Every `act` row now stands in a world and asks `growth::around` for its neighbourhood, light
//! included: the row's four light numbers reach the law only as a plane's answers ([`Stated`]), so a
//! row cannot hand the law a number the plane could not have produced without saying so.

#[path = "support/scene.rs"]
mod scene;

use law::basis::cell::{BlockId, StateId, WorldMut};
use law::growth::{self, Light, Around, Draw, Ground, Rule, Writes};
use law::light::{Brightness, Channel, Optics, Plane};
use law::BlockPos;
use scene::Scene;
use std::collections::HashMap;

const TABLE: &str = include_str!("data/growth.tsv");

fn block(name: &str) -> StateId {
    BlockId::of(name).default_state()
}

fn bits(hex: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(hex, 16).unwrap())
}

fn flag(text: &str) -> i32 {
    if text == "-" { 0 } else { text.parse().unwrap() }
}

/// A row's light, stated the way a plane answers it: the four numbers the row carries, at the cell
/// the row stands in and one above it. The sky's darken is already folded into a row's numbers, so
/// it is ignored here; a *real* answer comes from [`Plane`] — `a_crop_reads_the_plane` runs the same
/// reader over a world and its own sky.
struct Stated {
    at: BlockPos,
    own: u8,
    above: u8,
    block: u8,
    dampening: u8,
}

impl Brightness for Stated {
    fn brightness(&self, pos: BlockPos, _sky_darken: i32) -> u8 {
        if pos == [self.at[0], self.at[1] + 1, self.at[2]] { self.above } else { self.own }
    }

    fn level(&self, channel: Channel, _pos: BlockPos) -> u8 {
        if channel == Channel::Block { self.block } else { 0 }
    }

    fn dampening(&self, _pos: BlockPos) -> u8 { self.dampening }
}

/// The cell a row stands in: one cell of its rule at `age`, `column` of its own block below it, and
/// the cell above air, water or stone as the row's two flags say. The world holds those cells and
/// nothing else, so the neighbourhood `around` reads is exactly the row's.
fn stand(name: &str, age: i32, column: i32, above_empty: bool, above_growable: bool) -> (HashMap<BlockPos, StateId>, BlockPos) {
    let pos: BlockPos = [0, 64, 0];
    let cell = rule_cell(name, age);
    let mut world: HashMap<BlockPos, StateId> = HashMap::new();
    world.insert(pos, cell);
    for below in 1..=column {
        world.insert([pos[0], pos[1] - below, pos[2]], cell);
    }
    let above = if above_empty { block("air") } else if above_growable { block("water") } else { block("stone") };
    world.insert([pos[0], pos[1] + 1, pos[2]], above);
    (world, pos)
}

/// The arrangement a `speed` row names: the 3×3 below the crop (x across, z down) and whether the
/// same crop stands west-or-east, north-or-south, and on a diagonal.
fn farm(name: &str) -> ([[Ground; 3]; 3], bool, bool, bool) {
    let dry = Ground { grows_crops: true, moist: false };
    let wet = Ground { grows_crops: true, moist: true };
    let mut below = [[Ground::default(); 3]; 3];
    let (mut row, mut column, mut diagonal) = (false, false, false);
    match name {
        "bare" => {}
        "single-column" => column = true,
        "both-neighbours" => {
            row = true;
            column = true;
        }
        "diagonal" => diagonal = true,
        "dry-centre" => below[1][1] = dry,
        "wet-centre" => below[1][1] = wet,
        "wet-nine" => below = [[wet; 3]; 3],
        "wet-nine-both" => {
            below = [[wet; 3]; 3];
            row = true;
            column = true;
        }
        "wet-centre-dry-ring-column" => {
            below = [[dry; 3]; 3];
            below[1][1] = wet;
            column = true;
        }
        other => panic!("unknown farm {other}"),
    }
    (below, row, column, diagonal)
}

/// The block a rule's cell holds, at `age`.
fn rule_cell(rule: &str, age: i32) -> StateId {
    let name = match rule {
        "crop/wheat" => "wheat",
        "crop/beetroots" => "beetroots",
        "cane_step" | "cane_grow" => "sugar_cane",
        "cactus_step" | "cactus_grow" | "cactus_flower_short" | "cactus_flower_tall" => "cactus",
        "kelp" => "kelp",
        "ice" => "ice",
        "snow" => "snow",
        other => panic!("unknown rule {other}"),
    };
    let cell = block(name);
    if age == 0 { cell } else { growth::with_age(cell, age) }
}

fn rule(name: &str) -> Rule {
    match name {
        "crop/wheat" => growth::crop(growth::CROP_AGE_7, 1.0),
        "crop/beetroots" => growth::crop(growth::CROP_AGE_3, 1.0),
        // One row: `cane_step` and `cane_grow` are the two halves of one counter — the step below
        // the band's edge and the crossing at it — so one row must answer both families.
        "cane_step" | "cane_grow" => growth::SUGAR_CANE,
        "cactus_step" | "cactus_grow" => growth::CACTUS,
        "cactus_flower_short" => growth::CACTUS_FLOWER_SHORT,
        "cactus_flower_tall" => growth::CACTUS_FLOWER_TALL,
        "kelp" => growth::KELP,
        "ice" => growth::ICE_MELT,
        "snow" => growth::SNOW_MELT,
        other => panic!("unknown rule {other}"),
    }
}

/// The table's name for the cell's own write: `-`, `age+1`, `age0`, or a block name.
fn own_name(writes: Option<Writes>, cell: StateId, age: i32) -> String {
    let aging = growth::age(cell).is_some();
    match writes.and_then(|w| w.own) {
        None => "-".to_string(),
        Some(own) if aging && own.block() == cell.block() && growth::age(own) == Some(age + 1) => "age+1".to_string(),
        Some(own) if aging && age != 0 && own.block() == cell.block() && growth::age(own) == Some(0) => "age0".to_string(),
        Some(own) => own.block().name().to_string(),
    }
}

/// The table's name for the write above: `-`, `same_age+cyc`, or a block name.
fn above_name(writes: Option<Writes>, cell: StateId, values: i32) -> String {
    match writes.and_then(|w| w.above) {
        None => "-".to_string(),
        Some(above)
            if values > 0
                && above.block() == cell.block()
                && growth::age(above) == Some((growth::age(cell).unwrap_or(0) + 1) % values) =>
        {
            "same_age+cyc".to_string()
        }
        Some(above) => above.block().name().to_string(),
    }
}

#[test]
fn growth_rows() {
    let mut speed_rows = 0usize;
    let mut act_rows = 0usize;
    for (index, raw) in TABLE.lines().enumerate() {
        if raw.trim().is_empty() || raw.trim_start().starts_with('#') {
            continue;
        }
        let f: Vec<&str> = raw.split('\t').collect();
        let row = index + 1;
        match f[0] {
            "speed" => {
                assert_eq!(f.len(), 5, "row {row}: speed row shape");
                let (below, line_row, line_column, diagonal) = farm(f[1]);
                let speed = growth::crop_speed(below, line_row, line_column, diagonal);
                assert_eq!(speed.to_bits(), bits(f[2]).to_bits(), "row {row} {}: speed", f[1]);
                assert_eq!(growth::crop_bound(speed), f[3].parse::<i32>().unwrap(), "row {row} {}: bound", f[1]);
                speed_rows += 1;
            }
            "act" => {
                assert_eq!(f.len(), 17, "row {row}: act row shape");
                let (name, age) = (f[1], f[2].parse::<i32>().unwrap());
                let cell = rule_cell(name, age);
                let (world, pos) = stand(name, age, f[7].parse().unwrap(), f[8] == "1", f[9] == "1");
                let stated = Stated {
                    at: pos,
                    own: f[3].parse().unwrap(),
                    above: f[4].parse().unwrap(),
                    block: f[5].parse().unwrap(),
                    dampening: f[6].parse().unwrap(),
                };
                let around = growth::around(&world, pos, 0, &stated);
                let draw = Draw { next_int: f[10].parse().unwrap(), next_double: f[11].parse().unwrap() };
                let rule = rule(name);
                let writes = growth::act(cell, &around, &rule, draw);
                let values = if name == "kelp" { 26 } else { 0 };
                assert_eq!(own_name(writes, cell, age), f[12], "row {row} {name}@{age}: own cell");
                assert_eq!(
                    writes.and_then(|w| w.own).map_or(0, |_| rule.own_flag),
                    flag(f[13]),
                    "row {row} {name}@{age}: own flag"
                );
                assert_eq!(above_name(writes, cell, values), f[14], "row {row} {name}@{age}: cell above");
                assert_eq!(
                    writes.and_then(|w| w.above).map_or(0, |_| rule.above_flag),
                    flag(f[15]),
                    "row {row} {name}@{age}: above flag"
                );
                act_rows += 1;
            }
            other => panic!("row {row}: unknown kind {other}"),
        }
    }
    assert!(speed_rows >= 9, "{speed_rows} speed rows");
    assert!(act_rows >= 20, "{act_rows} act rows");
}

/// The neighbourhood the cell query answers, on a real column: two canes under a third count as 2
/// and the third does not grow, while the top of a two-tall cane grows a third cell; and the water
/// above a kelp head can be grown into.
#[test]
fn growth_around_the_cell() {
    let mut world: HashMap<BlockPos, StateId> = HashMap::new();
    // A three-tall cane: the top one has two of its own block below it.
    world.insert([0, 64, 0], rule_cell("cane_grow", 15));
    world.insert([0, 63, 0], rule_cell("cane_grow", 15));
    world.insert([0, 62, 0], rule_cell("cane_grow", 3));
    // A two-tall cane: the top one has one below it.
    world.insert([4, 63, 0], rule_cell("cane_grow", 15));
    world.insert([4, 62, 0], rule_cell("cane_grow", 3));
    // A kelp head under water.
    world.insert([8, 64, 0], rule_cell("kelp", 12));
    world.insert([8, 65, 0], block("water"));

    let light = Stated { at: [0, 64, 0], own: 9, above: 9, block: 0, dampening: 0 };
    let draw = Draw { next_int: 0, next_double: 0.0 };

    let third = growth::around(&world, [0, 64, 0], 0, &light);
    assert_eq!(third.column, 2, "two canes below the third");
    assert_eq!(third.age, 15);
    assert!(third.above_empty, "open sky above the cane");
    assert!(growth::act(world.cell([0, 64, 0]), &third, &growth::SUGAR_CANE, draw).is_none(), "a three-tall cane stops, and its age does not reset either");

    // The column is the crossing's need, not the counter's: at age 5 the same three-tall column
    // steps, and writes nothing above.
    world.insert([0, 64, 0], rule_cell("cane_grow", 5));
    let step = growth::act(world.cell([0, 64, 0]), &third, &growth::SUGAR_CANE, draw).unwrap();
    assert_eq!(step.own, Some(rule_cell("cane_grow", 6)), "the counter steps whatever stands below");
    assert_eq!(step.above, None, "no crossing, no cane placed");
    world.insert([0, 64, 0], rule_cell("cane_grow", 15));

    let second = growth::around(&world, [4, 63, 0], 0, &light);
    assert_eq!(second.column, 1);
    let writes = growth::act(world.cell([4, 63, 0]), &second, &growth::SUGAR_CANE, draw).unwrap();
    assert_eq!(writes.above, Some(block("sugar_cane")), "one cane above");
    assert_eq!(writes.above_flag, 3);
    assert_eq!(writes.own, Some(rule_cell("cane_grow", 0)), "the age back to 0");
    assert_eq!(writes.own_flag, 260);

    let kelp = growth::around(&world, [8, 64, 0], 0, &light);
    assert_eq!(kelp.column, 0);
    assert!(kelp.above_growable, "water above a kelp head");
    assert!(!kelp.above_empty, "water is not empty");

    // Nothing reads a predicate it was not given: an empty fact list always holds.
    assert!(growth::holds(&[], &Around::default()));
    assert!(growth::Need::BlockLight(11).holds(&Around { light: Light { block: 11, dampening: 1, ..Light::default() }, ..Around::default() }));
    assert!(growth::Need::ColumnAtLeast(2).holds(&third));
    assert!(growth::Need::AboveGrowable.holds(&third), "air is growable too");
    assert!(growth::Wait::Every.fires(draw));
    assert!(!growth::Wait::NextInt(7).fires(Draw { next_int: 1, ..draw }));
    assert!(!growth::Wait::NextDouble(0.14).fires(Draw { next_double: 0.14, ..draw }));
    assert_eq!(growth::age(block("wheat")), Some(0), "a fresh crop is age 0");
    assert_eq!(growth::age(block("stone")), None, "a block without the property");
}

/// The wiring, end to end: the crop's light-9 gate answered by a plane over a world, never by a
/// number. The cell world (a `WorldMut` of states) and the light scene (a `Cells` of two numbers per
/// cell) are two answers to two different questions, and `around` is the one call that asks both.
#[test]
fn a_crop_reads_the_plane() {
    let pos: BlockPos = [0, 64, 0];
    let rule = growth::crop(growth::CROP_AGE_7, 1.0);
    let draw = Draw { next_int: 0, next_double: 0.0 };
    let mut world: HashMap<BlockPos, StateId> = HashMap::new();
    world.insert(pos, rule_cell("crop/wheat", 0));
    world.insert([0, 65, 0], block("air"));
    let grows = |plane: &Plane<Scene>, darken: i32| {
        let around = growth::around(&world, pos, darken, plane);
        growth::act(world.cell(pos), &around, &rule, draw).is_some()
    };

    // Open sky: `getRawBrightness(pos, 0)` is 15 whatever the hour, while the cell above is 15 by
    // noon and 4 by night (the sky's darken is 11). The crop reads the first, which is why a field
    // grows all night.
    let mut clear = Plane::new(Scene::of(&[]));
    clear.relight(pos);
    assert_eq!(growth::around(&world, pos, 0, &clear).light.own, 15);
    assert_eq!(growth::around(&world, pos, 11, &clear).light.above, 4);
    assert!(grows(&clear, 11), "open sky grows at night");

    // One block of shade is one step of falloff: 14, still above the gate.
    let mut one = Plane::new(Scene::of(&[([0, 71, 0], Optics::opaque())]));
    one.relight(pos);
    assert_eq!(growth::around(&world, pos, 0, &one).light.own, 14);
    assert!(grows(&one, 0), "one block of shade still grows");

    // A 15×15 roof leaves 7 at the crop — eight steps to the nearest open sky — and 7 is not 9.
    let mut roof = Scene::boxed(-7, 71, -7, 7, 71, 7, Optics::opaque());
    let mut dark = Plane::new(Scene::of(&roof));
    dark.relight(pos);
    assert_eq!(growth::around(&world, pos, 0, &dark).light.own, 7);
    assert!(!grows(&dark, 0), "seven of fifteen does not grow");

    // A lamp under the roof: block light 13 wins over the sky's 7, and the gate opens again.
    roof.push(([1, 64, 0], Optics::source(14)));
    let mut lit = Plane::new(Scene::of(&roof));
    lit.relight(pos);
    assert_eq!(growth::around(&world, pos, 0, &lit).light.block, 13);
    assert!(grows(&lit, 0), "a lamp opens the gate under a roof");
}

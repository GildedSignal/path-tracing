//! The growth witness: one recurrence — a wait, a predicate over the cell's neighbourhood, the
//! cells it becomes — against `data/growth.tsv`.
//!
//! Two row kinds. `speed` builds the 3×3 below a crop and reads `CropBlock.getGrowthSpeed` plus
//! its `nextInt` bound; `act` is one random tick at one cell of a row's block. A row states where
//! its numbers came from: the lab harness over `server-26.2.jar` (`GrowthRows.java`), the jar's
//! bytecode, or a fact rebuilt from this crate. Nothing here is invented.

use law::basis::cell::{BlockId, StateId, WorldMut};
use law::growth::{self, Light, Around, Draw, Ground, Rule, Writes};
use law::BlockPos;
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
        "cane_step" => growth::CANE_STEP,
        "cane_grow" => growth::CANE_GROW,
        "cactus_step" => growth::CACTUS_STEP,
        "cactus_grow" => growth::CACTUS_GROW,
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
        if raw.trim().is_empty() || raw.starts_with("##") {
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
                let around = Around {
                    light: Light {
                        own: f[3].parse().unwrap(),
                        above: f[4].parse().unwrap(),
                        block: f[5].parse().unwrap(),
                        dampening: f[6].parse().unwrap(),
                    },
                    age,
                    column: f[7].parse().unwrap(),
                    above_empty: f[8] == "1",
                    above_growable: f[9] == "1",
                };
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

    let light = Light { own: 9, above: 9, block: 0, dampening: 0 };
    let draw = Draw { next_int: 0, next_double: 0.0 };

    let third = growth::around(&world, [0, 64, 0], light);
    assert_eq!(third.column, 2, "two canes below the third");
    assert_eq!(third.age, 15);
    assert!(third.above_empty, "open sky above the cane");
    assert!(growth::act(world.cell([0, 64, 0]), &third, &growth::CANE_GROW, draw).is_none(), "a three-tall cane stops");
    assert!(growth::act(world.cell([0, 64, 0]), &third, &growth::CANE_STEP, draw).is_none(), "age 15 does not step");

    let second = growth::around(&world, [4, 63, 0], light);
    assert_eq!(second.column, 1);
    let writes = growth::act(world.cell([4, 63, 0]), &second, &growth::CANE_GROW, draw).unwrap();
    assert_eq!(writes.above, Some(block("sugar_cane")), "one cane above");
    assert_eq!(writes.above_flag, 3);
    assert_eq!(writes.own, Some(rule_cell("cane_grow", 0)), "the age back to 0");
    assert_eq!(writes.own_flag, 260);

    let kelp = growth::around(&world, [8, 64, 0], light);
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

/// The row count of the table this file judges: deleting a row fails the build. N is the table as
/// it stands.
#[test]
fn table_row_counts() {
    assert_eq!(rows_of(TABLE), 31, "data/growth.tsv");
}

/// Data rows: not blank, not a comment.
fn rows_of(text: &str) -> usize {
    text.lines().filter(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty()).count()
}

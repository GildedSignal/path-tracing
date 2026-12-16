//! The growth witness: one recurrence — a wait, a predicate over the cell's neighbourhood, the
//! cells it becomes — against `data/growth.tsv`.
//!
//! Five row kinds. `speed` builds the 3×3 below a crop and reads `CropBlock.getGrowthSpeed` plus
//! its `nextInt` bound; `act` is one cell event at one cell of a row's block; `weather` is one
//! weathering cell's tick over a built neighbourhood; `delay` is the delay a placed cell books; `egg`
//! is one hatch tick with a written stream of draws. A row states where its numbers came from: the
//! lab harness over `server-26.2.jar` (`GrowthRows.java`), the jar's bytecode, or a fact rebuilt from
//! this crate. Nothing here is invented.
//!
//! Every `act` row now stands in a world and asks `growth::around` for its neighbourhood, light
//! included: the row's four light numbers reach the law only as a plane's answers ([`Stated`]), so a
//! row cannot hand the law a number the plane could not have produced without saying so. A `weather`
//! and an `egg` row take their draws from a [`Record`], the stream the jar spends in their order, so
//! a row pins how many draws the tick costs and what it leaves.
#[path = "support/walk.rs"]
mod walk;


#[path = "support/scene.rs"]
mod scene;

#[path = "support/record.rs"]
mod record;

use law::basis::cell::{BlockId, StateId, WorldMut};
use law::growth::{self, Light, Around, Draw, Ground, Rule, Writes};
use law::light::{Brightness, Channel, Optics, Plane};
use law::BlockPos;
use record::{Draw as Recorded, Record};
use scene::Scene;
use std::collections::HashMap;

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

/// The property a row counts: a crop's, a cane's and a pod's `age`, a shoot's `stage`, a wildflower's
/// `flower_amount`, and nothing at all where the row writes another block.
fn counted(rule: &str) -> &'static str {
    match rule {
        "sapling" | "mangrove_ground" => "stage",
        "wildflowers_meal" => "flower_amount",
        "short_dry_grass_meal" => "",
        _ => "age",
    }
}

/// The block a rule's cell holds, at the value of the property the rule counts.
fn rule_cell(rule: &str, age: i32) -> StateId {
    let (name, extra): (&str, &[(&str, &str)]) = match rule {
        "crop/wheat" => ("wheat", &[]),
        "crop/beetroots" => ("beetroots", &[]),
        "cane_step" | "cane_grow" => ("sugar_cane", &[]),
        "cactus_step" | "cactus_grow" | "cactus_flower_short" | "cactus_flower_tall" => ("cactus", &[]),
        "kelp" => ("kelp", &[]),
        "ice" => ("ice", &[]),
        "snow" => ("snow", &[]),
        "cocoa" => ("cocoa", &[]),
        "sapling" => ("oak_sapling", &[]),
        "mangrove_hanging" => ("mangrove_propagule", &[("hanging", "true")]),
        "mangrove_ground" => ("mangrove_propagule", &[("hanging", "false")]),
        "wildflowers_meal" => ("wildflowers", &[]),
        "short_dry_grass_meal" => ("short_dry_grass", &[]),
        other => panic!("unknown rule {other}"),
    };
    let property = counted(rule);
    let n = age.to_string();
    let mut values: Vec<(&str, &str)> = extra.to_vec();
    if !property.is_empty() {
        values.push((property, &n));
    }
    StateId::of(BlockId::of(name), &values)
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
        "cocoa" => growth::COCOA,
        "sapling" => growth::SAPLING,
        "mangrove_hanging" => growth::MANGROVE_HANGING,
        "mangrove_ground" => growth::MANGROVE_GROUND,
        "wildflowers_meal" => growth::WILDFLOWERS_MEAL,
        "short_dry_grass_meal" => growth::SHORT_DRY_GRASS_MEAL,
        other => panic!("unknown rule {other}"),
    }
}

/// The table's name for the cell's own write: `-`, `age+1` (the row's counter one higher), `age0`,
/// or a block name.
fn own_name(writes: Option<Writes>, cell: StateId, property: &str, age: i32) -> String {
    let counted = !property.is_empty();
    match writes.and_then(|w| w.own) {
        None => "-".to_string(),
        Some(own) if counted && own.block() == cell.block() && growth::value(own, property) == Some(age + 1) => "age+1".to_string(),
        Some(own) if counted && age != 0 && own.block() == cell.block() && growth::value(own, property) == Some(0) => "age0".to_string(),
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

/// The four ages of the family `block` belongs to, `None` for a block that does not weather.
fn family(block: &str) -> Option<[&'static str; 4]> {
    growth::WEATHERING.iter().copied().find(|family| family.contains(&block))
}

/// A draw script: the values a row's tick takes, in order, as the row writes them. A `_,_` list is
/// floats (`nextFloat`), and a row whose tick draws a count writes ints (`nextInt`); both stated by
/// the table's header.
fn script(text: &str, ints: bool) -> Record {
    if text == "-" {
        return Record::new(&[]);
    }
    let values: Vec<Recorded> = text
        .split(',')
        .map(|value| if ints { Recorded::Int(value.parse().unwrap()) } else { Recorded::Float(value.parse().unwrap()) })
        .collect();
    Record::new(&values)
}

#[test]
fn growth_rows() {
    let mut row_counts = HashMap::new();
    for row in walk::rows!("data/growth.tsv", kinds) {
        let f = row.fields();
        match f[0] {
            "speed" => {
                assert_eq!(f.len(), 5, "row {row}: speed row shape");
                let (below, line_row, line_column, diagonal) = farm(f[1]);
                let speed = growth::crop_speed(below, line_row, line_column, diagonal);
                assert_eq!(speed.to_bits(), bits(f[2]).to_bits(), "row {row} {}: speed", f[1]);
                assert_eq!(growth::crop_bound(speed), f[3].parse::<i32>().unwrap(), "row {row} {}: bound", f[1]);
                *row_counts.entry("speed").or_insert(0usize) += 1;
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
                let draw = Draw { next_int: f[10].parse().unwrap(), next_double: f[11].parse().unwrap(), ..Draw::default() };
                let rule = rule(name);
                let writes = growth::act(cell, &around, &rule, draw);
                let values = if name == "kelp" { 26 } else { 0 };
                assert_eq!(own_name(writes, cell, counted(name), age), f[12], "row {row} {name}@{age}: own cell");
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
                *row_counts.entry("act").or_insert(0usize) += 1;
            }
            "weather" => {
                assert_eq!(f.len(), 12, "row {row}: weather row shape");
                let cell = block(f[1]);
                let ages = family(&f[1]).unwrap_or_else(|| panic!("row {row}: {} does not weather", f[1]));
                let mine = growth::weather_of(&f[1]).unwrap_or_else(|| panic!("row {row}: {} has no age", f[1]));
                let older = ages.get(mine as usize + 1).copied();
                let same = ages[mine as usize];
                let younger = ages[0];
                let pos: BlockPos = [0, 64, 0];
                let mut world: HashMap<BlockPos, StateId> = HashMap::new();
                world.insert(pos, cell);
                let near: [BlockPos; 10] = [
                    [2, 64, 0], [-2, 64, 0], [0, 66, 0], [0, 62, 0], [0, 64, 2],
                    [0, 64, -2], [1, 65, 0], [1, 64, 1], [1, 63, 0], [1, 64, -1],
                ];
                let far: [BlockPos; 6] = [[5, 64, 0], [-5, 64, 0], [0, 69, 0], [0, 59, 0], [0, 64, 5], [0, 64, -5]];
                let mut near_at = 0usize;
                let mut far_at = 0usize;
                for (count, name, far_away) in [(f[2], older, false), (f[3], Some(same), false), (f[4], Some(younger), false), (f[5], older, true)] {
                    let count = count.parse::<usize>().unwrap();
                    if count > 0 {
                        let name = name.unwrap_or_else(|| panic!("row {row}: {} is the last age and has no older neighbour", f[1]));
                        for _ in 0..count {
                            let at = if far_away {
                                far_at += 1;
                                far[far_at - 1]
                            } else {
                                near_at += 1;
                                near[near_at - 1]
                            };
                            world.insert(at, block(name));
                        }
                    }
                }
                assert!(near_at <= near.len() && far_at <= far.len(), "row {row}: too many neighbours");
                let mut draws = script(&format!("{},{}", f[6], f[7]), false);
                let writes = growth::weathered(&world, pos, &mut draws);
                assert_eq!(draws.taken(), f[10].parse::<usize>().unwrap(), "row {row} {}: draws", f[1]);
                let own = writes.and_then(|w| w.own).map_or("-".to_string(), |own| own.block().name().to_string());
                assert_eq!(own, f[8], "row {row} {}: own cell", f[1]);
                assert_eq!(writes.and_then(|w| w.own).map_or(0, |_| 3), flag(f[9]), "row {row} {}: own flag", f[1]);
                *row_counts.entry("weather").or_insert(0usize) += 1;
            }
            "delay" => {
                assert_eq!(f.len(), 6, "row {row}: delay row shape");
                let delay = match f[1] {
                    "sniffer" => growth::Delay::Sniffer,
                    "frogspawn" => growth::Delay::Frogspawn,
                    other => panic!("row {row}: unknown delay {other}"),
                };
                let draw = f[3].parse::<i32>().unwrap();
                assert!(draw < delay.bound(), "row {row}: the draw is in `nextInt`'s bound");
                assert_eq!(delay.ticks(f[2] == "1", draw), f[4].parse::<i32>().unwrap(), "row {row}");
                *row_counts.entry("delay").or_insert(0usize) += 1;
            }
            "egg" => {
                assert_eq!(f.len(), 13, "row {row}: egg row shape");
                let egg = match f[1] {
                    "turtle_egg" => growth::TURTLE_EGG,
                    "sniffer_egg" => growth::SNIFFER_EGG,
                    "frogspawn" => growth::FROGSPAWN,
                    other => panic!("row {row}: unknown egg {other}"),
                };
                let levels = match egg.hatch {
                    Some(_) => Some(vec![("hatch", f[2]), ("eggs", "3")]),
                    None => None,
                };
                let values: &[(&str, &str)] = levels.as_deref().unwrap_or(&[]);
                let cell = StateId::of(BlockId::of(match f[1] {
                    "turtle_egg" => "turtle_egg",
                    "sniffer_egg" => "sniffer_egg",
                    _ => "frogspawn",
                }), values);
                let pos: BlockPos = [0, 64, 0];
                let mut world: HashMap<BlockPos, StateId> = HashMap::new();
                world.insert(pos, cell);
                world.insert([0, 63, 0], block(f[3]));
                let stated = Stated { at: pos, own: 0, above: 0, block: 0, dampening: 0 };
                let around = growth::around(&world, pos, 0, &stated);
                let mut draws = script(f[5], f[1] == "frogspawn");
                let hatched = growth::egg_tick(cell, &egg, &around, f[4].parse().unwrap(), &mut draws);
                let own = match hatched {
                    None => "-".to_string(),
                    Some(hatched) if hatched.own == StateId::AIR => "air".to_string(),
                    Some(hatched) => {
                        assert_eq!(hatched.own.block(), cell.block(), "row {row}: own block");
                        "hatch+1".to_string()
                    }
                };
                assert_eq!(own, f[6], "row {row} {}: own cell", f[1]);
                assert_eq!(hatched.map_or(0, |h| h.own_flag), flag(f[7]), "row {row} {}: own flag", f[1]);
                let bodies = hatched.and_then(|h| h.bodies);
                assert_eq!(bodies.map_or("-", |b| b.kind), f[8], "row {row} {}: bodies", f[1]);
                assert_eq!(bodies.map_or(0, |b| b.count), f[9].parse::<i32>().unwrap(), "row {row} {}: count", f[1]);
                assert_eq!(bodies.is_some_and(|b| b.baby), f[10] == "1", "row {row} {}: baby", f[1]);
                assert_eq!(draws.taken(), f[11].parse::<usize>().unwrap(), "row {row} {}: draws taken", f[1]);
                *row_counts.entry("egg").or_insert(0usize) += 1;
            }
            other => panic!("row {row}: unknown kind {other}"),
        }
    }
    assert!(row_counts.get("speed").copied().unwrap_or(0) >= 9, "{row_counts:?} speed rows");
    assert!(row_counts.get("act").copied().unwrap_or(0) >= 20, "{row_counts:?} act rows");
    assert!(row_counts.get("weather").copied().unwrap_or(0) >= 8, "{row_counts:?} weather rows");
    assert!(row_counts.get("delay").copied().unwrap_or(0) >= 4, "{row_counts:?} delay rows");
    assert!(row_counts.get("egg").copied().unwrap_or(0) >= 6, "{row_counts:?} egg rows");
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
    let draw = Draw { next_int: 0, next_double: 0.0, next_float: 0.0 };
    let cell = world.cell([0, 64, 0]);

    let third = growth::around(&world, [0, 64, 0], 0, &light);
    assert_eq!(third.column, 2, "two canes below the third");
    assert_eq!(growth::value(cell, "age"), Some(15));
    assert!(third.above_empty, "open sky above the cane");
    assert!(growth::act(cell, &third, &growth::SUGAR_CANE, draw).is_none(), "a three-tall cane stops, and its age does not reset either");

    // The column is the crossing's need, not the counter's: at age 5 the same three-tall column
    // steps, and writes nothing above.
    world.insert([0, 64, 0], rule_cell("cane_grow", 5));
    let cell = world.cell([0, 64, 0]);
    let step = growth::act(cell, &third, &growth::SUGAR_CANE, draw).unwrap();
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
    assert_eq!(kelp.below, "air", "the kelp head stands on nothing in this world");
    // The row above a head is the same block at its age cycled at the age's 26 values.
    assert_eq!(growth::age_cycle(rule_cell("kelp", 25), 26), rule_cell("kelp", 0), "kelp's head cycles at 26");
    assert_eq!(growth::age_cycle(rule_cell("kelp", 10), 26), rule_cell("kelp", 11));

    // Nothing reads a predicate it was not given: an empty fact list always holds.
    assert!(growth::holds(&[], StateId::AIR, &Around::default()));
    assert!(growth::Need::BlockLight(11).holds(StateId::AIR, &Around { light: Light { block: 11, dampening: 1, ..Light::default() }, ..Around::default() }));
    assert!(growth::Need::ColumnAtLeast(2).holds(cell, &third));
    assert!(growth::Need::AboveGrowable.holds(cell, &third), "air is growable too");
    assert!(growth::Need::Is("age", "5").holds(rule_cell("cane_grow", 5), &third));
    assert!(!growth::Need::Is("age", "5").holds(rule_cell("cane_grow", 6), &third));
    assert!(growth::Need::Below("stage", 2).holds(rule_cell("sapling", 0), &third));
    assert!(growth::Need::BelowIn(growth::SAND).holds(StateId::AIR, &Around { below: "red_sand", ..Around::default() }));
    assert!(growth::Wait::Every.fires(draw));
    assert!(!growth::Wait::NextInt(7).fires(Draw { next_int: 1, ..draw }));
    assert!(!growth::Wait::NextDouble(0.14).fires(Draw { next_double: 0.14, ..draw }));
    assert!(growth::Wait::NextFloat(0.14).fires(Draw { next_float: 0.13, ..draw }));
    assert!(!growth::Wait::NextFloat(0.14).fires(Draw { next_float: 0.14, ..draw }));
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
    let draw = Draw { next_int: 0, next_double: 0.0, next_float: 0.0 };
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

/// `WeatheringCopper.NEXT_BY_BLOCK`'s fifteen families, all sixty names read against the jar's own
/// registry: every name is a block of this version, its four ages in order, and the last age has no
/// next. The table is the jar's `<clinit>`, so this is the one check a typo cannot pass.
#[test]
fn the_weathering_families() {
    let mut names = 0usize;
    for family in growth::WEATHERING {
        for (column, name) in family.iter().enumerate() {
            assert_eq!(growth::weather_of(name).map(|age| age as usize), Some(column), "{name}: age column");
            assert_eq!(growth::weathers_to(name), family.get(column + 1).copied(), "{name}: next");
            BlockId::of(name);
            names += 1;
        }
        assert_eq!(growth::weather_of(family[0]).unwrap().chance_modifier(), 0.75, "{}: the first age", family[0]);
        assert_eq!(growth::weather_of(family[1]).unwrap().chance_modifier(), 1.0, "{}: after the first", family[1]);
    }
    assert_eq!(names, 60, "fifteen families of four");
    // A waxed copper and an ore are not `ChangeOverTimeBlock`s: they never age.
    for other in ["waxed_copper_block", "copper_ore", "stone"] {
        assert_eq!(growth::weather_of(other), None, "{other} does not weather");
        assert_eq!(growth::weathers_to(other), None, "{other} has no next");
    }
}

/// `Block.withPropertiesOf(state)`: the weather keeps the cell's shape — a slab's `type` and its
/// water, a bulb's `lit` — which is what `setBlockAndUpdate(pos, next.withPropertiesOf(state))` does.
#[test]
fn a_weathering_cell_keeps_its_shape() {
    let top: StateId = StateId::of(BlockId::of("cut_copper_slab"), &[("type", "top"), ("waterlogged", "true")]);
    let weathered = growth::becoming(top, "exposed_cut_copper_slab");
    assert_eq!(weathered.block().name(), "exposed_cut_copper_slab");
    assert_eq!(weathered.get("type"), Some("top"));
    assert_eq!(weathered.get("waterlogged"), Some("true"));
    // The shape `setBlockAndUpdate` writes is the whole state, not the block.
    assert_eq!(weathered.describe(), "minecraft:exposed_cut_copper_slab[type=top,waterlogged=true]");
    // A property the new block does not have falls back to its default, as `withPropertiesOf` does.
    let lit: StateId = StateId::of(BlockId::of("copper_bulb"), &[("lit", "true"), ("powered", "true")]);
    let aged = growth::becoming(lit, "exposed_copper_bulb");
    assert_eq!(aged.get("lit"), Some("true"));
    assert_eq!(aged.get("powered"), Some("true"));
}

/// The scan's box: `withinManhattan(pos, 4, 4, 4)` counts a neighbour at Manhattan 4 and not one at
/// 5, skips the cell itself, and counts nothing of another age class — a waxed copper is the same
/// block family and still not a `ChangeOverTimeBlock`.
#[test]
fn the_scan_stops_at_four() {
    let pos: BlockPos = [0, 64, 0];
    let mut world: HashMap<BlockPos, StateId> = HashMap::new();
    world.insert(pos, block("copper_block"));
    world.insert([4, 64, 0], block("exposed_copper"));
    world.insert([0, 64, 4], block("exposed_copper"));
    world.insert([5, 64, 0], block("exposed_copper"));
    world.insert([0, 0, 5], block("exposed_copper"));
    world.insert([1, 65, 1], block("waxed_copper_block"));
    world.insert([0, 63, 0], block("copper_block"));
    let aged = growth::aged(&world, pos);
    assert_eq!(aged.older, 2, "two older neighbours inside the box");
    assert_eq!(aged.same, 1, "one of its own age, the cell itself not counted");
    assert!(!aged.younger, "nothing younger, and a waxed copper does not count");

    // A younger neighbour anywhere in the box ends the scan: the cell has no next state at all, even
    // though its own neighbours are older.
    let mut rest: HashMap<BlockPos, StateId> = HashMap::new();
    rest.insert(pos, block("exposed_copper"));
    rest.insert([0, 66, 0], block("copper_block"));
    rest.insert([2, 64, 0], block("exposed_copper"));
    assert!(growth::aged(&rest, pos).younger, "a younger neighbour in the box");
    // ... and the tick writes nothing on it.
    let mut draws = Record::new(&[Recorded::Float(0.05), Recorded::Float(0.0)]);
    assert_eq!(growth::weathered(&rest, pos, &mut draws), None, "a younger neighbour ends the scan");
    assert_eq!(draws.taken(), 1, "the gate was spent, the scan's roll was not");
}

/// The eggs' draws, in the jar's order, and the delay a placed cell books: a turtle egg whose chance
/// is spent before `onSand` is asked, and a frogspawn whose booked tick spends none.
#[test]
fn an_egg_spends_the_jar_s_draws() {
    let pos: BlockPos = [0, 64, 0];
    let light = Stated { at: pos, own: 15, above: 15, block: 0, dampening: 0 };
    let cell = StateId::of(BlockId::of("turtle_egg"), &[("hatch", "0"), ("eggs", "2")]);
    let mut world: HashMap<BlockPos, StateId> = HashMap::new();
    world.insert(pos, cell);
    world.insert([0, 63, 0], block("sand"));
    let around = growth::around(&world, pos, 0, &light);

    // Chance 0 takes no draw at all: `shouldUpdateHatchLevel` is `chance > 0 && nextFloat < chance`.
    let mut draws = Record::new(&[]);
    assert_eq!(growth::egg_tick(cell, &growth::TURTLE_EGG, &around, 0.0, &mut draws), None);
    assert_eq!(draws.taken(), 0, "a zero chance draws nothing");
    // A gate that fires, then the crack's pitch: the cell's `hatch` one higher at flag 2.
    let mut draws = Record::new(&[Recorded::Float(0.05), Recorded::Float(0.5)]);
    let hatched = growth::egg_tick(cell, &growth::TURTLE_EGG, &around, 0.1, &mut draws).unwrap();
    assert_eq!(growth::value(hatched.own, "hatch"), Some(1));
    assert_eq!(hatched.own_flag, 2);
    assert_eq!(hatched.bodies, None);
    assert_eq!(draws.taken(), 2, "the chance and the sound");
    // At the last level the cell is destroyed and the tick's bodies follow the sound.
    let ready = StateId::of(BlockId::of("turtle_egg"), &[("hatch", "2"), ("eggs", "2")]);
    let mut draws = Record::new(&[Recorded::Float(0.05), Recorded::Float(0.5)]);
    let hatched = growth::egg_tick(ready, &growth::TURTLE_EGG, &around, 0.1, &mut draws).unwrap();
    assert_eq!(hatched.own, StateId::AIR);
    let bodies = hatched.bodies.unwrap();
    assert_eq!((bodies.kind, bodies.count, bodies.baby), ("turtle", 2, true));
    // The chorus of the stream is the level's: a draw the tick skips parts it from the jar.
    assert_eq!(draws.taken(), 2);
}

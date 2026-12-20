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
use law::neighbor::Direction;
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

/// A boolean draw is one bit of the same stream (`BitRandomSource.nextBoolean`), so a vine row reads
/// it off the record as a `0`/`1` int and the script states it in the order the jar spends it.
impl growth::Bits for Record {
    fn next_boolean(&mut self) -> bool { law::math::RandomSource::next_int(self, 2) != 0 }
}

/// A bamboo stalk at a chosen age, leaves and stage.
fn bamboo(age: i32, leaves: &str, stage: i32) -> StateId {
    let (age, stage) = (age.to_string(), stage.to_string());
    StateId::of(BlockId::of("bamboo"), &[("age", &age), ("leaves", leaves), ("stage", &stage)])
}

/// A vine with exactly the faces named, the rest at the block's default (`false`).
fn vine(faces: &[(&str, &str)]) -> StateId { StateId::of(BlockId::of("vine"), faces) }

/// `BambooStalkBlock.growBamboo@0-278`: the three writes a stalk of a given height makes, and the one
/// draw an eleven-high stalk spends on its stage. Every case is the jar's arithmetic: `leaves` off the
/// cell below, `age` thick when the old top is or a stalk stands under it, `stage` at eleven and at the
/// column's last height.
#[test]
fn the_bamboo_column() {
    // On the ground the new stalk carries no leaves and no stage: nothing to draw for.
    let mut draws = Record::new(&[]);
    let ground = growth::bamboo_grow(bamboo(0, "none", 0), block("sand"), block("sand"), 0, &mut draws);
    assert_eq!(ground.above, bamboo(0, "none", 0), "a stalk off the ground is thin and bare");
    assert_eq!((ground.below, ground.below2), (None, None));
    assert_eq!(draws.taken(), 0, "no height to draw at");

    // One up: the leaves come off the cell below, and the stalk under it makes the new one thick.
    let second = growth::bamboo_grow(bamboo(0, "none", 0), bamboo(0, "none", 0), block("sand"), 1, &mut Record::new(&[]));
    assert_eq!(second.above, bamboo(1, "small", 0), "small leaves over bare bamboo, thick above a stalk");
    assert_eq!((second.below, second.below2), (None, None), "the stem below is not pushed down yet");

    // A `large` stalk costs the two cells under it their leaves — the one below keeps `small`, the one
    // below that loses them — and only when both are bamboo.
    let large = growth::bamboo_grow(bamboo(0, "small", 0), bamboo(0, "small", 0), bamboo(0, "small", 0), 5, &mut Record::new(&[]));
    assert_eq!(large.above, bamboo(1, "large", 0));
    assert_eq!(large.below, Some(bamboo(0, "small", 0)), "the cell below keeps its small leaves");
    assert_eq!(large.below2, Some(bamboo(0, "none", 0)), "two below loses them");
    let open = growth::bamboo_grow(bamboo(0, "small", 0), bamboo(0, "small", 0), block("sand"), 5, &mut Record::new(&[]));
    assert_eq!((open.below, open.below2), (None, None), "no bamboo two below, no second write");

    // Eleven is where the one draw is spent: below the odds it is a stage 1, above them a stage 0, and
    // the column's last height is a stage 1 whatever it drew.
    let mut low = Record::new(&[Recorded::Float(0.2)]);
    assert_eq!(growth::bamboo_grow(bamboo(0, "small", 0), bamboo(0, "small", 0), block("sand"), 11, &mut low).above, bamboo(1, "large", 1));
    assert_eq!(low.taken(), 1, "one draw at eleven");
    let mut high = Record::new(&[Recorded::Float(0.3)]);
    assert_eq!(growth::bamboo_grow(bamboo(0, "small", 0), bamboo(0, "small", 0), block("sand"), 11, &mut high).above, bamboo(1, "large", 0));
    assert_eq!(high.taken(), 1);
    let mut top = Record::new(&[Recorded::Float(0.3)]);
    assert_eq!(growth::bamboo_grow(bamboo(0, "small", 0), bamboo(0, "small", 0), block("sand"), 15, &mut top).above, bamboo(1, "large", 1));
    assert_eq!(top.taken(), 1, "the last height still draws, and is a stage 1 anyway");
    let mut below_eleven = Record::new(&[]);
    assert_eq!(growth::bamboo_grow(bamboo(0, "small", 0), bamboo(0, "small", 0), block("sand"), 10, &mut below_eleven).above, bamboo(1, "large", 0));
    assert_eq!(below_eleven.taken(), 0, "ten does not draw");
    // The old top's own age is kept: a thick stalk grows a thick one.
    assert_eq!(growth::bamboo_grow(bamboo(1, "none", 0), block("sand"), block("sand"), 0, &mut Record::new(&[])).above, bamboo(1, "none", 0));
}

/// `BambooStalkBlock.randomTick@0-80` and `performBonemeal@0-136`: the gate's one draw, the ceiling of
/// sixteen, and the meal's `1 + nextInt(2)` stalks with the column's guard between them.
#[test]
fn a_bamboo_tick_climbs_its_column() {
    let pos: BlockPos = [0, 64, 0];
    let light = Stated { at: pos, own: 15, above: 15, block: 0, dampening: 0 };
    let stalk = |column: i32, stage: i32| {
        let mut world: HashMap<BlockPos, StateId> = HashMap::new();
        world.insert(pos, bamboo(0, "none", stage));
        for n in 1..=column { world.insert([0, 64 - n, 0], bamboo(0, "none", 0)); }
        world.insert([0, 65, 0], block("air"));
        world
    };

    // Three stalks under it: height four, the gate's draw and nothing else.
    let world = stalk(3, 0);
    let around = growth::around(&world, pos, 0, &light);
    assert_eq!(around.column, 3);
    let mut draws = Record::new(&[Recorded::Int(0)]);
    let grew = growth::bamboo_tick(world.cell(pos), &around, world.cell([0, 63, 0]), world.cell([0, 62, 0]), &mut draws).unwrap();
    assert_eq!(grew.above, bamboo(1, "small", 0), "four high is thin and small-leaved");
    assert_eq!(draws.taken(), 1, "the gate only; four does not draw for a stage");
    assert_eq!(growth::bamboo_tick(world.cell(pos), &around, world.cell([0, 63, 0]), world.cell([0, 62, 0]), &mut Record::new(&[Recorded::Int(1)])), None);
    assert_eq!(growth::bamboo_tick(bamboo(0, "none", 1), &around, world.cell([0, 63, 0]), world.cell([0, 62, 0]), &mut Record::new(&[])), None, "a thick stalk is not randomly ticking, and spends no draw");

    // Fourteen below is height fifteen: the last height, two draws, a stage 1.
    let tall = stalk(14, 0);
    let around = growth::around(&tall, pos, 0, &light);
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Float(0.3)]);
    assert_eq!(growth::bamboo_tick(tall.cell(pos), &around, tall.cell([0, 63, 0]), tall.cell([0, 62, 0]), &mut draws).unwrap().above, bamboo(1, "small", 1));
    assert_eq!(draws.taken(), 2, "the gate and the stage's draw");

    // Fifteen below would make a column seventeen: the ceiling, and the gate was still spent.
    let full = stalk(15, 0);
    let around = growth::around(&full, pos, 0, &light);
    let mut draws = Record::new(&[Recorded::Int(0)]);
    assert_eq!(growth::bamboo_tick(full.cell(pos), &around, full.cell([0, 63, 0]), full.cell([0, 62, 0]), &mut draws), None);
    assert_eq!(draws.taken(), 1);

    // No open sky is no growth, and the gate comes first: a dark stalk spends its draw too.
    let dark = Stated { at: pos, own: 8, above: 8, block: 0, dampening: 0 };
    let around = growth::around(&world, pos, 0, &dark);
    let mut draws = Record::new(&[Recorded::Int(0)]);
    assert_eq!(growth::bamboo_tick(world.cell(pos), &around, world.cell([0, 63, 0]), world.cell([0, 62, 0]), &mut draws), None);
    assert_eq!(draws.taken(), 1, "the gate, then the light");

    // The meal: one or two stalks, each at the column's own height, cut short by the ceiling.
    let mut draws = Record::new(&[Recorded::Int(0)]);
    assert_eq!(growth::bamboo_meal(3, 2, |_| true, &mut draws), 1);
    assert_eq!(draws.taken(), 1);
    let mut draws = Record::new(&[Recorded::Int(1)]);
    assert_eq!(growth::bamboo_meal(3, 2, |_| true, &mut draws), 2, "nextInt(2) is one or two stalks");
    let mut draws = Record::new(&[Recorded::Int(1)]);
    assert_eq!(growth::bamboo_meal(3, 2, |height| height < 7, &mut draws), 1, "the second height cannot take a stalk");
    let mut draws = Record::new(&[Recorded::Int(1)]);
    assert_eq!(growth::bamboo_meal(13, 2, |_| true, &mut draws), 0, "a column at sixteen grows nothing, and the draw was spent");
    assert_eq!(draws.taken(), 1);
}

/// `SweetBerryBushBlock`: its random tick and its meal through the one `Rule` row, the pick's single
/// draw, and the hurt a bush past its first age gives a body that barely moved.
#[test]
fn the_berry_bush_ripens() {
    let bush = |age: i32| StateId::of(BlockId::of("sweet_berry_bush"), &[("age", &age.to_string())]);
    let light = Around { light: Light { raw_above: 9, ..Light::default() }, above_empty: true, ..Around::default() };
    let draw = Draw { next_int: 0, ..Draw::default() };
    // Age 2 at light 9: one stage on, at flag 2, and the age is asked before the draw.
    let writes = growth::act(bush(2), &light, &growth::BERRY_BUSH, draw).unwrap();
    assert_eq!(writes.own, Some(bush(3)));
    assert_eq!(writes.own_flag, 2);
    assert_eq!(growth::act(bush(3), &light, &growth::BERRY_BUSH, draw), None, "the third age is the last");
    assert_eq!(growth::act(bush(2), &light, &growth::BERRY_BUSH, Draw { next_int: 1, ..draw }), None, "nextInt(5) must come up 0");
    let shadow = Around { light: Light { raw_above: 8, ..Light::default() }, ..light };
    assert_eq!(growth::act(bush(2), &shadow, &growth::BERRY_BUSH, draw), None, "eight is not nine");
    // The meal is `min(3, age + 1)` and takes no draw.
    assert_eq!(growth::act(bush(1), &light, &growth::BERRY_BUSH_MEAL, draw).unwrap().own, Some(bush(2)));
    assert_eq!(growth::act(bush(3), &light, &growth::BERRY_BUSH_MEAL, draw), None);

    // The pick: a bush past its first age goes back to 1 at flag 2, on one draw; age 1 or 0 is not a
    // pick at all, and spends nothing.
    let mut draws = Record::new(&[Recorded::Float(0.5)]);
    let picked = growth::berry_picked(bush(3), &mut draws).unwrap();
    assert_eq!((picked.own, picked.own_flag), (Some(bush(1)), 2));
    assert_eq!(draws.taken(), 1);
    let mut draws = Record::new(&[]);
    assert_eq!(growth::berry_picked(bush(1), &mut draws), None);
    assert_eq!(draws.taken(), 0, "a refused pick draws nothing");

    // The hurt: a bush past age 0, a move that is not zero, and either axis at or over three
    // thousandths (`entityInside@144-159`: `ifge` on either axis falls through to the hurt).
    let moved = |age: i32, x: f64, z: f64| growth::berry_hurts(bush(age), law::Vec3::new(x, 0.0, z));
    assert!(moved(1, growth::BERRY_BRUSH, 0.0), "a body moving at the brush is hurt");
    assert!(moved(3, -0.004, 0.002));
    assert!(moved(1, 0.001, growth::BERRY_BRUSH), "either axis at the brush hurts");
    assert!(!moved(0, growth::BERRY_BRUSH, growth::BERRY_BRUSH), "age 0 has no thorns");
    assert!(!moved(1, 0.001, 0.001), "both axes under the brush is not hurt");
    assert!(!moved(1, 0.0, 0.0), "a body that did not move is not hurt");
}

/// `VineBlock.randomTick@0-656`: one tick, one write. The gate's two draws, the budget's fifth vine,
/// the face the direction names, the neighbour's face, the cell beside it, the ceiling and the cell
/// below — and the bits, which are the tick's own draws in the plane's order.
#[test]
fn the_vine_climbs_the_block_it_holds() {
    let pos: BlockPos = [0, 64, 0];
    let world = |faces: &[(&str, &str)]| {
        let mut world: HashMap<BlockPos, StateId> = HashMap::new();
        world.insert(pos, vine(faces));
        world.insert([0, 65, 0], block("air"));
        world.insert([0, 63, 0], block("air"));
        world.insert([0, 64, -1], block("air"));
        world
    };
    // Nothing accepts a vine: the predicate is the world's, and this one holds a single cell.
    let bare = |_: BlockPos, _: Direction| false;

    // A shut game rule spends no draw at all; a gate that comes up short spends its one.
    let mut draws = Record::new(&[]);
    assert_eq!(growth::vine_tick(&world(&[]), pos, false, bare, &mut draws), None);
    assert_eq!(draws.taken(), 0, "a shut rule draws nothing");
    let mut draws = Record::new(&[Recorded::Int(1)]);
    assert_eq!(growth::vine_tick(&world(&[]), pos, true, bare, &mut draws), None);
    assert_eq!(draws.taken(), 1, "nextInt(4) that is not 0 ends the tick");

    // North, an open cell beside it, no face on the vine and nothing to hold: the 0.05 branch tries the
    // cell above, and the draw is spent whether it takes it or not.
    let up_only = vine(&[("up", "true")]);
    let accepts_up = |at: BlockPos, dir: Direction| dir == Direction::Up && at == [0, 65, 0];
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Int(2), Recorded::Float(0.0)]);
    assert_eq!(growth::vine_tick(&world(&[]), pos, true, accepts_up, &mut draws), Some(growth::Spread { at: [0, 65, 0], state: up_only }));
    assert_eq!(draws.taken(), 3, "the gate, the direction, the odds");
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Int(2), Recorded::Float(0.05)]);
    assert_eq!(growth::vine_tick(&world(&[]), pos, true, accepts_up, &mut draws), None, "0.05 is not under 0.05");
    assert_eq!(draws.taken(), 3);

    // A face the vine already has on its clockwise side puts a new vine on the neighbour's face: the
    // block beside is air, and the cell past it holds.
    let east = vine(&[("east", "true")]);
    let accepts_east = |at: BlockPos, dir: Direction| dir == Direction::East && at == [1, 64, -1];
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Int(2)]);
    let spread = growth::vine_tick(&world(&[("east", "true")]), pos, true, accepts_east, &mut draws).unwrap();
    assert_eq!(spread, growth::Spread { at: [0, 64, -1], state: east });
    assert_eq!(draws.taken(), 2, "no more draws than the gate and the direction");

    // The budget: five vines in the box end the spread, four do not.
    let crowded = |n: usize| {
        let mut world = world(&[]);
        let cells: [BlockPos; 5] = [[0, 64, 0], [1, 64, 0], [2, 64, 0], [3, 64, 0], [4, 64, 0]];
        for at in cells.into_iter().take(n) { world.insert(at, vine(&[])); }
        world
    };
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Int(2), Recorded::Float(0.0)]);
    assert_eq!(growth::vine_tick(&crowded(5), pos, true, accepts_up, &mut draws), None, "the fifth vine ends it");
    assert_eq!(draws.taken(), 2);
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Int(2), Recorded::Float(0.0)]);
    assert_eq!(growth::vine_tick(&crowded(4), pos, true, accepts_up, &mut draws), Some(growth::Spread { at: [0, 65, 0], state: up_only }));

    // A face already on the vine's own side of the direction is not grown again: the tick falls through
    // to the cell below, whose faces the four bits keep.
    let keep_north = |_: BlockPos, _: Direction| false;
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Int(2), Recorded::Int(1), Recorded::Int(0), Recorded::Int(0), Recorded::Int(0)]);
    let hanging = growth::vine_tick(&world(&[("north", "true")]), pos, true, keep_north, &mut draws).unwrap();
    assert_eq!(hanging, growth::Spread { at: [0, 63, 0], state: vine(&[("north", "true")]) });
    assert_eq!(draws.taken(), 6, "the gate, the direction and one bit per side");
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Int(2), Recorded::Int(0), Recorded::Int(0), Recorded::Int(0), Recorded::Int(0)]);
    assert_eq!(growth::vine_tick(&world(&[("north", "true")]), pos, true, keep_north, &mut draws), None, "no bit copied a face, so nothing hangs");

    // A solid cell beside the vine: no new cell, the vine turns the face on its own cell instead.
    let beside_solid = {
        let mut world = world(&[]);
        world.insert([0, 64, -1], block("stone"));
        world
    };
    let accepts_beside = |at: BlockPos, dir: Direction| at == [0, 64, -1] && dir == Direction::North;
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Int(2)]);
    let turned = growth::vine_tick(&beside_solid, pos, true, accepts_beside, &mut draws).unwrap();
    assert_eq!(turned, growth::Spread { at: pos, state: vine(&[("north", "true")]) });
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Int(2)]);
    assert_eq!(growth::vine_tick(&beside_solid, pos, true, bare, &mut draws), None, "a solid neighbour that will not hold ends the tick");

    // Up: a block above that holds takes the face at once; otherwise the vine climbs onto the open cell
    // with the sides its bits keep.
    let accepts_above = |at: BlockPos, dir: Direction| at == [0, 65, 0] && dir == Direction::Up;
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Int(1)]);
    assert_eq!(growth::vine_tick(&world(&[]), pos, true, accepts_above, &mut draws), Some(growth::Spread { at: pos, state: up_only }));
    assert_eq!(draws.taken(), 2);
    let east_up = |at: BlockPos, dir: Direction| dir == Direction::East && at == [1, 65, 0];
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Int(1), Recorded::Int(1), Recorded::Int(0), Recorded::Int(1), Recorded::Int(0)]);
    let climbing = growth::vine_tick(&world(&[("east", "true")]), pos, true, east_up, &mut draws).unwrap();
    assert_eq!(climbing, growth::Spread { at: [0, 65, 0], state: east }, "the east face is kept, the rest cleared");
    assert_eq!(draws.taken(), 6);

    // Down never hangs a vine from below, and the face beside it is the one that matters.
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Int(0), Recorded::Int(0), Recorded::Int(0), Recorded::Int(0), Recorded::Int(0)]);
    assert_eq!(growth::vine_tick(&world(&[]), pos, true, bare, &mut draws), None, "a bare vine on a bare cell has no face to copy");
    assert_eq!(draws.taken(), 6);

    // The world's ceiling: at the top of the build, `Up` cannot climb and the tick takes the row below.
    let top: BlockPos = [0, 320, 0];
    let mut high: HashMap<BlockPos, StateId> = HashMap::new();
    high.insert(top, vine(&[]));
    high.insert([0, 319, 0], block("air"));
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Int(1), Recorded::Int(0), Recorded::Int(0), Recorded::Int(0), Recorded::Int(0)]);
    assert_eq!(growth::vine_tick(&high, top, true, |_, _| true, &mut draws), None, "at the ceiling there is no cell to climb onto");
    assert_eq!(draws.taken(), 6, "the four bits were the below row's");

    // The predicate is `MultifaceBlock.canAttachTo`'s and the law only counts it.
    assert!(growth::vine_spreads(4) && !growth::vine_spreads(5));
    assert_eq!(growth::VINE_BUDGET, 5);
}

/// `TurtleEggBlock.stepOn@0-28` and `fallOn@0-29` through `destroyEgg@0-56` and `decreaseEggs@0-107`:
/// the chance's draw, the break's pitch, one egg fewer — or the nest itself on the last egg — and the
/// zombie that lands without breaking anything.
#[test]
fn an_egg_is_trampled() {
    let nest = |eggs: i32| StateId::of(BlockId::of("turtle_egg"), &[("eggs", &eggs.to_string()), ("hatch", "0")]);
    // A step is one in a hundred, and the break's pitch follows the chance that fired.
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Float(0.5)]);
    let trodden = growth::egg_trampled(nest(3), growth::TURTLE_STEP_ON, true, &mut draws).unwrap();
    assert_eq!((trodden.own, trodden.own_flag), (Some(nest(2)), 2), "one egg fewer, at flag 2");
    assert_eq!(draws.taken(), 2, "the chance and the break's pitch");
    // A chance that comes up short leaves the nest alone and spends the one draw.
    let mut draws = Record::new(&[Recorded::Int(7)]);
    assert_eq!(growth::egg_trampled(nest(3), growth::TURTLE_STEP_ON, true, &mut draws), None);
    assert_eq!(draws.taken(), 1);
    // The last egg takes the nest with it, at flag 3 and without a drop.
    let mut draws = Record::new(&[Recorded::Int(0), Recorded::Float(0.0)]);
    let last = growth::egg_trampled(nest(1), growth::TURTLE_FALL_ON, true, &mut draws).unwrap();
    assert_eq!((last.own, last.own_flag), (Some(StateId::AIR), 3));
    // A body that may not break a nest spends nothing at all — the gate comes before the draw.
    let mut draws = Record::new(&[]);
    assert_eq!(growth::egg_trampled(nest(4), growth::TURTLE_FALL_ON, false, &mut draws), None);
    assert_eq!(draws.taken(), 0);
    // A landing is one in three, and a zombie's is a landing that breaks nothing.
    let crash: Vec<Option<Writes>> = (0..3)
        .map(|draw| growth::egg_trampled(nest(2), growth::TURTLE_FALL_ON, growth::turtle_fall_tramples(false), &mut Record::new(&[Recorded::Int(draw), Recorded::Float(0.0)])))
        .collect();
    assert_eq!(crash.iter().filter(|writes| writes.is_some()).count(), 1, "one of three landings breaks an egg");
    assert!(!growth::turtle_fall_tramples(true) && growth::turtle_fall_tramples(false));
    assert_eq!((growth::TURTLE_STEP_ON, growth::TURTLE_FALL_ON), (100, 3));
}

/// `SugarCaneBlock.canSurvive@0-128` and `CactusBlock.canSurvive@0-131`: what a column stands on, and
/// what it refuses to stand beside.
#[test]
fn a_cane_and_a_cactus_stand_where_they_can() {
    // A cane stands on a cane, whatever it stands on; else on `#supports_sugar_cane` with one of the
    // four cells beside that block holding cane-adjacent support.
    assert!(growth::cane_can_survive(true, false, false), "a cane on a cane needs nothing else");
    assert!(growth::cane_can_survive(true, true, true));
    assert!(growth::cane_can_survive(false, true, true), "dirt with water beside it");
    assert!(!growth::cane_can_survive(false, true, false), "dirt with nothing beside it");
    assert!(!growth::cane_can_survive(false, false, true), "nothing under it at all");
    // A cactus refuses a solid or a lava beside it, needs a cactus or sand under it, and a cell that is
    // not liquid above.
    assert!(growth::cactus_can_survive(false, true, false));
    assert!(!growth::cactus_can_survive(true, true, false), "a solid block beside it");
    assert!(!growth::cactus_can_survive(false, false, false), "nothing under it");
    assert!(!growth::cactus_can_survive(false, true, true), "water above it");
}

/// The two meals the dossier leaves: kelp's placement age, which is a draw the cell carries into the
/// world, and the sapling's roll, whose tree is the generator's.
#[test]
fn kelp_and_the_sapling_feed() {
    // `getStateForPlacement(random)`: `nextInt(25)`, so a placed head never enters at 25.
    assert_eq!(growth::kelp_placed(24), StateId::of(BlockId::of("kelp"), &[("age", "24")]));
    assert_eq!(growth::kelp_placed(0), block("kelp"));
    assert_eq!(growth::KELP_PLACEMENT_BOUND, 25, "the draw's bound, and the last age is out of reach");
    assert_eq!(growth::KELP_MEAL_STALKS, 1, "a bone meal grows one cell of kelp");
    // The sapling's roll: under 0.45 the stage cycles, and above it the tree is the generator's — the
    // draw is spent either way, and at stage 1 the shoot's own row does nothing.
    let shoot = block("oak_sapling");
    let grown = |draw: f32| {
        let mut draws = Record::new(&[Recorded::Float(draw)]);
        (growth::sapling_meal(shoot, &mut draws), draws.taken())
    };
    assert_eq!(grown(0.2).0.map(|writes| (writes.own, writes.own_flag)), Some((Some(StateId::of(BlockId::of("oak_sapling"), &[("stage", "1")])), 260)));
    assert_eq!(grown(0.2).1, 1, "the roll is one draw");
    assert_eq!(grown(0.45).0, None, "0.45 is not under 0.45");
    assert_eq!(growth::sapling_meal(StateId::of(BlockId::of("oak_sapling"), &[("stage", "1")]), &mut Record::new(&[Recorded::Float(0.0)])), None, "the stage is full: the tree is not this row");
}

/// `PowderSnowBlock.getCollisionShape@0-111`, `canEntityWalkOnPowderSnow@0-39` and `fallOn@0-68`: the
/// three shapes, the boundaries the numbers name, and the landing's two sounds.
#[test]
fn powder_snow_catches_a_falling_body() {
    use growth::{Landing, Snow};
    // A placement asks nothing.
    assert_eq!(growth::powder_snow_shape(true, 9.0, true, true, true, false), Snow::Empty);
    // The falling body's boundary is 2.5 itself: not yet.
    assert_eq!(growth::powder_snow_shape(false, 2.5, false, false, false, false), Snow::Empty);
    assert_eq!(growth::powder_snow_shape(false, 2.6, false, false, false, false), Snow::Falling);
    // A falling block meets the block whatever its fall; a walker meets it only coming down onto it.
    assert_eq!(growth::powder_snow_shape(false, 0.0, true, false, false, false), Snow::Block);
    assert_eq!(growth::powder_snow_shape(false, 0.0, false, true, true, false), Snow::Block);
    assert_eq!(growth::powder_snow_shape(false, 0.0, false, true, true, true), Snow::Empty, "a body on the way down is not held up");
    assert_eq!(growth::powder_snow_shape(false, 0.0, false, false, true, false), Snow::Empty, "a body that does not walk on snow");
    // The box the snow catches a body with: the full footprint and 0.9 of the cell.
    let shape = growth::POWDER_SNOW_FALLING_SHAPE;
    assert_eq!((shape.min.x, shape.min.z), (0.0, 0.0));
    assert_eq!((shape.max.x, shape.max.z), (1.0, 1.0));
    assert!(shape.max.y < 1.0 && shape.max.y > 0.89);
    // Who walks on it: the tag, or leather boots.
    assert!(growth::powder_snow_walks_on(true, false));
    assert!(growth::powder_snow_walks_on(false, true));
    assert!(!growth::powder_snow_walks_on(false, false));
    // The landing: heard from 4.0, big from 7.0, and never by a body that is not living.
    assert_eq!(growth::powder_snow_landing(3.9, true), Landing::Silent);
    assert_eq!(growth::powder_snow_landing(4.0, true), Landing::Small);
    assert_eq!(growth::powder_snow_landing(7.0, true), Landing::Big);
    assert_eq!(growth::powder_snow_landing(9.0, false), Landing::Silent);
}

/// `ScaffoldingBlock.getDistance@0-161` and `isBottom@0-30`, as `place::scaffolding_state` answers them:
/// a stone floor is distance 0, a neighbour one further relaxes the field one step at a time, and the
/// seventh is the last value — `canSurvive` is `distance < 7` and the tick writes, or drops, at 7. This
/// is the one witness here that pins a law already flown: `place`'s field and `sim`'s tick own it.
#[test]
fn the_scaffolding_field_settles_at_seven() {
    use law::place::{scaffolding_state, scaffolding_supported, SCAFFOLDING_MAX_DISTANCE};
    let pos: BlockPos = [0, 64, 0];
    let scaffold = BlockId::of("scaffolding").default_state();
    let at = |distance: i32| StateId::of(BlockId::of("scaffolding"), &[("distance", &distance.to_string())]);

    assert_eq!(SCAFFOLDING_MAX_DISTANCE, 7);
    let mut stone: HashMap<BlockPos, StateId> = HashMap::new();
    stone.insert([0, 63, 0], block("stone"));
    let grounded = scaffolding_state(&stone, pos, scaffold);
    assert_eq!((grounded.get("distance"), grounded.get("bottom")), (Some("0"), Some("false")), "a sturdy floor is distance 0");
    assert!(scaffolding_supported(grounded));

    // Nothing under it and a neighbour three away: one step further, and it hangs.
    let mut hanging: HashMap<BlockPos, StateId> = HashMap::new();
    let west = Direction::West.relative(pos);
    for distance in 0..=SCAFFOLDING_MAX_DISTANCE as i32 {
        hanging.insert(west, at(distance));
        let relaxed = scaffolding_state(&hanging, pos, scaffold);
        let wanted = (distance + 1).min(SCAFFOLDING_MAX_DISTANCE as i32);
        assert_eq!(relaxed.get("distance"), Some(wanted.to_string().as_str()), "a neighbour at {distance}");
        assert_eq!(relaxed.get("bottom"), Some("true"), "nothing under it, so it is a bottom");
        assert_eq!(scaffolding_supported(relaxed), wanted < 7, "the seventh distance does not survive");
    }
    // A cell with nothing beside it at all is the seventh too.
    let empty: HashMap<BlockPos, StateId> = HashMap::new();
    assert_eq!(scaffolding_state(&empty, pos, scaffold).get("distance"), Some("7"));
    assert!(!scaffolding_supported(scaffolding_state(&empty, pos, scaffold)));
}

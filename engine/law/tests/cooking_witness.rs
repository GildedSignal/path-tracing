//! Cooking: one counter per station, driven by the jar's own recipe rows.
//!
//! Every row of `data/cooking.tsv` is one observation, and its `provenance` column names where it
//! came from:
//!
//! - `jar:26.3:data/minecraft/recipe/<file>.json` — read out of
//!   `minecraft-26.3-server.jar` -> `META-INF/versions/26.3/server-26.3.jar`. The 26.3 data states
//!   `cookingtime` on all 116 cooking recipes; the 26.2 data states it on the nine campfire ones
//!   only (same 600), the rest inheriting their recipe type's default.
//!
//! The counter itself is **derived**: `basis/clock.rs:17-26` with `step +1`, `at` = the row's
//! `ticks`, reset 0 — the recurrence the food, air and effect rows already pin. What the rows below
//! prove is the row type and the second reset (the count belongs to the ingredient), not the clock.
//!
//! What no row here can prove, and is reported rather than modelled: whether a station scales its
//! row's `ticks` (the 26.3 data says 200 for furnace, smoker and blast furnace alike, 600 for the
//! campfire), the brewing stand (its mixes and its brew time are code, and no dossier exists in this
//! worktree), fuel, experience, and the output slot's capacity.

use law::basis::clock::Crossing;
use law::cooking::{row, Cook, Recipe, Station};

/// One row of the table, with the lifetime of the `include_str!` it was parsed from.
struct Row {
    station: Station,
    inputs: Vec<&'static str>,
    ticks: i32,
    output: &'static str,
    provenance: &'static str,
}

fn station_of(name: &str) -> Station {
    match name {
        "furnace" => Station::Furnace,
        "smoker" => Station::Smoker,
        "blast_furnace" => Station::BlastFurnace,
        "campfire" => Station::Campfire,
        "brewing_stand" => Station::BrewingStand,
        other => panic!("unknown station {other}"),
    }
}

fn table() -> Vec<Row> {
    include_str!("data/cooking.tsv")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let field: Vec<&'static str> = line.split('\t').collect();
            assert_eq!(field.len(), 5, "row must have 5 fields: {line}");
            Row {
                station: station_of(field[0]),
                inputs: field[1].split(',').collect(),
                ticks: field[2].parse().expect("ticks"),
                output: field[3],
                provenance: field[4],
            }
        })
        .collect()
}

/// The law's rows, borrowing their key lists from `table`. `table` must outlive the result.
fn recipes(table: &[Row]) -> Vec<Recipe<'_>> {
    table
        .iter()
        .map(|row| Recipe { station: row.station, inputs: &row.inputs, ticks: row.ticks, output: row.output })
        .collect()
}

/// Every row names a jar file inside the 26.3 server jar, and the table is complete for the four
/// data-driven stations: 73 smelting, 25 blasting, 9 smoking, 9 campfire.
#[test]
fn every_row_is_jar_data_and_the_table_is_whole() {
    let table = table();
    for row in &table {
        assert!(row.provenance.starts_with("jar:26.3:data/minecraft/recipe/"), "{} is not jar data", row.provenance);
        assert!(row.provenance.ends_with(".json"), "{} names no recipe file", row.provenance);
        assert!(!row.inputs.is_empty(), "{} has no ingredient", row.provenance);
        assert!(row.ticks > 0, "{} must take a tick", row.provenance);
    }
    let count = |station: Station| table.iter().filter(|row| row.station == station).count();
    assert_eq!(
        (count(Station::Furnace), count(Station::BlastFurnace), count(Station::Smoker), count(Station::Campfire)),
        (73, 25, 9, 9),
        "the four data-driven stations hold 116 rows"
    );
    // A row's (station, ingredient) is its key: no two rows of one station share an ingredient.
    for (i, a) in table.iter().enumerate() {
        for (j, b) in table.iter().enumerate() {
            if i < j && a.station == b.station {
                assert!(a.inputs.iter().all(|key| !b.inputs.contains(key)), "{} and {} share an ingredient on one station", a.provenance, b.provenance);
            }
        }
    }
}

/// A row's counter is the clock's row: `+1` a tick, firing at `ticks`, reset 0. Structure only —
/// the times themselves are the table's.
#[test]
fn a_row_is_a_clock_row() {
    let table = table();
    for (row, recipe) in table.iter().zip(recipes(&table)) {
        assert_eq!(recipe.clock(), Crossing { step: 1, at: row.ticks, land: 0 });
    }
}

/// The observation the whole behaviour is named for: the output appears on exactly the row's tick,
/// not before and not after, and the counter is back at zero the moment it does.
#[test]
fn the_output_lands_on_the_rows_tick_and_the_count_restarts() {
    let table = table();
    let recipes = recipes(&table);
    for parsed in &table {
        let key = parsed.inputs[0];
        let tags: Vec<&str> = key.strip_prefix('#').into_iter().collect();
        let found = row(&recipes, parsed.station, key, &tags).expect("the row is in the table");
        assert_eq!((found.ticks, found.output), (parsed.ticks, parsed.output));

        let mut cook = Cook::default();
        cook.set_input(Some(key));
        for tick in 1..parsed.ticks {
            assert_eq!(cook.tick(Some(found)), None, "{} produced its output on tick {tick} of {}", parsed.provenance, parsed.ticks);
            assert_eq!(cook.progress, tick, "{} count on tick {tick}", parsed.provenance);
        }
        assert_eq!(cook.tick(Some(found)), Some(parsed.output), "{} on tick {}", parsed.provenance, parsed.ticks);
        assert_eq!(cook.progress, 0, "{} restarts after firing", parsed.provenance);
        // And it can do it again.
        for _ in 1..parsed.ticks {
            assert_eq!(cook.tick(Some(found)), None);
        }
        assert_eq!(cook.tick(Some(found)), Some(parsed.output), "{} a second time", parsed.provenance);
    }
}

/// The second reset: the count belongs to the ingredient. Writing the same ingredient keeps it;
/// any other ingredient, or an emptied slot, starts it again from zero.
#[test]
fn the_count_belongs_to_the_ingredient() {
    let table = table();
    let recipes = recipes(&table);
    let beef = recipes.iter().find(|r| r.station == Station::Furnace && r.output == "minecraft:cooked_beef").unwrap();
    let mut cook = Cook::default();
    cook.set_input(Some("minecraft:beef"));
    for _ in 0..150 {
        cook.tick(Some(beef));
    }
    assert_eq!(cook.progress, 150);
    // The same write: the count stays where it was.
    cook.set_input(Some("minecraft:beef"));
    assert_eq!(cook.progress, 150, "a repeated write must not restart the count");
    // Another ingredient: back to zero, and no output on the tick the old count would have fired.
    cook.set_input(Some("minecraft:cod"));
    assert_eq!(cook.progress, 0);
    let cod = recipes.iter().find(|r| r.station == Station::Furnace && r.output == "minecraft:cooked_cod");
    if let Some(cod) = cod {
        for _ in 0..49 {
            cook.tick(Some(cod));
        }
        assert_eq!(cook.progress, 49);
    }
    // Emptied slot: zero, and a tick with no row keeps it at zero.
    cook.set_input(None);
    assert_eq!((cook.progress, cook.input), (0, None));
    assert_eq!(cook.tick(None), None);
    assert_eq!(cook.progress, 0);
}

/// A tick that cannot cook resets the count without producing anything, whatever the reason: the
/// slot holds nothing the station has a row for, or the caller's gate (no fuel, full output) says
/// no. The driver takes that as "no row this tick".
#[test]
fn a_tick_that_cannot_cook_returns_the_count_to_zero() {
    let table = table();
    let recipes = recipes(&table);
    let mut cook = Cook::default();
    let smelt = recipes.iter().find(|r| r.station == Station::Furnace && r.output == "minecraft:iron_ingot").unwrap();
    cook.set_input(Some("minecraft:iron_ore"));
    for _ in 0..199 {
        assert_eq!(cook.tick(Some(smelt)), None);
    }
    assert_eq!(cook.progress, 199);
    // The fuel runs out one tick before the row would have fired.
    assert_eq!(cook.tick(None), None);
    assert_eq!(cook.progress, 0, "an interrupted cook keeps nothing");
    // Nothing cookable in the slot at all: the row lookup finds nothing.
    assert_eq!(row(&recipes, Station::Furnace, "minecraft:dirt", &[]), None);
}

/// The station is part of the key: the same ingredient and the same output are three different
/// rows on a furnace, a smoker and a campfire, and the counter's `at` comes from the station's row.
/// A furnace and a smoker row agree on the ingredient, the output *and* the tick count (200) and are
/// still two rows — only the station tells them apart. This is also the finding that `ticks` is a
/// station's fact, not a recipe's: within each station below, every row shares one value.
#[test]
fn the_station_separates_rows_that_agree_on_everything_else() {
    let table = table();
    let recipes = recipes(&table);
    let beef = |station| row(&recipes, station, "minecraft:beef", &[]).map(|row| (row.ticks, row.output));
    assert_eq!(
        (beef(Station::Furnace), beef(Station::Smoker), beef(Station::Campfire), beef(Station::BlastFurnace)),
        (
            Some((200, "minecraft:cooked_beef")),
            Some((200, "minecraft:cooked_beef")),
            Some((600, "minecraft:cooked_beef")),
            None,
        ),
        "a blast furnace does not cook food, and a furnace and a smoker row differ only in their station"
    );
    for station in [Station::Furnace, Station::Smoker, Station::BlastFurnace, Station::Campfire] {
        let times: Vec<i32> = table.iter().filter(|row| row.station == station).map(|row| row.ticks).collect();
        assert!(times.windows(2).all(|pair| pair[0] == pair[1]), "{station:?} holds more than one tick count: {times:?}");
    }
}

//! The item row, and the tool rule scan as one first-match table.
//!
//! Two claims are witnessed here, both from `tests/data/items_law.tsv`:
//!
//! 1. An item is a row, and both of its amounts are one `items::Stock` band: `Stock::full` is
//!    the slot's "no room" and the stack's "no room", and breaking next is exactly the wear
//!    band being full one point later (`elytra::next_damage_will_break`).
//! 2. `Tool.getMiningSpeed` and `Tool.isCorrectForDrops` are two independent first-match scans
//!    over ONE row set, so a row may answer one column and be skipped by the other. The cases
//!    below name which row index won each column, so the independence is asserted, not assumed.

use law::elytra::next_damage_will_break;
use law::items::{self, Stock};
use law::items_law::{self, UseOnCell};
use law::mining::{self, ToolRule};
use std::fs;

fn table() -> Vec<(&'static str, Vec<String>)> {
    let text = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/items_law.tsv"))
        .expect("tests/data/items_law.tsv");
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#') && !line.is_empty())
        .map(|line| {
            let mut fields = line.split('\t').map(str::to_string);
            let kind: &'static str = match fields.next().expect("section tag").as_str() {
                "item" => "item",
                "rule" => "rule",
                other => panic!("unknown item table section {other}"),
            };
            (kind, fields.collect())
        })
        .collect()
}

fn bits(hex: &str) -> u32 {
    u32::from_str_radix(hex, 16).expect("hex bits")
}

fn speed(field: &str) -> Option<f32> {
    if field == "-" { None } else { Some(f32::from_bits(bits(field))) }
}

fn flag(field: &str) -> Option<bool> {
    match field {
        "-" => None,
        "true" => Some(true),
        "false" => Some(false),
        other => panic!("flag {other}"),
    }
}

/// `items::Consumable` for the name the table uses, from the law's own constants.
fn consumable(name: &str) -> &'static items::Consumable {
    match name {
        "potion" => &items::POTION,
        "golden_carrot" => &items::GOLDEN_CARROT,
        "cooked_beef" => &items::COOKED_BEEF,
        "golden_apple" => &items::GOLDEN_APPLE,
        "enchanted_golden_apple" => &items::ENCHANTED_GOLDEN_APPLE,
        "dried_kelp" => &items::DRIED_KELP,
        "honey_bottle" => &items::HONEY_BOTTLE,
        other => panic!("no Consumable constant named {other}"),
    }
}

fn use_on_cell(field: &str) -> UseOnCell {
    match field {
        "place" => UseOnCell::Place,
        "fluid" => UseOnCell::Fluid,
        "nothing" => UseOnCell::Nothing,
        other => panic!("use_on_cell {other}"),
    }
}

/// Claim 1: every item row in the table agrees with the law, and both of its amounts are one
/// `Stock` band.
#[test]
fn item_rows_match_the_law_and_count_and_wear_are_one_band() {
    let mut rows = 0;
    for (kind, f) in table() {
        if kind != "item" { continue }
        let [name, stack, damage, consumable_name, ticks, nutrition, saturation, uses] = &f[..] else {
            panic!("item row {f:?} needs 8 fields")
        };
        let row = items_law::row(name).unwrap_or_else(|| panic!("{name} is not a stated row"));

        // The four questions, field by field.
        assert_eq!(row.max_stack_size, stack.parse::<i32>().expect("max stack"), "{name}");
        assert_eq!(row.max_damage, damage.parse::<i32>().expect("max damage"), "{name}");
        assert_eq!(row.use_on_cell, use_on_cell(uses), "{name}");
        assert_eq!(items_law::use_on_cell(name), row.use_on_cell, "{name}: derived use disagrees");
        match consumable_name.as_str() {
            "-" => {
                assert!(row.consumable.is_none(), "{name} states no Consumable");
                assert!(!row.edible(), "{name} is not edible");
            }
            named => {
                let want = consumable(named);
                let got = row.consumable.expect("stated Consumable");
                assert_eq!(got, *want, "{name}");
                assert_eq!(got.consume_ticks, ticks.parse::<i32>().expect("ticks"), "{name}");
                assert_eq!(got.nutrition, nutrition.parse::<i32>().expect("nutrition"), "{name}");
                assert_eq!(got.saturation.to_bits(), bits(saturation), "{name} saturation bits");
                assert_eq!(row.edible(), got.has_food, "{name} edible is has_food");
                // The consume duration is the clock the law already computes from seconds.
                assert_eq!(got.consume_ticks, items::consume_ticks(got.consume_ticks as f32 / 20.0), "{name}");
            }
        }

        // Count and wear are one type: the same `Stock`, the same `full` read.
        assert_eq!(row.count(0), Stock::new(0, 0, row.max_stack_size), "{name}");
        assert_eq!(row.wear(0), Stock::new(0, 0, row.max_damage), "{name}");
        assert!(row.count(0).empty(), "{name}: an empty slot is empty");
        assert!(row.count(row.max_stack_size).full(), "{name}: a slot at the top is full");
        assert!(!row.count(row.max_stack_size - 1).full(), "{name}: one below the top has room");
        assert_eq!(row.wears(), row.max_damage > 0, "{name}");
        assert_eq!(row.stackable(), row.max_stack_size > 1, "{name}");
        // A band's top is "no room". `hi == 0` is NOT a band of no size: every amount is `>= 0`,
        // so it reads full at once. That is why "whether it wears" is its own field and not the
        // band, and why `elytra::next_damage_will_break` takes `damageable` beside the same Stock.
        assert!(!row.wears() || row.wear(row.max_damage).full(), "{name}: worn out is full");
        assert!(!row.wears() || !row.wear(row.max_damage - 1).full(), "{name}: one point of room left");
        assert_eq!(row.wear(0).full(), !row.wears(), "{name}: an absent band reads full at zero");

        // Breaking next IS this band being full one point later — the durability read and the
        // slot read are the same predicate, which is why one `Stock` carries both. The band is
        // the guard for a stack that has none.
        for d in [0, 1, 2, row.max_damage.saturating_sub(2), row.max_damage.saturating_sub(1), row.max_damage] {
            assert_eq!(
                next_damage_will_break(row.wears(), row.wear(d)),
                row.wears() && row.wear(d + 1).full(),
                "{name} damage {d}: next-break is the count read one point on, in the band",
            );
        }
        assert!(rows < 64, "runaway table");
        rows += 1;
    }
    assert_eq!(rows, 9, "item rows read");
}

/// One tool case: its rows, the default, the expected result, and which row won each column.
struct Case {
    name: String,
    rows: Vec<ToolRule>,
    default: f32,
    expect_speed: f32,
    expect_correct: bool,
}

fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    for (kind, f) in table() {
        if kind != "rule" { continue }
        let [case, index, matches, speed_bits, correct, default, expect_speed, expect_correct] = &f[..] else {
            panic!("rule row {f:?} needs 8 fields")
        };
        let index: usize = index.parse().expect("row index");
        if index == 0 {
            cases.push(Case {
                name: case.clone(),
                rows: Vec::new(),
                default: f32::from_bits(bits(default)),
                expect_speed: f32::from_bits(bits(expect_speed)),
                expect_correct: expect_correct.parse().expect("expect correct"),
            });
        } else {
            // A row past the first continues the case whose rows it follows, in order.
            assert_eq!(*case, cases.last().expect("a case before its rows").name, "{case}: rows continue the open case");
            assert_eq!(index, cases.last().expect("case").rows.len(), "{case}: rows are contiguous");
        }
        let case_now = cases.last_mut().expect("case");
        // Every line repeats its case's default and expectation, so a stray line cannot pass.
        assert_eq!(case_now.name, *case);
        assert_eq!(case_now.default.to_bits(), bits(default), "{case}: one default per case");
        assert_eq!(case_now.expect_speed.to_bits(), bits(expect_speed), "{case}: one speed per case");
        assert_eq!(case_now.expect_correct, expect_correct.parse::<bool>().expect("expect"), "{case}");
        case_now.rows.push(ToolRule {
            matches: matches.parse().expect("matches"),
            speed: speed(speed_bits),
            correct_for_drops: flag(correct),
        });
    }
    cases
}

/// Claim 2: the scan is one table with two independent first matches.
#[test]
fn tool_rules_are_one_table_of_two_independent_first_matches() {
    let cases = cases();
    assert!(cases.len() >= 6, "cases read: {}", cases.len());
    let mut saw_split_columns = 0;
    for case in &cases {
        let (got_speed, got_correct) = mining::evaluate_tool_rules(&case.rows, case.default);
        assert_eq!(got_speed.to_bits(), case.expect_speed.to_bits(), "{} speed", case.name);
        assert_eq!(got_correct, case.expect_correct, "{} correct", case.name);

        // Which row won each column, derived from the same rows the scan read.
        let speed_row = case.rows.iter().position(|r| r.matches && r.speed.is_some());
        let correct_row = case.rows.iter().position(|r| r.matches && r.correct_for_drops.is_some());
        let speed_target = speed_row.map(|i| case.rows[i].speed.expect("speed")).unwrap_or(case.default);
        let correct_target = correct_row.and_then(|i| case.rows[i].correct_for_drops).unwrap_or(false);
        assert_eq!(got_speed.to_bits(), speed_target.to_bits(), "{} speed row", case.name);
        assert_eq!(got_correct, correct_target, "{} correct row", case.name);

        // The proof: the two columns may be answered by different rows of the one table, and the
        // `correct` answer is then not the one read off the row the speed came from.
        if speed_row != correct_row && speed_row.is_some() && correct_row.is_some() {
            saw_split_columns += 1;
            let from_speed_row = case.rows[speed_row.expect("speed row")].correct_for_drops.unwrap_or(false);
            assert_ne!(
                case.expect_correct, from_speed_row,
                "{}: `correct` is not read off the speed row",
                case.name,
            );
        }
    }
    assert!(saw_split_columns > 0, "no case splits the two columns across rows");

    // `mining::ToolRule` says `matches` is "block tag or id membership in the block table", and
    // the law holds no block-tag table: the scan is driven here by resolved bools, and no item
    // row carries a rule table because no tool item's `Tool` component is in the law. That is a
    // gap to name, not one to close with a wrapper that ignores its own row.
}

/// The three cell-use answers are derived, so they cost nothing to keep true.
#[test]
fn use_on_cell_is_derived_from_the_block_table_and_the_two_buckets() {
    assert_eq!(items_law::use_on_cell("minecraft:stone"), UseOnCell::Place);
    assert_eq!(items_law::use_on_cell("minecraft:oak_door"), UseOnCell::Place);
    assert_eq!(items_law::use_on_cell("minecraft:water_bucket"), UseOnCell::Fluid);
    assert_eq!(items_law::use_on_cell("minecraft:lava_bucket"), UseOnCell::Fluid);
    assert_eq!(items_law::use_on_cell("minecraft:ender_pearl"), UseOnCell::Nothing);
    assert_eq!(items_law::use_on_cell("minecraft:golden_carrot"), UseOnCell::Nothing);
    // A row never claims a use the derivation does not give.
    for (name, _) in [("minecraft:stone", 0), ("minecraft:water_bucket", 0), ("minecraft:potion", 0)] {
        assert_eq!(items_law::row(name).expect("row").use_on_cell, items_law::use_on_cell(name), "{name}");
    }
}

/// The row count of the table this file judges: deleting a row fails the build. N is the table as
/// it stands.
#[test]
fn table_row_counts() {
    assert_eq!(rows_of(&fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/items_law.tsv")).expect("items_law.tsv")), 22, "data/items_law.tsv");
}

/// Data rows: not blank, not a comment.
fn rows_of(text: &str) -> usize {
    text.lines().filter(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty()).count()
}

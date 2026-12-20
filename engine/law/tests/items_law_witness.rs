//! The item row, and the tool rule scan as one first-match table.
//!
//! Three claims are witnessed here, all from `tests/data/items_law.tsv`:
//!
//! 1. An item is a row, and both of its amounts are one `items::Stock` band: `Stock::full` is
//!    the slot's "no room" and the stack's "no room", and breaking next is exactly the wear
//!    band being full one point later (`elytra::next_damage_will_break`). The row's use — its hold,
//!    its cooldown, and what one use takes — is the other half, and a consumable's hold is the
//!    one read of its `consume_ticks` rather than a second clock beside it.
//! 2. `Tool.getMiningSpeed` and `Tool.isCorrectForDrops` are two independent first-match scans
//!    over ONE row set, so a row may answer one column and be skipped by the other. The cases
//!    below name which row index won each column, so the independence is asserted, not assumed.
//! 3. The two colour collections the table spells are one row each, and a remainder names a row:
//!    the sixteen dyes are one `DyeItem` row, the coloured bundles are the `bundle` row, and every
//!    `becomes` is an item this file states — a stack that turns into something the law does not
//!    know is a failure, not a remainder.
//!
//! The rest is the second half of a row — what a *use* does: the bow's gate and the two stacks a
//! release moves, the crossbow's volley, the ender eye's heading and its frame, the crystal's three
//! gates, the two bottle fills and the potion's mud, the rod's retract, the wind charge's cooldown,
//! the potion's remainder, and the lingering cloud. Eight of those rows have no table in `data/`:
//! the census (`tests/provenance.rs`) and the witness floor (`scripts/witnesses.floor`) both stand
//! outside this lane's paths, so the rows are written in this file with their provenance, as
//! `projectiles_witness.rs` does, and every row must carry one.
//!
//! The last five tests are the eleven classes that were a row with no law behind it — the leash, the
//! compass, the map, the brush, the bundle, the name tag, the pig's boost, the wax, the book, the
//! dye — and each one states its law's `Class.member@offsets` where the law has a number to defend.
#[path = "support/walk.rs"]
mod walk;


use law::basis::cell::{BlockId, StateId};
use law::elytra::next_damage_will_break;
use law::fishing::{self, Held};
use law::items::{self, Stock};
use law::items_law::{self, Cooldown, Hand, UseCost, UseOnCell};
use law::mining::{self, ToolRule};
use law::population::{self, Pull};
use law::projectiles as weapons;
use law::{Aabb, Vec3};
use std::fs;

fn table() -> Vec<(&'static str, Vec<String>)> {
    let text = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/items_law.tsv"))
        .expect("tests/data/items_law.tsv");
    walk::Table::kinds("data/items_law.tsv", &text)
        .into_iter()
        .map(|row| {
            let kind: &'static str = match row.kind() {
                "item" => "item",
                "rule" => "rule",
                other => panic!("{row}: unknown item table section {other}"),
            };
            (kind, row.fields()[1..].iter().map(|field| field.to_string()).collect())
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
        "wax" => UseOnCell::Wax,
        "eye" => UseOnCell::Eye,
        "nothing" => UseOnCell::Nothing,
        other => panic!("use_on_cell {other}"),
    }
}

/// The cooldown the row states, as the jar's two sources: `none`, the use's own length, or ticks.
fn cooldown(field: &str) -> Cooldown {
    match field {
        "none" => Cooldown::None,
        "use" => Cooldown::UseTicks,
        ticks => Cooldown::Ticks(ticks.parse().expect("cooldown ticks")),
    }
}

/// Claim 1: every item row in the table agrees with the law, both of its amounts are one `Stock`
/// band, and the use is the row's other half.
#[test]
fn item_rows_match_the_law_and_count_and_wear_are_one_band() {
    let mut rows = 0;
    for (kind, f) in table() {
        if kind != "item" { continue }
        let [
            name, stack, damage, consumable_name, ticks, nutrition, saturation, uses,
            hold, cooldown_name, cost_count, cost_wear, becomes,
        ] = &f[..] else {
            panic!("item row {f:?} needs 13 fields")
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

        // The hold. A consumable's clock is its `consume_ticks` and the row states no second one;
        // everything else is the row's own `getUseDuration`.
        let own_hold: i32 = hold.parse().expect("own hold");
        assert_eq!(row.own_hold_ticks, own_hold, "{name}");
        if row.consumable.is_some() {
            assert_eq!(own_hold, 0, "{name}: a consumable's clock is its consume_ticks, stated once");
            assert!(row.hold_ticks() > 0, "{name}: a consumable holds");
        } else {
            assert_eq!(row.hold_ticks(), own_hold, "{name} hold");
        }

        // The cooldown, in the jar's two sources: the hold's own length, or a component's ticks.
        assert_eq!(row.cooldown, cooldown(cooldown_name), "{name}");
        let want_cooldown = match cooldown_name.as_str() {
            "none" => 0,
            "use" => own_hold,
            ticks => ticks.parse::<i32>().expect("cooldown ticks"),
        };
        assert_eq!(row.cooldown_ticks(), want_cooldown, "{name} cooldown ticks");

        // What one use takes. A use takes one at most, a cell write always takes it, a drink takes
        // it, and wear only exists in a band that wears.
        let count: i32 = cost_count.parse().expect("cost count");
        let wear: i32 = cost_wear.parse().expect("cost wear");
        assert_eq!(row.use_cost.count, count, "{name}");
        assert_eq!(row.use_cost.wear, wear, "{name}");
        match becomes.as_str() {
            "-" => assert_eq!(row.use_cost.becomes, None, "{name}: no remainder"),
            other => assert_eq!(row.use_cost.becomes, Some(other), "{name}: remainder"),
        }
        assert!(matches!(count, 0 | 1), "{name}: a use takes one at most, not {count}");
        assert!(row.use_cost.wear <= row.max_damage, "{name}: a use never wears past its band");
        assert!(row.use_cost.wear == 0 || row.wears(), "{name}: an item that takes wear wears");
        if row.use_on_cell != UseOnCell::Nothing {
            assert_eq!(count, 1, "{name}: a cell write takes one of the stack");
        }
        if row.consumable.is_some() {
            assert_eq!(count, 1, "{name}: a drink takes one of the stack");
        }
        // A stack that turns into another item names one, and this file states every one of them.
        if let Some(other) = row.use_cost.becomes {
            assert!(items_law::row(other).is_some(), "{name}: {other} is not a stated row");
            assert!(other != name, "{name}: a remainder is a different item");
        }

        assert!(rows < 64, "runaway table");
        rows += 1;
    }
    assert_eq!(rows, 46, "item rows read");
}

/// Claim 3, the collections: 26.2 registers one `DyeItem` per colour and no plain `minecraft:dye`,
/// so a dye's colour is its id's argument and the sixteen ids are one row. The bundle has a plain
/// id beside its colours, so the table spells that one id of the family.
#[test]
fn the_colour_collections_are_one_row_each() {
    // `DyeColor.<clinit>`'s order, which is the order the registries are built in.
    let colours = [
        "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
        "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
    ];
    assert_eq!(colours.len(), 16, "DyeColor's sixteen");
    let dye = items_law::row("minecraft:white_dye").expect("a dye row");
    for colour in colours {
        assert_eq!(items_law::row(&format!("minecraft:{colour}_dye")), Some(dye), "{colour} dye");
    }
    // The families are one row each and not one row between them: a dye is not a bundle, and what
    // each one's use is says so.
    let bundle = items_law::row("minecraft:bundle").expect("the bundle row");
    assert_ne!(dye, bundle, "a dye and a bundle are two rows");
    assert_eq!((dye.use_cost.count, dye.hold_ticks()), (1, 0), "a dye's use");
    assert_eq!((bundle.hold_ticks(), bundle.use_cost.count), (200, 0), "a bundle's use");
    // The table spells the sixteen dyes and the plain bundle, and no other collection row.
    let (dyes, bundles) = table().iter().filter(|(kind, _)| *kind == "item").fold(
        (0, 0),
        |(dyes, bundles), (_, f)| {
            let name = f[0].as_str();
            let bundle = name == "minecraft:bundle" || name.ends_with("_bundle");
            (dyes + i32::from(name.ends_with("_dye")), bundles + i32::from(bundle))
        },
    );
    assert_eq!((dyes, bundles), (16, 1), "the collection rows the table spells");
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

/// The five cell-use answers are derived, so they cost nothing to keep true.
#[test]
fn use_on_cell_is_derived_from_the_block_table_the_buckets_and_the_two_writers() {
    assert_eq!(items_law::use_on_cell("minecraft:stone"), UseOnCell::Place);
    assert_eq!(items_law::use_on_cell("minecraft:oak_door"), UseOnCell::Place);
    assert_eq!(items_law::use_on_cell("minecraft:bucket"), UseOnCell::Fluid);
    assert_eq!(items_law::use_on_cell("minecraft:water_bucket"), UseOnCell::Fluid);
    assert_eq!(items_law::use_on_cell("minecraft:lava_bucket"), UseOnCell::Fluid);
    assert_eq!(items_law::use_on_cell("minecraft:honeycomb"), UseOnCell::Wax);
    assert_eq!(items_law::use_on_cell("minecraft:ender_eye"), UseOnCell::Eye);
    assert_eq!(items_law::use_on_cell("minecraft:ender_pearl"), UseOnCell::Nothing);
    assert_eq!(items_law::use_on_cell("minecraft:golden_carrot"), UseOnCell::Nothing);
    // The wax answer's set is the block table's `waxed_` twins: the waxable block parses, its
    // twin parses, and an invented twin does not — so `Wax` is a state→state rule over real ids
    // and not a name this file made up.
    assert!(StateId::parse("minecraft:copper_block", |_| None).is_ok(), "a waxable block");
    assert!(StateId::parse("minecraft:waxed_copper_block", |_| None).is_ok(), "its waxed twin");
    assert!(StateId::parse("minecraft:waxed_stone", |_| None).is_err(), "no invented twin");
    // The frame the eye fills is a block of the table, so the write lands on a cell the law has.
    assert!(StateId::parse("minecraft:end_portal_frame", |_| None).is_ok(), "the frame");
    // A row never claims a use the derivation does not give.
    for name in [
        "minecraft:stone", "minecraft:bucket", "minecraft:water_bucket", "minecraft:potion",
        "minecraft:honeycomb", "minecraft:ender_eye", "minecraft:goat_horn", "minecraft:white_dye",
    ] {
        assert_eq!(items_law::row(name).expect("row").use_on_cell, items_law::use_on_cell(name), "{name}");
    }
}

/// The row count of the table this file judges: deleting a row fails the build. N is the table as
/// it stands.
#[test]
fn table_row_counts() {
    assert_eq!(walk::Table::kinds("data/items_law.tsv", &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/items_law.tsv")).expect("items_law.tsv")).len(), 59, "data/items_law.tsv");
}

// ============================================================================
// The use: the eight rows the registry adds, and the laws behind them
// ============================================================================

/// The rows this lane adds beyond the data table, each with the member its two numbers were read
/// from. `tests/data/items_law.tsv` cannot grow without the census and the witness floor, so this is
/// the row set the registry is held against: `items_law::names()` must be exactly the table's item
/// rows plus these. The rod the retract ladder wears is not here — it is one of the table's own rows
/// and its `64` is the table's.
const USE_ROWS: &[(&str, i32, i32, &str)] = &[
    ("minecraft:bow", 1, 384, "jar:Items.<clinit>@9624-9631"),
    ("minecraft:crossbow", 1, 465, "jar:Items.<clinit>@18102-18122"),
    ("minecraft:egg", 16, 0, "jar:Items.<clinit>@12854-12865"),
    ("minecraft:snowball", 16, 0, "jar:Items.<clinit>@12436"),
    ("minecraft:experience_bottle", 64, 0, "jar:Items.<clinit>@15003-15023"),
    ("minecraft:splash_potion", 1, 0, "jar:Items.<clinit>@16448-16458"),
    ("minecraft:lingering_potion", 1, 0, "jar:Items.<clinit>@16538-16559"),
    ("minecraft:wind_charge", 64, 0, "jar:Items.<clinit>@15061-15064"),
];

/// The eight rows are rows, and the registry states nothing the table and this list do not.
#[test]
fn the_use_family_rows_are_rows_and_the_registry_states_none_else() {
    let mut unstated: Vec<&str> = items_law::names().collect();
    let in_table = table().into_iter().filter(|(kind, _)| *kind == "item").count();
    assert_eq!(
        unstated.len(),
        USE_ROWS.len() + in_table,
        "the registry states the table's {in_table} rows and these {}",
        USE_ROWS.len()
    );
    for (name, stack, damage, prov) in USE_ROWS {
        assert!(prov.starts_with("jar:"), "{name} has no provenance: {prov}");
        let row = items_law::row(name).unwrap_or_else(|| panic!("{name} is not a stated row"));
        assert_eq!(row.max_stack_size, *stack, "{name} stack");
        assert_eq!(row.max_damage, *damage, "{name} damage");
        assert_eq!(row.consumable, None, "{name} carries no Consumable");
        // The four questions, answered through the one band the first claim builds.
        assert_eq!(row.count(0), Stock::new(0, 0, *stack), "{name}");
        assert_eq!(row.wear(0), Stock::new(0, 0, *damage), "{name}");
        assert_eq!(row.wears(), *damage > 0, "{name}");
        assert_eq!(row.stackable(), *stack > 1, "{name}");
        // `ItemStack.isStackable`: a row with a wear band is one a slot, whatever it states.
        assert!(!row.wears() || *stack == 1, "{name}: a wear band is one a slot");
        assert_eq!(row.use_on_cell, items_law::use_on_cell(name), "{name}: derived use disagrees");
        assert_eq!(row.use_on_cell, UseOnCell::Nothing, "{name} acts on no cell");
        unstated.retain(|known| *known != *name);
    }
    // What is left after the eight must be exactly the table's item rows, in order.
    let from_table: Vec<String> = table()
        .into_iter()
        .filter(|(kind, _)| *kind == "item")
        .map(|(_, f)| f[0].clone())
        .collect();
    assert_eq!(unstated, from_table, "the registry is the table's rows plus the eight above");

    // The use's three answers on the new rows: the two weapons hold the draw open and spend a point
    // of wear, the six throwables hold nothing and spend one of the stack, and the charge is the
    // only one of them with a cooldown.
    for weapon in ["minecraft:bow", "minecraft:crossbow"] {
        let row = items_law::row(weapon).expect("a weapon row");
        assert_eq!(row.hold_ticks(), items_law::HELD_USE_TICKS, "{weapon} window");
        assert_eq!((row.use_cost.count, row.use_cost.wear), (0, 1), "{weapon} costs a point, not an item");
        assert_eq!(row.cooldown, Cooldown::None, "{weapon} adds no cooldown");
    }
    let spends_one = UseCost { count: 1, wear: 0, becomes: None };
    for throwable in [
        "minecraft:egg",
        "minecraft:snowball",
        "minecraft:experience_bottle",
        "minecraft:splash_potion",
        "minecraft:lingering_potion",
        "minecraft:wind_charge",
    ] {
        let row = items_law::row(throwable).expect("a throwable row");
        assert_eq!(row.hold_ticks(), 0, "{throwable} holds nothing");
        assert_eq!(row.use_cost, spends_one, "{throwable} spends one of the stack");
    }
    assert_eq!(
        items_law::row("minecraft:wind_charge").expect("the charge row").cooldown_ticks(),
        items_law::WIND_CHARGE_COOLDOWN_TICKS,
        "the charge's ten ticks are its row's cooldown"
    );
}

/// `BowItem.getPowerForTime` and `releaseUsing`: the gate, the curve, the crit, and the two stacks.
#[test]
fn a_bow_release_is_a_gate_a_curve_and_two_stacks() {
    // The gate is a power of 0.1: two ticks is 0.07 and three is 0.1075. A hand-checked pair.
    assert!(items_law::bow_shot(2, true, false, true, false).is_none(), "two ticks is under the threshold");
    let three = items_law::bow_shot(3, true, false, true, false).expect("three ticks releases");
    assert!((three.power - 0.1075).abs() < 1e-7, "{}", three.power);
    assert!((three.speed - 0.3225).abs() < 1e-7, "{}", three.speed);
    assert!(!three.crit);

    // The curve as `releaseUsing` composes it, for every draw a player can make.
    for draw in 0..64 {
        let f = draw as f32 / 20.0;
        let want = ((f * f + 2.0 * f) / 3.0).min(1.0);
        match items_law::bow_shot(draw, true, false, true, false) {
            Some(shot) => {
                assert_eq!(shot.power.to_bits(), want.to_bits(), "draw {draw} power");
                assert_eq!(shot.speed.to_bits(), (want * 3.0).to_bits(), "draw {draw} speed is three times the power");
                assert_eq!(shot.crit, want == 1.0, "draw {draw} crit is a full draw");
                assert_eq!((shot.ammo, shot.wear), (1, 1), "draw {draw} costs one arrow and one point");
            }
            None => assert!((want as f64) < weapons::BOW_MIN_RELEASE_POWER, "draw {draw} refused at power {want}"),
        }
    }

    let full = items_law::bow_shot(20, true, false, true, false).expect("a full draw");
    assert_eq!((full.power, full.speed, full.crit), (1.0, 3.0, true), "twenty ticks is the full draw");
    assert_eq!(items_law::HELD_USE_TICKS, weapons::BOW_USE_DURATION, "the bow holds the draw open");

    // The refusals that are not the threshold.
    assert!(items_law::bow_shot(20, false, false, true, false).is_none(), "no arrow, no release");
    assert!(items_law::bow_shot(20, true, true, true, false).is_some(), "an infinite quiver still shoots");

    // The stacks: `useAmmo` takes nothing off the server's `copyWithCount(1)`, a reader with
    // infinite materials, a client-side call, or an `infinity` bow — and the bow wears regardless.
    for (infinite, server, quiver) in [(true, true, false), (false, false, false), (false, true, true)] {
        let shot = items_law::bow_shot(20, true, infinite, server, quiver).expect("releases");
        assert_eq!(shot.ammo, 0, "infinite {infinite}, server {server}, quiver {quiver}");
        assert_eq!(shot.wear, 1, "the bow wears even when nothing is taken from the quiver");
    }
    // Exactly one arrow on a survival server with a real quiver, and the band is the row's own.
    let row = items_law::row("minecraft:bow").expect("the bow row");
    assert_eq!(items_law::bow_shot(20, true, false, true, false).expect("releases").ammo, 1);
    // The row is the release's other half: the window it holds open, and the point it wears.
    assert_eq!(row.hold_ticks(), items_law::HELD_USE_TICKS, "the bow's window is its row's");
    assert_eq!((row.use_cost.count, row.use_cost.wear), (0, 1), "a release takes no arrow from the bow");
    assert!(!next_damage_will_break(row.wears(), row.wear(382)), "382 has two points of room");
    assert!(next_damage_will_break(row.wears(), row.wear(383)), "one point left: the next shot breaks it");
    assert!(next_damage_will_break(row.wears(), row.wear(384)), "384 breaks the bow");
}

/// `CrossbowItem.performShooting`: one ammo, one point, a three-way fan, and three points for a rocket.
#[test]
fn a_crossbow_volley_is_one_ammo_one_point_and_a_fan() {
    let one = items_law::crossbow_volley(false, false, false, true);
    assert_eq!((one.count, one.ammo, one.wear), (1, 1, 1), "one arrow costs one arrow and one point");
    assert_eq!(one.power, weapons::CROSSBOW_ARROW_POWER);
    assert_eq!(one.fan, [0.0, 0.0, 0.0], "one projectile has no fan");

    let three = items_law::crossbow_volley(false, true, false, true);
    assert_eq!((three.count, three.ammo, three.wear), (3, 1, 1), "the two extra arrows are intangible");
    assert_eq!(three.fan, [0.0, -10.0, 10.0], "Multishot's fan, in spawn order");

    let rocket = items_law::crossbow_volley(true, false, false, true);
    assert_eq!((rocket.power, rocket.ammo, rocket.wear), (1.6, 1, 3), "a rocket flies at 1.6 and wears three");

    // The charge the volley waits for: 25 ticks plain, 10 at Quick Charge III.
    assert_eq!((weapons::crossbow_charge_duration(0), weapons::crossbow_charge_duration(3)), (25, 10));
    assert_eq!(items_law::HELD_USE_TICKS, weapons::CROSSBOW_USE_DURATION, "the crossbow holds the draw open");
    let row = items_law::row("minecraft:crossbow").expect("the crossbow row");
    assert_eq!(row.hold_ticks(), items_law::HELD_USE_TICKS, "the crossbow's window is its row's");
    assert_eq!((row.use_cost.count, row.use_cost.wear), (0, 1), "a volley takes no arrow from the crossbow");
    assert!(next_damage_will_break(row.wears(), row.wear(465)), "465 breaks the crossbow");
}

/// `EnderEyeItem` and `EyeOfEnder`: the frame, the portal's nine cells, and the flight.
#[test]
fn the_ender_eye_fills_its_frame_and_finds_the_stronghold() {
    // Nine cells: `frontTopLeft.offset(-3, 0, -3)`, then `offset(i, 0, j)` for i then j.
    let cells = items_law::portal_cells([10, 64, -4]);
    assert_eq!(cells[0], [7, 64, -7], "the corner");
    assert_eq!(cells[1], [8, 64, -7], "i advances first");
    assert_eq!(cells[2], [9, 64, -7]);
    assert_eq!(cells[3], [7, 64, -6], "then j");
    assert_eq!(cells[8], [9, 64, -5]);
    assert_eq!(cells.iter().filter(|c| c[1] == 64).count(), 9, "the ring is flat");

    // The frame takes one eye, and the state says so afterwards.
    assert!(items_law::frame_takes_eye(false));
    assert!(!items_law::frame_takes_eye(true), "a frame with its eye answers PASS");
    let frame = BlockId::of("end_portal_frame").default_state();
    assert_eq!(items_law::eye_in_frame(frame).get("eye"), Some("true"));

    // Four eyes in five survive; the fifth bursts.
    assert!(!items_law::eye_survives(0));
    assert!((1..5).all(items_law::eye_survives));
    // Eighty ticks, and the eighty-first ends the flight.
    assert!(!items_law::eye_ends(80));
    assert!(items_law::eye_ends(81));

    // One predicate, two readers: the item's two answers are the entity's own, re-exported, so no roll
    // and no life can mean one thing to the item and another to the flight.
    for roll in 0..8 { assert_eq!(items_law::eye_survives(roll), law::world_entities::eye_survives_roll(roll)); }
    for life in 0..120 { assert_eq!(items_law::eye_ends(life), law::world_entities::eye_ends(life), "life {life}"); }

    // The heading: inside twelve blocks the target is the structure, beyond it a twelve-block one.
    let from = Vec3::new(0.0, 64.0, 0.0);
    let near = Vec3::new(5.0, 70.0, 0.0);
    assert_eq!(items_law::eye_target(from, near), near, "inside the range the target is the structure");
    let edge = Vec3::new(12.0, 64.0, 0.0);
    assert_eq!(items_law::eye_target(from, edge), edge, "exactly twelve is inside");
    let far = items_law::eye_target(from, Vec3::new(24.0, 70.0, 0.0));
    assert_eq!((far.x, far.y, far.z), (12.0, 72.0, 0.0), "twelve blocks of heading and eight above");
    let back = items_law::eye_target(from, Vec3::new(-24.0, 64.0, 0.0));
    assert_eq!((back.x, back.y, back.z), (-12.0, 72.0, 0.0), "the heading keeps its sign, and the rise is the throw's");

    // The heading is the entity's own: `EyeOfEnder::signal_to` is the one copy, and the step past it
    // is `world_entities::eye_delta`, whose four cases `world_entities_witness.rs` holds.
    assert_eq!(items_law::eye_target(from, near), law::world_entities::EyeOfEnder::signal_to(from, near, false).target);

    // One draw on the level's random, between `0.33` and `0.5`.
    assert_eq!(items_law::eye_sound_pitch(0.0), 0.33f32);
    assert_eq!(items_law::eye_sound_pitch(1.0), 0.5f32);
}

/// `EndCrystalItem`: obsidian or bedrock, an empty cell above, and a box with no body in it.
#[test]
fn a_crystal_stands_on_obsidian_or_bedrock_only() {
    assert!(items_law::crystal_base_ok("minecraft:obsidian"));
    assert!(items_law::crystal_base_ok("minecraft:bedrock"));
    for block in ["minecraft:stone", "minecraft:crying_obsidian", "minecraft:dirt", "minecraft:air"] {
        assert!(!items_law::crystal_base_ok(block), "{block} is not a base");
    }
    assert!(items_law::crystal_places(true, true, true));
    assert!(!items_law::crystal_places(false, true, true), "the base gate");
    assert!(!items_law::crystal_places(true, false, true), "the cell above");
    assert!(!items_law::crystal_places(true, true, false), "the box");

    assert_eq!(items_law::crystal_box([10, 64, -4]), Aabb::new(10.0, 64.0, -4.0, 11.0, 66.0, -3.0));
    assert_eq!(items_law::crystal_spawn([10, 64, -4]), Vec3::new(10.5, 64.0, -3.5));
    // The crystal the box holds, so the emptiness test is not asking about the wrong body: two
    // blocks tall, one wide, centred on the cell's middle.
    let bounds = items_law::crystal_box([10, 64, -4]);
    assert!(bounds.contains(items_law::crystal_spawn([10, 64, -4])));
}

/// `BottleItem`, `PotionItem`: the two fills, the mud, and the remainder the drink leaves.
#[test]
fn a_bottle_takes_breath_or_water_and_a_potion_leaves_a_bottle() {
    assert_eq!(items_law::breath_from(true, true, 3.0), Some((items_law::DRAGON_BREATH, 2.5)));
    assert_eq!(items_law::breath_from(true, true, 0.5), Some((items_law::DRAGON_BREATH, 0.0)), "the second bottle empties it");
    assert_eq!(items_law::breath_from(false, true, 3.0), None, "only a dragon's cloud gives breath");
    assert_eq!(items_law::breath_from(true, false, 3.0), None, "a dead cloud gives none");

    assert_eq!(items_law::water_fill(true, true, true), Some(items_law::POTION_OF_WATER));
    assert_eq!(items_law::water_fill(false, true, true), None, "the fill needs a block");
    assert_eq!(items_law::water_fill(true, false, true), None, "and `mayInteract`");
    assert_eq!(items_law::water_fill(true, true, false), None, "and water");
    // The fill is a row the registry states, so a witness can follow the bottle into a potion.
    assert_eq!(items_law::row(items_law::POTION_OF_WATER).expect("the potion row").max_stack_size, 1);

    assert!(items_law::potion_makes_mud(false, true, true));
    assert!(!items_law::potion_makes_mud(true, true, true), "mud is never made underfoot");
    assert!(!items_law::potion_makes_mud(false, false, true), "the block must convert");
    assert!(!items_law::potion_makes_mud(false, true, false), "and the potion must be water");

    // The drink: a potion of one becomes a glass bottle, and a creative reader keeps the potion.
    let remainder = Some(items_law::POTION_REMAINDER);
    assert_eq!(items_law::after_use(1, 1, remainder, false), Hand::Replaced);
    assert_eq!(items_law::POTION_REMAINDER, items_law::Remainder { item: items_law::GLASS_BOTTLE, count: 1 });
    assert_eq!(items_law::after_use(1, 1, remainder, true), Hand::Untouched, "infinite materials keep the potion");
    assert_eq!(items_law::after_use(2, 1, remainder, false), Hand::Shrinks { remaining: 1 }, "a stack of two shrinks");
    assert_eq!(items_law::after_use(2, 1, None, false), Hand::Shrinks { remaining: 1 }, "no remainder, still shrinks");
    // The remainder is the potion row's own `becomes`, so the glass bottle is named once and both
    // readings of it are held together here.
    let potion = items_law::row("minecraft:potion").expect("the potion row");
    assert_eq!(potion.use_cost.becomes, Some(items_law::GLASS_BOTTLE), "the drink leaves its bottle");
    assert_eq!(items_law::row(items_law::GLASS_BOTTLE).expect("the bottle row").max_stack_size, 64);
}

/// `FishingRodItem.retrieve`, the wind charge's cooldown, and the lingering potion's cloud.
#[test]
fn the_rod_pays_for_what_it_retracts_and_the_charge_waits_ten_ticks() {
    assert!(items_law::rod_retracts(true), "a hook out means the press retracts");
    assert!(!items_law::rod_retracts(false), "and a bare rod casts");

    // `retrieve`, read through the one copy, `fishing::reel_wear`: the jar checks `onGround()` LAST
    // (`FishingHook.retrieve @430-438`) and overwrites the wear with 2, so the ground outranks a
    // bite — the old first-match ladder here had it backwards, and the jar proves that assertion
    // wrong. The stopped hook's 0 is `use_fishing_rod`'s gate, witnessed in `fishing_witness.rs`.
    assert_eq!(fishing::reel_wear(Held::Item, false, false), 3, "a hooked item");
    assert_eq!(fishing::reel_wear(Held::Body, false, false), 5, "any other hooked body");
    assert_eq!(fishing::reel_wear(Held::Nothing, true, true), 2, "the ground outranks a bite");
    assert_eq!(fishing::reel_wear(Held::Nothing, false, true), 2, "a hook on the ground");
    assert_eq!(fishing::reel_wear(Held::Nothing, false, false), 0, "an empty retract");
    // The rod's band, read through the one `Stock`: 64 retracts of a hooked body break it.
    let rod = items_law::row("minecraft:fishing_rod").expect("the rod row");
    assert_eq!(rod.max_damage, items_law::FISHING_ROD_MAX_DAMAGE, "the band is the const the row names");
    assert!(!next_damage_will_break(rod.wears(), rod.wear(62)), "62 has two points of room");
    assert!(next_damage_will_break(rod.wears(), rod.wear(63)), "one point left: the next retract breaks it");
    assert!(next_damage_will_break(rod.wears(), rod.wear(64)), "64 breaks the rod");

    // The wind charge's cooldown: ten ticks, and the gate is the one `ServerPlayerGameMode` reads.
    assert_eq!(items_law::WIND_CHARGE_COOLDOWN_TICKS, 10);
    assert_eq!(items_law::WIND_CHARGE_COOLDOWN_SECONDS, weapons::WIND_CHARGE.cooldown_seconds, "the seconds are the throwable row's");
    assert_eq!(items_law::WIND_CHARGE_COOLDOWN_TICKS, weapons::use_cooldown_ticks(items_law::WIND_CHARGE_COOLDOWN_SECONDS));
    assert!(law::pearl::is_on_cooldown(Some(10), 9), "the ninth tick still refuses");
    assert!(!law::pearl::is_on_cooldown(Some(10), 10), "the tenth does not");
    assert_eq!(items_law::WIND_CHARGE_SPREAD_DRAWS, 0, "the overridden `shoot` takes no spread draw");

    // The lingering cloud is `world_entities::Cloud`: the potion's row states its five numbers, and
    // `radiusPerTick` is the `-getRadius() / getDuration()` the throw computes.
    let cloud = items_law::LINGERING_CLOUD;
    assert_eq!((cloud.radius, cloud.radius_on_use, cloud.duration, cloud.wait_time), (3.0, -0.5, 600, 10));
    assert!((cloud.radius_per_tick + 0.005).abs() < 1e-9, "{}", cloud.radius_per_tick);
    assert_eq!(law::world_entities::CLOUD_FLOOR, 0.5, "the floor it discards under");
    // The cloud's scale, and the duration a splash would have given: `max(floor(d * s), 1)`.
    assert_eq!(law::world_entities::scaled_duration(3600, items_law::LINGERING_DURATION_SCALE), 900);
    assert_eq!(law::world_entities::scaled_duration(3600, 1.0), 3600, "the splash scales at one");
    assert_eq!(law::world_entities::scaled_duration(1, items_law::LINGERING_DURATION_SCALE), 1, "never below one tick");
    // One row, two spawners: the potion's cloud is `Cloud::shrinking`'s, as the creeper's is, so the two
    // agree in everything both spawners set and differ only in the radius and the duration they pass.
    let creeper = law::world_entities::creeper_cloud();
    assert_eq!((creeper.wait_time, creeper.radius_on_use, creeper.duration_on_use, creeper.reapplication_delay),
               (cloud.wait_time, cloud.radius_on_use, cloud.duration_on_use, cloud.reapplication_delay),
               "the two spawners set the same four");
    assert!((creeper.radius_per_tick * 300.0 + creeper.radius).abs() < 1e-6, "-(radius / duration)");
    assert!((cloud.radius_per_tick * 600.0 + cloud.radius).abs() < 1e-6, "-(radius / duration)");
}

// ============================================================================
// The eleven classes that were one row and no law
// ============================================================================

/// `Leashable.tickLeash@142-252`, `canHaveALeashAttachedTo@0-32` and `LeadItem.bindPlayerMobs@0-155`:
/// the three distances, and the knot that outlives the click only if it tied something.
#[test]
fn a_lead_binds_a_fence_knot_and_three_distances_decide_the_pull() {
    // Past twelve the lead breaks; twelve itself is still the elastic branch; the elastic branch
    // subtracts BOTH bodies' widths (`@205-216`: the holder's then the leashed body's), each a
    // `float` widened by `f2d` with the subtraction in double — read through the one copy,
    // `population::pull`. The old `items_law::leash_pull` took `f64` widths and answered `Close` at
    // 4.8; the jar proves that wrong: 0.6f widens to 0.6000000238418579, so the slack is
    // 4.7999999523162842 and 4.8 is already past it.
    assert_eq!(population::pull(12.0, 0.6, 0.6), Pull::Elastic, "twelve does not snap");
    assert_eq!(population::pull(12.0001, 0.6, 0.6), Pull::Snap);
    assert_eq!(population::pull(4.8, 0.6, 0.6), Pull::Elastic, "0.6f widens past 0.6: the slack is under 4.8");
    assert_eq!(population::pull(4.81, 0.6, 0.6), Pull::Elastic);
    assert_eq!(population::pull(5.1, 1.0, 0.0), Pull::Elastic, "the holder's width alone");
    assert_eq!(population::pull(5.1, 0.0, 1.0), Pull::Elastic, "and the leashed body's alone");
    assert_eq!(population::pull(5.1, 1.0, 1.0), Pull::Elastic);
    assert_eq!(population::pull(4.5, 1.0, 0.0), Pull::Close, "six less one width is five");
    assert_eq!(population::pull(4.5, 1.0, 1.0), Pull::Elastic, "six less both is four");
    assert_eq!(population::pull(0.0, 0.0, 0.0), Pull::Close);
    assert_eq!(items_law::LEASH_AREA, 32.0, "`leashableInArea`'s 32³ box");

    // `canHaveALeashAttachedTo`: `leashDistanceTo(e) <= 12 && canBeLeashed()`, the knot being no body.
    assert!(items_law::can_have_leash_attached(0.0, true));
    assert!(items_law::can_have_leash_attached(12.0, true), "twelve is within reach");
    assert!(!items_law::can_have_leash_attached(12.5, true), "past it is not");
    assert!(!items_law::can_have_leash_attached(1.0, false), "a body that may not be leashed never is");
    // One rule, two readers: the fence's click asks the spring's `can_attach_to`, whose `e == this` term a
    // knot — a cell, never a body — always answers false. The two thresholds are that module's constants.
    for distance in [0.0, 1.0, 11.9, 12.0, 12.1, 40.0] {
        for may in [false, true] {
            assert_eq!(items_law::can_have_leash_attached(distance, may),
                       law::population::can_attach_to(false, distance, may), "distance {distance}, may {may}");
        }
    }
    assert_eq!(items_law::LEASH_SNAP_DISTANCE, law::population::LEASH_TOO_FAR_DIST);
    assert_eq!(items_law::LEASH_ELASTIC_DISTANCE, law::population::LEASH_ELASTIC_DIST);

    // The bind: an empty list discards the knot it created and answers `PASS`.
    assert_eq!(items_law::lead_bind(&[], false), items_law::LeadBind { tied: 0, knot_kept: false });
    let one = items_law::lead_bind(&[(4.0, true), (20.0, true), (1.0, false)], false);
    assert_eq!(one, items_law::LeadBind { tied: 1, knot_kept: true }, "one tie keeps the knot it made");
    assert_eq!(items_law::lead_bind(&[(4.0, false)], true), items_law::LeadBind { tied: 0, knot_kept: true }, "an existing knot stays");
    assert_eq!(items_law::lead_bind(&[(13.0, true)], false).tied, 0, "out of reach ties nothing");

    // The row: a lead's use takes none of the stack — it ties bodies, not items.
    let row = items_law::row("minecraft:lead").expect("the lead row");
    assert_eq!((row.use_cost.count, row.use_cost.wear), (0, 0));
}

/// `CompassItem.useOn@0-175` and `LodestoneTracker.tick@0-89`: a lock, and a target that stops being
/// there without a draw anywhere.
#[test]
fn a_compass_locks_to_a_lodestone_and_forgets_one_that_is_gone() {
    let locked = items_law::LodestoneTracker { target: Some(("minecraft:overworld", [10, 64, -4])), tracked: true };
    assert_eq!(locked.tick("minecraft:overworld", true, true), locked, "a lodestone still there stands");
    let lost = locked.tick("minecraft:overworld", true, false);
    assert_eq!(lost, items_law::LodestoneTracker { target: None, tracked: true }, "the target is cleared, tracking stays");
    assert_eq!(lost.target, None);
    assert!(lost.tracked);
    assert_eq!(locked.tick("minecraft:overworld", false, true).target, None, "a cell outside the world is no target");
    assert_eq!(locked.tick("minecraft:the_nether", true, true), locked, "another dimension stands");
    let untracked = items_law::LodestoneTracker { target: Some(("minecraft:overworld", [0, 0, 0])), tracked: false };
    assert_eq!(untracked.tick("minecraft:the_nether", false, false), untracked, "an untracked tracker is never touched");
    let empty = items_law::LodestoneTracker { target: None, tracked: true };
    assert_eq!(empty.tick("minecraft:overworld", false, false), empty, "no target, nothing to forget");

    // The click: one compass in hand is set in place, a stack is transmuted and takes one.
    assert_eq!(items_law::lodestone_click(false, 1), items_law::LodestoneClick::InPlace);
    assert_eq!(items_law::lodestone_click(true, 64), items_law::LodestoneClick::InPlace, "infinite materials set in place");
    assert_eq!(items_law::lodestone_click(false, 2), items_law::LodestoneClick::Transmute);
    assert!(StateId::parse(items_law::LODESTONE_BLOCK, |_| None).is_ok(), "the block the gate reads");
    // The row is the `InPlace` branch: nothing leaves the stack on a single compass.
    let row = items_law::row("minecraft:compass").expect("the compass row");
    assert_eq!((row.use_cost.count, row.use_cost.becomes), (0, None), "a compass is not spent by its lock");
}

/// `MapItemSavedData.createFresh@0-88`, `calculateRotation@0-83`, `clampMapCoordinate@0-35`,
/// `isInsideMap@0-40` and `MapItem.update@755-898`: one square per scale, and its shade.
#[test]
fn a_map_is_a_square_per_scale_and_its_shade_is_the_slope() {
    assert_eq!((items_law::MAP_SIDE, items_law::map_side(0)), (128, 128));
    assert_eq!(items_law::map_side(items_law::MAP_SCALE_MAX), 2048, "128 << 4");
    assert_eq!((items_law::map_zoomed(0), items_law::map_zoomed(3), items_law::map_zoomed(4)), (1, 4, 4), "clamped at four");

    // The centre is the square's middle, `j * i + i / 2 - 64`, not the point the map was made at.
    assert_eq!(items_law::map_centre(0.0, 0.0, 0), (0, 0));
    assert_eq!(items_law::map_centre(100.0, -100.0, 0), (128, -128));
    assert_eq!(items_law::map_centre(0.0, 0.0, 1), (64, 64));
    assert_eq!(items_law::map_centre(100.0, -100.0, 2), (192, -320));
    // A blank map makes a scale-0 square that tracks its holder and is bounded by the world.
    assert_eq!((items_law::EMPTY_MAP_SCALE, items_law::EMPTY_MAP_TRACKING, items_law::EMPTY_MAP_UNLIMITED), (0, true, false));

    // A decoration sits at `(byte)(int)(f * 2 + 0.5)`, clamped to the strip's ends.
    assert_eq!(items_law::clamp_map_coordinate(0.0), 0);
    assert_eq!(items_law::clamp_map_coordinate(1.0), 2, "2.5 truncates to 2");
    assert_eq!(items_law::clamp_map_coordinate(62.9), 126);
    assert_eq!(items_law::clamp_map_coordinate(-63.0), -128);
    assert_eq!(items_law::clamp_map_coordinate(-64.0), -128);
    assert_eq!(items_law::clamp_map_coordinate(63.0), 127);
    assert!(items_law::inside_map(63.0, -63.0));
    assert!(items_law::inside_map(-63.0, 63.0));
    assert!(!items_law::inside_map(63.5, 0.0));
    assert!(!items_law::inside_map(0.0, -63.5));

    // Rotation: the nether's is `(i * i * 34187121 + i * 121 + 15) >> 15 & 15` with `i = gameTime / 10`
    // — a clock, so the same tick always draws the same arrow.
    assert_eq!(items_law::map_rotation(items_law::NETHER, 0, 0.0), 0);
    assert_eq!(items_law::map_rotation(items_law::NETHER, 10, 0.0), 3);
    assert_eq!(items_law::map_rotation(items_law::NETHER, 20, 0.0), 13);
    assert_eq!(items_law::map_rotation(items_law::NETHER, 105, 0.0), items_law::map_rotation(items_law::NETHER, 100, 0.0), "gameTime / 10");
    for time in [0, 10, 999, 12_345, 1 << 40] {
        let r = items_law::map_rotation(items_law::NETHER, time, 0.0);
        assert!((0..=15).contains(&r), "a rotation is a nibble: {r}");
    }
    // Elsewhere it is the heading, `(byte)((rot < 0 ? rot - 8 : rot + 8) * 16 / 360)`, truncated.
    assert_eq!(items_law::map_rotation("minecraft:overworld", 0, 0.0), 0);
    assert_eq!(items_law::map_rotation("minecraft:overworld", 0, 180.0), 8);
    assert_eq!(items_law::map_rotation("minecraft:overworld", 0, -90.0), -4);
    assert_eq!(items_law::map_rotation("minecraft:overworld", 0, -180.0), -8);

    // The water shade: `t * 0.1 + ((o + p) & 1) * 0.2`, deeper is darker.
    assert_eq!(items_law::water_brightness(0, 1, 0, 0), items_law::Brightness::High, "no fluid is bright");
    assert_eq!(items_law::water_brightness(10, 1, 0, 0), items_law::Brightness::Low, "a full column is dark");
    assert_eq!(items_law::water_brightness(5, 1, 0, 0), items_law::Brightness::Normal, "0.5 is the band");
    assert_eq!(items_law::water_brightness(3, 1, 1, 0), items_law::Brightness::Normal, "0.3 + the 0.2 dither");
    assert_eq!(items_law::water_brightness(3, 1, 0, 1), items_law::Brightness::Normal, "o + p, either way round");
    // The land shade: `(average - previous) * 4 / (cells + 4) + (((o + p) & 1) - 0.5) * 0.4`.
    assert_eq!(items_law::land_brightness(0.0, 0.0, 0, 0, 0), items_law::Brightness::Normal, "flat ground, negative parity");
    assert_eq!(items_law::land_brightness(0.0, 0.0, 0, 1, 0), items_law::Brightness::Normal, "flat ground, positive parity");
    assert_eq!(items_law::land_brightness(10.0, 0.0, 0, 0, 0), items_law::Brightness::High, "a climb is bright");
    assert_eq!(items_law::land_brightness(-10.0, 0.0, 0, 0, 0), items_law::Brightness::Low, "a drop is dark");
    assert_eq!(items_law::land_brightness(0.0, 0.0, 8, 0, 0), items_law::Brightness::Normal, "the slope is divided by the square");

    assert!(items_law::banner_in_reach(63.0, -63.0));
    assert!(items_law::banner_in_reach(-63.0, 63.0));
    assert!(!items_law::banner_in_reach(63.5, 0.0), "off the map, the click answers false");
    assert_eq!(items_law::MAP_TRACKED_LIMIT, 256, "the decoration cap");
}

/// `BrushItem.onUseTick@0-96` and `BrushableBlockEntity.brush@0-150` / `checkReset@0-131`: a stroke
/// every tenth tick of the hold, ten strokes to break, and a count that decays by two every forty.
#[test]
fn a_brush_counts_ten_strokes_ten_ticks_apart_and_decays_by_two() {
    // The stroke gate is `i = duration - remaining + 1` and `i % 10 == 5`: the fifth tick of the hold
    // lands the first stroke, so a 200-tick hold brushes twenty times at most.
    assert_eq!(items_law::brush_elapsed(200, 200), 1);
    assert_eq!(items_law::brush_elapsed(200, 196), 5);
    assert!(items_law::brush_stroke(5));
    assert!(items_law::brush_stroke(15), "5 + 10");
    assert!(!items_law::brush_stroke(1));
    assert!(!items_law::brush_stroke(10));
    assert!(items_law::brush_holds(0));
    assert!(!items_law::brush_holds(-1), "a use past its end releases the item");

    // Four stages for ten strokes.
    assert_eq!(
        [0, 1, 2, 3, 5, 6, 9, 10].map(items_law::brush_stage),
        [0, 1, 1, 2, 2, 3, 3, 3],
        "`getCompletionState`: 1 under three, 2 under six, 3 from six"
    );
    assert_eq!((items_law::REQUIRED_BRUSHES, items_law::BRUSH_TICK_DELAY), (10, 2));

    // Ten strokes ten ticks apart, the way the hold lands them: stage 1, then 2 at the third, then 3
    // at the sixth, and the tenth breaks the block.
    let mut brush = items_law::Brush::EMPTY;
    let mut strokes = Vec::new();
    for tick in 0..10 {
        strokes.push(brush.brush(tick * 10));
    }
    assert_eq!(brush.count, items_law::REQUIRED_BRUSHES);
    assert_eq!(
        strokes,
        [
            items_law::BrushStroke::Stage(Some(1)),
            items_law::BrushStroke::Stage(None),
            items_law::BrushStroke::Stage(Some(2)),
            items_law::BrushStroke::Stage(None),
            items_law::BrushStroke::Stage(None),
            items_law::BrushStroke::Stage(Some(3)),
            items_law::BrushStroke::Stage(None),
            items_law::BrushStroke::Stage(None),
            items_law::BrushStroke::Stage(None),
            items_law::BrushStroke::Done,
        ],
    );

    // Ten ticks of cooldown: a second stroke in the same tick is refused, and the refusal still arms
    // the reset clock (`@13-19` precedes the gate at `@22-32`).
    let mut cooling = items_law::Brush::EMPTY;
    assert_eq!(cooling.brush(100), items_law::BrushStroke::Stage(Some(1)));
    assert_eq!(cooling.brush(105), items_law::BrushStroke::Cooling);
    assert_eq!(cooling.resets_at, 145, "a refused stroke postpones the decay");
    assert_eq!(cooling.brush(110), items_law::BrushStroke::Stage(None), "ten ticks later it lands");

    // The decay: forty ticks after the last stroke the count falls by two and the clock re-arms for
    // four; at zero both clocks clear.
    let mut decay = items_law::Brush { count: 10, resets_at: 130, cooldown_ends_at: 100 };
    assert_eq!(decay.reset(129), None, "not due yet");
    assert_eq!(decay.reset(130), None, "10 → 8 is the same stage");
    assert_eq!(decay.count, 8);
    assert_eq!(decay.resets_at, 134);
    assert_eq!(decay.reset(134), None, "8 → 6 is the same stage");
    assert_eq!(decay.reset(138), Some(2), "6 → 4 drops to stage 2");
    assert_eq!(decay.reset(142), Some(1), "4 → 2 drops to stage 1");
    assert_eq!(decay.reset(146), Some(0), "2 → 0 empties it");
    assert_eq!((decay.count, decay.resets_at, decay.cooldown_ends_at), (0, 0, 0), "both clocks clear at zero");
    assert_eq!(decay.reset(200), None, "nothing left to decay");

    // The row: the brush is the item that holds 200 ticks and wears a point a stroke.
    let row = items_law::row("minecraft:brush").expect("the brush row");
    assert_eq!((row.hold_ticks(), row.use_cost.count, row.use_cost.wear), (200, 0, 1));
}

/// `BundleContents.getWeight@0-77` / `computeContentWeight@0-94` / `Mutable.getMaxAmountToAdd@0-23`
/// and `BundleItem.getBarWidth@0-31` / `onUseTick@0-65` / `getNumberOfItemsToShow@0-44`: one capacity
/// of one, counted in fractions of a stack.
#[test]
fn a_bundle_holds_one_stack_of_weight_and_its_bar_is_that_weight() {
    let w = items_law::Weight::new;
    // `Fraction.getFraction` reduces, and every reading of a weight is exact.
    assert_eq!(w(2, 128), w(1, 64));
    assert_eq!(w(-1, -2), w(1, 2));
    assert_eq!(w(0, 5), items_law::Weight::ZERO);
    assert_eq!(w(5, 1), items_law::Weight::ONE.multiply_by(5));
    assert_eq!(w(1, 2).add(w(1, 3)), w(5, 6));
    assert_eq!(w(1, 2).subtract(w(1, 4)), w(1, 4));
    assert_eq!(w(3, 2).int_value(), 1, "intValue truncates");
    assert_eq!(w(1, 2).divide_by(items_law::Weight::ZERO), None, "the jar throws where this answers None");
    assert_eq!(w(1, 2).divide_by(w(1, 4)), Some(w(2, 1)));
    assert_eq!(w(1, 2).mul_truncate(12), 6, "`Mth.mulAndTruncate`");

    // One item weighs `1 / maxStackSize`, so 64 of a 64-stack fill the bundle and 63 do not.
    assert_eq!(items_law::bundle_unit_weight(64), w(1, 64));
    assert_eq!(items_law::bundle_unit_weight(1), items_law::Weight::ONE);
    assert_eq!(items_law::bundle_content_weight(&[(w(1, 64), 64)]), items_law::Weight::ONE);
    assert_eq!(items_law::bundle_max_amount_to_add(items_law::Weight::ZERO, w(1, 64)), 64);
    assert_eq!(items_law::bundle_max_amount_to_add(items_law::Weight::ZERO, w(1, 16)), 16, "sixteen pearls fill it");
    assert_eq!(items_law::bundle_max_amount_to_add(items_law::Weight::ZERO, items_law::Weight::ONE), 1);
    assert_eq!(items_law::bundle_max_amount_to_add(items_law::Weight::ONE, w(1, 64)), 0, "a full bundle takes nothing");
    assert_eq!(items_law::bundle_max_amount_to_add(w(1, 2), w(1, 64)), 32);

    // Inserting takes what fits and leaves the weight at the sum.
    assert_eq!(items_law::bundle_insert(items_law::Weight::ZERO, w(1, 64), 100), (64, items_law::Weight::ONE));
    assert_eq!(items_law::bundle_insert(items_law::Weight::ONE, w(1, 64), 64), (0, items_law::Weight::ONE));
    assert_eq!(items_law::bundle_insert(w(1, 2), w(1, 64), 100), (32, items_law::Weight::ONE));
    assert_eq!(items_law::bundle_insert(w(1, 2), w(1, 16), 3), (3, w(11, 16)));

    // A bundle inside a bundle weighs `1/16` plus its contents; a bee item weighs one alone.
    assert_eq!(items_law::BUNDLE_IN_BUNDLE_WEIGHT, w(1, 16));
    assert_eq!(items_law::BEEHIVE_WEIGHT, items_law::Weight::ONE);
    assert_eq!(items_law::bundle_max_amount_to_add(items_law::Weight::ZERO, items_law::BUNDLE_IN_BUNDLE_WEIGHT), 16);
    assert_eq!(items_law::bundle_max_amount_to_add(items_law::Weight::ZERO, items_law::BEEHIVE_WEIGHT), 1, "a hive is not a stack");

    // The bar is the weight: `min(13, 1 + mulAndTruncate(weight, 12))`, visible from any weight at all.
    assert_eq!(items_law::bundle_bar_width(items_law::Weight::ZERO), 1);
    assert_eq!(items_law::bundle_bar_width(w(1, 16)), 1);
    assert_eq!(items_law::bundle_bar_width(w(1, 8)), 2);
    assert_eq!(items_law::bundle_bar_width(w(1, 2)), 7);
    assert_eq!(items_law::bundle_bar_width(w(63, 64)), 12);
    assert_eq!(items_law::bundle_bar_width(items_law::Weight::ONE), 13);
    assert!(!items_law::bundle_bar_visible(items_law::Weight::ZERO));
    assert!(items_law::bundle_bar_visible(w(1, 64)));
    assert_eq!(items_law::bundle_bar_color(items_law::Weight::ZERO), items_law::BUNDLE_BAR_COLOR);
    assert_eq!(items_law::bundle_bar_color(items_law::Weight::ONE), items_law::BUNDLE_FULL_BAR_COLOR);
    assert_ne!(items_law::BUNDLE_BAR_COLOR, items_law::BUNDLE_FULL_BAR_COLOR);

    // The drop: the first tick of the hold, then one every other tick once ten have passed.
    assert!(items_law::bundle_throws(200, 200), "the first tick throws one");
    assert!(!items_law::bundle_throws(199, 200));
    assert!(!items_law::bundle_throws(190, 200), "ten ticks is not PAST ten");
    assert!(items_law::bundle_throws(188, 200), "even, and ten have passed");
    assert!(!items_law::bundle_throws(189, 200));

    // The grid: twelve, eleven once a fourth row would start, and the last row padded.
    assert_eq!(
        [0, 1, 3, 4, 12, 13, 15, 16].map(items_law::bundle_items_shown),
        [0, 1, 3, 4, 12, 8, 10, 11],
    );

    // The row: a bundle is one a slot, holds 200 ticks and takes no item — it spends its contents.
    let row = items_law::row("minecraft:bundle").expect("the bundle row");
    assert_eq!((row.max_stack_size, row.hold_ticks(), row.use_cost.count), (1, 200, 0));
}

/// `NameTagItem.interactLivingEntity@0-80`, `ItemBasedSteering.boost@0-47` / `boostFactor@0-32`,
/// `KnowledgeBookItem.use@0-183` and `DyeItem@0-104`: the four one-line gates.
#[test]
fn a_name_tag_a_boost_a_book_and_a_dye_all_ask_the_body_first() {
    // A name on a live, serialisable body, on the server.
    assert!(items_law::name_tag_applies(true, true, false, true));
    assert!(!items_law::name_tag_applies(false, true, false, true), "no custom name, nothing to set");
    assert!(!items_law::name_tag_applies(true, false, false, true), "a type that cannot serialize keeps no name");
    assert!(!items_law::name_tag_applies(true, true, true, true), "a client call sets nothing");
    assert!(!items_law::name_tag_applies(true, true, false, false), "a dead body takes no name");
    assert_eq!(items_law::row("minecraft:name_tag").expect("the tag row").use_cost.count, 1);

    // The boost: `nextInt(841) + 140` bounds it, and the stick pays a point a boost.
    assert_eq!(items_law::boost_duration(0), 140);
    assert_eq!(items_law::boost_duration(items_law::BOOST_ROLL_BOUND - 1), 980, "841 rolls land on 140..=980");
    assert!(items_law::boost_starts(false));
    assert!(!items_law::boost_starts(true), "a boost already running refuses");
    assert_eq!(items_law::boost_step(false, 500, 900), (false, 500), "the count only climbs while boosting");
    assert_eq!(items_law::boost_step(true, 139, 140), (true, 140));
    assert_eq!(items_law::boost_step(true, 140, 140), (false, 141), "the tick past the total ends it");
    // The multiplier is the mount's: `ItemBasedSteering`'s state lives there and `tests/jar.rs` holds
    // `mounts::boost_factor` to the jar's rows, so the stick's row does not spell the sine.
    assert_eq!(law::mounts::boost_factor(false, 0, 0), 1.0, "no boost, no multiplier");
    assert_eq!(law::mounts::boost_factor(true, 0, 140), 1.0, "sin(0) is zero: a boost starts at one");
    assert!((law::mounts::boost_factor(true, 70, 140) - 2.15).abs() < 1e-4, "the peak is 1 + 1.15");
    let carrot = items_law::row("minecraft:carrot_on_a_stick").expect("the carrot row");
    let fungus = items_law::row("minecraft:warped_fungus_on_a_stick").expect("the fungus row");
    assert_eq!((carrot.use_cost.wear, fungus.use_cost.wear), (7, 1), "a pig's carrot wears seven, a strider's fungus one");
    assert_eq!(carrot.use_cost.becomes, Some("minecraft:fishing_rod"), "`hurtAndConvertOnBreak` hands back a rod");

    // The book: the count is taken first, then the list is resolved.
    assert_eq!(items_law::knowledge_book_use(false, true, false), items_law::BookUse::Fail, "no recipes is a FAIL");
    assert_eq!(items_law::knowledge_book_use(true, true, false), items_law::BookUse::Unlock);
    assert_eq!(items_law::knowledge_book_use(true, false, false), items_law::BookUse::Fail, "a stranger key logs and fails");
    assert_eq!(items_law::knowledge_book_use(true, true, true), items_law::BookUse::Nothing, "a client unlocks nothing");
    assert_eq!(items_law::knowledge_book_use(false, false, true), items_law::BookUse::Fail, "the emptiness is read on both sides");
    assert_eq!(items_law::row("minecraft:knowledge_book").expect("the book row").use_cost.count, 1);

    // The dye: a live un-sheared sheep, a tamed collar, a sign that accepts the colour.
    assert!(items_law::dye_sheep(true, false, true, false));
    assert!(!items_law::dye_sheep(false, false, true, false), "a dead sheep is not dyed");
    assert!(!items_law::dye_sheep(true, true, true, false), "a sheared sheep takes no dye");
    assert!(!items_law::dye_sheep(true, false, false, false), "no dye component, no colour");
    assert!(!items_law::dye_sheep(true, false, true, true), "the same colour is a no-op");
    assert!(items_law::dye_collar(true, true, true, false));
    assert!(!items_law::dye_collar(false, true, true, false), "an untamed collar is not dyed");
    assert!(!items_law::dye_collar(true, false, true, false), "someone else's collar is not dyed");
    assert!(!items_law::dye_collar(true, true, false, false));
    assert!(!items_law::dye_collar(true, true, true, true));
    assert!(items_law::dye_sign(true, true));
    assert!(!items_law::dye_sign(true, false), "a sign that refuses leaves the stack whole");
    assert!(!items_law::dye_sign(false, true));
    // One dye, three bodies: the same stack answers all three gates, and takes one wherever it lands.
    for colour in ["white", "lime", "black"] {
        let name = format!("minecraft:{colour}_dye");
        let row = items_law::row(&name).expect("a dye row");
        assert_eq!(row.use_cost.count, 1, "{name}");
        assert_eq!(items_law::row("minecraft:red_dye").expect("a dye row"), row, "{name} is the same row");
    }
}

/// `HoneycombItem.getWaxed@0-35` and `lambda$useOn$0@0-145`: the twin is the block table's, and the
/// clicked state keeps its properties.
#[test]
fn a_comb_waxes_a_copper_block_and_keeps_its_shape() {
    use law::basis::cell::BlockId;

    // A block with no properties is its twin's default state.
    for block in ["copper_block", "cut_copper", "chiseled_copper", "copper_grate", "copper_bulb", "lightning_rod"] {
        let plain = BlockId::of(block).default_state();
        let twin = items_law::waxed(plain).unwrap_or_else(|| panic!("{block} waxes"));
        assert_eq!(twin, BlockId::of(&format!("waxed_{block}")).default_state(), "{block}");
        assert_eq!(twin.block().name(), format!("waxed_{block}").as_str());
    }
    // A shape keeps its property values: a door's half, a slab's type, a stair's facing.
    let upper_door = StateId::parse("minecraft:copper_door", |p| (p == "half").then_some("upper")).expect("a door half");
    let waxed_door = items_law::waxed(upper_door).expect("a waxed door");
    assert_eq!(waxed_door.get("half"), Some("upper"), "`withPropertiesOf` carries the half across");
    assert_eq!(waxed_door.block().name(), "waxed_copper_door");
    let top_slab = StateId::parse("minecraft:cut_copper_slab", |p| (p == "type").then_some("top")).expect("a slab type");
    assert_eq!(items_law::waxed(top_slab).expect("a waxed slab").get("type"), Some("top"));
    let east_stair = StateId::parse("minecraft:cut_copper_stairs", |p| (p == "facing").then_some("east")).expect("a stair facing");
    assert_eq!(items_law::waxed(east_stair).expect("waxed stairs").get("facing"), Some("east"));

    // Not everything waxes, and nothing waxes twice: the table is the judge of the pairing.
    assert_eq!(items_law::waxed(BlockId::of("stone").default_state()), None);
    assert_eq!(items_law::waxed(StateId::parse("minecraft:copper_door", |_| None).expect("a door")), Some(BlockId::of("waxed_copper_door").default_state()));
    assert_eq!(items_law::waxed(BlockId::of("waxed_copper_block").default_state()), None, "no waxed_waxed_ pair");

    // The write: flag 11, and a double chest's other half gets the same event.
    assert_eq!(items_law::WAX_SET_FLAGS, 11);
    assert!(!items_law::waxes_second_half(true), "a single chest has no other half");
    assert!(items_law::waxes_second_half(false));
    // The row's cell answer is the derivation's, and the wax costs one comb.
    let row = items_law::row("minecraft:honeycomb").expect("the comb row");
    assert_eq!(row.use_on_cell, UseOnCell::Wax);
    assert_eq!(items_law::use_on_cell("minecraft:honeycomb"), row.use_on_cell);
    assert_eq!((row.use_cost.count, row.use_cost.wear), (1, 0));
}

//! The anvil witness: two worn things become one, and what the screen charges for it.
//!
//! Every row of `data/anvil.tsv` is one observation and carries its provenance in its last
//! column. `jar:<Class>.<method>@<first>-<last>` means the value is that bytecode range of
//! `META-INF/versions/26.2/server-26.2.jar` evaluated for the row's inputs — the class is
//! disassembled with the rig's `javap`, never remembered. `derived:` and `recording:` name the
//! law file and line, or the recording. A row without provenance, or a kind this file does not
//! know, fails.

use law::anvil::{
    ANVIL, Charge, Extent, GRINDSTONE, PAYABLE, fuse, increased_repair_cost,
    increased_repair_cost_n, level_cost, merge_enchant, repair_units, result_repair_cost,
};
use law::items::Stock;

const ROWS: &str = include_str!("data/anvil.tsv");

fn number(field: &str) -> i32 {
    field.parse().unwrap_or_else(|_| panic!("anvil row field {field:?} is not a number"))
}

fn flag(field: &str) -> bool {
    match field {
        "0" => false,
        "1" => true,
        other => panic!("anvil row flag {other:?} is not 0 or 1"),
    }
}

/// A provenance token names where the numbers came from. The three kinds are the only ones this
/// law accepts: the jar's bytecode, a law already in the crate, or a recording.
fn provenance(token: &str, row: &str) {
    assert!(
        token.starts_with("jar:") || token.starts_with("derived:") || token.starts_with("recording:"),
        "row has no provenance: {row}"
    );
}

#[test]
fn anvil_rows_hold() {
    let mut rows = 0usize;
    let mut kinds = [0usize; 6];
    for (index, row) in ROWS.lines().enumerate() {
        let row = row.trim_end_matches('\r');
        if row.trim().is_empty() || row.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = row.split('\t').collect();
        let at = format!("anvil.tsv:{} {row}", index + 1);
        provenance(f.last().copied().unwrap_or(""), &at);
        rows += 1;
        match f[0] {
            // FUSE <container> <maxA> <damageA> <maxB> <damageB> <damage out> <charge> <refused> <p>
            "FUSE" => {
                kinds[0] += 1;
                let rule = match f[1] {
                    "anvil" => ANVIL,
                    "grindstone" => GRINDSTONE,
                    other => panic!("{at}: unknown container {other}"),
                };
                let (max_a, damage_a, max_b, damage_b) =
                    (number(f[2]), number(f[3]), number(f[4]), number(f[5]));
                let (wear, charge, refused) = fuse(
                    Stock::new(damage_a, 0, max_a),
                    Stock::new(damage_b, 0, max_b),
                    rule,
                );
                assert_eq!((wear.amount, charge, refused), (number(f[6]), number(f[7]), flag(f[8])), "{at}");
                // The maximum the result is written with: the anvil's first thing, the
                // grindstone's wider one (`createResult` @375-404, `mergeItems` @112-124).
                assert_eq!(
                    wear.hi,
                    match rule.extent { Extent::First => max_a, Extent::Wider => max_a.max(max_b) },
                    "{at}"
                );
            }
            // REPAIR <max> <damage> <supply> <damage out> <units> <refused> <p>
            "REPAIR" => {
                kinds[1] += 1;
                let (max, damage, supply) = (number(f[1]), number(f[2]), number(f[3]));
                let answered = repair_units(Stock::new(damage, 0, max), supply)
                    .map_or((-1, 0, 1), |(wear, units)| (wear.amount, units, 0));
                assert_eq!(answered, (number(f[4]), number(f[5]), number(f[6])), "{at}");
            }
            // ENCH <level A> <level B> <ceiling> <anvil cost> <from book> <level out> <charge> <p>
            "ENCH" => {
                kinds[2] += 1;
                let merged = merge_enchant(
                    number(f[1]), number(f[2]), number(f[3]), number(f[4]), flag(f[5]),
                );
                assert_eq!(merged, (number(f[6]), number(f[7])), "{at}");
            }
            // COST <base> <steps> <rename flag> <infinite> <level> <nothing> <refuses> <p>
            "COST" => {
                kinds[3] += 1;
                let charged: Charge = level_cost(
                    i64::from(number(f[1])), number(f[2]), number(f[3]), flag(f[4]),
                );
                assert_eq!(
                    (charged.level, charged.nothing as i32, charged.refused as i32),
                    (number(f[5]), number(f[6]), number(f[7])),
                    "{at}"
                );
            }
            // RECHARGE <cost A> <cost B> <rename only> <cost out> <p>
            "RECHARGE" => {
                kinds[4] += 1;
                assert_eq!(
                    result_repair_cost(number(f[1]), number(f[2]), flag(f[3])),
                    number(f[4]),
                    "{at}"
                );
            }
            // RECHARGE_N <cost> <times> <cost out> <p>
            "RECHARGE_N" => {
                kinds[5] += 1;
                assert_eq!(
                    increased_repair_cost_n(number(f[1]), number(f[2]) as u32),
                    number(f[3]),
                    "{at}"
                );
            }
            other => panic!("{at}: unknown row kind {other}"),
        }
    }
    assert_eq!(rows, 63, "expected all 63 anvil rows executed");
    assert!(kinds.iter().all(|&seen| seen > 0), "a row kind was never exercised: {kinds:?}");
}

/// The carrier question, as an assertion: a `Stock` folded into the payable band cannot hold the
/// number the screen shows, so the two rows below would become one state (`amount 39`, `full()`)
/// while the law keeps them apart by the refusal. `level_cost` therefore carries the number and
/// the refusal separately (`AnvilMenu.createResult` @886-921, @923-948).
#[test]
fn the_charge_is_not_a_stock() {
    let too_expensive = level_cost(0, 45, 1, false);
    let renamed_under = level_cost(60, 1, 1, false);
    assert_eq!((too_expensive.level, too_expensive.refused), (45, true));
    assert_eq!((renamed_under.level, renamed_under.refused), (PAYABLE, false));
    let fold = |charge: Charge| Stock::new(charge.level.clamp(0, PAYABLE), 0, PAYABLE);
    assert_eq!(fold(too_expensive), fold(renamed_under), "a folded carrier collides them");
    assert!(fold(too_expensive).full(), "and full() cannot tell them apart either");
}

/// One step of the item's own charge, and the same step iterated: the two widths of one rule.
#[test]
fn the_charge_step_saturates_and_iterates() {
    assert_eq!(increased_repair_cost(i32::MAX), i32::MAX);
    assert_eq!(increased_repair_cost_n(0, 31), i32::MAX);
    assert_eq!(increased_repair_cost_n(0, 30), 1073741823);
    assert_eq!(increased_repair_cost_n(0, 40), i32::MAX);
}

//! The charge witness: an amount owed, a saturating step, and a ceiling read four ways.
//!
//! Every row of `data/charge.tsv` is one observation and carries its provenance in its last
//! column: `jar:<Class>.<method>@<first>-<last>` is that bytecode range of 26.2 `server-26.2.jar`
//! evaluated for the row's inputs, `derived:` names a law already in the crate, `recording:` a run.
//! A row without provenance, or a kind this file does not know, fails.

use law::basis::clock::{Step, SATURATED};
use law::basis::clock::sum;
use law::charge::{
    Ceiling, PAYABLE, Read, level, read, spend,
};
use law::items::Stock;

const ROWS: &str = include_str!("data/charge.tsv");

fn number(field: &str) -> i32 {
    field.parse().unwrap_or_else(|_| panic!("charge row field {field:?} is not a number"))
}

fn flag(field: &str) -> bool {
    match field {
        "0" => false,
        "1" => true,
        other => panic!("charge row flag {other:?} is not 0 or 1"),
    }
}

fn rule(name: &str) -> Ceiling {
    match name {
        "keep" => Ceiling::Keep,
        "refuse" => Ceiling::Refuse,
        "drop" => Ceiling::Drop,
        "return" => Ceiling::Return,
        other => panic!("charge row ceiling {other:?} is not a rule"),
    }
}

fn provenance(token: &str, row: &str) {
    assert!(
        token.starts_with("jar:") || token.starts_with("derived:") || token.starts_with("recording:"),
        "row has no provenance: {row}"
    );
}

/// A read as one tuple, so a row is one comparison.
fn tuple(answer: Read) -> (i32, i32, i32) {
    (answer.level, answer.rest, answer.refused as i32)
}

#[test]
fn charge_rows_hold() {
    let (mut rows, mut kinds) = (0usize, [0usize; 5]);
    for (index, row) in ROWS.lines().enumerate() {
        let row = row.trim_end_matches('\r');
        if row.trim().is_empty() || row.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = row.split('\t').collect();
        let at = format!("charge.tsv:{} {row}", index + 1);
        provenance(f.last().copied().unwrap_or(""), &at);
        rows += 1;
        match f[0] {
            // STEP <owed> <mul> <add> <times> <out>
            "STEP" => {
                kinds[0] += 1;
                let step = Step { mul: i64::from(number(f[2])), add: i64::from(number(f[3])) };
                assert_eq!(step.times(number(f[1]), number(f[4]) as u32), number(f[5]), "{at}");
            }
            // TOTAL <base> <steps> <out>
            "TOTAL" => {
                kinds[1] += 1;
                assert_eq!(sum(i64::from(number(f[1])), number(f[2])), number(f[3]), "{at}");
            }
            // READ <owed> <ceiling> <rule> <level> <rest> <refused>
            "READ" => {
                kinds[2] += 1;
                assert_eq!(
                    tuple(read(number(f[1]), number(f[2]), rule(f[3]))),
                    (number(f[4]), number(f[5]), number(f[6])),
                    "{at}"
                );
            }
            // LEVEL <base> <steps> <rename flag> <infinite> <level> <nothing> <refuses>
            "LEVEL" => {
                kinds[3] += 1;
                let answer = level(i64::from(number(f[1])), number(f[2]), number(f[3]), PAYABLE, flag(f[4]));
                assert_eq!(
                    (answer.level, answer.nothing as i32, answer.refused as i32),
                    (number(f[5]), number(f[6]), number(f[7])),
                    "{at}"
                );
            }
            // SPEND <damage> <max> <owed> <factor> <damage out> <repaired> <rest>
            "SPEND" => {
                kinds[4] += 1;
                let (wear, answer) = spend(Stock::new(number(f[1]), 0, number(f[2])), number(f[3]), number(f[4]));
                assert_eq!(
                    (wear.amount, answer.level, answer.rest),
                    (number(f[5]), number(f[6]), number(f[7])),
                    "{at}"
                );
                assert_eq!(wear.hi, number(f[2]), "{at}: the wear's own band is unchanged");
            }
            other => panic!("{at}: unknown row kind {other}"),
        }
    }
    assert_eq!(rows, 45, "expected all 45 charge rows executed");
    assert!(kinds.iter().all(|&seen| seen > 0), "a row kind was never exercised: {kinds:?}");
}

/// The collision that makes the primitive: `LEVEL 0 45 1` owes 45 and refuses, `LEVEL 60 1 1`
/// owes 61, is rewritten to 39 and pays. Folded into a band whose top is the payer's ceiling both
/// become one state, so the amount, the rest and the verdict cannot be one field.
#[test]
fn the_two_level_rows_stay_apart() {
    let refuses = level(0, 45, 1, PAYABLE, false);
    let pays = level(60, 1, 1, PAYABLE, false);
    assert_eq!((refuses.level, refuses.refused), (45, true));
    assert_eq!((pays.level, pays.refused), (PAYABLE, false));
    let fold = |answer: Read| Stock::new(answer.level.clamp(0, PAYABLE), 0, PAYABLE);
    assert_eq!(fold(refuses), fold(pays), "a folded carrier collides them");
    assert!(fold(refuses).full(), "and full() cannot tell them apart");
}

/// The step saturates in `i64` rather than wrapping, and `times` is the count the grindstone gives
/// it: `2^k - 1` from 0, and no further once it reaches the width.
#[test]
fn the_step_grows_to_the_width_and_stops() {
    assert_eq!(Step::RIDE.once(i64::from(i32::MAX)), SATURATED);
    assert_eq!(Step::RIDE.times(0, 30), 1073741823);
    assert_eq!(Step::RIDE.times(0, 31), SATURATED);
    assert_eq!(Step::RIDE.times(0, 40), SATURATED);
}

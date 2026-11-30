//! The one walk, held to what it claims.
//!
//! A table's rows are data and never move; what a reader may not do is decide for itself what a
//! comment is, which separator a table uses, or which line a row sits on. `support/walk.rs` decides
//! those once. These tests are that walk's own: the census (every table in `data/` walks, and the
//! rows it finds are exactly the witness floor the instrument quotes), the separator, the
//! carriage return, the field by index and by name, the line a row carries — and a planted
//! malformed row, which must fail naming its file and its line.

#[path = "support/walk.rs"]
mod walk;

use std::panic::{catch_unwind, AssertUnwindSafe};

/// The tables whose rows state their own length, so the walker holds no width for them: a counted
/// tail, an optional column, a payload behind `|`. See `support/walk.rs`.
const RAGGED: [&str; 3] = ["attributes.tsv", "blast.tsv", "world_hooks.tsv"];

/// The witness floor, quoted from the instrument rather than restated: one fact, one place.
const FLOOR: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/witnesses.floor"));

fn floor() -> usize {
    FLOOR.lines().next().expect("a floor line").trim().parse().expect("a counted floor")
}

fn message(why: Box<dyn std::any::Any + Send>) -> String {
    match why.downcast::<String>() {
        Ok(text) => *text,
        Err(other) => match other.downcast::<&str>() {
            Ok(text) => text.to_string(),
            Err(_) => String::from("<a panic with no message>"),
        },
    }
}

#[test]
fn a_row_carries_its_file_and_its_line() {
    let table = walk::Table::named(
        "data/example.tsv",
        "# a note\r\n\r\n# another note\r\nSKY\tow\t1\r\n\r\nSKY\tthe_end\t0\r\n",
    );
    let rows = table.rows();
    assert_eq!(rows.len(), 2, "the comments and the blanks are not rows");
    assert_eq!(rows[0].line(), 4, "the line of the table, counting the comments above it");
    assert_eq!(rows[1].line(), 6, "a blank line between rows is a line all the same");
    assert_eq!(rows[0].to_string(), "data/example.tsv:4", "a failure message carries the file and the line");
    assert_eq!(rows[1].to_string(), "data/example.tsv:6");
}

#[test]
fn the_headers_first_row_fixes_the_separator() {
    let tabbed = walk::Table::named("data/tabbed.tsv", "# a note\r\nRUN\t1\t2 3\r\nRUN\t4\t5 6\r\n");
    assert_eq!(tabbed.rows()[0].fields(), ["RUN", "1", "2 3"], "a tab column may hold a space");
    let spaced = walk::Table::named("data/spaced.tsv", "# a note\r\nRUN 1 2 3\r\nRUN\t4 5 6\r\n");
    assert_eq!(spaced.rows()[1].fields(), ["RUN", "4", "5", "6"], "a space column splits on any run of blanks");
}

#[test]
fn a_field_is_read_by_index_and_by_name() {
    let table = walk::Table::named("data/example.tsv", "# note\r\nKIND a 7\r\n").names(&["kind", "word", "count"]);
    let row = &table.rows()[0];
    assert_eq!(row.get(0), "KIND", "by index");
    assert_eq!(row.get(2), "7");
    assert_eq!(row.text("word"), "a", "by name");
    assert_eq!(row.number::<i32>("count"), 7);
    assert_eq!(row.len(), 3);
}

#[test]
fn a_planted_row_fails_naming_its_file_and_its_line() {
    // A literal table: the second `KIND` row drops a field, which is a malformed row and not a new
    // shape. The failure names the file and the line, never a loop counter.
    let why = catch_unwind(|| {
        walk::Table::named("data/planted.tsv", "# note\r\nKIND a 7\r\nKIND b\r\n").len()
    })
    .expect_err("a row that disagrees with its kind is not a row");
    let said = message(why);
    assert!(said.starts_with("data/planted.tsv:3:"), "{said}");
    assert!(said.contains("states 2 fields"), "{said}");
    assert!(said.contains("states 3 (`data/planted.tsv:2`)"), "the first row of the kind is named too: {said}");

    // The same on a table that is really there: one row appended to the bytes of `data/rays.tsv`,
    // which the walker reads from `include_str!` — the file on disk is untouched.
    let real = include_str!("data/rays.tsv");
    let planted = format!("{real}\n41 0 0\n");
    let line = planted.lines().count();
    let why = catch_unwind(AssertUnwindSafe(|| walk::Table::named("data/rays.tsv", &planted).len()))
        .expect_err("a real table refuses a malformed row too");
    let said = message(why);
    let at = format!("data/rays.tsv:{line}:");
    assert!(said.starts_with(&at), "the planted row is on line {line}: {said}");
}

#[test]
fn one_path_names_the_file_and_the_bytes() {
    // The two cannot disagree: the name in a message and the bytes walked are one argument.
    let kinded = walk::rows!("data/containers.tsv", kinds);
    assert_eq!(kinded.rows()[0].to_string(), "data/containers.tsv:20", "the line the table writes the row on");
    let flat = walk::rows!("data/sensors.tsv");
    assert_eq!(flat.rows()[0].to_string(), "data/sensors.tsv:5");
    assert_eq!(flat.len(), 13);
}

#[test]
fn every_table_walks_and_holds_the_witness_floor() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut tables = 0usize;
    let mut rows = 0usize;
    let mut one_width = Vec::new();
    let mut per_kind = Vec::new();
    let mut own_length = Vec::new();
    for entry in std::fs::read_dir(&data).expect("tests/data") {
        let path = entry.expect("a directory entry").path();
        if path.extension().and_then(|kind| kind.to_str()) != Some("tsv") {
            continue;
        }
        let name = path.file_name().and_then(|name| name.to_str()).expect("a table name").to_string();
        let file = format!("data/{name}");
        let text = std::fs::read_to_string(&path).expect("a table");
        let (shape, walked) = shape(&file, &text);
        match shape {
            Shape::OneWidth => one_width.push(name),
            Shape::PerKind => per_kind.push(name),
            Shape::OwnLength => own_length.push(name),
        }
        tables += 1;
        rows += walked;
    }
    own_length.sort();
    assert_eq!(own_length, RAGGED, "every table whose rows state their own length says so here");
    assert!(!per_kind.is_empty(), "some tables name a kind in their first column: {per_kind:?}");
    assert_eq!(
        rows,
        floor(),
        "{tables} tables of `data/` walked ({} one width, {} per kind, {} own length), and the rows \
         are the floor the instrument quotes",
        one_width.len(),
        per_kind.len(),
        own_length.len()
    );
}

/// The shape a table holds, and how many rows it walked with.
///
/// A table states one of the three shapes the walker knows. Which one is the table's own business,
/// not the walker's guess, so this asks the walker each of the three and keeps the first that
/// holds: a reader that declares the wrong one for its table is caught by the walker itself.
fn shape(file: &str, text: &str) -> (Shape, usize) {
    for shape in [Shape::OneWidth, Shape::PerKind, Shape::OwnLength] {
        let walked = catch_unwind(AssertUnwindSafe(|| match shape {
            Shape::OneWidth => walk::Table::named(file, text).len(),
            Shape::PerKind => walk::Table::kinds(file, text).len(),
            Shape::OwnLength => walk::Table::ragged(file, text).len(),
        }));
        if let Ok(rows) = walked {
            return (shape, rows);
        }
    }
    panic!("{file}: holds none of the three shapes the walker knows");
}

#[derive(Clone, Copy, Debug)]
enum Shape {
    OneWidth,
    PerKind,
    OwnLength,
}

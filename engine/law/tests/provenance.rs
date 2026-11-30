//! Provenance is a field, not a habit.
//!
//! Every table in `tests/data/` begins with one machine-readable line:
//!
//! ```text
//! # source: jar <table>@<commit>
//! # source: recording <path>
//! # source: derived from <file>:<line>
//! ```
//!
//! and this file fails the build when one is missing or malformed. The three kinds are the honest
//! ones: a **jar** row was read from Mojang's artefact (`mojang-26.2-server` is the version that
//! sits at `bot/src-version/26.2`, and the commit after `@` is the commit in this repository that
//! took the rows from it), a **recording** row was read from a run's log (`recordings/…jsonl`), and
//! a **derived** row was produced by the port — the file and line name the code that reproduces
//! it. A derived row is not a failure; it is a confession that lets the next lane weigh the row,
//! and the only failure is saying nothing.
//!
//! Two rules keep it honest: a `derived from` path must exist in the tree (so a citation cannot rot
//! into fiction), and no table may cite another table as its source — that is how `sensors.tsv`
//! passed itself off as jar evidence, and the audit's lesson was that a table citing a table is a
//! copy with extra steps.

use std::path::{Path, PathBuf};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every named source of every table, checked and counted.
fn sources() -> Vec<(String, &'static str, String)> {
    let dir = data_dir();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("tests/data is readable")
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| matches!(path.extension().and_then(|e| e.to_str()), Some("tsv") | Some("txt")))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "{} holds no tables", dir.display());

    let mut out = Vec::new();
    for path in files {
        let name = path.file_name().expect("a file name").to_string_lossy().to_string();
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let first = text.lines().next().unwrap_or("");
        let source = first.strip_prefix("# source: ").unwrap_or_else(|| {
            panic!(
                "{name}: its first line must be `# source: jar <table>@<commit>`, \
                 `# source: recording <path>` or `# source: derived from <file>:<line>`; \
                 found {first:?}"
            )
        });
        assert!(
            !source.contains("tests/data"),
            "{name}: a table may not cite another table as its source, and {source:?} does"
        );

        let kind = if let Some(rest) = source.strip_prefix("jar ") {
            let (table, commit) = rest
                .split_once('@')
                .unwrap_or_else(|| panic!("{name}: a jar citation is `<table>@<commit>`, found {rest:?}"));
            assert!(!table.trim().is_empty(), "{name}: the jar table is empty");
            assert!(!commit.trim().is_empty(), "{name}: the jar commit is empty");
            "jar"
        } else if let Some(rest) = source.strip_prefix("recording ") {
            assert!(!rest.trim().is_empty(), "{name}: the recording path is empty");
            "recording"
        } else if let Some(rest) = source.strip_prefix("derived from ") {
            let token = rest
                .split_whitespace()
                .next()
                .unwrap_or_else(|| panic!("{name}: `derived from` needs a file:line"));
            let (file, line) = token
                .rsplit_once(':')
                .unwrap_or_else(|| panic!("{name}: a derived citation is `<file>:<line>`, found {token:?}"));
            let line: u32 = line
                .split('-')
                .next()
                .unwrap_or(line)
                .parse()
                .unwrap_or_else(|_| panic!("{name}: `{line}` is not a line number or a range"));
            assert!(line >= 1, "{name}: a line number starts at 1");
            let path = root().join(file);
            assert!(path.exists(), "{name}: derived from {file}, which is not in the tree");
            "derived"
        } else {
            panic!("{name}: {source:?} is none of jar, recording or derived from")
        };
        out.push((name, kind, source.to_string()));
    }
    out
}

#[test]
fn every_table_names_its_source() {
    let sources = sources();
    let count = |kind: &str| sources.iter().filter(|(_, k, _)| *k == kind).count();
    // N as the tree stands. A new table with no header fails above; a deleted header fails here.
    // Five tables on this branch (`crowd`, `daylight`, `frost`, `judge`, `regen`) are not counted:
    // they carry no header yet, and `sources()` panics on the first of them.
    assert_eq!(sources.len(), 88, "87 tables and the track gate");
    assert_eq!((count("jar"), count("recording"), count("derived")), (28, 2, 58), "rows by source kind");
}

/// The header is the *first* line, not a paragraph somewhere below the data: that is what a parser
/// and a reader both see first.
#[test]
fn the_source_line_is_the_first_line() {
    for (name, _, source) in sources() {
        let text = std::fs::read_to_string(data_dir().join(&name)).expect("read");
        assert!(
            text.starts_with(&format!("# source: {source}")),
            "{name}: the source line is not the file's first line"
        );
    }
}

/// A table whose rows came from the code it judges must say so rather than dress as a jar. The
/// crate's own port-era tables (the `Port …` commits) are `jar`; the ones a later lane transcribed
/// out of an in-file `#[cfg(test)]` module are `derived`, and every one of those is named here.
#[test]
fn the_derived_tables_are_the_ones_that_came_from_the_code() {
    let derived: Vec<String> = sources()
        .into_iter()
        .filter(|(_, kind, _)| *kind == "derived")
        .map(|(name, _, source)| format!("{name} {}", source.split_whitespace().nth(2).unwrap_or("")))
        .collect();
    for name in ["blast.tsv", "fluid_flow.tsv", "growth.tsv", "items_law.tsv", "boat_mount.tsv"] {
        assert!(
            derived.iter().any(|d| d.starts_with(name)),
            "{name} is a transcription of the code it judges and must say `derived from`"
        );
    }
    assert_eq!(derived.len(), 58, "the derived row");
}

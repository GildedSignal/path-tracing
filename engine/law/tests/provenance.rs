//! Provenance is an external source, not a habit.
//!
//! Every table in `tests/data/` begins with one machine-readable cite, and may carry more of them.
//! A cite names where the rows came from, in one of four forms:
//!
//! ```text
//! # source: jar 26.2 ItemEntity.tick 0-558
//! # source: jar 26.3 data/minecraft/recipe/leaf_litter.json
//! # source: recording oracles/1.9a-contact-damage-witness/ContactTrace.java
//! # source: derived from engine/law/src/items.rs:1
//! ```
//!
//! The kinds are the honest ones. A **jar** cite names the artefact's version (a key of
//! `scripts/versions.json`), the class and the member the rows were read from, and the bytecode
//! offsets `first-last` (inclusive, as the law's own comments write them: `ItemEntity.tick
//! 0-558`); a row read out of the jar's *data* rather than its bytecode names the path inside the
//! jar instead. A **recording** row was read from a run's log. A **derived** row was produced by
//! the port — the file and line name the code that reproduces it. A derived row is not a failure;
//! it is a confession that lets the next lane weigh the row, and the only failure is saying
//! nothing.
//!
//! **A commit is not a source.** Until this file's rewrite every `jar` cite carried the commit in
//! this repository that took the rows, so 27 tables cited a commit of ours (the gate counted 26,
//! leaving out the client jar's `mob.tsv`) and the field said nothing about Mojang's artefact; git
//! already holds the history, and the citation is the one place a reader looks for the jar. A cite
//! shaped like `mojang-26.2-server@ef3d04b0`, or any field that is a commit hash, now fails naming
//! the file and the line it stands on.//!
//! Two rules keep it honest: a `derived from` path must exist in the tree (so a citation cannot rot
//! into fiction), and no table may cite another table as its source — that is how `sensors.tsv`
//! passed itself off as jar evidence, and the audit's lesson was that a table citing a table is a
//! copy with extra steps.
//!
//! A corpus table — one table that gathers rows from several members — names its spine, and its
//! `kind` column names the rest; seven tables carry a per-row `jar:<Class>.<member>@<first>-<last>`
//! in their last column already.

use std::path::{Path, PathBuf};

/// What a cite says its rows are: the jar's bytecode or its data, a recording, or the port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Jar,
    Recording,
    Derived,
}

/// One table's cite: the file, the line it stands on, its kind and its text.
#[derive(Clone, Debug)]
struct Cite {
    file: String,
    line: usize,
    kind: Kind,
    text: String,
}

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The versions the build knows, as `scripts/versions.json` states them: the top-level keys, which
/// are the lines that open an object (`"26.2": {`) and not a field of one (`"dataVersion": 4903`).
fn versions() -> Vec<String> {
    let path = root().join("scripts/versions.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let out: Vec<String> = text
        .lines()
        .filter_map(|line| {
            let t = line.trim();
            if !t.starts_with('"') || !t.ends_with('{') {
                return None;
            }
            let rest = &t[1..];
            rest.split('"').next().map(|key| key.to_string())
        })
        .collect();
    assert!(!out.is_empty(), "{} names no version", path.display());
    out
}

/// A commit hash: the shapes git writes one in, short or long. A source is never one of these.
fn is_commit_hash(field: &str) -> bool {
    (7..=40).contains(&field.len())
        && field
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// `Class.member`: a type name and a member of it. The jar's own lambda and constructor names are
/// members too, so `<init>` and `lambda$static$0` pass.
fn member_ok(token: &str) -> Option<(&str, &str)> {
    let (class, member) = token.split_once('.')?;
    let class_ok = class.starts_with(|c: char| c.is_ascii_uppercase())
        && class.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    let member_ok = !member.is_empty()
        && member
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == '<' || c == '>');
    (class_ok && member_ok).then_some((class, member))
}

/// A path inside the jar: a file the artefact ships as data (`data/minecraft/recipe/x.json`) or the
/// directory those rows were taken from.
fn resource_ok(token: &str) -> bool {
    if !token.contains('/') || token.contains('\\') {
        return false;
    }
    let last = token.rsplit('/').next().unwrap_or("");
    token.ends_with('/') || (last.contains('.') && last.len() > 1 && !last.starts_with('.'))
}

/// One cite, checked. The message names the file and the line, so a planted table says where it
/// stands: `planted.tsv:1: ...`.
fn check(file: &str, line: usize, source: &str, versions: &[String]) -> Result<Cite, String> {
    let at = |body: &str| format!("{file}:{line}: {body}");
    if source.contains("tests/data") {
        return Err(at(&format!(
            "a table may not cite another table as its source, and {source:?} does"
        )));
    }
    let kind = if let Some(rest) = source.strip_prefix("jar ") {
        let fields: Vec<&str> = rest.split_whitespace().collect();
        if let Some(hash) = fields.iter().find(|f| is_commit_hash(f) || f.contains('@')) {
            return Err(at(&format!(
                "{hash:?} is a commit hash or a `table@commit` cite; a jar cite names the jar's \
                 version, the class, the member and the offsets (`jar 26.2 ItemEntity.tick 0-558`) \
                 or the path inside the jar (`jar 26.2 data/minecraft/recipe/leaf_litter.json`)"
            )));
        }
        let Some(version) = fields.first() else {
            return Err(at("a jar cite opens with the artefact's version"));
        };
        if !versions.iter().any(|known| known == version) {
            return Err(at(&format!(
                "{version:?} is not a version of the jar; scripts/versions.json names {}",
                versions.join(", ")
            )));
        }
        match fields.len() {
            2 if resource_ok(fields[1]) => Kind::Jar,
            2 => {
                return Err(at(&format!(
                    "{:?} is neither a member with its offsets nor a path inside the jar",
                    fields[1]
                )))
            }
            3 => {
                let (class, member) = member_ok(fields[1]).ok_or_else(|| {
                    at(&format!("{:?} is not `<Class>.<member>`", fields[1]))
                })?;
                let (first, last) = fields[2].split_once('-').ok_or_else(|| {
                    at(&format!("{:?} is not a bytecode range `<first>-<last>`", fields[2]))
                })?;
                let number = |text: &str| {
                    text.parse::<u32>()
                        .map_err(|_| at(&format!("{text:?} is not a bytecode offset")))
                };
                let (first, last) = (number(first)?, number(last)?);
                if first > last {
                    return Err(at(&format!(
                        "the offsets descend: {first} then {last}, and a range ascends"
                    )));
                }
                debug_assert!(!class.is_empty() && !member.is_empty());
                Kind::Jar
            }
            _ => {
                return Err(at(&format!(
                    "a jar cite is `jar <version> <Class>.<member> <first>-<last>` or `jar \
                     <version> <path inside the jar>`, and {source:?} has {} fields",
                    fields.len()
                )))
            }
        }
    } else if let Some(rest) = source.strip_prefix("recording ") {
        if rest.trim().is_empty() {
            return Err(at("the recording path is empty"));
        }
        Kind::Recording
    } else if let Some(rest) = source.strip_prefix("derived from ") {
        let token = rest
            .split_whitespace()
            .next()
            .ok_or_else(|| at("`derived from` needs a file:line"))?;
        let (path, line) = token
            .rsplit_once(':')
            .ok_or_else(|| at(&format!("a derived citation is `<file>:<line>`, found {token:?}")))?;
        let number: u32 = line
            .split('-')
            .next()
            .unwrap_or(line)
            .parse()
            .map_err(|_| at(&format!("`{line}` is not a line number or a range")))?;
        if number < 1 {
            return Err(at("a line number starts at 1"));
        }
        if !root().join(path).exists() {
            return Err(at(&format!("derived from {path}, which is not in the tree")));
        }
        Kind::Derived
    } else {
        return Err(at(&format!(
            "{source:?} is none of `jar`, `recording` or `derived from`"
        )));
    };
    Ok(Cite { file: file.to_string(), line, kind, text: source.to_string() })
}

/// Every cite of one table, in the order it stands in the file.
fn cites_of(path: &Path) -> Result<Vec<Cite>, String> {
    let file = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let text = std::fs::read_to_string(path).map_err(|e| format!("{file}: {e}"))?;
    let versions = versions();
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if let Some(source) = line.strip_prefix("# source: ") {
            out.push(check(&file, index + 1, source.trim_end(), &versions)?);
        }
    }
    let first = text.lines().next().unwrap_or("");
    let head = first.strip_prefix("# source: ").ok_or_else(|| {
        format!(
            "{file}:1: its first line must be `# source: jar <version> <Class>.<member> \
             <first>-<last>`, `# source: recording <path>` or `# source: derived from \
             <file>:<line>`; found {first:?}"
        )
    })?;
    let head = check(&file, 1, head.trim_end(), &versions)?;
    assert_eq!(head.line, 1);
    assert_eq!(out.first().map(|c| c.line), Some(1), "{file}: the head cite is the first line");
    Ok(out)
}

/// A table without a cite is a table without evidence, and the message says which.
fn cites(path: &Path) -> Vec<Cite> {
    cites_of(path).unwrap_or_else(|message| panic!("{message}"))
}

fn tables() -> Vec<PathBuf> {
    let dir = data_dir();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("tests/data is readable")
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| matches!(path.extension().and_then(|e| e.to_str()), Some("tsv") | Some("txt")))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "{} holds no tables", dir.display());
    files
}

/// Every table and every cite it carries, checked.
fn sources() -> Vec<Cite> {
    tables().iter().flat_map(|path| cites(path)).collect()
}

fn heads() -> Vec<Cite> {
    tables()
        .iter()
        .map(|path| {
            let mut cites = cites(path);
            cites.remove(0)
        })
        .collect()
}

#[test]
fn every_table_names_its_source() {
    let sources = sources();
    let heads = heads();
    let count = |kind: Kind| heads.iter().filter(|c| c.kind == kind).count();
    // N as the tree stands. A new table with no header fails above; a deleted header fails here.
    assert_eq!(tables().len(), 98, "97 tables and the track gate");
    assert_eq!(
        (count(Kind::Jar), count(Kind::Recording), count(Kind::Derived)),
        (36, 2, 60),
        "tables by the kind of their head cite"
    );
    assert_eq!(sources.len(), 104, "98 tables, and six of them say a second source");
}

/// The header is the *first* line, not a paragraph somewhere below the data: that is what a parser
/// and a reader both see first. It is also the line a second cite is added under, never over.
#[test]
fn the_source_line_is_the_first_line() {
    for path in tables() {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(&path).expect("read");
        let head = cites(&path).remove(0);
        assert!(
            text.starts_with(&format!("# source: {}", head.text)),
            "{name}: the source line is not the file's first line"
        );
    }
}

/// The version in a jar cite is one the build knows, so a reader can find the artefact.
#[test]
fn a_jar_cite_names_a_version_the_manifest_knows() {
    let versions = versions();
    let jars: Vec<Cite> = sources().into_iter().filter(|c| c.kind == Kind::Jar).collect();
    assert!(jars.len() >= 30, "the jar cites are counted where they stand");
    for cite in jars {
        let version = cite.text.split_whitespace().nth(1).expect("a version");
        assert!(
            versions.iter().any(|known| known == version),
            "{}:{}: {version:?} is not in scripts/versions.json",
            cite.file,
            cite.line
        );
    }
}

/// The gate this file answers: a table that dresses a commit as a source fails, and the failure
/// names the file and the line. The two planted tables are the shapes the fleet actually wrote.
#[test]
fn a_planted_commit_hash_fails_with_the_file_and_the_line() {
    let dir = std::env::temp_dir().join(format!("provenance-planted-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let planted = [
        ("planted_port.tsv", "# source: jar mojang-26.2-server@ef3d04b0\nitem\t0\t1\n", "ef3d04b0"),
        ("planted_hash.tsv", "# source: jar 26.2 ItemEntity.tick 0-558\n# source: jar 26.2 ItemEntity.tick 0-558@9fc08428\n", "9fc08428"),
        ("planted_version.tsv", "# source: jar mojang-26.2-server ItemEntity.tick 0-558\n", "mojang-26.2-server"),
        ("planted_descending.tsv", "# source: jar 26.2 ItemEntity.tick 558-0\n", "descend"),
    ];
    for (name, text, needle) in planted {
        let path = dir.join(name);
        std::fs::write(&path, text).expect("write the planted table");
        let message = cites_of(&path).expect_err("a planted table must not pass");
        let names_file = message.contains(name);
        let names_line = message.contains(&format!("{name}:1")) || message.contains(&format!("{name}:2"));
        assert!(
            names_file && names_line,
            "the failure must name the file and the line: {message}"
        );
        let found = message.contains(needle)
            || (needle == "descend" && message.contains("descend"));
        assert!(found, "{name}: the failure must say what is wrong, said {message}");
    }
    let good = dir.join("planted_good.tsv");
    std::fs::write(&good, "# source: jar 26.2 ItemEntity.tick 0-558\nitem\t0\t1\n").expect("write");
    let cites = cites_of(&good).expect("a well-formed cite passes");
    assert_eq!(cites.len(), 1);
    assert_eq!(cites[0].kind, Kind::Jar);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A table whose rows came from the code it judges must say so rather than dress as a jar. The
/// crate's own port-era tables are `jar`; the ones a later lane transcribed out of an in-file
/// `#[cfg(test)]` module are `derived`, and every one of those is named here.
#[test]
fn the_derived_tables_are_the_ones_that_came_from_the_code() {
    let derived: Vec<String> = heads()
        .into_iter()
        .filter(|c| c.kind == Kind::Derived)
        .map(|c| format!("{} {}", c.file, c.text.split_whitespace().nth(2).unwrap_or("")))
        .collect();
    for name in ["blast.tsv", "fluid_flow.tsv", "growth.tsv", "items_law.tsv", "boat_mount.tsv"] {
        assert!(
            derived.iter().any(|d| d.starts_with(name)),
            "{name} is a transcription of the code it judges and must say `derived from`"
        );
    }
    assert_eq!(derived.len(), 60, "the derived row");
}

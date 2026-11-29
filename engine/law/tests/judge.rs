//! The judge lane: one test over the six folds the crate pins by rows.
//!
//! `data/judge.tsv` names, for each of the six folds the audit found judged only by in-file
//! tests, the table that holds its rows, the provenance of those rows, and whether this test
//! re-runs them. `values` folds are executed here row by row; `presence` folds already have a
//! runner elsewhere (`effect` and `elytra` in `tests/jar.rs`, `daylight` in the law's own
//! certificate test), so this test holds their table and their count instead of parsing them a
//! second time — a second parser would be a second copy of the same fact.
//!
//! Provenance vocabulary: `jar` (read off the game jar or its bytecode), `recording` (a stored
//! observation written by an oracle run against the server), `derived` (re-computed from the
//! Mojang expression by a second implementation, not from the law under test). Every tag ends in
//! the `file:line` the row came from.

use law::entity_contact::{push_pair, ContactEntity};
use law::{BoxWorld, PlayerState, Vec3};

const MANIFEST: &str = include_str!("data/judge.tsv");

/// Every table the manifest can name, so a renamed or deleted table fails at compile time.
fn table(name: &str) -> Option<&'static str> {
    Some(match name {
        "engine/law/tests/data/crowd.tsv" => include_str!("data/crowd.tsv"),
        "engine/law/tests/data/frost.tsv" => include_str!("data/frost.tsv"),
        "engine/law/tests/data/regen.tsv" => include_str!("data/regen.tsv"),
        "engine/law/tests/data/daylight.tsv" => include_str!("data/daylight.tsv"),
        "engine/law/tests/data/movement_wired.tsv" => include_str!("data/movement_wired.tsv"),
        "engine/law/tests/data/player_elytra_damage.tsv" => include_str!("data/player_elytra_damage.tsv"),
        _ => return None,
    })
}

fn rows(table: &'static str) -> impl Iterator<Item = (&'static str, usize)> {
    table.lines().enumerate()
        .filter(|(_, row)| !row.starts_with('#') && !row.trim().is_empty())
        .map(|(line, row)| (row, line + 1))
}

fn d64(s: &str) -> f64 { f64::from_bits(u64::from_str_radix(s, 16).unwrap()) }
fn f32b(s: &str) -> f32 { f32::from_bits(u32::from_str_radix(s, 16).unwrap()) }

/// The probe the jar oracle ran: `Oracle.java:35-52`. `a` is `this`, `b` is `other`, and the
/// mask is noPhysics(a,1 b,2) vehicle(a,4 b,8) pushable(a,16 b,32) sameVehicle(64).
fn crowd_pair(dx: f64, dz: f64, mask: u32) -> (ContactEntity, ContactEntity, bool) {
    let mut a = ContactEntity::player(Vec3::new(0.0, 8.0, 0.0), Vec3::new(0.125, -0.0, -0.375));
    let mut b = ContactEntity::player(Vec3::new(dx, -7.0, dz), Vec3::new(-0.75, 2.5, 0.25));
    a.no_physics = mask & 1 != 0;
    b.no_physics = mask & 2 != 0;
    a.vehicle = mask & 4 != 0;
    b.vehicle = mask & 8 != 0;
    a.pushable = mask & 16 != 0;
    b.pushable = mask & 32 != 0;
    (a, b, mask & 64 != 0)
}

/// The six folds, their tables, and their provenance. One loop: a fold that loses its table, its
/// count, or its provenance fails here, and the three `values` folds are re-run over their rows.
#[test]
fn the_six_folds_are_judged_by_rows() {
    let mut judged = 0usize;
    for (line, row) in MANIFEST.lines().enumerate() {
        if row.starts_with('#') || row.trim().is_empty() { continue; }
        let c: Vec<&str> = row.trim_end().split('\t').collect();
        assert_eq!(c.len(), 7, "judge.tsv:{}: seven columns", line + 1);
        let (fold, table_path, provenance, expected_rows, per_row, run, tag) =
            (c[0], c[1], c[2], c[3].parse::<usize>().unwrap(), c[4] == "1", c[5], c[6]);
        let body = table(table_path).unwrap_or_else(|| panic!("judge: {fold} names no known table ({table_path})"));
        let rows: Vec<(&str, usize)> = rows(body).filter(|(row, _)| tag == "-" || row.starts_with(tag)).collect();
        assert_eq!(rows.len(), expected_rows, "judge: {fold} row count in {table_path}");
        // The tag vocabulary, and the fact it names: every provenance ends in file:line.
        let kind = provenance.split(':').next().unwrap();
        assert!(matches!(kind, "jar" | "recording" | "derived"), "judge: {fold} provenance {provenance}");
        let source = provenance.rsplit(':').next().unwrap();
        assert!(source.parse::<u32>().is_ok(), "judge: {fold} provenance {provenance} names no line");
        let file = provenance.rsplitn(3, ':').nth(1).unwrap();
        assert!(std::path::Path::new(&format!("../../{file}")).exists() || std::path::Path::new(file).exists(),
            "judge: {fold} provenance file {file} does not exist");
        if per_row {
            for (row, at) in &rows {
                assert!(row.starts_with(kind), "judge: {fold} row at line {at} is not {kind}: {row}");
            }
        }
        match (fold, run) {
            ("crowd", "values") => for (row, at) in &rows {
                let f: Vec<&str> = row.split('\t').collect();
                assert_eq!(f.len(), 10, "crowd.tsv:{at}");
                let (mut a, mut b, same) = crowd_pair(d64(f[1]), d64(f[2]), f[3].parse().unwrap());
                push_pair(&mut a, &mut b, same);
                for (got, want, what) in [
                    (a.velocity.x, f[4], "a.x"), (a.velocity.y, f[5], "a.y"), (a.velocity.z, f[6], "a.z"),
                    (b.velocity.x, f[7], "b.x"), (b.velocity.y, f[8], "b.y"), (b.velocity.z, f[9], "b.z"),
                ] {
                    assert_eq!(got.to_bits(), d64(want).to_bits(), "crowd.tsv:{at} {what}");
                }
            },
            ("frost", "values") => for (row, at) in &rows {
                let f: Vec<&str> = row.split('\t').collect();
                assert_eq!(f.len(), 9, "frost.tsv:{at}");
                let bit = |s: &str| s.parse::<i32>().unwrap() != 0;
                let got = law::server_freeze_step(
                    f[1].parse().unwrap(), bit(f[2]), bit(f[3]), bit(f[4]), f[5].parse().unwrap());
                assert_eq!(got.0, f[6].parse::<i32>().unwrap(), "frost.tsv:{at} frozen");
                assert_eq!(got.1.map(f64::to_bits), if f[7] == "-" { None } else { Some(d64(f[7]).to_bits()) },
                    "frost.tsv:{at} speed modifier");
                assert_eq!(got.2.map(f32::to_bits), if f[8] == "-" { None } else { Some(f32b(f[8]).to_bits()) },
                    "frost.tsv:{at} freeze damage");
            },
            ("regen", "values") => for (row, at) in &rows {
                let f: Vec<&str> = row.split('\t').collect();
                assert_eq!(f.len(), 8, "regen.tsv:{at}");
                let mut s = PlayerState {
                    health: d64(f[2]) as f32, saturation: d64(f[3]) as f32, food_level: f[4].parse().unwrap(),
                    ..PlayerState::default()
                };
                let mut world = BoxWorld::default();
                world.difficulty = 0;
                world.natural_regeneration = true;
                law::tick_server_resources(&mut s, &world, f[1].parse().unwrap());
                assert_eq!(s.health.to_bits(), (d64(f[5]) as f32).to_bits(), "regen.tsv:{at} health");
                assert_eq!(s.saturation.to_bits(), (d64(f[6]) as f32).to_bits(), "regen.tsv:{at} saturation");
                assert_eq!(s.food_level, f[7].parse::<i32>().unwrap(), "regen.tsv:{at} food");
            },
            ("effect" | "elytra" | "daylight", "presence") => {}
            (fold, run) => panic!("judge: {fold} has no runner for {run}"),
        }
        judged += 1;
    }
    assert_eq!(judged, 6, "the six folds");
}

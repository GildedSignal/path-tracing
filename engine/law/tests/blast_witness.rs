//! `blast.tsv`: one burst at a point, and every row states its provenance.
//!
//! The rows are the generator's whole claim — the causes of a burst differ in `power`, `fire` and
//! `source` only, and what a body takes is the field (`exposure`) times the falloff (`damage`).
//! The table carries no comments, because `scripts/yardstick.sh` counts every non-blank line as a
//! witness row; the format lives here, where the parser is.
//!
//! Format (decimal inputs, bit-pattern expectations; the last field is always PROVENANCE):
//!
//! ```text
//! ROW   <name> <power f32> <fire 0|1> <source>                                  the row itself
//! SEES  <from x y z> <to x y z> <cells n> [x y z kind]* <reaches 0|1>          the ray it casts
//! FIELD <centre x y z> <min x y z> <max x y z> <cells n> [x y z kind]* <exposure f32>
//! CURVE <name> <dist_sqr f64> <exposure f32> <damage f32>                      the falloff
//! BODY  <name> <centre x y z> <feet x y z> <height> <cells n> [...] <damage f32>  the whole thing
//! ```
//!
//! `f64` is 16 hex digits, `f32` is 8; kinds are `full`, `water`, `slab` (a block's bottom half).
//! Provenance is `jar:<table>#<tag>` (measured on `server-26.2.jar` by the harness that table
//! names), `recording:<file>`, or `derived:<file>:<lines>` (reconstructed from this crate).
//!
//! One gap is written nowhere rather than invented: the creeper (power `3.0`, charged `6.0`, fire
//! false, source mob). No harness, dossier, recording or crate line in this tree carries its power,
//! so `Blast` has no `CREEPER` row and `Source::Mob` has no row yet.

use law::{blast, explosion::ExplosionProfile, Aabb, Block, BoxWorld, CollisionContext, Fluid, FluidKind, Vec3, World};

fn h32(text: &str) -> f32 { f32::from_bits(u32::from_str_radix(text, 16).unwrap()) }

fn burst(text: &str) -> blast::Blast {
    match text {
        "TNT" => blast::Blast::TNT,
        "BED" => blast::Blast::BED,
        "RESPAWN_ANCHOR" => blast::Blast::RESPAWN_ANCHOR,
        other => panic!("unknown burst {other}"),
    }
}

fn source(text: &str) -> blast::Source {
    match text {
        "tnt" => blast::Source::Tnt,
        "mob" => blast::Source::Mob,
        "block" => blast::Source::Block,
        other => panic!("unknown source {other}"),
    }
}

fn water() -> Block {
    Block { air: false, fluid: Fluid { kind: FluidKind::Water, height: 1.0, ..Fluid::default() }, ..Block::default() }
}

/// The bottom half of a block, as `Block::boxes` builds it.
fn slab() -> Block { Block::boxes(&[Aabb::new(0.0, 0.0, 0.0, 1.0, 0.5, 1.0)]) }

fn point(fields: &[&str], at: usize) -> Vec3 {
    Vec3::new(fields[at].parse().unwrap(), fields[at + 1].parse().unwrap(), fields[at + 2].parse().unwrap())
}

/// The cells a row names: a count, then `(x, y, z, kind)` each. Returns the world and the index of
/// the first field after the cells.
fn cells(fields: &[&str], at: usize) -> (BoxWorld, usize) {
    let count: usize = fields[at].parse().unwrap();
    let mut world = BoxWorld::default();
    let mut i = at + 1;
    for _ in 0..count {
        let pos: [i32; 3] = [fields[i].parse().unwrap(), fields[i + 1].parse().unwrap(), fields[i + 2].parse().unwrap()];
        world.set(pos, match fields[i + 3] {
            "full" => Block::full(),
            "water" => water(),
            "slab" => slab(),
            other => panic!("unknown cell kind {other}"),
        });
        i += 4;
    }
    (world, i)
}

#[test]
fn blast_rows() {
    let context = CollisionContext::empty(0.0);
    for (line, row) in include_str!("data/blast.tsv").lines().enumerate() {
        if row.trim().is_empty() || row.starts_with('#') { continue; }
        let fields: Vec<&str> = row.split_whitespace().collect();
        let provenance = *fields.last().unwrap();
        assert!(
            provenance.starts_with("jar:") || provenance.starts_with("recording:") || provenance.starts_with("derived:"),
            "row {line} states no provenance: {row}"
        );
        match fields[0] {
            // The row itself: a cause enters nothing but power, fire and source.
            "ROW" => {
                assert_eq!(fields.len(), 6, "row {line}");
                let blast = burst(fields[1]);
                assert_eq!(blast.power.to_bits(), u32::from_str_radix(fields[2], 16).unwrap(), "row {line} power");
                assert_eq!(blast.fire, fields[3] == "1", "row {line} fire");
                assert_eq!(blast.source, source(fields[4]), "row {line} source");
                // One profile for every cause that hurts a body: the crate's own TNT row at `power`.
                assert_eq!(blast.profile(), ExplosionProfile {
                    radius: blast.power,
                    damages_entities: true,
                    knockback_multiplier: 1.0,
                    zero_kb_for_flying_player: false,
                }, "row {line} profile");
                if fields[1] == "TNT" {
                    assert_eq!(blast.profile(), ExplosionProfile::tnt(), "row {line} is the pinned TNT profile");
                }
            }
            // The ray the field is built on: a fluid never blocks, a solid does, a target inside a
            // solid is a hit, and a slab's own box decides (under it blocks, over it does not).
            "SEES" => {
                let (from, to) = (point(&fields, 1), point(&fields, 4));
                let (world, at) = cells(&fields, 7);
                assert_eq!(at + 2, fields.len(), "row {line} field count");
                let reaches = blast::misses(from, to, |p| world.collision_shape(p, context));
                assert_eq!(reaches, fields[at] == "1", "row {line} sees: {row}");
            }
            // The field alone: the share of the body's sample rays that reach the point.
            "FIELD" => {
                let (centre, lo, hi) = (point(&fields, 1), point(&fields, 4), point(&fields, 7));
                let body = Aabb::new(lo.x, lo.y, lo.z, hi.x, hi.y, hi.z);
                let (world, at) = cells(&fields, 10);
                assert_eq!(at + 2, fields.len(), "row {line} field count");
                let exposure = blast::exposure_in(centre, body, &world, context);
                assert_eq!(exposure.to_bits(), h32(fields[at]).to_bits(), "row {line} exposure: {row}");
            }
            // The falloff alone: what the cause contributes is `power` and nothing else.
            "CURVE" => {
                assert_eq!(fields.len(), 6, "row {line}");
                let dist_sqr = f64::from_bits(u64::from_str_radix(fields[2], 16).unwrap());
                let damage = blast::damage(burst(fields[1]), dist_sqr, h32(fields[3]));
                assert_eq!(damage.to_bits(), h32(fields[4]).to_bits(), "row {line} damage: {row}");
            }
            // The whole behaviour: a burst at a point, a body, and the world between them.
            "BODY" => {
                let (centre, feet) = (point(&fields, 2), point(&fields, 5));
                let height: f32 = fields[8].parse().unwrap();
                let (world, at) = cells(&fields, 9);
                assert_eq!(at + 2, fields.len(), "row {line} field count");
                let body = Aabb::player(feet, height);
                let exposure = blast::exposure_in(centre, body, &world, context);
                let dist_sqr = feet.minus(centre).length_sqr();
                let damage = blast::damage(burst(fields[1]), dist_sqr, exposure);
                assert_eq!(damage.to_bits(), h32(fields[at]).to_bits(), "row {line} damage: {row}");
            }
            other => panic!("row {line}: unknown kind {other}"),
        }
    }
}

/// The row count of every table this file judges. The loops above pin the values of each row;
/// this pins the set of rows itself, so deleting a row fails the build. N is the table as it stands.
#[test]
fn table_row_counts() {
    assert_eq!(rows_of(include_str!("data/blast.tsv")), 21, "data/blast.tsv");
}

/// Data rows: not blank, not a comment.
fn rows_of(text: &str) -> usize {
    text.lines().filter(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty()).count()
}

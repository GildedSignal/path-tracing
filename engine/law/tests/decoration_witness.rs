//! The decoration witness: an item frame's box, step and signal, and an armour stand's box and aim.
//!
//! Every row of `data/decoration.tsv` is one observation and carries its provenance in its last
//! column: `jar:<Class>.<method>@<first>-<last>` is that bytecode range of the 26.2 server
//! artefact, evaluated for the row's inputs. A row without provenance, or a kind this file does not
//! know, fails.
#[path = "support/walk.rs"]
mod walk;

use law::decoration::{self, FRAME_BACKING, FRAME_DEPTH, FRAME_ROTATIONS, FRAME_SIDE};
use law::neighbor::Direction;
use law::{Aabb, Vec3};

fn number(field: &str) -> i32 {
    field.parse().unwrap_or_else(|_| panic!("decoration row field {field:?} is not a number"))
}

fn decimal(field: &str) -> f64 {
    field.parse().unwrap_or_else(|_| panic!("decoration row field {field:?} is not a decimal"))
}

fn flag(field: &str) -> bool {
    match field {
        "0" => false,
        "1" => true,
        other => panic!("decoration row flag {other:?} is not 0 or 1"),
    }
}

fn facing(word: &str) -> Direction {
    match word {
        "down" => Direction::Down,
        "up" => Direction::Up,
        "north" => Direction::North,
        "south" => Direction::South,
        "west" => Direction::West,
        "east" => Direction::East,
        other => panic!("unknown facing {other:?}"),
    }
}

fn provenance(token: &str, row: &str) {
    assert!(
        token.starts_with("jar:") || token.starts_with("derived:") || token.starts_with("recording:"),
        "row has no provenance: {row}"
    );
}

#[test]
fn decoration_rows_hold() {
    let mut rows = 0usize;
    let mut kinds = [0usize; 8];
    for row in walk::rows!("data/decoration.tsv", kinds) {
        let f = row.fields();
        let at = format!("{row:?}");
        provenance(f.last().copied().unwrap_or(""), &at);
        rows += 1;
        match f[0] {
            // FRAMEBOX <centre xyz> <facing> <side> <min xyz> <max xyz>
            "FRAMEBOX" => {
                kinds[0] += 1;
                let centre = Vec3::new(decimal(f[1]), decimal(f[2]), decimal(f[3]));
                let seen = decoration::frame_box(centre, facing(f[4]), decimal(f[5]) as f32);
                let want = Aabb::new(
                    decimal(f[6]),
                    decimal(f[7]),
                    decimal(f[8]),
                    decimal(f[9]),
                    decimal(f[10]),
                    decimal(f[11]),
                );
                assert_eq!(seen, want, "{at}");
                // The frame hangs off its cell's centre toward the support, one step along its own
                // facing, and the thin axis is the facing's.
                assert_eq!(seen.min.get(facing(f[4]).axis()), seen.max.get(facing(f[4]).axis()) - FRAME_DEPTH as f64, "{at}: the depth");
            }
            // ROTATE <step> <rotation>
            "ROTATE" => {
                kinds[1] += 1;
                assert_eq!(decoration::frame_rotation(number(f[1])), number(f[2]), "{at}");
            }
            // SIGNAL <item empty> <step> <signal>
            "SIGNAL" => {
                kinds[2] += 1;
                assert_eq!(decoration::frame_signal(flag(f[1]), number(f[2])), number(f[3]), "{at}");
            }
            // SURVIVES <fixed> <pop box free> <support solid> <support diode> <horizontal> <coexist> <survives>
            "SURVIVES" => {
                kinds[3] += 1;
                assert_eq!(
                    decoration::frame_survives(flag(f[1]), flag(f[2]), flag(f[3]), flag(f[4]), flag(f[5]), flag(f[6])),
                    flag(f[7]),
                    "{at}"
                );
            }
            // YAW <aim> <yaw out>
            "YAW" => {
                kinds[4] += 1;
                let out = decoration::stand_yaw(decimal(f[1]) as f32);
                assert_eq!(out, decimal(f[2]) as f32, "{at}");
                assert_eq!(out % decoration::STAND_AIM_STEP, 0.0, "{at}: the aim lands on a step");
            }
            // SIZE <marker> <small> <width> <height> <eye height>
            "SIZE" => {
                kinds[5] += 1;
                let (w, h, eye) = decoration::stand_size(flag(f[1]), flag(f[2]));
                // The jar's constants are `f32`; the widening is the caller's, so the row is read back
                // as `f32` and compared with `==`.
                assert_eq!(
                    (w, h, eye),
                    (decimal(f[3]) as f32, decimal(f[4]) as f32, decimal(f[5]) as f32),
                    "{at}"
                );
            }
            // GATE <no collision> <no entities> <places>
            "GATE" => {
                kinds[6] += 1;
                assert_eq!(
                    decoration::stand_placement_gate(flag(f[1]), flag(f[2])),
                    flag(f[3]),
                    "{at}"
                );
            }
            // COUNTS <frame depth> <frame side> <frame rotations> <frame backing>
            "COUNTS" => {
                kinds[7] += 1;
                assert_eq!(FRAME_DEPTH as f64, decimal(f[1]), "{at}");
                assert_eq!(FRAME_SIDE as f64, decimal(f[2]), "{at}");
                assert_eq!(FRAME_ROTATIONS, number(f[3]), "{at}");
                assert_eq!(FRAME_BACKING, decimal(f[4]), "{at}");
            }
            other => panic!("{at}: unknown row kind {other}"),
        }
    }
    assert_eq!(rows, 32, "expected all 32 decoration rows executed");
    assert!(kinds.iter().all(|&seen| seen > 0), "a row kind was never exercised: {kinds:?}");
}

/// The two boxes the stand's three flags make, and the box a marker does not have.
#[test]
fn a_stand_keeps_its_box_and_a_marker_has_none() {
    let base = Vec3::new(0.5, 64.0, 0.5);
    let large = decoration::stand_box(base, false, false);
    assert_eq!((large.min.y, large.max.y), (64.0, 64.0 + 1.975f32 as f64));
    assert_eq!((large.min.x, large.max.x), (0.25, 0.75));
    let small = decoration::stand_box(base, false, true);
    assert_eq!((small.max.y - small.min.y) as f32, decoration::STAND_HEIGHT * decoration::STAND_SMALL_SCALE);
    let marker = decoration::stand_box(base, true, false);
    assert_eq!(marker.min, marker.max, "a marker's box is a point");
    // An item frame's thin axis is the facing's: two frames on the same cell face different ways.
    let north = decoration::frame_box(base, Direction::North, decoration::FRAME_SIDE);
    let east = decoration::frame_box(base, Direction::East, decoration::FRAME_SIDE);
    assert!((north.max.z - north.min.z) < (north.max.x - north.min.x));
    assert!((east.max.x - east.min.x) < (east.max.z - east.min.z));
}

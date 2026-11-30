//! The experience-orb witness: the ladder an award is cut on, the body, and the four things an orb
//! can do.
//!
//! Every row of `data/experience.tsv` is one observation and carries its provenance in its last
//! column: `jar:<Class>.<method>@<first>-<last>` is that bytecode range of the 26.2 server
//! artefact, evaluated for the row's inputs; `derived:` names the law whose composition of those
//! constants the row pins. A row without provenance, or a kind this file does not know, fails.
#[path = "support/walk.rs"]
mod walk;

use law::experience::{
    self, Exit, Follow, Orb, EXPERIENCE_LADDER, LIFETIME,
};
use law::Vec3;

fn number(field: &str) -> i32 {
    field.parse().unwrap_or_else(|_| panic!("experience row field {field:?} is not a number"))
}

fn decimal(field: &str) -> f64 {
    field.parse().unwrap_or_else(|_| panic!("experience row field {field:?} is not a decimal"))
}

fn bits(field: &str) -> u64 {
    u64::from_str_radix(field, 16).unwrap_or_else(|_| panic!("experience row field {field:?} is not hex"))
}

fn flag(field: &str) -> bool {
    match field {
        "0" => false,
        "1" => true,
        other => panic!("experience row flag {other:?} is not 0 or 1"),
    }
}

fn provenance(token: &str, row: &str) {
    assert!(
        token.starts_with("jar:") || token.starts_with("derived:") || token.starts_with("recording:"),
        "row has no provenance: {row}"
    );
}

/// The world an orb's rows are read in: nothing at all, so its move is its own velocity and the drag
/// takes the friction of air (1).
fn empty() -> law::BoxWorld {
    law::BoxWorld::default()
}


#[test]
fn experience_rows_hold() {
    let mut rows = 0usize;
    let mut kinds = [0usize; 12];
    for row in walk::rows!("data/experience.tsv", kinds) {
        let f = row.fields();
        let at = format!("{row:?}");
        provenance(f.last().copied().unwrap_or(""), &at);
        rows += 1;
        match f[0] {
            // VALUE <points> <rung>
            "VALUE" => {
                kinds[0] += 1;
                assert_eq!(experience::experience_value(number(f[1])), number(f[2]), "{at}");
            }
            // SPLIT <points> <rung,rung,...>
            "SPLIT" => {
                kinds[1] += 1;
                let expected: Vec<i32> = if f[2] == "-" {
                    Vec::new()
                } else {
                    f[2].split(',').map(|piece| number(piece)).collect()
                };
                assert_eq!(experience::split_award(number(f[1])), expected, "{at}");
                // The pieces are the ladder's own rungs, and they sum to the award exactly.
                assert!(expected.iter().all(|piece| EXPERIENCE_LADDER.contains(piece)), "{at}: a rung");
                assert_eq!(expected.iter().sum::<i32>(), number(f[1]), "{at}: cut, not rounded");
            }
            // CANMERGE <own id> <own value> <other id> <other value> <other removed> <can merge>
            "CANMERGE" => {
                kinds[2] += 1;
                assert_eq!(
                    experience::can_merge(number(f[1]), number(f[2]), number(f[3]), number(f[4]), flag(f[5])),
                    flag(f[6]),
                    "{at}"
                );
            }
            // MERGE <count> <age> <other count> <other age> <count out> <age out>
            "MERGE" => {
                kinds[3] += 1;
                assert_eq!(
                    experience::merge(number(f[1]), number(f[2]), number(f[3]), number(f[4])),
                    (number(f[5]), number(f[6])),
                    "{at}"
                );
            }
            // COLLECT <take xp delay> <collects>
            "COLLECT" => {
                kinds[4] += 1;
                assert_eq!(experience::collects(number(f[1])), flag(f[2]), "{at}");
                assert_eq!(experience::TAKE_XP_DELAY, 2, "{at}");
            }
            // TAKEN <count> <count out> <discard>
            "TAKEN" => {
                kinds[5] += 1;
                assert_eq!(experience::collected(number(f[1])), (number(f[2]), flag(f[3])), "{at}");
            }
            // SCAN <tick count> <scans>
            "SCAN" => {
                kinds[6] += 1;
                assert_eq!(experience::scan_due(number(f[1])), flag(f[2]), "{at}");
            }
            // PULL <orb xyz> <player xyz> <eye height> <vx bits> <vy bits> <vz bits>
            "PULL" => {
                kinds[7] += 1;
                let orb = Vec3::new(decimal(f[1]), decimal(f[2]), decimal(f[3]));
                let player = Follow {
                    pos: Vec3::new(decimal(f[4]), decimal(f[5]), decimal(f[6])),
                    eye_height: decimal(f[7]) as f32,
                };
                let pull = experience::follow_pull(orb, player);
                assert_eq!(
                    (pull.x.to_bits(), pull.y.to_bits(), pull.z.to_bits()),
                    (bits(f[8]), bits(f[9]), bits(f[10])),
                    "{at}"
                );
                // The pull is toward the player's centre, never past it: the divisor is the whole
                // radius, so an orb at the edge gets nothing.
                assert!(pull.length_sqr() > 0.0 && pull.length_sqr() < 1.0, "{at}");
            }
            // BODY <tick> <vx bits> <vy bits> <vz bits>
            "BODY" => {
                kinds[8] += 1;
                let world = empty();
                let mut orb = Orb::new(Vec3::new(0.5, 70.0, 0.5), Vec3::new(0.4, 0.5, -0.2), 5, 1);
                for _ in 0..number(f[1]) {
                    assert_eq!(
                        experience::tick(&world, &mut orb, false, false, None, [0.0; 4]),
                        Exit::Running,
                        "{at}"
                    );
                }
            }
            // WATER <vx bits> <vy bits> <vz bits> <vx out bits> <vy out bits> <vz out bits>
            "WATER" => {
                kinds[9] += 1;
                let start = Vec3::new(
                    f64::from_bits(bits(f[1])),
                    f64::from_bits(bits(f[2])),
                    f64::from_bits(bits(f[3])),
                );
                let world = empty();
                let mut orb = Orb::new(Vec3::new(0.5, 62.0, 0.5), start, 5, 1);
                experience::tick(&world, &mut orb, true, false, None, [0.0; 4]);
                assert_eq!(orb.vel.x.to_bits(), bits(f[4]), "{at} vx");
                assert_eq!(orb.vel.y.to_bits(), bits(f[5]), "{at} vy");
                assert_eq!(orb.vel.z.to_bits(), bits(f[6]), "{at} vz");
            }
            // DRAG <on ground> <friction bits> <factor bits>
            "DRAG" => {
                kinds[10] += 1;
                let friction = f32::from_bits(bits(f[2]) as u32);
                assert_eq!(
                    experience::ORB.whole_drag(flag(f[1]), friction).to_bits(),
                    bits(f[3]),
                    "{at}"
                );
            }
            // CONSTS <life> <scan period> <merge distance bits> <follow dist bits> <take delay> <lava lift bits> <bounce bits> <gravity bits> <air drag bits>
            "CONSTS" => {
                kinds[11] += 1;
                assert_eq!(LIFETIME, number(f[1]), "{at}");
                assert_eq!(experience::ENTITY_SCAN_PERIOD, number(f[2]), "{at}");
                assert_eq!(experience::ORB_MERGE_DISTANCE.to_bits(), bits(f[3]), "{at}");
                assert_eq!(experience::MAX_FOLLOW_DIST.to_bits(), bits(f[4]), "{at}");
                assert_eq!(experience::TAKE_XP_DELAY, number(f[5]), "{at}");
                assert_eq!(experience::LAVA_LIFT.to_bits(), bits(f[6]), "{at}");
                assert_eq!(experience::GROUND_BOUNCE.to_bits(), bits(f[7]), "{at}");
                assert_eq!(experience::ORB.gravity.to_bits(), bits(f[8]), "{at}");
                assert_eq!(experience::ORB.air_drag.to_bits(), bits(f[9]) as u32, "{at}");
            }
            other => panic!("{at}: unknown row kind {other}"),
        }
    }
    assert_eq!(rows, 41, "expected all 41 experience rows executed");
    assert!(kinds.iter().all(|&seen| seen > 0), "a row kind was never exercised: {kinds:?}");
}

/// The two facts an orb's life is: it never outlives its `age`, and a landing harder than its own
/// gravity rebounds by four tenths of the fall it had.
#[test]
fn the_orb_despawns_and_rebounds() {
    let mut world = law::BoxWorld::default();
    world.fill([-4, 63, -4], [4, 63, 4], law::Block::full());
    let mut orb = Orb::new(Vec3::new(0.5, 66.0, 0.5), Vec3::new(0.0, -2.0, 0.0), 5, 1);
    let mut landed = false;
    for _ in 0..8 {
        let before = orb.vel.y;
        experience::tick(&world, &mut orb, false, false, None, [0.0; 4]);
        if orb.on_ground && before < -experience::ORB.gravity {
            landed = true;
            // `-dy * 0.4`, with `dy` the velocity the move used: after gravity, before the drag.
            assert_eq!(orb.vel.y.to_bits(), (-(before - experience::ORB.gravity) * experience::GROUND_BOUNCE).to_bits());
            break;
        }
    }
    assert!(landed, "the orb reaches the floor of the box world");

    let mut old = Orb::new(Vec3::new(0.5, 70.0, 0.5), Vec3::default(), 1, 1);
    old.age = LIFETIME - 1;
    assert_eq!(experience::tick(&empty(), &mut old, false, false, None, [0.0; 4]), Exit::Despawn);
    assert_eq!(old.age, LIFETIME);
}

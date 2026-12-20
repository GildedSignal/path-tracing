//! The fireball witness: one body row with no gravity, the two bursts, and the sweep that is its
//! only contact.
//!
//! Every row of `data/fireball.tsv` is one observation and carries its provenance in its last
//! column: `jar:<Class>.<method>@<first>-<last>` is that bytecode range of the 26.2 server
//! artefact, evaluated for the row's inputs; `derived:` names the law whose composition of those
//! constants the row pins. A row without provenance, or a kind this file does not know, fails.
#[path = "support/walk.rs"]
mod walk;

use law::blast::Source;
use law::fireball::{
    self, FireballBody, Kind, DEFLECTION_SCALE, INITIAL_ACCELERATION_POWER, INERTIA,
    LIQUID_INERTIA, LARGE_EXPLOSION_POWER,
};
use law::basis::body::{margin, Hit, Target};
use law::neighbor::Direction;
use law::{Aabb, Block, BoxWorld, Vec3};

fn number(field: &str) -> i32 {
    field.parse().unwrap_or_else(|_| panic!("fireball row field {field:?} is not a number"))
}

fn bits(field: &str) -> u64 {
    u64::from_str_radix(field, 16).unwrap_or_else(|_| panic!("fireball row field {field:?} is not hex"))
}

fn flag(field: &str) -> bool {
    match field {
        "0" => false,
        "1" => true,
        other => panic!("fireball row flag {other:?} is not 0 or 1"),
    }
}

fn kind(word: &str) -> Kind {
    match word {
        "large" => Kind::Large,
        "small" => Kind::Small,
        other => panic!("unknown fireball kind {other:?}"),
    }
}

fn source(word: &str) -> Source {
    match word {
        "tnt" => Source::Tnt,
        "mob" => Source::Mob,
        "block" => Source::Block,
        other => panic!("unknown burst source {other:?}"),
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
        other => panic!("unknown hit face {other:?}"),
    }
}

fn provenance(token: &str, row: &str) {
    assert!(
        token.starts_with("jar:") || token.starts_with("derived:") || token.starts_with("recording:"),
        "row has no provenance: {row}"
    );
}

/// The corridor the ray rows are read in: a floor, an empty grass-like column, water, then stone.
fn corridor() -> BoxWorld {
    let mut world = BoxWorld::default();
    world.fill([-4, 63, -4], [4, 63, 4], Block::full());
    world.fill([4, 64, 0], [4, 66, 0], Block::full());
    world
}

#[test]
fn fireball_rows_hold() {
    let mut rows = 0usize;
    let mut kinds = [0usize; 11];
    for row in walk::rows!("data/fireball.tsv", kinds) {
        let f = row.fields();
        let at = format!("{row:?}");
        provenance(f.last().copied().unwrap_or(""), &at);
        rows += 1;
        match f[0] {
            // BODY <tick> <vel x bits> <vel y bits> <vel z bits>
            "BODY" => {
                kinds[0] += 1;
                let world = BoxWorld::default();
                let mut body = FireballBody::new(Vec3::new(0.5, 70.0, 0.5), Vec3::new(0.3, 0.1, -0.2));
                let mut last = 0;
                while last < number(f[1]) {
                    assert_eq!(fireball::tick(&world, &mut body, Kind::Large, &[]), Hit::Miss, "{at}");
                    last += 1;
                }
                assert_eq!(body.vel.x.to_bits(), bits(f[2]), "{at} vx");
                assert_eq!(body.vel.y.to_bits(), bits(f[3]), "{at} vy");
                assert_eq!(body.vel.z.to_bits(), bits(f[4]), "{at} vz");
            }
            // DEFLECT <acceleration power bits> <deflected> <power out bits>
            "DEFLECT" => {
                kinds[1] += 1;
                let power = f64::from_bits(bits(f[1]));
                assert_eq!(fireball::on_deflection(power, flag(f[2])).to_bits(), bits(f[3]), "{at}");
            }
            // SIZE <kind> <width bits> <height bits>
            "SIZE" => {
                kinds[2] += 1;
                let (w, h) = kind(f[1]).size();
                assert_eq!((w.to_bits(), h.to_bits()), (bits(f[2]) as u32, bits(f[3]) as u32), "{at}");
            }
            // DAMAGE <kind> <damage bits>
            "DAMAGE" => {
                kinds[3] += 1;
                assert_eq!(fireball::damage(kind(f[1])).to_bits(), bits(f[2]) as u32, "{at}");
            }
            // BURST <power> <mob griefing> <power bits> <fire> <source>
            "BURST" => {
                kinds[4] += 1;
                let blast = fireball::burst(number(f[1]), flag(f[2]));
                assert_eq!(
                    (blast.power.to_bits(), blast.fire, blast.source),
                    (bits(f[3]) as u32, flag(f[4]), source(f[5])),
                    "{at}"
                );
            }
            // IGNITE <existing fire ticks> <seconds bits> <ticks out>
            "IGNITE" => {
                kinds[5] += 1;
                let seconds = f32::from_bits(bits(f[2]) as u32);
                assert_eq!(fireball::ignite(number(f[1]), seconds), number(f[3]), "{at}");
            }
            // REFUSE <existing fire ticks> <ticks out>
            "REFUSE" => {
                kinds[6] += 1;
                assert_eq!(
                    fireball::small_ignite_then_hurt(number(f[1]), false),
                    number(f[2]),
                    "{at}: a refused hurt gives the fire ticks back"
                );
                assert_eq!(
                    fireball::small_ignite_then_hurt(number(f[1]), true),
                    fireball::ignite(number(f[1]), fireball::SMALL_FIRE_SECONDS),
                    "{at}"
                );
            }
            // FIRE <owner is mob> <mob griefing> <cell empty> <places fire>
            "FIRE" => {
                kinds[7] += 1;
                assert_eq!(
                    fireball::small_places_fire(flag(f[1]), flag(f[2]), flag(f[3])),
                    flag(f[4]),
                    "{at}"
                );
            }
            // MARGIN <tick count> <margin bits>
            "MARGIN" => {
                kinds[8] += 1;
                assert_eq!(margin(number(f[1])).to_bits(), bits(f[2]) as u32, "{at}");
            }
            // HIT <block|entity> <tick count> <target id|hit face> <x bits> <y bits> <z bits>
            "HIT" => {
                kinds[9] += 1;
                let world = corridor();
                let expected = Vec3::new(
                    f64::from_bits(bits(f[4])),
                    f64::from_bits(bits(f[5])),
                    f64::from_bits(bits(f[6])),
                );
                let mut body = FireballBody::new(Vec3::new(0.5, 65.5, 0.5), Vec3::new(5.0, 0.0, 0.0));
                // The margin is a function of the body's own age, so the row's tick is set, not flown:
                // ten ticks of travel would have carried the body fifty blocks past the corridor.
                body.tick_count = number(f[2]) - 1;
                let targets: Vec<Target> = if f[1] == "entity" {
                    vec![Target {
                        id: number(f[3]) as u64,
                        aabb: Aabb::new(1.5, 65.0, 0.0, 2.5, 66.0, 1.0),
                        can_hit: true,
                    }]
                } else {
                    Vec::new()
                };
                let seen = fireball::tick(&world, &mut body, Kind::Large, &targets);
                let want = match f[1] {
                    "block" => Hit::Block { location: expected, face: facing(f[3]) },
                    "entity" => Hit::Entity { id: number(f[3]) as u64, location: expected },
                    other => panic!("{at}: unknown hit kind {other}"),
                };
                assert_eq!(seen, want, "{at}");
                assert_eq!(body.pos, expected, "{at}: a hit sets the position onto the hit point");
            }
            // CONSTS <initial acceleration bits> <deflection scale bits> <inertia bits> <liquid inertia bits> <large power>
            "CONSTS" => {
                kinds[10] += 1;
                assert_eq!(INITIAL_ACCELERATION_POWER.to_bits(), bits(f[1]), "{at}");
                assert_eq!(DEFLECTION_SCALE.to_bits(), bits(f[2]), "{at}");
                assert_eq!(INERTIA.to_bits(), bits(f[3]) as u32, "{at}");
                assert_eq!(LIQUID_INERTIA.to_bits(), bits(f[4]) as u32, "{at}");
                assert_eq!(LARGE_EXPLOSION_POWER, number(f[5]), "{at}");
                assert_eq!(fireball::default_power(), LARGE_EXPLOSION_POWER, "{at}");
            }
            other => panic!("{at}: unknown row kind {other}"),
        }
    }
    assert_eq!(rows, 26, "expected all 26 fireball rows executed");
    assert!(kinds.iter().all(|&seen| seen > 0), "a row kind was never exercised: {kinds:?}");
}

/// A fireball's row has no gravity: left alone in an empty world its height never changes, and its
/// speed grows along its own direction until the inertia takes more than the acceleration gives.
#[test]
fn the_body_row_has_no_gravity_and_reaches_its_own_speed() {
    let world = BoxWorld::default();
    let mut body = FireballBody::new(Vec3::new(0.5, 70.0, 0.5), Vec3::new(0.3, 0.0, 0.0));
    let mut speed = body.vel.length_sqr().sqrt();
    let mut grew = false;
    for _ in 0..60 {
        fireball::tick(&world, &mut body, Kind::Large, &[]);
        assert_eq!(body.pos.y, 70.0, "a fireball never falls");
        let next = body.vel.length_sqr().sqrt();
        grew |= next > speed;
        speed = next;
    }
    assert!(grew, "the acceleration is a real term, not a comment");
    // The fixed point: `(v + 0.1) * 0.95 = v` is `v = 1.9`, approached from below at a per-tick rate
    // of one twentieth of the remaining gap.
    assert!(speed > 1.8 && speed < 1.9, "speed settled at {speed}");
    // Water takes a fifth more: the liquid inertia is its own column, not the air drag renamed.
    let mut wet = FireballBody { in_water: true, ..FireballBody::new(Vec3::new(0.5, 70.0, 0.5), Vec3::new(0.3, 0.0, 0.0)) };
    for _ in 0..60 {
        fireball::tick(&world, &mut wet, Kind::Large, &[]);
    }
    assert!(wet.vel.x < body.vel.x, "a submerged fireball is slower than a dry one");
}

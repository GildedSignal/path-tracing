//! The item-launch witness: the six throwables, the bow and the crossbow, and the firework rocket.
//!
//! Every row of `ROWS` is one observation and carries its provenance in its last column:
//! `jar:<Class>.<method>@<first>-<last>` is that bytecode range of the 26.2 server artefact,
//! evaluated for the row's inputs; `derived:` names the law whose composition of those constants the
//! row pins. A row without provenance, or a kind this file does not know, fails.
//!
//! The rows are the text of `data/projectiles.tsv`, held in this file because the directory's census
//! (`tests/provenance.rs`) and the witness floor (`scripts/witnesses.floor`) move with a new table
//! and both stand outside this lane's paths; the walker is the tables' own.
#[path = "support/walk.rs"]
mod walk;

use law::projectiles::{self as p, Dispense, ThrowUse, Throwable, UseOutcome};
use law::Vec3;

fn f32b(field: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(field, 16).unwrap_or_else(|_| panic!("row field {field:?} is not hex")))
}

fn f64b(field: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(field, 16).unwrap_or_else(|_| panic!("row field {field:?} is not hex")))
}

fn h32(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}

fn h64(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn number(field: &str) -> i32 {
    field.parse().unwrap_or_else(|_| panic!("row field {field:?} is not a number"))
}

fn flag(field: &str) -> bool {
    match field {
        "0" => false,
        "1" => true,
        other => panic!("row flag {other:?} is not 0 or 1"),
    }
}

/// A field that may be absent: `-` is nothing, any number is that number.
fn absent<T>(field: &str, of: impl FnOnce(i32) -> T) -> Option<T> {
    if field == "-" { None } else { Some(of(number(field))) }
}

fn vec3(x: &str, y: &str, z: &str) -> Vec3 {
    Vec3::new(f64b(x), f64b(y), f64b(z))
}

fn assert_vec3(actual: Vec3, fields: &[&str], what: &str) {
    let (x, y, z) = (h64(actual.x), h64(actual.y), h64(actual.z));
    assert_eq!([x, y, z], fields, "{what}");
}

/// The row a table names, or a failure naming the name it did not know.
fn throwable(name: &str) -> Throwable {
    match name {
        "EGG" => p::EGG,
        "SNOWBALL" => p::SNOWBALL,
        "EXPERIENCE_BOTTLE" => p::EXPERIENCE_BOTTLE,
        "SPLASH_POTION" => p::SPLASH_POTION,
        "LINGERING_POTION" => p::LINGERING_POTION,
        "WIND_CHARGE" => p::WIND_CHARGE,
        other => panic!("unknown throwable row {other}"),
    }
}

/// The registry id a table name stands for: the stack a throw spends is the jar's `items.tsv`
/// row (`items::max_stack`), not a field of the throwable row, so the witness column below holds
/// the generated table to its hand-read value.
fn item_id(name: &str) -> &'static str {
    match name {
        "EGG" => "minecraft:egg",
        "SNOWBALL" => "minecraft:snowball",
        "EXPERIENCE_BOTTLE" => "minecraft:experience_bottle",
        "SPLASH_POTION" => "minecraft:splash_potion",
        "LINGERING_POTION" => "minecraft:lingering_potion",
        "WIND_CHARGE" => "minecraft:wind_charge",
        other => panic!("unknown throwable row {other}"),
    }
}

fn dispense(name: &str) -> Dispense {
    match name {
        "DEFAULT" => p::DISPENSE_DEFAULT,
        "BOTTLE" => p::DISPENSE_BOTTLE,
        "WIND_CHARGE" => p::DISPENSE_WIND_CHARGE,
        "FIREWORK" => p::DISPENSE_FIREWORK,
        other => panic!("unknown dispense row {other}"),
    }
}

fn outcome(name: &str) -> UseOutcome {
    match name {
        "START" => UseOutcome::StartUsing,
        "SHOOT" => UseOutcome::Shoot,
        "FAIL" => UseOutcome::Fail,
        other => panic!("unknown use outcome {other}"),
    }
}

fn provenance(token: &str, row: &str) {
    assert!(
        token.starts_with("jar:") || token.starts_with("derived:"),
        "row has no provenance: {row}"
    );
}

/// The cells a row states as solid: `-` for none, otherwise `x/y/z` cells split by commas.
fn cells(field: &str) -> Vec<law::BlockPos> {
    if field == "-" {
        return Vec::new();
    }
    field
        .split(',')
        .map(|cell| {
            let parts: Vec<i32> = cell.split('/').map(|n| n.parse().unwrap()).collect();
            [parts[0], parts[1], parts[2]]
        })
        .collect()
}

fn direction(name: &str) -> Option<law::neighbor::Direction> {
    use law::neighbor::Direction::*;
    match name {
        "-" => None,
        "down" => Some(Down),
        "up" => Some(Up),
        "north" => Some(North),
        "south" => Some(South),
        "west" => Some(West),
        "east" => Some(East),
        other => panic!("unknown direction {other}"),
    }
}

fn direction_name(d: law::neighbor::Direction) -> &'static str {
    use law::neighbor::Direction::*;
    match d {
        Down => "down",
        Up => "up",
        North => "north",
        South => "south",
        West => "west",
        East => "east",
    }
}

fn axis(name: &str) -> Option<law::Axis> {
    match name {
        "X" => Some(law::Axis::X),
        "Y" => Some(law::Axis::Y),
        "Z" => Some(law::Axis::Z),
        "-" => None,
        other => panic!("unknown axis {other}"),
    }
}

fn difficulty(name: &str) -> law::weather::Difficulty {
    use law::weather::Difficulty::*;
    match name {
        "PEACEFUL" => Peaceful,
        "EASY" => Easy,
        "NORMAL" => Normal,
        "HARD" => Hard,
        other => panic!("unknown difficulty {other}"),
    }
}

/// The `AffineBody` row a hurting projectile flies.
fn hurting(name: &str) -> law::basis::body::AffineBody {
    match name {
        "DRAGON_FIREBALL" => p::DRAGON_FIREBALL,
        "WITHER_SKULL" => p::WITHER_SKULL,
        "WITHER_SKULL_DANGEROUS" => p::WITHER_SKULL_DANGEROUS,
        "SHULKER_BULLET_BODY" => p::SHULKER_BULLET_BODY,
        other => panic!("unknown hurting row {other}"),
    }
}

/// A row field that may be `-`: nothing, or a hex `f64`.
fn optional_vec3(fields: &[&str]) -> Option<Vec3> {
    if fields[0] == "-" { None } else { Some(vec3(fields[0], fields[1], fields[2])) }
}

/// A throwable `use` with every fact but the row's own held fixed: a player standing at
/// `(0.5, 64.0, 0.5)`, eye height `1.62`, aimed `(-30.5, 17.0)`, moving nowhere, one item in hand.
fn throw_use(item: Throwable) -> ThrowUse {
    ThrowUse {
        item,
        is_spectator: false,
        stack_count: 1,
        has_infinite_materials: false,
        cooldown_end_tick: None,
        tick_count: 0,
        owner_pos: Vec3::new(0.5, 64.0, 0.5),
        eye_height: 1.62,
        x_rot: -30.5,
        y_rot: 17.0,
        known_movement: Vec3::default(),
        on_ground: true,
        sound_draw: 0.5,
        draws: [0.25, 0.75, 0.125, 0.875, 0.5, 0.5],
    }
}

#[test]
fn projectile_rows_hold() {
    let mut rows = 0usize;
    let mut kinds = [0usize; 59];
    for row in walk::Table::kinds("data/projectiles.tsv", ROWS) {
        let f = row.fields();
        let at = format!("{row:?}");
        provenance(f.last().copied().unwrap_or(""), &at);
        rows += 1;
        match f[0] {
            // ROW <item> <power> <inaccuracy> <pitch rotation> <eye drop> <gravity> <air drag> <water drag> <cooldown seconds> <cooldown ticks> <stack>
            "ROW" => {
                kinds[0] += 1;
                let t = throwable(f[1]);
                assert_eq!(h32(t.power), f[2], "{at} power");
                assert_eq!(h32(t.inaccuracy), f[3], "{at} inaccuracy");
                assert_eq!(h32(t.pitch_rotation), f[4], "{at} pitch rotation");
                assert_eq!(h64(t.eye_drop), f[5], "{at} eye drop");
                assert_eq!(h64(t.body.gravity), f[6], "{at} gravity");
                assert_eq!(h32(t.body.air_drag), f[7], "{at} air drag");
                assert_eq!(h32(t.body.water_drag), f[8], "{at} water drag");
                assert_eq!(h32(t.cooldown_seconds), f[9], "{at} cooldown seconds");
                assert_eq!(p::use_cooldown_ticks(t.cooldown_seconds), number(f[10]), "{at} cooldown ticks");
                assert_eq!(law::items::max_stack(item_id(f[1])), number(f[11]), "{at} stack");
            }
            // SOUND <draw> <pitch>
            "SOUND" => {
                kinds[1] += 1;
                assert_eq!(h32(p::throw_sound_pitch(f32b(f[1]))), f[2], "{at}");
            }
            // SPAWN <item> <owner x> <y> <z> <eye height> <spawn x> <y> <z>
            "SPAWN" => {
                kinds[2] += 1;
                let spawned = p::throw_spawn(throwable(f[1]), vec3(f[2], f[3], f[4]), f32b(f[5]));
                assert_vec3(spawned, &f[6..9], &at);
            }
            // SHOT <item> <x rot> <y rot> <known x> <y> <z> <on ground> <d0>..<d5> <vx> <vy> <vz> <y rot> <x rot>
            "SHOT" => {
                kinds[3] += 1;
                let mut input = throw_use(throwable(f[1]));
                input.x_rot = f32b(f[2]);
                input.y_rot = f32b(f[3]);
                input.known_movement = vec3(f[4], f[5], f[6]);
                input.on_ground = flag(f[7]);
                input.draws = std::array::from_fn(|i| f64b(f[8 + i]));
                let thrown = p::throw_item(&input).unwrap_or_else(|| panic!("{at}: the shot did not throw"));
                assert_vec3(thrown.launch.velocity, &f[14..17], &at);
                assert_eq!(h32(thrown.launch.y_rot), f[17], "{at} y rot");
                assert_eq!(h32(thrown.launch.x_rot), f[18], "{at} x rot");
            }
            // USE <item> <spectator> <stack> <infinite> <cooldown end|-> <tick count> <throws> <remaining> <new cooldown end|->
            "USE" => {
                kinds[4] += 1;
                let mut input = throw_use(throwable(f[1]));
                input.is_spectator = flag(f[2]);
                input.stack_count = number(f[3]);
                input.has_infinite_materials = flag(f[4]);
                input.cooldown_end_tick = absent(f[5], |end| end);
                input.tick_count = number(f[6]);
                match p::throw_item(&input) {
                    Some(thrown) => {
                        assert!(flag(f[7]), "{at}: threw where the row says it does not");
                        assert_eq!(thrown.remaining_stack, number(f[8]), "{at} remaining");
                        assert_eq!(thrown.cooldown_end_tick, absent(f[9], |end| end), "{at} cooldown end");
                    }
                    None => {
                        assert!(!flag(f[7]), "{at}: did not throw where the row says it does");
                        assert_eq!(f[8], "-", "{at}: a PASS leaves no count");
                        assert_eq!(f[9], "-", "{at}: a PASS leaves no cooldown");
                    }
                }
            }
            // BOW_USE <has projectile> <infinite materials> <outcome>
            "BOW_USE" => {
                kinds[5] += 1;
                assert_eq!(p::bow_use(flag(f[1]), flag(f[2])), outcome(f[3]), "{at}");
            }
            // BOW_PITCH <draw> <power> <pitch>
            "BOW_PITCH" => {
                kinds[6] += 1;
                assert_eq!(h32(p::bow_sound_pitch(f32b(f[1]), f32b(f[2]))), f[3], "{at}");
            }
            // XBOW_USE <loaded> <has projectile> <outcome>
            "XBOW_USE" => {
                kinds[7] += 1;
                assert_eq!(p::crossbow_use(flag(f[1]), flag(f[2])), outcome(f[3]), "{at}");
            }
            // XBOW_PROGRESS <charge ticks> <duration> <progress>
            "XBOW_PROGRESS" => {
                kinds[8] += 1;
                assert_eq!(h32(p::crossbow_charge_progress(number(f[1]), number(f[2]))), f[3], "{at}");
            }
            // XBOW_RELEASE <progress> <charged> <releases>
            "XBOW_RELEASE" => {
                kinds[9] += 1;
                assert_eq!(p::crossbow_releases(f32b(f[1]), flag(f[2])), flag(f[3]), "{at}");
            }
            // XBOW_LOAD <progress> <charged> <loads>
            "XBOW_LOAD" => {
                kinds[10] += 1;
                assert_eq!(p::crossbow_loads(f32b(f[1]), flag(f[2])), flag(f[3]), "{at}");
            }
            // XBOW_PITCH <index> <draw> <pitch>
            "XBOW_PITCH" => {
                kinds[11] += 1;
                let index = number(f[1]) as usize;
                assert_eq!(h32(p::crossbow_shot_pitch(index, f32b(f[2]))), f[3], "{at}");
            }
            // DURABILITY <is firework> <points>
            "DURABILITY" => {
                kinds[12] += 1;
                assert_eq!(p::weapon_durability_use(flag(f[1])), number(f[2]), "{at}");
            }
            // AMMO <intangible> <infinite materials> <server> <infinite quiver> <points>
            "AMMO" => {
                kinds[13] += 1;
                assert_eq!(p::ammo_use(flag(f[1]), flag(f[2]), flag(f[3]), flag(f[4])), number(f[5]), "{at}");
            }
            // COUNT <multishot level> <projectiles>
            "COUNT" => {
                kinds[14] += 1;
                assert_eq!(p::projectile_count(number(f[1]) as u8), number(f[2]), "{at}");
            }
            // COOLDOWN <seconds> <ticks>
            "COOLDOWN" => {
                kinds[15] += 1;
                assert_eq!(p::use_cooldown_ticks(f32b(f[1])), number(f[2]), "{at}");
            }
            // EGG <roll 8> <roll 32|-> <chicks>
            "EGG" => {
                kinds[16] += 1;
                let chicks = p::egg_chicks(number(f[1]), || {
                    absent(f[2], |roll| roll).expect("an egg that laid drew nextInt(32) once")
                });
                if f[2] == "-" {
                    assert_ne!(number(f[1]), 0, "{at}: an egg that laid without rolling nextInt(32)");
                }
                assert_eq!(chicks, number(f[3]), "{at}");
            }
            // ORBS <draw 1> <draw 2> <orbs>
            "ORBS" => {
                kinds[17] += 1;
                assert_eq!(p::experience_bottle_orbs([number(f[1]), number(f[2])]), number(f[3]), "{at}");
            }
            // SNOWBALL <is blaze> <damage>
            "SNOWBALL" => {
                kinds[18] += 1;
                assert_eq!(h32(p::snowball_damage(flag(f[1]))), f[2], "{at}");
            }
            // FIREWORK_USE <fall flying> <fires>
            "FIREWORK_USE" => {
                kinds[19] += 1;
                assert_eq!(p::firework_use(flag(f[1])), flag(f[2]), "{at}");
            }
            // FIREWORK_PLACE <click x> <y> <z> <step x> <y> <z> <rocket x> <y> <z>
            "FIREWORK_PLACE" => {
                kinds[20] += 1;
                let placed = p::firework_placed_at(vec3(f[1], f[2], f[3]), [number(f[4]), number(f[5]), number(f[6])]);
                assert_vec3(placed, &f[7..10], &at);
            }
            // FIREWORK_LIFE <flight> <draw 6> <draw 7> <lifetime>
            "FIREWORK_LIFE" => {
                kinds[21] += 1;
                let lifetime = p::firework_lifetime(number(f[1]), [number(f[2]), number(f[3])]);
                assert_eq!(lifetime, number(f[4]), "{at}");
            }
            // FIREWORK_BOOST <delta x> <y> <z> <look x> <y> <z> <after x> <y> <z>
            "FIREWORK_BOOST" => {
                kinds[22] += 1;
                let boosted = p::firework_boost(vec3(f[1], f[2], f[3]), vec3(f[4], f[5], f[6]));
                assert_vec3(boosted, &f[7..10], &at);
            }
            // FIREWORK_SPAWN <d0> <d1> <d2> <d3> <vx> <vy> <vz>
            "FIREWORK_SPAWN" => {
                kinds[23] += 1;
                let draws: [f64; 4] = std::array::from_fn(|i| f64b(f[1 + i]));
                assert_vec3(p::firework_spawn_velocity(draws), &f[5..8], &at);
            }
            // DISPENSE <row> <uncertainty> <power>
            "DISPENSE" => {
                kinds[24] += 1;
                let row = dispense(f[1]);
                assert_eq!(h32(row.uncertainty), f[2], "{at} uncertainty");
                assert_eq!(h32(row.power), f[3], "{at} power");
            }
            // DISPENSE_SHOT <step x> <y> <z> <row> <d0>..<d5> <vx> <vy> <vz> <y rot> <x rot>
            "DISPENSE_SHOT" => {
                kinds[25] += 1;
                let step = [number(f[1]), number(f[2]), number(f[3])];
                let draws: [f64; 6] = std::array::from_fn(|i| f64b(f[5 + i]));
                let shot = p::dispense_shot(step, dispense(f[4]), draws);
                assert_vec3(shot.velocity, &f[11..14], &at);
                assert_eq!(h32(shot.y_rot), f[14], "{at} y rot");
                assert_eq!(h32(shot.x_rot), f[15], "{at} x rot");
            }
            // WIND_DISPENSE <step x> <y> <z> <d0>..<d5> <vx> <vy> <vz>
            "WIND_DISPENSE" => {
                kinds[26] += 1;
                let step = [number(f[1]), number(f[2]), number(f[3])];
                let draws: [f64; 6] = std::array::from_fn(|i| f64b(f[4 + i]));
                assert_vec3(p::wind_charge_dispense_velocity(step, draws), &f[10..13], &at);
            }
            // CONSTS_BOW <use duration> <max draw> <range> <durability> <sound volume>
            "CONSTS_BOW" => {
                kinds[27] += 1;
                assert_eq!(
                    (p::BOW_USE_DURATION, p::BOW_MAX_DRAW_DURATION, p::BOW_DEFAULT_RANGE, p::BOW_DURABILITY),
                    (number(f[1]), number(f[2]), number(f[3]), number(f[4])),
                    "{at}"
                );
                assert_eq!(h32(p::BOW_SOUND_VOLUME), f[5], "{at} volume");
            }
            // CONSTS_XBOW <use duration> <range> <durability> <mob arrow power> <start percent> <mid percent> <arrow power> <firework power> <base charge seconds>
            "CONSTS_XBOW" => {
                kinds[28] += 1;
                assert_eq!(
                    (p::CROSSBOW_USE_DURATION, p::CROSSBOW_DEFAULT_RANGE, p::CROSSBOW_DURABILITY),
                    (number(f[1]), number(f[2]), number(f[3])),
                    "{at}"
                );
                assert_eq!(
                    [p::CROSSBOW_MOB_ARROW_POWER, p::CROSSBOW_START_SOUND_PERCENT, p::CROSSBOW_MID_SOUND_PERCENT,
                     p::CROSSBOW_ARROW_POWER, p::CROSSBOW_FIREWORK_POWER, p::CROSSBOW_BASE_CHARGE_SECONDS]
                        .map(h32),
                    [h32(f32b(f[4])), h32(f32b(f[5])), h32(f32b(f[6])), h32(f32b(f[7])), h32(f32b(f[8])), h32(f32b(f[9]))],
                    "{at}"
                );
            }
            // CONSTS_ROCKET <placement offset> <craftable durations> <lifetime per flight> <default flight> <spawn eye drop> <throw volume>
            "CONSTS_ROCKET" => {
                kinds[29] += 1;
                assert_eq!(h64(p::FIREWORK_PLACEMENT_OFFSET), f[1], "{at} offset");
                let durations: Vec<u8> = f[2].split(',').map(|d| d.parse().unwrap()).collect();
                assert_eq!(p::FIREWORK_CRAFTABLE_DURATIONS.to_vec(), durations, "{at} durations");
                assert_eq!(
                    (p::FIREWORK_LIFETIME_PER_FLIGHT, p::FIREWORK_DEFAULT_FLIGHT_DURATION),
                    (number(f[3]), number(f[4])),
                    "{at}"
                );
                assert_eq!(h64(p::THROWABLE_SPAWN_EYE_DROP), f[5], "{at} eye drop");
                assert_eq!(h32(p::THROW_SOUND_VOLUME), f[6], "{at} volume");
            }
            // ARROW_FACE <x rot> <y rot> <no physics> <vx> <vy> <vz> <x rot'> <y rot'>
            "ARROW_FACE" => {
                kinds[30] += 1;
                let (x, y) = p::arrow_face(f32b(f[1]), f32b(f[2]), vec3(f[4], f[5], f[6]), flag(f[3]));
                assert_eq!([h32(x), h32(y)], [f[7].to_string(), f[8].to_string()], "{at}");
            }
            // ARROW_FALL <in ground> <collides> <falls>
            "ARROW_FALL" => {
                kinds[31] += 1;
                assert_eq!(p::arrow_should_fall(flag(f[1]), flag(f[2])), flag(f[3]), "{at}");
            }
            // ARROW_START_FALL <vx> <vy> <vz> <d0>..<d2> <vx'> <vy'> <vz'>
            "ARROW_START_FALL" => {
                kinds[32] += 1;
                let draws: [f32; 3] = std::array::from_fn(|i| f32b(f[4 + i]));
                let out = p::arrow_start_falling(vec3(f[1], f[2], f[3]), draws);
                assert_vec3(out, &f[7..10], &at);
            }
            // ARROW_POTION <in ground> <in ground time> <has potion> <wears off>
            "ARROW_POTION" => {
                kinds[33] += 1;
                assert_eq!(
                    p::arrow_potion_wears_off(flag(f[1]), number(f[2]), flag(f[3])),
                    flag(f[4]),
                    "{at}"
                );
            }
            // ARROW_PITCH <draw> <pitch>
            "ARROW_PITCH" => {
                kinds[34] += 1;
                assert_eq!(h32(p::arrow_hit_pitch(f32b(f[1]))), f[2], "{at}");
            }
            // PIERCE <level> <ignored> <an unseen id is hit> <spent>
            "PIERCE" => {
                kinds[35] += 1;
                let level: u8 = number(f[1]) as u8;
                let ignored: usize = number(f[2]) as usize;
                let ids: Vec<u64> = (0..ignored as u64).collect();
                assert_eq!(p::arrow_pierce_hits(&ids, 7), flag(f[3]), "{at} hits");
                assert_eq!(p::arrow_pierce_spent(ignored, level), flag(f[4]), "{at} spent");
            }
            // SPECTRAL <ticks> <amplifier>
            "SPECTRAL" => {
                kinds[36] += 1;
                assert_eq!(p::spectral_glow(), (number(f[1]), number(f[2]) as u8), "{at}");
            }
            // TRIDENT_LOYALTY <acceleration> <loyalty>
            "TRIDENT_LOYALTY" => {
                kinds[37] += 1;
                assert_eq!(p::trident_loyalty(number(f[1])), number(f[2]) as u8, "{at}");
            }
            // TRIDENT_RETURN <pos x y z> <vel x y z> <feet x y z> <eye x y z> <loyalty> <pos' x y z> <vel' x y z>
            "TRIDENT_RETURN" => {
                kinds[38] += 1;
                let out = p::trident_return_step(
                    vec3(f[1], f[2], f[3]),
                    vec3(f[4], f[5], f[6]),
                    vec3(f[7], f[8], f[9]),
                    vec3(f[10], f[11], f[12]),
                    number(f[13]) as u8,
                );
                assert_vec3(out.pos, &f[14..17], &format!("{at} pos"));
                assert_vec3(out.vel, &f[17..20], &format!("{at} vel"));
            }
            // TRIDENT_REACH <pos x y z> <eye x y z> <width> <within>
            "TRIDENT_REACH" => {
                kinds[39] += 1;
                assert_eq!(
                    p::trident_within_reach(vec3(f[1], f[2], f[3]), vec3(f[4], f[5], f[6]), f32b(f[7])),
                    flag(f[8]),
                    "{at}"
                );
            }
            // TRIDENT_DESPAWN <pickup allowed> <loyalty> <despawns>
            "TRIDENT_DESPAWN" => {
                kinds[40] += 1;
                assert_eq!(p::trident_despawns(flag(f[1]), number(f[2]) as u8), flag(f[3]), "{at}");
            }
            // TRIDENT_SETTLED <in ground time> <settled>
            "TRIDENT_SETTLED" => {
                kinds[41] += 1;
                assert_eq!(p::trident_settled(number(f[1])), flag(f[2]), "{at}");
            }
            // TRIDENT_DEFLECT <vx> <vy> <vz> <vx'> <vy'> <vz'>
            "TRIDENT_DEFLECT" => {
                kinds[42] += 1;
                assert_vec3(p::trident_deflected(vec3(f[1], f[2], f[3])), &f[4..7], &at);
            }
            // TRIDENT_TOUCH <owned by player> <has owner> <takes>
            "TRIDENT_TOUCH" => {
                kinds[43] += 1;
                assert_eq!(p::trident_takes_touch(flag(f[1]), flag(f[2])), flag(f[3]), "{at}");
            }
            // TRIDENT_PICKUP <super pickup> <no physics> <owned> <inventory adds> <picks up>
            "TRIDENT_PICKUP" => {
                kinds[44] += 1;
                let picked = p::trident_try_pickup(flag(f[1]), flag(f[2]), flag(f[3]), || flag(f[4]));
                assert_eq!(picked, flag(f[5]), "{at}");
            }
            // HURTING_ROW <row> <gravity> <air drag> <water drag>
            "HURTING_ROW" => {
                kinds[45] += 1;
                let body = hurting(f[1]);
                assert_eq!(h64(body.gravity), f[2], "{at} gravity");
                assert_eq!(h32(body.air_drag), f[3], "{at} air drag");
                assert_eq!(h32(body.water_drag), f[4], "{at} water drag");
            }
            // SKULL <dangerous> <owner living> <target alive> <difficulty> <damage> <heal> <wither ticks> <inertia> <wither amplifier>
            "SKULL" => {
                kinds[46] += 1;
                assert_eq!(h32(p::wither_skull_damage(flag(f[2]))), f[5], "{at} damage");
                assert_eq!(h32(p::wither_skull_heal(flag(f[3]))), f[6], "{at} heal");
                assert_eq!(
                    p::wither_skull_wither_ticks(difficulty(f[4])),
                    number(f[7]),
                    "{at} wither"
                );
                assert_eq!(h32(p::wither_skull_body(flag(f[1])).air_drag), f[8], "{at} inertia");
                assert_eq!(p::WITHER_SKULL_WITHER_AMPLIFIER, number(f[9]) as u8, "{at} amplifier");
            }
            // SKULL_RESIST <dangerous> <wither can destroy> <resistance> <after>
            "SKULL_RESIST" => {
                kinds[47] += 1;
                assert_eq!(
                    h32(p::wither_skull_resistance(flag(f[1]), flag(f[2]), f32b(f[3]))),
                    f[4],
                    "{at}"
                );
            }
            // SKULL_BLAST <power> <fire> <source>
            "SKULL_BLAST" => {
                kinds[48] += 1;
                let blast = p::wither_skull_blast();
                assert_eq!(h32(blast.power), f[1], "{at} power");
                assert_eq!(blast.fire, flag(f[2]), "{at} fire");
                assert_eq!(blast.source, law::blast::Source::Mob, "{at} source");
            }
            // DRAGON_CLOUD <radius per tick> <duration> <radius> <potion scale> <effect ticks> <effect amplifier>
            "DRAGON_CLOUD" => {
                kinds[49] += 1;
                assert_eq!(h32(p::dragon_fireball_radius_per_tick()), f[1], "{at} radius per tick");
                assert_eq!(
                    (p::DRAGON_BREATH_DURATION, p::DRAGON_BREATH_POTION_SCALE, p::DRAGON_BREATH_EFFECT),
                    (number(f[2]), f32b(f[4]), (number(f[5]), number(f[6]) as u8)),
                    "{at}"
                );
                assert_eq!(h32(p::DRAGON_BREATH_RADIUS), f[3], "{at} radius");
            }
            // DRAGON_LAND <at x y z> <c0 x y z|--> <c1 x y z|--> <landed x y z>
            "DRAGON_LAND" => {
                kinds[50] += 1;
                let candidates: Vec<Vec3> = [optional_vec3(&f[4..7]), optional_vec3(&f[7..10])]
                    .into_iter()
                    .flatten()
                    .collect();
                let landed = p::dragon_fireball_cloud_lands_at(vec3(f[1], f[2], f[3]), candidates);
                assert_vec3(landed, &f[10..13], &at);
            }
            // DRAGON_SPLASH <min x y z> <max x y z> <out min x y z> <out max x y z>
            "DRAGON_SPLASH" => {
                kinds[51] += 1;
                let body = law::Aabb { min: vec3(f[1], f[2], f[3]), max: vec3(f[4], f[5], f[6]) };
                let out = p::dragon_fireball_splash(body);
                assert_vec3(out.min, &f[7..10], &format!("{at} min"));
                assert_vec3(out.max, &f[10..13], &format!("{at} max"));
            }
            // DRAGON_EVENT <silent> <data>
            "DRAGON_EVENT" => {
                kinds[52] += 1;
                assert_eq!(p::dragon_fireball_event_data(flag(f[1])), number(f[2]), "{at}");
            }
            // SHULKER_CHASE <vx> <vy> <vz> <dx> <dy> <dz> <vx'> <vy'> <vz'>
            "SHULKER_CHASE" => {
                kinds[53] += 1;
                let out = p::shulker_bullet_chase(vec3(f[1], f[2], f[3]), vec3(f[4], f[5], f[6]));
                assert_vec3(out, &f[7..10], &at);
            }
            // SHULKER_GROW <dx> <dy> <dz> <dx'> <dy'> <dz'>
            "SHULKER_GROW" => {
                kinds[54] += 1;
                assert_vec3(p::shulker_bullet_grow(vec3(f[1], f[2], f[3])), &f[4..7], &at);
            }
            // SHULKER_FALL <vy> <vy'>
            "SHULKER_FALL" => {
                kinds[55] += 1;
                let mut vel = Vec3::new(0.0, f64b(f[1]), 0.0);
                p::shulker_bullet_fall(&mut vel);
                assert_eq!(h64(vel.y), f[2], "{at}");
            }
            // SHULKER_SELECT <pos x y z> <target x y z|--> <height> <axis|-> <solid cells|-> <seed> <dir|-> <delta x y z> <steps>
            "SHULKER_SELECT" => {
                kinds[56] += 1;
                let target = optional_vec3(&f[4..7]).map(|pos| p::ShulkerTarget {
                    pos,
                    height: f32b(f[7]),
                    alive: true,
                    spectator: false,
                });
                let solid = cells(f[9]);
                let mut rng = law::math::JavaRandom::new(f[10].parse().expect("a seed"));
                let mut bullet =
                    p::ShulkerBullet { pos: vec3(f[1], f[2], f[3]), ..Default::default() };
                p::shulker_bullet_select(
                    &mut bullet,
                    axis(f[8]),
                    target,
                    &mut rng,
                    |cell| !solid.contains(&cell),
                );
                assert_eq!(
                    bullet.move_direction.map(direction_name),
                    direction(f[11]).map(direction_name),
                    "{at} direction"
                );
                assert_vec3(bullet.target_delta, &f[12..15], &at);
                assert_eq!(bullet.flight_steps, number(f[15]), "{at} flight steps");
            }
            // SHULKER_MAINTAIN <pos x y z> <target x y z> <height> <dir|-> <steps> <stands on> <solid|-> <seed> <dir'|-> <delta x y z> <steps'>
            "SHULKER_MAINTAIN" => {
                kinds[57] += 1;
                let target = p::ShulkerTarget {
                    pos: vec3(f[4], f[5], f[6]),
                    height: f32b(f[7]),
                    alive: true,
                    spectator: false,
                };
                let solid = cells(f[11]);
                let mut rng = law::math::JavaRandom::new(f[12].parse().expect("a seed"));
                let mut bullet = p::ShulkerBullet {
                    pos: vec3(f[1], f[2], f[3]),
                    move_direction: direction(f[8]),
                    flight_steps: number(f[9]),
                    ..Default::default()
                };
                let stands = flag(f[10]);
                p::shulker_bullet_maintain(
                    &mut bullet,
                    Some(target),
                    &mut rng,
                    |cell| !solid.contains(&cell),
                    |_| stands,
                );
                assert_eq!(
                    bullet.move_direction.map(direction_name),
                    direction(f[13]).map(direction_name),
                    "{at} direction"
                );
                assert_vec3(bullet.target_delta, &f[14..17], &at);
                assert_eq!(bullet.flight_steps, number(f[17]), "{at} flight steps");
            }
            // SHULKER_HIT <projectile can hit> <target no physics> <hits> <peaceful> <despawns> <hurt landed> <levitates>
            "SHULKER_HIT" => {
                kinds[58] += 1;
                assert_eq!(p::shulker_bullet_can_hit(flag(f[1]), flag(f[2])), flag(f[3]), "{at} hit");
                assert_eq!(p::shulker_bullet_despawns(flag(f[4])), flag(f[5]), "{at} despawn");
                assert_eq!(p::shulker_bullet_levitates(flag(f[6])), flag(f[7]), "{at} levitation");
            }
            other => panic!("{at}: unknown row kind {other}"),
        }
    }
    assert_eq!(rows, 215, "expected all 215 projectile rows executed");
    assert!(kinds.iter().all(|&seen| seen > 0), "a row kind was never exercised: {kinds:?}");
}

/// The wind charge's own cooldown is the `UseCooldown` row's arithmetic and nothing else: a half
/// second is ten ticks, and the entry a use writes ends ten ticks past the tick it was used on.
#[test]
fn a_wind_charge_waits_ten_ticks() {
    assert_eq!(p::use_cooldown_ticks(p::WIND_CHARGE.cooldown_seconds), 10);
    let mut input = throw_use(p::WIND_CHARGE);
    input.tick_count = 100;
    let thrown = p::throw_item(&input).expect("a first wind charge throws");
    assert_eq!(thrown.cooldown_end_tick, Some(110));
    input.cooldown_end_tick = thrown.cooldown_end_tick;
    assert!(p::throw_item(&input).is_none(), "the second use inside the cooldown is a PASS");
}

/// The egg's second draw is the first's branch's: an egg that rolled a chick may roll three more, and
/// one that did not never touches the random.
#[test]
fn an_egg_draws_thirty_two_only_after_eight() {
    let mut draws = 0;
    assert_eq!(p::egg_chicks(0, || { draws += 1; 3 }), 1);
    assert_eq!(draws, 1, "one chick rolls nextInt(32) once");
    assert_eq!(p::egg_chicks(0, || 0), 4, "a one in thirty-two lays four");
    assert_eq!(p::egg_chicks(5, || panic!("no chick rolled nextInt(32)")), 0, "a miss lays nothing");
}

/// The firework pulls its rider toward `look * 1.5`: a rider already there gains the look's tenth,
/// and one falling is pulled back toward it, never pushed further.
#[test]
fn the_firework_boost_pulls_toward_the_look() {
    let look = Vec3::new(0.0, 0.6, 0.8);
    let settled = Vec3::new(0.0, 0.6 * 1.5, 0.8 * 1.5);
    let boosted = p::firework_boost(settled, look);
    assert_eq!(boosted.y, settled.y + 0.6 * 0.1, "a settled boost is the look's tenth");
    let down = p::firework_boost(Vec3::new(0.0, -2.0, 0.0), look);
    assert!(down.y > -2.0, "the rocket pulls a fall back toward the look");
}

/// A dispenser's shot is the same six draws the hand's is, along the face and with the row's own
/// power: the face alone when the spread is nothing, and the wind charge's uncertainty the widest of
/// the four rows.
#[test]
fn a_dispenser_shoots_along_its_face() {
    let scatter = p::dispense_shot([0, 1, 0], p::DISPENSE_WIND_CHARGE, [0.1, 0.9, 0.2, 0.8, 0.3, 0.7]).velocity;
    let straight = p::dispense_shot([0, 1, 0], p::DISPENSE_WIND_CHARGE, [0.5; 6]).velocity;
    assert_ne!(scatter.x, 0.0, "the scatter is what the uncertainty buys");
    assert_eq!((straight.x, straight.z), (0.0, 0.0), "a zero spread shot is the face and nothing else");
    assert_eq!(straight.y, p::DISPENSE_WIND_CHARGE.power as f64, "up the face at the row's power");
    let rocket = p::dispense_shot([0, 1, 0], p::DISPENSE_FIREWORK, [0.5; 6]).velocity;
    assert!(rocket.y < straight.y, "a rocket leaves the dispenser at half the charge's power");
    assert!(p::DISPENSE_WIND_CHARGE.uncertainty > p::DISPENSE_DEFAULT.uncertainty, "the widest row");
}


/// The witness rows, held as `data/projectiles.tsv` writes them: one row a line, columns by tabs,
/// `#` a header. The table cannot stand in `tests/data/` yet — `tests/provenance.rs` pins the
/// directory's census (tables, head cites and cites) and `scripts/witnesses.floor` the row count,
/// and both files stand outside this lane's paths — so the text lives here, byte for byte, and is
/// walked by the same [`walk`] the tables are. Moving it is one file and two numbers.
const ROWS: &str = r#"# source: jar 26.2 EggItem.use 21-80
# source: jar 26.2 SnowballItem.use 73-80
# source: jar 26.2 ExperienceBottleItem.use 21-81
# source: jar 26.2 ThrowablePotionItem.use 7-39
# source: jar 26.2 SplashPotionItem.use 7-40
# source: jar 26.2 LingeringPotionItem.use 7-40
# source: jar 26.2 WindChargeItem.use 7-39
# source: jar 26.2 WindChargeItem.asProjectile 0-114
# source: jar 26.2 ThrowableProjectile.getAirDrag 183-186
# source: jar 26.2 ThrowableProjectile.getDefaultGravity 225-229
# source: jar 26.2 ThrowableItemProjectile.<init> 27-45
# source: jar 26.2 ThrownEgg.onHit 15-181
# source: jar 26.2 ThrownExperienceBottle.getDefaultGravity 38-42
# source: jar 26.2 ThrownExperienceBottle.onHit 35-116
# source: jar 26.2 AbstractThrownPotion.getDefaultGravity 39-43
# source: jar 26.2 Snowball.onHitEntity 0-41
# source: jar 26.2 AbstractWindCharge.getInertia 258-266
# source: jar 26.2 WindCharge.<init> 0-45
# source: jar 26.2 BowItem.use 0-50
# source: jar 26.2 BowItem.releaseUsing 0-197
# source: jar 26.2 CrossbowItem.use 0-88
# source: jar 26.2 CrossbowItem.releaseUsing 0-36
# source: jar 26.2 CrossbowItem.onUseTick 0-160
# source: jar 26.2 CrossbowItem.getChargeDuration 567-584
# source: jar 26.2 CrossbowItem.getShotPitch 448-485
# source: jar 26.2 CrossbowItem.getDurabilityUse 384-393
# source: jar 26.2 ProjectileWeaponItem.useAmmo 256-320
# source: jar 26.2 ProjectileWeaponItem.draw 193-255
# source: jar 26.2 ProjectileWeaponItem.getDurabilityUse 155-159
# source: jar 26.2 FireworkRocketItem.use 0-93
# source: jar 26.2 FireworkRocketItem.useOn 0-135
# source: jar 26.2 FireworkRocketEntity.<init> 78-175
# source: jar 26.2 FireworkRocketEntity.tick 0-600
# source: jar 26.2 FireworkRocketEntity.dealExplosionDamage 575-725
# source: jar 26.2 ProjectileDispenseBehavior.execute 0-120
# source: jar 26.2 Projectile.shootFromRotation 0-113
# source: jar 26.2 UseCooldown.ticks 0-7
# source: jar 26.2 ItemStack.consume 0-16
# source: jar 26.2 data/minecraft/enchantment/multishot.json
# source: jar 26.2 data/minecraft/enchantment/infinity.json
# The item-launch rows: what the six throwables, the bow, the crossbow and the firework rocket are
# registered with, what one use of each spends, and what its projectile leaves with.
#
# PROVENANCE. Every row states where its numbers come from in its last column.
# `jar:<Class>.<method>@<first>-<last>` is that bytecode range (offsets) of the exploded 26.2 server
# artefact, evaluated for the row's inputs; `derived:` names the law whose composition of those
# constants the row pins.
#
# Kinds:
#   ROW            <item> <power> <inaccuracy> <pitch rotation> <eye drop> <gravity> <air drag> <water drag> <cooldown seconds> <cooldown ticks> <stack>
#   SPAWN          <item> <owner x> <y> <z> <eye height> <spawn x> <y> <z>
#   SHOT           <item> <x rot> <y rot> <known x> <y> <z> <on ground> <d0>..<d5> <vx> <vy> <vz> <y rot> <x rot>
#   SOUND          <draw> <pitch>
#   USE            <item> <spectator> <stack> <infinite> <cooldown end|-> <tick count> <throws> <remaining> <new cooldown end|->
#   BOW_USE        <has projectile> <infinite materials> <START|FAIL>
#   BOW_PITCH      <draw> <power> <pitch>
#   XBOW_USE       <loaded> <has projectile> <SHOOT|START|FAIL>
#   XBOW_PROGRESS  <charge ticks> <charge duration> <progress>
#   XBOW_RELEASE   <progress> <charged> <releases>
#   XBOW_LOAD      <progress> <charged> <loads>
#   XBOW_PITCH     <index> <draw> <pitch>
#   DURABILITY     <is firework> <points>
#   AMMO           <intangible> <infinite materials> <server> <infinite quiver> <points>
#   COUNT          <multishot level> <projectiles>
#   COOLDOWN       <seconds> <ticks>
#   EGG            <roll 8> <roll 32|-> <chicks>
#   ORBS           <draw 1> <draw 2> <orbs>
#   SNOWBALL       <is blaze> <damage>
#   FIREWORK_USE   <fall flying> <fires>
#   FIREWORK_PLACE <click x> <y> <z> <step x> <y> <z> <rocket x> <y> <z>
#   FIREWORK_LIFE  <flight duration> <draw 6> <draw 7> <lifetime>
#   FIREWORK_BOOST <delta x> <y> <z> <look x> <y> <z> <after x> <y> <z>
#   FIREWORK_SPAWN <d0>..<d3> <vx> <vy> <vz>
#   DISPENSE       <row> <uncertainty> <power>
#   DISPENSE_SHOT  <step x> <y> <z> <row> <d0>..<d5> <vx> <vy> <vz> <y rot> <x rot>
#   WIND_DISPENSE  <step x> <y> <z> <d0>..<d5> <vx> <vy> <vz>
#   CONSTS_BOW     <use duration> <max draw> <range> <durability> <sound volume>
#   CONSTS_XBOW    <use duration> <range> <durability> <mob arrow power> <start percent> <mid percent> <arrow power> <firework power> <base charge seconds>
#   CONSTS_ROCKET  <placement offset> <craftable durations> <lifetime per flight> <default flight> <spawn eye drop> <throw volume>
# The item-launch rows: what the six throwables, the bow, the crossbow and the firework rocket are
# registered with, what one use of each spends, and what its projectile leaves with.
#
# PROVENANCE. Every row states where its numbers come from in its last column.
# `jar:<Class>.<method>@<first>-<last>` is that bytecode range (offsets) of the exploded 26.2 server
# artefact, evaluated for the row's inputs; `derived:` names the law whose composition of those
# constants the row pins.
#
# Kinds:
#   ROW            <item> <power> <inaccuracy> <pitch rotation> <eye drop> <gravity> <air drag> <water drag> <cooldown seconds> <cooldown ticks> <stack>
#   SPAWN          <item> <owner x> <y> <z> <eye height> <spawn x> <y> <z>
#   SHOT           <item> <x rot> <y rot> <known x> <y> <z> <on ground> <d0>..<d5> <vx> <vy> <vz> <y rot> <x rot>
#   SOUND          <draw> <pitch>
#   USE            <item> <spectator> <stack> <infinite> <cooldown end|-> <tick count> <throws> <remaining> <new cooldown end|->
#   BOW_USE        <has projectile> <infinite materials> <START|FAIL>
#   BOW_PITCH      <draw> <power> <pitch>
#   XBOW_USE       <loaded> <has projectile> <SHOOT|START|FAIL>
#   XBOW_PROGRESS  <charge ticks> <charge duration> <progress>
#   XBOW_RELEASE   <progress> <charged> <releases>
#   XBOW_LOAD      <progress> <charged> <loads>
#   XBOW_PITCH     <index> <draw> <pitch>
#   DURABILITY     <is firework> <points>
#   AMMO           <intangible> <infinite materials> <server> <infinite quiver> <points>
#   COUNT          <multishot level> <projectiles>
#   COOLDOWN       <seconds> <ticks>
#   EGG            <roll 8> <roll 32|-> <chicks>
#   ORBS           <draw 1> <draw 2> <orbs>
#   SNOWBALL       <is blaze> <damage>
#   FIREWORK_USE   <fall flying> <fires>
#   FIREWORK_PLACE <click x> <y> <z> <step x> <y> <z> <rocket x> <y> <z>
#   FIREWORK_LIFE  <flight duration> <draw 6> <draw 7> <lifetime>
#   FIREWORK_BOOST <delta x> <y> <z> <look x> <y> <z> <after x> <y> <z>
#   FIREWORK_SPAWN <d0>..<d3> <vx> <vy> <vz>
#   DISPENSE       <row> <uncertainty> <power>
#   DISPENSE_SHOT  <step x> <y> <z> <row> <d0>..<d5> <vx> <vy> <vz> <y rot> <x rot>
#   WIND_DISPENSE  <step x> <y> <z> <d0>..<d5> <vx> <vy> <vz>
#   CONSTS_BOW     <use duration> <max draw> <range> <durability> <sound volume>
#   CONSTS_XBOW    <use duration> <range> <durability> <mob arrow power> <start percent> <mid percent> <arrow power> <firework power> <base charge seconds>
#   CONSTS_ROCKET  <placement offset> <craftable durations> <lifetime per flight> <default flight> <spawn eye drop> <throw volume>
ROW	EGG	3fc00000	3f800000	00000000	3fb99999a0000000	3f9eb851eb851eb8	3f7d70a4	3f4ccccd	00000000	0	16	jar:EggItem.use@73-76+Items.<clinit>@12854-12865
ROW	SNOWBALL	3fc00000	3f800000	00000000	3fb99999a0000000	3f9eb851eb851eb8	3f7d70a4	3f4ccccd	00000000	0	16	jar:SnowballItem.use@73-76+Items.<clinit>@12436
ROW	EXPERIENCE_BOTTLE	3f333333	3f800000	c1a00000	3fb99999a0000000	3fb1eb851eb851ec	3f7d70a4	3f4ccccd	00000000	0	64	jar:ExperienceBottleItem.use@73-77+ThrowableProjectile@225-228+Items.<clinit>@15003-15029
ROW	SPLASH_POTION	3f000000	3f800000	c1a00000	3fb99999a0000000	3fa999999999999a	3f7d70a4	3f4ccccd	00000000	0	1	jar:ThrowablePotionItem.use@31-35+AbstractThrownPotion@39-42+Items.<clinit>@16441-16464
ROW	LINGERING_POTION	3f000000	3f800000	c1a00000	3fb99999a0000000	3fa999999999999a	3f7d70a4	3f4ccccd	00000000	0	1	jar:ThrowablePotionItem.use@31-35+AbstractThrownPotion@39-42+Items.<clinit>@16531-16565
ROW	WIND_CHARGE	3fc00000	3f800000	00000000	0000000000000000	0000000000000000	3f800000	3f800000	3f000000	10	64	jar:WindChargeItem.use@20-39+AbstractWindCharge@258-266+Items.<clinit>@15054-15070
SPAWN	EGG	3fe0000000000000	4050000000000000	3fe0000000000000	3fcf5c29	3fe0000000000000	40506147ae180000	3fe0000000000000	derived:projectiles.rs:throw_spawn+jar:ThrowableItemProjectile.<init>@30-36
SPAWN	SNOWBALL	3fe0000000000000	4050000000000000	3fe0000000000000	3fcf5c29	3fe0000000000000	40506147ae180000	3fe0000000000000	derived:projectiles.rs:throw_spawn+jar:ThrowableItemProjectile.<init>@30-36
SPAWN	EXPERIENCE_BOTTLE	3fe0000000000000	4050000000000000	3fe0000000000000	3fcf5c29	3fe0000000000000	40506147ae180000	3fe0000000000000	derived:projectiles.rs:throw_spawn+jar:ThrowableItemProjectile.<init>@30-36
SPAWN	SPLASH_POTION	3fe0000000000000	4050000000000000	3fe0000000000000	3fcf5c29	3fe0000000000000	40506147ae180000	3fe0000000000000	derived:projectiles.rs:throw_spawn+jar:ThrowableItemProjectile.<init>@30-36
SPAWN	LINGERING_POTION	3fe0000000000000	4050000000000000	3fe0000000000000	3fcf5c29	3fe0000000000000	40506147ae180000	3fe0000000000000	derived:projectiles.rs:throw_spawn+jar:ThrowableItemProjectile.<init>@30-36
SPAWN	WIND_CHARGE	3fe0000000000000	4050000000000000	3fe0000000000000	3fcf5c29	3fe0000000000000	405067ae14800000	3fe0000000000000	derived:projectiles.rs:throw_spawn+jar:ThrowableItemProjectile.<init>@30-36
SHOT	EGG	c1f40000	41880000	0000000000000000	0000000000000000	0000000000000000	1	3fd0000000000000	3fe8000000000000	3fc0000000000000	3fec000000000000	3fe0000000000000	3fe0000000000000	bfd9015891d3fcf8	3fe7bdc375ac03ec	3ff3c6ac6fc1196e	c18c55e8	41ee45de	derived:projectiles.rs:throw_item
SHOT	SNOWBALL	c1f40000	41880000	0000000000000000	0000000000000000	0000000000000000	1	3fd0000000000000	3fe8000000000000	3fc0000000000000	3fec000000000000	3fe0000000000000	3fe0000000000000	bfd9015891d3fcf8	3fe7bdc375ac03ec	3ff3c6ac6fc1196e	c18c55e8	41ee45de	derived:projectiles.rs:throw_item
SHOT	EXPERIENCE_BOTTLE	c1f40000	41880000	0000000000000000	0000000000000000	0000000000000000	1	3fd0000000000000	3fe8000000000000	3fc0000000000000	3fec000000000000	3fe0000000000000	3fe0000000000000	bfc4482cbbe7b9bf	3fdd4f0ac9701288	3fdfea691cfaea7a	c18d04b5	4224c51f	derived:projectiles.rs:throw_item
SHOT	SPLASH_POTION	c1f40000	41880000	0000000000000000	0000000000000000	0000000000000000	1	3fd0000000000000	3fe8000000000000	3fc0000000000000	3fec000000000000	3fe0000000000000	3fe0000000000000	bfbcf964826db85a	3fd4ef50df022458	3fd6cc01f6a45ee7	c18d045f	4224c4c0	derived:projectiles.rs:throw_item
SHOT	LINGERING_POTION	c1f40000	41880000	0000000000000000	0000000000000000	0000000000000000	1	3fd0000000000000	3fe8000000000000	3fc0000000000000	3fec000000000000	3fe0000000000000	3fe0000000000000	bfbcf964826db85a	3fd4ef50df022458	3fd6cc01f6a45ee7	c18d045f	4224c4c0	derived:projectiles.rs:throw_item
SHOT	WIND_CHARGE	c1f40000	41880000	0000000000000000	0000000000000000	0000000000000000	1	3fd0000000000000	3fe8000000000000	3fc0000000000000	3fec000000000000	3fe0000000000000	3fe0000000000000	bfd9015891d3fcf8	3fe7bdc375ac03ec	3ff3c6ac6fc1196e	c18c55e8	41ee45de	derived:projectiles.rs:throw_item
SHOT	EGG	c1f40000	41880000	3fbeb851eb851eb8	bfb41205bc01a36e	bfb47ae147ae147b	1	3fe0000000000000	3fe0000000000000	3fe0000000000000	3fe0000000000000	3fe0000000000000	3fe0000000000000	bfd07f930f7e4cc4	3fe85c883b435252	3ff27efe5b463826	c187f7a0	41f3fef1	derived:projectiles.rs:throw_item
SHOT	EGG	c1f40000	41880000	3fbeb851eb851eb8	bfb41205bc01a36e	bfb47ae147ae147b	0	3fe0000000000000	3fe0000000000000	3fe0000000000000	3fe0000000000000	3fe0000000000000	3fe0000000000000	bfd07f930f7e4cc4	3fe5da4783c31de4	3ff27efe5b463826	c187f7a0	41f3fef1	derived:projectiles.rs:throw_item
SHOT	EGG	42b30000	c3338000	0000000000000000	0000000000000000	0000000000000000	1	3fe0000000000000	3fe0000000000000	3fe0000000000000	3fe0000000000000	3fe0000000000000	3fe0000000000000	3f1e9753cb867c92	bff7ffc2d10ab04c	bf8b1846ba3545b1	43337ea4	c2b2fd48	derived:projectiles.rs:throw_item
SOUND	00000000	3f000000	jar:EggItem.use@21-47
SOUND	3e800000	3ee38e39	jar:EggItem.use@21-47
SOUND	3f000000	3ecccccd	jar:EggItem.use@21-47
SOUND	3f400000	3eba2e8c	jar:EggItem.use@21-47
SOUND	3f7fc000	3eaab8e5	jar:EggItem.use@21-47
USE	EGG	0	16	0	-	0	1	15	-	derived:projectiles.rs:throw_item
USE	SNOWBALL	0	16	1	-	0	1	16	-	derived:projectiles.rs:throw_item
USE	SPLASH_POTION	1	1	0	-	0	0	-	-	derived:projectiles.rs:throw_item
USE	WIND_CHARGE	0	1	0	-	100	1	0	110	derived:projectiles.rs:throw_item
USE	WIND_CHARGE	0	1	0	110	100	0	-	-	derived:projectiles.rs:throw_item
BOW_USE	1	0	START	jar:BowItem.use@0-46
BOW_USE	0	0	FAIL	jar:BowItem.use@33-50
BOW_USE	0	1	START	jar:BowItem.use@26-46
BOW_PITCH	00000000	3f000000	3f8aaaaa	jar:BowItem.releaseUsing@151-181
BOW_PITCH	00000000	3f800000	3faaaaaa	jar:BowItem.releaseUsing@151-181
BOW_PITCH	3e800000	3f000000	3f827627	jar:BowItem.releaseUsing@151-181
BOW_PITCH	3e800000	3f800000	3fa27627	jar:BowItem.releaseUsing@151-181
BOW_PITCH	3f000000	3f000000	3f76db6d	jar:BowItem.releaseUsing@151-181
BOW_PITCH	3f000000	3f800000	3f9b6db6	jar:BowItem.releaseUsing@151-181
BOW_PITCH	3f400000	3f000000	3f6aaaab	jar:BowItem.releaseUsing@151-181
BOW_PITCH	3f400000	3f800000	3f955556	jar:BowItem.releaseUsing@151-181
BOW_PITCH	3f7fc000	3f000000	3f600a01	jar:BowItem.releaseUsing@151-181
BOW_PITCH	3f7fc000	3f800000	3f900500	jar:BowItem.releaseUsing@151-181
XBOW_USE	1	1	SHOOT	jar:CrossbowItem.use@7-52
XBOW_USE	0	1	START	jar:CrossbowItem.use@53-83
XBOW_USE	0	0	FAIL	jar:CrossbowItem.use@84-87
XBOW_PROGRESS	0	25	00000000	jar:CrossbowItem.getPowerForTime@0-19
XBOW_PROGRESS	5	25	3e4ccccd	jar:CrossbowItem.getPowerForTime@0-19
XBOW_PROGRESS	12	25	3ef5c28f	jar:CrossbowItem.getPowerForTime@0-19
XBOW_PROGRESS	19	25	3f428f5c	jar:CrossbowItem.getPowerForTime@0-19
XBOW_PROGRESS	20	25	3f4ccccd	jar:CrossbowItem.getPowerForTime@0-19
XBOW_PROGRESS	24	25	3f75c28f	jar:CrossbowItem.getPowerForTime@0-19
XBOW_PROGRESS	25	25	3f800000	jar:CrossbowItem.getPowerForTime@10-19
XBOW_PROGRESS	26	25	3f800000	jar:CrossbowItem.getPowerForTime@10-19
XBOW_PROGRESS	5	20	3e800000	jar:CrossbowItem.getPowerForTime@0-19+quick_charge.json
XBOW_PROGRESS	5	15	3eaaaaab	jar:CrossbowItem.getPowerForTime@0-19+quick_charge.json
XBOW_PROGRESS	5	10	3f000000	jar:CrossbowItem.getPowerForTime@0-19+quick_charge.json
XBOW_PROGRESS	20	20	3f800000	jar:CrossbowItem.getPowerForTime@10-19+quick_charge.json
XBOW_RELEASE	3f800000	1	1	jar:CrossbowItem.releaseUsing@0-35
XBOW_RELEASE	3f800000	0	0	jar:CrossbowItem.releaseUsing@23-34
XBOW_RELEASE	3f4ccccd	1	0	jar:CrossbowItem.releaseUsing@11-20
XBOW_RELEASE	3f7fffff	1	0	jar:CrossbowItem.releaseUsing@11-20
XBOW_LOAD	3f800000	0	1	jar:CrossbowItem.onUseTick@122-159
XBOW_LOAD	3f800000	1	0	jar:CrossbowItem.onUseTick@129-133
XBOW_LOAD	3f4ccccd	0	0	jar:CrossbowItem.onUseTick@122-126
XBOW_LOAD	3f7fffff	0	0	jar:CrossbowItem.onUseTick@122-126
XBOW_PITCH	0	00000000	3f800000	jar:CrossbowItem.getShotPitch@0-5
XBOW_PITCH	0	3f7fc000	3f800000	jar:CrossbowItem.getShotPitch@0-5
XBOW_PITCH	1	00000000	3f97c049	jar:CrossbowItem.getRandomShotPitch@0-32
XBOW_PITCH	1	3f000000	3f8f143b	jar:CrossbowItem.getRandomShotPitch@0-32
XBOW_PITCH	1	3f7fc000	3f884dd2	jar:CrossbowItem.getRandomShotPitch@0-32
XBOW_PITCH	2	00000000	3f7c4d5f	jar:CrossbowItem.getRandomShotPitch@0-32
XBOW_PITCH	2	3f000000	3f6af543	jar:CrossbowItem.getRandomShotPitch@0-32
XBOW_PITCH	2	3f7fc000	3f5d6872	jar:CrossbowItem.getRandomShotPitch@0-32
XBOW_PITCH	3	3f000000	3f8f143b	jar:CrossbowItem.getRandomShotPitch@0-32
DURABILITY	0	1	jar:ProjectileWeaponItem.getDurabilityUse@0-2
DURABILITY	1	3	jar:CrossbowItem.getDurabilityUse@0-15
AMMO	0	0	1	0	1	jar:ProjectileWeaponItem.useAmmo@25-44
AMMO	1	0	1	0	0	jar:ProjectileWeaponItem.useAmmo@0-3
AMMO	0	1	1	0	0	jar:ProjectileWeaponItem.useAmmo@4-8
AMMO	0	0	0	0	0	jar:ProjectileWeaponItem.useAmmo@17-22
AMMO	0	0	1	1	0	jar:ProjectileWeaponItem.useAmmo@32-40+infinity.json
COUNT	0	1	jar:ProjectileWeaponItem.draw@32-44
COUNT	1	3	jar:ProjectileWeaponItem.draw@32-44+multishot.json
COOLDOWN	3f000000	10	jar:UseCooldown.ticks@0-7+Items.<clinit>@15061
COOLDOWN	3f800000	20	jar:UseCooldown.ticks@0-7+ItemStack.applyAfterUseComponentSideEffects@61-73
COOLDOWN	3d4ccccd	1	jar:UseCooldown.ticks@0-7
EGG	0	0	4	jar:ThrownEgg.onHit@15-46
EGG	0	5	1	jar:ThrownEgg.onHit@31-46
EGG	3	-	0	jar:ThrownEgg.onHit@15-26
EGG	7	-	0	jar:ThrownEgg.onHit@15-26
ORBS	0	0	3	jar:ThrownExperienceBottle.onHit@35-58
ORBS	4	4	11	jar:ThrownExperienceBottle.onHit@35-58
ORBS	2	3	8	jar:ThrownExperienceBottle.onHit@35-58
SNOWBALL	1	40400000	jar:Snowball.onHitEntity@0-41
SNOWBALL	0	00000000	jar:Snowball.onHitEntity@0-41
FIREWORK_USE	1	1	jar:FireworkRocketItem.use@0-9
FIREWORK_USE	0	0	jar:FireworkRocketItem.use@0-4
FIREWORK_LIFE	1	0	0	20	jar:FireworkRocketEntity.<init>@111-141+Fireworks.<init>
FIREWORK_LIFE	1	5	6	31	jar:FireworkRocketEntity.<init>@111-141
FIREWORK_LIFE	3	2	3	45	jar:FireworkRocketEntity.<init>@111-141
FIREWORK_PLACE	4025000000000000	4050000000000000	c00a000000000000	0	1	0	4025000000000000	405009999999999a	c00a000000000000	jar:FireworkRocketItem.useOn@44-129
FIREWORK_PLACE	4025000000000000	4050000000000000	c00a000000000000	1	0	0	40254ccccccccccd	4050000000000000	c00a000000000000	jar:FireworkRocketItem.useOn@44-129
FIREWORK_BOOST	3fd3333333333333	3fc999999999999a	bfb999999999999a	3fe3333333333333	3fe0000000000000	3fe999999999999a	3fe51eb851eb851e	3fe0cccccccccccd	3fe428f5c28f5c2b	jar:FireworkRocketEntity.tick@57-174
FIREWORK_BOOST	0000000000000000	0000000000000000	0000000000000000	0000000000000000	3ff0000000000000	0000000000000000	0000000000000000	3feb333333333333	0000000000000000	jar:FireworkRocketEntity.tick@57-174
FIREWORK_SPAWN	3fb999999999999a	3fc999999999999a	3fd3333333333333	3fd999999999999a	bf2e1b73f9cce018	3fa999999999999a	bf2e1b73f9cce01b	jar:FireworkRocketEntity.<init>@78-108
FIREWORK_SPAWN	3fe0000000000000	3fe0000000000000	3fe0000000000000	3fe0000000000000	0000000000000000	3fa999999999999a	0000000000000000	jar:FireworkRocketEntity.<init>@78-108
CONSTS_BOW	72000	20	15	384	3f800000	jar:BowItem@0-2+Items.<clinit>@9624-9631
CONSTS_XBOW	72000	8	465	3fcccccd	3e4ccccd	3f000000	4049999a	3fcccccd	3fa00000	jar:CrossbowItem@3-19+Items.<clinit>@18102-18128
CONSTS_ROCKET	3fc3333333333333	1,2,3	10	1	3fb99999a0000000	3f000000	jar:FireworkRocketItem@3-9+Items.<clinit>@15729-15756+ThrowableItemProjectile@30-36
DISPENSE	DEFAULT	40c00000	3f8ccccd	jar:ProjectileItem$DispenseConfig$Builder.<init>@13-22
DISPENSE	BOTTLE	40400000	3fb00000	jar:ThrowablePotionItem.createDispenseConfig@11-30+DispenseConfig@46-56
DISPENSE	WIND_CHARGE	40d55555	3f800000	jar:WindChargeItem.createDispenseConfig@11-29
DISPENSE	FIREWORK	3f800000	3f000000	jar:FireworkRocketItem.createDispenseConfig@11-29
DISPENSE_SHOT	0	1	0	DEFAULT	3fb999999999999a	3feccccccccccccd	3fc999999999999a	3fe999999999999a	3fd3333333333333	3fe6666666666666	bfb7493bbbac2df1	3ff0822ad333edd8	bfa7493bbbac2df0	c2e92132	42a8bddb	derived:projectiles.rs:dispense_shot+jar:ProjectileDispenseBehavior.execute@56-89
DISPENSE_SHOT	0	0	1	WIND_CHARGE	3fb999999999999a	3feccccccccccccd	3fc999999999999a	3fe999999999999a	3fd3333333333333	3fe6666666666666	bfb7857291bf7ad5	bfb1a415ed4f9c20	3fee87a8d6e40853	c0b0080f	c0839687	derived:projectiles.rs:dispense_shot+jar:ProjectileDispenseBehavior.execute@56-89
DISPENSE_SHOT	0	1	0	BOTTLE	3fe0000000000000	3fe0000000000000	3fe0000000000000	3fe0000000000000	3fe0000000000000	3fe0000000000000	0000000000000000	3ff6000000000000	0000000000000000	00000000	42b3ffff	derived:projectiles.rs:dispense_shot+jar:ProjectileDispenseBehavior.execute@56-89
WIND_DISPENSE	0	1	0	3fb999999999999a	3feccccccccccccd	3fc999999999999a	3fe999999999999a	3fd3333333333333	3fe6666666666666	bfb785729b280f14	3fedcb7d41743e96	bfa785729b280f13	jar:WindChargeItem.asProjectile@0-58
# The arrow family, the two hurting projectiles whose rows differ from a fireball's, and the
# shulker bullet: the 26.2 rows of `AbstractArrow`, `SpectralArrow`, `ThrownTrident`,
# `DragonFireball`, `WitherSkull` and `ShulkerBullet`, in that order. Each row's numbers are
# the jar's own arithmetic (`Mth.atan2`, `Mth.lerp`, `Vec3`, `Direction.getRandom`,
# `RandomSource.create`) for the law's inputs.
#
#   ARROW_FACE       <x rot> <y rot> <no physics> <vx> <vy> <vz> <x rot'> <y rot'>
#   ARROW_FALL       <in ground> <collides> <falls>
#   ARROW_START_FALL <vx> <vy> <vz> <d0>..<d2> <vx'> <vy'> <vz'>
#   ARROW_POTION     <in ground> <in ground time> <has potion> <wears off>
#   ARROW_PITCH      <draw> <pitch>
#   PIERCE           <level> <ignored> <an unseen id is hit> <spent>
#   SPECTRAL         <glow ticks> <glow amplifier>
#   TRIDENT_LOYALTY  <acceleration> <loyalty>
#   TRIDENT_RETURN   <pos x y z> <vel x y z> <feet x y z> <eye x y z> <loyalty> <pos' x y z> <vel' x y z>
#   TRIDENT_REACH    <pos x y z> <eye x y z> <width> <within reach>
#   TRIDENT_DESPAWN  <pickup allowed> <loyalty> <despawns>
#   TRIDENT_SETTLED  <in ground time> <settled>
#   TRIDENT_DEFLECT  <vx> <vy> <vz> <vx'> <vy'> <vz'>
#   TRIDENT_TOUCH    <owned by player> <has owner> <takes the touch>
#   TRIDENT_PICKUP   <super pickup> <no physics> <owned> <inventory adds> <picks up>
#   HURTING_ROW      <row> <gravity> <air drag> <water drag>
#   SKULL            <dangerous> <owner living> <target alive> <difficulty> <damage> <heal> <wither ticks> <inertia> <amplifier>
#   SKULL_RESIST     <dangerous> <wither can destroy> <resistance> <after>
#   SKULL_BLAST      <power> <fire> <source>
#   DRAGON_CLOUD     <radius per tick> <duration> <radius> <potion scale> <effect ticks> <effect amplifier>
#   DRAGON_LAND      <at x y z> <c0 x y z|--> <c1 x y z|--> <landed x y z>
#   DRAGON_SPLASH    <min x y z> <max x y z> <out min x y z> <out max x y z>
#   DRAGON_EVENT     <silent> <data>
#   SHULKER_CHASE    <vx> <vy> <vz> <dx> <dy> <dz> <vx'> <vy'> <vz'>
#   SHULKER_GROW     <dx> <dy> <dz> <dx'> <dy'> <dz'>
#   SHULKER_FALL     <vy> <vy'>
#   SHULKER_SELECT   <pos x y z> <target x y z|--> <height> <axis|-> <solid cells|-> <seed> <dir|-> <delta x y z> <steps>
#   SHULKER_MAINTAIN <pos x y z> <target x y z> <height> <dir|-> <steps> <stands on> <solid|-> <seed> <dir'|-> <delta x y z> <steps'>
#   SHULKER_HIT      <projectile can hit> <target no physics> <hits> <peaceful> <despawns> <hurt landed> <levitates>
#
ARROW_FACE	00000000	00000000	1	3fd3333333333333	bfe6666666666666	3fc999999999999a	c148cb36	c1c5e773	derived:projectiles.rs:arrow_face+jar:AbstractArrow.tick@398-484
ARROW_FACE	42060000	c32a0000	0	bff6666666666666	4000cccccccccccd	bfe3333333333333	42166fe2	c31ea3c5	derived:projectiles.rs:arrow_face+jar:AbstractArrow.tick@398-484
ARROW_FACE	42b40000	42340000	1	3fd0000000000000	bfe0000000000000	bfe8000000000000	4283134c	42014085	derived:projectiles.rs:arrow_face+jar:AbstractArrow.tick@398-484
ARROW_FACE	c1440000	43338000	0	4004000000000000	bfe0000000000000	3ff4000000000000	c13d4135	431c4979	derived:projectiles.rs:arrow_face+jar:AbstractArrow.tick@398-484
ARROW_FALL	1	1	0	jar:AbstractArrow.shouldFall@0-43
ARROW_FALL	1	0	1	jar:AbstractArrow.shouldFall@0-43
ARROW_FALL	0	0	0	jar:AbstractArrow.shouldFall@0-43
ARROW_START_FALL	4008000000000000	bfa99999a0000000	3fd99999a0000000	3f000000	3e800000	00000000	3fd3333338000000	bf647ae151eb8520	0000000000000000	jar:AbstractArrow.startFalling@0-65
ARROW_START_FALL	bff3333340000000	4004000000000000	0000000000000000	3e000000	3f600000	3f000000	bf9eb85207ae1480	3fdbfffff8000000	0000000000000000	jar:AbstractArrow.startFalling@0-65
ARROW_START_FALL	0000000000000000	bfc99999a0000000	3ff0000000000000	3f7ff972	00000000	3f400000	0000000000000000	8000000000000000	3fc3333340000000	jar:AbstractArrow.startFalling@0-65
ARROW_POTION	1	0	1	0	jar:Arrow.tick@46-106
ARROW_POTION	1	600	1	1	jar:Arrow.tick@46-106
ARROW_POTION	1	599	1	0	jar:Arrow.tick@46-106
ARROW_POTION	1	700	0	0	jar:Arrow.tick@46-106
ARROW_POTION	0	700	1	0	jar:Arrow.tick@46-106
ARROW_PITCH	00000000	3faaaaab	jar:AbstractArrow.onHitBlock@123-148
ARROW_PITCH	3f000000	3f99999a	jar:AbstractArrow.onHitBlock@123-148
ARROW_PITCH	3f7ff972	3f8ba390	jar:AbstractArrow.onHitBlock@123-148
PIERCE	0	0	1	0	jar:AbstractArrow.onHitEntity@156-191
PIERCE	1	0	1	0	jar:AbstractArrow.onHitEntity@156-191
PIERCE	1	1	1	0	jar:AbstractArrow.onHitEntity@156-191
PIERCE	2	2	1	0	jar:AbstractArrow.onHitEntity@156-191
PIERCE	3	3	1	0	jar:AbstractArrow.onHitEntity@156-191
PIERCE	3	4	1	1	jar:AbstractArrow.onHitEntity@156-191
SPECTRAL	200	0	jar:SpectralArrow.doPostHurtEffects@0-31
TRIDENT_LOYALTY	-5	0	jar:ThrownTrident.getLoyaltyFromItem@0-32
TRIDENT_LOYALTY	0	0	jar:ThrownTrident.getLoyaltyFromItem@0-32
TRIDENT_LOYALTY	3	3	jar:ThrownTrident.getLoyaltyFromItem@0-32
TRIDENT_LOYALTY	200	127	jar:ThrownTrident.getLoyaltyFromItem@0-32
TRIDENT_RETURN	4024000000000000	4051800000000000	4024000000000000	bfc999999999999a	3fb999999999999a	3fd3333333333333	4025000000000000	4050000000000000	4025000000000000	4025000000000000	405067ae147ae148	4025000000000000	1	4025000000000000	404ff7972474538f	4025000000000000	bfc7994758c84d9f	3fa75e024054ea71	3fd299c2ba023f96	derived:projectiles.rs:trident_return_step+jar:ThrownTrident.tick@147-223
TRIDENT_RETURN	c00a000000000000	4050000000000000	401e000000000000	3fe0000000000000	bfd0000000000000	0000000000000000	3fe0000000000000	4050000000000000	3fe0000000000000	3fe0000000000000	405067ae147ae148	3fe0000000000000	2	3fe0000000000000	4050031c432ca57a	3fe0000000000000	3fe0ae3cb8bc4a64	bfcbd76c7981b30d	bfb61c49ec437c75	derived:projectiles.rs:trident_return_step+jar:ThrownTrident.tick@147-223
TRIDENT_RETURN	0000000000000000	4059000000000000	0000000000000000	0000000000000000	0000000000000000	0000000000000000	0000000000000000	4050000000000000	0000000000000000	0000000000000000	405067ae147ae148	0000000000000000	3	0000000000000000	404f39f8a0902de0	0000000000000000	0000000000000000	bfc3333333333334	0000000000000000	derived:projectiles.rs:trident_return_step+jar:ThrownTrident.tick@147-223
TRIDENT_REACH	0000000000000000	4050000000000000	0000000000000000	3fe0000000000000	4050000000000000	3fe0000000000000	3f000000	1	jar:ThrownTrident.tick@120-146
TRIDENT_REACH	3ff3333333333333	405019999999999a	0000000000000000	3fe0000000000000	405067ae147ae148	3fe0000000000000	3f19999a	1	jar:ThrownTrident.tick@120-146
TRIDENT_REACH	4008000000000000	4050000000000000	0000000000000000	3fe0000000000000	4050000000000000	3fe0000000000000	3f000000	0	jar:ThrownTrident.tick@120-146
TRIDENT_REACH	3ff6666666666666	4050000000000000	0000000000000000	3fe0000000000000	4050000000000000	3fe0000000000000	3f19999a	1	jar:ThrownTrident.tick@120-146
TRIDENT_DESPAWN	1	2	0	jar:ThrownTrident.tickDespawn@0-35
TRIDENT_DESPAWN	0	2	1	jar:ThrownTrident.tickDespawn@0-35
TRIDENT_DESPAWN	1	0	1	jar:ThrownTrident.tickDespawn@0-35
TRIDENT_DESPAWN	0	0	1	jar:ThrownTrident.tickDespawn@0-35
TRIDENT_SETTLED	0	0	jar:ThrownTrident.tick@0-10
TRIDENT_SETTLED	4	0	jar:ThrownTrident.tick@0-10
TRIDENT_SETTLED	5	1	jar:ThrownTrident.tick@0-10
TRIDENT_DEFLECT	3ff0000000000000	c000000000000000	3fe0000000000000	3f947ae147ae147b	bfd999999999999a	3f847ae147ae147b	jar:ThrownTrident.onHitEntity@164-195
TRIDENT_DEFLECT	0000000000000000	bfd3333333333333	0000000000000000	0000000000000000	bfaeb851eb851eb8	0000000000000000	jar:ThrownTrident.onHitEntity@164-195
TRIDENT_TOUCH	1	1	1	jar:ThrownTrident.playerTouch@0-20
TRIDENT_TOUCH	0	1	0	jar:ThrownTrident.playerTouch@0-20
TRIDENT_TOUCH	0	0	1	jar:ThrownTrident.playerTouch@0-20
TRIDENT_PICKUP	1	0	0	0	1	jar:ThrownTrident.tryPickup@0-42
TRIDENT_PICKUP	0	1	1	1	1	jar:ThrownTrident.tryPickup@0-42
TRIDENT_PICKUP	0	1	0	1	0	jar:ThrownTrident.tryPickup@0-42
TRIDENT_PICKUP	0	0	1	1	0	jar:ThrownTrident.tryPickup@0-42
HURTING_ROW	DRAGON_FIREBALL	0000000000000000	3f733333	3f4ccccd	jar:WitherSkull.getInertia@0-16+AbstractHurtingProjectile.getInertia@0-5
HURTING_ROW	WITHER_SKULL	0000000000000000	3f733333	3f4ccccd	jar:WitherSkull.getInertia@0-16+AbstractHurtingProjectile.getInertia@0-5
HURTING_ROW	WITHER_SKULL_DANGEROUS	0000000000000000	3f3ae148	3f4ccccd	jar:WitherSkull.getInertia@0-16+AbstractHurtingProjectile.getInertia@0-5
HURTING_ROW	SHULKER_BULLET_BODY	3fa47ae147ae147b	3f800000	3f800000	jar:WitherSkull.getInertia@0-16+AbstractHurtingProjectile.getInertia@0-5
SKULL	1	1	1	NORMAL	41000000	00000000	200	3f3ae148	1	jar:WitherSkull.onHitEntity@0-212
SKULL	1	1	0	HARD	41000000	40a00000	800	3f3ae148	1	jar:WitherSkull.onHitEntity@0-212
SKULL	0	1	1	HARD	41000000	00000000	800	3f733333	1	jar:WitherSkull.onHitEntity@0-212
SKULL	1	0	1	EASY	40a00000	00000000	0	3f3ae148	1	jar:WitherSkull.onHitEntity@0-212
SKULL	0	0	0	PEACEFUL	40a00000	40a00000	0	3f733333	1	jar:WitherSkull.onHitEntity@0-212
SKULL_RESIST	1	1	3f666666	3f4ccccd	jar:WitherSkull.getBlockExplosionResistance@0-25
SKULL_RESIST	1	1	3e99999a	3e99999a	jar:WitherSkull.getBlockExplosionResistance@0-25
SKULL_RESIST	1	0	3f666666	3f666666	jar:WitherSkull.getBlockExplosionResistance@0-25
SKULL_RESIST	0	1	3f666666	3f666666	jar:WitherSkull.getBlockExplosionResistance@0-25
SKULL_BLAST	3f800000	0	MOB	jar:WitherSkull.onHit@0-44
DRAGON_CLOUD	3bda740e	600	40400000	3e800000	1	1	jar:DragonFireball.onHit@117-177
DRAGON_LAND	3fe0000000000000	4050000000000000	3fe0000000000000	3fe0000000000000	4050000000000000	3fe0000000000000	-	-	-	3fe0000000000000	4050000000000000	3fe0000000000000	derived:projectiles.rs:dragon_fireball_cloud_lands_at+jar:DragonFireball.onHit@180-258
DRAGON_LAND	3fe0000000000000	4050000000000000	3fe0000000000000	4014000000000000	4050000000000000	3fe0000000000000	3ff8000000000000	4050000000000000	3fe0000000000000	3ff8000000000000	4050000000000000	3fe0000000000000	derived:projectiles.rs:dragon_fireball_cloud_lands_at+jar:DragonFireball.onHit@180-258
DRAGON_LAND	3fe0000000000000	4050000000000000	3fe0000000000000	-	-	-	-	-	-	3fe0000000000000	4050000000000000	3fe0000000000000	derived:projectiles.rs:dragon_fireball_cloud_lands_at+jar:DragonFireball.onHit@180-258
DRAGON_LAND	0000000000000000	4050000000000000	0000000000000000	400f333333333333	4050f9999999999a	0000000000000000	-	-	-	0000000000000000	4050000000000000	0000000000000000	derived:projectiles.rs:dragon_fireball_cloud_lands_at+jar:DragonFireball.onHit@180-258
DRAGON_LAND	0000000000000000	4050000000000000	0000000000000000	4010666666666666	4050000000000000	0000000000000000	-	-	-	0000000000000000	4050000000000000	0000000000000000	derived:projectiles.rs:dragon_fireball_cloud_lands_at+jar:DragonFireball.onHit@180-258
DRAGON_SPLASH	0000000000000000	4050000000000000	0000000000000000	3ff0000000000000	4050400000000000	3ff0000000000000	c010000000000000	404f000000000000	c010000000000000	4014000000000000	4050c00000000000	4014000000000000	jar:DragonFireball.onHit@40-65
DRAGON_SPLASH	c004000000000000	4051900000000000	400c000000000000	c004000000000000	4051900000000000	400c000000000000	c01a000000000000	4051100000000000	bfe0000000000000	3ff8000000000000	4052100000000000	401e000000000000	jar:DragonFireball.onHit@40-65
DRAGON_EVENT	0	1	jar:DragonFireball.onHit@261-284
DRAGON_EVENT	1	-1	jar:DragonFireball.onHit@261-284
SHULKER_CHASE	3fd3333333333333	bfb999999999999a	0000000000000000	3feccccccccccccd	bfe3333333333333	3fc999999999999a	3fdae147ae147ae2	bfc999999999999a	3fa47ae147ae147c	jar:ShulkerBullet.tick@134-182
SHULKER_CHASE	0000000000000000	0000000000000000	0000000000000000	bff0000000000000	3ff0000000000000	0000000000000000	bfc999999999999a	3fc999999999999a	0000000000000000	jar:ShulkerBullet.tick@134-182
SHULKER_GROW	3feccccccccccccd	bfeccccccccccccd	0000000000000000	3fed851eb851eb85	bfed851eb851eb85	0000000000000000	jar:ShulkerBullet.tick@77-130
SHULKER_GROW	3fc999999999999a	bfb999999999999a	3fc3333333333333	3fca3d70a3d70a3d	bfba3d70a3d70a3d	3fc3ae147ae147ad	jar:ShulkerBullet.tick@77-130
SHULKER_GROW	3ff0000000000000	bff0000000000000	0000000000000000	3ff0000000000000	bff0000000000000	0000000000000000	jar:ShulkerBullet.tick@77-130
SHULKER_FALL	3fd3333333333333	3fd0a3d70a3d70a4	derived:projectiles.rs:shulker_bullet_fall+jar:ShulkerBullet.getDefaultGravity@0
SHULKER_FALL	bfa47ae147ae147b	bfb47ae147ae147b	derived:projectiles.rs:shulker_bullet_fall+jar:ShulkerBullet.getDefaultGravity@0
SHULKER_SELECT	3fd3333333333333	4050200000000000	3fd3333333333333	3fe0000000000000	4050000000000000	3fe0000000000000	3fe66666	Y	-	7	-	3faf5a7d01c26648	3fbf5a7ce267e945	3faf5a7d01c26648	20	derived:projectiles.rs:shulker_bullet_select+jar:ShulkerBullet.selectNextMoveDirection@0-641
SHULKER_SELECT	3fe0000000000000	4050200000000000	3fe0000000000000	4023000000000000	4050000000000000	3fe0000000000000	3fe66666	Y	-	7	west	bfc3333333333333	0000000000000000	0000000000000000	50	derived:projectiles.rs:shulker_bullet_select+jar:ShulkerBullet.selectNextMoveDirection@0-641
SHULKER_SELECT	3fe0000000000000	4050200000000000	3fe0000000000000	4016000000000000	4050000000000000	4016000000000000	3fe66666	X	4/64/5,5/63/5,5/65/5,5/64/4,5/64/6,6/64/5	99	east	3fc3333333333333	0000000000000000	0000000000000000	50	derived:projectiles.rs:shulker_bullet_select+jar:ShulkerBullet.selectNextMoveDirection@0-641
SHULKER_SELECT	3fe0000000000000	4050200000000000	3fe0000000000000	-	-	-	00000000	-	-	12345	-	0000000000000000	bfc3333333333333	0000000000000000	20	derived:projectiles.rs:shulker_bullet_select+jar:ShulkerBullet.selectNextMoveDirection@0-641
SHULKER_SELECT	3fe0000000000000	4050200000000000	3fe0000000000000	401a000000000000	4050000000000000	3fe0000000000000	3fe66666	X	-	31	east	3fc3333333333333	0000000000000000	0000000000000000	50	derived:projectiles.rs:shulker_bullet_select+jar:ShulkerBullet.selectNextMoveDirection@0-641
SHULKER_SELECT	3fe0000000000000	4050200000000000	3fe0000000000000	3fe0000000000000	4051800000000000	3fe0000000000000	3fe66666	Y	0/65/0,0/66/0,0/64/0	2024	down	0000000000000000	bfc3333333333333	0000000000000000	20	derived:projectiles.rs:shulker_bullet_select+jar:ShulkerBullet.selectNextMoveDirection@0-641
SHULKER_MAINTAIN	3fe0000000000000	4050200000000000	3fe0000000000000	3fe0000000000000	4050000000000000	4012000000000000	3fe66666	up	1	0	-	5	north	0000000000000000	0000000000000000	bfc3333333333333	50	derived:projectiles.rs:shulker_bullet_maintain+jar:ShulkerBullet.tick@336-515
SHULKER_MAINTAIN	3fe0000000000000	4050200000000000	3fe0000000000000	3fe0000000000000	4050000000000000	401a000000000000	3fe66666	south	4	1	1/64/6,0/65/6,0/63/6,0/64/5,0/64/7,-1/64/6	77	south	0000000000000000	0000000000000000	3fc3333333333333	40	derived:projectiles.rs:shulker_bullet_maintain+jar:ShulkerBullet.tick@336-515
SHULKER_MAINTAIN	3fe0000000000000	4050200000000000	3fe0000000000000	4023000000000000	4050000000000000	4012000000000000	3fe66666	south	3	0	-	5	south	0000000000000000	0000000000000000	0000000000000000	2	derived:projectiles.rs:shulker_bullet_maintain+jar:ShulkerBullet.tick@336-515
SHULKER_MAINTAIN	3fe0000000000000	4050200000000000	3fe0000000000000	3fe0000000000000	4050000000000000	3ff8000000000000	3fe66666	up	2	0	-	13	-	0000000000000000	3fac85d6621afdc0	3fc1d3a60f2484a7	30	derived:projectiles.rs:shulker_bullet_maintain+jar:ShulkerBullet.tick@336-515
SHULKER_HIT	1	0	1	0	0	1	1	jar:ShulkerBullet.canHitEntity@0-20+checkDespawn@0-17
SHULKER_HIT	1	1	0	1	1	0	0	jar:ShulkerBullet.canHitEntity@0-20+checkDespawn@0-17
SHULKER_HIT	0	0	0	0	0	0	0	jar:ShulkerBullet.canHitEntity@0-20+checkDespawn@0-17
"#;

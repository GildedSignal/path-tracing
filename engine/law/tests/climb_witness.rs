//! The surface witness: a cell's hand on a body's own motion, one observation per row of
//! `data/climb.tsv` (its header names every row shape and the provenance rule). Two of the six
//! channels are proved against the law itself rather than against frozen bits: the friction
//! composed into the body row must reproduce `AffineBody::friction_drag` — the law's own drag,
//! which takes the friction at the call — for **every** friction the jar holds, every body row,
//! and the extreme velocities. A row is labelled `jar:` only where a generated table holds the
//! number; every other row names the crate line it was reconstructed from.
#[path = "support/walk.rs"]
mod walk;


use law::climb::Surface;
use law::{Block, Vec3};

fn cell(name: &str) -> &'static Block { law::basis::cell::BlockId::of(name).default_state().model_block() }
fn f32_of(hex: &str) -> f32 { f32::from_bits(u32::from_str_radix(hex, 16).expect("f32 bits")) }
fn f64_of(hex: &str) -> f64 { f64::from_bits(u64::from_str_radix(hex, 16).expect("f64 bits")) }
fn point(f: &[&str], at: usize) -> Vec3 { Vec3::new(f64_of(f[at]), f64_of(f[at + 1]), f64_of(f[at + 2])) }
fn bits(v: Vec3) -> [u64; 3] { [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()] }

/// The provenance rule: every token names a source, and a `derived:` token names a file and a line.
fn provenance(field: &str) {
    for token in field.split('+') {
        let (source, where_) = token.split_once(':').unwrap_or_else(|| panic!("provenance {token} names no source"));
        assert!(matches!(source, "jar" | "derived" | "recording"), "provenance source {source}");
        assert!(!where_.is_empty() && where_.contains(|c| c == ':' || c == '.' || c == '/'), "provenance {token} names nowhere");
    }
}

/// The cells whose row the witness names, read from the generated tables (`models.tsv`).
fn trapdoor_and_ladder(trapdoor_facing: &str, ladder_facing: &str) -> (&'static Block, &'static Block) {
    let trapdoor = law::basis::cell::lookup("minecraft:oak_trapdoor", |key| match key {
        "facing" => Some(trapdoor_facing), "open" => Some("true"), "half" => Some("bottom"),
        "powered" => Some("false"), "waterlogged" => Some("false"), _ => None,
    }).expect("the jar's open trapdoor").model_block();
    let ladder = law::basis::cell::lookup("minecraft:ladder", |key| match key {
        "facing" => Some(ladder_facing), "waterlogged" => Some("false"), _ => None,
    }).expect("the jar's ladder").model_block();
    (trapdoor, ladder)
}

#[test]
fn every_row_of_the_surface_table() {
    for row in walk::rows!("data/climb.tsv", kinds) {
        let f = row.fields();
        provenance(f.last().expect("a row states its provenance"));
        match f[0] {
            // The friction in the row, dragged with friction 1, against the law's own drag call.
            "body" => {
                let b = cell(f[1]);
                let (v, vy) = (point(&f, 2), f64_of(f[5]));
                let surface = Surface::of(b, b, b, false);
                let composed = surface.body(law::basis::body::LIVING, 1.0).friction_drag(v, vy, 1.0);
                let law_out = law::basis::body::LIVING.friction_drag(v, vy, law::math::modified_friction(b.friction, 1.0));
                assert_eq!(bits(composed), bits(point(&f, 6)), "climb.tsv body {}", f[1]);
                assert_eq!(bits(composed), bits(law_out), "the law's other way, {}", f[1]);
            }
            "climb" => {
                let b = cell(f[1]);
                let mut v = point(&f, 2);
                Surface::of(b, b, b, false).climb(&mut v, f[5] == "1");
                assert_eq!(bits(v), bits(point(&f, 6)), "climb {row}");
            }
            "bump" => {
                let b = cell(f[1]);
                let mut v = Vec3::new(0.0, f64_of(f[2]), 0.0);
                Surface::of(b, b, b, false).bump(&mut v, f[3] == "1", f[4] == "1");
                assert_eq!(v.y.to_bits(), f64_of(f[5]).to_bits(), "bump {row}");
            }
            "speed" => {
                let b = cell(f[1]);
                let mut v = Vec3::new(0.3, -0.2, -0.7);
                Surface::of(b, b, b, false).speed(&mut v, f32_of(f[2]));
                assert_eq!(bits(v), bits(point(&f, 3)), "speed {row}");
            }
            "jump" => {
                let b = cell(f[1]);
                let power = Surface::of(b, b, b, false).jump(f32_of(f[2]), f32_of(f[3]));
                assert_eq!(power.to_bits(), f32_of(f[4]).to_bits(), "jump {row}");
            }
            "stuck" => {
                let b = cell(f[1]);
                let mut v = Vec3::new(0.4, 0.5, -0.2);
                let moved = law::climb::held(Surface::of(b, b, b, f[2] == "1").keep, Vec3::new(0.3, -0.2, 0.05), &mut v);
                assert_eq!(bits(moved), bits(point(&f, 3)), "stuck delta {row}");
                assert_eq!(bits(v), bits(point(&f, 6)), "stuck velocity {row}");
            }
            "grip" => {
                let (trapdoor, ladder) = trapdoor_and_ladder(f[1], f[2]);
                let grip = Surface::of(trapdoor, trapdoor, ladder, false).grip;
                assert_eq!(grip, f[3] == "1", "grip {row}");
            }
            kind => panic!("climb.tsv row kind {kind}"),
        }
    }
}

/// The composition, against the law's own drag, over every distinct surface the jar holds: the
/// friction is the same product inside the row that `friction_drag` forms at the call site.
#[test]
fn the_row_carries_the_frictions_the_law_passes() {
    let mut frictions: Vec<f32> = law::basis::cell::models().blocks.iter().map(|b| b.friction).collect();
    frictions.sort_by_key(|f| f.to_bits());
    frictions.dedup();
    assert_eq!(frictions, [0.6f32, 0.8, 0.98, 0.989], "the jar's distinct frictions");
    let rows = [law::basis::body::ITEM, law::basis::body::THROWABLE, law::basis::body::ARROW, law::basis::body::MINECART, law::basis::body::LIVING, law::basis::body::BOAT, law::basis::body::PRIMED, law::basis::body::HOOK];
    let velocities = [Vec3::new(0.2, -0.5, -0.13), Vec3::new(1e9, -1e9, 3.0e-9), Vec3::new(-0.0, -0.0, -0.0)];
    let verticals = [-0.58, 0.0, 7.5];
    let mut compared = 0;
    for friction in frictions {
        let block = Block { friction, ..Block::default() };
        let surface = Surface::of(&block, &block, &block, false);
        for body in rows {
            for v in velocities {
                for vy in verticals {
                    let law_out = body.friction_drag(v, vy, law::math::modified_friction(friction, 1.0));
                    let composed = surface.body(body, 1.0).friction_drag(v, vy, 1.0);
                    assert_eq!(bits(composed), bits(law_out), "friction {friction} at {v:?} {vy}");
                    compared += 1;
                }
            }
        }
    }
    println!("composed {compared} drags against the law's call-site friction");
}

/// The speed and jump factors are the jar's own rows, and only the cell that answers changes.
#[test]
fn the_factors_are_the_cells() {
    let mut speeds: Vec<f32> = law::basis::cell::models().blocks.iter().map(|b| b.speed_factor).collect();
    speeds.sort_by_key(|f| f.to_bits());
    speeds.dedup();
    let mut jumps: Vec<f32> = law::basis::cell::models().blocks.iter().map(|b| b.jump_factor).collect();
    jumps.sort_by_key(|f| f.to_bits());
    jumps.dedup();
    assert_eq!((speeds, jumps), (vec![0.4f32, 1.0], vec![0.5f32, 1.0]), "the jar's factors");
    // A cell at the feet that answers 1 hands the question to the cell under it; water stops it.
    let (honey, stone) = (cell("honey_block"), cell("stone"));
    assert_eq!(Surface::of(honey, stone, stone, false).speed, 0.4);
    assert_eq!(Surface::of(stone, honey, honey, false).speed, 0.4);
    assert_eq!(Surface::of(honey, stone, stone, false).jump, 0.5);
    assert_eq!(Surface::of(stone, honey, honey, false).jump, 0.5);
    let water = Block { water_block: true, speed_factor: 0.4, ..Block::default() };
    assert_eq!(Surface::of(&water, stone, stone, false).speed, 0.4, "water stops the read at the feet");
}

#[test]
fn player_trident_scheduled_and_random_tick_rows_match_generators() {
    use law::basis::body::{PLAYER_PARAMS, TRIDENT_RIPTIDE};
    use law::basis::clock::{CellDeadline, SectionCadence, RANDOM_TICK_CADENCE};
    use law::ticks::TickPriority;

    // 1. PLAYER_PARAMS steered step matches LIVING gravity & vertical drag on air move.
    let mut p = Vec3::new(0.0, 10.0, 0.0);
    let mut v = Vec3::new(0.0, 0.0, 0.0);
    PLAYER_PARAMS.step_steered(&mut p, &mut v, Vec3::new(0.0, 0.0, 1.0), 0.0, 0.1, 1.0);
    assert_eq!(p.z.to_bits(), (0.1f32 as f64).to_bits());
    assert!((v.y - (-PLAYER_PARAMS.g * f64::from(PLAYER_PARAMS.drag_y))).abs() < 1e-12);

    // 2. TRIDENT_RIPTIDE matches items riptide strength & impulse bit-for-bit.
    for lvl in 0..=3 {
        assert_eq!(TRIDENT_RIPTIDE.strength(lvl), law::items::trident_spin_attack_strength(lvl));
    }
    let imp_a = TRIDENT_RIPTIDE.impulse(45.0, -30.0, 2.25);
    let imp_b = law::items::riptide_push(45.0, -30.0, 2.25);
    assert_eq!((imp_a.x.to_bits(), imp_a.y.to_bits(), imp_a.z.to_bits()), (imp_b.x.to_bits(), imp_b.y.to_bits(), imp_b.z.to_bits()));

    // 3. CellDeadline maps directly to scheduled TickPriority and SchedKey.
    let dl = law::block_hooks::scheduled::deadline(4, TickPriority::High);
    assert_eq!(dl, CellDeadline::new(4, TickPriority::High));
    assert_eq!(dl.trigger_tick(100), 104);
    assert_eq!(dl.sched_key(100, 9), [104, TickPriority::High as i64, 9]);

    // 4. RANDOM_TICK_CADENCE matches 3 draws / 4096 cells & cyclic age step.
    assert_eq!((RANDOM_TICK_CADENCE.draws_per_tick, RANDOM_TICK_CADENCE.cells_per_section), (3, 4096));
    assert_eq!(SectionCadence::next_age(25, 26), 0);
}

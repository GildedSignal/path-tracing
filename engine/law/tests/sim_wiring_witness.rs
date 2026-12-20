//! `sim_wiring_witness`: the bodies a summon makes, run by [`SimWorld`]'s own tick and held to the
//! law that makes them.
//!
//! Four subsystems were written as rows and stood with no world to run them in: [`law::minecart`]
//! and [`law::minecart`] (a cart's motion on the cells a world holds), [`law::projectiles`] (an
//! arrow's flight and the hit that ends it), [`law::crystal`] and [`law::dragon`] (a crystal that
//! never moves and the fight that heals from it). This file is the wiring, and what it proves is what
//! wiring can: **the world adds no number**. Each body is summoned through its `SimWorld` entry, ticked
//! by [`SimWorld::step_tick`]'s entity pass, and its position, velocity and flags are compared bit for
//! bit against the same law stepped on the double it was proven on — a rail map for the cart, a bare
//! [`law::projectiles::ArrowState`] for the arrow. A difference would be the world's, and there is none.
//!
//! The End's fight cannot be judged that way — nothing but the game states a fight's cadence — so its
//! claims are the jar's own rows read straight: `Fight`'s three counters fire on the ticks their
//! constants name (`@19-@261`), the dragon is made once at `origin + (0, 128, 0)` facing one
//! `nextFloat * 360` of the level's random (`createNewDragon @84-@130`), and `checkCrystals`
//! (`@25-@63`) spends one `nextInt(10)` a tick and one health every tenth.

use std::collections::HashMap;

use law::basis::cell::{BlockId, StateId};
use law::dragon;
use law::minecart::{CartConditions, CartKind, Facing, Minecart, RailShape};
use law::projectiles::{arrow_face, arrow_free_tick, ArrowState};
use law::sim::{cart_kind_name, cart_kind_of, SimPlayer, SimWorld};
use law::{BoxWorld, BlockPos, Vec3};

/// The bits of a point, as the judge compares them: two bodies agree when every field does.
fn bits(p: Vec3) -> (u64, u64, u64) {
    (p.x.to_bits(), p.y.to_bits(), p.z.to_bits())
}

fn rail_state() -> StateId {
    BlockId::of("rail").default_state().with("shape", RailShape::EastWest.property())
}

/// A straight east-west line of plain rail.
fn rail_line(from: i32, to: i32, y: i32, z: i32) -> Vec<BlockPos> {
    (from..=to).map(|x| [x, y, z]).collect()
}

/// The cart's row of the jar: a plain cart, on land, empty, nobody steering it.
fn cart_conditions() -> CartConditions {
    CartConditions { kind: CartKind::Rideable, ..CartConditions::default() }
}

/// `minecart_on_rail`'s own world (the corpus row): fourteen plain rails at `y = 1, z = 8` and a cart
/// summoned at `2.5 1 8.5` with `0.4` of motion east.
///
/// The cart is the world's, the rails are the world's cells, and the tick is
/// [`minecart::tick`] inside [`SimWorld::step_tick`]; the same law stepped on a bare map of the same
/// cells must agree on every bit, which is the whole claim of the wiring.
#[test]
fn a_cart_the_world_holds_runs_the_rails_the_world_holds() {
    let base = BoxWorld::default();
    let mut world = SimWorld::new(&base);
    let line = rail_line(1, 14, 1, 8);
    let state = rail_state();
    for &pos in &line {
        world.set_cell_raw(pos, state);
    }
    let cells: HashMap<BlockPos, StateId> = line.iter().map(|&pos| (pos, state)).collect();

    let at = Vec3::new(2.5, 1.0, 8.5);
    let motion = Vec3::new(0.4, 0.0, 0.0);
    let cart = world.summon_minecart(CartKind::Rideable, at, motion, 0.0);
    assert_eq!(world.cart_name(cart), "minecart", "the body names itself as the game registers it");
    assert_eq!(cart_kind_of("minecraft:minecart"), Some(CartKind::Rideable));
    assert_eq!(cart_kind_name(CartKind::Hopper), "hopper_minecart");
    assert_eq!(cart_kind_of("minecraft:cow"), None, "a cow is no cart");

    // The same body the summon made, stepped by the same law with no world to read: the double
    // `tests/rail_wire_witness.rs` judges the rows on.
    let mut bare = Minecart { position: at, velocity: motion };
    let mut facing = Facing::summoned(0.0);

    for tick in 1..=20 {
        let summary = world.step_tick();
        assert_eq!(summary.carts_ticked, 1, "the cart is in the entity pass at tick {tick}");
        let step = law::minecart::tick(&cells, &mut bare, cart_conditions(), &mut facing).expect("on the rail");
        let got = world.entities.pos(cart);
        assert_eq!(bits(got), bits(bare.position), "the world's cart parts from the law at tick {tick}");
        let velocity = world.entities.vel(cart);
        assert_eq!(bits(velocity), bits(bare.velocity), "the world's cart's velocity parts at tick {tick}");
        // The rail the cart is on afterwards is the cell the world stored, not a copy of the double's.
        let on = world.cart_rail(cart).expect("a cart on rails ends its tick on one");
        assert_eq!(on.cell, step.cell, "tick {tick}");
        assert_eq!(on.rail, step.rail, "tick {tick}");
        assert_eq!(on.rail.shape, RailShape::EastWest);
        assert_eq!(world.cart_facing(cart), facing, "the facing the move points at, tick {tick}");
    }
    assert!(world.entities.pos(cart).x > at.x, "the cart ran east down its own rail");
    // `Facing::turned`: a cart running east is turned a half turn from the spawn's zero, and the jar
    // flips the sprite instead of spinning it, so the yaw it reads is again `0` with `flipped` true
    // (`OldMinecartBehavior.tick @173-341`, the row `tests/rail_wire_witness.rs` walks).
    assert_eq!(world.cart_facing(cart).yaw.to_bits(), 0.0f32.to_bits());
    assert!(world.cart_facing(cart).flipped, "the about-face is the sprite's, not the body's");
}

/// An arrow loosed at a crystal: the flight is [`arrow_free_tick`]'s, the hit is
/// `AbstractArrow.onHitEntity` and the crystal's own `hurtServer` (`law::crystal::hurt`), and the
/// tick that removes one removes the other.
#[test]
fn an_arrow_the_world_looses_bursts_the_crystal_it_reaches() {
    let base = BoxWorld::default();
    let mut world = SimWorld::new(&base);
    let crystal = world.summon_end_crystal(Vec3::new(0.5, 59.0, 0.5), Vec3::default());
    assert_eq!((world.entities.half_w[world.living_entity_idx(crystal).as_usize()] * 2.0), law::crystal::END_CRYSTAL.width);
    assert!(!world.entities.flag(world.living_entity_idx(crystal), law::entity_table::EntityFlags::APPLY_GRAVITY), "a crystal's tick never runs move");

    let from = Vec3::new(4.5, 60.5, 0.5);
    let motion = Vec3::new(-1.0, 0.0, 0.0);
    let arrow = world.summon_arrow(from, motion, 0.0, 0.0);

    // The law's own flight from the same state, with nothing to clip against.
    let mut bare = ArrowState { pos: from, vel: motion, ..ArrowState::default() };
    let (mut bare_yaw, mut bare_pitch) = (0.0f32, 0.0f32);
    let mut hit = None;
    for tick in 1..=6 {
        let listed = !world.entities.is_removed(arrow);
        let summary = world.step_tick();
        // A body the world has let go is not walked again: `Projectile.tick`'s list is spent by the
        // same tick that removes it, which is why the count is one on the hit tick and zero after.
        assert_eq!(summary.arrows_ticked, usize::from(listed), "the arrow's pass at tick {tick}");
        if world.entities.is_removed(arrow) {
            hit.get_or_insert(tick);
            continue;
        }
        // `AbstractArrow.tick @398-484`: a flying arrow turns toward the velocity it starts the move
        // with, before the move and its drag — the bare arrow's own, read before its tick.
        let facing = bare.vel;
        assert!(arrow_free_tick(&mut bare, false, false));
        let got = world.arrow_state(arrow);
        assert_eq!(bits(got.pos), bits(bare.pos), "the world's arrow parts from the law at tick {tick}");
        assert_eq!(bits(got.vel), bits(bare.vel), "its velocity parts at tick {tick}");
        assert_eq!(got.in_ground, bare.in_ground);
        let (x_rot, y_rot) = arrow_face(bare_pitch, bare_yaw, facing, false);
        (bare_pitch, bare_yaw) = (x_rot, y_rot);
        assert_eq!(world.entities.pitch[arrow.as_usize()].to_bits(), bare_pitch.to_bits(), "the pitch at tick {tick}");
        assert_eq!(world.entities.yaw(arrow).to_bits(), bare_yaw.to_bits(), "the yaw at tick {tick}");
    }
    let hit = hit.expect("the arrow reached the crystal within six ticks");
    assert!(world.entities.is_removed(world.living_entity_idx(crystal)), "the crystal's own hurt row removed it at tick {hit}");
    assert!(!world.entities.flag(world.living_entity_idx(crystal), law::entity_table::EntityFlags::ALIVE), "and the body is dead at tick {hit}");
    let flown = world.arrow_state(arrow).pos.x;
    assert!(flown <= 4.5, "the arrow travelled west, toward the crystal");
}

/// The End's fight as the world holds it: the dragon `createNewDragon` makes, the crystals its own
/// scan finds, and the two cadences `EnderDragonFight.tick` runs.
///
/// The counts are the jar's constants, and they are read off the world's own summary rather than a
/// loop over entries: `TIME_BETWEEN_PLAYER_SCANS` is 20 with the counter starting at 21 (`@19-@261`,
/// "a fight scans on its first tick"), and `TIME_BETWEEN_CRYSTAL_SCANS` is 100.
#[test]
fn the_end_arena_ticks_the_fight_the_dragon_and_its_crystals() {
    let base = BoxWorld::default();
    let mut world = SimWorld::new(&base);
    let near = world.summon_end_crystal(Vec3::new(0.5, 128.0, 0.5), Vec3::default());
    let far = world.summon_end_crystal(Vec3::new(20.5, 128.0, 0.5), Vec3::default());
    world.setup_end_arena(dragon::ORIGIN);
    // `EnderDragonFight.init` makes the fight and no dragon: the fight's first tick does.
    assert_eq!(world.arena.as_ref().expect("setup_end_arena makes the fight").dragon, None);

    // The player the fight's own scan counts: `findAlivePlayers` reads the server players the level
    // holds, and the law's is the scenario's one body, well inside the 192 blocks it reaches.
    world.player = Some(SimPlayer::at(Vec3::new(0.5, 40.0, 0.5), 0.0, 0.0));

    let (mut player_scans, mut crystal_scans) = (0usize, 0usize);
    let mut found = None;
    let mut dragon_body = usize::MAX;
    for tick in 1..=200 {
        let summary = world.step_tick();
        assert_eq!(summary.arena_ticks, 1, "the fight ticks once per world tick, at tick {tick}");
        if tick == 1 {
            // `createNewDragon`, run by the fight before the entity list: the dragon is born and takes
            // its first tick in the same world tick.
            dragon_body = world.arena.as_ref().unwrap().dragon.expect("the fight's first tick makes the dragon");
            let body = world.living_snapshot(dragon_body);
            assert_eq!(body.health, dragon::MAX_HEALTH);
            assert!(body.no_physics && !body.apply_gravity, "EnderDragon.<init>@274 turns the sweep off");
            assert!(body.dragon.is_some(), "the dragon carries its own tick state; the scan below is its own");
            // The body is short of its maximum, so the heal has something to do.
            world.entities.set_health(world.living_entity_idx(dragon_body), 100.0);
        }
        let (tick_count, players, crystals, nearest) = {
            let arena = world.arena.as_ref().expect("still there");
            let d = world.living_dragon(dragon_body).expect("the dragon carries its tick");
            (d.tick_count, arena.players, arena.fight.crystals, d.nearest_crystal)
        };
        assert_eq!(tick_count, tick as i32, "the dragon's own tickCount");
        if crystals == 0 {
            crystal_scans += 1;
        }
        if world.arena.as_ref().unwrap().fight.players == 0 {
            player_scans += 1;
            // The first scan of the run finds the player; then it is carried past the radius, and the
            // next scan is what loses it — a scan, not a memory.
            match tick {
                1 => assert_eq!(players, 1, "the scan finds the player inside the fight's reach"),
                21 => assert_eq!(players, 0, "the scan stops counting a player carried past it"),
                _ => {}
            }
            if tick == 1 {
                world.player.as_mut().expect("just placed").state.position = Vec3::new(200.5, 40.0, 0.5);
            }
        }
        if found.is_none() {
            found = nearest;
        }
    }
    // Ticks 1, 21, 41 ... 181 for the player scan (`players` starts at 21, so the first tick fires
    // and every twentieth after it), and 100 and 200 for the crystal scan.
    assert_eq!(player_scans, 10, "one player scan every {} ticks", dragon::TIME_BETWEEN_PLAYER_SCANS);
    assert_eq!(crystal_scans, 2, "one crystal scan every {} ticks", dragon::TIME_BETWEEN_CRYSTAL_SCANS);
    assert_eq!(found, Some(near), "the scan takes the nearest crystal inside the dragon's reach");
    assert_ne!(found, Some(far), "and not the farther one, though both stand in reach");
    let health = world.entities.health[world.living_entity_idx(dragon_body).as_usize()];
    assert!(health > 100.0, "checkCrystals healed the dragon it stands beside: {health}");
    assert!(health <= dragon::MAX_HEALTH, "and never past its maximum: {health}");

    // The crystal the heal reads going away: the jar's `isRemoved()` branch clears it, and the next
    // scan is what finds another.
    world.entities.set_flag(world.living_entity_idx(near), law::entity_table::EntityFlags::REMOVED, true);
    world.entities.set_flag(world.living_entity_idx(near), law::entity_table::EntityFlags::ALIVE, false);
    world.step_tick();
    let nearest = world.living_dragon(dragon_body).unwrap().nearest_crystal;
    assert_ne!(nearest, Some(near), "a removed crystal is dropped");
}

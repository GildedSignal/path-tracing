//! `sim_unblock_witness`: the entries `SimWorld` now offers the judge, one witness each.
//!
//! Five groups of rows, all of them `sim.rs`'s own wiring and none of them a second copy of a rule a
//! module already states:
//!
//! - **one entity list.** `ServerLevel` walks one `entityTickList` in entity id order, so the
//!   falling bodies, the items and the primed blocks share the level's one counter and one walk.
//!   The row a reader gets wrong is the counter: an item given its own numbers moves before a
//!   falling block that was made first, and the four `box_*` scenarios that part on a block's
//!   landing against an item's sweep are where nature catches it.
//! - **the cell a body reads.** An item's friction is `getBlockPosBelowThatAffectsMyMovement`'s
//!   answer, which is the **main supporting block** (a cell the box only grazes the corner of
//!   counts) and not the cell under the box's middle; the fluid current pushes a living body before
//!   its own tick; and a body the `noPhysics` push took meets no fluid at all.
//! - **the hands.** `use`, `use on`, `release` and `attack` are `player.rs`'s and `interact`/
//!   `place`/`combat`'s rows, driven by the body `SimWorld` holds.
//! - **the primed block and the bed.** `tnt.rs`'s fuse and body, and `interact::bed_use` over the
//!   level's own `DimensionSurface`.
//! - **the sky's clock.** `/time set`'s markers move the day clock forward, and the daylight
//!   detector reads it on its own `% 20` beat.
//! - **the cart's ground flag**, which no tick writes.
//!
//! `# source: jar` where a number stands on a nature trace — the TNT body's first two lines
//! (`E 0`/`E 1` of `tnt_primed-min`), the cart's `on_ground` (`minecart_on_rail`), the daylight
//! detector's power after `time set night` (`cmd_time`). The rest are the rows' own arithmetic,
//! held where a reader could invert them.

use law::basis::cell::{BlockId, StateId};
use law::interact::{Hand, HandUse};
use law::items_law::UseOnCell;
use law::sim::{SimLivingEntity, SimPlayer, SimTnt, SimWorld, Stack};
use law::neighbor::Direction;
use law::{BoxWorld, Vec3};

/// Flat stone under everything: the floor every body below stands on.
fn ground() -> BoxWorld {
    let mut world = BoxWorld::default();
    world.fill(
        [-32, -1, -32],
        [32, -1, 32],
        BlockId::of("stone").default_state().model_block().clone(),
    );
    world
}

/// The same floor one cell higher, so a body at `y = 1` stands on `y = 0` stone.
fn pad(base: &mut BoxWorld) {
    base.fill(
        [-32, 0, -32],
        [32, 0, 32],
        BlockId::of("stone").default_state().model_block().clone(),
    );
}

/// A body of `kind` standing at `at`, the way the judge's `summon` places one.
fn body(kind: &str, at: Vec3) -> SimLivingEntity {
    let mut entity = SimLivingEntity::of_kind(kind).expect("the law holds this kind's row");
    entity.position = at;
    entity
}

// ============================================================================
// One entity list: the level's one counter, and the walk that reads it
// ============================================================================

/// `ServerLevel.getNextEntityId` numbers every body in the level from one counter, whatever its
/// kind: the item the world drops second is not id 1 because a falling block was born first. This
/// is the row the merged walk reads, and the one a lane gets wrong by giving a kind its own list
/// with its own numbering.
#[test]
fn every_body_takes_its_id_from_the_levels_one_counter() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let sand = BlockId::of("sand").default_state();
    let item = world.spawn_item_loaded(Vec3::new(0.5, 2.0, 0.5), "minecraft:stone", None, None);
    assert_eq!(world.items[item].body.id, 1, "the first body is the level's id 1");
    let _falling = world.spawn_falling_block([2, 4, 2], sand);
    let tnt = world.summon_tnt(Vec3::new(4.5, 2.0, 4.5), Vec3::default());
    let other = world.spawn_item_loaded(Vec3::new(6.5, 2.0, 6.5), "minecraft:stone", None, None);
    assert_eq!(world.tnt[tnt].id, 3);
    assert_eq!(world.items[other].body.id, 4, "the counter is the level's, not a list's");
    // The falling body is born during the cells' phase of the tick the next `step_tick` runs, so it
    // joins the level's list there; its id is already the one the counter gave it.
    assert_eq!(world.falling_blocks.len(), 0, "a born body waits for the entity pass");
    world.step_tick();
    assert_eq!(world.falling_blocks[0].id, 2, "and takes its turn in id order with the items");
}

/// A body born before the pass is walked by it, and the walk counts it once: the item and the
/// falling block are two of the level's lists and one tick's entity phase ticks both.
#[test]
fn one_tick_walks_every_list_of_the_level() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let sand = BlockId::of("sand").default_state();
    world.spawn_item_loaded(Vec3::new(0.5, 4.0, 0.5), "minecraft:stone", None, None);
    world.spawn_falling_block([2, 6, 2], sand);
    world.summon_tnt(Vec3::new(4.5, 4.0, 4.5), Vec3::default());
    let tick = world.step_tick();
    assert_eq!(
        (tick.items_ticked, tick.falling_blocks_ticked, tick.tnt_ticked),
        (1, 1, 1),
        "one tick, three lists, one entity phase"
    );
}

// ============================================================================
// The cell a body reads: the support under its box, the current it stands in
// ============================================================================

/// `ItemEntity.getBlockPosBelowThatAffectsMyMovement` is `getOnPos(0.999999f)`, and its answer is
/// `Entity.mainSupportingBlockPos` — the nearest cell the feet's plane meets, whatever the box's
/// *middle* is over. A body resting one corner of its box on ice therefore reads the ice's `0.98`
/// and not the `0.6` of the air cell under its centre: `box_02`'s item is the corner case that part
/// the `vx` of eleven `box_*` scenarios until the support was read.
#[test]
fn an_item_reads_the_friction_of_the_cell_its_box_rests_on() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    world.set_cell_raw([1, 0, 1], BlockId::of("ice").default_state());
    // x and z both at 2.01: the box (1.885..2.135) hangs over the ice at (1,0,1) by a tenth of a
    // block, and the cell under the body's middle - (2,0,2), air - is not the cell it stands on.
    let item = world.spawn_item_loaded(Vec3::new(2.01, 1.0, 2.01), "minecraft:stone", None, None);
    world.items[item].body.velocity = Vec3::new(0.1, 0.0, 0.0);
    world.step_tick();
    let body = &world.items[item].body;
    assert!(body.on_ground, "the ice's top face is where the box comes to rest");
    // `ItemEntity.tick 285-304`: f = getAirDrag() = 0.98f, f *= getFriction() = 0.98f for ice, the
    // product in `f32` — 0.9604000449180603 — then applied to the horizontal speed.
    assert_eq!(body.velocity.x.to_bits(), (0.1 * 0.9604000449180603f64).to_bits(), "the ice's friction, not air's 0.6");
    assert!(body.velocity.x > 0.09, "a 0.6 read would have cut it to 0.0588");
}

/// `LavaFluid.entityInside` runs only for a body `Entity.isAffectedByBlocks` accepts, and that is
/// `!noPhysics`: a body whose box clashes is pushed out (`moveTowardsClosestSpace`) and meets no
/// fluid on the way. `box_23-min`'s item is buried in the stone it landed inside and rises through
/// a lava cell above it; the law burned it three times and `Health 5` is what nature kept.
#[test]
fn a_body_the_push_took_meets_no_lava() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let stone = BlockId::of("stone").default_state();
    for y in 1..=3 {
        world.set_cell_raw([1, y, 1], stone.clone());
    }
    let lava = StateId::of(BlockId::of("lava"), &[("level", "0")]);
    for y in 1..=3 {
        for (dx, dz) in [(1, 0), (0, 1)] {
            world.set_cell_raw([1 + dx, y, 1 + dz], lava.clone());
        }
    }
    // The box (0.875..1.125 of x and z) is inside the stone column at (1,1,1): `noPhysics` is true,
    // so the tick pushes it out and `applyEffectsFromBlocks` reads nothing.
    let item = world.spawn_item_loaded(Vec3::new(1.0, 1.1, 1.0), "minecraft:redstone", None, None);
    assert_eq!(world.items[item].body.health, 5, "`ItemEntity.health` starts at five");
    world.step_tick();
    assert_eq!(world.items[item].body.health, 5, "a pushed body is inside no block and no fluid");
    assert!(!world.items[item].removed, "and it is not discarded");
}

/// `Entity.baseTick` → `updateFluidInteraction` → `Tracker.applyCurrentTo 0-137` runs for every body,
/// living ones included: a current pushes before the body's own tick reads its speed. `smoke`'s cow
/// is the witness — the water that reached it at tick 30 carries it -0.0079 a tick, and the law that
/// read the tracker's height and not its current stood still.
#[test]
fn a_current_carries_a_living_body_before_its_own_tick() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let source = StateId::of(BlockId::of("water"), &[("level", "0")]);
    let flowing = StateId::of(BlockId::of("water"), &[("level", "1")]);
    world.set_cell_raw([1, 1, 1], source);
    world.set_cell_raw([2, 1, 1], flowing);
    let cow = world.spawn_living(body("minecraft:cow", Vec3::new(2.5, 1.0, 1.5)));
    world.step_tick();
    let pushed = world.living_entities[cow].velocity.x;
    assert!(pushed > 0.0, "the flow runs away from the source at x=1, so the body is pushed +x: {pushed}");
}

// ============================================================================
// The hands: `use`, `use on`, `release`
// ============================================================================

/// `Item.use`'s `BLOCKS_ATTACKS` branch: the shield is raised on a hold of `72000` ticks, the body
/// says it is using an item while it stands, and the release is what ends it — never the clock.
#[test]
fn a_raised_shield_holds_until_the_hand_lets_go() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let mut player = SimPlayer::at(Vec3::new(0.5, 1.0, 0.5), 0.0, 0.0);
    player.slots.insert(0, Stack { item: "minecraft:shield", count: 1 });
    world.player = Some(player);
    let start = world.use_item(Hand::Main);
    assert_eq!(start, law::interact::UseStart::Holding { ticks: law::interact::HELD_USE_TICKS });
    let player = world.player.as_ref().expect("a placed player");
    assert!(player.state.profile.using_item, "`isUsingItem` stands while the hold runs");
    assert_eq!(player.using.map(|using| using.remaining), Some(law::interact::HELD_USE_TICKS));
    // A tick spends one, and the hold is not over.
    world.step_tick();
    assert!(world.player.as_ref().expect("a player").state.profile.using_item);
    assert!(world.release_use(), "the release finds the use running");
    assert!(!world.player.as_ref().expect("a player").state.profile.using_item);
    assert!(!world.release_use(), "a second release has nothing to end");
    assert_eq!(
        world.player.as_ref().expect("a player").slots.get(&0).map(|s| s.count),
        Some(1),
        "a shield is not spent by being raised"
    );
}

/// Bread is a consumable at `1.6s` → `32` ticks: the countdown finishes the use itself, the body
/// eats `nutrition 5` with its `6.0` saturation, and the one stack is spent. `10 → 15` is the row
/// `player_eat_bread` plays.
#[test]
fn bread_finishes_on_its_own_countdown_and_feeds_the_body() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let mut player = SimPlayer::at(Vec3::new(0.5, 1.0, 0.5), 0.0, 0.0);
    player.slots.insert(0, Stack { item: "minecraft:bread", count: 1 });
    player.state.food_level = 10;
    player.state.saturation = 0.0;
    player.state.exhaustion = 0.0;
    world.player = Some(player);
    assert_eq!(world.use_item(Hand::Main), law::interact::UseStart::Holding { ticks: 32 });
    for _ in 0..31 {
        world.step_tick();
    }
    assert_eq!(world.player.as_ref().expect("a player").state.food_level, 10, "31 of 32");
    world.step_tick();
    let player = world.player.as_ref().expect("a player");
    assert_eq!(player.state.food_level, 15, "`FoodData.eat`: 10 + nutrition 5");
    assert_eq!(player.state.saturation.to_bits(), 6.0f32.to_bits(), "the baked saturation, under the new level");
    assert!(player.using.is_none(), "the countdown ends the hold");
    assert!(!player.state.profile.using_item);
    assert!(player.slots.get(&0).is_none(), "the one loaf is spent");
}

/// `BlockItem.place` through `place::torch_place`: the click's face names the cell the torch lands
/// in, the standing torch is the floor state the look offers first, the write is the jar's fork
/// `11`, and the hand spends its one.
#[test]
fn a_torch_lands_on_the_cell_the_face_names() {
    let mut base = ground();
    pad(&mut base);
    let mut world = SimWorld::new(&base);
    let mut player = SimPlayer::at(Vec3::new(0.5, 1.0, 0.5), 90.0, 30.0);
    player.slots.insert(0, Stack { item: "minecraft:torch", count: 1 });
    world.player = Some(player);
    assert_eq!(law::items_law::use_on_cell("minecraft:torch"), UseOnCell::Place);
    let answer = world.use_item_on([3, 0, 3], Direction::Up, Hand::Main);
    assert!(
        matches!(answer, Some(HandUse::Wrote { flags: 11, .. })),
        "the click places a torch, and the fork is `BlockItem.placeBlock`'s 11: {answer:?}"
    );
    let placed = world.cell([3, 1, 3]);
    assert_eq!(placed.block().name(), "torch", "a floor click stands a standing torch");
    assert_eq!(world.player.as_ref().expect("a player").slots.get(&0).map(|s| s.count), None, "the stack is spent");
    // A hand that holds nothing places nothing: the cell's own `useWithoutItem` answers, and a
    // stone floor answers `PASS`.
    assert_eq!(world.use_item_on([3, 0, 3], Direction::Up, Hand::Main), Some(HandUse::Pass));
}

// ============================================================================
// The primed block and the bed
// ============================================================================

/// `EntityTypes.TNT` behind `setFuse(80)`, at the position the command names and nowhere else: the
/// first tick is gravity alone (`-0.04` then the `0.98` air drag, `-0.0392`) and the fuse counts
/// down from 80. Both numbers are `tnt_primed-min`'s own `E 1` line, so this is a jar row, not the
/// law's reading of itself.
#[test]
fn a_summoned_primed_block_sits_where_it_was_named_and_keeps_its_fuse() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let at = Vec3::new(8.5, 4.0, 8.5);
    let index = world.summon_tnt(at, Vec3::default());
    assert_eq!(world.tnt[index].body.fuse, law::tnt::DEFAULT_FUSE_TIME, "80, the constructor's own");
    assert_eq!(world.tnt[index].body.pos.x.to_bits(), at.x.to_bits());
    assert_eq!(world.tnt[index].body.pos.y.to_bits(), at.y.to_bits(), "no hop, no nudge");
    world.step_tick();
    let body = world.tnt[index].body;
    assert_eq!(
        body.pos.y.to_bits(),
        (4.0f64 - 0.04f64).to_bits(),
        "gravity spends 0.04 on the body's first tick"
    );
    assert_eq!(
        body.vel.y.to_bits(),
        (-0.03920000076293945f64).to_bits(),
        "`0.98` air drag on the velocity the move spent"
    );
    assert_eq!(body.fuse, 79);
}

/// `interact::bed_use` over the level's own surface row: in the Nether both halves go, the burst is
/// `Blast::BED` (`5.0f`, fire), and the same click in the overworld is a sleep, not a bomb.
#[test]
fn a_bed_explodes_only_in_a_level_whose_rule_says_so() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let bed = BlockId::of("red_bed");
    let foot = StateId::of(bed, &[("facing", "north"), ("occupied", "false"), ("part", "foot")]);
    let head = StateId::of(bed, &[("facing", "north"), ("occupied", "false"), ("part", "head")]);
    world.set_cell_raw([0, 1, 0], foot.clone());
    world.set_cell_raw([0, 1, -1], head.clone());
    assert_eq!(world.explode_bed([0, 1, 0]), None, "a bed in the overworld is not a bomb");
    assert_eq!(world.cell([0, 1, 0]), foot, "and it stands there afterwards");
    world.dimension = law::entity_contact::DimensionSurface::NETHER;
    assert_eq!(world.explode_bed([0, 1, 0]), Some(law::blast::Blast::BED));
    assert!(world.cell([0, 1, 0]).is_air(), "the foot goes");
    assert!(world.cell([0, 1, -1]).is_air(), "and the head with it");
}

// ============================================================================
// The sky's clock, and the detector that reads it
// ============================================================================

/// `ServerClockManager.moveToTimeMarker`: a marker moves the day clock **forward** to its next turn,
/// so a clock already standing on it gains a whole day, and `/time set <number>` writes the tick it
/// was given. The four names are the day's own (`weather::day::MARKERS`).
#[test]
fn a_time_marker_moves_the_day_clock_forward_and_never_back() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    assert_eq!(world.day_time, 0);
    assert_eq!(world.move_to_time_marker("night"), Some(13_000));
    assert_eq!(world.move_to_time_marker("night"), Some(37_000), "a distance of zero is a period");
    assert_eq!(world.set_day_time(5_000), 5_000);
    assert_eq!(world.move_to_time_marker("noon"), Some(6_000), "1000 ahead, never back to 6000 from 7000");
    assert_eq!(world.set_day_time(7_000), 7_000);
    assert_eq!(world.move_to_time_marker("noon"), Some(30_000), "behind the clock, so a whole day on");
    assert_eq!(world.move_to_time_marker("dawn"), None, "the day names four markers and no more");
}

/// `Level.getDayTime`'s one clock: `minecraft:overworld`'s instance is one tick a tick, above and
/// beside the level's own game time.
#[test]
fn the_day_clock_is_one_tick_a_tick() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    for _ in 0..7 {
        world.step_tick();
    }
    assert_eq!((world.day_time, world.game_time), (7, 7));
}

/// `DaylightDetectorBlock.tickEntity`'s beat and the sky it reads: the write lands only on
/// `getGameTime() % 20 == 0`, and the level it writes is the sky's own — a noon detector reads
/// brighter than a midnight one. `cmd_time`'s `time set night` is the same row at the tick the
/// command left the clock on, and nature prints the `2` the detector then holds.
#[test]
fn a_daylight_detector_reads_the_clock_on_its_beat() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let detector = StateId::of(BlockId::of("daylight_detector"), &[("inverted", "false"), ("power", "15")]);
    world.set_cell_raw([0, 1, 0], detector);
    // Noon and midnight, each read on a beat: the clock is set right before the tick that beats.
    let read = |world: &mut SimWorld<'_, BoxWorld>, day_time: i64| -> u32 {
        while world.game_time % law::sensors::daylight::PERIOD != law::sensors::daylight::PERIOD - 1 {
            world.step_tick();
        }
        world.set_day_time(day_time);
        world.step_tick();
        power(world)
    };
    let noon = read(&mut world, 6_000);
    let midnight = read(&mut world, 18_000);
    // `cmd_time`'s `time set night`: the marker plus the three ticks the command leaves before the
    // beat, which is the clock nature's detector read its `2` at.
    let night = read(&mut world, 13_003);
    assert_eq!((noon, midnight, night), (15, 0, 2), "the sky's own levels, the last one nature's");
}

/// The detector's `power` as the cell carries it.
fn power(world: &SimWorld<'_, BoxWorld>) -> u32 {
    world.cell([0, 1, 0]).get("power").and_then(|p| p.parse().ok()).unwrap_or(0)
}

// ============================================================================
// The arm: `attack`
// ============================================================================

/// `Player.attack`: the reach is `3.0` from the eye to the target's box, the damage is the bare
/// hand's `1.0` scaled by the charge, the hurt is the window's, and the knockback is paid only by a
/// hit that landed. A second swing inside the twenty-tick window is absorbed whole.
#[test]
fn a_swing_reaches_three_blocks_and_the_window_absorbs_the_second() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    world.player = Some(SimPlayer::at(Vec3::new(0.5, 1.0, 0.5), 90.0, 0.0));
    let zombie = world.spawn_living(body("zombie", Vec3::new(2.5, 1.0, 0.5)));
    let far = world.spawn_living(body("zombie", Vec3::new(8.5, 1.0, 0.5)));
    assert!(!world.attack(far), "eight blocks is past `getAttackRange`");
    assert!(world.attack(zombie), "two blocks is inside it");
    let hurt = world.living_entities[zombie].health;
    assert!(hurt < 20.0, "a landed hand hit takes health: {hurt}");
    assert_eq!(
        world.living_entities[zombie].velocity,
        Vec3::default(),
        "an empty hand carries no `ATTACK_KNOCKBACK`, so `causeExtraKnockback` is skipped whole"
    );
    // A second swing in the same tick is the same amount: `LivingEntity.hurtServer`'s hold absorbs
    // it whole and answers `false`, so the knockback, the exhaustion and the sweep are skipped.
    let player = world.player.as_ref().expect("a placed player");
    assert_eq!(player.attack_charge, law::combat::AttackCharge(0), "`onAttack` spent the charge");
    assert!(!world.attack(zombie), "the same hit inside the hold lands nothing");
    assert_eq!(world.living_entities[zombie].health, hurt, "and takes no health");
}

/// A cart's `onGround` is the `false` `EntityType.create` left: no tick on a rail runs
/// `Entity.move`, so nothing writes the flag. `minecart_on_rail` prints nature's `0` on the cart's
/// first turn, and reading a probe under the box instead is what parted it.
#[test]
fn a_cart_keeps_the_ground_flag_no_tick_writes() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let rail = StateId::of(BlockId::of("rail"), &[("shape", "east_west")]);
    for x in 1..=6 {
        world.set_cell_raw([x, 1, 3], rail.clone());
    }
    let cart = world.summon_minecart(
        law::minecart::CartKind::Rideable,
        Vec3::new(2.5, 1.0, 3.5),
        Vec3::new(0.4, 0.0, 0.0),
        0.0,
    );
    assert!(!world.carts[cart].on_ground);
    for _ in 0..3 {
        world.step_tick();
        assert!(!world.carts[cart].on_ground, "a rail-borne cart's flag is never written");
    }
    assert!(world.carts[cart].cart.position.x > 2.5, "and it still rides its rail");
}

/// One `SimTnt` is enough to name the shape of the row; the fields are the body's.
#[test]
fn a_primed_body_is_one_tnt_row() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let index = world.summon_tnt(Vec3::new(0.5, 2.0, 0.5), Vec3::new(0.1, 0.0, 0.0));
    let _: &SimTnt = &world.tnt[index];
    assert_eq!(world.tnt[index].body.vel.x.to_bits(), 0.1f64.to_bits(), "the command's `Motion` stands");
    assert_eq!(world.tnt[index].first_tick, 1, "born outside a tick, its first turn is the next one");
}

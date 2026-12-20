//! `sim_unblock_witness`: the entries `SimWorld` now offers the judge, one witness each.
//!
//! Seven groups of rows, all of them `sim.rs`'s own wiring and none of them a second copy of a rule a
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
//! - **the anchor and a stand's bits.** `RespawnAnchorBlock.useItemOn` through `interact`'s row and
//!   then its own `useWithoutItem` — which is why a glowstone in the hand charges before it could
//!   ever place — and `BrewingStandBlockEntity.serverTick`'s three `HAS_BOTTLE` bits, written from
//!   the body's seats and on the body's first tick whatever the cell already says.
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
    assert_eq!(world.entities.entity_id[item.as_usize()], 1, "the first body is the level's id 1");
    let _falling = world.spawn_falling_block([2, 4, 2], sand);
    let tnt = world.summon_tnt(Vec3::new(4.5, 2.0, 4.5), Vec3::default());
    let other = world.spawn_item_loaded(Vec3::new(6.5, 2.0, 6.5), "minecraft:stone", None, None);
    assert_eq!(world.entities.entity_id[tnt.as_usize()], 3);
    assert_eq!(world.entities.entity_id[other.as_usize()], 4, "the counter is the level's, not a list's");
    // The falling body is born during the cells' phase of the tick the next `step_tick` runs, so it
    // joins the level's list there; its id is already the one the counter gave it.
    assert_eq!(world.bodies(law::entity_table::EntityKind::FALLING_BLOCK).len(), 0, "a born body waits for the entity pass");
    world.step_tick();
    assert_eq!(world.entities.entity_id[world.bodies(law::entity_table::EntityKind::FALLING_BLOCK)[0].as_usize()], 2, "and takes its turn in id order with the items");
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
    world.entities.set_vel(item, Vec3::new(0.1, 0.0, 0.0));
    world.step_tick();
    let body = world.item_body(item);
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
    assert_eq!(world.item_body(item).health, 5, "`ItemEntity.health` starts at five");
    world.step_tick();
    assert_eq!(world.item_body(item).health, 5, "a pushed body is inside no block and no fluid");
    assert!(!world.entities.is_removed(item), "and it is not discarded");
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
    let pushed = world.entities.vel(world.living_entity_idx(cow)).x;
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
    let init_body = world.tnt_body(index);
    assert_eq!(init_body.fuse, law::tnt::DEFAULT_FUSE_TIME, "80, the constructor's own");
    assert_eq!(init_body.pos.x.to_bits(), at.x.to_bits());
    assert_eq!(init_body.pos.y.to_bits(), at.y.to_bits(), "no hop, no nudge");
    world.step_tick();
    let body = world.tnt_body(index);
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
// The hand on a charged anchor, and the bits a stand writes from its seats
// ============================================================================

/// `RespawnAnchorBlock.useItemOn` (`@0-70`) at `interact::anchor_use_item_on` into its own
/// `useWithoutItem` (`player::death::respawn_anchor_use`), the row `SimWorld::anchor_by_hand` wires.
/// `nether_anchor_charge`'s own trace: `B 2 0 1 0 minecraft:respawn_anchor[charges=1]` through
/// `charges=4`, the hand's `Inventory[0].count` 5→1, and the fifth click spending nothing because a
/// full anchor passes to the row that sets the spawn. The glowstone is a placeable block, so the
/// cell's row is what has to answer first; that is the whole parting the scenario named.
#[test]
fn a_glowstone_charges_the_anchor_it_is_used_on_and_stops_at_four() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let anchor = [0, 1, 0];
    world.set_cell_with_flags(anchor, StateId::of(BlockId::of("respawn_anchor"), &[("charges", "0")]), 3);
    let mut player = SimPlayer::at(Vec3::new(0.5, 1.0, 2.5), 180.0, 0.0);
    player.slots.insert(0, Stack { item: "minecraft:glowstone", count: 5 });
    world.player = Some(player);
    for expected in ["1", "2", "3", "4"] {
        let answer = world.use_item_on(anchor, Direction::Up, Hand::Main);
        assert!(
            matches!(answer, Some(HandUse::Wrote { flags: 3, .. })),
            "`charge` writes `CHARGE + 1` with flags 3: {answer:?}"
        );
        assert_eq!(world.cell(anchor).get("charges").as_deref(), Some(expected), "one glowstone, one charge");
        let held = world.player.as_ref().and_then(|p| p.slots.get(&0)).map(|s| s.count);
        assert_eq!(held, Some(5 - expected.parse::<i32>().expect("a count")), "the stack pays for each charge");
    }
    // The fifth click: `useItemOn` passes, `useWithoutItem` answers `SetSpawn` in a level whose
    // `respawn_anchor_works` is true (the Nether), and nothing is written or spent.
    world.dimension = law::entity_contact::DimensionSurface::NETHER;
    assert_eq!(world.use_item_on(anchor, Direction::Up, Hand::Main), Some(HandUse::Answered));
    assert_eq!(world.cell(anchor).get("charges").as_deref(), Some("4"), "four is the most it holds");
    let held = world.player.as_ref().and_then(|p| p.slots.get(&0)).map(|s| s.count);
    assert_eq!(held, Some(1), "the fifth use spends none of the hand");
}

/// `BrewingStandBlockEntity.serverTick@215-304` at `containers::potion_bits_written`: the three
/// `HAS_BOTTLE` bits are the entity's, written from its seats with flags `2` on the tick they move,
/// and the body's first tick writes them whatever the cell says — `lastPotionCount` is a `boolean[]`
/// the constructor leaves null and `Arrays.equals(bits, null)` is false. Both halves are nature's:
/// `brewing_bottles_rewritten-min`'s `B 1 8 1 8` corrects a cell built with `has_bottle_0=true` and
/// nothing in its slots.
#[test]
fn a_stand_writes_its_bottle_bits_from_its_seats() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let stand = [8, 1, 8];
    let built = StateId::of(
        BlockId::of("brewing_stand"),
        &[("has_bottle_0", "true"), ("has_bottle_1", "false"), ("has_bottle_2", "false")],
    );
    world.set_cell_with_flags(stand, built, 3);
    world.step_tick();
    let after = world.cell(stand);
    for bit in ["has_bottle_0", "has_bottle_1", "has_bottle_2"] {
        assert_eq!(after.get(bit).as_deref(), Some("false"), "the first tick writes the bits the seats say ({bit})");
    }
    // The body now holds its bits, and no seat moved: the next tick writes nothing.
    let before = world.cell(stand);
    world.step_tick();
    assert_eq!(world.cell(stand), before, "a stand whose seats stand still writes no cell");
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
    let hurt = world.entities.health[world.living_entity_idx(zombie).as_usize()];
    assert!(hurt < 20.0, "a landed hand hit takes health: {hurt}");
    // `LivingEntity.hurtServer` → `dealDefaultKnockback`: every landed hit knocks the target back at
    // `0.4` along `sourcePosition − target`, whatever the hand carries. The empty hand adds no
    // `ATTACK_KNOCKBACK`, so `causeExtraKnockback` adds nothing on top — but the base knockback is
    // the hurt's own, not the attribute's. The direction is `(0.5 − 2.5, 0.5 − 0.5) = (−2, 0)`,
    // normalized to `(−1, 0)`. The zombie has not ticked, so `onGround` is false and the vertical
    // term is the velocity's own (zero): it leaves at `(0.4, 0, 0)`.
    let vel = world.entities.vel(world.living_entity_idx(zombie));
    assert!(vel.x > 0.3, "the hurt's own `dealDefaultKnockback` moves the target: {vel:?}");
    // A second swing in the same tick is the same amount: `LivingEntity.hurtServer`'s hold absorbs
    // it whole and answers `false`, so the knockback, the exhaustion and the sweep are skipped.
    let player = world.player.as_ref().expect("a placed player");
    assert_eq!(player.attack_charge, law::combat::AttackCharge(0), "`onAttack` spent the charge");
    assert!(!world.attack(zombie), "the same hit inside the hold lands nothing");
    assert_eq!(world.entities.health[world.living_entity_idx(zombie).as_usize()], hurt, "and takes no health");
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
    assert!(!world.entities.flag(cart, law::entity_table::EntityFlags::ON_GROUND));
    for _ in 0..3 {
        world.step_tick();
        assert!(!world.entities.flag(cart, law::entity_table::EntityFlags::ON_GROUND), "a rail-borne cart's flag is never written");
    }
    assert!(world.entities.pos(cart).x > 2.5, "and it still rides its rail");
}

/// One `PrimedTnt` is enough to name the shape of the row; the fields are the body's.
#[test]
fn a_primed_body_is_one_tnt_row() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let index = world.summon_tnt(Vec3::new(0.5, 2.0, 0.5), Vec3::new(0.1, 0.0, 0.0));
    let body = world.tnt_body(index);
    assert_eq!(body.vel.x.to_bits(), 0.1f64.to_bits(), "the command's `Motion` stands");
    assert_eq!(world.entities.first_tick[index.as_usize()], 1, "born outside a tick, its first turn is the next one");
}

// ============================================================================
// The two draws `core` cannot take: the fire's ignite and the lava's burn
// ============================================================================

/// `RandomSupport`'s own arithmetic, so a witness can say how many LCG steps a pair of states is
/// apart — the unit the trace's head-less hex states are printed in.
fn steps_apart(from: u64, to: u64) -> u32 {
    let step = law::math::LcgJump::STEP;
    let mut state = from;
    for k in 1..=64 {
        state = step.apply(state);
        if state == to {
            return k;
        }
    }
    0
}

/// `BaseFireBlock.fireIgnite` (`@27-56`) gives a `ServerPlayer` at `getRemainingFireTicks() >= 0` one
/// **level** `nextInt(1, 3)` a tick, and `Entity.igniteForSeconds` takes the max of `i + draw` and its
/// own 160 — so a draw of 2 lifts the fire clock a rung and a draw of 1 holds it. `damage_in_fire`'s
/// `Fire` line is where the difference shows (160, 161, 162, 163, 164, …), and its `foodExhaustionLevel`
/// at tick 11 is where the beat `% 20 == 0` then walks.
#[test]
fn a_player_standing_in_fire_buys_the_level_one_draw_a_tick() {
    let mut base = ground();
    pad(&mut base);
    let mut world = SimWorld::new(&base);
    // The harness's boot gamerule (Nature.java): with `advance_weather` true a fresh sky primes
    // its two timers on the first tick — two level draws this test does not measure.
    world.advance_weather = false;
    world.set_seed(3);
    world.player = Some(SimPlayer::at(Vec3::new(0.5, 1.0, 0.5), 0.0, 0.0));
    world.set_cell_raw([0, 1, 0], BlockId::of("fire").default_state());
    let mut climbed = 0;
    for _ in 0..8 {
        let before = world.random_state();
        world.step_tick();
        let fire = world.player.as_ref().expect("the player").state.remaining_fire_ticks;
        assert_eq!(steps_apart(before, world.random_state()), 1, "one level draw a tick, fire {fire}");
        assert!(fire >= 160, "`igniteForSeconds`' floor: {fire}");
        climbed += 1;
    }
    assert_eq!(climbed, 8);
    // The clock is `i + draw` under the floor, and `i` is the tick's start less `Entity.baseTick`'s
    // one — a draw of 2 therefore lifts it by a rung and a draw of 1 holds it.
    let mut fire = world.player.as_ref().expect("the player").state.remaining_fire_ticks;
    for _ in 0..4 {
        world.step_tick();
        let next = world.player.as_ref().expect("the player").state.remaining_fire_ticks;
        assert!(next == fire || next == fire + 1, "a rung or not, never a clamp: {fire} -> {next}");
        fire = next;
    }
}

/// `Entity.lavaHurt` (`@43-96`) writes the body's fifteen seconds of fire and then plays the burn
/// sound at `2.0f + random.nextFloat() * 0.4f` off the **body's** own random, once a landed hit;
/// `Player.getVoicePitch` is the constant `1.0f`, so that pitch is the whole of the draw.
/// `LivingEntity.hurtServer`'s window is what spaces the hits, so the stream moves once every ten
/// ticks and not once a tick.
#[test]
fn a_landed_lava_hit_pays_the_burn_sounds_pitch() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    world.set_seed(5);
    world.player = Some(SimPlayer::at(Vec3::new(0.5, 1.0, 0.5), 0.0, 0.0));
    world.set_cell_raw([0, 1, 0], BlockId::of("lava").default_state());
    let mut hits = 0;
    let mut drawn = 0;
    for _ in 0..21 {
        let before = world.player.as_ref().expect("the player").random.state();
        world.step_tick();
        let player = world.player.as_ref().expect("the player");
        if player.random.state() != before {
            assert_eq!(steps_apart(before, player.random.state()), 1, "one float a landed hit");
            assert_eq!(player.state.remaining_fire_ticks, law::mob::LAVA_FIRE_TICKS, "`lavaHurt` wrote 300");
            hits += 1;
            drawn += 1;
        }
    }
    assert_eq!(hits, drawn);
    assert!(hits >= 2, "the window spaces the hits ten ticks apart: {hits}");
}

// ============================================================================
// Death: the arm a lethal hit takes, the loot, and the twenty turns after
// ============================================================================

/// `LivingEntity.hurtServer`'s dying test is the `else` of the hurt sound: a hit that lands spends
/// `getVoicePitch`'s two floats either way, but only a hit that leaves the body alive resets
/// `Mob.ambientSoundTime`. `LivingEntity.die` then drops the kind's table where the body stands, and
/// `LivingEntity.tickDeath` closes the death at the twentieth turn.
///
/// `cow_onto_hay-min-min`'s trace is the whole of this row: the cow falls from `y = 12`, lands at
/// `y = -60` with `Health 0.0` at tick 51, its two stacks appear at that position at tick 51, and the
/// body draws nothing at all from tick 52 on.
#[test]
fn a_fall_that_kills_drops_the_kinds_loot_and_stops_the_body() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let cow = world.spawn_living(body("cow", Vec3::new(0.5, 40.0, 0.5)));
    for _ in 0..120 {
        world.step_tick();
        if !world.entities.flag(world.living_entity_idx(cow), law::entity_table::EntityFlags::ALIVE) {
            break;
        }
    }
    let died = world.entities.pos(world.living_entity_idx(cow));
    assert!(
        !world.entities.flag(world.living_entity_idx(cow), law::entity_table::EntityFlags::ALIVE),
        "a twenty-block fall takes a cow's ten: y={} fall={} health={} ground={}",
        died.y,
        world.entities.fall_distance[world.living_entity_idx(cow).as_usize()],
        world.entities.health[world.living_entity_idx(cow).as_usize()],
        world.entities.flag(world.living_entity_idx(cow), law::entity_table::EntityFlags::ON_GROUND),
    );
    assert_eq!(world.entities.health[world.living_entity_idx(cow).as_usize()], 0.0);
    let stacks: Vec<&str> = world.bodies(law::entity_table::EntityKind::ITEM).iter().map(|&i| world.item_stack(i)).collect();
    assert_eq!(stacks, vec!["minecraft:leather", "minecraft:beef"], "`entities/cow`, in the table's order");
    for &i in world.bodies(law::entity_table::EntityKind::ITEM) {
        assert_eq!(world.entities.pos(i), died, "`Entity.spawnAtLocation` puts each stack where the body stood");
    }
    // A dead body is still in the level's list, and ticks nothing but its death clock.
    let still = world.entities.random_state(world.living_entity_idx(cow));
    world.step_tick();
    assert_eq!(world.entities.random_state(world.living_entity_idx(cow)), still, "no AI, no move, no draw");
    assert_eq!(world.entities.death_time[world.living_entity_idx(cow).as_usize()], 1);
    for _ in 0..19 {
        world.step_tick();
    }
    assert!(world.entities.is_removed(world.living_entity_idx(cow)), "`tickDeath`'s twentieth turn takes the body out");
}

/// The death arm against the hurt arm on the same body: the difference is the ambient clock, and
/// nothing else. `Mob.playHurtSound` resets it; a hit that kills does not.
#[test]
fn a_hit_that_kills_leaves_the_ambient_clock_alone() {
    /// A cow with the AI a `spawn` gives one: `spawn_living` is the only place the mind is made, so a
    /// witness that wants one makes it the same way.
    fn thinking_cow() -> SimLivingEntity {
        let mut entity = body("cow", Vec3::new(0.5, 1.0, 0.5));
        let (_, row) = law::mob::row("cow").expect("the cow's row");
        entity.mind = Some(law::mob::Mob::new(row, entity.position, 1));
        entity
    }
    let before = {
        let mut entity = thinking_cow();
        entity.health = 3.0;
        assert!(entity.hurt(1.0), "one of three lands");
        entity.mind.as_ref().expect("a cow thinks").ambient
    };
    assert!(before < 0, "the hurt sound resets `ambientSoundTime` to `-interval`");
    let killed = {
        let mut entity = thinking_cow();
        entity.health = 1.0;
        assert!(entity.hurt(4.0), "a killing hit still lands");
        assert!(!entity.alive);
        entity.mind.as_ref().expect("a cow thinks").ambient
    };
    assert_eq!(killed, 0, "the death arm leaves the ambient clock where the tick found it");
}

// ============================================================================
// The hands: the pearl, and the source a summoned body takes
// ============================================================================

/// `EnderpearlItem.use` is a throw of its own: the sound's pitch is one **level** `nextFloat`, the
/// pearl is a body of its own (`Entity`'s constructor's unseeded source, then `Entity.shoot`'s three
/// `triangle`s), the stack is spent, and `ThrownEnderpearl.onHit` hands the owner back to the pearl's
/// old position for `damageSources().fall()`'s five.
#[test]
fn a_thrown_pearl_pays_the_levels_pitch_and_carries_its_owner() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    world.player = Some(SimPlayer::at(Vec3::new(0.5, 1.0, 0.5), 90.0, 0.0));
    {
        let player = world.player.as_mut().expect("the player");
        player.slots.insert(0, Stack { item: "minecraft:ender_pearl", count: 1 });
        player.selected = 0;
    }
    let before = world.random_state();
    world.use_item(Hand::Main);
    assert_eq!(world.bodies(law::entity_table::EntityKind::PEARL).len(), 1, "the click threw a body");
    assert_eq!(steps_apart(before, world.random_state()), 1, "`level.getRandom().nextFloat()` in the sound");
    assert!(world.player.as_ref().expect("the player").slots.get(&0).is_none(), "`ItemStack.consume(1)`");
    assert_eq!(world.pearl_owner(world.bodies(law::entity_table::EntityKind::PEARL)[0]), Some(law::sim::PLAYER_OWNER), "the body the pearl is the player's");
    let eye = 1.0 + f64::from(1.62f32) - 0.1;
    assert!((world.pearl_state(world.bodies(law::entity_table::EntityKind::PEARL)[0]).pos.y - eye).abs() < 1.0e-6, "`ThrowableItemProjectile` leaves the eye less 0.1");
    for _ in 0..40 {
        world.step_tick();
        if world.entities.is_removed(world.bodies(law::entity_table::EntityKind::PEARL)[0]) {
            break;
        }
    }
    let player = world.player.as_ref().expect("the player");
    assert!(world.entities.is_removed(world.bodies(law::entity_table::EntityKind::PEARL)[0]), "the pearl lands");
    assert!(player.state.position.x < 0.5, "and carries the body west of where it stood");
    assert!(player.state.health <= 15.0, "`damageSources().fall()`'s five, before the food's regen");
}

/// `Entity(EntityType, Level)` creates a random for every body, a summoned one included, so the
/// world's unseeded clock turns once a spawn — and the bodies the spawn makes *after* it are numbered
/// from there. The constructor's own draws (an item's yaw and its motion) come off that seed, which is
/// why `cow_onto_hay-min-min`'s two stacks print `3fa361a0afc56084` and `bf813a7fa3de6a70`: the turns
/// either side of one the cow took.
#[test]
fn a_summoned_body_turns_the_unseeded_clock_once() {
    let spawn = |with_cow: bool| {
        let base = ground();
        let mut world = SimWorld::new(&base);
        let first = world.spawn_item_loaded(Vec3::new(0.5, 1.0, 0.5), "minecraft:leather", None, None);
        let first = world.entities.vel(first);
        if with_cow {
            world.spawn_living(body("cow", Vec3::new(4.5, 1.0, 0.5)));
        }
        let second = world.spawn_item_loaded(Vec3::new(0.5, 1.0, 0.5), "minecraft:leather", None, None);
        (first, world.entities.vel(second))
    };
    let (first_alone, second_alone) = spawn(false);
    let (first_with_cow, second_with_cow) = spawn(true);
    assert_eq!(first_alone.x.to_bits(), first_with_cow.x.to_bits(), "the first stack's seed is the clock's first turn");
    assert_ne!(
        second_alone.x.to_bits(),
        second_with_cow.x.to_bits(),
        "a summon between two stacks turns the clock, so the second stack is not the second source"
    );
}

// ============================================================================
// The fire's turn: the player gate, the rung, and the draw the scan does not take
// ============================================================================

/// `FireBlock.tick@13-21` is `ServerLevel.canSpreadFireAround`: with no player inside the rule's 128
/// blocks the turn names its next one and returns, so the age never climbs. With one in range the
/// turn goes on to the climb (`@128-143`), and the 53-cell scan costs the level's random nothing at
/// all because `getIgniteOdds` is zero for every cell of a fire on bare stone and air (`@518-523`).
/// `damage_in_fire`'s `fire[age=1]` at tick 31 is this row.
#[test]
fn a_fire_climbs_a_rung_only_where_a_player_is_in_range() {
    for player in [false, true] {
        let mut base = ground();
        pad(&mut base);
        let mut world = SimWorld::new(&base);
        world.set_seed(11);
        if player {
            world.player = Some(SimPlayer::at(Vec3::new(0.5, 1.0, 0.5), 0.0, 0.0));
        }
        let fire = BlockId::of("fire").default_state();
        let placed = world.random_state();
        world.set_cell_with_flags([6, 1, 6], fire.clone(), 3);
        assert_eq!(steps_apart(placed, world.random_state()), 1, "`onPlace` names the first turn: `30 + nextInt(10)`");
        let mut turn = None;
        let mut turns = 0;
        for _ in 0..200 {
            let before = world.random_state();
            world.step_tick();
            let now = world.cell([6, 1, 6]);
            if now != fire {
                turn = Some((now.clone(), steps_apart(before, world.random_state())));
                break;
            }
            turns += 1;
        }
        match (player, turn) {
            // `min(15, 0 + nextInt(3) / 2)` is 0 on two draws of three, so the rung and the draws are
            // read on the first turn that changes the cell rather than on the first turn. The climb's
            // `setBlock` fires `onPlace`, and `FireBlock.onPlace` schedules its own turn whatever
            // `BaseFireBlock.onPlace` answered — a same-block write still costs the `nextInt(10)`.
            (true, Some((now, draws))) => {
                assert_eq!(now.get("age").as_deref(), Some("1"), "`min(15, 0 + nextInt(3) / 2)`");
                assert_eq!(draws, 3, "that turn's own `nextInt(10)`, the climb's `nextInt(3)`, and the age write's `onPlace` `nextInt(10)`");
            }
            (true, None) => panic!("a fire in range of a player must climb a rung inside 200 ticks"),
            (false, None) => assert_eq!(turns, 200, "no player, no rung: the gate returns before the climb"),
            (false, Some(_)) => panic!("no player, no rung: the gate returns before the climb"),
        }
    }
}

// ============================================================================
// The hand's wax row, and the slope a bay waterlogs
// ============================================================================

/// `HoneycombItem.useOn`: `getWaxed`'s twin for the cell the block's own row passed on, written at
/// the jar's fork `11` and paid for by one honeycomb. `honeycomb_waxes_copper-min` is where the row
/// is read: `B 1 6 1 5 minecraft:waxed_copper_block` and the trace's `Inventory[0].count` moving
/// from two to one. A cell with no twin answers `PASS` and spends nothing.
#[test]
fn a_honeycomb_waxes_the_cell_the_blocks_row_passed_on() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let cell = [6, 1, 5];
    world.set_cell_with_flags(cell, BlockId::of("copper_block").default_state(), 3);
    let mut player = SimPlayer::at(Vec3::new(8.5, 1.0, 5.5), 90.0, 0.0);
    player.slots.insert(0, Stack { item: "minecraft:honeycomb", count: 2 });
    world.player = Some(player);
    assert_eq!(law::items_law::use_on_cell("minecraft:honeycomb"), UseOnCell::Wax, "the item's own row");
    let answer = world.use_item_on(cell, Direction::East, Hand::Main);
    assert!(
        matches!(answer, Some(HandUse::Wrote { flags: 11, .. })),
        "`HoneycombItem.useOn` writes at `WAX_SET_FLAGS` 11: {answer:?}"
    );
    assert_eq!(world.cell(cell).block().name(), "waxed_copper_block", "`getWaxed`'s twin, property for property");
    let held = world.player.as_ref().expect("a player").slots.get(&0).map(|s| s.count);
    assert_eq!(held, Some(1), "one honeycomb spent, not two and not the stack");
    // Already waxed: `getWaxed` answers nothing, so the item's row passes and the count stands.
    assert_eq!(world.use_item_on(cell, Direction::East, Hand::Main), Some(HandUse::Pass));
    let held = world.player.as_ref().expect("a player").slots.get(&0).map(|s| s.count);
    assert_eq!(held, Some(1), "a cell with no twin spends nothing");
}

/// `FlowingFluid.getSpread` over a waterloggable cell: the slope search walks a container exactly
/// where that cell's own `getNewLiquid` is a source, so the fence a bay runs into lies on the slope
/// the water takes, and the water beside it does not flow past. Every cell and tick below is
/// `box_17-min`'s own `B 15` lines: the fence at `(3,1,2)` waterlogged, `(3,1,3)` a source, and
/// `(3,1,4)` never written.
#[test]
fn water_logs_the_fence_on_its_slope_and_never_flows_past_it() {
    let mut base = BoxWorld::default();
    let stone = BlockId::of("stone").default_state().model_block().clone();
    base.fill([0, 0, 0], [15, 0, 15], stone);
    let mut world = SimWorld::new(&base);
    let water = StateId::liquid("water", law::fluid::FluidCell::WATER_SOURCE);
    // The build: two sources, the fence between them and the sand, a third source behind the fence.
    world.set_cell_with_flags([2, 1, 4], water.clone(), 3);
    world.set_cell_with_flags([4, 1, 3], water.clone(), 3);
    world.set_cell_with_flags([3, 1, 2], BlockId::of("oak_fence").default_state(), 3);
    world.set_cell_with_flags([4, 1, 2], BlockId::of("sand").default_state(), 3);
    for t in 1..=15 {
        if t == 1 {
            world.set_cell_with_flags([2, 1, 2], water.clone(), 3);
        }
        world.step_tick();
    }
    let fence = world.cell([3, 1, 2]);
    assert!(fence.is_waterlogged_container(), "the fence is a waterloggable cell: {}", fence.describe());
    assert_eq!(fence.get("waterlogged").as_deref(), Some("true"), "a source on its slope waterlogs it");
    assert!(fence.block().name().contains("fence"), "the cell is still the fence: {}", fence.describe());
    assert_eq!(world.cell([3, 1, 3]).get("level").as_deref(), Some("0"), "two sources make a third");
    assert_eq!(world.cell([3, 1, 4]).block().name(), "air", "and the water never flows past the fence");
}

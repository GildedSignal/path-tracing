//! The remaining 26.2 kinds of `population.rs`, judged against the jar's own rows.
//!
//! Every expected value below is a bytecode row of `server-26.2`, read with
//! `javap -p -c -constants` and cited `Class.method@offset` at the assertion that states it: a marker
//! that is never sent, a click on an interaction box, a display's synced defaults and its cull box, the
//! ominous spawner's 60..=120 counter, a copper golem's oxidation and transport, a mannequin's pose
//! table, the leash's spring, and the lines the two golems and the villager owe.
//!
//! These rows are not `data/*.tsv` rows: no census row claims them yet (`scripts/port.map.tsv` is the
//! integrator's), so the table here is the test's own and each value carries its offset. A draw is an
//! argument — the law takes what the jar drew, so every witness states `nextInt`'s answer and never a
//! seed, and the rows that draw nothing pass `None` and say so.

use law::interact::Direction;
use law::population::*;
use law::projectiles::*;
use law::world_entities::*;
use law::{Aabb, Vec3};

/// A `f32` row, compared with the slack a widened `f32` allows.
fn near(a: f32, b: f32) -> bool { (a - b).abs() < 1.0e-6 }

fn close(a: f64, b: f64) -> bool { (a - b).abs() < 1.0e-9 }

fn point(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }

// ------------------------------------------------------------------- Marker, Interaction, Display

/// `Marker`, `Interaction`, `Display` and `OminousItemSpawner` are four answers to the same four questions,
/// and three of them set `noPhysics` in `<init>@6-8`: a body that never collides is a body no tick moves.
#[test]
fn the_four_inert_kinds_differ_in_three_answers() {
    assert!(MARKER.no_physics && INTERACTION.no_physics && DISPLAY.no_physics);
    assert!(OMINOUS_ITEM_SPAWNER.no_physics, "OminousItemSpawner.<init>@6-8 sets noPhysics");

    // Marker: isPickable is not overridden (the base is false), hurtServer@0-1 is false, and both
    // passenger gates — canAddPassenger@0-1, couldAcceptPassenger@0-1 — refuse.
    assert!(!MARKER.pickable);
    assert!(!MARKER.damageable && !INTERACTION.damageable && !DISPLAY.damageable);
    assert!(MARKER.ignores_triggers, "isIgnoringBlockTriggers@0-1 is true");
    assert_eq!(MARKER.piston, Piston::Ignore, "getPistonPushReaction@0-3 is IGNORE");
    assert!(!MARKER.carries && !OMINOUS_ITEM_SPAWNER.carries);

    // Interaction.isPickable@0-1 is the one true: a click lands on the box.
    assert!(INTERACTION.pickable, "isPickable@0-1 is the box's own answer");
    assert!(INTERACTION.ignores_triggers, "the base's isIgnoringBlockTriggers stands");
    // Display overrides neither passenger gate, so the base's `couldAcceptPassenger` stands.
    assert!(DISPLAY.carries && !DISPLAY.pickable);
    // The spawner is the marker's row: three refusals and the base packet.
    assert_eq!(OMINOUS_ITEM_SPAWNER, MARKER);
}

/// `Interaction.readAdditionalSaveData@0-91`: each of the five tags defaults on its own, so a box that saved
/// only a width is a 1.0-high box, and `setBoundingBox(makeBoundingBox())@83-88` follows the synced size.
#[test]
fn an_interaction_box_defaults_field_by_field() {
    assert_eq!(interaction_size(None, None), (INTERACTION_WIDTH, INTERACTION_HEIGHT));
    assert_eq!((INTERACTION_WIDTH, INTERACTION_HEIGHT), (1.0, 1.0));
    assert_eq!(interaction_size(Some(2.5), None), (2.5, 1.0));
    assert_eq!(interaction_size(None, Some(0.5)), (1.0, 0.5));
    assert_eq!(interaction_size(Some(3.0), Some(4.0)), (3.0, 4.0));

    // getDimensions@0-11 is `scalable(width, height)` about the feet; the halving is in f32.
    let box_ = interaction_box(point(1.0, 2.0, 3.0), 2.0, 1.5);
    assert_eq!(box_, Aabb::new(0.0, 2.0, 2.0, 2.0, 3.5, 4.0));
    let odd = interaction_box(point(0.0, 0.0, 0.0), 0.3, 1.0);
    assert!((odd.max.x - f64::from(0.3f32 / 2.0)).abs() < 1.0e-12, "the halving is the f32 one");
}

/// `Interaction.interact@0-52`: the client mirrors `response`, the server consumes whatever happens, and
/// `skipAttackInteraction@64-72` answers `!response` so a `response` box passes the swing on.
#[test]
fn a_click_on_an_interaction_box() {
    assert_eq!(interaction_click(true, true), Click::Success);
    assert_eq!(interaction_click(false, true), Click::Consume);
    assert_eq!(interaction_click(true, false), Click::Consume);
    assert_eq!(interaction_click(false, false), Click::Consume);

    assert!(interaction_attacked(false), "!response is true when the box does not respond");
    assert!(!interaction_attacked(true));
}

/// `Display.defineSynchedData@0-200`: every clock zero, a unit scale, a 1.0 view range, a 1.0 shadow
/// strength, no size and `-1` for the two overrides — the row a display starts from, and the row
/// `TextDisplay` keeps its own four numbers beside.
#[test]
fn a_display_starts_from_the_synced_data() {
    let display = DisplayData::default();
    assert_eq!((display.pos_rot_duration, display.transform_start_delta), (0, 0));
    assert_eq!(display.transform_duration, 0);
    assert_eq!(display.translate, [0.0, 0.0, 0.0]);
    assert_eq!(display.scale, [1.0, 1.0, 1.0]);
    assert_eq!(display.view_range, 1.0);
    assert_eq!((display.shadow_radius, display.shadow_strength), (0.0, 1.0));
    assert_eq!((display.width, display.height), (0.0, 0.0));
    assert_eq!((display.brightness, display.glow), (-1, -1));

    assert_eq!(TEXT_DISPLAY_LINE_WIDTH, 200);
    assert_eq!(TEXT_DISPLAY_BACKGROUND, 1_073_741_824, "0x40000000");
    assert_eq!(TEXT_DISPLAY_OPACITY, -1);
}

/// `Display.readAdditionalSaveData@52-71`: `teleport_duration` is the one saved number that is clamped on
/// the way in, and `updateCulling@11-28` means a zero on either axis — not both — turns culling off.
#[test]
fn a_display_glides_at_most_59_ticks_and_is_culled_by_its_box() {
    assert_eq!(DISPLAY_TELEPORT_MAX, 59);
    assert_eq!(teleport_duration(-3), 0);
    assert_eq!(teleport_duration(0), 0);
    assert_eq!(teleport_duration(30), 30);
    assert_eq!(teleport_duration(59), 59);
    assert_eq!(teleport_duration(60), 59);
    assert_eq!(teleport_duration(1000), 59);

    assert!(!culled(0.0, 1.0), "a zero width turns culling off on its own");
    assert!(!culled(1.0, 0.0));
    assert!(!culled(0.0, 0.0));
    assert!(culled(1.0, 2.0));

    // updateCulling@31-88: (x ± w/2, y .. y + height, z ± w/2) about the feet.
    assert_eq!(cull_box(point(5.0, 6.0, 7.0), 3.0, 2.0), Aabb::new(3.5, 6.0, 5.5, 6.5, 8.0, 8.5));
}

/// `Display.calculateInterpolationProgress@0-51`: a duration of zero is finished, and the walk is
/// `(tickCount − start + partial) / duration` pinned to `0..=1` — the partial is the render's own fraction.
#[test]
fn interpolation_progress_walks_its_duration() {
    assert_eq!(interpolation_progress(0, 100, 100, 0.0), 1.0, "duration <= 0 is finished");
    assert_eq!(interpolation_progress(-5, 100, 100, 0.0), 1.0);
    assert_eq!(interpolation_progress(10, 100, 95, 0.0), 0.0, "before the start is pinned low");
    assert_eq!(interpolation_progress(10, 100, 105, 0.0), 0.5);
    assert!(near(interpolation_progress(10, 100, 104, 0.5), 0.45));
    assert_eq!(interpolation_progress(10, 100, 120, 0.0), 1.0, "past the end is pinned high");
}

// ------------------------------------------------------------------------- OminousItemSpawner

/// `OminousItemSpawner.create@12-27`: one `nextIntBetweenInclusive(60, 120)`, so the draw is `0..=60` and
/// the tick it names is 60 at the bottom and 120 at the top.
#[test]
fn the_ominous_spawner_counts_sixty_to_a_hundred_and_twenty() {
    assert_eq!((SPAWN_ITEM_DELAY_MIN, SPAWN_ITEM_DELAY_MAX), (60, 120));
    assert_eq!(spawn_item_after(0), 60);
    assert_eq!(spawn_item_after(1), 61);
    assert_eq!(spawn_item_after(30), 90);
    assert_eq!(spawn_item_after(60), 120);
}

/// `tickServer@0-54`: the sound is an equality at `spawn − 36` and the spawn a `>=`, so both rows run and a
/// skipped equality still spawns.
#[test]
fn the_spawner_sounds_thirty_six_ticks_before_it_spawns() {
    assert_eq!(SPAWN_ITEM_SOUND_LEAD, 36);
    let before = ominous_tick(23, 60);
    assert!(!before.about_to_spawn && !before.spawns);
    let about = ominous_tick(24, 60);
    assert!(about.about_to_spawn, "60 - 36 == 24");
    assert!(!about.spawns);
    let spawned = ominous_tick(60, 60);
    assert!(!spawned.about_to_spawn && spawned.spawns);
    assert!(ominous_tick(61, 60).spawns, "the spawn is >=, not ==");
}

// -------------------------------------------------------------------------------- CopperGolem

/// `WeatheringCopper$WeatherState`: the plain step both ways, and the two pins the golem's guards keep out
/// of reach.
#[test]
fn a_weather_state_steps_and_pins() {
    assert_eq!(Weather::Unaffected.next(), Weather::Exposed);
    assert_eq!(Weather::Exposed.next(), Weather::Weathered);
    assert_eq!(Weather::Weathered.next(), Weather::Oxidized);
    assert_eq!(Weather::Oxidized.next(), Weather::Oxidized, "the top of the ladder");

    assert_eq!(Weather::Oxidized.previous(), Weather::Weathered);
    assert_eq!(Weather::Weathered.previous(), Weather::Exposed);
    assert_eq!(Weather::Exposed.previous(), Weather::Unaffected);
    assert_eq!(Weather::Unaffected.previous(), Weather::Unaffected, "the bottom of the ladder");

    assert!(Weather::Oxidized.oxidized());
    assert!(!Weather::Weathered.oxidized());
}

/// `CopperGolem.updateWeathering@0-154`, the four paths: waxed draws nothing, an unarmed clock arms at
/// `now + 504000..=552000`, a due clock steps a state, and the step to `OXIDIZED` writes `0`.
#[test]
fn a_copper_golem_weathers_on_its_clock() {
    assert_eq!((WEATHERING_TICK_FROM, WEATHERING_TICK_TO), (504_000, 552_000));

    let waxed = weathering(COPPER_WAXED, Weather::Weathered, 1_000, true, None, None);
    assert_eq!(waxed, Weathering { next_tick: COPPER_WAXED, state: Weather::Weathered, to_statue: false });

    let armed = weathering(COPPER_UNARMED, Weather::Unaffected, 1_000, true, Some(0), None);
    assert_eq!(armed, Weathering { next_tick: 505_000, state: Weather::Unaffected, to_statue: false });
    let top = weathering(COPPER_UNARMED, Weather::Unaffected, 1_000, true, Some(48_000), None);
    assert_eq!(top.next_tick, 553_000, "552,000 after the tick, not 504,000");

    // An early clock changes nothing and takes no span draw.
    let early = weathering(1_000, Weather::Unaffected, 999, true, None, None);
    assert_eq!(early, Weathering { next_tick: 1_000, state: Weather::Unaffected, to_statue: false });

    // Due: the span is added to the old clock, not to now.
    let stepped = weathering(1_000, Weather::Unaffected, 1_500, true, Some(0), None);
    assert_eq!(stepped, Weathering { next_tick: 505_000, state: Weather::Exposed, to_statue: false });

    // The step into OXIDIZED writes the statue clock 0 and rolls no span.
    let oxidized = weathering(1_000, Weather::Weathered, 1_500, true, None, None);
    assert_eq!(oxidized, Weathering { next_tick: 0, state: Weather::Oxidized, to_statue: false });
}

/// `canTurnToStatue@0-32`: only a golem that was **already** oxidized rolls, only in air, and the bound is
/// inclusive (`nextFloat() <= 0.0058F`); `turnToStatue@1-63` then takes a `nextInt(0, poses)` for its pose.
#[test]
fn the_statue_is_rolled_on_an_oxidized_golem_in_air() {
    assert!(near(TURN_TO_STATUE_CHANCE, 0.0058));
    let at_bound = weathering(0, Weather::Oxidized, 5_000, true, None, Some(TURN_TO_STATUE_CHANCE));
    assert!(at_bound.to_statue, "0.0058 <= 0.0058");
    assert!(!weathering(0, Weather::Oxidized, 5_000, true, None, Some(0.006)).to_statue);
    assert!(!weathering(0, Weather::Oxidized, 5_000, false, None, None).to_statue);
    assert_eq!(weathering(0, Weather::Oxidized, 5_000, true, None, Some(0.0)).next_tick, 0);
}

/// `mobInteract@130-345`, the three branches in the jar's order: honeycomb waxes what is not waxed, an axe
/// unpicks wax without touching the state, and an axe on any non-`UNAFFECTED` golem scrapes one step back.
#[test]
fn a_copper_golem_waxes_and_scrapes() {
    assert_eq!((WAX_EVENT, SCRAPE_WAX_EVENT, SCRAPE_OXIDATION_EVENT), (3003, 3004, 3005));

    let waxed = copper_use(CopperUse::Honeycomb, COPPER_UNARMED, Weather::Unaffected).unwrap();
    assert_eq!(waxed, Worn { next_tick: COPPER_WAXED, state: Weather::Unaffected, event: WAX_EVENT });
    assert!(copper_use(CopperUse::Honeycomb, COPPER_WAXED, Weather::Weathered).is_none(), "already waxed");

    let unwaxed = copper_use(CopperUse::Axe, COPPER_WAXED, Weather::Weathered).unwrap();
    assert_eq!(unwaxed, Worn { next_tick: COPPER_UNARMED, state: Weather::Weathered, event: SCRAPE_WAX_EVENT });

    let scraped = copper_use(CopperUse::Axe, 1_000, Weather::Oxidized).unwrap();
    assert_eq!(scraped, Worn { next_tick: COPPER_UNARMED, state: Weather::Weathered, event: SCRAPE_OXIDATION_EVENT });

    assert!(copper_use(CopperUse::Axe, 1_000, Weather::Unaffected).is_none(), "nothing to scrape");
    assert!(copper_use(CopperUse::Other, COPPER_WAXED, Weather::Oxidized).is_none(), "super.mobInteract");
}

/// `AbstractGolem.createAttributes@0-28`: twelve health, `0.2f` widened as the speed, a step of one.
#[test]
fn a_copper_golem_carries_the_golem_attributes() {
    assert_eq!(COPPER_GOLEM_HEALTH, 12.0);
    assert!(close(COPPER_GOLEM_SPEED, f64::from(0.2f32)));
    assert_eq!(COPPER_GOLEM_STEP, 1.0);
}

// ------------------------------------------------------------ TransportItemsBetweenContainers

/// `TransportItemsBetweenContainers`' constant fields, all eleven of them, and the search box the brain
/// builds the behaviour with.
#[test]
fn the_transport_constants_are_the_jars() {
    assert_eq!(TARGET_INTERACTION_TIME, 60);
    assert_eq!(VISITED_POSITIONS_MEMORY_TIME, 6_000);
    assert_eq!(TRANSPORTED_ITEM_MAX_STACK_SIZE, 16);
    assert_eq!(MAX_VISITED_POSITIONS, 10);
    assert_eq!(MAX_UNREACHABLE_POSITIONS, 50);
    assert_eq!(PASSENGER_MOB_TARGET_SEARCH_DISTANCE, 1);
    assert_eq!(IDLE_COOLDOWN, 140);
    assert_eq!(QUEUE_DISTANCE, 3.0);
    assert_eq!(INTERACT_DISTANCE, 0.5);
    assert_eq!(INTERACT_PATH_END_DISTANCE, 1.0);
    assert_eq!(CONTINUE_INTERACTION_DISTANCE, 2.0);
    assert_eq!(TRANSPORT_SEARCH, [32, 8, 32]);
}

/// `isPickingUpItems@0-7` with `isWantedBlock@0-30`: an empty hand wants the source, a carrying one the
/// destination, and the two are never asked at once.
#[test]
fn a_golem_wants_the_block_its_hand_names() {
    assert!(picking_up(true) && !picking_up(false));
    assert!(wanted(true, true, false));
    assert!(!wanted(true, false, true));
    assert!(wanted(false, false, true));
    assert!(!wanted(false, true, false));
}

/// `getInteractionRange@0-14` and `onReachedTarget@42-88`: one block once the path is done, half a block
/// while walking, and the 60th tick after arrival acts.
#[test]
fn the_transport_reaches_and_counts() {
    assert_eq!(interaction_range(true), 1.0);
    assert_eq!(interaction_range(false), 0.5);
    assert!(!reached_target(59));
    assert!(reached_target(60));
    assert!(reached_target(61));
}

/// `pickupItemFromContainer@29-55` takes `min(count, 16)`; `setVisitedBlockPos@35-50` and
/// `markVisitedBlockPosAsUnreachable@68-83` fire on the eleventh and the fifty-first.
#[test]
fn the_transport_caps_what_it_carries_and_remembers() {
    assert_eq!(pickup_count(5), 5);
    assert_eq!(pickup_count(16), 16);
    assert_eq!(pickup_count(64), 16);

    assert!(!visited_over(10) && visited_over(11));
    assert!(!unreachable_over(50) && unreachable_over(51));

    assert_eq!(search_distance(true, 32), 1);
    assert_eq!(search_distance(false, 32), 32);
    assert_eq!(search_distance(true, 8), 1);
}

/// `addItemsToContainer@60-146`: the slot takes `min(capacity, carried)` and the hand keeps the rest, so the
/// pair conserves the count and a place never grows it.
#[test]
fn a_golem_places_without_gaining() {
    assert_eq!(place_count(64, 0, 10), Portion { slot: 10, hand: 0 });
    assert_eq!(place_count(64, 60, 10), Portion { slot: 64, hand: 6 });
    assert_eq!(place_count(16, 10, 20), Portion { slot: 16, hand: 14 });
    assert_eq!(place_count(64, 64, 10), Portion { slot: 64, hand: 10 }, "a full slot stays full");

    let start = 40;
    let placed = place_count(64, 20, start);
    assert_eq!(placed.slot + placed.hand, 20 + start, "the two halves are the whole");
}

/// `matchesGettingItemsRequirement@0-14` and `matchesLeavingItemsRequirement@0-22`: fetching needs
/// something in the container, carrying needs it empty or holding the same item.
#[test]
fn a_golem_takes_from_a_full_container_and_leaves_to_an_empty_one() {
    assert!(!gets_from(true) && gets_from(false));
    assert!(leaves_to(true, false), "an empty container takes anything");
    assert!(leaves_to(false, true), "a stocked one takes its own item");
    assert!(!leaves_to(false, false));
}

// ---------------------------------------------------------------------------------- Mannequin

/// `Avatar.<clinit>@21-177` with `LivingEntity.SLEEPING_DIMENSIONS`: the seven boxes, each its own row.
#[test]
fn every_pose_answers_its_avatar_box() {
    assert_eq!(pose_size(Pose::Standing), Size { width: 0.6, height: 1.8, eye: 1.62 });
    assert_eq!(pose_size(Pose::Sleeping), Size { width: 0.2, height: 0.2, eye: 0.2 });
    assert_eq!(pose_size(Pose::FallFlying), Size { width: 0.6, height: 0.6, eye: 0.4 });
    assert_eq!(pose_size(Pose::Swimming), Size { width: 0.6, height: 0.6, eye: 0.4 });
    assert_eq!(pose_size(Pose::SpinAttack), Size { width: 0.6, height: 0.6, eye: 0.4 });
    assert_eq!(pose_size(Pose::Crouching), Size { width: 0.6, height: 1.5, eye: 1.27 });
    assert_eq!(pose_size(Pose::Dying), Size { width: 0.2, height: 0.2, eye: 1.62 });
    assert_eq!(DEFAULT_VEHICLE_ATTACHMENT, [0.0, 0.6, 0.0]);
}

/// `Mannequin.VALID_POSES@<clinit>64-82` and `readAdditionalSaveData@94-97`: five poses load, the other two
/// fail the codec, and a missing tag is `STANDING`.
#[test]
fn a_mannequin_saves_five_poses() {
    assert_eq!(VALID_POSES.len(), 5);
    for pose in VALID_POSES {
        assert_eq!(saved_pose(Some(pose)), pose);
    }
    assert_eq!(saved_pose(Some(Pose::SpinAttack)), Pose::Standing);
    assert_eq!(saved_pose(Some(Pose::Dying)), Pose::Standing);
    assert_eq!(saved_pose(None), Pose::Standing);
}

/// `Avatar.isModelPartShown@0-33` against `Mannequin.lambda$static$6@0-17`: the avatar's byte shows the
/// parts it names, the mannequin's hides them, and `ALL_LAYERS` is every bit.
#[test]
fn the_two_model_part_polarities() {
    assert_eq!(ALL_LAYERS, 0xff);
    assert!(avatar_shows(0b101, 0b100));
    assert!(avatar_shows(0b101, 0b101));
    assert!(!avatar_shows(0b101, 0b010));

    assert!(!mannequin_shows(0b101, 0b100), "a named part is hidden");
    assert!(mannequin_shows(0b101, 0b010), "an unnamed part still shows");
    assert_eq!(hidden_layers(0b010), 0xfd);
    assert_eq!(hidden_layers(0), ALL_LAYERS);
    assert_eq!(hidden_layers(ALL_LAYERS), 0);
}

/// `isImmobile@0-19` and `isEffectiveAi@0-19`: one flag, two answers, and both lose to `immovable`.
#[test]
fn an_immovable_mannequin_has_no_ai() {
    assert!(immobile(true, false));
    assert!(!immobile(false, false));
    assert!(!effective_ai(true, true));
    assert!(effective_ai(false, true));
    assert!(!effective_ai(false, false));
}

/// `addAdditionalSaveData@86-126`: the default description is a flag, a named one is a string.
#[test]
fn a_mannequin_saves_its_description_once() {
    assert_eq!(DEFAULT_DESCRIPTION, "entity.minecraft.mannequin.label");
    assert_eq!(description_saved(DEFAULT_DESCRIPTION), (true, None));
    assert_eq!(description_saved("Bob"), (false, Some("Bob")));
    assert!(DEFAULT_MAIN_HAND_RIGHT);
}

// ------------------------------------------------------------------------------------ Leash

/// `Leashable.LEASH_TOO_FAR_DIST`, `LEASH_ELASTIC_DIST` and `MAXIMUM_ALLOWED_LEASHED_DIST`, then
/// `canHaveALeashAttachedTo@0-32`: never itself, never past the snap, and only a body that may be leashed.
#[test]
fn a_leash_attaches_inside_the_snap_distance() {
    assert_eq!((LEASH_TOO_FAR_DIST, LEASH_ELASTIC_DIST), (12.0, 6.0));
    assert_eq!(MAXIMUM_ALLOWED_LEASHED_DIST, 16.0);

    assert!(!can_attach_to(true, 1.0, true), "never to itself");
    assert!(can_attach_to(false, 12.0, true), "12.0 is still inside");
    assert!(!can_attach_to(false, 12.000_001, true));
    assert!(!can_attach_to(false, 1.0, false), "a body already leashed says no");
}

/// `tickLeash@142-252`: the snap is `> 12`, the spring `> 6 − holder.width − body.width`, and the rest is the
/// body's own close-range rule.
#[test]
fn the_leash_has_two_thresholds_and_both_are_narrowed() {
    assert_eq!(pull(12.1, 0.6, 0.6), Pull::Snap);
    assert_eq!(pull(12.0, 0.6, 0.6), Pull::Elastic, "12 is not past the snap");
    assert_eq!(pull(5.0, 0.6, 0.6), Pull::Elastic, "the slack of two 0.6 bodies is just under 4.8");
    assert_eq!(pull(4.79, 0.6, 0.6), Pull::Close);
    assert_eq!(pull(4.81, 0.6, 0.6), Pull::Elastic);
    assert_eq!(pull(3.0, 0.6, 0.6), Pull::Close, "3.0 is inside the 4.8 slack of two thin bodies");
    assert_eq!(pull(3.0, 2.0, 2.0), Pull::Elastic, "the same distance, two wide ones: slack 2.0");
}

/// `leashDistanceTo@0-20`: the distance between the two boxes' centres, so a leash to a rider's box and one
/// to their feet differ by the half height.
#[test]
fn the_leash_measures_between_centres() {
    let body = Aabb::new(0.0, 0.0, 0.0, 1.0, 2.0, 1.0);
    let far = Aabb::new(10.0, 0.0, 0.0, 11.0, 2.0, 1.0);
    assert!(close(leash_distance(body, far), 10.0));
    assert!(close(leash_distance(body, body), 0.0));
    let taller = Aabb::new(0.0, 0.0, 0.0, 1.0, 4.0, 1.0);
    assert!(close(leash_distance(body, taller), 1.0), "the centres differ by one block of height");
}

/// `computeDampenedSpringInteraction@0-92`: nothing inside the slack, otherwise the unit pull times the
/// excess, with the torque of the body's own offset and the `0.3` damp when the body already moves along it.
#[test]
fn the_spring_pulls_past_the_slack_and_damps_along_the_movement() {
    assert_eq!(spring(point(0.0, 0.0, 0.0), point(5.9, 0.0, 0.0), 6.0, Vec3::default(), Vec3::default()), None);

    let pulled = spring(point(0.0, 0.0, 0.0), point(10.0, 0.0, 0.0), 6.0, Vec3::default(), point(0.0, 0.0, 1.0))
        .expect("ten blocks from a six-block slack");
    // Movement zero: dot == 0 >= 0, so the 0.3 damp is taken: (10 - 6) * 0.3 == 1.2 along +x.
    assert!(close(pulled.force.x, 1.2) && close(pulled.force.y, 0.0) && close(pulled.force.z, 0.0));
    // torqueFromForce(f, o) == f.z * o.x - f.x * o.z, taken before the damp: -4 * 1 == -4.
    assert!(close(pulled.torque, -4.0));

    let against = spring(point(0.0, 0.0, 0.0), point(10.0, 0.0, 0.0), 6.0, point(-1.0, 0.0, 0.0), Vec3::default())
        .expect("still past the slack");
    assert!(close(against.force.x, 4.0), "moving against the pull keeps the full force");
    assert!(close(against.torque, 0.0));
}

/// `checkElasticInteractions@70-151`: the wrench is scaled by the quad's quarter, the torque loads `10` into
/// the momentum, and the body's share is the force on its own axes plus `0.11` of the movement difference.
#[test]
fn the_elastic_share_is_axis_specific() {
    assert_eq!((TORSIONAL_ELASTICITY, STIFFNESS, SPRING_DAMPING, QUAD_SHARE), (10.0, 0.11, 0.3, 0.25));
    assert_eq!(AXIS_SPECIFIC_ELASTICITY, point(0.8, 0.2, 0.8));

    let gain = elastic_gain(point(4.0, 0.0, 0.0), point(1.0, 0.0, 0.0), Vec3::default());
    assert!(close(gain.x, 4.0 * 0.8 + 0.11) && close(gain.y, 0.0) && close(gain.z, 0.0));

    let wrench = Wrench { force: point(4.0, 0.0, 0.0), torque: 2.0 };
    let half = wrench.scaled(QUAD_SHARE);
    assert!(close(half.force.x, 1.0) && close(half.torque, 0.5));

    assert_eq!(Wrench::accumulate(&[]), NO_WRENCH);
    let sum = Wrench::accumulate(&[wrench, wrench]);
    assert!(close(sum.force.x, 8.0) && close(sum.torque, 4.0));
}

/// `tickLeash@257-283` with `angularFriction@0-43`: the yaw loses the momentum, `10 · torque` loads it, and
/// the friction — the block's times `0.91`, `0.8` in water, `0.91` in air — scales it once a tick.
#[test]
fn the_leash_loads_momentum_and_spends_it_on_the_yaw() {
    assert!(near(angular_friction(true, 0.6, false), 0.6 * 0.91));
    assert_eq!(angular_friction(false, 0.6, true), 0.8);
    assert_eq!(angular_friction(false, 0.6, false), 0.91);

    let momentum = momentum_after(0.0, 2.0);
    assert!(close(momentum, 20.0));
    assert!(near(yaw_after(90.0, momentum), 70.0));
    assert!(close(decayed(momentum, angular_friction(false, 0.6, false)), 20.0 * f64::from(0.91f32)));

    // torqueFromForce@0-19: f.z * o.x - f.x * o.z.
    assert!(close(torque_from_force(point(0.0, 0.0, 1.0), point(1.0, 0.0, 0.0)), 1.0));
    assert!(close(torque_from_force(point(1.0, 0.0, 0.0), point(0.0, 0.0, 1.0)), -1.0));

    // The two attachment sets and the quad, as the clinit writes them.
    assert_eq!(ENTITY_ATTACHMENT_POINT, point(0.0, 0.5, 0.5));
    assert_eq!(LEASHER_ATTACHMENT_POINT, point(0.0, 0.5, 0.0));
    assert_eq!(SHARED_QUAD_ATTACHMENT_POINTS[0], point(-0.5, 0.5, 0.5));
    assert_eq!(SHARED_QUAD_ATTACHMENT_POINTS[3], point(0.5, 0.5, 0.5));
}

// --------------------------------------------------------- IronGolem, SnowGolem, the Villager

/// `Crackiness.byFraction@0-42`: three strict comparisons from the bottom, so a quarter is already `MEDIUM`
/// and a golem at full health shows nothing.
#[test]
fn a_golem_cracks_below_three_quarters() {
    let golem = GOLEM_CRACKINESS;
    assert_eq!(crackiness(golem, 1.0), Crack::None);
    assert_eq!(crackiness(golem, 0.75), Crack::None, "0.75 is not below 0.75");
    assert_eq!(crackiness(golem, 0.74), Crack::Low);
    assert_eq!(crackiness(golem, 0.5), Crack::Low);
    assert_eq!(crackiness(golem, 0.49), Crack::Medium);
    assert_eq!(crackiness(golem, 0.25), Crack::Medium, "0.25 is not below 0.25");
    assert_eq!(crackiness(golem, 0.24), Crack::High);

    let wolf = WOLF_ARMOR_CRACKINESS;
    assert_eq!(crackiness(wolf, 0.7), Crack::Low);
    assert_eq!(crackiness(wolf, 0.5), Crack::Medium);
    assert_eq!(crackiness(wolf, 0.31), Crack::High);
}

/// `IronGolem.mobInteract@34-81`: an ingot heals 25 up to the cap, the pitch is `1 + (f1 − f2) · 0.2`, and a
/// golem at full health is a `PASS` that draws nothing.
#[test]
fn an_ingot_repairs_a_golem_that_is_hurt() {
    assert_eq!(IRON_GOLEM_REPAIR, 25.0);
    let once = repaired(30.0, 100.0, Some([0.5, 0.0])).expect("thirty is not full");
    assert!(near(once.0, 55.0) && near(once.1, 1.1));

    let capped = repaired(90.0, 100.0, Some([0.0, 0.5])).expect("ninety is not full");
    assert!(near(capped.0, 100.0), "heal stops at the maximum");
    assert!(near(capped.1, 0.9));

    assert_eq!(repaired(100.0, 100.0, None), None, "a full golem takes no draw");
}

/// `IronGolem.canAttack@0-36`: a player-made golem spares players, every golem spares creepers, and the rest
/// is `super.canAttack`'s call.
#[test]
fn a_golems_two_refusals() {
    assert_eq!(golem_targets(true, true, false), Some(false));
    assert_eq!(golem_targets(true, false, false), None);
    assert_eq!(golem_targets(false, true, false), None);
    assert_eq!(golem_targets(false, false, true), Some(false));
}

/// `SnowGolem.performRangedAttack@114-139`: the pitch is `0.4 / (nextFloat · 0.4 + 0.8)`, and the throw
/// leaves at power 1.5 with 12.0 of uncertainty.
#[test]
fn a_snow_golem_throws_a_snowball() {
    assert_eq!((SNOWBALL_POWER, SNOWBALL_UNCERTAINTY), (1.5, 12.0));
    assert!(near(snowball_pitch(0.0), 0.5));
    assert!(near(snowball_pitch(1.0), 0.4 / 1.2));
    assert!(near(snowball_pitch(0.5), 0.4 / 1.0));
}

/// `Villager.onReputationEventFrom@0-116`: the four events and their gossip, exactly as the branches write
/// them — a cure's two positives, the trade's two points, and 25 for each crime.
#[test]
fn the_villagers_reputation_table() {
    assert_eq!(UNHAPPY_TICKS, 40);
    assert_eq!(
        gossip(Reputation::ZombieVillagerCured).to_vec(),
        vec![(Gossip::MajorPositive, 20), (Gossip::MinorPositive, 25)]
    );
    assert_eq!(gossip(Reputation::Trade).to_vec(), vec![(Gossip::Trading, 2)]);
    assert_eq!(gossip(Reputation::VillagerHurt).to_vec(), vec![(Gossip::MinorNegative, 25)]);
    assert_eq!(gossip(Reputation::VillagerKilled).to_vec(), vec![(Gossip::MajorNegative, 25)]);
    assert_eq!((GOSSIP_DECAY_TICKS, GOSSIP_TRANSFER), (24_000, 10));
}

/// `golemSpawnConditionsMet@0-24` and `spawnGolemIfNeeded@0-118`: a day since the last sleep ends the
/// window, `wantsToSpawnGolem` also needs no recent detection, and five wanting neighbours is the floor.
#[test]
fn a_village_spawns_a_golem_after_a_nights_sleep() {
    assert!(golem_conditions(Some(1_000), 1_000 + 23_999));
    assert!(!golem_conditions(Some(1_000), 1_000 + 24_000), "a day is too long");
    assert!(!golem_conditions(None, 1_000), "a villager that never slept spawns nothing");

    assert!(wants_golem(Some(0), 10, false));
    assert!(!wants_golem(Some(0), 10, true), "GOLEM_DETECTED_RECENTLY blocks the next one");

    assert_eq!((GOLEM_SEARCH, GOLEM_NEARBY_LIMIT, GOLEM_VILLAGERS), (10.0, 5, 5));
    assert_eq!(GOLEM_SPAWN_SPREAD, [10, 8, 6]);
    assert!(golem_spawns(5, GOLEM_VILLAGERS, true));
    assert!(!golem_spawns(4, GOLEM_VILLAGERS, true), "five neighbours are needed");
    assert!(!golem_spawns(5, GOLEM_VILLAGERS, false), "and a place to stand");
}

/// `VillagerMakeLove`: the birth at `275 + nextInt(50)`, the heart every thirty-fifth tick, and the
/// five-block-square gate.
#[test]
fn villagers_court_for_two_hundred_and_seventy_five_ticks() {
    assert_eq!(LOVE_DELAY, 350);
    assert_eq!(birth_timestamp(1_000, 0), 1_275);
    assert_eq!(birth_timestamp(1_000, 49), 1_324);
    assert!(hearts(0) && !hearts(1) && !hearts(34));

    assert!(gives_birth(5.0, 1_300, 1_275), "close and due");
    assert!(!gives_birth(5.01, 1_300, 1_275), "too far apart");
    assert!(!gives_birth(5.0, 1_274, 1_275), "not due yet");
}

/// `Villager.rewardTradeXp@0-120`: `3 + nextInt(4)`, five more for a level, and the 40-tick refresh.
#[test]
fn a_trade_pays_the_player() {
    assert_eq!((TRADE_XP_BASE, TRADE_XP_SPREAD, TRADE_LEVEL_BONUS), (3, 4, 5));
    assert_eq!(MERCHANT_UPDATE_TIMER, 40);
    assert_eq!(trade_xp(0, false), 3);
    assert_eq!(trade_xp(3, false), 6);
    assert_eq!(trade_xp(0, true), 8);
    assert_eq!(trade_xp(3, true), 11);
}

// ------------------------------------------------------------- OminousItemSpawner, the spawn itself

/// `OminousItemSpawner.tickServer @0-54`: one sound at `spawn - 36`, then the spawn that removes the body
/// in the same call — and a saved clock of `0` (`readAdditionalSaveData @24-34`) spawns on the first tick.
#[test]
fn the_ominous_spawner_sounds_then_spends_itself() {
    assert_eq!(ominous_turn(23, 60), OminousTurn::Wait);
    assert_eq!(ominous_turn(24, 60), OminousTurn::Sound, "60 - 36 == 24");
    assert_eq!(ominous_turn(59, 60), OminousTurn::Wait);
    assert_eq!(ominous_turn(60, 60), OminousTurn::Spawn, "the spawn is >=, not ==");
    assert_eq!(ominous_turn(61, 60), OminousTurn::Spawn);
    assert_eq!(OMINOUS_SAVED_SPAWN_AFTER, 0);
    assert_eq!(ominous_turn(0, OMINOUS_SAVED_SPAWN_AFTER), OminousTurn::Spawn, "a spawner that saved no clock");
    assert_eq!(OMINOUS_TAG_SPAWN_AFTER, "spawn_item_after_ticks", "`readAdditionalSaveData @26-28`");
}

/// `tickClient @0-20` and `addParticles @9-60`: every fifth game tick, `1 + nextInt(3)` particles, each
/// thrown to `0.4 * (gauss - gauss)` off the body and handed that offset as its velocity.
#[test]
fn the_spawner_draws_a_particle_on_every_fifth_tick() {
    assert_eq!(OMINOUS_PARTICLE_PERIOD, 5);
    assert!(ominous_particles_due(0) && ominous_particles_due(5) && ominous_particles_due(20));
    assert!(!ominous_particles_due(4) && !ominous_particles_due(19));

    assert_eq!(OMINOUS_PARTICLES, (1, 3));
    assert_eq!(ominous_particle_count(0), 1);
    assert_eq!(ominous_particle_count(2), 3);

    // `@24-37`: `0.4d` is the double literal, and one axis reads gauss then gauss and subtracts.
    let pos = point(1.0, 2.0, 3.0);
    let target = ominous_particle_target(pos, [[2.0, 1.0], [0.0, 0.0], [-1.0, 1.0]]);
    assert!(close(target.x, 1.4) && close(target.y, 2.0) && close(target.z, 2.2));
    assert_eq!(OMINOUS_PARTICLE_SPREAD, 0.4);
    // `@122-164` hands `vectorTo(target)` as the velocity, so a particle drifts out of the body — and the
    // `0.4` is a double's, so the offset is compared with the slack that name implies.
    let drift = target.minus(pos);
    assert!(close(drift.x, 0.4) && close(drift.y, 0.0) && close(drift.z, -0.8));
}

/// `spawnItem @21-107`: an empty stack spawns nothing; the rest is a `ProjectileItem` thrown straight down
/// with the item's own power, or an `ItemEntity` dropped at the spawner's own position — and both raise
/// the `3021` level event with datum `1`.
#[test]
fn the_spawner_throws_down_or_drops_its_item() {
    assert_eq!(ominous_spawn_kind(true, true), None, "`@26-33` returns before the level is read");
    assert_eq!(ominous_spawn_kind(true, false), None);
    assert_eq!(ominous_spawn_kind(false, true), Some(OminousSpawn::Projectile));
    assert_eq!(ominous_spawn_kind(false, false), Some(OminousSpawn::Item));
    assert_eq!(OMINOUS_SHOT, [0.0, -1.0, 0.0], "`Direction.DOWN.getStepY()` is -1");
    assert_eq!(OMINOUS_SPAWN_EVENT, (3021, 1));
}

// ------------------------------------------------------------------ The throwables, one table of them

/// `EntityTypes`' five throwable rows: every one flies `ThrowableProjectile`'s row — drag `0.99f` in air,
/// `0.8f` in water, and a gravity that is `0.03d`, `0.07d` or `0.05d` and nothing else — and they differ
/// in `lands` and the burst alone.
#[test]
fn five_throwables_share_one_flight_and_five_landings() {
    assert_eq!(
        THROWABLES.map(|row| row.item.body.gravity),
        [0.03, 0.03, 0.07, 0.05, 0.05],
        "ThrowableProjectile, ThrownExperienceBottle.getDefaultGravity, AbstractThrownPotion's"
    );
    for row in THROWABLES {
        assert_eq!((row.item.body.air_drag, row.item.body.drag_y), (0.99, 0.99), "applyInertia @103-107");
        assert_eq!(row.item.body.water_drag, 0.8, "applyInertia @97-100");
        assert!(row.item.body.water_gravity.is_none(), "no throwable overrides the water gravity");
    }
    assert_eq!(THROWABLES.map(|row| row.lands), [Lands::Chicks, Lands::Nothing, Lands::Orbs, Lands::Splash, Lands::Cloud]);
    assert_eq!(THROWABLES.map(|row| row.burst), [8, 8, 0, 0, 0]);
    assert_eq!((EGG_ENTITY.burst_spread, SNOWBALL_ENTITY.burst_spread), (0.08, 0.0));
    assert_eq!(BURST_PARTICLES, 8);

    // The splash and the lingering potion are the same throw (`Items.<clinit>` differs in the cloud's
    // duration scale only), so one row would do for both if `lands` did not tell them apart.
    assert_eq!(SPLASH_POTION_ENTITY.item, LINGERING_POTION_ENTITY.item);
    assert_eq!(SPLASH_POTION_ENTITY.burst, LINGERING_POTION_ENTITY.burst);
    assert_ne!(SPLASH_POTION_ENTITY.lands, LINGERING_POTION_ENTITY.lands);
    // The cloud the lingering potion leaves is the creeper's row, not a second one.
    assert_eq!(LINGERING_CLOUD.radius, 3.0);
    assert_eq!(LINGERING_CLOUD.duration, 600);
}

/// `ThrownEgg.handleEntityEvent @59-112` and `Snowball.handleEntityEvent @35-38`: `nextFloat` widened,
/// `- 0.5`, `* 0.08` — eight of them, and the snowball's own row makes them still.
#[test]
fn a_burst_spreads_by_the_rows_own_number() {
    assert_eq!(burst_velocity(0.0, [0.9, 0.1, 0.5]), Vec3::new(0.0, 0.0, 0.0));
    let spread = burst_velocity(0.08, [1.0, 0.0, 0.5]);
    assert!(close(spread.x, 0.04), "0.08 * (1.0 - 0.5)");
    assert!(close(spread.y, -0.04));
    assert!(close(spread.z, 0.0));
}

/// `ThrownEgg.onHit @15-181`: `nextInt(8)` then `nextInt(32)` inside it, `-24000` for a baby's age, and a
/// chick with no room ends the hatch — the egg is spent either way.
#[test]
fn an_egg_hatches_babies_only_with_room() {
    assert_eq!(EGG_CHICK_AGE, -24000);
    assert_eq!(egg_hatch(0, 0, true), Hatch { chicks: 4, age: EGG_CHICK_AGE });
    assert_eq!(egg_hatch(0, 7, true), Hatch { chicks: 1, age: EGG_CHICK_AGE });
    assert_eq!(egg_hatch(3, 7, true), Hatch { chicks: 0, age: EGG_CHICK_AGE });
    assert_eq!(egg_hatch(0, 0, false), Hatch { chicks: 0, age: EGG_CHICK_AGE }, "`@138-149` breaks the loop");
}

/// `ThrownExperienceBottle.onHit @22-113`: the orbs go up off the face that was hit and back along the
/// delta otherwise, under the bottle's own `2002` and colour.
#[test]
fn a_bottle_throws_its_orbs_off_the_face() {
    let delta = Vec3::new(0.2, -0.4, 0.6);
    assert_eq!(orbs_direction(Some(Direction::Up), delta), Vec3::new(0.0, 1.0, 0.0));
    assert_eq!(orbs_direction(Some(Direction::Down), delta), Vec3::new(0.0, -1.0, 0.0));
    assert_eq!(orbs_direction(None, delta), Vec3::new(-0.2, 0.4, -0.6), "`@96-108` negates the delta");
    assert_eq!(EXPERIENCE_BOTTLE_EVENT, (2002, -13_083_194));
}

/// `AbstractThrownPotion.SPLASH_RANGE @0-11` with `ThrownSplashPotion.onHitAsPotion @172-330`: the reach
/// is 4.0 squared to 16.0, the falloff is `1 - sqrt/4`, the duration rounds where the cloud's floors, and
/// an instance of twenty ticks or fewer is never applied.
#[test]
fn a_splash_reaches_four_blocks_and_thins_to_nothing() {
    assert_eq!(POTION_SPLASH, (4.0, 16.0, 2.0));
    assert_eq!(splash_falloff(0.0), 1.0, "at the hit");
    assert_eq!(splash_falloff(16.0), 0.0, "at the rim");
    assert!(close(splash_falloff(4.0), 0.5), "half way out is a half");

    // `lambda$onHitAsPotion$0 @0-12`: `(int)(d * duration * scale + 0.5)`.
    assert_eq!(splash_duration(200, 1.0, 1.0), 200);
    assert_eq!(splash_duration(200, 0.5, 1.0), 100);
    assert_eq!(splash_duration(200, 1.0, 0.25), 50, "a lingering scale is a quarter");
    assert_eq!(splash_duration(101, 0.5, 1.0), 51, "0.5 * 101 + 0.5 == 51.0, and it rounds up");
    assert_eq!(splash_duration(-1, 0.5, 1.0), -1, "`mapDuration @0-18` keeps the infinite");
    assert_eq!(splash_duration(0, 0.5, 1.0), 0, "and the spent");

    assert_eq!(SPLASH_MIN_TICKS, 20);
    assert!(!splash_applies(20), "`endsWithin(20)` drops it at twenty");
    assert!(splash_applies(21));
    assert!(splash_applies(-1));
    assert_eq!(POTION_EVENT, (2002, 2007), "`@116-125` picks the instantaneous one");
    assert_eq!(WATER_POTION_DAMAGE, 1.0);
}

/// `LlamaSpit.tick @103-129`: M, D, G — the move reads the delta the drag has not touched, so the first
/// tick leaves flat, and the gravity lands in the velocity the next move reads.
#[test]
fn a_llama_spit_leaves_flat_and_falls_after() {
    assert_eq!((LLAMA_SPIT_BODY.gravity, LLAMA_SPIT_BODY.air_drag), (0.06, 0.99));
    let (moved, v) = llama_spit_tick(LLAMA_SPIT_BODY, point(0.0, 64.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
    assert_eq!(moved, Vec3::new(1.0, 64.0, 0.0), "the first move is flat");
    // The drag is `getAirDrag`'s `0.99f` widened, so the velocity keeps that number's own slack.
    let drag = f64::from(0.99f32);
    assert!(close(v.x, drag) && close(v.y, -LLAMA_SPIT_BODY.gravity) && close(v.z, 0.0));
    let (second, _) = llama_spit_tick(LLAMA_SPIT_BODY, moved, v);
    assert!(close(second.y, 64.0 - LLAMA_SPIT_BODY.gravity), "the second move reads the gravity the first tick added");
    assert_eq!(LLAMA_SPIT_DAMAGE, 1.0, "`onHitEntity @59-68`");
}

/// `LlamaSpit.<init> @13-80` and `tick @62-102`: the mouth is `(width + 1) / 2` out along `yBodyRot`, and
/// the body dies where its box holds no air and in water.
#[test]
fn a_spit_leaves_the_llamas_mouth() {
    let mouth = llama_spit_spawn(point(0.0, 64.0, 0.0), 0.9, 65.0, 0.0);
    let reach = f64::from(0.9f32 + 1.0f32) * 0.5;
    assert!(close(mouth.x, 0.0) && close(mouth.z, reach), "`(getBbWidth() + 1.0f) * 0.5` forward on z");
    assert!(close(mouth.y, 65.0 - f64::from(0.1f32)), "`getEyeY() - 0.10000000149011612`");
    // A quarter turn puts the mouth on the -x side, which is the sin's sign the jar subtracts.
    let turned = llama_spit_spawn(point(0.0, 64.0, 0.0), 1.0, 65.0, 90.0);
    assert!(near(turned.x as f32, -1.0), "{turned:?}");
    assert!(near(turned.z as f32, 0.0), "{turned:?}");

    assert!(llama_spit_survives(true, false));
    assert!(!llama_spit_survives(false, false), "`@62-90`: no air in the box kills it");
    assert!(!llama_spit_survives(true, true), "`@91-102`: so does water");
}


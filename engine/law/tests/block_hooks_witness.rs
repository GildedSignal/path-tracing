//! The block-hook witness: the gameplay blocks ported into `block_hooks`.
//!
//! Every expectation is the jar's own branch, read from `server-26.2` with the rig's class reader:
//! the offsets in each test's name are the bytecode the law cites. A test that only restates the
//! law would pass on a law that is wrong in the same direction, so each one fixes a case where the
//! branch could be taken the other way: the client answer before the state read, the foot before
//! the head, `explodes` before `OCCUPIED`, the last slice before the removal, `j == draw` (the jar
//! keeps growing at equality), the `UP` face that never schedules, the copper golem's chest, and
//! the draw that picks a direction out of `Direction.values()`.

use law::block_hooks::*;
use law::interact::Direction;
use law::neighbor::update_flags;
use law::world_hooks::WATER_TICK_DELAY;
use law::{Axis, BlockPos, Vec3};

// --- BedBlock (`useWithoutItem @0-241`, `getStateForPlacement @0-67`) ----------------------------

#[test]
fn the_client_answers_before_anything_is_read() {
    // `@0-10`: `level.isClientSide()` returns `SUCCESS_SERVER` before `PART` or the rule is read,
    // so even a foot with no head and an exploding dimension answers `Client`.
    assert_eq!(bed_use(true, false, false, true, true, true), BedUse::Client);
    assert_eq!(bed_use(true, true, true, false, false, false), BedUse::Client);
}

#[test]
fn the_foot_is_walked_to_its_head_before_the_rule() {
    // `@11-56`: a foot whose `FACING` cell is not a bed is `CONSUME`, and that is decided before
    // `BedRule` (`@57-71`) — an exploding bed still only consumes the click.
    assert_eq!(bed_use(false, false, false, true, false, false), BedUse::HeadMissing);
    assert_eq!(bed_use(false, false, true, false, false, false), BedUse::Sleep);
    assert_eq!(bed_use(false, true, false, false, false, false), BedUse::Sleep);
}

#[test]
fn the_rule_beats_occupancy_and_occupancy_has_two_answers() {
    // `@73-180` comes before `@181-219`: an exploding bed never reaches `OCCUPIED`.
    assert_eq!(bed_use(false, true, true, true, true, true), BedUse::Explodes);
    // `@197-203` a villager woke; `@206-213` the overlay. Neither reaches sleep.
    assert_eq!(bed_use(false, true, true, false, true, true), BedUse::OccupiedKicked);
    assert_eq!(bed_use(false, true, true, false, true, false), BedUse::OccupiedShown);
    assert_eq!(bed_use(false, true, true, false, false, false), BedUse::Sleep);
}

#[test]
fn a_beds_two_halves_are_the_opposite_ways() {
    // `@24-38`: the head is `pos.relative(FACING)`; `@108-125`: the other half is the opposite.
    let foot: BlockPos = [0, 64, 0];
    assert_eq!(bed_other_half([0, 64, 0], Direction::North), [0, 64, 1]);
    assert_eq!(bed_other_half([0, 64, 0], Direction::South), [0, 64, -1]);
    assert_eq!(bed_other_half([0, 64, 0], Direction::East), [-1, 64, 0]);
    assert_eq!(bed_other_half([0, 64, 0], Direction::West), [1, 64, 0]);
    // The head is the same offset the other way: a bed's two halves are each other's opposite.
    for facing in Direction::HORIZONTAL {
        let step = facing.step();
        let head = [foot[0] + step[0], foot[1] + step[1], foot[2] + step[2]];
        assert_eq!(bed_other_half(head, facing), foot);
    }
    // A vertical `FACING` cannot be a bed's, but the arithmetic is still `opposite`.
    assert_eq!(bed_other_half(foot, Direction::Up), [0, 63, 0]);
}

#[test]
fn a_bed_needs_a_replaceable_head_inside_the_border() {
    // `@0-67`: `canBeReplaced(context) && getWorldBorder().isWithinBounds(other)`; either failing
    // answers `null`, so no bed is placed at all.
    assert!(bed_placement_allowed(true, true));
    assert!(!bed_placement_allowed(true, false));
    assert!(!bed_placement_allowed(false, true));
    assert!(!bed_placement_allowed(false, false));
}

// --- CakeBlock (`eat @0-115`, `getOutputSignal @0-6`, `updateShape @0-42`) ------------------------

#[test]
fn a_cakes_signal_counts_the_slices_left() {
    // `(7 - bites) * 2`: an uncut cake is a 14 and the last slice a 2.
    assert_eq!(cake_output_signal(0), 14);
    assert_eq!(cake_output_signal(1), 12);
    assert_eq!(cake_output_signal(5), 4);
    assert_eq!(cake_output_signal(6), 2);
    // Every slice is two of signal, which is what a comparator reads off the cake.
    for bites in 1..=CAKE_MAX_BITES {
        assert_eq!(cake_output_signal(bites - 1) - cake_output_signal(bites), 2);
    }
}

#[test]
fn eating_a_cake_is_pass_then_slices_then_the_removal() {
    // `@0-11`: `!player.canEat(false)` is `PASS` and nothing moves, even on the last slice.
    assert_eq!(cake_eat(false, 0), None);
    assert_eq!(cake_eat(false, CAKE_MAX_BITES), None);
    // `@62-87`: `bites < 6` writes `bites + 1`.
    for bites in 0..CAKE_MAX_BITES {
        assert_eq!(cake_eat(true, bites), Some(CakeEat::Slice(bites + 1)));
    }
    // `@91-106`: at the last value the cake is removed instead, with `BLOCK_DESTROY` and no drop.
    assert_eq!(cake_eat(true, CAKE_MAX_BITES), Some(CakeEat::Finished));
}

#[test]
fn a_cake_dies_only_on_a_broken_support() {
    // `canSurvive @0-13`: `getBlockState(pos.below()).isSolid()` — read as `below_solid` by the
    // shape change below; a solid support keeps the cake whatever face changed.
    // `updateShape @0-42`: only a `DOWN` change can turn the cell into air.
    assert!(cake_shape_becomes_air(Direction::Down, false));
    assert!(!cake_shape_becomes_air(Direction::Down, true));
    for dir in [Direction::Up, Direction::North, Direction::South, Direction::West, Direction::East] {
        assert!(!cake_shape_becomes_air(dir, false), "{dir:?} is not the support face");
    }
}

// --- CampfireBlock (`entityInside @0-55`, `onProjectileHit @0-95`, `placeLiquid @0-140`) ---------

#[test]
fn a_lit_campfire_hurts_a_living_body_by_its_own_damage() {
    // `@0-37`: `LIT && entity instanceof LivingEntity`; the campfire hurts `1`, the soul campfire
    // `2` (`Blocks.lambda$static$310`/`$311`), both as `(float)`.
    assert_eq!(campfire_burns(true, CAMPFIRE_FIRE_DAMAGE, true), Some(1.0f32));
    assert_eq!(campfire_burns(true, SOUL_CAMPFIRE_FIRE_DAMAGE, true), Some(2.0f32));
    assert_eq!(campfire_burns(false, CAMPFIRE_FIRE_DAMAGE, true), None);
    assert_eq!(campfire_burns(true, CAMPFIRE_FIRE_DAMAGE, false), None);
    assert_eq!(CAMPFIRE_FIRE_DAMAGE, 1);
    assert_eq!(SOUL_CAMPFIRE_FIRE_DAMAGE, 2);
}

#[test]
fn only_a_burning_projectile_lights_a_dry_unlit_campfire() {
    // `@0-95`: `ServerLevel && isOnFire && mayInteract && !LIT && !WATERLOGGED`; each failing
    // alone writes nothing, which is the whole of the branch.
    assert!(campfire_projectile_lights(true, true, true, false, false));
    assert!(!campfire_projectile_lights(false, true, true, false, false));
    assert!(!campfire_projectile_lights(true, false, true, false, false));
    assert!(!campfire_projectile_lights(true, true, false, false, false));
    assert!(!campfire_projectile_lights(true, true, true, true, false));
    assert!(!campfire_projectile_lights(true, true, true, false, true));
    // `@88-90` writes `LIT` with `11` = neighbours | clients | immediate; nothing else moves.
}

#[test]
fn water_floods_an_unwaterlogged_campfire_and_dowses_the_flame_it_had() {
    // `@0-26`: `!WATERLOGGED && fluidState.is(Fluids.WATER)`; anything else returns false.
    assert_eq!(campfire_place_liquid(false, true, true), Some(true));
    assert_eq!(campfire_place_liquid(false, true, false), Some(false));
    assert_eq!(campfire_place_liquid(true, true, true), None);
    assert_eq!(campfire_place_liquid(false, false, true), None);
    // `@42-78` runs `dowse` only for a flame: the lit answer is what the sound and the puffs hang on.
    assert!(!campfire_place_liquid(false, true, false).unwrap());
}

#[test]
fn a_bee_is_sedated_by_smoke_five_cells_down() {
    // `isSmokeyPos @2-4`: `i = 1; i <= 5; i++`.
    let lit_at = |depth: i32| move |i: i32| (i == depth, false, false);
    assert!(!campfire_sedates(lit_at(0)));
    assert!(campfire_sedates(lit_at(1)));
    assert!(campfire_sedates(lit_at(5)));
    // `@2-4` stops at five: a sixth cell down is not read.
    assert!(!campfire_sedates(lit_at(6)));
    // `@30-49`: a cell that blocks the virtual post ends the walk with the cell below it (`@56-71`).
    assert!(campfire_sedates(|i| (false, i == 2, true)));
    assert!(!campfire_sedates(|i| (false, i == 2, false)));
    // The post.s answer is the *first* blocking cell: a lit campfire under a later post is never read.
    assert!(!campfire_sedates(|i| (i == 4, i == 2, false)));
}

// --- ComposterBlock (`useItemOn @0-125`, `extractProduce @0-105`) --------------------------------

#[test]
fn the_composter_click_is_pass_holds_or_fills() {
    // `@15-34`, `@109-124`: `LEVEL >= READY (8)` and a non-compostable item go to the parent.
    assert_eq!(composter_use_item_on(8, true), ComposterUse::Pass);
    assert_eq!(composter_use_item_on(8, false), ComposterUse::Pass);
    assert_eq!(composter_use_item_on(0, false), ComposterUse::Pass);
    // `@37-41`: full but not ready — `SUCCESS` and nothing written.
    assert_eq!(composter_use_item_on(7, true), ComposterUse::Holds);
    // `@44-102`: the server fills; every level below the top is a fill, `0` included.
    for level in 0..7 {
        assert_eq!(composter_use_item_on(level, true), ComposterUse::Fills, "level {level}");
    }
}

#[test]
fn the_bone_meal_lands_above_the_composter_with_two_float_draws() {
    // `extractProduce @7-30`: lower corner + (0.5, 1.01, 0.5), then `offsetRandomXZ(random, 0.7f)`
    // = `(nextFloat() - 0.5f) * 0.7f` on x and z, in f32 and only then widened.
    let pos: BlockPos = [3, 70, -5];
    let centre = law::shapes::offset_random_xz(pos, 0.5, 0.5);
    assert_eq!(centre.x.to_bits(), 3.5f64.to_bits());
    assert_eq!(centre.y.to_bits(), 71.01f64.to_bits());
    assert_eq!(centre.z.to_bits(), (-4.5f64).to_bits());
    // A zero draw is the -0.35 corner of the spread, and the f32 product is what widens.
    let low = law::shapes::offset_random_xz(pos, 0.0, 0.0);
    assert_eq!(low.x, 3.5 + f64::from((-0.5f32) * 0.7f32));
    assert_eq!(low.z, -4.5 + f64::from((-0.5f32) * 0.7f32));
    // A one draw is the +0.35 corner.
    let high = law::shapes::offset_random_xz(pos, 1.0, 1.0);
    assert_eq!(high.x, 3.5 + f64::from(0.5f32 * 0.7f32));
    assert_eq!(high.z, -4.5 + f64::from(0.5f32 * 0.7f32));
    // y never moves with the draws, and the entity keeps its default pickup delay.
    assert_eq!(high.y, centre.y);
    assert_eq!(law::shapes::offset_random_xz([0, 0, 0], 0.5, 0.5).y, 1.01);
}

// --- ConcretePowderBlock (`onLand @0-24`, `getStateForPlacement @0-42`) --------------------------

#[test]
fn a_landing_powder_writes_concrete_only_when_it_solidifies() {
    // `@0-24`: `shouldSolidify(level, pos, state)` then `setBlock(concrete, 3)`; else nothing.
    assert_eq!(concrete_powder_on_land(true), Some(3));
    assert_eq!(concrete_powder_on_land(false), None);
    // The flags are the jar's `iconst_3`.
    assert_eq!(concrete_powder_on_land(true), Some(law::neighbor::update_flags::ALL));
}

// --- CopperBulbBlock (`checkAndFlip @0-117`, `onPlace @0-34`, `neighborChanged @0-22`) -----------

#[test]
fn the_bulb_flips_on_the_falling_edge_and_sounds_the_new_light() {
    // `@7-25`: `flag == POWERED` returns without a write.
    assert_eq!(copper_bulb_flip(false, false, false), None);
    assert_eq!(copper_bulb_flip(true, true, true), None);
    // `@29-56`: the falling edge (signal gone) keeps `LIT` and clears `POWERED`; the sound is the
    // light that is now — on stays on, off stays off.
    assert_eq!(
        copper_bulb_flip(true, true, false),
        Some((true, false, CopperBulbSound::TurnOn))
    );
    assert_eq!(
        copper_bulb_flip(false, true, false),
        Some((false, false, CopperBulbSound::TurnOff))
    );
    // The rising edge cycles `LIT`, so a lit bulb goes dark and sounds `TURN_OFF`.
    assert_eq!(
        copper_bulb_flip(true, false, true),
        Some((false, true, CopperBulbSound::TurnOff))
    );
    assert_eq!(
        copper_bulb_flip(false, false, true),
        Some((true, true, CopperBulbSound::TurnOn))
    );
}

#[test]
fn a_bulb_only_reads_its_neighbours_on_the_server_and_a_real_change() {
    // `onPlace @0-34`: `!state.is(oldState.getBlock()) && level instanceof ServerLevel`.
    assert!(copper_bulb_runs(true, true));
    assert!(!copper_bulb_runs(false, true));
    assert!(!copper_bulb_runs(true, false));
    assert!(!copper_bulb_runs(false, false));
}

// --- ChorusFlowerBlock (`randomTick @0-414`) -----------------------------------------------------

#[test]
fn the_flower_walk_counts_plants_and_stops_on_support() {
    use ChorusBelow::*;
    // `@95-159`: `i = 1` at a plant below, then `i++` per plant, four steps at most.
    let run = chorus_run(|i| if i == 1 { Plant } else { Air });
    assert_eq!(run, ChorusRun { plants: 1, supported: false });
    // A run that ends on the support tag keeps what it counted and sets `supported`.
    let run = chorus_run(|i| match i {
        1 | 2 => Plant,
        3 => Support,
        _ => Other,
    });
    assert_eq!(run, ChorusRun { plants: 2, supported: true });
    // Four steps: five plants below are counted as five, and the walk does not read a sixth.
    let mut reads = 0;
    let run = chorus_run(|i| {
        reads += 1;
        assert!(i <= 5, "the walk reads below(5) at most, not below({i})");
        Plant
    });
    assert_eq!(run, ChorusRun { plants: 5, supported: false });
    assert_eq!(reads, 4);
    // Anything else below ends the walk where it stands.
    let run = chorus_run(|i| if i <= 2 { Plant } else { Air });
    assert_eq!(run, ChorusRun { plants: 2, supported: false });
}

#[test]
fn the_flower_grows_by_support_air_or_a_long_enough_walk() {
    use ChorusBelow::*;
    let one = ChorusRun { plants: 1, supported: false };
    let three = ChorusRun { plants: 3, supported: false };
    // `@43-49`: a dead flower (age 5) returns before any of the branches.
    assert!(!chorus_can_grow(CHORUS_DEAD_AGE, Support, three, 4));
    assert!(!chorus_can_grow(CHORUS_DEAD_AGE, Air, three, 4));
    // `@66-80`: a support below grows with no draw at all.
    assert!(chorus_can_grow(0, Support, one, 0));
    // `@196-205`: air below grows too.
    assert!(chorus_can_grow(4, Air, one, 0));
    // `@162-191`: `j < 2` grows regardless of the draw.
    assert!(chorus_can_grow(0, Plant, one, 0));
    // `@187`: `if (j > draw) skip` — equality still grows, one more does not.
    assert!(chorus_can_grow(0, Plant, three, 3));
    assert!(!chorus_can_grow(0, Plant, three, 2));
    assert!(!chorus_can_grow(0, Plant, three, 0));
    // Anything else below (a block that is neither plant, support nor air) never grows.
    assert!(!chorus_can_grow(0, Other, three, 5));
}

#[test]
fn a_flower_ticks_only_under_air_and_below_the_ceiling() {
    // `@6-27`: `isEmptyBlock(pos.above()) && above.getY() <= level.getMaxY()`.
    assert!(chorus_flower_ticks(true, 10, 10));
    assert!(chorus_flower_ticks(true, 9, 10));
    assert!(!chorus_flower_ticks(true, 11, 10));
    assert!(!chorus_flower_ticks(false, 0, 10));
}

#[test]
fn sideways_attempts_are_one_draw_plus_the_support() {
    // `@271-286`: `k = nextInt(4)`, then `iinc` when the walk found support.
    assert_eq!(chorus_sideways_attempts(false, 0), 0);
    assert_eq!(chorus_sideways_attempts(false, 3), 3);
    assert_eq!(chorus_sideways_attempts(true, 0), 1);
    assert_eq!(chorus_sideways_attempts(true, 3), 4);
    // `k = 0` is no attempt at all, which is how a flower dies sideways without moving.
    assert_eq!(chorus_sideways_attempts(false, 0), 0);
}

#[test]
fn a_sideways_cell_needs_itself_its_floor_and_its_other_sides_empty() {
    // `@320-352`: `isEmptyBlock(p) && isEmptyBlock(p.below()) && allNeighborsEmpty(level, p, dir.opposite)`.
    assert!(chorus_sideways_ok(true, true, true));
    assert!(!chorus_sideways_ok(false, true, true));
    assert!(!chorus_sideways_ok(true, false, true));
    assert!(!chorus_sideways_ok(true, true, false));
}

#[test]
fn a_flower_on_air_stands_only_on_exactly_one_plant_beside_it() {
    use ChorusBelow::{Air, Other, Plant, Support};
    use ChorusCell::{Air as CAir, Other as COther, Plant as CPlant};
    // `@12-36`: a plant or the support tag below answers `true` immediately.
    assert!(chorus_flower_can_survive(Plant, [COther; 4]));
    assert!(chorus_flower_can_survive(Support, [CAir; 4]));
    // `@37-46`: a cell below that is neither plant, support nor air answers `false`.
    assert!(!chorus_flower_can_survive(Other, [CPlant, CAir, CAir, CAir]));
    // `@47-134`: air below needs exactly one plant; a second plant fails (`@106-112`).
    assert!(chorus_flower_can_survive(Air, [CPlant, CAir, CAir, CAir]));
    assert!(!chorus_flower_can_survive(Air, [CPlant, CPlant, CAir, CAir]));
    // A neighbour that is neither plant nor air fails (`@127-128`) — a flower or a support cell
    // included, because the test is `state.is(this)`.
    assert!(!chorus_flower_can_survive(Air, [CPlant, CAir, COther, CAir]));
    assert!(!chorus_flower_can_survive(Air, [CPlant, ChorusCell::Flower, CAir, CAir]));
    assert!(!chorus_flower_can_survive(Air, [CPlant, ChorusCell::Support, CAir, CAir]));
    // No plant at all, and the answer is `false` (`@132-134`).
    assert!(!chorus_flower_can_survive(Air, [CAir; 4]));
}


#[test]
fn a_flowers_shape_change_never_schedules_on_the_face_above() {
    // `@0-23`: `if (dir != UP && !state.canSurvive(...)) scheduleTick(pos, this, 1)`.
    assert_eq!(chorus_flower_update_shape(Direction::Down, false), Some(1));
    assert_eq!(chorus_flower_update_shape(Direction::North, false), Some(1));
    assert_eq!(chorus_flower_update_shape(Direction::Up, false), None);
    assert_eq!(chorus_flower_update_shape(Direction::Down, true), None);
}


// --- ChorusPlantBlock (`getStateWithConnections @0-315`, `canSurvive @0-171`) ---------------------

#[test]
fn the_plant_connects_down_to_support_and_up_and_out_to_plant_or_flower() {
    use ChorusCell::*;
    // `@77-110`: `DOWN = below.is(this) || below.is(CHORUS_FLOWER) || below.is(SUPPORTS_CHORUS_PLANT)`.
    let connections = chorus_plant_connections(Support, Flower, [Plant, Air, Other, Flower]);
    assert_eq!(connections, [true, true, true, false, false, true]);
    // Air above and beside; a support below is the only connection.
    let connections = chorus_plant_connections(Support, Air, [Air; 4]);
    assert_eq!(connections, [true, false, false, false, false, false]);
    // A flower below connects too; a plain other block does not.
    assert_eq!(chorus_plant_connections(Flower, Other, [Other; 4]), [true, false, false, false, false, false]);
    assert_eq!(chorus_plant_connections(Other, Plant, [Other; 4]), [false, true, false, false, false, false]);
}

#[test]
fn a_plant_survives_on_its_floor_or_on_one_supported_arm() {
    use ChorusCell::*;
    let plant_side = ChorusSide { plant: true, supported_below: false, air: false };
    let supported_side = ChorusSide { plant: true, supported_below: true, air: false };
    let air_side = ChorusSide { plant: false, supported_below: false, air: true };
    let other_side = ChorusSide { plant: false, supported_below: false, air: false };
    // `@145-170`: the cell below is this plant or the support tag.
    assert!(chorus_plant_can_survive(Plant, true, [air_side; 4]));
    assert!(chorus_plant_can_survive(Support, true, [air_side; 4]));
    assert!(!chorus_plant_can_survive(Air, true, [air_side; 4]));
    // `@107-141`: a plant neighbour supported from below succeeds outright.
    assert!(chorus_plant_can_survive(Air, true, [supported_side, air_side, air_side, air_side]));
    // `@100-106`: with both above and below non-air, the first plant neighbour fails outright.
    assert!(!chorus_plant_can_survive(Plant, false, [plant_side, air_side, air_side, air_side]));
    // An unsupported plant neighbour does not save it, and `@119-128` fails on a non-air other.
    assert!(!chorus_plant_can_survive(Air, true, [plant_side; 4]));
    assert!(!chorus_plant_can_survive(Air, true, [other_side, air_side, air_side, air_side]));
    // Air above means `both` is false, so the plant neighbour is allowed to be there.
    assert!(chorus_plant_can_survive(Plant, true, [supported_side, air_side, air_side, air_side]));
}

#[test]
fn the_plant_shape_change_schedules_or_writes_one_property() {
    use ChorusCell::*;
    // `@0-15`: a cell that no longer survives owes the destroy tick and the parent's answer.
    assert_eq!(chorus_plant_update_shape(false, Direction::Down, Plant), ChorusPlantShape::Schedule(1));
    // `@84-109`: `DOWN` also accepts the support tag; `UP` and the sides only plant or flower.
    assert_eq!(chorus_plant_update_shape(true, Direction::Down, Support), ChorusPlantShape::Set(true));
    assert_eq!(chorus_plant_update_shape(true, Direction::Up, Support), ChorusPlantShape::Set(false));
    assert_eq!(chorus_plant_update_shape(true, Direction::Up, Flower), ChorusPlantShape::Set(true));
    assert_eq!(chorus_plant_update_shape(true, Direction::North, Flower), ChorusPlantShape::Set(true));
    assert_eq!(chorus_plant_update_shape(true, Direction::East, Air), ChorusPlantShape::Set(false));
}

// --- CarvedPumpkinBlock (`trySpawnGolem @0-188`, `spawnGolemInWorld @0-107`) ---------------------

/// A pattern frame over a world column, `(0, 0, 0)` the pumpkin: anything unnamed is `Other`, so a
/// pattern that needs air must be given air explicitly (which is what `~` means).
fn frame(cells: &[(i32, i32, i32, GolemCell)]) -> impl Fn(i32, i32, i32) -> GolemCell {
    move |x, y, z| {
        cells
            .iter()
            .find(|&&(cx, cy, cz, _)| (cx, cy, cz) == (x, y, z))
            .map_or(GolemCell::Other, |&(_, _, _, cell)| cell)
    }
}

#[test]
fn a_pumpkin_on_two_snow_blocks_builds_a_snow_golem() {
    let pumpkin: BlockPos = [10, 70, -3];
    let cell = frame(&[
        (0, 0, 0, GolemCell::Pumpkin),
        (0, 1, 0, GolemCell::Snow),
        (0, 2, 0, GolemCell::Snow),
    ]);
    let spawn = golem_trigger(pumpkin, cell).expect("the snow pattern");
    assert_eq!(spawn.golem, GolemKind::Snow);
    // `trySpawnGolem@39-42`: the golem takes `match.getBlock(0, 2, 0)` — the bottom snow block.
    assert_eq!(spawn.at, [10, 68, -3]);
    assert!(!spawn.player_created);
    assert_eq!(spawn.chest, None);
    // `clearPatternBlocks @0-79`: pumpkin, snow, snow — top row first.
    assert_eq!(spawn.clear, vec![[10, 70, -3], [10, 69, -3], [10, 68, -3]]);
}

#[test]
fn three_iron_blocks_and_two_arms_build_a_player_created_iron_golem() {
    let pumpkin: BlockPos = [0, 64, 0];
    let cell = frame(&[
        (0, 0, 0, GolemCell::Air),
        (1, 0, 0, GolemCell::Pumpkin),
        (2, 0, 0, GolemCell::Air),
        (0, 1, 0, GolemCell::Iron),
        (1, 1, 0, GolemCell::Iron),
        (2, 1, 0, GolemCell::Iron),
        (0, 2, 0, GolemCell::Air),
        (1, 2, 0, GolemCell::Iron),
        (2, 2, 0, GolemCell::Air),
    ]);
    let spawn = golem_trigger(pumpkin, cell).expect("the iron pattern");
    assert_eq!(spawn.golem, GolemKind::Iron);
    // `@101-104`: `match.getBlock(1, 2, 0)`, the iron block under the arms.
    assert_eq!(spawn.at, [1, 62, 0]);
    // `@88-93`: `setPlayerCreated(true)`.
    assert!(spawn.player_created);
    assert_eq!(spawn.chest, None);
    // All nine cells are cleared, `~` included (`clearPatternBlocks` walks the whole pattern).
    assert_eq!(spawn.clear.len(), 9);
    assert_eq!(spawn.clear[0], [0, 64, 0]);
    assert_eq!(spawn.clear[8], [2, 62, 0]);
}

#[test]
fn a_pumpkin_on_copper_builds_a_golem_and_turns_the_copper_into_a_chest() {
    let pumpkin: BlockPos = [5, 80, 5];
    let cell = frame(&[(0, 0, 0, GolemCell::Pumpkin), (0, 1, 0, GolemCell::Copper)]);
    let spawn = golem_trigger(pumpkin, cell).expect("the copper pattern");
    assert_eq!(spawn.golem, GolemKind::Copper);
    // `@157-160`: `getBlock(0, 0, 0)` is the pumpkin's own cell.
    assert_eq!(spawn.at, [5, 80, 5]);
    assert!(!spawn.player_created);
    // `replaceCopperBlockWithChest @1-3`: `(0, 1, 0)`, the copper block under the pumpkin.
    assert_eq!(spawn.chest, Some([5, 79, 5]));
    assert_eq!(spawn.clear, vec![[5, 80, 5], [5, 79, 5]]);
}

#[test]
fn a_pattern_with_a_missing_cell_builds_nothing() {
    let pumpkin: BlockPos = [0, 64, 0];
    // One snow block short: neither the iron nor the copper pattern matches either.
    let cell = frame(&[(0, 0, 0, GolemCell::Pumpkin), (0, 1, 0, GolemCell::Snow)]);
    assert_eq!(golem_trigger(pumpkin, cell), None);
    // A pumpkin with nothing under it at all.
    let cell = frame(&[(0, 0, 0, GolemCell::Pumpkin)]);
    assert_eq!(golem_trigger(pumpkin, cell), None);
    // The frame is not symmetric: a pumpkin one row *below* the top cell is not the pattern's `^`.
    let cell = frame(&[
        (0, 0, 0, GolemCell::Snow),
        (0, 1, 0, GolemCell::Pumpkin),
        (0, 2, 0, GolemCell::Snow),
    ]);
    assert_eq!(golem_trigger(pumpkin, cell), None);
}


// --- DirtPathBlock (`canSurvive @0-36`, `updateShape @0-45`) -------------------------------------

#[test]
fn a_path_needs_air_above_it_but_a_fence_gate_may_stand_on_it() {
    // `@0-36`: `!above.isSolid() || above.getBlock() instanceof FenceGateBlock`.
    assert!(dirt_path_can_survive(false, false));
    assert!(dirt_path_can_survive(true, true));
    assert!(!dirt_path_can_survive(true, false));
}

#[test]
fn only_the_face_above_schedules_a_paths_death() {
    // `@22-23`: `dir == UP && !canSurvive -&gt; scheduleTick(pos, this, 1)`.
    assert_eq!(dirt_path_update_shape(Direction::Up, false), Some(1));
    assert_eq!(dirt_path_update_shape(Direction::Up, true), None);
    for dir in [Direction::Down, Direction::North, Direction::South, Direction::West, Direction::East] {
        assert_eq!(dirt_path_update_shape(dir, false), None, "{dir:?} is not the face above");
    }
}

// --- BuddingAmethystBlock (`randomTick @0-212`) --------------------------------------------------

#[test]
fn the_budding_gate_fails_four_ticks_in_five_and_picks_a_direction_by_enum_order() {
    // `@0-11`: `nextInt(5) != 0` returns; only a zero draw grows.
    assert_eq!(BUDDING_AMETHYST_GATE, 5);
    // `@12-27`: `DIRECTIONS[random.nextInt(Direction.values().length)]`.
    let order = [Direction::Down, Direction::Up, Direction::North, Direction::South, Direction::West, Direction::East];
    for (draw, want) in order.into_iter().enumerate() {
        assert_eq!(budding_direction(draw as i32), want);
    }
    assert_eq!(budding_direction(6), Direction::Down);
}

#[test]
fn a_bud_grows_one_step_only_into_the_face_it_already_looks_out_of() {
    // `@48-61`: `canClusterGrowAtState` — air, or full water — grows a small bud.
    let air = budding_growth(AmethystCell::Air, Direction::Up).expect("air grows");
    assert_eq!(air, BuddingGrowth { bud: "small_amethyst_bud", waterlogged: false });
    let water = budding_growth(AmethystCell::Water, Direction::Up).expect("water grows");
    assert_eq!(water, BuddingGrowth { bud: "small_amethyst_bud", waterlogged: true });
    // `@64-93`: a small bud grows to medium only when `FACING == dir`, and takes the neighbour's
    // fluid into `WATERLOGGED`.
    let small = AmethystCell::Bud {
        size: AmethystSize::Small,
        facing: Direction::East,
        fluid_is_water: true,
    };
    assert_eq!(
        budding_growth(small, Direction::East),
        Some(BuddingGrowth { bud: "medium_amethyst_bud", waterlogged: true })
    );
    assert_eq!(budding_growth(small, Direction::West), None);
    // `@96-125` and `@128-155`: the same step for medium and large, the last one a cluster.
    let medium = AmethystCell::Bud {
        size: AmethystSize::Medium,
        facing: Direction::Up,
        fluid_is_water: false,
    };
    assert_eq!(
        budding_growth(medium, Direction::Up),
        Some(BuddingGrowth { bud: "large_amethyst_bud", waterlogged: false })
    );
    let large = AmethystCell::Bud {
        size: AmethystSize::Large,
        facing: Direction::North,
        fluid_is_water: false,
    };
    assert_eq!(
        budding_growth(large, Direction::North),
        Some(BuddingGrowth { bud: "amethyst_cluster", waterlogged: false })
    );
    assert_eq!(budding_growth(large, Direction::South), None);
    // A cluster has nothing to grow into, and neither has a plain other block.
    let cluster = AmethystCell::Bud {
        size: AmethystSize::Cluster,
        facing: Direction::Up,
        fluid_is_water: true,
    };
    assert_eq!(budding_growth(cluster, Direction::Up), None);
    assert_eq!(budding_growth(AmethystCell::Other, Direction::Up), None);
}

// --- section 6: the block gaps (`canSupportCenter`, candles, coral, the shelf, the pot) ----------
//
// One case per branch that could be taken the other way: the `DOWN` carve-out a candle never meets,
// the candle that wraps at four and keeps its water, the candle cake that refuses a flame, the coral
// draw spent only when it is dry, the shelf's row counted down from the top, the pot that answers the
// client before it reads anything, the plant head that dies on a same-half neighbour, and the
// beetroot whose gate is a zero draw — not a non-zero one.

#[test]
fn the_support_centre_carve_out_is_the_down_face_only() {
    // `Block.canSupportCenter@8-26`: a `DOWN` read of `#unstable_bottom_center` answers false before
    // the face is asked, so a sturdy cell under a candle (an `UP` read, `@27-37`) still holds it.
    assert!(!can_support_center(Direction::Down, true, true));
    assert!(can_support_center(Direction::Down, false, true));
    assert!(!can_support_center(Direction::Up, true, false));
    assert!(can_support_center(Direction::Up, true, true));
    // The tag only ever subtracts: no face is held by a cell that is not sturdy.
    for dir in Direction::ALL {
        assert!(!can_support_center(dir, false, false), "{dir:?}");
    }
}

#[test]
fn a_lit_candle_counts_three_per_candle() {
    // `CandleBlock.lambda$static$0@0-35`: `LIT ? 3 * CANDLES : 0`, and `CANDLES` runs 1..=4.
    assert_eq!((CANDLE_MIN_CANDLES, CANDLE_MAX_CANDLES), (1, 4));
    for candles in CANDLE_MIN_CANDLES..=CANDLE_MAX_CANDLES {
        assert_eq!(candle_light_emission(true, candles), 3 * candles as i32);
        assert_eq!(candle_light_emission(false, candles), 0);
    }
    assert_eq!(candle_light_emission(true, 4), 12);
    assert_eq!(CANDLE_LIGHT_PER_CANDLE, 3);
}

#[test]
fn the_fourth_candle_wraps_and_the_fresh_one_reads_the_water() {
    use CandlePlacement::*;
    // `CandleBlock.getStateForPlacement@12-30`: `state.cycle(CANDLES)` on the same cell, so 1→2→3→4→1.
    assert_eq!(candle_placement(true, 1, false), Stacked(2));
    assert_eq!(candle_placement(true, 3, false), Stacked(4));
    assert_eq!(candle_placement(true, 4, false), Stacked(1));
    // The water the stacked cell already had is not re-read from the fluid (`@12-30` returns first).
    assert_eq!(candle_placement(true, 2, true), Stacked(3));
    // `@31-71`: a fresh candle takes the cell's fluid.
    assert_eq!(candle_placement(false, 1, true), Fresh { waterlogged: true });
    assert_eq!(candle_placement(false, 4, false), Fresh { waterlogged: false });
    // `canBeReplaced@0-46`: one candle more only while below four.
    assert!(candle_can_be_replaced(false, true, 3));
    assert!(!candle_can_be_replaced(false, true, 4));
    assert!(!candle_can_be_replaced(true, true, 1));
    assert!(!candle_can_be_replaced(false, false, 1));
}

#[test]
fn blowing_out_a_candle_needs_the_hand_the_rights_and_the_flame() {
    // `CandleBlock.useItemOn@0-46`: all three, and the write is `setLit(false)` at flags `11`.
    assert!(candle_extinguishes(true, true, true));
    assert!(!candle_extinguishes(true, true, false));
    assert!(!candle_extinguishes(true, false, true));
    assert!(!candle_extinguishes(false, true, true));
    assert_eq!(CANDLE_SET_LIT_FLAGS, 11);
    assert_eq!(CANDLE_SET_LIT_FLAGS, law::neighbor::update_flags::ALL_IMMEDIATE);
}

#[test]
fn water_dowses_a_lit_candle_and_a_dry_one_is_dowsed_by_nothing() {
    // `CandleBlock.placeLiquid@0-105`: `WATERLOGGED` or a non-water fluid returns false at `@13-28`.
    assert_eq!(candle_place_liquid(false, true, true), Some(true));
    assert_eq!(candle_place_liquid(false, true, false), Some(false));
    assert_eq!(candle_place_liquid(true, true, true), None);
    assert_eq!(candle_place_liquid(false, false, true), None);
    // `canBeLit@0-29` and a burning projectile: `!WATERLOGGED && !LIT` and the server (`@0-33`).
    assert!(candle_lit_by_projectile(false, true, false, false));
    assert!(!candle_lit_by_projectile(true, true, false, false));
    assert!(!candle_lit_by_projectile(false, false, false, false));
    assert!(!candle_lit_by_projectile(false, true, true, false));
    assert!(!candle_lit_by_projectile(false, true, false, true));
    // `onExplosionHit@0-44` reads the same field backwards.
    assert!(candle_blown_out(true, true));
    assert!(!candle_blown_out(true, false));
    assert!(!candle_blown_out(false, true));
}

#[test]
fn a_candle_cake_refuses_a_flame_and_reads_the_candle_only_above_half() {
    use CandleCakeUse::*;
    // `candleHit@0-19`: strictly above the cake's own half.
    assert!(candle_cake_candle_hit(64.51, 64));
    assert!(!candle_cake_candle_hit(64.5, 64));
    assert!(!candle_cake_candle_hit(64.2, 64));
    // `useItemOn@0-23`: flint and steel or a fire charge answers `PASS` before the hit is read.
    assert_eq!(candle_cake_use(true, true, true, true), Pass);
    assert_eq!(candle_cake_use(false, true, true, true), Extinguish);
    // An occupied hand, a cake hit, or a dark candle all fall to the parent (`@68-83`).
    assert_eq!(candle_cake_use(false, true, false, true), Parent);
    assert_eq!(candle_cake_use(false, false, true, true), Parent);
    assert_eq!(candle_cake_use(false, true, true, false), Parent);
    // `getAnalogOutputSignal@0-3` is the uncut cake's own signal, not a constant of its own.
    assert_eq!(CANDLE_CAKE_SIGNAL, cake_output_signal(0));
    assert_eq!(CANDLE_CAKE_SIGNAL, 14);
}

#[test]
fn a_candle_cake_is_always_eaten_whole() {
    use CakeEat::*;
    // `useWithoutItem@8-13` eats `Blocks.CAKE.defaultBlockState()`, so the bites read is always `0`.
    assert_eq!(candle_cake_eat(true), Some(Slice(1)));
    assert_eq!(candle_cake_eat(false), None);
    // The cake's own law keeps counting, which is what makes the constant read a fact and not a
    // guess: the same `cake_eat` at the last bite removes the cake.
    assert_eq!(cake_eat(true, CAKE_MAX_BITES), Some(Finished));
}

#[test]
fn a_drained_coral_dies_into_its_forms_ending() {
    use CoralForm::*;
    // `CoralBlock.tick@0-23` / `CoralPlantBlock.tick@0-36`: a wet coral writes nothing.
    assert_eq!(coral_tick(true, Full), None);
    assert_eq!(coral_tick(true, Plant), None);
    // A drained one dies, and the plant and fan forms clear `WATERLOGGED` (`@18-28`) where the block
    // does not.
    assert_eq!(coral_tick(false, Full), Some(Full));
    assert_eq!(coral_tick(false, Plant), Some(Plant));
    assert_ne!(coral_tick(false, Full), coral_tick(false, Plant));
}

#[test]
fn the_coral_death_draw_is_spent_only_when_it_is_dry() {
    // `updateShape@14-23`: `60 + random.nextInt(40)`.
    assert_eq!(coral_die_tick(true, 0), None);
    assert_eq!(coral_die_tick(true, 39), None);
    assert_eq!(coral_die_tick(false, 0), Some(CORAL_DIE_DELAY));
    assert_eq!(coral_die_tick(false, 39), Some(99));
    assert_eq!(CORAL_DIE_DELAY as i32, 60);
    assert_eq!(CORAL_DIE_SPREAD, 40);
}

#[test]
fn a_waterlogged_coral_plant_is_wet_without_a_neighbour() {
    // `BaseCoralPlantTypeBlock.scanForWater@1-17` answers true on its own `WATERLOGGED`, before the
    // six neighbours are read (`@18-54`).
    assert!(coral_scan_for_water(true, |_| false));
    assert!(!coral_scan_for_water(false, |_| false));
    assert!(coral_scan_for_water(false, |dir| dir == Direction::East));
    // The full block has no such property, so it reads the neighbours only (`@0-58`).
    assert!(coral_scan_for_water(false, |dir| dir == Direction::Up));
    assert!(!coral_scan_for_water(false, |_| false));
}

#[test]
fn a_coral_plant_dies_on_its_floor_and_schedules_its_fluid() {
    use CoralPlantShape::*;
    // `updateShape@2-24`: only the `DOWN` face turns the plant to air.
    assert_eq!(coral_plant_update_shape(Direction::Down, false, true, 0, false), Air);
    assert_ne!(
        coral_plant_update_shape(Direction::Up, false, true, 0, false),
        Air,
        "an UP change never kills the plant"
    );
    // `@33` and `@37-65`: the death tick when dry, the fluid tick when waterlogged.
    assert_eq!(
        coral_plant_update_shape(Direction::Up, true, false, 7, false),
        Owed { die: Some(67), water: None }
    );
    assert_eq!(
        coral_plant_update_shape(Direction::Up, true, true, 0, true),
        Owed { die: None, water: Some(law::world_hooks::WATER_TICK_DELAY) }
    );
    assert_eq!(
        coral_plant_update_shape(Direction::Up, true, false, 0, true),
        Owed { die: Some(60), water: Some(law::world_hooks::WATER_TICK_DELAY) }
    );
}

#[test]
fn a_bud_dies_only_on_the_face_it_hangs_from() {
    use AmethystClusterShape::*;
    // `updateShape@34-68`: `dir == FACING.getOpposite() && !canSurvive`.
    assert_eq!(amethyst_cluster_update_shape(Direction::Down, Direction::Up, false, false), Air);
    assert_ne!(amethyst_cluster_update_shape(Direction::North, Direction::Up, false, false), Air);
    assert_ne!(amethyst_cluster_update_shape(Direction::Down, Direction::Up, true, false), Air);
    // `@0-33`: a waterlogged bud schedules its fluid whatever the face.
    assert_eq!(
        amethyst_cluster_update_shape(Direction::North, Direction::Up, true, true),
        Owed { water: Some(law::world_hooks::WATER_TICK_DELAY) }
    );
    assert_eq!(amethyst_cluster_update_shape(Direction::North, Direction::Up, true, false), Owed { water: None });
}

#[test]
fn a_barrel_serves_the_server_that_has_its_block_entity() {
    // `useWithoutItem@0-62` and `tick@0-27`: `!clientSide` and a `BarrelBlockEntity` in the cell.
    assert!(barrel_serves(false, true));
    assert!(!barrel_serves(true, true));
    assert!(!barrel_serves(false, false));
    assert!(!barrel_serves(true, false));
}

#[test]
fn a_full_hive_yields_shears_or_a_bottle_and_a_client_only_a_bottle() {
    use HiveHarvest::*;
    // `useItemOn@15-21`: a hive below five yields nothing, whatever the hand holds.
    assert_eq!(hive_harvest(4, true, true, true), None);
    assert_eq!(hive_harvest(5, true, true, false), Some(Shears));
    // `@31-50`: the shears need the server, so a client holding them falls to the bottle (`@127-134`).
    assert_eq!(hive_harvest(5, false, true, true), Some(Bottle));
    assert_eq!(hive_harvest(5, false, true, false), None);
    assert_eq!(hive_harvest(5, true, false, true), Some(Bottle));
    assert_eq!(hive_harvest(5, true, false, false), None);
    assert_eq!(BEEHIVE_MAX_HONEY_LEVELS, 5);
}

#[test]
fn smoke_resets_a_hive_and_a_real_harvest_angers_it() {
    use HiveClick::*;
    // `useItemOn@275-349`: nothing harvested is the parent's click, smoke or not.
    assert_eq!(hive_click(false, false), Parent);
    assert_eq!(hive_click(false, true), Parent);
    assert_eq!(hive_click(true, true), SmokeReset);
    assert_eq!(hive_click(true, false), AngerAndRelease);
    // `updateShape@35-49`: only a hive with a block entity can be emptied by the fire beside it.
    assert!(hive_emptied_by(true, true));
    assert!(!hive_emptied_by(true, false));
    assert!(!hive_emptied_by(false, true));
    // `playerWillDestroy@80-100`: the stack is offered only when the hive holds a bee or honey.
    assert!(hive_drops_itself(true, true, true, true, 0));
    assert!(hive_drops_itself(true, true, true, false, 1));
    assert!(!hive_drops_itself(true, true, true, false, 0));
    assert!(!hive_drops_itself(false, true, true, true, 5), "a client drops nothing");
    assert!(!hive_drops_itself(true, false, true, true, 5));
    assert!(!hive_drops_itself(true, true, false, true, 5));
}

#[test]
fn a_brushable_block_rereads_itself_two_ticks_later() {
    // `onPlace@0-7` and `updateShape@0-10` both schedule `bipush 2`.
    assert_eq!(BRUSHABLE_TICK_DELAY, 2);
    // `onBrokenAfterFall@9-25`: the event lands on the cell the body's centre falls in, and the id is
    // the `2001` break with the state the body carried.
    let (pos, event) = brushable_broken_after_fall(law::Vec3::new(1.99, 2.5, -0.01));
    assert_eq!(pos, [1, 2, -1]);
    assert_eq!(event, 2001);
}

#[test]
fn a_carpet_hears_every_face_where_a_cake_hears_only_the_floor() {
    // `CarpetBlock.updateShape@0-34` tests `canSurvive` alone — no face is named.
    assert!(carpet_becomes_air(false));
    assert!(!carpet_becomes_air(true));
    // The cake's body names its face, which is the difference between the two rows.
    assert!(!cake_shape_becomes_air(Direction::Up, false));
    assert!(cake_shape_becomes_air(Direction::Down, false));
}

#[test]
fn a_chain_owes_only_its_fluid_tick() {
    // `ChainBlock.updateShape@0-33`: waterlogged schedules water; there is no death to schedule.
    assert_eq!(chain_update_shape(true), Some(law::world_hooks::WATER_TICK_DELAY));
    assert_eq!(chain_update_shape(false), None);
}

#[test]
fn a_shelf_slot_counts_rows_down_from_the_top() {
    // `getHitSlot@0-25` with `getRows = 2`, `getColumns = 3`: the top row is slots 0..2, and the row
    // index grows downwards, so a high hit is row 0.
    let top_left = law::Vec3::new(0.1, 0.9, 0.5);
    let bottom_right = law::Vec3::new(0.9, 0.1, 0.5);
    assert_eq!(shelf_slot(Direction::South, top_left), Some(0));
    assert_eq!(shelf_slot(Direction::South, bottom_right), Some(5));
    assert_eq!(shelf_slot(Direction::South, law::Vec3::new(0.5, 0.5, 0.5)), Some(4));
    // The column is the low half of the row: `(0.1, 0.1)` is column 0 of row 1.
    assert_eq!(shelf_slot(Direction::South, law::Vec3::new(0.1, 0.1, 0.5)), Some(3));
    // A hit from above or below names no slot at all (`@206`).
    assert_eq!(shelf_slot(Direction::Up, top_left), None);
    assert_eq!(shelf_slot(Direction::Down, top_left), None);
    // The four faces read different axes: the north face mirrors x, the east mirrors z.
    assert_eq!(shelf_slot(Direction::North, law::Vec3::new(0.9, 0.9, 0.5)), Some(0));
    assert_eq!(shelf_slot(Direction::South, law::Vec3::new(0.9, 0.9, 0.5)), Some(2));
    assert_eq!(shelf_slot(Direction::West, law::Vec3::new(0.5, 0.9, 0.1)), Some(0));
    assert_eq!(shelf_slot(Direction::East, law::Vec3::new(0.5, 0.9, 0.1)), Some(2));
    assert_eq!(shelf_slot(Direction::West, law::Vec3::new(0.5, 0.9, 0.9)), Some(2));
    // `(1 - x)` is computed in `double` before the cast (`@130-134`), so a hit at x = 1.0 is column 0
    // of the first row, not a slot off the end.
    assert_eq!(shelf_hit_uv(Direction::North, law::Vec3::new(1.0, 0.9, 0.5)), Some([0.0, (0.9f64) as f32]));
}

#[test]
fn a_shelf_asks_the_book_before_the_slot() {
    use ShelfClick::*;
    // `useItemOn@8-13`, `@30-43`, `@62-106`: the ladder's order is the law — a hand that holds no book
    // is `TRY_WITH_EMPTY_HAND` even when the ray names no slot.
    assert_eq!(shelf_use_item_on(false, true, Some(0), false), Pass);
    assert_eq!(shelf_use_item_on(true, false, None, false), EmptyHand);
    assert_eq!(shelf_use_item_on(true, true, None, false), Pass);
    assert_eq!(shelf_use_item_on(true, true, Some(3), true), EmptyHand);
    assert_eq!(shelf_use_item_on(true, true, Some(3), false), Insert(3));
    // `useWithoutItem@0-109`: an empty slot consumes the click and writes nothing.
    assert_eq!(shelf_use_without_item(false, Some(0), true), Pass);
    assert_eq!(shelf_use_without_item(true, None, true), Pass);
    assert_eq!(shelf_use_without_item(true, Some(2), false), Consume);
    assert_eq!(shelf_use_without_item(true, Some(2), true), Remove(2));
    // `getAnalogOutputSignal@1-38`: a client answers 0, the server the last slot `+ 1`.
    assert_eq!(shelf_output_signal(true, 5), 0);
    assert_eq!(shelf_output_signal(false, 0), 1);
    assert_eq!(shelf_output_signal(false, 5), 6);
    assert_eq!((SHELF_ROWS * SHELF_COLUMNS), SHELF_MAX_BOOKS);
}

#[test]
fn a_crafting_table_opens_on_the_server_and_swings_on_the_client() {
    // `useWithoutItem@0-4`: the client opens nothing and awards nothing, and both answer `SUCCESS`.
    assert!(crafting_table_serves(false));
    assert!(!crafting_table_serves(true));
}

#[test]
fn a_tear_falls_on_one_draw_in_five_and_never_upwards() {
    // `animateTick@0-3`: only a zero draw reaches the rest of the body.
    assert!(crying_tear_place(0, Direction::North, false, false));
    assert!(!crying_tear_place(1, Direction::North, false, false));
    assert!(!crying_tear_place(4, Direction::North, false, false));
    // `@19-27`: `UP` is refused; `@44-67`: a neighbour that occludes *and* is sturdy stops the drop.
    assert!(!crying_tear_place(0, Direction::Up, false, false));
    assert!(!crying_tear_place(0, Direction::North, true, true));
    assert!(crying_tear_place(0, Direction::North, true, false));
    assert!(crying_tear_place(0, Direction::North, false, true));
    // `@68-168`: `0.5 + 0.6 * step` moves along the face, the still axis takes its draw.
    assert_eq!(CRYING_TEAR_GATE, 5);
    let offset = crying_tear_offset(Direction::North, [0.25, 0.5, 0.75]);
    assert_eq!(offset.x, 0.25);
    assert_eq!(offset.y, 0.5);
    assert_eq!(offset.z, CRYING_TEAR_HALF - CRYING_TEAR_STEP);
    let offset = crying_tear_offset(Direction::East, [0.0, 0.0, 0.0]);
    assert_eq!(offset.x, CRYING_TEAR_HALF + CRYING_TEAR_STEP);
    assert_eq!(offset.y, 0.0);
    assert_eq!(offset.z, 0.0);
}

#[test]
fn a_pot_answers_the_client_before_it_reads_and_takes_one_of_a_kind() {
    use PotUse::*;
    // `useItemOn@8-29`, `@30-40`: no block entity is `PASS`; the client's `SUCCESS` comes before
    // anything about the pot is read.
    assert_eq!(pot_use(false, false, false, true, true, true, 0.0), Pass);
    assert_eq!(pot_use(true, true, false, true, true, true, 0.0), Client);
    // `@48-82`: the pot takes a thing when it is empty, or holds the same one with room.
    assert!(pot_accepts(false, true, false, false));
    assert!(pot_accepts(false, false, true, true));
    assert!(!pot_accepts(false, false, true, false));
    assert!(!pot_accepts(false, false, false, true));
    assert!(!pot_accepts(true, true, false, false));
    // The pitch is the pot's fill (`@181-189`): `0.7F + 0.5F * fill` in f32, an empty pot 0.7.
    assert_eq!(pot_use(true, false, false, true, false, false, 0.0), Insert { pitch: 0.7 });
    for (fill, want) in [(1.0f32, 1.2f32), (0.5, 0.95), (0.25, 0.825)] {
        match pot_use(true, false, false, true, false, false, fill) {
            Insert { pitch } => assert!((pitch - want).abs() < 1e-6, "fill {fill} reads {want}"),
            other => panic!("a pot with room takes the thing, and this is {other:?}"),
        }
    }
    assert_eq!(pot_use(true, false, false, false, true, false, 0.5), EmptyHand);
    // `playerWillDestroy@12-56` and `onProjectileHit@0-75`.
    assert!(pot_shatters(true, false));
    assert!(!pot_shatters(true, true));
    assert!(!pot_shatters(false, false));
    assert!(pot_shattered_by_projectile(true, true, true));
    assert!(!pot_shattered_by_projectile(false, true, true));
    assert!(!pot_shattered_by_projectile(true, false, true));
    assert!(!pot_shattered_by_projectile(true, true, false));
    // `sipush 260` is the flag vocabulary's own sum.
    assert_eq!(POT_SHATTER_FLAGS, 260);
    assert_eq!(
        POT_SHATTER_FLAGS,
        law::neighbor::update_flags::INVISIBLE | law::neighbor::update_flags::SKIP_BLOCK_ENTITY_SIDEEFFECTS
    );
}

#[test]
fn a_double_plant_needs_its_other_half_and_not_its_own() {
    // `updateShape@12-49`: the face that points at the other half is `dir.axis == Y` on the matching
    // half — `UP` for a foot, `DOWN` for a head.
    let foot_to_head = double_plant_becomes_air(Direction::Up, true, true, false, true);
    assert!(!foot_to_head);
    // `@52-80`: a neighbour of the same half is air, and so is a foreign block.
    assert!(double_plant_becomes_air(Direction::Up, true, true, true, true));
    assert!(double_plant_becomes_air(Direction::Up, true, false, false, true));
    // The head's own reading of the same face: `DOWN` pointing at its foot.
    assert!(!double_plant_becomes_air(Direction::Down, false, true, true, true));
    assert!(double_plant_becomes_air(Direction::Down, false, true, false, true));
    // A sideways change never kills the plant, and the foot dies only when its floor fails.
    assert!(!double_plant_becomes_air(Direction::North, true, true, true, false));
    assert!(!double_plant_becomes_air(Direction::North, false, true, true, false));
    assert!(double_plant_becomes_air(Direction::Down, true, true, true, false));
    assert!(!double_plant_becomes_air(Direction::Down, false, true, true, false));
    // `setPlacedBy@31` writes with flags `3`.
    assert_eq!(DOUBLE_PLANT_UPPER_FLAGS, 3);
}

#[test]
fn a_cut_head_leaves_its_foot_as_the_water_or_the_air_it_stood_in() {
    use DoublePlantDrop::*;
    // `preventDropFromBottomPart@0-58`: only the head acts, and only over its own foot.
    assert_eq!(double_plant_drop(true, true, true, false), Replace { water: false, flags: 35, event: 2001 });
    assert_eq!(double_plant_drop(true, true, true, true), Replace { water: true, flags: 35, event: 2001 });
    assert_eq!(double_plant_drop(false, true, true, false), Nothing);
    assert_eq!(double_plant_drop(true, false, true, false), Nothing);
    assert_eq!(double_plant_drop(true, true, false, false), Nothing);
    // `bipush 35` is neighbours, clients and no drops.
    assert_eq!(
        law::neighbor::update_flags::NEIGHBORS
            | law::neighbor::update_flags::CLIENTS
            | law::neighbor::update_flags::SUPPRESS_DROPS,
        35
    );
    // `getSeed@0-36`: a foot seeds its own cell, a head the cell below.
    assert_eq!(double_plant_seed_y_offset(true), 0);
    assert_eq!(double_plant_seed_y_offset(false), -1);
}

#[test]
fn a_beetroot_grows_on_a_zero_draw_and_pays_a_third_of_the_meal() {
    // `randomTick@0-20`: `nextInt(3) != 0` hands the tick to `CropBlock.randomTick`, so only a zero
    // draw can grow — the opposite reading of the gate would grow two ticks in three.
    assert!(!beetroot_ticks_parent(0));
    assert!(beetroot_ticks_parent(1));
    assert!(beetroot_ticks_parent(2));
    // `getMaxAge@0-1` is 3, the age `growth::CROP_AGE_3` already carries.
    assert_eq!(BEETROOT_MAX_AGE, 3);
    // `getBonemealAgeIncrease@0-7`: the parent's answer over three, rounded down.
    assert_eq!(beetroot_bonemeal_increase(7), 2);
    assert_eq!(beetroot_bonemeal_increase(9), 3);
    assert_eq!(beetroot_bonemeal_increase(2), 0);
    assert_eq!(beetroot_bonemeal_increase(0), 0);
}

// ============================================================================
// 7. The block gaps, wave 6a: the waterlogged shells, the segmentables and the
//    placement rows (Mojang 26.2)
// ============================================================================
//
// The tests above pin the branches of the earlier sections; these pin the ones where this batch could
// be read the other way: the shell's face that can kill, the lantern's connected face, the pose that
// wraps, the stack that stops at four, the snow layer that outranks the fluid, the mushroom's fifth
// neighbour, and the `UP` face that is the only one a spore blossom hears.

#[test]
fn the_shell_schedules_its_water_on_every_face_but_the_one_that_kills() {
    // `BarrierBlock@0-51`, `HeavyCoreBlock@0-51`, `MangroveRootsBlock@0-51`,
    // `WaterloggedTransparentBlock@0-51`: no face is read, so every direction answers the fluid.
    for dir in Direction::ALL {
        assert_eq!(
            waterlogged_shell_update(None, dir, false, true),
            ShellShape::Owed { water: Some(5) }
        );
    }
    // `HangingRootsBlock@0-25`: `UP` is the one face that kills, and `@26-77` still answers the
    // parent for every other face.
    assert_eq!(
        waterlogged_shell_update(Some(Direction::Up), Direction::Up, false, true),
        ShellShape::Air
    );
    assert_eq!(
        waterlogged_shell_update(Some(Direction::Up), Direction::Down, false, true),
        ShellShape::Owed { water: Some(5) }
    );
    // A dry cell owes nothing (`@13` is the only branch of the `if`).
    assert_eq!(waterlogged_shell_update(None, Direction::Up, true, false), ShellShape::Owed { water: None });
    // `WATERLOGGED = level.getFluidState(pos).is(Fluids.WATER)` (`WaterloggedTransparentBlock@12-36`).
    assert!(waterlogged_placement(true));
    assert!(!waterlogged_placement(false));
    // `BarrierBlock.pickupBlock@0-34`: a survival player gets `ItemStack.EMPTY` whatever the fluid.
    assert!(barrier_fluid_needs_creative(true, true));
    assert!(!barrier_fluid_needs_creative(true, false));
    assert!(!barrier_fluid_needs_creative(false, true));
    // `getHorizontalDirection().getOpposite()` (`GlazedTerracottaBlock@0-20`), read through the row
    // name `decoration::glazed_terracotta_facing` carries.
    assert_eq!(law::decoration::glazed_terracotta_facing(Direction::North), Direction::South);
}

#[test]
fn a_lantern_hangs_from_the_face_it_points_at() {
    // `getConnectedDirection@0-25`: `HANGING ? DOWN : UP`.
    assert_eq!(lantern_connected(true), Direction::Down);
    assert_eq!(lantern_connected(false), Direction::Up);
    // `canSurvive@0-24`: the support is `connected.getOpposite()`, the face is that reversed again —
    // a hanging lantern reads the cell above's `DOWN`, a standing one the cell below's `UP`.
    assert_eq!(lantern_support(true), (Direction::Up, Direction::Down));
    assert_eq!(lantern_support(false), (Direction::Down, Direction::Up));
    // `updateShape@34-62`: the connected face is the one that can kill it. A hanging lantern dies on
    // `UP`; a standing one dies on `DOWN`, not on `UP`.
    assert_eq!(
        lantern_update_shape(true, Direction::Up, false, false),
        ShellShape::Air
    );
    assert_eq!(
        lantern_update_shape(false, Direction::Down, false, false),
        ShellShape::Air
    );
    assert_eq!(
        lantern_update_shape(false, Direction::Up, false, false),
        ShellShape::Owed { water: None }
    );
}

#[test]
fn a_lantern_takes_the_first_vertical_looking_direction_that_survives() {
    // `getStateForPlacement@37-46`: a direction off the Y axis is skipped outright, so a horizontal
    // click cannot place a lantern even when every cell would survive.
    assert_eq!(lantern_placement(&[Direction::North, Direction::East], |_| true), None);
    // `@17-120`: `HANGING = dir == UP`, and the survive test is the state's own.
    assert_eq!(lantern_placement(&[Direction::Up], |_| true), Some(true));
    assert_eq!(lantern_placement(&[Direction::Down], |_| true), Some(false));
    // A first direction that fails the survive test is passed over for the second.
    assert_eq!(
        lantern_placement(&[Direction::Down, Direction::Up], |hanging| hanging),
        Some(true)
    );
    // `aconst_null@123`: no surviving direction places nothing.
    assert_eq!(lantern_placement(&[Direction::Down], |_| false), None);
}

#[test]
fn the_statue_cycles_its_pose_and_wears_it_as_a_signal() {
    // `Pose.<clinit>@66-80` wraps through `ByIdMap.continuous(..., ZERO)`: the last pose is the first.
    assert_eq!(statue_next_pose(CopperGolemPose::Standing), CopperGolemPose::Sitting);
    assert_eq!(statue_next_pose(CopperGolemPose::Sitting), CopperGolemPose::Running);
    assert_eq!(statue_next_pose(CopperGolemPose::Running), CopperGolemPose::Star);
    assert_eq!(statue_next_pose(CopperGolemPose::Star), CopperGolemPose::Standing);
    // `getAnalogOutputSignal@0-15` is `ordinal + 1`, so no pose answers `0`.
    assert_eq!(statue_output_signal(CopperGolemPose::Standing), 1);
    assert_eq!(statue_output_signal(CopperGolemPose::Star), 4);
    // `useItemOn@0-13`: an axe is the one `PASS`; everything else turns the pose on both sides.
    assert!(!statue_use_item_on(true));
    assert!(statue_use_item_on(false));
}

#[test]
fn a_pickle_stacks_to_four_and_a_dead_one_lights_nothing() {
    // `getStateForPlacement@20-52`: `Math.min(4, PICKLES + 1)` and the old `WATERLOGGED` kept.
    assert_eq!(sea_pickle_placement(true, 1, false), PicklePlacement::Stack { pickles: 2 });
    assert_eq!(sea_pickle_placement(true, 3, false), PicklePlacement::Stack { pickles: 4 });
    // The literal `4` in the bytecode is the cap even at the maximum.
    assert_eq!(sea_pickle_placement(true, 4, false), PicklePlacement::Stack { pickles: 4 });
    // `@53-93`: a fresh pickle takes the fluid it is placed in.
    assert_eq!(sea_pickle_placement(false, 4, true), PicklePlacement::Fresh { waterlogged: true });
    assert_eq!(sea_pickle_placement(false, 4, false), PicklePlacement::Fresh { waterlogged: false });
    // `isDead@0-21` is `!WATERLOGGED`.
    assert!(sea_pickle_dead(false));
    assert!(!sea_pickle_dead(true));
    // `mayPlaceOn@0-35` is an OR: an empty top face stands a pickle on a non-sturdy floor.
    assert!(sea_pickle_can_survive(true, false));
    assert!(sea_pickle_can_survive(false, true));
    assert!(!sea_pickle_can_survive(false, false));
}

#[test]
fn hay_keeps_the_distance_and_pays_a_fifth() {
    // `fallOn@0-7`: `ldc float 0.200000002980232`.
    assert_eq!(HAY_FALL_DAMAGE_MULTIPLIER, 0.2);
}

#[test]
fn a_pot_plants_only_an_empty_pot_with_a_pottable_item() {
    // `useItemOn@0-62`: an unpottable item answers before the pot is read — even a filled pot.
    assert_eq!(pot_plant(true, false), PotPlant::TryEmptyHand);
    // `@63-73`: a filled pot consumes the click before the `setBlock`.
    assert_eq!(pot_plant(false, false), PotPlant::Consume);
    assert_eq!(pot_plant(false, true), PotPlant::Plant);
    // `useWithoutItem@0-10`: the empty pot is the one that consumes.
    assert_eq!(pot_click_without_item(true), PotEmpty::Consume);
    assert_eq!(pot_click_without_item(false), PotEmpty::Take);
}

#[test]
fn a_potted_eyeblossom_flips_only_when_the_attribute_disagrees() {
    // `randomTick@1-5`: a pot that is not randomly ticking never reads the attribute.
    assert_eq!(pot_eyeblossom_flip(false, true, false), None);
    // `@46-50`: agreement does nothing, whichever side it is.
    assert_eq!(pot_eyeblossom_flip(true, true, true), None);
    assert_eq!(pot_eyeblossom_flip(true, false, false), None);
    // `opposite@10-33`: an open bloom closes, a closed one opens.
    assert_eq!(pot_eyeblossom_flip(true, true, false), Some(false));
    assert_eq!(pot_eyeblossom_flip(true, false, true), Some(true));
}

#[test]
fn a_snow_layer_outranks_the_fluid_but_a_dark_floor_goes_to_its_base() {
    // `canStayAlive@14-44` comes first: a one-layer snow keeps a floor alive even under a full fluid.
    assert!(spreading_snowy_can_stay(true, 1, true, 15));
    // `@45-57`: a full fluid with no snow above kills the floor whatever the light.
    assert!(!spreading_snowy_can_stay(false, 0, true, 0));
    // `@58-86`: the dampening must be under `15`, so `14` stays and `15` dies.
    assert!(spreading_snowy_can_stay(false, 0, false, 14));
    assert!(!spreading_snowy_can_stay(false, 0, false, 15));
    // A two-layer snow is not the `LAYERS == 1` of `@25-43`.
    assert!(!spreading_snowy_can_stay(true, 2, false, 15));
    // `canPropagate@14-27`: water over the target refuses the spread.
    assert!(spreading_snowy_can_propagate(true, false));
    assert!(!spreading_snowy_can_propagate(true, true));
    assert!(!spreading_snowy_can_propagate(false, false));
    // `randomTick@63-76` is `>= 9`: light `9` spreads, `8` does not; a dead floor goes to its base.
    assert_eq!(spreading_snowy_tick(true, 9), SpreadingTick::Spread);
    assert_eq!(spreading_snowy_tick(true, 8), SpreadingTick::Nothing);
    assert_eq!(spreading_snowy_tick(false, 15), SpreadingTick::ToBase);
    assert_eq!(SNOWY_SPREAD_TRIES, 4);
    // `@91-122`: `(nextInt(3) - 1, nextInt(5) - 3, nextInt(3) - 1)`, in the order x, y, z.
    assert_eq!(spreading_snowy_offset([0, 4, 2]), [-1, 1, 1]);
    assert_eq!(spreading_snowy_offset([2, 0, 0]), [1, -3, -1]);
}

#[test]
fn a_mycelium_spore_is_one_tick_in_ten_and_sits_above_the_cell() {
    // `animateTick@9-18`: `nextInt(10) != 0` is no particle.
    assert_eq!(MYCELIUM_PARTICLE_GATE, 10);
    assert!(mycelium_particle(1, 0.0, 0.0, [3, 70, -5]).is_none());
    let spore = mycelium_particle(0, 0.25, 0.75, [3, 70, -5]).unwrap();
    // `@21-59`: `getX() + nextDouble`, `getY() + 1.1`, `getZ() + nextDouble`.
    assert_eq!((spore.x, spore.y, spore.z), (3.25, 71.1, -4.25));
    assert_eq!(MYCELIUM_PARTICLE_HEIGHT, 1.1);
}

#[test]
fn nylium_dies_to_the_full_light_of_the_cell_above() {
    // `canBeNylium@30-42`: `getLightDampeningInto(...) < 15`.
    assert!(nylium_can_stay(14));
    assert!(!nylium_can_stay(15));
    // `randomTick@0-20`: only the failure is replaced, and it is replaced at once.
    assert!(nylium_random_tick(false));
    assert!(!nylium_random_tick(true));
}

#[test]
fn a_hanging_moss_reads_its_ceiling_and_names_its_tip() {
    // `canStayAtPosition@17-36`: an attachable above or another moss.
    assert!(hanging_moss_can_stay(true, false));
    assert!(hanging_moss_can_stay(false, true));
    assert!(!hanging_moss_can_stay(false, false));
    // `updateShape@10-15` owes a tick of `1` when the ceiling fails, `@20-47` sets `TIP`.
    assert_eq!(
        hanging_moss_update(false, false),
        HangingMossUpdate { vote: Some(1), tip: true }
    );
    assert_eq!(
        hanging_moss_update(true, true),
        HangingMossUpdate { vote: None, tip: false }
    );
    // `tick@0-16`: the owed tick destroys the block with `drop = true`; the decline is `canStay`.
}

#[test]
fn a_segment_stacks_to_four_and_faces_the_player_when_fresh() {
    // `SegmentableBlock.getStateForPlacement@22-52`: `Math.min(4, AMOUNT + 1)`.
    assert_eq!(segment_placement(true, 1, Direction::North), SegmentPlacement::Stack { amount: 2 });
    assert_eq!(segment_placement(true, 3, Direction::North), SegmentPlacement::Stack { amount: 4 });
    assert_eq!(segment_placement(true, 4, Direction::North), SegmentPlacement::Stack { amount: 4 });
    // `@53-72`: a fresh block faces the player, `getHorizontalDirection().getOpposite()`.
    assert_eq!(
        segment_placement(false, 4, Direction::North),
        SegmentPlacement::Fresh { facing: Direction::South }
    );
    // `canBeReplaced@0-44`: a secondary use is never a stack, and the cap is the same `4`.
    assert!(!segment_replaceable(true, true, 1));
    assert!(!segment_replaceable(false, false, 1));
    assert!(segment_replaceable(false, true, 3));
    assert!(!segment_replaceable(false, true, 4));
    // `LeafLitterBlock.getShapeHeight@0-1` is `1.0`, `FlowerBedBlock@0-3` is `3.0`.
    assert_eq!(SegmentKind::LeafLitter.shape_height(), 1.0);
    assert_eq!(SegmentKind::FlowerBed.shape_height(), 3.0);
    // `LeafLitterBlock.canSurvive@0-23` is the floor's `UP` face, and nothing else.
    assert!(leaf_litter_can_survive(true));
    assert!(!leaf_litter_can_survive(false));
}

#[test]
fn a_spore_blossom_hangs_from_its_ceiling_out_of_water() {
    // `canSurvive@0-11` and `@14-21`: both gates, and water is the one that can be read alone.
    assert!(spore_blossom_can_survive(true, false));
    assert!(!spore_blossom_can_survive(true, true));
    assert!(!spore_blossom_can_survive(false, false));
    // `updateShape@0-25`: only the `UP` face turns it to air; a `DOWN` change leaves it standing.
    assert!(spore_blossom_becomes_air(Direction::Up, false));
    assert!(!spore_blossom_becomes_air(Direction::Down, false));
    assert!(!spore_blossom_becomes_air(Direction::Up, true));
}

#[test]
fn a_small_dripleaf_is_a_head_on_a_foot_or_a_foot_in_water() {
    // `canSurvive@13-20`: the head only asks that its foot is below.
    assert!(small_dripleaf_can_survive(true, true, false));
    assert!(!small_dripleaf_can_survive(true, false, true));
    // `@21-46`: the foot asks the floor.
    assert!(small_dripleaf_can_survive(false, false, true));
    assert!(!small_dripleaf_can_survive(false, false, false));
    // `mayPlaceOn@0-44`: the tag alone, or a water source here **and** a vegetation floor.
    assert!(small_dripleaf_may_place_on(true, false, false));
    assert!(small_dripleaf_may_place_on(false, true, true));
    assert!(!small_dripleaf_may_place_on(false, true, false));
    assert!(!small_dripleaf_may_place_on(false, false, true));
}

#[test]
fn a_seagrass_wants_full_water_and_a_floor_that_supports_it() {
    // `mayPlaceOn@0-27`: sturdy on `UP` **and** not `CANNOT_SUPPORT_SEAGRASS`.
    assert!(seagrass_may_place_on(true, false));
    assert!(!seagrass_may_place_on(true, true));
    assert!(!seagrass_may_place_on(false, false));
    // `getStateForPlacement@12-26`: the fluid must be water and full — a flowing cell places nothing.
    assert!(seagrass_placement(true, true));
    assert!(!seagrass_placement(true, false));
    assert!(!seagrass_placement(false, true));
    // `placeLiquid@0-1` is `false`: neither seagrass takes a fluid.
    assert!(!SEAGRASS_PLACE_LIQUID);
    // `TallSeagrassBlock.canSurvive@13-53` is the head's pair, `@54-97` the foot's water.
    assert!(tall_seagrass_can_survive(true, true, false, false));
    assert!(!tall_seagrass_can_survive(true, false, true, true));
    assert!(tall_seagrass_can_survive(false, false, true, true));
    assert!(!tall_seagrass_can_survive(false, false, true, false));
}

#[test]
fn a_powered_block_answers_fifteen_from_every_face() {
    assert_eq!(POWERED_SIGNAL, 15);
    assert!(POWERED_IS_SIGNAL_SOURCE);
}

#[test]
fn a_structure_block_turns_a_rising_signal_into_one_trigger() {
    // `neighborChanged@57-81` is the rising edge only; `@84-99` clears the flag.
    assert_eq!(structure_neighbor_changed(true, false), StructureNeighbor::Trigger);
    assert_eq!(structure_neighbor_changed(false, true), StructureNeighbor::Unpower);
    assert_eq!(structure_neighbor_changed(true, true), StructureNeighbor::Nothing);
    assert_eq!(structure_neighbor_changed(false, false), StructureNeighbor::Nothing);
    // `trigger@0-67`: the mode is the action, and `DATA` is not a world edit.
    assert_eq!(structure_trigger(StructureMode::Save), StructureTrigger::Save);
    assert_eq!(structure_trigger(StructureMode::Load), StructureTrigger::Place);
    assert_eq!(structure_trigger(StructureMode::Corner), StructureTrigger::Unload);
    assert_eq!(structure_trigger(StructureMode::Data), StructureTrigger::Nothing);
}

#[test]
fn a_vault_opens_only_for_a_key_while_it_is_active() {
    // `useItemOn@0-23`: an empty hand or a spent vault is `TRY_WITH_EMPTY_HAND`.
    assert!(vault_accepts_key(false, true));
    assert!(!vault_accepts_key(true, true));
    assert!(!vault_accepts_key(false, false));
}

#[test]
fn a_mushroom_takes_one_tick_in_twenty_five_and_stops_at_five() {
    // `randomTick@0-9`: `nextInt(25) != 0` is no growth.
    assert_eq!(MUSHROOM_GROWTH_GATE, 25);
    assert_eq!(mushroom_tick(1, 0), MushroomTick::Refused);
    // `@18-90`: the counter starts at `5`, so the fifth neighbour refuses before any draw.
    assert_eq!(mushroom_tick(0, 4), MushroomTick::Try);
    assert_eq!(mushroom_tick(0, 5), MushroomTick::Full);
    assert_eq!(mushroom_tick(0, 0), MushroomTick::Try);
    assert_eq!(MUSHROOM_SPREAD_TRIES, 4);
    // `@233-238`: `iconst_2` — clients, no neighbours.
    assert_eq!(MUSHROOM_SPREAD_FLAGS, 2);
    // `@91-129`: `(a - 1, b - c, d - 1)`; the y axis is a difference, so `(0,0)` is `0`.
    assert_eq!(mushroom_offset([0, 1, 1, 0]), [-1, 0, -1]);
    assert_eq!(mushroom_offset([2, 1, 0, 2]), [1, 1, 1]);
    assert_eq!(mushroom_offset([1, 0, 1, 1]), [0, -1, 0]);
    // `canSurvive@16-28`: the floor's tag answers before the light is read.
    assert!(mushroom_can_survive(true, 15, false));
    // `@29-41`: raw brightness must be under `13`, and the floor must render solid.
    assert!(mushroom_can_survive(false, 12, true));
    assert!(!mushroom_can_survive(false, 13, true));
    assert!(!mushroom_can_survive(false, 0, false));
}

// --- 8. The last block gaps: the two squishy floors, the two hanging signs, the ore, the multiface -

#[test]
fn a_slime_gives_its_sideways_speed_back_under_the_gate() {
    // `SlimeBlock.stepOn@13-19`: the gate is `|dy| < 0.1`, exclusive, and `@22-27` refuses a careful
    // stepper whatever the speed.
    assert_eq!(law::basis::meta::SLIME_LOW_VY_DAMP_THRESHOLD, 0.1);
    assert_eq!(slime_step_on(0.0, false), Some(0.4));
    assert_eq!(slime_step_on(0.05, false), Some(SLIME_STEP_ON_BASE + SLIME_STEP_ON_PER_SPEED * 0.05));
    assert_eq!(slime_step_on(0.0999, false), Some(0.4 + 0.2 * 0.0999));
    assert_eq!(slime_step_on(0.1, false), None);
    assert_eq!(slime_step_on(0.5, false), None);
    assert_eq!(slime_step_on(0.0, true), None);
}

#[test]
fn a_honeys_two_delta_helpers_meet_at_the_gate() {
    // `getOldDeltaY@0-9` is `y / 0.98 + 0.08`, `getNewDeltaY@0-9` is `(y - 0.08) * 0.98`, and the
    // `0.98` is the body's own drag widened from `f32` (`ldc2_w 0.9800000190734863`).
    assert_eq!(HONEY_DRAG, 0.98f32 as f64);
    assert_eq!(honey_old_delta_y(0.0), HONEY_MIN_FALL_SPEED);
    assert_eq!(honey_new_delta_y(HONEY_MIN_FALL_SPEED), 0.0);
    assert_eq!(honey_new_delta_y(-HONEY_THROTTLE), (-0.05 - 0.08) * (0.98f32 as f64));
    // The widened `f32` is not `0.98`: the throttle lands at `-0.1274000024795532`, a shade past the
    // decimal the source reads like.
    assert!((honey_new_delta_y(-HONEY_THROTTLE) + 0.1274).abs() < 1.0e-8);
    assert!(honey_new_delta_y(-HONEY_THROTTLE) < -0.1274);
}

#[test]
fn a_honey_slide_needs_the_feet_inside_and_the_speed_under_the_gate() {
    let cell_y = 64;
    let falling = -0.4;
    // `isSlidingDown@0-8`: a body on the ground never slides.
    assert!(!honey_is_sliding_down(true, 64.5, cell_y, falling, 1.0, 1.0, 0.3));
    // `@9-31`: the feet above `y + 0.9375 - 1.0E-7` are out of the block, and the grace is exact.
    assert!(honey_is_sliding_down(false, 64.9375 - 1.0e-7, cell_y, falling, 1.0, 1.0, 0.3));
    assert!(!honey_is_sliding_down(false, 64.9375, cell_y, falling, 1.0, 1.0, 0.3));
    // `@32-50`: `getOldDeltaY(dy) < -0.08` — a fall of `-0.1` reads `-0.0220` and is refused.
    assert!(!honey_is_sliding_down(false, 64.5, cell_y, -0.1, 1.0, 1.0, 0.3));
    // `@101-129`: the reach is `0.4375 + width / 2`, and **either** axis wider than it slides.
    let reach = 0.4375 + 0.3;
    assert!(honey_is_sliding_down(false, 64.5, cell_y, falling, reach, 0.0, 0.3));
    assert!(honey_is_sliding_down(false, 64.5, cell_y, falling, 0.0, reach, 0.3));
    assert!(honey_is_sliding_down(false, 64.5, cell_y, falling, 0.2, 0.9, 0.3));
    assert!(!honey_is_sliding_down(false, 64.5, cell_y, falling, 0.2, 0.2, 0.3));
}

#[test]
fn a_honey_slide_throttles_the_fast_fall_and_resets_the_slow_one() {
    // `doSlideMovement@19-66`: `getOldDeltaY(v.y) < -0.13` splits the write. A fall of `-0.4` reads
    // `-0.3282` and takes the throttle.
    let fast = honey_slide(Vec3::new(0.4, -0.4, -0.4));
    let scale = -HONEY_THROTTLE / honey_old_delta_y(-0.4);
    assert_eq!(fast.velocity.x, 0.4 * scale);
    assert_eq!(fast.velocity.z, -0.4 * scale);
    assert_eq!(fast.velocity.y, honey_new_delta_y(-HONEY_THROTTLE));
    assert!(!fast.reset_fall_distance);
    // `@69-94`: a fall of `-0.15` reads `-0.0730`, keeps the horizontal speed and resets the fall.
    let slow = honey_slide(Vec3::new(0.4, -0.15, -0.4));
    assert_eq!(slow.velocity, Vec3::new(0.4, honey_new_delta_y(-HONEY_THROTTLE), -0.4));
    assert!(slow.reset_fall_distance);
}

#[test]
fn a_honey_slide_pays_a_sound_and_an_event_on_one_draw_in_five() {
    // `maybeDoSlideEffects@12-30`: the sound on the first draw being zero; `@35-55`: the event on
    // the second, and never on the client.
    assert_eq!(HONEY_SLIDE_EFFECT_GATE, 5);
    assert_eq!(honey_slide_effects([0, 1], false), HoneySlideEffects { sound: true, event: false });
    assert_eq!(honey_slide_effects([1, 0], false), HoneySlideEffects { sound: false, event: true });
    assert_eq!(honey_slide_effects([0, 0], true), HoneySlideEffects { sound: true, event: false });
    // `doesEntityDoHoneyBlockSlideEffects@0-33`: four kinds, and nothing else throws them.
    assert!(honey_slide_effects_for(true, false, false, false));
    assert!(honey_slide_effects_for(false, true, false, false));
    assert!(honey_slide_effects_for(false, false, true, false));
    assert!(honey_slide_effects_for(false, false, false, true));
    assert!(!honey_slide_effects_for(false, false, false, false));
    // `maybeDoSlideAchievement@19-25`: the twentieth game tick, and only a server player's.
    assert!(honey_slide_advancement(20, true));
    assert!(!honey_slide_advancement(21, true));
    assert!(!honey_slide_advancement(20, false));
}

#[test]
fn a_look_names_a_direction_through_the_yaw_table() {
    // `Direction.fromYRot@0-17`: `floor(yaw / 90 + 0.5) & 3` over the 2D values `SOUTH, WEST,
    // NORTH, EAST`, so the quarter turn rounds at 45 degrees.
    assert_eq!(look_direction(0.0), Direction::South);
    assert_eq!(look_direction(90.0), Direction::West);
    assert_eq!(look_direction(180.0), Direction::North);
    assert_eq!(look_direction(-90.0), Direction::East);
    assert_eq!(look_direction(270.0), Direction::East);
    assert_eq!(look_direction(44.9), Direction::South);
    assert_eq!(look_direction(45.1), Direction::West);
}

#[test]
fn the_two_rotation_tables_disagree_on_north_as_the_jar_does() {
    // `RotationSegment.convertToSegment(Direction)`: the 2D value shifted by two, so `SOUTH 0`,
    // `WEST 4`, `NORTH 8`, `EAST 12`, and a vertical direction is `0`.
    assert_eq!(direction_segment(Direction::South), 0);
    assert_eq!(direction_segment(Direction::West), 4);
    assert_eq!(direction_segment(Direction::North), 8);
    assert_eq!(direction_segment(Direction::East), 12);
    assert_eq!(direction_segment(Direction::Up), 0);
    assert_eq!(direction_segment(Direction::Down), 0);
    // `RotationSegment.convertToDirection@0-74`: the jar's other table, `NORTH 0`, `EAST 4`,
    // `SOUTH 8`, `WEST 12` — north is `8` read one way and `0` the other — and the twelve between
    // are empty. The read normalizes its argument first (`& 15`).
    assert_eq!(segment_direction(0), Some(Direction::North));
    assert_eq!(segment_direction(4), Some(Direction::East));
    assert_eq!(segment_direction(8), Some(Direction::South));
    assert_eq!(segment_direction(12), Some(Direction::West));
    assert_eq!(segment_direction(2), None);
    assert_eq!(segment_direction(16), Some(Direction::North));
}

#[test]
fn a_ceiling_sign_hangs_where_the_ceiling_is_not_full_or_the_player_sneaks() {
    // `@51-80`: `attached = !isFaceFull(...) || isSecondaryUseActive`.
    let hanging = ceiling_hanging_sign_placement(false, false, AboveSign::Other, Direction::South, 20.0, false);
    assert!(hanging.attached);
    // `@213-220`: hanging takes the yaw turned half around — `round((20 + 180) * 16 / 360)` is `9`.
    assert_eq!(hanging.rotation, 9);
    assert!(!hanging.waterlogged);
    // A full ceiling leaves the sign standing, and `@202-207` takes the **opposite look**'s segment:
    // south's opposite is `NORTH`, which the segment table writes `8` — not the `9` above.
    let standing = ceiling_hanging_sign_placement(true, false, AboveSign::Other, Direction::South, 20.0, true);
    assert!(!standing.attached);
    assert_eq!(standing.rotation, direction_segment(Direction::North));
    assert_eq!(standing.rotation, 8);
    assert!(standing.waterlogged);
    // `@68-79`: a sneaking placer with a full ceiling still hangs it.
    assert!(ceiling_hanging_sign_placement(true, true, AboveSign::Other, Direction::South, 20.0, false).attached);
}

#[test]
fn a_sign_above_on_the_looks_own_axis_clears_the_chain() {
    // `@82-91`: a hanging sign above, not being placed into, is read, and the read can only **clear**
    // `attached` — so the ceiling here is not full (`@65-80`) and the sign hangs until it is read.
    let hanging = ceiling_hanging_sign_placement(false, false, AboveSign::Other, Direction::South, 0.0, false);
    assert!(hanging.attached);
    // `@118-132`: a wall sign above whose `FACING` shares the look's axis clears it.
    let same = AboveSign::Wall(Direction::North);
    assert!(!ceiling_hanging_sign_placement(false, false, same, Direction::South, 0.0, false).attached);
    // Across the axis the sign above leaves it hanging.
    let across = AboveSign::Wall(Direction::East);
    assert!(ceiling_hanging_sign_placement(false, false, across, Direction::South, 0.0, false).attached);
    // `@137-195`: a ceiling sign above reads its `ROTATION` through `convertToDirection`, so `4` is
    // `EAST` (across) and `0` is `NORTH` (the look's own axis).
    assert!(ceiling_hanging_sign_placement(false, false, AboveSign::Ceiling(4), Direction::South, 0.0, false).attached);
    assert!(!ceiling_hanging_sign_placement(false, false, AboveSign::Ceiling(0), Direction::South, 0.0, false).attached);
    // `@87-91`: a sneaking placer never reads the sign above at all.
    assert!(ceiling_hanging_sign_placement(false, true, AboveSign::Ceiling(0), Direction::South, 0.0, false).attached);
}

#[test]
fn a_ceiling_sign_names_its_chains_and_its_degrees() {
    assert_eq!(ceiling_hanging_sign_attachment(true), HangingSignAttachment::CeilingMiddle);
    assert_eq!(ceiling_hanging_sign_attachment(false), HangingSignAttachment::Ceiling);
    assert_eq!(wall_hanging_sign_attachment(), HangingSignAttachment::Wall);
    // `getYRotationDegrees@0-16`: `place::rotation_degrees`, whose fold is `[-180, 180)` — so the
    // segment of `180` reads back `-180` and `270` reads `-90`.
    assert_eq!(ceiling_hanging_sign_y_rotation(8), -180.0);
    assert_eq!(ceiling_hanging_sign_y_rotation(12), -90.0);
    assert_eq!(ceiling_hanging_sign_y_rotation(0), 0.0);
}

#[test]
fn a_wall_sign_hangs_on_either_of_its_two_walls() {
    // `canAttachTo@0-60`: another wall hanging sign holds on the shared axis only (`@9-47`); any
    // other neighbour must be face-sturdy `FULL` in that direction (`@48-60`).
    assert!(wall_hanging_sign_can_attach(true, true, false));
    assert!(!wall_hanging_sign_can_attach(true, false, true));
    assert!(wall_hanging_sign_can_attach(false, false, true));
    assert!(!wall_hanging_sign_can_attach(false, true, false));
    // `canPlace@0-69`: the quarter turn first, then the counter turn, each asked the other's way —
    // a south-facing sign asks `pos.relative(WEST)` along `EAST`, then `pos.relative(EAST)` along
    // `WEST`.
    let pos: BlockPos = [0, 64, 0];
    let mut asked = Vec::new();
    let placed = wall_hanging_sign_can_place(Direction::South, pos, |cell, dir| {
        asked.push((cell, dir));
        cell == [1, 64, 0]
    });
    assert!(placed);
    assert_eq!(asked, vec![([-1, 64, 0], Direction::East), ([1, 64, 0], Direction::West)]);
}

#[test]
fn a_wall_sign_takes_the_first_side_that_holds() {
    // `getStateForPlacement@57-149`: the looking directions in order, horizontal ones only, never the
    // clicked face's axis, `FACING = dir.getOpposite()`.
    let looks = [Direction::Up, Direction::South, Direction::East, Direction::West];
    assert_eq!(wall_hanging_sign_placement(looks, Axis::Z, |_| true, |_| true), Some(Direction::West));
    // `@114-126`: a side that cannot hold passes the loop on; `@156-157` answers nothing at all.
    assert_eq!(
        wall_hanging_sign_placement([Direction::East, Direction::West], Axis::Y, |_| true, |f| f == Direction::East),
        Some(Direction::East)
    );
    assert_eq!(wall_hanging_sign_placement([Direction::Up], Axis::Y, |_| true, |_| true), None);
    assert_eq!(wall_hanging_sign_placement([Direction::East], Axis::X, |_| true, |_| true), None);
}

#[test]
fn a_wall_sign_dies_on_its_quarter_turn_and_owes_the_water() {
    // `updateShape@0-21` reads the neighbour's axis against `FACING.getClockWise()`'s — for a south
    // sign that is `WEST`'s, the X axis — and `@24-40` turns the sign to air; every other face owes
    // the shell's five ticks.
    assert_eq!(Direction::South.clockwise(), Direction::West);
    assert_eq!(wall_hanging_sign_update(Direction::East, Direction::South, false, false), ShellShape::Air);
    assert_eq!(
        wall_hanging_sign_update(Direction::North, Direction::South, false, false),
        ShellShape::Owed { water: None }
    );
    assert_eq!(
        wall_hanging_sign_update(Direction::North, Direction::South, false, true),
        ShellShape::Owed { water: Some(WATER_TICK_DELAY) }
    );
    assert_eq!(
        wall_hanging_sign_update(Direction::East, Direction::South, true, true),
        ShellShape::Owed { water: Some(WATER_TICK_DELAY) }
    );
    assert_eq!(WATER_TICK_DELAY, 5);
    // `CeilingHangingSignBlock.updateShape@0-43`: only `UP` asks, and the same shell answers.
    assert_eq!(ceiling_hanging_sign_update(Direction::Up, false, false), ShellShape::Air);
    assert_eq!(
        ceiling_hanging_sign_update(Direction::Up, true, false),
        ShellShape::Owed { water: None }
    );
    assert_eq!(
        ceiling_hanging_sign_update(Direction::North, false, true),
        ShellShape::Owed { water: Some(WATER_TICK_DELAY) }
    );
}

#[test]
fn an_ore_lights_on_a_click_and_goes_out_on_a_random_tick() {
    // `interact@0-42`: only an unlit cell writes, at flags `3`; `attack@0-15`, `stepOn@0-23` and
    // `useItemOn@0-20` are that body, with the careful stepper and the whole client refused.
    assert_eq!(REDSTONE_ORE_WRITE_FLAGS, 3);
    assert_eq!(redstone_ore_interact(false), Some(true));
    assert_eq!(redstone_ore_interact(true), None);
    assert_eq!(redstone_ore_touched(false, false, false), Some(true));
    assert_eq!(redstone_ore_touched(true, false, false), None);
    assert_eq!(redstone_ore_touched(false, true, false), None);
    assert_eq!(redstone_ore_touched(false, false, true), None);
    // `isRandomlyTicking@0-13` and `randomTick@0-37`: only the lit one ticks, and the tick unlights.
    assert!(redstone_ore_randomly_ticks(true));
    assert!(!redstone_ore_randomly_ticks(false));
    assert_eq!(redstone_ore_random_tick(true), Some(false));
    assert_eq!(redstone_ore_random_tick(false), None);
    // `useItemOn@53-60`: a placeable block item passes, and a pickaxe answers success.
    assert!(redstone_ore_use_passes(true, true));
    assert!(!redstone_ore_use_passes(true, false));
    assert!(!redstone_ore_use_passes(false, true));
    // `spawnAfterBreak@16-26`: `UniformInt.of(1, 5)`, five values from the level's own random.
    assert_eq!(REDSTONE_ORE_EXPERIENCE, (1, 5));
    assert_eq!(redstone_ore_experience(0), 1);
    assert_eq!(redstone_ore_experience(4), 5);
    assert_eq!(redstone_ore_experience(5), 1);
}

#[test]
fn a_multifaces_six_faces_are_one_bit_each() {
    // `pack@0-42` / `unpack@0-57`: `1 << ordinal`, and `Direction::ALL` is that order.
    for dir in Direction::ALL {
        let one = multiface_bit(dir);
        assert!(multiface_has_face(one, dir));
        assert_eq!(multiface_remove_face(one, dir), 0);
        for other in Direction::ALL {
            if other != dir {
                assert!(!multiface_has_face(one, other));
            }
        }
    }
    assert_eq!(MULTIFACE_ALL, 0b11_1111);
    // `hasAnyFace@0-37` and `hasAnyVacantFace@0-37` as the mask: a vacant face is one the state's
    // six bits do not hold.
    assert!(!multiface_has_any_face(0));
    assert!(multiface_has_any_face(multiface_bit(Direction::Up)));
    assert!(multiface_has_any_vacant_face(0));
    assert!(!multiface_has_any_vacant_face(MULTIFACE_ALL));
    assert!(multiface_has_any_vacant_face(MULTIFACE_ALL & !multiface_bit(Direction::Down)));
}

#[test]
fn a_multiface_dies_on_its_first_broken_face() {
    // `canAttachTo@0-37`: the support face is read first and the collision face after it.
    assert!(multiface_attaches(true, false));
    assert!(multiface_attaches(false, true));
    assert!(!multiface_attaches(false, false));
    // `canSurvive@0-65`: the scan is `Direction.values()`, and one failed face ends it before the
    // faces after it are asked — `DOWN` holds here, so only `UP` is refused.
    let two = multiface_bit(Direction::Up) | multiface_bit(Direction::Down);
    let mut asked = Vec::new();
    assert!(!multiface_can_survive(two, |dir| {
        asked.push(dir);
        dir != Direction::Up
    }));
    assert_eq!(asked, vec![Direction::Down, Direction::Up]);
    assert!(multiface_can_survive(two, |_| true));
    // A state with no face is already gone, so it cannot survive.
    assert!(!multiface_can_survive(0, |_| true));
}

#[test]
fn a_multiface_placement_needs_a_free_face_and_a_holding_neighbour() {
    // `isValidStateForPlacement@0-52`: a supported face, a cell that is not already this block with
    // that face, and a neighbour that holds it.
    assert!(multiface_face_is_placeable(true, false, false, true));
    assert!(!multiface_face_is_placeable(false, false, false, true));
    assert!(!multiface_face_is_placeable(true, true, true, true));
    assert!(multiface_face_is_placeable(true, true, false, true));
    assert!(!multiface_face_is_placeable(true, true, false, false));
    // `canBeReplaced@0-26`: the same item needs a vacant face; any other click replaces the cell.
    assert!(!multiface_can_be_replaced(true, false));
    assert!(multiface_can_be_replaced(true, true));
    assert!(multiface_can_be_replaced(false, false));
    // `getStateForPlacement@14-67`: the cell's own state, a water source's waterlogged default, dry.
    assert_eq!(multiface_base(true, true), MultifaceBase::SelfState);
    assert_eq!(multiface_base(false, true), MultifaceBase::Waterlogged);
    assert_eq!(multiface_base(false, false), MultifaceBase::Dry);
}

#[test]
fn a_multiface_update_drops_one_face_or_the_whole_cell() {
    // `updateShape@0-29`: the water tick is scheduled before anything is read.
    assert_eq!(
        multiface_update(0, true, Direction::Up, true),
        MultifaceUpdate { faces: 0, air: true, water: Some(WATER_TICK_DELAY) }
    );
    // `@34-47`: no face left is air, whatever the fluid.
    assert_eq!(
        multiface_update(0, false, Direction::Up, true),
        MultifaceUpdate { faces: 0, air: true, water: None }
    );
    // `@48-81`: the one face whose neighbour stopped holding is removed and the cell stays.
    let two = multiface_bit(Direction::Up) | multiface_bit(Direction::North);
    assert_eq!(
        multiface_update(two, false, Direction::Up, false),
        MultifaceUpdate { faces: multiface_bit(Direction::North), air: false, water: None }
    );
    // A face that still holds, and a direction the state does not carry, both write nothing.
    assert_eq!(
        multiface_update(two, false, Direction::Up, true),
        MultifaceUpdate { faces: two, air: false, water: None }
    );
    assert_eq!(
        multiface_update(two, false, Direction::East, false),
        MultifaceUpdate { faces: two, air: false, water: None }
    );
}

// --- SculkShriekerBlock (`<clinit> @29-51`, `stepOn @0-55`, `tick @0-54`, `preRemoveSideEffects @0-41`) ---

/// `SculkShriekerBlock.<clinit> @29-36` and `@42-51`: `SHAPE_COLLISION` is `Block.column(16.0, 0.0, 8.0)`
/// and `TOP_Y` is its `max(Axis.Y)` — a half cell a body steps onto, not a full one it cannot.
#[test]
fn a_shrieker_is_a_half_cell() {
    let cell = [1, 2, 3];
    let shape = sculk_shrieker_box(cell);
    assert_eq!(shape, law::Aabb::new(1.0, 2.0, 3.0, 2.0, 2.5, 4.0));
    assert_eq!(SCULK_SHRIEKER_TOP_Y, 0.5);
    assert_eq!(shape.max.y - shape.min.y, SCULK_SHRIEKER_TOP_Y, "TOP_Y is the shape's own height");
    // `getCollisionShape @0-3` and `getOcclusionShape @0-3` return that constant, so the cell above the
    // half is air for a body: 2.5 is not the top of the block.
    assert!(shape.max.y < (cell[1] + 1) as f64);
}

/// `createBlockStateDefinition @0-45` and `<init> @5-58`: the three booleans start `false`; `@14-24` of
/// `getStateForPlacement` overrides exactly one of them, from the clicked cell's fluid.
#[test]
fn a_shrieker_is_placed_dry_or_under_water() {
    assert_eq!(SCULK_SHRIEKER_DEFAULT, ShriekerState { shrieking: false, waterlogged: false, can_summon: false });
    assert_eq!(shrieker_placement(false), SCULK_SHRIEKER_DEFAULT);
    assert_eq!(shrieker_placement(true), ShriekerState { shrieking: false, waterlogged: true, can_summon: false });
    // `updateShape @0-16`: the water tick is owed by the shell, and by it alone.
    assert_eq!(law::world_hooks::water_owed(true), Some(WATER_TICK_DELAY));
    assert_eq!(law::world_hooks::water_owed(false), None);
}

/// `SculkShriekerBlockEntity.tryGetPlayer @0-100`: the four sources in the jar's order — the body, then
/// the seat it drives, then a projectile's owner, then an item's.
#[test]
fn a_shriekers_player_is_found_in_four_places() {
    let none = Stepping::default();
    assert_eq!(shrieker_player_source(none), PlayerSource::None);
    assert_eq!(shrieker_player_source(Stepping { player: true, ..none }), PlayerSource::ThisBody);
    assert_eq!(shrieker_player_source(Stepping { passenger_player: true, ..none }), PlayerSource::Passenger);
    assert_eq!(
        shrieker_player_source(Stepping { projectile: true, owner_player: true, ..none }),
        PlayerSource::ProjectileOwner
    );
    assert_eq!(shrieker_player_source(Stepping { item: true, owner_player: true, ..none }), PlayerSource::ItemOwner);
    // `@38-58` reads the owner before it reads what it owns: a projectile of an owner that is not a
    // player falls through to the item branch, and a player at the top wins over everything.
    assert_eq!(shrieker_player_source(Stepping { projectile: true, item: true, ..none }), PlayerSource::None);
    assert_eq!(
        shrieker_player_source(Stepping { player: true, passenger_player: true, projectile: true, item: true, owner_player: true }),
        PlayerSource::ThisBody
    );
}

/// `stepOn @0-55`: the client answers before anything is read, and on the server the step speaks only for
/// a live block entity on a cell that is not already `SHRIEKING`.
#[test]
fn only_a_silent_shrieker_with_a_block_entity_speaks() {
    assert!(shrieker_step_on(true, PlayerSource::ThisBody, true, false));
    assert!(shrieker_step_on(true, PlayerSource::ItemOwner, true, false), "an item's owner is a player");
    assert!(!shrieker_step_on(false, PlayerSource::ThisBody, true, false), "`@1-4` is the client");
    assert!(!shrieker_step_on(true, PlayerSource::ThisBody, false, false), "`@28-31` wants a block entity");
    assert!(!shrieker_step_on(true, PlayerSource::ThisBody, true, true), "`tryShriek@10-26` refuses a shrieking cell");
    assert!(!shrieker_step_on(true, PlayerSource::None, true, false));
}

/// `tick @0-54`: a shrieking cell is written back `false` at `flags = 3` — the neighbour and the client —
/// and the block entity is then asked to respond in the same turn; a silent cell owes nothing.
#[test]
fn a_shrieking_cell_clears_itself_before_it_answers() {
    assert_eq!(shrieker_turn(true), ShriekerTurn::Cleared { flags: update_flags::ALL });
    assert_eq!(shrieker_turn(true), ShriekerTurn::Cleared { flags: 3 });
    assert_eq!(shrieker_turn(false), ShriekerTurn::Silent);
    // `shriek @11-29` writes the flag at `flags = 2`, which is the client alone: the neighbours are not
    // asked to re-derive a shrieker that just started screaming.
    assert_eq!(SCULK_SHRIEKER_WRITE_FLAGS, update_flags::CLIENTS);
    assert_eq!(SCULK_SHRIEKER_WRITE_FLAGS, 2);
    assert_eq!(SCULK_SHRIEKER_LEVEL_EVENT, 3007);
    assert_eq!(SCULK_SHRIEKER_DELAY, 90, "`shriek @40` schedules the block's own turn ninety ticks on");
}

/// `preRemoveSideEffects @0-41`: a shrieking cell answers on its way out, and only on the server — a
/// broken shrieker still summons the warden its warning earned.
#[test]
fn a_broken_shrieker_still_answers_its_warning() {
    assert!(shrieker_removal_responds(true, true));
    assert!(!shrieker_removal_responds(true, false), "`@22-27` is the server's check");
    assert!(!shrieker_removal_responds(false, true));
}

/// `SpawnUtil.trySpawnMob @22-55`: one attempt draws `dx` then `dz` inside `±5` and starts the walk `6`
/// above the shrieker, so the first cell it can stand on is `+5` and the last is `-7`, and the body it
/// leaves sits at `+6` and `-6`.
#[test]
fn the_warden_walk_starts_six_above_and_ends_six_below() {
    let origin = [0, 64, 0];
    assert_eq!(summon_walk_start(origin, 3, -4), [3, 70, -4]);
    let start = summon_walk_start(origin, 0, 0);

    let walked = std::cell::RefCell::new(Vec::new());
    assert_eq!(
        summon_cell(start, |cell| {
            walked.borrow_mut().push(cell[1]);
            false
        }),
        None
    );
    let walked = walked.into_inner();
    assert_eq!(walked.len(), 13, "`2 * WARDEN_SPAWN_RANGE_Y + 1` cells are asked");
    assert_eq!((walked[0], walked[12]), (69, 57), "the first candidate is start - 1, the last start - 13");
    assert_eq!((walked[0] - origin[1], walked[12] - origin[1]), (5, -7), "the cells are +5 down to -7");

    // The first cell `ON_TOP_OF_COLLIDER` accepts takes the body into the empty cell above it (`@73-82`).
    assert_eq!(summon_cell(start, |cell| cell[1] == 67), Some([0, 68, 0]));
    assert_eq!(summon_cell(start, |cell| cell[1] == 57), Some([0, 58, 0]), "the last cell is still reachable");
}

/// `trySummonWarden @0-9`: nothing is attempted below `WARNING_MAX`; `playWardenReplySound @16-23` reads
/// `SOUND_BY_LEVEL`, which holds `1..=4` and stops at both ends.
#[test]
fn the_warning_summons_at_four_and_answers_below_it() {
    assert_eq!(law::containers::WARNING_MAX, 4);
    assert!(!warden_summon_reached(0));
    assert!(!warden_summon_reached(3));
    assert!(warden_summon_reached(4));
    assert!(warden_summon_reached(5), "the level is clamped, so the row is a >= and not an ==");

    assert!(!warden_reply_heard(0), "level 0 has no sound and spends no draw");
    assert!(warden_reply_heard(1) && warden_reply_heard(4));
    assert!(!warden_reply_heard(5));
    assert_eq!((WARDEN_REPLY_VOLUME, WARDEN_REPLY_PITCH), (5.0, 1.0));
    assert_eq!(SHRIEK_DARKNESS_RADIUS, 40, "`tryRespond @28-39` lays darkness at 40 either way");
}


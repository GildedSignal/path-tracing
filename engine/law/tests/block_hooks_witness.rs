//! The block-hook witness: the eleven gameplay blocks ported into `block_hooks` section 5.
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
use law::BlockPos;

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
    let centre = composter_produce_pos(pos, 0.5, 0.5);
    assert_eq!(centre.x.to_bits(), 3.5f64.to_bits());
    assert_eq!(centre.y.to_bits(), 71.01f64.to_bits());
    assert_eq!(centre.z.to_bits(), (-4.5f64).to_bits());
    // A zero draw is the -0.35 corner of the spread, and the f32 product is what widens.
    let low = composter_produce_pos(pos, 0.0, 0.0);
    assert_eq!(low.x, 3.5 + f64::from((-0.5f32) * COMPOSTER_PRODUCE_SPREAD));
    assert_eq!(low.z, -4.5 + f64::from((-0.5f32) * COMPOSTER_PRODUCE_SPREAD));
    // A one draw is the +0.35 corner.
    let high = composter_produce_pos(pos, 1.0, 1.0);
    assert_eq!(high.x, 3.5 + f64::from(0.5f32 * COMPOSTER_PRODUCE_SPREAD));
    assert_eq!(high.z, -4.5 + f64::from(0.5f32 * COMPOSTER_PRODUCE_SPREAD));
    // y never moves with the draws, and the entity keeps its default pickup delay.
    assert_eq!(high.y, centre.y);
    assert_eq!(COMPOSTER_PRODUCE_Y, 1.01);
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

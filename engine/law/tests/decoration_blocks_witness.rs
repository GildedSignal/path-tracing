//! The block-class witness: the census block rows `decoration` section 2 closes.
//!
//! Every expectation is the jar's own branch, read off `server-26.2` with the rig's class reader; the
//! offsets named in each test are the bytecode the law cites. A test that only restated the law would
//! pass on a law wrong in the same direction, so each one fixes a case where the branch could be
//! taken the other way: the beacon that answers `SUCCESS` without its block entity while the jigsaw
//! answers `PASS`, the tail-first shuffle whose `j` is drawn against `i`, the mushroom turn that
//! leaves `UP` and `DOWN` where they are, the `TALL` that survives `getUpdatedState` untouched, the
//! pale carpet that turns a `LOW` side `TALL`, the ghast that spawns *instead* of climbing, the
//! `ERUPTING` sulfur that keeps its countdown, the eyeblossom's wake delay bounds, and the carve that
//! looks away from the carver.

use law::decoration::*;
use law::math::{JavaRandom, RandomSource};
use law::neighbor::{update_flags, Direction};
use law::place::PlaceContext;
use law::Vec3;

// --- The click and its menu (`MENUS`, `menu_click`) ----------------------------------------------

#[test]
fn a_menu_click_answers_where_the_jar_does() {
    use Menu::*;
    // `CartographyTableBlock.useWithoutItem@0-30`: no gate, `SUCCESS` on both sides, the menu on the
    // server alone.
    assert_eq!(menu_click(CartographyTable, false, false, false), MenuClick { pass: false, opens: true });
    assert_eq!(menu_click(CartographyTable, false, false, true), MenuClick { pass: false, opens: false });
    // `JigsawBlock.useWithoutItem@0-44`: `PASS` without the block entity or the right, and the open
    // has no side test (`@30-37` runs on both).
    assert_eq!(menu_click(Jigsaw, false, true, false), MenuClick { pass: true, opens: false });
    assert_eq!(menu_click(Jigsaw, true, false, false), MenuClick { pass: true, opens: false });
    assert_eq!(menu_click(Jigsaw, true, true, false), MenuClick { pass: false, opens: true });
    assert_eq!(menu_click(Jigsaw, true, true, true), MenuClick { pass: false, opens: true });
    // `TestBlock@0-58` and `TestInstanceBlock@0-62`: the same two gates, and the open is the
    // **client's** (`@42-52`, `@46-56`).
    for menu in [Test, TestInstance] {
        assert_eq!(menu_click(menu, false, true, true), MenuClick { pass: true, opens: false });
        assert_eq!(menu_click(menu, true, false, true), MenuClick { pass: true, opens: false });
        assert_eq!(menu_click(menu, true, true, true), MenuClick { pass: false, opens: true });
        assert_eq!(menu_click(menu, true, true, false), MenuClick { pass: false, opens: false });
    }
}

#[test]
fn a_beacon_without_its_block_entity_still_answers_success() {
    // `BeaconBlock.useWithoutItem@0-19`: the block entity gates the *open*, never the answer, so a
    // beacon with something else in the cell is `SUCCESS` with nothing opened — the branch the jigsaw
    // does not have.
    assert_eq!(menu_click(Menu::Beacon, false, false, false), MenuClick { pass: false, opens: false });
    assert_eq!(menu_click(Menu::Beacon, true, false, false), MenuClick { pass: false, opens: true });
    // Its side is the server's: the client answers before either read (`@0-4`).
    assert_eq!(menu_click(Menu::Beacon, true, true, true), MenuClick { pass: false, opens: false });
    // The table carries the two gates and the side, one row per class.
    assert_eq!(MENUS[Menu::Beacon as usize], MenuRow { block_entity: true, game_master: false, side: MenuSide::Server });
    assert_eq!(MENUS[Menu::CartographyTable as usize], MenuRow { block_entity: false, game_master: false, side: MenuSide::Server });
}

// --- JigsawBlock ---------------------------------------------------------------------------------

#[test]
fn a_jigsaw_is_placed_by_its_click_and_the_placer() {
    // `getStateForPlacement@5-29`: a horizontal click keeps `UP` as the top; a vertical one takes the
    // placer's direction turned around.
    assert_eq!(jigsaw_placement(Direction::North, Direction::East), FrontTop { front: Direction::North, top: Direction::Up });
    assert_eq!(jigsaw_placement(Direction::Up, Direction::North), FrontTop { front: Direction::Up, top: Direction::South });
    assert_eq!(jigsaw_placement(Direction::Down, Direction::East), FrontTop { front: Direction::Down, top: Direction::West });
    // Every placer direction, on a vertical click, lands on one of the four `UP_*` pairs — the
    // twelve of the thirty-six pairs `FrontAndTop` holds, a vertical front carrying a horizontal top.
    for horizontal in Direction::HORIZONTAL {
        let placed = jigsaw_placement(Direction::Up, horizontal);
        assert_eq!(placed.top, horizontal.opposite());
        assert!(placed.top.is_horizontal(), "a vertical front carries a horizontal top");
    }
    // The class's default (`<init>@16-28`).
    assert_eq!(JIGSAW_DEFAULT, FrontTop { front: Direction::North, top: Direction::Up });
}

#[test]
fn a_jigsaw_turn_moves_both_faces_and_leaves_the_vertical_alone() {
    // `Rotation.rotate(Direction)@0-66`: `CLOCKWISE_90` is `getClockWise`, `CLOCKWISE_180` the
    // opposite, `COUNTERCLOCKWISE_90` the other way; a vertical direction never moves.
    assert_eq!(turned(Direction::North, 1), Direction::East);
    assert_eq!(turned(Direction::North, 2), Direction::South);
    assert_eq!(turned(Direction::North, 3), Direction::West);
    assert_eq!(turned(Direction::North, 0), Direction::North);
    assert_eq!(turned(Direction::Up, 1), Direction::Up);
    assert_eq!(turned(Direction::Down, 3), Direction::Down);
    // Three quarter turns are one the other way, and four are none — on the axis that turns. A
    // vertical direction is fixed by all four, which is why the jar asks `getAxis` first (`@0-11`).
    for dir in Direction::HORIZONTAL {
        assert_eq!(turned(dir, 3), turned(dir, 1).opposite());
        assert_eq!(turned(dir, 4), dir);
    }
    for dir in [Direction::Up, Direction::Down] {
        assert_eq!(turned(dir, 3), dir);
        assert_eq!(turned(dir, 4), dir);
    }
    // `JigsawBlock.rotate@0-27`: the whole pair, both directions.
    let up_south = FrontTop { front: Direction::Up, top: Direction::South };
    assert_eq!(jigsaw_rotate(up_south, 1), FrontTop { front: Direction::Up, top: Direction::West });
    assert_eq!(jigsaw_rotate(JIGSAW_DEFAULT, 2), FrontTop { front: Direction::South, top: Direction::Up });
}

#[test]
fn a_jigsaw_mirror_flips_one_axis() {
    // `Mirror.mirror(Direction)@0-45`: `FRONT_BACK` turns an X direction, `LEFT_RIGHT` a Z one.
    assert_eq!(mirrored(Direction::East, Mirror::FrontBack), Direction::West);
    assert_eq!(mirrored(Direction::East, Mirror::LeftRight), Direction::East);
    assert_eq!(mirrored(Direction::North, Mirror::LeftRight), Direction::South);
    assert_eq!(mirrored(Direction::North, Mirror::FrontBack), Direction::North);
    assert_eq!(mirrored(Direction::Up, Mirror::FrontBack), Direction::Up);
    assert_eq!(mirrored(Direction::East, Mirror::None), Direction::East);
    // `JigsawBlock.mirror@0-27`.
    assert_eq!(jigsaw_mirror(JIGSAW_DEFAULT, Mirror::LeftRight), FrontTop { front: Direction::South, top: Direction::Up });
    assert_eq!(jigsaw_mirror(JIGSAW_DEFAULT, Mirror::FrontBack), JIGSAW_DEFAULT);
}

#[test]
fn two_jigsaws_join_when_their_fronts_meet() {
    // `canAttach@67-72`: the fronts meet; `@52-84`: the tops agree unless this one rolls; `@87-98`:
    // this target is the other's name.
    assert!(jigsaw_can_attach(Direction::North, Direction::Up, false, true, Direction::South, Direction::Up));
    assert!(!jigsaw_can_attach(Direction::North, Direction::Up, false, true, Direction::East, Direction::Up));
    // The same front, the other end: `South.opposite()` is `North`, so a `South` front refuses it.
    assert!(!jigsaw_can_attach(Direction::South, Direction::Up, false, true, Direction::South, Direction::Up));
    // A rollable jigsaw ignores the tops; a fixed one does not.
    assert!(jigsaw_can_attach(Direction::North, Direction::Up, true, true, Direction::South, Direction::East));
    assert!(!jigsaw_can_attach(Direction::North, Direction::Up, false, true, Direction::South, Direction::East));
    // The target test is last, and alone it still refuses.
    assert!(!jigsaw_can_attach(Direction::North, Direction::Up, true, false, Direction::South, Direction::Up));
}

// --- InfestedBlock -------------------------------------------------------------------------------

#[test]
fn an_infested_block_spawns_unless_the_rule_or_the_tool_says_no() {
    // `spawnAfterBreak@11-47`: `BLOCK_DROPS` first, then `PREVENTS_INFESTED_SPAWNS`.
    assert!(infested_spawns(true, false));
    assert!(!infested_spawns(true, true));
    assert!(!infested_spawns(false, false));
    assert!(!infested_spawns(false, true));
}

// --- HugeMushroomBlock ---------------------------------------------------------------------------

#[test]
fn a_mushroom_cap_joins_what_is_already_there() {
    // `getStateForPlacement`: every face is `!neighbour.is(this)`, in `Direction as usize`'s order.
    let neighbours = [true, false, false, true, false, false]; // Down, Up, North, South, West, East
    let faces = mushroom_faces(neighbours);
    assert_eq!(faces, [false, true, true, false, true, true]);
    // `updateShape@0-51`: a neighbour of the same block clears exactly that face.
    assert_eq!(mushroom_update(faces, Direction::Up, true), Some([false, false, true, false, true, true]));
    assert!(!mushroom_update(faces, Direction::Up, true).unwrap()[Direction::Up as usize]);
    // Anything else is the parent's answer, which this row does not own.
    assert_eq!(mushroom_update(faces, Direction::Up, false), None);
}

#[test]
fn a_mushroom_turn_moves_a_horizontal_face_and_leaves_a_vertical_one() {
    let north_only = [false, false, true, false, false, false];
    // `rotate@0-205`: `new[rotate(NORTH)] = old[NORTH]`.
    assert_eq!(mushroom_rotated(north_only, 1), [false, false, false, false, false, true]); // East
    assert_eq!(mushroom_rotated(north_only, 2), [false, false, false, true, false, false]); // South
    // A vertical face is fixed by a quarter turn.
    let down_only = [true, false, false, false, false, false];
    assert_eq!(mushroom_rotated(down_only, 1), down_only);
    // `mirror`: `LEFT_RIGHT` flips the Z pair, `FRONT_BACK` the X pair.
    assert_eq!(mushroom_mirrored(north_only, Mirror::LeftRight), [false, false, false, true, false, false]);
    assert_eq!(mushroom_mirrored(north_only, Mirror::FrontBack), north_only);
}

// --- MossyCarpetBlock ----------------------------------------------------------------------------

#[test]
fn a_mossy_carpet_stands_on_a_floor_or_its_own_base() {
    // `canSurvive@0-73`: the first branch reads the cell below, the second its `BASE` too.
    assert!(mossy_carpet_survives(true, false, false));
    assert!(!mossy_carpet_survives(true, true, true));
    assert!(mossy_carpet_survives(false, false, true));
    assert!(!mossy_carpet_survives(false, false, false));
    // `canSupportAtFace@0-15`: `UP` never holds a side.
    assert!(!mossy_carpet_supports(Direction::Up, true));
    assert!(mossy_carpet_supports(Direction::North, true));
    assert!(mossy_carpet_supports(Direction::Down, true));
    assert!(!mossy_carpet_supports(Direction::North, false));
}

#[test]
fn a_mossy_side_is_low_under_a_support_and_gone_over_a_hole() {
    // `getUpdatedState@59-94`: a face that cannot hold anything is `NONE`; a face that can is `LOW`
    // when `force_low` or `BASE` says so (`@69-88`).
    let supports = [true, false, true, false];
    assert_eq!(
        mossy_carpet_updated(false, true, [WallSide::None; 4], supports, None, None),
        [WallSide::Low, WallSide::None, WallSide::Low, WallSide::None]
    );
    assert_eq!(
        mossy_carpet_updated(false, false, [WallSide::None; 4], supports, None, None),
        [WallSide::None; 4]
    );
    // `BASE` fills like `force_low` does.
    assert_eq!(
        mossy_carpet_updated(true, false, [WallSide::None; 4], supports, None, None),
        [WallSide::Low, WallSide::None, WallSide::Low, WallSide::None]
    );
    // A `TALL` is never re-derived: only a `LOW` face is rewritten (`@96-229`).
    assert_eq!(
        mossy_carpet_updated(false, false, [WallSide::Tall, WallSide::None, WallSide::None, WallSide::None], supports, None, None),
        [WallSide::Tall, WallSide::None, WallSide::None, WallSide::None]
    );
    // `@167-227`: a non-base carpet whose pale neighbour below has that side empty loses it.
    assert_eq!(
        mossy_carpet_updated(false, true, [WallSide::None; 4], [true; 4], None, Some([WallSide::None; 4])),
        [WallSide::None; 4]
    );
    assert_eq!(
        mossy_carpet_updated(false, true, [WallSide::None; 4], [true; 4], None, Some([WallSide::Low; 4])),
        [WallSide::Low; 4]
    );
    // A base never asks the cell below (`@167-177` skips it).
    assert_eq!(
        mossy_carpet_updated(true, true, [WallSide::None; 4], [true; 4], None, Some([WallSide::None; 4])),
        [WallSide::Low; 4]
    );
}

#[test]
fn a_tall_side_is_the_pale_carpet_above() {
    // `@104-165`: a `LOW` face under a pale carpet's occupied side that is not itself a base is
    // `TALL`; the base of the carpet above stops it.
    let above = Some(Carpet { base: false, sides: [WallSide::Tall, WallSide::None, WallSide::None, WallSide::None] });
    assert_eq!(
        mossy_carpet_updated(false, true, [WallSide::None; 4], [true, false, false, false], above, None),
        [WallSide::Tall, WallSide::None, WallSide::None, WallSide::None]
    );
    let base_above = Some(Carpet { base: true, sides: [WallSide::Tall, WallSide::None, WallSide::None, WallSide::None] });
    assert_eq!(
        mossy_carpet_updated(false, true, [WallSide::None; 4], [true, false, false, false], base_above, None),
        [WallSide::Low, WallSide::None, WallSide::None, WallSide::None]
    );
}

#[test]
fn a_mossy_topper_keeps_a_side_only_on_a_true_draw() {
    let below = [WallSide::Low; 4];
    // `createTopperWithSideChance@87-98` then `@100-172`: each occupied side survives a `true` draw.
    assert_eq!(
        mossy_carpet_topper(None, true, below, [true; 4], None, [true, false, true, false]),
        Some([WallSide::Low, WallSide::None, WallSide::Low, WallSide::None])
    );
    // `@177-201`: no face at all is air.
    assert_eq!(mossy_carpet_topper(None, true, below, [true; 4], None, [false; 4]), None);
    // `@24-45`: a pale carpet above with `BASE` set refuses the write...
    assert_eq!(
        mossy_carpet_topper(Some(Carpet { base: true, sides: [WallSide::None; 4] }), true, below, [true; 4], None, [true; 4]),
        None
    );
    // ...an unreplaceable cell refuses it (`@46-58`)...
    assert_eq!(mossy_carpet_topper(None, false, below, [true; 4], None, [true; 4]), None);
    // ...and a topper that comes out as the state already there writes nothing (`@185-195`).
    assert_eq!(
        mossy_carpet_topper(
            Some(Carpet { base: false, sides: [WallSide::Low; 4] }),
            true,
            below,
            [true; 4],
            None,
            [true; 4]
        ),
        None
    );
    // A pale carpet two cells up turns the topper's side `TALL` too.
    let above_above = Some(Carpet { base: false, sides: [WallSide::Tall, WallSide::None, WallSide::None, WallSide::None] });
    assert_eq!(
        mossy_carpet_topper(None, true, below, [true; 4], above_above, [true; 4]),
        Some([WallSide::Tall, WallSide::Low, WallSide::Low, WallSide::Low])
    );
}

#[test]
fn a_mossy_carpet_with_no_face_becomes_air() {
    // `updateShape@0-44`: no survival, or no face, is air; anything else is the write.
    assert_eq!(mossy_carpet_update_shape(false, [WallSide::Low; 4]), None);
    assert_eq!(mossy_carpet_update_shape(true, [WallSide::None; 4]), None);
    assert_eq!(mossy_carpet_update_shape(true, [WallSide::None, WallSide::Low, WallSide::None, WallSide::None]), Some([WallSide::None, WallSide::Low, WallSide::None, WallSide::None]));
    assert!(mossy_has_faces([WallSide::None, WallSide::None, WallSide::None, WallSide::Tall]));
    assert!(!mossy_has_faces([WallSide::None; 4]));
}

// --- The dry vegetation and the bonemeal spread --------------------------------------------------

#[test]
fn the_dry_vegetation_asks_for_its_own_floor() {
    // `DryVegetationBlock.SHAPE` and `TallDryGrassBlock.SHAPE` (`<clinit>@11-21`).
    assert_eq!(DRY_VEGETATION_COLUMN, (12.0, 0.0, 13.0));
    assert_eq!(TALL_DRY_GRASS_COLUMN, (14.0, 0.0, 16.0));
    // `mayPlaceOn@0-7`: one tag, named once.
    assert_eq!(DRY_VEGETATION_FLOOR, "#supports_dry_vegetation");
}

/// A random that records the bounds it is asked for and hands back scripted picks.
struct Draws {
    bounds: Vec<i32>,
    picks: Vec<i32>,
    done: usize,
}

impl Draws {
    fn new(picks: &[i32]) -> Self {
        Self { bounds: Vec::new(), picks: picks.to_vec(), done: 0 }
    }
}

impl RandomSource for Draws {
    fn next_int(&mut self, bound: i32) -> i32 {
        self.bounds.push(bound);
        let pick = self.picks[self.done];
        self.done += 1;
        pick
    }
    fn next_float(&mut self) -> f32 { 0.0 }
    fn next_double(&mut self) -> f64 { 0.0 }
}

#[test]
fn a_spread_draws_three_times_from_the_tail() {
    // `Util.shuffle@0-56`: `i` walks down from the size to two and each step draws `nextInt(i)`. The
    // plane has four faces, so the bounds are `4, 3, 2` and never `4, 4, 4`.
    let mut all_first = Draws::new(&[0, 0, 0]);
    assert_eq!(
        shuffled_horizontal(&mut all_first),
        [Direction::East, Direction::South, Direction::West, Direction::North]
    );
    assert_eq!(all_first.bounds, [4, 3, 2]);
    // `j == i - 1` every time is no swap at all: a head-first walk would move something here.
    assert_eq!(shuffled_horizontal(&mut Draws::new(&[3, 2, 1])), Direction::HORIZONTAL);
    // A mixed script, worked through by hand: `[N,E,S,W]` swap 3 with 1, then 2 with 2, then 1 with 0.
    assert_eq!(
        shuffled_horizontal(&mut Draws::new(&[1, 2, 0])),
        [Direction::West, Direction::North, Direction::South, Direction::East]
    );
    // The java distribution agrees that the shuffle is a permutation.
    let mut r = JavaRandom::new(7);
    let order = shuffled_horizontal(&mut r);
    for dir in Direction::HORIZONTAL {
        assert!(order.contains(&dir));
    }
}

#[test]
fn a_spread_takes_the_first_empty_cell_that_holds() {
    // `getSpreadableNeighbourPos@0-71`: the first of the list that is empty (`@38-46`) **and** where
    // the state survives (`@49-56`) — a cell that is only one of the two is passed over.
    let order = Direction::HORIZONTAL;
    assert_eq!(spread_neighbour(order, [false, true, false, true], [true, true, false, true]), Some(Direction::East));
    assert_eq!(spread_neighbour(order, [true; 4], [false, false, false, true]), Some(Direction::West));
    // The unshuffled answer is the plane's order, not the first cell that holds: index 0 is empty
    // but does not hold, and the walk must not stop there.
    assert_eq!(spread_neighbour(order, [true, false, false, false], [false, true, false, false]), None);
    assert_eq!(spread_neighbour(order, [false; 4], [true; 4]), None);
}

#[test]
fn the_two_meal_rows_name_their_states() {
    // `TallDryGrassBlock.performBonemeal@0-20` spreads `SHORT_DRY_GRASS`; `FireflyBushBlock@0-17`
    // spreads itself.
    assert_eq!(TALL_DRY_GRASS_SPREAD, "short_dry_grass");
    assert_eq!(FIREFLY_BUSH_SPREAD, "firefly_bush");
    // The short grass's half of the pair is `growth`'s row, and it writes the other way
    // (`SHORT_DRY_GRASS_MEAL` is `Own::Block("tall_dry_grass")`); the two rows together are the
    // tall grass's cycle.
    assert_eq!(law::growth::SHORT_DRY_GRASS_MEAL.own, law::growth::Own::Block("tall_dry_grass"));
}

// --- DriedGhastBlock -----------------------------------------------------------------------------

#[test]
fn a_dried_ghast_dries_one_level_a_tick_and_spawns_on_the_third() {
    // `tick@0-74` and `tickWaterlogged@0-71`, with `MAX_HYDRATION_LEVEL = 3`.
    assert_eq!(DRIED_GHAST_MAX_HYDRATION, 3);
    assert_eq!(DRIED_GHAST_TICK_DELAY, 5000);
    assert_eq!(dried_ghast_tick(true, 0), GhastTick::Wet(1));
    assert_eq!(dried_ghast_tick(true, 2), GhastTick::Wet(3));
    // The third level spawns *instead* of climbing: the branch `@2-5` decides before the write.
    assert_eq!(dried_ghast_tick(true, 3), GhastTick::Spawn);
    assert_eq!(dried_ghast_tick(false, 2), GhastTick::Dry(1));
    assert_eq!(dried_ghast_tick(false, 0), GhastTick::Nothing);
    // `randomTick@13-50`: a wet ghast books even at level zero; a dry one only with a level, and
    // never twice.
    assert!(dried_ghast_books(true, 0, false));
    assert!(dried_ghast_books(false, 1, false));
    assert!(!dried_ghast_books(false, 0, false));
    assert!(!dried_ghast_books(true, 3, true));
    // `placeLiquid@0-98`: a dry ghast takes water and nothing else.
    assert!(dried_ghast_place_liquid(false, true));
    assert!(!dried_ghast_place_liquid(true, true));
    assert!(!dried_ghast_place_liquid(false, false));
}

// --- PotentSulfurBlock ---------------------------------------------------------------------------

#[test]
fn a_sulfur_block_reads_the_water_above_and_the_tags_below() {
    use SulfurState::*;
    let dry = SulfurRead { water_source_above: false, below_continuous: true, below_periodic: true, source_if_fluid: true };
    // `@10-32`: no water source above is `DRY`, and no countdown is touched.
    assert_eq!(sulfur_valid(Erupting, dry), SulfurUpdate { state: Dry, reset_countdown: false });
    // `@33-74`: a continuous floor over a source.
    let continuous = SulfurRead { water_source_above: true, below_continuous: true, below_periodic: false, source_if_fluid: true };
    assert_eq!(sulfur_valid(Wet, continuous), SulfurUpdate { state: Continuous, reset_countdown: false });
    // `@76-187`: a periodic floor keeps `ERUPTING`, turns the rest `DORMANT`, and resets the countdown
    // only for the states that were neither erupting nor dormant.
    let periodic = SulfurRead { water_source_above: true, below_continuous: false, below_periodic: true, source_if_fluid: true };
    assert_eq!(sulfur_valid(Erupting, periodic), SulfurUpdate { state: Erupting, reset_countdown: false });
    assert_eq!(sulfur_valid(Dormant, periodic), SulfurUpdate { state: Dormant, reset_countdown: false });
    assert_eq!(sulfur_valid(Wet, periodic), SulfurUpdate { state: Dormant, reset_countdown: true });
    assert_eq!(sulfur_valid(Continuous, periodic), SulfurUpdate { state: Dormant, reset_countdown: true });
    // `@188-201`: no tag below, or a tag over something that is not a source, is `WET`.
    let none = SulfurRead { water_source_above: true, below_continuous: false, below_periodic: false, source_if_fluid: true };
    assert_eq!(sulfur_valid(Dry, none), SulfurUpdate { state: Wet, reset_countdown: false });
    let not_source = SulfurRead { water_source_above: true, below_continuous: true, below_periodic: true, source_if_fluid: false };
    assert_eq!(sulfur_valid(Erupting, not_source), SulfurUpdate { state: Wet, reset_countdown: false });
    // `isSourceIfFluid@0-24`.
    assert!(sulfur_source_if_fluid(true, false));
    assert!(sulfur_source_if_fluid(false, true));
    assert!(!sulfur_source_if_fluid(false, false));
}

#[test]
fn a_geyser_starts_only_on_its_two_live_states() {
    // `onPlace@12-90`: `ERUPTING` or `CONTINUOUS` fires block event `(0, 0)`; the rest does nothing.
    assert!(sulfur_starts(SulfurState::Erupting));
    assert!(sulfur_starts(SulfurState::Continuous));
    assert!(!sulfur_starts(SulfurState::Dry));
    assert!(!sulfur_starts(SulfurState::Dormant));
    assert!(!sulfur_starts(SulfurState::Wet));
    // `ALLOWED_WATER_BLOCKS_ABOVE = 4`.
    assert_eq!(POTENT_SULFUR_WATER_ABOVE, 4);
}

// --- BaseCoralWallFanBlock and CoralWallFanBlock -------------------------------------------------

#[test]
fn a_coral_wall_fan_hangs_on_the_first_horizontal_that_holds() {
    // `getStateForPlacement@17-98`: the vertical looking directions are skipped, the chosen facing is
    // the looking direction turned around, and the first that survives wins.
    let nearest = [Direction::Up, Direction::North, Direction::Down, Direction::East];
    assert_eq!(coral_wall_fan_facing(&nearest, |facing| facing == Direction::West), Some(Direction::West));
    // A vertical-only list places nothing (`null` at `@97`).
    assert_eq!(coral_wall_fan_facing(&[Direction::Up, Direction::Down], |_| true), None);
    // The first survivor wins, not the last.
    assert_eq!(coral_wall_fan_facing(&nearest, |_| true), Some(Direction::South));
    // `updateShape@0-67`: the fan pops when the face it hangs on changes and it no longer survives.
    assert!(coral_wall_fan_pops(Direction::North, Direction::South, false));
    assert!(!coral_wall_fan_pops(Direction::North, Direction::South, true));
    assert!(!coral_wall_fan_pops(Direction::North, Direction::North, false));
    // `CoralWallFanBlock.tick@0-55`: a dead fan is written at flag 2, the water scanned first.
    assert!(coral_wall_fan_dies(false));
    assert!(!coral_wall_fan_dies(true));
    assert_eq!(CORAL_WALL_FAN_DEATH_FLAGS, update_flags::CLIENTS);
}

// --- EyeblossomBlock -----------------------------------------------------------------------------

#[test]
fn an_eyeblossom_flips_when_the_attribute_disagrees() {
    // `tryChangingState@0-24`: the attribute's `TriState` falls back on the type's own `open`.
    assert!(eyeblossom_open(None, true));
    assert!(!eyeblossom_open(None, false));
    assert!(!eyeblossom_open(Some(false), true));
    assert!(eyeblossom_open(Some(true), false));
    // `@26-39`: an agreeing blossom writes nothing.
    assert!(eyeblossom_turns(true, false));
    assert!(!eyeblossom_turns(true, true));
    // `@82-112`: the walk's box and the wake delay's bounds, `(int)(d * 5) .. (int)(d * 10)`.
    assert_eq!(EYEBLOSSOM_WALK, (3, 2, 3));
    assert_eq!(eyeblossom_wake_bounds(0.0), (0, 0));
    assert_eq!(eyeblossom_wake_bounds(1.0), (5, 10));
    assert_eq!(eyeblossom_wake_bounds(2.5), (12, 25));
}

// --- PumpkinBlock --------------------------------------------------------------------------------

#[test]
fn shears_on_a_pumpkin_carve_the_face_away_from_the_carver() {
    // `useItemOn@0-45`: shears on a server level, or the parent's click.
    assert!(pumpkin_carve_gate(true, true));
    assert!(!pumpkin_carve_gate(true, false));
    assert!(!pumpkin_carve_gate(false, true));
    // `@46-77`: a horizontal hit keeps its direction; a vertical one looks away from the placer.
    assert_eq!(pumpkin_carve_facing(Direction::North, Direction::East), Direction::North);
    assert_eq!(pumpkin_carve_facing(Direction::Up, Direction::North), Direction::South);
    assert_eq!(pumpkin_carve_facing(Direction::Down, Direction::East), Direction::West);
    // `@108-145`: flags 11 — neighbours and clients, no drop suppression.
    assert_eq!(PUMPKIN_CARVE_FLAGS, 11);
    assert_eq!(PUMPKIN_CARVE_FLAGS, update_flags::ALL | update_flags::IMMEDIATE);
}

// --- LilyPadBlock, ConduitBlock, LightBlock ------------------------------------------------------

#[test]
fn a_lily_pad_needs_its_floor_and_a_dry_cell_above() {
    // `mayPlaceOn@0-58`: the fluid below is tagged, or the block is; either way the fluid above must
    // be empty.
    assert!(lily_pad_may_place_on(true, false, true));
    assert!(lily_pad_may_place_on(false, true, true));
    assert!(!lily_pad_may_place_on(true, true, false));
    assert!(!lily_pad_may_place_on(false, false, true));
    // `SHAPE` (`<clinit>@11-21`).
    assert_eq!(LILY_PAD_COLUMN, (14.0, 0.0, 1.5));
}

#[test]
fn a_conduit_needs_a_full_source_and_a_light_block_emits_its_level() {
    // `ConduitBlock.getStateForPlacement@20-36`: water **and** full, so a flowing water never fills it.
    assert!(conduit_waterlogged(true, true));
    assert!(!conduit_waterlogged(true, false));
    assert!(!conduit_waterlogged(false, true));
    assert_eq!(CONDUIT_CUBE, 6.0);
    // `LightBlock.MAX_LEVEL = 15` and its `LIGHT_EMISSION` is the property itself.
    assert_eq!(LIGHT_MAX_LEVEL, 15);
    for level in 0..=15u8 {
        assert_eq!(light_emission(level), level as i32);
    }
}

// --- GlazedTerracottaBlock -----------------------------------------------------------------------

#[test]
fn a_glazed_terracotta_faces_the_placer() {
    // `getStateForPlacement@0-20`: `getHorizontalDirection().getOpposite()`, which is the expression
    // `place::workstation_facing` carries — the two rows are one.
    fn look(face: Option<Direction>) -> PlaceContext {
        PlaceContext {
            clicked_pos: [0, 64, 0],
            clicked_face: Direction::Up,
            click_location: Vec3::new(0.5, 65.0, 0.5),
            replace_clicked: false,
            is_inside: false,
            is_sneaking: false,
            player_look_direction: face,
            player_pitch_yaw: (0.0, 180.0),
            held_block_id: law::interact::BlockId::of("stone"),
            is_client_side: false,
        }
    }
    for horizontal in Direction::HORIZONTAL {
        assert_eq!(glazed_terracotta_facing(horizontal), law::place::workstation_facing(&look(Some(horizontal))));
        assert_eq!(glazed_terracotta_facing(horizontal), horizontal.opposite());
    }
    // A click with no player reads `NORTH` as the look (`PlaceContext.horizontal_direction`), so the
    // facing is `SOUTH` on both paths.
    assert_eq!(glazed_terracotta_facing(Direction::North), law::place::workstation_facing(&look(None)));
}

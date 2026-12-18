//! Decorations: a body that never moves on its own, and a block whose whole law is where it points,
//! what it stacks, or who it lets in — one file, because both answer what a cell looks like and what
//! a click on it does.
//!
//! The bodies are the item frame and the armour stand: placed against a face, a fixed box for their
//! whole life, and answered by a verb the bot has — the frame is rotated a step at a time and read by
//! a comparator, the stand is dressed and undressed. What the port lacked was their numbers.
//!
//! - `ItemFrame`: `DEPTH` `0.0625f` on the facing axis and `0.75f` on the other two
//!   (`createBoundingBox @160-230`), `NUM_ROTATIONS` `8` (`setRotation @0-42`), the comparator's
//!   `rotation % 8 + 1` and `0` when nothing is framed (`getAnalogOutput @0-21`), and the
//!   `survives` predicate (`@0-78`: `fixed`, no collision at the pop box, a solid or diode support
//!   behind, and `canCoexist`).
//! - `ArmorStand`: `EntityTypes.ARMOR_STAND` `sized(0.5f, 1.975f)` with `eyeHeight(1.7775f)`, the
//!   small body as `dimensions.scale(0.5f)` (`static {} @98-116`), the marker as `fixed(0,0)`, and
//!   `ArmorStandItem.useOn @163-186`'s aim snapped to eight steps:
//!   `floor((wrapDegrees(yaw - 180) + 22.5) / 45) * 45`.
//!
//! The stand's poses are rendering and stay out: no pose changes its box, and this law only says
//! where a body is. Ported from `META-INF/versions/26.2/server-26.2.jar` with the rig's `javap`.
//!
//! The block classes are section 2: the census rows that had no law at all (the two coral wall
//! fans, the dry vegetation, the dried ghast, the potent sulfur, the mossy carpet, the mushroom
//! cap, the jigsaw, the two test blocks, the cartography table), and the rows another module only
//! half answered (the beacon's menu, the infested pillar's silverfish, the pumpkin's carve, the
//! lily pad's floor, the conduit's full source, the light block's `LEVEL`, the eyeblossom's flip).
//! A row that is another module's is named, never copied: `place::workstation_facing` is the glazed
//! terracotta's `FACING`, `place::pillar_axis` the infested pillar's, `block_hooks`' section 6.2 the
//! coral fans' water scan, and `growth`'s `SHORT_DRY_GRASS_MEAL` the short grass's half of the tall
//! grass's meal.

use crate::math::RandomSource;
use crate::neighbor::{update_flags, Direction};
use crate::{math, Aabb, Axis, Vec3};

// ---------------------------------------------------------------- item frames

/// `ItemFrame.DEPTH`.
pub const FRAME_DEPTH: f32 = 0.0625;
/// `ItemFrame.WIDTH` and `ItemFrame.HEIGHT`.
pub const FRAME_SIDE: f32 = 0.75;
/// `ItemFrame.NUM_ROTATIONS`.
pub const FRAME_ROTATIONS: i32 = 8;
/// `HangingEntity`: the frame hangs one step along its own facing from the cell's centre.
pub const FRAME_BACKING: f64 = -0.46875;

/// `Vec3.relative(Direction, double)` (`Vec3 @0-12`): one step of `d` along a face's normal.
#[inline]
pub fn relative(pos: Vec3, facing: Direction, d: f64) -> Vec3 { pos.plus(facing.vector(d)) }

/// `AABB.ofSize(Vec3, double, double, double)`: the box of each size around a centre, in the jar's
/// own operation order (`c - s / 2`, `c + s / 2` per axis).
#[inline]
pub fn of_size(centre: Vec3, sx: f64, sy: f64, sz: f64) -> Aabb {
    let (x, y, z, hx, hy, hz) = (centre.x, centre.y, centre.z, sx / 2.0, sy / 2.0, sz / 2.0);
    Aabb::ordered(x - hx, y - hy, z - hz, x + hx, y + hy, z + hz)
}

/// `ItemFrame.createBoundingBox @0-115`: `AABB.ofSize(centre.relative(dir, -0.46875), sx, sy, sz)`
/// with `0.0625` on the facing axis and `0.75` on the other two; the `1.0` sizes are the pop box a
/// glow frame asks for, which is the same rule at `1.0f`.
pub fn frame_box(centre: Vec3, facing: Direction, side: f32) -> Aabb {
    let sizes = Vec3::new(side as f64, side as f64, side as f64).with(facing.axis(), FRAME_DEPTH as f64);
    of_size(relative(centre, facing, FRAME_BACKING), sizes.x, sizes.y, sizes.z)
}

/// `ItemFrame.setRotation @0-16`: the step is held modulo eight, in either direction.
#[inline]
pub const fn frame_rotation(step: i32) -> i32 { step.rem_euclid(FRAME_ROTATIONS) }

/// `ItemFrame.getAnalogOutput @0-21`: nothing framed reads `0`; a framed item reads the step plus
/// one, so the eight steps are the comparator's `1..=8`.
#[inline]
pub const fn frame_signal(item_empty: bool, step: i32) -> i32 { if item_empty { 0 } else { frame_rotation(step) + 1 } }

/// `ItemFrame.survives @0-78`: a fixed frame always survives; otherwise the pop box must be free,
/// the cell behind must be solid (or, for a horizontal frame, a diode), and the frame must be able
/// to coexist with what else stands on that cell.
#[inline]
pub fn frame_survives(fixed: bool, pop_box_free: bool, support_solid: bool, support_diode: bool, horizontal: bool, can_coexist: bool) -> bool {
    fixed || (pop_box_free && (support_solid || (horizontal && support_diode)) && can_coexist)
}

// ---------------------------------------------------------------- armour stands

/// `EntityTypes.ARMOR_STAND`: `sized(0.5f, 1.975f)`, `eyeHeight(1.7775f)`.
pub const STAND_WIDTH: f32 = 0.5;
pub const STAND_HEIGHT: f32 = 1.975;
pub const STAND_EYE_HEIGHT: f32 = 1.7775;
/// `ArmorStand.BABY_DIMENSIONS`: the whole box × `0.5f` with `eyeHeight(0.9875f)`.
pub const STAND_SMALL_SCALE: f32 = 0.5;
pub const STAND_SMALL_EYE_HEIGHT: f32 = 0.9875;
/// `ArmorStandItem.useOn @167-186`: the aim is turned by 180 first, then rounded to `45`.
pub const STAND_AIM_TURN: f32 = 180.0;
pub const STAND_AIM_STEP: f32 = 45.0;
pub const STAND_AIM_HALF_STEP: f32 = 22.5;
/// `ArmorStand.getDefaultDimensions @0-25`: the three bodies its flags pick, read by `marker` first,
/// then `small` — a marker wins, and `ArmorStand.CLIENT_FLAG_MARKER` is `fixed(0, 0)`, no box at all.
const STAND_BOXES: [(f32, f32, f32); 3] = [
    (STAND_WIDTH, STAND_HEIGHT, STAND_EYE_HEIGHT),
    (STAND_WIDTH * STAND_SMALL_SCALE, STAND_HEIGHT * STAND_SMALL_SCALE, STAND_SMALL_EYE_HEIGHT),
    (0.0, 0.0, 0.0),
];

/// The box a stand keeps, from the three flags `ArmorStand.getDefaultDimensions @0-25` reads.
pub fn stand_size(marker: bool, small: bool) -> (f32, f32, f32) { STAND_BOXES[if marker { 2 } else { small as usize }] }

/// `ArmorStandItem.useOn @163-186`: `floor((Mth.wrapDegrees(yaw - 180.0f) + 22.5f) / 45.0f) * 45.0f`,
/// all in `f32`. The placement is the aim's, not the player's: a stand cannot stand at 7 degrees.
#[inline]
pub fn stand_yaw(yaw: f32) -> f32 {
    math::floor_f32((math::wrap_degrees(yaw - STAND_AIM_TURN) + STAND_AIM_HALF_STEP) / STAND_AIM_STEP) as f32
        * STAND_AIM_STEP
}

/// `ArmorStandItem.useOn @77-105`: the item is only spent when the box at the clicked cell's bottom
/// centre is free of collisions and holds no entity. Returned as the answer, not a verdict.
#[inline]
pub const fn stand_placement_gate(no_collision: bool, no_entities: bool) -> bool { no_collision && no_entities }

/// The box a stand occupies: `EntityDimensions.makeBoundingBox` at the cell's bottom centre.
#[inline]
pub fn stand_box(pos: Vec3, marker: bool, small: bool) -> Aabb { let (w, h, _) = stand_size(marker, small); Aabb::from_bottom(pos, w, h) }

// =================================================================================================
// 2. The block classes (Mojang 26.2): one row per census row the law still owed. A table where the
// jar has a table, a gate where it has a gate, and the bytecode range each one was read from.
// =================================================================================================

// ---- 2.1 A bare click and the menu it opens: CartographyTable, Beacon, Jigsaw, Test, TestInstance

/// The five menus a decorative block offers with no state of its own: `CartographyTableBlock`
/// (`lambda$getMenuProvider$0@0-14` builds a `CartographyTableMenu`; `<clinit>@11-19` its title
/// `container.cartography_table`), `BeaconBlock` (`useWithoutItem@29-36` opens its own block entity),
/// `JigsawBlock` (`useWithoutItem@30-37`), `TestBlock` (`useWithoutItem@42-52`) and
/// `TestInstanceBlock` (`useWithoutItem@41-56`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu { CartographyTable, Beacon, Jigsaw, Test, TestInstance }

/// The side a menu opens on — `containers::Side`, the same three values a place's ticker answers with.
/// The cartography table and the beacon open on the **server** (`@0-4` refuses the client and answers
/// `SUCCESS` anyway); the jigsaw on both (`@30` has no side test); the two test blocks on the
/// **client** (`TestBlock@42-45`, `TestInstance@46-49`).
pub use crate::containers::Side as MenuSide;

/// One menu's gates: whether a block entity of its kind must stand there, whether the clicker must
/// hold the game-master right (`Player.canUseGameMasterBlocks`), and the side the open happens on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuRow { pub block_entity: bool, pub game_master: bool, pub side: MenuSide }

/// The five rows, in `Menu`'s order.
pub const MENUS: [MenuRow; 5] = [
    MenuRow { block_entity: false, game_master: false, side: MenuSide::Server }, // `CartographyTableBlock@0-30`: no block entity read
    MenuRow { block_entity: true, game_master: false, side: MenuSide::Server }, // `BeaconBlock@0-48`: its own block entity, no right
    MenuRow { block_entity: true, game_master: true, side: MenuSide::Both }, // `JigsawBlock@0-44`: a `JigsawBlockEntity` and the right
    MenuRow { block_entity: true, game_master: true, side: MenuSide::Client }, // `TestBlock@0-58`: a `TestBlockEntity`, the right
    MenuRow { block_entity: true, game_master: true, side: MenuSide::Client }, // `TestInstanceBlock@0-62`
];

/// What the click answers, and whether it opened the menu on this side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuClick { pub pass: bool, pub opens: bool }

/// The click, in the jar's order: the block entity's kind first (`JigsawBlock@7-12`,
/// `TestBlock@2-12`), then the game-master right (`@22-27`), then the side (`BeaconBlock@0-4`).
///
/// Only the game-master rows refuse with `PASS`: a beacon whose block entity is not its own answers
/// `SUCCESS` with nothing opened (`@14-19-45`), and the cartography table has no gate at all. The
/// side is `Side::runs`, the same question a container's own ticker asks of the same three values.
pub fn menu_click(menu: Menu, block_entity: bool, may_use_game_master: bool, is_client: bool) -> MenuClick {
    let row = MENUS[menu as usize];
    let allowed = (!row.block_entity || block_entity) && (!row.game_master || may_use_game_master);
    MenuClick { pass: row.game_master && !allowed, opens: allowed && row.side.runs(is_client) }
}

// ---- 2.2 JigsawBlock: the ORIENTATION table and the joint that reads it -------------------------

/// `FrontAndTop`: the twelve pairs `BlockStateProperties.ORIENTATION` holds, in the jar's order —
/// `DOWN_EAST, DOWN_NORTH, DOWN_SOUTH, DOWN_WEST, UP_EAST, UP_NORTH, UP_SOUTH, UP_WEST, WEST_UP,
/// EAST_UP, NORTH_UP, SOUTH_UP` (`FrontAndTop.$values@0-...`). A vertical `front` carries a
/// horizontal `top`; a horizontal `front` carries `UP`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrontTop { pub front: Direction, pub top: Direction }

/// `JigsawBlock`'s default state (`<init>@16-28`): `FrontAndTop.NORTH_UP`.
pub const JIGSAW_DEFAULT: FrontTop = FrontTop { front: Direction::North, top: Direction::Up };

/// `JigsawBlock.getStateForPlacement@0-48`: the front is the clicked face, and the top is the
/// placer's horizontal direction turned around when the click is vertical, `UP` otherwise
/// (`@5-29`).
pub fn jigsaw_placement(clicked: Direction, horizontal: Direction) -> FrontTop {
    FrontTop { front: clicked, top: if clicked.is_horizontal() { Direction::Up } else { horizontal.opposite() } }
}

/// `Rotation.rotate(Direction)@0-66`: `getAxis() == Y` returns the direction first (`@0-11`); the
/// quarter turns are then `getClockWise` once per turn — `CLOCKWISE_180` is `getOpposite` and
/// `COUNTERCLOCKWISE_90` the third — and `NONE` is the identity.
pub const fn turned(dir: Direction, rotation: u8) -> Direction {
    let (mut turned, mut left) = (dir, rotation % 4);
    while left > 0 && dir.is_horizontal() { turned = turned.clockwise(); left -= 1; }
    turned
}

/// `Mirror`, whose three values are the jar's `NONE`, `LEFT_RIGHT` and `FRONT_BACK`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mirror { None, LeftRight, FrontBack }

/// `Mirror.mirror(Direction)@0-45`: `FRONT_BACK` turns an `X` direction around, `LEFT_RIGHT` a `Z`
/// one, and `NONE` nothing.
pub const fn mirrored(dir: Direction, mirror: Mirror) -> Direction {
    let flips = matches!((mirror, dir.axis()), (Mirror::FrontBack, Axis::X) | (Mirror::LeftRight, Axis::Z));
    if flips { dir.opposite() } else { dir }
}

/// `JigsawBlock.rotate@0-27` and `mirror@0-27`: one permutation of the whole `ORIENTATION`, both
/// directions moved by the same turn or the same reflection.
pub const fn jigsaw_rotate(orientation: FrontTop, rotation: u8) -> FrontTop {
    FrontTop { front: turned(orientation.front, rotation), top: turned(orientation.top, rotation) }
}

pub const fn jigsaw_mirror(orientation: FrontTop, mirror: Mirror) -> FrontTop {
    FrontTop { front: mirrored(orientation.front, mirror), top: mirrored(orientation.top, mirror) }
}

/// `JigsawBlock.canAttach@46-106`: the two fronts meet (`front == other.front.opposite()`, `@67-72`),
/// the tops agree unless this jigsaw is `ROLLABLE` (`@52-84`), and this jigsaw's `target` is the
/// other's `name` (`@87-98`). The target is passed as the comparison, not the two strings.
pub const fn jigsaw_can_attach(
    front: Direction, top: Direction, rollable: bool, target_is_name: bool, other_front: Direction, other_top: Direction,
) -> bool {
    front as u8 == other_front.opposite() as u8 && (rollable || top as u8 == other_top as u8) && target_is_name
}

// ---- 2.3 InfestedRotatedPillarBlock: a pillar whose break calls a silverfish --------------------

/// `InfestedRotatedPillarBlock` adds nothing to its two parents: `AXIS` defaults to `Y`
/// (`<init>@6-23`), the placement is the clicked face's axis (`getStateForPlacement@0-20`, which is
/// `place::pillar_axis`), and `rotate@0-5` is `RotatedPillarBlock.rotatePillar`. The law it carries
/// is `InfestedBlock`'s break, below.
///
/// `InfestedBlock.spawnAfterBreak@0-47`: the parent's break first (`@8`), then a silverfish when the
/// level keeps block drops (`GameRules.BLOCK_DROPS`, `@11-27`) and the tool holds no
/// `EnchantmentTags.PREVENTS_INFESTED_SPAWNS` (`@30-38`) — silk touch, in today's jars.
pub const fn infested_spawns(block_drops: bool, tool_prevents: bool) -> bool {
    block_drops && !tool_prevents
}

// ---- 2.4 HugeMushroomBlock: six face flags that join what is already there ----------------------

/// The six `PipeBlock` face flags a huge mushroom carries, indexed by `Direction as usize` —
/// `Direction::ALL`'s order, Down, Up, North, South, West, East (`PROPERTY_BY_DIRECTION`,
/// `<clinit>@47-74`).
pub type MushroomFaces = [bool; 6];

/// `HugeMushroomBlock.getStateForPlacement@0-218`: every face is `!neighbour.is(this)` — a cap beside
/// its own kind joins it.
pub fn mushroom_faces(neighbour_is_self: [bool; 6]) -> MushroomFaces { neighbour_is_self.map(|joined| !joined) }

/// `HugeMushroomBlock.updateShape@0-51`: a neighbour that is this block clears that one face and
/// answers the new state; anything else is the parent's answer, which this law does not own. `None`
/// is "the parent's".
pub fn mushroom_update(faces: MushroomFaces, dir: Direction, neighbour_is_self: bool) -> Option<MushroomFaces> {
    neighbour_is_self.then(|| { let mut next = faces; next[dir as usize] = false; next })
}

/// `HugeMushroomBlock.rotate@0-205` and `mirror@0-205`: `new[moved(d)] = old[d]` for all six — the
/// jar writes each face's value to the property of the moved direction, in the order
/// `NORTH, SOUTH, EAST, WEST, UP, DOWN`. One remap, its two moves being `turned` and `mirrored`.
fn mushroom_moved(faces: MushroomFaces, move_face: impl Fn(Direction) -> Direction) -> MushroomFaces {
    let mut next = [false; 6];
    for (i, face) in faces.iter().enumerate() { next[move_face(Direction::from_3d_data(i as u8)) as usize] = *face; }
    next
}

pub fn mushroom_rotated(faces: MushroomFaces, rotation: u8) -> MushroomFaces { mushroom_moved(faces, |dir| turned(dir, rotation)) }

pub fn mushroom_mirrored(faces: MushroomFaces, mirror: Mirror) -> MushroomFaces { mushroom_moved(faces, |dir| mirrored(dir, mirror)) }

// ---- 2.5 MossyCarpetBlock: a base, four sides, and the pale topper above ------------------------

/// `WallSide`: `NONE`, `LOW`, `TALL`, the three a mossy carpet's side can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallSide { None, Low, Tall }

/// A pale moss carpet read from another cell: its `BASE` flag and its four sides, in
/// `Direction::HORIZONTAL`'s order (`NORTH, EAST, SOUTH, WEST`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carpet { pub base: bool, pub sides: [WallSide; 4] }

/// `MossyCarpetBlock.hasFaces@0-68`: any side that is not `NONE`.
pub fn mossy_has_faces(sides: [WallSide; 4]) -> bool { sides.iter().any(|side| *side != WallSide::None) }

/// `MossyCarpetBlock.canSurvive@0-73`: a base stands on a cell that is not air; anything else stands
/// on its own kind's base — one cell of a carpet that is itself a side.
pub const fn mossy_carpet_survives(base: bool, below_air: bool, below_is_own_base: bool) -> bool {
    if base { !below_air } else { below_is_own_base }
}

/// `MossyCarpetBlock.canSupportAtFace@0-15`: `UP` never holds a side, and anything else is
/// `MultifaceBlock.canAttachTo`, which the world answers (`growth`'s vine row asks the same one).
pub const fn mossy_carpet_supports(dir: Direction, multiface_can_attach: bool) -> bool {
    !matches!(dir, Direction::Up) && multiface_can_attach
}

/// `MossyCarpetBlock.getUpdatedState@0-245`, one horizontal at a time: a face that cannot hold
/// anything is `NONE` (`@59-94`); a face that can is `LOW` while `force_low` or the state's own
/// `BASE` says so and keeps its old side otherwise (`@6-21`, `@69-88`); a `LOW` face under a pale
/// carpet's occupied side is `TALL` (`@104-165`); and anything but a base whose pale neighbour below
/// has that side empty is `NONE` again (`@167-227`).
pub fn mossy_carpet_updated(
    base: bool, force_low: bool, sides: [WallSide; 4], supports: [bool; 4], above: Option<Carpet>, below: Option<[WallSide; 4]>,
) -> [WallSide; 4] {
    let mut out = [WallSide::None; 4];
    for (i, at) in out.iter_mut().enumerate() {
        let mut side = if !supports[i] { WallSide::None } else if force_low || base { WallSide::Low } else { sides[i] };
        // The two later reads are the ones the state was already `LOW` for: a `TALL` the pale carpet
        // above makes is still put through the base's own below read (`@167-227`), so `low` is taken
        // before the `TALL` is written.
        let low = side == WallSide::Low;
        if low && above.is_some_and(|carpet| !carpet.base && carpet.sides[i] != WallSide::None) { side = WallSide::Tall; }
        if low && !base && below.is_some_and(|under| under[i] == WallSide::None) { side = WallSide::None; }
        *at = side;
    }
    out
}

/// `MossyCarpetBlock.updateShape@0-44`: a carpet that cannot survive, or whose updated state has no
/// face at all, becomes air; otherwise the update is the write.
pub fn mossy_carpet_update_shape(survives: bool, updated: [WallSide; 4]) -> Option<[WallSide; 4]> {
    (survives && mossy_has_faces(updated)).then_some(updated)
}

/// `MossyCarpetBlock.createTopperWithSideChance@0-201`, the cell above: it takes a pale carpet
/// unless it already holds one with `BASE` set (`@24-45`), or holds something that cannot be
/// replaced (`@46-58`); the topper's sides are `getUpdatedState(base = false, force_low = true)`'s
/// (`@87-98`), each occupied side kept only on a `true` draw (`@100-172`); nothing is written when
/// no side survives or the result is the state already there (`@177-201`). `supports` is read at
/// the cell above, `below` is **this** carpet's sides (the topper's own `below` read), and
/// `above_above` is the pale carpet two cells up, if any.
pub fn mossy_carpet_topper(
    above: Option<Carpet>, above_replaceable: bool, below: [WallSide; 4], supports: [bool; 4], above_above: Option<Carpet>, keep: [bool; 4],
) -> Option<[WallSide; 4]> {
    if above.is_some_and(|carpet| carpet.base) || (above.is_none() && !above_replaceable) { return None; }
    let mut sides = mossy_carpet_updated(false, true, [WallSide::None; 4], supports, above_above, Some(below));
    for (side, keep) in sides.iter_mut().zip(keep) { *side = if keep { *side } else { WallSide::None }; }
    (mossy_has_faces(sides) && !above.is_some_and(|carpet| carpet.sides == sides)).then_some(sides)
}

// ---- 2.6 The dry vegetation: DryVegetation, TallDryGrass, FireflyBush ---------------------------

/// `DryVegetationBlock.SHAPE` (`<clinit>@11-21`) is `Block.column(12.0, 0.0, 13.0)` and
/// `TallDryGrassBlock.SHAPE` (`<clinit>@11-21`) `Block.column(14.0, 0.0, 16.0)`: a `12/16` (resp.
/// `14/16`) wide column from the cell's floor to `13/16` (resp. the full cell).
pub const DRY_VEGETATION_COLUMN: (f64, f64, f64) = (12.0, 0.0, 13.0);
pub const TALL_DRY_GRASS_COLUMN: (f64, f64, f64) = (14.0, 0.0, 16.0);

/// `DryVegetationBlock.mayPlaceOn@0-7`: the cell below is in `BlockTags.SUPPORTS_DRY_VEGETATION`.
/// `FireflyBushBlock` extends `VegetationBlock` instead and inherits its tag question; the tall
/// grass extends this class and keeps this one row.
pub const DRY_VEGETATION_FLOOR: &str = "#supports_dry_vegetation";

/// `Util.shuffle@0-56`, which `Direction.Plane.HORIZONTAL.shuffledCopy` calls: from the tail, `i`
/// from four down to two, `j = nextInt(i)` and a swap of `i - 1` with `j` — three draws, and the
/// order `NORTH, EAST, SOUTH, WEST` (`Direction$Plane.<clinit>@13-34`) is the one shuffled.
pub fn shuffled_horizontal(r: &mut impl RandomSource) -> [Direction; 4] {
    let mut order = Direction::HORIZONTAL;
    for i in (2..=4).rev() { order.swap(i - 1, r.next_int(i as i32) as usize); }
    order
}

/// `BonemealableBlock.getSpreadableNeighbourPos@0-71`: the first direction, in the order given,
/// whose cell is empty (`@38-46`) and where the spread state survives (`@49-56`). `empty` and
/// `survives` are read in `order`'s own order, so the caller hands them per position.
///
/// `hasSpreadableNeighbourPos@0-20` asks the same list **unshuffled** (`stream().toList()`), which is
/// `Direction::HORIZONTAL` itself; `findSpreadableNeighbourPos@0-16` asks it after the shuffle.
pub fn spread_neighbour(order: [Direction; 4], empty: [bool; 4], survives: [bool; 4]) -> Option<Direction> {
    (0..4).find(|i| empty[*i] && survives[*i]).map(|i| order[i])
}

/// `TallDryGrassBlock.isValidBonemealTarget@0-11` and `performBonemeal@0-20`: the spread state is
/// `SHORT_DRY_GRASS.defaultBlockState()`, and the write is that state at the found cell, flags `3`.
/// `FireflyBushBlock.isValidBonemealTarget@0-6` and `performBonemeal@0-17` are the same row with the
/// bush itself; both answer `isBonemealSuccess` with `true` (`TallDryGrass@0-1`, `FireflyBush@0-1`).
pub const TALL_DRY_GRASS_SPREAD: &str = "short_dry_grass";
pub const FIREFLY_BUSH_SPREAD: &str = "firefly_bush";

// ---- 2.7 DriedGhastBlock: water in, levels up, a ghastling out ----------------------------------

/// `DriedGhastBlock.MAX_HYDRATION_LEVEL = 3` and `HYDRATION_TICK_DELAY = 5000`.
pub const DRIED_GHAST_MAX_HYDRATION: u8 = 3;
pub const DRIED_GHAST_TICK_DELAY: u32 = 5000;

/// One tick's answer, `DriedGhastBlock.tick@0-74` and `tickWaterlogged@0-71`: dry, one level down;
/// wet, one level up; the third wet level spawns instead of climbing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GhastTick { Nothing, Dry(u8), Wet(u8), Spawn }

pub const fn dried_ghast_tick(waterlogged: bool, hydration: u8) -> GhastTick {
    match (waterlogged, hydration) {
        (true, DRIED_GHAST_MAX_HYDRATION..) => GhastTick::Spawn,
        (true, level) => GhastTick::Wet(level + 1),
        (false, 1..) => GhastTick::Dry(hydration - 1),
        (false, _) => GhastTick::Nothing,
    }
}

/// `DriedGhastBlock.randomTick@0-53`: a ghast that is waterlogged **or** holds a level books its tick
/// once — `LevelTicks.hasScheduledTick(pos, this)` is the guard (`@32-41`) and `5000` the delay.
pub const fn dried_ghast_books(waterlogged: bool, hydration: u8, has_tick: bool) -> bool {
    (waterlogged || hydration > 0) && !has_tick
}

/// `DriedGhastBlock.placeLiquid@0-98`: a waterlogged ghast or a fluid that is not water answers
/// `false`; otherwise the state takes water at flags `3`, the fluid's own tick is booked and the
/// placement sound plays.
pub const fn dried_ghast_place_liquid(waterlogged: bool, is_water: bool) -> bool {
    !waterlogged && is_water
}

/// `DriedGhastBlock.getStateForPlacement@0-54`: `WATERLOGGED` is `fluid.is(Fluids.WATER)` — a
/// flowing water counts — and `FACING` is the placer's horizontal direction turned around, which is
/// `place::workstation_facing`'s expression. The spawn (`spawnGhastling@0-106`) removes the block
/// without a drop, places a `HAPPY_GHAST` at the cell's bottom centre as `setBaby(true)` and turns
/// it by `Direction.getYRot(FACING)` on both head and body.

// ---- 2.8 PotentSulfurBlock: one table from three reads ------------------------------------------

/// `PotentSulfurState`: `DRY`, `CONTINUOUS`, `ERUPTING`, `DORMANT`, `WET` — five states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SulfurState { Dry, Continuous, Erupting, Dormant, Wet }

/// `PotentSulfurBlock.ALLOWED_WATER_BLOCKS_ABOVE = 4` — the geyser's column, which the block entity
/// spends.
pub const POTENT_SULFUR_WATER_ABOVE: i32 = 4;

/// `PotentSulfurBlock.isSourceIfFluid@0-24`: the state's own fluid is empty or a source.
pub const fn sulfur_source_if_fluid(fluid_empty: bool, fluid_source: bool) -> bool { fluid_empty || fluid_source }

/// What `validBlockState` reads: the water above, the two tags below, and the state's own fluid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SulfurRead {
    pub water_source_above: bool, pub below_continuous: bool, pub below_periodic: bool, pub source_if_fluid: bool,
}

/// The new state, and whether the block entity's countdown is reset (`@125-156`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SulfurUpdate { pub state: SulfurState, pub reset_countdown: bool }

/// `PotentSulfurBlock.validBlockState@0-201`, in the jar's order: no water source above is `DRY`
/// (`@10-32`); a `CAUSES_CONTINUOUS_GEYSER_ERUPTIONS` floor over a source is `CONTINUOUS`
/// (`@33-74`); a `CAUSES_PERIODIC_GEYSER_ERUPTIONS` floor over a source keeps `ERUPTING` and turns
/// anything else `DORMANT`, resetting the countdown only when it was neither (`@76-187`); and
/// everything else is `WET` (`@188-201`).
pub fn sulfur_valid(state: SulfurState, read: SulfurRead) -> SulfurUpdate {
    use SulfurState::*;
    let held = matches!(state, Erupting | Dormant);
    let geyser = read.source_if_fluid;
    if !read.water_source_above {
        SulfurUpdate { state: Dry, reset_countdown: false }
    } else if read.below_continuous && geyser {
        SulfurUpdate { state: Continuous, reset_countdown: false }
    } else if read.below_periodic && geyser {
        SulfurUpdate { state: if state == Erupting { state } else { Dormant }, reset_countdown: !held }
    } else {
        SulfurUpdate { state: Wet, reset_countdown: false }
    }
}

/// `PotentSulfurBlock.onPlace@12-90`: a state that is already `ERUPTING` or `CONTINUOUS` fires block
/// event `(0, 0)`, plays the geyser's start sound and raises `BLOCK_ACTIVATE`; a dead one does
/// nothing.
pub const fn sulfur_starts(state: SulfurState) -> bool { matches!(state, SulfurState::Erupting | SulfurState::Continuous) }

// ---- 2.9 The coral wall fans: BaseCoralWallFanBlock and CoralWallFanBlock ------------------------

// `BaseCoralWallFanBlock.canSurvive@0-43` is `place`'s `Support::SturdyOn`: the cell behind the
// state's own `FACING` is sturdy on the face that points back at the fan.

/// `BaseCoralWallFanBlock.getStateForPlacement@17-98`: walk `getNearestLookingDirections` in its own
/// order, skip the vertical ones (`@51-60`), and take the first whose `FACING` (the direction turned
/// around) survives. `None` is the jar's `null`: nothing is placed.
pub fn coral_wall_fan_facing(nearest: &[Direction], survives: impl Fn(Direction) -> bool) -> Option<Direction> {
    nearest.iter().filter(|dir| dir.is_horizontal()).map(|dir| dir.opposite()).find(|facing| survives(*facing))
}

/// `BaseCoralWallFanBlock.updateShape@0-67`: the fan pops when the face it hangs on changes and it no
/// longer survives; a waterlogged fan books the water's own tick on every shape change (`@13-33`,
/// the shell `block_hooks`' section 7.1 carries).
pub const fn coral_wall_fan_pops(changed: Direction, facing: Direction, survives: bool) -> bool {
    (changed.opposite() as u8) == (facing as u8) && !survives
}

/// `CoralWallFanBlock.tick@0-55`: a fan whose `scanForWater` finds nothing is written as its dead
/// block's default state with `WATERLOGGED` false and `FACING` kept, at flag `2` (`CLIENTS`).
/// `block_hooks`' section 6.2 carries `scanForWater` and `tryScheduleDieTick`; this row is the swap.
pub const CORAL_WALL_FAN_DEATH_FLAGS: i32 = update_flags::CLIENTS;

/// The predicate of that row: a fan that sees no water is the one that dies.
pub const fn coral_wall_fan_dies(scan_for_water: bool) -> bool {
    !scan_for_water
}

// ---- 2.10 EyeblossomBlock: the night flip and the box that follows it ---------------------------

/// `EyeblossomBlock.EYEBLOSSOM_XZ_RANGE = 3` and `EYEBLOSSOM_Y_RANGE = 2`: the box a transform walks,
/// `pos.offset(-3, -2, -3)` to `pos.offset(3, 2, 3)` (`tryChangingState@82-99`).
pub const EYEBLOSSOM_WALK: (i32, i32, i32) = (3, 2, 3);

/// `EyeblossomBlock.tryChangingState@0-24`: `EnvironmentAttributes.EYEBLOSSOM_OPEN` is a `TriState`,
/// and `toBoolean(type.open)` is the answer when the attribute says nothing.
pub const fn eyeblossom_open(attribute: Option<bool>, fallback: bool) -> bool {
    match attribute { Some(open) => open, None => fallback }
}

/// `EyeblossomBlock.tryChangingState@26-39`: nothing happens while the blossom already agrees with
/// the attribute; the transform otherwise writes the other type (`Type.transform`) at flags `3`.
pub const fn eyeblossom_turns(open: bool, type_open: bool) -> bool {
    open != type_open
}

/// `EyeblossomBlock.lambda$tryChangingState$0@14-56`: every cell of the walk that holds the block
/// just transformed books a tick at `nextIntBetweenInclusive((int)(d * 5), (int)(d * 10))`, `d` the
/// distance from the transform — far blossoms wake later, and the box is the whole neighbourhood.
pub fn eyeblossom_wake_bounds(distance: f64) -> (i32, i32) { ((distance * 5.0) as i32, (distance * 10.0) as i32) }

// ---- 2.11 PumpkinBlock: shears carve, and the seeds fall before the pumpkin is gone --------------

/// `PumpkinBlock.useItemOn@0-45`: shears only (`@1-7`); anything else is the parent's click, and a
/// level that is not a `ServerLevel` answers `SUCCESS` with nothing written and no sound.
pub const fn pumpkin_carve_gate(shears: bool, is_server: bool) -> bool { shears && is_server }

/// `PumpkinBlock.useItemOn@46-77`: `hit.getDirection()`, or the placer's direction turned around when
/// the hit is vertical — the carved face looks away from the carver.
pub const fn pumpkin_carve_facing(hit: Direction, player: Direction) -> Direction { if hit.is_horizontal() { hit } else { player.opposite() } }

/// `PumpkinBlock.useItemOn@108-145`: the write is `CARVED_PUMPKIN` with that `FACING` at flags `11`,
/// and the `CARVE_PUMPKIN` loot table runs **first** (`@79-107`) — the seeds fall from a pumpkin that
/// is still there when they do. The shears then lose one durability (`@149-158`).
pub const PUMPKIN_CARVE_FLAGS: i32 = 11;

// ---- 2.12 LilyPadBlock, ConduitBlock, LightBlock, GlazedTerracottaBlock --------------------------

/// `LilyPadBlock.mayPlaceOn@0-58`: the cell's own fluid is in `FluidTags.SUPPORTS_LILY_PAD`, or the
/// state is in `BlockTags.SUPPORTS_LILY_PAD`, **and** the fluid above is empty (`@42-50`) — a pad
/// floats on water and suffocates under it. `LilyPadBlock.SHAPE` (`<clinit>@11-21`) is
/// `Block.column(14.0, 0.0, 1.5)`. Its `entityInside@13-43` is `block_hooks`' `Hook::LilyPad` row
/// (a boat on the server destroys the pad, dropping it), named here rather than copied.
pub const fn lily_pad_may_place_on(fluid_supports: bool, block_supports: bool, above_fluid_empty: bool) -> bool {
    (fluid_supports || block_supports) && above_fluid_empty
}
pub const LILY_PAD_COLUMN: (f64, f64, f64) = (14.0, 0.0, 1.5);

/// `ConduitBlock.getStateForPlacement@0-50`: `WATERLOGGED` is a **full** water
/// (`FluidState.is(FluidTags.WATER) && isFull()`, `@20-36`) — a flowing water never fills a conduit.
/// `ConduitBlock.SHAPE` (`<clinit>@17-23`) is `Block.cube(6.0)`.
pub const fn conduit_waterlogged(is_water: bool, is_full: bool) -> bool {
    is_water && is_full
}
pub const CONDUIT_CUBE: f64 = 6.0;

/// `LightBlock.MAX_LEVEL = 15`, and its `LIGHT_EMISSION` function (`lambda$static$0`) is the `LEVEL`
/// property itself: a light block emits exactly what it is set to. The click that cycles it is
/// `place::light_level_cycle`; this row is the emission the light channel reads.
pub const LIGHT_MAX_LEVEL: i32 = 15;

pub const fn light_emission(level: u8) -> i32 { level as i32 }

/// `GlazedTerracottaBlock.getStateForPlacement@0-20`: `getHorizontalDirection().getOpposite()` and
/// nothing else — `HorizontalDirectionalBlock`'s `FACING`, the same expression as
/// `place::workstation_facing`, which names the loom, the stonecutter and the grindstone but not this
/// class. Carried here so the row is not left unplaced; the witness pins the two agree.
pub const fn glazed_terracotta_facing(horizontal: Direction) -> Direction { horizontal.opposite() }

/// A hanging fence-bound body row (`LeashFenceKnotEntity`): bounding box dimensions, Y anchor
/// offset above the fence corner, and dropped item.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HangingBody {
    pub width: f64,
    pub height: f64,
    pub offset_y: f64,
    pub drop: &'static str,
}

impl HangingBody {
    #[inline]
    pub fn anchor(self, pos: crate::BlockPos) -> Vec3 {
        Vec3::new(pos[0] as f64 + 0.5, pos[1] as f64 + self.offset_y, pos[2] as f64 + 0.5)
    }

    #[inline]
    pub fn aabb(self, pos: crate::BlockPos) -> Aabb {
        let a = self.anchor(pos);
        let hw = self.width / 2.0;
        Aabb::new(a.x - hw, a.y, a.z - hw, a.x + hw, a.y + self.height, a.z + hw)
    }
}

pub const LEASH_KNOT: HangingBody = HangingBody {
    width: 0.375,
    height: 0.5,
    offset_y: 0.375,
    drop: "minecraft:lead",
};

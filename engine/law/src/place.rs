//! Block placement state laws (26.2): slabs, stairs, trapdoors, doors, beds, torches, ladders,
//! scaffolding.
//!
//! Block identity is passed as opaque `BlockId` / table properties; no block name
//! branches appear in code.
//!
//! One recurrence, one field generator, and four rules that are four.
//!
//! Every rule here is a `cell` row — the table's state, its shape and its survive rule — except
//! `scaffolding_state`, which is the field generator: a bounded integer relaxing over the cell
//! graph to a fixed point, the same recurrence as redstone wire's strength with the sign and the
//! cap changed.
//!
//! The recurrence is `click -> state`: a click reads three facets off itself and the cell it
//! lands in — the half it enters through ([`PlaceContext::click_half`]), the direction it looks
//! ([`PlaceContext::horizontal_direction`]), and whether that cell holds water (the `waterlogged`
//! of every family that has the property) — and each family maps those facets into its own state.
//! What is shared is the facets, not the choice: `slab` and `stairs` take the same half from the
//! same click, `stairs`/`trapdoor`/`door` differ in which direction they take (look, clicked
//! face, look) and trapdoor's second branch takes a different half from the same click, so its
//! half is not [`PlaceContext::click_half`] (the `one_click` test pins both statements).
//!
//! `scaffolding_state` is not a click rule at all: it is the field generator — a bounded integer
//! relaxing over the cell graph (`distance`, capped at [`SCAFFOLDING_MAX_DISTANCE`], plus
//! `bottom`), which the block tick re-runs to its fixed point. It takes no `PlaceContext`.
//!
//! A placement is two steps. The click rules above are the first: what the family reads off the
//! click and the cell. `Block.updateFromNeighbourShapes` is the second: the six neighbours in
//! `UPDATE_SHAPE_ORDER`, each answered by the family's own `updateShape`, which is where a shape
//! says what it owes the world — a sign's support, a fence's four sides, a rod's turned tip. What
//! one such answer asks of one neighbour is a [`Support`]: which cell is read, and which of three
//! predicates answers. The angle a sign or a skull is placed at is one recurrence too
//! ([`rotation_segment`]), and the container shells are the two numbers a composter keeps.

use crate::basis::cell::{StateId, WorldMut};
use crate::cell_state::CellState;
use crate::interact::{nearest_looking_directions, AttachFace, BedPart, BlockId, Direction, DoorHalf};
use crate::neighbor::UPDATE_SHAPE_ORDER;
use crate::{Axis, BlockPos, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct PlaceContext {
    pub clicked_pos: BlockPos,
    pub clicked_face: Direction,
    pub click_location: Vec3,
    pub replace_clicked: bool,
    pub is_inside: bool,
    pub is_sneaking: bool,
    pub player_look_direction: Option<Direction>,
    pub player_pitch_yaw: (f32, f32),
    pub held_block_id: BlockId,
    pub is_client_side: bool,
}

impl PlaceContext {
    /// `UseOnContext.getHorizontalDirection` (`@0-20`): null player -> `NORTH`.
    pub fn horizontal_direction(&self) -> Direction {
        self.player_look_direction.unwrap_or(Direction::North)
    }

    /// The half the click enters through: the `DOWN` face enters the top half, `UP` the bottom,
    /// and a face in between takes the half the ray crossed. This is the placement recurrence's
    /// one shared facet rule — `SlabBlock.getStateForPlacement` and `StairBlock.getStateForPlacement`
    /// both read it, and no other family does.
    fn click_half(&self) -> Half {
        let top = self.clicked_face == Direction::Down
            || (self.clicked_face != Direction::Up && self.click_y_offset() > 0.5);
        if top { Half::Top } else { Half::Bottom }
    }

    fn click_y_offset(&self) -> f64 {
        self.click_location.y - self.clicked_pos[1] as f64
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlabType {
    Top,
    Bottom,
    Double,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlabState {
    pub block_id: BlockId,
    pub slab_type: SlabType,
    pub waterlogged: bool,
}

/// `SlabBlock.getStateForPlacement` (`@0-156`): merges to `DOUBLE` with `waterlogged = false`
/// forced when the clicked cell already matches `held_block_id`.
pub fn slab_get_state_for_placement(
    ctx: &PlaceContext,
    existing_block_id: BlockId,
    cell_is_water: bool,
) -> SlabState {
    if existing_block_id == ctx.held_block_id {
        return SlabState {
            block_id: ctx.held_block_id,
            slab_type: SlabType::Double,
            waterlogged: false,
        };
    }
    SlabState {
        block_id: ctx.held_block_id,
        slab_type: if ctx.click_half() == Half::Top { SlabType::Top } else { SlabType::Bottom },
        waterlogged: cell_is_water,
    }
}

/// `SlabBlock.canBeReplaced` (`@0-150`).
pub fn slab_can_be_replaced(state: SlabState, ctx: &PlaceContext) -> bool {
    if state.slab_type == SlabType::Double || ctx.held_block_id != state.block_id {
        return false;
    }
    if !ctx.replace_clicked {
        return true;
    }
    let flag = ctx.click_y_offset() > 0.5;
    match state.slab_type {
        SlabType::Bottom => ctx.clicked_face == Direction::Up || (flag && ctx.clicked_face.is_horizontal()),
        SlabType::Top => ctx.clicked_face == Direction::Down || (!flag && ctx.clicked_face.is_horizontal()),
        SlabType::Double => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StairShape {
    Straight,
    InnerLeft,
    InnerRight,
    OuterLeft,
    OuterRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StairState {
    pub facing: Direction,
    pub half: Half,
    pub shape: StairShape,
    pub waterlogged: bool,
}

/// `StairBlock.canTakeShape` (`@0-62`).
pub fn stair_can_take_shape(
    neighbor_stair: Option<StairState>,
    facing: Direction,
    half: Half,
) -> bool {
    neighbor_stair.is_none_or(|s| s.facing != facing || s.half != half)
}

/// `StairBlock.getStairsShape` (`@0-222`).
pub fn get_stairs_shape(
    facing: Direction,
    half: Half,
    pos: BlockPos,
    get_stair: impl Fn(BlockPos) -> Option<StairState>,
) -> StairShape {
    for (side, [left, right]) in [
        (facing, [StairShape::OuterLeft, StairShape::OuterRight]),
        (facing.opposite(), [StairShape::InnerLeft, StairShape::InnerRight]),
    ] {
        if let Some(neighbor) = get_stair(side.relative(pos)) {
            let guard = if side == facing { neighbor.facing.opposite() } else { neighbor.facing };
            if neighbor.half == half
                && neighbor.facing.axis() != facing.axis()
                && stair_can_take_shape(get_stair(guard.relative(pos)), facing, half)
            {
                return if neighbor.facing == facing.counter_clock_wise() { left } else { right };
            }
        }
    }
    StairShape::Straight
}

/// `StairBlock.getStateForPlacement` (`@0-132`).
pub fn stair_get_state_for_placement(
    ctx: &PlaceContext,
    cell_is_water: bool,
    get_stair: impl Fn(BlockPos) -> Option<StairState>,
) -> StairState {
    let facing = ctx.horizontal_direction();
    let half = ctx.click_half();
    let shape = get_stairs_shape(facing, half, ctx.clicked_pos, get_stair);
    StairState {
        facing,
        half,
        shape,
        waterlogged: cell_is_water,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrapDoorPlaceState {
    pub facing: Direction,
    pub half: Half,
    pub open: bool,
    pub powered: bool,
    pub waterlogged: bool,
}

/// `TrapDoorBlock.getStateForPlacement` (`@0-204`).
pub fn trapdoor_get_state_for_placement(
    ctx: &PlaceContext,
    cell_is_water: bool,
    has_neighbor_signal: bool,
) -> TrapDoorPlaceState {
    let (facing, half) = if !ctx.replace_clicked && ctx.clicked_face.is_horizontal() {
        let half = if ctx.click_y_offset() > 0.5 {
            Half::Top
        } else {
            Half::Bottom
        };
        (ctx.clicked_face, half)
    } else {
        let facing = ctx.horizontal_direction().opposite();
        let half = if ctx.clicked_face == Direction::Up {
            Half::Bottom
        } else {
            Half::Top
        };
        (facing, half)
    };
    TrapDoorPlaceState {
        facing,
        half,
        open: has_neighbor_signal,
        powered: has_neighbor_signal,
        waterlogged: cell_is_water,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorHinge {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoorPlaceState {
    pub block_id: BlockId,
    pub facing: Direction,
    pub half: DoorHalf,
    pub hinge: DoorHinge,
    pub open: bool,
    pub powered: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DoorCellInfo {
    pub is_full_collision: bool,
    pub lower_door: bool,
}

/// `DoorBlock.getHinge` (`@0-393`).
pub fn door_get_hinge(
    ctx: &PlaceContext,
    dir: Direction,
    get_cell: impl Fn(BlockPos) -> DoorCellInfo,
) -> DoorHinge {
    let pos = ctx.clicked_pos;
    let ccw = dir.counter_clock_wise();
    let left_lower = ccw.relative(pos);
    let left_upper = Direction::Up.relative(left_lower);
    let cw = dir.clock_wise();
    let right_lower = cw.relative(pos);
    let right_upper = Direction::Up.relative(right_lower);

    let ll = get_cell(left_lower);
    let lu = get_cell(left_upper);
    let rl = get_cell(right_lower);
    let ru = get_cell(right_upper);

    let score = -(ll.is_full_collision as i32)
        - (lu.is_full_collision as i32)
        + (rl.is_full_collision as i32)
        + (ru.is_full_collision as i32);

    if (ll.lower_door && !rl.lower_door) || score > 0 {
        DoorHinge::Right
    } else if (rl.lower_door && !ll.lower_door) || score < 0 {
        DoorHinge::Left
    } else {
        let [sx, _, sz] = dir.step();
        let dx = ctx.click_location.x - pos[0] as f64;
        let dz = ctx.click_location.z - pos[2] as f64;
        if (sx < 0 && dz < 0.5) || (sx > 0 && dz > 0.5) || (sz < 0 && dx > 0.5) || (sz > 0 && dx < 0.5) {
            DoorHinge::Right
        } else {
            DoorHinge::Left
        }
    }
}

/// `DoorBlock.getStateForPlacement` (`@0-135`).
pub fn door_get_state_for_placement(
    ctx: &PlaceContext,
    max_y: i32,
    above_replaceable: bool,
    has_neighbor_signal_at: impl Fn(BlockPos) -> bool,
    get_cell: impl Fn(BlockPos) -> DoorCellInfo,
) -> Option<DoorPlaceState> {
    let pos = ctx.clicked_pos;
    if pos[1] >= max_y || !above_replaceable {
        return None;
    }
    let powered = has_neighbor_signal_at(pos) || has_neighbor_signal_at(Direction::Up.relative(pos));
    let facing = ctx.horizontal_direction();
    let hinge = door_get_hinge(ctx, facing, get_cell);
    Some(DoorPlaceState {
        block_id: ctx.held_block_id,
        facing,
        half: DoorHalf::Lower,
        hinge,
        open: powered,
        powered,
    })
}

/// `DoorBlock.setPlacedBy` (`@0-22`): writes `HALF = UPPER` at `pos.above()` with `flags = 3`.
pub fn door_set_placed_by(lower: DoorPlaceState, pos: BlockPos) -> (BlockPos, DoorPlaceState, u8) {
    (
        Direction::Up.relative(pos),
        DoorPlaceState {
            half: DoorHalf::Upper,
            ..lower
        },
        3,
    )
}

/// A bed's two cells: the foot keeps the click's cell and the look, the head is the cell the facing
/// names. `PART` and `OCCUPIED` are the two fields a bed carries besides its `FACING`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BedPlaceState {
    pub facing: Direction,
    pub part: BedPart,
    pub occupied: bool,
}

/// `BedBlock.getStateForPlacement` (`@0-66`): a bed is two cells, so a click is refused unless the
/// cell its head would enter can be replaced and sits inside the world border; what it returns is
/// the foot — `PART = FOOT`, `OCCUPIED = false` — keeping the player's own look.
pub fn bed_get_state_for_placement(
    ctx: &PlaceContext,
    head_replaceable: bool,
    head_in_border: bool,
) -> Option<BedPlaceState> {
    if !head_replaceable || !head_in_border {
        return None;
    }
    Some(BedPlaceState { facing: ctx.horizontal_direction(), part: BedPart::Foot, occupied: false })
}

/// `BedBlock.setPlacedBy` (`@0-47`): the head at `pos.relative(FACING)`, written with
/// `setBlockAndUpdate` (`3`). A door's upper half is written the same way.
pub fn bed_set_placed_by(foot: BedPlaceState, pos: BlockPos) -> (BlockPos, BedPlaceState, u8) {
    (foot.facing.relative(pos), BedPlaceState { part: BedPart::Head, ..foot }, 3)
}

/// The two blocks one torch item places: the floor state and the wall state its face names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TorchPlacement {
    /// `TorchBlock`'s default state: the cell below holds it up.
    Floor,
    /// `WallTorchBlock`: `FACING` is the direction the torch looks away from its wall, so the wall
    /// is the cell on `FACING.getOpposite()`.
    Wall(Direction),
}

/// `WallTorchBlock.getStateForPlacement` (`@0-101`): the first horizontal direction the look
/// offers whose opposite wall is sturdy behind the cell — the direction is the torch's look, so a
/// torch faces away from what it hangs on. A vertical direction is skipped, never answered.
pub fn wall_torch_facing(
    ctx: &PlaceContext,
    is_face_sturdy_at: impl Fn(BlockPos, Direction) -> bool,
) -> Option<Direction> {
    nearest_looking_directions(
        ctx.player_pitch_yaw.0,
        ctx.player_pitch_yaw.1,
        ctx.clicked_face,
        ctx.replace_clicked,
    )
    .into_iter()
    .filter(|direction| direction.is_horizontal())
    .map(Direction::opposite)
    .find(|facing| is_face_sturdy_at(facing.opposite().relative(ctx.clicked_pos), *facing))
}

/// `StandingAndWallBlockItem.getPlacementState` (`@0-144`): one item, two blocks, and the look's
/// order decides which. The wall state is computed once, before the scan (`@0-8`), the floor state
/// is asked only on the look along the item's attachment axis ([`TORCH_ATTACHMENT`], `@66-83`), and
/// the direction the item refuses outright — the attachment axis turned around, `UP` — is skipped
/// before either is asked (`@51-63`). The first candidate that survives is the answer, so a click
/// on a wall with no wall behind it falls through to the floor, and a click with neither places
/// nothing. The refusal never changes the answer here — the wall state is one value for every
/// direction — but it is the item's own line, kept so a caller that recomputes a wall per direction
/// still lands where the jar does.
pub fn torch_get_state_for_placement(
    ctx: &PlaceContext,
    attachment: Direction,
    floor_survives: bool,
    wall_facing: Option<Direction>,
) -> Option<TorchPlacement> {
    for direction in nearest_looking_directions(
        ctx.player_pitch_yaw.0,
        ctx.player_pitch_yaw.1,
        ctx.clicked_face,
        ctx.replace_clicked,
    ) {
        if direction == attachment.opposite() {
            continue;
        }
        let placement = if direction == attachment {
            floor_survives.then_some(TorchPlacement::Floor)
        } else {
            wall_facing.map(TorchPlacement::Wall)
        };
        if placement.is_some() {
            return placement;
        }
    }
    None
}

/// A torch item's own `attachmentDirection` — `StandingAndWallBlockItem`'s third argument, read off
/// `Items`' `TORCH` row (`lambda$static$14 @0-15`): the look direction that places the standing
/// torch, and, turned around, the one direction the item refuses. 26.2 passes `DOWN`, so a torch
/// stands when the look goes down at a floor and the look's up hangs a wall torch instead.
pub const TORCH_ATTACHMENT: Direction = Direction::Down;

/// Where one torch item lands: the cell the item writes — `BlockPlaceContext.getClickedPos`, the
/// cell every survive test reads — and which of its two blocks it writes there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TorchPlaceState {
    pub pos: BlockPos,
    pub placement: TorchPlacement,
}

/// The one torch item on one click: `StandingAndWallBlockItem.getPlacementState` (`@0-144`) over the
/// world's one support read. `hit` is the cell the ray struck and `face` the side of it, so the torch
/// lands at `hit.relative(face)` — `BlockPlaceContext`'s `relativePos`, which is the cell the wall
/// scan reads behind and the floor torch stands on. `sturdy` is `BlockState.isFaceSturdy` asked on
/// the face that points back at the shape: the floor torch asks it of the cell below
/// (`BaseTorchBlock.canSurvive @0-11`, the read the item's own `canPlace` makes) and the wall scan of
/// the cell behind each candidate. The floor's read happens whatever the scan finds — a pure read,
/// so which cells are read is not part of the answer.
pub fn torch_place(
    ctx: &PlaceContext,
    hit: BlockPos,
    face: Direction,
    sturdy: impl Fn(BlockPos, Direction) -> bool,
) -> Option<TorchPlaceState> {
    let pos = face.relative(hit);
    let here = PlaceContext { clicked_pos: pos, clicked_face: face, ..*ctx };
    let floor_survives = sturdy(Direction::Down.relative(pos), Direction::Up);
    let wall = wall_torch_facing(&here, &sturdy);
    torch_get_state_for_placement(&here, TORCH_ATTACHMENT, floor_survives, wall)
        .map(|placement| TorchPlaceState { pos, placement })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LadderPlaceState {
    pub facing: Direction,
    pub waterlogged: bool,
}

/// `LadderBlock.canAttachTo` (`@0-17`) and `LadderBlock.canSurvive` (`@0-28`).
pub fn ladder_can_survive(
    pos: BlockPos,
    facing: Direction,
    is_face_sturdy_at: impl Fn(BlockPos, Direction) -> bool,
) -> bool {
    facing.is_horizontal() && is_face_sturdy_at(facing.opposite().relative(pos), facing)
}

/// `LadderBlock.getStateForPlacement` (`@0-176`).
pub fn ladder_get_state_for_placement(
    ctx: &PlaceContext,
    behind_ladder_facing: Option<Direction>,
    cell_is_water: bool,
    is_face_sturdy_at: impl Fn(BlockPos, Direction) -> bool,
) -> Option<LadderPlaceState> {
    if !ctx.replace_clicked && behind_ladder_facing == Some(ctx.clicked_face) {
        return None;
    }
    let dirs = nearest_looking_directions(
        ctx.player_pitch_yaw.0,
        ctx.player_pitch_yaw.1,
        ctx.clicked_face,
        ctx.replace_clicked,
    );
    for d in dirs {
        // A vertical candidate is refused by the survive test itself, so the scan does not filter.
        if ladder_can_survive(ctx.clicked_pos, d.opposite(), &is_face_sturdy_at) {
            return Some(LadderPlaceState {
                facing: d.opposite(),
                waterlogged: cell_is_water,
            });
        }
    }
    None
}

pub const SCAFFOLDING_MAX_DISTANCE: u8 = 7;
pub const SCAFFOLDING_TICK_DELAY: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScaffoldingState {
    pub distance: u8,
    pub bottom: bool,
    pub waterlogged: bool,
}

/// Distance and bottom come from the same support read. Waterlogging belongs
/// to the state being placed or updated and survives the support rewrite.
pub fn scaffolding_state(world: &impl WorldMut, pos: BlockPos, state: StateId) -> StateId {
    let below = world.cell(Direction::Down.relative(pos));
    let (distance, bottom) = match below.kind() {
        CellState::Scaffolding(scaffold) => (scaffold.distance, false),
        _ if below.is_sturdy(Direction::Up) => (0, false),
        _ => {
            let mut distance = SCAFFOLDING_MAX_DISTANCE;
            for side in [Direction::North, Direction::South, Direction::West, Direction::East] {
                if let CellState::Scaffolding(neighbor) = world.cell(side.relative(pos)).kind() {
                    distance = distance.min(neighbor.distance + 1);
                    if distance == 1 {
                        break;
                    }
                }
            }
            (distance, true)
        }
    };
    state.with("distance", &distance.to_string()).with_bool("bottom", bottom)
}

pub fn scaffolding_supported(state: StateId) -> bool {
    state.get("distance") != Some("7")
}
/// `ScaffoldingBlockItem.updatePlacementContext` (`@0-237`).
pub fn scaffolding_update_placement_context(
    ctx: &PlaceContext,
    in_world_bounds: impl Fn(BlockPos) -> bool,
    world: &impl WorldMut,
) -> Option<(BlockPos, Direction)> {
    if !matches!(world.cell(ctx.clicked_pos).kind(), CellState::Scaffolding(_)) {
        let placed = scaffolding_state(world, ctx.clicked_pos, ctx.held_block_id.default_state());
        return scaffolding_supported(placed).then_some((ctx.clicked_pos, ctx.clicked_face));
    }
    let dir = if ctx.is_sneaking {
        if ctx.is_inside {
            ctx.clicked_face.opposite()
        } else {
            ctx.clicked_face
        }
    } else if ctx.clicked_face == Direction::Up {
        ctx.horizontal_direction()
    } else {
        Direction::Up
    };

    let mut counter = 0u8;
    let mut cursor = dir.relative(ctx.clicked_pos);
    loop {
        if !ctx.is_client_side && !in_world_bounds(cursor) {
            return None;
        }
        let cell = world.cell(cursor);
        if !matches!(cell.kind(), CellState::Scaffolding(_)) {
            return cell.rules().can_be_replaced.then_some((cursor, dir));
        }
        cursor = dir.relative(cursor);
        if dir.is_horizontal() {
            counter += 1;
            if counter >= SCAFFOLDING_MAX_DISTANCE {
                return None;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaffoldingCollision {
    Empty,
    Stable,
    BelowLip,
}

/// `ScaffoldingBlock.getCollisionShape` (`@0-97`).
pub fn scaffolding_collision_shape(
    state: ScaffoldingState,
    feet_y: f64,
    block_y: i32,
    descending: bool,
    is_placement: bool,
) -> ScaffoldingCollision {
    if is_placement {
        return ScaffoldingCollision::Empty;
    }
    if feet_y > (block_y as f64) + 1.0 - (1.0e-5f32 as f64) && !descending {
        ScaffoldingCollision::Stable
    } else if state.distance != 0
        && state.bottom
        && feet_y > (block_y as f64) - (1.0e-5f32 as f64)
    {
        ScaffoldingCollision::BelowLip
    } else {
        ScaffoldingCollision::Empty
    }
}

// ===========================================================================
// The shape a neighbour writes
// ===========================================================================

/// `Block.updateFromNeighbourShapes` (`@0-80`): the six neighbours in `UPDATE_SHAPE_ORDER`
/// (`{WEST, EAST, NORTH, SOUTH, DOWN, UP}`), each asked once, and the answer handed to the next —
/// a fold, not six independent writes. `BlockItem.place` runs this on what
/// `getStateForPlacement` returned, before the block enters the world, so a shape is placed already
/// agreeing with the world it lands in.
pub fn update_from_neighbour_shapes(
    state: StateId,
    neighbour: impl Fn(Direction) -> StateId,
    mut update_shape: impl FnMut(StateId, Direction, StateId) -> StateId,
) -> StateId {
    let mut state = state;
    for direction in UPDATE_SHAPE_ORDER {
        state = update_shape(state, direction, neighbour(direction));
    }
    state
}

/// The predicate a support test asks of the cell it reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// `LevelReader.isEmptyBlock`: air, a fluid, or a shape that fills nothing — a carpet lies on
    /// anything that is not one of those.
    NotEmpty,
    /// `BlockStateBase.isSolid` (`@0-4`), the `legacySolid` flag: a full block is solid, and a slab,
    /// a stair, a fence and a sign are not.
    Solid,
    /// `BlockState.isFaceSturdy` on the face that points back at the shape.
    Sturdy,
}

/// `canSurvive` for the shapes that hang on one cell: which cell is read, and what is asked of it.
/// The five rows are the five readings the attachable families make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    /// `CarpetBlock.canSurvive` (`@0-18`): the cell below is not empty.
    NotEmptyBelow,
    /// `StandingSignBlock.canSurvive` (`@0-13`), `BannerBlock.canSurvive` (`@0-13`),
    /// `SkullBlock`'s inherited `BlockBehaviour.canSurvive` (`@0-1`): the cell below is solid.
    SolidBelow,
    /// `WallSignBlock.canSurvive` (`@0-26`), `WallBannerBlock.canSurvive` (`@0-26`),
    /// `WallSkullBlock`: the cell behind the state's own `FACING`.
    SolidBehind(Direction),
    /// `FaceAttachedHorizontalDirectionalBlock.canAttach` (`@0-22`), asked by its `canSurvive`
    /// (`@0-9`): the cell on the connected side, sturdy on the face that points back.
    SturdyOn(Direction),
    /// `GrindstoneBlock.canSurvive` (`@0-1`) and a flower pot's inherited `BlockBehaviour.canSurvive`
    /// (`@0-1`): the shape asks nothing — a grindstone survives mid-air, and a flower pot outlives
    /// its floor.
    Always,
}

impl Support {
    /// The cell the read happens on, relative to the shape's own cell; `None` for a row that asks
    /// nothing.
    pub fn read_from(self) -> Option<Direction> {
        match self {
            Support::NotEmptyBelow | Support::SolidBelow => Some(Direction::Down),
            Support::SolidBehind(facing) => Some(facing.opposite()),
            Support::SturdyOn(connected) => Some(connected),
            Support::Always => None,
        }
    }

    /// The question the read asks.
    pub fn ask(self) -> Option<Ask> {
        match self {
            Support::NotEmptyBelow => Some(Ask::NotEmpty),
            Support::SolidBelow | Support::SolidBehind(_) => Some(Ask::Solid),
            Support::SturdyOn(_) => Some(Ask::Sturdy),
            Support::Always => None,
        }
    }
}

/// The answer: the cell and the question the support names, answered once.
pub fn can_survive(support: Support, mut answer: impl FnMut(Direction, Ask) -> bool) -> bool {
    match (support.read_from(), support.ask()) {
        (Some(cell), Some(ask)) => answer(cell, ask),
        _ => true,
    }
}

/// `SegmentedAnglePrecision`'s precision for `RotationSegment` (`<clinit>` `@4-8`): four bits, so a
/// rotation property is sixteen segments.
pub const ROTATION_SEGMENTS: i32 = 16;
/// `SegmentedAnglePrecision.degreeToAngle` (`@51-57`): `2^precision / 360`.
const DEGREE_TO_ANGLE: f32 = ROTATION_SEGMENTS as f32 / 360.0;
/// `SegmentedAnglePrecision.angleToDegree` (`@60-66`): `360 / 2^precision`.
const ANGLE_TO_DEGREE: f32 = 360.0 / ROTATION_SEGMENTS as f32;

/// `RotationSegment.convertToSegment(float)` (`@0-7`) through
/// `SegmentedAnglePrecision.fromDegrees` (`@0-9`): `Math.round(degrees * 16/360)` masked to the
/// property's fifteen (`normalize`, `@0-5`). The product is a `float` multiply, in that order.
pub fn rotation_segment(degrees: f32) -> u8 {
    let turned = (degrees * DEGREE_TO_ANGLE + 0.5).floor() as i32;
    (turned & (ROTATION_SEGMENTS - 1)) as u8
}

/// `RotationSegment.convertToDegrees(int)` (`@0-7`): the segment's own angle, folded into
/// `[-180, 180)` by `SegmentedAnglePrecision.toDegrees` (`@10-25`).
pub fn rotation_degrees(segment: u8) -> f32 {
    let degrees = (segment & (ROTATION_SEGMENTS - 1) as u8) as f32 * ANGLE_TO_DEGREE;
    if degrees >= 180.0 { degrees - 360.0 } else { degrees }
}

/// `StandingSignBlock.getStateForPlacement` (`@12-54`) and `BannerBlock.getStateForPlacement`
/// (`@8-20`): `ROTATION` is the segment of the player's yaw turned half around, so a sign faces the
/// player who placed it. A click with no player reads `0.0f` (`UseOnContext.getRotation` `@0-18`).
pub fn standing_rotation(player_yaw: Option<f32>) -> u8 {
    rotation_segment(player_yaw.unwrap_or(0.0) + 180.0)
}

/// `SkullBlock.getStateForPlacement` (`@5-24`): the segment of the yaw itself — a skull looks where
/// the player looks, so the wearer's face is the placer's.
pub fn skull_rotation(player_yaw: Option<f32>) -> u8 {
    rotation_segment(player_yaw.unwrap_or(0.0))
}

/// `WallSignBlock.getStateForPlacement` (`@29-133`, `WallBannerBlock` `@34-101`): the first
/// horizontal direction the look offers whose `FACING = dir.getOpposite()` would survive — a wall
/// sign hangs on the first wall the player's look finds.
pub fn against_wall_facing(
    ctx: &PlaceContext,
    survives: impl Fn(Direction) -> bool,
) -> Option<Direction> {
    nearest_looking_directions(
        ctx.player_pitch_yaw.0,
        ctx.player_pitch_yaw.1,
        ctx.clicked_face,
        ctx.replace_clicked,
    )
    .into_iter()
    .filter(|dir| dir.is_horizontal())
    .map(Direction::opposite)
    .find(|facing| survives(*facing))
}

/// `WallSkullBlock.getStateForPlacement` (`@49-112`): the first horizontal direction whose cell is
/// not replaceable — the skull is glued to anything that is not air — with `FACING` turned back.
pub fn wall_skull_facing(
    ctx: &PlaceContext,
    neighbour_replaceable: impl Fn(Direction) -> bool,
) -> Option<Direction> {
    nearest_looking_directions(
        ctx.player_pitch_yaw.0,
        ctx.player_pitch_yaw.1,
        ctx.clicked_face,
        ctx.replace_clicked,
    )
    .into_iter()
    .filter(|dir| dir.is_horizontal())
    .find(|dir| !neighbour_replaceable(*dir))
    .map(Direction::opposite)
}

/// `Block.isExceptionForConnection` (`@0-75`): the seven states a connector does not hold by being
/// solid — leaves, a barrier, a carved pumpkin, a jack o'lantern, a melon, a pumpkin and the
/// `#shulker_boxes`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConnectionException {
    pub leaves: bool,
    pub barrier: bool,
    pub carved_pumpkin: bool,
    pub jack_o_lantern: bool,
    pub melon: bool,
    pub pumpkin: bool,
    pub shulker_box: bool,
}

impl ConnectionException {
    /// Whether the state is one of the seven.
    pub fn holds(self) -> bool {
        self.leaves
            || self.barrier
            || self.carved_pumpkin
            || self.jack_o_lantern
            || self.melon
            || self.pumpkin
            || self.shulker_box
    }
}

/// `FenceBlock.connectsTo` (`@0-62`) and `IronBarsBlock.attachsTo` (`@0-36`) are one rule with two
/// tails: a sturdy neighbour the fence holds to, unless it is an exception, or the neighbour's own
/// kind holds (`isSameFence`/`attachsTo`).
pub fn connects_to(exception: bool, face_sturdy: bool, kind_connects: bool) -> bool {
    (!exception && face_sturdy) || kind_connects
}

/// `FenceBlock.isSameFence` (`@0-35`): a fence holds a fence, and the wooden and the nether-brick
/// fences hold only their own kind.
pub fn same_fence(is_fence: bool, is_wooden: bool, own_is_wooden: bool) -> bool {
    is_fence && is_wooden == own_is_wooden
}

/// `IronBarsBlock.attachsTo`'s tail (`@11-28`): bars hold bars and walls.
pub fn bars_attach(bars: bool, wall: bool) -> bool {
    bars || wall
}

/// `FaceAttachedHorizontalDirectionalBlock.getStateForPlacement` (`@0-139`): the first of the six
/// nearest looking directions whose `FACE`/`FACING` would survive. A vertical one becomes `CEILING`
/// for `UP` and `FLOOR` for `DOWN` with `FACING` the look; a horizontal one becomes `WALL` with
/// `FACING` turned back, so a wall-mounted shape faces away from its wall.
pub fn face_attached_get_state(
    ctx: &PlaceContext,
    survives: impl Fn(AttachFace, Direction) -> bool,
) -> Option<(AttachFace, Direction)> {
    for direction in nearest_looking_directions(
        ctx.player_pitch_yaw.0,
        ctx.player_pitch_yaw.1,
        ctx.clicked_face,
        ctx.replace_clicked,
    ) {
        let state = if direction.axis() == Axis::Y {
            let face = if direction == Direction::Up {
                AttachFace::Ceiling
            } else {
                AttachFace::Floor
            };
            (face, ctx.horizontal_direction())
        } else {
            (AttachFace::Wall, direction.opposite())
        };
        if survives(state.0, state.1) {
            return Some(state);
        }
    }
    None
}

/// `LoomBlock.getStateForPlacement` (`@7-14`), `StonecutterBlock.getStateForPlacement` (`@7-14`),
/// `GrindstoneBlock`'s `FACING` column: a menu-only workstation faces the player who placed it.
pub fn workstation_facing(ctx: &PlaceContext) -> Direction {
    ctx.horizontal_direction().opposite()
}

/// `RotatedPillarBlock.getStateForPlacement` (`@0-20`), `ChainBlock.getStateForPlacement`
/// (`@20-38`) around it: a pillar takes the axis of the face it was clicked on.
pub fn pillar_axis(clicked_face: Direction) -> Axis {
    clicked_face.axis()
}

/// `EndRodBlock.getStateForPlacement` (`@27-75`): the clicked face, turned around when the cell it
/// was clicked from already holds a rod pointing back — a second rod continues the first.
pub fn end_rod_facing(clicked_face: Direction, before_is_rod: bool, before_facing: Direction) -> Direction {
    if before_is_rod && before_facing == clicked_face {
        clicked_face.opposite()
    } else {
        clicked_face
    }
}

/// `ComposterBlock.MAX_LEVEL`: seven layers, the last one full.
pub const COMPOSTER_MAX_LEVEL: u8 = 7;
/// `ComposterBlock.READY` (`@4`): the level one past the top, so `cycle` reaches it from `7`.
pub const COMPOSTER_READY: u8 = 8;
/// The literal `addItem` and `onPlace` push (`@117-125`).
pub const COMPOSTER_TICK_DELAY: u32 = 20;

/// `ComposterBlock.insertItem` (`@0-57`): a level below the top and an item the table knows.
pub fn composter_takes(level: u8, in_table: bool) -> bool {
    level < COMPOSTER_MAX_LEVEL && in_table
}

/// `ComposterBlock.addItem` (`@0-133`): `i = LEVEL; f = COMPOSTABLES.getFloat(item)`; when `i != 0
/// || f > 0` one draw decides — `nextDouble() < f` raises the level by one, writes it with flags
/// `3`, and at the top schedules the ready tick. The draw happens whether the level moves or not,
/// so a failed compost still walks the level's random.
pub fn composter_add_item(level: u8, chance: f32, draw: f64) -> (u8, Option<u32>) {
    let raised = (level != 0 || chance > 0.0) && draw < chance as f64;
    let next = if raised { level + 1 } else { level };
    (next, (raised && next == COMPOSTER_MAX_LEVEL).then_some(COMPOSTER_TICK_DELAY))
}

/// `ComposterBlock.onPlace` (`@0-26`): a composter placed already at the top owes its ready tick,
/// which is the one thing a placement of this block writes besides its state.
pub fn composter_on_place(level: u8) -> Option<u32> {
    (level == COMPOSTER_MAX_LEVEL).then_some(COMPOSTER_TICK_DELAY)
}

/// `ComposterBlock.tick` (`@0-46`): at the top the level cycles to `READY`, written with flags
/// `3`, and the block plays `COMPOSTER_READY` — and nothing else moves. A level below the top has
/// no scheduled tick to spend.
pub fn composter_tick(level: u8) -> Option<u8> {
    (level == COMPOSTER_MAX_LEVEL).then_some(COMPOSTER_READY)
}

/// `LightBlock.useWithoutItem` (`@0-39`): a server click by a game-master cycles `LEVEL`, whose
/// property runs `0..=15`; `cycle` takes the next value in that order and wraps, so the top goes to
/// `0` and the light goes out.
pub fn light_level_cycle(level: u8) -> u8 {
    if level >= 15 { 0 } else { level + 1 }
}



//! Block placement state laws (26.2): slabs, stairs, trapdoors, doors, ladders, scaffolding.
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

use crate::basis::cell::{StateId, WorldMut};
use crate::cell_state::CellState;
use crate::interact::{nearest_looking_directions, BlockId, Direction, DoorHalf};
use crate::{BlockPos, Vec3};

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


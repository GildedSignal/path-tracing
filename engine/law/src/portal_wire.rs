//! The nether portal on the engine's own world.
//!
//! `portal.rs` holds the rules — the frame site (`createPortal`), the closest-record search
//! (`findClosestPortalPosition`), and the crossing map (`getRelativePortalPosition` ->
//! `createDimensionTransition`) — and they take `&impl WorldMut`. What they never had is a world:
//! every row ran on a test terrain that answered `column_top` with its own ground and swallowed the
//! writes. This file is that seam, and nothing else:
//!
//! - the heightmap (`Heightmap.Types.MOTION_BLOCKING`) the engine's `World` does not carry, so a
//!   build starts its Y run from the world's own cells instead of the sky;
//! - the write log, in the order the law made it, which is what a witness reads;
//! - the one crossing chain that returns a rectangle no caller could produce.
//!
//! No rule lives here. A rule that moved here would be a rule the test world could no longer judge.

use crate::basis::cell::{BlockId, StateId, WorldMut};
use crate::basis::ray::cells_in;
use crate::neighbor::Direction;
use crate::portal::{
    self, DimensionHeightBounds, FoundRectangle, PortalAxis, PortalTransit,
};
use crate::BlockPos;

// ============================================================================
// `PortalShape`: the frame a fire's cell stands in, and the inside it fills
// ============================================================================

/// `PortalShape`'s fields as the jar reads them: the axis the inside runs along (the `rightDir` it
/// walks and the property string it writes both come off the axis), the inside's low corner, its
/// width and height, and how many of its cells already hold a portal block. `width` or `height` 0 is
/// the jar's "no shape" (`isValid` refuses it); the counter is filled even when the height is
/// refused, which is what `isComplete` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub axis: PortalAxis,
    pub bottom_left: BlockPos,
    pub width: i32,
    pub height: i32,
    pub portal_blocks: i32,
}

/// `PortalShape.FRAME`: obsidian and nothing else.
fn is_frame(state: StateId) -> bool {
    state.block() == BlockId::of("obsidian")
}

/// `PortalShape.isEmpty`: air, the fire tag, or a portal block — the inside, which a fire may see
/// half-filled.
fn is_empty(state: StateId) -> bool {
    let block = state.model_block();
    block.air || matches!(state.block().name(), "fire" | "soul_fire" | "nether_portal")
}

impl Shape {
    pub fn is_valid(&self) -> bool {
        (2..=FRAME_LIMIT).contains(&self.width) && (3..=FRAME_LIMIT).contains(&self.height)
    }

    /// `PortalShape.isComplete`: a valid frame whose every inside cell holds a portal block.
    pub fn is_complete(&self) -> bool {
        self.is_valid() && self.portal_blocks == self.width * self.height
    }
}

/// `PortalShape.getDistanceUntilEdgeAboveFrame`: how far the frame is along `dir`, walking only over
/// inside cells that stand on the frame. The first cell the walk refuses is the frame — that is the
/// distance — or nothing at all, which is `0`.
fn distance_until_edge_above_frame(world: &impl WorldMut, pos: BlockPos, dir: Direction) -> i32 {
    let room = |i: i32| {
        let probe = dir.relative_by(pos, i);
        is_empty(world.cell(probe)) && is_frame(world.cell([probe[0], probe[1] - 1, probe[2]]))
    };
    match (0..=FRAME_LIMIT).find(|&i| !room(i)) {
        Some(i) if is_frame(world.cell(dir.relative_by(pos, i))) => i,
        _ => 0,
    }
}

/// `PortalShape.calculateBottomLeft`: the inside's low corner, after the search drops to the frame's
/// row and walks to the inside cell farthest from the near side. `None` when no frame is within 21.
fn calculate_bottom_left(world: &impl WorldMut, pos: BlockPos, axis: PortalAxis) -> Option<BlockPos> {
    let floor = world.dims().min_y.max(pos[1] - FRAME_LIMIT);
    let mut at = pos;
    while at[1] > floor && is_empty(world.cell([at[0], at[1] - 1, at[2]])) {
        at[1] -= 1;
    }
    let back = axis.right().opposite();
    let until_edge = distance_until_edge_above_frame(world, at, back) - 1;
    (until_edge >= 0).then(|| back.relative_by(at, until_edge))
}

/// `PortalShape.calculateWidth`: 0 outside 2..=21.
fn calculate_width(world: &impl WorldMut, bottom_left: BlockPos, dir: Direction) -> i32 {
    let width = distance_until_edge_above_frame(world, bottom_left, dir);
    if (2..=FRAME_LIMIT).contains(&width) { width } else { 0 }
}

/// `PortalShape.hasTopFrame`: the row above the inside is frame across its whole width.
fn has_top_frame(world: &impl WorldMut, bottom_left: BlockPos, dir: Direction, width: i32, height: i32) -> bool {
    let row = Direction::Up.relative_by(bottom_left, height);
    (0..width).all(|i| is_frame(world.cell(dir.relative_by(row, i))))
}

/// `PortalShape.getDistanceUntilTop`: up the inside, counting the portal blocks already in it.
fn distance_until_top(world: &impl WorldMut, bottom_left: BlockPos, dir: Direction, width: i32, portal_blocks: &mut i32) -> i32 {
    for i in 0..FRAME_LIMIT {
        let row = Direction::Up.relative_by(bottom_left, i);
        let (near, far) = (dir.relative_by(row, -1), dir.relative_by(row, width));
        if !is_frame(world.cell(near)) || !is_frame(world.cell(far)) {
            return i;
        }
        for j in 0..width {
            let state = world.cell(dir.relative_by(row, j));
            if !is_empty(state) {
                return i;
            }
            if state.block() == BlockId::of("nether_portal") {
                *portal_blocks += 1;
            }
        }
    }
    FRAME_LIMIT
}

/// `PortalShape.calculateHeight`: 0 outside 3..=21 or when the top row is open.
fn calculate_height(world: &impl WorldMut, bottom_left: BlockPos, dir: Direction, width: i32, portal_blocks: &mut i32) -> i32 {
    let height = distance_until_top(world, bottom_left, dir, width, portal_blocks);
    if !(3..=FRAME_LIMIT).contains(&height) || !has_top_frame(world, bottom_left, dir, width, height) {
        0
    } else {
        height
    }
}

/// `PortalShape.findAnyShape`: the frame around `pos` read along `axis`, refused as a zero shape.
pub fn find_any_shape(world: &impl WorldMut, pos: BlockPos, axis: PortalAxis) -> Shape {
    let right = axis.right();
    let none = Shape { axis, bottom_left: pos, width: 0, height: 0, portal_blocks: 0 };
    let Some(bottom_left) = calculate_bottom_left(world, pos, axis) else { return none };
    let width = calculate_width(world, bottom_left, right);
    if width == 0 {
        return Shape { bottom_left, ..none };
    }
    let mut portal_blocks = 0;
    let height = calculate_height(world, bottom_left, right, width, &mut portal_blocks);
    Shape { axis, bottom_left, width, height, portal_blocks }
}

/// `PortalShape.findEmptyPortalShape`: an inside that is whole and holds no portal block yet, read
/// along the asked axis and then, when that fails, along the other.
pub fn find_empty_portal_shape(world: &impl WorldMut, pos: BlockPos, axis: PortalAxis) -> Option<Shape> {
    let empty = |shape: Shape| (shape.is_valid() && shape.portal_blocks == 0).then_some(shape);
    empty(find_any_shape(world, pos, axis)).or_else(|| empty(find_any_shape(world, pos, axis.other())))
}

/// The state every inside cell of the shape takes: `nether_portal` with the frame's axis.
pub fn shape_state(shape: &Shape) -> StateId {
    portal::portal_cell(shape.axis)
}

/// The inside's cells, `bottomLeft` to `bottomLeft + up·(height-1) + rightDir·(width-1)`, each axis
/// between the two ends (`BlockPos.betweenClosed`) — one box, the walk `ray::cells_in` already is.
pub fn shape_cells(shape: &Shape) -> Vec<BlockPos> {
    let up = Direction::Up.relative_by(shape.bottom_left, shape.height - 1);
    let far = shape.axis.right().relative_by(shape.bottom_left, shape.width - 1);
    let lo: BlockPos = std::array::from_fn(|i| shape.bottom_left[i].min(up[i]).min(far[i]));
    let hi: BlockPos = std::array::from_fn(|i| shape.bottom_left[i].max(up[i]).max(far[i]));
    cells_in(lo, hi).collect()
}

/// `PortalShape.createPortalBlocks`: every inside cell written with the frame's axis, flags `18`
/// (`UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE`: no neighbour, no shape, no drop) — the fire's own cell
/// among them, which is how the fire goes.
pub fn create_blocks(world: &mut impl WorldMut, shape: &Shape) {
    let state = shape_state(shape);
    for at in shape_cells(shape) {
        world.set_flags(at, state, 18);
    }
}

/// `NetherPortalBlock.updateShape`'s answer for one portal cell: `false` where the cell is a portal
/// whose frame no longer reads back whole, which is what makes the inside go.
pub fn survives(world: &impl WorldMut, pos: BlockPos, axis: PortalAxis) -> bool {
    find_any_shape(world, pos, axis).is_complete()
}


/// `Heightmap.Types.MOTION_BLOCKING`: the Y a column's blocks stop at — the first Y at or above the
/// column's topmost cell that blocks motion or holds a fluid. `WorldMut::column_top`'s default is
/// the sky, because the engine's `World` carries no heightmap; a portal build starts its Y run here
/// instead. Reading the cells rather than a stored heightmap is sound for a build because
/// `createPortal` reads every column's top before its first write.
pub fn column_top(
    cell: impl Fn(BlockPos) -> StateId,
    x: i32,
    z: i32,
    dims: DimensionHeightBounds,
) -> i32 {
    (dims.min_y..=dims.max_y)
        .rev()
        .find(|&y| {
            let c = cell([x, y, z]);
            c.rules().blocks_motion || c.fluid_info(false).is_some()
        })
        .map_or(dims.min_y, |y| y + 1)
}

/// One `Level.setBlock(pos, state, flags)` the portal law made, in the order it made it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortalWrite {
    pub pos: BlockPos,
    pub cell: StateId,
    pub flags: i32,
}

/// A world a portal can run on: its cells and its edits, the dimension's own Y bounds, the heightmap
/// it reads, and the log of what the law wrote.
pub struct Wire<M: WorldMut> {
    world: M,
    dims: DimensionHeightBounds,
    writes: Vec<PortalWrite>,
}

impl<M: WorldMut> Wire<M> {
    pub fn new(world: M, dims: DimensionHeightBounds) -> Self {
        Self { world, dims, writes: Vec::new() }
    }

    /// The writes the law made, in order — the log a witness reads (`Level.setBlock` arguments).
    pub fn writes(&self) -> &[PortalWrite] {
        &self.writes
    }
}

impl<'a, W: crate::world::World> Wire<crate::sim::SimWorld<'a, W>> {
    /// The engine's world: `SimWorld` over the base world, so a portal's ring runs the same shape and
    /// neighbour cascade every other block edit runs. `SimWorld` carries no heightmap and reports
    /// `max_y = 319`; the dimension's bounds are the caller's, as they are for a crossing.
    pub fn engine(base: &'a W, dims: DimensionHeightBounds) -> Self {
        Wire::new(crate::sim::SimWorld::new(base), dims)
    }
}

impl<M: WorldMut> WorldMut for Wire<M> {
    fn cell(&self, pos: BlockPos) -> StateId {
        self.world.cell(pos)
    }

    fn set(&mut self, pos: BlockPos, cell: StateId) {
        self.set_flags(pos, cell, crate::neighbor::update_flags::ALL)
    }

    fn set_flags(&mut self, pos: BlockPos, cell: StateId, flags: i32) {
        self.writes.push(PortalWrite { pos, cell, flags });
        self.world.set_flags(pos, cell, flags)
    }

    fn dims(&self) -> DimensionHeightBounds {
        self.dims
    }

    fn border(&self) -> crate::portal::WorldBorderBounds {
        self.world.border()
    }

    fn within_border(&self, pos: BlockPos) -> bool {
        self.world.within_border(pos)
    }

    fn column_top(&self, x: i32, z: i32) -> i32 {
        column_top(|p| self.world.cell(p), x, z, self.dims)
    }
}

// ============================================================================
// `EndPortalFrameBlock.getOrCreatePortalShape`: twelve frames, and the 3 × 3
// ============================================================================
//
// The pattern is one `aisle(...)` call of five strings of five — height 5, width 5, depth 1 — so it
// is a flat 5 × 5 in the plane `BlockPattern.matches @0-96` builds from a `(forwards, up)` pair:
//
//   cell(i, j, k) = translateAndRotate(origin, forwards, up, i, j, k)
//                 = origin + up·(-j) + (forwards × up)·i + forwards·k      (`@0-156`)
//
// read as `pattern[k][j][i]`. `find @0-186` walks `betweenClosed(pos, pos.offset(max - 1))` — `pos` to
// `pos + 4` on each axis, `max = max(width, height, depth) = 5` — and, at each cell, every ordered
// `(forwards, up)` pair but the equal and the opposite ones, first match winning.
//
// Only one pair can lay a *horizontal* 5 × 5: `forwards` must be vertical (else `forwards × up` leaves
// the plane) and `up` horizontal. Of the four that remain, three put a glyph on an edge whose `FACING`
// contradicts its neighbours; `forwards = DOWN, up = SOUTH` is the one that fits, and it fits a ring
// whose twelve frames all face the ring's centre: row 0 (`'?vvv?'`, eye and NORTH) on the high-Z edge,
// row 4 (`'?^^^?'`, SOUTH) on the low-Z edge, column 0 (`'>'`, WEST) on the high-X edge, column 4
// (`'<'`, EAST) on the low-X edge. The four corners and the nine inside cells are `'?'` — the jar's
// `BlockStatePredicate.ANY`, which reads nothing.
//
// The fill is then `frontTopLeft.offset(-3, 0, -3)`, which under that orientation is the hole's low
// corner, and `(i, 0, j)` for `i, j ∈ 0..3`: the 3 × 3 inside.

/// `BlockPattern.translateAndRotate @0-156`: `origin + up·(-height) + (forwards × up)·width +
/// forwards·depth`, with `Vec3i.cross` the jar's.
pub fn pattern_cell(origin: BlockPos, forwards: Direction, up: Direction, width: i32, height: i32, depth: i32) -> BlockPos {
    let (f, u) = (forwards.step(), up.step());
    let cross = [
        f[1] * u[2] - f[2] * u[1],
        f[2] * u[0] - f[0] * u[2],
        f[0] * u[1] - f[1] * u[0],
    ];
    std::array::from_fn(|axis| origin[axis] + u[axis] * -height + cross[axis] * width + f[axis] * depth)
}

/// `EndPortalFrameBlock.getOrCreatePortalShape @6-38`, verbatim: `'?'` any cell, `'^'`/`'v'`/`'>'`/`'<'`
/// a frame with its eye whose `FACING` is south/north/west/east.
pub const END_PORTAL_PATTERN: [&str; 5] = ["?vvv?", ">???<", ">???<", ">???<", "?^^^?"];

/// One cell of that pattern: any state at all, or a frame with its eye facing one way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameGlyph {
    Any,
    Eye(Direction),
}

/// `'?'` is ANY and the four letters are the `where` predicates at `@52-205`.
pub fn end_portal_glyph(width: i32, height: i32) -> FrameGlyph {
    match END_PORTAL_PATTERN[height as usize].as_bytes()[width as usize] {
        b'?' => FrameGlyph::Any,
        b'^' => FrameGlyph::Eye(Direction::South),
        b'v' => FrameGlyph::Eye(Direction::North),
        b'>' => FrameGlyph::Eye(Direction::West),
        b'<' => FrameGlyph::Eye(Direction::East),
        other => panic!("{} is not an end portal frame glyph", other as char),
    }
}

/// `HorizontalDirectionalBlock.FACING`'s value for one direction.
const fn facing_name(facing: Direction) -> &'static str {
    match facing {
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
        _ => panic!("an end portal frame faces a horizontal direction"),
    }
}

/// `BlockInWorld.hasState` over one glyph: the frame's block, `HAS_EYE` true and the `FACING`.
fn glyph_holds(state: StateId, frame: BlockId, glyph: FrameGlyph) -> bool {
    match glyph {
        FrameGlyph::Any => true,
        FrameGlyph::Eye(facing) => {
            state.block() == frame
                && state.get("eye") == Some("true")
                && state.get("facing") == Some(facing_name(facing))
        }
    }
}

/// One ring's match: the corner `find` kept, and the `(forwards, up)` frame it read the pattern in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndRing {
    pub front_top_left: BlockPos,
    pub forwards: Direction,
    pub up: Direction,
}

/// `BlockPattern.matches @0-96`: every non-`'?'` glyph's cell, in the order `i` then `j`.
fn end_portal_matches(world: &impl WorldMut, frame: BlockId, origin: BlockPos, forwards: Direction, up: Direction) -> bool {
    for i in 0..END_PORTAL_PATTERN[0].len() as i32 {
        for j in 0..END_PORTAL_PATTERN.len() as i32 {
            let glyph = end_portal_glyph(i, j);
            if glyph == FrameGlyph::Any {
                continue;
            }
            if !glyph_holds(world.cell(pattern_cell(origin, forwards, up, i, j, 0)), frame, glyph) {
                return false;
            }
        }
    }
    true
}

/// `BlockPattern.find @0-186`: the first ring whose twelve frames are whole, scanned
/// `x`, then `y`, then `z` up from `clicked` and, at each cell, `forwards` then `up` over
/// `Direction.values()`. The scan box is `betweenClosed(pos, pos.offset(max - 1))` — `pos` to
/// `pos + 4` on every axis, since `betweenClosed` only orders the two corners — so a ring can only be
/// found from a cell at or before its `frontTopLeft` corner. That is the whole of why a ring built
/// outward never opens: its corner sits one cell *before* the frame that was clicked, so `find` never
/// reaches it (26.2, checked by reflection: an outward ring answers no match while the inward one
/// answers `frontTopLeft = hole.offset(3, 0, 3)`, `down`, `south`).
pub fn find_end_portal(world: &impl WorldMut, clicked: BlockPos) -> Option<EndRing> {
    let frame = BlockId::of("end_portal_frame");
    let span = END_PORTAL_PATTERN.len() as i32 - 1;
    for x in clicked[0]..=clicked[0] + span {
        for y in clicked[1]..=clicked[1] + span {
            for z in clicked[2]..=clicked[2] + span {
                let origin = [x, y, z];
                for forwards in Direction::ALL {
                    for up in Direction::ALL {
                        if up == forwards || up == forwards.opposite() {
                            continue;
                        }
                        if end_portal_matches(world, frame, origin, forwards, up) {
                            return Some(EndRing { front_top_left: origin, forwards, up });
                        }
                    }
                }
            }
        }
    }
    None
}

/// `EnderEyeItem.useOn @136-149`: `frontTopLeft.offset(-3, 0, -3)`, then `offset(i, 0, j)` for
/// `i, j ∈ 0..3` — the nine cells of the hole, `i` outer and `j` inner, as the jar writes them.
pub fn end_portal_cells(ring: &EndRing) -> [BlockPos; 9] {
    let [x, y, z] = ring.front_top_left;
    std::array::from_fn(|n| [x - 3 + (n / 3) as i32, y, z - 3 + (n % 3) as i32])
}

/// `EnderEyeItem.useOn @169-203`: each hole cell destroyed with its drop and set to `end_portal` at
/// flag 2; the drop is the caller's, as it is for the platform. Returns the cells written.
pub fn fill_end_portal(world: &mut impl WorldMut, ring: &EndRing) -> [BlockPos; 9] {
    let cells = end_portal_cells(ring);
    let portal = BlockId::of("end_portal").default_state();
    for at in cells {
        world.set_flags(at, portal, 2);
    }
    cells
}

/// `EnderEyeItem.useOn @17-235`: the click that charges the twelfth frame. `None` when the click is
/// not a frame without its eye (the jar's `PASS`) or the ring still has a gap (`match == null`); the
/// nine cells otherwise.
pub fn eye_opens_portal(world: &mut impl WorldMut, clicked: BlockPos) -> Option<[BlockPos; 9]> {
    let state = world.cell(clicked);
    if state.block() != BlockId::of("end_portal_frame") || state.get("eye") == Some("true") {
        return None;
    }
    world.set_flags(clicked, state.with_bool("eye", true), 2);
    let ring = find_end_portal(world, clicked)?;
    Some(fill_end_portal(world, &ring))
}

/// The inverse of [`end_portal_cells`], and the only placement the pattern can match: the twelve cells
/// a ring's hole at `base` needs, in the pattern's own order (`j` the row, `i` the column), each with
/// the `FACING` its glyph names. Inward, every one: north on the ring's high-Z edge, south on its low-Z
/// edge, west on its high-X edge, east on its low-X edge.
pub fn ring_frames(base: BlockPos) -> [(BlockPos, Direction); 12] {
    let origin = [base[0] + 3, base[1], base[2] + 3];
    let mut out = [([0, 0, 0], Direction::North); 12];
    let mut n = 0;
    for j in 0..END_PORTAL_PATTERN.len() as i32 {
        for i in 0..END_PORTAL_PATTERN[0].len() as i32 {
            if let FrameGlyph::Eye(facing) = end_portal_glyph(i, j) {
                out[n] = (pattern_cell(origin, Direction::Down, Direction::South, i, j, 0), facing);
                n += 1;
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// `BlockUtil.getLargestRectangleAround`: the frame read back out of the cells.
//
// `NetherPortalBlock.getExitPortal` (26.2, `@33-91`) turns the record the POI search kept into the
// rectangle the crossing needs:
//
//   rect = BlockUtil.getLargestRectangleAround(
//              record, recordState.getValue(HORIZONTAL_AXIS), 21,
//              Direction.Axis.Y, 21,
//              pos -> level.getBlockState(pos) == recordState);   // the same state, by identity
//
// and `getDimensionTransitionFromExit` (`@0-67`) does the same for the entry cell, using the state
// the body stands in. Before this, `exit_portal` took that rectangle from the caller, so the law
// could not find an existing portal on its own.
// ---------------------------------------------------------------------------

/// Both call sites pass `bipush 21` per axis: `getExitPortal @54-59`, `getDimensionTransitionFromExit @37-42`.
pub const FRAME_LIMIT: i32 = 21;

/// `BlockUtil.IntBounds`: an inclusive run of offsets along one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IntBounds {
    min: i32,
    max: i32,
}

/// `BlockUtil.getLimit`: how many cells `dir` away satisfy `held`, at most `limit`.
fn get_limit(held: &impl Fn(BlockPos) -> bool, from: BlockPos, dir: Direction, limit: i32) -> i32 {
    (1..=limit).take_while(|n| held(dir.relative_by(from, *n))).count() as i32
}

/// `BlockUtil.getMaxRectangleLocation`: the largest rectangle in a histogram, by a stack scan.
/// Returns its inclusive bar range and its height, exactly as the jar's `Pair<IntBounds,Integer>`.
fn max_rectangle_location(heights: &[i32]) -> (IntBounds, i32) {
    let (mut best_start, mut best_end, mut best_height) = (0, 0, 0);
    let mut stack: Vec<usize> = vec![0];
    for i in 1..=heights.len() {
        let h = if i == heights.len() { 0 } else { heights[i] };
        while let Some(&top_index) = stack.last() {
            let top = heights[top_index];
            if h >= top {
                stack.push(i);
                break;
            }
            stack.pop();
            let start = stack.last().map_or(0, |&t| t as i32 + 1);
            if top * (i as i32 - start) > best_height * (best_end - best_start) {
                best_end = i as i32;
                best_start = start;
                best_height = top;
            }
        }
        if stack.is_empty() {
            stack.push(i);
        }
    }
    (IntBounds { min: best_start, max: best_end - 1 }, best_height)
}

/// `BlockUtil.getLargestRectangleAround`: the largest `axis1` x `axis2` rectangle of held cells
/// around `pos`, each axis searched at most `limit` cells either way. The sizes come back along
/// `axis1` and `axis2`; `min_corner` is the rectangle's low corner on both.
pub fn largest_rectangle_around(
    world: &impl WorldMut,
    pos: BlockPos,
    axis1: Direction,
    limit1: i32,
    axis2: Direction,
    limit2: i32,
    held: impl Fn(StateId) -> bool,
) -> FoundRectangle {
    let held = |p: BlockPos| held(world.cell(p));
    let (neg1, neg2) = (axis1.opposite(), axis2.opposite());
    // One column of the histogram: the run held either way from `at`, each side capped by the
    // column nearer to `pos`.
    let run = |at: BlockPos, cap: IntBounds| IntBounds {
        min: get_limit(&held, at, neg2, cap.min),
        max: get_limit(&held, at, axis2, cap.max),
    };
    let (back1, fore1) = (get_limit(&held, pos, neg1, limit1), get_limit(&held, pos, axis1, limit1));
    let base = back1 as usize;
    let mut bounds = vec![IntBounds { min: 0, max: 0 }; base + 1 + fore1 as usize];
    bounds[base] = run(pos, IntBounds { min: limit2, max: limit2 });
    let min_min = bounds[base].min;
    // Both legs are this one walk: away from `pos` on `axis1`, each column capped by its neighbour.
    for (dir, step) in [(neg1, -1i32), (axis1, 1)] {
        let leg = if step < 0 { back1 } else { fore1 };
        for i in 1..=leg {
            let at = dir.relative_by(pos, i);
            let previous = bounds[(base as i32 + step * (i - 1)) as usize];
            bounds[(base as i32 + step * i) as usize] = run(at, previous);
        }
    }
    let (mut best_min, mut best_at, mut best_along, mut best_across) = (0, 0, 0, 0);
    let mut heights = vec![0i32; bounds.len()];
    for at in (0..=min_min).rev() {
        for (j, b) in bounds.iter().enumerate() {
            let low = min_min - b.min;
            let high = min_min + b.max;
            heights[j] = if at >= low && at <= high { high + 1 - at } else { 0 };
        }
        let (span, height) = max_rectangle_location(&heights);
        let along = span.max + 1 - span.min;
        if along * height > best_along * best_across {
            best_min = span.min;
            best_at = at;
            best_along = along;
            best_across = height;
        }
    }
    FoundRectangle {
        min_corner: axis2.relative_by(axis1.relative_by(pos, best_min - base as i32), best_at - min_min),
        axis1_size: best_along,
        axis2_size: best_across,
    }
}

/// `NetherPortalBlock.getExitPortal`'s read-back at one cell: the portal state the cell holds, its
/// `HORIZONTAL_AXIS`, and the rectangle of cells holding that very state (`HORIZONTAL_AXIS` x `Y`,
/// `FRAME_LIMIT` either way). `None` when the cell is not a nether portal, which is what the jar's
/// `getBlockState(...).getValue(HORIZONTAL_AXIS)` refuses to answer.
pub fn frame_at(world: &impl WorldMut, pos: BlockPos) -> Option<(FoundRectangle, PortalAxis)> {
    let state = world.cell(pos);
    let axis = PortalAxis::of_name(state.get("axis")?)?;
    let rect = largest_rectangle_around(world, pos, axis.along(), FRAME_LIMIT, Direction::Up, FRAME_LIMIT, |c| c == state);
    (rect.axis1_size > 0 && rect.axis2_size > 0).then_some((rect, axis))
}

/// `BlockUtil.FoundRectangle` chosen by `NetherPortalBlock.getExitPortal`: the closest record the
/// cells still hold, or the frame `createPortal` builds when there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitPortal {
    /// The record the search kept (`PortalForcer.findClosestPortalPosition`), if the world holds one.
    pub found: Option<BlockPos>,
    /// The exit frame, or `None` for a spectator in 26.2 (`getExitPortal` skips the build).
    pub frame: Option<FoundRectangle>,
    /// The frame's axis: the state's own `HORIZONTAL_AXIS` when one was read back, else the request's.
    pub axis: PortalAxis,
}

/// `NetherPortalBlock.getExitPortal`: an existing portal wins, its rectangle read back out of the
/// cells by `frame_at` and no block written; with none, `createPortal` builds one and writes it.
pub fn exit_portal(
    world: &mut impl WorldMut,
    destination: BlockPos,
    axis: PortalAxis,
    is_nether: bool,
    candidates: &[BlockPos],
    spectator: bool,
) -> ExitPortal {
    let found = portal::find_closest_portal_position(world, destination, is_nether, candidates);
    match found {
        Some(at) => match frame_at(world, at) {
            Some((frame, axis)) => ExitPortal { found, frame: Some(frame), axis },
            None => ExitPortal { found, frame: None, axis },
        },
        None => ExitPortal {
            found,
            frame: portal::nether_exit(world, None, destination, axis, spectator),
            axis,
        },
    }
}

/// `NetherPortalBlock.createDimensionTransition`: the body's place in the entry frame mapped into the
/// exit frame, plus the axis rotation. `body` is `Entity.getDimensions()` as `(width, height)` — a
/// player is `0.6 x 1.8`. The three rules are `portal.rs`'s; the jar runs them in this order
/// (`getRelativePortalPosition`, then `createDimensionTransition`, then `calculateAbsolute`).
pub fn cross(
    entry: FoundRectangle,
    entry_axis: PortalAxis,
    exit: FoundRectangle,
    exit_axis: PortalAxis,
    body: (f32, f32),
    from: PortalTransit,
) -> PortalTransit {
    let (width, height) = body;
    let rel = portal::relative_position(entry, entry_axis, from.position, width, height);
    let to = portal::exit_position(exit, exit_axis, rel, width, height);
    portal::transit(from, entry_axis, exit_axis, to)
}

/// What one crossing did, so a witness reads every step rather than only the body's new position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    pub entry: FoundRectangle,
    pub entry_axis: PortalAxis,
    pub exit: FoundRectangle,
    pub exit_axis: PortalAxis,
    /// The record the search kept, if it kept one (`getExitPortal`'s `Optional<BlockPos>`).
    pub found: Option<BlockPos>,
    pub landed: PortalTransit,
}

/// The portal step, start to finish, on whatever world it is handed: the body stands in the frame at
/// `entry`; `getExitPortal` finds the closest portal within the search radius or builds one at
/// `destination`; `getDimensionTransitionFromExit` maps the body in. Both rectangles come out of the
/// cells, so no caller supplies a frame shape. `None` when the entry cell is not a portal frame or no
/// frame could be found or built.
pub fn cross_portal(
    world: &mut impl WorldMut,
    entry: BlockPos,
    destination: BlockPos,
    is_nether: bool,
    candidates: &[BlockPos],
    body: (f32, f32),
    from: PortalTransit,
) -> Option<Crossing> {
    let (entry_rect, entry_axis) = frame_at(world, entry)?;
    let exit = exit_portal(world, destination, entry_axis, is_nether, candidates, false);
    let frame = exit.frame?;
    Some(Crossing {
        entry: entry_rect,
        entry_axis,
        exit: frame,
        exit_axis: exit.axis,
        found: exit.found,
        landed: cross(entry_rect, entry_axis, frame, exit.axis, body, from),
    })
}

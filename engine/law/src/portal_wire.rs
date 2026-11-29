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

use crate::basis::cell::{StateId, WorldMut};
use crate::portal::{
    self, DimensionHeightBounds, FoundRectangle, PortalAxis, PortalTransit,
};
use crate::BlockPos;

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

/// `BlockUtil.FoundRectangle` chosen by `NetherPortalBlock.getExitPortal`: the closest record the
/// cells still hold, or the frame `createPortal` builds when there is none.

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

/// `Direction.get(AxisDirection.NEGATIVE, axis)` for the three axes, as the step it moves by.
pub const AXIS_X: [i32; 3] = [1, 0, 0];
pub const AXIS_Y: [i32; 3] = [0, 1, 0];
pub const AXIS_Z: [i32; 3] = [0, 0, 1];

/// `BlockUtil.IntBounds`: an inclusive run of offsets along one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IntBounds {
    min: i32,
    max: i32,
}

/// `BlockUtil.getLimit`: how many cells `dir` away satisfy `held`, at most `limit`.
fn get_limit(held: &impl Fn(BlockPos) -> bool, from: BlockPos, dir: [i32; 3], limit: i32) -> i32 {
    let mut n = 0;
    while n < limit {
        let at = [from[0] + dir[0] * (n + 1), from[1] + dir[1] * (n + 1), from[2] + dir[2] * (n + 1)];
        if !held(at) {
            break;
        }
        n += 1;
    }
    n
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
    axis1: [i32; 3],
    limit1: i32,
    axis2: [i32; 3],
    limit2: i32,
    held: impl Fn(StateId) -> bool,
) -> FoundRectangle {
    let held = |p: BlockPos| held(world.cell(p));
    let neg1 = [-axis1[0], -axis1[1], -axis1[2]];
    let neg2 = [-axis2[0], -axis2[1], -axis2[2]];
    let step = |p: BlockPos, dir: [i32; 3], n: i32| {
        [p[0] + dir[0] * n, p[1] + dir[1] * n, p[2] + dir[2] * n]
    };
    let back1 = get_limit(&held, pos, neg1, limit1);
    let fore1 = get_limit(&held, pos, axis1, limit1);
    let base = back1 as usize;
    let mut bounds = vec![IntBounds { min: 0, max: 0 }; base + 1 + fore1 as usize];
    bounds[base] = IntBounds {
        min: get_limit(&held, pos, neg2, limit2),
        max: get_limit(&held, pos, axis2, limit2),
    };
    let min_min = bounds[base].min;
    for i in 1..=back1 as usize {
        let previous = bounds[base - i + 1];
        let at = step(pos, neg1, i as i32);
        bounds[base - i] = IntBounds {
            min: get_limit(&held, at, neg2, previous.min),
            max: get_limit(&held, at, axis2, previous.max),
        };
    }
    for i in 1..=fore1 as usize {
        let previous = bounds[base + i - 1];
        let at = step(pos, axis1, i as i32);
        bounds[base + i] = IntBounds {
            min: get_limit(&held, at, neg2, previous.min),
            max: get_limit(&held, at, axis2, previous.max),
        };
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
        min_corner: step(step(pos, axis1, best_min - base as i32), axis2, best_at - min_min),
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
    let axis = match state.get("axis") {
        Some("x") => PortalAxis::X,
        Some("z") => PortalAxis::Z,
        _ => return None,
    };
    let along = if axis == PortalAxis::X { AXIS_X } else { AXIS_Z };
    let rect = largest_rectangle_around(world, pos, along, FRAME_LIMIT, AXIS_Y, FRAME_LIMIT, |c| c == state);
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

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitPortal {
    /// The record the search kept (`PortalForcer.findClosestPortalPosition`), if the world holds one.
    pub found: Option<BlockPos>,
    /// The exit frame, or `None` for a spectator in 26.2 (`getExitPortal` skips the build).
    pub frame: Option<FoundRectangle>,
}

/// `NetherPortalBlock.getExitPortal`: an existing portal wins and no block is written; with none,
/// `createPortal` builds one and writes it into the world.
///
/// `existing_frame` reads the occupied rectangle back out of the cells at the found record — that is
/// `BlockUtil.getLargestRectangleAround`, which the law does not port yet, so the caller supplies it
/// rather than this file inventing a frame shape.
pub fn exit_portal(
    world: &mut impl WorldMut,
    destination: BlockPos,
    axis: PortalAxis,
    is_nether: bool,
    candidates: &[BlockPos],
    existing_frame: impl FnOnce(BlockPos) -> FoundRectangle,
    spectator: bool,
) -> ExitPortal {
    let found = portal::find_closest_portal_position(world, destination, is_nether, candidates);
    let frame = match found {
        Some(at) => Some(existing_frame(at)),
        None => portal::nether_exit(world, None, destination, axis, spectator),
    };
    ExitPortal { found, frame }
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

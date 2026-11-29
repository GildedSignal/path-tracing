//! Light as a plane: every cell carries two derived levels — the sky's and a source's — and an
//! edit re-derives only the balls of radius `MAX` around it.
//!
//! The recurrence, read from `server-26.2.jar`:
//! * a step *into* a cell costs `Math.max(1, state.getLightDampening())`
//!   (`LightEngine.getOpacity @0-8`): air costs one, an opaque cell fifteen;
//! * a face that occludes `return 16` (`LightEngine.getLightDampeningInto @62-71`), above `MAX`, so
//!   no level can pay the step: an opaque cell neither gives nor takes light. `16` and a dampening
//!   of `15` agree at every level `<= MAX`, which is why the plane needs no shapes;
//! * the sky's own level is `15` — `SkyLightEngine.isSourceLevel @1-7` answers `level == 15` — and a
//!   column is open from `ChunkSkyLightSources.getLowestSourceY` upward
//!   (`SkyLightEngine.getLowestSourceY @0-34`), so the sky is a column's top, not a cell's block;
//! * a cell's brightness is `LevelReader.getMaxLocalRawBrightness(pos) @0-13`, the same query with
//!   the level's `getSkyDarken()`, `max(block, sky - darken)`.
//!
//! The certificate. A path of length `k` delivers at most `MAX - k`, and `k = MAX` delivers nothing,
//! so an edit at `pos` can only change cells within `RADIUS = MAX` of it: at most
//! `cells_in_ball(MAX) = 4991` cells are written. A cell's level is a function of the sources within
//! `MAX` of *it*, so the ball of `READ_RADIUS = 2 * MAX` around `pos` holds every input: the work is
//! `cells_in_ball(2 * MAX) = 37881` reads plus `4991` writes per channel — `85744` for both, and the
//! number names no world. Nothing is read from an earlier derivation, so an answer never depends on
//! the order the plane was built in: a reader relights its own cell and is done.
//!
//! What a cell is to light is two numbers, never a class: `BlockState.getLightDampening` and
//! `BlockState.getLightEmission` (`LightEngine.hasDifferentLightProperties @8-48` compares exactly
//! those two, plus a shape flag this plane does not model).

use crate::BlockPos;
use std::collections::{BinaryHeap, HashMap};

/// `SkyLightEngine.isSourceLevel @1-7`: the highest level, `15`, is a source of its own.
pub const MAX: u8 = 15;
/// `LightEngine.getLightDampeningInto @69`: a face that occludes returns `16`, one above `MAX`.
pub const OPAQUE: u8 = 16;
/// The falloff: an edit moves cells up to `MAX - 1` away, and `MAX` delivers nothing.
pub const RADIUS: i32 = MAX as i32;
/// The inputs of one cell: a level-`MAX` source reaches `MAX - 1` cells, so `2 * MAX` holds them.
pub const READ_RADIUS: i32 = 2 * MAX as i32;

const NEIGHBOURS: [BlockPos; 6] = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0], [0, -1, 0]];

/// The two numbers a cell carries for light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Optics {
    pub dampening: u8,
    pub emission: u8,
}

impl Optics {
    pub const AIR: Self = Self { dampening: 0, emission: 0 };

    /// An opaque state: dampening `MAX`.
    pub const fn opaque() -> Self {
        Self { dampening: MAX, emission: 0 }
    }

    /// A source in otherwise clear air: a torch-like cell.
    pub const fn source(emission: u8) -> Self {
        Self { dampening: 0, emission }
    }

    /// `LightEngine.getOpacity @0-8`: `Math.max(1, state.getLightDampening())`.
    pub const fn decay(self) -> u8 {
        if self.dampening < 1 { 1 } else { self.dampening }
    }

    /// `ChunkSkyLightSources.isEdgeOccluded @0-8`: `state.getLightDampening() != 0` ends a column's
    /// sky. Not `Level.getHeight(MOTION_BLOCKING)`, which this crate also names `column_top`: glass
    /// blocks motion and carries no dampening, so the sky passes it where a motion height stops, and
    /// water carries dampening `1`, so it stops the sky — the two are one name for two predicates.
    pub const fn blocks_sky(self) -> bool { self.dampening > 0 }

    /// `BlockState.getLightEmission`, clamped to what a level can carry.
    pub const fn level(self) -> u8 {
        if self.emission > MAX { MAX } else { self.emission }
    }
}

/// The cells within `radius` of a cell, counted: `(4r^3 + 6r^2 + 8r)/3 + 1`, an octahedral number.
pub const fn cells_in_ball(radius: i32) -> usize {
    let r = radius as usize;
    (4 * r * r * r + 6 * r * r + 8 * r) / 3 + 1
}

/// `|a - b|_1`.
pub fn distance(a: BlockPos, b: BlockPos) -> i32 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
}

/// The two channels a cell carries: the sky's, which a column seeds, and the block lights'.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Channel {
    Sky,
    Block,
}

/// What the plane needs from a world: a cell's optics, and where its column's sky stops. Not a
/// block, not a shape, not a neighbour of a state.
pub trait Cells {
    fn optics(&self, pos: BlockPos) -> Optics;
    /// `SkyLightEngine.getLowestSourceY @0-34`: the lowest `y` whose sky is still `MAX`, which
    /// `ChunkSkyLightSources` keeps as the first cell with a dampening above it — the sky's column,
    /// not `WorldMut::column_top`'s motion height.
    fn column_top(&self, x: i32, z: i32) -> i32;
}

/// What a reader asks the plane: how bright a cell is, and what it does to light. `Plane` is the
/// one implementation a world has; a witness that states its own numbers implements it for the two
/// cells its row names, and a reader cannot tell the difference, which is the point.
pub trait Brightness {
    /// `LevelReader.getMaxLocalRawBrightness(pos, sky_darken)`: `max(block, sky - sky_darken)`,
    /// and with `0` a crop's `getRawBrightness(pos, 0)`.
    fn brightness(&self, pos: BlockPos, sky_darken: i32) -> u8;
    /// `Level.getBrightness(LightLayer, pos)`.
    fn level(&self, channel: Channel, pos: BlockPos) -> u8;
    /// `BlockState.getLightDampening` of the cell: ice 1, snow 0, stone 15.
    fn dampening(&self, pos: BlockPos) -> u8;
}

/// What a derivation cost: the ball it rewrote, the ball it read, and the cells it touched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cost {
    pub radius: i32,
    pub read: usize,
    pub cells: usize,
}

/// The plane: the levels that are not the sky's own, held per channel.
pub struct Plane<W: Cells> {
    world: W,
    sky: HashMap<BlockPos, u8>,
    block: HashMap<BlockPos, u8>,
}

impl<W: Cells> Plane<W> {
    /// A plane knows its world and derives nothing: the open sky is a column's answer, and a cell
    /// below a top is dark until a derivation reaches it.
    pub fn new(world: W) -> Self {
        Self { world, sky: HashMap::new(), block: HashMap::new() }
    }

    pub fn world(&self) -> &W { &self.world }

    /// `Level.getBrightness(LightLayer, pos)`: the one query growth, fire and a sensor make.
    pub fn level(&self, channel: Channel, pos: BlockPos) -> u8 {
        match channel {
            // `SkyLightEngine.isSourceLevel`: a cell at or above its column's top is a source.
            Channel::Sky if pos[1] >= self.world.column_top(pos[0], pos[2]) => MAX,
            Channel::Sky => self.sky.get(&pos).copied().unwrap_or(0),
            Channel::Block => self.block.get(&pos).copied().unwrap_or(0),
        }
    }

    /// `LevelReader.getMaxLocalRawBrightness(pos) @0-13`: the same query with the level's
    /// `getSkyDarken()`, `max(block, sky - darken)`; a clear noon is `0`, a night `11`.
    pub fn brightness(&self, pos: BlockPos, sky_darken: i32) -> u8 {
        let sky = (self.level(Channel::Sky, pos) as i32 - sky_darken).max(0) as u8;
        self.level(Channel::Block, pos).max(sky)
    }

    /// An edit happened at `pos`, or a reader asks about it for the first time: both derive the same
    /// balls, and neither looks at what an earlier derivation left behind.
    pub fn relight(&mut self, pos: BlockPos) -> Cost {
        let sky = self.derive(Channel::Sky, pos);
        let block = self.derive(Channel::Block, pos);
        Cost { radius: RADIUS, read: 2 * cells_in_ball(READ_RADIUS), cells: sky + block }
    }

    /// One channel: relax the read ball from the world's own sources, then commit the change ball.
    fn derive(&mut self, channel: Channel, pos: BlockPos) -> usize {
        let read = ball(pos, READ_RADIUS);
        let mut derived: HashMap<BlockPos, u8> = HashMap::new();
        let mut heap: BinaryHeap<(u8, BlockPos)> = BinaryHeap::new();
        for cell in &read {
            match channel {
                // A shadow is lit from its edge: an open cell seeds only where a cell below its top
                // stands beside it, so the heap holds the rim and never the sky's whole read ball.
                Channel::Sky if !self.open(*cell) => {
                    for step in NEIGHBOURS {
                        let next = [cell[0] + step[0], cell[1] + step[1], cell[2] + step[2]];
                        if distance(next, pos) <= READ_RADIUS && self.open(next) {
                            derived.insert(next, MAX);
                            heap.push((MAX, next));
                        }
                    }
                }
                Channel::Sky => {}
                Channel::Block => {
                    let level = self.world.optics(*cell).level();
                    if level > 0 {
                        derived.insert(*cell, level);
                        heap.push((level, *cell));
                    }
                }
            }
        }
        while let Some((level, cell)) = heap.pop() {
            if level < derived.get(&cell).copied().unwrap_or(0) {
                continue;
            }
            for step in NEIGHBOURS {
                let next = [cell[0] + step[0], cell[1] + step[1], cell[2] + step[2]];
                if distance(next, pos) > READ_RADIUS {
                    continue;
                }
                let into = level.saturating_sub(self.world.optics(next).decay());
                if into > derived.get(&next).copied().unwrap_or(0) {
                    derived.insert(next, into);
                    heap.push((into, next));
                }
            }
        }
        let change = ball(pos, RADIUS);
        for cell in &change {
            let level = derived.get(cell).copied().unwrap_or(0);
            self.write(channel, *cell, level);
        }
        read.len() + change.len()
    }

    /// `SkyLightEngine.isSourceLevel`: a cell at or above its column's top is a source.
    fn open(&self, pos: BlockPos) -> bool {
        pos[1] >= self.world.column_top(pos[0], pos[2])
    }

    fn store(&mut self, channel: Channel) -> &mut HashMap<BlockPos, u8> {
        match channel {
            Channel::Sky => &mut self.sky,
            Channel::Block => &mut self.block,
        }
    }

    /// Only a cell that is below its column and lit is stored: an open cell's sky is its column's
    /// and a dark cell is the map's absence, so a query never pays for what it already knows.
    fn write(&mut self, channel: Channel, pos: BlockPos, level: u8) {
        let open = channel == Channel::Sky && pos[1] >= self.world.column_top(pos[0], pos[2]);
        let stored = if open || level == 0 { None } else { Some(level) };
        match stored {
            Some(level) => {
                self.store(channel).insert(pos, level);
            }
            None => {
                self.store(channel).remove(&pos);
            }
        }
    }
}

impl<W: Cells> Brightness for Plane<W> {
    fn brightness(&self, pos: BlockPos, sky_darken: i32) -> u8 {
        Plane::brightness(self, pos, sky_darken)
    }

    fn level(&self, channel: Channel, pos: BlockPos) -> u8 {
        Plane::level(self, channel, pos)
    }

    fn dampening(&self, pos: BlockPos) -> u8 {
        self.world.optics(pos).dampening
    }
}

/// The cells within `radius` of `pos`, in a fixed order: the plane's unit of work.
pub fn ball(pos: BlockPos, radius: i32) -> Vec<BlockPos> {
    let mut cells = Vec::with_capacity(cells_in_ball(radius));
    for dy in -radius..=radius {
        let rest = radius - dy.abs();
        for dx in -rest..=rest {
            let left = rest - dx.abs();
            for dz in -left..=left {
                cells.push([pos[0] + dx, pos[1] + dy, pos[2] + dz]);
            }
        }
    }
    cells
}

/// The cells at exactly `radius`: the boundary of a ball.
pub fn shell(pos: BlockPos, radius: i32) -> Vec<BlockPos> {
    ball(pos, radius).into_iter().filter(|cell| distance(*cell, pos) == radius).collect()
}

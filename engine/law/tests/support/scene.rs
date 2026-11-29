//! A witness's world: the cells a row's edits changed, and the column tops they imply. It answers
//! `light::Cells` — a cell's two light numbers, and where its column's sky stops — and nothing else,
//! which is all a plane asks of a world.

use law::light::{Cells, Optics};
use law::BlockPos;
use std::collections::HashMap;

/// A world's bottom: a column with no block is open all the way down.
pub const FLOOR: i32 = -64;

pub struct Scene {
    cells: HashMap<BlockPos, Optics>,
    tops: HashMap<(i32, i32), i32>,
}

impl Scene {
    /// The scene a list of edits builds: every cell it names, and the top each column implies.
    pub fn of(cells: &[(BlockPos, Optics)]) -> Self {
        let mut scene = Scene { cells: HashMap::new(), tops: HashMap::new() };
        for (pos, optics) in cells {
            scene.cells.insert(*pos, *optics);
            if optics.blocks_sky() {
                let top = scene.tops.entry((pos[0], pos[2])).or_insert(FLOOR);
                *top = (*top).max(pos[1] + 1);
            }
        }
        scene
    }

    /// A filled box of one optic: the shape most rows need (a roof, a wall, a floor).
    pub fn boxed(x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, optics: Optics) -> Vec<(BlockPos, Optics)> {
        let mut cells = Vec::new();
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    cells.push(([x, y, z], optics));
                }
            }
        }
        cells
    }
}

impl Cells for Scene {
    fn optics(&self, pos: BlockPos) -> Optics {
        self.cells.get(&pos).copied().unwrap_or(Optics::AIR)
    }

    fn column_top(&self, x: i32, z: i32) -> i32 {
        self.tops.get(&(x, z)).copied().unwrap_or(FLOOR)
    }
}

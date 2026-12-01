//! A neighbour update is a **`cell` write, then that cell's six-neighbour stencil fired at radius
//! 1 and delay 0**: `Level.setBlock` reads the write's flags, the stencil runs in a declared
//! order, and a bounded count stops it. This file is that stencil and nothing per class -- every
//! rule that used to live here as its own function is a row of `cell` elsewhere:
//!
//! | rule | generator | parameters |
//! |---|---|---|
//! | a direction | `cell`'s lattice row | `step`, `opposite`, `axis` (one `ROW` table) |
//! | which neighbours fire | `cell` | [`update_flags`] (11 bits) |
//! | the order they fire in | `cell` | [`UPDATE_ORDER`], [`UPDATE_SHAPE_ORDER`] |
//! | what a `setBlock` does | `cell` | [`decide_update_or_destroy`] + the [`NeighborQueue`] cap |
//! | the wire's power | `cell` (a bounded field) | [`redstone_wire_target_strength`]: 15, weaken one |
//! | the wire's reads | `cell`'s reacts-to column | [`redstone_wire_side_signal`]: three offsets |
//! | a door's toggle | `cell` (an openable row) | [`powered_toggle_on_signal`], flag `CLIENTS` |
//! | a ladder's pop | `cell::SurviveRule::Attached` | `facing` -- **not here**; `WorldMut::can_survive` |
//!
//! The queue is the one thing in this file that is *not* a generator row, and that is the finding:
//! a cascade draining to its cap is what the calendar (`certificate::Wheel`) deletes. A periodic
//! machine -- two repeaters in a loop -- never settles, so the drain can only stop at
//! `DEFAULT_LIMIT`; a gait entry carries the period instead and owes zero wake-ups.
//!
//! `CollectingNeighborUpdater` bytecode and the port's two order dossiers:
//! - `lab/results/local-20261112-1251-1-6-port-update-order/dossier.md`
//! - `lab/results/local-20261114-1158-1-0-port-update-order/dossier.md`

use crate::{Axis, BlockPos};

/// Vanilla 3D block direction (`Direction.get3DDataValue`):
/// Down=0, Up=1, North=2, South=3, West=4, East=5.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Down = 0,
    Up = 1,
    North = 2,
    South = 3,
    West = 4,
    East = 5,
}

/// One row of the lattice, indexed by `Direction as usize` -- which *is* the direction's 3D data
/// value, so the index and the payload are one number. Every projection below reads a column, so
/// the six directions are stated once and no two projections can disagree; `from_3d_data` reads the
/// same rows, which is exactly vanilla's `BY_3D_DATA[abs(v % 6)]` because the six of them are the
/// whole table (`v & 7` is the port's period-8 mask, kept: for every `u8` the two agree, 6 reading
/// Down and 7 reading Up).
#[derive(Clone, Copy)]
struct Row {
    id: Direction,
    step: BlockPos,
    opposite: Direction,
    axis: Axis,
}

const ROW: [Row; 6] = [
    Row { id: Direction::Down, step: [0, -1, 0], opposite: Direction::Up, axis: Axis::Y },
    Row { id: Direction::Up, step: [0, 1, 0], opposite: Direction::Down, axis: Axis::Y },
    Row { id: Direction::North, step: [0, 0, -1], opposite: Direction::South, axis: Axis::Z },
    Row { id: Direction::South, step: [0, 0, 1], opposite: Direction::North, axis: Axis::Z },
    Row { id: Direction::West, step: [-1, 0, 0], opposite: Direction::East, axis: Axis::X },
    Row { id: Direction::East, step: [1, 0, 0], opposite: Direction::West, axis: Axis::X },
];

impl Direction {
    /// `Direction.values()` and `SignalGetter.hasNeighborSignal` scan order.
    pub const ALL: [Direction; 6] = [
        Direction::Down,
        Direction::Up,
        Direction::North,
        Direction::South,
        Direction::West,
        Direction::East,
    ];

    /// `Direction.Plane.HORIZONTAL`: North, East, South, West.
    pub const HORIZONTAL: [Direction; 4] = [
        Direction::North,
        Direction::East,
        Direction::South,
        Direction::West,
    ];

    #[inline]
    const fn row(self) -> Row {
        ROW[self as usize]
    }

    #[inline]
    pub const fn from_3d_data(v: u8) -> Self {
        ROW[(v & 7) as usize % 6].id
    }

    #[inline]
    pub const fn step(self) -> BlockPos {
        self.row().step
    }

    pub(crate) fn vector(self, length: f64) -> crate::Vec3 {
        let [x, y, z] = self.step();
        crate::Vec3::new(x as f64 * length, y as f64 * length, z as f64 * length)
    }

    #[inline]
    pub const fn opposite(self) -> Direction {
        self.row().opposite
    }

    #[inline]
    pub const fn axis(self) -> Axis {
        self.row().axis
    }

    /// Sign along `self.axis()`: `+1` for Up/South/East, `-1` for Down/North/West.
    #[inline]
    pub const fn axis_step(self) -> i32 {
        self.step()[self.axis() as usize]
    }

    #[inline]
    pub const fn is_horizontal(self) -> bool {
        !matches!(self.axis(), Axis::Y)
    }

    #[inline]
    pub const fn relative_by(self, [x, y, z]: BlockPos, n: i32) -> BlockPos {
        let [sx, sy, sz] = self.step();
        [x + sx * n, y + sy * n, z + sz * n]
    }
}

/// `NeighborUpdater.UPDATE_ORDER` (neighbor block updates): `{WEST, EAST, DOWN, UP, NORTH, SOUTH}`.
/// Differs from both `Direction::ALL` and `UPDATE_SHAPE_ORDER`.
pub const UPDATE_ORDER: [Direction; 6] = if cfg!(feature = "mutant-neighbor-order") {
    // `mutant-neighbor-order`: East before West, the two directions transposed.
    [Direction::East, Direction::West, Direction::Down, Direction::Up, Direction::North, Direction::South]
} else {
    [
        Direction::West,
        Direction::East,
        Direction::Down,
        Direction::Up,
        Direction::North,
        Direction::South,
    ]
};

/// `BlockBehaviour.UPDATE_SHAPE_ORDER` (neighbor shape updates): `{WEST, EAST, NORTH, SOUTH, DOWN, UP}`.
pub const UPDATE_SHAPE_ORDER: [Direction; 6] = [
    Direction::West,
    Direction::East,
    Direction::North,
    Direction::South,
    Direction::Down,
    Direction::Up,
];

/// `Block.UPDATE_*` bitflags and `Level.setBlock` propagation helpers.
pub mod update_flags {
    pub const NEIGHBORS: i32 = 1;
    pub const CLIENTS: i32 = 2;
    pub const INVISIBLE: i32 = 4;
    pub const IMMEDIATE: i32 = 8;
    pub const KNOWN_SHAPE: i32 = 16;
    pub const SUPPRESS_DROPS: i32 = 32;
    pub const MOVE_BY_PISTON: i32 = 64;
    pub const SKIP_SHAPE_UPDATE_ON_WIRE: i32 = 128;
    pub const SKIP_BLOCK_ENTITY_SIDEEFFECTS: i32 = 256;
    pub const SKIP_ON_PLACE: i32 = 512;

    pub const ALL: i32 = NEIGHBORS | CLIENTS;
    pub const ALL_IMMEDIATE: i32 = NEIGHBORS | CLIENTS | IMMEDIATE;
    pub const DEFAULT_LIMIT: i32 = 512;

    /// `LevelChunk.setBlockState @525`: server `onPlace` fires unless `SKIP_ON_PLACE` (512) is set.
    #[inline]
    pub const fn triggers_on_place(flags: i32) -> bool {
        (flags & SKIP_ON_PLACE) == 0
    }

    /// `Level.setBlock @140-153`: neighbor block updates fire iff `NEIGHBORS` (1) is set.
    #[inline]
    pub const fn triggers_neighbor_updates(flags: i32) -> bool {
        (flags & NEIGHBORS) != 0
    }

    /// `Level.setBlock @177-186`: shape phase fires iff `(flags & KNOWN_SHAPE) == 0 && limit > 0`.
    #[inline]
    pub const fn triggers_shape_updates(flags: i32, limit: i32) -> bool {
        (flags & KNOWN_SHAPE) == 0 && limit > 0
    }

    /// `Level.setBlock @190`: `flags & -34` (clears `NEIGHBORS` (1) and `SUPPRESS_DROPS` (32)).
    #[inline]
    pub const fn propagated_shape_flags(flags: i32) -> i32 {
        flags & -34
    }

    /// `NeighborUpdater.executeShapeUpdate @9-29`: skips shape update when targeting wire with flag 128.
    #[inline]
    pub const fn skip_shape_update_on_wire(flags: i32, current_is_wire: bool) -> bool {
        (flags & SKIP_SHAPE_UPDATE_ON_WIRE) != 0 && current_is_wire
    }
}

/// What `Block.updateOrDestroy(oldState, newState, level, pos, flags, recursionLeft)` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateOrDestroyAction {
    /// `@2`: `newState == oldState` -> no-op.
    NoOp,
    /// `@6-42`: `newState.isAir()` on server -> `Level.destroyBlock(pos, drop, null, recursionLeft)`.
    Destroy {
        drop_resources: bool,
        recursion_left: i32,
    },
    /// `@43-58`: non-air change -> `Level.setBlock(pos, newState, flags & -33, recursionLeft)`.
    SetBlock { flags: i32, recursion_left: i32 },
}

/// `Block.updateOrDestroy @53` (the write keeps `flags & -33`, clearing `SUPPRESS_DROPS`) and
/// `@24-39` (the drop happens iff `(flags & SUPPRESS_DROPS) == 0`).
#[inline]
pub const fn decide_update_or_destroy(
    changed: bool,
    new_is_air: bool,
    flags: i32,
    recursion_left: i32,
) -> UpdateOrDestroyAction {
    if !changed {
        return UpdateOrDestroyAction::NoOp;
    }
    if new_is_air {
        UpdateOrDestroyAction::Destroy {
            drop_resources: (flags & update_flags::SUPPRESS_DROPS) == 0,
            recursion_left,
        }
    } else {
        UpdateOrDestroyAction::SetBlock {
            flags: flags & -33,
            recursion_left,
        }
    }
}

/// One concrete dispatch popped by `CollectingNeighborUpdater` for execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateEvent<B: Copy> {
    Simple {
        pos: BlockPos,
        source_block: B,
        moved_by_piston: bool,
    },
    Shape {
        pos: BlockPos,
        direction: Direction,
        neighbor_pos: BlockPos,
        neighbor_state: B,
        flags: i32,
        recursion_left: i32,
    },
}

/// What a finished cascade reports: whether the cap stopped it, and the first cell it dropped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrainStats {
    pub overflowed: bool,
    pub first_skipped_pos: Option<BlockPos>,
}

#[derive(Clone, Copy, Debug)]
enum Pending<B: Copy> {
    One(UpdateEvent<B>),
    Around { center: BlockPos, source: B, remaining: u8 },
}

/// FIFO within a layer, depth first across layers. A six-neighbor update
/// consumes one queue slot and can be interrupted by a nested update.
#[derive(Clone, Debug)]
pub struct NeighborQueue<B: Copy> {
    stack: Vec<Pending<B>>,
    layer: Vec<Pending<B>>,
    added: i32,
    limit: i32,
    stats: DrainStats,
}

impl<B: Copy> Default for NeighborQueue<B> {
    fn default() -> Self {
        Self::new(0)
    }
}

impl<B: Copy> NeighborQueue<B> {
    pub fn new(limit: i32) -> Self {
        Self { stack: Vec::new(), layer: Vec::new(), added: 0, limit, stats: DrainStats::default() }
    }

    pub fn neighbor_changed(&mut self, pos: BlockPos, source_block: B, moved_by_piston: bool) {
        self.add(pos, Pending::One(UpdateEvent::Simple { pos, source_block, moved_by_piston }))
    }

    pub fn update_neighbors_except(&mut self, center: BlockPos, source: B, skip: Option<Direction>) {
        let mut remaining = 0b11_1111;
        if let Some(idx) = UPDATE_ORDER.iter().position(|&dir| Some(dir) == skip) {
            remaining ^= 1 << idx;
        }
        self.add(center, Pending::Around { center, source, remaining })
    }

    pub fn shape_update(
        &mut self, direction: Direction, neighbor_state: B, pos: BlockPos, neighbor_pos: BlockPos,
        flags: i32, recursion_left: i32,
    ) {
        self.add(pos, Pending::One(UpdateEvent::Shape {
            pos, direction, neighbor_pos, neighbor_state, flags, recursion_left,
        }))
    }

    /// The cap is the whole of `CollectingNeighborUpdater`'s limit: **every** add advances the
    /// count, a negative limit disables it, and the one add that would pass it is the first cell
    /// skipped (a count of causes, not of stored rows).
    fn add(&mut self, pos: BlockPos, pending: Pending<B>) {
        if self.limit < 0 || self.added < self.limit {
            self.layer.push(pending);
        } else if self.added == self.limit {
            self.stats.overflowed = true;
            self.stats.first_skipped_pos = Some(pos);
        }
        self.added += 1;
    }

    fn pop(&mut self) -> Option<UpdateEvent<B>> {
        self.stack.extend(self.layer.drain(..).rev());
        match self.stack.pop()? {
            Pending::One(event) => Some(event),
            Pending::Around { center, source, mut remaining } => {
                let dir = UPDATE_ORDER[remaining.trailing_zeros() as usize];
                remaining &= remaining - 1;
                if remaining != 0 {
                    self.stack.push(Pending::Around { center, source, remaining });
                }
                Some(UpdateEvent::Simple {
                    pos: dir.relative_by(center, 1), source_block: source, moved_by_piston: false,
                })
            }
        }
    }

    pub fn drain_with(
        &mut self,
        seed: impl FnOnce(&mut Self),
        mut handle: impl FnMut(&mut Self, UpdateEvent<B>),
    ) -> DrainStats {
        seed(self);
        while let Some(event) = self.pop() {
            handle(self, event);
        }
        self.added = 0;
        std::mem::take(&mut self.stats)
    }
}
/// `DefaultRedstoneWireEvaluator.calculateTargetStrength` + `RedstoneWireEvaluator.getIncomingWireSignal`:
/// `block_signal` = direct/strong power from non-wire neighbors,
/// `incoming_wire_signals` = wire `POWER` along the 4 horizontal directions (including conductor up-step/down-step).
/// One bounded field: the strongest cause wins, a wire weakens it by one, the bound is 15, and the
/// write carries `update_flags::CLIENTS`. Vanilla's short-circuit at 15 *is* the bound —
/// `max(s, w - 1).min(15)` is 15 for every `s >= 15` — so it needs no branch of its own.
#[inline]
pub fn redstone_wire_target_strength(block_signal: u8, incoming_wire_signals: [u8; 4]) -> u8 {
    let max_wire = incoming_wire_signals.into_iter().max().unwrap_or(0);
    // `mutant-wire-decay`: a wire weakens its neighbour's power by two, not one.
    let decay = if cfg!(feature = "mutant-wire-decay") { 2 } else { 1 };
    block_signal.max(max_wire.saturating_sub(decay)).min(15)
}

/// `RedstoneWireEvaluator.getIncomingWireSignal` for one horizontal direction:
/// - flat neighbor wire -> `flat_wire_power`
/// - step up (`neighbor_is_redstone_conductor && !above_is_redstone_conductor`) -> `up_wire_power`
/// - step down (`!neighbor_is_redstone_conductor`) -> `down_wire_power`
/// (takes max over applicable paths, since flat/below can both exist if non-conductor).
#[inline]
pub fn redstone_wire_side_signal(
    flat_wire_power: Option<u8>,
    neighbor_is_redstone_conductor: bool,
    above_is_redstone_conductor: bool,
    up_wire_power: Option<u8>,
    down_wire_power: Option<u8>,
) -> u8 {
    if let Some(p) = flat_wire_power {
        return p;
    }
    if neighbor_is_redstone_conductor {
        if !above_is_redstone_conductor {
            return up_wire_power.unwrap_or(0);
        }
        return 0;
    }
    down_wire_power.unwrap_or(0)
}

/// `DoorBlock` / `TrapDoorBlock` / `FenceGateBlock` `neighborChanged`:
/// toggles `(powered, open)` to `has_neighbor_signal` via `setBlock(..., update_flags::CLIENTS)` (flag 2)
/// whenever `has_neighbor_signal != current_powered`.
#[inline]
pub const fn powered_toggle_on_signal(
    current_powered: bool,
    has_neighbor_signal: bool,
) -> Option<(bool, i32)> {
    if has_neighbor_signal != current_powered {
        Some((has_neighbor_signal, update_flags::CLIENTS))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn direction_orders_match_26_2_bytecode() {
        // UPDATE_ORDER = {W, E, D, U, N, S} (NeighborUpdater.<clinit>)
        assert_eq!(
            UPDATE_ORDER,
            [
                Direction::West,
                Direction::East,
                Direction::Down,
                Direction::Up,
                Direction::North,
                Direction::South,
            ]
        );
        // UPDATE_SHAPE_ORDER = {W, E, N, S, D, U} (BlockBehaviour.<clinit>)
        assert_eq!(
            UPDATE_SHAPE_ORDER,
            [
                Direction::West,
                Direction::East,
                Direction::North,
                Direction::South,
                Direction::Down,
                Direction::Up,
            ]
        );
        // Direction.values() = {D, U, N, S, W, E}
        assert_eq!(
            Direction::ALL,
            [
                Direction::Down,
                Direction::Up,
                Direction::North,
                Direction::South,
                Direction::West,
                Direction::East,
            ]
        );
        // Mutant assertion: UPDATE_ORDER != UPDATE_SHAPE_ORDER
        assert_ne!(UPDATE_ORDER, UPDATE_SHAPE_ORDER);
    }

    #[test]
    fn set_block_flags_match_mojang_26_2() {
        assert!(update_flags::triggers_on_place(update_flags::ALL));
        assert!(!update_flags::triggers_on_place(update_flags::ALL | update_flags::SKIP_ON_PLACE));
        assert!(update_flags::triggers_neighbor_updates(update_flags::ALL));
        assert!(!update_flags::triggers_neighbor_updates(update_flags::CLIENTS));
        assert!(update_flags::triggers_shape_updates(update_flags::ALL, 512));
        assert!(!update_flags::triggers_shape_updates(update_flags::ALL | update_flags::KNOWN_SHAPE, 512));
        assert!(!update_flags::triggers_shape_updates(update_flags::ALL, 0));
        // flags & -34 clears bit 1 (NEIGHBORS) and bit 32 (SUPPRESS_DROPS).
        assert_eq!(update_flags::propagated_shape_flags(3 | 32), 2);
        assert_eq!(update_flags::propagated_shape_flags(11), 10);
        // updateOrDestroy clears bit 32 only.
        assert_eq!(
            decide_update_or_destroy(true, true, 3, 511),
            UpdateOrDestroyAction::Destroy {
                drop_resources: true,
                recursion_left: 511,
            }
        );
        assert_eq!(
            decide_update_or_destroy(true, true, 3 | update_flags::SUPPRESS_DROPS, 511),
            UpdateOrDestroyAction::Destroy {
                drop_resources: false,
                recursion_left: 511,
            }
        );
        assert!(update_flags::skip_shape_update_on_wire(
            update_flags::SKIP_SHAPE_UPDATE_ON_WIRE | update_flags::CLIENTS,
            true
        ));
    }

    /// Reproduces `local-20261112-1251-1-6-port-update-order` Witness:
    /// Lever -> 8 x RedstoneWire -> IronDoor (both halves), verifying depth-first UPDATE_ORDER
    /// fan-out, flag-2 writes, and final powers [15, 14, ..., 8] opening the door synchronously.
    #[test]
    fn redstone_lever_wire_iron_door_cascade() {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        enum Cell {
            Air,
            Stone,
            Lever { powered: bool },
            Wire { power: u8 },
            Door { open: bool },
        }

        let mut world: HashMap<BlockPos, Cell> = HashMap::new();
        for x in 0..=10 {
            world.insert([x, 0, 0], Cell::Stone);
        }
        world.insert([0, 1, 0], Cell::Lever { powered: false });
        for x in 1..=8 {
            world.insert([x, 1, 0], Cell::Wire { power: 0 });
        }
        world.insert([9, 1, 0], Cell::Door { open: false });
        world.insert([9, 2, 0], Cell::Door { open: false });

        let mut updater = NeighborQueue::new(100_000);
        let mut visited_order = Vec::new();
        let mut door_write_flags = Vec::new();
        let mut wire_write_flags = Vec::new();

        // Lever.pull: setBlock(lever, powered=true, 3) + updateNeighborsAt
        world.insert([0, 1, 0], Cell::Lever { powered: true });
        let stats = updater.drain_with(
            |q| {
                q.update_neighbors_except([0, 1, 0], 1u8, None);
            },
            |q, event| match event {
                UpdateEvent::Simple { pos, .. } => {
                    visited_order.push(pos);
                    match world.get(&pos).copied().unwrap_or(Cell::Air) {
                        Cell::Wire { power } => {
                            let lever_sig = if matches!(
                                world.get(&[pos[0] - 1, pos[1], pos[2]]),
                                Some(Cell::Lever { powered: true })
                            ) {
                                15
                            } else {
                                0
                            };
                            let mut incoming = [0u8; 4];
                            for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
                                let npos = dir.relative_by(pos, 1);
                                if let Some(Cell::Wire { power: np }) = world.get(&npos) {
                                    incoming[i] = *np;
                                }
                            }
                            let target = redstone_wire_target_strength(lever_sig, incoming);
                            if target != power {
                                world.insert(pos, Cell::Wire { power: target });
                                wire_write_flags.push(update_flags::CLIENTS);
                                // Wire HashSet fan-out over {pos} U {pos.relative(d)}
                                q.update_neighbors_except(pos, 2u8, None);
                                q.neighbor_changed(pos, 2u8, false);
                            }
                        }
                        Cell::Door { open } => {
                            let mut sig = false;
                            for check_pos in [[pos[0], 1, 0], [pos[0], 2, 0]] {
                                for dir in Direction::ALL {
                                    let npos = dir.relative_by(check_pos, 1);
                                    if matches!(world.get(&npos), Some(Cell::Wire { power }) if *power > 0) {
                                        sig = true;
                                    }
                                }
                            }
                            if let Some((new_state, flags)) = powered_toggle_on_signal(open, sig) {
                                world.insert([pos[0], 1, 0], Cell::Door { open: new_state });
                                world.insert([pos[0], 2, 0], Cell::Door { open: new_state });
                                door_write_flags.push(flags);
                            }
                        }
                        _ => {}
                    }
                }
                UpdateEvent::Shape { .. } => {}
            },
        );

        assert!(!stats.overflowed);
        // First 6 neighbors from lever follow UPDATE_ORDER = W, E (wire at [1,1,0]) before depth-first fanout
        assert_eq!(visited_order[0], [-1, 1, 0]); // West first
        assert_eq!(visited_order[1], [1, 1, 0]);  // East hits wire(1) -> triggers wire(1) fan-out before DOWN of lever!
        // Final wire powers [15, 14, 13, 12, 11, 10, 9, 8]
        for x in 1..=8 {
            assert_eq!(world.get(&[x, 1, 0]), Some(&Cell::Wire { power: (16 - x) as u8 }));
        }
        assert_eq!(world.get(&[9, 1, 0]), Some(&Cell::Door { open: true }));
        assert_eq!(world.get(&[9, 2, 0]), Some(&Cell::Door { open: true }));
        assert!(wire_write_flags.iter().all(|&f| f == update_flags::CLIENTS));
        assert!(door_write_flags.iter().all(|&f| f == update_flags::CLIENTS));
    }

    /// Reproduces `local-20261114-1158-1-0-port-update-order` support-loss pop + chain cap.
    #[test]
    fn ladder_support_loss_and_chain_cap() {
        let mut updater = NeighborQueue::new(1_000);
        let mut shape_order_seen = Vec::new();
        let mut shape_dir_seen = Vec::new();
        let mut ladder_popped = false;

        let stats = updater.drain_with(
            |q| {
                // Breaking stone wall at [0,64,0] with ladder on East face [1,64,0] facing East.
                let prop_flags = update_flags::propagated_shape_flags(update_flags::ALL);
                assert_eq!(prop_flags, update_flags::CLIENTS);
                for dir in UPDATE_SHAPE_ORDER {
                    let target = dir.relative_by([0, 64, 0], 1);
                    q.shape_update(dir.opposite(), 0u8, target, [0, 64, 0], prop_flags, 511);
                }
            },
            |_q, ev| {
                if let UpdateEvent::Shape { pos, direction, flags, recursion_left, .. } = ev {
                    shape_order_seen.push(pos);
                    shape_dir_seen.push(direction);
                    if pos == [1, 64, 0] {
                        // `LadderBlock.updateShape` pops the ladder when the change is on the side
                        // its `facing` hangs from: `direction` is the step from the ladder back to
                        // its support, i.e. `facing.opposite()`. The pop itself is `basis::cell`'s
                        // `SurviveRule::Attached`, asked by `WorldMut::can_survive`; what this pins
                        // is that the update arrives on that side, over all six rows.
                        assert_eq!(direction, Direction::West);
                        let action = decide_update_or_destroy(true, true, flags, recursion_left);
                        assert_eq!(
                            action,
                            UpdateOrDestroyAction::Destroy {
                                drop_resources: true,
                                recursion_left: 511,
                            }
                        );
                        ladder_popped = true;
                    }
                }
            },
        );
        assert!(ladder_popped);
        assert!(!stats.overflowed);
        assert_eq!(
            shape_order_seen,
            UPDATE_SHAPE_ORDER.map(|d| d.relative_by([0, 64, 0], 1))
        );
        // The direction each update carries is the step back to the broken cell, so this walks
        // `ROW`'s `opposite` column over all six directions and the ladder's own side (West).
        assert_eq!(shape_dir_seen, UPDATE_SHAPE_ORDER.map(|d| d.opposite()));

        // Chained cap enforcement: max 3 drops the 4th update and records first_skipped_pos.
        let mut capped = NeighborQueue::new(3);
        let cap_stats = capped.drain_with(
            |q| {
                q.update_neighbors_except([0, 0, 0], 1u8, None);
            },
            |q, _| {
                q.neighbor_changed([9, 9, 9], 1u8, false);
                q.neighbor_changed([10, 10, 10], 1u8, false);
                q.neighbor_changed([11, 11, 11], 1u8, false);
            },
        );
        assert!(cap_stats.overflowed);
        assert_eq!(cap_stats.first_skipped_pos, Some([11, 11, 11]));
    }
}

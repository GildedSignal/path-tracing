//! The tropical closure: a field over cells is `x = max(x0, max over neighbours (x - cost))`, a
//! `(max, +)` fixed point, and its distances and arrival times are the same closure in `(min, +)`.
//! A field is a [`Row`] — its cost per edge, its cap, its search depth, the tick its front moves at:
//! fluid amounts (`FlowKind::row`), wire power ([`WIRE`]) and light (`light::LIGHT`). Where the
//! jar's order makes the answer order-dependent, the field carries a scar, one line naming the
//! method, judged by nature; never a second engine. The scars:
//!
//! - `FlowingFluid.spread@113-158`: the sides and `isWaterHole` are read *after* the `Down` write.
//! - `FlowingFluid.getSpread@5-10`: an `EnumMap` scanned N,E,S,W writes in ordinal order N,S,W,E.
//! - `FlowingFluid.getSlopeDistance@96-103`: depth-first in N,E,S,W, returning at the first hole.
//! - `FlowingFluid.spreadToSides@28`: a falling cell carries `7`, whatever its cost.
//! - `FlowingFluid.getNewLiquid@185-254`: a cell fed from above is `8` and falling, not `x - cost`.
//! - `LavaFluid.getSpreadDelay@55-89`: a rising lava cell waits `4 x delay`, drawing `nextInt(4)` last.
//! - `RedstoneWireEvaluator.getIncomingWireSignal@0-165`: incoming power ignores connection sides.
//! - `DefaultRedstoneWireEvaluator.updatePowerStrength@125-159`: seven updates in `HashSet` order;
//!   the law fires the cell, then `Direction::ALL`.
//! - `LightEngine.getOpacity@0-8`: a step costs `max(1, dampening)` in all six directions.
//! - `ChunkSkyLightSources.findLowestSourceY`: the sky's free fall is the column's top, not a step.

use crate::neighbor::Direction;
use std::collections::{BinaryHeap, HashMap};
use std::hash::Hash;

/// One field: what an edge costs, the cap, how deep the `(min, +)` search looks, and the ticks
/// between two fronts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub cost: u8,
    pub cap: u8,
    pub depth: u8,
    pub delay: u8,
}

/// `DefaultRedstoneWireEvaluator.calculateTargetStrength@0-25`: a wire is `15 - distance`; its
/// delay is a repeater's, not the wire's. `mutant-wire-decay` weakens by two.
pub const WIRE: Row = Row { cost: if cfg!(feature = "mutant-wire-decay") { 2 } else { 1 }, cap: 15, depth: 15, delay: 0 };

/// The wire's closure step: the strongest non-wire signal, or the strongest of the four incoming
/// wires less the cost. The jar's early return at 15 is the cap; the write carries `CLIENTS`.
#[inline]
pub fn wire_target(block_signal: u8, incoming: [u8; 4]) -> u8 {
    block_signal.max(step(incoming.into_iter().max().unwrap_or(0), WIRE.cost, WIRE.cap)).min(WIRE.cap)
}

/// The wire's edge on one side (`getIncomingWireSignal@48-154`): a wire beside it, else up a
/// conductor whose top (the wire's own `above`) is clear, else down past a non-conductor.
#[inline]
pub fn wire_edge(flat: Option<u8>, side_conducts: bool, above_conducts: bool, up: Option<u8>, down: Option<u8>) -> u8 {
    match (flat, side_conducts) {
        (Some(p), _) => p,
        (None, true) if !above_conducts => up.unwrap_or(0),
        (None, true) => 0,
        (None, false) => down.unwrap_or(0),
    }
}

/// One `(max, +)` step: `x - cost`, floored at 0 and capped.
#[inline]
pub const fn step(x: u8, cost: u8, cap: u8) -> u8 {
    let relaxed = x.saturating_sub(cost);
    if relaxed > cap { cap } else { relaxed }
}

/// The `(max, +)` fixed point from `seeds`: `edges(c)` names each neighbour and the cost of
/// stepping into it. Strongest first, so a cell is final when it leaves the heap.
pub fn close<C, I>(seeds: impl IntoIterator<Item = (C, u8)>, edges: impl Fn(C) -> I) -> HashMap<C, u8>
where
    C: Copy + Eq + Hash + Ord,
    I: IntoIterator<Item = (C, u8)>,
{
    let mut level: HashMap<C, u8> = HashMap::new();
    let mut heap = BinaryHeap::new();
    let raise = |level: &mut HashMap<C, u8>, heap: &mut BinaryHeap<(u8, C)>, c: C, x: u8| {
        if x > level.get(&c).copied().unwrap_or(0) {
            level.insert(c, x);
            heap.push((x, c));
        }
    };
    for (c, x) in seeds {
        raise(&mut level, &mut heap, c, x);
    }
    while let Some((x, c)) = heap.pop() {
        if x < level.get(&c).copied().unwrap_or(0) {
            continue;
        }
        for (n, cost) in edges(c) {
            raise(&mut level, &mut heap, n, step(x, cost, u8::MAX));
        }
    }
    level
}

/// Returned by the slope search when no hole lies within the row's depth.
pub const NO_HOLE: u16 = 1000;

/// `FlowingFluid.SpreadContext`: the `(min, +)` search's two questions memoised over the `11 x 11`
/// a depth of `4` can reach, without the heap. Bits: pass known, pass, hole known, hole.
struct Memo<P, H> {
    origin: (i32, i32),
    state: [u8; 121],
    passable: P,
    hole: H,
}

impl<P: FnMut(i32, i32) -> bool, H: FnMut(i32, i32) -> bool> Memo<P, H> {
    /// One cached question; a cell outside the `11 x 11` is asked straight through.
    #[inline]
    fn ask(&mut self, x: i32, z: i32, hole: bool) -> bool {
        let (dx, dz) = (x - self.origin.0, z - self.origin.1);
        if !(-5..=5).contains(&dx) || !(-5..=5).contains(&dz) {
            return if hole { (self.hole)(x, z) } else { (self.passable)(x, z) };
        }
        let i = ((dx + 5) * 11 + (dz + 5)) as usize;
        let (known, value) = if hole { (4u8, 8u8) } else { (1u8, 2u8) };
        let s = self.state[i];
        if s & known != 0 {
            return s & value != 0;
        }
        let answer = if hole { (self.hole)(x, z) } else { (self.passable)(x, z) };
        self.state[i] = s | known | if answer { value } else { 0 };
        answer
    }

    /// `FlowingFluid.getSlopeDistance@0-150`: never back where it came from, the first hole returns.
    fn distance(&mut self, depth: u8, from: (i32, i32), came_from: Direction, distance: u8) -> u16 {
        let mut best = NO_HOLE;
        for dir in Direction::HORIZONTAL {
            if dir == came_from {
                continue;
            }
            let [sx, _, sz] = dir.step();
            let next = (from.0 + sx, from.1 + sz);
            if !self.ask(next.0, next.1, false) {
                continue;
            }
            if self.ask(next.0, next.1, true) {
                return distance as u16;
            }
            if distance < depth {
                best = best.min(self.distance(depth, next, dir.opposite(), distance + 1));
            }
        }
        best
    }
}

/// `FlowingFluid.getSpread@0-231`, the `(min, +)` row: `(mask, distance)` with bit `i` for
/// `Direction::HORIZONTAL[i]` (`N=0, E=1, S=2, W=3`). The nearest hole wins, ties keep every
/// direction at that distance, and `can_replace` filters only after the minimum (`@192-207`).
pub fn slope<P, H, R>(depth: u8, origin: (i32, i32), passable: P, hole: H, mut can_replace: R) -> (u8, u16)
where
    P: FnMut(i32, i32) -> bool,
    H: FnMut(i32, i32) -> bool,
    R: FnMut(Direction) -> bool,
{
    let mut memo = Memo { origin, state: [0; 121], passable, hole };
    let (mut min, mut mask) = (NO_HOLE, 0u8);
    for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
        let [sx, _, sz] = dir.step();
        let (nx, nz) = (origin.0 + sx, origin.1 + sz);
        if !memo.ask(nx, nz, false) {
            continue;
        }
        let d = if memo.ask(nx, nz, true) { 0 } else { memo.distance(depth, (nx, nz), dir.opposite(), 1) };
        if d < min {
            (min, mask) = (d, 1 << i);
        } else if d == min {
            mask |= 1 << i;
        }
    }
    for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
        if mask & (1 << i) != 0 && !can_replace(dir) {
            mask &= !(1 << i);
        }
    }
    (mask, min)
}

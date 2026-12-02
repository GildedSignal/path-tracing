//! Unified pace-layered spatial medium (`scales.md` §4.3, `architecture.md` §2):
//! - Bit-parallel `16³` `SectionMedium` (`passable`, `support`, `headroom`, `hazard`, ~2 KB/section)
//! - Exact walkable islands & constriction portals preserving 1-wide bridges (Kill Test 13)
//! - Cached cross-section border portals + monotonic section-load retention (0 cache wipes)
//! - 2-hop Hub Labels + ALT landmarks over the portal graph
//! - Single shared backward `(min, +)` `GoalField` (Goal + Frontier modes) replacing both
//!   duplicate cell Dijkstras in acting.
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet},
    sync::Arc,
};
use law::{
    BlockPos, FluidKind, PlayerState, World,
    codec::LabelId,
};
use crate::{
    Face, Goal,
    defect::{Legs, below, blockers, body_fits, has_step_support, way_clear},
    hyper_seam,
    inline::List,
    kit::{FieldEdit, KitView},
    source::{CorridorSource, ObservedWorld},
    store::GeneratorStore,
};

#[inline]
fn sec_idx(lx: usize, ly: usize, lz: usize) -> usize {
    (ly * 16 + lz) * 16 + lx
}

#[inline]
fn get_bit(bits: &[u64; 64], idx: usize) -> bool {
    (bits[idx >> 6] & (1u64 << (idx & 63))) != 0
}

#[inline]
fn set_bit(bits: &mut [u64; 64], idx: usize) {
    bits[idx >> 6] |= 1u64 << (idx & 63);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FarEdgeKind {
    Walk,
    Jump,
    Drop,
    Clearable { from: BlockPos, to: BlockPos },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct LocalEdge {
    pub from: u16,
    pub to: u16,
    pub h_dist: f32,
    pub dy: i8,
    pub kind: FarEdgeKind,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BorderEdge {
    pub from_idx: u16,
    pub to_idx: u16,
    pub h_dist: f32,
    pub dy: i8,
    pub kind: FarEdgeKind,
}

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub(crate) struct SectionComp {
    pub rep: BlockPos,
    pub min: BlockPos,
    pub max: BlockPos,
    pub area: u16,
    pub solid_below: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct FarNode {
    pub rep: BlockPos,
    pub min: BlockPos,
    pub max: BlockPos,
    pub solid_below: bool,
    pub area: u8,
    /// Bits 0..5: within 4 blocks of `-X, +X, -Z, +Z, -Y, +Y` section borders.
    pub face_mask: u8,
    pub comp_id: u16,
}

/// Bit-parallel `16³` section summary with precomputed islands and intra-section portal edges.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) struct SectionMedium {
    pub sec: BlockPos,
    pub is_open_flat: bool,
    pub uniform_solid: bool,
    pub passable: [u64; 64],
    pub support: [u64; 64],
    pub headroom: [u64; 64],
    pub hazard: [u64; 64],
    pub nodes: Vec<FarNode>,
    pub adj_offsets: Vec<u32>,
    pub local_edges: Vec<LocalEdge>,
    pub components: Vec<SectionComp>,
}

pub(crate) type SectionSummary = SectionMedium;

impl SectionMedium {
    fn finalize(
        sec: BlockPos,
        is_open_flat: bool,
        uniform_solid: bool,
        passable: [u64; 64],
        support: [u64; 64],
        headroom: [u64; 64],
        hazard: [u64; 64],
        mut nodes: Vec<FarNode>,
        raw_edges: Vec<LocalEdge>,
    ) -> Self {
        let n = nodes.len();
        let mut deg_adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
        for (ei, e) in raw_edges.iter().enumerate() {
            deg_adj[e.from as usize].push((e.to as usize, ei));
            deg_adj[e.to as usize].push((e.from as usize, ei));
        }

        // Exact connected walkable islands (preserving thin 1-wide bridges separately).
        let mut comp_of = vec![u16::MAX; n];
        let mut components = Vec::new();
        for start in 0..n {
            if comp_of[start] != u16::MAX {
                continue;
            }
            let cid = components.len() as u16;
            comp_of[start] = cid;
            let mut q = vec![start];
            let mut qh = 0usize;
            let mut cmin = nodes[start].min;
            let mut cmax = nodes[start].max;
            let mut carea = 0u16;
            let mut rep_node = start;
            let mut rep_solid = nodes[start].solid_below;
            let mut best_area = 0u8;
            while qh < q.len() {
                let u = q[qh];
                qh += 1;
                let (nd_min, nd_max, nd_area, nd_solid) = {
                    let nd = &mut nodes[u];
                    nd.comp_id = cid;
                    (nd.min, nd.max, nd.area, nd.solid_below)
                };
                carea = carea.saturating_add(u16::from(nd_area));
                for a in 0..3 {
                    cmin[a] = cmin[a].min(nd_min[a]);
                    cmax[a] = cmax[a].max(nd_max[a]);
                }
                if (nd_solid && !rep_solid) || (nd_solid == rep_solid && nd_area > best_area) {
                    rep_node = u;
                    rep_solid = nd_solid;
                    best_area = nd_area;
                }
                for &(v, ei) in &deg_adj[u] {
                    if comp_of[v] == u16::MAX && !matches!(raw_edges[ei].kind, FarEdgeKind::Clearable { .. }) {
                        comp_of[v] = cid;
                        q.push(v);
                    }
                }
            }
            components.push(SectionComp {
                rep: nodes[rep_node].rep,
                min: cmin,
                max: cmax,
                area: carea,
                solid_below: nodes[rep_node].solid_below,
            });
        }

        // Pack directed edges into CSR by `to` (backward search traverses `to <- from`).
        let mut adj_offsets = vec![0u32; n + 1];
        for e in &raw_edges {
            adj_offsets[e.to as usize + 1] += 1;
        }
        for i in 0..n {
            adj_offsets[i + 1] += adj_offsets[i];
        }
        let mut local_edges = vec![
            LocalEdge { from: 0, to: 0, h_dist: 0.0, dy: 0, kind: FarEdgeKind::Walk };
            raw_edges.len()
        ];
        let mut cursor = adj_offsets[..n].to_vec();
        for e in raw_edges {
            let slot = cursor[e.to as usize] as usize;
            local_edges[slot] = e;
            cursor[e.to as usize] += 1;
        }

        Self {
            sec,
            is_open_flat,
            uniform_solid,
            passable,
            support,
            headroom,
            hazard,
            nodes,
            adj_offsets,
            local_edges,
            components,
        }
    }

    pub(crate) fn build(w: &impl World, sec: BlockPos) -> Option<Self> {
        let lo = [sec[0] * 16, sec[1] * 16, sec[2] * 16];
        let hi = [lo[0] + 15, lo[1] + 15, lo[2] + 15];
        if !w.loaded(lo) {
            return None;
        }
        let mut passable = [0u64; 64];
        let mut support = [0u64; 64];
        let mut headroom = [0u64; 64];
        let mut hazard = [0u64; 64];

        // O(1) uniform section fast-paths.
        if let Some(b) = w.uniform(lo, hi) {
            if hyper_seam::is_ruinous_cell(b, None) {
                hazard.fill(u64::MAX);
            }
            if !b.never_collides() {
                return Some(Self::finalize(sec, false, true, passable, support, headroom, hazard, Vec::new(), Vec::new()));
            }
            if b.never_collides() && !b.climbable && b.fluid.kind == FluidKind::Empty {
                passable.fill(u64::MAX);
                headroom.fill(u64::MAX);
                let below_lo = [lo[0], lo[1] - 1, lo[2]];
                let below_hi = [hi[0], lo[1] - 1, hi[2]];
                if w.loaded(below_lo)
                    && let Some(bb) = w.uniform(below_lo, below_hi)
                {
                    if bb.never_collides() && !bb.climbable && bb.fluid.kind == FluidKind::Empty {
                        return Some(Self::finalize(sec, false, false, passable, support, headroom, hazard, Vec::new(), Vec::new()));
                    }
                    let above_lo = [lo[0], lo[1] + 1, lo[2]];
                    let above_clear = w.loaded(above_lo)
                        && w.uniform(above_lo, [hi[0], lo[1] + 1, hi[2]])
                            .is_some_and(|ab| ab.never_collides() && !ab.has_inside_effects());
                    if above_clear && (!bb.never_collides() || bb.climbable) && !hyper_seam::is_ruinous_cell(bb, None) {
                        for lz in 0..16usize {
                            for lx in 0..16usize {
                                set_bit(&mut support, sec_idx(lx, 0, lz));
                            }
                        }
                        let solid_below = bb.shape.is_block();
                        let mut nodes = Vec::with_capacity(16);
                        for tz in 0..4 {
                            for tx in 0..4 {
                                let x0 = lo[0] + tx * 4;
                                let z0 = lo[2] + tz * 4;
                                let mut fm = 0u8;
                                if tx == 0 { fm |= 1 << 0; }
                                if tx == 3 { fm |= 1 << 1; }
                                if tz == 0 { fm |= 1 << 2; }
                                if tz == 3 { fm |= 1 << 3; }
                                fm |= (1 << 4) | (1 << 5);
                                nodes.push(FarNode {
                                    rep: [x0 + 1, lo[1], z0 + 1],
                                    min: [x0, lo[1], z0],
                                    max: [x0 + 3, lo[1], z0 + 3],
                                    solid_below,
                                    area: 16,
                                    face_mask: fm,
                                    comp_id: 0,
                                });
                            }
                        }
                        // Open flat: connect adjacent & diagonal 4x4 tiles directly (0 AABB calls).
                        let mut raw_edges = Vec::with_capacity(112);
                        for tz in 0..4i32 {
                            for tx in 0..4i32 {
                                let u = (tz * 4 + tx) as u16;
                                for (idx_d, [dx, dz]) in [
                                    [1, 0], [-1, 0], [0, 1], [0, -1],
                                    [1, 1], [1, -1], [-1, 1], [-1, -1],
                                ].into_iter().enumerate() {
                                    let (nx, nz) = (tx + dx, tz + dz);
                                    if (0..4).contains(&nx) && (0..4).contains(&nz) {
                                        let v = (nz * 4 + nx) as u16;
                                        let h_dist = if idx_d < 4 { 4.0 } else { 4.0 * std::f32::consts::SQRT_2 };
                                        raw_edges.push(LocalEdge { from: u, to: v, h_dist, dy: 0, kind: FarEdgeKind::Walk });
                                    }
                                }
                            }
                        }
                        return Some(Self::finalize(sec, true, false, passable, support, headroom, hazard, nodes, raw_edges));
                    }
                }
            }
        }

        let safe = ObservedWorld::new(w);
        let mut nodes = Vec::new();
        // Pre-scan Y layers in O(1) via `uniform([lo[0], y, lo[2]], [hi[0], y, hi[2]])` so empty
        // air layers and uniform flat terraces skip per-cell queries completely.
        let mut layer_uniform_air = [false; 18]; // index 0 => lo[1]-1, 1..=16 => lo[1]..=lo[1]+15, 17 => lo[1]+16
        let mut layer_uniform_solid = [false; 18];
        for (i, dy) in (-1..=16).enumerate() {
            let y = lo[1] + dy;
            let l0 = [lo[0], y, lo[2]];
            let l1 = [hi[0], y, hi[2]];
            if w.loaded(l0) && w.loaded(l1) {
                if let Some(b) = w.uniform(l0, l1) {
                    if b.never_collides() && !b.climbable && b.fluid.kind == FluidKind::Empty && !b.has_inside_effects() {
                        layer_uniform_air[i] = true;
                    } else if !b.never_collides() && b.shape.is_block() && !hyper_seam::is_ruinous_cell(b, None) {
                        layer_uniform_solid[i] = true;
                    }
                }
            }
        }
        for ly in 0..16 {
            let y = lo[1] + ly;
            let idx_y = (ly + 1) as usize;
            if layer_uniform_air[idx_y] && layer_uniform_air[idx_y - 1] {
                for lzi in 0..16usize {
                    for lxi in 0..16usize {
                        let si = sec_idx(lxi, ly as usize, lzi);
                        set_bit(&mut passable, si);
                        if layer_uniform_air[(idx_y + 2).min(17)] {
                            set_bit(&mut headroom, si);
                        }
                    }
                }
                continue;
            }
            if layer_uniform_solid[idx_y] {
                continue;
            }
            if layer_uniform_air[idx_y] && layer_uniform_air[idx_y + 1] && layer_uniform_solid[idx_y - 1] {
                let row_pass = if layer_uniform_air[(idx_y + 2).min(17)] { u64::MAX } else { 0 };
                for lzi in 0..16usize {
                    for lxi in 0..16usize {
                        let si = sec_idx(lxi, ly as usize, lzi);
                        set_bit(&mut passable, si);
                        set_bit(&mut support, si);
                        if row_pass != 0 {
                            set_bit(&mut headroom, si);
                        }
                    }
                }
                for tz in 0..4 {
                    for tx in 0..4 {
                        let x0 = lo[0] + tx * 4;
                        let z0 = lo[2] + tz * 4;
                        let mut fm = 0u8;
                        if tx == 0 { fm |= 1 << 0; }
                        if tx == 3 { fm |= 1 << 1; }
                        if tz == 0 { fm |= 1 << 2; }
                        if tz == 3 { fm |= 1 << 3; }
                        if ly <= 4 { fm |= 1 << 4; }
                        if ly >= 11 { fm |= 1 << 5; }
                        nodes.push(FarNode {
                            rep: [x0 + 1, y, z0 + 1],
                            min: [x0, y, z0],
                            max: [x0 + 3, y, z0 + 3],
                            solid_below: true,
                            area: 16,
                            face_mask: fm,
                            comp_id: 0,
                        });
                    }
                }
                continue;
            }
            for tz in 0..4 {
                for tx in 0..4 {
                    let bx = lo[0] + tx * 4;
                    let bz = lo[2] + tz * 4;
                    let mut mask = 0u16;
                    let mut solid = 0u16;
                    for sz in 0..4 {
                        for sx in 0..4 {
                            let p = [bx + sx, y, bz + sz];
                            let si = sec_idx((bx - lo[0] + sx) as usize, ly as usize, (bz - lo[2] + sz) as usize);
                            if !safe.loaded(p) || safe.known_block(p).is_err() {
                                safe.reset_missing();
                                continue;
                            }
                            let pb = safe.block(p);
                            if hyper_seam::is_ruinous_cell(pb, None) {
                                set_bit(&mut hazard, si);
                                safe.reset_missing();
                                continue;
                            }
                            if !pb.never_collides() && pb.shape.is_block() {
                                safe.reset_missing();
                                continue;
                            }
                            let ap = [p[0], p[1] + 1, p[2]];
                            if !safe.loaded(ap) {
                                safe.reset_missing();
                                continue;
                            }
                            let ab = safe.block(ap);
                            if !ab.never_collides() && ab.shape.is_block() {
                                safe.reset_missing();
                                continue;
                            }
                            let fits = if pb.never_collides() && !pb.has_inside_effects() && ab.never_collides() && !ab.has_inside_effects() {
                                true
                            } else {
                                body_fits(&safe, p)
                            };
                            safe.reset_missing();
                            if !fits {
                                continue;
                            }
                            set_bit(&mut passable, si);
                            let ap2 = [p[0], p[1] + 2, p[2]];
                            if safe.loaded(ap2) && safe.block(ap2).never_collides() {
                                set_bit(&mut headroom, si);
                            }
                            safe.reset_missing();
                            let bp = below(p);
                            if !safe.loaded(bp) {
                                safe.reset_missing();
                                continue;
                            }
                            let bb = safe.block(bp);
                            if hyper_seam::is_ruinous_cell(bb, None) {
                                set_bit(&mut hazard, si);
                                safe.reset_missing();
                                continue;
                            }
                            let sup = if bb.shape.is_block() && !hyper_seam::is_ruinous_cell(bb, None) {
                                true
                            } else if bb.never_collides() && !bb.climbable && pb.never_collides() && !pb.climbable && pb.fluid.kind == FluidKind::Empty {
                                false
                            } else {
                                has_step_support(&safe, p)
                            };
                            if sup {
                                set_bit(&mut support, si);
                                let bit = 1u16 << (sz * 4 + sx);
                                mask |= bit;
                                if bb.shape.is_block() && pb.never_collides() && pb.fluid.kind == FluidKind::Empty {
                                    solid |= bit;
                                }
                            }
                            safe.reset_missing();
                        }
                    }
                    while mask != 0 {
                        let seed = mask.trailing_zeros() as usize;
                        mask &= !(1u16 << seed);
                        let mut comp = vec![seed];
                        let mut head = 0usize;
                        let mut min_x = bx + (seed % 4) as i32;
                        let mut max_x = min_x;
                        let mut min_z = bz + (seed / 4) as i32;
                        let mut max_z = min_z;
                        while head < comp.len() {
                            let c = comp[head];
                            head += 1;
                            let cx = (c % 4) as i32;
                            let cz = (c / 4) as i32;
                            let cp = [bx + cx, y, bz + cz];
                            for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                                let (nx, nz) = (cx + dx, cz + dz);
                                if !(0..4).contains(&nx) || !(0..4).contains(&nz) {
                                    continue;
                                }
                                let ni = (nz * 4 + nx) as usize;
                                let nbit = 1u16 << ni;
                                if (mask & nbit) == 0 {
                                    continue;
                                }
                                let np = [bx + nx, y, bz + nz];
                                let ok = way_clear(&safe, cp, np);
                                safe.reset_missing();
                                if ok {
                                    mask &= !nbit;
                                    comp.push(ni);
                                    min_x = min_x.min(np[0]);
                                    max_x = max_x.max(np[0]);
                                    min_z = min_z.min(np[2]);
                                    max_z = max_z.max(np[2]);
                                }
                            }
                        }
                        let cx = (min_x + max_x) / 2;
                        let cz = (min_z + max_z) / 2;
                        let mut best_cell = comp[0];
                        let mut best_score = i32::MAX;
                        for &c in &comp {
                            let p = [bx + (c % 4) as i32, y, bz + (c / 4) as i32];
                            let is_solid = (solid & (1u16 << c)) != 0;
                            let score = (p[0] - cx).abs() + (p[2] - cz).abs() - if is_solid { 100 } else { 0 };
                            if score < best_score {
                                best_score = score;
                                best_cell = c;
                            }
                        }
                        let rep = [bx + (best_cell % 4) as i32, y, bz + (best_cell / 4) as i32];
                        let solid_below = (solid & (1u16 << best_cell)) != 0;
                        let area = comp.len().min(16) as u8;
                        let mut fm = 0u8;
                        if min_x - lo[0] <= 4 { fm |= 1 << 0; }
                        if lo[0] + 15 - max_x <= 4 { fm |= 1 << 1; }
                        if min_z - lo[2] <= 4 { fm |= 1 << 2; }
                        if lo[2] + 15 - max_z <= 4 { fm |= 1 << 3; }
                        if y - lo[1] <= 4 { fm |= 1 << 4; }
                        if lo[1] + 15 - y <= 4 { fm |= 1 << 5; }
                        nodes.push(FarNode {
                            rep,
                            min: [min_x, y, min_z],
                            max: [max_x, y, max_z],
                            solid_below,
                            area,
                            face_mask: fm,
                            comp_id: 0,
                        });
                    }
                }
            }
        }

        // Precompute intra-section directed portal edges ONCE using spatial tile bucketing (O(N), not O(N^2)).
        let mut by_tile: [Vec<usize>; 16] = Default::default();
        for (idx, nd) in nodes.iter().enumerate() {
            let tx = ((nd.rep[0] - lo[0]) / 4).clamp(0, 3) as usize;
            let tz = ((nd.rep[2] - lo[2]) / 4).clamp(0, 3) as usize;
            by_tile[tz * 4 + tx].push(idx);
        }
        let mut raw_edges = Vec::new();
        for ui in 0..nodes.len() {
            let un = &nodes[ui];
            let utx = ((un.rep[0] - lo[0]) / 4).clamp(0, 3);
            let utz = ((un.rep[2] - lo[2]) / 4).clamp(0, 3);
            for dtz in -2i32..=2 {
                for dtx in -2i32..=2 {
                    let (vx, vz) = (utx + dtx, utz + dtz);
                    if !(0..4).contains(&vx) || !(0..4).contains(&vz) {
                        continue;
                    }
                    for &vi in &by_tile[(vz * 4 + vx) as usize] {
                        if ui == vi {
                            continue;
                        }
                        let vn = &nodes[vi];
                        if (dtx.abs() == 2 || dtz.abs() == 2) && un.rep[1] == vn.rep[1] {
                            let mid = [(un.rep[0] + vn.rep[0]) / 2, un.rep[1], (un.rep[2] + vn.rep[2]) / 2];
                            let mid_sup = has_step_support(&safe, mid);
                            safe.reset_missing();
                            if mid_sup {
                                continue;
                            }
                        }
                        if let Some(edge) = compute_portal_edge(&safe, un, vn, 16.0) {
                            raw_edges.push(LocalEdge {
                                from: ui as u16,
                                to: vi as u16,
                                h_dist: edge.0,
                                dy: edge.1,
                                kind: edge.2,
                            });
                        }
                    }
                }
            }
        }
        Some(Self::finalize(sec, false, false, passable, support, headroom, hazard, nodes, raw_edges))
    }

    #[inline]
    pub(crate) fn cell_flags(&self, p: BlockPos) -> Option<(bool, bool, bool)> {
        let lx = p[0] - self.sec[0] * 16;
        let ly = p[1] - self.sec[1] * 16;
        let lz = p[2] - self.sec[2] * 16;
        if !(0..16).contains(&lx) || !(0..16).contains(&ly) || !(0..16).contains(&lz) {
            return None;
        }
        let i = sec_idx(lx as usize, ly as usize, lz as usize);
        Some((get_bit(&self.passable, i), get_bit(&self.support, i), get_bit(&self.hazard, i)))
    }
}

#[inline]
fn axis_gap(lo1: i32, hi1: i32, lo2: i32, hi2: i32) -> (i32, i32, i32) {
    if hi1 < lo2 {
        (lo2 - hi1, hi1, lo2)
    } else if hi2 < lo1 {
        (lo1 - hi2, lo1, hi2)
    } else {
        (0, lo1.max(lo2), lo1.max(lo2))
    }
}

#[inline]
fn node_center(n: &FarNode) -> (f32, f32) {
    ((n.min[0] + n.max[0]) as f32 * 0.5, (n.min[2] + n.max[2]) as f32 * 0.5)
}

/// Evaluate exact Minecraft edge feasibility between two `FarNode` portals ONCE at build/border time.
/// Scans overlapping strip cells (`<= 4`) so doorways inside `4×4` boundaries are never missed.
fn compute_portal_edge(
    safe: &ObservedWorld<'_, impl World>,
    un: &FarNode,
    vn: &FarNode,
    max_drop: f32,
) -> Option<(f32, i8, FarEdgeKind)> {
    let dy = vn.rep[1] - un.rep[1];
    if dy > 1 || (-dy as f32) > max_drop {
        return None;
    }
    let (ucx, ucz) = node_center(un);
    let (vcx, vcz) = node_center(vn);
    if (vcx - ucx).abs() > 8.5 || (vcz - ucz).abs() > 8.5 {
        return None;
    }
    let (dx, ux, vx) = axis_gap(un.min[0], un.max[0], vn.min[0], vn.max[0]);
    let (dz, uz, vz) = axis_gap(un.min[2], un.max[2], vn.min[2], vn.max[2]);
    let gx = (dx - 1).max(0);
    let gz = (dz - 1).max(0);
    let air_gap = (gx as f32).hypot(gz as f32);
    let max_air = if dy > 0 { 3.1 } else if dy == 0 { 4.1 } else { 4.1 + (-dy).min(4) as f32 * 0.4 };
    if air_gap > max_air {
        return None;
    }
    let h_dist = (vcx - ucx).hypot(vcz - ucz).max(0.5);
    let dy_i8 = dy.clamp(-127, 127) as i8;

    if dx <= 1 && dz <= 1 {
        // Test across overlapping edge strip (up to 4 cells) so narrow doorways inside a tile always open.
        let mut candidate_pairs: List<(BlockPos, BlockPos), 4> = List::new();
        if dx == 0 && dz > 0 {
            let ox0 = un.min[0].max(vn.min[0]);
            let ox1 = un.max[0].min(vn.max[0]);
            for x in ox0..=ox1.min(ox0 + 3) {
                candidate_pairs.push(([x, un.rep[1], uz], [x, vn.rep[1], vz]));
            }
        } else if dz == 0 && dx > 0 {
            let oz0 = un.min[2].max(vn.min[2]);
            let oz1 = un.max[2].min(vn.max[2]);
            for z in oz0..=oz1.min(oz0 + 3) {
                candidate_pairs.push(([ux, un.rep[1], z], [vx, vn.rep[1], z]));
            }
        } else {
            candidate_pairs.push(([ux, un.rep[1], uz], [vx, vn.rep[1], vz]));
        }

        for &(uc, vc) in &candidate_pairs {
            safe.reset_missing();
            if way_clear(safe, uc, vc) && safe.check().is_ok() {
                if dy == 0 && un.rep[1] == vn.rep[1] {
                    return Some((h_dist, dy_i8, FarEdgeKind::Walk));
                } else {
                    return Some((h_dist, dy_i8, if dy > 0 { FarEdgeKind::Walk } else { FarEdgeKind::Drop }));
                }
            }
        }
        // Try parkour jump over a 1-block fence/slab obstruction when dy <= 1.
        if dy <= 1 {
            let (uc, vc) = candidate_pairs[0];
            let mid_y = uc[1].max(vc[1]) + 1;
            let mid = [(uc[0] + vc[0]) / 2, mid_y, (uc[2] + vc[2]) / 2];
            safe.reset_missing();
            let ok1 = way_clear(safe, [uc[0], mid_y, uc[2]], mid) && safe.check().is_ok();
            safe.reset_missing();
            let ok2 = way_clear(safe, mid, [vc[0], mid_y, vc[2]]) && safe.check().is_ok();
            if ok1 && ok2 {
                return Some((h_dist, dy_i8, FarEdgeKind::Jump));
            }
        }
        // Defer `blockers()` AABB intersection until a carried kit actually prices clearing;
        // mark blocked flat/step-up adjacency cleanly for bare legs to skip in O(1).
        if dy >= 0 && !candidate_pairs.is_empty() {
            let (uc, vc) = candidate_pairs[0];
            return Some((h_dist, dy_i8, FarEdgeKind::Clearable { from: uc, to: vc }));
        }
        return None;
    }

    // Air gap / parkour jump (`h_gap > 1`): check takeoff/landing jump apex clearance, headhitter level, or 1-block neo swing.
    let uc = [ux, un.rep[1], uz];
    let vc = [vx, vn.rep[1], vz];
    let apex_y = uc[1].max(vc[1]) + 1;
    let base_y = uc[1].max(vc[1]);
    let mid_x = (uc[0] + vc[0]) / 2;
    let mid_z = (uc[2] + vc[2]) / 2;
    let try_arc = |my: i32, ox: i32, oz: i32| {
        let mid = [mid_x + ox, my, mid_z + oz];
        safe.reset_missing();
        let ok1 = way_clear(safe, [uc[0], my, uc[2]], mid) && safe.check().is_ok();
        safe.reset_missing();
        let ok2 = way_clear(safe, mid, [vc[0], my, vc[2]]) && safe.check().is_ok();
        ok1 && ok2
    };
    let ok = try_arc(apex_y, 0, 0)
        || try_arc(base_y, 0, 0)
        || (dy <= 0 && air_gap <= 2.5 && (try_arc(apex_y, 1, 0) || try_arc(apex_y, -1, 0) || try_arc(apex_y, 0, 1) || try_arc(apex_y, 0, -1)));
    if !ok {
        return None;
    }
    Some((h_dist, dy_i8, if dy < -1 { FarEdgeKind::Drop } else { FarEdgeKind::Jump }))
}

fn build_border_edges(
    w: &impl World,
    sa: &SectionMedium,
    sb: &SectionMedium,
) -> Vec<BorderEdge> {
    let dsec = [sb.sec[0] - sa.sec[0], sb.sec[1] - sa.sec[1], sb.sec[2] - sa.sec[2]];
    let mut need_a = 0u8;
    let mut need_b = 0u8;
    if dsec[0] == 1 { need_a |= 1 << 1; need_b |= 1 << 0; }
    if dsec[0] == -1 { need_a |= 1 << 0; need_b |= 1 << 1; }
    if dsec[2] == 1 { need_a |= 1 << 3; need_b |= 1 << 2; }
    if dsec[2] == -1 { need_a |= 1 << 2; need_b |= 1 << 3; }
    if dsec[1] == 1 { need_a |= 1 << 5; need_b |= 1 << 4; }
    if dsec[1] < 0 { need_a |= 1 << 4; need_b |= 1 << 5; }
    if need_a == 0 || sa.nodes.is_empty() || sb.nodes.is_empty() {
        return Vec::new();
    }

    let safe = ObservedWorld::new(w);
    let mut out = Vec::new();
    let mut b_cands = Vec::with_capacity(16);
    for (bi, bn) in sb.nodes.iter().enumerate() {
        if (bn.face_mask & need_b) != 0 {
            b_cands.push(bi);
        }
    }
    if b_cands.is_empty() {
        return out;
    }
    for (ai, an) in sa.nodes.iter().enumerate() {
        if (an.face_mask & need_a) == 0 {
            continue;
        }
        for &bi in &b_cands {
            let bn = &sb.nodes[bi];
            if let Some((h_dist, dy, kind)) = compute_portal_edge(&safe, an, bn, 24.0) {
                out.push(BorderEdge {
                    from_idx: ai as u16,
                    to_idx: bi as u16,
                    h_dist,
                    dy,
                    kind,
                });
            }
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FarTarget {
    Goal(Goal),
    Frontier(Goal),
}

impl FarTarget {
    pub(crate) fn goal(&self) -> Goal {
        match *self {
            Self::Goal(g) | Self::Frontier(g) => g,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FarKey {
    pub provenance: [u8; 32],
    pub target: FarTarget,
    pub kit_key: u64,
}

#[derive(Clone, Debug)]
struct HubTable {
    provenance: [u8; 32],
    /// Maps `(sec, comp_id)` -> sorted `(hub_idx, ticks)`
    labels: HashMap<(BlockPos, u16), Vec<(u16, u32)>>,
}

impl HubTable {
    fn new(provenance: [u8; 32]) -> Self {
        Self { provenance, labels: HashMap::new() }
    }
}

#[derive(Default)]
pub(crate) struct MediumCache {
    sections: HashMap<([u8; 32], BlockPos), Arc<SectionMedium>>,
    borders: HashMap<([u8; 32], BlockPos, BlockPos), Arc<Vec<BorderEdge>>>,
    fields: HashMap<FarKey, Arc<GoalField>>,
    hubs: Option<HubTable>,
    builds: u64,
}

pub(crate) type FarCache = MediumCache;

impl MediumCache {
    /// Monotonic knowledge addition (`kind == 1 && !law_changed`): NEVER clear existing sections,
    /// borders, hub labels, or unrelated goal fields. Wake only frontier or missing-halo fields.
    pub fn on_section_loaded(&mut self, sec: BlockPos) {
        self.fields.retain(|_, f| {
            !f.is_frontier
                && (!f.had_missing_section
                    || sec[0] < f.min_sec[0] - 1
                    || sec[0] > f.max_sec[0] + 1
                    || sec[1] < f.min_sec[1] - 1
                    || sec[1] > f.max_sec[1] + 1
                    || sec[2] < f.min_sec[2] - 1
                    || sec[2] > f.max_sec[2] + 1)
        });
    }

    pub fn invalidate_section(&mut self, sec: BlockPos) {
        let s0 = [sec[0], sec[1] - 1, sec[2]];
        let s1 = sec;
        let s2 = [sec[0], sec[1] + 1, sec[2]];
        self.sections.retain(|(_, s), _| *s != s0 && *s != s1 && *s != s2);
        self.borders.retain(|(_, a, b), _| {
            *a != s0 && *a != s1 && *a != s2 && *b != s0 && *b != s1 && *b != s2
        });
        self.hubs = None;
        self.fields.retain(|_, f| {
            sec[0] < f.min_sec[0] - 1
                || sec[0] > f.max_sec[0] + 1
                || sec[1] < f.min_sec[1] - 1
                || sec[1] > f.max_sec[1] + 1
                || sec[2] < f.min_sec[2] - 1
                || sec[2] > f.max_sec[2] + 1
        });
    }

    pub fn clear(&mut self) {
        self.sections.clear();
        self.borders.clear();
        self.fields.clear();
        self.hubs = None;
    }

    pub(crate) fn warm_section(&mut self, provenance: [u8; 32], w: &impl World, sec: BlockPos) -> bool {
        if self.sections.contains_key(&(provenance, sec)) {
            return false;
        }
        if let Some(s) = SectionMedium::build(w, sec) {
            self.sections.insert((provenance, sec), Arc::new(s));
            true
        } else {
            false
        }
    }

    fn get_or_build_border(
        &mut self,
        provenance: [u8; 32],
        w: &impl World,
        sa: &SectionMedium,
        sb: &SectionMedium,
    ) -> Arc<Vec<BorderEdge>> {
        let key = (provenance, sa.sec, sb.sec);
        if let Some(hit) = self.borders.get(&key) {
            return Arc::clone(hit);
        }
        let edges = Arc::new(build_border_edges(w, sa, sb));
        self.borders.insert(key, Arc::clone(&edges));
        edges
    }

    /// Ensure compact 2-hop hub labels exist over the cached section-component graph,
    /// returning an admissible `O(|L|)` label-merge estimate if `u` and `v` share a hub.
    pub(crate) fn query_hub_lb(
        &mut self,
        provenance: [u8; 32],
        from_pos: BlockPos,
        goal_pos: BlockPos,
        legs_h: f32,
    ) -> Option<u32> {
        let s_from = from_pos.map(|v| v.div_euclid(16));
        let s_goal = goal_pos.map(|v| v.div_euclid(16));
        let from_sec = self.sections.get(&(provenance, s_from))?;
        let goal_sec = self.sections.get(&(provenance, s_goal))?;
        let fc = from_sec.nodes.iter().min_by_key(|n| (n.rep[0] - from_pos[0]).abs() + (n.rep[2] - from_pos[2]).abs() + (n.rep[1] - from_pos[1]).abs() * 2)?.comp_id;
        let gc = goal_sec.nodes.iter().min_by_key(|n| (n.rep[0] - goal_pos[0]).abs() + (n.rep[2] - goal_pos[2]).abs() + (n.rep[1] - goal_pos[1]).abs() * 2)?.comp_id;
        if s_from == s_goal && fc == gc {
            return None;
        }
        if self.hubs.as_ref().is_none_or(|h| h.provenance != provenance) {
            // Lazily index top-degree constriction components when many sections are cached.
            let mut comps: Vec<(BlockPos, u16, BlockPos, usize)> = Vec::new();
            for ((p, _), sm) in &self.sections {
                if *p == provenance {
                    for (ci, c) in sm.components.iter().enumerate() {
                        comps.push((sm.sec, ci as u16, c.rep, usize::from(!sm.is_open_flat) + sm.components.len()));
                    }
                }
            }
            if comps.len() < 16 {
                return None;
            }
            let mut adj: HashMap<(BlockPos, u16), Vec<((BlockPos, u16), u32)>> = HashMap::new();
            for ((p, sa, sb), edges) in &self.borders {
                if *p != provenance || edges.is_empty() {
                    continue;
                }
                let (Some(sma), Some(smb)) = (self.sections.get(&(provenance, *sa)), self.sections.get(&(provenance, *sb))) else {
                    continue;
                };
                for e in edges.iter() {
                    if matches!(e.kind, FarEdgeKind::Clearable { .. }) {
                        continue;
                    }
                    let ca = sma.nodes[e.from_idx as usize].comp_id;
                    let cb = smb.nodes[e.to_idx as usize].comp_id;
                    let w_ticks = ((e.h_dist * legs_h).floor() as u32).max(1);
                    adj.entry((*sa, ca)).or_default().push(((*sb, cb), w_ticks));
                }
            }
            comps.sort_by(|a, b| b.3.cmp(&a.3));
            let mut table = HubTable::new(provenance);
            for (hub_idx, &(hs, hc, _, _)) in comps.iter().take(16).enumerate() {
                let mut dmap: HashMap<(BlockPos, u16), u32> = HashMap::new();
                let mut heap: BinaryHeap<Reverse<(u32, BlockPos, u16)>> = BinaryHeap::new();
                dmap.insert((hs, hc), 0);
                heap.push(Reverse((0, hs, hc)));
                while let Some(Reverse((d, cs, cc))) = heap.pop() {
                    if d > dmap.get(&(cs, cc)).copied().unwrap_or(u32::MAX) || dmap.len() > 512 {
                        continue;
                    }
                    table.labels.entry((cs, cc)).or_default().push((hub_idx as u16, d));
                    if let Some(nexts) = adj.get(&(cs, cc)) {
                        for &(nx, w) in nexts {
                            let nd = d.saturating_add(w);
                            if nd < dmap.get(&nx).copied().unwrap_or(u32::MAX) {
                                dmap.insert(nx, nd);
                                heap.push(Reverse((nd, nx.0, nx.1)));
                            }
                        }
                    }
                }
            }
            for v in table.labels.values_mut() {
                v.sort_by_key(|x| x.0);
            }
            self.hubs = Some(table);
        }
        let table = self.hubs.as_ref()?;
        let lu = table.labels.get(&(s_from, fc))?;
        let lv = table.labels.get(&(s_goal, gc))?;
        // Single linear merge of two sorted hub arrays (`O(|L|)`).
        let (mut i, mut j) = (0usize, 0usize);
        let mut best: Option<u32> = None;
        while i < lu.len() && j < lv.len() {
            if lu[i].0 == lv[j].0 {
                let sum = lu[i].1.saturating_add(lv[j].1);
                best = Some(best.map_or(sum, |b| b.min(sum)));
                i += 1;
                j += 1;
            } else if lu[i].0 < lv[j].0 {
                i += 1;
            } else {
                j += 1;
            }
        }
        best
    }

    pub(crate) fn cached_section_count(&self) -> usize {
        self.sections.len()
    }
    pub(crate) fn export_sections(&self) -> Vec<(([u8; 32], BlockPos), Arc<SectionMedium>)> {
        self.sections.iter().map(|(&k, v)| (k, Arc::clone(v))).collect()
    }
    pub(crate) fn export_fields(&self) -> Vec<(FarKey, Arc<GoalField>)> {
        self.fields.iter().map(|(k, v)| (k.clone(), Arc::clone(v))).collect()
    }
    pub(crate) fn import_sections(&mut self, entries: &[(([u8; 32], BlockPos), Arc<SectionMedium>)]) {
        for (k, v) in entries {
            self.sections.entry(*k).or_insert_with(|| Arc::clone(v));
        }
    }
    pub(crate) fn import_fields(&mut self, entries: &[(FarKey, Arc<GoalField>)]) {
        for (k, v) in entries {
            self.fields.entry(k.clone()).or_insert_with(|| Arc::clone(v));
        }
    }
    pub(crate) fn far_field_builds(&self) -> u64 {
        self.builds
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Landing {
    pub yaw: u16,
    pub dist: f64,
    pub dy: i32,
    pub gap: bool,
}

pub(crate) struct GoalField {
    nodes: Vec<FarNode>,
    cols: HashMap<[i32; 2], Vec<usize>>,
    dist: Vec<f32>,
    next: Vec<u32>,
    min_sec: BlockPos,
    max_sec: BlockPos,
    is_frontier: bool,
    had_missing_section: bool,
    frontier_cell: Option<BlockPos>,
}

pub(crate) type FarField = GoalField;

impl GoalField {
    pub(crate) fn frontier_cell(&self) -> Option<BlockPos> {
        self.frontier_cell
    }

    pub(crate) fn get_or_build<S: CorridorSource>(
        store: &GeneratorStore,
        source: &S,
        label: LabelId,
        from: &PlayerState,
        goal: Goal,
        kit: Option<&KitView>,
        kit_key: u64,
    ) -> Arc<Self> {
        let fx = from.position.x.floor() as i32;
        let fy = from.position.y.floor() as i32;
        let fz = from.position.z.floor() as i32;
        let gx = goal.cell[0];
        let gy = goal.cell[1];
        let gz = goal.cell[2];
        Self::get_or_build_target(
            store,
            source,
            label,
            from,
            FarTarget::Goal(goal),
            kit,
            kit_key,
            [fx.min(gx), fy.min(gy), fz.min(gz)],
            [fx.max(gx), fy.max(gy), fz.max(gz)],
        )
    }

    pub(crate) fn get_or_build_frontier<S: CorridorSource>(
        store: &GeneratorStore,
        source: &S,
        label: LabelId,
        from: &PlayerState,
        goal: Goal,
        kit: Option<&KitView>,
        kit_key: u64,
    ) -> Arc<Self> {
        let fx = from.position.x.floor() as i32;
        let fy = from.position.y.floor() as i32;
        let fz = from.position.z.floor() as i32;
        let gx = goal.cell[0];
        let gy = goal.cell[1];
        let gz = goal.cell[2];
        Self::get_or_build_target(
            store,
            source,
            label,
            from,
            FarTarget::Frontier(goal),
            kit,
            kit_key,
            [fx.min(gx), fy.min(gy), fz.min(gz)],
            [fx.max(gx), fy.max(gy), fz.max(gz)],
        )
    }

    pub(crate) fn get_or_build_box<S: CorridorSource>(
        store: &GeneratorStore,
        source: &S,
        label: LabelId,
        from: &PlayerState,
        goal: Goal,
        kit: Option<&KitView>,
        kit_key: u64,
        focus_min: BlockPos,
        focus_max: BlockPos,
    ) -> Arc<Self> {
        Self::get_or_build_target(
            store,
            source,
            label,
            from,
            FarTarget::Goal(goal),
            kit,
            kit_key,
            focus_min,
            focus_max,
        )
    }

    pub(crate) fn covers(&self, s: &PlayerState) -> bool {
        self.start_node(s).is_some()
    }

    fn start_node(&self, s: &PlayerState) -> Option<usize> {
        let fx = s.position.x.floor() as i32;
        let fy = (s.position.y + 0.05).floor() as i32;
        let fz = s.position.z.floor() as i32;
        self.cell_node([fx, fy, fz])
    }

    fn cell_node(&self, cell: BlockPos) -> Option<usize> {
        let [fx, fy, fz] = cell;
        let fsx = fx.div_euclid(16);
        let fsz = fz.div_euclid(16);
        let mut best_idx = None;
        let mut best_key = (i32::MAX, f32::INFINITY);
        for sz in (fsz - 1)..=(fsz + 1) {
            for sx in (fsx - 1)..=(fsx + 1) {
                let Some(cands) = self.cols.get(&[sx, sz]) else { continue };
                for &idx in cands {
                    if !self.dist[idx].is_finite() {
                        continue;
                    }
                    let n = &self.nodes[idx];
                    let (dx, _, _) = axis_gap(n.min[0], n.max[0], fx, fx);
                    let (dz, _, _) = axis_gap(n.min[2], n.max[2], fz, fz);
                    let dy = (n.rep[1] - fy).abs();
                    if dx <= 4 && dz <= 4 && dy <= 4 {
                        let gap_pen = (dx + dz) * 100 + dy * 20;
                        let dist_v = self.dist[idx];
                        if gap_pen < best_key.0 || (gap_pen == best_key.0 && dist_v < best_key.1) {
                            best_key = (gap_pen, dist_v);
                            best_idx = Some(idx);
                        }
                    }
                }
            }
        }
        best_idx
    }

    pub(crate) fn cell_dist(&self, cell: BlockPos) -> f32 {
        self.cell_node([cell[0], cell[1] + 1, cell[2]])
            .or_else(|| self.cell_node(cell))
            .map_or(f32::INFINITY, |i| self.dist[i])
    }

    /// Fast `O(1)` local T-to-go query replacing duplicate `TopoField` for bare-legs acting,
    /// smoothly interpolating inside a `4×4` tile toward its next downstream portal.
    pub(crate) fn local_dist(&self, s: &PlayerState) -> f32 {
        let Some(cur) = self.start_node(s) else {
            return f32::INFINITY;
        };
        let n = &self.nodes[cur];
        let fx = s.position.x.floor() as i32;
        let fz = s.position.z.floor() as i32;
        let (gx, _, _) = axis_gap(n.min[0], n.max[0], fx, fx);
        let (gz, _, _) = axis_gap(n.min[2], n.max[2], fz, fz);
        let out_pen = (gx as f32).hypot(gz as f32) * 4.0;
        let d_cur = self.dist[cur] + out_pen;
        let nx = self.next[cur];
        if nx == u32::MAX {
            let hd = ((f64::from(n.rep[0]) + 0.5) - s.position.x)
                .hypot((f64::from(n.rep[2]) + 0.5) - s.position.z) as f32;
            return (d_cur.min(hd * 2.81 + out_pen)).max(0.0);
        }
        let nn = &self.nodes[nx as usize];
        let hd = ((f64::from(nn.rep[0]) + 0.5) - s.position.x)
            .hypot((f64::from(nn.rep[2]) + 0.5) - s.position.z) as f32;
        let dy_up = (f64::from(nn.rep[1]) - s.position.y).max(0.0) as f32;
        let interp = self.dist[nx as usize] + hd * 2.81 + dy_up * 6.0 + out_pen;
        interp.max(d_cur * 0.5)
    }

    /// Fast `O(1)` immediate landing guidance read directly from the folded medium.
    pub(crate) fn local_landing(&self, s: &PlayerState) -> Option<Landing> {
        let mut cur = self.start_node(s)?;
        let start = &self.nodes[cur];
        let mut target = None;
        for _ in 0..8 {
            let nx = self.next[cur];
            if nx == u32::MAX {
                break;
            }
            let nn = &self.nodes[nx as usize];
            if nn.rep[0] != start.rep[0] || nn.rep[2] != start.rep[2] {
                target = Some(nn);
                break;
            }
            cur = nx as usize;
        }
        let tn = target?;
        let off_start_rep = ((s.position.x - (f64::from(start.rep[0]) + 0.5)).powi(2)
            + (s.position.z - (f64::from(start.rep[2]) + 0.5)).powi(2))
            > 1.0;
        let (tx, tz) = if start.area <= 4 && off_start_rep {
            (
                s.position.x.clamp(f64::from(tn.min[0]) + 0.5, f64::from(tn.max[0]) + 0.5),
                s.position.z.clamp(f64::from(tn.min[2]) + 0.5, f64::from(tn.max[2]) + 0.5),
            )
        } else {
            (f64::from(tn.rep[0]) + 0.5, f64::from(tn.rep[2]) + 0.5)
        };
        let dx = tx - s.position.x;
        let dz = tz - s.position.z;
        let d2 = dx * dx + dz * dz;
        (d2 > 1e-6).then(|| Landing {
            yaw: crate::lattice::bracket(dx, dz)[0],
            dist: d2.sqrt(),
            dy: tn.rep[1] - start.rep[1],
            gap: !tn.solid_below,
        })
    }

    pub(crate) fn find_cached(
        store: &GeneratorStore,
        provenance: [u8; 32],
        goal: Goal,
        kit_key: u64,
        from: &PlayerState,
    ) -> Option<Arc<Self>> {
        let key = FarKey { provenance, target: FarTarget::Goal(goal), kit_key };
        let existing = store.far.borrow().fields.get(&key).cloned()?;
        existing.covers(from).then_some(existing)
    }

    #[allow(clippy::too_many_arguments)]
    fn get_or_build_target<S: CorridorSource>(
        store: &GeneratorStore,
        source: &S,
        label: LabelId,
        from: &PlayerState,
        target: FarTarget,
        kit: Option<&KitView>,
        kit_key: u64,
        focus_min: BlockPos,
        focus_max: BlockPos,
    ) -> Arc<Self> {
        let goal = target.goal();
        let provenance = source.provenance();
        let key = FarKey { provenance, target: target.clone(), kit_key };
        if let Some(existing) = store.far.borrow().fields.get(&key) {
            if existing.covers(from) {
                return Arc::clone(existing);
            }
        }

        let fx = from.position.x.floor() as i32;
        let fy = from.position.y.floor() as i32;
        let fz = from.position.z.floor() as i32;
        let gx = goal.cell[0];
        let gy = goal.cell[1];
        let gz = goal.cell[2];
        let is_frontier = matches!(target, FarTarget::Frontier(_));
        let h_dist = f64::from((gx - fx).abs()).hypot(f64::from((gz - fz).abs()));
        let legs = Legs::of(store, label, source, from).unwrap_or(Legs { h: 2.81, up: 6.19, down: 0.0, reach: 4 });
        let cushioned = kit.is_some_and(|kv| kv.makes(FieldEdit::Cushion, kv.spec.counts()));
        let depth = if cushioned { i32::MAX } else { (from.profile.safe_fall_distance + f64::from(from.health)).ceil() as i32 };
        let safe = ObservedWorld::new(source);
        let seg_dx = f64::from(gx - fx);
        let seg_dz = f64::from(gz - fz);
        let seg_len2 = (seg_dx * seg_dx + seg_dz * seg_dz).max(1.0);

        let build_pass = |corridor_only: bool| -> Arc<Self> {
            let pad_xz = if corridor_only {
                (h_dist as i32 / 2 + 16).clamp(24, 96)
            } else {
                (h_dist as i32 / 3 + 48).clamp(64, 160)
            };
            let (pad_y_lo, pad_y_hi) = if corridor_only { (24, 24) } else { (48, 32) };
            let (mut lo, mut hi) = source.bounds_box().unwrap_or((
                [focus_min[0].min(gx) - pad_xz, focus_min[1].min(gy) - pad_y_lo, focus_min[2].min(gz) - pad_xz],
                [focus_max[0].max(gx) + pad_xz, focus_max[1].max(gy) + pad_y_hi, focus_max[2].max(gz) + pad_xz],
            ));
            lo[0] = lo[0].max(focus_min[0].min(gx) - pad_xz);
            lo[1] = lo[1].max(focus_min[1].min(gy) - pad_y_lo);
            lo[2] = lo[2].max(focus_min[2].min(gz) - pad_xz);
            hi[0] = hi[0].min(focus_max[0].max(gx) + pad_xz);
            hi[1] = hi[1].min(focus_max[1].max(gy) + pad_y_hi);
            hi[2] = hi[2].min(focus_max[2].max(gz) + pad_xz);

            let smin = lo.map(|v| v.div_euclid(16));
            let smax = hi.map(|v| v.div_euclid(16));

            // 1. Gather or build SectionMedium summaries once per 16^3 section (cached across bots/calls).
            let in_corridor = |sx: i32, sz: i32| -> bool {
                if !corridor_only || is_frontier || h_dist <= 64.0 {
                    return true;
                }
                let cx = f64::from(sx * 16 + 8);
                let cz = f64::from(sz * 16 + 8);
                let df = (cx - f64::from(fx)).hypot(cz - f64::from(fz));
                let dg = (cx - f64::from(gx)).hypot(cz - f64::from(gz));
                if df <= 32.0 || dg <= 32.0 {
                    return true;
                }
                let t = (((cx - f64::from(fx)) * seg_dx + (cz - f64::from(fz)) * seg_dz) / seg_len2).clamp(0.0, 1.0);
                let px = f64::from(fx) + t * seg_dx;
                let pz = f64::from(fz) + t * seg_dz;
                (cx - px).hypot(cz - pz) <= 48.0
            };

            let mut had_missing_section = false;
            let mut sec_map: HashMap<BlockPos, Arc<SectionMedium>> = HashMap::new();
            for sz in smin[2]..=smax[2] {
                for sx in smin[0]..=smax[0] {
                    if !in_corridor(sx, sz) {
                        continue;
                    }
                    for sy in smin[1]..=smax[1] {
                        let sec = [sx, sy, sz];
                        let cached = store.far.borrow().sections.get(&(provenance, sec)).cloned();
                        match cached {
                            Some(s) => { sec_map.insert(sec, s); }
                            None => {
                                if let Some(built) = SectionMedium::build(source, sec) {
                                    let arc = Arc::new(built);
                                    store.far.borrow_mut().sections.insert((provenance, sec), Arc::clone(&arc));
                                    sec_map.insert(sec, arc);
                                } else {
                                    had_missing_section = true;
                                }
                            }
                        }
                    }
                }
            }

            // 2. For large loaded worlds (>160 blocks), run coarse section-component routing first
            //    so the portal graph narrows to a +/-1 section corridor tube while preserving bridges.
            let allowed_secs: Option<HashSet<BlockPos>> = if !is_frontier && h_dist > 160.0 && sec_map.len() > 240 {
                let fs = [fx.div_euclid(16), fy.div_euclid(16), fz.div_euclid(16)];
                let gs = [gx.div_euclid(16), gy.div_euclid(16), gz.div_euclid(16)];
                coarse_section_tube(store, provenance, source, &sec_map, fs, gs)
            } else {
                None
            };

            let mut nodes = Vec::new();
            let mut cols: HashMap<[i32; 2], Vec<usize>> = HashMap::new();
            let mut sec_base: HashMap<BlockPos, usize> = HashMap::new();
            for sz in smin[2]..=smax[2] {
                for sx in smin[0]..=smax[0] {
                    let mut col_ids = Vec::new();
                    for sy in smin[1]..=smax[1] {
                        let sec = [sx, sy, sz];
                        if allowed_secs.as_ref().is_some_and(|set| !set.contains(&sec)) {
                            continue;
                        }
                        let Some(sm) = sec_map.get(&sec) else { continue };
                        if sm.nodes.is_empty() {
                            continue;
                        }
                        let base = nodes.len();
                        sec_base.insert(sec, base);
                        nodes.extend(sm.nodes.iter().cloned());
                        col_ids.extend(base..nodes.len());
                    }
                    if !col_ids.is_empty() {
                        cols.insert([sx, sz], col_ids);
                    }
                }
            }

            // 3. Assemble cached reverse adjacency from precomputed `local_edges` + `border_edges`
            //    (ZERO live `way_clear` calls during backward search!).
            let n = nodes.len();
            let mut rev_adj: Vec<Vec<(usize, f32, bool)>> = vec![Vec::new(); n];
            let edge_price = |h_dist: f32, dy: i8, kind: FarEdgeKind| -> Option<(f32, bool)> {
                if i32::from(dy) > 1 || (depth != i32::MAX && i32::from(-dy) > depth) {
                    return None;
                }
                let base = h_dist * legs.h + if dy > 0 { legs.up } else { legs.down * ((-dy).max(0) as f32) };
                match kind {
                    FarEdgeKind::Walk => Some((base, false)),
                    FarEdgeKind::Jump => Some((base + 6.0, false)),
                    FarEdgeKind::Drop => Some((base + 0.5, false)),
                    FarEdgeKind::Clearable { from: uc, to: vc } => {
                        let kv = kit?;
                        safe.reset_missing();
                        let bl = blockers(&safe, uc, vc);
                        if safe.check().is_err() || bl.is_empty() {
                            return None;
                        }
                        let (et, _) = kv.edge(&safe, &bl, FieldEdit::Clear)?;
                        if safe.check().is_err() {
                            return None;
                        }
                        Some((base + et, true))
                    }
                }
            };

            {
                let mut far_cache = store.far.borrow_mut();
                for (&sec_b, &base_b) in &sec_base {
                    let smb = &sec_map[&sec_b];
                    for le in &smb.local_edges {
                        if let Some((w, is_ed)) = edge_price(le.h_dist, le.dy, le.kind) {
                            rev_adj[base_b + le.to as usize].push((base_b + le.from as usize, w, is_ed));
                        }
                    }
                    for dsz in -1..=1 {
                        for dsx in -1..=1 {
                            for dsy in -1..=2 {
                                if dsx == 0 && dsy == 0 && dsz == 0 {
                                    continue;
                                }
                                let sec_a = [sec_b[0] + dsx, sec_b[1] + dsy, sec_b[2] + dsz];
                                let (Some(&base_a), Some(sma)) = (sec_base.get(&sec_a), sec_map.get(&sec_a)) else {
                                    continue;
                                };
                                let bedges = far_cache.get_or_build_border(provenance, source, sma, smb);
                                for be in bedges.iter() {
                                    if let Some((w, is_ed)) = edge_price(be.h_dist, be.dy, be.kind) {
                                        rev_adj[base_b + be.to_idx as usize].push((base_a + be.from_idx as usize, w, is_ed));
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let mut dist = vec![f32::INFINITY; n];
            let mut next = vec![u32::MAX; n];
            let mut edits = vec![u16::MAX; n];
            let mut heap: BinaryHeap<Reverse<(u32, u16, usize)>> = BinaryHeap::new();
            let mut frontier_cell: Option<BlockPos> = None;

            if is_frontier {
                // Seed perimeter loaded nodes whose horizontal neighbor in goal direction is unloaded.
                let dir_x = (gx - fx).signum();
                let dir_z = (gz - fz).signum();
                let mut ranked_frontier: Vec<(f32, usize, BlockPos)> = Vec::new();
                for (&sec, &base) in &sec_base {
                    let sm = &sec_map[&sec];
                    let adj_unloaded = (dir_x != 0
                        && !source.loaded([(sec[0] + dir_x) * 16, sec[1] * 16, sec[2] * 16]))
                        || (dir_z != 0
                            && !source.loaded([sec[0] * 16, sec[1] * 16, (sec[2] + dir_z) * 16]));
                    if !adj_unloaded {
                        continue;
                    }
                    for (li, nd) in sm.nodes.iter().enumerate() {
                        let rem_x = f64::from(gx - nd.rep[0]);
                        let rem_z = f64::from(gz - nd.rep[2]);
                        let rem = (rem_x.hypot(rem_z)) as f32 * legs.h + (gy - nd.rep[1]).abs() as f32 * 2.0;
                        let miss = [
                            nd.rep[0] + if dir_x != 0 { dir_x * 4 } else { 0 },
                            nd.rep[1],
                            nd.rep[2] + if dir_z != 0 { dir_z * 4 } else { 0 },
                        ];
                        let miss = if !source.loaded(miss) {
                            miss
                        } else {
                            [sec[0] * 16 + dir_x * 16, sec[1] * 16, sec[2] * 16 + dir_z * 16]
                        };
                        ranked_frontier.push((rem, base + li, miss));
                    }
                }
                ranked_frontier.sort_by(|a, b| a.0.total_cmp(&b.0));
                if let Some(&(_, _, mc)) = ranked_frontier.first() {
                    frontier_cell = Some(if !source.loaded(mc) { mc } else { goal.cell });
                }
                for &(rem, idx, _) in ranked_frontier.iter().take(64) {
                    if rem < dist[idx] {
                        dist[idx] = rem;
                        edits[idx] = 0;
                        heap.push(Reverse((rem.to_bits(), 0, idx)));
                    }
                }
            } else {
                // Seed nodes covering/adjacent to goal.cell.
                for sx in (gx.div_euclid(16) - 1)..=(gx.div_euclid(16) + 1) {
                    for sz in (gz.div_euclid(16) - 1)..=(gz.div_euclid(16) + 1) {
                        let Some(ids) = cols.get(&[sx, sz]) else { continue };
                        for &idx in ids {
                            let node = &nodes[idx];
                            let (dx, _, _) = axis_gap(node.min[0], node.max[0], gx, gx);
                            let (dz, _, _) = axis_gap(node.min[2], node.max[2], gz, gz);
                            let dy = (node.rep[1] - gy).abs();
                            if dx <= 1 && dz <= 1 && dy <= 2 {
                                let d0 = (dx as f32).hypot(dz as f32) * legs.h;
                                if d0 < dist[idx] {
                                    dist[idx] = d0;
                                    edits[idx] = 0;
                                    heap.push(Reverse((d0.to_bits(), 0, idx)));
                                }
                            }
                        }
                    }
                }
            }

            let use_early_stop = n > 6_000;
            let mut settled_from_d: Option<f32> = None;
            while let Some(Reverse((bits, ev, vi))) = heap.pop() {
                let dv = f32::from_bits(bits);
                if dv != dist[vi] || ev != edits[vi] {
                    continue;
                }
                let vn = &nodes[vi];
                if use_early_stop {
                    if (vn.rep[0] - fx).abs() <= 8 && (vn.rep[2] - fz).abs() <= 8 && (vn.rep[1] - fy).abs() <= 4 {
                        settled_from_d = Some(settled_from_d.map_or(dv, |b| b.min(dv)));
                    }
                    if settled_from_d.is_some_and(|sd| dv > sd + 48.0) {
                        break;
                    }
                }
                for &(ui, w, is_ed) in &rev_adj[vi] {
                    let nd = dv + w;
                    let ne = ev.saturating_add(u16::from(is_ed));
                    if nd < dist[ui] || (nd == dist[ui] && ne < edits[ui]) {
                        dist[ui] = nd;
                        edits[ui] = ne;
                        next[ui] = vi as u32;
                        heap.push(Reverse((nd.to_bits(), ne, ui)));
                    }
                }
            }

            Arc::new(Self {
                nodes,
                cols,
                dist,
                next,
                min_sec: smin,
                max_sec: smax,
                is_frontier,
                had_missing_section,
                frontier_cell,
            })
        };

        let mut built = build_pass(true);
        if !built.covers(from) {
            let widened = build_pass(false);
            if widened.covers(from) {
                built = widened;
            }
        }
        let mut cache = store.far.borrow_mut();
        cache.builds += 1;
        cache.fields.insert(key, Arc::clone(&built));
        built
    }

    /// Extract up to 3 ranked horizon waypoint candidates along `self.next`,
    /// preferring wide flat ground (`solid_below && area >= 4`) while preserving 1-wide bridges.
    pub(crate) fn next_horizons(
        &self,
        from: &PlayerState,
        goal: Goal,
        preferred_blocks: f64,
    ) -> List<(Goal, u64), 3> {
        let mut out = List::new();
        let Some(mut cur) = self.start_node(from) else { return out };
        let start_dist = self.dist[cur];
        let goal_c = goal.center();
        let horiz_to_goal = (from.position.x - goal_c.x).hypot(from.position.z - goal_c.z);
        if !self.is_frontier && horiz_to_goal <= preferred_blocks + 6.0 {
            return out;
        }

        let targets = [preferred_blocks, (preferred_blocks * 0.65).max(8.0), preferred_blocks * 1.35];
        let mut best_cand: [Option<(usize, f64)>; 3] = [None; 3];
        let mut visited = HashSet::new();
        let mut steps = 0usize;
        while steps < 4096 && visited.insert(cur) {
            let n = &self.nodes[cur];
            let dx = f64::from(n.rep[0]) + 0.5 - from.position.x;
            let dz = f64::from(n.rep[2]) + 0.5 - from.position.z;
            let hd = dx.hypot(dz);
            let rem_goal = (f64::from(n.rep[0]) + 0.5 - goal_c.x).hypot(f64::from(n.rep[2]) + 0.5 - goal_c.z);
            let makes_progress = self.dist[cur] + 3.0 < start_dist;

            if makes_progress && (self.is_frontier || rem_goal > 10.0) {
                for (slot, &tgt) in targets.iter().enumerate() {
                    if hd >= (tgt - 5.0).max(5.0) && hd <= tgt + 6.0 {
                        let width_bonus = if n.solid_below && n.area >= 4 { -4.0 } else if n.solid_below { -1.5 } else { 0.0 };
                        let sc = (hd - tgt).abs() + width_bonus;
                        if best_cand[slot].is_none_or(|(_, old)| sc < old) {
                            best_cand[slot] = Some((cur, sc));
                        }
                    }
                }
            }
            if hd > targets[2] + 8.0 {
                break;
            }
            let nx = self.next[cur];
            if nx == u32::MAX {
                break;
            }
            cur = nx as usize;
            steps += 1;
        }

        let mut picked = [usize::MAX; 3];
        for cand in best_cand.into_iter().flatten() {
            let ci = cand.0;
            if picked.contains(&ci) {
                continue;
            }
            let cn = &self.nodes[ci];
            let tg = if cn.solid_below {
                Goal { face: Some(Face::Up), ..Goal::of(below(cn.rep)) }
            } else {
                Goal::of(cn.rep)
            };
            let rem_ticks = self.dist[ci].ceil().max(0.0) as u64;
            picked[out.len()] = ci;
            out.push((tg, rem_ticks));
            if out.len() == 3 {
                break;
            }
        }
        out
    }

    #[allow(dead_code)]
    pub(crate) fn next_horizon(&self, from: &PlayerState, goal: Goal, window_blocks: f64) -> Option<(Goal, u64)> {
        self.next_horizons(from, goal, window_blocks).first().copied()
    }
}

/// Fast coarse section-component A* for 160+ block trips: narrows large worlds to the +/-1
/// section tube around the winning component sequence while keeping disconnected bridges exact.
fn coarse_section_tube(
    store: &GeneratorStore,
    provenance: [u8; 32],
    w: &impl World,
    sec_map: &HashMap<BlockPos, Arc<SectionMedium>>,
    start_sec: BlockPos,
    goal_sec: BlockPos,
) -> Option<HashSet<BlockPos>> {
    let snap_sec = |s: BlockPos| -> Option<BlockPos> {
        for dy in [0, -1, 1, -2, 2] {
            let cand = [s[0], s[1] + dy, s[2]];
            if sec_map.get(&cand).is_some_and(|sm| !sm.nodes.is_empty()) {
                return Some(cand);
            }
        }
        None
    };
    let start_sec = snap_sec(start_sec)?;
    let goal_sec = snap_sec(goal_sec)?;
    let mut g_dist: HashMap<BlockPos, f32> = HashMap::new();
    let mut parent: HashMap<BlockPos, BlockPos> = HashMap::new();
    let mut heap: BinaryHeap<Reverse<(u32, BlockPos)>> = BinaryHeap::new();
    let mut far_cache = store.far.borrow_mut();

    let h_est = |s: BlockPos| -> f32 {
        (((goal_sec[0] - s[0]).abs() + (goal_sec[2] - s[2]).abs()) as f32) * 16.0
    };
    g_dist.insert(goal_sec, 0.0);
    heap.push(Reverse((h_est(goal_sec).to_bits(), goal_sec)));

    while let Some(Reverse((_, cur))) = heap.pop() {
        let cur_g = g_dist[&cur];
        if cur == start_sec {
            let mut tube = HashSet::new();
            let mut walk = Some(start_sec);
            while let Some(s) = walk {
                for dz in -1..=1 {
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            tube.insert([s[0] + dx, s[1] + dy, s[2] + dz]);
                        }
                    }
                }
                walk = parent.get(&s).copied();
            }
            for dz in -2..=2 {
                for dy in -2..=2 {
                    for dx in -2..=2 {
                        tube.insert([start_sec[0] + dx, start_sec[1] + dy, start_sec[2] + dz]);
                        tube.insert([goal_sec[0] + dx, goal_sec[1] + dy, goal_sec[2] + dz]);
                    }
                }
            }
            return Some(tube);
        }
        let Some(cur_sm) = sec_map.get(&cur) else { continue };
        for dsz in -1..=1 {
            for dsx in -1..=1 {
                for dsy in -1..=1 {
                    if dsx == 0 && dsy == 0 && dsz == 0 {
                        continue;
                    }
                    let nb = [cur[0] + dsx, cur[1] + dsy, cur[2] + dsz];
                    let Some(nb_sm) = sec_map.get(&nb) else { continue };
                    if nb_sm.nodes.is_empty() {
                        continue;
                    }
                    let edges = far_cache.get_or_build_border(provenance, w, nb_sm, cur_sm);
                    if edges.is_empty() {
                        continue;
                    }
                    let step_cost = (((dsx * 16) as f32).hypot((dsz * 16) as f32)).max(8.0);
                    let ng = cur_g + step_cost;
                    if ng < g_dist.get(&nb).copied().unwrap_or(f32::INFINITY) {
                        g_dist.insert(nb, ng);
                        parent.insert(nb, cur);
                        heap.push(Reverse(((ng + (((nb[0] - start_sec[0]) * 16) as f32).hypot(((nb[2] - start_sec[2]) * 16) as f32)).to_bits(), nb)));
                    }
                }
            }
        }
    }
    None
}

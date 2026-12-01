//! Gallo-style B-hypergraph `(min, +)` / `(max, +)` relaxation, lazy backward
//! causal cones, and incremental dirty repair (`1-5 us` target).

use std::collections::{BinaryHeap, HashSet};
use std::cmp::Reverse;

use crate::{
    bitboard::{EdgeBits, NodeBits},
    loader::Hypergraph,
    schema::*,
};

pub const INF_T: u32 = u32::MAX / 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncMode {
    /// Serial single actor: prerequisite T sums along distinct source travels,
    /// or adds craft ticks on top of max prerequisite arrival.
    SingleActor,
    /// Multi-limb / parallel gathering: prerequisites arrive in `(max, +)` + step ticks.
    ParallelMaxPlus,
}

#[derive(Clone, Debug)]
pub struct TropicalField {
    pub node_t: Vec<u32>,
    pub tag_t: Vec<u32>,
    pub best_edge: Vec<Option<EdgeId>>,
    pub best_source: Vec<Option<usize>>,
}

impl TropicalField {
    pub fn build_consumers(graph: &Hypergraph) -> Vec<Vec<EdgeId>> {
        let mut cons = vec![Vec::new(); graph.items.len()];
        let mut seen: HashSet<u64> = HashSet::new();
        for edge in &graph.edges {
            if edge.status != Status::Found {
                continue;
            }
            for term in graph.edge_inputs(edge.id) {
                match term.target {
                    QtyRef::Item(nid) => {
                        let key = ((nid.0 as u64) << 32) | (edge.id.0 as u64);
                        if seen.insert(key) {
                            cons[nid.0 as usize].push(edge.id);
                        }
                    }
                    QtyRef::Tag(tid) => {
                        for &nid in &graph.tag_member_lists[tid.0 as usize] {
                            let key = ((nid.0 as u64) << 32) | (edge.id.0 as u64);
                            if seen.insert(key) {
                                cons[nid.0 as usize].push(edge.id);
                            }
                        }
                    }
                }
            }
            if let Some(cat) = graph.edge_catalyst_ref(edge.id) {
                match cat {
                    QtyRef::Item(nid) => {
                        let key = ((nid.0 as u64) << 32) | (edge.id.0 as u64);
                        if seen.insert(key) {
                            cons[nid.0 as usize].push(edge.id);
                        }
                    }
                    QtyRef::Tag(tid) => {
                        for &nid in &graph.tag_member_lists[tid.0 as usize] {
                            let key = ((nid.0 as u64) << 32) | (edge.id.0 as u64);
                            if seen.insert(key) {
                                cons[nid.0 as usize].push(edge.id);
                            }
                        }
                    }
                }
            }
        }
        cons
    }

    pub fn is_trade_allowed(
        graph: &Hypergraph,
        eid: EdgeId,
        traders: &[TraderPresence],
    ) -> bool {
        let Some(tm) = graph.trade_info(eid) else {
            return false;
        };
        traders.iter().any(|tr| {
            graph.trade_prof_id(&tr.profession) == Some(tm.prof_id) && tm.level <= tr.max_level
        })
    }

    #[inline]
    pub fn edge_needs_catalyst(edge: &Hyperedge, require_station_catalysts: bool) -> bool {
        edge.kind == EdgeKind::LawEffect || (require_station_catalysts && edge.station != Station::None)
    }

    pub fn relax_all(
        graph: &Hypergraph,
        consumers: &[Vec<EdgeId>],
        sources: &[WorldSource],
        initial_inv: &[(NodeId, u32)],
        station_penalties: &[u32; 10],
        mode: SyncMode,
    ) -> Self {
        Self::relax_all_with(
            graph,
            consumers,
            sources,
            initial_inv,
            station_penalties,
            mode,
            &[],
            false,
        )
    }

    pub fn relax_all_with(
        graph: &Hypergraph,
        consumers: &[Vec<EdgeId>],
        sources: &[WorldSource],
        initial_inv: &[(NodeId, u32)],
        station_penalties: &[u32; 10],
        mode: SyncMode,
        traders: &[TraderPresence],
        require_station_catalysts: bool,
    ) -> Self {
        let n = graph.items.len();
        let m = graph.edges.len();
        let mut node_t = vec![INF_T; n];
        let mut tag_t = vec![INF_T; graph.tag_names.len()];
        let mut best_edge = vec![None; n];
        let mut best_source = vec![None; n];
        let mut heap: BinaryHeap<Reverse<(u32, u16)>> = BinaryHeap::with_capacity(256);

        let update_tags = |nid: usize, t: u32, tag_t: &mut [u32]| {
            for tid in graph.node_tags[nid].iter_ones() {
                if t < tag_t[tid] {
                    tag_t[tid] = t;
                }
            }
        };

        for &(nid, cnt) in initial_inv {
            if cnt > 0 && (nid.0 as usize) < n && node_t[nid.0 as usize] > 0 {
                node_t[nid.0 as usize] = 0;
                update_tags(nid.0 as usize, 0, &mut tag_t);
                heap.push(Reverse((0, nid.0)));
            }
        }

        let mut gated_sources = Vec::new();
        for (sidx, src) in sources.iter().enumerate() {
            let idx = src.node.0 as usize;
            if idx >= n {
                continue;
            }
            if let Some(cat) = src.required_catalyst {
                let cat_t = match cat {
                    QtyRef::Item(cn) => node_t[cn.0 as usize],
                    QtyRef::Tag(ct) => tag_t[ct.0 as usize],
                };
                if cat_t >= INF_T {
                    gated_sources.push(sidx);
                    continue;
                }
                let t = src.travel_p50.max(cat_t).saturating_add(src.per_unit_ticks);
                if t < node_t[idx] {
                    node_t[idx] = t;
                    update_tags(idx, t, &mut tag_t);
                    best_source[idx] = Some(sidx);
                    best_edge[idx] = None;
                    heap.push(Reverse((t, src.node.0)));
                }
            } else {
                let t = src.travel_p50.saturating_add(src.per_unit_ticks);
                if t < node_t[idx] {
                    node_t[idx] = t;
                    update_tags(idx, t, &mut tag_t);
                    best_source[idx] = Some(sidx);
                    best_edge[idx] = None;
                    heap.push(Reverse((t, src.node.0)));
                }
            }
        }

        // Gallo unmet-input tracking per edge (count of distinct input terms still at INF_T)
        let mut unmet = vec![0u16; m];
        for edge in &graph.edges {
            let active = edge.status == Status::Found
                && match edge.kind {
                    EdgeKind::Recipe | EdgeKind::LawEffect => true,
                    EdgeKind::Trade => Self::is_trade_allowed(graph, edge.id, traders),
                    _ => false,
                };
            if active {
                unmet[edge.id.0 as usize] = edge.input_len;
            } else {
                unmet[edge.id.0 as usize] = u16::MAX;
            }
        }
        let mut term_ready = vec![false; graph.inputs.len()];
        let mut settled = NodeBits::new();

        while let Some(Reverse((cur_t, nid_raw))) = heap.pop() {
            let u = nid_raw as usize;
            if cur_t > node_t[u] || settled.contains(u) {
                continue;
            }
            settled.set(u);

            // Unlock any mining/gated sources whose catalyst just became reachable
            if !gated_sources.is_empty() {
                let mut i = 0;
                while i < gated_sources.len() {
                    let sidx = gated_sources[i];
                    let src = &sources[sidx];
                    if let Some(cat) = src.required_catalyst {
                        let cat_t = match cat {
                            QtyRef::Item(cn) => node_t[cn.0 as usize],
                            QtyRef::Tag(ct) => tag_t[ct.0 as usize],
                        };
                        if cat_t < INF_T {
                            let idx = src.node.0 as usize;
                            let t = src.travel_p50.max(cat_t).saturating_add(src.per_unit_ticks);
                            if t < node_t[idx] {
                                node_t[idx] = t;
                                update_tags(idx, t, &mut tag_t);
                                best_source[idx] = Some(sidx);
                                best_edge[idx] = None;
                                heap.push(Reverse((t, src.node.0)));
                            }
                            gated_sources.swap_remove(i);
                            continue;
                        }
                    }
                    i += 1;
                }
            }

            for &eid in &consumers[u] {
                let e = &graph.edges[eid.0 as usize];
                if unmet[eid.0 as usize] == u16::MAX {
                    continue;
                }
                let mut all_ready = true;
                let mut max_in = 0u32;
                let mut sum_in = 0u32;

                if Self::edge_needs_catalyst(e, require_station_catalysts) {
                    if let Some(cat) = graph.edge_catalyst_ref(eid) {
                        let cat_t = match cat {
                            QtyRef::Item(cn) => node_t[cn.0 as usize],
                            QtyRef::Tag(ct) => tag_t[ct.0 as usize],
                        };
                        if cat_t >= INF_T {
                            continue;
                        }
                        max_in = max_in.max(cat_t);
                    }
                }

                let in_start = e.input_start as usize;
                let in_end = in_start + e.input_len as usize;
                for idx in in_start..in_end {
                    let term = graph.inputs[idx];
                    let t_val = match term.target {
                        QtyRef::Item(req) => node_t[req.0 as usize],
                        QtyRef::Tag(tid) => tag_t[tid.0 as usize],
                    };
                    if t_val >= INF_T {
                        all_ready = false;
                        break;
                    }
                    if !term_ready[idx] {
                        term_ready[idx] = true;
                        unmet[eid.0 as usize] = unmet[eid.0 as usize].saturating_sub(1);
                    }
                    max_in = max_in.max(t_val);
                    sum_in = sum_in.saturating_add(t_val);
                }

                if !all_ready {
                    continue;
                }

                let base_in = match mode {
                    SyncMode::SingleActor => {
                        max_in.max(sum_in.min(max_in.saturating_add(sum_in / 4)))
                    }
                    SyncMode::ParallelMaxPlus => max_in,
                };
                let st_pen = station_penalties[e.station as usize];
                let cand_t = base_in
                    .saturating_add(e.base_ticks)
                    .saturating_add(st_pen);

                for out in graph.edge_outputs(eid) {
                    if let QtyRef::Item(out_id) = out.target {
                        let v = out_id.0 as usize;
                        if cand_t < node_t[v] {
                            node_t[v] = cand_t;
                            update_tags(v, cand_t, &mut tag_t);
                            best_edge[v] = Some(eid);
                            best_source[v] = None;
                            heap.push(Reverse((cand_t, out_id.0)));
                        }
                    }
                }
            }
        }

        Self {
            node_t,
            tag_t,
            best_edge,
            best_source,
        }
    }

    /// Incremental dirty repair when a single source's T improves (e.g., new chunk/chest spotted).
    /// Returns the number of nodes updated (`1-5 us` typical).
    pub fn incremental_update_source(
        &mut self,
        graph: &Hypergraph,
        consumers: &[Vec<EdgeId>],
        sources: &[WorldSource],
        source_idx: usize,
        station_penalties: &[u32; 10],
        mode: SyncMode,
    ) -> usize {
        self.incremental_update_source_with(
            graph,
            consumers,
            sources,
            source_idx,
            station_penalties,
            mode,
            &[],
            false,
        )
    }

    pub fn incremental_update_source_with(
        &mut self,
        graph: &Hypergraph,
        consumers: &[Vec<EdgeId>],
        sources: &[WorldSource],
        source_idx: usize,
        station_penalties: &[u32; 10],
        mode: SyncMode,
        traders: &[TraderPresence],
        require_station_catalysts: bool,
    ) -> usize {
        let src = &sources[source_idx];
        let u = src.node.0 as usize;
        if u >= self.node_t.len() {
            return 0;
        }
        let cat_t = match src.required_catalyst {
            None => 0,
            Some(QtyRef::Item(cn)) => self.node_t[cn.0 as usize],
            Some(QtyRef::Tag(ct)) => self.tag_t[ct.0 as usize],
        };
        if cat_t >= INF_T {
            return 0;
        }
        let new_t = src.travel_p50.max(cat_t).saturating_add(src.per_unit_ticks);
        if new_t >= self.node_t[u] {
            return 0;
        }
        self.node_t[u] = new_t;
        for tid in graph.node_tags[u].iter_ones() {
            if new_t < self.tag_t[tid] {
                self.tag_t[tid] = new_t;
            }
        }
        self.best_source[u] = Some(source_idx);
        self.best_edge[u] = None;

        let mut heap: BinaryHeap<Reverse<(u32, u16)>> = BinaryHeap::with_capacity(64);
        heap.push(Reverse((new_t, src.node.0)));
        let mut touched = 1usize;

        while let Some(Reverse((cur_t, nid_raw))) = heap.pop() {
            let nu = nid_raw as usize;
            if cur_t > self.node_t[nu] {
                continue;
            }
            for &eid in &consumers[nu] {
                let e = &graph.edges[eid.0 as usize];
                if e.status != Status::Found {
                    continue;
                }
                let allowed = match e.kind {
                    EdgeKind::Recipe | EdgeKind::LawEffect => true,
                    EdgeKind::Trade => Self::is_trade_allowed(graph, eid, traders),
                    _ => false,
                };
                if !allowed {
                    continue;
                }
                let mut max_in = 0u32;
                let mut sum_in = 0u32;
                let mut ready = true;
                if Self::edge_needs_catalyst(e, require_station_catalysts) {
                    if let Some(cat) = graph.edge_catalyst_ref(eid) {
                        let ct = match cat {
                            QtyRef::Item(cn) => self.node_t[cn.0 as usize],
                            QtyRef::Tag(ctid) => self.tag_t[ctid.0 as usize],
                        };
                        if ct >= INF_T {
                            continue;
                        }
                        max_in = max_in.max(ct);
                    }
                }
                for &term in graph.edge_inputs(eid) {
                    let t_val = match term.target {
                        QtyRef::Item(req) => self.node_t[req.0 as usize],
                        QtyRef::Tag(tid) => self.tag_t[tid.0 as usize],
                    };
                    if t_val >= INF_T {
                        ready = false;
                        break;
                    }
                    max_in = max_in.max(t_val);
                    sum_in = sum_in.saturating_add(t_val);
                }
                if !ready {
                    continue;
                }
                let base_in = match mode {
                    SyncMode::SingleActor => max_in.max(sum_in.min(max_in.saturating_add(sum_in / 4))),
                    SyncMode::ParallelMaxPlus => max_in,
                };
                let cand_t = base_in
                    .saturating_add(e.base_ticks)
                    .saturating_add(station_penalties[e.station as usize]);
                for out in graph.edge_outputs(eid) {
                    if let QtyRef::Item(out_id) = out.target {
                        let v = out_id.0 as usize;
                        if cand_t < self.node_t[v] {
                            self.node_t[v] = cand_t;
                            for tid in graph.node_tags[v].iter_ones() {
                                if cand_t < self.tag_t[tid] {
                                    self.tag_t[tid] = cand_t;
                                }
                            }
                            self.best_edge[v] = Some(eid);
                            self.best_source[v] = None;
                            heap.push(Reverse((cand_t, out_id.0)));
                            touched += 1;
                        }
                    }
                }
            }
        }
        touched
    }

    pub fn backward_cone(
        &self,
        graph: &Hypergraph,
        goal_nodes: &[NodeId],
        max_edges: usize,
    ) -> EdgeBits {
        self.backward_cone_with(graph, &[], goal_nodes, max_edges, &[], false)
    }

    /// Lazily extracts the active backward causal cone reachable from `goal_nodes`,
    /// following recipe/law/trade prerequisites AND catalyst dependencies (`WorldSource` mining
    /// tiers + station/law catalysts) without materializing the full product graph.
    pub fn backward_cone_with(
        &self,
        graph: &Hypergraph,
        sources: &[WorldSource],
        goal_nodes: &[NodeId],
        max_edges: usize,
        traders: &[TraderPresence],
        require_station_catalysts: bool,
    ) -> EdgeBits {
        let mut active_edges = EdgeBits::new();
        let mut visited_nodes = NodeBits::new();
        let mut stack: Vec<NodeId> = goal_nodes.to_vec();
        let mut count = 0usize;

        let push_qty = |target: QtyRef, stack: &mut Vec<NodeId>, visited: &NodeBits| match target {
            QtyRef::Item(req) => {
                if !visited.contains(req.0 as usize) {
                    stack.push(req);
                }
            }
            QtyRef::Tag(tid) => {
                let mut best_cand = None;
                let mut best_t = INF_T;
                for &cand in &graph.tag_member_lists[tid.0 as usize] {
                    let ct = self.node_t[cand.0 as usize];
                    if ct < best_t {
                        best_t = ct;
                        best_cand = Some(cand);
                    }
                }
                if let Some(cand) = best_cand {
                    if !visited.contains(cand.0 as usize) {
                        stack.push(cand);
                    }
                }
            }
        };

        while let Some(nid) = stack.pop() {
            if visited_nodes.contains(nid.0 as usize) {
                continue;
            }
            visited_nodes.set(nid.0 as usize);

            // If this node has a world source gated by a mining catalyst, pull that catalyst's cone too
            for src in sources {
                if src.node == nid {
                    if let Some(cat) = src.required_catalyst {
                        push_qty(cat, &mut stack, &visited_nodes);
                    }
                }
            }

            for &eid in graph.producers(nid) {
                if count >= max_edges {
                    return active_edges;
                }
                let e = &graph.edges[eid.0 as usize];
                if e.status != Status::Found {
                    continue;
                }
                let allowed = match e.kind {
                    EdgeKind::Recipe | EdgeKind::LawEffect => true,
                    EdgeKind::Trade => Self::is_trade_allowed(graph, eid, traders),
                    _ => false,
                };
                if !allowed {
                    continue;
                }

                let check_cat = Self::edge_needs_catalyst(e, require_station_catalysts);
                if check_cat {
                    if let Some(cat) = graph.edge_catalyst_ref(eid) {
                        let ok = match cat {
                            QtyRef::Item(cn) => self.node_t[cn.0 as usize] < INF_T,
                            QtyRef::Tag(ct) => self.tag_t[ct.0 as usize] < INF_T,
                        };
                        if !ok {
                            continue;
                        }
                    }
                }

                let mut inputs_ok = true;
                for &term in graph.edge_inputs(eid) {
                    let reachable = match term.target {
                        QtyRef::Item(req) => self.node_t[req.0 as usize] < INF_T,
                        QtyRef::Tag(tid) => self.tag_t[tid.0 as usize] < INF_T,
                    };
                    if !reachable {
                        inputs_ok = false;
                        break;
                    }
                }
                if !inputs_ok {
                    continue;
                }
                if !active_edges.contains(eid.0 as usize) {
                    active_edges.set(eid.0 as usize);
                    count += 1;
                }
                if check_cat {
                    if let Some(cat) = graph.edge_catalyst_ref(eid) {
                        push_qty(cat, &mut stack, &visited_nodes);
                    }
                }
                for &term in graph.edge_inputs(eid) {
                    push_qty(term.target, &mut stack, &visited_nodes);
                }
            }
        }
        active_edges
    }
}

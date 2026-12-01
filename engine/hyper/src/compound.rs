//! Compound word compilation with Agon/Tversky/Egan discipline:
//! - Mint only after seeing a conserved sub-DAG across `>= 2` distinct contexts,
//! - Verify exact token-conserving regeneration on a held-out 3rd scenario,
//! - Track work-unit reduction `C(D | K) < C(D | 0)` and evict non-paying fossils by Lindy lease.

use std::collections::HashMap;

use crate::{
    loader::Hypergraph,
    schema::*,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompoundStep {
    pub edge: EdgeId,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FamilyBridge {
    pub step_idx: usize,
    pub out_tag: TagId,
    pub produced_node: NodeId,
    pub needed_out_qty: u32,
}

#[derive(Clone, Debug)]
pub struct CompoundWord {
    pub id: CompoundId,
    pub signature: Vec<u32>,
    pub steps: Vec<CompoundStep>,
    pub bridges: Vec<FamilyBridge>,
    pub net_inputs: Vec<(QtyRef, u32)>,
    pub net_outputs: Vec<(NodeId, u32)>,
    pub base_ticks: u32,
    pub stations_mask: u16,
    pub contexts_seen: u32,
    pub verified_regenerations: u32,
    pub work_saved_total: u64,
    pub lindy_lease: u32,
}

/// Checks exact token conservation for an arbitrary ordered `steps` slice against `net_outputs`
/// and returns `(ok, concrete_external_inputs)` if valid.
pub fn verify_steps_and_extract_inputs(
    graph: &Hypergraph,
    steps: &[CompoundStep],
    net_outputs: &[(NodeId, u32)],
    available_inputs: &[(NodeId, u32)],
) -> Option<Vec<(QtyRef, u32)>> {
    let mut bal: HashMap<NodeId, i64> = HashMap::new();
    let mut consumed_from_avail: HashMap<NodeId, u32> = HashMap::new();
    for &(nid, q) in available_inputs {
        *bal.entry(nid).or_insert(0) += q as i64;
    }
    let init_bal = bal.clone();

    for step in steps {
        let e = &graph.edges[step.edge.0 as usize];
        if e.status != Status::Found {
            return None;
        }
        for &inp in graph.edge_inputs(step.edge) {
            let need = (inp.count as i64) * (step.count as i64);
            match inp.target {
                QtyRef::Item(nid) => {
                    *bal.entry(nid).or_insert(0) -= need;
                }
                QtyRef::Tag(tid) => {
                    let chosen = graph.tag_member_lists[tid.0 as usize]
                        .iter()
                        .copied()
                        .max_by_key(|n| bal.get(n).copied().unwrap_or(0))?;
                    if bal.get(&chosen).copied().unwrap_or(0) < need {
                        return None;
                    }
                    *bal.entry(chosen).or_insert(0) -= need;
                }
            }
        }
        for &out in graph.edge_outputs(step.edge) {
            if let QtyRef::Item(nid) = out.target {
                *bal.entry(nid).or_insert(0) += (out.count as i64) * (step.count as i64);
            }
        }
    }

    if bal.values().any(|&v| v < 0) {
        return None;
    }
    for &(out_id, out_q) in net_outputs {
        if bal.get(&out_id).copied().unwrap_or(0) < out_q as i64 {
            return None;
        }
    }

    // Extract actual net external inputs consumed from `available_inputs`
    // (Wait: also account for goal overlap if an input was in `available_inputs`, simple diff works cleanly!)
    for (&nid, &init_q) in &init_bal {
        let end_q = bal.get(&nid).copied().unwrap_or(0);
        // External input was drawn if balance decreased net of any promised output
        let promised = net_outputs
            .iter()
            .find(|&&(oid, _)| oid == nid)
            .map(|&(_, oq)| oq as i64)
            .unwrap_or(0);
        let net_used = init_q + promised - end_q;
        if net_used > 0 {
            *consumed_from_avail.entry(nid).or_insert(0) += net_used as u32;
        }
    }
    let mut ext: Vec<(QtyRef, u32)> = consumed_from_avail
        .into_iter()
        .map(|(nid, q)| (QtyRef::Item(nid), q))
        .collect();
    ext.sort_unstable_by_key(|&(qr, _)| match qr {
        QtyRef::Item(n) => n.0,
        QtyRef::Tag(t) => t.0,
    });
    Some(ext)
}

impl CompoundWord {
    /// Checks exact token conservation (`net_outputs` produced from `available_inputs` across `steps`)
    /// against the underlying primitive jar hypergraph on a new context.
    pub fn verify_regeneration(&self, graph: &Hypergraph, available_inputs: &[(NodeId, u32)]) -> bool {
        verify_steps_and_extract_inputs(graph, &self.steps, &self.net_outputs, available_inputs).is_some()
    }
}

#[derive(Clone, Debug, Default)]
pub struct CompoundStore {
    pub compounds: Vec<CompoundWord>,
    /// Tracks candidate sub-DAGs seen across independent scenarios before minting (`>= 2` rule).
    pending_candidates: HashMap<
        Vec<u32>,
        (
            u32,
            Vec<CompoundStep>,
            Vec<FamilyBridge>,
            Vec<(QtyRef, u32)>,
            Vec<(NodeId, u32)>,
            u32,
            u16,
        ),
    >,
}

/// Topologically orders primitive steps so producers fire before consumers whenever possible.
fn order_steps_topological(graph: &Hypergraph, steps: &[(EdgeId, u32)]) -> Vec<CompoundStep> {
    let mut remaining: Vec<CompoundStep> = steps
        .iter()
        .map(|&(edge, count)| CompoundStep { edge, count })
        .collect();
    remaining.sort_unstable_by_key(|s| s.edge.0);

    let mut ordered = Vec::with_capacity(remaining.len());
    let mut produced_nodes: HashMap<NodeId, usize> = HashMap::new();
    for s in &remaining {
        for &out in graph.edge_outputs(s.edge) {
            if let QtyRef::Item(nid) = out.target {
                *produced_nodes.entry(nid).or_insert(0) += 1;
            }
        }
    }

    let mut unproduced = produced_nodes;
    while !remaining.is_empty() {
        let pick_idx = remaining
            .iter()
            .position(|s| {
                graph.edge_inputs(s.edge).iter().all(|inp| match inp.target {
                    QtyRef::Item(nid) => {
                        let self_prod = graph
                            .edge_outputs(s.edge)
                            .iter()
                            .filter(|o| o.target == QtyRef::Item(nid))
                            .count();
                        unproduced.get(&nid).copied().unwrap_or(0) <= self_prod
                    }
                    QtyRef::Tag(tid) => graph.tag_member_lists[tid.0 as usize]
                        .iter()
                        .all(|m| {
                            let self_prod = graph
                                .edge_outputs(s.edge)
                                .iter()
                                .filter(|o| o.target == QtyRef::Item(*m))
                                .count();
                            unproduced.get(m).copied().unwrap_or(0) <= self_prod
                        }),
                })
            })
            .unwrap_or(0);

        let chosen = remaining.remove(pick_idx);
        for &out in graph.edge_outputs(chosen.edge) {
            if let QtyRef::Item(nid) = out.target {
                if let Some(c) = unproduced.get_mut(&nid) {
                    *c = c.saturating_sub(1);
                }
            }
        }
        ordered.push(chosen);
    }
    ordered
}

impl CompoundStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Observes a solved primitive sub-DAG from one scenario.
    /// Promotes to a `CompoundWord` ONLY once observed across `>= 2` distinct contexts (Tversky rule).
    pub fn observe_trace(
        &mut self,
        graph: &Hypergraph,
        steps: &[(EdgeId, u32)],
        goals: &[(NodeId, u32)],
    ) -> Option<CompoundId> {
        if steps.len() < 2 {
            return None;
        }

        // Execute in topological order so internal Tag inputs cancel against internally produced items,
        // and detect recipe-family bridges (producer `s_prod` -> internal member of `Tag(tid)`).
        let csteps = order_steps_topological(graph, steps);
        let mut bal: HashMap<NodeId, i64> = HashMap::new();
        let mut ext_tags: HashMap<TagId, u32> = HashMap::new();
        let mut base_ticks = 0u32;
        let mut st_mask = 0u16;
        let mut produced_by_step: Vec<Option<(usize, NodeId, u32)>> = Vec::new();
        let mut tag_bindings: Vec<(NodeId, TagId, u32)> = Vec::new();

        for (idx, step) in csteps.iter().enumerate() {
            let e = &graph.edges[step.edge.0 as usize];
            base_ticks = base_ticks.saturating_add(e.base_ticks.saturating_mul(step.count));
            st_mask |= 1u16 << (e.station as u8);
            for &inp in graph.edge_inputs(step.edge) {
                let need = (inp.count as i64) * (step.count as i64);
                match inp.target {
                    QtyRef::Item(nid) => *bal.entry(nid).or_insert(0) -= need,
                    QtyRef::Tag(tid) => {
                        let best_internal = graph.tag_member_lists[tid.0 as usize]
                            .iter()
                            .copied()
                            .filter(|m| bal.get(m).copied().unwrap_or(0) > 0)
                            .max_by_key(|m| bal.get(m).copied().unwrap_or(0));
                        if let Some(mid) = best_internal {
                            let avail = bal.get(&mid).copied().unwrap_or(0);
                            if avail >= need {
                                *bal.entry(mid).or_insert(0) -= need;
                                tag_bindings.push((mid, tid, need as u32));
                            } else {
                                *bal.entry(mid).or_insert(0) = 0;
                                tag_bindings.push((mid, tid, avail as u32));
                                *ext_tags.entry(tid).or_insert(0) += (need - avail) as u32;
                            }
                        } else {
                            *ext_tags.entry(tid).or_insert(0) += need as u32;
                        }
                    }
                }
            }
            let outs = graph.edge_outputs(step.edge);
            if outs.len() == 1 {
                if let QtyRef::Item(nid) = outs[0].target {
                    produced_by_step.push(Some((idx, nid, (outs[0].count as u32) * step.count)));
                } else {
                    produced_by_step.push(None);
                }
            } else {
                produced_by_step.push(None);
            }
            for &out in outs {
                if let QtyRef::Item(nid) = out.target {
                    *bal.entry(nid).or_insert(0) += (out.count as i64) * (step.count as i64);
                }
            }
        }

        // Lift internal Tag-bridges: a step whose single concrete output was fully consumed internally
        // through `QtyRef::Tag(out_tag)` generalizes across any recipe family targeting `out_tag`.
        let mut bridges = Vec::new();
        let mut sig: Vec<u32> = Vec::with_capacity(csteps.len());
        for (idx, step) in csteps.iter().enumerate() {
            let mut lifted = None;
            if let Some((_, p_nid, p_qty)) = produced_by_step[idx] {
                if bal.get(&p_nid).copied().unwrap_or(0) == 0 {
                    if let Some(&(_, out_tag, _)) = tag_bindings.iter().find(|&&(nid, _, _)| nid == p_nid) {
                        lifted = Some((out_tag, p_nid, p_qty));
                    }
                }
            }
            if let Some((out_tag, p_nid, p_qty)) = lifted {
                bridges.push(FamilyBridge {
                    step_idx: idx,
                    out_tag,
                    produced_node: p_nid,
                    needed_out_qty: p_qty,
                });
                sig.push(0x8000_0000 | (out_tag.0 as u32));
            } else {
                sig.push(step.edge.0);
            }
        }
        sig.sort_unstable();
        sig.dedup();

        // Check if already minted
        for c in &mut self.compounds {
            if c.signature == sig {
                c.contexts_seen += 1;
                c.lindy_lease = c.lindy_lease.saturating_add(10);
                return Some(c.id);
            }
        }

        let mut net_in: Vec<(QtyRef, u32)> = Vec::new();
        let mut net_out: Vec<(NodeId, u32)> = Vec::new();
        for (&nid, &v) in &bal {
            if v < 0 {
                net_in.push((QtyRef::Item(nid), (-v) as u32));
            } else if v > 0 {
                net_out.push((nid, v as u32));
            }
        }
        for (tid, q) in ext_tags {
            if q > 0 {
                net_in.push((QtyRef::Tag(tid), q));
            }
        }
        for &(gnid, gq) in goals {
            if !net_out.iter().any(|&(id, _)| id == gnid) {
                net_out.push((gnid, gq));
            }
        }
        net_in.sort_unstable_by_key(|&(qr, _)| match qr {
            QtyRef::Item(n) => (0u8, n.0),
            QtyRef::Tag(t) => (1u8, t.0),
        });
        net_out.sort_unstable_by_key(|&(n, _)| n.0);

        let entry = self.pending_candidates.entry(sig.clone()).or_insert((
            0,
            csteps,
            bridges,
            net_in,
            net_out,
            base_ticks,
            st_mask,
        ));
        entry.0 += 1;
        if entry.0 >= 2 {
            let (_, steps_v, bridges_v, nin, nout, bt, sm) = self.pending_candidates.remove(&sig).unwrap();
            let cid = CompoundId(self.compounds.len() as u32);
            self.compounds.push(CompoundWord {
                id: cid,
                signature: sig,
                steps: steps_v,
                bridges: bridges_v,
                net_inputs: nin,
                net_outputs: nout,
                base_ticks: bt,
                stations_mask: sm,
                contexts_seen: 2,
                verified_regenerations: 0,
                work_saved_total: 0,
                lindy_lease: 20,
            });
            return Some(cid);
        }
        None
    }

    /// Finds matching verified compounds whose `net_outputs` cover `goals` and whose
    /// `net_inputs` are reachable (including recipe-family lifting across `#planks` / biomes!),
    /// returning `(CompoundId, instantiated_steps, instantiated_external_inputs)`.
    pub fn match_for_goals(
        &mut self,
        graph: &Hypergraph,
        goals: &[(NodeId, u32)],
        available: &[(NodeId, u32)],
    ) -> Option<(CompoundId, Vec<CompoundStep>, Vec<(QtyRef, u32)>)> {
        let mut avail_map: HashMap<NodeId, u32> = HashMap::new();
        for &(nid, q) in available {
            *avail_map.entry(nid).or_insert(0) += q;
        }

        for c in &mut self.compounds {
            let covers_goals = goals.iter().all(|&(gn, gq)| {
                c.net_outputs
                    .iter()
                    .any(|&(on, oq)| on == gn && oq >= gq)
            });
            if !covers_goals {
                continue;
            }
            if let Some(ext_in) = verify_steps_and_extract_inputs(graph, &c.steps, &c.net_outputs, available) {
                c.verified_regenerations += 1;
                c.lindy_lease = c.lindy_lease.saturating_add(15);
                return Some((c.id, c.steps.clone(), ext_in));
            }
            if !c.bridges.is_empty() {
                let mut alt_steps = c.steps.clone();
                let mut all_bridged = true;
                for br in &c.bridges {
                    // Find any producer recipe in `out_tag` runnable directly from `available`
                    let mut chosen_step = None;
                    for &member in &graph.tag_member_lists[br.out_tag.0 as usize] {
                        for &cand_eid in graph.producers(member) {
                            let ce = &graph.edges[cand_eid.0 as usize];
                            if ce.status != Status::Found || ce.kind != EdgeKind::Recipe {
                                continue;
                            }
                            let outs = graph.edge_outputs(cand_eid);
                            let out_cnt = outs
                                .iter()
                                .find(|o| o.target == QtyRef::Item(member))
                                .map(|o| o.count.max(1))
                                .unwrap_or(0);
                            if out_cnt == 0 {
                                continue;
                            }
                            let needed_crafts = br.needed_out_qty.div_ceil(out_cnt as u32);
                            let ins_ok = graph.edge_inputs(cand_eid).iter().all(|inp| {
                                let req = (inp.count as u32) * needed_crafts;
                                match inp.target {
                                    QtyRef::Item(iid) => avail_map.get(&iid).copied().unwrap_or(0) >= req,
                                    QtyRef::Tag(tid) => graph.tag_member_lists[tid.0 as usize]
                                        .iter()
                                        .any(|m| avail_map.get(m).copied().unwrap_or(0) >= req),
                                }
                            });
                            if ins_ok {
                                chosen_step = Some(CompoundStep {
                                    edge: cand_eid,
                                    count: needed_crafts,
                                });
                                break;
                            }
                        }
                        if chosen_step.is_some() {
                            break;
                        }
                    }
                    if let Some(cs) = chosen_step {
                        alt_steps[br.step_idx] = cs;
                    } else {
                        all_bridged = false;
                        break;
                    }
                }
                if all_bridged {
                    if let Some(ext_in) =
                        verify_steps_and_extract_inputs(graph, &alt_steps, &c.net_outputs, available)
                    {
                        c.verified_regenerations += 1;
                        c.lindy_lease = c.lindy_lease.saturating_add(15);
                        return Some((c.id, alt_steps, ext_in));
                    }
                }
            }
        }
        None
    }

    pub fn record_work_saved(&mut self, cid: CompoundId, saved: u64) {
        if let Some(c) = self.compounds.iter_mut().find(|c| c.id == cid) {
            c.work_saved_total += saved;
        }
    }

    /// Lindy garbage collection: decays leases and drops non-refactoring fossils.
    pub fn evict_lindy(&mut self, max_compounds: usize) {
        for c in &mut self.compounds {
            c.lindy_lease = c.lindy_lease.saturating_sub(1);
        }
        self.compounds.retain(|c| c.lindy_lease > 0 || c.verified_regenerations > 0);
        if self.compounds.len() > max_compounds {
            self.compounds.sort_by(|a, b| {
                (b.lindy_lease as u64 + b.work_saved_total)
                    .cmp(&(a.lindy_lease as u64 + a.work_saved_total))
            });
            self.compounds.truncate(max_compounds);
        }
    }
}

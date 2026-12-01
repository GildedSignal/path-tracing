//! Unified `solve_capabilities` entry point combining lazy `(min,+)/(max,+)` closure,
//! Petri stoichiometry + 36-slot optionality, Taleb barbell tail/fragility scoring,
//! ES Doll contracts, and compound-word regeneration.

use std::collections::HashMap;

use crate::{
    compound::CompoundStore,
    loader::Hypergraph,
    petri::{evaluate_slots, PetriPlan, SlotEvaluation},
    risk::{
        acquisition_time_cdf, structured_fragility, BarbellScore, TimeCdf, YieldPmf,
    },
    schema::*,
    tropical::{SyncMode, TropicalField, INF_T},
};

#[derive(Clone, Debug)]
pub struct ContingentDemand {
    pub node: NodeId,
    pub qty: u32,
    pub use_prob: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarryChoice {
    PreCrafted,
    DeferredPrecursor,
}

#[derive(Clone, Debug)]
pub struct CarryBundlePlan {
    pub choice: CarryChoice,
    pub carried: Vec<(NodeId, u32)>,
    pub slots: SlotEvaluation,
    pub defer_craft_ticks: u32,
    pub score: BarbellScore,
}

pub enum GoalSpec<'a> {
    Items(Vec<(NodeId, u32)>),
    Effect(EffectMask),
    WithDoll {
        base_goals: Vec<(NodeId, u32)>,
        prep_candidates: Vec<Vec<(NodeId, u32)>>,
        doll: &'a dyn DollContract,
    },
}

pub struct CapabilityQuery<'a> {
    pub initial_inv: Vec<(NodeId, u32)>,
    pub slot_cap: u32,
    pub sources: Vec<WorldSource>,
    pub traders: Vec<TraderPresence>,
    pub station_penalties: [u32; 10],
    pub require_station_catalysts: bool,
    pub sync_mode: SyncMode,
    pub goal: GoalSpec<'a>,
    pub safe_craft_window: u32,
    pub contingent: Vec<ContingentDemand>,
}

#[derive(Clone, Debug)]
pub struct CapabilityResult {
    pub status: Status,
    pub chosen_goals: Vec<(NodeId, u32)>,
    pub petri: PetriPlan,
    pub slots: SlotEvaluation,
    pub score: BarbellScore,
    pub doll_bracket: Option<DollBracket>,
    pub carry_plan: Option<CarryBundlePlan>,
    pub compound_hit: Option<CompoundId>,
    pub work_units: u32,
}

pub fn solve_capabilities(
    graph: &Hypergraph,
    query: &CapabilityQuery<'_>,
    mut compounds: Option<&mut CompoundStore>,
) -> CapabilityResult {
    let consumers = TropicalField::build_consumers(graph);
    let field = TropicalField::relax_all_with(
        graph,
        &consumers,
        &query.sources,
        &query.initial_inv,
        &query.station_penalties,
        query.sync_mode,
        &query.traders,
        query.require_station_catalysts,
    );

    match &query.goal {
        GoalSpec::Items(goals) => solve_for_item_goals(
            graph,
            &field,
            query,
            goals,
            None,
            compounds.as_deref_mut(),
        ),
        GoalSpec::Effect(mask) => {
            let mut candidates: Vec<(u32, NodeId)> = graph
                .nodes_with_any_effect(*mask)
                .iter_ones()
                .filter_map(|idx| {
                    let t = field.node_t[idx];
                    if t < INF_T {
                        Some((t, NodeId(idx as u16)))
                    } else {
                        None
                    }
                })
                .collect();
            candidates.sort_unstable();
            if candidates.is_empty() {
                return empty_refused(Status::Searched);
            }
            let mut best: Option<CapabilityResult> = None;
            for (_, nid) in candidates.into_iter().take(6) {
                let res = solve_for_item_goals(
                    graph,
                    &field,
                    query,
                    &[(nid, 1)],
                    None,
                    compounds.as_deref_mut(),
                );
                if res.status == Status::Found {
                    let take = match &best {
                        None => true,
                        Some(b) => res.score.is_better_than(&b.score),
                    };
                    if take {
                        best = Some(res);
                    }
                }
            }
            best.unwrap_or_else(|| empty_refused(Status::Searched))
        }
        GoalSpec::WithDoll {
            base_goals,
            prep_candidates,
            doll,
        } => {
            let mut best: Option<CapabilityResult> = None;
            let mut total_work = 0u32;
            for prep in prep_candidates {
                let mut combined = merge_goals(base_goals, prep);
                combined.sort_unstable_by_key(|&(n, _)| n.0);
                let mut res = solve_for_item_goals(
                    graph,
                    &field,
                    query,
                    &combined,
                    Some(*doll),
                    compounds.as_deref_mut(),
                );
                total_work += res.work_units;
                res.work_units = total_work;
                if res.status == Status::Found {
                    let take = match &best {
                        None => true,
                        Some(b) => res.score.is_better_than(&b.score),
                    };
                    if take {
                        best = Some(res);
                    }
                }
            }
            best.unwrap_or_else(|| empty_refused(Status::Searched))
        }
    }
}

fn solve_for_item_goals(
    graph: &Hypergraph,
    field: &TropicalField,
    query: &CapabilityQuery<'_>,
    goals: &[(NodeId, u32)],
    doll: Option<&dyn DollContract>,
    compounds: Option<&mut CompoundStore>,
) -> CapabilityResult {
    // 1. Check verified compound shortcut (reduces solve work units C(D|K) < C(D|0))
    let mut available_supply: Vec<(NodeId, u32)> = query.initial_inv.clone();
    for s in &query.sources {
        available_supply.push((s.node, s.stock_limit.unwrap_or(64)));
    }
    if let Some(store) = compounds {
        if !query.require_station_catalysts {
            if let Some((cid, inst_steps, inst_inputs)) =
                store.match_for_goals(graph, goals, &available_supply)
            {
                let mut src_t = 0u32;
                let mut resolved_draws: HashMap<NodeId, u32> = HashMap::new();
                let mut init_rem: HashMap<NodeId, u32> = HashMap::new();
                for &(nid, q) in &query.initial_inv {
                    *init_rem.entry(nid).or_insert(0) += q;
                }
                for &(qref, qty) in &inst_inputs {
                    let chosen = match qref {
                        QtyRef::Item(nid) => Some(nid),
                        QtyRef::Tag(tid) => graph.tag_member_lists[tid.0 as usize]
                            .iter()
                            .copied()
                            .filter(|n| field.node_t[n.0 as usize] < INF_T)
                            .min_by_key(|n| field.node_t[n.0 as usize]),
                    };
                    let Some(nid) = chosen else {
                        src_t = INF_T;
                        break;
                    };
                    src_t = src_t.max(field.node_t[nid.0 as usize]);
                    let take_init = init_rem.get(&nid).copied().unwrap_or(0).min(qty);
                    if let Some(r) = init_rem.get_mut(&nid) {
                        *r -= take_init;
                    }
                    let draw_q = qty - take_init;
                    if draw_q > 0 {
                        *resolved_draws.entry(nid).or_insert(0) += draw_q;
                    }
                }
                if src_t < INF_T {
                    let edge_counts: Vec<(EdgeId, u32)> =
                        inst_steps.iter().map(|s| (s.edge, s.count)).collect();
                    let mut craft_t = inst_steps
                        .iter()
                        .map(|s| graph.edges[s.edge.0 as usize].base_ticks.saturating_mul(s.count))
                        .sum::<u32>();
                    let mut source_draws: Vec<(NodeId, u32)> = resolved_draws.into_iter().collect();
                    source_draws.sort_unstable_by_key(|&(n, _)| n.0);
                    for &(nid, dq) in &source_draws {
                        if let Some(src) = query.sources.iter().find(|s| s.node == nid) {
                            craft_t = craft_t.saturating_add(src.per_unit_ticks.saturating_mul(dq));
                        }
                    }
                    let petri = PetriPlan {
                        feasible: true,
                        lb_ticks: src_t.saturating_add(craft_t),
                        edge_counts,
                        source_draws,
                        fuel_ticks_needed: 0,
                        work_units: 1,
                    };
                    return finalize_result(graph, query, goals, petri, Some(cid), doll, 1);
                }
            }
        }
    }

    // 2. Lazy backward cone + Petri conservation
    let goal_ids: Vec<NodeId> = goals.iter().map(|&(n, _)| n).collect();
    let cone = field.backward_cone_with(
        graph,
        &query.sources,
        &goal_ids,
        256,
        &query.traders,
        query.require_station_catalysts,
    );
    let petri = crate::petri::solve_petri_conservation_with(
        graph,
        &cone,
        field,
        &query.sources,
        &query.initial_inv,
        goals,
        &query.station_penalties,
        query.require_station_catalysts,
    );
    if !petri.feasible {
        return empty_refused(Status::Searched);
    }

    let wu = petri.work_units;
    finalize_result(graph, query, goals, petri, None, doll, wu)
}

fn finalize_result(
    graph: &Hypergraph,
    query: &CapabilityQuery<'_>,
    goals: &[(NodeId, u32)],
    petri: PetriPlan,
    compound_hit: Option<CompoundId>,
    doll: Option<&dyn DollContract>,
    work_units: u32,
) -> CapabilityResult {
    // Compute exact acquisition CDF over source draws (`(max, +)` in parallel or serial sum)
    let mut source_cdfs = Vec::new();
    let mut delta_total = 0.0f64;
    for &(nid, q) in &petri.source_draws {
        if let Some(src) = query.sources.iter().find(|s| s.node == nid) {
            let pmf = YieldPmf::from_yield_dist(src.yield_dist);
            let cdf = acquisition_time_cdf(
                &pmf,
                q as u16,
                src.travel_p50,
                src.per_unit_ticks.max(1),
                128,
                5,
            );
            delta_total += src.fragility_delta as f64;
            source_cdfs.push(cdf);
        }
    }

    let craft_only = petri.lb_ticks.saturating_sub(
        query
            .sources
            .iter()
            .filter(|s| petri.source_draws.iter().any(|&(id, _)| id == s.node))
            .map(|s| s.travel_lb)
            .max()
            .unwrap_or(0),
    );

    let mut combined_cdf = TimeCdf::deterministic(craft_only, 5);
    if !source_cdfs.is_empty() {
        let mut src_agg = source_cdfs[0].clone();
        for c in &source_cdfs[1..] {
            src_agg = match query.sync_mode {
                SyncMode::ParallelMaxPlus => src_agg.parallel_max(c),
                SyncMode::SingleActor => src_agg.serial_sum(c),
            };
        }
        combined_cdf = combined_cdf.serial_sum(&src_agg);
    }

    let mut p50 = combined_cdf.quantile(0.50).max(petri.lb_ticks);
    let mut p95 = combined_cdf.quantile(0.95).max(p50);
    let mut ruin_veto = false;
    let mut log_survive = 0.0f64;

    // Evaluate slots (goals + remaining initial inventory)
    let inv_after = merge_goals(&query.initial_inv, goals);
    let slots = evaluate_slots(graph, &inv_after, query.slot_cap);
    if !slots.fits_inventory {
        ruin_veto = true;
        log_survive -= 10.0 * (slots.overflow_slots as f64);
    }

    // Evaluate optional precursor bundling if contingent demands exist
    let carry_plan = if !query.contingent.is_empty() {
        Some(evaluate_precursor_optionality(graph, query, &slots))
    } else {
        None
    };

    if let Some(ref cp) = carry_plan {
        if cp.score.ruin_veto {
            ruin_veto = true;
            log_survive += cp.score.log_survive;
        }
        p50 = p50.saturating_add(cp.defer_craft_ticks);
        p95 = p95.saturating_add(cp.defer_craft_ticks);
    }

    // Structured fragility `H(x, delta)` under source/shock perturbations
    let mut fragility_h = structured_fragility(p95 as f64, |dir| {
        if dir > 0 {
            (p95 as f64) + delta_total * 1.4
        } else {
            ((p95 as f64) - delta_total * 0.7).max(petri.lb_ticks as f64)
        }
    });

    // Combine with ES DollContract if provided
    let mut doll_bracket = None;
    if let Some(dc) = doll {
        let kit = summarize_kit(graph, &inv_after);
        let db = dc.evaluate(&kit);
        p50 = p50.saturating_add(db.p50_ticks);
        p95 = p95.saturating_add(db.p95_ticks);
        ruin_veto |= db.ruin_veto;
        log_survive += db.log_survive;
        fragility_h += db.fragility_h;
        doll_bracket = Some(db);
    }

    CapabilityResult {
        status: Status::Found,
        chosen_goals: goals.to_vec(),
        petri,
        slots,
        score: BarbellScore {
            ruin_veto,
            log_survive,
            p50_ticks: p50,
            p95_ticks: p95,
            fragility_h,
        },
        doll_bracket,
        carry_plan,
        compound_hit,
        work_units,
    }
}

/// Evaluates carrying pre-crafted contingent tools vs. compact stackable precursors
/// derived purely from jar recipes and `max_stack` (no hardcoded item names!).
pub fn evaluate_precursor_optionality(
    graph: &Hypergraph,
    query: &CapabilityQuery<'_>,
    base_slots: &SlotEvaluation,
) -> CarryBundlePlan {
    let rem_slots = query.slot_cap.saturating_sub(base_slots.total_slots_used);

    // Option A: carry all contingent demands pre-crafted
    let pre_items: Vec<(NodeId, u32)> = query.contingent.iter().map(|c| (c.node, c.qty)).collect();
    let pre_slots = evaluate_slots(graph, &pre_items, rem_slots);
    let pre_score = BarbellScore {
        ruin_veto: !pre_slots.fits_inventory,
        log_survive: if pre_slots.fits_inventory {
            0.0
        } else {
            -10.0 * (pre_slots.overflow_slots as f64)
        },
        p50_ticks: 0,
        p95_ticks: 0,
        fragility_h: 0.0,
    };
    let plan_pre = CarryBundlePlan {
        choice: CarryChoice::PreCrafted,
        carried: pre_items,
        slots: pre_slots,
        defer_craft_ticks: 0,
        score: pre_score,
    };

    // Option B: look up jar recipes producing contingent targets and aggregate a common precursor
    let mut precursor_counts: HashMap<NodeId, u32> = HashMap::new();
    let mut craft_ticks_total = 0u32;
    let mut all_craftable = true;

    for c in &query.contingent {
        let mut found_recipe = None;
        for &eid in graph.producers(c.node) {
            let e = &graph.edges[eid.0 as usize];
            if e.kind == EdgeKind::Recipe
                && e.status == Status::Found
                && matches!(e.station, Station::Hand2x2 | Station::CraftingTable)
            {
                let in_terms = graph.edge_inputs(eid);
                if in_terms.len() == 1 {
                    found_recipe = Some((eid, e.base_ticks, in_terms[0]));
                    break;
                }
            }
        }
        let Some((eid, bt, in_term)) = found_recipe else {
            all_craftable = false;
            break;
        };
        let out_cnt = graph
            .edge_outputs(eid)
            .iter()
            .find(|o| o.target == QtyRef::Item(c.node))
            .map(|o| o.count.max(1))
            .unwrap_or(1);
        let crafts = c.qty.div_ceil(out_cnt as u32);
        craft_ticks_total = craft_ticks_total.saturating_add(bt.saturating_mul(crafts));
        let req_in = (in_term.count as u32) * crafts;
        let resolved_in = match in_term.target {
            QtyRef::Item(nid) => nid,
            QtyRef::Tag(tid) => {
                // Pick any tag member already present in `precursor_counts` to maximize slot consolidation!
                graph.tag_member_lists[tid.0 as usize]
                    .iter()
                    .copied()
                    .find(|n| precursor_counts.contains_key(n))
                    .or_else(|| graph.tag_member_lists[tid.0 as usize].first().copied())
                    .unwrap_or(c.node)
            }
        };
        *precursor_counts.entry(resolved_in).or_insert(0) += req_in;
    }

    if !all_craftable || precursor_counts.is_empty() {
        return plan_pre;
    }

    let prec_vec: Vec<(NodeId, u32)> = precursor_counts.into_iter().collect();
    let prec_slots = evaluate_slots(graph, &prec_vec, rem_slots);
    let can_craft_in_window = query.safe_craft_window >= craft_ticks_total;
    let prec_ruin = !prec_slots.fits_inventory || !can_craft_in_window;
    let prec_log = if !prec_slots.fits_inventory {
        -10.0 * (prec_slots.overflow_slots as f64)
    } else if !can_craft_in_window {
        -20.0
    } else {
        0.0
    };

    let expected_craft = query
        .contingent
        .iter()
        .map(|c| c.use_prob)
        .fold(0.0f64, |a, b| a.max(b))
        * (craft_ticks_total as f64);
    let prec_score = BarbellScore {
        ruin_veto: prec_ruin,
        log_survive: prec_log,
        p50_ticks: expected_craft.round() as u32,
        p95_ticks: craft_ticks_total,
        fragility_h: 0.0,
    };
    let plan_prec = CarryBundlePlan {
        choice: CarryChoice::DeferredPrecursor,
        carried: prec_vec,
        slots: prec_slots,
        defer_craft_ticks: if can_craft_in_window {
            craft_ticks_total
        } else {
            0
        },
        score: prec_score,
    };

    if plan_prec.score.is_better_than(&plan_pre.score) {
        plan_prec
    } else {
        plan_pre
    }
}

fn summarize_kit(graph: &Hypergraph, items: &[(NodeId, u32)]) -> KitSummary {
    let mut ks = KitSummary::default();
    for &(nid, q) in items {
        if q == 0 {
            continue;
        }
        let m = graph.items[nid.0 as usize];
        ks.effect_mask = ks.effect_mask.union(m.effect_mask);
        if m.effect_mask.contains(EffectMask::EXPLOSIVE_END) {
            ks.explosives = ks.explosives.saturating_add(q as u16);
        }
        if m.effect_mask.contains(EffectMask::RANGED_IMPULSE) {
            ks.ranged_ammo = ks.ranged_ammo.saturating_add(q as u16);
        }
        if m.effect_mask.contains(EffectMask::PEARL_WORMHOLE) {
            ks.pearls = ks.pearls.saturating_add(q as u16);
        }
        if m.effect_mask.contains(EffectMask::SOLID_BLOCK) {
            ks.blocks = ks.blocks.saturating_add(q as u16);
        }
        if m.effect_mask.contains(EffectMask::FALL_RESET) {
            ks.has_fall_reset = true;
        }
        if m.effect_mask.contains(EffectMask::WEAPON) {
            ks.best_weapon_tier = ks.best_weapon_tier.max(1);
        }
        if m.effect_mask.contains(EffectMask::TOOL_PICK) {
            ks.best_pick_tier = ks.best_pick_tier.max(1);
        }
    }
    ks
}

fn merge_goals(a: &[(NodeId, u32)], b: &[(NodeId, u32)]) -> Vec<(NodeId, u32)> {
    let mut map: HashMap<NodeId, u32> = HashMap::new();
    for &(n, q) in a {
        *map.entry(n).or_insert(0) += q;
    }
    for &(n, q) in b {
        *map.entry(n).or_insert(0) += q;
    }
    map.into_iter().collect()
}

fn empty_refused(status: Status) -> CapabilityResult {
    CapabilityResult {
        status,
        chosen_goals: Vec::new(),
        petri: PetriPlan {
            feasible: false,
            lb_ticks: INF_T,
            edge_counts: Vec::new(),
            source_draws: Vec::new(),
            fuel_ticks_needed: 0,
            work_units: 1,
        },
        slots: SlotEvaluation {
            total_slots_used: 0,
            fits_inventory: true,
            overflow_slots: 0,
        },
        score: BarbellScore {
            ruin_veto: true,
            log_survive: -1e9,
            p50_ticks: INF_T,
            p95_ticks: INF_T,
            fragility_h: f64::INFINITY,
        },
        doll_bracket: None,
        carry_plan: None,
        compound_hit: None,
        work_units: 1,
    }
}

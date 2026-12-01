//! Linear-logic / Petri-Net stoichiometry conservation (`M_goal - M_init <= C * x`),
//! furnace fuel conservation, 36-slot occupancy + precursor optionality, and
//! positive-yield cycle detection (emergent farms).

use std::collections::HashMap;

use crate::{
    bitboard::EdgeBits,
    loader::Hypergraph,
    schema::*,
    tropical::TropicalField,
};

#[derive(Clone, Debug)]
pub struct PetriPlan {
    pub feasible: bool,
    pub lb_ticks: u32,
    pub edge_counts: Vec<(EdgeId, u32)>,
    pub source_draws: Vec<(NodeId, u32)>,
    pub fuel_ticks_needed: u32,
    pub work_units: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotEvaluation {
    pub total_slots_used: u32,
    pub fits_inventory: bool,
    pub overflow_slots: u32,
}

pub fn slots_needed(graph: &Hypergraph, counts: &[(NodeId, u32)]) -> u32 {
    let mut total = 0u32;
    for &(nid, q) in counts {
        if q == 0 {
            continue;
        }
        let max_s = graph.items[nid.0 as usize].max_stack.max(1) as u32;
        total += q.div_ceil(max_s);
    }
    total
}

pub fn evaluate_slots(graph: &Hypergraph, counts: &[(NodeId, u32)], slot_cap: u32) -> SlotEvaluation {
    let used = slots_needed(graph, counts);
    SlotEvaluation {
        total_slots_used: used,
        fits_inventory: used <= slot_cap,
        overflow_slots: used.saturating_sub(slot_cap),
    }
}

/// Solves conserved-token lower bound `min c^T x` s.t. `C * x >= demand, x >= 0`
/// over the active backward cone (`~20-150` edges), using exact two-phase simplex.
///
/// Variables:
/// - one `x_e >= 0` per active recipe/trade edge (if an edge has a Tag input, expands to cheapest
///   active tag-member binding or creates one variable per reachable tag-member option),
/// - one `s_i >= 0` per available `WorldSource` (pulling tokens at `source_cost`),
/// - one `f_j >= 0` per available fuel item supplying furnace burn ticks (`fuel_burn_ticks`),
/// - artificial deficit check via Phase I to guarantee `0` double-spending!
pub fn solve_petri_conservation(
    graph: &Hypergraph,
    active_edges: &EdgeBits,
    field: &TropicalField,
    sources: &[WorldSource],
    initial_inv: &[(NodeId, u32)],
    goals: &[(NodeId, u32)],
    station_penalties: &[u32; 10],
) -> PetriPlan {
    solve_petri_conservation_with(
        graph,
        active_edges,
        field,
        sources,
        initial_inv,
        goals,
        station_penalties,
        false,
    )
}

pub fn solve_petri_conservation_with(
    graph: &Hypergraph,
    active_edges: &EdgeBits,
    field: &TropicalField,
    sources: &[WorldSource],
    initial_inv: &[(NodeId, u32)],
    goals: &[(NodeId, u32)],
    station_penalties: &[u32; 10],
    require_station_catalysts: bool,
) -> PetriPlan {
    #[cfg(feature = "mutant-double-spend")]
    {
        let _ = (active_edges, initial_inv, require_station_catalysts);
        let mut lb = 0u32;
        let mut edges = Vec::new();
        let mut src_draws = Vec::new();
        for &(gid, gq) in goals {
            let t = field.node_t[gid.0 as usize];
            if t >= crate::tropical::INF_T {
                return PetriPlan {
                    feasible: false,
                    lb_ticks: crate::tropical::INF_T,
                    edge_counts: vec![],
                    source_draws: vec![],
                    fuel_ticks_needed: 0,
                    work_units: 1,
                };
            }
            lb = lb.max(t);
            if let Some(eid) = field.best_edge[gid.0 as usize] {
                edges.push((eid, gq));
            } else {
                src_draws.push((gid, gq));
            }
        }
        return PetriPlan {
            feasible: true,
            lb_ticks: lb,
            edge_counts: edges,
            source_draws: src_draws,
            fuel_ticks_needed: 0,
            work_units: goals.len() as u32,
        };
    }

    #[cfg(not(feature = "mutant-double-spend"))]
    {
        solve_petri_exact(
            graph,
            active_edges,
            field,
            sources,
            initial_inv,
            goals,
            station_penalties,
            require_station_catalysts,
        )
    }
}

#[cfg(not(feature = "mutant-double-spend"))]
#[derive(Clone, Copy)]
enum VarKind {
    Edge(EdgeId),
    Source(usize), // index into sources
}

#[cfg(not(feature = "mutant-double-spend"))]
fn solve_petri_exact(
    graph: &Hypergraph,
    active_edges: &EdgeBits,
    field: &TropicalField,
    sources: &[WorldSource],
    initial_inv: &[(NodeId, u32)],
    goals: &[(NodeId, u32)],
    station_penalties: &[u32; 10],
    require_station_catalysts: bool,
) -> PetriPlan {
    // 1. Collect active item nodes in the backward cone + initial + goals + sources + potential catalysts
    let mut node_to_row: HashMap<NodeId, usize> = HashMap::new();
    let mut row_nodes: Vec<NodeId> = Vec::new();
    fn get_or_add(map: &mut HashMap<NodeId, usize>, list: &mut Vec<NodeId>, nid: NodeId) -> usize {
        if let Some(&r) = map.get(&nid) {
            r
        } else {
            let r = list.len();
            list.push(nid);
            map.insert(nid, r);
            r
        }
    }

    for &(nid, _) in initial_inv {
        get_or_add(&mut node_to_row, &mut row_nodes, nid);
    }
    for &(nid, _) in goals {
        get_or_add(&mut node_to_row, &mut row_nodes, nid);
    }
    for src in sources {
        get_or_add(&mut node_to_row, &mut row_nodes, src.node);
    }

    // Build concrete edge expansions inside active_edges
    let mut cols: Vec<ColSpec> = Vec::new();
    let mut needs_fuel_row = false;

    for eid_raw in active_edges.iter_ones() {
        let eid = EdgeId(eid_raw as u32);
        let e = &graph.edges[eid_raw];
        if e.status != Status::Found {
            continue;
        }
        let in_terms = graph.edge_inputs(eid);
        let out_terms = graph.edge_outputs(eid);
        if out_terms.is_empty() {
            continue;
        }

        let cat_req = if TropicalField::edge_needs_catalyst(e, require_station_catalysts) {
            graph.edge_catalyst_ref(eid)
        } else {
            None
        };
        let cat_t = match cat_req {
            None => 0,
            Some(QtyRef::Item(cn)) => field.node_t[cn.0 as usize],
            Some(QtyRef::Tag(ct)) => field.tag_t[ct.0 as usize],
        };
        if cat_req.is_some() && cat_t >= crate::tropical::INF_T {
            continue;
        }

        let mut variants: Vec<Vec<(NodeId, u16)>> = vec![Vec::new()];
        let mut valid = true;
        for &t in in_terms {
            match t.target {
                QtyRef::Item(nid) => {
                    for v in &mut variants {
                        v.push((nid, t.count));
                    }
                }
                QtyRef::Tag(tid) => {
                    let mut cands: Vec<(u32, NodeId)> = graph.tag_member_lists[tid.0 as usize]
                        .iter()
                        .filter_map(|&nid| {
                            let tt = field.node_t[nid.0 as usize];
                            if tt < crate::tropical::INF_T {
                                Some((tt, nid))
                            } else {
                                None
                            }
                        })
                        .collect();
                    cands.sort_unstable();
                    cands.truncate(3);
                    if cands.is_empty() {
                        valid = false;
                        break;
                    }
                    let mut next_vars = Vec::with_capacity(variants.len() * cands.len());
                    for base in &variants {
                        for &(_, cand) in &cands {
                            let mut cloned = base.clone();
                            cloned.push((cand, t.count));
                            next_vars.push(cloned);
                        }
                    }
                    variants = next_vars;
                    if variants.len() > 8 {
                        variants.truncate(8);
                    }
                }
            }
        }
        if !valid {
            continue;
        }

        let is_fuel_consumer = matches!(
            e.station,
            Station::Furnace | Station::BlastFurnace | Station::Smoker
        );
        if is_fuel_consumer {
            needs_fuel_row = true;
        }
        let trade_ub = if e.kind == EdgeKind::Trade {
            graph.trade_info(eid).map(|tm| tm.max_uses as f64)
        } else {
            None
        };

        for bound_in in variants {
            let mut net: HashMap<usize, f64> = HashMap::new();
            for (nid, cnt) in bound_in {
                let r = get_or_add(&mut node_to_row, &mut row_nodes, nid);
                *net.entry(r).or_insert(0.0) -= cnt as f64;
            }
            for &ot in out_terms {
                if let QtyRef::Item(nid) = ot.target {
                    let r = get_or_add(&mut node_to_row, &mut row_nodes, nid);
                    *net.entry(r).or_insert(0.0) += ot.count as f64;
                }
            }
            let fuel_delta = if is_fuel_consumer {
                -(e.base_ticks as f64)
            } else {
                0.0
            };
            let st_pen = station_penalties[e.station as usize] as f64;
            let cat_bias = if cat_req.is_some() { (cat_t as f64) * 0.1 } else { 0.0 };
            let cost = (e.base_ticks as f64).max(1.0) + st_pen * 0.01 + cat_bias;
            cols.push(ColSpec {
                kind: VarKind::Edge(eid),
                cost,
                deltas: net.into_iter().collect(),
                fuel_delta,
                upper_bound: trade_ub,
                catalyst: cat_req,
            });
        }
    }

    // Source pull columns: produce `src.node` at `per_unit_ticks` (plus amortized travel & catalyst bias)
    for (sidx, src) in sources.iter().enumerate() {
        let cat_t = match src.required_catalyst {
            None => 0,
            Some(QtyRef::Item(cn)) => field.node_t[cn.0 as usize],
            Some(QtyRef::Tag(ct)) => field.tag_t[ct.0 as usize],
        };
        if src.required_catalyst.is_some() && cat_t >= crate::tropical::INF_T {
            continue;
        }
        let r = get_or_add(&mut node_to_row, &mut row_nodes, src.node);
        let cat_bias = if src.required_catalyst.is_some() { (cat_t as f64) * 0.1 } else { 0.0 };
        let amort = (src.travel_p50 as f64 * 0.25) + (src.per_unit_ticks as f64).max(1.0) + cat_bias;
        cols.push(ColSpec {
            kind: VarKind::Source(sidx),
            cost: amort,
            deltas: vec![(r, 1.0)],
            fuel_delta: 0.0,
            upper_bound: src.stock_limit.map(|u| u as f64),
            catalyst: src.required_catalyst,
        });
    }

    // Fuel conversion columns: consume 1 unit of fuel item -> +burn_ticks on fuel row
    if needs_fuel_row {
        for src in sources {
            let bt = graph.fuel_burn_ticks[src.node.0 as usize];
            if bt > 0 {
                get_or_add(&mut node_to_row, &mut row_nodes, src.node);
            }
        }
        for r in 0..row_nodes.len() {
            let nid = row_nodes[r];
            let bt = graph.fuel_burn_ticks[nid.0 as usize];
            if bt > 0 {
                cols.push(ColSpec {
                    kind: VarKind::Edge(EdgeId(u32::MAX)),
                    cost: 0.1,
                    deltas: vec![(r, -1.0)],
                    fuel_delta: bt as f64,
                    upper_bound: None,
                    catalyst: None,
                });
            }
        }
    }
    let fuel_row_idx = if needs_fuel_row {
        Some(row_nodes.len())
    } else {
        None
    };

    let num_rows = row_nodes.len() + if needs_fuel_row { 1 } else { 0 };
    let mut init_map: HashMap<NodeId, u32> = HashMap::new();
    for &(nid, q) in initial_inv {
        *init_map.entry(nid).or_insert(0) += q;
    }
    let mut goal_map: HashMap<NodeId, u32> = HashMap::new();
    for &(nid, q) in goals {
        *goal_map.entry(nid).or_insert(0) += q;
    }

    // Catalyst closure fixpoint: enforce integer >=1 presence of every catalyst required by any fired edge/source.
    let mut feasible = false;
    let mut sol_x = Vec::new();
    let mut total_work = 0u32;

    for _iter in 0..6 {
        let mut demand = vec![0.0f64; num_rows];
        for (&nid, &q) in &init_map {
            if let Some(&r) = node_to_row.get(&nid) {
                demand[r] -= q as f64;
            }
        }
        for (&nid, &q) in &goal_map {
            if let Some(&r) = node_to_row.get(&nid) {
                demand[r] += q as f64;
            }
        }

        let (ok, x, wu) = solve_simplex_ge(&cols, &demand, fuel_row_idx);
        total_work = total_work.saturating_add(wu);
        if !ok {
            return PetriPlan {
                feasible: false,
                lb_ticks: crate::tropical::INF_T,
                edge_counts: Vec::new(),
                source_draws: Vec::new(),
                fuel_ticks_needed: 0,
                work_units: total_work,
            };
        }

        let mut added_catalyst = false;
        for (cidx, &val) in x.iter().enumerate() {
            if val <= 1e-6 {
                continue;
            }
            if let Some(cat) = cols[cidx].catalyst {
                let resolved_cat = match cat {
                    QtyRef::Item(cn) => Some(cn),
                    QtyRef::Tag(tid) => {
                        let already_have = graph.tag_member_lists[tid.0 as usize]
                            .iter()
                            .copied()
                            .find(|m| init_map.get(m).copied().unwrap_or(0) >= 1);
                        already_have.or_else(|| {
                            graph.tag_member_lists[tid.0 as usize]
                                .iter()
                                .copied()
                                .filter(|m| field.node_t[m.0 as usize] < crate::tropical::INF_T)
                                .min_by_key(|m| field.node_t[m.0 as usize])
                        })
                    }
                };
                if let Some(cn) = resolved_cat {
                    if !node_to_row.contains_key(&cn) {
                        // Catalyst wasn't inside cone/rows -> fail cleanly instead of ignoring
                        return PetriPlan {
                            feasible: false,
                            lb_ticks: crate::tropical::INF_T,
                            edge_counts: Vec::new(),
                            source_draws: Vec::new(),
                            fuel_ticks_needed: 0,
                            work_units: total_work,
                        };
                    }
                    let have_or_planned = init_map.get(&cn).copied().unwrap_or(0)
                        + goal_map.get(&cn).copied().unwrap_or(0);
                    if have_or_planned == 0 {
                        goal_map.insert(cn, 1);
                        added_catalyst = true;
                    }
                }
            }
        }

        feasible = true;
        sol_x = x;
        if !added_catalyst {
            break;
        }
    }
    let work_units = total_work.max(1);

    if !feasible {
        return PetriPlan {
            feasible: false,
            lb_ticks: crate::tropical::INF_T,
            edge_counts: Vec::new(),
            source_draws: Vec::new(),
            fuel_ticks_needed: 0,
            work_units,
        };
    }

    let mut edge_counts: HashMap<EdgeId, u32> = HashMap::new();
    let mut source_draws: HashMap<NodeId, u32> = HashMap::new();
    let mut max_source_travel = 0u32;
    let mut craft_ticks = 0u32;
    let mut fuel_ticks_needed = 0u32;
    let mut stations_used = [false; 10];

    for (cidx, &val) in sol_x.iter().enumerate() {
        if val <= 1e-6 {
            continue;
        }
        let qty = val.ceil() as u32;
        match cols[cidx].kind {
            VarKind::Edge(eid) => {
                if eid.0 == u32::MAX {
                    continue;
                }
                *edge_counts.entry(eid).or_insert(0) += qty;
                let e = &graph.edges[eid.0 as usize];
                craft_ticks = craft_ticks.saturating_add(e.base_ticks.saturating_mul(qty));
                stations_used[e.station as usize] = true;
                if cols[cidx].fuel_delta < 0.0 {
                    fuel_ticks_needed =
                        fuel_ticks_needed.saturating_add(((-cols[cidx].fuel_delta) * val).ceil() as u32);
                }
            }
            VarKind::Source(sidx) => {
                let src = &sources[sidx];
                *source_draws.entry(src.node).or_insert(0) += qty;
                max_source_travel = max_source_travel.max(src.travel_lb);
                craft_ticks = craft_ticks.saturating_add(src.per_unit_ticks.saturating_mul(qty));
            }
        }
    }

    let mut station_cost = 0u32;
    for (st, &used) in stations_used.iter().enumerate() {
        if used {
            station_cost = station_cost.saturating_add(station_penalties[st]);
        }
    }

    let mut ec_vec: Vec<(EdgeId, u32)> = edge_counts.into_iter().collect();
    ec_vec.sort_unstable_by_key(|&(eid, _)| eid.0);
    let mut sd_vec: Vec<(NodeId, u32)> = source_draws.into_iter().collect();
    sd_vec.sort_unstable_by_key(|&(nid, _)| nid.0);

    PetriPlan {
        feasible: true,
        lb_ticks: max_source_travel.saturating_add(craft_ticks).saturating_add(station_cost),
        edge_counts: ec_vec,
        source_draws: sd_vec,
        fuel_ticks_needed,
        work_units,
    }
}

#[cfg(not(feature = "mutant-double-spend"))]
struct ColSpec {
    kind: VarKind,
    cost: f64,
    deltas: Vec<(usize, f64)>,
    fuel_delta: f64,
    upper_bound: Option<f64>,
    catalyst: Option<QtyRef>,
}

/// Zero-dependency two-phase Simplex solver with Bland's anti-cycling rule
/// for `A x >= demand, 0 <= x <= upper_bound`.
#[cfg(not(feature = "mutant-double-spend"))]
fn solve_simplex_ge(
    cols: &[ColSpec],
    demand: &[f64],
    fuel_row: Option<usize>,
) -> (bool, Vec<f64>, u32) {
    let n_vars = cols.len();
    if n_vars == 0 {
        let ok = demand.iter().all(|&d| d <= 1e-7);
        return (ok, Vec::new(), 1);
    }

    let ub_rows: Vec<(usize, f64)> = cols
        .iter()
        .enumerate()
        .filter_map(|(j, c)| c.upper_bound.map(|u| (j, u)))
        .collect();
    let m_base = demand.len();
    let m = m_base + ub_rows.len();

    // Count slacks/surpluses and artificials:
    // For base row i:
    //   if demand[i] <= 0:  (-A_i) x + s_i = -demand[i] >= 0   (basis starts with s_i)
    //   if demand[i] >  0:  (+A_i) x - e_i + a_i = demand[i]   (basis starts with a_i)
    // For ub row k on var j with u >= 0:
    //   x_j + s_u = u >= 0                                      (basis starts with s_u)
    let mut num_slacks = 0usize;
    let mut num_arts = 0usize;
    for &d in demand {
        num_slacks += 1;
        if d > 1e-9 {
            num_arts += 1;
        }
    }
    num_slacks += ub_rows.len();

    let total_vars = n_vars + num_slacks + num_arts;
    // Row-major tableau of size (m + 1) x (total_vars + 1), last row is objective
    let stride = total_vars + 1;
    let mut tab = vec![0.0f64; (m + 1) * stride];
    let mut basis = vec![0usize; m];

    let mut next_slack = n_vars;
    let mut next_art = n_vars + num_slacks;
    let mut art_cols = Vec::with_capacity(num_arts);

    // Populate base rows
    for (j, col) in cols.iter().enumerate() {
        for &(r, val) in &col.deltas {
            if demand[r] <= 1e-9 {
                tab[r * stride + j] -= val;
            } else {
                tab[r * stride + j] += val;
            }
        }
        if let Some(fr) = fuel_row {
            if col.fuel_delta != 0.0 {
                if demand[fr] <= 1e-9 {
                    tab[fr * stride + j] -= col.fuel_delta;
                } else {
                    tab[fr * stride + j] += col.fuel_delta;
                }
            }
        }
    }
    for (r, &d) in demand.iter().enumerate() {
        if d <= 1e-9 {
            let s = next_slack;
            next_slack += 1;
            tab[r * stride + s] = 1.0;
            tab[r * stride + total_vars] = -d;
            basis[r] = s;
        } else {
            let e = next_slack;
            next_slack += 1;
            let a = next_art;
            next_art += 1;
            tab[r * stride + e] = -1.0;
            tab[r * stride + a] = 1.0;
            tab[r * stride + total_vars] = d;
            basis[r] = a;
            art_cols.push((r, a));
        }
    }
    for (k, &(j, u)) in ub_rows.iter().enumerate() {
        let r = m_base + k;
        let s = next_slack;
        next_slack += 1;
        tab[r * stride + j] = 1.0;
        tab[r * stride + s] = 1.0;
        tab[r * stride + total_vars] = u;
        basis[r] = s;
    }

    let mut pivots = 0u32;
    let max_pivots = 4000u32;

    let pivot_fn = |tab: &mut [f64], basis: &mut [usize], r: usize, c: usize, active_cols: usize| {
        let piv = tab[r * stride + c];
        let inv = 1.0 / piv;
        for col in 0..active_cols {
            tab[r * stride + col] *= inv;
        }
        tab[r * stride + total_vars] *= inv;
        tab[r * stride + c] = 1.0;

        for row in 0..=m {
            if row == r {
                continue;
            }
            let factor = tab[row * stride + c];
            if factor.abs() <= 1e-12 {
                continue;
            }
            for col in 0..active_cols {
                tab[row * stride + col] -= factor * tab[r * stride + col];
            }
            tab[row * stride + total_vars] -= factor * tab[r * stride + total_vars];
            tab[row * stride + c] = 0.0;
        }
        basis[r] = c;
    };

    // Phase I: minimize sum of artificial variables
    if !art_cols.is_empty() {
        for &(r, a) in &art_cols {
            tab[m * stride + a] = 1.0;
            // Subtract row r from objective to eliminate basic artificials
            for col in 0..total_vars {
                tab[m * stride + col] -= tab[r * stride + col];
            }
            tab[m * stride + total_vars] -= tab[r * stride + total_vars];
        }

        while pivots < max_pivots {
            // Bland's rule: smallest index c with reduced cost < -1e-9
            let mut enter = None;
            for c in 0..total_vars {
                if tab[m * stride + c] < -1e-8 {
                    enter = Some(c);
                    break;
                }
            }
            let Some(c) = enter else { break };

            let mut leave = None;
            let mut best_ratio = f64::INFINITY;
            for r in 0..m {
                let a = tab[r * stride + c];
                if a > 1e-9 {
                    let ratio = (tab[r * stride + total_vars].max(0.0)) / a;
                    if ratio < best_ratio - 1e-11
                        || ((ratio - best_ratio).abs() <= 1e-11
                            && leave.is_some_and(|lr| basis[r] < basis[lr]))
                    {
                        best_ratio = ratio;
                        leave = Some(r);
                    }
                }
            }
            let Some(r) = leave else { break };
            pivot_fn(&mut tab, &mut basis, r, c, total_vars);
            pivots += 1;
        }

        // Check feasibility: Phase I objective is stored negated in obj RHS (-sum(a))
        let phase1_val = -tab[m * stride + total_vars];
        if phase1_val > 1e-5 {
            return (false, vec![0.0; n_vars], pivots.max(1));
        }

        // Drive any remaining zero-valued artificials out of basis
        let active_p2 = n_vars + num_slacks;
        for r in 0..m {
            if basis[r] >= active_p2 {
                if let Some(c) = (0..active_p2).find(|&c| tab[r * stride + c].abs() > 1e-8) {
                    pivot_fn(&mut tab, &mut basis, r, c, total_vars);
                    pivots += 1;
                }
            }
        }
    }

    // Phase II: minimize c^T x over non-artificial columns `0..(n_vars + num_slacks)`
    let active_p2 = n_vars + num_slacks;
    for col in 0..stride {
        tab[m * stride + col] = 0.0;
    }
    for (j, col) in cols.iter().enumerate() {
        tab[m * stride + j] = col.cost;
    }
    for r in 0..m {
        let b = basis[r];
        if b < active_p2 {
            let cb = tab[m * stride + b];
            if cb.abs() > 1e-12 {
                for col in 0..active_p2 {
                    tab[m * stride + col] -= cb * tab[r * stride + col];
                }
                tab[m * stride + total_vars] -= cb * tab[r * stride + total_vars];
            }
        }
    }

    while pivots < max_pivots {
        let mut enter = None;
        for c in 0..active_p2 {
            if tab[m * stride + c] < -1e-8 {
                enter = Some(c);
                break;
            }
        }
        let Some(c) = enter else { break };

        let mut leave = None;
        let mut best_ratio = f64::INFINITY;
        for r in 0..m {
            if basis[r] >= active_p2 {
                continue;
            }
            let a = tab[r * stride + c];
            if a > 1e-9 {
                let ratio = (tab[r * stride + total_vars].max(0.0)) / a;
                if ratio < best_ratio - 1e-11
                    || ((ratio - best_ratio).abs() <= 1e-11
                        && leave.is_some_and(|lr| basis[r] < basis[lr]))
                {
                    best_ratio = ratio;
                    leave = Some(r);
                }
            }
        }
        let Some(r) = leave else { break };
        pivot_fn(&mut tab, &mut basis, r, c, active_p2);
        pivots += 1;
    }

    let mut sol = vec![0.0f64; n_vars];
    for r in 0..m {
        let b = basis[r];
        if b < n_vars {
            sol[b] = tab[r * stride + total_vars].max(0.0);
        }
    }
    (true, sol, pivots.max(1))
}

/// Detects whether a set of edges forms a positive-yield renewable cycle (`C * x >= 0`
/// with strictly positive net output on `target_node` and finite total cycle ticks).
pub fn is_positive_yield_cycle(
    graph: &Hypergraph,
    cycle_edges: &[(EdgeId, u32)],
    target_node: NodeId,
) -> Option<u32> {
    let mut balance: HashMap<NodeId, i64> = HashMap::new();
    let mut cycle_ticks = 0u32;
    for &(eid, count) in cycle_edges {
        let e = &graph.edges[eid.0 as usize];
        if e.status != Status::Found {
            return None;
        }
        cycle_ticks = cycle_ticks.saturating_add(e.base_ticks.saturating_mul(count));
        for &inp in graph.edge_inputs(eid) {
            match inp.target {
                QtyRef::Item(nid) => {
                    *balance.entry(nid).or_insert(0) -= (inp.count as i64) * (count as i64);
                }
                QtyRef::Tag(tid) => {
                    // Credit tag input against any member already positive in balance, else first member
                    let chosen = graph.tag_member_lists[tid.0 as usize]
                        .iter()
                        .copied()
                        .find(|n| balance.get(n).copied().unwrap_or(0) >= (inp.count as i64) * (count as i64))
                        .or_else(|| graph.tag_member_lists[tid.0 as usize].first().copied())?;
                    *balance.entry(chosen).or_insert(0) -= (inp.count as i64) * (count as i64);
                }
            }
        }
        for &out in graph.edge_outputs(eid) {
            if let QtyRef::Item(nid) = out.target {
                *balance.entry(nid).or_insert(0) += (out.count as i64) * (count as i64);
            }
        }
    }
    if balance.values().all(|&v| v >= 0) && balance.get(&target_node).copied().unwrap_or(0) > 0 {
        Some(cycle_ticks)
    } else {
        None
    }
}

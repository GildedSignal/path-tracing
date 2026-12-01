//! Exact discrete jar drop tails, `(max, +)` order-statistic Catastrophe Principle,
//! `log`-space survival composition, Taleb-Douady structured fragility `H(x, delta)`,
//! and lexicographic Via-Negativa ruin veto (zero fake `beta` knobs).

use crate::{
    loader::{Hypergraph, LootEntrySpec, LootPoolSpec},
    schema::*,
};

/// Discrete PMF over non-negative integer counts `0..counts.len()` for a single roll/attempt.
#[derive(Clone, Debug, PartialEq)]
pub struct YieldPmf {
    pub probs: Vec<f64>,
}

impl YieldPmf {
    pub fn exact(k: u16) -> Self {
        let mut probs = vec![0.0; k as usize + 1];
        probs[k as usize] = 1.0;
        Self { probs }
    }

    pub fn from_yield_dist(dist: YieldDist) -> Self {
        match dist {
            YieldDist::Exact(k) => Self::exact(k),
            YieldDist::Uniform { min, max } => {
                let lo = min.min(max) as usize;
                let hi = max.max(min) as usize;
                let mut probs = vec![0.0; hi + 1];
                let p = 1.0 / ((hi - lo + 1) as f64);
                for v in lo..=hi {
                    probs[v] = p;
                }
                Self { probs }
            }
            YieldDist::BernoulliUniform {
                prob_num,
                prob_den,
                min,
                max,
            } => {
                let p_hit = (prob_num as f64) / (prob_den.max(1) as f64);
                let lo = min.min(max) as usize;
                let hi = max.max(min) as usize;
                let mut probs = vec![0.0; hi + 1];
                probs[0] += 1.0 - p_hit;
                let each = p_hit / ((hi - lo + 1) as f64);
                for v in lo..=hi {
                    probs[v] += each;
                }
                Self { probs }
            }
            YieldDist::Pmf { .. } => Self::exact(1),
        }
    }

    /// Extracts exact single-attempt yield PMF for `target_node` directly from a jar loot edge.
    /// Pools sum independently (if multiple pools exist, convolves across rolls in each pool).
    pub fn from_loot_edge(
        graph: &Hypergraph,
        loot_edge: EdgeId,
        target_node: NodeId,
    ) -> Option<Self> {
        let e = &graph.edges[loot_edge.0 as usize];
        if e.kind != EdgeKind::Loot || e.status != Status::Found {
            return None;
        }
        let (p_start, p_len) = graph.loot_pool_ranges[e.yield_idx as usize];
        let pools = &graph.loot_pools[p_start as usize..(p_start as usize + p_len as usize)];
        let mut total_pmf = YieldPmf::exact(0);
        let mut matched_any = false;

        for pool in pools {
            let one_roll = one_roll_pmf(graph, pool, target_node, &mut matched_any);
            if pool.rolls_min == pool.rolls_max {
                for _ in 0..pool.rolls_min {
                    total_pmf = total_pmf.convolve(&one_roll);
                }
            } else {
                // Uniform roll count across `[rolls_min, rolls_max]`
                let rmin = pool.rolls_min as usize;
                let rmax = pool.rolls_max.max(pool.rolls_min) as usize;
                let w = 1.0 / ((rmax - rmin + 1) as f64);
                let mut acc = YieldPmf { probs: vec![0.0] };
                let mut cur = YieldPmf::exact(0);
                for r in 0..=rmax {
                    if r >= rmin {
                        acc = acc.mix_add(&cur, w);
                    }
                    if r < rmax {
                        cur = cur.convolve(&one_roll);
                    }
                }
                total_pmf = total_pmf.convolve(&acc);
            }
        }
        if matched_any { Some(total_pmf) } else { None }
    }

    pub fn mean(&self) -> f64 {
        self.probs
            .iter()
            .enumerate()
            .map(|(k, &p)| (k as f64) * p)
            .sum()
    }

    pub fn convolve(&self, other: &Self) -> Self {
        let mut out = vec![0.0; self.probs.len() + other.probs.len() - 1];
        for (i, &pi) in self.probs.iter().enumerate() {
            if pi == 0.0 {
                continue;
            }
            for (j, &pj) in other.probs.iter().enumerate() {
                out[i + j] += pi * pj;
            }
        }
        Self { probs: out }
    }

    pub fn mix_add(&self, other: &Self, scale: f64) -> Self {
        let len = self.probs.len().max(other.probs.len());
        let mut out = vec![0.0; len];
        for (i, &p) in self.probs.iter().enumerate() {
            out[i] += p;
        }
        for (i, &p) in other.probs.iter().enumerate() {
            out[i] += p * scale;
        }
        Self { probs: out }
    }
}

fn one_roll_pmf(
    graph: &Hypergraph,
    pool: &LootPoolSpec,
    target_node: NodeId,
    matched_any: &mut bool,
) -> YieldPmf {
    let entries = &graph.loot_entries
        [pool.entry_start as usize..(pool.entry_start as usize + pool.entry_len as usize)];
    let mut max_c = 0usize;
    for en in entries {
        if entry_matches(graph, en, target_node) {
            *matched_any = true;
            max_c = max_c.max(en.count_max as usize);
        }
    }
    let mut probs = vec![0.0; max_c + 1];
    let tot = pool.total_weight.max(1) as f64;
    let mut hit_prob = 0.0;
    for en in entries {
        if entry_matches(graph, en, target_node) {
            let pw = (en.weight as f64) / tot;
            hit_prob += pw;
            let lo = en.count_min.min(en.count_max) as usize;
            let hi = en.count_max.max(en.count_min) as usize;
            let each = pw / ((hi - lo + 1) as f64);
            for v in lo..=hi {
                probs[v] += each;
            }
        }
    }
    probs[0] += (1.0 - hit_prob).max(0.0);
    YieldPmf { probs }
}

fn entry_matches(graph: &Hypergraph, en: &LootEntrySpec, target: NodeId) -> bool {
    match en.target() {
        Some(QtyRef::Item(nid)) => nid == target,
        Some(QtyRef::Tag(tid)) => graph.tag_members[tid.0 as usize].contains(target.0 as usize),
        None => false,
    }
}

/// Exact discrete CDF `cdf[t]` over tick buckets (step `bucket_ticks`) for arrival/acquisition time.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeCdf {
    pub bucket_ticks: u32,
    pub cdf: Vec<f64>, // P(T <= idx * bucket_ticks)
}

impl TimeCdf {
    pub fn deterministic(ticks: u32, bucket_ticks: u32) -> Self {
        let b = bucket_ticks.max(1);
        let idx = ticks.div_ceil(b) as usize;
        let mut cdf = vec![0.0; idx + 1];
        cdf[idx] = 1.0;
        Self { bucket_ticks: b, cdf }
    }

    pub fn quantile(&self, q: f64) -> u32 {
        for (i, &p) in self.cdf.iter().enumerate() {
            if p >= q {
                return (i as u32) * self.bucket_ticks;
            }
        }
        ((self.cdf.len().saturating_sub(1)) as u32) * self.bucket_ticks
    }

    pub fn mean(&self) -> f64 {
        let mut prev = 0.0;
        let mut sum = 0.0;
        for (i, &c) in self.cdf.iter().enumerate() {
            let p = (c - prev).max(0.0);
            sum += p * ((i as u32) * self.bucket_ticks) as f64;
            prev = c;
        }
        sum
    }

    /// Exact `(max, +)` Catastrophe Principle order-statistic CDF:
    /// `F_max(t) = F_a(t) * F_b(t)` (both resampled onto common bucket grid).
    pub fn parallel_max(&self, other: &Self) -> Self {
        let b = self.bucket_ticks.min(other.bucket_ticks).max(1);
        let max_t = ((self.cdf.len().saturating_sub(1)) as u32 * self.bucket_ticks)
            .max((other.cdf.len().saturating_sub(1)) as u32 * other.bucket_ticks);
        let n = (max_t.div_ceil(b) as usize) + 1;
        let mut cdf = Vec::with_capacity(n);
        for i in 0..n {
            let t = (i as u32) * b;
            let fa = self.eval_at(t);
            let fb = other.eval_at(t);
            cdf.push(fa * fb);
        }
        Self { bucket_ticks: b, cdf }
    }

    /// Exact discrete convolution for serial `T_a + T_b`.
    pub fn serial_sum(&self, other: &Self) -> Self {
        let b = self.bucket_ticks.max(other.bucket_ticks).max(1);
        let pmf_a = self.to_pmf_on(b);
        let pmf_b = other.to_pmf_on(b);
        let mut out_pmf = vec![0.0; pmf_a.len() + pmf_b.len() - 1];
        for (i, &pa) in pmf_a.iter().enumerate() {
            if pa <= 1e-12 {
                continue;
            }
            for (j, &pb) in pmf_b.iter().enumerate() {
                out_pmf[i + j] += pa * pb;
            }
        }
        let mut cdf = Vec::with_capacity(out_pmf.len());
        let mut acc = 0.0;
        for p in out_pmf {
            acc = (acc + p).min(1.0);
            cdf.push(acc);
        }
        Self { bucket_ticks: b, cdf }
    }

    pub fn eval_at(&self, ticks: u32) -> f64 {
        let idx = (ticks / self.bucket_ticks) as usize;
        if idx >= self.cdf.len() {
            *self.cdf.last().unwrap_or(&1.0)
        } else {
            self.cdf[idx]
        }
    }

    fn to_pmf_on(&self, bucket: u32) -> Vec<f64> {
        let max_t = (self.cdf.len().saturating_sub(1)) as u32 * self.bucket_ticks;
        let n = (max_t.div_ceil(bucket) as usize) + 1;
        let mut pmf = Vec::with_capacity(n);
        let mut prev = 0.0;
        for i in 0..n {
            let c = self.eval_at((i as u32) * bucket);
            pmf.push((c - prev).max(0.0));
            prev = c;
        }
        if let Some(last) = pmf.last_mut() {
            *last += (1.0 - prev).max(0.0);
        }
        pmf
    }
}

/// Computes exact discrete DP acquisition time CDF for gathering `>= target_qty` items
/// where each attempt takes `ticks_per_attempt` ticks after `setup_ticks` travel,
/// using exact single-attempt `YieldPmf`.
pub fn acquisition_time_cdf(
    pmf: &YieldPmf,
    target_qty: u16,
    setup_ticks: u32,
    ticks_per_attempt: u32,
    max_attempts: usize,
    bucket_ticks: u32,
) -> TimeCdf {
    if target_qty == 0 {
        return TimeCdf::deterministic(0, bucket_ticks);
    }
    let mean_yield = pmf.mean();
    if mean_yield <= 0.0 {
        return TimeCdf::deterministic(crate::tropical::INF_T, bucket_ticks);
    }

    #[cfg(feature = "mutant-mean-only")]
    {
        // Mutant: ignores tail variance and collapses to deterministic mean!
        let _ = max_attempts;
        let exp_attempts = ((target_qty as f64) / mean_yield).ceil() as u32;
        return TimeCdf::deterministic(
            setup_ticks.saturating_add(exp_attempts.saturating_mul(ticks_per_attempt)),
            bucket_ticks,
        );
    }

    let q = target_qty as usize;
    // `state[k]` = probability of holding exactly `k` items (`0..q`); `done` accumulates `>= q`
    let mut state = vec![0.0f64; q];
    state[0] = 1.0;
    let mut cdf_attempts = Vec::with_capacity(max_attempts + 1);
    cdf_attempts.push(0.0);
    let mut done = 0.0f64;

    for _ in 1..=max_attempts {
        let mut next = vec![0.0f64; q];
        for (have, &p_have) in state.iter().enumerate() {
            if p_have <= 1e-13 {
                continue;
            }
            for (gain, &p_gain) in pmf.probs.iter().enumerate() {
                if p_gain <= 1e-13 {
                    continue;
                }
                let tot = have + gain;
                let prod = p_have * p_gain;
                if tot >= q {
                    done += prod;
                } else {
                    next[tot] += prod;
                }
            }
        }
        state = next;
        cdf_attempts.push(done.min(1.0));
        if done >= 0.9999 {
            break;
        }
    }

    let b = bucket_ticks.max(1);
    let max_t = setup_ticks + ((cdf_attempts.len() - 1) as u32) * ticks_per_attempt;
    let nb = (max_t.div_ceil(b) as usize) + 1;
    let mut cdf = vec![0.0; nb];
    for (idx, item) in cdf.iter_mut().enumerate() {
        let t = (idx as u32) * b;
        if t < setup_ticks {
            *item = 0.0;
        } else {
            let n_att = ((t - setup_ticks) / ticks_per_attempt.max(1)) as usize;
            let p = if n_att >= cdf_attempts.len() {
                *cdf_attempts.last().unwrap_or(&1.0)
            } else {
                cdf_attempts[n_att]
            };
            *item = p;
        }
    }
    TimeCdf { bucket_ticks: b, cdf }
}

/// Evaluates Taleb-Douady structured fragility:
/// `H(x, delta) = 0.5 * (T_p95(x + delta) + T_p95(x - delta)) - T_p95(x)`.
/// Positive `H` = convex loss under structured physical shock (fragile).
/// Zero / negative `H` = robust or antifragile under shock.
pub fn structured_fragility<F>(nominal_p95: f64, mut eval_p95_with_shock: F) -> f64
where
    F: FnMut(i32) -> f64,
{
    #[cfg(feature = "mutant-mean-only")]
    {
        let _ = (nominal_p95, eval_p95_with_shock(0));
        return 0.0;
    }

    #[cfg(not(feature = "mutant-mean-only"))]
    {
        let up = eval_p95_with_shock(1);
        let down = eval_p95_with_shock(-1);
        0.5 * (up + down) - nominal_p95
    }
}

/// Lexicographic Via-Negativa Barbell comparator:
/// 1. Safe (`ruin_veto == false`) strictly beats `ruin_veto == true`.
/// 2. If all candidates face ruin (Death Ground), higher `log_survive` wins (never freezes).
/// 3. Among safe candidates, lower `p95_ticks + max(0.0, fragility_h)` wins, breaking ties on `p50_ticks`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarbellScore {
    pub ruin_veto: bool,
    pub log_survive: f64,
    pub p50_ticks: u32,
    pub p95_ticks: u32,
    pub fragility_h: f64,
}

impl BarbellScore {
    pub fn is_better_than(&self, other: &Self) -> bool {
        match (self.ruin_veto, other.ruin_veto) {
            (false, true) => return true,
            (true, false) => return false,
            (true, true) => {
                if (self.log_survive - other.log_survive).abs() > 1e-9 {
                    return self.log_survive > other.log_survive;
                }
                return self.p95_ticks < other.p95_ticks;
            }
            (false, false) => {}
        }
        let s_eff = (self.p95_ticks as f64) + self.fragility_h.max(0.0);
        let o_eff = (other.p95_ticks as f64) + other.fragility_h.max(0.0);
        if (s_eff - o_eff).abs() > 1e-6 {
            s_eff < o_eff
        } else {
            self.p50_ticks < other.p50_ticks
        }
    }
}

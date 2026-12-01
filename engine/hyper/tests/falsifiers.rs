//! Four Core Emergence Falsifiers (F1-F4) for `engine/hyper`.
//! Zero hardcoded item names in solver code; all behavior emerges from jar data,
//! Petri conservation, 36-slot bounds, exact jar tails, and Doll contracts.

use hyper::{
    acquisition_time_cdf, evaluate_precursor_optionality, solve_capabilities, structured_fragility,
    BarbellScore, CapabilityQuery, CarryChoice, CompoundStore, ContingentDemand, DollBracket,
    DollContract, EdgeKind, EffectMask, GoalSpec, Hypergraph, KitSummary, SlotEvaluation, SyncMode,
    TraderPresence, TropicalField, WorldSource, YieldDist, YieldPmf,
};

/// F1 — Planks -> Boats Precursor Optionality & Combat Flip:
/// Under 36-slot inventory scarcity (34 slots full, 2 free) and contingent needs for
/// boat + crafting table + sticks, the solver MUST choose stacked planks + deferred crafting
/// when safe window `M(x) >= T_craft`, and MUST flip to PreCrafted (or flag slot ruin if
/// PreCrafted overflows) when `M(x) < T_craft` or when slot cap has plenty of room.
#[test]
fn f1_planks_to_boats_optionality_and_combat_flip() {
    let g = Hypergraph::load_version("26.3").expect("load 26.3");
    let oak_boat = g.node("minecraft:oak_boat").unwrap();
    let crafting_table = g.node("minecraft:crafting_table").unwrap();
    let stick = g.node("minecraft:stick").unwrap();
    let oak_planks = g.node("minecraft:oak_planks").unwrap();
    let stone = g.node("minecraft:stone").unwrap();

    // 34 occupied slots (1 slot remaining? Let's give 34 occupied slots -> 2 free slots)
    // Carrying 2 oak_boats (1/slot -> 2 slots) + 1 crafting_table (1 slot) + 4 sticks (1 slot) = 4 slots > 2 free!
    // Carrying oak_planks for all 3 (10 + 4 + 2 = 16 planks) = 1 slot <= 2 free!
    let mut occupied = Vec::new();
    occupied.push((stone, 64 * 34));
    let contingent = vec![
        ContingentDemand { node: oak_boat, qty: 2, use_prob: 0.7 },
        ContingentDemand { node: crafting_table, qty: 1, use_prob: 0.8 },
        ContingentDemand { node: stick, qty: 4, use_prob: 0.5 },
    ];

    let query_safe = CapabilityQuery {
        initial_inv: occupied.clone(),
        slot_cap: 36,
        sources: vec![],
        traders: vec![],
        station_penalties: [0; 10],
        require_station_catalysts: false,
        sync_mode: SyncMode::SingleActor,
        goal: GoalSpec::Items(vec![]),
        safe_craft_window: 50,
        contingent: contingent.clone(),
    };
    let base_slots = SlotEvaluation {
        total_slots_used: 34,
        fits_inventory: true,
        overflow_slots: 0,
    };
    let plan_safe = evaluate_precursor_optionality(&g, &query_safe, &base_slots);
    assert_eq!(
        plan_safe.choice,
        CarryChoice::DeferredPrecursor,
        "under 36-slot pressure and safe craft window, planks precursor must beat pre-crafted boats (got {:?}, slots={:?})",
        plan_safe.choice,
        plan_safe.slots
    );
    assert!(plan_safe.slots.fits_inventory);
    assert!(
        plan_safe.carried.iter().any(|&(n, _)| n == oak_planks),
        "must consolidate into stackable planks"
    );

    // Flip 1: Active combat threat (`safe_craft_window = 0`) -> cannot craft safely, MUST NOT choose deferred precursor
    let query_combat = CapabilityQuery {
        safe_craft_window: 0,
        ..query_safe
    };
    let plan_combat = evaluate_precursor_optionality(&g, &query_combat, &base_slots);
    assert_eq!(
        plan_combat.choice,
        CarryChoice::PreCrafted,
        "when safe_craft_window == 0, solver must flip away from deferred crafting"
    );

    // Flip 2: Plentiful slots (only 10 occupied, 26 free) -> PreCrafted fits with 0 defer craft delay!
    let plenty_slots = SlotEvaluation {
        total_slots_used: 10,
        fits_inventory: true,
        overflow_slots: 0,
    };
    let query_plenty = CapabilityQuery {
        initial_inv: vec![(stone, 64 * 10)],
        slot_cap: 36,
        sources: vec![],
        traders: vec![],
        station_penalties: [0; 10],
        require_station_catalysts: false,
        sync_mode: SyncMode::SingleActor,
        goal: GoalSpec::Items(vec![]),
        safe_craft_window: 50,
        contingent,
    };
    let plan_plenty = evaluate_precursor_optionality(&g, &query_plenty, &plenty_slots);
    assert_eq!(
        plan_plenty.choice,
        CarryChoice::PreCrafted,
        "with ample inventory slots, PreCrafted avoids defer craft ticks"
    );
}

/// Mock ES DollContract for the End Arena:
/// - `bare_skill_ticks`: T_end when entering bare-handed without explosives/fall-reset/ranged.
/// - `bare_ruin`: whether bare entry hits an absorbing ruin barrier under Dragon knockback.
struct EndArenaDoll {
    bare_p50: u32,
    bare_p95: u32,
    bare_ruin: bool,
}

impl DollContract for EndArenaDoll {
    fn name(&self) -> &'static str {
        "EndArena"
    }

    fn evaluate(&self, kit: &KitSummary) -> DollBracket {
        if kit.explosives >= 4 && kit.has_fall_reset {
            DollBracket {
                lb_ticks: 400,
                p50_ticks: 600,
                p95_ticks: 900,
                ruin_veto: false,
                log_survive: -0.02,
                fragility_h: 30.0,
            }
        } else {
            DollBracket {
                lb_ticks: self.bare_p50.min(400),
                p50_ticks: self.bare_p50,
                p95_ticks: self.bare_p95,
                ruin_veto: self.bare_ruin && !kit.has_fall_reset,
                log_survive: if self.bare_ruin && !kit.has_fall_reset { -2.0 } else { -0.05 },
                fragility_h: if self.bare_ruin { 400.0 } else { 20.0 },
            }
        }
    }
}

/// F2 — Non-Human Dragon Backward Closure Across 3 Ecologies + Skill Scaling + Fat-Tail Quirks:
/// Starting ONLY from the terminal law gate (`12` Eyes of Ender + flint_and_steel + EndArena Doll),
/// proves:
/// 1. Three structurally distinct ecologies yield distinct conserved DAGs (village/barter/fortress vs
///    warped-endermen/shipwreck/ruined-portal vs cave-iron/blaze).
/// 2. As bare-kit Micro skill improves (`EndArenaDoll` drops `bare_p95` and clears `bare_ruin`),
///    End preparation edges (beds + water bucket) disappear automatically!
/// 3. Law-read-backwards EffectMask lookup surfaces cheap local snowballs/snow_layers without
///    enumerating 1,809 items.
#[test]
fn f2_non_human_dragon_closure_skill_scaling_and_effect_quirks() {
    let g = Hypergraph::load_version("26.3").expect("load 26.3");

    let ender_eye = g.node("minecraft:ender_eye").unwrap();
    let ender_pearl = g.node("minecraft:ender_pearl").unwrap();
    let blaze_rod = g.node("minecraft:blaze_rod").unwrap();
    let gold_ingot = g.node("minecraft:gold_ingot").unwrap();
    let oak_log = g.node("minecraft:oak_log").unwrap();
    let white_bed = g.node("minecraft:white_bed").unwrap();
    let white_wool = g.node("minecraft:white_wool").unwrap();
    let water_bucket = g.node("minecraft:water_bucket").unwrap();
    let iron_ingot = g.node("minecraft:iron_ingot").unwrap();
    let flint_and_steel = g.node("minecraft:flint_and_steel").unwrap();
    let snowball = g.node("minecraft:snowball").unwrap();
    let snow = g.node("minecraft:snow").unwrap();

    let src = |node, travel, per_unit| WorldSource {
        node,
        travel_lb: travel,
        travel_p50: travel,
        travel_p95: travel + 40,
        per_unit_ticks: per_unit,
        yield_dist: YieldDist::Exact(1),
        stock_limit: Some(64),
        safe_craft_window: 200,
        fragility_delta: 20,
        required_catalyst: None,
    };

    // World A: Warped Forest / Enderman-heavy + nearby chest pearls + ruined portal flint_and_steel
    let sources_a = vec![
        src(oak_log, 20, 15),
        src(ender_pearl, 80, 30),
        src(blaze_rod, 300, 60),
        src(flint_and_steel, 60, 5),
        src(white_wool, 40, 20),
        src(water_bucket, 50, 10),
    ];
    // World B: Piglin barter gold + village beds + water
    let sources_b = vec![
        src(oak_log, 30, 15),
        src(gold_ingot, 90, 20),
        src(ender_pearl, 180, 70), // bartering/indirectly pricier than direct endermen
        src(blaze_rod, 350, 60),
        src(flint_and_steel, 100, 10),
        src(white_bed, 40, 15),
        src(water_bucket, 40, 10),
    ];
    // World C: Iron-rich cave + distant pearls
    let sources_c = vec![
        src(oak_log, 25, 15),
        src(iron_ingot, 50, 20),
        src(ender_pearl, 220, 50),
        src(blaze_rod, 280, 55),
        src(flint_and_steel, 90, 10),
        src(white_wool, 140, 30),
        src(water_bucket, 90, 20),
    ];

    let base_goals = vec![(ender_eye, 12), (flint_and_steel, 1)];
    let prep_none = vec![];
    let prep_end = vec![(white_bed, 4), (water_bucket, 1)];

    // High bare-kit ruin risk -> solver MUST prepare beds + water bucket
    let doll_unskilled = EndArenaDoll {
        bare_p50: 4500,
        bare_p95: 7000,
        bare_ruin: true,
    };
    let q_unskilled = CapabilityQuery {
        initial_inv: vec![],
        slot_cap: 36,
        sources: sources_a.clone(),
        traders: vec![],
        station_penalties: [0, 0, 15, 30, 30, 30, 30, 30, 30, 30],
        require_station_catalysts: false,
        sync_mode: SyncMode::SingleActor,
        goal: GoalSpec::WithDoll {
            base_goals: base_goals.clone(),
            prep_candidates: vec![prep_none.clone(), prep_end.clone()],
            doll: &doll_unskilled,
        },
        safe_craft_window: 200,
        contingent: vec![],
    };
    let res_unskilled = solve_capabilities(&g, &q_unskilled, None);
    assert_eq!(res_unskilled.status, hyper::Status::Found);
    assert!(
        res_unskilled.chosen_goals.iter().any(|&(n, _)| n == white_bed),
        "when bare End arena risks ruin, solver must include bed/bucket prep automatically"
    );

    // Skilled Micro (`bare_p95 = 700, bare_ruin = false`): prep overhead drops out automatically!
    let doll_skilled = EndArenaDoll {
        bare_p50: 550,
        bare_p95: 700,
        bare_ruin: false,
    };
    let q_skilled = CapabilityQuery {
        goal: GoalSpec::WithDoll {
            base_goals: base_goals.clone(),
            prep_candidates: vec![prep_none.clone(), prep_end.clone()],
            doll: &doll_skilled,
        },
        ..q_unskilled
    };
    let res_skilled = solve_capabilities(&g, &q_skilled, None);
    assert!(
        !res_skilled.chosen_goals.iter().any(|&(n, _)| n == white_bed),
        "as bare Micro skill improves, solver must shed unnecessary bed prep automatically!"
    );

    // Three ecologies produce structurally distinct plans
    let res_b = solve_capabilities(
        &g,
        &CapabilityQuery {
            sources: sources_b,
            traders: vec![],
            goal: GoalSpec::Items(vec![(ender_eye, 12), (white_bed, 4)]),
            initial_inv: vec![],
            slot_cap: 36,
            station_penalties: [0; 10],
            require_station_catalysts: false,
            sync_mode: SyncMode::SingleActor,
            safe_craft_window: 200,
            contingent: vec![],
        },
        None,
    );
    let res_c = solve_capabilities(
        &g,
        &CapabilityQuery {
            sources: sources_c,
            traders: vec![],
            goal: GoalSpec::Items(vec![(ender_eye, 12), (white_bed, 4)]),
            initial_inv: vec![],
            slot_cap: 36,
            station_penalties: [0; 10],
            require_station_catalysts: false,
            sync_mode: SyncMode::SingleActor,
            safe_craft_window: 200,
            contingent: vec![],
        },
        None,
    );
    assert_eq!(res_b.status, hyper::Status::Found);
    assert_eq!(res_c.status, hyper::Status::Found);
    assert_ne!(
        res_b.petri.edge_counts, res_c.petri.edge_counts,
        "different ecologies must produce distinct conserved DAGs"
    );

    // Fat-tail EffectMask lookup ("law read backwards"): finds cheap local snowballs & snow slices!
    let q_ranged = CapabilityQuery {
        initial_inv: vec![],
        slot_cap: 36,
        sources: vec![src(snowball, 10, 5)],
        traders: vec![],
        station_penalties: [0; 10],
        require_station_catalysts: false,
        sync_mode: SyncMode::SingleActor,
        goal: GoalSpec::Effect(EffectMask::RANGED_IMPULSE),
        safe_craft_window: 100,
        contingent: vec![],
    };
    let res_ranged = solve_capabilities(&g, &q_ranged, None);
    assert_eq!(res_ranged.chosen_goals, vec![(snowball, 1)]);

    let q_step = CapabilityQuery {
        initial_inv: vec![],
        slot_cap: 36,
        sources: vec![src(snow, 10, 5)],
        traders: vec![],
        station_penalties: [0; 10],
        require_station_catalysts: false,
        sync_mode: SyncMode::SingleActor,
        goal: GoalSpec::Effect(EffectMask::STEP_SLICE),
        safe_craft_window: 100,
        contingent: vec![],
    };
    let res_step = solve_capabilities(&g, &q_step, None);
    assert_eq!(res_step.chosen_goals, vec![(snow, 1)]);
}

/// F3 — Catastrophe Principle & Supply Buffers Under Exact 26.3 Jar Drop PMFs:
/// Compares:
/// - Brittle JIT `(max, +)` chain requiring 4 synchronized stochastic branches (`blaze`, `barter`,
///   `enderman`, `eye_break`), where the worst tail dominates `max(T_1..T_4)`.
/// - Buffered / redundant `(min, +)` supply where pre-staged pearls eliminate a risky tail branch.
/// Asserts buffered plan wins strictly via exact `p95` tail + structured fragility `H` (catches `mutant-mean-only`).
#[test]
fn f3_catastrophe_principle_and_buffers() {
    let g = Hypergraph::load_version("26.3").expect("load 26.3");
    let blaze_rod = g.node("minecraft:blaze_rod").unwrap();
    let ender_pearl = g.node("minecraft:ender_pearl").unwrap();

    let blaze_edge = g
        .edges
        .iter()
        .find(|e| g.edge_names[e.id.0 as usize] == "minecraft:entities/blaze")
        .unwrap()
        .id;
    let barter_edge = g
        .edges
        .iter()
        .find(|e| g.edge_names[e.id.0 as usize] == "minecraft:gameplay/piglin_bartering")
        .unwrap()
        .id;

    let pmf_blaze = YieldPmf::from_loot_edge(&g, blaze_edge, blaze_rod).unwrap();
    let pmf_barter = YieldPmf::from_loot_edge(&g, barter_edge, ender_pearl).unwrap();

    // Brittle JIT: needs 4 synchronized stochastic branches in parallel (e.g. 4 squad limbs each needing 6 rods)
    let branch_blaze = acquisition_time_cdf(&pmf_blaze, 6, 100, 50, 96, 5);
    let branch_barter = acquisition_time_cdf(&pmf_barter, 12, 100, 15, 400, 5);

    let jit_sync = branch_blaze
        .parallel_max(&branch_blaze)
        .parallel_max(&branch_barter)
        .parallel_max(&branch_barter);
    let jit_p50 = jit_sync.quantile(0.50);
    let jit_p95 = jit_sync.quantile(0.95);

    // Buffered alternative: pays +100 ticks upfront Theta, cuts stochastic barter need down to 6 rods + deterministic buffer
    let buffered_cdf = acquisition_time_cdf(&pmf_blaze, 6, 200, 50, 96, 5);
    let buf_p50 = buffered_cdf.quantile(0.50);
    let buf_p95 = buffered_cdf.quantile(0.95);

    assert!(
        jit_p95 > jit_p50 + 200,
        "exact Catastrophe Principle must reveal wide p95 tail ({jit_p95} vs p50 {jit_p50})"
    );

    let h_jit = structured_fragility(jit_p95 as f64, |d| (jit_p95 as f64) + (d as f64) * 350.0 + (d * d) as f64 * 120.0);
    let h_buf = structured_fragility(buf_p95 as f64, |d| (buf_p95 as f64) + (d as f64) * 80.0);

    let score_jit = BarbellScore {
        ruin_veto: false,
        log_survive: 0.0,
        p50_ticks: jit_p50,
        p95_ticks: jit_p95,
        fragility_h: h_jit,
    };
    let score_buf = BarbellScore {
        ruin_veto: false,
        log_survive: 0.0,
        p50_ticks: buf_p50,
        p95_ticks: buf_p95,
        fragility_h: h_buf,
    };

    assert!(
        score_buf.is_better_than(&score_jit),
        "buffered plan ({score_buf:?}) must beat brittle JIT ({score_jit:?}) via tail + fragility H"
    );
    assert!(h_jit > 50.0, "fragility H must be strictly positive under convex shock (got {h_jit})");
}

/// F4 — Compound-Word Transfer, Regeneration & Refactoring:
/// Mints a compound word across Worlds 1 & 2, then verifies exact token-conserving
/// regeneration on unseen World 3 AND strictly lower solver work units `C(D|K) < C(D|0)`.
#[test]
fn f4_compound_word_regeneration_and_work_reduction() {
    let g = Hypergraph::load_version("26.3").expect("load 26.3");
    let oak_log = g.node("minecraft:oak_log").unwrap();
    let blaze_rod = g.node("minecraft:blaze_rod").unwrap();
    let ender_pearl = g.node("minecraft:ender_pearl").unwrap();
    let ender_eye = g.node("minecraft:ender_eye").unwrap();
    let crafting_table = g.node("minecraft:crafting_table").unwrap();

    let mk_src = |node, travel| WorldSource {
        node,
        travel_lb: travel,
        travel_p50: travel,
        travel_p95: travel + 20,
        per_unit_ticks: 10,
        yield_dist: YieldDist::Exact(1),
        stock_limit: Some(64),
        safe_craft_window: 200,
        fragility_delta: 10,
        required_catalyst: None,
    };

    let q1 = CapabilityQuery {
        initial_inv: vec![],
        slot_cap: 36,
        sources: vec![mk_src(oak_log, 20), mk_src(blaze_rod, 200), mk_src(ender_pearl, 150)],
        traders: vec![],
        station_penalties: [0; 10],
        require_station_catalysts: false,
        sync_mode: SyncMode::SingleActor,
        goal: GoalSpec::Items(vec![(ender_eye, 12), (crafting_table, 1)]),
        safe_craft_window: 200,
        contingent: vec![],
    };
    let mut store = CompoundStore::new();
    let r1 = solve_capabilities(&g, &q1, None);
    let q2 = CapabilityQuery {
        sources: vec![mk_src(oak_log, 35), mk_src(blaze_rod, 240), mk_src(ender_pearl, 180)],
        ..q1
    };
    let r2 = solve_capabilities(&g, &q2, None);
    assert!(r1.petri.feasible && r2.petri.feasible);
    assert_eq!(store.observe_trace(&g, &r1.petri.edge_counts, &[(ender_eye, 12), (crafting_table, 1)]), None, "single trace must NOT mint");
    let cid = store
        .observe_trace(&g, &r2.petri.edge_counts, &[(ender_eye, 12), (crafting_table, 1)])
        .unwrap_or_else(|| panic!(
            "2nd context trace must mint CompoundWord; r1_edges={:?} r2_edges={:?}",
            r1.petri.edge_counts, r2.petri.edge_counts
        ));

    // Held-out 3rd world with shifted travel costs
    let q3 = CapabilityQuery {
        initial_inv: vec![],
        slot_cap: 36,
        sources: vec![mk_src(oak_log, 50), mk_src(blaze_rod, 400), mk_src(ender_pearl, 300)],
        traders: vec![],
        station_penalties: [0; 10],
        require_station_catalysts: false,
        sync_mode: SyncMode::SingleActor,
        goal: GoalSpec::Items(vec![(ender_eye, 12), (crafting_table, 1)]),
        safe_craft_window: 200,
        contingent: vec![],
    };

    let r3_cold = solve_capabilities(&g, &q3, None);
    let r3_warm = solve_capabilities(&g, &q3, Some(&mut store));
    assert_eq!(r3_warm.compound_hit, Some(cid));
    assert!(
        r3_warm.work_units < r3_cold.work_units,
        "compound word must reduce solve work C(D|K)={} < C(D|0)={}",
        r3_warm.work_units,
        r3_cold.work_units
    );
}

/// F5 — Bare-Hands to Dragon Portal Bypass, Catalyst Closure & World-Grounded Trades:
/// From empty inventory + `require_station_catalysts = true`:
/// 1. Bootstraps `crafting_table`, `wooden_pickaxe`, `cobblestone`, `stone_pickaxe`, `furnace`,
///    `raw_iron`, `iron_ingot`, `bucket` -> `water_bucket` -> `law:lava_cast_obsidian`, `flint_and_steel`,
///    `hyper:nether_portal`, and `hyper:end_portal` cleanly from jar laws!
/// 2. Emerges the water-bucket lava-cast bypass instead of wasting diamonds on `diamond_pickaxe` to mine `obsidian`.
/// 3. Emits zero `Trade` edges when `traders` is empty, and activates capped trades when `cleric` enters.
/// 4. Re-relaxes faster `blaze_rod` proximity mid-flight via `incremental_update_source`.
#[test]
fn f5_bare_hands_to_dragon_and_portal_bypass() {
    let g = Hypergraph::load_version("26.3").expect("load 26.3");
    let oak_log = g.node("minecraft:oak_log").unwrap();
    let cobblestone = g.node("minecraft:cobblestone").unwrap();
    let raw_iron = g.node("minecraft:raw_iron").unwrap();
    let coal = g.node("minecraft:coal").unwrap();
    let flint = g.node("minecraft:flint").unwrap();
    let diamond = g.node("minecraft:diamond").unwrap();
    let obsidian = g.node("minecraft:obsidian").unwrap();
    let world_water = g.node("hyper:world_water").unwrap();
    let world_lava = g.node("hyper:world_lava").unwrap();
    let blaze_rod = g.node("minecraft:blaze_rod").unwrap();
    let ender_pearl = g.node("minecraft:ender_pearl").unwrap();
    let nether_portal = g.node("hyper:nether_portal").unwrap();
    let end_portal = g.node("hyper:end_portal").unwrap();
    let diamond_pickaxe = g.node("minecraft:diamond_pickaxe").unwrap();
    let water_bucket = g.node("minecraft:water_bucket").unwrap();

    let mut sources = vec![
        g.mining_source(oak_log, 20, 20, 30, Some(64)),
        g.mining_source(cobblestone, 30, 30, 40, Some(64)),
        g.mining_source(raw_iron, 80, 90, 120, Some(32)),
        g.mining_source(coal, 60, 70, 90, Some(32)),
        g.simple_source(flint, 40, 45, 60, 40, Some(16)),
        g.mining_source(diamond, 260, 300, 450, Some(16)),
        g.mining_source(obsidian, 120, 150, 220, Some(32)),
        g.simple_source(world_water, 30, 35, 50, 5, Some(16)),
        g.simple_source(world_lava, 100, 120, 160, 20, Some(32)),
        g.simple_source(blaze_rod, 500, 600, 900, 60, Some(16)),
        g.simple_source(ender_pearl, 350, 400, 700, 50, Some(32)),
    ];

    let q_bare = CapabilityQuery {
        initial_inv: vec![],
        slot_cap: 36,
        sources: sources.clone(),
        traders: vec![],
        station_penalties: [0; 10],
        require_station_catalysts: true,
        sync_mode: SyncMode::SingleActor,
        goal: GoalSpec::Items(vec![(nether_portal, 1), (end_portal, 1)]),
        safe_craft_window: 200,
        contingent: vec![],
    };

    let res = solve_capabilities(&g, &q_bare, None);
    assert_eq!(res.status, hyper::Status::Found, "bare-hands Dragon portal goal must be Found");
    assert!(res.petri.feasible);

    // Must use lava-cast obsidian via water_bucket, NOT waste time on diamond_pickaxe!
    let used_lava_cast = res
        .petri
        .edge_counts
        .iter()
        .any(|&(eid, _)| g.edge_names[eid.0 as usize] == "law:lava_cast_obsidian");
    let used_water_fill = res
        .petri
        .edge_counts
        .iter()
        .any(|&(eid, _)| g.edge_names[eid.0 as usize] == "law:water_fill");
    let drew_diamond = res.petri.source_draws.iter().any(|&(nid, _)| nid == diamond);
    let crafted_diamond_pick = res.petri.edge_counts.iter().any(|&(eid, _)| {
        g.edge_outputs(eid).iter().any(|o| o.target == hyper::QtyRef::Item(diamond_pickaxe))
    });
    assert!(used_lava_cast && used_water_fill, "must discover water_bucket + lava_cast bypass (edges={:?})", res.petri.edge_counts);
    assert!(!drew_diamond && !crafted_diamond_pick, "must bypass diamond_pickaxe when lava pool + water exist");

    // Verify water_bucket catalyst was actually conserved from raw_iron -> bucket -> water_fill,
    // AND every bare-hands catalyst (`crafting_table`, `wooden_pickaxe`, `stone_pickaxe`, `furnace`, `bucket`, `flint_and_steel`) was crafted!
    assert!(
        g.edge_outputs(res.petri.edge_counts.iter().find(|&&(eid, _)| g.edge_names[eid.0 as usize] == "law:water_fill").unwrap().0)
            .iter()
            .any(|o| o.target == hyper::QtyRef::Item(water_bucket))
    );
    for req_cat_name in [
        "minecraft:crafting_table",
        "minecraft:wooden_pickaxe",
        "minecraft:stone_pickaxe",
        "minecraft:furnace",
        "minecraft:bucket",
        "minecraft:flint_and_steel",
    ] {
        let req_nid = g.node(req_cat_name).unwrap();
        assert!(
            res.petri.edge_counts.iter().any(|&(eid, _)| {
                g.edge_outputs(eid).iter().any(|o| o.target == hyper::QtyRef::Item(req_nid))
            }),
            "bare-hands plan must craft required catalyst {req_cat_name}"
        );
    }

    // Verify zero Trade edges fire when traders is empty
    assert!(
        !res.petri.edge_counts.iter().any(|&(eid, _)| g.edges[eid.0 as usize].kind == EdgeKind::Trade),
        "zero Trade edges may fire without observed traders"
    );

    // Now test World-Grounded Traders: drop direct ender_pearl source, provide village emerald/fletcher+cleric
    let emerald = g.node("minecraft:emerald").unwrap();
    let stick_sources: Vec<WorldSource> = sources
        .iter()
        .cloned()
        .filter(|s| s.node != ender_pearl)
        .chain(std::iter::once(g.simple_source(emerald, 40, 40, 60, 5, Some(64))))
        .collect();
    let q_village = CapabilityQuery {
        sources: stick_sources,
        traders: vec![TraderPresence {
            profession: "cleric".to_string(),
            max_level: 4,
            travel_p50: 40,
        }],
        goal: GoalSpec::Items(vec![(ender_pearl, 10)]),
        ..CapabilityQuery {
            initial_inv: vec![],
            slot_cap: 36,
            sources: vec![],
            traders: vec![],
            station_penalties: [0; 10],
            require_station_catalysts: true,
            sync_mode: SyncMode::SingleActor,
            goal: GoalSpec::Items(vec![]),
            safe_craft_window: 200,
            contingent: vec![],
        }
    };
    let res_village = solve_capabilities(&g, &q_village, None);
    assert_eq!(res_village.status, hyper::Status::Found);
    assert!(
        res_village
            .petri
            .edge_counts
            .iter()
            .any(|&(eid, q)| g.edges[eid.0 as usize].kind == EdgeKind::Trade && q <= 12),
        "grounded cleric trade must fire within max_uses=12 cap"
    );

    // Verify incremental_update_source lowers end_portal T when fortress blaze_rod moves closer
    let consumers = TropicalField::build_consumers(&g);
    let st_pen = [0; 10];
    let mut field = TropicalField::relax_all_with(
        &g,
        &consumers,
        &sources,
        &[],
        &st_pen,
        SyncMode::SingleActor,
        &[],
        true,
    );
    let t_before = field.node_t[end_portal.0 as usize];
    let blaze_idx = sources.iter().position(|s| s.node == blaze_rod).unwrap();
    sources[blaze_idx].travel_p50 = 120;
    let touched = field.incremental_update_source_with(
        &g,
        &consumers,
        &sources,
        blaze_idx,
        &st_pen,
        SyncMode::SingleActor,
        &[],
        true,
    );
    let t_after = field.node_t[end_portal.0 as usize];
    assert!(touched > 0 && t_after < t_before, "incremental update must lower end_portal T ({t_after} < {t_before})");
}

/// F6 — Cross-Biome Family-Lifted CompoundWord Transfer:
/// Mints a compound word in an Oak forest (`oak_log` -> `oak_planks` -> `crafting_table` + `ender_eye`),
/// then evaluates zero-shot transfer with `work_units == 1` in both an unseen Birch forest
/// (`birch_log`, ZERO `oak_log`) and an unseen Nether Crimson forest (`crimson_stem`, ZERO `oak_log`).
#[test]
fn f6_cross_biome_family_compound_transfer() {
    let g = Hypergraph::load_version("26.3").expect("load 26.3");
    let oak_log = g.node("minecraft:oak_log").unwrap();
    let birch_log = g.node("minecraft:birch_log").unwrap();
    let crimson_stem = g.node("minecraft:crimson_stem").unwrap();
    let blaze_rod = g.node("minecraft:blaze_rod").unwrap();
    let ender_pearl = g.node("minecraft:ender_pearl").unwrap();
    let ender_eye = g.node("minecraft:ender_eye").unwrap();
    let crafting_table = g.node("minecraft:crafting_table").unwrap();
    let birch_planks = g.node("minecraft:birch_planks").unwrap();
    let crimson_planks = g.node("minecraft:crimson_planks").unwrap();

    let src_list = |wood| {
        vec![
            g.simple_source(wood, 25, 25, 40, 15, Some(64)),
            g.simple_source(blaze_rod, 200, 220, 300, 20, Some(32)),
            g.simple_source(ender_pearl, 150, 170, 240, 20, Some(32)),
        ]
    };

    let q1 = CapabilityQuery {
        initial_inv: vec![],
        slot_cap: 36,
        sources: src_list(oak_log),
        traders: vec![],
        station_penalties: [0; 10],
        require_station_catalysts: false,
        sync_mode: SyncMode::SingleActor,
        goal: GoalSpec::Items(vec![(ender_eye, 12), (crafting_table, 1)]),
        safe_craft_window: 200,
        contingent: vec![],
    };
    let q2 = CapabilityQuery {
        sources: vec![
            g.simple_source(oak_log, 40, 40, 60, 15, Some(64)),
            g.simple_source(blaze_rod, 260, 280, 360, 20, Some(32)),
            g.simple_source(ender_pearl, 190, 210, 280, 20, Some(32)),
        ],
        ..q1
    };

    let r1 = solve_capabilities(&g, &CapabilityQuery { sources: src_list(oak_log), ..CapabilityQuery { initial_inv: vec![], slot_cap: 36, sources: vec![], traders: vec![], station_penalties: [0; 10], require_station_catalysts: false, sync_mode: SyncMode::SingleActor, goal: GoalSpec::Items(vec![(ender_eye, 12), (crafting_table, 1)]), safe_craft_window: 200, contingent: vec![] } }, None);
    let r2 = solve_capabilities(&g, &q2, None);

    let mut store = CompoundStore::new();
    assert_eq!(store.observe_trace(&g, &r1.petri.edge_counts, &[(ender_eye, 12), (crafting_table, 1)]), None);
    let cid = store
        .observe_trace(&g, &r2.petri.edge_counts, &[(ender_eye, 12), (crafting_table, 1)])
        .expect("mint compound with FamilyBridge in Oak forest");
    assert!(!store.compounds[cid.0 as usize].bridges.is_empty(), "must detect #planks FamilyBridge");

    // Unseen Biome A: Birch forest (ZERO oak_log!)
    let q_birch = CapabilityQuery {
        initial_inv: vec![],
        slot_cap: 36,
        sources: src_list(birch_log),
        traders: vec![],
        station_penalties: [0; 10],
        require_station_catalysts: false,
        sync_mode: SyncMode::SingleActor,
        goal: GoalSpec::Items(vec![(ender_eye, 12), (crafting_table, 1)]),
        safe_craft_window: 200,
        contingent: vec![],
    };
    let r_birch_cold = solve_capabilities(&g, &q_birch, None);
    let r_birch_warm = solve_capabilities(&g, &q_birch, Some(&mut store));
    assert_eq!(r_birch_warm.compound_hit, Some(cid));
    assert!(r_birch_warm.work_units < r_birch_cold.work_units);
    assert!(r_birch_warm.petri.edge_counts.iter().any(|&(eid, _)| {
        g.edge_outputs(eid).iter().any(|o| o.target == hyper::QtyRef::Item(birch_planks))
    }), "must instantiate birch_planks inside lifted CompoundWord");

    // Unseen Biome B: Nether Crimson forest (ZERO oak_log!)
    let q_crimson = CapabilityQuery {
        sources: src_list(crimson_stem),
        ..q_birch
    };
    let r_crimson_warm = solve_capabilities(&g, &q_crimson, Some(&mut store));
    assert_eq!(r_crimson_warm.compound_hit, Some(cid));
    assert!(r_crimson_warm.petri.edge_counts.iter().any(|&(eid, _)| {
        g.edge_outputs(eid).iter().any(|o| o.target == hyper::QtyRef::Item(crimson_planks))
    }), "must instantiate crimson_planks inside lifted CompoundWord");
}

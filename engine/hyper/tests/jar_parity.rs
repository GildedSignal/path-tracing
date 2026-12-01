use hyper::{
    is_positive_yield_cycle, solve_petri_conservation, EdgeKind, Hypergraph, Station,
    SyncMode, TropicalField, WorldSource, YieldDist, YieldPmf,
};

#[test]
fn loads_both_26_3_and_26_2_within_l2_budget() {
    let g263 = Hypergraph::load_version("26.3").expect("load 26.3");
    let g262 = Hypergraph::load_version("26.2").expect("load 26.2");

    assert_eq!(g263.data_version, 5023);
    assert_eq!(g262.data_version, 4903);

    let csr = g263.core_csr_bytes();
    assert!(
        csr < 512 * 1024,
        "26.3 core_csr_bytes = {} bytes exceeded 512 KB L2 budget",
        csr
    );

    let recipe_count = g263.edges.iter().filter(|e| e.kind == EdgeKind::Recipe).count();
    let brewing_count = g263
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Recipe && e.station == Station::BrewingStand)
        .count();
    let loot_count = g263.edges.iter().filter(|e| e.kind == EdgeKind::Loot).count();
    let trade_count = g263.edges.iter().filter(|e| e.kind == EdgeKind::Trade).count();
    let refused_count = g263.refused_edges.count_ones();

    assert!(recipe_count >= 2000, "recipes={recipe_count}");
    assert!(brewing_count >= 270, "brewing={brewing_count}");
    assert!(loot_count >= 1400, "loot={loot_count}");
    assert!(trade_count >= 380, "trades={trade_count}");
    assert!(g263.tag_names.len() >= 230, "tags={}", g263.tag_names.len());
    assert!(refused_count > 0, "unmodeled special rules must emit explicit Status::Refused");

    // Verify 26.2 cross-check counts
    let r262 = g262.edges.iter().filter(|e| e.kind == EdgeKind::Recipe).count();
    let l262 = g262.edges.iter().filter(|e| e.kind == EdgeKind::Loot).count();
    assert!(r262 >= 1500, "26.2 recipes={r262}");
    assert!(l262 >= 1300, "26.2 loot={l262}");
}

#[test]
fn brewing_components_and_stack_sizes_match_jar() {
    let g = Hypergraph::load_version("26.3").expect("load 26.3");

    let awk = g
        .node("minecraft:potion[potion=minecraft:awkward]")
        .expect("awkward potion node");
    let fres = g
        .node("minecraft:potion[potion=minecraft:fire_resistance]")
        .expect("fire_resistance potion node");
    let str_ling = g
        .node("minecraft:lingering_potion[potion=minecraft:strength]")
        .expect("lingering strength node");

    assert_ne!(awk, fres);
    assert_ne!(
        g.items[awk.0 as usize].component_tag,
        g.items[fres.0 as usize].component_tag,
        "potion_contents component tags must stay distinct"
    );
    assert_ne!(
        g.items[str_ling.0 as usize].component_tag, 0,
        "lingering strength must retain component tag"
    );

    // Exact jar stack sizes
    assert_eq!(g.items[g.node("minecraft:oak_planks").unwrap().0 as usize].max_stack, 64);
    assert_eq!(g.items[g.node("minecraft:ender_pearl").unwrap().0 as usize].max_stack, 16);
    assert_eq!(g.items[g.node("minecraft:oak_boat").unwrap().0 as usize].max_stack, 1);
    assert_eq!(g.items[g.node("minecraft:water_bucket").unwrap().0 as usize].max_stack, 1);
    assert_eq!(g.items[g.node("minecraft:white_bed").unwrap().0 as usize].max_stack, 1);

    // Exact jar loot PMFs
    let blaze_edge = g
        .edges
        .iter()
        .find(|e| g.edge_names[e.id.0 as usize] == "minecraft:entities/blaze")
        .unwrap()
        .id;
    let blaze_rod = g.node("minecraft:blaze_rod").unwrap();
    let blaze_pmf = YieldPmf::from_loot_edge(&g, blaze_edge, blaze_rod).unwrap();
    assert!((blaze_pmf.mean() - 0.5).abs() < 1e-6);

    let barter_edge = g
        .edges
        .iter()
        .find(|e| g.edge_names[e.id.0 as usize] == "minecraft:gameplay/piglin_bartering")
        .unwrap()
        .id;
    let pearl = g.node("minecraft:ender_pearl").unwrap();
    let barter_pmf = YieldPmf::from_loot_edge(&g, barter_edge, pearl).unwrap();
    // 26.3 piglin bartering: weight 10 / 469 (incl. dried_ghast), uniform 2..=4 -> mean = 30 / 469
    assert!((barter_pmf.mean() - (30.0 / 469.0)).abs() < 1e-5, "got {}", barter_pmf.mean());
}

#[test]
fn petri_conservation_forbids_iron_double_spend() {
    let g = Hypergraph::load_version("26.3").expect("load 26.3");
    let consumers = TropicalField::build_consumers(&g);
    let iron = g.node("minecraft:iron_ingot").unwrap();
    let stick = g.node("minecraft:stick").unwrap();
    let pick = g.node("minecraft:iron_pickaxe").unwrap();
    let bucket = g.node("minecraft:bucket").unwrap();

    let st_pen = [0; 10];
    // Give EXACTLY 3 iron ingots and 2 sticks: enough for EITHER pickaxe (3) OR bucket (3), NEVER both!
    let init_3 = vec![(iron, 3), (stick, 2)];
    let field_3 = TropicalField::relax_all(&g, &consumers, &[], &init_3, &st_pen, SyncMode::SingleActor);
    let cone_3 = field_3.backward_cone(&g, &[pick, bucket], 128);
    let res_3 = solve_petri_conservation(&g, &cone_3, &field_3, &[], &init_3, &[(pick, 1), (bucket, 1)], &st_pen);
    assert!(
        !res_3.feasible,
        "3 iron ingots cannot produce BOTH iron_pickaxe and bucket (double-spend bug!)"
    );

    // Give 6 iron ingots + 2 sticks -> MUST succeed!
    let init_6 = vec![(iron, 6), (stick, 2)];
    let field_6 = TropicalField::relax_all(&g, &consumers, &[], &init_6, &st_pen, SyncMode::SingleActor);
    let cone_6 = field_6.backward_cone(&g, &[pick, bucket], 128);
    let res_6 = solve_petri_conservation(&g, &cone_6, &field_6, &[], &init_6, &[(pick, 1), (bucket, 1)], &st_pen);
    assert!(res_6.feasible, "6 iron + 2 sticks must satisfy pickaxe + bucket");

    // Smelting raw iron requires fuel conservation!
    let raw_iron = g.node("minecraft:raw_iron").unwrap();
    let coal = g.node("minecraft:coal").unwrap();
    let src_no_fuel = vec![WorldSource {
        node: raw_iron,
        travel_lb: 10,
        travel_p50: 10,
        travel_p95: 10,
        per_unit_ticks: 10,
        yield_dist: YieldDist::Exact(1),
        stock_limit: Some(8),
        safe_craft_window: 300,
        fragility_delta: 0,
        required_catalyst: None,
    }];
    let f_nf = TropicalField::relax_all(&g, &consumers, &src_no_fuel, &[], &st_pen, SyncMode::SingleActor);
    let c_nf = f_nf.backward_cone(&g, &[iron], 128);
    let r_nf = solve_petri_conservation(&g, &c_nf, &f_nf, &src_no_fuel, &[], &[(iron, 1)], &st_pen);
    assert!(!r_nf.feasible, "smelting raw_iron with zero fuel must be infeasible");

    let src_fuel = vec![
        src_no_fuel[0].clone(),
        WorldSource {
            node: coal,
            travel_lb: 10,
            travel_p50: 10,
            travel_p95: 10,
            per_unit_ticks: 10,
            yield_dist: YieldDist::Exact(1),
            stock_limit: Some(8),
            safe_craft_window: 300,
            fragility_delta: 0,
            required_catalyst: None,
        },
    ];
    let f_wf = TropicalField::relax_all(&g, &consumers, &src_fuel, &[], &st_pen, SyncMode::SingleActor);
    let c_wf = f_wf.backward_cone(&g, &[iron], 128);
    let r_wf = solve_petri_conservation(&g, &c_wf, &f_wf, &src_fuel, &[], &[(iron, 4)], &st_pen);
    assert!(r_wf.feasible);
    assert_eq!(r_wf.fuel_ticks_needed, 800, "4 raw_iron smelting requires 800 furnace burn ticks");

    // Verify positive-yield cycle detector on iron_block <-> iron_ingot (zero net gain = NOT positive)
    // vs oak_log -> oak_planks (net positive planks if log supplied, or stone_slab cycle check)
    let edge_to_block = g.edges.iter().find(|e| g.edge_names[e.id.0 as usize] == "iron_block").unwrap().id;
    let edge_to_ingot = g.edges.iter().find(|e| g.edge_names[e.id.0 as usize] == "iron_ingot_from_iron_block").unwrap().id;
    assert_eq!(
        is_positive_yield_cycle(&g, &[(edge_to_block, 1), (edge_to_ingot, 1)], iron),
        None,
        "9 ingots <-> 1 iron block is conservative, not a positive-yield cycle"
    );
}

#[test]
fn mining_tool_tiers_match_jar() {
    let g = Hypergraph::load_version("26.3").expect("load 26.3");
    let cobble = g.node("minecraft:cobblestone").unwrap();
    let raw_iron = g.node("minecraft:raw_iron").unwrap();
    let diamond = g.node("minecraft:diamond").unwrap();
    let obsidian = g.node("minecraft:obsidian").unwrap();

    assert_eq!(g.mining_rules[cobble.0 as usize].min_pick_tier, 1, "stone/cobble requires tier 1");
    assert_eq!(g.mining_rules[raw_iron.0 as usize].min_pick_tier, 2, "iron_ore requires tier 2");
    assert_eq!(g.mining_rules[diamond.0 as usize].min_pick_tier, 3, "diamond_ore requires tier 3");
    assert_eq!(g.mining_rules[obsidian.0 as usize].min_pick_tier, 4, "obsidian requires tier 4");

    // Verify 26.3 copper_pickaxe sits in hyper:pickaxe_tier_2 (and golden_pickaxe is only tier 1)
    let tier2 = g.tag("hyper:pickaxe_tier_2").expect("pickaxe_tier_2 tag");
    let copper_pick = g.node("minecraft:copper_pickaxe").unwrap();
    let stone_pick = g.node("minecraft:stone_pickaxe").unwrap();
    let gold_pick = g.node("minecraft:golden_pickaxe").unwrap();
    assert!(g.tag_members[tier2.0 as usize].contains(copper_pick.0 as usize));
    assert!(g.tag_members[tier2.0 as usize].contains(stone_pick.0 as usize));
    assert!(!g.tag_members[tier2.0 as usize].contains(gold_pick.0 as usize));

    let src_obs = g.mining_source(obsidian, 10, 10, 10, Some(16));
    assert_eq!(
        src_obs.required_catalyst,
        Some(hyper::QtyRef::Tag(g.tag("hyper:pickaxe_tier_4").unwrap())),
        "obsidian source must enforce diamond+ pickaxe catalyst"
    );
}

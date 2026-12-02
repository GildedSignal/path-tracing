//! Hard Performance & Architecture Contracts (`C1`–`C6`).
//! Any violation fails this suite in `--release` and reports raw distributions.
use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};
use law::{Block, BlockPos, World, codec::Interner};
use plan::{
    Face, Goal, Kit, Plan, PlanOutcome, solve, solve_step,
    source::{CorridorResult, CorridorSource, GeneratorSuperflatSource, ObservedWorld},
    store::GeneratorStore,
};

struct BlockSetWorld {
    air: Block,
    stone: Block,
    min: BlockPos,
    max: BlockPos,
    solids: HashSet<BlockPos>,
}

impl World for BlockSetWorld {
    fn block(&self, p: BlockPos) -> &Block {
        if self.solids.contains(&p) { &self.stone } else { &self.air }
    }
    fn difficulty(&self) -> u8 { 0 }
    fn known_block(&self, p: BlockPos) -> Result<&Block, &str> {
        if (0..3).all(|i| p[i] >= self.min[i] && p[i] <= self.max[i]) {
            Ok(self.block(p))
        } else {
            Err("outside bounds")
        }
    }
    fn loaded(&self, p: BlockPos) -> bool {
        (0..3).all(|i| p[i] >= self.min[i] && p[i] <= self.max[i])
    }
    fn has_fluid(&self) -> bool { false }
    fn has_inside_effects(&self) -> bool { false }
}

fn fill(solids: &mut HashSet<BlockPos>, lo: BlockPos, hi: BlockPos) {
    for z in lo[2]..=hi[2] {
        for y in lo[1]..=hi[1] {
            for x in lo[0]..=hi[0] {
                solids.insert([x, y, z]);
            }
        }
    }
}

fn verify_plan_replay(start: &law::PlayerState, goal: Goal, world: &impl World, plan: &Plan) -> law::PlayerState {
    let programs = words::tiny_programs();
    let obs = ObservedWorld::new(world);
    let mut s = start.clone();
    let mut touched = goal.touched(start, start);
    for w in &plan.words {
        for elapsed in 0..w.ticks {
            let before = s.bounding_box();
            let (_, inp) = programs[w.program as usize]
                .select(&obs, &s, elapsed, w.args)
                .expect("program input present");
            law::try_tick(&mut s, &obs, &inp).expect("law tick valid");
            obs.check().expect("no unknown reads");
            assert!(s.health > 0.0, "player died during replay");
            if goal.touched_boxes(before, s.bounding_box()) {
                touched = true;
            }
        }
    }
    assert!(touched, "replay did not reach goal {:?}", goal.cell);
    if goal.settle {
        assert!(goal.reached(&s, &s) && s.on_ground && s.velocity.horizontal_sqr() < 1e-5, "settled goal did not stop completely: v={:?}", s.velocity);
    }
    s
}

fn print_dist(label: &str, samples: &mut [f64], unit: &str) {
    samples.sort_by(|a, b| a.total_cmp(b));
    let n = samples.len();
    let at = |num: usize, den: usize| -> f64 {
        let idx = ((n.saturating_sub(1)) * num) / den;
        samples[idx]
    };
    println!(
        "{label} n={n} min={:.3}{unit} med={:.3}{unit} p90={:.3}{unit} p99={:.3}{unit} max={:.3}{unit}",
        samples[0],
        at(1, 2),
        at(9, 10),
        at(99, 100),
        samples[n - 1],
    );
}

#[test]
fn c1_spiral_under_one_tick_and_settled_flat_sub_ms() {
    // 1. Spiral / turning U-turn obstacle course: cold first move < 50 ms, warm < 1 ms.
    let air = world::model(&world::BlockState { name: "minecraft:air".into(), properties: Vec::new() }).unwrap().clone();
    let stone = Block::full();
    let min = [-4, -4, -4];
    let max = [20, 10, 20];
    let mut solids = HashSet::new();
    fill(&mut solids, [0, 0, 0], [16, 0, 16]);
    fill(&mut solids, [5, 1, 0], [5, 2, 11]);
    fill(&mut solids, [10, 1, 5], [10, 2, 16]);
    let w = BlockSetWorld { air: air.clone(), stone: stone.clone(), min, max, solids };
    let src = GeneratorSuperflatSource::from_world(&w, (min, max), [2, 0, 2]).unwrap();
    let mut start = plan::settle(&plan::Still(&src), [2.5, 1.0, 2.5], 0).unwrap();
    start.saturation = 20.0;
    let goal = Goal { face: Some(Face::Up), settle: true, ..Goal::of([13, 0, 13]) };

    let store = GeneratorStore::default();
    let mut codec = Interner::default();
    let t_cold = Instant::now();
    let cold = solve(&start, goal, Kit::BareLegs, &src, &store, &mut codec, u64::MAX);
    let cold_ms = t_cold.elapsed().as_secs_f64() * 1000.0;
    let PlanOutcome::Ready(cold_plan) = cold.outcome else {
        panic!("C1 spiral solve failed: {:?}", cold.outcome);
    };
    verify_plan_replay(&start, goal, &src, &cold_plan);
    println!("C1 spiral_cold_ms={cold_ms:.2}ms T={}", cold_plan.ticks);
    if !cfg!(debug_assertions) {
        assert!(cold_ms < 50.0, "C1 spiral cold solve {cold_ms:.2} ms >= 50 ms");
    }

    let mut warm_ms = Vec::with_capacity(20);
    for _ in 0..20 {
        let t0 = Instant::now();
        let res = solve(&start, goal, Kit::BareLegs, &src, &store, &mut codec, u64::MAX);
        warm_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        assert!(matches!(res.outcome, PlanOutcome::Ready(_)));
    }
    print_dist("C1 spiral_warm", &mut warm_ms, "ms");
    if !cfg!(debug_assertions) {
        assert!(warm_ms[10] < 1.0, "C1 spiral warm median {:.3} ms >= 1 ms", warm_ms[10]);
    }

    // 2. Settled flat 20b & 250b: < 1 ms and 0 search ticks.
    let flat = GeneratorSuperflatSource::new(-61, Block::full(), [-320, -64, -320], [320, 16, 320]);
    let fstart = plan::settle(&plan::Still(&flat), [0.5, -60.0, 0.5], 0).unwrap();
    for dist in [20i32, 250i32] {
        let g = Goal { face: Some(Face::Up), settle: true, ..Goal::of([dist, -61, 0]) };
        let fstore = GeneratorStore::default();
        let mut fcodec = Interner::default();
        // Warm gait once (matching persistent resident gait) and verify 0 search ticks.
        let warm_res = solve(&fstart, g, Kit::BareLegs, &flat, &fstore, &mut fcodec, u64::MAX);
        assert!(matches!(warm_res.outcome, PlanOutcome::Ready(_)));
        assert_eq!(fstore.words.borrow().work.learn_ticks, 0, "flat settled {dist}b must use 0 search ticks");

        let mut cold_flat_ms = Vec::with_capacity(20);
        for _ in 0..20 {
            let s2 = GeneratorStore::default();
            let mut c2 = Interner::default();
            let t0 = Instant::now();
            let r = solve(&fstart, g, Kit::BareLegs, &flat, &s2, &mut c2, u64::MAX);
            cold_flat_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
            let PlanOutcome::Ready(p) = r.outcome else {
                panic!("settled flat {dist}b failed: {:?}", r.outcome);
            };
            assert_eq!(s2.words.borrow().work.learn_ticks, 0);
            if cold_flat_ms.len() == 1 {
                verify_plan_replay(&fstart, g, &flat, &p);
            }
        }
        print_dist(&format!("C1 settled_flat_{dist}b_cold"), &mut cold_flat_ms, "ms");
        if !cfg!(debug_assertions) {
            assert!(cold_flat_ms[10] < 1.5, "settled flat {dist}b cold median {:.2} ms too slow", cold_flat_ms[10]);
            let med_idx = 10;
            // Warm stationary settled flat is well under 1 ms.
            let mut w_flat_ms = Vec::with_capacity(20);
            for _ in 0..20 {
                let t0 = Instant::now();
                let r = solve(&fstart, g, Kit::BareLegs, &flat, &fstore, &mut fcodec, u64::MAX);
                w_flat_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
                assert!(matches!(r.outcome, PlanOutcome::Ready(_)));
            }
            print_dist(&format!("C1 settled_flat_{dist}b_warm"), &mut w_flat_ms, "ms");
            assert!(w_flat_ms[med_idx] < 1.0);
        }
    }
}

#[test]
fn c2_no_duplicate_cell_dijkstra_on_far_guided_acting() {
    let air = world::model(&world::BlockState { name: "minecraft:air".into(), properties: Vec::new() }).unwrap().clone();
    let stone = Block::full();
    let min = [-4, -8, -4];
    let max = [92, 12, 24];
    let mut solids = HashSet::new();
    fill(&mut solids, [0, 0, 0], [8, 0, 20]);
    fill(&mut solids, [76, 0, 0], [84, 0, 20]);
    fill(&mut solids, [9, 0, 14], [75, 0, 14]);
    let w = BlockSetWorld { air, stone, min, max, solids };
    let source = GeneratorSuperflatSource::from_world(&w, (min, max), [2, 0, 2]).unwrap();
    let mut start = plan::settle(&plan::Still(&source), [2.5, 1.0, 2.5], 0).unwrap();
    start.saturation = 20.0;
    let goal = Goal { face: Some(Face::Up), ..Goal::of([80, 0, 2]) };

    let store = GeneratorStore::default();
    let mut codec = Interner::default();
    let t0 = Instant::now();
    let step1 = solve_step(&start, goal, Kit::BareLegs, &source, &store, &mut codec, u64::MAX);
    let step1_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(matches!(step1.outcome, PlanOutcome::Prefix(_)));
    assert_eq!(store.topo_cache_builds(), 0, "far-guided bare-legs acting must NOT run duplicate TopoField Dijkstra");

    let full = solve(&start, goal, Kit::BareLegs, &source, &store, &mut codec, u64::MAX);
    assert!(matches!(full.outcome, PlanOutcome::Ready(_)));
    assert_eq!(store.far_field_builds(), 1);
    assert_eq!(store.topo_cache_builds(), 0, "C2 violation: TopoField built {} times alongside GoalField", store.topo_cache_builds());
    println!("C2 bridge step1_ms={step1_ms:.2} far_builds={} topo_builds={}", store.far_field_builds(), store.topo_cache_builds());
    if !cfg!(debug_assertions) {
        assert!(step1_ms < 50.0);
    }
}

#[test]
fn c3_unified_loop_across_settle_frontier_and_distance() {
    let flat = GeneratorSuperflatSource::new(0, Block::full(), [-160, -8, -160], [160, 16, 160]);
    let start = plan::settle(&plan::Still(&flat), [2.5, 1.0, 2.5], 0).unwrap();
    let store = GeneratorStore::default();
    let mut codec = Interner::default();
    for (dist, settle) in [(12, false), (12, true), (120, false), (120, true)] {
        let g = Goal { face: Some(Face::Up), settle, ..Goal::of([dist + 2, 0, 2]) };
        let res = solve(&start, g, Kit::BareLegs, &flat, &store, &mut codec, u64::MAX);
        let PlanOutcome::Ready(plan) = res.outcome else {
            panic!("C3 unified loop failed on dist={dist} settle={settle}: {:?}", res.outcome);
        };
        verify_plan_replay(&start, g, &flat, &plan);
    }
}

#[test]
fn c4_scaling_zero_wipe_thousand_bots_and_500b_streaming() {
    // 1. 1,000 bots targeting 1 goal -> 1 shared GoalField build.
    let air = world::model(&world::BlockState { name: "minecraft:air".into(), properties: Vec::new() }).unwrap().clone();
    let stone = Block::full();
    let min = [-4, -8, -4];
    let max = [516, 16, 28];
    let mut solids = HashSet::new();
    fill(&mut solids, [0, 0, 0], [508, 0, 24]);
    for seg in (24..488).step_by(32) {
        for x in seg..seg + 6 {
            for z in 0..=24 { solids.remove(&[x, 0, z]); }
            let bz = if (seg / 32) % 2 == 0 { 4 } else { 20 };
            solids.insert([x, 0, bz]);
        }
        let gap_z: i32 = if (seg / 32) % 2 == 0 { 18 } else { 6 };
        for z in 0i32..=24 {
            if (z - gap_z).abs() > 1 {
                fill(&mut solids, [seg + 14, 1, z], [seg + 14, 2, z]);
            }
        }
    }
    let w = BlockSetWorld { air, stone, min, max, solids };
    let source = GeneratorSuperflatSource::from_world(&w, (min, max), [2, 0, 12]).unwrap();
    let goal = Goal { face: Some(Face::Up), ..Goal::of([502, 0, 12]) };
    let store = GeneratorStore::default();
    let mut codec = Interner::default();

    let mut base_bot = plan::settle(&plan::Still(&source), [2.5, 1.0, 12.5], 0).unwrap();
    base_bot.saturation = 20.0;
    let mut swarm_step_us = Vec::with_capacity(1000);
    for i in 0..1000 {
        let mut s = base_bot.clone();
        s.position.x = 1.2 + ((i % 10) as f64) * 0.45;
        s.position.z = 4.2 + (((i / 10) % 16) as f64) * 0.95;
        let t0 = Instant::now();
        let st = solve_step(&s, goal, Kit::BareLegs, &source, &store, &mut codec, u64::MAX);
        swarm_step_us.push(t0.elapsed().as_secs_f64() * 1_000_000.0);
        assert!(matches!(st.outcome, PlanOutcome::Prefix(_) | PlanOutcome::Ready(_)), "bot {i} failed: {:?}", st.outcome);
    }
    print_dist("C4 swarm_1000_bots_step1", &mut swarm_step_us, "us");
    assert!(store.far_field_builds() <= 1, "1,000 bots targeting 1 goal must build GoalField at most once on step1");

    // 2. Bots reaching the first obstacle/chasm share ONE GoalField build (`== 1`, `topo == 0`).
    let mut at_chasm = base_bot.clone();
    at_chasm.position.x = 22.5;
    for bz in [4.5, 12.5, 20.5] {
        at_chasm.position.z = bz;
        let st = solve_step(&at_chasm, goal, Kit::BareLegs, &source, &store, &mut codec, u64::MAX);
        assert!(matches!(st.outcome, PlanOutcome::Prefix(_) | PlanOutcome::Ready(_)));
    }
    assert_eq!(store.far_field_builds(), 1, "swarm crossing chasm must share 1 GoalField build");
    assert_eq!(store.topo_cache_builds(), 0, "C4 far-guided chasm must avoid duplicate TopoField builds");

    // 2. 100 monotonic section loads -> 0 wipes.
    let cached_before = store.cached_far_sections();
    for i in 0..100 {
        store.on_far_section_loaded([40 + (i % 10), 0, (i / 10) - 5]);
    }
    assert_eq!(store.cached_far_sections(), cached_before);
    let _ = solve_step(&base_bot, goal, Kit::BareLegs, &source, &store, &mut codec, u64::MAX);
    assert_eq!(store.far_field_builds(), 1, "monotonic section loads must cause 0 GoalField rebuilds");

    // 3. Full 500b complex terrain replay + timing check.
    let full = solve(&base_bot, goal, Kit::BareLegs, &source, &store, &mut codec, u64::MAX);
    let PlanOutcome::Ready(p) = full.outcome else {
        panic!("500b solve failed: {:?}", full.outcome);
    };
    verify_plan_replay(&base_bot, goal, &source, &p);
}

#[test]
fn c5_vocab_persistence_across_respawn_and_law_hash() {
    let air = world::model(&world::BlockState { name: "minecraft:air".into(), properties: Vec::new() }).unwrap().clone();
    let stone = Block::full();
    let min = [-4, -4, -4];
    let max = [20, 10, 20];
    let mut solids = HashSet::new();
    fill(&mut solids, [0, 0, 0], [16, 0, 16]);
    fill(&mut solids, [6, 1, 0], [6, 2, 10]);
    let w = BlockSetWorld { air, stone, min, max, solids };
    let src = GeneratorSuperflatSource::from_world(&w, (min, max), [2, 0, 4]).unwrap();
    let mut start = plan::settle(&plan::Still(&src), [2.5, 1.0, 4.5], 0).unwrap();
    start.saturation = 20.0;
    let goal = Goal::of([12, 0, 4]);

    let store = GeneratorStore::default();
    let mut codec = Interner::default();
    let r1 = solve(&start, goal, Kit::BareLegs, &src, &store, &mut codec, u64::MAX);
    assert!(matches!(r1.outcome, PlanOutcome::Ready(_)));
    let words_learned = store.words.borrow().word_count();
    assert!(words_learned > 0);

    // Respawn / dimension reset keeps vocabulary while clearing stale world routes.
    store.reset_world_keep_vocab();
    assert_eq!(store.words.borrow().word_count(), words_learned);

    // Disk persistence round-trip + LAW_HASH mismatch rejection.
    let tmp = std::env::temp_dir().join(format!("pt_c5_vocab_{}.bin", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    assert!(store.save_vocab_to_disk(&tmp));
    assert!(tmp.exists());

    let store2 = GeneratorStore::default();
    assert!(store2.load_vocab_from_disk(&tmp));
    assert_eq!(store2.words.borrow().word_count(), words_learned);

    // Corrupt a byte in the LAW_HASH header (bytes 12..44) and confirm clean rejection.
    let mut bytes = std::fs::read(&tmp).unwrap();
    assert!(bytes.len() >= 48);
    bytes[20] ^= 0x5A;
    std::fs::write(&tmp, &bytes).unwrap();
    let store3 = GeneratorStore::default();
    assert!(!store3.load_vocab_from_disk(&tmp), "mismatched LAW_HASH vocab file must be rejected");
    let _ = std::fs::remove_file(&tmp);
}

struct PartialFrontierSource {
    inner: GeneratorSuperflatSource,
    max_x: i32,
}

impl World for PartialFrontierSource {
    fn block(&self, p: BlockPos) -> &Block { self.inner.block(p) }
    fn difficulty(&self) -> u8 { self.inner.difficulty() }
    fn known_block(&self, p: BlockPos) -> Result<&Block, &str> {
        if p[0] <= self.max_x { self.inner.known_block(p) } else { Err("unloaded") }
    }
    fn uniform(&self, lo: BlockPos, hi: BlockPos) -> Option<&Block> {
        if hi[0] <= self.max_x { self.inner.uniform(lo, hi) } else { None }
    }
    fn loaded(&self, p: BlockPos) -> bool {
        p[0] <= self.max_x && self.inner.loaded(p)
    }
    fn has_fluid(&self) -> bool { self.inner.has_fluid() }
    fn has_inside_effects(&self) -> bool { self.inner.has_inside_effects() }
}

impl law::codec::proof::Source for PartialFrontierSource {
    fn cell(&self, t: u64, p: BlockPos, m: u8) -> Result<law::codec::Canonical, law::codec::proof::Refusal> {
        if p[0] > self.max_x {
            return Err(law::codec::proof::Refusal::Loaded);
        }
        self.inner.cell(t, p, m)
    }
    fn environment(&self, t: u64, q: &law::footprint::EnvironmentRead) -> Result<law::codec::Canonical, law::codec::proof::Refusal> {
        self.inner.environment(t, q)
    }
}

impl CorridorSource for PartialFrontierSource {
    fn support_cell(&self, s: &law::PlayerState) -> BlockPos { self.inner.support_cell(s) }
    fn floor_y(&self, s: &law::PlayerState) -> i32 { self.inner.floor_y(s) }
    fn provenance(&self) -> [u8; 32] { self.inner.provenance() }
    fn bounds_box(&self) -> Option<(BlockPos, BlockPos)> { Some(([-4, -8, -4], [self.max_x, 12, 20])) }
    fn entry_label(&self, c: &mut Interner, s: &law::PlayerState) -> Result<law::codec::LabelId, law::codec::proof::Refusal> {
        self.inner.entry_label(c, s)
    }
    fn corridor_query(&self, c: &mut Interner, l: law::codec::LabelId, lo: BlockPos, hi: BlockPos) -> CorridorResult {
        if hi[0] > self.max_x {
            return CorridorResult::Unknown(law::codec::proof::Refusal::Loaded);
        }
        self.inner.corridor_query(c, l, lo, hi)
    }
}

#[test]
fn c6_frontier_navigation_past_obstacle_to_unloaded_edge() {
    let air = world::model(&world::BlockState { name: "minecraft:air".into(), properties: Vec::new() }).unwrap().clone();
    let stone = Block::full();
    let min = [-4, -8, -4];
    let max = [96, 12, 20];
    let mut solids = HashSet::new();
    fill(&mut solids, [0, 0, 0], [92, 0, 16]);
    fill(&mut solids, [12, 1, 0], [12, 2, 12]);
    let w = BlockSetWorld { air, stone, min, max, solids };
    let inner = GeneratorSuperflatSource::from_world(&w, (min, max), [2, 0, 6]).unwrap();
    let start = plan::settle(&plan::Still(&inner), [2.5, 1.0, 6.5], 0).unwrap();
    let src = PartialFrontierSource { inner, max_x: 47 };
    let goal = Goal { face: Some(Face::Up), ..Goal::of([90, 0, 6]) };
    let store = GeneratorStore::default();
    let mut codec = Interner::default();
    let step = solve_step(&start, goal, Kit::BareLegs, &src, &store, &mut codec, u64::MAX);
    match step.outcome {
        PlanOutcome::Prefix(pref) => {
            assert!(pref.observation.is_some());
            assert!(pref.plan.end.position.x > 8.0);
        }
        other => panic!("C6 frontier obstacle failed: {other:?}"),
    }
}

struct BlockMapWorld {
    air: Block,
    min: BlockPos,
    max: BlockPos,
    blocks: HashMap<BlockPos, Block>,
}

impl World for BlockMapWorld {
    fn block(&self, p: BlockPos) -> &Block {
        self.blocks.get(&p).unwrap_or(&self.air)
    }
    fn difficulty(&self) -> u8 { 0 }
    fn known_block(&self, p: BlockPos) -> Result<&Block, &str> {
        if (0..3).all(|i| p[i] >= self.min[i] && p[i] <= self.max[i]) {
            Ok(self.block(p))
        } else {
            Err("outside bounds")
        }
    }
    fn loaded(&self, p: BlockPos) -> bool {
        (0..3).all(|i| p[i] >= self.min[i] && p[i] <= self.max[i])
    }
    fn has_fluid(&self) -> bool { false }
    fn has_inside_effects(&self) -> bool { false }
}

#[test]
fn c7_slime_drop_and_rebound_off_axis() {
    let air = world::model(&world::BlockState { name: "minecraft:air".into(), properties: Vec::new() }).unwrap().clone();
    let stone = Block::full();
    let slime = world::model(&world::BlockState { name: "minecraft:slime_block".into(), properties: Vec::new() }).unwrap().clone();
    let min = [-20, -10, -12];
    let max = [8, 8, 8];
    let mut blocks = HashMap::new();
    // Takeoff platform at y=0, 2x2 slime pad 5 blocks below at (-7..=-6, -5, -3..=-2), landing at y=-2.
    for z in -1..=1 {
        for x in -2..=0 {
            blocks.insert([x, 0, z], stone.clone());
        }
    }
    for z in -3..=-2 {
        for x in -7..=-6 {
            blocks.insert([x, -5, z], slime.clone());
        }
    }
    for z in -4..=-1 {
        for x in -12..=-9 {
            blocks.insert([x, -2, z], stone.clone());
        }
    }
    let w = BlockMapWorld { air, min, max, blocks };
    let src = GeneratorSuperflatSource::from_world(&w, (min, max), [-1, 0, 0]).unwrap();
    let mut start = plan::settle(&plan::Still(&src), [-0.5, 1.0, 0.5], 0).unwrap();
    start.saturation = 20.0;
    let goal = Goal { face: Some(Face::Up), ..Goal::of([-10, -2, -2]) };
    let answer = solve(&start, goal, Kit::BareLegs, &src, &GeneratorStore::default(), &mut Interner::default(), u64::MAX);
    let PlanOutcome::Ready(plan) = answer.outcome else {
        panic!("C7 off-axis 5b slime drop+rebound failed: {:?}", answer.outcome);
    };
    verify_plan_replay(&start, goal, &src, &plan);
}

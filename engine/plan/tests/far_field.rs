//! Stage 1 falsifiers: thin bridge across chasm (KT13), long parkour streaming prefixes,
//! and per-section FarField invalidation.
use std::{collections::HashSet, time::Instant};
use law::{Block, BlockPos, World, codec::Interner};
use plan::{
    Face, Goal, Kit, PlanOutcome,
    solve, solve_step,
    source::{GeneratorSuperflatSource, ObservedWorld},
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
            Err("outside test bounds")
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

fn verify_plan_replay(start: &law::PlayerState, goal: Goal, source: &GeneratorSuperflatSource, p: &plan::Plan) {
    let programs = words::tiny_programs();
    let obs = ObservedWorld::new(source);
    let mut sim = start.clone();
    let mut touch = goal.reached(&sim, &sim).then_some(0u64);
    for w in &p.words {
        let prog = &programs[w.program as usize];
        for elapsed in 0..w.ticks {
            let before = sim.bounding_box();
            let (_, inp) = prog.select(&obs, &sim, elapsed, w.args).expect("program row matches");
            law::try_tick(&mut sim, &obs, &inp).expect("law tick ok");
            obs.check().expect("all read cells covered");
            if goal.touched_boxes(before, sim.bounding_box()) {
                touch.get_or_insert(sim.t - start.t);
            }
        }
        assert_eq!(sim.position, w.end.position, "word end pos mismatch at t={}", sim.t);
        assert_eq!(sim.velocity, w.end.velocity, "word end vel mismatch at t={}", sim.t);
    }
    assert_eq!(touch, Some(p.ticks), "goal touch {:?} != predicted {}", touch, p.ticks);
}

#[test]
fn thin_bridge_across_chasm_kill_test_13() {
    let air = world::model(&world::BlockState { name: "minecraft:air".into(), properties: Vec::new() }).unwrap().clone();
    let stone = Block::full();
    let min = [-4, -12, -4];
    let max = [96, 10, 28];
    let mut solids = HashSet::new();
    // Side A platform [0..=8, 0, 0..=20] and Side B platform [76..=84, 0, 0..=20] over deep chasm.
    fill(&mut solids, [0, 0, 0], [8, 0, 20]);
    fill(&mut solids, [76, 0, 0], [84, 0, 20]);
    // 1-block wide bridge along z = 14 spanning x = 9..=75.
    fill(&mut solids, [9, 0, 14], [75, 0, 14]);
    let w = BlockSetWorld { air, stone, min, max, solids };
    let source = GeneratorSuperflatSource::from_world(&w, (min, max), [2, 0, 2]).unwrap();
    let mut start = plan::settle(&plan::Still(&source), [2.5, 1.0, 2.5], 0).unwrap();
    start.saturation = 20.0;
    let goal = Goal { face: Some(Face::Up), ..Goal::of([80, 0, 2]) };

    let store = GeneratorStore::default();
    let mut codec = Interner::default();
    let step1 = solve_step(&start, goal, Kit::BareLegs, &source, &store, &mut codec, u64::MAX);
    assert!(matches!(step1.outcome, PlanOutcome::Prefix(_)), "expected streaming Prefix first: {:?}", step1.outcome);

    let full = solve(&start, goal, Kit::BareLegs, &source, &store, &mut codec, u64::MAX);
    let PlanOutcome::Ready(p) = full.outcome else {
        panic!("thin_bridge solve failed: {:?} {:?}", full.outcome, full.explanation);
    };
    verify_plan_replay(&start, goal, &source, &p);
}

#[test]
fn long_parkour_streams_prefixes_and_solves_end_to_end() {
    let air = world::model(&world::BlockState { name: "minecraft:air".into(), properties: Vec::new() }).unwrap().clone();
    let stone = Block::full();
    let min = [-4, -8, -4];
    let max = [124, 24, 18];
    let mut solids = HashSet::new();
    fill(&mut solids, [0, 0, 4], [5, 0, 8]);
    // Stepping pillars across a 110+ block parkour with 1-to-2-block air gaps and gentle step-ups.
    let mut x = 7;
    let mut y = 0;
    let mut z = 6;
    while x <= 108 {
        fill(&mut solids, [x, y, z - 1], [x + 2, y, z + 1]);
        x += 4;
        if x % 16 == 7 {
            y = (y + 1).min(6);
        }
        z = if (x / 4) % 2 == 0 { 6 } else { 8 };
    }
    fill(&mut solids, [110, y, 5], [116, y, 9]);
    let w = BlockSetWorld { air, stone, min, max, solids };
    let source = GeneratorSuperflatSource::from_world(&w, (min, max), [2, 0, 6]).unwrap();
    let mut start = plan::settle(&plan::Still(&source), [2.5, 1.0, 6.5], 0).unwrap();
    start.saturation = 20.0;
    let goal = Goal { face: Some(Face::Up), ..Goal::of([113, y, 7]) };

    let store = GeneratorStore::default();
    let mut codec = Interner::default();
    let t0 = Instant::now();
    let step1 = solve_step(&start, goal, Kit::BareLegs, &source, &store, &mut codec, u64::MAX);
    let first_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(matches!(step1.outcome, PlanOutcome::Prefix(_)), "expected Prefix for 115-blk parkour: {:?}", step1.outcome);
    if !cfg!(debug_assertions) {
        assert!(first_ms < 150.0, "Window 1 first-move wait took {first_ms:.1} ms");
    }

    let full = solve(&start, goal, Kit::BareLegs, &source, &store, &mut codec, u64::MAX);
    let PlanOutcome::Ready(p) = full.outcome else {
        panic!("long_parkour solve failed: {:?} {:?}", full.outcome, full.explanation);
    };
    verify_plan_replay(&start, goal, &source, &p);
}

#[test]
fn far_field_local_section_edit_invalidation() {
    let air = world::model(&world::BlockState { name: "minecraft:air".into(), properties: Vec::new() }).unwrap().clone();
    let stone = Block::full();
    let min = [-4, -12, -4];
    let max = [76, 10, 26];
    let mut solids = HashSet::new();
    fill(&mut solids, [0, 0, 0], [8, 0, 20]);
    fill(&mut solids, [58, 0, 0], [66, 0, 20]);
    // Two bridges: z = 4 and z = 16.
    fill(&mut solids, [9, 0, 4], [57, 0, 4]);
    fill(&mut solids, [9, 0, 16], [57, 0, 16]);
    let w1 = BlockSetWorld { air: air.clone(), stone: stone.clone(), min, max, solids: solids.clone() };
    let source1 = GeneratorSuperflatSource::from_world(&w1, (min, max), [2, 0, 4]).unwrap();
    let mut start = plan::settle(&plan::Still(&source1), [2.5, 1.0, 4.5], 0).unwrap();
    start.saturation = 20.0;
    let goal = Goal { face: Some(Face::Up), ..Goal::of([62, 0, 4]) };
    let store = GeneratorStore::default();
    let mut codec = Interner::default();
    let r1 = solve(&start, goal, Kit::BareLegs, &source1, &store, &mut codec, u64::MAX);
    let PlanOutcome::Ready(p1) = r1.outcome else { panic!("initial dual-bridge solve failed: {:?}", r1.outcome); };
    verify_plan_replay(&start, goal, &source1, &p1);

    // Block z = 4 bridge inside section [2, 0, 0] (x=32..34) with a 2-high wall and invalidate only section [2, 0, 0].
    fill(&mut solids, [32, 1, 4], [33, 2, 4]);
    let w2 = BlockSetWorld { air, stone, min, max, solids };
    let source2 = GeneratorSuperflatSource::from_world(&w2, (min, max), [2, 0, 4]).unwrap();
    store.words.borrow_mut().environment_event();
    store.invalidate_far_section([2, 0, 0]);
    let r2 = solve(&start, goal, Kit::BareLegs, &source2, &store, &mut codec, u64::MAX);
    let PlanOutcome::Ready(p2) = r2.outcome else { panic!("reroute after bridge block failed: {:?}", r2.outcome); };
    verify_plan_replay(&start, goal, &source2, &p2);
    assert!(p2.ticks > p1.ticks, "rerouted bridge ({}) should be longer than straight bridge ({})", p2.ticks, p1.ticks);
}

#[test]
fn long_500b_complex_terrain_with_bridges_solves_streaming() {
    let air = world::model(&world::BlockState { name: "minecraft:air".into(), properties: Vec::new() }).unwrap().clone();
    let stone = Block::full();
    let min = [-4, -8, -4];
    let max = [516, 16, 28];
    let mut solids = HashSet::new();
    fill(&mut solids, [0, 0, 0], [508, 0, 24]);
    for seg in (24..488).step_by(32) {
        for x in seg..seg + 6 {
            for z in 0..=24 {
                solids.remove(&[x, 0, z]);
            }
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
    let mut start = plan::settle(&plan::Still(&source), [2.5, 1.0, 12.5], 0).unwrap();
    start.saturation = 20.0;
    let goal = Goal { face: Some(Face::Up), ..Goal::of([502, 0, 12]) };

    let store = GeneratorStore::default();
    let mut codec = Interner::default();
    let t0 = Instant::now();
    let step1 = solve_step(&start, goal, Kit::BareLegs, &source, &store, &mut codec, u64::MAX);
    let first_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(matches!(step1.outcome, PlanOutcome::Prefix(_)), "expected streaming Prefix on 500b course: {:?}", step1.outcome);
    if !cfg!(debug_assertions) {
        assert!(first_ms < 50.0, "500b cold first move took {first_ms:.2} ms (exceeded 50 ms tick ceiling)");
    }

    let full = solve(&start, goal, Kit::BareLegs, &source, &store, &mut codec, u64::MAX);
    let PlanOutcome::Ready(p) = full.outcome else {
        panic!("500b solve failed: {:?} {:?}", full.outcome, full.explanation);
    };
    verify_plan_replay(&start, goal, &source, &p);
    assert_eq!(store.far_field_builds(), 1, "500b single goal should reuse one GoalField build across streaming windows");
}

struct FrontierWrapper {
    inner: GeneratorSuperflatSource,
    max_loaded_x: i32,
}

impl World for FrontierWrapper {
    fn block(&self, p: BlockPos) -> &Block { self.inner.block(p) }
    fn difficulty(&self) -> u8 { self.inner.difficulty() }
    fn known_block(&self, p: BlockPos) -> Result<&Block, &str> {
        if p[0] <= self.max_loaded_x {
            self.inner.known_block(p)
        } else {
            Err("unloaded chunk past frontier")
        }
    }
    fn uniform(&self, lo: BlockPos, hi: BlockPos) -> Option<&Block> {
        if hi[0] <= self.max_loaded_x {
            self.inner.uniform(lo, hi)
        } else {
            None
        }
    }
    fn loaded(&self, p: BlockPos) -> bool {
        p[0] <= self.max_loaded_x && self.inner.loaded(p)
    }
    fn has_fluid(&self) -> bool { self.inner.has_fluid() }
    fn has_inside_effects(&self) -> bool { self.inner.has_inside_effects() }
}

impl law::codec::proof::Source for FrontierWrapper {
    fn cell(&self, t: u64, p: BlockPos, m: u8) -> Result<law::codec::Canonical, law::codec::proof::Refusal> {
        if p[0] > self.max_loaded_x {
            return Err(law::codec::proof::Refusal::Loaded);
        }
        self.inner.cell(t, p, m)
    }
    fn environment(&self, t: u64, q: &law::footprint::EnvironmentRead) -> Result<law::codec::Canonical, law::codec::proof::Refusal> {
        self.inner.environment(t, q)
    }
}

impl plan::source::CorridorSource for FrontierWrapper {
    fn support_cell(&self, s: &law::PlayerState) -> BlockPos { self.inner.support_cell(s) }
    fn floor_y(&self, s: &law::PlayerState) -> i32 { self.inner.floor_y(s) }
    fn provenance(&self) -> [u8; 32] { self.inner.provenance() }
    fn bounds_box(&self) -> Option<(BlockPos, BlockPos)> { Some(([-4, -8, -4], [self.max_loaded_x, 12, 24])) }
    fn entry_label(&self, codec: &mut Interner, s: &law::PlayerState) -> Result<law::codec::LabelId, law::codec::proof::Refusal> {
        self.inner.entry_label(codec, s)
    }
    fn corridor_query(&self, codec: &mut Interner, label: law::codec::LabelId, min: BlockPos, max: BlockPos) -> plan::source::CorridorResult {
        if max[0] > self.max_loaded_x {
            return plan::source::CorridorResult::Unknown(law::codec::proof::Refusal::Loaded);
        }
        self.inner.corridor_query(codec, label, min, max)
    }
}

#[test]
fn unloaded_frontier_navigates_around_obstacle() {
    let air = world::model(&world::BlockState { name: "minecraft:air".into(), properties: Vec::new() }).unwrap().clone();
    let stone = Block::full();
    let min = [-4, -8, -4];
    let max = [96, 12, 24];
    let mut solids = HashSet::new();
    fill(&mut solids, [0, 0, 0], [92, 0, 20]);
    // 2-high barrier directly between start (z=10) and destination, forcing a detour around z=18 before frontier x=47.
    fill(&mut solids, [14, 1, 0], [14, 2, 16]);
    let w = BlockSetWorld { air, stone, min, max, solids };
    let inner = GeneratorSuperflatSource::from_world(&w, (min, max), [2, 0, 10]).unwrap();
    let start = plan::settle(&plan::Still(&inner), [2.5, 1.0, 10.5], 0).unwrap();
    let wrapped = FrontierWrapper { inner, max_loaded_x: 47 };
    let far_goal = Goal { face: Some(Face::Up), ..Goal::of([90, 0, 10]) };
    let store = GeneratorStore::default();
    let mut codec = Interner::default();
    let step = solve_step(&start, far_goal, Kit::BareLegs, &wrapped, &store, &mut codec, u64::MAX);
    match step.outcome {
        PlanOutcome::Prefix(pref) => {
            assert!(pref.observation.is_some(), "frontier Prefix must carry observation frontier cell");
            let end_pos = pref.plan.end.position;
            assert!(end_pos.x > 10.0, "bot must actually advance toward frontier past x=10, got x={}", end_pos.x);
        }
        other => panic!("expected frontier Prefix around obstacle instead of stalling: {other:?}"),
    }
}

#[test]
fn monotonic_chunk_loads_never_wipe_far_cache() {
    let air = world::model(&world::BlockState { name: "minecraft:air".into(), properties: Vec::new() }).unwrap().clone();
    let stone = Block::full();
    let min = [-8, -8, -8];
    let max = [192, 16, 20];
    let mut solids = HashSet::new();
    fill(&mut solids, [0, 0, -4], [184, 0, 12]);
    // Barrier within the first 16b corridor prefix so `solve_step` constructs `GoalField` once (`far_builds == 1`).
    fill(&mut solids, [12, 1, -2], [12, 2, 10]);
    let w = BlockSetWorld { air, stone, min, max, solids };
    let world_src = GeneratorSuperflatSource::from_world(&w, (min, max), [2, 0, 2]).unwrap();
    let start = plan::settle(&plan::Still(&world_src), [2.5, 1.0, 2.5], 0).unwrap();
    let goal = Goal { face: Some(Face::Up), ..Goal::of([180, 0, 2]) };
    let store = GeneratorStore::default();
    let mut codec = Interner::default();
    let step1 = solve_step(&start, goal, Kit::BareLegs, &world_src, &store, &mut codec, u64::MAX);
    assert!(matches!(step1.outcome, PlanOutcome::Prefix(_)));
    let builds_before = store.far_field_builds();
    assert_eq!(builds_before, 1);
    let secs_before = store.cached_far_sections();
    assert!(secs_before > 0);

    for i in 0..100 {
        store.on_far_section_loaded([20 + (i % 10), 0, (i / 10) - 5]);
    }
    assert_eq!(store.cached_far_sections(), secs_before, "monotonic chunk loads must not wipe cached sections");
    let step2 = solve_step(&start, goal, Kit::BareLegs, &world_src, &store, &mut codec, u64::MAX);
    assert!(matches!(step2.outcome, PlanOutcome::Prefix(_)));
    assert_eq!(store.far_field_builds(), builds_before, "re-query after monotonic chunk loads must not wipe/rebuild loaded GoalField");
}

#[test]
fn far_field_four_block_and_step_up_parkour() {
    let air = world::model(&world::BlockState { name: "minecraft:air".into(), properties: Vec::new() }).unwrap().clone();
    let stone = Block::full();
    let min = [-4, -8, -6];
    let max = [56, 16, 8];
    let mut solids = HashSet::new();
    // 2x2 islands separated by 4-block flat jumps (dx=5) and 3-block +1 step-up jumps (dx=4, dy=+1).
    fill(&mut solids, [0, 0, 0], [3, 0, 2]);
    fill(&mut solids, [8, 0, 0], [9, 0, 2]);     // 4-block air gap (3 -> 8, delta=5)
    fill(&mut solids, [13, 1, 0], [14, 1, 2]);   // 3-block air gap +1 up (9 -> 13, delta=4, dy=+1)
    fill(&mut solids, [19, 1, 0], [20, 1, 2]);   // 4-block air gap (14 -> 19, delta=5)
    fill(&mut solids, [24, 2, 0], [25, 2, 2]);   // 3-block air gap +1 up (20 -> 24, delta=4, dy=+1)
    fill(&mut solids, [30, 2, 0], [31, 2, 2]);   // 4-block air gap
    fill(&mut solids, [36, 2, 0], [42, 2, 2]);   // landing runway
    let w = BlockSetWorld { air, stone, min, max, solids };
    let source = GeneratorSuperflatSource::from_world(&w, (min, max), [2, 0, 1]).unwrap();
    let mut start = plan::settle(&plan::Still(&source), [1.5, 1.0, 1.5], 0).unwrap();
    start.saturation = 20.0;
    let goal = Goal { face: Some(Face::Up), ..Goal::of([40, 2, 1]) };
    let store = GeneratorStore::default();
    let mut codec = Interner::default();
    let step = solve_step(&start, goal, Kit::BareLegs, &source, &store, &mut codec, u64::MAX);
    assert!(
        matches!(step.outcome, PlanOutcome::Prefix(_) | PlanOutcome::Ready(_)),
        "4-block flat & 3-block +1 far parkour must find GoalField horizon without falling back: {:?}",
        step.outcome
    );
    assert_eq!(store.far_field_builds(), 1);
    assert_eq!(store.topo_cache_builds(), 0);
}

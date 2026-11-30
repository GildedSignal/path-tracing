//! Water and a stuck medium are modes: a body in one settles onto a gait and reads a zone,
//! (word, phase, count), with its own tick count — judged by the law, never by the plan.
//! Stone is pinned bit for bit to the plan it gave before a mode existed.
use law::{Input, PlayerState, World};
use plan::{Goal, PlanOutcome, Stage};
use world::{BlockState, model};

const FLOOR: i32 = 64;

fn block(raw: &str) -> law::Block {
    let (name, tail) = raw.split_once('[').unwrap_or((raw, ""));
    let mut properties = tail.trim_end_matches(']').split(',').filter(|p| !p.is_empty())
        .map(|p| { let (k, v) = p.split_once('=').unwrap(); (k.into(), v.into()) }).collect::<Vec<_>>();
    properties.sort();
    model(&BlockState { name: format!("minecraft:{}", name.trim_start_matches("minecraft:")), properties }).unwrap().clone()
}

/// The state the law's own blocks carry for a one-block world.
fn b_state(b: &law::Block) -> (String, Vec<(String, String)>) {
    let prop = |k: &str, v: &str| vec![(k.to_string(), v.to_string())];
    if b.fluid.kind == law::FluidKind::Water { return ("minecraft:water".into(), prop("level", "0")); }
    if b.inside == law::Inside::PowderSnow { return ("minecraft:powder_snow".into(), Vec::new()); }
    if b.stuck_multiplier.is_some() { return ("minecraft:soul_sand".into(), Vec::new()); }
    if b.shape.is_empty() { return ("minecraft:air".into(), Vec::new()); }
    ("minecraft:stone".into(), Vec::new())
}

fn snapshot(w: &law::BoxWorld, lo: law::BlockPos, hi: law::BlockPos) -> world::WorldSnapshot {
    world::WorldSnapshot::from_fn(lo, hi, |p| {
        let (name, properties) = b_state(&w.block(p));
        world::state_id(&BlockState { name, properties }).unwrap_or_else(|e| panic!("{e} at {p:?}"))
    })
}

/// A pool `depth` deep over stone, its surface at the ground's top.
fn pool(depth: i32) -> law::BoxWorld {
    let mut w = law::BoxWorld::default();
    w.difficulty = 0;
    w.fill([-40, FLOOR - 8, -40], [40, FLOOR - 1, 40], block("stone"));
    w.fill([-40, FLOOR, -40], [40, FLOOR + depth, 40], block("water[level=0]"));
    w
}

/// The law's own tick count for a sentence, with the goal touched as the plan claims: the count
/// the zone must equal.
fn law_ticks(world: &impl World, start: &PlayerState, words: &[(u16, u32, f32)], goal: Goal) -> Option<u32> {
    let mut s = start.clone();
    let mut ticks = 0u32;
    for &(program, n, yaw) in words {
        let input = Input {
            forward: true,
            sprint: program != plan::store::WALK,
            jump: program == plan::store::SPRINT_JUMP,
            yaw,
            ..Default::default()
        };
        for _ in 0..n {
            let prev = s.bounding_box();
            law::try_tick(&mut s, world, &input).ok()?;
            ticks += 1;
            if goal.touched_boxes(prev, s.bounding_box()) { return Some(ticks); }
        }
    }
    None
}

fn words_of(p: &plan::Plan) -> Vec<(u16, u32, f32)> {
    p.words.iter().map(|w| (w.program, w.ticks, w.args.refined_yaw.unwrap_or(0.0))).collect()
}

fn solve_pool(depth: i32, away: i32) -> (law::BoxWorld, world::WorldSnapshot, PlayerState, Goal, plan::solve::SolveResult) {
    let w = pool(depth);
    let (lo, hi) = ([-4, FLOOR - 2, -4], [away * 2 + 16, FLOOR + depth, 6]);
    let snap = snapshot(&w, lo, hi);
    let src = plan::source::GeneratorSuperflatSource::snapshot(&snap, [0, FLOOR - 1, 0]).expect("flat source");
    let mut s = PlayerState { position: law::Vec3::new(1.5, f64::from(FLOOR + 1), 0.5), ..PlayerState::default() };
    let stroke = Input { forward: true, sprint: true, yaw: -90.0, ..Default::default() };
    for _ in 0..60 { law::try_tick(&mut s, &snap, &stroke).unwrap(); }
    let goal = Goal::of([(s.position.x + f64::from(away)).floor() as i32, s.position.y.floor() as i32, 0]);
    let store = plan::store::GeneratorStore::default();
    let mut codec = law::codec::Interner::default();
    let r = plan::solve(&s, goal, plan::Kit::BareLegs, &src, &store, &mut codec, u64::MAX);
    (w, snap, s, goal, r)
}

#[test]
fn a_straight_swim_is_a_zone_with_the_laws_own_tick_count() {
    let (_w, snap, s, goal, r) = solve_pool(4, 8);
    let PlanOutcome::Ready(p) = &r.outcome else { panic!("a swim is a zone: {:?} {:?}", r.outcome, r.explanation) };
    assert!(!r.stages.iter().any(|st| matches!(st, Stage::Defect { .. })), "the stroke is a zone, never a defect: {:?}", r.stages);
    assert_eq!(p.words.len(), 1, "one word with a count");
    assert!(p.words[0].args.count >= 1);
    let words = words_of(p);
    let by_law = law_ticks(&snap, &s, &words, goal).expect("the law reaches the goal holding the plan's keys");
    assert_eq!(u32::try_from(p.ticks).unwrap(), by_law, "the zone's T is the law's, not the model's");
    println!("swim: T={} by_law={by_law} word={:?} stages={:?}", p.ticks, words, r.stages);
}

#[test]
fn a_powder_snow_sink_is_a_zone_with_the_laws_own_tick_count() {
    let mut w = law::BoxWorld::default();
    w.difficulty = 0;
    w.fill([-40, FLOOR - 6, -40], [40, FLOOR, 40], block("stone"));
    for x in 0..24 { for z in -12..=12 { w.set([x, FLOOR + 1, z], block("powder_snow")); } }
    let (lo, hi) = ([-4, FLOOR - 2, -4], [40, FLOOR + 4, 6]);
    let snap = snapshot(&w, lo, hi);
    let src = plan::source::GeneratorSuperflatSource::snapshot(&snap, [-2, FLOOR, 0]).expect("flat source");
    // Settled inside the snow: the body's feet are in the powder-snow cell.
    let s = plan::settle(&plan::Still(&snap), [1.5, f64::from(FLOOR + 1), 0.5], 0).expect("a start in the snow");
    assert!(s.position.y < f64::from(FLOOR + 2), "the body sinks into the snow: {}", s.position.y);
    let goal = Goal::of([14, FLOOR + 1, 0]);
    let store = plan::store::GeneratorStore::default();
    let mut codec = law::codec::Interner::default();
    let r = plan::solve(&s, goal, plan::Kit::BareLegs, &src, &store, &mut codec, u64::MAX);
    let PlanOutcome::Ready(p) = &r.outcome else { panic!("a sink is a zone: {:?} {:?}", r.outcome, r.explanation) };
    assert!(!r.stages.iter().any(|st| matches!(st, Stage::Defect { .. })), "the sink is a zone, never a defect: {:?}", r.stages);
    let words = words_of(p);
    let by_law = law_ticks(&snap, &s, &words, goal).expect("the law reaches the goal holding the plan's keys");
    assert_eq!(u32::try_from(p.ticks).unwrap(), by_law, "the zone's T is the law's, not the model's");
    println!("sink: T={} by_law={by_law} word={:?} stages={:?}", p.ticks, words, r.stages);
}

#[test]
fn a_walk_on_stone_is_the_plan_it_always_was() {
    let mut w = law::BoxWorld::default();
    w.difficulty = 0;
    w.fill([-40, FLOOR - 6, -40], [40, FLOOR, 40], block("stone"));
    let (lo, hi) = ([-4, FLOOR - 2, -4], [42, FLOOR + 6, 6]);
    let snap = snapshot(&w, lo, hi);
    let src = plan::source::GeneratorSuperflatSource::snapshot(&snap, [-2, FLOOR, 0]).expect("flat source");
    let s = plan::settle(&plan::Still(&snap), [-1.5, f64::from(FLOOR + 1), 0.5], 0).expect("start");
    let goal = Goal::of([34, FLOOR + 1, 0]);
    let store = plan::store::GeneratorStore::default();
    let mut codec = law::codec::Interner::default();
    let r = plan::solve(&s, goal, plan::Kit::BareLegs, &src, &store, &mut codec, u64::MAX);
    let PlanOutcome::Ready(p) = &r.outcome else { panic!("stone: {:?} {:?}", r.outcome, r.explanation) };
    // Measured on 18a415d9, before a mode existed: one sprint-jump word, T=105.
    assert_eq!(p.ticks, 105, "the stone plan's T is the one it always was");
    let words = words_of(p);
    assert_eq!(words.len(), 1, "one word");
    assert_eq!((words[0].0, words[0].1), (plan::store::SPRINT_JUMP, 105), "one sprint-jump word, 105 ticks");
    println!("stone: T={} words={:?}", p.ticks, words_of(p));
}

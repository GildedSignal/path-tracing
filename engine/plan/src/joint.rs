//! Forward witnesses for joining contact events.
//!
//! The approach supplies a family of exact grounded states. The outgoing word
//! accepts one of those states if its arc reaches the desired face. A rebound
//! passes its exact contact state to the next arc, including its outgoing speed.
use law::{Input, PlayerState, Vec3, World, codec::LabelId};
use words::{Arguments, program::P_BRAKE};

use crate::{
    Goal, certify, cut,
    events::{Event, EventKind},
    inline::List,
    lattice,
    solve::{WordEvents, WordStep},
    source::{CorridorProof, CorridorSource, ObservedWorld},
    state_view::StateAt,
    store::{GeneratorStore, SPRINT, SPRINT_JUMP, WALK, sprint_allowed},
    word_store::{AimRule, EntryClass, ObservedStep, Route, approach_frame},
};

pub(super) struct Join {
    pub steps: Vec<WordStep>,
    pub observations: Vec<ObservedStep>,
    pub ticks: u64,
}

impl Join {
    fn new() -> Self {
        Self {
            steps: Vec::new(),
            observations: Vec::new(),
            ticks: 0,
        }
    }

    fn push(
        &mut self,
        before: &PlayerState,
        after: &PlayerState,
        goal: Goal,
        yaw: u16,
        program: u16,
        proof: &CorridorProof,
    ) {
        let ticks = u32::try_from(after.t - before.t).expect("joint spans a single contact");
        if ticks == 0 {
            return;
        }
        let (rot, forward, _) = approach_frame(before, goal);
        let delta = after.position.minus(before.position);
        let bearing = goal.center().minus(before.position);
        self.ticks += u64::from(ticks);
        self.steps.push(WordStep {
            program,
            args: Arguments {
                refined_yaw: Some(lattice::yaw(yaw)),
                ..Arguments::default()
            },
            ticks,
            expected_end_t: after.t,
            events: WordEvents::default(),
            certificate: proof.clone(),
            end: StateAt::point(after.clone()),
            edit: None,
        });
        self.observations.push(ObservedStep {
            program,
            aim: AimRule::from_yaw(yaw, lattice::bracket(bearing.x, bearing.z)[0], rot),
            ticks,
            entry: EntryClass::of(before),
            exit: EntryClass::of(after),
            // The consumer binds these observations to the terrain of the joint.
            defect_fine: 0,
            defect_coarse: 0,
            delta_along: (delta.x * f64::from(forward[0]) + delta.z * f64::from(forward[1])) as f32,
            delta_y: delta.y.round().clamp(-127.0, 127.0) as i8,
        });
    }

    fn append(&mut self, tail: Self) {
        self.steps.extend(tail.steps);
        self.observations.extend(tail.observations);
        self.ticks += tail.ticks;
    }
}

fn tick<W: World>(
    world: &ObservedWorld<'_, W>,
    state: &mut PlayerState,
    input: &Input,
    work: &mut u64,
) -> bool {
    if crate::supersede::superseded() {
        return false;
    }
    world.reset_missing();
    *work += 1;
    law::try_tick(state, world, input).is_ok() && world.check().is_ok() && state.health > 0.0
}

// A free arc ends at its first floor contact, water entry, or the goal. The
// final state belongs to the law, so a floor contact can produce positive
// vertical speed. Unsupported or unobserved paths produce no witness.
fn arc<W: World>(
    world: &ObservedWorld<'_, W>,
    from: &PlayerState,
    goal: Goal,
    input: Input,
    time_to_beat: u64,
    require_ground: bool,
    work: &mut u64,
) -> Option<(PlayerState, bool)> {
    let mut state = from.clone();
    let floor = f64::from(world.min_y());
    while state.t - from.t + 1 < time_to_beat {
        let before = state.bounding_box();
        if !tick(world, &mut state, &input, work) || state.in_lava || state.position.y < floor {
            return None;
        }
        let grounded = !require_ground || state.on_ground || state.in_water || state.on_climbable;
        let reached = grounded && goal.reached_in(world, before, &state) && world.check().is_ok();
        if reached || state.on_ground || state.in_water {
            return Some((state, reached));
        }
        // The family is the free arc and its floor contact. Wall/ceiling
        // contacts admit other words and are left open for the solver.
        if state.horizontal_collision || state.vertical_collision {
            return None;
        }
    }
    None
}

fn headings(from: &PlayerState, goal: Goal) -> impl Iterator<Item = u16> {
    let mut aims = Vec::new();
    let zone = goal.zone();
    let radius = from.bounding_box().max.x - from.position.x;
    let mut add = |p: Vec3| {
        let d = p.minus(from.position);
        for yaw in lattice::bracket(d.x, d.z) {
            if !aims.contains(&yaw) {
                aims.push(yaw);
            }
        }
    };
    add(goal.center());
    for x in [zone.min.x - radius, zone.max.x + radius] {
        for z in [zone.min.z - radius, zone.max.z + radius] {
            add(Vec3::new(x, 0.0, z));
        }
    }
    aims.into_iter()
}

// The face touched by an arc and the state at which the body can stand there
// are distinct requests. A brake is another word with its own end state.
fn brake<W: World>(
    world: &ObservedWorld<'_, W>,
    from: &PlayerState,
    goal: Option<Goal>,
    yaw: u16,
    time_to_beat: u64,
    work: &mut u64,
) -> Option<(PlayerState, Goal)> {
    if goal.is_some_and(|target| !target.settle) || !from.on_ground || from.velocity.y > 0.0 || from.in_water {
        return None;
    }
    let mut state = from.clone();
    let input = Input {
        yaw: lattice::yaw(yaw),
        sneak: true,
        ..Input::default()
    };
    while state.t - from.t + 1 < time_to_beat {
        let before = state.bounding_box();
        if !tick(world, &mut state, &input, work)
            || !state.on_ground
            || state.in_water
            || state.in_lava
        {
            break;
        }
        if Goal::settled(&state) {
            let target = goal.or_else(|| state.main_supporting_block.map(|support|
                Goal { face: Some(crate::Face::Up), settle: true, ..Goal::of(support) }
            ));
            if let Some(target) = target.filter(|target| target.reached_in(world, before, &state) && world.check().is_ok()) {
                return Some((state, target));
            }
            break;
        }
    }
    None
}

/// Settle cleanly at the end of a `Cut::Clear` corridor (`to.settle == true`) without falling back
/// to Phase B or re-certifying the long uniform prefix: trims 0..=2 cycles back from `to` (`O(1)`),
/// sprints/walks to brake distance, appends `P_BRAKE`, and certifies ONLY the short tail (~10-40 ticks).
pub(super) fn settle_clear_corridor<S: CorridorSource>(
    source: &S,
    _codec: &mut law::codec::Interner,
    label: LabelId,
    from: &PlayerState,
    to: Goal,
    clear_words: &[WordStep],
    kit_key: u64,
    restore_required: bool,
    store: &GeneratorStore,
) -> Result<(Route, List<WordStep, 12>), Option<List<WordStep, 12>>> {
    if clear_words.is_empty() {
        return Err(None);
    }
    let support = source.support_cell(from);
    let floor = support[1];
    let total_p = cut::total_periods(clear_words);
    // Find how many complete periods precede a trailing held word (if any), and try 0..=2 sprint-jump cycles back.
    let held_tail_p = clear_words.last().filter(|w| w.program != SPRINT_JUMP).and_then(|w| w.events.span.as_ref()).map_or(0, |s| s.ticks);
    let base_p = total_p.saturating_sub(held_tail_p);
    let mut keep_cands: List<u32, 4> = List::new();
    for p in [base_p.saturating_sub(1), base_p, base_p.saturating_sub(2), 0] {
        if p <= total_p && !keep_cands.contains(&p) {
            keep_cands.push(p);
        }
    }
    let programs = words::tiny_programs();
    let obs = ObservedWorld::new(source);
    let mut best_fallback_prefix: Option<List<WordStep, 12>> = None;

    for keep in keep_cands {
        let (mut prefix, anchor) = cut::trim_words(clear_words, from, floor, keep);
        let gap = to.gap(&anchor);
        if gap > 14.0 {
            continue;
        }
        if best_fallback_prefix.is_none() && !prefix.is_empty() && gap >= 2.0 {
            best_fallback_prefix = Some(prefix.clone());
        }
        let d = to.center().minus(anchor.position);
        let yaw = lattice::bracket(d.x, d.z)[0];
        let mut ticks = 0u64;
        let proof = CorridorProof { label, min: [support[0], floor, support[2]], max: [support[0], floor, support[2]], version: source.provenance() };

        // Candidate 1: direct brake if already very close and on ground.
        let mut tail_cands: List<Vec<WordStep>, 4> = List::new();
        if let Some((stopped, _)) = brake(&obs, &anchor, Some(to), yaw, 28, &mut ticks) {
            let mut j = Join::new();
            j.push(&anchor, &stopped, to, yaw, P_BRAKE, &proof);
            if !j.steps.is_empty() {
                tail_cands.push(j.steps);
            }
        }
        // Candidate 2: sprint / walk short approach + brake as soon as within stopping distance.
        if tail_cands.is_empty() {
            for use_sprint in [sprint_allowed(&anchor), false] {
                let prog_id = if use_sprint { SPRINT } else { WALK };
                let step_inp = Input { yaw: lattice::yaw(yaw), forward: true, sprint: use_sprint, ..Input::default() };
                let mut at = anchor.clone();
                for _ in 0..32 {
                    let g_now = to.gap(&at);
                    if g_now <= 2.6 || at.bounding_box().intersects(to.zone()) {
                        if let Some((stopped, _)) = brake(&obs, &at, Some(to), yaw, 22, &mut ticks) {
                            let mut j = Join::new();
                            j.push(&anchor, &at, to, yaw, prog_id, &proof);
                            j.push(&at, &stopped, to, yaw, P_BRAKE, &proof);
                            if !j.steps.is_empty() {
                                tail_cands.push(j.steps);
                                break;
                            }
                        }
                    }
                    if !run_on_support(&obs, &mut at, anchor.position.y, &step_inp, &mut ticks) {
                        break;
                    }
                    if to.gap(&at) > gap + 2.0 {
                        break;
                    }
                }
                if !tail_cands.is_empty() {
                    break;
                }
            }
        }
        // Sort shortest tail first and verify bit-exact certification + reached_in on ONLY the tail.
        tail_cands.sort_by_key(|t| t.iter().map(|w| w.ticks).sum::<u32>());
        for tail in &tail_cands {
            if prefix.len() + tail.len() > 12 {
                continue;
            }
            let mut cert_ticks = 0u64;
            if let Ok((cert_tail, _)) = certify::certify_route(
                &anchor,
                to,
                label,
                source.provenance(),
                source,
                &programs,
                tail,
                kit_key,
                restore_required,
                &mut cert_ticks,
            ) {
                store.words.borrow_mut().work.law_ticks += ticks + cert_ticks;
                store.words.borrow_mut().work.certify_ticks += cert_ticks;
                for w in cert_tail.words {
                    prefix.push(w);
                }
                if let Some(w) = prefix.first_mut() {
                    w.events.push_mark_unique(Event { tick: from.t, kind: EventKind::FoodGuard { sprint_allowed: sprint_allowed(from) } });
                }
                if let Some(w) = prefix.last_mut() {
                    w.events.push_mark_unique(Event { tick: w.end.t, kind: EventKind::GoalBoundary });
                }
                let full_ticks: u64 = prefix.iter().map(|w| u64::from(w.ticks)).sum();
                let route = Route { ticks: full_ticks, words: prefix.clone(), end: cert_tail.end };
                return Ok((route, prefix));
            }
        }
    }
    Err(best_fallback_prefix)
}

/// Mirrored backward reach (`learning.md` §1): given `goal`'s target cell and `SectionMedium`
/// bitplanes, propose nearby standable takeoff cells behind the goal (walk 1..2b, step-up 1..3b,
/// flat sprint-jump 3..4b) without kinetic reversal.
#[allow(dead_code)]
pub(super) fn mirrored_takeoff_cells(medium: &crate::medium::SectionMedium, goal: Goal) -> List<law::BlockPos, 8> {
    let mut out = List::new();
    let gc = goal.cell;
    for (dx, dz, dy) in [
        (-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0),
        (-3, 0, 0), (3, 0, 0), (0, -3, 0), (0, 3, 0),
        (-4, 0, 0), (4, 0, 0), (0, -4, 0), (0, 4, 0),
        (-2, 0, -1), (2, 0, -1), (0, -2, -1), (0, 2, -1),
    ] {
        if out.len() >= 8 {
            break;
        }
        let c = [gc[0] + dx, gc[1] + 1 + dy, gc[2] + dz];
        if let Some((pass, sup, haz)) = medium.cell_flags(c) {
            if pass && sup && !haz {
                out.push(c);
            }
        }
    }
    out
}

/// Close the last observed passage at a place that can hold with released controls.
pub(super) fn close_frontier<W: World>(world: &W, last: &WordStep, work: &mut u64) -> Option<(Goal, WordStep)> {
    let from = last.end.materialize();
    let yaw = last.events.span.as_ref()?.yaw;
    let observed = ObservedWorld::new(world);
    let (stop, goal) = brake(&observed, &from, None, yaw, u64::MAX, work)?;
    let mut join = Join::new();
    join.push(&from, &stop, goal, yaw, P_BRAKE, &last.certificate);
    Some((goal, join.steps.pop()?))
}

fn gap(goal: Goal, body: &PlayerState) -> (f64, f64) {
    let b = body.bounding_box();
    let z = goal.zone();
    (goal.gap(body), (z.min.y - b.max.y).max(b.min.y - z.max.y).max(0.0))
}

fn run_on_support<W: World>(
    world: &ObservedWorld<'_, W>,
    at: &mut PlayerState,
    top: f64,
    input: &Input,
    work: &mut u64,
) -> bool {
    tick(world, at, input, work)
        && at.on_ground
        && !at.horizontal_collision
        && !at.in_water
        && !at.in_lava
        && at.position.y == top
}

/// The same bearing is an argument of the whole passage. Each contact hands
/// its exact exit to the next word. An arrival that needs another bearing
/// later in the passage is outside this generator's premises.
fn passage<W: World>(
    world: &ObservedWorld<'_, W>,
    from: &PlayerState,
    goal: Goal,
    yaw: u16,
    gait_period: usize,
    proof: &CorridorProof,
    time_to_beat: u64,
    require_ground: bool,
    work_cap: u64,
    work: &mut u64,
) -> Option<Join> {
    let mut at = from.clone();
    let mut joined = Join::new();
    let run = Input {
        yaw: lattice::yaw(yaw),
        forward: true,
        sprint: true,
        ..Input::default()
    };
    loop {
        if *work >= work_cap || crate::supersede::superseded() {
            return None;
        }
        let left = time_to_beat.saturating_sub(at.t - from.t);
        if left <= 1 { return None; }
        if let Some((end, _)) = brake(world, &at, Some(goal), yaw, left, work) {
            joined.push(&at, &end, goal, yaw, P_BRAKE, proof);
            return Some(joined);
        }
        if at.in_water || at.in_lava || at.crouching || !sprint_allowed(&at) {
            return None;
        }
        let distance = gap(goal, &at);
        let is_takeoff = at.on_ground && at.velocity.y <= 0.0;
        let mut entry = at.clone();
        let mut crossing = None;
        for _ in 0..gait_period {
            if *work >= work_cap || crate::supersede::superseded() {
                break;
            }
            let remaining = left.saturating_sub(entry.t - at.t);
            if u64::from(goal.lower_bound(&entry)).max(1) >= remaining { break; }
            if !is_takeoff || entry.no_jump_delay <= 1 {
                let input = Input { jump: is_takeoff, ..run };
                if let Some((next, reached)) = arc(world, &entry, goal, input, remaining, require_ground, work) {
                    if reached || gap(goal, &next) < distance {
                        crossing = Some((next, reached));
                        break;
                    }
                }
            }
            // The next arc did not join. Refine the takeoff at this contact
            // while its support holds. No earlier contact needs a replay.
            if !is_takeoff { break; }
            let before = entry.bounding_box();
            if !run_on_support(world, &mut entry, at.position.y, &run, work) { break; }
            if goal.reached_in(world, before, &entry) && world.check().is_ok() {
                joined.push(&at, &entry, goal, yaw, SPRINT, proof);
                return Some(joined);
            }
        }
        let (next, reached) = crossing?;
        joined.push(&at, &entry, goal, yaw, SPRINT, proof);
        let program = if is_takeoff { SPRINT_JUMP } else { SPRINT };
        joined.push(&entry, &next, goal, yaw, program, proof);
        if reached { return Some(joined); }
        at = next;
    }
}

/// Join the exact approach and first contact to a witnessed passage. A
/// natural launch can open a different bearing. Other contacts extend the
/// held bearing without multiplying the number of proposals.
pub(super) fn jump<W: World>(
    world: &ObservedWorld<'_, W>,
    from: &PlayerState,
    goal: Goal,
    gait_period: usize,
    proof: &CorridorProof,
    require_ground: bool,
    work_cap: u64,
    work: &mut u64,
) -> Option<Join> {
    if !sprint_allowed(from)
        || from.in_water
        || from.in_lava
        || from.crouching
        || from.profile.gravity <= 0.0
    {
        return None;
    }
    let work_limit = work.saturating_add(work_cap);
    let tight_bound = u64::from(goal.lower_bound(from)).saturating_mul(5) / 4 + 8;
    if !from.on_ground || from.velocity.y > 0.0 {
        let mut limit = u64::MAX;
        let mut best: Option<Join> = None;
        for yaw in headings(from, goal) {
            if *work >= work_limit || crate::supersede::superseded() || best.as_ref().is_some_and(|b| b.ticks <= tight_bound) {
                break;
            }
            if let Some(join) = passage(world, from, goal, yaw, gait_period, proof, limit, require_ground, work_limit, work) {
                limit = join.ticks;
                best = Some(join);
            }
        }
        return best;
    }
    let mut best: Option<Join> = None;
    let mut empty_yaw_streak = 0u32;
    for yaw in headings(from, goal) {
        if *work >= work_limit || crate::supersede::superseded() || best.as_ref().is_some_and(|b| b.ticks <= tight_bound) {
            break;
        }
        let run = Input {
            yaw: lattice::yaw(yaw),
            forward: true,
            sprint: true,
            ..Input::default()
        };
        let launch = Input { jump: true, ..run };
        let mut entry = from.clone();
        let mut saw_arc_for_yaw = false;
        for _ in 0..gait_period {
            if *work >= work_limit || crate::supersede::superseded() || best.as_ref().is_some_and(|b| b.ticks <= tight_bound) {
                break;
            }
            let approach_ticks = entry.t - from.t;
            let limit = best
                .as_ref()
                .map_or(u64::MAX, |j| j.ticks)
                .saturating_sub(approach_ticks);
            if limit <= 1 {
                break;
            }
            if entry.no_jump_delay <= 1 {
                if let Some((contact, reached)) = arc(world, &entry, goal, launch, limit, require_ground, work) {
                    saw_arc_for_yaw = true;
                    let mut left = limit.saturating_sub(contact.t - entry.t);
                    let mut tail = reached.then(Join::new);
                    if !reached {
                        let onward = (contact.velocity.y > 0.0)
                            .then(|| headings(&contact, goal))
                            .into_iter().flatten().filter(|aim| *aim != yaw);
                        for next_yaw in std::iter::once(yaw).chain(onward) {
                            if *work >= work_limit || crate::supersede::superseded() {
                                break;
                            }
                            if let Some(join) = passage(world, &contact, goal, next_yaw, gait_period, proof, left, require_ground, work_limit, work) {
                                left = join.ticks;
                                tail = Some(join);
                            }
                        }
                    }
                    if let Some(tail) = tail {
                        let mut joined = Join::new();
                        joined.push(from, &entry, goal, yaw, SPRINT, proof);
                        joined.push(&entry, &contact, goal, yaw, SPRINT_JUMP, proof);
                        joined.append(tail);
                        best = Some(joined);
                    }
                }
            }
            let before = entry.bounding_box();
            if !run_on_support(world, &mut entry, from.position.y, &run, work)
                || goal.reached_in(world, before, &entry)
            {
                break;
            }
        }
        if !saw_arc_for_yaw {
            empty_yaw_streak += 1;
            if empty_yaw_streak >= 3 && best.is_none() {
                break;
            }
        } else {
            empty_yaw_streak = 0;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Face, Kit, PlanOutcome, Stage, source::GeneratorSuperflatSource, store::GeneratorStore,
    };
    use law::{Block, BoxWorld, codec::Interner};

    #[test]
    fn rebound_carries_the_exact_contact_state_into_the_next_arc() {
        let mut world = BoxWorld::default();
        world.minimum_y = -8;
        world.difficulty = 0;
        let stone = Block::full();
        let slime = world::model(&world::BlockState {
            name: "minecraft:slime_block".into(),
            properties: Vec::new(),
        })
        .unwrap();
        for z in -3..=3 {
            for x in -5..=0 {
                world.blocks.insert([x, 0, z], stone.clone());
            }
            for x in 4..=7 {
                world.blocks.insert([x, -3, z], slime.clone());
            }
            for x in 9..=13 {
                world.blocks.insert([x, 0, z], stone.clone());
            }
        }
        let source =
            GeneratorSuperflatSource::from_world(&world, ([-7, -8, -5], [16, 6, 5]), [-2, 0, 0])
                .unwrap();
        let start = crate::settle(&crate::Still(&source), [-1.5, 1.0, 0.5], 0).unwrap();
        for settle in [false, true] {
            let goal = Goal {
                face: Some(Face::Up),
                settle,
                ..Goal::of([9, 0, 0])
            };
            let answer = crate::solve(
                &start,
                goal,
                Kit::BareLegs,
                &source,
                &GeneratorStore::default(),
                &mut Interner::default(),
                u64::MAX,
            );
            let joint = answer.stages.iter().find(|s| {
                matches!(
                    s,
                    Stage::Joint {
                        witness_ticks: Some(_),
                        ..
                    }
                )
            });
            assert!(
                joint.is_some(),
                "{:?}: {:?}",
                answer.stages,
                answer.explanation
            );
            assert!(
                answer
                    .stages
                    .iter()
                    .all(|s| !matches!(s, Stage::Defect { learn_ticks, .. } if *learn_ticks != 0))
            );
            eprintln!("{joint:?}");
            let PlanOutcome::Ready(plan) = answer.outcome else {
                panic!("no certified rebound: {:?}", answer.outcome);
            };
            assert!(
                plan.words
                    .iter()
                    .any(|w| w.end.position.y == -2.0 && w.end.velocity.y > 0.0)
            );

            let programs = words::tiny_programs();
            let observed = ObservedWorld::new(&source);
            let mut state = start.clone();
            let mut first_touch = None;
            for word in &plan.words {
                for elapsed in 0..word.ticks {
                    let before = state.bounding_box();
                    let (_, input) = programs[usize::from(word.program)]
                        .select(&observed, &state, elapsed, word.args)
                        .unwrap();
                    law::try_tick(&mut state, &observed, &input).unwrap();
                    observed.check().unwrap();
                    if goal.reached_in(&observed, before, &state) {
                        first_touch.get_or_insert(state.t - start.t);
                    }
                }
                assert_eq!(state.bits(), word.end.bits());
            }
            assert_eq!(first_touch, Some(plan.ticks));
            if settle {
                assert_eq!(plan.words.last().unwrap().program, P_BRAKE);
            }
        }
    }
}

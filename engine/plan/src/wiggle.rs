//! The Wiggle (`learning.md` §0 & §2): free-compute local joint slide & yaw/takeoff
//! optimization on uncommitted joints while the body is already moving.
//! Never blocks tick 0; verifies every candidate strictly through `law::try_tick`.
use std::time::Instant;
use law::{PlayerState, World, codec::LabelId};
use crate::{
    Goal, lattice,
    solve::WordStep,
    source::{CorridorProof, ObservedWorld},
    state_view::StateAt,
    store::SPRINT_JUMP,
};

/// Perturb yaw offsets around the existing heading at multi-word switch boundaries inside a tight
/// wall-clock budget, accepting ONLY strictly shorter (`new_ticks < old_ticks`) exact law chains
/// that satisfy `goal.reached_in` and preserve the remaining end state cleanly.
pub(crate) fn wiggle_suffix<W: World>(
    world: &W,
    from: &PlayerState,
    goal: Goal,
    steps: &[WordStep],
    label: LabelId,
    provenance: [u8; 32],
    budget_ms: u64,
) -> Option<(Vec<WordStep>, u64)> {
    if steps.len() < 2 || steps.iter().any(|s| s.edit.is_some()) {
        return None;
    }
    let orig_ticks: u64 = steps.iter().map(|s| u64::from(s.ticks)).sum();
    if orig_ticks <= 6 {
        return None;
    }
    let start_clock = Instant::now();
    let programs = words::tiny_programs();
    let obs = ObservedWorld::new(world);

    // Focus on the first non-trivial takeoff/turn word and test small yaw nudges (+/-256..+/-1024).
    let mut best_steps: Option<Vec<WordStep>> = None;
    let mut best_ticks = orig_ticks;

    let mut cur_state = from.clone();
    for (wi, w) in steps.iter().enumerate() {
        if start_clock.elapsed().as_millis() as u64 >= budget_ms {
            break;
        }
        if wi + 1 < steps.len() && w.program == SPRINT_JUMP && w.ticks >= 6 {
            let base_yaw = w.args.refined_yaw.map_or_else(
                || lattice::yaw(lattice::bracket(goal.center().x - cur_state.position.x, goal.center().z - cur_state.position.z)[0]),
                |y| y,
            );
            let yaw_idx = lattice::bracket(
                -f64::from(base_yaw.to_radians().sin()),
                f64::from(base_yaw.to_radians().cos()),
            )[0];
            for delta in [-1024i16, 1024i16, -512i16, 512i16, -256i16, 256i16] {
                if start_clock.elapsed().as_millis() as u64 >= budget_ms {
                    break;
                }
                let mut sim = cur_state.clone();
                let mut args = w.args;
                let tweaked_yaw = lattice::yaw(yaw_idx.wrapping_add(delta as u16));
                args.refined_yaw = Some(tweaked_yaw);
                let prog = &programs[w.program as usize];
                let mut ran_t = 0u32;
                let mut reached_here = false;
                let mut ok = true;
                for t in 0..w.ticks {
                    let prev_box = sim.bounding_box();
                    let Some((_, inp)) = prog.select(&obs, &sim, t, args) else { ok = false; break; };
                    obs.reset_missing();
                    if law::try_tick(&mut sim, &obs, &inp).is_err() || obs.check().is_err() || sim.health <= 0.0 {
                        ok = false;
                        break;
                    }
                    ran_t += 1;
                    if goal.reached_in(&obs, prev_box, &sim) && obs.check().is_ok() {
                        reached_here = true;
                        break;
                    }
                }
                if !ok {
                    continue;
                }
                if reached_here {
                    let cand_ticks = (cur_state.t - from.t) + u64::from(ran_t);
                    if cand_ticks < best_ticks {
                        let mut cand = steps[..wi].to_vec();
                        let mut nw = w.clone();
                        nw.args = args;
                        nw.ticks = ran_t;
                        nw.expected_end_t = sim.t;
                        nw.end = StateAt::point(sim.clone());
                        nw.events.span = None;
                        nw.certificate = CorridorProof { label, min: nw.certificate.min, max: nw.certificate.max, version: provenance };
                        cand.push(nw);
                        best_ticks = cand_ticks;
                        best_steps = Some(cand);
                    }
                } else if !steps[wi + 1..].is_empty() {
                    // Replay remaining suffix steps from the perturbed exit state to see if the
                    // trajectory converges faster (`cand_ticks < best_ticks`) into `goal`.
                    let mut cand = steps[..wi].to_vec();
                    let mut nw = w.clone();
                    nw.args = args;
                    nw.ticks = ran_t;
                    nw.expected_end_t = sim.t;
                    nw.end = StateAt::point(sim.clone());
                    nw.events.span = None;
                    nw.certificate = CorridorProof { label, min: nw.certificate.min, max: nw.certificate.max, version: provenance };
                    cand.push(nw);
                    let mut tail_sim = sim;
                    let mut hit_tail = false;
                    let mut tail_ok = true;
                    'tail: for rem_w in &steps[wi + 1..] {
                        if start_clock.elapsed().as_millis() as u64 >= budget_ms {
                            tail_ok = false;
                            break;
                        }
                        let rem_prog = &programs[rem_w.program as usize];
                        let mut rem_ran = 0u32;
                        for rt in 0..rem_w.ticks {
                            let prev_box = tail_sim.bounding_box();
                            let Some((_, inp)) = rem_prog.select(&obs, &tail_sim, rt, rem_w.args) else {
                                tail_ok = false;
                                break 'tail;
                            };
                            obs.reset_missing();
                            if law::try_tick(&mut tail_sim, &obs, &inp).is_err() || obs.check().is_err() || tail_sim.health <= 0.0 {
                                tail_ok = false;
                                break 'tail;
                            }
                            rem_ran += 1;
                            if (!goal.settle && goal.reached_in(&obs, prev_box, &tail_sim) && obs.check().is_ok())
                                || (goal.settle && goal.reached_in(&obs, tail_sim.bounding_box(), &tail_sim) && obs.check().is_ok())
                            {
                                let mut rw = rem_w.clone();
                                rw.ticks = rem_ran;
                                rw.expected_end_t = tail_sim.t;
                                rw.end = StateAt::point(tail_sim.clone());
                                rw.events.span = None;
                                cand.push(rw);
                                hit_tail = true;
                                break 'tail;
                            }
                        }
                        let mut rw = rem_w.clone();
                        rw.expected_end_t = tail_sim.t;
                        rw.end = StateAt::point(tail_sim.clone());
                        cand.push(rw);
                    }
                    if tail_ok && hit_tail {
                        let cand_ticks = tail_sim.t - from.t;
                        if cand_ticks < best_ticks {
                            best_ticks = cand_ticks;
                            best_steps = Some(cand);
                        }
                    }
                }
            }
        }
        // Advance `cur_state` along `w`.
        let prog = &programs[w.program as usize];
        for t in 0..w.ticks {
            let Some((_, inp)) = prog.select(&obs, &cur_state, t, w.args) else { return best_steps.map(|s| (s, best_ticks)); };
            obs.reset_missing();
            if law::try_tick(&mut cur_state, &obs, &inp).is_err() || obs.check().is_err() {
                return best_steps.map(|s| (s, best_ticks));
            }
        }
    }

    best_steps.map(|s| (s, best_ticks))
}

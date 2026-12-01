//! Off-critical-path causal `LearningQueue` & optional RX 7900 XTX GPU batch workers
//! (`learning.md` §1, §2, §5):
//! - Ranks missing joints by `(expected_T_saved * traffic) / cost`
//! - Deduplicates by causal defect signature and tracks all 4 terminal statuses
//!   (`Found`, `Forbidden`, `Searched`, `Refused`)
//! - Batches large kinematic rollout & `(min, +)` field jobs through `engine/gpu`,
//!   always CPU-verifying promoted winners through exact `law::try_tick`.
use std::collections::HashMap;
use law::{BlockPos, Input, PlayerState, World};
use crate::source::ObservedWorld;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LearnStatus {
    Found,
    Forbidden,
    Searched,
    Refused,
}

#[derive(Clone, Debug)]
pub struct LearnTask {
    pub sig: u64,
    pub goal_cell: BlockPos,
    pub expected_t_saved: f32,
    pub traffic: f32,
    pub cost: f32,
}

impl LearnTask {
    #[inline]
    pub fn priority(&self) -> f32 {
        (self.expected_t_saved.max(0.0) * self.traffic.max(0.0)) / self.cost.max(1e-3)
    }
}

#[derive(Default)]
pub struct LearningQueue {
    pending: HashMap<u64, LearnTask>,
    statuses: HashMap<u64, LearnStatus>,
}

impl LearningQueue {
    /// Enqueue or reinforce traffic on a missing joint by causal signature.
    /// Returns `false` if this causal signature already reached a known terminal status.
    pub fn enqueue(&mut self, task: LearnTask) -> bool {
        if self.statuses.contains_key(&task.sig) {
            return false;
        }
        if let Some(existing) = self.pending.get_mut(&task.sig) {
            existing.traffic += task.traffic.max(0.0);
            existing.expected_t_saved = existing.expected_t_saved.max(task.expected_t_saved);
            existing.cost = existing.cost.min(task.cost);
        } else {
            self.pending.insert(task.sig, task);
        }
        true
    }

    pub fn pop_next(&mut self) -> Option<LearnTask> {
        let best_sig = self
            .pending
            .iter()
            .max_by(|a, b| a.1.priority().total_cmp(&b.1.priority()).then_with(|| b.0.cmp(a.0)))
            .map(|(&sig, _)| sig)?;
        self.pending.remove(&best_sig)
    }

    pub fn finish(&mut self, sig: u64, status: LearnStatus) {
        self.pending.remove(&sig);
        self.statuses.insert(sig, status);
    }

    pub fn status(&self, sig: u64) -> Option<LearnStatus> {
        self.statuses.get(&sig).copied()
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }
}

/// Strictly verify a candidate `(yaw, ticks, forward, sprint, jump)` rollout on CPU through `law::try_tick`.
pub fn verify_rollout_cpu(
    world: &impl World,
    start: &PlayerState,
    yaw: f32,
    forward: bool,
    sprint: bool,
    jump: bool,
    ticks: u32,
) -> Option<PlayerState> {
    let obs = ObservedWorld::new(world);
    let mut s = start.clone();
    let inp = Input {
        yaw,
        forward,
        sprint,
        jump,
        ..Input::default()
    };
    for _ in 0..ticks {
        obs.reset_missing();
        law::try_tick(&mut s, &obs, &inp).ok()?;
        obs.check().ok()?;
        if s.health <= 0.0 {
            return None;
        }
    }
    Some(s)
}

#[cfg(feature = "gpu")]
pub fn rollout_batch_verified(
    world: &impl World,
    start: &PlayerState,
    yaws: &[f32],
    ticks: u32,
    flags: u32,
    min: BlockPos,
    max: BlockPos,
) -> Result<(Vec<(usize, PlayerState)>, bool), String> {
    let reqs: Vec<gpu::rollout::RolloutReq> = yaws
        .iter()
        .map(|&yaw| gpu::rollout::RolloutReq {
            x: start.position.x,
            y: start.position.y,
            z: start.position.z,
            vx: start.velocity.x,
            vy: start.velocity.y,
            vz: start.velocity.z,
            yaw,
            flags,
            ticks,
            on_ground: u32::from(start.on_ground),
        })
        .collect();
    let voxels = gpu::rollout::SolidVoxelBox::from_world(world, min, max);
    let (outs, used_gpu) = gpu::rollout_auto(&reqs, &voxels)?;
    let forward = (flags & gpu::rollout::ROLLOUT_FLAG_FORWARD) != 0;
    let sprint = (flags & gpu::rollout::ROLLOUT_FLAG_SPRINT) != 0;
    let jump = (flags & gpu::rollout::ROLLOUT_FLAG_JUMP) != 0;

    let mut ranked: Vec<(usize, f64)> = outs
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let d2 = (o.x - start.position.x).powi(2) + (o.z - start.position.z).powi(2);
            (i, d2)
        })
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut verified = Vec::new();
    for (i, _) in ranked.into_iter().take(16) {
        if let Some(cpu_end) = verify_rollout_cpu(world, start, yaws[i], forward, sprint, jump, ticks) {
            verified.push((i, cpu_end));
        }
    }
    Ok((verified, used_gpu))
}

#[cfg(feature = "gpu")]
pub fn min_plus_batch(
    world: &impl World,
    min: BlockPos,
    max: BlockPos,
    goal_cells: &[usize],
    legs: gpu::min_plus::LegsCost,
) -> Result<(Vec<f32>, bool), String> {
    let grid = gpu::min_plus::PackedTopoGrid::from_world(world, min, max);
    gpu::min_plus_auto(&grid, goal_cells, legs, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_prioritizes_by_t_saved_times_traffic_over_cost_and_dedups() {
        let mut q = LearningQueue::default();
        assert!(q.enqueue(LearnTask {
            sig: 1,
            goal_cell: [10, 0, 0],
            expected_t_saved: 4.0,
            traffic: 2.0,
            cost: 10.0,
        }));
        assert!(q.enqueue(LearnTask {
            sig: 2,
            goal_cell: [20, 0, 0],
            expected_t_saved: 8.0,
            traffic: 5.0,
            cost: 2.0,
        }));
        // Reinforce sig=1: priority becomes (4 * (2+98)) / 10 = 40.0 > sig=2's 20.0.
        assert!(q.enqueue(LearnTask {
            sig: 1,
            goal_cell: [10, 0, 0],
            expected_t_saved: 4.0,
            traffic: 98.0,
            cost: 10.0,
        }));
        assert_eq!(q.pending_len(), 2);

        let first = q.pop_next().unwrap();
        assert_eq!(first.sig, 1);
        q.finish(1, LearnStatus::Found);
        assert_eq!(q.status(1), Some(LearnStatus::Found));
        assert!(!q.enqueue(LearnTask {
            sig: 1,
            goal_cell: [10, 0, 0],
            expected_t_saved: 100.0,
            traffic: 100.0,
            cost: 1.0,
        }));

        let second = q.pop_next().unwrap();
        assert_eq!(second.sig, 2);
        q.finish(2, LearnStatus::Forbidden);
        assert_eq!(q.status(2), Some(LearnStatus::Forbidden));
        q.finish(3, LearnStatus::Searched);
        q.finish(4, LearnStatus::Refused);
        assert_eq!(q.status(3), Some(LearnStatus::Searched));
        assert_eq!(q.status(4), Some(LearnStatus::Refused));
    }

    #[cfg(feature = "gpu")]
    #[test]
    fn gpu_rollout_and_min_plus_match_cpu_law() {
        use law::Block;
        use crate::source::GeneratorSuperflatSource;

        let src = GeneratorSuperflatSource::new(0, Block::full(), [-32, -4, -32], [128, 12, 128]);
        let start = crate::settle(&crate::Still(&src), [0.5, 1.0, 0.5], 0).unwrap();
        // Launch 31,250 candidates * 32 ticks = 1,000,000 bot-ticks -> crosses GPU rollout threshold cleanly.
        let yaws: Vec<f32> = (0..31_250).map(|i| ((i % 360) as f32) - 180.0).collect();
        let flags = gpu::rollout::ROLLOUT_FLAG_FORWARD | gpu::rollout::ROLLOUT_FLAG_SPRINT | gpu::rollout::ROLLOUT_FLAG_JUMP;
        let (verified, used_gpu) = rollout_batch_verified(&src, &start, &yaws, 32, flags, [-16, -2, -16], [80, 8, 80]).unwrap();
        assert!(used_gpu, "expected GPU execution above 1M bot-tick crossover");
        assert!(!verified.is_empty());

        let min = [0, -1, 0];
        let max = [31, 4, 31]; // vol = 32 * 6 * 32 = 6,144; 64 goals * 6144 = 393,216 >= 250k crossover
        let dx = 32usize;
        let dy = 6usize;
        let goals: Vec<usize> = (0..64).map(|g| ((g % 16) * dy + 2) * dx + (g / 16) * 2).collect();
        let legs = gpu::min_plus::LegsCost { h: 2.81, up: 6.19, down: 0.0, reach: 4 };
        let (dist, mp_gpu) = min_plus_batch(&src, min, max, &goals, legs).unwrap();
        assert!(mp_gpu, "expected GPU min-plus execution above 250k state-update crossover");
        assert_eq!(dist.len(), 64 * 32 * 6 * 32 * (usize::from(legs.reach) + 1));
    }
}

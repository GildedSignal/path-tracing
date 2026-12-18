use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use law::basis::body::{self, AffineBody, Order};
use law::basis::cell::{BlockId, StateId};
use law::core;
use law::neighbor::update_flags;
use law::sim::{SimLivingEntity, SimPlayer, SimWorld, WorldDelta};
use law::{Block, BlockPos, BoxWorld, Input, PlayerState, Vec3};

struct CountingAlloc;

static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for CountingAlloc {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        unsafe { System.alloc_zeroed(layout) }
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if new_size > layout.size() {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add((new_size - layout.size()) as u64, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

#[derive(Clone, Copy)]
struct Sample {
    ns_per_iter: f64,
    allocs_per_iter: f64,
    bytes_per_iter: f64,
}

fn snap_allocs() -> (u64, u64) {
    (
        ALLOC_COUNT.load(Ordering::Relaxed),
        ALLOC_BYTES.load(Ordering::Relaxed),
    )
}

fn measure_with_setup<S, R>(
    name: &str,
    trials: usize,
    iters: usize,
    warmup: usize,
    mut setup: impl FnMut() -> S,
    mut step: impl FnMut(&mut S) -> R,
) -> Sample {
    for _ in 0..warmup {
        let mut s = setup();
        for _ in 0..iters {
            black_box(step(&mut s));
        }
        black_box(s);
    }

    let mut samples = Vec::with_capacity(trials);
    for _ in 0..trials {
        let mut s = setup();
        let (c0, b0) = snap_allocs();
        let t0 = Instant::now();
        for _ in 0..iters {
            black_box(step(&mut s));
        }
        let elapsed_ns = t0.elapsed().as_nanos() as f64;
        let (c1, b1) = snap_allocs();
        black_box(s);
        let n = iters as f64;
        samples.push(Sample {
            ns_per_iter: elapsed_ns / n,
            allocs_per_iter: c1.saturating_sub(c0) as f64 / n,
            bytes_per_iter: b1.saturating_sub(b0) as f64 / n,
        });
    }

    samples.sort_by(|a, b| a.ns_per_iter.total_cmp(&b.ns_per_iter));
    let med = samples[samples.len() / 2];
    let ips = if med.ns_per_iter > 0.0 {
        1e9 / med.ns_per_iter
    } else {
        0.0
    };
    println!(
        "{:<36} {:>10.1} ns/iter  {:>12.0} iter/s  {:>7.2} allocs/iter  {:>8.1} B/iter",
        name, med.ns_per_iter, ips, med.allocs_per_iter, med.bytes_per_iter
    );
    med
}

fn flat_stone_box_world() -> (BoxWorld, Block, StateId) {
    let stone_state = BlockId::of("stone").default_state();
    let stone_block = stone_state.model_block().clone();
    let mut bw = BoxWorld::default();
    bw.fill([-100_000, 0, -100_000], [100_000, 0, 100_000], stone_block.clone());
    (bw, stone_block, stone_state)
}

fn setup_flat_sim(base: &BoxWorld, stone: StateId, half: i32) -> SimWorld<'_, BoxWorld> {
    let mut sim = SimWorld::new(base);
    for x in -half..=half {
        for z in -half..=half {
            sim.set_cell_raw([x, 0, z], stone);
        }
    }
    sim
}

fn main() {
    // Warm up lazy model tables before timing anything.
    let (flat_bw, _stone_block, stone_state) = flat_stone_box_world();
    let empty_bw = BoxWorld::default();
    let _ = black_box(StateId::AIR.model_block());

    println!("=== engine/law Phase 0 Speedometer (median of 5 trials, release) ===");

    // 1. Single-player core::tick sprint-jump on flat stone floor.
    let sprint_jump = Input {
        forward: true,
        sprint: true,
        jump: true,
        ..Input::default()
    };
    let core_sample = measure_with_setup(
        "1_core_tick_sprint_jump",
        5,
        2_000,
        1,
        || {
            let mut s = PlayerState::default();
            s.position = Vec3::new(0.5, 1.0, 0.5);
            s.on_ground = true;
            s
        },
        |s| {
            core::tick(s, &flat_bw, &sprint_jump);
            s.t
        },
    );

    // 2. Batch 1,000 pure basis/body kinematic steps.
    let bodies: [AffineBody; 4] = [body::ITEM, body::THROWABLE, body::ARROW, body::LIVING];
    let body_sample = measure_with_setup(
        "2_basis_body_1000_steps",
        5,
        200,
        2,
        || (Vec3::new(0.0, 100.0, 0.0), Vec3::new(0.2, 0.5, -0.15)),
        |(p, v)| {
            for k in 0..1_000 {
                let b = &bodies[k & 3];
                b.tick(Order::GravityMoveDrag, p, v, false);
                if p.y < -100.0 {
                    *p = Vec3::new(0.0, 100.0, 0.0);
                    *v = Vec3::new(0.2, 0.5, -0.15);
                }
            }
            p.y
        },
    );
    println!(
        "   -> basis/body per step: {:.2} ns/step ({:.2} us per 1,000 steps)",
        body_sample.ns_per_iter / 1000.0,
        body_sample.ns_per_iter / 1000.0
    );

    // 3a. WorldDelta cell-only checkpoint + 1 edit + rollback baseline.
    let _delta_rb = measure_with_setup(
        "3a_world_delta_ckpt_1edit_rb",
        5,
        2_000,
        1,
        || WorldDelta::new(&flat_bw),
        |delta| {
            let mark = delta.checkpoint();
            delta.set([0, 1, 0], stone_state);
            delta.rollback(mark);
            mark
        },
    );

    // 3b. Pre-Phase-1 full SimWorld 1-cow tick setup+step+drop baseline (no entity undo journal yet).
    let _spec_1cow = measure_with_setup(
        "3b_simworld_speculate_1cow_drop",
        5,
        200,
        2,
        || (),
        |_| {
            let mut sim = SimWorld::new(&flat_bw);
            let mut cow = SimLivingEntity::of_kind("minecraft:cow").expect("cow");
            cow.position = Vec3::new(0.5, 1.0, 0.5);
            cow.on_ground = true;
            sim.spawn_living(cow);
            let tick = sim.step_tick();
            black_box(tick);
        },
    );

    // 3c. Phase 1D full SimWorld 1-cow checkpoint + 1-tick + rollback (0-alloc warm path).
    let _ckpt_1cow_rb = measure_with_setup(
        "3c_simworld_ckpt_1cow_tick_rb",
        5,
        2_000,
        1,
        || {
            let mut sim = SimWorld::new(&flat_bw);
            let mut cow = SimLivingEntity::of_kind("minecraft:cow").expect("cow");
            cow.position = Vec3::new(0.5, 1.0, 0.5);
            cow.on_ground = true;
            sim.spawn_living(cow);
            let warm = sim.checkpoint();
            let _ = sim.step_tick();
            sim.rollback(warm);
            sim
        },
        |sim| {
            let mark = sim.checkpoint();
            let tick = sim.step_tick();
            sim.rollback(mark);
            black_box(tick.game_time)
        },
    );

    // 4. SimWorld::step_tick -- Quiet world (0 entities, flat stone floor).
    let _quiet = measure_with_setup(
        "4_simworld_quiet_world",
        5,
        5_000,
        1,
        || SimWorld::new(&flat_bw),
        |sim| sim.step_tick().game_time,
    );

    // 5. SimWorld::step_tick -- Fluid + redstone chaos (water flow + observer/repeater clock).
    let obs_e = StateId::parse("minecraft:observer", |p| match p {
        "facing" => Some("east"),
        _ => None,
    })
    .expect("observer");
    let obs_w = StateId::parse("minecraft:observer", |p| match p {
        "facing" => Some("west"),
        _ => None,
    })
    .expect("observer");
    let repeater = StateId::parse("minecraft:repeater", |p| match p {
        "facing" => Some("west"),
        "delay" => Some("2"),
        _ => None,
    })
    .expect("repeater");
    let wire = BlockId::of("redstone_wire").default_state();
    let lamp = BlockId::of("redstone_lamp").default_state();
    let water = StateId::parse("minecraft:water", |p| match p {
        "level" => Some("0"),
        _ => None,
    })
    .expect("water");

    let mut chaos_ticks_check = (0usize, 0usize);
    let _chaos = measure_with_setup(
        "5_simworld_fluid_redstone",
        5,
        300,
        1,
        || {
            let mut sim = setup_flat_sim(&flat_bw, stone_state, 10);
            // Facing observers clock at y=1, x=-4..=-3, z=0 + wire/repeater/lamp chain to x=-9
            sim.set_cell_with_flags([-4, 1, 0], obs_e, update_flags::ALL);
            sim.set_cell_with_flags([-3, 1, 0], obs_w, update_flags::ALL);
            sim.set_cell_with_flags([-5, 1, 0], wire, update_flags::ALL);
            sim.set_cell_with_flags([-6, 1, 0], repeater, update_flags::ALL);
            sim.set_cell_with_flags([-7, 1, 0], wire, update_flags::ALL);
            sim.set_cell_with_flags([-8, 1, 0], lamp, update_flags::ALL);
            // Water flow over stone basin at y=2..=1, x=4, z=0
            for x in 1..=8 {
                for z in -4..=4 {
                    sim.set_cell_raw([x, 1, z], stone_state);
                }
            }
            sim.set_cell_with_flags([4, 2, 0], water, update_flags::ALL);
            sim
        },
        |sim| {
            let wt = sim.step_tick();
            chaos_ticks_check.0 += wt.block_ticks_ran;
            chaos_ticks_check.1 += wt.fluid_ticks_ran;
            wt.game_time
        },
    );

    // 6. SimWorld::step_tick -- Multi-mob crowd (16 cows, 8 items, 4 arrows).
    let _crowd = measure_with_setup(
        "6_simworld_crowd_16m_8i_4a",
        5,
        150,
        1,
        || {
            let mut sim = SimWorld::new(&flat_bw);
            for i in 0..16 {
                let mut cow = SimLivingEntity::of_kind("minecraft:cow").expect("cow");
                let gx = (i % 4) as f64 * 2.5 - 3.75;
                let gz = (i / 4) as f64 * 2.5 - 3.75;
                cow.position = Vec3::new(gx, 1.0, gz);
                cow.on_ground = true;
                sim.spawn_living(cow);
            }
            for i in 0..8 {
                sim.spawn_item_loaded(
                    Vec3::new((i as f64) * 1.2 - 4.0, 2.0, 5.0),
                    "minecraft:stone",
                    Some(Vec3::new(0.05, 0.2, 0.0)),
                    Some(0.0),
                );
            }
            for i in 0..4 {
                sim.summon_arrow(
                    Vec3::new(-10.0, 25.0 + i as f64 * 2.0, -5.0 + i as f64),
                    Vec3::new(0.6, 0.4, 0.1),
                    0.0,
                    0.0,
                );
            }
            sim
        },
        |sim| sim.step_tick().game_time,
    );

    // 7. SimWorld::step_tick -- End Dragon arena (arena + crystals + player + dragon).
    let _arena = measure_with_setup(
        "7_simworld_end_arena",
        5,
        200,
        1,
        || {
            let mut sim = SimWorld::new(&empty_bw);
            sim.setup_end_arena([0, 0, 0]);
            let mut p = SimPlayer::default();
            p.state.position = Vec3::new(16.0, 64.0, 16.0);
            p.state.on_ground = false;
            sim.player = Some(p);
            sim.summon_end_crystal(Vec3::new(40.5, 80.0, 0.5), Vec3::default());
            sim.summon_end_crystal(Vec3::new(-40.5, 80.0, 0.5), Vec3::default());
            // Step once past dragon spawn so all arena ticks run dragon flight + crystals.
            sim.step_tick();
            sim
        },
        |sim| sim.step_tick().game_time,
    );

    println!(
        "   notes: fluid+redstone active ticks observed (block={}, fluid={}); core::tick vs main guard [620..1090 ns]: {:.1} ns",
        chaos_ticks_check.0, chaos_ticks_check.1, core_sample.ns_per_iter
    );
    let _ = black_box(Block::full());
    let _ = black_box(BlockPos::default());
}

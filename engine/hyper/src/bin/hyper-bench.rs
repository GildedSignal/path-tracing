//! Fermi & L2 Residency Benchmark (`cargo run -p hyper --release --bin hyper-bench`).
//! Reports exact struct bytes (`core_csr_bytes`), process RSS, and `n=1000` raw
//! latency distributions (`n, min, median, p90, p99, max`) beside frozen Fermi ceilings.

use std::{hint::black_box, time::Instant};

use hyper::{
    acquisition_time_cdf, solve_petri_conservation, Hypergraph, SyncMode, TropicalField,
    WorldSource, YieldDist, YieldPmf,
};

fn stats_us(samples_ns: &mut [u64]) -> (f64, f64, f64, f64, f64) {
    samples_ns.sort_unstable();
    let n = samples_ns.len();
    let min = samples_ns[0] as f64 / 1000.0;
    let med = samples_ns[n / 2] as f64 / 1000.0;
    let p90 = samples_ns[(n * 90) / 100] as f64 / 1000.0;
    let p99 = samples_ns[(n * 99) / 100] as f64 / 1000.0;
    let max = samples_ns[n - 1] as f64 / 1000.0;
    (min, med, p90, p99, max)
}

#[cfg(windows)]
fn current_rss_bytes() -> usize {
    #[repr(C)]
    #[allow(non_snake_case)]
    struct ProcessMemoryCounters {
        cb: u32,
        PageFaultCount: u32,
        PeakWorkingSetSize: usize,
        WorkingSetSize: usize,
        QuotaPeakPagedPoolUsage: usize,
        QuotaPagedPoolUsage: usize,
        QuotaPeakNonPagedPoolUsage: usize,
        QuotaNonPagedPoolUsage: usize,
        PagefileUsage: usize,
        PeakPagefileUsage: usize,
    }
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(
            process: isize,
            ppsmem_counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }
    let mut pmc = ProcessMemoryCounters {
        cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
        PageFaultCount: 0,
        PeakWorkingSetSize: 0,
        WorkingSetSize: 0,
        QuotaPeakPagedPoolUsage: 0,
        QuotaPagedPoolUsage: 0,
        QuotaPeakNonPagedPoolUsage: 0,
        QuotaNonPagedPoolUsage: 0,
        PagefileUsage: 0,
        PeakPagefileUsage: 0,
    };
    unsafe {
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) != 0 {
            pmc.WorkingSetSize
        } else {
            0
        }
    }
}

#[cfg(not(windows))]
fn current_rss_bytes() -> usize {
    0
}

fn main() {
    let g = Hypergraph::load_version("26.3").expect("load 26.3 hypergraph");
    let csr_bytes = g.core_csr_bytes();
    let rss_bytes = current_rss_bytes();
    println!(
        "26.3 loaded: items={} tags={} edges={} core_csr_bytes={} ({:.1} KB) process_rss={} ({:.1} MB)",
        g.items.len(),
        g.tag_names.len(),
        g.edges.len(),
        csr_bytes,
        csr_bytes as f64 / 1024.0,
        rss_bytes,
        rss_bytes as f64 / (1024.0 * 1024.0)
    );
    assert!(
        csr_bytes < 512 * 1024,
        "core_csr_bytes {} exceeded 512 KB L2 residency gate",
        csr_bytes
    );

    let consumers = TropicalField::build_consumers(&g);
    let oak_log = g.node("minecraft:oak_log").unwrap();
    let raw_iron = g.node("minecraft:raw_iron").unwrap();
    let coal = g.node("minecraft:coal").unwrap();
    let blaze_rod = g.node("minecraft:blaze_rod").unwrap();
    let ender_pearl = g.node("minecraft:ender_pearl").unwrap();
    let ender_eye = g.node("minecraft:ender_eye").unwrap();

    let mut sources = vec![
        WorldSource {
            node: oak_log,
            travel_lb: 40,
            travel_p50: 45,
            travel_p95: 60,
            per_unit_ticks: 30,
            yield_dist: YieldDist::Exact(1),
            stock_limit: Some(64),
            safe_craft_window: 200,
            fragility_delta: 10,
            required_catalyst: None,
        },
        WorldSource {
            node: raw_iron,
            travel_lb: 120,
            travel_p50: 140,
            travel_p95: 180,
            per_unit_ticks: 25,
            yield_dist: YieldDist::Exact(1),
            stock_limit: Some(16),
            safe_craft_window: 200,
            fragility_delta: 20,
            required_catalyst: None,
        },
        WorldSource {
            node: coal,
            travel_lb: 120,
            travel_p50: 140,
            travel_p95: 180,
            per_unit_ticks: 20,
            yield_dist: YieldDist::Exact(1),
            stock_limit: Some(16),
            safe_craft_window: 200,
            fragility_delta: 15,
            required_catalyst: None,
        },
        WorldSource {
            node: blaze_rod,
            travel_lb: 600,
            travel_p50: 700,
            travel_p95: 1100,
            per_unit_ticks: 80,
            yield_dist: YieldDist::Uniform { min: 0, max: 1 },
            stock_limit: Some(32),
            safe_craft_window: 100,
            fragility_delta: 120,
            required_catalyst: None,
        },
        WorldSource {
            node: ender_pearl,
            travel_lb: 400,
            travel_p50: 500,
            travel_p95: 900,
            per_unit_ticks: 60,
            yield_dist: YieldDist::Uniform { min: 0, max: 1 },
            stock_limit: Some(32),
            safe_craft_window: 100,
            fragility_delta: 100,
            required_catalyst: None,
        },
    ];
    let st_pen = [0, 0, 20, 40, 40, 40, 40, 40, 40, 40];

    let n = 1000usize;
    let mut t_full = Vec::with_capacity(n);
    let mut t_incr = Vec::with_capacity(n);
    let mut t_petri = Vec::with_capacity(n);
    let mut t_tail = Vec::with_capacity(n);

    // Warmup
    let base_field = TropicalField::relax_all(
        &g,
        &consumers,
        &sources,
        &[],
        &st_pen,
        SyncMode::SingleActor,
    );
    let cone = base_field.backward_cone(&g, &[ender_eye], 128);
    let blaze_edge = g
        .edges
        .iter()
        .find(|e| g.edge_names[e.id.0 as usize] == "minecraft:entities/blaze")
        .unwrap()
        .id;
    let blaze_pmf = YieldPmf::from_loot_edge(&g, blaze_edge, blaze_rod).unwrap();

    for _ in 0..n {
        let t0 = Instant::now();
        let f = TropicalField::relax_all(
            black_box(&g),
            &consumers,
            black_box(&sources),
            &[],
            &st_pen,
            SyncMode::SingleActor,
        );
        t_full.push(t0.elapsed().as_nanos() as u64);
        black_box(f);

        let mut f_mut = base_field.clone();
        sources[3].travel_p50 = 200; // blaze_rod newly discovered nearby
        let t1 = Instant::now();
        let touched = f_mut.incremental_update_source(
            black_box(&g),
            &consumers,
            black_box(&sources),
            3,
            &st_pen,
            SyncMode::SingleActor,
        );
        t_incr.push(t1.elapsed().as_nanos() as u64);
        sources[3].travel_p50 = 700;
        black_box(touched);

        let t2 = Instant::now();
        let pp = solve_petri_conservation(
            black_box(&g),
            black_box(&cone),
            black_box(&base_field),
            black_box(&sources),
            &[],
            &[(ender_eye, 12)],
            &st_pen,
        );
        t_petri.push(t2.elapsed().as_nanos() as u64);
        black_box(pp);

        let t3 = Instant::now();
        let c1 = acquisition_time_cdf(black_box(&blaze_pmf), 7, 600, 80, 64, 5);
        let c2 = acquisition_time_cdf(black_box(&blaze_pmf), 12, 400, 60, 64, 5);
        let m = c1.parallel_max(&c2);
        t_tail.push(t3.elapsed().as_nanos() as u64);
        black_box(m);
    }

    let (fmin, fmed, fp90, fp99, fmax) = stats_us(&mut t_full);
    let (imin, imed, ip90, ip99, imax) = stats_us(&mut t_incr);
    let (pmin, pmed, pp90, pp99, pmax) = stats_us(&mut t_petri);
    let (tmin, tmed, tp90, tp99, tmax) = stats_us(&mut t_tail);

    println!("Benchmark (n={n}, us):");
    println!("  full_relax  : min={fmin:.2} med={fmed:.2} p90={fp90:.2} p99={fp99:.2} max={fmax:.2} (ceil < 150)");
    println!("  incr_update : min={imin:.2} med={imed:.2} p90={ip90:.2} p99={ip99:.2} max={imax:.2} (ceil < 15)");
    println!("  petri_cone  : min={pmin:.2} med={pmed:.2} p90={pp90:.2} p99={pp99:.2} max={pmax:.2} (ceil < 500)");
    println!("  jar_tail_max: min={tmin:.2} med={tmed:.2} p90={tp90:.2} p99={tp99:.2} max={tmax:.2} (ceil < 100)");

    assert!(fmed < 150.0, "full_relax median {fmed:.2} >= 150 us");
    assert!(imed < 15.0, "incr_update median {imed:.2} >= 15 us");
    assert!(pmed < 500.0, "petri_cone median {pmed:.2} >= 500 us");
    assert!(tmed < 100.0, "jar_tail_max median {tmed:.2} >= 100 us");
}

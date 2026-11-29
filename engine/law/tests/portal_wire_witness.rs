//! The portal law on the engine's own world.
//!
//! `createPortal` and `findClosestPortalPosition` are pinned by the `portal` (72) and `poi` (40)
//! rows of `data/mounts_breath_void.tsv`, and judged there by `tests/jar.rs` against a test terrain
//! that answers `column_top` itself. This file used to re-run all 112 of those rows over
//! `Wire::engine` in `data/portal_wire.tsv`; that was a second copy of another table's rows, so the
//! copy is deleted. What the fold bought is kept as FOUR rows quoted verbatim below, with the table
//! they come from named: the law reaches them through a world that runs the engine's own edit
//! cascade, and whose heightmap is read from its cells.
//!
//! The crossing has no rectangle to take from a row: the frames it needs are built in the engine's
//! world, and its arithmetic is judged bit for bit by the `PORTAL_TRANSIT` rows of
//! `data/vehicles_wormholes.tsv`. So it is judged here by what the world adds — the body lands
//! inside the frame the engine built, on its floor, and turns only on an axis change.

use law::basis::cell::{BlockId, StateId, WorldMut};
use law::portal::{self, DimensionHeightBounds, FoundRectangle, PortalAxis, PortalTransit, WorldBorderBounds};
use law::portal_wire::{self, Wire};
use law::{Block, BlockPos, BoxWorld, Vec3};

/// Rows quoted from `data/mounts_breath_void.tsv`, verbatim and in full, because a fold is only
/// worth what the row it folds is worth. The table stays the table's; this file adds no facts.
const JAR_ROWS: &[(&str, &str)] = &[
    // kinds: `portal` = createPortal (min_y, max_y, logical_height, axis, x, y, z, expected, writes, hash)
    ("mounts_breath_void.tsv", "portal\tflat\t-64\t319\t384\tX\t0\t70\t0\t0,64,0\t20\t23f9bd8da1b2f9b4"),
    ("mounts_breath_void.tsv", "portal\tbumpy\t-64\t319\t384\tX\t100\t64\t-200\t99,70,-200\t44\t5c6e99c7eba2e1b"),
    ("mounts_breath_void.tsv", "portal\tsolid\t-64\t319\t384\tZ\t100\t64\t-200\t100,70,-201\t44\te64846fee48eb2b"),
    // `poi` = findClosestPortalPosition (is_nether, x, y, z, candidates, expected)
    ("mounts_breath_void.tsv", "poi\t1\t-13\t95\t-24\t-37,95,-2;-33,93,-39;3,97,-35;-20,96,-18;-6,94,-13;11,94,-37;-24,97,-48;1,95,-48;-27,93,-38;-23,93,-14;-37,96,-2;-33,93,-39;3,98,-35;-20,95,-18\t-20,95,-18"),
];

fn stone() -> Block {
    Block { air: false, ..Block::default() }
}

/// `PortalForcer.createPortal`'s terrain: what the test world answered with `ground`, as cells.
/// `Flat` is the jar's `64`; `Bumpy` is `60 + (x*7 + z*13) mod 8`; `Solid` is stone to the build's
/// ceiling. The box is the cells the run reads: a build reads one spiral of radius 16 and a frame one
/// cell wider.
fn terrain(kind: &str, min_y: i32, lo: BlockPos, hi: BlockPos) -> BoxWorld {
    let mut world = BoxWorld::default();
    world.minimum_y = min_y;
    let (x0, z0, x1, z1) = (lo[0], lo[2], hi[0], hi[2]);
    match kind {
        "flat" => world.fill([x0, min_y, z0], [x1, 63, z1], stone()),
        "solid" => world.fill([x0, min_y, z0], [x1, 318, z1], stone()),
        "bumpy" => {
            world.fill([x0, min_y, z0], [x1, 59, z1], stone());
            for x in x0..=x1 {
                for z in z0..=z1 {
                    for y in 60..60 + (x * 7 + z * 13).rem_euclid(8) {
                        world.set([x, y, z], stone());
                    }
                }
            }
        }
        other => panic!("unknown terrain {other}"),
    }
    world
}

/// The cells one build reads: its spiral (`CREATE_PORTAL_SPIRAL_RADIUS` 16) and one frame wider.
fn build_box(origin: BlockPos) -> (BlockPos, BlockPos) {
    ([origin[0] - 20, origin[1], origin[2] - 20], [origin[0] + 20, origin[1], origin[2] + 20])
}

/// `TerrainKind::ground` of the test world, for the frames the crossing builds.
fn ground(kind: &str, x: i32, z: i32) -> i32 {
    match kind {
        "flat" => 64,
        "bumpy" => 60 + (x * 7 + z * 13).rem_euclid(8),
        _ => 318,
    }
}

fn pos(s: &str) -> BlockPos {
    let v: Vec<i32> = s.split(',').map(|x| x.trim().parse().unwrap()).collect();
    [v[0], v[1], v[2]]
}

fn axis(s: &str) -> PortalAxis {
    match s {
        "X" => PortalAxis::X,
        "Z" => PortalAxis::Z,
        other => panic!("bad axis {other}"),
    }
}

fn hash(h: &mut u64, write: &portal_wire::PortalWrite) {
    let b = match write.cell.block().name() {
        "obsidian" => "OBSIDIAN",
        "air" => "AIR",
        "nether_portal" => if write.cell.get("axis") == Some("x") { "PORTAL_X" } else { "PORTAL_Z" },
        other => panic!("unexpected portal write {other}"),
    };
    let line = format!("{}|{b}|{}|{}|{}\n", write.flags, write.pos[0], write.pos[1], write.pos[2]);
    for byte in line.as_bytes() {
        *h ^= *byte as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}

#[test]
fn the_jar_build_rows_run_on_the_engine_world() {
    let mut rows = 0usize;
    for (source, raw) in JAR_ROWS {
        let f: Vec<&str> = raw.split('\t').collect();
        if f[0] != "portal" {
            continue;
        }
        rows += 1;
        let dims = DimensionHeightBounds {
            min_y: f[2].parse().unwrap(),
            max_y: f[3].parse().unwrap(),
            logical_height: f[4].parse().unwrap(),
        };
        let axis = axis(f[5]);
        let origin = pos(&format!("{}, {}, {}", f[6], f[7], f[8]));
        let expected = if f[9] == "none" { None } else { Some(pos(f[9])) };
        let expected_writes: usize = f[10].parse().unwrap();
        let expected_hash = u64::from_str_radix(f[11], 16).unwrap();

        let (lo, hi) = build_box(origin);
        let base = terrain(f[1], dims.min_y, lo, hi);
        let mut wire = Wire::engine(&base, dims);
        let got = portal::nether_exit(&mut wire, None, origin, axis, false).map(|r| r.min_corner);

        assert_eq!(got, expected, "{source} `{}` portal base on the engine's world", f[1]);
        assert_eq!(wire.writes().len(), expected_writes, "{source} portal writes: {raw}");
        let mut h: u64 = 0xcbf29ce484222325;
        for write in wire.writes() {
            hash(&mut h, write);
        }
        assert_eq!(h, expected_hash, "{source} portal write log: {raw}");
    }
    // Three rows, not the table's 72: the table is judged by `tests/jar.rs`, this is the fold.
    assert_eq!(rows, 3, "the quoted build rows");
}

#[test]
fn the_jar_poi_row_reads_the_filter_from_the_world() {
    // The test world answered `has_horizontal_axis` with a constant `true`; here the candidate
    // records are nether_portal cells, so the filter is the world's own answer.
    let portal_x = BlockId::of("nether_portal").default_state().with("axis", "x");
    let dims = DimensionHeightBounds::default_mc();
    let mut rows = 0usize;
    for (source, raw) in JAR_ROWS {
        let f: Vec<&str> = raw.split('\t').collect();
        if f[0] != "poi" {
            continue;
        }
        rows += 1;
        let is_nether = f[1] == "1";
        let origin = pos(&format!("{}, {}, {}", f[2], f[3], f[4]));
        let candidates: Vec<BlockPos> = f[5].split(';').map(pos).collect();
        let expected = if f[6] == "none" { None } else { Some(pos(f[6])) };
        let mut cells: std::collections::HashMap<BlockPos, StateId> = std::collections::HashMap::new();
        for &c in &candidates {
            cells.insert(c, portal_x);
        }
        let wire = Wire::new(cells, dims);
        assert_eq!(
            portal::find_closest_portal_position(&wire, origin, is_nether, &candidates),
            expected,
            "{source} poi on the engine's cells: {raw}"
        );
        drop(wire);
    }
    assert_eq!(rows, 1, "the quoted poi row");
}

#[test]
fn the_crossing_lands_in_the_frame_the_engine_built() {
    let dims = DimensionHeightBounds::default_mc();
    let body = (0.6f32, 1.8f32);
    for (entry_axis, exit_axis) in [
        (PortalAxis::X, PortalAxis::X),
        (PortalAxis::X, PortalAxis::Z),
        (PortalAxis::Z, PortalAxis::X),
        (PortalAxis::Z, PortalAxis::Z),
    ] {
        let entry_at = [0, 64, 0];
        let exit_at = [0, 64, 48];
        let base = terrain("flat", dims.min_y, [entry_at[0] - 20, entry_at[1], entry_at[2] - 20], [entry_at[0] + 20, entry_at[1], exit_at[2] + 20]);
        let mut wire = Wire::engine(&base, dims);
        let entry: FoundRectangle = portal::nether_exit(&mut wire, None, entry_at, entry_axis, false)
            .expect("the entry frame");
        let exit: FoundRectangle = portal::nether_exit(&mut wire, None, exit_at, exit_axis, false)
            .expect("the exit frame");
        assert_eq!(entry.min_corner[1], ground("flat", entry_at[0], entry_at[2]));
        assert_eq!(exit.min_corner[1], ground("flat", exit_at[0], exit_at[2]));

        // A body standing on the entry frame's floor, one block in from the frame's low edge.
        let [mx, my, mz] = entry.min_corner;
        let from = PortalTransit {
            position: match entry_axis {
                PortalAxis::X => Vec3::new(mx as f64 + 1.0, my as f64, mz as f64 + 0.5),
                PortalAxis::Z => Vec3::new(mx as f64 + 0.5, my as f64, mz as f64 + 1.0),
            },
            velocity: Vec3::new(0.1, -0.08, 0.02),
            yaw: 35.0,
            pitch: 12.0,
        };
        let landed = portal_wire::cross(entry, entry_axis, exit, exit_axis, body, from);

        // Inside the exit frame's own cells: 2 wide, 3 tall, on its floor and in its plane.
        let [ex, ey, ez] = exit.min_corner;
        let (across, deep) = match exit_axis {
            PortalAxis::X => ((landed.position.x, 2), (landed.position.z, 1)),
            PortalAxis::Z => ((landed.position.z, 2), (landed.position.x, 1)),
        };
        let base_across = if matches!(exit_axis, PortalAxis::X) { ex } else { ez } as f64;
        let base_deep = if matches!(exit_axis, PortalAxis::X) { ez } else { ex } as f64;
        assert!(
            across.0 >= base_across && across.0 < base_across + across.1 as f64,
            "the body lands across the exit frame: {} of {entry_axis:?}->{exit_axis:?}",
            across.0
        );
        assert!(
            deep.0 >= base_deep && deep.0 < base_deep + deep.1 as f64,
            "the body stays in the exit frame's plane: {} of {entry_axis:?}->{exit_axis:?}",
            deep.0
        );
        assert!(landed.position.y >= ey as f64 && landed.position.y < ey as f64 + 3.0);

        // `NetherPortalBlock.createDimensionTransition`: the yaw turns on an axis change, pitch is
        // clamped and nothing else moves it, and the velocity comes back rotated, not rescaled.
        assert_eq!(landed.yaw, 35.0 + portal::yaw_offset(entry_axis, exit_axis));
        assert_eq!(landed.pitch, 12.0);
        assert_eq!(landed.velocity.y, from.velocity.y, "a yaw rotation keeps y");
        if entry_axis == exit_axis {
            assert_eq!(landed.velocity, from.velocity, "a same-axis crossing does not turn the velocity");
        }
        assert_eq!(landed.position.y, from.position.y);
    }
}

#[test]
fn portal_wire_reports_the_engine_write_log_and_the_dimension_it_was_given() {
    // The dimension's bounds are the caller's: `SimWorld` reports `max_y = 319` for every world, and
    // the fallback floor is `max(70, min_y + 1)`.
    let dims = DimensionHeightBounds { min_y: 0, max_y: 255, logical_height: 128 };
    let base = terrain("flat", 0, [-20, 0, -20], [20, 0, 20]);
    let mut wire = Wire::engine(&base, dims);
    assert_eq!(wire.dims(), dims);
    assert_eq!(wire.border(), WorldBorderBounds::default_mc());
    assert_eq!(wire.column_top(0, 0), 64, "the heightmap is the world's own cells");
    let got = portal::create_portal(&mut wire, [0, 100, 0], PortalAxis::X);
    assert!(got.is_some());
    // Every write the law made is in the log, in order, with the jar's flags.
    assert_eq!(wire.writes().len(), 20);
    assert!(wire.writes().iter().all(|w| w.cell.get("axis").is_some() || w.cell.block().name() != "nether_portal"));
    assert_eq!(wire.writes().iter().filter(|w| w.flags == 18).count(), 6, "the 2x3 inside, flag 18");
    assert_eq!(wire.writes().iter().filter(|w| w.flags == 3).count(), 14, "the 4x5 ring, flag 3");
}

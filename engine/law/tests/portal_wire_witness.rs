//! The portal law on the engine's own world.
//!
//! Three witnesses, all of them rows that already exist: `PORTAL_BUILD` and `PORTAL_POI` are the
//! jar-witnessed `createPortal` and `findClosestPortalPosition` rows of
//! `data/mounts_breath_void.tsv`, re-run with `SimWorld` over the engine's `World` instead of a test
//! terrain that answered `column_top` itself. The expectations are the jar's, untouched: the same
//! frame corner, the same write count, the same write hash, the same closest record. What the fold
//! buys is that the law now reaches them through a world that also runs the engine's edit cascade,
//! and whose heightmap is read from its own cells.
//!
//! The third witness is the crossing, which has no rectangle to take from a row: the frames it needs
//! are built in the engine's world, and its arithmetic is already judged bit for bit by the
//! `PORTAL_TRANSIT` rows of `data/vehicles_wormholes.tsv`. So it is judged here by what the world
//! adds — the body lands inside the frame the engine built, on its floor, and turns only on an axis
//! change.
#[path = "support/walk.rs"]
mod walk;


use law::basis::cell::{BlockId, StateId, WorldMut};
use law::portal::{self, DimensionHeightBounds, FoundRectangle, PortalAxis, PortalTransit, WorldBorderBounds};
use law::portal_wire::{self, Wire};
use law::{Block, BlockPos, BoxWorld, Vec3};

// The portal rows are `mounts_breath_void.tsv`'s `portal` and `poi` rows, re-run here on the engine's
// own world; `portal_wire.tsv` was their duplicate and is gone (S236).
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
fn portal_build_rows_run_on_the_engine_world() {
    let mut rows = 0usize;
    for raw in walk::rows!("data/mounts_breath_void.tsv", kinds) {
        let f = raw.fields();
        if f[0] != "PORTAL_BUILD" && f[0] != "portal" {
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

        assert_eq!(got, expected, "row {raw} ({}) portal base on the engine's world: {raw}", f[1]);
        assert_eq!(wire.writes().len(), expected_writes, "row {raw} portal writes: {raw}");
        let mut h: u64 = 0xcbf29ce484222325;
        for write in wire.writes() {
            hash(&mut h, write);
        }
        assert_eq!(h, expected_hash, "row {raw} portal write log: {raw}");

        // The frame the law just built, read back out of the cells: `getExitPortal`'s own path, so
        // the builder and the read-back must name the same rectangle. Before this lane the read-back
        // did not exist and a caller supplied the shape.
        if let Some(corner) = got {
            let built = FoundRectangle { min_corner: corner, axis1_size: 2, axis2_size: 3 };
            assert_eq!(
                portal_wire::frame_at(&wire, corner),
                Some((built, axis)),
                "row {raw} frame read back from the cells: {raw}"
            );
        }
    }
    assert_eq!(rows, 72, "the table's build rows");
}

#[test]
fn portal_poi_rows_read_the_filter_from_the_world() {
    // The test world answered `has_horizontal_axis` with a constant `true`; here the candidate
    // records are nether_portal cells, so the filter is the world's own answer.
    let portal_x = portal::portal_cell(PortalAxis::X);
    let dims = DimensionHeightBounds::default_mc();
    let mut rows = 0usize;
    for raw in walk::rows!("data/mounts_breath_void.tsv", kinds) {
        let f = raw.fields();
        if f[0] != "PORTAL_POI" && f[0] != "poi" {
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
            "{raw:?} poi on the engine's cells"
        );
        drop(wire);
    }
    assert_eq!(rows, 40, "the table's poi rows");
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

/// The engine's saved world: `engine/world/tests/fixtures/world`, read by its own snapshot reader.
fn saved_world() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../world/tests/fixtures/world")
}

/// A frame written into the world as cells: `nether_portal` states carrying `axis`, `axis1_size`
/// along that axis and `axis2_size` up — the shape `createPortal` writes and `getExitPortal` reads.
fn put_frame(wire: &mut Wire<impl WorldMut>, rect: FoundRectangle, axis: PortalAxis) -> BlockPos {
    let [dx, _, dz] = axis.along().step();
    let [x, y, z] = rect.min_corner;
    for a in 0..rect.axis1_size {
        for up in 0..rect.axis2_size {
            wire.set_flags([x + a * dx, y + up, z + a * dz], portal::portal_cell(axis), 18);
        }
    }
    rect.min_corner
}

/// The five jar-witnessed `PORTAL_TRANSIT` rows of `data/vehicles_wormholes.tsv`, crossed through
/// `cross_portal` with both frames read back out of the world instead of taken from the row. The
/// expectations are the jar's 8 absolute values; the read-back itself is judged by the row's two
/// rectangles, which is the ported `BlockUtil.getLargestRectangleAround` answering exactly.
#[test]
fn portal_transit_rows_cross_with_frames_read_from_the_world() {
    let b32 = |s: &str| u32::from_str_radix(s, 16).unwrap();
    let b64 = |s: &str| u64::from_str_radix(s, 16).unwrap();
    let f32b = |s: &str| f32::from_bits(b32(s));
    let d64 = |s: &str| f64::from_bits(b64(s));
    let (mut rows, mut degenerate) = (0usize, 0usize);
    for raw in walk::rows!("data/vehicles_wormholes.tsv", kinds) {
        let f = raw.fields();
        if f[0] != "PORTAL_TRANSIT" {
            continue;
        }
        rows += 1;
        let entry_axis = axis(f[2]);
        let entry_rect = FoundRectangle {
            min_corner: [f[3].parse().unwrap(), f[4].parse().unwrap(), f[5].parse().unwrap()],
            axis1_size: f[6].parse().unwrap(),
            axis2_size: f[7].parse().unwrap(),
        };
        let exit_axis = axis(f[8]);
        let exit_rect = FoundRectangle {
            min_corner: [f[9].parse().unwrap(), f[10].parse().unwrap(), f[11].parse().unwrap()],
            axis1_size: f[12].parse().unwrap(),
            axis2_size: f[13].parse().unwrap(),
        };
        let from = PortalTransit {
            position: Vec3::new(d64(f[14]), d64(f[15]), d64(f[16])),
            velocity: Vec3::new(d64(f[17]), d64(f[18]), d64(f[19])),
            yaw: f32b(f[20]),
            pitch: f32b(f[21]),
        };

        // A rectangle no cells can hold: `E_TINY_ENTRY` is `getLargestRectangleAround` fed a
        // 0-wide shape by the jar harness to exercise the arithmetic, so no world read-back can
        // reproduce it. Its numbers stay judged by the jar test that reads this table; the four
        // shapes a portal can actually be are judged here through the cells.
        if entry_rect.axis1_size < 1 || entry_rect.axis2_size < 1 || exit_rect.axis1_size < 1 || exit_rect.axis2_size < 1 {
            degenerate += 1;
            continue;
        }

        let base = BoxWorld::default();
        let mut wire = Wire::engine(&base, DimensionHeightBounds::default_mc());
        let entry_cell = put_frame(&mut wire, entry_rect, entry_axis);
        let exit_cell = put_frame(&mut wire, exit_rect, exit_axis);

        assert_eq!(
            portal_wire::frame_at(&wire, entry_cell),
            Some((entry_rect, entry_axis)),
            "row {raw} {} entry frame read back",
            f[1]
        );
        assert_eq!(
            portal_wire::frame_at(&wire, exit_cell),
            Some((exit_rect, exit_axis)),
            "row {raw} {} exit frame read back",
            f[1]
        );

        let crossing = portal_wire::cross_portal(
            &mut wire, entry_cell, exit_cell, true, &[exit_cell], (0.6, 1.8), from,
        )
        .unwrap_or_else(|| panic!("row {raw} {}: no crossing", f[1]));
        assert_eq!((crossing.entry, crossing.entry_axis), (entry_rect, entry_axis), "row {raw} {}", f[1]);
        assert_eq!((crossing.exit, crossing.exit_axis), (exit_rect, exit_axis), "row {raw} {}", f[1]);
        assert_eq!(crossing.found, Some(exit_cell), "row {raw} {} record", f[1]);

        let got = crossing.landed;
        assert_eq!(got.position.x.to_bits(), b64(f[28]), "row {raw} {} abs.x", f[1]);
        assert_eq!(got.position.y.to_bits(), b64(f[29]), "row {raw} {} abs.y", f[1]);
        assert_eq!(got.position.z.to_bits(), b64(f[30]), "row {raw} {} abs.z", f[1]);
        assert_eq!(got.velocity.x.to_bits(), b64(f[31]), "row {raw} {} abs.vx", f[1]);
        assert_eq!(got.velocity.y.to_bits(), b64(f[32]), "row {raw} {} abs.vy", f[1]);
        assert_eq!(got.velocity.z.to_bits(), b64(f[33]), "row {raw} {} abs.vz", f[1]);
        assert_eq!(got.yaw.to_bits(), b32(f[34]), "row {raw} {} abs.yRot", f[1]);
        assert_eq!(got.pitch.to_bits(), b32(f[35]), "row {raw} {} abs.xRot", f[1]);
    }
    assert_eq!((rows, degenerate), (5, 1), "the transit rows, and the one a world cannot hold");
}

/// The reach test: the world is the engine's saved one (`world::WorldSnapshot`, the room
/// `engine/world/tests/fixtures/commands.txt` builds), not a test terrain. The two frames are written
/// into it through the engine's own edit path, the law's record search finds the far one by itself,
/// both rectangles come back off the cells, and the body is mapped — the chain that until this lane
/// ran only inside `tests/jar.rs`, on a struct with a formula for a world.
///
/// The saved world covers two chunks (`4096..=4127`); a `createPortal` needs a spiral of ±16 and a
/// full column of heightmap, so no build fits inside it. The build half of the step is judged on the
/// engine's `World` by the 72 `PORTAL_BUILD` rows above, and this test judges the crossing half on
/// the engine's saved world.
#[test]
fn the_portal_step_runs_on_the_engine_world() {
    let snapshot = world::WorldSnapshot::load(saved_world(), [4096, -64, 4096], [4127, -40, 4127])
        .expect("the saved world covers the built room");
    let mut wire = Wire::engine(&snapshot, DimensionHeightBounds::default_mc());

    // The room's floor is at y = -61, so a frame at -60 stands on it.
    let entry_rect = FoundRectangle { min_corner: [4100, -60, 4100], axis1_size: 2, axis2_size: 3 };
    let exit_rect = FoundRectangle { min_corner: [4110, -60, 4110], axis1_size: 2, axis2_size: 3 };
    let entry_cell = put_frame(&mut wire, entry_rect, PortalAxis::X);
    let exit_cell = put_frame(&mut wire, exit_rect, PortalAxis::Z);

    let from = PortalTransit {
        position: Vec3::new(4101.0, -60.0, 4100.5),
        velocity: Vec3::new(0.05, -0.1, 0.02),
        yaw: 35.0,
        pitch: 12.0,
    };
    let crossing = portal_wire::cross_portal(
        &mut wire,
        entry_cell,
        exit_cell,
        false,
        &[exit_cell],
        (0.6, 1.8),
        from,
    )
    .expect("the body crosses in the saved world");

    // Every rectangle came off the cells of that world.
    assert_eq!(crossing.entry, entry_rect, "the entry frame read back from the saved world");
    assert_eq!(crossing.exit, exit_rect, "the exit frame read back from the saved world");
    assert_eq!(crossing.entry_axis, PortalAxis::X, "the entry frame's own axis");
    assert_eq!(crossing.exit_axis, PortalAxis::Z, "the exit frame's own axis");
    assert_eq!(crossing.found, Some(exit_cell), "the record search kept the far frame");

    // The body lands inside the exit frame's cells: 2 across (Z), 3 up, in its plane (X).
    let [ex, ey, ez] = exit_rect.min_corner;
    assert!(crossing.landed.position.z >= ez as f64 && crossing.landed.position.z < ez as f64 + 2.0);
    assert!(crossing.landed.position.y >= ey as f64 && crossing.landed.position.y < ey as f64 + 3.0);
    assert!(crossing.landed.position.x >= ex as f64 && crossing.landed.position.x < ex as f64 + 1.0);
    assert_eq!(crossing.landed.yaw, 35.0 + portal::yaw_offset(PortalAxis::X, PortalAxis::Z));
    assert_eq!(crossing.landed.pitch, 12.0);
}

#[test]
fn portal_wormhole_edge_matches_state_capabilities() {
    use law::basis::cell::{
        StateCapabilities, WormholeEdge, END_GATEWAY_EDGE, END_PORTAL_EDGE, NETHER_PORTAL_EDGE,
    };
    let check = |name: &str, expected: WormholeEdge| {
        let s = BlockId::of(name).default_state();
        assert!(s.capabilities().contains(StateCapabilities::PORTAL_WORMHOLE));
        assert_eq!(s.wormhole_edge(), Some(expected));
    };
    check("nether_portal", NETHER_PORTAL_EDGE);
    check("end_portal", END_PORTAL_EDGE);
    check("end_gateway", END_GATEWAY_EDGE);
    assert_eq!(NETHER_PORTAL_EDGE.default_warmup_ticks, portal::NETHER_PORTAL_DEFAULT_DELAY_TICKS);
    assert_eq!(BlockId::of("stone").default_state().wormhole_edge(), None);
}

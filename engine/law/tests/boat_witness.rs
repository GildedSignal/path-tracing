//! The boat witness as rows (`data/boat.tsv`). One row is one case: the numbers are the ones the
//! in-file witness pinned, and the world and the starting body a case needs live in `boat_scene`
//! / `box_scene` below, verbatim from that witness. A case that pins a value as a bit pattern is
//! compared with `to_bits`; a case whose gold prints `%.4f`/`%.6f` is compared as a literal, or
//! as `~x` for the two rows that used a `1e-6` tolerance.
use law::boat::{self, Boat, BoatBody, BoatStatus, Controls};
use law::math;
use law::{Aabb, Block, BlockPos, BoxWorld, Fluid, FluidFlowBlock, FluidKind, Pose, Vec3, World};
use std::collections::HashMap;

// --- the world the in-file witness built, verbatim -------------------------------------------------

/// `all_water` answers every cell with a water source or flowing water, and every collision visit
/// as water; otherwise the cells are a `BoxWorld`'s.
struct BoatTestWorld {
    inner: BoxWorld,
    all_water: bool,
    water_source: bool,
}

impl BoatTestWorld {
    fn new() -> Self {
        Self { inner: BoxWorld::default(), all_water: false, water_source: true }
    }
    fn water(water_source: bool) -> Self {
        Self { inner: BoxWorld::default(), all_water: true, water_source }
    }
}

impl World for BoatTestWorld {
    fn block(&self, position: BlockPos) -> &Block {
        if self.all_water {
            static SOURCE: std::sync::OnceLock<Block> = std::sync::OnceLock::new();
            static FLOWING: std::sync::OnceLock<Block> = std::sync::OnceLock::new();
            return if self.water_source {
                SOURCE.get_or_init(|| water_block(Some(8)))
            } else {
                FLOWING.get_or_init(|| water_block(Some(1)))
            };
        }
        self.inner.block(position)
    }

    fn visit_collision_cells(
        &self,
        bounds: Aabb,
        lo: BlockPos,
        hi: BlockPos,
        visit: impl FnMut(BlockPos) -> bool,
    ) -> bool {
        if self.all_water {
            return true;
        }
        self.inner.visit_collision_cells(bounds, lo, hi, visit)
    }
}

fn water_block(amount: Option<u8>) -> Block {
    Block {
        air: false,
        fluid: Fluid {
            kind: FluidKind::Water,
            raw_amount: amount,
            raw_falling: Some(false),
            ..Fluid::default()
        },
        fluid_flow: Some(FluidFlowBlock::default()),
        ..Block::default()
    }
}

fn block_with_friction(friction: f32) -> Block {
    Block { friction, ..Block::full() }
}

/// evidence.txt:1
fn stone_block() -> Block {
    block_with_friction(f32::from_bits(0x3f19_999a))
}

fn blue_ice_block() -> Block {
    block_with_friction(f32::from_bits(0x3f7d_2f1b))
}

fn packed_ice_block() -> Block {
    block_with_friction(f32::from_bits(0x3f7a_e148))
}

fn bottom_slab_block() -> Block {
    Block { friction: f32::from_bits(0x3f19_999a), ..Block::boxes(&[Aabb::new(0.0, 0.0, 0.0, 1.0, 0.5, 1.0)]) }
}

fn body_at(position: Vec3, velocity: Vec3) -> BoatBody {
    BoatBody { boat: Boat { position, velocity, ..Boat::default() }, ..BoatBody::default() }
}

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

/// `0.3f64` and `0.05f64` as the witness spelled them.
fn v03(y: f64) -> Vec3 {
    v(f64::from_bits(0x3fd3_3333_3333_3333), y, 0.0)
}

/// The eleven physics scenes, each with the starting body the witness gave it.
fn boat_scene(name: &str) -> (BoatTestWorld, BoatBody) {
    let mut w = BoatTestWorld::new();
    let floor = || {
        let mut w = BoxWorld::default();
        w.fill([90, 60, 90], [110, 64, 110], stone_block());
        w
    };
    match name {
        "STONE" => {
            w.inner = floor();
            (w, body_at(v(100.5, 65.0, 100.5), v03(0.0)))
        }
        "BLUE_ICE" => {
            let mut inner = BoxWorld::default();
            inner.fill([90, 60, 90], [110, 64, 110], blue_ice_block());
            w.inner = inner;
            (w, body_at(v(100.5, 65.0, 100.5), v03(0.0)))
        }
        "PACKED_ICE" => {
            let mut inner = BoxWorld::default();
            inner.fill([90, 60, 90], [110, 64, 110], packed_ice_block());
            w.inner = inner;
            (w, body_at(v(100.5, 65.0, 100.5), v03(0.0)))
        }
        "MIXED" => {
            w.inner.fill([90, 60, 90], [99, 64, 110], stone_block());
            w.inner.fill([100, 60, 90], [110, 64, 110], blue_ice_block());
            (w, BoatBody::default())
        }
        "AIR" => (w, body_at(v(100.5, 80.0, 100.5), v03(f64::from_bits(0x3fa9_9999_9999_999a)))),
        "WATER_SRC" => (
            BoatTestWorld::water(true),
            BoatBody { has_passenger: true, ..body_at(v(100.5, 60.0, 100.5), v03(0.0)) },
        ),
        "WATER_FLOW_A" => (
            BoatTestWorld::water(false),
            body_at(v(100.5, 60.0, 100.5), v03(f64::from_bits(0x3fa9_9999_9999_999a))),
        ),
        "WATER_FLOW_B" => (BoatTestWorld::water(false), body_at(v(100.5, 60.0, 100.5), v03(0.0))),
        "WALL_PX" => {
            w.inner = floor();
            w.inner.fill([104, 65, 98], [104, 70, 103], stone_block());
            (w, body_at(v(103.0, 65.0, 100.5), v(0.5, 0.0, 0.0)))
        }
        "WALL_NX" => {
            w.inner = floor();
            w.inner.fill([101, 65, 98], [101, 70, 103], stone_block());
            (w, body_at(v(103.0, 65.0, 100.5), v(-0.5, 0.0, 0.0)))
        }
        "SLAB" => {
            w.inner = floor();
            w.inner.set([102, 65, 100], bottom_slab_block());
            (w, body_at(v(101.3, 65.0, 100.5), v(0.5, 0.0, 0.0)))
        }
        "LILY" => {
            let lily = Block {
                lily_pad: true,
                ..Block::boxes(&[Aabb::new(0.0625, 0.0, 0.0625, 0.9375, 0.09375, 0.9375)])
            };
            for x in 99..=101 {
                for z in 99..=101 {
                    w.inner.set([x, 65, z], lily.clone());
                }
            }
            (w, body_at(v(100.5, 65.09375, 100.5), Vec3::default()))
        }
        other => panic!("unknown boat scene {other}"),
    }
}

/// The dismount scenes: a plain `BoxWorld`, plus where the boat sat.
fn box_scene(name: &str) -> (BoxWorld, Vec3) {
    let mut open = BoxWorld::default();
    open.fill([-4, 63, -4], [4, 63, 4], Block::full());
    match name {
        "DIS_OPEN" => (open, v(0.0, 64.0, 0.0)),
        "DIS_WALLED" => {
            let mut world = open.clone();
            world.set([0, 64, 1], Block::full());
            (world, v(0.0, 64.0, 0.0))
        }
        "DIS_CEIL" => {
            let mut world = open.clone();
            world.fill([-1, 65, 0], [1, 65, 2], Block::full());
            (world, v(0.0, 64.0, 0.0))
        }
        "DIS_WATER_BELOW" => {
            let mut world = BoxWorld::default();
            world.fill([-4, 61, -4], [4, 63, 4], water_block(Some(8)));
            (world, v(0.0, 63.6875, 0.0))
        }
        "DIS_SLAB_AT" => {
            let mut world = open.clone();
            world.set([0, 64, 1], bottom_slab_block());
            (world, v(0.0, 64.0, 0.0))
        }
        "DIS_OVERHANG" => {
            let mut world = BoxWorld::default();
            world.fill([-4, 61, -4], [4, 61, 4], Block::full());
            world.set([0, 63, 1], Block::full());
            (world, v(0.0, 63.0, 0.0))
        }
        "DIS_SLAB_BELOW" => {
            let mut world = open.clone();
            for c in [[-1, 0], [-1, 1], [0, 0], [0, 1]] {
                world.set([c[0], 63, c[1]], bottom_slab_block());
            }
            (world, v(0.0, 64.0, 0.0))
        }
        other => panic!("unknown dismount scene {other}"),
    }
}

// --- parsing helpers ------------------------------------------------------------------------------

fn h64(s: &str) -> Option<f64> {
    (s != "-").then(|| f64::from_bits(u64::from_str_radix(s, 16).unwrap()))
}

/// An f32 pinned as its `to_bits`, 8 hex digits (land friction, out-of-control ticks).
fn b32(s: &str) -> Option<f32> {
    (s != "-").then(|| f32::from_bits(u32::from_str_radix(s, 16).unwrap()))
}

fn d32(s: &str) -> Option<f32> {
    (s != "-").then(|| s.parse().unwrap())
}

fn d64(s: &str) -> Option<f64> {
    (s != "-").then(|| s.parse().unwrap())
}

fn flag(s: &str) -> Option<bool> {
    match s {
        "-" => None,
        "1" => Some(true),
        "0" => Some(false),
        other => panic!("not a flag: {other}"),
    }
}

fn status_of(s: &str) -> BoatStatus {
    match s {
        "IN_WATER" => BoatStatus::InWater,
        "UNDER_WATER" => BoatStatus::UnderWater,
        "UNDER_FLOWING_WATER" => BoatStatus::UnderFlowingWater,
        "ON_LAND" => BoatStatus::OnLand,
        "IN_AIR" => BoatStatus::InAir,
        other => panic!("not a boat status: {other}"),
    }
}

fn pose_of(s: &str) -> Option<Pose> {
    match s {
        "-" => None,
        "Standing" => Some(Pose::Standing),
        "Swimming" => Some(Pose::Swimming),
        other => panic!("not a pose: {other}"),
    }
}

fn controls_of(s: &str) -> Controls {
    let c: Vec<char> = s.chars().collect();
    Controls { left: c[0] == 'l', right: c[1] == 'r', forward: c[2] == 'f', backward: c[3] == 'b' }
}

// --- the rows -------------------------------------------------------------------------------------

#[test]
fn boat_rows() {
    // A row that runs a tick continues the body of the same `(scene, run)`; a new run starts over.
    let mut runs: HashMap<String, (BoatTestWorld, BoatBody)> = HashMap::new();
    for (line, row) in include_str!("data/boat.tsv").lines().enumerate() {
        let row = row.trim();
        if row.is_empty() || row.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = row.split_whitespace().collect();
        let at = |i: usize| *f.get(i).unwrap_or_else(|| panic!("row {line} ({row}): no field {i}"));
        let case = || format!("boat row {line}: {row}");
        match f[0] {
            "TICK" | "EJECT" => {
                let (scene, run) = (at(1), at(2));
                let (world, mut body) = match runs.remove(&format!("{scene}/{run}")) {
                    Some(entry) => (entry.0, entry.1),
                    None => boat_scene(scene),
                };
                if f[0] == "TICK" {
                    let srvctl = at(3);
                    let server = srvctl.as_bytes()[0] == b'1';
                    let controlling = srvctl.as_bytes()[1] == b'1';
                    let controls = srvctl.as_bytes()[2] == b'1';
                    let ejected = boat::tick_body(
                        &mut body,
                        &world,
                        controls_of(at(4)),
                        server,
                        controlling,
                        controls,
                    );
                    if let Some(status) = (at(5) != "-").then(|| status_of(at(5))) {
                        assert_eq!(body.status, Some(status), "{} status", case());
                    }
                    for (i, (field, got)) in [
                        (6, body.boat.velocity.x),
                        (7, body.boat.velocity.y),
                        (8, body.boat.velocity.z),
                        (9, body.boat.position.x),
                        (10, body.boat.position.y),
                        (11, body.boat.position.z),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if let Some(want) = h64(at(field)) {
                            assert_eq!(got.to_bits(), want.to_bits(), "{} field {i} ({got})", case());
                        }
                    }
                    if let Some(want) = b32(at(12)) {
                        assert_eq!(body.land_friction.to_bits(), want.to_bits(), "{} land friction", case());
                    }
                    if let Some(want) = b32(at(13)) {
                        assert_eq!(body.out_of_control_ticks.to_bits(), want.to_bits(), "{} out of control ticks", case());
                    }
                    let flags: Vec<char> = at(14).chars().collect();
                    for (i, name) in ["on_ground", "horizontal_collision", "ejected"].into_iter().enumerate() {
                        let Some(want) = flags.get(i).and_then(|c| flag(&c.to_string())) else { continue };
                        let got = match i {
                            0 => body.on_ground,
                            1 => body.horizontal_collision,
                            _ => ejected,
                        };
                        assert_eq!(got, want, "{} {name} (flags {})", case(), at(14));
                    }
                } else {
                    let ticks: usize = at(3).parse().unwrap();
                    for t in 1..=ticks {
                        let ejected =
                            boat::tick_body(&mut body, &world, Controls::default(), true, false, false);
                        assert_eq!(ejected, t == ticks, "{} eject on tick {t}", case());
                    }
                    assert_eq!(body.out_of_control_ticks.to_bits(), b32(at(4)).unwrap().to_bits(), "{} out of control ticks", case());
                    assert_eq!(body.has_passenger, at(5) == "1", "{} has_passenger", case());
                }
                runs.insert(format!("{scene}/{run}"), (world, body));
            }
            "FRICTION" => {
                let (world, _) = boat_scene(at(1));
                let p = v(d64(at(2)).unwrap(), d64(at(3)).unwrap(), d64(at(4)).unwrap());
                let got = boat::get_ground_friction(&world, p);
                if at(5) == "nan" {
                    assert!(got.is_nan(), "{} friction {got}", case());
                } else {
                    assert_eq!(got.to_bits(), u32::from_str_radix(at(5), 16).unwrap(), "{} friction {got}", case());
                }
            }
            "MOUNT" => {
                let got = boat::can_mount(
                    d32(at(1)).unwrap(),
                    at(2).parse().unwrap(),
                    flag(at(3)).unwrap(),
                    flag(at(4)).unwrap(),
                );
                assert_eq!(got, flag(at(5)).unwrap(), "{} can_mount", case());
            }
            "SEAT" => {
                let mut seats: Vec<&str> = Vec::new();
                for spec in at(1).split(',') {
                    let p: Vec<&str> = spec.split(':').collect();
                    let got = boat::add_passenger_seat(&mut seats, p[0], p[1] == "1", |s| s == "player");
                    assert_eq!(got, p[2] == "1", "{} add {}", case(), p[0]);
                }
                let want: Vec<&str> = at(2).split(',').collect();
                assert_eq!(seats, want, "{} seats", case());
            }
            "POSE" => assert_eq!(boat::start_riding_pose(), pose_of(at(1)).unwrap(), "{} pose", case()),
            "CLAMP" => {
                let got = boat::clamp_rotation(
                    d32(at(1)).unwrap(),
                    boat::RiderRotation {
                        y_rot: d32(at(2)).unwrap(),
                        y_rot_o: d32(at(2)).unwrap(),
                        y_head_rot: d32(at(2)).unwrap(),
                        y_body_rot: 0.0,
                    },
                );
                for (i, field) in [3, 4, 5, 6].into_iter().enumerate() {
                    if let Some(want) = d32(at(field)) {
                        let had = [got.y_rot, got.y_rot_o, got.y_head_rot, got.y_body_rot][i];
                        assert_eq!(had, want, "{} clamp field {i}", case());
                    }
                }
            }
            "PRIDER" => {
                let got = boat::position_rider_rotation(
                    d32(at(1)).unwrap(),
                    d32(at(2)).unwrap(),
                    boat::RiderRotation {
                        y_rot: d32(at(3)).unwrap(),
                        y_rot_o: d32(at(3)).unwrap(),
                        y_head_rot: d32(at(3)).unwrap(),
                        y_body_rot: 0.0,
                    },
                    flag(at(4)).unwrap(),
                );
                for (i, field) in [5, 6, 7, 8].into_iter().enumerate() {
                    if let Some(want) = d32(at(field)) {
                        let had = [got.y_rot, got.y_rot_o, got.y_head_rot, got.y_body_rot][i];
                        assert_eq!(had, want, "{} position rider field {i}", case());
                    }
                }
            }
            "DISMOUNT" => {
                let (world, boat_pos) = box_scene(at(1));
                let (pos, pose) = boat::dismount_location(&world, boat_pos, d32(at(2)).unwrap(), 0.6);
                for (i, (field, got)) in [(3, pos.x), (4, pos.y), (5, pos.z)].into_iter().enumerate() {
                    match at(field) {
                        "-" => {}
                        s if s.starts_with('~') => {
                            let want: f64 = s[1..].parse().unwrap();
                            assert!((got - want).abs() < 1e-6, "{} dismount field {i} ({got} vs {want})", case());
                        }
                        s => assert_eq!(got.to_bits(), u64::from_str_radix(s, 16).unwrap(), "{} dismount field {i} ({got})", case()),
                    }
                }
                assert_eq!(pose, pose_of(at(6)), "{} dismount pose", case());
            }
            "TRIG" => {
                let k: i32 = at(1).parse().unwrap();
                let yaw = k as f32 / 32.0f32;
                let rad_neg = (-yaw * 0.017453292f32) as f64;
                let rad_pos = (yaw * 0.017453292f32) as f64;
                let trig = [
                    math::sin(rad_neg).to_bits(),
                    math::cos(rad_neg).to_bits(),
                    math::sin(rad_pos).to_bits(),
                    math::cos(rad_pos).to_bits(),
                ];
                for (i, field) in (2..6).enumerate() {
                    assert_eq!(trig[i], at(field).parse::<u32>().unwrap(), "{} trig {i}", case());
                }
                let seat = boat::seat(v(100.5, 64.0, -200.25), yaw, 0.5625, 0.2f32);
                for (i, (field, got)) in [(6, seat.x), (7, seat.y), (8, seat.z)].into_iter().enumerate() {
                    assert_eq!(got.to_bits(), at(field).parse::<u64>().unwrap(), "{} seat {i}", case());
                }
                let mut b = Boat {
                    position: v(100.5, 64.0, -200.25),
                    velocity: v(-0.123456789012345, -0.04, 0.987654321098765),
                    yaw,
                    delta_rotation: 0.9f32,
                };
                boat::tick(&mut b, 64.75, Controls { forward: true, ..Default::default() });
                for (i, (field, got)) in [
                    (9, b.velocity.x),
                    (10, b.velocity.y),
                    (11, b.velocity.z),
                    (12, b.position.x),
                    (13, b.position.y),
                    (14, b.position.z),
                ]
                .into_iter()
                .enumerate()
                {
                    assert_eq!(got.to_bits(), at(field).parse::<u64>().unwrap(), "{} tick1 field {i}", case());
                }
                assert_eq!(b.yaw.to_bits(), at(15).parse::<u32>().unwrap(), "{} yaw", case());
            }
            "TRACE" => {
                let mut b = Boat { position: v(0.0, 64.0, 0.0), ..Default::default() };
                for _ in 0..at(1).parse().unwrap() {
                    boat::tick(&mut b, 64.75, controls_of(at(2)));
                }
                let hs = (b.velocity.x * b.velocity.x + b.velocity.z * b.velocity.z).sqrt();
                for (i, (field, got)) in [
                    (3, b.velocity.x),
                    (4, b.velocity.y),
                    (5, b.velocity.z),
                    (6, b.position.x),
                    (7, b.position.z),
                ]
                .into_iter()
                .enumerate()
                {
                    assert_eq!(got.to_bits(), at(field).parse::<u64>().unwrap(), "{} trace field {i}", case());
                }
                assert_eq!(b.yaw.to_bits(), at(8).parse::<u32>().unwrap(), "{} trace yaw", case());
                assert_eq!(hs.to_bits(), at(9).parse::<u64>().unwrap(), "{} trace horizontal speed", case());
            }
            other => panic!("boat row {line}: unknown kind {other}"),
        }
    }
}

/// `clampRotation`'s one case whose expectation is an *expression*, not a number: `yRot` computes
/// `(ry + f1) - f` and `yRotO` computes `ry + (f1 - f)`, so `ry = 105.1` lands a ULP apart from the
/// 105.0 the gold prints for it (run1.txt:7). A row cannot carry an expression, so the order is
/// pinned here instead.
#[test]
fn clamp_rotation_orders_the_two_sides_differently() {
    let out = boat::clamp_rotation(
        0.0,
        boat::RiderRotation { y_rot: 105.1, y_rot_o: 105.1, y_head_rot: 105.1, y_body_rot: 0.0 },
    );
    assert_eq!(out.y_rot, (105.1f32 + 105.0f32) - math::wrap_degrees(105.1f32));
    assert_eq!(out.y_rot_o, 105.0);
}

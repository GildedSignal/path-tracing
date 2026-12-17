//! `rail_wire_witness`: the rail law run on a world, judged by the jar's own trace.
//!
//! The scenes are the jar's — the `MC_TICK` rows in `data/world_items_vehicles.tsv`, executed on
//! `server-26.2.jar` — a straight line of golden rail unpowered (the brake row) and powered (the
//! boost row), the four slopes, the four curves, a cart that leaves the track on the ground and in
//! the air, an occupied cart, the two wall pushes and the two water rows. Here each scene is built
//! as *cells in a world* and the cart is stepped through `rail_wire::tick`, and two things are
//! asserted per tick:
//!
//! - the position and velocity bits are the jar's, read from that table rather than copied into
//!   this one, so the wiring is shown to change no number — all 151 rows, not the five scenes the
//!   rail table happened to be written for;
//! - the rail the cart is on afterwards — cell, shape, lit — is what `data/rail_wire.tsv` states,
//!   for the 46 rows it covers. That is the fact the test double could not express: the law read
//!   the world's own cells, and the shape it was constrained to is the shape the world stored.
//!
//! Nothing here resolves a collision or reads a fluid: a cart on rails has the law set its height
//! from the rail line, and both are documented out of `rail_wire`. The one collision the jar's own
//! scenes needed is S6's floor at `y = 0`, which the caller applies (`Entity.move`) and this file
//! applies after the tick, exactly as `tests/jar.rs` does.
#[path = "support/walk.rs"]
mod walk;

use law::basis::cell::{BlockId, StateId};
use law::minecart::{Activation, CartConditions, CartKind, Facing, Minecart, RailShape};
use law::rail_wire::{rail_under, tick};
use law::{BlockPos, Vec3};
use std::collections::HashMap;

type Rails = HashMap<BlockPos, StateId>;

/// One rail cell as the jar's scenes write it: the block, its `shape`, and `powered` on the three
/// blocks that carry it.
fn put(cells: &mut Rails, pos: BlockPos, shape: RailShape, block: &str, powered: bool) {
    let state = BlockId::of(block).default_state().with("shape", shape.property());
    let state = if block == "rail" { state } else { state.with_bool("powered", powered) };
    cells.insert(pos, state);
}

/// A straight run of plain rail on one axis, `from..=to`, at `(y, other)`: the flat scenes' floor.
fn run(cells: &mut Rails, shape: RailShape, from: i32, to: i32, y: i32, other: i32) {
    for i in from..=to {
        let pos = if shape == RailShape::NorthSouth { [other, y, i] } else { [i, y, other] };
        put(cells, pos, shape, "rail", false);
    }
}

fn flat(cells: &mut Rails, shape: RailShape, from: i32, to: i32, y: i32, other: i32, powered: bool) {
    for i in from..=to {
        let pos = if shape == RailShape::NorthSouth { [other, y, i] } else { [i, y, other] };
        put(cells, pos, shape, "powered_rail", powered);
    }
}

struct Scene {
    cells: Rails,
    cart: Minecart,
    cond: CartConditions,
    /// `Entity.move`'s floor at `y = 0` for the scene that runs on the ground (`S6_OFF_GROUND`).
    clamp_floor: bool,
}

/// The jar's scene layout (`tests/jar.rs`'s `build_cart_scenario`, cell for cell, with the cart's
/// conditions as the jar's scenario script set them).
fn scene(name: &str) -> Scene {
    let mut cells: Rails = Rails::new();
    let mut cond = CartConditions::default();
    let mut clamp_floor = false;
    let cart = match name {
        "S1_BRAKE" => {
            flat(&mut cells, RailShape::EastWest, 2, 22, 0, 2, false);
            Minecart { position: Vec3::new(2.5, 0.0625, 2.5), velocity: Vec3::new(0.2, 0.0, 0.0) }
        }
        "S2_BOOST" => {
            flat(&mut cells, RailShape::EastWest, 2, 22, 0, 2, true);
            Minecart { position: Vec3::new(2.5, 0.0625, 2.5), velocity: Vec3::new(0.05, 0.0, 0.0) }
        }
        "S3_CLIMB_EAST" => {
            run(&mut cells, RailShape::EastWest, 0, 4, 0, 8);
            put(&mut cells, [5, 0, 8], RailShape::AscendingEast, "powered_rail", false);
            run(&mut cells, RailShape::EastWest, 6, 14, 1, 8);
            Minecart { position: Vec3::new(0.5, 0.0625, 8.5), velocity: Vec3::new(0.3, 0.0, 0.0) }
        }
        "S4_DESCEND_EAST" => {
            run(&mut cells, RailShape::EastWest, 0, 4, 0, 8);
            put(&mut cells, [5, 0, 8], RailShape::AscendingEast, "rail", false);
            run(&mut cells, RailShape::EastWest, 6, 8, 1, 8);
            Minecart { position: Vec3::new(6.2, 1.0625, 8.5), velocity: Vec3::new(-0.3, 0.0, 0.0) }
        }
        "S4_DESCEND_WEST" => {
            run(&mut cells, RailShape::EastWest, 2, 4, 1, 8);
            put(&mut cells, [5, 0, 8], RailShape::AscendingWest, "rail", false);
            run(&mut cells, RailShape::EastWest, 6, 10, 0, 8);
            Minecart { position: Vec3::new(4.8, 1.0625, 8.5), velocity: Vec3::new(0.3, 0.0, 0.0) }
        }
        "S4_DESCEND_NORTH" => {
            run(&mut cells, RailShape::NorthSouth, 2, 4, 1, 8);
            put(&mut cells, [8, 0, 5], RailShape::AscendingNorth, "rail", false);
            run(&mut cells, RailShape::NorthSouth, 6, 10, 0, 8);
            Minecart { position: Vec3::new(8.5, 1.0625, 4.8), velocity: Vec3::new(0.0, 0.0, 0.3) }
        }
        "S4_DESCEND_SOUTH" => {
            run(&mut cells, RailShape::NorthSouth, 0, 4, 0, 8);
            put(&mut cells, [8, 0, 5], RailShape::AscendingSouth, "rail", false);
            run(&mut cells, RailShape::NorthSouth, 6, 8, 1, 8);
            Minecart { position: Vec3::new(8.5, 1.0625, 6.2), velocity: Vec3::new(0.0, 0.0, -0.3) }
        }
        "S5_CURVE_SE_IN" => {
            run(&mut cells, RailShape::EastWest, 21, 23, 0, 19);
            put(&mut cells, [20, 0, 19], RailShape::SouthEast, "rail", false);
            run(&mut cells, RailShape::NorthSouth, 20, 23, 0, 20);
            Minecart { position: Vec3::new(21.2, 0.0625, 19.5), velocity: Vec3::new(-0.35, 0.0, 0.0) }
        }
        "S5_CURVE_SW" => {
            run(&mut cells, RailShape::EastWest, 17, 19, 0, 19);
            put(&mut cells, [20, 0, 19], RailShape::SouthWest, "rail", false);
            run(&mut cells, RailShape::NorthSouth, 20, 23, 0, 20);
            Minecart { position: Vec3::new(19.8, 0.0625, 19.5), velocity: Vec3::new(0.35, 0.0, 0.0) }
        }
        "S5_CURVE_NW" => {
            run(&mut cells, RailShape::EastWest, 17, 19, 0, 19);
            put(&mut cells, [20, 0, 19], RailShape::NorthWest, "rail", false);
            run(&mut cells, RailShape::NorthSouth, 15, 18, 0, 20);
            Minecart { position: Vec3::new(19.8, 0.0625, 19.5), velocity: Vec3::new(0.35, 0.0, 0.0) }
        }
        "S5_CURVE_NE" => {
            run(&mut cells, RailShape::EastWest, 21, 23, 0, 19);
            put(&mut cells, [20, 0, 19], RailShape::NorthEast, "rail", false);
            run(&mut cells, RailShape::NorthSouth, 15, 18, 0, 20);
            Minecart { position: Vec3::new(21.2, 0.0625, 19.5), velocity: Vec3::new(-0.35, 0.0, 0.0) }
        }
        "S6_OFF_GROUND" => {
            cond.on_ground = true;
            clamp_floor = true;
            Minecart { position: Vec3::new(10.06, 0.0, 30.5), velocity: Vec3::new(0.04, 0.0, 0.0) }
        }
        "S6_OFF_AIR" => Minecart { position: Vec3::new(10.06, 10.0, 30.5), velocity: Vec3::new(0.3, 0.0, 0.0) },
        "S7_OCCUPIED" => {
            cond.occupied = true;
            flat(&mut cells, RailShape::EastWest, 2, 22, 0, 40, true);
            Minecart { position: Vec3::new(2.5, 0.0625, 40.5), velocity: Vec3::new(0.05, 0.0, 0.0) }
        }
        "S8_WALL_SOUTH" => {
            flat(&mut cells, RailShape::NorthSouth, 46, 50, 0, 5, true);
            cells.insert([5, 0, 51], BlockId::of("stone").default_state());
            Minecart { position: Vec3::new(5.5, 0.0625, 50.5), velocity: Vec3::default() }
        }
        "S8_WALL_WEST" => {
            flat(&mut cells, RailShape::EastWest, 5, 9, 0, 50, true);
            cells.insert([4, 0, 50], BlockId::of("stone").default_state());
            Minecart { position: Vec3::new(5.5, 0.0625, 50.5), velocity: Vec3::default() }
        }
        "S9_WATER_FLAT" => {
            cond.in_water = true;
            run(&mut cells, RailShape::EastWest, 0, 10, 0, 60);
            Minecart { position: Vec3::new(2.5, 0.0625, 60.5), velocity: Vec3::new(0.3, 0.0, 0.0) }
        }
        "S9_WATER_SLOPE" => {
            cond.in_water = true;
            put(&mut cells, [4, 0, 62], RailShape::EastWest, "rail", false);
            put(&mut cells, [5, 0, 62], RailShape::AscendingEast, "rail", false);
            put(&mut cells, [6, 1, 62], RailShape::EastWest, "rail", false);
            Minecart { position: Vec3::new(5.5, 0.0625, 62.5), velocity: Vec3::new(0.15, 0.0, 0.0) }
        }
        other => panic!("unknown rail scene {other}"),
    };
    Scene { cells, cart, cond, clamp_floor }
}

fn shape_of(name: &str) -> RailShape {
    RailShape::of_property(name).unwrap_or_else(|| panic!("unknown rail shape {name}"))
}

/// Every scene the jar table carries, in the order the table writes them.
const SCENES: [&str; 18] = [
    "S1_BRAKE",
    "S2_BOOST",
    "S3_CLIMB_EAST",
    "S4_DESCEND_EAST",
    "S4_DESCEND_NORTH",
    "S4_DESCEND_SOUTH",
    "S4_DESCEND_WEST",
    "S5_CURVE_NE",
    "S5_CURVE_NW",
    "S5_CURVE_SE_IN",
    "S5_CURVE_SW",
    "S6_OFF_AIR",
    "S6_OFF_GROUND",
    "S7_OCCUPIED",
    "S8_WALL_SOUTH",
    "S8_WALL_WEST",
    "S9_WATER_FLAT",
    "S9_WATER_SLOPE",
];

#[test]
fn rail_wire_witness() {
    // The jar's executed trace: `MC_TICK scene tick px py pz vx vy vz`, every value raw `f64` bits.
    let mut jar: HashMap<(&'static str, usize), [u64; 6]> = HashMap::new();
    for row in walk::rows!("data/world_items_vehicles.tsv", kinds) {
        let f = row.fields();
        if f[0] != "MC_TICK" {
            continue;
        }
        let mut bits = [0u64; 6];
        for (slot, value) in bits.iter_mut().zip(&f[3..9]) {
            *slot = u64::from_str_radix(value, 16).unwrap();
        }
        jar.insert((f[1], f[2].parse().unwrap()), bits);
    }

    // This witness: the rail the cart is on, per scene and tick.
    let mut expected: HashMap<(&'static str, usize), (BlockPos, RailShape, bool, bool)> = HashMap::new();
    for row in walk::rows!("data/rail_wire.tsv") {
        let f = row.fields();
        let cell: BlockPos = [f[2].parse().unwrap(), f[3].parse().unwrap(), f[4].parse().unwrap()];
        expected.insert((f[0], f[1].parse().unwrap()), (cell, shape_of(f[5]), f[6] == "1", f[7] == "1"));
    }

    let mut judged = 0usize;
    let mut rails_judged = 0usize;
    for name in SCENES {
        // The scene runs as long as the jar's trace for it: a row missing from the table is a
        // tick this witness would silently not judge.
        let ticks = (1..).take_while(|t| jar.contains_key(&(name, *t))).count();
        assert!(ticks > 0, "{name}: no jar rows");
        let mut s = scene(name);
        for t in 1..=ticks {
            let step = tick(&s.cells, &mut s.cart, s.cond, &mut Facing::default());
            if s.clamp_floor {
                // `Entity.move` resolves the floor at y=0 before the next tick.
                s.cart.position.y = 0.0;
                s.cart.velocity.y = 0.0;
            }
            let got = [
                s.cart.position.x.to_bits(), s.cart.position.y.to_bits(), s.cart.position.z.to_bits(),
                s.cart.velocity.x.to_bits(), s.cart.velocity.y.to_bits(), s.cart.velocity.z.to_bits(),
            ];
            let want = jar.get(&(name, t)).unwrap_or_else(|| panic!("{name} t={t}: no jar row"));
            assert_eq!(&got, want, "{name} t={t}: position/velocity against server-26.2.jar");
            assert_eq!(step.is_some(), !name.starts_with("S6_"), "{name} t={t}: the cart is on a rail");
            if let (Some(want_rail), Some(step)) = (expected.get(&(name, t)), step) {
                assert_eq!((step.cell, step.rail.shape, step.rail.is_powered_rail, step.rail.powered),
                    *want_rail, "{name} t={t}: the rail the law read");
                rails_judged += 1;
            }
            judged += 1;
        }
    }
    assert_eq!(judged, jar.len(), "every MC_TICK row of the jar's trace is judged");
    assert_eq!(judged, 151, "S1 5, S2 25, S3 26, S4 34, S5 32, S6 8, S7 5, S8 8, S9 8");
    assert_eq!(rails_judged, expected.len(), "every row of data/rail_wire.tsv is judged");
    assert_eq!(rails_judged, 46, "5 + 5 + 26 + 5 + 5 ticks: the climb needs its whole trace");

    // The one rule of the wire no row above reaches: `AbstractMinecart.tick` takes the cell *below*
    // `floor(position)` whenever that cell is a rail. Probed, not assumed — with the step deleted the
    // rows above stay green, because an on-rail cart's height is set from the rail line and its
    // floor is always the rail's own cell. So this holds the rule rather than a number.
    let mut cells: Rails = Rails::new();
    put(&mut cells, [7, 3, 7], RailShape::EastWest, "rail", false);
    assert_eq!(rail_under(&cells, Vec3::new(7.5, 4.0625, 7.5)).map(|(cell, rail)| (cell, rail.shape)),
        Some(([7, 3, 7], RailShape::EastWest)), "the rail below the cell the cart is in");
    assert_eq!(rail_under(&cells, Vec3::new(7.5, 5.0625, 7.5)).map(|(cell, _)| cell), None,
        "two cells up is not a rail");
}

/// What the rail asks of the cart, and what it does not. No jar row reaches either: the `MC_TICK`
/// scenes ride plain and golden rails only, so the two cells whose `powered` property means
/// something else are held here, against the cells that write them.
#[test]
fn the_rail_asks_the_cart_its_question() {
    let conditions = |kind| CartConditions { kind, ..CartConditions::default() };
    // A powered detector rail is not a brake: `moveAlongTrack @76-111` reads
    // `state.is(Blocks.POWERED_RAIL)`, not the property, so the cart runs the plain row — `0.2`
    // through the projection, a `0.2` move and the empty cart's `0.96`.
    let mut detector: Rails = Rails::new();
    put(&mut detector, [2, 0, 2], RailShape::EastWest, "detector_rail", true);
    let mut cart = Minecart { position: Vec3::new(2.5, 0.0625, 2.5), velocity: Vec3::new(0.2, 0.0, 0.0) };
    let step = tick(&detector, &mut cart, conditions(CartKind::Rideable), &mut Facing::default())
        .expect("on the detector rail");
    assert_eq!(cart.velocity.x.to_bits(), 0.192f64.to_bits(), "no brake, no boost, just the 0.96");
    assert_eq!(step.rail.activator, false);
    assert_eq!(step.activation, None, "a detector rail asks the cart nothing");

    // An unpowered golden rail, the same cart: the brake halves it below the `0.03` gate's reach.
    let mut brake: Rails = Rails::new();
    put(&mut brake, [2, 0, 2], RailShape::EastWest, "powered_rail", false);
    let mut cart = Minecart { position: Vec3::new(2.5, 0.0625, 2.5), velocity: Vec3::new(0.2, 0.0, 0.0) };
    tick(&brake, &mut cart, conditions(CartKind::Rideable), &mut Facing::default())
        .expect("on the golden rail");
    assert_eq!(cart.velocity.x.to_bits(), 0.096f64.to_bits(), "halved, then the 0.96");

    // `OldMinecartBehavior.tick @119-162`: over an activator rail the cart's kind is asked, with
    // that rail's `powered` value. The rail is straight and its property is not a brake either.
    for (powered, cart_kind, want) in [
        (true, CartKind::Rideable, Activation::Eject),
        (false, CartKind::Rideable, Activation::Nothing),
        (true, CartKind::Hopper, Activation::SetEnabled(false)),
        (false, CartKind::Hopper, Activation::SetEnabled(true)),
        (true, CartKind::Tnt, Activation::Prime),
        (true, CartKind::Chest, Activation::Nothing),
    ] {
        let mut activator: Rails = Rails::new();
        put(&mut activator, [2, 0, 2], RailShape::EastWest, "activator_rail", powered);
        let mut cart = Minecart { position: Vec3::new(2.5, 0.0625, 2.5), velocity: Vec3::new(0.2, 0.0, 0.0) };
        let step = tick(&activator, &mut cart, conditions(cart_kind), &mut Facing::default())
            .expect("on the activator rail");
        assert_eq!(step.rail.activator, true);
        assert_eq!(step.activation, Some(want), "{cart_kind:?} on a powered={powered} activator rail");
        assert_eq!(cart.velocity.x.to_bits(), 0.192f64.to_bits(), "an activator rail brakes nothing");
    }
}

/// The row count of every table this file judges. The loops above pin the values of each row;
/// this pins the set of rows itself, so deleting a row fails the build. N is the table as it stands.
#[test]
fn table_row_counts() {
    assert_eq!(rows_of(include_str!("data/rail_wire.tsv")), 46, "data/rail_wire.tsv");
    assert_eq!(rows_of(include_str!("data/world_items_vehicles.tsv")), 467, "data/world_items_vehicles.tsv");
}

/// Data rows: not blank, not a comment — the walker's own count.
fn rows_of(text: &str) -> usize {
    walk::Table::ragged("a counted table", text).len()
}

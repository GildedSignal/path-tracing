//! `rail_wire_witness`: the rail law run on a world, judged by the jar's own trace.
//!
//! The five scenes are the jar's — the `MC_TICK` rows in `data/world_items_vehicles.tsv`,
//! executed on `server-26.2.jar` — a straight line of golden rail unpowered (the brake row) and
//! powered (the boost row), an ascending and a descending slope, and a curve. Here each scene is
//! built as *cells in a world* and the cart is stepped through `rail_wire::tick`, and two things
//! are asserted per tick:
//!
//! - the position and velocity bits are the jar's, read from that table rather than copied into
//!   this one, so the wiring is shown to change no number;
//! - the rail the cart is on afterwards — cell, shape, lit — is what `data/rail_wire.tsv` states.
//!   That is the fact the test double could not express: the law read the world's own cells, and
//!   the shape it was constrained to is the shape the world stored.
//!
//! Nothing here resolves a collision or reads a fluid: a cart on rails has the law set its height
//! from the rail line, and both are documented out of `rail_wire`.

use law::basis::cell::{BlockId, StateId};
use law::minecart::{CartConditions, Minecart, RailShape};
use law::rail_wire::{rail_under, tick};
use law::{BlockPos, Vec3};
use std::collections::HashMap;

type Rails = HashMap<BlockPos, StateId>;

/// One rail cell as the jar's scenes write it: the block, its `shape`, and `powered` on gold.
fn put(cells: &mut Rails, pos: BlockPos, shape: RailShape, golden: bool, powered: bool) {
    let block = BlockId::of(if golden { "powered_rail" } else { "rail" });
    let state = block.default_state().with("shape", shape.property());
    cells.insert(pos, if golden { state.with_bool("powered", powered) } else { state });
}

struct Scene {
    cells: Rails,
    cart: Minecart,
    ticks: usize,
}

/// The jar's scene layout (`tests/jar.rs`'s `build_cart_scenario`, minus the scenes that leave the
/// track or sit in water: those need a contact pass and an entity box, which `rail_wire` does not
/// own). The flat scenes run five ticks — long enough to cross a brake, a boost, a slope foot and a
/// curve cell — and the climb runs its whole 26-tick trace, which is how it reaches the slope and
/// stalls on it.
fn scene(name: &'static str) -> Scene {
    let mut cells: Rails = Rails::new();
    let (cart, ticks) = match name {
        "S1_BRAKE" => {
            for x in 2..=22 {
                put(&mut cells, [x, 0, 2], RailShape::EastWest, true, false);
            }
            (Minecart { position: Vec3::new(2.5, 0.0625, 2.5), velocity: Vec3::new(0.2, 0.0, 0.0) }, 5)
        }
        "S2_BOOST" => {
            for x in 2..=22 {
                put(&mut cells, [x, 0, 2], RailShape::EastWest, true, true);
            }
            (Minecart { position: Vec3::new(2.5, 0.0625, 2.5), velocity: Vec3::new(0.05, 0.0, 0.0) }, 5)
        }
        "S3_CLIMB_EAST" => {
            for x in 0..=4 {
                put(&mut cells, [x, 0, 8], RailShape::EastWest, false, false);
            }
            put(&mut cells, [5, 0, 8], RailShape::AscendingEast, true, false);
            for x in 6..=14 {
                put(&mut cells, [x, 1, 8], RailShape::EastWest, false, false);
            }
            (Minecart { position: Vec3::new(0.5, 0.0625, 8.5), velocity: Vec3::new(0.3, 0.0, 0.0) }, 26)
        }
        "S4_DESCEND_EAST" => {
            for x in 0..=4 {
                put(&mut cells, [x, 0, 8], RailShape::EastWest, false, false);
            }
            put(&mut cells, [5, 0, 8], RailShape::AscendingEast, false, false);
            for x in 6..=8 {
                put(&mut cells, [x, 1, 8], RailShape::EastWest, false, false);
            }
            (Minecart { position: Vec3::new(6.2, 1.0625, 8.5), velocity: Vec3::new(-0.3, 0.0, 0.0) }, 5)
        }
        "S5_CURVE_SE_IN" => {
            for x in 21..=23 {
                put(&mut cells, [x, 0, 19], RailShape::EastWest, false, false);
            }
            put(&mut cells, [20, 0, 19], RailShape::SouthEast, false, false);
            for z in 20..=23 {
                put(&mut cells, [20, 0, z], RailShape::NorthSouth, false, false);
            }
            (Minecart { position: Vec3::new(21.2, 0.0625, 19.5), velocity: Vec3::new(-0.35, 0.0, 0.0) }, 5)
        }
        other => panic!("unknown rail scene {other}"),
    };
    Scene { cells, cart, ticks }
}

fn shape_of(name: &str) -> RailShape {
    RailShape::of_property(name).unwrap_or_else(|| panic!("unknown rail shape {name}"))
}

#[test]
fn rail_wire_witness() {
    // The jar's executed trace: `MC_TICK scene tick px py pz vx vy vz`, every value raw `f64` bits.
    let mut jar: HashMap<(&'static str, usize), [u64; 6]> = HashMap::new();
    for row in include_str!("data/world_items_vehicles.tsv").lines() {
        let f: Vec<&str> = row.split('\t').collect();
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
    for row in include_str!("data/rail_wire.tsv").lines() {
        if row.trim().is_empty() || row.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = row.split('\t').collect();
        let cell: BlockPos = [f[2].parse().unwrap(), f[3].parse().unwrap(), f[4].parse().unwrap()];
        expected.insert((f[0], f[1].parse().unwrap()), (cell, shape_of(f[5]), f[6] == "1", f[7] == "1"));
    }

    let mut judged = 0usize;
    for name in ["S1_BRAKE", "S2_BOOST", "S3_CLIMB_EAST", "S4_DESCEND_EAST", "S5_CURVE_SE_IN"] {
        let mut s = scene(name);
        for t in 1..=s.ticks {
            let step = tick(&s.cells, &mut s.cart, CartConditions::default())
                .unwrap_or_else(|| panic!("{name} t={t}: the cart left the track"));
            let got = [
                s.cart.position.x.to_bits(), s.cart.position.y.to_bits(), s.cart.position.z.to_bits(),
                s.cart.velocity.x.to_bits(), s.cart.velocity.y.to_bits(), s.cart.velocity.z.to_bits(),
            ];
            let want = jar.get(&(name, t)).unwrap_or_else(|| panic!("{name} t={t}: no jar row"));
            assert_eq!(&got, want, "{name} t={t}: position/velocity against server-26.2.jar");
            let want_rail = expected.get(&(name, t)).unwrap_or_else(|| panic!("{name} t={t}: no row in rail_wire.tsv"));
            assert_eq!((step.cell, step.rail.shape, step.rail.is_powered_rail, step.rail.powered),
                *want_rail, "{name} t={t}: the rail the law read");
            judged += 1;
        }
    }
    assert_eq!(judged, expected.len(), "every row of data/rail_wire.tsv is judged");
    assert_eq!(judged, 46, "5 + 5 + 26 + 5 + 5 ticks: the climb needs its whole 26-tick trace to reach and stall on the slope");

    // The one rule of the wire no row above reaches: `AbstractMinecart.tick` takes the cell *below*
    // `floor(position)` whenever that cell is a rail. Probed, not assumed — with the step deleted the
    // 46 rows above stay green, because an on-rail cart's height is set from the rail line and its
    // floor is always the rail's own cell. So this holds the rule rather than a number.
    let mut cells: Rails = Rails::new();
    put(&mut cells, [7, 3, 7], RailShape::EastWest, false, false);
    assert_eq!(rail_under(&cells, Vec3::new(7.5, 4.0625, 7.5)).map(|(cell, rail)| (cell, rail.shape)),
        Some(([7, 3, 7], RailShape::EastWest)), "the rail below the cell the cart is in");
    assert_eq!(rail_under(&cells, Vec3::new(7.5, 5.0625, 7.5)).map(|(cell, _)| cell), None,
        "two cells up is not a rail");
}

/// The row count of every table this file judges. The loops above pin the values of each row;
/// this pins the set of rows itself, so deleting a row fails the build. N is the table as it stands.
#[test]
fn table_row_counts() {
    assert_eq!(rows_of(include_str!("data/rail_wire.tsv")), 46, "data/rail_wire.tsv");
    assert_eq!(rows_of(include_str!("data/world_items_vehicles.tsv")), 467, "data/world_items_vehicles.tsv");
}

/// Data rows: not blank, not a comment.
fn rows_of(text: &str) -> usize {
    text.lines().filter(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty()).count()
}

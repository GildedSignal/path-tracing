//! `cell_state`: what kind of cell a state is — the family decode, and the payload each family's
//! rule asks of it. A rule never names a block: it reads `StateId` and asks this module which of the
//! jar's eighteen cell families the state is, and what that family's inputs are.
//!
//! It is **not** in `basis`: `cell` is the row and owes the features nothing, so the decode that
//! knows what a lever, a door or a pressure plate is made of lives beside them and the basis keeps
//! importing nothing back. The direction is one way — `cell_state` → the features' payload types,
//! the features → `cell` for the row — and `basis::cell` names no feature at all.

use crate::basis::cell::StateId;
use crate::falling::AnvilStage;
use crate::fluid::{FlowKind, FluidCell};
use crate::interact::{AttachFace, DoorHalf, LeverState};
use crate::neighbor::Direction;
use crate::place::{DoorHinge, DoorPlaceState, Half, ScaffoldingState};
use crate::world_hooks::{ButtonState, PressurePlateKind, PressurePlateState, TripwireHookState, TripwireWireState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallingKind {
    Sand,
    Anvil { facing_x_axis: bool, stage: AnvilStage },
    ConcretePowder,
    /// `BrushableBlock` (suspicious sand and gravel): it falls like sand and is destroyed where it
    /// lands, dropping nothing (see `falling::breaks_on_landing`).
    Brushable,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CellState {
    Empty,
    Plain,
    Fluid { kind: FlowKind, cell: FluidCell },
    RedstoneWire { power: u8 },
    Lever(LeverState),
    Door(DoorPlaceState),
    TrapDoor { facing: Direction, half: Half, open: bool, powered: bool, waterlogged: bool },
    FenceGate { facing: Direction, open: bool, powered: bool },
    Button(ButtonState),
    PressurePlate(PressurePlateState),
    TripwireWire(TripwireWireState),
    TripwireHook(TripwireHookState),
    Scaffolding(ScaffoldingState),
    Piston { sticky: bool, facing: Direction, extended: bool },
    PistonHead { sticky: bool, facing: Direction },
    MovingPiston { sticky: bool, facing: Direction },
    Falling(FallingKind),
}

pub const FACE: [&str; 3] = ["floor", "wall", "ceiling"];
const ANVILS: [&str; 3] = ["anvil", "chipped_anvil", "damaged_anvil"];

impl StateId {
    /// Decode a rule's inputs from the canonical state.
    pub fn kind(self) -> CellState {
        let s = self;
        let id = s.block();
        let name = id.name();
        let get = |p: &str| s.get(p).unwrap_or_else(|| panic!("{name} has no {p}"));
        let on = |p: &str| get(p) == "true";
        let number = |p: &str| get(p).parse::<u8>().expect("a number property");
        let dir = |p: &str| s.direction(p);
        let face = || [AttachFace::Floor, AttachFace::Wall, AttachFace::Ceiling][FACE.iter().position(|f| *f == get("face")).expect("a face")];
        // BlockSetType: stone buttons and plates sense mobs only, stay 20 ticks, ignore arrows.
        let stone = name.starts_with("stone_") || name.starts_with("polished_blackstone_");
        match name {
            "air" | "cave_air" | "void_air" => CellState::Empty,
            "water" | "lava" => {
                let l = number("level");
                let cell = FluidCell { amount: if l == 0 || l >= 8 { 8 } else { 8 - l }, falling: l >= 8, source: l == 0 };
                CellState::Fluid { kind: if name == "water" { FlowKind::Water } else { FlowKind::Lava { fast: false } }, cell }
            }
            "redstone_wire" => CellState::RedstoneWire { power: number("power") },
            "lever" => CellState::Lever(LeverState { block_id: id, face: face(), facing: dir("facing"), powered: on("powered") }),
            "tripwire" => CellState::TripwireWire(TripwireWireState { block_id: id, powered: on("powered"), attached: on("attached"), disarmed: on("disarmed") }),
            "tripwire_hook" => CellState::TripwireHook(TripwireHookState { block_id: id, facing: dir("facing"), powered: on("powered"), attached: on("attached") }),
            "scaffolding" => CellState::Scaffolding(ScaffoldingState { distance: number("distance"), bottom: on("bottom"), waterlogged: on("waterlogged") }),
            "piston" | "sticky_piston" => CellState::Piston { sticky: name == "sticky_piston", facing: dir("facing"), extended: on("extended") },
            "piston_head" => CellState::PistonHead { sticky: get("type") == "sticky", facing: dir("facing") },
            "moving_piston" => CellState::MovingPiston { sticky: get("type") == "sticky", facing: dir("facing") },
            "sand" | "red_sand" | "gravel" => CellState::Falling(FallingKind::Sand),
            _ if ANVILS.contains(&name) => CellState::Falling(FallingKind::Anvil {
                facing_x_axis: matches!(get("facing"), "east" | "west"),
                stage: [AnvilStage::Intact, AnvilStage::Chipped, AnvilStage::Damaged][ANVILS.iter().position(|a| *a == name).expect("an anvil")],
            }),
            _ if name.ends_with("_concrete_powder") => CellState::Falling(FallingKind::ConcretePowder),
            "suspicious_sand" | "suspicious_gravel" => CellState::Falling(FallingKind::Brushable),
            _ if name.ends_with("_trapdoor") => CellState::TrapDoor {
                facing: dir("facing"), half: if get("half") == "top" { Half::Top } else { Half::Bottom }, open: on("open"), powered: on("powered"), waterlogged: on("waterlogged"),
            },
            _ if name.ends_with("_door") => CellState::Door(DoorPlaceState {
                block_id: id, facing: dir("facing"), half: if get("half") == "upper" { DoorHalf::Upper } else { DoorHalf::Lower },
                hinge: if get("hinge") == "left" { DoorHinge::Left } else { DoorHinge::Right }, open: on("open"), powered: on("powered"),
            }),
            _ if name.ends_with("_fence_gate") => CellState::FenceGate { facing: dir("facing"), open: on("open"), powered: on("powered") },
            _ if name.ends_with("_button") => CellState::Button(ButtonState {
                block_id: id, face: face(), facing: dir("facing"), powered: on("powered"), ticks_to_stay_pressed: if stone { 20 } else { 30 }, arrow_activatable: !stone,
            }),
            _ if name.ends_with("_pressure_plate") => CellState::PressurePlate(match s.get("power") {
                Some(power) => PressurePlateState { block_id: id, kind: PressurePlateKind::Weighted { max_weight: if name.starts_with("light") { 15 } else { 150 } }, signal: power.parse().expect("a power") },
                None => PressurePlateState { block_id: id, kind: PressurePlateKind::Binary { mobs_only: stone }, signal: if on("powered") { 15 } else { 0 } },
            }),
            _ => CellState::Plain,
        }
    }

    /// The fluid a cell holds, if it holds one: the fluid row's kind and amount, or a waterlogged
    /// container's source. `fast_lava` is the dimension's rule, not the cell's.
    pub fn fluid_info(self, fast_lava: bool) -> Option<(FlowKind, FluidCell)> {
        match self.kind() {
            CellState::Fluid { kind, cell } => {
                let kind = if matches!(kind, FlowKind::Lava { .. }) { FlowKind::Lava { fast: fast_lava } } else { kind };
                Some((kind, cell))
            }
            _ if self.get("waterlogged") == Some("true") => Some((FlowKind::Water, FluidCell::WATER_SOURCE)),
            _ => None,
        }
    }
}

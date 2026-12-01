//! `engine/hyper` — Unified L2-resident Petri-Tropical Capability Hypergraph.

pub mod bitboard;
pub mod compound;
pub mod loader;
pub mod petri;
pub mod risk;
pub mod schema;
pub mod solve;
pub mod tropical;

pub use bitboard::{BitSet, EdgeBits, NodeBits, TagBits};
pub use compound::{CompoundStep, CompoundStore, CompoundWord, FamilyBridge};
pub use loader::Hypergraph;
pub use petri::{
    evaluate_slots, is_positive_yield_cycle, slots_needed, solve_petri_conservation,
    solve_petri_conservation_with, PetriPlan, SlotEvaluation,
};
pub use risk::{acquisition_time_cdf, structured_fragility, BarbellScore, TimeCdf, YieldPmf};
pub use schema::*;
pub use solve::{evaluate_precursor_optionality, solve_capabilities, CapabilityQuery, CapabilityResult, CarryBundlePlan, CarryChoice, ContingentDemand, GoalSpec};
pub use tropical::{SyncMode, TropicalField, INF_T};

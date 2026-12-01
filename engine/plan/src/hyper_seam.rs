//! Unified spatial <-> `engine/hyper` seam:
//! - Physics-only block family lifting (no block-name tables) matching `hyper::FamilyBridge`
//! - Taleb barbell ruin vetoes (lava / fatal drops)
//! - Kit-aware admissible light cone lower bounds combining `KitCone` and 2-hop hub labels
use law::{Block, FluidKind, Inside, PlayerState};
use crate::{Goal, KitView};

pub use hyper::{BarbellScore, INF_T};

/// Deterministic physics-equivalence family tag matching block behaviour without block names
/// (e.g., oak planks == birch planks == stone; oak fence == spruce fence).
#[inline]
pub fn family_class_tag(b: &Block, loaded: bool) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    let mut mix = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(0x100000001b3);
    };
    mix(u64::from(loaded));
    if !loaded {
        return h;
    }
    mix(u64::from(b.air));
    mix(u64::from(b.shape.is_empty()));
    mix(u64::from(b.shape.is_block()));
    mix(u64::from(b.friction.to_bits()));
    mix(u64::from(b.speed_factor.to_bits()));
    mix(u64::from(b.jump_factor.to_bits()));
    mix(u64::from(b.climbable));
    mix(u64::from(b.scaffolding));
    mix(b.fluid.kind as u64);
    let inside_disc: u64 = match &b.inside {
        Inside::None => 0,
        Inside::Cobweb => 1,
        Inside::PowderSnow => 2,
        Inside::Honey => 3,
        Inside::BubbleColumn { drag } => 4 + u64::from(*drag),
        Inside::Fire { soul } => 6 + u64::from(*soul),
        Inside::Campfire { soul } => 8 + u64::from(*soul),
        Inside::BerryBush { hurt } => 10 + u64::from(*hurt),
        Inside::Cactus => 12,
        Inside::Extinguish => 13,
        Inside::Lava => 14,
        Inside::EndPortal => 15,
        Inside::NetherPortal => 16,
        Inside::WitherRose => 17,
        Inside::Unsupported(_) => 18,
    };
    mix(inside_disc);
    mix(u64::from(b.bounce.to_bits()));
    mix(u64::from(b.slime));
    mix(u64::from(b.fence));
    mix(u64::from(b.wall_or_gate));
    mix(u64::from(b.resets_fall_distance));
    mix(u64::from(b.end_portal_or_gateway));
    mix(u64::from(b.above_shape.is_some()));
    mix(u64::from(b.below_shape.is_some()));
    h
}

/// Hard Taleb ruin veto: cells that cause irreversible or catastrophic tick-level loss under the active kit.
#[inline]
pub fn is_ruinous_cell(b: &Block, kit: Option<&KitView>) -> bool {
    if b.fluid.kind == FluidKind::Lava {
        let cushioned = kit.is_some_and(|kv| kv.makes(crate::kit::FieldEdit::Cushion, kv.spec.counts()));
        return !cushioned;
    }
    matches!(b.inside, Inside::WitherRose | Inside::BerryBush { hurt: true } | Inside::Lava | Inside::Cactus)
}

/// Admissible lower bound combining the kit's light cone and any 2-hop hub label estimate.
#[inline]
pub fn light_cone_lower_bound(
    from: &PlayerState,
    goal: Goal,
    kit: Option<&KitView>,
    hub_lb: Option<u32>,
) -> u32 {
    let geom_lb = match kit {
        None => goal.lower_bound(from),
        Some(kv) => kv.cone.lower_bound(from, goal),
    };
    hub_lb.map_or(geom_lb, |hlb| geom_lb.max(hlb))
}

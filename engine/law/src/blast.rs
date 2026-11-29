//! `blast`: a point that hurts what it can see. A burst carries a power, whether it leaves
//! fire, and what set it off; what it does to a body does not depend on the cause — the share
//! of the body's sample rays that reach the point (the attenuation field: `basis::ray` with
//! `Block.COLLIDER`, `Fluid.NONE`), then the falloff over distance and that share.
//!
//! `ServerExplosion.getSeenPercent` (the field), `ExplosionDamageCalculator.getEntityDamageAmount`
//! (the falloff), `ServerExplosion.hurtEntities` (which body takes it). The field's grid and the
//! falloff's arithmetic are still written in `explosion.rs` — the order there is jar-pinned
//! (`tests/data/combat_explosion.tsv`), so this module names them and never re-derives them; the
//! fold that moves them here is reported, not made, because `explosion.rs` is another file.

use crate::basis::ray::{clip, ClipFluidMode};
use crate::explosion::{self, ExplosionProfile};
use crate::{Aabb, BlockPos, CollisionContext, Vec3, VoxelShape, World};

/// What set the burst off. It decides what the burst does to the world; it never enters the
/// damage on a body (only `power` does), which the witness table's `CURVE` rows pin. `Mob` is
/// the creeper's cause and has no row yet: its power is not witnessed in this tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source { Tnt, Mob, Block }

/// A burst's whole parameter set: how hard, whether it leaves fire, and what caused it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast { pub power: f32, pub fire: bool, pub source: Source }

impl Blast {
    /// `PrimedTnt`: the row the crate's jar-pinned damage curve was written for.
    pub const TNT: Self = Self { power: ExplosionProfile::tnt().radius, fire: false, source: Source::Tnt };
    /// `BedBlock.useWithoutItem` (`BedRule`): power `5.0f` with fire, at the block's centre.
    pub const BED: Self = Self { power: crate::player::death::BAD_RESPAWN_EXPLOSION_RADIUS, fire: true, source: Source::Block };
    /// `RespawnAnchorBlock.useWithoutItem`: the bed's row exactly — one blast, two causes.
    pub const RESPAWN_ANCHOR: Self = Self::BED;

    /// Every cause that damages a body is this one profile at `power` (the four fields that
    /// `ExplosionProfile` carries do not vary across TNT, creeper, bed or anchor).
    pub const fn profile(self) -> ExplosionProfile {
        ExplosionProfile {
            radius: self.power,
            damages_entities: true,
            knockback_multiplier: 1.0,
            zero_kb_for_flying_player: false,
        }
    }
}

/// The attenuation field: the share of the body's sample rays that reach `center`.
/// `sees(sample, center)` is the one clip the field allows: `Block.COLLIDER`, `Fluid.NONE`.
/// This is the name the fold gives `explosion.rs`'s grid, which is where the order still is.
#[inline]
pub fn exposure(center: Vec3, body: Aabb, sees: impl FnMut(Vec3, Vec3) -> bool) -> f32 {
    explosion::seen_percent(center, body, sees)
}

/// The same field cast through the world's collision shapes: a fluid is never in the way,
/// and a sample inside a solid is not a miss (`VoxelShape.clip` reports it as inside).
pub fn exposure_in(center: Vec3, body: Aabb, world: &impl World, context: CollisionContext) -> f32 {
    exposure(center, body, |sample, center| misses(sample, center, |p| world.collision_shape(p, context)))
}

/// `ClipContext.Block.COLLIDER`, `Fluid.NONE` on one segment: true when it reaches `to`.
#[inline]
pub fn misses<'a>(from: Vec3, to: Vec3, mut collider: impl FnMut(BlockPos) -> &'a VoxelShape) -> bool {
    !clip(from, to, ClipFluidMode::None, |p| (collider(p), None, 0.0, false)).is_hit()
}

/// `ExplosionDamageCalculator.getEntityDamageAmount`: the falloff, from `dist_sqr` to the centre
/// and the body's share. `blast.power` is the whole of what the cause contributes.
#[inline]
pub fn damage(blast: Blast, dist_sqr: f64, exposure: f32) -> f32 {
    explosion::entity_damage_amount(blast.power, dist_sqr, exposure)
}

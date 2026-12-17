//! `blast`: a point that hurts what it can see. A burst carries a power, whether it leaves
//! fire, and what set it off; what it does to a body does not depend on the cause — the share
//! of the body's sample rays that reach the point (the attenuation field, `exposure`), then the
//! falloff over distance and that share (`damage`).
//!
//! `ServerExplosion.getSeenPercent` is the field and `ExplosionDamageCalculator.getEntityDamageAmount`
//! the falloff, both written here and jar-pinned by `tests/data/combat_explosion.tsv`; `ServerExplosion.hurtEntities`
//! is which body takes them (`explosion::explosion_entity_effect`), and `explosion.rs` names the field
//! and the falloff by the jar's names.

use crate::basis::ray::{clip, ClipFluidMode};
use crate::explosion::ExplosionProfile;
use crate::{math, Aabb, BlockPos, CollisionContext, Vec3, VoxelShape, World};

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

    /// Every cause that damages a body is this one profile at `power`: the other three fields are
    /// `ExplosionProfile::tnt`'s, and they do not vary across TNT, creeper, bed or anchor.
    pub const fn profile(self) -> ExplosionProfile {
        ExplosionProfile { radius: self.power, ..ExplosionProfile::tnt() }
    }
}

/// `ServerExplosion.getSeenPercent(Vec3 center, Entity) @0-294`: the share of the body's sample rays
/// that reach `center` — a regular grid over `body`, each sample `(lerp(x), lerp(y), lerp(z))` shifted
/// by `(xOff, 0, zOff)`; `ray_misses(sample, center)` is true on a `Block.COLLIDER, Fluid.NONE` miss.
pub fn exposure(center: Vec3, body: Aabb, mut ray_misses: impl FnMut(Vec3, Vec3) -> bool) -> f32 {
    let step_x = 1.0 / ((body.max.x - body.min.x) * 2.0 + 1.0);
    let step_y = 1.0 / ((body.max.y - body.min.y) * 2.0 + 1.0);
    let step_z = 1.0 / ((body.max.z - body.min.z) * 2.0 + 1.0);
    let x_off = (1.0 - (1.0 / step_x).floor() * step_x) / 2.0;
    let z_off = (1.0 - (1.0 / step_z).floor() * step_z) / 2.0;
    if step_x < 0.0 || step_y < 0.0 || step_z < 0.0 {
        return 0.0;
    }
    let mut missed = 0i32;
    let mut total = 0i32;
    let mut fx = 0.0f64;
    while fx <= 1.0 {
        let mut fy = 0.0f64;
        while fy <= 1.0 {
            let mut fz = 0.0f64;
            while fz <= 1.0 {
                let sample = Vec3::new(
                    math::lerp(fx, body.min.x, body.max.x) + x_off,
                    math::lerp(fy, body.min.y, body.max.y),
                    math::lerp(fz, body.min.z, body.max.z) + z_off,
                );
                if ray_misses(sample, center) {
                    missed += 1;
                }
                total += 1;
                fz += step_z;
            }
            fy += step_y;
        }
        fx += step_x;
    }
    missed as f32 / total as f32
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

/// `Explosion.radius() * 2.0f` widened: the diameter every distance row divides by.
#[inline]
pub fn diameter(power: f32) -> f64 {
    (power * 2.0f32) as f64
}

/// `Math.sqrt(dist_sqr) / diameter`: the one distance ratio. `ServerExplosion.hurtEntities @197-218`
/// drops a body on it (greater than `1.0` is out of reach) and
/// `ExplosionDamageCalculator.getEntityDamageAmount @18-31` scales by it, so `explosion.rs` reads
/// this row rather than writing the two lines again.
#[inline]
pub fn dist_ratio(power: f32, dist_sqr: f64) -> f64 {
    dist_sqr.sqrt() / diameter(power)
}

/// `ExplosionDamageCalculator.getEntityDamageAmount @0-65`: the falloff, from `dist_sqr` to the
/// centre and the body's share. `power` is the profile's radius — the whole of what the cause
/// contributes, which is why no `Source` reaches this arithmetic.
#[inline]
pub fn damage(power: f32, dist_sqr: f64, exposure: f32) -> f32 {
    let impact = (1.0 - dist_ratio(power, dist_sqr)) * exposure as f64;
    ((impact * impact + impact) / 2.0 * 7.0 * diameter(power) + 1.0) as f32
}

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
pub enum Source { Tnt, Mob, Block, WindCharge }

/// A burst's whole parameter set: how hard, whether it leaves fire, and what caused it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast { pub power: f32, pub fire: bool, pub source: Source }

impl Blast {
    /// `PrimedTnt`: the row the crate's jar-pinned damage curve was written for.
    pub const TNT: Self = Self { power: ExplosionProfile::tnt().radius, fire: false, source: Source::Tnt };
    /// `BedBlock.useWithoutItem` (`BedRule`): power `5.0f` with fire, at the block's centre.
    pub const BED: Self = Self { power: crate::player::death::BAD_RESPAWN_EXPLOSION_RADIUS, fire: true, source: Source::Block };
    /// `EndCrystal.hurtServer`: `explode(this, …, 6.0f, false, BLOCK)` at the crystal's feet.
    pub const END_CRYSTAL: Self = Self { power: crate::crystal::RADIUS, fire: crate::crystal::FIRE, source: Source::Block };
    /// `RespawnAnchorBlock.useWithoutItem`: the bed's row exactly — one blast, two causes.
    pub const RESPAWN_ANCHOR: Self = Self::BED;
    /// `WindCharge.explode @0-42`: `level.explode(this, …, 1.2f, false, TRIGGER, …)` with
    /// `EXPLOSION_DAMAGE_CALCULATOR` = `SimpleExplosionDamageCalculator(true, false, 1.22f, …)` —
    /// no entity damage, knockback ×1.22, flying players exempt.
    pub const WIND_CHARGE: Self = Self { power: crate::explosion::WIND_CHARGE_RADIUS, fire: false, source: Source::WindCharge };

    /// The profile the burst hurts bodies with. Every cause but the wind charge is this one
    /// profile at `power`; the wind charge's own calculator is its row ([`ExplosionProfile::wind_charge`]).
    pub const fn profile(self) -> ExplosionProfile {
        match self.source {
            Source::WindCharge => ExplosionProfile { radius: self.power, ..ExplosionProfile::wind_charge() },
            _ => ExplosionProfile { radius: self.power, ..ExplosionProfile::tnt() },
        }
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

// ---- The burst's work on the world (`ServerExplosion`, 26.2) -----------------------------------
//
// `ServerExplosion.explode @841-878` runs four phases in the jar's order:
// `calculateExplodedPositions` (the ray march, below), `hurtEntities` (which body takes the field
// and the falloff — `explosion::explosion_entity_effect`), then `interactWithBlocks` (the shuffled
// destruction, below) when the block interaction is not `KEEP`, and `createFire` when the burst
// carries fire. `SimWorld::execute_blast` wires the phases; this file holds the pure rows.
//
// The block interaction is `ServerLevel.explode`'s switch over `Level.ExplosionInteraction`: `TNT`
// reads `tnt_explosion_drop_decay` (default false: `DESTROY`, no `EXPLOSION_RADIUS` loot parameter,
// `survives_explosion` passes without a draw), while `BLOCK` and `MOB` read
// `block_explosion_drop_decay` and `mob_explosion_drop_decay` (both default true: `DESTROY_WITH_DECAY`,
// so each stack survives `nextFloat() <= 1/radius`). That draw is on the loot table's own
// `Xoroshiro128++` `RandomSequence` (`math::Xoroshiro128pp::from_sequence_parts`), which `SimWorld`
// steps per block sequence name (`minecraft:blocks/<name>`) when `source != Source::Tnt`.

/// `Block.getExplosionResistance`, dumped from the 26.2 jar for every block in registry order —
/// the order `states.tsv` lists them, which is `BlockId`'s order — as raw f32 bits.
static RESISTANCE_BITS: &[u32] = &[
0x00000000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x3f19999a,0x3f000000,0x3f000000,0x3f000000,
0x40c00000,0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,
0x40400000,0x40400000,0x40000000,0x40400000,0x40400000,0x40400000,
0x40400000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x4a5bba00,0x42c80000,
0x42c80000,0x3f000000,0x3e800000,0x3f000000,0x3f19999a,0x3e800000,
0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,
0x40400000,0x40000000,0x40000000,0x40000000,0x40000000,0x40000000,
0x40000000,0x40000000,0x40000000,0x40000000,0x3f333333,0x3f333333,
0x40000000,0x40000000,0x40000000,0x40000000,0x40000000,0x40000000,
0x40000000,0x40000000,0x40000000,0x40000000,0x40000000,0x40000000,
0x40000000,0x40000000,0x40000000,0x40000000,0x40000000,0x40000000,
0x40000000,0x40000000,0x40000000,0x40000000,0x40000000,0x40000000,
0x40000000,0x40000000,0x40000000,0x40000000,0x3e4ccccd,0x3e4ccccd,
0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,
0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,0x3f19999a,0x3f19999a,0x3e99999a,
0x40400000,0x40400000,0x40400000,0x40600000,0x3f4ccccd,0x3f4ccccd,
0x3f4ccccd,0x3f4ccccd,0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,
0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,
0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,
0x3f333333,0x3f333333,0x3fc00000,0x40800000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x3fc00000,0x3fc00000,0x3f4ccccd,0x3f4ccccd,0x3f4ccccd,0x3f4ccccd,
0x3f4ccccd,0x3f4ccccd,0x3f4ccccd,0x3f4ccccd,0x3f4ccccd,0x3f4ccccd,
0x3f4ccccd,0x3f4ccccd,0x3f4ccccd,0x3f4ccccd,0x3f4ccccd,0x3f4ccccd,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x40c00000,0x40c00000,0x40c00000,0x00000000,0x3fc00000,0x3fc00000,
0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,
0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,
0x40c00000,0x44960000,0x00000000,0x00000000,0x00000000,0x00000000,
0x40a00000,0x41200000,0x40400000,0x40200000,0x00000000,0x40400000,
0x40400000,0x40c00000,0x40200000,0x00000000,0x3f19999a,0x40600000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x40400000,0x3ecccccd,
0x3f333333,0x40c00000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,
0x3f000000,0x3f000000,0x40a00000,0x3f000000,0x3f000000,0x3f000000,
0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x3f000000,
0x3f000000,0x40400000,0x40400000,0x00000000,0x00000000,0x3f000000,
0x3dcccccd,0x3f000000,0x3e4ccccd,0x3ecccccd,0x00000000,0x3f19999a,
0x00000000,0x40c00000,0x40400000,0x3ecccccd,0x3f000000,0x3f000000,
0x40866666,0x40866666,0x00000000,0x00000000,0x00000000,0x00000000,
0x3e99999a,0x00000000,0x3f800000,0x3f800000,0x3f000000,0x00000000,
0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,
0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,
0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,0x40400000,0x40400000,
0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,
0x40400000,0x40400000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40400000,0x40400000,0x3f400000,0x3f400000,0x3f400000,0x3f400000,
0x3f400000,0x3f400000,0x3e4ccccd,0x3e4ccccd,0x3e4ccccd,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x3e99999a,
0x3f800000,0x3f800000,0x00000000,0x00000000,0x00000000,0x00000000,
0x3e4ccccd,0x3e4ccccd,0x00000000,0x40400000,0x40c00000,0x40c00000,
0x40400000,0x3f19999a,0x00000000,0x00000000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x00000000,0x44960000,0x3f000000,0x40000000,0x40000000,0x40000000,
0x40000000,0x4a5bba00,0x4a5bba00,0x41100000,0x41100000,0x3e99999a,
0x40400000,0x3f4ccccd,0x40400000,0x40400000,0x44160000,0x00000000,
0x00000000,0x40c00000,0x40400000,0x40400000,0x40400000,0x4a5bba00,
0x40400000,0x40c00000,0x40c00000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x3f000000,
0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x3f000000,
0x3f000000,0x3f000000,0x3f000000,0x3f800000,0x3f800000,0x3f800000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x44960000,
0x44960000,0x44960000,0x40200000,0x3f000000,0x3f000000,0x00000000,
0x3e4ccccd,0x40c00000,0x40400000,0x4099999a,0x3f4ccccd,0x3f4ccccd,
0x3f4ccccd,0x3f4ccccd,0x3f333333,0x40600000,0x40866666,0x40866666,
0x40866666,0x40866666,0x40866666,0x40866666,0x40866666,0x40866666,
0x40866666,0x40866666,0x40866666,0x40866666,0x40866666,0x40866666,
0x40866666,0x40866666,0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,
0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,
0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,0x3e99999a,
0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,
0x40400000,0x00000000,0x4a5bba03,0x4a5bba03,0x40a00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x3e99999a,0x3f000000,0x3dcccccd,0x3dcccccd,
0x3dcccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,
0x3dcccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,
0x3dcccccd,0x3dcccccd,0x40866666,0x40c00000,0x3f000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x3f800000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,
0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,
0x3f800000,0x3f4ccccd,0x3f4ccccd,0x3f4ccccd,0x3f4ccccd,0x40400000,
0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,
0x40400000,0x40400000,0x40400000,0x40400000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40400000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40400000,0x40400000,
0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,
0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,
0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,
0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,
0x40400000,0x00000000,0x3ecccccd,0x3ecccccd,0x40c00000,0x40c00000,
0x40c00000,0x41100000,0x00000000,0x00000000,0x00000000,0x00000000,
0x3f266666,0x4a5bba00,0x4a5bba00,0x4a5bba00,0x3f000000,0x3f000000,
0x3f800000,0x40c00000,0x40000000,0x00000000,0x40400000,0x40000000,
0x40000000,0x40000000,0x40000000,0x40000000,0x40000000,0x40000000,
0x40000000,0x40000000,0x40000000,0x40000000,0x40000000,0x40000000,
0x40000000,0x40000000,0x40000000,0x40000000,0x3fb33333,0x3fb33333,
0x3fb33333,0x3fb33333,0x3fb33333,0x3fb33333,0x3fb33333,0x3fb33333,
0x3fb33333,0x3fb33333,0x3fb33333,0x3fb33333,0x3fb33333,0x3fb33333,
0x3fb33333,0x3fb33333,0x3fe66666,0x3fe66666,0x3fe66666,0x3fe66666,
0x3fe66666,0x3fe66666,0x3fe66666,0x3fe66666,0x3fe66666,0x3fe66666,
0x3fe66666,0x3fe66666,0x3fe66666,0x3fe66666,0x3fe66666,0x3fe66666,
0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x3f000000,
0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x3f000000,
0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x00000000,0x00000000,
0x40200000,0x3f000000,0x3f000000,0x00000000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,0x00000000,0x40333333,0x40400000,0x3f800000,
0x3f800000,0x00000000,0x00000000,0x00000000,0x00000000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x41100000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x41100000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x3f4ccccd,0x40c00000,
0x40c00000,0x40c00000,0x40400000,0x40c00000,0x40c00000,0x40c00000,
0x3f4ccccd,0x41100000,0x40c00000,0x00000000,0x40200000,0x40200000,
0x40600000,0x40600000,0x40200000,0x40200000,0x40c00000,0x40200000,
0x40200000,0x40600000,0x40a00000,0x40600000,0x40600000,0x40600000,
0x40600000,0x40600000,0x40600000,0x40600000,0x40600000,0x40600000,
0x40600000,0x40000000,0x40000000,0x00000000,0x40000000,0x40000000,
0x40000000,0x40000000,0x3ecccccd,0x00000000,0x3f800000,0x00000000,
0x00000000,0x40000000,0x40000000,0x40000000,0x40000000,0x3ecccccd,
0x00000000,0x3f800000,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x40400000,0x40400000,0x40400000,0x40400000,0x3f000000,
0x3f000000,0x40400000,0x40400000,0x40400000,0x40400000,0x40400000,
0x40400000,0x40400000,0x40400000,0x3f000000,0x3f000000,0x40400000,
0x40400000,0x3f800000,0x3f800000,0x3f800000,0x3f800000,0x4a5bba00,
0x4a5bba00,0x4a5bba00,0x4a5bba00,0x3f19999a,0x3f000000,0x3e99999a,
0x3f19999a,0x00000000,0x3f19999a,0x44960000,0x44960000,0x44960000,
0x44960000,0x00000000,0x00000000,0x00000000,0x00000000,0x40600000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x3f000000,0x3f000000,0x40c00000,0x40c00000,
0x40c00000,0x3f4ccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,
0x3dcccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,
0x3dcccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,0x3dcccccd,
0x3dcccccd,0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x3f000000,
0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x3f000000,
0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x3f000000,0x3f000000,
0x3fc00000,0x3fc00000,0x3fc00000,0x3fc00000,0x3fc00000,0x3fc00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x3f400000,
0x3e99999a,0x3e800000,0x3fc00000,0x3fc00000,0x3e4ccccd,0x3e4ccccd,
0x40400000,0x40400000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40400000,0x40400000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x3f800000,0x40400000,
0x40400000,0x00000000,0x00000000,0x00000000,0x00000000,0x00000000,
0x3dcccccd,0x00000000,0x00000000,0x00000000,0x3dcccccd,0x3dcccccd,
0x3dcccccd,0x00000000,0x00000000,0x3f000000,0x3f000000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,0x40c00000,
0x40c00000,0x3f400000,0x40866666,0x40c00000,0x40c00000,0x40c00000,
0x00000000,0x00000000,0x3e99999a,0x3e99999a,0x3e99999a,0x00000000,
0x44960000,0x00000000,0x40600000,0x42480000,0x42480000,0x44960000,
0x3dcccccd,0x3dcccccd,0x00000000,0x00000000,0x00000000,0x00000000,
0x00000000,0x00000000,];

/// The resistance `ExplosionDamageCalculator.getBlockExplosionResistance` reads off a cell's
/// block. The fluid half of the jar's `max(block, fluid)` is the caller's: water and lava both
/// answer `100.0f` (`WaterFluid`/`LavaFluid.getExplosionResistance`), the empty fluid `0.0f`.
pub fn block_resistance(block: crate::basis::cell::BlockId) -> f32 {
    f32::from_bits(RESISTANCE_BITS[block.0 as usize])
}

/// `SimpleExplosionDamageCalculator.getBlockExplosionResistance` with the immune tag present —
/// `WindCharge.EXPLOSION_DAMAGE_CALCULATOR` is `new SimpleExplosionDamageCalculator(true, false,
/// Optional.of(1.22f), BLOCK.get(BLOCKS_WIND_CHARGE_EXPLOSIONS))`, and with that fourth argument
/// present the override answers `3600000.0f` for a cell of the tag (`barrier`, `bedrock`) and
/// `Optional.empty()` for every other cell. The march subtracts nothing but a tag cell's, so a
/// wind-charge burst's rays run through stone until the `0.225` tail stops them, and
/// `shouldBlockExplode` (the `explodesBlocks` field, true) admits every cell they cross.
pub fn wind_charge_resistance(block: crate::basis::cell::BlockId) -> Option<f32> {
    match block.name() {
        "barrier" | "bedrock" => Some(3_600_000.0f32),
        _ => None,
    }
}

/// Item max stack sizes that are not 64, dumped from the 26.2 jar's `MAX_STACK_SIZE` component
/// for every item in registry order (1,537 items; the dump lists each, so an unlisted item stacks
/// to 64 by construction). Keys carry the `minecraft:` prefix the law's stack names carry.
static ITEM_MAX_STACK: &[(&str, i32)] = &[
    ("minecraft:acacia_boat", 1),
    ("minecraft:acacia_chest_boat", 1),
    ("minecraft:acacia_hanging_sign", 16),
    ("minecraft:acacia_sign", 16),
    ("minecraft:armor_stand", 16),
    ("minecraft:axolotl_bucket", 1),
    ("minecraft:bamboo_chest_raft", 1),
    ("minecraft:bamboo_hanging_sign", 16),
    ("minecraft:bamboo_raft", 1),
    ("minecraft:bamboo_sign", 16),
    ("minecraft:beetroot_soup", 1),
    ("minecraft:birch_boat", 1),
    ("minecraft:birch_chest_boat", 1),
    ("minecraft:birch_hanging_sign", 16),
    ("minecraft:birch_sign", 16),
    ("minecraft:black_banner", 16),
    ("minecraft:black_bed", 1),
    ("minecraft:black_bundle", 1),
    ("minecraft:black_harness", 1),
    ("minecraft:black_shulker_box", 1),
    ("minecraft:blue_banner", 16),
    ("minecraft:blue_bed", 1),
    ("minecraft:blue_bundle", 1),
    ("minecraft:blue_egg", 16),
    ("minecraft:blue_harness", 1),
    ("minecraft:blue_shulker_box", 1),
    ("minecraft:bordure_indented_banner_pattern", 1),
    ("minecraft:bow", 1),
    ("minecraft:brown_banner", 16),
    ("minecraft:brown_bed", 1),
    ("minecraft:brown_bundle", 1),
    ("minecraft:brown_egg", 16),
    ("minecraft:brown_harness", 1),
    ("minecraft:brown_shulker_box", 1),
    ("minecraft:brush", 1),
    ("minecraft:bucket", 16),
    ("minecraft:bundle", 1),
    ("minecraft:cake", 1),
    ("minecraft:carrot_on_a_stick", 1),
    ("minecraft:chainmail_boots", 1),
    ("minecraft:chainmail_chestplate", 1),
    ("minecraft:chainmail_helmet", 1),
    ("minecraft:chainmail_leggings", 1),
    ("minecraft:cherry_boat", 1),
    ("minecraft:cherry_chest_boat", 1),
    ("minecraft:cherry_hanging_sign", 16),
    ("minecraft:cherry_sign", 16),
    ("minecraft:chest_minecart", 1),
    ("minecraft:cod_bucket", 1),
    ("minecraft:command_block_minecart", 1),
    ("minecraft:copper_axe", 1),
    ("minecraft:copper_boots", 1),
    ("minecraft:copper_chestplate", 1),
    ("minecraft:copper_helmet", 1),
    ("minecraft:copper_hoe", 1),
    ("minecraft:copper_horse_armor", 1),
    ("minecraft:copper_leggings", 1),
    ("minecraft:copper_nautilus_armor", 1),
    ("minecraft:copper_pickaxe", 1),
    ("minecraft:copper_shovel", 1),
    ("minecraft:copper_spear", 1),
    ("minecraft:copper_sword", 1),
    ("minecraft:creeper_banner_pattern", 1),
    ("minecraft:crimson_hanging_sign", 16),
    ("minecraft:crimson_sign", 16),
    ("minecraft:crossbow", 1),
    ("minecraft:cyan_banner", 16),
    ("minecraft:cyan_bed", 1),
    ("minecraft:cyan_bundle", 1),
    ("minecraft:cyan_harness", 1),
    ("minecraft:cyan_shulker_box", 1),
    ("minecraft:dark_oak_boat", 1),
    ("minecraft:dark_oak_chest_boat", 1),
    ("minecraft:dark_oak_hanging_sign", 16),
    ("minecraft:dark_oak_sign", 16),
    ("minecraft:debug_stick", 1),
    ("minecraft:diamond_axe", 1),
    ("minecraft:diamond_boots", 1),
    ("minecraft:diamond_chestplate", 1),
    ("minecraft:diamond_helmet", 1),
    ("minecraft:diamond_hoe", 1),
    ("minecraft:diamond_horse_armor", 1),
    ("minecraft:diamond_leggings", 1),
    ("minecraft:diamond_nautilus_armor", 1),
    ("minecraft:diamond_pickaxe", 1),
    ("minecraft:diamond_shovel", 1),
    ("minecraft:diamond_spear", 1),
    ("minecraft:diamond_sword", 1),
    ("minecraft:egg", 16),
    ("minecraft:elytra", 1),
    ("minecraft:enchanted_book", 1),
    ("minecraft:ender_pearl", 16),
    ("minecraft:field_masoned_banner_pattern", 1),
    ("minecraft:fishing_rod", 1),
    ("minecraft:flint_and_steel", 1),
    ("minecraft:flow_banner_pattern", 1),
    ("minecraft:flower_banner_pattern", 1),
    ("minecraft:furnace_minecart", 1),
    ("minecraft:globe_banner_pattern", 1),
    ("minecraft:goat_horn", 1),
    ("minecraft:golden_axe", 1),
    ("minecraft:golden_boots", 1),
    ("minecraft:golden_chestplate", 1),
    ("minecraft:golden_helmet", 1),
    ("minecraft:golden_hoe", 1),
    ("minecraft:golden_horse_armor", 1),
    ("minecraft:golden_leggings", 1),
    ("minecraft:golden_nautilus_armor", 1),
    ("minecraft:golden_pickaxe", 1),
    ("minecraft:golden_shovel", 1),
    ("minecraft:golden_spear", 1),
    ("minecraft:golden_sword", 1),
    ("minecraft:gray_banner", 16),
    ("minecraft:gray_bed", 1),
    ("minecraft:gray_bundle", 1),
    ("minecraft:gray_harness", 1),
    ("minecraft:gray_shulker_box", 1),
    ("minecraft:green_banner", 16),
    ("minecraft:green_bed", 1),
    ("minecraft:green_bundle", 1),
    ("minecraft:green_harness", 1),
    ("minecraft:green_shulker_box", 1),
    ("minecraft:guster_banner_pattern", 1),
    ("minecraft:honey_bottle", 16),
    ("minecraft:hopper_minecart", 1),
    ("minecraft:iron_axe", 1),
    ("minecraft:iron_boots", 1),
    ("minecraft:iron_chestplate", 1),
    ("minecraft:iron_helmet", 1),
    ("minecraft:iron_hoe", 1),
    ("minecraft:iron_horse_armor", 1),
    ("minecraft:iron_leggings", 1),
    ("minecraft:iron_nautilus_armor", 1),
    ("minecraft:iron_pickaxe", 1),
    ("minecraft:iron_shovel", 1),
    ("minecraft:iron_spear", 1),
    ("minecraft:iron_sword", 1),
    ("minecraft:jungle_boat", 1),
    ("minecraft:jungle_chest_boat", 1),
    ("minecraft:jungle_hanging_sign", 16),
    ("minecraft:jungle_sign", 16),
    ("minecraft:knowledge_book", 1),
    ("minecraft:lava_bucket", 1),
    ("minecraft:leather_boots", 1),
    ("minecraft:leather_chestplate", 1),
    ("minecraft:leather_helmet", 1),
    ("minecraft:leather_horse_armor", 1),
    ("minecraft:leather_leggings", 1),
    ("minecraft:light_blue_banner", 16),
    ("minecraft:light_blue_bed", 1),
    ("minecraft:light_blue_bundle", 1),
    ("minecraft:light_blue_harness", 1),
    ("minecraft:light_blue_shulker_box", 1),
    ("minecraft:light_gray_banner", 16),
    ("minecraft:light_gray_bed", 1),
    ("minecraft:light_gray_bundle", 1),
    ("minecraft:light_gray_harness", 1),
    ("minecraft:light_gray_shulker_box", 1),
    ("minecraft:lime_banner", 16),
    ("minecraft:lime_bed", 1),
    ("minecraft:lime_bundle", 1),
    ("minecraft:lime_harness", 1),
    ("minecraft:lime_shulker_box", 1),
    ("minecraft:lingering_potion", 1),
    ("minecraft:mace", 1),
    ("minecraft:magenta_banner", 16),
    ("minecraft:magenta_bed", 1),
    ("minecraft:magenta_bundle", 1),
    ("minecraft:magenta_harness", 1),
    ("minecraft:magenta_shulker_box", 1),
    ("minecraft:mangrove_boat", 1),
    ("minecraft:mangrove_chest_boat", 1),
    ("minecraft:mangrove_hanging_sign", 16),
    ("minecraft:mangrove_sign", 16),
    ("minecraft:milk_bucket", 1),
    ("minecraft:minecart", 1),
    ("minecraft:mojang_banner_pattern", 1),
    ("minecraft:mushroom_stew", 1),
    ("minecraft:music_disc_11", 1),
    ("minecraft:music_disc_13", 1),
    ("minecraft:music_disc_5", 1),
    ("minecraft:music_disc_blocks", 1),
    ("minecraft:music_disc_bounce", 1),
    ("minecraft:music_disc_cat", 1),
    ("minecraft:music_disc_chirp", 1),
    ("minecraft:music_disc_creator", 1),
    ("minecraft:music_disc_creator_music_box", 1),
    ("minecraft:music_disc_far", 1),
    ("minecraft:music_disc_lava_chicken", 1),
    ("minecraft:music_disc_mall", 1),
    ("minecraft:music_disc_mellohi", 1),
    ("minecraft:music_disc_otherside", 1),
    ("minecraft:music_disc_pigstep", 1),
    ("minecraft:music_disc_precipice", 1),
    ("minecraft:music_disc_relic", 1),
    ("minecraft:music_disc_stal", 1),
    ("minecraft:music_disc_strad", 1),
    ("minecraft:music_disc_tears", 1),
    ("minecraft:music_disc_wait", 1),
    ("minecraft:music_disc_ward", 1),
    ("minecraft:netherite_axe", 1),
    ("minecraft:netherite_boots", 1),
    ("minecraft:netherite_chestplate", 1),
    ("minecraft:netherite_helmet", 1),
    ("minecraft:netherite_hoe", 1),
    ("minecraft:netherite_horse_armor", 1),
    ("minecraft:netherite_leggings", 1),
    ("minecraft:netherite_nautilus_armor", 1),
    ("minecraft:netherite_pickaxe", 1),
    ("minecraft:netherite_shovel", 1),
    ("minecraft:netherite_spear", 1),
    ("minecraft:netherite_sword", 1),
    ("minecraft:oak_boat", 1),
    ("minecraft:oak_chest_boat", 1),
    ("minecraft:oak_hanging_sign", 16),
    ("minecraft:oak_sign", 16),
    ("minecraft:orange_banner", 16),
    ("minecraft:orange_bed", 1),
    ("minecraft:orange_bundle", 1),
    ("minecraft:orange_harness", 1),
    ("minecraft:orange_shulker_box", 1),
    ("minecraft:pale_oak_boat", 1),
    ("minecraft:pale_oak_chest_boat", 1),
    ("minecraft:pale_oak_hanging_sign", 16),
    ("minecraft:pale_oak_sign", 16),
    ("minecraft:piglin_banner_pattern", 1),
    ("minecraft:pink_banner", 16),
    ("minecraft:pink_bed", 1),
    ("minecraft:pink_bundle", 1),
    ("minecraft:pink_harness", 1),
    ("minecraft:pink_shulker_box", 1),
    ("minecraft:potion", 1),
    ("minecraft:powder_snow_bucket", 1),
    ("minecraft:pufferfish_bucket", 1),
    ("minecraft:purple_banner", 16),
    ("minecraft:purple_bed", 1),
    ("minecraft:purple_bundle", 1),
    ("minecraft:purple_harness", 1),
    ("minecraft:purple_shulker_box", 1),
    ("minecraft:rabbit_stew", 1),
    ("minecraft:red_banner", 16),
    ("minecraft:red_bed", 1),
    ("minecraft:red_bundle", 1),
    ("minecraft:red_harness", 1),
    ("minecraft:red_shulker_box", 1),
    ("minecraft:saddle", 1),
    ("minecraft:salmon_bucket", 1),
    ("minecraft:shears", 1),
    ("minecraft:shield", 1),
    ("minecraft:shulker_box", 1),
    ("minecraft:skull_banner_pattern", 1),
    ("minecraft:snowball", 16),
    ("minecraft:splash_potion", 1),
    ("minecraft:spruce_boat", 1),
    ("minecraft:spruce_chest_boat", 1),
    ("minecraft:spruce_hanging_sign", 16),
    ("minecraft:spruce_sign", 16),
    ("minecraft:spyglass", 1),
    ("minecraft:stone_axe", 1),
    ("minecraft:stone_hoe", 1),
    ("minecraft:stone_pickaxe", 1),
    ("minecraft:stone_shovel", 1),
    ("minecraft:stone_spear", 1),
    ("minecraft:stone_sword", 1),
    ("minecraft:sulfur_cube_bucket", 1),
    ("minecraft:suspicious_stew", 1),
    ("minecraft:tadpole_bucket", 1),
    ("minecraft:tnt_minecart", 1),
    ("minecraft:totem_of_undying", 1),
    ("minecraft:trident", 1),
    ("minecraft:tropical_fish_bucket", 1),
    ("minecraft:turtle_helmet", 1),
    ("minecraft:warped_fungus_on_a_stick", 1),
    ("minecraft:warped_hanging_sign", 16),
    ("minecraft:warped_sign", 16),
    ("minecraft:water_bucket", 1),
    ("minecraft:white_banner", 16),
    ("minecraft:white_bed", 1),
    ("minecraft:white_bundle", 1),
    ("minecraft:white_harness", 1),
    ("minecraft:white_shulker_box", 1),
    ("minecraft:wolf_armor", 1),
    ("minecraft:wooden_axe", 1),
    ("minecraft:wooden_hoe", 1),
    ("minecraft:wooden_pickaxe", 1),
    ("minecraft:wooden_shovel", 1),
    ("minecraft:wooden_spear", 1),
    ("minecraft:wooden_sword", 1),
    ("minecraft:writable_book", 1),
    ("minecraft:written_book", 16),
    ("minecraft:yellow_banner", 16),
    ("minecraft:yellow_bed", 1),
    ("minecraft:yellow_bundle", 1),
    ("minecraft:yellow_harness", 1),
    ("minecraft:yellow_shulker_box", 1),
];

/// `ItemStack.getMaxStackSize`, for the collector merge below.
pub fn item_max_stack(item: &str) -> i32 {
    match ITEM_MAX_STACK.binary_search_by(|(n, _)| (*n).cmp(item)) {
        Ok(i) => ITEM_MAX_STACK[i].1,
        Err(_) => 64,
    }
}

/// The `HashSet<BlockPos>` `calculateExplodedPositions` collects into, emulated exactly:
/// `Vec3i.hashCode` is `(y + z*31)*31 + x` (wrapping i32), the HashMap spread is `h ^ (h >>> 16)`,
/// the table starts at capacity 16 with threshold 12 (load 0.75) and doubles on `size >
/// threshold`, each resize splitting every bin by `hash & oldCap` while preserving order, and
/// iteration walks buckets in order, each bin in insertion order. Appending to a bin that already
/// holds eight nodes calls `treeifyBin` (`binCount >= TREEIFY_THRESHOLD - 1`), which below
/// capacity 64 resizes instead — probed against the jar's own HashMap: the ninth entry to a bin
/// at capacity 16 doubles the table, order preserved. At capacity 64 and above the jar treeifies
/// and `moveRootToFront` reorders the bin by its red-black root; that reorder is not reproduced
/// here (the march's own sets top out at five to a bin), and the plain bin keeps insertion order
/// rather than panicking, so a set that reached one misorders its destruction instead of
/// aborting the run.
pub struct JavaPosSet {
    bins: Vec<Vec<(u32, BlockPos)>>,
    len: usize,
    threshold: usize,
}

impl JavaPosSet {
    pub fn new() -> Self {
        Self { bins: Vec::new(), len: 0, threshold: 0 }
    }

    /// The spread hash of a cell: `Vec3i.hashCode` then the HashMap spread.
    fn spread(pos: BlockPos) -> u32 {
        let h = pos[1]
            .wrapping_add(pos[2].wrapping_mul(31))
            .wrapping_mul(31)
            .wrapping_add(pos[0]);
        (h as u32) ^ ((h as u32) >> 16)
    }

    /// `HashMap.putVal` for a present key: no-op on a duplicate, else append to the bin's tail,
    /// resize when the append made the bin nine deep at a capacity below 64 (the jar's
    /// `treeifyBin` resize), then grow past the threshold.
    pub fn add(&mut self, pos: BlockPos) {
        let spread = Self::spread(pos);
        if self.bins.is_empty() {
            self.bins = vec![Vec::new(); 16];
            self.threshold = 12;
        }
        let cap = self.bins.len();
        let idx = (spread as usize) & (cap - 1);
        if self.bins[idx].iter().any(|&(h, p)| h == spread && p == pos) {
            return;
        }
        self.bins[idx].push((spread, pos));
        if self.bins[idx].len() >= 9 && cap < 64 {
            self.resize();
        }
        self.len += 1;
        if self.len > self.threshold {
            self.resize();
        }
    }

    /// `HashMap.resize`: double the capacity and threshold, splitting each bin by `hash & oldCap`
    /// into the same bucket and the one `oldCap` above it, order preserved.
    fn resize(&mut self) {
        let old_cap = self.bins.len();
        let new_cap = if old_cap == 0 { 16 } else { old_cap * 2 };
        let new_threshold = if old_cap == 0 { 12 } else { self.threshold * 2 };
        let mut bins: Vec<Vec<(u32, BlockPos)>> = vec![Vec::new(); new_cap];
        for bin in &self.bins {
            for &(h, p) in bin {
                bins[(h as usize) & (new_cap - 1)].push((h, p));
            }
        }
        self.bins = bins;
        self.threshold = new_threshold;
    }

    /// The set in iteration order — bucket by bucket, each bin in insertion order.
    pub fn into_vec(self) -> Vec<BlockPos> {
        self.bins.into_iter().flatten().map(|(_, p)| p).collect()
    }
}

/// `ServerExplosion.calculateExplodedPositions @268-424`: the 16x16x16 rays, the shell only
/// (any index 0 or 15), each direction built in f32 — `(i / 15.0f * 2.0f - 1.0f)` — widened to
/// f64 and normalized there. Each ray draws its budget `f = radius * (0.7f + nextFloat * 0.6f)`
/// in f32, then marches from the centre while `f > 0`: the cell holding the position pays
/// `(resistance + 0.3f) * 0.3f` off `f` (air over no fluid pays nothing — the calculator's
/// `Optional` is empty), the cell is collected while `f > 0` after paying (`shouldBlockExplode`
/// is true for every calculator the law plays — the base one, and the entity-based one over a
/// primed TNT, whose `Entity` defaults both answer true), the position steps `dir * 0.3f` in f64,
/// and `f` loses `0.22500001f` (`0.3f * 0.75f`, folded). The set comes back in hash-bucket order.
pub fn exploded_positions(
    center: Vec3,
    radius: f32,
    rng: &mut math::JavaRandom,
    resistance_at: impl Fn(BlockPos) -> Option<f32>,
    in_bounds: impl Fn(BlockPos) -> bool,
) -> Vec<BlockPos> {
    let mut set = JavaPosSet::new();
    let step = 0.3f32 as f64;
    for i in 0..16i32 {
        for j in 0..16i32 {
            for k in 0..16i32 {
                if i != 0 && i != 15 && j != 0 && j != 15 && k != 0 && k != 15 {
                    continue;
                }
                let dx0 = (i as f32) / 15.0f32 * 2.0f32 - 1.0f32;
                let dy0 = (j as f32) / 15.0f32 * 2.0f32 - 1.0f32;
                let dz0 = (k as f32) / 15.0f32 * 2.0f32 - 1.0f32;
                let (mut dx, mut dy, mut dz) = (dx0 as f64, dy0 as f64, dz0 as f64);
                let d = (dx * dx + dy * dy + dz * dz).sqrt();
                dx /= d;
                dy /= d;
                dz /= d;
                let mut f = radius * (0.7f32 + rng.next_float() * 0.6f32);
                let (mut x, mut y, mut z) = (center.x, center.y, center.z);
                while f > 0.0f32 {
                    let pos = [math::floor(x), math::floor(y), math::floor(z)];
                    if !in_bounds(pos) {
                        break;
                    }
                    if let Some(r) = resistance_at(pos) {
                        f -= (r + 0.3f32) * 0.3f32;
                    }
                    if f > 0.0f32 {
                        set.add(pos);
                    }
                    x += dx * step;
                    y += dy * step;
                    z += dz * step;
                    f -= 0.22500001f32;
                }
            }
        }
    }
    set.into_vec()
}

/// `Util.shuffle`: Fisher-Yates from the end — for `j` from the size down to 2, swap the
/// `j - 1` cell with the `random.nextInt(j)` cell. `interactWithBlocks` shuffles the march's
/// list in place before destroying, so the destruction order is this draw's.
pub fn util_shuffle(list: &mut [BlockPos], rng: &mut math::JavaRandom) {
    for j in (2..=list.len()).rev() {
        let k = rng.next_int(j as i32) as usize;
        list.swap(k, j - 1);
    }
}

/// `ServerExplosion$StackCollector`: one collected drop — the cell it came from and the stack
/// merged into it. `interactWithBlocks` collects every destroyed cell's drops into these and pops
/// them after the loop, so a burst's items are born after its cells are gone.
pub struct StackCollector {
    pub pos: BlockPos,
    pub item: &'static str,
    pub count: i32,
}

/// `ServerExplosion.addOrAppendStack` with `StackCollector.tryMerge`: each collector in list
/// order tries the incoming stack — `ItemEntity.areMergable` (same item, the sum within the
/// item's max stack size) then `ItemEntity.merge(stack, stack, 16)`, which moves
/// `min(min(maxStackSize, 16) - held, incoming)` — and a stack no collector empties starts a new
/// collector at its own cell. `MAX_DROPS_PER_COMBINED_STACK` is 16.
pub fn add_or_append_stack(
    collectors: &mut Vec<StackCollector>,
    pos: BlockPos,
    item: &'static str,
    count: i32,
) {
    let max_stack = item_max_stack(item);
    let mut count = count;
    for c in collectors.iter_mut() {
        if c.item == item && crate::items::are_mergable(c.count, count, max_stack, true) {
            let (grown, donor) = crate::items::stack_merge(c.count, count, max_stack, 16);
            c.count = grown;
            count = donor;
            if count == 0 {
                return;
            }
        }
    }
    collectors.push(StackCollector { pos, item, count });
}

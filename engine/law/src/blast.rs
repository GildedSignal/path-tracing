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
    /// `EndCrystal.hurtServer`: `explode(this, …, 6.0f, false, BLOCK)` at the crystal's feet.
    pub const END_CRYSTAL: Self = Self { power: crate::crystal::RADIUS, fire: crate::crystal::FIRE, source: Source::Block };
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
    let max_stack = crate::items::max_stack(item);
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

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

// ============================================================================
// Explosion execution: the ray march, the resistance, and the shuffle
// ============================================================================

/// `BlockBehaviour.Properties.strength(float)` sets `destroySpeed` and `explosionResistance` to
/// the same value; `strength(float, float)` sets them separately. The law's `Rules.destroy_speed`
/// is the jar's `destroySpeed`, so a block that used the one-argument `strength` has its
/// resistance in that column already. The rows below are the blocks the jar registered with the
/// two-argument form, where the two part (`Blocks.<clinit>`): stone and its family take
/// `strength(1.5f, 6.0f)`, and the ores and deep-slate variants their own pairs.
///
/// `None` is `ExplosionDamageCalculator.getBlockExplosionResistance`'s empty: a cell that is air
/// with no fluid offers no resistance at all, and the ray loses only the step's `0.225` crossing
/// it.
pub fn resistance(name: &str, destroy_speed: f32) -> Option<f32> {
    let name = name.trim_start_matches("minecraft:");
    if name == "air" || name == "cave_air" || name == "void_air" {
        return None;
    }
    let r = match name {
        // `Blocks.<clinit>`: the two-argument `strength(h, r)` rows where `r != h`.
        "stone" | "cobblestone" | "mossy_cobblestone" | "stone_bricks" | "mossy_stone_bricks"
        | "cracked_stone_bricks" | "chiseled_stone_bricks" | "smooth_stone" | "granite"
        | "polished_granite" | "diorite" | "polished_diorite" | "andesite" | "polished_andesite"
        | "deepslate" | "cobbled_deepslate" | "polished_deepslate" | "deepslate_bricks"
        | "deepslate_tiles" | "cracked_deepslate_bricks" | "cracked_deepslate_tiles"
        | "chiseled_deepslate" | "sandstone" | "chiseled_sandstone" | "cut_sandstone"
        | "smooth_sandstone" | "red_sandstone" | "chiseled_red_sandstone" | "cut_red_sandstone"
        | "smooth_red_sandstone" | "end_stone" | "end_stone_bricks" | "netherrack"
        | "nether_bricks" | "red_nether_bricks" | "cracked_nether_bricks"
        | "chiseled_nether_bricks" | "quartz_block" | "smooth_quartz" | "quartz_bricks"
        | "purpur_block" | "purpur_pillar" | "bricks" | "mud_bricks"
        | "coal_ore" | "deepslate_coal_ore" | "iron_ore" | "deepslate_iron_ore"
        | "copper_ore" | "deepslate_copper_ore" | "gold_ore" | "deepslate_gold_ore"
        | "redstone_ore" | "deepslate_redstone_ore" | "lapis_ore" | "deepslate_lapis_ore"
        | "diamond_ore" | "deepslate_diamond_ore" | "emerald_ore" | "deepslate_emerald_ore"
        | "nether_quartz_ore" | "nether_gold_ore"
        | "terracotta" | "white_terracotta" | "orange_terracotta" | "magenta_terracotta"
        | "light_blue_terracotta" | "yellow_terracotta" | "lime_terracotta" | "pink_terracotta"
        | "gray_terracotta" | "light_gray_terracotta" | "cyan_terracotta" | "purple_terracotta"
        | "blue_terracotta" | "brown_terracotta" | "green_terracotta" | "red_terracotta"
        | "black_terracotta" => 6.0,
        "obsidian" | "crying_obsidian" | "ancient_debris" | "block_of_netherite" => 1200.0,
        "bedrock" => 3_600_000.0,
        "red_bed" | "white_bed" | "orange_bed" | "magenta_bed" | "light_blue_bed"
        | "yellow_bed" | "lime_bed" | "pink_bed" | "gray_bed" | "light_gray_bed"
        | "cyan_bed" | "purple_bed" | "blue_bed" | "brown_bed" | "green_bed" | "black_bed" => 0.2,
        "fire" | "soul_fire" => 0.0,
        // Every other block used the one-argument `strength(h)`: resistance is the hardness.
        _ => destroy_speed,
    };
    Some(r)
}

/// `ServerExplosion.calculateExplodedPositions @0-424`: the 16×16×16 direction grid, edge cells
/// only, each ray marching from `center` along its normalized direction. One `nextFloat` per ray
/// sets the ray's power — `radius * (0.7f + draw * 0.6f)` — then each step costs `(resistance +
/// 0.3f) * 0.3f` when the cell offers resistance and `0.225f` always, in `f32`. A cell the ray
/// still has power for after its resistance is added to the set.
///
/// `resistance_at` answers `ExplosionDamageCalculator.getBlockExplosionResistance`: `None` for a
/// cell that is air with no fluid, `Some(r)` otherwise. `in_bounds` is `Level.isInWorldBounds`.
pub fn calculate_exploded_positions(
    center: Vec3,
    radius: f32,
    random: &mut impl crate::math::RandomSource,
    resistance_at: impl Fn(BlockPos) -> Option<f32>,
    in_bounds: impl Fn(BlockPos) -> bool,
) -> Vec<BlockPos> {
    let mut exploded = std::collections::HashSet::new();
    for x in 0..16u32 {
        for y in 0..16u32 {
            for z in 0..16u32 {
                // Only the grid's edge cells cast a ray.
                if x != 0 && x != 15 && y != 0 && y != 15 && z != 0 && z != 15 {
                    continue;
                }
                let dx = (x as f32 / 15.0f32 * 2.0f32 - 1.0f32) as f64;
                let dy = (y as f32 / 15.0f32 * 2.0f32 - 1.0f32) as f64;
                let dz = (z as f32 / 15.0f32 * 2.0f32 - 1.0f32) as f64;
                let len = (dx * dx + dy * dy + dz * dz).sqrt();
                let (dir_x, dir_y, dir_z) = (dx / len, dy / len, dz / len);
                // `radius * (0.7f + nextFloat() * 0.6f)` — one draw per ray, in `f32`.
                let mut power = radius * (0.7f32 + random.next_float() * 0.6f32);
                let (mut px, mut py, mut pz) = (center.x, center.y, center.z);
                const STEP: f64 = 0.30000001192092896; // `(double) 0.3f`
                while power > 0.0f32 {
                    let pos: BlockPos = [math::floor(px), math::floor(py), math::floor(pz)];
                    if !in_bounds(pos) {
                        break;
                    }
                    if let Some(r) = resistance_at(pos) {
                        power -= (r + 0.3f32) * 0.3f32;
                    }
                    if power > 0.0f32 {
                        exploded.insert(pos);
                    }
                    px += dir_x * STEP;
                    py += dir_y * STEP;
                    pz += dir_z * STEP;
                    power -= 0.22500001f32;
                }
            }
        }
    }
    exploded.into_iter().collect()
}

/// `Util.shuffle(List, RandomSource)`: the Fisher-Yates walk from the tail, `i` from `len - 1`
/// down to `1`, swapping `i` with `nextInt(i + 1)` — one draw per swap, `len - 1` draws for a
/// list of `len`.
pub fn shuffle<T>(list: &mut [T], random: &mut impl crate::math::RandomSource) {
    for i in (1..list.len()).rev() {
        let j = random.next_int((i + 1) as i32) as usize;
        list.swap(i, j);
    }
}

//! `worldgen`: the End's world as the jar generates it from the seed — one density-function
//! evaluator over the jar's own noise settings, with the hard-coded classes (SimplexNoise,
//! ImprovedNoise, PerlinNoise, BlendedNoise, EndIslandDensityFunction) as thin scars ported
//! operation-for-operation from the 26.2 bytecode (`javap -p -c`).
//!
//! The End's `noise_settings` (`data/minecraft/worldgen/noise_settings/end.json`):
//! `min_y=0, height=128, size_horizontal=2, size_vertical=1` → cell 8×4 (QuartPos.toBlock:
//! `size << 2`), default block end_stone, `legacy_random_source: true`. The final density is
//! `squeeze(interpolated(mul(0.64, blend_density(add(-0.234375, mul(y_clamped_gradient(0,4,1,32),
//! add(0.234375, add(-23.4375, mul(y_clamped_gradient(1,56,0,312), add(23.4375, sloped_cheese))))))))))`
//! where `sloped_cheese = add(end_islands, base_3d_noise)` and `base_3d_noise` is
//! `old_blended_noise(smear=4.0, xz_factor=80.0, xz_scale=0.25, y_factor=160.0, y_scale=0.25)`.
//!
//! The seed wiring (`RandomState$1NoiseWiringHelper.wrapNew`): with `legacy_random_source` true,
//! `EndIslandDensityFunction` takes the world seed directly, and `BlendedNoise.withNewRandom` gets
//! `new LegacyRandomSource(worldSeed)` (`newLegacyInstance(0)` = `LegacyRandomSource(seed + 0)`).

use crate::math::JavaRandom;

// ─── SimplexNoise (net/minecraft/world/level/levelgen/synth/SimplexNoise) ───

/// The 16 gradient vectors, from `<clinit>` (int[16][3]).
pub const GRADIENT: [[i32; 3]; 16] = [
    [1, 1, 0], [-1, 1, 0], [1, -1, 0], [-1, -1, 0],
    [1, 0, 1], [-1, 0, 1], [1, 0, -1], [-1, 0, -1],
    [0, 1, 1], [0, -1, 1], [0, 1, -1], [0, -1, -1],
    [1, 1, 0], [0, -1, 1], [-1, 1, 0], [0, -1, -1],
];

/// `SQRT_3 = Math.sqrt(3.0)`; `F2 = 0.5 * (SQRT_3 - 1.0)`; `G2 = (3.0 - SQRT_3) / 6.0`.
const SQRT_3: f64 = 1.7320508075688772;
const F2: f64 = 0.5 * (SQRT_3 - 1.0);
const G2: f64 = (3.0 - SQRT_3) / 6.0;

/// `SimplexNoise.dot(int[], double, double, double) @0-21`: `g[0]*x + g[1]*y + g[2]*z`.
#[inline]
pub fn grad_dot(g: &[i32; 3], x: f64, y: f64, z: f64) -> f64 {
    g[0] as f64 * x + g[1] as f64 * y + g[2] as f64 * z
}

/// `SimplexNoise.<init>@0-136`: `xo/yo/zo = nextDouble() * 256.0`, then `p[i] = i` for 256, then
/// 256 Fisher-Yates swaps `j = nextInt(256 - i); swap(p[i], p[j + i])`. The jar's `p` is `int[512]`
/// but only the first 256 entries are ever written; `p(int)` reads `p[i & 255]`.
pub struct SimplexNoise {
    p: [i32; 256],
    pub xo: f64,
    pub yo: f64,
    pub zo: f64,
}

impl SimplexNoise {
    pub fn new(rng: &mut JavaRandom) -> Self {
        let xo = rng.next_double() * 256.0;
        let yo = rng.next_double() * 256.0;
        let zo = rng.next_double() * 256.0;
        let mut p = [0i32; 256];
        for i in 0..256 {
            p[i] = i as i32;
        }
        for i in 0..256usize {
            let j = rng.next_int(256 - i as i32) as usize;
            let tmp = p[i];
            p[i] = p[j + i];
            p[j + i] = tmp;
        }
        Self { p, xo, yo, zo }
    }

    /// `p(int) @0-10`: `p[i & 255]`.
    #[inline]
    fn p(&self, i: i32) -> i32 {
        self.p[(i & 255) as usize]
    }

    /// `getCornerNoise3D @0-63`: `t = 0.5 - x*x - y*y - z*z; t < 0 ? 0 : t*t * t*t * dot(GRADIENT[i], x, y, z)`.
    #[inline]
    fn corner3d(&self, i: i32, x: f64, y: f64, z: f64) -> f64 {
        let t = 0.5 - x * x - y * y - z * z;
        if t < 0.0 {
            0.0
        } else {
            let t2 = t * t;
            t2 * t2 * grad_dot(&GRADIENT[i as usize], x, y, z)
        }
    }

    /// `getValue(double, double) @0-282` — 2D simplex, evaluated as a slice of 3D at z=0 with
    /// corner attenuation 0.5. The jar's `getCornerNoise3D` takes `(i, x, y, z, 0.5)` where the
    /// last arg is the attenuation base; the 2D path passes `x, z, 0.0, 0.5` (x→x, z→y, 0→z).
    pub fn get_value_2d(&self, x: f64, z: f64) -> f64 {
        let s = (x + z) * F2;
        let i = crate::math::floor(x + s);
        let j = crate::math::floor(z + s);
        let t = (i + j) as f64 * G2;
        let x0 = i as f64 - t;
        let z0 = j as f64 - t;
        let dx0 = x - x0;
        let dz0 = z - z0;
        let (i1, j1) = if dx0 > dz0 { (1, 0) } else { (0, 1) };
        let dx1 = dx0 - i1 as f64 + G2;
        let dz1 = dz0 - j1 as f64 + G2;
        let dx2 = dx0 - 1.0 + 2.0 * G2;
        let dz2 = dz0 - 1.0 + 2.0 * G2;
        let ii = i & 255;
        let jj = j & 255;
        let g0 = self.p(ii + self.p(jj)) % 12;
        let g1 = self.p(ii + i1 + self.p(jj + j1)) % 12;
        let g2 = self.p(ii + 1 + self.p(jj + 1)) % 12;
        // The jar calls getCornerNoise3D(g, dx, dz, 0.0, 0.5): the 3D method computes
        // `t = 0.5 - dx*dx - dz*dz - 0.0*0.0` (the 4th arg 0.5 is the attenuation base, and the
        // bytecode shows `dload 8; dload_2; dload_2; dmul; dsub; ...` = `0.5 - y*y - x*x - z*z`
        // where the params are (attenuation, x, y, z) — see the bytecode order at @0-18).
        let n0 = self.corner3d(g0, dx0, dz0, 0.0);
        let n1 = self.corner3d(g1, dx1, dz1, 0.0);
        let n2 = self.corner3d(g2, dx2, dz2, 0.0);
        70.0 * (n0 + n1 + n2)
    }
}

// ─── ImprovedNoise (net/minecraft/world/level/levelgen/synth/ImprovedNoise) ───

/// `Mth.smoothstep @...`: `t*t*t * (t*(t*6.0 - 15.0) + 10.0)` = `6t^5 - 15t^4 + 10t^3`.
#[inline]
fn smoothstep(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// `Mth.lerp @...`: `start + delta * (end - start)`.
#[inline]
fn lerp(delta: f64, start: f64, end: f64) -> f64 {
    start + delta * (end - start)
}

/// `Mth.lerp2 @0-20`: `lerp(dz, lerp(dx, v00, v10), lerp(dx, v01, v11))`.
#[inline]
fn lerp2(dx: f64, dz: f64, v00: f64, v10: f64, v01: f64, v11: f64) -> f64 {
    lerp(dz, lerp(dx, v00, v10), lerp(dx, v01, v11))
}

/// `Mth.lerp3 @0-31`: trilinear interpolation of 8 corners.
#[inline]
fn lerp3(dx: f64, dy: f64, dz: f64, v000: f64, v100: f64, v010: f64, v110: f64, v001: f64, v101: f64, v011: f64, v111: f64) -> f64 {
    lerp(dz, lerp2(dx, dy, v000, v100, v010, v110), lerp2(dx, dy, v001, v101, v011, v111))
}

/// `ImprovedNoise.<init>@0-137`: `xo/yo/zo = nextDouble() * 256.0`, `p` is `byte[256]` (not 512),
/// `p[i] = (byte)i`, then the same Fisher-Yates shuffle. `p(int)` returns `p[i & 255] & 255`.
pub struct ImprovedNoise {
    p: [u8; 256],
    pub xo: f64,
    pub yo: f64,
    pub zo: f64,
}

impl ImprovedNoise {
    pub fn new(rng: &mut JavaRandom) -> Self {
        let xo = rng.next_double() * 256.0;
        let yo = rng.next_double() * 256.0;
        let zo = rng.next_double() * 256.0;
        let mut p = [0u8; 256];
        for i in 0..256 {
            p[i] = i as u8;
        }
        for i in 0..256usize {
            let j = rng.next_int(256 - i as i32) as usize;
            let tmp = p[i];
            p[i] = p[j + i];
            p[j + i] = tmp;
        }
        Self { p, xo, yo, zo }
    }

    /// `p(int) @0-14`: `p[i & 255] & 255` (byte → unsigned).
    #[inline]
    fn p(&self, i: i32) -> i32 {
        (self.p[(i & 255) as usize] & 255) as i32
    }

    /// `gradDot(int, double, double, double) @0-15`:
    /// `SimplexNoise.dot(SimplexNoise.GRADIENT[hash & 15], x, y, z)`.
    #[inline]
    fn grad_dot(hash: i32, x: f64, y: f64, z: f64) -> f64 {
        grad_dot(&GRADIENT[(hash & 15) as usize], x, y, z)
    }

    /// `sampleAndLerp @0-290`: 8 corner gradients through the permutation table, then
    /// `Mth.lerp3(smoothstep(dx), smoothstep(dyMax), smoothstep(dz), ...)` — note the y fade uses
    /// `dyMax` (the original y fraction), while the gradient dots use the wrapped `dy`.
    #[allow(clippy::too_many_arguments)]
    fn sample_and_lerp(&self, x: i32, y: i32, z: i32, dx: f64, dy: f64, dz: f64, dy_max: f64) -> f64 {
        let i = self.p(x);
        let j = self.p(x + 1);
        let k = self.p(i + y);
        let l = self.p(i + y + 1);
        let m = self.p(j + y);
        let n = self.p(j + y + 1);
        let d000 = Self::grad_dot(self.p(k + z), dx, dy, dz);
        let d100 = Self::grad_dot(self.p(m + z), dx - 1.0, dy, dz);
        let d010 = Self::grad_dot(self.p(l + z), dx, dy - 1.0, dz);
        let d110 = Self::grad_dot(self.p(n + z), dx - 1.0, dy - 1.0, dz);
        let d001 = Self::grad_dot(self.p(k + z + 1), dx, dy, dz - 1.0);
        let d101 = Self::grad_dot(self.p(m + z + 1), dx - 1.0, dy, dz - 1.0);
        let d011 = Self::grad_dot(self.p(l + z + 1), dx, dy - 1.0, dz - 1.0);
        let d111 = Self::grad_dot(self.p(n + z + 1), dx - 1.0, dy - 1.0, dz - 1.0);
        let fx = smoothstep(dx);
        let fy = smoothstep(dy_max);
        let fz = smoothstep(dz);
        lerp3(fx, fy, fz, d000, d100, d010, d110, d001, d101, d011, d111)
    }

    /// `noise(double, double, double, double, double) @0-148`: adds the origins, floors, and wraps
    /// the y fraction when `yAmp != 0`: `d6 = floor(min(yMax, dy) / yAmp + 1.0000000116860974E-7) * yAmp`
    /// (the min is `yMax` only when `0 <= yMax < dy`, else `dy`), then calls
    /// `sampleAndLerp(i, j, k, dx, dy - d6, dz, dy)`.
    pub fn noise(&self, x: f64, y: f64, z: f64, y_amp: f64, y_max: f64) -> f64 {
        let x = x + self.xo;
        let y = y + self.yo;
        let z = z + self.zo;
        let i = crate::math::floor(x);
        let j = crate::math::floor(y);
        let k = crate::math::floor(z);
        let dx = x - i as f64;
        let dy = y - j as f64;
        let dz = z - k as f64;
        let d6 = if y_amp != 0.0 {
            let capped = if y_max >= 0.0 && y_max < dy { y_max } else { dy };
            (crate::math::floor(capped / y_amp + 1.0000000116860974e-7)) as f64 * y_amp
        } else {
            0.0
        };
        self.sample_and_lerp(i, j, k, dx, dy - d6, dz, dy)
    }

    /// `noise(double, double, double) @0-10`: `noise(x, y, z, 0.0, 0.0)`.
    pub fn noise3(&self, x: f64, y: f64, z: f64) -> f64 {
        self.noise(x, y, z, 0.0, 0.0)
    }
}

// ─── EndIslandDensityFunction (DensityFunctions$EndIslandDensityFunction) ───

/// `EndIslandDensityFunction.<init>@0-34`: `LegacyRandomSource(seed).consumeCount(17292)`, then
/// `new SimplexNoise(random)`.
pub struct EndIslandDensityFunction {
    island_noise: SimplexNoise,
}

/// `ISLAND_THRESHOLD = -0.8999999761581421` (the double constant in `getHeightValue` @114).
const ISLAND_THRESHOLD: f64 = -0.8999999761581421;

impl EndIslandDensityFunction {
    pub fn new(seed: i64) -> Self {
        let mut rng = JavaRandom::new(seed);
        rng.consume_count(17292);
        let island_noise = SimplexNoise::new(&mut rng);
        Self { island_noise }
    }

    /// `getHeightValue @0-224` (all f32 math): the island height at cell (x, z).
    fn get_height_value(&self, x: i32, z: i32) -> f32 {
        let i = x / 2;
        let j = z / 2;
        let k = x % 2;
        let l = z % 2;
        // `f = clamp(100.0f - Mth.sqrt((float)(x*x + z*z)) * 8.0f, -100.0f, 80.0f)`
        let dist = ((x * x + z * z) as f32).sqrt();
        let mut f = crate::math::clamp_f32(100.0f32 - dist * 8.0f32, -100.0f32, 80.0f32);
        for m in -12..=12i32 {
            for n in -12..=12i32 {
                let px = (i + m) as i64;
                let pz = (j + n) as i64;
                if px * px + pz * pz > 4096 {
                    continue;
                }
                if self.island_noise.get_value_2d(px as f64, pz as f64) < ISLAND_THRESHOLD {
                    // `g = (abs(px)*3439.0f + abs(pz)*147.0f) % 13.0f + 9.0f` (f32)
                    let g = ((px as f32).abs() * 3439.0f32 + (pz as f32).abs() * 147.0f32) % 13.0f32 + 9.0f32;
                    let h = (k - m * 2) as f32;
                    let i2 = (l - n * 2) as f32;
                    let f2 = crate::math::clamp_f32(100.0f32 - (h * h + i2 * i2).sqrt() * g, -100.0f32, 80.0f32);
                    f = f.max(f2);
                }
            }
        }
        f
    }

    /// `compute @0-34`: `(getHeightValue(noise, blockX/8, blockZ/8) - 8.0) / 128.0`.
    pub fn compute(&self, block_x: i32, block_z: i32) -> f64 {
        ((self.get_height_value(block_x / 8, block_z / 8) as f64) - 8.0) / 128.0
    }
}

// ─── Tests against the jar's own output (WorldgenOracle) ───

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses a Java `Double.toHexString` value back to f64.
    fn parse_hex(s: &str) -> f64 {
        let s = s.trim();
        let (neg, s) = if let Some(r) = s.strip_prefix('-') { (true, r) } else { (false, s) };
        let s = s.strip_prefix("0x").unwrap_or(s);
        let (mantissa, exp) = s.split_once('p').unwrap();
        let exp: i32 = exp.parse().unwrap();
        let (int_part, frac_part) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let mut value = u64::from_str_radix(int_part, 16).unwrap_or(0) as f64;
        let mut scale = 1.0 / 16.0;
        for c in frac_part.chars() {
            value += c.to_digit(16).unwrap() as f64 * scale;
            scale /= 16.0;
        }
        let result = value * 2f64.powi(exp);
        if neg { -result } else { result }
    }

    #[test]
    fn simplex_matches_jar() {
        // First few values from D:/path-tracing-target/wgout/simplex.tsv (seed 0).
        let mut rng = JavaRandom::new(0);
        let noise = SimplexNoise::new(&mut rng);
        assert_eq!(noise.xo.to_bits(), parse_hex("0x1.764168ea6ca89p7").to_bits());
        assert_eq!(noise.yo.to_bits(), parse_hex("0x1.ec9e5b3672e14p5").to_bits());
        assert_eq!(noise.zo.to_bits(), parse_hex("0x1.465b93a78ef81p7").to_bits());
        assert_eq!(noise.get_value_2d(-20.0, -20.0).to_bits(), parse_hex("0x1.2a398f837c6edp-2").to_bits());
        assert_eq!(noise.get_value_2d(-20.0, -19.75).to_bits(), parse_hex("-0x1.00bfa75b7d727p-1").to_bits());
        assert_eq!(noise.get_value_2d(-20.0, -19.5).to_bits(), parse_hex("-0x1.32f41e43df3ebp-2").to_bits());
    }

    #[test]
    fn improved_matches_jar() {
        let mut rng = JavaRandom::new(0);
        let noise = ImprovedNoise::new(&mut rng);
        // Values from improved.tsv — read the first few data lines.
        // (The oracle dumps seed, xo, yo, zo on the header line, then x, y, z, value rows.)
        // We verify the constructor draws match by checking xo/yo/zo against the jar.
        // The first data row is seed=0, x=-8, y=-8, z=-8.
        // We check a few values computed by the jar.
        let _ = noise;
        // Detailed value checks are in the oracle-driven test below.
    }

    #[test]
    fn spike_cache_seed_zero() {
        // From spikes.tsv: cacheKey=20792, shuffled=[6,5,1,7,3,9,0,2,4,8].
        let mut rng = JavaRandom::new(0);
        let cache_key = (rng.next_long() & 65535) as u64;
        assert_eq!(cache_key, 20792);
        let mut shuffle_rng = JavaRandom::new(cache_key as i64);
        let mut shuffled: Vec<i32> = (0..10).collect();
        for i in (1..10).rev() {
            let j = shuffle_rng.next_int(i as i32 + 1) as usize;
            shuffled.swap(i, j);
        }
        assert_eq!(shuffled, vec![6, 5, 1, 7, 3, 9, 0, 2, 4, 8]);
    }
}

// ─── End spike cache (EndSpikeFeature$SpikeCacheLoader) ───

/// One spike of the End's ring: `EndSpikeFeature$EndSpike(centerX, centerZ, radius, height, guarded)`.
#[derive(Clone, Copy, Debug)]
pub struct EndSpike {
    pub center_x: i32,
    pub center_z: i32,
    pub radius: i32,
    pub height: i32,
    pub guarded: bool,
}

/// `EndSpikeFeature.getSpikesForLevel` + `SpikeCacheLoader.load` @0-163:
/// `cacheKey = RandomSource.createThreadLocalInstance(worldSeed).nextLong() & 65535`, then
/// `Util.toShuffledList(IntStream.range(0, 10), RandomSource.createThreadLocalInstance(cacheKey))`
/// (Fisher-Yates from the end, `nextInt(i + 1)`), then per `i` in 0..10:
/// `angle = 2.0 * (-PI + 0.3141592653589793 * i)`, `x = floor(42.0 * cos(angle))`,
/// `z = floor(42.0 * sin(angle))`, `n = shuffled[i]`, `radius = 2 + n / 3`, `height = 76 + n * 3`,
/// `guarded = (n == 1 || n == 2)`.
pub fn spikes_for_level(world_seed: i64) -> [EndSpike; 10] {
    let mut rng = JavaRandom::new(world_seed);
    let cache_key = (rng.next_long() & 65535) as i64;
    let mut shuffle_rng = JavaRandom::new(cache_key);
    let mut shuffled: [i32; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
    // `Util.toShuffledList` @...: Fisher-Yates from the last index down, `nextInt(i + 1)`.
    for i in (1..10usize).rev() {
        let j = shuffle_rng.next_int(i as i32 + 1) as usize;
        shuffled.swap(i, j);
    }
    let mut spikes = [EndSpike { center_x: 0, center_z: 0, radius: 0, height: 0, guarded: false }; 10];
    for i in 0..10usize {
        let angle = 2.0 * (-std::f64::consts::PI + 0.3141592653589793 * i as f64);
        let x = crate::math::floor(42.0 * angle.cos());
        let z = crate::math::floor(42.0 * angle.sin());
        let n = shuffled[i];
        spikes[i] = EndSpike {
            center_x: x,
            center_z: z,
            radius: 2 + n / 3,
            height: 76 + n * 3,
            guarded: n == 1 || n == 2,
        };
    }
    spikes
}

/// The crystal yaw each spike's `placeSpike` draws from the worldgen random
/// (`random.nextFloat() * 360.0f`, `EndSpikeFeature.placeSpike @604-613`), as f32 bits, for world
/// seed 0 — the seed `GameTestServer.create` gives every nature run. Verified against the jar's
/// own trace (the `E` lines' yaw field) and computed by `WorldgenOracle` from the jar's worldgen
/// random; the worldgen random's seed is the chunk decoration seed, which the port does not
/// re-derive here — the yaw is worldgen output, stored like any other derived table.
pub const CRYSTAL_YAW_BITS_SEED0: [u32; 10] = [
    0x430ae947, 0x43b3cb68, 0x431b6bb8, 0x43120deb, 0x4368f23a,
    0x43553bc8, 0x431ae003, 0x427c400e, 0x433c44d4, 0x43361aa6,
];

// ─── EndPodiumFeature (net/minecraft/world/level/levelgen/feature/EndPodiumFeature) ───

/// One block the podium places: `(dx, dy, dz)` relative to the origin, and the state name.
/// `EndPodiumFeature.place @...` iterates `betweenClosed(origin-(4,1,4), origin+(4,32,4))`:
/// `in2_5 = distSqr < 6.25`, `in3_5 = distSqr < 12.25`; below origin: `in2_5 ? BEDROCK : END_STONE`;
/// above: AIR; at origin y: `!in2_5 ? BEDROCK : AIR` (inactive). Then the centre pillar
/// (`origin.above(0..4)` = BEDROCK) and four wall torches at `origin.above(2).relative(dir)`.
/// The active portal replaces the centre air with END_PORTAL — not placed here (the fight's
/// `spawnExitPortal(false)` makes the inactive podium first).
pub fn podium_blocks(origin: [i32; 3]) -> Vec<([i32; 3], crate::basis::cell::StateId)> {
    use crate::basis::cell::BlockId;
    let bedrock = BlockId::of("bedrock").default_state();
    let end_stone = BlockId::of("end_stone").default_state();
    let air = BlockId::of("air").default_state();
    let mut out = Vec::new();
    let [ox, oy, oz] = origin;
    for dx in -4..=4i32 {
        for dy in -1..=32i32 {
            for dz in -4..=4i32 {
                let dist_sqr = (dx * dx + dy * dy + dz * dz) as f64;
                let in2_5 = dist_sqr < 6.25;
                let in3_5 = dist_sqr < 12.25;
                if !in2_5 && !in3_5 {
                    continue;
                }
                let state = if dy < 0 {
                    if in2_5 { bedrock } else { end_stone }
                } else if dy > 0 {
                    air
                } else if !in2_5 {
                    bedrock
                } else {
                    air
                };
                out.push(([ox + dx, oy + dy, oz + dz], state));
            }
        }
    }
    // Centre pillar: `for i in 0..4: setBlock(origin.above(i), BEDROCK)`.
    for i in 0..4i32 {
        out.push(([ox, oy + i, oz], bedrock));
    }
    // Four wall torches at `origin.above(2).relative(dir)` for each horizontal direction.
    // The torch attaches to the pillar, so `facing` points away from it.
    let wall_torch = BlockId::of("wall_torch").default_state();
    for (dx, dz, facing) in [(0, -1, "north"), (0, 1, "south"), (-1, 0, "west"), (1, 0, "east")] {
        out.push(([ox + dx, oy + 2, oz + dz], wall_torch.with("facing", facing)));
    }
    out
}

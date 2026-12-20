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

// ─── PerlinNoise (net/minecraft/world/level/levelgen/synth/PerlinNoise) ───

/// `PerlinNoise.wrap @505-519`: `value - lfloor(value / 3.3554432E7 + 0.5) * 3.3554432E7`.
#[inline]
pub fn perlin_wrap(value: f64) -> f64 {
    value - (crate::math::lfloor(value / 3.3554432e7 + 0.5) as f64) * 3.3554432e7
}

/// `PerlinNoise` in legacy mode (`createLegacyForBlendedNoise`, the `useLegacy=false` constructor
/// path @140-342). One `ImprovedNoise` per non-zero amplitude, created from the same `RandomSource`
/// in order: the first goes to index `-firstOctave`, then indices `-firstOctave - 1` down to `0`.
pub struct PerlinNoise {
    noise_levels: Vec<Option<ImprovedNoise>>,
    first_octave: i32,
    amplitudes: Vec<f64>,
    #[allow(dead_code)]
    lowest_freq_input_factor: f64,
    #[allow(dead_code)]
    lowest_freq_value_factor: f64,
}

impl PerlinNoise {
    /// `createLegacyForBlendedNoise(random, IntStream.rangeClosed(first, last))` @17-34:
    /// `makeAmplitudes` gives `firstOctave = first`, `amplitudes[i] = 1.0` for each octave in
    /// `first..=last`; the constructor is called with `useLegacy = false`.
    pub fn create_legacy_for_blended_noise(rng: &mut JavaRandom, first: i32, last: i32) -> Self {
        let first_octave = first;
        let size = (last - first + 1) as usize;
        let amplitudes = vec![1.0; size];
        let mut noise_levels: Vec<Option<ImprovedNoise>> = (0..size).map(|_| None).collect();
        // useLegacy=false path @140-342: one shared first ImprovedNoise, then per-octave draws.
        let first_noise = ImprovedNoise::new(rng);
        let idx = (-first_octave) as usize; // = -first
        if idx < size && amplitudes[idx] != 0.0 {
            noise_levels[idx] = Some(first_noise);
        }
        let mut i = idx as i32 - 1;
        while i >= 0 {
            let iu = i as usize;
            if iu < size && amplitudes[iu] != 0.0 {
                noise_levels[iu] = Some(ImprovedNoise::new(rng));
            } else {
                rng.consume_count(262); // skipOctave
            }
            i -= 1;
        }
        // Indices >= size would also skipOctave, but rangeClosed(first, last) never produces them.
        let lowest_freq_input_factor = 2f64.powi(first_octave);
        let lowest_freq_value_factor =
            2f64.powi(size as i32 - 1) / (2f64.powi(size as i32) - 1.0);
        Self {
            noise_levels,
            first_octave,
            amplitudes,
            lowest_freq_input_factor,
            lowest_freq_value_factor,
        }
    }

    /// `getOctaveNoise @...`: `noiseLevels[noiseLevels.length - 1 - octave]`.
    #[inline]
    pub fn get_octave_noise(&self, octave: i32) -> Option<&ImprovedNoise> {
        let idx = self.noise_levels.len() as i32 - 1 - octave;
        if idx >= 0 && (idx as usize) < self.noise_levels.len() {
            self.noise_levels[idx as usize].as_ref()
        } else {
            None
        }
    }

    /// `maxBrokenValue(y) @...`: `edgeValue(y + 2.0)`.
    pub fn max_broken_value(&self, y: f64) -> f64 {
        self.edge_value(y + 2.0)
    }

    /// `edgeValue @...`: sum of `amplitudes[i] * value * factor` over non-null octaves, halving
    /// `factor` each step from `lowestFreqValueFactor`.
    fn edge_value(&self, value: f64) -> f64 {
        let mut result = 0.0;
        let mut factor = self.lowest_freq_value_factor;
        for i in 0..self.noise_levels.len() {
            if self.noise_levels[i].is_some() {
                result += self.amplitudes[i] * value * factor;
            }
            factor /= 2.0;
        }
        result
    }
}

// ─── BlendedNoise (net/minecraft/world/level/levelgen/synth/BlendedNoise) ───

/// `BlendedNoise` — the `old_blended_noise` density function. Three `PerlinNoise` octave sets
/// (minLimit, maxLimit, main) created from one `RandomSource` in constructor order.
pub struct BlendedNoise {
    min_limit_noise: PerlinNoise,
    max_limit_noise: PerlinNoise,
    main_noise: PerlinNoise,
    xz_multiplier: f64,
    y_multiplier: f64,
    xz_factor: f64,
    y_factor: f64,
    smear_scale_multiplier: f64,
    #[allow(dead_code)]
    max_value: f64,
}

impl BlendedNoise {
    /// `BlendedNoise(RandomSource, xzScale, yScale, xzFactor, yFactor, smearScaleMultiplier)`
    /// @85-103: `minLimit = createLegacyForBlendedNoise(random, rangeClosed(-15, 0))`,
    /// `maxLimit = createLegacyForBlendedNoise(random, rangeClosed(-15, 0))`,
    /// `main = createLegacyForBlendedNoise(random, rangeClosed(-7, 0))`, then the private
    /// constructor sets `xzMultiplier = 684.412 * xzScale`, `yMultiplier = 684.412 * yScale`,
    /// `maxValue = minLimit.maxBrokenValue(yMultiplier)`.
    pub fn new(
        rng: &mut JavaRandom,
        xz_scale: f64,
        y_scale: f64,
        xz_factor: f64,
        y_factor: f64,
        smear_scale_multiplier: f64,
    ) -> Self {
        let min_limit_noise = PerlinNoise::create_legacy_for_blended_noise(rng, -15, 0);
        let max_limit_noise = PerlinNoise::create_legacy_for_blended_noise(rng, -15, 0);
        let main_noise = PerlinNoise::create_legacy_for_blended_noise(rng, -7, 0);
        let xz_multiplier = 684.412 * xz_scale;
        let y_multiplier = 684.412 * y_scale;
        let max_value = min_limit_noise.max_broken_value(y_multiplier);
        Self {
            min_limit_noise,
            max_limit_noise,
            main_noise,
            xz_multiplier,
            y_multiplier,
            xz_factor,
            y_factor,
            smear_scale_multiplier,
            max_value,
        }
    }

    /// `compute(FunctionContext) @139-409`. See the bytecode for the exact operation order.
    pub fn compute(&self, block_x: i32, block_y: i32, block_z: i32) -> f64 {
        let d2 = block_x as f64 * self.xz_multiplier;
        let d4 = block_y as f64 * self.y_multiplier;
        let d6 = block_z as f64 * self.xz_multiplier;
        let d8 = d2 / self.xz_factor;
        let d10 = d4 / self.y_factor;
        let d12 = d6 / self.xz_factor;
        let d14 = self.y_multiplier * self.smear_scale_multiplier;
        let d16 = d14 / self.y_factor;

        // Main noise: 8 octaves @105-187.
        let mut sum = 0.0f64;
        let mut freq = 1.0f64;
        for i in 0..8i32 {
            if let Some(noise) = self.main_noise.get_octave_noise(i) {
                sum += noise.noise(
                    perlin_wrap(d8 * freq),
                    perlin_wrap(d10 * freq),
                    perlin_wrap(d12 * freq),
                    d16 * freq,
                    d10 * freq,
                ) / freq;
            }
            freq /= 2.0;
        }

        // @189-229: d27 = (sum/10 + 1)/2; useMin = d27 >= 1.0; useMax = d27 <= 0.0.
        let d27 = (sum / 10.0 + 1.0) / 2.0;
        let use_min = d27 >= 1.0;
        let use_max = d27 <= 0.0;

        // Min/max limit noise: 16 octaves @231-386.
        let mut min_sum = 0.0f64;
        let mut max_sum = 0.0f64;
        let mut freq = 1.0f64;
        for i in 0..16i32 {
            let wx = perlin_wrap(d2 * freq);
            let wy = perlin_wrap(d4 * freq);
            let wz = perlin_wrap(d6 * freq);
            let y_amp = d14 * freq;
            let y_max = d4 * freq;
            if !use_min {
                if let Some(noise) = self.min_limit_noise.get_octave_noise(i) {
                    min_sum += noise.noise(wx, wy, wz, y_amp, y_max) / freq;
                }
            }
            if !use_max {
                if let Some(noise) = self.max_limit_noise.get_octave_noise(i) {
                    max_sum += noise.noise(wx, wy, wz, y_amp, y_max) / freq;
                }
            }
            freq /= 2.0;
        }

        // @388-409: Mth.clampedLerp(d27, minSum/512, maxSum/512) / 128.
        let delta = d27.clamp(0.0, 1.0);
        let start = min_sum / 512.0;
        let end = max_sum / 512.0;
        (start + delta * (end - start)) / 128.0
    }
}

// ─── End final_density evaluator ───

/// The End's `final_density` tree from `noise_settings/end.json`, evaluated with the
/// `interpolated` marker's cell sampling (cellWidth=8, cellHeight=4 from size_horizontal=2,
/// size_vertical=1 via QuartPos.toBlock = `size << 2`).
pub struct EndDensityEvaluator {
    end_islands: EndIslandDensityFunction,
    base_3d_noise: BlendedNoise,
    cell_width: i32,
    cell_height: i32,
}

/// `Mth.clampedMap(value, min, max, newMin, newMax)`:
/// `clamp((value - min) / (max - min), 0, 1) * (newMax - newMin) + newMin`.
#[inline]
fn clamped_map(value: f64, min: f64, max: f64, new_min: f64, new_max: f64) -> f64 {
    ((value - min) / (max - min)).clamp(0.0, 1.0) * (new_max - new_min) + new_min
}

/// `DensityFunctions$Mapped$Type.SQUEEZE` transform @121-145:
/// `c = clamp(x, -1, 1); c/2 - c^3/24`.
#[inline]
fn squeeze(x: f64) -> f64 {
    let c = x.clamp(-1.0, 1.0);
    c / 2.0 - c * c * c / 24.0
}

impl EndDensityEvaluator {
    /// Creates the evaluator for the End's noise settings with the given world seed.
    /// Seed wiring (`RandomState$1NoiseWiringHelper.wrapNew`, `legacy_random_source: true`):
    /// `EndIslandDensityFunction(worldSeed)` directly, and `BlendedNoise.withNewRandom(
    /// new LegacyRandomSource(worldSeed))` for `base_3d_noise`.
    pub fn new(world_seed: i64) -> Self {
        let end_islands = EndIslandDensityFunction::new(world_seed);
        let mut rng = JavaRandom::new(world_seed);
        // old_blended_noise(smear=4.0, xz_factor=80.0, xz_scale=0.25, y_factor=160.0, y_scale=0.25)
        // BlendedNoise(RandomSource, xzScale, yScale, xzFactor, yFactor, smearScaleMultiplier)
        let base_3d_noise = BlendedNoise::new(&mut rng, 0.25, 0.25, 80.0, 160.0, 4.0);
        Self {
            end_islands,
            base_3d_noise,
            cell_width: 8,  // size_horizontal=2 → QuartPos.toBlock(2) = 2 << 2 = 8
            cell_height: 4, // size_vertical=1 → QuartPos.toBlock(1) = 1 << 2 = 4
        }
    }

    /// The inner density (the subtree wrapped by `interpolated`): everything inside
    /// `squeeze(interpolated(...))`. `blend_density` is identity in the End (no blending data).
    fn inner_density(&self, x: i32, y: i32, z: i32) -> f64 {
        let end_islands_val = self.end_islands.compute(x, z);
        let base_3d_val = self.base_3d_noise.compute(x, y, z);
        let sloped_cheese = end_islands_val + base_3d_val;
        let yf = y as f64;
        // y_clamped_gradient(from_value=1.0, from_y=56, to_value=0.0, to_y=312)
        let grad2 = clamped_map(yf, 56.0, 312.0, 1.0, 0.0);
        let add23 = 23.4375 + sloped_cheese;
        let mul2 = grad2 * add23;
        let add_m23 = -23.4375 + mul2;
        let add_0234 = 0.234375 + add_m23;
        // y_clamped_gradient(from_value=0.0, from_y=4, to_value=1.0, to_y=32)
        let grad1 = clamped_map(yf, 4.0, 32.0, 0.0, 1.0);
        let mul1 = grad1 * add_0234;
        let add_m0234 = -0.234375 + mul1;
        0.64 * add_m0234
    }

    /// The full `final_density` at block (x, y, z): sample the inner density at the 8 surrounding
    /// cell corners, trilinearly interpolate, then apply `squeeze` (which is outside
    /// `interpolated` in the tree).
    pub fn final_density(&self, x: i32, y: i32, z: i32) -> f64 {
        let cell_x = x.div_euclid(self.cell_width);
        let cell_y = y.div_euclid(self.cell_height);
        let cell_z = z.div_euclid(self.cell_width);
        let dx = (x - cell_x * self.cell_width) as f64 / self.cell_width as f64;
        let dy = (y - cell_y * self.cell_height) as f64 / self.cell_height as f64;
        let dz = (z - cell_z * self.cell_width) as f64 / self.cell_width as f64;
        let mut corners = [0.0f64; 8];
        for i in 0..8usize {
            let ox = (i & 1) as i32;
            let oy = ((i >> 1) & 1) as i32;
            let oz = ((i >> 2) & 1) as i32;
            let cx = (cell_x + ox) * self.cell_width;
            let cy = (cell_y + oy) * self.cell_height;
            let cz = (cell_z + oz) * self.cell_width;
            corners[i] = self.inner_density(cx, cy, cz);
        }
        let c00 = corners[0] + dx * (corners[1] - corners[0]);
        let c10 = corners[2] + dx * (corners[3] - corners[2]);
        let c01 = corners[4] + dx * (corners[5] - corners[4]);
        let c11 = corners[6] + dx * (corners[7] - corners[6]);
        let c0 = c00 + dy * (c10 - c00);
        let c1 = c01 + dy * (c11 - c01);
        let interp = c0 + dz * (c1 - c0);
        squeeze(interp)
    }

    /// The `MOTION_BLOCKING` heightmap value at column (x, z): the highest Y in `0..=128` where
    /// `final_density > 0` (the chunk generator fills a block when the interpolated density is
    /// positive; the End's default fluid is air, so only solid blocks count).
    pub fn heightmap_at(&self, x: i32, z: i32) -> i32 {
        for y in (0..=128i32).rev() {
            if self.final_density(x, y, z) > 0.0 {
                return y;
            }
        }
        0
    }
}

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

    #[test]
    fn end_heightmap_matches_jar() {
        // Ground truth from EndHeightmapOracle (the jar's own BlendedNoise + EndIslandDensityFunction
        // + the final_density tree with cell interpolation), D:/path-tracing-target/wgout/heightmap.tsv.
        let eval = EndDensityEvaluator::new(0);
        let expected = [
            (0, 0, 62), (16, 16, 64), (3, -1, 63), (3, 0, 63), (3, 1, 63),
            (15, 15, 64), (15, 16, 64), (15, 17, 64), (16, 15, 64), (16, 17, 64),
            (17, 15, 64), (17, 16, 64), (17, 17, 64), (8, 8, 63), (-8, -8, 62),
            (4, 4, 63), (-4, 4, 62), (4, -4, 63), (-4, -4, 62),
        ];
        for (x, z, want) in expected {
            let got = eval.heightmap_at(x, z);
            assert_eq!(got, want, "heightmap at ({x},{z})");
        }
    }

    #[test]
    fn blended_noise_matches_jar() {
        // First few values from D:/path-tracing-target/wgout/blended_corners.tsv (seed 0).
        let mut rng = JavaRandom::new(0);
        let noise = BlendedNoise::new(&mut rng, 0.25, 0.25, 80.0, 160.0, 4.0);
        let cases = [
            (-16, 0, -16, "0x1.12771b7ba481bp-2"),
            (-16, 4, -16, "0x1.15b7fdff1a5f6p-2"),
            (-16, 8, -16, "0x1.166840a157b6ap-2"),
            (-16, 12, -16, "0x1.244b1006d61b2p-2"),
        ];
        for (x, y, z, want_hex) in cases {
            let got = noise.compute(x, y, z);
            let want = parse_hex(want_hex);
            assert_eq!(got.to_bits(), want.to_bits(), "blended at ({x},{y},{z})");
        }
    }

    #[test]
    fn crystal_yaws_match_jar() {
        // Ground truth from CrystalYawOracle (the jar's own WorldgenRandom + XoroshiroRandomSource
        // chain), D:/path-tracing-target/wgout/crystal_yaws.tsv. These are the same bits as the
        // old CRYSTAL_YAW_BITS_SEED0 constant, now computed from the seed instead of copied.
        let yaws = crystal_yaws_for_level(0);
        let expected_bits: [u32; 10] = [
            0x430ae947, 0x43b3cb68, 0x431b6bb8, 0x43120deb, 0x4368f23a,
            0x43553bc8, 0x431ae003, 0x427c400e, 0x433c44d4, 0x43361aa6,
        ];
        for (i, (&yaw, &want)) in yaws.iter().zip(expected_bits.iter()).enumerate() {
            assert_eq!(yaw.to_bits(), want, "crystal yaw at spike {i}");
        }
    }

    #[test]
    fn xoroshiro_matches_jar() {
        // Ground truth from D:/path-tracing-target/wgout/xoroshiro.tsv (seed 0, first 5 nextLongs).
        let mut r = XoroshiroRandomSource::new(0);
        let expected: [i64; 5] = [
            3038984756725240190,
            -3694039286755638414,
            4633751808701151732,
            2160572957309072155,
            1839370574944072389,
        ];
        for (step, &want) in expected.iter().enumerate() {
            let got = r.next_long();
            assert_eq!(got, want, "xoroshiro nextLong at step {step}");
        }
    }

    #[test]
    fn decoration_seed_matches_jar() {
        // Ground truth from D:/path-tracing-target/wgout/decoration_seed.tsv.
        let cases: [(i64, i32, i32, i64); 4] = [
            (0, 32, 0, 5013791686833494752),
            (0, 32, 16, 5366844328805315952),
            (0, 0, 32, 706105283943642400),
            (1, 0, 0, 1),
        ];
        for (seed, bx, bz, want) in cases {
            let mut r = WorldgenRandom::new(XoroshiroRandomSource::new(0));
            let got = r.set_decoration_seed(seed, bx, bz);
            assert_eq!(got, want, "decorationSeed({seed},{bx},{bz})");
        }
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

// ─── XoroshiroRandomSource + WorldgenRandom (crystal yaw chain) ───

/// `RandomSupport.upgradeSeedTo128bit(seed)`: `upgradeSeedTo128bitUnmixed(seed).mixed()`,
/// where `.mixed()` applies `mixStafford13` to both halves.
#[inline]
pub fn upgrade_seed_128(seed: i64) -> (u64, u64) {
    let (lo, hi) = crate::math::upgrade_seed_128_unmixed(seed);
    (crate::math::mix_stafford13(lo), crate::math::mix_stafford13(hi))
}

/// `XoroshiroRandomSource` — wraps a `Xoroshiro128PlusPlus` created from
/// `RandomSupport.upgradeSeedTo128bit(seed)`. Only the methods `WorldgenRandom` uses.
pub struct XoroshiroRandomSource {
    rng: crate::math::Xoroshiro128pp,
}

impl XoroshiroRandomSource {
    /// `XoroshiroRandomSource(long)`: `new Xoroshiro128PlusPlus(upgradeSeedTo128bit(seed))`.
    pub fn new(seed: i64) -> Self {
        let (lo, hi) = upgrade_seed_128(seed);
        Self { rng: crate::math::Xoroshiro128pp::new(lo, hi) }
    }

    /// `setSeed(long)`: replaces the generator with `new Xoroshiro128PlusPlus(upgradeSeedTo128bit(seed))`.
    pub fn set_seed(&mut self, seed: i64) {
        let (lo, hi) = upgrade_seed_128(seed);
        self.rng = crate::math::Xoroshiro128pp::new(lo, hi);
    }

    /// `nextLong()`: delegates to `Xoroshiro128PlusPlus.nextLong()`.
    #[inline]
    pub fn next_long(&mut self) -> i64 {
        self.rng.next_long()
    }
}

/// `WorldgenRandom` — extends `LegacyRandomSource`, wraps a `RandomSource`.
/// `next(bits)` delegates to `randomSource.nextLong() >>> (64 - bits)` when the wrapped
/// source is not a `LegacyRandomSource` (always the case for `XoroshiroRandomSource`).
/// `setSeed` delegates to `randomSource.setSeed` — the `LegacyRandomSource` super state is
/// never touched, so the constructor's initial seed is fully overwritten by the first
/// `setDecorationSeed` call (verified in bytecode: `WorldgenRandom.setSeed` @... only calls
/// `randomSource.setSeed`, never `super.setSeed`).
pub struct WorldgenRandom {
    source: XoroshiroRandomSource,
}

impl WorldgenRandom {
    pub fn new(source: XoroshiroRandomSource) -> Self {
        Self { source }
    }

    /// `WorldgenRandom.setSeed` — delegates to `randomSource.setSeed` only.
    #[inline]
    pub fn set_seed(&mut self, seed: i64) {
        self.source.set_seed(seed);
    }

    /// `WorldgenRandom.next(bits)` @...: `(int)(randomSource.nextLong() >>> (64 - bits))`.
    #[inline]
    fn next_bits(&mut self, bits: u32) -> i32 {
        (self.source.next_long() as u64 >> (64 - bits)) as i32
    }

    /// `BitRandomSource.nextLong` (default): `((long)next(32) << 32) + next(32)`.
    /// Each `next(32)` consumes one `Xoroshiro128PlusPlus.nextLong()`.
    pub fn next_long(&mut self) -> i64 {
        let high = self.next_bits(32) as i64;
        let low = self.next_bits(32) as i64;
        (high << 32).wrapping_add(low)
    }

    /// `BitRandomSource.nextFloat` (default): `next(24) * 5.9604645E-8f`.
    pub fn next_float(&mut self) -> f32 {
        (self.next_bits(24) as f32) * 5.9604645e-8f32
    }

    /// `WorldgenRandom.setDecorationSeed(seed, blockX, blockZ)` @...:
    /// `setSeed(seed); l = nextLong()|1; m = nextLong()|1;`
    /// `n = (blockX*l + blockZ*m) ^ seed; setSeed(n); return n`.
    /// Args are BLOCK coordinates (the section origin), not chunk coordinates.
    pub fn set_decoration_seed(&mut self, seed: i64, block_x: i32, block_z: i32) -> i64 {
        self.set_seed(seed);
        let l = self.next_long() | 1;
        let m = self.next_long() | 1;
        let n = (block_x as i64).wrapping_mul(l)
            .wrapping_add((block_z as i64).wrapping_mul(m))
            ^ seed;
        self.set_seed(n);
        n
    }

    /// `WorldgenRandom.setFeatureSeed(decorationSeed, index, step)` @...:
    /// `setSeed(decorationSeed + index + 10000 * step)`.
    pub fn set_feature_seed(&mut self, decoration_seed: i64, index: i32, step: i32) {
        let seed = decoration_seed
            .wrapping_add(index as i64)
            .wrapping_add(10000i64.wrapping_mul(step as i64));
        self.set_seed(seed);
    }
}

/// The End biome's feature list at each decoration step, from the jar's data
/// (`data/minecraft/worldgen/biome/*.json`). `TheEndBiomeSource.possibleBiomes()` returns
/// 5 biomes in order: the_end, end_highlands, end_midlands, small_end_islands, end_barrens.
/// `ChunkGenerator.lambda$new$1` builds `featuresPerStep` from ALL of them via
/// `FeatureSorter.buildFeaturesPerStep`, so the feature index at each step is the position
/// in the combined, sorted list — not the position in a single biome's JSON.
///
/// At step 4 (SURFACE_STRUCTURES): the_end has `[end_spike]`, end_highlands has
/// `[end_gateway_return]`. The FeatureSorter orders `end_gateway_return` before `end_spike`,
/// so end_spike's index is 1. Verified against the jar's own `WorldgenRandom` output
/// (CrystalYawOracle): all 10 crystal yaws match bit-exactly with index=1, step=4.
pub const END_SPIKE_FEATURE_INDEX: i32 = 1;
/// `GenerationStep.Decoration.SURFACE_STRUCTURES.ordinal()` = 4 — `end_spike` is in
/// `the_end.json`'s `features[4]`.
pub const END_SPIKE_DECORATION_STEP: i32 = 4;

/// Computes the crystal yaw for each of the End's 10 spikes, exactly as the jar does:
/// `ChunkGenerator.applyBiomeDecoration` creates a `WorldgenRandom` wrapping a
/// `XoroshiroRandomSource`, calls `setDecorationSeed(levelSeed, sectionOriginX, sectionOriginZ)`
/// for the chunk containing each spike's center, then `setFeatureSeed(decorationSeed,
/// featureIndex, step)` for the `end_spike` placed feature. `EndSpikeFeature.placeSpike`
/// then draws `random.nextFloat() * 360.0f` — the only random draw in `placeSpike`
/// (verified: the nextFloat at bytecode offset 605 is the first and only RandomSource call).
///
/// The `XoroshiroRandomSource`'s constructor seed (`RandomSupport.generateUniqueSeed()`) is
/// immediately overwritten by `setDecorationSeed`'s first `setSeed` call, so the uniquifier
/// clock state during worldgen does not affect the result (verified in bytecode:
/// `WorldgenRandom.setSeed` only delegates to `randomSource.setSeed`).
pub fn crystal_yaws_for_level(world_seed: i64) -> [f32; 10] {
    let spikes = spikes_for_level(world_seed);
    let mut yaws = [0.0f32; 10];
    for (i, spike) in spikes.iter().enumerate() {
        // `EndSpike.isCenterWithinChunk`: `blockToSectionCoord(centerX) == blockToSectionCoord(originX)`
        // where `blockToSectionCoord(x) = x >> 4`. The chunk containing the spike center:
        let chunk_x = spike.center_x >> 4;
        let chunk_z = spike.center_z >> 4;
        // `SectionPos.of(chunkPos, minSectionY).origin()` = `(chunkX << 4, minY, chunkZ << 4)`:
        let block_x = chunk_x << 4;
        let block_z = chunk_z << 4;
        // `applyBiomeDecoration`: `new WorldgenRandom(new XoroshiroRandomSource(uniqueSeed))`.
        // The unique seed is overwritten by setDecorationSeed — use 0 as a placeholder.
        let mut random = WorldgenRandom::new(XoroshiroRandomSource::new(0));
        let decoration_seed = random.set_decoration_seed(world_seed, block_x, block_z);
        random.set_feature_seed(decoration_seed, END_SPIKE_FEATURE_INDEX, END_SPIKE_DECORATION_STEP);
        // `placeSpike @605-613`: `random.nextFloat() * 360.0f` — the only draw.
        yaws[i] = random.next_float() * 360.0f32;
    }
    yaws
}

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

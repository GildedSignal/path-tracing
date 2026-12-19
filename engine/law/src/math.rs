const SIN: &[u8; 262144] = include_bytes!("sin.bin");
const SIN_SCALE: f64 = 10430.378350470453;

/// Raw 65,536-entry `f32` little-endian Mojang sine LUT bytes for GPU upload.
pub fn sin_table_bytes() -> &'static [u8; 262144] {
    SIN
}

/// The table walked `quarter` entries on: a sine is `0.0`, a cosine a quarter of its 65,536 turns.
#[inline(always)]
fn turn(value: f64, quarter: f64) -> f32 {
    table((((value * SIN_SCALE + quarter) as i64) & 65535) as usize)
}

// Mth.sin
#[inline(always)]
pub fn sin(value: f64) -> f32 { turn(value, 0.0) }

// Mth.cos
#[inline(always)]
pub fn cos(value: f64) -> f32 { turn(value, 16384.0) }

// Mth.lambda$static$0
#[inline(always)]
fn table(index: usize) -> f32 {
    let base = (index & 65535) * 4;
    f32::from_le_bytes([SIN[base], SIN[base + 1], SIN[base + 2], SIN[base + 3]])
}

// Mth.floor: `(int)` truncates toward zero and saturates as Java's does, so flooring then casting is
// the whole of the correction (the jar wraps at `i32::MIN`; no coordinate reaches it).
#[inline(always)]
pub fn floor(value: f64) -> i32 { value.floor() as i32 }

// Mth.lfloor
#[inline(always)]
pub fn lfloor(value: f64) -> i64 {
    value.floor() as i64
}

// Mth.ceil
#[inline(always)]
pub fn ceil(value: f64) -> i32 { value.ceil() as i32 }

// Mth.floor(float): f2d, Math.floor, d2i
#[inline(always)]
pub fn floor_f32(value: f32) -> i32 {
    floor(value as f64)
}

// Mth.lerp(DDD): start + delta * (end - start)
pub fn lerp(delta: f64, start: f64, end: f64) -> f64 {
    start + delta * (end - start)
}

// Mth.sqrt
pub fn sqrt(value: f32) -> f32 {
    (value as f64).sqrt() as f32
}

// Mth.equal
pub fn equal(a: f64, b: f64) -> bool {
    (b - a).abs() < 1.0e-5f32 as f64
}

// LivingEntity.computeModifiedFriction
pub fn modified_friction(friction: f32, modifier: f32) -> f32 {
    (1.0f32 - (1.0f32 - friction) * modifier).clamp(0.0, 1.0)
}

// Math.round
pub fn round(value: f32) -> i32 { floor((value as f64) + 0.5) }

// Mth.clamp(FFF): value < min ? min : Math.min(value, max)
pub fn clamp_f32(value: f32, min: f32, max: f32) -> f32 {
    if value < min { min } else { value.min(max) }
}

// Mth.wrapDegrees(F)
pub fn wrap_degrees(value: f32) -> f32 {
    let mut f = value % 360.0f32;
    if f >= 180.0f32 {
        f -= 360.0f32;
    }
    if f < -180.0f32 {
        f += 360.0f32;
    }
    f
}

pub(crate) fn sin_cos_degrees(angle: f32) -> (f32, f32) {
    let rad = (angle * 0.017453292f32) as f64;
    (sin(rad), cos(rad))
}

// Entity.calculateViewVector(FF), argument order (yaw, pitch)
pub fn calculate_view_vector(yaw: f32, pitch: f32) -> crate::Vec3 {
    let (sin_g, cos_g) = sin_cos_degrees(-yaw);
    let (sin_f, cos_f) = sin_cos_degrees(pitch);
    crate::Vec3::new((sin_g * cos_f) as f64, (-sin_f) as f64, (cos_g * cos_f) as f64)
}

/// `RandomSource`, the draws a rule takes: the interface the jar's rules call, whatever generator
/// answers. The law's generator is [`JavaRandom`]; a test that must make a gate fire on a chosen tick
/// writes its own answers, outside the law.
pub trait RandomSource {
    fn next_int(&mut self, bound: i32) -> i32;
    fn next_float(&mut self) -> f32;
    fn next_double(&mut self) -> f64;
    /// `RandomSource.triangle(double, double) @0-17`: `center + spread * (nextDouble - nextDouble)`,
    /// the first draw minus the second — the jar's own default method, so every generator answers it
    /// the same way and no caller spells the two draws by hand.
    fn triangle(&mut self, center: f64, spread: f64) -> f64 {
        let (a, b) = (self.next_double(), self.next_double());
        crate::basis::body::triangle(center, spread, [a, b])
    }
}

impl RandomSource for JavaRandom {
    fn next_int(&mut self, bound: i32) -> i32 { JavaRandom::next_int(self, bound) }
    fn next_float(&mut self) -> f32 { JavaRandom::next_float(self) }
    fn next_double(&mut self) -> f64 { JavaRandom::next_double(self) }
}

/// `RandomSource.create(long)` = `LegacyRandomSource` / `SingleThreadedRandomSource`: the 48-bit
/// java.util.Random LCG, `seed = (s ^ 0x5DEECE66D) & (2^48 - 1)`, `next(bits) = seed' >>> (48 - bits)`,
/// with `MarsagliaPolarGaussian` for gaussians.
#[derive(Clone, Copy, Debug)]
pub struct JavaRandom {
    seed: u64,
    next_gaussian: f64,
    has_gaussian: bool,
}
impl PartialEq for JavaRandom {
    fn eq(&self, other: &Self) -> bool {
        self.seed == other.seed
            && self.has_gaussian == other.has_gaussian
            && (!self.has_gaussian || self.next_gaussian.to_bits() == other.next_gaussian.to_bits())
    }
}
impl Eq for JavaRandom {}

impl JavaRandom {
    pub fn new(seed: i64) -> Self { Self::from_state(seed as u64 ^ 0x5DEECE66D) }

    fn next(&mut self, bits: u32) -> i32 {
        self.seed = self.seed.wrapping_mul(0x5DEECE66D).wrapping_add(0xB) & 0xFFFF_FFFF_FFFF;
        (self.seed >> (48 - bits)) as i32
    }

    /// RandomSource.nextFloat default: `next(24) / (1 << 24)`.
    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 / (1 << 24) as f32
    }

    /// RandomSource.nextDouble default: `((next(26) << 27) + next(27)) * 2^-53`.
    pub fn next_double(&mut self) -> f64 {
        (((self.next(26) as i64) << 27) + self.next(27) as i64) as f64 / (1u64 << 53) as f64
    }

    /// `BitRandomSource.nextInt(int)` (`net/minecraft/world/level/levelgen/BitRandomSource` @0-63),
    /// the `RandomSource` default that every generator's bounded draw goes through: a positive
    /// bound is required; a power of two is `(bound as i64 * next(31) as i64) >> 31`; otherwise
    /// `next(31)` once and, while `r - r % bound + (bound - 1)` overflows negative, again.
    pub fn next_int(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "Bound must be positive");
        if bound & (bound - 1) == 0 {
            return ((bound as i64 * self.next(31) as i64) >> 31) as i32;
        }
        loop {
            let r = self.next(31);
            let m = r % bound;
            // Java's int arithmetic: the sum wraps, and a wrapped sign is a rejected draw.
            if r.wrapping_sub(m).wrapping_add(bound - 1) >= 0 {
                return m;
            }
        }
    }

    /// `LegacyRandomSource.setSeed`: the scramble, and the gaussian's cache cleared
    /// (`MarsagliaPolarGaussian.reset`).
    pub fn set_seed(&mut self, seed: i64) {
        *self = Self::new(seed);
    }

    /// `BitRandomSource.nextInt()`: `next(32)`.
    pub fn next_int_any(&mut self) -> i32 {
        self.next(32)
    }

    /// `BitRandomSource.nextLong`: `((long) next(32) << 32) + next(32)`.
    pub fn next_long(&mut self) -> i64 {
        ((self.next(32) as i64) << 32).wrapping_add(self.next(32) as i64)
    }

    /// `BitRandomSource.nextBoolean`: `next(1) != 0`.
    pub fn next_boolean(&mut self) -> bool {
        self.next(1) != 0
    }

    /// `RandomSource.nextInt(origin, bound)`: `origin + nextInt(bound - origin)`.
    pub fn next_int_between(&mut self, origin: i32, bound: i32) -> i32 {
        assert!(origin < bound, "bound - origin is non positive");
        origin + self.next_int(bound - origin)
    }

    /// `RandomSource.nextIntBetweenInclusive(min, max)`: `nextInt(max - min + 1) + min`.
    pub fn next_int_between_inclusive(&mut self, min: i32, max: i32) -> i32 {
        self.next_int(max - min + 1) + min
    }

    /// `RandomSource.triangle(float, float)`, in `f32`.
    pub fn triangle_f32(&mut self, center: f32, spread: f32) -> f32 {
        let (a, b) = (self.next_float(), self.next_float());
        center + spread * (a - b)
    }

    /// `LegacyRandomSource.fork`: a new source seeded with this one's `nextLong`.
    pub fn fork(&mut self) -> Self {
        Self::new(self.next_long())
    }

    /// `RandomSource.consumeCount(k)`: `k` draws of `nextInt()`, i.e. `k` steps of the LCG, taken in
    /// O(log k). One step is the affine map `s -> A s + C (mod 2^48)`; `k` steps are its `k`-th power,
    /// composed by squaring, so a body's random can be carried across an idle stretch without
    /// stepping it. The gaussian's cache is not a draw of `nextInt` and is left as it is.
    pub fn consume_count(&mut self, k: u64) {
        self.seed = Self::jump(k).apply(self.seed);
    }

    /// The affine map of `k` LCG steps.
    pub fn jump(k: u64) -> LcgJump {
        let mut acc = LcgJump::IDENTITY;
        let mut step = LcgJump::STEP;
        let mut k = k;
        while k > 0 {
            if k & 1 == 1 {
                acc = step.after(acc);
            }
            step = step.after(step);
            k >>= 1;
        }
        acc
    }

    /// The raw 48-bit state, and a source resumed from one: the random as data a certificate can
    /// carry (`(state, count)` is the whole generator).
    pub fn state(&self) -> u64 {
        self.seed
    }
    pub fn from_state(state: u64) -> Self {
        Self { seed: state & LCG_MASK, next_gaussian: 0.0, has_gaussian: false }
    }

    /// MarsagliaPolarGaussian.nextGaussian 17-108.
    pub fn next_gaussian(&mut self) -> f64 {
        if self.has_gaussian {
            self.has_gaussian = false;
            return self.next_gaussian;
        }
        loop {
            let d0 = 2.0 * self.next_double() - 1.0;
            let d1 = 2.0 * self.next_double() - 1.0;
            let s = d0 * d0 + d1 * d1;
            if s < 1.0 && s > 0.0 {
                let g = (-2.0 * s.ln() / s).sqrt();
                self.next_gaussian = d1 * g;
                self.has_gaussian = true;
                return d0 * g;
            }
        }
    }
}
const LCG_MASK: u64 = 0xFFFF_FFFF_FFFF;

/// `s -> mul * s + add (mod 2^48)`: one or many steps of the LCG, as one affine map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LcgJump {
    pub mul: u64,
    pub add: u64,
}

impl LcgJump {
    pub const IDENTITY: Self = Self { mul: 1, add: 0 };
    /// `java.util.Random`'s step: `0x5DEECE66D`, `0xB`.
    pub const STEP: Self = Self { mul: 0x5DEECE66D, add: 0xB };

    /// `self` after `first`: `s -> self(first(s))`.
    pub fn after(self, first: Self) -> Self {
        Self {
            mul: self.mul.wrapping_mul(first.mul) & LCG_MASK,
            add: self.mul.wrapping_mul(first.add).wrapping_add(self.add) & LCG_MASK,
        }
    }

    pub fn apply(self, s: u64) -> u64 {
        self.mul.wrapping_mul(s).wrapping_add(self.add) & LCG_MASK
    }
}

/// `Mth.fastInvSqrt(double) @0-41`.
pub fn fast_inv_sqrt(x: f64) -> f64 {
    let half = 0.5 * x;
    let bits = 6910469410427058090i64.wrapping_sub((x.to_bits() as i64) >> 1);
    let est = f64::from_bits(bits as u64);
    est * (1.5 - half * est * est)
}

/// `Mth.atan2(double y, double x)` using `FRAC_BIAS`, `ASIN_TAB`, and `COS_TAB`.
pub fn atan2(mut y: f64, mut x: f64) -> f64 {
    const FRAC_BIAS: f64 = f64::from_bits(4805340802404319232);
    static TABS: std::sync::OnceLock<([f64; 257], [f64; 257])> = std::sync::OnceLock::new();
    let (asin_tab, cos_tab) = TABS.get_or_init(|| {
        let mut a = [0.0; 257];
        let mut c = [0.0; 257];
        for i in 0..257 {
            let asin = ((i as f64) / 256.0).asin();
            c[i] = asin.cos();
            a[i] = asin;
        }
        (a, c)
    });

    let d0 = x * x + y * y;
    if d0.is_nan() {
        return f64::NAN;
    }
    // The quadrant, kept as the signs the answer is folded back through, and the magnitudes.
    let (neg_y, neg_x) = (y < 0.0, x < 0.0);
    (y, x) = (y.abs(), x.abs());
    let y_gt_x = y > x;
    if y_gt_x {
        std::mem::swap(&mut x, &mut y);
    }
    let inv = fast_inv_sqrt(d0);
    x *= inv;
    y *= inv;
    let biased = FRAC_BIAS + y;
    let idx = (biased.to_bits() as u32) as usize;
    let tab_asin = asin_tab[idx];
    let tab_cos = cos_tab[idx];
    let tab_sin = biased - FRAC_BIAS;
    let diff = y * tab_cos - x * tab_sin;
    let corr = (6.0 + diff * diff) * diff * 0.16666666666666666;
    let mut angle = tab_asin + corr;
    if y_gt_x {
        angle = 1.5707963267948966 - angle;
    }
    if neg_x {
        angle = 3.141592653589793 - angle;
    }
    if neg_y {
        angle = -angle;
    }
    angle
}

pub const GOLDEN_RATIO_64: u64 = 0x9E37_79B9_7F4A_7C15;
pub const SILVER_RATIO_64: u64 = 0x6A09_E667_F3BC_C909;

/// RFC-1321 MD5 over concatenated slices (zero heap allocation).
pub fn md5_128_parts(parts: &[&[u8]]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5,  9, 14, 20, 5,  9, 14, 20, 5,  9, 14, 20, 5,  9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    fn compress(state: &mut [u32; 4], block: &[u8; 64]) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3]]);
        }
        let [mut a, mut b, mut c, mut d] = *state;
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            b = b.wrapping_add(a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]).rotate_left(S[i]));
            a = temp;
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
    }
    let mut state = [0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    let mut block = [0u8; 64];
    let mut len = 0usize;
    let mut total_bits = 0u64;
    for part in parts {
        total_bits = total_bits.wrapping_add((part.len() as u64).wrapping_mul(8));
        for &byte in *part {
            block[len] = byte;
            len += 1;
            if len == 64 {
                compress(&mut state, &block);
                len = 0;
            }
        }
    }
    block[len] = 0x80;
    len += 1;
    if len > 56 {
        block[len..64].fill(0);
        compress(&mut state, &block);
        len = 0;
    }
    block[len..56].fill(0);
    block[56..64].copy_from_slice(&total_bits.to_le_bytes());
    compress(&mut state, &block);
    let mut out = [0u8; 16];
    for i in 0..4 {
        out[i * 4..i * 4 + 4].copy_from_slice(&state[i].to_le_bytes());
    }
    out
}

pub fn md5_128(data: &[u8]) -> [u8; 16] { md5_128_parts(&[data]) }

/// `RandomSupport.mixStafford13`.
#[inline]
pub const fn mix_stafford13(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// `RandomSupport.upgradeSeedTo128bitUnmixed`.
#[inline]
pub const fn upgrade_seed_128_unmixed(seed: i64) -> (u64, u64) {
    let lo = (seed as u64) ^ SILVER_RATIO_64;
    let hi = lo.wrapping_add(GOLDEN_RATIO_64);
    (lo, hi)
}

/// `RandomSupport.seedFromHashOf`: Guava MD5 bytes read big-endian as `(seedLo, seedHi)`.
#[inline]
pub fn seed_from_hash_of_parts(parts: &[&[u8]]) -> (u64, u64) {
    let b = md5_128_parts(parts);
    (u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
     u64::from_be_bytes([b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]]))
}

/// Mojang `Xoroshiro128PlusPlus` / `XoroshiroRandomSource`: `RandomSequence` generator for loot
/// tables, block drops, and explosion drop decay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Xoroshiro128pp {
    pub lo: u64,
    pub hi: u64,
}

impl Xoroshiro128pp {
    #[inline]
    pub const fn new(lo: u64, hi: u64) -> Self {
        if (lo | hi) == 0 {
            Self { lo: GOLDEN_RATIO_64, hi: SILVER_RATIO_64 }
        } else {
            Self { lo, hi }
        }
    }

    /// `RandomSequence.createSequence(worldSeed, key)`: unmixed world seed XOR hash of key, then Stafford-13.
    pub fn from_sequence_parts(world_seed: i64, parts: &[&[u8]]) -> Self {
        let (u_lo, u_hi) = upgrade_seed_128_unmixed(world_seed);
        let (k_lo, k_hi) = seed_from_hash_of_parts(parts);
        Self::new(mix_stafford13(u_lo ^ k_lo), mix_stafford13(u_hi ^ k_hi))
    }

    #[inline]
    pub fn next_long(&mut self) -> i64 {
        let s0 = self.lo;
        let mut s1 = self.hi;
        let out = s0.wrapping_add(s1).rotate_left(17).wrapping_add(s0);
        s1 ^= s0;
        self.lo = s0.rotate_left(49) ^ s1 ^ (s1 << 21);
        self.hi = s1.rotate_left(28);
        out as i64
    }

    #[inline]
    fn next_bits(&mut self, bits: u32) -> u64 {
        (self.next_long() as u64) >> (64 - bits)
    }

    #[inline]
    pub fn next_float(&mut self) -> f32 {
        (self.next_bits(24) as f32) * 5.960_464_5e-8f32
    }

    #[inline]
    pub fn next_double(&mut self) -> f64 {
        (self.next_bits(53) as f64) * 1.110_223_024_625_156_5e-16f64
    }

    #[inline]
    pub fn next_boolean(&mut self) -> bool {
        (self.next_long() & 1) != 0
    }

    #[inline]
    pub fn next_int(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "Bound must be positive");
        let b = bound as u64;
        let mut r = (self.next_long() as u32) as u64;
        let mut m = r.wrapping_mul(b);
        let mut lo = m & 0xFFFF_FFFF;
        if lo < b {
            let thresh = ((0u32.wrapping_sub(bound as u32) % (bound as u32)) as i32) as i64;
            while (lo as i64) < thresh {
                r = (self.next_long() as u32) as u64;
                m = r.wrapping_mul(b);
                lo = m & 0xFFFF_FFFF;
            }
        }
        (m >> 32) as i32
    }
}

impl RandomSource for Xoroshiro128pp {
    #[inline] fn next_int(&mut self, bound: i32) -> i32 { Xoroshiro128pp::next_int(self, bound) }
    #[inline] fn next_float(&mut self) -> f32 { Xoroshiro128pp::next_float(self) }
    #[inline] fn next_double(&mut self) -> f64 { Xoroshiro128pp::next_double(self) }
}

/// Tags every RNG draw by whether it affects physics or is purely cosmetic/ambient
/// (100% bit-exact today; zero refactor when later testing `consume_count` idle-skipping).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawKind { Physics, Cosmetic }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ReplayDraw { Int(i32), Float(f32), Double(f64) }

/// Inline `Copy` RNG column element (replaces `Box<dyn RandomSource>` in `SimWorld`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityRng {
    Lcg(JavaRandom),
    Xoroshiro(Xoroshiro128pp),
    Replay { start: u32, len: u32, at: u32 },
}

impl EntityRng {
    #[inline]
    pub fn next_float_tagged(&mut self, _kind: DrawKind) -> f32 {
        match self {
            Self::Lcg(r) => r.next_float(),
            Self::Xoroshiro(r) => r.next_float(),
            Self::Replay { .. } => panic!("Replay EntityRng requires tape"),
        }
    }

    #[inline]
    pub fn next_double_tagged(&mut self, _kind: DrawKind) -> f64 {
        match self {
            Self::Lcg(r) => r.next_double(),
            Self::Xoroshiro(r) => r.next_double(),
            Self::Replay { .. } => panic!("Replay EntityRng requires tape"),
        }
    }

    #[inline]
    pub fn next_int_tagged(&mut self, bound: i32, _kind: DrawKind) -> i32 {
        match self {
            Self::Lcg(r) => r.next_int(bound),
            Self::Xoroshiro(r) => r.next_int(bound),
            Self::Replay { .. } => panic!("Replay EntityRng requires tape"),
        }
    }

    #[inline]
    pub fn next_long_tagged(&mut self, _kind: DrawKind) -> i64 {
        match self {
            Self::Lcg(r) => r.next_long(),
            Self::Xoroshiro(r) => r.next_long(),
            Self::Replay { .. } => panic!("Replay EntityRng requires tape"),
        }
    }

    #[inline]
    pub fn next_boolean_tagged(&mut self, _kind: DrawKind) -> bool {
        match self {
            Self::Lcg(r) => r.next_boolean(),
            Self::Xoroshiro(r) => r.next_boolean(),
            Self::Replay { .. } => panic!("Replay EntityRng requires tape"),
        }
    }

    #[inline]
    pub fn next_gaussian_tagged(&mut self, _kind: DrawKind) -> f64 {
        match self {
            Self::Lcg(r) => r.next_gaussian(),
            Self::Xoroshiro(_) => panic!("Xoroshiro Gaussian not implemented without state"),
            Self::Replay { .. } => panic!("Replay EntityRng requires tape"),
        }
    }

    #[inline]
    pub fn draws_taken(&self) -> usize {
        match self {
            Self::Replay { at, .. } => *at as usize,
            _ => 0,
        }
    }
}

/// Zero-allocation mutable adapter over [`EntityRng`] + world replay tape for [`RandomSource`].
pub struct EntityRngRef<'t> {
    pub rng: &'t mut EntityRng,
    pub tape: &'t [ReplayDraw],
}

impl RandomSource for EntityRngRef<'_> {
    #[inline]
    fn next_int(&mut self, bound: i32) -> i32 {
        match self.rng {
            EntityRng::Lcg(r) => r.next_int(bound),
            EntityRng::Xoroshiro(r) => r.next_int(bound),
            EntityRng::Replay { start, len, at } => {
                let idx = *at;
                assert!(idx < *len, "mob: the AI asked for draw {idx} (nextInt) and the record ends at {len}");
                *at = idx + 1;
                match self.tape[(*start + idx) as usize] {
                    ReplayDraw::Int(v) if v >= 0 && v < bound => v,
                    other => panic!("mob: nextInt({bound}) recorded {other:?}, which is not a draw in range"),
                }
            }
        }
    }

    #[inline]
    fn next_float(&mut self) -> f32 {
        match self.rng {
            EntityRng::Lcg(r) => r.next_float(),
            EntityRng::Xoroshiro(r) => r.next_float(),
            EntityRng::Replay { start, len, at } => {
                let idx = *at;
                assert!(idx < *len, "mob: the AI asked for draw {idx} (nextFloat) and the record ends at {len}");
                *at = idx + 1;
                match self.tape[(*start + idx) as usize] {
                    ReplayDraw::Float(v) if (0.0..1.0).contains(&v) => v,
                    other => panic!("mob: nextFloat recorded {other:?}, which is not a draw in [0, 1)"),
                }
            }
        }
    }

    #[inline]
    fn next_double(&mut self) -> f64 {
        match self.rng {
            EntityRng::Lcg(r) => r.next_double(),
            EntityRng::Xoroshiro(r) => r.next_double(),
            EntityRng::Replay { start, len, at } => {
                let idx = *at;
                assert!(idx < *len, "mob: the AI asked for draw {idx} (nextDouble) and the record ends at {len}");
                *at = idx + 1;
                match self.tape[(*start + idx) as usize] {
                    ReplayDraw::Double(v) if (0.0..1.0).contains(&v) => v,
                    other => panic!("mob: nextDouble recorded {other:?}, which is not a draw in [0, 1)"),
                }
            }
        }
    }
}

/// Zero-dependency deterministic non-cryptographic hasher for integer/coordinate keys.
#[derive(Clone, Copy, Debug, Default)]
pub struct FxHasher(u64);

impl std::hash::Hasher for FxHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        const K: u64 = 0x517c_c1b7_2722_0a95;
        let mut h = self.0;
        let mut chunks = bytes.chunks_exact(8);
        for chunk in &mut chunks {
            let word = u64::from_le_bytes(chunk.try_into().unwrap());
            h = (h.rotate_left(5) ^ word).wrapping_mul(K);
        }
        let rem = chunks.remainder();
        if !rem.is_empty() {
            let mut tail = 0u64;
            for (i, &b) in rem.iter().enumerate() {
                tail |= (b as u64) << (i * 8);
            }
            h = (h.rotate_left(5) ^ tail).wrapping_mul(K);
        }
        self.0 = h;
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.0 = (self.0.rotate_left(5) ^ (i as u64)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.0 = (self.0.rotate_left(5) ^ (i as u64)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.0 = (self.0.rotate_left(5) ^ (i as u64)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    #[inline]
    fn write_i32(&mut self, i: i32) {
        self.write_u32(i as u32);
    }

    #[inline]
    fn write_i64(&mut self, i: i64) {
        self.write_u64(i as u64);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

pub type FxBuildHasher = std::hash::BuildHasherDefault<FxHasher>;
pub type FxMap<K, V> = std::collections::HashMap<K, V, FxBuildHasher>;
pub type FxSet<K> = std::collections::HashSet<K, FxBuildHasher>;

#[cfg(test)]
mod tests {
    use super::*;

    fn hex16(bytes: [u8; 16]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn md5_128_matches_rfc1321_and_sequence_keys() {
        assert_eq!(hex16(md5_128(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hex16(md5_128(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_128_parts(&[b"minecraft:blocks/", b"end_stone"]),
            md5_128(b"minecraft:blocks/end_stone")
        );
    }

    #[test]
    fn xoroshiro_sequence_is_deterministic_and_non_zero() {
        let mut a = Xoroshiro128pp::from_sequence_parts(0, &[b"minecraft:blocks/", b"end_stone"]);
        let b = Xoroshiro128pp::from_sequence_parts(0, &[b"minecraft:blocks/", b"end_stone"]);
        assert_eq!(a, b);
        assert_ne!((a.lo | a.hi), 0);
        let f = a.next_float();
        assert!((0.0..1.0).contains(&f));
    }
}


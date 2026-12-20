//! The sky: a slow global clock, the day's own clock, and the rows it answers about a cell.
//!
//! `Sky::advance` is **clock** rows — two timers count down a tick and toggle their switch on the tick they
//! land on 0 (`Crossing`), the clear-weather timer cools onto its pin (`Cooldown`), the two levels ramp
//! `0.01f` a tick and rest on the bound their switch names (`Crossing<f32>`). `precipitation_at` and
//! `effect_at` are **cell** rows over a column: rain is global, but whether a *cell* gets it is the sky above
//! it, an unobstructed column and the biome's temperature at that height; the rest is one cell's row of "what
//! it does when the sky says Rain or Snow".
//!
//! Jar: every constant and comparison below is read from `minecraft-26.2-server.jar`
//! (`META-INF/versions/26.2/server-26.2.jar`, class major 69), cited as `Class.method@offset`; the
//! rows those citations answer are `tests/data/weather.tsv` (`tests/weather_witness.rs`) and the
//! timeline's `data/minecraft/timeline/day.json` (`tests/day_timeline_witness.rs`).

use crate::basis::clock::{Crossing, COOLDOWN};

/// `ServerLevel.<clinit>@15-24`: `RAIN_DELAY = UniformInt.of(12000, 180000)`; `@27-36`:
/// `RAIN_DURATION = UniformInt.of(12000, 24000)`; `@39-48`: `THUNDER_DELAY = UniformInt.of(12000, 180000)`;
/// `@51-60`: `THUNDER_DURATION = UniformInt.of(3600, 15600)`.
pub const RAIN_DELAY: (i32, i32) = (12000, 180000);
pub const RAIN_DURATION: (i32, i32) = (12000, 24000);
pub const THUNDER_DELAY: (i32, i32) = (12000, 180000);
pub const THUNDER_DURATION: (i32, i32) = (3600, 15600);

/// `advanceWeatherCycle@282`/`@297`/`@337`/`@352`: `0.00999999977648258f`, the ramp's one step;
/// `Mth.clamp`'s bounds for both levels (`advanceWeatherCycle@309-311`/`@364-366`), the top at `advanceWeatherCycle@310`/`@365`.
pub const LEVEL_STEP: f32 = 0.01f32;
pub const LEVEL_MIN: f32 = 0.0f32;
pub const LEVEL_MAX: f32 = 1.0f32;
/// `Level.isRaining@13-17` (`(double) getRainLevel(1.0f) > 0.2`, the threshold a `double`) and
/// `Level.isThundering@13-17` (`(double) getThunderLevel(1.0f) > 0.9`).
pub const RAINING_LEVEL: f64 = 0.2;
pub const THUNDERING_LEVEL: f64 = 0.9;

/// `Biome.warmEnoughToRain@6-9`: `getTemperature(pos, seaLevel) >= 0.15f`, and
/// `Biome.getHeightAdjustedTemperature@16-20`: the falloff starts `seaLevel + 17`.
pub const SNOW_TEMPERATURE: f32 = 0.15f32;
pub const TEMPERATURE_FALLOFF_START: i32 = 17;
/// `@76`: `0.0500000007450581f`, the per-block falloff's numerator, over `40f` (`@79`) — the jar divides.
pub const TEMPERATURE_FALLOFF: f32 = 0.05f32;
pub const TEMPERATURE_FALLOFF_DIVISOR: f32 = 40.0f32;
/// `@39`/`@48`: the caller samples the temperature noise at `x / 93.0` and `z / 93.0`; `@56`: `8.0d`, its
/// amplitude before it is narrowed to `f32`.
pub const TEMPERATURE_NOISE_SCALE: f32 = 93.0f32;
pub const TEMPERATURE_NOISE_AMPLITUDE: f64 = 8.0;

/// `Biome.shouldFreeze@39-41` and `Biome.shouldSnow@42-44`: block light `>= 10` stops both writes;
/// `IceBlock.randomTick@8-15` melts past `11 - lightDampening`; `SnowLayerBlock` tops out at 8 layers
/// (`tickPrecipitation@129-131` writes `Math.min(max, 8)`).
pub const PRECIPITATION_LIGHT_LIMIT: i32 = 10;
pub const ICE_MELT_LIGHT: i32 = 11;
pub const SNOW_LAYERS_MAX: i32 = 8;
/// `CauldronBlock.shouldHandlePrecipitation@16-19`: rain `nextFloat() < 0.05f`,
/// `CauldronBlock.shouldHandlePrecipitation@44-47`: snow `nextFloat() < 0.1f` — and
/// `LayeredCauldronBlock.handlePrecipitation@22`: level 3 is full and never cycles.
pub const CAULDRON_RAIN_CHANCE: f32 = 0.05f32;
pub const CAULDRON_SNOW_CHANCE: f32 = 0.1f32;
pub const CAULDRON_FULL_LEVEL: u8 = 3;
/// `ServerLevel.tickChunk@32-73`: the precipitation loop draws `nextInt(48) == 0` once per
/// `randomTickSpeed` — the gamerule is the bound, not a constant — each hit a precipitation tick at
/// `getBlockRandomPos(minX, 0, minZ, 15)`; the loop is ported in `sim.rs`'s chunk tick.
/// `ServerLevel.tickThunder@48-60`: one strike per chunk tick when `nextInt(100000) == 0`;
/// `LightningBolt.tick@133`: a normal-or-hard strike asks for `spawnFire(4)`.
pub const PRECIPITATION_ODDS: i32 = 48;
pub const LIGHTNING_ODDS: i32 = 100000;
pub const LIGHTNING_FIRE_SPREAD: u32 = 4;

/// The world's own answers the clock reads: `Level.canHaveWeather` (the dimension has sky light),
/// the `ADVANCE_WEATHER` rule, and `MAX_SNOW_ACCUMULATION_HEIGHT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkyRules {
    pub can_have_weather: bool,
    pub advance_weather: bool,
    pub max_snow_height: i32,
}

impl SkyRules {
    /// A sky-lit dimension with the vanilla rules: weather advances, snow piles to 8.
    pub const OVERWORLD: Self = Self { can_have_weather: true, advance_weather: true, max_snow_height: SNOW_LAYERS_MAX };
    /// The Nether and the End: the clock never runs and the levels stay at zero
    /// (`advanceWeatherCycle@5-9` returns before the ramps).
    pub const NO_SKY: Self = Self { can_have_weather: false, advance_weather: true, max_snow_height: SNOW_LAYERS_MAX };

    /// `Level.isRaining`/`isThundering`'s gate: weather in this dimension, and the level past a
    /// threshold the jar compares as a `double`, so a level exactly on it is not weather.
    #[inline]
    fn weather(self, level: f32, threshold: f64) -> bool {
        self.can_have_weather && f64::from(level) > threshold
    }
}

/// The biome's precipitation; `NONE` is a warm or dry biome, not "no weather". The discriminant is
/// the row the cauldron's chance table is indexed by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precipitation {
    None = 0,
    Rain = 1,
    Snow = 2,
}

/// The sky's nine numbers: three countdowns, two switches, and the level pair the ramp lerps. A
/// fresh world is the zero state (`Default`), which is what `ServerLevel`'s fields start as.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sky {
    pub clear_weather_time: i32,
    pub thunder_time: i32,
    pub rain_time: i32,
    pub thundering: bool,
    pub raining: bool,
    pub rain_level: f32,
    pub thunder_level: f32,
    pub o_rain_level: f32,
    pub o_thunder_level: f32,
}

/// The inclusive `UniformInt` bounds `IntProvider.sample` is handed, `(lo, hi)` as `of(lo, hi)`.
type Bounds = (i32, i32);

/// A countdown row: `-1` a tick, the fire on the tick it lands on zero, and there it stays.
const TIMER: Crossing<i32> = Crossing { step: -1, at: 0, land: 0 };

/// One countdown, one tick: above zero it steps and fires on the tick it lands on zero (`Crossing`),
/// toggling its switch; at zero the sampler primes it off the switch — a duration while the switch
/// is on, a delay while it is off (`advanceWeatherCycle@101-131`/`@136-166`). The jar's `if > 0` is
/// the guard, not a clamp, so a timer at zero is primed and never stepped negative.
#[inline]
fn countdown(
    timer: &mut i32,
    lit: &mut bool,
    (delay, duration): (Bounds, Bounds),
    sample: &mut impl FnMut(Bounds) -> i32,
) {
    if *timer > 0 {
        if TIMER.tick(timer) {
            *lit = !*lit;
        }
    } else {
        *timer = sample(if *lit { duration } else { delay });
    }
}

/// The two ramp rows, indexed by the switch they read: dark falls to `LEVEL_MIN`, lit climbs to
/// `LEVEL_MAX` (`advanceWeatherCycle@282`/`@297` and `@337`/`@352`), landing on the bound exactly as
/// `Mth.clamp` does — the 100th step lands one ULP short, the 101st on the bound.
const RAMPS: [Crossing<f32>; 2] = [
    Crossing { step: -LEVEL_STEP, at: LEVEL_MIN, land: LEVEL_MIN },
    Crossing { step: LEVEL_STEP, at: LEVEL_MAX, land: LEVEL_MAX },
];

impl Sky {
    /// `ServerLevel.advanceWeatherCycle@0-558`, one tick: the clock rows, then the two ramps.
    /// `sample` is `IntProvider.sample` — it gets the inclusive `UniformInt` bounds the jar asks for
    /// and returns the drawn timer. The order is the jar's: the clear-weather branch writes the
    /// primed timers before the switches clear; a switch toggles only on the tick its timer reaches
    /// zero; and the ramps run even on a tick the rules froze the timers, because they read the
    /// stored switch (`@266`/`@325`).
    pub fn advance(&mut self, rules: SkyRules, mut sample: impl FnMut(Bounds) -> i32) {
        if !rules.can_have_weather {
            return;
        }
        if rules.advance_weather {
            if self.clear_weather_time > 0 {
                COOLDOWN.cool(&mut self.clear_weather_time);
                self.thunder_time = i32::from(!self.thundering);
                self.rain_time = i32::from(!self.raining);
                (self.thundering, self.raining) = (false, false);
            } else {
                countdown(&mut self.thunder_time, &mut self.thundering, (THUNDER_DELAY, THUNDER_DURATION), &mut sample);
                countdown(&mut self.rain_time, &mut self.raining, (RAIN_DELAY, RAIN_DURATION), &mut sample);
            }
        }
        self.o_thunder_level = self.thunder_level;
        self.thunder_level = RAMPS[usize::from(self.thundering)].next(self.thunder_level).0;
        self.o_rain_level = self.rain_level;
        self.rain_level = RAMPS[usize::from(self.raining)].next(self.rain_level).0;
    }

    /// `Level.getRainLevel(delta)` (`@0-13`): `Mth.lerp(delta, oRainLevel, rainLevel)`.
    #[inline]
    pub fn rain_level_at(&self, delta: f32) -> f32 { lerp(delta, self.o_rain_level, self.rain_level) }

    /// `Level.getThunderLevel(delta)` (`@0-19`): the thunder lerp times the rain lerp.
    #[inline]
    pub fn thunder_level_at(&self, delta: f32) -> f32 {
        lerp(delta, self.o_thunder_level, self.thunder_level) * self.rain_level_at(delta)
    }

    /// `Level.isRaining@0-26`: `canHaveWeather && (double) getRainLevel(1.0f) > 0.2`.
    #[inline]
    pub fn is_raining(&self, rules: SkyRules) -> bool { rules.weather(self.rain_level_at(1.0f32), RAINING_LEVEL) }

    /// `Level.isThundering@0-26`: `canHaveWeather && (double) getThunderLevel(1.0f) > 0.9`.
    #[inline]
    pub fn is_thundering(&self, rules: SkyRules) -> bool {
        rules.weather(self.thunder_level_at(1.0f32), THUNDERING_LEVEL)
    }
}

/// `Mth.lerp(FFF)` (`@0-8`): `start + delta * (end - start)`, one rounding per operation.
#[inline]
pub fn lerp(delta: f32, start: f32, end: f32) -> f32 { start + delta * (end - start) }

/// `Biome.getHeightAdjustedTemperature(pos, seaLevel)` (`@0-86`): above `seaLevel + 17` the jar adds
/// the height term to the noise *before* the falloff —
/// `f - (((noise * 8 + y) - (seaLevel + 17)) * 0.05f / 40f)` — and the noise is `f32`-narrowed after
/// the `* 8.0d` (`@56-61`). The per-biome modifier is the caller's.
pub fn temperature_at(base: f32, noise: f64, y: i32, sea_level: i32) -> f32 {
    let start = sea_level + TEMPERATURE_FALLOFF_START;
    if y <= start {
        return base;
    }
    let g = (noise * TEMPERATURE_NOISE_AMPLITUDE) as f32;
    let height = (g + y as f32) - start as f32;
    base - (height * TEMPERATURE_FALLOFF / TEMPERATURE_FALLOFF_DIVISOR)
}

/// `Biome.warmEnoughToRain` (`@0-18`): `temperature >= 0.15f`, so exactly 0.15 is rain.
#[inline]
pub fn warm_enough_to_rain(temperature: f32) -> bool { temperature >= SNOW_TEMPERATURE }

/// `Biome.coldEnoughToSnow` (`@0-15`): the negation, so exactly 0.15 is rain, not snow.
#[inline]
pub fn cold_enough_to_snow(temperature: f32) -> bool { !warm_enough_to_rain(temperature) }

/// `Biome.getPrecipitationAt(pos, seaLevel)` (`@0-30`): the biome's own precipitation, split by
/// temperature. `None` when the biome has none.
#[inline]
pub fn biome_precipitation(has_precipitation: bool, temperature: f32) -> Precipitation {
    match (has_precipitation, cold_enough_to_snow(temperature)) {
        (false, _) => Precipitation::None,
        (true, true) => Precipitation::Snow,
        (true, false) => Precipitation::Rain,
    }
}

/// The facts the sky asks one column about. Every field is one query the jar makes; nothing here
/// is a copy of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    /// `Level.canSeeSky(pos)`.
    pub sky_visible: bool,
    /// `getHeightmapPos(MOTION_BLOCKING, pos).getY() > pos.getY()`.
    pub blocked: bool,
    /// `Biome.hasPrecipitation`.
    pub has_precipitation: bool,
    /// `ClimateSettings.temperature` after the modifier.
    pub base_temperature: f32,
    /// The temperature noise at `(x / 93, z / 93)`, before the `* 8.0d`.
    pub temperature_noise: f64,
    pub sea_level: i32,
    /// The motion-blocking top the question is asked at — the cell itself.
    pub y: i32,
    /// `y - 1`: the cell `tickPrecipitation` freezes and reads the block of.
    pub below_y: i32,
    pub top_block_light: u8,
    pub below_block_light: u8,
    /// The motion-blocking top's own state: air, a snow layer, or something else.
    pub top: TopState,
    /// `FluidState.is(Fluids.WATER)` at the below cell.
    pub below_water: bool,
    /// `BlockState.getBlock() instanceof LiquidBlock` at the below cell.
    pub below_liquid_block: bool,
    /// All four horizontal neighbours of the below cell are water (`shouldFreeze@90-147`).
    pub below_open_water: bool,
    /// `Level.isInsideBuildHeight(y)` at each cell.
    pub top_in_build_height: bool,
    pub below_in_build_height: bool,
}

/// The motion-blocking top of a column, as the two snow rules see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopState {
    Air,
    Snow(u8),
    Other,
}

/// What one precipitation tick does to one column: `ServerLevel.tickPrecipitation@0-231`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    /// `Biome.shouldFreeze(level, below)`: ice is written at the below cell. Runs whether or not it
    /// is raining — only the temperature, the height, the light and the water decide (`@29-50` is
    /// before the `isRaining` test at `@51`).
    pub freeze_below: bool,
    /// `Biome.shouldSnow(level, top)` under a raining sky: place a layer, or grow the one there.
    pub snow: SnowStep,
    /// `Biome.getPrecipitationAt(below, seaLevel)` under a raining sky: the precipitation the cell
    /// below reports to its own block (`@190-228`), which is the cauldron's row. `None` when it is
    /// not raining, and the row is not asked.
    pub below: Precipitation,
}

/// The snow row's three answers: nothing, a fresh layer, or one more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnowStep {
    None,
    Place,
    Layer(u8),
}

impl Sky {
    /// `Level.precipitationAt` (`@0-69`): rain, in the sky, over a cold-enough biome — three gates
    /// and the temperature at the cell's own height.
    pub fn precipitation_at(&self, rules: SkyRules, column: &Column) -> Precipitation {
        if !self.is_raining(rules) || !column.sky_visible || column.blocked {
            return Precipitation::None;
        }
        let temperature = temperature_at(column.base_temperature, column.temperature_noise, column.y, column.sea_level);
        biome_precipitation(column.has_precipitation, temperature)
    }

    /// `ServerLevel.tickPrecipitation` (`@0-231`) for one column: the freeze below, then (raining
    /// only) the snow on top, then the precipitation the cell below reports to its block.
    pub fn effect_at(&self, rules: SkyRules, column: &Column) -> Effect {
        let below_temperature =
            temperature_at(column.base_temperature, column.temperature_noise, column.below_y, column.sea_level);
        let freeze_below = column.below_in_build_height
            && column.below_block_light < PRECIPITATION_LIGHT_LIMIT as u8
            && column.below_water
            && column.below_liquid_block
            && !column.below_open_water
            && cold_enough_to_snow(below_temperature);
        if !self.is_raining(rules) {
            return Effect { freeze_below, snow: SnowStep::None, below: Precipitation::None };
        }
        let mut snow = SnowStep::None;
        if rules.max_snow_height > 0 {
            let top_temperature =
                temperature_at(column.base_temperature, column.temperature_noise, column.y, column.sea_level);
            let snows = column.top_in_build_height
                && column.top_block_light < PRECIPITATION_LIGHT_LIMIT as u8
                && biome_precipitation(column.has_precipitation, top_temperature) == Precipitation::Snow
                && matches!(column.top, TopState::Air | TopState::Snow(_));
            if snows {
                snow = match column.top {
                    TopState::Snow(n) if i32::from(n) < rules.max_snow_height.min(SNOW_LAYERS_MAX) => {
                        SnowStep::Layer(n + 1)
                    }
                    TopState::Snow(_) => SnowStep::None,
                    _ => SnowStep::Place,
                };
            }
        }
        Effect { freeze_below, snow, below: biome_precipitation(column.has_precipitation, below_temperature) }
    }
}

/// `IceBlock.randomTick@0-25`: melt when the block light is past `11 - lightDampening`.
#[inline]
pub fn ice_melts(block_light: u8, light_dampening: u8) -> bool {
    i32::from(block_light) > ICE_MELT_LIGHT - i32::from(light_dampening)
}

/// The cauldron's chance per precipitation row (`CauldronBlock.shouldHandlePrecipitation@16-47`),
/// indexed by the enum: `NONE` never fills.
const CAULDRON_CHANCE: [Option<f32>; 3] = [None, Some(CAULDRON_RAIN_CHANCE), Some(CAULDRON_SNOW_CHANCE)];

/// `CauldronBlock.shouldHandlePrecipitation@0-58`: one `nextFloat` roll, `0.05f` for rain and
/// `0.1f` for snow; `NONE` never fills. `fcmpg`/`ifge` makes the test strict, so exactly `0.05f`
/// does not fill.
#[inline]
pub fn cauldron_fills(precipitation: Precipitation, roll: f32) -> bool {
    CAULDRON_CHANCE[precipitation as usize].is_some_and(|chance| roll < chance)
}

/// `LayeredCauldronBlock.handlePrecipitation@0-70`: a layered cauldron takes one more level only
/// when it is not full and the precipitation is the kind it holds.
#[inline]
pub fn cauldron_level_fills(level: u8, held: Precipitation, precipitation: Precipitation, roll: f32) -> Option<u8> {
    if !cauldron_fills(precipitation, roll) {
        return None;
    }
    if level == CAULDRON_FULL_LEVEL || held != precipitation {
        return None;
    }
    Some(level + 1)
}

/// `ServerLevel.tickThunder@37-60`: a strike needs rain, thunder, and one `nextInt(100000) == 0`.
#[inline]
pub fn lightning_strikes(raining: bool, thundering: bool, roll: i32) -> bool { raining && thundering && roll == 0 }

/// The fire row per difficulty (`LightningBolt.tick@111-134`): `4` on normal or hard, else none.
const FIRE_SPREAD: [u32; 4] = [0, 0, LIGHTNING_FIRE_SPREAD, LIGHTNING_FIRE_SPREAD];

/// `LightningBolt.tick@111-134`: the fire a strike asks for, one row of `FIRE_SPREAD`.
#[inline]
pub fn strike_fire_spread(difficulty: Difficulty) -> u32 { FIRE_SPREAD[difficulty as usize] }

/// The four difficulties the strike's fire depends on (`Difficulty.NORMAL`/`HARD` at `@119-129`),
/// numbered as `FIRE_SPREAD` is indexed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Peaceful = 0,
    Easy = 1,
    Normal = 2,
    Hard = 3,
}

/// `LightningBolt.spawnFire@0-77`: the strike writes fire at its own cell when the ground lets fire
/// spread there, the cell is air, and the fire state survives. `visual_only` is
/// `setVisualOnly(true)`, which returns before any of it.
#[inline]
pub fn strike_ignites(visual_only: bool, can_spread_fire: bool, air: bool, fire_survives: bool) -> bool {
    !visual_only && can_spread_fire && air && fire_survives
}

/// One keyframe of a track (`Keyframe`): a tick inside the clock's turn, and the value there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keyframe {
    pub ticks: i32,
    pub value: f32,
}

/// `EasingType`: what a segment's fraction becomes before the lerp — the two arms
/// `data/minecraft/timeline/day.json` states, `linear` (the fraction itself) and `cubic_bezier`
/// (four controls).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    Linear,
    Bezier([f32; 4]),
}

/// `EasingType$CubicBezier.NEWTON_RAPHSON_ITERATIONS`, its tolerance, and `MAX_STEP`.
const EASE_STEPS: usize = 4;
const EASE_EPSILON: f32 = 1.0e-5;
const EASE_MAX_STEP: f32 = 0.25;

/// `EasingType$CubicBezier$CubicCurve`: one axis of the Bezier, `((a t + b) t + c) t`.
#[derive(Clone, Copy)]
struct CubicCurve {
    a: f32,
    b: f32,
    c: f32,
}

impl CubicCurve {
    /// `curveFromControls @0-31`.
    fn of(x1: f32, x2: f32) -> Self {
        Self { a: 3.0 * x1 - 3.0 * x2 + 1.0, b: -6.0 * x1 + 3.0 * x2, c: 3.0 * x1 }
    }
    /// `CubicCurve.sample`.
    fn sample(self, t: f32) -> f32 { ((self.a * t + self.b) * t + self.c) * t }
    /// `CubicCurve.sampleGradient`.
    fn gradient(self, t: f32) -> f32 { (3.0 * self.a * t + 2.0 * self.b) * t + self.c }
}

/// `EasingType$CubicBezier.solveT @0-82`: four Newton steps from the fraction, then a bisection
/// from where they stopped. The jar's own solve, because the angle it produces is rounded to a
/// level and a different solve is a different block state.
///
/// The bracket is the curve's turn, `[0, 1]`, so the Newton point enters it clamped and the halving
/// ends when the bracket is one `f32` wide.
fn solve_t(x: CubicCurve, f: f32) -> f32 {
    let mut t = f;
    for _ in 0..EASE_STEPS {
        let err = x.sample(t) - f;
        if err.abs() < EASE_EPSILON { return t; }
        let gradient = x.gradient(t);
        if gradient < EASE_EPSILON { break; }
        t -= (err / gradient).clamp(-EASE_MAX_STEP, EASE_MAX_STEP);
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    let mut mid = t.clamp(lo, hi);
    while lo < hi {
        let err = x.sample(mid) - f;
        if err.abs() < EASE_EPSILON { break; }
        if err < 0.0 { lo = mid } else { hi = mid }
        let half = (lo + hi) / 2.0;
        if half == mid { break; }
        mid = half;
    }
    mid
}

impl Ease {
    /// `EasingType.apply(f)`: the fraction itself, or the Bezier's `y` at the `t` whose `x` is `f`.
    #[inline]
    pub fn apply(self, f: f32) -> f32 {
        match self {
            Self::Linear => f,
            Self::Bezier([x1, y1, x2, y2]) => CubicCurve::of(y1, y2).sample(solve_t(CubicCurve::of(x1, x2), f)),
        }
    }
}

/// One track of a timeline: its keyframes in tick order, and the easing every segment between two
/// of them shares.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Track {
    pub ease: Ease,
    pub keyframes: &'static [Keyframe],
}

impl Track {
    /// `KeyframeTrackSampler.sample(ticks)`: the clock's tick folds into the turn, the first
    /// segment whose end is past it answers, and its eased fraction lerps the segment's two values.
    ///
    /// The segments are `bakeSegments`'s, in its order: the turn's seam first (`@83-117`, the last
    /// keyframe a period back), then each pair (`addSegmentsFromKeyframes`), then the seam after
    /// (`@123-168`, the first keyframe a period on). A tick on a keyframe reads that keyframe — the
    /// segment ending there answers its own `toValue` (`sample @30-46`) — which is also why a
    /// repeated tick's segment never answers.
    pub fn sample(self, ticks: i64, period: i32) -> f32 {
        let keys = self.keyframes;
        let Some(&first) = keys.first() else { return 0.0 };
        if keys.len() == 1 { return first.value; }
        let n = keys.len();
        let t = ticks.rem_euclid(i64::from(period)) as i32;
        let segment = |s: usize| match s {
            0 => (keys[n - 1].ticks - period, keys[n - 1].value, keys[0].ticks, keys[0].value),
            s if s == n => (keys[n - 1].ticks, keys[n - 1].value, keys[0].ticks + period, keys[0].value),
            s => (keys[s - 1].ticks, keys[s - 1].value, keys[s].ticks, keys[s].value),
        };
        let s = (0..=n).find(|s| t < segment(*s).2).unwrap_or(n);
        let (from, from_value, to, to_value) = segment(s);
        if t <= from { return from_value; }
        if t >= to { return to_value; }
        lerp(self.ease.apply((t - from) as f32 / (to - from) as f32), from_value, to_value)
    }
}

/// `data/minecraft/timeline/day.json`: the `minecraft:overworld` clock's turn, and the two tracks
/// the sky answers a cell from. The clock is `Level.getDayTime` — `ServerClockManager`'s
/// `minecraft:overworld` instance, one tick a tick — which `/time set` writes and nothing else does.
pub mod day {
    use super::{Ease, Keyframe, Track};
    use std::collections::BTreeMap;
    use std::sync::{LazyLock, OnceLock};

    /// `timeline.tsv`, generated by `engine/world/tools/data_tables.pl` from the jar's
    /// `data/minecraft/timeline/day.json`: the `period` row, the `marker` rows with their
    /// show_in_commands flag, and the `track` rows whose keyframe values are numbers.
    const TIMELINE: &str = include_str!(concat!(env!("PATHTRACING_DATA_DIR"), "/timeline.tsv"));

    /// `period_ticks`: one day, off the table's `period` row.
    pub static PERIOD: LazyLock<i32> = LazyLock::new(|| {
        for line in TIMELINE.lines() {
            if let Some(rest) = line.strip_prefix("period\t") {
                return rest.parse().expect("timeline.tsv period row");
            }
        }
        panic!("timeline.tsv has no period row")
    });

    /// The table's numeric tracks, parsed once: id → (ease, keyframes). A track whose ease the
    /// law does not model (`constant`) is left out — no reader asks for one — so asking for it
    /// panics below rather than guessing a step function the game never judged.
    fn tracks() -> &'static BTreeMap<String, (Ease, Vec<Keyframe>)> {
        static TRACKS: OnceLock<BTreeMap<String, (Ease, Vec<Keyframe>)>> = OnceLock::new();
        TRACKS.get_or_init(|| {
            let mut map = BTreeMap::new();
            for line in TIMELINE.lines() {
                let Some(rest) = line.strip_prefix("track\t") else { continue };
                let mut fields = rest.split('\t');
                let id = fields.next().expect("timeline.tsv track row");
                let ease = fields.next().expect("timeline.tsv track row");
                let keyframes = fields.next().expect("timeline.tsv track row");
                let ease = if ease == "linear" {
                    Ease::Linear
                } else if let Some(controls) = ease.strip_prefix("bezier:") {
                    let c: Vec<f32> =
                        controls.split(',').map(|v| v.parse().expect("timeline.tsv bezier control")).collect();
                    Ease::Bezier([c[0], c[1], c[2], c[3]])
                } else {
                    continue;
                };
                let keyframes = keyframes
                    .split(';')
                    .map(|kf| {
                        let (ticks, value) = kf.split_once(':').expect("timeline.tsv keyframe");
                        Keyframe {
                            ticks: ticks.parse().expect("timeline.tsv keyframe ticks"),
                            value: value.parse().expect("timeline.tsv keyframe value"),
                        }
                    })
                    .collect();
                map.insert(id.to_string(), (ease, keyframes));
            }
            map
        })
    }

    /// One track off the table, its keyframes borrowed from the parsed map.
    fn track(id: &str) -> Track {
        let (ease, keyframes) =
            tracks().get(id).unwrap_or_else(|| panic!("timeline.tsv has no track {id} the law reads"));
        Track { ease: *ease, keyframes }
    }

    /// `minecraft:visual/sun_angle`, an `ANGLE_DEGREES` attribute (default `0.0`): its two
    /// keyframes share noon, so the angle is `0` at `6000` exactly and eases to `360` by the next
    /// noon — overhead where the cosine is `1`, so the detector is brightest there. Off the
    /// table's `visual/sun_angle` row.
    pub static SUN_ANGLE: LazyLock<Track> = LazyLock::new(|| track("visual/sun_angle"));
    /// `minecraft:gameplay/sky_light_level` (`multiply`): the fraction of the sky's own light,
    /// `1.0` from `133` to `11867` and `0.26666668` from `13670` to `22330`, linear between. The
    /// ramps are what a sunrise and a sunset are, as the sky's arithmetic sees them. Off the
    /// table's `gameplay/sky_light_level` row.
    pub static SKY_LIGHT_LEVEL: LazyLock<Track> = LazyLock::new(|| track("gameplay/sky_light_level"));
    /// `day.json`'s `time_markers` with `show_in_commands`: the names `/time set` accepts, and
    /// the tick each stands on — off the table's shown `marker` rows.
    pub static MARKERS: LazyLock<Vec<(&'static str, i32)>> = LazyLock::new(|| {
        let mut markers = Vec::new();
        for line in TIMELINE.lines() {
            let Some(rest) = line.strip_prefix("marker\t") else { continue };
            let mut fields = rest.split('\t');
            let name = fields.next().expect("timeline.tsv marker row");
            let ticks = fields.next().expect("timeline.tsv marker row");
            let shown = fields.next().expect("timeline.tsv marker row");
            if shown == "true" {
                markers.push((name, ticks.parse().expect("timeline.tsv marker ticks")));
            }
        }
        markers
    });

    /// The tick a `/time set` name stands for, or `None` when the name is not one of the day's.
    pub fn marker(name: &str) -> Option<i32> {
        MARKERS.iter().find(|(n, _)| *n == name).map(|(_, ticks)| *ticks)
    }

    /// `minecraft:visual/sun_angle` at a clock tick, in degrees.
    #[inline]
    pub fn sun_angle(clock: i64) -> f32 { SUN_ANGLE.sample(clock, *PERIOD) }

    /// `minecraft:gameplay/sky_light_level` at a clock tick: the fraction of the sky's own light.
    #[inline]
    pub fn sky_light_level(clock: i64) -> f32 { SKY_LIGHT_LEVEL.sample(clock, *PERIOD) }

    /// `Level.updateSkyBrightness @0-25`: `(int)(15.0f - 15.0f * skyLightLevel)`, `0` at noon and
    /// `11` at night; `getSkyDarken` is the field it stores. The `15.0f` is the light scale's top
    /// (`light::MAX`), which is also `SKY_LIGHT_LEVEL`'s default before the modifier scales it.
    #[inline]
    pub fn sky_darken(clock: i64) -> i32 {
        let max = f32::from(crate::light::MAX);
        (max - max * sky_light_level(clock)) as i32
    }

    /// `ServerClockManager.moveToTimeMarker` with `ClockTimeMarker.resolveTimeToMoveTo`: a marker
    /// moves the clock **forward** to its next turn — a whole day on when the clock already stands
    /// on it (`durationToNext`: a distance of zero is a period).
    pub fn forward_to(clock: i64, ticks: i32) -> i64 {
        let period = i64::from(*PERIOD);
        let ahead = (i64::from(ticks) - clock.rem_euclid(period)).rem_euclid(period);
        clock + if ahead == 0 { period } else { ahead }
    }
}

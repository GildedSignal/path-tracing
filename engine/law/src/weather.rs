//! The sky: a slow global clock, and the one predicate it answers about a cell.
//!
//! `ServerLevel.advanceWeatherCycle` is the clock: three countdowns and two switches, plus the two
//! level pairs that ramp by `0.01f` a tick. `Level.precipitationAt` is the predicate: rain is
//! global, but whether a *cell* gets it is a question about the sky above that cell, an
//! unobstructed column, and the biome's temperature at that height. Everything else the weather
//! does is a row of "what the cell does when the predicate says Rain or Snow": a cauldron fills, a
//! snow layer grows, ice forms below, ice melts under light, lightning ignites. The sky holds nine
//! numbers and the cell holds the answers; no scene, no sky graph.
//!
//! Every constant and every comparison below is read from `minecraft-26.2-server.jar`
//! (`META-INF/versions/26.2/server-26.2.jar`, class major 69), cited as `Class.method@offset`.

/// `ServerLevel.<clinit>@15-24`: `RAIN_DELAY = UniformInt.of(12000, 180000)`.
pub const RAIN_DELAY: (i32, i32) = (12000, 180000);
/// `ServerLevel.<clinit>@27-36`: `RAIN_DURATION = UniformInt.of(12000, 24000)`.
pub const RAIN_DURATION: (i32, i32) = (12000, 24000);
/// `ServerLevel.<clinit>@39-48`: `THUNDER_DELAY = UniformInt.of(12000, 180000)`.
pub const THUNDER_DELAY: (i32, i32) = (12000, 180000);
/// `ServerLevel.<clinit>@51-60`: `THUNDER_DURATION = UniformInt.of(3600, 15600)`.
pub const THUNDER_DURATION: (i32, i32) = (3600, 15600);

/// `advanceWeatherCycle@282`/`@297`/`@337`/`@352`: `0.00999999977648258f`, the ramp's one step.
pub const LEVEL_STEP: f32 = 0.01f32;
/// `Mth.clamp`'s bounds for both levels (`advanceWeatherCycle@309-311`, `@364-366`).
pub const LEVEL_MIN: f32 = 0.0f32;
/// The top of both levels (`advanceWeatherCycle@310`/`@365`).
pub const LEVEL_MAX: f32 = 1.0f32;
/// `Level.isRaining@13-17`: `(double) getRainLevel(1.0f) > 0.2` — the threshold is a `double`.
pub const RAINING_LEVEL: f64 = 0.2;
/// `Level.isThundering@13-17`: `(double) getThunderLevel(1.0f) > 0.9`.
pub const THUNDERING_LEVEL: f64 = 0.9;

/// `Biome.warmEnoughToRain@6-9`: `getTemperature(pos, seaLevel) >= 0.15f`.
pub const SNOW_TEMPERATURE: f32 = 0.15f32;
/// `Biome.getHeightAdjustedTemperature@16-20`: the falloff starts `seaLevel + 17`.
pub const TEMPERATURE_FALLOFF_START: i32 = 17;
/// `@76`: `0.0500000007450581f`, the per-block falloff's numerator.
pub const TEMPERATURE_FALLOFF: f32 = 0.05f32;
/// `@79`: `40f`, its divisor — the jar divides, so the port divides.
pub const TEMPERATURE_FALLOFF_DIVISOR: f32 = 40.0f32;
/// `@39`/`@48`: the temperature noise is sampled at `x / 93.0` and `z / 93.0`.
pub const TEMPERATURE_NOISE_SCALE: f32 = 93.0f32;
/// `@56`: `8.0d`, the noise's amplitude before it is narrowed to `f32`.
pub const TEMPERATURE_NOISE_AMPLITUDE: f64 = 8.0;

/// `Biome.shouldFreeze@39-41` and `Biome.shouldSnow@42-44`: block light `>= 10` stops both writes.
pub const PRECIPITATION_LIGHT_LIMIT: i32 = 10;
/// `IceBlock.randomTick@8-15`: melt when `getBrightness(BLOCK, pos) > 11 - lightDampening`.
pub const ICE_MELT_LIGHT: i32 = 11;
/// `SnowLayerBlock` tops out at 8 layers; `tickPrecipitation@129-131` writes `Math.min(max, 8)`.
pub const SNOW_LAYERS_MAX: i32 = 8;
/// `CauldronBlock.shouldHandlePrecipitation@16-19`: rain `nextFloat() < 0.05f`.
pub const CAULDRON_RAIN_CHANCE: f32 = 0.05f32;
/// `CauldronBlock.shouldHandlePrecipitation@44-47`: snow `nextFloat() < 0.1f`.
pub const CAULDRON_SNOW_CHANCE: f32 = 0.1f32;
/// `LayeredCauldronBlock.handlePrecipitation@22`: level 3 is full and never cycles.
pub const CAULDRON_FULL_LEVEL: u8 = 3;
/// `ServerLevel.tickChunk@45-52`: 16 `nextInt(48) == 0` draws per chunk, each a precipitation tick.
pub const PRECIPITATION_TRIES: i32 = 16;
/// `ServerLevel.tickChunk@45-47`: the draw's bound.
pub const PRECIPITATION_ODDS: i32 = 48;
/// `ServerLevel.tickThunder@52-60`: one strike per chunk tick when `nextInt(100000) == 0`.
pub const LIGHTNING_ODDS: i32 = 100000;
/// `LightningBolt.tick@133`: a normal-or-hard strike asks for `spawnFire(4)`.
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
    /// The Nether and the End: `canHaveWeather() == false`, so the clock never runs and the levels
    /// stay at zero (`advanceWeatherCycle@5-9` returns before the ramps).
    pub const NO_SKY: Self = Self { can_have_weather: false, advance_weather: true, max_snow_height: SNOW_LAYERS_MAX };
}

/// The biome's precipitation; `NONE` is a warm or dry biome, not "no weather".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precipitation {
    None,
    Rain,
    Snow,
}

/// The sky's nine numbers: three countdowns, two switches, and the level pair the ramp lerps.
#[derive(Clone, Copy, Debug, PartialEq)]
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

impl Sky {
    /// A fresh world: clear, every timer at zero, both levels at zero.
    pub const CLEAR: Self = Self {
        clear_weather_time: 0,
        thunder_time: 0,
        rain_time: 0,
        thundering: false,
        raining: false,
        rain_level: 0.0,
        thunder_level: 0.0,
        o_rain_level: 0.0,
        o_thunder_level: 0.0,
    };

    /// `ServerLevel.advanceWeatherCycle@0-558`, one tick. `sample` is `IntProvider.sample`: it gets
    /// the inclusive `UniformInt` bounds the jar asks for and returns the drawn timer.
    ///
    /// The order is the jar's: the clear-weather branch writes the *toggled* timers before the
    /// switches clear; both switches toggle only on the tick their timer reaches zero; a timer
    /// already at zero is re-drawn; and the two levels ramp even on a tick where the rules froze
    /// the timers, because the ramp reads the stored switch (`@266`/`@325`).
    pub fn advance(&mut self, rules: SkyRules, mut sample: impl FnMut((i32, i32)) -> i32) {
        if !rules.can_have_weather {
            return;
        }
        if rules.advance_weather {
            if self.clear_weather_time > 0 {
                self.clear_weather_time -= 1;
                self.thunder_time = if self.thundering { 0 } else { 1 };
                self.rain_time = if self.raining { 0 } else { 1 };
                self.thundering = false;
                self.raining = false;
            } else {
                if self.thunder_time > 0 {
                    self.thunder_time -= 1;
                    if self.thunder_time == 0 {
                        self.thundering = !self.thundering;
                    }
                } else {
                    let bounds = if self.thundering { THUNDER_DURATION } else { THUNDER_DELAY };
                    self.thunder_time = sample(bounds);
                }
                if self.rain_time > 0 {
                    self.rain_time -= 1;
                    if self.rain_time == 0 {
                        self.raining = !self.raining;
                    }
                } else {
                    let bounds = if self.raining { RAIN_DURATION } else { RAIN_DELAY };
                    self.rain_time = sample(bounds);
                }
            }
        }
        self.o_thunder_level = self.thunder_level;
        let step = if self.thundering { LEVEL_STEP } else { -LEVEL_STEP };
        self.thunder_level = (self.thunder_level + step).clamp(LEVEL_MIN, LEVEL_MAX);
        self.o_rain_level = self.rain_level;
        let step = if self.raining { LEVEL_STEP } else { -LEVEL_STEP };
        self.rain_level = (self.rain_level + step).clamp(LEVEL_MIN, LEVEL_MAX);
    }

    /// `Level.getRainLevel(delta)` (`@0-13`): `Mth.lerp(delta, oRainLevel, rainLevel)`.
    #[inline]
    pub fn rain_level_at(&self, delta: f32) -> f32 {
        lerp(delta, self.o_rain_level, self.rain_level)
    }

    /// `Level.getThunderLevel(delta)` (`@0-19`): the thunder lerp times the rain lerp.
    #[inline]
    pub fn thunder_level_at(&self, delta: f32) -> f32 {
        lerp(delta, self.o_thunder_level, self.thunder_level) * self.rain_level_at(delta)
    }

    /// `Level.isRaining@0-26`: `canHaveWeather && (double) getRainLevel(1.0f) > 0.2`.
    #[inline]
    pub fn is_raining(&self, rules: SkyRules) -> bool {
        rules.can_have_weather && f64::from(self.rain_level_at(1.0f32)) > RAINING_LEVEL
    }

    /// `Level.isThundering@0-26`: `canHaveWeather && (double) getThunderLevel(1.0f) > 0.9`.
    #[inline]
    pub fn is_thundering(&self, rules: SkyRules) -> bool {
        rules.can_have_weather && f64::from(self.thunder_level_at(1.0f32)) > THUNDERING_LEVEL
    }
}

/// `Mth.lerp(FFF)` (`@0-8`): `start + delta * (end - start)`, one rounding per operation.
#[inline]
pub fn lerp(delta: f32, start: f32, end: f32) -> f32 {
    start + delta * (end - start)
}

/// `Biome.getHeightAdjustedTemperature(pos, seaLevel)` (`@0-86`).
///
/// The temperature modifier is applied first (`@1-15`, a per-biome noise the caller has already
/// applied), then, above `seaLevel + 17`, the jar *adds the height term to the noise before the
/// falloff*: `f - (((noise * 8 + y) - (seaLevel + 17)) * 0.05f / 40f)`. The noise is `f32`-narrowed
/// after the `* 8.0d` (`@56-61`).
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
pub fn warm_enough_to_rain(temperature: f32) -> bool {
    temperature >= SNOW_TEMPERATURE
}

/// `Biome.coldEnoughToSnow` (`@0-15`): the negation, so exactly 0.15 is rain, not snow.
#[inline]
pub fn cold_enough_to_snow(temperature: f32) -> bool {
    !warm_enough_to_rain(temperature)
}

/// `Biome.getPrecipitationAt(pos, seaLevel)` (`@0-30`): the biome's own precipitation, split by
/// temperature. `None` when the biome has none.
#[inline]
pub fn biome_precipitation(has_precipitation: bool, temperature: f32) -> Precipitation {
    if !has_precipitation {
        return Precipitation::None;
    }
    if cold_enough_to_snow(temperature) {
        Precipitation::Snow
    } else {
        Precipitation::Rain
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
    pub y: i32,
    pub top_y: i32,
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
    /// `Level.precipitationAt` (`@0-69`): rain, in the sky, over a cold-enough biome.
    pub fn precipitation_at(&self, rules: SkyRules, column: &Column) -> Precipitation {
        if !self.is_raining(rules) {
            return Precipitation::None;
        }
        if !column.sky_visible || column.blocked {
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
        let raining = self.is_raining(rules);
        if !raining {
            return Effect { freeze_below, snow: SnowStep::None, below: Precipitation::None };
        }
        let mut snow = SnowStep::None;
        if rules.max_snow_height > 0 {
            let top_temperature =
                temperature_at(column.base_temperature, column.temperature_noise, column.top_y, column.sea_level);
            let snows = column.top_in_build_height
                && column.top_block_light < PRECIPITATION_LIGHT_LIMIT as u8
                && biome_precipitation(column.has_precipitation, top_temperature) == Precipitation::Snow
                && matches!(column.top, TopState::Air | TopState::Snow(_));
            if snows {
                snow = match column.top {
                    TopState::Snow(layers) if i32::from(layers) < rules.max_snow_height.min(SNOW_LAYERS_MAX) => {
                        SnowStep::Layer(layers + 1)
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

/// `CauldronBlock.shouldHandlePrecipitation@0-58`: one `nextFloat` roll, `0.05f` for rain and
/// `0.1f` for snow; `NONE` never fills. `fcmpg`/`ifge` makes the test strict, so exactly `0.05f`
/// does not fill.
#[inline]
pub fn cauldron_fills(precipitation: Precipitation, roll: f32) -> bool {
    match precipitation {
        Precipitation::Rain => roll < CAULDRON_RAIN_CHANCE,
        Precipitation::Snow => roll < CAULDRON_SNOW_CHANCE,
        Precipitation::None => false,
    }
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
pub fn lightning_strikes(raining: bool, thundering: bool, roll: i32) -> bool {
    raining && thundering && roll == 0
}

/// `LightningBolt.tick@111-134`: the fire a strike asks for, `4` on normal or hard, else none.
#[inline]
pub fn strike_fire_spread(difficulty: Difficulty) -> u32 {
    match difficulty {
        Difficulty::Normal | Difficulty::Hard => LIGHTNING_FIRE_SPREAD,
        _ => 0,
    }
}

/// The three difficulties the strike's fire depends on (`Difficulty.NORMAL`/`HARD` at `@119-129`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Peaceful,
    Easy,
    Normal,
    Hard,
}

/// `LightningBolt.spawnFire@0-77`: the strike writes fire at its own cell when the ground lets fire
/// spread there, the cell is air, and the fire state survives. `visual_only` is
/// `setVisualOnly(true)`, which returns before any of it.
#[inline]
pub fn strike_ignites(visual_only: bool, can_spread_fire: bool, air: bool, fire_survives: bool) -> bool {
    !visual_only && can_spread_fire && air && fire_survives
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One tick with a scripted sampler: the bounds it is handed are part of the observation.
    fn tick(sky: &mut Sky, rules: SkyRules, returns: &mut dyn Iterator<Item = i32>, bounds: &mut Vec<(i32, i32)>) {
        sky.advance(rules, |b| {
            bounds.push(b);
            returns.next().expect("sampler ran dry")
        });
    }

    #[test]
    fn the_clock_toggles_on_the_tick_a_timer_reaches_zero() {
        let mut sky = Sky { rain_time: 2, ..Sky::CLEAR };
        let mut one = std::iter::once(7);
        let mut bounds = Vec::new();
        // thunder_time is 0, so the thunder timer is drawn first (THUNDER_DELAY), then rain 2 -> 1.
        tick(&mut sky, SkyRules::OVERWORLD, &mut one, &mut bounds);
        assert_eq!(sky.thunder_time, 7);
        assert_eq!(sky.rain_time, 1);
        assert!(!sky.raining);
        assert_eq!(bounds, vec![THUNDER_DELAY]);
        // rain 1 -> 0: the switch toggles, and nothing is drawn.
        let mut bounds = Vec::new();
        sky.advance(SkyRules::OVERWORLD, |b| {
            bounds.push(b);
            panic!("no draw expected")
        });
        assert_eq!(sky.rain_time, 0);
        assert!(sky.raining, "rain toggles the tick it reaches zero");
        assert!(!sky.thundering, "the thunder timer is still counting");
        assert_eq!(bounds, Vec::new());
    }

    #[test]
    fn a_skyless_dimension_never_advances() {
        let mut sky = Sky { rain_time: 5, raining: true, rain_level: 1.0, o_rain_level: 1.0, ..Sky::CLEAR };
        let before = sky;
        let mut none = std::iter::empty();
        let mut bounds = Vec::new();
        tick(&mut sky, SkyRules::NO_SKY, &mut none, &mut bounds);
        assert_eq!(sky, before);
        assert!(bounds.is_empty());
        assert!(!sky.is_raining(SkyRules::NO_SKY), "canHaveWeather gates isRaining");
    }
}

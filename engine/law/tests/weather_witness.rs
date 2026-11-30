//! The sky's witness: one row, one observation, one provenance.
//!
//! Every row states where its numbers come from. `jar:Class.method@offset` is read from
//! `minecraft-26.2-server.jar` (`META-INF/versions/26.2/server-26.2.jar`, class major 69) with a
//! class-file reader kept outside the crate: the citation names the instruction offsets, so a
//! disputed row is re-read, not argued about. `derived:` rows name a file and line of the crate.
//! No row is a guess, and no expected value was taken from running this port.

use law::weather::{
    cauldron_fills, cauldron_level_fills, ice_melts, lerp, lightning_strikes, strike_fire_spread,
    strike_ignites, temperature_at, warm_enough_to_rain, cold_enough_to_snow, biome_precipitation,
    Column, Difficulty, Precipitation, Sky, SkyRules, SnowStep, TopState,
};

fn h32(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap_or_else(|_| panic!("not hex: {s}")))
}

fn hex(x: f32) -> String {
    format!("{:08x}", x.to_bits())
}

fn int(s: &str) -> i32 {
    s.parse().unwrap_or_else(|_| panic!("not an int: {s}"))
}

fn flag(s: &str) -> bool {
    match s {
        "0" => false,
        "1" => true,
        _ => panic!("not a flag: {s}"),
    }
}

fn precipitation(s: &str) -> Precipitation {
    match s {
        "0" => Precipitation::None,
        "1" => Precipitation::Rain,
        "2" => Precipitation::Snow,
        _ => panic!("not a precipitation: {s}"),
    }
}

fn top_state(kind: &str, layers: &str) -> TopState {
    match kind {
        "air" => TopState::Air,
        "snow" => TopState::Snow(layers.parse().unwrap()),
        "other" => TopState::Other,
        _ => panic!("not a top state: {kind}"),
    }
}

fn snow_step(s: &str) -> SnowStep {
    match s {
        "none" => SnowStep::None,
        "place" => SnowStep::Place,
        _ => SnowStep::Layer(s["layers:".len()..].parse().unwrap()),
    }
}

/// A settled sky at one level: both level pairs equal, so every query reads that level.
fn settled(rain_level: f32) -> Sky {
    Sky {
        rain_level,
        o_rain_level: rain_level,
        thunder_level: rain_level,
        o_thunder_level: rain_level,
        ..Sky::CLEAR
    }
}

/// One row is one observation, and every row must say where it came from.
fn provenance<'a>(row: &[&'a str], line: usize) -> &'a str {
    let last = row.last().copied().unwrap_or("");
    let jar = last.starts_with("jar:") && last.contains('@');
    let derived = last.starts_with("derived:") && last.contains(".rs:");
    assert!(jar || derived, "row {line} states no provenance: {last}");
    last
}

#[test]
fn weather_witness() {
    let mut rows = 0usize;
    let mut tags = std::collections::BTreeMap::new();
    for (line, text) in include_str!("data/weather.tsv").lines().enumerate() {
        if text.trim().is_empty() || text.trim_start().starts_with('#') {
            continue;
        }
        rows += 1;
        let f: Vec<&str> = text.split('\t').map(str::trim).collect();
        provenance(&f, line);
        *tags.entry(f[0]).or_insert(0usize) += 1;
        match f[0] {
            // `ServerLevel.advanceWeatherCycle`, one tick. The scripted sampler states the bounds the
            // jar asks for and the value it returns; the row states the state after the tick.
            "SKY" => {
                assert_eq!(f.len(), 23, "row {line}");
                let rules = match f[1] {
                    "ow" => SkyRules::OVERWORLD,
                    "frozen" => SkyRules { advance_weather: false, ..SkyRules::OVERWORLD },
                    "nosky" => SkyRules::NO_SKY,
                    other => panic!("row {line}: unknown rules {other}"),
                };
                let mut sky = Sky {
                    clear_weather_time: int(f[2]),
                    thunder_time: int(f[3]),
                    rain_time: int(f[4]),
                    thundering: flag(f[5]),
                    raining: flag(f[6]),
                    rain_level: h32(f[7]),
                    o_rain_level: h32(f[7]),
                    thunder_level: h32(f[8]),
                    o_thunder_level: h32(f[8]),
                };
                let mut scripted: Vec<((i32, i32), i32)> = Vec::new();
                if f[9] != "-" {
                    scripted.push(((int(f[9]), int(f[10])), int(f[11])));
                }
                if f[12] != "-" {
                    scripted.push(((int(f[12]), int(f[13])), int(f[14])));
                }
                let mut seen: Vec<(i32, i32)> = Vec::new();
                sky.advance(rules, |bounds| {
                    seen.push(bounds);
                    let (expected, returns) = scripted[seen.len() - 1];
                    assert_eq!(bounds, expected, "row {line}: the sampler's bounds");
                    returns
                });
                assert_eq!(seen.len(), scripted.len(), "row {line}: sampler calls");
                assert_eq!(sky.clear_weather_time, int(f[15]), "row {line} clear");
                assert_eq!(sky.thunder_time, int(f[16]), "row {line} thunder_time");
                assert_eq!(sky.rain_time, int(f[17]), "row {line} rain_time");
                assert_eq!(sky.thundering, flag(f[18]), "row {line} thundering");
                assert_eq!(sky.raining, flag(f[19]), "row {line} raining");
                assert_eq!(hex(sky.rain_level), f[20], "row {line} rain_level");
                assert_eq!(hex(sky.thunder_level), f[21], "row {line} thunder_level");
            }
            // `Level.getRainLevel(delta)` = `Mth.lerp(delta, oRainLevel, rainLevel)`.
            "LEVEL" => {
                assert_eq!(f.len(), 6, "row {line}");
                assert_eq!(hex(lerp(h32(f[1]), h32(f[2]), h32(f[3]))), f[4], "row {line}");
            }
            // `Level.isRaining`: the level, `canHaveWeather`, and the answer.
            "RAINING" => {
                assert_eq!(f.len(), 5, "row {line}");
                let rules = SkyRules { can_have_weather: flag(f[2]), ..SkyRules::OVERWORLD };
                let sky = settled(h32(f[1]));
                assert_eq!(hex(sky.rain_level_at(1.0)), f[1], "row {line}: a settled level");
                assert_eq!(sky.is_raining(rules), flag(f[3]), "row {line}");
            }
            // `Level.getThunderLevel(delta)`: the thunder lerp times the rain lerp.
            "TLEVEL" => {
                assert_eq!(f.len(), 8, "row {line}");
                let sky = Sky {
                    o_thunder_level: h32(f[2]),
                    thunder_level: h32(f[3]),
                    o_rain_level: h32(f[4]),
                    rain_level: h32(f[5]),
                    ..Sky::CLEAR
                };
                assert_eq!(hex(sky.thunder_level_at(h32(f[1]))), f[6], "row {line}");
            }
            // `Biome.getHeightAdjustedTemperature`.
            "TEMP" => {
                assert_eq!(f.len(), 7, "row {line}");
                let noise: f64 = f[2].parse().unwrap();
                assert_eq!(hex(temperature_at(h32(f[1]), noise, int(f[3]), int(f[4]))), f[5], "row {line}");
            }
            // `Level.precipitationAt`: the sky, the three gates, and the biome's temperature.
            "PRECIP" => {
                assert_eq!(f.len(), 8, "row {line}");
                let rules = SkyRules::OVERWORLD;
                let sky = settled(h32(f[1]));
                let column = Column {
                    sky_visible: flag(f[2]),
                    blocked: flag(f[3]),
                    has_precipitation: flag(f[4]),
                    base_temperature: h32(f[5]),
                    temperature_noise: 0.0,
                    sea_level: 63,
                    y: 0,
                    top_y: 0,
                    below_y: -1,
                    top_block_light: 0,
                    below_block_light: 0,
                    top: TopState::Air,
                    below_water: false,
                    below_liquid_block: false,
                    below_open_water: false,
                    top_in_build_height: true,
                    below_in_build_height: true,
                };
                assert_eq!(sky.precipitation_at(rules, &column), precipitation(f[6]), "row {line}");
            }
            // `ServerLevel.tickPrecipitation`: the freeze below, the snow on top, and what the cell
            // below reports to its block.
            "EFFECT" => {
                assert_eq!(f.len(), 22, "row {line}");
                let rules = SkyRules { max_snow_height: int(f[2]), ..SkyRules::OVERWORLD };
                let sky = settled(h32(f[1]));
                let column = Column {
                    sky_visible: true,
                    blocked: false,
                    has_precipitation: flag(f[14]),
                    base_temperature: h32(f[15]),
                    temperature_noise: f[16].parse().unwrap(),
                    sea_level: int(f[17]),
                    y: int(f[3]),
                    top_y: int(f[3]),
                    below_y: int(f[4]),
                    top_block_light: int(f[5]) as u8,
                    below_block_light: int(f[6]) as u8,
                    top: top_state(f[7], f[8]),
                    top_in_build_height: flag(f[9]),
                    below_in_build_height: flag(f[10]),
                    below_water: flag(f[11]),
                    below_liquid_block: flag(f[12]),
                    below_open_water: flag(f[13]),
                };
                let effect = sky.effect_at(rules, &column);
                assert_eq!(effect.freeze_below, flag(f[18]), "row {line} freeze");
                assert_eq!(effect.snow, snow_step(f[19]), "row {line} snow");
                assert_eq!(effect.below, precipitation(f[20]), "row {line} below");
            }
            // `IceBlock.randomTick`.
            "ICE" => {
                assert_eq!(f.len(), 5, "row {line}");
                assert_eq!(ice_melts(int(f[1]) as u8, int(f[2]) as u8), flag(f[3]), "row {line}");
            }
            // `CauldronBlock.shouldHandlePrecipitation`.
            "CAULDRON" => {
                assert_eq!(f.len(), 5, "row {line}");
                assert_eq!(cauldron_fills(precipitation(f[1]), h32(f[2])), flag(f[3]), "row {line}");
            }
            // `LayeredCauldronBlock.handlePrecipitation`.
            "CLEVEL" => {
                assert_eq!(f.len(), 7, "row {line}");
                let next = cauldron_level_fills(int(f[1]) as u8, precipitation(f[2]), precipitation(f[3]), h32(f[4]));
                let expected = if f[5] == "-" { None } else { Some(int(f[5]) as u8) };
                assert_eq!(next, expected, "row {line}");
            }
            // `ServerLevel.tickThunder`.
            "STRIKE" => {
                assert_eq!(f.len(), 6, "row {line}");
                assert_eq!(lightning_strikes(flag(f[1]), flag(f[2]), int(f[3])), flag(f[4]), "row {line}");
            }
            // `LightningBolt.tick`: the fire a strike asks for, by difficulty.
            "SPREAD" => {
                assert_eq!(f.len(), 4, "row {line}");
                let difficulty = match f[1] {
                    "0" => Difficulty::Peaceful,
                    "1" => Difficulty::Easy,
                    "2" => Difficulty::Normal,
                    "3" => Difficulty::Hard,
                    other => panic!("row {line}: unknown difficulty {other}"),
                };
                assert_eq!(strike_fire_spread(difficulty), int(f[2]) as u32, "row {line}");
            }
            // `LightningBolt.spawnFire`: the four gates before fire is written.
            "IGNITE" => {
                assert_eq!(f.len(), 7, "row {line}");
                assert_eq!(
                    strike_ignites(flag(f[1]), flag(f[2]), flag(f[3]), flag(f[4])),
                    flag(f[5]),
                    "row {line}"
                );
            }
            other => panic!("row {line}: unknown tag {other}"),
        }
    }
    assert!(rows >= 80, "the table is short: {rows} rows");
    for tag in [
        "SKY", "LEVEL", "RAINING", "TLEVEL", "TEMP", "PRECIP", "EFFECT", "ICE", "CAULDRON", "CLEVEL", "STRIKE",
        "SPREAD", "IGNITE",
    ] {
        assert!(tags.contains_key(tag), "no {tag} rows");
    }
}

/// The temperature's two answers are one `fcmpl` apart, and exactly `0.15f` is rain.
#[test]
fn the_fifteen_hundredths_line_is_one_f32_step_wide() {
    let warm = 0.15f32;
    let cold = f32::from_bits(warm.to_bits() - 1);
    assert!(warm_enough_to_rain(warm) && !cold_enough_to_snow(warm));
    assert!(!warm_enough_to_rain(cold) && cold_enough_to_snow(cold));
    assert_eq!(biome_precipitation(true, warm), Precipitation::Rain);
    assert_eq!(biome_precipitation(true, cold), Precipitation::Snow);
    assert_eq!(biome_precipitation(false, cold), Precipitation::None);
}

/// A hundred ticks of rain land one ULP short of 1.0; the clamp holds the sky there afterwards.
#[test]
fn the_ramp_is_a_hundred_steps_and_lands_one_ulp_short() {
    let mut sky = Sky { raining: true, thundering: true, ..Sky::CLEAR };
    for _ in 0..100 {
        sky.advance(SkyRules::OVERWORLD, |_| 12000);
    }
    assert_eq!(hex(sky.rain_level), "3f7ffff5", "100 steps of +0.01f");
    assert_eq!(hex(sky.thunder_level), "3f7ffff5");
    sky.advance(SkyRules::OVERWORLD, |_| 12000);
    assert_eq!(sky.rain_level, 1.0f32, "the clamp's top");
    assert!(sky.is_raining(SkyRules::OVERWORLD));
}

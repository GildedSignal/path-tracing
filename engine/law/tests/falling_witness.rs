//! The falling-block witness for the kinds other than the anvil: which blocks fall, which of them
//! hurt, and the gate they land on.
//!
//! Every row of `data/falling_kind.tsv` is one observation and carries its provenance in its last
//! column: `jar:<Class>.<method>@<first>-<last>` is that bytecode range of the 26.2 server artefact,
//! evaluated for the row's inputs; `derived:` names the law whose composition of those constants the
//! row pins. A row without provenance, or a kind this file does not know, fails.
#[path = "support/walk.rs"]
mod walk;

use law::falling::{
    self, AnvilStage, LandingContext, LandingOutcome, ANVIL_HURT, ANVIL_MAX_DAMAGE,
    ANVIL_PER_DISTANCE, DELAY_AFTER_PLACE, INERT_HURT,
};
use law::Vec3;

/// A landing that would place if the ground were under it and nothing disagreed: the row's input
/// unless the row says otherwise.
fn gate_base() -> LandingContext {
    LandingContext {
        on_ground: false,
        in_water: false,
        landing_is_moving_piston: false,
        cancel_drop: false,
        landing_can_be_replaced: true,
        carried_can_survive: true,
        below_is_free: false,
        is_concrete_powder: false,
        carried_has_waterlogged: false,
        landing_fluid_is_water: false,
        drop_item: true,
        entity_drops_gamerule: true,
        set_block_succeeded: true,
    }
}

fn number(field: &str) -> i32 {
    field.parse().unwrap_or_else(|_| panic!("falling row field {field:?} is not a number"))
}

fn decimal(field: &str) -> f64 {
    field.parse().unwrap_or_else(|_| panic!("falling row field {field:?} is not a decimal"))
}

fn flag(field: &str) -> bool {
    match field {
        "0" => false,
        "1" => true,
        other => panic!("falling row flag {other:?} is not 0 or 1"),
    }
}

fn stage(word: &str) -> AnvilStage {
    match word {
        "intact" => AnvilStage::Intact,
        "chipped" => AnvilStage::Chipped,
        "damaged" => AnvilStage::Damaged,
        "broken" => AnvilStage::Broken,
        other => panic!("unknown anvil stage {other:?}"),
    }
}

fn provenance(token: &str, row: &str) {
    assert!(
        token.starts_with("jar:") || token.starts_with("derived:") || token.starts_with("recording:"),
        "row has no provenance: {row}"
    );
}

#[test]
fn falling_kind_rows_hold() {
    let mut rows = 0usize;
    let mut kinds = [0usize; 12];
    for row in walk::rows!("data/falling_kind.tsv", kinds) {
        let f = row.fields();
        let at = format!("{row:?}");
        provenance(f.last().copied().unwrap_or(""), &at);
        rows += 1;
        match f[0] {
            // DELAY <ticks>
            "DELAY" => {
                kinds[0] += 1;
                assert_eq!(DELAY_AFTER_PLACE, number(f[1]), "{at}");
            }
            // HURT <kind> <per distance> <max>
            "HURT" => {
                kinds[1] += 1;
                let seen = match f[1] {
                    "anvil" => ANVIL_HURT,
                    "stalactite" => {
                        let (per, max) = falling::stalactite_hurt(70, 64);
                        Some((per, max))
                    }
                    "sand" | "gravel" | "concrete_powder" | "suspicious_sand" => INERT_HURT,
                    other => panic!("{at}: unknown falling kind {other}"),
                };
                let (per, max) = seen.map_or((0.0f32, 0), |(per, max)| (per, max));
                assert_eq!((per as f64, max), (decimal(f[2]), number(f[3])), "{at}");
                assert_eq!((ANVIL_PER_DISTANCE as f64, ANVIL_MAX_DAMAGE), (2.0, 40), "{at}: the anvil's row");
            }
            // DAMAGE <per distance> <max> <cells> <damage>
            "DAMAGE" => {
                kinds[2] += 1;
                assert_eq!(
                    falling::fall_damage(number(f[3]), decimal(f[1]) as f32, number(f[2])) as f64,
                    decimal(f[4]),
                    "{at}"
                );
            }
            // CELLS <fall distance> <cells>
            "CELLS" => {
                kinds[3] += 1;
                assert_eq!(falling::fall_distance_cells(decimal(f[1])), number(f[2]), "{at}");
            }
            // DISCARD <time> <block y> <min y> <max y> <discards>
            "DISCARD" => {
                kinds[4] += 1;
                assert_eq!(
                    falling::discards(number(f[1]), number(f[2]), number(f[3]), number(f[4])),
                    flag(f[5]),
                    "{at}"
                );
            }
            // FREE <air> <fire> <liquid> <replaceable> <free>
            "FREE" => {
                kinds[5] += 1;
                assert_eq!(
                    falling::is_free(flag(f[1]), flag(f[2]), flag(f[3]), flag(f[4])),
                    flag(f[5]),
                    "{at}"
                );
            }
            // STALACTITE <break y> <tip y> <per distance> <max>
            "STALACTITE" => {
                kinds[6] += 1;
                let (per, max) = falling::stalactite_hurt(number(f[1]), number(f[2]));
                assert_eq!((per as f64, max), (decimal(f[3]), number(f[4])), "{at}");
            }
            // DAMP <vx> <vy> <vz> <vx out> <vy out> <vz out>
            "DAMP" => {
                kinds[7] += 1;
                let seen = falling::damp_landing_velocity(Vec3::new(decimal(f[1]), decimal(f[2]), decimal(f[3])));
                let want = Vec3::new(f64::from_bits(u64::from_str_radix(f[4], 16).unwrap()), f64::from_bits(u64::from_str_radix(f[5], 16).unwrap()), f64::from_bits(u64::from_str_radix(f[6], 16).unwrap()));
                assert_eq!(seen, want, "{at}");
                // One rule, two callers: the damped landing is the same `0.7, -0.5, 0.7` a primed
                // body takes when it touches down (`tnt::GROUND_DAMP`).
                assert_eq!(seen, Vec3::new(decimal(f[1]) * 0.7, decimal(f[2]) * -0.5, decimal(f[3]) * 0.7), "{at}");
            }
            // STAGE <stage> <stage after damage>
            "STAGE" => {
                kinds[8] += 1;
                assert_eq!(stage(f[1]).damage(), stage(f[2]), "{at}");
            }
            // SOLIDIFY <cell is water> <mask> <solidifies>
            "SOLIDIFY" => {
                kinds[9] += 1;
                let mask: Vec<char> = f[2].chars().collect();
                assert_eq!(mask.len(), 6, "{at}: one bit per face, Down first");
                let neighbours = std::array::from_fn(|i| mask[i] == '1');
                assert_eq!(
                    falling::concrete_powder_should_solidify(flag(f[1]), neighbours),
                    flag(f[3]),
                    "{at}"
                );
            }
            // GATE <on ground> <concrete> <in water> <lands>
            //
            // The landing branch is entered by the ground, or by `bl2`: concrete powder whose own
            // cell holds water. Water alone never lands a fall (`tick @242-253`).
            "GATE" => {
                kinds[10] += 1;
                let ctx = LandingContext {
                    on_ground: flag(f[1]),
                    is_concrete_powder: flag(f[2]),
                    in_water: flag(f[3]),
                    ..gate_base()
                };
                assert_eq!(
                    falling::resolve_landing(ctx) != LandingOutcome::Airborne,
                    flag(f[4]),
                    "{at}"
                );
            }
            // COLOR <powder> <concrete>
            "COLOR" => {
                kinds[11] += 1;
                assert_eq!(falling::concrete_of(f[1]), f[2], "{at}");
            }
            other => panic!("{at}: unknown row kind {other}"),
        }
    }
    assert_eq!(rows, 42, "expected all 42 falling-kind rows executed");
    assert!(kinds.iter().all(|&seen| seen > 0), "a row kind was never exercised: {kinds:?}");
}

/// The anvil's degradation is a roll against the cell count, and the row that decides it is the
/// same for every anvil stage: `nextFloat() < 0.05f + cells * 0.05f`.
#[test]
fn an_anvil_wears_on_a_roll_and_never_without_a_hit() {
    assert!(falling::anvil_degrades(1, 0.0));
    assert!(!falling::anvil_degrades(1, 0.1));
    assert!(falling::anvil_degrades(10, 0.5));
    assert!(!falling::anvil_degrades(10, 0.55));
    // The damage a kind leaves is a number of cells over its own per-distance, floored and capped:
    // an anvil from ten cells hurts `min(floor(10 * 2.0), 40)` and no more.
    assert_eq!(falling::fall_damage(10, ANVIL_PER_DISTANCE, ANVIL_MAX_DAMAGE) as f64, 20.0);
}

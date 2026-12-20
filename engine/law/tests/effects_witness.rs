//! The effect book, judged against `tests/data/effects.tsv` and the jar it was read from.
//!
//! `effects.rs` keeps one [`effects::Row`] per effect: the registration data `MobEffects.<clinit>`
//! passes, the `shouldApplyEffectTickThisTick` rule, and the `applyEffectTick` / `onMobRemoved` /
//! `onMobHurt` answers. This file holds that table and the law side by side: every column of every
//! row is read back out of the module, the census rows are all present, and each verb is played as
//! state in → state out — a village's bad omen becomes a raid omen, a fire hit is refused under fire
//! resistance and lands once it expires, luck sums its modifiers, invisibility zeroes the waypoint
//! range, and the three removal events and the hurt event take the draws the jar takes.
#[path = "support/walk.rs"]
mod walk;

use law::core::{self, Hit};
use law::effects::{
    self, Ask, Category, Cover, EffectKind, Hurt, MobEffectInstance, Neighbours, Omen, Operation,
    Removal, Removed, TickRule, Verb, Viewer, RAID_OMEN_DURATION, TRIAL_OMEN_DURATION,
};
use law::math::JavaRandom;
use law::PlayerState;

const COLUMNS: [&str; 13] = [
    "effect", "name", "category", "colour", "particle", "sound", "blend", "attribute", "tick", "verb", "removed", "hurt",
    "fire",
];

fn table() -> walk::Table<'static, 'static> {
    walk::rows!("data/effects.tsv").names(&COLUMNS)
}

fn kind(row: &walk::Row<'_, '_>) -> EffectKind {
    let name = row.text("name");
    EffectKind::by_name(name).unwrap_or_else(|| panic!("{row}: no effect row named `{name}`"))
}

fn category(text: &str) -> Category {
    match text {
        "beneficial" => Category::Beneficial,
        "harmful" => Category::Harmful,
        "neutral" => Category::Neutral,
        other => panic!("category `{other}`"),
    }
}

fn choice(text: &str) -> Option<&str> {
    (text != "-").then_some(text)
}

fn blend(text: &str) -> Option<(i32, i32, i32)> {
    let text = choice(text)?;
    let parts: Vec<i32> = text.split('/').map(|part| part.parse().expect("blend tick")).collect();
    assert_eq!(parts.len(), 3, "blend `{text}`");
    Some((parts[0], parts[1], parts[2]))
}

fn operation(text: &str) -> Operation {
    match text {
        "add_value" => Operation::AddValue,
        "add_multiplied_total" => Operation::AddMultipliedTotal,
        other => panic!("operation `{other}`"),
    }
}

fn tick(text: &str) -> TickRule {
    match text {
        "never" => TickRule::Never,
        "every" => TickRule::Every,
        "instant" => TickRule::Instant,
        other => match other.split_once(':') {
            Some(("at", remaining)) => TickRule::AtRemaining(remaining.parse().expect("at: duration")),
            Some(("period", base)) => TickRule::Period(base.parse().expect("period: base")),
            _ => panic!("tick `{other}`"),
        },
    }
}

fn verb(text: &str) -> Verb {
    match text {
        "nothing" => Verb::Nothing,
        "poison" => Verb::Poison,
        "wither" => Verb::Wither,
        "regeneration" => Verb::Regeneration,
        "hunger" => Verb::Hunger,
        "heal" => Verb::Heal,
        "harm" => Verb::Harm,
        "saturation" => Verb::Saturation,
        "absorption" => Verb::Absorption,
        "bad_omen" => Verb::BadOmen,
        "raid_omen" => Verb::RaidOmen,
        other => panic!("verb `{other}`"),
    }
}

fn removed(text: &str) -> Removed {
    match text {
        "-" => Removed::Nothing,
        "gust" => Removed::Gust,
        "cobwebs" => Removed::Cobwebs,
        "slimes" => Removed::Slimes,
        other => panic!("removed `{other}`"),
    }
}

fn hurt(text: &str) -> Hurt {
    match text {
        "-" => Hurt::Nothing,
        "infested" => Hurt::Infested,
        other => panic!("hurt `{other}`"),
    }
}

/// Every registration column of every row, and the row set itself: one line per kind, no hole and no
/// duplicate. The order is `EffectKind::ALL`'s, which is what `EffectKind::row` indexes by, so the table also
/// pins the discriminant order the wire uses; the law's rows come from the jar's generated `effects.tsv`,
/// so this test holds that table to these hand-read columns.
#[test]
fn the_table_is_the_row_set() {
    let rows = table();
    assert_eq!(rows.len(), EffectKind::ALL.len(), "data/effects.tsv");
    for (index, row) in rows.rows().iter().enumerate() {
        assert_eq!(row.kind(), "effect", "{row}");
        let kind = kind(row);
        assert_eq!(kind, EffectKind::ALL[index], "{row}: the row set's order");
        let law = kind.row();
        assert_eq!(law.name, row.text("name"), "{row}");
        assert_eq!(law.category, category(row.text("category")), "{row}");
        assert_eq!(law.colour, row.number::<i32>("colour"), "{row}");
        assert_eq!(law.particle, choice(row.text("particle")), "{row}");
        assert_eq!(law.sound_on_added, choice(row.text("sound")), "{row}");
        assert_eq!(law.blend, blend(row.text("blend")), "{row}");
        match (law.modifier, choice(row.text("attribute"))) {
            (None, None) => {}
            (Some(modifier), Some(text)) => {
                let parts: Vec<&str> = text.split('|').collect();
                assert_eq!(parts.len(), 4, "{row}: `{text}`");
                assert_eq!(modifier.attribute, parts[0], "{row}");
                assert_eq!(modifier.id, parts[1], "{row}");
                assert_eq!(modifier.amount, parts[2].parse::<f64>().expect("amount"), "{row}");
                assert_eq!(modifier.operation, operation(parts[3]), "{row}");
            }
            (law, text) => panic!("{row}: the law states {law:?} and the table `{text:?}`"),
        }
        assert_eq!(law.tick, tick(row.text("tick")), "{row}");
        assert_eq!(law.verb, verb(row.text("verb")), "{row}");
        assert_eq!(law.removed, removed(row.text("removed")), "{row}");
        assert_eq!(law.hurt, hurt(row.text("hurt")), "{row}");
        assert_eq!(law.fire_immune, row.text("fire") == "immune", "{row}");
    }
}

/// The 21 census rows of this lane plus fire resistance, all answerable by name.
#[test]
fn the_census_rows_are_all_present() {
    for name in [
        "bad_omen", "blindness", "breath_of_the_nautilus", "conduit_power", "darkness", "glowing",
        "hero_of_the_village", "infested", "instant_damage", "instant_health", "invisibility", "luck", "nausea",
        "night_vision", "oozing", "raid_omen", "saturation", "trial_omen", "unluck", "weaving", "wind_charged",
        "fire_resistance",
    ] {
        assert!(EffectKind::by_name(name).is_some(), "no row for `{name}`");
    }
    assert_eq!(EffectKind::by_name("speed"), None, "speed is the movement profile's row, not this book's");
}

/// The tick rule as the jar answers it: the first duration each kind fires at, and the two rules that
/// are not a period. `BadOmenMobEffect@0-5` returns true outright; `RaidOmenMobEffect@0-10` answers
/// only at duration 1; the seven registration rows and the four event rows never tick.
#[test]
fn tick_rules_match_the_jar() {
    let first = |kind, amp| {
        let instance = MobEffectInstance::new(kind, 0, amp);
        (1..=1000).find(|duration| instance.should_apply_effect_tick_this_tick(*duration))
    };
    assert_eq!(first(EffectKind::BadOmen, 0), Some(1), "every tick");
    assert_eq!(first(EffectKind::Poison, 2), Some(6), "25 >> 2");
    assert_eq!(first(EffectKind::InstantHealth, 0), Some(1), "duration >= 1");
    for kind in [
        EffectKind::FireResistance, EffectKind::Blindness, EffectKind::NightVision, EffectKind::Nausea,
        EffectKind::Darkness, EffectKind::Glowing, EffectKind::ConduitPower, EffectKind::BreathOfTheNautilus,
        EffectKind::Invisibility, EffectKind::Luck, EffectKind::Unluck, EffectKind::TrialOmen,
        EffectKind::HeroOfTheVillage, EffectKind::Infested, EffectKind::Oozing, EffectKind::Weaving,
        EffectKind::WindCharged,
    ] {
        assert_eq!(first(kind, 0), None, "{kind:?} has no tick");
    }
    // RaidOmen answers at exactly one tick left, not at two and not at zero.
    let instance = MobEffectInstance::new(EffectKind::RaidOmen, 1, 0);
    assert!(instance.should_apply_effect_tick_this_tick(1));
    assert!(!instance.should_apply_effect_tick_this_tick(2));
    assert!(!instance.should_apply_effect_tick_this_tick(0));
}

/// `BadOmenMobEffect.applyEffectTick@31-105`: a player in a village on a difficulty above PEACEFUL
/// trades the omen for a 600-tick raid omen at its own amplifier, and a raid already at the maximum
/// omen level refuses it.
#[test]
fn a_village_bad_omen_becomes_a_raid_omen() {
    let village = Omen { player: true, village: true, ..Omen::default() };
    let mut player = PlayerState::default();
    player.add_effect(EffectKind::BadOmen, 120000, 2);
    player.tick_effects_in(0, village);
    assert_eq!(player.effect_book.len(), 1, "the bad omen is dropped, the raid omen takes its place");
    assert!(!player.has_effect(EffectKind::BadOmen));
    assert_eq!(player.effect_amplifier(EffectKind::RaidOmen), Some(2));
    assert_eq!(player.effect_book[0].duration, RAID_OMEN_DURATION);

    // A raid at the maximum omen level keeps the bad omen.
    let full = Omen { raid: Some(effects::MAX_RAID_OMEN_LEVEL), ..village };
    let mut player = PlayerState::default();
    player.add_effect(EffectKind::BadOmen, 120000, 0);
    player.tick_effects_in(0, full);
    assert!(player.has_effect(EffectKind::BadOmen));

    // PEACEFUL, outside a village, or not a player: nothing happens.
    for screen in [
        Omen { peaceful: true, ..village },
        Omen { village: false, ..village },
        Omen { player: false, ..village },
    ] {
        let mut player = PlayerState::default();
        player.add_effect(EffectKind::BadOmen, 120000, 0);
        player.tick_effects_in(0, screen);
        assert!(player.has_effect(EffectKind::BadOmen), "{screen:?}");
    }
}

/// `RaidOmenMobEffect@13-50`: with a stored position the effect asks for the raid and is dropped
/// while its countdown still holds a tick; without one it keeps ticking.
#[test]
fn a_raid_omen_with_a_position_is_dropped() {
    let positioned = Omen { player: true, position: true, ..Omen::default() };
    let mut player = PlayerState::default();
    player.add_effect(EffectKind::RaidOmen, -1, 0);
    player.tick_effects_in(1, positioned);
    assert!(!player.has_effect(EffectKind::RaidOmen), "an infinite instance is gone while it still holds 1");

    let mut player = PlayerState::default();
    player.add_effect(EffectKind::RaidOmen, -1, 0);
    player.tick_effects_in(1, Omen { position: false, ..positioned });
    assert!(player.has_effect(EffectKind::RaidOmen), "no position, no raid, the omen stays");
}

/// `TrialSpawnerStateData.transformBadOmenIntoTrialOmen@0-51` and `Raid.absorbRaidOmen@0-67`.
#[test]
fn the_omens_transfer_and_absorb() {
    let mut player = PlayerState::default();
    player.add_effect(EffectKind::BadOmen, 120000, 2);
    player.omen_to_trial(2);
    assert!(!player.has_effect(EffectKind::BadOmen));
    assert_eq!(player.effect_amplifier(EffectKind::TrialOmen), Some(0));
    assert_eq!(player.effect_book[0].duration, TRIAL_OMEN_DURATION * 3);

    assert_eq!(effects::absorb_raid_omen(0, 0), 1);
    assert_eq!(effects::absorb_raid_omen(2, 1), 4);
    assert_eq!(effects::absorb_raid_omen(4, 3), effects::MAX_RAID_OMEN_LEVEL, "clamped at five");
}

/// `Attributes.LUCK` and `Attributes.WAYPOINT_TRANSMIT_RANGE` are the only two attributes the book
/// touches: luck adds `amount * (amplifier + 1)` per level, invisibility multiplies the transmit range
/// by zero.
#[test]
fn the_book_sets_luck_and_the_waypoint_range() {
    let mut player = PlayerState::default();
    assert_eq!(player.luck(), 0.0);
    player.add_effect(EffectKind::Luck, 6000, 2);
    assert_eq!(player.luck(), 3.0, "1.0 * (2 + 1)");
    player.add_effect(EffectKind::Unluck, 6000, 0);
    assert_eq!(player.luck(), 2.0, "3.0 - 1.0 * (0 + 1)");

    assert_eq!(player.waypoint_transmit_range(), effects::WAYPOINT_TRANSMIT_RANGE_BASE);
    player.add_effect(EffectKind::Invisibility, 3600, 0);
    assert_eq!(player.waypoint_transmit_range(), 0.0, "ADD_MULTIPLIED_TOTAL -1.0");

    // The attribute's own range clamps: luck is -1024..1024.
    let mut player = PlayerState::default();
    player.add_effect(EffectKind::Luck, 1, 255);
    assert_eq!(player.luck(), 256.0);
}

/// `LivingEntity.getVisibilityPercent@0-177` and `TargetingConditions.test@95-166`: invisibility
/// leaves a tenth of the armour cover, a discrete body keeps four fifths, a matching head half, and
/// the reach never drops under two blocks.
#[test]
fn invisibility_shrinks_the_sight_range() {
    let cover = Cover { armor_cover: 0.0, discrete: false };
    let floor = f64::from(0.1f32);
    let mut player = PlayerState::default();
    assert_eq!(player.visibility_percent(cover, None), 1.0);
    player.add_effect(EffectKind::Invisibility, 3600, 0);
    assert_eq!(player.visibility_percent(cover, None), 0.7 * floor, "the cover floor is a tenth");
    assert_eq!(player.visibility_percent(Cover { discrete: true, ..cover }, None), 0.8 * 0.7 * floor);
    assert_eq!(
        player.visibility_percent(cover, Some(Viewer { matching_mob_head: true })),
        0.7 * floor * 0.5
    );
    assert_eq!(player.visibility_percent(Cover { armor_cover: 1.0, ..cover }, None), 0.7);

    // 20 blocks of range, 10 blocks away: seen when visible, not when invisible.
    assert!(effects::in_sight_range(20.0, 100.0, 1.0));
    assert!(!effects::in_sight_range(20.0, 100.0, 0.07));
    // The two-block floor: a 5-block range times 0.07 is 0.35, floored to 2, so 1.5 blocks away is seen.
    assert!(effects::in_sight_range(5.0, 2.25, 0.07));
    assert!(!effects::in_sight_range(5.0, 6.25, 0.07));
}

/// `LivingEntity.hurtServer@20-41`: a fire source is refused while the book holds fire resistance, and
/// the book writes the medium the gate reads — the same bridge health boost uses for `max_health`.
/// Once the effect expires (or is removed) the hit lands.
#[test]
fn fire_resistance_refuses_a_fire_hit() {
    let mut player = PlayerState::default();
    player.add_effect(EffectKind::FireResistance, 2, 0);
    assert!(player.profile.fire_resistance);
    assert!(!core::hurt(&mut player, Hit::LAVA), "refused before the hurt window is even asked");
    assert_eq!(player.health, 20.0);

    player.tick_effects(0);
    player.tick_effects(0);
    assert!(!player.has_effect(EffectKind::FireResistance));
    assert!(!player.profile.fire_resistance, "onEffectsRemoved clears the flag");
    assert!(core::hurt(&mut player, Hit::LAVA), "with the effect gone the hit lands");
    assert_eq!(player.health, 16.0);
}

/// `MobEffectUtil.hasWaterBreathing@0-35` and `shouldEffectsRefillAirsupply@0-35`: conduit power is
/// water breathing, and breath of the nautilus alone stops the air from dropping **and** from refilling.
#[test]
fn the_breath_gates_come_off_the_book() {
    let mut player = PlayerState::default();
    player.add_effect(EffectKind::BreathOfTheNautilus, 60, 0);
    let effects = player.breath_effects();
    assert!(law::breath::has_water_breathing(&effects));
    assert!(!law::breath::effects_refill_air_supply(&effects), "a pure nautilus neither drops nor refills");

    player.add_effect(EffectKind::ConduitPower, 260, 0);
    assert!(law::breath::effects_refill_air_supply(&player.breath_effects()), "conduit power refills");

    let mut player = PlayerState::default();
    player.add_effect(EffectKind::ConduitPower, 260, 0);
    let effects = player.breath_effects();
    assert!(law::breath::has_water_breathing(&effects) && law::breath::effects_refill_air_supply(&effects));
    assert!(!player.breath_effects().water_breathing, "water breathing is the profile's row, not this book's");
}

/// `WindChargedMobEffect@34-48`: one entity draw, `3.0f + nextFloat() * 2.0f`.
#[test]
fn the_gust_draws_once() {
    for seed in 0..64 {
        let power = effects::gust_power(&mut JavaRandom::new(seed));
        assert!((3.0..5.0).contains(&power), "seed {seed}: {power}");
    }
    let mut used = JavaRandom::new(7);
    effects::gust_power(&mut used);
    let mut control = JavaRandom::new(7);
    control.next_float();
    assert_eq!(continuation(used), continuation(control), "exactly one nextFloat");
}

/// `OozingMobEffect.numberOfSlimesToSpawn@0-21`: the spawned count is capped by the room left under
/// `maxEntityCramming` (`clamp(0, cramming - nearby, spawned)`), one level draw gives each slime its yaw.
#[test]
fn oozing_spawns_the_room_it_has() {
    for seed in 0..64 {
        let spawned = JavaRandom::new(seed).next_int_between_inclusive(1, 2);
        let roomy = effects::slimes(&mut JavaRandom::new(seed), &mut JavaRandom::new(1), 24, 0);
        assert_eq!(roomy.len() as i32, spawned, "seed {seed}: 24 cramming, no slimes, the whole count");
        assert_eq!(effects::slimes(&mut JavaRandom::new(seed), &mut JavaRandom::new(1), 0, 99).len() as i32, spawned,
            "seed {seed}: a gamerule below one spawns the count whole");
        assert_eq!(
            effects::slimes(&mut JavaRandom::new(seed), &mut JavaRandom::new(1), 3, 2).len() as i32,
            (3 - 2).min(spawned),
            "seed {seed}: one block of room"
        );
        assert!(effects::slimes(&mut JavaRandom::new(seed), &mut JavaRandom::new(1), 24, 24).is_empty());
    }
    for yaw in effects::slimes(&mut JavaRandom::new(3), &mut JavaRandom::new(5), 24, 0) {
        assert!((0.0..360.0).contains(&yaw), "{yaw}");
    }
    // One entity draw for the count, then one level draw per slime.
    let mut entity = JavaRandom::new(11);
    let mut level = JavaRandom::new(13);
    let yaws = effects::slimes(&mut entity, &mut level, 24, 0);
    let mut control_entity = JavaRandom::new(11);
    control_entity.next_int_between_inclusive(1, 2);
    let mut control_level = JavaRandom::new(13);
    for _ in &yaws {
        control_level.next_float();
    }
    assert_eq!(continuation(entity), continuation(control_entity));
    assert_eq!(continuation(level), continuation(control_level));
}

/// `WeavingMobEffect.spawnCobwebsRandomlyAround@0-137`: `randomBetweenInclusive(2, 3)` cells from the
/// jar's 15-candidate cube (radius 1, one `nextInt(3)` per axis), the walk stopping the moment the
/// count is reached — so the draws stop with it.
#[test]
fn weaving_wraps_the_body_in_cobwebs() {
    let at = [10, 64, -3];
    for seed in 0..64 {
        let mut rng = JavaRandom::new(seed);
        let free = effects::cobwebs(&mut rng, at, |_| true);
        let count = JavaRandom::new(seed).next_int_between_inclusive(2, 3);
        assert_eq!(free.len() as i32, count, "seed {seed}");
        for cell in &free {
            for axis in 0..3 {
                assert!((cell[axis] - at[axis]).abs() <= 1, "seed {seed}: {cell:?} leaves the cube");
            }
        }
        assert!(effects::cobwebs(&mut JavaRandom::new(seed), at, |_| false).is_empty(), "no room, no web");
    }
    // Every candidate is drawn and refused, so the walk spends all 15 cells: 1 + 45 `nextInt(3)`.
    let mut used = JavaRandom::new(21);
    effects::cobwebs(&mut used, at, |_| false);
    let mut control = JavaRandom::new(21);
    control.next_int_between_inclusive(2, 3);
    for _ in 0..15 * 3 {
        control.next_int(3);
    }
    assert_eq!(continuation(used), continuation(control), "15 candidate cells, all drawn");
    // The stop is exact: `count` accepted cells, `count` cells drawn.
    let count = JavaRandom::new(21).next_int_between_inclusive(2, 3);
    let mut used = JavaRandom::new(21);
    effects::cobwebs(&mut used, at, |_| true);
    let mut control = JavaRandom::new(21);
    control.next_int_between_inclusive(2, 3);
    for _ in 0..count * 3 {
        control.next_int(3);
    }
    assert_eq!(continuation(used), continuation(control), "the walk stops at the count");
}

/// `InfestedMobEffect.onMobHurt@0-76`: one `nextFloat() <= 0.1f` gate, then two silverfish, one entity
/// draw for the heading and one level draw for the yaw each.
#[test]
fn infested_spawns_two_silverfish_a_tenth_of_the_time() {
    let mut gates = 0;
    // Consecutive seeds land in one narrow band on this LCG, so the sample is spread by a stride.
    for step in 0..1000i64 {
        let seed = step * 104_729;
        let spawned = effects::infested_spawn(&mut JavaRandom::new(seed), &mut JavaRandom::new(9));
        if spawned.is_empty() {
            continue;
        }
        gates += 1;
        assert_eq!(spawned.len(), 2, "seed {seed}: two silverfish");
        for (heading, yaw) in spawned {
            assert!((-1.5707964..=1.5707964).contains(&heading), "seed {seed}: heading {heading}");
            assert!((0.0..360.0).contains(&yaw), "seed {seed}: yaw {yaw}");
        }
    }
    // The gate is one float under a tenth: 1000 spread seeds land near a hundred spawns, never none.
    assert!((60..140).contains(&gates), "a tenth of a thousand seeds: {gates}");
    assert!(effects::infested_spawn(&mut JavaRandom::new(0), &mut JavaRandom::new(9)).len() <= 2);

    // Only a body carrying the effect answers the hook at all.
    let mut player = PlayerState::default();
    assert_eq!(player.effects_on_hurt(&mut JavaRandom::new(1), &mut JavaRandom::new(2)), None);
    player.add_effect(EffectKind::Infested, 3600, 0);
    assert!(player.effects_on_hurt(&mut JavaRandom::new(1), &mut JavaRandom::new(2)).is_some());
}

/// `LivingEntity.remove(RemovalReason)` → `triggerOnDeathMobEffects`: every row's `onMobRemoved` in book
/// order, and the book is cleared. All three events gate on `KILLED`, so another reason asks nothing.
#[test]
fn a_kill_runs_the_removal_events_in_book_order() {
    let mut player = PlayerState::default();
    player.add_effect(EffectKind::WindCharged, 3600, 0);
    player.add_effect(EffectKind::Weaving, 3600, 0);
    player.add_effect(EffectKind::Oozing, 3600, 0);
    player.position = law::Vec3::new(0.5, 64.0, 0.5);
    let neighbours = Neighbours { cramming: 24, slimes: 0 };
    let asks = player.effects_on_removal(
        Removal::Killed,
        &mut JavaRandom::new(3),
        &mut JavaRandom::new(5),
        neighbours,
        |cell| cell[1] == 64,
    );
    assert!(player.effect_book.is_empty(), "the book is cleared");
    assert_eq!(asks.len(), 3);
    match &asks[0] {
        Ask::Gust { power, at } => {
            assert!((3.0..5.0).contains(power));
            assert_eq!((at.x, at.z), (0.5, 0.5));
            assert_eq!(at.y, 64.0 + f64::from(1.8f32 / 2.0f32), "y + bbHeight / 2");
        }
        other => panic!("{other:?}"),
    }
    match &asks[1] {
        Ask::Cobwebs(cells) => assert!((2..=3).contains(&cells.len()) && cells.iter().all(|cell| cell[1] == 64)),
        other => panic!("{other:?}"),
    }
    match &asks[2] {
        Ask::Slimes(yaws) => {
            assert!(!yaws.is_empty() && yaws.len() <= 2);
            assert!(yaws.iter().all(|yaw| (0.0..360.0).contains(yaw)));
        }
        other => panic!("{other:?}"),
    }

    // A body that is not killed, and holds the same effects, asks nothing.
    let mut player = PlayerState::default();
    player.add_effect(EffectKind::WindCharged, 3600, 0);
    let asks = player.effects_on_removal(
        Removal::Discarded,
        &mut JavaRandom::new(3),
        &mut JavaRandom::new(5),
        neighbours,
        |_| true,
    );
    assert!(asks.is_empty() && player.effect_book.is_empty());

    // No effect with a removal event, no ask.
    let mut player = PlayerState::default();
    player.add_effect(EffectKind::NightVision, 3600, 0);
    assert!(player
        .effects_on_removal(Removal::Killed, &mut JavaRandom::new(3), &mut JavaRandom::new(5), neighbours, |_| true)
        .is_empty());
}

/// The registration rows answer where the rest of the law asks them: glowing and blindness are the two
/// readers `LivingEntity` and `Player` have, and the book is the only place they live.
#[test]
fn the_reader_rows_answer() {
    let mut player = PlayerState::default();
    assert!(!player.effect_glowing() && !player.mobility_restricted());
    player.add_effect(EffectKind::Glowing, 60, 0);
    player.add_effect(EffectKind::Blindness, 400, 0);
    assert!(player.effect_glowing());
    assert!(player.mobility_restricted(), "isMobilityRestricted is exactly hasEffect(BLINDNESS)");
    assert!(player.remove_effect(EffectKind::Blindness));
    assert!(!player.mobility_restricted());
    assert!(!player.remove_effect(EffectKind::Blindness), "removing what is absent changes nothing");
}

/// `LivingEntity.onEffectsRemoved`: the resource that read a modifier is clamped back when the effect
/// leaves, and the book's new rows do not disturb the two it already owned.
#[test]
fn the_book_is_unchanged_for_the_rows_it_carried() {
    let mut player = PlayerState::default();
    player.add_effect(EffectKind::HealthBoost, 100, 1);
    assert_eq!(player.max_health, 20.0 + 4.0 * 2.0);
    player.add_effect(EffectKind::Absorption, 100, 1);
    assert_eq!(player.absorption, 4.0 * 2.0);
    player.add_effect(EffectKind::Luck, 6000, 0);
    assert_eq!(player.effect_book.len(), 3);
    player.tick_effects(0);
    assert_eq!((player.max_health, player.absorption, player.luck()), (28.0, 8.0, 1.0));
}

/// The next eight floats after a random, by bits: two randoms that took the same draws answer the
/// same, so the sequence pins how many draws of which kind the law took.
fn continuation(mut rng: JavaRandom) -> [u32; 8] {
    std::array::from_fn(|_| rng.next_float().to_bits())
}

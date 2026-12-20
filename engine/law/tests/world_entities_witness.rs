//! The seven entities of `world_entities.rs`, judged against the jar's own rows (26.2).
//!
//! Every number below is a bytecode row of `server-26.2.jar`, read with `javap -p -c -constants`
//! over `D:/path-tracing-target/nature-unsigned/server-26.2` and cited `Class.method@offset`. The
//! rows that are the jar's *data* rather than its code say so: `snow_golem_melts` is a biome and
//! dimension-type attribute, and the shear's drop is a loot table.
//!
//! Each test is state in, state out at the entity's boundary: the clocks, the one gate that decides
//! whether a tick does anything, and the arithmetic that turns a distance into a damage.

use law::effects::{EffectKind, MobEffectInstance};
use law::math::{JavaRandom, RandomSource};
use law::weather::Difficulty;
use law::world_entities::*;
use law::Vec3;

// ------------------------------------------------------------------------ AreaEffectCloud

/// A cloud that has already waited out its `waitTime`, so the sweep is what is under test.
fn swept_cloud() -> Cloud {
    Cloud { wait_time: 0, ..Cloud::default() }
}

fn poison(ticks: i32) -> MobEffectInstance {
    MobEffectInstance::new(EffectKind::Poison, ticks, 0)
}

/// One victim standing on the cloud, free of every effect and of any deadline.
fn at_the_cloud() -> [CloudVictim; 1] {
    [CloudVictim { dx: 0.0, dz: 0.0, affected: true, clear: true, until: None }]
}

/// `AreaEffectCloud.<init>(EntityType, Level)@6-62`: the six zeros and the three defaults. Every
/// other cloud in the game is one of these fields moved — a lingering potion is radius 3, duration
/// 600, `radiusOnUse -0.5`, `waitTime 10` and `radiusPerTick = -radius / duration` (the dossier's
/// `ThrownLingeringPotion.onHitAsPotion@0-112`), a dragon's breath is the fireball's 3, 600,
/// `(7.0 - radius) / duration` and a `0.25` duration scale.
#[test]
fn cloud_defaults_and_the_lingering_numbers() {
    let cloud = Cloud::default();
    assert_eq!(cloud.radius, 3.0, "DATA_RADIUS, defineSynchedData@4");
    assert_eq!((cloud.duration, cloud.wait_time, cloud.reapplication_delay), (-1, 20, 20));
    assert_eq!((cloud.duration_on_use, cloud.radius_on_use, cloud.radius_per_tick), (0, 0.0, 0.0));
    assert!(!cloud.waiting, "DATA_WAITING starts false, defineSynchedData@17");
    assert_eq!(cloud.dimensions(), (6.0, 0.5), "getDimensions@0-12 is 2r by HEIGHT");

    // setRadius@18-21: Mth.clamp(radius, 0, 32). The 0.5 floor is the sweep's, not the setter's.
    let mut clamped = Cloud::default();
    clamped.set_radius(40.0);
    assert_eq!(clamped.radius, 32.0);
    clamped.set_radius(-1.0);
    assert_eq!(clamped.radius, 0.0);

    // A lingering potion's own rows, as the dossier states them.
    let lingering = Cloud {
        duration: CLOUD_LINGERING,
        wait_time: 10,
        radius_on_use: -0.5,
        radius_per_tick: -3.0 / 600.0,
        ..Cloud::default()
    };
    assert_eq!(lingering.radius_per_tick, -0.005, "-(3.0 / 600), the whole point of the row");
    assert_eq!(lingering.duration, 600);
}

/// `serverTick@0-65`: the wait is announced once, and nothing else happens inside it. The expiry is
/// `tickCount - waitTime >= duration`, so a 600-tick cloud with a 20-tick wait dies on tick 620.
#[test]
fn cloud_waits_announces_and_expires() {
    let mut cloud = Cloud { duration: CLOUD_LINGERING, ..Cloud::default() };
    let mut victims: [CloudVictim; 0] = [];
    for tick in 0..20 {
        assert_eq!(cloud_tick(&mut cloud, tick, &[], &mut victims), CloudTick::Waiting, "tick {tick}");
        assert!(cloud.waiting, "the bit is announced on the first waiting tick, @34-59");
    }
    assert_eq!(cloud_tick(&mut cloud, 20, &[], &mut victims), CloudTick::Swept(Vec::new()));
    assert!(!cloud.waiting, "the wait is over on tick waitTime, and the bit is cleared");

    // The expiry is `tickCount - waitTime >= duration`, so exactly `waitTime + duration` and never before.
    assert_eq!(cloud_tick(&mut cloud, 619, &[], &mut victims), CloudTick::Swept(Vec::new()));
    assert_eq!(cloud_tick(&mut cloud, 620, &[], &mut victims), CloudTick::Expired);
    // duration -1 never expires: the same tick on the default cloud still ticks.
    let mut infinite = Cloud { wait_time: 0, ..Cloud::default() };
    assert!(matches!(cloud_tick(&mut infinite, 620, &[], &mut victims), CloudTick::Swept(_)));
}

/// `serverTick@110-116` and `@265-348`: the sweep is one tick in five, it reaches the radius in
/// `(double)(radius * radius)`, and a victim it touched is spared for `reapplicationDelay` ticks —
/// which is exactly the gap between two applications, because the purge at `@119-139` frees a
/// deadline on the tick it is due, before the same sweep can re-apply.
#[test]
fn cloud_sweeps_one_tick_in_five_and_reads_the_radius_squared() {
    let mut cloud = swept_cloud();
    let effects = [poison(100)];
    // A hair outside the reach, one exactly on it, one that cannot be affected, one that already
    // carries an effect of the cloud's list.
    let mut victims = [
        CloudVictim { dx: 3.000_001, dz: 0.0, affected: true, clear: true, until: None },
        CloudVictim { dx: 3.0, dz: 0.0, affected: true, clear: true, until: None },
        CloudVictim { dx: 0.0, dz: 0.0, affected: false, clear: true, until: None },
        CloudVictim { dx: 0.0, dz: 0.0, affected: true, clear: false, until: None },
    ];
    assert_eq!(cloud_tick(&mut cloud, 0, &effects, &mut victims), CloudTick::Swept(vec![1]));
    assert_eq!(victims[0].until, None, "dx 3.000001 is outside 3.0 squared");
    assert_eq!(victims[1].until, Some(20), "tickCount + reapplicationDelay, @359-370");
    assert_eq!(victims[2].until, None, "isAffectedByPotions, @265-270");
    assert_eq!(victims[3].until, None, "the effect it already carries, @273-297");

    // Off phase: nothing at all, and no purge either.
    for tick in 1..5 {
        assert_eq!(cloud_tick(&mut cloud, tick, &effects, &mut victims), CloudTick::Swept(Vec::new()));
    }
    // On phase at 5: still spared, because the deadline is 20.
    assert_eq!(cloud_tick(&mut cloud, 5, &effects, &mut victims), CloudTick::Swept(Vec::new()));

    // Tick 20: the purge frees it (`tickCount >= deadline`) and the same sweep re-applies. The
    // sweeps at 10 and 15 find it still spared, so nothing is applied on the way there.
    for clock in 6..20 {
        if clock % CLOUD_SWEEP == 0 {
            assert_eq!(cloud_tick(&mut cloud, clock, &effects, &mut victims), CloudTick::Swept(Vec::new()));
            assert_eq!(victims[1].until, Some(20), "still spared at {clock}");
        }
    }
    assert_eq!(cloud_tick(&mut cloud, 20, &effects, &mut victims), CloudTick::Swept(vec![1]));
    assert_eq!(victims[1].until, Some(40), "twenty ticks between applications, not nineteen");

    // An emptied effect list clears the victims outright (@140-159).
    let mut emptied = swept_cloud();
    let mut cleared = [CloudVictim { dx: 0.0, dz: 0.0, affected: true, clear: true, until: Some(99) }];
    assert_eq!(cloud_tick(&mut emptied, 0, &[], &mut cleared), CloudTick::Swept(Vec::new()));
    assert_eq!(cleared[0].until, None, "PotionContents.hasEffects false clears them all");
}

/// `serverTick@72-103` and `@480-557`: the radius steps by `radiusPerTick` every non-waiting tick
/// and the cloud dies under `0.5`, and a use spends the radius and the duration.
///
/// The first number here is the row: a lingering potion's `-0.005` from 3.0 reaches 0.5 in 500
/// additions, and f32 addition lands just under half a block on the 500th, so the cloud is consumed
/// on tick 509 — nine hundredths of nothing below the ideal `0.5`, and the jar dies on it.
#[test]
fn cloud_radius_and_duration_are_spent() {
    let mut cloud = Cloud {
        duration: CLOUD_LINGERING,
        wait_time: 10,
        radius_per_tick: -0.005,
        ..Cloud::default()
    };
    let mut consumed = None;
    for tick in 0..1000 {
        if let CloudTick::Consumed(applied) = cloud_tick(&mut cloud, tick, &[], &mut []) {
            consumed = Some((tick, applied));
            break;
        }
    }
    assert_eq!(consumed, Some((509, Vec::new())), "the situs of the f32 step");
    assert_eq!(cloud.radius, 0.504_978_66, "499 stored steps of -0.005 from 3.0");

    // radiusOnUse reaches the floor from inside the sweep and stops it there (@498-515).
    let mut spending = Cloud { radius_on_use: -2.75, ..swept_cloud() };
    let mut victim = at_the_cloud();
    let effects = [poison(100)];
    assert_eq!(cloud_tick(&mut spending, 0, &effects, &mut victim), CloudTick::Consumed(vec![0]));
    assert_eq!(spending.radius, 3.0, "the discard happens before setRadius, @499-510");

    // durationOnUse can take the duration to zero; an infinite duration is never touched (@525-530).
    let mut fading = Cloud { duration: 40, duration_on_use: -40, ..swept_cloud() };
    let mut victim = at_the_cloud();
    assert_eq!(cloud_tick(&mut fading, 0, &effects, &mut victim), CloudTick::Consumed(vec![0]));
    let mut endless = Cloud { duration_on_use: -40, ..swept_cloud() };
    let mut victim = at_the_cloud();
    assert_eq!(cloud_tick(&mut endless, 0, &effects, &mut victim), CloudTick::Swept(vec![0]));
    assert_eq!(endless.duration, CLOUD_INFINITE);
}

/// `PotionContents.forEachEffect` and `MobEffectInstance.withScaledDuration@387-418`: an infinite
/// or spent duration is left alone, anything else is `max(Mth.floor(duration * scale), 1)`. The
/// dragon's breath cloud scales by `0.25` (`DragonFireball.onHit@158-161`), so a `1`-tick instant
/// effect stays `1` and a 100-tick one becomes 25.
#[test]
fn cloud_effects_scale_and_the_instant_three() {
    assert_eq!(scaled_duration(100, 0.25), 25);
    assert_eq!(scaled_duration(2, 0.25), 1, "max(floor(0.5), 1)");
    assert_eq!(scaled_duration(1, 0.25), 1);
    assert_eq!(scaled_duration(0, 0.25), 0, "a spent duration is returned unchanged, @409-413");
    assert_eq!(scaled_duration(-1, 0.25), -1, "isInfiniteDuration, @406-408");

    let (instance, instant) = cloud_effect(MobEffectInstance::new(EffectKind::InstantDamage, 1, 1), 0.25);
    assert!(instant);
    assert_eq!((instance.duration, instance.amplifier), (1, 1));
    assert!(is_instantaneous(EffectKind::InstantHealth));
    assert!(is_instantaneous(EffectKind::Saturation));
    assert!(!is_instantaneous(EffectKind::Poison));
    assert!(!is_instantaneous(EffectKind::Wither));
    assert!(!is_instantaneous(EffectKind::Regeneration));
}

// ----------------------------------------------------------------------------- EvokerFangs

/// `EvokerFangs.tick@224-344`: the warmup counts down one a tick and does nothing while it is at or
/// above zero; below zero the spike event goes out once, the bite lands on `-8`, and `lifeTicks`
/// runs from 22 to under zero 23 ticks after the warmup ended. A fresh `new(3)` therefore bites on
/// its 11th tick and discards on its 23rd.
#[test]
fn fangs_warmup_bite_and_life() {
    let mut fangs = Fangs::new(3);
    let ticks: Vec<FangsTick> = (0..26).map(|_| fangs.tick()).collect();
    let bites: Vec<usize> = ticks.iter().enumerate().filter(|(_, t)| t.bite).map(|(i, _)| i).collect();
    assert_eq!(bites, vec![10], "the 11th tick: warmup 3 -> -8 is eight ticks past zero");
    assert_eq!(fangs.warmup, FANGS_BITE - 15);
    let announced: Vec<usize> = ticks.iter().enumerate().filter(|(_, t)| t.announced).map(|(i, _)| i).collect();
    assert_eq!(announced, vec![3], "one spike event, on the first tick below zero, @305-323");
    let gone: Vec<usize> = ticks.iter().enumerate().filter(|(_, t)| t.gone).map(|(i, _)| i).collect();
    assert_eq!(gone, vec![25], "lifeTicks 22 -> -1 is 23 ticks after the warmup, @326-341");

    // A zero warmup bites on its 8th tick, so the caster's delay is exactly the difference.
    let mut quick = Fangs::new(0);
    let quick_bite = (0..26).position(|_| quick.tick().bite);
    assert_eq!(quick_bite, Some(7));

    // The reach: 0.5 wide and 0.8 tall, inflated by 0.2 sideways, at @257-264.
    let reach = Fangs::new(0).reach(Vec3::new(10.0, 64.0, 10.0));
    assert_eq!(reach.min, Vec3::new(10.0 - 0.45, 64.0, 10.0 - 0.45));
    assert_eq!(reach.max, Vec3::new(10.0 + 0.45, 64.8, 10.0 + 0.45));

    // getAnimationProgress@0-32.
    assert_eq!(fangs_rise(22, false, 0.0), 0.0, "nothing before entity event 4");
    assert_eq!(fangs_rise(22, true, 0.0), 0.0, "(22 - 2) / 20 is one whole rise");
    assert_eq!(fangs_rise(22, true, 1.0), 0.050_000_012, "1 - 19.0 / 20.0 in f32");
    assert_eq!(fangs_rise(2, true, 0.0), 1.0, "left <= 0 is fully risen");
    assert_eq!(fangs_rise(0, true, 0.0), 1.0);
}

/// `dealDamageTo@0-104`: two gates, then the owner decides the source, and both sources are 6.0.
#[test]
fn fangs_hit_gates_and_sources() {
    assert_eq!(fangs_hit(false, false, None), FangsHit::Nothing, "isAlive, @5-11");
    assert_eq!(fangs_hit(true, true, None), FangsHit::Nothing, "isInvulnerable, @12-18");
    assert_eq!(fangs_hit(true, false, None), FangsHit::Magic, "no owner: magic()");
    assert_eq!(fangs_hit(true, false, Some(Alliance::Owner)), FangsHit::Nothing, "@19-24");
    assert_eq!(fangs_hit(true, false, Some(Alliance::Ally)), FangsHit::Nothing, "isAlliedTo, @45-53");
    assert_eq!(fangs_hit(true, false, Some(Alliance::Other)), FangsHit::Owned, "indirectMagic");
    assert_eq!(FANGS_DAMAGE, 6.0, "the one amount both branches carry, @37 and @89");
}

// ------------------------------------------------------------------------------ EyeOfEnder

/// `signalTo@0-91`: a signal past twelve blocks is pulled to twelve and lifted eight, and one inside
/// twelve is taken as it is. The life is reset and the survival draw is `nextInt(5) > 0`.
#[test]
fn eye_signal_pull_and_the_survival_draw() {
    let origin = Vec3::new(0.0, 64.0, 0.0);
    let far = EyeOfEnder::signal_to(origin, Vec3::new(30.0, 70.0, 0.0), true);
    assert_eq!(far.target, Vec3::new(12.0, 64.0 + 8.0, 0.0), "@22-53: pulled and lifted");
    let near = EyeOfEnder::signal_to(origin, Vec3::new(8.0, 70.0, 0.0), true);
    assert_eq!(near.target, Vec3::new(8.0, 70.0, 0.0), "inside twelve the aim is the target");
    assert_eq!((near.life, near.delta), (0, Vec3::default()), "@64-66 and Entity's zero velocity");

    // The horizontal distance is the test, not the distance: a signal straight up is near (@9-19).
    let up = EyeOfEnder::signal_to(origin, Vec3::new(0.0, 90.0, 0.0), true);
    assert_eq!(up.target, Vec3::new(0.0, 90.0, 0.0));

    // nextInt(5) > 0, four in five: 800 of a thousand on the law's own generator, and the first ten.
    let mut random = JavaRandom::new(42);
    let first: Vec<bool> = (0..10).map(|_| eye_survives(&mut random)).collect();
    assert_eq!(first, vec![false, true, true, true, false, false, false, true, true, true]);
    let mut random = JavaRandom::new(42);
    assert_eq!((0..1000).filter(|_| eye_survives(&mut random)).count(), 800);
}

/// `updateDeltaMovement@0-128` and `tick@167-200`: the approach is `g = lerp(0.0025, horizontal,
/// len)` of the *current* velocity, the direction is scaled by `g / len`, and the climb is
/// `h + (±1 - h) * 0.015` — `+1` when the eye's own Y is under the signal's, `-1` above it.
///
/// From rest toward a signal twelve blocks east: `g = 0.03`, `g / len = 0.0025`, and the first
/// velocity is `(0.03, -0.015, 0)`. The eye sinks for two ticks and rises on the third, exactly
/// where its own Y crosses the signal's.
#[test]
fn eye_flight_recurrence_and_the_eighty_tick_shatter() {
    let origin = Vec3::new(0.0, 64.0, 0.0);
    let mut eye = EyeOfEnder::signal_to(origin, Vec3::new(12.0, 64.0, 0.0), true);
    assert_eq!(eye.tick(), EyeOutcome::Flew);
    assert_eq!(eye.delta, Vec3::new(0.03, -0.015, 0.0));
    assert_eq!(eye.tick(), EyeOutcome::Flew);
    assert_eq!(eye.delta, Vec3::new(0.059_850_000_000_000_01, -0.029_775, 0.0));
    assert_eq!(eye.tick(), EyeOutcome::Flew);
    assert_eq!(
        eye.delta,
        Vec3::new(0.089_475_75, -0.014_328_374_999_999_999, 0.0),
        "the climb flips as the eye sinks"
    );
    assert!(eye.delta.y > -0.015, "the signal is level with the eye, so it climbs back to zero");

    // Under one block of distance both speeds are cut by 0.8 (@53-74).
    let close = eye_delta(Vec3::new(0.4, 0.4, 0.0), Vec3::new(5.0, 64.0, 5.0), Vec3::new(5.5, 64.0, 5.0));
    assert!(close.x < 0.4 * 0.8 + 0.0025, "g is 0.8 of a hair, then scaled by g / len");

    // The life: 80 flights, then the outcome the draw chose.
    let mut dropped = EyeOfEnder::signal_to(origin, Vec3::new(12.0, 64.0, 0.0), true);
    let flew = (0..EYE_LIFE).filter(|_| dropped.tick() == EyeOutcome::Flew).count();
    assert_eq!(flew, 80, "tick@108-114 tests life > 80, so 80 flights come first");
    assert_eq!(dropped.tick(), EyeOutcome::Dropped, "surviveAfterDeath, @140-182");
    let mut burst = EyeOfEnder::signal_to(origin, Vec3::new(12.0, 64.0, 0.0), false);
    for _ in 0..EYE_LIFE {
        burst.tick();
    }
    assert_eq!(burst.tick(), EyeOutcome::Burst, "level event 2003, @185-197");
}

// ---------------------------------------------------------------------- FireworkRocketEntity

/// `<init>(Level, double, double, double, ItemStack)@111-141`: `lifetime = 10 * (1 + flight) +
/// nextInt(6) + nextInt(7)`, the same row [`law::elytra::firework_lifetime_bounds`] states as
/// bounds. The draws are the rocket's own, so the pinned values move only if the generator does.
#[test]
fn rocket_lifetime_draws_and_the_elytra_bounds() {
    assert_eq!(rocket_lifetime(&mut JavaRandom::new(0), 0), 12);
    assert_eq!(rocket_lifetime(&mut JavaRandom::new(1), 0), 17);
    assert_eq!(rocket_lifetime(&mut JavaRandom::new(42), 0), 17);
    for flight in 0..=7 {
        let (lo, hi) = law::elytra::firework_lifetime_bounds(flight);
        for seed in 0..64 {
            let life = rocket_lifetime(&mut JavaRandom::new(seed), i32::from(flight));
            assert!((lo..=hi).contains(&(life as u32)), "flight {flight} seed {seed} drew {life}");
        }
    }
    // Two draws, never one: 6 and 7 are the bounds of the sum, so both fire.
    assert_eq!(ROCKET_FLIGHT_DRAWS, [6, 7]);
}

/// `tick@260-301`: an unattached rocket keeps 1.15 of its velocity a tick and lifts `0.04`; a rocket
/// that has hit something sideways keeps all of it; a crossbow's `isShotAtAngle` rocket is not
/// rewritten at all. The boost an attached rocket gives its rider is `elytra`'s row.
#[test]
fn rocket_body_drag_and_lift() {
    let delta = Vec3::new(0.1, 0.2, -0.3);
    assert_eq!(
        rocket_body(delta, false, false),
        Vec3::new(0.114_999_999_999_999_99, 0.269_999_999_999_999_96, -0.345)
    );
    assert_eq!(rocket_body(delta, true, false), Vec3::new(0.1, 0.240_000_000_000_000_02, -0.3), "the 1.0 of @270-281");
    assert_eq!(rocket_body(delta, false, true), delta, "isShotAtAngle skips the whole rewrite");
    assert_eq!((ROCKET_LIFT, ROCKET_DRAG, ROCKET_BLOCKED_DRAG), (0.04, 1.15, 1.0));
}

/// `dealExplosionDamage@0-313`: a rocket with no explosions does nothing at all; otherwise the
/// blast is `5.0 + 2.0 * explosions` over five blocks, gated at `distanceToSqr > 25.0` and faded by
/// `sqrt((5.0 - distanceTo) / 5.0)`.
///
/// The two readings are not reciprocal — one stays in f64 and one narrows each axis to f32 — but on
/// the boundary they agree: a target exactly five blocks away is at `25.0` (not `> 25.0`) and fades
/// to zero damage, which is still a hit, not a miss.
#[test]
fn rocket_detonation_reach_and_falloff() {
    assert_eq!(rocket_damage(0), 0.0, "no explosions, no blast");
    assert_eq!(rocket_damage(1), 7.0, "5.0 + 2.0");
    assert_eq!(rocket_damage(3), 11.0);

    let origin = Vec3::default();
    assert_eq!(rocket_hurt(1, origin, true), Some(7.0), "on top of it: the full amount");
    assert_eq!(rocket_hurt(1, Vec3::new(5.0, 0.0, 0.0), true), Some(0.0), "the boundary is a hit");
    assert_eq!(rocket_hurt(1, Vec3::new(0.0, 5.000_001, 0.0), true), None, "just past 25.0");
    assert_eq!(rocket_hurt(1, Vec3::new(3.0, 4.0, 0.0), true), Some(0.0), "3-4-5 is the fade's zero");
    assert_eq!(rocket_hurt(1, Vec3::new(2.0, 2.0, 0.0), true), Some(7.0 * (1.0 - 8f64.sqrt() / 5.0).sqrt() as f32));
    assert_eq!(rocket_hurt(1, origin, false), None, "a blocked probe is no hit");
    assert_eq!(rocket_hurt(0, origin, true), None, "and no explosions is no blast");
    assert_eq!(ROCKET_RADIUS, 5.0);
}

// ------------------------------------------------------------------------- LightningBolt

/// `LightningBolt.<init>@6-47` draws `seed = nextLong()` then `flashes = nextInt(3) + 1`, so a bolt
/// flashes at most four times: the strike and up to three re-lights.
#[test]
fn bolt_seed_flashes_and_the_two_tick_strike() {
    let mut random = JavaRandom::new(7);
    let bolt = Bolt::new(&mut random);
    assert_eq!(bolt.life, 2, "START_LIFE");
    assert_eq!(bolt.flashes, 1);
    assert_eq!(bolt.seed, -4_967_725_919_621_401_576, "the seed's own draw");
    for seed in 0..64 {
        let flashes = Bolt::new(&mut JavaRandom::new(seed)).flashes;
        assert!((1..=3).contains(&flashes), "nextInt(3) + 1, never 0 and never 4: {flashes}");
    }

    // The strike, the alight window, and the flash: `life == 2` is the strike, and 1 and 0 are the
    // damage pass. A re-light costs the `nextInt(10)` of `@327-343` and then a `nextLong`, so which
    // tick it lands on is the draw's — the invariants are not.
    let mut random = JavaRandom::new(7);
    let mut bolt = Bolt::new(&mut random);
    assert_eq!(
        bolt.tick(Difficulty::Hard, &mut random),
        BoltTick { struck: true, fire: Some(4), alight: true, relit: false, gone: false }
    );
    assert_eq!(
        bolt.tick(Difficulty::Hard, &mut random),
        BoltTick { struck: false, fire: None, alight: true, relit: false, gone: false },
        "life 0 is still alight, @379-393"
    );
    let (mut relights, mut gone) = (Vec::new(), None);
    for tick in 2..64 {
        let step = bolt.tick(Difficulty::Hard, &mut random);
        if step.relit {
            relights.push(tick);
            assert_eq!(bolt.life, 1, "@357-358: the flash restarts the life");
            assert_eq!(step.fire, Some(0), "a re-light's spawnFire(0), @374-376");
            assert!(step.alight, "and the re-lit tick already hurts, @379");
        }
        if step.gone {
            gone = Some(tick);
            break;
        }
    }
    assert_eq!(relights, vec![3], "one flash: nextInt(3) + 1 is 1 on this seed");
    assert_eq!(gone, Some(5), "and the bolt is spent two ticks after the re-light");
    assert_eq!(bolt.flashes, 0);
}

/// `tick@110-137` and `@407-411`: the fire is the difficulty's row of `weather::strike_fire_spread`,
/// and a visual-only bolt draws none and hurts nobody — but it still strikes, because the rod, the
/// copper and the game event are not gated by `visualOnly`.
#[test]
fn bolt_fire_by_difficulty_and_the_visual_only_bolt() {
    for (difficulty, spread) in [
        (Difficulty::Peaceful, None),
        (Difficulty::Easy, None),
        (Difficulty::Normal, Some(4)),
        (Difficulty::Hard, Some(4)),
    ] {
        let mut random = JavaRandom::new(0);
        let mut bolt = Bolt::new(&mut random);
        let tick = bolt.tick(difficulty, &mut random);
        assert_eq!(tick.fire, spread, "{difficulty:?}");
        assert!(tick.struck, "the strike is not the fire's");
        assert_eq!(bolt.tick(difficulty, &mut random).fire, None, "the fire is the strike tick's only");
    }

    let mut random = JavaRandom::new(0);
    let mut rod = Bolt::new(&mut random);
    rod.visual_only = true;
    let strike = rod.tick(Difficulty::Hard, &mut random);
    assert!(strike.struck, "powerLightningRod runs for a visual-only bolt");
    assert_eq!((strike.fire, strike.alight), (None, false), "but nothing burns and nothing is hurt");
}

/// `Entity.thunderHit@0-24`: the strike adds one to the fire count and lights a mob only when that
/// lands on zero — which is the `-1` reset, the one value `baseTick` leaves. Then 5.0.
#[test]
fn thunder_ignite_and_the_three_transforms() {
    assert_eq!(thunder_ignite(-1), Some(BOLT_IGNITE));
    assert_eq!(BOLT_IGNITE, 8.0);
    assert_eq!(thunder_ignite(0), None);
    assert_eq!(thunder_ignite(19), None);
    assert_eq!(BOLT_DAMAGE, 5.0);

    assert_eq!(thunder_strike(ThunderTarget::Pig, false), Strike::Converted("minecraft:zombified_piglin"));
    assert_eq!(thunder_strike(ThunderTarget::Pig, true), Strike::Hurt, "peaceful spares the pig");
    assert_eq!(thunder_strike(ThunderTarget::Villager, false), Strike::Converted("minecraft:witch"));
    assert_eq!(thunder_strike(ThunderTarget::Villager, true), Strike::Hurt);
    assert_eq!(thunder_strike(ThunderTarget::Creeper, false), Strike::Charged);
    assert_eq!(thunder_strike(ThunderTarget::Creeper, true), Strike::Charged, "the creeper has no gate");
    assert_eq!(thunder_strike(ThunderTarget::Other, false), Strike::Hurt);
}

/// `spawnFire@28-195`: the bolt's own cell, then `spread` cells at
/// `offset(nextInt(3) - 1, nextInt(3) - 1, nextInt(3) - 1)` — three draws in x, y, z order, every
/// offset within one block. The siblings of that walk are the same draws, so the sequence is pinned.
#[test]
fn bolt_fire_sites_are_three_draws_each() {
    let mut random = JavaRandom::new(3);
    assert_eq!(
        fire_sites([10, 64, -5], 4, &mut random),
        vec![[10, 64, -5], [11, 65, -6], [10, 63, -6], [9, 64, -5], [10, 63, -5]]
    );
    assert_eq!(fire_sites([0, 0, 0], 0, &mut JavaRandom::new(0)), vec![[0, 0, 0]], "a re-light's spread 0");

    // The order and the count, read off a second generator: three draws a cell, x then y then z.
    let mut walked = JavaRandom::new(11);
    let mut drawn = JavaRandom::new(11);
    let sites = fire_sites([0, 70, 0], 6, &mut walked);
    for site in sites.iter().skip(1) {
        let offset = [drawn.next_int(3) - 1, drawn.next_int(3) - 1, drawn.next_int(3) - 1];
        assert_eq!(*site, [offset[0], 70 + offset[1], offset[2]], "one offset, three draws");
        assert!(offset.iter().all(|d| (-1..=1).contains(d)));
    }
    assert_eq!(walked.state(), drawn.state(), "and no draw left over");

    // The reach: 3.0 out and 6.0 up, @414-486.
    let reach = Bolt::new(&mut JavaRandom::new(0)).reach(Vec3::new(0.0, 64.0, 0.0));
    assert_eq!(reach.min, Vec3::new(-3.0, 61.0, -3.0));
    assert_eq!(reach.max, Vec3::new(3.0, 64.0 + 6.0 + 3.0, 3.0));
}

// ------------------------------------------------------------------ LeashFenceKnotEntity

/// `recalculateBoundingBox@0-107`: the anchor is half a block east and south and `0.375` up, and the
/// box is `0.375` wide by `0.5` tall around it — narrower than a block, so two knots on one fence
/// corner are two entities.
#[test]
fn knot_anchor_box_and_what_it_survives() {
    assert_eq!(knot_anchor([3, 64, -2]), Vec3::new(3.5, 64.375, -1.5), "OFFSET_Y is 0.375");
    let bounds = knot_box([3, 64, -2]);
    assert_eq!(bounds.min, Vec3::new(3.5 - 0.1875, 64.375, -1.5 - 0.1875));
    assert_eq!(bounds.max, Vec3::new(3.5 + 0.1875, 64.875, -1.5 + 0.1875));
    assert_eq!((KNOT_WIDTH, KNOT_HEIGHT, KNOT_OFFSET_Y), (0.375, 0.5, 0.375));

    assert!(knot_survives(true), "its cell is still in BlockTags.FENCES, @246-257");
    assert!(!knot_survives(false), "a broken fence takes the knot with it");
    assert!(!knot_holds(0), "notifyLeasheeRemoved@0-16 discards the last leash");
    assert!(knot_holds(1));
    assert_eq!(KNOT_DROP, "minecraft:lead", "getPickResult@379-385");
}

/// `interact@63-243`: every leashable the player holds that will take the knot moves to it, and only
/// when none did and the click is not a secondary use does the second loop run the other way. Any
/// move claims the click.
#[test]
fn knot_interact_moves_leashes_both_ways() {
    // Tying: two of three take the knot, and the untied loop never runs even though it would fire.
    let click = knot_interact(&[true, false, true], &[true], false);
    assert_eq!(click.tied, vec![0, 2]);
    assert!(click.released.is_empty(), "the second loop needs the first to have done nothing");
    assert!(click.claimed);

    // Nothing takes the knot: the knot's own leashes go back to the player.
    let click = knot_interact(&[false], &[true, true], false);
    assert!(click.tied.is_empty());
    assert_eq!(click.released, vec![0, 1]);
    assert!(click.claimed);

    // A secondary use blocks the release, and a click that moved nothing is the block's own.
    let click = knot_interact(&[false], &[true], true);
    assert!(click.released.is_empty());
    assert!(!click.claimed, "@236-243 falls through to BlockAttachedEntity.interact");
    assert!(!knot_interact(&[], &[], false).claimed);
}

// ------------------------------------------------------------------------------- SnowGolem

/// `SnowGolem.aiStep@87-145`: four cells, one at each corner of a quarter block, all at the golem's
/// own floor Y. Whether a cell takes the snow — air, and `Blocks.SNOW.canSurvive` — is the world's.
#[test]
fn golem_trail_is_four_corners() {
    assert_eq!(
        snow_trail(Vec3::new(0.0, 64.0, 0.0)),
        [[-1, 64, -1], [0, 64, -1], [-1, 64, 0], [0, 64, 0]],
        "the corner offset is (i % 2 * 2 - 1) * 0.25"
    );
    // A golem standing on a corner straddles four cells; one mid-block covers a single cell's four.
    let mid = snow_trail(Vec3::new(8.5, 64.0, 8.5));
    assert_eq!(mid, [[8, 64, 8], [8, 64, 8], [8, 64, 8], [8, 64, 8]], "all four collapse on a half");
    assert_eq!(GOLEM_TRAIL, 4);
    assert_eq!(GOLEM_CORNER, 0.25);
}

/// The `gameplay/snow_golem_melts` layer stack: a biome that states the attribute answers, one that
/// does not inherits its dimension type's. The 26.2 data states it in exactly seven biomes and in
/// `the_nether`'s dimension type, and the melt itself is `1.0f` of `damageSources().onFire()` a tick
/// (`aiStep@21-57`), which is one of the few damages a snow golem cannot be immune to — its own tag
/// holds only powder snow.
#[test]
fn golem_melts_by_biome_and_dimension() {
    assert_eq!(MELTING_BIOMES.len(), 7);
    for biome in MELTING_BIOMES {
        for dimension in [false, true] {
            assert!(snow_golem_melts(Some(true), dimension), "{biome}");
            assert!(!snow_golem_melts(Some(false), dimension), "a stated false wins over the nether");
        }
    }
    assert!(snow_golem_melts(None, true), "the nether's dimension type states it, so it inherits");
    assert!(!snow_golem_melts(None, false), "the attribute's default is false");
    assert_eq!(MELTING_DIMENSION, "the_nether");
    assert_eq!(GOLEM_MELT, 1.0);

    // mobGriefing gates the trail, never the melt: the melt is above the gamerule's return.
    assert_eq!((GOLEM_WIDTH, GOLEM_HEIGHT), (0.7, 1.9));
}

/// `mobInteract@0-79`, `shear@0-32`, `setPumpkin@408-438` and `hasPumpkin@392-406`: the pumpkin is
/// one bit, shears on a golem that still wears it shear it, and the shear drops the shearing loot
/// table's one carved pumpkin.
#[test]
fn golem_pumpkin_shear() {
    let worn = set_pumpkin(0, true);
    assert_eq!(worn, GOLEM_PUMPKIN);
    assert!(has_pumpkin(worn));
    assert!(shearable(worn, true));
    assert!(!shearable(worn, false), "only shears, @6-13");
    let bare = set_pumpkin(worn, false);
    assert_eq!(bare, 0);
    assert!(!has_pumpkin(bare));
    assert!(!shearable(bare, true), "readyForShearing is hasPumpkin, @386-390");
    // The bit is 16 of 256, so the other flags ride along.
    assert_eq!(set_pumpkin(0b0000_0011, true), 0b0001_0011);
    assert_eq!(set_pumpkin(-1, false), -17);
    assert_eq!(GOLEM_SHEAR_DROP, "minecraft:carved_pumpkin", "loot_table/shearing/snow_golem.json");
}

// ------------------------------------------------------ The mob AI the table holds no row for
//
// The seven kinds below are `mob::KINDS` rows — numbers, a box, a goal list — and their behaviour is
// the laws under test: the cube's hop and split, the ghast's float and charge, the blaze's hover and
// burst, the enderman's stare and teleports, the villager's day, the creeper's fuse and the piglin's
// barter. Each assertion names the bytecode offset or the data file it is read from.

/// `--n <= 0` is one statement in the jar and two here (`Blaze.customServerAiStep@0-14`,
/// `Villager.customServerAiStep@53-67`), and the drown a water-sensitive body takes is
/// `LivingEntity.aiStep@848-877`'s `1.0f`.
#[test]
fn due_and_the_water_drown_are_shared_rows() {
    let mut left = 3;
    assert_eq!((due(&mut left), left), (false, 2), "@5-7: the fall is first");
    assert_eq!((due(&mut left), left), (false, 1));
    assert_eq!((due(&mut left), left), (true, 0), "the tick it reaches zero");
    assert_eq!((due(&mut left), left), (true, -1), "and every tick past it");

    // The blaze and the enderman are the two kinds that answer `isSensitiveToWater` true.
    assert_eq!(WATER_DAMAGE, 1.0, "aiStep@872 fconst_1");
    assert_eq!(water_hurt(true, true), Some(1.0));
    assert_eq!(water_hurt(true, false), None, "lava is not water, and neither is dry land");
    assert_eq!(water_hurt(false, true), None, "@849-852: the predicate comes first");
}

/// `setSize@0-66`: the clamp of `1..127`, `MAX_HEALTH = size²`, `MOVEMENT_SPEED = 0.2 + 0.1·size`,
/// `ATTACK_DAMAGE = size` (`Slime.setSize@23-32`) and magma's `ARMOR = 3·size`.
#[test]
fn cube_size_rewrites_four_rows() {
    assert_eq!([cube_size(0), cube_size(1), cube_size(4), cube_size(128)], [1, 1, 4, 127]);
    assert_eq!(cube_health(4), 16.0, "@30-32: size squared, not size");
    assert_eq!(cube_speed(0), 0.2, "@35-51: the base a spawn of one still moves at");
    assert!((cube_speed(4) - 0.6).abs() < 1e-6, "0.2 + 0.1·4 in f32");
    assert_eq!(cube_attack(4), 4.0);
    assert_eq!(cube_armour(4), 12.0, "MagmaCube.setSize@35-46, and a slime has none");
}

/// `setSpawnSize@0-55`: the *level's* random draws `nextInt(3)`, a second `nextFloat` lifts the size
/// under two and under half the difficulty's multiplier, and the size is `1 << i`.
#[test]
fn cube_spawn_roll_reads_the_levels_random() {
    let mut random = JavaRandom::new(42);
    let i = random.next_int(3);
    let lifted = i < 2 && random.next_float() < 0.5 * 0.0;
    assert_eq!(
        cube_spawn_size(&mut JavaRandom::new(42), 0.0),
        1 << (i + i32::from(lifted)),
        "the two draws in that order, and a peaceful multiplier lifts nothing"
    );

    // A cube is one, two or four blocks big: never three, never eight.
    for seed in 0..128 {
        let size = cube_spawn_size(&mut JavaRandom::new(seed), 1.0);
        assert!([1, 2, 4].contains(&size), "seed {seed} rolled {size}");
        let hard = cube_spawn_size(&mut JavaRandom::new(seed), 1000.0);
        assert!([2, 4].contains(&hard), "a multiplier over one always lifts: {hard}");
    }
}

/// `getJumpDelay@0-14`: `nextInt(20) + 10`, four times that on a magma cube (`MagmaCube@0-6`); and
/// `CubeMobMoveControl.tick@141-152`, whose count is read *before* it falls.
#[test]
fn cube_hop_delay_and_the_move_controls_clock() {
    let mut random = JavaRandom::new(42);
    let expected = random.next_int(20) + 10;
    assert_eq!(cube_hop_delay(&mut JavaRandom::new(42), false), expected);
    assert_eq!(cube_hop_delay(&mut JavaRandom::new(42), true), expected * 4, "MagmaCube@0-6");
    for seed in 0..64 {
        let delay = cube_hop_delay(&mut JavaRandom::new(seed), false);
        assert!((10..=29).contains(&delay), "nextInt(20) + 10: {delay}");
    }

    // `if (jumpDelay-- > 0) return` — the old value is the test, so one still leaves a turn.
    let mut hop = CubeHop::new(1);
    assert_eq!(hop.tick(true, false, &mut JavaRandom::new(1)), None, "old delay 1 > 0");
    assert_eq!(hop.delay, 0, "it fell anyway, @146-149");
    let refilled = hop.tick(true, false, &mut JavaRandom::new(1)).expect("old delay 0 hops");
    assert_eq!(refilled, hop.delay, "the tick the cube jumps");
    assert!((10..=29).contains(&refilled));

    // Off the ground the delay does not move at all (@291-317).
    let mut air = CubeHop::new(7);
    assert_eq!(air.tick(false, false, &mut JavaRandom::new(1)), None);
    assert_eq!(air.delay, 7);

    // Hunting cuts the refilled delay to a third (@169-183), after the draw.
    let mut hunting = CubeHop { delay: 0, hunting: true };
    let cut = hunting.tick(true, false, &mut JavaRandom::new(9)).expect("hops");
    assert_eq!(cut, cube_hop_delay(&mut JavaRandom::new(9), false) / 3);
}

/// `tick@8-26` and `decreaseSquish@0-9`; `remove@0-146` over `getSplitCount@0-12` and
/// `setUpSplitCube@0-47`: `2 + nextInt(3)` children of half the size, on the half-width's grid, each
/// with a `nextFloat()·360` yaw of its own.
#[test]
fn cube_squish_and_the_split_on_death() {
    assert_eq!(cube_squish(0.0, 1.0), 0.5, "half the gap, @8-26");
    assert_eq!(cube_squish(0.5, 0.5), 0.5, "there is nothing left to close");
    assert_eq!(cube_squish_decay(1.0, false), 0.6, "a slime's target, @0-9");
    assert_eq!(cube_squish_decay(1.0, true), 0.9, "MagmaCube@0-11");

    let splits = cube_split(4, 0.6, &mut JavaRandom::new(3));
    // The half-width is the *float* box's, so the grid is that number and not 0.3.
    let f = f64::from(0.6_f32 / 2.0);
    assert!((2..=4).contains(&splits.len()), "2 + nextInt(3): {}", splits.len());
    for (i, split) in splits.iter().enumerate() {
        assert_eq!(split.size, 2, "half the size, and a size-one cube does not split");
        assert_eq!(split.dx, ((i % 2) as f64 - 0.5) * f, "child {i} across");
        assert_eq!(split.dz, (((i / 2) % 2) as f64 - 0.5) * f, "child {i} along");
        assert!((0.0..360.0).contains(&split.yaw), "nextFloat()·360: {}", split.yaw);
    }

    // The draw schedule: the count first, then one yaw per child in the order they are made.
    let mut random = JavaRandom::new(3);
    let count = random.next_int(3) + 2;
    let yaws: Vec<f32> = (0..count).map(|_| random.next_float() * 360.0).collect();
    assert_eq!(splits.iter().map(|s| s.yaw).collect::<Vec<_>>(), yaws);
}

/// `Ghast$GhastShootFireballGoal.tick@13-366`: the counter climbs inside `4096` squared with sight,
/// announces at ten, fires at twenty and is spent to `-40`; the `else` on the outer test winds it
/// down by one while it is above zero, and `setCharging` reads it every tick.
#[test]
fn ghast_charge_winds_up_fires_and_winds_down() {
    // Out of reach: a charge above zero falls, and one at zero stays there.
    assert_eq!(ghast_charge(5, false), GhastCharge { charge: 4, announce: false, fire: false });
    assert_eq!(ghast_charge(0, false), GhastCharge { charge: 0, announce: false, fire: false });
    assert_eq!(ghast_charge(-1, false), GhastCharge { charge: -1, announce: false, fire: false });

    // In reach: sixty ticks from the spent `-40` to the shot on `20`, then spent again.
    let mut charge = GHAST_CHARGE_SPENT;
    let mut ticks = 0;
    let mut announced = 0;
    loop {
        let out = ghast_charge(charge, true);
        ticks += 1;
        assert!(!(out.announce && out.fire), "a tick cannot both announce and fire");
        if out.announce {
            announced += 1;
            assert_eq!(out.charge, 10, "the announce is the tenth tick of the climb");
            assert!(!ghast_charging(out.charge), "and the glow is still dark at ten");
        }
        charge = out.charge;
        if out.fire {
            assert_eq!(ticks, 60, "-40 to 20 is sixty rises");
            assert_eq!(charge, GHAST_CHARGE_SPENT);
            break;
        }
    }
    assert_eq!(announced, 1, "one sound per charge");

    // The glow is lit from eleven to nineteen and dark on the shot's own tick.
    let lit: Vec<i32> = (-40..=19).filter(|c| ghast_charging(*c)).collect();
    assert_eq!(lit, (11..=19).collect::<Vec<_>>(), "the glow is lit from eleven to nineteen");
    assert!(ghast_charging(20), "the bit itself reads 20 as lit");
    assert_eq!(ghast_charge(19, true).charge, -40, "but the machine spends 20 the tick it reaches it");
}

/// `@263-311` and `@112-258` for the mouth and the shot; `RandomFloatAroundGoal@0-96` and
/// `chooseRandomPosition@0-74` for the float's point; `GhastMoveControl.tick@51-166` for its countdown.
#[test]
fn ghast_mouth_shot_float_and_the_point_it_wanders_to() {
    let mouth = ghast_mouth(Vec3::new(0.0, 64.0, 0.0), Vec3::new(0.0, 0.0, 1.0));
    assert_eq!(mouth, Vec3::new(0.0, 65.0, 4.0), "four along the view, one up");
    assert_eq!(
        ghast_shot(mouth, Vec3::new(0.0, 65.0, 20.0)),
        Vec3::new(0.0, 0.0, 1.0),
        "the shot is the line to the target's half-block centre, normalized"
    );

    assert!(ghast_wanders(false, 4.0), "nowhere to be: @0-96");
    assert!(ghast_wanders(true, 0.5), "under a block");
    assert!(!ghast_wanders(true, 4.0));
    assert!(ghast_wanders(true, 3600.1), "past sixty blocks");
    assert!(!ghast_wanders(true, 3600.0), "exactly sixty is still a place");

    // Three draws, x then y then z, each inside the sixteen-block box.
    let pos = Vec3::new(8.0, 70.0, -8.0);
    let point = ghast_wander_point(pos, &mut JavaRandom::new(5));
    let mut random = JavaRandom::new(5);
    let axis = |r: &mut JavaRandom| f64::from(r.next_float() * 2.0 - 1.0) * 16.0;
    let expected = Vec3::new(pos.x + axis(&mut random), pos.y + axis(&mut random), pos.z + axis(&mut random));
    assert_eq!(point, expected);
    assert!((point.x - pos.x).abs() <= 16.0 && (point.z - pos.z).abs() <= 16.0);

    // `floatDuration--` reads zero a tick before it is spent, and then draws 2..6 on what is left.
    let mut random = JavaRandom::new(11);
    assert_eq!(ghast_float_delay(5, &mut random), 4, "a live countdown draws nothing");
    assert_eq!(random.next_int(1000), JavaRandom::new(11).next_int(1000), "no draw was taken");
    let mut random = JavaRandom::new(11);
    let spent = ghast_float_delay(0, &mut random);
    assert!((1..=5).contains(&spent), "-1 + nextInt(5) + 2: {spent}");
    assert_eq!(spent, -1 + JavaRandom::new(11).next_int(5) + 2);

    // The shove is the wanted direction at `FLYING_SPEED·5/3`, an attribute of 0.06.
    let shove = ghast_shove(Vec3::new(10.0, 64.0, 0.0), Vec3::new(0.0, 64.0, 0.0));
    assert!((shove.x - 0.1).abs() < 1e-9 && shove.y == 0.0, "{shove:?}");
}

/// `customServerAiStep@0-14`'s hover — one `triangle(0.5, 6.891)` every hundred ticks — and the rise
/// of `@79-105`: a third of the gap between the velocity's y and `0.3`, taken while the target's eyes
/// are above the blaze's plus the offset it holds.
#[test]
fn blaze_hover_height_and_the_rise_it_asks_for() {
    // The count falls on every tick and is re-armed on the tick it reaches zero.
    assert_eq!(blaze_hover(100, 0.0, &mut JavaRandom::new(4)), (99, 0.0), "a live counter draws nothing");
    assert_eq!(blaze_hover(50, 7.0, &mut JavaRandom::new(4)), (49, 7.0));
    let mut random = JavaRandom::new(4);
    let refreshed = blaze_hover(1, 2.0, &mut random);
    assert_eq!(refreshed.0, BLAZE_HOVER_PERIOD, "the counter is re-armed at a hundred");
    let mut restated = JavaRandom::new(4);
    assert_eq!(refreshed.1, restated.triangle(0.5, 6.891) as f32, "@23-40: one triangle draw");

    assert!(blaze_rises(66.0, 65.0, 0.5), "the target's eye is over the offset it holds");
    assert!(!blaze_rises(65.5, 65.0, 0.5), "exactly the offset is not over it");
    assert!((blaze_rise(0.0) - 0.09).abs() < 1e-8, "(0.3 - 0) · 0.3");
    assert!((blaze_rise(0.3) - 0.0).abs() < 1e-8, "already at the rise, nothing is added");
}

/// `Blaze$BlazeAttackGoal.tick@0-517`: the melee inside two blocks at a twenty-tick cooldown, the burst
/// between two blocks and the follow range with its `60, 6, 6, 6, 100` clock, its charged bit, and one
/// small fireball a step above the first, spread by `2.297·sqrt(sqrt(d))·0.5`.
#[test]
fn blaze_burst_three_steps_and_one_shot_a_step() {
    let pos = Vec3::new(0.0, 64.0, 0.0);
    let target = Vec3::new(10.0, 64.0, 0.0); // d = 100: outside the melee, inside the follow range
    let mut burst = BlazeBurst::new();
    let mut random = JavaRandom::new(21);

    let first = burst.tick(true, pos, target, &mut random);
    assert_eq!((first.melee, first.shot, first.charged), (false, None, true), "step one charges @231");
    assert_eq!((burst.step, burst.cooldown), (1, 60));
    for _ in 0..59 {
        let tick = burst.tick(true, pos, target, &mut random);
        assert_eq!((tick.melee, tick.shot, tick.charged), (false, None, true));
    }
    // The sixtieth tick after the first spends the step-1 cooldown and fires the first ball.
    let shot = burst.tick(true, pos, target, &mut random);
    assert_eq!((burst.step, burst.cooldown), (2, 6), "step two waits six");
    let shot = shot.shot.expect("a step above the first shoots");
    assert_eq!(shot.spawn, Vec3::new(0.0, 65.0, 0.0), "@416-442, half a block above the centre");
    let spread = 2.297 * 100.0_f64.sqrt().sqrt() * 0.5;
    assert!(shot.dir.y.abs() <= spread && shot.dir.z.abs() <= spread, "{:?}", shot.dir);
    let mut restated = JavaRandom::new(21);
    let expected = Vec3::new(10.0, restated.triangle(0.0, spread), restated.triangle(0.0, spread)).normalize();
    assert_eq!(shot.dir, expected, "one triangle draw per axis, y then z, off the blaze's own random");

    // The clock runs 6, 6, 6 and then resets: step five is step zero, dark and a hundred ticks out.
    for step in 3..=4 {
        for _ in 0..6 {
            burst.tick(true, pos, target, &mut random);
        }
        assert_eq!(burst.step, step, "six ticks a step");
    }
    for _ in 0..6 {
        burst.tick(true, pos, target, &mut random);
    }
    assert_eq!((burst.step, burst.cooldown), (0, 100), "@259-275: the burst resets");
    assert!(!burst.charged(), "setCharged(false)");

    // Inside two blocks the goal punches at a twenty-tick cooldown, and only in sight.
    let mut melee = BlazeBurst::new();
    assert!(melee.tick(true, pos, Vec3::new(1.0, 64.0, 0.0), &mut random).melee, "d = 1 < 4");
    assert_eq!(melee.cooldown, 20);
    assert!(!melee.tick(true, pos, Vec3::new(1.0, 64.0, 0.0), &mut random).melee, "spent");
    assert!(!melee.tick(false, pos, Vec3::new(1.0, 64.0, 0.0), &mut random).melee, "@74-78: no sight, no blow");

    // Past the follow range, or out of sight, nothing happens but the sight counter.
    let mut far = BlazeBurst::new();
    assert_eq!(far.tick(true, pos, Vec3::new(60.0, 64.0, 0.0), &mut random).shot, None, "d = 3600");
    far.tick(false, pos, target, &mut random);
    assert_eq!(far.unseen, 1, "lastSeen, which keeps the walk under BLAZE_CHASE_UNSEEN");
    far.tick(true, pos, target, &mut random);
    assert_eq!(far.unseen, 0, "a sighting clears it");
}

/// `isBeingStaredBy@0-34` over `LivingEntity.isLookingAtMe@89-135`: `dot > 1 - 0.025/len` against the
/// player's view, which is a cone that opens with distance.
#[test]
fn enderman_stare_is_a_cone_that_opens_with_distance() {
    let eye = Vec3::new(0.0, 65.62, 0.0);
    let straight = Vec3::new(0.0, 0.0, 1.0);
    assert!(enderman_stared(straight, eye, Vec3::new(0.0, 65.62, 10.0)), "dead on");
    assert!(!enderman_stared(straight, eye, Vec3::new(0.0, 65.62, -10.0)), "behind him");

    // One block off the line: too wide at ten blocks, inside the cone at a hundred.
    assert!(!enderman_stared(straight, eye, Vec3::new(1.0, 65.62, 10.0)), "10/√101 < 1 - 0.0025");
    assert!(enderman_stared(straight, eye, Vec3::new(1.0, 65.62, 100.0)), "100/√10001 > 1 - 0.00025");
    assert_eq!(ENDERMAN_ANGRY_SPEED, 0.15000000596046448, "SPEED_MODIFIER_ATTACKING, <clinit>@0-25");
}

/// `teleport@19-85` and `teleportTowards@47-142`: three draws each, `±32` and `±32` across with
/// `nextInt(64) - 32` up or down, and the second thrown sixteen blocks away from the stare.
#[test]
fn enderman_teleports_the_three_draws_each() {
    let pos = Vec3::new(100.0, 64.0, -40.0);
    let landed = enderman_teleport(pos, &mut JavaRandom::new(13));
    let mut random = JavaRandom::new(13);
    let expected = Vec3::new(
        pos.x + (random.next_double() - 0.5) * 64.0,
        pos.y + f64::from(random.next_int(64) - 32),
        pos.z + (random.next_double() - 0.5) * 64.0,
    );
    assert_eq!(landed, expected, "@19-85's draw order");
    for seed in 0..64 {
        let there = enderman_teleport(pos, &mut JavaRandom::new(seed));
        assert!((there.x - pos.x).abs() <= 32.0 && (there.z - pos.z).abs() <= 32.0);
        assert!(there.y - pos.y >= -32.0 && there.y - pos.y <= 31.0, "nextInt(64) - 32");
    }

    // The flight: it lands *further* from the target, because sixteen blocks of the line beat ±4.
    let target = Vec3::new(0.0, 64.0, 0.0);
    let here = Vec3::new(10.0, 64.0, 0.0);
    for seed in 0..32 {
        let away = enderman_teleport_away(here, target, 65.62, &mut JavaRandom::new(seed));
        assert!(away.x < here.x, "seed {seed} stayed put: {away:?}");
    }
    let mut random = JavaRandom::new(13);
    let v = Vec3::new(10.0, here.y + 0.5 - 65.62, 0.0).normalize();
    let expected = Vec3::new(
        here.x + (random.next_double() - 0.5) * 8.0 - v.x * 16.0,
        here.y + f64::from(random.next_int(16) - 8) - v.y * 16.0,
        here.z + (random.next_double() - 0.5) * 8.0 - v.z * 16.0,
    );
    assert_eq!(enderman_teleport_away(here, target, 65.62, &mut JavaRandom::new(13)), expected);
}

/// `EndermanLookForPlayerGoal.tick@73-178`: a stare inside two blocks teleports at once, a stare from
/// past sixteen blocks every thirty turns, and the clock restarts only on a landing the world took.
#[test]
fn enderman_chase_clock_and_the_refused_landing() {
    let mut chase = EndermanChase::default();
    assert_eq!(chase.tick(true, 4.0), EnderTeleport::Now, "distanceToSqr < 16.0");
    assert_eq!(chase.tick(true, 64.0), EnderTeleport::None, "a stare at eight blocks is not a scare");
    assert_eq!(chase.ticks, 0, "any stare resets the clock");

    // Out past sixteen blocks: thirty turns, then a flight on every turn until one lands.
    assert_eq!(chase.tick(false, 100.0), EnderTeleport::None, "under 256.0 nothing counts");
    assert_eq!(chase.ticks, 0);
    for turn in 1..30 {
        assert_eq!(chase.tick(false, 300.0), EnderTeleport::None, "turn {turn}");
    }
    assert_eq!(chase.tick(false, 300.0), EnderTeleport::Away, "@142-159: adjustedTickDelay(30)");
    assert_eq!(chase.tick(false, 300.0), EnderTeleport::Away, "the refusal keeps the clock spent");
    chase.arrived();
    assert_eq!(chase.ticks, 0, "if (teleportTowards(target)) teleportTime = 0");
}

/// `data/minecraft/timeline/villager_schedule.json`: the adult's `10 idle, 2000 work, 9000 meet,
/// 11000 idle, 12000 rest` and the baby's `10 idle, 3000 play, 6000 idle, 10000 play, 12000 rest`, on
/// a period of `24000`.
#[test]
fn villager_day_is_the_timelines_five_keyframes() {
    use VillagerActivity::*;
    let day = [
        (0, Idle), (9, Idle), (1999, Idle), (2000, Work), (8999, Work), (9000, Meet), (10999, Meet),
        (11000, Idle), (11999, Idle), (12000, Rest), (23999, Rest), (24000, Idle), (26000, Work),
    ];
    for (tick, expected) in day {
        assert_eq!(villager_activity(tick, false), expected, "tick {tick}");
    }
    let baby = [(0, Idle), (3000, Play), (6000, Idle), (10000, Play), (12000, Rest), (24200, Idle)];
    for (tick, expected) in baby {
        assert_eq!(villager_activity(tick, true), expected, "baby at {tick}");
    }
    assert_eq!(VILLAGER_DAY.len(), 5, "and the arrays are the file's own rows");
    assert_eq!(BABY_VILLAGER_DAY[4].1, Rest, "a baby sleeps in the same window");
}

/// `golemSpawnConditionsMet@0-24`, `gossip@0-79`, `maybeDecayGossip@0-49` and `rewardTradeXp@0-98`.
#[test]
fn villager_sleep_gossip_and_the_trade_xp() {
    assert!(villager_slept_recently(Some(0), 23_999), "inside the day");
    assert!(!villager_slept_recently(Some(0), 24_000), "TIME_SINCE_SLEEPING_FOR_GOLEM_SPAWNING");
    assert!(!villager_slept_recently(None, 10), "no memory, no golem");

    // Both villagers have to be off their twelve-hundred-tick cooldown.
    assert!(!villager_gossips(5_199, 4_000, 0), "mine is live until 5,200");
    assert!(villager_gossips(5_200, 4_000, 0), "the comparison is now >= last + 1200");
    assert!(!villager_gossips(4_500, 0, 4_000), "theirs is live, so neither gossips");
    assert_eq!(VILLAGER_GOSSIP_COOLDOWN, 1_200);

    assert_eq!(villager_gossip_decay(0, 7_000), Some(7_000), "@8-22: the first date is set");
    assert_eq!(villager_gossip_decay(5_000, 28_999), None);
    assert_eq!(villager_gossip_decay(5_000, 29_000), Some(29_000), "24,000 later it decays");

    // `3 + nextInt(4)`, five more on a level-up, and the draw is taken either way.
    let mut random = JavaRandom::new(8);
    let plain = villager_trade_xp(&mut random, false);
    assert_eq!(plain, 3 + JavaRandom::new(8).next_int(4));
    assert!((3..=6).contains(&plain));
    assert_eq!(villager_trade_xp(&mut JavaRandom::new(8), true), plain + 5);
    let mut spent = JavaRandom::new(8);
    villager_trade_xp(&mut spent, true);
    let mut fresh = JavaRandom::new(8);
    fresh.next_int(4);
    assert_eq!(spent.next_int(100), fresh.next_int(100), "one draw, always");
}

/// `SwellGoal.canUse@0-49` and `tick@0-87`, `Creeper.tick@0-102`, `getSwelling@0-22`,
/// `explodeCreeper@17-56` and `spawnLingeringCloud@13-138`.
#[test]
fn creeper_swell_fuse_and_the_blast_it_leaves() {
    assert!(creeper_wants_to_swell(-1, true, 8.99), "inside three blocks");
    assert!(!creeper_wants_to_swell(-1, true, 9.0), "distanceToSqr < 9.0, not 9.0");
    assert!(!creeper_wants_to_swell(-1, false, 0.0), "a dead target lights nothing");
    assert!(creeper_wants_to_swell(1, false, 1_000.0), "a lit fuse keeps its goal");

    assert_eq!(creeper_swell_dir(true, 49.0, true), 1);
    assert_eq!(creeper_swell_dir(true, 49.1, true), -1, "@37: past seven blocks");
    assert_eq!(creeper_swell_dir(true, 1.0, false), -1, "out of sight");
    assert_eq!(creeper_swell_dir(false, 0.0, true), -1, "a dead target");

    // Thirty ticks of `swellDir == 1` from zero: the prime on the first, the blast on the thirtieth.
    let mut fuse = CreeperFuse { swell: 0, dir: 1 };
    let first = creeper_fuse(fuse, CREEPER_MAX_SWELL);
    assert_eq!((first.swell, first.primed, first.exploded), (1, true, false), "@33-57");
    fuse.swell = first.swell;
    for tick in 2..30 {
        let out = creeper_fuse(fuse, CREEPER_MAX_SWELL);
        assert_eq!((out.primed, out.exploded), (false, false), "tick {tick}");
        fuse.swell = out.swell;
    }
    assert_eq!(fuse.swell, 29);
    let blast = creeper_fuse(fuse, CREEPER_MAX_SWELL);
    assert_eq!((blast.swell, blast.exploded), (30, true), "swell >= maxSwell clamps and explodes");

    // A fuse that is not burning is floored at zero, and never primes.
    assert_eq!(creeper_fuse(CreeperFuse { swell: 0, dir: -1 }, 30), CreeperTick { swell: 0, primed: false, exploded: false });
    assert_eq!(creeper_fuse(CreeperFuse { swell: 3, dir: -1 }, 30).swell, 2, "it burns down");

    assert_eq!(creeper_swelling(0, 28, 1.0, 30), 1.0, "28 / (30 - 2): the flash is full at 28");
    assert_eq!(creeper_swelling(0, 14, 1.0, 30), 0.5);
    assert!((creeper_swelling(0, 28, 0.5, 30) - 14.0 / 28.0).abs() < 1e-6, "the partial tick lerps");

    assert_eq!(creeper_power(3, false), 3.0, "DEFAULT_EXPLOSION_RADIUS");
    assert_eq!(creeper_power(3, true), 6.0, "a charged creeper doubles it");
    let cloud = creeper_cloud();
    assert_eq!((cloud.radius, cloud.duration, cloud.wait_time), (2.5, 300, 10));
    assert_eq!(cloud.radius_on_use, -0.5);
    assert!((cloud.radius_per_tick - (-2.5 / 300.0)).abs() < 1e-9, "-(radius / duration)");
    assert_eq!(CREEPER_CLOUD_SCALE, 0.25, "setPotionDurationScale");
    assert_eq!(CREEPER_IGNITERS, ["minecraft:fire_charge", "minecraft:flint_and_steel"]);
    assert_eq!(CREEPER_PRIME_SOUND, (1.0, 0.5), "playSound(CREEPER_PRIMED, 1.0F, 0.5F)");

    let mut random = JavaRandom::new(6);
    assert_eq!(creeper_ignite_pitch(&mut random), JavaRandom::new(6).next_float() * 0.4 + 0.8);
}

/// `getBarterResponseItems@0-49` over `piglin_bartering.json`, `stopHoldingOffHandItem@0-149`,
/// `wasHurtBy@0-150` with `setAngerTarget@0-104`, `BackUpIfTooClose@19-22` and
/// `CrossbowItem.getChargeDuration@0-17`.
#[test]
fn piglin_barter_offhand_anger_and_the_crossbow() {
    // The table: nineteen entries, 469 of weight, and the first and last rolls on its ends.
    assert_eq!(PIGLIN_BARTER_TOTAL, PIGLIN_BARTER_TABLE.iter().map(|(_, w)| w).sum::<i32>());
    assert_eq!(piglin_barter(0), "minecraft:book", "weight 5");
    assert_eq!(piglin_barter(4), "minecraft:book");
    assert_eq!(piglin_barter(5), "minecraft:iron_boots", "the first roll past the book");
    assert_eq!(piglin_barter(468), "minecraft:blackstone", "the last of the 469");
    assert_eq!(piglin_barter(500), "minecraft:blackstone", "past the end the table's last stands");
    assert_eq!(PIGLIN_BARTER_ITEM, "minecraft:gold_ingot");

    // The gold waits in the hand until the admire is over; then an adult throws its loot.
    assert_eq!(piglin_off_hand(true, true, false), OffHand::Hold);
    assert_eq!(piglin_off_hand(true, true, true), OffHand::Throw);
    assert_eq!(piglin_off_hand(true, false, true), OffHand::Equip, "not a barter item: worn");
    assert_eq!(piglin_off_hand(false, true, true), OffHand::Equip, "a baby admires nothing");

    // A piglin's own blow is nothing; a player's disables admiring; a baby flees instead.
    assert_eq!(piglin_hurt(PiglinFoe::Piglin, false), PiglinHurt { admiring_disabled: 0, flee: 0, anger: false });
    let player = piglin_hurt(PiglinFoe::Player, false);
    assert_eq!(player, PiglinHurt { admiring_disabled: 400, flee: 0, anger: true });
    let baby = piglin_hurt(PiglinFoe::Player, true);
    assert_eq!((baby.admiring_disabled, baby.flee, baby.anger), (400, 100, false));
    let hoglin = piglin_hurt(PiglinFoe::Hoglin, false);
    assert_eq!((hoglin.admiring_disabled, hoglin.anger), (0, true), "retaliation, no memory");
    assert_eq!(PIGLIN_ANGER_DURATION, 600, "setAngerTarget's ANGRY_AT");
    assert_eq!((PIGLIN_ADMIRE, PIGLIN_HIT_MEMORY, PIGLIN_BABY_FLEE), (119, 400, 100));

    assert!(piglin_backs_off(24.99), "closerThan(target, 5.0)");
    assert!(!piglin_backs_off(25.0));
    assert_eq!(PIGLIN_STRAFE, 0.75, "SPEED_WHEN_STRAFING_BACK_FROM_TARGET");

    // floor(max(0, 1.25 - 0.25·level) · 20): 25 plain, 20, 15, 10, and nothing above four levels.
    let charges: Vec<i32> = (0..5).map(piglin_crossbow_charge).collect();
    assert_eq!(charges, vec![25, 20, 15, 10, 5]);
    assert_eq!(piglin_crossbow_charge(9), 0, "the max(0, ·) floor");
    assert_eq!(PIGLIN_MELEE_COOLDOWN, 20, "MeleeAttack.create(20)");
}

#[test]
fn folded_body_clock_and_hanging_rows_match_world_entities() {
    let delta = Vec3::new(0.2, 0.3, -0.1);
    assert_eq!(
        law::basis::body::FIREWORK_ROCKET.step(delta, false, false),
        rocket_body(delta, false, false)
    );
    assert_eq!(
        law::basis::body::FIREWORK_ROCKET.step(delta, true, false),
        rocket_body(delta, true, false)
    );

    let (next_life, expired) = law::basis::clock::LIGHTNING_BOLT.decay(0);
    assert_eq!((next_life, expired), (-1, true));
    let mut rng = JavaRandom::new(7);
    let mut bolt = Bolt::new(&mut rng);
    assert_eq!(bolt.life, law::basis::clock::LIGHTNING_BOLT.initial_life);
    let _ = bolt.tick(Difficulty::Normal, &mut rng);

    let pos: law::BlockPos = [3, 64, -5];
    assert_eq!(law::decoration::LEASH_KNOT.anchor(pos), knot_anchor(pos));
    assert_eq!(law::decoration::LEASH_KNOT.aabb(pos), knot_box(pos));
}

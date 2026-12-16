// The server-owned chain has a caller: `law::server_tick`.
//
// Before it, the movement tick handed its contact request to nobody (`try_tick` is
// `step(..).map(|_| ())`), so a body in lava took 4.0 through the cell walk while a body on magma
// took nothing, a frozen body froze and never thawed, an air supply never moved, and the effect
// book never ticked. Each case below is one body in one world, ticked by the engine's own tick,
// with the outcome the server's own arithmetic states:
//
// - `magma` rows follow the frozen 1.9a gate (`oracles/1.9a-contact-damage-witness/gate.md`):
//   one `minecraft:hot_floor` request with raw `1.0F` per tick, accepted on relative ticks
//   0, 10, 20 and 30, end health 16 for `magma-standing` and 20 for `magma-sneaking`;
// - `freeze` rows follow `movement_wired.tsv`'s FREEZE_STEP rows and `LivingEntity.aiStep`'s
//   freezing block: the counter decays 2 per tick off powder snow, and the 1.0 lands on the
//   fortieth world tick while it is full;
// - `drown` rows follow `breath.rs`'s port: one air per tick under water, `2.0F` on reaching
//   `-20`, four back per tick in air.
//
// The pad is stone and the case's block is swapped in afterwards, as the frozen gate does: "change
// only its center block ... while the player stays put".

use law::{server_tick, Block, BoxWorld, ContactDamage, Fluid, FluidKind, GroundedContact, Input, Inside, PlayerState, Vec3};

fn bits(x: f32) -> u32 { x.to_bits() }

fn pad() -> BoxWorld {
    let mut world = BoxWorld::default();
    world.fill([-4, -1, -4], [4, -1, 4], Block::full());
    // The frozen gate's rig: `gamerule natural_health_regeneration false`, so the food clock's
    // healing rows stand aside and a rate is visible as a rate.
    world.natural_regeneration = false;
    world
}

fn settled(world: &BoxWorld) -> PlayerState {
    let mut s = PlayerState { position: Vec3::new(0.5, 0.0, 0.5), on_ground: true, main_supporting_block: Some([0, -1, 0]), ..Default::default() };
    for _ in 0..3 { server_tick(&mut s, world, &Input::default()).expect("a settled body on a stone pad is modeled"); }
    assert!(s.on_ground && (s.position.x, s.position.y, s.position.z) == (0.5, 0.0, 0.5), "the body did not settle");
    assert_eq!((s.health.to_bits(), s.hurt_cooldown.remaining_ticks), (bits(20.0), 0), "the pad is not quiet");
    s
}

fn magma() -> Block {
    Block { grounded_contact: GroundedContact::DamageUnlessCareful(ContactDamage::HotFloor), ..Block::full() }
}

fn lava() -> Block {
    Block { air: false, inside: Inside::Lava, fluid: Fluid { kind: FluidKind::Lava, height: 1.0, ..Fluid::default() }, ..Block::default() }
}

fn water() -> Block {
    Block { air: false, fluid: Fluid { kind: FluidKind::Water, height: 1.0, ..Fluid::default() }, ..Block::default() }
}

/// Health after every tick, so a rate is a sequence and not one number.
fn health_sequence(s: &mut PlayerState, world: &BoxWorld, input: &Input, ticks: usize) -> Vec<u32> {
    (0..ticks).map(|_| {
        server_tick(s, world, input).expect("a modeled body must not refuse");
        bits(s.health)
    }).collect()
}

/// The ticks whose health differs from the tick before.
fn debits(before: u32, health: &[u32]) -> Vec<usize> {
    let mut previous = before;
    let mut at = Vec::new();
    for (tick, &now) in health.iter().enumerate() {
        if now != previous { at.push(tick); }
        previous = now;
    }
    at
}

/// `oracles/1.9a` `magma-standing`: one hot-floor request a tick, four accepted in thirty-two.
#[test]
fn a_bot_on_magma_takes_the_hot_floor_rate() {
    let mut world = pad();
    let mut s = settled(&world);
    world.set([0, -1, 0], magma());
    let health = health_sequence(&mut s, &world, &Input::default(), 32);
    assert_eq!(debits(bits(20.0), &health), vec![0, 10, 20, 30], "the window's rate on magma");
    assert_eq!(health[31], bits(16.0), "gate 1.9a's end health for magma-standing");
    // Each accepted request is one health and one exhaustion tenth, as `Hit::contact` states it.
    assert_eq!(s.exhaustion.to_bits(), bits(0.4), "four hot-floor requests, 0.1 each");
}

/// `oracles/1.9a` `magma-sneaking`: the source's own gate, `isSteppingCarefully`.
#[test]
fn a_careful_bot_on_magma_takes_nothing() {
    let mut world = pad();
    let mut s = settled(&world);
    world.set([0, -1, 0], magma());
    let health = health_sequence(&mut s, &world, &Input { sneak: true, ..Input::default() }, 32);
    assert_eq!(debits(bits(20.0), &health), Vec::<usize>::new(), "a careful step asks nothing");
    assert_eq!((s.health.to_bits(), s.hurt_cooldown.remaining_ticks, s.exhaustion.to_bits()), (bits(20.0), 0, bits(0.0)));
}

/// `oracles/1.9a` `netherrack-standing`: a block with no `stepOn` hook asks nothing.
#[test]
fn a_bot_on_plain_ground_takes_nothing() {
    let world = pad();
    let mut s = settled(&world);
    let health = health_sequence(&mut s, &world, &Input::default(), 32);
    assert_eq!(debits(bits(20.0), &health), Vec::<usize>::new());
}

/// `Entity.lavaHurt` through the cell walk, at the server's window: the 4.0 lands, the window
/// refuses until it has cooled, and a body standing in lava dies on the fortieth tick.
#[test]
fn a_bot_standing_in_lava_loses_health_over_time() {
    let mut world = pad();
    let mut s = settled(&world);
    world.set([0, 0, 0], lava());
    let health = health_sequence(&mut s, &world, &Input::default(), 45);
    assert!(s.health <= 0.0, "the lava's fifth hit has landed");
    assert_eq!(debits(bits(20.0), &health), vec![0, 10, 20, 30, 40], "lava's 4.0 at the window's rate");
    for (from, to) in health.windows(2).map(|w| (w[0], w[1])) {
        let debit = f32::from_bits(from) - f32::from_bits(to);
        assert!(debit == 4.0 || debit == 0.0, "every lava debit is the crate's 4.0, saw {debit}");
    }
    assert_eq!(s.health.to_bits(), bits(0.0), "five 4.0 hits take a full body to nothing");
    assert!(s.remaining_fire_ticks > 0, "lava ignites the body");
}

/// The freezing block at the end of `LivingEntity.aiStep`: off powder snow the counter falls two
/// a tick, so a fully frozen body is thawed in seventy ticks and takes no damage on the way.
#[test]
fn a_frozen_body_thaws_after_it_leaves_powder_snow() {
    let world = pad();
    let mut s = settled(&world);
    s.ticks_frozen = law::core::FULLY_FROZEN_TICKS;
    let mut seen = Vec::new();
    for _ in 0..80 {
        server_tick(&mut s, &world, &Input::default()).expect("a thawing body is modeled");
        seen.push(s.ticks_frozen);
    }
    assert_eq!(&seen[..4], &[138, 136, 134, 132], "two a tick, no faster");
    assert_eq!(seen[69], 0, "a full counter is thawed in exactly seventy ticks");
    assert!(seen[70..].iter().all(|&f| f == 0), "and stays thawed, not negative");
    assert_eq!(s.health.to_bits(), bits(20.0), "the beat fired before the counter was full");
    assert_eq!(s.hurt_cooldown.remaining_ticks, 0);
}

/// The same clock in powder snow: the counter holds full, so the beat lands `1.0F` every forty
/// world ticks once it is.
#[test]
fn a_body_that_stays_in_powder_snow_freezes_to_death() {
    let mut world = pad();
    let mut s = settled(&world);
    world.fill([-1, 0, -1], [1, 2, 1], Block { air: false, inside: Inside::PowderSnow, ..Block::default() });
    let mut health = Vec::new();
    for _ in 0..200 {
        server_tick(&mut s, &world, &Input::default()).expect("powder snow is modeled");
        health.push(bits(s.health));
    }
    assert_eq!(s.ticks_frozen, law::core::FULLY_FROZEN_TICKS, "the counter is held full");
    // The body settled on three quiet ticks, so this loop's ticks are the world ticks 4..=204;
    // the counter is full from world tick 144 and the freeze row asks on each fortieth one.
    assert_eq!(debits(bits(20.0), &health), vec![156, 196], "the fortieth world tick, once it is full");
    assert_eq!(s.health.to_bits(), bits(18.0));
}

/// `breath::tick_air`: one a tick under water, `2.0F` at the crossing, four back a tick in air —
/// the whole clock, in the engine's tick.
#[test]
fn breath_runs_out_and_comes_back() {
    let mut wet = pad();
    let mut s = settled(&wet);
    wet.fill([-2, 0, -2], [2, 4, 2], water());
    assert_eq!(s.air, law::breath::MAX_AIR_SUPPLY, "a spawned body is full of air");
    server_tick(&mut s, &wet, &Input::default()).expect("a swimming body is modeled");
    assert!(s.eye_in_water && s.in_water, "the body is not under the water it stands in");
    let mut air = vec![s.air];
    let mut health = vec![bits(s.health)];
    for _ in 0..340 {
        server_tick(&mut s, &wet, &Input::default()).expect("a swimming body is modeled");
        air.push(s.air);
        health.push(bits(s.health));
    }
    assert_eq!(air[0], law::breath::MAX_AIR_SUPPLY - 1, "one air a tick under water");
    assert_eq!(air[299], 0, "three hundred ticks to empty");
    assert_eq!(air[320], -1, "the counter goes below zero, as `Entity.baseTick` allows");
    assert_eq!(debits(bits(20.0), &health), vec![319, 339], "the drown hit at the crossing, and again twenty air later");
    assert_eq!(s.health.to_bits(), bits(16.0), "`LivingEntity.baseTick`: hurtServer(drown, 2.0F) a hit");

    // Out of the water the same clock refills four a tick, to the maximum.
    let mut s = s;
    s.air = 0;
    for _ in 0..75 { server_tick(&mut s, &pad(), &Input::default()).expect("air is modeled"); }
    assert_eq!(s.air, law::breath::MAX_AIR_SUPPLY, "increaseAirSupply: min(air + 4, 300)");
    assert_eq!(s.health.to_bits(), bits(16.0), "nothing more hurts a body out of the water");
}

/// `player/player_hunger`: the dose a command gives (`hunger`, 5 s, amplifier 199) is the game's own
/// food bar on a body that does nothing else, and the engine's tick carries it whole.
///
/// Nature's rows, tick for tick: `HungerMobEffect` adds `0.005 * (199 + 1) = 1.0` a tick, so
/// exhaustion reads 1.0, 2.0, 3.0, 4.0 and the fourth tick's 4.0 is spent on the fifth (one
/// saturation, 5.0 → 4.0). The four-tick cycle then drains a saturation on ticks 5, 9, 13, 17 and 21
/// (5.0 → 0.0), one food on 25, 29 … 97 (20 → 1), and the countdown spends on tick 100 with
/// exhaustion standing at 4.0 — no fifth tick to spend it, and no bar left to pay.
#[test]
fn a_hunger_dose_drains_the_food_bar_like_the_server() {
    let world = pad();
    let mut s = settled(&world);
    s.add_effect(law::EffectKind::Hunger, 5 * 20, 199);
    let (mut exhaustion, mut saturation, mut food) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..120 {
        server_tick(&mut s, &world, &Input::default()).expect("a hunger dose is modeled");
        exhaustion.push(s.exhaustion.to_bits());
        saturation.push(s.saturation.to_bits());
        food.push(s.food_level);
    }
    let cycle = [bits(1.0), bits(2.0), bits(3.0), bits(4.0)];
    for (tick, &seen) in exhaustion[..99].iter().enumerate() {
        assert_eq!(seen, cycle[tick % 4], "exhaustion on tick {}", tick + 1);
    }
    assert!(exhaustion[99..].iter().all(|&seen| seen == cycle[3]), "the last add is tick 100's");
    assert!(s.effect_book.is_empty(), "MobEffectInstance.tickServer: the countdown is spent");
    // The drain's two steps: `FoodData.tick` at exhaustion over 4.0, the saturation first, then the bar.
    let mut previous = bits(5.0);
    let mut sat_steps = Vec::new();
    for (tick, &now) in saturation.iter().enumerate() {
        if now != previous { sat_steps.push((tick + 1, now)); }
        previous = now;
    }
    let wanted: Vec<(usize, u32)> = [bits(4.0), bits(3.0), bits(2.0), bits(1.0), bits(0.0)]
        .iter().enumerate().map(|(i, &step)| (5 + 4 * i, step)).collect();
    assert_eq!(sat_steps, wanted, "one saturation a drain, from tick 5");
    let mut previous = 20;
    let mut food_steps = Vec::new();
    for (tick, &now) in food.iter().enumerate() {
        if now != previous { food_steps.push((tick + 1, now)); }
        previous = now;
    }
    assert_eq!(food_steps.iter().map(|(tick, _)| *tick).collect::<Vec<_>>(), (25..=97).step_by(4).collect::<Vec<_>>());
    assert!(food_steps.iter().enumerate().all(|(at, (_, level))| *level == 19 - at as i32), "20 -> 1");
    assert_eq!((s.health.to_bits(), s.food_level), (bits(20.0), 1), "the bar is all the dose moves");
}

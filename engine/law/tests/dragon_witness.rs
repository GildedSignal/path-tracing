//! The dragon witness: the End's boss as the 26.2 jar's own numbers, played back here.
//!
//! Every row this file checks was read from `server-26.2.jar` with `javap -p -c` (`EnderDragon`,
//! `EnderDragonPhase`, the eleven phase classes, `EnderDragonPhaseManager`, `EnderDragonFight`,
//! `EndCrystal`, `Entity.move`, `Util.shuffle`, `Mth.createInsecureUUID`), and the dossier
//! `survival-dragon-rows.md` §8-12 is the summary of the same reading. Where the two part, the jar
//! wins and the test says which number it pins.
//!
//! The draws are checked against a `JavaRandom` stepped by hand: the point is never the formula (the
//! law states it) but the *order* and the *count* of what a phase spends, which is what a trace sees.

use law::crystal;
use law::dragon::{self, Cause, Clocks, Phase};
use law::math::JavaRandom;
use law::Vec3;

#[test]
fn the_eleven_phase_rows_are_the_jars() {
    let names: Vec<&str> = dragon::PHASES.iter().map(|r| r.name).collect();
    assert_eq!(
        names,
        vec!["HoldingPattern", "StrafePlayer", "LandingApproach", "Landing", "Takeoff",
             "SittingFlaming", "SittingScanning", "SittingAttacking", "ChargingPlayer", "Dying",
             "Hover"]
    );
    for (id, row) in dragon::PHASES.iter().enumerate() {
        assert_eq!(row.phase.id() as usize, id, "{} keeps its id", row.name);
        assert_eq!(Phase::of(id as i32), row.phase);
        assert_eq!(row.phase.row().name, row.name);
    }
    // `createAttributes` and the eleven `getFlySpeed` overrides: 0.6 base, 1.5 landing, 3.0 charge
    // and death, 1.0 hover.
    let speeds: Vec<f32> = dragon::PHASES.iter().map(|r| r.fly_speed).collect();
    assert_eq!(speeds, vec![0.6, 0.6, 0.6, 1.5, 0.6, 0.6, 0.6, 0.6, 3.0, 3.0, 1.0]);
    // `AbstractDragonSittingPhase.isSitting` covers five rows, and `DragonHoverPhase` is one of them.
    let sitting: Vec<&str> = dragon::PHASES.iter().filter(|r| r.sitting).map(|r| r.name).collect();
    assert_eq!(sitting, vec!["SittingFlaming", "SittingScanning", "SittingAttacking", "Hover"]);
    assert!(Phase::Hover.is_sitting());
    // `getById`: out of range is `HOLDING_PATTERN`, both sides of the table.
    assert_eq!(Phase::of(11), Phase::HoldingPattern);
    assert_eq!(Phase::of(-1), Phase::HoldingPattern);
    assert_eq!(Phase::of(i32::MAX), Phase::HoldingPattern);
    // `EnderDragonPhaseManager.<init>@20`.
    assert_eq!(dragon::INITIAL, Phase::Hover);
}

#[test]
fn turn_speed_reads_the_two_rows() {
    let base = |h| dragon::turn_speed(Phase::HoldingPattern, h);
    let landing = |h| dragon::turn_speed(Phase::Landing, h);
    // f = horizontal + 1, m = min(f, 40): 0.7 / m / f, or m / f.
    assert_eq!(base(0.0), 0.7);
    assert_eq!(base(39.0), 0.7 / 40.0 / 40.0);
    assert_eq!(base(100.0), 0.7 / 40.0 / 101.0);
    assert_eq!(landing(0.0), 1.0);
    assert_eq!(landing(39.0), 1.0);
    assert_eq!(landing(100.0), 40.0 / 101.0);
    // One row reads the landing rule, and it is `Landing` (id 3).
    let landing_rows: Vec<Phase> = dragon::PHASES.iter().filter(|r| r.turning == dragon::Turning::Landing).map(|r| r.phase).collect();
    assert_eq!(landing_rows, vec![Phase::Landing]);
    assert!(base(0.0) < landing(0.0), "a landing dragon turns faster than a holding one");
}

#[test]
fn the_phase_graph_is_the_jars() {
    assert_eq!(dragon::TRANSITIONS.len(), 18);
    // The "any phase" rows: the killing blow and a seated dragon's quarter.
    for phase in dragon::PHASES.iter().map(|row| row.phase) {
        assert_eq!(dragon::transition(phase, Cause::KillingBlow), Some(Phase::Dying), "{phase:?}");
        assert_eq!(dragon::transition(phase, Cause::SittingHurt), Some(Phase::Takeoff), "{phase:?}");
        assert_eq!(dragon::transition(phase, Cause::Spawned), Some(Phase::HoldingPattern), "{phase:?}");
    }
    // The sitting scan's two timeout branches, in `doServerTick@363-@470`'s order.
    assert_eq!(dragon::transition(Phase::SittingScanning, Cause::ScanIdle), Some(Phase::Takeoff));
    assert_eq!(dragon::transition(Phase::SittingScanning, Cause::ScanIdleCharges), Some(Phase::ChargingPlayer));
    // The flame's two, `@20-@54`: four rounds spent takes off, rounds left scans again.
    assert_eq!(dragon::transition(Phase::SittingFlaming, Cause::FlameOver), Some(Phase::Takeoff));
    assert_eq!(dragon::transition(Phase::SittingFlaming, Cause::FlameRoundsLeft), Some(Phase::SittingScanning));
    // The landing run, in order: approach, landing, scanning, attacking, flaming, takeoff, holding.
    assert_eq!(dragon::transition(Phase::HoldingPattern, Cause::DrewLanding), Some(Phase::LandingApproach));
    assert_eq!(dragon::transition(Phase::LandingApproach, Cause::PathDone), Some(Phase::Landing));
    assert_eq!(dragon::transition(Phase::Landing, Cause::ReachedPodium), Some(Phase::SittingScanning));
    assert_eq!(dragon::transition(Phase::SittingScanning, Cause::ScanSawPlayer), Some(Phase::SittingAttacking));
    assert_eq!(dragon::transition(Phase::SittingAttacking, Cause::RoarOver), Some(Phase::SittingFlaming));
    assert_eq!(dragon::transition(Phase::Takeoff, Cause::LeftPodium), Some(Phase::HoldingPattern));
    // A strafe ends in the holding pattern from either of its causes, and a charge on its clock.
    assert_eq!(dragon::transition(Phase::StrafePlayer, Cause::FiredFireball), Some(Phase::HoldingPattern));
    assert_eq!(dragon::transition(Phase::StrafePlayer, Cause::TargetLost), Some(Phase::HoldingPattern));
    assert_eq!(dragon::transition(Phase::ChargingPlayer, Cause::ChargeOver), Some(Phase::HoldingPattern));
    // A cause no phase names is nobody's branch: the hover and the death have no way out.
    assert_eq!(dragon::transition(Phase::Hover, Cause::DrewLanding), None);
    assert_eq!(dragon::transition(Phase::Dying, Cause::RoarOver), None);
    assert_eq!(dragon::transition(Phase::HoldingPattern, Cause::ScanSawPlayer), None);
    // Every destination is a phase the table has, and every row cites a site.
    for step in dragon::TRANSITIONS {
        assert!(dragon::PHASES.iter().any(|row| row.phase == step.to), "{:?} lands nowhere", step.cause);
        assert!(step.site.contains('@'), "{:?} cites nothing", step.cause);
    }
}

#[test]
fn the_landing_draw_is_one_in_alive_plus_three() {
    for seed in [0i64, 7, 12345, -99] {
        for alive in [0usize, 1, 5, 10] {
            let mut rng = JavaRandom::new(seed);
            let mut by_hand = JavaRandom::new(seed);
            let got = dragon::draws_landing(&mut rng, alive);
            assert_eq!(got, by_hand.next_int(alive as i32 + 3) == 0, "seed {seed}, {alive} crystals");
            // One draw, and the state after it is the state one draw leaves.
            assert_eq!(rng.state(), by_hand.state(), "seed {seed}, {alive} crystals: the draw count");
        }
    }
}

#[test]
fn the_strafe_spends_its_second_draw_only_after_a_zero() {
    // A podium two blocks along the ring: f = 2/512, bound 2. A ring a hundred blocks out: bound 202.
    for (seed, dist) in [(0i64, 0.0f64), (3, 2.0), (11, 512.0), (-5, 51200.0)] {
        for alive in [0usize, 3] {
            let mut rng = JavaRandom::new(seed);
            let mut by_hand = JavaRandom::new(seed);
            let bound = (dist / 512.0 + 2.0) as i32;
            let first = by_hand.next_int(bound);
            let want = first == 0 && by_hand.next_int(alive as i32 + 2) == 0;
            assert_eq!(dragon::draws_strafe(&mut rng, alive, dist), want, "seed {seed}, {dist}, {alive}");
            assert_eq!(rng.state(), by_hand.state(), "seed {seed}: the draws spent");
        }
    }
}

#[test]
fn the_stations_are_the_jars_own_blocks() {
    // The jar's own `EnderDragon.findClosestNode` arithmetic, played on a heightmap of 63:
    // `Mth.floor(f * Mth.cos(2.0f * (-3.1415927f + step * k)))` with the jar's `Mth`, printed by a
    // throwaway `Check.java` against `server-26.2.jar`. `Math.max(73, 63 + dy)` lifts the middle ring
    // to 78 and leaves the other two at 73 — the floor is incremented only there.
    const JAR: [[i32; 3]; 24] = [
        [60, 73, 0], [51, 73, 30], [29, 73, 51], [0, 73, 60], [-31, 73, 51], [-52, 73, 29],
        [-60, 73, 0], [-52, 73, -31], [-30, 73, -52], [0, 73, -60], [29, 73, -52], [51, 73, -30],
        [40, 78, 0], [28, 78, 28], [0, 78, 40], [-29, 78, 28], [-40, 78, 0], [-29, 78, -29],
        [0, 78, -40], [28, 78, -29],
        [20, 73, 0], [0, 73, 20], [-20, 73, 0], [0, 73, -20],
    ];
    let flat = dragon::stations(|_, _| 63);
    assert_eq!(flat, JAR);
    // The lift, ring by ring, from the jar's own accumulator: `findClosestNode@17` stores 5 inside the
    // loop's body before any radius branch, `@139` adds 10 for the eight (`i >= 12 && i < 20`), and the
    // four's branch (`@145-@196`) never writes it again. 5, 15, 5 — the dossier's 5, 10, 15 is not
    // what `@198-@230`'s `Math.max(73, height + dy)` is given.
    let lifts: Vec<i32> = dragon::BANDS.iter().map(|b| b.dy).collect();
    assert_eq!(lifts, vec![5, 15, 5]);
    assert_eq!(dragon::FLOOR_Y, 73);
    // The heightmap lifts every station together: 100 becomes 105 / 115 / 105 — the eight alone clears
    // the floor, and the four's 105 is the twelve's own. The dossier's row would read 105 / 110 / 115.
    let high = dragon::stations(|_, _| 100);
    assert_eq!(high[0][1], 105);
    assert_eq!(high[12][1], 115);
    assert_eq!(high[20][1], 105);
    // A station's y is the height at its own column, not at the middle: station 0 stands at (60, 0).
    let column = dragon::station(0, |x, z| if (x, z) == (60, 0) { 90 } else { 0 });
    assert_eq!(column, [60, 95, 0]);
    // `station` and `stations` agree, index by index.
    for (i, station) in flat.iter().enumerate() {
        assert_eq!(dragon::station(i, |_, _| 63), *station, "station {i}");
    }
}

#[test]
fn the_adjacency_is_a_symmetric_connected_ring() {
    for a in 0..dragon::STATIONS {
        assert!(!dragon::adjacent(a, a), "station {a} arms itself");
        let mut degree = 0;
        for b in dragon::neighbours(a) {
            degree += 1;
            assert!(dragon::adjacent(a, b) && dragon::adjacent(b, a), "{a}-{b} is one-way");
            assert!(b < dragon::STATIONS);
        }
        assert!(degree >= 2, "station {a} has {degree} arm(s)");
        assert_eq!(degree, dragon::neighbours(a).count());
    }
    // No arm reaches past bit 23: every mask is inside the twenty-four.
    for mask in dragon::ADJACENCY {
        assert!(mask >= 0);
        assert_eq!(mask >> 24, 0, "{mask:#x} names a station that is not there");
    }
    // The graph is connected: a flood fill from station 0 reaches all twenty-four.
    let mut seen = [false; dragon::STATIONS];
    let mut frontier = vec![0usize];
    seen[0] = true;
    while let Some(a) = frontier.pop() {
        for b in dragon::neighbours(a) {
            if !seen[b] {
                seen[b] = true;
                frontier.push(b);
            }
        }
    }
    assert!(seen.iter().all(|&s| s), "the ring is in pieces");
}

#[test]
fn the_ring_walk_stays_on_its_band() {
    for seed in [0i64, 1, 2, 3, 99] {
        let mut rng = JavaRandom::new(seed);
        let mut clockwise = true;
        let mut from = 0usize;
        for step in 0..48 {
            let next = dragon::next_station(&mut rng, from, true, &mut clockwise);
            assert!(next < 12, "seed {seed} step {step}: {next} left the outer twelve");
            from = next;
        }
        let mut rng = JavaRandom::new(seed);
        let mut clockwise = false;
        let mut from = 12usize;
        for step in 0..48 {
            let next = dragon::next_station(&mut rng, from, false, &mut clockwise);
            assert!((12..20).contains(&next), "seed {seed} step {step}: {next} left the middle eight");
            from = next;
        }
    }
    // The walk covers the band it is on: one seed, two hundred steps, every station of the twelve.
    let mut rng = JavaRandom::new(4);
    let mut clockwise = true;
    let mut from = 0usize;
    let mut seen = std::collections::HashSet::new();
    for _ in 0..200 {
        from = dragon::next_station(&mut rng, from, true, &mut clockwise);
        seen.insert(from);
    }
    assert_eq!(seen.len(), 12, "a ring walk covers the ring");
}

#[test]
fn a_zero_on_the_eight_draw_reverses_the_walk() {
    // Find the first seed whose `nextInt(8)` is zero: on zero the walk flips and skips six.
    let seed = (0i64..)
        .find(|&seed| JavaRandom::new(seed).next_int(8) == 0)
        .expect("a seed with a zero draw");
    let mut clockwise = true;
    let mut rng = JavaRandom::new(seed);
    let next = dragon::next_station(&mut rng, 0, true, &mut clockwise);
    assert!(!clockwise, "the draw flips the ring");
    assert_eq!(next, 5, "one step the other way after the six-block skip: 0 + 6 - 1");
    // A non-zero draw steps one in the direction the walk was already going.
    let mut rng = JavaRandom::new(seed.wrapping_add(1));
    let mut clockwise = true;
    let first = JavaRandom::new(seed.wrapping_add(1)).next_int(8);
    let next = dragon::next_station(&mut rng, 0, true, &mut clockwise);
    assert_eq!(next, if first == 0 { 5 } else { 1 });
}

#[test]
fn the_closest_station_is_the_fights_gate() {
    let flat = dragon::stations(|_, _| 63);
    // Standing on the outer ring's first station, a fight that still has crystals may use it.
    let at = Vec3::new(60.0, 73.0, 0.0);
    assert_eq!(dragon::closest_station(&flat, at, true), 0);
    // With no crystal standing, the search starts at the middle eight: 0 is never the answer.
    assert!((12..20).contains(&dragon::closest_station(&flat, at, false)));
    // Nothing within 10000 blocks: the jar's own default, station 0.
    let far = Vec3::new(10_000.0, 73.0, 10_000.0);
    assert_eq!(dragon::closest_station(&flat, far, true), 0);
    assert_eq!(dragon::closest_station(&flat, far, false), 0);
    // The point is floored before it is measured (`Mth.floor` of each axis).
    assert_eq!(
        dragon::closest_station(&flat, Vec3::new(60.9, 73.9, 0.9), true),
        dragon::closest_station(&flat, Vec3::new(60.0, 73.0, 0.0), true)
    );
}

#[test]
fn the_fly_target_hangs_twenty_blocks_over_its_station() {
    let station = [60, 73, -1];
    let mut rng = JavaRandom::new(9);
    let mut by_hand = JavaRandom::new(9);
    let target = dragon::fly_target(&mut rng, station);
    let y = 73.0f32 + by_hand.next_float() * 20.0f32;
    assert_eq!(target, Vec3::new(60.0, y as f64, -1.0));
    assert_eq!(rng.state(), by_hand.state(), "one draw per node");
    assert!(target.y >= 73.0 && target.y < 93.0);
}

#[test]
fn the_crystal_heals_on_the_tenth_tick() {
    assert_eq!(crystal::HEAL_TICKS, 10);
    assert_eq!(crystal::HEAL, 1.0);
    // `checkCrystals`: `tickCount % 10 == 0 && health < maxHealth` -> health + 1.
    assert_eq!(crystal::heal(9, 100.0, 200.0), None);
    assert_eq!(crystal::heal(11, 100.0, 200.0), None);
    assert_eq!(crystal::heal(10, 100.0, 200.0), Some(101.0));
    assert_eq!(crystal::heal(20, 199.0, 200.0), Some(200.0));
    // The health row stops at its maximum: a full dragon draws nothing from the cadence.
    assert_eq!(crystal::heal(20, 200.0, 200.0), None);
    // The dragon's own health is 200 (`EnderDragon.createAttributes`), so a crystal heals 200 ticks of
    // the fight at its fastest: the cadence is what makes a crystal worth 20 health a sitting.
    let mut health = 180.0f32;
    let mut ticks_healing = 0;
    for tick in 0..200 {
        if let Some(next) = crystal::heal(tick, health, 200.0) {
            health = next;
            ticks_healing += 1;
        }
    }
    assert_eq!(health, 200.0);
    assert_eq!(ticks_healing, 20);
}

#[test]
fn a_crystal_bursts_for_six_and_dies_in_one_blow() {
    assert_eq!(crystal::RADIUS, 6.0);
    assert!(!crystal::FIRE);
    assert_eq!(crystal::SCAN_RADIUS, 32.0);
    // `ExplosionDamageCalculator.getEntityDamageAmount` over a diameter of 12: 85 at the centre with
    // every ray seen, 32.5 halfway, and the bare 1 at the rim.
    assert_eq!(crystal::damage(0.0, 1.0), 85.0);
    assert_eq!(crystal::damage(36.0, 1.0), 32.5);
    assert_eq!(crystal::damage(144.0, 1.0), 1.0);
    // Half the rays seen at the centre is the same as half the distance with all of them.
    assert_eq!(crystal::damage(0.0, 0.5), crystal::damage(36.0, 1.0));
    // The profile the jar hands `ServerExplosion`: knocks back, damages, and leaves fire off.
    assert_eq!(crystal::BLAST.radius, crystal::RADIUS);
    assert!(crystal::BLAST.damages_entities);
    assert_eq!(crystal::BLAST.knockback_multiplier, 1.0);
    // `hurtServer`: one blow, unless the blow was an explosion or came from the dragon itself.
    assert_eq!(crystal::hurt(false, false, false), crystal::Hit { destroyed: true, explodes: true });
    let blast = crystal::hurt(false, false, true);
    assert!(blast.destroyed && !blast.explodes, "an explosion does not light another");
    assert!(!crystal::hurt(true, false, false).destroyed, "invulnerable");
    assert!(!crystal::hurt(false, true, false).destroyed, "the dragon cannot break its own");
}

#[test]
fn the_rescan_draw_is_one_in_ten_and_is_spent_every_tick() {
    let mut rng = JavaRandom::new(31);
    let mut by_hand = JavaRandom::new(31);
    let mut rescan = 0;
    for tick in 0..1000 {
        let got = crystal::rescans(&mut rng);
        assert_eq!(got, by_hand.next_int(10) == 0, "tick {tick}");
        if got {
            rescan += 1;
        }
    }
    assert_eq!(rng.state(), by_hand.state(), "one draw a tick, always");
    assert!((60..140).contains(&rescan), "{rescan} rescans in a thousand ticks");
}

#[test]
fn the_dragon_spawns_at_one_two_eight_on_the_levels_yaw() {
    assert_eq!(dragon::DRAGON_SPAWN_Y, 128);
    assert_eq!(dragon::ORIGIN, [0, 0, 0]);
    assert_eq!(dragon::spawn_point(dragon::ORIGIN), Vec3::new(0.0, 128.0, 0.0));
    assert_eq!(dragon::spawn_point([8, 60, -8]), Vec3::new(8.0, 188.0, -8.0));
    // `createNewDragon@120`: `level.getRandom().nextFloat() * 360.0f`, one draw, from the level's own
    // random — never the dragon's.
    for seed in [0i64, 1, -7, 424242] {
        let mut level = JavaRandom::new(seed);
        let mut by_hand = JavaRandom::new(seed);
        let yaw = dragon::spawn_yaw(&mut level);
        assert_eq!(yaw, by_hand.next_float() * 360.0, "seed {seed}");
        assert_eq!(level.state(), by_hand.state(), "seed {seed}: one draw");
        assert!((0.0..360.0).contains(&yaw), "seed {seed}: {yaw}");
    }
}

#[test]
fn the_fight_scans_on_its_cadences() {
    assert_eq!(dragon::TIME_BETWEEN_PLAYER_SCANS, 20);
    assert_eq!(dragon::TIME_BETWEEN_CRYSTAL_SCANS, 100);
    assert_eq!(dragon::MAX_TICKS_BEFORE_DRAGON_RESPAWN, 1200);
    let mut fight = dragon::Fight::new();
    assert_eq!(fight.players, 21, "the constructor's 21 scans on the first tick");
    let mut players = Vec::new();
    let mut crystals = Vec::new();
    for tick in 1..=200 {
        let due = fight.tick();
        if due.players {
            players.push(tick);
        }
        if due.crystals {
            crystals.push(tick);
        }
        assert!(due.dragon, "a fight with no dragon finds one every tick until it is here");
    }
    // The counter starts at 21, so the first scan is the fight's first tick; every scan after it is
    // twenty ticks later (the reset happens on the tick that scanned).
    assert_eq!(players, vec![1, 21, 41, 61, 81, 101, 121, 141, 161, 181]);
    assert_eq!(crystals, vec![100, 200]);
    // Once the dragon is here it counts for 1200 ticks of absence before the fight looks again.
    let mut fight = dragon::Fight { dragon_absent: false, players: 0, crystals: 0, dragon: 0, dragon_killed: false, has_previously_killed_dragon: false };
    let mut spawned = Vec::new();
    for tick in 1..=2400 {
        if fight.tick().dragon {
            spawned.push(tick);
        }
    }
    assert_eq!(spawned, vec![1200, 2400]);
    // A killed fight spawns nothing, and still counts crystals.
    let mut killed = dragon::Fight { dragon_killed: true, dragon_absent: true, players: 0, crystals: 0, dragon: 0, has_previously_killed_dragon: false };
    let mut any_dragon = false;
    let mut scans = 0;
    for _ in 0..200 {
        let due = killed.tick();
        any_dragon |= due.dragon;
        scans += usize::from(due.crystals);
    }
    assert!(!any_dragon);
    assert_eq!(scans, 2, "the crystal scan keeps its own clock over 200 ticks");
}

#[test]
fn a_part_takes_a_blow_by_its_own_row() {
    use dragon::{Attacker, Blow};
    assert_eq!(dragon::HEAD, 0);
    assert_eq!(dragon::MIN_HURT, 0.01);
    // The head takes it whole; every other box quarters it and adds the jar's own `min(a, 1)`
    // (`hurt@37-@57`).
    assert_eq!(dragon::hurt(Phase::HoldingPattern, dragon::HEAD, Blow::Other, Attacker::Player, 10.0), Some(10.0));
    assert_eq!(dragon::hurt(Phase::HoldingPattern, 3, Blow::Other, Attacker::Player, 10.0), Some(3.5));
    assert_eq!(dragon::hurt(Phase::HoldingPattern, 3, Blow::Other, Attacker::Player, 0.4), Some(0.5));
    // Under `0.01` the blow is refused (the jar answers false and the dragon keeps its health).
    assert_eq!(dragon::hurt(Phase::HoldingPattern, 3, Blow::Other, Attacker::Player, 0.004), None);
    assert_eq!(dragon::hurt(Phase::HoldingPattern, dragon::HEAD, Blow::Other, Attacker::Player, 0.004), None);
    // A dying dragon takes nothing at all, from any part.
    assert_eq!(dragon::hurt(Phase::Dying, dragon::HEAD, Blow::Other, Attacker::Player, 10.0), None);
    // `AbstractDragonSittingPhase.onHurt`: an arrow or a wind charge does nothing to a seated dragon.
    assert_eq!(dragon::hurt(Phase::SittingScanning, dragon::HEAD, Blow::Arrow, Attacker::Player, 10.0), None);
    assert_eq!(dragon::hurt(Phase::SittingScanning, dragon::HEAD, Blow::WindCharge, Attacker::Player, 10.0), None);
    assert_eq!(dragon::hurt(Phase::SittingScanning, dragon::HEAD, Blow::Other, Attacker::Player, 10.0), Some(10.0));
    // ... and a flying one takes the arrow.
    assert_eq!(dragon::hurt(Phase::HoldingPattern, dragon::HEAD, Blow::Arrow, Attacker::Player, 10.0), Some(10.0));
    // `hurt@70-@87`: a blow whose causing entity is no player, and whose type is not in
    // `#always_hurts_ender_dragons` (`#is_explosion` is its one entry), never reaches the health row —
    // a skeleton's or a dispenser's arrow bounces off the boss.
    assert_eq!(dragon::hurt(Phase::HoldingPattern, dragon::HEAD, Blow::Other, Attacker::Other, 10.0), None);
    assert_eq!(dragon::hurt(Phase::HoldingPattern, dragon::HEAD, Blow::Arrow, Attacker::Other, 10.0), None);
    assert_eq!(dragon::hurt(Phase::HoldingPattern, dragon::HEAD, Blow::Other, Attacker::Explosion, 10.0), Some(10.0));
    // The gate stands after the two refusals and before the health row (`@59-@69`, then `@70-@87`): a
    // player's blow under `0.01` is still refused, and a player's arrow at a seated dragon still is.
    assert_eq!(dragon::hurt(Phase::HoldingPattern, dragon::HEAD, Blow::Other, Attacker::Explosion, 0.004), None);
    assert_eq!(dragon::hurt(Phase::Dying, dragon::HEAD, Blow::Other, Attacker::Explosion, 10.0), None);
    assert_eq!(dragon::hurt(Phase::SittingScanning, dragon::HEAD, Blow::Arrow, Attacker::Other, 10.0), None);
    // A quarter of 200: 51 knocks it off its seat, 50 does not (`>`).
    assert_eq!(dragon::SITTING_TAKEOFF_FRACTION, 0.25);
    assert!(!dragon::sitting_takeoff(50.0, 200.0));
    assert!(dragon::sitting_takeoff(50.1, 200.0));
    // `handleKillingBlow`: a standing dragon is left at one and dying; a seated one is spared.
    assert_eq!(dragon::killing_blow(Phase::HoldingPattern), Some(1.0));
    assert_eq!(dragon::killing_blow(Phase::SittingFlaming), None);
    assert_eq!(dragon::killing_blow(dragon::INITIAL), None, "a new manager hovers, and hovering sits");
}

#[test]
fn the_clocks_restart_at_their_phases() {
    let mut clocks = Clocks { scanning_time: 40, flame_ticks: 190, flame_count: 3, attacking_ticks: 39, time_since_charge: 9, first_tick: false };
    clocks.begin(Phase::SittingScanning);
    assert_eq!((clocks.scanning_time, clocks.flame_ticks), (0, 190));
    clocks.begin(Phase::SittingFlaming);
    // `DragonSittingFlamingPhase.begin@5-@12`: `flameTicks = 0`, then `++flameCount` — the count is the
    // sitting's, not the visit's, so it survives the visit and climbs one round each time.
    assert_eq!((clocks.flame_ticks, clocks.flame_count), (0, 4), "the sitting's fourth round");
    // `DragonLandingPhase.doServerTick@64-@80`: only a landing that reaches the podium clears it.
    clocks.reset_flame_count();
    assert_eq!(clocks.flame_count, 0);
    clocks.begin(Phase::SittingFlaming);
    assert_eq!(clocks.flame_count, 1, "the sitting after a landing spends its first round");
    clocks.begin(Phase::SittingAttacking);
    assert_eq!(clocks.attacking_ticks, 0);
    clocks.begin(Phase::ChargingPlayer);
    assert_eq!(clocks.time_since_charge, 0);
    clocks.begin(Phase::Takeoff);
    assert!(clocks.first_tick);
    // A phase with no clock of its own clears nothing.
    let before = clocks;
    clocks.begin(Phase::HoldingPattern);
    assert_eq!(clocks, before);
    // A sitting loops scan, roar, flame and the flame's own `begin` is what counts the four: the
    // `doServerTick@20-@25` `flameCount >= 4` is the takeoff a `= 1` begin could never reach.
    let mut sitting = Clocks::default();
    assert_eq!(sitting.flame_count, 0, "a new dragon has spent no round");
    for round in 1..=dragon::FLAME_ROUNDS {
        sitting.begin(Phase::SittingFlaming);
        assert_eq!(sitting.flame_count, round);
    }
    assert!(sitting.flame_count >= dragon::FLAME_ROUNDS);
    assert_eq!(dragon::ROAR_DURATION, 40);
    assert_eq!(dragon::FLAME_DURATION, 200);
    assert_eq!(dragon::FLAME_ROUNDS, 4);
    assert_eq!(dragon::SCAN_TARGET_TICKS, 25);
    assert_eq!(dragon::SCAN_IDLE_TICKS, 100);
    assert_eq!(dragon::CHARGE_RECOVERY_TIME, 10);
}

#[test]
fn the_dragons_move_is_the_whole_delta() {
    let p = Vec3::new(0.5, 128.0, 0.5);
    let delta = Vec3::new(0.25, -0.07, -1.5);
    let (next, moved) = dragon::move_no_physics(p, delta);
    assert_eq!(next, Vec3::new(0.75, 127.93, -1.0));
    // No axis hit: the box took everything it wanted, so every collision flag is false, `onGround`
    // with them.
    assert_eq!((moved.wanted, moved.moved), (delta, delta));
    assert!(!moved.x && !moved.y && !moved.z);
    assert!(!moved.horizontal() && !moved.below());
    assert!(moved.applies());
    // Even a zero delta is "moved all it wanted" in the jar's branch: `setPos` is unconditional there.
    let (same, _) = dragon::move_no_physics(p, Vec3::default());
    assert_eq!(same, p);
}

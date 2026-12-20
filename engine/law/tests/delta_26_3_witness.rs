//! The 26.3 delta witnesses: the gates the bytecode dossier (`delta-26.3-bytecode.md`) and
//! `jobs/law-26.3/diff.md` confirmed, each driven at both DataVersions.
//!
//! `oracles/nature` plays 26.2 (`cell::DATA_VERSION` = 4903), so every path the judge reaches is the
//! 26.2 gate: the default is `travel_in(BUILD_DELTA, ..)` and `pearl_tick` is `pearl_tick_at(DATA_VERSION)`.
//! `Delta::at(5023)` is what the same body does on the 26.3 jar; every gate is a row of the scar
//! table `SCARS`, and no file but that table compares a data version.

use law::basis::body::{pushable, travel_in, Fluid as Medium, Moved};
use law::basis::cell::DATA_VERSION;
use law::basis::sweep::{entity_query, shapes, Delta, Flag, BUILD_DELTA, SCARS};
use law::pearl::{pearl_tick_at, PearlState};
use law::{Aabb, Block, BoxWorld, Vec3, VoxelShape};

/// `Attributes.GRAVITY` (`LivingEntity.travelInAir`).
const GRAVITY: f64 = 0.08;

/// The DataVersions the witnesses drive: 26.2 and 26.3, as `pearl_momentum.tsv` keys them.
const V26_2: i32 = 4903;
const V26_3: i32 = 5023;

/// The flag a scar row gates, read off a delta — the test's own mapping, so a row that drifted from
/// its field fails here.
fn flag_of(delta: Delta, flag: Flag) -> bool {
    match flag {
        Flag::MomentumReset => delta.momentum_reset,
        Flag::BounceAtGravity => delta.bounce_at_gravity,
        Flag::EntitySweepUpStep => delta.entity_sweep_up_step,
        Flag::PushableTicksChunk => delta.pushable_ticks_chunk,
        Flag::SpectatorPortalRefused => delta.spectator_portal_refused,
    }
}

#[test]
fn the_delta_set_flips_at_each_scar_rows_since() {
    // 26.2 plays every row off; each row turns its flag on at its own `since` and keeps it after.
    assert_eq!(Delta::at(V26_2), Delta::default(), "26.2 plays every row off");
    for row in SCARS {
        assert!(!flag_of(Delta::at(row.since - 1), row.flag), "{} off before {}", row.method, row.since);
        assert!(flag_of(Delta::at(row.since), row.flag), "{} on at {}", row.method, row.since);
        assert!(flag_of(Delta::at(row.since + 1), row.flag), "{} kept after {}", row.method, row.since);
    }
    assert_eq!(Delta::at(V26_3 + 1), Delta::at(V26_3), "a later release keeps 26.3's gates");
    // The build's default is the jar table's release, so a 26.2 table plays every 26.2 gate; moving
    // the table to 26.3 turns them all on at once.
    assert_eq!(BUILD_DELTA, Delta::at(DATA_VERSION));
    assert_eq!(BUILD_DELTA.momentum_reset, flag_of(Delta::at(DATA_VERSION), Flag::MomentumReset));
}

/// `pearl_momentum.tsv` row: the owner's velocity through `ThrownEnderpearl.onHit`'s transition, read
/// from the jar of that DataVersion (`PearlMomentum.java`).
fn momentum_row(version: i32) -> [u64; 3] {
    let raw = include_str!("data/pearl_momentum.tsv")
        .lines()
        .find_map(|line| line.split_once('\t').filter(|(id, _)| id.trim() == version.to_string().as_str()))
        .map(|(_, bits)| bits)
        .unwrap_or_else(|| panic!("pearl_momentum.tsv has no row for {version}"));
    let fields: Vec<u64> = raw.split('\t').map(|f| u64::from_str_radix(f.trim(), 16).unwrap()).collect();
    [fields[0], fields[1], fields[2]]
}

#[test]
fn thrown_enderpearl_landing_keeps_the_owners_velocity_on_26_2_and_zeroes_it_on_26_3() {
    let mut floor = BoxWorld::default();
    floor.fill([-4, 63, -4], [4, 63, 4], Block::full());
    // The owner's velocity at the landing: 0.25, -0.125, 0.5 — the row's 26.2 bits.
    let before = Vec3::new(0.25, -0.125, 0.5);
    let mut seen = Vec::new();
    for version in [V26_2, V26_3] {
        let mut pearl = PearlState::new(Vec3::new(0.5, 65.5, 0.5), Vec3::new(0.0, -1.0, 0.0));
        assert!(pearl_tick_at(version, &floor, &mut pearl, &[], true).is_none(), "{version} t1 flies");
        let landing = pearl_tick_at(version, &floor, &mut pearl, &[], true)
            .unwrap_or_else(|| panic!("{version} lands on t2"));
        // Both releases hand the transition `oldPosition()`, reset the fall distance and pay 5.0f:
        // 26.3 changed the momentum alone.
        assert_eq!(landing.teleport_pos, pearl.old_pos, "{version} teleports to oldPosition");
        assert!(landing.reset_fall_distance, "{version} resetFallDistance");
        assert_eq!(landing.damage, 5.0, "{version} hurtServer(5.0f)");
        // The momentum flag is the scar table's row, not a comparison here.
        let row = SCARS.iter().find(|row| row.flag == Flag::MomentumReset).expect("momentum row");
        assert_eq!(landing.reset_momentum, version >= row.since, "{version} momentum flag");
        let velocity = landing.owner_velocity(before);
        let bits = [velocity.x.to_bits(), velocity.y.to_bits(), velocity.z.to_bits()];
        assert_eq!(bits, momentum_row(version), "{version} owner velocity bits");
        seen.push(bits);
    }
    // 26.2 hands the transition the owner's own velocity (`Relative.DELTA` for a server player,
    // `getDeltaMovement()` otherwise) and the owner keeps it; 26.3 hands `Relative.ROTATION` alone or
    // `Vec3.ZERO`, so both branches land on `+0.0` — the law's landing carries one flag for both.
    assert_eq!(seen[0], [before.x.to_bits(), before.y.to_bits(), before.z.to_bits()], "26.2 keeps it");
    assert_eq!(seen[1], [0, 0, 0], "26.3 zeroes it");
    assert_eq!(momentum_row(V26_3), [0, 0, 0], "the 26.3 artefact row is the zero");
}

#[test]
fn the_bounce_floor_is_strict_on_26_2_and_inclusive_on_26_3() {
    // `-movement.y` against gravity: the floor blocks the vertical bounce under one gravity on both
    // releases and at one gravity on 26.3 only. An item's gravity is 0.04 and it rests at `vy` 0, so
    // the tick it comes down lands exactly on `0.04` — the one corpus line the recorded run parts at
    // (`chaos/box_38`: 26.2 `vy` +0.03136, 26.3 +0.0).
    for delta in [Delta::at(V26_2), Delta::at(V26_3)] {
        assert!(delta.refuses_bounce(0.0392, 0.04), "{delta:?} under one gravity");
        assert!(!delta.refuses_bounce(0.0408, 0.04), "{delta:?} past one gravity");
        // The player is inert: `travelInAir` drags 0.98 after gravity, so a resting body's next fall is
        // 0.0784, under one gravity, and both releases refuse the bounce there.
        assert!(delta.refuses_bounce(0.0784, GRAVITY), "{delta:?} a resting player's fall");
    }
    assert!(!Delta::at(V26_2).refuses_bounce(0.04, 0.04), "26.2 bounces at exactly one gravity");
    assert!(Delta::at(V26_3).refuses_bounce(0.04, 0.04), "26.3 refuses the bounce there");

    // The consequence on the jar's own arithmetic: a living fall of exactly one gravity onto a block
    // of restitution 1.0, the move stopped a hair short by the floor.
    let moved = Moved::new(Vec3::new(0.0, -GRAVITY, 0.0), Vec3::new(0.0, -0.0784, 0.0));
    let restituted = |delta: Delta| {
        let mut v = moved.wanted;
        let vertical = if delta.refuses_bounce(-v.y, GRAVITY) { 0.0 } else { 1.0 };
        moved.restitute(&mut v, 0.0, vertical, || (GRAVITY, 0.98f32));
        v
    };
    assert!(restituted(Delta::at(V26_2)).y > 0.0, "26.2 kicks back");
    assert_eq!(restituted(Delta::at(V26_3)).y.to_bits(), 0.0f64.to_bits(), "26.3 keeps +0.0");

    // The same pair end to end, through `travel`'s own gate and its air drag afterwards.
    let fall = Vec3::new(0.0, -GRAVITY, 0.0);
    let run = |delta: Delta| {
        let (mut p, mut v) = (Vec3::new(0.5, 64.5, 0.5), fall);
        let m = travel_in(delta, &mut p, &mut v, Medium::Air, 1.0, false, None, |d| Vec3::new(d.x, -0.0784, d.z), |_| 1.0, |_| (1.0, false), |_| false);
        (m, v)
    };
    let (two, v_two) = run(Delta::at(V26_2));
    let (three, v_three) = run(Delta::at(V26_3));
    assert!(two.below() && three.below(), "both landed");
    assert!(v_two.y > 0.0, "26.2 bounces: {v_two:?}");
    // 26.3 refuses it and the air drag leaves the body falling again at gravity × 0.98.
    assert_eq!(v_three.y.to_bits(), (-(GRAVITY * 0.98f32 as f64)).to_bits(), "26.3 is left falling: {v_three:?}");

    // The judge's entry point is the table's release, and it bounces exactly as that delta does.
    let (mut p, mut v) = (Vec3::new(0.5, 64.5, 0.5), fall);
    travel_in(BUILD_DELTA, &mut p, &mut v, Medium::Air, 1.0, false, None, |d| Vec3::new(d.x, -0.0784, d.z), |_| 1.0, |_| (1.0, false), |_| false);
    let table = if BUILD_DELTA.bounce_at_gravity { v_three.y } else { v_two.y };
    assert_eq!(v.y.to_bits(), table.to_bits(), "the default is the table's release");
}

#[test]
fn the_entity_collision_box_grows_by_max_up_step_on_26_3() {
    // A 1.8-high body on the floor, its wanted move east and a little down, with another body standing
    // on the ledge two blocks up beside it.
    let body = Aabb::new(0.3, 64.0, 0.3, 0.9, 65.8, 0.9);
    let movement = Vec3::new(0.2, -0.0784, 0.0);
    let ledge = Aabb::new(1.0, 66.0, 0.3, 1.6, 67.8, 0.9);
    let strict = entity_query(body, movement, 0.6, Delta::at(V26_2));
    let inclusive = entity_query(body, movement, 0.6, Delta::at(V26_3));
    // 26.2 gathers what `bounds.expandTowards(movement)` covers; that box stops at the body's top.
    assert!(!strict.intersects(ledge), "26.2 never sees the body on the ledge");
    // 26.3 also grows it by `maxUpStep` straight up, so the same gather now holds it.
    assert!(inclusive.intersects(ledge), "26.3 sees it through the step");
    // Everything below the step is the same box: x and z untouched, and the bottom unmoved.
    assert_eq!([inclusive.min.x, inclusive.min.y, inclusive.min.z], [strict.min.x, strict.min.y, strict.min.z]);
    assert_eq!([inclusive.max.x, inclusive.max.z], [strict.max.x, strict.max.z]);
    assert_eq!(inclusive.max.y.to_bits(), (strict.max.y + 0.6f32 as f64).to_bits());
    // A body that cannot step up (`maxUpStep` 0: a boat, an arrow) sees one box on both releases.
    assert_eq!(entity_query(body, movement, 0.0, Delta::at(V26_3)), entity_query(body, movement, 0.0, Delta::at(V26_2)));

    // The consequence: the step-up sweep is over the gathered list, so only 26.3's list can hold it.
    let lifted = Vec3::new(0.2, 0.5, 0.0);
    let shape = VoxelShape::boxes(&[ledge]);
    let clear = shapes(lifted, body, &[]);
    let held = shapes(lifted, body, &[shape]);
    assert_eq!(clear, lifted, "nothing to hit");
    assert!(held.x < clear.x, "the ledge body holds the step-up short: {held:?}");
    assert_eq!(held.y, lifted.y, "the lift itself is free");
}

#[test]
fn is_pushable_gains_the_entity_ticking_chunk_gate_on_26_3() {
    for delta in [Delta::at(V26_2), Delta::at(V26_3)] {
        assert!(!pushable(delta, false, false, false, true, true), "{delta:?} dead");
        assert!(!pushable(delta, true, true, false, true, true), "{delta:?} spectator");
        assert!(!pushable(delta, true, false, true, true, true), "{delta:?} on a climbable");
        assert!(pushable(delta, true, false, false, true, false), "{delta:?} always ticking: a player");
        assert!(pushable(delta, true, false, false, false, true), "{delta:?} entity-ticking chunk");
    }
    // The one body 26.2 pushed and 26.3 does not: a live body the server stopped ticking.
    assert!(pushable(Delta::at(V26_2), true, false, false, false, false), "26.2 asks the life gates only");
    assert!(!pushable(Delta::at(V26_3), true, false, false, false, false), "26.3 requires a ticking chunk");
}
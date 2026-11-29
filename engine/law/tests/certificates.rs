//! The certificates' rows: the *crossings* of four per-tick behaviours, recorded from the law at
//! session HEAD (`9a56d9f4`, when all four were polled) and asserted unchanged afterwards.
//!
//! A row here is a sequence, not a step: `(initial state) -> the ticks at which the observable
//! changes`. That is the only shape that pins a cadence — the single-step tables
//! (`FIRE_BASETICK`, `REGEN_GUARD`, `FREEZE_STEP` in `tests/data/*.tsv`) pin one call each and
//! cannot see whether the law fires at tick 10 or at every tick.
//!
//! Each table below was produced by the polling code and is the witness the certificate must
//! reproduce bit for bit. Nothing here is derived from the certificate's own arithmetic.

use law::basis::cell::StateId;
use law::interact::BlockId;
use law::sim::SimWorld;
use law::{BoxWorld, ContactDamage, Input, PlayerState, Profile, Vec3};

/// A player with physics off: every row here observes a cadence, not a trajectory.
fn still(fire: i32) -> PlayerState {
    PlayerState {
        remaining_fire_ticks: fire,
        profile: Profile { no_physics: true, ..Default::default() }.into(),
        ..PlayerState::default()
    }
}

/// The ticks at which a burning body asks for fire damage, in `1..=ticks`, and its count after.
fn fire_burns(fire: i32, ticks: i32) -> (Vec<i32>, i32) {
    let world = BoxWorld::default();
    let mut s = still(fire);
    let mut burns = Vec::new();
    for t in 1..=ticks {
        if law::tick_with_contact(&mut s, &world, &Input::default()) == Some(ContactDamage::OnFire) {
            burns.push(t);
        }
    }
    (burns, s.remaining_fire_ticks)
}

/// `FIRE_BURN`: the ignition count, the ticks it burns at, the count at the end of 45 ticks.
/// The crossings are the multiples of 20 the count passes *through*: 300 burns at 1/21/41,
/// 41 at 2/22 (40 then 20), 39 only at 20, and a count below 20 never burns at all.
/// A negative count is the grace and is not stepped.
const FIRE_BURN: [(i32, &[i32], i32); 9] = [
    (300, &[1, 21, 41], 255),
    (41, &[2, 22], 0),
    (21, &[2], 0),
    (20, &[1], 0),
    (40, &[1, 21], 0),
    (39, &[20], 0),
    (19, &[], 0),
    (0, &[], 0),
    (-20, &[], -20),
];

#[test]
fn fire_crossings_are_the_multiples_of_twenty_it_passes() {
    for (fire, burns, after) in FIRE_BURN {
        assert_eq!(fire_burns(fire, 45), (burns.to_vec(), after), "ignition count {fire}");
        // The schedule the certificate hands a caller, cut to the window this row observes, is the
        // same list the tick produced.
        assert_eq!(
            law::core::fire_burn_crossings(fire, 1).take_while(|t| *t <= 45).collect::<Vec<_>>(),
            burns.to_vec(),
            "the forward schedule of ignition count {fire}"
        );
    }
}

/// The regeneration triple: `(health, food, saturation)`.
fn resources(s: &PlayerState) -> (u32, i32, u32) { (s.health.to_bits(), s.food_level, s.saturation.to_bits()) }

fn regen_changes(difficulty: u8, natural: bool, health: f32, food: i32, saturation: f32, ticks: i32) -> (Vec<i32>, (u32, i32, u32)) {
    let mut world = BoxWorld::default();
    world.difficulty = difficulty;
    world.natural_regeneration = natural;
    let mut s = PlayerState { health, food_level: food, saturation, ..PlayerState::default() };
    let mut changes = Vec::new();
    let mut was = resources(&s);
    for t in 1..=ticks {
        // The schedule, read from the state as it stands before the tick: when it names this tick,
        // this tick must change the triple. A certificate may under-promise no event; it may never
        // invent one.
        let predicted = law::core::next_regeneration(&s, &world, t - 1) == Some(t);
        law::tick_server_resources(&mut s, &world, t);
        let now = resources(&s);
        if predicted { assert_ne!(now, was, "the schedule named tick {t} and nothing changed"); }
        if now != was { changes.push(t); was = now; }
    }
    (changes, was)
}

/// `REGEN_CROSS`: `(difficulty, natural regeneration, health, food, saturation)` -> the ticks the
/// triple changes at, and the triple after 40 ticks. Two periods, not two polls: food every 10,
/// health and saturation every 20, and the food clock (a `Clock`, not a poll) heals in between —
/// hence the 1/6 at tick 10 in the first row. A guard that refuses leaves the triple untouched.
const REGEN_CROSS: [(u8, bool, u32, i32, u32, &[i32], u32, i32, u32); 6] = [
    (0, true, 0x4198_0000, 19, 0x3F80_0000, &[10, 20, 40], 0x41A0_0000, 20, 0x4040_0000),
    (0, true, 0x4198_0000, 20, 0x4198_0000, &[10, 11, 20, 40], 0x41A0_0000, 20, 0x41A0_0000),
    (0, true, 0x4120_0000, 21, 0x0000_0000, &[20, 30, 40], 1_095_412_395, 21, 1_073_741_824),
    (2, true, 0x4198_0000, 19, 0x3F80_0000, &[], 0x4198_0000, 19, 0x3F80_0000),
    (0, false, 0x4198_0000, 19, 0x3F80_0000, &[], 0x4198_0000, 19, 0x3F80_0000),
    (0, true, 0x41A0_0000, 20, 0x41A0_0000, &[], 0x41A0_0000, 20, 0x41A0_0000),
];

#[test]
fn regeneration_changes_at_the_multiples_of_ten_and_twenty() {
    for (difficulty, natural, health, food, saturation, changes, end_health, end_food, end_saturation) in REGEN_CROSS {
        let got = regen_changes(difficulty, natural, f32::from_bits(health), food, f32::from_bits(saturation), 40);
        assert_eq!(got, (changes.to_vec(), (end_health, end_food, end_saturation)),
            "difficulty {difficulty}, natural regeneration {natural}, food {food}");
    }
}

/// The freeze counter and its damage, stepped by a caller that stores the counter each tick.
fn frost_changes(frozen0: i32, in_powder: bool, can_freeze: bool, ticks: i32, first_tick: i32) -> (Vec<i32>, Vec<i32>, i32) {
    let mut frozen = frozen0;
    let (mut decayed, mut damaged) = (Vec::new(), Vec::new());
    for t in first_tick..first_tick + ticks {
        let (next, _, damage) = law::server_freeze_step(frozen, in_powder, can_freeze, true, t);
        if next != frozen { decayed.push(t); }
        if damage.is_some() { damaged.push(t); }
        frozen = next;
    }
    (decayed, damaged, frozen)
}

/// `FROST_CROSS`: `(frozen, in powder snow, can freeze, first tick, ticks)` -> the last tick the
/// counter moved on inside the window (`None`: it is held), the tick it reached 0 at (`None`: not
/// inside the window), the ticks damage is asked for, and the counter at the end. In powder snow the
/// counter is held (the inside-block collector raises it, not this step) and damage falls on every
/// 40th tick; out of it the counter loses 2 a tick, so a thaw from 141 takes 71 ticks and never
/// reaches the damage threshold of 140.
const FROST_CROSS: [(i32, bool, bool, i32, i32, Option<i32>, Option<i32>, &[i32], i32); 6] = [
    (140, true, true, 1, 45, None, None, &[40], 140),
    (141, false, true, 1, 75, Some(71), Some(71), &[], 0),
    (10, false, true, 1, 8, Some(5), Some(5), &[], 0),
    (140, false, true, 40, 75, Some(109), Some(109), &[], 0),
    (0, true, true, 1, 3, None, None, &[], 0),
    (141, false, false, 1, 3, Some(3), None, &[], 135),
];

#[test]
fn frost_holds_in_powder_snow_and_thaws_two_a_tick() {
    let last = |first: i32, ticks: i32| first + ticks - 1;
    for (frozen0, in_powder, can_freeze, first, ticks, moved_to, thaw_at, damaged, end) in FROST_CROSS {
        let (decayed, got_damaged, got_end) = frost_changes(frozen0, in_powder, can_freeze, ticks, first);
        let expected: Vec<i32> = moved_to.map_or_else(Vec::new, |last| (first..=last).collect());
        assert_eq!(decayed, expected, "frozen {frozen0}, powder snow {in_powder}, from {first}");
        assert_eq!(got_damaged, damaged.to_vec(), "frozen {frozen0}, powder snow {in_powder}: damage ticks");
        assert_eq!(got_end, end, "frozen {frozen0}, powder snow {in_powder}: counter after {ticks} ticks");
        // The forward schedules are the same two facts: the thaw tick, and the damage crossings
        // inside the window this row observes, damning only the ticks the counter is at the
        // threshold on — the counter's own path read forward, never the loop's return values.
        if let Some(thaw) = thaw_at {
            assert_eq!(law::core::frost_thaw_tick(frozen0, first), thaw, "thaw schedule from {frozen0} at {first}");
        }
        let held = in_powder && can_freeze;
        let counter_at = |t: i32| if held { frozen0 } else { (frozen0 - law::core::FROST_THAW_RATE * (t - first + 1)).max(0) };
        let crossings: Vec<i32> = law::core::frost_damage_crossings(first)
            .take_while(|t| *t <= last(first, ticks))
            .filter(|t| counter_at(*t) >= law::core::FROST_THRESHOLD)
            .collect();
        assert_eq!(crossings, damaged.to_vec(), "damage schedule from tick {first}");
    }
}

// ---------------------------------------------------------------------------
// Item 2: the entity phase. Nothing here is a cadence that can be skipped.
// ---------------------------------------------------------------------------

/// `PHASE_FALL`: the ticks a falling block's carried position changes at, from `1..=ticks`, and the
/// tick it lands on. Recorded from `step_tick`, which walks every entity every tick.
const PHASE_FALL_TICKS: i32 = 6;

#[test]
fn a_falling_block_changes_every_tick() {
    let base = BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    let pos = [0, 100, 0];
    let sand = StateId::of(BlockId::of("sand"), &[]);
    sim.set_cell_raw(pos, sand);
    sim.spawn_falling_block(pos, sand);
    sim.set_cell_with_flags(pos, StateId::AIR, law::neighbor::update_flags::ALL);
    let mut changed = Vec::new();
    let mut was = sim.falling_blocks[0].pos;
    for t in 1..=PHASE_FALL_TICKS {
        sim.step_tick();
        let now = sim.falling_blocks.first().map(|fb| fb.pos).unwrap_or(Vec3::default());
        if now != was { changed.push(t); was = now; }
    }
    assert_eq!(changed, (1..=PHASE_FALL_TICKS).collect::<Vec<_>>(), "a falling body's position changes on every tick it is walked");
}

/// `PHASE_REST`: a body standing on a floor changes nothing, tick after tick — the other half of
/// item 2's question. Recorded, not asserted away: if a resting body's tick moved it, no certificate
/// could skip it.
#[test]
fn a_resting_body_changes_nothing() {
    use law::basis::cell::WorldMut;
    let base = BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    for x in -1..=1 { for z in -1..=1 { sim.set([x, 63, z], StateId::of(BlockId::of("stone"), &[])); } }
    let idx = sim.spawn_living(law::sim::SimLivingEntity { position: Vec3::new(0.5, 64.0, 0.5), on_ground: true, ..Default::default() });
    let mut changed = Vec::new();
    let mut was = (sim.living_entities[idx].position, sim.living_entities[idx].velocity);
    for t in 1..=8 {
        sim.step_tick();
        let now = (sim.living_entities[idx].position, sim.living_entities[idx].velocity);
        if now.0 != was.0 || now.1 != was.1 { changed.push(t); was = now; }
    }
    // It settles on the first tick it is walked (the tick sets `on_ground`/`velocity`) and is still
    // after that: the state a certificate would skip is reached one tick late, which is why the
    // skip needs the body's own deadline field and not a per-tick test.
    assert_eq!(changed, vec![1], "a resting body settles on its first tick and moves on none after it");
}

// ---------------------------------------------------------------------------
// The hook scan (`check_world_hooks`): the row `world_sim.tsv` does not have.
// ---------------------------------------------------------------------------

/// A pressure plate's `power` property, read from the cell the sim wrote.
fn plate_power(sim: &SimWorld<BoxWorld>, pos: law::BlockPos) -> u8 {
    let cell = sim.cell(pos);
    // A binary plate carries `powered`; only the weighted ones carry `power`.
    cell.get("power").map(|p| p.parse::<u8>().unwrap())
        .unwrap_or_else(|| if cell.get("powered") == Some("true") { 15 } else { 0 })
}

/// `HOOK_PLATE`: a plate under a body, stepped through `step_tick` — the row `world_sim.tsv` does
/// not have. Recorded from the polling scan, where `check_world_hooks` walks *every* plate in the
/// world every tick. It settles the leaving question by measurement: the scan only ever *presses*
/// (a Contact input on an inactive plate), and the release is the plate's own scheduled tick 20
/// ticks later, so no last-tick box is needed to clear a plate.
#[test]
fn a_plate_follows_the_body_that_stands_on_it() {
    use law::basis::cell::WorldMut;
    let base = BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    for x in -2..=5i32 { for z in -2..=2i32 { sim.set([x, 63, z], StateId::of(BlockId::of("stone"), &[])); } }
    let plate = [0, 64, 0];
    sim.set_cell_raw(plate, BlockId::of("stone_pressure_plate").default_state());
    let body = sim.spawn_living(law::sim::SimLivingEntity { position: Vec3::new(0.5, 64.0, 0.5), on_ground: true, ..Default::default() });

    let mut powers = Vec::new();
    for _ in 1..=3 {
        sim.step_tick();
        powers.push(plate_power(&sim, plate));
    }
    // The body moves off the plate and sits on the floor four blocks away.
    sim.living_entities[body].position = Vec3::new(4.5, 64.0, 0.5);
    for _ in 1..=27 {
        sim.step_tick();
        powers.push(plate_power(&sim, plate));
    }
    // Pressed from the tick the body stands in it, held for `pressed_time` (20 ticks), released by the
    // plate's own scheduled tick — not by the scan, which only ever presses.
    assert_eq!(powers, [[15u8; 20].to_vec(), [0u8; 10].to_vec()].concat(), "a plate is pressed by the scan and released by its own tick");
}

/// `HOOK_WIRE`: a tripwire line under a body, the same shape as the plate but released by the
/// wire's own recheck tick (`TRIPWIRE_RECHECK_PERIOD`), not by the scan.
#[test]
fn a_tripwire_follows_the_body_that_stands_on_it() {
    use law::basis::cell::WorldMut;
    let base = BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    for x in -2..=5i32 { for z in -2..=2i32 { sim.set([x, 63, z], StateId::of(BlockId::of("stone"), &[])); } }
    let wire = [0, 64, 0];
    sim.set_cell_raw(wire, BlockId::of("tripwire").default_state());
    let body = sim.spawn_living(law::sim::SimLivingEntity { position: Vec3::new(0.5, 64.0, 0.5), on_ground: true, ..Default::default() });
    let mut powered = Vec::new();
    for _ in 1..=3 {
        sim.step_tick();
        powered.push(sim.cell(wire).get("powered") == Some("true"));
    }
    sim.living_entities[body].position = Vec3::new(4.5, 64.0, 0.5);
    for _ in 1..=15 {
        sim.step_tick();
        powered.push(sim.cell(wire).get("powered") == Some("true"));
    }
    // Pressed from the first tick, released by the wire's own recheck tick ten ticks later — the
    // body left at tick 4 and the wire does not notice until the recheck, which is the point.
    assert_eq!(powered, [[true; 10].to_vec(), [false; 8].to_vec()].concat(), "a wire is pressed by the scan and released by its recheck tick");
}

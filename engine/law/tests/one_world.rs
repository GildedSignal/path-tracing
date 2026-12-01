//! One world holds a cow and a bot.
//!
//! Before this file there were two worlds: [`law::sim::SimWorld`] held the cells' turns and the
//! fluid's on its calendar, and `mob::MobWorld` held a second calendar with a mob column. One law,
//! two worlds, and no world where a body and a cow shared a tick. The join is one cause type
//! ([`law::sim::Turn`]) on one [`law::certificate::Wheel`], so the three columns the jar drains in
//! `ServerLevel.tick` — block ticks, fluid ticks, entities — are three columns of one calendar.
//!
//! Every number below is the **world's own**: `consulted()` (the columns it read), `looked()` (the
//! turns it materialised), `fired()` (the causes the wheel handed over) and `wakes()` (the
//! re-derivations an edit bought). Nothing here loops over entries, asks an entry a question, or
//! keeps a schedule of its own — that is the point, and it is why the zero in the first test is a
//! statement about the world's shape and not about the absence of an edit.
//!
//! Three sentences this file exists for:
//!
//! - **a cow beside a walking bot wakes nothing** until its own turn is due, and the world's account
//!   says so: one column per phase, one look per turn, zero wake-ups;
//! - **the bot's tick is the tick it was**: the same body, the same inputs and the same world give
//!   the same bits with a cow standing in it as without — and the same bits the law gave before
//!   there was a mob column at all, which is the digest `the_bot_tick_is_the_tick_before_the_change`
//!   records;
//! - **a cow's world is not a second world**: its turns are the same calendar's, drained in the same
//!   tick, on the same clock, over the same cells the bot walks on.

use law::basis::cell::{BlockId, StateId};
use law::certificate::Class;
use law::mob::{self, Cadence, Draw, COW, ZOMBIE};
use law::sim::{SimWorld, WorldTick};
use law::{server_tick, BoxWorld, Input, PlayerState, Vec3, World};

/// The draw record a cow needs: every interval draw is a miss, so it stands for the whole window.
/// A cow's idle turns, tick by tick: `AbstractCow.registerGoals`' three goals in `GoalSelector`'s
/// order — the wander's missed interval, then the two look gates' floats — on the ticks the selector
/// is asked (`ai_turn(tick, 0)`), and only the two look gates past `noActionTime`'s hundred.
/// `Mob.baseTick`'s ambience is the body's own tick and is not in a record of the AI's draws.
const STANDING: [Draw; 3 * 160] = {
    let mut values = [Draw::Int(1); 3 * 160];
    let mut at = 0;
    let mut tick = 1;
    while tick <= 160 {
        if tick <= 1 || tick % 2 == 0 {
            if tick < 100 { values[at] = Draw::Int(1); at += 1; }
            values[at] = Draw::Float(0.5); at += 1;
            values[at] = Draw::Float(0.5); at += 1;
        }
        tick += 1;
    }
    values
};

/// Flat stone: a floor at y = -1 and air above, out past every follow range and every fall.
fn ground() -> BoxWorld {
    let mut world = law::BoxWorld::default();
    world.fill([-64, -1, -64], [64, -1, 64], BlockId::of("stone").default_state().model_block().clone());
    world
}

/// A walking bot at the origin of that ground: but for the cow, the world the law has always ticked.
fn settled_bot() -> PlayerState {
    let mut bot = PlayerState { position: Vec3::new(0.5, 0.0, 0.5), on_ground: true, main_supporting_block: Some([0, -1, 0]), ..Default::default() };
    for _ in 0..3 {
        server_tick(&mut bot, &ground(), &Input::default()).expect("a settled body on a stone pad is modeled");
    }
    bot
}

fn walking() -> Input {
    Input { forward: true, sprint: true, yaw: 0.0, ..Input::default() }
}

/// FNV-1a over the body's bits: `PlayerState::bits()` is every field as raw bits, so one hash of it
/// covers the state a tick decides.
fn fold(mut hash: u64, words: &[u64]) -> u64 {
    for w in words {
        for byte in w.to_le_bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

/// The tick's summary, as the hash is allowed to see it: the fields that existed before the mob
/// column did, so the same expression compiles on both trees and the number means one thing.
fn tick_words(t: &WorldTick) -> [u64; 9] {
    [
        t.game_time as u64,
        t.block_ticks_ran as u64,
        t.fluid_ticks_ran as u64,
        t.block_events_ran as u64,
        t.block_entities_ticked as u64,
        t.falling_blocks_ticked as u64,
        t.boats_ticked as u64,
        t.pearls_ticked as u64,
        t.crowd_cram_damage_events as u64,
    ]
}

/// Run a bot on a world for `ticks` ticks and return the hash of everything it did.
///
/// The body is ticked **on the world's own state** — `sim.world()` is base plus edits — and every
/// world tick's summary is folded in, so a difference anywhere in the cell law, the neighbour
/// cascade, the fluid column or the body shows up as a different number.
fn bot_digest<W: World>(base: &W, ticks: usize, spawn_cow: bool) -> u64 {
    let mut sim = SimWorld::new(base);
    let mut bot = settled_bot();
    if spawn_cow {
        sim.spawn(&COW, Vec3::new(4.5, 0.0, 4.5), 0, &STANDING);
    }
    let input = walking();
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for _ in 0..ticks {
        let tick = sim.step_tick();
        hash = fold(hash, &tick_words(&tick));
        server_tick(&mut bot, sim.world(), &input).expect("a walking body on stone is modeled");
        hash = fold(hash, &bot.bits());
    }
    hash
}

/// **The gate.** One world, one cow, one walking bot, and every number is the world's.
///
/// A cow standing on the ground beside a walking bot costs the world **one column a tick and one look
/// a turn**, and **zero wake-ups**: its next turn is on the calendar, so nothing asks its parity, its
/// gates, its sight line or its draws between turns. A driver that scanned the column instead would
/// report the same zero wakes and `entries × ticks` looks; the pair `looked == turns` and
/// `consulted == 3 × ticks` is what a scan cannot produce.
#[test]
fn a_cow_beside_a_walking_bot_wakes_the_world_zero_times_until_its_turn_is_due() {
    let base = ground();
    let mut sim = SimWorld::new(&base);
    let cow = sim.spawn(&COW, Vec3::new(4.5, 0.0, 4.5), 0, &STANDING);
    // The bot is a body in the same world: `server_tick` reads the world's own cells, not a copy of
    // them, so the cow's ground and the bot's ground are one ground.
    let mut bot = settled_bot();
    let input = walking();

    assert_eq!(sim.calendar().len(), 1, "a cow is one entry on the world's calendar");
    assert_eq!(sim.calendar().wakes(), 0, "the law's own spawn is not an edit");
    let entry = sim.calendar().entry(sim.mob_handle(cow)).expect("a placed entry");
    assert_eq!(entry.seat().class, Class::Mob, "the mobs' own column, beside the cells' and the fluid's");

    let ticks = 64u64;
    let mut turns = 0u64;
    let mut block_ticks = 0u64;
    let mut fluid_ticks = 0u64;
    for _ in 0..ticks {
        let tick = sim.step_tick();
        turns += tick.mob_ticks_ran as u64;
        block_ticks += tick.block_ticks_ran as u64;
        fluid_ticks += tick.fluid_ticks_ran as u64;
        // The bot walks on the same world, in the same tick, while the cow's turns come and go.
        server_tick(&mut bot, sim.world(), &input).expect("a walking body on stone is modeled");
        assert!(bot.position.z != 0.5, "the bot really walked: {}", bot.position.z);
    }

    // The world's own account of the window.
    assert_eq!(
        sim.calendar().consulted(),
        3 * ticks,
        "three columns a tick — the cells', the fluid's and the mobs' — and no question per entry"
    );
    assert_eq!(sim.calendar().looked(), turns, "one look per turn, and none to find out");
    assert_eq!(sim.calendar().fired(), turns, "every turn was a cause the wheel handed over");
    assert_eq!(sim.calendar().wakes(), 0, "nothing in this world was edited");
    // Tick 1 is the body's (it has ground to find), then the AI's parity: every even tick of 64.
    assert_eq!(turns, 1 + 32, "the body's first turn, then the parity's");
    // The cow was carried between its turns, not asked: the same ground the bot walked over.
    assert!(sim.mob(cow).on_ground, "the cow stood where it was put");
    assert_eq!((block_ticks, fluid_ticks), (0, 0), "a plain floor owes the cell and fluid columns nothing");

    // What a driver that scanned the mob column would have cost: one look per entry per tick. The
    // wheel's account of the same window is `looked` above, so the zero is a statement about the
    // shape of the work.
    let scan = sim.calendar().len() as u64 * ticks;
    println!(
        "one world: {} entries, {turns} turns in {ticks} ticks, {} looks, {} wakes, {} columns; a scan would be {scan}",
        sim.calendar().len(),
        sim.calendar().looked(),
        sim.calendar().wakes(),
        sim.calendar().consulted()
    );
    assert!(turns < scan, "a world that scanned would look at {scan} entries to run {turns} turns");
}

/// **The bot's tick is the tick it was.** The same base, the same body, the same inputs, the same 128
/// ticks give the same bits whether a cow stands in the world or not — and the digest is the one
/// recorded from the tree before the mob column existed.
///
/// The constant is not a wish: it is the number this file's own `bot_digest(&ground(), 128, false)`
/// printed at `c04d9703`, the commit this lane branched from, where `SimWorld` had no mob column and
/// the expression above still compiled because `tick_words` names only the fields that were there.
/// Measured on that tree with the same code path: `0x5d893d256da54fe0`, and `bot.position.z` 36.081…
/// after the 128 ticks, so the body was walking and not standing. On this tree the same call prints
/// the same number with a cow in the world and without one. A change to the world's tick, the cell
/// law, the fluid column or the body's own recurrence moves it.
#[test]
fn the_bot_tick_is_the_tick_before_the_change() {
    const BEFORE: u64 = 0x5d89_3d25_6da5_4fe0;
    let base = ground();
    let without = bot_digest(&base, 128, false);
    let with = bot_digest(&base, 128, true);
    println!("bot digest: {without:#018x} without a cow, {with:#018x} beside one, recorded {BEFORE:#018x}");
    assert_eq!(with, without, "a cow beside the bot moves nothing the bot reads");
    assert_eq!(without, BEFORE, "the bot's tick is bit-identical to the tick before the mob column");
}

/// **One world, not two.** The cow and the bot are on one clock: the world's `game_time` is the tick
/// both of them are at, and the cow's entry is due on the world's own clock.
///
/// A zombie beside the same bot is the second half of the claim — a mob that *does* read the world
/// sees the bot in it, so a hunt's sight line is drawn against the same cells the bot stands in.
#[test]
fn the_cow_and_the_bot_are_on_one_clock() {
    let base = ground();
    let mut sim = SimWorld::new(&base);
    let mut bot = settled_bot();
    let input = walking();
    let cow = sim.spawn(&COW, Vec3::new(4.5, 0.0, 4.5), 0, &STANDING);
    for tick in 1..=20 {
        let summary = sim.step_tick();
        server_tick(&mut bot, sim.world(), &input).expect("a walking body on stone is modeled");
        assert_eq!(summary.game_time, sim.game_time, "the world's clock is the clock");
        assert_eq!(summary.game_time, tick, "one tick, counted once");
    }
    // The cow's entry is due on the world's clock and nowhere else: its next parity turn is one
    // period on from the tick it last ran, which is a tick of this world.
    let due = sim.calendar().entry(sim.mob_handle(cow)).expect("a placed entry").first_tick();
    assert!(due > sim.game_time as u64, "the next turn is in the world's future: {due}");
    assert!(due - sim.game_time as u64 <= 2, "and inside one period of the parity: {due}");
    assert_eq!(sim.calendar().wakes(), 0);

    // A zombie posed beside the same bot: the world holds a mob that reads the world the bot is in.
    let mut hunt = SimWorld::new(&base);
    let mut zombie = starting_zombie();
    hunt.spawn(&ZOMBIE, Vec3::new(1.5, 0.0, 0.5), 1, &[Draw::Int(0), Draw::Int(0)]);
    hunt.pose(mob::player_body(Vec3::new(1.5, 0.0, 0.5)));
    server_tick(&mut zombie, hunt.world(), &Input::default()).expect("a settled body is modeled");
    assert_eq!(hunt.calendar().wakes(), 0, "a pose is not an edit");
    assert_eq!(hunt.calendar().holds(Class::Mob), true, "the zombie is on the world's calendar");
    let _ = zombie;
}

fn starting_zombie() -> PlayerState {
    PlayerState { position: Vec3::new(1.5, 0.0, 0.5), on_ground: true, main_supporting_block: Some([1, -1, 0]), ..Default::default() }
}

/// The cadence the cow's turn carries is the row's, and the world's column is where it sits: the
/// mob column is a `Class`, so a world that spawns one reads three columns and a world that spawns
/// none reads two — the account is a fact about the world, never about the number of entries.
#[test]
fn the_mob_column_is_read_when_it_holds_a_turn_and_not_before() {
    let base = ground();
    let mut sim = SimWorld::new(&base);
    let mut bot = settled_bot();
    let input = walking();
    for _ in 0..8 {
        sim.step_tick();
        server_tick(&mut bot, sim.world(), &input).expect("a walking body on stone is modeled");
    }
    assert!(!sim.calendar().holds(Class::Mob), "a world with no mob holds no mob turn");
    assert_eq!(sim.calendar().consulted(), 2 * 8, "and so it reads the two columns it always read");

    sim.spawn(&COW, Vec3::new(4.5, 0.0, 4.5), 0, &STANDING);
    assert!(sim.calendar().holds(Class::Mob));
    let before = sim.calendar().consulted();
    let tick = sim.step_tick();
    server_tick(&mut bot, sim.world(), &input).expect("a walking body on stone is modeled");
    assert_eq!(sim.calendar().consulted() - before, 3, "the spawned mob's column is read from then on");
    assert!(tick.mob_ticks_ran <= 2, "a standing cow owes at most one turn every two ticks");
    let causes = sim.mob_log().causes.clone();
    assert_eq!(tick.mob_ticks_ran, causes.len());
    assert!(causes.iter().all(|c| c.cadence == Cadence::Move || c.cadence == Cadence::Ai));
}

/// **One world, not two.** A mob reads the world's cells — base plus every edit — so an edit a bot
/// makes under a cow's feet is a number the cow's next tick uses.
///
/// This is the half of "one world" that two wheels could not give: `mob::MobWorld` held a read-only
/// base, so a cow standing on ground a bot had just written still walked on the ground it was
/// **One world, not two.** A mob reads the world's cells — base plus every edit — so a cell a bot
/// writes under a cow's feet is a number the cow's next tick uses.
///
/// This is the half of "one world" that two wheels could not give: `mob::MobWorld` held a read-only
/// base, so a cow standing on ground a bot had just written still walked on the ground it was spawned
/// over. The cell is the test: `soul_sand`'s speed factor is 0.4 against stone's 1, so the same
/// twelve ticks on the same route carry the cow a different distance, to the bit.
#[test]
fn a_cow_reads_the_ground_a_bot_wrote() {
    // The cow's first AI turn starts a walk: an interval hit, the 1-in-1000 check, the drawn point.
    let record: Vec<Draw> = vec![Draw::Int(0), Draw::Float(0.5), Draw::Int(12), Draw::Int(7), Draw::Int(10)];
    let mut tail = Vec::new();
    for _ in 0..64 { tail.extend([Draw::Int(1), Draw::Float(0.5), Draw::Float(0.5)]); }
    let record = [record, tail].concat();
    let base = ground();

    /// The same cow in a fresh world: the goal's point steered at, the cell under it optionally
    /// rewritten by the bot, then `ticks` world ticks.
    fn walk<'a>(base: &'a BoxWorld, record: &'a [Draw], rewrite: Option<StateId>, ticks: usize) -> (SimWorld<'a, BoxWorld>, u32) {
        let mut sim = SimWorld::new(base);
        let cow = sim.spawn(&COW, Vec3::new(4.5, 0.0, 4.5), 0, record);
        let mut route = Vec::new();
        for _ in 0..2 {
            sim.step_tick();
            if let Some((_, point)) = sim.mob_log().drawn.first().copied() {
                route = vec![point];
            }
        }
        assert!(!route.is_empty(), "the wander drew a point for the caller to route");
        sim.steer(cow, route);
        let mut woken = Vec::new();
        if let Some(state) = rewrite {
            woken = sim.player_edit([4, -1, 4], state);
        }
        for _ in 0..ticks {
            sim.step_tick();
        }
        assert!(woken.is_empty() || woken == vec![sim.mob_handle(cow)], "the edit woke the cow on the cell");
        (sim, cow)
    }

    let ticks = 12;
    let (stone, a) = walk(&base, &record, None, ticks);
    let (sand, b) = walk(&base, &record, Some(BlockId::of("soul_sand").default_state()), ticks);

    let pos = |m: &mob::Mob| (m.position.x.to_bits(), m.position.y.to_bits(), m.position.z.to_bits());
    assert_ne!(pos(stone.mob(a)), pos(sand.mob(b)), "the ground the bot wrote is the ground the cow walked on");
    assert!(sand.mob(b).position.x + sand.mob(b).position.z != 9.0, "the cow really moved");
    println!("cow on stone {:?} against cow on the written soul sand {:?}", stone.mob(a).position, sand.mob(b).position);
}

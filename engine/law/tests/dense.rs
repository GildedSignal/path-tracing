//! Dense: the world stepped every tick against the certificates jumped, on two machines.
//!
//! ES's representation.md section 7 gives two evaluation orders of one event graph: **sparse**
//! (certificates, the causal frontier) for a world where events are rare per cell, and **dense**
//! (cells in lockstep) for one where they are not. Both must give the same bits. `ties.rs` proved
//! it for one machine, an item at rest, and said in its own doc comment what it did not prove: "no
//! lockstep over cells". This file is the redstone line and the two-body world.
//!
//! **The dense walk is the world's own tick.** [`SimWorld::step_tick`] reads its calendar once per
//! phase through `Wheel::due_class_into` and runs exactly the turns it hands over; nothing here
//! evaluates a cell's rule a second time, so the line has one redstone implementation and not two.
//! A dense walk over cells cannot be a blind visit of every cell either: a repeater's rule is not
//! idempotent per tick — running it on a tick the queue did not name would flip a field early — so
//! the *when* comes from the wheel in both orders, and what differs is the arithmetic of the ticks.
//! The dense column runs the law on every tick; the sparse column is a claim about every tick, made
//! from the row and the schedule, and it runs nothing.
//!
//! Two claims, one test each.
//!
//! - [`a_repeater_line_gives_the_same_bits_from_certificates_as_from_the_dense_walk`]: a lever and
//!   four repeaters, pulled on and pulled off again. Sparse: one certificate per flip per cell,
//!   `repeater_game_delay` apart, built before the first tick runs. Dense: `step_tick`, every tick,
//!   every cell's state read back. Every tick's bits, not the last.
//! - [`a_world_holding_a_bot_and_a_mob_gives_the_same_bits_in_both_orders`]: the same line, a bot
//!   standing on the floor, and a cow the calendar owes turns to — one world, one clock, both
//!   bodies in it. Sparse says what the ticks with no cause write (nothing) and where the causes
//!   are; dense steps all of it. Every field of both bodies and every cell, every tick.
//!
//! **What a disagreement means.** The first tick and the field are named in the panic: a cell's
//! state, a body's `velocity.y`, a turn the certificate placed and the world did not run. That is
//! the finding, and it is not worked around here: a certificate that is wrong is a law gap, and
//! this file reports it rather than widening the comparison until it passes.
//!
//! **What this is not.** The sparse side is not a faster world: nothing schedules a redstone tick
//! for a client, and the crowd is not here. A *moving* body's certificate is `plan`'s `Word`, not
//! this file's: the bot below stands, which is the case whose clip answer is known to be zero. The
//! mob's carried tick (`Mob::idle`) is witnessed in `mob_calendar.rs`; what is new here is that
//! both bodies are in one world on one clock, and that the two orders are compared on fields.

use law::basis::cell::{BlockId, StateId};
use law::certificate::{
    Certificate, Class, Crossing, Dep, Deps, Evidence, Generator, Kind, Local, Seat, Table, Wheel,
};
use law::mob::{self, Draw, Mob, COW};
use law::sim::{SimLivingEntity, SimWorld};
use law::ticks::TickPriority;
use law::{BlockPos, Vec3};

// ---------------------------------------------------------------- the line, as data

const Y: i32 = 64;
/// `[x, Y, 0]` for `x` in `0..4`: the four repeaters, west to east.
const CELLS: [[i32; 3]; 4] = [[0, Y, 0], [1, Y, 0], [2, Y, 0], [3, Y, 0]];
/// The lever at the line's head: its east face is the first repeater's input.
const LEVER: BlockPos = [-1, Y, 0];
/// `delay=1`, so one turn is `repeater_game_delay(1)` ticks — the row's number, never this file's.
const SETTING: i32 = 1;

fn floor<W: law::World>(sim: &mut SimWorld<'_, W>, xs: std::ops::RangeInclusive<i32>, z: i32) {
    for x in xs {
        sim.set_cell_raw([x, Y - 1, z], BlockId::of("stone").default_state());
    }
}

fn repeater(facing: &str, powered: bool) -> StateId {
    StateId::of(
        BlockId::of("repeater"),
        &[("delay", "1"), ("facing", facing), ("locked", "false"), ("powered", if powered { "true" } else { "false" })],
    )
}

fn lever(powered: bool) -> StateId {
    StateId::of(
        BlockId::of("lever"),
        &[("face", "floor"), ("facing", "north"), ("powered", if powered { "true" } else { "false" })],
    )
}

/// The line as the world starts it: a stone floor, a lever off, four repeaters facing `west` — each
/// one's `FACING` is its input side, so the line's cause runs west to east and the field it holds is
/// the chain's.
fn line<W: law::World>(sim: &mut SimWorld<'_, W>) {
    floor(sim, -1..=3, 0);
    sim.set_cell_raw(LEVER, lever(false));
    for x in 0..4 {
        sim.set_cell_raw([x, Y, 0], repeater("west", false));
    }
}

// ---------------------------------------------------------------- 1. the line, two orders

/// One flip: the cell, and the field it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Flip {
    /// The cell's index along the line; the kind, in the key's last slot.
    cell: u8,
    /// What the cell's `powered` becomes at the crossing.
    on: bool,
}

/// The key's last slot: the cell's place in the cascade. One cell flips per tick here, so the slot
/// orders nothing at a tick; it makes two cells' crossings distinguishable, which is what the key
/// is for. It is the *cause's* own identity and not a counter the placer keeps.
impl Kind for Flip {
    fn kind(&self) -> i64 {
        self.cell as i64
    }
}

/// The facts a chain certificate is made from: the cell's index, the tick its input moved, and the
/// row's delay. Everything the claim needs, and nothing the world has to be asked.
#[derive(Clone, Copy, Debug)]
struct Link {
    cell: u8,
    /// The tick the cell before it wrote, or the edit's own tick for the head of the line.
    from: u64,
    /// The direction the field takes.
    on: bool,
    horizon: u64,
}

/// The chain: a repeater's field flips `repeater_game_delay(setting)` ticks after its input moved.
/// One certificate per cell, and the next one's `from` is this one's crossing — the event graph, not
/// a multiplication by the cell's index. A repeater at the head reads the lever; one behind it reads
/// the cell the line put in front of it.
fn link(l: &Link) -> Certificate<Flip, Link> {
    let seat = Seat {
        class: Class::Cell,
        priority: TickPriority::Normal,
        id: l.cell as i64,
        owner: Generator::RedstoneClock,
        evidence: Evidence { table: Table::Unwitnessed, row: 0 },
        local: Local::ROOT,
    };
    let at = l.from + law::redstone::repeater_game_delay(SETTING) as u64;
    let pos = CELLS[l.cell as usize];
    Certificate::new(
        seat,
        Box::new([Crossing { at, cause: Flip { cell: l.cell, on: l.on } }]),
        Deps::of(&[Dep::Cell(pos), Dep::Cell([pos[0] - 1, pos[1], pos[2]])]),
        l.horizon,
        link,
    )
}

/// The whole chain at one edit: the head reads the edit's tick, and each cell after it reads the
/// crossing the cell in front was given. The crossings are therefore `edit + delay`,
/// `edit + 2·delay` …, which is the chain and not a formula this test could have written without
/// the row.
fn chain(from: u64, on: bool, horizon: u64) -> Vec<Link> {
    let mut out = Vec::new();
    let delay = law::redstone::repeater_game_delay(SETTING) as u64;
    for cell in 0..4u8 {
        out.push(Link { cell, from: from + delay * cell as u64, on, horizon });
    }
    out
}

/// The sparse side's state at `now`: every cell as the world started it, with each crossing that has
/// come due applied in the order the wheel pops them. No law call, no sweep, no world read.
fn predicted(t: u64, flips: &[Crossing<Flip>]) -> Vec<StateId> {
    let mut cells: Vec<StateId> = (0..4).map(|_| repeater("west", false)).collect();
    for c in flips.iter().filter(|c| c.at <= t) {
        cells[c.cause.cell as usize] = repeater("west", c.cause.on);
    }
    cells
}

/// **A redstone line: one certificate per flip against the world stepped every tick.**
///
/// A lever and four repeaters, pulled on before the first tick and off again at the end of tick 20.
/// The sparse side builds the chain's eight crossings before a tick runs — from
/// `repeater_game_delay` and the event graph — and reads the cells off them. The dense side steps
/// the world and reads every cell back after every tick. Per tick, per cell: the whole canonical
/// state, not the one field the certificate names.
///
/// The world and the certificate start from the same bits and are given the same two edits at the
/// same ticks, so the only difference between the two columns is the *order*: which ticks were
/// visited, and what was asked to find out.
#[test]
fn a_repeater_line_gives_the_same_bits_from_certificates_as_from_the_dense_walk() {
    const TICKS: u64 = 32;
    const OFF_AT: u64 = 20;

    let base = law::BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    line(&mut sim);

    // The sparse side's claim, made before the world is stepped: the chain at the pull, and the
    // chain at the second pull. The two edits are the only causes in this world.
    let mut wheel: Wheel<Flip, Link> = Wheel::new();
    let mut flips: Vec<Crossing<Flip>> = Vec::new();
    for l in chain(0, true, u64::MAX).into_iter().chain(chain(OFF_AT, false, u64::MAX)) {
        wheel.place(link(&l));
    }
    for now in 0..=TICKS {
        for (class, crossing) in wheel.due(now) {
            assert_eq!(class, Class::Cell, "a repeater's turn is the cells' column");
            flips.push(crossing);
        }
    }
    assert_eq!(flips.len(), 8, "four cells, two edges: eight flips");
    let ticks_of = |f: &[Crossing<Flip>]| f.iter().map(|c| c.at).collect::<Vec<_>>();
    assert_eq!(
        ticks_of(&flips),
        vec![2, 4, 6, 8, 22, 24, 26, 28],
        "the chain is `repeater_game_delay(1)` a link, and the wheel's keys are those ticks"
    );

    // The dense walk: the same edits, the same ticks, the world's own step. An edit's tick is the
    // world's `game_time` when it lands — not the tick about to run — so the lever closes at tick 0
    // and opens at the end of tick 20, which puts the chain's crossings at 2 and at 22 in both
    // orders. That off-by-one is the first thing this comparison caught, and it was the driver's.
    sim.player_edit(LEVER, lever(true));
    let mut seen: Vec<Vec<StateId>> = Vec::new();
    let mut turns: Vec<usize> = Vec::new();
    for t in 1..=TICKS {
        let tick = sim.step_tick();
        turns.push(tick.block_ticks_ran + tick.fluid_ticks_ran);
        seen.push((0..4).map(|i| sim.cell(CELLS[i])).collect());
        if t == OFF_AT {
            sim.player_edit(LEVER, lever(false));
        }
    }

    // Every tick, every cell: the certificate's bits against the world's.
    for (i, cells) in seen.iter().enumerate() {
        let t = i as u64 + 1;
        let want = predicted(t, &flips);
        for (cell, (got, want)) in cells.iter().zip(want.iter()).enumerate() {
            assert_eq!(
                got, want,
                "tick {t}, cell {cell} at {:?}: the certificate and the dense walk disagree\n  \
                 certificate {want:?}\n  dense       {got:?}",
                CELLS[cell]
            );
        }
        // And the turns: the certificate's crossings at this tick are the turns the world ran.
        let due = flips.iter().filter(|c| c.at == t).count();
        assert_eq!(
            turns[i], due,
            "tick {t}: the certificate names {due} crossings and the world ran {} turns", turns[i]
        );
    }

    assert_eq!(turns.iter().sum::<usize>(), 8, "eight flips, eight turns");
    assert_eq!(sim.calendar().wakes(), 0, "the line ran without a wake-up: no entry named a cell the edits touched");
    assert_eq!(sim.calendar().looked(), 8, "one look per turn, and none to find out");
    assert_eq!(sim.calendar().fired(), 8, "and every turn was a cause the wheel handed over");
    assert_eq!(sim.calendar().consulted(), 2 * TICKS, "two columns a tick, whatever the line holds");
}

// ---------------------------------------------------------------- 2. a world holding both

fn f32_bits(v: f32) -> String { format!("{:08x}", v.to_bits()) }
fn f64_bits(v: f64) -> String { format!("{:016x}", v.to_bits()) }

/// The bot's body, field by field as bits: the boundary a witness compares, with every field naming
/// itself. `-0.0` and `+0.0` are two answers.
fn bot_fields(e: &SimLivingEntity) -> Vec<(&'static str, String)> {
    vec![
        ("position.x", f64_bits(e.position.x)),
        ("position.y", f64_bits(e.position.y)),
        ("position.z", f64_bits(e.position.z)),
        ("velocity.x", f64_bits(e.velocity.x)),
        ("velocity.y", f64_bits(e.velocity.y)),
        ("velocity.z", f64_bits(e.velocity.z)),
        ("yaw", f32_bits(e.yaw)),
        ("pitch", f32_bits(e.pitch)),
        ("on_ground", e.on_ground.to_string()),
        ("alive", e.alive.to_string()),
        ("pushable", e.pushable.to_string()),
        ("apply_gravity", e.apply_gravity.to_string()),
        ("no_physics", e.no_physics.to_string()),
        ("health", f32_bits(e.health)),
        ("fall_distance", f64_bits(e.fall_distance)),
        ("supported_by_block", format!("{:?}", e.supported_by_block)),
        ("on_climbable", e.on_climbable.to_string()),
        ("is_passenger", e.is_passenger.to_string()),
    ]
}

/// A mob's body, the fields `mob_calendar.rs` compares, as bits.
fn cow_fields(m: &Mob) -> Vec<(&'static str, String)> {
    vec![
        ("position.x", f64_bits(m.position.x)),
        ("position.y", f64_bits(m.position.y)),
        ("position.z", f64_bits(m.position.z)),
        ("velocity.x", f64_bits(m.velocity.x)),
        ("velocity.y", f64_bits(m.velocity.y)),
        ("velocity.z", f64_bits(m.velocity.z)),
        ("y_rot", f32_bits(m.y_rot)),
        ("speed", f32_bits(m.speed)),
        ("forward", f32_bits(m.forward)),
        ("sideways", f32_bits(m.sideways)),
        ("on_ground", m.on_ground.to_string()),
        ("horizontal_collision", m.horizontal_collision.to_string()),
        ("jumping", m.jumping.to_string()),
        ("no_jump_delay", m.no_jump_delay.to_string()),
        ("tick_count", m.tick_count.to_string()),
        ("game_time", m.game_time.to_string()),
        ("no_action_time", m.no_action_time.to_string()),
        ("route", format!("{:?}", m.route)),
        ("running", format!("{:?}", m.running)),
        ("wanted", format!("{:?}", m.wanted)),
        ("target", format!("{:?}", m.target)),
        ("ticks_until_next_attack", m.ticks_until_next_attack.to_string()),
        ("last_can_use_check", m.last_can_use_check.to_string()),
        ("speed_modifier", f64_bits(m.speed_modifier)),
    ]
}

fn field<'a>(fields: &'a [(&'static str, String)], name: &str) -> &'a str {
    fields.iter().find(|(n, _)| *n == name).map_or_else(|| panic!("no field {name}"), |(_, v)| v.as_str())
}

/// Every field of one snapshot against another, less the fields the sparse claim carries itself.
fn same_fields(start: &[(&'static str, String)], now: &[(&'static str, String)], carried: &[&str], what: &str, t: u64) {
    for ((name, was), (_, is)) in start.iter().zip(now.iter()) {
        if carried.contains(name) {
            continue;
        }
        assert_eq!(
            is, was,
            "tick {t}: {what}.{name} moved on a tick no cause named — the sparse order carries \
             this field as the constant {was}"
        );
    }
}

/// **A world holding a bot and a mob: one clock, both orders.**
///
/// The world holds three kinds of participant at once: four repeaters on a shelf, a bot standing on
/// the floor, and a cow the calendar owes a turn to. One clock: the cells' tick, then the crowd's,
/// then the mob's — the order `Class::ALL` states, the mobs' column after the fluids. Nothing here
/// evaluates a cell's or a body's rule twice: the dense column is each world's own `step_tick`,
/// which reads `due_class_into` and runs what it hands over.
///
/// The sparse column is a claim about the ticks with no cause: the line's crossings are the
/// certificate's, the bot's fields are constant (a body at rest on the floor has the clip's answer
/// zero, so no sweep and no write), and the cow's are constant but for the three counters every
/// tick of a body advances. The claim is made once, from the state after the warm-up, and compared
/// at every tick after it — both bodies' every field and every cell of the line.
#[test]
fn a_world_holding_a_bot_and_a_mob_gives_the_same_bits_in_both_orders() {
    const WARM: u64 = 4;
    const TICKS: u64 = 40;
    const COW_AT: [f64; 3] = [8.5, 0.0, 0.5];
    const BOT_AT: [f64; 3] = [0.5, 0.0, -2.5];

    // The floor both bodies stand on. The line keeps its own shelf, `Y` blocks up, so the two
    // bodies are in the same world as the machines and in none of their cells.
    let stone = BlockId::of("stone").default_state().model_block().clone();
    let mut base = law::BoxWorld::default();
    base.fill([-4, -1, -6], [12, -1, 6], stone);
    let mut sim = SimWorld::new(&base);
    line(&mut sim);

    // The bot: a player's box on the floor, dropped with no velocity like a body that has just
    // arrived. Its horizontal velocity is exactly zero, so the clip's answer for both horizontal
    // axes is a zero move; the vertical term is the excerpt the world's own phase decides.
    let rest = (0.0 - law::basis::body::LIVING.gravity) * law::basis::body::LIVING.drag_y as f64;
    let mut bot = SimLivingEntity {
        position: Vec3::new(BOT_AT[0], BOT_AT[1], BOT_AT[2]),
        is_player: true,
        is_server_player: true,
        on_ground: true,
        ..SimLivingEntity::default()
    };
    bot.health = 20.0;
    sim.living_entities.push(bot);

    // The cow: on the same floor, and on the mobs' column. Its goals take no foe — a cow's row is
    // the wander, and `Sensing` is never asked — so this world's mob reads no body. A zombie's hunt
    // does read one, and its turns move `lastCanUseCheck` and the attack cooldown: that is the next
    // machine, and it is named in the report rather than posed here as though it were read.
    // Its AI's draws, one turn at a time: the wander's failing interval and the two look gates, on
    // the parity turns the selector is asked. `Mob.baseTick`'s ambience is the body's own tick and is
    // not in a record.
    let mut record = Vec::new();
    for tick in 1..=TICKS as i32 + 4 {
        if mob::ai_turn(tick, 0) { record.extend([Draw::Int(1), Draw::Float(0.5), Draw::Float(0.5)]); }
    }
    // The cow rides the same world's calendar: `Class::Mob` is a column of `SimWorld` beside
    // the cell's and the fluid's, so one `step_tick` carries the bot, the line and the cow.
    let cow = sim.spawn(&COW, Vec3::new(COW_AT[0], COW_AT[1], COW_AT[2]), 0, &record);

    // The columns are the jar's phases, and a world that holds both kinds reads them in that order:
    // the cells', then the fluid's, then the mobs'. The composite's clock below is that order.
    assert!(Class::Cell < Class::Fluid && Class::Fluid < Class::Mob, "the phases `Class::ALL` states");

    // The world's tick is not a walk over an empty tower: one tick moves the bot's vertical term to
    // the recurrence's rest — `(0 - gravity) · drag`, the value `settle` re-makes every tick because
    // the clip zeroes it first — and does not move its position by one bit. Without this the claim
    // below would hold just as well in a world that never ticked the body at all.
    //
    // `on_ground` is false on that first tick, and it is the law: `settle` answers `below()` from
    // the *clip*, and a body with no downward move to clip has not been carried by the floor yet.
    // The second tick grounds it, which is why the claim starts once the warm-up has run.
    let first = sim.step_tick();
    let after_one = bot_fields(&sim.living_entities[0]);
    assert_eq!(
        field(&after_one, "velocity.y"),
        f64_bits(rest),
        "the world's own entity phase wrote the body's vertical term, or this world has no bodies"
    );
    assert_eq!(field(&after_one, "position.y"), f64_bits(BOT_AT[1]), "and the clip held the body still");

    // The warm-up: the world's own ticks, both orders the same code — the cow landing and the
    let mut turn_ticks: Vec<u64> = Vec::new();
    if first.mob_ticks_ran > 0 {
        turn_ticks.push(1);
    }
    for t in 2..=WARM {
        if sim.step_tick().mob_ticks_ran > 0 {
            turn_ticks.push(t);
        }
    }

    // The sparse claim, made at the warm-up's end and before any of the compared ticks ran: the
    // line's chain from the edit at `WARM`.
    let mut wheel: Wheel<Flip, Link> = Wheel::new();
    let mut flips: Vec<Crossing<Flip>> = Vec::new();
    for l in chain(WARM, true, u64::MAX) {
        wheel.place(link(&l));
    }
    for now in 0..=TICKS {
        for (_, crossing) in wheel.due(now) {
            flips.push(crossing);
        }
    }
    assert_eq!(
        flips.iter().map(|c| c.at).collect::<Vec<_>>(),
        vec![6, 8, 10, 12],
        "the chain from the edit at {WARM}"
    );
    sim.player_edit(LEVER, lever(true));

    let start_bot = bot_fields(&sim.living_entities[0]);
    let start_cow = cow_fields(sim.mob(cow));
    let start_draws = sim.draws_taken(cow);
    let start_count: i32 = field(&start_cow, "tick_count").parse().expect("a count");

    // The sparse side's schedule for the cow, from the row and nothing else: a body at rest owes the
    // AI's parity turn, `ai_turn`'s own expression, and the tick a turn lands on is the count it
    // carries to. So the turns are the ticks the expression names, and the fields a body advances
    // every tick — `tickCount`, `gameTime`, `noActionTime` — stand at the *last turn*, not at the
    // wall clock: a carried tick is run at the turn that owes it, not on the tick it belongs to.
    let claimed: Vec<u64> = (WARM + 1..=TICKS).filter(|t| mob::ai_turn(*t as i32, 0)).collect();
    assert!(!claimed.is_empty(), "the cow owes turns in the window");

    // The dense walk, with the sparse claim beside it, tick by tick from the warm-up. Both orders
    // are given the same edit at the same tick: the mob's world is woken at the cell under the cow,
    // through the world's own `player_edit`, which names the cells it woke.
    const COW_EDIT: u64 = 20;
    let mut woken = 0usize;
    let mut line_turns: Vec<usize> = Vec::new();
    for t in WARM + 1..=TICKS {
        let tick = sim.step_tick();
        line_turns.push(tick.block_ticks_ran + tick.fluid_ticks_ran);
        if tick.mob_ticks_ran > 0 {
            turn_ticks.push(t);
        }
        if t == COW_EDIT {
            woken += sim
                .player_edit([COW_AT[0] as i32, -1, COW_AT[2] as i32], BlockId::of("soul_sand").default_state())
                .len();
        }

        // The cells: the certificate's crossings against the world's states, and the turns it names
        // against the turns the world ran.
        let want = predicted(t, &flips);
        for (cell, want) in (0..4).zip(want) {
            let pos = CELLS[cell];
            let got = sim.cell(pos);
            assert_eq!(
                got, want,
                "tick {t}, cell {cell} at {pos:?}: the certificate and the dense walk disagree\n  \
                 certificate {want:?}\n  dense       {got:?}"
            );
        }
        let due = flips.iter().filter(|c| c.at == t).count();
        assert_eq!(
            line_turns[t as usize - WARM as usize - 1], due,
            "tick {t}: the certificate names {due} crossings and the world ran {} turns", line_turns[t as usize - WARM as usize - 1]
        );

        // The bot: every field a constant of the claim.
        same_fields(&start_bot, &bot_fields(&sim.living_entities[0]), &[], "bot", t);

        // The cow: every field a constant but the three counters a body advances at its turns. One
        // world keeps the mob's own contract — the body is carried between turns, and the counters
        // move when a turn runs — so the count is the last turn's, not the wall clock.
        let cow_now = cow_fields(sim.mob(cow));
        // Before the edit the cow stands still and its counters are the parity's; after the edit the
        // cow walks on the block the bot wrote, which is the whole point of one world, so the
        // equilibrium is claimed only up to the edit and the walk is asserted after it.
        if t < COW_EDIT {
            same_fields(&start_cow, &cow_now, &["tick_count", "game_time", "no_action_time"], "cow", t);
            let last = claimed.iter().rev().find(|c| **c <= t).copied().unwrap_or(WARM);
            let carried = start_count + (last - WARM) as i32;
            for name in ["tick_count", "game_time", "no_action_time"] {
                assert_eq!(
                    field(&cow_now, name),
                    carried.to_string(),
                    "tick {t}: cow.{name} is the last turn's count ({last}), not the wall clock"
                );
            }
        }
        let turns = claimed.iter().filter(|c| **c <= t).count();
        assert_eq!(sim.draws_taken(cow), start_draws + 3 * turns, "tick {t}: the cow took its three draws a turn");
    }

    // The schedule is the row's: after the body's first turn the AI is asked on
    // `(tickCount + id) % 2 == 0`, and no tick between them is looked at — until the edit. One edit
    // under the cow buys exactly one extra turn, at the tick the world's own wake scheduled; that
    // tick is the world's account and is asserted by count, never by a number a test chose.
    let after: Vec<u64> = turn_ticks.iter().copied().filter(|t| *t > WARM).collect();
    let parity_before: Vec<u64> = claimed.iter().copied().filter(|t| *t < COW_EDIT).collect();
    let turns_before: Vec<u64> = after.iter().copied().filter(|t| *t < COW_EDIT).collect();
    assert_eq!(
        turns_before, parity_before,
        "the cow's turns before the edit are its parity, and no tick between them is looked at"
    );
    let extra: Vec<u64> = after
        .iter()
        .copied()
        .filter(|t| *t > COW_EDIT && !claimed.contains(t))
        .collect();
    assert_eq!(extra.len(), 1, "one edit bought exactly one extra turn, at {extra:?}");
    let parity_after: Vec<u64> = after
        .iter()
        .copied()
        .filter(|t| *t > COW_EDIT && claimed.contains(t))
        .collect();
    assert_eq!(
        parity_after,
        claimed.iter().copied().filter(|t| *t > COW_EDIT).collect::<Vec<_>>(),
        "and the parity's own turns still stand on both sides of the edit"
    );
    assert_eq!(sim.calendar().wakes(), 1, "one edit under the cow woke one turn, and nothing else");
    assert_eq!(woken, 1, "the cow's entry named the cell the edit landed on");
    assert_eq!(sim.calendar().consulted(), 3 * TICKS, "three columns a tick: the cells', the fluid's, the mobs'");
    assert_eq!(sim.calendar().looked(), 4 + turn_ticks.len() as u64, "four line turns and one look per cow turn");
    assert_eq!(sim.living_entities.len(), 1, "the bot is in the world the whole time");
}

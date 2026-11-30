//! The world's own tick, driven by its own calendar.
//!
//! Every claim here is made by running [`SimWorld::step_tick`] and reading what the world says it
//! did. Nothing in this file loops over entries, asks an entry a question, or keeps a schedule of
//! its own — that is the point. A previous version of this idea lived in tests: `for now in 0..N {
//! wheel.due(now) }` proves a wheel rests, but it proves it about a wheel *the test* drives. Here
//! the world holds the calendar, the world reads it once per phase per tick, and the numbers are the
//! world's.
//!
//! The catch this file exists to answer: [`Wheel::wakes`] counts **edit-driven re-derivations**, so
//! a world that walked every entry every tick and tested each one itself would report zero wakes and
//! look undisturbed. The assertion that is worth something is therefore a pair:
//!
//! - `consulted` is the columns read — one per phase per tick, a fact about the world's shape;
//! - `looked` is the entries the wheel had to materialise, and it must equal the turns the world
//!   actually ran. A scan shows up as `entries × ticks`; the wheel shows up as exactly the causes.
//!
//! The machines: a falling block (a cell that owes one turn, two ticks out), a water source's flow
//! (a cell that owes a turn every few ticks for as long as it keeps moving), and a machine that is
//! owed far in the future (a turn that must be looked at never, until its tick).

use law::basis::cell::{BlockId, StateId};
use law::neighbor::update_flags;
use law::sim::{CellCause, Machine, SimWorld};
use law::BlockPos;

/// A sand cell, dropped: the law's own `on_place` schedules its first turn, so the machine is
/// placed by the rule and not by the test.
fn drop_sand<W: law::World>(sim: &mut SimWorld<'_, W>, pos: BlockPos) {
    sim.set_cell_with_flags(pos, BlockId::of("sand").default_state(), update_flags::ALL);
}

/// A world with machines in it, driven by its own tick: **zero** wake-ups, and every look was a turn
/// the world ran.
#[test]
fn an_undisturbed_world_wakes_nothing_and_looks_at_nothing_but_what_came_due() {
    let base = law::BoxWorld::default();
    let mut sim = SimWorld::new(&base);

    // A floor, so the sand has somewhere to land: the base's stone is the law's default cell.
    for x in -1..=1 {
        for z in -1..=1 {
            sim.set_cell_raw([x, 63, z], BlockId::of("stone").default_state());
        }
    }
    // Six falling machines and one water source: places where the world owes itself a turn.
    for x in -1..=1 {
        for z in -1..=1 {
            drop_sand(&mut sim, [x, 66 + (x + 1) as i32, z]);
        }
    }
    sim.set_cell_with_flags([8, 64, 8], BlockId::of("water").default_state(), update_flags::ALL);
    sim.set_cell_raw([8, 63, 8], BlockId::of("stone").default_state());

    let machines = sim.calendar().len() as u64;
    assert!(machines >= 6, "the world owes turns before it is driven: {machines}");

    let ticks = 64u64;
    let mut ran = 0u64;
    for _ in 0..ticks {
        let tick = sim.step_tick();
        ran += (tick.block_ticks_ran + tick.fluid_ticks_ran) as u64;
    }

    // The claim: the world looked at an entry exactly when that entry had something to say.
    assert!(ran > 0, "the world really ran turns, or this is a test of an empty world");
    assert_eq!(sim.calendar().looked(), ran, "one look per turn, and none to find out");
    assert_eq!(sim.calendar().fired(), ran, "and every turn was a cause the wheel handed over");
    assert_eq!(sim.calendar().wakes(), 0, "nothing in this world was edited");
    assert_eq!(
        sim.calendar().consulted(),
        2 * ticks,
        "two columns a tick — the cells' turns and the fluid's — and no question per entry"
    );

    // What a driver that was in fact scanning would have cost: one look per entry per tick, with
    // the entries the window itself created. The wheel's account of the same window is the number
    // above, so the zero wake-ups are a statement about the shape of the work and not about the
    // absence of an edit.
    let entries = sim.calendar().len() as u64;
    let scan = entries * ticks;
    println!(
        "world calendar: {machines} machines to start, {entries} entries after {ticks} ticks, \
         {ran} turns, {} looks; a scan would be {scan}",
        sim.calendar().looked()
    );
    assert!(ran < scan, "a world that scanned would look at {scan} entries to run {ran} turns");
}

/// One edit at a cell a machine names wakes exactly that machine's entry, through the world; an edit
/// at a cell nobody names wakes nothing. The wake is per handle and exact — the index narrows to the
/// section, the entry's own dependency answers.
#[test]
fn one_edit_at_a_named_cell_wakes_exactly_its_entry_and_a_stranger_wakes_none() {
    let base = law::BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    let cell: BlockPos = [4, 70, 4];
    drop_sand(&mut sim, cell);
    drop_sand(&mut sim, [4, 70, 6]);
    let named = sim
        .machine_handle(cell, Machine::Block(law::sim::BlockTickKind::FallingBlock))
        .expect("the cell owes a falling turn");
    assert_eq!(sim.calendar().wakes(), 0, "the law's own write is not an edit");

    // A stranger: a cell with no machine, in the same `16^3` section, so the index has to reject it
    // rather than never have heard of it.
    let stranger = [6, 70, 6];
    assert_eq!(sim.machine_handle(stranger, Machine::Block(law::sim::BlockTickKind::FallingBlock)), None);
    assert!(sim.player_edit(stranger, BlockId::of("stone").default_state()).is_empty());
    assert_eq!(sim.calendar().wakes(), 0, "a stranger's edit wakes none");

    // The named cell.
    let woken = sim.player_edit(cell, BlockId::of("stone").default_state());
    assert_eq!(woken, vec![named], "exactly the entry that named the cell");
    assert_eq!(sim.calendar().wakes(), 1);
    let entry = sim.calendar().entry(named).expect("a placed entry");
    assert!(
        entry.deps().cells().any(|d| d == law::certificate::Dep::Cell(cell)),
        "the woken entry is the one naming the cell"
    );
    // The other machine, two cells away, is untouched.
    let other = sim
        .machine_handle([4, 70, 6], Machine::Block(law::sim::BlockTickKind::FallingBlock))
        .expect("its own turn");
    assert_ne!(other, named);
    assert!(!woken.contains(&other));

    // The re-derivation an edit buys is the same claim: the jar's queue is not touched by
    // `setBlock`, so the turn still runs, and the world says so rather than guessing.
    let after = sim.calendar().entry(named).expect("a placed entry");
    assert_eq!(after.first_tick(), entry.first_tick(), "the turn still runs at the same tick");
}

/// A machine that re-schedules itself keeps **one** slot: the handle is the slot, and a re-schedule
/// re-derives the entry under it. This is what keeps a machine that turns every few ticks from
/// costing an entry per turn — the difference between a calendar and a queue.
#[test]
fn a_machine_that_re_schedules_keeps_one_entry() {
    let base = law::BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    // A water source on a stone floor: its flow re-schedules itself while it keeps moving.
    sim.set_cell_raw([0, 63, 0], BlockId::of("stone").default_state());
    sim.set_cell_with_flags([0, 64, 0], BlockId::of("water").default_state(), update_flags::ALL);
    let kind = Machine::Fluid(law::sim::FluidTickKind::Water);

    let mut handles = Vec::new();
    let mut ran = 0u64;
    for _ in 0..48 {
        let tick = sim.step_tick();
        ran += (tick.block_ticks_ran + tick.fluid_ticks_ran) as u64;
        if let Some(h) = sim.machine_handle([0, 64, 0], kind) {
            handles.push(h);
        }
    }
    assert!(ran > 1, "the fluid really turned more than once: {ran}");
    assert!(!handles.is_empty(), "the source cell holds a machine");
    assert!(handles.iter().all(|h| *h == handles[0]), "one handle for the whole life of the machine");
    assert_eq!(sim.calendar().wakes(), 0, "and none of that was an edit");
}

/// The turn a cell owes is the jar's own order: the block column drains before the fluid column, and
/// within a column by `(tick, priority, sub-tick order)` — the key `ScheduledTick::key` is. Two
/// turns due on the same tick are ordered by the order they were scheduled in.
#[test]
fn the_columns_are_the_jars_phases_and_a_tie_is_the_scheduling_order() {
    let base = law::BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    let a: BlockPos = [0, 64, 0];
    let b: BlockPos = [2, 64, 0];
    assert!(sim.schedule_block_tick(a, law::sim::BlockTickKind::Button, 1));
    assert!(sim.schedule_block_tick(b, law::sim::BlockTickKind::Button, 1));
    assert!(sim.schedule_fluid_tick([4, 64, 0], law::sim::FluidTickKind::Water, 1));
    let ha = sim.machine_handle(a, Machine::Block(law::sim::BlockTickKind::Button)).expect("a");
    let hb = sim.machine_handle(b, Machine::Block(law::sim::BlockTickKind::Button)).expect("b");
    let key = |h: u32| sim.calendar().entry(h).expect("a placed entry").key();
    assert_eq!(key(ha)[0], 1, "due on the next tick");
    assert!(key(ha) < key(hb), "scheduled first, drained first");
    let columns = |class| sim.calendar().column(class).count();
    assert_eq!(columns(law::certificate::Class::Cell), 2, "the cells' column");
    assert_eq!(columns(law::certificate::Class::Fluid), 1, "the fluid's column");

    // First wins, as `LevelChunkTicks.schedule` does: a second request for a machine already owed
    // is refused, whatever its delay.
    assert!(!sim.schedule_block_tick(a, law::sim::BlockTickKind::Button, 40));
    assert_eq!(sim.calendar().entry(ha).expect("a placed entry").first_tick(), 1);

    let tick = sim.step_tick();
    assert_eq!(tick.block_ticks_ran, 2, "both cells' turns, then the fluid's");
    assert_eq!(tick.fluid_ticks_ran, 1);
    let _: StateId = sim.cell(a);
}

/// The cost is the world's phases, not its machines: a tick reads two columns and asks no entry
/// anything. The count is the world's own, taken after the ticks, and it does not move with the
/// number of machines in the world.
#[test]
fn the_world_asks_its_calendar_and_never_an_entry() {
    let base = law::BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    for i in 0..8 {
        drop_sand(&mut sim, [i, 70, 0]);
    }
    assert_eq!(sim.calendar().len(), 8, "eight cells, eight machines");
    for _ in 0..32 {
        sim.step_tick();
    }
    assert_eq!(sim.calendar().consulted(), 64, "two columns a tick, and nothing else was asked");
    assert_eq!(sim.calendar().wakes(), 0);
}

/// The `k = Δt` face: `run_to` walks the calendar, not the ticks. A world owing one turn 500 ticks
/// out costs **one** step and two column reads, and the alternative is 500 steps and 1000 reads.
#[test]
fn an_empty_world_skips_to_its_next_turn_instead_of_stepping_to_it() {
    let base = law::BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    // One machine, 500 ticks out: a sand cell that has been told to fall. `set_cell_raw` is the
    // fixture write, so the law does not schedule a nearer turn of its own.
    sim.set_cell_raw([9, 64, 0], BlockId::of("sand").default_state());
    assert!(sim.schedule_block_tick([9, 64, 0], law::sim::BlockTickKind::FallingBlock, 500));
    assert!(sim.quiescent(), "nothing in this world is observed per tick");

    let stepped = sim.run_to(500);
    assert_eq!(sim.game_time, 500, "the clock reached the tick asked for");
    assert_eq!(stepped, 1, "the ticks before the turn change nothing, so one tick was stepped");
    assert_eq!(sim.calendar().consulted(), 2, "two columns read, once");
    assert_eq!(sim.calendar().looked(), 1);
    assert_eq!(sim.calendar().fired(), 1, "and the turn at 500 really ran");
    assert_eq!(sim.calendar().wakes(), 0);
    assert!(!sim.quiescent(), "the turn put a body in the air, so the world now runs its ticks");

    // Stepping would have cost the span: 500 ticks, 1000 column reads. The calendar cost the event.
    println!("run_to(500): {stepped} step, {} look; stepping to 500 would be 500 steps", sim.calendar().looked());
}

//! The five scheduled devices get their scheduler, and a sensor its first change.
//!
//! Every claim is made by driving [`SimWorld::step_tick`] and reading the world's own calendar, so
//! nothing here loops over entries or keeps a schedule of its own. The pair that makes a claim out
//! of silence is the wheel's own:
//!
//! - `wakes()` — edit-driven re-derivations. Zero while nothing is edited.
//! - `looked()` — entries the wheel had to materialise, which must equal the turns the world ran.
//!   A world that tested every entry every tick would report `entries × ticks` here.
//!
//! Three devices are wired end to end: a **repeater line** (the delayed tick, the hold, the cell in
//! front re-reading itself), a **repeating torch** (one predicate against an inverted input, the
//! burn-out window, the restart) and a **sensor on a wall** (one change armed by the press and
//! never re-read). Each one's numbers are the rows' — `redstone`'s delays and `sensors`' press — and
//! no test here states a tick of its own.

use law::basis::cell::{BlockId, StateId};
use law::certificate::Class;
use law::neighbor::update_flags;
use law::sim::{BlockTickKind, Machine, SimWorld};
use law::BlockPos;

const Y: i32 = 64;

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

fn lit(cell: StateId, property: &str) -> bool {
    cell.get(property) == Some("true")
}

/// A line of repeaters pushing `WEST -> EAST`: each one's `FACING` is its **input** side, so all
/// four read the cell before them and write the cell after. The lever is the first one's input.
fn repeater_line<W: law::World>(sim: &mut SimWorld<'_, W>, lever_pos: BlockPos) {
    floor(sim, -1..=3, 0);
    sim.set_cell_raw(lever_pos, lever(false));
    for x in 0..4 {
        sim.set_cell_raw([x, Y, 0], repeater("west", false));
    }
}

/// A line at rest owes nothing at all; one edit at its head, and every repeater turns on its own
/// tick — two ticks apart, because that is `repeater_game_delay(1)`, the row's number and not this
/// file's. The wheel is read for all of it: zero wakes, and `looked` equal to the turns run.
#[test]
fn a_repeater_line_wakes_nothing_and_fires_on_its_own_ticks_after_one_edit() {
    let base = law::BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    let lever_pos: BlockPos = [-1, Y, 0];
    repeater_line(&mut sim, lever_pos);

    // At rest: no entry, so nothing to look at and nothing to wake.
    assert_eq!(sim.calendar().len(), 0, "a line at rest owes no turn");
    for _ in 0..8 {
        sim.step_tick();
    }
    assert_eq!(sim.calendar().looked(), 0, "nothing was due, so nothing was materialised");
    assert_eq!(sim.calendar().wakes(), 0, "and no edit reached the wheel");
    assert_eq!(sim.calendar().consulted(), 2 * 8, "two columns a tick, and no question per entry");

    // One edit: the lever closes. The entries the line places are placed *after* the edit's wake,
    // so the wake list is empty — the line is started by the edit, not re-derived by it.
    assert!(sim.player_edit(lever_pos, lever(true)).is_empty(), "no entry named the lever");
    assert_eq!(sim.calendar().wakes(), 0, "one edit, and the wheel was not woken by it");

    let mut ran = 0u64;
    let mut seen: Vec<Vec<bool>> = Vec::new();
    for _ in 0..12 {
        let tick = sim.step_tick();
        ran += (tick.block_ticks_ran + tick.fluid_ticks_ran) as u64;
        seen.push((0..4).map(|x| lit(sim.cell([x, Y, 0]), "powered")).collect());
    }

    // The line: one repeater per two ticks, in order, and nothing before its delay. `seen[i]` is
    // the field after tick `i + 1`, so the crossings land on samples 1, 3, 5, 7 — 2, 4, 6, 8 ticks.
    assert_eq!(seen[0], vec![false; 4], "one tick: nothing has fired yet");
    assert_eq!(seen[1], vec![true, false, false, false], "two ticks: the first repeater, and only it");
    assert_eq!(seen[2], vec![true, false, false, false], "three ticks: the second still owes one");
    assert_eq!(seen[3], vec![true, true, false, false], "four ticks: the second");
    assert_eq!(seen[5], vec![true, true, true, false], "six ticks: the third");
    assert_eq!(seen[7], vec![true; 4], "eight ticks: the fourth, and the line holds its charge");
    assert_eq!(seen[11], vec![true; 4], "and it stays: a line's field is a fact, not a pulse");

    // The account: every fire was a turn, and the wheel did no other work.
    assert_eq!(ran, 4, "four crossings, four turns");
    assert_eq!(sim.calendar().looked(), ran, "one look per turn, and none to find out");
    assert_eq!(sim.calendar().fired(), ran, "and every turn was a cause the wheel handed over");
    assert_eq!(sim.calendar().wakes(), 0, "the whole line ran without a wake");
    assert_eq!(sim.calendar().consulted(), 2 * 20, "twenty ticks, two columns each");
}

/// A torch's field is its `LIT` bit and its input is the **one cell it hangs from**
/// (`RedstoneTorchBlock.hasNeighborSignal @0-11` reads `pos.below(), DOWN`; the wall form reads the
/// block it hangs on), so the geometry that feeds a torch is the one a wire reaches through that
/// cell's strong power — a wire on top of the torch's support, as in `torch_clock`. Then the wire
/// reads the torch's field and gives it back through the support, and the torch owes a tick for
/// ever — until the jar's own window burns it out, and then its restart is a *scheduled* cause too.
/// Not one tick of this is a poll: the world is asked for two columns a tick and the wheel
/// materialises four crossings per oscillation.
#[test]
fn a_repeating_torch_wakes_nothing_and_fires_on_its_own_ticks_after_one_edit() {
    let base = law::BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    let support_pos: BlockPos = [8, Y, 0];
    let torch_pos: BlockPos = [9, Y, 0];
    let on_support: BlockPos = [8, Y + 1, 0];
    let beside_torch: BlockPos = [9, Y, 1];
    let beside_support: BlockPos = [8, Y, 1];
    floor(&mut sim, 8..=9, 0);
    floor(&mut sim, 8..=9, 1);
    // The geometry `torch_clock` plays, written raw: a wall torch on a stone, a wire on top of that
    // stone, a wire beside the torch. The torch owes nothing while its support carries no power.
    sim.set_cell_raw(support_pos, BlockId::of("stone").default_state());
    sim.set_cell_raw(on_support, BlockId::of("redstone_wire").default_state());
    sim.set_cell_raw(beside_torch, BlockId::of("redstone_wire").default_state());
    sim.set_cell_raw(
        torch_pos,
        StateId::of(
            BlockId::of("redstone_wall_torch"),
            &[("facing", "east"), ("lit", "true")],
        ),
    );
    for _ in 0..4 {
        sim.step_tick();
    }
    assert_eq!(sim.calendar().len(), 0, "a torch with no input owes no turn");
    assert_eq!(sim.calendar().looked(), 0);

    // One edit: the wire that closes the loop beside the support, and from here it is the law's.
    assert!(
        sim.player_edit(beside_support, BlockId::of("redstone_wire").default_state()).is_empty(),
        "the wire is placed after the wake, so it names nothing"
    );

    let mut flips = 0u64;
    let mut ran = 0u64;
    let mut dark_run = 0u64;
    let mut longest_dark = 0u64;
    let mut previous = lit(sim.cell(torch_pos), "lit");
    let ticks = 220u64;
    for _ in 0..ticks {
        let tick = sim.step_tick();
        ran += (tick.block_ticks_ran + tick.fluid_ticks_ran) as u64;
        let now = lit(sim.cell(torch_pos), "lit");
        if now != previous {
            flips += 1;
            previous = now;
        }
        if now {
            longest_dark = longest_dark.max(dark_run);
            dark_run = 0;
        } else {
            dark_run += 1;
            longest_dark = longest_dark.max(dark_run);
        }
    }

    // The oscillation: the torch turns off two ticks after the wire arrives, on two ticks after
    // that, and so on until `redstone::torch`'s window burns it out — and then it stands dark for
    // exactly `TORCH_RESTART`, because the restart is a scheduled crossing and not a poll.
    assert!(flips > 8, "the torch repeated more often than its window allows: {flips} flips");
    assert_eq!(
        longest_dark,
        law::redstone::TORCH_RESTART.0 as u64,
        "the burnt-out torch waits its restart, tick for tick"
    );
    assert_eq!(ran, flips, "every turn moved the field: not one was a re-read");
    assert_eq!(sim.calendar().looked(), ran, "one look per turn, and none to find out");
    assert_eq!(sim.calendar().fired(), ran, "every turn was a cause the wheel handed over");
    assert_eq!(sim.calendar().wakes(), 0, "the loop ran without a single wake");
    assert_eq!(sim.calendar().consulted(), 2 * (ticks + 4), "two columns a tick, nothing else");
}

/// A sensor's tick is armed by its **press** and never by a write: `BasePressurePlateBlock` and
/// `ButtonBlock` carry no `onPlace` (`BlockBehaviour.onPlace` is empty), and `checkPressed` is what
/// schedules `getPressedTime()`. A world that writes a button already pressed owes nothing — nature
/// says so in `scenarios/shrunk/w7-10-min`, whose plate stays `powered=true` for every tick — and
/// the press owes **one** entry at its row's press, then nothing. The press is
/// `sensors::BUTTON_WOOD`'s 30 — the row's number — and the fall at the end of it is one turn.
#[test]
fn a_sensor_is_armed_by_its_press_never_by_a_write() {
    let base = law::BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    let wall: BlockPos = [16, Y, 0];
    let button: BlockPos = [17, Y, 0];
    sim.set_cell_raw(wall, BlockId::of("stone").default_state());
    let idle = StateId::of(
        BlockId::of("oak_button"),
        &[("face", "wall"), ("facing", "west"), ("powered", "false")],
    );
    sim.set_cell_raw(button, idle);
    assert_eq!(sim.calendar().len(), 0, "an idle wall sensor owes nothing");

    // A write that stands the field up on its own arms nothing: no jar path re-reads it later.
    let pressed = StateId::of(
        BlockId::of("oak_button"),
        &[("face", "wall"), ("facing", "west"), ("powered", "true")],
    );
    sim.set_cell_with_flags(button, pressed, update_flags::ALL);
    assert_eq!(sim.calendar().len(), 0, "a write is not a press");
    sim.set_cell_with_flags(button, idle, update_flags::ALL);

    // The press itself: the block's own `use`, which writes the field and arms the row's one tick.
    sim.sensor_input(button, law::world_hooks::SensorInput::Use);

    let row = law::sensors::row("button_wood").expect("the wooden button's row");
    let handle = sim
        .machine_handle(button, Machine::Block(BlockTickKind::Button))
        .expect("the press placed one entry");
    let entry = sim.calendar().entry(handle).expect("a placed entry");
    assert_eq!(
        entry.first_tick(),
        row.deadline(button, true, 0, u64::MAX).owes as u64,
        "the row's own press, computed by `sensors::deadline`"
    );
    assert_eq!(sim.calendar().wakes(), 0, "the law's own write is not an edit");

    // The entry is the whole schedule: nothing is looked at until it comes due, one tick short of
    // the row's press.
    let before = row.deadline(button, true, 0, u64::MAX).owes as u64;
    let mut ticks = 0u64;
    for _ in 0..before - 1 {
        sim.step_tick();
        ticks += 1;
    }
    assert_eq!(sim.calendar().looked(), 0, "the sensor was never re-read before its tick");
    let tick = sim.step_tick();
    ticks += 1;
    assert_eq!(tick.block_ticks_ran, 1, "the row's deadline, and nothing else");
    assert!(!lit(sim.cell(button), "powered"), "the field fell: nothing held it");

    // And it stays silent: a sensor with no field owes nothing, so the next 200 ticks look at
    // nothing, and the world still asks its calendar two columns a tick.
    let quiet = 200u64;
    for _ in 0..quiet {
        sim.step_tick();
        ticks += 1;
    }
    assert_eq!(sim.calendar().looked(), 1, "one look for the whole life of the press");
    assert_eq!(sim.calendar().wakes(), 0);
    assert_eq!(sim.calendar().consulted(), 2 * ticks, "two columns a tick, no more");
}

/// A timer's `until` is a claim the wheel can now keep: the end moves under its handle instead of a
/// second one being appended, so a cancelled end leaves nothing to fire.
#[test]
fn a_replaced_end_moves_under_its_handle_and_the_cancelled_one_never_fires() {
    use law::certificate::Wheel;
    use law::sensors::deadline;

    let row = law::sensors::DETECTOR_RAIL;
    let pos: BlockPos = [3, 64, 5];
    let mut wheel: Wheel<deadline::Cause, deadline::Facts> = Wheel::new();
    let facts = row.deadline(pos, true, 0, 2_000);
    let handle = wheel.place(deadline::derive(&facts));
    assert_eq!(wheel.entry(handle).expect("a placed entry").first_tick(), row.press.unwrap() as u64);

    // A second hit at t = 10 re-arms the end: the same cell, one period on, the same handle.
    let re_armed = row.deadline(pos, true, 10, 2_000);
    assert!(wheel.replace(handle, deadline::derive(&re_armed)));
    assert_eq!(wheel.len(), 1, "one cell, one entry: the end moved, it was not added");

    let mut fired = Vec::new();
    for now in 0..100u64 {
        for (_, crossing) in wheel.due(now) {
            fired.push(crossing.at);
        }
    }
    assert_eq!(fired, vec![30], "only the end that was still owed fired");
    assert_eq!(wheel.wakes(), 0, "no edit was needed to see it — the calendar is right");

    // A released slot returns: the next machine placed takes the handle the spent one gave back.
    assert!(wheel.release(handle));
    assert!(wheel.entry(handle).is_none(), "the slot is empty");
    let again = wheel.place(deadline::derive(&facts));
    assert_eq!(again, handle, "the slot came back rather than the table growing");
}

/// A machine whose block is taken away still runs the turn it owed — `LevelChunkTicks` is not
/// touched by `setBlock` — and *then* it owes nothing: its slot returns, and the next machine at
/// that cell sits under the same handle. This is the world's half of `Wheel::release`.
#[test]
fn a_machines_slot_returns_once_its_last_turn_has_run() {
    let base = law::BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    let lever_pos: BlockPos = [-1, Y, 0];
    let cell: BlockPos = [0, Y, 0];
    floor(&mut sim, -1..=0, 0);
    sim.set_cell_raw(lever_pos, lever(false));
    sim.set_cell_raw(cell, repeater("west", false));

    // The lever's edge arms the repeater: one entry, one handle, two ticks out.
    sim.player_edit(lever_pos, lever(true));
    let handle = sim
        .machine_handle(cell, Machine::Block(BlockTickKind::Repeater))
        .expect("the lever's edge armed the repeater");

    // The block goes before the turn does: the turn still runs, and finds stone.
    sim.player_edit(cell, BlockId::of("stone").default_state());
    assert_eq!(
        sim.calendar().entry(handle).expect("a placed entry").first_tick(),
        2,
        "the jar runs a turn that an edit landed on"
    );
    sim.step_tick();
    sim.step_tick();
    assert_eq!(sim.calendar().looked(), 1, "the turn ran, on its own tick");
    assert!(sim.calendar().entry(handle).is_none(), "and then its slot went back to the wheel");

    // The same cell, a new machine: the handle the spent one gave up is the one it takes.
    sim.set_cell_with_flags(cell, repeater("west", false), update_flags::ALL);
    let again = sim
        .machine_handle(cell, Machine::Block(BlockTickKind::Repeater))
        .expect("the cell owes a turn again");
    assert_eq!(again, handle, "a released slot comes back rather than the table growing");
    assert_eq!(sim.calendar().len(), 1, "one slot for one machine");
}

/// The observer and the dispenser, through the world: an observer arms on a change at the cell its
/// `FACING` names and fires a two-tick pulse (`OBSERVER`), and a dispenser arms at `DISPENSER`,
/// writes `TRIGGERED`, and clears it at its own turn. Both are `redstone`'s rows driving the same
/// calendar, with no arm of their own in the world.
#[test]
fn an_observer_pulses_and_a_dispenser_clears_itself_on_their_own_ticks() {
    let base = law::BoxWorld::default();
    let mut sim = SimWorld::new(&base);
    let observer: BlockPos = [0, Y, 4];
    let dispenser: BlockPos = [0, Y, 8];
    let lever_a: BlockPos = [-1, Y, 4];
    let lever_b: BlockPos = [1, Y, 8];
    floor(&mut sim, -1..=1, 4);
    floor(&mut sim, 0..=1, 8);
    sim.set_cell_raw(lever_a, lever(false));
    sim.set_cell_raw(lever_b, lever(false));
    sim.set_cell_raw(observer, StateId::of(BlockId::of("observer"), &[("facing", "west"), ("powered", "false")]));
    sim.set_cell_raw(dispenser, StateId::of(BlockId::of("dispenser"), &[("facing", "north"), ("triggered", "false")]));

    // One edit each: the observer's observed cell changes, and the dispenser hears its neighbour.
    sim.player_edit(lever_a, lever(true));
    sim.player_edit(lever_b, lever(true));
    let observer_handle = sim
        .machine_handle(observer, Machine::Block(BlockTickKind::Observer))
        .expect("the observed change arms the observer");
    let dispenser_handle = sim
        .machine_handle(dispenser, Machine::Block(BlockTickKind::Dispenser))
        .expect("the powered edge arms the dispenser");
    assert!(lit(sim.cell(dispenser), "triggered"), "the edge writes the field it owes a turn for");

    // `OBSERVER` is two ticks: on, then off two ticks later. `DISPENSER` is four: the clear.
    for _ in 0..law::redstone::OBSERVER.0 {
        sim.step_tick();
    }
    assert!(lit(sim.cell(observer), "powered"), "the pulse rose on its own tick");
    assert!(lit(sim.cell(dispenser), "triggered"), "the dispenser still owes its four");
    for _ in 0..law::redstone::OBSERVER.0 {
        sim.step_tick();
    }
    assert!(!lit(sim.cell(observer), "powered"), "and fell two ticks after it rose");
    assert!(!lit(sim.cell(dispenser), "triggered"), "the dispenser's turn cleared its field");

    assert_eq!(sim.calendar().wakes(), 0, "no entry named the levers an edit touched");
    assert_eq!(sim.calendar().looked(), 3, "the pulse's two crossings and the dispenser's one");
    assert!(sim.calendar().entry(observer_handle).expect("a placed entry").is_settled());
    assert!(sim.calendar().entry(dispenser_handle).expect("a placed entry").is_settled());
}

/// The five kinds are one vocabulary: the calendar's fourth key slot distinguishes them, and each
/// block that owes a turn names its own machine. A new device is a row of `BlockTickKind::of`.
#[test]
fn every_scheduled_device_names_its_own_machine() {
    let kinds: Vec<BlockTickKind> = ["repeater", "comparator", "observer", "dispenser", "redstone_torch", "redstone_wall_torch"]
        .into_iter()
        .filter_map(|name| BlockTickKind::of(BlockId::of(name)))
        .collect();
    assert_eq!(kinds.len(), 6, "six blocks, five machines");
    let mut keys: Vec<i64> = kinds.iter().map(|kind| Machine::Block(*kind).kind()).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), 5, "one key slot per machine, and no two agree");
    assert!(kinds.iter().all(|kind| Machine::Block(*kind).class() == Class::Cell), "the cells' column");
    assert_eq!(BlockTickKind::of(BlockId::of("stone")), None, "a block that owes nothing owes nothing");
}

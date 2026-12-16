//! The redstone parts the port did not carry, judged by the jar's own numbers.
//!
//! `data/redstone_parts.tsv` states each fact once, with the bytecode offsets it was read from; this
//! file re-derives every one of them from `law::redstone` and compares. The rows are of eight devices:
//!
//! - the **comparator** — its control-input read, the two cells at its sides, the queue entry that is
//!   keyed on a *level*, the landing that carries that level, the level it answers with, and the mode
//!   a use cycles;
//! - the **repeater** — the read in front of it, the lock at its sides, the `LOCKED` property only a
//!   lateral shape update writes, the setting a use cycles, and the `15` it answers with;
//! - the **note block** — the voice of each of the jar's 27 instruments, the instrument a cell above
//!   or below gives it, the pitch of each of its 25 notes, its `POWERED` edge, and the note a use
//!   cycles;
//! - the **crafter** — its arm, the six-tick hold a craft is shown for, what one queued tick does,
//!   the point and velocity it throws from, its nine-seat read, and the front of each orientation;
//! - the **openables** — a door, a fence gate and a trapdoor as the same write: the placement's
//!   `POWERED = OPEN`, the door's two-cell survival, the hand's refusal and flags, the gate's
//!   `IN_WALL` and re-facing, the wind charge, and the one pitch the sound pays;
//! - the **lectern** — the two-tick page pulse, the `UP` direct signal and the page's analog level;
//! - the **lightning rod** — the eight-tick strike, its `FACING` announcement, its event and signals;
//! - the **bell** — the `POWERED` edge, a hit's attachment rule, and the ring's phase;
//! - the **detector rail** — what a neighbour and a comparator read of a pressed rail.
//!
//! Every row carries its citation in its last column; a row without one fails, so the table cannot
//! grow a claim nobody sourced.

#[path = "support/walk.rs"]
mod walk;

use law::neighbor::Direction;
use law::redstone::{
    comparator, crafter, diode, note, tick_priority_value, Control, TickPriority, CRAFTER,
};
use law::redstone::{bell, detector_rail, lectern, lightning_rod, openable};
use law::shapes::Axis;
use law::Vec3;

/// The rows of one kind, in written order.
fn of(kind: &str) -> Vec<walk::Row<'static, 'static>> {
    walk::rows!("data/redstone_parts.tsv", kinds)
        .into_iter()
        .filter(|row| row.kind() == kind)
        .collect()
}

fn bit(field: &str) -> bool {
    match field {
        "1" => true,
        "0" => false,
        other => panic!("not a bit: {other}"),
    }
}

fn direction(name: &str) -> Direction {
    match name {
        "down" => Direction::Down,
        "up" => Direction::Up,
        "north" => Direction::North,
        "south" => Direction::South,
        "west" => Direction::West,
        "east" => Direction::East,
        other => panic!("not a direction: {other}"),
    }
}

/// `-` is "no value".
fn optional(name: &str) -> Option<&str> {
    if name == "-" { None } else { Some(name) }
}

/// A scheduled entry, written `delay:priority` (`ComparatorBlock.checkTickOnNeighbor` @87-114).
fn schedule(field: &str) -> (i32, TickPriority) {
    let (delay, priority) = field.split_once(':').unwrap_or_else(|| panic!("not a schedule: {field}"));
    let priority: i32 = priority.parse().unwrap_or_else(|_| panic!("not a priority: {field}"));
    let named = [TickPriority::Normal, TickPriority::High, TickPriority::VeryHigh, TickPriority::ExtremelyHigh]
        .into_iter()
        .find(|known| tick_priority_value(*known) == priority)
        .unwrap_or_else(|| panic!("no tick priority reads {priority}"));
    (delay.parse().unwrap_or_else(|_| panic!("not a delay: {field}")), named)
}

fn mode(name: &str) -> comparator::Mode {
    match name {
        "compare" => comparator::Mode::Compare,
        "subtract" => comparator::Mode::Subtract,
        other => panic!("not a comparator mode: {other}"),
    }
}

fn voice(name: &str) -> note::Voice {
    match name {
        "base" => note::Voice::BaseBlock,
        "mob" => note::Voice::MobHead,
        "custom" => note::Voice::Custom,
        other => panic!("not a note block voice: {other}"),
    }
}

fn d64(hex: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(hex, 16).unwrap_or_else(|_| panic!("not a double: {hex}")))
}

fn f32_bits(hex: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(hex, 16).unwrap_or_else(|_| panic!("not a float: {hex}")))
}

fn axis(name: &str) -> Axis {
    match name {
        "x" => Axis::X,
        "y" => Axis::Y,
        "z" => Axis::Z,
        other => panic!("not an axis: {other}"),
    }
}

fn attachment(name: &str) -> bell::Attachment {
    match name {
        "floor" => bell::Attachment::Floor,
        "ceiling" => bell::Attachment::Ceiling,
        "single_wall" => bell::Attachment::SingleWall,
        "double_wall" => bell::Attachment::DoubleWall,
        other => panic!("not a bell attachment: {other}"),
    }
}

/// A `lower`/`upper` half.
fn lower(name: &str) -> bool {
    match name {
        "lower" => true,
        "upper" => false,
        other => panic!("not a half: {other}"),
    }
}

// ---------------------------------------------------------------- the comparator

#[test]
fn the_comparator_rows_are_the_jar() {
    // SignalGetter.getControlInputSignal @0-92, through both callers' `diodes_only`.
    for row in of("COMP_SIDE") {
        let f = row.fields();
        let cell = match f[2] {
            "diode" => Control::Diode(f[3].parse().expect("a diode's direct signal")),
            "redstone_block" => Control::RedstoneBlock,
            "wire" => Control::Wire(f[3].parse().expect("a wire's POWER")),
            "source" => Control::Source(f[3].parse().expect("a source's direct signal")),
            "block" => Control::Block,
            other => panic!("{row}: {other} is not a cell"),
        };
        assert_eq!(
            law::redstone::control_input(cell, bit(f[1])),
            f[4].parse::<i32>().expect("a level"),
            "{row}: {f:?}"
        );
    }

    // DiodeBlock.getAlternateSignal @0-67: which two cells, from the face it points at.
    for row in of("COMP_SIDES") {
        let f = row.fields();
        let facing = direction(f[1]);
        let expected = optional(f[2]).map(|clock_wise| (direction(clock_wise), direction(f[3])));
        assert_eq!(diode::sides(facing), expected, "{row}: {f:?}");
        if let Some((clock_wise, counter_clock_wise)) = expected {
            assert_ne!(clock_wise, counter_clock_wise, "{row}: the two sides are distinct cells");
            assert_ne!(clock_wise, facing, "{row}: a side is not the face the block answers on");
            assert_eq!(clock_wise.axis(), counter_clock_wise.axis(), "{row}: the two sides share an axis");
            assert_ne!(clock_wise.axis(), facing.axis(), "{row}: a side is not in front or behind");
        }
    }

    // ComparatorBlock.checkTickOnNeighbor @0-117: keyed on the level, not on the bit.
    for row in of("COMP_SCHEDULE") {
        let f = row.fields();
        let expected = match f[7] {
            "none" => None,
            field => Some(schedule(field)),
        };
        assert_eq!(
            comparator::neighbor_schedule(
                bit(f[1]),
                f[2].parse().expect("the computed level"),
                f[3].parse().expect("the stored level"),
                bit(f[4]),
                bit(f[5]),
                bit(f[6]),
            ),
            expected,
            "{row}: {f:?}"
        );
    }

    // ComparatorBlock.refreshOutputState @0-164: the level it carries, the write, the notify.
    for row in of("COMP_REFRESH") {
        let f = row.fields();
        let refresh = comparator::refresh(
            f[1].parse().expect("the computed level"),
            f[2].parse().expect("the stored level"),
            mode(f[3]),
            bit(f[4]),
            bit(f[5]),
        );
        assert_eq!(refresh.stored, f[6].parse::<i32>().expect("the level it carries"), "{row}: {f:?}");
        assert_eq!(refresh.write, optional(f[7]).map(bit), "{row}: the POWERED write");
        assert_eq!(refresh.notify, bit(f[8]), "{row}: updateNeighborsInFront");
    }

    // DiodeBlock.getSignal @0-23 and getDirectSignal @0-8 over the level a comparator keeps.
    for row in of("COMP_OUTPUT") {
        let f = row.fields();
        let own = comparator::output_signal(bit(f[1]), f[2].parse().expect("the stored level"));
        let (facing, query) = (direction(f[3]), direction(f[4]));
        assert_eq!(diode::get_signal(facing, query, own), f[5].parse::<i32>().expect("a signal"), "{row}: {f:?}");
        assert_eq!(
            diode::get_direct_signal(facing, query, own),
            f[6].parse::<i32>().expect("a direct signal"),
            "{row}: a diode's direct signal is its own"
        );
    }

    // ComparatorBlock.useWithoutItem @0-95: the mode cycles for a player who may build.
    for row in of("COMP_MODE") {
        let f = row.fields();
        assert_eq!(
            comparator::cycle_mode(bit(f[1]), mode(f[2])),
            optional(f[3]).map(mode),
            "{row}: {f:?}"
        );
    }
}

// ---------------------------------------------------------------- the repeater

#[test]
fn the_repeater_rows_are_the_jar() {
    // DiodeBlock.getInputSignal @0-82: the cell in front, and a wire's own POWER.
    let mut saw_wire = 0;
    for row in of("REP_INPUT") {
        let f = row.fields();
        let level: i32 = f[4].parse().expect("a level");
        assert_eq!(
            diode::input_signal(
                f[1].parse().expect("the front signal"),
                bit(f[2]),
                f[3].parse().expect("the wire's POWER"),
            ),
            level,
            "{row}: {f:?}"
        );
        if bit(f[2]) {
            saw_wire += 1;
        }
    }
    assert!(saw_wire >= 2, "a wire in front is read for its POWER, not only for its signal");

    // RepeaterBlock.isLocked @0-15: any reading at all from either side.
    for row in of("REP_LOCK") {
        let f = row.fields();
        let alternate = diode::alternate(f[1].parse().expect("a side read"), f[2].parse().expect("a side read"));
        assert_eq!(diode::locked(alternate), bit(f[3]), "{row}: {f:?}");
    }

    // RepeaterBlock.updateShape @27-96: LOCKED is written by a lateral, server-side shape update.
    for row in of("REP_LOCKED") {
        let f = row.fields();
        assert_eq!(
            diode::lock_write(bit(f[1]), bit(f[2]), bit(f[3])),
            optional(f[4]).map(bit),
            "{row}: {f:?}"
        );
    }

    // RepeaterBlock.useWithoutItem @0-35: DELAY cycles 1..4.
    for row in of("REP_DELAY") {
        let f = row.fields();
        let next = optional(f[3]).map(|next| next.parse::<i32>().expect("a setting"));
        assert_eq!(diode::delay_cycle(bit(f[1]), f[2].parse().expect("a setting")), next, "{row}: {f:?}");
    }

    // DiodeBlock.getSignal @0-23 over a repeater's own 15/0.
    for row in of("REP_SIGNAL") {
        let f = row.fields();
        let own = diode::repeater_own_signal(bit(f[1]));
        assert_eq!(
            diode::get_signal(direction(f[2]), direction(f[3]), own),
            f[4].parse::<i32>().expect("a signal"),
            "{row}: {f:?}"
        );
    }
}

// ---------------------------------------------------------------- the note block

#[test]
fn the_note_block_rows_are_the_jar() {
    // NoteBlockInstrument's 27 constants, in the enum's order — which is the state's own order.
    let voices = of("NOTE_VOICE");
    assert_eq!(voices.len(), note::VOICES.len(), "the table and the law hold the same instruments");
    for (ordinal, row) in voices.iter().enumerate() {
        let f = row.fields();
        assert_eq!(note::index(f[1]), Some(ordinal), "{row}: {} is out of the jar's order", f[1]);
        assert_eq!(note::VOICES[ordinal].0, f[1], "{row}: the law's table names another instrument");
        assert_eq!(note::voice(ordinal), voice(f[2]), "{row}: {f:?}");
    }
    // The three reads that are the voice, not a second table of them.
    for (ordinal, (_, kind)) in note::VOICES.iter().enumerate() {
        assert_eq!(note::works_above(*kind), !matches!(*kind, note::Voice::BaseBlock), "{ordinal}");
        assert_eq!(note::tunable(*kind), matches!(*kind, note::Voice::BaseBlock), "{ordinal}");
        assert_eq!(note::custom_sound(*kind), matches!(*kind, note::Voice::Custom), "{ordinal}");
    }

    // NoteBlock.setInstrument @0-81.
    for row in of("NOTE_INSTRUMENT") {
        let f = row.fields();
        let (above, below, chosen) = (
            note::index(f[1]).unwrap_or_else(|| panic!("{row}: {} is no instrument", f[1])),
            note::index(f[2]).unwrap_or_else(|| panic!("{row}: {} is no instrument", f[2])),
            note::index(f[3]).unwrap_or_else(|| panic!("{row}: {} is no instrument", f[3])),
        );
        assert_eq!(note::instrument(above, below), chosen, "{row}: {f:?}");
    }

    // NoteBlock.getPitchFromNote @0-16: 25 pitches, bit for bit.
    let pitches = of("NOTE_PITCH");
    assert_eq!(pitches.len(), (note::MAX_NOTE - note::MIN_NOTE + 1) as usize, "one row per note");
    let mut previous = f32::MIN;
    for row in pitches {
        let f = row.fields();
        let note_index: i32 = f[1].parse().expect("a note");
        let pitch = note::pitch(note_index);
        assert_eq!(
            pitch.to_bits(),
            u32::from_str_radix(f[2], 16).unwrap_or_else(|_| panic!("{row}: not a float")),
            "{row}: note {note_index}"
        );
        assert!(pitch > previous, "{row}: the pitch rises with the note");
        previous = pitch;
    }

    // NoteBlock.neighborChanged @0-59: the POWERED edge, and the note on the rising one.
    for row in of("NOTE_POWER") {
        let f = row.fields();
        assert_eq!(
            note::power_edge(bit(f[1]), bit(f[2])),
            optional(f[3]).map(|write| (bit(write), bit(f[4]))),
            "{row}: {f:?}"
        );
    }

    // NoteBlock.useWithoutItem @0-43: NOTE cycles 0..24.
    for row in of("NOTE_CYCLE") {
        let f = row.fields();
        let n: i32 = f[1].parse().expect("a note");
        assert!((note::MIN_NOTE..=note::MAX_NOTE).contains(&n), "{row}: {n} is not a note");
        assert_eq!(note::cycle(n), f[2].parse::<i32>().expect("a note"), "{row}: {f:?}");
    }
}

// ---------------------------------------------------------------- the crafter

#[test]
fn the_crafter_rows_are_the_jar() {
    // CrafterBlock.neighborChanged @0-128.
    for row in of("CRAFTER_EDGE") {
        let f = row.fields();
        let expected = match f[3] {
            "arm" => crafter::Edge::Arm { after: schedule(f[4]).0 },
            "disarm" => crafter::Edge::Disarm,
            "none" => crafter::Edge::NoChange,
            other => panic!("{row}: {other} is not an edge"),
        };
        assert_eq!(crafter::edge(bit(f[1]), bit(f[2])), expected, "{row}: {f:?}");
        if let crafter::Edge::Arm { after } = expected {
            let scheduled = schedule(f[4]);
            assert_eq!(
                (after, tick_priority_value(CRAFTER.1)),
                (CRAFTER.0, scheduled.1 as i32),
                "{row}: the arm's entry is the row's, and it is {after} ticks"
            );
        }
    }

    // CrafterBlockEntity.serverTick @0-46: the six-tick hold, and the clear on the landing.
    let hold = of("CRAFTER_HOLD");
    assert_eq!(
        hold[0].get(1).parse::<i32>().expect("a remaining"),
        crafter::CRAFTING_TICKS,
        "the hold starts where the craft put it"
    );
    for row in hold {
        let f = row.fields();
        let mut remaining: i32 = f[1].parse().expect("a remaining");
        let cleared = crafter::hold(&mut remaining);
        assert_eq!(remaining, f[2].parse::<i32>().expect("a remaining"), "{row}: the hold's step");
        assert_eq!(cleared, bit(f[3]), "{row}: the clear");
    }

    // CrafterBlock.dispenseFrom @0-235: what one queued tick does.
    for row in of("CRAFTER_CRAFT") {
        let f = row.fields();
        let craft = crafter::craft(bit(f[1]), bit(f[2]));
        assert_eq!(craft.crafting, optional(f[3]).map(|hold| hold.parse::<i32>().expect("a hold")), "{row}");
        assert_eq!(craft.eject, bit(f[4]), "{row}: the result is thrown");
        assert_eq!(craft.clear, bit(f[5]), "{row}: the grid is emptied");
        assert_eq!(craft.failed, bit(f[6]), "{row}: the failure is reported");
    }

    // CrafterBlock.dispenseItem @167-297: where and how fast the item leaves.
    let mut fronts = 0;
    for row in of("CRAFTER_EJECT") {
        let f = row.fields();
        let at = Vec3::new(
            f[1].parse::<f64>().expect("a cell") + 0.5,
            f[2].parse::<f64>().expect("a cell") + 0.5,
            f[3].parse::<f64>().expect("a cell") + 0.5,
        );
        let draws: Vec<f64> = f[6].split(',').map(|d| d.parse().expect("a draw")).collect();
        let draws: [f64; 7] = draws.try_into().unwrap_or_else(|_| panic!("{row}: seven draws"));
        let (position, velocity) = crafter::eject(at, direction(f[4]), f[5].parse().expect("a speed"), draws);
        for (actual, hex, axis) in [
            (position.x, f[7], "x"),
            (position.y, f[8], "y"),
            (position.z, f[9], "z"),
            (velocity.x, f[10], "vx"),
            (velocity.y, f[11], "vy"),
            (velocity.z, f[12], "vz"),
        ] {
            assert_eq!(actual.to_bits(), d64(hex).to_bits(), "{row}: the {axis} of {f:?}");
        }
        fronts += 1;
    }
    assert!(fronts >= 6, "every front a crafter can spit through is a row");

    // CrafterBlockEntity.getRedstoneSignal @0-43: a count of seats, not a fill.
    for row in of("CRAFTER_READ") {
        let f = row.fields();
        let slots: Vec<crafter::Slot> = f[1]
            .chars()
            .map(|seat| match seat {
                'e' => crafter::Slot::Empty,
                'f' => crafter::Slot::Filled,
                'd' => crafter::Slot::Disabled,
                other => panic!("{row}: {other} is not a seat"),
            })
            .collect();
        assert_eq!(slots.len(), 9, "{row}: a crafter is nine seats");
        assert_eq!(crafter::analog(slots), f[2].parse::<i32>().expect("a level"), "{row}: {f:?}");
    }

    // FrontAndTop.front: the face the result leaves by, for every orientation.
    let orientations = of("CRAFTER_FRONT");
    assert_eq!(orientations.len(), crafter::FRONTS.len(), "one row per orientation");
    for (ordinal, row) in orientations.iter().enumerate() {
        let f = row.fields();
        assert_eq!(crafter::FRONTS[ordinal].0, f[1], "{row}: the table and the law disagree on the order");
        assert_eq!(crafter::front(f[1]), Some(direction(f[2])), "{row}: {f:?}");
    }
}

// ---------------------------------------------------------------- the openables

#[test]
fn the_openable_rows_are_the_jar() {
    // DoorBlock.getStateForPlacement @36-118: POWERED and OPEN are one bit, here or above.
    for row in of("DOOR_PLACE") {
        let f = row.fields();
        let expected = (bit(f[3]), bit(f[4]));
        assert_eq!(
            openable::door::placed(bit(f[1]), bit(f[2])),
            expected,
            "{row}: {f:?}"
        );
        assert_eq!(expected.0, expected.1, "{row}: POWERED and OPEN are one bit");
    }

    // DoorBlock.canSurvive @0-47.
    for row in of("DOOR_SURVIVE") {
        let f = row.fields();
        assert_eq!(
            openable::door::can_survive(lower(f[1]), bit(f[2]), bit(f[3])),
            bit(f[4]),
            "{row}: {f:?}"
        );
    }

    // DoorBlock.useWithoutItem @0-82: an iron door is refused before anything is written.
    for row in of("DOOR_USE") {
        let f = row.fields();
        let expected = optional(f[3]).map(|open| (bit(open), f[4].parse::<i32>().expect("flags")));
        assert_eq!(
            openable::door::hand(bit(f[1]), bit(f[2])),
            expected,
            "{row}: {f:?}"
        );
        if let Some((_, flags)) = expected {
            assert_eq!(flags, openable::HAND_FLAGS, "{row}: a hand's write is flag 10");
        }
    }

    // DoorBlock.onExplosionHit @0-81: the lower half, its set's flag, and never a powered door.
    for row in of("DOOR_WIND") {
        let f = row.fields();
        let expected = optional(f[6]).map(|open| (bit(open), f[7].parse::<i32>().expect("flags")));
        assert_eq!(
            openable::door::wind_charge_open(bit(f[1]), lower(f[2]), bit(f[3]), bit(f[4]), bit(f[5])),
            expected,
            "{row}: {f:?}"
        );
    }

    // FenceGateBlock.getStateForPlacement @17-170: the signal, and a wall on the gate's own axis.
    for row in of("GATE_PLACE") {
        let f = row.fields();
        let placed = openable::fence_gate::placed(
            bit(f[1]),
            axis(f[2]),
            bit(f[3]),
            bit(f[4]),
            bit(f[5]),
            bit(f[6]),
        );
        assert_eq!(placed.open, bit(f[7]), "{row}: OPEN");
        assert_eq!(placed.powered, bit(f[8]), "{row}: POWERED");
        assert_eq!(placed.in_wall, bit(f[9]), "{row}: IN_WALL");
        assert_eq!(placed.open, placed.powered, "{row}: OPEN and POWERED are one bit");
    }

    // FenceGateBlock.useWithoutItem @0-189: a closed gate may turn to the player who opens it.
    for row in of("GATE_USE") {
        let f = row.fields();
        let hand = openable::fence_gate::hand(bit(f[1]), direction(f[2]), direction(f[3]));
        assert_eq!(hand.facing, direction(f[4]), "{row}: FACING");
        assert_eq!(hand.open, bit(f[5]), "{row}: OPEN");
        assert_eq!(hand.flags, openable::HAND_FLAGS, "{row}: a hand's write is flag 10");
    }

    // FenceGateBlock.onExplosionHit @0-151: gated on canTriggerBlocks and POWERED only.
    for row in of("GATE_WIND") {
        let f = row.fields();
        let expected = optional(f[4]).map(|open| (bit(open), openable::WIND_FLAGS));
        assert_eq!(
            openable::fence_gate::wind_charge_open(bit(f[1]), bit(f[2]), bit(f[3])),
            expected,
            "{row}: {f:?}"
        );
    }

    // TrapDoorBlock.toggle @0-75: OPEN cycles with flag 2, and a waterlogged one owes the water.
    for row in of("TRAPDOOR_TOGGLE") {
        let f = row.fields();
        let toggle = openable::trapdoor::toggle(bit(f[1]), bit(f[2]));
        assert_eq!(toggle.open, bit(f[3]), "{row}: OPEN");
        assert_eq!(toggle.flags, f[4].parse::<i32>().expect("flags"), "{row}: the write's flags");
        assert_eq!(
            toggle.water_tick,
            optional(f[5]).map(|delay| delay.parse::<u32>().expect("a delay")),
            "{row}: the water tick"
        );
        assert_eq!(toggle.flags, openable::SIGNAL_FLAGS, "{row}: a toggle writes flag 2");
    }

    // TrapDoorBlock.useWithoutItem @0-26.
    for row in of("TRAPDOOR_USE") {
        let f = row.fields();
        assert_eq!(openable::trapdoor::hand(bit(f[1])), bit(f[2]), "{row}: {f:?}");
    }

    // TrapDoorBlock.onExplosionHit @0-55.
    for row in of("TRAPDOOR_WIND") {
        let f = row.fields();
        assert_eq!(
            openable::trapdoor::wind_charge_toggles(bit(f[1]), bit(f[2]), bit(f[3])),
            bit(f[4]),
            "{row}: {f:?}"
        );
    }

    // The three playSound rows: one draw of the level's random, as 0.1f * draw + 0.9f.
    let mut draws = 0;
    for row in of("OPENABLE_PITCH") {
        let f = row.fields();
        let pitch = openable::sound_pitch(f32_bits(f[1]));
        assert_eq!(pitch.to_bits(), f32_bits(f[2]).to_bits(), "{row}: the pitch of {f:?}");
        draws += 1;
    }
    assert_eq!(draws, 4, "the pitch's four draws are its four rows");
}

// ---------------------------------------------------------------- the lectern

#[test]
fn the_lectern_rows_are_the_jar() {
    // LecternBlockEntity.getRedstoneSignal @0-46 + LecternBlock.getAnalogOutputSignal @0-45.
    for row in of("LECTERN_PAGE") {
        let f = row.fields();
        assert_eq!(
            lectern::analog_output(bit(f[3]), f[1].parse().expect("a page"), f[2].parse().expect("a count")),
            f[4].parse::<i32>().expect("a level"),
            "{row}: {f:?}"
        );
    }
    // The pulse's own page, with a book: the last page answers 15, the first 1.
    assert_eq!(lectern::analog_output(true, 14, 15), 15);
    assert_eq!(lectern::analog_output(true, 0, 15), 1);

    // LecternBlock.getDirectSignal @0-30 answers UP, and ownSignal answers every face.
    for row in of("LECTERN_SIGNAL") {
        let f = row.fields();
        let powered = bit(f[1]);
        assert_eq!(
            lectern::get_direct_signal(powered, direction(f[2])),
            f[3].parse::<i32>().expect("a direct signal"),
            "{row}: {f:?}"
        );
        assert_eq!(
            lectern::own_signal(powered),
            f[4].parse::<i32>().expect("a signal"),
            "{row}: ownSignal"
        );
    }

    // LecternBlock.signalPageChange @0-26 and tick @0-4.
    for row in of("LECTERN_PULSE") {
        let f = row.fields();
        let pulse = match f[1] {
            "page" => lectern::signal_page_change(),
            "tick" => lectern::tick(),
            other => panic!("{row}: {other} is not a step"),
        };
        assert_eq!(pulse.powered, bit(f[2]), "{row}: POWERED");
        assert_eq!(pulse.flags, f[3].parse::<i32>().expect("flags"), "{row}: the write's flags");
        assert_eq!(
            pulse.after,
            optional(f[4]).map(|after| after.parse::<i32>().expect("a delay")),
            "{row}: the tick"
        );
        assert_eq!(
            pulse.level_event,
            optional(f[5]).map(|event| event.parse::<i32>().expect("an event")),
            "{row}: the page-turn event"
        );
    }
    // The pulse is the row's delay, so the two cannot drift.
    assert_eq!(lectern::signal_page_change().after, Some(law::redstone::LECTERN.0));
    assert_eq!(lectern::PULSE_TICKS, law::redstone::LECTERN.0);

    // LecternBlock.resetBookState @0-59: POWERED clears and HAS_BOOK is whatever the caller passes.
    assert_eq!(lectern::reset_book_state(true), (false, true), "a book goes back on the shelf");
    assert_eq!(lectern::reset_book_state(false), (false, false), "and an empty lectern stays empty");
}

// ---------------------------------------------------------------- the lightning rod

#[test]
fn the_lightning_rod_rows_are_the_jar() {
    // LightningRodBlock.onLightningStrike @0-60: the write, the tick, the event, the announcement.
    for row in of("ROD_STRIKE") {
        let f = row.fields();
        let facing = direction(f[1]);
        let strike = lightning_rod::strike(facing);
        assert_eq!(strike.powered, bit(f[2]), "{row}: POWERED");
        assert_eq!(strike.flags, f[3].parse::<i32>().expect("flags"), "{row}: the write's flags");
        assert_eq!(strike.after, Some(f[4].parse::<i32>().expect("a delay")), "{row}: the tick");
        assert_eq!(
            strike.level_event,
            f[5].parse::<i32>().expect("an event"),
            "{row}: 3002 + the facing's axis"
        );
        assert_eq!(strike.announced, direction(f[6]), "{row}: the cell it announces");
        assert_eq!(strike.announced, facing.opposite(), "{row}: FACING's opposite");
        assert_eq!(strike.after, Some(law::redstone::LIGHTNING_ROD.0), "{row}: the row's delay");
    }

    // LightningRodBlock.getDirectSignal @0-32 and ownSignal @0-22.
    for row in of("ROD_SIGNAL") {
        let f = row.fields();
        let powered = bit(f[1]);
        let facing = direction(f[2]);
        assert_eq!(
            lightning_rod::get_direct_signal(powered, facing, direction(f[3])),
            f[4].parse::<i32>().expect("a direct signal"),
            "{row}: {f:?}"
        );
        assert_eq!(
            lightning_rod::own_signal(powered),
            f[5].parse::<i32>().expect("a signal"),
            "{row}: ownSignal"
        );
    }

    // LightningRodBlock.tick @0-25.
    for row in of("ROD_TICK") {
        let f = row.fields();
        let tick = lightning_rod::tick(direction(f[2]));
        assert_eq!(tick.powered, bit(f[3]), "{row}: POWERED clears");
        assert_eq!(tick.flags, f[4].parse::<i32>().expect("flags"), "{row}: the write's flags");
        assert_eq!(tick.announced, direction(f[5]), "{row}: the cell it announces");
        assert_eq!(tick.after, None, "{row}: the tick lands nothing");
    }

    // LightningRodBlock.onPlace @13-51.
    for row in of("ROD_PLACE") {
        let f = row.fields();
        assert_eq!(
            lightning_rod::on_place(bit(f[1]), bit(f[2])),
            optional(f[3]).map(|after| after.parse::<i32>().expect("a delay")),
            "{row}: {f:?}"
        );
    }
    assert!(lightning_rod::removal_announces(true));
    assert!(!lightning_rod::removal_announces(false));
}

// ---------------------------------------------------------------- the bell

#[test]
fn the_bell_rows_are_the_jar() {
    // BellBlock.neighborChanged @0-60: the rise rings, then POWERED is written with flags 3.
    for row in of("BELL_EDGE") {
        let f = row.fields();
        let expected = optional(f[3]).map(|ring| bell::Edge {
            ring: bit(ring),
            powered: bit(f[4]),
            flags: f[5].parse::<i32>().expect("flags"),
        });
        assert_eq!(bell::neighbor_changed(bit(f[1]), bit(f[2])), expected, "{row}: {f:?}");
        if let Some(edge) = expected {
            assert_eq!(edge.ring, edge.powered, "{row}: the rise rings and powers");
            assert_eq!(edge.flags, bell::WRITE_FLAGS, "{row}: the edge's write is flag 3");
        }
    }

    // BellBlock.isProperHit @0-129: the axis, the height, and the attachment's face.
    for row in of("BELL_HIT") {
        let f = row.fields();
        assert_eq!(
            bell::proper_hit(
                attachment(f[1]),
                direction(f[2]),
                direction(f[3]),
                d64(f[4]),
            ),
            bit(f[5]),
            "{row}: {f:?}"
        );
    }

    // BellBlockEntity.tick @0-128: one tick of the ring's phase.
    for row in of("BELL_RING") {
        let f = row.fields();
        let mut ring = bell::Ring {
            shaking: bit(f[1]),
            ticks: f[2].parse().expect("a tick count"),
            resonating: bit(f[3]),
            resonation_ticks: f[4].parse().expect("a resonation"),
            click_direction: None,
        };
        let answer = ring.tick(bit(f[5]));
        assert_eq!(ring.shaking, bit(f[6]), "{row}: shaking");
        assert_eq!(ring.ticks, f[7].parse::<i32>().expect("a tick count"), "{row}: ticks");
        assert_eq!(ring.resonating, bit(f[8]), "{row}: resonating");
        assert_eq!(
            ring.resonation_ticks,
            f[9].parse::<i32>().expect("a resonation"),
            "{row}: resonation_ticks"
        );
        assert_eq!(answer.resonated, bit(f[10]), "{row}: the search fired");
        assert_eq!(answer.ended, bit(f[11]), "{row}: the end action ran");
    }

    // The constants, as the class holds them.
    for row in of("BELL_CONST") {
        let f = row.fields();
        let law: f64 = match f[1] {
            "ring_ticks" => f64::from(bell::RING_TICKS),
            "resonate_after" => f64::from(bell::RESONATE_AFTER),
            "resonation_ticks" => f64::from(bell::RESONATION_TICKS),
            "search_interval" => f64::from(bell::SEARCH_INTERVAL),
            "search_radius" => f64::from(bell::SEARCH_RADIUS),
            "hear_radius" => f64::from(bell::HEAR_RADIUS),
            "glow_ticks" => f64::from(bell::GLOW_TICKS),
            "proper_hit_y" => bell::PROPER_HIT_Y,
            other => panic!("{row}: {other} is not a bell constant"),
        };
        let expected = if f[2].len() == 16 { d64(f[2]) } else { f[2].parse::<f64>().expect("a number") };
        assert_eq!(law.to_bits(), expected.to_bits(), "{row}: {} is not the jar's", f[1]);
    }

    // A struck bell restarts: onHit clears the tick and the resonation and shakes.
    let mut ring = bell::Ring { shaking: false, ticks: 12, resonating: true, resonation_ticks: 9, click_direction: None };
    ring.hit(Direction::North);
    assert_eq!(
        ring,
        bell::Ring { shaking: true, ticks: 0, resonating: true, resonation_ticks: 0, click_direction: Some(Direction::North) },
        "BellBlockEntity.onHit @0-50: the phase restarts without ending the resonation flag"
    );
}

// ---------------------------------------------------------------- the detector rail

#[test]
fn the_detector_rail_rows_are_the_jar() {
    // DetectorRailBlock.ownSignal @0-22 and getDirectSignal @0-28.
    for row in of("RAIL_SIGNAL") {
        let f = row.fields();
        let powered = bit(f[1]);
        assert_eq!(
            detector_rail::own_signal(powered),
            f[3].parse::<i32>().expect("a signal"),
            "{row}: ownSignal"
        );
        assert_eq!(
            detector_rail::get_direct_signal(powered, direction(f[2])),
            f[4].parse::<i32>().expect("a direct signal"),
            "{row}: {f:?}"
        );
    }

    // DetectorRailBlock.getAnalogOutputSignal @0-98: a command cart beats a container.
    for row in of("RAIL_ANALOG") {
        let f = row.fields();
        let value: Option<i32> = optional(f[3]).map(|value| value.parse().expect("a level"));
        let cargo = match f[2] {
            "none" => {
                assert_eq!(value, None, "{row}: nothing to read");
                detector_rail::Cargo::None
            }
            "command" => detector_rail::Cargo::Command { success_count: value.expect("a count") },
            "container" => detector_rail::Cargo::Container { level: value.expect("a level") },
            other => panic!("{row}: {other} is not a cart"),
        };
        assert_eq!(
            detector_rail::analog_output(bit(f[1]), cargo),
            f[4].parse::<i32>().expect("a level"),
            "{row}: {f:?}"
        );
    }
    assert_eq!(
        detector_rail::PRESSED_CHECK_PERIOD, 20,
        "DetectorRailBlock.<clinit> @9, and the press `crate::sensors` already states"
    );
}

/// Every kind the table holds and how many rows it holds, so a row cannot arrive unread or leave
/// unnoticed. A kind added to the table without a reader fails here, and so does a reader whose
/// kind is absent.
const KINDS: [(&str, usize); 46] = [
    ("COMP_SIDE", 12),
    ("COMP_SIDES", 6),
    ("COMP_SCHEDULE", 10),
    ("COMP_REFRESH", 8),
    ("COMP_OUTPUT", 9),
    ("COMP_MODE", 3),
    ("REP_INPUT", 7),
    ("REP_LOCK", 5),
    ("REP_LOCKED", 5),
    ("REP_DELAY", 5),
    ("REP_SIGNAL", 6),
    ("NOTE_VOICE", 27),
    ("NOTE_INSTRUMENT", 10),
    ("NOTE_PITCH", 25),
    ("NOTE_POWER", 4),
    ("NOTE_CYCLE", 4),
    ("CRAFTER_EDGE", 4),
    ("CRAFTER_HOLD", 7),
    ("CRAFTER_CRAFT", 4),
    ("CRAFTER_EJECT", 18),
    ("CRAFTER_READ", 5),
    ("CRAFTER_FRONT", 12),
    ("DOOR_PLACE", 4),
    ("DOOR_SURVIVE", 4),
    ("DOOR_USE", 4),
    ("DOOR_WIND", 6),
    ("GATE_PLACE", 7),
    ("GATE_USE", 4),
    ("GATE_WIND", 4),
    ("TRAPDOOR_TOGGLE", 4),
    ("TRAPDOOR_USE", 2),
    ("TRAPDOOR_WIND", 4),
    ("OPENABLE_PITCH", 4),
    ("LECTERN_PAGE", 13),
    ("LECTERN_SIGNAL", 4),
    ("LECTERN_PULSE", 2),
    ("ROD_STRIKE", 3),
    ("ROD_SIGNAL", 4),
    ("ROD_TICK", 2),
    ("ROD_PLACE", 3),
    ("BELL_EDGE", 4),
    ("BELL_HIT", 8),
    ("BELL_RING", 8),
    ("BELL_CONST", 8),
    ("RAIL_SIGNAL", 4),
    ("RAIL_ANALOG", 4),
];

#[test]
fn every_row_cites_the_jar_and_every_kind_is_read() {
    let mut seen: Vec<(&str, usize)> = Vec::new();
    for row in walk::rows!("data/redstone_parts.tsv", kinds) {
        let fields = row.fields();
        let citation = *fields.last().unwrap_or_else(|| panic!("{row}: no columns"));
        for part in citation.split(',') {
            // `<Class>.<method>@<from>-<to>`, the shape every row's last column has.
            let (what, offsets) = part.split_once('@').unwrap_or_else(|| panic!("{row}: `{part}` cites no offset"));
            assert!(what.contains('.'), "{row}: `{what}` names no class.method");
            assert!(what.chars().next().is_some_and(|c| c.is_ascii_uppercase()), "{row}: `{what}` names no class");
            assert!(what.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '$' | '<' | '>')), "{row}: `{what}`");
            for offset in offsets.split('-') {
                offset.parse::<u32>().unwrap_or_else(|_| panic!("{row}: `{offsets}` is not an offset"));
            }
        }
        match seen.iter_mut().find(|(kind, _)| *kind == row.kind()) {
            Some((_, count)) => *count += 1,
            None => seen.push((row.kind(), 1)),
        }
    }
    assert_eq!(seen.len(), KINDS.len(), "the table's kinds and this file's reader disagree: {seen:?}");
    for (kind, count) in KINDS {
        let found = seen.iter().find(|(name, _)| *name == kind).unwrap_or_else(|| panic!("{kind} is unread"));
        assert_eq!(found.1, count, "{kind}: the table rose or fell");
    }
    assert_eq!(KINDS.iter().map(|(_, count)| count).sum::<usize>(), 310, "the table's rows");
}

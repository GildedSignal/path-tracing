//! The fluid level rules, judged row by row by `data/fluid_flow.tsv`.
//!
//! The table used to hold seven families (74 rows) transcribed from `fluid_flow.rs`, including a
//! MASK family that restated `getSpread`'s own constants and a SETTLE family that walked the same
//! decrement `world_sim.tsv`'s jar-witnessed B_FLUID walk already pins. It is now one row per rule
//! **crossing**: the columns are the call's parameters, the answer is one level, and a new case is
//! a new line. The rules the table does not carry (contact, the spread mask, the write's shape,
//! waterlogging, a whole turn) are judged below as inline assertions, because they are one rule
//! each and a table for them was the code written out at length.
//!
//! The level is compared bit for bit (`amount | falling << 8 | source << 9`): no epsilon, no field
//! compared loosely.

use law::fluid::{Amount, FlowKind, LavaContact, SpreadWrite, TargetBlock, TargetCell};
use law::fluid_flow::{
    after_drop, can_waterlog_container, compute_spread_directions, get_new_liquid, relax, settle,
    side_amount, should_spread_liquid, spread_write, spreads_to_sides, waterlogs, Around, Level,
    Neighbours, NO_HOLE, ORDER, Rule,
};
use law::neighbor::Direction;

fn rows() -> impl Iterator<Item = (usize, Vec<&'static str>)> {
    include_str!("data/fluid_flow.tsv")
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.starts_with('#') && !line.trim().is_empty())
        .map(|(line, row)| (line + 1, row.split('\t').collect()))
}

fn kind(name: &str) -> FlowKind {
    match name {
        "w" => FlowKind::Water,
        "l" => FlowKind::Lava { fast: false },
        "lf" => FlowKind::Lava { fast: true },
        other => panic!("unknown kind {other}"),
    }
}

fn on(flag: &str) -> bool {
    match flag {
        "0" => false,
        "1" => true,
        other => panic!("unknown flag {other}"),
    }
}

/// The level as one integer: `amount | falling << 8 | source << 9`. A bit pattern, so comparing two
/// levels compares every field and nothing is compared with a tolerance.
fn bits(level: Amount) -> u16 {
    u16::from(level.amount) | (u16::from(level.falling) << 8) | (u16::from(level.source) << 9)
}

/// A written level, read from the table: `8`, `8s` (a source), `8f` (falling), `-` (nothing).
fn level_of(text: &str) -> Option<Amount> {
    if text == "-" {
        return None;
    }
    let (number, source, falling) = match text.strip_suffix('s') {
        Some(number) => (number, true, false),
        None => match text.strip_suffix('f') {
            Some(number) => (number, false, true),
            None => (text, false, false),
        },
    };
    Some(Amount { amount: number.parse().expect("level"), falling, source })
}

fn written(level: Amount) -> String {
    if level.amount == 0 {
        return "-".to_owned();
    }
    shown(Some(level))
}

fn shown(level: Option<Amount>) -> String {
    match level {
        None => "-".to_owned(),
        Some(level) => match (level.source, level.falling) {
            (true, _) => format!("{}s", level.amount),
            (false, true) => format!("{}f", level.amount),
            (false, false) => level.amount.to_string(),
        },
    }
}

#[test]
fn level_rows() {
    let mut seen = 0;
    for (line, f) in rows().filter(|(_, f)| f[0] == "level") {
        assert_eq!(f.len(), 11, "line {line}");
        seen += 1;
        let kind = kind(f[1]);
        // The decrement the row exercises is the kind's own: a table row cannot say `w` and drop 2.
        assert_eq!(kind.drop_off().to_string(), f[3], "line {line}: the kind's drop_off");
        let got = get_new_liquid(kind, f[2].parse().expect("from"), f[4].parse().expect("sources"),
            on(f[5]), on(f[6]), on(f[7]));
        let want = level_of(f[9]);
        assert_eq!(written(got), f[9], "line {line}: {f:?}");
        assert_eq!(bits(got), want.map(bits).unwrap_or(0), "line {line}: the level's bits");
    }
    assert_eq!(seen, 19, "the level crossings");
}

#[test]
fn side_rows() {
    let mut seen = 0;
    for (line, f) in rows().filter(|(_, f)| f[0] == "side") {
        assert_eq!(f.len(), 11, "line {line}");
        seen += 1;
        let kind = kind(f[1]);
        assert_eq!(kind.drop_off().to_string(), f[3], "line {line}: the kind's drop_off");
        let cell = Amount { amount: f[2].parse().expect("amount"), falling: on(f[8]), source: false };
        let got = side_amount(cell, kind);
        assert_eq!(shown(got), f[9], "line {line}: {f:?}");
        assert_eq!(got.map(bits).unwrap_or(0), level_of(f[9]).map(bits).unwrap_or(0), "line {line}");
    }
    assert_eq!(seen, 4, "the side crossings");
}

#[test]
fn spread_rows() {
    let mut seen = 0;
    for (line, f) in rows().filter(|(_, f)| f[0] == "spread") {
        assert_eq!(f.len(), 11, "line {line}");
        seen += 1;
        // `conv` is the cell's own source-ness, `fed` the downhill, `solid` the hole below it.
        let spreads = spreads_to_sides(on(f[6]), on(f[5]), on(f[7]), f[4].parse().expect("sources"));
        assert_eq!(u8::from(spreads).to_string(), f[9], "line {line}: {f:?}");
    }
    assert_eq!(seen, 5, "the spread gate's crossings");
}

/// The four rules the old families carried: one assertion per branch, no transcript.
#[test]
fn the_rules_the_table_does_not_carry() {
    // `LiquidBlock.shouldSpreadLiquid`: a source makes obsidian, a flow makes cobblestone, and the
    // flag is `conversion == None`.
    assert_eq!(should_spread_liquid(true, true, true, false, false), (LavaContact::Obsidian, false));
    assert_eq!(should_spread_liquid(true, false, true, false, false), (LavaContact::Cobblestone, false));
    assert_eq!(should_spread_liquid(true, true, false, true, true), (LavaContact::Basalt, false));
    assert_eq!(should_spread_liquid(false, true, true, false, false), (LavaContact::None, true));

    // `spreadTo`: the four shapes of one write.
    let cell = |block, fluid_is_water, block_is_liquid| TargetCell {
        block, fluid_is_water, block_is_liquid, new_legacy_level: 0,
    };
    assert_eq!(spread_write(true, Direction::Down, cell(TargetBlock::Air, true, true)), SpreadWrite::Stone);
    assert_eq!(spread_write(true, Direction::Down, cell(TargetBlock::Air, true, false)), SpreadWrite::FizzOnly);
    assert_eq!(spread_write(false, Direction::North, cell(TargetBlock::Container, false, false)), SpreadWrite::PlaceLiquid);
    assert_eq!(spread_write(false, Direction::North, cell(TargetBlock::Air, false, false)),
        SpreadWrite::ReplaceFluid { legacy_level: 0 });

    // `SimpleWaterloggedBlock.canPlaceLiquid`: only a water source takes a container.
    assert!(waterlogs(FlowKind::Water, Amount::WATER_SOURCE));
    assert!(!waterlogs(FlowKind::Water, Amount { amount: 7, falling: false, source: false }));
    assert!(!waterlogs(FlowKind::Lava { fast: false }, Amount::WATER_SOURCE));
    assert!(can_waterlog_container(true));

    // `getSpread`: the nearest hole wins and nothing outside the kind's radius is reported.
    let open = |_x: i32, _z: i32| true;
    let (mask, distance) = compute_spread_directions(FlowKind::Water, (0, 0), open, |x, z| (x, z) == (0, 1), |_| true);
    assert_eq!(mask, 0b0100, "the hole is due south");
    assert_eq!(distance, 0, "an adjacent hole is distance 0");
    let (_, far) = compute_spread_directions(FlowKind::Lava { fast: false }, (0, 0), open, |x, z| (x, z) == (0, 9), |_| true);
    assert_eq!(far, NO_HOLE, "lava's radius is 2, so a hole at 9 is no hole");
}

/// One turn: the contact rule ends it, and the downhill presence tightens the outward gate.
#[test]
fn a_turn_reads_its_rules_in_order() {
    let lava_source = Amount { amount: 8, falling: false, source: true };
    let beside_water = Around {
        water_touches: true,
        down_is_hole: true,
        sides: 0b1111,
        converts: true,
        ..Around::default()
    };
    let turn = relax(FlowKind::Lava { fast: false }, lava_source, beside_water);
    assert_eq!(turn.contact, Some(LavaContact::Obsidian));
    assert_eq!(turn.level, Level::Keeps, "a contact ends the turn: nothing settles");
    assert_eq!(turn.down, None, "and nothing flows");
    assert_eq!(turn.outward, None);

    // A water source with fluid downhill may spread sideways only with three source neighbours.
    let mut around = Around {
        cell: Neighbours { source_neighbors: 2, ..Neighbours::default() },
        below_takes: true,
        below: Neighbours { strongest_side: 8, ..Neighbours::default() },
        down_is_hole: false,
        sides: 0b0001,
        ..Around::default()
    };
    let two = relax(FlowKind::Water, Amount::WATER_SOURCE, around);
    assert_eq!(two.down, Some(Amount { amount: 7, falling: false, source: false }), "the cell below takes the decrement");
    assert_eq!(two.outward, None, "two source neighbours is not three");
    around.cell.source_neighbors = 3;
    let three = relax(FlowKind::Water, Amount::WATER_SOURCE, around);
    assert_eq!(three.outward, Some((Amount { amount: 7, falling: false, source: false }, 0b0001)));
}

#[test]
fn the_order_is_the_generator() {
    assert_eq!(ORDER, [Rule::Contact, Rule::Settle, Rule::Down, Rule::Outward]);
}

/// The two lanes that used to carry the level separately: the decrement is one function, and a dry
/// settle is the same `None` the sideways carry uses, read as amount 0 by `sim`.
#[test]
fn one_decrement_two_absences() {
    let flow = |amount| Amount { source: false, amount, falling: false };
    for amount_ in 1..=8u8 {
        assert_eq!(after_drop(flow(amount_), 1), if amount_ > 1 { Some(flow(amount_ - 1)) } else { None });
        assert_eq!(side_amount(flow(amount_), FlowKind::Water), after_drop(flow(amount_), 1));
    }
    assert_eq!(get_new_liquid(FlowKind::Water, 1, 0, false, false, false), Amount::EMPTY);
    assert_eq!(get_new_liquid(FlowKind::Water, 8, 0, false, false, false).amount, 7);
    assert_eq!(get_new_liquid(FlowKind::Water, 0, 2, false, true, true), Amount::WATER_SOURCE);
    assert_eq!(settle(FlowKind::Water, Amount::WATER_SOURCE, Neighbours::default(), true), Level::Keeps);
}

/// The row count of the table this file judges: deleting a row fails the build. N is the table as
/// it stands.
#[test]
fn table_row_counts() {
    assert_eq!(rows().count(), 28, "data/fluid_flow.tsv");
}

/// Data rows: not blank, not a comment.
fn rows_of(text: &str) -> usize {
    text.lines().filter(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty()).count()
}

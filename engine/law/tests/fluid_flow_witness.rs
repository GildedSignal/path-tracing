//! The fluid relaxation's witnesses: one family per rule of `fluid_flow::ORDER`, then whole turns.
//!
//! Every row is state in -> state out at the rule's boundary. The rules are transcribed from the
//! decompiled bytecode ranges cited in `fluid_flow.rs`; the coupled run that judges them as a whole
//! is `world_sim.tsv` (B_FLUID), which reads the same arithmetic through `sim`.
#[path = "support/walk.rs"]
mod walk;


use law::fluid::{Amount, FlowKind, LavaContact, SpreadWrite, TargetBlock, TargetCell};
use law::fluid_flow::{
    after_drop, can_waterlog_container, compute_spread_directions, relax, relax_level, settle_amount,
    settle, should_spread_liquid, side_amount, spread_write, spreads_to_sides, waterlogs, Around,
    Level, Neighbours, Turn, NO_HOLE, ORDER, Rule,
};
use law::neighbor::Direction;

fn rows() -> impl Iterator<Item = (usize, Vec<&'static str>)> {
    walk::rows!("data/fluid_flow.tsv", kinds).into_iter().map(|row| (row.line(), row.fields().to_vec()))
}

fn family<'a>(fields: &[&'a str]) -> &'a str { fields[0] }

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

fn amount(text: &str) -> Amount {
    let parts: Vec<u8> = text.split(':').map(|p| p.parse().expect("amount part")).collect();
    assert_eq!(parts.len(), 3, "amount {text}");
    Amount { source: parts[0] == 1, amount: parts[1], falling: parts[2] == 1 }
}

fn level_name(level: Level) -> String {
    match level {
        Level::Keeps => "keep".to_owned(),
        Level::Dries => "dries".to_owned(),
        Level::Takes(taken) if taken.source => "src".to_owned(),
        Level::Takes(taken) if taken.falling => "fall".to_owned(),
        Level::Takes(taken) => taken.amount.to_string(),
    }
}

fn write_name(write: SpreadWrite) -> &'static str {
    match write {
        SpreadWrite::PlaceLiquid => "liquid",
        SpreadWrite::ReplaceFluid { .. } => "replace",
        SpreadWrite::Stone => "stone",
        SpreadWrite::FizzOnly => "fizz",
    }
}

fn contact_name(conversion: LavaContact) -> &'static str {
    match conversion {
        LavaContact::None => "none",
        LavaContact::Cobblestone => "cobblestone",
        LavaContact::Obsidian => "obsidian",
        LavaContact::Basalt => "basalt",
    }
}

fn direction(name: &str) -> Direction {
    match name {
        "down" => Direction::Down,
        "side" => Direction::East,
        other => panic!("unknown direction {other}"),
    }
}

fn target(name: &str) -> TargetBlock {
    match name {
        "air" => TargetBlock::Air,
        "container" => TargetBlock::Container,
        "solid" => TargetBlock::Solid,
        "destroyable" => TargetBlock::Destroyable,
        other => panic!("unknown target {other}"),
    }
}

fn carried(text: &str) -> Option<Amount> {
    if text == "-" { None } else { Some(amount(text)) }
}

/// A written level prints as its bare amount: a write is never a source and never falling.
fn bare_amount(text: &str) -> Option<Amount> {
    if text == "-" {
        return None;
    }
    let count: u8 = text.parse().expect("written amount");
    Some(Amount { source: false, amount: count, falling: false })
}

fn level_of(text: &str) -> String {
    match text {
        "keep" | "dries" | "src" | "fall" => text.to_owned(),
        number => {
            let value: u8 = number.parse().expect("level");
            value.to_string()
        }
    }
}

/// A 5x5 grid as `passable` and `hole` closures, with the origin wherever `@` sits.
fn grid(text: &str) -> ((i32, i32), Vec<char>) {
    let lines: Vec<&str> = text.split('/').collect();
    assert_eq!(lines.len(), 5, "grid rows {text}");
    let mut cells = Vec::new();
    let mut origin = (0, 0);
    for (z, line) in lines.iter().enumerate() {
        assert_eq!(line.chars().count(), 5, "grid row {line}");
        for (x, cell) in line.chars().enumerate() {
            if cell == '@' {
                origin = (x as i32, z as i32);
            }
            cells.push(cell);
        }
    }
    (origin, cells)
}

fn at(origin: (i32, i32), cells: &[char], x: i32, z: i32) -> Option<char> {
    let (gx, gz) = (x + origin.0, z + origin.1);
    if !(0..5).contains(&gx) || !(0..5).contains(&gz) {
        return None;
    }
    Some(cells[(gz * 5 + gx) as usize])
}

fn bit(direction: Direction) -> u8 {
    let index = Direction::HORIZONTAL.iter().position(|d| *d == direction).expect("horizontal");
    1 << index
}

#[test]
fn settle_rows() {
    for (line, fields) in rows().filter(|(_, f)| family(f) == "SETTLE") {
        assert_eq!(fields.len(), 9, "line {line}");
        let around = Neighbours {
            fed_from_above: on(fields[6]),
            source_neighbors: fields[3].parse().expect("source neighbours"),
            strongest_side: fields[7].parse().expect("strongest side"),
            below_solid_or_same_source: on(fields[5]),
        };
        let cell = Amount { source: on(fields[2]), amount: 8, falling: false };
        let level = settle(kind(fields[1]), cell, around, on(fields[4]));
        assert_eq!(level_name(level), level_of(fields[8]), "line {line}: {fields:?}");
    }
}

#[test]
fn side_rows() {
    for (line, fields) in rows().filter(|(_, f)| family(f) == "SIDE") {
        assert_eq!(fields.len(), 5, "line {line}");
        let cell = Amount { source: false, amount: fields[2].parse().expect("amount"), falling: on(fields[3]) };
        let carried = side_amount(cell, kind(fields[1])).map(|amount| amount.amount.to_string())
            .unwrap_or_else(|| "-".to_owned());
        assert_eq!(carried, fields[4], "line {line}: {fields:?}");
    }
}

#[test]
fn gate_rows() {
    for (line, fields) in rows().filter(|(_, f)| family(f) == "GATE") {
        assert_eq!(fields.len(), 6, "line {line}");
        let spreads = spreads_to_sides(on(fields[1]), on(fields[2]), on(fields[3]),
            fields[4].parse().expect("source neighbours"));
        assert_eq!(spreads, on(fields[5]), "line {line}: {fields:?}");
    }
}

#[test]
fn the_one_form_of_a_bounded_level() {
    for (line, fields) in rows().filter(|(_, f)| family(f) == "RELAX") {
        assert_eq!(fields.len(), 5, "line {line}");
        let value: u8 = fields[1].parse().expect("value");
        let decay: u8 = fields[2].parse().expect("decay");
        let cap: u8 = fields[3].parse().expect("cap");
        let expected: u8 = fields[4].parse().expect("relaxed");
        assert_eq!(relax_level(value, decay, cap), expected, "line {line}: {fields:?}");
    }
}

#[test]
fn a_hole_is_the_priority_and_replace_filters_after() {
    for (line, fields) in rows().filter(|(_, f)| family(f) == "MASK") {
        assert_eq!(fields.len(), 6, "line {line}");
        let (origin, cells) = grid(fields[2]);
        let passable = |x: i32, z: i32| matches!(at(origin, &cells, x, z), Some(cell) if cell != '#');
        let hole = |x: i32, z: i32| matches!(at(origin, &cells, x, z), Some('o'));
        let replace: u8 = fields[3].parse().expect("replace bits");
        let (mask, distance) = compute_spread_directions(kind(fields[1]), (0, 0), passable, hole,
            |direction| replace & bit(direction) != 0);
        assert_eq!(mask, fields[4].parse::<u8>().expect("mask"), "line {line} mask: {fields:?}");
        assert_eq!(distance, fields[5].parse::<u16>().expect("distance"), "line {line} distance: {fields:?}");
        assert!(distance == NO_HOLE || distance <= kind(fields[1]).slope_find_distance() as u16,
            "line {line}: a found hole is inside the kind's radius, {distance}");
    }
}

#[test]
fn the_write_takes_its_shape_from_the_target() {
    for (line, fields) in rows().filter(|(_, f)| family(f) == "SHAPE") {
        assert_eq!(fields.len(), 7, "line {line}");
        let cell = TargetCell {
            block: target(fields[3]),
            fluid_is_water: on(fields[4]),
            block_is_liquid: on(fields[5]),
            new_legacy_level: 0,
        };
        let write = spread_write(on(fields[1]), direction(fields[2]), cell);
        assert_eq!(write_name(write), fields[6], "line {line}: {fields:?}");
    }
}

#[test]
fn only_a_water_source_waterlogs() {
    for (line, fields) in rows().filter(|(_, f)| family(f) == "WATERLOG") {
        assert_eq!(fields.len(), 5, "line {line}");
        let cell = Amount { source: on(fields[2]), amount: fields[3].parse().expect("amount"), falling: false };
        let takes = waterlogs(kind(fields[1]), cell);
        assert_eq!(takes, on(fields[4]), "line {line}: {fields:?}");
        // `sim` hands the conjunction in; the adapter must agree with the rule.
        assert_eq!(can_waterlog_container(takes), takes, "line {line}");
    }
}

#[test]
fn lava_meets_water_once() {
    for (line, fields) in rows().filter(|(_, f)| family(f) == "CONTACT") {
        assert_eq!(fields.len(), 8, "line {line}");
        let (conversion, ticks) = should_spread_liquid(on(fields[1]), on(fields[2]), on(fields[3]),
            on(fields[4]), on(fields[5]));
        assert_eq!((contact_name(conversion), ticks), (fields[6], on(fields[7])),
            "line {line}: the conversion and the flag are one rule");
    }
}

#[test]
fn one_turn_in_order() {
    for (line, fields) in rows().filter(|(_, f)| family(f) == "TURN") {
        assert_eq!(fields.len(), 24, "line {line}");
        let sides_strongest: Vec<u8> = fields[18].split(',').map(|v| v.parse().expect("side strongest")).collect();
        assert_eq!(sides_strongest.len(), 4, "line {line}");
        let sides_take: u8 = fields[19].parse().expect("sides take");
        let side = [Neighbours { strongest_side: sides_strongest[0], ..Neighbours::default() },
            Neighbours { strongest_side: sides_strongest[1], ..Neighbours::default() },
            Neighbours { strongest_side: sides_strongest[2], ..Neighbours::default() },
            Neighbours { strongest_side: sides_strongest[3], ..Neighbours::default() }];
        let around = Around {
            cell: Neighbours {
                fed_from_above: on(fields[3]),
                source_neighbors: fields[4].parse().expect("source neighbours"),
                strongest_side: fields[5].parse().expect("strongest side"),
                below_solid_or_same_source: on(fields[6]),
            },
            below: Neighbours {
                fed_from_above: on(fields[7]),
                source_neighbors: fields[8].parse().expect("below source neighbours"),
                strongest_side: fields[9].parse().expect("below strongest side"),
                below_solid_or_same_source: on(fields[10]),
            },
            side,
            side_takes: [0, 1, 2, 3].map(|i| sides_take & (1 << i) != 0),
            below_takes: on(fields[11]),
            down_is_hole: on(fields[12]),
            sides: fields[13].parse().expect("sides"),
            converts: on(fields[14]),
            water_touches: on(fields[15]),
            soul_soil_below: on(fields[16]),
            blue_ice_touches: on(fields[17]),
        };
        let outward_rows: Vec<&str> = fields[23].split(',').collect();
        assert_eq!(outward_rows.len(), 4, "line {line}");
        let turn = relax(kind(fields[1]), amount(fields[2]), around);
        let expected = Turn {
            contact: if fields[20] == "none" { None } else {
                Some(match fields[20] {
                    "obsidian" => LavaContact::Obsidian,
                    "cobblestone" => LavaContact::Cobblestone,
                    "basalt" => LavaContact::Basalt,
                    other => panic!("contact {other} on line {line}"),
                })
            },
            level: match fields[21] {
                "keep" => Level::Keeps,
                "dries" => Level::Dries,
                "src" => Level::Takes(Amount::WATER_SOURCE),
                "fall" => Level::Takes(Amount { source: false, amount: 8, falling: true }),
                number => Level::Takes(Amount { source: false, amount: number.parse().expect("level"), falling: false }),
            },
            down: carried(fields[22]),
            outward: [0, 1, 2, 3].map(|i| bare_amount(outward_rows[i])),
        };
        assert_eq!(turn, expected, "line {line}: {fields:?}");
    }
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
    let side = |strongest| Neighbours { strongest_side: strongest, ..Default::default() };
    assert_eq!(settle_amount(FlowKind::Water, side(1), false), None);
    assert_eq!(settle_amount(FlowKind::Water, side(8), false).map(|a| a.amount), Some(7));
    let two_sources = Neighbours { source_neighbors: 2, below_solid_or_same_source: true, ..Default::default() };
    assert_eq!(settle_amount(FlowKind::Water, two_sources, true), Some(Amount::WATER_SOURCE));
}

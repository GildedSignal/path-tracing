//! The container witness: one row per observation of how a place hands one item over.
//!
//! Every row comes from `tests/data/containers.tsv` with its provenance — `jar:` (the constant or
//! method body read out of `server-26.2.jar` with `javap`) or `derived:` (a rule already in this
//! crate, named file:line). The code here only replays the observation; it asserts nothing the
//! table does not state.
//!
//! Slots are written `item:count:max[+damage]`, `-` for an empty slot; a receiver's filter is one
//! token per seat: `*` admits any item, `-` none, `N` only item `N`.

use law::containers::{donors, due, fires, hand_over, receiver_rate, uniform_pivot, Place, Pivot, BARREL, CHEST, DISPENSER, DROPPER, HOPPER};
use law::items::{SlotStack, Stock};
use law::math::JavaRandom;

fn slot(token: &str) -> SlotStack {
    if token == "-" {
        return SlotStack::default();
    }
    let (body, damage) = match token.split_once('+') {
        Some((body, wear)) => (body, wear.parse::<i32>().unwrap()),
        None => (token, 0),
    };
    let parts: Vec<i32> = body.split(':').map(|part| part.parse().unwrap()).collect();
    // The damage band's top is the item's own MAX_DAMAGE, which this table does not carry: only the
    // amount is read here, to show a worn item carries its wear across.
    SlotStack {
        item: parts[0] as u32,
        stock: Stock::new(parts[1], 0, parts[2]),
        damage: Stock::new(damage, 0, i32::MAX),
    }
}

fn slot_list(field: &str) -> Vec<SlotStack> {
    field.split(',').map(slot).collect()
}

fn show_one(seat: &SlotStack) -> String {
    if seat.stock.empty() {
        return "-".to_string();
    }
    let wear = if seat.damage.amount > 0 { format!("+{}", seat.damage.amount) } else { String::new() };
    format!("{}:{}:{}{}", seat.item, seat.stock.amount, seat.stock.hi, wear)
}

fn show(seats: &[SlotStack]) -> String {
    seats.iter().map(show_one).collect::<Vec<_>>().join(",")
}

fn place(name: &str) -> Place {
    match name {
        "chest" => CHEST,
        "barrel" => BARREL,
        "hopper" => HOPPER,
        "dropper" => DROPPER,
        "dispenser" => DISPENSER,
        other => panic!("no place named {other}"),
    }
}

fn maybe(field: &str) -> Option<i32> {
    if field == "none" { None } else { Some(field.parse().unwrap()) }
}

#[test]
fn containers_hand_over_one_item() {
    let mut count = 0usize;
    for (line, row) in include_str!("data/containers.tsv").lines().enumerate() {
        if row.is_empty() || row.starts_with('#') {
            continue;
        }
        let c: Vec<&str> = row.split('\t').collect();
        let (kind, provenance) = (c[0], c[1]);
        let at = format!("row {} {kind} {provenance}", line + 1);
        assert!(
            provenance.starts_with("jar:") || provenance.starts_with("derived:"),
            "{at}: a row states its provenance"
        );
        count += 1;
        match kind {
            "PLACE" => {
                let want = Place {
                    slots: c[3].parse().unwrap(),
                    pivot: if c[4] == "uniform" { Pivot::Uniform } else { Pivot::First },
                    rate: maybe(c[5]),
                    to_world: c[6] == "1",
                };
                assert_eq!(place(c[2]), want, "{at}");
            }
            "DONORS" => {
                let picked: i32 = c[3].parse().unwrap();
                let got: Vec<String> = donors(place(c[2]), picked).map(|at| at.to_string()).collect();
                let got = if got.is_empty() { "-".to_string() } else { got.join(",") };
                assert_eq!(got, c[4], "{at}: the slots it gives from");
            }
            "RATE" => {
                let (mut left, rate) = (c[2].parse::<i32>().unwrap(), c[3].parse::<i32>().unwrap());
                let mut fired = Vec::new();
                for (tick, moves) in c[4].chars().enumerate() {
                    if fires(&mut left, rate, || moves == '1') {
                        fired.push((tick + 1).to_string());
                    }
                }
                let fired = if fired.is_empty() { "none".to_string() } else { fired.join(",") };
                assert_eq!(fired, c[5], "{at}: the ticks it was released");
                assert_eq!(left, c[6].parse::<i32>().unwrap(), "{at}: the counter it rests at");
            }
            "CHAIN" => {
                let got = receiver_rate(c[2] == "1", c[3].parse().unwrap(), c[4].parse().unwrap(), c[5].parse().unwrap());
                assert_eq!(got, maybe(c[6]), "{at}");
            }
            "HAND" => {
                let (mut from, mut to) = (slot_list(c[2]), slot_list(c[3]));
                let filter: Vec<&str> = c[4].split(',').collect();
                let donors: Vec<usize> = c[5].split(',').map(|d| d.parse().unwrap()).collect();
                let admits = |seat: usize, item: &SlotStack| match filter[if filter.len() == 1 { 0 } else { seat }] {
                    "*" => true,
                    "-" => false,
                    only => item.item == only.parse::<u32>().unwrap(),
                };
                let gave = hand_over(&mut from, donors.into_iter(), &mut to, admits);
                let want = if c[6] == "none" { None } else { Some(c[6].parse::<usize>().unwrap()) };
                assert_eq!(gave, want, "{at}: the slot that gave");
                assert_eq!(show(&from), c[7], "{at}: the giver");
                assert_eq!(show(&to), c[8], "{at}: the receiver");
            }
            "PIVOT" => {
                let seats = slot_list(c[2]);
                let want = c[4].parse::<i32>().unwrap();
                if let Some(seed) = c[3].strip_prefix("rng:") {
                    // The jar's own draw: one nextInt(j++) per filled seat, j from 1 (reservoir).
                    let mut rng = JavaRandom::new(seed.parse().unwrap());
                    let filled = seats.iter().filter(|seat| !seat.stock.empty()).count();
                    let mut asked = 0usize;
                    let picked = uniform_pivot(&seats, |bound| {
                        asked += 1;
                        assert_eq!(bound, asked as i32, "{at}: draw {asked} asks bound {bound}");
                        rng.next_int(bound)
                    });
                    assert_eq!(asked, filled, "{at}: one draw per filled seat");
                    assert_eq!(picked, want, "{at}: the slot the stream picks");
                } else {
                    let draws: Vec<(i32, i32)> = if c[3] == "-" {
                        Vec::new()
                    } else {
                        c[3].split(',')
                            .map(|draw| {
                                let (bound, result) = draw.split_once(':').unwrap();
                                (bound.parse().unwrap(), result.parse().unwrap())
                            })
                            .collect()
                    };
                    let mut asked = 0usize;
                    let picked = uniform_pivot(&seats, |bound| {
                        assert_eq!(bound, draws[asked].0, "{at}: draw {asked} asks bound {bound}");
                        asked += 1;
                        draws[asked - 1].1
                    });
                    assert_eq!(asked, draws.len(), "{at}: draws asked for");
                    assert_eq!(picked, want, "{at}: the slot it hands from");
                }
            }
            // One periodic release: did the limb fire `period` ticks after the last move, or on the
            // very next tick because it did not move? `RATE` walks a whole string; this is one step.
            "RELEASE" => {
                let got = due(c[2].parse().unwrap(), c[3] == "1", c[4].parse().unwrap());
                assert_eq!(got, c[5].parse::<i64>().unwrap(), "{at}: the tick it is due");
            }
            // A bounded draw, repeated: the whole sequence must match, not just its shape.
            "DRAW" => {
                let mut rng = JavaRandom::new(c[2].parse().unwrap());
                let bound: i32 = c[3].parse().unwrap();
                let want: Vec<String> = c[4].split(',').map(String::from).collect();
                let got: Vec<String> = want.iter().map(|_| rng.next_int(bound).to_string()).collect();
                assert_eq!(got.join(","), c[4], "{at}: nextInt({bound}) from the seed");
            }
            // A bounded draw shares the one stream with every other draw: an unbounded float or
            // double between two bounded draws must not shift them.
            "MIXED" => {
                let mut rng = JavaRandom::new(c[2].parse().unwrap());
                let want: Vec<&str> = c[3].split(',').collect();
                assert_eq!(want.len(), 5, "{at}: three draws and two raw bit patterns");
                assert_eq!(rng.next_int(3).to_string(), want[0], "{at}: nextInt(3)");
                assert_eq!(format!("{:x}", rng.next_float().to_bits()), want[1], "{at}: nextFloat bits");
                assert_eq!(rng.next_int(9).to_string(), want[2], "{at}: nextInt(9)");
                assert_eq!(format!("{:x}", rng.next_double().to_bits()), want[3], "{at}: nextDouble bits");
                assert_eq!(rng.next_int(64).to_string(), want[4], "{at}: nextInt(64) after the shift");
            }
            other => panic!("{at}: unknown row kind {other}"),
        }
    }
    assert_eq!(count, 49, "every row of the table is an observation");
}

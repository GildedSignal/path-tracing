//! The container witness: one row per observation of how a place hands one item over.
//!
//! Every row comes from `tests/data/containers.tsv` with its provenance — `jar:` (the constant or
//! method body read out of `server-26.2.jar` with `javap`) or `derived:` (a rule already in this
//! crate, named file:line). The code here only replays the observation; it asserts nothing the
//! table does not state.
//!
//! Slots are written `item:count:max[+damage]`, `-` for an empty slot; a receiver's filter is one
//! token per seat: `*` admits any item, `-` none, `N` only item `N`.
#[path = "support/walk.rs"]
mod walk;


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
    let table = walk::rows!("data/containers.tsv", kinds).names(&["kind", "provenance", "place", "a", "b", "c", "d", "e", "f"]);
    for row in table.rows().iter() {
        let f = row.fields();
        let (kind, provenance) = (row.text("kind"), row.text("provenance"));
        let at = format!("{row} {kind} {provenance}");
        assert!(
            provenance.starts_with("jar:") || provenance.starts_with("derived:"),
            "{at}: a row states its provenance"
        );
        count += 1;
        match kind {
            "PLACE" => {
                let want = Place {
                    slots: f[3].parse().unwrap(),
                    pivot: if f[4] == "uniform" { Pivot::Uniform } else { Pivot::First },
                    rate: maybe(f[5]),
                    to_world: f[6] == "1",
                };
                assert_eq!(place(f[2]), want, "{at}");
            }
            "DONORS" => {
                let picked: i32 = f[3].parse().unwrap();
                let got: Vec<String> = donors(place(f[2]), picked).map(|at| at.to_string()).collect();
                let got = if got.is_empty() { "-".to_string() } else { got.join(",") };
                assert_eq!(got, f[4], "{at}: the slots it gives from");
            }
            "RATE" => {
                let (mut left, rate) = (f[2].parse::<i32>().unwrap(), f[3].parse::<i32>().unwrap());
                let mut fired = Vec::new();
                for (tick, moves) in f[4].chars().enumerate() {
                    if fires(&mut left, rate, || moves == '1') {
                        fired.push((tick + 1).to_string());
                    }
                }
                let fired = if fired.is_empty() { "none".to_string() } else { fired.join(",") };
                assert_eq!(fired, f[5], "{at}: the ticks it was released");
                assert_eq!(left, f[6].parse::<i32>().unwrap(), "{at}: the counter it rests at");
            }
            "CHAIN" => {
                let got = receiver_rate(f[2] == "1", f[3].parse().unwrap(), f[4].parse().unwrap(), f[5].parse().unwrap());
                assert_eq!(got, maybe(f[6]), "{at}");
            }
            "HAND" => {
                let (mut from, mut to) = (slot_list(f[2]), slot_list(f[3]));
                let filter: Vec<&str> = f[4].split(',').collect();
                let donors: Vec<usize> = f[5].split(',').map(|d| d.parse().unwrap()).collect();
                let admits = |seat: usize, item: &SlotStack| match filter[if filter.len() == 1 { 0 } else { seat }] {
                    "*" => true,
                    "-" => false,
                    only => item.item == only.parse::<u32>().unwrap(),
                };
                let gave = hand_over(&mut from, donors.into_iter(), &mut to, admits);
                let want = if f[6] == "none" { None } else { Some(f[6].parse::<usize>().unwrap()) };
                assert_eq!(gave, want, "{at}: the slot that gave");
                assert_eq!(show(&from), f[7], "{at}: the giver");
                assert_eq!(show(&to), f[8], "{at}: the receiver");
            }
            "PIVOT" => {
                let seats = slot_list(f[2]);
                let want = f[4].parse::<i32>().unwrap();
                if let Some(seed) = f[3].strip_prefix("rng:") {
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
                    let draws: Vec<(i32, i32)> = if f[3] == "-" {
                        Vec::new()
                    } else {
                        f[3].split(',')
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
                let got = due(f[2].parse().unwrap(), f[3] == "1", f[4].parse().unwrap());
                assert_eq!(got, f[5].parse::<i64>().unwrap(), "{at}: the tick it is due");
            }
            // A bounded draw, repeated: the whole sequence must match, not just its shape.
            "DRAW" => {
                let mut rng = JavaRandom::new(f[2].parse().unwrap());
                let bound: i32 = f[3].parse().unwrap();
                let want: Vec<String> = f[4].split(',').map(String::from).collect();
                let got: Vec<String> = want.iter().map(|_| rng.next_int(bound).to_string()).collect();
                assert_eq!(got.join(","), f[4], "{at}: nextInt({bound}) from the seed");
            }
            // A bounded draw shares the one stream with every other draw: an unbounded float or
            // double between two bounded draws must not shift them.
            "MIXED" => {
                let mut rng = JavaRandom::new(f[2].parse().unwrap());
                let want: Vec<&str> = f[3].split(',').collect();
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

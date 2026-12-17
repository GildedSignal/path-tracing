//! The container witness: one row per observation of how a place hands one item over, and of what
//! the place does while nobody is looking.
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


use law::block_hooks::ShulkerAnimationStatus;
use law::containers::{book_tick, bottles_changed, donors, due, editor_dropped, fires, hand_over, lid_pitch, lid_status, own_signal, receiver_rate, set_item, song_signal, song_tick, through, uniform_pivot, Beat, Body, Brew, Face, Place, Pivot, Side, Stream, Text, Viewer, BARREL, BREWING_STAND, CHEST, DISPENSER, DROPPER, ENCHANTING_TABLE, HANGING_SIGN, HANGING_SIGN_TEXT, HOPPER, JUKEBOX, SHULKER_BOX, SIGN, SIGN_TEXT};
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

fn body(name: &str) -> Body {
    match name {
        "brewing_stand" => BREWING_STAND,
        "shulker_box" => SHULKER_BOX,
        "jukebox" => JUKEBOX,
        "sign" => SIGN,
        "hanging_sign" => HANGING_SIGN,
        "enchanting_table" => ENCHANTING_TABLE,
        other => panic!("no body named {other}"),
    }
}

fn side(name: &str) -> Side {
    match name {
        "client" => Side::Client,
        "server" => Side::Server,
        "both" => Side::Both,
        other => panic!("no side named {other}"),
    }
}

fn stream(name: &str) -> Stream {
    match name {
        "none" => Stream::None,
        "level" => Stream::Level,
        "own" => Stream::Own,
        other => panic!("no stream named {other}"),
    }
}

fn text(name: &str) -> Text {
    match name {
        "sign" => SIGN_TEXT,
        "hanging_sign" => HANGING_SIGN_TEXT,
        other => panic!("no text named {other}"),
    }
}

/// `000` — one bottle bit per seat, in seat order.
fn bits(field: &str) -> [bool; 3] {
    let mut out = [false; 3];
    for (bit, written) in out.iter_mut().zip(field.chars()) { *bit = written == '1'; }
    out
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
            // A place's body: its seats, the side that ticks it, and the stream its draws come from.
            "BODY" => {
                let want = Body { seats: f[3].parse().unwrap(), side: side(f[4]), stream: stream(f[5]) };
                assert_eq!(body(f[2]), want, "{at}: the body it is");
            }
            // A face is the seats a neighbour reads, and only the brewing stand names three.
            "FACE" => {
                assert_eq!(f[2], "brewing_stand", "{at}: the place whose faces these are");
                for (named, column) in [(Face::Up, 3usize), (Face::Down, 4), (Face::Side, 5)] {
                    let got: Vec<String> = through(named).iter().map(|seat| seat.to_string()).collect();
                    assert_eq!(got.join(","), f[column], "{at}: the seats one face names");
                }
            }
            "TEXT" => {
                let want = Text { line_width: f[3].parse().unwrap(), line_height: f[4].parse().unwrap() };
                assert_eq!(text(f[2]), want, "{at}: the metrics it wraps at");
            }
            // One tick of the stand. `flags` is three places: brewable `b`, the ingredient slot
            // holding `s` the item the brew started with or `x` another, and a fuel item `f`.
            "BREW" => {
                let flags: Vec<char> = f[4].chars().collect();
                assert_eq!(flags.len(), 3, "{at}: three flags");
                let slot = match flags[1] {
                    's' => Some(1),
                    'x' => Some(2),
                    '-' => None,
                    other => panic!("{at}: no slot flag {other}"),
                };
                let mut brew = Brew { time: f[2].parse().unwrap(), fuel: f[3].parse().unwrap(), ingredient: Some(1) };
                let mut brewed = Vec::new();
                for tick in 1..=f[5].parse::<usize>().unwrap() {
                    if brew.tick(flags[2] == 'f', flags[0] == 'b', slot) { brewed.push(tick.to_string()); }
                }
                let brewed = if brewed.is_empty() { "none".to_string() } else { brewed.join(",") };
                assert_eq!(brewed, f[6], "{at}: the ticks it brewed");
                assert_eq!(brew.time, f[7].parse::<i32>().unwrap(), "{at}: the ticks left in the brew");
                assert_eq!(brew.fuel, f[8].parse::<i32>().unwrap(), "{at}: the charges left");
            }
            // The three `HAS_BOTTLE` bits are written into the state only on the tick they move.
            "BITS" => {
                let mut last = bits(f[2]);
                let seats = slot_list(f[3]);
                let wrote = bottles_changed(&mut last, &seats);
                assert_eq!(if wrote { "1" } else { "0" }, f[4], "{at}: the tick wrote the state");
                let now: Vec<&str> = seats.iter().map(|seat| if seat.stock.empty() { "0" } else { "1" }).collect();
                let after: Vec<&str> = last.iter().map(|bit| if *bit { "1" } else { "0" }).collect();
                assert_eq!(now.join(""), after.join(""), "{at}: the bits after the tick");
            }
            // Who has the box open: the count the block event carries, and the tick the level's
            // stream was asked for a pitch — with that pitch, as its bits.
            "VIEW" => {
                let mut viewer = Viewer { count: f[3].parse().unwrap() };
                let mut rng = JavaRandom::new(f[2].parse().unwrap());
                let (mut events, mut sounds) = (Vec::new(), Vec::new());
                for (tick, action) in f[4].chars().enumerate() {
                    let view = match action {
                        'o' => viewer.start(),
                        'c' => viewer.stop(),
                        other => panic!("{at}: no view change {other}"),
                    };
                    events.push(view.count.to_string());
                    if view.sound {
                        sounds.push(format!("{}:{:08x}", tick + 1, lid_pitch(rng.next_float()).to_bits()));
                    }
                }
                assert_eq!(events.join(","), f[5], "{at}: the counts the event carried");
                let sounds = if sounds.is_empty() { "none".to_string() } else { sounds.join(",") };
                assert_eq!(sounds, f[6], "{at}: the ticks and pitches the level's stream gave");
                assert_eq!(viewer.count, f[7].parse::<i32>().unwrap(), "{at}: the count it rests at");
            }
            // `triggerEvent`: the count names the lid's animation, and only event `1` is the box's.
            "STATUS" => {
                let named = |name: &str| match name {
                    "opening" => Some(ShulkerAnimationStatus::Opening),
                    "closing" => Some(ShulkerAnimationStatus::Closing),
                    "none" => None,
                    other => panic!("{at}: no animation named {other}"),
                };
                let got = lid_status(f[2].parse().unwrap(), f[3].parse().unwrap());
                assert_eq!(got, named(f[4]), "{at}: the animation the event starts");
            }
            // One song's clock: the call it stopped on, the calls that announced, and where it rests.
            "SONG" => {
                let (mut ticks, length) = (f[2].parse::<i64>().unwrap(), f[3].parse::<i64>().unwrap());
                let mut stopped = None;
                let mut announces = Vec::new();
                for call in 1..=f[4].parse::<usize>().unwrap() {
                    match song_tick(&mut ticks, length) {
                        Beat::Stop => { stopped = Some(call); break; }
                        Beat::Announce => announces.push(call.to_string()),
                        Beat::Idle => {}
                    }
                }
                let stopped = stopped.map_or("none".to_string(), |call| call.to_string());
                let announces = if announces.is_empty() { "none".to_string() } else { announces.join(",") };
                assert_eq!(stopped, f[5], "{at}: the call the song stopped on");
                assert_eq!(announces, f[6], "{at}: the calls it announced on");
                assert_eq!(ticks, f[7].parse::<i64>().unwrap(), "{at}: the clock it rests at");
            }
            // The seat decides both: the record bit the state carries, and whether a song plays.
            "RECORD" => {
                let got = set_item(f[2] == "1", f[3] == "1");
                assert_eq!((got.has, got.plays), (f[4] == "1", f[5] == "1"), "{at}: (record bit, plays)");
            }
            // Two signals from one seat: the block's own while a song is loaded, and the record's.
            "SIGNAL" => {
                let song = if f[3] == "-" { None } else { Some(f[3].parse::<i32>().unwrap()) };
                assert_eq!(own_signal(f[2] == "1"), f[4].parse::<i32>().unwrap(), "{at}: the signal the block gives");
                assert_eq!(song_signal(song), f[5].parse::<i32>().unwrap(), "{at}: the comparator's");
            }
            // A sign's editor is dropped once the eye is reach plus four from the sign's box.
            "EDITOR" => {
                let distance = if f[3] == "none" { None } else { Some(f[3].parse::<f64>().unwrap()) };
                let dropped = editor_dropped(f[2].parse().unwrap(), distance);
                assert_eq!(if dropped { "1" } else { "0" }, f[4], "{at}: the editor was dropped");
            }
            // The book's own stream: every draw it asks, and how far its page turned.
            "BOOK" => {
                let mut open = f[2].parse::<f32>().unwrap();
                let mut rng = JavaRandom::new(f[4].parse().unwrap());
                let (mut draws, mut turned) = (0usize, 0);
                for _ in 0..f[5].parse::<usize>().unwrap() {
                    turned += book_tick(&mut open, f[3] == "1", |bound| {
                        draws += 1;
                        rng.next_int(bound)
                    });
                }
                assert_eq!(turned, f[6].parse::<i32>().unwrap(), "{at}: how far the page turned");
                assert_eq!(draws, f[7].parse::<usize>().unwrap(), "{at}: the draws it asked its own stream for");
            }
            other => panic!("{at}: unknown row kind {other}"),
        }
    }
    assert_eq!(count, 96, "every row of the table is an observation");
}

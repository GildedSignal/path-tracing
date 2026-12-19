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
use law::containers::{absorb, banner_survives, book_shelf_signal, book_tick, bottles_changed, can_respond, catalyst_pulse_clears, chain_fits, copper_connect, donors, dry_pitch, due, editor_dropped, fires, hand_over, hit_slot, hotbar_reaches, hotbar_seat, jukebox_ejects, least_oxidised, lid_pitch, lid_status, note_claims_use, note_sounds, pot_admits, pot_after_insert, pot_cracks, pot_pitch, receiver_rate, relative_hit, section, sensor_click_pitch, set_item, shelf_signal, sign_use, song_signal, song_tick, through, uniform_pivot, warden_reply, Beat, Body, Brew, Copper, Face, Grid, Place, Pivot, Reply, Sensor, SensorPhase, SensorTick, Shriek, Shrieker, Side, SignUse, Soak, Stream, Text, Viewer, BARREL, BOOK_SHELF_GRID, BREWING_STAND, CHEST, DISPENSER, DROPPER, ENCHANTING_TABLE, HANGING_SIGN, HANGING_SIGN_TEXT, HOPPER, JUKEBOX, SENSOR_ACTIVE_TICKS, SENSOR_COOLDOWN_TICKS, SHELF_GRID, SHULKER_BOX, SIGN, SIGN_TEXT, SPONGE_DEPTH, WARNING_MAX};
use law::items::{SlotStack, Stock};
use law::neighbor::Direction;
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
                assert_eq!(law::redstone::own_signal(f[2] == "1"), f[4].parse::<i32>().unwrap(), "{at}: the signal the block gives");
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

// ====================================================================================================
// The mouths below the table: each test pins one block's own rule, with the jar range it came from.
// ====================================================================================================

/// A face's seats, from the click's own block-local point: `ShelfBlock.getHitSlot@0-25`,
/// `getRelativeHitCoordinatesForBlockFace@20-209` and `getSection@0-24`.
#[test]
fn a_shelf_seat_is_the_clicks_own_coordinate() {
    // `getSection`: the step is `16.0f / count` in float, so three sections are 5.333 wide and the
    // last of them is clamped rather than lost.
    assert_eq!([0.0, 0.32, 0.34, 0.66, 0.67, 1.0].map(|f| section(f, 3)), [0, 0, 1, 1, 2, 2]);
    assert_eq!([0.0, 0.49, 0.51, 1.0].map(|f| section(f, 2)), [0, 0, 1, 1]);
    assert_eq!(section(2.0, 3), 2, "a click past the face clamps to the last seat");
    assert_eq!(section(-1.0, 3), 0);

    // The four faces, as the player looking at them reads: `u` rightwards, `v` upwards.
    let at = [0.25, 0.5, 0.4];
    assert_eq!(relative_hit(Direction::North, at), Some((0.75, 0.5)));
    assert_eq!(relative_hit(Direction::South, at), Some((0.25, 0.5)));
    assert_eq!(relative_hit(Direction::West, at), Some((0.4, 0.5)));
    assert_eq!(relative_hit(Direction::East, at), Some((0.6, 0.5)));
    assert_eq!(relative_hit(Direction::Up, at), None, "a shelf has no seats on its lid");
    assert_eq!(relative_hit(Direction::Down, at), None);

    // A shelf of one row of three: the seat is the column.
    let shelf = SHELF_GRID;
    assert_eq!(shelf.seats(), 3);
    let click = |x: f64| hit_slot(shelf, Direction::North, Direction::North, [x, 0.5, 0.0]);
    assert_eq!([0.9, 0.5, 0.1].map(click), [Some(0), Some(1), Some(2)]);
    assert_eq!(hit_slot(shelf, Direction::North, Direction::South, [0.9, 0.5, 0.0]), None, "clicked from behind");

    // A bookshelf of two rows of three: the top row is row zero, and the seat is `column + row * 3`.
    let books = BOOK_SHELF_GRID;
    assert_eq!(Grid { rows: 2, columns: 3 }.seats(), 6);
    let click = |y: f64, z: f64| hit_slot(books, Direction::East, Direction::East, [1.0, y, z]);
    assert_eq!(click(0.9, 0.1), Some(2), "top row, right column");
    assert_eq!(click(0.9, 0.5), Some(1), "top row, middle");
    assert_eq!(click(0.1, 0.1), Some(5), "bottom row, right column");
    assert_eq!(click(0.1, 0.9), Some(3), "bottom row, left column");
}

/// `SideChainPartBlock.canConnect@0-24` and `ShelfBlock.swapHotbar@80-121`: a run of three shelves
/// reads the nine hotbar seats in order, and the bound is the jar's own off-by-one.
#[test]
fn a_shelf_chain_draws_the_hotbar_in_order() {
    assert!(chain_fits(1, 2) && chain_fits(2, 1) && !chain_fits(1, 3) && !chain_fits(0, 1));

    let mut order = Vec::new();
    for at in 0..3 {
        for k in 0..3 {
            order.push(hotbar_seat(3, at, 3, k));
        }
    }
    assert_eq!(order, (0..9).collect::<Vec<i32>>(), "the chain's nine seats are hotbar 0..8");
    assert_eq!(hotbar_seat(1, 0, 3, 0), 6, "a lone shelf sits at the right end of the chain");

    assert!(!hotbar_reaches(-1, 41) && hotbar_reaches(0, 41) && hotbar_reaches(8, 41));
    assert!(hotbar_reaches(41, 41) && !hotbar_reaches(42, 41), "@104-121 reads one past the last seat");
}

/// `ShelfBlock.getAnalogOutputSignal@12-120` and `ChiseledBookShelfBlock.getAnalogOutputSignal@0-40`:
/// two different signals from two different shelves.
#[test]
fn a_shelf_signal_is_a_bit_per_seat() {
    assert_eq!(shelf_signal([false, false, false]), 0);
    assert_eq!(shelf_signal([true, false, false]), 1);
    assert_eq!(shelf_signal([false, true, false]), 2);
    assert_eq!(shelf_signal([false, false, true]), 4);
    assert_eq!(shelf_signal([true, true, true]), 7, "three seats reach seven, never fifteen");

    assert_eq!(book_shelf_signal(-1), 0, "a bookshelf nobody touched says nothing");
    assert_eq!(book_shelf_signal(0), 1);
    assert_eq!(book_shelf_signal(5), 6);
}

/// `DecoratedPotBlock.useItemOn@43-189` and its two cracks: one item at a time, and the volume that
/// count makes.
#[test]
fn a_pot_takes_one_of_the_stack_it_holds() {
    assert!(pot_admits(false, false, true, 0, 64), "an empty pot takes anything, even a bare hand");
    assert!(!pot_admits(true, true, true, 10, 64), "a full pot has no room for a bare hand");
    assert!(pot_admits(true, true, false, 10, 64));
    assert!(!pot_admits(true, false, false, 10, 64), "another item is another pot's");
    assert!(!pot_admits(true, true, false, 64, 64), "a pot at its stack's top is full");

    assert_eq!(pot_after_insert(1, 64), (2, 0.03125));
    assert_eq!(pot_after_insert(0, 16), (1, 0.0625));
    assert_eq!(pot_pitch(0.0).to_bits(), 0x3f33_3333, "0.7f: one item in a stack of 64");
    assert_eq!(pot_pitch(1.0).to_bits(), 0x3f99_999a, "0.7f + 0.5f * 1");

    assert!(pot_cracks(true, false, false), "a pickaxe's tag sets CRACKED");
    assert!(!pot_cracks(true, true, false), "an enchantment that prevents shattering does not");
    assert!(pot_cracks(false, false, true), "a breaking projectile does, whatever the hand held");
    assert!(!pot_cracks(false, false, false));
}

/// `BannerBlock.canSurvive@0-13` and `SignBlock.useWithoutItem@0-174`: where a banner stands, and who
/// a sign admits.
#[test]
fn a_banner_stands_and_a_sign_opens() {
    assert!(banner_survives(true) && !banner_survives(false));

    assert_eq!(sign_use(true, false, false, true, true), SignUse::Command, "commands come first");
    assert_eq!(sign_use(true, true, false, true, true), SignUse::Command, "even on a waxed sign");
    assert_eq!(sign_use(false, true, false, true, true), SignUse::Waxed);
    assert_eq!(sign_use(false, false, false, true, true), SignUse::Edit);
    assert_eq!(sign_use(false, false, true, true, true), SignUse::Pass, "somebody else is writing");
    assert_eq!(sign_use(false, false, false, false, true), SignUse::Pass, "not a builder");
    assert_eq!(sign_use(false, false, false, true, false), SignUse::Pass, "every line is taken");
}

/// `CopperChestBlock.getLeastOxidizedChestOfConnectedBlocks@0-168` and
/// `CopperGolemStatueBlock$Pose.getNextPose@0-17`: the two copper mouths.
#[test]
fn copper_joins_the_least_oxidised() {
    let chest = |oxidised, waxed| Copper { oxidised, waxed };
    assert_eq!(least_oxidised(chest(1, false), None), chest(1, false), "a single chest keeps itself");
    assert_eq!(least_oxidised(chest(1, false), Some(chest(3, false))), chest(1, false));
    assert_eq!(least_oxidised(chest(3, false), Some(chest(1, false))), chest(1, false));
    assert_eq!(least_oxidised(chest(2, false), Some(chest(2, false))), chest(2, false), "a tie keeps the placed chest");
    assert_eq!(
        least_oxidised(chest(1, true), Some(chest(3, false))),
        chest(1, false),
        "a pair that disagrees on wax is compared unwaxed, so the result is unwaxed too"
    );
    assert_eq!(least_oxidised(chest(3, true), Some(chest(3, false))), chest(3, false));
    assert_eq!(least_oxidised(chest(1, true), Some(chest(3, true))), chest(1, true), "two waxed chests keep their wax");
    assert_eq!(copper_connect(chest(2, true)), chest(2, true), "a chest that connects takes the neighbour's block");

    let poses = [
        law::block_hooks::CopperGolemPose::Standing,
        law::block_hooks::CopperGolemPose::Sitting,
        law::block_hooks::CopperGolemPose::Running,
        law::block_hooks::CopperGolemPose::Star,
    ];
    assert_eq!(poses.len(), 4);
    assert_eq!(
        poses.map(law::block_hooks::statue_next_pose),
        [
            law::block_hooks::CopperGolemPose::Sitting,
            law::block_hooks::CopperGolemPose::Running,
            law::block_hooks::CopperGolemPose::Star,
            law::block_hooks::CopperGolemPose::Standing,
        ],
        "the fourth pose's next is the first"
    );
    assert_eq!(poses.map(law::block_hooks::statue_output_signal), [1, 2, 3, 4], "a standing statue still says one");
}

/// `NoteBlock.playNote@0-28`, `NoteBlock.useItemOn@0-24` and `JukeboxBlockEntity.popOutTheItem@42-63`:
/// the two mouths whose `redstone::note` and `song_tick` halves are elsewhere.
#[test]
fn a_note_block_mouth_and_a_jukebox_mouth() {
    assert!(note_sounds(true, false), "a head sounds from above whatever is over it");
    assert!(!note_sounds(false, false), "a block with a cell over it is swallowed");
    assert!(note_sounds(false, true));

    assert!(!note_claims_use(true, true), "a head clicked on the lid is the head's use");
    assert!(note_claims_use(true, false));
    assert!(note_claims_use(false, true));

    assert!(!jukebox_ejects(false), "an empty box holds nothing to give back");
    assert!(jukebox_ejects(true));

    // Two draws off the level's stream, `(nextFloat - 0.5f) * 0.7f` on each axis, y at the lid.
    let mut rng = JavaRandom::new(7);
    let (roll_x, roll_z) = (rng.next_float(), rng.next_float());
    assert_eq!((roll_x.to_bits(), roll_z.to_bits()), (0x3f3b_0f17, 0x3f23_7734));
    let at = law::shapes::offset_random_xz([3, -60, 7], roll_x, roll_z);
    assert_eq!(
        [at.x, at.y, at.z].map(f64::to_bits),
        [0x400d_4aba_e600_0000, 0xc04d_7eb8_51eb_851f, 0x401e_634d_c480_0000],
        "the record leaves the lid at y + 1.01, inside a 0.7-wide square"
    );
    let half = law::shapes::offset_random_xz([0, 0, 0], 0.5, 0.5);
    assert_eq!([half.x, half.y, half.z], [0.5, 1.01, 0.5], "a roll of exactly half is no offset");
}

/// `SpongeBlock.removeWaterBreadthFirstSearch@0-29`, its visitor, and `WetSpongeBlock.onPlace@0-72`:
/// a flood of water six deep, and the pitch it dries at.
#[test]
fn a_sponge_takes_a_ball_of_water_six_deep() {
    let here = [0, 0, 0];
    let shell = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

    // The root is never asked: it accepts before the visitor runs (`@0-11`).
    let wet = shell.to_vec();
    let taken = absorb(here, |cell| if wet.contains(&cell) { Soak::Liquid } else { Soak::Dry });
    assert_eq!(taken, Some(shell.to_vec()), "the six neighbours, in Direction.values() order");
    assert_eq!(SPONGE_DEPTH, 6);

    assert_eq!(absorb(here, |_| Soak::Dry), None, "a sponge in air takes nothing");
    // A dry cell is not passed through: the water behind it is out of reach.
    assert_eq!(absorb(here, |cell| if cell == [2, 0, 0] { Soak::Liquid } else { Soak::Dry }), None);

    // Six steps out, and the seventh is left alone.
    let line = [[1, 0, 0], [2, 0, 0], [3, 0, 0], [4, 0, 0], [5, 0, 0], [6, 0, 0], [7, 0, 0]];
    let taken = absorb(here, |cell| if line.contains(&cell) { Soak::Liquid } else { Soak::Dry });
    assert_eq!(taken, Some(line[..6].to_vec()), "the flood stops at depth six");

    // The four answers a wet cell can give: three of them are accepted, and one is a wall.
    let kinds = |cell: [i32; 3]| match cell {
        [0, -1, 0] => Soak::Bucket,
        [0, 1, 0] => Soak::Plant,
        [0, 0, -1] => Soak::Liquid,
        _ => Soak::Dry,
    };
    assert_eq!(absorb(here, kinds), Some(vec![[0, -1, 0], [0, 1, 0], [0, 0, -1]]));

    assert_eq!(dry_pitch(0.0).to_bits(), 0x3f33_3333, "(1.0f + 0.0 * 0.2f) * 0.7f");
    assert_eq!(dry_pitch(0.5).to_bits(), 0x3f45_1eb8);
    assert_eq!(dry_pitch(1.0).to_bits(), 0x3f57_0a3e, "the pitch tops out below 0.84, not at it");
}

/// `SculkSensorBlock`: thirty ticks of a heard frequency, ten of silence, and a level that reaches a
/// comparator through the lid alone.
#[test]
fn a_sensor_sounds_for_thirty_and_cools_for_ten() {
    assert_eq!((SENSOR_ACTIVE_TICKS, SENSOR_COOLDOWN_TICKS), (30, 10));
    assert_eq!(SensorPhase::Inactive, SensorPhase::Inactive);

    let mut sensor = Sensor { phase: SensorPhase::Inactive, power: 0, frequency: 0 };
    assert!(sensor.can_activate());
    sensor.activate(9, 14);
    assert_eq!(sensor, Sensor { phase: SensorPhase::Active, power: 9, frequency: 14 });
    assert!(!sensor.can_activate(), "a sounding sensor takes no second vibration");
    assert_eq!(sensor.signal(), 14, "the frequency it heard, while it sounds");
    assert_eq!((sensor.direct_signal(true), sensor.direct_signal(false)), (9, 0), "the lid alone carries POWER");

    assert_eq!(sensor.tick(), SensorTick::Silenced);
    assert_eq!(sensor, Sensor { phase: SensorPhase::Cooldown, power: 0, frequency: 14 });
    assert_eq!(sensor.signal(), 0, "a silenced sensor reads nothing");
    assert_eq!(sensor.direct_signal(true), 0);

    assert_eq!(sensor.tick(), SensorTick::Cooled);
    assert_eq!(sensor.phase, SensorPhase::Inactive);
    assert_eq!(sensor.tick(), SensorTick::Settled, "an inactive sensor owes nothing");

    assert_eq!(catalyst_pulse_clears(true), true, "a catalyst with PULSE up writes it down");
    assert_eq!(catalyst_pulse_clears(false), false);

    assert_eq!(sensor_click_pitch(0.0).to_bits(), 0x3f4c_cccd, "0.8f");
    assert_eq!(sensor_click_pitch(1.0).to_bits(), 0x3f80_0000, "1.0f at the top of the draw");
}

/// `SculkShriekerBlockEntity.tryShriek@0-56`, `tryRespond@0-42` and `playWardenReplySound@26-73`: a
/// warning that takes the scream, and a scream that turns into a summon or a sound.
#[test]
fn a_shrieker_warns_before_it_screams() {
    assert!(can_respond(true, false, true));
    assert!(!can_respond(true, true, true), "peaceful summons nothing");
    assert!(!can_respond(true, false, false), "the game rule is off");
    assert!(!can_respond(false, false, true), "the state is not CAN_SUMMON");

    let shrieker = |warning, can_summon| Shrieker { warning, can_summon };
    let mut state = shrieker(0, true);
    assert_eq!(state.try_shriek(false, true, Some(1)), Shriek::Silent, "nobody is standing on it");
    assert_eq!(state.try_shriek(true, true, Some(2)), Shriek::Warned, "the tracker took the warning");
    assert_eq!(state.warning, 2, "the level the tracker raised to");
    assert_eq!(state.try_shriek(true, true, None), Shriek::Shrieking, "a refused warning screams");
    assert_eq!(state.try_shriek(true, false, Some(3)), Shriek::Shrieking, "a shrieker that cannot respond");
    assert_eq!(state.warning, 2, "nothing raised the warning");
    let mut quiet = shrieker(0, false);
    assert_eq!(quiet.try_shriek(true, true, Some(1)), Shriek::Shrieking, "without CAN_SUMMON the tracker is never asked");
    assert_eq!(quiet.warning, 0);

    assert_eq!(shrieker(0, true).try_respond(true), Reply::Nothing, "no warning, no answer");
    assert_eq!(shrieker(2, true).try_respond(false), Reply::Nothing, "a state that may not summon");
    assert_eq!(shrieker(2, true).try_respond(true), Reply::Attempt);
    assert_eq!(shrieker(WARNING_MAX, true).try_respond(true), Reply::Reply, "a warning at four summons nothing");
    assert_eq!(shrieker(7, true).try_respond(true), Reply::Reply);

    // Three `randomBetweenInclusive(-10, 10)` on the level's stream, in x, y, z order.
    let mut rng = JavaRandom::new(11);
    let mut asked = 0usize;
    let from = warden_reply([10, -20, 30], |bound| {
        asked += 1;
        assert_eq!(bound, 21, "one nextInt(21) per axis");
        rng.next_int(bound)
    });
    assert_eq!(asked, 3);
    assert_eq!(from, [15, -25, 26]);
}

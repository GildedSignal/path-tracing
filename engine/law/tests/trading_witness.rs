//! The trading driver's witness: one row per rule of `law::trading`, and the provenance of every
//! expected number.
//!
//! Provenance, the whole vocabulary:
//! - `jar:Class.method@lo-hi` — the expectation is one jar instruction (a bound, a constant, a
//!   branch), read with `javap -c -p -constants` on 26.2 `minecraft-26.2-client.jar`.
//! - `jar:<path>.json` — the expectation is a row of the jar's own data, read from that resource
//!   (the trade table under `data/minecraft/villager_trade/`).
//! - `recording:<file>:<line>` — the expectation is a recorded game observation. No such recording
//!   exists for trading yet, so no row carries one.
//! - `derived:trading.rs:<fn>` — the expectation is the jar's formula applied to the row's inputs.
//!   The symbol is the durable half of `file:line`: this test resolves it in `src/trading.rs` and
//!   fails when the name is not there, so a stale provenance rots loudly instead of silently.
//!
//! The module is **scenery** — `the_module_states_that_it_is_scenery` guards the banner that says
//! so. Nothing here pins an implementation: a row is state in, decisions out.

use law::items::Stock;
use law::trading::{self, Cost, Offer};

const SOURCE: &str = include_str!("../src/trading.rs");
const ROWS: &str = include_str!("data/trading.tsv");
const TAGS: [&str; 15] = [
    "DEMAND", "PRICE", "REP", "HERO", "OUT_OF_STOCK", "NEEDS_RESTOCK", "FORCE_OUT_OF_STOCK",
    "USE_ONE", "RESTOCK", "CATCHUP", "RESTOCK_ALLOWED", "NEXT_RESTOCK", "SATISFIED", "TAKE",
    "TABLE",
];

fn cost(count: i32) -> Cost<&'static str> {
    Cost { item: "minecraft:emerald", count }
}

fn offer(cost_a: i32, max_uses: i32, demand: i32, multiplier: f32, special: i32, cost_b: Option<i32>) -> Offer<&'static str> {
    let mut offer = Offer::new(cost(cost_a), cost_b.map(cost), cost(6), max_uses, multiplier);
    offer.demand = demand;
    offer.special_price_diff = special;
    offer
}

fn rows(tag: &str) -> Vec<(usize, Vec<&'static str>)> {
    ROWS.lines()
        .enumerate()
        .map(|(line, row)| (line, row.split_whitespace().collect::<Vec<_>>()))
        .filter(|(_, fields)| fields.first() == Some(&tag))
        .collect()
}

fn provenance(line: usize, token: &str) {
    let (kind, rest) = token.split_once(':').unwrap_or_else(|| panic!("row {line}: `{token}` names no kind (jar:, recording:, derived:)"));
    match kind {
        "jar" if rest.ends_with(".json") => assert!(rest.starts_with("data/minecraft/"), "row {line}: jar resource `{token}` is not a data/minecraft path"),
        "jar" => {
            let (method, offsets) = rest.split_once('@').unwrap_or_else(|| panic!("row {line}: jar `{token}` needs @lo-hi, or a .json path"));
            let (lo, hi) = offsets.split_once('-').unwrap_or_else(|| panic!("row {line}: jar `{token}` needs lo-hi"));
            assert!(method.contains('.') && lo.parse::<u32>().is_ok() && hi.parse::<u32>().is_ok(), "row {line}: jar `{token}` is not Class.method@lo-hi");
        }
        "recording" => assert!(rest.rsplit_once(':').is_some(), "row {line}: recording `{token}` names no file:line"),
        "derived" => {
            let (file, function) = rest.split_once(':').unwrap_or_else(|| panic!("row {line}: derived `{token}` names no file:function"));
            assert!(file.ends_with(".rs"), "row {line}: derived `{token}` names no .rs file");
            assert!(SOURCE.contains(&format!("fn {function}(")) || SOURCE.contains(&format!("fn {function}<")), "row {line}: derived `{token}` names `{function}`, which {file} does not define");
        }
        other => panic!("row {line}: provenance kind `{other}` is not jar, recording or derived"),
    }
}

fn each(tag: &str) -> impl Iterator<Item = (usize, Vec<&'static str>)> {
    rows(tag).into_iter().inspect(|(line, fields)| provenance(*line, fields.last().unwrap()))
}

fn int(field: &str) -> i32 {
    field.parse().unwrap()
}

fn tick(field: &str) -> i64 {
    field.parse().unwrap()
}

fn flag(field: &str) -> bool {
    field.parse().unwrap()
}

fn bits(field: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(field, 16).unwrap())
}

/// The jar's predicate, read off the computed-forward schedule: a restock is allowed at `now` when
/// the entry's next firing is not in the future.
fn restock_allowed(restocks_today: i32, now: i64, last_restock_game_time: i64) -> bool {
    trading::next_restock(restocks_today, last_restock_game_time, now).is_some_and(|fires| fires <= now)
}

#[test]
fn every_row_is_a_known_tag_and_names_its_provenance() {
    let mut seen = 0;
    for (line, fields) in ROWS.lines().enumerate() {
        if fields.trim().is_empty() || fields.trim_start().starts_with('#') {
            continue;
        }
        provenance(line, fields.split_whitespace().last().unwrap());
        assert!(TAGS.contains(&fields.split_whitespace().next().unwrap()), "row {line} carries an unknown tag");
        seen += 1;
    }
    assert_eq!(seen, ROWS.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).count());
}

#[test]
fn the_module_states_that_it_is_scenery() {
    // The claim has to live where a reviewer reads it. This is the guard that stops a lane from
    // quietly promoting the module to law without a flight that crosses a trade.
    assert!(SOURCE.contains("Status: scenery, not law"), "trading.rs no longer says what judges it");
}

#[test]
fn price_is_the_count_under_demand_and_reputation() {
    for (line, f) in each("PRICE") {
        let offer = offer(int(f[1]), 12, int(f[2]), bits(f[3]), int(f[4]), None);
        assert_eq!(offer.price(int(f[5])), int(f[6]), "row {line}");
    }
}

#[test]
fn reputation_moves_the_price_by_the_offer_s_own_multiplier() {
    for (line, f) in each("REP") {
        assert_eq!(trading::reputation_diff(int(f[1]), bits(f[2])), int(f[3]), "row {line}");
    }
}

#[test]
fn hero_of_the_village_pays_a_share_of_the_base_count() {
    for (line, f) in each("HERO") {
        assert_eq!(trading::hero_diff(int(f[1]), int(f[2])), int(f[3]), "row {line}");
    }
}

#[test]
fn demand_settles_from_the_uses_it_still_holds() {
    for (line, f) in each("DEMAND") {
        let mut offer = offer(1, int(f[3]), int(f[1]), 0.05, 0, None);
        offer.uses.amount = int(f[2]);
        offer.update_demand();
        assert_eq!(offer.demand, int(f[4]), "row {line}");
    }
}

#[test]
fn the_counter_is_a_band_whose_two_predicates_are_its_edges() {
    for (line, f) in each("OUT_OF_STOCK") {
        let mut offer = offer(1, int(f[1]), 0, 0.05, 0, None);
        offer.uses.amount = int(f[2]);
        assert_eq!(offer.uses, Stock::new(int(f[2]), 0, int(f[1])), "row {line}: the band is (amount, 0, maxUses)");
        assert_eq!(offer.out_of_stock(), flag(f[3]), "row {line}");
    }
    for (line, f) in each("NEEDS_RESTOCK") {
        let mut offer = offer(1, 12, 0, 0.05, 0, None);
        offer.uses.amount = int(f[1]);
        assert_eq!(offer.needs_restock(), flag(f[2]), "row {line}");
    }
}

#[test]
fn a_use_is_a_plain_increment_that_may_pass_the_band_s_top() {
    for (line, f) in each("USE_ONE") {
        let mut offer = offer(1, int(f[1]), 0, 0.05, 0, None);
        offer.uses.amount = int(f[2]);
        offer.use_one();
        assert_eq!(offer.uses.amount, int(f[3]), "row {line}: the band holds the raw count");
        assert_eq!(offer.out_of_stock(), offer.uses.amount >= int(f[1]), "row {line}: the top is a comparison, not a clamp");
    }
}

#[test]
fn forcing_an_offer_out_of_stock_sets_the_counter_to_the_band_s_top() {
    for (line, f) in each("FORCE_OUT_OF_STOCK") {
        let mut offer = offer(1, int(f[1]), 0, 0.05, 0, None);
        offer.uses.amount = int(f[2]);
        offer.set_out_of_stock();
        assert_eq!((offer.uses.amount, offer.needs_restock()), (int(f[3]), flag(f[4])), "row {line}");
    }
}

#[test]
fn a_restock_settles_demand_then_clears_the_counter() {
    for (line, f) in each("RESTOCK") {
        let mut offers = [offer(1, int(f[1]), int(f[3]), 0.05, 0, None)];
        offers[0].uses.amount = int(f[2]);
        trading::restock(&mut offers);
        assert_eq!((offers[0].demand, offers[0].uses.amount), (int(f[4]), int(f[5])), "row {line}");
    }
}

#[test]
fn a_missed_restock_costs_a_whole_max_uses() {
    for (line, f) in each("CATCHUP") {
        let mut offers = [offer(1, int(f[2]), int(f[4]), 0.05, 0, None)];
        offers[0].uses.amount = int(f[3]);
        trading::catch_up_demand(&mut offers, int(f[1]));
        assert_eq!((offers[0].demand, offers[0].uses.amount), (int(f[5]), int(f[6])), "row {line}");
    }
}

#[test]
fn the_restock_schedule_fires_twice_a_day_two_thousand_four_hundred_ticks_apart() {
    for (line, f) in each("NEXT_RESTOCK") {
        let fires = trading::next_restock(int(f[1]), tick(f[2]), tick(f[3]));
        let expected = (f[4] != "none").then(|| tick(f[4]));
        assert_eq!(fires, expected, "row {line}");
    }
    // The jar's predicate is the schedule read at a tick — one generator, not two.
    for (line, f) in each("RESTOCK_ALLOWED") {
        assert_eq!(restock_allowed(int(f[1]), tick(f[2]), tick(f[3])), flag(f[4]), "row {line}");
    }
}

#[test]
fn a_trade_needs_the_modified_price_and_an_empty_b_slot() {
    for (line, f) in each("SATISFIED") {
        let offer = offer(int(f[1]), 12, int(f[2]), bits(f[3]), int(f[4]), Some(int(f[5])).filter(|cost_b| *cost_b >= 0));
        assert_eq!(offer.satisfied_by(int(f[6]), int(f[7]), 64), flag(f[8]), "row {line}");
    }
}

#[test]
fn a_refused_trade_changes_nothing() {
    for (line, f) in each("TAKE") {
        let offer = offer(int(f[1]), 12, int(f[2]), bits(f[3]), int(f[4]), Some(int(f[5])).filter(|cost_b| *cost_b >= 0));
        let (mut a, mut b) = (int(f[6]), int(f[7]));
        assert_eq!(offer.take(&mut a, &mut b, 64), flag(f[8]), "row {line}");
        assert_eq!((a, b), (int(f[9]), int(f[10])), "row {line}");
    }
}

#[test]
fn the_trade_screen_scales_the_price_and_clears_it() {
    let mut offers = [offer(4, 12, 0, 0.05, 0, None), offer(7, 12, 0, 0.5, 0, None)];
    trading::open(&mut offers, 20, None);
    assert_eq!([offers[0].special_price_diff, offers[1].special_price_diff], [-1, -10]);
    trading::close(&mut offers);
    assert_eq!([offers[0].special_price_diff, offers[1].special_price_diff], [0, 0]);
    trading::open(&mut offers, 0, Some(0));
    assert_eq!([offers[0].special_price_diff, offers[1].special_price_diff], [-1, -2]);
    trading::close(&mut offers);
    trading::open(&mut offers, 20, Some(0));
    assert_eq!([offers[0].special_price_diff, offers[1].special_price_diff], [-1, -10]);
}

#[test]
fn the_table_is_the_jar_s_level_1_rows_and_no_more() {
    let cited = rows("TABLE");
    assert_eq!(cited.len(), trading::OFFERS.len(), "every row of OFFERS is cited here, and none is uncited");
    for (position, (line, f)) in cited.into_iter().enumerate() {
        assert_eq!(int(f[1]) as usize, position, "row {line}: the table is the tag's own order");
        let cost_b = (f[4] != "-").then(|| Cost { item: f[4], count: int(f[5]) });
        let cited_row = Offer::new(Cost { item: f[2], count: int(f[3]) }, cost_b, Cost { item: f[6], count: int(f[7]) }, int(f[8]), bits(f[9]));
        assert_eq!(trading::OFFERS[position], cited_row, "row {line}");
    }
    assert!(trading::OFFERS.iter().all(|offer| offer.uses.hi > 0), "a row that can never be used is no row");
}

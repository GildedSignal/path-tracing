//! The trading driver's witness: one row per rule of `law::trading`, and the provenance of every
//! expected number.
//!
//! Provenance, the whole vocabulary:
//! - `jar:Class.method@lo-hi` — the expectation is one jar instruction (a bound, a constant, a
//!   branch), read with `javap -c -p -constants` on 26.2 `minecraft-26.2-client.jar`.
//! - `recording:<file>:<line>` — the expectation is a recorded game observation. No such recording
//!   exists for trading yet, so no row carries one.
//! - `derived:trading.rs:<fn>` — the expectation is the jar's formula applied to the row's inputs.
//!   The symbol is the durable half of `file:line`: this test resolves it in `src/trading.rs` and
//!   fails when the name is not there, so a stale provenance rots loudly instead of silently.
//!
//! The offer table is empty, and `the_offer_table_is_empty` says why; every other test judges the
//! driver alone. Nothing here pins an implementation: a row is state in, decisions out.

use law::trading::{self, Cost, Offer};

const SOURCE: &str = include_str!("../src/trading.rs");
const ROWS: &str = include_str!("data/trading.tsv");
const TAGS: [&str; 13] = [
    "DEMAND", "PRICE", "REP", "HERO", "OUT_OF_STOCK", "NEEDS_RESTOCK", "RESTOCK", "CATCHUP",
    "RESTOCK_ALLOWED", "SATISFIED", "TAKE", "FORCE_OUT_OF_STOCK", "USE_ONE",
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
        "jar" => {
            let (method, offsets) = rest.split_once('@').unwrap_or_else(|| panic!("row {line}: jar `{token}` needs @lo-hi"));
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

fn flag(field: &str) -> bool {
    field.parse().unwrap()
}

fn bits(field: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(field, 16).unwrap())
}

#[test]
fn every_row_is_a_known_tag_and_names_its_provenance() {
    let mut seen = 0;
    for (line, fields) in ROWS.lines().enumerate() {
        provenance(line, fields.split_whitespace().last().unwrap());
        assert!(TAGS.contains(&fields.split_whitespace().next().unwrap()), "row {line} carries an unknown tag");
        seen += 1;
    }
    assert_eq!(seen, ROWS.lines().count());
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
        offer.uses = int(f[2]);
        offer.update_demand();
        assert_eq!(offer.demand, int(f[4]), "row {line}");
    }
}

#[test]
fn the_counter_is_out_of_stock_at_max_and_needs_restock_above_zero() {
    for (line, f) in each("OUT_OF_STOCK") {
        let mut offer = offer(1, int(f[1]), 0, 0.05, 0, None);
        offer.uses = int(f[2]);
        assert_eq!(offer.out_of_stock(), flag(f[3]), "row {line}");
    }
    for (line, f) in each("NEEDS_RESTOCK") {
        let mut offer = offer(1, 12, 0, 0.05, 0, None);
        offer.uses = int(f[1]);
        assert_eq!(offer.needs_restock(), flag(f[2]), "row {line}");
    }
}

#[test]
fn a_use_is_a_plain_increment_that_may_pass_its_max() {
    for (line, f) in each("USE_ONE") {
        let mut offer = offer(1, int(f[1]), 0, 0.05, 0, None);
        offer.uses = int(f[2]);
        offer.use_one();
        assert_eq!(offer.uses, int(f[3]), "row {line}");
    }
}

#[test]
fn forcing_an_offer_out_of_stock_sets_the_counter_to_its_max() {
    for (line, f) in each("FORCE_OUT_OF_STOCK") {
        let mut offer = offer(1, int(f[1]), 0, 0.05, 0, None);
        offer.uses = int(f[2]);
        offer.set_out_of_stock();
        assert_eq!((offer.uses, offer.needs_restock()), (int(f[3]), flag(f[4])), "row {line}");
    }
}

#[test]
fn a_restock_settles_demand_then_clears_the_counter() {
    for (line, f) in each("RESTOCK") {
        let mut offers = [offer(1, int(f[1]), int(f[3]), 0.05, 0, None)];
        offers[0].uses = int(f[2]);
        trading::restock(&mut offers);
        assert_eq!((offers[0].demand, offers[0].uses), (int(f[4]), int(f[5])), "row {line}");
    }
}

#[test]
fn a_missed_restock_costs_a_whole_max_uses() {
    for (line, f) in each("CATCHUP") {
        let mut offers = [offer(1, int(f[2]), int(f[4]), 0.05, 0, None)];
        offers[0].uses = int(f[3]);
        trading::catch_up_demand(&mut offers, int(f[1]));
        assert_eq!((offers[0].demand, offers[0].uses), (int(f[5]), int(f[6])), "row {line}");
    }
}

#[test]
fn two_restocks_a_day_two_thousand_four_hundred_ticks_apart() {
    for (line, f) in each("RESTOCK_ALLOWED") {
        assert_eq!(trading::restock_allowed(int(f[1]), f[2].parse().unwrap(), f[3].parse().unwrap()), flag(f[4]), "row {line}");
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
fn the_offer_table_is_empty() {
    assert!(trading::OFFERS.is_empty(), "a row landed in OFFERS: it must carry provenance (jar dump or recording) and this test must stop claiming the table is empty");
}

//! Villager trading: one offer row, its use counter as a band, and reputation as a scale over the
//! price.
//!
//! Ported from 26.2 `minecraft-26.2-client.jar` (`javap -cp <client jar> -c -p -constants`), one
//! anchor per rule: `MerchantOffer.{getModifiedCostCount,updateDemand,increaseUses,resetUses,
//! isOutOfStock,needsRestock,setToOutOfStock,addToSpecialPriceDiff,resetSpecialPriceDiff,
//! satisfiedBy,take}` and the villager that owns the list,
//! `Villager.{restock,allowedToRestock,catchUpDemand,updateDemand,updateSpecialPrices,
//! resetSpecialPrices,needsToRestock}`, with `AbstractVillager.notifyTrade`. The offer *table* is
//! jar data, not bytecode: `data/minecraft/villager_trade/<profession>/<level>/<name>.json`, with
//! the level's order in `data/minecraft/tags/villager_trade/<profession>/level_<n>.json`.
//!
//! The item is the caller's: the law carries no item registry, so a row reads counts and the
//! count's capacity and never a stack.
//!
//! # Status: scenery, not law
//!
//! Nothing in `engine/` calls this module, and nothing on a bot's plan path within an hour of play
//! touches a villager: a trade moves items between two inventories and changes no cell, no motion,
//! no fluid and no clock other than its own. So no word, certificate or settle step can depend on
//! it, and by principle 15 — only tests the game judges are written — this module is **scenery**:
//! kept because its rows are exact and cheap, not because a plan can reach it. What a flight would
//! need before it can reach a trade is the villager's own drivers, and they are not here: the
//! gossip container behind the reputation input, the xp counter that levels a villager, and the
//! profession/level selection that picks a row out of the table.

use crate::basis::scale::{self, Step};
use crate::items::Stock;
use crate::math;

/// `Villager.allowedToRestock` (`@11-12`): two restocks a day.
pub const RESTOCKS_PER_DAY: i32 = 2;
/// `Villager.allowedToRestock` (`@26-29`, `ldc2_w 2400`): the gap between them, in game ticks.
pub const RESTOCK_GAP_TICKS: i64 = 2400;
/// `Villager.updateSpecialPrices` (`@113-114`, `ldc2_w 0.3`): Hero of the Village's base share.
pub const HERO_SHARE: f64 = 0.3;
/// `Villager.updateSpecialPrices` (`@116-117`, `ldc2_w 0.0625`): what each level of it adds.
pub const HERO_SHARE_PER_LEVEL: f64 = 0.0625;

/// One side of an offer: how many, of an item the caller matched. `ItemCost.test` is the caller's
/// job; this row never sees a stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cost<C> {
    pub item: C,
    pub count: i32,
}

const fn cost(item: &'static str, count: i32) -> Cost<&'static str> {
    Cost { item, count }
}

/// An offer row: what is given (`a`, and `b` when the row has one), what is received, and the band
/// its use counter lives in. `uses`, `demand` and `special_price_diff` are the row's state; the
/// rest never move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offer<C> {
    pub cost_a: Cost<C>,
    pub cost_b: Option<Cost<C>>,
    pub result: Cost<C>,
    /// The counter is a band, not a pair: `lo = 0`, `hi = maxUses` (`Stock`). The two questions the
    /// jar asks of it are the band's own — `out_of_stock` is `full`, `needs_restock` is `!empty` —
    /// and the amount is deliberately **not** clamped: `increaseUses` is a plain `++`, and nothing
    /// in the jar reads a clamped value, so a counter that has passed `maxUses` still answers both
    /// correctly (see the `USE_ONE 2 2 3` row).
    pub uses: Stock,
    pub price_multiplier: f32,
    pub demand: i32,
    pub special_price_diff: i32,
}

impl<C: Copy> Offer<C> {
    /// `MerchantOffer`'s constructor (`@0-61`): the counter starts at `lo`, `demand` and
    /// `specialPriceDiff` at 0. `xp` and `rewardExp` are the villager's, not the row's:
    /// `rewardTradeXp` feeds the level counter, which is not ported here.
    pub const fn new(
        cost_a: Cost<C>, cost_b: Option<Cost<C>>, result: Cost<C>, max_uses: i32,
        price_multiplier: f32,
    ) -> Self {
        Self {
            cost_a,
            cost_b,
            result,
            uses: Stock::new(0, 0, max_uses),
            price_multiplier,
            demand: 0,
            special_price_diff: 0,
        }
    }

    /// `MerchantOffer.getModifiedCostCount` (`@0-45`): the count of cost A after demand and the
    /// special price, clamped into `1..=max_stack` (`ItemStack.getMaxStackSize`).
    pub fn price(&self, max_stack: i32) -> i32 {
        let count = self.cost_a.count;
        let by_demand = math::floor_f32(scale::chain((count * self.demand) as f32, &[Step::Mul(self.price_multiplier)])).max(0);
        (count + by_demand + self.special_price_diff).max(1).min(max_stack)
    }

    /// `MerchantOffer.satisfiedBy` (`@0-85`): enough of A at the modified price, enough of B when
    /// the row has one, and an empty B slot when it does not. `a` and `b` are matched counts.
    pub fn satisfied_by(&self, a: i32, b: i32, max_stack: i32) -> bool {
        a >= self.price(max_stack)
            && match self.cost_b {
                Some(cost) => b >= cost.count,
                None => b == 0,
            }
    }

    /// `MerchantOffer.take` (`@0-44`): the satisfied trade, its two costs removed. A refused trade
    /// changes nothing.
    pub fn take(&self, a: &mut i32, b: &mut i32, max_stack: i32) -> bool {
        if !self.satisfied_by(*a, *b, max_stack) {
            return false;
        }
        *a -= self.price(max_stack);
        if let Some(cost) = self.cost_b {
            *b -= cost.count;
        }
        true
    }

    /// `MerchantOffer.increaseUses` (`@0-10`), called by `AbstractVillager.notifyTrade` (`@0-46`):
    /// one trade, and a plain increment — the band is not clamped here, as the jar's is not.
    pub fn use_one(&mut self) {
        self.uses.amount += 1;
    }

    /// `MerchantOffer.isOutOfStock` (`@0-16`): the band's top.
    pub fn out_of_stock(&self) -> bool {
        self.uses.full()
    }

    /// `MerchantOffer.needsRestock` (`@0-12`): the band's bottom. `Villager.needsToRestock`
    /// (`@0-40`) is this over the list.
    pub fn needs_restock(&self) -> bool {
        !self.uses.empty()
    }

    /// `MerchantOffer.resetUses` (`@0-5`): back to the band's bottom.
    pub fn reset_uses(&mut self) {
        self.uses.amount = self.uses.lo;
    }

    /// `MerchantOffer.setToOutOfStock` (`@0-8`): to the band's top.
    pub fn set_out_of_stock(&mut self) {
        self.uses.amount = self.uses.hi;
    }

    /// `MerchantOffer.updateDemand` (`@0-23`): `demand += uses - (maxUses - uses)`.
    pub fn update_demand(&mut self) {
        self.demand += self.uses.amount - (self.uses.hi - self.uses.amount);
    }

    /// `MerchantOffer.addToSpecialPriceDiff` (`@0-10`).
    pub fn add_to_special_price_diff(&mut self, diff: i32) {
        self.special_price_diff += diff;
    }

    /// `MerchantOffer.resetSpecialPriceDiff` (`@0-5`).
    pub fn reset_special_price_diff(&mut self) {
        self.special_price_diff = 0;
    }
}

/// `Villager.restock` (`@0-63`): every offer's demand settles from the uses *this pass still
/// holds*, then the counter resets. This order is the whole of it.
pub fn restock<C: Copy>(offers: &mut [Offer<C>]) {
    for offer in offers.iter_mut() {
        offer.update_demand();
    }
    for offer in offers.iter_mut() {
        offer.reset_uses();
    }
}

/// `Villager.allowedToRestock` (`@0-40`) computed forward instead of polled: the tick the villager
/// may next restock, or `None` for the rest of the day.
///
/// Not a gait. A gait is `first + k * period` without bound, and this is at most **two crossings
/// inside the day's phase** — the day timeline is the period (`data/minecraft/timeline/day.json`,
/// `period_ticks: 24000`), and `Villager.resetNumberOfRestocks` (`@0-1930`) re-arms the count at
/// its boundary — with `2400` ticks between the two. So the entry is `Form::Crossings`: the first
/// restock waits for nothing, the second fires the first tick after `last + 2400` (the jar's
/// comparison is strict `>`, hence `+ 1`), and the third does not exist until the day turns.
pub fn next_restock(restocks_today: i32, last_restock_game_time: i64, now: i64) -> Option<i64> {
    match restocks_today {
        0 => Some(now),
        1 => Some(last_restock_game_time + RESTOCK_GAP_TICKS + 1),
        _ => None,
    }
}

/// `Villager.catchUpDemand` (`@0-66`): the restocks missed while nobody traded are paid in demand
/// updates — but the counter is zeroed *first*, so each missed one costs a whole `maxUses`.
pub fn catch_up_demand<C: Copy>(offers: &mut [Offer<C>], restocks_today: i32) {
    let missed = RESTOCKS_PER_DAY - restocks_today;
    if missed <= 0 {
        return;
    }
    for offer in offers.iter_mut() {
        offer.reset_uses();
    }
    for _ in 0..missed {
        for offer in offers.iter_mut() {
            offer.update_demand();
        }
    }
}

/// `Villager.updateSpecialPrices` (`@38-55`): reputation moves the price by
/// `-Mth.floor(reputation * priceMultiplier)`, in the offer's own f32 multiplier — so a small
/// reputation buys nothing and a small grudge costs a whole unit.
pub fn reputation_diff(reputation: i32, price_multiplier: f32) -> i32 {
    -math::floor_f32(scale::chain(reputation as f32, &[Step::Mul(price_multiplier)]))
}

/// `Villager.updateSpecialPrices` (`@113-153`): with no reputation to speak of, Hero of the
/// Village takes `0.3 + 0.0625 * amplifier` of the base count, and at least one.
pub fn hero_diff(amplifier: i32, base_count: i32) -> i32 {
    let share = scale::chain(
        HERO_SHARE,
        &[Step::Add(HERO_SHARE_PER_LEVEL * amplifier as f64), Step::Mul(base_count as f64)],
    );
    -math::floor(share).max(1)
}

/// `Villager.updateSpecialPrices` (`@0-159`): the price scale, set when the trade screen opens.
/// Reputation wins over the effect, and either one is added to whatever the row already carries.
pub fn open<C: Copy>(offers: &mut [Offer<C>], reputation: i32, hero_amplifier: Option<i32>) {
    for offer in offers.iter_mut() {
        let diff = if reputation != 0 {
            reputation_diff(reputation, offer.price_multiplier)
        } else {
            match hero_amplifier {
                Some(amplifier) => hero_diff(amplifier, offer.cost_a.count),
                None => 0,
            }
        };
        offer.add_to_special_price_diff(diff);
    }
}

/// `Villager.resetSpecialPrices` (`@0-45`), run by `stopTrading` (`@0-8`): the scale is cleared
/// when the screen closes, so the next visit re-prices from the reputation of that day.
pub fn close<C: Copy>(offers: &mut [Offer<C>]) {
    for offer in offers.iter_mut() {
        offer.reset_special_price_diff();
    }
}

/// The offer table, ported where it proves the row's shape and no further: the farmer's level 1 in
/// the tag's own order (`data/minecraft/tags/villager_trade/farmer/level_1.json`), then the one
/// trade in that level that needs a second cost, the fisherman's
/// `1/raw_cod_and_emerald_cooked_cod` (`additional_wants`). Every row is cited against its
/// `data/minecraft/villager_trade/*.json` resource in `tests/data/trading.tsv`.
///
/// The remaining 382 trade files are the same copy of the same fields and are **not** ported: this
/// module is scenery (see the status above), and transcribing a table nothing on the plan path can
/// reach would be lines bought for no decision. They are data, not invented — a lane that needs
/// them reads the resources and cites them the same way.
pub const OFFERS: &[Offer<&'static str>] = &[
    Offer::new(cost("minecraft:wheat", 20), None, cost("minecraft:emerald", 1), 16, 0.05),
    Offer::new(cost("minecraft:potato", 26), None, cost("minecraft:emerald", 1), 16, 0.05),
    Offer::new(cost("minecraft:carrot", 22), None, cost("minecraft:emerald", 1), 16, 0.05),
    Offer::new(cost("minecraft:beetroot", 15), None, cost("minecraft:emerald", 1), 16, 0.05),
    Offer::new(cost("minecraft:emerald", 1), None, cost("minecraft:bread", 6), 16, 0.05),
    Offer::new(cost("minecraft:cod", 6), Some(cost("minecraft:emerald", 1)), cost("minecraft:cooked_cod", 6), 16, 0.05),
];

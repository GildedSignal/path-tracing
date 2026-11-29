//! Villager trading: one offer row, one counter that resets, and reputation as a scale over the
//! price.
//!
//! Ported from 26.2 `minecraft-26.2-client.jar` (`javap -cp <client jar> -c -p -constants`), one
//! anchor per rule: `MerchantOffer.{getModifiedCostCount,updateDemand,increaseUses,resetUses,
//! isOutOfStock,needsRestock,setToOutOfStock,addToSpecialPriceDiff,resetSpecialPriceDiff,
//! satisfiedBy,take}` and the villager that owns the list,
//! `Villager.{restock,allowedToRestock,catchUpDemand,updateDemand,updateSpecialPrices,
//! resetSpecialPrices,needsToRestock}`, with `AbstractVillager.notifyTrade`.
//!
//! The item is the caller's: the law carries no item registry, so a row reads counts and the
//! count's capacity and never a stack. The offer *table* is not here — see [`OFFERS`].

use crate::basis::scale::{self, Step};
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

/// An offer row: what is given (`a`, and `b` when the row has one), what is received, and how many
/// times it may be used. `uses`, `demand` and `special_price_diff` are the row's state; the rest
/// never move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offer<C> {
    pub cost_a: Cost<C>,
    pub cost_b: Option<Cost<C>>,
    pub result: Cost<C>,
    pub max_uses: i32,
    pub price_multiplier: f32,
    pub uses: i32,
    pub demand: i32,
    pub special_price_diff: i32,
}

impl<C: Copy> Offer<C> {
    /// `MerchantOffer`'s constructor (`@0-61`): `uses`, `demand` and `specialPriceDiff` start at 0.
    /// `xp` and `rewardExp` are the villager's, not the row's: `rewardTradeXp` feeds the level
    /// driver, which is not ported here.
    pub const fn new(
        cost_a: Cost<C>, cost_b: Option<Cost<C>>, result: Cost<C>, max_uses: i32,
        price_multiplier: f32,
    ) -> Self {
        Self { cost_a, cost_b, result, max_uses, price_multiplier, uses: 0, demand: 0, special_price_diff: 0 }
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
    /// one trade.
    pub fn use_one(&mut self) {
        self.uses += 1;
    }

    /// `MerchantOffer.isOutOfStock` (`@0-16`).
    pub fn out_of_stock(&self) -> bool {
        self.uses >= self.max_uses
    }

    /// `MerchantOffer.needsRestock` (`@0-12`): `Villager.needsToRestock` (`@0-40`) is this over
    /// the list.
    pub fn needs_restock(&self) -> bool {
        self.uses > 0
    }

    /// `MerchantOffer.resetUses` (`@0-5`).
    pub fn reset_uses(&mut self) {
        self.uses = 0;
    }

    /// `MerchantOffer.setToOutOfStock` (`@0-8`).
    pub fn set_out_of_stock(&mut self) {
        self.uses = self.max_uses;
    }

    /// `MerchantOffer.updateDemand` (`@0-23`): `demand += uses - (maxUses - uses)`.
    pub fn update_demand(&mut self) {
        self.demand += self.uses - (self.max_uses - self.uses);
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

/// `Villager.allowedToRestock` (`@0-40`): the first restock of the day is free, the second needs
/// `2400` ticks since the last one, the third never comes.
pub fn restock_allowed(restocks_today: i32, game_time: i64, last_restock_game_time: i64) -> bool {
    restocks_today == 0
        || (restocks_today < RESTOCKS_PER_DAY && game_time > last_restock_game_time + RESTOCK_GAP_TICKS)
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

/// The offer table: **empty on purpose**. Vanilla's rows are bytecode constants in `VillagerTrades`
/// (7,377 `javap` lines) and `TradeRebalanceVillagerTrades`; the tree records no trade table and no
/// recorded villager trade, so a row here could only be invented. The driver above is judged by
/// `tests/data/trading.tsv`; a row lands here when a jar dump or a recording gives it provenance.
pub const OFFERS: &[Offer<&'static str>] = &[];

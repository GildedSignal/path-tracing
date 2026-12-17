//! The fishing bobber and the rod that throws it: `FishingHook`'s body, the four draws its bite
//! clock spends, and `FishingRodItem.use`'s two branches, the throw and the reel.
//!
//! The cast is already a row in `projectiles` (`FishingHook.<init> @16-245`); what was missing is
//! what happens after it. The body (`FishingHook.tick @590-704`) is an `AffineBody` row with no
//! friction and one uniform drag: gravity `-0.03` while it is neither in water, on the ground nor
//! holding an entity, the move, and the whole velocity scaled by `0.92` — and while the hook is
//! still `FLYING`, a ground or horizontal collision zeroes the velocity outright.
//!
//! The rod (`FishingRodItem.use @0-222`) is the item's row on the same generator: the pipeline's
//! gate (`ServerPlayerGameMode.useItem @0-28`: a spectator or a stack on cooldown never reaches the
//! item), then either the throw — `FishingHook(player, level, luck, lureSpeed)` at the constructor's
//! own spawn and spread — or the reel, `retrieve`, which answers the wear the hand pays: `5` for a
//! hooked body, `3` for a hooked item, `1` for a bite, `0` for a bare line, and `2` whenever the
//! bobber lies on the ground. Both branches spend one `level.getRandom().nextFloat` on a sound's
//! pitch, so the pitch is a row here even though the law keeps no sound.
//!
//! The clock (`catchingFish @0-899`) spends, in order: two `nextFloat`s for the rain and sky
//! nudges, then `timeUntilLured = nextInt(100, 600) - lureSpeed`, then `timeUntilHooked =
//! nextInt(20, 80)`, then `nibble = nextInt(20, 40)`, and an angle `nextFloat(0, 360)`.
//!
//! NOT ported, and named so it is not mistaken for covered: the loot roll (`BuiltInLootTables.
//! FISHING`) and the `openWater` area scan (`getOpenWaterTypeForArea`, a five-by-five-by-five box
//! test). Both need a loot table and a world scan of their own; the bobber's *motion*, its four
//! timers, the rod's two branches and its wear do not. The two sounds are here as their volume and
//! the one draw their pitch spends, not as sounds; the stats (`ITEM_USED` on a throw, `FISH_CAUGHT`
//! behind the loot) and the advancement triggers live outside the law, which keeps no stat store.
//! Ported from `META-INF/versions/26.2/server-26.2.jar` with the rig's `javap`.

use crate::basis::body::AffineBody;
use crate::basis::clock::{Cooldown, Crossing};
use crate::items::{self, Stock};
use crate::Vec3;

/// `FishingHook.MAX_OUT_OF_WATER_TIME`.
pub const MAX_OUT_OF_WATER_TIME: i32 = 10;
/// `FishingHook.tick @681-697`: the one drag of the bobber, on all three axes, in every medium.
pub const HOOK_DRAG: f64 = 0.92;
/// `FishingHook.tick @590-704`: the dry counter climbs to its cap and the wet one falls to its
/// floor — two readings of the one `clock` recurrence, not a third clock.
pub const DRY: Crossing<i32> = Crossing { step: 1, at: MAX_OUT_OF_WATER_TIME, land: MAX_OUT_OF_WATER_TIME };
pub const SOAK: Cooldown = Cooldown { step: -1, pin: 0 };
/// `FishingHook.tick @615-628`: the sink, applied only while it is free.
pub const HOOK_GRAVITY: f64 = 0.03;
/// `FishingHook.catchingFish @443-446`: `timeUntilLured` is `nextInt(100, 600)`.
pub const LURE_MIN: i32 = 100;
pub const LURE_MAX: i32 = 600;
/// `FishingHook.catchingFish @435-438`: `timeUntilHooked` is `nextInt(20, 80)`.
pub const HOOK_MIN: i32 = 20;
pub const HOOK_MAX: i32 = 80;
/// `FishingHook.catchingFish @274-277`: `nibble` is `nextInt(20, 40)`.
pub const NIBBLE_MIN: i32 = 20;
pub const NIBBLE_MAX: i32 = 40;
/// `FishingHook.catchingFish @837-849`: the swim angle is `nextFloat(0.0f, 360.0f)`.
pub const FISH_ANGLE_MAX: f32 = 360.0;
/// `FishingHook.catchingFish @16-75`: rain adds one when its draw is under `0.25f`, and a roof
/// takes one when its draw is under `0.5f`.
pub const RAIN_ODDS: f32 = 0.25;
pub const SKY_ODDS: f32 = 0.5;

/// `FishingHook`: `getDefaultGravity` is `Entity`'s column here because the hook is not a living
/// body; the `-0.03` is its own line and the drag is `0.92`, not the `0.98f` of a free item.
pub const HOOK: AffineBody =
    AffineBody { gravity: HOOK_GRAVITY, water_gravity: None, air_drag: 0.92, drag_y: 0.92, water_drag: 0.92 };

/// `FishingHook$FishHookState`: the two states whose difference the body's stop rule reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Flying,
    Hooked,
}

/// `FishingHook.hookedIn`: one body on the line, and which kind it is — the reel reads the type
/// (`retrieve @71-86`: an `ItemEntity` costs `3`, any other body `5`) and the body's presence stops
/// the sink and the flying stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Held {
    #[default]
    Nothing,
    Item,
    Body,
}

/// One bobber.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hook {
    pub pos: Vec3,
    pub vel: Vec3,
    pub state: State,
    pub out_of_water_time: i32,
    pub on_ground: bool,
    pub in_water: bool,
    /// `hookedIn`: a hooked body stops the sink and the flying stop.
    pub held: Held,
    /// `nibble`: the countdown to the bite ending; `retrieve @90-94` reads it above zero.
    pub nibble: i32,
}

impl Hook {
    /// `FishingHook(level, player, luck, lureSpeed)` leaves the state `FLYING` and the counters at
    /// zero; the cast's velocity is `projectiles::fishing_cast`.
    pub fn new(pos: Vec3, vel: Vec3) -> Self {
        Self { pos, vel, state: State::Flying, out_of_water_time: 0, on_ground: false, in_water: false, held: Held::Nothing, nibble: 0 }
    }

    /// `hookedIn != null`.
    #[inline]
    pub fn holds_entity(&self) -> bool {
        self.held != Held::Nothing
    }

    #[inline]
    pub fn aabb(&self) -> crate::Aabb {
        crate::Aabb::from_bottom(self.pos, 0.25, 0.25)
    }
}

/// `FishingHook.tick @590-704`, one server tick, with the world in hand for the move. The dry
/// counter is two `clock` rows, the sink is the row's gate, and the move is `Entity.move`'s sweep:
/// a hook still `FLYING` stops dead on its first ground or horizontal collision, *before* the drag.
pub fn tick(world: &impl crate::World, hook: &mut Hook) {
    if hook.in_water { SOAK.cool(&mut hook.out_of_water_time); } else { DRY.tick(&mut hook.out_of_water_time); }
    let holds = hook.holds_entity();
    HOOK.free_sink(&mut hook.vel, hook.in_water, hook.on_ground, holds); // @615-628
    let settled = crate::basis::body::moves(world, hook.aabb(), &mut hook.pos, &mut hook.vel);
    hook.on_ground = settled.below();
    // The stop reads the *settled* body: a hook that touched down or was pushed sideways this tick
    // is the one that stops, and it stops before the drag rather than after it.
    if hook.state == State::Flying && (hook.on_ground || settled.horizontal()) {
        hook.vel = Vec3::default();                               // @650-679
    }
    hook.vel = hook.vel.scale(HOOK_DRAG);                          // @681-697
}

/// `Math.min(10, outOfWaterTime + 1)`: the dry counter, clamped where the jar clamps it.
#[inline]
pub fn out_of_water_time_after(before: i32) -> i32 {
    let mut after = before;
    DRY.tick(&mut after);
    after
}

/// `FishingHook.catchingFish @16-75`: the lure's two `nextFloat` draws. Returns `speed`, the number
/// the hook timer is stepped by: one for each draw that lands.
#[inline]
pub fn lure_speed(draw_rain: f32, raining: bool, draw_sky: f32, can_see_sky: bool) -> i32 {
    let mut speed = 1;
    if draw_rain < RAIN_ODDS && raining {
        speed += 1;
    }
    if draw_sky < SKY_ODDS && !can_see_sky {
        speed -= 1;
    }
    speed
}

/// `timeUntilLured = Mth.nextInt(random, 100, 600) - lureSpeed`: `draw` is the `nextInt` value.
#[inline]
pub fn next_lured(draw: i32, lure_speed: i32) -> i32 {
    debug_assert!((LURE_MIN..LURE_MAX).contains(&draw), "a nextInt(100, 600) draw is inside its range");
    draw - lure_speed
}

/// `timeUntilHooked = Mth.nextInt(random, 20, 80)`.
#[inline]
pub fn next_hooked(draw: i32) -> i32 {
    debug_assert!((HOOK_MIN..HOOK_MAX).contains(&draw), "a nextInt(20, 80) draw is inside its range");
    draw
}

/// `nibble = Mth.nextInt(random, 20, 40)`.
#[inline]
pub fn next_nibble(draw: i32) -> i32 {
    debug_assert!((NIBBLE_MIN..NIBBLE_MAX).contains(&draw), "a nextInt(20, 40) draw is inside its range");
    draw
}

/// `fishAngle = Mth.nextFloat(random, 0.0f, 360.0f)`: `Mth.nextFloat` is
/// `min + draw * (max - min)` in `f32`.
#[inline]
pub fn fish_angle(draw: f32) -> f32 {
    0.0f32 + draw * (FISH_ANGLE_MAX - 0.0f32)
}

/// `FishingHook.shouldStopFishing @0-64`: the owner must still be able to interact with the level, a
/// hand must still hold the rod, and the bobber must be within `REEL_REACH_SQR` of them. Past any of
/// those the method discards the hook itself (`@59-64`) and the reel pays nothing.
#[inline]
pub fn stops(holds_rod: bool, can_interact: bool, reach_sqr: f64) -> bool {
    !can_interact || !holds_rod || reach_sqr > REEL_REACH_SQR
}

// ============================================================================
// The rod: `FishingRodItem.use @0-222`, the throw and the reel
// ============================================================================

/// `Items.<clinit> @13036-13052`: `registerItem(FISHING_ROD, FishingRodItem::new, new
/// Item.Properties().durability(64).enchantable(1))` — the top of the rod's wear band.
pub const ROD_MAX_DAMAGE: i32 = 64;
/// `FishingHook.<init> @169-237`: every axis of the throw is `0.6 / length` plus
/// `random.triangle(0.5, 0.0103365)`, two `nextDouble`s of the hook's own random each.
pub const CAST_MEAN: f64 = 0.5;
pub const CAST_SPREAD: f64 = 0.0103365;
/// `FishingHook.shouldStopFishing @45-54`: `distanceToSqr(owner) > 1024.0`, thirty-two blocks.
pub const REEL_REACH_SQR: f64 = 1024.0;
/// `FishingHook.retrieve @29-443`: what one reel costs the rod, in the jar's own order.
pub const WEAR_NOTHING: i32 = 0;
pub const WEAR_BITE: i32 = 1;
pub const WEAR_GROUND: i32 = 2;
pub const WEAR_ITEM: i32 = 3;
pub const WEAR_BODY: i32 = 5;
/// `FishingRodItem.use @118-137` and `@64-83`: `FISHING_BOBBER_THROW` at `0.5` and
/// `FISHING_BOBBER_RETRIEVE` at `1.0`, both pitched `0.4f / (nextFloat * 0.4f + 0.8f)` off one
/// `level.getRandom().nextFloat`.
pub const CAST_VOLUME: f32 = 0.5;
pub const RETRACT_VOLUME: f32 = 1.0;

/// `FishingHook.<init> @169-237`: the three triangle draws the constructor spends, in axis order —
/// the argument `projectiles::fishing_cast` takes, so the spread is read here and the geometry
/// there.
#[inline]
pub fn cast_spread(draws: [f64; 6]) -> [f64; 3] {
    let axis = |first: f64, second: f64| crate::basis::body::triangle(CAST_MEAN, CAST_SPREAD, [first, second]);
    [axis(draws[0], draws[1]), axis(draws[2], draws[3]), axis(draws[4], draws[5])]
}

/// `FishingRodItem.use @118-137` / `@64-83`: the sound one click plays — `FISHING_BOBBER_THROW`
/// at `0.5` on the throw, `FISHING_BOBBER_RETRIEVE` at `1.0` on the reel, both pitched
/// `0.4f / (nextFloat * 0.4f + 0.8f)` off one `level.getRandom().nextFloat`. The law keeps no sound
/// store, so the two numbers and the draw they spend are the row.
#[inline]
pub fn bobber_sound(cast: bool, draw: f32) -> (f32, f32) {
    (if cast { CAST_VOLUME } else { RETRACT_VOLUME }, 0.4f32 / (draw * 0.4f32 + 0.8f32))
}

/// `FishingHook.retrieve @29-443`: the wear `FishingRodItem.use @27-41` hands to `hurtAndBreak`. The
/// ground is checked LAST and wins (`@430-438`), so a bobber lying on the floor costs `WEAR_GROUND`
/// whatever it holds; `bitten` is `nibble > 0`.
#[inline]
pub const fn reel_wear(held: Held, bitten: bool, on_ground: bool) -> i32 {
    if on_ground {
        WEAR_GROUND
    } else {
        match held {
            Held::Item => WEAR_ITEM,
            Held::Body => WEAR_BODY,
            Held::Nothing if bitten => WEAR_BITE,
            Held::Nothing => WEAR_NOTHING,
        }
    }
}

/// `ItemStack.applyDamage @13-22` + `setDamageValue @0-20` + `isBroken @0-20`: the wear band takes
/// `amount` clamped to `[0, 64]`, and the stack is destroyed when the band reaches its top. The
/// caller owns the three reads that come before it — `isDamageableItem` (an `UNBREAKABLE` rod has no
/// band), a creative player's `processDurabilityChange @9-21`, and Unbreaking
/// (`items::durability_change`).
pub fn wear_rod(rod: &mut Stock, amount: i32) -> bool {
    rod.amount = (rod.amount + amount).clamp(rod.lo, rod.hi);
    rod.hi > 0 && rod.full()
}

/// `EnchantmentHelper.getFishingTimeReduction @0-30` over `data/minecraft/enchantment/lure.json`
/// (`fishing_time_reduction` `add` `linear { base: 5.0, per_level_above_first: 5.0 }`), then
/// `FishingRodItem.use @154-165`: `(int)(reduction * 20.0f)`, the constructor's `lureSpeed`.
#[inline]
pub fn lure_speed_of(lure_level: i32) -> i32 {
    (items::linear(5.0, 5.0, lure_level).max(0.0) * 20.0f32) as i32
}

/// `EnchantmentHelper.getFishingLuckBonus @0-30` over `luck_of_the_sea.json`
/// (`fishing_luck_bonus` `add` `linear { base: 1.0, per_level_above_first: 1.0 }`):
/// `max(0, (int) sum)`, the constructor's `luck`.
#[inline]
pub fn luck_of(luck_level: i32) -> i32 {
    items::linear(1.0, 1.0, luck_level).max(0.0) as i32
}

/// One click of a fishing rod, as the pipeline and `FishingRodItem.use @0-222` read the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RodUseInput {
    /// `ServerPlayerGameMode.useItem @0-13`: a spectator's use never reaches the item.
    pub spectator: bool,
    /// `@14-28`: nor does a stack on cooldown. The rod never starts one (`FishingRodItem.use` names
    /// no `UseCooldown`), so this is the item-cooldown row's answer and not the rod's own.
    pub on_cooldown: bool,
    /// `player.fishing`: the bobber on the line, if any.
    pub hook: Option<Hook>,
    /// The rod's wear band, `Stock::new(damage, 0, ROD_MAX_DAMAGE)`.
    pub damage: Stock,
    /// `shouldStopFishing`'s own three reads: a rod in a hand, the owner able to interact, and the
    /// bobber's squared distance from them.
    pub holds_rod: bool,
    pub can_interact: bool,
    pub reach_sqr: f64,
    /// `player.getXRot()`, `getYRot()`, `getEyeY()` and its feet: the throw's aim and origin.
    pub x_rot: f32,
    pub y_rot: f32,
    pub owner_pos: Vec3,
    pub owner_eye_y: f64,
    /// The hook's own six `nextDouble`s, two per axis of the constructor's spread.
    pub draws: [f64; 6],
    /// The rod's two fishing enchantments, as levels.
    pub lure_level: i32,
    pub luck_level: i32,
}

/// What one click did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RodUse {
    /// The pipeline's gate: no sound, no draw, no wear.
    Pass,
    /// `player.fishing == null` (`@98-198`): the bobber leaves the hand at the constructor's spawn and
    /// velocity, the rod wears nothing, and the throw awards `ITEM_USED`.
    Cast { hook: Hook, lure_speed: i32, luck: i32 },
    /// `player.fishing != null` (`@7-95`): the line comes in and the hook is discarded. `wear` is
    /// `retrieve`'s own answer, `pull` is the impulse the hooked body takes (`pullEntity @10-47`),
    /// and `damage` is the rod's band after `hurtAndBreak`, `breaks` its top.
    Retract { wear: i32, pull: Option<Vec3>, damage: Stock, breaks: bool },
}

/// `FishingRodItem.use @0-222`: the gate, then one of the two branches. Every read the item makes of
/// the bobber — the wear, the pull, the constructor's spread — passes through here, so no caller
/// spells one of them a second time.
pub fn use_fishing_rod(input: &RodUseInput) -> RodUse {
    if input.spectator || input.on_cooldown {
        return RodUse::Pass;
    }
    let Some(hook) = input.hook else {
        let (pos, vel) = crate::projectiles::fishing_cast(
            input.x_rot,
            input.y_rot,
            input.owner_pos,
            input.owner_eye_y,
            cast_spread(input.draws),
        );
        return RodUse::Cast { hook: Hook::new(pos, vel), lure_speed: lure_speed_of(input.lure_level), luck: luck_of(input.luck_level) };
    };
    // `retrieve @0-28` answers 0 — and `shouldStopFishing @59-64` has already discarded the hook —
    // when the client, the owner or the rod's hand says so. The sound plays either way.
    let stopped = stops(input.holds_rod, input.can_interact, input.reach_sqr);
    let amount = if stopped { WEAR_NOTHING } else { reel_wear(hook.held, hook.nibble > 0, hook.on_ground) };
    let pull = if stopped {
        None
    } else {
        hook.holds_entity().then(|| crate::projectiles::fishing_pull_impulse(input.owner_pos, hook.pos))
    };
    let mut damage = input.damage;
    let breaks = wear_rod(&mut damage, amount);
    RodUse::Retract { wear: amount, pull, damage, breaks }
}

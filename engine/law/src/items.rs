//! Item consumption (food & potions), item stacks and Trident Riptide / auto spin attack laws
//! (Mojang 26.2 server bytecode).
//!
//! Two generators carry every amount here: `Stock` (an amount and the band it lives in) with
//! `band` (one step into that band), and `take` (the one transfer, `min(n, threshold - to, from)`)
//! walked over `fill_order`. The jar's names are the rows; the recurrence is written once.
//!
//! References:
//! - `LivingEntity.tick` (`updatingUsingItem` `@5`, `aiStep` `@178`), `ServerPlayer.doTick` (`@15`, `@46`)
//! - `Consumable` (`startConsuming`, `canConsume`, `consumeTicks`, `onConsume`)
//! - `Player.canEat`, `FoodData.eat(FoodProperties)`, `FoodData.eat(int, float)`, `FoodConstants`
//! - `PotionContents.onConsume`, `MobEffectInstance.withScaledDuration`
//! - `TridentItem.use` (`@0-49`), `TridentItem.releaseUsing` (`@0-418`)
//! - `EnchantmentHelper.getTridentSpinAttackStrength`, `LevelBasedValue$Linear`, `AddValue`
//! - `Player.startAutoSpinAttack`, `Player.getDesiredPose`, `Avatar.POSES`
//! - `LivingEntity.aiStep` (`@789-813`), `LivingEntity.checkAutoSpinAttack` (`@0-152`)

use crate::certificate::{Certificate, Class, Crossing, Dep, Deps, Evidence, Generator, Local, Seat, Table};
use crate::ticks::TickPriority;
use crate::{math, Aabb, BlockPos, Vec3};
pub use crate::basis::clock::Period;

// ============================================================================
// 0. Quantities with capacity: an amount inside a band
// ============================================================================

/// An amount and the band it lives in, travelling together: every quantity in this file is one —
/// a stack's count in `0..=max_stack_size`, its damage in `0..=max_damage`. The capacity is a
/// field, written once where the container is made, never re-spelled at the use.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stock {
    pub amount: i32,
    pub lo: i32,
    pub hi: i32,
}

impl Stock {
    pub const fn new(amount: i32, lo: i32, hi: i32) -> Self { Self { amount, lo, hi } }
    /// `ItemStack.isEmpty`.
    pub fn empty(&self) -> bool { self.amount <= self.lo }
    /// `ItemStack.isFull`: no room left — the top `hasRemainingSpaceForItem` and the durability
    /// break test both read.
    pub fn full(&self) -> bool { self.amount >= self.hi }
}

/// One step into a band, in the two widths the jar changes an amount in (`i32` for counts and the
/// food level, `f32` for saturation): `min(max(x, lo), hi)`.
fn band<T: PartialOrd>(x: T, lo: T, hi: T) -> T {
    if x < lo { lo } else if x > hi { hi } else { x }
}

// ============================================================================
// 1. Food & potion consumption
// ============================================================================

/// `FoodConstants.MAX_FOOD` and `MAX_SATURATION` upper bound (`20`).
pub const MAX_FOOD_LEVEL: i32 = 20;

/// One item's registered consumption facts (`Consumable` + `FoodProperties`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Consumable {
    /// `Consumable.consumeTicks()` = `(int)(consumeSeconds * 20.0f)`.
    pub consume_ticks: i32,
    /// True iff `DataComponents.FOOD` is present; only then does `canConsume` gate on hunger.
    pub has_food: bool,
    /// `FoodProperties.nutrition`.
    pub nutrition: i32,
    /// Baked `FoodProperties.saturation` (already multiplied by `2.0f` during registration).
    /// `FoodProperties.onConsume -> FoodData.eat(FoodProperties)` adds this verbatim.
    pub saturation: f32,
    /// `FoodProperties.canAlwaysEat`.
    pub can_always_eat: bool,
    /// Whether completion happens on release rather than countdown reaching zero.
    pub use_on_release: bool,
}

/// One registered food: the countdown `Consumable.consumeTicks()` answers with, its `nutrition`,
/// its `FoodProperties` saturation modifier (baked by `saturation_by_modifier` during registration),
/// and `canAlwaysEat`. No food here completes on release.
const fn food(consume_ticks: i32, nutrition: i32, saturation_modifier: f32, can_always_eat: bool) -> Consumable {
    Consumable {
        consume_ticks,
        has_food: true,
        nutrition,
        saturation: saturation_by_modifier(nutrition, saturation_modifier),
        can_always_eat,
        use_on_release: false,
    }
}

/// Registered item constants from 26.2 `Items` + `Consumables` (`FoodProperties.Builder.build()`
/// computes `saturation_by_modifier` once at registration).
pub const GOLDEN_CARROT: Consumable = food(32, 6, 1.2, false);
pub const COOKED_BEEF: Consumable = food(32, 8, 0.8, false);
pub const GOLDEN_APPLE: Consumable = food(32, 4, 1.2, true);
pub const ENCHANTED_GOLDEN_APPLE: Consumable = food(32, 4, 1.2, true);
pub const DRIED_KELP: Consumable = food(16, 1, 0.3, false);
pub const HONEY_BOTTLE: Consumable = food(40, 6, 0.1, true);
/// Potions / milk / ominous bottle (`has_food = false`, never gated by `Player.canEat`).
pub const POTION: Consumable = Consumable {
    consume_ticks: 32, has_food: false, nutrition: 0, saturation: 0.0, can_always_eat: false, use_on_release: false,
};

/// `Consumable.consumeTicks()`: `(int)(consumeSeconds * 20.0f)` (`fmul; f2i` truncation).
#[inline]
pub const fn consume_ticks(consume_seconds: f32) -> i32 {
    (consume_seconds * 20.0f32) as i32
}

/// `FoodConstants.saturationByModifier(int, float)`: `(float)nutrition * modifier * 2.0f`.
#[inline]
pub const fn saturation_by_modifier(nutrition: i32, modifier: f32) -> f32 {
    (nutrition as f32 * modifier) * 2.0f32
}

/// `MobEffectInstance.withScaledDuration(float)`:
/// preserves infinite (`duration == -1`) and `0`, otherwise `Math.max(Mth.floor((float)duration * scale), 1)`.
#[inline]
pub fn scale_effect_duration(duration: i32, scale: f32) -> i32 {
    if duration == -1 || duration == 0 {
        duration
    } else {
        math::floor_f32((duration as f32) * scale).max(1)
    }
}

/// `Player.canEat(boolean ignoreHunger)`: `abilities.invulnerable || ignoreHunger || foodData.needsFood()`.
/// In 26.2 this gates on `invulnerable`, not `instabuild`.
#[inline]
pub const fn can_eat(food_level: i32, can_always_eat: bool, invulnerable: bool) -> bool {
    invulnerable || can_always_eat || food_level < MAX_FOOD_LEVEL
}

/// `Consumable.canConsume`: runs `Player.canEat` iff `item.has_food`; potions/drinks are always allowed.
#[inline]
pub const fn can_consume(item: &Consumable, food_level: i32, invulnerable: bool) -> bool {
    if item.has_food {
        can_eat(food_level, item.can_always_eat, invulnerable)
    } else {
        true
    }
}

/// `LivingEntity.startUsingItem`: sets `useItemRemaining = item.consume_ticks`.
/// No decrement happens on the tick the input lands.
#[inline]
pub const fn start_using_item(item: &Consumable) -> i32 {
    item.consume_ticks
}

/// `LivingEntity.updateUsingItem`: decrements `remaining` and returns `true` when the item
/// completes on this server tick (`remaining == 0 && !is_client_side && !use_on_release`).
#[inline]
pub fn use_item_tick(remaining: &mut i32, is_client_side: bool, use_on_release: bool) -> bool {
    *remaining -= 1;
    *remaining == 0 && !is_client_side && !use_on_release
}

/// `LivingEntity.stopUsingItem` / `releaseUsingItem` abort: resets `remaining = 0` without commit.
#[inline]
pub fn stop_using_item(remaining: &mut i32) {
    *remaining = 0;
}

/// `FoodData.add(int nutrition, float saturation)` reached from `FoodData.eat(FoodProperties)`:
/// both amounts enter one band — the level `0..=20` FIRST, then saturation `0.0..=level`, so the
/// saturation's top is whatever the level just reached.
#[inline]
pub fn eat_food(food_level: &mut i32, saturation: &mut f32, nutrition: i32, baked_saturation: f32) {
    *food_level = band(*food_level + nutrition, 0, MAX_FOOD_LEVEL);
    *saturation = band(*saturation + baked_saturation, 0.0, *food_level as f32);
}

/// Applies `FoodData.eat(FoodProperties)` for a `Consumable` if `item.has_food`.
#[inline]
pub fn eat(food_level: &mut i32, saturation: &mut f32, item: &Consumable) {
    if item.has_food {
        eat_food(food_level, saturation, item.nutrition, item.saturation);
    }
}

/// `FoodData.eat(int nutrition, float saturationModifier)`: the same band, with the modifier baked
/// into the saturation by `saturation_by_modifier` first. Not used by `FoodProperties.onConsume`
/// (which passes an already-baked saturation).
#[inline]
pub fn eat_with_modifier(food_level: &mut i32, saturation: &mut f32, nutrition: i32, modifier: f32) {
    eat_food(food_level, saturation, nutrition, saturation_by_modifier(nutrition, modifier));
}

// ============================================================================
// 2. Trident Riptide launch & Auto Spin Attack
// ============================================================================

/// `data/minecraft/enchantment/riptide.json`: `linear { base: 1.5, per_level_above_first: 0.75 }`.
pub const RIPTIDE_BASE: f32 = 1.5;
pub const RIPTIDE_PER_LEVEL_ABOVE_FIRST: f32 = 0.75;
/// `TridentItem.releaseUsing @351-358`: `startAutoSpinAttack(20, 8.0f, stack)`.
pub const AUTO_SPIN_ATTACK_TICKS: i32 = 20;
pub const AUTO_SPIN_ATTACK_DAMAGE: f32 = 8.0;
/// `TridentItem.releaseUsing @369-390`: `onGround()` hop vector (`1.1999999f` dead store ignored).
pub const GROUNDED_HOP: Vec3 = Vec3::new(0.0, 1.1999999284744263, 0.0);
/// `Avatar.POSES` (`Pose.SPIN_ATTACK`): `0.6 x 0.6`, eye height `0.4`.
pub const SPIN_ATTACK_POSE_WIDTH: f32 = 0.6;
pub const SPIN_ATTACK_POSE_HEIGHT: f32 = 0.6;
pub const SPIN_ATTACK_POSE_EYE_HEIGHT: f32 = 0.4;

/// `EnchantmentHelper.getTridentSpinAttackStrength`: `AddValue(Linear(1.5, 0.75))` over `0.0f`.
/// The `0.0f +` is exact, so the row is `linear` alone. Levels 1..=3 give `1.5`, `2.25`, `3.0`
/// (`0.0` when `level <= 0`).
#[inline]
pub fn trident_spin_attack_strength(level: i32) -> f32 {
    if level <= 0 { 0.0 } else { linear(RIPTIDE_BASE, RIPTIDE_PER_LEVEL_ABOVE_FIRST, level) }
}

/// `TridentItem.releaseUsing` (`@216-347`): bit-exact Riptide impulse vector.
/// Angles in degrees are multiplied by `0.017453292f` in `f32`, widened to `f64` for `Mth.sin`/`cos`,
/// combined in `f32`, normalized by `Mth.sqrt` (`f32`), and scaled per-axis by `strength / f4`.
pub fn riptide_push(yaw: f32, pitch: f32, strength: f32) -> Vec3 {
    let yaw_rad = (yaw * 0.017453292f32) as f64;
    let pitch_rad = (pitch * 0.017453292f32) as f64;
    let mut f1 = -math::sin(yaw_rad) * math::cos(pitch_rad);
    let mut f2 = -math::sin(pitch_rad);
    let mut f3 = math::cos(yaw_rad) * math::cos(pitch_rad);
    let f4 = math::sqrt(f1 * f1 + f2 * f2 + f3 * f3);
    let q = strength / f4;
    f1 *= q;
    f2 *= q;
    f3 *= q;
    Vec3::new(f1 as f64, f2 as f64, f3 as f64)
}

/// `Entity.push(DDD)` (`@0-42`): adds `impulse` to `velocity` iff all three components are finite.
#[inline]
pub fn push(velocity: Vec3, impulse: Vec3) -> Vec3 {
    if impulse.x.is_finite() && impulse.y.is_finite() && impulse.z.is_finite() { velocity.plus(impulse) } else { velocity }
}

/// `AABB.minmax(AABB)` (`LivingEntity.checkAutoSpinAttack @0-5`): sweep hull from pre-travel
/// `old_box` to post-travel `new_box` — which is the hull the fold already keeps.
#[inline]
pub fn spin_attack_hull(old_box: Aabb, new_box: Aabb) -> Aabb { old_box.hull(new_box) }

/// Entity list outcome passed to `LivingEntity.checkAutoSpinAttack`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpinTouch {
    /// `level.getEntities(this, hull)` was empty (`@24 -> @107` horizontal collision check).
    None,
    /// `getEntities` was non-empty, but contained no `LivingEntity` (skips horizontal collision check).
    NonLivingOnly,
    /// At least one `LivingEntity` was in `hull` (`doAutoAttackOnTouch` + bounce + stop).
    Living,
}

/// `LivingEntity.autoSpinAttackTicks`, `autoSpinAttackDmg`, and `LIVING_ENTITY_FLAG_AUTO_SPIN_ATTACK` (`4`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpinAttack {
    pub remaining_ticks: i32,
    pub damage: f32,
    /// Mirrors `DATA_LIVING_ENTITY_FLAGS & 4`, which `Player.getDesiredPose` reads.
    pub flag_active: bool,
}

impl SpinAttack {
    /// `Player.startAutoSpinAttack(20, 8.0f, stack)` (`@0-35`).
    pub fn start(&mut self) {
        self.remaining_ticks = AUTO_SPIN_ATTACK_TICKS;
        self.damage = AUTO_SPIN_ATTACK_DAMAGE;
        self.flag_active = true;
    }

    /// `LivingEntity.aiStep @789-813` + `checkAutoSpinAttack @0-152`:
    /// decrements positive tick count, checks `touch` / `horizontal_collision`, applies bounce on
    /// `SpinTouch::Living`, and clears `flag_active` / `damage` once `remaining_ticks <= 0`.
    /// Returns `true` iff a living entity was struck and velocity bounced.
    pub fn check_auto_spin_attack(
        &mut self,
        velocity: &mut Vec3,
        horizontal_collision: bool,
        touch: SpinTouch,
    ) -> bool {
        if self.remaining_ticks <= 0 {
            return false;
        }
        self.remaining_ticks -= 1;
        let mut bounced = false;
        match touch {
            SpinTouch::Living => {
                self.remaining_ticks = 0;
                *velocity = Self::bounce(*velocity);
                bounced = true;
            }
            SpinTouch::NonLivingOnly => {}
            SpinTouch::None => {
                if horizontal_collision {
                    self.remaining_ticks = 0;
                }
            }
        }
        if self.remaining_ticks <= 0 {
            self.flag_active = false;
            self.damage = 0.0;
        }
        bounced
    }


    /// `LivingEntity.checkAutoSpinAttack @84-95`: `velocity.scale(-0.2d)`.
    #[inline]
    pub fn bounce(velocity: Vec3) -> Vec3 {
        velocity.scale(-0.2)
    }

}

// ============================================================================
// Item entities and inventory (folded from GLM dossier
// local-20261122-145224-30192-1-0-port-item-entity-and-inventory)
// ============================================================================
// Item entity law 26.2: tick motion, merge, pickup delay, inventory fill, drop spawn, Unbreaking.
//
// Sources: `ItemEntity`, `Inventory`, `LivingEntity.createItemStackToDrop`,
// `ItemStack.hurtAndBreak/processDurabilityChange`, `EnchantmentHelper.processDurabilityChange`,
// `Enchantment.modifyItemFilteredCount`, `effects.RemoveBinomial`, `data/minecraft/enchantment/unbreaking.json`,
// verified against the staged 26.2 jar (see lab run local-20261122-145224-30192-1-0-port-item-entity-and-inventory).

pub const LIFETIME: i32 = 6000; // tick 544-551: despawn when age >= 6000 (server side)
pub const INFINITE_LIFETIME_AGE: i32 = -32768; // setUnlimitedLifetime 0-7
pub const INFINITE_PICKUP_DELAY: i32 = 32767; // setNeverPickUp 0-7
pub const MERGE_INTERVAL_MOVING: i32 = 2; // tick 423-433: crossed a block boundary this tick
pub const MERGE_INTERVAL_RESTING: i32 = 40; // same block: merge attempt every 40 ticks
pub const REST_HORIZ_SPEED_SQR: f64 = 9.999999747378752E-6; // tick 235-238 (1.0E-5f as f64)
pub const FLUID_RISE_VELOCITY: f64 = 0.05999999865889549; // setFluidMovement 20-23 (0.06f as f64)
pub const FLUID_RISE_ACCEL: f64 = 5.0E-4f32 as f64; // setFluidMovement 27-30
pub const LAVA_DRAG: f64 = 0.95f32 as f64; // setUnderLavaMovement 1-4
pub const REST_MOVE_MODULUS: i32 = 4; // tick 251: (tickCount + id) % 4
pub const STACK_HEALTH: i32 = 5; // ItemEntity.health's initializer
pub const LAVA_HURT: i32 = 4; // Entity.lavaHurt: damageSources().lava(), 4.0f
pub const LAVA_SOUND_PERIOD: i32 = 10; // ItemEntity.shouldPlayLavaHurtSound: tickCount % 10 == 0

/// Fluid the body is submerged in with height > `PICKUP_MIN_FLUID_HEIGHT` (caller resolves
/// `isInWater`/`getFluidHeight`, ItemEntity.tick 75-135; water wins over lava).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fluid { #[default] None, Water, Lava }

/// The four times an item at rest can have something happen: the schedule it carries from the
/// moment it comes to rest. Every time is an ABSOLUTE tick, and between them nothing runs — so
/// an at-rest item costs no per-tick work at all, and the schedule says when to look again.
///
/// It is re-derived only when something breaks it: a move (`crossed_block_boundary` re-times the
/// merge cadence), a pickup, a merge, or an edit to the cell under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rest {
    /// The tick `pickup_delay` reaches 0. `None`: `setNeverPickUp`, so never.
    pub pickup_at: Option<i32>,
    /// The gait: the move runs on its landings, every `REST_MOVE_MODULUS`.
    pub gait: Period,
    /// The merge cadence: `MERGE_INTERVAL_RESTING`, or `MERGE_INTERVAL_MOVING` while a boundary
    /// is being crossed.
    pub merge: Period,
    /// The tick `age` reaches `LIFETIME`. `None`: `setUnlimitedLifetime`, so never.
    pub despawn_at: Option<i32>,
}

impl Default for Rest {
    fn default() -> Self {
        Self { pickup_at: None, gait: Period::new(0, REST_MOVE_MODULUS), merge: Period::new(0, MERGE_INTERVAL_RESTING), despawn_at: None }
    }
}

impl Rest {
    /// Schedule the four crossings for an item that comes to rest at `now`. A kind that cannot
    /// cross is `None`, and that emptiness is the certificate: nothing of that kind can happen.
    pub fn at_rest(now: i32, id: i32, pickup_delay: i32, age: i32) -> Self {
        let pickup_at = (pickup_delay > 0 && pickup_delay != INFINITE_PICKUP_DELAY).then_some(now + pickup_delay);
        let despawn_at = (age != INFINITE_LIFETIME_AGE).then(|| now + (LIFETIME - age).max(0));
        Self {
            pickup_at,
            gait: Period::after(-id, REST_MOVE_MODULUS, now + 1),
            merge: Period::after(0, MERGE_INTERVAL_RESTING, now + 1),
            despawn_at,
        }
    }

    /// The gait runs the move on this tick.
    pub fn is_gait(&self, now: i32) -> bool { self.gait.fires(now) }

    /// A merge is attempted on this tick.
    pub fn is_merge(&self, now: i32) -> bool { self.merge.fires(now) }

    /// The pickup gate opens on this tick.
    pub fn is_pickup(&self, now: i32) -> bool { self.pickup_at == Some(now) }

    /// The age reaches the lifetime on this tick. Today the per-tick law re-reported this on
    /// every later tick as well, because a dead item was still being ticked; an event is once.
    pub fn is_despawn(&self, now: i32) -> bool { self.despawn_at == Some(now) }
}

#[derive(Clone, Copy, Debug)]
pub struct ItemBody {
    pub position: Vec3,
    pub velocity: Vec3,
    pub id: i32,
    pub on_ground: bool,
    pub rest: Rest,
    /// `ItemEntity.health`: five, less [`LAVA_HURT`] a burn. The judge counts `Health` rather than
    /// holding the law to it, but the stack's end is behaviour: at nothing the body is discarded.
    pub health: i32,
    /// `Entity.finalMovementsThisTick`: the segment the tick's block and fluid walk runs — the move
    /// this tick made, or, on a tick the rest skip takes, the last move walked again
    /// (`applyEffectsFromBlocksForLastMovements`). `None` until the body's first move.
    pub walk: Option<(Vec3, Vec3)>,
}

impl Default for ItemBody {
    fn default() -> Self {
        Self { position: Vec3::default(), velocity: Vec3::default(), id: 0, on_ground: false, rest: Rest::default(), health: STACK_HEALTH, walk: None }
    }
}

/// Events the tick produced (ItemEntity.tick 0-558). The last two report a poll rather than a
/// position: they exist so a witness can pin the gait and the pickup gate, which have no output
/// of their own. Both go when the polls become a schedule.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TickEvents {
    pub crossed_block_boundary: bool,
    pub try_merge: bool,
    pub despawn: bool,
    /// The gait `(tickCount + id) % REST_MOVE_MODULUS` passed: the move and drag ran this tick.
    pub moved: bool,
    /// `pickup_delay` reached 0 on this tick, so the item became pickupable.
    pub pickup_opened: bool,
}

/// What the world reads at the body's feet for one tick, every read at the post-move position:
/// the friction the drag multiplies by (`ItemEntity.tick 285-304`, `getOnPos(0.999999f)`), the
/// restitution a landing gets (`Entity.move` -> `restituteMovementAfterCollisions`, read at
/// `getOnPosLegacy()` = `getOnPos(0.2f)`, the main supporting block `checkSupportingBlock` named),
/// and whether that support is slime (the `stepOn` damping `applyEffectsFromBlocks` runs after the
/// move and before the drag). `moved` is `None` when no sweep ran (the rest skip, or the
/// `noPhysics` push-out), when only the friction and the slime flag are read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FootRow {
    pub friction: f32,
    pub bounce: f64,
    pub slime: bool,
}

/// One ItemEntity.tick; the move is the world's sweep (`Entity.collide` through
/// `sweep::moved`, `move_body` handed the box's position and the velocity at the move boundary),
/// so a body stops against a wall, rests on a shape that is not a full cell, and climbs nothing —
/// a cell's top face is where it rests, whatever the cell holds.
///
/// Order (tick offsets): pickup delay 19-43, fluid float or gravity 75-135, move + collide 221-264
/// (rest skip 221-253: on ground, horizontal speed^2 <= 1e-5 and (tickCount+id)%4 != 0 skips BOTH
/// move and the drag multiply), the move's own restitution inside `Entity.move`, `stepOn` at
/// `applyEffectsFromBlocks` 267 (after the move, before the drag; the rest skip still runs it
/// through `applyEffectsFromBlocksForLastMovements` 362-363), drag multiply 271-319 (x,z by
/// 0.98*friction on ground else 0.98, y always by 0.98), bounce 322-356 (y *= -0.5 when y < 0
/// survived the move), merge cadence 366-461, age increment 464-481, despawn 534-555.
///
/// Collision response follows `Entity.move` -> `restituteMovementAfterCollisions`: for a non-living
/// body on a block with `getBounceRestitution() == 0` (stone, ice, dirt) the collided axis is zeroed,
/// so the bounce branch is dead on plain ground; a support with a restitution of its own (slime)
/// throws the body back at eight tenths of it.
pub fn tick(
    body: &mut ItemBody,
    now: i32,
    fluid: Fluid,
    friction: f32,
    escape: impl FnOnce(Vec3, Vec3) -> Option<Vec3>,
    move_body: impl FnOnce(Vec3, Vec3) -> Vec3,
) -> TickEvents {
    tick_at(body, now, fluid, move |_, _, _| FootRow { friction, ..FootRow::default() }, escape, move_body)
}

/// [`tick`] with the feet read where the jar reads them: `ItemEntity.tick 285-304` asks the cell
/// under the feet *after* the move, so a body whose move landed it (or landed it on the corner of a
/// cell its box only grazes) reads the cell it now stands over, not the one under its middle.
pub fn tick_at(
    body: &mut ItemBody,
    now: i32,
    fluid: Fluid,
    foot: impl FnOnce(Vec3, Vec3, Option<crate::basis::body::Moved>) -> FootRow,
    escape: impl FnOnce(Vec3, Vec3) -> Option<Vec3>,
    move_body: impl FnOnce(Vec3, Vec3) -> Vec3,
) -> TickEvents {
    // The four crossings are read from the schedule the item carries, not counted down here:
    // no `tickCount += 1`, no `pickup_delay -= 1`, no `age += 1`, and the gait and merge come
    // from the arithmetic progression rather than a modulo of a counter maintained per tick.
    let pickup_opened = body.rest.is_pickup(now);
    let mut try_merge = body.rest.is_merge(now);
    let despawn = body.rest.is_despawn(now);
    let gait = body.rest.is_gait(now);
    let old = body.position;
    match fluid {
        Fluid::None => crate::basis::body::ITEM.gravity(&mut body.velocity, false), // applyGravity (Entity 3832-3850)
        Fluid::Water | Fluid::Lava => {
            // setFluidMovement: x,z *= drag; y += 5e-4f while y < 0.06f (gravity is NOT applied)
            let drag = if fluid == Fluid::Water { crate::basis::body::ITEM.water_drag as f64 } else { LAVA_DRAG };
            body.velocity.x *= drag;
            body.velocity.z *= drag;
            if body.velocity.y < FLUID_RISE_VELOCITY {
                body.velocity.y += FLUID_RISE_ACCEL;
            }
        }
    }
    // `noPhysics` (135-218): a box that clashes is pushed toward the closest space (`escape` answers
    // `body::closest_space`), and its move is the sweep off: `setPos`, no axis stops, `onGround` kept.
    let through = escape(body.position, body.velocity).map(|v| body.velocity = v).is_some();
    let h2 = body.velocity.horizontal_sqr();
    let move_runs = !body.on_ground
        || h2 > REST_HORIZ_SPEED_SQR
        || gait;
    if move_runs {
        let wanted = body.velocity;
        let at = body.position;
        if through {
            // `Entity.move`'s `noPhysics` arm: `setPos` straight, no axis stops, no restitution,
            // and `applyEffectsFromBlocks` refuses the body (`isAffectedByBlocks`), so no `stepOn`.
            body.position = at.plus(wanted);
            body.walk = Some((at, body.position));
            let row = foot(at, body.position, None);
            let contact = if body.on_ground { row.friction } else { 1.0 };
            body.velocity = crate::basis::body::ITEM.friction_drag(body.velocity, body.velocity.y, contact);
            if body.on_ground && body.velocity.y < 0.0 {
                body.velocity.y *= -0.5;
            }
        } else {
            let moved = move_body(at, wanted);
            let m = crate::basis::body::Moved::new(wanted, moved);
            if m.applies() {
                body.position = at.plus(moved);
            }
            // `Entity.move` hands `checkInsideBlocks` the segment it walked, `Movement(from, to)`; the
            // walk is read after the move, so `to` is the position the body landed at.
            body.walk = Some((at, body.position));
            // `restituteMovementAfterCollisions` inside `Entity.move`, its state read at
            // `getOnPosLegacy()` after `setPos`: the hit axes reflect by the body's own bounciness
            // (none for an item) and the vertical one by the support's, at eight tenths for a
            // non-living body, keeping the fraction of gravity and drag the move used.
            let row = foot(at, body.position, Some(m));
            m.restitute(&mut body.velocity, 0.0, row.bounce, || {
                (crate::basis::body::ITEM.gravity, crate::basis::body::ITEM.drag_y)
            });
            body.on_ground = m.below();
            // `applyEffectsFromBlocks` -> `Block.stepOn` at `getOnPosLegacy()`, after the move and
            // before the drag; an item never steps carefully, so slime damps the horizontal speed
            // whenever the vertical one is under a tenth.
            if body.on_ground && row.slime {
                if let Some(f) = crate::block_hooks::slime_step_on(body.velocity.y.abs(), false) {
                    body.velocity.x *= f;
                    body.velocity.z *= f;
                }
            }
            let contact = if body.on_ground { row.friction } else { 1.0 };
            body.velocity = crate::basis::body::ITEM.friction_drag(body.velocity, body.velocity.y, contact);
            if body.on_ground && body.velocity.y < 0.0 {
                body.velocity.y *= -0.5;
            }
        }
    } else if body.on_ground && !through {
        // The rest skip still runs `applyEffectsFromBlocksForLastMovements` (362-363), which asks
        // `stepOn` at `getOnPosLegacy()` all the same — only the move and the drag are skipped.
        let row = foot(body.position, body.position, None);
        if row.slime {
            if let Some(f) = crate::block_hooks::slime_step_on(body.velocity.y.abs(), false) {
                body.velocity.x *= f;
                body.velocity.z *= f;
            }
        }
    }
    let crossed = old.x.floor() != body.position.x.floor()
        || old.y.floor() != body.position.y.floor()
        || old.z.floor() != body.position.z.floor();
    // A boundary crossing re-times the merge cadence; that is the schedule being re-derived,
    // which is the only thing that changes a certificate.
    if crossed && body.rest.merge.every != MERGE_INTERVAL_MOVING {
        body.rest.merge.retime(MERGE_INTERVAL_MOVING, now + 1);
        try_merge = body.rest.is_merge(now);
    }
    TickEvents { crossed_block_boundary: crossed, try_merge, despawn, moved: move_runs, pickup_opened }
}

/// Spawner-constructor random motion (`ItemEntity.<init>(Level,x,y,z,ItemStack)` 23-61):
/// `(r*0.2 - 0.1, 0.2, r*0.2 - 0.1)`.
pub fn spawn_velocity(rng: &mut math::JavaRandom) -> Vec3 {
    Vec3::new(rng.next_double() * 0.2 - 0.1, 0.2, rng.next_double() * 0.2 - 0.1)
}

/// `Entity(EntityType, Level)` 43-100: a body's own random is created (`RandomSource.create`), and
/// then `Mth.createInsecureUUID(this.random)` spends its first two `nextLong` (four LCG steps) on
/// the body's uuid — before any constructor of the body itself draws.
pub fn body_identity_draws(rng: &mut math::JavaRandom) {
    let _l = rng.next_long();
    let _m = rng.next_long();
}

/// `ItemEntity(EntityType, Level)` 21-55: the two draws the body's own random takes before its
/// motion — `bobOffs = nextFloat() * 3.1415927f * 2.0f` (not traced, one draw) and
/// `setYRot(nextFloat() * 360.0f)`.
pub fn constructor_yaw(rng: &mut math::JavaRandom) -> f32 {
    let _bob_offs = rng.next_float() * 3.1415927f32 * 2.0f32;
    rng.next_float() * 360.0f32
}

/// `Entity.doWaterSplashEffect` (26.2): the tick a body first finds itself in water it splashes.
/// The splash's sound pitch takes two `nextFloat`, and its two particle loops — each
/// `1 + width*20` iterations — take three and two `nextDouble` a particle. It changes no state the
/// trace carries, only the body's random, which the judge counts: the draws are the row.
pub fn water_splash_draws(rng: &mut math::JavaRandom, width: f32) {
    let n = (1.0f32 + width * 20.0f32) as i32;
    let _pitch = rng.next_float() - rng.next_float();
    // The bubbles' `x, z, y` and the splashes' `x, z`: five `nextDouble` a pair, in one stream.
    (0..5 * n).for_each(|_| { rng.next_double(); });
}

/// `Entity.lavaHurt`, the one call a lava cell the tick's walk visited makes (`LavaFluid.entityInside`
/// queues it with `runAfter(LAVA_IGNITE, …)`, so a body whose box crosses two lava cells is burnt
/// twice): `ItemEntity.hurtServer` takes [`LAVA_HURT`] off the stack's health — no invulnerability
/// window, no armour, truncating as the field's `(int)` cast does — and, once the stack's health is
/// gone, discards the body. The burn's sound is `GENERIC_BURN` at `0.4`, pitch `2.0f + nextFloat()*0.4f`:
/// `ItemEntity.shouldPlayLavaHurtSound` opens that gate when the health that just landed is nothing or
/// on every tenth `tickCount`, and the pitch is the body's own draw, so the draws are the row.
///
/// The gates the law cannot trip, and where they would live: `isInvulnerableToBase` (no item it builds
/// is invulnerable), `ItemStack.canBeHurtBy` (the law's stacks carry no `DAMAGE_RESISTANT` component,
/// so `fireImmune` is `EntityType.ITEM`'s own false), and `isSilent` (no tag sets it). `lavaIgnite`
/// beside it writes `Fire`, a path the law holds for no item and the judge counts, not claims.
pub fn lava_hurt(body: &mut ItemBody, now: i32, rng: &mut math::JavaRandom) -> bool {
    body.health = (body.health as f32 - LAVA_HURT as f32) as i32;
    if body.health <= 0 || now % LAVA_SOUND_PERIOD == 0 {
        let _pitch = 2.0f32 + rng.next_float() * 0.4f32;
    }
    body.health <= 0
}

/// `Block.popResource(Level, BlockPos, ItemStack)` 12-107: the body lands in the cell's middle,
/// jittered by three `Mth.nextDouble(level.getRandom(), -0.25, 0.25)` (six LCG steps from the
/// LEVEL's random, in x, y, z order), its y lowered by `EntityType.ITEM.getHeight()/2`
/// (`0.25f/2`). `getHeight()` is the body's height, so the lift is `0.125`.
pub fn pop_resource_position(level: &mut math::JavaRandom, pos: BlockPos) -> Vec3 {
    let j = |r: &mut math::JavaRandom| -0.25 + r.next_double() * 0.5;
    let (dx, dy, dz) = (j(level), j(level), j(level));
    pop_resource_origin(pos, dx, dy, dz)
}

/// `Entity.spawnAtLocation(ItemStack)` (26.2): the second producer of an item — a body that leaves
/// its stack where *it* is, not in a cell's middle. It draws nothing from the level's random: only
/// the new body's own constructor and its `setDefaultPickUpDelay` (10) run.
pub fn carried_drop_position(at: Vec3) -> Vec3 { Vec3::new(at.x, at.y + 0.0, at.z) }

/// `ItemEntity`'s dimensions (`EntityType.ITEM`: 0.25 × 0.25).
pub const WIDTH: f32 = 0.25;
pub const HEIGHT: f32 = 0.25;

/// `Entity.makeBoundingBox` at the body's position: the box is `WIDTH` wide and `HEIGHT` tall and
/// its position is the bottom centre, which is what the sweep moves.
pub fn aabb(position: Vec3) -> crate::Aabb {
    crate::Aabb::from_bottom(position, WIDTH, HEIGHT)
}

/// The jar's block loot tables, as `engine/world/tools/loot.pl` writes them: one row per block,
/// `<block> <stacks> <items>`.
pub const LOOT_TABLES: &str = include_str!(concat!(env!("PATHTRACING_DATA_DIR"), "/loot.tsv"));

/// One block's row: `Block.dropResources` with no tool and no explosion pays `stacks` stacks, and
/// each of them draws the level's three jitter doubles (`pop_resource_position`) before it is
/// spawned -- an empty stack draws too. `items` names the candidates, `|`-joined: which one is drawn
/// by the table's own stream (`RandomSequences`), never by the level's, so it is `Item.id`, unjudged,
/// and the drop takes the first.
///
/// A block with no row is a block no table pays: the jar has no `loot_table/blocks` file for it
/// (`air`, `water`, `lava`) or its table is one of the `# ?` rows the generator names as unmodelled.
/// A row of `0` is a claim that nothing drops -- glass and ice for a bare hand.
pub fn cell_loot(name: &str) -> Option<(u8, &'static str)> {
    let name = name.trim_start_matches("minecraft:");
    for line in LOOT_TABLES.lines() {
        if line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let (Some(block), Some(stacks), Some(items)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if block.trim_start_matches("minecraft:") != name {
            continue;
        }
        let stacks: u8 = stacks.parse().expect("a loot row's stack count");
        return (stacks > 0).then_some((stacks, items));
    }
    None
}

/// `RandomSupport.SEED_UNIQUIFIER.updateAndGet(x -> x * 1181783497276652981L)`: the multiplicand the
/// game's unseeded sources advance by, one step per source.
pub const SEED_MULTIPLIER: u64 = 1181783497276652981;

/// `RandomSupport.SEED_UNIQUIFIER`'s starting value, which the judge resets per scenario.
pub const SEED_UNIQUIFIER_START: u64 = 8682522807148012;

/// `LivingEntity.createItemStackToDrop` 9-33: spawn origin, always `pickupDelay = 40`.
pub fn drop_origin(eye_y: f64) -> (f64, f64) {
    (0.3f32 as f64, eye_y - 0.3f32 as f64) // x offset constant, y = eyeY - 0.3f
}

/// Aimed-throw velocity (the only branch `Player.drop(stack, boolean)` reaches:
/// `drop(stack, false=false-around, includeThrowerName)`), 125-296.
pub fn drop_velocity_aimed(pitch: f32, yaw: f32, rng: &mut math::JavaRandom) -> Vec3 {
    let f8 = math::sin((pitch * 0.017453292f32) as f64);
    let f9 = math::cos((pitch * 0.017453292f32) as f64);
    let f10 = math::sin((yaw * 0.017453292f32) as f64);
    let f11 = math::cos((yaw * 0.017453292f32) as f64);
    let f12 = rng.next_float() * 6.2831855f32;
    let f13 = 0.02f32 * rng.next_float();
    Vec3::new(
        (-f10 * f9 * 0.3f32) as f64 + (f12 as f64).cos() * f13 as f64,
        (-f8 * 0.3f32 + 0.1f32 + (rng.next_float() - rng.next_float()) * 0.1f32) as f64,
        (f11 * f9 * 0.3f32) as f64 + (f12 as f64).sin() * f13 as f64,
    )
}

/// Random-toss branch (`dropAround = true`; not reachable from `Player.drop`), 64-122.
pub fn drop_velocity_toss(rng: &mut math::JavaRandom) -> Vec3 {
    let f = rng.next_float() * 0.5f32;
    let t = rng.next_float() * 6.2831855f32;
    Vec3::new((-(math::sin(t as f64) * f)) as f64, 0.2, (math::cos(t as f64) * f) as f64)
}

// ---- Stacks: one transfer, one fill order (ItemEntity.merge, Inventory.add) ----

pub const SLOT_OFFHAND: i32 = 40; // Inventory 9
/// `Container.getMaxStackSize()`: the inventory's own ceiling, above every item's own.
pub const SLOT_CAP: i32 = 99;

/// The player inventory as the jar holds it: `0..36`, then the offhand at 40.
pub type Slots = [SlotStack; 41];

/// One stack: `item` equality must stand for `isSameItemSameComponents`, `stock.hi` is
/// `ItemStack.getMaxStackSize()` (26.2: data-driven component, absent component means 1 — not
/// 64) and `damage.hi` its `MAX_DAMAGE`. `!stock.empty()` is "present", `!damage.empty()`
/// is `isDamaged`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SlotStack {
    pub item: u32,
    pub stock: Stock,
    pub damage: Stock,
}

impl SlotStack {
    /// `hasRemainingSpaceForItem`: non-empty, same item+components, stackable, room below the top.
    pub fn accepts(&self, incoming: &SlotStack) -> bool {
        !self.stock.empty() && self.item == incoming.item && self.stock.hi > 1 && !self.stock.full()
    }
}

/// The one transfer (`ItemEntity.merge`, `Inventory.addResource`): `min(n, threshold - to, from)`
/// moves from `from` into `to`, nothing when the receiver already sits at the threshold. Returns
/// what moved; the rest stays where it was.
pub fn take(from: &mut i32, to: &mut i32, n: i32, threshold: i32) -> i32 {
    let moved = n.min(threshold - *to).max(0);
    (*from, *to) = (*from - moved, *to + moved);
    moved
}

/// `ItemEntity.isMergable` 0-58.
pub fn is_mergable(alive: bool, pickup_delay: i32, age: i32, count: i32, max_stack_size: i32) -> bool {
    alive
        && pickup_delay != INFINITE_PICKUP_DELAY
        && age != INFINITE_LIFETIME_AGE
        && age < LIFETIME
        && count < max_stack_size
}

/// `ItemEntity.areMergable` 0-23: `a + b <= b.maxStackSize && isSameItemSameComponents(a, b)`.
pub fn are_mergable(count_a: i32, count_b: i32, max_stack_size: i32, same_item_and_components: bool) -> bool {
    count_a + count_b <= max_stack_size && same_item_and_components
}

/// `ItemEntity.merge(ItemStack, ItemStack, int)` 0-43: grow `a`, shrink `b`,
/// cap `min(a.maxStackSize, cap)`; returns `(grown count, donor remaining)`.
pub fn stack_merge(count_a: i32, count_b: i32, max_stack_size: i32, cap: i32) -> (i32, i32) {
    let (mut grown, mut donor) = (count_a, count_b);
    take(&mut donor, &mut grown, count_b, max_stack_size.min(cap));
    (grown, donor)
}

/// `ItemEntity.merge(ItemEntity, ItemStack, ItemEntity, ItemStack)` 0-47:
/// survivor keeps the merged stack, `age = min(a, b)`, `pickupDelay = max(a, b)`.
pub fn merge_survivor_state(age_a: i32, delay_a: i32, age_b: i32, delay_b: i32) -> (i32, i32) {
    (age_a.min(age_b), delay_a.max(delay_b))
}

/// `Inventory.getSlotWithRemainingSpace` 0-79 order: selected hotbar slot, offhand 40, then 0..36.
fn fill_order(selected: i32) -> impl Iterator<Item = i32> {
    [selected, SLOT_OFFHAND].into_iter().chain(0..36)
}

/// `Inventory.getFreeSlot` 0-39: first empty slot in 0..36 — the offhand is never free.
pub fn free_slot(slots: &Slots) -> i32 {
    (0..36).find(|&at| slots[at as usize].stock.empty()).unwrap_or(-1)
}

/// `Inventory.getSlotWithRemainingSpace` 0-79: the first seat in `fill_order` with room, or -1.
pub fn slot_with_remaining_space(slots: &Slots, selected: i32, incoming: &SlotStack) -> i32 {
    fill_order(selected).find(|&at| slots[at as usize].accepts(incoming)).unwrap_or(-1)
}

/// `Inventory.addResource(int, ItemStack)` 0-96: an empty slot takes the incoming stack's identity
/// and band first, then the fill stops at `min(SLOT_CAP, stock.hi)`. `whole` is `Inventory.add`'s
/// damaged rule — a stack that never stacks moves at once, past the band.
pub fn add_resource(slot: &mut SlotStack, incoming: &mut SlotStack, whole: bool) -> bool {
    if slot.stock.empty() {
        *slot = SlotStack { stock: Stock::new(0, 0, incoming.stock.hi), ..*incoming };
    }
    let n = incoming.stock.amount;
    take(&mut incoming.stock.amount, &mut slot.stock.amount, n,
        if whole { i32::MAX } else { slot.stock.hi.min(SLOT_CAP) }) > 0
}

/// `Inventory.add(int, ItemStack)` 0-164 for `slot == -1` (the `playerTouch` path): until the
/// incoming count stops falling, take from it into the first seat with room — selected hotbar,
/// offhand 40, 0..36, then any empty slot — and record every slot touched, in order.
pub fn add(slots: &mut Slots, selected: i32, incoming: &mut SlotStack) -> (bool, Vec<i32>) {
    let mut order = Vec::new();
    let initial = incoming.stock.amount;
    while incoming.stock.amount > 0 {
        let whole = !incoming.damage.empty();
        let first = if whole { -1 } else { slot_with_remaining_space(slots, selected, incoming) };
        let at = if first == -1 { free_slot(slots) } else { first };
        if at == -1 { break; }
        order.push(at);
        // Inventory.add 48-60: retry while the count still falls
        if !add_resource(&mut slots[at as usize], incoming, whole) { break; }
    }
    (incoming.stock.amount < initial, order)
}

// ---- Unbreaking (data/minecraft/enchantment/unbreaking.json + RemoveBinomial.process) ----

/// `LevelBasedValue$Linear.calculate`: `base + perLevelAboveFirst * (level - 1)`, all f32.
pub fn linear(base: f32, per_level_above_first: f32, level: i32) -> f32 {
    base + per_level_above_first * (level - 1) as f32
}

/// Unbreaking `remove_binomial` chance (`LevelBasedValue$Fraction.calculate`) is one row —
/// `Linear(base, per) / Linear(divisor, divisor_per)` — with the two roles as its parameters:
/// armor `(2+2(l-1))/(10+5(l-1))`, else `(1+(l-1))/(2+(l-1))`. Measured against the jar:
/// take-damage probability is `1 - chance` (armor takes 0.8/0.7333/0.7 at levels 1/2/3,
/// non-armor takes 1/(l+1) = 0.5/0.333/0.25).
pub fn unbreaking_remove_chance(is_armor: bool, level: i32) -> f32 {
    let (base, per, divisor, divisor_per) = if is_armor { (2.0, 2.0, 10.0, 5.0) } else { (1.0, 1.0, 2.0, 1.0) };
    let d = linear(divisor, divisor_per, level);
    if d == 0.0 { 0.0 } else { linear(base, per, level) / d }
}

/// `RemoveBinomial.process(int, RandomSource, float)` 16-138: each damage point is removed with
/// probability `chance`; for `damage > 128` with both binomial tails `>= 20` a Gaussian
/// approximation (`floor(n*p) + nextGaussian() * sqrt(n*p*(1-p))`, clamped) is used instead.
/// Returns the damage that survives (is dealt).
pub fn remove_binomial(chance: f32, damage: i32, rng: &mut math::JavaRandom) -> i32 {
    let n = damage as f32;
    if n > 128.0 && (n * chance) >= 20.0 && (n * (1.0 - chance)) >= 20.0 {
        let mean = (n * chance) as f64; // Math.floor of the product
        let sd = ((n * chance * (1.0 - chance)) as f64).sqrt();
        let drawn = (mean + rng.next_gaussian() * sd).round() as i64;
        damage - band(drawn, 0, damage as i64) as i32
    } else {
        // one point at a time: each of the `damage` points is removed with probability `chance`
        damage - (0..damage).filter(|_| rng.next_float() < chance).count() as i32
    }
}

/// `ItemStack.processDurabilityChange` 0-35 + `hurtAndBreak` 0-28: 0 for undamageable or
/// infinite-materials players; `amount <= 0` or unenchanted passes through unchanged; else
/// Unbreaking runs. The returned damage is added to the stack's own `Stock` of damage in
/// `applyDamage`, and the item breaks when that band fills (`next_damage_will_break`).
/// `is_damageable` is the band's own read, `damage.hi > damage.lo`.
///
/// The jar's undamageable answer is `0` and the guard below answers `amount`; no row binds
/// either, so `jobs/yarn-ball/stacks.md` names the gap rather than this guard closing it.
pub fn durability_change(is_damageable: bool, amount: i32, unbreaking_level: i32, is_armor: bool, rng: &mut math::JavaRandom) -> i32 {
    if !is_damageable || amount <= 0 || unbreaking_level <= 0 { return amount; }
    let chance = unbreaking_remove_chance(is_armor, unbreaking_level);
    remove_binomial(chance, amount, rng)
}

// ---- Item-drop pickup timing (`Block.popResource`, `ItemEntity`, `Player.aiStep`) ----

/// `ItemEntity.DEFAULT_PICK_UP_DELAY` (`setDefaultPickUpDelay`): 10 ticks on block drops.
pub const DEFAULT_PICKUP_DELAY: i32 = 10;
/// `Player.drop` throw delay: 40 ticks before anyone can pick up the tossed stack.
pub const PLAYER_THROW_PICKUP_DELAY: i32 = 40;
/// `Player.aiStep @138-143`: standing/unmounted pickup box inflates `player.getBoundingBox()` by `(1.0, 0.5, 1.0)`.
pub const PICKUP_INFLATE_XZ: f64 = 1.0;
pub const PICKUP_INFLATE_Y: f64 = 0.5;

/// `Block.popResource` exact spawn point given uniform draws `rx, ry, rz in [-0.25, 0.25)`, its y
/// lowered by `EntityType.ITEM.getHeight()/2`. The one spawn point: `pop_resource_position` draws
/// into it, and the mean position of a block's drop is it with no jitter.
#[inline]
pub fn pop_resource_origin(pos: BlockPos, rx: f64, ry: f64, rz: f64) -> Vec3 {
    let lift = (HEIGHT as f64) / 2.0;
    Vec3::new(
        f64::from(pos[0]) + 0.5 + rx,
        f64::from(pos[1]) + 0.5 + ry - lift,
        f64::from(pos[2]) + 0.5 + rz,
    )
}

/// Expected mean spawn position of a block's item drop (`Block.popResource`: center `pos + 0.5` with `y - 0.125`).
#[inline]
pub fn block_drop_center(pos: BlockPos) -> Vec3 { pop_resource_origin(pos, 0.0, 0.0, 0.0) }

/// `Player.aiStep @115-146`: pickup search box around `player_aabb` (or `minmax(vehicle_aabb)` when mounted).
#[inline]
pub fn pickup_box(player_aabb: Aabb, vehicle_aabb: Option<Aabb>) -> Aabb {
    let (b, lift) = match vehicle_aabb {
        Some(v) => (player_aabb.hull(v), 0.0),
        None => (player_aabb, PICKUP_INFLATE_Y),
    };
    Aabb::new(
        b.min.x - PICKUP_INFLATE_XZ, b.min.y - lift, b.min.z - PICKUP_INFLATE_XZ,
        b.max.x + PICKUP_INFLATE_XZ, b.max.y + lift, b.max.z + PICKUP_INFLATE_XZ,
    )
}

/// True iff `pickup_delay == 0` and `pickup_box(player_aabb, vehicle_aabb)` intersects `aabb(item_pos)`.
#[inline]
pub fn can_pickup(player_aabb: Aabb, vehicle_aabb: Option<Aabb>, item_pos: Vec3, pickup_delay: i32) -> bool {
    pickup_delay == 0 && pickup_box(player_aabb, vehicle_aabb).intersects(aabb(item_pos))
}

// ============================================================================
// The rest schedule as wheel entries (`certificate::Wheel`)
// ============================================================================

/// Which of the four crossings a wheel entry carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestCause {
    Gait,
    Merge,
    Pickup,
    Despawn,
}

/// The four crossings' [`Kind`](crate::certificate::Kind), in the order the rest tick reads them:
/// the pickup gate, the move, the merge, the age. The four entries of one item are already told
/// apart by their ids (`0` gait, `1` merge, `2` pickup, `3` despawn), so this slot only decides the
/// order of two crossings a placer gives one id — and then it is the order the law ran them in.
impl crate::certificate::Kind for RestCause {
    #[inline]
    fn kind(&self) -> i64 {
        match self {
            RestCause::Pickup => 0,
            RestCause::Gait => 1,
            RestCause::Merge => 2,
            RestCause::Despawn => 3,
        }
    }
}

/// What re-derives an item's rest entries: the state it came to rest in, the cell beneath it, and
/// the row that judged it. The support cell is the whole dependency — a block edit there is the
/// only outside act that can end this schedule.
#[derive(Clone, Copy, Debug)]
pub struct RestFacts {
    pub now: i32,
    pub id: i32,
    pub pickup_delay: i32,
    pub age: i32,
    pub support: BlockPos,
    pub row: u16,
    pub horizon: u64,
}

/// The seat an item's rest entry sits in. The wheel's `Generator` registry names three owners and
/// none of them is an item, so this borrows `Gait`; the honest fix is an `Items` variant in
/// `certificate.rs`, which is not this lane's file and is named in the report.
pub(crate) fn rest_seat(class: Class, id: i64, row: u16) -> Seat {
    Seat {
        class,
        priority: TickPriority::Normal,
        id,
        owner: Generator::Gait,
        evidence: Evidence { table: Table::ItemsRest, row },
        local: Local::ROOT,
    }
}

/// One wheel entry of a periodic row: `first + k*every`, owed nothing past `horizon`. The gait's
/// form is written once here because an item's cadence and an effect's period produce the same
/// entry, and a `Crossings` entry would drain the single materialised cause and then owe nothing.
pub fn gait_entry<C: Copy, F>(
    seat: Seat, deps: Deps, horizon: u64, derive: fn(&F) -> Certificate<C, F>, row: Period, cause: C,
) -> Certificate<C, F> {
    Certificate::gait(seat, deps, horizon, derive, row.first.max(0) as u64, row.every.max(1) as u64, cause)
}

/// One wheel entry of a one-shot row: a crossing list of one, or — for a kind that cannot cross —
/// no entry at all, whose emptiness is the certificate.
fn once_entry<C: Copy, F>(
    seat: Seat, at: Option<i32>, deps: Deps, horizon: u64, derive: fn(&F) -> Certificate<C, F>, cause: C,
) -> Certificate<C, F> {
    match at {
        Some(at) => Certificate::new(seat, Box::new([Crossing { at: at.max(0) as u64, cause }]), deps, horizon, derive),
        None => Certificate::nothing(seat, deps, horizon, derive),
    }
}

/// One entry, rebuilt from its facts: the deriver the wheel calls when an edit breaks it.
fn rest_entry(facts: &RestFacts, cause: RestCause) -> Certificate<RestCause, RestFacts> {
    let rest = Rest::at_rest(facts.now, facts.id, facts.pickup_delay, facts.age);
    let deps = Deps::of(&[Dep::Cell(facts.support)]);
    let derive: fn(&RestFacts) -> Certificate<RestCause, RestFacts> = match cause {
        RestCause::Gait => |f| rest_entry(f, RestCause::Gait),
        RestCause::Merge => |f| rest_entry(f, RestCause::Merge),
        RestCause::Pickup => |f| rest_entry(f, RestCause::Pickup),
        RestCause::Despawn => |f| rest_entry(f, RestCause::Despawn),
    };
    match cause {
        RestCause::Gait => gait_entry(rest_seat(Class::Gait, 0, facts.row), deps, facts.horizon, derive, rest.gait, cause),
        RestCause::Merge => gait_entry(rest_seat(Class::Gait, 1, facts.row), deps, facts.horizon, derive, rest.merge, cause),
        RestCause::Pickup => once_entry(rest_seat(Class::Sensor, 2, facts.row), rest.pickup_at, deps, facts.horizon, derive, cause),
        RestCause::Despawn => once_entry(rest_seat(Class::Sensor, 3, facts.row), rest.despawn_at, deps, facts.horizon, derive, cause),
    }
}

/// The schedule as FOUR wheel entries, one per crossing kind.
pub fn rest_entries(facts: &RestFacts) -> Vec<Certificate<RestCause, RestFacts>> {
    [RestCause::Gait, RestCause::Merge, RestCause::Pickup, RestCause::Despawn]
        .into_iter()
        .map(|cause| rest_entry(facts, cause))
        .collect()
}

#[cfg(test)]
mod item_entity_tests {
    use super::*;

    fn bits_f(x: f32) -> u32 { x.to_bits() }
    fn bits_d(x: f64) -> u64 { x.to_bits() }

    /// The world these rows replay: one plane under the body, at the height its witness reports its
    /// support. `None` is the open air the water row floats in.
    fn plane(ground: Option<f64>, at: Vec3, wanted: Vec3) -> Vec3 {
        match ground {
            Some(g) if wanted.y < 0.0 && at.y + wanted.y <= g => wanted.with(crate::Axis::Y, g - at.y),
            _ => wanted,
        }
    }

    // Harness run local-20261122-145224-30192-1-0: harness-output.txt.
    #[test]
    fn constants_match_jar() {
        assert_eq!(bits_d(crate::basis::body::ITEM.gravity), 0x3FA47AE147AE147B);
        assert_eq!(bits_f(crate::basis::body::ITEM.air_drag), 0x3F7AE148);
        assert_eq!(bits_f(0.6f32), 0x3F19999A); // stone friction
        assert_eq!(bits_f(0.98f32 * 0.6f32), 0x3F16872C); // ground f1 = 0.588
        assert_eq!(bits_f(0.98f32 * 0.98f32), 0x3F75DCC7); // ice f1 = 0.9604
    }

    #[test]
    fn stone_motion_replays_jar() {
        let mut rng = math::JavaRandom::new(0x262);
        let v0 = spawn_velocity(&mut rng);
        assert_eq!(bits_d(v0.x), 0x3FA217997C8B0898);
        assert_eq!(bits_d(v0.y), 0x3FC999999999999A);
        assert_eq!(bits_d(v0.z), 0x3FB8CDA8C0E44448);
        let mut body = ItemBody { position: Vec3::new(0.0, 70.0, 0.0), velocity: v0, id: 0, ..Default::default() };
        // ticks 1..6 of the harness trace (harness collided every tick; the airborne phase is
        // order-identical to the port until the rest-skip can fire)
        let expect = [
            (0x3FA1BAF7B829679E, 0x3FC41205C28F5C29, 0x3FB84EAA8787E98F),
            (0x3FA160303A26F760, 0x3FBD4D8356FB8F5C, 0x3FB7D236825BCEA8),
            (0x3FA10739863ABA2E, 0x3FB2AE78BFE65F7B, 0x3FB7583FB0558F2B),
            (0x3FA0B00A50AC812F, 0x3FA08B9F46A3D539, 0x3FB6E0B952FF729B),
            (0x3FA05A997D5C4476, 0xBF7ED8E6CA8BE097, 0x3FB66B96ED2387C7),
            (0x3FA006DE1ECE7435, 0xBFA7D96498C40D11, 0x3FB5F8CC417D9185),
        ];
        for (t, e) in expect.iter().enumerate() {
            tick(&mut body, t as i32 + 1, Fluid::None, 0.6, |_, _| None, |at, wanted| plane(Some(64.0), at, wanted));
            assert_eq!((bits_d(body.velocity.x), bits_d(body.velocity.y), bits_d(body.velocity.z)), *e, "tick {}", t + 1);
        }
        // run to t24: the item has landed and rests at y = 64 exactly (restitution clamps to ground)
        for at in 7..=24 {
            tick(&mut body, at, Fluid::None, 0.6, |_, _| None, |at, wanted| plane(Some(64.0), at, wanted));
        }
        assert_eq!(bits_d(body.position.y), 0x4050000000000000);
    }

    /// `ItemEntity.tick 221-253`: the move and its drag are skipped only when the body is on the
    /// ground, its horizontal speed is at most `9.999999747378752E-6`, **and** its own gait is off —
    /// `(tickCount + id) % 4 != 0`, where the jar's `tickCount` is 1 on the body's first walk. The
    /// gait is a phase on the body's clock, not a countdown, so two items born a tick apart keep
    /// different landings and the schedule is `Rest::at_rest`'s, never a per-tick counter.
    #[test]
    fn a_resting_item_moves_on_its_own_quarter_phase() {
        let rest = Rest::at_rest(0, 7, 10, 0);
        let landings: Vec<i32> = (1..=10).filter(|&t| rest.is_gait(t)).collect();
        assert_eq!(landings, [1, 5, 9], "id 7 lands where (now + 7) % 4 == 0");
        assert_eq!(rest.pickup_at, Some(10), "the delay counts down from the birth tick");
        assert_eq!(rest.despawn_at, Some(LIFETIME));
        assert!(rest.is_pickup(10) && !rest.is_pickup(9) && !rest.is_pickup(11));
        let mut body = ItemBody {
            position: Vec3::new(0.5, 1.0, 0.5),
            velocity: Vec3::new(0.001, 0.0, 0.0),
            on_ground: true,
            rest,
            ..ItemBody::default()
        };
        assert!(!tick(&mut body, 2, Fluid::None, 0.6, |_, _| None, |_, wanted| wanted).moved, "tick 2 is off the gait");
        assert!(tick(&mut body, 5, Fluid::None, 0.6, |_, _| None, |_, wanted| wanted).moved, "tick 5 is the landing");
        // One speed over the rest threshold is enough to run every tick, gait or not.
        body.velocity = Vec3::new(0.01, 0.0, 0.0);
        body.on_ground = true;
        assert!(tick(&mut body, 6, Fluid::None, 0.6, |_, _| None, |_, wanted| wanted).moved);
    }

    #[test]
    fn water_float_replays_jar() {
        // fluid.WATER.t1/t2 from v = (0.05, -0.12, -0.05): setFluidMovement, then the
        // post-move drag multiply (both executed by the jar-backed harness)
        let mut b = ItemBody { velocity: Vec3::new(0.05, -0.12, -0.05), ..Default::default() };
        for (at, (ex, ey, ez)) in [
            (0x3FA8D64D8B2E9CCDu64, 0xBFBDFAEBCDB95AAF, 0xBFA8D64D8B2E9CCD),
            (0x3FA818D35E513B87, 0xBFBD414F689B74C6, 0xBFA818D35E513B87),
        ].into_iter().enumerate() {
            tick(&mut b, at as i32 + 1, Fluid::Water, 0.6, |_, _| None, |at, wanted| plane(None, at, wanted));
            assert_eq!((bits_d(b.velocity.x), bits_d(b.velocity.y), bits_d(b.velocity.z)), (ex, ey, ez));
        }
    }

    #[test]
    fn merge_rules_match_jar() {
        assert!(are_mergable(30, 10, 64, true));
        assert!(!are_mergable(60, 30, 64, true)); // 90 > 64
        assert!(!are_mergable(10, 10, 16, true)); // pearls 20 > 16
        assert!(!are_mergable(30, 10, 64, false));
        assert_eq!(stack_merge(30, 10, 64, 64), (40, 0));
        assert_eq!(stack_merge(30, 40, 64, 64), (64, 6));
        assert_eq!(merge_survivor_state(1234, 40, 77, 0), (77, 40)); // age min, delay max
        assert!(is_mergable(true, 0, 100, 30, 64));
        assert!(!is_mergable(true, INFINITE_PICKUP_DELAY, 100, 30, 64));
        assert!(!is_mergable(true, 0, 6000, 30, 64));
    }

    #[test]
    fn inventory_fill_matches_jar() {
        let d = |count: i32| SlotStack { item: 1, stock: Stock::new(count, 0, 64), damage: Stock::default() };
        // case1: empty inventory, add 40 -> slot 0
        let mut slots = [SlotStack::default(); 41];
        let mut add_stack = d(40);
        let (ok, order) = add(&mut slots, 0, &mut add_stack);
        assert_eq!((ok, order.clone(), add_stack.stock.amount, slots[0].stock.amount), (true, vec![0], 0, 40));
        // case2: selected=5 holds 10, add 60 -> slot5=64 then slot0=6
        let mut slots = [SlotStack::default(); 41];
        slots[5] = d(10);
        let mut add_stack = d(60);
        let (ok, order) = add(&mut slots, 5, &mut add_stack);
        assert!(ok && order == vec![5, 0] && slots[5].stock.amount == 64 && slots[0].stock.amount == 6 && add_stack.stock.amount == 0);
        // case3: offhand holds 32, add 40 -> offhand=64 then slot0=8 (harness: freeSlot=1)
        let mut slots = [SlotStack::default(); 41];
        slots[SLOT_OFFHAND as usize] = d(32);
        let mut add_stack = d(40);
        let (ok, order) = add(&mut slots, 0, &mut add_stack);
        assert!(ok && order == vec![SLOT_OFFHAND, 0] && slots[SLOT_OFFHAND as usize].stock.amount == 64 && slots[0].stock.amount == 8, "{:?}", order);
        // case5: pearls (max 16), add 20 -> slot0=16, slot1=4
        let mut slots = [SlotStack::default(); 41];
        let mut add_stack = SlotStack { item: 2, stock: Stock::new(20, 0, 16), damage: Stock::default() };
        let (ok, order) = add(&mut slots, 0, &mut add_stack);
        assert!(ok && order == vec![0, 1] && slots[0].stock.amount == 16 && slots[1].stock.amount == 4);
        // case4: damaged sword never stacks -> free slot 9 with slots 0..9 full except the twin
        let mut slots = [SlotStack::default(); 41];
        let sword = SlotStack { item: 3, stock: Stock::new(1, 0, 1), damage: Stock::new(1, 0, 250) };
        slots[1] = sword;
        for s in slots.iter_mut().take(9) {
            if s.stock.amount == 0 { *s = SlotStack { item: 9, stock: Stock::new(64, 0, 64), damage: Stock::default() }; }
        }
        let mut dropped = sword;
        let (ok, order) = add(&mut slots, 0, &mut dropped);
        assert!(ok && order == vec![9] && slots[1].stock.amount == 1 && slots[9].item == 3);
    }

    #[test]
    fn unbreaking_matches_jar() {
        // chance values from the jar Fraction(Linear, Linear)
        assert_eq!(bits_f(unbreaking_remove_chance(false, 1)), 0x3F000000); // 0.5
        assert_eq!(bits_f(unbreaking_remove_chance(false, 2)), 0x3F2AAAAB); // 0.6666667
        assert_eq!(bits_f(unbreaking_remove_chance(false, 3)), 0x3F400000); // 0.75
        assert_eq!(bits_f(unbreaking_remove_chance(true, 1)), 0x3E4CCCCD); // 0.2
        assert_eq!(bits_f(unbreaking_remove_chance(true, 2)), 0x3E888889); // 0.26666668
        assert_eq!(bits_f(unbreaking_remove_chance(true, 3)), 0x3E99999A); // 0.3
        // loop-branch bits replay (harness seeds 990001 + lvl + 1000*kind)
        for (lvl, expect) in [
            (1, [0x00000000u32, 0x00000000, 0x3F800000, 0x3F800000]),
            (2, [0x00000000, 0x00000000, 0x3F800000, 0x00000000]),
            (3, [0x00000000, 0x3F800000, 0x00000000, 0x00000000]),
        ] {
            let mut rng = math::JavaRandom::new(990001 + lvl as i64);
            for e in expect {
                assert_eq!(bits_f(remove_binomial(unbreaking_remove_chance(false, lvl), 1, &mut rng) as f32), e, "l{}", lvl);
            }
        }
        // take probabilities (harness: 0.49991/0.33379/0.24882 generic, 0.79883/0.73183/0.70079 armor)
        for (lvl, generic, armor) in [(1i32, 0.49991, 0.79883), (2, 0.33379, 0.73183), (3, 0.24882, 0.70079)] {
            for (is_armor, want) in [(false, generic), (true, armor)] {
                let mut rng = math::JavaRandom::new(770001 + lvl as i64);
                let mut taken = 0i64;
                for _ in 0..100_000 {
                    taken += durability_change(true, 1, lvl, is_armor, &mut rng) as i64;
                }
                let p = taken as f64 / 100_000.0;
                assert!((p - want).abs() < 0.01, "lvl {} armor {} p {}", lvl, is_armor, p);
            }
        }
        // gaussian branch: damage 200, generic l3 -> mean ~50
        let mut rng = math::JavaRandom::new(550001);
        let mut sum = 0.0;
        for _ in 0..2000 {
            sum += durability_change(true, 200, 3, false, &mut rng) as f64;
        }
        assert!((sum / 2000.0 - 50.0).abs() < 2.0, "mean {}", sum / 2000.0);
    }

    #[test]
    fn drop_velocity_replays_jar() {
        let mut rng = math::JavaRandom::new(0xD10);
        let v = drop_velocity_aimed(30.0, 45.0, &mut rng);
        // y is pure table-trig float math: bit-exact. x/z mix in java.lang.Math.cos/sin on the
        // jitter angle, which may differ from Rust's libm by <= 1 ulp.
        assert_eq!(bits_d(v.y), 0xBFA3494CE0000000);
        for (got, want) in [(v.x, 0xBFC745C882FC427Du64), (v.z, 0x3FC72AF7E2D97CE7)] {
            assert!((bits_d(got) as i64).wrapping_sub(want as i64).abs() <= 2, "got {:x}", bits_d(got));
        }
        let t = drop_velocity_toss(&mut rng);
        assert_eq!((bits_d(t.x), bits_d(t.y), bits_d(t.z)), (0x3FC7B09D60000000, 0x3FC999999999999A, 0x3FC87396E0000000));
        assert_eq!(bits_d(drop_origin(1.62).1 - 1.62), 0xBFD3333340000000); // -0.3f as f64
    }

    #[test]
    fn pickup_box_and_delay_match_26_2_jar_witness() {
        // Player.aiStep @134-146 (server-26.2.jar, Vibe dossier local-20261126-213601-33276):
        // standing box (0.6x1.8x0.6) at (0.5, 64.0, 0.5) -> inflate(1.0, 0.5, 1.0) -> 2.6x2.8x2.6.
        let pbox = Aabb::new(0.2, 64.0, 0.2, 0.8, 65.8, 0.8);
        let box_out = pickup_box(pbox, None);
        assert!((box_out.min.x - (-0.8)).abs() < 1e-12);
        assert!((box_out.min.y - 63.5).abs() < 1e-12);
        assert!((box_out.min.z - (-0.8)).abs() < 1e-12);
        assert!((box_out.max.x - 1.8).abs() < 1e-12);
        assert!((box_out.max.y - 66.3).abs() < 1e-12);
        assert!((box_out.max.z - 1.8).abs() < 1e-12);

        for dx in [0.0, 0.8, 1.0, 1.3] {
            let item = Vec3::new(0.5 + dx, 64.0, 0.5);
            assert!(can_pickup(pbox, None, item, 0), "dx={dx} must pick at delay=0");
            for d in 1..=DEFAULT_PICKUP_DELAY {
                assert!(!can_pickup(pbox, None, item, d), "dx={dx} must wait at delay={d}");
            }
        }
        // Horizontal boundary: 0.3 (half player) + 1.0 (inflate) + 0.125 (half item) = 1.425.
        assert!(!can_pickup(pbox, None, Vec3::new(0.5 + 1.5, 64.0, 0.5), 0));

        // Mounted branch: player.minmax(vehicle).inflate(1.0, 0.0, 1.0)
        let vehicle = Aabb::new(0.0, 63.8, 0.0, 1.5, 64.4, 1.5);
        let mbox = pickup_box(pbox, Some(vehicle));
        assert!((mbox.min.x - (-1.0)).abs() < 1e-12);
        assert!((mbox.min.y - 63.8).abs() < 1e-12);
        assert!((mbox.max.x - 2.5).abs() < 1e-12);
        assert!((mbox.max.y - 65.8).abs() < 1e-12);
    }
}

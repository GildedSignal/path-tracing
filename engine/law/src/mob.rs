//! `mob`: a mob is a body with a fixed future, so its tick is the law's, not a second engine.
//!
//! A cow's tick and a zombie's tick are **one mechanism**: a *row* of the jar's own numbers run by
//! the basis. `body` gives the recurrence (gravity, the input vector through the sine table, the
//! drag), `sweep` the collision, and `clock` every cadence the AI owns — the parity it thinks on,
//! the wander's interval, the attack's cooldown, `noJumpDelay`. Per tick, in `Mob.serverAiStep`'s
//! order: the AI balance, the goal rows, the route's waypoint, `MoveControl`'s turn and speed, the
//! jump gate, then `LivingEntity.travelInAir`. Nothing in the tick asks what kind the body is, so a
//! third kind is a third `Row`: its numbers, its box, and the goals its `registerGoals` holds.
//!
//! The draws come from the body's own `RandomSource` (`math::JavaRandom`, seeded as nature seeds it),
//! and what a kind draws a tick is its [`Schedule`]: the goals in insertion order, each one's gate,
//! start and flags, run by one selector (`Mob`'s) whether the body is the world's or nature's.
//!
//! What the module does not own is the **route search**. `PathNavigation` searches for a path, and
//! the planner already answers that question for its own body: `Step::drawn` hands a goal's point
//! out, and `Mob::route` takes the waypoints a caller filled in for it, advancing them by
//! `PathNavigation.followThePath`'s own rule. A goal that starts on clear ground fills the route
//! itself, with the line of nodes a search on open ground finds ([`clear_route`]), so a body whose
//! caller never steers still walks; a caller with a search of its own takes the route over.
//!
//! The **schedule** is the last piece and it is the world's: a mob's entry sits on
//! [`SimWorld`](crate::sim::SimWorld)'s calendar, in the mob column, beside the cells' turns and the
//! fluid's. One [`Wheel`](crate::certificate::Wheel), one cause type ([`crate::sim::Turn`]), so the
//! three columns `ServerLevel.tick` drains — block ticks, fluid ticks, entities — are three columns
//! of one calendar and a cow and a bot share a tick. The world reads a column per phase and nothing
//! per mob. A turn is due when the body has somewhere to be (a route to
//! steer at, ground to find, an input, a velocity the box can feel), and otherwise on the AI's own
//! parity — `(tickCount + id) % 2`, the expression [`ai_turn`] states once and both the tick and the
//! schedule ask. Between its turns a mob is not asked anything: no goal selector, no sight ray, no
//! draw, no sweep. The ticks it spends there are carried by [`Mob::idle`], which is `travel`'s own
//! arithmetic with the clip's answer known, and a witness pins it bit-identical to the ticks.
//!
//! The four numbers a kind's cadences come down to ([`Cadences`]) are read where they act, and the
//! module says plainly what each is: the **parity** is a period; the wander's `reduced(interval)`
//! and the hunt's `reduced(10)` are the **bounds of the draws** a gate takes on each of its turns;
//! and the twenty-tick re-check and the ten-tick jump delay are **holds that refuse a gate inside a
//! turn**, because the gate draws before it checks. Each is named in [`Cadences`].
//! ## The kinds
//!
//! `KINDS` holds the 86 kinds `EntityTypes` registers outside `MISC`, in registry-id order, each a
//! `const Row` read from the jar: `createAttributes`' numbers, `EntityTypes.<kind>`'s box and eye,
//! and the goals its selectors hold. A row names a goal only where a [`Rule`] implements it —
//! `Rule::Stroll` for `WaterAvoidingRandomStrollGoal(mob, speed)`, `Rule::Melee` for
//! `MeleeAttackGoal` and its one named subclass `ZombieAttackGoal`, `Rule::Leap` for
//! `LeapAtTargetGoal` and `Rule::Ranged` for `RangedAttackGoal` over a kind whose
//! `performRangedAttack` is a `Projectile.shoot`. The last two are the goals that write the body's
//! own state instead of the navigation's: a leap replaces the velocity (`start`'s `setDeltaMovement`)
//! with `body`'s direction, and a shot spends `body`'s launch — `spread`, `shoot`, `facing` — at the
//! body the goal has. Every other goal a kind holds is named in that row's own comment and is a gap,
//! not a silence: a panic, a temptation, a breeding or a following of an owner needs a player or a
//! partner, which `Mob::tick`'s foe slice does not hold (it holds bodies, not hands or ages); a
//! pounce, a roll and a stand are their own goal classes with their own rules, named per kind; a
//! potion is chosen from the target's health, its effects and whether it is a raider, and a boss's
//! three heads are its own scar; a look goal needs `LookControl`, which is a control loop of its own
//! (a wanted point, thirty degrees a tick, `yHeadRot` apart from `yRot`, and a pitch the law does not
//! carry) and which ticks *after* `MoveControl`, so the yaw it writes is the frame the body then
//! walks in — a look row would move the body, not just turn it; and a route needs the planner. A row
//! is ten numbers and a goal list: it holds no health, no effects and no target filter, and the
//! caller's foe slice stands in for the last.

use crate::basis::sweep;
use crate::basis::{body, clock};
use crate::certificate::{
    Certificate, Class, Crossing, Dep, Deps, Evidence, Generator, Kind, Local, Seat, Table,
};
use crate::core::Hit;
use crate::ticks::TickPriority;
use crate::world::BlockPos;
use crate::math::RandomSource;
use crate::{block_pos, math, Aabb, CollisionContext, Vec3, World};

/// `Entity.tickCount` parity: `Mob.serverAiStep` is asked when `(tickCount + id)` is even, and on
/// the body's own first tick whatever its id. One expression, because a schedule that disagreed with
/// the tick by one tick would be the schedule of a different mob.
#[inline]
pub fn ai_turn(tick_count: i32, id: i32) -> bool {
    tick_count <= 1 || tick_count.wrapping_add(id) % 2 == 0
}

/// `Mob.isWithinMeleeAttackRange`'s reach when the hand holds nothing with an `ATTACK_RANGE`
/// component: `Math.sqrt(2.0399999618530273) - 0.6000000238418579`, the mace's reach less the
/// body's.
pub fn default_attack_reach() -> f64 { 2.0399999618530273f64.sqrt() - 0.6000000238418579f64 }

/// A kind of mob, as numbers: `createAttributes`' rows, the entity's box, and the moving goals its
/// `registerGoals` holds. Nothing else about a kind exists.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// `Attributes.MOVEMENT_SPEED`. The jar's attribute is a `double`; `MoveControl` narrows the
    /// product to `f32` at `Mob.setSpeed`, so the narrowing happens there and nowhere else.
    pub speed: f64,
    /// `Attributes.FOLLOW_RANGE`: how far `TargetGoal.getFollowDistance` looks.
    pub follow: f64,
    /// `Attributes.STEP_HEIGHT`, read by `Entity.collide` through `LivingEntity.maxUpStep`.
    pub step: f32,
    /// `Attributes.JUMP_STRENGTH`, read by `LivingEntity.getJumpPower`.
    pub jump: f64,
    /// `EntityTypes.<kind>.sized(width, height)`.
    pub width: f32,
    pub height: f32,
    /// `EntityTypes.<kind>.eyeHeight()`: the sight line's end.
    pub eye: f32,
    /// `Mob.doHurtTarget`'s row: `(f32) ATTACK_DAMAGE` under its damage type's gates. `None` is a
    /// kind whose goal list has no melee.
    pub hit: Option<Hit>,
    /// `MeleeAttackGoal.getAttackInterval`, which for `Zombie.ZombieAttackGoal` is
    /// `adjustedTickDelay(20)` and `requiresUpdateEveryTick` leaves at 20.
    pub attack_interval: i32,
    /// The goals that move the body, in `registerGoals`' order with the jar's priorities.
    pub goals: &'static [Slot],
}

/// `LeapAtTargetGoal.canUse`'s distance band on the squared distance to the target: at least four
/// and at most sixteen, so a leap is asked for between two and four blocks.
pub const LEAP_NEAR: f64 = 4.0;
pub const LEAP_FAR: f64 = 16.0;
/// `LeapAtTargetGoal.start`'s two scales: the direction's `0.4` and the velocity it already had at
/// `0.2`.
pub const LEAP_ALONG: f64 = 0.4;
pub const LEAP_KEEP: f64 = 0.2;
/// `LeapAtTargetGoal.init`'s random interval, before `Goal.reducedTickDelay` halves it.
pub const LEAP_INTERVAL: i32 = 5;
/// `RangedAttackGoal.tick`'s sight guard: the goal will not loose a shot until it has seen the
/// target for five ticks.
pub const RANGED_SEEN: i32 = 5;

/// `mob_attack`'s row (`data/minecraft/damage_type/mob_attack.json`): armour applies, exhaustion
/// 0.1, scaled when a living non-player caused it. The amount is the attacker's.
pub const MOB_ATTACK: Hit = Hit { amount: 0.0, fire: false, armor: true, effects: true, fall: false, exhaustion: 0.1 };

/// `AbstractCow.createAttributes` over `Animal.createAnimalAttributes` and `Mob.createMobAttributes`
/// (MAX_HEALTH 10, MOVEMENT_SPEED 0.2f, FOLLOW_RANGE 16, TEMPT_RANGE 10), `EntityTypes.COW`'s box
/// and eye, and `AbstractCow.registerGoals`' one moving goal: the wander at priority 5. Its other
/// seven goals need a player holding wheat, a calf, a partner or a hurt of its own, which a lone cow
/// on a plain does not have.
pub const COW: Row = Row {
    speed: 0.2f32 as f64,
    follow: 16.0,
    step: 0.6,
    jump: 0.42f32 as f64,
    width: 0.9,
    height: 1.4,
    eye: 1.3,
    hit: None,
    attack_interval: 0,
    goals: &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `Zombie.createAttributes` over `Monster.createMonsterAttributes` and `Mob.createMobAttributes`
/// (FOLLOW_RANGE 35, MOVEMENT_SPEED 0.23f, ATTACK_DAMAGE 3, ARMOR 2), `EntityTypes.ZOMBIE`'s box and
/// eye, and `Zombie.addBehaviourGoals`' two moving goals: the attack at priority 3 and the same
/// wander row a cow holds at priority 7. The target goal that feeds the attack is
/// `NearestAttackableTargetGoal(Player, mustSee = true)` at priority 2, one draw in five.
pub const ZOMBIE: Row = Row {
    speed: 0.23f32 as f64,
    follow: 35.0,
    step: 0.6,
    jump: 0.42f32 as f64,
    width: 0.6,
    height: 1.95,
    eye: 1.74,
    hit: Some(Hit { amount: 3.0, ..MOB_ATTACK }),
    attack_interval: 20,
    goals: &[slot(3, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(7, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `Allay` (MOVEMENT_SPEED 0.10000000149011612, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.ALLAY`'s 0.35 x 0.6 box and 0.36 eye.
/// Its own selectors hold no goal at all.
pub const ALLAY: Row = Row {
    speed: 0.10000000149011612, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.35, height: 0.6, eye: 0.36,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Armadillo` (MOVEMENT_SPEED 0.14, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.ARMADILLO`'s 0.7 x 0.65 box and 0.26 eye.
/// Its own selectors hold no goal at all.
pub const ARMADILLO: Row = Row {
    speed: 0.14, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.7, height: 0.65, eye: 0.26,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Axolotl` (MOVEMENT_SPEED 1.0, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.AXOLOTL`'s 0.75 x 0.42 box and 0.2751 eye.
/// Its own selectors hold no goal at all.
pub const AXOLOTL: Row = Row {
    speed: 1.0, follow: 16.0, step: 1.0, jump: 0.41999998688697815,
    width: 0.75, height: 0.42, eye: 0.2751,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Bat` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.BAT`'s 0.5 x 0.9 box and 0.45 eye.
/// Its own selectors hold no goal at all.
pub const BAT: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.5, height: 0.9, eye: 0.45,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Bee` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.BEE`'s 0.55 x 0.5 box and 0.3 eye.
/// No other goal its selectors hold has a row yet: Bee$BeeAttackGoal(0) Bee$BeeEnterHiveGoal(1) BreedGoal(2) TemptGoal(3) Bee$ValidateHiveGoal(3) Bee$ValidateFlowerGoal(3) FollowParentGoal(5) Bee$BeeLocateHiveGoal(5) Bee$BeeGrowCropGoal(7) Bee$BeeWanderGoal(8) FloatGoal(9).
/// Its target goals, which the caller's foe slice stands in for: Bee$BeeHurtByOtherGoal(1) Bee$BeeBecomeAngryTargetGoal(2) ResetUniversalAngerTargetGoal(3).
pub const BEE: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.55, height: 0.5, eye: 0.3,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Blaze` (MOVEMENT_SPEED 0.23000000417232513, FOLLOW_RANGE 48.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 6.0), `EntityTypes.BLAZE`'s 0.6 x 1.8 box and 1.53 eye.
/// No other goal its selectors hold has a row yet: Blaze$BlazeAttackGoal(4) MoveTowardsRestrictionGoal(5) WaterAvoidingRandomStrollGoal(7) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2).
pub const BLAZE: Row = Row {
    speed: 0.23000000417232513, follow: 48.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.8, eye: 1.53,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Bogged` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.BOGGED`'s 0.6 x 1.99 box and 1.74 eye, and `AbstractSkeleton.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const BOGGED: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.99, eye: 1.74,
    hit: None, attack_interval: 0,
    goals: &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `Breeze` (MOVEMENT_SPEED 0.6299999952316284, FOLLOW_RANGE 24.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.BREEZE`'s 0.6 x 1.77 box and 1.3452 eye.
/// Its own selectors hold no goal at all.
pub const BREEZE: Row = Row {
    speed: 0.6299999952316284, follow: 24.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.77, eye: 1.3452,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Camel` (MOVEMENT_SPEED 0.09000000357627869, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.5, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.CAMEL`'s 1.7 x 2.375 box and 2.275 eye.
/// Its own selectors hold no goal at all.
pub const CAMEL: Row = Row {
    speed: 0.09000000357627869, follow: 16.0, step: 1.5, jump: 0.41999998688697815,
    width: 1.7, height: 2.375, eye: 2.275,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Camel` (MOVEMENT_SPEED 0.09000000357627869, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.5, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.CAMEL_HUSK`'s 1.7 x 2.375 box and 2.275 eye.
/// Its own selectors hold no goal at all.
pub const CAMEL_HUSK: Row = Row {
    speed: 0.09000000357627869, follow: 16.0, step: 1.5, jump: 0.41999998688697815,
    width: 1.7, height: 2.375, eye: 2.275,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Cat` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.CAT`'s 0.6 x 0.7 box and 0.35 eye, and `Cat.registerGoals`'s first goal a `Rule` holds: the leap at 8, with `yd` `0.3f`.
/// No other goal its selectors hold has a row yet: FloatGoal(1) TamableAnimal$TamableAnimalPanicGoal(1) SitWhenOrderedToGoal(2) Cat$CatRelaxOnOwnerGoal(3) CatLieOnBedGoal(5) FollowOwnerGoal(6) CatSitOnBlockGoal(7) OcelotAttackGoal(9) BreedGoal(10) WaterAvoidingRandomStrollGoal(11) LookAtPlayerGoal(12).
/// Its stroll is `WaterAvoidingRandomStrollGoal(this, 0.8, 1.0000001E-5f)`: the third argument is the water test's probability, which `stroll_point` holds at `0.001f`, so a `Stroll` row here would take the wrong branch once in a hundred thousand draws. Named, not faked.
/// Its target goals, which the caller's foe slice stands in for: NonTameRandomTargetGoal(1) NonTameRandomTargetGoal(1).
pub const CAT: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 0.7, eye: 0.35,
    hit: None, attack_interval: 0,
    goals: &[slot(8, JUMP | MOVE, Rule::Leap { yd: 0.3f32 })],
};

/// `CaveSpider` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.CAVE_SPIDER`'s 0.7 x 0.5 box and 0.45 eye, and `Spider.registerGoals`'s rows: the leap at 3 (`yd` 0.4f) and the wander at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(1) AvoidEntityGoal(2) Spider$SpiderAttackGoal(4) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) Spider$SpiderTargetGoal(2) Spider$SpiderTargetGoal(3).
pub const CAVE_SPIDER: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.7, height: 0.5, eye: 0.45,
    hit: None, attack_interval: 0,
    goals: &[slot(3, JUMP | MOVE, Rule::Leap { yd: 0.4f32 }), slot(5, MOVE, Rule::Stroll { speed_modifier: 0.8, interval: 120, xz: 10, y: 7 })],
};

/// `Chicken` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.CHICKEN`'s 0.4 x 0.7 box and 0.644 eye, and `Chicken.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(6) RandomLookAroundGoal(7).
pub const CHICKEN: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.4, height: 0.7, eye: 0.644,
    hit: None, attack_interval: 0,
    goals: &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `AbstractFish` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.COD`'s 0.5 x 0.3 box and 0.195 eye.
/// No other goal its selectors hold has a row yet: FollowFlockLeaderGoal(5).
pub const COD: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.5, height: 0.3, eye: 0.195,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Creaking` (MOVEMENT_SPEED 0.4000000059604645, FOLLOW_RANGE 32.0, STEP_HEIGHT 1.0625, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.CREAKING`'s 0.9 x 2.7 box and 2.3 eye.
/// Its own selectors hold no goal at all.
pub const CREAKING: Row = Row {
    speed: 0.4000000059604645, follow: 32.0, step: 1.0625, jump: 0.41999998688697815,
    width: 0.9, height: 2.7, eye: 2.3,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Creeper` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.CREEPER`'s 0.6 x 1.7 box and 1.44500008 eye, and `Creeper.registerGoals`'s rows: `Melee` at 4 and `Stroll` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(1) SwellGoal(2) AvoidEntityGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: NearestAttackableTargetGoal(1) HurtByTargetGoal(2).
pub const CREEPER: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.7, eye: 1.44500008,
    hit: Some(Hit { amount: 2.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[slot(4, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(5, MOVE, Rule::Stroll { speed_modifier: 0.8, interval: 120, xz: 10, y: 7 })],
};

/// `Dolphin` (MOVEMENT_SPEED 1.2000000476837158, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.DOLPHIN`'s 0.9 x 0.6 box and 0.3 eye, and `Dolphin.registerGoals`'s row: `Melee` at 6.
/// No other goal its selectors hold has a row yet: BreathAirGoal(0) TryFindWaterGoal(0) Dolphin$DolphinSwimToTreasureGoal(1) Dolphin$DolphinSwimWithPlayerGoal(2) RandomSwimmingGoal(4) RandomLookAroundGoal(4) LookAtPlayerGoal(5) DolphinJumpGoal(5) Dolphin$PlayWithItemsGoal(8) FollowPlayerRiddenEntityGoal(8) FollowPlayerRiddenEntityGoal(8) AvoidEntityGoal(9).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1).
pub const DOLPHIN: Row = Row {
    speed: 1.2000000476837158, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 0.6, eye: 0.3,
    hit: Some(Hit { amount: 3.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[slot(6, MOVE | LOOK, Rule::Melee { speed_modifier: 1.2000000476837158 })],
};

/// `AbstractChestedHorse` (MOVEMENT_SPEED 0.17499999701976776, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.5), `EntityTypes.DONKEY`'s 1.3964844 x 1.5 box and 1.425 eye, and `AbstractHorse.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const DONKEY: Row = Row {
    speed: 0.17499999701976776, follow: 16.0, step: 1.0, jump: 0.5,
    width: 1.3964844, height: 1.5, eye: 1.425,
    hit: None, attack_interval: 0,
    goals: &[slot(6, MOVE, Rule::Stroll { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 })],
};

/// `Drowned` (MOVEMENT_SPEED 0.23000000417232513, FOLLOW_RANGE 35.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.DROWNED`'s 0.6 x 1.95 box and 1.74 eye, and `Zombie.addBehaviourGoals`'s rows: `Melee` at 3 and `Stroll` at 7.
/// No other goal its selectors hold has a row yet: SpearUseGoal(2) Zombie$ZombieAttackTurtleEggGoal(4) MoveThroughVillageGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(5).
pub const DROWNED: Row = Row {
    speed: 0.23000000417232513, follow: 35.0, step: 1.0, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.74,
    hit: Some(Hit { amount: 3.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[slot(3, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(7, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `ElderGuardian` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 8.0), `EntityTypes.ELDER_GUARDIAN`'s 1.9975 x 1.9975 box and 0.99875 eye.
/// No other goal its selectors hold has a row yet: Guardian$GuardianAttackGoal(4) LookAtPlayerGoal(8) LookAtPlayerGoal(8) RandomLookAroundGoal(9).
/// Its target goals, which the caller's foe slice stands in for: NearestAttackableTargetGoal(1).
pub const ELDER_GUARDIAN: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 1.9975, height: 1.9975, eye: 0.99875,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `EnderMan` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 64.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 7.0), `EntityTypes.ENDERMAN`'s 0.6 x 2.9 box and 2.55 eye, and `EnderMan.registerGoals`'s row: `Melee` at 2.
/// No other goal its selectors hold has a row yet: FloatGoal(0) EnderMan$EndermanFreezeWhenLookedAt(1) WaterAvoidingRandomStrollGoal(7) LookAtPlayerGoal(8) RandomLookAroundGoal(8) EnderMan$EndermanLeaveBlockGoal(10) EnderMan$EndermanTakeBlockGoal(11).
/// Its target goals, which the caller's foe slice stands in for: EnderMan$EndermanLookForPlayerGoal(1) HurtByTargetGoal(2) NearestAttackableTargetGoal(3) ResetUniversalAngerTargetGoal(4).
pub const ENDERMAN: Row = Row {
    speed: 0.30000001192092896, follow: 64.0, step: 1.0, jump: 0.41999998688697815,
    width: 0.6, height: 2.9, eye: 2.55,
    hit: Some(Hit { amount: 7.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[slot(2, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 })],
};

/// `Endermite` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.ENDERMITE`'s 0.4 x 0.3 box and 0.13 eye, and `Endermite.registerGoals`'s rows: `Melee` at 2 and `Stroll` at 3.
/// No other goal its selectors hold has a row yet: FloatGoal(1) ClimbOnTopOfPowderSnowGoal(1) LookAtPlayerGoal(7) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2).
pub const ENDERMITE: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.4, height: 0.3, eye: 0.13,
    hit: Some(Hit { amount: 2.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[slot(2, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(3, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `EnderDragon` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.ENDER_DRAGON`'s 16.0 x 8.0 box and 6.80000019 eye.
/// Its own selectors hold no goal at all.
pub const ENDER_DRAGON: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 16.0, height: 8.0, eye: 6.80000019,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Evoker` (MOVEMENT_SPEED 0.5, FOLLOW_RANGE 12.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.EVOKER`'s 0.6 x 1.95 box and 1.65750009 eye.
/// No other goal its selectors hold has a row yet: FloatGoal(0) Evoker$EvokerCastingSpellGoal(1) AvoidEntityGoal(2) AvoidEntityGoal(3) Evoker$EvokerSummonSpellGoal(4) Evoker$EvokerAttackSpellGoal(5) Evoker$EvokerWololoSpellGoal(6) RandomStrollGoal(8) LookAtPlayerGoal(9) LookAtPlayerGoal(10).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const EVOKER: Row = Row {
    speed: 0.5, follow: 12.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.65750009,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Fox` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 32.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.FOX`'s 0.6 x 0.7 box and 0.4 eye, and `Fox.registerGoals`'s rows a `Rule` holds: the leap at 10 (`yd` 0.4f) and the wander at 11.
/// No other goal its selectors hold has a row yet: Fox$FoxFloatGoal(0) ClimbOnTopOfPowderSnowGoal(0) Fox$FaceplantGoal(1) Fox$FoxPanicGoal(2) Fox$FoxBreedGoal(3) AvoidEntityGoal(4) AvoidEntityGoal(4) AvoidEntityGoal(4) Fox$StalkPreyGoal(5) Fox$FoxPounceGoal(6) Fox$SeekShelterGoal(6) Fox$FoxMeleeAttackGoal(7) Fox$SleepGoal(7) Fox$FoxFollowParentGoal(8) Fox$FoxStrollThroughVillageGoal(9) Fox$FoxEatBerriesGoal(10) Fox$FoxSearchForItemsGoal(11) Fox$FoxLookAtPlayerGoal(12) Fox$PerchAndSearchGoal(13).
/// Its target goals, which the caller's foe slice stands in for: Fox$DefendTrustedTargetGoal(3).
pub const FOX: Row = Row {
    speed: 0.30000001192092896, follow: 32.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 0.7, eye: 0.4,
    hit: None, attack_interval: 0,
    goals: &[slot(10, JUMP | MOVE, Rule::Leap { yd: 0.4f32 }), slot(11, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `Frog` (MOVEMENT_SPEED 1.0, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 10.0), `EntityTypes.FROG`'s 0.5 x 0.5 box and 0.425000012 eye.
/// Its own selectors hold no goal at all.
pub const FROG: Row = Row {
    speed: 1.0, follow: 16.0, step: 1.0, jump: 0.41999998688697815,
    width: 0.5, height: 0.5, eye: 0.425000012,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Ghast` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 100.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.GHAST`'s 4.0 x 4.0 box and 2.6 eye.
/// No other goal its selectors hold has a row yet: Ghast$RandomFloatAroundGoal(5) Ghast$GhastLookGoal(7) Ghast$GhastShootFireballGoal(7).
/// Its target goals, which the caller's foe slice stands in for: NearestAttackableTargetGoal(1).
pub const GHAST: Row = Row {
    speed: 0.7, follow: 100.0, step: 0.6, jump: 0.41999998688697815,
    width: 4.0, height: 4.0, eye: 2.6,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `HappyGhast` (MOVEMENT_SPEED 0.05, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.HAPPY_GHAST`'s 4.0 x 4.0 box and 2.6 eye.
/// No other goal its selectors hold has a row yet: HappyGhast$HappyGhastFloatGoal(3) TemptGoal$ForNonPathfinders(4) Ghast$RandomFloatAroundGoal(5).
pub const HAPPY_GHAST: Row = Row {
    speed: 0.05, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 4.0, height: 4.0, eye: 2.6,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Giant` (MOVEMENT_SPEED 0.5, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 50.0), `EntityTypes.GIANT`'s 3.6 x 12.0 box and 10.44 eye.
/// Its own selectors hold no goal at all.
pub const GIANT: Row = Row {
    speed: 0.5, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 3.6, height: 12.0, eye: 10.44,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `GlowSquid` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.GLOW_SQUID`'s 0.8 x 0.8 box and 0.4 eye.
/// No other goal its selectors hold has a row yet: Squid$SquidRandomMovementGoal(0) Squid$SquidFleeGoal(1).
pub const GLOW_SQUID: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.8, height: 0.8, eye: 0.4,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Goat` (MOVEMENT_SPEED 0.20000000298023224, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.GOAT`'s 0.9 x 1.3 box and 1.10499999 eye.
/// Its own selectors hold no goal at all.
pub const GOAT: Row = Row {
    speed: 0.20000000298023224, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 1.3, eye: 1.10499999,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Guardian` (MOVEMENT_SPEED 0.5, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 6.0), `EntityTypes.GUARDIAN`'s 0.85 x 0.85 box and 0.425 eye.
/// No other goal its selectors hold has a row yet: Guardian$GuardianAttackGoal(4) LookAtPlayerGoal(8) LookAtPlayerGoal(8) RandomLookAroundGoal(9).
/// Its target goals, which the caller's foe slice stands in for: NearestAttackableTargetGoal(1).
pub const GUARDIAN: Row = Row {
    speed: 0.5, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.85, height: 0.85, eye: 0.425,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Hoglin` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 6.0), `EntityTypes.HOGLIN`'s 1.3964844 x 1.4 box and 1.19000001 eye.
/// Its own selectors hold no goal at all.
pub const HOGLIN: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 1.3964844, height: 1.4, eye: 1.19000001,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `AbstractHorse` (MOVEMENT_SPEED 0.22499999403953552, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.7), `EntityTypes.HORSE`'s 1.3964844 x 1.6 box and 1.52 eye, and `AbstractHorse.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const HORSE: Row = Row {
    speed: 0.22499999403953552, follow: 16.0, step: 1.0, jump: 0.7,
    width: 1.3964844, height: 1.6, eye: 1.52,
    hit: None, attack_interval: 0,
    goals: &[slot(6, MOVE, Rule::Stroll { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 })],
};

/// `Zombie` (MOVEMENT_SPEED 0.23000000417232513, FOLLOW_RANGE 35.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.HUSK`'s 0.6 x 1.95 box and 1.74 eye, and `Zombie.addBehaviourGoals`'s rows: `Melee` at 3 and `Stroll` at 7.
/// No other goal its selectors hold has a row yet: SpearUseGoal(2) Zombie$ZombieAttackTurtleEggGoal(4) MoveThroughVillageGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(5).
pub const HUSK: Row = Row {
    speed: 0.23000000417232513, follow: 35.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.74,
    hit: Some(Hit { amount: 3.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[slot(3, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(7, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `Illusioner` (MOVEMENT_SPEED 0.5, FOLLOW_RANGE 18.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.ILLUSIONER`'s 0.6 x 1.95 box and 1.65750009 eye.
/// No other goal its selectors hold has a row yet: FloatGoal(0) SpellcasterIllager$SpellcasterCastingSpellGoal(1) AvoidEntityGoal(3) Illusioner$IllusionerMirrorSpellGoal(4) Illusioner$IllusionerBlindnessSpellGoal(5) RangedBowAttackGoal(6) RandomStrollGoal(8) LookAtPlayerGoal(9) LookAtPlayerGoal(10).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const ILLUSIONER: Row = Row {
    speed: 0.5, follow: 18.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.65750009,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Llama` (MOVEMENT_SPEED 0.17499999701976776, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.5), `EntityTypes.LLAMA`'s 0.9 x 1.87 box and 1.7765 eye, and `Llama.registerGoals`'s rows a `Rule` holds: the shot at 3 — `RangedAttackGoal(this, 1.25, 40, 20.0f)`, whose `performRangedAttack` is `spit` — and the wander at 7 (0.7).
/// `spit` is `Projectile.spawnProjectileUsingShoot(..., dx, dy + horiz, dz, 1.5f, 10.0f)`: a direction, not a pitch and yaw, so the row's shot is `body::spread` + `body::shoot` + `body::facing` — the three functions `body::launch` is made of — with the power and inaccuracy `shot llama 0` carries. `RangedAttackGoal`'s clamped distance factor is passed to `performRangedAttack` and dropped there, which is the jar's own code.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) LlamaFollowCaravanGoal(2) PanicGoal(3) BreedGoal(4) TemptGoal(5) FollowParentGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(9).
/// Its target goals, which the caller's foe slice stands in for: Llama$LlamaHurtByTargetGoal(1) Llama$LlamaAttackWolfGoal(2).
pub const LLAMA: Row = Row {
    speed: 0.17499999701976776, follow: 16.0, step: 1.0, jump: 0.5,
    width: 0.9, height: 1.87, eye: 1.7765,
    hit: None, attack_interval: 0,
    goals: &[
        slot(3, MOVE | LOOK, Rule::Ranged { speed_modifier: 1.25, interval: 40, radius: 20.0, power: 1.5, inaccuracy: 10.0 }),
        slot(7, MOVE, Rule::Stroll { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 }),
    ],
};

/// `MagmaCube` (MOVEMENT_SPEED 0.20000000298023224, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.MAGMA_CUBE`'s 0.52 x 0.52 box and 0.325 eye.
/// No other goal its selectors hold has a row yet: AbstractCubeMob$CubeMobFloatGoal(1) AbstractCubeMob$CubeMobRandomDirectionGoal(4) AbstractCubeMob$CubeMobKeepOnJumpingGoal(5).
pub const MAGMA_CUBE: Row = Row {
    speed: 0.20000000298023224, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.52, height: 0.52, eye: 0.325,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Cow` (MOVEMENT_SPEED 0.20000000298023224, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.MOOSHROOM`'s 0.9 x 1.4 box and 1.3 eye, and `AbstractCow.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(6) RandomLookAroundGoal(7).
pub const MOOSHROOM: Row = Row {
    speed: 0.20000000298023224, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 1.4, eye: 1.3,
    hit: None, attack_interval: 0,
    goals: &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `AbstractChestedHorse` (MOVEMENT_SPEED 0.17499999701976776, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.5), `EntityTypes.MULE`'s 1.3964844 x 1.6 box and 1.52 eye, and `AbstractHorse.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const MULE: Row = Row {
    speed: 0.17499999701976776, follow: 16.0, step: 1.0, jump: 0.5,
    width: 1.3964844, height: 1.6, eye: 1.52,
    hit: None, attack_interval: 0,
    goals: &[slot(6, MOVE, Rule::Stroll { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 })],
};

/// `Nautilus` (MOVEMENT_SPEED 1.0, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.NAUTILUS`'s 0.875 x 0.95 box and 0.2751 eye.
/// Its own selectors hold no goal at all.
pub const NAUTILUS: Row = Row {
    speed: 1.0, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.875, height: 0.95, eye: 0.2751,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Ocelot` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.OCELOT`'s 0.6 x 0.7 box and 0.595000007 eye, and `Ocelot.registerGoals`'s first goal a `Rule` holds: the leap at 7, with `yd` `0.3f`.
/// No other goal its selectors hold has a row yet: FloatGoal(1) OcelotAttackGoal(8) BreedGoal(9) WaterAvoidingRandomStrollGoal(10) LookAtPlayerGoal(11).
/// Its stroll is `WaterAvoidingRandomStrollGoal(this, 0.8, 1.0000001E-5f)`, and the water test's probability is the one number `stroll_point` holds at `0.001f`: a `Stroll` row here would take the wrong branch once in a hundred thousand draws. Named, not faked.
/// Its target goals, which the caller's foe slice stands in for: NearestAttackableTargetGoal(1) NearestAttackableTargetGoal(1).
pub const OCELOT: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 0.7, eye: 0.595000007,
    hit: None, attack_interval: 0,
    goals: &[slot(7, JUMP | MOVE, Rule::Leap { yd: 0.3f32 })],
};

/// `Panda` (MOVEMENT_SPEED 0.15000000596046448, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 6.0), `EntityTypes.PANDA`'s 1.3 x 1.25 box and 1.06250003 eye, and `Panda.registerGoals`'s row: `Stroll` at 14.
/// No other goal its selectors hold has a row yet: FloatGoal(0) Panda$PandaPanicGoal(2) Panda$PandaBreedGoal(2) Panda$PandaAttackGoal(3) TemptGoal(4) Panda$PandaAvoidGoal(6) Panda$PandaAvoidGoal(6) Panda$PandaSitGoal(7) Panda$PandaLieOnBackGoal(8) Panda$PandaSneezeGoal(8) RandomLookAroundGoal(10) Panda$PandaRollGoal(12) FollowParentGoal(13).
/// Its target goals, which the caller's foe slice stands in for: Panda$PandaHurtByTargetGoal(1).
pub const PANDA: Row = Row {
    speed: 0.15000000596046448, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 1.3, height: 1.25, eye: 1.06250003,
    hit: None, attack_interval: 0,
    goals: &[slot(14, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `Parched` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.PARCHED`'s 0.6 x 1.99 box and 1.74 eye, and `AbstractSkeleton.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const PARCHED: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.99, eye: 1.74,
    hit: None, attack_interval: 0,
    goals: &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `Parrot` (MOVEMENT_SPEED 0.20000000298023224, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.PARROT`'s 0.5 x 0.9 box and 0.54 eye.
/// No other goal its selectors hold has a row yet: TamableAnimal$TamableAnimalPanicGoal(0) FloatGoal(0) LookAtPlayerGoal(1) SitWhenOrderedToGoal(2) FollowOwnerGoal(2) Parrot$ParrotWanderGoal(2) LandOnOwnersShoulderGoal(3) FollowMobGoal(3).
pub const PARROT: Row = Row {
    speed: 0.20000000298023224, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.5, height: 0.9, eye: 0.54,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Monster` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.PHANTOM`'s 0.9 x 0.5 box and 0.175 eye.
/// No other goal its selectors hold has a row yet: Phantom$PhantomAttackStrategyGoal(1) Phantom$PhantomSweepAttackGoal(2) Phantom$PhantomCircleAroundAnchorGoal(3).
/// Its target goals, which the caller's foe slice stands in for: Phantom$PhantomAttackPlayerTargetGoal(1).
pub const PHANTOM: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 0.5, eye: 0.175,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Pig` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.PIG`'s 0.9 x 0.9 box and 0.765000001 eye, and `Pig.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) BreedGoal(3) TemptGoal(4) TemptGoal(4) FollowParentGoal(5) LookAtPlayerGoal(7) RandomLookAroundGoal(8).
pub const PIG: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 0.9, eye: 0.765000001,
    hit: None, attack_interval: 0,
    goals: &[slot(6, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `Piglin` (MOVEMENT_SPEED 0.3499999940395355, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 5.0), `EntityTypes.PIGLIN`'s 0.6 x 1.95 box and 1.79 eye.
/// Its own selectors hold no goal at all.
pub const PIGLIN: Row = Row {
    speed: 0.3499999940395355, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.79,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `PiglinBrute` (MOVEMENT_SPEED 0.3499999940395355, FOLLOW_RANGE 12.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 7.0), `EntityTypes.PIGLIN_BRUTE`'s 0.6 x 1.95 box and 1.79 eye.
/// Its own selectors hold no goal at all.
pub const PIGLIN_BRUTE: Row = Row {
    speed: 0.3499999940395355, follow: 12.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.79,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Pillager` (MOVEMENT_SPEED 0.3499999940395355, FOLLOW_RANGE 32.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 5.0), `EntityTypes.PILLAGER`'s 0.6 x 1.95 box and 1.65750009 eye.
/// No other goal its selectors hold has a row yet: FloatGoal(0) AvoidEntityGoal(1) Raider$HoldGroundAttackGoal(2) RangedCrossbowAttackGoal(3) RandomStrollGoal(8) LookAtPlayerGoal(9) LookAtPlayerGoal(10).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const PILLAGER: Row = Row {
    speed: 0.3499999940395355, follow: 32.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.65750009,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `PolarBear` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 20.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 6.0), `EntityTypes.POLAR_BEAR`'s 1.4 x 1.4 box and 1.19000001 eye.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PolarBear$PolarBearMeleeAttackGoal(1) PanicGoal(1) FollowParentGoal(4) RandomStrollGoal(5) LookAtPlayerGoal(6) RandomLookAroundGoal(7).
/// Its target goals, which the caller's foe slice stands in for: PolarBear$PolarBearHurtByTargetGoal(1) PolarBear$PolarBearAttackPlayersGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(4) ResetUniversalAngerTargetGoal(5).
pub const POLAR_BEAR: Row = Row {
    speed: 0.25, follow: 20.0, step: 0.6, jump: 0.41999998688697815,
    width: 1.4, height: 1.4, eye: 1.19000001,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `AbstractFish` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.PUFFERFISH`'s 0.7 x 0.7 box and 0.455 eye.
/// No other goal its selectors hold has a row yet: Pufferfish$PufferfishPuffGoal(1).
pub const PUFFERFISH: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.7, height: 0.7, eye: 0.455,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Rabbit` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.RABBIT`'s 0.49 x 0.6 box and 0.59 eye, and `Rabbit.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(1) ClimbOnTopOfPowderSnowGoal(1) Rabbit$RabbitPanicGoal(1) BreedGoal(2) TemptGoal(3) Rabbit$RabbitAvoidEntityGoal(4) Rabbit$RabbitAvoidEntityGoal(4) Rabbit$RabbitAvoidEntityGoal(4) Rabbit$RaidGardenGoal(5) LookAtPlayerGoal(11).
pub const RABBIT: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.49, height: 0.6, eye: 0.59,
    hit: None, attack_interval: 0,
    goals: &[slot(6, MOVE, Rule::Stroll { speed_modifier: 0.6, interval: 120, xz: 10, y: 7 })],
};

/// `Ravager` (MOVEMENT_SPEED 0.3, FOLLOW_RANGE 32.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 12.0), `EntityTypes.RAVAGER`'s 1.95 x 2.2 box and 1.87000009 eye, and `Ravager.registerGoals`'s rows: `Melee` at 4 and `Stroll` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(0) LookAtPlayerGoal(6) LookAtPlayerGoal(10).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(4) NearestAttackableTargetGoal(4).
pub const RAVAGER: Row = Row {
    speed: 0.3, follow: 32.0, step: 1.0, jump: 0.41999998688697815,
    width: 1.95, height: 2.2, eye: 1.87000009,
    hit: Some(Hit { amount: 12.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[slot(4, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(5, MOVE, Rule::Stroll { speed_modifier: 0.4, interval: 120, xz: 10, y: 7 })],
};

/// `AbstractFish` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.SALMON`'s 0.7 x 0.4 box and 0.26 eye.
/// No other goal its selectors hold has a row yet: FollowFlockLeaderGoal(5).
pub const SALMON: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.7, height: 0.4, eye: 0.26,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Sheep` (MOVEMENT_SPEED 0.23000000417232513, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.SHEEP`'s 0.9 x 1.3 box and 1.235 eye, and `Sheep.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8).
pub const SHEEP: Row = Row {
    speed: 0.23000000417232513, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 1.3, eye: 1.235,
    hit: None, attack_interval: 0,
    goals: &[slot(6, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `Shulker` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.SHULKER`'s 1.0 x 1.0 box and 0.5 eye.
/// No other goal its selectors hold has a row yet: LookAtPlayerGoal(1) Shulker$ShulkerAttackGoal(4) Shulker$ShulkerPeekGoal(7) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) Shulker$ShulkerNearestAttackGoal(2) Shulker$ShulkerDefenseAttackGoal(3).
pub const SHULKER: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 1.0, height: 1.0, eye: 0.5,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Silverfish` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 1.0), `EntityTypes.SILVERFISH`'s 0.4 x 0.3 box and 0.13 eye, and `Silverfish.registerGoals`'s row: `Melee` at 4.
/// No other goal its selectors hold has a row yet: FloatGoal(1) ClimbOnTopOfPowderSnowGoal(1) Silverfish$SilverfishMergeWithStoneGoal(5).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2).
pub const SILVERFISH: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.4, height: 0.3, eye: 0.13,
    hit: Some(Hit { amount: 1.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[slot(4, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 })],
};

/// `AbstractSkeleton` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.SKELETON`'s 0.6 x 1.99 box and 1.74 eye, and `AbstractSkeleton.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const SKELETON: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.99, eye: 1.74,
    hit: None, attack_interval: 0,
    goals: &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `SkeletonHorse` (MOVEMENT_SPEED 0.20000000298023224, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.7), `EntityTypes.SKELETON_HORSE`'s 1.3964844 x 1.6 box and 1.52 eye, and `AbstractHorse.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const SKELETON_HORSE: Row = Row {
    speed: 0.20000000298023224, follow: 16.0, step: 1.0, jump: 0.7,
    width: 1.3964844, height: 1.6, eye: 1.52,
    hit: None, attack_interval: 0,
    goals: &[slot(6, MOVE, Rule::Stroll { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 })],
};

/// `Monster` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.SLIME`'s 0.52 x 0.52 box and 0.325 eye.
/// No other goal its selectors hold has a row yet: AbstractCubeMob$CubeMobFloatGoal(1) AbstractCubeMob$CubeMobRandomDirectionGoal(4) AbstractCubeMob$CubeMobKeepOnJumpingGoal(5).
pub const SLIME: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.52, height: 0.52, eye: 0.325,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Sniffer` (MOVEMENT_SPEED 0.10000000149011612, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.SNIFFER`'s 1.9 x 1.75 box and 1.05 eye.
/// Its own selectors hold no goal at all.
pub const SNIFFER: Row = Row {
    speed: 0.10000000149011612, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 1.9, height: 1.75, eye: 1.05,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Spider` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.SPIDER`'s 1.4 x 0.9 box and 0.65 eye, and `Spider.registerGoals`'s rows: the leap at 3 (`yd` 0.4f) and the wander at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(1) AvoidEntityGoal(2) Spider$SpiderAttackGoal(4) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) Spider$SpiderTargetGoal(2) Spider$SpiderTargetGoal(3).
pub const SPIDER: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 1.4, height: 0.9, eye: 0.65,
    hit: None, attack_interval: 0,
    goals: &[slot(3, JUMP | MOVE, Rule::Leap { yd: 0.4f32 }), slot(5, MOVE, Rule::Stroll { speed_modifier: 0.8, interval: 120, xz: 10, y: 7 })],
};

/// `Squid` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.SQUID`'s 0.8 x 0.8 box and 0.4 eye.
/// No other goal its selectors hold has a row yet: Squid$SquidRandomMovementGoal(0) Squid$SquidFleeGoal(1).
pub const SQUID: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.8, height: 0.8, eye: 0.4,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `AbstractSkeleton` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.STRAY`'s 0.6 x 1.99 box and 1.74 eye, and `AbstractSkeleton.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const STRAY: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.99, eye: 1.74,
    hit: None, attack_interval: 0,
    goals: &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `Strider` (MOVEMENT_SPEED 0.17499999701976776, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.STRIDER`'s 0.9 x 1.7 box and 1.44500008 eye.
/// No other goal its selectors hold has a row yet: PanicGoal(1) BreedGoal(2) Strider$StriderGoToLavaGoal(4) FollowParentGoal(5) RandomStrollGoal(7) LookAtPlayerGoal(8) RandomLookAroundGoal(8) LookAtPlayerGoal(9).
pub const STRIDER: Row = Row {
    speed: 0.17499999701976776, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 1.7, eye: 1.44500008,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `SulfurCube` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.SULFUR_CUBE`'s 0.49 x 0.49 box and 0.175 eye.
/// No other goal its selectors hold has a row yet: AbstractCubeMob$CubeMobFloatGoal(1) AbstractCubeMob$CubeMobRandomDirectionGoal(4) AbstractCubeMob$CubeMobKeepOnJumpingGoal(5).
pub const SULFUR_CUBE: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.49, height: 0.49, eye: 0.175,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Tadpole` (MOVEMENT_SPEED 1.0, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.TADPOLE`'s 0.4 x 0.3 box and 0.19500001 eye.
/// No other goal its selectors hold has a row yet: PanicGoal(0) AvoidEntityGoal(2) AbstractFish$FishSwimGoal(4).
pub const TADPOLE: Row = Row {
    speed: 1.0, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.4, height: 0.3, eye: 0.19500001,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Llama` (MOVEMENT_SPEED 0.17499999701976776, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.5), `EntityTypes.TRADER_LLAMA`'s 0.9 x 1.87 box and 1.7765 eye.
/// No other goal its selectors hold has a row yet: PanicGoal(1).
/// Its target goals, which the caller's foe slice stands in for: TraderLlama$TraderLlamaDefendWanderingTraderGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(2).
pub const TRADER_LLAMA: Row = Row {
    speed: 0.17499999701976776, follow: 16.0, step: 1.0, jump: 0.5,
    width: 0.9, height: 1.87, eye: 1.7765,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `AbstractFish` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.TROPICAL_FISH`'s 0.5 x 0.4 box and 0.26 eye.
/// No other goal its selectors hold has a row yet: FollowFlockLeaderGoal(5).
pub const TROPICAL_FISH: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.5, height: 0.4, eye: 0.26,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Turtle` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.TURTLE`'s 1.2 x 0.4 box and 0.340000015 eye.
/// No other goal its selectors hold has a row yet: Turtle$TurtlePanicGoal(0) Turtle$TurtleBreedGoal(1) Turtle$TurtleLayEggGoal(1) TemptGoal(2) Turtle$TurtleGoToWaterGoal(3) Turtle$TurtleGoHomeGoal(4) Turtle$TurtleTravelGoal(7) LookAtPlayerGoal(8) Turtle$TurtleRandomStrollGoal(9).
pub const TURTLE: Row = Row {
    speed: 0.25, follow: 16.0, step: 1.0, jump: 0.41999998688697815,
    width: 1.2, height: 0.4, eye: 0.340000015,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Vex` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 4.0), `EntityTypes.VEX`'s 0.4 x 0.8 box and 0.51875 eye.
/// No other goal its selectors hold has a row yet: FloatGoal(0) Vex$VexChargeAttackGoal(4) Vex$VexRandomMoveGoal(8) LookAtPlayerGoal(9) LookAtPlayerGoal(10).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) Vex$VexCopyOwnerTargetGoal(2) NearestAttackableTargetGoal(3).
pub const VEX: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.4, height: 0.8, eye: 0.51875,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Vindicator` (MOVEMENT_SPEED 0.3499999940395355, FOLLOW_RANGE 12.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 5.0), `EntityTypes.VINDICATOR`'s 0.6 x 1.95 box and 1.65750009 eye, and `Vindicator.registerGoals`'s row: `Melee` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(0) AvoidEntityGoal(1) Vindicator$VindicatorBreakDoorGoal(2) AbstractIllager$RaiderOpenDoorGoal(3) Raider$HoldGroundAttackGoal(4) RandomStrollGoal(8) LookAtPlayerGoal(9) LookAtPlayerGoal(10).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) Vindicator$VindicatorJohnnyAttackGoal(4).
pub const VINDICATOR: Row = Row {
    speed: 0.3499999940395355, follow: 12.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.65750009,
    hit: Some(Hit { amount: 5.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[slot(5, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 })],
};

/// `Mob` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.WANDERING_TRADER`'s 0.6 x 1.95 box and 1.62 eye, and `WanderingTrader.registerGoals`'s row: `Stroll` at 8.
/// No other goal its selectors hold has a row yet: FloatGoal(0) UseItemGoal(0) UseItemGoal(0) TradeWithPlayerGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) PanicGoal(1) LookAtTradingPlayerGoal(1) WanderingTrader$WanderToPositionGoal(2) MoveTowardsRestrictionGoal(4) InteractGoal(9) LookAtPlayerGoal(10).
pub const WANDERING_TRADER: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.62,
    hit: None, attack_interval: 0,
    goals: &[slot(8, MOVE, Rule::Stroll { speed_modifier: 0.35, interval: 120, xz: 10, y: 7 })],
};

/// `Warden` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 24.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 30.0), `EntityTypes.WARDEN`'s 0.9 x 2.9 box and 2.46500015 eye.
/// Its own selectors hold no goal at all.
pub const WARDEN: Row = Row {
    speed: 0.30000001192092896, follow: 24.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 2.9, eye: 2.46500015,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Witch` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.WITCH`'s 0.6 x 1.95 box and 1.62 eye, and `Witch.registerGoals`'s row: `Stroll` at 2.
/// No other goal its selectors hold has a row yet: FloatGoal(1) RangedAttackGoal(2) LookAtPlayerGoal(3) RandomLookAroundGoal(3).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1).
pub const WITCH: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.62,
    hit: None, attack_interval: 0,
    goals: &[slot(2, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `WitherBoss` (MOVEMENT_SPEED 0.6000000238418579, FOLLOW_RANGE 40.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.WITHER`'s 0.9 x 3.5 box and 2.97500008 eye.
/// No other goal its selectors hold has a row yet: WitherBoss$WitherDoNothingGoal(0) RangedAttackGoal(2) WaterAvoidingRandomFlyingGoal(5) LookAtPlayerGoal(6) RandomLookAroundGoal(7).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2).
pub const WITHER: Row = Row {
    speed: 0.6000000238418579, follow: 40.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 3.5, eye: 2.97500008,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `AbstractSkeleton` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.WITHER_SKELETON`'s 0.7 x 2.4 box and 2.1 eye, and `AbstractSkeleton.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const WITHER_SKELETON: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.7, height: 2.4, eye: 2.1,
    hit: None, attack_interval: 0,
    goals: &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `Wolf` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 4.0), `EntityTypes.WOLF`'s 0.6 x 0.85 box and 0.68 eye, and `Wolf.registerGoals`'s rows: the leap at 4 (`yd` 0.4f), `Melee` at 5 and `Stroll` at 8.
/// No other goal its selectors hold has a row yet: FloatGoal(1) TamableAnimal$TamableAnimalPanicGoal(1) SitWhenOrderedToGoal(2) Wolf$WolfAvoidEntityGoal(3) FollowOwnerGoal(6) BreedGoal(7) BegGoal(9) LookAtPlayerGoal(10) RandomLookAroundGoal(10).
/// Its target goals, which the caller's foe slice stands in for: OwnerHurtByTargetGoal(1) OwnerHurtTargetGoal(2) HurtByTargetGoal(3) NearestAttackableTargetGoal(4) NonTameRandomTargetGoal(5) NonTameRandomTargetGoal(6) NearestAttackableTargetGoal(7) ResetUniversalAngerTargetGoal(8).
pub const WOLF: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 0.85, eye: 0.68,
    hit: Some(Hit { amount: 4.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[
        slot(4, JUMP | MOVE, Rule::Leap { yd: 0.4f32 }),
        slot(5, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }),
        slot(8, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }),
    ],
};

/// `Zoglin` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 6.0), `EntityTypes.ZOGLIN`'s 1.3964844 x 1.4 box and 1.19000001 eye.
/// Its own selectors hold no goal at all.
pub const ZOGLIN: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 1.3964844, height: 1.4, eye: 1.19000001,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `ZombieHorse` (MOVEMENT_SPEED 0.22499999403953552, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.7), `EntityTypes.ZOMBIE_HORSE`'s 1.3964844 x 1.6 box and 1.52 eye, and `AbstractHorse.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const ZOMBIE_HORSE: Row = Row {
    speed: 0.22499999403953552, follow: 16.0, step: 1.0, jump: 0.7,
    width: 1.3964844, height: 1.6, eye: 1.52,
    hit: None, attack_interval: 0,
    goals: &[slot(6, MOVE, Rule::Stroll { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 })],
};

/// `ZombieNautilus` (MOVEMENT_SPEED 1.100000023841858, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.ZOMBIE_NAUTILUS`'s 0.875 x 0.95 box and 0.2751 eye.
/// Its own selectors hold no goal at all.
pub const ZOMBIE_NAUTILUS: Row = Row {
    speed: 1.100000023841858, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.875, height: 0.95, eye: 0.2751,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Zombie` (MOVEMENT_SPEED 0.23000000417232513, FOLLOW_RANGE 35.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.ZOMBIE_VILLAGER`'s 0.6 x 1.95 box and 1.74 eye, and `Zombie.addBehaviourGoals`'s rows: `Melee` at 3 and `Stroll` at 7.
/// No other goal its selectors hold has a row yet: SpearUseGoal(2) Zombie$ZombieAttackTurtleEggGoal(4) MoveThroughVillageGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(5).
pub const ZOMBIE_VILLAGER: Row = Row {
    speed: 0.23000000417232513, follow: 35.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.74,
    hit: Some(Hit { amount: 3.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[slot(3, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(7, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

/// `ZombifiedPiglin` (MOVEMENT_SPEED 0.23000000417232513, FOLLOW_RANGE 35.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 5.0), `EntityTypes.ZOMBIFIED_PIGLIN`'s 0.6 x 1.95 box and 1.79 eye, and `Zombie.addBehaviourGoals`'s rows: `Melee` at 3 and `Stroll` at 7.
/// No other goal its selectors hold has a row yet: SpearUseGoal(2) Zombie$ZombieAttackTurtleEggGoal(4) MoveThroughVillageGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(5).
pub const ZOMBIFIED_PIGLIN: Row = Row {
    speed: 0.23000000417232513, follow: 35.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.79,
    hit: Some(Hit { amount: 5.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[slot(3, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(7, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })],
};

pub const KINDS: [(&str, &Row); 86] = [
    ("minecraft:allay", &ALLAY),
    ("minecraft:armadillo", &ARMADILLO),
    ("minecraft:axolotl", &AXOLOTL),
    ("minecraft:bat", &BAT),
    ("minecraft:bee", &BEE),
    ("minecraft:blaze", &BLAZE),
    ("minecraft:bogged", &BOGGED),
    ("minecraft:breeze", &BREEZE),
    ("minecraft:camel", &CAMEL),
    ("minecraft:camel_husk", &CAMEL_HUSK),
    ("minecraft:cat", &CAT),
    ("minecraft:cave_spider", &CAVE_SPIDER),
    ("minecraft:chicken", &CHICKEN),
    ("minecraft:cod", &COD),
    ("minecraft:cow", &COW),
    ("minecraft:creaking", &CREAKING),
    ("minecraft:creeper", &CREEPER),
    ("minecraft:dolphin", &DOLPHIN),
    ("minecraft:donkey", &DONKEY),
    ("minecraft:drowned", &DROWNED),
    ("minecraft:elder_guardian", &ELDER_GUARDIAN),
    ("minecraft:enderman", &ENDERMAN),
    ("minecraft:endermite", &ENDERMITE),
    ("minecraft:ender_dragon", &ENDER_DRAGON),
    ("minecraft:evoker", &EVOKER),
    ("minecraft:fox", &FOX),
    ("minecraft:frog", &FROG),
    ("minecraft:ghast", &GHAST),
    ("minecraft:happy_ghast", &HAPPY_GHAST),
    ("minecraft:giant", &GIANT),
    ("minecraft:glow_squid", &GLOW_SQUID),
    ("minecraft:goat", &GOAT),
    ("minecraft:guardian", &GUARDIAN),
    ("minecraft:hoglin", &HOGLIN),
    ("minecraft:horse", &HORSE),
    ("minecraft:husk", &HUSK),
    ("minecraft:illusioner", &ILLUSIONER),
    ("minecraft:llama", &LLAMA),
    ("minecraft:magma_cube", &MAGMA_CUBE),
    ("minecraft:mooshroom", &MOOSHROOM),
    ("minecraft:mule", &MULE),
    ("minecraft:nautilus", &NAUTILUS),
    ("minecraft:ocelot", &OCELOT),
    ("minecraft:panda", &PANDA),
    ("minecraft:parched", &PARCHED),
    ("minecraft:parrot", &PARROT),
    ("minecraft:phantom", &PHANTOM),
    ("minecraft:pig", &PIG),
    ("minecraft:piglin", &PIGLIN),
    ("minecraft:piglin_brute", &PIGLIN_BRUTE),
    ("minecraft:pillager", &PILLAGER),
    ("minecraft:polar_bear", &POLAR_BEAR),
    ("minecraft:pufferfish", &PUFFERFISH),
    ("minecraft:rabbit", &RABBIT),
    ("minecraft:ravager", &RAVAGER),
    ("minecraft:salmon", &SALMON),
    ("minecraft:sheep", &SHEEP),
    ("minecraft:shulker", &SHULKER),
    ("minecraft:silverfish", &SILVERFISH),
    ("minecraft:skeleton", &SKELETON),
    ("minecraft:skeleton_horse", &SKELETON_HORSE),
    ("minecraft:slime", &SLIME),
    ("minecraft:sniffer", &SNIFFER),
    ("minecraft:spider", &SPIDER),
    ("minecraft:squid", &SQUID),
    ("minecraft:stray", &STRAY),
    ("minecraft:strider", &STRIDER),
    ("minecraft:sulfur_cube", &SULFUR_CUBE),
    ("minecraft:tadpole", &TADPOLE),
    ("minecraft:trader_llama", &TRADER_LLAMA),
    ("minecraft:tropical_fish", &TROPICAL_FISH),
    ("minecraft:turtle", &TURTLE),
    ("minecraft:vex", &VEX),
    ("minecraft:vindicator", &VINDICATOR),
    ("minecraft:wandering_trader", &WANDERING_TRADER),
    ("minecraft:warden", &WARDEN),
    ("minecraft:witch", &WITCH),
    ("minecraft:wither", &WITHER),
    ("minecraft:wither_skeleton", &WITHER_SKELETON),
    ("minecraft:wolf", &WOLF),
    ("minecraft:zoglin", &ZOGLIN),
    ("minecraft:zombie", &ZOMBIE),
    ("minecraft:zombie_horse", &ZOMBIE_HORSE),
    ("minecraft:zombie_nautilus", &ZOMBIE_NAUTILUS),
    ("minecraft:zombie_villager", &ZOMBIE_VILLAGER),
    ("minecraft:zombified_piglin", &ZOMBIFIED_PIGLIN),
];

/// The row a kind's body is, by the name `EntityTypes` registers it under (`minecraft:` optional):
/// the box, the eye and the goals, and the name as the table spells it, which is the name the body
/// carries. `None` is a kind outside `KINDS`: no row, so nothing to build.
pub fn row(kind: &str) -> Option<(&'static str, &'static Row)> {
    let want = kind.strip_prefix("minecraft:").unwrap_or(kind);
    KINDS.iter().find(|(name, _)| name.strip_prefix("minecraft:").unwrap_or(name) == want).copied()
}

/// A body a mob can perceive. `Mob.isWithinMeleeAttackRange` reads the target's box; the sight line
/// runs eye to eye.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body { pub position: Vec3, pub width: f32, pub height: f32, pub eye: f32 }

impl Body {
    /// `Entity.makeBoundingBox`: the position is the box's bottom centre.
    pub fn box_of(self) -> Aabb { Aabb::from_bottom(self.position, self.width, self.height) }
    fn eye(self) -> Vec3 { self.position.plus(Vec3::new(0.0, self.eye as f64, 0.0)) }
}

/// `Player`'s box and eye height, for a body at a position.
pub fn player_body(position: Vec3) -> Body { Body { position, width: 0.6, height: 1.8, eye: 1.62 } }

/// One tick's report: what the AI decided and what it landed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    /// The goal that ran, as an index into `Row::goals`.
    pub goal: Option<usize>,
    /// The point the goal drew this tick: the answer a route search would take from here.
    pub drawn: Option<[f64; 3]>,
    /// The body this tick hit (its index in the tick's slice) and the damage row it lands.
    pub hit: Option<(usize, Hit)>,
    /// `Entity.jumping` on the tick the jump gate fired.
    pub jumped: bool,
    /// A projectile this tick loosed: its velocity and facing, from `body`'s shot. The goal says
    /// what left the body; the entity it becomes (a llama's spit) is the caller's to spawn, because
    /// the law has no spawner for a mob's shot and the goal is the only thing that decides when.
    pub shot: Option<body::Launch>,
}

/// A mob's state: the body (`Entity`'s position, velocity and turn), the AI's counters, the route.
#[derive(Clone, Debug)]
pub struct Mob {
    pub row: &'static Row,
    /// `Entity.position`: the box's bottom centre.
    pub position: Vec3,
    pub velocity: Vec3,
    pub y_rot: f32,
    pub on_ground: bool,
    pub horizontal_collision: bool,
    /// `LivingEntity.speed`, written by `MoveControl`.
    pub speed: f32,
    /// `LivingEntity.zza`, `xxa`.
    pub forward: f32,
    pub sideways: f32,
    /// `Entity.jumping`: what `JumpControl.tick` wrote from the move control's request.
    pub jumping: bool,
    /// `LivingEntity.noJumpDelay`.
    pub no_jump_delay: i32,
    /// `Entity.tickCount`, which `ServerLevel` raises once per tick before the body ticks.
    pub tick_count: i32,
    /// `Level.getGameTime`: the world's clock, which a goal's `lastCanUseCheck` is measured against.
    pub game_time: i32,
    /// `Entity.getId()`. The AI's parity is `(tickCount + id) % 2`, so the id is body state.
    pub id: i32,
    /// `LivingEntity.noActionTime`, raised every tick.
    pub no_action_time: i32,
    /// The waypoints `PathNavigation` holds, in order: the caller's route.
    pub route: Vec<[f64; 3]>,
    /// Per slot, whether the goal runs (`GoalSelector`'s running set), and its own count: a look's
    /// ticks, a seek's wait. The target selector's slots come first.
    pub running: [bool; SLOTS],
    count: [i32; SLOTS],
    /// `Mob.ambientSoundTime`.
    pub ambient: i32,
    /// The point the running goal wants walked to.
    pub wanted: Option<Vec3>,
    /// The body the melee chases, as an index into the tick's slice.
    pub target: Option<usize>,
    /// `MeleeAttackGoal.ticksUntilNextAttack`.
    pub ticks_until_next_attack: i32,
    /// `MeleeAttackGoal.lastCanUseCheck`: the goal may only look for a path once in twenty ticks.
    pub last_can_use_check: i32,
    /// `RangedAttackGoal.attackTime`, which starts at -1 and counts down to a shot.
    pub attack_time: i32,
    /// `RangedAttackGoal.seeTime`: the ticks the target has been in sight.
    pub see_time: i32,
    /// `PathNavigation.speedModifier`, set by whichever goal started the walk.
    pub speed_modifier: f64,
}

impl Mob {
    pub fn new(row: &'static Row, position: Vec3, id: i32) -> Self {
        Self {
            row, position, velocity: Vec3::default(), y_rot: 0.0, on_ground: false, horizontal_collision: false,
            speed: 0.0, forward: 0.0, sideways: 0.0, jumping: false, no_jump_delay: 0, tick_count: 0, game_time: 0, id,
            no_action_time: 0, route: Vec::new(), running: [false; SLOTS], count: [0; SLOTS], ambient: 0, wanted: None, target: None,
            ticks_until_next_attack: 0, last_can_use_check: 0, attack_time: -1, see_time: 0, speed_modifier: 0.0,
        }
    }

    /// `Entity.makeBoundingBox`.
    pub fn box_of(&self) -> Aabb { Aabb::from_bottom(self.position, self.row.width, self.row.height) }

    pub fn body(&self) -> Body { Body { position: self.position, width: self.row.width, height: self.row.height, eye: self.row.eye } }

    /// The body has somewhere to be: a route `MoveControl` is steering at, an input that asks for
    /// motion, ground it has not found, or a horizontal velocity the box's own last bit can still
    /// feel. A body with none of those is the recurrence's rest — a tick writes the same box back —
    /// and the only turn it owes is the AI's parity turn.
    ///
    /// The vertical velocity is deliberately not read: on the ground the sweep clips it to nothing,
    /// which is why the resting vertical term is the gravity fixed point and not zero.
    pub fn moving(&self) -> bool {
        !self.route.is_empty()
            || !self.on_ground
            || self.jumping
            || self.forward != 0.0
            || self.sideways != 0.0
            || self.position.x + self.velocity.x != self.position.x
            || self.position.z + self.velocity.z != self.position.z
    }

    /// The ticks between two of a mob's turns, for a body at rest on the ground: the counts and
    /// [`travel`] itself, with no AI (no goal selector, no sight ray, no draw). The sweep is skipped
    /// inside [`travel`] on [`moving`]'s own answer, so the schedule's predicate and the tick's are one.
    pub fn idle(&mut self, world: &impl World, ticks: i32) {
        debug_assert!(self.route.is_empty() && self.on_ground && !self.jumping, "idle is for a body at rest");
        self.jumping = false;                                        // MoveControl with no waypoint
        self.forward = 0.0;
        self.no_jump_delay = 0;                                      // the jump gate, no request
        for _ in 0..ticks {
            self.tick_count += 1;                                    // ServerLevel.tickNonPassenger
            self.game_time += 1;                                     // Level.tick
            self.no_action_time += 1;                                // Mob.serverAiStep
            body::drop_small_motion(&mut self.velocity);              // LivingEntity.aiStep
            travel(world, self, true);
        }
    }

    /// One tick, in `Mob.serverAiStep`'s order.
    pub fn tick(&mut self, world: &impl World, foes: &[Body], draws: &mut (impl RandomSource + ?Sized)) -> Step {
        let mut out = Step::default();
        body::drop_small_motion(&mut self.velocity);                  // LivingEntity.aiStep
        let in_water = fluid_height(world, self.box_of(), crate::FluidKind::Water) > 0.0;
        self.ai(&[], self.row.goals, world, Senses { in_water, foes, ..Senses::default() }, draws, &mut out);
        out.jumped = self.steer(world);                              // the navigation, MoveControl, the jump
        travel(world, self, false);                                  // LivingEntity.aiStep: travelInAir
        out
    }

    /// `Mob.playHurtSound`: a hurt body resets its ambient clock before it makes the sound, so a
    /// body that has just been struck is quiet for its kind's interval (`resetAmbientSoundTime`,
    /// `Mob.txt:497`). The sound is `LivingEntity.makeSound`'s `getVoicePitch`, which is two
    /// `nextFloat`s of the body's own random whatever the body's age.
    pub fn hurt(&mut self, interval: i32, draws: &mut (impl RandomSource + ?Sized)) {
        self.ambient = -interval;
        draws.next_float();
        draws.next_float();
    }

    /// `Mob.serverAiStep` from the navigation to the jump gate, once the selectors have run:
    /// `PathNavigation.followThePath` drops the waypoints the body stands on, `MoveControl` turns
    /// at most 90° toward the next and takes the goal's speed, and the gate lifts. A world whose
    /// own sweep moves the body ([`SimWorld`](crate::sim::SimWorld)) stops here and reads the
    /// velocity the gate left; [`Mob::tick`] goes on to the move.
    pub fn steer(&mut self, world: &impl World) -> bool {
        advance(self);
        let steer = match self.route.first().copied() {
            Some([x, y, z]) => Steer::To { at: Vec3::new(x, y, z), speed_modifier: self.speed_modifier },
            None => Steer::Wait,
        };
        move_control(world, self, steer);                            // MoveControl.tick, JumpControl.tick
        jump_gate(world, self)                                       // LivingEntity.aiStep: the jump
    }
}

/// Where the move control is being sent this tick: `MoveControl`'s operations less `STRAFE`, which
/// no landed goal asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Steer {
    /// `MoveControl.Operation.WAIT`.
    Wait,
    /// `MoveControl.setWantedPosition`: a waypoint and the goal's speed modifier.
    To { at: Vec3, speed_modifier: f64 },
}

// ---------------------------------------------------------------------------------------------
// The schedule: a body's AI per tick is a table of draws.

/// `Goal.Flag`, as bits: what a started goal locks against the goals after it.
pub const MOVE: u8 = 1;
pub const LOOK: u8 = 2;
pub const JUMP: u8 = 4;
pub const TARGET: u8 = 8;

/// One goal as `GoalSelector` holds it: its priority, the flags it locks, and the rule of its draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot { pub priority: u8, pub flags: u8, pub rule: Rule }

/// What a goal draws: the gate in its `canUse`, what its `start` takes, and what holds it running.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    /// `FloatGoal`: held while the body is in water past `getFluidJumpThreshold`; its tick, every
    /// tick, asks the jump on `nextFloat() < 0.8f`.
    Float,
    /// `WaterAvoidingRandomStrollGoal`: a hundred ticks of no action close it, then one draw in
    /// `reduced(interval)`, then the point ([`stroll_point`]) `xz` out and `y` up or down. `start`
    /// walks there at `speed_modifier`; held while the route lasts.
    Stroll { speed_modifier: f64, interval: i32, xz: i32, y: i32 },
    /// `MeleeAttackGoal` (a zombie's `ZombieAttackGoal`): the target goal's one draw in `reduced(10)`
    /// and the twenty-tick re-check, then walk at the target and hit it on `Row::attack_interval`
    /// while it is within reach. Held while the target lives and a route lasts.
    Melee { speed_modifier: f64 },
    /// `LeapAtTargetGoal`: `start` replaces the velocity with the direction to the target —
    /// `normalize() * 0.4 + the velocity it already had * 0.2`, the raw difference where that is
    /// shorter than `1e-7` — and the vertical `yd`, the kind's constructor number (`0.3f` for a cat,
    /// `0.4f` for a spider, a fox and a wolf). Held while the body is off the ground.
    Leap { yd: f32 },
    /// `RangedAttackGoal` over a kind whose `performRangedAttack` is a `Projectile.shoot`: its own
    /// clock (`interval` is `attackIntervalMin` = `attackIntervalMax`), `attackRadius`, and the
    /// `power`/`inaccuracy` the kind hands `Projectile.shoot` — the goal's clamped distance factor is
    /// dropped by a kind whose shot takes its power from itself, which is why the rule carries them.
    Ranged { speed_modifier: f64, interval: i32, radius: f32, power: f32, inaccuracy: f32 },
    /// `LookAtPlayerGoal`: `nextFloat() < 0.02f`, then a player within `range`; `start` draws
    /// `40 + nextInt(40)` look ticks.
    Look { range: f64 },
    /// `RandomLookAroundGoal`: `nextFloat() < 0.02f`; `start` draws the angle (`nextDouble`) and
    /// `20 + nextInt(20)` look ticks, held while they last.
    LookAround,
    /// `NearestAttackableTargetGoal`: one draw in `reduced(10)`, then a body of its kind within the
    /// follow range — a player when `player`, and otherwise a kind the law holds no body of.
    Hunt { player: bool },
    /// `RemoveBlockGoal` over `MoveToBlockGoal` (a zombie's turtle egg): its wait counts down on its
    /// turns, and spent it finds no block and redraws `reduced(200 + nextInt(200))`.
    Seek,
}

/// A kind's schedule: `getAmbientSoundInterval` (`Mob` 80, `Animal` 120), whether it burns in
/// daylight (`EntityTypeTags.BURN_IN_DAYLIGHT`, `Mob.aiStep`'s `burnUndead`), and its two selectors
/// in the order `registerGoals` added them. `GoalSelector.availableGoals` is a `LinkedHashSet`, so
/// the walk is insertion order and a priority only decides who may replace whom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Schedule { pub ambient: i32, pub burns: bool, pub targets: &'static [Slot], pub goals: &'static [Slot] }

pub const fn slot(priority: u8, flags: u8, rule: Rule) -> Slot { Slot { priority, flags, rule } }

impl Schedule {
    /// `Mob.aiStep`'s `burnUndead` after the move: in daylight under the sky (`isSunBurnTick`'s
    /// `getLightLevelDependentMagicValue() > 0.5f`) a burning kind draws its `nextFloat` whatever
    /// else holds. What the roll lights is the fire's row, which the law's body does not carry.
    pub fn burn<R: RandomSource + ?Sized>(&self, sky: bool, r: &mut R) {
        if self.burns && sky { r.next_float(); }
    }
}

/// `AbstractCow.registerGoals`: float 0, stroll 5, look 6, look around 7. `Pig.registerGoals` holds
/// the same four one priority on (0, 6, 7, 8), which replaces nobody differently. Panic, breed,
/// tempt and follow-parent draw nothing until a hurt, a partner, a held food or a parent holds them,
/// and the law's bodies have none of the four.
pub const GRAZER: Schedule = Schedule { ambient: 120, burns: false, targets: &[], goals: &[
    slot(0, JUMP, Rule::Float),
    slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }),
    slot(6, LOOK, Rule::Look { range: 6.0 }),
    slot(7, MOVE | LOOK, Rule::LookAround),
]};

/// `Zombie.registerGoals` then `addBehaviourGoals`: the turtle egg 4, look 8, look around 8, then the
/// attack 2 and the village walk 6 (no draw before a target or a village) and the stroll 7. Its
/// targets: hurt-by 1 (no draw), then players 2, villagers 3, golems 3 and baby turtles 5.
pub const ZOMBIE_SCHEDULE: Schedule = Schedule { ambient: 80, burns: true,
    targets: &[
        slot(2, TARGET, Rule::Hunt { player: true }),
        slot(3, TARGET, Rule::Hunt { player: false }),
        slot(3, TARGET, Rule::Hunt { player: false }),
        slot(5, TARGET, Rule::Hunt { player: false }),
    ],
    goals: &[
        slot(4, MOVE | JUMP, Rule::Seek),
        slot(8, LOOK, Rule::Look { range: 8.0 }),
        slot(8, MOVE | LOOK, Rule::LookAround),
        slot(7, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }),
    ],
};

/// `AbstractSkeleton.registerGoals`: restrict-sun 2, flee-sun 3 and avoid-wolf 3 (no draw before a
/// fire or a wolf), the stroll 5, look 6, look around 6; the bow goal `reassessWeaponGoal` adds draws
/// nothing without a target. Its targets: hurt-by 1, then players 2, golems 3 and baby turtles 3.
pub const SKELETON_SCHEDULE: Schedule = Schedule { ambient: 80, burns: true,
    targets: &[
        slot(2, TARGET, Rule::Hunt { player: true }),
        slot(3, TARGET, Rule::Hunt { player: false }),
        slot(3, TARGET, Rule::Hunt { player: false }),
    ],
    goals: &[
        slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }),
        slot(6, LOOK, Rule::Look { range: 8.0 }),
        slot(6, MOVE | LOOK, Rule::LookAround),
    ],
};

/// The kinds whose schedule is read from the jar and measured against nature, by `EntityTypes` name.
pub fn schedule(kind: &str) -> Option<&'static Schedule> {
    let kind = kind.strip_prefix("minecraft:").unwrap_or(kind);
    match kind {
        "cow" | "pig" => Some(&GRAZER),
        "zombie" => Some(&ZOMBIE_SCHEDULE),
        "skeleton" => Some(&SKELETON_SCHEDULE),
        _ => None,
    }
}

/// What a body's AI reads of the world on a tick, taken before its move.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Senses<'a> {
    /// `Entity.isInWater`.
    pub in_water: bool,
    /// `FloatGoal.canUse`: in water past `getFluidJumpThreshold`.
    pub floats: bool,
    /// The squared distance to the world's player, if it has one.
    pub player: Option<f64>,
    /// The bodies `Sensing` holds, which a melee, a leap or a shot spends its target on.
    pub foes: &'a [Body],
}

/// The goals a body can hold: a selector's slots, the target selector's first.
pub const SLOTS: usize = 8;

// ---------------------------------------------------------------------------------------------
// The points a goal draws.

/// `WaterAvoidingRandomStrollGoal.getPosition`: in water `LandRandomPos.getPos(mob, 15, 7)` and, when
/// it finds nothing, `RandomStrollGoal`'s `DefaultRandomPos.getPos(mob, xz, y)`; on land the
/// `nextFloat() >= 0.001f` that picks between them first.
pub fn stroll_point<R: RandomSource + ?Sized>(world: &impl World, at: Vec3, xz: i32, y: i32, in_water: bool, r: &mut R) -> Option<Vec3> {
    if in_water { return random_pos(world, at, 15, 7, true, r).or_else(|| random_pos(world, at, xz, y, false, r)); }
    let land = r.next_float() >= 0.001f32;     // LandRandomPos, or DefaultRandomPos one time in a thousand
    random_pos(world, at, xz, y, land, r)
}

/// `RandomPos.generateRandomPos`: all ten attempts are drawn, each a `generateRandomDirection` (three
/// `nextInt`s, `2*xz+1` and `2*y+1` wide) walked `xz` blocks out from the body; on `land` it is lifted
/// out of solid ground and refused where it is water. The best by `getWalkTargetValue` is kept, and
/// that score is `0.0` for every kind here, so the **first** candidate wins and the nine after it are
/// drawn and dropped.
fn random_pos<R: RandomSource + ?Sized>(world: &impl World, at: Vec3, xz: i32, y: i32, land: bool, r: &mut R) -> Option<Vec3> {
    let mut best = None;
    for _ in 0..10 {
        let (dx, dy, dz) = (r.next_int(2 * xz + 1) - xz, r.next_int(2 * y + 1) - y, r.next_int(2 * xz + 1) - xz);
        if best.is_some() { continue; }
        let mut cell = [math::floor(at.x) + dx, math::floor(at.y) + dy, math::floor(at.z) + dz];
        // GoalUtils.isNotStable: the cell under the candidate must render solid
        // (`PathNavigation.isStableDestination`). The law's cell has no occlusion, so it reads a
        // suffocating cube of the default friction: the full cubes that do not render solid are the
        // ice and slime blocks, and their friction is their own.
        let under = world.block([cell[0], cell[1] - 1, cell[2]]);
        if !under.suffocating || under.friction != 0.6 { continue; }
        if land {
            // RandomPos.moveUpOutOfSolid: the first cell above the column that is not solid.
            while solid(world, cell) { cell[1] += 1; }
            // GoalUtils.isWater: a liquid cell is not ground to walk to.
            let block = world.block(cell);
            if block.fluid.kind == crate::FluidKind::Water || block.water_block { continue; }
        }
        best = Some(Vec3::new(cell[0] as f64 + 0.5, cell[1] as f64, cell[2] as f64 + 0.5)); // Vec3.atBottomCenterOf
    }
    best
}

/// A cell a body cannot be inside: `BlockState.isSolid`'s `legacySolid`, read as the collision shape
/// the law carries (a cell with no collision shape is never solid).
fn solid(world: &impl World, cell: BlockPos) -> bool {
    !world.block(cell).air && !world.collision_shape(cell, CollisionContext::empty(cell[1] as f64)).is_empty()
}

impl Mob {
    /// One tick of a body nature runs up to its move: `Mob.baseTick`'s ambient sound, then
    /// [`Mob::ai`] over the kind's two selectors and [`Mob::steer`]. Returns whether `JumpControl`
    /// was asked to jump.
    pub fn think<R: RandomSource + ?Sized>(&mut self, s: &Schedule, world: &impl World, senses: Senses, r: &mut R) -> bool {
        let time = self.ambient;
        self.ambient += 1;
        if r.next_int(1000) < time {
            self.ambient = -s.ambient;          // resetAmbientSoundTime, then getVoicePitch's two
            r.next_float();
            r.next_float();
        }
        let float = self.ai(s.targets, s.goals, world, senses, r, &mut Step::default());
        self.steer(world);
        float
    }

    /// `Mob.serverAiStep` up to the navigation: the clocks, both selectors whole on the AI's parity,
    /// then `GoalSelector.tickRunningGoals` — off the parity only the goals that ask every tick do
    /// anything, and a goal with no `tick` is the same either way. Returns the float's jump.
    fn ai<R: RandomSource + ?Sized>(&mut self, targets: &[Slot], goals: &[Slot], world: &impl World, s: Senses, r: &mut R, out: &mut Step) -> bool {
        self.tick_count += 1;                                        // ServerLevel.tickNonPassenger
        self.game_time += 1;                                         // Level.tick
        self.no_action_time += 1;                                    // Mob.serverAiStep
        let whole = ai_turn(self.tick_count, self.id);
        let mut jump = false;
        for (base, slots) in [(0, targets), (targets.len(), goals)] {
            if whole { self.select(base, slots, world, s, r, out); }
            let running = self.running;
            for (i, slot) in slots.iter().enumerate().filter(|(i, _)| running[base + i]) {
                match slot.rule {
                    Rule::Float => jump |= r.next_float() < 0.8f32,
                    Rule::Look { .. } | Rule::LookAround => self.count[base + i] -= 1,
                    Rule::Melee { .. } => melee(world, self, s.foes, out),
                    Rule::Ranged { speed_modifier, interval, radius, power, inaccuracy } =>
                        ranged(world, self, s.foes, r, out, speed_modifier, interval, radius, power, inaccuracy),
                    _ => {}
                }
            }
        }
        out.goal = self.running[targets.len()..targets.len() + goals.len()].iter().position(|on| *on);
        jump
    }

    /// `GoalSelector.tick` over one selector: stop what cannot continue, then start, in insertion
    /// order, each goal whose flags it may take and whose `canUse` holds.
    fn select<R: RandomSource + ?Sized>(&mut self, base: usize, slots: &[Slot], world: &impl World, s: Senses, r: &mut R, out: &mut Step) {
        for (i, slot) in slots.iter().enumerate() {
            if self.running[base + i] && !self.continues(base + i, slot.rule, s) { self.stop(base + i, slot.rule); }
        }
        for (i, slot) in slots.iter().enumerate() {
            let running = self.running;
            let held = |j: usize| running[base + j] && slots[j].flags & slot.flags != 0;
            // goalCanBeReplacedForAllFlags: every holder of a shared flag has a larger priority.
            if self.running[base + i] || (0..slots.len()).any(|j| held(j) && slots[j].priority <= slot.priority) { continue; }
            if !self.can_use(base + i, slot.rule, world, s, r, out) { continue; }
            for j in 0..slots.len() { if held(j) { self.stop(base + j, slots[j].rule); } }
            self.running[base + i] = true;
            self.start(base + i, slot.rule, s, r);
        }
    }

    fn can_use<R: RandomSource + ?Sized>(&mut self, i: usize, rule: Rule, world: &impl World, s: Senses, r: &mut R, out: &mut Step) -> bool {
        let near = |range: f64| s.player.is_some_and(|d| d <= range * range);
        match rule {
            Rule::Float => s.floats,
            Rule::Look { range } => r.next_float() < 0.02f32 && near(range),
            Rule::LookAround => r.next_float() < 0.02f32,
            Rule::Hunt { player } => r.next_int(clock::reduced(10)) == 0 && player && near(self.row.follow),
            Rule::Seek => {
                if self.count[i] > 0 { self.count[i] -= 1 } else { self.count[i] = clock::reduced(200 + r.next_int(200)) }
                false
            }
            Rule::Stroll { interval, xz, y, .. } => {
                if self.no_action_time >= 100 || r.next_int(clock::reduced(interval)) != 0 { return false; }
                let Some(point) = stroll_point(world, self.position, xz, y, s.in_water, r) else { return false };
                self.wanted = Some(point);
                out.drawn = Some([point.x, point.y, point.z]);
                true
            }
            // NearestAttackableTargetGoal.canUse (one draw in `reduced(10)`) into MeleeAttackGoal.canUse:
            // twenty ticks between looks, a live target, and a way to it — a path, or the reach.
            Rule::Melee { .. } => {
                if r.next_int(clock::reduced(10)) != 0 { return false; }
                if self.game_time.wrapping_sub(self.last_can_use_check) < 20 { return false; }
                self.last_can_use_check = self.game_time;
                let Some(t) = nearest(world, self, s.foes) else { return false };
                self.target = Some(t);
                !self.route.is_empty() || in_reach(self, s.foes[t])
            }
            // LeapAtTargetGoal.canUse, in the jar's order: a body nobody rides, a target, a squared
            // distance between four and sixteen, ground under the feet, and one draw in `reduced(5)`.
            Rule::Leap { .. } => {
                if !self.on_ground { return false; }
                let Some(t) = target_of(world, self, s.foes) else { return false };
                let distance = s.foes[t].position.minus(self.position).length_sqr();
                if !(LEAP_NEAR..=LEAP_FAR).contains(&distance) { return false; }
                if r.next_int(clock::reduced(LEAP_INTERVAL)) != 0 { return false; }
                self.target = Some(t);
                true
            }
            // RangedAttackGoal.canUse: `target != null && target.isAlive()`, and nothing else — no draw,
            // no hold, no distance. The target is the one a target goal found; the law has no target
            // goals, so the caller's foe slice is that goal (`target_of`).
            Rule::Ranged { .. } => {
                self.target = target_of(world, self, s.foes);
                self.target.is_some()
            }
        }
    }

    fn start<R: RandomSource + ?Sized>(&mut self, i: usize, rule: Rule, s: Senses, r: &mut R) {
        let foes = s.foes;
        // `GroundPathNavigation.canUpdatePath`: a body on the ground or in a liquid can be given a
        // path; one in the air cannot, and `moveTo` hands it none — the goal then has no route and
        // stops on its next tick, which is why a mob falling past its own point never walks to it.
        let pathable = self.on_ground || s.in_water;
        match rule {
            Rule::Look { .. } => self.count[i] = 40 + r.next_int(40),
            Rule::LookAround => { r.next_double(); self.count[i] = 20 + r.next_int(20); }
            // RandomStrollGoal.start: navigation.moveTo(x, y, z, speedModifier) replaces the path
            // with the one to the point `canUse` drew. On clear ground the search finds the straight
            // line of nodes to it, so that line is the route; a caller with a search of its own
            // overwrites it after the tick, which is one route later and never a different one.
            Rule::Stroll { speed_modifier, .. } => {
                self.speed_modifier = speed_modifier;
                self.route = match self.wanted {
                    Some(point) if pathable => clear_route(self.position, point),
                    _ => Vec::new(),
                };
            }
            // MeleeAttackGoal.start: navigation.moveTo(path, speedModifier) — the path `canUse` found
            // stays, so the route the caller supplied is the one walked.
            Rule::Melee { speed_modifier } => {
                self.speed_modifier = speed_modifier;
                self.ticks_until_next_attack = 0;
                self.wanted = self.target.and_then(|t| foes.get(t)).map(|f| f.position);
            }
            // LeapAtTargetGoal.start: the goal writes the body's velocity and touches no navigation.
            Rule::Leap { yd } => leap(self, foes, yd),
            // RangedAttackGoal has no `start`: its clock begins at -1 in the constructor.
            _ => {}
        }
    }

    /// `canContinueToUse`. A stroll's and a melee's read the navigation, which is the caller's route.
    fn continues(&self, i: usize, rule: Rule, s: Senses) -> bool {
        let near = |range: f64| s.player.is_some_and(|d| d <= range * range);
        let target = self.target.is_some_and(|t| t < s.foes.len());
        match rule {
            Rule::Float => s.floats,
            Rule::Look { range } => near(range) && self.count[i] > 0,
            Rule::LookAround => self.count[i] >= 0,
            Rule::Hunt { player } => player && near(self.row.follow),
            Rule::Seek => false,
            Rule::Stroll { .. } => !self.route.is_empty(),
            // MeleeAttackGoal with `followingTargetEvenIfNotSeen` false: a live target and a path.
            Rule::Melee { .. } => target && !self.route.is_empty(),
            Rule::Leap { .. } => !self.on_ground,
            // `canUse() || (target.isAlive() && !navigation.isDone())`.
            Rule::Ranged { .. } => target || !self.route.is_empty(),
        }
    }

    /// `RandomStrollGoal.stop` and `MeleeAttackGoal.stop` stop the navigation; `RangedAttackGoal.stop`
    /// clears its own three fields; every other goal here has no `stop`.
    fn stop(&mut self, i: usize, rule: Rule) {
        self.running[i] = false;
        match rule {
            Rule::Stroll { .. } | Rule::Melee { .. } => {
                self.route.clear();
                self.wanted = None;
                self.forward = 0.0;
                self.speed = 0.0;
            }
            Rule::Ranged { .. } => { self.target = None; self.see_time = 0; self.attack_time = -1; }
            _ => {}
        }
    }
}

/// `LeapAtTargetGoal.start`: `setDeltaMovement(dir.x, yd, dir.z)`, where `dir` is the raw difference
/// to the target and is replaced by `normalize() * 0.4 + deltaMovement * 0.2` when that difference is
/// longer than `1e-7`. Not `jumpFromGround`: a leap replaces the velocity, takes no max with what the
/// body had and adds no sprint term, so its vertical is the goal's own number and never
/// `JUMP_STRENGTH`.
fn leap(m: &mut Mob, foes: &[Body], yd: f32) {
    let mut dir = match m.target.and_then(|i| foes.get(i)) {
        Some(foe) => Vec3::new(foe.position.x - m.position.x, 0.0, foe.position.z - m.position.z),
        None => Vec3::default(),
    };
    if dir.length_sqr() > 1.0e-7 { dir = dir.normalize().scale(LEAP_ALONG).plus(m.velocity.scale(LEAP_KEEP)); }
    m.velocity = Vec3::new(dir.x, yd as f64, dir.z);
}

/// `RangedAttackGoal.tick` for a kind whose shot is a `Projectile.shoot`: the sight counter, the
/// navigation's stop or go, and the shot on the goal's own clock.
///
/// Two of the jar's lines have nothing left to do once the numbers are the llama's, and they are
/// named rather than written as dead code. The distance factor
/// `f = (float)Math.sqrt(d2) / attackRadius` feeds `Mth.clamp(f, 0.1f, 1.0f)` — a power
/// `Llama.spit` drops, because its `performRangedAttack` takes the target and nothing else — and it
/// feeds `attackTime`, as `floor(f * (attackIntervalMax - attackIntervalMin) + attackIntervalMin)`,
/// which with the two bounds equal to forty is forty whatever the distance. So the row's `power` and
/// `inaccuracy` are what leaves, and the interval is the row's one number. A kind that passes two
/// different bounds, or that reads the clamped factor, is a field away.
fn ranged(world: &impl World, m: &mut Mob, foes: &[Body], draws: &mut (impl RandomSource + ?Sized), out: &mut Step,
          speed_modifier: f64, interval: i32, radius: f32, power: f32, inaccuracy: f32) {
    let Some(i) = m.target.filter(|i| *i < foes.len()) else { return };
    let target = foes[i];
    let distance = target.position.minus(m.position).length_sqr();          // distanceToSqr(x, y, z)
    let sight = sees(world, m.body(), target);
    m.see_time = if sight { m.see_time + 1 } else { 0 };
    let reach = (radius as f64) * (radius as f64);                          // attackRadiusSqr
    if distance <= reach && m.see_time >= RANGED_SEEN {
        m.wanted = None;                                                    // navigation.stop()
    } else {
        m.wanted = Some(target.position);                                   // navigation.moveTo(target, ..)
        m.speed_modifier = speed_modifier;
    }
    // `LookControl.setLookAt(target, 30.0f, 30.0f)` runs after `MoveControl.tick` in
    // `Mob.serverAiStep` and writes `yRot` toward the target — the frame the body then walks in — so
    // it is a gap and not a no-op: [`Mob`] has no look control and no pitch field. The shot does not
    // need it: `spit` takes its direction from the two positions, never from `yRot`.
    m.attack_time -= 1;
    if m.attack_time == 0 {
        if !sight { return; }               // the jar returns before the clock is reset
        out.shot = Some(spit(m, target, draws, power, inaccuracy));
        m.attack_time = interval;           // floor(f * 0 + attackIntervalMin)
    } else if m.attack_time < 0 {
        m.attack_time = interval;           // Mth.lerp(x, attackIntervalMin, attackIntervalMax), equal
    }
}

/// `Llama.spit` over `Projectile.shoot`: the direction to the target's third height from the mouth
/// the spit leaves, its vertical lifted by a fifth of the horizontal distance, then
/// `body::Launch::along`. The six draws are `RandomSource.triangle`'s two an axis.
fn spit(m: &Mob, target: Body, draws: &mut (impl RandomSource + ?Sized), power: f32, inaccuracy: f32) -> body::Launch {
    let dx = target.position.x - m.position.x;
    let mouth = m.position.y + m.row.eye as f64 - 0.10000000149011612;      // getEyeY() - 0.1
    let dy = (target.position.y + target.height as f64 * (1.0 / 3.0)) - mouth;
    let dz = target.position.z - m.position.z;
    let lift = (dx * dx + dz * dz).sqrt() * 0.20000000298023224;
    body::Launch::along(Vec3::new(dx, dy + lift, dz), power, inaccuracy, [
        draws.next_double(), draws.next_double(), draws.next_double(),
        draws.next_double(), draws.next_double(), draws.next_double(),
    ])
}

/// Who a goal that spends a target spends it on. The jar's **target goals** pick this body
/// (`NearestAttackableTargetGoal`, a hurt, an owner's enemy); the law has no target goals, so the
/// caller's foe slice is the filter and a target the body already holds is kept — which is the field
/// `LeapAtTargetGoal.canUse` and `RangedAttackGoal.canUse` read (`mob.getTarget()`) — with the
/// nearest body within `FOLLOW_RANGE` and in sight standing in for the one a target goal would have
/// found.
fn target_of(world: &impl World, m: &Mob, foes: &[Body]) -> Option<usize> {
    m.target.filter(|i| *i < foes.len()).or_else(|| nearest(world, m, foes))
}

/// `NearestAttackableTargetGoal.findTarget` under `TargetGoal.getFollowDistance`: the nearest body
/// within `FOLLOW_RANGE` whose sight line is clear (`mustSee`).
pub fn nearest(world: &impl World, m: &Mob, foes: &[Body]) -> Option<usize> {
    let reach = m.row.follow * m.row.follow;
    let eye = m.body();
    foes.iter().enumerate()
        .filter(|(_, f)| f.position.minus(m.position).length_sqr() <= reach && sees(world, eye, **f))
        .min_by(|(_, a), (_, b)| a.position.minus(m.position).length_sqr().total_cmp(&b.position.minus(m.position).length_sqr()))
        .map(|(i, _)| i)
}

/// `MeleeAttackGoal.tick`: the cooldown falls by one, and the blow lands when it is time, the body is
/// within reach and the sight line is clear.
fn melee(world: &impl World, m: &mut Mob, foes: &[Body], out: &mut Step) {
    m.ticks_until_next_attack = (m.ticks_until_next_attack - 1).max(0);   // MeleeAttackGoal.tick
    let Some(i) = m.target.filter(|i| *i < foes.len()) else { return };
    let target = foes[i];
    if m.ticks_until_next_attack > 0 || !in_reach(m, target) || !sees(world, m.body(), target) { return; }
    m.ticks_until_next_attack = m.row.attack_interval;                     // resetAttackCooldown
    if let Some(hit) = m.row.hit { out.hit = Some((i, hit)); }
}

/// `Mob.isWithinMeleeAttackRange`: the body's box inflated by the reach on the two horizontal axes
/// meets the target's hitbox.
fn in_reach(m: &Mob, target: Body) -> bool {
    let (b, r) = (m.box_of(), default_attack_reach());
    Aabb::new(b.min.x - r, b.min.y, b.min.z - r, b.max.x + r, b.max.y, b.max.z + r).intersects(target.box_of())
}

/// `Sensing.hasLineOfSight`: `Level.clip` from eye to eye against the collision shapes
/// (`ClipContext.Block.COLLIDER`, `ClipContext.Fluid.NONE`) misses.
pub fn sees(world: &impl World, from: Body, to: Body) -> bool { !blocked(world, from.eye(), to.eye()) }

fn blocked(world: &impl World, from: Vec3, to: Vec3) -> bool {
    let context = CollisionContext::empty(from.y);
    crate::basis::ray::cells(from, to, |p| {
        let shape = world.collision_shape(p, context).view();
        if shape.is_empty() { return false; }
        let at = Vec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
        let n = [shape.coords[0].len().saturating_sub(1), shape.coords[1].len().saturating_sub(1), shape.coords[2].len().saturating_sub(1)];
        let [nx, ny, nz] = n;
        for x in 0..nx { for y in 0..ny { for z in 0..nz {
            if !shape.is_full([x, y, z]) { continue; }
            let bounds = Aabb::new(
                at.x + shape.coord(0, x), at.y + shape.coord(1, y), at.z + shape.coord(2, z),
                at.x + shape.coord(0, x + 1), at.y + shape.coord(1, y + 1), at.z + shape.coord(2, z + 1));
            if bounds.contains(from) || bounds.clip(from, to).is_some() { return true; }
        } } }
        false
    })
}

// ---------------------------------------------------------------------------------------------
// The body: `PathNavigation`, `MoveControl`, the jump gate, `travelInAir`.

/// `PathNavigation.followThePath`: a waypoint is reached when the horizontal distance is under
/// `bbWidth > 0.75 ? bbWidth/2 : 0.75 - bbWidth/2` and the vertical under
/// `getMaxVerticalDistanceToWaypoint`, which is 1. The waypoint is `Path.getNextEntityPos`, the
/// node's centre, which is what a route entry holds.
fn advance(m: &mut Mob) {
    let max = if m.row.width > 0.75 { m.row.width / 2.0 } else { 0.75 - m.row.width / 2.0 } as f64;
    while let Some([x, y, z]) = m.route.first().copied() {
        let (dx, dz) = ((m.position.x - x).abs(), (m.position.z - z).abs());
        if dx < max && dz < max && (m.position.y - y).abs() < 1.0 { m.route.remove(0); } else { break }
    }
}

/// The path a search on clear ground finds, as `Path.getNextEntityPos` hands each node to
/// `MoveControl`: one block along each axis the point differs on, at the block's centre.
/// `Path.nextNodeIndex` starts at one because node zero is the cell the body stands in, so the
/// body's own cell is never a waypoint, and `PathNavigation.moveTo` searches to within one cell
/// (`createPath(x, y, z, 1)`), so the last node is the one that close and not the point's own cell.
/// A point in the body's own cell is one node.
fn clear_route(from: Vec3, to: Vec3) -> Vec<[f64; 3]> {
    let (here, goal) = (block_pos(from), block_pos(to));
    let step = |a: i32, b: i32| (b - a).signum();
    let (mut x, mut z) = (here[0], here[2]);
    let mut route = Vec::new();
    while x != goal[0] || z != goal[2] {
        x += step(x, goal[0]);
        z += step(z, goal[2]);
        let last = (x - goal[0]).abs() + (z - goal[2]).abs() <= 1;
        let y = if x == goal[0] && z == goal[2] { to.y } else { here[1] as f64 };
        route.push([x as f64 + 0.5, y, z as f64 + 0.5]);
        if last { break }
    }
    if route.is_empty() { route.push([to.x, to.y, to.z]); }
    route
}

/// `MoveControl.tick` then `JumpControl.tick`: turn up to 90° a tick toward the waypoint, take the
/// goal's speed, and read the jump rule — lift when the waypoint is more than a step up and close, or
/// when the body stands inside a cell's collision shape that is not a fence.
fn move_control(world: &impl World, m: &mut Mob, steer: Steer) {
    m.jumping = false;
    let Steer::To { at, speed_modifier } = steer else { m.forward = 0.0; return };
    let (dx, dz, dy) = (at.x - m.position.x, at.z - m.position.z, at.y - m.position.y);
    if dx * dx + dy * dy + dz * dz < 2.500000277905201e-7 { m.forward = 0.0; return; }
    let facing = (math::atan2(dz, dx) * 57.2957763671875) as f32 - 90.0;
    m.y_rot = rotlerp(m.y_rot, facing, 90.0);
    m.speed = (speed_modifier * m.row.speed) as f32;
    m.forward = m.speed;                     // Mob.setSpeed writes zza with the speed
    let pos = block_pos(m.position);
    let block = world.block(pos);
    let shape = world.collision_shape(pos, CollisionContext::empty(m.position.y));
    let top = shape.coords[1].last().copied().unwrap_or(0.0);
    m.jumping = if dy > m.row.step as f64 { dx * dx + dz * dz < (1.0f32.max(m.row.width) as f64).powi(2) }
        else if shape.is_empty() { false }
        else if m.position.y >= top + pos[1] as f64 { false }
        else { !block.fence };
}

/// `Mth.rotlerp`: turn `from` toward `to` by at most `limit` degrees, wrapped into `[0, 360)`.
fn rotlerp(from: f32, to: f32, limit: f32) -> f32 {
    let mut d = math::wrap_degrees(to - from);
    if d > limit { d = limit; }
    if d < -limit { d = -limit; }
    let mut out = from + d;
    if out < 0.0 { out += 360.0; }
    else if out > 360.0 { out -= 360.0; }
    out
}

/// `LivingEntity.aiStep`'s jump gate: with a request in hand and the body on the ground,
/// `jumpFromGround` fires unless `noJumpDelay` holds it; no request clears the delay. The water
/// branch above it (`jumpInLiquid`) is not landed: no goal in a row asks for it yet.
fn jump_gate(world: &impl World, m: &mut Mob) -> bool {
    if !m.jumping { m.no_jump_delay = 0; return false; }
    if !m.on_ground || m.no_jump_delay != 0 { return false; }
    let below = body::below_cell(m.position);
    // getBlockJumpFactor: the cell at the feet, or the one under it when that one is neutral.
    let here = world.block(block_pos(m.position)).jump_factor;
    let factor = if here == 1.0 { world.block(below).jump_factor } else { here };
    let power = m.row.jump as f32 * factor;                          // getJumpPower x getBlockJumpFactor
    if power <= 1.0e-5 { return false; }
    m.velocity.y = (power as f64).max(m.velocity.y);                  // jumpFromGround
    m.no_jump_delay = 10;
    true
}

/// `LivingEntity.travel`'s one input line: `getFrictionInfluencedSpeed`, in f32 as the jar computes
/// it, on the vector `MoveControl` wrote. A body in either fluid strokes at the water's own `0.02`
/// and not at the ground's `getSpeed`; on the ground a friction factor above the default's `0.6`
/// divides the speed down. One expression, because the world's own sweep moves a body with the same
/// stroke the mind's does.
pub fn stroke(m: &Mob, medium: body::Fluid, on_ground: bool, f: f32) -> Vec3 {
    let speed = if medium != body::Fluid::Air || !on_ground { 0.02f32 } else if f as f64 > 0.6 { m.speed * (0.21600002f32 / (f * f * f)) } else { m.speed };
    body::input_vector(Vec3::new(m.sideways as f64, 0.0, m.forward as f64), speed, m.y_rot)
}

/// `LivingEntity.travel`: the medium's acceleration ([`stroke`]) on the input vector, then
/// [`body::travel`]. `rest` is the calendar's promise that the ground is unchanged ([`Mob::idle`]):
/// a body with nowhere to be ([`Mob::moving`]) then knows the clip's answer without a sweep — its
/// horizontal move is below the box's last bit and its vertical points at the ground it stands on.
/// The live tick always sweeps, so a stale `on_ground` over a removed block falls as the jar's does.
/// No kind carries `Attributes.BOUNCINESS`.
fn travel(world: &impl World, m: &mut Mob, rest: bool) {
    let medium = body::fluid(fluid_height(world, m.box_of(), crate::FluidKind::Water), fluid_height(world, m.box_of(), crate::FluidKind::Lava), m.row.eye);
    let f = if m.on_ground { math::modified_friction(world.block(body::below_cell(m.position)).friction, 1.0) } else { 1.0 };
    let input = stroke(m, medium, m.on_ground, f);
    m.velocity = m.velocity.plus(input);
    let known = rest && medium == body::Fluid::Air && !m.moving() && m.velocity.y <= 0.0;
    let (bounds, step, on_ground) = (m.box_of(), m.row.step, m.on_ground);
    let moved = body::travel(&mut m.position, &mut m.velocity, medium, f,
        |w| if known { Vec3::new(w.x, 0.0, w.z) } else { sweep::collide(world, bounds, CollisionContext::empty(bounds.min.y), w, || on_ground, step) },
        |p| body::speed_factor(world.block(block_pos(p)), world.block(body::below_cell(p))),
        // `restituteMovementAfterCollisions` reads the state at `getOnPosLegacy` after the move.
        |p| { let b = world.block(block_pos(Vec3::new(p.x, p.y - 0.2, p.z))); (b.bounce as f64, b.suppresses_bounce) });
    m.horizontal_collision = moved.horizontal();
    m.on_ground = moved.below();
}

/// `Entity.updateFluidHeightAndDoFluidPushing` for one fluid: the tallest column of `kind` a box
/// stands in, measured above the box's floor, over the cells the box overlaps (`floor` of each low
/// side up to `ceil` of each high side, less one). A cell whose surface is under the box's floor
/// contributes nothing; `0.0` is a box that touches none of the fluid.
fn fluid_height(world: &impl World, bounds: Aabb, kind: crate::FluidKind) -> f64 {
    let floor = |v: f64| v.floor() as i32;
    let ceil = |v: f64| v.ceil() as i32;
    let (lo, hi) = (bounds.min, bounds.max);
    let mut height = 0.0f64;
    for x in floor(lo.x)..ceil(hi.x) {
        for y in floor(lo.y)..ceil(hi.y) {
            for z in floor(lo.z)..ceil(hi.z) {
                let cell = world.block([x, y, z]).fluid;
                if cell.kind != kind {
                    continue;
                }
                let surface = y as f64 + cell.surface_height(world, [x, y, z]) as f64;
                if surface < lo.y {
                    continue;
                }
                height = height.max(surface - lo.y);
            }
        }
    }
    height
}

// ============================================================================
// The cadences: a mob's turns on the world's calendar
// ============================================================================

/// `NearestAttackableTargetGoal.init`'s random interval, before `Goal.reducedTickDelay` halves it.
pub const TARGET_INTERVAL: i32 = 10;
/// `MeleeAttackGoal.lastCanUseCheck`: twenty ticks between the looks that found a target.
pub const RECHECK: i32 = 20;
/// `LivingEntity.noJumpDelay`'s first value after `jumpFromGround`.
pub const JUMP_HOLD: i32 = 10;
/// `Mob.serverAiStep`'s rate: the AI is asked on every second tick ([`ai_turn`]).
pub const PARITY: i32 = 2;

/// The cadences a kind's AI owns, as the jar's numbers — one [`Row`] buys all five, and no kind has
/// a cadence of its own.
///
/// One of them is a **period**, two are the **bounds of a draw** and two are **holds**, and the
/// difference is the whole of what a schedule can honestly say:
///
/// - the parity is a period: the AI's turn comes round every [`PARITY`] ticks, whatever the mob is
///   doing;
/// - [`Cadences::wander`] and [`Cadences::hunt`] are bounds, not periods.
///   `RandomStrollGoal.canUse` draws `nextInt(reduced(interval))` on *every* AI turn and starts a
///   walk on a zero, so the wait is geometric with mean `interval` ticks — a wheel entry with
///   `interval` as its period would be that mean, and the law holds no expected values;
/// - [`Cadences::recheck`] and [`Cadences::jump`] are holds that refuse a gate inside a turn: the
///   hunt draws before it checks `lastCanUseCheck`, so its twenty ticks refuse a look rather than
///   defer a turn, and the jump gate is read by the body's own tick, which happens anyway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cadences {
    pub parity: i32,
    pub wander: i32,
    pub hunt: i32,
    pub recheck: i32,
    pub jump: i32,
    /// `LeapAtTargetGoal`'s draw bound, `reduced(5)`: one draw an AI turn, a leap on a zero.
    pub leap: i32,
    /// `RangedAttackGoal`'s countdown, `attackIntervalMin` = `attackIntervalMax`. Not a period: the
    /// first shot is one tick late (the clock starts at -1 and the first tick spends itself setting
    /// it), and a shot due with no sight restarts the count instead of loosing.
    pub shot: i32,
}

impl Row {
    /// The cadences this kind's goals own, read off the row's goal list: a row with no melee goal
    /// has no hunt and no re-check, a row with no wander goal draws nothing against an interval, a
    /// row with no leap draws nothing against `reduced(5)`, and a row with no ranged goal has no
    /// countdown.
    pub fn cadences(&self) -> Cadences {
        let mut out = Cadences {
            parity: PARITY, wander: 0, hunt: 0, recheck: 0, jump: JUMP_HOLD, leap: 0, shot: 0,
        };
        for slot in self.goals {
            match slot.rule {
                Rule::Stroll { interval, .. } => out.wander = clock::reduced(interval),
                Rule::Melee { .. } => {
                    out.hunt = clock::reduced(TARGET_INTERVAL);
                    out.recheck = RECHECK;
                }
                Rule::Leap { .. } => out.leap = clock::reduced(LEAP_INTERVAL),
                Rule::Ranged { interval, .. } => out.shot = interval,
                _ => {}
            }
        }
        out
    }
}

/// Which cadence makes a mob's next turn due. Two, and neither is a goal's: the goal's numbers are
/// what the turn reads, and the turn is the body's or the AI's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cadence {
    /// The body has somewhere to be — a route to steer at, or ground to find — so it owes a tick
    /// every tick: `MoveControl` steers at the waypoint, the sweep moves the box.
    Move,
    /// The body is at rest: its only turn is the AI's parity, where the goal selector asks its
    /// gates and draws against their rows.
    Ai,
}

impl Kind for Cadence {
    /// The cadence as the key's last slot. Written out, not read off a discriminant: an entry whose
    /// cadence moves must be a compile error here, not a silently re-ordered key.
    #[inline]
    fn kind(&self) -> i64 {
        match self {
            Cadence::Move => 0,
            Cadence::Ai => 1,
        }
    }
}

/// What a turn carries into the world: which mob, and which cadence made it due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MobCause {
    /// The mob's slot in the world.
    pub mob: u32,
    pub cadence: Cadence,
}

impl Kind for MobCause {
    #[inline]
    fn kind(&self) -> i64 {
        self.cadence.kind()
    }
}

/// What re-derives a mob's entry: its own two clocks, the body's rest, its kind's cadences, and the
/// one cell an edit can move — the ground under its feet.
#[derive(Clone, Copy, Debug)]
pub struct Facts {
    /// The mob's slot: the cause's own name for it, and the key's tie slot.
    pub mob: u32,
    /// `Entity.tickCount` and `Entity.getId()`: the parity's two numbers.
    pub tick_count: i32,
    pub id: i32,
    /// [`Mob::moving`]: the body has somewhere to be, so it owes a tick every tick.
    pub moving: bool,
    pub cadences: Cadences,
    /// The cell the body stands on, which is what a player's edit can change under it.
    pub feet: BlockPos,
    /// The cell the body stands in: `getBlockSpeedFactor` reads its `speed_factor` before the
    /// ground's, so an edit there changes the drag a carried tick applies.
    pub here: BlockPos,
    /// The tick the claim starts at: the world's own clock.
    pub from: u64,
    pub horizon: u64,
}

/// The rows of `tests/data/mob.tsv` that judge a cadence, as the table counts its lines
/// ([`walk::Row::line`](file:///tests/support/walk.rs), one-based with the comments included, so a
/// cite line added above them moves them). The witness that walks the table asserts the tag at each
/// line, so an inserted row — or an inserted cite — fails loudly instead of pointing a seat at a
/// stranger.
const GOAL_WANDER: u16 = 112;   // `goal cow 0 wander 3ff0000000000000 120 10 7`
const GOAL_MELEE: u16 = 113;    // `goal zombie 0 melee 3ff0000000000000 - - -`
const WANDER_BOUND: u16 = 124;  // `wander reduced_interval 60`
const HUNT_BOUND: u16 = 130;    // `wander target_interval 5`
const LEAP_BOUND: u16 = 279;    // `leap reduced_interval 3`
const SHOT_BOUND: u16 = 280;    // `ranged seen 5`

/// The row that judges one turn: a body on its way is judged by the goal row that gives it somewhere
/// to be, and an AI turn by the bound of the gate it will draw against — the hunt's, the leap's, the
/// shot's, or the wander's where the kind holds none of those three. A row the kind does not hold
/// itself is still the row of the same *rule*, which is what a seat names: a sheep's turn costs the
/// cow's wander draw, and a wolf's costs the same.
pub fn evidence(cadence: Cadence, cadences: Cadences) -> u16 {
    match (cadence, cadences.hunt > 0, cadences.leap > 0, cadences.shot > 0) {
        (Cadence::Move, false, _, _) => GOAL_WANDER,
        (Cadence::Move, true, _, _) => GOAL_MELEE,
        (Cadence::Ai, true, _, _) => HUNT_BOUND,
        (Cadence::Ai, false, true, _) => LEAP_BOUND,
        (Cadence::Ai, false, false, true) => SHOT_BOUND,
        (Cadence::Ai, false, false, false) => WANDER_BOUND,
    }
}

/// The next tick this mob owes the world a turn, and the cadence that names it.
///
/// A body with somewhere to be owes the next tick. A body at rest owes the next AI turn, which is
/// [`ai_turn`] itself — the expression the tick asks — so the schedule and the tick cannot disagree
/// about which mob runs when. Two ticks are enough to find it: the parity's period is two, so one of
/// `tick_count + 1` and `tick_count + 2` is even, and the first-tick clause can only make it earlier.
pub fn next_turn(f: &Facts) -> (u64, Cadence) {
    if f.moving {
        return (f.from + 1, Cadence::Move);
    }
    let k = if ai_turn(f.tick_count + 1, f.id) { 1 } else { 2 };
    debug_assert!(ai_turn(f.tick_count + k, f.id), "the parity lands inside one period");
    (f.from + k as u64, Cadence::Ai)
}

/// The seat a mob's turn sits in: the mob column, the mob's slot for the tie, this generator as
/// owner, and the row of the kind's table that judged the cadence.
pub fn seat(f: &Facts, cadence: Cadence) -> Seat {
    Seat {
        class: Class::Mob,
        priority: TickPriority::Normal,
        id: f.mob as i64,
        owner: Generator::Mob,
        evidence: Evidence { table: Table::Mob, row: evidence(cadence, f.cadences) },
        local: Local::ROOT,
    }
}

/// What the claim read: the two cells the body's tick reads — the ground under it for the friction,
/// and its own cell for the speed factor. A player's edit there is the only outside act that can
/// change what the body owes: a hole under it and the next tick is the body's, not the AI's; soul
/// sand under it and a carried tick's drag is a different number.
pub fn deps(f: &Facts) -> Deps {
    Deps::of(&[Dep::Cell(f.feet), Dep::Cell(f.here)])
}

/// One mob's turn as an entry: a crossing of one, re-derived under the same handle after every turn
/// (`Wheel::renew`), so a mob costs one slot for its whole life and its next turn is never a second
/// slot. A period would be wrong here for a body on its way — its turns end when its route does —
/// and for an idle body the gait's phase would have to be read per tick, which is the poll this
/// replaces.
pub fn turn(f: &Facts) -> Certificate<MobCause, Facts> {
    let (at, cadence) = next_turn(f);
    Certificate::new(
        seat(f, cadence),
        Box::new([Crossing { at, cause: MobCause { mob: f.mob, cadence } }]),
        deps(f),
        f.horizon.max(at),
        turn,
    )
}


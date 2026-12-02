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
//! The draws are **inputs**. `Draws` is what the game's `RandomSource` returned, recorded, the way
//! `body::launch` takes a shot's six draws: the interval's one draw, the wander's four, the target
//! goal's one in five. A record that runs out is a refusal, never a guess.
//!
//! What the module does not own is the **route**. `PathNavigation` searches for a path, and the
//! planner already answers that question for its own body: `Step::drawn` hands a goal's point out,
//! and `Mob::route` takes the waypoints a caller filled in for it, advancing them by
//! `PathNavigation.followThePath`'s own rule. On clear ground a route is the point itself.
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
//! and the goals its selectors hold. A row names a goal only where a `Goal` implements it —
//! `Goal::Wander` for `WaterAvoidingRandomStrollGoal(mob, speed)`, `Goal::Melee` for
//! `MeleeAttackGoal` and its one named subclass `ZombieAttackGoal`, `Goal::Leap` for
//! `LeapAtTargetGoal` and `Goal::Ranged` for `RangedAttackGoal` over a kind whose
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

use crate::basis::body::Moved;
use crate::basis::sweep;
use crate::basis::{body, clock};
use crate::certificate::{
    Certificate, Class, Crossing, Dep, Deps, Evidence, Generator, Kind, Local, Seat, Table,
};
use crate::core::Hit;
use crate::ticks::TickPriority;
use crate::world::BlockPos;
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
    /// The goals that move the body, lowest priority first: the kind's behaviour.
    pub goals: &'static [Goal],
}

/// The few recurring behaviours a mob's goals come down to, each a row of the jar's numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    /// `WaterAvoidingRandomStrollGoal` over `RandomStrollGoal`: every `interval` ticks, one draw in
    /// `clock::reduced(interval)` starts a walk to a point drawn `xz` blocks out and `y` up or down.
    /// Both kinds hold the same row.
    Wander { speed_modifier: f64, interval: i32, xz: i32, y: i32 },
    /// `MeleeAttackGoal` (a zombie's `ZombieAttackGoal`): walk at the body the target goal found and
    /// hit it on `Row::attack_interval` while it is within reach.
    Melee { speed_modifier: f64 },
    /// `LeapAtTargetGoal`: the goal writes the body's velocity itself. `start` replaces it with the
    /// direction to the target — `normalize() * 0.4 + the velocity it already had * 0.2`, and the raw
    /// difference where that direction is shorter than `1e-7` — and the vertical `yd`. Nothing
    /// steers it, so the horizontal arithmetic is `body`'s own direction, and `yd` is the kind's
    /// number from the constructor (`0.3f` for a cat, `0.4f` for a spider, a fox and a wolf).
    Leap { yd: f32 },
    /// `RangedAttackGoal` over a kind whose `performRangedAttack` is a `Projectile.shoot`: the goal
    /// keeps its own clock and, when it comes round with the target in sight, spends `body`'s shot.
    /// `interval` is `attackIntervalMin` and `attackIntervalMax` (a llama passes the same number
    /// twice), `radius` is `attackRadius`, and `power`/`inaccuracy` are the numbers the kind's
    /// `performRangedAttack` hands `Projectile.shoot` — the goal's clamped distance factor is
    /// computed and then dropped by a kind whose shot takes its power from itself, which is why the
    /// row carries them here rather than in `Row`.
    Ranged { speed_modifier: f64, interval: i32, radius: f32, power: f32, inaccuracy: f32 },
    /// `LookAtPlayerGoal`: one `nextFloat` a turn against `probability`, and — a player within
    /// `lookDistance` and in sight — a look of `40 + nextInt(40)` ticks. Alone on a plain there is
    /// nobody to look at, so the gate's own draw is the whole of what the goal spends; it still
    /// holds `LOOK`, which is why a goal below it in the list waits its turn.
    Look { probability: f32 },
    /// `RandomLookAroundGoal`: one `nextFloat` a turn against `probability`; a start draws the
    /// direction (`6.283185307179586 * nextDouble`) and the time (`20 + nextInt(20)`), and over
    /// `lookTime >= 0` it holds `MOVE` and `LOOK` — so while it looks about, the wander below it is
    /// not even asked, and draws nothing.
    LookAround { probability: f32 },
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
/// `Mth.clamp(distanceFactor, 0.1f, 1.0f)`, the power a goal hands `performRangedAttack`.
pub const RANGED_LOW: f32 = 0.1;
pub const RANGED_HIGH: f32 = 1.0;
/// `Mob.getAmbientSoundInterval`, the clock `Mob.baseTick`'s one draw a tick is compared against:
/// `ambientSoundTime` starts at minus it, so a body whose random draws small numbers still spends
/// its first eighty ticks in silence.
pub const AMBIENT_INTERVAL: i32 = 80;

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
    goals: &[
        Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 },
        // `AbstractCow.registerGoals`, after the wander: `LookAtPlayerGoal(this, Player.class, 6.0f)`
        // at 6 and `RandomLookAroundGoal(this)` at 7, both at the goal's own `0.02f`.
        Goal::Look { probability: 0.02 },
        Goal::LookAround { probability: 0.02 },
    ],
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
    goals: &[Goal::Melee { speed_modifier: 1.0 }, Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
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

/// `Bogged` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.BOGGED`'s 0.6 x 1.99 box and 1.74 eye, and `AbstractSkeleton.registerGoals`'s row: `Wander` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const BOGGED: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.99, eye: 1.74,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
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

/// `Cat` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.CAT`'s 0.6 x 0.7 box and 0.35 eye, and `Cat.registerGoals`'s first goal a `Goal` holds: the leap at 8, with `yd` `0.3f`.
/// No other goal its selectors hold has a row yet: FloatGoal(1) TamableAnimal$TamableAnimalPanicGoal(1) SitWhenOrderedToGoal(2) Cat$CatRelaxOnOwnerGoal(3) CatLieOnBedGoal(5) FollowOwnerGoal(6) CatSitOnBlockGoal(7) OcelotAttackGoal(9) BreedGoal(10) WaterAvoidingRandomStrollGoal(11) LookAtPlayerGoal(12).
/// Its stroll is `WaterAvoidingRandomStrollGoal(this, 0.8, 1.0000001E-5f)`: the third argument is the water test's probability, which `wander_target` holds at `0.001f`, so a `Wander` row here would take the wrong branch once in a hundred thousand draws. Named, not faked.
/// Its target goals, which the caller's foe slice stands in for: NonTameRandomTargetGoal(1) NonTameRandomTargetGoal(1).
pub const CAT: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 0.7, eye: 0.35,
    hit: None, attack_interval: 0,
    goals: &[Goal::Leap { yd: 0.3f32 }],
};

/// `CaveSpider` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.CAVE_SPIDER`'s 0.7 x 0.5 box and 0.45 eye, and `Spider.registerGoals`'s rows: the leap at 3 (`yd` 0.4f) and the wander at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(1) AvoidEntityGoal(2) Spider$SpiderAttackGoal(4) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) Spider$SpiderTargetGoal(2) Spider$SpiderTargetGoal(3).
pub const CAVE_SPIDER: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.7, height: 0.5, eye: 0.45,
    hit: None, attack_interval: 0,
    goals: &[Goal::Leap { yd: 0.4f32 }, Goal::Wander { speed_modifier: 0.8, interval: 120, xz: 10, y: 7 }],
};

/// `Chicken` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.CHICKEN`'s 0.4 x 0.7 box and 0.644 eye, and `Chicken.registerGoals`'s row: `Wander` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(6) RandomLookAroundGoal(7).
pub const CHICKEN: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.4, height: 0.7, eye: 0.644,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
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

/// `Creeper` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.CREEPER`'s 0.6 x 1.7 box and 1.44500008 eye, and `Creeper.registerGoals`'s rows: `Melee` at 4 and `Wander` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(1) SwellGoal(2) AvoidEntityGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: NearestAttackableTargetGoal(1) HurtByTargetGoal(2).
pub const CREEPER: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.7, eye: 1.44500008,
    hit: Some(Hit { amount: 2.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[Goal::Melee { speed_modifier: 1.0 }, Goal::Wander { speed_modifier: 0.8, interval: 120, xz: 10, y: 7 }],
};

/// `Dolphin` (MOVEMENT_SPEED 1.2000000476837158, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.DOLPHIN`'s 0.9 x 0.6 box and 0.3 eye, and `Dolphin.registerGoals`'s row: `Melee` at 6.
/// No other goal its selectors hold has a row yet: BreathAirGoal(0) TryFindWaterGoal(0) Dolphin$DolphinSwimToTreasureGoal(1) Dolphin$DolphinSwimWithPlayerGoal(2) RandomSwimmingGoal(4) RandomLookAroundGoal(4) LookAtPlayerGoal(5) DolphinJumpGoal(5) Dolphin$PlayWithItemsGoal(8) FollowPlayerRiddenEntityGoal(8) FollowPlayerRiddenEntityGoal(8) AvoidEntityGoal(9).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1).
pub const DOLPHIN: Row = Row {
    speed: 1.2000000476837158, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 0.6, eye: 0.3,
    hit: Some(Hit { amount: 3.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[Goal::Melee { speed_modifier: 1.2000000476837158 }],
};

/// `AbstractChestedHorse` (MOVEMENT_SPEED 0.17499999701976776, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.5), `EntityTypes.DONKEY`'s 1.3964844 x 1.5 box and 1.425 eye, and `AbstractHorse.registerGoals`'s row: `Wander` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const DONKEY: Row = Row {
    speed: 0.17499999701976776, follow: 16.0, step: 1.0, jump: 0.5,
    width: 1.3964844, height: 1.5, eye: 1.425,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 }],
};

/// `Drowned` (MOVEMENT_SPEED 0.23000000417232513, FOLLOW_RANGE 35.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.DROWNED`'s 0.6 x 1.95 box and 1.74 eye, and `Zombie.addBehaviourGoals`'s rows: `Melee` at 3 and `Wander` at 7.
/// No other goal its selectors hold has a row yet: SpearUseGoal(2) Zombie$ZombieAttackTurtleEggGoal(4) MoveThroughVillageGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(5).
pub const DROWNED: Row = Row {
    speed: 0.23000000417232513, follow: 35.0, step: 1.0, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.74,
    hit: Some(Hit { amount: 3.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[Goal::Melee { speed_modifier: 1.0 }, Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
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
    goals: &[Goal::Melee { speed_modifier: 1.0 }],
};

/// `Endermite` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.ENDERMITE`'s 0.4 x 0.3 box and 0.13 eye, and `Endermite.registerGoals`'s rows: `Melee` at 2 and `Wander` at 3.
/// No other goal its selectors hold has a row yet: FloatGoal(1) ClimbOnTopOfPowderSnowGoal(1) LookAtPlayerGoal(7) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2).
pub const ENDERMITE: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.4, height: 0.3, eye: 0.13,
    hit: Some(Hit { amount: 2.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[Goal::Melee { speed_modifier: 1.0 }, Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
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

/// `Fox` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 32.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.FOX`'s 0.6 x 0.7 box and 0.4 eye, and `Fox.registerGoals`'s rows a `Goal` holds: the leap at 10 (`yd` 0.4f) and the wander at 11.
/// No other goal its selectors hold has a row yet: Fox$FoxFloatGoal(0) ClimbOnTopOfPowderSnowGoal(0) Fox$FaceplantGoal(1) Fox$FoxPanicGoal(2) Fox$FoxBreedGoal(3) AvoidEntityGoal(4) AvoidEntityGoal(4) AvoidEntityGoal(4) Fox$StalkPreyGoal(5) Fox$FoxPounceGoal(6) Fox$SeekShelterGoal(6) Fox$FoxMeleeAttackGoal(7) Fox$SleepGoal(7) Fox$FoxFollowParentGoal(8) Fox$FoxStrollThroughVillageGoal(9) Fox$FoxEatBerriesGoal(10) Fox$FoxSearchForItemsGoal(11) Fox$FoxLookAtPlayerGoal(12) Fox$PerchAndSearchGoal(13).
/// Its target goals, which the caller's foe slice stands in for: Fox$DefendTrustedTargetGoal(3).
pub const FOX: Row = Row {
    speed: 0.30000001192092896, follow: 32.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 0.7, eye: 0.4,
    hit: None, attack_interval: 0,
    goals: &[Goal::Leap { yd: 0.4f32 }, Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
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

/// `AbstractHorse` (MOVEMENT_SPEED 0.22499999403953552, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.7), `EntityTypes.HORSE`'s 1.3964844 x 1.6 box and 1.52 eye, and `AbstractHorse.registerGoals`'s row: `Wander` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const HORSE: Row = Row {
    speed: 0.22499999403953552, follow: 16.0, step: 1.0, jump: 0.7,
    width: 1.3964844, height: 1.6, eye: 1.52,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 }],
};

/// `Zombie` (MOVEMENT_SPEED 0.23000000417232513, FOLLOW_RANGE 35.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.HUSK`'s 0.6 x 1.95 box and 1.74 eye, and `Zombie.addBehaviourGoals`'s rows: `Melee` at 3 and `Wander` at 7.
/// No other goal its selectors hold has a row yet: SpearUseGoal(2) Zombie$ZombieAttackTurtleEggGoal(4) MoveThroughVillageGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(5).
pub const HUSK: Row = Row {
    speed: 0.23000000417232513, follow: 35.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.74,
    hit: Some(Hit { amount: 3.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[Goal::Melee { speed_modifier: 1.0 }, Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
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

/// `Llama` (MOVEMENT_SPEED 0.17499999701976776, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.5), `EntityTypes.LLAMA`'s 0.9 x 1.87 box and 1.7765 eye, and `Llama.registerGoals`'s rows a `Goal` holds: the shot at 3 — `RangedAttackGoal(this, 1.25, 40, 20.0f)`, whose `performRangedAttack` is `spit` — and the wander at 7 (0.7).
/// `spit` is `Projectile.spawnProjectileUsingShoot(..., dx, dy + horiz, dz, 1.5f, 10.0f)`: a direction, not a pitch and yaw, so the row's shot is `body::spread` + `body::shoot` + `body::facing` — the three functions `body::launch` is made of — with the power and inaccuracy `shot llama 0` carries. `RangedAttackGoal`'s clamped distance factor is passed to `performRangedAttack` and dropped there, which is the jar's own code.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) LlamaFollowCaravanGoal(2) PanicGoal(3) BreedGoal(4) TemptGoal(5) FollowParentGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(9).
/// Its target goals, which the caller's foe slice stands in for: Llama$LlamaHurtByTargetGoal(1) Llama$LlamaAttackWolfGoal(2).
pub const LLAMA: Row = Row {
    speed: 0.17499999701976776, follow: 16.0, step: 1.0, jump: 0.5,
    width: 0.9, height: 1.87, eye: 1.7765,
    hit: None, attack_interval: 0,
    goals: &[
        Goal::Ranged { speed_modifier: 1.25, interval: 40, radius: 20.0, power: 1.5, inaccuracy: 10.0 },
        Goal::Wander { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 },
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

/// `Cow` (MOVEMENT_SPEED 0.20000000298023224, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.MOOSHROOM`'s 0.9 x 1.4 box and 1.3 eye, and `AbstractCow.registerGoals`'s row: `Wander` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(6) RandomLookAroundGoal(7).
pub const MOOSHROOM: Row = Row {
    speed: 0.20000000298023224, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 1.4, eye: 1.3,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
};

/// `AbstractChestedHorse` (MOVEMENT_SPEED 0.17499999701976776, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.5), `EntityTypes.MULE`'s 1.3964844 x 1.6 box and 1.52 eye, and `AbstractHorse.registerGoals`'s row: `Wander` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const MULE: Row = Row {
    speed: 0.17499999701976776, follow: 16.0, step: 1.0, jump: 0.5,
    width: 1.3964844, height: 1.6, eye: 1.52,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 }],
};

/// `Nautilus` (MOVEMENT_SPEED 1.0, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.NAUTILUS`'s 0.875 x 0.95 box and 0.2751 eye.
/// Its own selectors hold no goal at all.
pub const NAUTILUS: Row = Row {
    speed: 1.0, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.875, height: 0.95, eye: 0.2751,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Ocelot` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.OCELOT`'s 0.6 x 0.7 box and 0.595000007 eye, and `Ocelot.registerGoals`'s first goal a `Goal` holds: the leap at 7, with `yd` `0.3f`.
/// No other goal its selectors hold has a row yet: FloatGoal(1) OcelotAttackGoal(8) BreedGoal(9) WaterAvoidingRandomStrollGoal(10) LookAtPlayerGoal(11).
/// Its stroll is `WaterAvoidingRandomStrollGoal(this, 0.8, 1.0000001E-5f)`, and the water test's probability is the one number `wander_target` holds at `0.001f`: a `Wander` row here would take the wrong branch once in a hundred thousand draws. Named, not faked.
/// Its target goals, which the caller's foe slice stands in for: NearestAttackableTargetGoal(1) NearestAttackableTargetGoal(1).
pub const OCELOT: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 0.7, eye: 0.595000007,
    hit: None, attack_interval: 0,
    goals: &[Goal::Leap { yd: 0.3f32 }],
};

/// `Panda` (MOVEMENT_SPEED 0.15000000596046448, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 6.0), `EntityTypes.PANDA`'s 1.3 x 1.25 box and 1.06250003 eye, and `Panda.registerGoals`'s row: `Wander` at 14.
/// No other goal its selectors hold has a row yet: FloatGoal(0) Panda$PandaPanicGoal(2) Panda$PandaBreedGoal(2) Panda$PandaAttackGoal(3) TemptGoal(4) Panda$PandaAvoidGoal(6) Panda$PandaAvoidGoal(6) Panda$PandaSitGoal(7) Panda$PandaLieOnBackGoal(8) Panda$PandaSneezeGoal(8) RandomLookAroundGoal(10) Panda$PandaRollGoal(12) FollowParentGoal(13).
/// Its target goals, which the caller's foe slice stands in for: Panda$PandaHurtByTargetGoal(1).
pub const PANDA: Row = Row {
    speed: 0.15000000596046448, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 1.3, height: 1.25, eye: 1.06250003,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
};

/// `Parched` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.PARCHED`'s 0.6 x 1.99 box and 1.74 eye, and `AbstractSkeleton.registerGoals`'s row: `Wander` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const PARCHED: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.99, eye: 1.74,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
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

/// `Pig` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.PIG`'s 0.9 x 0.9 box and 0.765000001 eye, and `Pig.registerGoals`'s row: `Wander` at 6, then the two look goals — `LookAtPlayerGoal` at 7 and `RandomLookAroundGoal` at 8, both `0.02f`.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) BreedGoal(3) TemptGoal(4) TemptGoal(4) FollowParentGoal(5).
pub const PIG: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 0.9, eye: 0.765000001,
    hit: None, attack_interval: 0,
    goals: &[
        Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 },
        Goal::Look { probability: 0.02 },
        Goal::LookAround { probability: 0.02 },
    ],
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

/// `Rabbit` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.RABBIT`'s 0.49 x 0.6 box and 0.59 eye, and `Rabbit.registerGoals`'s row: `Wander` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(1) ClimbOnTopOfPowderSnowGoal(1) Rabbit$RabbitPanicGoal(1) BreedGoal(2) TemptGoal(3) Rabbit$RabbitAvoidEntityGoal(4) Rabbit$RabbitAvoidEntityGoal(4) Rabbit$RabbitAvoidEntityGoal(4) Rabbit$RaidGardenGoal(5) LookAtPlayerGoal(11).
pub const RABBIT: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.49, height: 0.6, eye: 0.59,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 0.6, interval: 120, xz: 10, y: 7 }],
};

/// `Ravager` (MOVEMENT_SPEED 0.3, FOLLOW_RANGE 32.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 12.0), `EntityTypes.RAVAGER`'s 1.95 x 2.2 box and 1.87000009 eye, and `Ravager.registerGoals`'s rows: `Melee` at 4 and `Wander` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(0) LookAtPlayerGoal(6) LookAtPlayerGoal(10).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(4) NearestAttackableTargetGoal(4).
pub const RAVAGER: Row = Row {
    speed: 0.3, follow: 32.0, step: 1.0, jump: 0.41999998688697815,
    width: 1.95, height: 2.2, eye: 1.87000009,
    hit: Some(Hit { amount: 12.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[Goal::Melee { speed_modifier: 1.0 }, Goal::Wander { speed_modifier: 0.4, interval: 120, xz: 10, y: 7 }],
};

/// `AbstractFish` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.SALMON`'s 0.7 x 0.4 box and 0.26 eye.
/// No other goal its selectors hold has a row yet: FollowFlockLeaderGoal(5).
pub const SALMON: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.7, height: 0.4, eye: 0.26,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Sheep` (MOVEMENT_SPEED 0.23000000417232513, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.SHEEP`'s 0.9 x 1.3 box and 1.235 eye, and `Sheep.registerGoals`'s row: `Wander` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8).
pub const SHEEP: Row = Row {
    speed: 0.23000000417232513, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 1.3, eye: 1.235,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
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
    goals: &[Goal::Melee { speed_modifier: 1.0 }],
};

/// `AbstractSkeleton` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.SKELETON`'s 0.6 x 1.99 box and 1.74 eye, and `AbstractSkeleton.registerGoals`'s row: `Wander` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const SKELETON: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.99, eye: 1.74,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
};

/// `SkeletonHorse` (MOVEMENT_SPEED 0.20000000298023224, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.7), `EntityTypes.SKELETON_HORSE`'s 1.3964844 x 1.6 box and 1.52 eye, and `AbstractHorse.registerGoals`'s row: `Wander` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const SKELETON_HORSE: Row = Row {
    speed: 0.20000000298023224, follow: 16.0, step: 1.0, jump: 0.7,
    width: 1.3964844, height: 1.6, eye: 1.52,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 }],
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
    goals: &[Goal::Leap { yd: 0.4f32 }, Goal::Wander { speed_modifier: 0.8, interval: 120, xz: 10, y: 7 }],
};

/// `Squid` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.SQUID`'s 0.8 x 0.8 box and 0.4 eye.
/// No other goal its selectors hold has a row yet: Squid$SquidRandomMovementGoal(0) Squid$SquidFleeGoal(1).
pub const SQUID: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.8, height: 0.8, eye: 0.4,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `AbstractSkeleton` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.STRAY`'s 0.6 x 1.99 box and 1.74 eye, and `AbstractSkeleton.registerGoals`'s row: `Wander` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const STRAY: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.99, eye: 1.74,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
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
    goals: &[Goal::Melee { speed_modifier: 1.0 }],
};

/// `Mob` (MOVEMENT_SPEED 0.7, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815), `EntityTypes.WANDERING_TRADER`'s 0.6 x 1.95 box and 1.62 eye, and `WanderingTrader.registerGoals`'s row: `Wander` at 8.
/// No other goal its selectors hold has a row yet: FloatGoal(0) UseItemGoal(0) UseItemGoal(0) TradeWithPlayerGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) PanicGoal(1) LookAtTradingPlayerGoal(1) WanderingTrader$WanderToPositionGoal(2) MoveTowardsRestrictionGoal(4) InteractGoal(9) LookAtPlayerGoal(10).
pub const WANDERING_TRADER: Row = Row {
    speed: 0.7, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.62,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 0.35, interval: 120, xz: 10, y: 7 }],
};

/// `Warden` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 24.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 30.0), `EntityTypes.WARDEN`'s 0.9 x 2.9 box and 2.46500015 eye.
/// Its own selectors hold no goal at all.
pub const WARDEN: Row = Row {
    speed: 0.30000001192092896, follow: 24.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.9, height: 2.9, eye: 2.46500015,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Witch` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.WITCH`'s 0.6 x 1.95 box and 1.62 eye, and `Witch.registerGoals`'s row: `Wander` at 2.
/// No other goal its selectors hold has a row yet: FloatGoal(1) RangedAttackGoal(2) LookAtPlayerGoal(3) RandomLookAroundGoal(3).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1).
pub const WITCH: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.62,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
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

/// `AbstractSkeleton` (MOVEMENT_SPEED 0.25, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 2.0), `EntityTypes.WITHER_SKELETON`'s 0.7 x 2.4 box and 2.1 eye, and `AbstractSkeleton.registerGoals`'s row: `Wander` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const WITHER_SKELETON: Row = Row {
    speed: 0.25, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.7, height: 2.4, eye: 2.1,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
};

/// `Wolf` (MOVEMENT_SPEED 0.30000001192092896, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 4.0), `EntityTypes.WOLF`'s 0.6 x 0.85 box and 0.68 eye, and `Wolf.registerGoals`'s rows: the leap at 4 (`yd` 0.4f), `Melee` at 5 and `Wander` at 8.
/// No other goal its selectors hold has a row yet: FloatGoal(1) TamableAnimal$TamableAnimalPanicGoal(1) SitWhenOrderedToGoal(2) Wolf$WolfAvoidEntityGoal(3) FollowOwnerGoal(6) BreedGoal(7) BegGoal(9) LookAtPlayerGoal(10) RandomLookAroundGoal(10).
/// Its target goals, which the caller's foe slice stands in for: OwnerHurtByTargetGoal(1) OwnerHurtTargetGoal(2) HurtByTargetGoal(3) NearestAttackableTargetGoal(4) NonTameRandomTargetGoal(5) NonTameRandomTargetGoal(6) NearestAttackableTargetGoal(7) ResetUniversalAngerTargetGoal(8).
pub const WOLF: Row = Row {
    speed: 0.30000001192092896, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 0.85, eye: 0.68,
    hit: Some(Hit { amount: 4.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[
        Goal::Leap { yd: 0.4f32 },
        Goal::Melee { speed_modifier: 1.0 },
        Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 },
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

/// `ZombieHorse` (MOVEMENT_SPEED 0.22499999403953552, FOLLOW_RANGE 16.0, STEP_HEIGHT 1.0, JUMP_STRENGTH 0.7), `EntityTypes.ZOMBIE_HORSE`'s 1.3964844 x 1.6 box and 1.52 eye, and `AbstractHorse.registerGoals`'s row: `Wander` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const ZOMBIE_HORSE: Row = Row {
    speed: 0.22499999403953552, follow: 16.0, step: 1.0, jump: 0.7,
    width: 1.3964844, height: 1.6, eye: 1.52,
    hit: None, attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 }],
};

/// `ZombieNautilus` (MOVEMENT_SPEED 1.100000023841858, FOLLOW_RANGE 16.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.ZOMBIE_NAUTILUS`'s 0.875 x 0.95 box and 0.2751 eye.
/// Its own selectors hold no goal at all.
pub const ZOMBIE_NAUTILUS: Row = Row {
    speed: 1.100000023841858, follow: 16.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.875, height: 0.95, eye: 0.2751,
    hit: None, attack_interval: 0,
    goals: &[],
};

/// `Zombie` (MOVEMENT_SPEED 0.23000000417232513, FOLLOW_RANGE 35.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 3.0), `EntityTypes.ZOMBIE_VILLAGER`'s 0.6 x 1.95 box and 1.74 eye, and `Zombie.addBehaviourGoals`'s rows: `Melee` at 3 and `Wander` at 7.
/// No other goal its selectors hold has a row yet: SpearUseGoal(2) Zombie$ZombieAttackTurtleEggGoal(4) MoveThroughVillageGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(5).
pub const ZOMBIE_VILLAGER: Row = Row {
    speed: 0.23000000417232513, follow: 35.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.74,
    hit: Some(Hit { amount: 3.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[Goal::Melee { speed_modifier: 1.0 }, Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
};

/// `ZombifiedPiglin` (MOVEMENT_SPEED 0.23000000417232513, FOLLOW_RANGE 35.0, STEP_HEIGHT 0.6, JUMP_STRENGTH 0.41999998688697815, ATTACK_DAMAGE 5.0), `EntityTypes.ZOMBIFIED_PIGLIN`'s 0.6 x 1.95 box and 1.79 eye, and `Zombie.addBehaviourGoals`'s rows: `Melee` at 3 and `Wander` at 7.
/// No other goal its selectors hold has a row yet: SpearUseGoal(2) Zombie$ZombieAttackTurtleEggGoal(4) MoveThroughVillageGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(5).
pub const ZOMBIFIED_PIGLIN: Row = Row {
    speed: 0.23000000417232513, follow: 35.0, step: 0.6, jump: 0.41999998688697815,
    width: 0.6, height: 1.95, eye: 1.79,
    hit: Some(Hit { amount: 5.0, ..MOB_ATTACK }), attack_interval: 20,
    goals: &[Goal::Melee { speed_modifier: 1.0 }, Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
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
    /// The running goal, as an index into `Row::goals`.
    pub running: Option<usize>,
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
    /// `Mob.ambientSoundTime`: starts at `-getAmbientSoundInterval()` (`80`), rises by one a tick and
    /// is set back there when a draw comes under it.
    pub ambient_sound_time: i32,
    /// The clock of a look goal — `LookAtPlayerGoal.lookTime`, `RandomLookAroundGoal.lookTime` — which
    /// runs while it is `>= 0`. One field for the two because a goal selector runs one of them.
    pub look_time: i32,
    /// `Entity.isRemoved`.
    pub removed: bool,
    /// `Entity.fallDistance`: the blocks the body has fallen since the ground last ended it. A drop of
    /// more than three blocks lands as damage, and the hurt sound's pitch draws — see [`travel`].
    pub fall_distance: f64,
    /// `Entity.random`: the body's own source, which `Mob.baseTick` and the goal selector both draw
    /// from. The one random a mob has; a witness may hand the AI a record instead ([`Draws`]).
    pub random: crate::math::JavaRandom,
}

impl Mob {
    pub fn new(row: &'static Row, position: Vec3, id: i32) -> Self {
        Self {
            row, position, velocity: Vec3::default(), y_rot: 0.0, on_ground: false, horizontal_collision: false,
            speed: 0.0, forward: 0.0, sideways: 0.0, jumping: false, no_jump_delay: 0, tick_count: 0, game_time: 0, id,
            no_action_time: 0, route: Vec::new(), running: None, wanted: None, target: None,
            ticks_until_next_attack: 0, last_can_use_check: 0, attack_time: -1, see_time: 0, speed_modifier: 0.0,
            ambient_sound_time: -AMBIENT_INTERVAL, look_time: -1, removed: false, fall_distance: 0.0,
            random: crate::math::JavaRandom::new(0),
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

    /// The ticks between two of a mob's turns, for a body at rest on the ground: the counts, and the
    /// body's own recurrence with its sweep's answer already known.
    ///
    /// This is [`travel`] specialised, not a second tick, and the claim that lets it skip the sweep
    /// is the entry's own: [`moving`] says the wanted horizontal move is below the box's last bit,
    /// so the clip returns it unchanged and the position is not touched; and the two cells the tick
    /// reads — the ground's friction and its speed factor — are the entry's dependencies
    /// ([`deps`]), so nothing can change them between two turns. What is left is
    /// `getBlockSpeedFactor`'s multiply and `after_move`'s drag, in the jar's order, and the vertical
    /// term `restitute` zeroes and gravity then re-makes.
    ///
    /// The witness that pins it is the grid: for stone, ice and soul sand, over a range of residual
    /// velocities and tick counts, this is bit-identical to the ticks themselves. What a turned-over
    /// mob does **not** cost the world between its turns is the AI: no goal selector, no sight ray,
    /// no draw.
    pub fn idle(&mut self, world: &impl World, ticks: i32) {
        debug_assert!(self.route.is_empty() && self.on_ground && !self.jumping, "idle is for a body at rest");
        let below = body::below_cell(self.position);
        let f = math::modified_friction(world.block(below).friction, 1.0);
        let sf = body::speed_factor(world.block(block_pos(self.position)), world.block(below));
        self.jumping = false;                                        // MoveControl with no waypoint
        self.forward = 0.0;
        self.no_jump_delay = 0;                                      // the jump gate, no request
        self.horizontal_collision = false;                           // the sweep's answer, unchanged
        self.on_ground = true;
        for _ in 0..ticks {
            self.tick_count += 1;                                    // ServerLevel.tickNonPassenger
            self.game_time += 1;                                     // Level.tick
            self.no_action_time += 1;                                // Mob.serverAiStep
            // `handleRelativeFrictionAndCalculateMovement` with the move's answer known: the input
            // is the zero vector `getInputVector` returns for no input, the clip changes nothing
            // (`restituteMovementAfterCollisions` zeroes the vertical term it clipped, and neither
            // horizontal axis is a hit), the block's speed factor, then the drag.
            self.velocity = self.velocity.plus(Vec3::default());
            self.velocity.y = 0.0;
            if sf != 1.0 {
                self.velocity = self.velocity.multiply(Vec3::new(sf as f64, 1.0, sf as f64));
            }
            self.velocity = body::LIVING.after_move(self.velocity, f, |v| v.y -= 0.08);
        }
    }

    /// `Mob.baseTick`'s ambience: the one draw **every** tick owes, on the AI's turns and on the ticks
    /// between them alike. `random.nextInt(1000) < ambientSoundTime++`; a sound that comes under the
    /// rising clock puts it back to `-getAmbientSoundInterval()` and spends no further draw
    /// (`playAmbientSound` is a sound, not a roll).
    ///
    /// It is `baseTick`, not `serverAiStep`: a witness whose record is the AI's draws leaves it out,
    /// and a body ticking from its own random ([`Mob::tick_live`]) spends it first, as the jar does.
    pub fn base_tick(&mut self, draws: &mut impl Source) {
        let roll = draws.next_int(1000);
        let due = roll < self.ambient_sound_time;
        self.ambient_sound_time += 1;
        if due { self.ambient_sound_time = -AMBIENT_INTERVAL; }
    }

    /// One tick with the body's **own** random: `Entity.random`, which `Mob.baseTick` and the goal
    /// selector both draw from in the jar. [`Mob::tick`] takes a witness's record instead; the two are
    /// the same tick, and the copy in and out is how one source is lent to both.
    pub fn tick_live(&mut self, world: &impl World, foes: &[Body]) -> Step {
        let mut random = self.random;
        let step = {
            let mut live = Live::new(&mut random);
            self.base_tick(&mut live);
            self.tick(world, foes, &mut live)
        };
        self.random = random;
        step
    }

    /// [`Mob::idle`] with the body's own random: the carried ticks owe their one draw each, in the
    /// order the ticks come, before the tick that follows them.
    pub fn idle_live(&mut self, world: &impl World, ticks: i32) {
        let mut random = self.random;
        {
            let mut live = Live::new(&mut random);
            for _ in 0..ticks { self.base_tick(&mut live); }
        }
        self.random = random;
        self.idle(world, ticks);
    }

    /// One tick, in `Mob.serverAiStep`'s order.
    pub fn tick(&mut self, world: &impl World, foes: &[Body], draws: &mut impl Source) -> Step {
        self.tick_count += 1;                                        // ServerLevel.tickNonPassenger
        self.game_time += 1;                                         // Level.tick
        self.no_action_time += 1;                                    // Mob.serverAiStep
        let ai = ai_turn(self.tick_count, self.id);
        let mut out = Step::default();
        if ai {
            // GoalSelector.tick: stop a running goal that cannot continue, then walk the row in
            // order. A goal whose flags another goal holds is not even asked; one that starts locks
            // its flags and the walk goes on — the jar does not break at the first start, which is
            // why a stroll (MOVE) that starts still leaves `LookAtPlayerGoal` (LOOK) its one draw a
            // turn, and a look that starts still leaves nothing below it.
            if let Some(i) = self.running.filter(|i| !continues(self, *i, foes)) { stop(self, i); }
            let mut held = self.running.map_or(0, |i| flags(self.row.goals[i]));
            for (i, goal) in self.row.goals.iter().enumerate() {
                if self.running == Some(i) || flags(*goal) & held != 0 { continue; }
                if !can_use(world, self, *goal, foes, draws, &mut out) { continue; }
                if self.running.is_none() {
                    start(self, i, *goal, foes, draws);
                    held |= flags(*goal);
                }
                // A goal whose own flags are still free would start *beside* the running one in the
                // jar — `LookAtPlayerGoal` is the only goal in these rows whose LOOK outlives a
                // stroll's MOVE, and it needs a player within six blocks, which a scenario's op
                // cannot place — so the one slot keeps the first and this goal spends only its draw.
            }
            // `GoalSelector.tickRunningGoals(true)`: a running `LookAtPlayerGoal` spends a tick of its
            // look (`RandomLookAroundGoal` asks for an update every tick, and is spent below).
            if matches!(self.running.and_then(|i| self.row.goals.get(i)), Some(Goal::Look { .. })) {
                self.look_time -= 1;
            }
        }
        out.goal = self.running;
        // GoalSelector.tickRunningGoals: off the AI's tick only a goal that requires an update every
        // tick runs — `MeleeAttackGoal`, `RangedAttackGoal` and `RandomLookAroundGoal` say true, while
        // `RandomStrollGoal`, `LookAtPlayerGoal` and `LeapAtTargetGoal` say nothing.
        match self.running.and_then(|i| self.row.goals.get(i)).copied() {
            Some(Goal::Melee { .. }) => melee(world, self, foes, &mut out),
            Some(Goal::Ranged { speed_modifier, interval, radius, power, inaccuracy }) => {
                ranged(world, self, foes, draws, &mut out, speed_modifier, interval, radius, power, inaccuracy);
            }
            // `RandomLookAroundGoal.tick`: the clock falls by one — and it is the only thing the goal
            // moves that the trace carries, because the look itself is `LookControl`'s.
            Some(Goal::LookAround { .. }) => self.look_time -= 1,
            _ => {}
        }
        // PathNavigation.tick: drop the waypoints the body stands on, then steer at the next.
        advance(self);
        let steer = match self.route.first().copied() {
            Some([x, y, z]) => Steer::To { at: Vec3::new(x, y, z), speed_modifier: self.speed_modifier },
            None => Steer::Wait,
        };
        move_control(world, self, steer);                            // MoveControl.tick, JumpControl.tick
        out.jumped = jump_gate(world, self);                         // LivingEntity.aiStep: the jump
        travel(world, self, draws);                                  // LivingEntity.aiStep: travelInAir
        out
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
// The draws.

/// One recorded draw: what the game's `RandomSource` gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Draw { Int(i32), Float(f32), Double(f64) }

/// The draws, in the order the AI takes them, taken once each. The record is the input: a run that
/// needs a draw the record does not have is a refusal, never a guess.
#[derive(Clone, Copy, Debug, Default)]
pub struct Draws<'a> { values: &'a [Draw], at: usize }

impl<'a> Draws<'a> {
    pub const fn new(values: &'a [Draw]) -> Self { Self { values, at: 0 } }
    pub const fn taken(&self) -> usize { self.at }

    #[inline]
    fn next(&mut self, want: &str) -> Draw {
        let Some(&draw) = self.values.get(self.at) else {
            panic!("mob: the AI asked for draw {} ({want}) and the record ends at {}", self.at, self.values.len())
        };
        self.at += 1;
        draw
    }

    /// `RandomSource.nextInt(bound)`: a recorded value in `0..bound`.
    pub fn next_int(&mut self, bound: i32) -> i32 {
        match self.next("nextInt") {
            Draw::Int(v) if v >= 0 && v < bound => v,
            other => panic!("mob: nextInt({bound}) recorded {other:?}, which is not a draw in range"),
        }
    }

    /// `RandomSource.nextFloat`.
    pub fn next_float(&mut self) -> f32 {
        match self.next("nextFloat") {
            Draw::Float(v) if (0.0..1.0).contains(&v) => v,
            other => panic!("mob: nextFloat recorded {other:?}, which is not a draw in [0, 1)"),
        }
    }

    /// `RandomSource.nextDouble`, which `RandomSource.triangle` takes twice an axis and
    /// [`body::spread`] takes six of: a shot's own draw, kept apart from `nextFloat`'s so a record
    /// cannot be read by the wrong generator.
    pub fn next_double(&mut self) -> f64 {
        match self.next("nextDouble") {
            Draw::Double(v) if (0.0..1.0).contains(&v) => v,
            other => panic!("mob: nextDouble recorded {other:?}, which is not a draw in [0, 1)"),
        }
    }
}

/// Where a tick's draws come from: the body's own random ([`Live`]) or a witness's record
/// ([`Draws`]). One trait, because the jar has one source and the law must not know which it has
/// while it runs a goal — the order of the draws is the same either way.
pub trait Source {
    fn next_int(&mut self, bound: i32) -> i32;
    fn next_float(&mut self) -> f32;
    fn next_double(&mut self) -> f64;
}

impl Source for Draws<'_> {
    fn next_int(&mut self, bound: i32) -> i32 { Draws::next_int(self, bound) }
    fn next_float(&mut self) -> f32 { Draws::next_float(self) }
    fn next_double(&mut self) -> f64 { Draws::next_double(self) }
}

/// `Entity.random` drawn live: the world's mobs tick from their own source, so a cow's draws are the
/// cow's, in the jar's order, and no record has to be written.
pub struct Live<'a> { random: &'a mut crate::math::JavaRandom }

impl<'a> Live<'a> {
    pub fn new(random: &'a mut crate::math::JavaRandom) -> Self { Self { random } }
}

impl Source for Live<'_> {
    fn next_int(&mut self, bound: i32) -> i32 { self.random.next_int(bound) }
    fn next_float(&mut self) -> f32 { self.random.next_float() }
    fn next_double(&mut self) -> f64 { self.random.next_double() }
}

// ---------------------------------------------------------------------------------------------
// The goals: `RandomStrollGoal` and `MeleeAttackGoal`, as the jar runs them.

/// `WaterAvoidingRandomStrollGoal.getPosition` through `LandRandomPos.getPos(mob, xz, y)`: one
/// `nextFloat` (the `>= 0.001f` that skips the water detour), then `RandomPos.generateRandomPos`'s
/// **ten** attempts — every one of them drawn, whatever the cells hold, because the score picks the
/// winner and never cuts the loop short.
///
/// One attempt is `LandRandomPos.generateRandomPosTowardDirection`'s supplier: a
/// `generateRandomDirection` draw (three `nextInt`s, `2*xz+1` and `2*y+1` wide) walked out from the
/// body, refused when it has no ground under it (`PathNavigation.isStableDestination`) — a cow has
/// no home, so `isRestricted` is never the refusal — and then, on the `LandRandomPos` path only,
/// lifted out of solid ground (`moveUpOutOfSolid`) and refused where it is water
/// (`GoalUtils.isWater`). `RandomStrollGoal.getPosition`'s `DefaultRandomPos` fallback takes the
/// same direction draws and the same ground test, and skips the lift and the water test.
///
/// The score is `PathfinderMob.getWalkTargetValue`, which neither kind overrides, so it is `0.0`
/// everywhere: `-Infinity` is the running best, the comparison is `>`, and the **first** accepted
/// attempt is the one that holds.
///
/// Not here yet: `isOutsideLimits`' upper bound (`World` carries `min_y` and no `max_y`), and
/// `getPosition`'s first branch — a body in water draws no float and seeks `xz = 15`.
pub fn wander_target(world: &impl World, at: Vec3, xz: i32, y: i32, draws: &mut impl Source) -> Option<Vec3> {
    let land = draws.next_float() >= 0.001f32;
    let mut best = None;
    let mut best_score = f64::NEG_INFINITY;
    for _ in 0..10 {
        let (dx, dy, dz) = (draws.next_int(2 * xz + 1) - xz, draws.next_int(2 * y + 1) - y, draws.next_int(2 * xz + 1) - xz);
        let mut cell = [math::floor(at.x) + dx, math::floor(at.y) + dy, math::floor(at.z) + dz];
        if !stable_destination(world, cell) { continue; }
        if land {
            // RandomPos.moveUpOutOfSolid: the first cell above the column that is not solid.
            while solid(world, cell) { cell[1] += 1; }
            // GoalUtils.isWater: a liquid cell is not ground to walk to.
            let block = world.block(cell);
            if block.fluid.kind == crate::FluidKind::Water || block.water_block { continue; }
        }
        let score = 0.0;                                          // PathfinderMob.getWalkTargetValue
        if score > best_score {
            best_score = score;
            best = Some(Vec3::new(cell[0] as f64 + 0.5, cell[1] as f64, cell[2] as f64 + 0.5));  // Vec3.atBottomCenterOf
        }
    }
    best
}

/// A cell a body cannot be inside: `BlockState.isSolid`'s `legacySolid`, read as the collision shape
/// the law carries (a cell with no collision shape is never solid).
fn solid(world: &impl World, cell: BlockPos) -> bool {
    !world.block(cell).air && !world.collision_shape(cell, CollisionContext::empty(cell[1] as f64)).is_empty()
}

/// `PathNavigation.isStableDestination(pos)`: `level.getBlockState(pos.below()).isSolidRender()`,
/// which the jar caches as `canOcclude && isShapeFullBlock(getOcclusionShape(state))`. The law's
/// `Block` carries the collision shape and no occlusion flag, so a full collision cube under the
/// cell is the test here; ice and slime — `noOcclusion`, full collision — read as ground where the
/// jar refuses them, which is the parting `cow_on_ice` keeps.
fn stable_destination(world: &impl World, cell: BlockPos) -> bool {
    // The block's own shape, not a context's: `isSolidRender` asks the state, and the only thing the
    // law's `Block` says about that is the cube it fills.
    let block = world.block([cell[0], cell[1] - 1, cell[2]]);
    !block.air && block.shape.is_block()
}


/// `Goal.Flag.MOVE`, `LOOK`, `JUMP`: what a goal holds while it runs. The selector skips a goal
/// whose flags another running goal holds (`lockedFlags`), which is the whole of what the flags
/// decide in these rows.
const MOVE: u8 = 1;
const LOOK: u8 = 2;
const JUMP: u8 = 4;

/// `Goal.setFlags` per kind, as the jar registers them: `RandomStrollGoal` and `PanicGoal` MOVE,
/// `FollowParentGoal` MOVE, `LookAtPlayerGoal` LOOK, `RandomLookAroundGoal`, `BreedGoal`,
/// `TemptGoal`, `MeleeAttackGoal` and `RangedAttackGoal` MOVE|LOOK, `FloatGoal` and
/// `LeapAtTargetGoal` JUMP.
fn flags(goal: Goal) -> u8 {
    match goal {
        Goal::Wander { .. } => MOVE,
        Goal::Look { .. } => LOOK,
        Goal::LookAround { .. } | Goal::Melee { .. } | Goal::Ranged { .. } => MOVE | LOOK,
        Goal::Leap { .. } => JUMP,
    }
}

fn can_use(world: &impl World, m: &mut Mob, goal: Goal, foes: &[Body], draws: &mut impl Source, out: &mut Step) -> bool {
    match goal {
        // RandomStrollGoal.canUse: no action for a hundred ticks, one draw in `reduced(interval)`, a
        // drawn point.
        Goal::Wander { interval, xz, y, .. } => {
            if m.no_action_time >= 100 || draws.next_int(clock::reduced(interval)) != 0 { return false; }
            let Some(point) = wander_target(world, m.position, xz, y, draws) else { return false };
            m.wanted = Some(point);
            out.drawn = Some([point.x, point.y, point.z]);
            true
        }
        // NearestAttackableTargetGoal.canUse (one draw in `reduced(10)`) into MeleeAttackGoal.canUse:
        // twenty ticks between looks, a live target, and a way to it — a path, or the reach.
        Goal::Melee { .. } => {
            if draws.next_int(clock::reduced(10)) != 0 { return false; }
            if m.game_time.wrapping_sub(m.last_can_use_check) < 20 { return false; }
            m.last_can_use_check = m.game_time;
            let Some(i) = nearest(world, m, foes) else { return false };
            m.target = Some(i);
            !m.route.is_empty() || in_reach(m, foes[i])
        }
        // LeapAtTargetGoal.canUse, in the jar's order: a body nobody rides, a target, a squared
        // distance between four and sixteen, ground under the feet, and one draw in `reduced(5)`.
        Goal::Leap { .. } => {
            if !m.on_ground { return false; }
            let Some(i) = target_of(world, m, foes) else { return false };
            let distance = foes[i].position.minus(m.position).length_sqr();
            if !(LEAP_NEAR..=LEAP_FAR).contains(&distance) { return false; }
            if draws.next_int(clock::reduced(LEAP_INTERVAL)) != 0 { return false; }
            m.target = Some(i);
            true
        }
        // RangedAttackGoal.canUse: `target != null && target.isAlive()`, and nothing else — no draw,
        // no hold, no distance. The target is the one a target goal found; the law has no target
        // goals, so the caller's foe slice is that goal (`target_of`).
        Goal::Ranged { .. } => match target_of(world, m, foes) {
            Some(i) => { m.target = Some(i); true }
            None => false,
        },
        // LookAtPlayerGoal.canUse: the draw comes first, whatever is around; then
        // `getNearestPlayer(TargetingConditions, mob, x, eyeY, z)` within `lookDistance`. The law's
        // foe slice holds bodies, not hands, and a scenario's player is placed by an op the judge
        // refuses, so there is nobody to look at and the goal cannot start: the draw is the whole of
        // what it spends here, and the look it would have taken is `LookControl`'s.
        Goal::Look { probability } => { let _ = draws.next_float() < probability; false }
        // RandomLookAroundGoal.canUse: one draw against its probability, and nothing else at all.
        Goal::LookAround { probability } => draws.next_float() < probability,
    }
}

fn start(m: &mut Mob, index: usize, goal: Goal, foes: &[Body], draws: &mut impl Source) {
    m.running = Some(index);
    match goal {
        // RandomStrollGoal.start: navigation.moveTo(x, y, z, speedModifier) replaces the path.
        Goal::Wander { speed_modifier, .. } => {
            m.speed_modifier = speed_modifier;
            m.route.clear();            // the caller fills the route from `Step::drawn`
        }
        // MeleeAttackGoal.start: navigation.moveTo(path, speedModifier) — the path `canUse` found
        // stays, so the route the caller supplied is the one walked.
        Goal::Melee { speed_modifier } => {
            m.speed_modifier = speed_modifier;
            m.ticks_until_next_attack = 0;
            if let Some(i) = m.target { m.wanted = foes.get(i).map(|f| f.position); }
        }
        // LeapAtTargetGoal.start: the goal writes the body's velocity and touches no navigation.
        Goal::Leap { yd } => leap(m, foes, yd),
        // RangedAttackGoal has no `start`: its clock begins at -1 in the constructor.
        Goal::Ranged { .. } => {}
        // RandomLookAroundGoal.start: the direction it will look in (`6.283185307179586 * nextDouble`
        // around the circle) and the clock it holds `MOVE` and `LOOK` for (`20 + nextInt(20)`). The
        // direction is `LookControl`'s input and moves nothing the trace carries.
        Goal::LookAround { .. } => {
            let _direction = draws.next_double() * 6.283185307179586;
            m.look_time = 20 + draws.next_int(20);
        }
        // LookAtPlayerGoal.start: `lookTime = 40 + nextInt(40)`, then the look itself.
        Goal::Look { .. } => m.look_time = 40 + draws.next_int(40),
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
fn ranged(world: &impl World, m: &mut Mob, foes: &[Body], draws: &mut impl Source, out: &mut Step,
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
/// the spit leaves, its vertical lifted by a fifth of the horizontal distance, then `body`'s spread,
/// shot and facing. The six draws are `RandomSource.triangle`'s two an axis.
fn spit(m: &Mob, target: Body, draws: &mut impl Source, power: f32, inaccuracy: f32) -> body::Launch {
    let dx = target.position.x - m.position.x;
    let mouth = m.position.y + m.row.eye as f64 - 0.10000000149011612;      // getEyeY() - 0.1
    let dy = (target.position.y + target.height as f64 * (1.0 / 3.0)) - mouth;
    let dz = target.position.z - m.position.z;
    let lift = (dx * dx + dz * dz).sqrt() * 0.20000000298023224;
    let spread = body::spread(inaccuracy, [
        draws.next_double(), draws.next_double(), draws.next_double(),
        draws.next_double(), draws.next_double(), draws.next_double(),
    ]);
    let velocity = body::shoot(Vec3::new(dx, dy + lift, dz), power, spread);
    let (y_rot, x_rot) = body::facing(velocity);
    body::Launch { velocity, y_rot, x_rot }
}

/// A goal that stops. `RandomStrollGoal.stop` and `MeleeAttackGoal.stop` both stop the navigation;
/// `LeapAtTargetGoal` does not override `stop` at all, and `RangedAttackGoal.stop` clears its own
/// three fields and leaves the navigation alone.
fn stop(m: &mut Mob, index: usize) {
    m.running = None;
    match m.row.goals.get(index) {
        Some(Goal::Leap { .. }) => {}
        Some(Goal::Ranged { .. }) => { m.target = None; m.see_time = 0; m.attack_time = -1; }
        // Neither look goal overrides `stop`: no navigation, no target, no clock to clear.
        Some(Goal::Look { .. }) | Some(Goal::LookAround { .. }) => {}
        _ => {
            m.route.clear();
            m.wanted = None;
            m.forward = 0.0;
            m.speed = 0.0;
        }
    }
}

fn continues(m: &Mob, index: usize, foes: &[Body]) -> bool {
    match m.row.goals.get(index) {
        // RandomStrollGoal.canContinueToUse: `!navigation.isDone()`.
        Some(Goal::Wander { .. }) => !m.route.is_empty(),
        // MeleeAttackGoal.canContinueToUse with `followingTargetEvenIfNotSeen` false: a live target
        // and a path still being walked.
        Some(Goal::Melee { .. }) => m.target.is_some_and(|i| i < foes.len()) && !m.route.is_empty(),
        // LeapAtTargetGoal.canContinueToUse: `!mob.onGround()`.
        Some(Goal::Leap { .. }) => !m.on_ground,
        // RangedAttackGoal.canContinueToUse: `canUse() || (target.isAlive() && !navigation.isDone())`.
        Some(Goal::Ranged { .. }) => m.target.is_some_and(|i| i < foes.len()) || !m.route.is_empty(),
        // LookAtPlayerGoal.canContinueToUse: a live body in reach, and `lookTime > 0`. The law's foe
        // slice holds no hand, so the clock is the whole of the test it can state.
        Some(Goal::Look { .. }) => m.look_time > 0,
        // RandomLookAroundGoal.canContinueToUse: `lookTime >= 0`.
        Some(Goal::LookAround { .. }) => m.look_time >= 0,
        None => false,
    }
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
/// `getMaxVerticalDistanceToWaypoint`, which is 1.
fn advance(m: &mut Mob) {
    let max = if m.row.width > 0.75 { m.row.width / 2.0 } else { 0.75 - m.row.width / 2.0 } as f64;
    while let Some([x, y, z]) = m.route.first().copied() {
        let (dx, dz) = ((m.position.x - (x + 0.5)).abs(), (m.position.z - (z + 0.5)).abs());
        if dx < max && dz < max && (m.position.y - y).abs() < 1.0 { m.route.remove(0); } else { break }
    }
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

/// `LivingEntity.travelInAir` through `handleRelativeFrictionAndCalculateMovement`: the acceleration
/// of the medium, the input vector, the sweep, the block's speed factor, the drag — and `Entity.move`'s
/// tail, the fall it took and the ground that ends it.
fn travel(world: &impl World, m: &mut Mob, draws: &mut impl Source) {
    let below = body::below_cell(m.position);
    let f = if m.on_ground { math::modified_friction(world.block(below).friction, 1.0) } else { 1.0 };
    // getFrictionInfluencedSpeed, in f32 as the jar computes it.
    let speed = if !m.on_ground { 0.02f32 } else if f as f64 > 0.6 { m.speed * (0.21600002f32 / (f * f * f)) } else { m.speed };
    m.velocity = m.velocity.plus(body::input_vector(Vec3::new(m.sideways as f64, 0.0, m.forward as f64), speed, m.y_rot));
    let wanted = m.velocity;
    let bounds = m.box_of();
    let moved = Moved::new(wanted, sweep::collide(world, bounds, CollisionContext::empty(bounds.min.y), wanted, || m.on_ground, m.row.step));
    if moved.applies() { m.position = m.position.plus(moved.moved); }
    // Entity.move's restituteMovementAfterCollisions: neither kind carries `Attributes.BOUNCINESS`,
    // so a hit axis stops here (a row with bounciness, or a slime, is a scar this does not take yet).
    moved.restitute(&mut m.velocity, 0.0, 0.0, || (0.0, 1.0));
    m.horizontal_collision = moved.horizontal();
    m.on_ground = moved.below();
    // Entity.checkFallDamage: the drop the sweep just took is the fall's, and the ground ends it.
    // `!isInWater()`'s guard is the scar: `wasTouchingWater` is not a field of the law's body yet, so a
    // body that falls into water accrues a fall the jar would not count.
    if moved.moved.y < 0.0 { m.fall_distance -= moved.moved.y; }
    if m.on_ground && m.fall_distance > 0.0 {
        // LivingEntity.checkFallDamage into causeFallDamage: a drop past the safe three blocks deals at
        // least one point, and the hurt sound's pitch is `(nextFloat - nextFloat) * 0.2 + 1.0`. The
        // pitch is the sound's and the law plays none, but the two draws are the body's own and a
        // witness holding its random sees them, which is where `cow_onto_hay` and `smoke` part.
        if m.fall_distance > 3.0 { let _ = draws.next_float() - draws.next_float(); }
        m.fall_distance = 0.0;
    }
    // getBlockSpeedFactor: the cell at the feet, or the one under them when that one is neutral.
    let factor = body::speed_factor(world.block(block_pos(m.position)), world.block(below));
    if factor != 1.0 { m.velocity = m.velocity.multiply(Vec3::new(factor as f64, 1.0, factor as f64)); }
    m.velocity = body::LIVING.after_move(m.velocity, f, |v| v.y -= 0.08);   // Attributes.GRAVITY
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
        for goal in self.goals {
            match *goal {
                Goal::Wander { interval, .. } => out.wander = clock::reduced(interval),
                Goal::Melee { .. } => {
                    out.hunt = clock::reduced(TARGET_INTERVAL);
                    out.recheck = RECHECK;
                }
                Goal::Leap { .. } => out.leap = clock::reduced(LEAP_INTERVAL),
                Goal::Ranged { interval, .. } => out.shot = interval,
                // A look goal owns no cadence: its gate is one draw a turn, and its clock is the
                // `requiresUpdateEveryTick` that makes a body at rest owe a turn every tick.
                Goal::Look { .. } | Goal::LookAround { .. } => {}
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


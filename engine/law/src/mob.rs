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
//! The four numbers a kind's cadences come down to ([`Cadences`]) are read where they act.
//! ## The kinds
//!
//! `KINDS` holds the 90 kinds whose `DefaultAttributes` supplier carries `FOLLOW_RANGE` — every kind
//! a mob's AI runs, `MISC` ones included — in registry-id order, each a
//! `const Row` read from the jar: its numbers are its `tests/data/mob_kinds.tsv` row ([`kind`]), and
//! its goals are the ones its selectors hold, `&[]` where none of them is a `Rule`. A row names a
//! goal only where a [`Rule`] implements it —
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

/// `MoveControl.Operation`: what the control does this tick. The law's ground mobs steer by the
/// route instead, so only a kind whose own control writes the body directly reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Operation {
    #[default]
    Wait,
    MoveTo,
}

/// The kind's `MoveControl`. `Ground` is the base class: it steers at the route's waypoints. A
/// kind's own control carries state of its own and writes the body directly, so the row names
/// which one the kind builds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    /// `MoveControl` over the route `PathNavigation` fills.
    Ground,
    /// `CubeMobMoveControl` (`AbstractCubeMob`): turns toward its own `yRot` — set by
    /// `setDirection`, not by a wanted position — and on the ground hops when `jumpDelay` runs
    /// out. `jump_bonus` is added to the jump power (`MagmaCube.jumpFromGround` adds
    /// `size * 0.1f`, and a summon's size is the default 1); `jump_delay_mul` scales
    /// `getJumpDelay()` (`MagmaCube` multiplies it by 4).
    Cube { jump_bonus: f32, jump_delay_mul: i32 },
    /// `GhastMoveControl`: on `Operation::MoveTo`, a `floatDuration` clock counts down; at zero
    /// it draws `nextInt(5) + 2` for the next duration and pushes the velocity along the
    /// direction to the control's own wanted position, scaled by
    /// `FLYING_SPEED * 5.0 / 3.0` (`0.06 * 5/3 = 0.1`). The `careful` flag is false for a ghast,
    /// so `canReach` walks the cells the moved box intersects and refuses only a cell whose
    /// collision shape the moving box meets.
    Ghast,
}

/// A kind's move control state beyond the route: `MoveControl.operation` and the fields the
/// kind's own control carries. `Ground` rows leave it at default.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ControlState {
    /// `MoveControl.operation`.
    pub operation: Operation,
    /// `CubeMobMoveControl.yRot` — the direction `setDirection` wrote, `tick` turns toward.
    pub yrot: f32,
    /// `CubeMobMoveControl.jumpDelay`.
    pub jump_delay: i32,
    /// `CubeMobMoveControl.isAggressive`.
    pub aggressive: bool,
    /// `GhastMoveControl.floatDuration` — the ticks the control keeps pushing toward the wanted
    /// position before it draws the next duration.
    pub float_duration: i32,
    /// `MoveControl.wantedX/Y/Z` — the move control's own wanted position, set by
    /// `setWantedPosition`. Separate from the navigation's route: a `GhastMoveControl` reads
    /// this, not the route.
    pub wanted: Option<Vec3>,
}

/// One draw a kind's `finalizeSpawn` makes on the level's random, in the jar's order — what
/// `SummonCommand.createEntity` runs for the command's no-tag forms after the body is made and
/// snapped, and the scenario's `summon` op never runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpawnDraw {
    /// `Util.getRandomSafe`'s pick from a list of `bound` entries: `nextInt(bound)` — a variant
    /// (`VariantUtils.selectVariantToSpawn` → `PriorityProvider.pick`) or a sound variant
    /// (`Registry.getRandom`).
    Pick(u32),
    /// `RandomSource.triangle(center, spread)` — `Mob.finalizeSpawn`'s follow-range
    /// `random_spawn_bonus` modifier, drawn when the attribute holds no such modifier yet.
    Triangle(f64, f64),
    /// `Mob.finalizeSpawn`'s `setLeftHanded(nextFloat() < 0.05f)` roll.
    LeftHanded,
}

/// A kind of mob, as numbers: `createAttributes`' rows, the entity's box, and the moving goals its
/// `registerGoals` holds, plus the draws its `finalizeSpawn` makes when a command summons it.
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
    /// `Attributes.SAFE_FALL_DISTANCE`, read by `LivingEntity.calculateFallPower`: the blocks a body
    /// falls free before its landing is priced. The attribute's own default is 3.0; a kind whose
    /// createAttributes overrides it (the horse family and the camel at 6.0) reads its own.
    pub safe_fall: f64,
    /// `Attributes.FALL_DAMAGE_MULTIPLIER`, read by `LivingEntity.calculateFallDamage`: the attribute's
    /// default is 1.0; the horse family and the camel override it at 0.5.
    pub fall_mult: f64,
    /// `Attributes.MAX_HEALTH`, which `LivingEntity.<init>` writes into `health` (`this.health =
    /// this.getMaxHealth()`), so a fresh body starts at its kind's own value — the cow's 10, the
    /// chicken's 4 — and not at the attribute default's 20. The census column is `max_health`.
    pub health: f64,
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
    /// `Chicken.aiStep`'s falling brake: after the move, a falling body's vertical speed is
    /// multiplied by this. `1.0` is every other kind; the chicken's `0.6` is the jar's own number
    /// (`Vec3.multiply(1.0, 0.6, 1.0)` on `!onGround() && deltaMovement.y < 0.0`).
    pub fall_scale: f64,
    /// `LivingEntity.aiStep`'s water sensitivity: `isSensitiveToWater() && isInWaterOrRain()` hurts
    /// the body for `1.0` (drowning) every tick. `EnderMan` overrides the predicate to `true`;
    /// every other kind inherits `LivingEntity`'s `false`.
    pub water_sensitive: bool,
    /// `EnderMan.hurtServer`'s tail: after a hurt from a non-living source, one `nextInt(bound)`
    /// roll, and a `teleport()` when the roll is NOT zero (the jar's `ifeq` skips the call on a
    /// zero). `0` is every other kind; the enderman's bound is `10`.
    /// The teleport itself (five more draws and a move) is landed in `sim.rs`'s water-sensitivity
    /// arm; the roll is the draw the trace reads first.
    pub hurt_teleport_roll: u8,
    /// The kind's `MoveControl` ([`Control`]): `Ground` steers by the route; a kind's own control
    /// carries state and writes the body directly.
    pub control: Control,
    /// `Ghast.travel` → `travelFlying`: the body takes no gravity and a flat drag (0.91 in air,
    /// 0.8 in water, 0.5 in lava) instead of `travelInAir`'s friction and `Attributes.GRAVITY`.
    pub flying: bool,
    /// Whether the kind's class extends `Monster` in the jar ([`MONSTER_KINDS`]): `Monster.aiStep`
    /// is the only `aiStep` that calls `updateNoActionTime`, which adds two to `noActionTime` on
    /// every tick the light's magic value passes `0.5f`, on top of `Mob.serverAiStep`'s one. The
    /// category name misleads here — `Ghast` and `Phantom` extend `Mob` directly, `Slime` extends
    /// `AgeableMob`, `Shulker` and `IronGolem` extend `AbstractGolem`, and none of them is a
    /// `Monster`; `WitherBoss` is.
    pub monster: bool,
    /// The draws the kind's `finalizeSpawn` makes on the level's random when a command summons the
    /// kind without a tag ([`SpawnDraw`], in the jar's order). Empty while the kind's chain is not
    /// ported: the parting names it.
    pub finalize_spawn: &'static [SpawnDraw],
    /// Whether the kind's class extends `Raider` in the jar ([`RAIDER_KINDS`]): `Raider` overrides
    /// `Monster.updateNoActionTime` with its own (`@0-10`), which adds the two unconditionally,
    /// the light never read — the witch's chain (`Witch` → `Raider` → `PatrollingMonster` →
    /// `Monster`) dispatches there. Every `Raider` is a `Monster`, so this refines
    /// [`Row::monster`] rather than replacing it.
    pub raider: bool,
    /// The kind's `getLightLevelDependentMagicValue` override: `Blaze`, `Vex` and `MagmaCube` answer
    /// the constant `1.0f` (`@0-1`). `None` is the `Entity` default — the level's answer at the eye
    /// cell ([`light_magic_value`]), which [`Senses::light`] carries. Read only by
    /// `Monster.updateNoActionTime`, so only a non-`Raider` [`Row::monster`] kind's row carries one.
    pub light_magic: Option<f32>,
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

/// The jar's kinds, one `kind` row each, written by `engine/world/tools/ModelTable.java --mob-kinds`
/// into the selected version's table directory: read at compile time through `PATHTRACING_DATA_DIR`,
/// so a row the table lacks or a column it renames fails the build.
const KIND_TABLE: &[u8] = include_bytes!(concat!(env!("PATHTRACING_DATA_DIR"), "/mob_kinds.tsv"));

/// Whether the field at `at` is `word`, ending at a tab or the line's end.
const fn is(at: usize, word: &[u8]) -> bool {
    let mut k = 0;
    while k < word.len() {
        if at + k >= KIND_TABLE.len() || KIND_TABLE[at + k] != word[k] { return false; }
        k += 1;
    }
    at + k == KIND_TABLE.len() || matches!(KIND_TABLE[at + k], b'\t' | b'\r' | b'\n')
}

/// The start of field `n` of the line at `at`.
const fn field(mut at: usize, mut n: usize) -> usize {
    while n > 0 {
        assert!(KIND_TABLE[at] != b'\n', "mob_kinds.tsv: a row is shorter than its column words");
        if KIND_TABLE[at] == b'\t' { n -= 1; }
        at += 1;
    }
    at
}

/// The start of the first line whose field `n` is `word` and whose first field is `first`.
const fn line(first: &[u8], n: usize, word: &[u8]) -> usize {
    let mut at = 0;
    while at < KIND_TABLE.len() {
        if is(at, first) && is(field(at, n), word) { return at; }
        while at < KIND_TABLE.len() && KIND_TABLE[at] != b'\n' { at += 1; }
        at += 1;
    }
    panic!("mob_kinds.tsv has no such row")
}

/// The column a word names in the table's `# kind` comment.
const fn column(word: &[u8]) -> usize {
    let head = line(b"# kind", 0, b"# kind");
    let mut n = 1;
    while !is(field(head, n), word) { n += 1; }
    n
}

/// The raw bits a row holds in `column`, in hex.
const fn bits(row: usize, column: usize) -> u64 {
    let (mut at, mut out) = (field(row, column), 0u64);
    while at < KIND_TABLE.len() && KIND_TABLE[at].is_ascii_hexdigit() {
        let d = KIND_TABLE[at];
        out = out * 16 + (if d <= b'9' { d - b'0' } else { (d | 32) - b'a' + 10 }) as u64;
        at += 1;
    }
    assert!(at < KIND_TABLE.len() && matches!(KIND_TABLE[at], b'\t' | b'\r' | b'\n'), "mob_kinds.tsv: not raw bits");
    out
}

/// A kind's [`Row`]: its numbers from its `mob_kinds.tsv` row, and the goals a [`Rule`] holds. A
/// kind that holds `Rule::Melee` hits with its `attack_damage`, every `MeleeAttackGoal.attackInterval`
/// (20) ticks.
/// The kinds whose class extends `Monster` in the 26.2 jar, read off the class hierarchy
/// (`javap` over every class under `net/minecraft/world/entity`, walking each `extends` chain to
/// `net.minecraft.world.entity.monster.Monster`). Only these kinds run `Monster.aiStep`'s
/// `updateNoActionTime`; the list is the whole hierarchy, not only the kinds a schedule exists
/// for, so a kind that gains one inherits the two extra idle ticks with it.
const MONSTER_KINDS: &[&str] = &[
    "minecraft:blaze", "minecraft:bogged", "minecraft:breeze", "minecraft:cave_spider",
    "minecraft:creaking", "minecraft:creeper", "minecraft:drowned", "minecraft:elder_guardian",
    "minecraft:enderman", "minecraft:endermite", "minecraft:evoker", "minecraft:giant",
    "minecraft:guardian", "minecraft:husk", "minecraft:illusioner", "minecraft:parched",
    "minecraft:piglin", "minecraft:piglin_brute", "minecraft:pillager", "minecraft:ravager",
    "minecraft:silverfish", "minecraft:skeleton", "minecraft:spider", "minecraft:stray",
    "minecraft:vex", "minecraft:vindicator", "minecraft:warden", "minecraft:witch",
    "minecraft:wither", "minecraft:wither_skeleton", "minecraft:zoglin", "minecraft:zombie",
    "minecraft:zombie_villager", "minecraft:zombified_piglin",
];

/// Whether `name` is `word`, byte for byte — the `const` `str` comparison [`monster_name`] needs.
const fn named(name: &str, word: &str) -> bool {
    let (a, b) = (name.as_bytes(), word.as_bytes());
    if a.len() != b.len() { return false; }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] { return false; }
        i += 1;
    }
    true
}

/// Whether the kind `kind()` is asked for is one of [`MONSTER_KINDS`].
const fn monster_name(name: &str) -> bool {
    let mut i = 0;
    while i < MONSTER_KINDS.len() {
        if named(name, MONSTER_KINDS[i]) { return true; }
        i += 1;
    }
    false
}

/// The kinds whose class extends `Raider` in the 26.2 jar, read off the same `extends` chains:
/// `Witch` and `Ravager` directly, the illagers through `AbstractIllager` — `Pillager` and
/// `Vindicator` directly, `Evoker` and `Illusioner` through `SpellcasterIllager`. `Raider`
/// overrides `updateNoActionTime`, so these kinds take its unconditional two rather than
/// `Monster`'s light-gated one; the list is the whole hierarchy, as [`MONSTER_KINDS`] is.
const RAIDER_KINDS: &[&str] = &[
    "minecraft:evoker", "minecraft:illusioner", "minecraft:pillager", "minecraft:ravager",
    "minecraft:vindicator", "minecraft:witch",
];

/// Whether the kind `kind()` is asked for is one of [`RAIDER_KINDS`].
const fn raider_name(name: &str) -> bool {
    let mut i = 0;
    while i < RAIDER_KINDS.len() {
        if named(name, RAIDER_KINDS[i]) { return true; }
        i += 1;
    }
    false
}

const fn kind(name: &str, goals: &'static [Slot]) -> Row {
    let row = line(b"kind", 1, name.as_bytes());
    let mut melee = false;
    let mut i = 0;
    while i < goals.len() {
        melee |= matches!(goals[i].rule, Rule::Melee { .. });
        i += 1;
    }
    Row {
        speed: f64::from_bits(bits(row, column(b"movement_speed"))),
        follow: f64::from_bits(bits(row, column(b"follow_range"))),
        step: f64::from_bits(bits(row, column(b"step_height"))) as f32,
        jump: f64::from_bits(bits(row, column(b"jump_strength"))),
        safe_fall: f64::from_bits(bits(row, column(b"safe_fall_distance"))),
        fall_mult: f64::from_bits(bits(row, column(b"fall_damage_multiplier"))),
        health: f64::from_bits(bits(row, column(b"max_health"))),
        width: f32::from_bits(bits(row, column(b"width")) as u32),
        height: f32::from_bits(bits(row, column(b"height")) as u32),
        eye: f32::from_bits(bits(row, column(b"eye")) as u32),
        hit: if melee { Some(Hit { amount: f64::from_bits(bits(row, column(b"attack_damage"))) as f32, ..MOB_ATTACK }) } else { None },
        attack_interval: if melee { 20 } else { 0 },
        goals,
        fall_scale: 1.0,
        water_sensitive: false,
        hurt_teleport_roll: 0,
        control: Control::Ground,
        flying: false,
        monster: monster_name(name),
        finalize_spawn: &[],
        raider: raider_name(name),
        light_magic: None,
    }
}

/// `EntityTypes.COW`: `AbstractCow.registerGoals`' one moving goal: the wander at priority 5. Its other
/// seven goals need a player holding wheat, a calf, a partner or a hurt of its own, which a lone cow
/// on a plain does not have. `Cow.finalizeSpawn`, which a command's no-tag `summon` runs over the body:
/// the variant pick (`VariantUtils.selectVariantToSpawn` — the spawn-context filter leaves the one
/// temperate variant here, the flat world's biome being in neither variant tag, so `nextInt(1)`), the
/// sound pick (`CowSoundVariants.pickRandomSoundVariant` over the two registered sound variants,
/// `nextInt(2)`), then `Mob.finalizeSpawn`'s follow-range `random_spawn_bonus` triangle and left-handed
/// roll. `AgeableMob`'s baby roll is not drawn: a command's group data starts at group size zero.
pub const COW: Row = Row {
    finalize_spawn: &[
        SpawnDraw::Pick(1),
        SpawnDraw::Pick(2),
        SpawnDraw::Triangle(0.0, 0.11485000000000001),
        SpawnDraw::LeftHanded,
    ],
    ..kind("minecraft:cow", &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })])
};

/// `EntityTypes.ZOMBIE`: `Zombie.addBehaviourGoals`' two moving goals: the attack at priority 3 and the same
/// wander row a cow holds at priority 7. The target goal that feeds the attack is
/// `NearestAttackableTargetGoal(Player, mustSee = true)` at priority 2, one draw in five.
pub const ZOMBIE: Row = kind("minecraft:zombie", &[slot(3, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(7, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.ALLAY`.
pub const ALLAY: Row = kind("minecraft:allay", &[]);

/// `EntityTypes.ARMADILLO`.
pub const ARMADILLO: Row = kind("minecraft:armadillo", &[]);

/// `EntityTypes.AXOLOTL`.
pub const AXOLOTL: Row = kind("minecraft:axolotl", &[]);

/// `EntityTypes.BAT`.
pub const BAT: Row = kind("minecraft:bat", &[]);

/// `EntityTypes.BEE`.
/// No other goal its selectors hold has a row yet: Bee$BeeAttackGoal(0) Bee$BeeEnterHiveGoal(1) BreedGoal(2) TemptGoal(3) Bee$ValidateHiveGoal(3) Bee$ValidateFlowerGoal(3) FollowParentGoal(5) Bee$BeeLocateHiveGoal(5) Bee$BeeGrowCropGoal(7) Bee$BeeWanderGoal(8) FloatGoal(9).
/// Its target goals, which the caller's foe slice stands in for: Bee$BeeHurtByOtherGoal(1) Bee$BeeBecomeAngryTargetGoal(2) ResetUniversalAngerTargetGoal(3).
pub const BEE: Row = kind("minecraft:bee", &[]);

/// `EntityTypes.BLAZE`: `Blaze.getLightLevelDependentMagicValue` answers the constant `1.0f` (`@0-1`),
/// so `Monster.updateNoActionTime`'s two extra `noActionTime` land every tick, in light or dark.
/// No other goal its selectors hold has a row yet: Blaze$BlazeAttackGoal(4) MoveTowardsRestrictionGoal(5) WaterAvoidingRandomStrollGoal(7) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2).
pub const BLAZE: Row = Row { light_magic: Some(1.0), ..kind("minecraft:blaze", &[]) };

/// `EntityTypes.BOGGED`: `AbstractSkeleton.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const BOGGED: Row = kind("minecraft:bogged", &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.BREEZE`.
pub const BREEZE: Row = kind("minecraft:breeze", &[]);

/// `EntityTypes.CAMEL`.
pub const CAMEL: Row = kind("minecraft:camel", &[]);

/// `EntityTypes.CAMEL_HUSK`.
pub const CAMEL_HUSK: Row = kind("minecraft:camel_husk", &[]);

/// `EntityTypes.CAT`: `Cat.registerGoals`'s first goal a `Rule` holds: the leap at 8, with `yd` `0.3f`.
/// No other goal its selectors hold has a row yet: FloatGoal(1) TamableAnimal$TamableAnimalPanicGoal(1) SitWhenOrderedToGoal(2) Cat$CatRelaxOnOwnerGoal(3) CatLieOnBedGoal(5) FollowOwnerGoal(6) CatSitOnBlockGoal(7) OcelotAttackGoal(9) BreedGoal(10) WaterAvoidingRandomStrollGoal(11) LookAtPlayerGoal(12).
/// Its stroll is `WaterAvoidingRandomStrollGoal(this, 0.8, 1.0000001E-5f)`: the third argument is the water test's probability, which `stroll_point` holds at `0.001f`, so a `Stroll` row here would take the wrong branch once in a hundred thousand draws. Named, not faked.
/// Its target goals, which the caller's foe slice stands in for: NonTameRandomTargetGoal(1) NonTameRandomTargetGoal(1).
pub const CAT: Row = kind("minecraft:cat", &[slot(8, JUMP | MOVE, Rule::Leap { yd: 0.3f32 })]);

/// `EntityTypes.CAVE_SPIDER`: `Spider.registerGoals`'s rows: the leap at 3 (`yd` 0.4f) and the wander at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(1) AvoidEntityGoal(2) Spider$SpiderAttackGoal(4) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) Spider$SpiderTargetGoal(2) Spider$SpiderTargetGoal(3).
pub const CAVE_SPIDER: Row = kind("minecraft:cave_spider", &[slot(3, JUMP | MOVE, Rule::Leap { yd: 0.4f32 }), slot(5, MOVE, Rule::Stroll { speed_modifier: 0.8, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.CHICKEN`: `Chicken.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(6) RandomLookAroundGoal(7).
/// `Chicken.aiStep` multiplies a falling body's vertical speed by `0.6` after the move
/// (`Vec3.multiply(1.0, 0.6, 1.0)` on `!onGround() && deltaMovement.y < 0.0`).
pub const CHICKEN: Row = Row { fall_scale: 0.6, ..kind("minecraft:chicken", &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]) };

/// `EntityTypes.COD`.
/// No other goal its selectors hold has a row yet: FollowFlockLeaderGoal(5).
pub const COD: Row = kind("minecraft:cod", &[]);

/// `EntityTypes.COPPER_GOLEM`.
/// No goal at all to name: the kind holds no `registerGoals`, so its AI is a Brain's
/// (`CopperGolemAi`), which no `Rule` reads.
pub const COPPER_GOLEM: Row = kind("minecraft:copper_golem", &[]);

/// `EntityTypes.CREAKING`.
pub const CREAKING: Row = kind("minecraft:creaking", &[]);

/// `EntityTypes.CREEPER`: `Creeper.registerGoals`'s rows: `Melee` at 4 and `Stroll` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(1) SwellGoal(2) AvoidEntityGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: NearestAttackableTargetGoal(1) HurtByTargetGoal(2).
pub const CREEPER: Row = kind("minecraft:creeper", &[slot(4, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(5, MOVE, Rule::Stroll { speed_modifier: 0.8, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.DOLPHIN`: `Dolphin.registerGoals`'s row: `Melee` at 6.
/// No other goal its selectors hold has a row yet: BreathAirGoal(0) TryFindWaterGoal(0) Dolphin$DolphinSwimToTreasureGoal(1) Dolphin$DolphinSwimWithPlayerGoal(2) RandomSwimmingGoal(4) RandomLookAroundGoal(4) LookAtPlayerGoal(5) DolphinJumpGoal(5) Dolphin$PlayWithItemsGoal(8) FollowPlayerRiddenEntityGoal(8) FollowPlayerRiddenEntityGoal(8) AvoidEntityGoal(9).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1).
pub const DOLPHIN: Row = kind("minecraft:dolphin", &[slot(6, MOVE | LOOK, Rule::Melee { speed_modifier: 1.2000000476837158 })]);

/// `EntityTypes.DONKEY`: `AbstractHorse.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const DONKEY: Row = kind("minecraft:donkey", &[slot(6, MOVE, Rule::Stroll { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.DROWNED`: `Zombie.addBehaviourGoals`'s rows: `Melee` at 3 and `Stroll` at 7.
/// No other goal its selectors hold has a row yet: SpearUseGoal(2) Zombie$ZombieAttackTurtleEggGoal(4) MoveThroughVillageGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(5).
pub const DROWNED: Row = kind("minecraft:drowned", &[slot(3, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(7, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.ELDER_GUARDIAN`.
/// No other goal its selectors hold has a row yet: Guardian$GuardianAttackGoal(4) LookAtPlayerGoal(8) LookAtPlayerGoal(8) RandomLookAroundGoal(9).
/// Its target goals, which the caller's foe slice stands in for: NearestAttackableTargetGoal(1).
pub const ELDER_GUARDIAN: Row = kind("minecraft:elder_guardian", &[]);

/// `EntityTypes.ENDERMAN`: `EnderMan.registerGoals`'s row: `Melee` at 2.
/// No other goal its selectors hold has a row yet: FloatGoal(0) EnderMan$EndermanFreezeWhenLookedAt(1) WaterAvoidingRandomStrollGoal(7) LookAtPlayerGoal(8) RandomLookAroundGoal(8) EnderMan$EndermanLeaveBlockGoal(10) EnderMan$EndermanTakeBlockGoal(11).
/// Its target goals, which the caller's foe slice stands in for: EnderMan$EndermanLookForPlayerGoal(1) HurtByTargetGoal(2) NearestAttackableTargetGoal(3) ResetUniversalAngerTargetGoal(4).
/// `EnderMan.isSensitiveToWater()` is `true` — water hurts it for `1.0` a tick — and `hurtServer`'s
/// tail rolls `nextInt(10)` after a non-living hurt, teleporting when the roll is not zero.
pub const ENDERMAN: Row = Row { water_sensitive: true, hurt_teleport_roll: 10, ..kind("minecraft:enderman", &[slot(2, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 })]) };

/// `EntityTypes.ENDERMITE`: `Endermite.registerGoals`'s rows: `Melee` at 2 and `Stroll` at 3.
/// No other goal its selectors hold has a row yet: FloatGoal(1) ClimbOnTopOfPowderSnowGoal(1) LookAtPlayerGoal(7) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2).
pub const ENDERMITE: Row = kind("minecraft:endermite", &[slot(2, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(3, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.ENDER_DRAGON`.
pub const ENDER_DRAGON: Row = kind("minecraft:ender_dragon", &[]);

/// `EntityTypes.EVOKER`.
/// No other goal its selectors hold has a row yet: FloatGoal(0) Evoker$EvokerCastingSpellGoal(1) AvoidEntityGoal(2) AvoidEntityGoal(3) Evoker$EvokerSummonSpellGoal(4) Evoker$EvokerAttackSpellGoal(5) Evoker$EvokerWololoSpellGoal(6) RandomStrollGoal(8) LookAtPlayerGoal(9) LookAtPlayerGoal(10).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const EVOKER: Row = kind("minecraft:evoker", &[]);

/// `EntityTypes.FOX`: `Fox.registerGoals`'s rows a `Rule` holds: the leap at 10 (`yd` 0.4f) and the wander at 11.
/// No other goal its selectors hold has a row yet: Fox$FoxFloatGoal(0) ClimbOnTopOfPowderSnowGoal(0) Fox$FaceplantGoal(1) Fox$FoxPanicGoal(2) Fox$FoxBreedGoal(3) AvoidEntityGoal(4) AvoidEntityGoal(4) AvoidEntityGoal(4) Fox$StalkPreyGoal(5) Fox$FoxPounceGoal(6) Fox$SeekShelterGoal(6) Fox$FoxMeleeAttackGoal(7) Fox$SleepGoal(7) Fox$FoxFollowParentGoal(8) Fox$FoxStrollThroughVillageGoal(9) Fox$FoxEatBerriesGoal(10) Fox$FoxSearchForItemsGoal(11) Fox$FoxLookAtPlayerGoal(12) Fox$PerchAndSearchGoal(13).
/// Its target goals, which the caller's foe slice stands in for: Fox$DefendTrustedTargetGoal(3).
pub const FOX: Row = kind("minecraft:fox", &[slot(10, JUMP | MOVE, Rule::Leap { yd: 0.4f32 }), slot(11, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.FROG`.
pub const FROG: Row = kind("minecraft:frog", &[]);

/// `EntityTypes.GHAST`: `Ghast.registerGoals`'s rows — the random float at 5, the look at 7
/// (always true, no draw), the shoot at 7 (no draw without a target). Its target: players 1 (one
/// draw in `reduced(10)`). `Ghast.travel` is `travelFlying(input, 0.02f)` — no gravity, a flat
/// 0.91 drag in air — and the move control is `GhastMoveControl(this, careful = false, () -> false)`.
pub const GHAST: Row = Row { control: Control::Ghast, flying: true, ..kind("minecraft:ghast", &[]) };

/// `EntityTypes.HAPPY_GHAST`.
/// No other goal its selectors hold has a row yet: HappyGhast$HappyGhastFloatGoal(3) TemptGoal$ForNonPathfinders(4) Ghast$RandomFloatAroundGoal(5).
pub const HAPPY_GHAST: Row = kind("minecraft:happy_ghast", &[]);

/// `EntityTypes.GIANT`.
pub const GIANT: Row = kind("minecraft:giant", &[]);

/// `EntityTypes.GLOW_SQUID`.
/// No other goal its selectors hold has a row yet: Squid$SquidRandomMovementGoal(0) Squid$SquidFleeGoal(1).
pub const GLOW_SQUID: Row = kind("minecraft:glow_squid", &[]);

/// `EntityTypes.GOAT`.
pub const GOAT: Row = kind("minecraft:goat", &[]);

/// `EntityTypes.GUARDIAN`.
/// No other goal its selectors hold has a row yet: Guardian$GuardianAttackGoal(4) LookAtPlayerGoal(8) LookAtPlayerGoal(8) RandomLookAroundGoal(9).
/// Its target goals, which the caller's foe slice stands in for: NearestAttackableTargetGoal(1).
pub const GUARDIAN: Row = kind("minecraft:guardian", &[]);

/// `EntityTypes.HOGLIN`.
pub const HOGLIN: Row = kind("minecraft:hoglin", &[]);

/// `EntityTypes.HORSE`: `AbstractHorse.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const HORSE: Row = kind("minecraft:horse", &[slot(6, MOVE, Rule::Stroll { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.HUSK`: `Zombie.addBehaviourGoals`'s rows: `Melee` at 3 and `Stroll` at 7.
/// No other goal its selectors hold has a row yet: SpearUseGoal(2) Zombie$ZombieAttackTurtleEggGoal(4) MoveThroughVillageGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(5).
pub const HUSK: Row = kind("minecraft:husk", &[slot(3, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(7, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.ILLUSIONER`.
/// No other goal its selectors hold has a row yet: FloatGoal(0) SpellcasterIllager$SpellcasterCastingSpellGoal(1) AvoidEntityGoal(3) Illusioner$IllusionerMirrorSpellGoal(4) Illusioner$IllusionerBlindnessSpellGoal(5) RangedBowAttackGoal(6) RandomStrollGoal(8) LookAtPlayerGoal(9) LookAtPlayerGoal(10).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const ILLUSIONER: Row = kind("minecraft:illusioner", &[]);

/// `EntityTypes.IRON_GOLEM`.
/// No goal its selectors hold has a row yet: MeleeAttackGoal(1, 1.0, followingTargetEvenIfNotSeen = true — the one flag `Rule::Melee` does not carry) MoveTowardsTargetGoal(2) MoveBackToVillageGoal(2) GolemRandomStrollInVillageGoal(4) OfferFlowerGoal(5) LookAtPlayerGoal(7) RandomLookAroundGoal(8). The wander and the walk home are their own classes over a village's points of interest, not `WaterAvoidingRandomStrollGoal`, and the two that move at a target need a player or a mob's body.
/// Its target goals, which the caller's foe slice stands in for: DefendVillageTargetGoal(1) HurtByTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) ResetUniversalAngerTargetGoal(4).
pub const IRON_GOLEM: Row = kind("minecraft:iron_golem", &[]);

/// `EntityTypes.LLAMA`: `Llama.registerGoals`'s rows a `Rule` holds: the shot at 3 — `RangedAttackGoal(this, 1.25, 40, 20.0f)`, whose `performRangedAttack` is `spit` — and the wander at 7 (0.7).
/// `spit` is `Projectile.spawnProjectileUsingShoot(..., dx, dy + horiz, dz, 1.5f, 10.0f)`: a direction, not a pitch and yaw, so the row's shot is `body::spread` + `body::shoot` + `body::facing` — the three functions `body::launch` is made of — with the power and inaccuracy `shot llama 0` carries. `RangedAttackGoal`'s clamped distance factor is passed to `performRangedAttack` and dropped there, which is the jar's own code.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) LlamaFollowCaravanGoal(2) PanicGoal(3) BreedGoal(4) TemptGoal(5) FollowParentGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(9).
/// Its target goals, which the caller's foe slice stands in for: Llama$LlamaHurtByTargetGoal(1) Llama$LlamaAttackWolfGoal(2).
pub const LLAMA: Row = kind("minecraft:llama", &[
        slot(3, MOVE | LOOK, Rule::Ranged { speed_modifier: 1.25, interval: 40, radius: 20.0, power: 1.5, inaccuracy: 10.0 }),
        slot(7, MOVE, Rule::Stroll { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 }),
    ]);

/// `EntityTypes.MAGMA_CUBE`: `AbstractCubeMob`'s row — the cube move control, whose `jumpFromGround`
/// adds `size * 0.1f` (a summon's size is the default 1) and whose `getJumpDelay` multiplies by 4.
/// The goals are the schedule's; the attack `addBehaviourGoals` adds is named there.
pub const MAGMA_CUBE: Row = Row { control: Control::Cube { jump_bonus: 0.1, jump_delay_mul: 4 }, ..kind("minecraft:magma_cube", &[]) };

/// `EntityTypes.MOOSHROOM`: `AbstractCow.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(6) RandomLookAroundGoal(7).
pub const MOOSHROOM: Row = kind("minecraft:mooshroom", &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.MULE`: `AbstractHorse.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const MULE: Row = kind("minecraft:mule", &[slot(6, MOVE, Rule::Stroll { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.NAUTILUS`.
pub const NAUTILUS: Row = kind("minecraft:nautilus", &[]);

/// `EntityTypes.OCELOT`: `Ocelot.registerGoals`'s first goal a `Rule` holds: the leap at 7, with `yd` `0.3f`.
/// No other goal its selectors hold has a row yet: FloatGoal(1) OcelotAttackGoal(8) BreedGoal(9) WaterAvoidingRandomStrollGoal(10) LookAtPlayerGoal(11).
/// Its stroll is `WaterAvoidingRandomStrollGoal(this, 0.8, 1.0000001E-5f)`, and the water test's probability is the one number `stroll_point` holds at `0.001f`: a `Stroll` row here would take the wrong branch once in a hundred thousand draws. Named, not faked.
/// Its target goals, which the caller's foe slice stands in for: NearestAttackableTargetGoal(1) NearestAttackableTargetGoal(1).
pub const OCELOT: Row = kind("minecraft:ocelot", &[slot(7, JUMP | MOVE, Rule::Leap { yd: 0.3f32 })]);

/// `EntityTypes.PANDA`: `Panda.registerGoals`'s row: `Stroll` at 14.
/// No other goal its selectors hold has a row yet: FloatGoal(0) Panda$PandaPanicGoal(2) Panda$PandaBreedGoal(2) Panda$PandaAttackGoal(3) TemptGoal(4) Panda$PandaAvoidGoal(6) Panda$PandaAvoidGoal(6) Panda$PandaSitGoal(7) Panda$PandaLieOnBackGoal(8) Panda$PandaSneezeGoal(8) RandomLookAroundGoal(10) Panda$PandaRollGoal(12) FollowParentGoal(13).
/// Its target goals, which the caller's foe slice stands in for: Panda$PandaHurtByTargetGoal(1).
pub const PANDA: Row = kind("minecraft:panda", &[slot(14, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.PARCHED`: `AbstractSkeleton.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const PARCHED: Row = kind("minecraft:parched", &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.PARROT`.
/// No other goal its selectors hold has a row yet: TamableAnimal$TamableAnimalPanicGoal(0) FloatGoal(0) LookAtPlayerGoal(1) SitWhenOrderedToGoal(2) FollowOwnerGoal(2) Parrot$ParrotWanderGoal(2) LandOnOwnersShoulderGoal(3) FollowMobGoal(3).
pub const PARROT: Row = kind("minecraft:parrot", &[]);

/// `EntityTypes.PHANTOM`.
/// No other goal its selectors hold has a row yet: Phantom$PhantomAttackStrategyGoal(1) Phantom$PhantomSweepAttackGoal(2) Phantom$PhantomCircleAroundAnchorGoal(3).
/// Its target goals, which the caller's foe slice stands in for: Phantom$PhantomAttackPlayerTargetGoal(1).
pub const PHANTOM: Row = kind("minecraft:phantom", &[]);

/// `EntityTypes.PIG`: `Pig.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) BreedGoal(3) TemptGoal(4) TemptGoal(4) FollowParentGoal(5) LookAtPlayerGoal(7) RandomLookAroundGoal(8).
pub const PIG: Row = kind("minecraft:pig", &[slot(6, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.PIGLIN`.
pub const PIGLIN: Row = kind("minecraft:piglin", &[]);

/// `EntityTypes.PIGLIN_BRUTE`.
pub const PIGLIN_BRUTE: Row = kind("minecraft:piglin_brute", &[]);

/// `EntityTypes.PILLAGER`.
/// No other goal its selectors hold has a row yet: FloatGoal(0) AvoidEntityGoal(1) Raider$HoldGroundAttackGoal(2) RangedCrossbowAttackGoal(3) RandomStrollGoal(8) LookAtPlayerGoal(9) LookAtPlayerGoal(10).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const PILLAGER: Row = kind("minecraft:pillager", &[]);

/// `EntityTypes.POLAR_BEAR`.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PolarBear$PolarBearMeleeAttackGoal(1) PanicGoal(1) FollowParentGoal(4) RandomStrollGoal(5) LookAtPlayerGoal(6) RandomLookAroundGoal(7).
/// Its target goals, which the caller's foe slice stands in for: PolarBear$PolarBearHurtByTargetGoal(1) PolarBear$PolarBearAttackPlayersGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(4) ResetUniversalAngerTargetGoal(5).
pub const POLAR_BEAR: Row = kind("minecraft:polar_bear", &[]);

/// `EntityTypes.PUFFERFISH`.
/// No other goal its selectors hold has a row yet: Pufferfish$PufferfishPuffGoal(1).
pub const PUFFERFISH: Row = kind("minecraft:pufferfish", &[]);

/// `EntityTypes.RABBIT`: `Rabbit.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(1) ClimbOnTopOfPowderSnowGoal(1) Rabbit$RabbitPanicGoal(1) BreedGoal(2) TemptGoal(3) Rabbit$RabbitAvoidEntityGoal(4) Rabbit$RabbitAvoidEntityGoal(4) Rabbit$RabbitAvoidEntityGoal(4) Rabbit$RaidGardenGoal(5) LookAtPlayerGoal(11).
pub const RABBIT: Row = kind("minecraft:rabbit", &[slot(6, MOVE, Rule::Stroll { speed_modifier: 0.6, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.RAVAGER`: `Ravager.registerGoals`'s rows: `Melee` at 4 and `Stroll` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(0) LookAtPlayerGoal(6) LookAtPlayerGoal(10).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(4) NearestAttackableTargetGoal(4).
pub const RAVAGER: Row = kind("minecraft:ravager", &[slot(4, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(5, MOVE, Rule::Stroll { speed_modifier: 0.4, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.SALMON`.
/// No other goal its selectors hold has a row yet: FollowFlockLeaderGoal(5).
pub const SALMON: Row = kind("minecraft:salmon", &[]);

/// `EntityTypes.SHEEP`: `Sheep.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8).
pub const SHEEP: Row = kind("minecraft:sheep", &[slot(6, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.SHULKER`.
/// No other goal its selectors hold has a row yet: LookAtPlayerGoal(1) Shulker$ShulkerAttackGoal(4) Shulker$ShulkerPeekGoal(7) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) Shulker$ShulkerNearestAttackGoal(2) Shulker$ShulkerDefenseAttackGoal(3).
pub const SHULKER: Row = kind("minecraft:shulker", &[]);

/// `EntityTypes.SILVERFISH`: `Silverfish.registerGoals`'s row: `Melee` at 4.
/// No other goal its selectors hold has a row yet: FloatGoal(1) ClimbOnTopOfPowderSnowGoal(1) Silverfish$SilverfishMergeWithStoneGoal(5).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2).
pub const SILVERFISH: Row = kind("minecraft:silverfish", &[slot(4, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 })]);

/// `EntityTypes.SKELETON`: `AbstractSkeleton.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const SKELETON: Row = kind("minecraft:skeleton", &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.SKELETON_HORSE`: `AbstractHorse.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const SKELETON_HORSE: Row = kind("minecraft:skeleton_horse", &[slot(6, MOVE, Rule::Stroll { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.SLIME`: `AbstractCubeMob`'s row — the cube move control with the base jump power
/// and jump delay. The goals are the schedule's; the attack `Slime.addBehaviourGoals` adds is
/// named there.
pub const SLIME: Row = Row { control: Control::Cube { jump_bonus: 0.0, jump_delay_mul: 1 }, ..kind("minecraft:slime", &[]) };

/// `EntityTypes.SNIFFER`.
pub const SNIFFER: Row = kind("minecraft:sniffer", &[]);

/// `EntityTypes.SNOW_GOLEM`.
/// No goal its selectors hold has a row yet: RangedAttackGoal(1, 1.25, 20, 10.0f) — whose `performRangedAttack` shoots a `Snowball`, so its row is a `shot` this table does not carry — WaterAvoidingRandomStrollGoal(2, 1.0, 1.0000001E-5f) — the third argument is the water test's probability, which `stroll_point` holds at `0.001f`, so a `Stroll` row here would take the wrong branch once in a hundred thousand draws — LookAtPlayerGoal(3) RandomLookAroundGoal(4).
/// Its target goals, which the caller's foe slice stands in for: NearestAttackableTargetGoal(1).
pub const SNOW_GOLEM: Row = kind("minecraft:snow_golem", &[]);

/// `EntityTypes.SPIDER`: `Spider.registerGoals`'s rows: the leap at 3 (`yd` 0.4f) and the wander at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(1) AvoidEntityGoal(2) Spider$SpiderAttackGoal(4) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) Spider$SpiderTargetGoal(2) Spider$SpiderTargetGoal(3).
pub const SPIDER: Row = kind("minecraft:spider", &[slot(3, JUMP | MOVE, Rule::Leap { yd: 0.4f32 }), slot(5, MOVE, Rule::Stroll { speed_modifier: 0.8, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.SQUID`.
/// No other goal its selectors hold has a row yet: Squid$SquidRandomMovementGoal(0) Squid$SquidFleeGoal(1).
pub const SQUID: Row = kind("minecraft:squid", &[]);

/// `EntityTypes.STRAY`: `AbstractSkeleton.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const STRAY: Row = kind("minecraft:stray", &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.STRIDER`.
/// No other goal its selectors hold has a row yet: PanicGoal(1) BreedGoal(2) Strider$StriderGoToLavaGoal(4) FollowParentGoal(5) RandomStrollGoal(7) LookAtPlayerGoal(8) RandomLookAroundGoal(8) LookAtPlayerGoal(9).
pub const STRIDER: Row = kind("minecraft:strider", &[]);

/// `EntityTypes.SULFUR_CUBE`.
/// No other goal its selectors hold has a row yet: AbstractCubeMob$CubeMobFloatGoal(1) AbstractCubeMob$CubeMobRandomDirectionGoal(4) AbstractCubeMob$CubeMobKeepOnJumpingGoal(5).
pub const SULFUR_CUBE: Row = kind("minecraft:sulfur_cube", &[]);

/// `EntityTypes.TADPOLE`.
/// No other goal its selectors hold has a row yet: PanicGoal(0) AvoidEntityGoal(2) AbstractFish$FishSwimGoal(4).
pub const TADPOLE: Row = kind("minecraft:tadpole", &[]);

/// `EntityTypes.TRADER_LLAMA`.
/// No other goal its selectors hold has a row yet: PanicGoal(1).
/// Its target goals, which the caller's foe slice stands in for: TraderLlama$TraderLlamaDefendWanderingTraderGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(2).
pub const TRADER_LLAMA: Row = kind("minecraft:trader_llama", &[]);

/// `EntityTypes.TROPICAL_FISH`.
/// No other goal its selectors hold has a row yet: FollowFlockLeaderGoal(5).
pub const TROPICAL_FISH: Row = kind("minecraft:tropical_fish", &[]);

/// `EntityTypes.TURTLE`.
/// No other goal its selectors hold has a row yet: Turtle$TurtlePanicGoal(0) Turtle$TurtleBreedGoal(1) Turtle$TurtleLayEggGoal(1) TemptGoal(2) Turtle$TurtleGoToWaterGoal(3) Turtle$TurtleGoHomeGoal(4) Turtle$TurtleTravelGoal(7) LookAtPlayerGoal(8) Turtle$TurtleRandomStrollGoal(9).
pub const TURTLE: Row = kind("minecraft:turtle", &[]);

/// `EntityTypes.VEX`.
/// No other goal its selectors hold has a row yet: FloatGoal(0) Vex$VexChargeAttackGoal(4) Vex$VexRandomMoveGoal(8) LookAtPlayerGoal(9) LookAtPlayerGoal(10).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) Vex$VexCopyOwnerTargetGoal(2) NearestAttackableTargetGoal(3).
pub const VEX: Row = kind("minecraft:vex", &[]);

/// `EntityTypes.VILLAGER`.
/// No goal at all to name: neither `Villager` nor `AbstractVillager` holds a `registerGoals`, so its
/// AI is a Brain's (`VillagerGoalPackages`), which no `Rule` reads.
pub const VILLAGER: Row = kind("minecraft:villager", &[]);

/// `EntityTypes.VINDICATOR`: `Vindicator.registerGoals`'s row: `Melee` at 5.
/// No other goal its selectors hold has a row yet: FloatGoal(0) AvoidEntityGoal(1) Vindicator$VindicatorBreakDoorGoal(2) AbstractIllager$RaiderOpenDoorGoal(3) Raider$HoldGroundAttackGoal(4) RandomStrollGoal(8) LookAtPlayerGoal(9) LookAtPlayerGoal(10).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) Vindicator$VindicatorJohnnyAttackGoal(4).
pub const VINDICATOR: Row = kind("minecraft:vindicator", &[slot(5, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 })]);

/// `EntityTypes.WANDERING_TRADER`: `WanderingTrader.registerGoals`'s row: `Stroll` at 8.
/// No other goal its selectors hold has a row yet: FloatGoal(0) UseItemGoal(0) UseItemGoal(0) TradeWithPlayerGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) AvoidEntityGoal(1) PanicGoal(1) LookAtTradingPlayerGoal(1) WanderingTrader$WanderToPositionGoal(2) MoveTowardsRestrictionGoal(4) InteractGoal(9) LookAtPlayerGoal(10).
pub const WANDERING_TRADER: Row = kind("minecraft:wandering_trader", &[slot(8, MOVE, Rule::Stroll { speed_modifier: 0.35, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.WARDEN`.
pub const WARDEN: Row = kind("minecraft:warden", &[]);

/// `EntityTypes.WITCH`: `Witch.registerGoals`'s row: `Stroll` at 2.
/// No other goal its selectors hold has a row yet: FloatGoal(1) RangedAttackGoal(2) LookAtPlayerGoal(3) RandomLookAroundGoal(3).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1).
/// Her chain dispatches `Raider.updateNoActionTime` — the two extra `noActionTime` land every tick,
/// in light or dark — and `Raider.aiStep @120-122` zeroes the count while her target is a player or
/// an iron golem, which no schedule here holds.
pub const WITCH: Row = kind("minecraft:witch", &[slot(2, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.WITHER`.
/// No other goal its selectors hold has a row yet: WitherBoss$WitherDoNothingGoal(0) RangedAttackGoal(2) WaterAvoidingRandomFlyingGoal(5) LookAtPlayerGoal(6) RandomLookAroundGoal(7).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2).
pub const WITHER: Row = kind("minecraft:wither", &[]);

/// `EntityTypes.WITHER_SKELETON`: `AbstractSkeleton.registerGoals`'s row: `Stroll` at 5.
/// No other goal its selectors hold has a row yet: RestrictSunGoal(2) FleeSunGoal(3) AvoidEntityGoal(3) LookAtPlayerGoal(6) RandomLookAroundGoal(6).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3).
pub const WITHER_SKELETON: Row = kind("minecraft:wither_skeleton", &[slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.WOLF`: `Wolf.registerGoals`'s rows: the leap at 4 (`yd` 0.4f), `Melee` at 5 and `Stroll` at 8.
/// No other goal its selectors hold has a row yet: FloatGoal(1) TamableAnimal$TamableAnimalPanicGoal(1) SitWhenOrderedToGoal(2) Wolf$WolfAvoidEntityGoal(3) FollowOwnerGoal(6) BreedGoal(7) BegGoal(9) LookAtPlayerGoal(10) RandomLookAroundGoal(10).
/// Its target goals, which the caller's foe slice stands in for: OwnerHurtByTargetGoal(1) OwnerHurtTargetGoal(2) HurtByTargetGoal(3) NearestAttackableTargetGoal(4) NonTameRandomTargetGoal(5) NonTameRandomTargetGoal(6) NearestAttackableTargetGoal(7) ResetUniversalAngerTargetGoal(8).
pub const WOLF: Row = kind("minecraft:wolf", &[
        slot(4, JUMP | MOVE, Rule::Leap { yd: 0.4f32 }),
        slot(5, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }),
        slot(8, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }),
    ]);

/// `EntityTypes.ZOGLIN`.
pub const ZOGLIN: Row = kind("minecraft:zoglin", &[]);

/// `EntityTypes.ZOMBIE_HORSE`: `AbstractHorse.registerGoals`'s row: `Stroll` at 6.
/// No other goal its selectors hold has a row yet: FloatGoal(0) RunAroundLikeCrazyGoal(1) AbstractHorse$MountPanicGoal(1) BreedGoal(2) TemptGoal(3) FollowParentGoal(4) LookAtPlayerGoal(7) RandomLookAroundGoal(8) RandomStandGoal(9).
pub const ZOMBIE_HORSE: Row = kind("minecraft:zombie_horse", &[slot(6, MOVE, Rule::Stroll { speed_modifier: 0.7, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.ZOMBIE_NAUTILUS`.
pub const ZOMBIE_NAUTILUS: Row = kind("minecraft:zombie_nautilus", &[]);

/// `EntityTypes.ZOMBIE_VILLAGER`: `Zombie.addBehaviourGoals`'s rows: `Melee` at 3 and `Stroll` at 7.
/// No other goal its selectors hold has a row yet: SpearUseGoal(2) Zombie$ZombieAttackTurtleEggGoal(4) MoveThroughVillageGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(5).
pub const ZOMBIE_VILLAGER: Row = kind("minecraft:zombie_villager", &[slot(3, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(7, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

/// `EntityTypes.ZOMBIFIED_PIGLIN`: `Zombie.addBehaviourGoals`'s rows: `Melee` at 3 and `Stroll` at 7.
/// No other goal its selectors hold has a row yet: SpearUseGoal(2) Zombie$ZombieAttackTurtleEggGoal(4) MoveThroughVillageGoal(6) LookAtPlayerGoal(8) RandomLookAroundGoal(8).
/// Its target goals, which the caller's foe slice stands in for: HurtByTargetGoal(1) NearestAttackableTargetGoal(2) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(3) NearestAttackableTargetGoal(5).
pub const ZOMBIFIED_PIGLIN: Row = kind("minecraft:zombified_piglin", &[slot(3, MOVE | LOOK, Rule::Melee { speed_modifier: 1.0 }), slot(7, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 })]);

pub const KINDS: [(&str, &Row); 90] = [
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
    ("minecraft:copper_golem", &COPPER_GOLEM),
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
    ("minecraft:iron_golem", &IRON_GOLEM),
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
    ("minecraft:snow_golem", &SNOW_GOLEM),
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
    ("minecraft:villager", &VILLAGER),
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
    /// `Blaze.nextHeightOffsetChangeTick`: the ticks until `customServerAiStep` draws its height
    /// offset again. A blaze's constructor starts it at `1`, which is every kind's start here — a
    /// kind whose [`Schedule::height`] is `0` never reads it.
    pub breathe: i32,
    /// The point the running goal wants walked to.
    pub wanted: Option<Vec3>,
    /// `MoveToBlockGoal.blockPos`: the cell a go-to-lava goal's ring search found, held while the
    /// goal runs and read by its `canContinueToUse` and its tick.
    goal_block: Option<BlockPos>,
    /// `MoveToBlockGoal.tryTicks`: the running goal's own count, which `shouldRecalculatePath`
    /// reads against twenty and `start` zeroes.
    try_ticks: i32,
    /// The body the melee chases, as an index into the tick's slice.
    pub target: Option<usize>,
    /// The target a `Hunt` goal's `canUse` found, held until `start` copies it to [`Mob::target`] —
    /// `NearestAttackableTargetGoal` sets its own `targetMob` in `canUse` and `mob.setTarget` in
    /// `start`, after the selector has stopped the goals it replaces.
    pending_target: Option<usize>,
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
    /// The move control's own state ([`ControlState`]); `Ground` rows leave it at default.
    pub control: ControlState,
    /// `CubeMobRandomDirectionGoal.chosenDegrees` — the direction its tick last drew, which
    /// `setDirection` copies into the control every tick it runs.
    chosen_degrees: f32,
    /// `AbstractCubeMob.wasOnGround` — the ground the last tick ended on, which the landing burst
    /// reads (`onGround() && !wasOnGround`). Written after the move, in the world's tick.
    pub was_on_ground: bool,
    /// The Mojang Brain of a kind whose AI is a behavior tree rather than goal selectors
    /// ([`crate::brain`]); `None` for every goal-selector kind.
    pub brain: Option<crate::brain::Brain>,
}

impl Mob {
    pub fn new(row: &'static Row, position: Vec3, id: i32) -> Self {
        Self {
            row, position, velocity: Vec3::default(), y_rot: 0.0, on_ground: false, horizontal_collision: false,
            speed: 0.0, forward: 0.0, sideways: 0.0, jumping: false, no_jump_delay: 0, tick_count: 0, game_time: 0, id,
            no_action_time: 0, route: Vec::new(), running: [false; SLOTS], count: [0; SLOTS], ambient: 0, breathe: 1, wanted: None, goal_block: None, try_ticks: 0, target: None, pending_target: None,
            ticks_until_next_attack: 0, last_can_use_check: 0, attack_time: -1, see_time: 0, speed_modifier: 0.0,
            control: ControlState::default(), chosen_degrees: 0.0, was_on_ground: false, brain: None,
        }
    }

    /// `Entity.makeBoundingBox`, the body's own.
    pub fn box_of(&self) -> Aabb { self.body().box_of() }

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
        let in_lava = fluid_height(world, self.box_of(), crate::FluidKind::Lava) > 0.0;
        self.ai(&[], self.row.goals, world, Senses { in_water, in_lava, foes, ..Senses::default() }, draws, &mut out);
        out.jumped = self.steer(world, draws);                       // the navigation, MoveControl, the jump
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
    /// velocity the gate left; [`Mob::tick`] goes on to the move. A [`Control::Cube`] row skips the
    /// navigation entirely — its control hops on its own clock ([`Mob::steer_cube`]).
    pub fn steer(&mut self, world: &impl World, draws: &mut (impl RandomSource + ?Sized)) -> bool {
        match self.row.control {
            Control::Ground => {
                advance(self);
                let steer = match self.route.first().copied() {
                    Some([x, y, z]) => Steer::To { at: Vec3::new(x, y, z), speed_modifier: self.speed_modifier },
                    None => Steer::Wait,
                };
                move_control(world, self, steer);                    // MoveControl.tick, JumpControl.tick
            }
            Control::Cube { jump_delay_mul, .. } => self.steer_cube(draws, jump_delay_mul),
            Control::Ghast => self.steer_ghast(world, draws),
        }
        jump_gate(world, self)                                       // LivingEntity.aiStep: the jump
    }

    /// `CubeMobMoveControl.tick`: turn at most 90° toward the direction the goals chose, and hop on
    /// the control's own clock — on the ground `jumpDelay` counts down and, at zero, draws the next
    /// delay (`getJumpDelay`, MagmaCube's four times), requests the jump and plays the jump sound.
    /// A wanted position means nothing here: the cube's goals write the control's direction and
    /// speed modifier instead, so no route is advanced.
    fn steer_cube(&mut self, draws: &mut (impl RandomSource + ?Sized), jump_delay_mul: i32) {
        self.jumping = false;                                        // JumpControl.tick cleared last tick's request
        self.y_rot = rotlerp(self.y_rot, self.control.yrot, 90.0);
        if self.control.operation != Operation::MoveTo { self.forward = 0.0; return; }   // setZza(0)
        self.control.operation = Operation::Wait;
        let speed = (self.speed_modifier * self.row.speed) as f32;
        if self.on_ground {
            self.speed = speed;
            self.forward = speed;                                    // Mob.setSpeed writes zza with the speed
            let old = self.control.jump_delay;
            self.control.jump_delay = old - 1;
            if old > 0 {
                self.sideways = 0.0;
                self.forward = 0.0;
                self.speed = 0.0;
            } else {
                self.control.jump_delay = (draws.next_int(20) + 10) * jump_delay_mul;
                if self.control.aggressive { self.control.jump_delay /= 3; }
                self.jumping = true;
                draws.next_float();                                  // the jump sound's getSoundPitch
                draws.next_float();
            }
        } else {
            self.speed = speed;
            self.forward = speed;
        }
    }

    /// `GhastMoveControl.tick`: on `Operation::MoveTo`, the `floatDuration` clock counts down; at
    /// zero it draws `nextInt(5) + 2` for the next duration and pushes the velocity along the
    /// direction to the control's own wanted position, scaled by `FLYING_SPEED * 5.0 / 3.0`
    /// (`0.06 * 5/3 = 0.1`). `canReach` (the ghast's `careful` is false) walks the cells the moved
    /// box intersects between the body and the target and refuses only a cell whose collision
    /// shape the moving box meets; on refusal the operation falls back to `WAIT`.
    fn steer_ghast(&mut self, world: &impl World, draws: &mut (impl RandomSource + ?Sized)) {
        if self.control.operation != Operation::MoveTo { return; }
        let old = self.control.float_duration;
        self.control.float_duration = old - 1;
        if old > 0 { return; }
        self.control.float_duration = old - 1 + (draws.next_int(5) + 2);
        let Some(wanted) = self.control.wanted else {
            self.control.operation = Operation::Wait;
            return;
        };
        let dir = Vec3::new(wanted.x - self.position.x, wanted.y - self.position.y, wanted.z - self.position.z);
        if dir.length_sqr() < 1.0e-7 {
            self.control.operation = Operation::Wait;
            return;
        }
        if ghast_can_reach(world, self, dir) {
            // FLYING_SPEED 0.06 * 5.0 / 3.0 = 0.1
            self.velocity = self.velocity.plus(dir.normalize().scale(0.06 * 5.0 / 3.0));
        } else {
            self.control.operation = Operation::Wait;
        }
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

/// LivingEntity's construction draws: the entity random's two `nextLong`s (the insecure UUID)
/// and then the initial `yRot = random.nextFloat() * (2π)`. Everything else about the spawn is
/// overwritten by `snapTo`, but `yHeadRot` keeps this value and a [`Control::Cube`] move control
/// derives its direction from it, so the judge path must replay the draws.
pub fn construction_yaw(r: &mut math::JavaRandom) -> f32 {
    r.next_long();
    r.next_long();
    r.next_float() * 6.2831855f32
}

/// `CubeMobMoveControl`'s construction: `yRot = 180.0f * mob.getYRot() / π` — the mob's
/// construction yaw converted to degrees, which becomes the direction the cube first faces.
/// Written as two statements: fusing the multiply and divide changes the f32 rounding.
pub fn cube_control_yrot(yaw: f32) -> f32 {
    let degrees = 180.0f32 * yaw;
    degrees / 3.1415927f32
}

/// What a goal draws: the gate in its `canUse`, what its `start` takes, and what holds it running.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    /// `FloatGoal`: held while the body is in water past `getFluidJumpThreshold`; its tick, every
    /// tick, asks the jump on `nextFloat() < 0.8f`.
    Float,
    /// A goal whose `canUse` is one draw against its own bound and whose `start` is a gap: a sheep's
    /// `EatBlockGoal` (`nextInt(adjustedTickDelay(isBaby ? 50 : 1000))`, then the cell at the feet or
    /// under them for grass) and an enderman's `EndermanTakeBlockGoal`
    /// (`nextInt(adjustedTickDelay(20))`, then the cell it carries). Both eat or carry a block — a
    /// world edit no `Row` holds — so the draw is read and nothing starts; the bound is the jar's own
    /// number, halved where `Goal.reducedTickDelay` halves it.
    Gate { bound: i32 },
    /// `WaterAvoidingRandomStrollGoal`: a hundred ticks of no action close it, then one draw in
    /// `reduced(interval)`, then the point ([`stroll_point`]) `xz` out and `y` up or down. `start`
    /// walks there at `speed_modifier`; held while the route lasts.
    Stroll { speed_modifier: f64, interval: i32, xz: i32, y: i32 },
    /// `RandomStrollGoal` proper — the strider's stroll, not the water-avoiding subclass
    /// [`Rule::Stroll`] models: the same no-action gate and `reduced(interval)` draw, but
    /// `getPosition` is `DefaultRandomPos.getPos(mob, xz, y)` — the ten direction draws of
    /// [`random_pos`] with no land roll and no water branch.
    StrollDefault { speed_modifier: f64, interval: i32, xz: i32, y: i32 },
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
    /// `40 + nextInt(40)` look ticks, spent one an AI turn (`requiresUpdateEveryTick` is false, so
    /// off the parity `Mob.serverAiStep` does not ask its `tick`).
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
    /// `StriderGoToLavaGoal` over `MoveToBlockGoal` (search range 8, vertical 2): not in lava, then
    /// the base's wait — `nextStartTick` counts down one per selector turn and, spent, redraws
    /// `reducedTickDelay(200 + nextInt(200))` — then `findNearestBlock`'s ring ([`find_lava`]): the
    /// y zigzag {−1, 0, −2, +1, −3} about the body's cell and, inside each y, the square ring of
    /// radius 0..8 in the jar's zigzag order, first cell that is lava with a pathfindable cell above.
    /// The search draws nothing. `start` strokes to the block's above-centre and spends
    /// `maxStayTicks = nextInt(nextInt(1200) + 1200) + 1200` — two draws whose value the strider's
    /// own `canContinueToUse` never reads. Running, it holds MOVE|JUMP and ticks every tick
    /// (`requiresUpdateEveryTick`), re-stroking every twenty `tryTicks`;
    /// `canContinueToUse` is `!isInLava && isValidTarget`, no super call.
    GoToLava { speed_modifier: f64 },
    /// `FleeSunGoal`: no target, bright outside, on fire, sky over the head and no helmet — then
    /// `getHidePos` walks ten candidate cells, each three draws (`nextInt(20)`, `nextInt(6)`,
    /// `nextInt(20)` offset from the body's cell), keeping the first that hides from the sky and
    /// scores under `0.0` on `getWalkTargetValue`. `PathfinderMob.getWalkTargetValue` is `0.0` for
    /// every kind here, so no candidate scores under it and the search always spends all thirty
    /// draws and finds nothing; a kind that overrides the value is a field away.
    FleeSun { speed_modifier: f64 },
    /// `CubeMobFloatGoal`: in water or lava (the move control is the row's own, always a cube's).
    /// Its tick asks the jump on `nextFloat() < 0.8f` and sets the wanted movement to 1.2.
    /// `requiresUpdateEveryTick`, so it ticks every tick, and `canContinueToUse` defaults to
    /// `canUse`.
    CubeFloat,
    /// `CubeMobRandomDirectionGoal`: no target and ground or a fluid (levitation needs an effect,
    /// which the law's bodies do not carry). Its tick counts `nextRandomizeTime` down and on zero
    /// redraws `adjustedTickDelay(40 + nextInt(60))` and `chosenDegrees = nextInt(360)`, then sets
    /// the control's direction every tick it runs. Not `requiresUpdateEveryTick`, so it ticks on
    /// the AI's parity only; `canContinueToUse` defaults to `canUse`.
    CubeDirection,
    /// `CubeMobKeepOnJumpingGoal`: `canUse` is `!isPassenger` — always true for a body the law
    /// carries, which holds no vehicle state. Its tick sets the wanted movement to 1.0. Not
    /// `requiresUpdateEveryTick`; `canContinueToUse` defaults to `canUse`.
    KeepJumping,
    /// `Ghast.RandomFloatAroundGoal`: `canUse` when the move control has no wanted position, or
    /// the wanted is under 1 or over 3600 squared away. `start` draws
    /// `getSuitableFlyToPosition` — up to 64 `chooseRandomPosition` (three `nextFloat`s each,
    /// `(nextFloat()*2-1)*16` an axis from the body's position), the first accepted (the ghast's
    /// `distanceToBlocks` is 0, so `isGoodTarget` accepts all) — then the heightmap adjustment
    /// (`MOTION_BLOCKING` at the candidate's column below the candidate's y mirrors the y around
    /// the body's), then `setWantedPosition(x, y, z, 1.0)`. `canContinueToUse` is false: the goal
    /// holds for one selector tick only.
    GhastFloat,
    /// `Ghast.GhastLookGoal`: `canUse` is always true, `requiresUpdateEveryTick` is true, and
    /// `tick` calls `Ghast.faceMovementDirection` — with no target, `setYRot(-(float)atan2(vx,
    /// vz) * 57.295776f)` from the current velocity; with a target within 4096 squared, it faces
    /// the target instead. Flag: LOOK.
    GhastLook,
}

/// A kind's schedule: `getAmbientSoundInterval` (`Mob` 80, `Animal` 120), what its ambient sound
/// spends, whether it burns in daylight (`EntityTypeTags.BURN_IN_DAYLIGHT`, `Mob.aiStep`'s
/// `burnUndead`), its `customServerAiStep`'s height offset if it has one ([`Schedule::height`]), and
/// its two selectors in the order `registerGoals` added them.
/// `GoalSelector.availableGoals` is a `LinkedHashSet`, so the walk is insertion order and a priority
/// only decides who may replace whom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Schedule {
    pub ambient: i32,
    pub voice: Voice,
    pub burns: bool,
    /// `Blaze.customServerAiStep`'s height offset: the count `nextHeightOffsetChangeTick` is reset to
    /// ([`crate::world_entities::BLAZE_HOVER_PERIOD`], `bipush 100` @18), and one `triangle(0.5, 6.891)`
    /// — two `nextDouble`s, since `triangle` is `center + spread * (nextDouble() - nextDouble())`
    /// (`RandomSource.triangle @0-17`) — when it comes round (@23-40: `ldc2_w 0.5d`, `ldc2_w 6.891d`,
    /// `triangle`, `d2f`). The jar's field starts at `0` (no initializer), so the first tick's
    /// decrement goes negative and draws; the law starts its count at `1`, which draws on the first
    /// tick the same way — the streams are identical from the first tick on. `0` is a kind with no
    /// such step. The offset is a flyer's height, which no `Row` carries: the draws are read and the
    /// value dropped, through [`crate::world_entities::blaze_hover`].
    pub height: i32,
    /// The `nextFloat()` draws a kind's own `aiStep()` makes after `baseTick`'s ambient gate and
    /// before `super.aiStep()` reaches `serverAiStep`'s goal selector — `Witch.aiStep`'s four potion
    /// rolls (`< 0.15f` water breathing, `< 0.15f` fire resistance, `< 0.05f` healing, `< 0.5f`
    /// swiftness) and its rare `nextFloat() < 7.5E-4f` particle broadcast. Each roll's condition is
    /// evaluated after the draw, so on a body meeting none of them all five still spend; a body that
    /// does meet one stops the chain early, which a count cannot express — the count is the lone
    /// body's word.
    pub ai_step_draws: u8,
    pub targets: &'static [Slot],
    pub goals: &'static [Slot],
}

/// `Mob.baseTick`'s ambient hit, `resetAmbientSoundTime()` then `playAmbientSound()`: the gate is one
/// `nextInt(1000)` on every tick, and what the hit spends past the reset is the kind's own
/// `playAmbientSound` → `makeSound(getAmbientSound())` → `playSound(..., getVoicePitch())`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Voice {
    /// `getAmbientSound` is `Mob`'s own: null. `Creeper` never overrides it, and neither does a
    /// cube mob (`Slime`, `MagmaCube`), so its hit plays nothing and draws nothing —
    /// `makeSound(null)` returns before the pitch.
    Silent,
    /// One event whatever the body's state (`Sheep`'s bleat, `Blaze`'s, `EnderMan`'s scream or
    /// ambient, `Zombie`'s, `Skeleton`'s): the hit is `LivingEntity.getVoicePitch`'s two
    /// `nextFloat`s, `(f - f) * 0.2f + 1.0f`.
    Plain,
    /// `Wolf.getAmbientSound`: a growl while angry, and otherwise one `nextInt(3)` that picks among
    /// the whine, the pant and the ambient — then the same two-floats pitch. A wolf nothing has hurt
    /// is not angry (the anger is a hurt's, which a lone body's tick does not carry), so the hit is
    /// one `nextInt(3)` and two `nextFloat`s.
    Wolf,
}

pub const fn slot(priority: u8, flags: u8, rule: Rule) -> Slot { Slot { priority, flags, rule } }

impl Schedule {
    /// `Mob.aiStep`'s `burnUndead` after the move: `isSunBurnTick` reads the brightness first
    /// (`getLightLevelDependentMagicValue() > 0.5f`), spends one `nextFloat` on
    /// `nextFloat() * 30.0f < (f - 0.4f) * 2.0f`, and asks the sky only after that — so a body under
    /// a pool's shallows draws the roll and never lights. True is `burnUndead`'s
    /// `igniteForSeconds(8.0f)`: the body catches [`SUN_FIRE_TICKS`] of fire, which the world burns
    /// it with (`Entity.baseTick`). A filled helmet slot never reaches that line (it spends two draws
    /// on the helmet instead), and equipment is not a row the law carries.
    pub fn burn<R: RandomSource + ?Sized>(&self, day: (bool, bool), r: &mut R) -> bool {
        let (bright, sees_sky) = day;
        if !self.burns || !bright { return false }
        let f = 1.0f32;
        r.next_float() * 30.0 < (f - 0.4) * 2.0 && sees_sky
    }
}

/// `getLightLevelDependentMagicValue` of a full sky's `1.0f` less its falloff, `f / (4.0f - 3.0f * f)`,
/// passes `0.5f` at a light level of thirteen — `12` sits exactly on it and does not pass.
pub const DAYLIGHT: i32 = 13;

/// The sky's level over a cell, walked from the top of the world down: the brightness the sky's own
/// level still leaves (`getMaxLocalRawBrightness`, fifteen and each cell of a fluid one less —
/// `getLightDampening`). Air costs the sky nothing, any other cell is the roof that ends it at `0`,
/// and the closure that lights a shadow from its rim is what this does not carry. A daylight
/// detector reads it as `Level.getBrightness(SKY, pos)`.
pub fn sky_level(world: &impl World, eye: BlockPos, top: i32) -> u8 {
    let mut level = crate::light::MAX;
    for y in eye[1] + 1..=top {
        let block = world.fluid_block([eye[0], y, eye[2]]);
        if block.air { continue }
        if block.fluid.kind == crate::FluidKind::Empty { return 0 }
        level = level.saturating_sub(1);
    }
    level
}

/// `isSunBurnTick`'s two questions of [`sky_level`]: the brightness, and `canSeeSky` — the sight the
/// ignite also needs, a column that took nothing.
pub fn daylight(world: &impl World, eye: BlockPos, top: i32) -> (bool, bool) {
    let level = sky_level(world, eye, top);
    (i32::from(level) >= DAYLIGHT, level == crate::light::MAX)
}

/// `LevelReader.getLightLevelDependentMagicValue` `@0-36`, which `Entity.getLightLevelDependentMagicValue`
/// `@0-42` asks at the eye cell: the raw brightness over fifteen, `f`, turned by `f / (4.0f - 3.0f * f)`
/// and lerped from the dimension's ambient light to one — the jar pushes `ambientLight`, `f3`, `1.0f`
/// into `Mth.lerp`, and `Mth.lerp(a, b, c)` reads `b + a * (c - b)`, so the value is
/// `f3 + ambient * (1.0f - f3)`. The brightness is `getMaxLocalRawBrightness`: `LevelLightEngine.getRawBrightness`
/// answers `max(block light, sky light - sky darken)`, and the law carries no block light, so the
/// caller passes the sky's own level at the cell less the darken, floored at zero. `Monster.updateNoActionTime`
/// `@0-22` reads the value against `0.5f`; with no ambient light that is a brightness of thirteen
/// ([`DAYLIGHT`]), twelve sitting exactly on it and not passing.
pub fn light_magic_value(brightness: i32, ambient_light: f32) -> f32 {
    let f = brightness as f32 / 15.0f32;
    let f3 = f / (4.0f32 - 3.0f32 * f);
    f3 + ambient_light * (1.0f32 - f3)
}

/// `Entity.igniteForSeconds(8.0f)` as `igniteForTicks(Mth.floor(8.0f * 20.0f))` spells it: the fire
/// a kind tagged `BURN_IN_DAYLIGHT` catches in the sun. Lava's `igniteForSeconds(15.0f)` is 300.
pub const SUN_FIRE_TICKS: i32 = 160;

/// `Entity.lavaIgnite`'s `igniteForSeconds(15.0f)`, which every lava cell a body is inside writes.
pub const LAVA_FIRE_TICKS: i32 = 300;

/// `AbstractCow.registerGoals`: float 0, stroll 5, look 6, look around 7. `Pig.registerGoals` holds
/// the same four one priority on (0, 6, 7, 8), which replaces nobody differently. Panic, breed,
/// tempt and follow-parent draw nothing until a hurt, a partner, a held food or a parent holds them,
/// and the law's bodies have none of the four.
pub const GRAZER: Schedule = Schedule { ambient: 120, voice: Voice::Plain, burns: false, height: 0, ai_step_draws: 0, targets: &[], goals: &[
    slot(0, JUMP, Rule::Float),
    slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }),
    slot(6, LOOK, Rule::Look { range: 6.0 }),
    slot(7, MOVE | LOOK, Rule::LookAround),
]};

/// `Zombie.registerGoals` then `addBehaviourGoals`: the turtle egg 4, look 8, look around 8, then the
/// attack 2 and the village walk 6 (no draw before a target or a village) and the stroll 7. Its
/// targets: hurt-by 1 (no draw), then players 2, villagers 3, golems 3 and baby turtles 5.
pub const ZOMBIE_SCHEDULE: Schedule = Schedule { ambient: 80, voice: Voice::Plain, burns: true, height: 0, ai_step_draws: 0,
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

/// `AbstractSkeleton.registerGoals`: restrict-sun 2 (no draw — it sets the navigation's avoid-sun
/// flag, which the law does not carry), flee-sun 3 and avoid-wolf 3 (no draw before a fire or a
/// wolf), the stroll 5, look 6, look around 6; the bow goal `reassessWeaponGoal` adds draws
/// nothing without a target. Its targets: hurt-by 1, then players 2, golems 3 and baby turtles 3.
pub const SKELETON_SCHEDULE: Schedule = Schedule { ambient: 80, voice: Voice::Plain, burns: true, height: 0, ai_step_draws: 0,
    targets: &[
        slot(2, TARGET, Rule::Hunt { player: true }),
        slot(3, TARGET, Rule::Hunt { player: false }),
        slot(3, TARGET, Rule::Hunt { player: false }),
    ],
    goals: &[
        slot(3, MOVE, Rule::FleeSun { speed_modifier: 1.0 }),
        slot(5, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }),
        slot(6, LOOK, Rule::Look { range: 8.0 }),
        slot(6, MOVE | LOOK, Rule::LookAround),
    ],
};

/// `Attributes.ARMOR` for a mob the law plays: a zombie's `2.0`, every other kind's default `0.0`.
pub fn armor(kind: &str) -> f32 {
    match kind.strip_prefix("minecraft:").unwrap_or(kind) {
        "zombie" | "husk" | "drowned" | "zombie_villager" => 2.0,
        _ => 0.0,
    }
}

/// `CombatRules.getDamageAfterAbsorb` with no toughness a row, on [`armor`]'s value: a lava cell's
/// `4.0f` lands as `3.936f` on a zombie and a fire tick's `1.0f` as `0.94f`.
pub fn absorb(amount: f32, armor: f32) -> f32 {
    let cover = crate::math::clamp_f32(armor - amount / 2.0f32, armor * 0.2f32, 20.0f32);
    (amount * (1.0f32 - cover / 25.0f32)).max(0.0)
}

/// `Sheep.registerGoals`: float 0, the graze 5, the stroll 6, look 7 (six), look around 8. Panic 1,
/// breed 2, tempt 3 and follow-parent 4 draw nothing at a lone sheep on stone (a hurt, a partner, a
/// held wheat or a parent, none of which the law's bodies have), so the row is `&[]` and this list is
/// the whole of its draws. The graze is the one goal a sheep holds that a cow does not, and it is the
/// whole of the extra draw a sheep's idle turn spends: four, where a cow's spends three.
pub const SHEEP_SCHEDULE: Schedule = Schedule { ambient: 120, voice: Voice::Plain, burns: false, height: 0, ai_step_draws: 0, targets: &[], goals: &[
    slot(0, JUMP, Rule::Float),
    slot(5, MOVE | LOOK | JUMP, Rule::Gate { bound: 1000 }),
    slot(6, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }),
    slot(7, LOOK, Rule::Look { range: 6.0 }),
    slot(8, MOVE | LOOK, Rule::LookAround),
]};

/// The villager's row of cadences. Its AI is not goal selectors at all — `registerGoals` holds
/// none — but a Brain ([`crate::brain`]), which ticks every tick rather than on the selector
/// parity; the schedule carries only what `Mob.baseTick` and the tick chain still own: the
/// ambient interval (`Mob.getAmbientSoundInterval`'s 80; no villager override), the voice
/// (`Villager.getAmbientSound` is `VILLAGER_AMBIENT` while neither sleeping nor trading, so a hit
/// spends `getVoicePitch`'s two floats), no burn, no height step, no `aiStep` draws.
pub const VILLAGER_SCHEDULE: Schedule = Schedule {
    ambient: 80,
    voice: Voice::Plain,
    burns: false,
    height: 0,
    ai_step_draws: 0,
    targets: &[],
    goals: &[],
};

/// `Strider.registerGoals`: no float — a strider walks on lava rather than swimming — panic 1
/// (1.65), breed 2, tempt 3 (1.4), the go-to-lava 4, follow-parent 5, the stroll 7 (interval 60,
/// so the draw's bound is `reduced(60)` = 30, and plain [`Rule::StrollDefault`], not the
/// water-avoiding subclass), look-at-player 8 (eight), look-around 8, look-at-strider 9 (eight).
/// The panic, breed, tempt and follow-parent goals are no slots: they draw nothing without a
/// hurt, a partner, food in a player's hand or a parent, which a lone strider on a pool does not
/// have. The look-at-strider's target search reads the law's player distance like every [`Rule::Look`]
/// — no scenario holds a second strider for it to find. The ambient is `Animal`'s 120, plain voice.
pub const STRIDER_SCHEDULE: Schedule = Schedule { ambient: 120, voice: Voice::Plain, burns: false, height: 0, ai_step_draws: 0,
    targets: &[],
    goals: &[
        slot(4, MOVE | JUMP, Rule::GoToLava { speed_modifier: 1.0 }),
        slot(7, MOVE, Rule::StrollDefault { speed_modifier: 1.0, interval: 60, xz: 10, y: 7 }),
        slot(8, LOOK, Rule::Look { range: 8.0 }),
        slot(8, MOVE | LOOK, Rule::LookAround),
        slot(9, LOOK, Rule::Look { range: 8.0 }),
    ],
};

/// `Wolf.registerGoals`: float 1, the leap 4 (`yd` 0.4f), the melee 5, the stroll 8, look 10 (eight),
/// look around 10; the sit, the avoid-llama, the follow-owner, the breed and the beg draw nothing
/// without an owner, a llama, a partner or a held bone. Its targets: owner-hurt-by 1, owner-hurt 2,
/// hurt-by 3 (none of them draws without an owner or a hurt), players 4, animals 5, turtles 6,
/// skeletons 7 (one draw in `reduced(10)` each) and the anger reset 8 (no draw), which is four draws
/// a turn — seven with the stroll's and the two looks'. The melee at 5 is no slot, for
/// [`CREEPER_SCHEDULE`]'s reason.
pub const WOLF_SCHEDULE: Schedule = Schedule { ambient: 120, voice: Voice::Wolf, burns: false, height: 0, ai_step_draws: 0,
    targets: &[
        slot(4, TARGET, Rule::Hunt { player: true }),
        slot(5, TARGET, Rule::Hunt { player: false }),
        slot(6, TARGET, Rule::Hunt { player: false }),
        slot(7, TARGET, Rule::Hunt { player: false }),
    ],
    goals: &[
        slot(1, JUMP, Rule::Float),
        slot(4, JUMP | MOVE, Rule::Leap { yd: 0.4f32 }),
        slot(8, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }),
        slot(10, LOOK, Rule::Look { range: 8.0 }),
        slot(10, MOVE | LOOK, Rule::LookAround),
    ],
};

/// `Creeper.registerGoals`: float 1, swell 2 (nothing swells without a fuse lit), the two avoids 3
/// (an ocelot and a cat), the melee 4, the stroll 5 (0.8), look 6 (eight), look around 6; its targets
/// are players 1 (one draw in `reduced(10)`) and hurt-by 2 (no draw). Four draws a turn.
///
/// The melee is not a slot here: `MeleeAttackGoal.canUse` draws nothing (its two draws are in `tick`,
/// and a goal that never starts never ticks), while `Rule::Melee` stands in for a *target* goal the
/// law has no row of — which the target selector's `Hunt` is here. A schedule with both would draw
/// twice for one goal. Named, not doubled.
pub const CREEPER_SCHEDULE: Schedule = Schedule { ambient: 80, voice: Voice::Silent, burns: false, height: 0, ai_step_draws: 0,
    targets: &[slot(1, TARGET, Rule::Hunt { player: true })],
    goals: &[
        slot(1, JUMP, Rule::Float),
        slot(5, MOVE, Rule::Stroll { speed_modifier: 0.8, interval: 120, xz: 10, y: 7 }),
        slot(6, LOOK, Rule::Look { range: 8.0 }),
        slot(6, MOVE | LOOK, Rule::LookAround),
    ],
};

/// `EnderMan.registerGoals`: float 0, the freeze-when-looked-at 1 (a player's stare, which the law has
/// no look control for), the melee 2, the stroll 7, look 8 (eight), look around 8, the block it puts
/// back 10 (nothing carried: no draw) and the block it takes 11 (one draw in `reduced(20)`); its
/// targets are the look-for-player 1 (no draw), hurt-by 2 (no draw), endermites 3 (one draw in
/// `reduced(10)`) and the anger reset 4 (no draw). Five draws a turn. The melee at 2 is no slot, for
/// [`CREEPER_SCHEDULE`]'s reason.
pub const ENDERMAN_SCHEDULE: Schedule = Schedule { ambient: 80, voice: Voice::Plain, burns: false, height: 0, ai_step_draws: 0,
    targets: &[slot(3, TARGET, Rule::Hunt { player: false })],
    goals: &[
        slot(0, JUMP, Rule::Float),
        slot(7, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }),
        slot(8, LOOK, Rule::Look { range: 8.0 }),
        slot(8, MOVE | LOOK, Rule::LookAround),
        slot(11, MOVE, Rule::Gate { bound: 20 }),
    ],
};

/// `Blaze.registerGoals`: the attack 4 (a target, which the caller's foe slice stands in for), the
/// restriction walk 5 (no restriction), the stroll 7 (`WaterAvoidingRandomStrollGoal(this, 1.0, 0.0f)`
/// — the water test's probability is zero, so the float is drawn and `LandRandomPos` always taken),
/// look 8 (eight), look around 8; its targets: hurt-by 1 (no draw) and players 2 (one draw in
/// `reduced(10)`). Four draws a turn, and `height`'s two doubles on the tick that count comes round —
/// the first tick, and every hundredth after.
pub const BLAZE_SCHEDULE: Schedule = Schedule { ambient: 80, voice: Voice::Plain, burns: false, height: crate::world_entities::BLAZE_HOVER_PERIOD, ai_step_draws: 0,
    targets: &[slot(2, TARGET, Rule::Hunt { player: true })],
    goals: &[
        slot(7, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }),
        slot(8, LOOK, Rule::Look { range: 8.0 }),
        slot(8, MOVE | LOOK, Rule::LookAround),
    ],
};

/// `Witch.registerGoals` over `Raider.registerGoals` over `PatrollingMonster.registerGoals`:
/// float 1, the ranged attack 2 (no draw without a target), the stroll 2, look 3 (eight), look
/// around 3; the raid goals (banner 1, pathfind 3, village walk 4, celebration 5) and the long
/// patrol 4 draw nothing without a raid, a village or a patrol. Its targets: hurt-by 1 (no draw),
/// the heal-raiders 2 (`nextBoolean()` against a cooldown, then no raid), the attack-players 3
/// (one draw in `reduced(10)`).
pub const WITCH_SCHEDULE: Schedule = Schedule { ambient: 80, voice: Voice::Plain, burns: false, height: 0, ai_step_draws: 5,
    targets: &[
        slot(2, TARGET, Rule::Gate { bound: 2 }),
        slot(3, TARGET, Rule::Hunt { player: true }),
    ],
    goals: &[
        slot(1, JUMP, Rule::Float),
        slot(2, MOVE, Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }),
        slot(3, LOOK, Rule::Look { range: 8.0 }),
        slot(3, MOVE | LOOK, Rule::LookAround),
    ],
};

/// `IronGolem.registerGoals`: the melee 1 and walk-to-target 2 (no draw without a target), the
/// walk-home 2 (`MoveBackToVillageGoal.canUse` falls through to `RandomStrollGoal.canUse`'s one
/// draw in `reduced(120)` when not in a village), the village stroll 4 (the same `RandomStrollGoal`
/// draw; `getPosition`'s village search is not reached on a failed roll), the offer-flower 5 (one
/// raw `nextInt(8000)` in daylight — `Rule::Gate` halves its bound, so the row carries `16000`,
/// which `reduced` halves back to the jar's `8000`), look 7 (eight), look around 8. Its targets:
/// defend-village 1, hurt-by 2 (no draw), players 3 and monsters 3 (one draw in `reduced(10)`
/// each), anger reset 4 (no draw).
pub const IRON_GOLEM_SCHEDULE: Schedule = Schedule { ambient: 80, voice: Voice::Plain, burns: false, height: 0, ai_step_draws: 0,
    targets: &[
        slot(3, TARGET, Rule::Hunt { player: true }),
        slot(3, TARGET, Rule::Hunt { player: false }),
    ],
    goals: &[
        slot(2, MOVE, Rule::Gate { bound: 120 }),
        slot(4, MOVE, Rule::Gate { bound: 120 }),
        slot(5, LOOK, Rule::Gate { bound: 16000 }),
        slot(7, LOOK, Rule::Look { range: 8.0 }),
        slot(8, MOVE | LOOK, Rule::LookAround),
    ],
};

/// `AbstractCubeMob.registerGoals`: the float 1, the random direction 4, the keep-jumping 5, in
/// that insertion order. `Slime.addBehaviourGoals` and `MagmaCube.addBehaviourGoals` each add the
/// attack 2 — named, not landed: it needs a target, and what it does to one is
/// `AbstractCubeMob.dealDamage` on contact, which the law's bodies do not carry. The targets (both
/// kinds): players 1 and golems 3, one draw in `reduced(10)` each. On a falling body (not on
/// ground, not in a fluid) only the two target draws and the ambient gate spend — the direction
/// goal's `canUse` asks for ground or a fluid first.
pub const SLIME_SCHEDULE: Schedule = Schedule { ambient: 80, voice: Voice::Silent, burns: false, height: 0, ai_step_draws: 0,
    targets: &[
        slot(1, TARGET, Rule::Hunt { player: true }),
        slot(3, TARGET, Rule::Hunt { player: false }),
    ],
    goals: &[
        slot(1, JUMP | MOVE, Rule::CubeFloat),
        slot(4, LOOK, Rule::CubeDirection),
        slot(5, JUMP | MOVE, Rule::KeepJumping),
    ],
};

/// `Ghast.registerGoals`: the random float 5, the look 7 (always true, no draw), the shoot 7 (no
/// draw without a target); its target: players 1 (one draw in `reduced(10)`). The float's `start`
/// draws the three `nextFloat`s of `chooseRandomPosition`.
pub const GHAST_SCHEDULE: Schedule = Schedule { ambient: 80, voice: Voice::Plain, burns: false, height: 0, ai_step_draws: 0,
    targets: &[slot(1, TARGET, Rule::Hunt { player: true })],
    goals: &[
        slot(5, MOVE, Rule::GhastFloat),
        slot(7, LOOK, Rule::GhastLook),
    ],
};

/// `Phantom.registerGoals`: the attack strategy 1, the sweep 2, the circle 3; its target: the attack
/// player 1. On a body with no target and no anchor, the circle goal's `canUse` draws the anchor
/// search.
pub const PHANTOM_SCHEDULE: Schedule = Schedule { ambient: 80, voice: Voice::Plain, burns: false, height: 0, ai_step_draws: 0,
    targets: &[slot(1, TARGET, Rule::Hunt { player: true })],
    goals: &[],
};

/// The kinds whose schedule is read from the jar and measured against nature, by `EntityTypes` name.
pub fn schedule(kind: &str) -> Option<&'static Schedule> {
    let kind = kind.strip_prefix("minecraft:").unwrap_or(kind);
    match kind {
        "cow" | "pig" => Some(&GRAZER),
        "chicken" => Some(&GRAZER),
        "zombie" => Some(&ZOMBIE_SCHEDULE),
        "skeleton" => Some(&SKELETON_SCHEDULE),
        "sheep" => Some(&SHEEP_SCHEDULE),
        "wolf" => Some(&WOLF_SCHEDULE),
        "creeper" => Some(&CREEPER_SCHEDULE),
        "enderman" => Some(&ENDERMAN_SCHEDULE),
        "blaze" => Some(&BLAZE_SCHEDULE),
        "witch" => Some(&WITCH_SCHEDULE),
        "iron_golem" => Some(&IRON_GOLEM_SCHEDULE),
        "slime" | "magma_cube" => Some(&SLIME_SCHEDULE),
        "ghast" => Some(&GHAST_SCHEDULE),
        "phantom" => Some(&PHANTOM_SCHEDULE),
        "villager" => Some(&VILLAGER_SCHEDULE),
        "strider" => Some(&STRIDER_SCHEDULE),
        _ => None,
    }
}

/// What a body's AI reads of the world on a tick, taken before its move.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Senses<'a> {
    /// `Entity.isInWater`.
    pub in_water: bool,
    /// `Entity.isInLava`.
    pub in_lava: bool,
    /// `FloatGoal.canUse`: in water past `getFluidJumpThreshold`.
    pub floats: bool,
    /// The squared distance to the world's player, if it has one.
    pub player: Option<f64>,
    /// The index of the player in [`Senses::foes`], when the player is among them.
    pub player_at: Option<usize>,
    /// Whether the schedule has a target selector. When false ([`Mob::tick`]'s path), a goal that
    /// reads the target falls back to the nearest body — the caller's foe slice stands in for the
    /// target selector the path does not run.
    pub has_target_selector: bool,
    /// `LivingEntity.isOnFire` — `Entity.remainingFireTicks > 0`, read before the move.
    pub on_fire: bool,
    /// `Level.isBrightOutside()` and `Level.canSeeSky(blockPosition())` at the body's eye:
    /// the day the sky leaves and the column the sky reaches.
    pub sky: (bool, bool),
    /// `Entity.getLightLevelDependentMagicValue` at the body's eye cell, before the kind's own
    /// override ([`Row::light_magic`]): the level's answer ([`light_magic_value`]) over the sky's
    /// level at the eye less the sky's darken — block light is not modeled, no scenario source
    /// lights a cell the sky does not reach. `Monster.updateNoActionTime` reads it against `0.5f`.
    pub light: f32,
    /// The bodies `Sensing` holds, which a melee, a leap or a shot spends its target on.
    pub foes: &'a [Body],
}

/// The goals a body can hold: a selector's slots, the target selector's first. Nine, because a wolf
/// holds four target slots and five that draw — `Zombie`'s four and three are the next widest.
pub const SLOTS: usize = 9;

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
        // (`PathNavigation.isStableDestination` = `BlockStateBase.isSolidRender`, the state's
        // `canOcclude && isShapeFullBlock(getOcclusionShape)`). The law's `Block` carries the jar's
        // `isSuffocating` instead (`blocksMotion && isCollisionShapeFullBlock`, `Properties.isSuffocating`'s
        // default), which is the same bit on every cell but the full cubes that do not occlude:
        // `slime_block` (and `ice`) take `.noOcclusion()` and never `.isSuffocating(never)`, so
        // nature refuses a stroll onto them while the law's bit says solid. `slime` is the row the
        // law holds for one of the two; packed ice (0.98) and blue ice (0.989) occlude and are
        // stable destinations, which is the parting this closes. An `ice` stroll would still be
        // asked wrong: `Block` has no `solidRender`, and the table generates no such bit.
        let under = world.block([cell[0], cell[1] - 1, cell[2]]);
        if !under.suffocating || under.slime { continue; }
        if land {
            // RandomPos.moveUpOutOfSolid: the first cell above the column that is not solid — a cell
            // a body cannot be inside is `BlockState.isSolid`'s `legacySolid` read as the collision
            // shape the law carries (a cell with no collision shape is never solid).
            while !world.block(cell).air && !world.collision_shape(cell, CollisionContext::empty(cell[1] as f64)).is_empty() { cell[1] += 1; }
            // GoalUtils.isWater: a liquid cell is not ground to walk to.
            let block = world.block(cell);
            if block.fluid.kind == crate::FluidKind::Water || block.water_block { continue; }
        }
        best = Some(Vec3::new(cell[0] as f64 + 0.5, cell[1] as f64, cell[2] as f64 + 0.5)); // Vec3.atBottomCenterOf
    }
    best
}

/// `MoveToBlockGoal.findNearestBlock` over the strider's row (search range 8, vertical search
/// range 2, vertical search start 0): the y offset zigzags {−1, 0, −2, +1, −3} about the body's
/// cell — the loop variable steps `> 0 ? −v : 1 − v` while `≤ 2` and the cell is taken at `v − 1`
/// — and inside each y the square ring of radius `0..8` walks in the jar's order (x zigzags from
/// 0 while `≤ r`; z starts at `r` when x is strictly inside the ring, else 0, and zigzags while
/// `≤ r`). The first cell that [`is_lava_target`] accepts wins; the search draws nothing, and
/// `isWithinHome` is true for a body with no home restriction, which every law row is.
fn find_lava(world: &impl World, at: Vec3) -> Option<BlockPos> {
    let here = block_pos(at);
    let zig = |v: i32| if v > 0 { -v } else { 1 - v };
    let mut y = 0;
    while y <= 2 {
        let mut radius = 0;
        while radius < 8 {
            let mut x = 0;
            while x <= radius {
                let mut z = if x < radius && x > -radius { radius } else { 0 };
                while z <= radius {
                    let cell = [here[0] + x, here[1] + y - 1, here[2] + z];
                    if is_lava_target(world, cell) { return Some(cell); }
                    z = zig(z);
                }
                x = zig(x);
            }
            radius += 1;
        }
        y = zig(y);
    }
    None
}

/// `StriderGoToLavaGoal.isValidTarget`: the cell is lava and the cell above it is pathfindable on
/// land — read as air, the law holding no pathfindability table (a non-air pathfindable cell
/// above the lava is a field away).
fn is_lava_target(world: &impl World, cell: BlockPos) -> bool {
    world.block(cell).fluid.kind == crate::FluidKind::Lava && world.block([cell[0], cell[1] + 1, cell[2]]).air
}

/// `Ghast.RandomFloatAroundGoal.chooseRandomPosition`: the body's position plus
/// `(nextFloat()*2-1)*16` on each axis — three `nextFloat` draws.
fn choose_random_position(at: Vec3, r: &mut (impl RandomSource + ?Sized)) -> Vec3 {
    Vec3::new(
        at.x + ((r.next_float() * 2.0 - 1.0) * 16.0) as f64,
        at.y + ((r.next_float() * 2.0 - 1.0) * 16.0) as f64,
        at.z + ((r.next_float() * 2.0 - 1.0) * 16.0) as f64,
    )
}

/// `Ghast.RandomFloatAroundGoal.getSuitableFlyToPosition(mob, 0)`: the loop draws
/// `chooseRandomPositionWithRestriction` up to 64 times; for a body with no home (the law holds
/// none) and `distanceToBlocks` 0, `isGoodTarget` accepts the first candidate and the loop
/// returns it — three `nextFloat` draws. The heightmap adjustment then mirrors a candidate above
/// the body to below it (`mobY - |mobY - candidateY|`) when the column's MOTION_BLOCKING height
/// is under the candidate's y and above the world's min; a candidate below the body is unchanged.
fn ghast_float_point(world: &impl World, at: Vec3, r: &mut (impl RandomSource + ?Sized)) -> Vec3 {
    let point = choose_random_position(at, r);
    let _ = world;
    point
}

/// `GhastMoveControl.canReach` with `careful = false`: walk the cells the box moved by `dir`
/// passes through between the body and the target; refuse when a cell's collision shape meets
/// the moving box. On open sky every cell is air and the reach holds.
fn ghast_can_reach(world: &impl World, m: &Mob, dir: Vec3) -> bool {
    let from = m.position;
    let to = from.plus(dir);
    let moved = m.box_of().moved(dir);
    crate::basis::ray::cells_along(from, to, moved, |p, _| {
        let shape = world.collision_shape(p, CollisionContext::empty(from.y)).view();
        if shape.is_empty() { return true; }
        let at = Vec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
        let n = [shape.coords[0].len().saturating_sub(1), shape.coords[1].len().saturating_sub(1), shape.coords[2].len().saturating_sub(1)];
        let [nx, ny, nz] = n;
        for x in 0..nx { for y in 0..ny { for z in 0..nz {
            if !shape.is_full([x, y, z]) { continue; }
            let b = Aabb::new(
                at.x + shape.coord(0, x), at.y + shape.coord(1, y), at.z + shape.coord(2, z),
                at.x + shape.coord(0, x + 1), at.y + shape.coord(1, y + 1), at.z + shape.coord(2, z + 1));
            if b.intersects(moved) { return false; }
        } } }
        true
    })
}

/// The world side of a brain tick: the level's own random (`ServerLevel.random`), and the two
/// clocks the schedule and the behaviors read (`Level.getGameTime` and the day time).
pub struct BrainCtx<'a> {
    pub level: &'a mut crate::math::JavaRandom,
    pub game_time: i64,
    pub day_time: i64,
}

impl Mob {
    /// One tick of a body nature runs up to its move: `Mob.baseTick`'s ambient sound, then
    /// [`Mob::ai`] over the kind's two selectors and [`Mob::steer`]. Returns whether `JumpControl`
    /// was asked to jump.
    pub fn think<R: RandomSource + ?Sized>(&mut self, s: &Schedule, world: &impl World, senses: Senses, r: &mut R) -> bool {
        self.think_inner(s, world, senses, r, None)
    }

    /// [`Mob::think`] with the world side a brain kind's tick needs. A body carrying a
    /// [`crate::brain::Brain`] runs it between the selectors and the controls, in
    /// `Villager.customServerAiStep`'s order: `Brain.tick`, then the raid check.
    pub fn think_inner<R: RandomSource + ?Sized>(
        &mut self,
        s: &Schedule,
        world: &impl World,
        senses: Senses,
        r: &mut R,
        brain: Option<BrainCtx>,
    ) -> bool {
        let time = self.ambient;
        self.ambient += 1;
        if r.next_int(1000) < time {
            self.ambient = -s.ambient;          // resetAmbientSoundTime, then playAmbientSound
            match s.voice {
                Voice::Silent => {}                       // makeSound(null) returns at once
                Voice::Plain => { r.next_float(); r.next_float(); }   // getVoicePitch's two
                Voice::Wolf => { r.next_int(3); r.next_float(); r.next_float(); }
            }
        }
        // The kind's own `aiStep()` draws, between `baseTick`'s ambient gate and `super.aiStep()`'s
        // reach of `serverAiStep` — `Witch.aiStep`'s potion rolls and rare particle broadcast.
        for _ in 0..s.ai_step_draws {
            r.next_float();
        }
        let senses = Senses { has_target_selector: !s.targets.is_empty(), ..senses };
        let float = self.ai(s.targets, s.goals, world, senses, r, &mut Step::default());
        // A brain kind's `customServerAiStep`: `Brain.tick`, then `Villager.customServerAiStep`'s
        // raid check — one `nextInt(100)` on the body's random every tick, whatever it answers.
        if let (Some(ctx), Some(brain)) = (brain, self.brain.as_mut()) {
            brain.tick(world, r, ctx.level, ctx.game_time, ctx.day_time, self.position, &senses);
            r.next_int(100);
        }
        // `Mob.serverAiStep`: `PathNavigation.tick`, then `customServerAiStep`, then the controls —
        // the one step a kind owns past its goals.
        if s.height > 0 {
            // `Blaze.customServerAiStep @0-40`: the count decrements and, when it comes round, the
            // offset is one `triangle(0.5, 6.891)` draw narrowed to `f32`. `world_entities::blaze_hover`
            // is the one copy of the period and the draw; the value is a flyer's height no `Row`
            // carries, so it is read and dropped.
            self.breathe = crate::world_entities::blaze_hover(self.breathe, 0.0, r).0;
        }
        self.steer(world, r);
        float
    }

    /// `Mob.serverAiStep` up to the navigation: the clocks, both selectors whole on the AI's parity,
    /// then `GoalSelector.tickRunningGoals` — off the parity only the goals that ask every tick do
    /// anything, and a goal with no `tick` is the same either way. Returns the float's jump.
    ///
    /// Which goals count down off the parity is `Goal.requiresUpdateEveryTick`, not a guess: the
    /// selector's whole `tick` ends in `tickRunningGoals(true)`, and the off-parity branch calls
    /// `tickRunningGoals(false)`, which keeps only the goals whose own answer is true
    /// (`Mob.serverAiStep @36-153`). `LookAtPlayerGoal` answers false, so a look's countdown is
    /// spent once an AI turn — the look-around's, the float's and the melee's answer true and are
    /// spent every tick, which is why a look lasts twice as many ticks as its own number.
    fn ai<R: RandomSource + ?Sized>(&mut self, targets: &[Slot], goals: &[Slot], world: &impl World, s: Senses, r: &mut R, out: &mut Step) -> bool {
        self.tick_count += 1;                                        // ServerLevel.tickNonPassenger
        self.game_time += 1;                                         // Level.tick
        self.no_action_time += 1;                                    // Mob.serverAiStep
        // `Monster.aiStep @0-12`'s `updateNoActionTime`, which the jar runs before `super.aiStep`
        // reaches `serverAiStep`: a kind in the `Monster` hierarchy ([`Row::monster`]) adds two
        // more on every tick the light's magic value passes `0.5f` (`Monster.updateNoActionTime
        // @0-22`) — read as the value itself, not as the burn's daylight boolean:
        // `Entity.getLightLevelDependentMagicValue @0-42` at the eye cell, the kind's override
        // ([`Row::light_magic`]) answering first, else the level's answer ([`Senses::light`],
        // [`light_magic_value`]). A `Raider` ([`Row::raider`]) dispatches
        // `Raider.updateNoActionTime @0-10` instead, which adds the two unconditionally, the
        // light never read. The idle clock is what `RandomStrollGoal.canUse`'s `checkNoActionTime`
        // gate reads against its hundred; `LivingEntity.hurtServer @53-55` zeroes it on every hurt
        // and `Mob.checkDespawn` zeroes it near a player (`SimWorld::think`,
        // `SimWorld::apply_living_hurt`), so a body hurt every tick never reaches the gate.
        // `Mob::tick`'s steered path passes `Senses::default()` — no light there, so a plain
        // `Monster` keeps its one on that path, as before.
        if self.row.monster {
            if self.row.raider {
                self.no_action_time += 2;                            // Raider.updateNoActionTime
            } else {
                let magic = self.row.light_magic.unwrap_or(s.light);
                if magic > 0.5f32 { self.no_action_time += 2; }      // Monster.updateNoActionTime
            }
        }
        let whole = ai_turn(self.tick_count, self.id);
        let mut jump = false;
        for (base, slots) in [(0, targets), (targets.len(), goals)] {
            if whole { self.select(base, slots, world, s, r, out); }
            let running = self.running;
            for (i, slot) in slots.iter().enumerate().filter(|(i, _)| running[base + i]) {
                match slot.rule {
                    Rule::Float => jump |= r.next_float() < 0.8f32,
                    Rule::Look { .. } => if whole { self.count[base + i] -= 1 },   // requiresUpdateEveryTick=false
                    Rule::LookAround => self.count[base + i] -= 1,                  // requiresUpdateEveryTick=true
                    Rule::Melee { .. } => melee(world, self, s.foes, out),
                    Rule::Ranged { speed_modifier, interval, radius, power, inaccuracy } =>
                        ranged(world, self, s.foes, r, out, speed_modifier, interval, radius, power, inaccuracy),
                    // CubeMobFloatGoal.tick, every tick: the jump roll — the same `jumpControl.jump()`
                    // FloatGoal makes, which law routes to the liquid arm as Float's does — then
                    // `setWantedMovement(1.2)`, which in `CubeMobMoveControl` writes the speed
                    // modifier and MOVE_TO together.
                    Rule::CubeFloat => {
                        jump |= r.next_float() < 0.8f32;
                        self.control.operation = Operation::MoveTo;
                        self.speed_modifier = 1.2;
                    }
                    // CubeMobRandomDirectionGoal.tick, on the AI's whole turns only: the redraw
                    // clock (`adjustedTickDelay` halves it, the goal not asking every tick), then
                    // `setDirection(chosenDegrees, false)` every turn it ticks.
                    Rule::CubeDirection => if whole {
                        self.count[base + i] -= 1;
                        if self.count[base + i] <= 0 {
                            self.count[base + i] = clock::reduced(40 + r.next_int(60));
                            self.chosen_degrees = r.next_int(360) as f32;
                        }
                        self.control.yrot = self.chosen_degrees;
                        self.control.aggressive = false;
                    },
                    // CubeMobKeepOnJumpingGoal.tick: `setWantedMovement(1.0)` — MOVE_TO and the speed.
                    Rule::KeepJumping => if whole {
                        self.control.operation = Operation::MoveTo;
                        self.speed_modifier = 1.0;
                    }
                    // GhastLookGoal.tick, every tick (requiresUpdateEveryTick): `faceMovementDirection`
                    // — with no target, `setYRot(-(float)atan2(vx, vz) * 57.295776f)` from the velocity
                    // the body arrived with (before the move control writes this tick's). The target
                    // branch (within 4096 squared) is named, not landed: no ghast scenario holds one.
                    Rule::GhastLook => {
                        if self.target.is_none() {
                            let v = self.velocity;
                            self.y_rot = (-(math::atan2(v.x, v.z) as f32)) * 57.295776f32;
                        }
                    }
                    // MoveToBlockGoal.tick, every tick (`requiresUpdateEveryTick`): the strider's
                    // `getMoveToTarget` is the block itself, so "reached" is the body within
                    // `acceptedDistance` (1.0) of the lava cell's centre — `tryTicks` counts down
                    // there and up otherwise, and every twentieth `shouldRecalculatePath` re-strokes
                    // the block's centre from where the body now stands (the tick's `moveTo` takes
                    // the target's own y, where `start`'s took the cell above). No draws either way.
                    Rule::GoToLava { speed_modifier } => {
                        if let Some(cell) = self.goal_block {
                            let centre = Vec3::new(cell[0] as f64 + 0.5, cell[1] as f64 + 0.5, cell[2] as f64 + 0.5);
                            if self.position.minus(centre).length_sqr() < 1.0 {
                                self.try_ticks -= 1;
                            } else {
                                self.try_ticks += 1;
                                if self.try_ticks % 20 == 0 {
                                    let point = Vec3::new(cell[0] as f64 + 0.5, cell[1] as f64, cell[2] as f64 + 0.5);
                                    self.wanted = Some(point);
                                    self.speed_modifier = speed_modifier;
                                    self.route = if self.on_ground || s.in_water {
                                        clear_route(self.position, point)
                                    } else {
                                        Vec::new()
                                    };
                                }
                            }
                        }
                    }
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
            if self.running[base + i] && !self.continues(base + i, slot.rule, world, s) { self.stop(base + i, slot.rule); }
        }
        for (i, slot) in slots.iter().enumerate() {
            let running = self.running;
            let held = |j: usize| running[base + j] && slots[j].flags & slot.flags != 0;
            // goalCanBeReplacedForAllFlags: every holder of a shared flag has a larger priority.
            if self.running[base + i] || (0..slots.len()).any(|j| held(j) && slots[j].priority <= slot.priority) { continue; }
            if !self.can_use(base + i, slot.rule, world, s, r, out) { continue; }
            for j in 0..slots.len() { if held(j) { self.stop(base + j, slots[j].rule); } }
            self.running[base + i] = true;
            self.start(base + i, slot.rule, world, s, r);
        }
    }

    fn can_use<R: RandomSource + ?Sized>(&mut self, i: usize, rule: Rule, world: &impl World, s: Senses, r: &mut R, out: &mut Step) -> bool {
        let near = |range: f64| s.player.is_some_and(|d| d <= range * range);
        match rule {
            Rule::Float => s.floats,
            // CubeMobFloatGoal.canUse: in water or lava, and the move control is the cube's (always,
            // for a row that carries the slot).
            Rule::CubeFloat => s.in_water || s.in_lava,
            // CubeMobRandomDirectionGoal.canUse: no target, and on the ground or in a liquid — the
            // jar also accepts levitation, which no landed sense carries.
            Rule::CubeDirection => self.target.is_none() && (self.on_ground || s.in_water || s.in_lava),
            // CubeMobKeepOnJumpingGoal.canUse: not a passenger — the law carries no passengers.
            Rule::KeepJumping => true,
            Rule::Gate { bound } => { r.next_int(clock::reduced(bound)); false }
            Rule::Look { range } => r.next_float() < 0.02f32 && near(range),
            Rule::LookAround => r.next_float() < 0.02f32,
            // NearestAttackableTargetGoal.canUse: one draw in `randomInterval`, which the
            // constructor stores as `reducedTickDelay(interval)` — the convenience constructors
            // pass 10, so the bound is 5, not the raw 10 — then findTarget: the player when
            // `player`, else the nearest body within FOLLOW_RANGE in sight. The found body is
            // held in `pending_target` until `start` copies it.
            Rule::Hunt { player } => {
                if r.next_int(clock::reduced(TARGET_INTERVAL)) != 0 { return false; }
                if player {
                    let Some(at) = s.player_at else { return false };
                    if !near(self.row.follow) { return false; }
                    self.pending_target = Some(at);
                    true
                } else {
                    let Some(t) = nearest(world, self, s.foes) else { return false };
                    self.pending_target = Some(t);
                    true
                }
            }
            Rule::Seek => {
                if self.count[i] > 0 { self.count[i] -= 1 } else { self.count[i] = clock::reduced(200 + r.next_int(200)) }
                false
            }
            // StriderGoToLavaGoal.canUse: the in-lava gate first, so a strider standing in lava asks
            // nothing and spends nothing — then MoveToBlockGoal.canUse: `nextStartTick` counts down
            // one per selector turn and, spent, redraws `reducedTickDelay(200 + nextInt(200))`
            // before `findNearestBlock` searches (no draws).
            Rule::GoToLava { .. } => {
                if s.in_lava { return false; }
                if self.count[i] > 0 { self.count[i] -= 1; return false; }
                self.count[i] = clock::reduced(200 + r.next_int(200));
                let Some(cell) = find_lava(world, self.position) else { return false };
                self.goal_block = Some(cell);
                self.wanted = Some(Vec3::new(cell[0] as f64 + 0.5, cell[1] as f64 + 1.0, cell[2] as f64 + 0.5));
                true
            }
            // FleeSunGoal.canUse: no target, bright outside, on fire, sky over the head, no helmet
            // (the law carries no equipment, so the slot is always empty) — then getHidePos.
            Rule::FleeSun { .. } => {
                if self.target.is_some() || !s.sky.0 || !s.on_fire || !s.sky.1 { return false; }
                // getHidePos: ten candidates, each three draws (nextInt(20), nextInt(6), nextInt(20)
                // as the offset from the body's cell), kept when it hides from the sky and scores
                // under 0.0 on getWalkTargetValue. `PathfinderMob.getWalkTargetValue` is 0.0 for
                // every kind here and no skeleton kind overrides it, so no candidate is ever kept:
                // the search spends all thirty draws and finds nothing.
                for _ in 0..10 {
                    r.next_int(20);
                    r.next_int(6);
                    r.next_int(20);
                }
                false
            }
            Rule::Stroll { interval, xz, y, .. } => {
                if self.no_action_time >= 100 || r.next_int(clock::reduced(interval)) != 0 { return false; }
                let Some(point) = stroll_point(world, self.position, xz, y, s.in_water, r) else { return false };
                self.wanted = Some(point);
                out.drawn = Some([point.x, point.y, point.z]);
                true
            }
            Rule::StrollDefault { interval, xz, y, .. } => {
                if self.no_action_time >= 100 || r.next_int(clock::reduced(interval)) != 0 { return false; }
                let Some(point) = random_pos(world, self.position, xz, y, false, r) else { return false };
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
            // The target is read (`mob.getTarget()`); where no target selector runs, the nearest body
            // stands in — held in `pending_target` until `start` copies it for `leap` to read.
            Rule::Leap { .. } => {
                if !self.on_ground { return false; }
                let Some(t) = target_of(world, self, s) else { return false };
                let distance = s.foes[t].position.minus(self.position).length_sqr();
                if !(LEAP_NEAR..=LEAP_FAR).contains(&distance) { return false; }
                if r.next_int(clock::reduced(LEAP_INTERVAL)) != 0 { return false; }
                self.pending_target = Some(t);
                true
            }
            // RangedAttackGoal.canUse: `target != null && target.isAlive()`, and nothing else — no draw,
            // no hold, no distance. The target is the one a target goal found (`target_of`).
            Rule::Ranged { .. } => {
                self.target = target_of(world, self, s);
                self.target.is_some()
            }
            // Ghast.RandomFloatAroundGoal.canUse: the move control has no wanted position, or the
            // wanted is under 1 or over 3600 squared away. No draw.
            Rule::GhastFloat => match self.control.wanted {
                None => true,
                Some(w) => {
                    let d = w.minus(self.position).length_sqr();
                    d < 1.0 || d > 3600.0
                }
            },
            // Ghast.GhastLookGoal.canUse is always true.
            Rule::GhastLook => true,
        }
    }

    fn start<R: RandomSource + ?Sized>(&mut self, i: usize, rule: Rule, world: &impl World, s: Senses, r: &mut R) {
        let foes = s.foes;
        // `GroundPathNavigation.canUpdatePath`: a body on the ground or in a liquid can be given a
        // path; one in the air cannot, and `moveTo` hands it none — the goal then has no route and
        // stops on its next tick, which is why a mob falling past its own point never walks to it.
        let pathable = self.on_ground || s.in_water;
        match rule {
            // LookAtPlayerGoal.start: `lookTime = adjustedTickDelay(40 + nextInt(40))` — the roll
            // is drawn first and the sum then halved, because the goal's requiresUpdateEveryTick
            // is the inherited false, so adjustedTickDelay is reducedTickDelay: 20..40 ticks, not
            // the raw 40..80.
            Rule::Look { .. } => self.count[i] = clock::reduced(40 + r.next_int(40)),
            Rule::LookAround => { r.next_double(); self.count[i] = 20 + r.next_int(20); }
            // RandomStrollGoal.start: navigation.moveTo(x, y, z, speedModifier) replaces the path
            // with the one to the point `canUse` drew. On clear ground the search finds the straight
            // line of nodes to it, so that line is the route; a caller with a search of its own
            // overwrites it after the tick, which is one route later and never a different one.
            Rule::Stroll { speed_modifier, .. } | Rule::StrollDefault { speed_modifier, .. } => {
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
            // The target `canUse` read is copied from `pending_target` first — where a target
            // selector set `target`, the copy is the same body; where none ran, it is the nearest.
            Rule::Leap { yd } => {
                if self.pending_target.is_some() {
                    self.target = self.pending_target;
                    self.pending_target = None;
                }
                leap(self, foes, yd);
            }
            // NearestAttackableTargetGoal.start: `mob.setTarget(targetMob)` — the target `canUse`
            // found, copied now that the selector has stopped the goals this one replaces.
            Rule::Hunt { .. } => { self.target = self.pending_target; self.pending_target = None; }
            // MoveToBlockGoal.start: `moveMobToBlock` strokes `navigation.moveTo(x+0.5, y+1, z+0.5,
            // speedModifier)` — the found block's above-centre, the point `canUse` stored — then
            // `tryTicks = 0`, then `maxStayTicks = nextInt(nextInt(1200) + 1200) + 1200`: the inner
            // roll is drawn first to make the outer bound, and the value is dropped, the strider's
            // own `canContinueToUse` never reading it.
            Rule::GoToLava { speed_modifier } => {
                self.speed_modifier = speed_modifier;
                self.try_ticks = 0;
                let inner = r.next_int(1200);
                r.next_int(inner + 1200);
                self.route = match self.wanted {
                    Some(point) if pathable => clear_route(self.position, point),
                    _ => Vec::new(),
                };
            }
            // RangedAttackGoal has no `start`: its clock begins at -1 in the constructor.
            // Ghast.RandomFloatAroundGoal.start: `getSuitableFlyToPosition(mob, 0)` then
            // `setWantedPosition(x, y, z, 1.0)`. The position is up to 64 `chooseRandomPosition`
            // draws (three `nextFloat`s each, `(nextFloat()*2-1)*16` an axis); the ghast's
            // `distanceToBlocks` is 0 so `isGoodTarget` accepts the first. The heightmap
            // adjustment mirrors a candidate above the body to below it when the column's
            // MOTION_BLOCKING height is under the candidate's y.
            Rule::GhastFloat => {
                let point = ghast_float_point(world, self.position, r);
                self.control.wanted = Some(point);
                self.control.operation = Operation::MoveTo;
                self.speed_modifier = 1.0;
            }
            _ => {}
        }
    }

    /// `canContinueToUse`. A stroll's and a melee's read the navigation, which is the caller's route.
    fn continues(&self, i: usize, rule: Rule, world: &impl World, s: Senses) -> bool {
        let near = |range: f64| s.player.is_some_and(|d| d <= range * range);
        let target = self.target.is_some_and(|t| t < s.foes.len());
        match rule {
            Rule::Float => s.floats,
            // The cube goals keep `Goal.canContinueToUse`'s default, which is `canUse`.
            Rule::CubeFloat => s.in_water || s.in_lava,
            Rule::CubeDirection => self.target.is_none() && (self.on_ground || s.in_water || s.in_lava),
            Rule::KeepJumping => true,
            Rule::Gate { .. } => false,                  // never starts, so never continues
            Rule::Look { range } => near(range) && self.count[i] > 0,
            Rule::LookAround => self.count[i] >= 0,
            Rule::Hunt { player } => {
                if player {
                    s.player_at.is_some() && near(self.row.follow)
                } else {
                    self.target.is_some_and(|t| t < s.foes.len())
                }
            }
            Rule::Seek => false,
            // StriderGoToLavaGoal.canContinueToUse: `!isInLava && isValidTarget(level, blockPos)` —
            // no super call, so the base's tryTicks window never reads.
            Rule::GoToLava { .. } => {
                !s.in_lava && self.goal_block.is_some_and(|cell| is_lava_target(world, cell))
            }
            Rule::FleeSun { .. } => false,               // never starts (no hide pos), so never continues
            Rule::Stroll { .. } | Rule::StrollDefault { .. } => !self.route.is_empty(),
            // MeleeAttackGoal with `followingTargetEvenIfNotSeen` false: a live target and a path.
            Rule::Melee { .. } => target && !self.route.is_empty(),
            Rule::Leap { .. } => !self.on_ground,
            // `canUse() || (target.isAlive() && !navigation.isDone())`.
            Rule::Ranged { .. } => target || !self.route.is_empty(),
            // Ghast.RandomFloatAroundGoal.canContinueToUse is false: the goal holds one tick.
            Rule::GhastFloat => false,
            // Ghast.GhastLookGoal.canContinueToUse defaults to canUse, which is always true.
            Rule::GhastLook => true,
        }
    }

    /// `RandomStrollGoal.stop` and `MeleeAttackGoal.stop` stop the navigation; `RangedAttackGoal.stop`
    /// clears its own three fields; every other goal here has no `stop`.
    fn stop(&mut self, i: usize, rule: Rule) {
        self.running[i] = false;
        match rule {
            Rule::Stroll { .. } | Rule::StrollDefault { .. } | Rule::Melee { .. } => {
                self.route.clear();
                self.wanted = None;
                self.forward = 0.0;
                self.speed = 0.0;
            }
            // MoveToBlockGoal.stop: `navigation.stop()` — the route the stroke laid is dropped.
            Rule::GoToLava { .. } => {
                self.route.clear();
                self.wanted = None;
                self.goal_block = None;
                self.forward = 0.0;
                self.speed = 0.0;
            }
            Rule::Ranged { .. } => { self.target = None; self.see_time = 0; self.attack_time = -1; }
            // TargetGoal.stop: `mob.setTarget(null)` — the target a target goal held is cleared.
            Rule::Hunt { .. } => { self.target = None; self.pending_target = None; }
            // Ghast.RandomFloatAroundGoal has no `stop`: the move control's wanted position
            // persists after the goal stops (canContinueToUse is false, so it stops on the next
            // selector tick, and the control keeps pushing until canReach fails or the wanted
            // is reached).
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

/// Who a goal that spends a target spends it on: `mob.getTarget()`, the body a **target goal**
/// set (`NearestAttackableTargetGoal.findTarget` → `Mob.setTarget`). A goal that reads the target
/// — `LeapAtTargetGoal.canUse`, `RangedAttackGoal.canUse` — takes only what a target goal left.
/// Where no target selector runs ([`Mob::tick`]'s path), the nearest body within `FOLLOW_RANGE`
/// and in sight stands in for the one a target goal would have found.
fn target_of(world: &impl World, m: &Mob, s: Senses) -> Option<usize> {
    m.target.filter(|i| *i < s.foes.len()).or_else(|| {
        if s.has_target_selector { None } else { nearest(world, m, s.foes) }
    })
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
///
/// `followThePath` also steps on to the node after this one without arriving
/// (`shouldTargetNextNodeInDirection`): within two of the waypoint, and either the node after it
/// is nearer than it is or the waypoint is within `0.7` (`0.5` squared) — then only when that
/// node lies on the far side of the body, `normalize(after) · normalize(waypoint) < 0`, so the
/// body has overshot. `GroundPathNavigation` leaves `canMoveDirectly` at the base's `false`, so
/// the clear-way arm of that test is no ground mob's. A body that slides past a waypoint it never
/// lands on (ice) turns on this cut's tick and not before, which is the tick a body that only
/// waits for the radius keeps steering at the node behind it.
fn advance(m: &mut Mob) {
    let max = if m.row.width > 0.75 { m.row.width / 2.0 } else { 0.75 - m.row.width / 2.0 } as f64;
    while let Some([x, y, z]) = m.route.first().copied() {
        if (m.position.x - x).abs() < max && (m.position.z - z).abs() < max && (m.position.y - y).abs() < 1.0 {
            m.route.remove(0);
        } else {
            break;
        }
    }
    let (Some([x, y, z]), Some([nx, ny, nz])) = (m.route.first().copied(), m.route.get(1).copied()) else { return };
    let a = Vec3::new(x, y, z).minus(m.position);
    let b = Vec3::new(nx, ny, nz).minus(m.position);
    if a.length_sqr() >= 4.0 || !(b.length_sqr() < a.length_sqr() || a.length_sqr() < 0.5) { return }
    let (a, b) = (a.normalize(), b.normalize());
    if b.x * a.x + b.y * a.y + b.z * a.z < 0.0 { m.route.remove(0); }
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
/// branch above it (`jumpInLiquid`) is not landed: no goal in a row asks for it yet. What
/// `jumpFromGround` writes depends on the row's [`Control`]: a `Ground` body keeps its own
/// vertical under the power's, a cube's is replaced outright.
fn jump_gate(world: &impl World, m: &mut Mob) -> bool {
    if !m.jumping { m.no_jump_delay = 0; return false; }
    if !m.on_ground || m.no_jump_delay != 0 { return false; }
    let below = body::below_cell(m.position);
    // getBlockJumpFactor: the cell at the feet, or the one under it when that one is neutral.
    let here = world.block(block_pos(m.position)).jump_factor;
    let factor = if here == 1.0 { world.block(below).jump_factor } else { here };
    match m.row.control {
        Control::Ground => {
            let power = m.row.jump as f32 * factor;                  // getJumpPower x getBlockJumpFactor
            if power <= 1.0e-5 { return false; }
            m.velocity.y = (power as f64).max(m.velocity.y);         // jumpFromGround
        }
        Control::Cube { jump_bonus, .. } => {
            // AbstractCubeMob.jumpFromGround replaces the vertical with getJumpPower() plus the
            // kind's own bonus (MagmaCube's size times 0.1) — no max with what the body had, no
            // 1e-5 gate, no sprint term.
            let power = m.row.jump as f32 * factor;
            let power = power + jump_bonus;
            m.velocity.y = power as f64;
        }
        // A flying body (GhastMoveControl) never requests the jump: no goal in its row asks for
        // it, so the gate never fires.
        Control::Ghast => return false,
    }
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
/// [`body::travel_in`]. `rest` is the calendar's promise that the ground is unchanged ([`Mob::idle`]):
/// a body with nowhere to be ([`Mob::moving`]) then knows the clip's answer without a sweep — its
/// horizontal move is below the box's last bit and its vertical points at the ground it stands on.
/// The live tick always sweeps, so a stale `on_ground` over a removed block falls as the jar's does.
/// No kind carries `Attributes.BOUNCINESS`.
fn travel(world: &impl World, m: &mut Mob, rest: bool) {
    let bounds = m.box_of();
    let medium = body::fluid(fluid_height(world, bounds, crate::FluidKind::Water), fluid_height(world, bounds, crate::FluidKind::Lava), m.row.eye);
    let f = if m.on_ground { math::modified_friction(world.block(body::below_cell(m.position)).friction, 1.0) } else { 1.0 };
    // `LivingEntity.onClimbable`, the water arm's `horizontalCollision && …` half.
    let at = block_pos(m.position);
    let under = body::below_cell(m.position);
    let grip = crate::climb::Surface::of(&world.block(at), &world.block(under), &world.block([at[0], at[1] - 1, at[2]]), false).grip;
    let input = stroke(m, medium, m.on_ground, f);
    m.velocity = m.velocity.plus(input);
    let known = rest && medium == body::Fluid::Air && !m.moving() && m.velocity.y <= 0.0;
    let (step, on_ground) = (m.row.step, m.on_ground);
    let moved = body::travel_in(crate::basis::sweep::BUILD_DELTA, &mut m.position, &mut m.velocity, medium, f, grip, None,
        |w| if known { Vec3::new(w.x, 0.0, w.z) } else { sweep::collide(world, bounds, CollisionContext::empty(bounds.min.y), w, || on_ground, step) },
        |p| body::speed_factor(world.block(block_pos(p)), world.block(body::below_cell(p))),
        // `restituteMovementAfterCollisions` reads the state at `getOnPosLegacy` after the move.
        |p| { let b = world.block(block_pos(Vec3::new(p.x, p.y - 0.2, p.z))); (b.bounce as f64, b.suppresses_bounce) },
        // `Entity.isFree`, which `jumpOutOfFluid` asks of the box the hop would land in.
        |offset| body::is_free(world, bounds, offset));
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


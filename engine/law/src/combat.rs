//! Mojang 26.2 melee combat (`Player.attack`, `Player.causeExtraKnockback`,
//! `Player.getAttackStrengthScale`, `Player.isSweepAttack`, `LivingEntity.knockback`,
//! `Entity.push(DDD)`, `LivingEntity.applyItemBlocking`, `MaceItem`).
//!
//! Verified directly against `server-26.2.jar` bytecode + `CombatExplosionWitness.java`
//! (`tests/data/combat_explosion.tsv`), and the shield, the gates and the mace against the jar's
//! own boundary run (`lab/results/local-20261122-145222-30104-1-0-*/evidence/harness-run.txt`).
//!
//! # What this file is, against the basis
//!
//! **No rule here is a mechanism of its own.** Every one is a parameter row of a generator that
//! already exists, and the ones that were not rows were the duplicates this file used to hold:
//!
//! | rule | generator | parameters |
//! |---|---|---|
//! | the attack charge | `clock` (a one-step-toward-a-bound read as a phase) | `attack_speed` -> delay `20 / speed`, `base_time = 0.5`, landing on 1, zeroed by the swing's own `onAttack` |
//! | the damage ramp | `scale` (one written `Add`/`Mul` chain) | `0.2 + s*s*0.8`, then `+ item_bonus`, then `* 1.5` |
//! | crit, sprint-KB, sweep | a gate: a conjunction of named facts, one spelling each | [`CritGate`] (8), [`is_sweep`] (6), [`is_swept`] (5), [`can_smash`] (2) |
//! | the swept bodies | `scale` (`1.0 + ratio * base`) and `body` (the same impulse at `0.4`) | `sweeping_edge`'s `n / (n + 1)`, reach `9.0`, times the charge |
//! | the knockback | `body` (a one-shot impulse on a velocity) | damp `1/2` on xz, vertical `Keep` / `Grounded{cap 0.4}`, `0.6` on the attacker |
//! | `Entity.push` | `body` (an additive finite delta) | the three deltas |
//! | hurt time, the invulnerability window | `clock` (`COOLDOWN`, `Crossing`) -- **not here**; `core::hurt` | 20 ticks, 10 for the whole hit |
//! | reach | `ray` / a distance -- **not here**; `interact` | `block_interaction_range` 4.5, entity 3.0 |
//! | seconds -> ticks | `clock`'s own conversion, kept local until a second file asks | `* 20`, the `f32` `Math.round` |
//! | the shield | one [`BlocksAttacks`] row: its warm-up, its angle gate, its written reduction, what a blocked hit costs the item | angle limit 90 deg, delay 0.25 s, cooldown scale 1.0, wear `3.0`/`1.0`/`1.0`, disabled only by a living body's blow that is no projectile |
//! | mace, density, wind burst | data rows | `3.0`/`8.0` tiers, `0.5 + 0.5*(level-1)`, `[1.2, 1.75, 2.2]` |
//!
//! The hurt pipeline (window, armour, resistance, enchantment, absorption) and reach are rows of
//! `clock` and `ray` that live in `core.rs` and `interact.rs`; `combat.rs` owns the *mouth* of the
//! pipeline (the charge and the four gates that set the amount it receives), one stage ahead of it
//! (the shield, `LivingEntity.applyItemBlocking`), the *triggers* of its tail (exhaustion, the
//! knockback impulse) and the sweep's fan-out of the same damage over the bodies beside the hit. A
//! file full of `Player.` names is not a mechanism.

use crate::{math, Vec3};

pub const ATTACK_EXHAUSTION: f32 = 0.1;
pub const CRIT_MULTIPLIER: f32 = 1.5;
pub const SPRINT_KNOCKBACK_BONUS: f32 = 0.5;
pub const FULL_STRENGTH_THRESHOLD: f32 = 0.9;
pub const ATTACKER_SLOWDOWN_XZ: f64 = 0.6;
pub const KNOCKBACK_DEGENERATE_EPS_SQR: f64 = 9.999999747378752e-6;
pub const KNOCKBACK_GROUND_Y_CAP: f64 = 0.4;
pub const NON_LIVING_EXTRA_KB_Y: f64 = 0.1;

/// `Player.getCurrentItemAttackStrengthDelay() @0-14`:
/// `(float)(1.0D / attack_speed * 20.0D)`. Default unarmed / generic `ATTACK_SPEED` is `4.0` -> `5.0f`.
#[inline]
pub fn attack_strength_delay(attack_speed: f64) -> f32 {
    (1.0 / attack_speed * 20.0) as f32
}

/// `Player.getAttackStrengthScale(float base_time) @0-17`:
/// `Mth.clamp(((float)ticker + base_time) / delay, 0.0f, 1.0f)`.
/// `Player.attack @45` passes `base_time = 0.5f`.
#[inline]
pub fn attack_strength_scale(attack_strength_ticker: i32, base_time: f32, attack_speed: f64) -> f32 {
    ((attack_strength_ticker as f32 + base_time) / attack_strength_delay(attack_speed)).clamp(0.0, 1.0)
}

/// `Player.baseDamageScaleFactor() @0-19`: `0.2f + scale * scale * 0.8f` using `getAttackStrengthScale(0.5f)`.
#[inline]
pub fn base_damage_scale_factor(strength_scale: f32) -> f32 {
    0.2f32 + strength_scale * strength_scale * 0.8f32
}

/// The eight facts `Player.canCriticalAttack(Entity) @0-63` reads: the attacker's fall, its
/// medium and its state, the target's kind, and sprinting. `fall_distance > 0.0` is
/// dcmpl/ifle, so a NaN fall does not crit. `blind` is `isMobilityRestricted`, which is
/// exactly `hasEffect(MobEffects.BLINDNESS)` (`LivingEntity.isMobilityRestricted @0-7`).
/// The strength gate of `Player.attack @101-115` (`getAttackStrengthScale(0.5f) > 0.9f`) is
/// the caller's row: this row does not read it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CritGate {
    pub fall_distance: f64,
    pub on_ground: bool,
    pub on_climbable: bool,
    pub in_water: bool,
    pub blind: bool,
    pub passenger: bool,
    pub target_is_living: bool,
    pub sprinting: bool,
}

/// `Player.canCriticalAttack(Entity) @0-63`: the conjunction of the row's gates.
#[inline]
pub const fn can_critical_attack(g: &CritGate) -> bool {
    g.fall_distance > 0.0
        && !g.on_ground
        && !g.on_climbable
        && !g.in_water
        && !g.blind
        && !g.passenger
        && g.target_is_living
        && !g.sprinting
}

/// `LivingEntity.knockback(double strength, double x, double z, ...) @0-184`.
/// Returns `None` if `effective_strength = strength * (1.0 - kb_resistance) <= 0.0`.
/// When `x*x + z*z < 9.999999747378752e-6`, draws jitter from `next_double` until nonzero,
/// matching the `@30-95` retry loop.
pub fn living_knockback(
    velocity: Vec3,
    on_ground: bool,
    strength: f64,
    mut x: f64,
    mut z: f64,
    knockback_resistance: f64,
    mut next_double: impl FnMut() -> f64,
) -> Option<Vec3> {
    let effective = strength * (1.0 - knockback_resistance);
    if effective <= 0.0 {
        return None;
    }
    while x * x + z * z < KNOCKBACK_DEGENERATE_EPS_SQR {
        x = (next_double() - next_double()) * 0.01;
        z = (next_double() - next_double()) * 0.01;
    }
    let delta = Vec3::new(x, 0.0, z).normalize().scale(effective);
    // `Math.min(0.4, y)` propagates a NaN `y`; Rust's `min` would return the 0.4 instead.
    let vy = if on_ground {
        let y = velocity.y / 2.0 + effective;
        if y.is_nan() { y } else { KNOCKBACK_GROUND_Y_CAP.min(y) }
    } else {
        velocity.y
    };
    Some(Vec3::new(velocity.x / 2.0 - delta.x, vy, velocity.z / 2.0 - delta.z))
}

/// Outcome of `Player.causeExtraKnockback(target, extra_kb, prev_vel, ...) @0-169`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtraKnockbackResult {
    pub attacker_velocity: Vec3,
    pub attacker_sprinting: bool,
    pub target_packet_velocity: Vec3,
    pub target_server_velocity: Vec3,
}

/// Exact `Player.causeExtraKnockback @0-169`:
/// Only when `extra_knockback > 0.0f` does it apply knockback/push to `target`, multiply
/// attacker XZ velocity by `0.6`, and clear `attacker.sprinting = false`.
/// For `ServerPlayer` targets with `hurtMarked`, sends the knockback velocity in a packet
/// and restores `prev_target_vel` on the server (`@123-169`).
pub fn cause_extra_knockback(
    attacker_velocity: Vec3,
    attacker_sprinting: bool,
    attacker_yaw: f32,
    target_velocity: Vec3,
    target_on_ground: bool,
    target_is_living: bool,
    target_kb_resistance: f64,
    target_is_server_player: bool,
    extra_knockback: f32,
    next_double: impl FnMut() -> f64,
) -> ExtraKnockbackResult {
    let (mut new_target_vel, mut target_hurt_marked) = (target_velocity, false);
    let (mut new_attacker_vel, mut new_sprinting) = (attacker_velocity, attacker_sprinting);

    if extra_knockback > 0.0 {
        let rad = (attacker_yaw * 0.017453292f32) as f64;
        let (sx, cz) = (math::sin(rad), math::cos(rad));
        if target_is_living {
            if let Some(kb) = living_knockback(
                target_velocity,
                target_on_ground,
                extra_knockback as f64,
                sx as f64,
                (-cz) as f64,
                target_kb_resistance,
                next_double,
            ) {
                new_target_vel = kb;
                target_hurt_marked = true;
            }
        } else {
            // `Entity.push(x, y, z) @0-42`: an additive delta, and only a finite one.
            let push = Vec3::new((-sx * extra_knockback) as f64, NON_LIVING_EXTRA_KB_Y, (cz * extra_knockback) as f64);
            if push.x.is_finite() && push.y.is_finite() && push.z.is_finite() {
                new_target_vel = target_velocity.plus(push);
                target_hurt_marked = true;
            }
        }

        // @100-120: always runs inside `if (extra_knockback > 0)` even if KB resistance absorbed target KB!
        new_attacker_vel = Vec3::new(
            attacker_velocity.x * ATTACKER_SLOWDOWN_XZ,
            attacker_velocity.y,
            attacker_velocity.z * ATTACKER_SLOWDOWN_XZ,
        );
        new_sprinting = false;
    }

    // @123-169: ServerPlayer restores prev_target_vel after transmitting ClientboundSetEntityMotionPacket.
    let target_server_velocity = if target_is_server_player && target_hurt_marked {
        target_velocity
    } else {
        new_target_vel
    };

    ExtraKnockbackResult {
        attacker_velocity: new_attacker_vel,
        attacker_sprinting: new_sprinting,
        target_packet_velocity: new_target_vel,
        target_server_velocity,
    }
}

/// Inputs for `Player.attack(Entity) @0-355` (post-`cannotAttack`, post-`deflectProjectile`).
/// The eight facts `canCriticalAttack` reads are [`CritGate`] itself, not a second copy of them:
/// the gate is one row and the attack reads that row.
#[derive(Clone, Copy, Debug)]
pub struct AttackInput {
    pub base_attack_damage: f32,
    pub enchanted_full_damage: f32,
    pub item_damage_bonus: f32,
    pub attack_strength_ticker: i32,
    pub attack_speed: f64,
    pub attacker_velocity: Vec3,
    pub attacker_known_movement: Vec3,
    pub attacker_speed: f32,
    pub attacker_yaw: f32,
    pub crit: CritGate,
    pub holding_sword: bool,
    /// `LivingEntity.getKnockback`: `(ATTACK_KNOCKBACK + enchant) / 2.0f` (`0.0f` unenchanted).
    pub weapon_knockback: f32,
    pub target_is_living: bool,
    pub target_is_server_player: bool,
    pub target_on_ground: bool,
    pub target_velocity: Vec3,
    pub target_kb_resistance: f64,
    /// Result of `target.hurtOrSimulate(source, total_damage)`.
    pub hurt_succeeded: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttackResult {
    pub total_damage: f32,
    pub critical: bool,
    pub sprint_knockback: bool,
    pub sweep: bool,
    pub exhaustion_added: f32,
    pub knockback: ExtraKnockbackResult,
}

/// Evaluates `Player.attack(Entity)` damage scaling, crit/sprint/sweep gates,
/// `causeExtraKnockback` slowdown/sprint clear, and exhaustion.
pub fn resolve_player_attack(input: AttackInput, next_double: impl FnMut() -> f64) -> AttackResult {
    let scale = attack_strength_scale(input.attack_strength_ticker, 0.5, input.attack_speed);
    let enchanted_bonus = scale * (input.enchanted_full_damage - input.base_attack_damage);
    let mut base = input.base_attack_damage * base_damage_scale_factor(scale);
    let (mut critical, mut sprint_knockback, mut sweep) = (false, false, false);
    let mut exhaustion_added = 0.0f32;

    // @76: `onAttack()` resets the ticker before deflection and the hit checks, so the reset is
    // unconditional. This predicate is read again below, after `base` has taken the item bonus
    // and the crit multiplier: the two reads are not the same test, so it is not hoisted.
    if base > 0.0 || enchanted_bonus > 0.0 {
        let full_strength = scale > FULL_STRENGTH_THRESHOLD;
        sprint_knockback = input.crit.sprinting && full_strength;
        base += input.item_damage_bonus;
        critical = full_strength && can_critical_attack(&input.crit);
        if critical {
            base *= CRIT_MULTIPLIER;
        }
        sweep = is_sweep(
            full_strength,
            critical,
            sprint_knockback,
            input.crit.on_ground,
            input.attacker_known_movement.horizontal_sqr(),
            input.attacker_speed,
            input.holding_sword,
        );
    }

    let total_damage = base + enchanted_bonus;
    let extra_kb = input.weapon_knockback + if sprint_knockback { SPRINT_KNOCKBACK_BONUS } else { 0.0 };

    let knockback = if (base > 0.0 || enchanted_bonus > 0.0) && input.hurt_succeeded {
        exhaustion_added = ATTACK_EXHAUSTION;
        cause_extra_knockback(
            input.attacker_velocity,
            input.crit.sprinting,
            input.attacker_yaw,
            input.target_velocity,
            input.target_on_ground,
            input.target_is_living,
            input.target_kb_resistance,
            input.target_is_server_player,
            extra_kb,
            next_double,
        )
    } else {
        ExtraKnockbackResult {
            attacker_velocity: input.attacker_velocity,
            attacker_sprinting: input.crit.sprinting,
            target_packet_velocity: input.target_velocity,
            target_server_velocity: input.target_velocity,
        }
    };

    AttackResult {
        total_damage,
        critical,
        sprint_knockback,
        sweep,
        exhaustion_added,
        knockback,
    }
}

/// `Player.attackStrengthTicker`, the cooldown the swing's damage is scaled by: `Player.tick`
/// (`@228-235`) adds one every tick and never clamps — `getAttackStrengthScale` clamps — and
/// `Player.onAttack` (`@75`) zeroes it. Two hits a few ticks apart are two reads of this one number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttackCharge(pub i32);

impl AttackCharge {
    /// One `Player.tick`.
    pub const fn ticked(self) -> Self { Self(self.0 + 1) }

    /// `Player.getAttackStrengthScale(float)` (`@0-17`): [`attack_strength_scale`] over the charge.
    pub fn scale(self, base_time: f32, attack_speed: f64) -> f32 {
        attack_strength_scale(self.0, base_time, attack_speed)
    }
}

/// One swing, as the two writes it makes on the attacker: [`resolve_player_attack`]'s damage chain
/// and the charge it spends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    pub attack: AttackResult,
    pub charge: AttackCharge,
}

/// `Player.attack` for one swing: the damage chain, then the cooldown `Player.onAttack` (`@75`)
/// starts. `cannotAttack` (`@0-8`) is the caller's gate — a swing it refuses never reaches the
/// reset — and `onAttack` sits before the deflection and before the damage gates, so every swing
/// that gets this far spends the charge, even one that takes nothing.
///
/// `input.hurt_succeeded` is `LivingEntity.hurtOrSimulate`'s answer, which is `LivingEntity.hurtServer
/// @184-237`'s: `true` only for a hit on a fresh window (`invulnerableTime <= 10`). A second hit
/// inside the twenty-tick window still lands its excess over `lastHurt` — that debit is
/// `core::window`'s row, not this one — but it answers `false`, so it adds no knockback, no
/// exhaustion and no sweep.
pub fn swing(input: AttackInput, next_double: impl FnMut() -> f64) -> Swing {
    Swing { attack: resolve_player_attack(input, next_double), charge: AttackCharge(0) }
}

// ---------------------------------------------------------------- shield ----
// `LivingEntity.applyItemBlocking` and its `BlocksAttacks` component. The record is the row: the
// six constants and six one-line wrappers this section used to hold were all readings of it.

/// `Math.round(seconds * 20.0f)`: the float overload, `floor(x + 0.5f)` with the addition in
/// `f32`, as the jar spells it. (`math::round` is the double overload, which widens before the
/// `+ 0.5`; the two part above 2^23.)
fn ticks(seconds: f32) -> i32 { (seconds * 20.0f32 + 0.5f32).floor() as i32 }

/// `BlocksAttacks`, the component one row per item: `blockDelaySeconds`, `disableCooldownScale`,
/// the first of its `damageReductions` (`horizontalBlockingAngle`, `base`, `factor`) and its
/// `itemDamage` (`threshold`, `base`, `factor`). What is left of the record is its `bypassedBy` (the
/// `minecraft:bypasses_shield` damage-type tag, which the damage source reads, not this) and its
/// three sounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlocksAttacks {
    pub delay_seconds: f32,
    pub cooldown_scale: f32,
    pub angle: f32,
    pub base: f32,
    pub factor: f32,
    pub item_threshold: f32,
    pub item_base: f32,
    pub item_factor: f32,
}

/// `Items.SHIELD`'s delayed `BLOCKS_ATTACKS` component, read from the live registry
/// (`lambda$static$150 @0-62`): warm-up 0.25 s, cooldown scale 1.0, one reduction — a full block
/// within 90 degrees — and one item-damage row, `3.0`/`1.0`/`1.0`.
pub const SHIELD: BlocksAttacks = BlocksAttacks {
    delay_seconds: 0.25,
    cooldown_scale: 1.0,
    angle: 90.0,
    base: 0.0,
    factor: 1.0,
    item_threshold: 3.0,
    item_base: 1.0,
    item_factor: 1.0,
};

/// `Weapon.AXE_DISABLES_BLOCKING_FOR_SECONDS`. Every axe carries
/// `Weapon{itemDamagePerAttack=2, disableBlockingForSeconds=5.0}`; the mace and the swords carry
/// `0.0` and never disable a shield.
pub const AXE_DISABLE_SECONDS: f32 = 5.0;

impl BlocksAttacks {
    /// `BlocksAttacks.blockDelayTicks` (`@0-10`): `Math.round(blockDelaySeconds * 20.0f)`, the use
    /// ticks the item must have been raised before it blocks anything.
    pub fn block_delay_ticks(self) -> i32 { ticks(self.delay_seconds) }

    /// `LivingEntity.getItemBlockingWith` offsets 48-53: blocking is active once
    /// `getUseDuration(stack, self) - useItemRemaining >= blockDelayTicks()`. `ticks_used` is that
    /// elapsed use time; the codec pins the delay non-negative.
    pub fn ready(self, ticks_used: i32) -> bool { ticks_used >= self.block_delay_ticks() }

    /// `LivingEntity.applyItemBlocking @0-210`, the gates in the jar's order: a source that deals
    /// nothing (`@0-7`), the item's `bypassedBy` tag (`@34-70`, `minecraft:bypasses_shield` — an
    /// explosion's damage type is not in it, so a shield does block a blast), a piercing arrow
    /// (`@71-101`) — then the angle (`BlocksAttacks$DamageReduction.resolve @0-14`: `angle >
    /// 0.017453292f * horizontalBlockingAngle` widened to double, so exactly-at-the-limit blocks)
    /// and the summed reductions (`resolveBlockedDamage @0-59`:
    /// `Mth.clamp(base + factor * amount, 0, amount)`). A source with no position angles past any
    /// limit (`@173-176`, the widened float pi).
    pub fn blocked(self, amount: f32, angle_rad: f64, bypassed: bool, arrow_pierce_level: i32) -> f32 {
        let limit = (0.017453292f32 * self.angle) as f64;
        if amount <= 0.0 || bypassed || arrow_pierce_level > 0 || angle_rad > limit {
            0.0
        } else {
            (self.base + self.factor * amount).clamp(0.0, amount)
        }
    }

    /// `BlocksAttacks.disableBlockingForTicks`: `s = seconds * disableCooldownScale`;
    /// `s > 0f ? Math.round(s * 20.0f) : 0`. An axe hit (5.0 s, scale 1.0) is 100 ticks; 0.02 s
    /// rounds to 0 and disables nothing, 0.025 s is 1 tick. `Player.blockUsingItem` offsets 37-63
    /// checks the attacker's raw seconds first (`LivingEntity.getSecondsToDisableBlocking`), then
    /// scales by the victim's item — the two gates coincide because that scale is never negative.
    /// `disable` then puts the victim's shield on its cooldown group for these ticks (players only)
    /// and calls `stopUsingItem`; while the group is on cooldown the shield cannot be raised.
    pub fn disable_ticks(self, disable_seconds: f32) -> i32 {
        let s = disable_seconds * self.cooldown_scale;
        if s > 0.0f32 { ticks(s) } else { 0 }
    }

    /// `BlocksAttacks.hurtBlockingItem @0-67` over `BlocksAttacks$ItemDamageFunction.apply @0-25`:
    /// only a player's blocking item wears (`@0-16` returns for every other body), and one blocked
    /// hit costs `damage < threshold ? 0 : Mth.floor(base + factor * damage)` on the stack in the
    /// used hand (`@189-204`). The shield's row is `(3.0f, 1.0f, 1.0f)`: a hit under `3.0` wears
    /// nothing and `4.5` wears `5`.
    pub fn blocking_item_damage(self, blocked: f32, is_player: bool) -> i32 {
        if !is_player || blocked < self.item_threshold {
            0
        } else {
            math::floor_f32(self.item_base + self.item_factor * blocked)
        }
    }
}

/// The incoming-angle of `LivingEntity.applyItemBlocking` offsets 108-170:
/// `angle = acos(flat_dir.dot(view))` where `flat_dir` is the horizontal
/// source-to-blocker direction normalized and `view` is the blocker's
/// `calculateViewVector(0.0f, yHeadRot)`. A damage source with no position
/// yields the float pi widened: 3.1415927410125732.
pub fn incoming_angle(view: Vec3, source_pos: Option<Vec3>, blocker_pos: Vec3) -> f64 {
    let Some(src) = source_pos else { return 3.1415927410125732f64 }; // ldc2_w #1851
    let rel = src.minus(blocker_pos);
    let flat = Vec3::new(rel.x, 0.0, rel.z).normalize();
    (flat.x * view.x + flat.y * view.y + flat.z * view.z).acos()
}

/// One hit against a body's raised item, `LivingEntity.applyItemBlocking` (`@0-257`): the facts the
/// damage source carries, the two the blocker's body answers, and the attacker's own row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IncomingHit {
    pub amount: f32,
    /// [`incoming_angle`]'s row: `acos(flat source→blocker . the blocker's view)`.
    pub angle_rad: f64,
    /// The damage type is in the item's `bypassedBy` tag (`minecraft:bypasses_shield`).
    pub bypassed: bool,
    /// An arrow's `getPierceLevel`: a piercing arrow is not blocked (`@92-101`).
    pub arrow_pierce_level: i32,
    /// `DamageTypeTags.IS_PROJECTILE`: a blocked projectile never puts the item on its cooldown
    /// (`@214-221`), which is what an arrow is.
    pub is_projectile: bool,
    /// `DamageSource.getDirectEntity() instanceof LivingEntity` (`@230-235`): only a body's own
    /// blow reaches `blockUsingItem`.
    pub direct_is_living: bool,
    /// The attacker's `Weapon.disableBlockingForSeconds` (`getSecondsToDisableBlocking @0-36`):
    /// [`AXE_DISABLE_SECONDS`] for every axe, `0.0` for a sword or a mace.
    pub disable_seconds: f32,
    /// `BlocksAttacks.hurtBlockingItem @0-16`: only a player's blocking item wears.
    pub is_player: bool,
}

/// What one blocked hit writes: the damage the item takes out of the hit, the damage the hurt chain
/// still receives, the wear the item takes, and the ticks it goes on cooldown for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemBlock {
    pub blocked: f32,
    /// `LivingEntity.hurtServer @84-88`: `amount - blocked`, the number `core::window` then reads.
    pub through: f32,
    /// `ItemStack.hurtAndBreak(itemDamage.apply(blocked))`, as the wear's count.
    pub wear: i32,
    /// `BlocksAttacks.disable`'s cooldown length; `0` when the blow cannot disable.
    pub disable_ticks: i32,
}

/// `LivingEntity.applyItemBlocking` (`@0-257`) as one row over [`BlocksAttacks::blocked`],
/// [`BlocksAttacks::blocking_item_damage`] and [`BlocksAttacks::disable_ticks`]. The caller's two
/// facts are the raise itself (`BlocksAttacks::ready`) and the attacker's weapon: an item that is
/// not raised to the warm-up blocks nothing, and a source the item's `bypassedBy` tag names is
/// passed through before the angle is read.
pub fn item_blocking(row: BlocksAttacks, hit: IncomingHit) -> ItemBlock {
    let amount = if hit.amount < 0.0 { 0.0 } else { hit.amount };
    let blocked = row.blocked(amount, hit.angle_rad, hit.bypassed, hit.arrow_pierce_level);
    // @214-251: a blocked projectile, and a blow from anything that is not a living body, reach no
    // cooldown; the axe's own row is the seconds, and `disableBlockingForTicks` floors the rest.
    let disable_ticks = if blocked > 0.0 && !hit.is_projectile && hit.direct_is_living {
        row.disable_ticks(hit.disable_seconds)
    } else {
        0
    };
    ItemBlock {
        blocked,
        through: amount - blocked,
        wear: row.blocking_item_damage(blocked, hit.is_player),
        disable_ticks,
    }
}

// ------------------------------------------------------------ sweep gate ----

/// `Player.isSweepAttack(boolean, boolean, boolean) @0-65`: the three facts the caller passes
/// (a full charge, no crit, no sprint knockback) and the four the player reads — on ground, a known
/// movement shorter than `(speed * 2.5)^2`, and a sword in the main hand.
pub fn is_sweep(strong: bool, crit: bool, sprint_knockback: bool, on_ground: bool,
                known_horizontal_sqr: f64, speed: f32, main_hand_is_sword: bool) -> bool {
    let limit = (speed as f64) * 2.5;
    strong && !crit && !sprint_knockback && on_ground && known_horizontal_sqr < limit * limit
        && main_hand_is_sword
}

// ----------------------------------------------------------- sweep fan-out --

/// `Player.doSweepAttack @190-227`: a swept body takes `LivingEntity.knockback(0.4, sin(yaw *
/// 0.017453292f), -cos(yaw * 0.017453292f), ...)` — the impulse is [`living_knockback`]'s row at
/// this strength, not a second one.
pub const SWEEP_KNOCKBACK: f64 = 0.4;

/// `Player.doSweepAttack @150-162`: `distanceToSqr(body) < 9.0`. The box the jar collects first
/// (`level.getEntitiesOfClass(LivingEntity, target.getBoundingBox().inflate(1.0, 0.25, 1.0))`) is a
/// query, not a rule; this is the reach.
pub const SWEEP_REACH_SQR: f64 = 9.0;

/// `sweeping_edge`'s attribute modifier (`data/minecraft/enchantment/sweeping_edge.json`): one
/// `add_value` of `minecraft:fraction`, numerator `Linear(1.0, 1.0)` and denominator
/// `Linear(2.0, 1.0)`, divided in float by `LevelBasedValue$Fraction.calculate @0-31` — level `n`
/// is `n / (n + 1)`. No enchantment leaves the attribute's own default, `0.0`.
pub fn sweeping_damage_ratio(level: i32) -> f32 {
    if level <= 0 { 0.0 } else { (1.0 + (level - 1) as f32) / (2.0 + (level - 1) as f32) }
}

/// `Player.doSweepAttack @32-44`: `1.0f + SWEEPING_DAMAGE_RATIO * base_damage`, in float — a sword
/// without the enchantment sweeps for exactly `1.0`.
pub fn sweep_amount(base_damage: f32, ratio: f32) -> f32 {
    1.0 + ratio * base_damage
}

/// A swept body's damage (`Player.doSweepAttack @163-175`): `getEnchantedDamage(body, amount,
/// source) * strength_scale`, and `Player.getEnchantedDamage @0-1` returns the amount — the row
/// times the charge.
pub fn sweep_damage(base_damage: f32, ratio: f32, strength_scale: f32) -> f32 {
    sweep_amount(base_damage, ratio) * strength_scale
}

/// Which body a sweep takes (`Player.doSweepAttack @100-162`): not the attacker, not the body the
/// hit landed on, not an ally, not an armour stand's marker, and inside [`SWEEP_REACH_SQR`].
pub fn is_swept(is_self: bool, is_target: bool, allied: bool, marker_armor_stand: bool,
                distance_sqr: f64) -> bool {
    !is_self && !is_target && !allied && !marker_armor_stand && distance_sqr < SWEEP_REACH_SQR
}

// ------------------------------------------------------------ mace smash ----

pub const SMASH_FALL_THRESHOLD: f64 = 1.5;   // MaceItem.SMASH_ATTACK_FALL_THRESHOLD

/// `MaceItem.canSmashAttack`: `fallDistance > 1.5 && !isFallFlying()`
/// (dcmpl/ifle, so NaN does not smash).
pub fn can_smash(fall_distance: f64, fall_flying: bool) -> bool {
    fall_distance > SMASH_FALL_THRESHOLD && !fall_flying
}

/// `MaceItem.getAttackDamageBonus` offsets 36-111: `4*fall` up to 3.0, `12 + 2*(fall - 3)` up to
/// 8.0, then `22 + fall - 8`. Written as the jar writes it: a slope table would delete no rule,
/// only move the same three tiers into an array and add the bounds it needs anyway.
pub fn smash_bonus(fall_distance: f64) -> f64 {
    if fall_distance <= 3.0 { 4.0 * fall_distance }
    else if fall_distance <= 8.0 { 12.0 + 2.0 * (fall_distance - 3.0) }
    else { 22.0 + fall_distance - 8.0 }
}

/// Density from `data/minecraft/enchantment/density.json`: effect
/// `minecraft:smash_damage_per_fallen_block`, add, linear
/// base=0.5 per_level_above_first=0.5. `MaceItem.getAttackDamageBonus` offsets
/// 135-156 add `modifyFallBasedDamage(...) * fallDistance`, i.e. the per-block
/// value times the fall distance.
pub fn density_per_fallen_block(density_level: i32) -> f32 {
    if density_level <= 0 { 0.0 } else { 0.5 + 0.5 * (density_level as f32 - 1.0) }
}

/// The mace's `Item.getAttackDamageBonus` total. Offsets 6-35 return 0 unless
/// the direct entity is a `LivingEntity` passing `canSmashAttack` (NaN or
/// gliding gives 0); the client branch (offsets 157-160) is `(float)bonus`,
/// the Density term computed in float then widened.
pub fn mace_attack_bonus(fall_distance: f64, fall_flying: bool, density_level: i32) -> f32 {
    if !can_smash(fall_distance, fall_flying) { return 0.0; }
    (smash_bonus(fall_distance) + (density_per_fallen_block(density_level) as f64) * fall_distance) as f32
}

/// Wind Burst's knockback multiplier per level, a row of
/// `data/minecraft/enchantment/wind_burst.json`: a `post_attack` `minecraft:explode` effect on the
/// attacker, radius 3.5, gated on `direct_attacker` not flying and `fall_distance >= 1.5`.
const WIND_BURST: [f32; 3] = [1.2, 1.75, 2.2];

/// Levels 1-3 are the row; above them the json's linear tail `1.5 + 0.35 * (level - 1)`; level 0
/// (an item without the enchantment) is no effect. The impulse itself is the explosion law.
pub fn wind_burst_knockback_multiplier(level: i32) -> f32 {
    WIND_BURST.get((level as i64 - 1) as usize).copied()
        .unwrap_or(if level > 3 { 1.5 + 0.35 * (level as f32 - 1.0) } else { 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every expected value below was printed by the 26.2 jar itself (`data/combat_explosion.tsv`,
    // evidence/harness-run.txt); bit-exact.

    #[test]
    fn attack_scale_sprint_slowdown_and_kb_gates() {
        // Default player attack speed 4.0 -> delay 5.0f.
        assert_eq!(attack_strength_delay(4.0), 5.0);
        assert_eq!(attack_strength_scale(5, 0.5, 4.0), 1.0);
        // Scale 0.5 (ticker = 2 -> (2 + 0.5) / 5 = 0.5): below 0.9f sprint-KB gate!
        assert_eq!(attack_strength_scale(2, 0.5, 4.0), 0.5);
        assert_eq!(base_damage_scale_factor(0.5), 0.2f32 + 0.25f32 * 0.8f32);

        let base_in = AttackInput {
            base_attack_damage: 1.0,
            enchanted_full_damage: 1.0,
            item_damage_bonus: 0.0,
            attack_strength_ticker: 5,
            attack_speed: 4.0,
            attacker_velocity: Vec3::new(0.2, 0.0, 0.4),
            attacker_known_movement: Vec3::default(),
            attacker_speed: 0.13,
            attacker_yaw: 0.0,
            crit: CritGate {
                fall_distance: 0.0,
                on_ground: true,
                on_climbable: false,
                in_water: false,
                blind: false,
                passenger: false,
                target_is_living: true,
                sprinting: true,
            },
            holding_sword: false,
            weapon_knockback: 0.0,
            target_is_living: true,
            target_is_server_player: false,
            target_on_ground: true,
            target_velocity: Vec3::default(),
            target_kb_resistance: 0.0,
            hurt_succeeded: true,
        };

        // Sprint + scale=1.0 -> extra_kb = 0.5f -> attacker slowed *(0.6, 1, 0.6) & sprint cleared!
        let r_sprint = resolve_player_attack(base_in, || 0.5);
        assert!(r_sprint.sprint_knockback);
        assert_eq!(r_sprint.knockback.attacker_velocity, Vec3::new(0.12, 0.0, 0.24));
        assert!(!r_sprint.knockback.attacker_sprinting);
        assert_eq!(r_sprint.exhaustion_added, 0.1f32);

        // Sprint + scale=0.5 -> extra_kb = 0.0 -> NO attacker slowdown and sprint stays true!
        let r_half = resolve_player_attack(AttackInput { attack_strength_ticker: 2, ..base_in }, || 0.5);
        assert!(!r_half.sprint_knockback);
        assert_eq!(r_half.knockback.attacker_velocity, Vec3::new(0.2, 0.0, 0.4));
        assert!(r_half.knockback.attacker_sprinting);
    }

    #[test]
    fn shield_warm_up_is_five_ticks() {
        // BlocksAttacks.blockDelayTicks @0-10: Math.round(0.25f * 20.0f), and the gate is `>=`.
        assert_eq!(SHIELD.block_delay_ticks(), 5);
        assert_eq!(ticks(SHIELD.delay_seconds), 5);
        assert!(SHIELD.ready(5));
        assert!(!SHIELD.ready(4));
    }

    /// One hit against a raised shield, `LivingEntity.applyItemBlocking @0-257`: what it takes out of
    /// the hit, the wear it costs, and the cooldown only a living body's own blow can reach.
    #[test]
    fn a_blocked_arrow_spends_the_shield_and_never_disables_it() {
        let arrow = IncomingHit {
            amount: 4.0,
            angle_rad: 0.5,
            bypassed: false,
            arrow_pierce_level: 0,
            is_projectile: true,
            direct_is_living: true,
            disable_seconds: 0.0,
            is_player: true,
        };
        // Wear is `Mth.floor(1.0f + 1.0f * 4.0f)` and the projectile reaches no cooldown (@214-221).
        assert_eq!(
            item_blocking(SHIELD, arrow),
            ItemBlock { blocked: 4.0, through: 0.0, wear: 5, disable_ticks: 0 }
        );
        // A piercing arrow is not blocked at all (@92-101), so the whole hit goes through and an
        // item under the 3.0f threshold wears nothing.
        assert_eq!(
            item_blocking(SHIELD, IncomingHit { arrow_pierce_level: 1, ..arrow }),
            ItemBlock { blocked: 0.0, through: 4.0, wear: 0, disable_ticks: 0 }
        );
        // A source the item's `bypassedBy` tag names passes before the angle is read (@34-70).
        assert_eq!(item_blocking(SHIELD, IncomingHit { bypassed: true, ..arrow }).blocked, 0.0);
        // The angle gate blocks at exactly 90 degrees and not a thousandth of a radian past it.
        let limit = (0.017453292f32 * SHIELD.angle) as f64;
        assert_eq!(item_blocking(SHIELD, IncomingHit { angle_rad: limit, ..arrow }).blocked, 4.0);
        assert_eq!(item_blocking(SHIELD, IncomingHit { angle_rad: limit + 1.0e-3, ..arrow }).blocked, 0.0);
        // Nothing to block is nothing written, and the amount is read at zero or above (@58-65).
        assert_eq!(item_blocking(SHIELD, IncomingHit { amount: -2.0, ..arrow }).blocked, 0.0);
        assert_eq!(item_blocking(SHIELD, IncomingHit { amount: 0.0, ..arrow }).through, 0.0);

        // An axe: a living body's own blow, no projectile, so a blocked one disables the shield for
        // `Math.round(5.0f * 20.0f)` = 100 ticks — and the same blow from a projectile does not.
        let axe = IncomingHit {
            amount: 9.0,
            angle_rad: 0.0,
            is_projectile: false,
            disable_seconds: AXE_DISABLE_SECONDS,
            ..arrow
        };
        assert_eq!(
            item_blocking(SHIELD, axe),
            ItemBlock { blocked: 9.0, through: 0.0, wear: 10, disable_ticks: 100 }
        );
        assert_eq!(item_blocking(SHIELD, IncomingHit { is_projectile: true, ..axe }).disable_ticks, 0);
        assert_eq!(item_blocking(SHIELD, IncomingHit { direct_is_living: false, ..axe }).disable_ticks, 0);
        // `hurtBlockingItem @0-16`: a body that is not a player wears nothing.
        assert_eq!(item_blocking(SHIELD, IncomingHit { is_player: false, ..axe }).wear, 0);
    }

    /// The two-hit sequence of a fist against a zombie: one charge, read twice, five ticks apart.
    #[test]
    fn two_hits_five_ticks_apart_read_one_charge() {
        let mut charge = AttackCharge::default();
        for _ in 0..5 {
            charge = charge.ticked();
        }
        assert_eq!(charge, AttackCharge(5));
        // getAttackStrengthScale(0.5f) @0-17: (0 + 0.5) / 5.0f = 0.1f, then (5 + 0.5) / 5.0f = 1.1
        // clamped to 1.0f.
        assert_eq!(AttackCharge(0).scale(0.5, 4.0), 0.1f32);
        assert_eq!(charge.scale(0.5, 4.0), 1.0f32);

        let fist = AttackInput {
            base_attack_damage: 1.0,
            enchanted_full_damage: 1.0,
            item_damage_bonus: 0.0,
            attack_strength_ticker: 5,
            attack_speed: 4.0,
            attacker_velocity: Vec3::new(0.2, 0.0, 0.4),
            attacker_known_movement: Vec3::default(),
            attacker_speed: 0.13,
            attacker_yaw: 0.0,
            crit: CritGate {
                fall_distance: 0.0,
                on_ground: true,
                on_climbable: false,
                in_water: false,
                blind: false,
                passenger: false,
                target_is_living: true,
                sprinting: true,
            },
            holding_sword: false,
            weapon_knockback: 0.0,
            target_is_living: true,
            target_is_server_player: false,
            target_on_ground: true,
            target_velocity: Vec3::default(),
            target_kb_resistance: 0.0,
            hurt_succeeded: true,
        };

        // The first swing reads charge 0: `baseDamageScaleFactor(0.1f)` is 0x3e54fdf4, and it spends
        // the charge whatever the damage turns out to be (`onAttack @75`).
        let first = swing(AttackInput { attack_strength_ticker: 0, ..fist }, || 0.5);
        assert_eq!(first.charge, AttackCharge(0));
        assert_eq!(first.attack.total_damage.to_bits(), 0x3e54_fdf4);
        assert!(!first.attack.sprint_knockback);

        // The second lands inside the twenty-tick window: `hurtServer @184-237` answers false, so the
        // damage is full strength and nothing else follows it — no exhaustion, no knockback, no
        // sweep, and the sprint the first swing would have cleared stays on.
        let second = swing(AttackInput { hurt_succeeded: false, ..fist }, || 0.5);
        assert_eq!(second.attack.total_damage, 1.0);
        assert_eq!(second.attack.exhaustion_added, 0.0);
        assert!(!second.attack.sweep);
        assert_eq!(second.attack.knockback.attacker_velocity, fist.attacker_velocity);
        assert_eq!(second.attack.knockback.target_server_velocity, fist.target_velocity);
        assert!(second.attack.knockback.attacker_sprinting);

        // The same swing on a fresh window does knock: the sprint bonus is the extra 0.5, the
        // attacker is slowed by 0.6 on xz, and the swing adds its exhaustion.
        let fresh = swing(fist, || 0.5);
        assert!(fresh.attack.sprint_knockback);
        assert_eq!(fresh.attack.exhaustion_added, ATTACK_EXHAUSTION);
        assert_eq!(fresh.attack.knockback.attacker_velocity, Vec3::new(0.12, 0.0, 0.24));
        assert!(!fresh.attack.knockback.attacker_sprinting);
        assert_ne!(fresh.attack.knockback.target_server_velocity, fist.target_velocity);
    }

    #[test]
    fn angle_gate_blocks_at_exactly_90_degrees() {
        // dots -0.01, 0.0, +0.01, 1.0 against the blocker's view vector
        let view = Vec3::new(0.0, 0.0, 1.0); // yHeadRot = 0
        let blocker = Vec3::new(0.0, 64.0, 0.0);
        let blocked = |dot: f64| {
            let src = Vec3::new((1.0 - dot * dot).sqrt(), 64.0, dot).scale(10.0);
            SHIELD.blocked(10.0, incoming_angle(view, Some(src), blocker), false, 0).to_bits()
        };
        assert_eq!([blocked(-0.01), blocked(0.0), blocked(0.01), blocked(1.0)],
                   [0, 10.0f32.to_bits(), 10.0f32.to_bits(), 10.0f32.to_bits()]);
        let pi = 3.1415927410125732f64;
        assert_eq!(incoming_angle(view, None, blocker).to_bits(), pi.to_bits());
        assert_eq!(SHIELD.blocked(10.0, pi, false, 0).to_bits(), 0.0f32.to_bits());
    }

    #[test]
    fn shield_gates_precede_the_angle() {
        // applyItemBlocking @0-101: nothing to block, the item's `bypasses_shield` tag, a piercing
        // arrow; the angle is read only after them. Explosion is not in that tag.
        assert_eq!(SHIELD.blocked(-1.0, 0.0, false, 0), 0.0);
        assert_eq!(SHIELD.blocked(10.0, 0.0, true, 0), 0.0);
        assert_eq!(SHIELD.blocked(10.0, 0.0, false, 1), 0.0);
        assert_eq!(SHIELD.blocked(10.0, 0.0, false, 0), 10.0);
    }

    #[test]
    fn blocked_hit_wears_the_shield_from_three() {
        // Items.lambda$static$150 @24-32: ItemDamageFunction(3.0f, 1.0f, 1.0f); apply @0-25 is
        // `damage < threshold ? 0 : Mth.floor(base + factor * damage)`; only a player's item wears.
        let wear = |blocked: f32| SHIELD.blocking_item_damage(blocked, true);
        assert_eq!([wear(0.0), wear(2.9999), wear(3.0), wear(4.5), wear(20.0)], [0, 0, 4, 5, 21]);
        assert_eq!(SHIELD.blocking_item_damage(10.0, false), 0);
    }

    #[test]
    fn axe_disable_is_one_hundred_ticks() {
        assert_eq!(SHIELD.disable_ticks(AXE_DISABLE_SECONDS), 100);
        // 0.02 s rounds to nothing, 0.025 s to one tick; the mace and the swords carry 0.0.
        assert_eq!([SHIELD.disable_ticks(0.02), SHIELD.disable_ticks(0.025), SHIELD.disable_ticks(0.0)], [0, 1, 0]);
    }

    #[test]
    fn crit_gate_flips_on_every_flag() {
        let base = CritGate {
            fall_distance: 1.0, on_ground: false, on_climbable: false, in_water: false,
            blind: false, passenger: false, target_is_living: true, sprinting: false,
        };
        assert!(can_critical_attack(&base));
        let flipped = [
            CritGate { fall_distance: 0.0, ..base }, CritGate { fall_distance: f64::NAN, ..base },
            CritGate { on_ground: true, ..base }, CritGate { on_climbable: true, ..base },
            CritGate { in_water: true, ..base }, CritGate { blind: true, ..base },
            CritGate { passenger: true, ..base }, CritGate { target_is_living: false, ..base },
            CritGate { sprinting: true, ..base },
        ];
        assert!(flipped.iter().all(|g| !can_critical_attack(g)));
    }

    #[test]
    fn sweep_gate_boundary_is_strict() {
        let limit = (0.1f32 as f64) * 2.5;
        // strong, crit, sprint_knockback, on_ground, known_horizontal_sqr, sword -> sweeps?
        let cases = [
            (true, false, false, true, 0.0625, true), (true, false, false, true, limit * limit, true),
            (false, false, false, true, 0.0, true), (true, true, false, true, 0.0, true),
            (true, false, true, true, 0.0, true), (true, false, false, false, 0.0, true),
            (true, false, false, true, 0.0, false),
        ];
        let swept: Vec<bool> = cases.iter()
            .map(|&(s, c, k, g, sqr, sword)| is_sweep(s, c, k, g, sqr, 0.1, sword)).collect();
        assert!(swept[0]);
        assert!(!swept[1..].iter().any(|&it| it));
    }

    #[test]
    fn sweep_amount_is_one_plus_the_ratio_times_the_base() {
        // doSweepAttack @32-44 over sweeping_edge's n/(n+1); no enchantment is the default 0.0.
        assert_eq!(sweeping_damage_ratio(0).to_bits(), 0.0f32.to_bits());
        assert_eq!(sweeping_damage_ratio(1).to_bits(), 0.5f32.to_bits());
        assert_eq!(sweeping_damage_ratio(2).to_bits(), (2.0f32 / 3.0f32).to_bits());
        assert_eq!(sweeping_damage_ratio(3).to_bits(), 0.75f32.to_bits());
        // A 6-damage sword: 1.0 unenchanted, 4.0 with Sweeping Edge I, 2.0 at half the charge.
        assert_eq!(sweep_damage(6.0, sweeping_damage_ratio(0), 1.0).to_bits(), 1.0f32.to_bits());
        assert_eq!(sweep_damage(6.0, sweeping_damage_ratio(1), 1.0).to_bits(), 4.0f32.to_bits());
        assert_eq!(sweep_damage(6.0, sweeping_damage_ratio(1), 0.5).to_bits(), 2.0f32.to_bits());
    }

    #[test]
    fn swept_body_gate_is_strict_at_nine() {
        assert!(is_swept(false, false, false, false, 8.999999));
        assert!(!is_swept(false, false, false, false, 9.0));
        let refused = [(true, false, false, false), (false, true, false, false),
                       (false, false, true, false), (false, false, false, true)];
        assert!(refused.iter().all(|&(s, t, a, m)| !is_swept(s, t, a, m, 0.0)));
    }

    #[test]
    fn mace_tiers_and_boundaries() {
        // fall, gliding, density level -> the jar's bonus
        let rows: [(f64, bool, i32, f32); 9] = [
            (1.5, false, 0, 0.0), (4.0, true, 0, 0.0), (1.51, false, 0, 6.04),
            (3.0, false, 0, 12.0), (8.0, false, 0, 22.0), (25.0, false, 0, 39.0),
            (3.0000000001, false, 0, 12.0), (8.0000000001, false, 0, 22.0),
            (6.0, false, 1, 21.0),   // Density I on a 6-block fall: 0.5 * 6 = 3 more
        ];
        for (fall, gliding, density, bonus) in rows {
            assert_eq!(mace_attack_bonus(fall, gliding, density).to_bits(), bonus.to_bits(), "fall {fall}");
        }
        assert!(!can_smash(1.5, false));
        assert!(can_smash(1.51, false));
        assert!(!can_smash(4.0, true)); // gliding
    }

    #[test]
    fn wind_burst_multiplier_table() {
        for (level, multiplier) in [(0, 0.0), (1, 1.2), (2, 1.75), (3, 2.2), (4, 2.55)] {
            assert_eq!(wind_burst_knockback_multiplier(level), multiplier, "level {level}");
        }
    }
}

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
//! | the attack charge | `clock` (a one-step-toward-a-bound read as a phase) | `attack_speed` -> delay `20 / speed`, `base_time = 0.5`, landing on 1 |
//! | the damage ramp | `scale` (one written `Add`/`Mul` chain) | `0.2 + s*s*0.8`, then `+ item_bonus`, then `* 1.5` |
//! | crit, sprint-KB, sweep | a gate: a conjunction of named facts, one spelling each | [`CritGate`] (8), [`is_sweep`] (6), [`can_smash`] (2) |
//! | the knockback | `body` (a one-shot impulse on a velocity) | damp `1/2` on xz, vertical `Keep` / `Grounded{cap 0.4}`, `0.6` on the attacker |
//! | `Entity.push` | `body` (an additive finite delta) | the three deltas |
//! | hurt time, the invulnerability window | `clock` (`COOLDOWN`, `Crossing`) -- **not here**; `core::hurt` | 20 ticks, 10 for the whole hit |
//! | reach | `ray` / a distance -- **not here**; `interact` | `block_interaction_range` 4.5, entity 3.0 |
//! | seconds -> ticks | `clock`'s own conversion, kept local until a second file asks | `* 20`, the `f32` `Math.round` |
//! | the shield | one [`BlocksAttacks`] row: its warm-up, its angle gate, its written reduction | angle limit 90 deg, delay 0.25 s, cooldown scale 1.0 |
//! | mace, density, wind burst | data rows | `3.0`/`8.0` tiers, `0.5 + 0.5*(level-1)`, `[1.2, 1.75, 2.2]` |
//!
//! The hurt pipeline (window, armour, resistance, enchantment, absorption) and reach are rows of
//! `clock` and `ray` that live in `core.rs` and `interact.rs`; `combat.rs` owns the *mouth* of the
//! pipeline (the charge and the four gates that set the amount it receives), one stage ahead of it
//! (the shield, `LivingEntity.applyItemBlocking`), and the *triggers* of its tail (exhaustion, the
//! knockback impulse). A file full of `Player.` names is not a mechanism.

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

// ---------------------------------------------------------------- shield ----
// `LivingEntity.applyItemBlocking` and its `BlocksAttacks` component. The record is the row: the
// six constants and six one-line wrappers this section used to hold were all readings of it.

/// `Math.round(seconds * 20.0f)`: the float overload, `floor(x + 0.5f)` with the addition in
/// `f32`, as the jar spells it. (`math::round` is the double overload, which widens before the
/// `+ 0.5`; the two part above 2^23.)
fn ticks(seconds: f32) -> i32 { (seconds * 20.0f32 + 0.5f32).floor() as i32 }

/// `BlocksAttacks`, the component one row per item: `blockDelaySeconds`, `disableCooldownScale`,
/// and the first of its `damageReductions` (`horizontalBlockingAngle`, `base`, `factor`). The
/// record's other fields are its `itemDamage` (a durability cost, unmodelled) and its `bypassedBy`
/// (the `minecraft:bypasses_shield` damage-type tag, which the damage source reads, not this).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlocksAttacks {
    pub delay_seconds: f32,
    pub cooldown_scale: f32,
    pub angle: f32,
    pub base: f32,
    pub factor: f32,
}

/// `Items.SHIELD`'s delayed `BLOCKS_ATTACKS` component, read from the live registry: warm-up
/// 0.25 s, cooldown scale 1.0, one reduction — a full block within 90 degrees.
pub const SHIELD: BlocksAttacks = BlocksAttacks { delay_seconds: 0.25, cooldown_scale: 1.0, angle: 90.0, base: 0.0, factor: 1.0 };

/// `Weapon.AXE_DISABLES_BLOCKING_FOR_SECONDS`. Every axe carries
/// `Weapon{itemDamagePerAttack=2, disableBlockingForSeconds=5.0}`; the mace and the swords carry
/// `0.0` and never disable a shield.
pub const AXE_DISABLE_SECONDS: f32 = 5.0;

impl BlocksAttacks {
    /// `LivingEntity.getItemBlockingWith` offsets 48-53: blocking is active once
    /// `getUseDuration(stack, self) - useItemRemaining >= blockDelayTicks()`. `ticks_used` is that
    /// elapsed use time; the codec pins the delay non-negative.
    pub fn ready(self, ticks_used: i32) -> bool { ticks_used >= ticks(self.delay_seconds) }

    /// `BlocksAttacks$DamageReduction.resolve` offsets 0-14 and `resolveBlockedDamage`
    /// offsets 0-59: the gate is `angle > (0.017453292f * horizontalBlockingAngle)` widened to
    /// double, so exactly-at-the-limit blocks; the amount is `Mth.clamp(base + factor * amount, 0,
    /// amount)` over the summed reductions. `applyItemBlocking` offsets 0-7 drop a source that
    /// deals nothing, and a source with no position (the widened float pi) angles past any limit.
    pub fn blocked(self, angle_rad: f64, amount: f32) -> f32 {
        let limit = (0.017453292f32 * self.angle) as f64;
        if amount <= 0.0 || angle_rad > limit { 0.0 }
        else { (self.base + self.factor * amount).clamp(0.0, amount) }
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

// ------------------------------------------------------------ sweep gate ----

pub fn is_sweep(strong: bool, crit: bool, sprint_knockback: bool, on_ground: bool,
                known_horizontal_sqr: f64, speed: f32, main_hand_is_sword: bool) -> bool {
    let limit = (speed as f64) * 2.5;
    strong && !crit && !sprint_knockback && on_ground && known_horizontal_sqr < limit * limit
        && main_hand_is_sword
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
        assert_eq!(ticks(SHIELD.delay_seconds), 5);
        assert!(SHIELD.ready(5));
        assert!(!SHIELD.ready(4));
    }

    #[test]
    fn angle_gate_blocks_at_exactly_90_degrees() {
        // dots -0.01, 0.0, +0.01, 1.0 against the blocker's view vector
        let view = Vec3::new(0.0, 0.0, 1.0); // yHeadRot = 0
        let blocker = Vec3::new(0.0, 64.0, 0.0);
        let blocked = |dot: f64| {
            let src = Vec3::new((1.0 - dot * dot).sqrt(), 64.0, dot).scale(10.0);
            SHIELD.blocked(incoming_angle(view, Some(src), blocker), 10.0).to_bits()
        };
        assert_eq!([blocked(-0.01), blocked(0.0), blocked(0.01), blocked(1.0)],
                   [0, 10.0f32.to_bits(), 10.0f32.to_bits(), 10.0f32.to_bits()]);
        let pi = 3.1415927410125732f64;
        assert_eq!(incoming_angle(view, None, blocker).to_bits(), pi.to_bits());
        assert_eq!(SHIELD.blocked(pi, 10.0).to_bits(), 0.0f32.to_bits());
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

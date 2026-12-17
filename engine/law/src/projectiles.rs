//! Bow, crossbow, arrow, throwable (snowball/egg), firework, fishing-hook and shulker-bullet laws, ported bit-for-bit from Mojang 26.2 `server-26.2.jar` + JOML 1.10.8.
//! Every launch is `basis::body::launch` with the item's power, inaccuracy and roll; the arrow family (`AbstractArrow`, `SpectralArrow`, `ThrownTrident`), the two
//! hurting projectiles whose rows differ from a fireball's (`DragonFireball`, `WitherSkull`) and the one projectile that steers (`ShulkerBullet`) fly the rows below.

use crate::{math, BlockPos, Vec3};
use crate::basis::body::{launch, triangle, AffineBody, Launch, ARROW, Medium, Order, THROWABLE};
use crate::items::linear;
use crate::neighbor::Direction;
use crate::pearl::{add_cooldown_end_tick, is_on_cooldown};

/// `Entity.calculateViewVector @0-67` in `f32`:
/// `(Mth.sin(-rot_b * r) * Mth.cos(rot_a * r), -Mth.sin(rot_a * r), Mth.cos(-rot_b * r) * Mth.cos(rot_a * r))`,
/// where `r = 0.017453292f` and `(rot_a, rot_b)` is `(xRot, yRot)`.
#[inline]
pub fn calculate_view_vector(x_rot: f32, y_rot: f32) -> (f32, f32, f32) {
    let v = math::calculate_view_vector(y_rot, x_rot);
    (v.x as f32, v.y as f32, v.z as f32)
}

/// `Entity.calculateUpVector @0-10`: `calculateViewVector(x_rot - 90.0f, y_rot)`.
#[inline]
pub fn calculate_up_vector(x_rot: f32, y_rot: f32) -> (f32, f32, f32) { calculate_view_vector(x_rot - 90.0f32, y_rot) }

/// The shape every projectile sound pitch takes: `a / (draw * b + c)`, one draw on the random the row
/// names and the row's own three constants. The bow and the crossbow fan add their own term on top.
#[inline]
fn pitch(a: f32, draw: f32, b: f32, c: f32) -> f32 { a / (draw * b + c) }

// ============================================================================
// BowItem
// ============================================================================

/// `BowItem.releaseUsing @57-60`: minimum release power threshold in `f64`.
pub const BOW_MIN_RELEASE_POWER: f64 = 0.1;
/// `BowItem.releaseUsing @114`: `power * 3.0f`.
pub const BOW_VELOCITY_SCALE: f32 = 3.0;
/// `BowItem.releaseUsing @117`: inaccuracy passed to `shoot`.
pub const BOW_INACCURACY: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BowRelease {
    pub power: f32,
    pub speed: f32,
    pub crit: bool,
}

/// `BowItem.getPowerForTime @0-26`:
/// `f = (float)draw_ticks / 20.0f; f = (f*f + f*2.0f) / 3.0f; if (f > 1.0f) f = 1.0f;`
/// — no lower clamp.
#[inline]
pub fn bow_power_for_time(draw_ticks: i32) -> f32 {
    let f = draw_ticks as f32 / 20.0f32;
    ((f * f + f * 2.0f32) / 3.0f32).min(1.0f32)
}

/// `BowItem.releaseUsing @54-65`: releases iff `(double)power >= 0.1d`.
#[inline]
pub const fn bow_releases(power: f32) -> bool { (power as f64) >= BOW_MIN_RELEASE_POWER }

/// `BowItem.releaseUsing @112-116`: `power * 3.0f`.
#[inline]
pub const fn bow_launch_speed(power: f32) -> f32 { power * BOW_VELOCITY_SCALE }

/// `BowItem.releaseUsing @117-121`: crit arrow iff `power == 1.0f`.
#[inline]
pub const fn bow_is_crit(power: f32) -> bool { power == 1.0f32 }

/// Evaluates `BowItem.releaseUsing` for `charge_ticks = 72000 - time_left`.
#[inline]
pub fn bow_release(charge_ticks: i32) -> Option<BowRelease> {
    let power = bow_power_for_time(charge_ticks);
    bow_releases(power).then(|| BowRelease { power, speed: bow_launch_speed(power), crit: bow_is_crit(power) })
}

/// `BowItem.getUseDuration @0-2`: `72000`.
pub const BOW_USE_DURATION: i32 = 72000;
/// `BowItem.MAX_DRAW_DURATION`: the divisor `getPowerForTime` reads, and the tick a full draw lands on.
pub const BOW_MAX_DRAW_DURATION: i32 = 20;
/// `BowItem.DEFAULT_RANGE`.
pub const BOW_DEFAULT_RANGE: i32 = 15;
/// `Items.<clinit> @9624`: `durability(384)`.
pub const BOW_DURABILITY: i32 = 384;
/// `BowItem.releaseUsing @157`: the shot's sound, `volume 1.0f`.
pub const BOW_SOUND_VOLUME: f32 = 1.0;

/// What a `use` answers when the item does not throw: `startUsingItem` with `CONSUME`, a shot from a loaded crossbow, or `FAIL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseOutcome {
    /// `Player.startUsingItem(hand)` and `InteractionResult.CONSUME`.
    StartUsing,
    /// `CrossbowItem.use @33-52`: a loaded crossbow performs its shot on the use itself.
    Shoot,
    /// `InteractionResult.FAIL`.
    Fail,
}

/// What every `ProjectileWeaponItem.use` answers, as one row: a loaded crossbow shoots on the use itself (`CrossbowItem.use @33-52`), a hand holding a projectile
/// starts using it (`Player.startUsingItem`, `InteractionResult.CONSUME`), and a hand holding neither answers `FAIL`.
#[inline]
pub const fn use_outcome(loaded: bool, has_projectile: bool, has_infinite_materials: bool) -> UseOutcome {
    if loaded { UseOutcome::Shoot } else if has_projectile || has_infinite_materials { UseOutcome::StartUsing } else { UseOutcome::Fail }
}

/// `BowItem.use @0-50`:
/// `flag = !player.getProjectile(stack).isEmpty(); if (!hasInfiniteMaterials && !flag) return FAIL;` else the hand
/// starts using the bow.
#[inline]
pub const fn bow_use(has_projectile: bool, has_infinite_materials: bool) -> UseOutcome {
    use_outcome(false, has_projectile, has_infinite_materials)
}

/// `BowItem.releaseUsing @151-181`: `pitch(1.0f, draw, 0.4f, 1.2f) + power * 0.5f` — one draw on the level's
/// random, taken after the shot, so the projectile's own six come first.
#[inline]
pub fn bow_sound_pitch(draw: f32, power: f32) -> f32 { pitch(1.0, draw, 0.4, 1.2) + power * 0.5f32 }

// ============================================================================
// CrossbowItem & ProjectileWeaponItem
// ============================================================================

/// `CrossbowItem.MAX_CHARGE_DURATION`.
pub const CROSSBOW_BASE_CHARGE_SECONDS: f32 = 1.25;
/// `quick_charge.json`: `crossbow_charge_time` adds `-0.25` per level (`linear`).
pub const CROSSBOW_QUICK_CHARGE_PER_LEVEL: f32 = -0.25;
/// `CrossbowItem.ARROW_POWER`.
pub const CROSSBOW_ARROW_POWER: f32 = 3.15;
/// `CrossbowItem.FIREWORK_POWER`.
pub const CROSSBOW_FIREWORK_POWER: f32 = 1.6;

/// `EnchantmentHelper.modifyCrossbowChargingTime @0-28` with `quick_charge.json`: unenchanted is the bare base, otherwise
/// `max(0.0f, 1.25f + <the level row>)` — `-0.25` at level 1, `-0.5` at level 2, the same `linear` row every enchantment in this file
/// is read through.
#[inline]
pub fn crossbow_charging_time_seconds(quick_charge_level: u8) -> f32 {
    if quick_charge_level == 0 { return CROSSBOW_BASE_CHARGE_SECONDS; }
    let per = CROSSBOW_QUICK_CHARGE_PER_LEVEL;
    (CROSSBOW_BASE_CHARGE_SECONDS + linear(per, per, quick_charge_level as i32)).max(0.0f32)
}

/// `CrossbowItem.getChargeDuration @0-17`: `Mth.floor(modifyCrossbowChargingTime * 20.0f)`. Quick Charge `0..=3` ->
/// `25 / 20 / 15 / 10` ticks.
#[inline]
pub fn crossbow_charge_duration(quick_charge_level: u8) -> i32 { math::floor_f32(crossbow_charging_time_seconds(quick_charge_level) * 20.0f32) }

/// `CrossbowItem.getShootingPower @0-15`: `1.6f` if firework rocket is loaded, else `3.15f`.
#[inline]
pub const fn crossbow_shooting_power(is_firework: bool) -> f32 { if is_firework { CROSSBOW_FIREWORK_POWER } else { CROSSBOW_ARROW_POWER } }

/// `CrossbowItem.getUseDuration @0-2`: `72000`.
pub const CROSSBOW_USE_DURATION: i32 = 72000;
/// `CrossbowItem.DEFAULT_RANGE`.
pub const CROSSBOW_DEFAULT_RANGE: i32 = 8;
/// `Items.<clinit> @18106`: `durability(465)`.
pub const CROSSBOW_DURABILITY: i32 = 465;
/// `CrossbowItem.MOB_ARROW_POWER`: the speed a mob's crossbow shoots its arrow at.
pub const CROSSBOW_MOB_ARROW_POWER: f32 = 1.6;
/// `CrossbowItem.START_SOUND_PERCENT` and `MID_SOUND_PERCENT`: where along the charge the two loading sounds land.
pub const CROSSBOW_START_SOUND_PERCENT: f32 = 0.2;
pub const CROSSBOW_MID_SOUND_PERCENT: f32 = 0.5;

/// `CrossbowItem.use @0-87`: a loaded crossbow shoots on the use itself; an unloaded one holding ammo resets its two sound flags and starts the charge; with
/// neither it answers `FAIL` — `use_outcome`'s row with the two sound flags its own.
#[inline]
pub fn crossbow_use(loaded: bool, has_projectile: bool) -> UseOutcome { use_outcome(loaded, has_projectile, false) }

/// `CrossbowItem.getPowerForTime @0-34`: `charge_ticks / charge_duration` in `f32`, clamped above at `1.0f` and never below — the crossbow's charge
/// is the bow's curve without the square.
#[inline]
pub fn crossbow_charge_progress(charge_ticks: i32, charge_duration: i32) -> f32 {
    let f = charge_ticks as f32 / charge_duration as f32;
    if f > 1.0f32 { 1.0f32 } else { f }
}

/// `CrossbowItem.releaseUsing @0-35`: it releases iff the charge is full and the crossbow is loaded — the shot itself is the next `use`, not the release.
#[inline]
pub const fn crossbow_releases(progress: f32, is_charged: bool) -> bool { progress >= 1.0f32 && is_charged }

/// `CrossbowItem.onUseTick @122-159` with `tryLoadProjectiles @0-35`: a full charge draws the ammo into `CHARGED_PROJECTILES` when the crossbow was not
/// already loaded, and the end sound plays only when that draw held something.
#[inline]
pub const fn crossbow_loads(progress: f32, is_charged: bool) -> bool { progress >= 1.0f32 && !is_charged }

/// `CrossbowItem.getShotPitch @0-22` and `getRandomShotPitch @0-32`: the fan's first projectile is `1.0f`; each later one takes one draw on the shooter's
/// random — `0.63f` on an odd index, `0.43f` on an even one, plus `pitch(1.0f, draw, 0.5f, 1.8f)`.
#[inline]
pub fn crossbow_shot_pitch(index: usize, draw: f32) -> f32 {
    if index == 0 { return 1.0f32; }
    [0.43f32, 0.63f32][index % 2] + pitch(1.0, draw, 0.5, 1.8)
}

/// `ProjectileWeaponItem.getDurabilityUse @0-2` (one point) and `CrossbowItem.getDurabilityUse @0-15` (three for a firework rocket): what one projectile
/// takes off the weapon, through `items::durability_change`.
#[inline]
pub const fn weapon_durability_use(is_firework: bool) -> i32 { if is_firework { 3 } else { 1 } }

/// `ProjectileWeaponItem.useAmmo @0-123`: what one projectile takes from the ammo stack — none for the intangible copies `draw` hands every projectile after
/// the first, for an infinite-materials shooter, off the server, or for `infinity.json`'s `ammo_use set 0`; otherwise one.
#[inline]
pub const fn ammo_use(
    intangible: bool,
    has_infinite_materials: bool,
    is_server: bool,
    infinite_quiver: bool,
) -> i32 {
    if intangible || has_infinite_materials || !is_server || infinite_quiver { 0 } else { 1 }
}

/// `EnchantmentHelper.processProjectileCount` with `multishot.json`'s `projectile_count add 2.0`: a `draw` hands two more copies than the one it starts
/// from.
#[inline]
pub const fn projectile_count(multishot_level: u8) -> i32 { if multishot_level > 0 { 3 } else { 1 } }

/// `ProjectileWeaponItem.shoot @10-125`: computes the yaw/axis fan angle (degrees) for the `index`-th of `count` projectiles. With
/// `count = 3, spread_degrees = 10.0` (Multishot I), indices `0, 1, 2` yield `0.0, -10.0, +10.0`.
#[inline]
pub fn projectile_fan_angle(index: usize, count: usize, spread_degrees: f32) -> f32 {
    let step = if count == 1 {
        0.0f32
    } else {
        2.0f32 * spread_degrees / (count - 1) as f32
    };
    let base = ((count - 1) % 2) as f32 * step / 2.0f32;
    let sign = if index % 2 == 0 { 1.0f32 } else { -1.0f32 };
    base + sign * (((index + 1) / 2) as f32) * step
}

/// Multishot fan angles `[0.0, -spread_degrees, +spread_degrees]` in spawn order (`[0.0, -10.0, 10.0]` for Multishot I).
#[inline]
pub fn crossbow_multishot_angles(spread_degrees: f32) -> [f32; 3] { std::array::from_fn(|index| projectile_fan_angle(index, 3, spread_degrees)) }

/// `org.joml.Quaternionf.setAngleAxis(DDDD) @0-54` with `org.joml.Math.cosFromSinInternal(DD)`, then
/// `Quaternionf.transform(FFFLorg/joml/Vector3f) @0-262` through `org.joml.Math.fma` — unfused, since default
/// `org.joml.Options.USE_MATH_FMA == false` leaves `Runtime.HAS_Math_fma` false (`a * b + c`).
fn joml_rotate_about_axis(v: (f32, f32, f32), angle: f64, (ax, ay, az): (f64, f64, f64)) -> (f32, f32, f32) {
    // `setAngleAxis`: the half-angle sine, and the cosine it derives, sign-taken by the reduced angle.
    let half = angle * 0.5f64;
    let sin = half.sin();
    let mut cos = (1.0f64 - sin * sin).sqrt();
    let a = half + 1.5707963267948966f64;
    let two_pi = 6.283185307179586f64;
    let mut reduced = a - ((a / two_pi) as i32) as f64 * two_pi;
    if reduced < 0.0f64 { reduced += two_pi; }
    if reduced >= 3.141592653589793f64 { cos = -cos; }
    let (qx, qy, qz, qw) = ((ax * sin) as f32, (ay * sin) as f32, (az * sin) as f32, cos as f32);
    // `transform`: the rotation matrix `I + 2w[q]x + 2[q]x²` over the quaternion's own norm.
    let (x, y, z) = v;
    let (xx, yy, zz, ww) = (qx * qx, qy * qy, qz * qz, qw * qw);
    let (xy, xz, yz) = (qx * qy, qx * qz, qy * qz);
    let (xw, zw, yw) = (qx * qw, qz * qw, qy * qw);
    let inv = 1.0f32 / (xx + yy + zz + ww);
    (
        ((xx - yy - zz + ww) * inv) * x
            + ((2.0f32 * (xy - zw) * inv) * y + 2.0f32 * (xz + yw) * inv * z),
        (2.0f32 * (xy + zw) * inv) * x
            + (((yy - xx - zz + ww) * inv) * y + 2.0f32 * (yz - xw) * inv * z),
        (2.0f32 * (xz - yw) * inv) * x
            + ((2.0f32 * (yz + xw) * inv) * y + (zz - xx - yy + ww) * inv * z),
    )
}

/// `CrossbowItem.shootProjectile @91-173` (non-targeted player shot): rotates `view = calculateViewVector(xRot, yRot)` by
/// `angle_deg * 0.017453292f` radians around `up = calculateUpVector(xRot, yRot)` via JOML `Quaternionf`, then calls
/// `Projectile.shoot(shot.x, shot.y, shot.z, speed, inaccuracy)` (note: crossbow does NOT add shooter `knownMovement`).
pub fn crossbow_launch(x_rot: f32, y_rot: f32, angle_deg: f32, speed: f32, inaccuracy: f32, draws: [f64; 6]) -> Launch {
    let up = calculate_up_vector(x_rot, y_rot);
    let view = calculate_view_vector(x_rot, y_rot);
    let shot = joml_rotate_about_axis(view, (angle_deg * 0.017453292f32) as f64, (up.0 as f64, up.1 as f64, up.2 as f64));
    Launch::along(Vec3::new(shot.0 as f64, shot.1 as f64, shot.2 as f64), speed, inaccuracy, draws)
}

// ============================================================================
// AbstractArrow
// ============================================================================

/// `AbstractArrow.<init> @24`.
pub const ARROW_BASE_DAMAGE: f64 = 2.0;
/// `AbstractArrow.tickDespawn @14`.
pub const ARROW_DESPAWN_TICKS: i32 = 1200;
/// `AbstractArrow.onHitBlock @157`.
pub const ARROW_SHAKE_TIME: i32 = 7;
/// `AbstractArrow.onHitBlock @93`: `(double) 0.05f` = `0.05000000074505806`.
pub const ARROW_STICK_BACKOFF: f64 = 0.05f32 as f64;
/// `AbstractArrow.onHitEntity @104`.
pub const ARROW_MAX_DAMAGE: f64 = 2.147483647E9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArrowState {
    pub pos: Vec3,
    pub vel: Vec3,
    pub in_ground: bool,
    pub in_ground_time: i32,
    pub shake_time: i32,
    pub life: i32,
    pub crit: bool,
    pub pierce_level: u8,
    pub base_damage: f64,
}

impl Default for ArrowState {
    fn default() -> Self {
        Self { pos: Vec3::default(), vel: Vec3::default(), in_ground: false, in_ground_time: 0,
               shake_time: 0, life: 0, crit: false, pierce_level: 0, base_damage: ARROW_BASE_DAMAGE }
    }
}

/// `AbstractArrow.tick @13-583` (free flight / grounded ageing, no block or entity hit): `shake_time` cools; a grounded arrow ages (`tickDespawn` at
/// `life >= 1200`) and counts its ground time; a flying one moves by the PRE-drag velocity — water inertia `0.6f` before the move (`@279-290`),
/// `pos += d` (`@526-546`), air drag `0.99f` after it when `!in_water_after` (`@549-561`), gravity `0.05d` last (`@564-576`). Returns `true` while alive.
pub fn arrow_free_tick(arrow: &mut ArrowState, in_water_before: bool, in_water_after: bool) -> bool {
    crate::basis::clock::COOLDOWN.cool(&mut arrow.shake_time);
    if arrow.in_ground {
        arrow.life += 1;
        arrow.in_ground_time += 1;
        return arrow.life < ARROW_DESPAWN_TICKS;
    }
    arrow.in_ground_time = 0;
    let medium = Medium::Crossing { water_before: in_water_before, water_after: in_water_after };
    arrow.pos = ARROW.advance(Order::GravityMoveDrag, &mut arrow.vel, medium, 1.0, |delta| arrow.pos.plus(delta));
    true
}

/// `java.lang.Math.signum(double)`: preserves `0.0` / `-0.0` / `NaN` (unlike Rust `f64::signum`).
#[inline]
fn java_signum(d: f64) -> f64 { if d.is_nan() || d == 0.0 { d } else if d < 0.0 { -1.0 } else { 1.0 } }

/// `AbstractArrow.onHitBlock @56-183`: backs off `(float)0.05f` (`0.05000000074505806`) along each `Math.signum(vel)` axis, zeroes velocity, sets
/// `in_ground = true`, `shake_time = 7`, and clears `crit` and `pierce_level`.
pub fn arrow_hit_block(arrow: &mut ArrowState) {
    let back = Vec3::new(java_signum(arrow.vel.x), java_signum(arrow.vel.y), java_signum(arrow.vel.z)).scale(ARROW_STICK_BACKOFF);
    arrow.pos = arrow.pos.minus(back);
    arrow.vel = Vec3::default();
    arrow.in_ground = true;
    arrow.shake_time = ARROW_SHAKE_TIME;
    arrow.crit = false;
    arrow.pierce_level = 0;
}

/// `AbstractArrow.onHitEntity @89-96` with `power.json` (`add`, `linear { base: 1.0, per_level_above_first: 0.5 }`):
/// widens/narrows `(float) base_damage`, adds the level row in `f32`, widens back to `f64`.
#[inline]
pub fn arrow_power_base_damage(base_damage: f64, power_level: u8) -> f64 {
    if power_level == 0 { base_damage } else { ((base_damage as f32) + linear(1.0, 0.5, power_level as i32)) as f64 }
}

/// `AbstractArrow.onHitEntity @98-113`: `Mth.ceil(Mth.clamp((double) speed_f32 * base_damage, 0.0, 2.147483647E9))`.
#[inline]
pub fn arrow_damage_from_speed(speed_f32: f32, base_damage: f64) -> i32 {
    math::ceil((speed_f32 as f64 * base_damage).clamp(0.0f64, ARROW_MAX_DAMAGE))
}

/// `AbstractArrow.onHitEntity @10-113`: truncates `vel.length()` to `f32` before multiplying by `base_damage`.
#[inline]
pub fn arrow_damage(vel: Vec3, base_damage: f64) -> i32 {
    arrow_damage_from_speed(vel.length_sqr().sqrt() as f32, base_damage)
}

/// `AbstractArrow.onHitEntity @203-208`: exclusive upper bound for `random.nextInt(damage / 2 + 2)`.
#[inline]
pub const fn arrow_crit_bonus_bound(damage: i32) -> i32 { damage / 2 + 2 }

/// `AbstractArrow.onHitEntity @199-230`: `Math.min((long)crit_roll + (long)damage, 2147483647L)`.
#[inline]
pub fn arrow_crit_damage(damage: i32, crit_roll: i32) -> i32 { ((crit_roll as i64) + (damage as i64)).min(2_147_483_647) as i32 }

/// `AbstractArrow.doKnockback @28-44` with `punch.json` (`add`, `linear { base: 1.0, per_level_above_first: 1.0 }`).
#[inline]
pub fn arrow_punch_knockback(punch_level: u8) -> f32 { if punch_level == 0 { 0.0f32 } else { linear(1.0, 1.0, punch_level as i32) } }

/// `AbstractArrow.doKnockback @46-120`:
/// `imp = normalize(v * (1, 0, 1)) * (knockback * 0.6 * max(0, 1 - knockback_resistance))`;
/// when `knockback > 0 && imp.lengthSqr() > 0`, applies `target.push(imp.x, 0.1, imp.z)`.
pub fn arrow_punch_push(velocity: Vec3, knockback: f32, knockback_resistance: f64) -> Option<Vec3> {
    let kb = knockback as f64;
    if kb <= 0.0 { return None; }
    let resist = (1.0f64 - knockback_resistance).max(0.0f64);
    let imp = velocity.multiply(Vec3::new(1.0, 0.0, 1.0)).normalize().scale(kb * 0.6f64 * resist);
    (imp.length_sqr() > 0.0f64).then(|| Vec3::new(imp.x, 0.1f64, imp.z))
}

/// `AbstractArrow.onHitBlock @123-148` and `onHitEntity @552-578`: the hit's own sound is pitched `pitch(1.2f, draw, 0.2f, 0.9f)` — one draw on
/// the arrow's own random, taken when the hit lands.
#[inline]
pub fn arrow_hit_pitch(draw: f32) -> f32 { pitch(1.2, draw, 0.2, 0.9) }

/// `AbstractArrow.onHitEntity @268-284`: a burning arrow ignites what it hits for `5.0f` seconds — an enderman excepted, which takes the damage and no fire.
pub const ARROW_IGNITE_SECONDS: f32 = 5.0;

/// `AbstractArrow.onHitEntity @156-191`: a piercing arrow discards once its ignore set is full — the jar compares
/// `size() >= pierceLevel + 1`, and it compares it *before* adding the body it has just hit, so a level-1 arrow stops at the second body.
#[inline]
pub const fn arrow_pierce_spent(ignored: usize, pierce_level: u8) -> bool { ignored >= pierce_level as usize + 1 }

/// `AbstractArrow.canHitEntity @42-76`: a body the pierce set already holds is not hit again.
#[inline]
pub fn arrow_pierce_hits(ignored: &[u64], id: u64) -> bool { !ignored.contains(&id) }

/// `AbstractArrow.tick @398-484`: the facing a flying arrow turns toward — `yRot` toward `Mth.atan2(vx, vz) * 57.2957763671875` (both
/// components negated while the arrow is no-physics) and `xRot` toward `Mth.atan2(vy, horizontalDistance) * 57.2957763671875`, each through
/// `Projectile.lerpRotation`.
pub fn arrow_face(x_rot: f32, y_rot: f32, vel: Vec3, no_physics: bool) -> (f32, f32) {
    let deg = 57.295_776_367_187_5f64;
    let (x, z) = if no_physics { (-vel.x, -vel.z) } else { (vel.x, vel.z) };
    let f6 = (math::atan2(x, z) * deg) as f32;
    let f7 = (math::atan2(vel.y, vel.horizontal_sqr().sqrt()) * deg) as f32;
    (
        crate::basis::body::lerp_rotation(x_rot, f7),
        crate::basis::body::lerp_rotation(y_rot, f6),
    )
}

/// `AbstractArrow.shouldFall @0-43`: the box the jar inflates an arrow's own point by.
pub const ARROW_FALL_INFLATE: f64 = 0.06;

/// `AbstractArrow.shouldFall @0-43`: `isInGround() && level.noCollision(aabb.inflate(0.06))`; the collision answer is the caller's, the gate is the
/// row's.
#[inline]
pub const fn arrow_should_fall(in_ground: bool, collides: bool) -> bool { in_ground && !collides }

/// `AbstractArrow.startFalling @0-65`: `velocity.multiply(nextFloat() * 0.2f, …)` per axis in x, y, z order — each product taken in `f32`
/// and widened, three draws on the arrow's own random.
pub fn arrow_start_falling(vel: Vec3, draws: [f32; 3]) -> Vec3 {
    Vec3::new(vel.x * (draws[0] * 0.2f32) as f64, vel.y * (draws[1] * 0.2f32) as f64, vel.z * (draws[2] * 0.2f32) as f64)
}

/// `Arrow.EXPOSED_POTION_DECAY_TIME`: a potion arrow that has lain this long turns back into a plain one.
pub const ARROW_POTION_DECAY_TIME: i32 = 600;

/// `Arrow.tick @46-106`:
/// `isInGround() && inGroundTime != 0 && potion != PotionContents.EMPTY && inGroundTime >= 600`.
#[inline]
pub const fn arrow_potion_wears_off(in_ground: bool, in_ground_time: i32, has_potion: bool) -> bool {
    in_ground && in_ground_time != 0 && has_potion && in_ground_time >= ARROW_POTION_DECAY_TIME
}

// ============================================================================
// SpectralArrow
// ============================================================================

/// `SpectralArrow.DEFAULT_DURATION`: every constructor sets `duration = 200`.
pub const SPECTRAL_GLOW_DURATION: i32 = 200;
/// `SpectralArrow.doPostHurtEffects @5-27`: `GLOWING` at amplifier `0`.
pub const SPECTRAL_GLOW_AMPLIFIER: u8 = 0;

/// `SpectralArrow.doPostHurtEffects @0-31`: the effect one spectral hit leaves, `(ticks, amplifier)` — the arrow's whole difference from an arrow of the
/// same flight.
#[inline]
pub const fn spectral_glow() -> (i32, u8) { (SPECTRAL_GLOW_DURATION, SPECTRAL_GLOW_AMPLIFIER) }

// ============================================================================
// ThrownTrident
// ============================================================================

/// `ThrownTrident.WATER_INERTIA` (`0.99f`, where an arrow holds `0.6f`): the water barely slows a trident, which is what lets a loyal one fly home through a lake.
pub const TRIDENT_WATER_INERTIA: f32 = 0.99;
/// `ThrownTrident.onHitEntity @5`: `8.0f`.
pub const TRIDENT_DAMAGE: f32 = 8.0;
/// `ThrownTrident.tick @0-10`: `inGroundTime > 4` marks the trident as having dealt its damage.
pub const TRIDENT_SETTLED_TICKS: i32 = 4;
/// `ThrownTrident.getLoyaltyFromItem @20-29`: the acceleration clamped into a byte, `0..=127`.
pub const TRIDENT_LOYALTY_MAX: i32 = 127;
/// `ThrownTrident.tick @192-198`: the return's speed per loyalty level, `0.05 * loyalty`.
pub const TRIDENT_RETURN_SPEED: f64 = 0.05;
/// `ThrownTrident.tick @200-223`: the velocity keeps `0.95` of itself before the pull is added.
pub const TRIDENT_RETURN_DRAG: f64 = 0.95;
/// `ThrownTrident.tick @173-184`: the lift above the owner's feet, `vec.y * 0.015 * loyalty`.
pub const TRIDENT_RETURN_RISE: f64 = 0.015;

/// `ThrownTrident`: the arrow's gravity and air drag with the trident's own water inertia.
pub const TRIDENT: AffineBody = AffineBody { water_drag: TRIDENT_WATER_INERTIA, ..ARROW };

/// `ThrownTrident.getLoyaltyFromItem @0-32`: `(byte) Mth.clamp(getTridentReturnToOwnerAcceleration, 0, 127)` on the server, `0` off it.
#[inline]
pub const fn trident_loyalty(acceleration: i32) -> u8 {
    if acceleration < 0 { 0 } else if acceleration > TRIDENT_LOYALTY_MAX { TRIDENT_LOYALTY_MAX as u8 } else { acceleration as u8 }
}

/// `ThrownTrident.tick @0-10`: `inGroundTime > 4`.
#[inline]
pub const fn trident_settled(in_ground_time: i32) -> bool { in_ground_time > TRIDENT_SETTLED_TICKS }

/// `ThrownTrident.tick @35-57`: the return runs for a loyal trident once it has dealt damage or lost its physics, and only while it still has an owner.
#[inline]
pub const fn trident_returns(loyalty: u8, dealt_damage: bool, no_physics: bool, has_owner: bool) -> bool {
    loyalty > 0 && (dealt_damage || no_physics) && has_owner
}

/// `ThrownTrident.isAcceptibleReturnOwner @0-35` (the jar's spelling): an owner that is there, alive, and not a spectator.
#[inline]
pub const fn trident_acceptable_owner(has_owner: bool, alive: bool, spectator_server_player: bool) -> bool {
    has_owner && alive && !spectator_server_player
}

/// What one loyalty tick leaves: the position the trident is held at and the velocity it flies on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TridentReturn {
    pub pos: Vec3,
    pub vel: Vec3,
}

/// `ThrownTrident.tick @147-223`: the trident is re-centred on its owner's x and z, lifted `vec.y * 0.015 * loyalty` above the owner's
/// feet, and its velocity becomes `v * 0.95 + normalize(vec) * (0.05 * loyalty)`, where `vec` is the owner's eye less
/// the position the trident held before the tick.
pub fn trident_return_step(pos: Vec3, vel: Vec3, owner_feet: Vec3, owner_eye: Vec3, loyalty: u8) -> TridentReturn {
    let vec = owner_eye.minus(pos);
    let speed = TRIDENT_RETURN_SPEED * loyalty as f64;
    let lifted = owner_feet.y + vec.y * TRIDENT_RETURN_RISE * loyalty as f64;
    TridentReturn { pos: Vec3::new(owner_feet.x, lifted, owner_feet.z), vel: vel.scale(TRIDENT_RETURN_DRAG).plus(vec.normalize().scale(speed)) }
}

/// `ThrownTrident.tick @120-146`: a trident whose owner is not a player is consumed once its eye is within `bbWidth + 1.0` of it (`Vec3.distanceTo`,
/// so the root of the squared distance).
pub fn trident_within_reach(pos: Vec3, owner_eye: Vec3, owner_width: f32) -> bool {
    pos.minus(owner_eye).length_sqr().sqrt() < owner_width as f64 + 1.0
}

/// `ThrownTrident.onHitEntity @164-195`: after the hit the trident deflects and its velocity keeps `(0.02, 0.2, 0.02)`.
#[inline]
pub fn trident_deflected(vel: Vec3) -> Vec3 { vel.multiply(Vec3::new(0.02, 0.2, 0.02)) }

/// `ThrownTrident.tickDespawn @0-35`: `super.tickDespawn()` runs unless the trident is collectable and loyal — a loyal trident never times out of the world.
#[inline]
pub const fn trident_despawns(pickup_allowed: bool, loyalty: u8) -> bool { !(pickup_allowed && loyalty > 0) }

/// `ThrownTrident.tryPickup @0-42`: the arrow's own pickup, or — no-physics and still owned by the player touching it — straight into that player's
/// inventory.
pub fn trident_try_pickup(super_pickup: bool, no_physics: bool, owned_by_player: bool, add: impl FnOnce() -> bool) -> bool {
    super_pickup || (no_physics && owned_by_player && add())
}

/// `ThrownTrident.playerTouch @0-20`: a trident answers the touch of its owner only, and of anyone while it has no owner at all.
#[inline]
pub const fn trident_takes_touch(owned_by_player: bool, has_owner: bool) -> bool { owned_by_player || !has_owner }

// ============================================================================
// ThrowableProjectile (Snowball, ThrownEgg, shared with EnderPearl)
// ============================================================================

/// `SnowballItem.PROJECTILE_SHOOT_POWER` & `EggItem.use @74`.
pub const SNOWBALL_SHOOT_POWER: f32 = 1.5;

/// `ThrowableItemProjectile.<init> @30-36`: `(owner.getX(), owner.getEyeY() -
/// 0.10000000149011612, owner.getZ())` — the eye drop every `ThrowableItemProjectile` spawns at,
/// which is the row the ender pearl's `PEARL_SPAWN_EYE_DROP` carries too.
pub const THROWABLE_SPAWN_EYE_DROP: f64 = 0.1f32 as f64;
/// `EggItem.use @27`: the throw's sound is played at `volume 0.5f`; its pitch is
/// `0.4f / (level.random.nextFloat() * 0.4f + 0.8f)`.
pub const THROW_SOUND_VOLUME: f32 = 0.5;

/// The row every projectile with no water gravity of its own states: `getDefaultGravity`, `getAirDrag` (the vertical drag is its twin) and `applyInertia`'s water
/// factor.
const fn flying(gravity: f64, inertia: f32, water_drag: f32) -> AffineBody {
    AffineBody { gravity, water_gravity: None, air_drag: inertia, drag_y: inertia, water_drag }
}

/// `ThrownExperienceBottle.getDefaultGravity @0-3`: `0.07d`, over `ThrowableProjectile`'s `getAirDrag` `0.99f` and `applyInertia`'s water `0.8f`.
pub const EXPERIENCE_BOTTLE_BODY: AffineBody = flying(0.07, 0.99, 0.8);
/// `AbstractThrownPotion.getDefaultGravity @0-3`: `0.05d`, over the same drags.
pub const POTION_BODY: AffineBody = flying(0.05, 0.99, 0.8);
/// `AbstractWindCharge`: `accelerationPower 0.0d` and `getInertia`/`getLiquidInertia` `1.0f`, so the charge flies the launch's straight line — no gravity, no
/// drag in air or water (`AbstractHurtingProjectile.applyInertia` is `(v + normalize(v) * accelerationPower) * inertia`, and both
/// of its inputs are the neutral one).
pub const WIND_CHARGE_BODY: AffineBody = flying(0.0, 1.0, 1.0);

/// One `Item implements ProjectileItem` row: the shot `spawnProjectileFromRotation` is handed, the body the projectile flies, where it spawns, what its
/// `use` costs and what it leaves on cooldown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Throwable {
    /// The `zRot` argument: it offsets the shot's pitch alone, so the bottle and the two potions leave the hand aimed `-20.0f` low.
    pub pitch_rotation: f32,
    pub power: f32,
    pub inaccuracy: f32,
    pub body: AffineBody,
    /// The spawn's `getEyeY()` drop: `0.1f` for a `ThrowableItemProjectile`, `0.0` for the wind charge, whose constructor is handed the eye itself.
    pub eye_drop: f64,
    /// The `useCooldown` component's seconds; `0.0` is a row with no component.
    pub cooldown_seconds: f32,
    /// `Item.Properties.stacksTo`, or the 64 a registration that states none gets.
    pub stack_size: i32,
}

/// `EggItem.use @73-76`: `(0.0f, 1.5f, 1.0f)`; gravity `0.03d` (`ThrowableProjectile`); `stacksTo(16)` (`Items.<clinit> @12854`).
pub const EGG: Throwable = Throwable { pitch_rotation: 0.0, power: SNOWBALL_SHOOT_POWER, inaccuracy: 1.0, body: THROWABLE,
    eye_drop: THROWABLE_SPAWN_EYE_DROP, cooldown_seconds: 0.0, stack_size: 16 };
/// `SnowballItem.use @73-76`: the egg's row, `stacksTo(16)` (`Items.<clinit> @12436`).
pub const SNOWBALL: Throwable = EGG;
/// `ExperienceBottleItem.use @73-77`: `(-20.0f, 0.7f, 1.0f)`, gravity `0.07d`, no `stacksTo` (`Items.<clinit> @15003-15023` states rarity and
/// glint only).
pub const EXPERIENCE_BOTTLE: Throwable = Throwable { pitch_rotation: -20.0, power: 0.7, inaccuracy: 1.0, body: EXPERIENCE_BOTTLE_BODY,
    eye_drop: THROWABLE_SPAWN_EYE_DROP, cooldown_seconds: 0.0, stack_size: 64 };
/// `ThrowablePotionItem.use @31-35`: `(-20.0f, 0.5f, 1.0f)`, gravity `0.05d`, `stacksTo(1)` (`Items.<clinit> @16448`).
/// `SplashPotionItem.use @20-40` plays its sound first and then hands the use to this row.
pub const SPLASH_POTION: Throwable = Throwable { pitch_rotation: -20.0, power: 0.5, inaccuracy: 1.0, body: POTION_BODY,
    eye_drop: THROWABLE_SPAWN_EYE_DROP, cooldown_seconds: 0.0, stack_size: 1 };
/// `LingeringPotionItem`: the splash's throw exactly (`Items.<clinit> @16538-16559` differs only in `POTION_DURATION_SCALE 0.25f`, which is the cloud's
/// row, not the throw's).
pub const LINGERING_POTION: Throwable = SPLASH_POTION;
/// `WindChargeItem.use @32-36`: `(0.0f, 1.5f, 1.0f)` like the egg's, spawned at the eye and not the eye minus a drop; `getInertia` `1.0f`;
/// `useCooldown(0.5f)` (`Items.<clinit> @15061`) = 10 ticks; no `stacksTo`. Its sound is played **after** the spawn (the other five play theirs first), which
/// changes no state: the two draws are on two randoms.
pub const WIND_CHARGE: Throwable = Throwable { pitch_rotation: 0.0, power: SNOWBALL_SHOOT_POWER, inaccuracy: 1.0, body: WIND_CHARGE_BODY,
    eye_drop: 0.0, cooldown_seconds: 0.5, stack_size: 64 };

/// `UseCooldown.ticks @0-7`: `(int)(seconds * 20.0f)` — `f2i`, so it truncates toward zero.
#[inline]
pub const fn use_cooldown_ticks(seconds: f32) -> i32 { (seconds * 20.0f32) as i32 }

/// `EggItem.use @21-47`: the throw's pitch, `pitch(0.4f, draw, 0.4f, 0.8f)`, off one `nextFloat` on the level's random.
#[inline]
pub fn throw_sound_pitch(draw: f32) -> f32 { pitch(0.4, draw, 0.4, 0.8) }

/// `ThrowableItemProjectile.<init> @30-36` and `WindChargeItem.lambda$use$0 @0-30`: the spawn point is the owner's feet on x and z and its eye less the
/// row's drop on y.
#[inline]
pub fn throw_spawn(item: Throwable, owner_pos: Vec3, eye_height: f32) -> Vec3 {
    let eye = crate::interact::get_eye_position(owner_pos, eye_height).y;
    Vec3::new(owner_pos.x, eye - item.eye_drop, owner_pos.z)
}

/// A throwable `use`'s inputs, in the order `ServerPlayerGameMode.useItem` reads them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThrowUse {
    pub item: Throwable,
    pub is_spectator: bool,
    pub stack_count: i32,
    pub has_infinite_materials: bool,
    /// The item's own cooldown entry, if it has one running (`ItemCooldowns`).
    pub cooldown_end_tick: Option<i32>,
    pub tick_count: i32,
    pub owner_pos: Vec3,
    pub eye_height: f32,
    pub x_rot: f32,
    pub y_rot: f32,
    pub known_movement: Vec3,
    pub on_ground: bool,
    /// The one `level.random.nextFloat` the sound's pitch reads.
    pub sound_draw: f32,
    /// The six `nextDouble` the shot's three triangles read, on the projectile's own random.
    pub draws: [f64; 6],
}

/// What a throwable `use` leaves behind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thrown {
    pub spawn: Vec3,
    pub launch: Launch,
    pub sound_pitch: f32,
    pub remaining_stack: i32,
    pub cooldown_end_tick: Option<i32>,
}

/// `ServerGamePacketListenerImpl.handleUseItem` (the rotation snapped from the packet) -> `ServerPlayerGameMode.useItem @0-46` (the spectator and the cooldown
/// gates) -> `<Item>.use`:
/// `playSound(null, x, y, z, <throw sound>, 0.5f, 0.4f / (nextFloat() * 0.4f + 0.8f))`,
/// `spawnProjectileFromRotation(factory, level, stack, player, zRot, power, 1.0f)`, `ITEM_USED`, `stack.consume(1, player)`,
/// then `UseCooldown.apply` for the row that carries one.
///
/// `None` is `PASS`: a spectator, an empty hand, or the item's own cooldown still running. The ender pearl is this row with a 20-tick cooldown and its own hit handler
/// (`pearl::use_ender_pearl`).
pub fn throw_item(input: &ThrowUse) -> Option<Thrown> {
    if input.is_spectator || input.stack_count <= 0 || is_on_cooldown(input.cooldown_end_tick, input.tick_count) {
        return None;
    }
    let item = input.item;
    let cooldown = (item.cooldown_seconds > 0.0f32)
        .then(|| add_cooldown_end_tick(input.tick_count, use_cooldown_ticks(item.cooldown_seconds)));
    Some(Thrown {
        spawn: throw_spawn(item, input.owner_pos, input.eye_height),
        launch: launch(
            math::wrap_degrees(input.x_rot), math::wrap_degrees(input.y_rot), item.pitch_rotation,
            item.power, item.inaccuracy, input.draws, input.known_movement, input.on_ground,
        ),
        sound_pitch: throw_sound_pitch(input.sound_draw),
        remaining_stack: if input.has_infinite_materials { input.stack_count } else { input.stack_count - 1 },
        cooldown_end_tick: cooldown,
    })
}

/// `ThrownEgg.onHit @15-46`: `nextInt(8) == 0` lays one chick and then, on that branch only, `nextInt(32) == 0` raises it to four — so
/// the second draw happens only inside the first's.
#[inline]
pub fn egg_chicks(roll8: i32, roll32: impl FnOnce() -> i32) -> i32 { if roll8 != 0 { 0 } else if roll32() == 0 { 4 } else { 1 } }

/// `ThrownExperienceBottle.onHit @35-58`: `3 + nextInt(5) + nextInt(5)` orbs — two draws on the bottle's own random, and `2002` as the
/// level event.
#[inline]
pub const fn experience_bottle_orbs(draws: [i32; 2]) -> i32 { 3 + draws[0] + draws[1] }

/// `Snowball.onHitEntity @0-41`: `3` against a blaze, `0` against anything else.
#[inline]
pub const fn snowball_damage(is_blaze: bool) -> f32 { if is_blaze { 3.0f32 } else { 0.0f32 } }

// ---- The throwable bodies: one row each, one flight, five landings ---------------------------------

/// What a throwable's landing leaves, the branch its `onHit` takes once it knows it is on the server:
/// the burst is the entity event and happens on both sides, these five are the server's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lands {
    /// `Snowball.onHit @5-28`: the burst, and the body is gone.
    Nothing,
    /// `ThrownEgg.onHit @15-181`: chicks.
    Chicks,
    /// `ThrownExperienceBottle.onHit @35-118`: orbs.
    Orbs,
    /// `ThrownSplashPotion.onHitAsPotion @0-349`: every body inside the reach.
    Splash,
    /// `ThrownLingeringPotion.onHitAsPotion @0-113`: one cloud at the body's own position.
    Cloud,
}

/// One row of the throwable **entity** table. The flight is the item row's — `Throwable.body`, which is
/// `basis::body`'s `THROWABLE` (`0.03`/`0.99`/`0.8`), `EXPERIENCE_BOTTLE_BODY` (`0.07`) or `POTION_BODY`
/// (`0.05`) — so a row here adds only what a projectile entity knows and an item does not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThrownBody {
    pub item: Throwable,
    pub lands: Lands,
    /// `handleEntityEvent(3)`'s count: `8` for the egg and the snowball (`@12-44`, `@35-119`), and `0`
    /// for the three that override the event not at all — their landing is the level event alone.
    pub burst: u8,
    /// `ThrownEgg.handleEntityEvent @59-112` gives each particle `(nextFloat - 0.5) * 0.08` on each
    /// axis; `Snowball.handleEntityEvent @35-38` gives it `0.0`.
    pub burst_spread: f64,
}

/// `ThrownEgg.onHit @15-181`: eight particles with the `0.08` spread, a hatch.
pub const EGG_ENTITY: ThrownBody = ThrownBody { item: EGG, lands: Lands::Chicks, burst: 8, burst_spread: 0.08 };
/// `Snowball.onHit @0-28` and `handleEntityEvent @12-44`: eight particles at rest, nothing else.
pub const SNOWBALL_ENTITY: ThrownBody = ThrownBody { item: SNOWBALL, lands: Lands::Nothing, burst: 8, burst_spread: 0.0 };
/// `ThrownExperienceBottle.onHit @0-119`: no entity event of its own, `2002` and the orbs.
pub const EXPERIENCE_BOTTLE_ENTITY: ThrownBody =
    ThrownBody { item: EXPERIENCE_BOTTLE, lands: Lands::Orbs, burst: 0, burst_spread: 0.0 };
/// `ThrownSplashPotion.onHitAsPotion @0-349`: the reach, and no particle burst.
pub const SPLASH_POTION_ENTITY: ThrownBody =
    ThrownBody { item: SPLASH_POTION, lands: Lands::Splash, burst: 0, burst_spread: 0.0 };
/// `ThrownLingeringPotion.onHitAsPotion @0-113`: the cloud, and no particle burst. Its throw is the
/// splash's row exactly (`Items.<clinit>` differs only in `potionDurationScale`), so the two bodies
/// differ in `lands` alone.
pub const LINGERING_POTION_ENTITY: ThrownBody =
    ThrownBody { item: LINGERING_POTION, lands: Lands::Cloud, burst: 0, burst_spread: 0.0 };

/// The five rows as one table, in `EntityTypes`' registration order — the witness walks it, so a sixth
/// throwable is a row and not a sixth branch.
pub const THROWABLES: [ThrownBody; 5] = [
    EGG_ENTITY, SNOWBALL_ENTITY, EXPERIENCE_BOTTLE_ENTITY, SPLASH_POTION_ENTITY, LINGERING_POTION_ENTITY,
];

/// `Snowball.handleEntityEvent @12-15` and `ThrownEgg.handleEntityEvent @35-39`: eight draws, always.
pub const BURST_PARTICLES: usize = 8;

/// One burst particle's velocity: the row's spread over the three `nextFloat` the event reads, in x, y,
/// z order — `nextFloat` is widened before the `0.5d` and the `0.08d`, so the arithmetic is `f64`.
#[inline]
pub fn burst_velocity(spread: f64, draws: [f32; 3]) -> Vec3 {
    Vec3::new(
        (f64::from(draws[0]) - 0.5) * spread,
        (f64::from(draws[1]) - 0.5) * spread,
        (f64::from(draws[2]) - 0.5) * spread,
    )
}

/// `ThrownEgg.onHit @77-85`: `chicken.setAge(-24000)` — a hatched chick is a baby.
pub const EGG_CHICK_AGE: i32 = -24000;

/// What one egg hit hatched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hatch {
    pub chicks: i32,
    pub age: i32,
}

/// `ThrownEgg.onHit @15-49` and `@72-161`: the count is [`egg_chicks`]', the age the row's, and each
/// chick lands on the egg's own `(x, y, z)` at the egg's `yRot` with a `0.0f` pitch. `fits` is
/// `fudgePositionAfterSizeChange(EntityDimensions.fixed(0.0f, 0.0f))` (`@138-146`): a chick with no room
/// ends the hatch at once (`@149`) and the egg is spent all the same.
#[inline]
pub fn egg_hatch(roll8: i32, roll32: i32, fits: bool) -> Hatch {
    Hatch { chicks: if fits { egg_chicks(roll8, || roll32) } else { 0 }, age: EGG_CHICK_AGE }
}

/// `ThrownExperienceBottle.onHit @22-34`: the level event and the colour it carries.
pub const EXPERIENCE_BOTTLE_EVENT: (i32, i32) = (2002, -13_083_194);

/// `ThrownExperienceBottle.onHit @59-113`: the orbs are awarded at the hit's own location with a
/// direction — the face's unit vector when a block was hit (`@72-89`), the body's negated delta
/// otherwise (`@96-108`) — so a bottle that hits the ground throws its orbs straight up.
#[inline]
pub fn orbs_direction(face: Option<Direction>, delta: Vec3) -> Vec3 {
    match face {
        Some(dir) => {
            let [x, y, z] = dir.step();
            Vec3::new(f64::from(x), f64::from(y), f64::from(z))
        }
        None => delta.scale(-1.0),
    }
}

/// `AbstractThrownPotion.SPLASH_RANGE @0-3`, `SPLASH_RANGE_SQ @8-11`, and the box `ThrownSplashPotion`
/// `onHitAsPotion @61-75` inflates: `4.0` on x and z, `2.0` on y. A victim is inside while the squared
/// distance from that box is under the `16.0` the radius squares to (`@172-178`).
pub const POTION_SPLASH: (f64, f64, f64) = (4.0, 16.0, 2.0);

/// `ThrownSplashPotion.onHitAsPotion @181-192`: `1 - sqrt(distSqr) / 4.0` — one at the hit, zero at
/// the rim, and never negative because the gate above has already refused a `distSqr` of `16.0` or more.
#[inline]
pub fn splash_falloff(dist_sqr: f64) -> f64 { 1.0 - dist_sqr.sqrt() / POTION_SPLASH.0 }

/// `MobEffectInstance.mapDuration @0-29` under `lambda$onHitAsPotion$0 @0-12`: an infinite (`-1`) or a
/// spent (`0`) duration passes through, everything else is `(int)(d * duration * scale + 0.5)`.
/// **This row rounds; the cloud's [`crate::items::scale_effect_duration`] floors and clamps at one**.
#[inline]
pub fn splash_duration(duration: i32, falloff: f64, scale: f32) -> i32 {
    if duration == -1 || duration == 0 { duration } else { (falloff * f64::from(duration) * f64::from(scale) + 0.5) as i32 }
}

/// `MobEffectInstance.endsWithin @0-20` at the `20` of `onHitAsPotion @323-330`: an instance that would
/// run at most twenty ticks is not applied at all, and an infinite one always is.
pub const SPLASH_MIN_TICKS: i32 = 20;
#[inline]
pub const fn splash_applies(duration: i32) -> bool { duration == -1 || duration > SPLASH_MIN_TICKS }

/// `AbstractThrownPotion.onHit @116-139`: the landing raises `2007` for a potion one of whose effects is
/// instantaneous and `2002` for every other, and the datum is the contents' colour either way.
pub const POTION_EVENT: (i32, i32) = (2002, 2007);

/// `AbstractThrownPotion.onHitAsWater @0-181`: a water potion's box is the same `4.0`/`2.0`/`4.0`; a body
/// inside that is `isSensitiveToWater` takes `1.0f` of indirect magic (`@78-105`), every burning body
/// inside is put out (`@106-127`), and an axolotl in reach rehydrates.
pub const WATER_POTION_DAMAGE: f32 = 1.0;

/// `ThrownLingeringPotion.onHitAsPotion @0-113`: the cloud is laid at the body's own `(x, y, z)` — not
/// at the hit's — and it is [`crate::items_law::LINGERING_CLOUD`], the creeper's row as well: radius
/// `3.0`, `600` ticks, a `10`-tick wait, `-0.5` of radius a victim and `-radius / duration` per tick.
pub use crate::items_law::LINGERING_CLOUD;

/// `LlamaSpit.getDefaultGravity @0-3` and `getAirDrag @0-2`: `0.06d` over `0.99f`. A spit is discarded
/// in water (`tick @91-102`), so its water branch is never read; the row states the air factor twice
/// rather than name one that cannot happen.
pub const LLAMA_SPIT_BODY: AffineBody = flying(0.06, 0.99, 0.99);

/// `LlamaSpit.<init> @13-80`: the mouth is `(getBbWidth() + 1.0f) * 0.5` out along the body's own
/// `yBodyRot` — back on x, forward on z, `Mth.sin`/`cos` of the rotation in `f32` — and
/// `getEyeY() - 0.10000000149011612` above it.
pub fn llama_spit_spawn(at: Vec3, width: f32, eye_y: f64, body_rot: f32) -> Vec3 {
    let reach = f64::from(width + 1.0f32) * 0.5;
    let radians = f64::from(body_rot * crate::interact::DEGREES_TO_RADIANS);
    let sin = f64::from(math::sin(radians));
    Vec3::new(at.x - reach * sin, eye_y - THROWABLE_SPAWN_EYE_DROP, at.z + reach * f64::from(math::cos(radians)))
}

/// `LlamaSpit.tick @62-102`: the body is gone when the cells its box covers hold no air (`@62-90`) or
/// when it is in water (`@91-102`) — which is how a spit dies on a wall without an `onHitBlock`.
#[inline]
pub const fn llama_spit_survives(any_air: bool, in_water: bool) -> bool { any_air && !in_water }

/// `LlamaSpit.tick @103-129`: M, D, G — a face of the order [`Order`] does not have. The move reads the
/// delta the drag has not touched yet, the drag is `getAirDrag`, and the gravity lands in the velocity
/// the *next* move reads, so a spit's first tick leaves flat and every later one falls.
#[inline]
pub fn llama_spit_tick(body: AffineBody, pos: Vec3, v: Vec3) -> (Vec3, Vec3) {
    (pos.plus(v), v.scale(f64::from(body.air_drag)).plus(Vec3::new(0.0, -body.gravity, 0.0)))
}

/// `LlamaSpit.onHitEntity @59-79`: `damageSources().spit` for `1.0f`; `onHitBlock @5-19` discards the
/// body on the server and does nothing on a client.
pub const LLAMA_SPIT_DAMAGE: f32 = 1.0;


// ============================================================================
// FireworkRocketItem and FireworkRocketEntity
// ============================================================================

/// `FireworkRocketItem.ROCKET_PLACEMENT_OFFSET`: a `useOn` places the rocket this far along the clicked face.
pub const FIREWORK_PLACEMENT_OFFSET: f64 = 0.15;
/// `FireworkRocketItem.CRAFTABLE_DURATIONS`: the flight durations a crafted rocket may carry.
pub const FIREWORK_CRAFTABLE_DURATIONS: [u8; 3] = [1, 2, 3];
/// `FireworkRocketEntity.<init>(Level, ItemStack, LivingEntity) @111`: ten ticks a flight level.
pub const FIREWORK_LIFETIME_PER_FLIGHT: i32 = 10;
/// `Fireworks.<init>`'s `flight_duration` on the registered item (`Items.<clinit> @15743`: `new Fireworks(1, List.of())`): a rocket that states none
/// flies a level one.
pub const FIREWORK_DEFAULT_FLIGHT_DURATION: i32 = 1;

/// `FireworkRocketEntity.<init>(Level, ItemStack, LivingEntity) @111-141`: `f` starts at one, the rocket's `FIREWORKS.flightDuration` adds to it, and
/// `lifetime = 10 * f + random.nextInt(6) + random.nextInt(7)` — two draws on the rocket's own random, after the two
/// triangles of its velocity.
#[inline]
pub fn firework_lifetime(flight_duration: i32, draws: [i32; 2]) -> i32 { FIREWORK_LIFETIME_PER_FLIGHT * (1 + flight_duration) + draws[0] + draws[1] }

/// `FireworkRocketEntity.<init> @78-108`: `(triangle(0.0, 0.002297), 0.05, triangle(0.0, 0.002297))` — two triangles, four `nextDouble`
/// on the rocket's own random.
#[inline]
pub fn firework_spawn_velocity(draws: [f64; 4]) -> Vec3 {
    let axis = |i: usize| triangle(0.0, 0.002297, [draws[2 * i], draws[2 * i + 1]]);
    Vec3::new(axis(0), 0.05, axis(1))
}

/// `FireworkRocketEntity.tick @57-174`: an attached rocket pushes its rider every tick it fall-flies,
/// `v + (look * 0.1 + (look * 1.5 - v) * 0.5)` per axis. The look term is the 1.5 boost, not
/// the velocity's own growth: the second term pulls the velocity back toward `look * 1.5`.
#[inline]
pub fn firework_boost(delta: Vec3, look: Vec3) -> Vec3 {
    let axis = |d: f64, l: f64| l * 0.1 + (l * 1.5 - d) * 0.5;
    delta.plus(Vec3::new(axis(delta.x, look.x), axis(delta.y, look.y), axis(delta.z, look.z)))
}

/// `FireworkRocketItem.useOn @44-129`: the rocket is placed at the click moved `ROCKET_PLACEMENT_OFFSET` along the clicked face's step, and the stack shrinks by
/// one.
#[inline]
pub fn firework_placed_at(click: Vec3, step: [i32; 3]) -> Vec3 { click.plus(Vec3::block_corner(step).scale(FIREWORK_PLACEMENT_OFFSET)) }

/// `FireworkRocketItem.use @0-93`: below a fall-flying player the use fires — the rocket is attached, the leash connections drop (`LEAD_BREAK`), the stack
/// consumes one and `ITEM_USED` is awarded; it answers `PASS` on anyone else.
#[inline]
pub const fn firework_use(is_fall_flying: bool) -> bool { is_fall_flying }

/// `ProjectileItem.DispenseConfig`: the power and uncertainty a dispenser shoots a row with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dispense {
    pub uncertainty: f32,
    pub power: f32,
}

/// `ProjectileItem$DispenseConfig$Builder.<init> @13-22`: uncertainty `6.0f`, power `1.1f`. The egg's and the snowball's rows are this one.
pub const DISPENSE_DEFAULT: Dispense = Dispense { uncertainty: 6.0, power: 1.1 };
/// `ExperienceBottleItem.createDispenseConfig` and `ThrowablePotionItem.createDispenseConfig`: the default's uncertainty times `0.5f` and its power times `1.25f`.
pub const DISPENSE_BOTTLE: Dispense = Dispense { uncertainty: 3.0, power: 1.375 };
/// `WindChargeItem.createDispenseConfig @0-29`: uncertainty `6.6666665f`, power `1.0f`, and the position function
/// `getDispensePosition(source, 1.0, Vec3.ZERO)`.
pub const DISPENSE_WIND_CHARGE: Dispense = Dispense { uncertainty: 6.6666665, power: 1.0 };
/// `FireworkRocketItem.createDispenseConfig @0-29`: uncertainty `1.0f`, power `0.5f`, and the position
/// `center + step * 0.5000099999997474`.
pub const DISPENSE_FIREWORK: Dispense = Dispense { uncertainty: 1.0, power: 0.5 };

/// `ProjectileDispenseBehavior.execute @56-89`: `asProjectile(level, position, stack, direction)` then
/// `Projectile.spawnProjectileUsingShoot(projectile, level, stack, step.x, step.y, step.z, power, uncertainty)` — a shot
/// along the face, with the row's own power and uncertainty, then `shrink(1)`.
#[inline]
pub fn dispense_shot(step: [i32; 3], row: Dispense, draws: [f64; 6]) -> Launch {
    Launch::along(Vec3::block_corner(step), row.power, row.uncertainty, draws)
}

/// `WindChargeItem.asProjectile @0-58`: three `level.random.triangle(step, 0.11485000000000001)` draws — six `nextDouble` on the level's random — make
/// the charge's first velocity, which the dispense's own shot then overwrites. The draws are the row; the velocity they build is not read.
#[inline]
pub fn wind_charge_dispense_velocity(step: [i32; 3], draws: [f64; 6]) -> Vec3 {
    let spread = 0.11485000000000001;
    let axis = |i: usize| triangle(step[i] as f64, spread, [draws[2 * i], draws[2 * i + 1]]);
    Vec3::new(axis(0), axis(1), axis(2))
}


// ============================================================================
// FishingHook
// ============================================================================

/// `FishingHook.<init> @171`.
pub const FISHING_CAST_SPEED_BASE: f64 = 0.6;
/// `FishingHook.<init> @90, 110`.
pub const FISHING_CAST_SPAWN_BACK_OFFSET: f64 = 0.3;
/// `FishingHook.pullEntity @44`.
pub const FISHING_PULL_SCALE: f64 = 0.1;

/// `FishingHook.<init>(Player, Level, int, int) @16-245`: returns `(spawn_pos, initial_velocity)`. `tri_draws` are the three per-axis
/// `random.triangle(0.5d, 0.0103365d)` draws (pass `[0.5; 3]` for deterministic mode).
pub fn fishing_cast(x_rot: f32, y_rot: f32, owner_pos: Vec3, owner_eye_y: f64, tri_draws: [f64; 3]) -> (Vec3, Vec3) {
    let yaw_rad = (-y_rot * 0.017453292f32 - 3.1415927f32) as f64;
    let f7 = math::cos(yaw_rad);
    let f8 = math::sin(yaw_rad);
    let pitch_rad = (-x_rot * 0.017453292f32) as f64;
    let f9 = -math::cos(pitch_rad);
    let f10 = math::sin(pitch_rad);
    let spawn = Vec3::new(
        owner_pos.x - (f8 as f64) * FISHING_CAST_SPAWN_BACK_OFFSET,
        owner_eye_y,
        owner_pos.z - (f7 as f64) * FISHING_CAST_SPAWN_BACK_OFFSET,
    );
    let dy = crate::math::clamp_f32(-(f10 / f9), -5.0f32, 5.0f32);
    let dir = Vec3::new((-f8) as f64, dy as f64, (-f7) as f64);
    let base = FISHING_CAST_SPEED_BASE / dir.length_sqr().sqrt();
    let vel = dir.multiply(Vec3::new(base + tri_draws[0], base + tri_draws[1], base + tri_draws[2]));
    (spawn, vel)
}

/// `FishingHook.pullEntity @10-47`: `(owner.position - hook.position) * 0.1` — taken from the HOOK's position, NOT the target's!
#[inline]
pub fn fishing_pull_impulse(owner_pos: Vec3, hook_pos: Vec3) -> Vec3 { owner_pos.minus(hook_pos).scale(FISHING_PULL_SCALE) }

/// `FishingHook.pullEntity @51-60`: `target_vel + (owner_pos - hook_pos) * 0.1`.
#[inline]
pub fn fishing_pull_velocity(owner_pos: Vec3, hook_pos: Vec3, target_vel: Vec3) -> Vec3 { target_vel.plus(fishing_pull_impulse(owner_pos, hook_pos)) }


// ============================================================================
// AbstractHurtingProjectile: DragonFireball and WitherSkull
// ============================================================================

/// `DragonFireball.SPLASH_RANGE` (`4.0f`): the burst looks in the body's own box inflated `4.0` on x and z, and `2.0` on y.
pub const DRAGON_FIREBALL_SPLASH_RANGE: f32 = 4.0;
/// `DragonFireball.onHit @50-59`: the vertical half of the splash box.
pub const DRAGON_FIREBALL_SPLASH_LIFT: f64 = 2.0;
/// `DragonFireball.onHit @129`: `AreaEffectCloud.setRadius(3.0f)` — the cloud starts at the radius a fresh cloud is built with.
pub const DRAGON_BREATH_RADIUS: f32 = 3.0;
/// `DragonFireball.onHit @135`: `setDuration(600)`.
pub const DRAGON_BREATH_DURATION: i32 = 600;
/// `DragonFireball.onHit @141-155`: `(7.0f - getRadius()) / (float) getDuration()`, in `f32`.
pub const DRAGON_BREATH_FINAL_RADIUS: f32 = 7.0;
/// `DragonFireball.onHit @158-161`: `setPotionDurationScale(0.25f)`.
pub const DRAGON_BREATH_POTION_SCALE: f32 = 0.25;
/// `DragonFireball.onHit @164-177`: `INSTANT_DAMAGE` for `1` tick at amplifier `1`.
pub const DRAGON_BREATH_EFFECT: (i32, u8) = (1, 1);
/// `DragonFireball.onHit @261-284`: the level event whose data is `-1` when the body is silent.
pub const DRAGON_BREATH_EVENT: i32 = 2006;
/// `DragonFireball.onHit @180-258`: a living body nearer than the square root of `16.0` to the cloud's own position moves the cloud onto itself.
pub const DRAGON_BREATH_REPOSITION_SQR: f64 = 16.0;

/// `WitherSkull.getInertia @0-16`: `0.73f` while the skull is dangerous, `AbstractHurtingProjectile`'s `0.95f` before.
pub const WITHER_SKULL_DANGEROUS_INERTIA: f32 = 0.73;
/// `WitherSkull.onHitEntity @68`: `8.0f` through `DamageSources.witherSkull`.
pub const WITHER_SKULL_DAMAGE: f32 = 8.0;
/// `WitherSkull.onHitEntity @116`: `5.0f` through `DamageSources.magic()`, the row an owner that is not living — a dispenser, or none — leaves.
pub const WITHER_SKULL_MAGIC_DAMAGE: f32 = 5.0;
/// `WitherSkull.onHitEntity @97-101`: the living owner heals this much when the skull's kill lands.
pub const WITHER_SKULL_HEAL: f32 = 5.0;
/// `WitherSkull.onHitEntity @144-179`: `NORMAL` withers for `10` seconds, `HARD` for `40`, and no other difficulty at all.
pub const WITHER_SKULL_WITHER_SECONDS: (i32, i32) = (10, 40);
/// `WitherSkull.onHitEntity @186-208`: `MobEffectInstance(WITHER, 20 * seconds, 1)`.
pub const WITHER_SKULL_WITHER_AMPLIFIER: u8 = 1;
/// `WitherSkull.getBlockExplosionResistance @15-22`: `min(0.8f, resistance)`.
pub const WITHER_SKULL_RESISTANCE_CAP: f32 = 0.8;
/// `WitherSkull.onHit @15-37`: `level.explode(this, x, y, z, 1.0f, false, MOB)`.
pub const WITHER_SKULL_EXPLOSION_POWER: f32 = 1.0;

/// `AbstractHurtingProjectile`'s row as `DragonFireball` flies it: no gravity, the `0.95f` air inertia and the `0.8f` liquid one — the row `crate::fireball::HURTING`
/// states for the two fireballs, cited here rather than restated.
pub const DRAGON_FIREBALL: AffineBody = crate::fireball::HURTING;
/// `WitherSkull` with `DATA_DANGEROUS` unset: the dragon fireball's row exactly.
pub const WITHER_SKULL: AffineBody = DRAGON_FIREBALL;
/// `WitherSkull` with `DATA_DANGEROUS` set: the air inertia drops to `0.73f`, the liquid one stays.
pub const WITHER_SKULL_DANGEROUS: AffineBody = flying(0.0, WITHER_SKULL_DANGEROUS_INERTIA, 0.8);

/// `WitherSkull.getInertia @0-16`: the row a skull of either kind flies.
#[inline]
pub const fn wither_skull_body(dangerous: bool) -> AffineBody { if dangerous { WITHER_SKULL_DANGEROUS } else { WITHER_SKULL } }

/// `DragonFireball.onHit @40-65`: the box the burst looks for living bodies in — the body's own, grown by `4.0` on x and z and `2.0` on y on both sides
/// (`AABB.inflate` = `expandTowards` both ways).
#[inline]
pub fn dragon_fireball_splash(body: crate::Aabb) -> crate::Aabb {
    // `AABB.inflate`: `expandTowards(-grow).expandTowards(grow)`.
    let grow = Vec3::new(DRAGON_FIREBALL_SPLASH_RANGE as f64, DRAGON_FIREBALL_SPLASH_LIFT, DRAGON_FIREBALL_SPLASH_RANGE as f64);
    body.expand(grow).expand(grow.scale(-1.0))
}

/// `DragonFireball.onHit @141-155`: `(7.0f - 3.0f) / 600.0f`, the whole division taken in `f32` — the cloud grows by this each tick
/// until it reaches `7.0f` on its last.
#[inline]
pub fn dragon_fireball_radius_per_tick() -> f32 { (DRAGON_BREATH_FINAL_RADIUS - DRAGON_BREATH_RADIUS) / DRAGON_BREATH_DURATION as f32 }

/// `DragonFireball.onHit @261-284`: `levelEvent(2006, blockPosition, isSilent ? -1 : 1)`.
#[inline]
pub const fn dragon_fireball_event_data(silent: bool) -> i32 { if silent { -1 } else { 1 } }

/// `DragonFireball.onHit @180-258`: the cloud lands on the first living body of the list whose own position is within `16.0` squared of the cloud's; with none it
/// stays where the fireball died.
pub fn dragon_fireball_cloud_lands_at(cloud: Vec3, candidates: impl IntoIterator<Item = Vec3>) -> Vec3 {
    candidates.into_iter().find(|c| cloud.minus(*c).length_sqr() < DRAGON_BREATH_REPOSITION_SQR).unwrap_or(cloud)
}

/// `WitherSkull.onHitEntity @37-121`: the damage a living owner's skull deals, and the magic damage every other owner's does.
#[inline]
pub const fn wither_skull_damage(owner_living: bool) -> f32 { if owner_living { WITHER_SKULL_DAMAGE } else { WITHER_SKULL_MAGIC_DAMAGE } }

/// `WitherSkull.onHitEntity @75-101`: the living owner heals `5.0f` when the hurt killed the target, and nothing when the target survived.
#[inline]
pub const fn wither_skull_heal(target_alive: bool) -> f32 { if target_alive { 0.0 } else { WITHER_SKULL_HEAL } }

/// `WitherSkull.onHitEntity @135-211`: `20 * seconds` ticks of wither at amplifier `1`, `0` ticks where the difficulty grants none (`EASY` and
/// `PEACEFUL` both fall to the zero).
#[inline]
pub const fn wither_skull_wither_ticks(difficulty: crate::weather::Difficulty) -> i32 {
    use crate::weather::Difficulty::*;
    let (normal, hard) = WITHER_SKULL_WITHER_SECONDS;
    20 * match difficulty { Normal => normal, Hard => hard, Peaceful | Easy => 0 }
}

/// `WitherSkull.getBlockExplosionResistance @0-25`: a dangerous skull caps the resistance of a cell the wither can break at `0.8f`; every other cell keeps the
/// resistance it had.
#[inline]
pub const fn wither_skull_resistance(dangerous: bool, wither_can_destroy: bool, resistance: f32) -> f32 {
    if dangerous && wither_can_destroy && resistance > WITHER_SKULL_RESISTANCE_CAP {
        WITHER_SKULL_RESISTANCE_CAP
    } else {
        resistance
    }
}

/// `WitherSkull.onHit @15-37`: the burst a skull leaves, power `1.0f`, no fire, `Mob` the cause.
#[inline]
pub const fn wither_skull_blast() -> crate::blast::Blast {
    crate::blast::Blast { power: WITHER_SKULL_EXPLOSION_POWER, fire: false, source: crate::blast::Source::Mob }
}

// ============================================================================
// ShulkerBullet
// ============================================================================

/// `ShulkerBullet.SPEED` (`0.15d`): the length of the delta a chosen direction aims with.
pub const SHULKER_BULLET_SPEED: f64 = 0.15;
/// `ShulkerBullet.tick @77-130`: each axis of the delta grows by `1.025` and is clamped to `±1`.
pub const SHULKER_BULLET_TARGET_GROWTH: f64 = 1.025;
pub const SHULKER_BULLET_TARGET_LIMIT: f64 = 1.0;
/// `ShulkerBullet.tick @134-182`: `v += (targetDelta - v) * 0.2` per axis.
pub const SHULKER_BULLET_CHASE: f64 = 0.2;
/// `ShulkerBullet.getDefaultGravity` (`0.04d`), read only while the bullet has no target to chase.
pub const SHULKER_BULLET_GRAVITY: f64 = 0.04;
/// `ShulkerBullet.onHitEntity @48-57`: `4.0f` through `mobProjectile`.
pub const SHULKER_BULLET_DAMAGE: f32 = 4.0;
/// `ShulkerBullet.onHitEntity @93-132`: `MobEffectInstance(LEVITATION, 200, 0)` on a living target.
pub const SHULKER_BULLET_LEVITATION: (i32, u8) = (200, 0);
/// `EntityTypes.SHULKER_BULLET`'s `sized(0.3125f, 0.3125f)`.
pub const SHULKER_BULLET_SIZE: (f32, f32) = (0.3125, 0.3125);
/// `ShulkerBullet.selectNextMoveDirection @621-638`: `10 + nextInt(5) * 10` steps between turns.
pub const SHULKER_BULLET_FLIGHT_STEPS: i32 = 10;
pub const SHULKER_BULLET_FLIGHT_STEPS_BOUND: i32 = 5;
/// `ShulkerBullet.selectNextMoveDirection @387`: the retries a direction gets before a wall is taken as it is.
pub const SHULKER_BULLET_DIRECTION_RETRIES: i32 = 5;
/// `ShulkerBullet.selectNextMoveDirection @85-96`: a target whose cell's centre is under `2.0` away stops being steered around.
pub const SHULKER_BULLET_ARRIVAL: f64 = 2.0;

/// `ShulkerBullet`'s body: `getDefaultGravity` `0.04d`, and no drag of any medium at all (the bullet's move is `pos + velocity`, so the two drags never
/// multiply anything).
pub const SHULKER_BULLET_BODY: AffineBody = flying(SHULKER_BULLET_GRAVITY, 1.0, 1.0);

/// One shulker bullet, as the jar keeps it: where it is, what it is flying, the delta the last direction selection aimed at, and the direction and countdown that
/// decide when it turns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShulkerBullet {
    pub pos: Vec3,
    pub vel: Vec3,
    pub target_delta: Vec3,
    /// `currentMoveDirection`: the axis the bullet steers along; the jar's `null` is `None`.
    pub move_direction: Option<Direction>,
    pub flight_steps: i32,
    pub tick_count: i32,
}

impl Default for ShulkerBullet {
    fn default() -> Self {
        Self { pos: Vec3::default(), vel: Vec3::default(), target_delta: Vec3::default(),
               move_direction: Some(Direction::Up), flight_steps: 0, tick_count: 0 }
    }
}

/// The target a bullet chases: the four facts the jar reads off it — its position, its height, and whether it is still worth chasing
/// (`isAlive() && !(Player && isSpectator())`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShulkerTarget {
    pub pos: Vec3,
    pub height: f32,
    pub alive: bool,
    pub spectator: bool,
}

impl ShulkerTarget {
    /// `ShulkerBullet.tick @52-74`:
    /// `target != null && target.isAlive() && !(target is Player && spectator)`.
    #[inline]
    pub fn chases(&self) -> bool {
        self.alive && !self.spectator
    }
}

/// `Vec3i.closerToCenterThan(Position, double)`: the body is nearer than `distance` to the cell's centre, compared squared.
#[inline]
pub fn shulker_bullet_closer_than(cell: BlockPos, p: Vec3, distance: f64) -> bool {
    let dx = cell[0] as f64 + 0.5 - p.x;
    let dy = cell[1] as f64 + 0.5 - p.y;
    let dz = cell[2] as f64 + 0.5 - p.z;
    dx * dx + dy * dy + dz * dz < distance * distance
}

/// `ShulkerBullet.tick @77-130`: `Mth.clamp(d * 1.025, -1.0, 1.0)` per axis.
#[inline]
pub fn shulker_bullet_grow(delta: Vec3) -> Vec3 {
    let limit = SHULKER_BULLET_TARGET_LIMIT;
    let axis = |d: f64| (d * SHULKER_BULLET_TARGET_GROWTH).clamp(-limit, limit);
    Vec3::new(axis(delta.x), axis(delta.y), axis(delta.z))
}

/// `ShulkerBullet.tick @134-182`: `velocity + (delta - velocity) * 0.2` per axis.
#[inline]
pub fn shulker_bullet_chase(vel: Vec3, delta: Vec3) -> Vec3 {
    let axis = |v: f64, d: f64| v + (d - v) * SHULKER_BULLET_CHASE;
    Vec3::new(axis(vel.x, delta.x), axis(vel.y, delta.y), axis(vel.z, delta.z))
}

/// `ShulkerBullet.tick @188-189`: `applyGravity()` — the bullet's `0.04d`, on the vertical alone.
#[inline]
pub fn shulker_bullet_fall(vel: &mut Vec3) {
    SHULKER_BULLET_BODY.gravity(vel, false);
}

/// `ShulkerBullet.tick @42-189`: the steering half of the tick — a chased target grows its delta and pulls the velocity onto it; no target at all leaves the
/// bullet to fall.
pub fn shulker_bullet_steer(bullet: &mut ShulkerBullet, target: Option<ShulkerTarget>) {
    match target.filter(|t| t.chases()) {
        Some(_) => {
            bullet.target_delta = shulker_bullet_grow(bullet.target_delta);
            bullet.vel = shulker_bullet_chase(bullet.vel, bullet.target_delta);
        }
        None => shulker_bullet_fall(&mut bullet.vel),
    }
}

/// `ShulkerBullet.tick @193-217`: the tick's move, which is `pos + velocity` — the sweep is only asked what it ran into, and the bullet lands on
/// the ray's hit only by not using it.
pub fn shulker_bullet_move(world: &impl crate::World, bullet: &mut ShulkerBullet, targets: &[crate::basis::body::Target]) -> crate::basis::body::Hit {
    bullet.tick_count += 1;
    let (hit, _) = crate::basis::body::trace(world, bullet.pos, bullet.vel, bullet.tick_count, SHULKER_BULLET_SIZE, targets);
    bullet.pos = bullet.pos.plus(bullet.vel);
    hit
}

/// `ShulkerBullet.selectNextMoveDirection @0-641`: the direction and the delta the bullet steers on for the next `flightSteps` ticks. `axis` is the axis of the
/// direction being replaced (the jar's `null` when the bullet has none), `empty` is `Level.isEmptyBlock` and `rng` the bullet's own random: one `nextInt(6)` for the
/// first guess, one per retry, then — when a face beside the target is open toward it — one more `nextInt(list.size())` that overrides the guess, and finally one
/// `nextInt(5)` for the step count.
pub fn shulker_bullet_select<R: crate::math::RandomSource + ?Sized>(
    bullet: &mut ShulkerBullet,
    axis: Option<crate::Axis>,
    target: Option<ShulkerTarget>,
    rng: &mut R,
    empty: impl Fn(BlockPos) -> bool,
) {
    let (at, d) = match target {
        None => {
            let [x, y, z] = crate::world::block_pos(bullet.pos);
            ([x, y - 1, z], 0.5f64)
        }
        Some(t) => {
            let d = t.height as f64 * 0.5;
            (crate::world::block_pos(Vec3::new(t.pos.x, t.pos.y + d, t.pos.z)), d)
        }
    };
    let (mut e, mut f, mut g) = (at[0] as f64 + 0.5, at[1] as f64 + d, at[2] as f64 + 0.5);
    let mut direction: Option<Direction> = None;
    if !shulker_bullet_closer_than(at, bullet.pos, SHULKER_BULLET_ARRIVAL) {
        let here = crate::world::block_pos(bullet.pos);
        // The face beside the target along the axis being replaced, taken when the bullet is still
        // short of the target on that axis and the cell beside it is open.
        let faces = |axis: crate::Axis| match axis {
            crate::Axis::X => (Direction::West, Direction::East),
            crate::Axis::Y => (Direction::Down, Direction::Up),
            crate::Axis::Z => (Direction::North, Direction::South),
        };
        let open = axis
            .and_then(|axis| {
                let (back, forward) = faces(axis);
                let i = axis as usize;
                if here[i] < at[i] { Some(forward) } else if here[i] > at[i] { Some(back) } else { None }
            })
            .filter(|face| empty(face.relative_by(here, 1)));
        // `Direction.getRandom(random)`: `VALUES[nextInt(6)]`, the 3D data order. The jar draws it
        // even when a face beside the target is open, and then draws again to pick that face.
        let mut dir = Direction::ALL[rng.next_int(6) as usize];
        match open {
            None => {
                let mut i = SHULKER_BULLET_DIRECTION_RETRIES;
                while !empty(dir.relative_by(at, 1)) {
                    if i <= 0 {
                        break;
                    }
                    dir = Direction::ALL[rng.next_int(6) as usize];
                    i -= 1;
                }
            }
            Some(face) => {
                // `list.get(random.nextInt(list.size()))`: one axis holds at most one face, so the
                // bound is one and the draw is that index.
                let _ = rng.next_int(1);
                dir = face;
            }
        }
        direction = Some(dir);
        let step = dir.step();
        e = bullet.pos.x + step[0] as f64;
        f = bullet.pos.y + step[1] as f64;
        g = bullet.pos.z + step[2] as f64;
    }
    // `setMoveDirection(dir)`: the far branch lands on a direction, the near one clears it.
    bullet.move_direction = direction;
    let (h, i, j) = (e - bullet.pos.x, f - bullet.pos.y, g - bullet.pos.z);
    let k = (h * h + i * i + j * j).sqrt();
    let scaled = |d: f64| d / k * SHULKER_BULLET_SPEED;
    bullet.target_delta = if k == 0.0 { Vec3::default() } else { Vec3::new(scaled(h), scaled(i), scaled(j)) };
    bullet.flight_steps = SHULKER_BULLET_FLIGHT_STEPS + rng.next_int(SHULKER_BULLET_FLIGHT_STEPS_BOUND) * SHULKER_BULLET_FLIGHT_STEPS;
}

/// `ShulkerBullet.<init> @0-71`: the bullet starts at its owner's box centre — its facing is the owner's rotation, which this state does not carry — its
/// direction `UP`, and the constructor's own direction selection runs before the first tick.
pub fn shulker_bullet_spawn<R: crate::math::RandomSource + ?Sized>(
    owner_center: Vec3,
    axis: Option<crate::Axis>,
    target: Option<ShulkerTarget>,
    rng: &mut R,
    empty: impl Fn(BlockPos) -> bool,
) -> ShulkerBullet {
    let mut bullet = ShulkerBullet { pos: owner_center, ..ShulkerBullet::default() };
    shulker_bullet_select(&mut bullet, axis, target, rng, empty);
    bullet
}

/// `ShulkerBullet.tick @336-515`: the turn the flight steps and the wall ahead earn — the countdown runs first and may turn the bullet, and the direction it
/// lands on is then tested against the cell it is flying into (`loadedAndEntityCanStandOn`) and against the target's own plane along that axis. Either test may choose
/// again, so one tick can draw twice.
pub fn shulker_bullet_maintain<R: crate::math::RandomSource + ?Sized>(
    bullet: &mut ShulkerBullet, target: Option<ShulkerTarget>, rng: &mut R,
    empty: impl Fn(BlockPos) -> bool, stands_on: impl Fn(BlockPos) -> bool,
) {
    let Some(target) = target else { return };
    if bullet.flight_steps > 0 {
        bullet.flight_steps -= 1;
        if bullet.flight_steps == 0 {
            let axis = bullet.move_direction.map(|d| d.axis());
            shulker_bullet_select(bullet, axis, Some(target), rng, &empty);
        }
    }
    let Some(direction) = bullet.move_direction else { return };
    let axis = direction.axis();
    let (here, there) = (crate::world::block_pos(bullet.pos), crate::world::block_pos(target.pos));
    let blocked = stands_on(direction.relative_by(here, 1));
    let alongside = here[axis as usize] == there[axis as usize];
    if blocked || alongside {
        shulker_bullet_select(bullet, Some(axis), Some(target), rng, &empty);
    }
}

/// `ProjectileUtil.rotateTowardsMovement(entity, speed)`: `yRot` toward `atan2(vz, vx) * 57.2957763671875 + 90` and `xRot` toward
/// `atan2(horizontalDistance, vy) * 57.2957763671875 - 90`, each old facing first brought within half a turn, then `Mth.lerp(speed, old, new)`;
/// a body that does not move keeps its facing. Answers `(xRot, yRot)`.
pub fn rotate_towards_movement(x_rot: f32, y_rot: f32, vel: Vec3, speed: f32) -> (f32, f32) {
    if vel.length_sqr() == 0.0 {
        return (x_rot, y_rot);
    }
    let deg = 57.295_776_367_187_5f64;
    let turn = |old: f32, new: f32| {
        let mut from = old;
        while new - from < -180.0 { from -= 360.0; }
        while new - from >= 180.0 { from += 360.0; }
        from + speed * (new - from)
    };
    let y = (math::atan2(vel.z, vel.x) * deg) as f32 + 90.0;
    let x = (math::atan2(vel.horizontal_sqr().sqrt(), vel.y) * deg) as f32 - 90.0;
    (turn(x_rot, x), turn(y_rot, y))
}

/// `ShulkerBullet.canHitEntity @0-20`: the projectile's own test, and a target of no physics is still not hit.
#[inline]
pub const fn shulker_bullet_can_hit(projectile_can_hit: bool, target_no_physics: bool) -> bool { projectile_can_hit && !target_no_physics }

/// `ShulkerBullet.onHitEntity @93-132`: a living target takes `LEVITATION` `200` ticks at amplifier `0` when the hurt landed.
#[inline]
pub const fn shulker_bullet_levitates(hurt_landed: bool) -> bool { hurt_landed }

/// `ShulkerBullet.checkDespawn @0-17`: on `PEACEFUL` the bullet removes itself at once.
#[inline]
pub const fn shulker_bullet_despawns(peaceful: bool) -> bool { peaceful }

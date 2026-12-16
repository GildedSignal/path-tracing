//! Bow, crossbow, arrow, throwable (snowball/egg), and fishing-hook laws ported
//! bit-for-bit from Mojang 26.2 `server-26.2.jar` + JOML 1.10.8. Every launch is
//! `basis::body::launch` with the item's power, inaccuracy and roll.

use crate::{math, Vec3};
use crate::basis::body::{launch, triangle, AffineBody, Launch, THROWABLE};
use crate::items::linear;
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
pub fn calculate_up_vector(x_rot: f32, y_rot: f32) -> (f32, f32, f32) {
    calculate_view_vector(x_rot - 90.0f32, y_rot)
}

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
/// No lower clamp is applied here.
#[inline]
pub fn bow_power_for_time(draw_ticks: i32) -> f32 {
    let f = draw_ticks as f32 / 20.0f32;
    ((f * f + f * 2.0f32) / 3.0f32).min(1.0f32)
}

/// `BowItem.releaseUsing @54-65`: releases iff `(double)power >= 0.1d`.
#[inline]
pub const fn bow_releases(power: f32) -> bool {
    (power as f64) >= BOW_MIN_RELEASE_POWER
}

/// `BowItem.releaseUsing @112-116`: `power * 3.0f`.
#[inline]
pub const fn bow_launch_speed(power: f32) -> f32 {
    power * BOW_VELOCITY_SCALE
}

/// `BowItem.releaseUsing @117-121`: crit arrow iff `power == 1.0f`.
#[inline]
pub const fn bow_is_crit(power: f32) -> bool {
    power == 1.0f32
}

/// Evaluates `BowItem.releaseUsing` for `charge_ticks = 72000 - time_left`.
#[inline]
pub fn bow_release(charge_ticks: i32) -> Option<BowRelease> {
    let power = bow_power_for_time(charge_ticks);
    if !bow_releases(power) {
        return None;
    }
    Some(BowRelease {
        power,
        speed: bow_launch_speed(power),
        crit: bow_is_crit(power),
    })
}

/// `BowItem.getUseDuration @0-2`: `72000`.
pub const BOW_USE_DURATION: i32 = 72000;
/// `BowItem.MAX_DRAW_DURATION`: the divisor `getPowerForTime` reads, and the tick a full draw lands
/// on.
pub const BOW_MAX_DRAW_DURATION: i32 = 20;
/// `BowItem.DEFAULT_RANGE`.
pub const BOW_DEFAULT_RANGE: i32 = 15;
/// `Items.<clinit> @9624`: `durability(384)`.
pub const BOW_DURABILITY: i32 = 384;
/// `BowItem.releaseUsing @157`: the shot's sound, `volume 1.0f`.
pub const BOW_SOUND_VOLUME: f32 = 1.0;

/// What a `use` answers when the item does not throw: `startUsingItem` with `CONSUME`, a shot from a
/// loaded crossbow, or `FAIL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseOutcome {
    /// `Player.startUsingItem(hand)` and `InteractionResult.CONSUME`.
    StartUsing,
    /// `CrossbowItem.use @33-52`: a loaded crossbow performs its shot on the use itself.
    Shoot,
    /// `InteractionResult.FAIL`.
    Fail,
}

/// `BowItem.use @0-50`: `flag = !player.getProjectile(stack).isEmpty(); if (!hasInfiniteMaterials &&
/// !flag) return FAIL;` else the hand starts using the bow and the use answers `CONSUME`.
#[inline]
pub const fn bow_use(has_projectile: bool, has_infinite_materials: bool) -> UseOutcome {
    if has_projectile || has_infinite_materials { UseOutcome::StartUsing } else { UseOutcome::Fail }
}

/// `BowItem.releaseUsing @151-181`: pitch `1.0f / (level.random.nextFloat() * 0.4f + 1.2f) + power *
/// 0.5f` — one draw on the level's random, taken after the shot, so the projectile's own six come
/// first.
#[inline]
pub fn bow_sound_pitch(draw: f32, power: f32) -> f32 {
    1.0f32 / (draw * 0.4f32 + 1.2f32) + power * 0.5f32
}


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

/// `EnchantmentHelper.modifyCrossbowChargingTime @0-28` with `quick_charge.json`: unenchanted is
/// the bare base, otherwise `max(0.0f, 1.25f + <the level row>)` — `-0.25` at level 1, `-0.5` at
/// level 2, the same `linear` row every enchantment in this file is read through.
#[inline]
pub fn crossbow_charging_time_seconds(quick_charge_level: u8) -> f32 {
    if quick_charge_level == 0 { return CROSSBOW_BASE_CHARGE_SECONDS; }
    let per = CROSSBOW_QUICK_CHARGE_PER_LEVEL;
    (CROSSBOW_BASE_CHARGE_SECONDS + linear(per, per, quick_charge_level as i32)).max(0.0f32)
}

/// `CrossbowItem.getChargeDuration @0-17`: `Mth.floor(modifyCrossbowChargingTime * 20.0f)`.
/// Quick Charge `0..=3` -> `25 / 20 / 15 / 10` ticks.
#[inline]
pub fn crossbow_charge_duration(quick_charge_level: u8) -> i32 {
    math::floor_f32(crossbow_charging_time_seconds(quick_charge_level) * 20.0f32)
}

/// `CrossbowItem.getShootingPower @0-15`: `1.6f` if firework rocket is loaded, else `3.15f`.
#[inline]
pub const fn crossbow_shooting_power(is_firework: bool) -> f32 {
    if is_firework {
        CROSSBOW_FIREWORK_POWER
    } else {
        CROSSBOW_ARROW_POWER
    }
}

/// `CrossbowItem.getUseDuration @0-2`: `72000`.
pub const CROSSBOW_USE_DURATION: i32 = 72000;
/// `CrossbowItem.DEFAULT_RANGE`.
pub const CROSSBOW_DEFAULT_RANGE: i32 = 8;
/// `Items.<clinit> @18106`: `durability(465)`.
pub const CROSSBOW_DURABILITY: i32 = 465;
/// `CrossbowItem.MOB_ARROW_POWER`: the speed a mob's crossbow shoots its arrow at.
pub const CROSSBOW_MOB_ARROW_POWER: f32 = 1.6;
/// `CrossbowItem.START_SOUND_PERCENT` and `MID_SOUND_PERCENT`: where along the charge the two loading
/// sounds land.
pub const CROSSBOW_START_SOUND_PERCENT: f32 = 0.2;
pub const CROSSBOW_MID_SOUND_PERCENT: f32 = 0.5;

/// `CrossbowItem.use @0-87`: a loaded crossbow shoots on the use itself; an unloaded one holding ammo
/// resets its two sound flags and starts the charge; with neither it answers `FAIL`.
#[inline]
pub fn crossbow_use(loaded: bool, has_projectile: bool) -> UseOutcome {
    if loaded {
        UseOutcome::Shoot
    } else if has_projectile {
        UseOutcome::StartUsing
    } else {
        UseOutcome::Fail
    }
}

/// `CrossbowItem.getPowerForTime @0-34`: `charge_ticks / charge_duration` in `f32`, clamped above at
/// `1.0f` and never below — the crossbow's charge is the bow's curve without the square.
#[inline]
pub fn crossbow_charge_progress(charge_ticks: i32, charge_duration: i32) -> f32 {
    let f = charge_ticks as f32 / charge_duration as f32;
    if f > 1.0f32 { 1.0f32 } else { f }
}

/// `CrossbowItem.releaseUsing @0-35`: it releases iff the charge is full and the crossbow is loaded —
/// the shot itself is the next `use`, not the release.
#[inline]
pub const fn crossbow_releases(progress: f32, is_charged: bool) -> bool {
    progress >= 1.0f32 && is_charged
}

/// `CrossbowItem.onUseTick @122-159` with `tryLoadProjectiles @0-35`: a full charge draws the ammo
/// into `CHARGED_PROJECTILES` when the crossbow was not already loaded, and the end sound plays only
/// when that draw held something.
#[inline]
pub const fn crossbow_loads(progress: f32, is_charged: bool) -> bool {
    progress >= 1.0f32 && !is_charged
}

/// `CrossbowItem.getShotPitch @0-22` and `getRandomShotPitch @0-32`: the fan's first projectile is
/// `1.0f`; each later one takes one draw on the shooter's random — `0.63f` on an odd index, `0.43f` on
/// an even one, plus `1.0f / (draw * 0.5f + 1.8f)`.
#[inline]
pub fn crossbow_shot_pitch(index: usize, draw: f32) -> f32 {
    if index == 0 {
        return 1.0f32;
    }
    let base = if index % 2 == 1 { 0.63f32 } else { 0.43f32 };
    base + 1.0f32 / (draw * 0.5f32 + 1.8f32)
}

/// `ProjectileWeaponItem.getDurabilityUse @0-2` (one point) and `CrossbowItem.getDurabilityUse @0-15`
/// (three for a firework rocket): what one projectile takes off the weapon, through
/// `items::durability_change`.
#[inline]
pub const fn weapon_durability_use(is_firework: bool) -> i32 {
    if is_firework { 3 } else { 1 }
}

/// `ProjectileWeaponItem.useAmmo @0-123`: what one projectile takes from the ammo stack — none for
/// the intangible copies `draw` hands every projectile after the first, for an infinite-materials
/// shooter, off the server, or for `infinity.json`'s `ammo_use set 0`; otherwise one.
#[inline]
pub const fn ammo_use(
    intangible: bool,
    has_infinite_materials: bool,
    is_server: bool,
    infinite_quiver: bool,
) -> i32 {
    if intangible || has_infinite_materials || !is_server || infinite_quiver { 0 } else { 1 }
}

/// `EnchantmentHelper.processProjectileCount` with `multishot.json`'s `projectile_count add 2.0`: a
/// `draw` hands two more copies than the one it starts from.
#[inline]
pub const fn projectile_count(multishot_level: u8) -> i32 {
    if multishot_level > 0 { 3 } else { 1 }
}

/// `ProjectileWeaponItem.shoot @10-125`:
/// computes the yaw/axis fan angle (degrees) for the `index`-th of `count` projectiles.
/// With `count = 3, spread_degrees = 10.0` (Multishot I), indices `0, 1, 2` yield `0.0, -10.0, +10.0`.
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
pub fn crossbow_multishot_angles(spread_degrees: f32) -> [f32; 3] {
    std::array::from_fn(|index| projectile_fan_angle(index, 3, spread_degrees))
}

/// `org.joml.Quaternionf.setAngleAxis(DDDD) @0-54` with `org.joml.Math.cosFromSinInternal(DD)`.
fn joml_quaternion_axis_angle(angle: f64, ax: f64, ay: f64, az: f64) -> (f32, f32, f32, f32) {
    let half = angle * 0.5f64;
    let sin = half.sin();
    let mut cos = (1.0f64 - sin * sin).sqrt();
    let a = half + 1.5707963267948966f64;
    let two_pi = 6.283185307179586f64;
    let mut reduced = a - ((a / two_pi) as i32) as f64 * two_pi;
    if reduced < 0.0f64 {
        reduced += two_pi;
    }
    if reduced >= 3.141592653589793f64 {
        cos = -cos;
    }
    ((ax * sin) as f32, (ay * sin) as f32, (az * sin) as f32, cos as f32)
}

/// `org.joml.Quaternionf.transform(FFFLorg/joml/Vector3f) @0-262` via `org.joml.Math.fma`.
/// With default `org.joml.Options.USE_MATH_FMA == false`, `Runtime.HAS_Math_fma` is `false`,
/// so JOML executes unfused `a * b + c`.
fn joml_rotate_vec3f(v: (f32, f32, f32), q: (f32, f32, f32, f32)) -> (f32, f32, f32) {
    let (x, y, z) = v;
    let (qx, qy, qz, qw) = q;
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

/// `CrossbowItem.shootProjectile @91-173` (non-targeted player shot):
/// rotates `view = calculateViewVector(xRot, yRot)` by `angle_deg * 0.017453292f`
/// radians around `up = calculateUpVector(xRot, yRot)` via JOML `Quaternionf`,
/// then calls `Projectile.shoot(shot.x, shot.y, shot.z, speed, inaccuracy)`
/// (note: crossbow does NOT add shooter `knownMovement`).
pub fn crossbow_launch(
    x_rot: f32,
    y_rot: f32,
    angle_deg: f32,
    speed: f32,
    inaccuracy: f32,
    draws: [f64; 6],
) -> Launch {
    let up = calculate_up_vector(x_rot, y_rot);
    let view = calculate_view_vector(x_rot, y_rot);
    let q = joml_quaternion_axis_angle(
        (angle_deg * 0.017453292f32) as f64,
        up.0 as f64,
        up.1 as f64,
        up.2 as f64,
    );
    let shot = joml_rotate_vec3f(view, q);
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
        Self {
            pos: Vec3::default(),
            vel: Vec3::default(),
            in_ground: false,
            in_ground_time: 0,
            shake_time: 0,
            life: 0,
            crit: false,
            pierce_level: 0,
            base_damage: ARROW_BASE_DAMAGE,
        }
    }
}

/// `AbstractArrow.tick @13-583` (free flight / grounded ageing, no block or entity hit):
/// - Decrements `shake_time` if positive.
/// - Grounded arrows increment `life` (`tickDespawn`, returns `false` at `life >= 1200`)
///   and `in_ground_time`.
/// - Airborne arrows move by the PRE-drag velocity `d` captured at `@13-17`:
///   water inertia `0.6f` applies BEFORE the move (`@279-290`), `pos += d` (`@526-546`),
///   air drag `0.99f` applies AFTER the move when `!in_water_after` (`@549-561`),
///   and gravity `0.05d` applies last (`@564-576`).
/// Returns `true` if still alive (not despawned).
pub fn arrow_free_tick(
    arrow: &mut ArrowState,
    in_water_before: bool,
    in_water_after: bool,
) -> bool {
    crate::basis::clock::COOLDOWN.cool(&mut arrow.shake_time);
    if arrow.in_ground {
        arrow.life += 1;
        arrow.in_ground_time += 1;
        return arrow.life < ARROW_DESPAWN_TICKS;
    }
    arrow.in_ground_time = 0;
    use crate::basis::body::{Medium, Order, ARROW};
    let medium = Medium::Crossing { water_before: in_water_before, water_after: in_water_after };
    arrow.pos = ARROW.advance(Order::GravityMoveDrag, &mut arrow.vel, medium, 1.0, |delta| arrow.pos.plus(delta));
    true
}

/// `java.lang.Math.signum(double)`: preserves `0.0` / `-0.0` / `NaN` (unlike Rust `f64::signum`).
#[inline]
fn java_signum(d: f64) -> f64 {
    if d.is_nan() || d == 0.0 {
        d
    } else if d < 0.0 {
        -1.0
    } else {
        1.0
    }
}

/// `AbstractArrow.onHitBlock @56-183`:
/// backs off `(float)0.05f` (`0.05000000074505806`) along each `Math.signum(vel)` axis,
/// zeroes velocity, sets `in_ground = true`, `shake_time = 7`, clears `crit` and `pierce_level`.
pub fn arrow_hit_block(arrow: &mut ArrowState) {
    let back = Vec3::new(
        java_signum(arrow.vel.x),
        java_signum(arrow.vel.y),
        java_signum(arrow.vel.z),
    )
    .scale(ARROW_STICK_BACKOFF);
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

/// `AbstractArrow.onHitEntity @98-113`:
/// `Mth.ceil(Mth.clamp((double) speed_f32 * base_damage, 0.0, 2.147483647E9))`.
#[inline]
pub fn arrow_damage_from_speed(speed_f32: f32, base_damage: f64) -> i32 {
    let scaled = (speed_f32 as f64 * base_damage).clamp(0.0f64, ARROW_MAX_DAMAGE);
    math::ceil(scaled)
}

/// `AbstractArrow.onHitEntity @10-113`:
/// truncates `vel.length()` to `f32` before multiplying by `base_damage`.
#[inline]
pub fn arrow_damage(vel: Vec3, base_damage: f64) -> i32 {
    let speed_f32 = vel.length_sqr().sqrt() as f32;
    arrow_damage_from_speed(speed_f32, base_damage)
}

/// `AbstractArrow.onHitEntity @203-208`: exclusive upper bound for `random.nextInt(damage / 2 + 2)`.
#[inline]
pub const fn arrow_crit_bonus_bound(damage: i32) -> i32 {
    damage / 2 + 2
}

/// `AbstractArrow.onHitEntity @199-230`: `Math.min((long)crit_roll + (long)damage, 2147483647L)`.
#[inline]
pub fn arrow_crit_damage(damage: i32, crit_roll: i32) -> i32 {
    ((crit_roll as i64) + (damage as i64)).min(2_147_483_647) as i32
}

/// `AbstractArrow.doKnockback @28-44` with `punch.json` (`add`, `linear { base: 1.0, per_level_above_first: 1.0 }`).
#[inline]
pub fn arrow_punch_knockback(punch_level: u8) -> f32 {
    if punch_level == 0 { 0.0f32 } else { linear(1.0, 1.0, punch_level as i32) }
}

/// `AbstractArrow.doKnockback @46-120`:
/// `imp = normalize(v * (1, 0, 1)) * (knockback * 0.6 * max(0, 1 - knockback_resistance))`;
/// when `knockback > 0 && imp.lengthSqr() > 0`, applies `target.push(imp.x, 0.1, imp.z)`.
pub fn arrow_punch_push(
    velocity: Vec3,
    knockback: f32,
    knockback_resistance: f64,
) -> Option<Vec3> {
    let kb = knockback as f64;
    if kb <= 0.0f64 {
        return None;
    }
    let resist = (1.0f64 - knockback_resistance).max(0.0f64);
    let imp = velocity
        .multiply(Vec3::new(1.0, 0.0, 1.0))
        .normalize()
        .scale(kb * 0.6f64 * resist);
    if imp.length_sqr() > 0.0f64 {
        Some(Vec3::new(imp.x, 0.1f64, imp.z))
    } else {
        None
    }
}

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

/// `ThrownExperienceBottle.getDefaultGravity @0-3`: `0.07d`, over `ThrowableProjectile`'s
/// `getAirDrag` `0.99f` and `applyInertia`'s water `0.8f`.
pub const EXPERIENCE_BOTTLE_BODY: AffineBody =
    AffineBody { gravity: 0.07, water_gravity: None, air_drag: 0.99, drag_y: 0.99, water_drag: 0.8 };
/// `AbstractThrownPotion.getDefaultGravity @0-3`: `0.05d`, over the same drags.
pub const POTION_BODY: AffineBody =
    AffineBody { gravity: 0.05, water_gravity: None, air_drag: 0.99, drag_y: 0.99, water_drag: 0.8 };
/// `AbstractWindCharge`: `accelerationPower 0.0d` and `getInertia`/`getLiquidInertia` `1.0f`, so the
/// charge flies the launch's straight line — no gravity, no drag in air or water (`AbstractHurtingProjectile.applyInertia`
/// is `(v + normalize(v) * accelerationPower) * inertia`, and both of its inputs are the neutral one).
pub const WIND_CHARGE_BODY: AffineBody =
    AffineBody { gravity: 0.0, water_gravity: None, air_drag: 1.0, drag_y: 1.0, water_drag: 1.0 };

/// One `Item implements ProjectileItem` row: the shot `spawnProjectileFromRotation` is handed, the
/// body the projectile flies, where it spawns, what its `use` costs and what it leaves on cooldown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Throwable {
    /// The `zRot` argument: it offsets the shot's pitch alone, so the bottle and the two potions
    /// leave the hand aimed `-20.0f` low.
    pub pitch_rotation: f32,
    pub power: f32,
    pub inaccuracy: f32,
    pub body: AffineBody,
    /// The spawn's `getEyeY()` drop: `0.1f` for a `ThrowableItemProjectile`, `0.0` for the wind
    /// charge, whose constructor is handed the eye itself.
    pub eye_drop: f64,
    /// The `useCooldown` component's seconds; `0.0` is a row with no component.
    pub cooldown_seconds: f32,
    /// `Item.Properties.stacksTo`, or the 64 a registration that states none gets.
    pub stack_size: i32,
}

/// `EggItem.use @73-76`: `(0.0f, 1.5f, 1.0f)`; gravity `0.03d` (`ThrowableProjectile`); `stacksTo(16)`
/// (`Items.<clinit> @12854`).
pub const EGG: Throwable = Throwable {
    pitch_rotation: 0.0,
    power: SNOWBALL_SHOOT_POWER,
    inaccuracy: 1.0,
    body: THROWABLE,
    eye_drop: THROWABLE_SPAWN_EYE_DROP,
    cooldown_seconds: 0.0,
    stack_size: 16,
};
/// `SnowballItem.use @73-76`: the egg's row, `stacksTo(16)` (`Items.<clinit> @12436`).
pub const SNOWBALL: Throwable = Throwable {
    pitch_rotation: 0.0,
    power: SNOWBALL_SHOOT_POWER,
    inaccuracy: 1.0,
    body: THROWABLE,
    eye_drop: THROWABLE_SPAWN_EYE_DROP,
    cooldown_seconds: 0.0,
    stack_size: 16,
};
/// `ExperienceBottleItem.use @73-77`: `(-20.0f, 0.7f, 1.0f)`, gravity `0.07d`, no `stacksTo`
/// (`Items.<clinit> @15003-15023` states rarity and glint only).
pub const EXPERIENCE_BOTTLE: Throwable = Throwable {
    pitch_rotation: -20.0,
    power: 0.7,
    inaccuracy: 1.0,
    body: EXPERIENCE_BOTTLE_BODY,
    eye_drop: THROWABLE_SPAWN_EYE_DROP,
    cooldown_seconds: 0.0,
    stack_size: 64,
};
/// `ThrowablePotionItem.use @31-35`: `(-20.0f, 0.5f, 1.0f)`, gravity `0.05d`, `stacksTo(1)`
/// (`Items.<clinit> @16448`). `SplashPotionItem.use @20-40` plays its sound first and then hands the
/// use to this row.
pub const SPLASH_POTION: Throwable = Throwable {
    pitch_rotation: -20.0,
    power: 0.5,
    inaccuracy: 1.0,
    body: POTION_BODY,
    eye_drop: THROWABLE_SPAWN_EYE_DROP,
    cooldown_seconds: 0.0,
    stack_size: 1,
};
/// `LingeringPotionItem`: the splash's throw exactly (`Items.<clinit> @16538-16559` differs only in
/// `POTION_DURATION_SCALE 0.25f`, which is the cloud's row, not the throw's).
pub const LINGERING_POTION: Throwable = Throwable {
    pitch_rotation: -20.0,
    power: 0.5,
    inaccuracy: 1.0,
    body: POTION_BODY,
    eye_drop: THROWABLE_SPAWN_EYE_DROP,
    cooldown_seconds: 0.0,
    stack_size: 1,
};
/// `WindChargeItem.use @32-36`: `(0.0f, 1.5f, 1.0f)` like the egg's, spawned at the eye and not the
/// eye minus a drop; `getInertia` `1.0f`; `useCooldown(0.5f)` (`Items.<clinit> @15061`) = 10 ticks;
/// no `stacksTo`. Its sound is played **after** the spawn (the other five play theirs first), which
/// changes no state: the two draws are on two randoms.
pub const WIND_CHARGE: Throwable = Throwable {
    pitch_rotation: 0.0,
    power: SNOWBALL_SHOOT_POWER,
    inaccuracy: 1.0,
    body: WIND_CHARGE_BODY,
    eye_drop: 0.0,
    cooldown_seconds: 0.5,
    stack_size: 64,
};

/// `UseCooldown.ticks @0-7`: `(int)(seconds * 20.0f)` — `f2i`, so it truncates toward zero.
#[inline]
pub const fn use_cooldown_ticks(seconds: f32) -> i32 {
    (seconds * 20.0f32) as i32
}

/// `EggItem.use @21-47`: the throw's pitch, `0.4f / (draw * 0.4f + 0.8f)`, off one `nextFloat` on the
/// level's random.
#[inline]
pub fn throw_sound_pitch(draw: f32) -> f32 {
    0.4f32 / (draw * 0.4f32 + 0.8f32)
}

/// `ThrowableItemProjectile.<init> @30-36` and `WindChargeItem.lambda$use$0 @0-30`: the spawn point
/// is the owner's feet on x and z and its eye less the row's drop on y.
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

/// `ServerGamePacketListenerImpl.handleUseItem` (the rotation snapped from the packet) ->
/// `ServerPlayerGameMode.useItem @0-46` (the spectator and the cooldown gates) -> `<Item>.use`:
/// `playSound(null, x, y, z, <throw sound>, 0.5f, 0.4f / (nextFloat() * 0.4f + 0.8f))`,
/// `spawnProjectileFromRotation(factory, level, stack, player, zRot, power, 1.0f)`, `ITEM_USED`,
/// `stack.consume(1, player)`, then `UseCooldown.apply` for the row that carries one.
///
/// `None` is `PASS`: a spectator, an empty hand, or the item's own cooldown still running. The
/// ender pearl is this row with a 20-tick cooldown and its own hit handler (`pearl::use_ender_pearl`).
pub fn throw_item(input: &ThrowUse) -> Option<Thrown> {
    if input.is_spectator
        || input.stack_count <= 0
        || is_on_cooldown(input.cooldown_end_tick, input.tick_count)
    {
        return None;
    }
    let item = input.item;
    Some(Thrown {
        spawn: throw_spawn(item, input.owner_pos, input.eye_height),
        launch: launch(
            math::wrap_degrees(input.x_rot),
            math::wrap_degrees(input.y_rot),
            item.pitch_rotation,
            item.power,
            item.inaccuracy,
            input.draws,
            input.known_movement,
            input.on_ground,
        ),
        sound_pitch: throw_sound_pitch(input.sound_draw),
        remaining_stack: if input.has_infinite_materials {
            input.stack_count
        } else {
            input.stack_count - 1
        },
        cooldown_end_tick: (item.cooldown_seconds > 0.0f32).then(|| {
            add_cooldown_end_tick(input.tick_count, use_cooldown_ticks(item.cooldown_seconds))
        }),
    })
}

/// `ThrownEgg.onHit @15-46`: `nextInt(8) == 0` lays one chick and then, on that branch only,
/// `nextInt(32) == 0` raises it to four — so the second draw happens only inside the first's.
#[inline]
pub fn egg_chicks(roll8: i32, roll32: impl FnOnce() -> i32) -> i32 {
    if roll8 != 0 { 0 } else if roll32() == 0 { 4 } else { 1 }
}

/// `ThrownExperienceBottle.onHit @35-58`: `3 + nextInt(5) + nextInt(5)` orbs — two draws on the
/// bottle's own random, and `2002` as the level event.
#[inline]
pub const fn experience_bottle_orbs(draws: [i32; 2]) -> i32 {
    3 + draws[0] + draws[1]
}

/// `Snowball.onHitEntity @0-41`: `3` against a blaze, `0` against anything else.
#[inline]
pub const fn snowball_damage(is_blaze: bool) -> f32 {
    if is_blaze { 3.0f32 } else { 0.0f32 }
}


// ============================================================================
// FireworkRocketItem and FireworkRocketEntity
// ============================================================================

/// `FireworkRocketItem.ROCKET_PLACEMENT_OFFSET`: a `useOn` places the rocket this far along the
/// clicked face.
pub const FIREWORK_PLACEMENT_OFFSET: f64 = 0.15;
/// `FireworkRocketItem.CRAFTABLE_DURATIONS`: the flight durations a crafted rocket may carry.
pub const FIREWORK_CRAFTABLE_DURATIONS: [u8; 3] = [1, 2, 3];
/// `FireworkRocketEntity.<init>(Level, ItemStack, LivingEntity) @111`: ten ticks a flight level.
pub const FIREWORK_LIFETIME_PER_FLIGHT: i32 = 10;
/// `Fireworks.<init>`'s `flight_duration` on the registered item (`Items.<clinit> @15743`:
/// `new Fireworks(1, List.of())`): a rocket that states none flies a level one.
pub const FIREWORK_DEFAULT_FLIGHT_DURATION: i32 = 1;

/// `FireworkRocketEntity.<init>(Level, ItemStack, LivingEntity) @111-141`: `f` starts at one, the
/// rocket's `FIREWORKS.flightDuration` adds to it, and
/// `lifetime = 10 * f + random.nextInt(6) + random.nextInt(7)` — two draws on the rocket's own random,
/// after the two triangles of its velocity.
#[inline]
pub fn firework_lifetime(flight_duration: i32, draws: [i32; 2]) -> i32 {
    FIREWORK_LIFETIME_PER_FLIGHT * (1 + flight_duration) + draws[0] + draws[1]
}

/// `FireworkRocketEntity.<init> @78-108`:
/// `(triangle(0.0, 0.002297), 0.05, triangle(0.0, 0.002297))` — two triangles, four `nextDouble` on
/// the rocket's own random.
#[inline]
pub fn firework_spawn_velocity(draws: [f64; 4]) -> Vec3 {
    Vec3::new(
        triangle(0.0, 0.002297, [draws[0], draws[1]]),
        0.05,
        triangle(0.0, 0.002297, [draws[2], draws[3]]),
    )
}

/// `FireworkRocketEntity.tick @57-174`: an attached rocket pushes its rider every tick it fall-flies,
/// `v + (look * 0.1 + (look * 1.5 - v) * 0.5)` per axis. The look term is the 1.5 boost, not the
/// velocity's own growth: the second term pulls the velocity back toward `look * 1.5`.
#[inline]
pub fn firework_boost(delta: Vec3, look: Vec3) -> Vec3 {
    delta.plus(Vec3::new(
        look.x * 0.1 + (look.x * 1.5 - delta.x) * 0.5,
        look.y * 0.1 + (look.y * 1.5 - delta.y) * 0.5,
        look.z * 0.1 + (look.z * 1.5 - delta.z) * 0.5,
    ))
}

/// `FireworkRocketItem.useOn @44-129`: the rocket is placed at the click moved
/// `ROCKET_PLACEMENT_OFFSET` along the clicked face's step, and the stack shrinks by one.
#[inline]
pub fn firework_placed_at(click: Vec3, step: [i32; 3]) -> Vec3 {
    let offset = FIREWORK_PLACEMENT_OFFSET;
    click.plus(Vec3::new(
        step[0] as f64 * offset,
        step[1] as f64 * offset,
        step[2] as f64 * offset,
    ))
}

/// `FireworkRocketItem.use @0-93`: below a fall-flying player the use fires — the rocket is attached,
/// the leash connections drop (`LEAD_BREAK`), the stack consumes one and `ITEM_USED` is awarded; it
/// answers `PASS` on anyone else.
#[inline]
pub const fn firework_use(is_fall_flying: bool) -> bool {
    is_fall_flying
}

/// `ProjectileItem.DispenseConfig`: the power and uncertainty a dispenser shoots a row with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dispense {
    pub uncertainty: f32,
    pub power: f32,
}

/// `ProjectileItem$DispenseConfig$Builder.<init> @13-22`: uncertainty `6.0f`, power `1.1f`. The egg's
/// and the snowball's rows are this one.
pub const DISPENSE_DEFAULT: Dispense = Dispense { uncertainty: 6.0, power: 1.1 };
/// `ExperienceBottleItem.createDispenseConfig` and `ThrowablePotionItem.createDispenseConfig`: the
/// default's uncertainty times `0.5f` and its power times `1.25f`.
pub const DISPENSE_BOTTLE: Dispense = Dispense { uncertainty: 3.0, power: 1.375 };
/// `WindChargeItem.createDispenseConfig @0-29`: uncertainty `6.6666665f`, power `1.0f`, and the
/// position function `getDispensePosition(source, 1.0, Vec3.ZERO)`.
pub const DISPENSE_WIND_CHARGE: Dispense = Dispense { uncertainty: 6.6666665, power: 1.0 };
/// `FireworkRocketItem.createDispenseConfig @0-29`: uncertainty `1.0f`, power `0.5f`, and the position
/// `center + step * 0.5000099999997474`.
pub const DISPENSE_FIREWORK: Dispense = Dispense { uncertainty: 1.0, power: 0.5 };

/// `ProjectileDispenseBehavior.execute @56-89`: `asProjectile(level, position, stack, direction)` then
/// `Projectile.spawnProjectileUsingShoot(projectile, level, stack, step.x, step.y, step.z, power,
/// uncertainty)` — a shot along the face, with the row's own power and uncertainty, then `shrink(1)`.
#[inline]
pub fn dispense_shot(step: [i32; 3], row: Dispense, draws: [f64; 6]) -> Launch {
    Launch::along(
        Vec3::new(step[0] as f64, step[1] as f64, step[2] as f64),
        row.power,
        row.uncertainty,
        draws,
    )
}

/// `WindChargeItem.asProjectile @0-58`: three `level.random.triangle(step, 0.11485000000000001)`
/// draws — six `nextDouble` on the level's random — make the charge's first velocity, which the
/// dispense's own shot then overwrites. The draws are the row; the velocity they build is not read.
#[inline]
pub fn wind_charge_dispense_velocity(step: [i32; 3], draws: [f64; 6]) -> Vec3 {
    let spread = 0.11485000000000001;
    Vec3::new(
        triangle(step[0] as f64, spread, [draws[0], draws[1]]),
        triangle(step[1] as f64, spread, [draws[2], draws[3]]),
        triangle(step[2] as f64, spread, [draws[4], draws[5]]),
    )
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

/// `FishingHook.<init>(Player, Level, int, int) @16-245`:
/// returns `(spawn_pos, initial_velocity)`.
/// `tri_draws` are the three per-axis `random.triangle(0.5d, 0.0103365d)` draws
/// (pass `[0.5; 3]` for deterministic mode).
pub fn fishing_cast(
    x_rot: f32,
    y_rot: f32,
    owner_pos: Vec3,
    owner_eye_y: f64,
    tri_draws: [f64; 3],
) -> (Vec3, Vec3) {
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
    let len = dir.length_sqr().sqrt();
    let base = FISHING_CAST_SPEED_BASE / len;
    let vel = dir.multiply(Vec3::new(
        base + tri_draws[0],
        base + tri_draws[1],
        base + tri_draws[2],
    ));
    (spawn, vel)
}

/// `FishingHook.pullEntity @10-47`:
/// `(owner.position - hook.position) * 0.1` — taken from the HOOK's position, NOT the target's!
#[inline]
pub fn fishing_pull_impulse(owner_pos: Vec3, hook_pos: Vec3) -> Vec3 {
    owner_pos.minus(hook_pos).scale(FISHING_PULL_SCALE)
}

/// `FishingHook.pullEntity @51-60`: `target_vel + (owner_pos - hook_pos) * 0.1`.
#[inline]
pub fn fishing_pull_velocity(owner_pos: Vec3, hook_pos: Vec3, target_vel: Vec3) -> Vec3 {
    target_vel.plus(fishing_pull_impulse(owner_pos, hook_pos))
}


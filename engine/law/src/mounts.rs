//! `LivingEntity.travelRidden` and the mount overrides, ported from the 26.2
//! server bytecode (class, method and bytecode offsets cited per rule). This is
//! the ridden *layer* only: input transform, rotation sync, jump charge, ridden
//! speed, fall-damage split. The `travel` recurrence underneath (friction,
//! inputVector, move, gravity, drag) is the player law in `movement.rs` — the
//! mount enters it with `setSpeed(getRiddenSpeed(player))` and the mount's
//! `STEP_HEIGHT` attribute (1.0 for horses, `AbstractHorse.createBaseHorseAttributes`).
//!
//! 26.2 execution order (LivingEntity.aiStep offset 562, travelRidden offset 0):
//! when `getControllingPassenger()` is a `Player` and the mount `isAlive()`:
//! `travelRidden(player, travelVector)`:
//!   0:3   `vec3 = getRiddenInput(player, tv)`   (mount override)
//!   7:10  `tickRidden(player, vec3)`            (mount override)
//!   13:17 if `canSimulateMovement()`:
//!         `setSpeed(getRiddenSpeed(player))`    (20:26)
//!         `travel(vec3)`                        (29:31)
//!   else  `setDeltaMovement(Vec3.ZERO)`         (37:41)

use crate::math;
use crate::shapes::Vec3;

/// `PlayerRideableJumping.getPlayerJumpPendingScale(int)` — 26.2 default method.
/// `charge >= 90 -> 1.0f`, else `0.4f + (0.4f * charge) / 90.0f`.
pub fn player_jump_pending_scale(charge: i32) -> f32 {
    if charge >= 90 {
        1.0
    } else {
        0.4f32 + 0.4f32 * charge as f32 / 90.0f32
    }
}

/// `ItemBasedSteering.boostFactor()` — `1.0f + 1.15f * Mth.sin((t/T) * pi)` while boosting.
pub fn boost_factor(boosting: bool, boost_time: i32, boost_time_total: i32) -> f32 {
    if boosting {
        let t = boost_time as f32 / boost_time_total as f32;
        1.0f32 + 1.15f32 * math::sin((t * 3.1415927f32) as f64)
    } else {
        1.0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MountKind {
    /// `AbstractHorse` family (horse, skeleton horse, zombie horse, donkey, mule).
    Horse,
    Pig,
    Strider,
    Camel,
    HappyGhast,
}

/// What one mount *kind* is: the attribute bases its instances start at, and the parameters
/// `getRiddenSpeed` runs with. `MountState` is the instance; this row is the whole difference
/// between the five constructors.
///
/// Attribute bases read from the 26.2 bytecode: `AbstractHorse.createBaseHorseAttributes`
/// (JUMP_STRENGTH 0.7d @3-9, MOVEMENT_SPEED 0.22499999403953552d, STEP_HEIGHT 1.0d,
/// SAFE_FALL_DISTANCE 6.0d, FALL_DAMAGE_MULTIPLIER 0.5d), `Pig.createAttributes` (0.25d @12-18),
/// `Strider.createAttributes` (0.17499999701976776d @3-9), `Camel.createAttributes` (0.09d @12-18,
/// JUMP_STRENGTH 0.41999998688697815d @21-27, SAFE_FALL_DISTANCE 6.0d), `HappyGhast.createAttributes`
/// (0.05d). JUMP_STRENGTH's own default is 0.41999998688697815d — `Attributes.<clinit>` @514-539
/// registers it so, and `LivingEntity.createLivingAttributes` @69-72 adds it at that default — so
/// Pig, Strider and HappyGhast, whose createAttributes add no override, ride at 0.42f widened, not
/// at the horse's 0.7; `mob_kinds.tsv` (jar-sourced) carries the same bits.
#[derive(Clone, Copy, Debug)]
pub struct MountBases {
    /// `MOVEMENT_SPEED`.
    pub speed: f64,
    /// `JUMP_STRENGTH`.
    pub jump: f64,
    /// `SAFE_FALL_DISTANCE`.
    pub safe_fall: f64,
    /// `FALL_DAMAGE_MULTIPLIER`.
    pub fall_mult: f64,
    /// `getRiddenSpeed`: `speed * factor * boostFactor`; 1.0 where the attribute is used raw.
    pub factor: f64,
    /// The same factor under suffocation (Strider 0.35f); equal to `factor` everywhere else.
    pub suffocating: f64,
    /// `ItemBasedSteering` is present, so `boostFactor` multiplies: Pig and Strider only.
    pub boosts: bool,
    /// Camel's sprint bonus, added in `f32` when the rider sprints with the dash off cooldown.
    pub sprint_bonus: f32,
}

/// The five mounts, one row per `MountKind` **in declaration order** (`kind as usize` is the
/// index). `factor` and `suffocating` are `f32`-widened where the jar's own code is `float`
/// (Strider), and the `f64` it is where the jar's code is `double` (Pig's 0.225).
pub const BASES: [MountBases; 5] = [
    MountBases { speed: 0.224_999_994_039_535_52, jump: 0.7, safe_fall: 6.0, fall_mult: 0.5, factor: 1.0, suffocating: 1.0, boosts: false, sprint_bonus: 0.0 },
    MountBases { speed: 0.25, jump: 0.419_999_986_886_978_15, safe_fall: 3.0, fall_mult: 1.0, factor: 0.225, suffocating: 0.225, boosts: true, sprint_bonus: 0.0 },
    MountBases { speed: 0.174_999_997_019_767_76, jump: 0.419_999_986_886_978_15, safe_fall: 3.0, fall_mult: 1.0, factor: 0.55f32 as f64, suffocating: 0.35f32 as f64, boosts: true, sprint_bonus: 0.0 },
    MountBases { speed: 0.090_000_003_576_278_69, jump: 0.419_999_986_886_978_15, safe_fall: 6.0, fall_mult: 0.5, factor: 1.0, suffocating: 1.0, boosts: false, sprint_bonus: 0.1 },
    MountBases { speed: 0.05, jump: 0.419_999_986_886_978_15, safe_fall: 3.0, fall_mult: 1.0, factor: 1.0, suffocating: 1.0, boosts: false, sprint_bonus: 0.0 },
];

/// One mounted entity: its kind, the attribute instances it rides with, and the ridden state.
#[derive(Clone, Debug)]
pub struct MountState {
    pub kind: MountKind,
    pub speed_attribute: f64,
    pub jump_strength_attribute: f64,
    pub safe_fall_distance: f64,
    pub fall_damage_multiplier: f64,
    /// AbstractHorse.playerJumpPendingScale
    pub player_jump_pending_scale: f32,
    /// AbstractHorse.isStanding / allowStandSliding
    pub is_standing: bool,
    pub allow_stand_sliding: bool,
    /// ItemBasedSteering (Pig, Strider)
    pub boosting: bool,
    pub boost_time: i32,
    pub boost_time_total: i32,
    /// Camel.dashCooldown
    pub dash_cooldown: i32,
    /// AbstractHorse.gallopSoundCounter (sound cadence only)
    pub gallop_sound_counter: i32,
    /// Mount velocity; y-rotation of the mount.
    pub velocity: Vec3,
    pub yaw: f32,
    pub on_ground: bool,
    pub is_jumping: bool,
}

impl MountState {
    /// The row `kind` was built from.
    pub fn bases(&self) -> MountBases { BASES[self.kind as usize] }

    /// `LivingEntity.getJumpPower(float)` with no effects: `(JUMP_STRENGTH * scale) * 1.0f32 + 0.0f32` —
    /// the horse's riders jump reads it at the rider's scale, the camel's dash at `1.0f`.
    fn jump_power(&self, scale: f32) -> f32 { (self.jump_strength_attribute as f32 * scale) * 1.0f32 + 0.0f32 }

    /// The one constructor: the attribute bases come from the row, everything else is state.
    pub fn of(kind: MountKind) -> Self {
        let b = BASES[kind as usize];
        MountState {
            kind, speed_attribute: b.speed, jump_strength_attribute: b.jump,
            safe_fall_distance: b.safe_fall, fall_damage_multiplier: b.fall_mult,
            player_jump_pending_scale: 0.0, is_standing: false, allow_stand_sliding: false,
            boosting: false, boost_time: 0, boost_time_total: 0, dash_cooldown: 0,
            gallop_sound_counter: 0, velocity: Vec3::default(), yaw: 0.0, on_ground: true,
            is_jumping: false,
        }
    }

    pub fn horse() -> Self { MountState::of(MountKind::Horse) }
    pub fn pig() -> Self { MountState::of(MountKind::Pig) }
    pub fn strider() -> Self { MountState::of(MountKind::Strider) }
    pub fn camel() -> Self { MountState::of(MountKind::Camel) }
    pub fn happy_ghast() -> Self { MountState::of(MountKind::HappyGhast) }
}

/// `AbstractHorse.getRiddenInput(Player, Vec3)` — offset 0.
/// Standing horses with no pending jump refuse to move; `xxa * 0.5f`,
/// `zza <= 0.0f -> zza * 0.25f` (only a strictly positive forward escapes).
pub fn ridden_input_horse(m: &MountState, xxa: f32, zza: f32) -> Vec3 {
    if m.on_ground && m.player_jump_pending_scale == 0.0 && m.is_standing && !m.allow_stand_sliding {
        return Vec3::default();
    }
    let x = xxa * 0.5f32;
    let mut z = zza;
    if !(z > 0.0f32) {
        z *= 0.25f32;
    }
    Vec3::new(x as f64, 0.0, z as f64)
}

/// `HappyGhast.getRiddenInput(Player, Vec3)` — pitch-driven flight input scaled
/// by `3.9000000953674316d * FLYING_SPEED`.
pub fn ridden_input_happy_ghast(xxa: f32, zza: f32, pitch: f32, jumping: bool, flying_speed: f64) -> Vec3 {
    let (mut y, mut z) = (0.0f32, 0.0f32);
    if zza != 0.0f32 {
        let mut f6 = math::cos((pitch * 0.017_453_292f32) as f64);
        let mut f7 = -math::sin((pitch * 0.017_453_292f32) as f64);
        if !(zza >= 0.0f32) {
            f6 *= -0.5f32;
            f7 *= -0.5f32;
        }
        y = f7;
        z = f6;
    }
    if jumping {
        y += 0.5f32;
    }
    Vec3::new(xxa as f64, y as f64, z as f64).scale(3.900_000_095_367_431_6 * flying_speed)
}

/// `getRiddenSpeed(Player)` — the speed `travel` runs with. One shape for every mount:
/// `MOVEMENT_SPEED * factor * boostFactor + sprintBonus`, the row supplying all four columns.
/// Horse and HappyGhast use the attribute raw (AbstractHorse offset 0, HappyGhast offset 0),
/// Pig multiplies by `0.225d` and its boost, Strider by `0.35f`/`0.55f` and its boost, Camel
/// takes `+0.1f` while the rider sprints and `dashCooldown` is 0.
pub fn ridden_speed(m: &MountState, player_sprinting: bool, suffocating: bool) -> f32 {
    let b = m.bases();
    let factor = if suffocating { b.suffocating } else { b.factor };
    let boost = if b.boosts { boost_factor(m.boosting, m.boost_time, m.boost_time_total) as f64 } else { 1.0 };
    let bonus = if player_sprinting && m.dash_cooldown == 0 { b.sprint_bonus } else { 0.0 };
    (m.speed_attribute * factor * boost) as f32 + bonus
}

/// `AbstractHorse.executeRidersJump(float, Vec3)` — offset 0.
/// `getJumpPower(scale)` = `JUMP_STRENGTH * scale * blockJumpFactor + jumpBoost`
/// (LivingEntity.getJumpPower(float): `(attr d2f * scale) * 1.0f + 0.0f` without
/// effects); then, moving forward only (`vec3.z > 0.0`), the boost
/// `(-0.4f * sin) * scale`, `(0.4f * cos) * scale` along the mount yaw.
pub fn execute_riders_jump_horse(m: &mut MountState, scale: f32, input_z: f64) {
    m.velocity.y = m.jump_power(scale) as f64;
    if input_z > 0.0 {
        let (s, c) = math::sin_cos_degrees(m.yaw);
        m.velocity = m.velocity.plus(Vec3::new((-0.4f32 * s * scale) as f64, 0.0, (0.4f32 * c * scale) as f64));
    }
}

/// `Camel.executeRidersJump` — the dash: the horizontal look vector scaled by
/// `22.2222f * scale * speed * blockSpeedFactor`, plus `1.4285f * scale * jumpPower`
/// up, then `dashCooldown = 55`.
pub fn execute_riders_jump_camel(m: &mut MountState, scale: f32) {
    let jump_power = m.jump_power(1.0f32);
    // getLookAngle().multiply(1,0,1).normalize() with pitch 0 (dash is horizontal)
    let (s, c) = math::sin_cos_degrees(m.yaw);
    let look = Vec3::new((-s) as f64, 0.0, c as f64).normalize();
    let horizontal = look.scale((22.2222f32 * scale) as f64 * m.speed_attribute * 1.0f32 as f64);
    let delta = horizontal.plus(Vec3::new(0.0, (1.4285f32 * scale) as f64 * jump_power as f64, 0.0));
    m.velocity = m.velocity.plus(delta);
    m.dash_cooldown = 55;
}

/// `HappyGhast.tickRidden` — the mount's yaw chases the rider's by
/// `0.08 * wrapDegrees(target - yaw)`.
pub fn tick_ridden_happy_ghast(m: &mut MountState, player_yaw: f32, player_pitch: f32) {
    let delta = crate::math::wrap_degrees(player_yaw - m.yaw);
    m.yaw = m.yaw + delta * 0.08f32;
    let _ = player_pitch * 0.5f32;
}


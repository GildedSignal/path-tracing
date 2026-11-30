//! Fireballs: `AbstractHurtingProjectile`'s body, and the two bursts its subclasses leave.
//!
//! The body is a `body` row with no gravity and one self-acceleration: each tick the velocity gains
//! `normalize(v) * accelerationPower` (`AbstractHurtingProjectile.applyInertia @110-131`), is scaled
//! by the medium's inertia (`getInertia @0-5` `0.95f` in air, `getLiquidInertia @0-5` `0.8f` in
//! water), and moves; there is no `move` sweep, so its contact is a ray and an entity sweep
//! (`ProjectileUtil.getHitResultOnMoveVector @49-63`, `ClipContext.Block.COLLIDER`,
//! `Fluid.NONE`, the target boxes inflated by `computeMargin`). A hit sets the position onto the hit
//! point, and the subclass answers (`LargeFireball.onHit @0-72`, `SmallFireball.onHitEntity @0-89`,
//! `onHitBlock @0-101`, `onHit @0-19`).
//!
//! Ported from `META-INF/versions/26.2/server-26.2.jar` with the rig's `javap`; every constant names
//! the bytecode range that printed it.

use crate::basis::body::{AffineBody, Order};
use crate::blast::{Blast, Source};
use crate::pearl::{compute_margin, trace_motion, PearlEntityTarget, PearlHit};
use crate::Vec3;

/// `AbstractHurtingProjectile.INITAL_ACCELERATION_POWER` (`0.1d`, the jar's own spelling).
pub const INITIAL_ACCELERATION_POWER: f64 = 0.1;
/// `AbstractHurtingProjectile.DEFLECTION_SCALE` (`0.5d`).
pub const DEFLECTION_SCALE: f64 = 0.5;
/// `AbstractHurtingProjectile.getInertia` (`0.95f`).
pub const INERTIA: f32 = 0.95;
/// `AbstractHurtingProjectile.getLiquidInertia` (`0.8f`).
pub const LIQUID_INERTIA: f32 = 0.8;
/// `EntityTypes.FIREBALL`'s `sized(1.0f, 1.0f)`.
pub const LARGE_WIDTH: f32 = 1.0;
/// `EntityTypes.SMALL_FIREBALL`'s `sized(0.3125f, 0.3125f)`.
pub const SMALL_WIDTH: f32 = 0.3125;
/// `LargeFireball.DEFAULT_EXPLOSION_POWER` (`byte 1`).
pub const LARGE_EXPLOSION_POWER: i32 = 1;
/// `LargeFireball.onHitEntity @53-55` (`6.0f`).
pub const LARGE_DAMAGE: f32 = 6.0;
/// `SmallFireball.onHitEntity @44-46` (`5.0f` ignite) and `@65-67` (`5.0f` damage).
pub const SMALL_FIRE_SECONDS: f32 = 5.0;
pub const SMALL_DAMAGE: f32 = 5.0;
/// `AbstractHurtingProjectile.tick @120-122`: `shouldBurn` bodies ignite themselves for `1.0f` s.
pub const SELF_FIRE_SECONDS: f32 = 1.0;

/// The fireball's row: no gravity at all, the inertia of the medium on the whole velocity, and the
/// same `1.0` friction the air drag is read with (the jar never asks the block under a fireball).
pub const HURTING: AffineBody =
    AffineBody { gravity: 0.0, water_gravity: None, air_drag: INERTIA, drag_y: INERTIA, water_drag: LIQUID_INERTIA };

/// The entity that leaves the burst: `LargeFireball` explodes and `SmallFireball` sets a fire;
/// `Source::Mob` is the company both keep (`Level.ExplosionInteraction.MOB`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Large,
    Small,
}

impl Kind {
    /// `EntityTypes.FIREBALL` / `SMALL_FIREBALL`, `(width, height)`.
    pub const fn size(self) -> (f32, f32) {
        match self {
            Self::Large => (LARGE_WIDTH, LARGE_WIDTH),
            Self::Small => (SMALL_WIDTH, SMALL_WIDTH),
        }
    }

    /// `getClipType @0-3`: both read `ClipContext.Block.COLLIDER`.
    pub const fn collider_only(self) -> bool {
        true
    }
}

/// One fireball, as the jar keeps it: the position, the velocity, and the acceleration power a
/// deflection rewrites.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FireballBody {
    pub pos: Vec3,
    pub vel: Vec3,
    pub acceleration_power: f64,
    pub tick_count: i32,
    pub in_water: bool,
}

impl FireballBody {
    /// `Fireball(level, owner, movement, level)`: `shoot`'s velocity and the row's initial power.
    pub fn new(pos: Vec3, vel: Vec3) -> Self {
        Self { pos, vel, acceleration_power: INITIAL_ACCELERATION_POWER, tick_count: 0, in_water: false }
    }

    #[inline]
    pub fn aabb(&self, kind: Kind) -> crate::Aabb {
        let (w, h) = kind.size();
        crate::Aabb::from_bottom(self.pos, w, h)
    }
}

/// `AbstractHurtingProjectile.onDeflection @0-31`: a deflected body starts its power again; an
/// undeflected one keeps half of it.
#[inline]
pub fn on_deflection(acceleration_power: f64, deflected: bool) -> f64 {
    if deflected { INITIAL_ACCELERATION_POWER } else { acceleration_power * DEFLECTION_SCALE }
}

/// What one tick of a fireball leaves. `Miss` is the jar's `HitResult.Type.MISS`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Miss,
    Block { location: Vec3 },
    Entity { id: u64, location: Vec3 },
}

/// `AbstractHurtingProjectile.tick @0-152` to the hit: the acceleration along the body's own
/// velocity, the medium's inertia, the move with the ray and the entity sweep, and the position set
/// onto the hit point. The subclass's answer is [`burst`] and [`small`].
pub fn tick(world: &impl crate::World, body: &mut FireballBody, kind: Kind, targets: &[PearlEntityTarget]) -> Hit {
    body.tick_count += 1;
    // `applyInertia @110-131`: `(v + normalize(v) * accelerationPower) * inertia`.
    let scaled = body.vel.plus(body.vel.normalize().scale(body.acceleration_power));
    body.vel = scaled;
    let moved = HURTING.advance(Order::GravityDragMove, &mut body.vel, crate::basis::body::Medium::Steady(body.in_water), 1.0, |delta| delta);
    let from = body.pos;
    let (hit, endpoint) = trace_motion(world, from, moved, body.tick_count, kind.size(), targets);
    body.pos = endpoint;
    match hit {
        PearlHit::Miss => Hit::Miss,
        PearlHit::Block { location } => Hit::Block { location },
        PearlHit::Entity { id, location } => Hit::Entity { id, location },
    }
}

/// `LargeFireball.onHit @0-72`: a burst at the body's own position with the power its block carried,
/// whether it leaves fire read from `MOB_GRIEFING`, and `Source::Mob`.
#[inline]
pub fn burst(power: i32, mob_griefing: bool) -> Blast {
    Blast { power: power as f32, fire: mob_griefing, source: Source::Mob }
}

/// `LargeFireball`: the power a fireball leaves with when it was made without one.
#[inline]
pub const fn default_power() -> i32 {
    LARGE_EXPLOSION_POWER
}

/// `LargeFireball.onHitEntity @49-56`: `6.0f`, through the fireball damage source.
#[inline]
pub const fn damage(kind: Kind) -> f32 {
    match kind {
        Kind::Large => LARGE_DAMAGE,
        Kind::Small => SMALL_DAMAGE,
    }
}

/// `Entity.igniteForSeconds @0-12` -> `igniteForTicks @0-17`: `max(remaining, floor(seconds*20.0f))`.
/// The count never shortens a fire that is already longer, which is why it is a max and not an
/// assignment.
#[inline]
pub fn ignite(existing_ticks: i32, seconds: f32) -> i32 {
    let ticks = crate::math::floor_f32(seconds * 20.0f32);
    if existing_ticks < ticks { ticks } else { existing_ticks }
}

/// `SmallFireball.onHitEntity @43-49` and `@70-79`: the target is ignited for `5.0f` seconds before
/// the hurt, and the fire it had is put back when the hurt fails, so a body that refuses the damage
/// keeps its own fire ticks.
#[inline]
pub fn small_ignite_then_hurt(existing_ticks: i32, hurt_landed: bool) -> i32 {
    if hurt_landed { ignite(existing_ticks, SMALL_FIRE_SECONDS) } else { existing_ticks }
}

/// `SmallFireball.onHitBlock @26-101`: fire is placed at the cell the ray ran into, moved one step
/// along the hit face, and only when that cell is empty; a mob's fireball respects `MOB_GRIEFING`.
#[inline]
pub fn small_places_fire(owner_is_mob: bool, mob_griefing: bool, cell_is_empty: bool) -> bool {
    cell_is_empty && (!owner_is_mob || mob_griefing)
}

/// `ProjectileUtil.computeMargin`, one body's answer: the target box grows with the body's age, up
/// to `0.3` (`@0-19`). Named here because a fireball's contact is this sweep and not a `move`.
#[inline]
pub fn margin(tick_count: i32) -> f32 {
    compute_margin(tick_count)
}

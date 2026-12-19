//! Ender pearl launch, flight, raytrace, and landing laws.
//!
//! `ThrowableItemProjectile.<init>` spawns at `(owner.x, eyeY - 0.1f, owner.z)`,
//! `EnderpearlItem.use` launches via `Projectile.shootFromRotation(0, 1.5f, 1.0f)`
//! without ticking on the spawn tick, `ItemStack.consume(1)` skips creative, and
//! `UseCooldown` applies `(int)(1.0f * 20.0f) = 20` ticks.
//! `ThrowableProjectile.tick` applies gravity (`-0.03`) before drag
//! (`0.8f32 as f64` in water, `0.99f32 as f64` in air), raytraces with
//! `ClipContext.Block.COLLIDER` and `ClipContext.Fluid.NONE` plus entity sweep,
//! sets `pos` onto the hit point, and `ThrownEnderpearl.onHit` teleports the
//! owner to `oldPosition()` (start-of-impact-tick position) with no clamp or
//! chunk check, then calls `resetFallDistance()` before `hurtServer(5.0f)`.
//! A server player lands at rest in both releases: `PositionMoveRotation.of` reads
//! `getKnownMovement()`, which `ServerPlayer` overrides to `lastKnownClientMovement` — zero until a
//! client move packet arrives — and the transition's own delta is `Vec3.ZERO` (26.2 with
//! `Relative.DELTA` relative, so known + zero; 26.3 with `Relative.ROTATION` alone). Any other owner
//! keeps its `getDeltaMovement()` on 26.2 (no relatives) and is zeroed at DataVersion 5023;
//! [`crate::basis::sweep::Delta::momentum_reset`] gates only that other-owner arm.

use crate::basis::body::{facing, launch, lerp_rotation, trace, Hit, Medium, Order, Target, THROWABLE};
use crate::math::wrap_degrees;
use crate::{interact, Vec3, World};

pub const PEARL_SHOOT_POWER: f32 = 1.5;
pub const PEARL_INACCURACY: f32 = 1.0;
pub const PEARL_PITCH_OFFSET: f32 = 0.0;
pub const PEARL_SPAWN_EYE_DROP: f64 = 0.1f32 as f64;
pub const PEARL_COOLDOWN_SECONDS: f32 = 1.0;
pub const PEARL_COOLDOWN_TICKS: i32 = (PEARL_COOLDOWN_SECONDS * 20.0f32) as i32;

pub const PEARL_DAMAGE: f32 = 5.0;
pub const PEARL_WIDTH: f32 = 0.25;
pub const PEARL_HEIGHT: f32 = 0.25;

/// `ThrowableItemProjectile.<init> @30-36`:
/// `(owner.x, owner.getEyeY() - 0.10000000149011612d, owner.z)`.
pub fn spawn_origin(owner_pos: Vec3, eye_height: f32) -> Vec3 {
    Vec3::new(
        owner_pos.x,
        interact::get_eye_position(owner_pos, eye_height).y - PEARL_SPAWN_EYE_DROP,
        owner_pos.z,
    )
}

/// `ItemCooldowns.isOnCooldown @16-28` / `ItemCooldowns.tick @71-110`: active while `endTime > tickCount`.
pub fn is_on_cooldown(end_time: Option<i32>, tick_count: i32) -> bool {
    end_time.is_some_and(|end| end > tick_count)
}

/// `ItemCooldowns.addCooldown @145-165`: replaces any active entry with `tickCount + durationTicks`.
pub fn add_cooldown_end_tick(tick_count: i32, duration_ticks: i32) -> i32 {
    tick_count + duration_ticks
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PearlUseInput {
    pub is_spectator: bool,
    pub cooldown_end_tick: Option<i32>,
    pub tick_count: i32,
    pub stack_count: i32,
    pub has_infinite_materials: bool,
    pub owner_pos: Vec3,
    pub owner_eye_height: f32,
    pub x_rot: f32,
    pub y_rot: f32,
    pub known_movement: Vec3,
    pub on_ground: bool,
    pub draws: [f64; 6],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PearlUseResult {
    Pass,
    Thrown {
        state: PearlState,
        y_rot: f32,
        x_rot: f32,
        remaining_stack: i32,
        cooldown_end_tick: i32,
    },
}

/// `ServerGamePacketListenerImpl.handleUseItem` (wrap degrees) ->
/// `ServerPlayerGameMode.useItem` (spectator / cooldown gate) ->
/// `EnderpearlItem.use` -> `Projectile.spawnProjectileFromRotation` ->
/// `ItemStack.consume(1, player)` -> `UseCooldown.apply`.
pub fn use_ender_pearl(input: &PearlUseInput) -> PearlUseResult {
    if input.is_spectator
        || input.stack_count <= 0
        || is_on_cooldown(input.cooldown_end_tick, input.tick_count)
    {
        return PearlUseResult::Pass;
    }
    let pos = spawn_origin(input.owner_pos, input.owner_eye_height);
    let shot = launch(wrap_degrees(input.x_rot), wrap_degrees(input.y_rot), PEARL_PITCH_OFFSET,
        PEARL_SHOOT_POWER, PEARL_INACCURACY, input.draws, input.known_movement, input.on_ground);
    let (vel, y_rot, x_rot) = (shot.velocity, shot.y_rot, shot.x_rot);
    let remaining_stack = if input.has_infinite_materials {
        input.stack_count
    } else {
        input.stack_count - 1
    };
    PearlUseResult::Thrown {
        state: PearlState::new(pos, vel),
        y_rot,
        x_rot,
        remaining_stack,
        cooldown_end_tick: add_cooldown_end_tick(input.tick_count, PEARL_COOLDOWN_TICKS),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PearlState {
    pub pos: Vec3,
    pub old_pos: Vec3,
    pub vel: Vec3,
    pub tick_count: i32,
    pub fall_distance: f64,
    pub in_water: bool,
    /// `Entity.getYRot`, `yRotO`'s partner: `Projectile.updateRotation` lerps it a fifth of the way
    /// to the motion's facing each tick, from the shot's `y_rot` (a summon's `snapTo` writes the same
    /// pair), and `Entity.onGround` is set by the move. The pitch the same row writes has no field:
    /// the trace's `E` row carries the yaw alone.
    pub yaw: f32,
    pub yaw_old: f32,
    pub on_ground: bool,
}

impl PearlState {
    /// A pearl at its spawn point with the shot's velocity: `old_pos` is the spawn, and the
    /// remaining fields are their zero.
    pub fn new(pos: Vec3, vel: Vec3) -> Self {
        Self { pos, old_pos: pos, vel, ..Self::default() }
    }

    /// `Entity.snapTo(x, y, z, yRot, xRot)` for the yaw pair: a body placed with a rotation holds it
    /// in both the current and the previous tick's, which is what the lerp reads.
    pub fn snapped_to(mut self, yaw: f32) -> Self {
        self.yaw = yaw;
        self.yaw_old = yaw;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PearlLanding {
    pub teleport_pos: Vec3,
    pub reset_fall_distance: bool,
    pub reset_momentum: bool,
    pub reset_impulse_context: bool,
    pub damage: f32,
}

impl PearlLanding {
    /// The other-owner arm's landing velocity — kept on 26.2, zeroed on 26.3. A server player never
    /// reads this: that arm lands at rest in both releases (see [`pearl_tick_at`]).
    pub fn owner_velocity(self, before: Vec3) -> Vec3 {
        if self.reset_momentum { Vec3::default() } else { before }
    }
}

/// One server frame (`ServerLevel.tickNonPassenger` + `ThrowableProjectile.tick` +
/// `ThrownEnderpearl.onHit`):
/// records `old_pos`, increments `tick_count`, applies gravity (`-0.03`) before drag
/// (`0.8f32` in water / `0.99f32` in air), raytraces, sets `pos` onto hit or endpoint,
/// and on impact with a valid owner returns `PearlLanding` targeting `old_pos`
/// (`reset_fall_distance` strictly before `5.0f` damage; `pearl.fall_distance` remains `0.0`).
pub fn pearl_tick(
    world: &impl World,
    pearl: &mut PearlState,
    entities: &[Target],
    owner_teleportable: bool,
) -> Option<PearlLanding> {
    pearl_tick_at(crate::basis::cell::DATA_VERSION, world, pearl, entities, owner_teleportable)
}

/// One `ThrowableProjectile.tick` (`@0-93`) of any thrown item body — the pearl, the snowball and the
/// egg share it: `old_pos` and the age, the row's `G D M` with the ray inside the move, `setPos` onto
/// the hit point or the moved one, then `updateRotation`, which reads the gravity and drag this tick
/// left (the pitch has no field). Answers the hit; what a hit does is the kind's own `onHit`.
pub fn throwable_flight(world: &impl World, body: &mut PearlState, entities: &[Target]) -> Hit {
    body.old_pos = body.pos;
    body.yaw_old = body.yaw;
    body.tick_count += 1;
    let (hit, endpoint) = THROWABLE.advance(Order::GravityDragMove, &mut body.vel, Medium::Steady(body.in_water), 1.0, |delta| {
        trace(world, body.pos, delta, body.tick_count, (PEARL_WIDTH, PEARL_HEIGHT), entities)
    });
    body.pos = endpoint;
    let (yaw, _pitch) = facing(body.vel);
    body.yaw = lerp_rotation(body.yaw_old, yaw);
    hit
}

/// [`pearl_tick`] at an explicit `DataVersion`: `ThrownEnderpearl.onHit` builds the landing
/// `TeleportTransition` per owner kind. A server player's transition carries `Vec3.ZERO` as its delta
/// — 26.2 with `Relative.union(ROTATION, DELTA)`, so `calculateAbsolute` adds it to the known movement,
/// which `ServerPlayer.getKnownMovement` answers as `lastKnownClientMovement` (zero until a client move
/// packet arrives); 26.3 with `Relative.ROTATION` alone — so the player lands at rest in both releases.
/// Any other owner's transition carries its own `getDeltaMovement()` with no relatives on 26.2 (kept)
/// and `Vec3.ZERO` on 26.3 (zeroed); that arm alone is [`PearlLanding::reset_momentum`].
pub fn pearl_tick_at(
    data_version: i32,
    world: &impl World,
    pearl: &mut PearlState,
    entities: &[Target],
    owner_teleportable: bool,
) -> Option<PearlLanding> {
    let hit = throwable_flight(world, pearl, entities);
    (hit != Hit::Miss && owner_teleportable).then(|| PearlLanding {
        teleport_pos: pearl.old_pos,
        reset_fall_distance: true,
        reset_momentum: crate::basis::sweep::Delta::at(data_version).momentum_reset,
        reset_impulse_context: true,
        damage: PEARL_DAMAGE,
    })
}

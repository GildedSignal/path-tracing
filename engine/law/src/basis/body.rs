//! `body`: the recurrence every body runs. Per tick, velocity += input + gravity, move
//! with `sweep`, velocity × drag (the horizontal drag times the friction of the block
//! under it). A body is a row of parameters (gravity, drags, the water it changes them
//! in), never its own code, and the order it composes the three steps in is the call
//! site's; where a class breaks that pattern (an arrow's drag around the move, a body
//! whose move has side effects, an item's rest cadence) a thin scar at the call site uses
//! these operations. `tick` is the `k = 1` face of free flight, `after_move` the face of a
//! body whose move has already run, `settling` the face whose move stops the velocity before the
//! drag reads it, and `floating` the face of a body a surface under it carries.

use crate::Vec3;

/// The order a free body composes gravity (G), drag (D) and move (M) in one tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// `FallingBlockEntity.tick`, `ItemEntity.tick`, `AbstractArrow.tick`: G, M, D.
    GravityMoveDrag,
    /// `ThrowableProjectile.tick`: G, D, M (the move uses the post-drag velocity).
    GravityDragMove,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineBody {
    /// `getDefaultGravity`.
    pub gravity: f64,
    /// `getDefaultGravity` where the body returns another number in water (`AbstractMinecart`);
    /// `None` is the same gravity in both media.
    pub water_gravity: Option<f64>,
    /// `getAirDrag` (horizontal, for a living body), widened to `f64` where it multiplies.
    pub air_drag: f32,
    /// The vertical air drag: `air_drag`, except 0.98f for a living body.
    pub drag_y: f32,
    /// `getWaterInertia` / `applyInertia`'s water branch.
    pub water_drag: f32,
}

/// `ItemEntity` and `FallingBlockEntity`: `getDefaultGravity` 0.04, `Entity.getAirDrag` 0.98f
/// (`tick @893`), the item's water `setUnderwaterMovement` 0.99f. The item's fluids replace
/// gravity and its rest cadence skips the move (scars in `items::tick`); a falling block reads
/// neither, it falls through the same row.
pub const ITEM: AffineBody = AffineBody { gravity: 0.04, water_gravity: None, air_drag: 0.98, drag_y: 0.98, water_drag: 0.99 };
/// `ThrowableProjectile` (snowball, egg, ender pearl): gravity 0.03, `getAirDrag` 0.99f,
/// `applyInertia @97-100` water 0.8f.
pub const THROWABLE: AffineBody = AffineBody { gravity: 0.03, water_gravity: None, air_drag: 0.99, drag_y: 0.99, water_drag: 0.8 };
/// `AbstractArrow`: `getDefaultGravity` 0.05, `getAirDrag` 0.99f, `getWaterInertia` 0.6f
/// (its tick splits the drag around the move: the scar lives in `projectiles::arrow_free_tick`).
pub const ARROW: AffineBody = AffineBody { gravity: 0.05, water_gravity: None, air_drag: 0.99, drag_y: 0.99, water_drag: 0.6 };
/// `AbstractMinecart`: `getDefaultGravity` 0.04, 0.005 in water; `comeOffTrack` air drag and
/// `applyNaturalSlowdown` water factor 0.95f (its rails and slowdown are scars in `minecart`).
pub const MINECART: AffineBody = AffineBody { gravity: 0.04, water_gravity: Some(0.005), air_drag: 0.95, drag_y: 0.95, water_drag: 0.95 };
/// `LivingEntity.travelInAir`: `Attributes.GRAVITY` 0.08, horizontal drag 0.91f times the ground
/// friction, vertical 0.98f, both after the move (`AIR_DRAG_MODIFIER` scales the two drags; the
/// ground friction and the vertical term are the call site's, so `after_move` is its face).
pub const LIVING: AffineBody = AffineBody { gravity: 0.08, water_gravity: None, air_drag: 0.91, drag_y: 0.98, water_drag: 0.8 };
/// `PrimedTnt`: `getDefaultGravity` `0.04` (`@203-206`), `Entity.getAirDrag` `0.98f` on the whole
/// velocity after the move (`@23-36`), with no water branch and no friction: the same `0.98` in air,
/// in water and on ice, so the water column states it again. Its ground damp is `tnt::GROUND_DAMP`.
pub const PRIMED: AffineBody = AffineBody { gravity: 0.04, water_gravity: None, air_drag: 0.98, drag_y: 0.98, water_drag: 0.98 };
/// `FishingHook`: gravity `0.03` taken only while free ([`AffineBody::free_sink`]), and one drag of
/// `0.92` on every axis in every medium, not the `0.98f` of a free item.
pub const HOOK: AffineBody = AffineBody { gravity: 0.03, water_gravity: None, air_drag: 0.92, drag_y: 0.92, water_drag: 0.92 };

pub(crate) enum Medium {
    Steady(bool),
    /// Move with the entry velocity and apply drag based on both fluid samples.
    Crossing { water_before: bool, water_after: bool },
}

impl AffineBody {
    /// `Entity.getDefaultGravity` (`applyGravity`): the velocity loses the gravity of the medium.
    #[inline(always)]
    pub fn gravity(&self, v: &mut Vec3, in_water: bool) {
        let g = if in_water { self.water_gravity.unwrap_or(self.gravity) } else { self.gravity };
        *v = v.plus(Vec3::new(0.0, -g, 0.0));
    }

    /// `applyInertia`'s water branch: the whole velocity × the water inertia.
    #[inline(always)]
    pub fn inertia(&self, v: &mut Vec3) {
        *v = v.scale(self.water_drag as f64);
    }

    /// The air drag with the ground under the body: horizontal × (`friction` × the air
    /// drag), the vertical `vy` × the vertical drag; `friction` is 1 off the ground.
    #[inline(always)]
    pub fn friction_drag(&self, v: Vec3, vy: f64, friction: f32) -> Vec3 {
        // `mutant-body-friction`: the friction of the block under the body is dropped.
        let h = if cfg!(feature = "mutant-body-friction") { self.air_drag as f64 } else { (friction * self.air_drag) as f64 };
        Vec3::new(v.x * h, vy * self.drag_y as f64, v.z * h)
    }

    /// The drag of a body whose one scalar scales the whole velocity and takes the friction of the
    /// block below (`ExperienceOrb.tick @282-328`): the product is computed in `f32` and only then
    /// widened, and it multiplies all three axes, which is why [`Self::friction_drag`] cannot say
    /// it — there the vertical column keeps its own drag.
    #[inline(always)]
    pub fn whole_drag(&self, on_ground: bool, friction: f32) -> f64 {
        let mut f = self.air_drag;
        if on_ground {
            f *= friction;
        }
        f as f64
    }

    /// The row's drag of the medium: water the inertia, air the drag of the block under it.
    #[inline(always)]
    fn drag(&self, v: &mut Vec3, in_water: bool, friction: f32) {
        if in_water { self.inertia(v) } else { *v = self.friction_drag(*v, v.y, friction); }
    }

    /// Advance a free body, handing the contact rule the velocity at the move boundary: gravity
    /// first, the drag after the move (`G M D`) or before it (`G D M`) by the caller's order;
    /// `friction` is the block under the body, 1 off the ground.
    #[inline]
    pub(crate) fn advance<R>(&self, order: Order, v: &mut Vec3, medium: Medium, friction: f32, move_body: impl FnOnce(Vec3) -> R) -> R {
        self.settling(order, v, medium, friction, |v| move_body(*v))
    }

    /// [`Self::advance`] with the settle *inside* the move: the closure is handed the velocity the
    /// sweep is about to run, not a copy of it, so the stop it writes on the hit axes is the one the
    /// drag then reads — `Entity.move`'s `restituteMovementAfterCollisions` runs before
    /// `applyInertia`, and a body that spells `moves` then `drag` by hand is spelling this. Leaving
    /// `v` alone moves exactly as [`Self::advance`] does; `Medium::Crossing` keeps `advance`'s
    /// by-value hand-over, because the jar reads a crossing body's move and never writes it back.
    #[inline]
    pub(crate) fn settling<R>(&self, order: Order, v: &mut Vec3, medium: Medium, friction: f32, move_body: impl FnOnce(&mut Vec3) -> R) -> R {
        match medium {
            Medium::Steady(water) => {
                self.gravity(v, water);
                if order == Order::GravityDragMove { self.drag(v, water, friction); }
                let moved = move_body(v);
                if order == Order::GravityMoveDrag { self.drag(v, water, friction); }
                moved
            }
            Medium::Crossing { water_before, water_after } => {
                let mut entry = *v;
                if water_before { self.inertia(v); }
                let moved = move_body(&mut entry);
                if !water_after { self.drag(v, false, friction); }
                self.gravity(v, false);
                moved
            }
        }
    }

    /// `FishingHook.tick @615-628`: the sink a body takes only while it is free — out of the water,
    /// off the ground and holding nothing. Any of the three and the water or the holder carries it,
    /// so no gravity runs at all; which facts those are is the call site's, the gate is the row's.
    #[inline(always)]
    pub fn free_sink(&self, v: &mut Vec3, wet: bool, on_ground: bool, holds: bool) {
        if !(wet || on_ground || holds) { self.gravity(v, false); }
    }

    /// `M V D` for a body whose move has side effects and has already run: the caller's vertical
    /// term stands where gravity does (a climbable bump, levitation, slow-falling gravity), then
    /// the drag of the block under the body.
    #[inline]
    pub(crate) fn after_move(&self, mut v: Vec3, friction: f32, vertical: impl FnOnce(&mut Vec3)) -> Vec3 {
        vertical(&mut v);
        self.friction_drag(v, v.y, friction)
    }

    /// One free tick (`k = 1`).
    #[inline(always)]
    pub fn tick(&self, order: Order, p: &mut Vec3, v: &mut Vec3, in_water: bool) {
        *p = self.advance(order, v, Medium::Steady(in_water), 1.0, |delta| p.plus(delta));
    }
}

/// A body with the sweep off (`noPhysics`: the eye of ender, a steered flight): `setPos(position +
/// delta)`, nothing stops it, and the velocity is what `steer` answers from the old velocity and the
/// place the body arrived at (`EyeOfEnder.tick@167-200` → `updateDeltaMovement`).
#[inline]
pub fn drift(p: &mut Vec3, v: &mut Vec3, steer: impl FnOnce(Vec3, Vec3) -> Vec3) {
    let next = p.plus(*v);
    *v = steer(*v, next);
    *p = next;
}

/// `LivingEntity.aiStep` before the jump: a body that is not the player drops each horizontal axis
/// under `0.003` and the vertical under `0.003`. The player's arm holds x and z together (its
/// horizontal distance under `0.003`) and is `core`'s line, not this one.
#[inline]
pub fn drop_small_motion(v: &mut Vec3) {
    if v.x.abs() < crate::basis::meta::VERTICAL_VELOCITY_SNAP { v.x = 0.0; }
    if v.y.abs() < crate::basis::meta::VERTICAL_VELOCITY_SNAP { v.y = 0.0; }
    if v.z.abs() < crate::basis::meta::VERTICAL_VELOCITY_SNAP { v.z = 0.0; }
}

/// `Level.containsAnyLiquid` (`Entity.isFree`'s second half): any cell the box overlaps holds a fluid.
pub fn any_liquid(world: &impl crate::World, b: crate::Aabb) -> bool {
    let (lo, hi) = (crate::world::block_pos(b.min), crate::world::block_pos(b.max));
    (lo[0]..=hi[0]).any(|x| (lo[1]..=hi[1]).any(|y| (lo[2]..=hi[2]).any(|z| world.fluid_block([x, y, z]).fluid.kind != crate::FluidKind::Empty)))
}

/// `Entity.isFree(x, y, z)` (`@1287-1310`): the box `makeBoundingBox` would give that origin meets no
/// collision and no liquid.
#[inline]
pub fn is_free(world: &impl crate::World, bounds: crate::Aabb, offset: Vec3) -> bool {
    let moved = bounds.moved(offset);
    world.no_collision(moved, crate::CollisionContext::empty(moved.min.y)) && !any_liquid(world, moved)
}

/// `LivingEntity.travel`'s medium question, `shouldTravelInFluid` narrowed to the arms the law has:
/// `isInWater` first (`travelInWater`), then `isInLava` (`travelInLava`'s `isInShallowFluid` line is
/// `getFluidJumpThreshold`: `getEyeHeight() < 0.4 ? 0.0 : 0.4`), else air. Each height is the
/// tallest fluid column the box stands in, `0.0` for a box that touches none of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fluid { Air, Water, Lava { shallow: bool } }

#[inline]
pub fn fluid(water: f64, lava: f64, eye: f32) -> Fluid {
    if water > 0.0 { Fluid::Water }
    else if lava > 0.0 { Fluid::Lava { shallow: lava <= if eye < 0.4 { 0.0 } else { 0.4 } } }
    else { Fluid::Air }
}

/// What `LivingEntity.travel` asks of the body it moves. A mob answers the defaults; the player's
/// abilities, effects and attributes are its overrides, so the two differ by their answers only.
pub trait Traveller {
    /// What the body's `Entity.move` hands back, and the rule it may refuse by.
    type Moved;
    type Refusal;
    fn velocity(&mut self) -> &mut Vec3;
    fn y(&self) -> f64;
    /// The yaw `moveRelative` turns the input by.
    fn yaw(&self) -> f32 { 0.0 }
    fn on_ground(&self) -> bool;
    fn horizontal_collision(&self) -> bool;
    /// `getSpeed`: the ground stroke before friction.
    fn speed(&self) -> f32 { 0.0 }
    /// `getFlyingSpeed`: the stroke off the ground.
    fn flying_speed(&self) -> f32 { 0.02 }
    fn sprinting(&self) -> bool { false }
    /// `Attributes.WATER_MOVEMENT_EFFICIENCY`.
    fn water_efficiency(&self) -> f32 { 0.0 }
    fn dolphins_grace(&self) -> bool { false }
    /// `getEffectiveGravity` while the vertical speed is `vy`.
    fn gravity(&self, _vy: f64) -> f64 { LIVING.gravity }
    fn levitation(&self) -> Option<u8> { None }
    /// `Attributes.FRICTION_MODIFIER` and `AIR_DRAG_MODIFIER`.
    fn friction_modifier(&self) -> f32 { 1.0 }
    fn air_drag_modifier(&self) -> f32 { 1.0 }
    /// `Block.getFriction` of `getBlockPosBelowThatAffectsMyMovement`, asked on the ground.
    fn ground_friction(&mut self) -> f32;
    /// `onClimbable` where the body is now.
    fn climbable(&mut self) -> bool { false }
    /// `handleOnClimbable`'s side: the fall reset.
    fn on_climb(&mut self) {}
    /// Whether a falling climber holds against sliding down (`isSuppressingSlidingDownLadder` off scaffolding).
    fn holds(&mut self) -> bool { false }
    /// `jumping`, and `wasInPowderSnow && PowderSnowBlock.canEntityWalkOnPowderSnow`.
    fn jumping(&self) -> bool { false }
    fn walks_on_powder_snow(&self) -> bool { false }
    /// `Entity.move(SELF, wanted)`, with the hold it spent (`1` where none) for the observer.
    fn moves(&mut self, wanted: Vec3) -> Result<(Self::Moved, f32), Self::Refusal>;
    /// `Entity.isFree` of the body's box moved by `offset` (`jumpOutOfFluid`).
    fn free(&mut self, offset: Vec3) -> bool;
    /// What the stroke added and the drag the tick leaves, for a world that records it.
    fn observe(&self, _stroke: f64, _drag: f32, _stuck: f32) {}
}

/// `getFluidFallingAdjustedMovement`'s vertical: `y - gravity / 16`, or `-0.003` flat when the fall
/// already sits at that fixed point (`|y - 0.005| >= 0.003` and `|y - gravity / 16| < 0.003`); a
/// sprinting body and a weightless one keep `y`.
#[inline]
fn fluid_falling(y: f64, gravity: f64, falling: bool, sprinting: bool) -> f64 {
    use crate::basis::meta::{FLUID_FALLING_FIXED_POINT_THRESHOLD as T, FLUID_FALLING_REF_VY as R};
    if gravity == 0.0 || sprinting { return y; }
    let y1 = y - gravity / 16.0;
    if falling && (y - R).abs() >= T && y1.abs() < T { -T } else { y1 }
}

/// `LivingEntity.travel`: `travelInAir` (`handleRelativeFrictionAndCalculateMovement`, then the air's
/// drag with the ground's friction and gravity or levitation), `travelInWater` (the water's slow-down,
/// sprint, depth strider's lerp and dolphin's grace) or `travelInLava` (shallow or deep), the fluid
/// arms ending in `jumpOutOfFluid`. `input` is the move vector `moveRelative` strokes by.
pub fn travel<T: Traveller>(b: &mut T, medium: Fluid, input: Vec3) -> Result<T::Moved, T::Refusal> {
    let yaw = b.yaw();
    if medium == Fluid::Air {
        let f = if b.on_ground() { crate::math::modified_friction(b.ground_friction(), b.friction_modifier()) } else { 1.0 };
        let speed = if !b.on_ground() { b.flying_speed() } else if f as f64 > 0.6 { b.speed() * (0.21600002f32 / (f * f * f)) } else { b.speed() };
        *b.velocity() = b.velocity().plus(input_vector(input, speed, yaw));
        if b.climbable() {
            b.on_climb();
            let c = crate::basis::meta::CLIMBABLE_CLAMP_SPEED;
            let v = b.velocity();
            (v.x, v.z, v.y) = (v.x.clamp(-c, c), v.z.clamp(-c, c), v.y.max(-c));
            if v.y < 0.0 && b.holds() { b.velocity().y = 0.0; }
        }
        let wanted = *b.velocity();
        let (moved, stuck) = b.moves(wanted)?;
        let m = b.air_drag_modifier();
        let row = AffineBody { air_drag: crate::math::modified_friction(LIVING.air_drag, m), drag_y: crate::math::modified_friction(LIVING.drag_y, m), ..LIVING };
        b.observe(input.z * speed as f64, f * row.air_drag, stuck);
        let pre_bump_vy = b.velocity().y;
        let bump = (b.horizontal_collision() || b.jumping()) && (b.climbable() || b.walks_on_powder_snow());
        let (levitation, g) = (b.levitation(), b.gravity(pre_bump_vy));
        let v = *b.velocity();
        *b.velocity() = row.after_move(v, f, |v| {
            if bump { v.y = 0.2; }
            v.y = match levitation { Some(amp) => v.y + (0.05 * ((amp as i32 + 1) as f64) - v.y) * 0.2, None => v.y - g };
        });
        return Ok(moved);
    }
    let vy = b.velocity().y;
    let (falling, g) = (vy <= 0.0, b.gravity(vy));
    let (y0, sprinting) = (b.y(), b.sprinting());
    let moved = if medium == Fluid::Water {
        let (mut drag, mut speed) = (if sprinting { 0.9f32 } else { 0.8f32 }, 0.02f32);
        let efficiency = b.water_efficiency() * if b.on_ground() { 1.0 } else { 0.5 };
        if efficiency > 0.0 { drag += (0.54600006f32 - drag) * efficiency; speed += (b.speed() - speed) * efficiency; }
        if b.dolphins_grace() { drag = 0.96f32; }
        *b.velocity() = b.velocity().plus(input_vector(input, speed, yaw));
        let wanted = *b.velocity();
        let (moved, stuck) = b.moves(wanted)?;
        if b.horizontal_collision() && b.climbable() { b.velocity().y = 0.2; }
        b.observe(input.z * speed as f64, drag, stuck);
        let v = b.velocity().multiply(Vec3::new(drag as f64, 0.8f32 as f64, drag as f64));
        *b.velocity() = Vec3::new(v.x, fluid_falling(v.y, g, falling, sprinting), v.z);
        moved
    } else {
        *b.velocity() = b.velocity().plus(input_vector(input, 0.02, yaw));
        let wanted = *b.velocity();
        let (moved, stuck) = b.moves(wanted)?;
        b.observe(input.z * 0.02, 0.5, stuck);
        let v = *b.velocity();
        let v = if medium == (Fluid::Lava { shallow: true }) {
            let v = v.multiply(Vec3::new(0.5, 0.8f32 as f64, 0.5));
            Vec3::new(v.x, fluid_falling(v.y, g, falling, sprinting), v.z)
        } else { v.scale(0.5) };
        *b.velocity() = if g != 0.0 { v.plus(Vec3::new(0.0, -g / 4.0, 0.0)) } else { v };
        moved
    };
    // LivingEntity.jumpOutOfFluid: a body pressed flat against a bank hops out on 0.3f.
    let v = *b.velocity();
    if b.horizontal_collision() && b.free(Vec3::new(v.x, v.y + 0.6f32 as f64 - b.y() + y0, v.z)) { b.velocity().y = 0.3f32 as f64; }
    Ok(moved)
}

/// [`travel`] for a living body that is not the player, its stroke already in `v` (the mind's
/// [`crate::mob::stroke`]): the ground's `friction`, `climbable` (`onClimbable` where the tick began)
/// and `free` (`isFree` at the caller's world and box). Its `Entity.move`: the hold `stuck` cuts the
/// move and spends the velocity; `swept` answers the clip of the wanted motion;
/// `restituteMovementAfterCollisions` — no kind carries `Attributes.BOUNCINESS`, so a hit axis stops
/// and only a landing on a block that bounces kicks back, `ground` answering that block as
/// `(bounce, suppressesBounce)`; then `getBlockSpeedFactor` where the move left the body (`factor`).
/// `delta` is the release's floor.
pub fn travel_in(delta: crate::basis::sweep::Delta, p: &mut Vec3, v: &mut Vec3, medium: Fluid, friction: f32, climbable: bool, stuck: Option<Vec3>, swept: impl FnOnce(Vec3) -> Vec3, factor: impl FnOnce(Vec3) -> f32, ground: impl FnOnce(Vec3) -> (f64, bool), free: impl FnOnce(Vec3) -> bool) -> Moved {
    struct Body<'a, S, F, G, R> { delta: crate::basis::sweep::Delta, p: &'a mut Vec3, v: &'a mut Vec3, friction: f32, climbable: bool, stuck: Option<Vec3>, at: Option<(S, F, G)>, free: Option<R>, hit: bool }
    impl<S: FnOnce(Vec3) -> Vec3, F: FnOnce(Vec3) -> f32, G: FnOnce(Vec3) -> (f64, bool), R: FnOnce(Vec3) -> bool> Traveller for Body<'_, S, F, G, R> {
        type Moved = Moved;
        type Refusal = std::convert::Infallible;
        fn velocity(&mut self) -> &mut Vec3 { self.v }
        fn y(&self) -> f64 { self.p.y }
        fn on_ground(&self) -> bool { true }
        fn horizontal_collision(&self) -> bool { self.hit }
        fn ground_friction(&mut self) -> f32 { self.friction }
        fn climbable(&mut self) -> bool { self.climbable }
        fn moves(&mut self, _wanted: Vec3) -> Result<(Moved, f32), Self::Refusal> {
            let (swept, factor, ground) = self.at.take().expect("one move");
            let (p, v) = (&mut *self.p, &mut *self.v);
            let wanted = match self.stuck { Some(m) => { let w = v.multiply(m); *v = Vec3::default(); w } None => *v };
            let moved = Moved::new(wanted, swept(wanted));
            if moved.applies() { *p = p.plus(moved.moved); }
            let vertical = if !moved.below() { 0.0 } else {
                let (bounce, suppresses) = ground(*p);
                if self.delta.refuses_bounce(-wanted.y, LIVING.gravity) || suppresses { 0.0 } else { bounce }
            };
            moved.restitute(v, 0.0, vertical, || (LIVING.gravity, LIVING.drag_y));
            let f = factor(*p) as f64;
            if f != 1.0 { *v = v.multiply(Vec3::new(f, 1.0, f)); }
            self.hit = moved.horizontal();
            Ok((moved, 1.0))
        }
        fn free(&mut self, offset: Vec3) -> bool { self.free.take().is_some_and(|f| f(offset)) }
    }
    let mut body = Body { delta, p, v, friction, climbable, stuck, at: Some((swept, factor, ground)), free: Some(free), hit: false };
    match travel(&mut body, medium, Vec3::default()) { Ok(m) => m, Err(never) => match never {} }
}

/// `AbstractBoat`: `getDefaultGravity` 0.04; `floatBoat`'s drag 0.9 in water and air, 0.45 submerged.
/// `drag_y` is 1: a hull has no vertical drag — its vertical term is its [`Surface`]'s.
pub const BOAT: AffineBody = AffineBody { gravity: 0.04, water_gravity: None, air_drag: 0.9, drag_y: 1.0, water_drag: 0.45 };

/// `AbstractBoat.floatBoat @138-167`: the buoyant coefficient the spring is multiplied by, and the
/// damp the whole vertical takes after it. A hull's lift is not gravity's — the water pushes back.
pub const BUOYANCY: f64 = 0.04 / 0.65;
pub const FLOAT_DAMP: f64 = 0.75;

/// Where a carried body's buoyant spring (`floatBoat`'s `d3`) comes from: the hull's depth under the
/// water level over its height, a fixed push, or nothing under it.
#[derive(Clone, Copy, Debug)]
pub enum Spring { None, Level, Fixed(f64) }

/// One row of a surface that carries a body (`AbstractBoat.floatBoat @110-167`, one per status): the
/// vertical term that stands where gravity does (`None` is the row's own), the spring, the drag
/// (`None` is the friction of the ground under it), and whether the hull is under (the out-of-control
/// count reads it). A new status is a line of [`SURFACES`], not a branch.
#[derive(Clone, Copy, Debug)]
pub struct Surface { pub gravity: Option<f64>, pub spring: Spring, pub drag: Option<f32>, pub submerged: bool }

/// The boat's five statuses in `AbstractBoat.Status` ordinal order: in water, under water, under
/// flowing water, on land, in the air.
pub const SURFACES: [Surface; 5] = [
    Surface { gravity: None, spring: Spring::Level, drag: Some(BOAT.air_drag), submerged: false },
    Surface { gravity: None, spring: Spring::Fixed(0.01f32 as f64), drag: Some(BOAT.water_drag), submerged: true },
    Surface { gravity: Some(-7.0e-4), spring: Spring::None, drag: Some(BOAT.air_drag), submerged: true },
    Surface { gravity: None, spring: Spring::None, drag: None, submerged: false },
    Surface { gravity: None, spring: Spring::None, drag: Some(BOAT.air_drag), submerged: false },
];

impl Surface {
    /// `AbstractBoat.floatBoat @110-167`: the recurrence of a body a surface carries — the drag on the
    /// two flat axes *and* on the turn it is holding, the lift on `vy`, then the buoyant term of the
    /// spring, damped. A spring of `0.0` is a hull with nothing under it and takes no buoyant term at
    /// all, not a zeroed one. `depth` is [`Spring::Level`]'s spring, `friction` the ground's.
    #[inline]
    pub fn float(self, v: &mut Vec3, turn: &mut f32, depth: f64, no_gravity: bool, friction: f32) {
        let f = self.drag.unwrap_or(friction);
        let spring = match self.spring { Spring::Level => depth, Spring::Fixed(k) => k, Spring::None => 0.0 };
        v.x *= f as f64;
        v.y += self.gravity.unwrap_or(if no_gravity { 0.0 } else { -BOAT.gravity });
        v.z *= f as f64;
        *turn *= f;
        if spring > 0.0 { v.y = (v.y + spring * BUOYANCY) * FLOAT_DAMP; }
    }
}

/// One entity pass over the bodies a world holds: each body still in the world is ticked once and
/// counted, and a body that removed itself before the walk reached it is neither. The jar's entity
/// list is walked from a snapshot, so the count is the number of bodies the pass ran for — which is
/// what every `*_ticked` field of a world tick reports.
#[inline]
pub fn pass<T>(bodies: &mut [T], removed: impl Fn(&T) -> bool, mut tick: impl FnMut(&mut T)) -> usize {
    let mut ticked = 0usize;
    for body in bodies.iter_mut() {
        if removed(body) { continue; }
        ticked += 1;
        tick(body);
    }
    ticked
}

/// `Entity.getBlockSpeedFactor` over the two cells the jar reads: the one at the body's feet, and
/// the one below it when the feet's is neutral. A water cell stops at the feet (the jar excludes
/// water and a bubble column from the look under), so a body standing in water keeps the water's
/// own factor. One row: the player, a mob's turn and its idle ticks, a climb's surface and the
/// crowd's stand-in all read it here, and the multiply that uses it is the call site's.
#[inline(always)]
pub fn speed_factor(here: &crate::Block, below: &crate::Block) -> f32 {
    if !here.water_block && here.speed_factor as f64 == 1.0 { below.speed_factor } else { here.speed_factor }
}

/// `LivingEntity.isPushable`: alive, not spectator, not on a climbable, and from 26.3 also ticking —
/// `isAlwaysTicking()` (a player, a body the server owns) or the server's chunk at `blockPosition()`
/// being entity-ticking (`ServerLevel.isPositionEntityTicking`). 26.2 asks the first three only, so a
/// live body the server stopped ticking still pushes there. This is the gate `entity_contact`'s
/// `pushable` column answers with a stored boolean.
#[inline]
pub fn pushable(delta: crate::basis::sweep::Delta, alive: bool, spectator: bool, on_climbable: bool, always_ticking: bool, chunk_entity_ticking: bool) -> bool {
    alive && !spectator && !on_climbable
        && (!delta.pushable_ticks_chunk || always_ticking || chunk_entity_ticking)
}

/// `getBlockPosBelowThatAffectsMyMovement` = `Entity.getOnPos(0.500001f)` with no supporting block
/// recorded: the cell the body's own `y` sits over, which is the one `Block.getFriction` and the
/// speed factor's look under read.
#[inline(always)]
pub fn below_cell(position: Vec3) -> crate::BlockPos {
    crate::world::block_pos(Vec3::new(position.x, position.y - 0.500001, position.z))
}

/// A body the ray can meet (`ProjectileUtil.getHitResult`'s candidate): an id, its box, and
/// whether it takes the hit at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target { pub id: u64, pub aabb: crate::Aabb, pub can_hit: bool }

/// What a projectile's move ended on. `Miss` is the jar's `HitResult.Type.MISS`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit { Miss, Block { location: Vec3 }, Entity { id: u64, location: Vec3 } }

/// `ProjectileUtil.computeMargin` (`@0-19`): `Mth.clamp((tickCount - 2) / 20.0f, 0.0f, 0.3f)`.
#[inline]
pub fn margin(tick_count: i32) -> f32 {
    crate::math::clamp_f32((tick_count - 2) as f32 / 20.0f32, 0.0f32, 0.3f32)
}

/// The move of a projectile, which nothing stops (`ProjectileUtil.getHitResultOnMoveVector @0-32` +
/// `getHitResult @0-85`): `ClipContext.Block.COLLIDER` with `Fluid.NONE` down the segment, then the
/// sweep over a box of the row's `size` grown by the delta and `1.0`, each target grown by
/// [`margin`]; the nearest entity wins over the block. Answers the hit and where the body lands.
pub fn trace(world: &impl crate::World, from: Vec3, delta: Vec3, tick_count: i32, size: (f32, f32), targets: &[Target]) -> (Hit, Vec3) {
    let mut to = from.plus(delta);
    let ctx = crate::CollisionContext::empty(from.y);
    let ray = crate::basis::ray::clip(from, to, crate::basis::ray::ClipFluidMode::None, |pos| (world.collision_shape(pos, ctx), None, 0.0, false));
    let mut hit = Hit::Miss;
    if ray.is_hit() { to = ray.location(); hit = Hit::Block { location: to }; }
    let sweep = crate::Aabb::from_bottom(from, size.0, size.1).expand(delta).deflate(-1.0);
    let grow = margin(tick_count) as f64;
    let (mut nearest, mut best) = (f64::MAX, None);
    for t in targets.iter().filter(|t| t.can_hit && sweep.intersects(t.aabb)) {
        let Some(location) = t.aabb.deflate(-grow).clip_or_inside(from, to) else { continue };
        let distance = from.minus(location).length_sqr();
        if distance < nearest { nearest = distance; best = Some((t.id, location)); }
    }
    match best { Some((id, location)) => (Hit::Entity { id, location }, location), None => (hit, to) }
}

/// `Entity.getInputVector`: the input, normalised past length 1, scaled by the
/// acceleration and turned by the yaw through the sine table.
pub fn input_vector(input: Vec3, acceleration: f32, yaw: f32) -> Vec3 {
    let length = input.length_sqr();
    if length < 1.0e-7 { return Vec3::default(); }
    let v = (if length > 1.0 { input.normalize() } else { input }).scale(acceleration as f64);
    let r = (yaw * 0.017453292f32) as f64;
    let (s, c) = (crate::math::sin(r) as f64, crate::math::cos(r) as f64);
    Vec3::new(v.x * c - v.z * s, v.y, v.z * c + v.x * s)
}

/// `Entity.move` after the sweep, for every body: what it wanted and what the sweep
/// gave, the position rule and the collision flags (`Mth.equal` on x and z, exact on y).
#[derive(Clone, Copy, Debug)]
pub struct Moved { pub wanted: Vec3, pub moved: Vec3, pub x: bool, pub z: bool, pub y: bool }
impl Moved {
    #[inline(always)]
    pub fn new(wanted: Vec3, moved: Vec3) -> Self {
        Self { wanted, moved, x: !crate::math::equal(wanted.x, moved.x), z: !crate::math::equal(wanted.z, moved.z), y: wanted.y != moved.y }
    }
    /// `setPos` runs when the body moved more than `1e-7`² or nearly all it wanted.
    #[inline(always)]
    pub fn applies(&self) -> bool {
        let d = self.moved.length_sqr();
        d > 1.0e-7 || self.wanted.length_sqr() - d < 1.0e-7
    }
    #[inline(always)]
    pub fn horizontal(&self) -> bool { self.x || self.z }
    /// `verticalCollisionBelow`, the body's `onGround`.
    #[inline(always)]
    pub fn below(&self) -> bool { self.y && self.wanted.y < 0.0 }
    /// `restituteMovementAfterCollisions`: a hit axis is reflected by `bounce`; the
    /// vertical one keeps the fraction of gravity and drag the move used when it bounces.
    #[inline(always)]
    pub fn restitute(&self, v: &mut Vec3, bounce: f64, vertical_bounce: f64, factors: impl FnOnce() -> (f64, f32)) {
        if !(self.wanted.y.abs() > 0.0 && self.y || self.horizontal()) { return; }
        let before = *v;
        if self.x { v.x = -before.x * bounce; }
        if self.z { v.z = -before.z * bounce; }
        if self.y {
            let (g, d) = if vertical_bounce > 0.0 {
                let fraction = self.moved.y / before.y;
                let (gravity, drag_y) = factors();
                (fraction * gravity, 1.0 + fraction * (drag_y as f64 - 1.0))
            } else { (0.0, 1.0) };
            if !(cfg!(feature = "mutant-ceiling") && self.wanted.y > 0.0) { v.y = (g - before.y) * d * vertical_bounce; }
        }
    }
}

/// `Entity.move` for a body that is not living (boat, falling block, mob without AI):
/// `moved` is the sweep of `*v`; the position follows the rule and the hit axes stop
/// (bounciness 0). Returns the flags.
pub fn settle(p: &mut Vec3, v: &mut Vec3, moved: Vec3) -> Moved {
    let m = Moved::new(*v, moved);
    if m.applies() { *p = p.plus(moved); }
    m.restitute(v, 0.0, 0.0, || (0.0, 1.0));
    m
}

/// `Entity.moveTowardsClosestSpace(x, y, z)`, the push of a body whose box clashes (`noPhysics`, the
/// sweep off): of the north, south, west and east sides and the top of the cell holding `at`, the
/// nearest whose collision shape is not a full block (`full`), the top when none is; the velocity
/// keeps three quarters and that axis becomes the side's step times `0.1 + 0.2 * draw` (`nextFloat`).
pub fn closest_space(at: Vec3, v: Vec3, draw: f32, full: impl Fn(crate::BlockPos) -> bool) -> Vec3 {
    let c = crate::world::block_pos(at);
    let rel = [at.x - c[0] as f64, at.y - c[1] as f64, at.z - c[2] as f64];
    let (mut best, mut nearest) = ((1, 1), f64::MAX);
    for (axis, step) in [(2, -1), (2, 1), (0, -1), (0, 1), (1, 1)] {
        let mut n = c;
        n[axis] += step;
        let d = if step > 0 { 1.0 - rel[axis] } else { rel[axis] };
        if !full(n) && d < nearest { (best, nearest) = ((axis, step), d); }
    }
    let mut w = [v.x * 0.75, v.y * 0.75, v.z * 0.75];
    w[best.0] = (best.1 as f32 * (draw * 0.2f32 + 0.1f32)) as f64;
    Vec3::new(w[0], w[1], w[2])
}

/// `Entity.move` whole for a body that is not living and has no step-up (`maxUpStep` 0): the sweep
/// of `*v` from `bounds`, then [`settle`].
pub fn moves(world: &impl crate::World, bounds: crate::Aabb, p: &mut Vec3, v: &mut Vec3) -> Moved {
    settle(p, v, crate::basis::sweep::moved(world, bounds, crate::CollisionContext::empty(bounds.min.y), *v))
}

/// A body's first velocity and facing from an aim (`Projectile.shoot`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Launch { pub velocity: Vec3, pub y_rot: f32, pub x_rot: f32 }
impl Launch {
    /// `Projectile.shoot(x, y, z, power, inaccuracy)`: the shot along a direction and its facing.
    pub fn along(direction: Vec3, power: f32, inaccuracy: f32, draws: [f64; 6]) -> Self {
        let velocity = shoot(direction, power, spread(inaccuracy, draws));
        let (y_rot, x_rot) = facing(velocity);
        Self { velocity, y_rot, x_rot }
    }
}

/// `RandomSource.triangle(center, spread)` (`@0-17`): `center + spread * (nextDouble - nextDouble)`,
/// two draws. The add is kept, so a `-0.0` draw difference lands on `+0.0` — the add is what makes
/// `getMovementToShoot`'s zero spread exactly zero.
#[inline]
pub fn triangle(center: f64, spread: f64, draws: [f64; 2]) -> f64 {
    center + spread * (draws[0] - draws[1])
}

/// `RandomSource.triangle(0.0, 0.0172275 * inaccuracy)` on x, y, z (6 `nextDouble` draws).
pub fn spread(inaccuracy: f32, draws: [f64; 6]) -> Vec3 {
    let extent = 0.0172275 * (inaccuracy as f64);
    Vec3::new(
        triangle(0.0, extent, [draws[0], draws[1]]),
        triangle(0.0, extent, [draws[2], draws[3]]),
        triangle(0.0, extent, [draws[4], draws[5]]),
    )
}

/// `Projectile.getMovementToShoot`: `(direction.normalize() + spread) * power`; the add
/// is kept at zero spread, so `-0.0` becomes `+0.0`.
#[inline]
pub fn shoot(direction: Vec3, power: f32, spread: Vec3) -> Vec3 { direction.normalize().plus(spread).scale(power as f64) }

/// `Projectile.shoot @25-88` and `Projectile.updateRotation`: the facing `(yRot, xRot)` of a
/// velocity, through `Mth.atan2` times the jar's `57.2957763671875d` — `180.0f / (float)Math.PI`
/// as a widened float, not the quotient's own double.
pub fn facing(v: Vec3) -> (f32, f32) {
    let deg = 57.295_776_367_187_5f64;
    ((crate::math::atan2(v.x, v.z) * deg) as f32, (crate::math::atan2(v.y, v.horizontal_sqr().sqrt()) * deg) as f32)
}

/// `Projectile.lerpRotation`: a fifth of the way from the previous tick's facing to the target,
/// the target first brought within half a turn of it (the jar's two loops, in that order).
pub fn lerp_rotation(old: f32, target: f32) -> f32 {
    let mut from = old;
    while target - from < -180.0 { from -= 360.0; }
    while target - from >= 180.0 { from += 360.0; }
    from + 0.2 * (target - from)
}

/// `Projectile.shootFromRotation @0-113`: the shot along the aim (the roll offsets the
/// pitch of the vertical only), plus the thrower's known movement (its y only in the air).
pub fn shoot_from_rotation(pitch: f32, yaw: f32, roll: f32, power: f32, spread: Vec3, known: Vec3, on_ground: bool) -> Vec3 {
    let (y, p, r) = ((yaw * 0.017453292f32) as f64, (pitch * 0.017453292f32) as f64, ((pitch + roll) * 0.017453292f32) as f64);
    use crate::math::{cos, sin};
    let direction = Vec3::new((-sin(y) * cos(p)) as f64, (-sin(r)) as f64, (cos(y) * cos(p)) as f64);
    shoot(direction, power, spread).plus(Vec3::new(known.x, if on_ground { 0.0 } else { known.y }, known.z))
}

/// The launch of every projectile row: the shot, its facing taken before the thrower's
/// movement is added, then the velocity with it.
pub fn launch(pitch: f32, yaw: f32, roll: f32, power: f32, inaccuracy: f32, draws: [f64; 6], known: Vec3, on_ground: bool) -> Launch {
    let s = spread(inaccuracy, draws);
    let (y_rot, x_rot) = facing(shoot_from_rotation(pitch, yaw, roll, power, s, Vec3::default(), true));
    Launch { velocity: shoot_from_rotation(pitch, yaw, roll, power, s, known, on_ground), y_rot, x_rot }
}

/// Pure `k = 1` body parameters: directly callable without constructing a `SimWorld` or touching
/// hunger, sounds, particles, or ambient RNG.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyParams {
    pub d: f32,
    pub a: f32,
    pub g: f64,
    pub drag_y: f32,
    pub jump_vy: f64,
    pub restitution: f64,
    pub step_up: f32,
    pub half_w: f32,
    pub height: f32,
    pub water_drag: f32,
    pub water_gravity: Option<f64>,
}

impl BodyParams {
    pub const fn as_affine(&self) -> AffineBody {
        AffineBody {
            gravity: self.g,
            water_gravity: self.water_gravity,
            air_drag: self.d,
            drag_y: self.drag_y,
            water_drag: self.water_drag,
        }
    }

    /// Pure `k = 1` free-body kinematic step (`gravity -> move -> drag` or `gravity -> drag -> move`)
    /// with no world, hunger, sounds, particles, or ambient draws.
    #[inline]
    pub fn step_free(&self, order: Order, p: &mut Vec3, v: &mut Vec3, in_water: bool, friction: f32) {
        let affine = self.as_affine();
        *p = affine.advance(order, v, Medium::Steady(in_water), friction, |delta| p.plus(delta));
    }

    /// Pure `k = 1` steered kinematic step (`input -> move -> gravity -> air drag`) for
    /// player/steered bodies with no world side effects or ambient RNG.
    #[inline]
    pub fn step_steered(&self, p: &mut Vec3, v: &mut Vec3, movement: Vec3, yaw: f32, accel: f32, friction: f32) {
        *v = v.plus(input_vector(movement, accel, yaw));
        *p = p.plus(*v);
        *v = self.as_affine().after_move(*v, friction, |vel| vel.y -= self.g);
    }
}

/// A powered flight body row (`FireworkRocketEntity`): multiplicative drag (or blocked drag on
/// horizontal collision) plus vertical lift, skipped when shot at an angle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoweredBody {
    pub drag: f64,
    pub blocked_drag: f64,
    pub lift: f64,
}

impl PoweredBody {
    #[inline]
    pub fn step(self, delta: Vec3, horizontal_collision: bool, shot_at_angle: bool) -> Vec3 {
        if shot_at_angle {
            return delta;
        }
        let drag = if horizontal_collision { self.blocked_drag } else { self.drag };
        Vec3::new(delta.x * drag, delta.y * drag, delta.z * drag).plus(Vec3::new(0.0, self.lift, 0.0))
    }
}

pub const FIREWORK_ROCKET: PoweredBody = PoweredBody {
    drag: 1.15,
    blocked_drag: 1.0,
    lift: 0.04,
};

/// A riptide thrown-boost row (`TridentItem.releaseUsing` + `EnchantmentHelper.getTridentSpinAttackStrength`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiptidePush {
    pub base_strength: f32,
    pub per_level_above_first: f32,
}

impl RiptidePush {
    #[inline]
    pub fn strength(self, level: i32) -> f32 {
        if level <= 0 {
            0.0
        } else {
            self.base_strength + self.per_level_above_first * (level - 1) as f32
        }
    }

    pub fn impulse(self, yaw: f32, pitch: f32, strength: f32) -> Vec3 {
        let yaw_rad = (yaw * 0.017453292f32) as f64;
        let pitch_rad = (pitch * 0.017453292f32) as f64;
        let mut f1 = -crate::math::sin(yaw_rad) * crate::math::cos(pitch_rad);
        let mut f2 = -crate::math::sin(pitch_rad);
        let mut f3 = crate::math::cos(yaw_rad) * crate::math::cos(pitch_rad);
        let f4 = crate::math::sqrt(f1 * f1 + f2 * f2 + f3 * f3);
        let q = strength / f4;
        f1 *= q;
        f2 *= q;
        f3 *= q;
        Vec3::new(f1 as f64, f2 as f64, f3 as f64)
    }
}

pub const TRIDENT_RIPTIDE: RiptidePush = RiptidePush {
    base_strength: 1.5,
    per_level_above_first: 0.75,
};

pub const PLAYER_PARAMS: BodyParams = BodyParams {
    d: LIVING.air_drag, a: 0.1, g: LIVING.gravity, drag_y: LIVING.drag_y,
    jump_vy: 0.42f32 as f64, restitution: 0.0, step_up: 0.6, half_w: 0.3, height: 1.8,
    water_drag: LIVING.water_drag, water_gravity: None,
};
pub const ITEM_PARAMS: BodyParams = BodyParams {
    d: ITEM.air_drag, a: 0.0, g: ITEM.gravity, drag_y: ITEM.drag_y,
    jump_vy: 0.0, restitution: 0.0, step_up: 0.0, half_w: 0.125, height: 0.25,
    water_drag: ITEM.water_drag, water_gravity: None,
};
pub const THROWABLE_PARAMS: BodyParams = BodyParams {
    d: THROWABLE.air_drag, a: 0.0, g: THROWABLE.gravity, drag_y: THROWABLE.drag_y,
    jump_vy: 0.0, restitution: 0.0, step_up: 0.0, half_w: 0.125, height: 0.25,
    water_drag: THROWABLE.water_drag, water_gravity: None,
};
pub const ARROW_PARAMS: BodyParams = BodyParams {
    d: ARROW.air_drag, a: 0.0, g: ARROW.gravity, drag_y: ARROW.drag_y,
    jump_vy: 0.0, restitution: 0.0, step_up: 0.0, half_w: 0.25, height: 0.5,
    water_drag: ARROW.water_drag, water_gravity: None,
};
pub const LIVING_DEFAULT_PARAMS: BodyParams = BodyParams {
    d: LIVING.air_drag, a: 0.0, g: LIVING.gravity, drag_y: LIVING.drag_y,
    jump_vy: 0.42f32 as f64, restitution: 0.0, step_up: 0.6, half_w: 0.3, height: 1.8,
    water_drag: LIVING.water_drag, water_gravity: None,
};

/// Exact binary64 future-relevant output key for equivalence merging with zero heap allocations
/// and zero lossy bucketing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BodyOutputKey {
    pub pos_x: u64,
    pub pos_y: u64,
    pub pos_z: u64,
    pub vel_x: u64,
    pub vel_y: u64,
    pub vel_z: u64,
    pub fall_distance: u64,
    pub yaw: u32,
    pub pitch: u32,
    pub flags: u32,
    pub timers: [i32; 4],
}

impl BodyOutputKey {
    #[inline]
    pub fn of_kinematics(p: Vec3, v: Vec3, yaw: f32, pitch: f32, fall_distance: f64, flags: u32, timers: [i32; 4]) -> Self {
        Self {
            pos_x: p.x.to_bits(),
            pos_y: p.y.to_bits(),
            pos_z: p.z.to_bits(),
            vel_x: v.x.to_bits(),
            vel_y: v.y.to_bits(),
            vel_z: v.z.to_bits(),
            fall_distance: fall_distance.to_bits(),
            yaw: yaw.to_bits(),
            pitch: pitch.to_bits(),
            flags,
            timers,
        }
    }

    #[inline]
    pub fn of_player(s: &crate::PlayerState) -> Self {
        let flags = (s.on_ground as u32)
            | ((s.horizontal_collision as u32) << 1)
            | ((s.vertical_collision as u32) << 2)
            | ((s.vertical_collision_below as u32) << 3)
            | ((s.minor_horizontal_collision as u32) << 4)
            | ((s.sprinting as u32) << 5)
            | ((s.crouching as u32) << 6)
            | ((s.swimming as u32) << 7)
            | ((s.flying as u32) << 8)
            | ((s.fall_flying as u32) << 9)
            | ((s.in_water as u32) << 10)
            | ((s.in_lava as u32) << 11)
            | ((s.on_climbable as u32) << 12)
            | ((s.pose as u32) << 13);
        Self::of_kinematics(
            s.position,
            s.velocity,
            s.yaw,
            s.pitch,
            s.fall_distance,
            flags,
            [s.no_jump_delay, s.sprint_trigger_time, s.jump_trigger_time, s.remaining_fire_ticks],
        )
    }
}

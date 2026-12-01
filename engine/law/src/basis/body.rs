//! `body`: the recurrence every body runs. Per tick, velocity += input + gravity, move
//! with `sweep`, velocity × drag (the horizontal drag times the friction of the block
//! under it). A body is a row of parameters (gravity, drags, the water it changes them
//! in), never its own code, and the order it composes the three steps in is the call
//! site's; where a class breaks that pattern (an arrow's drag around the move, a body
//! whose move has side effects, an item's rest cadence) a thin scar at the call site uses
//! these operations. `tick` is the `k = 1` face of free flight, `after_move` the face of a
//! body whose move has already run.

use crate::Vec3;

/// `BubbleColumnBlock.entityInside`: open air uses the above-column cap;
/// submersion uses the lower cap and clears fall distance.
#[inline(always)]
pub fn bubble_column_contact(
    s: &mut crate::PlayerState, world: &impl crate::World, p: crate::BlockPos,
    drag: &bool, intersects: bool,
) {
    if intersects && !s.flying {
        let above = world.block([p[0], p[1] + 1, p[2]]);
        let vy = s.velocity.y;
        if above.shape.is_empty() && above.fluid.kind == crate::FluidKind::Empty {
            s.velocity.y = if *drag { (-0.9f64).max(vy - 0.03) } else { 1.8f64.min(vy + 0.1) };
        } else {
            s.velocity.y = if *drag { (-0.3f64).max(vy - 0.03) } else { 0.7f64.min(vy + 0.06) };
            s.fall_distance = 0.0;
        }
    }
}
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
    pub(crate) fn advance<R>(
        &self,
        order: Order,
        v: &mut Vec3,
        medium: Medium,
        friction: f32,
        move_body: impl FnOnce(Vec3) -> R,
    ) -> R {
        match medium {
            Medium::Steady(water) => {
                self.gravity(v, water);
                if order == Order::GravityDragMove { self.drag(v, water, friction); }
                let moved = move_body(*v);
                if order == Order::GravityMoveDrag { self.drag(v, water, friction); }
                moved
            }
            Medium::Crossing { water_before, water_after } => {
                let entry = *v;
                if water_before { self.inertia(v); }
                let moved = move_body(entry);
                if !water_after { self.drag(v, false, friction); }
                self.gravity(v, false);
                moved
            }
        }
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

/// `Entity.getBlockSpeedFactor` over the two cells the jar reads: the one at the body's feet, and
/// the one below it when the feet's is neutral. A water cell stops at the feet (the jar excludes
/// water and a bubble column from the look under), so a body standing in water keeps the water's
/// own factor. One row: the player, a mob's turn and its idle ticks, a climb's surface and the
/// crowd's stand-in all read it here, and the multiply that uses it is the call site's.
#[inline(always)]
pub fn speed_factor(here: &crate::Block, below: &crate::Block) -> f32 {
    if !here.water_block && here.speed_factor as f64 == 1.0 { below.speed_factor } else { here.speed_factor }
}

/// `getBlockPosBelowThatAffectsMyMovement` = `Entity.getOnPos(0.500001f)` with no supporting block
/// recorded: the cell the body's own `y` sits over, which is the one `Block.getFriction` and the
/// speed factor's look under read.
#[inline(always)]
pub fn below_cell(position: Vec3) -> crate::BlockPos {
    crate::world::block_pos(Vec3::new(position.x, position.y - 0.500001, position.z))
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

/// `Entity.moveTowardsClosestSpace` (`Entity` 459-348): a body whose own box stands in a collider
/// is stepped out of it, not clipped by it. The cell the box's middle stands in answers where:
/// `NORTH`, `SOUTH`, `WEST`, `EAST` then `UP` — never down — in that order, the nearest one whose
/// neighbour is not a full collision block (`Direction.getAxisDirection` gives the distance: the
/// local coordinate on a negative step, one minus it on a positive one). The velocity keeps three
/// quarters of both other components and takes `step * f` on that axis, `f = draw * 0.2f + 0.1f`
/// from the body's own random (`ItemEntity.tick` 183-221, `ExperienceOrb.tick`).
pub fn closest_space(position: Vec3, bounds: crate::Aabb, v: Vec3, draw: f32, free: impl Fn(crate::BlockPos) -> bool) -> Vec3 {
    let middle = (bounds.min.y + bounds.max.y) / 2.0;
    let here = crate::world::block_pos(Vec3::new(position.x, middle, position.z));
    let local = Vec3::new(position.x - here[0] as f64, middle - here[1] as f64, position.z - here[2] as f64);
    // `Direction.UP` is where the jar starts: a body walled in on every side still takes it.
    let (mut axis, mut step) = (crate::Axis::Y, 1i32);
    let mut smallest = f64::MAX;
    for (a, s) in [(crate::Axis::Z, -1i32), (crate::Axis::Z, 1), (crate::Axis::X, -1), (crate::Axis::X, 1), (crate::Axis::Y, 1)] {
        let mut cell = here;
        cell[a as usize] += s;
        if !free(cell) { continue; }
        let distance = if s > 0 { 1.0 - local.get(a) } else { local.get(a) };
        if distance < smallest {
            smallest = distance;
            axis = a;
            step = s;
        }
    }
    let f = draw * 0.2f32 + 0.1f32;
    v.scale(0.75).with(axis, (step as f32 * f) as f64)
}

/// A body's first velocity and facing from an aim (`Projectile.shoot`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Launch { pub velocity: Vec3, pub y_rot: f32, pub x_rot: f32 }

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

/// `Projectile.shoot @25-88`: the facing `(yRot, xRot)` of a shot velocity, through `Mth.atan2`.
pub fn facing(v: Vec3) -> (f32, f32) {
    let deg = (180.0f32 / (std::f64::consts::PI as f32)) as f64;
    ((crate::math::atan2(v.x, v.z) * deg) as f32, (crate::math::atan2(v.y, v.horizontal_sqr().sqrt()) * deg) as f32)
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

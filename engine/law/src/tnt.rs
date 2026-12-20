//! TNT: a block that answers six causes with a fuse, and the primed body that carries it.
//!
//! The block (`TntBlock`) never moves: it is a mouth. A redstone neighbour signal, a flint and
//! steel, a fire charge, a burning projectile, a broken unstable block, or an explosion that reaches
//! it all end in `TntBlock.prime` (`@146-205`), which spawns a `PrimedTnt` at the block's bottom
//! centre with the default fuse and, except for the flint/fire-charge mouth, removes the block.
//!
//! The body (`PrimedTnt.tick @0-63`) is a `body` row: gravity `0.04`, the move, the air drag
//! `getAirDrag` `0.98f` on all three axes (`Entity.getAirDrag @0-5`), and on the ground the damping
//! `(0.7, -0.5, 0.7)`; the fuse is one `clock` countdown, and the exit is the burst
//! (`PrimedTnt.explode @0-90`) whose curve the blast table already judges (`blast::Blast::TNT`).
//! The centre is the jar's, not the block's: `getY(0.0625)` is `y + bbHeight * 0.0625`, so a
//! `0.98` body bursts `0.06125` above its own feet (`Entity.getY(D) @0-15`,
//! `EntityTypes.TNT @6103-6151`).
//!
//! Ported from `META-INF/versions/26.2/server-26.2.jar` with the rig's `javap`; every constant
//! names the bytecode range that printed it.

use crate::basis::body::{Medium, Order, PRIMED};
use crate::basis::clock::Crossing;
use crate::blast::{Blast, Source};
use crate::Vec3;

/// `PrimedTnt.DEFAULT_FUSE_TIME` (`short 80`): what a primed block counts down from.
pub const DEFAULT_FUSE_TIME: i32 = 80;
/// `PrimedTnt.NO_FUSE`.
pub const NO_FUSE: i32 = -1;
/// `PrimedTnt.DEFAULT_EXPLOSION_POWER` (`4.0f`).
pub const DEFAULT_EXPLOSION_POWER: f32 = 4.0;
/// `EntityTypes.TNT`'s `sized(0.98f, 0.98f)`.
pub const TNT_WIDTH: f32 = 0.98;
pub const TNT_HEIGHT: f32 = 0.98;
/// `EntityTypes.TNT`'s `eyeHeight(0.15f)`.
pub const TNT_EYE_HEIGHT: f32 = 0.15;
/// `PrimedTnt.explode`'s `getY(0.0625)` fraction.
pub const EXPLOSION_Y_FRACTION: f64 = 0.0625;
/// `PrimedTnt.getRandomShortFuse`'s `fuse / 4` (the `nextInt` bound) and `fuse / 8` (the floor).
pub const FUSE_QUARTERS: i32 = 4;
pub const FUSE_EIGHTHS: i32 = 8;
/// The on-ground damping of `PrimedTnt.tick @46-63`.
pub const GROUND_DAMP: Vec3 = Vec3::new(0.7, -0.5, 0.7);
/// `PrimedTnt.tick @66-78`: the fuse is one clock countdown, spent on the tick it reaches zero.
pub const FUSE: Crossing<i32> = Crossing { step: -1, at: 0, land: 0 };

/// What made a `TntBlock` light its fuse. The mouth decides the fuse and what the cause costs;
/// the body it spawns is one row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// `TntBlock.onPlace @13-36` / `neighborChanged @0-23`: `hasNeighborSignal`.
    NeighbourSignal,
    /// `TntBlock.useItemOn @0-36`: a flint and steel in hand.
    Flint,
    /// `TntBlock.useItemOn @10-20`: a fire charge in hand.
    FireCharge,
    /// `TntBlock.onProjectileHit @26-83`: a projectile that `isOnFire` and `mayInteract`.
    BurningProjectile,
    /// `TntBlock.playerWillDestroy @0-39`: a broken block whose `UNSTABLE` is true.
    BrokenUnstable,
    /// `TntBlock.wasExploded @0-83`: the burst reached it, so the new fuse is the short roll.
    Caught,
}

/// What the mouth returns. `Disabled` is the jar's own third answer: with the `TNT_EXPLODES`
/// gamerule off, `prime` returns false and a flint or fire charge says so out loud
/// (`useItemOn @116-162`) instead of pretending the block was not there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Response {
    /// Nothing lights (`prime` returned `false`, or the mouth does not open for this cause).
    NotPrimed,
    /// A body spawns at the block's bottom centre with this fuse.
    Primed { fuse: i32, removes_block: bool },
    /// `TNT_EXPLODES` is off and the player was told.
    Disabled,
}

impl Response {
    pub fn fuse(self) -> Option<i32> {
        match self {
            Self::Primed { fuse, .. } => Some(fuse),
            _ => None,
        }
    }
}

/// `PrimedTnt.getRandomShortFuse @0-18`: `random.nextInt(max(1, fuse / 4)) + fuse / 8`.
/// `draw` is that `nextInt`'s value, already inside its bound: the law keeps no source.
#[inline]
pub fn random_short_fuse(fuse: i32, draw: i32) -> i32 {
    let bound = (fuse / FUSE_QUARTERS).max(1);
    debug_assert!((0..bound).contains(&draw), "a nextInt(bound) draw is inside its bound");
    draw + fuse / FUSE_EIGHTHS
}

/// `TntBlock`: one mouth, six causes, and the gamerule that closes it.
///
/// `has_signal` is read only for the redstone cause, `unstable` and `instabuild` only for the
/// broken block, and `tnt_explodes` for every cause but a projectile and a burst (those two read it
/// inside `prime` as well, so it closes them too). `draw` is the short fuse's `nextInt` value and is
/// read only by [`Cause::Caught`].
pub fn respond(cause: Cause, has_signal: bool, unstable: bool, instabuild: bool, tnt_explodes: bool, draw: i32) -> Response {
    if !tnt_explodes {
        return match cause {
            // The two mouths that talk back; the others simply return false.
            Cause::Flint | Cause::FireCharge => Response::Disabled,
            _ => Response::NotPrimed,
        };
    }
    // The cause answers two questions: does it light at all, and with which fuse. What it costs the
    // block is the second half of the row — the mouths that light a block that is still there take
    // it, and the two causes that are already removing it (`playerWillDestroy`, `wasExploded`) do.
    let fuse = match cause {
        Cause::NeighbourSignal => has_signal.then_some(DEFAULT_FUSE_TIME),
        Cause::Flint | Cause::FireCharge | Cause::BurningProjectile => Some(DEFAULT_FUSE_TIME),
        Cause::BrokenUnstable => (unstable && !instabuild).then_some(DEFAULT_FUSE_TIME),
        Cause::Caught => Some(random_short_fuse(DEFAULT_FUSE_TIME, draw)),
    };
    match fuse {
        Some(fuse) => Response::Primed { fuse, removes_block: !matches!(cause, Cause::BrokenUnstable | Cause::Caught) },
        None => Response::NotPrimed,
    }
}

/// `TntBlock.prime`'s spawn point: `(pos.x + 0.5, pos.y, pos.z + 0.5)` (all six causes agree;
/// `wasExploded @20-48` and `prime @33-61` differ only in what they pass as the owner).
#[inline]
pub const fn spawn(pos: [i32; 3]) -> Vec3 {
    Vec3::new(pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 0.5)
}

/// `PrimedTnt.<init>(Level, double, double, double, LivingEntity)@17-56` — the constructor a
/// block prime runs, as opposed to the command's `(EntityType, Level)` one, which draws nothing:
/// one `nextDouble` on the **level's** random for the angle (`* 6.2831854820251465`, the float
/// `2π` widened), then `setDeltaMovement(-sin(a) * 0.02, 0.20000000298023224, -cos(a) * 0.02)` —
/// the float `0.2` widened — and `setFuse(80)`.
pub const PRIME_ANGLE_SCALE: f64 = 6.2831854820251465;
pub const PRIME_PUSH_FLAT: f64 = 0.02;
pub const PRIME_PUSH_UP: f64 = 0.20000000298023224;

/// The constructor's push for one `nextDouble` draw, in the jar's arithmetic order.
#[inline]
pub fn prime_push(draw: f64) -> Vec3 {
    let angle = draw * PRIME_ANGLE_SCALE;
    Vec3::new(-angle.sin() * PRIME_PUSH_FLAT, PRIME_PUSH_UP, -angle.cos() * PRIME_PUSH_FLAT)
}

/// `Entity.getY(0.0625)` for a `0.98` body: where the burst is measured from.
#[inline]
pub fn explosion_centre(pos: Vec3) -> Vec3 {
    Vec3::new(pos.x, pos.y + (TNT_HEIGHT as f64) * EXPLOSION_Y_FRACTION, pos.z)
}

/// The burst a primed body leaves: its own power (the block's component, `4.0f` by default),
/// no fire, the `Tnt` cause. The curve, the exposure and the impulse are `blast`'s, which is why
/// this returns a `Blast` and not a damage.
#[inline]
pub fn burst(explosion_power: f32) -> Blast {
    Blast { power: explosion_power, fire: false, source: Source::Tnt }
}

/// One primed body, as the jar keeps it: `pos`, `vel`, the fuse, the power the block carried, and
/// the two facts its tick reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrimedTnt {
    pub pos: Vec3,
    pub vel: Vec3,
    pub fuse: i32,
    pub explosion_power: f32,
    pub in_water: bool,
    pub on_ground: bool,
}

impl PrimedTnt {
    /// A body at `pos` with the shot's velocity: `PrimedTnt(level, x, y, z, owner)` leaves
    /// `deltaMovement` at zero and `setFuse(80)` is the constructor's own default.
    pub fn new(pos: Vec3, fuse: i32, explosion_power: f32) -> Self {
        Self { pos, vel: Vec3::default(), fuse, explosion_power, in_water: false, on_ground: false }
    }

    #[inline]
    pub fn aabb(&self) -> crate::Aabb {
        crate::Aabb::from_bottom(self.pos, TNT_WIDTH, TNT_HEIGHT)
    }
}

/// What one tick of a primed body leaves behind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tick {
    /// The fuse still runs (or the body was underground in the jar's sense and took no gravity).
    Running,
    /// `fuse <= 0`: `discard()` and `explode()`; the burst is what the world gets.
    Spent { blast: Blast },
}

/// `PrimedTnt.tick @0-147`, in the jar's order: gravity, the move, the drag, the ground damping,
/// then `fuse - 1` and the burst when it reaches zero. The move is the same `Entity.collide` sweep
/// every non-living body runs (`basis::sweep::moved`), and it stops the velocity on the axes it hits
/// *before* the air drag reads them — which is `AffineBody::settling`'s hand-over, not a scar.
pub fn tick(world: &impl crate::World, body: &mut PrimedTnt) -> Tick {
    let bounds = body.aabb();
    body.on_ground = PRIMED.settling(Order::GravityMoveDrag, &mut body.vel, Medium::Steady(body.in_water), 1.0,
        |v| crate::basis::body::moves(world, bounds, &mut body.pos, v)).below();
    if body.on_ground { body.vel = body.vel.multiply(GROUND_DAMP); }   // @46-63
    // `updateFluidInteraction` runs here in the jar and changes no motion; the caller's world
    // answers `in_water` for the next tick, as `applyGravity` reads it.
    if !FUSE.tick(&mut body.fuse) { return Tick::Running; }            // @66-78
    Tick::Spent { blast: burst(body.explosion_power) }
}

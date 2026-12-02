//! `climb`: the hand a cell has on a body's own motion. A cell answers one row — the surface a
//! body moving over it or through it feels — and the row composes with the body row
//! (`basis::body`): the friction multiplies the horizontal drag the body feels, the speed factor
//! multiplies the velocity it keeps after the move, the jump factor multiplies its launch, a grip
//! clamps the velocity and bumps it, and a cell the body is inside multiplies what survives. The
//! multipliers are the cell's own (the jar's `models.tsv`, read through `Block`) or the method's
//! (named per line below); which cell answers and how a row composes is here. A fluid is not a
//! surface: it picks the body row's water branch (`AffineBody::inertia`, `Medium`), so it has no
//! row of its own.

use crate::basis::body::AffineBody;
use crate::{Block, Inside, Vec3};

/// What a cell does to a body moving over it or through it, as one row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// `Block.getFriction` of the cell the body stands on: the horizontal drag's multiplier.
    pub friction: f32,
    /// `Entity.getBlockSpeedFactor`: the velocity the body keeps after the move.
    pub speed: f32,
    /// `Entity.getBlockJumpFactor`: the launch it gets.
    pub jump: f32,
    /// `LivingEntity.onClimbable`: it holds on.
    pub grip: bool,
    /// `Block.isScaffolding`: a crouch does not stop a fall on it.
    pub scaffold: bool,
    /// `Block.getStuckSpeedMultiplier` / `Block.entityInside`: the delta's multiplier.
    pub keep: Option<Vec3>,
}

impl Surface {
    /// The row of the cells a body meets: `at` is the cell at its position (the speed and jump
    /// factors, the grip and the inside hook), `under` the cell `Entity.getOnPos` answers (the
    /// friction), `below` the cell under its feet (an open trapdoor over a ladder is a climb).
    /// `weaving` is the body's, and widens a web.
    pub fn of(at: &Block, under: &Block, below: &Block, weaving: bool) -> Self {
        Self {
            friction: under.friction,
            speed: crate::basis::body::speed_factor(at, under),
            jump: if at.jump_factor == 1.0 { under.jump_factor } else { at.jump_factor },
            grip: at.climbable || at.open_trapdoor_facing.is_some_and(|f| below.ladder_facing == Some(f)),
            scaffold: at.scaffolding,
            keep: Self::keep_of(at, weaving),
        }
    }

    /// The cell's `getStuckSpeedMultiplier` / `entityInside` row: the one field of the row that reads
    /// the cell a body is *in* and nothing beside it, so the hook a body's box meets
    /// (`Entity.checkInsideBlocks`) asks for it without naming a neighbour.
    #[inline(always)]
    pub fn keep_of(at: &Block, weaving: bool) -> Option<Vec3> {
        at.stuck_multiplier.or(match at.inside {
            Inside::Cobweb => Some(if weaving { Vec3::new(0.5, 0.25, 0.5) } else { Vec3::new(0.25, 0.05f32 as f64, 0.25) }),
            Inside::PowderSnow => Some(Vec3::new(0.9f32 as f64, 1.5, 0.9f32 as f64)),
            Inside::BerryBush { .. } => Some(Vec3::new(0.8f32 as f64, 0.75, 0.8f32 as f64)),
            _ => None,
        })
    }

    /// The body row with the surface's friction in it: its horizontal drag already carries the
    /// block under the body (`modified_friction(friction, attribute) * air_drag`, the product
    /// `friction_drag` forms), so the row drags with friction 1 from here on.
    #[inline(always)]
    pub fn body(&self, body: AffineBody, friction_modifier: f32) -> AffineBody {
        AffineBody { air_drag: crate::math::modified_friction(self.friction, friction_modifier) * body.air_drag, ..body }
    }

    /// `LivingEntity.travelInAir`'s climb: `x` and `z` clamped to 0.15 a side, `y` never below
    /// -0.15, and a crouch stops a fall that is not over scaffolding.
    #[inline(always)]
    pub fn climb(&self, v: &mut Vec3, shift: bool) {
        if !self.grip { return; }
        let c = 0.15f32 as f64;
        (v.x, v.z, v.y) = (v.x.clamp(-c, c), v.z.clamp(-c, c), v.y.max(-c));
        if v.y < 0.0 && !self.scaffold && shift { v.y = 0.0; }
    }

    /// The bump a body pressed into the cell gets: a climb, or leather boots in powder snow.
    #[inline(always)]
    pub fn bump(&self, v: &mut Vec3, pressed: bool, boots_in_powder: bool) {
        if pressed && (self.grip || boots_in_powder) { v.y = 0.2; }
    }

    /// `Entity.move`'s speed step: the cell's factor blended toward 1 by the body's movement
    /// efficiency, on the two horizontal axes it kept.
    #[inline(always)]
    pub fn speed(&self, v: &mut Vec3, movement_efficiency: f32) {
        let factor = (self.speed + movement_efficiency * (1.0f32 - self.speed)) as f64;
        v.x *= factor;
        v.z *= factor;
    }

    /// `LivingEntity.jumpFromGround`'s launch: the strength through the cell's factor, plus the
    /// body's own boost.
    #[inline(always)]
    pub fn jump(&self, strength: f32, boost: f32) -> f32 { strength * 1.0f32 * self.jump + boost }

    /// `Entity.move`'s opening, the half of the hook `makeStuckInBlock` leaves for the *next* tick:
    /// the multiplier a cell wrote onto the body (`stuckSpeedMultiplier`) cuts this move, and the
    /// velocity the body carried is spent with it (`setDeltaMovement(Vec3::ZERO)`).
    #[inline(always)]
    pub fn stuck(&self, wanted: Vec3, v: &mut Vec3) -> Vec3 {
        held(self.keep, wanted, v)
    }
}

/// `Entity.move`'s opening: the multiplier a cell wrote onto the body last tick
/// (`stuckSpeedMultiplier`, from `Entity.makeStuckInBlock`) cuts this move, and the velocity the
/// body carried is spent with it (`setDeltaMovement(Vec3::ZERO)`). `None` is a body no cell held,
/// which is every body outside a web, powder snow and a berry bush.
#[inline(always)]
pub fn held(multiplier: Option<Vec3>, wanted: Vec3, v: &mut Vec3) -> Vec3 {
    match multiplier {
        Some(m) => {
            *v = Vec3::default();
            wanted.multiply(m)
        }
        None => wanted,
    }
}

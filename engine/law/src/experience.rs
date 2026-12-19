//! Experience orbs: `ExperienceOrb`'s body, the ladder its value is cut on, and the four things it
//! can do to a player (be pulled, be merged, be collected, time out).
//!
//! The body is an `AffineBody` row: `getDefaultGravity` `0.03` (`@0-3`), `getAirDrag` `0.98f`
//! (`@0-5`) scaled by the friction of the block below and applied to the whole velocity
//! (`tick @282-328`), the water branch `setUnderwaterMovement` (`x,z × 0.99f`, `y = min(y + 5e-4f,
//! 0.06f)`) replacing gravity rather than following it, the lava override that flings it up by
//! `0.2f`, and the ground rebound `y = -dy * 0.4` when it lands harder than its own gravity
//! (`@331-378`). Gravity is skipped when the box already clashes with the world (`@34-79`).
//!
//! The exit events are its own: a merge (`scanForMerges @0-73`, `canMerge @0-32`, `merge @0-32`), a
//! collection (`playerTouch @0-74`, `takeXpDelay` `2`), and the timeout (`age >= 6000`, `@379-403`).
//!
//! Ported from `META-INF/versions/26.2/server-26.2.jar` with the rig's `javap`.

use crate::basis::body::AffineBody;
use crate::basis::clock::Crossing;
use crate::Vec3;

/// `ExperienceOrb.LIFETIME`: `age >= 6000` discards.
pub const LIFETIME: i32 = 6000;
/// `ExperienceOrb.tick @379-403`: the age, and the lifetime it lands on when it is spent.
pub const AGE: Crossing<i32> = Crossing { step: 1, at: LIFETIME, land: LIFETIME };
/// `ExperienceOrb.ENTITY_SCAN_PERIOD`: `tickCount % 20 == 1` scans for merges.
pub const ENTITY_SCAN_PERIOD: i32 = 20;
/// `ExperienceOrb.MAX_FOLLOW_DIST` — the search radius and the follow term's divisor.
pub const MAX_FOLLOW_DIST: f64 = 8.0;
/// `ExperienceOrb.MAX_FOLLOW_DIST * MAX_FOLLOW_DIST`: the search is repeated past this distance².
pub const MAX_FOLLOW_DIST_SQR: f64 = 64.0;
/// `ExperienceOrb.ORB_MERGE_DISTANCE`.
pub const ORB_MERGE_DISTANCE: f64 = 0.5;
/// `ExperienceOrb.ORB_GROUPS_PER_AREA`, and the same `40` the id test uses (`canMerge @7-16`).
pub const ORB_GROUPS_PER_AREA: i32 = 40;
/// `ExperienceOrb.DEFAULT_HEALTH`.
pub const DEFAULT_HEALTH: i32 = 5;
/// `ExperienceOrb.setUnderwaterMovement @0-39`: `0.99f`, `5.0e-4f`, and the cap `0.06f`, widened.
pub const UNDERWATER_DRAG: f64 = 0.99f32 as f64;
pub const UNDERWATER_RISE: f64 = 5.0e-4f32 as f64;
pub const UNDERWATER_CAP: f64 = 0.06f32 as f64;
/// `ExperienceOrb.tick @99-149`: the lava lift and the `0.2f` the horizontal draws are multiplied in.
pub const LAVA_LIFT: f64 = 0.2f32 as f64;
pub const LAVA_SPREAD: f32 = 0.2;
/// `ExperienceOrb.tick @331-378`: the vertical rebound on a hard landing.
pub const GROUND_BOUNCE: f64 = 0.4;
/// `Player.takeXpDelay`: the two ticks an orb makes a collector wait (`playerTouch @23-25`).
pub const TAKE_XP_DELAY: i32 = 2;

/// `ExperienceOrb`: `getDefaultGravity` `0.03`, `getAirDrag` `0.98f`; the water branch is the scar
/// above, so the row's water column is the `0.99f` that branch multiplies the two flat axes by.
pub const ORB: AffineBody =
    AffineBody { gravity: 0.03, water_gravity: None, air_drag: 0.98, drag_y: 0.98, water_drag: 0.99 };

/// `ExperienceOrb.getExperienceValue`: the ladder an award is cut on, greatest first. The number is
/// the content; the function is `first rung at or below the amount`.
pub const EXPERIENCE_LADDER: [i32; 11] = [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3, 1];

/// `ExperienceOrb.getExperienceValue @0-99`: the first rung at or below the amount, else `1`.
#[inline]
pub fn experience_value(points: i32) -> i32 {
    EXPERIENCE_LADDER.into_iter().find(|&rung| points >= rung).unwrap_or(1)
}

/// `ExperienceOrb.awardWithDirection @0-45`: the award is cut into orbs of the ladder's rungs until
/// nothing is left. `merge` is the world's answer to `tryMergeToExisting` for each piece; a piece
/// that merged into a body already there grows that body's count instead of spawning.
#[inline]
pub fn split_award(points: i32) -> Vec<i32> {
    let mut left = points;
    let mut pieces = Vec::new();
    while left > 0 {
        let value = experience_value(left);
        left -= value;
        pieces.push(value);
    }
    pieces
}

/// One orb, as the jar keeps it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orb {
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: i32,
    pub tick_count: i32,
    pub health: i32,
    pub count: i32,
    pub value: i32,
    pub on_ground: bool,
    pub id: i32,
}

impl Orb {
    /// `ExperienceOrb(level, pos, delta, value)`: the position, the shot, `age` `0`, `health` `5`,
    /// `count` `1`.
    pub fn new(pos: Vec3, vel: Vec3, value: i32, id: i32) -> Self {
        Self { pos, vel, age: 0, tick_count: 0, health: DEFAULT_HEALTH, count: 1, value, on_ground: false, id }
    }

    #[inline]
    pub fn aabb(&self) -> crate::Aabb {
        crate::Aabb::from_bottom(self.pos, 0.5, 0.5)
    }
}


/// The player an orb follows, as the follow term reads it: its position and its eye height.
#[derive(Clone, Copy, Debug)]
pub struct Follow {
    pub pos: Vec3,
    pub eye_height: f32,
}

/// What one tick leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Running,
    /// `age >= 6000`.
    Despawn,
}

/// `ExperienceOrb.tick @152-166`: a merge scan runs on the ticks where `tickCount % 20 == 1` — the
/// clock's phase read, asked one tick back.
#[inline]
pub fn scan_due(tick_count: i32) -> bool {
    crate::basis::clock::in_phase(tick_count - 1, ENTITY_SCAN_PERIOD)
}

/// `ExperienceOrb.canMerge @0-32`: not removed, the same id class (`(other.id - own.id) % 40 == 0`),
/// and the same value.
#[inline]
pub fn can_merge(own_id: i32, own_value: i32, other_id: i32, other_value: i32, other_removed: bool) -> bool {
    !other_removed && (other_id - own_id) % ORB_GROUPS_PER_AREA == 0 && other_value == own_value
}

/// `ExperienceOrb.merge @0-32`: the counts add, the ages take the younger, the other body is gone.
#[inline]
pub fn merge(count: i32, age: i32, other_count: i32, other_age: i32) -> (i32, i32) {
    (count + other_count, age.min(other_age))
}

/// `ExperienceOrb.playerTouch @16-74`: a collector with its `takeXpDelay` run down takes one orb of
/// the stack and starts the delay again; the stack is gone when its count reaches zero.
#[inline]
pub fn collects(take_xp_delay: i32) -> bool {
    take_xp_delay == 0
}

/// The stack after one collection: `(count, discard)`.
#[inline]
pub fn collected(count: i32) -> (i32, bool) {
    let left = count - 1;
    (left, left == 0)
}

/// `ExperienceOrb.followNearbyPlayer @75-190`: the pull toward the player's centre
/// (`y + eyeHeight / 2`), `1 - dist/8` squared, times `0.1`, added to the velocity. Returned rather
/// than written so the row is a function of the two positions.
#[inline]
pub fn follow_pull(orb: Vec3, player: Follow) -> Vec3 {
    let to = Vec3::new(
        player.pos.x - orb.x,
        player.pos.y + (player.eye_height as f64) / 2.0 - orb.y,
        player.pos.z - orb.z,
    );
    let dist = to.length_sqr().sqrt();
    let d = 1.0 - dist / MAX_FOLLOW_DIST;
    to.normalize().scale(d * d * 0.1)
}

/// `ExperienceOrb.tick @0-403`, one server tick. `in_water` is the caller's `isEyeInFluid(WATER)`
/// and `in_lava` its fluid state at the orb's own cell — both are world queries the jar makes with
/// the level in hand, and the level is here, so only the two fluids cross the boundary. `draws` are
/// the four `nextFloat`s the lava branch reads (`@101-148`), in jar order, read only in lava.
pub fn tick(
    world: &impl crate::World,
    orb: &mut Orb,
    in_water: bool,
    in_lava: bool,
    follow: Option<Follow>,
    draws: [f64; 4],
) -> Exit {
    orb.tick_count += 1;
    let bounds = orb.aabb();
    let clash = !world.no_collision(bounds, crate::CollisionContext::empty(bounds.min.y)); // `!Level.noCollision(bb)`, before the move
    if in_water {
        // `ExperienceOrb.setUnderwaterMovement @0-39`: the two flat axes drag 0.99f widened, and y is
        // Math.min(y + 5.000000237487257E-4d, 0.05999999865889549d) — add-then-cap, no guard, no
        // gravity. `ItemEntity.setFluidMovement` is a different jar method (a guard-add with no cap,
        // ported in `items.rs`); the two copies each match their own method and must not be merged
        // onto each other.
        orb.vel.x *= UNDERWATER_DRAG;
        orb.vel.z *= UNDERWATER_DRAG;
        orb.vel.y = (orb.vel.y + UNDERWATER_RISE).min(UNDERWATER_CAP);   // Math.min, no guard
    } else if !clash {
        ORB.gravity(&mut orb.vel, false);                       // applyGravity, skipped when it clashes
    }
    if in_lava {
        let flat = |a: f64, b: f64| ((a - b) as f32 * LAVA_SPREAD) as f64;
        orb.vel = Vec3::new(flat(draws[0], draws[1]), LAVA_LIFT, flat(draws[2], draws[3]));
    }
    if let Some(player) = follow {
        orb.vel = orb.vel.plus(follow_pull(orb.pos, player));
    }
    let vertical = orb.vel.y;                                   // `d0 = getDeltaMovement().y`, @259-266
    orb.on_ground = crate::basis::body::moves(world, bounds, &mut orb.pos, &mut orb.vel).below();
    // `getBlockPosBelowThatAffectsMyMovement` is the cell half a block and a hair under the feet.
    let friction = world.block(crate::basis::body::below_cell(orb.pos)).friction;
    orb.vel = orb.vel.scale(ORB.whole_drag(orb.on_ground, friction));
    if orb.on_ground && vertical < -ORB.gravity {
        orb.vel = Vec3::new(orb.vel.x, -vertical * GROUND_BOUNCE, orb.vel.z);
    }
    if AGE.tick(&mut orb.age) { Exit::Despawn } else { Exit::Running }
}

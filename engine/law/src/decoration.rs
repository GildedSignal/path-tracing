//! Decorations: the item frame and the armour stand — two bodies that never move on their own.
//!
//! Both are placed against a face, keep a fixed box for their whole life, and are answered by a
//! verb the bot has: the frame is rotated a step at a time and read by a comparator; the stand is
//! dressed and undressed. What the port lacked was their numbers, and they are here.
//!
//! - `ItemFrame`: `DEPTH` `0.0625f` on the facing axis and `0.75f` on the other two
//!   (`createBoundingBox @160-230`), `NUM_ROTATIONS` `8` (`setRotation @0-42`), the comparator's
//!   `rotation % 8 + 1` and `0` when nothing is framed (`getAnalogOutput @0-21`), and the
//!   `survives` predicate (`@0-78`: `fixed`, no collision at the pop box, a solid or diode support
//!   behind, and `canCoexist`).
//! - `ArmorStand`: `EntityTypes.ARMOR_STAND` `sized(0.5f, 1.975f)` with `eyeHeight(1.7775f)`, the
//!   small body as `dimensions.scale(0.5f)` (`static {} @98-116`), the marker as `fixed(0,0)`, and
//!   `ArmorStandItem.useOn @163-186`'s aim snapped to eight steps:
//!   `floor((wrapDegrees(yaw - 180) + 22.5) / 45) * 45`.
//!
//! The stand's poses are rendering and stay out: no pose changes its box, and this law only says
//! where a body is. Ported from `META-INF/versions/26.2/server-26.2.jar` with the rig's `javap`.

use crate::neighbor::Direction;
use crate::{math, Aabb, Axis, Vec3};

// ---------------------------------------------------------------- item frames

/// `ItemFrame.DEPTH`.
pub const FRAME_DEPTH: f32 = 0.0625;
/// `ItemFrame.WIDTH` and `ItemFrame.HEIGHT`.
pub const FRAME_SIDE: f32 = 0.75;
/// `ItemFrame.NUM_ROTATIONS`.
pub const FRAME_ROTATIONS: i32 = 8;
/// `HangingEntity`: the frame hangs one step along its own facing from the cell's centre.
pub const FRAME_BACKING: f64 = -0.46875;

/// `Vec3.relative(Direction, double)` (`Vec3 @0-12`): one step of `d` along a face's normal.
#[inline]
pub fn relative(pos: Vec3, facing: Direction, d: f64) -> Vec3 {
    pos.plus(facing.vector(d))
}

/// `AABB.ofSize(Vec3, double, double, double)`: the box of each size around a centre, in the jar's
/// own operation order (`c - s / 2`, `c + s / 2` per axis).
#[inline]
pub fn of_size(centre: Vec3, sx: f64, sy: f64, sz: f64) -> Aabb {
    Aabb::ordered(
        centre.x - sx / 2.0,
        centre.y - sy / 2.0,
        centre.z - sz / 2.0,
        centre.x + sx / 2.0,
        centre.y + sy / 2.0,
        centre.z + sz / 2.0,
    )
}

/// `ItemFrame.createBoundingBox @0-115`: `AABB.ofSize(centre.relative(dir, -0.46875), sx, sy, sz)`
/// with `0.0625` on the facing axis and `0.75` on the other two; the `1.0` sizes are the pop box a
/// glow frame asks for, which is the same rule at `1.0f`.
pub fn frame_box(centre: Vec3, facing: Direction, side: f32) -> Aabb {
    let back = relative(centre, facing, FRAME_BACKING);
    let (thin, wide) = (FRAME_DEPTH as f64, side as f64);
    let (sx, sy, sz) = match facing.axis() {
        Axis::X => (thin, wide, wide),
        Axis::Y => (wide, thin, wide),
        Axis::Z => (wide, wide, thin),
    };
    of_size(back, sx, sy, sz)
}

/// `ItemFrame.setRotation @0-16`: the step is held modulo eight, in either direction.
#[inline]
pub const fn frame_rotation(step: i32) -> i32 {
    step.rem_euclid(FRAME_ROTATIONS)
}

/// `ItemFrame.getAnalogOutput @0-21`: nothing framed reads `0`; a framed item reads the step plus
/// one, so the eight steps are the comparator's `1..=8`.
#[inline]
pub const fn frame_signal(item_empty: bool, step: i32) -> i32 {
    if item_empty { 0 } else { frame_rotation(step) % FRAME_ROTATIONS + 1 }
}

/// `ItemFrame.survives @0-78`: a fixed frame always survives; otherwise the pop box must be free,
/// the cell behind must be solid (or, for a horizontal frame, a diode), and the frame must be able
/// to coexist with what else stands on that cell.
#[inline]
pub fn frame_survives(fixed: bool, pop_box_free: bool, support_solid: bool, support_diode: bool, horizontal: bool, can_coexist: bool) -> bool {
    if fixed { return true; }
    pop_box_free && (support_solid || (horizontal && support_diode)) && can_coexist
}

// ---------------------------------------------------------------- armour stands

/// `EntityTypes.ARMOR_STAND`: `sized(0.5f, 1.975f)`, `eyeHeight(1.7775f)`.
pub const STAND_WIDTH: f32 = 0.5;
pub const STAND_HEIGHT: f32 = 1.975;
pub const STAND_EYE_HEIGHT: f32 = 1.7775;
/// `ArmorStand.BABY_DIMENSIONS`: the whole box × `0.5f` with `eyeHeight(0.9875f)`.
pub const STAND_SMALL_SCALE: f32 = 0.5;
pub const STAND_SMALL_EYE_HEIGHT: f32 = 0.9875;
/// `ArmorStandItem.useOn @167-186`: the aim is turned by 180 first, then rounded to `45`.
pub const STAND_AIM_TURN: f32 = 180.0;
pub const STAND_AIM_STEP: f32 = 45.0;
pub const STAND_AIM_HALF_STEP: f32 = 22.5;
/// `ArmorStand.CLIENT_FLAG_MARKER`: a marker has `fixed(0, 0)` — no box at all.
pub const STAND_MARKER_WIDTH: f32 = 0.0;
pub const STAND_MARKER_HEIGHT: f32 = 0.0;

/// The box a stand keeps, from the three flags `ArmorStand.getDefaultDimensions @0-25` reads.
pub fn stand_size(marker: bool, small: bool) -> (f32, f32, f32) {
    if marker {
        return (STAND_MARKER_WIDTH, STAND_MARKER_HEIGHT, 0.0);
    }
    if small {
        return (STAND_WIDTH * STAND_SMALL_SCALE, STAND_HEIGHT * STAND_SMALL_SCALE, STAND_SMALL_EYE_HEIGHT);
    }
    (STAND_WIDTH, STAND_HEIGHT, STAND_EYE_HEIGHT)
}

/// `ArmorStandItem.useOn @163-186`: `floor((Mth.wrapDegrees(yaw - 180.0f) + 22.5f) / 45.0f) * 45.0f`,
/// all in `f32`. The placement is the aim's, not the player's: a stand cannot stand at 7 degrees.
#[inline]
pub fn stand_yaw(yaw: f32) -> f32 {
    math::floor_f32((math::wrap_degrees(yaw - STAND_AIM_TURN) + STAND_AIM_HALF_STEP) / STAND_AIM_STEP) as f32
        * STAND_AIM_STEP
}

/// `ArmorStandItem.useOn @77-105`: the item is only spent when the box at the clicked cell's bottom
/// centre is free of collisions and holds no entity. Returned as the answer, not a verdict.
#[inline]
pub const fn stand_placement_gate(no_collision: bool, no_entities: bool) -> bool {
    no_collision && no_entities
}

/// The box a stand occupies: `EntityDimensions.makeBoundingBox` at the cell's bottom centre.
#[inline]
pub fn stand_box(pos: Vec3, marker: bool, small: bool) -> Aabb {
    let (w, h, _) = stand_size(marker, small);
    Aabb::from_bottom(pos, w, h)
}

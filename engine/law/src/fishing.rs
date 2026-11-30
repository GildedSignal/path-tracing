//! The fishing bobber: `FishingHook`'s body, the four draws its bite clock spends, and the reel.
//!
//! The cast is already a row in `projectiles` (`FishingHook.<init> @16-245`); what was missing is
//! what happens after it. The body (`FishingHook.tick @590-704`) is an `AffineBody` row with no
//! friction and one uniform drag: gravity `-0.03` while it is neither in water, on the ground nor
//! holding an entity, the move, and the whole velocity scaled by `0.92` — and while the hook is
//! still `FLYING`, a ground or horizontal collision zeroes the velocity outright.
//!
//! The clock (`catchingFish @0-899`) spends, in order: two `nextFloat`s for the rain and sky
//! nudges, then `timeUntilLured = nextInt(100, 600) - lureSpeed`, then `timeUntilHooked =
//! nextInt(20, 80)`, then `nibble = nextInt(20, 40)`, and an angle `nextFloat(0, 360)`.
//!
//! NOT ported, and named so it is not mistaken for covered: the loot roll (`BuiltInLootTables.
//! FISHING`) and the `openWater` area scan (`getOpenWaterTypeForArea`, a five-by-five-by-five box
//! test). Both need a loot table and a world scan of their own; the bobber's *motion* and its four
//! timers do not. Ported from `META-INF/versions/26.2/server-26.2.jar` with the rig's `javap`.

use crate::basis::body::AffineBody;
use crate::Vec3;

/// `FishingHook.MAX_OUT_OF_WATER_TIME`.
pub const MAX_OUT_OF_WATER_TIME: i32 = 10;
/// `FishingHook.tick @681-697`: the one drag of the bobber, on all three axes, in every medium.
pub const HOOK_DRAG: f64 = 0.92;
/// `FishingHook.tick @615-628`: the sink, applied only while it is free.
pub const HOOK_GRAVITY: f64 = 0.03;
/// `FishingHook.catchingFish @443-446`: `timeUntilLured` is `nextInt(100, 600)`.
pub const LURE_MIN: i32 = 100;
pub const LURE_MAX: i32 = 600;
/// `FishingHook.catchingFish @435-438`: `timeUntilHooked` is `nextInt(20, 80)`.
pub const HOOK_MIN: i32 = 20;
pub const HOOK_MAX: i32 = 80;
/// `FishingHook.catchingFish @274-277`: `nibble` is `nextInt(20, 40)`.
pub const NIBBLE_MIN: i32 = 20;
pub const NIBBLE_MAX: i32 = 40;
/// `FishingHook.catchingFish @837-849`: the swim angle is `nextFloat(0.0f, 360.0f)`.
pub const FISH_ANGLE_MAX: f32 = 360.0;
/// `FishingHook.catchingFish @16-75`: rain adds one when its draw is under `0.25f`, and a roof
/// takes one when its draw is under `0.5f`.
pub const RAIN_ODDS: f32 = 0.25;
pub const SKY_ODDS: f32 = 0.5;

/// `FishingHook`: `getDefaultGravity` is `Entity`'s column here because the hook is not a living
/// body; the `-0.03` is its own line and the drag is `0.92`, not the `0.98f` of a free item.
pub const HOOK: AffineBody =
    AffineBody { gravity: HOOK_GRAVITY, water_gravity: None, air_drag: 0.92, drag_y: 0.92, water_drag: 0.92 };

/// `FishingHook$FishHookState`: the two states whose difference the body's stop rule reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Flying,
    Hooked,
}

/// One bobber.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hook {
    pub pos: Vec3,
    pub vel: Vec3,
    pub state: State,
    pub out_of_water_time: i32,
    pub on_ground: bool,
    pub in_water: bool,
    /// `hookedIn != null`: a hooked body stops the sink and the flying stop.
    pub holds_entity: bool,
}

impl Hook {
    /// `FishingHook(level, player, luck, lureSpeed)` leaves the state `FLYING` and the counters at
    /// zero; the cast's velocity is `projectiles::fishing_cast`.
    pub fn new(pos: Vec3, vel: Vec3) -> Self {
        Self { pos, vel, state: State::Flying, out_of_water_time: 0, on_ground: false, in_water: false, holds_entity: false }
    }

    #[inline]
    pub fn aabb(&self) -> crate::Aabb {
        crate::Aabb::from_bottom(self.pos, 0.25, 0.25)
    }
}

/// `FishingHook.tick @590-704`, one server tick, with the world in hand for the move.
pub fn tick(world: &impl crate::World, hook: &mut Hook) {
    if hook.in_water {
        hook.out_of_water_time = (hook.out_of_water_time - 1).max(0);
    } else {
        hook.out_of_water_time = out_of_water_time_after(hook.out_of_water_time);
    }
    if !hook.in_water && !hook.on_ground && !hook.holds_entity {
        HOOK.gravity(&mut hook.vel, false);                       // `add(0, -0.03, 0)` @615-628
    }
    let bounds = hook.aabb();
    let moved = crate::basis::sweep::moved(world, bounds, crate::CollisionContext::empty(bounds.min.y), hook.vel);
    let settled = crate::basis::body::settle(&mut hook.pos, &mut hook.vel, moved);
    hook.on_ground = settled.below();
    if hook.state == State::Flying && (hook.on_ground || settled.horizontal()) {
        hook.vel = Vec3::default();                               // @650-679
    }
    hook.vel = hook.vel.scale(HOOK_DRAG);                          // @681-697
}

/// `Math.min(10, outOfWaterTime + 1)`: the dry counter, clamped where the jar clamps it.
#[inline]
pub fn out_of_water_time_after(before: i32) -> i32 {
    (before + 1).min(MAX_OUT_OF_WATER_TIME)
}

/// `FishingHook.catchingFish @16-75`: the lure's two `nextFloat` draws. Returns `speed`, the number
/// the hook timer is stepped by: one for each draw that lands.
#[inline]
pub fn lure_speed(draw_rain: f32, raining: bool, draw_sky: f32, can_see_sky: bool) -> i32 {
    let mut speed = 1;
    if draw_rain < RAIN_ODDS && raining {
        speed += 1;
    }
    if draw_sky < SKY_ODDS && !can_see_sky {
        speed -= 1;
    }
    speed
}

/// `timeUntilLured = Mth.nextInt(random, 100, 600) - lureSpeed`: `draw` is the `nextInt` value.
#[inline]
pub fn next_lured(draw: i32, lure_speed: i32) -> i32 {
    debug_assert!((LURE_MIN..LURE_MAX).contains(&draw), "a nextInt(100, 600) draw is inside its range");
    draw - lure_speed
}

/// `timeUntilHooked = Mth.nextInt(random, 20, 80)`.
#[inline]
pub fn next_hooked(draw: i32) -> i32 {
    debug_assert!((HOOK_MIN..HOOK_MAX).contains(&draw), "a nextInt(20, 80) draw is inside its range");
    draw
}

/// `nibble = Mth.nextInt(random, 20, 40)`.
#[inline]
pub fn next_nibble(draw: i32) -> i32 {
    debug_assert!((NIBBLE_MIN..NIBBLE_MAX).contains(&draw), "a nextInt(20, 40) draw is inside its range");
    draw
}

/// `fishAngle = Mth.nextFloat(random, 0.0f, 360.0f)`: `Mth.nextFloat` is
/// `min + draw * (max - min)` in `f32`.
#[inline]
pub fn fish_angle(draw: f32) -> f32 {
    0.0f32 + draw * (FISH_ANGLE_MAX - 0.0f32)
}

/// `FishingHook.retrieve @0-100`: the reel puts the owner's aim on the hook and pulls it back at
/// the cast's own speed — one row, `projectiles::fishing_cast`'s inverse. The pull's magnitude is
/// `0.1 * (owner - hook)` (`pullEntity @10-47`), which `projectiles::fishing_pull_impulse` already
/// states; what the reel adds is that the *mark* is the owner's eye.
#[inline]
pub fn reel_marks(owner_eye: Vec3, hook: Vec3) -> Vec3 {
    owner_eye.minus(hook)
}

/// `FishingHook.shouldStopFishing @0-59`: the rod must still be in one of the owner's hands and the
/// owner must still be able to interact with the level.
#[inline]
pub const fn stops(holds_rod: bool, can_interact: bool) -> bool {
    !can_interact || !holds_rod
}

/// `Mth.nextFloat`'s arithmetic as the jar writes it, named for the row that reads it.
#[inline]
pub fn next_float(draw: f32, min: f32, max: f32) -> f32 {
    min + draw * (max - min)
}


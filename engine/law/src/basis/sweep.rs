//! `sweep`: an AABB moved through a box set axis by axis in Java's order (`Shapes.collide`,
//! `Entity.collideWithShapes`). Step-up is the same sweep with the box lifted to each
//! candidate height (`Entity.collide`, `collectCandidateStepUpHeights`). Contact flags
//! come out per axis (free, clamped at a plane, held under `1e-7`); they observe the
//! recurrence and never change it.

use crate::shapes::{ShapeView, SharedCollider};
use crate::{Aabb, Axis, CollisionContext, Vec3, VoxelShape, World};

/// The behavioural deltas the releases made to the pearl's landing, a body's move and the portal's
/// exit, one flag each, all off on 26.2. `oracles/nature` plays 26.2 today, so [`BUILD_DELTA`] —
/// the jar table's release — keeps every 26.2 verdict; the witness tests drive other releases by hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Delta {
    /// `ThrownEnderpearl.onHit`'s other-owner arm: 26.2's landing `TeleportTransition` carries the
    /// owner's own `getDeltaMovement()` with no relatives, so a non-player owner keeps its velocity;
    /// 26.3 carries `Vec3.ZERO`, so it is zeroed. The server-player arm zeroes in both releases — its
    /// known movement is `lastKnownClientMovement` — and never reads this flag.
    pub momentum_reset: bool,
    /// `Entity.restituteMovementAfterCollisions`: the vertical bounce is refused at one gravity as
    /// well as under it (`-movement.y <= gravity`, was `<`).
    pub bounce_at_gravity: bool,
    /// `Entity.collide`: `getEntityCollisions` also grows the entity box by `maxUpStep` straight up.
    pub entity_sweep_up_step: bool,
    /// `LivingEntity.isPushable`: false outside an entity-ticking chunk unless always ticking.
    pub pushable_ticks_chunk: bool,
    /// `NetherPortalBlock.getExitPortal`: the spectator test now precedes the build, so a spectator
    /// with no existing exit POI creates nothing (26.2 built one for both modes).
    pub spectator_portal_refused: bool,
}

/// A flag in [`Delta`] a scar row gates, one per field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    MomentumReset,
    BounceAtGravity,
    EntitySweepUpStep,
    PushableTicksChunk,
    SpectatorPortalRefused,
}

/// One scar: a jar method whose control flow changed, and the `DataVersion` since which the jar
/// plays the new control flow. A release adds a row to [`SCARS`] and nowhere else; no other file
/// compares a data version.
pub struct Scar {
    /// The [`Delta`] flag this row gates.
    pub flag: Flag,
    /// The `DataVersion` since which the jar plays the changed control flow.
    pub since: i32,
    /// The method whose control flow changed, and what changed in it.
    pub method: &'static str,
}

/// The scar table: every behavioural delta, with the release that introduced it. 26.2 (DataVersion
/// 4903, the table [`crate::basis::cell::DATA_VERSION`] reads) plays every row off; each row so far
/// starts at 26.3 (5023). [`Delta::at`] is `v >= since` per row.
pub const SCARS: &[Scar] = &[
    Scar { flag: Flag::MomentumReset, since: 5023, method: "ThrownEnderpearl.onHit: the other-owner arm carries Vec3.ZERO instead of the owner's getDeltaMovement()" },
    Scar { flag: Flag::BounceAtGravity, since: 5023, method: "Entity.restituteMovementAfterCollisions: the bounce is refused at one gravity too (-movement.y <= gravity, was <)" },
    Scar { flag: Flag::EntitySweepUpStep, since: 5023, method: "Entity.collide: getEntityCollisions also grows the entity box by maxUpStep straight up" },
    Scar { flag: Flag::PushableTicksChunk, since: 5023, method: "LivingEntity.isPushable: false outside an entity-ticking chunk unless always ticking" },
    Scar { flag: Flag::SpectatorPortalRefused, since: 5023, method: "NetherPortalBlock.getExitPortal: the spectator test precedes the build, so a spectator with no existing POI creates nothing" },
];

/// The `since` of a flag's row in [`SCARS`]; a flag with no row fails the build.
const fn since(flag: Flag) -> i32 {
    let mut i = 0;
    while i < SCARS.len() {
        if SCARS[i].flag as u8 == flag as u8 { return SCARS[i].since; }
        i += 1;
    }
    panic!("scar table has no row for a Delta flag")
}

impl Delta {
    /// The deltas a jar's `DataVersion` plays: each flag is `v >= since` of its row in [`SCARS`].
    pub const fn at(data_version: i32) -> Self {
        Self {
            momentum_reset: data_version >= since(Flag::MomentumReset),
            bounce_at_gravity: data_version >= since(Flag::BounceAtGravity),
            entity_sweep_up_step: data_version >= since(Flag::EntitySweepUpStep),
            pushable_ticks_chunk: data_version >= since(Flag::PushableTicksChunk),
            spectator_portal_refused: data_version >= since(Flag::SpectatorPortalRefused),
        }
    }

    /// `Entity.restituteMovementAfterCollisions`'s floor, the gate [`crate::basis::body::travel`] reads
    /// before handing `restitute` a vertical bounce: the fall is under one gravity on 26.2, at most one
    /// on 26.3. The player's arm spells the same compare inline and is inert either way — `travelInAir`
    /// drags 0.98 after gravity, so a resting player falls `0.0784` and never meets the boundary.
    #[inline]
    pub fn refuses_bounce(self, fall: f64, gravity: f64) -> bool {
        if self.bounce_at_gravity { fall <= gravity } else { fall < gravity }
    }
}

/// The deltas this build's jar table plays: all off while the table is 26.2.
pub const BUILD_DELTA: Delta = Delta::at(crate::basis::cell::DATA_VERSION);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome { Free, Clamp { plane: f64 }, Hold { plane: Option<f64>, remainder: f64 } }
impl Outcome {
    pub fn kind(self) -> u8 { match self { Self::Free => 0, Self::Clamp { .. } => 1, Self::Hold { .. } => 2 } }
    pub fn plane(self) -> Option<f64> { match self { Self::Free => None, Self::Clamp { plane } => Some(plane), Self::Hold { plane, .. } => plane } }
}

#[derive(Clone, Copy, Debug)]
pub struct AxisContact { pub axis: Axis, pub bounds: Aabb, pub body: Aabb, pub wanted: f64, pub moved: f64, pub outcome: Outcome }

#[derive(Clone, Copy, Debug)]
pub(crate) struct Pass { pub moved: Vec3, pub axes: [AxisContact; 3] }
impl Pass {
    pub(crate) fn free(bounds: Aabb, body: Aabb, wanted: Vec3) -> Self {
        Self { moved: wanted, axes: [Axis::X, Axis::Y, Axis::Z].map(|axis| AxisContact { axis, bounds, body, wanted: wanted.get(axis), moved: wanted.get(axis), outcome: Outcome::Free }) }
    }
    fn report(&self, world: &impl World) {
        for axis in axis_order(Vec3::new(self.axes[0].wanted, self.axes[1].wanted, self.axes[2].wanted)) { world.observe_axis_contact(self.axes[axis as usize]); }
    }
}

/// `Direction.axisStepOrder`: Y first, then the larger horizontal component.
pub fn axis_order(v: Vec3) -> [Axis; 3] {
    if v.x.abs() < v.z.abs() || (cfg!(feature = "mutant-axis-tie") && v.x.abs() == v.z.abs()) { [Axis::Y, Axis::Z, Axis::X] } else { [Axis::Y, Axis::X, Axis::Z] }
}

/// A box set, visited in its fixed order; false when the visitor stopped.
trait Boxes { fn each(&self, f: impl FnMut(ShapeView<'_>) -> bool) -> bool; }
impl Boxes for [VoxelShape] { fn each(&self, mut f: impl FnMut(ShapeView<'_>) -> bool) -> bool { self.iter().all(|s| f(s.view())) } }
impl Boxes for [SharedCollider] { fn each(&self, mut f: impl FnMut(ShapeView<'_>) -> bool) -> bool { self.iter().all(|s| f(s.view())) } }
struct InWorld<'a, W>(&'a W, Aabb, CollisionContext);
impl<W: World> Boxes for InWorld<'_, W> { fn each(&self, f: impl FnMut(ShapeView<'_>) -> bool) -> bool { self.0.visit_collisions(self.1, self.2, f) } }

struct InlineColliders {
    buf: [std::mem::MaybeUninit<SharedCollider>; 32],
    len: usize,
}
impl InlineColliders {
    #[inline(always)]
    fn new() -> Self {
        Self { buf: [const { std::mem::MaybeUninit::uninit() }; 32], len: 0 }
    }
    #[inline(always)]
    fn push(&mut self, c: SharedCollider) -> bool {
        if self.len == self.buf.len() { return false; }
        self.buf[self.len].write(c);
        self.len += 1;
        true
    }
    #[inline(always)]
    fn as_slice(&self) -> &[SharedCollider] {
        // SAFETY: `0..self.len` are initialized by `push`.
        unsafe { std::slice::from_raw_parts(self.buf.as_ptr().cast(), self.len) }
    }
}
impl Drop for InlineColliders {
    #[inline(always)]
    fn drop(&mut self) {
        for slot in &mut self.buf[..self.len] {
            // SAFETY: `0..self.len` were initialized by `push`.
            unsafe { slot.assume_init_drop(); }
        }
    }
}

/// The kernel: `b` moved by `wanted` through a non-empty box set, Y then the larger
/// horizontal axis; each axis stops at the first box that holds it under `1e-7`.
#[inline(always)]
fn axes(boxes: &(impl Boxes + ?Sized), bounds: Aabb, b: Aabb, wanted: Vec3) -> Pass {
    let mut report = Pass::free(bounds, b, wanted);
    let mut result = Vec3::default();
    for axis in axis_order(wanted) {
        let mut d = wanted.get(axis);
        if d == 0.0 { continue; }
        let moved = b.moved(result);
        let r = &mut report.axes[axis as usize];
        boxes.each(|shape| {
            if d.abs() < 1.0e-7 { r.outcome = Outcome::Hold { plane: r.outcome.plane(), remainder: d }; d = 0.0; return false; }
            d = shape.collide_report(axis, moved, d, &mut r.outcome);
            true
        });
        result = result.with(axis, d);
        r.body = moved;
        r.moved = d;
    }
    report.moved = result;
    report
}

/// `Entity.collideWithShapes` over an owned box set.
pub fn shapes(wanted: Vec3, b: Aabb, shapes: &[VoxelShape]) -> Vec3 {
    if shapes.is_empty() { wanted } else { axes(shapes, b, b, wanted).moved }
}

/// `Entity.collideWithShapes` over the world's colliders in `bounds`: up to 32 are held inline, and
/// past that the world is streamed again per axis, in the same order. An empty box set is the same
/// sweep with nothing to clip against, so it takes no branch of its own.
#[inline]
pub(crate) fn world(world: &impl World, bounds: Aabb, context: CollisionContext, wanted: Vec3, b: Aabb) -> Pass {
    let mut inline = InlineColliders::new();
    let complete = world.visit_collisions(bounds, context, |shape| inline.push(shape.shared()));
    if complete { axes(inline.as_slice(), bounds, b, wanted) }
    else { axes(&InWorld(world, bounds, context), bounds, b, wanted) }
}

/// `Entity.collide`: the sweep, then, when it stopped a horizontal axis on or onto the
/// ground and `step > 0`, the same sweep from each candidate height (the box set's
/// Y planes within `step`, ascending), kept when it goes further horizontally.
#[inline]
pub fn collide(world: &impl World, b: Aabb, context: CollisionContext, v: Vec3, on_ground: impl FnOnce() -> bool, step: f32) -> Vec3 {
    let report = if v.length_sqr() == 0.0 { Pass::free(b, b, v) } else { self::world(world, b.expand(v), context, v, b) };
    let result = report.moved;
    let landed = v.y != result.y && v.y < 0.0;
    if step > 0.0 && (landed || on_ground()) && (v.x != result.x || v.z != result.z) {
        let base = if landed { b.moved(Vec3::new(0.0, result.y, 0.0)) } else { b };
        let mut bounds = base.expand(Vec3::new(v.x, step as f64, v.z));
        if !landed { bounds = bounds.expand(Vec3::new(0.0, -1.0e-5f32 as f64, 0.0)); }
        let previous_y = result.y as f32;
        let mut last: Option<f32> = None;
        loop {
            let mut next: Option<f32> = None;
            world.visit_collisions(bounds, context, |shape| {
                for i in 0..shape.shape.coords[1].len() {
                    let candidate = (shape.coord(1, i) - base.min.y) as f32;
                    if candidate < 0.0 || candidate == previous_y { continue; }
                    if candidate > step { break; }
                    if last.is_some_and(|v| candidate == v || candidate.total_cmp(&v).is_le()) { continue; }
                    if next.is_none_or(|v| candidate.total_cmp(&v).is_lt()) { next = Some(candidate); }
                }
                true
            });
            let Some(candidate) = next else { break };
            last = Some(candidate);
            let stepped = self::world(world, bounds, context, Vec3::new(v.x, candidate as f64, v.z), base);
            if stepped.moved.horizontal_sqr() > result.horizontal_sqr() {
                stepped.report(world);
                return stepped.moved.minus(Vec3::new(0.0, b.min.y - base.min.y, 0.0));
            }
        }
    }
    report.report(world);
    result
}

/// `Entity.collide` for a body without step-up, unobserved: what `v` moves `b` by.
#[inline]
pub fn moved(world: &impl World, b: Aabb, context: CollisionContext, v: Vec3) -> Vec3 {
    if v.length_sqr() == 0.0 { v } else { self::world(world, b.expand(v), context, v, b).moved }
}

/// `Entity.collide`'s two box sets: the blocks the world reports under `bounds.expand(movement)`, and
/// the entities `getEntityCollisions` gathers under that same box — which from 26.3 also grows by
/// `maxUpStep` straight up (`AABB.expandTowards(0, (double) maxUpStep(), 0)`), so a step-up sweep
/// meets an entity standing on the step the 26.2 gather never saw. The block sweep is untouched.
#[inline]
pub fn entity_query(bounds: Aabb, movement: Vec3, max_up_step: f32, delta: Delta) -> Aabb {
    let box_ = bounds.expand(movement);
    if delta.entity_sweep_up_step { box_.expand(Vec3::new(0.0, max_up_step as f64, 0.0)) } else { box_ }
}

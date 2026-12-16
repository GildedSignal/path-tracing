//! Nether-portal creation bounds, destination scaling/clamping, transit geometry,
//! and cooldown handling (Mojang 26.2 `PortalForcer`, `NetherPortalBlock`, `PortalShape`,
//! `PositionMoveRotation`, `Entity.handlePortal`).

use std::sync::OnceLock;
use crate::basis::cell::{BlockId, StateId, WorldMut};
use crate::basis::clock::{self, COOLDOWN};
use crate::basis::ray::cells_in;
use crate::neighbor::Direction;
use crate::{math, Vec3};

pub type BlockPos = [i32; 3];

/// `WorldBorder.clampToBounds` horizontal epsilon (`1.0E-5f` as `double`).
pub const BORDER_CLAMP_EPS: f64 = 9.999999747378752e-6;

/// Nether/Overworld default horizontal border extent for portal clamping.
pub const DEFAULT_WORLD_BORDER_RADIUS: f64 = 29_999_984.0;

/// `Entity.getDimensionChangingDelay @19-22` (plain entity with no `ServerPlayer` passenger).
pub const PORTAL_COOLDOWN_ENTITY: i32 = 300;
/// `Player.getDimensionChangingDelay @0-2` (also inherited by `ServerPlayer`).
pub const PORTAL_COOLDOWN_PLAYER: i32 = 10;
/// `VehicleEntity.getDimensionChangingDelay @0-2`.
pub const PORTAL_COOLDOWN_VEHICLE: i32 = 10;
/// `GameRules.PLAYERS_NETHER_PORTAL_DEFAULT_DELAY` (80; post-increment triggers on 81st inside tick).
pub const NETHER_PORTAL_DEFAULT_DELAY_TICKS: i32 = 80;

// A level's bounds are the level's: `WorldMut::dims` and `WorldMut::border` answer them for every
// rule, so the two rows live in the basis and a portal is one of their readers.
pub use crate::basis::cell::{DimensionHeightBounds, WorldBorderBounds};

impl DimensionHeightBounds {
    /// The overworld: the level's Y bounds and its logical height.
    pub const fn default_mc() -> Self {
        Self { min_y: -64, max_y: 319, logical_height: 384 }
    }
}

impl WorldBorderBounds {
    pub const fn default_mc() -> Self {
        Self {
            min_x: -DEFAULT_WORLD_BORDER_RADIUS,
            max_x: DEFAULT_WORLD_BORDER_RADIUS,
            min_z: -DEFAULT_WORLD_BORDER_RADIUS,
            max_z: DEFAULT_WORLD_BORDER_RADIUS,
        }
    }

    pub fn from_center_size(center_x: f64, center_z: f64, size: f64) -> Self {
        let half = size / 2.0;
        Self {
            min_x: center_x - half,
            max_x: center_x + half,
            min_z: center_z - half,
            max_z: center_z + half,
        }
    }

    /// `WorldBorder.clampToBounds(double, double, double)` -> `BlockPos.containing`.
    /// Clamps X and Z into `[min, max - BORDER_CLAMP_EPS]` and leaves Y untouched before flooring.
    pub fn clamp_vec_to_bounds(self, pos: Vec3) -> BlockPos {
        let x = pos.x.clamp(self.min_x, self.max_x - BORDER_CLAMP_EPS);
        let z = pos.z.clamp(self.min_z, self.max_z - BORDER_CLAMP_EPS);
        [math::floor(x), math::floor(pos.y), math::floor(z)]
    }

    /// `WorldBorder.clampToBounds(BlockPos)` (`BlockPos.containing` via `Mth.floor`).
    /// Note: does not alter Y; runs AFTER fallback Y-clamping in `PortalForcer.createPortal`.
    pub fn clamp_to_bounds(self, pos: BlockPos) -> BlockPos {
        self.clamp_vec_to_bounds(Vec3::block_corner(pos))
    }
}

/// `Entity.getDimensionChangingDelay`, `Player.getDimensionChangingDelay`, `VehicleEntity.getDimensionChangingDelay`.
pub const fn dimension_changing_delay(
    is_player_or_vehicle: bool,
    first_passenger_is_server_player: bool,
) -> i32 {
    if is_player_or_vehicle || first_passenger_is_server_player {
        PORTAL_COOLDOWN_PLAYER
    } else {
        PORTAL_COOLDOWN_ENTITY
    }
}

/// `DimensionType.getTeleportationScale @170-181`: `from.coordinateScale / to.coordinateScale`.
/// Overworld (`1.0`) -> Nether (`8.0`) is `0.125`; Nether -> Overworld is `8.0`.
pub fn teleportation_scale(from_scale: f64, to_scale: f64) -> f64 {
    from_scale / to_scale
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortalAxis {
    X,
    Z,
}

/// The axis algebra a portal frame needs: the way the inside runs, its quarter-turn, the frame's
/// `rightDir`, the property string, and the axis's own coordinate of a vector. `portal_wire` reads
/// all of it from here, so no second table of the two axes exists.
impl PortalAxis {
    pub const fn other(self) -> Self {
        match self {
            Self::X => Self::Z,
            Self::Z => Self::X,
        }
    }

    /// `Direction.get(AxisDirection.POSITIVE, axis)`: the way the inside runs.
    pub const fn along(self) -> Direction {
        match self {
            Self::X => Direction::East,
            Self::Z => Direction::South,
        }
    }

    /// `Direction.get(POSITIVE, axis).getClockWise()`: EAST->SOUTH, SOUTH->WEST.
    pub const fn clockwise(self) -> Direction { self.along().clockwise() }

    /// `PortalShape.rightDir`: WEST for axis X, SOUTH for axis Z — the other axis's quarter-turn.
    pub const fn right(self) -> Direction { self.other().clockwise() }

    /// `BlockStateProperties.HORIZONTAL_AXIS`'s value: the string the cell carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Z => "z",
        }
    }

    /// The axis that property names, `None` for a state without one.
    pub fn of_name(name: &str) -> Option<Self> {
        match name {
            "x" => Some(Self::X),
            "z" => Some(Self::Z),
            _ => None,
        }
    }

    /// The axis's own coordinate of a position: `x` for X, `z` for Z.
    fn of_pos(self, p: BlockPos) -> i32 { match self { Self::X => p[0], Self::Z => p[2] } }

    /// The axis's own coordinate of a horizontal vector.
    fn of_vec(self, v: Vec3) -> f64 { match self { Self::X => v.x, Self::Z => v.z } }
}

/// `BlockUtil.FoundRectangle`: portal rectangle around an entry/exit block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoundRectangle {
    pub min_corner: BlockPos,
    pub axis1_size: i32,
    pub axis2_size: i32,
}

/// `PortalShape.getRelativePosition @0-185`: relative `(across, up, deep)` in the entry portal.
pub fn relative_position(
    rect: FoundRectangle,
    axis: PortalAxis,
    pos: Vec3,
    width: f32,
    height: f32,
) -> Vec3 {
    let across_room = rect.axis1_size as f64 - width as f64;
    let up_room = rect.axis2_size as f64 - height as f64;
    let across = if across_room > 0.0 {
        let origin = axis.of_pos(rect.min_corner) as f64 + width as f64 / 2.0;
        ((axis.of_vec(pos) - origin - 0.0) / (across_room - 0.0)).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let up = if up_room > 0.0 {
        ((pos.y - rect.min_corner[1] as f64 - 0.0) / (up_room - 0.0)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let other = axis.other();
    let deep = other.of_vec(pos) - (other.of_pos(rect.min_corner) as f64 + 0.5);
    Vec3::new(across, up, deep)
}

/// `NetherPortalBlock.createDimensionTransition @73-195`: candidate exit feet position
/// inside the target `FoundRectangle` (identical to final on a collision-free portal).
pub fn exit_position(
    rect: FoundRectangle,
    exit_axis: PortalAxis,
    rel: Vec3,
    width: f32,
    height: f32,
) -> Vec3 {
    let across = width as f64 / 2.0 + (rect.axis1_size as f64 - width as f64) * rel.x;
    let up = (rect.axis2_size as f64 - height as f64) * rel.y;
    let deep = 0.5 + rel.z;
    let [mx, my, mz] = rect.min_corner;
    if exit_axis == PortalAxis::X {
        Vec3::new(mx as f64 + across, my as f64 + up, mz as f64 + deep)
    } else {
        Vec3::new(mx as f64 + deep, my as f64 + up, mz as f64 + across)
    }
}

/// `NetherPortalBlock.createDimensionTransition @59-71`: `0.0f` when axes match, `90.0f` on `X <-> Z`.
pub const fn yaw_offset(entry_axis: PortalAxis, exit_axis: PortalAxis) -> f32 {
    match (entry_axis, exit_axis) {
        (PortalAxis::X, PortalAxis::X) | (PortalAxis::Z, PortalAxis::Z) => 0.0,
        (PortalAxis::X, PortalAxis::Z) | (PortalAxis::Z, PortalAxis::X) => 90.0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortalTransit {
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

/// Java `Math.toRadians(double)`: `deg / 180.0 * PI`.
fn to_radians(deg: f64) -> f64 {
    deg / 180.0 * std::f64::consts::PI
}

/// `Vec3.xRot(float)` using `Mth.cos/sin`.
fn rotate_x(v: Vec3, angle: f32) -> Vec3 {
    let cos = math::cos(angle as f64) as f64;
    let sin = math::sin(angle as f64) as f64;
    Vec3::new(v.x, v.y * cos + v.z * sin, v.z * cos - v.y * sin)
}

/// `Vec3.yRot(float)` using `Mth.cos/sin`.
fn rotate_y(v: Vec3, angle: f32) -> Vec3 {
    let cos = math::cos(angle as f64) as f64;
    let sin = math::sin(angle as f64) as f64;
    Vec3::new(v.x * cos + v.z * sin, v.y, v.z * cos - v.x * sin)
}

/// `PositionMoveRotation.calculateAbsolute @92-240` for `Relative.union(DELTA, ROTATION)`:
/// unwrapped `yaw + yaw_offset`, clamped `pitch.clamp(-90, 90)`, velocity rotated via
/// `xRot(toRadians(oldPitch - newPitch)).yRot(toRadians(oldYaw - newYaw))`.
pub fn transit(
    entry: PortalTransit,
    entry_axis: PortalAxis,
    exit_axis: PortalAxis,
    exit_pos: Vec3,
) -> PortalTransit {
    let yaw = entry.yaw + yaw_offset(entry_axis, exit_axis);
    let pitch = entry.pitch.clamp(-90.0, 90.0);
    let x_rot_angle = to_radians((entry.pitch - pitch) as f64) as f32;
    let y_rot_angle = to_radians((entry.yaw - yaw) as f64) as f32;
    let velocity = rotate_y(rotate_x(entry.velocity, x_rot_angle), y_rot_angle);
    PortalTransit {
        position: exit_pos,
        velocity,
        yaw,
        pitch,
    }
}

/// `PortalProcessor` + `Entity.portalCooldown` state (`Entity.setAsInsidePortal @0-78`,
/// `Entity.handlePortal @0-148`, `PortalProcessor.processPortalTeleportation @0-56`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PortalProcessState {
    pub portal_cooldown: i32,
    pub has_processor: bool,
    pub entry_pos: BlockPos,
    pub portal_time: i32,
    pub inside_this_tick: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortalHandleOutcome {
    Idle,
    Counting { portal_time: i32 },
    Decayed { portal_time: i32, expired: bool },
    Teleported,
    NullDestinationLockedOut,
}

/// `PortalProcessor`'s decay once the body is out of the frame: four a tick, floored at zero — the
/// clock's value face, whose step already clamps to the width, so the floor is not written again.
const PORTAL_DECAY: clock::Step = clock::Step { mul: 1, add: -4 };

impl PortalProcessState {
    /// `Entity.setAsInsidePortal`: if `portal_cooldown > 0`, resets cooldown and skips processor update.
    pub fn set_inside_portal(&mut self, pos: BlockPos, same_portal: bool, cooldown_delay: i32) {
        if self.portal_cooldown > 0 {
            self.portal_cooldown = cooldown_delay;
            return;
        }
        if !self.has_processor || !same_portal {
            self.has_processor = true;
            self.entry_pos = pos;
            self.portal_time = 0;
            self.inside_this_tick = true;
        } else if !self.inside_this_tick {
            self.entry_pos = pos;
            self.inside_this_tick = true;
        }
    }

    /// `Entity.handlePortal`: decrements cooldown, steps `PortalProcessor`, and on threshold
    /// sets `portal_cooldown = cooldown_delay` EVEN if `destination_exists` is `false` (leaving
    /// `has_processor = true` so the entity retries after cooldown expires).
    pub fn handle_portal(
        &mut self,
        can_use_portal: bool,
        transition_time: i32,
        cooldown_delay: i32,
        destination_exists: bool,
    ) -> PortalHandleOutcome {
        COOLDOWN.cool(&mut self.portal_cooldown);
        if !self.has_processor {
            return PortalHandleOutcome::Idle;
        }
        if self.inside_this_tick {
            self.inside_this_tick = false;
            if can_use_portal {
                let prev = self.portal_time;
                self.portal_time += 1;
                if prev >= transition_time {
                    self.portal_cooldown = cooldown_delay;
                    return if destination_exists {
                        PortalHandleOutcome::Teleported
                    } else {
                        PortalHandleOutcome::NullDestinationLockedOut
                    };
                }
            }
            return PortalHandleOutcome::Counting {
                portal_time: self.portal_time,
            };
        }
        self.portal_time = PORTAL_DECAY.once(i64::from(self.portal_time));
        let expired = self.portal_time <= 0;
        if expired {
            self.has_processor = false;
        }
        PortalHandleOutcome::Decayed {
            portal_time: self.portal_time,
            expired,
        }
    }
}

/// Top inclusive usable Y in `PortalForcer.createPortal` (`@33-57`):
/// `Math.min(level.getMaxY(), level.getMinY() + level.getLogicalHeight() - 1)`.
pub const fn top_usable(dims: DimensionHeightBounds) -> i32 {
    let logical_top = dims.min_y + dims.logical_height - 1;
    if dims.max_y < logical_top { dims.max_y } else { logical_top }
}

/// Fallback minimum Y (`@452-459`): `Math.max(70, level.getMinY() + 1)`.
pub const fn fallback_floor(min_y: i32) -> i32 {
    let min_plus_one = min_y + 1;
    if 70 > min_plus_one { 70 } else { min_plus_one }
}

/// Fallback ceiling Y (`@464-469`): `top_usable - 9`.
pub const fn fallback_ceiling(dims: DimensionHeightBounds) -> i32 {
    top_usable(dims) - 9
}

/// `PortalForcer.createPortal` fallback loop base (`@443-497`).
/// Assumes the primary search found no valid slot (`bestPos == null`).
/// Returns `None` without touching `border` if `ceiling < floor`.
pub fn create_portal_fallback_base(
    entry_pos: BlockPos,
    axis: PortalAxis,
    dims: DimensionHeightBounds,
    border: WorldBorderBounds,
) -> Option<BlockPos> {
    let floor_y = fallback_floor(dims.min_y);
    let ceil_y = fallback_ceiling(dims);
    if ceil_y < floor_y {
        return None;
    }
    let clamped_y = entry_pos[1].clamp(floor_y, ceil_y);
    let [ax, _, az] = axis.along().step();
    Some(border.clamp_to_bounds([entry_pos[0] - ax, clamped_y, entry_pos[2] - az]))
}


// ---------------------------------------------------------------------------
// PortalForcer.findClosestPortalPosition / createPortal (26.2 spiral rewrite).
//
// `findClosestPortalPosition(pos, isNether, border)`: radius `isNether ? 16 : 128`;
// `PoiManager.getInSquare` keeps records with `|dx| <= r && |dz| <= r`; then
// `.filter(border::isWithinBounds).filter(hasProperty(HORIZONTAL_AXIS))` and
// `.min(comparingDouble(distSqr).thenComparingInt(getY))` (no getLargestRectangleAround).
// `createPortal(pos, axis)`: `BlockPos.spiralAround(pos, 16, EAST, SOUTH)` (1089 columns),
// `canHostFrame` at offsets 0 (candidate) and -1/+1 (full candidate), `distSqr` decides;
// no candidate -> emergency fallback box; then the 4x5 obsidian ring (setBlock flag 3) and
// the 2x3 portal (flag 18). The fallback base reuses `create_portal_fallback_base`.
// ---------------------------------------------------------------------------

pub const NETHER_PORTAL_SEARCH_RADIUS: i32 = 16;
pub const OVERWORLD_PORTAL_SEARCH_RADIUS: i32 = 128;
pub const CREATE_PORTAL_SPIRAL_RADIUS: i32 = 16;

/// `Vec3i.distSqr` in double arithmetic, as the jar computes it.
pub fn dist_sqr(a: BlockPos, b: BlockPos) -> f64 {
    Vec3::new((a[0] - b[0]) as f64, (a[1] - b[1]) as f64, (a[2] - b[2]) as f64).length_sqr()
}

/// The inside cell a `createPortal` writes and a `PortalShape` fills: NETHER_PORTAL carrying the
/// frame's axis. The two states are a row indexed by the axis, resolved once: `BlockId::of` formats
/// its key and hashes it, so building the cell per call allocates on every portal write.
pub fn portal_cell(axis: PortalAxis) -> StateId {
    static CELLS: [OnceLock<StateId>; 2] = [OnceLock::new(), OnceLock::new()];
    *CELLS[axis as usize].get_or_init(|| BlockId::of("nether_portal").default_state().with("axis", axis.name()))
}

/// `candidates` are the NETHER_PORTAL POI records of the engine's store.
pub fn find_closest_portal_position(
    world: &impl WorldMut,
    pos: BlockPos,
    is_nether: bool,
    candidates: &[BlockPos],
) -> Option<BlockPos> {
    let radius = if is_nether { NETHER_PORTAL_SEARCH_RADIUS } else { OVERWORLD_PORTAL_SEARCH_RADIUS };
    let mut best: Option<BlockPos> = None;
    for &p in candidates {
        if (p[0] - pos[0]).abs() > radius || (p[2] - pos[2]).abs() > radius { continue; }
        if !world.within_border(p) || !world.has_horizontal_axis(p) { continue; }
        // `.min(comparingDouble(distSqr).thenComparingInt(getY))`, and `Stream.min` keeps the first
        // on a tie: the pair is the jar's comparator, read as one key.
        if best.is_none_or(|b| (dist_sqr(p, pos), p[1]) < (dist_sqr(b, pos), b[1])) { best = Some(p); }
    }
    best
}

/// `BlockPos.spiralAround(center, radius, EAST, SOUTH)`: start one step SOUTH, legs
/// [EAST, SOUTH, WEST, NORTH] with sizes 1,1,2,2,3,3,...
pub fn spiral_around(center: BlockPos, radius: i32) -> Vec<BlockPos> {
    let (mut x, mut z) = (center[0], center[2] + 1);
    let mut leg: i32 = -1;
    let mut leg_size: i32 = 0;
    let mut leg_index: i32 = 0;
    let legs = 4 * radius;
    let mut out = Vec::new();
    loop {
        match ((leg + 4) % 4 + 4) % 4 {
            3 => z -= 1,
            0 => x += 1,
            1 => z += 1,
            _ => x -= 1,
        }
        if leg_index >= leg_size {
            if leg >= legs {
                break;
            }
            leg += 1;
            leg_index = 0;
            leg_size = leg / 2 + 1;
        }
        leg_index += 1;
        out.push([x, center[1], z]);
    }
    out
}

/// `NetherPortalBlock.canHostFrame`'s box: one cell thick across the frame, four along it, five
/// tall — the walk `ray::cells_in` already is, so the floor and the inside are one predicate.
fn can_host_frame(world: &impl WorldMut, pos: BlockPos, axis: PortalAxis, offset: i32) -> bool {
    let (along, side) = (axis.along(), axis.clockwise());
    let at = |n: i32| side.relative_by(along.relative_by(pos, n), offset);
    cells_in(Direction::Down.relative_by(at(-1), 1), Direction::Up.relative_by(at(2), 3))
        .all(|p| if p[1] < pos[1] { world.solid(p) } else { world.replaceable(p) })
}

/// `NetherPortalBlock.getExitPortal`: the caller reconstructs the existing POI's
/// rectangle. Only an admitted entity without an existing exit can request a build.
pub fn nether_exit(
    world: &mut impl WorldMut, existing: Option<FoundRectangle>, destination: BlockPos,
    entry_axis: PortalAxis, spectator: bool,
) -> Option<FoundRectangle> {
    existing.or_else(|| {
        if spectator && crate::basis::cell::DATA_VERSION == 5023 { None }
        else { create_portal(world, destination, entry_axis) }
    })
}

/// `PortalForcer.createPortal(BlockPos, Axis)`: every block write in the jar's order.
pub fn create_portal(world: &mut impl WorldMut, pos: BlockPos, axis: PortalAxis) -> Option<FoundRectangle> {
    let [dx, _, dz] = axis.along().step();
    let dims = world.dims();
    let mut d0 = -1.0f64;
    let mut best: Option<BlockPos> = None;
    let mut d1 = -1.0f64;
    let mut fallback_best: Option<BlockPos> = None;
    let top = top_usable(dims);
    for m in spiral_around(pos, CREATE_PORTAL_SPIRAL_RADIUS) {
        let j = top.min(world.column_top(m[0], m[2]));
        if !world.within_border(m) || !world.within_border([m[0] + dx, m[1], m[2] + dz]) {
            continue;
        }
        let mut m = m;
        let mut k = j;
        while k >= dims.min_y {
            m[1] = k;
            if !world.replaceable(m) {
                k -= 1;
                continue;
            }
            let orig_y = k;
            while k > dims.min_y && world.replaceable([m[0], k - 1, m[2]]) {
                k -= 1;
            }
            if k + 4 > top {
                k -= 1;
                continue;
            }
            let d = orig_y - k;
            if d > 0 && d < 3 {
                k -= 1;
                continue;
            }
            m[1] = k;
            if !can_host_frame(world, m, axis, 0) {
                k -= 1;
                continue;
            }
            let dist = dist_sqr(pos, m);
            if can_host_frame(world, m, axis, -1) && can_host_frame(world, m, axis, 1) && (d0 == -1.0 || d0 > dist) {
                d0 = dist;
                best = Some(m);
            }
            if d0 == -1.0 && (d1 == -1.0 || d1 > dist) {
                d1 = dist;
                fallback_best = Some(m);
            }
            k -= 1;
        }
    }
    if d0 == -1.0 && d1 != -1.0 {
        best = fallback_best;
    }
    let obsidian = BlockId::of("obsidian").default_state();
    let base = match best {
        Some(b) => b,
        None => {
            let p = create_portal_fallback_base(pos, axis, dims, world.border())?;
            let [cx, _, cz] = axis.clockwise().step();
            for b in -1..2i32 {
                for a in 0..2i32 {
                    for y in -1..3i32 {
                        let cell = if y < 0 { obsidian } else { StateId::AIR };
                        world.set_flags([p[0] + a * dx + b * cx, p[1] + y, p[2] + a * dz + b * cz], cell, 3);
                    }
                }
            }
            p
        }
    };
    for a in -1..3i32 {
        for y in -1..4i32 {
            if a == -1 || a == 2 || y == -1 || y == 3 {
                world.set_flags([base[0] + a * dx, base[1] + y, base[2] + a * dz], obsidian, 3);
            }
        }
    }
    let inside = portal_cell(axis);
    for a in 0..2i32 {
        for y in 0..3i32 {
            world.set_flags([base[0] + a * dx, base[1] + y, base[2] + a * dz], inside, 18);
        }
    }
    Some(FoundRectangle { min_corner: base, axis1_size: 2, axis2_size: 3 })
}
#[cfg(test)]
mod part12_tests {
    use super::*;

    #[test]
    fn part12_portal_create_ceiling_and_fallback_witnesses() {
        let default_border = WorldBorderBounds::default_mc();

        // harness-output.txt:1-7 & check-output.txt:1-5
        let cases: &[(&str, DimensionHeightBounds, WorldBorderBounds, BlockPos, Option<BlockPos>)] = &[
            (
                "case1-nether",
                DimensionHeightBounds { min_y: 0, max_y: 255, logical_height: 128 },
                default_border,
                [0, 200, 0],
                Some([-1, 118, 0]),
            ),
            (
                "case2a-overworld-low",
                DimensionHeightBounds { min_y: -64, max_y: 319, logical_height: 384 },
                default_border,
                [0, 40, 0],
                Some([-1, 70, 0]),
            ),
            (
                "case2b-overworld-high",
                DimensionHeightBounds { min_y: -64, max_y: 319, logical_height: 384 },
                default_border,
                [0, 999, 0],
                Some([-1, 310, 0]),
            ),
            (
                "case3-maxY-leg",
                DimensionHeightBounds { min_y: 0, max_y: 256, logical_height: 256 },
                default_border,
                [0, 999, 0],
                Some([-1, 246, 0]),
            ),
            (
                "case4-empty",
                DimensionHeightBounds { min_y: 0, max_y: 78, logical_height: 128 },
                default_border,
                [0, 70, 0],
                None,
            ),
            (
                "case6-empty-gate",
                DimensionHeightBounds { min_y: 0, max_y: 319, logical_height: 78 },
                default_border,
                [0, 999, 0],
                None,
            ),
            (
                "A-ceiling-eq-floor",
                DimensionHeightBounds { min_y: 0, max_y: 79, logical_height: 128 },
                default_border,
                [0, 999, 0],
                Some([-1, 70, 0]),
            ),
            (
                "B-floor-leg-minY100",
                DimensionHeightBounds { min_y: 100, max_y: 319, logical_height: 384 },
                default_border,
                [0, 50, 0],
                Some([-1, 101, 0]),
            ),
            (
                "C-mid-passthrough",
                DimensionHeightBounds { min_y: 0, max_y: 319, logical_height: 384 },
                default_border,
                [0, 150, 0],
                Some([-1, 150, 0]),
            ),
            (
                "D-small-border-far",
                DimensionHeightBounds { min_y: -64, max_y: 319, logical_height: 384 },
                WorldBorderBounds::from_center_size(0.0, 0.0, 10.0),
                [1000, 999, 1000],
                Some([4, 310, 4]),
            ),
            (
                "E-floor-gt-ceiling",
                DimensionHeightBounds { min_y: 90, max_y: 99, logical_height: 128 },
                default_border,
                [0, 999, 0],
                None,
            ),
        ];

        for &(name, dims, border, entry, expected) in cases {
            assert_eq!(
                create_portal_fallback_base(entry, PortalAxis::X, dims, border),
                expected,
                "{name}"
            );
        }
    }
}

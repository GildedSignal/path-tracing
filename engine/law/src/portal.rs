//! Nether-portal creation bounds, destination scaling/clamping, transit geometry,
//! and cooldown handling (Mojang 26.2 `PortalForcer`, `NetherPortalBlock`, `PortalShape`,
//! `PositionMoveRotation`, `Entity.handlePortal`), and the two ends of a run's route: the End's
//! arrival and the platform it builds, the stronghold rings an eye is thrown at, and the gold a
//! piglin barters for that eye's pearl.

use std::sync::OnceLock;
use crate::basis::cell::{BlockId, StateId, WorldMut};
use crate::basis::clock::{self, COOLDOWN};
use crate::basis::ray::cells_in;
use crate::math::{JavaRandom, RandomSource};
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

/// `Vec3.xRot(float)` / `Vec3.yRot(float)` using `Mth.cos/sin`: one rotation, turning the two
/// components named and leaving the third.
fn rotate(v: Vec3, angle: f32, (b, c): (usize, usize)) -> Vec3 {
    let (cos, sin) = (math::cos(angle as f64) as f64, math::sin(angle as f64) as f64);
    let mut out = [v.x, v.y, v.z];
    let (u, w) = (out[b], out[c]);
    out[b] = u * cos + w * sin;
    out[c] = w * cos - u * sin;
    Vec3::new(out[0], out[1], out[2])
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
    let velocity = rotate(rotate(entry.velocity, x_rot_angle, (1, 2)), y_rot_angle, (0, 2));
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
        if !within_square(pos, radius, p) { continue; }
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

/// One of `createPortal`'s three boxes: `along` columns of the frame, `up` rows, `out` cells on the
/// frame's `clockwise` side, each cell asked of `cell` (`None` writes nothing — how the obsidian
/// ring leaves its inside alone), in the jar's own order: outward, along, then up.
fn fill(world: &mut impl WorldMut, base: BlockPos, axis: PortalAxis,
    (along, up, out): (std::ops::Range<i32>, std::ops::Range<i32>, std::ops::Range<i32>),
    cell: impl Fn(i32, i32) -> Option<StateId>, flags: i32) {
    let ([dx, _, dz], [cx, _, cz]) = (axis.along().step(), axis.clockwise().step());
    for b in out { for a in along.clone() { for y in up.clone() {
        if let Some(state) = cell(a, y) {
            world.set_flags([base[0] + a * dx + b * cx, base[1] + y, base[2] + a * dz + b * cz], state, flags);
        }
    }}}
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
            fill(world, p, axis, (0..2, -1..3, -1..2), |_, y| Some(if y < 0 { obsidian } else { StateId::AIR }), 3);
            p
        }
    };
    fill(world, base, axis, (-1..3, -1..4, 0..1), |a, y| {
        (a == -1 || a == 2 || y == -1 || y == 3).then_some(obsidian)
    }, 3);
    let inside = portal_cell(axis);
    fill(world, base, axis, (0..2, 0..3, 0..1), |_, _| Some(inside), 18);
    Some(FoundRectangle { min_corner: base, axis1_size: 2, axis2_size: 3 })
}
// ---------------------------------------------------------------------------
// The portal record store: the two chunk rings `findClosestPortalPosition` reads, and the ticket a
// crossing leaves behind.
//
// `PoiManager.getInSquare` scans `floorDiv(radius, 16) + 1` chunks either way (9 for the overworld's
// 128, 2 for the nether's 16) and keeps a record from the block square `|dx| <= radius && |dz| <=
// radius`; `ensureLoadedAndValid` loads one ring less. `Entity.placePortalTicket` then holds the
// crossing's chunk with radius 3 for 300 ticks. The engine's candidate list is the store, so these
// two spans are what a caller can be handed instead of a whole-store scan.
// ---------------------------------------------------------------------------

/// `PortalForcer.TICKET_RADIUS` (`3`) and `TicketType.PORTAL`'s timeout (`300`): the chunk a crossing
/// keeps loaded, and for how long.
pub const PORTAL_TICKET_RADIUS: i32 = 3;
pub const PORTAL_TICKET_TIMEOUT: i64 = 300;

/// `Entity.placePortalTicket @0-32`: `ChunkPos.containing(pos)`.
pub const fn portal_ticket_chunk(pos: BlockPos) -> [i32; 2] {
    [pos[0].div_euclid(16), pos[2].div_euclid(16)]
}

/// `PoiManager.getInSquare @0-45`: the chunk ring the record scan walks,
/// `Math.floorDiv(radius, 16) + 1` — 9 for the overworld's 128 and 2 for the nether's 16.
pub const fn poi_square_chunk_ring(radius: i32) -> i32 { radius.div_euclid(16) + 1 }

/// `PoiManager.ensureLoadedAndValid @0-12`: the chunk ring it loads and validates,
/// `Math.floorDiv(radius, 16)` — one less than the scan, so the scan never meets an unloaded chunk.
pub const fn poi_loaded_chunk_ring(radius: i32) -> i32 { radius.div_euclid(16) }

/// `PoiManager.lambda$getInSquare$1 @0-42`: a record is kept from the square
/// `abs(dx) <= radius && abs(dz) <= radius`. Y is never read, so two portals one above the other in
/// the same column are both candidates and the `distSqr` comparator settles it.
pub fn within_square(pos: BlockPos, radius: i32, at: BlockPos) -> bool {
    (at[0] - pos[0]).abs() <= radius && (at[2] - pos[2]).abs() <= radius
}

/// `PortalForcer`'s frame constants (`FRAME_WIDTH 4`, `FRAME_HEIGHT 5`, `FRAME_BOX 3`): one cell thick
/// around a `2 × 3` inside, so a build writes `4 × 5 = 20` cells — 14 frame and 6 portal.
pub const PORTAL_FRAME_WIDTH: i32 = 4;
pub const PORTAL_FRAME_HEIGHT: i32 = 5;
pub const PORTAL_FRAME_BOX: i32 = 3;

/// The inside a frame hosts: the width walk `-1..3` less its two frame columns, the height's alike.
pub const PORTAL_INSIDE: (i32, i32) = (2, 3);

// ---------------------------------------------------------------------------
// `EndPlatformFeature.createEndPlatform`: the floor the first arrival stands on.
//
// `ServerLevel.END_SPAWN_POINT` is `(100, 50, 0)`; `EndPortalBlock.getPortalDestination` passes
// `BlockPos.containing(atBottomCenterOf(that)).below()` = `(100, 49, 0)` and `drop = true`. The
// feature then walks `i, j ∈ [-2, 2]` and `k ∈ [-1, 3)` writing `move(j, k, i)` — the outer index is
// the Z offset, the middle the X offset, the inner the Y offset — with `k == -1` obsidian and the
// three above it air, each cell written only where it differs, at flag 3. So the floor is at
// `origin.y - 1` (48) and the clear at 49..=51: a body landed one block under the spawn point has its
// feet at 49, standing on the obsidian.
// ---------------------------------------------------------------------------

/// `ServerLevel.END_SPAWN_POINT` (`<clinit>@0-12`: `ldc 100, 50, 0`).
pub const END_SPAWN_POINT: BlockPos = [100, 50, 0];

/// The origin the one call site passes: `END_SPAWN_POINT.below()`.
pub const END_PLATFORM_ORIGIN: BlockPos = [END_SPAWN_POINT[0], END_SPAWN_POINT[1] - 1, END_SPAWN_POINT[2]];

/// `EndPlatformFeature.createEndPlatform @5-28`: `i, j ∈ [-2, 2]` and `k ∈ [-1, 3)`.
pub const END_PLATFORM_RADIUS: i32 = 2;
pub const END_PLATFORM_DEPTH: i32 = 3;

/// The platform's cells in the jar's walk order, each with whether it is the obsidian floor.
pub fn end_platform_cells(origin: BlockPos) -> impl Iterator<Item = (BlockPos, bool)> {
    (-END_PLATFORM_RADIUS..=END_PLATFORM_RADIUS).flat_map(move |z| {
        (-END_PLATFORM_RADIUS..=END_PLATFORM_RADIUS).flat_map(move |x| {
            (-1..END_PLATFORM_DEPTH)
                .map(move |y| ([origin[0] + x, origin[1] + y, origin[2] + z], y == -1))
        })
    })
}

/// `EndPlatformFeature.createEndPlatform @67-112`: a cell is written only where it differs, at flag 3.
/// The one call site passes `drop = true`, so a replaced cell is destroyed with its drop first — the
/// drop is the caller's (`items::cell_loot`), the cells are this law's. Returns what it wrote.
pub fn create_end_platform(world: &mut impl WorldMut, origin: BlockPos) -> usize {
    let obsidian = BlockId::of("obsidian").default_state();
    let mut written = 0;
    for (at, frame) in end_platform_cells(origin) {
        let target = if frame { obsidian } else { StateId::AIR };
        if world.cell(at).block() == target.block() {
            continue;
        }
        world.set_flags(at, target, 3);
        written += 1;
    }
    written
}

/// `EndPortalBlock.entityInside @0-64`: the first arrival in the End is shown the credits and never
/// crosses; anything else stands in the portal and starts its own transition clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndPortalTouch {
    Credits,
    Cross,
}

pub const fn end_portal_touch(server: bool, end: bool, player: bool, seen_credits: bool) -> EndPortalTouch {
    if server && end && player && !seen_credits { EndPortalTouch::Credits } else { EndPortalTouch::Cross }
}

/// `EndPortalBlock.getPortalDestination @107-110`: `Direction.WEST.toYRot()` is `(data2d & 3) * 90`
/// with `WEST`'s two-dimensional value `1`, so 90 — a body entering the End faces west.
pub const END_ARRIVAL_YAW: f32 = 90.0;

/// `EndPortalBlock.getPortalDestination @81-159`: `Vec3.atBottomCenterOf(END_SPAWN_POINT)`, one block
/// lower for a `ServerPlayer` (`subtract(0, 1, 0)` at `@149-157`), no velocity, pitch 0.
pub fn end_arrival(player: bool) -> PortalTransit {
    let position = Vec3::block_bottom_center(END_SPAWN_POINT);
    PortalTransit {
        position: if player { position.minus(Vec3::new(0.0, 1.0, 0.0)) } else { position },
        velocity: Vec3::default(),
        yaw: END_ARRIVAL_YAW,
        pitch: 0.0,
    }
}

// ---------------------------------------------------------------------------
// `ConcentricRingsStructurePlacement`: where a seed's 128 strongholds stand.
//
// The set is jar data (`structure_set/strongholds.json`: `concentric_rings`, count 128, distance 32,
// spread 3, salt 0) and the walk is `ChunkGeneratorStructureState.generateRingPositions`: one
// `LegacyRandomSource` seeded with the level seed, `angle = nextDouble() * 2π`, then per stronghold
// `d = 4·distance + distance·ring·6 + (nextDouble() - 0.5)·distance·2.5`, `(round(cos·d),
// round(sin·d))`, a `fork` handed to the biome search, `angle += 2π/spread`; every `spread` points a
// ring closes (`spread += 2·spread/(ring + 1)`, clamped to the strongholds left) and the angle is
// kicked by `nextDouble() · 2π`.
//
// The biome step is the one input the law cannot hold: `findBiomeHorizontal(centre, 0, centre, 112,
// #stronghold_biased_to, fork, sampler)` needs a biome source, and the engine has none. So it is the
// caller's, passed as a function; with none, the ring point stands as the stronghold's chunk.
// ---------------------------------------------------------------------------

/// `data/minecraft/worldgen/structure_set/strongholds.json`.
pub const STRONGHOLD_COUNT: i32 = 128;
pub const STRONGHOLD_DISTANCE: i32 = 32;
pub const STRONGHOLD_SPREAD: i32 = 3;

/// `lambda$generateRingPositions$0 @0-39`: the biome search reaches 112 blocks from the ring point.
pub const STRONGHOLD_BIOME_RADIUS: i32 = 112;

/// Java `Math.round(double)`: `floor(x + 0.5)`, the long narrowed to an int.
fn java_round(value: f64) -> i32 { math::floor(value + 0.5) }

/// `ChunkGeneratorStructureState.generateRingPositions @72-288` for the stronghold set with no biome
/// source: the chunk each of the 128 strongholds' ring points names.
pub fn stronghold_rings(seed: i64) -> Vec<[i32; 2]> {
    concentric_rings(seed, STRONGHOLD_COUNT, STRONGHOLD_DISTANCE, STRONGHOLD_SPREAD, |_, _| None)
}

/// The same walk with the placement's three numbers and the biome step given: `biome` is called with
/// each ring point and the point's own `fork`, and answers the chunk the preferred biome was found in
/// (`None` keeps the ring point — the jar's `Pair == null` branch).
pub fn concentric_rings(
    seed: i64,
    count: i32,
    distance: i32,
    spread: i32,
    mut biome: impl FnMut([i32; 2], &mut JavaRandom) -> Option<[i32; 2]>,
) -> Vec<[i32; 2]> {
    if count == 0 {
        return Vec::new();
    }
    let mut random = JavaRandom::new(seed);
    let mut angle = random.next_double() * std::f64::consts::PI * 2.0;
    let (mut placed, mut ring) = (0, 0);
    let mut spread = spread;
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count {
        let radius = (4 * distance + distance * ring * 6) as f64 + (random.next_double() - 0.5) * distance as f64 * 2.5;
        let point = [java_round(angle.cos() * radius), java_round(angle.sin() * radius)];
        let mut fork = random.fork();
        out.push(biome(point, &mut fork).unwrap_or(point));
        angle += std::f64::consts::PI * 2.0 / spread as f64;
        placed += 1;
        if placed == spread {
            ring += 1;
            placed = 0;
            spread += 2 * spread / (ring + 1);
            spread = spread.min(count - i);
            angle += random.next_double() * std::f64::consts::PI * 2.0;
        }
    }
    out
}

/// `ChunkGenerator.getNearestGeneratedStructure(ConcentricRingsStructurePlacement...) @78-104`: a ring
/// chunk's candidate point is its centre at Y 32, and the record is kept by a strict `distSqr`
/// improvement, so the list's own order settles a tie (and Y, being the same 32 for every candidate,
/// only shifts the distance).
pub const fn stronghold_point([x, z]: [i32; 2]) -> BlockPos { [x * 16 + 8, 32, z * 16 + 8] }

/// `StructurePlacement.getLocatePos @0-23` with the stronghold set's zero `locate_offset`: the chunk's
/// low corner at Y 0 — the point an ender eye flies at.
pub const fn stronghold_locate_pos([x, z]: [i32; 2]) -> BlockPos { [x * 16, 0, z * 16] }

/// `ChunkGenerator.getNearestGeneratedStructure @38-170`: one pass over the ring chunks in list order,
/// the first strict improvement keeping the record.
pub fn nearest_stronghold_chunk(rings: &[[i32; 2]], from: BlockPos) -> Option<[i32; 2]> {
    let mut best: Option<[i32; 2]> = None;
    let mut best_dist = f64::INFINITY;
    for &chunk in rings {
        let dist = dist_sqr(stronghold_point(chunk), from);
        if best.is_none() || dist < best_dist {
            best = Some(chunk);
            best_dist = dist;
        }
    }
    best
}

/// `ConcentricRingsStructurePlacement.isPlacementChunk @0-30`: a stronghold chunk is one of the ring's,
/// and a placement with no ring list generates nowhere.
pub fn is_stronghold_chunk(rings: &[[i32; 2]], chunk: [i32; 2]) -> bool { rings.contains(&chunk) }

/// `EnderEyeItem.use @55-93`: the stronghold the throw is aimed at — the nearest ring chunk's locate
/// position, or `None` for the jar's `CONSUME` with nothing spent. The jar's `radius` argument is 100
/// chunks but a ring placement is searched over every ring chunk, so it never binds here.
pub fn locate_stronghold(rings: &[[i32; 2]], from: BlockPos) -> Option<BlockPos> {
    nearest_stronghold_chunk(rings, from).map(stronghold_locate_pos)
}

/// `EnderEyeItem.use @94-133`: the eye a throw creates — at the thrower's `Entity.getY(0.5)`
/// (`position.y + 0.5 * bbHeight`, 64.9 for a player standing at 64), signalled at
/// `Vec3.atLowerCornerOf(structure)`. The signal's 12-block pull and 8-block lift, the 81-tick
/// flight and the `nextInt(5)` survival draw are `world_entities::EyeOfEnder`'s rows.
pub fn throw_eye(feet: Vec3, body_height: f64, aim: BlockPos, survive: bool) -> crate::world_entities::EyeOfEnder {
    let origin = Vec3::new(feet.x, feet.y + 0.5 * body_height, feet.z);
    crate::world_entities::EyeOfEnder::signal_to(origin, Vec3::block_corner(aim), survive)
}

// ---------------------------------------------------------------------------
// `PiglinAi`: the gold that pays for the eye.
//
// An adult piglin picks a bartering item up into its off hand and admires it for 119 ticks; when the
// admire ends and the item is the barter currency (a gold ingot), it throws one roll of the barter
// table — 19 rows, weight 469, the item's own `set_count` as a second draw. Gold worn as armour makes
// it calm instead: any one of the four `#piglin_safe_armor` pieces is enough, which is what a run
// crossing the nether buys.
// ---------------------------------------------------------------------------

/// `PiglinAi`'s field constants: the admire's 119 ticks, an anger's 600, and a hit by a player
/// silencing the admire for 400 (`ADMIRE_DURATION`, `ANGER_DURATION`, `HIT_BY_PLAYER_MEMORY_TIMEOUT`).
pub const PIGLIN_ADMIRE_DURATION: i32 = 119;
pub const PIGLIN_ANGER_DURATION: i32 = 600;
pub const PIGLIN_ADMIRING_DISABLED: i32 = 400;

/// `PiglinAi.BARTERING_ITEM = Items.GOLD_INGOT`; `isBarterCurrency @0-7` is that one comparison.
pub const BARTERING_ITEM: &str = "gold_ingot";

/// `data/minecraft/tags/item/piglin_safe_armor.json`: the four gold pieces and nothing else.
pub const PIGLIN_SAFE_ARMOR: [&str; 4] = ["golden_helmet", "golden_chestplate", "golden_leggings", "golden_boots"];

/// A registry name without its namespace: how every tag row in this law is compared.
fn bare(item: &str) -> &str { item.trim_start_matches("minecraft:") }

/// `PiglinAi.isWearingSafeArmor @0-46`: `EquipmentSlotGroup.ARMOR`'s four slots, any one of which
/// answers true. The slots are the caller's — the law never carries an equipment map.
pub fn wearing_safe_armor<'a>(slots: impl IntoIterator<Item = &'a str>) -> bool {
    slots.into_iter().any(|item| PIGLIN_SAFE_ARMOR.contains(&bare(item)))
}

/// One row of `data/minecraft/loot_table/gameplay/piglin_bartering.json`: the item, its weight in the
/// pool's single roll, and the inclusive range its `set_count` draws from (`1..=1` for a row with no
/// count function, which draws nothing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarterRow {
    pub item: &'static str,
    pub weight: i32,
    pub count: (i32, i32),
}

const fn barter_row_of(item: &'static str, weight: i32, count: (i32, i32)) -> BarterRow {
    BarterRow { item, weight, count }
}

/// The table in the file's own order, which is the order the weight walk reads: the five-weight book
/// first, the nineteen 40s last.
pub const BARTER_TABLE: [BarterRow; 19] = [
    barter_row_of("book", 5, (1, 1)),
    barter_row_of("iron_boots", 8, (1, 1)),
    barter_row_of("potion", 8, (1, 1)),
    barter_row_of("splash_potion", 8, (1, 1)),
    barter_row_of("potion", 10, (1, 1)),
    barter_row_of("iron_nugget", 10, (10, 36)),
    barter_row_of("ender_pearl", 10, (2, 4)),
    barter_row_of("dried_ghast", 10, (1, 1)),
    barter_row_of("string", 20, (3, 9)),
    barter_row_of("quartz", 20, (5, 12)),
    barter_row_of("obsidian", 40, (1, 1)),
    barter_row_of("crying_obsidian", 40, (1, 3)),
    barter_row_of("fire_charge", 40, (1, 1)),
    barter_row_of("leather", 40, (2, 4)),
    barter_row_of("soul_sand", 40, (2, 8)),
    barter_row_of("nether_brick", 40, (2, 8)),
    barter_row_of("spectral_arrow", 40, (6, 12)),
    barter_row_of("gravel", 40, (8, 16)),
    barter_row_of("blackstone", 40, (8, 16)),
];

/// The pool's one roll: `WeightedRandom.getTotalWeight` over the nineteen rows.
pub const BARTER_TOTAL_WEIGHT: i32 = 469;

/// `WeightedRandom.getWeightedItem @0-51`: `roll` counts down each row's weight in table order and the
/// first row it falls inside takes the barter; a roll past the table answers `None`, the jar's
/// `Optional.empty`.
pub fn barter_row(roll: i32) -> Option<&'static BarterRow> {
    let mut left = roll;
    for row in &BARTER_TABLE {
        left -= row.weight;
        if left < 0 {
            return Some(row);
        }
    }
    None
}

/// `LootPool`'s single roll, then the row's `set_count`: `nextInt(469)`, and then, only for a row whose
/// count is a `UniformGenerator`, `Mth.nextInt(random, min, max)` = `nextInt(max - min + 1) + min` —
/// the same random, in that order.
pub fn barter(random: &mut impl RandomSource) -> (BarterRow, i32) {
    let row = *barter_row(random.next_int(BARTER_TOTAL_WEIGHT)).expect("a roll inside the barter table");
    let (min, max) = row.count;
    let count = if min == max { min } else { random.next_int(max - min + 1) + min };
    (row, count)
}

/// `PiglinAi.stopHoldingOffHandItem @0-149`: the off hand is emptied first, and then an adult either
/// pays the barter (a barter currency whose admire finished), equips (anything else, the leftover to
/// the inventory if the equip takes none) or keeps nothing at all (gold whose admire had not
/// finished); a baby equips and puts what it loved in its main hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffHandEnd {
    Bartered,
    Equipped,
    Vanished,
    Baby,
}

pub const fn off_hand_end(adult: bool, barter_currency: bool, admire_finished: bool) -> OffHandEnd {
    if !adult {
        OffHandEnd::Baby
    } else if barter_currency {
        if admire_finished { OffHandEnd::Bartered } else { OffHandEnd::Vanished }
    } else {
        OffHandEnd::Equipped
    }
}

#[cfg(test)]
mod part12_tests {
    use super::*;

    /// `harness-output.txt:1-7` and `check-output.txt:1-5`: `(name, (min_y, max_y, logical_height),
    /// entry, expected)` on the level's default border. One case a row, so a new witness is a line.
    const CASES: &[(&str, (i32, i32, i32), BlockPos, Option<BlockPos>)] = &[
        ("case1-nether", (0, 255, 128), [0, 200, 0], Some([-1, 118, 0])),
        ("case2a-overworld-low", (-64, 319, 384), [0, 40, 0], Some([-1, 70, 0])),
        ("case2b-overworld-high", (-64, 319, 384), [0, 999, 0], Some([-1, 310, 0])),
        ("case3-maxY-leg", (0, 256, 256), [0, 999, 0], Some([-1, 246, 0])),
        ("case4-empty", (0, 78, 128), [0, 70, 0], None),
        ("case6-empty-gate", (0, 319, 78), [0, 999, 0], None),
        ("A-ceiling-eq-floor", (0, 79, 128), [0, 999, 0], Some([-1, 70, 0])),
        ("B-floor-leg-minY100", (100, 319, 384), [0, 50, 0], Some([-1, 101, 0])),
        ("C-mid-passthrough", (0, 319, 384), [0, 150, 0], Some([-1, 150, 0])),
        ("E-floor-gt-ceiling", (90, 99, 128), [0, 999, 0], None),
    ];

    #[test]
    fn part12_portal_create_ceiling_and_fallback_witnesses() {
        for &(name, (min_y, max_y, logical_height), entry, expected) in CASES {
            let dims = DimensionHeightBounds { min_y, max_y, logical_height };
            assert_eq!(create_portal_fallback_base(entry, PortalAxis::X, dims, WorldBorderBounds::default_mc()), expected, "{name}");
        }
        // `D-small-border-far`: the one row off the default border, a `10`-wide one at the origin.
        let dims = DimensionHeightBounds { min_y: -64, max_y: 319, logical_height: 384 };
        let border = WorldBorderBounds::from_center_size(0.0, 0.0, 10.0);
        assert_eq!(create_portal_fallback_base([1000, 999, 1000], PortalAxis::X, dims, border), Some([4, 310, 4]), "D-small-border-far");
    }
}

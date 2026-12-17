//! Boat laws: placement, damage/break, water-entry snap, IN_WATER/land/air physics, mount/clamp/dismount.
use crate::{
    basis::body::AffineBody,
    interact::{self, BlockHitResult, ClipFluidMode},
    math,

    world::block_pos,
    Aabb,
    BlockPos,
    CollisionContext,
    FluidKind,
    Pose,
    Vec3,
    World,
};

pub const BOAT_WIDTH: f32 = 1.375;
pub const BOAT_HEIGHT: f32 = 0.5625;
/// `BoatItem.use @39-44`: eye-ray entity obstruction search reach (`5.0d`).
pub const BOAT_EYE_OBSTRUCTION_RANGE: f64 = 5.0;
/// `VehicleEntity.hurtServer @110`: survival break requires strict `damage > 40.0f`.
pub const BOAT_BREAK_THRESHOLD: f32 = 40.0;
/// `VehicleEntity.hurtServer @44`: per-hit accumulation `amount * 10.0f`.
pub const BOAT_HURT_MULTIPLIER: f32 = 10.0;
/// `VehicleEntity.hurtServer @29`: `setHurtTime(10)`.
pub const BOAT_HURT_TIME: i32 = 10;
/// `AbstractBoat.tick @110`: `damage` decays by `1.0f` per tick while `> 0.0f`.
pub const BOAT_DAMAGE_DECAY: f32 = 1.0;

/// The boat as a body row: `getDefaultGravity` 0.04; `floatBoat`'s drag 0.9 in water and air,
/// 0.45 submerged. `drag_y` is 1: a boat has no vertical drag — its vertical term is the float.
pub const BOAT: AffineBody = AffineBody { gravity: 0.04, water_gravity: None, air_drag: 0.9, drag_y: 1.0, water_drag: 0.45 };

// EntityDimensions.makeBoundingBox for EntityTypes.OAK_BOAT (1.375 x 0.5625).
pub fn boat_aabb(position: Vec3) -> Aabb {
    Aabb::from_bottom(position, BOAT_WIDTH, BOAT_HEIGHT)
}

// AbstractBoat.getPassengerAttachmentPoint 31-85; Entity.positionRider.
pub fn seat(position: Vec3, yaw: f32, ride_height: f64, offset: f32) -> Vec3 {
    let angle = (-yaw * 0.017453292f32) as f64;
    let sin = math::sin(angle) as f64;
    let cos = math::cos(angle) as f64;
    position.plus(Vec3::new(0.0 * cos + (offset as f64) * sin, ride_height, (offset as f64) * cos - 0.0 * sin))
        .minus(Vec3::new(0.0, 0.6, 0.0)) // Avatar.DEFAULT_VEHICLE_ATTACHMENT (0, 0.6, 0)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Boat { pub position: Vec3, pub velocity: Vec3, pub yaw: f32, pub delta_rotation: f32 }
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls { pub left: bool, pub right: bool, pub forward: bool, pub backward: bool }

/// `AbstractBoat.controlBoat @8-211`: updates `delta_rotation`, `yaw`, horizontal thrust,
/// and returns `(paddle_left, paddle_right)`.
pub fn control_boat(boat: &mut Boat, input: Controls) -> (bool, bool) {
    if input.left { boat.delta_rotation -= 1.0f32; }
    if input.right { boat.delta_rotation += 1.0f32; }
    let mut thrust = 0.0f32;
    if input.left != input.right && !input.forward && !input.backward { thrust += 0.005f32; }
    boat.yaw += boat.delta_rotation;
    if input.forward { thrust += 0.04f32; }
    if input.backward { thrust -= 0.005f32; }
    boat.velocity.x += (math::sin((-boat.yaw * 0.017453292f32) as f64) * thrust) as f64;
    boat.velocity.z += (math::cos((boat.yaw * 0.017453292f32) as f64) * thrust) as f64;
    let paddle_left = (input.right && !input.left) || input.forward;
    let paddle_right = (input.left && !input.right) || input.forward;
    (paddle_left, paddle_right)
}

// AbstractBoat.tick 150,164,191-199; floatBoat 138-167,270-359;
// getDefaultGravity 0-3; controlBoat 0-152. Water level is supplied by the caller.
pub fn tick(boat: &mut Boat, water_level: f64, input: Controls) {
    // The free face is IN_WATER by construction: the row's own drag and gravity, no world.
    crate::basis::body::floating(&mut boat.velocity, &mut boat.delta_rotation, BOAT.air_drag,
        -BOAT.gravity, (water_level - boat.position.y) / (BOAT_HEIGHT as f64));
    control_boat(boat, input);
    boat.position = boat.position.plus(boat.velocity);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoatStatus {
    InWater,
    UnderWater,
    UnderFlowingWater,
    OnLand,
    InAir,
}

/// Where the buoyancy spring `d3` comes from for a status row.
#[derive(Clone, Copy, Debug)]
pub enum Spring {
    None,
    Level,
    Fixed(f64),
}

/// What `f` (the per-tick horizontal and rotation drag) is for a status row.
#[derive(Clone, Copy, Debug)]
pub enum Drag { Constant(f32), Ground }

/// One row per `BoatStatus`: the three numbers `AbstractBoat.floatBoat` reads, plus the
/// submerged flag the out-of-control count uses. A new status is a line here, not a
/// branch at each consumer.
#[derive(Clone, Copy, Debug)]
pub struct StatusRow { pub gravity: Option<f64>, pub spring: Spring, pub drag: Drag, pub submerged: bool }

// Ordinal order: InWater, UnderWater, UnderFlowingWater, OnLand, InAir.
const STATUS_ROWS: [StatusRow; 5] = [
    StatusRow { gravity: None, spring: Spring::Level, drag: Drag::Constant(BOAT.air_drag), submerged: false },
    StatusRow { gravity: None, spring: Spring::Fixed(0.01f32 as f64), drag: Drag::Constant(BOAT.water_drag), submerged: true },
    StatusRow { gravity: Some(-7.0e-4), spring: Spring::None, drag: Drag::Constant(BOAT.air_drag), submerged: true },
    StatusRow { gravity: None, spring: Spring::None, drag: Drag::Ground, submerged: false },
    StatusRow { gravity: None, spring: Spring::None, drag: Drag::Constant(BOAT.air_drag), submerged: false },
];

impl BoatStatus {
    /// The row. The only place a status name becomes behaviour.
    pub const fn row(self) -> StatusRow {
        STATUS_ROWS[self as usize]
    }
}

/// `FluidState.getHeight` and `isSource` for water at `pos`, or `None` when the cell holds none: the
/// one filter the three fluid scans below share, so "is this cell water, how high, and is it a
/// source" is asked once — `AbstractBoat.isUnderwater` reads the second half of the answer.
#[inline]
fn water_at(world: &impl World, pos: BlockPos) -> Option<(f32, bool)> {
    let fluid = world.fluid_block(pos).fluid;
    (fluid.kind == FluidKind::Water).then(|| {
        (fluid.surface_height(world, pos), fluid.raw_amount == Some(8) && fluid.raw_falling != Some(true))
    })
}

/// `VehicleEntity` hit/break state (`DATA_ID_HURT`, `DATA_ID_HURTDIR`, `DATA_ID_DAMAGE`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoatHurtState {
    pub hurt_time: i32,
    pub hurt_dir: i32,
    pub damage: f32,
    pub removed: bool,
}

impl Default for BoatHurtState {
    fn default() -> Self { Self { hurt_time: 0, hurt_dir: 1, damage: 0.0, removed: false } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoatHurtOutcome {
    AlreadyRemoved,
    Invulnerable,
    Damaged,
    Destroyed { drop_item: bool },
    Discarded,
}

impl BoatHurtState {
    /// `VehicleEntity.hurtServer @0-143` + `VehicleEntity.destroy @122-151`.
    pub fn hurt_server(
        &mut self,
        amount: f32,
        attacker_instabuild: bool,
        should_source_destroy: bool,
        invulnerable_to_base: bool,
        do_entity_drops: bool,
    ) -> (bool, BoatHurtOutcome) {
        if self.removed {
            return (true, BoatHurtOutcome::AlreadyRemoved);
        }
        if invulnerable_to_base {
            return (false, BoatHurtOutcome::Invulnerable);
        }
        self.hurt_dir = -self.hurt_dir;
        self.hurt_time = BOAT_HURT_TIME;
        self.damage += amount * BOAT_HURT_MULTIPLIER;

        let destroy = (!attacker_instabuild && self.damage > BOAT_BREAK_THRESHOLD)
            || should_source_destroy;
        if destroy {
            self.removed = true;
            (true, BoatHurtOutcome::Destroyed { drop_item: do_entity_drops })
        } else if attacker_instabuild {
            self.removed = true;
            (true, BoatHurtOutcome::Discarded)
        } else {
            (true, BoatHurtOutcome::Damaged)
        }
    }

    /// `AbstractBoat.tick @79-112`: decays `hurtTime` and `damage` per tick.
    pub fn tick_decay(&mut self) {
        crate::basis::clock::COOLDOWN.cool(&mut self.hurt_time);
        if self.damage > 0.0f32 {
            self.damage -= BOAT_DAMAGE_DECAY;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoatPickTarget {
    pub aabb: Aabb,
    pub pick_radius: f32,
    pub is_pickable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoatPlaceResult {
    Pass,
    Fail,
    Success {
        pos: Vec3,
        yaw: f32,
        aabb: Aabb,
        spawned_server: bool,
        consumed: bool,
    },
}

/// `Item.getPlayerPOVHitResult` with `ClipContext.Block.OUTLINE` and caller fluid mode.
pub fn boat_pov_hit(
    world: &impl World,
    eye_pos: Vec3,
    yaw: f32,
    pitch: f32,
    block_interaction_range: f64,
    fluid_mode: ClipFluidMode,
) -> BlockHitResult {
    let view = math::calculate_view_vector(yaw, pitch);
    let end = Vec3::new(
        eye_pos.x + view.x * block_interaction_range,
        eye_pos.y + view.y * block_interaction_range,
        eye_pos.z + view.z * block_interaction_range,
    );
    interact::clip_blocks(eye_pos, end, fluid_mode, |cell| {
        let block = world.block(cell);
        let fh = if block.fluid.kind != FluidKind::Empty {
            block.fluid.surface_height(world, cell)
        } else {
            0.0
        };
        let is_source = block.fluid.raw_amount == Some(8);
        (&block.shape, None, fh, is_source)
    })
}

/// `BoatItem.use @0-264` + `BoatItem.getBoat @0-77`:
/// raycasts with `ClipContext.Fluid.ANY`, rejects if eyes lie inside an inflated pickable entity
/// box, spawns at the raw hit location with `yaw`, and checks `noCollision`.
#[allow(clippy::too_many_arguments)]
pub fn place_boat(
    world: &impl World,
    player_pos: Vec3,
    player_bb: Aabb,
    eye_height: f32,
    yaw: f32,
    pitch: f32,
    block_interaction_range: f64,
    has_infinite_materials: bool,
    is_client_side: bool,
    pick_targets: &[BoatPickTarget],
) -> BoatPlaceResult {
    let eye = interact::get_eye_position(player_pos, eye_height);
    let hit = boat_pov_hit(
        world,
        eye,
        yaw,
        pitch,
        block_interaction_range,
        ClipFluidMode::Any,
    );
    if !hit.is_hit() {
        return BoatPlaceResult::Pass;
    }

    let view = math::calculate_view_vector(yaw, pitch);
    let search_box = player_bb.expand(view.scale(BOAT_EYE_OBSTRUCTION_RANGE)).deflate(-1.0);
    // An eye inside an inflated pickable box stops the placement before the block is read.
    let blocked = pick_targets.iter().any(|t| {
        t.is_pickable && search_box.intersects(t.aabb) && t.aabb.deflate(-(t.pick_radius as f64)).contains(eye)
    });
    if blocked {
        return BoatPlaceResult::Pass;
    }

    let pos = hit.location();
    let aabb = boat_aabb(pos);
    if !world.no_collision(aabb, CollisionContext::empty(pos.y)) {
        return BoatPlaceResult::Fail;
    }

    BoatPlaceResult::Success {
        pos,
        yaw,
        aabb,
        spawned_server: !is_client_side,
        consumed: !is_client_side && !has_infinite_materials,
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BoatBody {
    pub boat: Boat,
    pub status: Option<BoatStatus>,
    pub old_status: Option<BoatStatus>,
    pub land_friction: f32,
    pub out_of_control_ticks: f32,
    pub water_level: f64,
    pub last_yd: f64,
    pub on_ground: bool,
    pub horizontal_collision: bool,
    pub no_gravity: bool,
    pub has_passenger: bool,
    pub paddle_left: bool,
    pub paddle_right: bool,
    pub hurt: BoatHurtState,
}

/// `Mth.floor(min)..Mth.ceil(max)` on one axis, widened by `grow` cells: the six bounds every
/// `AbstractBoat` scan below needs, from one rule. Each scan keeps the range its method asks for.
fn span(lo: f64, hi: f64, grow: i32) -> [i32; 2] { [math::floor(lo) - grow, math::ceil(hi) + grow] }

/// The cells three spans name, in the jar's `x`, `y`, `z` order: every scan below is this walk with
/// its own filter, so the loop nesting is written once.
fn cells(x: [i32; 2], y: [i32; 2], z: [i32; 2]) -> impl Iterator<Item = BlockPos> {
    (x[0]..x[1]).flat_map(move |x| (y[0]..y[1]).flat_map(move |y| (z[0]..z[1]).map(move |z| [x, y, z])))
}

// AbstractBoat.getGroundFriction @5-340
pub fn get_ground_friction(world: &impl World, position: Vec3) -> f32 {
    let bb = boat_aabb(position);
    let probe = Aabb::new(bb.min.x, bb.min.y - 0.001, bb.min.z, bb.max.x, bb.min.y, bb.max.z);
    let (xs, ys, zs) = (span(probe.min.x, probe.max.x, 1), span(probe.min.y, probe.max.y, 1), span(probe.min.z, probe.max.z, 1));
    let context = CollisionContext::empty(position.y);
    let (mut sum, mut count) = (0.0f32, 0i32);
    for pos in cells(xs, ys, zs) {
        // The corner column is skipped whole; an edge column keeps only its middle rows.
        let edges = i32::from(pos[0] == xs[0] || pos[0] == xs[1] - 1) + i32::from(pos[2] == zs[0] || pos[2] == zs[1] - 1);
        if edges == 2 || (edges > 0 && (pos[1] == ys[0] || pos[1] == ys[1] - 1)) { continue; }
        let offset = Vec3::new(pos[0] as f64, pos[1] as f64, pos[2] as f64);
        if world.block(pos).lily_pad || !world.collision_shape(pos, context).at(offset).intersects(probe) { continue; }
        sum += world.block(pos).friction;
        count += 1;
    }
    sum / (count as f32)
}

// AbstractBoat.isUnderwater @0-216
fn is_underwater(world: &impl World, bb: Aabb) -> Option<BoatStatus> {
    let top = bb.max.y + 0.001;
    let mut under_source = false;
    for pos in cells(span(bb.min.x, bb.max.x, 0), span(bb.max.y, top, 0), span(bb.min.z, bb.max.z, 0)) {
        let Some((height, source)) = water_at(world, pos) else { continue };
        if top < (pos[1] as f32 + height) as f64 {
            if !source { return Some(BoatStatus::UnderFlowingWater); }
            under_source = true;
        }
    }
    under_source.then_some(BoatStatus::UnderWater)
}

// AbstractBoat.checkInWater @0-220
fn check_in_water(world: &impl World, bb: Aabb, water_level: &mut f64) -> bool {
    let mut in_water = false;
    *water_level = -f64::MAX;
    for pos in cells(span(bb.min.x, bb.max.x, 0), span(bb.min.y, bb.min.y + 0.001, 0), span(bb.min.z, bb.max.z, 0)) {
        let Some((height, _)) = water_at(world, pos) else { continue };
        let surface = pos[1] as f32 + height;
        *water_level = (*water_level).max(surface as f64);
        in_water |= bb.min.y < surface as f64;
    }
    in_water
}

// AbstractBoat.getWaterLevelAbove @0-207
fn water_level_above(world: &impl World, bb: Aabb, last_yd: f64) -> f32 {
    let (xs, zs) = (span(bb.min.x, bb.max.x, 0), span(bb.min.z, bb.max.z, 0));
    let [y0, y1] = span(bb.max.y, bb.max.y - last_yd, 0);
    for y in y0..y1 {
        let h = cells(xs, [y, y + 1], zs).filter_map(|pos| water_at(world, pos).map(|(h, _)| h)).fold(0.0f32, f32::max);
        if h < 1.0f32 { return y as f32 + h; }
    }
    (y1 + 1) as f32
}

// AbstractBoat.getStatus @0-56
pub fn get_status(body: &mut BoatBody, world: &impl World) -> BoatStatus {
    let bb = boat_aabb(body.boat.position);
    if let Some(status) = is_underwater(world, bb) {
        body.water_level = bb.max.y;
        return status;
    }
    if check_in_water(world, bb, &mut body.water_level) {
        return BoatStatus::InWater;
    }
    let friction = get_ground_friction(world, body.boat.position);
    if friction > 0.0f32 {
        body.land_friction = friction;
        BoatStatus::OnLand
    } else {
        BoatStatus::InAir
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WaterEntry {
    Snap(f64),
    Blocked,
}

/// `AbstractBoat.floatBoat @52-66`: `(float)(getWaterLevelAbove() - getBbHeight()) + 0.101`.
pub fn water_entry_target(water_level_above: f32, bb_height: f32) -> f64 {
    (water_level_above - bb_height) as f64 + 0.101
}

/// `AbstractBoat.floatBoat @13-135`: air -> water entry transition.
pub fn water_entry(
    old_in_air: bool,
    status_in_air: bool,
    status_on_land: bool,
    water_level_above: f32,
    bb_height: f32,
    ceiling_clear: bool,
) -> Option<WaterEntry> {
    if !old_in_air || status_in_air || status_on_land {
        return None;
    }
    Some(if ceiling_clear {
        WaterEntry::Snap(water_entry_target(water_level_above, bb_height))
    } else {
        WaterEntry::Blocked
    })
}

// AbstractBoat.floatBoat @0-362
fn float_boat(body: &mut BoatBody, world: &impl World, player_controlling: bool) {
    let Some(status) = body.status else { return };
    let row = status.row();
    let lift = row.gravity.unwrap_or(if body.no_gravity { 0.0 } else { -BOAT.gravity });
    if body.old_status == Some(BoatStatus::InAir)
        && !matches!(status, BoatStatus::InAir | BoatStatus::OnLand)
    {
        // Air -> water: `water_entry` is the one rule; this only supplies what it reads.
        body.water_level = body.boat.position.y + BOAT_HEIGHT as f64;
        let bb = boat_aabb(body.boat.position);
        let wla = water_level_above(world, bb, body.last_yd);
        let target = water_entry_target(wla, BOAT_HEIGHT);
        let moved = bb.moved(Vec3::new(0.0, target - body.boat.position.y, 0.0));
        let clear = world.no_collision(moved, CollisionContext::empty(body.boat.position.y));
        if let Some(WaterEntry::Snap(y)) = water_entry(true, false, false, wla, BOAT_HEIGHT, clear) {
            body.boat.position.y = y;
            // v.multiply(1, 0, 1): preserves negative zero when falling.
            body.boat.velocity = body.boat.velocity.multiply(Vec3::new(1.0, 0.0, 1.0));
            body.last_yd = 0.0;
        }
        body.status = Some(BoatStatus::InWater);
        return;
    }
    let spring = match row.spring {
        Spring::Level => (body.water_level - body.boat.position.y) / (BOAT_HEIGHT as f64),
        Spring::Fixed(k) => k,
        Spring::None => 0.0,
    };
    let f = match row.drag {
        Drag::Constant(f) => f,
        Drag::Ground => {
            let friction = body.land_friction;
            if player_controlling { body.land_friction /= 2.0f32; }
            friction
        }
    };
    crate::basis::body::floating(&mut body.boat.velocity, &mut body.boat.delta_rotation, f, lift, spring);
}

/// `AbstractBoat.tick` (`@0-209`) + `Entity.move` (`maxUpStep = 0.0f`) +
/// `Entity.restituteMovementAfterCollisions` (`b = 0.0`).
/// Returns `true` if a passenger was ejected on this tick (`outOfControlTicks >= 60.0f` server-side).
pub fn tick_body(
    body: &mut BoatBody,
    world: &impl World,
    input: Controls,
    server_side: bool,
    player_controlling: bool,
    apply_controls: bool,
) -> bool {
    body.old_status = body.status;
    let status = get_status(body, world);
    body.status = Some(status);
    body.out_of_control_ticks = if status.row().submerged { body.out_of_control_ticks + 1.0f32 } else { 0.0f32 };
    let ejected = server_side && body.has_passenger && body.out_of_control_ticks >= 60.0f32;
    if ejected {
        body.has_passenger = false;
    }
    body.hurt.tick_decay();

    // Occupied-player boat is client-authoritative; server zeroes velocity instead of stepping physics.
    if server_side && player_controlling {
        body.boat.velocity = Vec3::default();
        return ejected;
    }

    if !player_controlling {
        body.paddle_left = false;
        body.paddle_right = false;
    }
    float_boat(body, world, player_controlling);
    if apply_controls {
        let (pl, pr) = control_boat(&mut body.boat, input);
        body.paddle_left = pl;
        body.paddle_right = pr;
    }

    // AbstractBoat.maxUpStep() == 0.0f: the sweep without step-up; Entity.move @546 ->
    // AbstractBoat.checkFallDamage @0-8 reads the velocity before restitution.
    body.last_yd = body.boat.velocity.y;
    let m = crate::basis::body::moves(world, boat_aabb(body.boat.position), &mut body.boat.position, &mut body.boat.velocity);
    body.horizontal_collision = m.horizontal();
    body.on_ground = m.below();
    ejected
}

/// `AbstractBoat.interact` (`@20-35`) + `AbstractBoat.canAddPassenger` (`@0-31`).
pub fn can_mount(
    out_of_control_ticks: f32,
    passengers_len: usize,
    eye_in_water: bool,
    sneaking: bool,
) -> bool {
    !sneaking && out_of_control_ticks < 60.0f32 && passengers_len < 2 && !eye_in_water
}

/// `Entity.startRiding` (`@106-110`): forces `Pose::Standing` without altering position, yaw, or sprint.
pub fn start_riding_pose() -> Pose {
    Pose::Standing
}

/// `Entity.addPassenger` (`@40-94`): a server-side player takes seat 0 when seat 0 is non-player.
pub fn add_passenger_seat<T: Copy>(
    seats: &mut Vec<T>,
    passenger: T,
    is_player: bool,
    is_seat_player: impl Fn(T) -> bool,
) -> bool {
    if seats.len() >= 2 {
        return false;
    }
    if is_player && !seats.is_empty() && !is_seat_player(seats[0]) {
        seats.insert(0, passenger);
    } else {
        seats.push(passenger);
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiderRotation {
    pub y_rot: f32,
    pub y_rot_o: f32,
    pub y_head_rot: f32,
    pub y_body_rot: f32,
}

/// `AbstractBoat.clampRotation` (`@0-64`).
pub fn clamp_rotation(hull_yaw: f32, mut rot: RiderRotation) -> RiderRotation {
    rot.y_body_rot = hull_yaw;
    let f = math::wrap_degrees(rot.y_rot - hull_yaw);
    let f1 = f.clamp(-105.0f32, 105.0f32);
    rot.y_rot_o += f1 - f;
    rot.y_rot = (rot.y_rot + f1) - f;
    rot.y_head_rot = rot.y_rot;
    rot
}

/// `AbstractBoat.positionRider` (`@6-45`): applies `delta_rotation` and `clamp_rotation`
/// unless the rider is in `CAN_TURN_IN_BOATS` (`minecraft:breeze` only in 26.2).
pub fn position_rider_rotation(
    hull_yaw: f32,
    delta_rotation: f32,
    mut rot: RiderRotation,
    can_turn_in_boats: bool,
) -> RiderRotation {
    if !can_turn_in_boats {
        rot.y_rot += delta_rotation;
        rot.y_head_rot += delta_rotation;
        rot = clamp_rotation(hull_yaw, rot);
    }
    rot
}

/// `Entity.getCollisionHorizontalEscapeVector` (`@0-81`).
pub fn collision_horizontal_escape_vector(a: f64, b: f64, yaw: f32) -> Vec3 {
    let d5 = (a + b + (1.0e-5f32 as f64)) / 2.0;
    let (sin, f1) = math::sin_cos_degrees(yaw);
    let f = -sin;
    let f2 = f.abs().max(f1.abs());
    Vec3::new((f as f64 * d5) / (f2 as f64), 0.0, (f1 as f64 * d5) / (f2 as f64))
}

pub use crate::dismount::{block_floor_height, is_block_floor_valid};

/// `AbstractBoat.getDismountLocationForPassenger` (`@0-271`) with player poses
/// `[Standing, Crouching, Swimming]`. Returns `(exit_pos, Some(new_pose))` on candidate
/// success, or `(boat_center_max_y, None)` on fallback / water below.
pub fn dismount_location(
    world: &impl World,
    boat_pos: Vec3,
    rider_yaw: f32,
    rider_width: f32,
) -> (Vec3, Option<Pose>) {
    let sqrt2 = 2.0f32.sqrt();
    let escape = collision_horizontal_escape_vector(
        (BOAT_WIDTH * sqrt2) as f64,
        rider_width as f64,
        rider_yaw,
    );
    let exit_x = boat_pos.x + escape.x;
    let exit_z = boat_pos.z + escape.z;
    let boat_bb = boat_aabb(boat_pos);
    let candidate_pos = block_pos(Vec3::new(exit_x, boat_bb.max.y, exit_z));
    let below = [candidate_pos[0], candidate_pos[1] - 1, candidate_pos[2]];

    if world.fluid_block(below).fluid.kind != FluidKind::Water {
        if let Some((pos, pose)) = crate::dismount::clear_pose(
            world, rider_width, [exit_x, exit_z], [candidate_pos, below],
        ) {
            return (pos, Some(pose));
        }
    }

    (Vec3::new(boat_pos.x, boat_bb.max.y, boat_pos.z), None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Block, BoxWorld, Fluid, FluidFlowBlock};

    /// A level-8 water source, the cell the surface row fills a layer of: `amount / 9` is the
    /// height it carries.
    fn water_source_block() -> Block {
        Block {
            air: false,
            fluid: Fluid { kind: FluidKind::Water, raw_amount: Some(8), raw_falling: Some(false), ..Fluid::default() },
            fluid_flow: Some(FluidFlowBlock::default()),
            ..Block::default()
        }
    }

    /// The one row `tests/data/boat.tsv` has no scene for: the hull straddles the surface.
    ///
    /// The five Mojang `BOAT_STATUS` captures are all `ON_LAND`, and the table's water scenes are
    /// **submerged**, so `is_underwater` answers them and `check_in_water`'s true branch never runs —
    /// the `water_level` `float_boat` reads to compute its spring has no row at all. Here water
    /// fills only column `y = 63` and the hull's bottom sits on it, so `is_underwater` scans `y = 64`
    /// (air) and finds nothing, and `check_in_water` decides both the status and the level.
    ///
    /// Provenance: **ours**. It pins that `check_in_water` and `getWaterLevelAbove` cannot drift
    /// apart, but it cannot prove either matches vanilla. Every other case this module once carried
    /// is a row of the table, verbatim (`tests/boat_witness.rs`).
    #[test]
    fn a_hull_at_the_surface_is_in_water_and_its_level_is_the_surface() {
        let mut world = BoxWorld::default();
        world.fill([90, 60, 90], [110, 63, 110], water_source_block());
        let surface = 63.0f32 + 8.0f32 / 9.0f32; // one level-8 source: its own height is amount/9
        let hull = |y: f64| BoatBody {
            boat: Boat { position: Vec3::new(100.5, y, 100.5), ..Boat::default() },
            ..BoatBody::default()
        };
        let mut b = hull(surface as f64 - BOAT_HEIGHT as f64);
        assert_eq!(get_status(&mut b, &world), BoatStatus::InWater);
        assert_eq!(b.water_level.to_bits(), (surface as f64).to_bits(), "the level is the surface, not the hull");
        assert!(b.water_level > b.boat.position.y, "the hull floats in it");

        // The same boat one block higher is above the surface: nothing to float on.
        let mut b = hull(64.5);
        assert_ne!(get_status(&mut b, &world), BoatStatus::InWater);
        assert_eq!(b.water_level.to_bits(), (-f64::MAX).to_bits(), "the sentinel, as the capture row has it");
    }
}

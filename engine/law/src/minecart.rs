//! Isolated `OldMinecartBehavior` minecart rail and motion law (Mojang 26.2,
//! `FeatureFlags.MINECART_IMPROVEMENTS` off — the vanilla default).
//!
//! References in Mojang 26.2 server bytecode:
//! - `AbstractMinecart.<init>` (`@16-50`), `FeatureFlags.DEFAULT_FLAGS` (`@104-111`)
//! - `AbstractMinecart.tick` (`@0-92`), `applyNaturalSlowdown` (`@946-966`),
//!   `comeOffTrack` (`@694-744`), `getDefaultGravity` (`@476-484`), `exits` (`lambda$static$0`)
//! - `OldMinecartBehavior.tick` (`@58-240`), `moveAlongTrack` (`@242-970`),
//!   `getPos` (`@1140-1359`), `getPosOffs` (`@972-1138`), `getSlowdownFactor` (`@1533-1542`)

use crate::basis::cell::{StateId, WorldMut};
use crate::{math, BlockPos, Vec3};

/// `RailShape` ordinals 0..=9 (`RailShape`); slopes are `2..=5`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RailShape {
    NorthSouth = 0,
    EastWest = 1,
    AscendingEast = 2,
    AscendingWest = 3,
    AscendingNorth = 4,
    AscendingSouth = 5,
    SouthEast = 6,
    SouthWest = 7,
    NorthWest = 8,
    NorthEast = 9,
}

/// One row per `RailShape`: the exit pair, whether it ascends, the horizontal its slope
/// gravity pushes along, the axis of its straight run, and its property name.
/// A new shape is a new line here; the four consumers (`exits`, `is_slope`, the slope
/// gravity and the powered wall push) read these columns and never the name.
#[derive(Clone, Copy, Debug)]
pub struct RailRow {
    /// `EXITS` entry A, already carrying the `.below()` step of a slope side.
    pub a: BlockPos,
    pub b: BlockPos,
    /// `RailShape.isSlope()`.
    pub rise: bool,
    /// Unit horizontal of the downhill pull; zero for a shape that does not rise.
    pub fall: [i32; 2],
    /// Unit axis of the straight run the wall push reads; zero when there is no such run.
    pub wall: [i32; 3],
    /// The `shape` property value in the state table.
    pub name: &'static str,
}

const RAIL_ROWS: [RailRow; 10] = [
    // NorthSouth
    RailRow { a: [0, 0, -1], b: [0, 0, 1], rise: false, fall: [0, 0], wall: [0, 0, 1], name: "north_south" },
    // EastWest
    RailRow { a: [-1, 0, 0], b: [1, 0, 0], rise: false, fall: [0, 0], wall: [1, 0, 0], name: "east_west" },
    // AscendingEast
    RailRow { a: [-1, -1, 0], b: [1, 0, 0], rise: true, fall: [-1, 0], wall: [0, 0, 0], name: "ascending_east" },
    // AscendingWest
    RailRow { a: [-1, 0, 0], b: [1, -1, 0], rise: true, fall: [1, 0], wall: [0, 0, 0], name: "ascending_west" },
    // AscendingNorth
    RailRow { a: [0, 0, -1], b: [0, -1, 1], rise: true, fall: [0, 1], wall: [0, 0, 0], name: "ascending_north" },
    // AscendingSouth
    RailRow { a: [0, -1, -1], b: [0, 0, 1], rise: true, fall: [0, -1], wall: [0, 0, 0], name: "ascending_south" },
    // SouthEast
    RailRow { a: [0, 0, 1], b: [1, 0, 0], rise: false, fall: [0, 0], wall: [0, 0, 0], name: "south_east" },
    // SouthWest
    RailRow { a: [0, 0, 1], b: [-1, 0, 0], rise: false, fall: [0, 0], wall: [0, 0, 0], name: "south_west" },
    // NorthWest
    RailRow { a: [0, 0, -1], b: [-1, 0, 0], rise: false, fall: [0, 0], wall: [0, 0, 0], name: "north_west" },
    // NorthEast
    RailRow { a: [0, 0, -1], b: [1, 0, 0], rise: false, fall: [0, 0], wall: [0, 0, 0], name: "north_east" },
];

impl RailShape {
    /// The row. The enum's ordinal is the row index and the state table's property order.
    pub const fn row(self) -> RailRow {
        RAIL_ROWS[self as usize]
    }

    /// `AbstractMinecart.lambda$static$0` (`EXITS` map):
    /// exit pairs from unit horizontal vectors and their `.below()` variants.
    pub const fn exits(self) -> (BlockPos, BlockPos) {
        let row = self.row();
        (row.a, row.b)
    }

    /// `RailShape.isSlope()`: true for the four ascending shapes.
    #[inline]
    pub const fn is_slope(self) -> bool {
        self.row().rise
    }
}

/// Evaluated rail state at one block position (`BaseRailBlock.isRail` = `BlockTags.RAILS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailInfo {
    pub shape: RailShape,
    pub powered: bool,
    pub is_powered_rail: bool,
}

impl RailShape {
    /// Ordinal order, which is the state table's `shape` property order.
    const ALL: [RailShape; 10] = [
        RailShape::NorthSouth, RailShape::EastWest, RailShape::AscendingEast, RailShape::AscendingWest,
        RailShape::AscendingNorth, RailShape::AscendingSouth, RailShape::SouthEast, RailShape::SouthWest,
        RailShape::NorthWest, RailShape::NorthEast,
    ];

    /// The `shape` property value the state table holds for this shape.
    pub const fn property(self) -> &'static str {
        self.row().name
    }

    /// The shape a `shape` property value names: the inverse of [`property`](Self::property).
    pub fn of_property(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|shape| shape.property() == value)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Minecart {
    pub position: Vec3,
    pub velocity: Vec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CartConditions {
    pub in_water: bool,
    pub no_gravity: bool,
    /// `Entity.isVehicle()` (has passengers): move factor `0.75` and slowdown `0.997`
    /// instead of `1.0` / `0.96`.
    pub occupied: bool,
    /// Used by `comeOffTrack` (post-collision `onGround()`).
    pub on_ground: bool,
    /// `ServerPlayer.getLastClientMoveIntent()`; `None` if no `ServerPlayer` first passenger.
    pub passenger_intent: Option<Vec3>,
}

/// Slope acceleration per tick (`OldMinecartBehavior.moveAlongTrack @113`).
pub const SLOPE_ACCEL: f64 = 0.0078125;
/// Water slope multiplier (`OldMinecartBehavior.moveAlongTrack @128-134`, `0.2`, not `0.5`).
pub const WATER_SLOPE_FACTOR: f64 = 0.2;
/// `OldMinecartBehavior.getMaxSpeed` on land.
pub const MAX_SPEED_LAND: f64 = 0.4;
/// `OldMinecartBehavior.getMaxSpeed` in water.
pub const MAX_SPEED_WATER: f64 = 0.2;
/// `OldMinecartBehavior.getSlowdownFactor` when empty (`!isVehicle()`).
pub const SLOWDOWN_EMPTY: f64 = 0.96;
/// `OldMinecartBehavior.getSlowdownFactor` when occupied (`isVehicle()`).
pub const SLOWDOWN_OCCUPIED: f64 = 0.997;
/// `OldMinecartBehavior` rail-top vertical offset (`blockY + 0.0625`).
pub const RAIL_TOP_OFFSET: f64 = 0.0625;
/// Powered golden-rail boost magnitude (`0.06`) and speed gate (`> 0.01`).
pub const POWERED_BOOST: f64 = 0.06;
pub const POWERED_BOOST_MIN_SPEED: f64 = 0.01;
/// Powered golden-rail push away from an adjacent redstone conductor at rest.
pub const WALL_PUSH_SPEED: f64 = 0.02;
/// Unpowered golden-rail stop threshold (`< 0.03`).
pub const BRAKE_STOP_SPEED: f64 = 0.03;

/// `Mth.clamp(double, double, double)`.
#[inline]
fn clamp_f64(v: f64, min: f64, max: f64) -> f64 {
    if v < min {
        min
    } else {
        v.min(max)
    }
}

fn rail_at_position(world: &impl WorldMut, position: Vec3) -> (BlockPos, Option<RailInfo>) {
    let mut pos = crate::world::block_pos(position);
    if rails_tag_below(world, pos) {
        pos[1] -= 1;
    }
    (pos, rail_at(world, pos))
}

/// `BaseRailBlock`'s evaluated rail: `None` unless the cell is in `BlockTags.RAILS`. The rail row
/// is the rail's, so the decode lives here and `cell` never learns a rail shape.
pub fn rail_info(state: StateId) -> Option<RailInfo> {
    let (name, shape) = (state.block().name(), state.get("shape")?);
    let is_powered_rail = name == "powered_rail";
    let is_rail = is_powered_rail || matches!(name, "rail" | "detector_rail" | "activator_rail");
    is_rail.then(|| RailInfo {
        shape: RailShape::of_property(shape).expect("a rail's shape"),
        powered: state.get("powered") == Some("true"),
        is_powered_rail,
    })
}

/// `BlockGetter.getBlockState(pos).is(BlockTags.RAILS)`, the rail law's rail at the cell.
pub fn rail_at(world: &impl WorldMut, pos: BlockPos) -> Option<RailInfo> { rail_info(world.cell(pos)) }

/// `BlockGetter.getBlockState(pos.below()).is(BlockTags.RAILS)`.
pub fn rails_tag_below(world: &impl WorldMut, pos: BlockPos) -> bool {
    rail_at(world, [pos[0], pos[1] - 1, pos[2]]).is_some()
}

/// The rail line's two ends in world space: `blockX + 0.5 + a[0]/2` on x and z, and
/// `blockY + 0.0625 + a[1]/2` on y — the straight run a cart is snapped to and sampled along.
fn line([bx, by, bz]: BlockPos, shape: RailShape) -> (Vec3, Vec3) {
    let (a, b) = shape.exits();
    let end = |e: BlockPos| Vec3::new(
        bx as f64 + 0.5 + e[0] as f64 * 0.5,
        by as f64 + RAIL_TOP_OFFSET + e[1] as f64 * 0.5,
        bz as f64 + 0.5 + e[2] as f64 * 0.5,
    );
    (end(a), end(b))
}

/// The line parameter a point projects to. `getPos @1140` and `moveAlongTrack @634` ask it the
/// same three ways: a run that falls along one axis reads that axis's own offset, a diagonal
/// reads the doubled dot product.
fn line_t(x: f64, z: f64, (a, b): (Vec3, Vec3), [bx, _, bz]: BlockPos) -> f64 {
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    if dx == 0.0 {
        z - bz as f64
    } else if dz == 0.0 {
        x - bx as f64
    } else {
        ((x - a.x) * dx + (z - a.z) * dz) * 2.0
    }
}

/// The cart's own row: the speed its move is clamped to (`getMaxSpeed`), the friction it keeps
/// each tick (`getSlowdownFactor`), and the factor an occupied cart's move takes.
struct CartRow {
    max_speed: f64,
    slowdown: f64,
    move_scale: f64,
}

impl CartConditions {
    fn row(self) -> CartRow {
        CartRow {
            max_speed: if self.in_water { MAX_SPEED_WATER } else { MAX_SPEED_LAND },
            slowdown: if self.occupied { SLOWDOWN_OCCUPIED } else { SLOWDOWN_EMPTY },
            move_scale: if self.occupied { 0.75 } else { 1.0 },
        }
    }
}

impl Minecart {
    /// Steps one server tick of `OldMinecartBehavior` motion (collision-free; caller supplies
    /// `c.on_ground` for `comeOffTrack`).
    pub fn tick(&mut self, world: &impl WorldMut, c: CartConditions) {
        if !c.no_gravity {
            crate::basis::body::MINECART.gravity(&mut self.velocity, c.in_water);
        }
        let (rail_pos, rail) = rail_at_position(world, self.position);
        match rail {
            Some(rail) => self.move_along_track(world, rail, rail_pos, c),
            None => self.come_off_track(c),
        }
    }

    /// `OldMinecartBehavior.moveAlongTrack` (`@242-970`).
    fn move_along_track(
        &mut self,
        world: &impl WorldMut,
        rail: RailInfo,
        rail_pos: BlockPos,
        c: CartConditions,
    ) {
        let [bx, by, bz] = rail_pos;
        let pre = self.get_pos(world, self.position.x, self.position.y, self.position.z);
        let mut target_y = by as f64;
        let powered = rail.is_powered_rail && rail.powered;
        let mut brake = rail.is_powered_rail && !rail.powered;

        // Slope gravity (@113-287): the row says which horizontal pulls and whether the
        // exit sits one block up; a flat shape touches no axis, so its zero signs survive.
        let mut slope = SLOPE_ACCEL;
        if c.in_water {
            slope *= WATER_SLOPE_FACTOR;
        }
        let row = rail.shape.row();
        if row.fall[0] != 0 {
            self.velocity.x += row.fall[0] as f64 * slope;
        }
        if row.fall[1] != 0 {
            self.velocity.z += row.fall[1] as f64 * slope;
        }
        if row.rise {
            target_y += 1.0;
        }

        // Rail-line velocity projection (@287-459).
        let (a, b) = rail.shape.exits();
        let mut dx = (b[0] - a[0]) as f64;
        let mut dz = (b[2] - a[2]) as f64;
        let exit_len = (dx * dx + dz * dz).sqrt();
        let dot = self.velocity.x * dx + self.velocity.z * dz;
        if dot < 0.0 {
            dx = -dx;
            dz = -dz;
        }
        let speed = 2.0f64.min(self.velocity.horizontal_sqr().sqrt());
        self.velocity = Vec3::new(speed * dx / exit_len, self.velocity.y, speed * dz / exit_len);

        // Passenger steer (@449-581): ServerPlayer move intent adds 0.001 when h^2 < 0.01
        // and cancels the unpowered golden-rail brake.
        if let Some(intent) = c.passenger_intent {
            if intent.length_sqr() > 0.0 && self.velocity.horizontal_sqr() < 0.01 {
                self.velocity.x += intent.x * 0.001;
                self.velocity.z += intent.z * 0.001;
                brake = false;
            }
        }

        // Unpowered golden-rail brake (@583-631).
        if brake {
            let h = self.velocity.horizontal_sqr().sqrt();
            if h < BRAKE_STOP_SPEED {
                self.velocity = Vec3::default();
            } else {
                self.velocity = Vec3::new(
                    self.velocity.x * 0.5,
                    self.velocity.y * 0.0,
                    self.velocity.z * 0.5,
                );
            }
        }

        // Exit-line snap before move (@634-834).
        let ends = line(rail_pos, rail.shape);
        let t = line_t(self.position.x, self.position.z, ends, rail_pos);
        let (p, q) = ends;
        self.position = Vec3::new(p.x + (q.x - p.x) * t, target_y, p.z + (q.z - p.z) * t);

        // Clamped move (@837-919): occupied carts move at 0.75x; velocity itself is NOT clamped.
        let row = c.row();
        let mv = Vec3::new(
            clamp_f64(row.move_scale * self.velocity.x, -row.max_speed, row.max_speed),
            0.0,
            clamp_f64(row.move_scale * self.velocity.z, -row.max_speed, row.max_speed),
        );
        self.position = self.position.plus(mv);

        // Raised slope-exit y snap (@922-1094).
        let cur_x = math::floor(self.position.x);
        let cur_z = math::floor(self.position.z);
        if a[1] != 0 && cur_x - bx == a[0] && cur_z - bz == a[2] {
            self.position.y += a[1] as f64;
        } else if b[1] != 0 && cur_x - bx == b[0] && cur_z - bz == b[2] {
            self.position.y += b[1] as f64;
        }

        // Natural slowdown (@1097-1109 + AbstractMinecart.applyNaturalSlowdown @946-966).
        self.velocity = Vec3::new(
            self.velocity.x * row.slowdown,
            self.velocity.y * 0.0,
            self.velocity.z * row.slowdown,
        );
        if c.in_water {
            crate::basis::body::MINECART.inertia(&mut self.velocity);
        }

        // Rail-height y adjust (@1112-1237).
        let post = self.get_pos(world, self.position.x, self.position.y, self.position.z);
        if let (Some(post), Some(pre)) = (post, pre) {
            let dy = (pre.y - post.y) * 0.05;
            let h = self.velocity.horizontal_sqr().sqrt();
            if h > 0.0 {
                let k = (h + dy) / h;
                self.velocity.x *= k;
                self.velocity.z *= k;
            }
            self.position.y = post.y;
        }

        // Block-crossing velocity redirect (@1235-1320).
        let nx = math::floor(self.position.x);
        let nz = math::floor(self.position.z);
        if nx != bx || nz != bz {
            let h = self.velocity.horizontal_sqr().sqrt();
            self.velocity = Vec3::new(
                h * (nx - bx) as f64,
                self.velocity.y,
                h * (nz - bz) as f64,
            );
        }

        // Powered golden-rail boost or wall push (@1321-1528).
        if powered {
            let h = self.velocity.horizontal_sqr().sqrt();
            if h > POWERED_BOOST_MIN_SPEED {
                self.velocity = self.velocity.plus(Vec3::new(
                    self.velocity.x / h * POWERED_BOOST,
                    0.0,
                    self.velocity.z / h * POWERED_BOOST,
                ));
            } else {
                // Only a straight shape has a wall to push off; the row carries its axis.
                let [ax, ay, az] = rail.shape.row().wall;
                if ax == 0 && az == 0 {
                    return;
                }
                let dir = if world.is_redstone_conductor([bx - ax, by - ay, bz - az]) {
                    1.0
                } else if world.is_redstone_conductor([bx + ax, by + ay, bz + az]) {
                    -1.0
                } else {
                    return;
                };
                let mut vx = self.velocity.x;
                let mut vz = self.velocity.z;
                if ax != 0 {
                    vx = dir * WALL_PUSH_SPEED;
                } else {
                    vz = dir * WALL_PUSH_SPEED;
                }
                self.velocity = Vec3::new(vx, self.velocity.y, vz);
            }
        }
    }

    /// `AbstractMinecart.comeOffTrack` (`@694-744`).
    pub fn come_off_track(&mut self, c: CartConditions) {
        let max_speed = c.row().max_speed;
        self.velocity.x = clamp_f64(self.velocity.x, -max_speed, max_speed);
        self.velocity.z = clamp_f64(self.velocity.z, -max_speed, max_speed);
        if c.on_ground {
            self.velocity = self.velocity.scale(0.5);
        }
        self.position = self.position.plus(self.velocity);
        if !c.on_ground {
            self.velocity = crate::basis::body::MINECART.friction_drag(self.velocity, self.velocity.y, 1.0);
        }
    }

    /// `OldMinecartBehavior.getPos` (`@1140-1359`): projects `(x, y, z)` onto the rail line at
    /// `blockY + 0.0625`, lifting slopes so the low end sits at `blockY + 0.0625`.
    pub fn get_pos(&self, world: &impl WorldMut, x: f64, y: f64, z: f64) -> Option<Vec3> {
        let (pos, rail) = rail_at_position(world, Vec3::new(x, y, z));
        let (a, b) = line(pos, rail?.shape);
        let t = line_t(x, z, (a, b), pos);
        let dy = (b.y - a.y) * 2.0;
        let mut py = a.y + dy * t;
        if dy < 0.0 {
            py += 1.0;
        } else if dy > 0.0 {
            py += 0.5;
        }
        Some(Vec3::new(a.x + (b.x - a.x) * t, py, a.z + (b.z - a.z) * t))
    }

    /// `OldMinecartBehavior.getPosOffs` (`@972-1138`): samples `getPos` shifted by `offset`
    /// along the unit rail exit tangent.
    pub fn get_pos_offs(
        &self,
        world: &impl WorldMut,
        mut x: f64,
        mut y: f64,
        mut z: f64,
        offset: f64,
    ) -> Option<Vec3> {
        let (pos, rail) = rail_at_position(world, Vec3::new(x, y, z));
        let rail = rail?;
        let [bx, by, bz] = pos;
        y = if rail.shape.is_slope() { (by + 1) as f64 } else { by as f64 };
        let (a, b) = rail.shape.exits();
        let (dx, dz) = ((b[0] - a[0]) as f64, (b[2] - a[2]) as f64);
        let len = (dx * dx + dz * dz).sqrt();
        x += dx / len * offset;
        z += dz / len * offset;
        let (fx, fz) = (math::floor(x), math::floor(z));
        if a[1] != 0 && fx - bx == a[0] && fz - bz == a[2] {
            y += a[1] as f64;
        } else if b[1] != 0 && fx - bx == b[0] && fz - bz == b[2] {
            y += b[1] as f64;
        }
        self.get_pos(world, x, y, z)
    }
}

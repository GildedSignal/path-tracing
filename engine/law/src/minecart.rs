//! Isolated `OldMinecartBehavior` minecart rail and motion law (Mojang 26.2,
//! `FeatureFlags.MINECART_IMPROVEMENTS` off — the vanilla default).
//!
//! References in Mojang 26.2 server bytecode:
//! - `AbstractMinecart.<init>` (`@16-50`), `FeatureFlags.DEFAULT_FLAGS` (`@104-111`)
//! - `AbstractMinecart.tick` (`@0-92`), `applyNaturalSlowdown` (`@946-966`),
//!   `comeOffTrack` (`@694-744`), `getDefaultGravity` (`@476-484`), `exits` (`lambda$static$0`)
//! - `OldMinecartBehavior.tick` (`@58-368`, and `@173-341` is the facing), `moveAlongTrack`
//!   (`@242-970`), `getPos` (`@1140-1359`), `getPosOffs` (`@972-1138`), `getSlowdownFactor`
//!   (`@1533-1542`), `pushAndPickupEntities` (`@0-242`)
//! - `AbstractMinecart.push` (`@0-202`), `pushOtherMinecart` (`@0-188`),
//!   `activateMinecart` (`@616-620`), `getMaxSpeed` (`@608-616`)
//! - the four `activateMinecart` overrides: `Minecart` (`@65-92`), `MinecartTNT` (`@0-17`),
//!   `MinecartHopper` (`@0-27`), `MinecartCommandBlock` (`@0-35`)
//! - `MinecartFurnace.tick` (`@49-110`, the fuel's one draw is `@61-110`), `getMaxSpeed` (`@105-123`),
//!   `applyNaturalSlowdown` (`@136-177`), `calculateNewPushAlong` (`@177-208`),
//!   `addFuel` (`@227-261`), `<init>` (`@6-18`: an empty tank and a zero push)
//!
//! Two parts of a cart's tick are another module's and are named here so a reader does not look
//! for them: the activator rail's *question* is this module's ([`CartKind::activation`]), but the
//! rail's own power state is the block's, and `DetectorRailBlock` (`block_hooks`, `sensors`) is
//! the cell's law — a cart on a rail does nothing to it.
//!
//! `NewMinecartBehavior` is *not* ported, and that is a decision rather than a gap: a world runs it
//! only when `AbstractMinecart.useExperimentalMovement` (`@1393-1401`) finds the flag, and a
//! vanilla 26.2 world does not enable it. Its three differences at the edges this module touches
//! are named where they would change an answer — the rail cell is `y - 0.1 - 9.999999747378752E-6`
//! rather than `y - 1` (`getCurrentBlockPosOrRailBelow` `@25-113`), the cart-cart direction is the
//! pusher's own movement rather than the two positions', and its `0.8f` facing gate is dropped
//! (`pushOtherMinecart` `@0-141`).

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
    /// `state.is(Blocks.POWERED_RAIL)`: the only block whose `powered` is a brake or a boost, and
    /// the gate `getRedstoneDirection` opens on.
    pub is_powered_rail: bool,
    /// `state.is(Blocks.ACTIVATOR_RAIL)`: the one rail a cart answers rather than rides — its
    /// question is [`CartKind::activation`], asked by `OldMinecartBehavior.tick` after the move.
    pub activator: bool,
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

/// The seven `EntityType` minecart kinds, in the registry's order (`minecart`, `chest_minecart`,
/// `furnace_minecart`, `hopper_minecart`, `tnt_minecart`, `command_block_minecart`,
/// `spawner_minecart`).
///
/// Everything that tells the kinds apart in this law is a column of [`KIND_ROWS`]: whether it is
/// rideable (the box's pickup law reads it), whether it is a furnace (the cart-cart push and the
/// slowdown read it), the two factors `getMaxSpeed`'s override multiplies by, and what
/// `activateMinecart` does on a powered and on an unpowered activator rail. A new kind is a line
/// there; no branch in this module names a kind.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CartKind {
    /// `Minecart`: the rideable cart, and the only kind whose `activateMinecart` ejects.
    #[default]
    Rideable = 0,
    Chest = 1,
    Furnace = 2,
    Hopper = 3,
    Tnt = 4,
    CommandBlock = 5,
    Spawner = 6,
}

/// What a cart's `activateMinecart` asks for, handed the activator rail's `powered` state by
/// `OldMinecartBehavior.tick` (`@119-162`). `Nothing` is the base body's bare return.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    /// `AbstractMinecart.activateMinecart` (`@616-620`): nothing at all.
    Nothing,
    /// `Minecart.activateMinecart` (`@65-92`): `ejectPassengers()`, and — when `hurtTime` is zero
    /// — the shake (`hurtDir = -hurtDir`, `hurtTime = 10`, `damage = 50.0F`). This law holds no
    /// hurt fields (`VehicleEntity`'s three live in `boat`, one row apart), so the shake is named
    /// here rather than returned; whoever holds them reads the same offsets.
    Eject,
    /// `MinecartTNT.activateMinecart` (`@0-17`): `primeFuse(null)` when the fuse has not started.
    Prime,
    /// `MinecartHopper.activateMinecart` (`@0-27`): `setEnabled(!powered)`.
    SetEnabled(bool),
    /// `MinecartCommandBlock.activateMinecart` (`@0-35`): `performCommand`, at most once per four
    /// ticks (`tickCount - lastActivated >= 4`).
    Command,
}

/// One row per kind, in registration order.
#[derive(Clone, Copy, Debug)]
struct KindRow {
    /// `AbstractMinecart.isRideable` (`@1403-1408`, `false`) and `Minecart.isRideable` (`true`).
    rideable: bool,
    /// `AbstractMinecart.isFurnace` (`@1408-1413`, `false`) and `MinecartFurnace.isFurnace` (`true`).
    furnace: bool,
    /// `MinecartFurnace.getMaxSpeed` (`@0-28`) multiplies the cart's own `getMaxSpeed` by `0.75`
    /// in water and `0.5` on land; every other kind keeps it, so their two columns are `1.0`.
    speed_water: f64,
    speed_land: f64,
    /// `activateMinecart` on a powered and on an unpowered activator rail.
    powered: Activation,
    unpowered: Activation,
}

const KIND_ROWS: [KindRow; 7] = [
    // Minecart: rideable; a powered activator rail ejects its passenger.
    KindRow { rideable: true, furnace: false, speed_water: 1.0, speed_land: 1.0,
        powered: Activation::Eject, unpowered: Activation::Nothing },
    // MinecartChest: AbstractMinecartContainer overrides none of the three.
    KindRow { rideable: false, furnace: false, speed_water: 1.0, speed_land: 1.0,
        powered: Activation::Nothing, unpowered: Activation::Nothing },
    // MinecartFurnace: half speed on land, three quarters in water.
    KindRow { rideable: false, furnace: true, speed_water: 0.75, speed_land: 0.5,
        powered: Activation::Nothing, unpowered: Activation::Nothing },
    // MinecartHopper: the activator rail writes `enabled`, so a powered one disables the hopper.
    KindRow { rideable: false, furnace: false, speed_water: 1.0, speed_land: 1.0,
        powered: Activation::SetEnabled(false), unpowered: Activation::SetEnabled(true) },
    // MinecartTNT: primed by a powered activator rail, never un-primed by one.
    KindRow { rideable: false, furnace: false, speed_water: 1.0, speed_land: 1.0,
        powered: Activation::Prime, unpowered: Activation::Nothing },
    // MinecartCommandBlock: run at most once per four ticks.
    KindRow { rideable: false, furnace: false, speed_water: 1.0, speed_land: 1.0,
        powered: Activation::Command, unpowered: Activation::Nothing },
    // MinecartSpawner: no override.
    KindRow { rideable: false, furnace: false, speed_water: 1.0, speed_land: 1.0,
        powered: Activation::Nothing, unpowered: Activation::Nothing },
];

impl CartKind {
    const ALL: [CartKind; 7] = [
        CartKind::Rideable,
        CartKind::Chest,
        CartKind::Furnace,
        CartKind::Hopper,
        CartKind::Tnt,
        CartKind::CommandBlock,
        CartKind::Spawner,
    ];

    const fn row(self) -> KindRow {
        KIND_ROWS[self as usize]
    }

    /// The kinds, in registration order: the state table's `EntityType` order and this table's.
    pub const fn all() -> [CartKind; 7] {
        Self::ALL
    }

    /// `AbstractMinecart.isRideable`, overridden only by `Minecart`.
    pub const fn is_rideable(self) -> bool {
        self.row().rideable
    }

    /// `AbstractMinecart.isFurnace`, overridden only by `MinecartFurnace`.
    pub const fn is_furnace(self) -> bool {
        self.row().furnace
    }

    /// What this kind does on an activator rail.
    pub const fn activation(self, powered: bool) -> Activation {
        if powered {
            self.row().powered
        } else {
            self.row().unpowered
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Minecart {
    pub position: Vec3,
    pub velocity: Vec3,
}

/// `OldMinecartBehavior.tick` (`@173-341`): a cart's facing is its own displacement's angle, so the
/// rail run writes it and the cart's push reads it ([`push`]'s `0.8f` gate). The two fields are
/// `Entity`'s rotation and `AbstractMinecart.flipped`; the pitch is set to zero by the same block and
/// read by nobody, so it is not held.
///
/// The about-face is the jar's own: a turn of `170` degrees or more flips the sprite instead of
/// spinning it, which is why a cart leaving on tick 1 reads `360` (the spawn `0` turned round) and
/// why its `FlippedRotation` goes true. A displaced cart keeps the facing it had while its move is
/// under [`FACE_MOVE_SQR`], so the cart crawling to the top of a rise stands still long enough to
/// turn only when it starts rolling back.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Facing {
    /// `Entity.getYRot()` in degrees.
    pub yaw: f32,
    /// `AbstractMinecart.isFlipped()`: the sprite faces the other way.
    pub flipped: bool,
}

impl Facing {
    /// `AbstractMinecart.<init>` (`@16-50`, `flipped = false`) with the rotation a body is created
    /// at: `EntityType.create` leaves `0`, and a `/summon`'s `Rotation` tag or the spawner's yaw
    /// writes the other number (`Entity.snapTo`). A body therefore starts facing the way it was
    /// placed, not the way it will move.
    pub const fn summoned(yaw: f32) -> Self {
        Self { yaw, flipped: false }
    }

    /// One tick's facing: `from` is the position the tick started at — `xo`/`zo`, which the level
    /// writes before the body ticks (`ServerLevel.tickNonPassenger`) — and `to` the one it ends at.
    pub fn turned(self, from: Vec3, to: Vec3) -> Self {
        let (dx, dz) = (from.x - to.x, from.z - to.z);
        let mut yaw = self.yaw;
        if dx * dx + dz * dz > FACE_MOVE_SQR {
            // `(float) (Mth.atan2(dz, dx) * 180.0 / PI)`, then the half turn a flipped sprite owes.
            yaw = (math::atan2(dz, dx) * FACE_HALF_TURN as f64 / std::f64::consts::PI) as f32;
            if self.flipped {
                yaw += FACE_HALF_TURN;
            }
        }
        let turn = math::wrap_degrees(yaw - self.yaw);
        let mut flipped = self.flipped;
        if turn < -FACE_TURN_GATE || turn >= FACE_TURN_GATE {
            yaw += FACE_HALF_TURN;
            flipped = !flipped;
        }
        Self { yaw: yaw % FACE_FULL_TURN, flipped }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CartConditions {
    pub in_water: bool,
    pub no_gravity: bool,
    /// Which `EntityType` the cart is: only a furnace cart overrides `getMaxSpeed`, and only a
    /// rideable one takes a passenger.
    pub kind: CartKind,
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
/// `MinecartFurnace.FUEL_TICKS_PER_ITEM` and `MAX_FUEL_TICKS`: one fuel item is 3600 ticks and the
/// tank stops at 32000, so the ninth item is refused whole.
pub const FURNACE_FUEL_PER_ITEM: i32 = 3600;
pub const FURNACE_FUEL_MAX: i32 = 32000;
/// `MinecartFurnace.applyNaturalSlowdown` (`@0-77`): `push.lengthSqr() > 1.0E-7` is the gate that
/// decides which of its two decays runs, `0.8` is the movement's keep while the push carries it,
/// `0.98` is the keep with no push at all, and `0.1` scales the whole carried velocity in water.
pub const FURNACE_PUSH_SQR: f64 = 1.0e-7;
pub const FURNACE_PUSH_KEEP: f64 = 0.8;
pub const FURNACE_DECAY: f64 = 0.98;
pub const FURNACE_PUSH_WATER: f64 = 0.1;
/// `MinecartFurnace.calculateNewPushAlong` (`@0-60`): the push bends toward the movement only when
/// `push.horizontalDistanceSqr() > 1.0E-4` and `movement.horizontalDistanceSqr() > 0.001`.
pub const FURNACE_PUSH_GATE: f64 = 1.0e-4;
pub const FURNACE_MOVE_GATE: f64 = 0.001;
/// `AbstractMinecart.push` (`@56-67`): the pair gate is the **squared** distance against the
/// widened float `1e-4f`, `9.999999747378752E-5` — so two carts exactly `0.01` apart still push
/// (`0.01 * 0.01` is the double `1e-4`, which is above the float), where `0.0099` apart is quiet.
pub const PUSH_GATE_SQR: f64 = 9.999999747378752e-5;
/// `AbstractMinecart.push` (`@123-135`): the push is `0.1f` of the unit vector, halved.
pub const PUSH_SCALE: f64 = 0.10000000149011612;
/// `AbstractMinecart.pushOtherMinecart` (`@121-127`): two carts facing each other by more than
/// `0.8f` of the cart's own facing push; a broadside does not.
pub const PUSH_FACING_GATE: f64 = 0.800000011920929;
/// `OldMinecartBehavior.tick` (`@213-228`): the facing follows this tick's move only when its
/// squared horizontal length clears `0.001`, so a cart creeping a hundredth a tick keeps the yaw it
/// had — the gate a slow start (or the top of a climb) hides behind.
pub const FACE_MOVE_SQR: f64 = 0.001;
/// `OldMinecartBehavior.tick` (`@290-306`): a facing that turns by `170` degrees or more
/// about-faces — the sprite is drawn from the other end (`flipped`) rather than spun round.
pub const FACE_TURN_GATE: f32 = 170.0;
/// The half turn (`180.0f`) an about-face adds, and the `360.0f` the tick ends by taking off.
pub const FACE_HALF_TURN: f32 = 180.0;
pub const FACE_FULL_TURN: f32 = 360.0;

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
    let activator = name == "activator_rail";
    let is_rail = is_powered_rail || activator || matches!(name, "rail" | "detector_rail");
    is_rail.then(|| RailInfo {
        shape: RailShape::of_property(shape).expect("a rail's shape"),
        powered: state.get("powered") == Some("true"),
        is_powered_rail,
        activator,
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
        let kind = self.kind.row();
        // `getMaxSpeed` is virtual and `MinecartFurnace` scales it (`0.75` in water, `0.5` on
        // land), so the factor multiplies the cart's own speed *after* the medium chose it: the
        // jar multiplies there too, and `0.2 * 0.75` is not `0.15`.
        let factor = if self.in_water { kind.speed_water } else { kind.speed_land };
        CartRow {
            max_speed: (if self.in_water { MAX_SPEED_WATER } else { MAX_SPEED_LAND }) * factor,
            slowdown: if self.occupied { SLOWDOWN_OCCUPIED } else { SLOWDOWN_EMPTY },
            move_scale: if self.occupied { 0.75 } else { 1.0 },
        }
    }
}

impl Minecart {
    /// Steps one server tick of `OldMinecartBehavior` motion (collision-free; caller supplies
    /// `c.on_ground` for `comeOffTrack`).
    pub fn tick(&mut self, world: &impl WorldMut, c: CartConditions) {
        self.step(world, c, None);
    }

    /// The tick with the one thing a furnace cart adds: the push its `applyNaturalSlowdown`
    /// carries and rewrites ([`FurnaceCart`]).
    fn step(&mut self, world: &impl WorldMut, c: CartConditions, push: Option<&mut Vec3>) {
        if !c.no_gravity {
            crate::basis::body::MINECART.gravity(&mut self.velocity, c.in_water);
        }
        let (rail_pos, rail) = rail_at_position(world, self.position);
        match rail {
            Some(rail) => self.move_along_track(world, rail, rail_pos, c, push),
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
        push: Option<&mut Vec3>,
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

        // Natural slowdown (@1097-1109 + AbstractMinecart.applyNaturalSlowdown @946-966, with
        // MinecartFurnace's override @136-177 in front of it when the cart carries a push).
        self.velocity = natural_slowdown(self.velocity, row.slowdown, c.in_water, push);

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

/// `AbstractMinecart.applyNaturalSlowdown` (`@946-966`), with `MinecartFurnace`'s override
/// (`@136-177`) in front of it when the cart carries a push: the friction factor takes both
/// horizontal axes and the vertical one goes to zero, then the medium takes its own share (the
/// water inertia `0.95f`, which is `basis::body`'s column of the cart).
fn natural_slowdown(movement: Vec3, slowdown: f64, in_water: bool, push: Option<&mut Vec3>) -> Vec3 {
    let movement = match push {
        Some(push) => furnace_slowdown(movement, push, in_water),
        None => movement,
    };
    let mut out = Vec3::new(movement.x * slowdown, movement.y * 0.0, movement.z * slowdown);
    if in_water {
        crate::basis::body::MINECART.inertia(&mut out);
    }
    out
}

/// `MinecartFurnace.applyNaturalSlowdown` (`@136-177`): with a push the movement keeps `0.8` and
/// the push is added to it (a tenth of the whole in water); with no push the cart decays at `0.98`
/// — which is why a furnace cart rolls further than the `0.96` of an empty one even on no fuel.
fn furnace_slowdown(movement: Vec3, push: &mut Vec3, in_water: bool) -> Vec3 {
    if push.length_sqr() > FURNACE_PUSH_SQR {
        *push = push_along(*push, movement);
        let carried = Vec3::new(
            movement.x * FURNACE_PUSH_KEEP,
            0.0,
            movement.z * FURNACE_PUSH_KEEP,
        )
        .plus(*push);
        if in_water {
            carried.scale(FURNACE_PUSH_WATER)
        } else {
            carried
        }
    } else {
        Vec3::new(
            movement.x * FURNACE_DECAY,
            0.0,
            movement.z * FURNACE_DECAY,
        )
    }
}

/// `MinecartFurnace.calculateNewPushAlong` (`@177-208`): once both the push and the movement have a
/// direction, the push turns to the movement's line keeping its own length. The projection is
/// `Vec3.projectedOn`, three-dimensional and normalized, so a cart falling through the air bends
/// its push downward too — that is the jar's arithmetic, not a slip here.
fn push_along(push: Vec3, movement: Vec3) -> Vec3 {
    if push.horizontal_sqr() <= FURNACE_PUSH_GATE || movement.horizontal_sqr() <= FURNACE_MOVE_GATE {
        return push;
    }
    let length_sqr = movement.length_sqr();
    let projected = if length_sqr == 0.0 {
        Vec3::default()
    } else {
        let dot = push.x * movement.x + push.y * movement.y + push.z * movement.z;
        movement.scale(dot / length_sqr)
    };
    projected.normalize().scale(push.length_sqr().sqrt())
}

/// `MinecartFurnace`: the cart plus the two fields its class adds. `push` is the fuel's direction,
/// stored as it comes — `addFuel` writes `position - player`, not a unit vector — and `fuel` is in
/// ticks. [`Default`](FurnaceCart::default) is the body a summon makes (`<init>` `@6-18`: no fuel,
/// no push).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FurnaceCart {
    pub cart: Minecart,
    pub push: Vec3,
    pub fuel: i32,
}

impl FurnaceCart {
    /// `MinecartFurnace.tick` (`@49-110`) on the server: the cart's own tick with the furnace's two
    /// overrides, then the fuel burns one tick, a spent push clears, and — the last thing the tick
    /// does — a tank that is still not empty draws the cart's own random once
    /// (`random.nextInt(4) == 0` gates the smoke). The draw is one LCG step whatever it returns, so a
    /// fuelled cart's random walks where an empty one's stands.
    ///
    /// `facing` is the body's rotation, written the way every cart's tick writes it: this tick is
    /// `AbstractMinecart.tick` plus the tank, so a furnace cart that goes round a curve is faced by
    /// the same [`Facing::turned`] a plain one is.
    pub fn tick(
        &mut self,
        world: &impl WorldMut,
        mut c: CartConditions,
        facing: &mut Facing,
        random: &mut math::JavaRandom,
    ) {
        c.kind = CartKind::Furnace;
        let from = self.cart.position;
        self.cart.step(world, c, Some(&mut self.push));
        *facing = facing.turned(from, self.cart.position);
        if self.fuel > 0 {
            self.fuel -= 1;
        }
        if self.fuel <= 0 {
            self.push = Vec3::default();
        }
        if self.fuel > 0 {
            random.next_int(4);
        }
    }

    /// `MinecartFurnace.addFuel` (`@227-261`): one item of `ItemTags.FURNACE_MINECART_FUEL`, and
    /// room in the tank for it. The push points from `from` (the player who fed it) to the cart.
    pub fn add_fuel(&mut self, from: Vec3, is_fuel: bool) -> bool {
        if !(is_fuel && self.fuel + FURNACE_FUEL_PER_ITEM <= FURNACE_FUEL_MAX) {
            return false;
        }
        self.fuel += FURNACE_FUEL_PER_ITEM;
        if self.fuel > 0 {
            self.push = Vec3::new(
                self.cart.position.x - from.x,
                0.0,
                self.cart.position.z - from.z,
            );
        }
        true
    }
}

/// One body as the cart's two side laws read it: [`push`] reads the positions and velocities, and
/// [`contact`] the flags. Every flag is a predicate of the jar's own, named on the field, and the
/// ones that read state this law does not hold (a team, a spectator flag, a climbing body) are the
/// caller's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CartBody {
    pub position: Vec3,
    pub velocity: Vec3,
    /// `instanceof AbstractMinecart`, with the kind when it is one.
    pub cart: Option<CartKind>,
    /// `instanceof Player`.
    pub player: bool,
    /// `instanceof IronGolem`.
    pub iron_golem: bool,
    /// `Entity.isPushable()`.
    pub pushable: bool,
    /// `EntitySelector.pushableBy(the cart)`: the first box query's predicate, and the reason a
    /// spectator, a teammate or a body riding something never enters the pickup branch.
    pub pushable_by: bool,
    /// `Entity.isPassenger()`.
    pub passenger: bool,
    /// `Entity.hasPassenger(other)`: this body already rides the cart.
    pub riding: bool,
}

/// What the cart's box asks of one body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contact {
    /// `entity.startRiding(this)`.
    Ride,
    /// `entity.push(this)`: the body shoves the cart, not the other way round.
    Push,
}

/// `OldMinecartBehavior.pushAndPickupEntities` (`@0-242`), one body at a time. The box is the
/// cart's own inflated by `0.2` horizontally, and the branch is the cart's: a rideable cart moving
/// horizontally at `>= 0.01` squared takes the body it can ([`Contact::Ride`]) unless the body is a
/// player, an iron golem or a cart, or the cart already carries someone, or the body rides
/// something — those it only shoves. Every other cart shoves the pushable carts it does not carry.
pub fn contact(
    kind: CartKind,
    occupied: bool,
    horizontal_sqr: f64,
    body: CartBody,
) -> Option<Contact> {
    if kind.is_rideable() && horizontal_sqr >= 0.01 {
        if !body.pushable_by {
            return None;
        }
        if body.player || body.iron_golem || body.cart.is_some() || occupied || body.passenger {
            Some(Contact::Push)
        } else {
            Some(Contact::Ride)
        }
    } else if !body.riding && body.pushable && body.cart.is_some() {
        Some(Contact::Push)
    } else {
        None
    }
}

/// `AbstractMinecart.push(Entity)` (`@0-202`): the two velocities one cart's push leaves behind —
/// the cart's own and the body's — or `None` when a gate stops it: the body already rides this
/// cart, or the two are closer than `1e-4` squared. `yaw` is the cart's own rotation in degrees,
/// read only when the body is a cart (`pushOtherMinecart`'s facing gate).
///
/// The base `Entity.push(Entity)` (`entity_contact::push_pair`) is *not* called: this override
/// replaces it — a euclidean distance where the base takes `Mth.absMax`, a `1e-4` gate where the
/// base takes `0.01f`, and a body that is not a cart gets a quarter of what a cart gets.
pub fn push(cart: CartBody, body: CartBody, yaw: f32) -> Option<(Vec3, Vec3)> {
    if body.riding {
        return None;
    }
    let (mut dx, mut dz) = (
        body.position.x - cart.position.x,
        body.position.z - cart.position.z,
    );
    let dist2 = dx * dx + dz * dz;
    if dist2 < PUSH_GATE_SQR {
        return None;
    }
    let dist = dist2.sqrt();
    dx /= dist;
    dz /= dist;
    let keep = 1.0 / dist;
    let keep = if keep > 1.0 { 1.0 } else { keep };
    dx *= keep;
    dz *= keep;
    dx *= PUSH_SCALE;
    dz *= PUSH_SCALE;
    dx *= 0.5;
    dz *= 0.5;
    match body.cart {
        Some(kind) => push_other_cart(cart, body, kind, dx, dz, yaw),
        None => Some((
            Vec3::new(cart.velocity.x - dx, cart.velocity.y, cart.velocity.z - dz),
            Vec3::new(
                body.velocity.x + dx / 4.0,
                body.velocity.y,
                body.velocity.z + dz / 4.0,
            ),
        )),
    }
}

/// `AbstractMinecart.pushOtherMinecart` (`@0-188`): the cart-cart branch. A furnace cart keeps
/// `0.95` of its speed and shoves the other with the rest, a cart shoved by a furnace cart loses
/// four fifths of its speed and takes the furnace's, and any other pair splits the two velocities
/// evenly. `None` when the carts are more than `0.8f` off the cart's own facing: a broadside is
/// silent, which is what makes a cart run into another from behind.
fn push_other_cart(
    cart: CartBody,
    body: CartBody,
    kind: CartKind,
    dx: f64,
    dz: f64,
    yaw: f32,
) -> Option<(Vec3, Vec3)> {
    // Old behaviour: the direction is the two positions', not the pushing cart's movement.
    let dir = Vec3::new(
        body.position.x - cart.position.x,
        0.0,
        body.position.z - cart.position.z,
    )
    .normalize();
    let radians = yaw * 0.017453292_f32;
    let facing = Vec3::new(
        math::cos(radians as f64) as f64,
        0.0,
        math::sin(radians as f64) as f64,
    )
    .normalize();
    let dot = (dir.x * facing.x + dir.z * facing.z).abs();
    if dot < PUSH_FACING_GATE {
        return None;
    }
    let (mine, theirs) = (cart.velocity, body.velocity);
    let mine_slow = Vec3::new(mine.x * 0.2, mine.y, mine.z * 0.2);
    let theirs_slow = Vec3::new(theirs.x * 0.2, theirs.y, theirs.z * 0.2);
    let furnace = kind.is_furnace();
    let cart_furnace = cart.cart.is_some_and(CartKind::is_furnace);
    if furnace && !cart_furnace {
        Some((
            mine_slow.plus(Vec3::new(theirs.x - dx, 0.0, theirs.z - dz)),
            Vec3::new(theirs.x * 0.95, theirs.y, theirs.z * 0.95),
        ))
    } else if !furnace && cart_furnace {
        Some((
            Vec3::new(mine.x * 0.95, mine.y, mine.z * 0.95),
            theirs_slow.plus(Vec3::new(mine.x + dx, 0.0, mine.z + dz)),
        ))
    } else {
        let ax = (theirs.x + mine.x) / 2.0;
        let az = (theirs.z + mine.z) / 2.0;
        Some((
            mine_slow.plus(Vec3::new(ax - dx, 0.0, az - dz)),
            theirs_slow.plus(Vec3::new(ax + dx, 0.0, az + dz)),
        ))
    }
}

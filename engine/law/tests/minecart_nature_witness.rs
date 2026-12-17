//! `minecart_nature_witness`: the cart's tick as the server plays it.
//!
//! Ten scenes played on `server-26.2.jar` through `oracles/nature` — a cart down a straight run,
//! round a curve, west, from a `350`-degree summon, up a rise and back down, over detector rails, on
//! an activator rail as a TNT cart and as a hopper cart (and once with the rail off), and a fuelled
//! furnace cart. Every row is the game's own: the `E` line's position, velocity and yaw bits, and
//! the paths the kinds' own fields save (`N` lines). So this file judges three things the tables
//! beside it do not reach — the facing law (`OldMinecartBehavior.tick` `@173-341`), the rail rows on
//! the two cells `data/world_items_vehicles.tsv` has no scene for (a detector rail, an activator
//! rail), and the furnace's one draw a tick.
//!
//! The worlds are written here in the coordinates nature played them at (`S name gametime ox oz`):
//! a body's position is bits, and the same scene a thousand blocks over is other bits. Nature builds
//! them with `set`/`fill` and, for the activator rail, a `redstone_block` written at tick 0 so the
//! jar's own `neighborChanged` lights the rail; that dance is the harness's, so what stands here is
//! the state it leaves — `activator_rail[powered=true]`.
//!
//! Nothing here resolves a collision: every scene's cart is on its rail for every tick, which is
//! what lets `rail_wire::tick` and `FurnaceCart::tick` stand in for the server's tick. A body that
//! left the track would need `Entity.move`'s sweep, which is `basis::sweep`'s and not this file's.
//!
//! `# source: jar` — `oracles/nature` on `server-26.2.jar`, one scenario a scene, each played from
//! the recipe `scene()` writes below (a stone floor under the rails, the rails, one `summon` at tick
//! 0). The scenario texts are outside git, as the corpus' own are; the rows are here.

use law::basis::cell::{BlockId, StateId};
use law::math::JavaRandom;
use law::minecart::{Activation, CartConditions, CartKind, Facing, FurnaceCart, Minecart, RailShape};
use law::rail_wire::tick;
use law::{BlockPos, Vec3};
use std::collections::HashMap;

/// The random nature seeds each entity with (`R t n seed`, `seed ^ (31 * (n + 1))` at the harness's
/// own seed and first body) — the state the trace's `random` column starts from, `5deece672`.
const ENTITY_RANDOM: i64 = 31;

type Rails = HashMap<BlockPos, StateId>;

/// One rail cell: the block, its `shape`, and `powered` on the three blocks that carry it.
fn rail(cells: &mut Rails, pos: BlockPos, shape: RailShape, block: &str, powered: bool) {
    let state = BlockId::of(block).default_state().with("shape", shape.property());
    let state = if block == "rail" { state } else { state.with_bool("powered", powered) };
    cells.insert(pos, state);
}

/// A scene's world: the rail cells, written in the scene's own local coordinates and placed at the
/// origin nature played it at.
struct World {
    origin: BlockPos,
    cells: Rails,
}

impl World {
    fn new(ox: i32, oz: i32) -> Self {
        Self { origin: [ox, 0, oz], cells: Rails::new() }
    }

    fn put(&mut self, [x, y, z]: [i32; 3], shape: RailShape, block: &str, powered: bool) {
        let pos = [self.origin[0] + x, y, self.origin[2] + z];
        rail(&mut self.cells, pos, shape, block, powered);
    }

    /// A straight run on x, `from..=to`, at `(y, z)`.
    fn run_x(&mut self, from: i32, to: i32, y: i32, z: i32, block: &str) {
        for x in from..=to {
            self.put([x, y, z], RailShape::EastWest, block, false);
        }
    }

    /// A straight run on z, `from..=to`, at `(x, y)`.
    fn run_z(&mut self, x: i32, from: i32, to: i32, y: i32, block: &str) {
        for z in from..=to {
            self.put([x, y, z], RailShape::NorthSouth, block, false);
        }
    }
}

fn cart(x: f64, y: f64, z: f64, vx: f64, vy: f64, vz: f64) -> Minecart {
    Minecart { position: Vec3::new(x, y, z), velocity: Vec3::new(vx, vy, vz) }
}

/// A scene: the world's rails, the body as summoned (`/summon` sets the position, the motion and the
/// yaw, and `AbstractMinecart.<init>` starts `flipped` false), and the two fields a furnace cart's
/// constructor adds.
struct Scene {
    world: World,
    cart: Minecart,
    facing: Facing,
    cond: CartConditions,
    /// `MinecartFurnace`'s `push` and `fuel` (`<init>` `@6-18` starts them at zero; the trace's
    /// summon writes `{Fuel:3600s,PushX:0.1d}`), `None` for every other kind.
    tank: Option<(Vec3, i32)>,
    /// How many ticks the jar's trace carries after tick 0.
    ticks: usize,
}

impl Scene {
    /// A scene at nature's origin: the cart is written in the scenario's own coordinates and the
    /// summon adds the origin (`at 0 summon kind ox + x y oz + z`), because a body's position is
    /// bits and the same scene a region over is other bits.
    fn new(ox: i32, oz: i32, mut cart: Minecart, yaw: f32) -> Self {
        cart.position.x += f64::from(ox);
        cart.position.z += f64::from(oz);
        Self {
            world: World::new(ox, oz),
            cart,
            facing: Facing::summoned(yaw),
            cond: CartConditions::default(),
            tank: None,
            ticks: 0,
        }
    }

    fn push(&self) -> Vec3 {
        self.tank.expect("a furnace cart's push").0
    }

    fn fuel(&self) -> i32 {
        self.tank.expect("a furnace cart's tank").1
    }

    /// One server tick: a furnace cart runs `MinecartFurnace.tick` — the cart's own tick plus the
    /// tank — and every other kind the rail law's. The activator rail's question comes back for the
    /// kinds that have one; a furnace cart's row asks nothing on either rail, so it reports none.
    fn step(&mut self, random: &mut JavaRandom) -> Option<Activation> {
        match self.tank {
            Some((push, fuel)) => {
                let mut cart = FurnaceCart { cart: self.cart, push, fuel };
                cart.tick(&self.world.cells, self.cond, &mut self.facing, random);
                (self.cart, self.tank) = (cart.cart, Some((cart.push, cart.fuel)));
                None
            }
            None => tick(&self.world.cells, &mut self.cart, self.cond, &mut self.facing)
                .and_then(|step| step.activation),
        }
    }
}

/// The scenes, in the order the rows below write them.
const SCENES: [&str; 10] = [
    "face_straight",
    "face_turn",
    "face_west",
    "face_over_170",
    "face_slope",
    "detector_roll",
    "activator_tnt",
    "activator_hopper",
    "activator_hopper_off",
    "furnace_fuel",
];

/// Each scene's own cells, at the origin `oracles/nature` played it at.
fn scene(name: &str) -> Scene {
    match name {
        // A cart down a level run of plain rail. Tick 1 is the about-face: the run's `atan2` is
        // `180`, which is past the `170` gate, so the yaw takes the half turn to `360` — `0` after
        // the `% 360` — and the sprite flips instead.
        "face_straight" => {
            let mut s = Scene::new(28672, 0, cart(2.5, 0.0625, 2.5, 0.35, 0.0, 0.0), 0.0);
            s.world.run_x(2, 9, 0, 2, "rail");
            s.ticks = 10;
            s
        }
        // The run turns onto a `south_west` curve (a curve joining the run's west rail to the south
        // one: `RailState` fixes the shape a rail is placed with to its neighbours, so this is the
        // shape the world holds) and away south: the curve's line is the diagonal, so the yaw walks
        // `45`, `118.87` (the last step on the diagonal) and settles at `90`.
        "face_turn" => {
            let mut s = Scene::new(2048, 0, cart(3.5, 0.0625, 2.5, 0.35, 0.0, 0.0), 0.0);
            s.world.run_x(2, 4, 0, 2, "rail");
            s.world.put([5, 0, 2], RailShape::SouthWest, "rail", false);
            s.world.run_z(5, 3, 6, 0, "rail");
            s.ticks = 12;
            s
        }
        // West, from a summon yaw of `90`: the move's own angle is `0`, so the facing turns back to
        // the run and the half turn of the flip takes it round the `% 360`.
        "face_west" => {
            let mut s = Scene::new(6144, 0, cart(4.5, 0.0625, 2.5, -0.3, 0.0, 0.0), 90.0);
            s.world.run_x(1, 4, 0, 2, "rail");
            s.ticks = 6;
            s
        }
        // The `wrapDegrees` edge: `180 - 350` is exactly `-170`, which is *not* less than the gate,
        // so the cart keeps the facing it was summoned with (and never flips).
        "face_over_170" => {
            let mut s = Scene::new(6144, 0, cart(2.5, 0.0625, 2.5, 0.3, 0.0, 0.0), 350.0);
            s.world.run_x(2, 4, 0, 2, "rail");
            s.ticks = 3;
            s
        }
        // Too slow for the rise: the slope's `0.0078125` takes the cart up to `0.3308` and back, and
        // the facing only follows once the roll-back is past the move gate — the flip returns at
        // tick 18, four ticks after the cart started walking backwards.
        "face_slope" => {
            let mut s = Scene::new(22528, 0, cart(5.5, 0.0625, 2.5, 0.1, 0.0, 0.0), 0.0);
            s.world.run_x(1, 5, 0, 2, "rail");
            s.world.put([6, 0, 2], RailShape::AscendingEast, "rail", false);
            s.world.run_x(7, 10, 1, 2, "rail");
            s.ticks = 20;
            s
        }
        // Detector rails under a live cart: `DetectorRailBlock` presses itself (its own tick, its own
        // box), and the cart on it runs the plain row — no brake, no boost, whatever `powered` says.
        "detector_roll" => {
            let mut s = Scene::new(16384, 0, cart(2.5, 0.0625, 2.5, 0.3, 0.0, 0.0), 0.0);
            for x in 2..=4 {
                s.world.put([x, 0, 2], RailShape::EastWest, "detector_rail", false);
            }
            s.world.run_x(5, 6, 0, 2, "rail");
            s.ticks = 6;
            s
        }
        // A TNT cart on a lit activator rail: `fuse` is `-1` at the summon and the rail primes it to
        // `80` on tick 1, which `MinecartTNT.tick`'s own decrement prints as `79`.
        "activator_tnt" => {
            let mut s = Scene::new(4096, 0, cart(3.5, 0.0625, 2.5, 0.0, 0.0, 0.0), 0.0);
            s.cond.kind = CartKind::Tnt;
            s.world.put([3, 0, 2], RailShape::EastWest, "activator_rail", true);
            s.ticks = 3;
            s
        }
        // A hopper cart on the same rail: the lit rail asks it to disable, and the tank's `enabled`
        // — the field the law hands the caller — goes false on tick 1.
        "activator_hopper" => {
            let mut s = Scene::new(0, 0, cart(3.5, 0.0625, 2.5, 0.0, 0.0, 0.0), 0.0);
            s.cond.kind = CartKind::Hopper;
            s.world.put([3, 0, 2], RailShape::EastWest, "activator_rail", true);
            s.ticks = 3;
            s
        }
        // The same cart with the rail dark: the ask is to *enable*, which is what it already is, so
        // the saved field never moves.
        "activator_hopper_off" => {
            let mut s = Scene::new(0, 0, cart(3.5, 0.0625, 2.5, 0.0, 0.0, 0.0), 0.0);
            s.cond.kind = CartKind::Hopper;
            s.world.put([3, 0, 2], RailShape::EastWest, "activator_rail", false);
            s.ticks = 3;
            s
        }
        // A furnace cart summoned with a tank and a push: `Fuel` burns a tick a step, the push bends
        // along the movement, and the cart's own random walks one LCG step a tick.
        "furnace_fuel" => {
            let mut s = Scene::new(30720, 0, cart(2.5, 0.0625, 2.5, 0.0, 0.0, 0.0), 0.0);
            s.world.run_x(2, 5, 0, 2, "rail");
            s.tank = Some((Vec3::new(0.1, 0.0, 0.0), 3600));
            s.ticks = 5;
            s
        }
        other => panic!("unknown cart scene {other}"),
    }
}

/// The jar's own trace, `scene tick px py pz vx vy vz yaw`: two `f64` bits a field and the yaw's
/// `f32` bits, once a tick from the summon (`tick 0`) on.
const TICK_ROWS: &str = "\
face_straight         0 40dc00a000000000 3fb0000000000000 4004000000000000 3fd6666666666666 0000000000000000 0000000000000000 00000000
face_straight         1 40dc00b666666666 3fb0000000000000 4004000000000000 3fd5810624dd2f1a 8000000000000000 0000000000000000 00000000
face_straight         2 40dc00cbe76c8b43 3fb0000000000000 4004000000000000 3fd4a4d2b2bfdb4c 8000000000000000 0000000000000000 00000000
face_straight         3 40dc00e08c3f3e03 3fb0000000000000 4004000000000000 3fd3d16e1c3d4d67 8000000000000000 0000000000000000 00000000
face_straight         4 40dc00f45dad5a40 3fb0000000000000 4004000000000000 3fd3067e2f9702a0 8000000000000000 0000000000000000 00000000
face_straight         5 40dc0107642b89d7 3fb0000000000000 4004000000000000 3fd243ac56a57329 8000000000000000 0000000000000000 00000000
face_straight         6 40dc0119a7d7e07c 3fb0000000000000 4004000000000000 3fd188a571e68308 8000000000000000 0000000000000000 00000000
face_straight         7 40dc012b307d5263 3fb0000000000000 4004000000000000 3fd0d519b5064059 8000000000000000 0000000000000000 00000000
face_straight         8 40dc013c05970769 3fb0000000000000 4004000000000000 3fd028bc84d2cd22 8000000000000000 0000000000000000 00000000
face_straight         9 40dc014c2e538c3c 3fb0000000000000 4004000000000000 3fcf0688ad19dbc6 8000000000000000 0000000000000000 00000000
face_straight        10 40dc015bb197e2c9 3fb0000000000000 4004000000000000 3fcdc8d5210e958b 8000000000000000 0000000000000000 00000000
face_turn             0 40a0070000000000 3fb0000000000000 4004000000000000 3fd6666666666666 0000000000000000 0000000000000000 00000000
face_turn             1 40a007b333333333 3fb0000000000000 4004000000000000 3fd5810624dd2f1a 8000000000000000 0000000000000000 00000000
face_turn             2 40a0085f3b645a1c 3fb0000000000000 4004000000000000 3fd4a4d2b2bfdb4c 8000000000000000 0000000000000000 00000000
face_turn             3 40a0090461f9f01b 3fb0000000000000 4004000000000000 3fd3d16e1c3d4d67 8000000000000000 0000000000000000 00000000
face_turn             4 40a009a2ed6ad205 3fb0000000000000 4004000000000000 3fd3067e2f9702a0 8000000000000000 0000000000000000 00000000
face_turn             5 40a00a3b215c4ebd 3fb0000000000000 4004000000000000 3fd243ac56a57329 8000000000000000 0000000000000000 00000000
face_turn             6 40a00a84e2483690 3fb0000000000000 4006138920da4149 3fc8cbe788c446ee 8000000000000000 3fc8cbe788c446ee 4273e00a
face_turn             7 40a00ae811e659a1 3fb0000000000000 4007a04799668513 3fc7cdfcfe2d10e4 8000000000000000 3fc7cdfcfe2d10e4 42340000
face_turn             8 40a00b4749da5255 3fb0000000000000 40091d2769495598 0000000000000000 8000000000000000 3fd028bc84d2cd23 42340000
face_turn             9 40a00b0000000000 3fb0000000000000 400b223ef9e3af3c 0000000000000000 8000000000000000 3fcf0688ad19dbc8 42edbff2
face_turn            10 40a00b0000000000 3fb0000000000000 400d12a784b54cf8 0000000000000000 8000000000000000 3fcdc8d5210e958c 42b40000
face_turn            11 40a00b0000000000 3fb0000000000000 400eef34d6c63651 0000000000000000 8000000000000000 3fcc97d6d80e0034 42b40000
face_turn            12 40a00b0000000000 3fb0000000000000 40105c5922238b2a 0000000000000000 8000000000000000 3fcb730bb0b147e0 42b40000
face_west             0 40b8048000000000 3fb0000000000000 4004000000000000 bfd3333333333333 0000000000000000 0000000000000000 42b40000
face_west             1 40b8043333333333 3fb0000000000000 4004000000000000 bfd26e978d4fdf3b 8000000000000000 8000000000000000 00000000
face_west             2 40b803e978d4fdf4 3fb0000000000000 4004000000000000 bfd1b1d92b7fe08a 8000000000000000 0000000000000000 00000000
face_west             3 40b803a2b1704ff4 3fb0000000000000 4004000000000000 bfd0fca785eb66eb 8000000000000000 8000000000000000 00000000
face_west             4 40b8035ebed23846 3fb0000000000000 4004000000000000 bfd04eb54d5cddae 8000000000000000 8000000000000000 00000000
face_west             5 40b8031d83fd02d3 3fb0000000000000 4004000000000000 bfcf4f70948957b4 8000000000000000 8000000000000000 00000000
face_west             6 40b802dee51bd9c0 3fb0000000000000 4004000000000000 bfce0ed27a1d72ea 8000000000000000 0000000000000000 00000000
face_over_170         0 40b8028000000000 3fb0000000000000 4004000000000000 3fd3333333333333 0000000000000000 0000000000000000 43af0000
face_over_170         1 40b802cccccccccd 3fb0000000000000 4004000000000000 3fd26e978d4fdf3b 8000000000000000 0000000000000000 43340000
face_over_170         2 40b80316872b020c 3fb0000000000000 4004000000000000 3fd1b1d92b7fe08a 8000000000000000 0000000000000000 43340000
face_over_170         3 40b8035d4e8fb00c 3fb0000000000000 4004000000000000 3fd0fca785eb66eb 8000000000000000 0000000000000000 43340000
face_slope            0 40d6016000000000 3fb0000000000000 4004000000000000 3fb999999999999a 0000000000000000 0000000000000000 00000000
face_slope            1 40d6016666666666 3fb0000000000000 4004000000000000 3fb89374bc6a7efa 8000000000000000 0000000000000000 00000000
face_slope            2 40d6016c8b439581 3fb0000000000000 4004000000000000 3fb797cc39ffd60e 8000000000000000 0000000000000000 00000000
face_slope            3 40d601727136a401 3fb0000000000000 4004000000000000 3fb6a634b28f33e4 8000000000000000 0000000000000000 00000000
face_slope            4 40d601781ac3d0a5 3fb0000000000000 4004000000000000 3fb5be4711d12793 8000000000000000 0000000000000000 00000000
face_slope            5 40d6017d8a559519 3fb0000000000000 4004000000000000 3fb4dfa063063a78 8000000000000000 0000000000000000 00000000
face_slope            6 40d60182c23daddb 3fbb08f6b76c0000 4004000000000000 3fb37ca21d927fcf 8000000000000000 0000000000000000 00000000
face_slope            7 40d6018721663540 3fc642cc6a800000 4004000000000000 3fafd378f86184c0 8000000000000000 0000000000000000 00000000
face_slope            8 40d6018a9bd5544c 3fcd37aaa8980000 4004000000000000 3fa9525c29b4fa51 8000000000000000 0000000000000000 00000000
face_slope            9 40d6018d4620d983 3fd14620d9830000 4004000000000000 3fa3671b8c5a4c77 8000000000000000 0000000000000000 00000000
face_slope           10 40d6018f33044b0e 3fd333044b0e0000 4004000000000000 3f9c0874b2a492cf 8000000000000000 0000000000000000 00000000
face_slope           11 40d60190738b9638 3fd4738b96380000 4004000000000000 3f923ae51334b5e5 8000000000000000 0000000000000000 00000000
face_slope           12 40d601911739e76b 3fd51739e76b0000 4004000000000000 3f829e6379ff1fcc 8000000000000000 0000000000000000 00000000
face_slope           13 40d601912c2d033b 3fd52c2d033b0000 4004000000000000 3f53106dca0dc100 8000000000000000 0000000000000000 00000000
face_slope           14 40d60190bf3d7105 3fd4bf3d71050000 4004000000000000 bf7b819c99246109 8000000000000000 8000000000000000 00000000
face_slope           15 40d6018fd136fea0 3fd3d136fea00000 4004000000000000 bf8e0cf952759f36 8000000000000000 8000000000000000 00000000
face_slope           16 40d6018e60cf340c 3fd260cf340c0000 4004000000000000 bf97416e8c33fa80 8000000000000000 8000000000000000 00000000
face_slope           17 40d6018c6cb84b49 3fd06cb84b490000 4004000000000000 bf9f91723690759a 8000000000000000 8000000000000000 00000000
face_slope           18 40d60189f3a127e0 3fcbe7424fc00000 4004000000000000 bfa3fb5ecc31e687 8000000000000000 8000000000000000 00000000
face_slope           19 40d60186f4354e5a 3fc5e86a9cb40000 4004000000000000 bfa838c395ea9fdd 8000000000000000 8000000000000000 00000000
face_slope           20 40d601836d1cdb9d 3fbdb4736e740000 4004000000000000 bfac8102fb4151cb 8000000000000000 8000000000000000 00000000
detector_roll         0 40d000a000000000 3fb0000000000000 4004000000000000 3fd3333333333333 0000000000000000 0000000000000000 00000000
detector_roll         1 40d000b333333333 3fb0000000000000 4004000000000000 3fd26e978d4fdf3b 8000000000000000 0000000000000000 00000000
detector_roll         2 40d000c5a1cac083 3fb0000000000000 4004000000000000 3fd1b1d92b7fe08a 8000000000000000 0000000000000000 00000000
detector_roll         3 40d000d753a3ec03 3fb0000000000000 4004000000000000 3fd0fca785eb66eb 8000000000000000 0000000000000000 00000000
detector_roll         4 40d000e8504b71ee 3fb0000000000000 4004000000000000 3fd04eb54d5cddae 8000000000000000 0000000000000000 00000000
detector_roll         5 40d000f89f00bf4b 3fb0000000000000 4004000000000000 3fcf4f70948957b4 8000000000000000 0000000000000000 00000000
detector_roll         6 40d0010846b90990 3fb0000000000000 4004000000000000 3fce0ed27a1d72ea 8000000000000000 0000000000000000 00000000
activator_tnt         0 40b0038000000000 3fb0000000000000 4004000000000000 0000000000000000 0000000000000000 0000000000000000 00000000
activator_tnt         1 40b0038000000000 3fb0000000000000 4004000000000000 0000000000000000 8000000000000000 0000000000000000 00000000
activator_tnt         2 40b0038000000000 3fb0000000000000 4004000000000000 0000000000000000 8000000000000000 0000000000000000 00000000
activator_tnt         3 40b0038000000000 3fb0000000000000 4004000000000000 0000000000000000 8000000000000000 0000000000000000 00000000
activator_hopper      0 400c000000000000 3fb0000000000000 4004000000000000 0000000000000000 0000000000000000 0000000000000000 00000000
activator_hopper      1 400c000000000000 3fb0000000000000 4004000000000000 0000000000000000 8000000000000000 0000000000000000 00000000
activator_hopper      2 400c000000000000 3fb0000000000000 4004000000000000 0000000000000000 8000000000000000 0000000000000000 00000000
activator_hopper      3 400c000000000000 3fb0000000000000 4004000000000000 0000000000000000 8000000000000000 0000000000000000 00000000
activator_hopper_off  0 400c000000000000 3fb0000000000000 4004000000000000 0000000000000000 0000000000000000 0000000000000000 00000000
activator_hopper_off  1 400c000000000000 3fb0000000000000 4004000000000000 0000000000000000 8000000000000000 0000000000000000 00000000
activator_hopper_off  2 400c000000000000 3fb0000000000000 4004000000000000 0000000000000000 8000000000000000 0000000000000000 00000000
activator_hopper_off  3 400c000000000000 3fb0000000000000 4004000000000000 0000000000000000 8000000000000000 0000000000000000 00000000
furnace_fuel          0 40de00a000000000 3fb0000000000000 4004000000000000 0000000000000000 0000000000000000 0000000000000000 00000000
furnace_fuel          1 40de00a000000000 3fb0000000000000 4004000000000000 3fb89374bc6a7efa 0000000000000000 0000000000000000 00000000
furnace_fuel          2 40de00a624dd2f1b 3fb0000000000000 4004000000000000 3fc4c7ab03d2903a 8000000000000000 0000000000000000 00000000
furnace_fuel          3 40de00b088b2b104 3fb0000000000000 4004000000000000 3fcbe3e2a466e8e2 8000000000000000 0000000000000000 00000000
furnace_fuel          4 40de00bd557f7dd1 3fb0000000000000 4004000000000000 3fd0c0ba756f2921 8000000000000000 0000000000000000 00000000
furnace_fuel          5 40de00ca224c4a9e 3fb0000000000000 4004000000000000 3fd2f08f1a2476ba 8000000000000000 0000000000000000 00000000
";

/// The entity's own state as the game serializes it, `scene tick path value`: one line per pair that
/// changed, and only the paths the kinds' fields own — `FlippedRotation` (every kind),
/// `Enabled` (a hopper), `fuse` (TNT), `Fuel`/`PushX`/`PushZ` (a furnace).
const STATE_ROWS: &str = "\
face_straight         0 FlippedRotation 0
face_straight         1 FlippedRotation 1
face_turn             0 FlippedRotation 0
face_turn             1 FlippedRotation 1
face_west             0 FlippedRotation 0
face_over_170         0 FlippedRotation 0
face_slope            0 FlippedRotation 0
face_slope            1 FlippedRotation 1
face_slope           18 FlippedRotation 0
detector_roll         0 FlippedRotation 0
detector_roll         1 FlippedRotation 1
activator_tnt         0 FlippedRotation 0
activator_tnt         0 fuse           -1
activator_tnt         1 fuse           79
activator_tnt         2 fuse           78
activator_tnt         3 fuse           77
activator_hopper      0 Enabled        1
activator_hopper      0 FlippedRotation 0
activator_hopper      1 Enabled        0
activator_hopper_off  0 Enabled        1
activator_hopper_off  0 FlippedRotation 0
furnace_fuel          0 FlippedRotation 0
furnace_fuel          0 Fuel           3600
furnace_fuel          0 PushX          0.1
furnace_fuel          0 PushZ          0.0
furnace_fuel          1 Fuel           3599
furnace_fuel          2 FlippedRotation 1
furnace_fuel          2 Fuel           3598
furnace_fuel          2 PushX          0.09230769230769231
furnace_fuel          3 Fuel           3597
furnace_fuel          3 PushX          0.09709613406754257
furnace_fuel          4 Fuel           3596
furnace_fuel          4 PushX          0.09835639897099151
furnace_fuel          5 Fuel           3595
furnace_fuel          5 PushX          0.09885251467829671
";

/// The jar's rows, played back. Tick 0 is the body as summoned — the initializers `/summon` and the
/// constructors leave — and every tick after it is one `rail_wire::tick` (or one
/// `MinecartFurnace.tick`), judged on all seven numbers and on the state the game saves for the
/// kind's own fields.
#[test]
fn the_cart_ticks_as_nature_plays_it() {
    let mut ticks: HashMap<(&str, usize), [u64; 7]> = HashMap::new();
    for line in TICK_ROWS.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let bits: [u64; 7] = std::array::from_fn(|i| {
            u64::from_str_radix(f[2 + i], 16).unwrap_or_else(|_| panic!("{line}: field {i}"))
        });
        ticks.insert((f[0], f[1].parse().expect("a tick")), bits);
    }
    let mut rows: HashMap<(&str, usize), Vec<(&str, &str)>> = HashMap::new();
    for line in STATE_ROWS.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        rows.entry((f[0], f[1].parse().expect("a tick"))).or_default().push((f[2], f[3]));
    }

    let mut judged_ticks = 0usize;
    let mut judged_state = 0usize;
    for name in SCENES {
        let mut s = scene(name);
        let mut random = JavaRandom::new(ENTITY_RANDOM);
        // The two fields a kind owns and the law does not hold — `Activation` names what the rail
        // asks, and the write is the caller's: a hopper starts enabled and a TNT cart's fuse starts
        // unlit (`MinecartHopper`'s field, `MinecartTNT`'s `-1`). The body's own tick takes one off
        // a lit fuse, which is that class's and not the rail law's.
        let (mut enabled, mut fuse) = (true, -1);
        let mut saved: HashMap<&str, &str> = HashMap::new();
        for t in 0..=s.ticks {
            if t > 0 {
                match s.step(&mut random) {
                    Some(Activation::SetEnabled(on)) => enabled = on,
                    Some(Activation::Prime) if fuse < 0 => fuse = 80,
                    _ => {}
                }
                if fuse > 0 {
                    fuse -= 1;
                }
            }
            if let Some(now) = rows.get(&(name, t)) {
                saved.extend(now.iter().copied());
            }
            let want = ticks.get(&(name, t)).unwrap_or_else(|| panic!("{name} t={t}: no row"));
            let got = [
                s.cart.position.x.to_bits(),
                s.cart.position.y.to_bits(),
                s.cart.position.z.to_bits(),
                s.cart.velocity.x.to_bits(),
                s.cart.velocity.y.to_bits(),
                s.cart.velocity.z.to_bits(),
                u64::from(s.facing.yaw.to_bits()),
            ];
            assert_eq!(&got, want, "{name} t={t}: position, velocity and yaw against server-26.2.jar");
            judged_ticks += 1;
            for (path, value) in &saved {
                match *path {
                    "FlippedRotation" => {
                        assert_eq!(s.facing.flipped, *value == "1", "{name} t={t}: FlippedRotation")
                    }
                    "Enabled" => assert_eq!(enabled, *value == "1", "{name} t={t}: Enabled"),
                    "fuse" => assert_eq!(fuse.to_string(), *value, "{name} t={t}: fuse"),
                    "Fuel" => assert_eq!(s.fuel().to_string(), *value, "{name} t={t}: Fuel"),
                    "PushX" | "PushZ" => {
                        let (got, want) = if *path == "PushX" {
                            (s.push().x, value.parse::<f64>().expect("a double"))
                        } else {
                            (s.push().z, value.parse::<f64>().expect("a double"))
                        };
                        assert_eq!(got.to_bits(), want.to_bits(), "{name} t={t}: {path}");
                    }
                    other => panic!("{name} t={t}: the jar saved {other}, which no cart field owns"),
                }
                judged_state += 1;
            }
            // `MinecartFurnace.tick @61-110` draws `nextInt(4)` once a tick while the tank holds
            // fuel, so the cart's own random is one LCG step a tick — the states the trace prints
            // (`5deece672`, `bb3e0f008a95`, `7c7cd718df7c`, ...) are that walk, and the law's random
            // after the tick must be the same state.
            if name == "furnace_fuel" && t > 0 {
                let mut law = random.clone();
                let mut jar = JavaRandom::new(ENTITY_RANDOM);
                jar.consume_count(t as u64);
                assert_eq!(law.next_long(), jar.next_long(), "{name} t={t}: the cart's own random");
            }
        }
    }
    assert_eq!(ticks.len(), 81, "the jar's `E` rows: 11 + 13 + 7 + 4 + 21 + 7 + 4 + 4 + 4 + 6");
    assert_eq!(judged_ticks, ticks.len(), "every row of the trace is judged");
    assert_eq!(judged_state, 111, "every saved path, on every tick from the one it first prints");
}

/// The summon initializers: what a body holds before its first tick. `AbstractMinecart.<init> @16-50`
/// leaves it unflipped, and the command's rotation is the yaw it faces; `MinecartFurnace.<init>
/// @6-18` leaves an empty tank and `DEFAULT_PUSH`. The scenes' tick-0 rows are the same facts for the
/// kinds a scenario can summon.
#[test]
fn a_summoned_body_starts_where_it_is_placed() {
    for yaw in [0.0f32, 90.0, -45.0, 350.0] {
        let facing = Facing::summoned(yaw);
        assert_eq!((facing.yaw, facing.flipped), (yaw, false), "the yaw the command named, unflipped");
    }
    // Nothing moves nothing: a cart whose displacement is under the gate keeps the facing it has,
    // which is how a body summoned at rest reads `0` until it rolls.
    let rest = Facing::summoned(0.0).turned(Vec3::new(2.5, 0.0, 2.5), Vec3::new(2.5, 0.0, 2.5));
    assert_eq!(rest, Facing { yaw: 0.0, flipped: false }, "a still cart is not faced");
    // The furnace's two fields: `MinecartFurnace.<init>` is an empty tank and `DEFAULT_PUSH`.
    let furnace = FurnaceCart::default();
    assert_eq!((furnace.push, furnace.fuel), (Vec3::default(), 0), "an empty tank and no push");
    // One rail tick of a cart summoned with `fuel = 0`: nothing burns and the random does not move.
    let mut random = JavaRandom::new(ENTITY_RANDOM);
    let mut still = JavaRandom::new(ENTITY_RANDOM);
    let mut cells: Rails = HashMap::new();
    rail(&mut cells, [2, 0, 2], RailShape::EastWest, "rail", false);
    let mut cart = FurnaceCart { cart: cart(2.5, 0.0625, 2.5, 0.0, 0.0, 0.0), ..FurnaceCart::default() };
    cart.tick(&cells, CartConditions::default(), &mut Facing::default(), &mut random);
    assert_eq!(random.next_long(), still.next_long(), "an unfuelled tick draws nothing");
}

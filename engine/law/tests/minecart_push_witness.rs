//! `minecart_push_witness`: the cart's side laws — what an activator rail asks of it, what its box
//! does to the bodies in it, and what its push leaves behind in two carts' velocities.
//!
//! None of these rows are the jar's: they are a reading of Mojang 26.2's bytecode, so every case
//! names the class and the offsets it reads and the test pins the reading, which is the only thing
//! that keeps a later edit from changing it quietly. The numbers are the jar's own constants as
//! `f64` bits — `0.1f` widened is `0x3fb99999a0000000`, not `0.1` — because the whole point of a
//! row like `push` is where the widened float and the double part ways. The asks that a scene can
//! put in front of the server — a hopper's `Enabled`, a TNT cart's `fuse`, a furnace's draw — are
//! judged by the game in `minecart_nature_witness.rs`.

use law::basis::cell::{BlockId, StateId};
use law::math::JavaRandom;
use law::minecart::{
    contact, push, Activation, CartBody, CartConditions, CartKind, Contact, Facing, FurnaceCart,
    Minecart, RailShape,
};
use law::{BlockPos, Vec3};
use std::collections::HashMap;

/// A rail's cell as the jar's scenes write it: the block, its `shape`, and `powered` on gold.
fn put(cells: &mut HashMap<BlockPos, StateId>, pos: BlockPos, shape: RailShape, block: &str, powered: bool) {
    let state = BlockId::of(block).default_state().with("shape", shape.property());
    let state = if block == "rail" { state } else { state.with_bool("powered", powered) };
    cells.insert(pos, state);
}

/// A body standing at `(x, z)` and nothing else: the shape the push law reads.
fn at(x: f64, z: f64) -> CartBody {
    CartBody { position: Vec3::new(x, 0.0, z), ..CartBody::default() }
}

/// A body moving along x, the axis every push case on this page is written on.
fn moving(x: f64, velocity: f64) -> CartBody {
    CartBody { position: Vec3::new(x, 0.0, 0.0), velocity: Vec3::new(velocity, 0.0, 0.0), ..CartBody::default() }
}

#[test]
fn activation_is_the_carts_kinds_question() {
    // `AbstractMinecart.activateMinecart @616-620` is a bare return; four kinds override it, and
    // `OldMinecartBehavior.tick @119-162` hands each the activator rail's `powered` value.
    for kind in CartKind::all() {
        let (powered, unpowered) = (kind.activation(true), kind.activation(false));
        match kind {
            // `Minecart.activateMinecart @5-15`: eject, and the shake (`hurtTime = 10`,
            // `damage = 50.0F`) — only on a powered rail.
            CartKind::Rideable => {
                assert_eq!(powered, Activation::Eject, "Minecart, powered");
                assert_eq!(unpowered, Activation::Nothing, "Minecart, unpowered");
            }
            // `MinecartTNT.activateMinecart @0-17`: `primeFuse` when the fuse has not started.
            CartKind::Tnt => {
                assert_eq!(powered, Activation::Prime, "MinecartTNT, powered");
                assert_eq!(unpowered, Activation::Nothing, "MinecartTNT, unpowered");
            }
            // `MinecartHopper.activateMinecart @0-27`: the rail writes `enabled = !powered`, so a
            // powered activator rail is what disables a hopper cart.
            CartKind::Hopper => {
                assert_eq!(powered, Activation::SetEnabled(false), "MinecartHopper, powered");
                assert_eq!(unpowered, Activation::SetEnabled(true), "MinecartHopper, unpowered");
            }
            // `MinecartCommandBlock.activateMinecart @0-35`: one command per four ticks.
            CartKind::CommandBlock => {
                assert_eq!(powered, Activation::Command, "MinecartCommandBlock, powered");
                assert_eq!(unpowered, Activation::Nothing, "MinecartCommandBlock, unpowered");
            }
            CartKind::Chest | CartKind::Furnace | CartKind::Spawner => {
                assert_eq!(powered, Activation::Nothing, "{kind:?}, powered");
                assert_eq!(unpowered, Activation::Nothing, "{kind:?}, unpowered");
            }
        }
    }
    // `isRideable`/`isFurnace` are `false` on `AbstractMinecart` and overridden once each.
    let rideable: Vec<CartKind> = CartKind::all().into_iter().filter(|k| k.is_rideable()).collect();
    assert_eq!(rideable, vec![CartKind::Rideable], "AbstractMinecart.isRideable @1403 is false");
    let furnaces: Vec<CartKind> = CartKind::all().into_iter().filter(|k| k.is_furnace()).collect();
    assert_eq!(furnaces, vec![CartKind::Furnace], "AbstractMinecart.isFurnace @1408 is false");
}

#[test]
fn the_box_picks_up_or_shoves() {
    // `OldMinecartBehavior.pushAndPickupEntities @18-165`: the branch is
    // `isRideable() && horizontalDistanceSqr >= 0.01`, and inside it a body that is a player, an
    // iron golem or a cart — or a cart that already carries someone, or a body that rides
    // something — is only shoved.
    let plain = CartBody { pushable: true, pushable_by: true, ..at(0.5, 0.0) };
    assert_eq!(contact(CartKind::Rideable, false, 0.04, plain), Some(Contact::Ride));
    assert_eq!(contact(CartKind::Rideable, false, 0.01, plain), Some(Contact::Ride), "the gate is `>=`");
    for (why, body) in [
        ("a player", CartBody { player: true, ..plain }),
        ("an iron golem", CartBody { iron_golem: true, ..plain }),
        ("a cart", CartBody { cart: Some(CartKind::Chest), ..plain }),
        ("a body riding something", CartBody { passenger: true, ..plain }),
    ] {
        assert_eq!(contact(CartKind::Rideable, false, 0.04, body), Some(Contact::Push), "{why} is shoved");
    }
    assert_eq!(
        contact(CartKind::Rideable, true, 0.04, plain),
        Some(Contact::Push),
        "a full cart shoves instead of picking up"
    );
    assert_eq!(
        contact(CartKind::Rideable, false, 0.04, CartBody { pushable_by: false, ..plain }),
        None,
        "`EntitySelector.pushableBy` is the first query's predicate"
    );
    // Below the speed gate the pickup branch is closed whatever the body is: the other branch only
    // shoves a pushable cart it is not carrying.
    assert_eq!(
        contact(CartKind::Rideable, false, 0.0099, plain),
        None,
        "a slow rideable cart picks nothing up and a body is not a cart"
    );
    assert_eq!(
        contact(CartKind::Rideable, false, 0.0099, CartBody { cart: Some(CartKind::Chest), ..plain }),
        Some(Contact::Push),
        "a slow cart shoves the cart it meets"
    );
    assert_eq!(
        contact(CartKind::Chest, false, 0.04, CartBody { cart: Some(CartKind::Chest), ..plain }),
        Some(Contact::Push),
        "a chest cart never picks up, however fast"
    );
    assert_eq!(
        contact(CartKind::Chest, false, 0.04, CartBody { cart: Some(CartKind::Chest), riding: true, ..plain }),
        None,
        "`hasPassenger` stops the shove"
    );
    assert_eq!(
        contact(CartKind::Chest, false, 0.0, CartBody { pushable: false, cart: Some(CartKind::Chest), ..plain }),
        None,
        "`isPushable` stops the shove"
    );
}

#[test]
fn the_push_gate_is_the_squared_ten_thousandth() {
    // `AbstractMinecart.push @56-73`: the gate is `dx*dx + dz*dz >= 9.999999747378752E-5`, the
    // widened float `1e-4f` — so two bodies a hundredth apart push, because the double `0.01 *
    // 0.01` sits just above the float, and two a ten-thousandth closer do not.
    assert!(push(at(0.0, 0.0), at(0.01, 0.0), 0.0).is_some(), "0.01 apart clears 1e-4f");
    assert!(push(at(0.0, 0.0), at(0.0099, 0.0), 0.0).is_none(), "0.0099 apart does not");
    assert!(push(at(0.0, 0.0), at(0.0, -0.02), 0.0).is_some(), "the gate is on both axes");
    // `@83-149` on a body that is not a cart: unit direction, `1/dist` clamped to one, `0.1f`,
    // halved; the cart takes it negated and the body a quarter of it.
    let (cart, body) = push(at(0.0, 0.0), at(0.02, 0.0), 0.0).expect("0.02 apart");
    assert_eq!(cart.x.to_bits(), (-0.05000000074505806f64).to_bits(), "the cart is pushed back");
    assert_eq!(body.x.to_bits(), 0.012500000186264515f64.to_bits(), "the body a quarter of it");
    assert_eq!((cart.y, cart.z, body.y, body.z), (0.0, 0.0, 0.0, 0.0), "the push is horizontal");
    // Two blocks apart the `1/dist` clamp is a half: the push is `0.05f` of the unit direction.
    let (cart, body) = push(at(0.0, 0.0), at(2.0, 0.0), 0.0).expect("2.0 apart");
    assert_eq!(cart.x.to_bits(), (-0.02500000037252903f64).to_bits(), "`keep` is `1/dist`, so a half");
    assert_eq!(body.x.to_bits(), 0.0062500000931322575f64.to_bits(), "and its quarter");
    assert_eq!(0.1_f32 as f64, 0.10000000149011612, "`0.1f` widened, the scale @123 multiplies by");
    // `@26-34`: a body already riding the cart is not pushed.
    assert!(push(at(0.0, 0.0), CartBody { riding: true, ..at(0.02, 0.0) }, 0.0).is_none());
}

#[test]
fn two_carts_push_each_other() {
    // `pushOtherMinecart @28-127`: the direction is the two carts' own (old behaviour), and the
    // pair is quiet unless it is within `0.8f` of the pushing cart's facing.
    let cart = CartBody { cart: Some(CartKind::Rideable), ..at(0.0, 0.0) };
    let other = CartBody { cart: Some(CartKind::Rideable), ..at(0.5, 0.0) };
    let (mine, theirs) = push(cart, other, 0.0).expect("facing +x at yaw 0");
    assert_eq!(mine.x.to_bits(), (-0.05000000074505806f64).to_bits(), "the pusher recoils");
    assert_eq!(theirs.x.to_bits(), 0.05000000074505806f64.to_bits(), "the pushed takes it");
    // A broadside: the other cart sits at +z, the cart faces +x, `|dot|` is `0 < 0.8`.
    let beside = CartBody { cart: Some(CartKind::Rideable), ..at(0.0, 0.5) };
    assert!(push(cart, beside, 0.0).is_none(), "a broadside is silent");
    // Yaw is degrees and `Mth.cos`/`Mth.sin` of `yaw * 0.017453292f`: at 90 the facing is +z.
    assert!(push(cart, beside, 90.0).is_some(), "facing +z at yaw 90");
    // `@291-385` neither furnace: the two velocities are averaged, each cart keeps a fifth of its
    // own, and the average is split by the push.
    let (mine, theirs) = push(moving(0.0, 0.2), CartBody { cart: Some(CartKind::Rideable), ..moving(0.5, 0.1) }, 0.0)
        .expect("0.5 apart, facing +x");
    assert_eq!(mine.x.to_bits(), 0.13999999925494197f64.to_bits(), "the pusher");
    assert_eq!(theirs.x.to_bits(), 0.2200000007450581f64.to_bits(), "the pushed");
    // `@153-219`: the other cart is a furnace and this one is not — the furnace keeps `0.95` of its
    // speed and the plain cart takes the furnace's velocity less the push.
    let (mine, theirs) = push(moving(0.0, 0.5), CartBody { cart: Some(CartKind::Furnace), ..moving(0.5, 0.4) }, 0.0)
        .expect("0.5 apart, facing +x");
    assert_eq!(mine.x.to_bits(), 0.44999999925494194f64.to_bits(), "the plain cart");
    assert_eq!(theirs.x.to_bits(), 0.38f64.to_bits(), "the furnace keeps `0.95`");
    // `@222-288`: the reverse — the furnace is the pusher, so it keeps `0.95` and the plain cart
    // takes the furnace's velocity plus the push.
    let (mine, theirs) = push(
        CartBody { cart: Some(CartKind::Furnace), ..moving(0.0, 0.5) },
        CartBody { cart: Some(CartKind::Rideable), ..moving(0.5, 0.4) },
        0.0,
    )
    .expect("0.5 apart, facing +x");
    assert_eq!(mine.x.to_bits(), 0.475f64.to_bits(), "the furnace keeps `0.95`");
    assert_eq!(theirs.x.to_bits(), 0.6300000007450581f64.to_bits(), "the plain cart");
}

#[test]
fn a_furnace_cart_keeps_half_its_speed() {
    // `MinecartFurnace.getMaxSpeed @0-28` scales the cart's own `getMaxSpeed`: `0.5` on land,
    // `0.75` in water. `comeOffTrack` is where the clamp shows without a rail under the cart: a
    // velocity past the cap is clamped to it, then the air drag of a body in the air is the cart's
    // own (`0.95f`, `basis::body::MINECART`).
    let off = |kind: CartKind, in_water: bool, velocity: f64| {
        let mut cart = Minecart { position: Vec3::new(10.06, 10.0, 30.5), velocity: Vec3::new(velocity, 0.0, 0.0) };
        cart.come_off_track(CartConditions { kind, in_water, ..CartConditions::default() });
        cart
    };
    // `0.4 * 0.5 = 0.2` on land, and `0.3` is under a plain cart's `0.4` but over the furnace's cap.
    let plain = off(CartKind::Rideable, false, 0.3);
    assert_eq!(plain.velocity.x.to_bits(), 0.2849999964237213f64.to_bits(), "a plain cart keeps 0.3");
    let furnace = off(CartKind::Furnace, false, 0.3);
    assert_eq!(furnace.velocity.x.to_bits(), 0.1899999976158142f64.to_bits(), "a furnace cart is clamped to 0.2");
    // `0.2 * 0.75 = 0.15000000000000002` in water — the product of the jar's own two doubles, and
    // not the literal `0.15`.
    let water = off(CartKind::Furnace, true, 0.3);
    assert_eq!(water.velocity.x.to_bits(), 0.14249999821186068f64.to_bits(), "a furnace cart in water");
}

#[test]
fn a_furnace_cart_burns_its_push() {
    // `MinecartFurnace.applyNaturalSlowdown @136-177`: with a push the movement keeps `0.8` and the
    // push is added — `calculateNewPushAlong` leaves a push that already lies along the movement
    // untouched — and with no push the cart decays at `0.98`. Both then take the cart's own
    // friction (`0.96` empty), and the tick's rail steps leave a flat straight run alone.
    let mut cells: HashMap<BlockPos, StateId> = HashMap::new();
    put(&mut cells, [2, 0, 2], RailShape::EastWest, "rail", false);
    let conditions = CartConditions { no_gravity: true, ..CartConditions::default() };

    let mut fed = FurnaceCart {
        cart: Minecart { position: Vec3::new(2.5, 0.0625, 2.5), velocity: Vec3::new(0.3, 0.0, 0.0) },
        push: Vec3::new(0.1, 0.0, 0.0),
        fuel: 3600,
    };
    let mut random = JavaRandom::new(31);
    fed.tick(&cells, conditions, &mut Facing::default(), &mut random);
    assert_eq!(fed.cart.velocity.x.to_bits(), 0.32639999999999997f64.to_bits(), "0.8 * 0.3 + 0.1, then the 0.96");
    assert_eq!(fed.push, Vec3::new(0.1, 0.0, 0.0), "the push lies along the movement and keeps its length");
    // The move is clamped to the furnace's `0.2`, and what the push carries afterwards is not.
    assert_eq!(fed.cart.position, Vec3::new(2.7, 0.0625, 2.5), "half of `0.4` on land, so the move is 0.2");
    assert_eq!(fed.fuel, 3599, "the fuel burns after the move");
    // `MinecartFurnace.tick @61-110`: a tank that still holds fuel draws `nextInt(4)` once — one LCG
    // step, whichever way the smoke's gate falls — so the cart's own random walks a step a tick.
    let mut one_step = JavaRandom::new(31);
    one_step.consume_count(1);
    assert_eq!(random.next_long(), one_step.next_long(), "one draw a fuelled tick");

    let mut spent = FurnaceCart {
        cart: Minecart { position: Vec3::new(2.5, 0.0625, 2.5), velocity: Vec3::new(0.2, 0.0, 0.0) },
        push: Vec3::default(),
        fuel: 0,
    };
    let mut random = JavaRandom::new(31);
    spent.tick(&cells, conditions, &mut Facing::default(), &mut random);
    assert_eq!(spent.cart.velocity.x.to_bits(), 0.18816f64.to_bits(), "0.98 then the 0.96, so no fuel still coasts");
    let mut still = JavaRandom::new(31);
    assert_eq!(random.next_long(), still.next_long(), "an empty tank draws nothing");

    // `MinecartFurnace.addFuel @227-261`: 3600 a can, refused whole past 32000, and the push is
    // `position - player`, not a unit vector.
    let mut cart = FurnaceCart {
        cart: Minecart { position: Vec3::new(3.5, 0.0625, 2.5), velocity: Vec3::default() },
        ..FurnaceCart::default()
    };
    assert!(cart.add_fuel(Vec3::new(0.0, 0.0, 0.0), true), "a fuel item");
    assert_eq!(cart.fuel, 3600);
    assert_eq!(cart.push, Vec3::new(3.5, 0.0, 2.5), "the push points from the player to the cart");
    assert!(!cart.add_fuel(Vec3::new(0.0, 0.0, 0.0), false), "not a fuel item");
    cart.fuel = 32000 - 3600;
    assert!(cart.add_fuel(Vec3::new(0.0, 0.0, 0.0), true), "the eighth can fits");
    assert_eq!(cart.fuel, 32000);
    assert!(!cart.add_fuel(Vec3::new(0.0, 0.0, 0.0), true), "the ninth does not");
}

pub mod basis;
pub mod cell_state;
pub mod mining;
pub mod light;
include!(concat!(env!("OUT_DIR"),"/law_hash.rs"));
pub mod certificate;
pub mod codec;
pub mod footprint;
pub mod pattern;
mod attributes;
pub use attributes::{SpeedModifier, SpeedOperation};
pub mod effects;
pub use effects::{MobEffectInstance, EffectKind};
pub mod core;
pub mod inside;
pub mod face;

pub mod math;
pub mod shapes;
pub mod anvil;
pub mod charge;
pub mod breath;
pub mod cooking;
pub mod mounts;
pub mod trading;
mod state;
mod world;
pub use core::{
    can_fall,
    ServerResourceEvent,
    apply_grounded_step,
    apply_server_resource_event,
    server_freeze_step,
    calculate_fall_damage,
    calculate_fall_power,
    tick,
    try_tick,
    server_tick,
    Refusal,
    tick_with_collision,
    try_tick_with_collision,
    tick_with_contact,
    tick_server_resources
};
pub use shapes::{
    Aabb,
    Axis,
    Vec3,
    VoxelShape
};
pub use state::{
    HurtCooldown,
    Input,
    PlayerState,
    Profile,
    Shared,
    // A state encoding refused by `PlayerState::from_bits`; `Refusal` is the law refusing an unported rule.
    Refusal as BitsRefusal,
    Pose
};
pub use world::{
    block_collision_shape,
    block_pos,
    Block,
    BlockPos,
    BoxWorld,
    CollisionContext,
    ContactDamage,
    Fluid,
    FluidFlowBlock,
    FluidKind,
    GroundedContact,
    Inside,
    World
};

pub mod blast;
pub mod fireball;
pub mod experience;
pub mod decoration;
pub mod fishing;
pub mod tnt;
pub mod combat;
pub mod entity_contact;
pub mod entity_table;
pub mod explosion;

pub mod climb;
pub mod falling;
pub mod fire;
pub mod fluid;
pub mod neighbor;
pub mod piston;
pub mod state_reads;
pub mod ticks;

pub mod boat;
pub mod crystal;
pub mod dragon;
mod dismount;
pub mod elytra;
pub mod interact;
pub mod pearl;
pub mod place;
pub mod player;
pub mod population;
pub use player::death::{below_world, respawn, FELL_OUT_OF_WORLD};
pub mod portal;
pub mod portal_wire;
pub mod weather;
pub mod world_hooks;
pub mod worldgen;

pub mod block_hooks;
pub mod containers;
pub mod env_damage;
pub mod brain;
pub mod growth;
pub mod items;
pub mod items_law;
pub mod minecart;
pub mod mob;
pub mod projectiles;
pub mod redstone;
pub mod sensors;

pub mod solve_meter;
pub mod sim;
pub mod world_entities;

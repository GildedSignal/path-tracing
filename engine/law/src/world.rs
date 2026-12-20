use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;
use crate::basis::cell::{ModelId, StateId};
use crate::fluid::Amount;
use crate::neighbor::Direction;
use crate::{
    math,
    Aabb,
    PlayerState,
    Vec3,
    VoxelShape
};
pub type BlockPos = [i32; 3];

/// Sparse overrides with a conservative extent maintained on insertion.
/// Iteration order never defines collision order: queries still visit z, y, x.
#[derive(Clone, Debug, Default)]
pub struct BlockMap {
    entries: HashMap<BlockPos, Block>,
    bounds: Option<(BlockPos, BlockPos)>,
    unbounded: bool,
    fluids: bool,
    inside_effects: bool,
}
impl BlockMap {
    pub fn insert(&mut self, p: BlockPos, block: Block) -> Option<Block> {
        self.unbounded |= !block.collision_within_cell();
        self.fluids |= block.fluid.kind != FluidKind::Empty;
        self.inside_effects |= block.has_inside_effects();
        self.bounds = Some(self.bounds.map_or((p,p), |bounds| grown(bounds, (p,p))));
        self.entries.insert(p,block)
    }
    pub fn get(&self, p: &BlockPos) -> Option<&Block> {
        holds(*p, self.bounds?).then(|| self.entries.get(p))?
    }
}

/// Whether a cell is inside the inclusive box `lo..=hi`: the one membership test the map's maintained
/// extent, a world's filled regions and every clamped box ask.
#[inline]
fn holds(p: BlockPos, (lo, hi): (BlockPos, BlockPos)) -> bool { (0..3).all(|a| lo[a] <= p[a] && p[a] <= hi[a]) }

/// Whether an inclusive box holds at least one cell: `lo <= hi` on every axis.
#[inline]
fn nonempty((lo, hi): (BlockPos, BlockPos)) -> bool { (0..3).all(|a| lo[a] <= hi[a]) }

/// Two inclusive boxes as the one box holding both — the extent `BlockMap` keeps on insertion, the
/// union `collision_cell_bounds` reduces, and the common case of both being one cell.
fn grown((lo, hi): (BlockPos, BlockPos), (min, max): (BlockPos, BlockPos)) -> (BlockPos, BlockPos) {
    (std::array::from_fn(|a| lo[a].min(min[a])), std::array::from_fn(|a| hi[a].max(max[a])))
}

/// A box cut down to another: each corner taken to the nearer of the two.
fn cut((lo, hi): (BlockPos, BlockPos), (min, max): (BlockPos, BlockPos)) -> (BlockPos, BlockPos) {
    (std::array::from_fn(|a| lo[a].max(min[a])), std::array::from_fn(|a| hi[a].min(max[a])))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FluidKind {
    #[default] Empty,
    Water,
    Lava
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Fluid {
    pub kind: FluidKind,
    /// Surface height for snapshots that already supply the evaluated value.
    pub height: f32,
    /// Current for snapshots that already supply the evaluated vector.
    pub flow: Vec3,
    /// Vanilla amount for a raw water or lava state, in 1..=8.
    pub raw_amount: Option<u8>,
    /// Vanilla FALLING property. A raw current needs both this and raw_amount.
    pub raw_falling: Option<bool>,
}

impl Fluid {
    /// The one decode of a raw state; `None` is a snapshot that supplies the evaluated height or
    /// flow instead. A raw state carries both `raw_amount` and `raw_falling` (the replay reader
    /// writes them together), and its amount is 1..=8, so no raw state is the ambiguous level 8.
    fn raw(self, position: BlockPos) -> Amount {
        match (self.raw_amount, self.raw_falling) {
            (Some(amount @ 1..=8), Some(falling)) => Amount { amount, falling, source: amount == 8 && !falling },
            _ => panic!("raw fluid state needs an amount in 1..=8 and FALLING at {position:?}"),
        }
    }

    // FlowingFluid.getHeight; FlowingFluid.hasSameAbove; FlowingFluid.getOwnHeight
    pub fn surface_height(self, world: &(impl World + ?Sized), [x, y, z]: BlockPos) -> f32 {
        if self.raw_amount.is_none() { return self.height; }
        let above = raw_fluid_block(world, [x, y + 1, z]).fluid.kind == self.kind;
        if above { 1.0 } else { self.raw([x, y, z]).own_height() }
    }

    // FlowingFluid.getFlow; FlowingFluid.affectsFlow; FlowingFluid.isSolidFace
    pub fn current(self, world: &(impl World + ?Sized), [x, y, z]: BlockPos) -> Vec3 {
        if self.raw_amount.is_none() && self.raw_falling.is_none() {
            return self.flow;
        }
        let raw = self.raw([x, y, z]);
        let height = raw.own_height();
        let mut velocity = Vec3::default();
        for side_direction in Direction::HORIZONTAL {
            let [dx, _, dz] = side_direction.step();
            let side = [x + dx, y, z + dz];
            let neighbor = raw_fluid_block(world, side);
            let difference = if neighbor.fluid.kind == self.kind {
                height - neighbor.fluid.raw(side).own_height()
            } else if neighbor.fluid.kind == FluidKind::Empty && !neighbor.flow_properties(side).blocks_motion {
                let below = [side[0], y - 1, side[2]];
                let fluid = raw_fluid_block(world, below).fluid;
                if fluid.kind != self.kind {
                    continue;
                }
                height - (fluid.raw(below).own_height() - 0.8888889f32)
            } else {
                continue;
            };
            if difference != 0.0 {
                velocity.x += (dx as f32 * difference) as f64;
                velocity.z += (dz as f32 * difference) as f64;
            }
        }
        if raw.falling {
            for (direction, side_direction) in Direction::HORIZONTAL.into_iter().enumerate() {
                let [dx, _, dz] = side_direction.step();
                let wall = |p| {
                    let block = raw_fluid_block(world, p);
                    block.fluid.kind != self.kind && block.flow_properties(p).solid_faces[direction]
                };
                if wall([x + dx, y, z + dz])
                    || (!cfg!(feature = "mutant-fluid-wall-above") && wall([x + dx, y + 1, z + dz]))
                {
                    velocity = velocity.normalize().plus(Vec3::new(0.0, -6.0, 0.0));
                    break;
                }
            }
        }
        velocity.normalize()
    }
}

/// Block predicates used by FlowingFluid.getFlow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FluidFlowBlock {
    /// Vanilla BlockState.blocksMotion.
    pub blocks_motion: bool,
    /// isFaceSturdy with IceBlock excluded, in north, east, south, west order.
    pub solid_faces: [bool; 4],
}

fn raw_fluid_block(world: &(impl World + ?Sized), position: BlockPos) -> &Block {
    world.raw_fluid_block(position).unwrap_or_else(|| {
        panic!("raw fluid neighborhood is unavailable at {position:?}")
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Inside {
    #[default] None,
    Cobweb,
    PowderSnow,
    Honey,
    BubbleColumn { drag: bool },
    Fire { soul: bool },
    Campfire { soul: bool },
    BerryBush { hurt: bool },
    Cactus,
    Extinguish,
    Lava,
    EndPortal,
    NetherPortal,
    WitherRose,
    Unsupported(String)
}

/// A damage request emitted by a grounded or inside-block contact hook, or `baseTick` burn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactDamage {
    OnFire,
    InFire { soul: bool },
    Campfire { soul: bool },
    HotFloor,
    SweetBerryBush,
    Cactus,
}

/// `damage_types.tsv`, generated by `engine/world/tools/data_tables.pl` from the jar's
/// `data/minecraft/damage_type/*.json`: one row per damage type, sorted by id —
/// `id  exhaustion  effects  scaling  message_id  death_message_type`.
const DAMAGE_TYPES: &str = include_str!(concat!(env!("PATHTRACING_DATA_DIR"), "/damage_types.tsv"));

/// `damage_type_tags.tsv`, generated by `engine/world/tools/tags.pl` from the jar's
/// `data/minecraft/tags/damage_type`: one row per member, `<tag>\t<damage type>`, both full ids.
const DAMAGE_TYPE_TAGS: &str = include_str!(concat!(env!("PATHTRACING_DATA_DIR"), "/damage_type_tags.tsv"));

static DAMAGE_TAG_TABLE: crate::basis::cell::TagTable = crate::basis::cell::TagTable::new(DAMAGE_TYPE_TAGS);

/// The exhaustion a damage type costs, off its `damage_types.tsv` row. The codec requires the
/// field, so no row carries `-`; a name the table lacks panics — the jar has no answer for an
/// unregistered damage type.
fn damage_exhaustion(id: &str) -> f32 {
    static ROWS: OnceLock<BTreeMap<String, f32>> = OnceLock::new();
    let rows = ROWS.get_or_init(|| {
        let mut map = BTreeMap::new();
        for line in DAMAGE_TYPES.lines() {
            if line.starts_with('#') { continue; }
            let mut fields = line.split('\t');
            let id = fields.next().expect("generated damage row");
            let exhaustion = fields.next().expect("generated damage row");
            map.insert(
                id.trim_start_matches("minecraft:").to_string(),
                exhaustion.parse().expect("damage_types.tsv exhaustion column"),
            );
        }
        map
    });
    *rows.get(id).unwrap_or_else(|| panic!("damage_types.tsv has no row for {id}"))
}

/// What one row of the contact-damage table answers: the amount, the exhaustion it costs, whether
/// it is fire, and whether armor cannot stop it. The amount is what the block's own hook passes
/// to `hurt` — a bytecode fact no data file states; the other three columns are the damage
/// type's data, read off the generated `damage_types.tsv` and `damage_type_tags.tsv`. A contact
/// hook's row is the block's `Inside` or `GroundedContact` one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageRow {
    pub amount: f32,
    pub exhaustion: f32,
    pub fire: bool,
    pub bypasses_armor: bool,
}

impl ContactDamage {
    /// The damage type's registry id — the join key into the jar's generated tables, not a fact
    /// of its own (`DamageTypes.ON_FIRE` &c.).
    fn id(self) -> &'static str {
        match self {
            Self::OnFire => "on_fire",
            Self::InFire { .. } => "in_fire",
            Self::Campfire { .. } => "campfire",
            Self::HotFloor => "hot_floor",
            Self::SweetBerryBush => "sweet_berry_bush",
            Self::Cactus => "cactus",
        }
    }

    /// The amount the block's own hook passes to `hurt` (`CactusBlock.entityInside`,
    /// `MagmaBlock.stepOn`, `Entity.baseTick`'s burn). `soul` is the row's one bit: it doubles
    /// the amount and changes nothing else.
    const fn amount(self) -> f32 {
        match self {
            Self::InFire { soul } | Self::Campfire { soul } => if soul { 2.0 } else { 1.0 },
            _ => 1.0,
        }
    }

    /// The source's row: the amount off the block's hook, the exhaustion off the damage type's
    /// `damage_types.tsv` row, and fire and armour off its `damage_type_tags.tsv` membership
    /// (`DamageTypeTags.IS_FIRE`, `BYPASSES_ARMOR`).
    pub fn row(self) -> DamageRow {
        let id = self.id();
        DamageRow {
            amount: self.amount(),
            exhaustion: damage_exhaustion(id),
            fire: DAMAGE_TAG_TABLE.contains("is_fire", id),
            bypasses_armor: DAMAGE_TAG_TABLE.contains("bypasses_armor", id),
        }
    }

    pub fn raw_amount(self) -> f32 { self.row().amount }

    pub fn exhaustion(self) -> f32 { self.row().exhaustion }

    pub fn is_fire(self) -> bool { self.row().fire }

    pub fn bypasses_armor(self) -> bool { self.row().bypasses_armor }

    /// The table's one constant column: no contact source is a fall source.
    pub fn is_fall(self) -> bool { false }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroundedContact {
    #[default]
    None,
    DamageUnlessCareful(ContactDamage),
}

/// The one declaration of a cell's block: each field, its type, and the value a state that names
/// none gives it (`BlockBehaviour.Properties`; `Block`). The struct and its default come from this
/// list, so a row added here cannot be missing from either.
macro_rules! block {
    ($($(#[$meta:meta])* $field:ident: $ty:ty = $default:expr,)*) => {
        #[derive(Clone, Debug)]
        pub struct Block { $($(#[$meta])* pub $field: $ty,)* }
        impl Default for Block {
            // BlockBehaviour.Properties; Block
            fn default() -> Self { Self { $($field: $default,)* } }
        }
    };
}

block! {
    shape: VoxelShape = VoxelShape::default(),
    inside_shape: Option<VoxelShape> = None,
    water_block: bool = false,
    above_shape: Option<VoxelShape> = None,
    below_shape: Option<VoxelShape> = None,
    sneak_shape: Option<VoxelShape> = None,
    inside_cell_shape: Option<VoxelShape> = None,
    friction: f32 = 0.6,
    speed_factor: f32 = 1.0,
    jump_factor: f32 = 1.0,
    climbable: bool = false,
    scaffolding: bool = false,
    ladder_facing: Option<u8> = None,
    open_trapdoor_facing: Option<u8> = None,
    fluid: Fluid = Fluid::default(),
    fluid_flow: Option<FluidFlowBlock> = None,
    inside: Inside = Inside::None,
    grounded_contact: GroundedContact = GroundedContact::None,
    stuck_multiplier: Option<Vec3> = None,
    unsupported_fall_on: Option<String> = None,
    fall_on_multiplier: f32 = 1.0,
    /// Halves the distance before fall damage. The recording field calls this `bed`.
    bed: bool = false,
    suffocating: bool = false,
    bounce: f32 = 0.0,
    suppresses_bounce: bool = false,
    slime: bool = false,
    fence: bool = false,
    wall_or_gate: bool = false,
    resets_fall_distance: bool = false,
    end_portal_or_gateway: bool = false,
    /// A hook that changes only the world when the player touches the block (a plate, a tripwire, a button).
    world_hook: bool = false,
    /// `LilyPadBlock`: `AbstractBoat.getGroundFriction` skips it.
    lily_pad: bool = false,
    air: bool = true,
}
impl Block {
    pub fn has_inside_effects(&self)->bool { self.inside!=Inside::None || self.stuck_multiplier.is_some() || self.fluid.kind!=FluidKind::Empty }
    pub fn collision_shapes(&self)->impl Iterator<Item=&VoxelShape> {
        std::iter::once(&self.shape).chain(self.above_shape.iter()).chain(self.below_shape.iter()).chain(self.sneak_shape.iter()).chain(self.inside_cell_shape.iter())
    }
    /// No collision shape in any context leaves the block's own cell.
    pub fn collision_within_cell(&self)->bool { self.collision_shapes().all(|shape|shape.within_cell()) }
    /// No context gives a collision shape, so the block cannot collide or suffocate:
    /// a world may omit it from `visit_collision_cells`.
    pub fn never_collides(&self)->bool { self.inside!=Inside::PowderSnow && self.collision_shapes().all(|shape|shape.is_empty()) }
    fn flow_properties(&self, position: BlockPos) -> FluidFlowBlock {
        self.fluid_flow.unwrap_or_else(|| {
            panic!("raw fluid current needs block predicates at {position:?}")
        })
    }

    // Shapes.create
    pub fn boxes(boxes: &[Aabb]) -> Self {
        Self {
            shape: VoxelShape::boxes(boxes),
            air: false,
            ..Self::default()
        }
    }

    // Shapes.block
    pub fn full() -> Self {
        Self {
            suffocating: true,
            ..Self::boxes(&[Aabb::new(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)])
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CollisionContext {
    pub feet_y: f64,
    pub descending: bool,
    pub fall_distance: f64,
    pub leather_boots: bool
}
impl CollisionContext {
    pub const fn empty(feet_y: f64) -> Self {
        Self { feet_y, descending: false, fall_distance: 0.0, leather_boots: false }
    }

    // EntityCollisionContext.<init>
    pub fn of(state: &PlayerState) -> Self {
        Self {
            feet_y: state.bounding_box().min.y,
            descending: state.shift_key_down,
            fall_distance: state.fall_distance,
            leather_boots: state.profile.leather_boots
        }
    }
}
pub trait World {
    /// Observation at the shared native tick entry, including refused ticks.
    fn observe_tick(&self) {}
    /// The body generator's horizontal row for one tick, whatever the medium: the move takes
    /// `stuck · (v + forward)` along the yaw and the velocity the tick leaves is
    /// `drag · (v + forward)`. Air reports the friction under the body times the air drag, water
    /// and lava their inertia, and a `stuck` block (powder snow, cobweb) a multiplier with no
    /// drag, because its move takes the speed away. One row, read by whoever learns a mode.
    fn observe_travel(&self, _forward: f64, _drag: f32, _stuck: f32) {}
    fn observe_speed_factor(&self, _factor: f64) {}
    fn observe_axis_contact(&self,_contact:crate::basis::sweep::AxisContact) {}
    fn block(&self, position: BlockPos) -> &Block;
    /// A partial observation may contain a palette entry whose law is unknown.
    fn known_block(&self, position: BlockPos) -> Result<&Block, &str> { Ok(self.block(position)) }

    #[inline(always)]
    fn hook_block(&self, position: BlockPos) -> &Block { self.block(position) }
    /// The cell's canonical 26.2 block state, when the world holds states.
    fn state_id(&self, _position: BlockPos) -> Option<StateId> { None }
    /// The state's row in the one static generated model table. Pattern keys cache cell digests
    /// by it; the law never reads it.
    fn model_id(&self, position: BlockPos) -> Option<ModelId> { self.state_id(position).and_then(StateId::model) }
    /// `Some(block)` proves every cell of the box `lo..=hi` is loaded and answers every query as
    /// one cell holding `block` (the same reference); `None` proves nothing.
    fn uniform(&self, _lo: BlockPos, _hi: BlockPos) -> Option<&Block> { None }
    #[inline(always)]
    fn fluid_block(&self, position: BlockPos) -> &Block { self.block(position) }

    /// Observation only. These cells remain dependencies when a fast path skips them.
    fn observe_region(&self, _query: crate::footprint::Query, _lo: BlockPos, _hi: BlockPos) {}
    /// Conservative body worldtube, including motion when inside hooks are absent.
    fn observe_sweep(&self, _from: Aabb, _to: Aabb) {}
    /// Observation only: the state groups a step reads, then those it overwrites whole. A
    /// recording world keeps those read before written (map/detail/vocabulary.md, section 3).
    #[inline(always)]
    fn state_footprint(&self, _read: crate::state_reads::StateReads, _written: crate::state_reads::StateReads) {}
    fn read_state(&self, field: crate::state_reads::StateField) {
        self.state_footprint(crate::state_reads::StateReads::of(&[field]), crate::state_reads::StateReads(0));
    }

    /// Conservative certificates: false proves these law hooks are absent.
    fn has_fluid(&self)->bool {true}
    fn has_inside_effects(&self)->bool {true}
    /// Region-scoped certificates: false proves hooks are absent anywhere inside `lo..=hi`.
    fn has_fluid_in(&self, _lo: BlockPos, _hi: BlockPos) -> bool { self.has_fluid() }
    fn has_inside_effects_in(&self, _lo: BlockPos, _hi: BlockPos) -> bool { self.has_inside_effects() }

    fn collision_cell_bounds(&self, _bounds:Aabb,lo:BlockPos,hi:BlockPos)->Option<(BlockPos,BlockPos)> { Some((lo,hi)) }

    /// Visit potentially occupied cells in the original z/y/x order. Omitting a
    /// cell certifies its collision shape is empty and it cannot suffocate.
    fn visit_collision_cells(&self, _bounds: Aabb, lo: BlockPos, hi: BlockPos, mut visit: impl FnMut(BlockPos)->bool) -> bool {
        (lo[2]..=hi[2]).all(|z| (lo[1]..=hi[1]).all(|y| (lo[0]..=hi[0]).all(|x| visit([x,y,z]))))
    }

    /// Raw fluid queries need known cells, including known air. Worlds with
    /// incomplete coverage inside loaded chunks must return None at unknown cells.
    fn raw_fluid_block(&self, position: BlockPos) -> Option<&Block> {
        self.loaded(position).then(|| self.block(position))
    }

    // CollisionGetter.collidesWithSuffocatingBlock; BlockCollisions.computeNext
    fn collides_with_suffocating_block(&self, bounds: Aabb, context: CollisionContext) -> bool {
        !visit_cell_shapes(self, bounds, context, |p, shape, offset| {
            !self.block(p).suffocating || !shape_meets(shape, offset, bounds)
        })
    }

    // BlockGetter.clip; ClipContext.Block.FALLDAMAGE_RESETTING; ClipContext.Fluid.WATER; VoxelShape.clip
    fn fall_reset_clip(&self, from: Vec3, to: Vec3) -> bool {
        let movement = to.minus(from);
        if movement.length_sqr() < 1.0e-7 {
            return false;
        }
        let inside_point = from.plus(movement.scale(0.001));
        crate::basis::ray::cells(from, to, |p| {
            let block = self.hook_block(p);
            let height = if block.resets_fall_distance || block.end_portal_or_gateway {
                1.0
            } else if block.fluid.kind == FluidKind::Water {
                block.fluid.surface_height(self, p) as f64
            } else {
                return false;
            };
            if height < 1.0e-7 {
                return false;
            }
            let bounds = Aabb::new(p[0] as f64, p[1] as f64, p[2] as f64,
                p[0] as f64+1.0, p[1] as f64+height, p[2] as f64+1.0);
            bounds.contains(inside_point) || bounds.clip(from, to).is_some()
        })
    }

    // Level.hasChunkAt
    fn loaded(&self, _position: BlockPos) -> bool {
        true
    }

    // Level.getMinY
    fn min_y(&self) -> i32 {
        -64
    }

    // EnvironmentAttributes.FAST_LAVA
    fn fast_lava(&self) -> bool {
        false
    }

    // Level.getDifficulty
    fn difficulty(&self) -> u8 {
        2
    }

    // GameRules.NATURAL_HEALTH_REGENERATION
    fn natural_regeneration(&self) -> bool {
        true
    }

    // Level.getEntityCollisions; WorldBorder.getCollisionShape
    fn extra_collisions(&self, _bounds: Aabb, _context: CollisionContext) -> Vec<VoxelShape> {
        Vec::new()
    }

    /// Compatibility for worlds implementing the owned extra-collider API.
    /// Runtime worlds override this to lend their existing shapes directly.
    fn visit_extra_collisions(&self, bounds: Aabb, context: CollisionContext,
        mut visit: impl FnMut(crate::shapes::ShapeView<'_>) -> bool) -> bool {
        self.extra_collisions(bounds, context).iter().all(|shape| visit(shape.view()))
    }

    // BlockState.getCollisionShape; PowderSnowBlock.getCollisionShape
    // Overrides must depend only on the block at position and context. Neighbor
    // state belongs in explicit World reads so recorders can see dependencies.
    #[inline]
    fn collision_shape(&self, position: BlockPos, context: CollisionContext) -> &VoxelShape {
        block_collision_shape(self.block(position), position[1], context)
    }

    // Entity.collectCollidersIgnoringWorldBorder: the owned form of `visit_collisions`.
    fn collisions(&self, bounds: Aabb, context: CollisionContext) -> Vec<VoxelShape> {
        let mut result = Vec::new();
        self.visit_collisions(bounds, context, |s| { result.push(s.owned()); true });
        result
    }

    // CollisionGetter.noCollision
    #[inline]
    fn no_collision(&self, bounds: Aabb, context: CollisionContext) -> bool {
        self.visit_collisions(bounds, context, |_| false)
    }

    /// Ordered, borrowed counterpart of collisions. False means the visitor stopped.
    fn visit_collisions(&self, bounds: Aabb, context: CollisionContext,
        mut visit: impl FnMut(crate::shapes::ShapeView<'_>) -> bool) -> bool {
        if !self.visit_extra_collisions(bounds, context, &mut visit) { return false; }
        visit_cell_shapes(self, bounds, context,
            |_, local, offset| !shape_meets(local, offset, bounds) || visit(local.at(offset)))
    }
}

#[derive(Clone, Debug)]
pub struct BoxWorld {
    pub blocks: BlockMap,
    pub regions: Vec<(BlockPos, BlockPos, Block)>,
    pub minimum_y: i32,
    pub fast_lava: bool,
    pub difficulty: u8,
    pub natural_regeneration: bool,
    pub unloaded_chunks: Vec<[i32; 2]>,
    pub extra_shapes: Vec<VoxelShape>,
    air: Block,
}
impl Default for BoxWorld {
    // Level.getMinY; Level.getDifficulty; GameRules.NATURAL_HEALTH_REGENERATION
    fn default() -> Self {
        Self {
            blocks:BlockMap::default(),
            regions:Vec::new(),
            minimum_y:-64,
            fast_lava:false,
            difficulty:2,
            natural_regeneration:true,
            unloaded_chunks:Vec::new(),
            extra_shapes:Vec::new(),
            air:Block { fluid_flow: Some(FluidFlowBlock::default()), ..Block::default() }
        }
    }
}
impl BoxWorld {
    // BlockGetter.getBlockState
    pub fn set(&mut self, pos: BlockPos, block: Block) {
        self.blocks.insert(pos, block);
    }

    // BlockGetter.getBlockState
    pub fn fill(&mut self, min: BlockPos, max: BlockPos, block: Block) {
        self.regions.push((min, max, block));
    }

    /// The boxes this world holds, in the order `block` resolves them: the sparse overrides' extent,
    /// then every filled region, each with whether its shapes stay inside its own cell — which is
    /// what lets a body-tightened query shrink it. One set, read by both collision queries below.
    fn boxes(&self) -> impl Iterator<Item = (BlockPos, BlockPos, bool)> + '_ {
        let map = self.blocks.bounds.map(|(min, max)| (min, max, !self.blocks.unbounded));
        map.into_iter().chain(self.regions.iter().map(|(min, max, block)| (*min, *max, block.collision_within_cell())))
    }

    /// Those boxes, each clamped to the query's cells `lo..=hi` and, when its shapes stay in their
    /// own cell, to the body's own box `tight`: the one shape both collision queries read.
    fn clamped_boxes(&self, lo: BlockPos, hi: BlockPos, tight: (BlockPos, BlockPos)) -> impl Iterator<Item = (BlockPos, BlockPos)> + '_ {
        self.boxes().filter_map(move |(min, max, within)| clamp_to_cells(min, max, lo, hi, tight, within))
    }

    /// The extra colliders — the border's and the bodies' — that meet `bounds`: the one filter the
    /// owned query hands out and the borrowed one walks.
    fn crossing_extra(&self, bounds: Aabb) -> impl Iterator<Item = &VoxelShape> + '_ {
        self.extra_shapes.iter().filter(move |shape| shape.intersects(bounds))
    }
}

/// One box clamped to the query's cells `lo..=hi` and, when its shapes stay in their own cell, to
/// the body's own box; `None` when nothing of it is left inside.
fn clamp_to_cells(min: BlockPos, max: BlockPos, lo: BlockPos, hi: BlockPos,
    tight: (BlockPos, BlockPos), within: bool) -> Option<(BlockPos, BlockPos)> {
    let inside = cut((min, max), (lo, hi));
    let inside = if within { cut(inside, tight) } else { inside };
    nonempty(inside).then_some(inside)
}

/// The cells a body's own box touches: the clamp every collision query makes its boxes to.
#[inline]
fn body_cells(bounds: Aabb) -> (BlockPos, BlockPos) { (block_pos(bounds.min), block_pos(bounds.max)) }

impl World for BoxWorld {
    fn has_fluid(&self)->bool { self.blocks.fluids || self.regions.iter().any(|(_,_,b)|b.fluid.kind!=FluidKind::Empty) }
    fn has_inside_effects(&self)->bool { self.blocks.inside_effects || self.regions.iter().any(|(_,_,b)|b.has_inside_effects()) }
    fn collision_cell_bounds(&self,bounds:Aabb,lo:BlockPos,hi:BlockPos)->Option<(BlockPos,BlockPos)> {
        self.clamped_boxes(lo, hi, body_cells(bounds)).reduce(grown)
    }

    fn visit_collision_cells(&self, bounds: Aabb, lo: BlockPos, hi: BlockPos, mut visit: impl FnMut(BlockPos)->bool) -> bool {
        // The clamp is the same for every row, so it is taken once: the union and the row spans below
        // read one set of boxes.
        let boxes: Vec<(BlockPos, BlockPos)> = self.clamped_boxes(lo, hi, body_cells(bounds)).collect();
        let Some((lo,hi))=boxes.iter().copied().reduce(grown) else {return true;};
        for z in lo[2]..=hi[2] {
            for y in lo[1]..=hi[1] {
                let row = boxes.iter().filter(|(min, max)| min[1] <= y && y <= max[1] && min[2] <= z && z <= max[2]);
                let span = row.map(|(min, max)| (min[0], max[0])).reduce(|(left, right), (a, b)| (left.min(a), right.max(b)));
                if let Some((left, right)) = span {
                    for x in left..=right { if !visit([x, y, z]) { return false; } }
                }
            }
        }
        true
    }
    // Level.hasChunkAt; Level.getMinY; EnvironmentAttributes.FAST_LAVA; Level.getDifficulty;
    // GameRules.NATURAL_HEALTH_REGENERATION — the level's facts, one field each.
    fn loaded(&self, p: BlockPos) -> bool { !self.unloaded_chunks.contains(&[p[0]>>4, p[2]>>4]) }
    fn min_y(&self) -> i32 { self.minimum_y }
    fn fast_lava(&self) -> bool { self.fast_lava }
    fn difficulty(&self) -> u8 { self.difficulty }
    fn natural_regeneration(&self) -> bool { self.natural_regeneration }

    // Level.getEntityCollisions; WorldBorder.getCollisionShape
    fn extra_collisions(&self, bounds: Aabb, _context: CollisionContext) -> Vec<VoxelShape> {
        self.crossing_extra(bounds).cloned().collect()
    }

    fn visit_extra_collisions(&self, bounds: Aabb, _context: CollisionContext,
        mut visit: impl FnMut(crate::shapes::ShapeView<'_>) -> bool) -> bool {
        self.crossing_extra(bounds).all(|shape| visit(shape.view()))
    }

    // BlockGetter.getBlockState
    fn block(&self, pos: BlockPos) -> &Block {
        self.blocks.get(&pos).or_else(|| {
            self.regions.iter().rev().find(|(min, max, _)| holds(pos, (*min, *max))).map(|(_, _, block)| block)
        }).unwrap_or(&self.air)
    }
}

// BlockPos.containing
#[inline(always)]
pub fn block_pos(p: Vec3) -> BlockPos {
    [math::floor(p.x), math::floor(p.y), math::floor(p.z)]
}

/// `BlockCollisions.computeNext`'s one-cell halo: every loaded cell the box touches, with the
/// collision shape that cell answers and the offset it sits at. A cell with no shape is skipped,
/// and `visit` answers whether the walk goes on.
fn visit_cell_shapes<W: World + ?Sized>(world: &W, bounds: Aabb, context: CollisionContext,
    mut visit: impl FnMut(BlockPos, &VoxelShape, Vec3) -> bool) -> bool {
    let eps = Vec3::new(1.0e-7, 1.0e-7, 1.0e-7);
    let (lo, hi) = (block_pos(bounds.min.minus(eps)), block_pos(bounds.max.plus(eps)));
    world.visit_collision_cells(bounds, lo.map(|v| v - 1), hi.map(|v| v + 1), |pos| {
        if !world.loaded(pos) { return true; }
        let shape = world.collision_shape(pos, context);
        shape.is_empty() || visit(pos, shape, Vec3::block_corner(pos))
    })
}

/// Whether one cell's shape, at its world offset, meets `bounds`: `Shapes.joinIsNotEmpty` in the
/// shape's own planes, and for a full-cell shape the same answer off its own box — the one test the
/// collision query and the suffocation query both ask of a cell.
#[inline]
fn shape_meets(shape: &VoxelShape, offset: Vec3, bounds: Aabb) -> bool {
    if shape.is_block() {
        bounds.intersects(Aabb { min: offset, max: offset.plus(Vec3::new(1.0, 1.0, 1.0)) })
    } else {
        shape.at(offset).intersects(bounds)
    }
}

/// `PowderSnowBlock.getCollisionShape`: the sinkable column, the walkable top for leather boots, and
/// no collision at all — the three answers are one table, each shape built once.
fn powder_snow_shape(fall_distance: f64, boots: bool, above: bool, descending: bool) -> &'static VoxelShape {
    static SHAPES: std::sync::OnceLock<[VoxelShape; 3]> = std::sync::OnceLock::new();
    let [sink, walk, none_at_all] = SHAPES.get_or_init(|| [
        VoxelShape::boxes(&[Aabb::new(0.0, 0.0, 0.0, 1.0, 0.9f32 as f64, 1.0)]), Block::full().shape, VoxelShape::default(),
    ]);
    if fall_distance > 2.5 { sink } else if boots && above && !descending { walk } else { none_at_all }
}

#[inline]
pub fn block_collision_shape(block: &Block, pos_y: i32, context: CollisionContext) -> &VoxelShape {
    let above = context.feet_y > pos_y as f64 + 1.0 - 1.0e-5f32 as f64;
    if block.inside == Inside::PowderSnow {
        return powder_snow_shape(context.fall_distance, context.leather_boots, above, context.descending);
    }
    if above && context.descending {
        if let Some(state) = &block.sneak_shape {
            return state;
        }
    }
    if !above && context.feet_y > pos_y as f64 - 1.0e-5f32 as f64 {
        if let Some(state) = &block.inside_cell_shape { return state; }
    }
    if let Some(state) = if above { &block.above_shape } else { &block.below_shape } {
        return state;
    }
    &block.shape
}

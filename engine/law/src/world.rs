use std::collections::HashMap;
use crate::basis::cell::{ModelId, StateId};
use crate::fluid::Amount;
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
        let (lo,hi)=self.bounds.get_or_insert((p,p));
        for a in 0..3 { lo[a]=lo[a].min(p[a]); hi[a]=hi[a].max(p[a]); }
        self.entries.insert(p,block)
    }
    pub fn get(&self, p: &BlockPos) -> Option<&Block> {
        let (lo,hi)=self.bounds?;
        if (0..3).any(|a| p[a]<lo[a] || p[a]>hi[a]) { return None; }
        self.entries.get(p)
    }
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

// Direction.Plane.HORIZONTAL
const HORIZONTAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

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
        if self.raw_amount.is_none() {
            return self.height;
        }
        let own_height = self.raw([x, y, z]).own_height();
        if raw_fluid_block(world, [x, y + 1, z]).fluid.kind == self.kind {
            1.0
        } else {
            own_height
        }
    }

    // FlowingFluid.getFlow; FlowingFluid.affectsFlow; FlowingFluid.isSolidFace
    pub fn current(self, world: &(impl World + ?Sized), [x, y, z]: BlockPos) -> Vec3 {
        if self.raw_amount.is_none() && self.raw_falling.is_none() {
            return self.flow;
        }
        let raw = self.raw([x, y, z]);
        let height = raw.own_height();
        let mut velocity = Vec3::default();
        for [dx, dz] in HORIZONTAL {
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
            for (direction, [dx, dz]) in HORIZONTAL.into_iter().enumerate() {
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

/// What one row of the contact-damage table answers: the amount, the exhaustion it costs, whether
/// it is fire, and whether armor cannot stop it. `data/minecraft/damage_type/*.json` holds these
/// four columns for every damage type; a contact hook's row is the block's `Inside` or
/// `GroundedContact` one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageRow {
    pub amount: f32,
    pub exhaustion: f32,
    pub fire: bool,
    pub bypasses_armor: bool,
}

impl ContactDamage {
    /// The source's row. `soul` is the row's one bit: it doubles the amount and changes nothing else.
    pub const fn row(self) -> DamageRow {
        match self {
            Self::OnFire => DamageRow { amount: 1.0, exhaustion: 0.0, fire: true, bypasses_armor: true },
            Self::InFire { soul: false } | Self::Campfire { soul: false } | Self::HotFloor =>
                DamageRow { amount: 1.0, exhaustion: 0.1, fire: true, bypasses_armor: false },
            Self::InFire { soul: true } | Self::Campfire { soul: true } =>
                DamageRow { amount: 2.0, exhaustion: 0.1, fire: true, bypasses_armor: false },
            Self::SweetBerryBush | Self::Cactus =>
                DamageRow { amount: 1.0, exhaustion: 0.1, fire: false, bypasses_armor: false },
        }
    }

    pub fn raw_amount(self) -> f32 { self.row().amount }

    pub fn exhaustion(self) -> f32 { self.row().exhaustion }

    pub fn is_fire(self) -> bool { self.row().fire }

    pub fn bypasses_armor(self) -> bool { self.row().bypasses_armor }

    /// The table's one constant column: no contact source is a fall source.
    pub fn is_fall(self) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroundedContact {
    #[default]
    None,
    DamageUnlessCareful(ContactDamage),
}

#[derive(Clone, Debug)]
pub struct Block {
    pub shape: VoxelShape,
    pub inside_shape: Option<VoxelShape>,
    pub water_block: bool,
    pub above_shape: Option<VoxelShape>,
    pub below_shape: Option<VoxelShape>,
    pub sneak_shape: Option<VoxelShape>,
    pub inside_cell_shape: Option<VoxelShape>,
    pub friction: f32,
    pub speed_factor: f32,
    pub jump_factor: f32,
    pub climbable: bool,
    pub scaffolding: bool,
    pub ladder_facing: Option<u8>,
    pub open_trapdoor_facing: Option<u8>,
    pub fluid: Fluid,
    pub fluid_flow: Option<FluidFlowBlock>,
    pub inside: Inside,
    pub grounded_contact: GroundedContact,
    pub stuck_multiplier: Option<Vec3>,
    pub unsupported_fall_on: Option<String>,
    pub fall_on_multiplier: f32,
    /// Halves the distance before fall damage. The recording field calls this `bed`.
    pub bed: bool,
    pub suffocating: bool,
    pub bounce: f32,
    pub suppresses_bounce: bool,
    pub slime: bool,
    pub fence: bool,
    pub wall_or_gate: bool,
    pub resets_fall_distance: bool,
    pub end_portal_or_gateway: bool,
    /// A hook that changes only the world when the player touches the block (a plate, a tripwire, a button).
    pub world_hook: bool,
    /// `LilyPadBlock`: `AbstractBoat.getGroundFriction` skips it.
    pub lily_pad: bool,
    pub air: bool,
}
impl Default for Block {
    // BlockBehaviour.Properties; Block
    fn default() -> Self {
        Self {
            shape: VoxelShape::default(),
            inside_shape: None,
            water_block: false,
            above_shape: None,
            below_shape: None,
            sneak_shape: None,
            inside_cell_shape: None,
            friction: 0.6,
            speed_factor: 1.0,
            jump_factor: 1.0,
            climbable: false,
            scaffolding: false,
            ladder_facing: None,
            open_trapdoor_facing: None,
            fluid: Fluid::default(),
            fluid_flow: None,
            inside: Inside::None,
            grounded_contact: GroundedContact::None,
            stuck_multiplier: None,
            unsupported_fall_on: None,
            fall_on_multiplier: 1.0,
            bed: false,
            suffocating: false,
            bounce: 0.0,
            suppresses_bounce: false,
            slime: false,
            fence: false,
            wall_or_gate: false,
            resets_fall_distance: false,
            end_portal_or_gateway: false,
            world_hook: false,
            lily_pad: false,
            air: true
        }
    }
}
impl Block {
    pub fn has_inside_effects(&self)->bool { self.inside!=Inside::None || self.stuck_multiplier.is_some() || self.fluid.kind!=FluidKind::Empty }
    pub fn collision_shapes(&self)->impl Iterator<Item=&VoxelShape> {
        std::iter::once(&self.shape).chain(self.above_shape.iter()).chain(self.below_shape.iter()).chain(self.sneak_shape.iter()).chain(self.inside_cell_shape.iter())
    }
    /// No collision shape in any context leaves the block's own cell.
    pub fn collision_within_cell(&self)->bool { self.collision_shapes().all(|shape|shape.within_cell()) }
    /// `BlockState.isCollisionShapeFullBlock` (`Block.isShapeFullBlock`): the cell's collision
    /// shape is the whole cube. `Entity.moveTowardsClosestSpace` steps out through the neighbours
    /// that answer false here.
    pub fn collision_full_cube(&self)->bool {
        let c = &self.shape.coords;
        !self.shape.is_empty() && [0usize, 1, 2].iter().all(|&a| c[a].first() == Some(&0.0) && c[a].last() == Some(&1.0))
    }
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
        for z in lo[2]..=hi[2] {
            for y in lo[1]..=hi[1] {
                for x in lo[0]..=hi[0] {
                    if !visit([x,y,z]) { return false; }
                }
            }
        }
        true
    }

    /// Raw fluid queries need known cells, including known air. Worlds with
    /// incomplete coverage inside loaded chunks must return None at unknown cells.
    fn raw_fluid_block(&self, position: BlockPos) -> Option<&Block> {
        self.loaded(position).then(|| self.block(position))
    }

    // CollisionGetter.collidesWithSuffocatingBlock; BlockCollisions.computeNext
    fn collides_with_suffocating_block(&self, bounds: Aabb, context: CollisionContext) -> bool {
        let lo = block_pos(bounds.min.minus(Vec3::new(1.0e-7, 1.0e-7, 1.0e-7)));
        let hi = block_pos(bounds.max.plus(Vec3::new(1.0e-7, 1.0e-7, 1.0e-7)));
        !self.visit_collision_cells(bounds,lo.map(|v|v-1),hi.map(|v|v+1), |p| {
                    if !self.loaded(p) || !self.block(p).suffocating {
                        return true;
                    }
                    let shape = self.collision_shape(p, context);
                    !shape_meets(shape, Vec3::block_corner(p), bounds)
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
        for shape in self.extra_collisions(bounds, context) {
            if !visit(shape.view()) { return false; }
        }
        true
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
        let lo = block_pos(bounds.min.minus(Vec3::new(1.0e-7, 1.0e-7, 1.0e-7)));
        let hi = block_pos(bounds.max.plus(Vec3::new(1.0e-7, 1.0e-7, 1.0e-7)));
        self.visit_collision_cells(bounds,lo.map(|v|v-1),hi.map(|v|v+1), |pos| {
                    if !self.loaded(pos) { return true; }
                    let local = self.collision_shape(pos, context);
                    if local.is_empty() { return true; }
                    let offset = Vec3::block_corner(pos);
                    !shape_meets(local, offset, bounds) || visit(local.at(offset))
        })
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
}

/// One box clamped to the query's cells `lo..=hi` and, when its shapes stay in their own cell, to
/// the body's own box; `None` when nothing of it is left inside.
fn clamp_to_cells(mut min: BlockPos, mut max: BlockPos, lo: BlockPos, hi: BlockPos,
    tight: (BlockPos, BlockPos), within: bool) -> Option<(BlockPos, BlockPos)> {
    for a in 0..3 {
        min[a] = min[a].max(lo[a]);
        max[a] = max[a].min(hi[a]);
        if within {
            min[a] = min[a].max(tight.0[a]);
            max[a] = max[a].min(tight.1[a]);
        }
    }
    (0..3).all(|a| min[a] <= max[a]).then_some((min, max))
}
impl World for BoxWorld {
    fn has_fluid(&self)->bool {
        self.blocks.fluids || self.regions.iter().any(|(_,_,b)|b.fluid.kind!=FluidKind::Empty)
    }
    fn has_inside_effects(&self)->bool {
        self.blocks.inside_effects || self.regions.iter().any(|(_,_,b)|b.has_inside_effects())
    }
    fn collision_cell_bounds(&self,bounds:Aabb,lo:BlockPos,hi:BlockPos)->Option<(BlockPos,BlockPos)> {
        let tight = (block_pos(bounds.min), block_pos(bounds.max));
        let mut result: Option<(BlockPos, BlockPos)> = None;
        for (min, max, within) in self.boxes() {
            let Some((min, max)) = clamp_to_cells(min, max, lo, hi, tight, within) else { continue };
            let (rlo, rhi) = result.get_or_insert((min, max));
            for a in 0..3 { rlo[a] = rlo[a].min(min[a]); rhi[a] = rhi[a].max(max[a]); }
        }
        result
    }

    fn visit_collision_cells(&self, bounds: Aabb, lo: BlockPos, hi: BlockPos, mut visit: impl FnMut(BlockPos)->bool) -> bool {
        let Some((lo,hi))=self.collision_cell_bounds(bounds,lo,hi) else {return true;};
        let tight = (block_pos(bounds.min), block_pos(bounds.max));
        for z in lo[2]..=hi[2] {
            for y in lo[1]..=hi[1] {
                let mut span: Option<(i32, i32)> = None;
                for (min, max, within) in self.boxes() {
                    let Some((min, max)) = clamp_to_cells(min, max, lo, hi, tight, within) else { continue };
                    if y < min[1] || y > max[1] || z < min[2] || z > max[2] { continue; }
                    let (left, right) = span.get_or_insert((hi[0], lo[0]));
                    *left = (*left).min(min[0]);
                    *right = (*right).max(max[0]);
                }
                if let Some((left, right)) = span {
                    for x in left..=right { if !visit([x, y, z]) { return false; } }
                }
            }
        }
        true
    }
    // Level.hasChunkAt
    fn loaded(&self, p: BlockPos) -> bool {
        !self.unloaded_chunks.contains(&[p[0]>>4, p[2]>>4])
    }

    // Level.getMinY
    fn min_y(&self) -> i32 {
        self.minimum_y
    }

    // EnvironmentAttributes.FAST_LAVA
    fn fast_lava(&self) -> bool {
        self.fast_lava
    }

    // Level.getDifficulty
    fn difficulty(&self) -> u8 {
        self.difficulty
    }

    // GameRules.NATURAL_HEALTH_REGENERATION
    fn natural_regeneration(&self) -> bool {
        self.natural_regeneration
    }

    // Level.getEntityCollisions; WorldBorder.getCollisionShape
    fn extra_collisions(&self, bounds: Aabb, _context: CollisionContext) -> Vec<VoxelShape> {
        self.extra_shapes.iter().filter(|state|state.intersects(bounds)).cloned().collect()
    }

    fn visit_extra_collisions(&self, bounds: Aabb, _context: CollisionContext,
        mut visit: impl FnMut(crate::shapes::ShapeView<'_>) -> bool) -> bool {
        for shape in &self.extra_shapes {
            if shape.intersects(bounds) && !visit(shape.view()) { return false; }
        }
        true
    }

    // BlockGetter.getBlockState
    fn block(&self, pos: BlockPos) -> &Block {
        if let Some(block) = self.blocks.get(&pos) {
            return block;
        }
        for (min, max, block) in self.regions.iter().rev() {
            if (0..3).all(|a| pos[a] >= min[a] && pos[a] <= max[a]) {
                return block;
            }
        }
        &self.air
    }
}

// BlockPos.containing
#[inline(always)]
pub fn block_pos(p: Vec3) -> BlockPos {
    [math::floor(p.x), math::floor(p.y), math::floor(p.z)]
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
/// no collision at all — one shape per answer, each built once.
fn powder_snow_shape(fall_distance: f64, boots: bool, above: bool, descending: bool) -> &'static VoxelShape {
    static SINK: std::sync::OnceLock<VoxelShape> = std::sync::OnceLock::new();
    static WALK: std::sync::OnceLock<VoxelShape> = std::sync::OnceLock::new();
    static NONE_AT_ALL: std::sync::OnceLock<VoxelShape> = std::sync::OnceLock::new();
    if fall_distance > 2.5 {
        SINK.get_or_init(|| VoxelShape::boxes(&[Aabb::new(0.0, 0.0, 0.0, 1.0, 0.9f32 as f64, 1.0)]))
    } else if boots && above && !descending {
        WALK.get_or_init(|| Block::full().shape)
    } else {
        NONE_AT_ALL.get_or_init(VoxelShape::default)
    }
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

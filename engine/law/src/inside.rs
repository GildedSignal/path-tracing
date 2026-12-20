//! `Entity.applyEffectsFromBlocks` → `Entity.checkInsideBlocks`: the one walk every body runs over the
//! cells its move crossed — one segment per axis of the move, in `Direction.axisStepOrder`
//! (`BlockGetter.forEachBlockIntersectedBetween` over the box at the segment's end, deflated by
//! `1e-5`) — and each cell's `entityInside` row, asked with the body's class (the jar's `instanceof`
//! gates). The rows that move the body (a web's hold, honey's slide, a bubble column) write the
//! [`Toucher`] at once, as the jar's do; the effect kinds are gathered per step as
//! `InsideBlockEffectApplier.StepBasedCollector` gathers them and handed out as [`Op`]s; the hurts a
//! cell asks for are [`ContactDamage`] requests. What a body does with the ops and the requests is
//! its own ledger's: the walk is one, the bodies are rows.
use crate::{
    basis::{ray::{cells_along, BlockSet, SeenBlocks}, sweep::axis_order},
    core::Refusal, world::block_pos, Aabb, BlockPos, ContactDamage, FluidKind, Inside, Vec3, VoxelShape, World,
};

/// The classes the rows ask about: `Player`, another `LivingEntity`, an `AbstractBoat`, anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class { Player, Living, Boat, Other }

/// The body as `entityInside` sees it: where the move left it, the velocity and fall the rows write,
/// `stuckSpeedMultiplier` (zero where no cell holds it), its box, and the gates the rows read.
#[derive(Clone, Copy, Debug)]
pub struct Toucher {
    pub position: Vec3,
    pub velocity: Vec3,
    pub fall: f64,
    pub stuck: Vec3,
    pub width: f32,
    pub height: f32,
    pub on_ground: bool,
    pub alive: bool,
    pub class: Class,
    /// `Player.abilities.flying`: a flying player is neither held (`Player.makeStuckInBlock`) nor lifted.
    pub flying: bool,
    /// `MobEffects.WEAVING`: a web holds the body less.
    pub weaving: bool,
    /// The player's law refuses a row it lacks; a world body walks past it.
    pub refuses: bool,
    /// Report the cells a block hook answers (a hopper, frogspawn): their rows mutate the world.
    pub hooks: bool,
}

impl Toucher {
    /// `Entity.makeBoundingBox` at `p`.
    #[inline]
    pub fn box_at(&self, p: Vec3) -> Aabb { Aabb::from_bottom(p, self.width, self.height) }
    // Entity.makeStuckInBlock; Player.makeStuckInBlock (not while flying)
    fn stick(&mut self, m: Vec3) {
        if !self.flying { self.fall = 0.0; self.stuck = m; }
    }
    fn living(&self) -> bool { matches!(self.class, Class::Player | Class::Living) }
}

/// One effect of the step collector, in the order the body applies them: a kind
/// (`InsideBlockEffectType`, `APPLY_ORDER`), or the hurt that runs after its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op { Freeze, ClearFreeze, FireIgnite, LavaIgnite, Extinguish, LavaHurt, FireHurt(bool) }
const KINDS: [Op; 5] = [Op::Freeze, Op::ClearFreeze, Op::FireIgnite, Op::LavaIgnite, Op::Extinguish];

/// What one walk hands the body: the step collector's ops, the hurt requests in the order the cells
/// asked, honey's slide effects (`maybeDoSlideEffects`, two draws of the level's random each), the
/// wither rose's effect, and the hook cells it met.
#[derive(Debug, Default)]
pub struct Touched {
    step: Option<i32>,
    kinds: u8,
    fire: Vec<bool>,
    lava: u8,
    ops: Vec<Op>,
    pub contacts: Vec<ContactDamage>,
    pub slides: u8,
    pub wither: bool,
    pub hooks: Vec<BlockPos>,
}

impl Touched {
    // InsideBlockEffectApplier.StepBasedCollector.advanceStep: a new step flushes the last.
    pub(crate) fn at(&mut self, step: i32) { if self.step != Some(step) { self.step = Some(step); self.flush(); } }
    pub(crate) fn add(&mut self, kind: Op) { self.kinds |= 1 << KINDS.iter().position(|k| *k == kind).expect("a kind"); }
    fn flush(&mut self) {
        for (i, kind) in KINDS.into_iter().enumerate() {
            if self.kinds & 1 << i != 0 { self.ops.push(kind); }
            if kind == Op::FireIgnite { self.ops.extend(self.fire.drain(..).map(Op::FireHurt)); }
            if kind == Op::LavaIgnite { self.ops.extend((0..std::mem::take(&mut self.lava)).map(|_| Op::LavaHurt)); }
        }
        self.kinds = 0;
    }
    pub(crate) fn lava(&mut self) { self.add(Op::ClearFreeze); self.add(Op::LavaIgnite); self.lava += 1; }
    /// The ops in apply order, the last step flushed.
    pub fn ops(mut self) -> Vec<Op> { self.flush(); self.ops }
}

/// `Entity.checkInsideBlocks` over one move: `start` where it began, `wanted` the move asked of
/// `Entity.collide` (`Movement.axisDependentOriginalMovement`; `None` walks start to end in one
/// segment). A segment's walk spends the budget of 16 steps; a move that spent it walks its end once more.
pub fn walk(body: &mut Toucher, world: &impl World, start: Vec3, wanted: Option<Vec3>) -> Result<Touched, Refusal> {
    let mut out = Touched::default();
    let end = body.position;
    let swept = body.box_at(end).expand(start.minus(end));
    world.observe_region(crate::footprint::Query::Hooks, block_pos(swept.min), block_pos(swept.max));
    if !body.alive || !body.hooks && !world.has_inside_effects_in(block_pos(swept.min), block_pos(swept.max)) { return Ok(out); }
    let delta = end.minus(start);
    let (mut seen, mut budget, mut from) = (SeenBlocks::new(), 16, start);
    if let Some(original) = wanted.filter(|_| delta.length_sqr() > 0.0) {
        for axis in axis_order(original) {
            if delta.get(axis) == 0.0 { continue; }
            let to = from.plus(Vec3::default().with(axis, delta.get(axis)));
            budget -= segment(body, world, from, to, &mut seen, &mut out, budget, delta)?;
            from = to;
        }
    } else {
        budget -= segment(body, world, start, end, &mut seen, &mut out, 16, delta)?;
    }
    if budget <= 0 { segment(body, world, end, end, &mut seen, &mut out, 1, delta)?; }
    Ok(out)
}

// Entity.checkInsideBlocks: one axis segment of the move, cell by cell in the ray's order.
#[allow(clippy::too_many_arguments)]
pub(crate) fn segment(body: &mut Toucher, world: &impl World, from: Vec3, to: Vec3, seen: &mut impl BlockSet, out: &mut Touched,
    budget: i32, delta: Vec3) -> Result<i32, Refusal> {
    let bounds = body.box_at(to).deflate(1.0e-5f32 as f64);
    let large = from.minus(to).length_sqr() > (1.0 - 1.0e-5f32 as f64) * (1.0 - 1.0e-5f32 as f64);
    let (start_box, movement) = (body.box_at(from), to.minus(from));
    let (mut last, mut refused) = (0, None);
    cells_along(from, to, bounds, |p, step| {
        if step >= budget { return false; }
        last = step;
        let block = world.hook_block(p);
        if block.air { return true; }
        let o = Vec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
        let inside = block.inside_shape.as_ref().is_none_or(|shape| start_box.collided_along_view(movement, shape.at(o)));
        let fluid = block.fluid.kind != FluidKind::Empty && start_box.collided_along(movement,
            &VoxelShape::boxes(&[Aabb::new(o.x, o.y, o.z, o.x + 1.0, (p[1] as f32 + block.fluid.surface_height(world, p)) as f64, o.z + 1.0)]));
        if !(inside || fluid) || !seen.insert(p) { return true; }
        if inside {
            out.at(step);
            let cube = Aabb { min: o, max: o.plus(Vec3::new(1.0, 1.0, 1.0)) };
            if let Err(rule) = inside_block(body, world, p, large || bounds.intersects(cube), out, delta) {
                if body.refuses { refused = Some(rule); return false; }
            }
            if body.hooks && world.state_id(p).is_some_and(|s| s.hooks().inside != crate::basis::cell::Hook::None) { out.hooks.push(p); }
        }
        if fluid {
            out.at(step);
            if block.fluid.kind == FluidKind::Water { out.add(Op::Extinguish); } else { out.lava(); }
        }
        true
    });
    match refused { Some(rule) => Err(rule), None => Ok(last + 1) }
}

// WebBlock, PowderSnowBlock, HoneyBlock, BubbleColumnBlock, BaseFireBlock, CampfireBlock,
// SweetBerryBushBlock, CactusBlock, WitherRoseBlock .entityInside
fn inside_block(b: &mut Toucher, world: &impl World, p: BlockPos, intersects: bool, out: &mut Touched, delta: Vec3) -> Result<(), Refusal> {
    let block = world.hook_block(p);
    if let Some(m) = block.stuck_multiplier { b.stick(m); }
    match &block.inside {
        Inside::None => {}
        Inside::Cobweb => b.stick(if b.weaving { Vec3::new(0.5, 0.25, 0.5) } else { Vec3::new(0.25, 0.05f32 as f64, 0.25) }),
        Inside::PowderSnow => {
            // Not a living body, or one whose own cell (`getInBlockState`) is the snow.
            if !b.living() || world.hook_block(block_pos(b.position)).inside == Inside::PowderSnow { b.stick(Vec3::new(0.9f32 as f64, 1.5, 0.9f32 as f64)); }
            out.add(Op::Freeze);
            out.add(Op::Extinguish);
        }
        Inside::Honey => {
            let half = (b.width / 2.0f32) as f64;
            let reach = |c: i32, x: f64| (c as f64 + 0.5 - x).abs() + 1.0e-7 > 0.4375 + half;
            let old_y = crate::block_hooks::honey_old_delta_y(b.velocity.y);
            if !b.on_ground && b.position.y <= p[1] as f64 + 0.9375 - 1.0e-7 && old_y < -0.08 && (reach(p[0], b.position.x) || reach(p[2], b.position.z)) {
                b.velocity = crate::block_hooks::honey_slide(b.velocity);
                b.fall = 0.0;
                // HoneyBlock.doesEntityDoHoneyBlockSlideEffects: living, minecart, primed TNT, boat.
                if b.class != Class::Other { out.slides += 1; }
            }
        }
        // The player's row; the other classes' (`Entity.onInsideBubbleColumn`, the boat's own) are not ported.
        Inside::BubbleColumn { drag } => if b.class == Class::Player && intersects && !b.flying { bubble_column(world, p, *drag, &mut b.velocity, &mut b.fall) },
        Inside::Fire { soul } => { out.add(Op::ClearFreeze); out.add(Op::FireIgnite); out.fire.push(*soul); }
        Inside::Campfire { soul } => out.contacts.push(ContactDamage::Campfire { soul: *soul }),
        Inside::BerryBush { hurt } => if b.living() {
            b.stick(Vec3::new(0.8f32 as f64, 0.75, 0.8f32 as f64));
            if *hurt && (delta.x.abs() >= crate::basis::meta::BERRY_BUSH_HURT_DELTA || delta.z.abs() >= crate::basis::meta::BERRY_BUSH_HURT_DELTA) {
                out.contacts.push(ContactDamage::SweetBerryBush);
            }
        },
        Inside::Cactus => out.contacts.push(ContactDamage::Cactus),
        Inside::Extinguish => out.add(Op::Extinguish),
        Inside::Lava => out.lava(),
        Inside::EndPortal => return Err(Refusal("EndPortalBlock/EndGatewayBlock.entityInside: setAsInsidePortal leaves the dimension".into())),
        Inside::NetherPortal => return Err(Refusal("NetherPortalBlock.entityInside: setAsInsidePortal enters portal".into())),
        Inside::WitherRose => out.wither = b.living(),
        Inside::Unsupported(name) => return Err(Refusal(format!("BlockState.entityInside: {name}"))),
    }
    Ok(())
}

/// `BubbleColumnBlock.entityInside` on a body it meets: open air above takes the above-column cap,
/// submersion the lower cap and clears the fall distance.
pub fn bubble_column(world: &impl World, p: BlockPos, drag: bool, velocity: &mut Vec3, fall: &mut f64) {
    let above = world.block([p[0], p[1] + 1, p[2]]);
    let vy = velocity.y;
    if above.shape.is_empty() && above.fluid.kind == FluidKind::Empty {
        velocity.y = if drag { (-0.9f64).max(vy - 0.03) } else { 1.8f64.min(vy + 0.1) };
    } else {
        velocity.y = if drag { (-0.3f64).max(vy - 0.03) } else { 0.7f64.min(vy + 0.06) };
        *fall = 0.0;
    }
}

//! Recursive coordinate-free Word generators, Zipf emergence, and certified route cache.
//! Exploration never certifies; only the single winning route is recorded and guarded.
use std::collections::{HashMap, HashSet};
use law::{
    Block, BlockPos, CollisionContext, FluidKind, Inside, PlayerState, VoxelShape, World,
    codec,
};
use crate::{Goal, KitOp, inline::List, kit::water_source_state, lattice, solve::WordStep, state_view::StateAt};

/// Peaceful-only resource guard with an exact-bits fallback when survival
/// depends on `food_tick_timer`-gated regeneration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guard {
    pub class: [u64; 4],
    pub health: F32Bits,
    pub fall_distance: u64,
    pub exact: [u32; 5],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct F32Bits(pub u32);

impl Guard {
    pub fn of(s: &PlayerState) -> Self {
        Self {
            class: codec::resource_guards(s.food_level, s.health),
            health: F32Bits(s.health.to_bits()),
            fall_distance: s.fall_distance.to_bits(),
            exact: [
                s.health.to_bits(),
                s.food_level as u32,
                s.saturation.to_bits(),
                s.exhaustion.to_bits(),
                s.food_tick_timer,
            ],
        }
    }

    pub fn admits(self, entry: Self, damage_no_regen: f64) -> bool {
        let entry_health = f32::from_bits(entry.health.0);
        self.class == entry.class
            && self.fall_distance == entry.fall_distance
            && entry_health > 0.0
            && (f64::from(entry_health) > damage_no_regen || self.exact == entry.exact)
    }
}

/// Local `World` wrapper disabling `natural_regeneration` to measure unmitigated
/// damage on a health-changing piece without altering `engine/law`.
pub struct NoRegen<'a, W>(pub &'a W);

impl<W: World> World for NoRegen<'_, W> {
    fn natural_regeneration(&self) -> bool { false }
    fn block(&self, p: BlockPos) -> &Block { self.0.block(p) }
    fn known_block(&self, p: BlockPos) -> Result<&Block, &str> { self.0.known_block(p) }
    fn hook_block(&self, p: BlockPos) -> &Block { self.0.hook_block(p) }
    fn state_id(&self, p: BlockPos) -> Option<law::basis::cell::StateId> { self.0.state_id(p) }
    fn uniform(&self, lo: BlockPos, hi: BlockPos) -> Option<&Block> { self.0.uniform(lo, hi) }
    fn fluid_block(&self, p: BlockPos) -> &Block { self.0.fluid_block(p) }
    fn raw_fluid_block(&self, p: BlockPos) -> Option<&Block> { self.0.raw_fluid_block(p) }
    fn loaded(&self, p: BlockPos) -> bool { self.0.loaded(p) }
    fn min_y(&self) -> i32 { self.0.min_y() }
    fn fast_lava(&self) -> bool { self.0.fast_lava() }
    fn difficulty(&self) -> u8 { self.0.difficulty() }
    fn has_fluid(&self) -> bool { self.0.has_fluid() }
    fn has_inside_effects(&self) -> bool { self.0.has_inside_effects() }
    fn has_fluid_in(&self, lo: BlockPos, hi: BlockPos) -> bool { self.0.has_fluid_in(lo, hi) }
    fn has_inside_effects_in(&self, lo: BlockPos, hi: BlockPos) -> bool { self.0.has_inside_effects_in(lo, hi) }
    fn collision_cell_bounds(&self, b: law::Aabb, lo: BlockPos, hi: BlockPos) -> Option<(BlockPos, BlockPos)> {
        self.0.collision_cell_bounds(b, lo, hi)
    }
    fn visit_collision_cells(&self, b: law::Aabb, lo: BlockPos, hi: BlockPos, visit: impl FnMut(BlockPos) -> bool) -> bool {
        self.0.visit_collision_cells(b, lo, hi, visit)
    }
    fn collision_shape(&self, p: BlockPos, c: CollisionContext) -> &VoxelShape { self.0.collision_shape(p, c) }
    fn extra_collisions(&self, b: law::Aabb, c: CollisionContext) -> Vec<VoxelShape> { self.0.extra_collisions(b, c) }
    fn visit_extra_collisions(&self, b: law::Aabb, c: CollisionContext, v: impl FnMut(law::shapes::ShapeView<'_>) -> bool) -> bool {
        self.0.visit_extra_collisions(b, c, v)
    }
    fn observe_tick(&self) { self.0.observe_tick(); }
}

#[derive(Clone, Debug)]
pub struct Route {
    pub words: List<WordStep, 12>,
    pub ticks: u64,
    pub end: StateAt,
}

pub(crate) fn compose_chain(from: &PlayerState, _goal: Goal, words: List<WordStep, 12>, work: &mut Work) -> Route {
    work.waves += 1;
    work.edge_reads += words.len() as u64;
    work.settled += words.len() as u64 + 1;
    let ticks = words.iter().rev().fold(0u64, |tail, w| tail.checked_add(w.ticks as u64).expect("tick cost overflow"));
    let end = words.last().map(|w| w.end.clone()).unwrap_or_else(|| StateAt::point(from.clone()));
    Route { ticks, words, end }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Work {
    pub waves: u64,
    pub edge_reads: u64,
    pub settled: u64,
    pub law_ticks: u64,
    pub proposals_tried: u64,
    pub proposal_hits: u64,
    pub learn_ticks: u64,
    pub certify_ticks: u64,
    pub words_total: u64,
    pub compounds_total: u64,
    pub acting_law_ticks: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WordId(pub usize);

/// Goal-relative or cardinal-frame aim rule — never a world-fixed angle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AimRule {
    /// Offset in 65536-bin sine units from `lattice::bracket(goal_dx, goal_dz)[0]`.
    GoalOffset(i16),
    /// Cardinal multiple of 90° relative to approach frame `rot` (`0=fwd, 1=right, 2=back, 3=left`).
    RelativeCardinal(u8),
    /// A carried-kit click or hold at a frame-relative cell, moving along a goal-offset yaw.
    Click(KitTemplate),
}

/// The verb of a kit word: what the click does, never which block or where in the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KitVerb {
    Interact,
    Break,
    Place,
    BucketWater,
    BucketPowderSnow,
    BucketPickup,
}

/// A coordinate-free, rotation-invariant kit action: its cell is `(fwd, up, right)` from the
/// body's cell in `approach_frame`, its after-state comes from the verb (or, for a `restore`,
/// from the open obligation at that cell), and the body moves along `GoalOffset(yaw)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KitTemplate {
    pub verb: KitVerb,
    pub fwd: i8,
    pub up: i8,
    pub right: i8,
    pub restore: bool,
    pub yaw: i16,
}

impl KitTemplate {
    /// The template of `op` clicked from `s`, moving along `yaw`.
    pub fn of(op: KitOp, s: &PlayerState, goal: Goal, yaw: u16, restore: bool) -> Option<Self> {
        let (_, fwd, right) = approach_frame(s, goal);
        let p = op.pos();
        let d = [p[0] - s.position.x.floor() as i32, p[1] - s.position.y.floor() as i32, p[2] - s.position.z.floor() as i32];
        let verb = match op {
            KitOp::Interact { .. } => KitVerb::Interact,
            KitOp::Break { .. } => KitVerb::Break,
            KitOp::Place { .. } => KitVerb::Place,
            KitOp::BucketEmpty { after, .. } if after == water_source_state() => KitVerb::BucketWater,
            KitOp::BucketEmpty { .. } => KitVerb::BucketPowderSnow,
            KitOp::BucketPickup { .. } => KitVerb::BucketPickup,
        };
        let base = AimRule::GoalOffset(0).resolve(s, goal, 0);
        Some(Self {
            verb,
            fwd: i8::try_from(d[0] * fwd[0] + d[2] * fwd[1]).ok()?,
            up: i8::try_from(d[1]).ok()?,
            right: i8::try_from(d[0] * right[0] + d[2] * right[1]).ok()?,
            restore,
            yaw: yaw.wrapping_sub(base) as i16,
        })
    }

    /// The world cell this template clicks from `s`.
    pub fn cell(self, s: &PlayerState, goal: Goal) -> BlockPos {
        let (_, fwd, right) = approach_frame(s, goal);
        let (f, r) = (i32::from(self.fwd), i32::from(self.right));
        [
            s.position.x.floor() as i32 + f * fwd[0] + r * right[0],
            s.position.y.floor() as i32 + i32::from(self.up),
            s.position.z.floor() as i32 + f * fwd[1] + r * right[1],
        ]
    }
}

impl AimRule {
    pub fn resolve(self, s: &PlayerState, goal: Goal, rot: u8) -> u16 {
        match self {
            Self::GoalOffset(delta) => {
                let d = goal.center().minus(s.position);
                let base = lattice::bracket(d.x, d.z)[0];
                base.wrapping_add(delta as u16)
            }
            Self::RelativeCardinal(k) => u16::from((rot.wrapping_add(k)) & 3) * 16384,
            Self::Click(t) => Self::GoalOffset(t.yaw).resolve(s, goal, rot),
        }
    }

    pub fn from_yaw(yaw: u16, goal_base: u16, rot: u8) -> Self {
        if yaw == goal_base {
            return Self::GoalOffset(0);
        }
        if yaw.is_multiple_of(16384) {
            return Self::RelativeCardinal(((yaw / 16384) as u8).wrapping_sub(rot) & 3);
        }
        Self::GoalOffset(yaw.wrapping_sub(goal_base) as i16)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EntryClass {
    pub on_ground: bool,
    pub pose: u8,
    pub speed_band: u8,
    pub vy_sign: i8,
    pub sprint_ok: bool,
    pub on_climbable: bool,
    pub in_fluid: bool,
}

impl EntryClass {
    pub fn of(s: &PlayerState) -> Self {
        let h2 = s.velocity.horizontal_sqr();
        let speed_band = if h2 < 0.0025 {
            0
        } else if h2 < 0.0324 {
            1
        } else if h2 < 0.1024 {
            2
        } else {
            3
        };
        let vy_sign = if s.velocity.y > 0.05 {
            1
        } else if s.velocity.y < -0.05 {
            -1
        } else {
            0
        };
        Self {
            on_ground: s.on_ground,
            pose: s.pose as u8,
            speed_band,
            vy_sign,
            sprint_ok: codec::resource_guards(s.food_level, s.health)[3] != 0,
            on_climbable: s.on_climbable,
            in_fluid: s.in_water || s.in_lava,
        }
    }

    /// Two classes compose along a cycle when discrete regime matches (speed can warm or stabilize).
    pub fn compatible(self, other: Self) -> bool {
        self.on_ground == other.on_ground
            && self.pose == other.pose
            && self.sprint_ok == other.sprint_ok
            && self.on_climbable == other.on_climbable
            && self.in_fluid == other.in_fluid
            && (self.speed_band == other.speed_band || (self.speed_band >= 1 && other.speed_band >= 1))
    }
}

/// Cardinal approach orientation `rot in 0..4` aligned with Minecraft yaw quadrants:
/// `0 = +Z (yaw 0)`, `1 = -X (yaw 90)`, `2 = -Z (yaw 180)`, `3 = +X (yaw 270)`.
pub fn approach_frame(s: &PlayerState, goal: Goal) -> (u8, [i32; 2], [i32; 2]) {
    let d = goal.center().minus(s.position);
    let (dx, dz) = if d.horizontal_sqr() > 1e-6 {
        (d.x, d.z)
    } else {
        (s.velocity.x, s.velocity.z)
    };
    let (rot, fwd, right) = if dz.abs() >= dx.abs() {
        if dz >= 0.0 {
            (0, [0, 1], [-1, 0])
        } else {
            (2, [0, -1], [1, 0])
        }
    } else if dx < 0.0 {
        (1, [-1, 0], [0, -1])
    } else {
        (3, [1, 0], [0, 1])
    };
    (rot, fwd, right)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DefectSig {
    pub fine: u64,
    pub coarse: u64,
    pub rot: u8,
}

#[inline]
fn fnv(mut h: u64, val: u64) -> u64 {
    h ^= val;
    h.wrapping_mul(0x100000001b3)
}

fn hash_rotated_coords(mut h: u64, coords: &[f64], mirror: bool) -> u64 {
    h = fnv(h, coords.len() as u64);
    if mirror {
        for &c in coords.iter().rev() {
            h = fnv(h, (1.0 - c).to_bits());
        }
    } else {
        for &c in coords {
            h = fnv(h, c.to_bits());
        }
    }
    h
}

/// Zero-allocation, block-name-free physics presence tag matching `codec::legs_model`
/// rotated into the local approach frame so flowers/buttons/plates match air and
/// identical terrain rotated 90 degrees matches identically.
fn cell_legs_tag(loaded: bool, b: &Block, rot: u8) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    h = fnv(h, u64::from(loaded));
    if !loaded {
        return h;
    }
    let has_inside = b.inside != Inside::None || b.stuck_multiplier.is_some();
    let effective_air = has_inside && b.air;
    h = fnv(h, u64::from(effective_air));
    h = fnv(h, b.shape.is_empty() as u64 | ((b.shape.is_block() as u64) << 1));
    if !b.shape.is_empty() && !b.shape.is_block() {
        let (ax_f, mir_f, ax_r, mir_r) = match rot & 3 {
            0 => (2, false, 0, true),
            1 => (0, true, 2, true),
            2 => (2, true, 0, false),
            _ => (0, false, 2, false),
        };
        h = hash_rotated_coords(h, &b.shape.coords[ax_f], mir_f);
        h = hash_rotated_coords(h, &b.shape.coords[1], false);
        h = hash_rotated_coords(h, &b.shape.coords[ax_r], mir_r);
    }
    h = fnv(h, b.above_shape.is_some() as u64 | ((b.below_shape.is_some() as u64) << 1)
        | ((b.sneak_shape.is_some() as u64) << 2) | ((b.inside_cell_shape.is_some() as u64) << 3));
    h = fnv(h, b.friction.to_bits() as u64);
    h = fnv(h, b.speed_factor.to_bits() as u64);
    h = fnv(h, b.jump_factor.to_bits() as u64);
    let inside_tag = match b.inside {
        Inside::None => 0u64,
        Inside::Cobweb => 1,
        Inside::PowderSnow => 2,
        Inside::Honey => 3,
        Inside::Unsupported(_) => 4,
        Inside::BubbleColumn { drag } => 5 + u64::from(drag),
        Inside::Fire { soul } => 7 + u64::from(soul),
        Inside::Campfire { soul } => 9 + u64::from(soul),
        Inside::BerryBush { hurt } => 11 + u64::from(hurt),
        Inside::Cactus => 13,
        Inside::Extinguish => 14,
        Inside::Lava => 15,
        Inside::EndPortal => 16,
        Inside::NetherPortal => 17,
        Inside::WitherRose => 18,
    };
    let flags = (b.climbable as u64)
        | ((b.scaffolding as u64) << 1)
        | ((b.bed as u64) << 2)
        | ((b.bounce != 0.0) as u64) << 3
        | ((b.slime as u64) << 4)
        | ((b.fence as u64) << 5)
        | ((b.wall_or_gate as u64) << 6)
        | ((b.resets_fall_distance as u64) << 7)
        | ((b.end_portal_or_gateway as u64) << 8)
        | ((b.fluid.kind as u64) << 10)
        | (inside_tag << 13);
    h = fnv(h, flags);
    if b.fluid.kind != FluidKind::Empty {
        h = fnv(h, b.fluid.height.to_bits() as u64);
    }
    if let Some(m) = b.stuck_multiplier {
        h = fnv(h, m.x.to_bits());
        h = fnv(h, m.y.to_bits());
    }
    h
}

pub fn defect_sig(world: &impl World, s: &PlayerState, goal: Goal) -> DefectSig {
    let (rot, fwd, right) = approach_frame(s, goal);
    let ox = s.position.x.floor() as i32;
    let oy = s.position.y.floor() as i32;
    let oz = s.position.z.floor() as i32;
    let mut coarse = 0xcbf29ce484222325u64;
    let mut fine = 0xcbf29ce484222325u64;
    coarse = fnv(coarse, u64::from(s.main_supporting_block.is_some()));
    fine = fnv(fine, u64::from(s.main_supporting_block.is_some()));

    for df in -1i32..=4 {
        for dr in -1i32..=1 {
            for dy in -1i32..=2 {
                let p = [
                    ox + df * fwd[0] + dr * right[0],
                    oy + dy,
                    oz + df * fwd[1] + dr * right[1],
                ];
                let (tag, fam_tag) = match world.known_block(p) {
                    Ok(b) => {
                        let loaded = world.loaded(p);
                        (cell_legs_tag(loaded, b, rot), crate::hyper_seam::family_class_tag(b, loaded))
                    }
                    Err(_) => (0xdead_beef_cafe_0001, 0xdead_beef_cafe_0001),
                };
                fine = fnv(fine, tag);
                if (0..=3).contains(&df) && dr == 0 && (-1..=1).contains(&dy) {
                    coarse = fnv(coarse, fam_tag);
                }
            }
        }
    }
    DefectSig { fine, coarse, rot }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum WordBody {
    Atomic { program: u16, aim: AimRule, max_ticks: u16 },
    /// Recursive compound word of arbitrary length and arbitrary nesting depth.
    Compound(Vec<WordId>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EffectKey {
    pub entry: EntryClass,
    pub dy_band: i8,
    pub reach_band: u8,
}

impl EffectKey {
    #[inline]
    pub fn of(entry: EntryClass, dy: i32, dist: f64) -> Self {
        let dy_band = if dy > 0 { 1 } else if dy < 0 { -1 } else { 0 };
        let reach_band = if dist <= 1.5 { 0 } else if dist <= 3.5 { 1 } else { 2 };
        Self { entry, dy_band, reach_band }
    }
}

#[derive(Clone, Debug)]
pub struct Word {
    pub id: WordId,
    pub entry: EntryClass,
    pub exit: EntryClass,
    pub defect_fine: u64,
    pub defect_coarse: u64,
    pub body: WordBody,
    pub delta_along: f32,
    pub delta_y: i8,
    pub ticks_min: u32,
    pub ticks_max: u32,
    /// Universal self-chaining rule: valid whenever exit regime feeds entry regime and makes progress.
    pub self_chains: bool,
    /// Holds a kit click somewhere inside: only a carried kit runs it.
    pub clicks: bool,
    pub hits: u64,
    pub ticks_served: u64,
    pub tries: u64,
    pub successes: u64,
    pub ticks_spent: u64,
}

impl Word {
    #[inline]
    pub fn minton_allowed_guess(&self) -> bool {
        self.tries < 6 || self.successes.saturating_mul(6) >= self.tries
    }

    fn zipf_score(&self) -> u128 {
        let base = u128::from(self.hits).saturating_mul(u128::from(self.ticks_served.max(1)));
        let depth_bonus = if matches!(self.body, WordBody::Compound(_)) { 4 } else { 1 };
        let chain_bonus = if self.self_chains { 2 } else { 1 };
        let raw = base * depth_bonus * chain_bonus;
        if self.tries >= 4 {
            (raw.saturating_mul(u128::from(self.successes.saturating_add(1))) / u128::from(self.tries.saturating_add(1))).max(1)
        } else {
            raw
        }
    }
}

#[derive(Clone, Debug)]
pub struct ObservedStep {
    pub program: u16,
    pub aim: AimRule,
    pub ticks: u32,
    pub entry: EntryClass,
    pub exit: EntryClass,
    pub defect_fine: u64,
    pub defect_coarse: u64,
    pub delta_along: f32,
    pub delta_y: i8,
}

#[derive(Clone, Debug)]
pub struct CachedRoute {
    pub kit_key: u64,
    pub motion_key: Vec<u64>,
    pub guard: Guard,
    pub damage_no_regen: f64,
    pub route: Route,
    pub lo: BlockPos,
    pub hi: BlockPos,
    /// Each distinct cell answer and the last word that needs it.
    pub(crate) reads: Vec<(BlockPos, u8, u128, usize)>,
    pub(crate) valid_from: usize,
    pub(crate) has_edits: bool,
    pub env: (u8, bool, i32, bool),
}

pub(crate) fn motion_key(s: &PlayerState) -> Vec<u64> {
    use law::state_reads::StateField as F;
    let mut key = Vec::with_capacity(48);
    for &field in F::ALL {
        if matches!(
            field,
            F::t | F::fall_distance | F::health | F::food_level | F::saturation | F::exhaustion | F::food_tick_timer
        ) {
            continue;
        }
        s.push_field_bits(field, &mut key);
    }
    key
}

fn rebase_route(orig: &Route, first: usize, start_t: u64) -> Route {
    let mut route = if first == 0 {
        orig.clone()
    } else {
        let skipped_t = orig.words[first - 1].end.t - (orig.end.t - orig.ticks);
        Route {
            words: orig.words[first..].iter().cloned().collect(),
            ticks: orig.ticks - skipped_t,
            end: orig.end.clone(),
        }
    };
    let old_start = orig.end.t - route.ticks;
    if start_t != old_start {
        let rebase_t = |t: u64| {
            if t >= old_start { start_t.saturating_add(t - old_start) }
            else { start_t.saturating_sub(old_start - t) }
        };
        for w in &mut route.words {
            w.expected_end_t = rebase_t(w.expected_end_t);
            w.end.t = rebase_t(w.end.t);
            for event in &mut w.events.marks { event.tick = rebase_t(event.tick); }
            if let Some(span) = &mut w.events.span { span.start.t = rebase_t(span.start.t); }
        }
        route.end.t = rebase_t(route.end.t);
    }
    route
}

fn answers_read(world: &impl World, p: BlockPos, mask: u8, digest: u128) -> bool {
    world.known_block(p).ok()
        .and_then(|block| codec::cell(block, world.loaded(p), mask).ok())
        .is_some_and(|cell| codec::digest(cell.bytes()) == digest)
}

impl CachedRoute {
    fn suffix_entry(&self, start: &PlayerState) -> impl Iterator<Item = usize> + '_ {
        // The movement accumulator is overwritten before its first read by the next law tick.
        // Observation cannot supply its previous value. The clock is rebased, all other
        // state including resources, velocity and contact phase has to match the proved point.
        let mut observed = start.clone();
        observed.t = 0;
        observed.movement_this_tick = None;
        let mut bits = None;
        (self.valid_from.max(1)..self.route.words.len()).filter(move |&i| {
            let end = &self.route.words[i - 1].end;
            if end.position != observed.position || end.velocity != observed.velocity { return false; }
            let mut witnessed = end.materialize();
            witnessed.t = 0;
            witnessed.movement_this_tick = None;
            &witnessed.bits() == bits.get_or_insert_with(|| observed.bits())
        })
    }

    fn invalidate(&mut self, world: &impl World, affected: impl Fn(BlockPos) -> bool) -> bool {
        let broken = self.reads.iter()
            .filter(|&&(p, mask, digest, last)| {
                last >= self.valid_from && affected(p) && !answers_read(world, p, mask, digest)
            })
            .map(|&(_, _, _, last)| last)
            .max();
        if let Some(last) = broken {
            if self.has_edits { return false; }
            self.valid_from = last + 1;
            self.reads.retain(|&(_, _, _, last)| last >= self.valid_from);
        }
        self.valid_from < self.route.words.len()
    }
}

#[derive(Default)]
pub struct WordStore {
    pub work: Work,
    words: Vec<Word>,
    by_atomic: HashMap<(EntryClass, u64, u16, AimRule), WordId>,
    by_compound: HashMap<Vec<WordId>, WordId>,
    pair_counts: HashMap<(WordId, WordId), u32>,
    fine_index: HashMap<(u64, EntryClass), Vec<WordId>>,
    coarse_index: HashMap<(u64, EntryClass), Vec<WordId>>,
    effect_index: HashMap<EffectKey, Vec<WordId>>,
    zipf_head: HashMap<EntryClass, Vec<WordId>>,
    routes: HashMap<Goal, Vec<CachedRoute>>,
    dirty: bool,
}

impl WordStore {
    pub fn word(&self, id: WordId) -> &Word {
        &self.words[id.0]
    }

    pub fn has_certificates(&self) -> bool {
        !self.routes.is_empty()
    }

    pub fn route(&self, start: &PlayerState, goal: Goal) -> Option<Route> {
        self.route_for_kit(start, goal, 0)
    }

    pub fn route_for_kit(&self, start: &PlayerState, goal: Goal, kit_key: u64) -> Option<Route> {
        let list = self.routes.get(&goal)?;
        let mk = motion_key(start);
        let guard = Guard::of(start);
        let entry = list
            .iter()
            .find(|c| c.valid_from == 0 && c.kit_key == kit_key && c.motion_key == mk && c.guard.admits(guard, c.damage_no_regen))?;
        Some(rebase_route(&entry.route, 0, start.t))
    }

    pub fn route_for_kit_in_world(
        &self,
        start: &PlayerState,
        goal: Goal,
        kit_key: u64,
        world: &impl World,
    ) -> Option<Route> {
        self.witnessed_route(start, goal, kit_key, world).map(|(route, _)| route)
    }

    pub(crate) fn witnessed_route(
        &self,
        start: &PlayerState,
        goal: Goal,
        kit_key: u64,
        world: &impl World,
    ) -> Option<(Route, usize)> {
        let list = self.routes.get(&goal)?;
        if !goal.effect_available(world) { return None; }
        let mk = motion_key(start);
        let guard = Guard::of(start);
        let env = (world.difficulty(), world.natural_regeneration(), world.min_y(), world.fast_lava());
        let mut best = None;
        let mut best_t = u64::MAX;
        for entry in list.iter().filter(|c| c.kit_key == kit_key && c.env == env) {
            let whole = entry.valid_from == 0 && entry.motion_key == mk && entry.guard.admits(guard, entry.damage_no_regen);
            let suffix = (!entry.has_edits).then(|| entry.suffix_entry(start)).into_iter().flatten();
            for first in whole.then_some(0).into_iter().chain(suffix) {
                let ticks = if first == 0 { entry.route.ticks } else { entry.route.end.t - entry.route.words[first - 1].end.t };
                if ticks < best_t && entry.reads.iter().all(|&(p, mask, digest, last)| {
                    last < first || answers_read(world, p, mask, digest)
                }) {
                    best = Some((entry, first));
                    best_t = ticks;
                }
            }
        }
        best.map(|(entry, first)| (rebase_route(&entry.route, first, start.t), first))
    }

    /// An observed body at a recorded boundary may have different momentum or resources.
    /// It can request a new witness for these generators. Coordinates only locate the joint.
    pub(crate) fn suffix_proposal(&self, start: &PlayerState, goal: Goal, kit_key: u64) -> Option<(Route, usize)> {
        let (entry, first) = self.routes.get(&goal)?.iter()
            .filter(|entry| !entry.has_edits && entry.kit_key == kit_key)
            .flat_map(|entry| (entry.valid_from.max(1)..entry.route.words.len())
                .filter(move |&i| entry.route.words[i - 1].end.position == start.position)
                .map(move |i| (entry, i)))
            .min_by_key(|(entry, i)| entry.route.end.t - entry.route.words[*i - 1].end.t)?;
        let mut route = rebase_route(&entry.route, first, start.t);
        for word in &mut route.words {
            word.events = Default::default();
        }
        Some((route, first))
    }

    pub fn file_route(&mut self, start: &PlayerState, goal: Goal, cached: CachedRoute) {
        self.file_route_for_kit(start, goal, 0, cached);
    }

    pub fn file_route_for_kit(&mut self, _start: &PlayerState, goal: Goal, kit_key: u64, mut cached: CachedRoute) {
        cached.kit_key = kit_key;
        let bucket = self.routes.entry(goal).or_default();
        if let Some(slot) = bucket.iter_mut().find(|c| {
            c.kit_key == cached.kit_key
                && c.motion_key == cached.motion_key
                && c.guard == cached.guard
                && c.damage_no_regen == cached.damage_no_regen
        }) {
            *slot = cached;
        } else {
            bucket.push(cached);
        }
    }

    /// Invalidate only cached routes whose recorded cell answers changed at `p`.
    pub fn edit(&mut self, codec: &mut codec::Interner, p: BlockPos, world: &impl World) -> usize {
        let _ = codec;
        if self.routes.is_empty() {
            return 0;
        }
        let mut removed = 0usize;
        self.routes.retain(|_, list| {
            let before = list.len();
            list.retain_mut(|entry| {
                let in_box = (0..3).all(|a| entry.lo[a] <= p[a] && p[a] <= entry.hi[a]);
                if !in_box {
                    return true;
                }
                entry.invalidate(world, |cp| cp == p)
            });
            removed += before - list.len();
            !list.is_empty()
        });
        removed
    }

    /// Invalidate cached routes whose recorded reads inside `section` changed; skips non-overlapping sections in O(routes).
    pub fn edit_section(&mut self, codec: &mut codec::Interner, section: BlockPos, world: &impl World) -> usize {
        let _ = codec;
        if self.routes.is_empty() {
            return 0;
        }
        let sx0 = section[0] * 16; let sy0 = section[1] * 16; let sz0 = section[2] * 16;
        let sx1 = sx0 + 15; let sy1 = sy0 + 15; let sz1 = sz0 + 15;
        let mut removed = 0usize;
        self.routes.retain(|_, list| {
            let before = list.len();
            list.retain_mut(|entry| {
                let overlaps = entry.lo[0] <= sx1 && entry.hi[0] >= sx0
                    && entry.lo[1] <= sy1 && entry.hi[1] >= sy0
                    && entry.lo[2] <= sz1 && entry.hi[2] >= sz0;
                if !overlaps {
                    return true;
                }
                entry.invalidate(world, |cp| (0..3).all(|a| cp[a].div_euclid(16) == section[a]))
            });
            removed += before - list.len();
            !list.is_empty()
        });
        removed
    }

    pub fn environment_event(&mut self) -> usize {
        let count = self.routes.values().map(Vec::len).sum();
        self.routes.clear();
        count
    }

    fn fill_stage<'a, F: Fn(EntryClass) -> Option<&'a Vec<WordId>>>(
        &self,
        entries: &[EntryClass; 4],
        stage_cap: usize,
        total_cap: usize,
        filter_minton: bool,
        out: &mut Vec<WordId>,
        seen: &mut HashSet<WordId>,
        lookup: F,
    ) {
        let start = out.len();
        for &e in entries {
            if out.len() - start >= stage_cap || out.len() >= total_cap {
                break;
            }
            if let Some(list) = lookup(e) {
                for &id in list {
                    if out.len() - start >= stage_cap || out.len() >= total_cap {
                        break;
                    }
                    if (!filter_minton || self.words[id.0].minton_allowed_guess()) && seen.insert(id) {
                        out.push(id);
                    }
                }
            }
        }
    }

    fn collect_matching(
        &self,
        sig: DefectSig,
        entry: EntryClass,
        desired: Option<(i32, f64)>,
        fine_cap: usize,
        coarse_cap: usize,
        effect_cap: usize,
        head_cap: usize,
        total_cap: usize,
    ) -> (Vec<WordId>, usize) {
        let bands: [u8; 4] = match entry.speed_band {
            0 => [0, 1, 2, 3],
            1 => [1, 2, 0, 3],
            2 => [2, 3, 1, 0],
            _ => [3, 2, 1, 0],
        };
        let mut entries = [entry; 4];
        for (slot, &b) in entries.iter_mut().zip(bands.iter()) {
            slot.speed_band = b;
        }
        let mut out = Vec::with_capacity(total_cap);
        let mut seen = HashSet::new();
        self.fill_stage(&entries, fine_cap, total_cap, false, &mut out, &mut seen, |e| {
            self.fine_index.get(&(sig.fine, e))
        });
        let fine = out.len();
        if coarse_cap > 0 {
            self.fill_stage(&entries, coarse_cap, total_cap, true, &mut out, &mut seen, |e| {
                self.coarse_index.get(&(sig.coarse, e))
            });
        }
        if effect_cap > 0 {
            if let Some((dy, dist)) = desired {
                self.fill_stage(&entries, effect_cap, total_cap, true, &mut out, &mut seen, |e| {
                    self.effect_index.get(&EffectKey::of(e, dy, dist))
                });
            }
        }
        if head_cap > 0 {
            self.fill_stage(&entries, head_cap, total_cap, true, &mut out, &mut seen, |e| {
                self.zipf_head.get(&e)
            });
        }
        (out, fine)
    }

    /// Top Zipf/Pareto-ranked matching words filtered by the empirical Minton utility gate on
    /// non-exact tiers (fine -> coarse -> desired effect -> general regime head).
    pub fn propose_for_effect(&self, sig: DefectSig, entry: EntryClass, desired: Option<(i32, f64)>, kit: bool) -> Vec<(WordId, bool)> {
        let (out, fine) = self.collect_matching(sig, entry, desired, 8, 3, 4, 2, 12);
        out.into_iter().enumerate().filter(|&(_, w)| kit || !self.words[w.0].clicks).map(|(i, w)| (w, i < fine)).collect()
    }

    /// Compatible wrapper delegating to `propose_for_effect` with no desired effect filter.
    pub fn propose(&self, sig: DefectSig, entry: EntryClass, kit: bool) -> Vec<(WordId, bool)> {
        self.propose_for_effect(sig, entry, None, kit)
    }

    /// Tight defect-local movement words for Phase B guidance (fine matches only, max 4).
    pub fn propose_local(&self, sig: DefectSig, entry: EntryClass) -> Vec<WordId> {
        let (mut out, _) = self.collect_matching(sig, entry, None, 4, 0, 0, 0, 4);
        out.retain(|&w| !self.words[w.0].clicks);
        out
    }

    /// Update empirical Minton utility stats after attempting `id` in Phase A.
    pub fn record_outcome(&mut self, id: WordId, succeeded: bool, ticks: u64) {
        if let Some(w) = self.words.get_mut(id.0) {
            w.tries = w.tries.saturating_add(1);
            if succeeded {
                w.successes = w.successes.saturating_add(1);
            }
            w.ticks_spent = w.ticks_spent.saturating_add(ticks);
            self.dirty = true;
        }
    }

    /// Record a winning sequence, emerging compounds by frequency and pruning dominated / tail noise.
    pub fn promote_route(&mut self, steps: &[ObservedStep]) {
        if steps.is_empty() {
            return;
        }
        let mut seq = Vec::with_capacity(steps.len());
        for s in steps {
            let body = WordBody::Atomic { program: s.program, aim: s.aim, max_ticks: 96 };
            let key = (s.entry, s.defect_coarse, s.program, s.aim);
            let id = if let Some(&existing) = self.by_atomic.get(&key) {
                let w = &mut self.words[existing.0];
                w.hits += 1;
                w.ticks_served += u64::from(s.ticks);
                w.ticks_min = w.ticks_min.min(s.ticks);
                w.ticks_max = w.ticks_max.max(s.ticks);
                w.delta_along = w.delta_along.max(s.delta_along);
                existing
            } else {
                let id = WordId(self.words.len());
                let self_chains = s.entry.compatible(s.exit) && (s.delta_along > 0.25 || s.delta_y != 0);
                self.words.push(Word {
                    id,
                    entry: s.entry,
                    exit: s.exit,
                    defect_fine: s.defect_fine,
                    defect_coarse: s.defect_coarse,
                    body,
                    delta_along: s.delta_along,
                    delta_y: s.delta_y,
                    ticks_min: s.ticks,
                    ticks_max: s.ticks,
                    self_chains,
                    clicks: matches!(s.aim, AimRule::Click(_)),
                    hits: 1,
                    ticks_served: u64::from(s.ticks),
                    tries: 0,
                    successes: 0,
                    ticks_spent: 0,
                });
                self.by_atomic.insert(key, id);
                id
            };
            seq.push(id);
        }

        // A crossing with kit clicks is one motif (an edit means something only with its
        // restore): it is kept whole, indexed alone at its first step's defect, and offered
        // only to a carried kit, so movement-only proposals stay as they were.
        if seq.iter().any(|w| self.words[w.0].clicks) {
            let cid = self.intern(&seq);
            self.rebuild_indexes(&[], &[cid], &[]);
            self.work.words_total = self.words.len() as u64;
            self.work.compounds_total = self.words.iter().filter(|w| matches!(w.body, WordBody::Compound(_))).count() as u64;
            self.dirty = true;
            return;
        }

        // Emerge compounds naturally when adjacent pairs recur (across or within routes).
        let mut created = Vec::new();
        while seq.len() >= 2 {
            let mut local_pairs: HashMap<(WordId, WordId), u32> = HashMap::new();
            for win in seq.windows(2) {
                let p = (win[0], win[1]);
                *local_pairs.entry(p).or_default() += 1;
                *self.pair_counts.entry(p).or_default() += 1;
            }
            let best = seq
                .windows(2)
                .map(|w| (w[0], w[1]))
                .max_by_key(|p| {
                    let g = *self.pair_counts.get(p).unwrap_or(&0);
                    let l = *local_pairs.get(p).unwrap_or(&0);
                    (g >= 2 || l >= 2, g + l)
                });
            let Some(pair) = best else { break };
            let g = *self.pair_counts.get(&pair).unwrap_or(&0);
            let l = *local_pairs.get(&pair).unwrap_or(&0);
            if g < 2 && l < 2 {
                break;
            }
            let cid = self.intern(&[pair.0, pair.1]);
            created.push(cid);
            let mut folded = Vec::with_capacity(seq.len());
            let mut i = 0;
            while i < seq.len() {
                if i + 1 < seq.len() && (seq[i], seq[i + 1]) == pair {
                    folded.push(cid);
                    i += 2;
                } else {
                    folded.push(seq[i]);
                    i += 1;
                }
            }
            seq = folded;
        }

        let mut fine_only = Vec::new();
        if (2..=6).contains(&seq.len()) {
            fine_only.push(self.intern(&seq));
        }
        seq.extend(created);
        self.rebuild_indexes(steps, &seq, &fine_only);
        self.work.words_total = self.words.len() as u64;
        self.work.compounds_total = self.words.iter().filter(|w| matches!(w.body, WordBody::Compound(_))).count() as u64;
        self.dirty = true;
    }

    fn flatten_atomic_ids(&self, id: WordId, out: &mut Vec<WordId>) {
        let mut stack = vec![id];
        while let Some(child) = stack.pop() {
            match &self.words[child.0].body {
                WordBody::Compound(parts) => stack.extend(parts.iter().rev().copied()),
                WordBody::Atomic { .. } => out.push(child),
            }
        }
    }

    /// Keep the child words. Intern by the atomic sequence so equivalent parenthesizations
    /// still share the same word and its observed entry and exit.
    fn intern(&mut self, parts: &[WordId]) -> WordId {
        let mut flat = Vec::new();
        for &id in parts {
            self.flatten_atomic_ids(id, &mut flat);
        }
        if let Some(&cid) = self.by_compound.get(&flat) {
            let w = &mut self.words[cid.0];
            w.hits += 1;
            w.ticks_served += u64::from(w.ticks_min.max(1));
            return cid;
        }
        let (first, last) = (self.words[parts[0].0].clone(), self.words[parts[parts.len() - 1].0].clone());
        let ps = || parts.iter().map(|p| &self.words[p.0]);
        let ticks_min = ps().fold(0u32, |a, w| a.saturating_add(w.ticks_min));
        let ticks_max = ps().fold(0u32, |a, w| a.saturating_add(w.ticks_max));
        let delta_along = ps().map(|w| w.delta_along).sum::<f32>();
        let delta_y = ps().fold(0i8, |a, w| a.saturating_add(w.delta_y));
        let clicks = ps().any(|w| w.clicks);
        let cid = WordId(self.words.len());
        self.words.push(Word {
            id: cid,
            entry: first.entry,
            exit: last.exit,
            defect_fine: first.defect_fine,
            defect_coarse: first.defect_coarse,
            body: WordBody::Compound(parts.to_vec()),
            delta_along,
            delta_y,
            ticks_min,
            ticks_max,
            self_chains: first.entry.compatible(last.exit) && (delta_along > 0.25 || delta_y != 0),
            clicks,
            hits: 2,
            ticks_served: u64::from(ticks_min.max(1)) * 2,
            tries: 0,
            successes: 0,
            ticks_spent: 0,
        });
        self.by_compound.insert(flat, cid);
        cid
    }

    fn prune_pareto_and_sort(words: &[Word], list: &mut Vec<WordId>, cap: usize, filter_minton: bool) -> usize {
        let before = list.len();
        let mut dominated = vec![false; list.len()];
        for (i, &wi) in list.iter().enumerate() {
            let a = &words[wi.0];
            if filter_minton && !a.minton_allowed_guess() {
                dominated[i] = true;
                continue;
            }
            for (j, &wj) in list.iter().enumerate() {
                if i == j { continue; }
                let b = &words[wj.0];
                if a.body == b.body { continue; }
                if b.clicks == a.clicks
                    && b.exit == a.exit
                    && b.delta_y == a.delta_y
                    && b.delta_along >= a.delta_along + 0.1
                    && b.ticks_max <= a.ticks_min
                {
                    dominated[i] = true;
                    break;
                }
            }
        }
        let mut idx = 0;
        list.retain(|_| { let keep = !dominated[idx]; idx += 1; keep });
        list.sort_by(|&a, &b| words[b.0].zipf_score().cmp(&words[a.0].zipf_score()));
        list.truncate(cap);
        before.saturating_sub(list.len())
    }

    fn rebuild_indexes(&mut self, steps: &[ObservedStep], extra: &[WordId], fine_only: &[WordId]) {
        let mut touched = Vec::with_capacity(steps.len() + extra.len());
        for s in steps {
            if let Some(&id) = self.by_atomic.get(&(s.entry, s.defect_coarse, s.program, s.aim)) {
                touched.push(id);
            }
        }
        touched.extend_from_slice(extra);
        let words = &self.words;
        for &id in fine_only {
            let w = &words[id.0];
            let list = self.fine_index.entry((w.defect_fine, w.entry)).or_default();
            if !list.contains(&id) { list.push(id); }
            Self::prune_pareto_and_sort(words, list, 12, false);
        }
        for id in touched {
            let w = &words[id.0];
            let fine = self.fine_index.entry((w.defect_fine, w.entry)).or_default();
            if !fine.contains(&id) { fine.push(id); }
            Self::prune_pareto_and_sort(words, fine, 12, false);

            let coarse = self.coarse_index.entry((w.defect_coarse, w.entry)).or_default();
            if !coarse.contains(&id) { coarse.push(id); }
            Self::prune_pareto_and_sort(words, coarse, 8, true);

            if !w.clicks {
                let eff_key = EffectKey::of(w.entry, i32::from(w.delta_y), f64::from(w.delta_along.max(0.0)));
                let eff = self.effect_index.entry(eff_key).or_default();
                if !eff.contains(&id) { eff.push(id); }
                Self::prune_pareto_and_sort(words, eff, 8, true);
            }

            let head = self.zipf_head.entry(w.entry).or_default();
            if !head.contains(&id) { head.push(id); }
            Self::prune_pareto_and_sort(words, head, 6, true);
        }
    }

    /// Background Pareto + Minton consolidation across all guess and fine indices.
    pub fn consolidate(&mut self) -> usize {
        let words = &self.words;
        let mut pruned = 0usize;
        for list in self.fine_index.values_mut() {
            pruned += Self::prune_pareto_and_sort(words, list, 12, false);
        }
        self.fine_index.retain(|_, v| !v.is_empty());
        for list in self.coarse_index.values_mut() {
            pruned += Self::prune_pareto_and_sort(words, list, 8, true);
        }
        self.coarse_index.retain(|_, v| !v.is_empty());
        for list in self.effect_index.values_mut() {
            pruned += Self::prune_pareto_and_sort(words, list, 8, true);
        }
        self.effect_index.retain(|_, v| !v.is_empty());
        for list in self.zipf_head.values_mut() {
            pruned += Self::prune_pareto_and_sort(words, list, 6, true);
        }
        self.zipf_head.retain(|_, v| !v.is_empty());
        if self.pair_counts.len() > 4096 {
            let before = self.pair_counts.len();
            self.pair_counts.retain(|_, c| *c >= 2);
            pruned += before.saturating_sub(self.pair_counts.len());
        }
        pruned
    }

    pub fn flatten_atomic<'a>(&'a self, id: WordId, out: &mut Vec<(u16, AimRule, u16)>) {
        match &self.words[id.0].body {
            WordBody::Atomic { program, aim, max_ticks } => out.push((*program, *aim, *max_ticks)),
            WordBody::Compound(parts) => {
                for &p in parts {
                    self.flatten_atomic(p, out);
                }
            }
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn word_count(&self) -> usize {
        self.words.len()
    }

    pub fn clear_routes(&mut self) -> usize {
        self.environment_event()
    }

    pub fn save_to_disk(&mut self, path: &std::path::Path) -> Result<(), String> {
        const MAGIC: &[u8; 8] = b"PTVS0001";
        let mut buf = Vec::with_capacity(self.words.len() * 96 + 64);
        buf.extend_from_slice(MAGIC);
        buf.extend_from_slice(&law::LAW_HASH);
        buf.extend_from_slice(&(self.words.len() as u32).to_le_bytes());
        for w in &self.words {
            buf.push(u8::from(w.entry.on_ground));
            buf.push(w.entry.pose);
            buf.push(w.entry.speed_band);
            buf.push(w.entry.vy_sign as u8);
            buf.push(u8::from(w.entry.sprint_ok));
            buf.push(u8::from(w.entry.on_climbable));
            buf.push(u8::from(w.entry.in_fluid));
            buf.push(u8::from(w.exit.on_ground));
            buf.push(w.exit.pose);
            buf.push(w.exit.speed_band);
            buf.push(w.exit.vy_sign as u8);
            buf.push(u8::from(w.exit.sprint_ok));
            buf.push(u8::from(w.exit.on_climbable));
            buf.push(u8::from(w.exit.in_fluid));
            buf.extend_from_slice(&w.defect_fine.to_le_bytes());
            buf.extend_from_slice(&w.defect_coarse.to_le_bytes());
            buf.extend_from_slice(&w.delta_along.to_le_bytes());
            buf.push(w.delta_y as u8);
            buf.extend_from_slice(&w.ticks_min.to_le_bytes());
            buf.extend_from_slice(&w.ticks_max.to_le_bytes());
            buf.push(u8::from(w.self_chains));
            buf.push(u8::from(w.clicks));
            buf.extend_from_slice(&w.hits.to_le_bytes());
            buf.extend_from_slice(&w.ticks_served.to_le_bytes());
            buf.extend_from_slice(&w.tries.to_le_bytes());
            buf.extend_from_slice(&w.successes.to_le_bytes());
            buf.extend_from_slice(&w.ticks_spent.to_le_bytes());
            match &w.body {
                WordBody::Atomic { program, aim, max_ticks } => {
                    buf.push(0);
                    buf.extend_from_slice(&program.to_le_bytes());
                    buf.extend_from_slice(&max_ticks.to_le_bytes());
                    match aim {
                        AimRule::GoalOffset(d) => {
                            buf.push(0);
                            buf.extend_from_slice(&d.to_le_bytes());
                        }
                        AimRule::RelativeCardinal(k) => {
                            buf.push(1);
                            buf.push(*k);
                        }
                        AimRule::Click(kt) => {
                            buf.push(2);
                            let v = match kt.verb {
                                KitVerb::Interact => 0,
                                KitVerb::Break => 1,
                                KitVerb::Place => 2,
                                KitVerb::BucketWater => 3,
                                KitVerb::BucketPowderSnow => 4,
                                KitVerb::BucketPickup => 5,
                            };
                            buf.push(v);
                            buf.push(kt.fwd as u8);
                            buf.push(kt.up as u8);
                            buf.push(kt.right as u8);
                            buf.push(u8::from(kt.restore));
                            buf.extend_from_slice(&kt.yaw.to_le_bytes());
                        }
                    }
                }
                WordBody::Compound(parts) => {
                    buf.push(1);
                    buf.extend_from_slice(&(parts.len() as u32).to_le_bytes());
                    for p in parts {
                        buf.extend_from_slice(&(p.0 as u32).to_le_bytes());
                    }
                }
            }
        }
        buf.extend_from_slice(&(self.pair_counts.len() as u32).to_le_bytes());
        for (&(a, b), &cnt) in &self.pair_counts {
            buf.extend_from_slice(&(a.0 as u32).to_le_bytes());
            buf.extend_from_slice(&(b.0 as u32).to_le_bytes());
            buf.extend_from_slice(&cnt.to_le_bytes());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("vocab dir: {e}"))?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, &buf).map_err(|e| format!("vocab write: {e}"))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("vocab rename: {e}"))?;
        self.dirty = false;
        Ok(())
    }

    pub fn load_from_disk(path: &std::path::Path) -> Result<Self, String> {
        const MAGIC: &[u8; 8] = b"PTVS0001";
        let bytes = std::fs::read(path).map_err(|e| format!("vocab read: {e}"))?;
        if bytes.len() < 44 {
            return Err("vocab truncated".into());
        }
        if &bytes[..8] != MAGIC {
            return Err("vocab magic mismatch".into());
        }
        if &bytes[8..40] != &law::LAW_HASH {
            return Err("vocab law_hash mismatch".into());
        }
        let mut at = 40usize;
        let read_u8 = |b: &[u8], at: &mut usize| -> Result<u8, String> {
            let v = *b.get(*at).ok_or("eof")?;
            *at += 1;
            Ok(v)
        };
        let read_u16 = |b: &[u8], at: &mut usize| -> Result<u16, String> {
            if *at + 2 > b.len() { return Err("eof".into()); }
            let v = u16::from_le_bytes([b[*at], b[*at + 1]]);
            *at += 2;
            Ok(v)
        };
        let read_u32 = |b: &[u8], at: &mut usize| -> Result<u32, String> {
            if *at + 4 > b.len() { return Err("eof".into()); }
            let v = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap());
            *at += 4;
            Ok(v)
        };
        let read_u64 = |b: &[u8], at: &mut usize| -> Result<u64, String> {
            if *at + 8 > b.len() { return Err("eof".into()); }
            let v = u64::from_le_bytes(b[*at..*at + 8].try_into().unwrap());
            *at += 8;
            Ok(v)
        };
        let count = read_u32(&bytes, &mut at)? as usize;
        let mut ws = Self::default();
        ws.words.reserve(count);
        for idx in 0..count {
            let read_entry = |b: &[u8], at: &mut usize| -> Result<EntryClass, String> {
                Ok(EntryClass {
                    on_ground: read_u8(b, at)? != 0,
                    pose: read_u8(b, at)?,
                    speed_band: read_u8(b, at)?,
                    vy_sign: read_u8(b, at)? as i8,
                    sprint_ok: read_u8(b, at)? != 0,
                    on_climbable: read_u8(b, at)? != 0,
                    in_fluid: read_u8(b, at)? != 0,
                })
            };
            let entry = read_entry(&bytes, &mut at)?;
            let exit = read_entry(&bytes, &mut at)?;
            let defect_fine = read_u64(&bytes, &mut at)?;
            let defect_coarse = read_u64(&bytes, &mut at)?;
            let delta_along = f32::from_bits(read_u32(&bytes, &mut at)?);
            let delta_y = read_u8(&bytes, &mut at)? as i8;
            let ticks_min = read_u32(&bytes, &mut at)?;
            let ticks_max = read_u32(&bytes, &mut at)?;
            let self_chains = read_u8(&bytes, &mut at)? != 0;
            let clicks = read_u8(&bytes, &mut at)? != 0;
            let hits = read_u64(&bytes, &mut at)?;
            let ticks_served = read_u64(&bytes, &mut at)?;
            let tries = read_u64(&bytes, &mut at)?;
            let successes = read_u64(&bytes, &mut at)?;
            let ticks_spent = read_u64(&bytes, &mut at)?;
            let kind = read_u8(&bytes, &mut at)?;
            let body = if kind == 0 {
                let program = read_u16(&bytes, &mut at)?;
                let max_ticks = read_u16(&bytes, &mut at)?;
                let ak = read_u8(&bytes, &mut at)?;
                let aim = match ak {
                    0 => AimRule::GoalOffset(read_u16(&bytes, &mut at)? as i16),
                    1 => AimRule::RelativeCardinal(read_u8(&bytes, &mut at)?),
                    2 => {
                        let v = match read_u8(&bytes, &mut at)? {
                            0 => KitVerb::Interact,
                            1 => KitVerb::Break,
                            2 => KitVerb::Place,
                            3 => KitVerb::BucketWater,
                            4 => KitVerb::BucketPowderSnow,
                            5 => KitVerb::BucketPickup,
                            _ => return Err("bad kit verb".into()),
                        };
                        let fwd = read_u8(&bytes, &mut at)? as i8;
                        let up = read_u8(&bytes, &mut at)? as i8;
                        let right = read_u8(&bytes, &mut at)? as i8;
                        let restore = read_u8(&bytes, &mut at)? != 0;
                        let yaw = read_u16(&bytes, &mut at)? as i16;
                        AimRule::Click(KitTemplate { verb: v, fwd, up, right, restore, yaw })
                    }
                    _ => return Err("bad aim kind".into()),
                };
                WordBody::Atomic { program, aim, max_ticks }
            } else if kind == 1 {
                let plen = read_u32(&bytes, &mut at)? as usize;
                let mut parts = Vec::with_capacity(plen);
                for _ in 0..plen {
                    let pid = read_u32(&bytes, &mut at)? as usize;
                    if pid >= idx {
                        return Err("forward compound ref".into());
                    }
                    parts.push(WordId(pid));
                }
                WordBody::Compound(parts)
            } else {
                return Err("bad word kind".into());
            };
            ws.words.push(Word {
                id: WordId(idx),
                entry,
                exit,
                defect_fine,
                defect_coarse,
                body,
                delta_along,
                delta_y,
                ticks_min,
                ticks_max,
                self_chains,
                clicks,
                hits,
                ticks_served,
                tries,
                successes,
                ticks_spent,
            });
        }
        let pc_len = read_u32(&bytes, &mut at)? as usize;
        for _ in 0..pc_len {
            let a = read_u32(&bytes, &mut at)? as usize;
            let b = read_u32(&bytes, &mut at)? as usize;
            let c = read_u32(&bytes, &mut at)?;
            if a < count && b < count {
                ws.pair_counts.insert((WordId(a), WordId(b)), c);
            }
        }
        // Reconstruct lookup indices cleanly from loaded words.
        let mut all_ids = Vec::with_capacity(count);
        for i in 0..count {
            let w = &ws.words[i];
            let wid = WordId(i);
            all_ids.push(wid);
            match &w.body {
                WordBody::Atomic { program, aim, .. } => {
                    ws.by_atomic.insert((w.entry, w.defect_coarse, *program, *aim), wid);
                }
                WordBody::Compound(_) => {
                    let mut flat = Vec::new();
                    ws.flatten_atomic_ids(wid, &mut flat);
                    ws.by_compound.insert(flat, wid);
                }
            }
        }
        ws.rebuild_indexes(&[], &all_ids, &[]);
        ws.work.words_total = ws.words.len() as u64;
        ws.work.compounds_total = ws.words.iter().filter(|w| matches!(w.body, WordBody::Compound(_))).count() as u64;
        ws.dirty = false;
        Ok(ws)
    }
}

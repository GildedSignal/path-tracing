//! Mojang 26.2 entity pushing (`Entity.push`, `LivingEntity.pushEntities`,
//! `EntitySelector.pushableBy`, `AbstractBoat.push`, `Shulker`, `HappyGhast`),
//! entity cramming, solid entity colliders, and an O(N) bit-exact `SpatialCrowdIndex`
//! matching `EntitySectionStorage.forEachAccessibleNonEmptySection` traversal order.
//!
//! It also holds the contact **surface** the level adds to a cell: the snow a cell takes from the
//! cell above it, farmland's tick and its landing, the sponge's search and the wet sponge's dry,
//! and the environment attributes a dimension carries for the bed, the anchor and the sponge
//! (`DimensionSurface`). The cell's own body answers stay one row elsewhere: `climb::Surface`
//! (`models.tsv`), `core::fall_on`, and `world::ContactDamage`.
//!
//! Ported from:
//! - `lab/results/local-20261118-1812-1-0-port-entity-push-and-crowd-loop/dossier.md`
//! - `lab/results/local-20261115-1337-1-0-port-ordered-push-query/dossier.md`
//! - `lab/results/local-20261115-1340-1-0-port-push-order-noncommuting/dossier.md`
//! - `lab/results/local-20261115-1302-1-0-port-push-threshold/dossier.md`
//! - the blocks dossier's §3.4 (snow, farmland, sponge), §3.5 (bed, respawn anchor) and §3.13
//!   (the entity-interaction surfaces), read again from `server-26.2.jar` for every offset here

use crate::basis::cell::{BlockId, StateId, WorldMut};
use crate::cell_state::CellState;
use crate::fluid::FlowKind;
use crate::neighbor::{update_flags, Direction};
use crate::world_hooks::CellEvent;
use crate::{math, Aabb, BlockPos, Vec3};

pub(crate) fn clearance(
    world: &(impl crate::World + ?Sized),
    bounds: Aabb,
    context: crate::CollisionContext,
    mut bodies: impl Iterator<Item = Aabb>,
) -> bool {
    world.no_collision(bounds, context) && !bodies.any(|body| body.intersects(bounds))
}

/// `GameRules.MAX_ENTITY_CRAMMING` default (`GameRules.<clinit> @376-388`).
pub const CRAMMING_DEFAULT_MAX: i32 = 24;

/// `LivingEntity.pushEntities @141-156`: `damageSources().cramming()` amount.
pub const CRAMMING_DAMAGE: f32 = 6.0;

/// Virtual override dispatch class for `push`, `isPushable`, and `canBeCollidedWith`.
/// Complete jar declaration lists (`ScanOverriders`, `server-26.2.jar`):
/// - `canBeCollidedWith(Entity)`: `Entity` (false), `HappyGhast`, `Shulker`, `AbstractBoat`.
/// - `canCollideWith(Entity)`: `Entity`, `AbstractWindCharge`, `AbstractBoat`, `AbstractMinecart`.
/// - `push(Entity)`: `Entity`, `LivingEntity`, `Shulker`, `AbstractCubeMob`, `AbstractBoat`, `AbstractMinecart`.
/// - `isPushable()`: `Entity` (false), `LivingEntity`, `Bat`, `AbstractHorse`, `Parrot`,
///   `ArmorStand`, `Creaking`, `Warden`, `AbstractBoat`, `AbstractMinecart`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContactKind {
    /// `LivingEntity`: `isPushable` = `alive && !spectator && !on_climbable`; `push` checks `!sleeping`.
    #[default]
    Living,
    /// `AbstractBoat`: `isPushable = true`, `canBeCollidedWith = true`, Y-gated `push`.
    Boat,
    /// `Shulker`: `canBeCollidedWith = alive`, `push @0` is a bare return (immovable).
    Shulker,
    /// `HappyGhast`: `canBeCollidedWith = alive && !baby`.
    HappyGhast { baby: bool },
    /// `AbstractMinecart`: `isPushable = true`, NOT a solid collider.
    Minecart,
    /// Other non-living entities (`Entity` defaults: `canBeCollidedWith = false`).
    Other,
}

/// `Team.CollisionRule` used by `EntitySelector.pushableBy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TeamCollisionRule {
    #[default]
    Always,
    Never,
    PushOwnTeam,
    PushOtherTeams,
}

/// `Entity.canBeCollidedWith`: what the kind answers when asked whether it stops a body.
/// Only a boat is unconditionally solid; a shulker and a grown happy ghast are solid while alive.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SolidRule { Never, WhileAlive, WhileGrown, Always }

/// `push(Entity)`'s gate, before the pair law runs: a shulker never moves, a boat is Y-gated,
/// a living body absorbs nothing while sleeping, everything else pushes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PushRule { Always, BoatYGate, UnlessSleeping, Never }

/// One row per distinct behaviour — the facts the override classes decided, as data: `live` (the
/// only kinds whose `isPushable` reads the life flags), `crowd` (the only kinds that run
/// `pushEntities` as a mover), `solid`, and `push`.
///
/// The class tree is this table. The `match`es it replaced were the same six-way partition written
/// three more times, and each one had to be kept in step with the others.
///
/// `live` and `crowd` coincide on every row this law has, and they are still two columns: one is
/// `isPushable`'s gate (a property of the body), the other is `pushEntities` running (a property
/// of `aiStep`). The jar splits them across two declarations, so a kind can join one without the
/// other; a reader answering a new class fills both, and today's answers are the same boolean.
#[derive(Clone, Copy)]
struct ContactRow { live: bool, crowd: bool, solid: SolidRule, push: PushRule }

impl ContactKind {
    const fn index(self) -> usize {
        match self {
            Self::Living => 0, Self::Boat => 1, Self::Shulker => 2,
            Self::HappyGhast { .. } => 3,
            // `AbstractMinecart` and `Entity` are one row: see `CONTACT_ROWS`.
            Self::Minecart | Self::Other => 4,
        }
    }
    const fn row(self) -> ContactRow { CONTACT_ROWS[self.index()] }
    /// `HappyGhast`: a baby is not a solid collider. The one datum a kind carries.
    const fn is_baby(self) -> bool { matches!(self, Self::HappyGhast { baby: true }) }
}

/// Five rows for six kinds. The jar declares `AbstractMinecart` as overriding `push` and
/// `isPushable` and `canCollideWith` relative to `Entity`; on the three columns this table carries
/// the two land on the same value, so they are *one row*, not two rows that happen to match.
/// The one fact that does separate them, `canCollideWith`, is not implemented anywhere in this
/// law — there is no function, no column and no witness for it, so it cannot be the reason to
/// keep a second row. Adding it later is one column here and one row split.
const CONTACT_ROWS: [ContactRow; 5] = [
    ContactRow { live: true,  crowd: true,  solid: SolidRule::Never,      push: PushRule::UnlessSleeping },
    ContactRow { live: false, crowd: false, solid: SolidRule::Always,     push: PushRule::BoatYGate },
    ContactRow { live: true,  crowd: true,  solid: SolidRule::WhileAlive, push: PushRule::Never },
    ContactRow { live: true,  crowd: true,  solid: SolidRule::WhileGrown, push: PushRule::UnlessSleeping },
    ContactRow { live: false, crowd: false, solid: SolidRule::Never,      push: PushRule::Always },
];

/// Inputs for entity pushing, solid collision selection, and `LivingEntity.pushEntities`.
#[derive(Clone, Copy, Debug)]
pub struct ContactEntity {
    pub position: Vec3,
    pub velocity: Vec3,
    pub aabb: Aabb,
    pub no_physics: bool,
    pub vehicle: bool,
    pub pushable: bool,
    pub kind: ContactKind,
    pub is_passenger: bool,
    pub alive: bool,
    pub spectator: bool,
    pub on_climbable: bool,
    pub sleeping: bool,
    pub team_id: Option<u32>,
    pub team_rule: TeamCollisionRule,
}

impl Default for ContactEntity {
    fn default() -> Self {
        Self {
            position: Vec3::default(),
            velocity: Vec3::default(),
            aabb: Aabb::player(Vec3::default(), 1.8),
            no_physics: false,
            vehicle: false,
            pushable: true,
            kind: ContactKind::Living,
            is_passenger: false,
            alive: true,
            spectator: false,
            on_climbable: false,
            sleeping: false,
            team_id: None,
            team_rule: TeamCollisionRule::Always,
        }
    }
}

impl ContactEntity {
    /// Constructs a standing living player entity (`0.6 x 1.8 x 0.6` AABB).
    pub fn player(position: Vec3, velocity: Vec3) -> Self {
        Self {
            position,
            velocity,
            aabb: Aabb::player(position, 1.8),
            ..Self::default()
        }
    }

    /// Constructs a standard `AbstractBoat` (`1.375 x 0.5625 x 1.375` AABB).
    pub fn boat(position: Vec3, velocity: Vec3) -> Self {
        Self {
            position,
            velocity,
            aabb: crate::boat::boat_aabb(position),
            kind: ContactKind::Boat,
            ..Self::default()
        }
    }

    /// Constructs an alive `Shulker` (`1.0 x 1.0 x 1.0` AABB).
    pub fn shulker(position: Vec3) -> Self {
        Self {
            position,
            aabb: Aabb::from_bottom(position, 1.0, 1.0),
            kind: ContactKind::Shulker,
            ..Self::default()
        }
    }
}

/// Applies the base `Entity.push(Entity)` pair law (`0..169`) in `this`/`other` order.
/// Immediately mutates `velocity` per pair (vanilla is non-commutative when `v0 != 0`).
pub fn push_pair(this: &mut ContactEntity, other: &mut ContactEntity, same_vehicle: bool) {
    if same_vehicle || other.no_physics || this.no_physics {
        return;
    }
    let mut x = other.position.x - this.position.x;
    let mut z = other.position.z - this.position.z;
    // Mth.absMax uses Math.max(Math.abs(x), Math.abs(z)).
    let ax = x.abs();
    let az = z.abs();
    let mut distance = if ax.is_nan() || az.is_nan() {
        f64::NAN
    } else {
        ax.max(az)
    };
    // Non-strict threshold: fires when absMax >= (double) 0.01f.
    if distance < 0.01_f32 as f64 {
        return;
    }
    distance = distance.sqrt();
    x /= distance;
    z /= distance;
    let mut scale = 1.0 / distance;
    if scale > 1.0 {
        scale = 1.0;
    }
    x *= scale;
    z *= scale;
    x *= 0.05_f32 as f64;
    z *= 0.05_f32 as f64;
    if x.is_finite() && z.is_finite() {
        if !this.vehicle && this.pushable {
            this.velocity = this.velocity.plus(Vec3::new(-x, 0.0, -z));
        }
        if !other.vehicle && other.pushable {
            other.velocity = other.velocity.plus(Vec3::new(x, 0.0, z));
        }
    }
}

/// `LivingEntity.isPushable @0-26`, `AbstractBoat.isPushable`, `Entity.isPushable`.
#[inline]
pub fn is_pushable(entity: &ContactEntity) -> bool {
    entity.pushable
        && (!entity.kind.row().live
            || (entity.alive && !entity.spectator && !entity.on_climbable))
}

/// `EntitySelector.pushableBy(source)` (@0-47) + `lambda$pushableBy$0` (@0-141).
#[inline]
pub fn pushable_by(source: &ContactEntity, candidate: &ContactEntity) -> bool {
    if source.team_rule == TeamCollisionRule::Never {
        return false;
    }
    if candidate.spectator || !is_pushable(candidate) {
        return false;
    }
    if candidate.team_rule == TeamCollisionRule::Never {
        return false;
    }
    let allied = source.team_id.is_some() && source.team_id == candidate.team_id;
    if (source.team_rule == TeamCollisionRule::PushOwnTeam
        || candidate.team_rule == TeamCollisionRule::PushOwnTeam)
        && !allied
    {
        return false;
    }
    if (source.team_rule == TeamCollisionRule::PushOtherTeams
        || candidate.team_rule == TeamCollisionRule::PushOtherTeams)
        && allied
    {
        return false;
    }
    true
}

/// `AbstractBoat.push(Entity) @0-56`: receiver is `boat`, pusher is `other`.
/// - boat vs boat: `other.minY < boat.maxY` (strict; stacked boats touching at `maxY` do not push)
/// - non-boat vs boat: `other.minY <= boat.minY` (standing on top does not push; NaN -> false)
#[inline]
pub fn boat_push_gate(boat: &ContactEntity, other: &ContactEntity) -> bool {
    // The pusher counts as a boat exactly when its row pushes with the boat gate.
    if other.kind.row().push == PushRule::BoatYGate {
        other.aabb.min.y < boat.aabb.max.y
    } else {
        other.aabb.min.y <= boat.aabb.min.y
    }
}

/// `LivingEntity.doPush(Entity) @0-5`: invokes `receiver.push(pusher)` where `receiver`
/// is the neighbor and `pusher` (`this`) is the entity running `pushEntities`.
#[inline]
pub fn do_push(receiver: &mut ContactEntity, pusher: &mut ContactEntity, same_vehicle: bool) {
    match receiver.kind.row().push {
        // Shulker.push @0: bare return.
        PushRule::Never => {}
        PushRule::BoatYGate => {
            if boat_push_gate(receiver, pusher) {
                push_pair(receiver, pusher, same_vehicle);
            }
        }
        // LivingEntity.push @0-12: sleeping bodies absorb no push.
        PushRule::UnlessSleeping => {
            if !receiver.sleeping {
                push_pair(receiver, pusher, same_vehicle);
            }
        }
        PushRule::Always => push_pair(receiver, pusher, same_vehicle),
    }
}

/// `Entity.canBeCollidedWith(Entity)`: solid entity colliders in 26.2 are strictly
/// `AbstractBoat` (true), `Shulker` (`isAlive`), and `HappyGhast` (grown and alive).
/// Minecarts are NOT solid.
#[inline]
pub const fn can_be_collided_with(entity: &ContactEntity) -> bool {
    match entity.kind.row().solid {
        SolidRule::Never => false,
        SolidRule::Always => true,
        SolidRule::WhileAlive => entity.alive,
        SolidRule::WhileGrown => entity.alive && !entity.kind.is_baby(),
    }
}

/// `LivingEntity.pushEntities @141-156`, the one cramming gate: fires only when the rule is on,
/// the neighbour list reaches the cap, the 1-in-4 roll comes up zero, and enough neighbours are
/// standing. The roll and the count are read only once the earlier gates pass, so both arrive as
/// thunks — a roll drawn early moves every later draw.
#[inline]
fn crammed(
    max: i32,
    len: usize,
    roll: impl FnOnce() -> i32,
    standing: impl FnOnce() -> usize,
) -> Option<f32> {
    (max > 0 && len as i32 >= max && roll() == 0 && standing() as i32 >= max)
        .then_some(CRAMMING_DAMAGE)
}

/// `LivingEntity.pushEntities @0-191` (`aiStep @817`, after `travel @617`).
///
/// `neighbors` must be collected using the mover's **plain** bounding box (no inflate)
/// via `pushable_by` in vanilla section order, committing each pair in order.
/// Returns `Some(6.0f32)` (cramming damage) BEFORE the push loop when
/// `max_entity_cramming > 0 && neighbors.len() >= max && random_next_int_4 == 0 && non_passengers >= max`. The roll is
/// drawn only when the box is at the cap, as the jar's `&&` draws it.
pub fn push_entities(
    this: &mut ContactEntity,
    neighbors: &mut [(ContactEntity, bool)],
    max_entity_cramming: i32,
    random_next_int_4: impl FnOnce() -> i32,
) -> Option<f32> {
    let cramming = crammed(max_entity_cramming, neighbors.len(), random_next_int_4, || {
        neighbors.iter().filter(|(e, _)| !e.is_passenger).count()
    });
    for (other, same_vehicle) in neighbors.iter_mut() {
        do_push(other, this, *same_vehicle);
    }
    cramming
}

/// `SectionPos.posToSectionCoord(double)` = `Mth.floor(v) >> 4`.
#[inline]
pub fn section_coord(coord: f64) -> i32 {
    math::floor(coord) >> 4
}

/// Masked `(z, y)` sort key matching FastUtil `LongSortedSet.subSet(asLong(sx,0,0), asLong(sx,-1,-1)+1)`
/// inside `EntitySectionStorage.forEachAccessibleNonEmptySection` (`SectionPos.asLong @0-38`).
#[inline]
pub const fn mojang_section_zy_key(sy: i32, sz: i32) -> u64 {
    (((sz as i64 & 0x3F_FFFF) as u64) << 20) | ((sy as i64 & 0xF_FFFF) as u64)
}

#[inline]
fn hash_key(key: u64) -> usize {
    let h = key.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (h ^ (h >> 32)) as usize
}

/// Slots reserved per body: a box spans at most `2 x 2` of the 2x2-block XZ cells.
const SLOTS: usize = 4;
/// `NO_SLOT`: an empty bucket head, or a slot that is in no bucket.
const NO_SLOT: u32 = u32::MAX;
/// `spans[i]` sentinel: the body is on the oversized list and holds no bucket slot at all.
const OVERSIZED: u8 = u8::MAX;

/// The widened section box a candidate must sit in, computed once per query.
struct Frame {
    min_sx: i32,
    min_sy: i32,
    min_sz: i32,
    max_sx: i32,
    max_sy: i32,
    max_sz: i32,
}

impl Frame {
    /// Exact `EntitySectionStorage.forEachAccessibleNonEmptySection` asymmetric widening:
    /// `(-2.0, -4.0, -2.0, +2.0, +0.0, +2.0)` on the section lookup, while intersecting the
    /// *plain* box.
    fn widen(q: Aabb) -> Self {
        Self {
            min_sx: section_coord(q.min.x - 2.0),
            min_sy: section_coord(q.min.y - 4.0),
            min_sz: section_coord(q.min.z - 2.0),
            max_sx: section_coord(q.max.x + 2.0),
            max_sy: section_coord(q.max.y),
            max_sz: section_coord(q.max.z + 2.0),
        }
    }
}

/// `SectionPos.posToSectionCoord` on a position.
#[inline]
fn section_of(p: Vec3) -> (i32, i32, i32) {
    (section_coord(p.x), section_coord(p.y), section_coord(p.z))
}

/// The 2x2-block XZ cells a box overlaps, as inclusive ranges on each axis.
#[inline]
fn cell_span(b: Aabb) -> ((i32, i32), (i32, i32)) {
    (
        (math::floor(b.min.x) >> 1, math::floor(b.max.x) >> 1),
        (math::floor(b.min.z) >> 1, math::floor(b.max.z) >> 1),
    )
}

/// O(N) spatial index for crowd pushes, **relocatable one body at a time**.
///
/// A body is binned in the 2x2-block XZ cells its box overlaps, up to `SLOTS` of them; a box wider
/// than that is held on one `large_entities` list instead, and a box a broad phase cannot bin at
/// all is held nowhere. Every bucket is an intrusive doubly-linked list of slots, `slot = body *
/// SLOTS + k`, so one body's cells come out and go back in O(1).
///
/// `relocate` is `unlink` + `bin`, and `bin` is the same function `rebuild` calls: a relocated
/// index and a rebuilt one are *the same code*, not two implementations that have to agree. That
/// is the property to keep if this type is edited again.
///
/// This is what makes a tick O(N). Vanilla interleaves `travel` and `pushEntities` per body, so
/// body `i`'s position changes *between* mover `i-1`'s query and mover `i`'s — a tick that
/// rebuilds the index per mover does O(N) work N times, O(N^2), and at 10^9 bodies that is the
/// whole budget. Relocating the one body that moved keeps the index exact for the same O(1).
///
/// Neighbours come out of `query_pushable` in exact Mojang `EntitySectionStorage` order (`sx`
/// ascending signed, then the masked `(sz, sy)` key, then the body's index). The order is applied
/// by the sort at the end of the query, so a bucket's internal order never matters — which is why
/// re-binning may append anywhere in a list.
pub struct SpatialCrowdIndex {
    // Open-addressed hash table from packed `(cx, cz)` cell to bucket id; generation-stamped, one
    // generation per `rebuild`, so a rebuild never has to clear it.
    table_keys: Vec<u64>,
    table_vals: Vec<u32>,
    table_gen: Vec<u32>,
    generation: u32,
    // Bucket -> first slot of its list.
    heads: Vec<u32>,
    // One `SLOTS`-slot record per body.
    next: Vec<u32>,
    prev: Vec<u32>,
    slot_bucket: Vec<u32>,
    // Body -> its section, packed. `mojang_section_zy_key` is a function of `(sy, sz)`, so it is
    // derived where the order is decided rather than stored per body.
    sections: Vec<[i32; 3]>,
    // Body -> how many of its slots are linked, or `OVERSIZED`.
    spans: Vec<u8>,
    large_entities: Vec<usize>,
    neighbor_scratch: Vec<usize>,
}

impl Default for SpatialCrowdIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl SpatialCrowdIndex {
    pub fn new() -> Self {
        let cap = 2048usize;
        Self {
            table_keys: vec![0; cap],
            table_vals: vec![NO_SLOT; cap],
            table_gen: vec![0; cap],
            generation: 1,
            heads: Vec::new(),
            next: Vec::new(),
            prev: Vec::new(),
            slot_bucket: Vec::new(),
            sections: Vec::new(),
            spans: Vec::new(),
            large_entities: Vec::new(),
            neighbor_scratch: Vec::with_capacity(64),
        }
    }

    #[inline]
    fn pack_cell(cx: i32, cz: i32) -> u64 {
        ((cx as u32 as u64) << 32) | (cz as u32 as u64)
    }

    fn ensure_table_capacity(&mut self, needed_buckets: usize) {
        if needed_buckets * 2 <= self.table_keys.len() {
            return;
        }
        let new_cap = (self.table_keys.len() * 2).max(needed_buckets * 4).next_power_of_two();
        self.table_keys.resize(new_cap, 0);
        self.table_vals.resize(new_cap, NO_SLOT);
        self.table_gen.resize(new_cap, 0);
    }

    /// Re-probes every live bucket into a table twice as large. The live set is this generation's,
    /// so it must be copied — unlike `ensure_table_capacity`, which may drop the old table only
    /// because `rebuild` bumps the generation first and every old slot is already dead.
    fn grow_table(&mut self) {
        let new_cap = (self.table_keys.len() * 2).next_power_of_two();
        let mut new_keys = vec![0u64; new_cap];
        let mut new_vals = vec![NO_SLOT; new_cap];
        let mut new_gen = vec![0u32; new_cap];
        let mask = new_cap - 1;
        let epoch = self.generation;
        for idx in 0..self.table_keys.len() {
            if self.table_gen[idx] == epoch {
                let k = self.table_keys[idx];
                let v = self.table_vals[idx];
                let mut at = hash_key(k) & mask;
                while new_gen[at] == epoch {
                    at = (at + 1) & mask;
                }
                new_keys[at] = k;
                new_vals[at] = v;
                new_gen[at] = epoch;
            }
        }
        self.table_keys = new_keys;
        self.table_vals = new_vals;
        self.table_gen = new_gen;
    }

    /// The bucket for a cell, created with an empty list when the cell is new.
    #[inline]
    fn bucket(&mut self, cx: i32, cz: i32) -> u32 {
        if self.heads.len() * 2 >= self.table_keys.len() {
            self.grow_table();
        }
        let key = Self::pack_cell(cx, cz);
        let mask = self.table_keys.len() - 1;
        let mut at = hash_key(key) & mask;
        let epoch = self.generation;
        loop {
            if self.table_gen[at] != epoch {
                let id = self.heads.len() as u32;
                self.table_gen[at] = epoch;
                self.table_keys[at] = key;
                self.table_vals[at] = id;
                self.heads.push(NO_SLOT);
                return id;
            }
            if self.table_keys[at] == key {
                return self.table_vals[at];
            }
            at = (at + 1) & mask;
        }
    }

    #[inline]
    fn lookup_bucket(&self, cx: i32, cz: i32) -> Option<u32> {
        let key = Self::pack_cell(cx, cz);
        let mask = self.table_keys.len() - 1;
        let mut at = hash_key(key) & mask;
        let epoch = self.generation;
        loop {
            if self.table_gen[at] != epoch {
                return None;
            }
            if self.table_keys[at] == key {
                return Some(self.table_vals[at]);
            }
            at = (at + 1) & mask;
        }
    }

    /// Bins every body. One `O(N)` pass.
    pub fn rebuild(&mut self, entities: &[ContactEntity]) {
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.table_gen.fill(0);
            self.generation = 1;
        }
        self.heads.clear();
        self.large_entities.clear();

        let n = entities.len();
        self.ensure_table_capacity(n * 2);
        self.sections.clear();
        self.sections.resize(n, [0; 3]);
        self.spans.clear();
        self.spans.resize(n, 0);
        self.next.clear();
        self.next.resize(n * SLOTS, NO_SLOT);
        self.prev.clear();
        self.prev.resize(n * SLOTS, NO_SLOT);
        self.slot_bucket.clear();
        self.slot_bucket.resize(n * SLOTS, NO_SLOT);

        for i in 0..n {
            self.bin(entities, i);
        }
    }

    /// Moves body `i` to where its box and position now put it, in O(1).
    ///
    /// Edits the index to match body `i`'s current section, box and existence, in O(1).
    ///
    /// One function for a move and for a spawn, because they are one edit: the index does not know
    /// *why* a body changed, only that what it recorded for `i` is stale. A body that appeared
    /// arrives with `i` past the old length and the arrays grow; a body that moved keeps its slots
    /// and is re-binned. Call it once per body whose box or position changed since the last
    /// `rebuild`/`relocate`, before any mover queries. `push_pair` writes velocity only, so a push
    /// never needs a relocate.
    pub fn relocate(&mut self, entities: &[ContactEntity], i: usize) {
        if i >= self.spans.len() {
            self.sections.resize(i + 1, [0; 3]);
            self.spans.resize(i + 1, 0);
            self.next.resize((i + 1) * SLOTS, NO_SLOT);
            self.prev.resize((i + 1) * SLOTS, NO_SLOT);
            self.slot_bucket.resize((i + 1) * SLOTS, NO_SLOT);
        }
        self.unlink(i);
        self.bin(entities, i);
    }

    /// Puts body `i` in the buckets its box overlaps, or on the oversized list, or nowhere. The
    /// one place that decides where a body lives, so `rebuild` and `relocate` cannot drift.
    fn bin(&mut self, entities: &[ContactEntity], i: usize) {
        let e = &entities[i];
        let (sx, sy, sz) = section_of(e.position);
        self.sections[i] = [sx, sy, sz];
        let b = e.aabb;
        if !b.is_nonempty_finite() {
            return;
        }
        let ((min_cx, max_cx), (min_cz, max_cz)) = cell_span(b);
        // A non-empty finite box always spans at least one cell on each axis.
        let cells = (max_cx as i64 - min_cx as i64 + 1) * (max_cz as i64 - min_cz as i64 + 1);
        if cells > SLOTS as i64 {
            self.spans[i] = OVERSIZED;
            self.large_entities.push(i);
            return;
        }
        let mut k = 0usize;
        for cx in min_cx..=max_cx {
            for cz in min_cz..=max_cz {
                let bucket = self.bucket(cx, cz);
                self.link(i, k, bucket);
                k += 1;
            }
        }
        self.spans[i] = k as u8;
    }

    #[inline]
    fn link(&mut self, i: usize, k: usize, bucket: u32) {
        let slot = (i * SLOTS + k) as u32;
        let head = self.heads[bucket as usize];
        self.slot_bucket[slot as usize] = bucket;
        self.next[slot as usize] = head;
        self.prev[slot as usize] = NO_SLOT;
        if head != NO_SLOT {
            self.prev[head as usize] = slot;
        }
        self.heads[bucket as usize] = slot;
    }

    /// Takes body `i` out of every bucket, and off the oversized list, in O(1) per slot.
    fn unlink(&mut self, i: usize) {
        let span = std::mem::replace(&mut self.spans[i], 0);
        if span == OVERSIZED {
            if let Some(at) = self.large_entities.iter().position(|&j| j == i) {
                self.large_entities.swap_remove(at);
            }
            return;
        }
        for k in 0..span as usize {
            let slot = (i * SLOTS + k) as u32;
            let bucket = self.slot_bucket[slot as usize];
            if bucket == NO_SLOT {
                continue;
            }
            let (p, q) = (self.prev[slot as usize], self.next[slot as usize]);
            if p != NO_SLOT {
                self.next[p as usize] = q;
            } else {
                self.heads[bucket as usize] = q;
            }
            if q != NO_SLOT {
                self.prev[q as usize] = p;
            }
            self.slot_bucket[slot as usize] = NO_SLOT;
            self.next[slot as usize] = NO_SLOT;
            self.prev[slot as usize] = NO_SLOT;
        }
    }

    /// The one filter all three routes feed: the widened section box, then the plain box, then
    /// `pushableBy`. The order key is applied once, afterwards, over the whole list.
    #[inline]
    fn consider(
        &self,
        j: usize,
        entities: &[ContactEntity],
        mover_idx: usize,
        mover: &ContactEntity,
        q: Aabb,
        frame: &Frame,
        out: &mut Vec<usize>,
    ) {
        if j == mover_idx {
            return;
        }
        let [sx, sy, sz] = self.sections[j];
        if sx < frame.min_sx
            || sx > frame.max_sx
            || sy < frame.min_sy
            || sy > frame.max_sy
            || sz < frame.min_sz
            || sz > frame.max_sz
        {
            return;
        }
        let cand = &entities[j];
        if q.intersects(cand.aabb) && pushable_by(mover, cand) {
            out.push(j);
        }
    }

    #[inline]
    fn scan_bucket(
        &self,
        bucket: u32,
        entities: &[ContactEntity],
        mover_idx: usize,
        mover: &ContactEntity,
        q: Aabb,
        frame: &Frame,
        out: &mut Vec<usize>,
    ) {
        let mut slot = self.heads[bucket as usize];
        while slot != NO_SLOT {
            self.consider((slot as usize) / SLOTS, entities, mover_idx, mover, q, frame, out);
            slot = self.next[slot as usize];
        }
    }

    /// Queries pushable neighbors for `entities[mover_idx]` using its plain bounding box
    /// (zero inflate) and writes body indices into `out` in exact Mojang `EntitySectionStorage`
    /// order.
    ///
    /// Takes `&self`: a built index is a read-only fact about where the bodies are, so one index
    /// serves every mover — the movers can be queried in any order, or at the same time.
    pub fn query_pushable(
        &self,
        entities: &[ContactEntity],
        mover_idx: usize,
        out: &mut Vec<usize>,
    ) {
        out.clear();
        let mover = &entities[mover_idx];
        let q = mover.aabb;
        if !q.is_nonempty_finite() {
            return;
        }
        let frame = Frame::widen(q);

        let span = self.spans[mover_idx];
        if span != 0 && span != OVERSIZED {
            // The mover has bucket lists of its own: walk those.
            for k in 0..span as usize {
                let bucket = self.slot_bucket[mover_idx * SLOTS + k];
                if bucket != NO_SLOT {
                    self.scan_bucket(bucket, entities, mover_idx, mover, q, &frame, out);
                }
            }
        } else {
            // No bucket list of its own, because its box is wider than `SLOTS` cells: probe the
            // cells its own box spans. Buckets are assigned by box, so a candidate that
            // intersects the mover always shares a cell with it, and the probe is complete.
            let ((min_cx, max_cx), (min_cz, max_cz)) = cell_span(q);
            for cx in min_cx..=max_cx {
                for cz in min_cz..=max_cz {
                    if let Some(bucket) = self.lookup_bucket(cx, cz) {
                        self.scan_bucket(bucket, entities, mover_idx, mover, q, &frame, out);
                    }
                }
            }
        }
        // Oversized bodies are in no bucket, so they are candidates for every mover. Dropping this
        // route returns a *silently short* list, never a wrong velocity.
        for &j in &self.large_entities {
            self.consider(j, entities, mover_idx, mover, q, &frame, out);
        }

        // The order is one key over data: the section `sx`, then the masked `(sy, sz)` key, then
        // the body's own index. `j` is unique, so equal keys are the *same* body reached through
        // two buckets and `dedup` is exact.
        out.sort_unstable_by_key(|&j| {
            let [sx, sy, sz] = self.sections[j];
            (sx, mojang_section_zy_key(sy, sz), j)
        });
        out.dedup();
    }

    /// One step of the crowd, on an index the caller has kept current.
    ///
    /// This does **not** re-derive the index from the positions. The certificate is that the index
    /// is edited once per move or spawn, by `relocate`, so a step costs one query per mover and
    /// nothing else. Between those edits the answer cannot change: the only things a query reads
    /// are a body's section, its box, and which bucket it is in.
    pub fn push_step(
        &mut self,
        entities: &mut [ContactEntity],
        max_entity_cramming: i32,
        same_vehicle: impl Fn(usize, usize) -> bool,
        mut random_next_int_4: impl FnMut(usize) -> i32,
        mut on_cram: impl FnMut(usize, f32),
    ) {
        let n = entities.len();
        let mut neighbors = std::mem::take(&mut self.neighbor_scratch);

        for i in 0..n {
            if !entities[i].alive || entities[i].spectator || !entities[i].kind.row().crowd {
                continue;
            }

            self.query_pushable(entities, i, &mut neighbors);
            if neighbors.is_empty() {
                continue;
            }

            if let Some(damage) = crammed(
                max_entity_cramming,
                neighbors.len(),
                || random_next_int_4(i),
                || neighbors.iter().filter(|&&j| !entities[j].is_passenger).count(),
            ) {
                on_cram(i, damage);
            }

            for &j in &neighbors {
                let sv = same_vehicle(i, j);
                if j < i {
                    let (left, right) = entities.split_at_mut(i);
                    do_push(&mut left[j], &mut right[0], sv);
                } else {
                    let (left, right) = entities.split_at_mut(j);
                    do_push(&mut right[0], &mut left[i], sv);
                }
            }
        }

        neighbors.clear();
        self.neighbor_scratch = neighbors;
    }
}

// ============================================================================
// 2. The contact surface: what a cell does to a body on it, landing on it, or inside it
// ============================================================================

// A cell's *body* answers are already one row: `climb::Surface` reads `models.tsv` (friction, the
// speed and jump factors, the cell a body is held in), `core::fall_on` prices the landing, and
// `world::ContactDamage`'s row prices the hurt. What is missing is the part of the surface that
// belongs to the **level**: the property a cell takes from the cell above it (snow), the tick and
// the landing that turn farmland to dirt, the sponge's search, the wet sponge's dry, and the three
// environment attributes a dimension carries for them and for the bed and the anchor. The rows
// below are those; each returns the edits the jar makes (`CellEvent`), so the caller plays them and
// the law never draws a random or touches a world it was not handed.
//
// The sounds (`SPONGE_ABSORB`, `WET_SPONGE_DRIES`) and `Level.levelEvent(2009)` are the row's
// unmodelled columns: `CellEvent`'s sound carrier is the bucket's.

/// `BlockTags.SNOW` in 26.2 (`data/minecraft/tags/block/snow.json`): the three states a
/// `SnowyBlock` reads as snow.
pub const SNOW_TAG: &[&str] = &["snow", "snow_block", "powder_snow"];

/// `SnowyBlock.isSnowySetting(BlockState)` (`@0-7`): one tag test, `state.is(BlockTags.SNOW)`.
#[inline]
pub fn is_snowy_setting(above: StateId) -> bool {
    SNOW_TAG.contains(&above.block().name())
}

/// `SnowyBlock.updateShape` (`@0-26`): a cell takes `SNOWY` from the cell above only when the face
/// that changed is UP; every other face is the parent's answer, so `None` is "unchanged".
#[inline]
pub fn snowy_update_shape(face: Direction, above: StateId) -> Option<bool> {
    (face == Direction::Up).then(|| is_snowy_setting(above))
}

/// `SnowyBlock.getStateForPlacement` (`@0-35`): the default state with `SNOWY` from above.
pub fn snowy_placement(state: StateId, above: StateId) -> StateId {
    state.with_bool("snowy", is_snowy_setting(above))
}

/// `FarmlandBlock.MAX_MOISTURE` = 7: the constant `randomTick @36-38` compares with, and the value
/// the wet branch writes.
pub const FARMLAND_MAX_MOISTURE: i32 = 7;

/// `BlockTags.MAINTAINS_FARMLAND` in 26.2 (`data/minecraft/tags/block/maintains_farmland.json`):
/// the twelve states whose presence above a dry farmland holds it, plus `#minecraft:fence_gates`,
/// which the law asks by the name's one suffix (a gate's identity, as `basis::cell` asks it).
pub const MAINTAINS_FARMLAND: &[&str] = &[
    "pumpkin_stem",
    "attached_pumpkin_stem",
    "melon_stem",
    "attached_melon_stem",
    "beetroots",
    "carrots",
    "potatoes",
    "torchflower_crop",
    "torchflower",
    "pitcher_crop",
    "wheat",
    "moving_piston",
];

/// `FarmlandBlock.shouldMaintainFarmland` (`@0-16`): the cell above is in `#maintains_farmland`.
#[inline]
pub fn should_maintain_farmland(above: StateId) -> bool {
    let name = above.block().name();
    MAINTAINS_FARMLAND.contains(&name) || name.ends_with("_fence_gate")
}

/// `FluidTags.WATER` on a cell (`FluidState.is(FluidTags.WATER)`): a water cell or a waterlogged
/// one, whose fluid state is a water source. The law's one fluid reader answers both.
#[inline]
pub fn holds_water(cell: StateId) -> bool {
    matches!(cell.fluid_info(false), Some((FlowKind::Water, _)))
}

/// `FarmlandBlock.randomTick` (`@0-113`): `wet` is `isNearWater(level, pos) ||
/// level.isRainingAt(pos.above())`. A wet tick sets the moisture to 7, a dry one takes one off,
/// and a dry cell at zero becomes dirt unless something above holds it. The moisture writes use
/// flags 2 (the jar's `setBlock(..., 2)`: no neighbour update); the dirt is `turn_to_dirt`'s.
pub fn farmland_random_tick(pos: BlockPos, cell: StateId, wet: bool, maintains: bool) -> Option<CellEvent> {
    let moisture: i32 = cell.get("moisture").and_then(|m| m.parse().ok()).unwrap_or(0);
    let set = |moisture: i32| Some(CellEvent::SetBlock {
        pos,
        state: cell.with("moisture", &moisture.to_string()),
        flags: update_flags::CLIENTS,
    });
    if wet {
        if moisture < FARMLAND_MAX_MOISTURE { set(FARMLAND_MAX_MOISTURE) } else { None }
    } else if moisture > 0 {
        set(moisture - 1)
    } else if maintains {
        None
    } else {
        Some(turn_to_dirt(pos))
    }
}

/// `FarmlandBlock.isNearWater` (`@0-66`): any `#minecraft:water` fluid in the closed box
/// `(-4,0,-4)..(4,1,4)` about the cell.
pub fn farmland_is_near_water(world: &impl WorldMut, pos: BlockPos) -> bool {
    (pos[1]..=pos[1] + 1).any(|y| (-4..=4).any(|dz| (-4..=4).any(|dx| holds_water(world.cell([pos[0] + dx, y, pos[2] + dz])))))
}

/// `FarmlandBlock.canSurvive` (`@0-33`): `!above.isSolid() || shouldMaintainFarmland(level, pos)`.
#[inline]
pub const fn farmland_can_survive(above_solid: bool, maintains: bool) -> bool {
    !above_solid || maintains
}

/// `FarmlandBlock.updateShape` (`@0-45`): a lost support on the UP face schedules the cell's own
/// tick one tick later, and the parent's answer stands either way.
#[inline]
pub fn farmland_update_shape(pos: BlockPos, face: Direction, can_survive: bool, farmland: BlockId) -> Option<CellEvent> {
    (face == Direction::Up && !can_survive).then_some(CellEvent::ScheduleTick {
        pos,
        block_id: farmland,
        delay: 1,
    })
}

/// `FarmlandBlock.tick` (`@0-16`): a cell that cannot survive becomes dirt.
#[inline]
pub fn farmland_tick(pos: BlockPos, can_survive: bool) -> Option<CellEvent> {
    (!can_survive).then(|| turn_to_dirt(pos))
}

/// `FarmlandBlock.fallOn` (`@0-111`): the one draw, and the four gates behind it — the server, a
/// fall deeper than half a block, a living body (a player, or a mob with `MOB_GRIEFING`), and a
/// body whose `width² · height` passes `0.512f`. `roll` is `level.getRandom().nextFloat()`, read
/// once and only on the server, so it arrives as a thunk; the comparison widens the draw to a
/// double, as `f2d` does.
pub fn farmland_fall_on(
    pos: BlockPos,
    roll: impl FnOnce() -> f32,
    distance: f64,
    living: bool,
    player: bool,
    mob_griefing: bool,
    width: f32,
    height: f32,
) -> Option<CellEvent> {
    let tramples = (roll() as f64) < distance - 0.5
        && living
        && (player || mob_griefing)
        && width * width * height > 0.512_f32;
    tramples.then(|| turn_to_dirt(pos))
}

/// `FarmlandBlock.turnToDirt` (`@0-36`): the dirt, written with `setBlockAndUpdate` (`3`). The
/// entity push (`pushEntitiesUp`) is the caller's: the cell model holds no bodies.
#[inline]
pub fn turn_to_dirt(pos: BlockPos) -> CellEvent {
    CellEvent::SetBlock {
        pos,
        state: BlockId::of("dirt").default_state(),
        flags: update_flags::ALL,
    }
}

/// `SpongeBlock.MAX_DEPTH` = 6: the bound `removeWaterBreadthFirstSearch @0-17` passes as
/// `maxDepth`.
pub const SPONGE_MAX_DEPTH: i32 = 6;
/// `SpongeBlock.MAX_COUNT` = 64: the water cells a sponge takes at most.
pub const SPONGE_MAX_COUNT: i32 = 64;
/// The traversal's node bound: `MAX_COUNT` plus the sponge itself, which the walk counts
/// (`removeWaterBreadthFirstSearch @0-20` passes `65`).
pub const SPONGE_TRAVERSAL_MAX_COUNT: i32 = 65;

/// `BlockPos$TraversalNodeStatus`: the three answers a breadth-first status gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraversalStatus {
    Accept,
    Skip,
    Stop,
}

/// `BlockPos.breadthFirstTraversal(origin, maxDepth, maxCount, visitor, status)` (`@0-175`): the
/// six neighbours of `Direction.values()` order, a seen set keyed by the position, the count raised
/// per accepted node and returned once it reaches `max_count`, and a node at `max_depth` accepted
/// but not expanded. `status` owns the world, because the jar's status writes as it walks.
pub fn breadth_first_traversal(
    origin: BlockPos,
    max_depth: i32,
    max_count: i32,
    mut status: impl FnMut(BlockPos) -> TraversalStatus,
) -> i32 {
    let mut queue = std::collections::VecDeque::from([(origin, 0)]);
    let mut seen = std::collections::HashSet::new();
    let mut count = 0;
    while let Some((pos, depth)) = queue.pop_front() {
        if !seen.insert(pos) {
            continue;
        }
        match status(pos) {
            TraversalStatus::Skip => continue,
            TraversalStatus::Stop => break,
            TraversalStatus::Accept => {}
        }
        count += 1;
        if count >= max_count {
            return count;
        }
        if depth >= max_depth {
            continue;
        }
        for direction in Direction::ALL {
            queue.push_back((direction.relative(pos), depth + 1));
        }
    }
    count
}

/// `SpongeBlock.tryAbsorbWater` (`@0-36`) + `removeWaterBreadthFirstSearch` (`@0-29`): the cells a
/// sponge takes, in traversal order, and then the sponge itself as a wet one (flags 2, the jar's
/// `setBlock(..., 2)`). `None` is a sponge with no water beside it: the jar plays no sound and
/// writes nothing. The status is `lambda$removeWaterBreadthFirstSearch$1` (`@0-198`): the origin is
/// accepted; anything not holding water is skipped; a `BucketPickup` that gives a stack back is
/// accepted with the pickup's own edits (`BucketPickup.pickupBlock`, flags 11, or a waterlogged
/// cell dried); a liquid cell the pickup refuses is flowing water and becomes air at flags 3.
///
/// The jar's remaining branch (`@108-193`: `kelp`, `kelp_plant`, `seagrass`, `tall_seagrass` are
/// dropped and replaced by air) is unreachable here: those four classes override `getFluidState` to
/// water, and the law's one fluid reader (`StateId::fluid_info`) does not answer them, so the status
/// skips them. The branch is the reader's debt, not the sponge's.
pub fn sponge_absorb(world: &impl WorldMut, pos: BlockPos) -> Option<Vec<CellEvent>> {
    let mut edits = Vec::new();
    let count = breadth_first_traversal(pos, SPONGE_MAX_DEPTH, SPONGE_TRAVERSAL_MAX_COUNT, |at| {
        if at == pos {
            return TraversalStatus::Accept;
        }
        let cell = world.cell(at);
        if !holds_water(cell) {
            return TraversalStatus::Skip;
        }
        if crate::world_hooks::bucket_pickup_block(world, at, &mut edits).is_some() {
            return TraversalStatus::Accept;
        }
        if matches!(cell.kind(), CellState::Fluid { .. }) {
            edits.push(CellEvent::SetBlock { pos: at, state: StateId::AIR, flags: update_flags::ALL });
            return TraversalStatus::Accept;
        }
        TraversalStatus::Skip
    });
    if count > 1 {
        edits.push(CellEvent::SetBlock {
            pos,
            state: BlockId::of("wet_sponge").default_state(),
            flags: update_flags::CLIENTS,
        });
        Some(edits)
    } else {
        None
    }
}

/// `WetSpongeBlock.onPlace` (`@0-72`): the dry happens where `gameplay/water_evaporates` holds.
#[inline]
pub const fn wet_sponge_dries(water_evaporates: bool) -> bool {
    water_evaporates
}

/// `WetSpongeBlock.onPlace @42-69`: the sound's pitch, `(1.0f + nextFloat() * 0.2f) * 0.7f`,
/// in f32 as the jar multiplies it.
#[inline]
pub fn wet_sponge_pitch(next_float: f32) -> f32 {
    (1.0f32 + next_float * 0.2f32) * 0.7f32
}

/// `WetSpongeBlock.onPlace` (`@0-72`) as one row: the sponge back, flags 3, and the pitch of the
/// sound the caller plays. The draw is read only where the gate holds, as the jar's `if` reads it;
/// `levelEvent(2009)` is the client's column of the same row and is not a `CellEvent`.
pub fn wet_sponge_on_place(
    pos: BlockPos,
    water_evaporates: bool,
    next_float: impl FnOnce() -> f32,
) -> Option<(CellEvent, f32)> {
    wet_sponge_dries(water_evaporates).then(|| (
        CellEvent::SetBlock {
            pos,
            state: BlockId::of("sponge").default_state(),
            flags: update_flags::ALL,
        },
        wet_sponge_pitch(next_float()),
    ))
}

/// A level's environment attributes, the three the contact rules read. 26.2 moved most dimension
/// game rules into the level's attribute system (`Level.environmentAttributes()`,
/// `EnvironmentAttributes.<clinit>`); a dimension's `data/minecraft/dimension_type/*.json` names
/// the values, and an attribute the file omits keeps the registry's default.
///
/// This is the row the bed's rule (`BedBlock.useWithoutItem @154-174`), the anchor's licence
/// (`RespawnAnchorBlock.canSetSpawn @1-17`) and the wet sponge's dry (`WetSpongeBlock.onPlace @0-17`)
/// read; `player::death::BedRule` and `player::death::respawn_anchor_use` are the consumers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DimensionSurface {
    /// `gameplay/bed_rule`: default `BedRule.CAN_SLEEP_WHEN_DARK` (`@873-891`).
    pub bed_rule: crate::player::death::BedRule,
    /// `gameplay/respawn_anchor_works`: default `false` (`@894-913`).
    pub respawn_anchor_works: bool,
    /// `gameplay/water_evaporates`: default `false`, syncable (`@858-870`).
    pub water_evaporates: bool,
}

impl DimensionSurface {
    /// `overworld`: `bed_rule {can_set_spawn: always, can_sleep: when_dark}`; the other two
    /// attributes are omitted, so the defaults stand.
    pub const OVERWORLD: Self = Self {
        bed_rule: crate::player::death::BedRule::CAN_SLEEP_WHEN_DARK,
        respawn_anchor_works: false,
        water_evaporates: false,
    };
    /// `the_nether`: `bed_rule {can_set_spawn: never, can_sleep: never, explodes: true}`,
    /// `respawn_anchor_works: true`, `water_evaporates: true`.
    pub const NETHER: Self = Self {
        bed_rule: crate::player::death::BedRule::EXPLODES,
        respawn_anchor_works: true,
        water_evaporates: true,
    };
    /// `the_end`: the nether's bed rule, and the overworld's other two.
    pub const END: Self = Self {
        bed_rule: crate::player::death::BedRule::EXPLODES,
        respawn_anchor_works: false,
        water_evaporates: false,
    };
}

#[cfg(test)]
mod crowd_witness {
    use super::*;

    const IMPULSE: f64 = 0.05_f32 as f64; // bits 3fa99999a0000000

    fn boat() -> ContactEntity {
        ContactEntity::boat(Vec3::new(0.0, 64.0, 0.0), Vec3::default())
    }

    fn player(min_y: f64, x: f64) -> ContactEntity {
        let mut p = ContactEntity::player(Vec3::new(x, min_y, 0.0), Vec3::default());
        if !min_y.is_finite() {
            p.aabb.min.y = min_y;
            p.aabb.max.y = min_y;
        }
        p
    }

    // Harness A1/A4: beside or below boat pushes both sides.
    #[test]
    fn boat_push_open_below_and_beside() {
        for min_y in [64.0, 63.0] {
            let (mut b, mut p) = (boat(), player(min_y, 1.0));
            do_push(&mut b, &mut p, false);
            assert_eq!(p.velocity.x.to_bits(), IMPULSE.to_bits());
            assert_eq!(b.velocity.x.to_bits(), (-IMPULSE).to_bits());
        }
    }

    // Harness A2/A3/A5: standing overlapping, exact touch on top, or NaN minY -> gated.
    #[test]
    fn boat_push_gated_above() {
        for min_y in [64.4, 64.5625, f64::NAN] {
            let (mut b, mut p) = (boat(), player(min_y, 1.0));
            do_push(&mut b, &mut p, false);
            assert_eq!(p.velocity.x, 0.0, "min_y {min_y}");
            assert_eq!(b.velocity.x, 0.0, "min_y {min_y}");
        }
    }

    // Harness B1/B2/B3: boat vs boat uses strict other.minY < this.maxY.
    #[test]
    fn boat_boat_strict_max_y_gate() {
        let (mut b, mut beside) = (boat(), boat());
        beside.position.x = 1.0;
        do_push(&mut b, &mut beside, false);
        assert_eq!(b.velocity.x.to_bits(), (-IMPULSE).to_bits());
        assert_eq!(beside.velocity.x.to_bits(), IMPULSE.to_bits());

        let (mut b, mut stacked) = (boat(), boat());
        stacked.position.x = 1.0;
        stacked.aabb.min.y = b.aabb.max.y;
        stacked.aabb.max.y = stacked.aabb.min.y + 0.5625;
        do_push(&mut b, &mut stacked, false);
        assert_eq!(b.velocity.x, 0.0);
        assert_eq!(stacked.velocity.x, 0.0);
    }

    // Harness C1: player receiver has no Y gate.
    #[test]
    fn player_receiver_has_no_y_gate() {
        let (mut b, mut p) = (boat(), player(64.4, 1.0));
        do_push(&mut p, &mut b, false);
        assert_eq!(p.velocity.x.to_bits(), IMPULSE.to_bits());
        assert_eq!(b.velocity.x.to_bits(), (-IMPULSE).to_bits());
    }

    // Exact 0.01f32 threshold cutoff witness (`port-push-threshold`).
    #[test]
    fn exact_push_threshold_0_01_f32() {
        let d = 0.01_f32 as f64;
        let (mut a, mut b) = (player(0.0, 0.0), player(0.0, d));
        push_pair(&mut a, &mut b, false);
        assert_eq!(b.velocity.x, 0.005000000018626451);
        assert_eq!(a.velocity.x, -0.005000000018626451);

        let (mut a, mut b) = (player(0.0, 0.0), player(0.0, d - 1e-9));
        push_pair(&mut a, &mut b, false);
        assert_eq!(b.velocity.x, 0.0);
    }

    #[test]
    fn cramming_needs_size_standing_count_and_roll() {
        let mut this = player(64.0, 0.0);
        let run = |this: &mut ContactEntity, n: usize, passengers: usize, roll: i32| {
            let mut v: Vec<(ContactEntity, bool)> = (0..n)
                .map(|i| {
                    let mut p = player(64.0, i as f64 + 1.0);
                    p.is_passenger = i < passengers;
                    (p, false)
                })
                .collect();
            push_entities(this, &mut v, CRAMMING_DEFAULT_MAX, || roll)
        };
        assert_eq!(run(&mut this, 23, 0, 0), None);
        assert_eq!(run(&mut this, 24, 0, 0), Some(6.0));
        assert_eq!(run(&mut this, 24, 1, 0), None);
        assert_eq!(run(&mut this, 30, 0, 1), None);
    }

    #[test]
    fn solid_colliders_and_teams_match_26_2() {
        let at = Vec3::new(0.0, 64.0, 0.0);
        let solid = |kind: ContactKind, alive: bool| {
            let e = ContactEntity {
                kind,
                alive,
                ..ContactEntity::player(at, Vec3::default())
            };
            can_be_collided_with(&e)
        };
        assert!(solid(ContactKind::Boat, true));
        assert!(solid(ContactKind::Shulker, true));
        assert!(!solid(ContactKind::Shulker, false));
        assert!(solid(ContactKind::HappyGhast { baby: false }, true));
        assert!(!solid(ContactKind::HappyGhast { baby: true }, true));
        assert!(!solid(ContactKind::Minecart, true));
        assert!(!solid(ContactKind::Living, true));

        let mut s = ContactEntity::shulker(Vec3::new(0.0, 64.0, 0.0));
        let mut p = player(64.0, 1.0);
        do_push(&mut s, &mut p, false);
        assert_eq!(s.velocity.x, 0.0);
        assert_eq!(p.velocity.x, 0.0);
        assert!(can_be_collided_with(&s));
        s.alive = false;
        assert!(!can_be_collided_with(&s));

        // Team collision rules
        let mut a = player(64.0, 0.0);
        let mut b = player(64.0, 0.5);
        a.team_id = Some(1);
        b.team_id = Some(1);
        a.team_rule = TeamCollisionRule::PushOtherTeams;
        assert!(!pushable_by(&a, &b));
        a.team_rule = TeamCollisionRule::PushOwnTeam;
        assert!(pushable_by(&a, &b));
        b.team_id = Some(2);
        assert!(!pushable_by(&a, &b));
        b.on_climbable = true;
        b.team_id = Some(1);
        assert!(!pushable_by(&a, &b));
    }

    /// The contact table itself: for every kind, the three answers its row decides, and the merge
    /// that settles `Minecart` against `Other`. A wrong row fails here by name, instead of through
    /// three `match`es agreeing by luck.
    #[test]
    fn the_contact_row_is_the_class_tree() {
        let at = Vec3::new(0.0, 64.0, 0.0);
        let of = |kind: ContactKind| ContactEntity { kind, ..ContactEntity::player(at, Vec3::default()) };
        let solid = |kind: ContactKind| can_be_collided_with(&of(kind));

        // Column `live`: a `LivingEntity` is the only kind whose `isPushable` reads the life flags.
        let living = [ContactKind::Living, ContactKind::Shulker, ContactKind::HappyGhast { baby: false }];
        assert!(living.iter().all(|&k| of(k).kind.row().live));
        assert!(![ContactKind::Boat, ContactKind::Minecart, ContactKind::Other]
            .iter().any(|&k| of(k).kind.row().live));

        // Column `crowd`: the same three kinds run `pushEntities` as movers. Two columns, two
        // questions — `isPushable`'s gate and `aiStep`'s participation — so a kind may join one
        // without the other; on every row this law has they answer alike, and that is asserted
        // rather than assumed.
        assert!(living.iter().all(|&k| of(k).kind.row().crowd));
        assert!(![ContactKind::Boat, ContactKind::Minecart, ContactKind::Other]
            .iter().any(|&k| of(k).kind.row().crowd));
        for kind in [
            ContactKind::Living, ContactKind::Boat, ContactKind::Shulker,
            ContactKind::HappyGhast { baby: false }, ContactKind::Minecart, ContactKind::Other,
        ] {
            assert_eq!(of(kind).kind.row().live, of(kind).kind.row().crowd, "{kind:?}");
        }

        // The settle: `Minecart` and `Other` are ONE row, because the jar separates them only by
        // `canCollideWith`, which this law does not implement. Pin the identity, so re-splitting
        // them means changing this line and saying why.
        assert_eq!(ContactKind::Minecart.index(), ContactKind::Other.index());
        for kind in [ContactKind::Minecart, ContactKind::Other] {
            let row = of(kind).kind.row();
            assert!(!row.live, "{kind:?} is not a `LivingEntity`");
            assert!(!can_be_collided_with(&of(kind)), "{kind:?} is not a solid collider");
        }

        // Column `solid`: a boat always, a shulker and a grown ghast while alive, nothing else.
        assert_eq!(
            [
                ContactKind::Boat,
                ContactKind::Shulker,
                ContactKind::HappyGhast { baby: false },
                ContactKind::HappyGhast { baby: true },
                ContactKind::Living,
                ContactKind::Minecart,
                ContactKind::Other,
            ]
            .map(solid),
            [true, true, true, false, false, false, false]
        );

        // Column `pushable`: the flag for every kind; for a living kind the life flags too.
        assert_eq!([ContactKind::Boat, ContactKind::Minecart, ContactKind::Other].map(|k| is_pushable(&of(k))), [true, true, true]);
        for kind in living {
            let mut e = of(kind);
            assert!(is_pushable(&e), "{kind:?} live");
            e.alive = false;
            assert!(!is_pushable(&e), "{kind:?} dead");
            e.alive = true;
            e.spectator = true;
            assert!(!is_pushable(&e), "{kind:?} spectator");
            e.spectator = false;
            e.on_climbable = true;
            assert!(!is_pushable(&e), "{kind:?} climbing");
            e.on_climbable = false;
            e.pushable = false;
            assert!(!is_pushable(&e), "{kind:?} unpushable");
        }

        // Column `push`: a shulker is a bare return, a sleeping body absorbs nothing, and the
        // other four take the pair law (the boat behind its Y gate).
        let moved = |kind: ContactKind, sleeping: bool| {
            let mut receiver = ContactEntity { kind, sleeping, ..ContactEntity::player(Vec3::new(1.0, 64.0, 0.0), Vec3::default()) };
            let mut pusher = ContactEntity::player(Vec3::new(0.0, 64.0, 0.0), Vec3::default());
            do_push(&mut receiver, &mut pusher, false);
            receiver.velocity.x != 0.0
        };
        assert!(!moved(ContactKind::Shulker, false));
        assert!(!moved(ContactKind::Living, true));
        assert!(!moved(ContactKind::HappyGhast { baby: false }, true));
        for kind in [
            ContactKind::Living,
            ContactKind::HappyGhast { baby: true },
            ContactKind::Boat,
            ContactKind::Minecart,
            ContactKind::Other,
        ] {
            assert!(moved(kind, false), "{kind:?} absorbs a push");
        }
    }

    /// The crowd index's certificate, as a row: an index **edited once per move or spawn** answers
    /// exactly as one **re-derived from every position**, step after step, bit for bit.
    ///
    /// This is the row the poll is judged against. The cold path below — `rebuild` from all
    /// positions, then `push_step` — is what `step_crowd_push` does internally; the maintained path
    /// is `rebuild` once, then `relocate` for the one body that changed, then `push_step`. Six
    /// steps of a walking crowd, a spawn part-way through, cramming on, and every velocity compared
    /// by `to_bits` plus the cram events in order.
    #[test]
    fn a_maintained_index_answers_exactly_as_the_cold_path() {
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut next_f = |lo: f64, hi: f64| -> f64 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            lo + (((seed >> 11) as f64) / ((1u64 << 53) as f64)) * (hi - lo)
        };
        let new_body = |next_f: &mut dyn FnMut(f64, f64) -> f64, i: usize| {
            let pos = Vec3::new(next_f(-1.2, 1.2), next_f(-0.5, 0.5), next_f(-1.2, 1.2));
            let mut e = match i % 9 {
                0 => ContactEntity::boat(pos, Vec3::new(next_f(-0.1, 0.1), 0.0, next_f(-0.1, 0.1))),
                4 => ContactEntity::shulker(pos),
                _ => ContactEntity::player(pos, Vec3::new(next_f(-0.1, 0.1), 0.0, next_f(-0.1, 0.1))),
            };
            if i % 7 == 0 {
                e.is_passenger = true;
            }
            e
        };

        let mut maintained: Vec<ContactEntity> = (0..40).map(|i| new_body(&mut next_f, i)).collect();
        let mut index = SpatialCrowdIndex::new();
        index.rebuild(&maintained);

        for step in 0..6 {
            // A spawn: the slice grows and the index learns of the new body the same way it learns
            // of a move. `relocate` is the one edit for both.
            if step == 3 {
                let born = new_body(&mut next_f, maintained.len());
                maintained.push(born);
                index.relocate(&maintained, maintained.len() - 1);
            }
            // A move for every body, in place, then one edit each.
            for i in 0..maintained.len() {
                maintained[i].position = maintained[i].position.plus(Vec3::new(0.35, 0.0, -0.2));
                maintained[i].aabb = Aabb::player(maintained[i].position, 1.8);
                index.relocate(&maintained, i);
            }

            // The cold path on a copy of the same state: rebuild from every position.
            let mut cold = maintained.clone();
            let mut cold_index = SpatialCrowdIndex::new();
            cold_index.rebuild(&cold);
            let mut cold_crams = Vec::new();
            cold_index.push_step(&mut cold, 24, |_, _| false, |i| (i % 4) as i32, |i, d| {
                cold_crams.push((i, d.to_bits()))
            });

            let mut warm_crams = Vec::new();
            index.push_step(&mut maintained, 24, |_, _| false, |i| (i % 4) as i32, |i, d| {
                warm_crams.push((i, d.to_bits()))
            });

            assert_eq!(warm_crams, cold_crams, "cram events on step {step}");
            for (i, (warm, cold)) in maintained.iter().zip(cold.iter()).enumerate() {
                assert_eq!(warm.velocity.x.to_bits(), cold.velocity.x.to_bits(), "vx {i} step {step}");
                assert_eq!(warm.velocity.y.to_bits(), cold.velocity.y.to_bits(), "vy {i} step {step}");
                assert_eq!(warm.velocity.z.to_bits(), cold.velocity.z.to_bits(), "vz {i} step {step}");
            }
        }
        assert!(!maintained.is_empty());
    }

    /// Proves `push_step` on a rebuilt index is bit-identical to a literal
    /// Mojang `EntitySectionStorage` O(N^2) scan across positive/negative X/Y/Z sections,
    /// dense cramming clusters, boats, shulkers, and nonzero initial velocities.
    #[test]
    fn spatial_crowd_index_is_bit_identical_to_mojang_section_order() {
        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        let mut next_f = |lo: f64, hi: f64| -> f64 {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let u = ((rng >> 11) as f64) / ((1u64 << 53) as f64);
            lo + u * (hi - lo)
        };

        let mut base = Vec::with_capacity(400);
        for i in 0..400 {
            let (px, py, pz) = if i < 60 {
                // Dense cramming cluster straddling x=0, z=0 section borders
                (next_f(-0.4, 0.4), next_f(-0.5, 0.5), next_f(-0.4, 0.4))
            } else {
                (next_f(-36.0, 36.0), next_f(-20.0, 20.0), next_f(-36.0, 36.0))
            };
            let vel = Vec3::new(next_f(-0.2, 0.2), 0.0, next_f(-0.2, 0.2));
            let pos = Vec3::new(px, py, pz);
            let mut e = match i % 10 {
                0 => ContactEntity::boat(pos, vel),
                1 => ContactEntity::shulker(pos),
                _ => ContactEntity::player(pos, vel),
            };
            if i % 7 == 0 {
                e.is_passenger = true;
            }
            if i % 19 == 0 {
                e.on_climbable = true;
            }
            base.push(e);
        }

        let crams = against_mojang(base);
        assert!(!crams.is_empty(), "test should exercise cramming");
    }

    /// A mover wider than one 2x2 cell has no bucket of its own (`blen == 0`), so only the
    /// `lookup_bucket` probe reaches its neighbours; an oversized entity is in no bucket at all,
    /// so only `large_entities` reaches it. Dropping either route returns a silently short list.
    #[test]
    fn wide_mover_and_oversized_candidate_take_their_routes() {
        let mut base = Vec::new();
        for (i, (x, z)) in [(0.0, 0.0), (-6.5, 2.25), (7.75, -7.5)].into_iter().enumerate() {
            let half = 3.0 + i as f64;
            base.push(ContactEntity {
                aabb: Aabb::new(x - half, 0.0, z - 3.0, x + half, 2.0, z + 3.0),
                ..ContactEntity::player(Vec3::new(x, 0.0, z), Vec3::default())
            });
            for d in [-2.5, 0.0, 2.5] {
                base.push(ContactEntity::player(Vec3::new(x + d, 0.0, z + d * 0.5), Vec3::default()));
            }
        }
        // One candidate every mover is inside: no bucket holds it.
        base.push(ContactEntity {
            aabb: Aabb::new(-20.0, 0.0, -20.0, 20.0, 4.0, 20.0),
            ..ContactEntity::player(Vec3::new(0.0, 0.0, 0.0), Vec3::default())
        });
        against_mojang(base);
    }

    /// `relocate` and `rebuild` must give the same index. One body moves, `relocate` is called for
    /// it alone, and **every** mover's answer must equal a fresh `rebuild` of the same data — over
    /// a sequence of such moves, in the order a tick makes them.
    ///
    /// `rebuild` is judged against the literal O(N^2) section scan by
    /// `spatial_crowd_index_is_bit_identical_to_mojang_section_order`, so this test ties
    /// `relocate` to that scan without a third oracle.
    ///
    /// The scene carries what the three routes and both sentinels need: a dense cluster straddling
    /// x = 0 and z = 0, boats and shulkers, a body wider than `SLOTS` cells (oversized, on the
    /// `large_entities` list), and moves that cross a cell, cross a section, make a bucketed body
    /// oversized, and make an oversized body bucketed again.
    #[test]
    fn relocate_one_body_equals_rebuilding_the_whole_index() {
        let mut scene: Vec<ContactEntity> = (0..26)
            .map(|i| {
                let (x, z) = if i < 12 {
                    ((i % 4) as f64 * 0.4 - 0.6, (i / 4) as f64 * 0.4 - 0.6)
                } else {
                    ((i * 7 % 17) as f64 - 8.0, (i * 5 % 13) as f64 - 6.0)
                };
                let pos = Vec3::new(x, (i % 3) as f64, z);
                match i % 7 {
                    0 => ContactEntity::boat(pos, Vec3::default()),
                    3 => ContactEntity::shulker(pos),
                    _ => ContactEntity::player(pos, Vec3::default()),
                }
            })
            .collect();
        // One body wider than SLOTS cells, so it lives on the oversized list and takes the probe
        // route as a mover.
        scene.push(ContactEntity {
            aabb: Aabb::new(-5.0, 0.0, -5.0, 5.0, 2.0, 5.0),
            ..ContactEntity::player(Vec3::new(0.0, 0.0, 0.0), Vec3::default())
        });

        let mut grid = SpatialCrowdIndex::new();
        grid.rebuild(&scene);
        let fixed = scene.len() * SLOTS;
        assert_eq!(grid.next.len(), fixed, "slots are per body, not per move");

        let queries = |index: &SpatialCrowdIndex, scene: &[ContactEntity]| -> Vec<Vec<usize>> {
            (0..scene.len())
                .map(|i| {
                    let mut out = Vec::new();
                    index.query_pushable(scene, i, &mut out);
                    out
                })
                .collect()
        };
        for step in 0..scene.len() {
            // The move a tick makes: a body's position and box change, nothing else does.
            let x = (step as f64 * 1.7) % 23.0 - 11.0;
            let z = (step as f64 * 2.3) % 19.0 - 9.0;
            scene[step].position = Vec3::new(x, (step % 4) as f64, z);
            scene[step].aabb = match step % 11 {
                // shrink a body that was oversized back into a bucket
                0 => Aabb::new(x, 0.0, z, x + 0.6, 1.8, z + 0.6),
                // grow a bucketed body past SLOTS cells, onto the oversized list
                1 => Aabb::new(x - 6.0, 0.0, z - 6.0, x + 6.0, 2.0, z + 6.0),
                // a box a broad phase cannot bin at all
                2 => Aabb::ordered(x, 0.0, z, x, 1.8, z),
                _ => Aabb::player(Vec3::new(x, 0.0, z), 1.8),
            };
            grid.relocate(&scene, step);
            assert_eq!(grid.next.len(), fixed, "a relocate allocates nothing");

            let mut fresh = SpatialCrowdIndex::new();
            fresh.rebuild(&scene);
            let (moved, rebuilt) = (queries(&grid, &scene), queries(&fresh, &scene));
            assert_eq!(moved, rebuilt, "after relocating body {step}");
        }
    }

    /// What `relocate` bought, measured: one tick of `N` movers over `N` bodies, done the two
    /// ways a tick can do it. `rebuild` inside the mover loop is what `sim` does today (O(N) per
    /// mover); `rebuild` once plus one `relocate` per mover is O(1) per mover. Run with
    /// `--release --ignored --nocapture`.
    #[test]
    #[ignore]
    fn bench_relocate_against_rebuild_per_mover() {
        use std::time::Instant;
        let n = 4096usize;
        let mut scene: Vec<ContactEntity> = (0..n)
            .map(|i| {
                let x = ((i * 37) % 181) as f64 * 0.25 - 22.0;
                let z = ((i * 53) % 197) as f64 * 0.25 - 24.0;
                ContactEntity::player(Vec3::new(x, 0.0, z), Vec3::default())
            })
            .collect();
        let mut out = Vec::new();

        let whole = Instant::now();
        for i in 0..n {
            let step = i as f64 * 1.7 % 41.0 - 20.0;
            scene[i].position = Vec3::new(step, 0.0, -step);
            scene[i].aabb = Aabb::player(scene[i].position, 1.8);
            let mut index = SpatialCrowdIndex::new();
            index.rebuild(&scene);
            index.query_pushable(&scene, i, &mut out);
        }
        let per_mover = whole.elapsed();

        let once = Instant::now();
        let mut index = SpatialCrowdIndex::new();
        index.rebuild(&scene);
        for i in 0..n {
            let step = i as f64 * 1.7 % 41.0 - 20.0;
            scene[i].position = Vec3::new(step, 0.0, -step);
            scene[i].aabb = Aabb::player(scene[i].position, 1.8);
            index.relocate(&scene, i);
            index.query_pushable(&scene, i, &mut out);
        }
        let relocated = once.elapsed();
        println!(
            "PROBE n={n}: rebuild-per-mover {:?} ({:.1} ns/mover) | relocate {:?} ({:.1} ns/mover) | {:.1}x",
            per_mover,
            per_mover.as_nanos() as f64 / n as f64,
            relocated,
            relocated.as_nanos() as f64 / n as f64,
            per_mover.as_secs_f64() / relocated.as_secs_f64().max(f64::MIN_POSITIVE),
        );
    }

    /// The literal Mojang reference O(N^2) section scan, route-agnostic: it judges the mover's
    /// own buckets, the cell probe and the oversized list alike. Returns the cram events.
    fn against_mojang(base: Vec<ContactEntity>) -> Vec<(usize, f32)> {
        let mut expected = base.clone();
        let mut expected_crams = Vec::new();
        for i in 0..expected.len() {
            if !expected[i].alive
                || expected[i].spectator
                || !matches!(expected[i].kind, ContactKind::Living | ContactKind::Shulker | ContactKind::HappyGhast { .. })
            {
                continue;
            }
            let q = expected[i].aabb;
            let min_sx = section_coord(q.min.x - 2.0);
            let min_sy = section_coord(q.min.y - 4.0);
            let min_sz = section_coord(q.min.z - 2.0);
            let max_sx = section_coord(q.max.x + 2.0);
            let max_sy = section_coord(q.max.y);
            let max_sz = section_coord(q.max.z + 2.0);

            let mut hits = Vec::new();
            for j in 0..expected.len() {
                if i == j {
                    continue;
                }
                let p = expected[j].position;
                let (sx, sy, sz) = (section_coord(p.x), section_coord(p.y), section_coord(p.z));
                if sx < min_sx || sx > max_sx || sy < min_sy || sy > max_sy || sz < min_sz || sz > max_sz {
                    continue;
                }
                if q.intersects(expected[j].aabb) && pushable_by(&expected[i], &expected[j]) {
                    hits.push((sx, mojang_section_zy_key(sy, sz), j));
                }
            }
            if hits.is_empty() {
                continue;
            }
            hits.sort_unstable();
            if hits.len() >= 24 && (i % 4 == 0) {
                let standing = hits.iter().filter(|&&(.., j)| !expected[j].is_passenger).count();
                if standing >= 24 {
                    expected_crams.push((i, 6.0f32));
                }
            }
            for &(.., j) in &hits {
                if j < i {
                    let (l, r) = expected.split_at_mut(i);
                    do_push(&mut l[j], &mut r[0], false);
                } else {
                    let (l, r) = expected.split_at_mut(j);
                    do_push(&mut r[0], &mut l[i], false);
                }
            }
        }

        let mut actual = base;
        let mut actual_crams = Vec::new();
        let mut index = SpatialCrowdIndex::new();
        index.rebuild(&actual);
        index.push_step(
            &mut actual,
            24,
            |_, _| false,
            |i| (i % 4) as i32,
            |i, dmg| actual_crams.push((i, dmg)),
        );

        assert_eq!(actual_crams, expected_crams);
        for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
            assert_eq!(a.velocity.x.to_bits(), e.velocity.x.to_bits(), "vx mismatch at {i}");
            assert_eq!(a.velocity.y.to_bits(), e.velocity.y.to_bits(), "vy mismatch at {i}");
            assert_eq!(a.velocity.z.to_bits(), e.velocity.z.to_bits(), "vz mismatch at {i}");
        }
        actual_crams
    }
}

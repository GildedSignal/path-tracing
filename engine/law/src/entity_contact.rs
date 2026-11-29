//! Mojang 26.2 entity pushing (`Entity.push`, `LivingEntity.pushEntities`,
//! `EntitySelector.pushableBy`, `AbstractBoat.push`, `Shulker`, `HappyGhast`),
//! entity cramming, solid entity colliders, and an O(N) bit-exact `SpatialCrowdIndex`
//! matching `EntitySectionStorage.forEachAccessibleNonEmptySection` traversal order.
//!
//! Ported from:
//! - `lab/results/local-20261118-1812-1-0-port-entity-push-and-crowd-loop/dossier.md`
//! - `lab/results/local-20261115-1337-1-0-port-ordered-push-query/dossier.md`
//! - `lab/results/local-20261115-1340-1-0-port-push-order-noncommuting/dossier.md`
//! - `lab/results/local-20261115-1302-1-0-port-push-threshold/dossier.md`

use crate::{math, Aabb, Vec3};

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
#[derive(Clone, Copy)]
enum Solid { Never, Alive, Grown, Always }

/// `push(Entity)`'s gate, before the pair law runs: a shulker never moves, a boat is Y-gated,
/// a living body absorbs nothing while sleeping, everything else pushes.
#[derive(Clone, Copy)]
enum Push { Always, Boat, Sleeping, Never }

/// One row per distinct behaviour — the facts the override classes decided, as data: `live` (a
/// `LivingEntity` or subclass: the only kinds that run `pushEntities` as a mover, and the only
/// ones whose `isPushable` reads the life flags), `solid`, and `push`.
///
/// The class tree is this table. The three `match`es it replaced were the same six-way
/// partition written three more times, and each one had to be kept in step with the others.
#[derive(Clone, Copy)]
struct ContactRow { live: bool, solid: Solid, push: Push }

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
    ContactRow { live: true,  solid: Solid::Never,  push: Push::Sleeping },
    ContactRow { live: false, solid: Solid::Always, push: Push::Boat },
    ContactRow { live: true,  solid: Solid::Alive,  push: Push::Never },
    ContactRow { live: true,  solid: Solid::Grown,  push: Push::Sleeping },
    ContactRow { live: false, solid: Solid::Never,  push: Push::Always },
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
    if other.kind == ContactKind::Boat {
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
        Push::Never => {}
        Push::Boat => {
            if boat_push_gate(receiver, pusher) {
                push_pair(receiver, pusher, same_vehicle);
            }
        }
        // LivingEntity.push @0-12: sleeping bodies absorb no push.
        Push::Sleeping => {
            if !receiver.sleeping {
                push_pair(receiver, pusher, same_vehicle);
            }
        }
        Push::Always => push_pair(receiver, pusher, same_vehicle),
    }
}

/// `Entity.canBeCollidedWith(Entity)`: solid entity colliders in 26.2 are strictly
/// `AbstractBoat` (true), `Shulker` (`isAlive`), and `HappyGhast` (grown and alive).
/// Minecarts are NOT solid.
#[inline]
pub const fn can_be_collided_with(entity: &ContactEntity) -> bool {
    match entity.kind.row().solid {
        Solid::Never => false,
        Solid::Always => true,
        Solid::Alive => entity.alive,
        Solid::Grown => entity.alive && !entity.kind.is_baby(),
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
/// `max_entity_cramming > 0 && neighbors.len() >= max && random_next_int_4 == 0 && non_passengers >= max`.
pub fn push_entities(
    this: &mut ContactEntity,
    neighbors: &mut [(ContactEntity, bool)],
    max_entity_cramming: i32,
    random_next_int_4: i32,
) -> Option<f32> {
    let cramming = crammed(max_entity_cramming, neighbors.len(), || random_next_int_4, || {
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
    /// Call it for exactly the bodies whose box or position changed since the last `rebuild` or
    /// `relocate`, before any mover queries. `push_pair` writes velocity only, so a push never
    /// needs a relocate.
    pub fn relocate(&mut self, entities: &[ContactEntity], i: usize) {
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

    /// Runs `LivingEntity.pushEntities` across all living/mob entities in `entities[0..n]`
    /// with O(N) spatial lookup and Mojang-identical per-pair commit order.
    pub fn step_crowd_push(
        &mut self,
        entities: &mut [ContactEntity],
        max_entity_cramming: i32,
        same_vehicle: impl Fn(usize, usize) -> bool,
        mut random_next_int_4: impl FnMut(usize) -> i32,
        mut on_cram: impl FnMut(usize, f32),
    ) {
        self.rebuild(entities);
        let n = entities.len();
        let mut neighbors = std::mem::take(&mut self.neighbor_scratch);

        for i in 0..n {
            if !entities[i].alive || entities[i].spectator || !entities[i].kind.row().live {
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

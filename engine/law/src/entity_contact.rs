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

/// One row per contact kind — the facts the override classes decided, as data: `live` (a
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
            Self::HappyGhast { .. } => 3, Self::Minecart => 4, Self::Other => 5,
        }
    }
    const fn row(self) -> ContactRow { CONTACT_ROWS[self.index()] }
    /// `HappyGhast`: a baby is not a solid collider. The one datum a kind carries.
    const fn is_baby(self) -> bool { matches!(self, Self::HappyGhast { baby: true }) }
}

/// Indexed by `ContactKind::index`. `Minecart` and `Other` are the same row today: no override
/// separates them, so one of the two kinds is deleteable if that holds. Kept apart because the
/// jar declares them apart.
const CONTACT_ROWS: [ContactRow; 6] = [
    ContactRow { live: true,  solid: Solid::Never,  push: Push::Sleeping },
    ContactRow { live: false, solid: Solid::Always, push: Push::Boat },
    ContactRow { live: true,  solid: Solid::Alive,  push: Push::Never },
    ContactRow { live: true,  solid: Solid::Grown,  push: Push::Sleeping },
    ContactRow { live: false, solid: Solid::Never,  push: Push::Always },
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

/// High-throughput O(N), zero-steady-state-allocation spatial index for crowd pushes.
///
/// Inserts entities into 2x2-block XZ CSR grid buckets and returns pushable neighbors
/// in **exact Mojang `EntitySectionStorage` order** (`sx` ascending signed, then masked `(sz, sy)`,
/// then entity insertion index), producing bit-identical velocity results to Mojang at O(N).
pub struct SpatialCrowdIndex {
    // Open-addressed hash table from packed `(cx, cz)` cell to dense bucket id (`u32::MAX` = empty).
    table_keys: Vec<u64>,
    table_vals: Vec<u32>,
    table_gen: Vec<u32>,
    generation: u32,
    counts: Vec<u32>,
    offsets: Vec<u32>,
    cursors: Vec<u32>,
    entries: Vec<usize>,
    /// The section of each entity, packed. `mojang_section_zy_key` is a function of `(sy, sz)`,
    /// so it is derived where the order is decided rather than stored per entity.
    entity_sections: Vec<[i32; 3]>,
    entity_buckets: Vec<[u32; 4]>,
    entity_bucket_lens: Vec<u8>,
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
            table_vals: vec![u32::MAX; cap],
            table_gen: vec![0; cap],
            generation: 1,
            counts: Vec::new(),
            offsets: Vec::new(),
            cursors: Vec::new(),
            entries: Vec::new(),
            entity_sections: Vec::new(),
            entity_buckets: Vec::new(),
            entity_bucket_lens: Vec::new(),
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
        let mut new_cap = (self.table_keys.len() * 2).max(needed_buckets * 4).next_power_of_two();
        if new_cap < 2048 {
            new_cap = 2048;
        }
        self.table_keys.resize(new_cap, 0);
        self.table_vals.resize(new_cap, u32::MAX);
        self.table_gen.resize(new_cap, 0);
    }

    #[inline]
    fn get_or_insert_bucket(&mut self, cx: i32, cz: i32) -> u32 {
        if self.counts.len() * 2 >= self.table_keys.len() {
            let old_buckets = self.counts.len();
            // Trigger full rehash by bumping generation & copying active buckets if we ever grow mid-rebuild.
            let new_cap = (self.table_keys.len() * 2).next_power_of_two();
            let mut new_keys = vec![0u64; new_cap];
            let mut new_vals = vec![u32::MAX; new_cap];
            let mut new_gen = vec![0u32; new_cap];
            let mask = new_cap - 1;
            let epoch = self.generation;
            for idx in 0..self.table_keys.len() {
                if self.table_gen[idx] == epoch {
                    let k = self.table_keys[idx];
                    let v = self.table_vals[idx];
                    let mut slot = hash_key(k) & mask;
                    while new_gen[slot] == epoch {
                        slot = (slot + 1) & mask;
                    }
                    new_keys[slot] = k;
                    new_vals[slot] = v;
                    new_gen[slot] = epoch;
                }
            }
            self.table_keys = new_keys;
            self.table_vals = new_vals;
            self.table_gen = new_gen;
            let _ = old_buckets;
        }

        let key = Self::pack_cell(cx, cz);
        let mask = self.table_keys.len() - 1;
        let mut slot = hash_key(key) & mask;
        let epoch = self.generation;
        loop {
            if self.table_gen[slot] != epoch {
                let bucket_id = self.counts.len() as u32;
                self.table_gen[slot] = epoch;
                self.table_keys[slot] = key;
                self.table_vals[slot] = bucket_id;
                self.counts.push(0);
                return bucket_id;
            }
            if self.table_keys[slot] == key {
                return self.table_vals[slot];
            }
            slot = (slot + 1) & mask;
        }
    }

    /// Rebuilds the spatial hash and Mojang section cache for `entities`.
    pub fn rebuild(&mut self, entities: &[ContactEntity]) {
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.table_gen.fill(0);
            self.generation = 1;
        }
        self.counts.clear();
        self.large_entities.clear();

        let n = entities.len();
        self.ensure_table_capacity(n * 2);
        self.entity_sections.clear();
        self.entity_sections.reserve(n);
        self.entity_buckets.clear();
        self.entity_buckets.resize(n, [u32::MAX; 4]);
        self.entity_bucket_lens.clear();
        self.entity_bucket_lens.resize(n, 0);

        for (i, e) in entities.iter().enumerate() {
            let sx = section_coord(e.position.x);
            let sy = section_coord(e.position.y);
            let sz = section_coord(e.position.z);
            self.entity_sections.push([sx, sy, sz]);

            let b = e.aabb;
            if !b.is_nonempty_finite() {
                continue;
            }

            let min_cx = math::floor(b.min.x) >> 1;
            let max_cx = math::floor(b.max.x) >> 1;
            let min_cz = math::floor(b.min.z) >> 1;
            let max_cz = math::floor(b.max.z) >> 1;
            let span_x = (max_cx as i64 - min_cx as i64) + 1;
            let span_z = (max_cz as i64 - min_cz as i64) + 1;

            if span_x <= 0 || span_z <= 0 || span_x * span_z > 4 {
                self.large_entities.push(i);
                continue;
            }

            let mut k = 0usize;
            for cx in min_cx..=max_cx {
                for cz in min_cz..=max_cz {
                    let bucket = self.get_or_insert_bucket(cx, cz);
                    self.counts[bucket as usize] += 1;
                    self.entity_buckets[i][k] = bucket;
                    k += 1;
                }
            }
            self.entity_bucket_lens[i] = k as u8;
        }

        let num_buckets = self.counts.len();
        self.offsets.clear();
        self.offsets.reserve(num_buckets + 1);
        let mut running = 0u32;
        for &c in &self.counts {
            self.offsets.push(running);
            running += c;
        }
        self.offsets.push(running);

        self.cursors.clear();
        self.cursors.extend_from_slice(&self.offsets[..num_buckets]);
        self.entries.resize(running as usize, 0);

        for i in 0..n {
            let len = self.entity_bucket_lens[i] as usize;
            for k in 0..len {
                let bucket = self.entity_buckets[i][k] as usize;
                let write = self.cursors[bucket];
                self.entries[write as usize] = i;
                self.cursors[bucket] = write + 1;
            }
        }
    }

    #[inline]
    fn lookup_bucket(&self, cx: i32, cz: i32) -> Option<usize> {
        let key = Self::pack_cell(cx, cz);
        let mask = self.table_keys.len() - 1;
        let mut slot = hash_key(key) & mask;
        let epoch = self.generation;
        loop {
            if self.table_gen[slot] != epoch {
                return None;
            }
            if self.table_keys[slot] == key {
                return Some(self.table_vals[slot] as usize);
            }
            slot = (slot + 1) & mask;
        }
    }

    /// Queries pushable neighbors for `entities[mover_idx]` using its plain bounding box
    /// (zero inflate) and writes entity indices into `out` in exact Mojang
    /// `EntitySectionStorage` order.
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

        // Exact EntitySectionStorage.forEachAccessibleNonEmptySection asymmetric box widening:
        // (-2.0, -4.0, -2.0, +2.0, +0.0, +2.0) on section lookup, while intersecting plain `q`.
        let min_sx = section_coord(q.min.x - 2.0);
        let min_sy = section_coord(q.min.y - 4.0);
        let min_sz = section_coord(q.min.z - 2.0);
        let max_sx = section_coord(q.max.x + 2.0);
        let max_sy = section_coord(q.max.y);
        let max_sz = section_coord(q.max.z + 2.0);

        // One candidate scan, three routes into it: the mover's own dense cell buckets, a
        // per-cell probe when the mover spans more than one 2x2 cell (its bucket list is then
        // empty, so only the probe reaches its neighbours), and the oversized entities held
        // outside the CSR grid.
        let scan = |ids: &[usize], out: &mut Vec<usize>| {
            for &j in ids {
                if j == mover_idx {
                    continue;
                }
                let [sx, sy, sz] = self.entity_sections[j];
                if sx < min_sx
                    || sx > max_sx
                    || sy < min_sy
                    || sy > max_sy
                    || sz < min_sz
                    || sz > max_sz
                {
                    continue;
                }
                let cand = &entities[j];
                if q.intersects(cand.aabb) && pushable_by(mover, cand) {
                    out.push(j);
                }
            }
        };
        let span = |bucket: usize| self.offsets[bucket] as usize..self.offsets[bucket + 1] as usize;
        let blen = self.entity_bucket_lens[mover_idx] as usize;
        if blen > 0 {
            for k in 0..blen {
                let bucket = self.entity_buckets[mover_idx][k] as usize;
                scan(&self.entries[span(bucket)], out);
            }
        } else {
            // Mover exceeded 2x2 cell span: probe cells across mover's XZ span.
            let (min_cx, max_cx) = (math::floor(q.min.x) >> 1, math::floor(q.max.x) >> 1);
            let (min_cz, max_cz) = (math::floor(q.min.z) >> 1, math::floor(q.max.z) >> 1);
            for cx in min_cx..=max_cx {
                for cz in min_cz..=max_cz {
                    if let Some(bucket) = self.lookup_bucket(cx, cz) {
                        scan(&self.entries[span(bucket)], out);
                    }
                }
            }
        }
        // Oversized entities are in no bucket, so they are candidates for every mover.
        scan(&self.large_entities, out);

        // The order is one key over data: the section `sx`, then the masked `(sy, sz)` key, then
        // the entity's own index. `j` is unique, so equal entries are the *same* entity reached
        // through two buckets and `dedup` is exact.
        out.sort_unstable_by_key(|&j| {
            let [sx, sy, sz] = self.entity_sections[j];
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
            push_entities(this, &mut v, CRAMMING_DEFAULT_MAX, roll)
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

    /// The contact table itself: for every kind, the three answers its row decides. A wrong row
    /// fails here by name, instead of through three `match`es agreeing by luck. This is the
    /// witness that makes the class tree data — one row per kind, three columns.
    #[test]
    fn the_contact_row_is_the_class_tree() {
        let at = Vec3::new(0.0, 64.0, 0.0);
        let of = |kind: ContactKind| ContactEntity { kind, ..ContactEntity::player(at, Vec3::default()) };
        let solid = |kind: ContactKind| can_be_collided_with(&of(kind));

        // Column `living`: a `LivingEntity` is the only mover, and the only kind whose
        // `isPushable` reads the life flags.
        let living = [ContactKind::Living, ContactKind::Shulker, ContactKind::HappyGhast { baby: false }];
        assert!(living.iter().all(|&k| of(k).kind.row().live));
        assert!(![ContactKind::Boat, ContactKind::Minecart, ContactKind::Other]
            .iter().any(|&k| of(k).kind.row().live));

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

    /// Proves `SpatialCrowdIndex::step_crowd_push` is bit-identical to a literal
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

    /// The literal Mojang reference O(N^2) section scan for one mover, sorted by the order rule.
    /// Route-agnostic: it judges the mover's own buckets, the cell probe and the oversized list
    /// alike, and it is the oracle for both the push order and the index being read-only.
    fn mojang_hits(entities: &[ContactEntity], i: usize) -> Vec<(i32, u64, usize)> {
        let q = entities[i].aabb;
        let (min_sx, min_sy, min_sz) = (
            section_coord(q.min.x - 2.0),
            section_coord(q.min.y - 4.0),
            section_coord(q.min.z - 2.0),
        );
        let (max_sx, max_sy, max_sz) = (
            section_coord(q.max.x + 2.0),
            section_coord(q.max.y),
            section_coord(q.max.z + 2.0),
        );
        let mut hits: Vec<(i32, u64, usize)> = (0..entities.len())
            .filter(|&j| j != i)
            .filter_map(|j| {
                let p = entities[j].position;
                let (sx, sy, sz) = (section_coord(p.x), section_coord(p.y), section_coord(p.z));
                let in_box = sx >= min_sx && sx <= max_sx && sy >= min_sy
                    && sy <= max_sy && sz >= min_sz && sz <= max_sz;
                (in_box
                    && q.intersects(entities[j].aabb)
                    && pushable_by(&entities[i], &entities[j]))
                .then(|| (sx, mojang_section_zy_key(sy, sz), j))
            })
            .collect();
        hits.sort_unstable();
        hits
    }

    /// `query_pushable` takes `&self`, so a built index is a read-only fact: the list a mover gets
    /// cannot depend on which mover asked first. Descending order, one index, against the
    /// literal O(N^2) scan — and the scene carries a wide mover and an oversized candidate, so
    /// both non-CSR routes are read twice each.
    #[test]
    fn one_index_serves_every_mover_in_any_order() {
        let mut scene = Vec::new();
        for i in 0..48 {
            let (x, z) = if i < 16 {
                ((i % 4) as f64 * 0.3 - 0.45, (i / 4) as f64 * 0.3 - 0.45)
            } else {
                ((i * 7 % 23) as f64 - 11.5, (i * 5 % 19) as f64 - 9.5)
            };
            let pos = Vec3::new(x, (i % 3) as f64, z);
            scene.push(match i % 11 {
                0 => ContactEntity::boat(pos, Vec3::new(0.1, 0.0, -0.1)),
                3 => ContactEntity::shulker(pos),
                _ => ContactEntity::player(pos, Vec3::default()),
            });
        }
        // A mover 8 blocks wide (no bucket of its own) and one box every mover is inside.
        scene.push(ContactEntity {
            aabb: Aabb::new(-4.0, 0.0, -4.0, 4.0, 2.0, 4.0),
            ..ContactEntity::player(Vec3::new(0.5, 0.0, 0.5), Vec3::default())
        });
        scene.push(ContactEntity {
            aabb: Aabb::new(-20.0, 0.0, -20.0, 20.0, 4.0, 20.0),
            ..ContactEntity::player(Vec3::new(0.0, 0.0, 0.0), Vec3::default())
        });

        let mut index = SpatialCrowdIndex::new();
        index.rebuild(&scene);
        let mut forward = Vec::new();
        for i in 0..scene.len() {
            let mut out = Vec::new();
            index.query_pushable(&scene, i, &mut out);
            let expected: Vec<usize> = mojang_hits(&scene, i).iter().map(|&(.., j)| j).collect();
            assert_eq!(out, expected, "mover {i}");
            forward.push(out);
        }
        for i in (0..scene.len()).rev() {
            let mut out = Vec::new();
            index.query_pushable(&scene, i, &mut out);
            assert_eq!(out, forward[i], "mover {i} asked last");
        }
        assert!(forward.iter().flatten().count() > 200, "scene should be crowded");
    }

    /// A box a broad phase cannot bin is in no bucket, and `Aabb::is_nonempty_finite` is the gate.
    /// Two inputs, two different reasons the literal scan agrees or does not:
    ///
    /// - a **non-finite** box: the index drops it, and the scan drops it too, because a NaN box
    ///   intersects nothing. Both lists are empty, by different routes. This is the case the gate
    ///   exists for — without it `section_coord(NaN)` is a lie.
    /// - a **zero-volume** box (empty on an axis, finite): here the two genuinely disagree. The
    ///   scan keeps it — `Aabb::intersects` is a strict interval overlap, so a zero-volume box
    ///   inside a mover *does* intersect it — while `rebuild` refuses to bin it, so the index is
    ///   one neighbour short. No vanilla entity has a zero-volume AABB (`EntityDimensions` widths
    ///   are positive), so no row can decide which is the law. Recorded so the choice is not
    ///   silent; changing either side must change this test.
    #[test]
    fn boxes_a_broad_phase_cannot_bin_are_in_no_bucket() {
        let mut base: Vec<ContactEntity> = (0..12)
            .map(|i| {
                ContactEntity::player(
                    Vec3::new((i % 4) as f64 * 0.5 - 0.75, 0.0, (i / 4) as f64 * 0.5),
                    Vec3::default(),
                )
            })
            .collect();
        let point = ContactEntity {
            aabb: Aabb::new(0.25, 1.0, 0.25, 0.25, 1.0, 0.25),
            ..ContactEntity::player(Vec3::new(0.25, 1.0, 0.25), Vec3::default())
        };
        let nan = ContactEntity {
            aabb: Aabb::ordered(f64::NAN, 0.0, 0.0, 1.0, 2.0, 1.0),
            ..ContactEntity::player(Vec3::new(0.5, 0.0, 0.5), Vec3::default())
        };
        base.push(point);
        base.push(nan);
        // Wider than a 2x2-cell span, so it takes the oversized route instead of a bucket.
        base.push(ContactEntity {
            aabb: Aabb::new(-3.0, 0.0, -3.0, 3.0, 2.0, 3.0),
            ..ContactEntity::player(Vec3::new(0.0, 0.0, 0.0), Vec3::default())
        });

        let mut index = SpatialCrowdIndex::new();
        index.rebuild(&base);
        let mut out = Vec::new();
        for i in 0..base.len() {
            index.query_pushable(&base, i, &mut out);
            assert!(!out.contains(&12) && !out.contains(&13), "mover {i} reached an unbinnable box");
        }

        // The scan agrees on the NaN box and disagrees on the zero-volume one.
        let mut reference = Vec::new();
        for i in 0..12 {
            reference.extend(mojang_hits(&base, i).iter().map(|&(.., j)| j));
        }
        assert!(!reference.contains(&13), "a NaN box intersects nothing");
        assert!(reference.contains(&12), "a zero-volume box inside a mover does intersect it");
        against_mojang(base[..12].to_vec());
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
            let hits = mojang_hits(&expected, i);
            if hits.is_empty() {
                continue;
            }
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
        index.step_crowd_push(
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

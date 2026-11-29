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
    match entity.kind {
        ContactKind::Living | ContactKind::Shulker | ContactKind::HappyGhast { .. } => {
            entity.pushable && entity.alive && !entity.spectator && !entity.on_climbable
        }
        ContactKind::Boat | ContactKind::Minecart | ContactKind::Other => entity.pushable,
    }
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
    match receiver.kind {
        // Shulker.push @0: bare return.
        ContactKind::Shulker => {}
        ContactKind::Boat => {
            if boat_push_gate(receiver, pusher) {
                push_pair(receiver, pusher, same_vehicle);
            }
        }
        // LivingEntity.push @0-12: sleeping bodies absorb no push.
        ContactKind::Living | ContactKind::HappyGhast { .. } => {
            if !receiver.sleeping {
                push_pair(receiver, pusher, same_vehicle);
            }
        }
        ContactKind::Minecart | ContactKind::Other => {
            push_pair(receiver, pusher, same_vehicle);
        }
    }
}

/// `Entity.canBeCollidedWith(Entity)`: solid entity colliders in 26.2 are strictly
/// `AbstractBoat` (true), `Shulker` (`isAlive`), and `HappyGhast` (grown and alive).
/// Minecarts are NOT solid.
#[inline]
pub const fn can_be_collided_with(entity: &ContactEntity) -> bool {
    match entity.kind {
        ContactKind::Boat => true,
        ContactKind::Shulker => entity.alive,
        ContactKind::HappyGhast { baby } => entity.alive && !baby,
        ContactKind::Living | ContactKind::Minecart | ContactKind::Other => false,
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
    entity_sections: Vec<(i32, i32, i32, u64)>,
    entity_buckets: Vec<[u32; 4]>,
    entity_bucket_lens: Vec<u8>,
    large_entities: Vec<usize>,
    hit_scratch: Vec<(i32, u64, usize)>,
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
            hit_scratch: Vec::with_capacity(64),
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
            self.entity_sections
                .push((sx, sy, sz, mojang_section_zy_key(sy, sz)));

            let b = e.aabb;
            if !(b.min.x < b.max.x && b.min.y < b.max.y && b.min.z < b.max.z)
                || !b.min.x.is_finite()
                || !b.max.x.is_finite()
                || !b.min.y.is_finite()
                || !b.max.y.is_finite()
                || !b.min.z.is_finite()
                || !b.max.z.is_finite()
            {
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
    /// (zero inflate) and returns entity indices in exact Mojang `EntitySectionStorage` order.
    pub fn query_pushable(
        &mut self,
        entities: &[ContactEntity],
        mover_idx: usize,
        out: &mut Vec<usize>,
    ) {
        out.clear();
        let mover = &entities[mover_idx];
        let q = mover.aabb;
        if !(q.min.x < q.max.x && q.min.y < q.max.y && q.min.z < q.max.z)
            || !q.min.x.is_finite()
            || !q.max.x.is_finite()
            || !q.min.y.is_finite()
            || !q.max.y.is_finite()
            || !q.min.z.is_finite()
            || !q.max.z.is_finite()
        {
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

        self.hit_scratch.clear();
        // One candidate scan, three routes into it: the mover's own dense cell buckets, a
        // per-cell probe when the mover spans more than one 2x2 cell (its bucket list is then
        // empty, so only the probe reaches its neighbours), and the oversized entities held
        // outside the CSR grid. `(sx, zy, j)` is a total order, so the sort below is exact.
        let scan = |hit: &mut Vec<(i32, u64, usize)>, ids: &[usize]| {
            for &j in ids {
                if j == mover_idx {
                    continue;
                }
                let (sx, sy, sz, zy) = self.entity_sections[j];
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
                    hit.push((sx, zy, j));
                }
            }
        };
        let span = |bucket: usize| self.offsets[bucket] as usize..self.offsets[bucket + 1] as usize;
        let blen = self.entity_bucket_lens[mover_idx] as usize;
        if blen > 0 {
            for k in 0..blen {
                let bucket = self.entity_buckets[mover_idx][k] as usize;
                scan(&mut self.hit_scratch, &self.entries[span(bucket)]);
            }
        } else {
            // Mover exceeded 2x2 cell span: probe cells across mover's XZ span.
            let (min_cx, max_cx) = (math::floor(q.min.x) >> 1, math::floor(q.max.x) >> 1);
            let (min_cz, max_cz) = (math::floor(q.min.z) >> 1, math::floor(q.max.z) >> 1);
            for cx in min_cx..=max_cx {
                for cz in min_cz..=max_cz {
                    if let Some(bucket) = self.lookup_bucket(cx, cz) {
                        scan(&mut self.hit_scratch, &self.entries[span(bucket)]);
                    }
                }
            }
        }
        // Oversized entities are in no bucket, so they are candidates for every mover.
        scan(&mut self.hit_scratch, &self.large_entities);

        self.hit_scratch.sort_unstable();
        let mut prev = usize::MAX;
        for &(.., j) in &self.hit_scratch {
            if j != prev {
                out.push(j);
                prev = j;
            }
        }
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
            if !entities[i].alive
                || entities[i].spectator
                || !matches!(
                    entities[i].kind,
                    ContactKind::Living | ContactKind::Shulker | ContactKind::HappyGhast { .. }
                )
            {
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

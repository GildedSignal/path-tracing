//! Mojang 26.2 entity pushing (`Entity.push`, `LivingEntity.pushEntities`, `EntitySelector.pushableBy`,
//! `AbstractBoat.push`, `Shulker`, `HappyGhast`), entity cramming, solid entity colliders, and an O(N)
//! bit-exact `SpatialCrowdIndex` matching `EntitySectionStorage.forEachAccessibleNonEmptySection` order.
//!
//! It also holds the contact **surface** the level adds to a cell: the snow a cell takes from above,
//! farmland's tick and its landing, the sponge's search and the wet sponge's dry, and the environment
//! attributes a dimension carries for the bed, the anchor and the sponge (`DimensionSurface`). A cell's
//! own body answers stay one row elsewhere: `climb::Surface` (`models.tsv`), `core::fall_on`, and
//! `world::ContactDamage`.
//!
//! Ported from `lab/results/local-20261118-1812-1-0-port-entity-push-and-crowd-loop`,
//! `local-20261115-1337-1-0-port-ordered-push-query`, `-1340-1-0-port-push-order-noncommuting` and
//! `-1302-1-0-port-push-threshold`, and the blocks dossier's §3.4 (snow, farmland, sponge), §3.5 (bed,
//! respawn anchor) and §3.13 (the entity-interaction surfaces), read again from `server-26.2.jar`.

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

/// Virtual override dispatch class for `push`, `isPushable` and `canBeCollidedWith`, with the jar's
/// complete declaration lists (`ScanOverriders`, `server-26.2.jar`): `canBeCollidedWith` — `Entity`
/// (false), `HappyGhast`, `Shulker`, `AbstractBoat`; `canCollideWith` — `Entity`, `AbstractWindCharge`,
/// `AbstractBoat`, `AbstractMinecart`; `push` — `Entity`, `LivingEntity`, `Shulker`, `AbstractCubeMob`,
/// `AbstractBoat`, `AbstractMinecart`; `isPushable` — `Entity` (false), `LivingEntity`, `Bat`,
/// `AbstractHorse`, `Parrot`, `ArmorStand`, `Creaking`, `Warden`, `AbstractBoat`, `AbstractMinecart`.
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

/// `Entity.canBeCollidedWith`: what the kind answers when asked whether it stops a body. Only a boat is
/// unconditionally solid; a shulker and a grown happy ghast are solid while alive.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SolidRule { Never, WhileAlive, WhileGrown, Always }

/// `push(Entity)`'s gate, before the pair law runs: a shulker never moves, a boat is Y-gated, a living
/// body absorbs nothing while sleeping, everything else pushes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PushRule { Always, BoatYGate, UnlessSleeping, Never }

/// One row per distinct behaviour — the facts the override classes decided, as data: `live` (the only
/// kinds whose `isPushable` reads the life flags), `crowd` (the only kinds that run `pushEntities` as a
/// mover), `solid` and `push`. The class tree is this table; the `match`es it replaced were the same
/// six-way partition written three more times.
///
/// `live` and `crowd` coincide on every row here and are still two columns: one is `isPushable`'s gate
/// (a property of the body), the other `pushEntities` running (a property of `aiStep`), and the jar
/// splits them across two declarations, so a kind can join one without the other.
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

/// Five rows for six kinds. The jar declares `AbstractMinecart` as overriding `push` and `isPushable`
/// and `canCollideWith` relative to `Entity`; on the three columns this table carries the two land on
/// the same value, so they are *one row*, not two rows that happen to match. The one fact that does
/// separate them, `canCollideWith`, is implemented nowhere in this law — no function, no column and no
/// witness — so it cannot be the reason to keep a second row. Adding it later is one column and one row.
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
    /// The one construction the three kinds share: where the body is, how fast it is going, the box its
    /// kind has, and the kind. Every other field is `Default`'s.
    fn of(position: Vec3, velocity: Vec3, aabb: Aabb, kind: ContactKind) -> Self {
        Self { position, velocity, aabb, kind, ..Self::default() }
    }

    /// Constructs a standing living player entity (`0.6 x 1.8 x 0.6` AABB).
    pub fn player(position: Vec3, velocity: Vec3) -> Self {
        Self::of(position, velocity, Aabb::player(position, 1.8), ContactKind::Living)
    }

    /// Constructs a standard `AbstractBoat` (`1.375 x 0.5625 x 1.375` AABB).
    pub fn boat(position: Vec3, velocity: Vec3) -> Self {
        Self::of(position, velocity, crate::boat::boat_aabb(position), ContactKind::Boat)
    }

    /// Constructs an alive `Shulker` (`1.0 x 1.0 x 1.0` AABB).
    pub fn shulker(position: Vec3) -> Self {
        Self::of(position, Vec3::default(), Aabb::from_bottom(position, 1.0, 1.0), ContactKind::Shulker)
    }
}

/// Applies the base `Entity.push(Entity)` pair law (`0..169`) in `this`/`other` order.
/// Immediately mutates `velocity` per pair (vanilla is non-commutative when `v0 != 0`).
pub fn push_pair(this: &mut ContactEntity, other: &mut ContactEntity, same_vehicle: bool) {
    if same_vehicle || other.no_physics || this.no_physics {
        return;
    }
    let (mut x, mut z) = (other.position.x - this.position.x, other.position.z - this.position.z);
    // `Mth.absMax` is `Math.max(Math.abs(x), Math.abs(z))`, NaN when either is; the threshold is
    // non-strict, so it fires at `absMax >= (double) 0.01f`.
    let (ax, az) = (x.abs(), z.abs());
    let distance = if ax.is_nan() || az.is_nan() { f64::NAN } else { ax.max(az) };
    if distance < 0.01_f32 as f64 {
        return;
    }
    let distance = distance.sqrt();
    // The jar's `Math.min(1.0 / distance, 1.0)` written as its branch, which keeps a NaN.
    let mut scale = 1.0 / distance;
    if scale > 1.0 {
        scale = 1.0;
    }
    x = x / distance * scale * 0.05_f32 as f64;
    z = z / distance * scale * 0.05_f32 as f64;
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

/// `Team.CollisionRule.canCollide` as one row per rule: `Always` asks nothing of the alliance,
/// `Never` refuses, `PushOwnTeam` needs the two bodies on one team and `PushOtherTeams` needs them
/// apart. A pair passes `pushableBy` only where both sides' rules do.
#[inline]
fn rule_allows(rule: TeamCollisionRule, allied: bool) -> bool {
    match rule {
        TeamCollisionRule::Always => true,
        TeamCollisionRule::Never => false,
        TeamCollisionRule::PushOwnTeam => allied,
        TeamCollisionRule::PushOtherTeams => !allied,
    }
}

/// `EntitySelector.pushableBy(source)` (@0-47) + `lambda$pushableBy$0` (@0-141).
#[inline]
pub fn pushable_by(source: &ContactEntity, candidate: &ContactEntity) -> bool {
    if candidate.spectator || !is_pushable(candidate) {
        return false;
    }
    // One team is the same non-null team id on both bodies: `Entity.getTeam()` is null until
    // joined, and two null teams are not a team.
    let allied = source.team_id.is_some() && source.team_id == candidate.team_id;
    rule_allows(source.team_rule, allied) && rule_allows(candidate.team_rule, allied)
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

/// `LivingEntity.doPush(Entity) @0-5`: invokes `receiver.push(pusher)` where `receiver` is the neighbor
/// and `pusher` (`this`) is the entity running `pushEntities`. The row decides whether the pair law runs
/// at all: a shulker's `push @0` is a bare return, a boat gates on Y, and a sleeping living body absorbs
/// nothing.
#[inline]
pub fn do_push(receiver: &mut ContactEntity, pusher: &mut ContactEntity, same_vehicle: bool) {
    let pushes = match receiver.kind.row().push {
        PushRule::Never => false,
        PushRule::BoatYGate => boat_push_gate(receiver, pusher),
        PushRule::UnlessSleeping => !receiver.sleeping,
        PushRule::Always => true,
    };
    if pushes {
        push_pair(receiver, pusher, same_vehicle);
    }
}

/// `do_push` on two bodies of one slice: `Entity.push` needs two `&mut`, so the slice is split once,
/// at the later index, and the halves are handed over in the order the pair law asks.
#[inline]
fn push_two(entities: &mut [ContactEntity], receiver: usize, pusher: usize, same_vehicle: bool) {
    let (lo, hi) = (receiver.min(pusher), receiver.max(pusher));
    let (left, right) = entities.split_at_mut(hi);
    let (a, b) = (&mut left[lo], &mut right[0]);
    if receiver == lo { do_push(a, b, same_vehicle) } else { do_push(b, a, same_vehicle) }
}

/// `Entity.canBeCollidedWith(Entity)`: solid entity colliders in 26.2 are strictly `AbstractBoat`
/// (true), `Shulker` (`isAlive`) and `HappyGhast` (grown and alive). Minecarts are NOT solid.
#[inline]
pub const fn can_be_collided_with(entity: &ContactEntity) -> bool {
    match entity.kind.row().solid {
        SolidRule::Never => false,
        SolidRule::Always => true,
        SolidRule::WhileAlive => entity.alive,
        SolidRule::WhileGrown => entity.alive && !entity.kind.is_baby(),
    }
}

/// `LivingEntity.pushEntities @141-156`, the one cramming gate: fires only when the rule is on, the
/// neighbour list reaches the cap, the 1-in-4 roll comes up zero, and enough neighbours are standing. The
/// roll and the count arrive as thunks, read only once the earlier gates pass — a roll drawn early moves
/// every later draw.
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
/// `neighbors` must be collected on the mover's **plain** bounding box (no inflate) via `pushable_by`, in
/// vanilla section order, and committed in order. `Some(6.0f32)` is the cramming damage, read before the
/// push loop; the roll is drawn only when the box is at the cap, as the jar's `&&` draws it.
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

/// Slots reserved per body: a box spans at most `2 x 2` of the 2x2-block XZ cells. `NO_SLOT` is an
/// empty bucket head or a slot in no bucket, and `spans`' `OVERSIZED` says the body is on the oversized
/// list and holds no bucket slot at all.
const SLOTS: usize = 4;
const NO_SLOT: u32 = u32::MAX;
const OVERSIZED: u8 = u8::MAX;

/// The widened section box a candidate must sit in, computed once per query: three bounds on each axis,
/// so a body's section is held or not by one comparison per axis.
struct Frame {
    min: [i32; 3],
    max: [i32; 3],
}

impl Frame {
    /// Exact `EntitySectionStorage.forEachAccessibleNonEmptySection` asymmetric widening:
    /// `(-2.0, -4.0, -2.0, +2.0, +0.0, +2.0)` on the section lookup, while intersecting the
    /// *plain* box.
    fn widen(q: Aabb) -> Self {
        Self {
            min: [section_coord(q.min.x - 2.0), section_coord(q.min.y - 4.0), section_coord(q.min.z - 2.0)],
            max: [section_coord(q.max.x + 2.0), section_coord(q.max.y), section_coord(q.max.z + 2.0)],
        }
    }

    /// Whether a body in section `s` (`x`, `y`, `z`) is inside the widened box, bounds included.
    #[inline]
    fn holds(&self, s: [i32; 3]) -> bool {
        (0..3).all(|axis| self.min[axis] <= s[axis] && s[axis] <= self.max[axis])
    }
}

/// `SectionPos.posToSectionCoord` on a position, as the `x`, `y`, `z` section `sections` holds.
#[inline]
fn section_of(p: Vec3) -> [i32; 3] {
    [section_coord(p.x), section_coord(p.y), section_coord(p.z)]
}

/// The 2x2-block XZ cells a box overlaps, as inclusive ranges on each axis.
#[inline]
fn cell_span(b: Aabb) -> ((i32, i32), (i32, i32)) {
    (
        (math::floor(b.min.x) >> 1, math::floor(b.max.x) >> 1),
        (math::floor(b.min.z) >> 1, math::floor(b.max.z) >> 1),
    )
}

/// The cells `cell_span` names, `cx` then `cz` ascending: the one listing of a box's cells, read by
/// `bin` where it writes them and by the query's probe where it looks them up.
#[inline]
fn cells(b: Aabb) -> impl Iterator<Item = (i32, i32)> {
    let ((min_cx, max_cx), (min_cz, max_cz)) = cell_span(b);
    (min_cx..=max_cx).flat_map(move |cx| (min_cz..=max_cz).map(move |cz| (cx, cz)))
}

/// One query's fixed inputs: the body list, the mover and its plain box, the widened frame a candidate must
/// sit in, and the list being filled.
struct Query<'a> {
    entities: &'a [ContactEntity],
    mover_idx: usize,
    mover: &'a ContactEntity,
    q: Aabb,
    frame: Frame,
    out: &'a mut Vec<usize>,
}

/// O(N) spatial index for crowd pushes, **relocatable one body at a time**.
///
/// A body is binned in the 2x2-block XZ cells its box overlaps, up to `SLOTS` of them; a wider box is held
/// on one `large_entities` list instead, and a box a broad phase cannot bin at all is held nowhere. Every
/// bucket is an intrusive doubly-linked list of slots, `slot = body * SLOTS + k`, so one body's cells come
/// out and go back in O(1). `relocate` is `unlink` + `bin`, and `bin` is the function `rebuild` calls: a
/// relocated index and a rebuilt one are *the same code*, which is what makes a tick O(N) — vanilla
/// interleaves `travel` and `pushEntities` per body, so rebuilding per mover is O(N) work N times.
///
/// Neighbours come out of `query_pushable` in exact Mojang `EntitySectionStorage` order (`sx` ascending
/// signed, then the masked `(sz, sy)` key, then the body's index), applied by the sort at the end of the
/// query, so a bucket's internal order never matters and re-binning may append anywhere in a list.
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
        Self {
            table_keys: Vec::new(), table_vals: Vec::new(), table_gen: Vec::new(),
            generation: 1,
            heads: Vec::new(),
            next: Vec::new(),
            prev: Vec::new(),
            slot_bucket: Vec::new(),
            sections: Vec::new(),
            spans: Vec::new(),
            large_entities: Vec::new(),
            neighbor_scratch: Vec::new(),
        }
    }

    #[inline]
    fn pack_cell(cx: i32, cz: i32) -> u64 {
        ((cx as u32 as u64) << 32) | (cz as u32 as u64)
    }

    fn ensure_table_capacity(&mut self, needed_buckets: usize) {
        if needed_buckets == 0 || needed_buckets * 2 <= self.table_keys.len() {
            return;
        }
        let new_cap = (self.table_keys.len() * 2).max(needed_buckets * 4).max(64).next_power_of_two();
        self.table_keys.resize(new_cap, 0); self.table_vals.resize(new_cap, NO_SLOT); self.table_gen.resize(new_cap, 0);
    }

    /// Re-probes every live bucket into a table twice as large. The live set is this generation's, so it
    /// must be copied — unlike `ensure_table_capacity`, which may drop the old table only because `rebuild`
    /// bumps the generation first and every old slot is already dead.
    fn grow_table(&mut self) {
        let new_cap = (self.table_keys.len() * 2).max(64).next_power_of_two();
        let (mut new_keys, mut new_vals, mut new_gen) = (vec![0u64; new_cap], vec![NO_SLOT; new_cap], vec![0u32; new_cap]);
        let mask = new_cap - 1;
        let epoch = self.generation;
        for idx in 0..self.table_keys.len() {
            if self.table_gen[idx] == epoch {
                let (k, v) = (self.table_keys[idx], self.table_vals[idx]);
                let mut at = hash_key(k) & mask;
                while new_gen[at] == epoch {
                    at = (at + 1) & mask;
                }
                new_keys[at] = k;
                new_vals[at] = v;
                new_gen[at] = epoch;
            }
        }
        (self.table_keys, self.table_vals, self.table_gen) = (new_keys, new_vals, new_gen);
    }

    /// The table position a cell's key sits at in this generation, or the first free position it would take:
    /// the one probe rule, linear over a power-of-two mask, shared by the create and the lookup.
    #[inline]
    fn probe(&self, key: u64) -> usize {
        let mask = self.table_keys.len() - 1;
        let mut at = hash_key(key) & mask;
        while self.table_gen[at] == self.generation && self.table_keys[at] != key {
            at = (at + 1) & mask;
        }
        at
    }

    /// The bucket for a cell, created with an empty list when the cell is new.
    #[inline]
    fn bucket(&mut self, cx: i32, cz: i32) -> u32 {
        if self.heads.len() * 2 >= self.table_keys.len() {
            self.grow_table();
        }
        let key = Self::pack_cell(cx, cz);
        let at = self.probe(key);
        if self.table_gen[at] == self.generation {
            return self.table_vals[at];
        }
        let id = self.heads.len() as u32;
        self.table_gen[at] = self.generation; self.table_keys[at] = key; self.table_vals[at] = id;
        self.heads.push(NO_SLOT);
        id
    }

    #[inline]
    fn lookup_bucket(&self, cx: i32, cz: i32) -> Option<u32> {
        if self.table_keys.is_empty() { return None; }
        let at = self.probe(Self::pack_cell(cx, cz));
        (self.table_gen[at] == self.generation).then(|| self.table_vals[at])
    }

    /// Bins every body. One `O(N)` pass.
    pub fn rebuild(&mut self, entities: &[ContactEntity]) {
        // One generation per rebuild: every entry of the old one is dead without a clear, and a wrap
        // starts the table over.
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 { self.table_gen.fill(0); self.generation = 1; }
        self.heads.clear();
        self.large_entities.clear();
        self.ensure_table_capacity(entities.len() * 2);
        self.size_rows(entities.len());
        for i in 0..entities.len() {
            self.bin(entities, i);
        }
    }

    /// Sizes the five per-body records to `n` bodies (`SLOTS` slot records each). One place, so `rebuild`
    /// (which starts over) and `relocate` (which grows by one) cannot size them apart.
    fn size_rows(&mut self, n: usize) {
        let slots = n * SLOTS;
        self.sections.resize(n, [0; 3]);
        self.spans.resize(n, 0);
        self.next.resize(slots, NO_SLOT);
        self.prev.resize(slots, NO_SLOT);
        self.slot_bucket.resize(slots, NO_SLOT);
    }

    /// Moves body `i` to where its position and box now put it, in O(1): one edit for a move and for a
    /// spawn, because the index does not know *why* a body changed, only that what it recorded is stale. A
    /// body that appeared arrives with `i` past the old length and the arrays grow; a body that moved keeps
    /// its slots and is re-binned. Call it once per body whose box or position changed, before any mover
    /// queries — `push_pair` writes velocity only, so a push needs none.
    pub fn relocate(&mut self, entities: &[ContactEntity], i: usize) {
        if i >= self.spans.len() {
            self.size_rows(i + 1);
        }
        self.unlink(i);
        self.bin(entities, i);
    }

    /// Puts body `i` in the buckets its box overlaps, or on the oversized list, or nowhere. The
    /// one place that decides where a body lives, so `rebuild` and `relocate` cannot drift.
    fn bin(&mut self, entities: &[ContactEntity], i: usize) {
        let e = &entities[i];
        self.sections[i] = section_of(e.position);
        let b = e.aabb;
        if !b.is_nonempty_finite() {
            return;
        }
        let ((min_cx, max_cx), (min_cz, max_cz)) = cell_span(b);
        // A non-empty finite box always spans at least one cell on each axis.
        let spanned = (max_cx as i64 - min_cx as i64 + 1) * (max_cz as i64 - min_cz as i64 + 1);
        if spanned > SLOTS as i64 {
            self.spans[i] = OVERSIZED;
            self.large_entities.push(i);
            return;
        }
        for (k, (cx, cz)) in cells(b).enumerate() {
            let bucket = self.bucket(cx, cz);
            self.link(i, k, bucket);
        }
        self.spans[i] = spanned as u8;
    }

    #[inline]
    fn link(&mut self, i: usize, k: usize, bucket: u32) {
        let slot = (i * SLOTS + k) as u32;
        let head = self.heads[bucket as usize];
        self.slot_bucket[slot as usize] = bucket; self.next[slot as usize] = head; self.prev[slot as usize] = NO_SLOT;
        if head != NO_SLOT { self.prev[head as usize] = slot; }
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
            if p != NO_SLOT { self.next[p as usize] = q; } else { self.heads[bucket as usize] = q; }
            if q != NO_SLOT { self.prev[q as usize] = p; }
            self.slot_bucket[slot as usize] = NO_SLOT; self.next[slot as usize] = NO_SLOT; self.prev[slot as usize] = NO_SLOT;
        }
    }

    /// The one filter the routes feed: the widened section box, then the plain box, then `pushableBy`. The
    /// order key is applied once, afterwards, over the whole list.
    #[inline]
    fn consider(&self, query: &mut Query, j: usize) {
        if j == query.mover_idx || !query.frame.holds(self.sections[j]) {
            return;
        }
        let cand = &query.entities[j];
        if query.q.intersects(cand.aabb) && pushable_by(query.mover, cand) {
            query.out.push(j);
        }
    }

    #[inline]
    fn scan_bucket(&self, query: &mut Query, bucket: u32) {
        let mut slot = self.heads[bucket as usize];
        while slot != NO_SLOT {
            self.consider(query, (slot as usize) / SLOTS);
            slot = self.next[slot as usize];
        }
    }

    /// Queries pushable neighbors for `entities[mover_idx]` on its plain box (zero inflate) and writes body
    /// indices into `out` in exact Mojang `EntitySectionStorage` order.
    ///
    /// Takes `&self`: a built index is a read-only fact about where the bodies are, so one index serves every
    /// mover — the movers can be queried in any order, or at the same time.
    pub fn query_pushable(&self, entities: &[ContactEntity], mover_idx: usize, out: &mut Vec<usize>) {
        out.clear();
        let mover = &entities[mover_idx];
        let q = mover.aabb;
        if !q.is_nonempty_finite() {
            return;
        }
        let mut query = Query { entities, mover_idx, mover, q, frame: Frame::widen(q), out: &mut *out };

        // Buckets are assigned by box, so a candidate that intersects the mover always shares a
        // 2x2-block cell with it: the cells the mover's own box spans are the complete route,
        // whether that is one bucket, four, or — a box too wide to bin — none.
        for (cx, cz) in cells(q) {
            if let Some(bucket) = self.lookup_bucket(cx, cz) {
                self.scan_bucket(&mut query, bucket);
            }
        }
        // Oversized bodies are in no bucket, so they are candidates for every mover. Dropping this
        // route returns a *silently short* list, never a wrong velocity.
        for &j in &self.large_entities {
            self.consider(&mut query, j);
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

    /// One step of the crowd, on an index the caller has kept current. This does **not** re-derive the
    /// index from the positions: `relocate` is the one edit per move or spawn, so a step is one query per
    /// mover and nothing else.
    pub fn push_step(
        &mut self,
        entities: &mut [ContactEntity],
        max_entity_cramming: i32,
        same_vehicle: impl Fn(usize, usize) -> bool,
        mut random_next_int_4: impl FnMut(usize) -> i32,
        mut on_cram: impl FnMut(usize, f32),
    ) {
        let mut neighbors = std::mem::take(&mut self.neighbor_scratch);

        for i in 0..entities.len() {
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
                push_two(entities, j, i, sv);
            }
        }

        self.neighbor_scratch = neighbors;
    }
}

// ============================================================================
// 2. The contact surface: what a cell does to a body on it, landing on it, or inside it
// ============================================================================

// A cell's *body* answers are already one row: `climb::Surface` reads `models.tsv` (friction, the speed
// and jump factors, the cell a body is held in), `core::fall_on` prices the landing, and
// `world::ContactDamage`'s row prices the hurt. What is missing is the part of the surface that belongs to
// the **level**: the property a cell takes from above (snow), the tick and the landing that turn farmland
// to dirt, the sponge's search, the wet sponge's dry, and the three environment attributes a dimension
// carries for them and for the bed and the anchor. Each row returns the edits the jar makes (`CellEvent`),
// so the caller plays them and the law never draws a random or touches a world it was not handed. The
// sounds (`SPONGE_ABSORB`, `WET_SPONGE_DRIES`) and `Level.levelEvent(2009)` are unmodelled columns:
// `CellEvent`'s sound carrier is the bucket's.

/// `SnowyBlock.isSnowySetting(BlockState)` (`@0-7`): one tag test, `state.is(BlockTags.SNOW)` —
/// the jar's `snow` tag, read off the generated `block_tags.tsv`.
#[inline]
pub fn is_snowy_setting(above: StateId) -> bool {
    crate::basis::cell::in_block_tag("snow", above.block().name())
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

/// `FarmlandBlock.shouldMaintainFarmland` (`@0-16`): the cell above is in `#maintains_farmland`,
/// read off the generated `block_tags.tsv` — the tag's own `#minecraft:fence_gates` reference is
/// flattened into its rows, which is the suffix match this check used to spell.
#[inline]
pub fn should_maintain_farmland(above: StateId) -> bool {
    crate::basis::cell::in_block_tag("maintains_farmland", above.block().name())
}

/// `FluidTags.WATER` on a cell (`FluidState.is(FluidTags.WATER)`): a water cell or a waterlogged
/// one, whose fluid state is a water source. The law's one fluid reader answers both.
#[inline]
pub fn holds_water(cell: StateId) -> bool {
    matches!(cell.fluid_info(false), Some((FlowKind::Water, _)))
}

/// `FarmlandBlock.randomTick` (`@0-113`): `wet` is `isNearWater(level, pos) || level.isRainingAt(pos.above())`.
/// A wet tick sets the moisture to 7, a dry one takes one off, and a dry cell at zero becomes dirt unless
/// something above holds it. The moisture writes use flags 2 (no neighbour update); the dirt is
/// `turn_to_dirt`'s.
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

/// `FarmlandBlock.isNearWater` (`@0-66`): any `#minecraft:water` fluid in the closed box `(-4,0,-4)..(4,1,4)`.
pub fn farmland_is_near_water(world: &impl WorldMut, pos: BlockPos) -> bool {
    (pos[1]..=pos[1] + 1).any(|y| (-4..=4).any(|dz| (-4..=4).any(|dx| holds_water(world.cell([pos[0] + dx, y, pos[2] + dz])))))
}

/// `FarmlandBlock.canSurvive` (`@0-33`): `!above.isSolid() || shouldMaintainFarmland(level, pos)`.
#[inline]
pub const fn farmland_can_survive(above_solid: bool, maintains: bool) -> bool {
    !above_solid || maintains
}

/// `FarmlandBlock.updateShape` (`@0-45`): a lost support on the UP face schedules the cell's own tick one
/// tick later, and the parent's answer stands either way.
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

/// `FarmlandBlock.fallOn` (`@0-111`): the one draw and the four gates behind it — the server, a fall deeper
/// than half a block, a living body (a player, or a mob with `MOB_GRIEFING`), and a body whose
/// `width² · height` passes `0.512f`. `roll` is `level.getRandom().nextFloat()`, read once and only on the
/// server, so it arrives as a thunk; the comparison widens the draw to a double, as `f2d` does.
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

/// `FarmlandBlock.turnToDirt` (`@0-36`): the dirt, written with `setBlockAndUpdate` (`3`). The entity push
/// (`pushEntitiesUp`) is the caller's: the cell model holds no bodies.
#[inline]
pub fn turn_to_dirt(pos: BlockPos) -> CellEvent {
    CellEvent::SetBlock {
        pos,
        state: BlockId::of("dirt").default_state(),
        flags: update_flags::ALL,
    }
}

/// `SpongeBlock.MAX_DEPTH` = 6: the bound `removeWaterBreadthFirstSearch @0-17` passes as `maxDepth`.
pub const SPONGE_MAX_DEPTH: i32 = 6;
/// `SpongeBlock.MAX_COUNT` = 64: the water cells a sponge takes at most.
pub const SPONGE_MAX_COUNT: i32 = 64;
/// The traversal's node bound: `MAX_COUNT` plus the sponge itself, which the walk counts (`@0-20`).
pub const SPONGE_TRAVERSAL_MAX_COUNT: i32 = 65;

/// `BlockPos$TraversalNodeStatus`: the three answers a breadth-first status gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraversalStatus {
    Accept,
    Skip,
    Stop,
}

/// `BlockPos.breadthFirstTraversal(origin, maxDepth, maxCount, visitor, status)` (`@0-175`): the six
/// neighbours of `Direction.values()` order, a seen set keyed by the position, the count raised per accepted
/// node and returned once it reaches `max_count`, and a node at `max_depth` accepted but not expanded.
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

/// `SpongeBlock.tryAbsorbWater` (`@0-36`) + `removeWaterBreadthFirstSearch` (`@0-29`): the cells a sponge
/// takes, in traversal order, and then the sponge itself as a wet one (flags 2). `None` is a sponge with no
/// water beside it: the jar plays no sound and writes nothing. The status is
/// `lambda$removeWaterBreadthFirstSearch$1` (`@0-198`): the origin is accepted; anything not holding water
/// is skipped; a `BucketPickup` that gives a stack back is accepted with the pickup's own edits (flags 11,
/// or a waterlogged cell dried); a liquid cell the pickup refuses is flowing water and becomes air at flags 3.
///
/// The jar's remaining branch (`@108-193`: `kelp`, `kelp_plant`, `seagrass`, `tall_seagrass` dropped and
/// replaced by air) is unreachable: those four override `getFluidState` to water and the law's one fluid
/// reader (`StateId::fluid_info`) does not answer them, so the status skips them. A reader's debt, not the
/// sponge's.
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

/// `WetSpongeBlock.onPlace @42-69`: the sound's pitch, `(1.0f + nextFloat() * 0.2f) * 0.7f`, in f32.
#[inline]
pub fn wet_sponge_pitch(next_float: f32) -> f32 {
    (1.0f32 + next_float * 0.2f32) * 0.7f32
}

/// `WetSpongeBlock.onPlace` (`@0-72`) as one row: the sponge back, flags 3, and the pitch of the sound the
/// caller plays. The draw is read only where the gate holds, as the jar's `if` reads it; `levelEvent(2009)`
/// is the client's column and is not a `CellEvent`.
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

/// `dimension_types.tsv`, generated by `engine/world/tools/data_tables.pl` from the jar's
/// `data/minecraft/dimension_type/*.json`: one row per dimension type, sorted by id —
/// `id  can_set_spawn  can_sleep  destroy_on_use  respawn_anchor_works  water_evaporates`.
/// 26.2 states the bed rule's destroy bit as `explodes` and 26.3 renamed the key
/// `destroy_on_use`; the extractor folds the rename into the one column.
const DIMENSION_TYPES: &[u8] = include_bytes!(concat!(env!("PATHTRACING_DATA_DIR"), "/dimension_types.tsv"));

/// The first byte of the first data row: past the `#` header lines.
const fn first_row() -> usize {
    let mut at = 0;
    while at < DIMENSION_TYPES.len() && DIMENSION_TYPES[at] == b'#' {
        while at < DIMENSION_TYPES.len() && DIMENSION_TYPES[at] != b'\n' { at += 1; }
        at += 1;
    }
    at
}

/// Whether the id field of the row at `at` is exactly `want` (it ends at a tab).
const fn id_eq(at: usize, want: &[u8]) -> bool {
    let mut k = 0;
    loop {
        let b = DIMENSION_TYPES[at + k];
        if b == b'\t' { return k == want.len(); }
        if k == want.len() { return false; }
        if b != want[k] { return false; }
        k += 1;
    }
}

/// The start of the row whose id is `want` (the full id, `minecraft:` included). The table holds
/// four rows, so the scan is linear; a name with no row panics — the jar has no answer for an
/// unregistered dimension type.
const fn find(want: &[u8]) -> usize {
    let mut at = first_row();
    while at < DIMENSION_TYPES.len() {
        if id_eq(at, want) { return at; }
        while at < DIMENSION_TYPES.len() && DIMENSION_TYPES[at] != b'\n' { at += 1; }
        at += 1;
    }
    panic!("dimension_types.tsv has no row for that dimension")
}

/// The start of field `n` (0-based) of the row at `at`.
const fn field(mut at: usize, mut n: usize) -> usize {
    while n > 0 {
        assert!(DIMENSION_TYPES[at] != b'\n', "dimension_types.tsv: a row is shorter than its columns");
        if DIMENSION_TYPES[at] == b'\t' { n -= 1; }
        at += 1;
    }
    at
}

/// Whether the field at `at` is exactly `word` (it ends at a tab or the line's end).
const fn field_eq(at: usize, word: &[u8]) -> bool {
    let mut k = 0;
    loop {
        let b = DIMENSION_TYPES[at + k];
        if b == b'\t' || b == b'\n' || b == b'\r' { return k == word.len(); }
        if k == word.len() { return false; }
        if b != word[k] { return false; }
        k += 1;
    }
}

/// The `BedRule$Rule` a gate column states — `always`, `when_dark`, `never` — or `None` for `-`,
/// which means the whole `bed_rule` attribute is absent and the registry's default stands (the
/// codec requires both gates of a stated rule).
const fn gate(at: usize) -> Option<crate::player::death::BedRuleGate> {
    if field_eq(at, b"always") { Some(crate::player::death::BedRuleGate::Always) }
    else if field_eq(at, b"when_dark") { Some(crate::player::death::BedRuleGate::WhenDark) }
    else if field_eq(at, b"never") { Some(crate::player::death::BedRuleGate::Never) }
    else if field_eq(at, b"-") { None }
    else { panic!("dimension_types.tsv: unknown gate column") }
}

/// A boolean column: `true`, `false`, or `-` for the attribute's default, `false` (the codec's
/// default for the destroy bit, and the registry's for the two flags).
const fn flag(at: usize) -> bool {
    if field_eq(at, b"true") { true }
    else if field_eq(at, b"false") || field_eq(at, b"-") { false }
    else { panic!("dimension_types.tsv: unknown flag column") }
}

/// A level's environment attributes, the three the contact rules read. 26.2 moved most dimension game rules
/// into the level's attribute system (`Level.environmentAttributes()`); a dimension's
/// `data/minecraft/dimension_type/*.json` names the values, and an attribute the file omits keeps the
/// registry's default. The bed's rule (`BedBlock.useWithoutItem @154-174`), the anchor's licence
/// (`RespawnAnchorBlock.canSetSpawn @1-17`) and the wet sponge's dry (`WetSpongeBlock.onPlace @0-17`) read it.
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
    /// The surface the jar's `dimension_types.tsv` row for the full id `id` states, read at
    /// compile time off the generated table. A `-` gate column means the `bed_rule` attribute is
    /// absent and the registry's default (`BedRule.CAN_SLEEP_WHEN_DARK`) stands; a `-` destroy
    /// bit or flag means its default, `false`.
    pub const fn by_id(id: &str) -> Self {
        let at = find(id.as_bytes());
        let bed_rule = match (gate(field(at, 1)), gate(field(at, 2))) {
            (Some(can_set_spawn), Some(can_sleep)) => crate::player::death::BedRule {
                can_sleep,
                can_set_spawn,
                explodes: flag(field(at, 3)),
            },
            (None, None) => crate::player::death::BedRule::CAN_SLEEP_WHEN_DARK,
            _ => panic!("dimension_types.tsv: a half-stated bed_rule"),
        };
        Self {
            bed_rule,
            respawn_anchor_works: flag(field(at, 4)),
            water_evaporates: flag(field(at, 5)),
        }
    }

    /// `minecraft:overworld`, off its generated row.
    pub const OVERWORLD: Self = Self::by_id("minecraft:overworld");
    /// `minecraft:the_nether`, off its generated row.
    pub const NETHER: Self = Self::by_id("minecraft:the_nether");
    /// `minecraft:the_end`, off its generated row.
    pub const END: Self = Self::by_id("minecraft:the_end");
}

#[cfg(test)]
mod crowd_witness {
    use super::*;

    const IMPULSE: f64 = 0.05_f32 as f64; // bits 3fa99999a0000000

    /// A standing player at `x`, `y`, `z`: the player box, no velocity.
    fn body(x: f64, y: f64, z: f64) -> ContactEntity {
        ContactEntity::player(Vec3::new(x, y, z), Vec3::default())
    }

    /// The same body on the `y = 64` ground line the pair-law cases stand on.
    fn at(x: f64, z: f64) -> ContactEntity { body(x, 64.0, z) }

    /// The body of a kind, there.
    fn of(kind: ContactKind) -> ContactEntity { ContactEntity { kind, ..at(0.0, 0.0) } }

    fn boat() -> ContactEntity { ContactEntity::boat(Vec3::new(0.0, 64.0, 0.0), Vec3::default()) }

    /// A player whose box bottom sits at `min_y`, the field `AbstractBoat.push`'s gate reads.
    fn player(min_y: f64, x: f64) -> ContactEntity {
        let mut p = ContactEntity::player(Vec3::new(x, min_y, 0.0), Vec3::default());
        if !min_y.is_finite() { p.aabb.min.y = min_y; p.aabb.max.y = min_y; }
        p
    }

    /// A body's velocity by IEEE bits: the comparison every crowd case makes.
    fn bits(e: &ContactEntity) -> (u64, u64, u64) {
        (e.velocity.x.to_bits(), e.velocity.y.to_bits(), e.velocity.z.to_bits())
    }

    /// The `push` column of the contact table read through the pair law: a receiver at `x = 1` beside a
    /// pusher at `x = 0`, and whether the receiver took the impulse.
    fn moved(kind: ContactKind, sleeping: bool) -> bool {
        let mut receiver = ContactEntity { kind, sleeping, ..at(1.0, 0.0) };
        do_push(&mut receiver, &mut at(0.0, 0.0), false);
        receiver.velocity.x != 0.0
    }

    /// A boat at the origin against a player standing at `x = 1` whose box starts at `min_y`: the x
    /// velocity each side ends with, `(player, boat)`.
    fn boat_versus_player(min_y: f64) -> (f64, f64) {
        let (mut b, mut p) = (boat(), player(min_y, 1.0));
        do_push(&mut b, &mut p, false);
        (p.velocity.x, b.velocity.x)
    }

    /// The one draw the crowd scenes read: a 64-bit LCG, its high 53 bits as a fraction of `1`.
    struct Lcg(u64);

    impl Lcg {
        fn unit(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
        }
        fn between(&mut self, lo: f64, hi: f64) -> f64 { lo + self.unit() * (hi - lo) }
    }

    /// The body one draw lands on at `pos`: every ninth a boat, every ninth-but-four a shulker, the
    /// rest players — every seventh riding and every nineteenth on a climbable. One scene builder
    /// for every crowd case, so a case differs by its positions, never by its bodies.
    fn drawn(rng: &mut Lcg, i: usize, pos: Vec3) -> ContactEntity {
        let (vx, vz) = (rng.between(-0.2, 0.2), rng.between(-0.2, 0.2));
        let mut e = match i % 9 {
            0 => ContactEntity::boat(pos, Vec3::new(vx, 0.0, vz)),
            4 => ContactEntity::shulker(pos),
            _ => ContactEntity::player(pos, Vec3::new(vx, 0.0, vz)),
        };
        e.is_passenger = i % 7 == 0;
        e.on_climbable = i % 19 == 0;
        e
    }

    // Harness A1/A4: beside or below boat pushes both sides.
    #[test]
    fn boat_push_open_below_and_beside() {
        for min_y in [64.0, 63.0] {
            let (p, b) = boat_versus_player(min_y);
            assert_eq!((p.to_bits(), b.to_bits()), (IMPULSE.to_bits(), (-IMPULSE).to_bits()), "min_y {min_y}");
        }
    }

    // Harness A2/A3/A5: standing overlapping, exact touch on top, or NaN minY -> gated.
    #[test]
    fn boat_push_gated_above() {
        for min_y in [64.4, 64.5625, f64::NAN] {
            assert_eq!(boat_versus_player(min_y), (0.0, 0.0), "min_y {min_y}");
        }
    }

    // Harness B1/B2/B3: boat vs boat uses strict other.minY < this.maxY.
    #[test]
    fn boat_boat_strict_max_y_gate() {
        let (mut b, mut beside) = (boat(), boat());
        beside.position.x = 1.0;
        do_push(&mut b, &mut beside, false);
        assert_eq!((b.velocity.x.to_bits(), beside.velocity.x.to_bits()), ((-IMPULSE).to_bits(), IMPULSE.to_bits()));

        // Stacked touching at `maxY`: strict, so neither moves.
        let (mut b, mut stacked) = (boat(), boat());
        stacked.position.x = 1.0;
        stacked.aabb.min.y = b.aabb.max.y;
        stacked.aabb.max.y = stacked.aabb.min.y + 0.5625;
        do_push(&mut b, &mut stacked, false);
        assert_eq!((b.velocity.x, stacked.velocity.x), (0.0, 0.0));
    }

    // Harness C1: player receiver has no Y gate.
    #[test]
    fn player_receiver_has_no_y_gate() {
        let (mut b, mut p) = (boat(), player(64.4, 1.0));
        do_push(&mut p, &mut b, false);
        assert_eq!((p.velocity.x.to_bits(), b.velocity.x.to_bits()), (IMPULSE.to_bits(), (-IMPULSE).to_bits()));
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

    /// The life flag and the teams: `canBeCollidedWith` answers `isAlive` for a shulker, and
    /// `EntitySelector.pushableBy` answers both sides' `Team.CollisionRule`. The kinds themselves
    /// are the table below.
    #[test]
    fn solid_colliders_and_teams_match_26_2() {
        let mut s = ContactEntity::shulker(Vec3::new(0.0, 64.0, 0.0));
        assert!(can_be_collided_with(&s));
        let mut p = player(64.0, 1.0);
        do_push(&mut s, &mut p, false);
        assert_eq!((s.velocity.x, p.velocity.x), (0.0, 0.0), "`Shulker.push` is a bare return");
        s.alive = false;
        assert!(!can_be_collided_with(&s), "a dead shulker stops nothing");

        // Team collision rules: one team is one non-null id on both bodies.
        let (mut a, mut b) = (at(0.0, 0.0), at(0.5, 0.0));
        (a.team_id, b.team_id) = (Some(1), Some(1));
        a.team_rule = TeamCollisionRule::PushOtherTeams;
        assert!(!pushable_by(&a, &b), "other teams, so an ally is refused");
        a.team_rule = TeamCollisionRule::PushOwnTeam;
        assert!(pushable_by(&a, &b));
        b.team_id = Some(2);
        assert!(!pushable_by(&a, &b), "own team, so a stranger is refused");
        b.team_id = Some(1);
        b.on_climbable = true;
        assert!(!pushable_by(&a, &b), "a climbing body is not pushable");
    }

    /// The contact table itself: for every kind, the three answers its row decides, and the merge that
    /// settles `Minecart` against `Other` — so a wrong row fails here by name.
    #[test]
    fn the_contact_row_is_the_class_tree() {
        let living = [ContactKind::Living, ContactKind::Shulker, ContactKind::HappyGhast { baby: false }];
        let not_living = [ContactKind::Boat, ContactKind::Minecart, ContactKind::Other];
        let every = [
            ContactKind::Living, ContactKind::Boat, ContactKind::Shulker,
            ContactKind::HappyGhast { baby: false }, ContactKind::HappyGhast { baby: true },
            ContactKind::Minecart, ContactKind::Other,
        ];

        // Column `live`: a `LivingEntity` is the only kind whose `isPushable` reads the life flags.
        assert!(living.iter().all(|&k| of(k).kind.row().live));
        assert!(!not_living.iter().any(|&k| of(k).kind.row().live));

        // Column `crowd`: the same three kinds run `pushEntities` as movers. Two columns, two questions
        // — `isPushable`'s gate and `aiStep`'s participation — so a kind may join one without the other;
        // on every row this law has they answer alike, and that is asserted rather than assumed.
        assert!(living.iter().all(|&k| of(k).kind.row().crowd));
        assert!(!not_living.iter().any(|&k| of(k).kind.row().crowd));
        for kind in every {
            let row = of(kind).kind.row();
            assert_eq!(row.live, row.crowd, "{kind:?}");
        }

        // The settle: `Minecart` and `Other` are ONE row, because the jar separates them only by
        // `canCollideWith`, which this law does not implement. Pin the identity, so re-splitting them
        // means changing this line and saying why.
        assert_eq!(ContactKind::Minecart.index(), ContactKind::Other.index());
        for kind in [ContactKind::Minecart, ContactKind::Other] {
            assert!(!of(kind).kind.row().live, "{kind:?} is not a `LivingEntity`");
            assert!(!can_be_collided_with(&of(kind)), "{kind:?} is not a solid collider");
        }

        // Column `solid`: a boat always, a shulker and a grown ghast while alive, nothing else.
        assert_eq!(every.map(|k| can_be_collided_with(&of(k))), [false, true, true, true, false, false, false]);

        // Column `pushable`: the flag for every kind; for a living kind the life flags too.
        assert_eq!(not_living.map(|k| is_pushable(&of(k))), [true, true, true]);
        for kind in living {
            let mut e = of(kind);
            assert!(is_pushable(&e), "{kind:?} live");
            e.alive = false; assert!(!is_pushable(&e), "{kind:?} dead"); e.alive = true;
            e.spectator = true; assert!(!is_pushable(&e), "{kind:?} spectator"); e.spectator = false;
            e.on_climbable = true; assert!(!is_pushable(&e), "{kind:?} climbing"); e.on_climbable = false;
            e.pushable = false; assert!(!is_pushable(&e), "{kind:?} unpushable");
        }

        // Column `push`: a shulker is a bare return, a sleeping body absorbs nothing, and the other
        // four take the pair law (the boat behind its Y gate).
        assert!(!moved(ContactKind::Shulker, false));
        assert!(!moved(ContactKind::Living, true));
        assert!(!moved(ContactKind::HappyGhast { baby: false }, true));
        for kind in [ContactKind::Living, ContactKind::HappyGhast { baby: true }, ContactKind::Boat, ContactKind::Minecart, ContactKind::Other] {
            assert!(moved(kind, false), "{kind:?} absorbs a push");
        }
    }

    /// The crowd index's certificate, as a row: an index **edited once per move or spawn** answers exactly
    /// as one **re-derived from every position**, step after step, bit for bit.
    ///
    /// The cold path — `rebuild` from all positions, then `push_step` — is what `sim` does per mover today;
    /// the maintained path is `rebuild` once, `relocate` for the one body that changed, then `push_step`.
    /// Six steps of a walking crowd, a spawn part-way through, cramming on, every velocity compared by
    /// `to_bits` plus the cram events in order.
    #[test]
    fn a_maintained_index_answers_exactly_as_the_cold_path() {
        let mut rng = Lcg(0x2545_F491_4F6C_DD1D);
        let mut maintained: Vec<ContactEntity> = (0..40)
            .map(|i| {
                let pos = Vec3::new(rng.between(-1.2, 1.2), rng.between(-0.5, 0.5), rng.between(-1.2, 1.2));
                drawn(&mut rng, i, pos)
            })
            .collect();
        let mut index = SpatialCrowdIndex::new();
        index.rebuild(&maintained);

        for step in 0..6 {
            // A spawn: the slice grows and the index learns of the new body the same way it learns
            // of a move. `relocate` is the one edit for both.
            if step == 3 {
                let born = drawn(&mut rng, maintained.len(), Vec3::default());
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
            let (mut cold_crams, mut warm_crams) = (Vec::new(), Vec::new());
            cold_index.push_step(&mut cold, 24, |_, _| false, |i| (i % 4) as i32, |i, d| cold_crams.push((i, d.to_bits())));
            index.push_step(&mut maintained, 24, |_, _| false, |i| (i % 4) as i32, |i, d| warm_crams.push((i, d.to_bits())));

            assert_eq!(warm_crams, cold_crams, "cram events on step {step}");
            for (i, (warm, cold)) in maintained.iter().zip(cold.iter()).enumerate() {
                assert_eq!(bits(warm), bits(cold), "velocity {i} on step {step}");
            }
        }
        assert!(!maintained.is_empty());
    }

    /// Proves `push_step` on a rebuilt index is bit-identical to a literal Mojang `EntitySectionStorage`
    /// O(N^2) scan across positive/negative sections, dense cramming clusters, boats, shulkers and nonzero
    /// initial velocities.
    #[test]
    fn spatial_crowd_index_is_bit_identical_to_mojang_section_order() {
        let mut rng = Lcg(0x9E37_79B9_7F4A_7C15);
        let base: Vec<ContactEntity> = (0..400)
            .map(|i| {
                // A dense cramming cluster straddling x = 0 and z = 0, then a spread of +-36 blocks.
                let (xz, y) = if i < 60 { (0.4, 0.5) } else { (36.0, 20.0) };
                let pos = Vec3::new(rng.between(-xz, xz), rng.between(-y, y), rng.between(-xz, xz));
                drawn(&mut rng, i, pos)
            })
            .collect();
        assert!(!against_mojang(base).is_empty(), "test should exercise cramming");
    }

    /// A mover wider than one 2x2 cell has no bucket of its own (`spans == OVERSIZED`), so only the
    /// `lookup_bucket` probe reaches its neighbours; an oversized entity is in no bucket at all, so only
    /// `large_entities` reaches it. Either route dropped returns a silently short list.
    #[test]
    fn wide_mover_and_oversized_candidate_take_their_routes() {
        let mut base = Vec::new();
        for (i, (x, z)) in [(0.0, 0.0), (-6.5, 2.25), (7.75, -7.5)].into_iter().enumerate() {
            let half = 3.0 + i as f64;
            base.push(ContactEntity { aabb: Aabb::new(x - half, 0.0, z - 3.0, x + half, 2.0, z + 3.0), ..body(x, 0.0, z) });
            for d in [-2.5, 0.0, 2.5] {
                base.push(body(x + d, 0.0, z + d * 0.5));
            }
        }
        // One candidate every mover is inside: no bucket holds it.
        base.push(ContactEntity { aabb: Aabb::new(-20.0, 0.0, -20.0, 20.0, 4.0, 20.0), ..body(0.0, 0.0, 0.0) });
        against_mojang(base);
    }

    /// `relocate` and `rebuild` must give the same index: one body moves, `relocate` is called for it alone,
    /// and **every** mover's answer must equal a fresh `rebuild` of the same data, over a sequence of moves
    /// in the order a tick makes them. `rebuild` is judged against the literal O(N^2) scan by
    /// `spatial_crowd_index_is_bit_identical_to_mojang_section_order`, so this ties `relocate` to that scan
    /// without a third oracle. The scene carries what the three routes and both sentinels need: a dense
    /// cluster straddling `x = 0` and `z = 0`, boats and shulkers, a body wider than `SLOTS` cells, and moves
    /// that cross a cell, cross a section, make a bucketed body oversized and make an oversized one bucketed.
    #[test]
    fn relocate_one_body_equals_rebuilding_the_whole_index() {
        let mut rng = Lcg(7);
        let mut scene: Vec<ContactEntity> = (0..26)
            .map(|i| {
                let (x, z) = if i < 12 {
                    ((i % 4) as f64 * 0.4 - 0.6, (i / 4) as f64 * 0.4 - 0.6)
                } else {
                    ((i * 7 % 17) as f64 - 8.0, (i * 5 % 13) as f64 - 6.0)
                };
                drawn(&mut rng, i, Vec3::new(x, (i % 3) as f64, z))
            })
            .collect();
        // One body wider than SLOTS cells, so it lives on the oversized list and takes the probe route
        // as a mover.
        scene.push(ContactEntity { aabb: Aabb::new(-5.0, 0.0, -5.0, 5.0, 2.0, 5.0), ..body(0.0, 0.0, 0.0) });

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
            assert_eq!(queries(&grid, &scene), queries(&fresh, &scene), "after relocating body {step}");
        }
    }

    /// What `relocate` bought, measured: one tick of `N` movers over `N` bodies, done the two ways a
    /// tick can do it. `rebuild` inside the mover loop is what `sim` does today (O(N) per mover);
    /// `rebuild` once plus one `relocate` per mover is O(1) per mover. Run with
    /// `--release --ignored --nocapture`.
    #[test]
    #[ignore]
    fn bench_relocate_against_rebuild_per_mover() {
        use std::time::Instant;
        let n = 4096usize;
        let mut scene: Vec<ContactEntity> = (0..n)
            .map(|i| ContactEntity::player(Vec3::new(((i * 37) % 181) as f64 * 0.25 - 22.0, 0.0, ((i * 53) % 197) as f64 * 0.25 - 24.0), Vec3::default()))
            .collect();
        let mut out = Vec::new();
        // The move a tick makes: a body's position and box, from its index.
        let place = |scene: &mut [ContactEntity], i: usize| {
            let step = i as f64 * 1.7 % 41.0 - 20.0;
            scene[i].position = Vec3::new(step, 0.0, -step);
            scene[i].aabb = Aabb::player(scene[i].position, 1.8);
        };
        let each = |elapsed: std::time::Duration| elapsed.as_nanos() as f64 / n as f64;

        let whole = Instant::now();
        for i in 0..n {
            place(&mut scene, i);
            let mut index = SpatialCrowdIndex::new();
            index.rebuild(&scene);
            index.query_pushable(&scene, i, &mut out);
        }
        let per_mover = whole.elapsed();

        let once = Instant::now();
        let mut index = SpatialCrowdIndex::new();
        index.rebuild(&scene);
        for i in 0..n {
            place(&mut scene, i);
            index.relocate(&scene, i);
            index.query_pushable(&scene, i, &mut out);
        }
        let relocated = once.elapsed();
        println!(
            "PROBE n={n}: rebuild-per-mover {:?} ({:.1} ns/mover) | relocate {:?} ({:.1} ns/mover) | {:.1}x",
            per_mover, each(per_mover), relocated, each(relocated),
            per_mover.as_secs_f64() / relocated.as_secs_f64().max(f64::MIN_POSITIVE),
        );
    }

    /// The literal Mojang reference O(N^2) section scan, route-agnostic: it judges the mover's own
    /// buckets, the cell probe and the oversized list alike. Returns the cram events.
    fn against_mojang(base: Vec<ContactEntity>) -> Vec<(usize, f32)> {
        let mut expected = base.clone();
        let mut expected_crams = Vec::new();
        for i in 0..expected.len() {
            // The mover gate and the widened box are written out here rather than read from `crowd` and
            // `Frame`: the oracle states them for itself, so a wrong column or widening cannot agree with
            // itself and pass.
            if !expected[i].alive || expected[i].spectator
                || !matches!(expected[i].kind, ContactKind::Living | ContactKind::Shulker | ContactKind::HappyGhast { .. })
            {
                continue;
            }
            let q = expected[i].aabb;
            let (min, max) = (
                [section_coord(q.min.x - 2.0), section_coord(q.min.y - 4.0), section_coord(q.min.z - 2.0)],
                [section_coord(q.max.x + 2.0), section_coord(q.max.y), section_coord(q.max.z + 2.0)],
            );
            let mut hits = Vec::new();
            for j in 0..expected.len() {
                let s = section_of(expected[j].position);
                if i != j && (0..3).all(|axis| min[axis] <= s[axis] && s[axis] <= max[axis])
                    && q.intersects(expected[j].aabb) && pushable_by(&expected[i], &expected[j])
                {
                    hits.push((s[0], mojang_section_zy_key(s[1], s[2]), j));
                }
            }
            hits.sort_unstable();
            let standing = hits.iter().filter(|&&(.., j)| !expected[j].is_passenger).count();
            if hits.len() >= 24 && i % 4 == 0 && standing >= 24 {
                expected_crams.push((i, 6.0f32));
            }
            for &(.., j) in &hits {
                push_two(&mut expected, j, i, false);
            }
        }

        let (mut actual, mut actual_crams) = (base, Vec::new());
        let mut index = SpatialCrowdIndex::new();
        index.rebuild(&actual);
        index.push_step(&mut actual, 24, |_, _| false, |i| (i % 4) as i32, |i, d| actual_crams.push((i, d)));
        assert_eq!(actual_crams, expected_crams);
        for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
            assert_eq!(bits(a), bits(e), "velocity mismatch at {i}");
        }
        actual_crams
    }
}

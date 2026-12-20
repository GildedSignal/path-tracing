//! Structure-of-Arrays entity storage, intrusive rider links, explicit Mojang tick order, and
//! zero-overhead append-only rollback checkpoints for `SimWorld`.

use crate::math::EntityRng;
use crate::{Aabb, Vec3};

/// Dense index into [`EntityTable`] columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntityIdx(pub u32);

impl EntityIdx {
    pub const NONE: Self = Self(u32::MAX);

    #[inline]
    pub const fn is_none(self) -> bool { self.0 == u32::MAX }

    #[inline]
    pub const fn is_some(self) -> bool { self.0 != u32::MAX }

    #[inline]
    pub const fn as_usize(self) -> usize { self.0 as usize }
}

/// Discriminant identifying which cold side-table holds kind-specific state for an entity row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EntityKind(pub u16);

impl EntityKind {
    pub const FALLING_BLOCK: Self = Self(0);
    pub const ITEM: Self = Self(1);
    pub const TNT: Self = Self(2);
    pub const BOAT: Self = Self(3);
    pub const MINECART: Self = Self(4);
    pub const PEARL: Self = Self(5);
    pub const ARROW: Self = Self(6);
    pub const SHULKER_BULLET: Self = Self(7);
    pub const LIVING: Self = Self(8);
    pub const END_CRYSTAL: Self = Self(9);
    pub const ENDER_DRAGON: Self = Self(10);
    pub const PLAYER_PROXY: Self = Self(11);
    pub const WIND_CHARGE: Self = Self(12);
}

/// Packed boolean flags stored per entity in the hot `flags` column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntityFlags(pub u32);

impl EntityFlags {
    pub const EMPTY: Self = Self(0);
    pub const ALIVE: u32 = 1 << 0;
    pub const REMOVED: u32 = 1 << 1;
    pub const ON_GROUND: u32 = 1 << 2;
    pub const WET: u32 = 1 << 3;
    pub const NO_PHYSICS: u32 = 1 << 4;
    pub const PUSHABLE: u32 = 1 << 5;
    pub const ON_CLIMBABLE: u32 = 1 << 6;
    pub const SLEEPING: u32 = 1 << 7;
    pub const IS_PASSENGER: u32 = 1 << 8;
    pub const APPLY_GRAVITY: u32 = 1 << 9;
    pub const WATER_SENSITIVE: u32 = 1 << 10;
    pub const IS_PLAYER: u32 = 1 << 11;
    pub const IS_SERVER_PLAYER: u32 = 1 << 12;
    pub const SPECTATOR: u32 = 1 << 13;
    pub const CREATIVE_FLYING: u32 = 1 << 14;
    pub const FLYING_ABILITY: u32 = 1 << 15;
    pub const IN_TICK_LIST: u32 = 1 << 16;

    #[inline]
    pub const fn has(self, bit: u32) -> bool { (self.0 & bit) != 0 }

    #[inline]
    pub fn set(&mut self, bit: u32) { self.0 |= bit; }

    #[inline]
    pub fn clear(&mut self, bit: u32) { self.0 &= !bit; }

    #[inline]
    pub const fn with_bit(self, bit: u32, val: bool) -> Self {
        if val { Self(self.0 | bit) } else { Self(self.0 & !bit) }
    }
}

/// Complete `Copy` snapshot of one entity slot across all 27 SoA columns for O(1) undo logging.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityRowSnapshot {
    pub pos_x: f64,
    pub pos_y: f64,
    pub pos_z: f64,
    pub vel_x: f64,
    pub vel_y: f64,
    pub vel_z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub half_w: f32,
    pub height: f32,
    pub eye_h: f32,
    pub flags: EntityFlags,
    pub kind: EntityKind,
    pub entity_id: i32,
    pub first_tick: i64,
    pub payload_idx: u32,
    pub vehicle: EntityIdx,
    pub first_passenger: EntityIdx,
    pub next_passenger: EntityIdx,
    pub health: f32,
    pub last_hurt: f32,
    pub fall_distance: f64,
    pub fire_ticks: i32,
    pub invuln_ticks: i32,
    pub death_time: i32,
    pub age_or_fuse: i32,
    pub rng: EntityRng,
}

/// Explicit Mojang entity tick order matching `ServerLevel.entityTickList`:
/// spawns before the entity pass join `active` and tick in the current tick, while spawns during
/// the entity pass are buffered in `deferred` and promoted to `active` at `end_entity_phase`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TickOrder {
    active: Vec<EntityIdx>,
    deferred: Vec<EntityIdx>,
    in_entity_phase: bool,
}

impl TickOrder {
    pub fn new() -> Self { Self::default() }

    #[inline]
    pub fn on_spawn(&mut self, idx: EntityIdx) {
        if self.in_entity_phase {
            self.deferred.push(idx);
        } else {
            self.active.push(idx);
        }
    }

    #[inline]
    pub fn begin_entity_phase(&mut self) {
        self.in_entity_phase = true;
    }

    #[inline]
    pub fn end_entity_phase(&mut self) {
        self.in_entity_phase = false;
        if !self.deferred.is_empty() {
            self.active.extend(self.deferred.drain(..));
        }
    }

    #[inline]
    pub fn active(&self) -> &[EntityIdx] { &self.active }

    #[inline]
    pub fn deferred(&self) -> &[EntityIdx] { &self.deferred }

    #[inline]
    pub fn in_entity_phase(&self) -> bool { self.in_entity_phase }

    fn clear(&mut self) {
        self.active.clear();
        self.deferred.clear();
        self.in_entity_phase = false;
    }
}

/// Opaque rollback mark captured by [`EntityTable::checkpoint`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityMark {
    len: usize,
    undo_rows_len: usize,
    tick_active_len: usize,
    tick_deferred_len: usize,
    tick_active_snapshot_idx: Option<usize>,
    in_entity_phase: bool,
}

/// Iterator over a vehicle's direct passengers in mount order.
pub struct PassengerIter<'a> {
    table: &'a EntityTable,
    cur: EntityIdx,
}

impl Iterator for PassengerIter<'_> {
    type Item = EntityIdx;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.cur.is_none() {
            return None;
        }
        let out = self.cur;
        self.cur = self.table.next_passenger[out.as_usize()];
        Some(out)
    }
}

/// Structure-of-Arrays entity storage with cold RNG, intrusive vehicle/passenger links, explicit
/// tick order, and zero-overhead rollback when no checkpoint is active (`undo_depth == 0`).
#[derive(Clone, Debug, Default)]
pub struct EntityTable {
    // Hot POD columns
    pub pos_x: Vec<f64>,
    pub pos_y: Vec<f64>,
    pub pos_z: Vec<f64>,
    pub vel_x: Vec<f64>,
    pub vel_y: Vec<f64>,
    pub vel_z: Vec<f64>,
    pub yaw: Vec<f32>,
    pub pitch: Vec<f32>,
    pub half_w: Vec<f32>,
    pub height: Vec<f32>,
    pub eye_h: Vec<f32>,
    pub flags: Vec<EntityFlags>,
    pub kind: Vec<EntityKind>,
    pub entity_id: Vec<i32>,
    pub first_tick: Vec<i64>,
    pub payload_idx: Vec<u32>,
    // Intrusive vehicle/passenger links
    pub vehicle: Vec<EntityIdx>,
    pub first_passenger: Vec<EntityIdx>,
    pub next_passenger: Vec<EntityIdx>,
    // Warm survival/timer POD columns
    pub health: Vec<f32>,
    pub last_hurt: Vec<f32>,
    pub fall_distance: Vec<f64>,
    pub fire_ticks: Vec<i32>,
    pub invuln_ticks: Vec<i32>,
    pub death_time: Vec<i32>,
    pub age_or_fuse: Vec<i32>,
    // Cold inline Copy RNG column
    pub rng: Vec<EntityRng>,
    // Explicit Mojang tick order
    pub tick_order: TickOrder,
    // Undo journal
    undo_depth: u32,
    undo_rows: Vec<(EntityIdx, EntityRowSnapshot)>,
    undo_tick_snapshots: Vec<(Vec<EntityIdx>, Vec<EntityIdx>)>,
}

macro_rules! for_each_vec_column {
    ($self:ident, $op:ident) => {
        $self.pos_x.$op();
        $self.pos_y.$op();
        $self.pos_z.$op();
        $self.vel_x.$op();
        $self.vel_y.$op();
        $self.vel_z.$op();
        $self.yaw.$op();
        $self.pitch.$op();
        $self.half_w.$op();
        $self.height.$op();
        $self.eye_h.$op();
        $self.flags.$op();
        $self.kind.$op();
        $self.entity_id.$op();
        $self.first_tick.$op();
        $self.payload_idx.$op();
        $self.vehicle.$op();
        $self.first_passenger.$op();
        $self.next_passenger.$op();
        $self.health.$op();
        $self.last_hurt.$op();
        $self.fall_distance.$op();
        $self.fire_ticks.$op();
        $self.invuln_ticks.$op();
        $self.death_time.$op();
        $self.age_or_fuse.$op();
        $self.rng.$op();
    };
}

impl EntityTable {
    pub fn new() -> Self { Self::default() }

    #[inline]
    pub fn len(&self) -> usize { self.pos_x.len() }

    #[inline]
    pub fn is_empty(&self) -> bool { self.pos_x.is_empty() }

    pub fn clear(&mut self) {
        for_each_vec_column!(self, clear);
        self.tick_order.clear();
        self.undo_depth = 0;
        self.undo_rows.clear();
        self.undo_tick_snapshots.clear();
    }

    #[inline]
    fn snapshot_row(&self, idx: EntityIdx) -> EntityRowSnapshot {
        let i = idx.as_usize();
        EntityRowSnapshot {
            pos_x: self.pos_x[i], pos_y: self.pos_y[i], pos_z: self.pos_z[i],
            vel_x: self.vel_x[i], vel_y: self.vel_y[i], vel_z: self.vel_z[i],
            yaw: self.yaw[i], pitch: self.pitch[i],
            half_w: self.half_w[i], height: self.height[i], eye_h: self.eye_h[i],
            flags: self.flags[i], kind: self.kind[i], entity_id: self.entity_id[i],
            first_tick: self.first_tick[i], payload_idx: self.payload_idx[i],
            vehicle: self.vehicle[i], first_passenger: self.first_passenger[i], next_passenger: self.next_passenger[i],
            health: self.health[i], last_hurt: self.last_hurt[i], fall_distance: self.fall_distance[i],
            fire_ticks: self.fire_ticks[i], invuln_ticks: self.invuln_ticks[i],
            death_time: self.death_time[i], age_or_fuse: self.age_or_fuse[i],
            rng: self.rng[i],
        }
    }

    #[inline]
    fn restore_row(&mut self, idx: EntityIdx, s: &EntityRowSnapshot) {
        let i = idx.as_usize();
        self.pos_x[i] = s.pos_x; self.pos_y[i] = s.pos_y; self.pos_z[i] = s.pos_z;
        self.vel_x[i] = s.vel_x; self.vel_y[i] = s.vel_y; self.vel_z[i] = s.vel_z;
        self.yaw[i] = s.yaw; self.pitch[i] = s.pitch;
        self.half_w[i] = s.half_w; self.height[i] = s.height; self.eye_h[i] = s.eye_h;
        self.flags[i] = s.flags; self.kind[i] = s.kind; self.entity_id[i] = s.entity_id;
        self.first_tick[i] = s.first_tick; self.payload_idx[i] = s.payload_idx;
        self.vehicle[i] = s.vehicle; self.first_passenger[i] = s.first_passenger; self.next_passenger[i] = s.next_passenger;
        self.health[i] = s.health; self.last_hurt[i] = s.last_hurt; self.fall_distance[i] = s.fall_distance;
        self.fire_ticks[i] = s.fire_ticks; self.invuln_ticks[i] = s.invuln_ticks;
        self.death_time[i] = s.death_time; self.age_or_fuse[i] = s.age_or_fuse;
        self.rng[i] = s.rng;
    }

    /// Logs `idx`'s pre-mutation values when at least one checkpoint is active; zero cost otherwise.
    #[inline]
    pub fn record_slot(&mut self, idx: EntityIdx) {
        if self.undo_depth == 0 {
            return;
        }
        let snap = self.snapshot_row(idx);
        self.undo_rows.push((idx, snap));
    }

    /// Spawns a new entity row across all 27 columns in lockstep and registers it with [`TickOrder`].
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        &mut self,
        kind: EntityKind,
        entity_id: i32,
        first_tick: i64,
        pos: Vec3,
        vel: Vec3,
        half_w: f32,
        height: f32,
        eye_h: f32,
        flags: EntityFlags,
        rng: EntityRng,
        payload_idx: u32,
    ) -> EntityIdx {
        let idx = EntityIdx(u32::try_from(self.pos_x.len()).expect("entity table fits in u32"));
        let active_flag = flags.with_bit(EntityFlags::IN_TICK_LIST, !self.tick_order.in_entity_phase());
        self.pos_x.push(pos.x);
        self.pos_y.push(pos.y);
        self.pos_z.push(pos.z);
        self.vel_x.push(vel.x);
        self.vel_y.push(vel.y);
        self.vel_z.push(vel.z);
        self.yaw.push(0.0);
        self.pitch.push(0.0);
        self.half_w.push(half_w);
        self.height.push(height);
        self.eye_h.push(eye_h);
        self.flags.push(active_flag);
        self.kind.push(kind);
        self.entity_id.push(entity_id);
        self.first_tick.push(first_tick);
        self.payload_idx.push(payload_idx);
        self.vehicle.push(EntityIdx::NONE);
        self.first_passenger.push(EntityIdx::NONE);
        self.next_passenger.push(EntityIdx::NONE);
        self.health.push(20.0);
        self.last_hurt.push(0.0);
        self.fall_distance.push(0.0);
        self.fire_ticks.push(0);
        self.invuln_ticks.push(0);
        self.death_time.push(0);
        self.age_or_fuse.push(0);
        self.rng.push(rng);
        self.tick_order.on_spawn(idx);
        idx
    }

    #[inline]
    pub fn pos(&self, idx: EntityIdx) -> Vec3 {
        let i = idx.as_usize();
        Vec3::new(self.pos_x[i], self.pos_y[i], self.pos_z[i])
    }

    #[inline]
    pub fn vel(&self, idx: EntityIdx) -> Vec3 {
        let i = idx.as_usize();
        Vec3::new(self.vel_x[i], self.vel_y[i], self.vel_z[i])
    }

    /// Mojang centered entity AABB: `[x - half_w, y, z - half_w] .. [x + half_w, y + height, z + half_w]`.
    #[inline]
    pub fn aabb(&self, idx: EntityIdx) -> Aabb {
        let i = idx.as_usize();
        let hw = f64::from(self.half_w[i]);
        let h = f64::from(self.height[i]);
        let (x, y, z) = (self.pos_x[i], self.pos_y[i], self.pos_z[i]);
        Aabb::ordered(x - hw, y, z - hw, x + hw, y + h, z + hw)
    }

    #[inline]
    pub fn yaw(&self, idx: EntityIdx) -> f32 { self.yaw[idx.as_usize()] }

    #[inline]
    pub fn flag(&self, idx: EntityIdx, bit: u32) -> bool { self.flags[idx.as_usize()].has(bit) }

    #[inline]
    pub fn is_alive(&self, idx: EntityIdx) -> bool {
        let f = self.flags[idx.as_usize()];
        f.has(EntityFlags::ALIVE) && !f.has(EntityFlags::REMOVED)
    }

    #[inline]
    pub fn is_removed(&self, idx: EntityIdx) -> bool {
        self.flags[idx.as_usize()].has(EntityFlags::REMOVED)
    }

    #[inline]
    pub fn vehicle_of(&self, idx: EntityIdx) -> EntityIdx {
        self.vehicle[idx.as_usize()]
    }

    #[inline]
    pub fn passengers(&self, vehicle: EntityIdx) -> PassengerIter<'_> {
        PassengerIter { table: self, cur: self.first_passenger[vehicle.as_usize()] }
    }

    #[inline]
    pub fn set_pos(&mut self, idx: EntityIdx, pos: Vec3) {
        self.record_slot(idx);
        let i = idx.as_usize();
        self.pos_x[i] = pos.x;
        self.pos_y[i] = pos.y;
        self.pos_z[i] = pos.z;
    }

    #[inline]
    pub fn set_vel(&mut self, idx: EntityIdx, vel: Vec3) {
        self.record_slot(idx);
        let i = idx.as_usize();
        self.vel_x[i] = vel.x;
        self.vel_y[i] = vel.y;
        self.vel_z[i] = vel.z;
    }

    #[inline]
    pub fn set_yaw_pitch(&mut self, idx: EntityIdx, yaw: f32, pitch: f32) {
        self.record_slot(idx);
        let i = idx.as_usize();
        self.yaw[i] = yaw;
        self.pitch[i] = pitch;
    }

    #[inline]
    pub fn set_yaw(&mut self, idx: EntityIdx, yaw: f32) {
        self.record_slot(idx);
        self.yaw[idx.as_usize()] = yaw;
    }

    #[inline]
    pub fn set_pitch(&mut self, idx: EntityIdx, pitch: f32) {
        self.record_slot(idx);
        self.pitch[idx.as_usize()] = pitch;
    }

    #[inline]
    pub fn set_flags(&mut self, idx: EntityIdx, flags: EntityFlags) {
        self.record_slot(idx);
        self.flags[idx.as_usize()] = flags;
    }

    #[inline]
    pub fn set_flag(&mut self, idx: EntityIdx, bit: u32, val: bool) {
        self.record_slot(idx);
        let i = idx.as_usize();
        self.flags[i] = self.flags[i].with_bit(bit, val);
    }

    #[inline]
    pub fn mark_removed(&mut self, idx: EntityIdx) {
        self.record_slot(idx);
        self.flags[idx.as_usize()].set(EntityFlags::REMOVED);
    }

    #[inline]
    pub fn set_health(&mut self, idx: EntityIdx, health: f32) {
        self.record_slot(idx);
        self.health[idx.as_usize()] = health;
    }

    #[inline]
    pub fn set_last_hurt(&mut self, idx: EntityIdx, last_hurt: f32) {
        self.record_slot(idx);
        self.last_hurt[idx.as_usize()] = last_hurt;
    }

    #[inline]
    pub fn set_fall_distance(&mut self, idx: EntityIdx, fall_distance: f64) {
        self.record_slot(idx);
        self.fall_distance[idx.as_usize()] = fall_distance;
    }

    #[inline]
    pub fn set_fire_ticks(&mut self, idx: EntityIdx, fire_ticks: i32) {
        self.record_slot(idx);
        self.fire_ticks[idx.as_usize()] = fire_ticks;
    }

    #[inline]
    pub fn set_invuln_ticks(&mut self, idx: EntityIdx, invuln_ticks: i32) {
        self.record_slot(idx);
        self.invuln_ticks[idx.as_usize()] = invuln_ticks;
    }

    #[inline]
    pub fn set_death_time(&mut self, idx: EntityIdx, death_time: i32) {
        self.record_slot(idx);
        self.death_time[idx.as_usize()] = death_time;
    }

    #[inline]
    pub fn set_age_or_fuse(&mut self, idx: EntityIdx, age_or_fuse: i32) {
        self.record_slot(idx);
        self.age_or_fuse[idx.as_usize()] = age_or_fuse;
    }

    #[inline]
    pub fn rng_mut(&mut self, idx: EntityIdx) -> &mut EntityRng {
        self.record_slot(idx);
        &mut self.rng[idx.as_usize()]
    }

    /// The body's own `Entity.random`, as the trace prints it: every body the law spawns holds an LCG.
    pub fn random_state(&self, idx: EntityIdx) -> u64 {
        match self.rng[idx.as_usize()] {
            EntityRng::Lcg(r) => r.state(),
            _ => unreachable!("entity uses Lcg RNG"),
        }
    }

    pub fn set_random_seed(&mut self, idx: EntityIdx, seed: i64) {
        match self.rng_mut(idx) {
            EntityRng::Lcg(r) => r.set_seed(seed),
            _ => unreachable!("entity uses Lcg RNG"),
        }
    }

    /// Mounts `passenger` onto the tail of `vehicle`'s passenger list (matching Mojang mount order).
    pub fn mount(&mut self, passenger: EntityIdx, vehicle: EntityIdx) {
        assert_ne!(passenger, vehicle, "entity cannot ride itself");
        if self.vehicle[passenger.as_usize()].is_some() {
            self.dismount(passenger);
        }
        self.record_slot(passenger);
        self.record_slot(vehicle);
        let p = passenger.as_usize();
        let v = vehicle.as_usize();
        self.vehicle[p] = vehicle;
        self.next_passenger[p] = EntityIdx::NONE;
        self.flags[p].set(EntityFlags::IS_PASSENGER);
        if self.first_passenger[v].is_none() {
            self.first_passenger[v] = passenger;
            return;
        }
        let mut tail = self.first_passenger[v];
        while self.next_passenger[tail.as_usize()].is_some() {
            tail = self.next_passenger[tail.as_usize()];
        }
        self.record_slot(tail);
        self.next_passenger[tail.as_usize()] = passenger;
    }

    /// Unlinks `passenger` from its vehicle's intrusive passenger list and clears `IS_PASSENGER`.
    pub fn dismount(&mut self, passenger: EntityIdx) {
        let p = passenger.as_usize();
        let veh = self.vehicle[p];
        if veh.is_some() {
            let v = veh.as_usize();
            if self.first_passenger[v] == passenger {
                self.record_slot(veh);
                self.first_passenger[v] = self.next_passenger[p];
            } else {
                let mut prev = self.first_passenger[v];
                while prev.is_some() && self.next_passenger[prev.as_usize()] != passenger {
                    prev = self.next_passenger[prev.as_usize()];
                }
                if prev.is_some() {
                    self.record_slot(prev);
                    self.next_passenger[prev.as_usize()] = self.next_passenger[p];
                }
            }
        }
        self.record_slot(passenger);
        self.vehicle[p] = EntityIdx::NONE;
        self.next_passenger[p] = EntityIdx::NONE;
        self.flags[p].clear(EntityFlags::IS_PASSENGER);
    }

    #[inline]
    pub fn begin_entity_phase(&mut self) {
        self.tick_order.begin_entity_phase();
    }

    pub fn end_entity_phase(&mut self) {
        if self.undo_depth > 0 && !self.tick_order.deferred.is_empty() {
            self.undo_tick_snapshots.push((self.tick_order.active.clone(), self.tick_order.deferred.clone()));
            for i in 0..self.tick_order.deferred.len() {
                let idx = self.tick_order.deferred[i];
                self.record_slot(idx);
                self.flags[idx.as_usize()].set(EntityFlags::IN_TICK_LIST);
            }
        } else {
            for &idx in &self.tick_order.deferred {
                self.flags[idx.as_usize()].set(EntityFlags::IN_TICK_LIST);
            }
        }
        self.tick_order.end_entity_phase();
    }

    /// Walks non-removed root entities in explicit tick order, visiting each vehicle's passengers
    /// immediately after the vehicle (`ServerLevel.tickNonPassenger` -> `tickPassenger`).
    pub fn visit_tick_order<F: FnMut(EntityIdx)>(&self, mut f: F) {
        for &root in &self.tick_order.active {
            if self.is_removed(root) || self.vehicle[root.as_usize()].is_some() {
                continue;
            }
            self.visit_with_passengers(root, &mut f);
        }
    }

    fn visit_with_passengers<F: FnMut(EntityIdx)>(&self, entity: EntityIdx, f: &mut F) {
        if self.is_removed(entity) {
            return;
        }
        f(entity);
        let mut child = self.first_passenger[entity.as_usize()];
        while child.is_some() {
            self.visit_with_passengers(child, f);
            child = self.next_passenger[child.as_usize()];
        }
    }

    pub fn checkpoint(&mut self) -> EntityMark {
        self.undo_depth += 1;
        EntityMark {
            len: self.pos_x.len(),
            undo_rows_len: self.undo_rows.len(),
            tick_active_len: self.tick_order.active.len(),
            tick_deferred_len: self.tick_order.deferred.len(),
            tick_active_snapshot_idx: Some(self.undo_tick_snapshots.len()),
            in_entity_phase: self.tick_order.in_entity_phase,
        }
    }

    pub fn rollback(&mut self, mark: EntityMark) {
        assert!(self.undo_depth > 0, "rollback without active checkpoint");
        self.undo_depth -= 1;
        while self.undo_rows.len() > mark.undo_rows_len {
            let (idx, snap) = self.undo_rows.pop().expect("len checked");
            if idx.as_usize() < mark.len {
                self.restore_row(idx, &snap);
            }
        }
        let trunc = mark.len;
        macro_rules! trunc_col {
            ($col:ident) => { self.$col.truncate(trunc); };
        }
        trunc_col!(pos_x); trunc_col!(pos_y); trunc_col!(pos_z);
        trunc_col!(vel_x); trunc_col!(vel_y); trunc_col!(vel_z);
        trunc_col!(yaw); trunc_col!(pitch);
        trunc_col!(half_w); trunc_col!(height); trunc_col!(eye_h);
        trunc_col!(flags); trunc_col!(kind); trunc_col!(entity_id);
        trunc_col!(first_tick); trunc_col!(payload_idx);
        trunc_col!(vehicle); trunc_col!(first_passenger); trunc_col!(next_passenger);
        trunc_col!(health); trunc_col!(last_hurt); trunc_col!(fall_distance);
        trunc_col!(fire_ticks); trunc_col!(invuln_ticks);
        trunc_col!(death_time); trunc_col!(age_or_fuse);
        trunc_col!(rng);

        if let Some(base) = mark.tick_active_snapshot_idx {
            if base < self.undo_tick_snapshots.len() {
                let (act, def) = self.undo_tick_snapshots.swap_remove(base);
                self.tick_order.active = act;
                self.tick_order.deferred = def;
                self.undo_tick_snapshots.truncate(base);
            }
        }
        self.tick_order.active.truncate(mark.tick_active_len);
        self.tick_order.deferred.truncate(mark.tick_deferred_len);
        self.tick_order.in_entity_phase = mark.in_entity_phase;
    }

    pub fn commit_checkpoint(&mut self, _mark: EntityMark) {
        assert!(self.undo_depth > 0, "commit_checkpoint without active checkpoint");
        self.undo_depth -= 1;
        if self.undo_depth == 0 {
            self.undo_rows.clear();
            self.undo_tick_snapshots.clear();
        }
    }
}

/// Opaque rollback mark captured by [`ColdSideTable::checkpoint`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColdMark {
    len: usize,
    undo_edits_len: usize,
}

/// Cold payload table indexed by `payload_idx` with append-only undo logging on active checkpoints.
#[derive(Clone, Debug)]
pub struct ColdSideTable<T> {
    rows: Vec<T>,
    undo_depth: u32,
    undo_edits: Vec<(u32, T)>,
}

impl<T> Default for ColdSideTable<T> {
    fn default() -> Self {
        Self { rows: Vec::new(), undo_depth: 0, undo_edits: Vec::new() }
    }
}

impl<T> ColdSideTable<T> {
    pub fn new() -> Self { Self::default() }

    #[inline]
    pub fn len(&self) -> usize { self.rows.len() }

    #[inline]
    pub fn is_empty(&self) -> bool { self.rows.is_empty() }

    #[inline]
    pub fn push(&mut self, val: T) -> u32 {
        let idx = u32::try_from(self.rows.len()).expect("cold side table fits in u32");
        self.rows.push(val);
        idx
    }

    #[inline]
    pub fn get(&self, idx: u32) -> Option<&T> {
        self.rows.get(idx as usize)
    }

    #[inline]
    pub fn as_slice(&self) -> &[T] { &self.rows }
}

impl<T: Clone> ColdSideTable<T> {
    #[inline]
    pub fn get_mut(&mut self, idx: u32) -> Option<&mut T> {
        let slot = self.rows.get_mut(idx as usize)?;
        if self.undo_depth > 0 {
            self.undo_edits.push((idx, slot.clone()));
        }
        Some(slot)
    }

    pub fn checkpoint(&mut self) -> ColdMark {
        self.undo_depth += 1;
        ColdMark { len: self.rows.len(), undo_edits_len: self.undo_edits.len() }
    }

    pub fn rollback(&mut self, mark: ColdMark) {
        assert!(self.undo_depth > 0, "cold rollback without active checkpoint");
        self.undo_depth -= 1;
        for (idx, prev) in self.undo_edits.drain(mark.undo_edits_len..).rev() {
            if (idx as usize) < mark.len {
                self.rows[idx as usize] = prev;
            }
        }
        self.rows.truncate(mark.len);
    }

    pub fn commit_checkpoint(&mut self, _mark: ColdMark) {
        assert!(self.undo_depth > 0, "cold commit_checkpoint without active checkpoint");
        self.undo_depth -= 1;
        if self.undo_depth == 0 {
            self.undo_edits.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{DrawKind, JavaRandom, Xoroshiro128pp};

    fn test_rng(seed: i64) -> EntityRng {
        EntityRng::Lcg(JavaRandom::new(seed))
    }

    #[test]
    fn soa_columns_and_aabb_match_mojang() {
        let mut table = EntityTable::new();
        let idx = table.spawn(
            EntityKind::LIVING,
            42,
            10,
            Vec3::new(1.5, 64.0, -2.25),
            Vec3::new(0.1, -0.08, 0.2),
            0.3,
            1.8,
            1.62,
            EntityFlags(EntityFlags::ALIVE | EntityFlags::APPLY_GRAVITY),
            test_rng(12345),
            7,
        );
        assert_eq!(idx, EntityIdx(0));
        assert_eq!(table.len(), 1);
        assert_eq!(table.pos(idx), Vec3::new(1.5, 64.0, -2.25));
        assert_eq!(table.vel(idx), Vec3::new(0.1, -0.08, 0.2));
        let (hw, h) = (f64::from(0.3f32), f64::from(1.8f32));
        assert_eq!(
            table.aabb(idx),
            Aabb::ordered(1.5 - hw, 64.0, -2.25 - hw, 1.5 + hw, 64.0 + h, -2.25 + hw)
        );
        assert!(table.is_alive(idx));
        assert!(!table.is_removed(idx));
        assert!(std::mem::size_of::<EntityRng>() <= 32);
        let draw = table.rng_mut(idx).next_float_tagged(DrawKind::Physics);
        assert!((0.0..1.0).contains(&draw));
    }

    #[test]
    fn tick_order_defers_mid_pass_spawns_and_includes_pre_pass_spawns() {
        let mut table = EntityTable::new();
        let e0 = table.spawn(EntityKind::ITEM, 1, 1, Vec3::default(), Vec3::default(), 0.125, 0.25, 0.2125, EntityFlags(EntityFlags::ALIVE), test_rng(1), 0);
        let e1 = table.spawn(EntityKind::TNT, 2, 1, Vec3::default(), Vec3::default(), 0.49, 0.98, 0.15, EntityFlags(EntityFlags::ALIVE), test_rng(2), 0);

        table.begin_entity_phase();
        // Mid-pass spawn: must wait until end_entity_phase
        let e2 = table.spawn(EntityKind::ARROW, 3, 2, Vec3::default(), Vec3::default(), 0.25, 0.5, 0.13, EntityFlags(EntityFlags::ALIVE), test_rng(3), 0);

        let mut visited = Vec::new();
        table.visit_tick_order(|i| visited.push(i));
        assert_eq!(visited, vec![e0, e1]);
        assert_eq!(table.tick_order.deferred(), &[e2]);
        assert!(!table.flags[e2.as_usize()].has(EntityFlags::IN_TICK_LIST));

        table.end_entity_phase();
        assert!(table.tick_order.deferred().is_empty());
        assert!(table.flags[e2.as_usize()].has(EntityFlags::IN_TICK_LIST));

        visited.clear();
        table.visit_tick_order(|i| visited.push(i));
        assert_eq!(visited, vec![e0, e1, e2]);
    }

    #[test]
    fn intrusive_vehicle_passenger_order_and_dismount() {
        let mut table = EntityTable::new();
        let passenger_early = table.spawn(EntityKind::LIVING, 1, 1, Vec3::default(), Vec3::default(), 0.3, 1.8, 1.62, EntityFlags(EntityFlags::ALIVE), test_rng(1), 0);
        let vehicle = table.spawn(EntityKind::BOAT, 2, 1, Vec3::default(), Vec3::default(), 0.6875, 0.5625, 0.5625, EntityFlags(EntityFlags::ALIVE), test_rng(2), 0);
        let passenger_late = table.spawn(EntityKind::LIVING, 3, 1, Vec3::default(), Vec3::default(), 0.3, 1.8, 1.62, EntityFlags(EntityFlags::ALIVE), test_rng(3), 0);
        let passenger_mid = table.spawn(EntityKind::LIVING, 4, 1, Vec3::default(), Vec3::default(), 0.3, 1.8, 1.62, EntityFlags(EntityFlags::ALIVE), test_rng(4), 0);
        let nested_rider = table.spawn(EntityKind::LIVING, 5, 1, Vec3::default(), Vec3::default(), 0.2, 0.5, 0.4, EntityFlags(EntityFlags::ALIVE), test_rng(5), 0);

        table.mount(passenger_early, vehicle);
        table.mount(passenger_mid, vehicle);
        table.mount(passenger_late, vehicle);
        table.mount(nested_rider, passenger_mid);

        let direct: Vec<_> = table.passengers(vehicle).collect();
        assert_eq!(direct, vec![passenger_early, passenger_mid, passenger_late]);
        assert_eq!(table.vehicle_of(nested_rider), passenger_mid);
        assert!(table.flags[passenger_early.as_usize()].has(EntityFlags::IS_PASSENGER));

        let mut order = Vec::new();
        table.visit_tick_order(|i| order.push(i));
        assert_eq!(order, vec![vehicle, passenger_early, passenger_mid, nested_rider, passenger_late]);

        // Dismount middle passenger: remaining passengers stay in mount order and mid becomes root
        table.dismount(passenger_mid);
        assert!(table.vehicle_of(passenger_mid).is_none());
        assert!(!table.flags[passenger_mid.as_usize()].has(EntityFlags::IS_PASSENGER));
        order.clear();
        table.visit_tick_order(|i| order.push(i));
        assert_eq!(order, vec![vehicle, passenger_early, passenger_late, passenger_mid, nested_rider]);

        // Dismount head and tail
        table.dismount(passenger_early);
        table.dismount(passenger_late);
        assert!(table.passengers(vehicle).next().is_none());
    }

    #[test]
    fn checkpoint_and_rollback_restores_exact_bits_including_nested() {
        let mut table = EntityTable::new();
        let veh = table.spawn(EntityKind::MINECART, 10, 0, Vec3::new(0.5, 64.0, 0.5), Vec3::new(0.2, 0.0, 0.0), 0.49, 0.7, 0.0, EntityFlags(EntityFlags::ALIVE), EntityRng::Xoroshiro(Xoroshiro128pp::new(11, 22)), 0);
        let cow = table.spawn(EntityKind::LIVING, 11, 0, Vec3::new(3.0, 70.0, -4.0), Vec3::new(0.0, -0.5, 0.0), 0.45, 1.4, 1.3, EntityFlags(EntityFlags::ALIVE), test_rng(999), 1);

        let orig_veh = table.snapshot_row(veh);
        let orig_cow = table.snapshot_row(cow);

        let m_outer = table.checkpoint();
        table.set_pos(cow, Vec3::new(4.0, 65.0, -3.5));
        table.set_vel(cow, Vec3::new(0.1, 0.2, 0.3));
        table.set_health(cow, 4.5);
        table.set_fall_distance(cow, 12.25);
        table.set_fire_ticks(cow, 160);
        let _ = table.rng_mut(cow).next_int_tagged(100, DrawKind::Physics);
        table.mount(cow, veh);
        let spawned_outer = table.spawn(EntityKind::ITEM, 12, 1, Vec3::new(1.0, 1.0, 1.0), Vec3::default(), 0.125, 0.25, 0.2, EntityFlags(EntityFlags::ALIVE), test_rng(7), 2);

        let m_inner = table.checkpoint();
        table.begin_entity_phase();
        let _spawned_deferred = table.spawn(EntityKind::TNT, 13, 2, Vec3::new(2.0, 2.0, 2.0), Vec3::default(), 0.49, 0.98, 0.15, EntityFlags(EntityFlags::ALIVE), test_rng(8), 3);
        table.end_entity_phase();
        table.dismount(cow);
        table.mark_removed(spawned_outer);

        // Rollback inner: restores post-outer state cleanly
        table.rollback(m_inner);
        assert_eq!(table.len(), 3);
        assert_eq!(table.vehicle_of(cow), veh);
        assert!(!table.is_removed(spawned_outer));
        assert_eq!(table.tick_order.active(), &[veh, cow, spawned_outer]);
        assert!(table.tick_order.deferred().is_empty());

        // Rollback outer: bit-identical to pre-checkpoint
        table.rollback(m_outer);
        assert_eq!(table.len(), 2);
        assert_eq!(table.snapshot_row(veh), orig_veh);
        assert_eq!(table.snapshot_row(cow), orig_cow);
        assert_eq!(table.tick_order.active(), &[veh, cow]);
        assert!(table.tick_order.deferred().is_empty());
        assert_eq!(table.undo_depth, 0);
        assert!(table.undo_rows.is_empty());

        // ColdSideTable nested rollback
        let mut cold: ColdSideTable<Vec<u8>> = ColdSideTable::new();
        let c0 = cold.push(vec![1, 2, 3]);
        let cm0 = cold.checkpoint();
        cold.get_mut(c0).unwrap().push(4);
        let c1 = cold.push(vec![9]);
        let cm1 = cold.checkpoint();
        cold.get_mut(c1).unwrap().push(10);
        cold.rollback(cm1);
        assert_eq!(cold.get(c1).unwrap(), &vec![9]);
        cold.rollback(cm0);
        assert_eq!(cold.len(), 1);
        assert_eq!(cold.get(c0).unwrap(), &vec![1, 2, 3]);
    }
}

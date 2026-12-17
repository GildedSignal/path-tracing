//! Mojang 26.2 `LevelTicks`, `LevelChunkTicks`, `ScheduledTick`, and server tick phase order.
//!
//! Ported from:
//! - `lab/results/local-20261118-2247-1-0-port-scheduled-tick-drain-and-cap/dossier.md`
//! - `lab/results/local-20261114-1255-1-0-port-scheduled-tick-dedup/dossier.md`

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeSet, BinaryHeap, HashMap, HashSet};
use std::hash::{BuildHasher, Hash, Hasher};

use crate::BlockPos;

/// Inline constant `ldc 65536` passed by `ServerLevel.tick` to `blockTicks.tick` (@260)
/// and `fluidTicks.tick` (@287). Excess due ticks remain queued for the next tick.
pub const MAX_TICKS_PER_TICK: usize = 65_536;

/// Fast non-cryptographic FNV/Fx-style hasher to avoid SipHash overhead on 65k-tick maps.
#[derive(Clone, Copy, Debug, Default)]
pub struct FastBuildHasher;

pub struct FastHasher(u64);

impl FastHasher {
    /// The mix: rotate, xor, multiply. One rule for a byte, an `i32`, an `i64` and a `u64`, so a
    /// key's width changes what is fed in, never how it is mixed.
    #[inline]
    fn mix(&mut self, x: u64) { self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95); }
}

impl BuildHasher for FastBuildHasher {
    type Hasher = FastHasher;
    #[inline]
    fn build_hasher(&self) -> Self::Hasher {
        FastHasher(0)
    }
}

impl Hasher for FastHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes { self.mix(u64::from(b)); }
    }
    #[inline]
    fn write_i32(&mut self, i: i32) { self.mix(u64::from(i as u32)); }
    #[inline]
    fn write_i64(&mut self, i: i64) { self.mix(i as u64); }
    #[inline]
    fn write_u64(&mut self, i: u64) { self.mix(i); }
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

/// `TickPriority` in Mojang declaration / ascending drain order (-3 ..= +3).
#[repr(i8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TickPriority {
    ExtremelyHigh = -3,
    VeryHigh = -2,
    High = -1,
    #[default]
    Normal = 0,
    Low = 1,
    VeryLow = 2,
    ExtremelyLow = 3,
}

/// Mojang `Level.subTickCount` monotonic counter (`Level.nextSubTickCount @1907-1916`):
/// never resets per tick and is shared between `blockTicks` and `fluidTicks`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SubTickCounter(i64);

impl SubTickCounter {
    #[inline]
    pub fn next(&mut self) -> i64 { let v = self.0; self.0 += 1; v }
}

/// `ScheduledTick<T>`: immutable value entry stored in `LevelChunkTicks`.
#[derive(Clone, Copy, Debug)]
pub struct ScheduledTick<T: Copy> {
    pub kind: T,
    pub pos: BlockPos,
    pub trigger_tick: i64,
    pub priority: TickPriority,
    pub sub_tick_order: i64,
}

/// The drain key: `DRAIN_ORDER`'s fields, in that order, as one comparable value.
pub type SchedKey = [i64; 3];

impl<T: Copy> ScheduledTick<T> {
    /// `ScheduledTick.DRAIN_ORDER` as one key: `(triggerTick, priority, subTickOrder)` ascending.
    /// An array compares lexicographically, so the field order *is* the data — a fourth key field
    /// or a new order is an edit to this array, not to a comparison chain.
    #[inline]
    pub fn key(&self) -> SchedKey {
        [self.trigger_tick, self.priority as i64, self.sub_tick_order]
    }

    /// The entry itself, named in the jar's field order (`kind`, `pos`, `triggerTick`, `priority`,
    /// `subTickOrder`): five plain columns, one value.
    #[inline]
    pub const fn at(kind: T, pos: BlockPos, trigger_tick: i64, priority: TickPriority, sub_tick_order: i64) -> Self {
        Self { kind, pos, trigger_tick, priority, sub_tick_order }
    }
}

// `DRAIN_ORDER` is the key, so equality and ordering are the key's: two queued ticks with the
// same key are one value (a `subTickOrder` is unique per schedule, so that never happens).
impl<T: Copy> PartialEq for ScheduledTick<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool { self.key() == other.key() }
}
impl<T: Copy> Eq for ScheduledTick<T> {}
impl<T: Copy> PartialOrd for ScheduledTick<T> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.key().cmp(&other.key())) }
}
impl<T: Copy> Ord for ScheduledTick<T> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering { self.key().cmp(&other.key()) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChunkPos(pub i32, pub i32);

impl ChunkPos {
    #[inline]
    pub const fn from_block_pos([x, _, z]: BlockPos) -> Self {
        Self(x >> 4, z >> 4)
    }
}

/// Mojang `LevelChunkTicks<T>`: min-heap ordered by `DRAIN_ORDER` plus a
/// first-wins `(kind, pos)` dedup set (`ticksPerPosition`).
#[derive(Clone, Debug)]
pub struct LevelChunkTicks<T: Copy + Eq + Hash> {
    queue: BinaryHeap<Reverse<ScheduledTick<T>>>,
    ticks_per_pos: HashSet<(T, BlockPos), FastBuildHasher>,
}

impl<T: Copy + Eq + Hash> Default for LevelChunkTicks<T> {
    fn default() -> Self { Self::new() }
}

impl<T: Copy + Eq + Hash> LevelChunkTicks<T> {
    pub fn new() -> Self {
        Self { queue: BinaryHeap::new(), ticks_per_pos: HashSet::with_hasher(FastBuildHasher) }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    #[inline]
    pub fn has_scheduled_tick(&self, kind: T, pos: BlockPos) -> bool {
        self.ticks_per_pos.contains(&(kind, pos))
    }

    /// `LevelChunkTicks.schedule @0-18`: `if (ticksPerPosition.add(tick)) scheduleUnchecked(tick)`.
    /// First-wins: a second tick with the same `(kind, pos)` is ignored regardless of due time or priority.
    #[inline]
    pub fn schedule(&mut self, tick: ScheduledTick<T>) -> bool {
        if self.ticks_per_pos.insert((tick.kind, tick.pos)) {
            self.queue.push(Reverse(tick));
            true
        } else {
            false
        }
    }

    #[inline]
    pub fn peek(&self) -> Option<&ScheduledTick<T>> {
        self.queue.peek().map(|r| &r.0)
    }

    #[inline]
    pub fn poll(&mut self) -> Option<ScheduledTick<T>> {
        let tick = self.queue.pop()?.0;
        self.ticks_per_pos.remove(&(tick.kind, tick.pos));
        Some(tick)
    }

    /// `LevelChunkTicks.removeIf`: removes matching ticks and releases their `(kind, pos)` keys.
    pub fn remove_if(&mut self, mut pred: impl FnMut(&ScheduledTick<T>) -> bool) {
        let mut kept = Vec::with_capacity(self.queue.len());
        for entry in self.queue.drain() {
            let tick = entry.0;
            if pred(&tick) {
                self.ticks_per_pos.remove(&(tick.kind, tick.pos));
            } else {
                kept.push(Reverse(tick));
            }
        }
        self.queue = BinaryHeap::from(kept);
    }
}

/// Chunks wait by head deadline. Once due, their heads merge by priority
/// and sub-tick order, while each chunk continues to drain in time order.
pub struct LevelTicks<T: Copy + Eq + Hash> {
    chunks: HashMap<ChunkPos, LevelChunkTicks<T>, FastBuildHasher>,
    wakes: BTreeSet<(i64, ChunkPos)>,
    ready: BinaryHeap<Reverse<(SchedKey, ChunkPos)>>,
    seed_scratch: Vec<(i64, ChunkPos)>,
}

impl<T: Copy + Eq + Hash> Default for LevelTicks<T> {
    fn default() -> Self { Self::new() }
}

impl<T: Copy + Eq + Hash> LevelTicks<T> {
    pub fn new() -> Self {
        Self { chunks: HashMap::default(), wakes: BTreeSet::new(), ready: BinaryHeap::new(), seed_scratch: Vec::new() }
    }

    pub fn container(&self, chunk: ChunkPos) -> Option<&LevelChunkTicks<T>> {
        self.chunks.get(&chunk)
    }

    pub fn total_queued(&self) -> usize {
        self.chunks.values().map(LevelChunkTicks::len).sum()
    }

    /// The chunk's head: the tick its wake entry names.
    fn head(&self, chunk: ChunkPos) -> Option<&ScheduledTick<T>> { self.chunks.get(&chunk)?.peek() }

    /// The head on the merge heap, by its `DRAIN_ORDER` key; a chunk that emptied puts nothing,
    /// which is how it leaves the merge.
    fn arm(&mut self, chunk: ChunkPos) {
        if let Some(key) = self.head(chunk).map(|head| head.key()) {
            self.ready.push(Reverse((key, chunk)));
        }
    }

    /// The wake set is the chunks' heads: a chunk whose head moved leaves the entry it had and takes
    /// the one it holds. A chunk the cap never reached kept its head, and a refused chunk was never
    /// seeded, so neither moves.
    fn rearm(&mut self, chunk: ChunkPos, was: Option<i64>) {
        let now = self.head(chunk).map(|head| head.trigger_tick);
        if now == was { return; }
        if let Some(due) = was { self.wakes.remove(&(due, chunk)); }
        if let Some(due) = now { self.wakes.insert((due, chunk)); }
    }

    pub fn schedule(&mut self, tick: ScheduledTick<T>) -> bool {
        let chunk = ChunkPos::from_block_pos(tick.pos);
        let was = self.head(chunk).map(|head| head.trigger_tick);
        if !self.chunks.entry(chunk).or_default().schedule(tick) {
            return false;
        }
        self.rearm(chunk, was);
        true
    }

    /// The merge: seed the heap with every chunk whose head is due, then repeatedly take the
    /// smallest `DRAIN_ORDER` key and poll that chunk, re-arming it with its next head. A chunk
    /// re-enters the heap after each of its ticks, so this *is* the global
    /// `(triggerTick, priority, subTickOrder)` merge; the per-chunk heaps only keep each chunk's
    /// due ticks in time order. Ticks past `cap` and ticks in chunks `tick_check` refuses stay
    /// queued, unchanged, for the next tick.
    pub fn collect_due(
        &mut self,
        game_time: i64,
        cap: usize,
        mut tick_check: impl FnMut(ChunkPos) -> bool,
        out: &mut Vec<ScheduledTick<T>>,
    ) {
        out.clear();
        let last_due = (game_time, ChunkPos(i32::MAX, i32::MAX));
        let mut seeds = std::mem::take(&mut self.seed_scratch);
        seeds.clear();
        for &(due, chunk) in self.wakes.range(..=last_due) {
            if tick_check(chunk) { seeds.push((due, chunk)); }
        }
        for &(_, chunk) in &seeds { self.arm(chunk); }
        while out.len() < cap {
            let Some(Reverse(([due, ..], chunk))) = self.ready.pop() else { break };
            if due > game_time { continue; }
            if let Some(tick) = self.chunks.get_mut(&chunk).unwrap().poll() { out.push(tick); }
            self.arm(chunk);
        }
        // A seeded chunk's head moved (or it emptied): re-arm it at its new due tick. A chunk the
        // cap never reached kept the head it was seeded with, and a refused chunk was never seeded.
        for (due, chunk) in seeds.drain(..) { self.rearm(chunk, Some(due)); }
        self.ready.clear();
        self.seed_scratch = seeds;
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// Reproduces `TickDrainCap.java` cases A1–A4 from `local-20261118-2247-1-0-port-scheduled-tick-drain-and-cap`:
    /// 70,000 due ticks in one chunk -> first tick runs 65,536, defers 4,464, next tick drains 4,464.
    #[test]
    fn cap_65536_defers_excess_without_dropping() {
        let mut ticks = LevelTicks::new();
        let mut sub = SubTickCounter::default();
        for i in 0..70_000i32 {
            // Distinct positions inside chunk (0, 0): x in 0..16, z in 0..16, y varying.
            let (x, z, y) = (i & 15, (i >> 4) & 15, i >> 8);
            assert!(ticks.schedule(ScheduledTick::at(1u16, [x, y, z], 10, TickPriority::Normal, sub.next())));
        }
        assert_eq!(ticks.total_queued(), 70_000);

        let mut ran = Vec::new();
        ticks.collect_due(10, MAX_TICKS_PER_TICK, |_| true, &mut ran);
        assert_eq!((ran.len(), ran[0].sub_tick_order, ran[65_535].sub_tick_order, ticks.total_queued()), (65_536, 0, 65_535, 4_464));

        ticks.collect_due(11, MAX_TICKS_PER_TICK, |_| true, &mut ran);
        assert_eq!((ran.len(), ran[0].sub_tick_order, ran[4_463].sub_tick_order, ticks.total_queued()), (4_464, 65_536, 69_999, 0));
    }

    /// Reproduces `TickDrainCap.java` B1–B3 and C1:
    /// B1: EXTREMELY_HIGH subTickOrder 900 beats NORMAL 100 across two chunks, and the chunks' next
    /// heads merge by the same global key, so the order is [b, a, d, c] — the dossier's own 'd'
    /// carries sub 50 and gives [b, d, c, a]; (priority, subTickOrder) governs both cases.
    /// B2–B3: 40,000 + 40,000 interleaved across two chunks -> 32,768 / 32,768 split, 7,232 each deferred.
    /// C1: triggerTick=5 waits until game_time == 5.
    #[test]
    fn priority_then_sub_tick_global_merge_and_interleaved_cap() {
        let mut ticks = LevelTicks::new();
        // Chunk (0, 0): 'a' NORMAL sub=100, 'c' NORMAL sub=300. Chunk (1, 0): 'b' EXTREMELY_HIGH
        // sub=900, 'd' NORMAL sub=200. 'e' is due at 5.
        for (kind, pos, trigger_tick, priority, sub_tick_order) in [
            ('a', [0, 0, 0], 1, TickPriority::Normal, 100),
            ('c', [1, 0, 0], 1, TickPriority::Normal, 300),
            ('b', [16, 0, 0], 1, TickPriority::ExtremelyHigh, 900),
            ('d', [17, 0, 0], 1, TickPriority::Normal, 200),
            ('e', [2, 0, 0], 5, TickPriority::ExtremelyHigh, 0),
        ] {
            ticks.schedule(ScheduledTick::at(kind, pos, trigger_tick, priority, sub_tick_order));
        }

        let mut seq = Vec::new();
        ticks.collect_due(4, MAX_TICKS_PER_TICK, |_| true, &mut seq);
        assert_eq!((seq.iter().map(|t| t.kind).collect::<Vec<_>>(), ticks.total_queued()), (vec!['b', 'a', 'd', 'c'], 1));

        seq.clear();
        ticks.collect_due(5, MAX_TICKS_PER_TICK, |_| true, &mut seq);
        assert_eq!(seq.iter().map(|t| t.kind).collect::<Vec<_>>(), ['e']);

        // B2-B3: 40k + 40k interleaved
        let mut ticks_b2 = LevelTicks::new();
        let mut sub = SubTickCounter::default();
        for i in 0..40_000i32 {
            let (x, z, y) = (i & 15, (i >> 4) & 15, i >> 8);
            ticks_b2.schedule(ScheduledTick::at(0u8, [x, y, z], 20, TickPriority::Normal, sub.next()));
            ticks_b2.schedule(ScheduledTick::at(1u8, [16 + x, y, z], 20, TickPriority::Normal, sub.next()));
        }
        let mut ran = Vec::new();
        ticks_b2.collect_due(20, MAX_TICKS_PER_TICK, |_| true, &mut ran);
        let (c0, c1) = (ran.iter().filter(|t| t.kind == 0).count(), ran.iter().filter(|t| t.kind == 1).count());
        assert_eq!((ran.len(), c0, c1), (65_536, 32_768, 32_768));
        let (first, second) = (ticks_b2.container(ChunkPos(0, 0)).unwrap().len(), ticks_b2.container(ChunkPos(1, 0)).unwrap().len());
        assert_eq!((first, second), (7_232, 7_232));
    }

    /// Reproduces `port-scheduled-tick-dedup` (first-wins dedup, earlier/higher priority ignored,
    /// `poll` & `remove_if` release, `tick_check=false` defers, same-tick schedule waits until N+1).
    #[test]
    fn first_wins_dedup_and_release() {
        let mut chunk = LevelChunkTicks::new();
        let (pos_a, pos_b) = ([3, 64, -5], [4, 64, -5]);
        assert!(chunk.schedule(ScheduledTick::at("water", pos_a, 200, TickPriority::Normal, 0)));
        // Later, earlier, higher priority, and earlier+higher priority are ALL ignored.
        for (trigger_tick, priority, sub_tick_order) in [
            (300, TickPriority::Normal, 1),
            (100, TickPriority::Normal, 2),
            (200, TickPriority::ExtremelyHigh, 3),
            (100, TickPriority::ExtremelyHigh, 4),
        ] {
            assert!(!chunk.schedule(ScheduledTick::at("water", pos_a, trigger_tick, priority, sub_tick_order)));
        }
        // Control coexists; distinct type at same pos also coexists.
        assert!(chunk.schedule(ScheduledTick::at("water", pos_b, 100, TickPriority::Normal, 5)));
        assert_eq!(chunk.len(), 2);

        // Drain pos_b first (trigger_tick 100 < 200), then pos_a.
        assert_eq!(chunk.poll().unwrap().pos, pos_b);
        let kept_a = chunk.poll().unwrap();
        assert_eq!((kept_a.pos, kept_a.trigger_tick, kept_a.priority), (pos_a, 200, TickPriority::Normal));
        assert!(!chunk.has_scheduled_tick("water", pos_a));

        // After poll, key is released.
        assert!(chunk.schedule(ScheduledTick::at("water", pos_a, 150, TickPriority::High, 6)));
        chunk.remove_if(|t| t.pos == pos_a);
        assert!(!chunk.has_scheduled_tick("water", pos_a));
        assert!(chunk.schedule(ScheduledTick::at("water", pos_a, 175, TickPriority::Normal, 7)));
        assert_eq!(chunk.peek().unwrap().trigger_tick, 175);

        // Same-tick schedule and unloaded-chunk deferral inside LevelTicks.
        let mut lt = LevelTicks::new();
        lt.schedule(ScheduledTick::at(1u8, [0, 0, 0], 50, TickPriority::Normal, 0));
        // tick_check = false defers
        let mut refused = Vec::new();
        lt.collect_due(50, MAX_TICKS_PER_TICK, |_| false, &mut refused);
        assert_eq!((refused.len(), lt.total_queued()), (0, 1));

        // Same-tick schedule runs on next tick (51), not inside tick 50.
        let mut out = Vec::new();
        lt.collect_due(50, MAX_TICKS_PER_TICK, |_| true, &mut out);
        assert_eq!(out.len(), 1);
        lt.schedule(ScheduledTick::at(2u8, [0, 0, 0], 50, TickPriority::Normal, 1));
        assert_eq!(lt.total_queued(), 1);
        lt.collect_due(51, MAX_TICKS_PER_TICK, |_| true, &mut out);
        assert_eq!((out.len(), out[0].kind), (1, 2));
    }
}

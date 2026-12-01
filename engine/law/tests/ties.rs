//! Ties: the wheel's pop order is a law, and two evaluation orders of one event graph agree.
//!
//! ES's law.md, "Ties": events at the same root-clock time that share a body are one batch, and the
//! queue's key is `(time, smallest id, kind)`, so every schedule, budget and thread count pops the
//! same sequence. ES's representation.md section 3 and gate B8: the sparse order (certificates, the
//! wheel) and the dense order (lockstep ticks) are two evaluation orders of one event graph and
//! must give identical bits.
//!
//! Two claims, one test each.
//!
//! - [`the_pop_order_is_total`] gives the wheel the case nature need not produce — eight kinds on
//!   one cell at one tick — inserted in many orders, and demands one sequence from all of them.
//! - [`one_machine_two_orders`] runs one machine the tree already models, a dropped item at rest on
//!   stone, to its end both ways: the wheel with three certificates made once, and `items::tick`
//!   stepped every tick. Every tick's bits, not the last.
//!
//! **The body is its schedule.** `ItemBody` carries no `age`, no `pickup_delay` and no `tick_count`:
//! the four crossings live in the `Rest` it carries, derived once by `Rest::at_rest` — `pickup_at`,
//! `merge_at` with `merge_every`, `despawn_at`, `gait_at` — and read back by `age(now)`,
//! `pickup_delay(now)` and `is_gait/is_merge/is_pickup/is_despawn(now)`. So the certificates below
//! read the crossings off that schedule instead of counting fields down, and the dense side is
//! `items::tick(&mut body, now, …)`, which reads the same schedule the certificate read. A field that
//! no longer exists cannot be compared, so the counters are compared where they now live: on the
//! schedule, per tick.
//!
//! **What this is not.** The dense side is **one machine**, stepped by the law's own `k = 1` face.
//! It is not a dense order: no lockstep over cells, no SIMD, no GPU, no crowd. The map's claim that
//! both orders give the same bits is proven here for this machine and unproven for every other.
//!
//! The entries below name no row: `Table::ItemsRest` names `tests/data/items_rest.tsv`, whose `rest`
//! rows pin one crossing of one body each (`merge` at 40 and 80 for `id 0, now 0`, `gait` at 4, 8, 12,
//! `despawn` for a body near its end, and `pickup` for delays 10, 1, 0 and 32767). None pins a drop's
//! `pickup_at` of forty, and none pins all four crossings of one body agreeing on one machine, which
//! is the claim here — so their seat says [`Table::Unwitnessed`] and the evidence is the scan in this
//! file.

use law::certificate::{
    Certificate, CertKey, Class, Crossing, Dep, Deps, Evidence, Generator, Kind, Local, Seat, Table,
    Wheel,
};
use law::items::{
    self, Fluid, ItemBody, Rest, LIFETIME, MERGE_INTERVAL_RESTING, REST_MOVE_MODULUS,
};
use law::ticks::TickPriority;
use law::{BlockPos, Vec3};

/// A 64-bit LCG, the deterministic stand-in for a shuffle: no dependency, no wall clock, and every
/// run of the test draws the same orders.
fn shuffle(order: &mut [usize], seed: u64) {
    let mut s = seed.wrapping_mul(2_862_933_555_777_941_757).wrapping_add(3_037_000_493);
    for i in (1..order.len()).rev() {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let j = ((s >> 33) as usize) % (i + 1);
        order.swap(i, j);
    }
}

// ---------------------------------------------------------------- 1. the pop order is total

/// A re-derivation no test-made entry has: the entry is the test's, not a generator's.
fn no_generator(_: &()) -> Certificate<i32, ()> {
    panic!("a test-made entry names no generator, and nothing re-derives it")
}

/// **No two distinct events share a key, and every insertion order pops the same sequence.**
///
/// Eight events on one cell at one tick, one per kind — a cell can carry many kinds at one tick, and
/// the wheel is a queue, so its order must not depend on which arrived first. Before the kind
/// entered the key these eight shared one key and popped in placement order, which is the placer's
/// order and not a law.
#[test]
fn the_pop_order_is_total() {
    const CELL: BlockPos = [2, 64, 5];
    const CELL_ID: i64 = 3;

    let seat = Seat {
        class: Class::Sensor,
        priority: TickPriority::Normal,
        id: CELL_ID,
        owner: Generator::Daylight,
        evidence: Evidence { table: Table::Unwitnessed, row: 0 },
        local: Local::ROOT,
    };
    let event = |kind: i32| {
        Certificate::new(
            seat,
            Box::new([Crossing { at: 20, cause: kind }]),
            Deps::of(&[Dep::Cell(CELL)]),
            100,
            no_generator as fn(&()) -> Certificate<i32, ()>,
        )
    };

    let mut first: Option<Vec<(u64, i64)>> = None;
    for seed in 0..64 {
        let mut order: Vec<usize> = (0..8).collect();
        shuffle(&mut order, seed);

        let mut wheel: Wheel<i32, ()> = Wheel::new();
        let mut handles = [0u32; 8];
        for &kind in &order {
            handles[kind] = wheel.place(event(kind as i32));
        }

        // The keys are pairwise distinct: eight events, eight keys.
        let keys: Vec<CertKey> = (0..8).map(|k| wheel.entry(handles[k]).unwrap().key()).collect();
        let mut distinct = keys.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), 8, "seed {seed}: two events share a key: {keys:?}");
        for kind in 0..8 {
            assert_eq!(keys[kind][..3], [20, TickPriority::Normal as i64, CELL_ID][..], "seed {seed}: the first three slots are one cell");
            assert_eq!(keys[kind][3], kind as i64, "seed {seed}: the kind is the last slot");
        }

        // Pop the whole wheel: one sequence for every placement order.
        let mut popped: Vec<(u64, i64)> = Vec::new();
        for now in 0..=100 {
            for (_, crossing) in wheel.due(now) {
                popped.push((crossing.at, crossing.cause as i64));
            }
        }
        let want: Vec<(u64, i64)> = (0..8).map(|kind| (20, kind)).collect();
        assert_eq!(popped, want, "seed {seed}: the pop order is the key's order, not the placer's");
        match &first {
            None => first = Some(popped),
            Some(one) => assert_eq!(&popped, one, "seed {seed}: two placement orders, two sequences"),
        }
        assert_eq!(wheel.fired(), 8);
        assert_eq!(wheel.wakes(), 0, "no edit arrived");
    }
}

// ---------------------------------------------------------------- 2. one machine, two orders

/// The events one cell can owe while an item rests: the pickup delay running out, the merge
/// cadence, and the item's end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    /// `pickup_at` was reached: from this tick a player can take it.
    Pickable,
    /// `merge_at` came due: `ItemEntity.tick`'s rest cadence, every `MERGE_INTERVAL_RESTING`.
    Merge,
    /// `despawn_at` was reached: `age` hit `LIFETIME`.
    Despawn,
}

/// The kind, in the key's last slot, in the order `ItemEntity.tick` reads the three: the pickup
/// delay (19-43), the merge cadence (366-461), the age (464-481) and the despawn (534-555). The
/// order is a fact of the law, not a taste: the delay is decremented before the merge is decided,
/// which is why a drop's first merge attempt is on the tick it becomes pickable. `Pickable` and
/// `Merge` meet on tick forty, so their order is the key's and not the placer's.
impl Kind for Edge {
    fn kind(&self) -> i64 {
        match self {
            Edge::Pickable => 0,
            Edge::Merge => 1,
            Edge::Despawn => 2,
        }
    }
}

/// The body's cell, and the plane it rests on.
const CELL: BlockPos = [3, 64, 5];
const GROUND: f64 = 64.0;

/// The scene's ground: a full cube in every cell under `GROUND`, air above it.
struct Ground;
impl items::Contacts for Ground {
    fn swept(&self, bounds: law::Aabb, wanted: Vec3) -> Vec3 {
        let lowest = GROUND - bounds.min.y;
        if wanted.y < lowest { Vec3::new(wanted.x, lowest, wanted.z) } else { wanted }
    }
    fn walled(&self, bounds: law::Aabb) -> bool { bounds.min.y < GROUND }
    fn free(&self, pos: BlockPos) -> bool { (pos[1] as f64) >= GROUND }
}
/// Stone's `Block.getFriction()`.
const STONE: f32 = 0.6;
/// `ItemEntity.<init>` / `drop_origin`: every dropped stack carries this pickup delay.
const DROP_PICKUP_DELAY: i32 = 40;
/// One cell, one id: two events on it sort by kind, never by placement.
const SEAT: Seat = Seat {
    class: Class::Gait,
    priority: TickPriority::Normal,
    id: 3,
    owner: Generator::Gait,
    evidence: Evidence { table: Table::Unwitnessed, row: 0 },
    local: Local::ROOT,
};

/// The facts a claim is made from: the body as the law reads it — with the schedule it carries —
/// the cell it stands in, and how far the caller trusts the claim.
#[derive(Clone, Copy, Debug)]
struct Facts {
    seat: Seat,
    /// The body's cell.
    pos: BlockPos,
    /// The support plane: at rest the body sits on it, `y == ground` exactly.
    ground: f64,
    /// The body the claim is made about — resting, one cell, no fluid, no bounce. Its `Rest` is the
    /// schedule: the four crossings this claim is about, all read from there.
    body: ItemBody,
    /// The tick the body came to rest at: the test's own fact, since the schedule keeps only
    /// the crossings it derived from it. Passing it to `at_rest` and storing it here is what keeps
    /// the two from drifting.
    born: i32,
    horizon: u64,
}

impl Facts {
    fn born(&self) -> i32 { self.born }
}

/// What the claim read, and so what breaks it: the body's own cell and the block it rests on. A
/// player's edit of either ends the rest; nothing else can, because the law is deterministic.
fn deps(f: &Facts) -> Deps {
    Deps::of(&[Dep::Cell(f.pos), Dep::Cell([f.pos[0], f.pos[1] - 1, f.pos[2]])])
}

/// The rest cadence as a phase: the schedule says when it is first due and every how many ticks
/// after, and `at_rest` derived both. The wheel materialises the first one and owes nothing after
/// it: the law carries the phase.
fn cadence(f: &Facts) -> Certificate<Edge, Facts> {
    let rest = f.body.rest;
    Certificate::gait(
        f.seat,
        deps(f),
        f.horizon,
        cadence,
        rest.merge.first as u64,
        rest.merge.every as u64,
        Edge::Merge,
    )
}

/// The pickup delay reaching zero: one crossing, or silence when the schedule says the item never
/// becomes pickable (`setNeverPickUp` is `pickup_at: None`). A dropped stack's delay is `40`
/// (`items::drop_origin`), the same forty the cadence turns on, so the two events are due on one
/// tick of one cell.
fn pickable(f: &Facts) -> Certificate<Edge, Facts> {
    match f.body.rest.pickup_at {
        Some(at) if at <= f.horizon as i32 => Certificate::new(
            f.seat,
            Box::new([Crossing { at: at as u64, cause: Edge::Pickable }]),
            deps(f),
            f.horizon,
            pickable,
        ),
        _ => Certificate::nothing(f.seat, deps(f), f.horizon, pickable),
    }
}

/// The item's end: the schedule names the tick `age` reaches `LIFETIME`, or `None` for an unlimited
/// lifetime (`despawn_at: None`). One crossing, or silence.
fn despawn(f: &Facts) -> Certificate<Edge, Facts> {
    match f.body.rest.despawn_at {
        Some(at) if at <= f.horizon as i32 => Certificate::new(
            f.seat,
            Box::new([Crossing { at: at as u64, cause: Edge::Despawn }]),
            deps(f),
            f.horizon,
            despawn,
        ),
        _ => Certificate::nothing(f.seat, deps(f), f.horizon, despawn),
    }
}

/// The certificate's carried phase: **one** certified cycle — the law stepped
/// `REST_MOVE_MODULUS` ticks once, when the claim was made — and the schedule, which carries every
/// other number instead of being stepped.
struct Phase {
    facts: Facts,
    cycle: [ItemBody; REST_MOVE_MODULUS as usize],
}

impl Facts {
    /// Certify once: step the law through one cycle and keep it. This is the only place the sparse
    /// side touches `items::tick`, and it is stepped with the schedule's own ticks.
    fn certifies(&self) -> Phase {
        let mut body = self.body;
        let mut cycle = [self.body; REST_MOVE_MODULUS as usize];
        let born = self.born();
        let mut rng = law::math::JavaRandom::new(0x262);
        for (step, slot) in cycle.iter_mut().enumerate() {
            *slot = body;
            items::tick(&mut body, born + step as i32 + 1, Fluid::None, STONE, 0.0, &Ground, &mut rng);
        }
        Phase { facts: *self, cycle }
    }
}

impl Phase {
    /// The body at `t`, with no law call: the cycle's phase for the motion, the schedule for
    /// everything the body used to count. `age` and `pickup_delay` are no longer fields — they are
    /// `Rest::age(now)` and `Rest::pickup_delay(now)`, read off the crossings — so there is nothing
    /// left to count down, and the schedule rides in the cycle unwritten.
    fn body_at(&self, t: u64) -> ItemBody {
        self.cycle[(t - self.facts.born() as u64) as usize % self.cycle.len()]
    }

    /// The schedule the certificate read: the phase's crossings, frozen at the moment it was made.
    fn rest(&self) -> Rest {
        self.facts.body.rest
    }
}

/// Every number the body carries, as bits, at `now`: `+0.0` and `-0.0` are different answers, the
/// whole schedule is compared as one (so a field added to it is compared without being named here),
/// and the two counters that used to be fields are read where they now live, on the schedule.
fn bits(b: &ItemBody) -> ([u64; 6], i32, bool, Rest) {
    let (p, v) = (b.position, b.velocity);
    (
        [p.x.to_bits(), p.y.to_bits(), p.z.to_bits(), v.x.to_bits(), v.y.to_bits(), v.z.to_bits()],
        b.id,
        b.on_ground,
        b.rest,
    )
}

/// **One machine, two evaluation orders, identical bits at every tick.**
///
/// The machine: a dropped item at rest on stone, its schedule derived once by `Rest::at_rest`.
/// Sparse: three certificates made once and placed on the wheel — the rest cadence as a phase of
/// forty, the pickup delay's one crossing, the despawn's one crossing — plus one certified cycle
/// carried by the law. Dense: `items::tick`, stepped every tick, which is the law's own `k = 1`
/// face. The two must agree on every number of every tick and on the events each tick carries.
#[test]
fn one_machine_two_orders() {
    // A dropped stack: origin velocity zeroed by the landing, `pickup_delay = 40`, age 0, and it
    // comes to rest at tick zero. Everything else about it is `at_rest`'s arithmetic, not this
    // test's: the four crossings are the law's own numbers.
    let schedule = Rest::at_rest(0, 0, DROP_PICKUP_DELAY, 0);
    let facts = Facts {
        seat: SEAT,
        pos: CELL,
        ground: GROUND,
        body: ItemBody {
            position: Vec3::new(3.5, GROUND, 5.5),
            velocity: Vec3::default(),
            id: 0,
            on_ground: true,
            rest: schedule,
        },
        born: 0,
        horizon: LIFETIME as u64,
    };

    // The tie, on the schedule the law derived: a drop's pickup delay and its merge cadence are
    // due on one tick of one cell, and it is `Rest::at_rest` that says so. This is the strongest
    // form of the claim — not "two crossings this test computed land together", but the law's own
    // two fields on the body being equal.
    assert_eq!(schedule.pickup_at, Some(DROP_PICKUP_DELAY), "a drop becomes pickable on its fortieth tick");
    assert_eq!(schedule.merge.first, MERGE_INTERVAL_RESTING, "and the rest cadence is due on its fortieth");
    assert_eq!(schedule.pickup_at, Some(schedule.merge.first), "one tick, two kinds: the tie is the schedule's");
    // A first due date is half the cadence; the other half is its period, and it is the law's
    // resting interval and not this test's arithmetic.
    assert_eq!(schedule.merge.every, MERGE_INTERVAL_RESTING, "the cadence repeats on the resting interval");

    let phase = facts.certifies();
    let entries = [cadence(&facts), pickable(&facts), despawn(&facts)];

    // The two events on one cell at one tick: the same three slots, two kinds, two keys.
    let keys: Vec<CertKey> = entries.iter().map(|e| e.key()).collect();
    assert_eq!(keys[0][..3], keys[1][..3], "the pickup delay and the merge cadence are due on one tick");
    assert_ne!(keys[0], keys[1], "and the kind is what tells them apart");
    assert_eq!(keys[2][0], LIFETIME as i64, "the item's end");
    assert_eq!(entries[0].period(), Some(MERGE_INTERVAL_RESTING as u64), "and the wheel carries the cadence as a phase, not a list");

    // The sparse order: the wheel pops each entry's next event once, in key order, whatever order
    // the entries were placed in.
    let mut sequences: Vec<Vec<(u64, Edge)>> = Vec::new();
    for order in [[0usize, 1, 2], [2, 1, 0], [1, 0, 2], [2, 0, 1]] {
        let mut wheel: Wheel<Edge, Facts> = Wheel::new();
        for slot in order {
            wheel.place(entries[slot].clone());
        }
        let mut popped: Vec<(u64, Edge)> = Vec::new();
        for now in 0..=LIFETIME as u64 {
            for (_, crossing) in wheel.due(now) {
                popped.push((crossing.at, crossing.cause));
            }
        }
        assert_eq!(wheel.fired(), 3, "one event per entry, order {order:?}");
        assert_eq!(wheel.wakes(), 0, "an undisturbed body wakes nothing, order {order:?}");
        sequences.push(popped);
    }
    let want = vec![
        (40, Edge::Pickable),
        (40, Edge::Merge),
        (LIFETIME as u64, Edge::Despawn),
    ];
    for popped in &sequences {
        assert_eq!(popped, &want, "the wheel's sequence is the key's, not the placer's");
    }

    // The dense order: the law's own tick, walked once, with its own events.
    let carried_rest = phase.rest();
    let mut dense = facts.body;
    let mut rng = law::math::JavaRandom::new(0x262);
    for t in 1..=LIFETIME as u64 {
        let now = t as i32;
        let events = items::tick(&mut dense, now, Fluid::None, STONE, 0.0, &Ground, &mut rng);

        // The four crossings: what the law reported this tick against what the schedule the
        // certificate read says is due. Three of them replace a field the body used to carry —
        // `pickup_delay`, `age`, `tick_count` — and the fourth, the cadence, had no field of its
        // own: each is now the schedule's answer for this tick instead of a counter decremented.
        assert_eq!(events.pickup_opened, carried_rest.is_pickup(now), "tick {t}: the pickup gate is not the schedule's");
        assert_eq!(events.try_merge, carried_rest.is_merge(now), "tick {t}: the merge cadence is not the schedule's");
        assert_eq!(events.despawn, carried_rest.is_despawn(now), "tick {t}: the despawn is not the schedule's");
        assert_eq!(events.moved, carried_rest.is_gait(now), "tick {t}: the gait is not the schedule's phase");

        // The bits: every number the certificate carries for this tick against what the law
        // computed, including the two counters read off the schedule.
        let carried = phase.body_at(t);
        assert_eq!(
            bits(&carried),
            bits(&dense),
            "tick {t}: the certificate and the stepping disagree\n  carried {carried:?}\n  stepped {dense:?}"
        );

        // The events: the certificate's causes at this tick against the law's own flags, in the
        // key's order.
        let mut sparse: Vec<Edge> = entries
            .iter()
            .flat_map(|entry| entry.causes_until(t + 1))
            .filter(|crossing| crossing.at == t)
            .map(|crossing| crossing.cause)
            .collect();
        sparse.sort_by_key(|edge| edge.kind());
        let mut stepped: Vec<Edge> = Vec::new();
        if events.try_merge {
            stepped.push(Edge::Merge);
        }
        if events.pickup_opened {
            stepped.push(Edge::Pickable);
        }
        if events.despawn {
            stepped.push(Edge::Despawn);
        }
        stepped.sort_by_key(|edge| edge.kind());
        assert_eq!(sparse, stepped, "tick {t}: the certificate's events and the law's differ");
        assert!(!events.crossed_block_boundary, "tick {t}: a resting body crosses no boundary");
    }

    // The end is the schedule's own: the despawn is due on the lifetime's tick, and the pickup gate
    // opened forty ticks in. Both are readings of the schedule, not counters the walk kept.
    assert_eq!(dense.rest.despawn_at, Some(LIFETIME), "the walk ends where the certificate said it would");
    assert!(dense.rest.pickup_at.is_some_and(|at| at <= LIFETIME), "and the item has been pickable since tick forty");
    assert_eq!(dense.rest, carried_rest, "the walk never re-derived the schedule: nothing woke it");
}

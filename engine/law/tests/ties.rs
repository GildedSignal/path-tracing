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
//! **What this is not.** The dense side is **one machine**, stepped by the law's own `k = 1` face.
//! It is not a dense order: no lockstep over cells, no SIMD, no GPU, no crowd. The map's claim that
//! both orders give the same bits is proven here for this machine and unproven for every other.
//!
//! The entries below name no row: no table in the tree judges an item entity's rest schedule
//! (`Table::ItemsRest` names `tests/data/items_rest.tsv`, which does not exist), so their seat says
//! [`Table::Unwitnessed`] and the evidence for the claim is the scan in this file.

use law::certificate::{
    Certificate, CertKey, Class, Crossing, Dep, Deps, Evidence, Generator, Kind, Local, Seat, Table,
    Wheel,
};
use law::items::{
    self, Fluid, ItemBody, INFINITE_LIFETIME_AGE, INFINITE_PICKUP_DELAY, LIFETIME,
    MERGE_INTERVAL_RESTING, REST_MOVE_MODULUS,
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
    /// `pickup_delay` reached zero: from this tick a player can take it.
    Pickable,
    /// `try_merge` came due: `ItemEntity.tick`'s rest cadence, every `MERGE_INTERVAL_RESTING`.
    Merge,
    /// `age` reached `LIFETIME`.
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
/// Stone's `Block.getFriction()`.
const STONE: f32 = 0.6;
/// One cell, one id: two events on it sort by kind, never by placement.
const SEAT: Seat = Seat {
    class: Class::Gait,
    priority: TickPriority::Normal,
    id: 3,
    owner: Generator::Gait,
    evidence: Evidence { table: Table::Unwitnessed, row: 0 },
    local: Local::ROOT,
};

/// The facts a claim is made from: the body as the law reads it, the cell it stands in, the tick it
/// is read at, and how far the caller trusts the claim.
#[derive(Clone, Copy, Debug)]
struct Rest {
    seat: Seat,
    /// The body's cell.
    pos: BlockPos,
    /// The support plane: at rest the body sits on it, `y == ground` exactly.
    ground: f64,
    /// The body the claim is made about — resting, one cell, no fluid, no bounce.
    body: ItemBody,
    /// The root tick `body` is read at.
    born: u64,
    horizon: u64,
}

/// What the claim read, and so what breaks it: the body's own cell and the block it rests on. A
/// player's edit of either ends the rest; nothing else can, because the law is deterministic.
fn deps(f: &Rest) -> Deps {
    Deps::of(&[Dep::Cell(f.pos), Dep::Cell([f.pos[0], f.pos[1] - 1, f.pos[2]])])
}

/// The rest cadence as a phase: the body's motion returns every `MERGE_INTERVAL_RESTING` ticks and
/// the k-th attempt is `first + k*period`. The wheel materialises the first one and owes nothing
/// after it: the law carries the phase.
fn cadence(f: &Rest) -> Certificate<Edge, Rest> {
    let first = (MERGE_INTERVAL_RESTING - f.body.tick_count % MERGE_INTERVAL_RESTING) as u64;
    Certificate::gait(
        f.seat,
        deps(f),
        f.horizon,
        cadence,
        f.born + first,
        MERGE_INTERVAL_RESTING as u64,
        Edge::Merge,
    )
}

/// The pickup delay reaching zero: one crossing, or silence when it is already zero or never ends.
/// A dropped stack's delay is `40` (`items::drop_origin`), the same forty the cadence turns on, so
/// the two events are due on one tick of one cell.
fn pickable(f: &Rest) -> Certificate<Edge, Rest> {
    let delay = f.body.pickup_delay;
    let at = f.born + delay as u64;
    if delay <= 0 || delay == INFINITE_PICKUP_DELAY || at > f.horizon {
        return Certificate::nothing(f.seat, deps(f), f.horizon, pickable);
    }
    Certificate::new(f.seat, Box::new([Crossing { at, cause: Edge::Pickable }]), deps(f), f.horizon, pickable)
}

/// The item's end: `age` reaches `LIFETIME` one tick at a time. One crossing, or silence for an
/// unlimited lifetime.
fn despawn(f: &Rest) -> Certificate<Edge, Rest> {
    let left = (LIFETIME - f.body.age).max(0) as u64;
    if f.body.age == INFINITE_LIFETIME_AGE || left == 0 || f.born + left > f.horizon {
        return Certificate::nothing(f.seat, deps(f), f.horizon, despawn);
    }
    let at = f.born + left;
    Certificate::new(f.seat, Box::new([Crossing { at, cause: Edge::Despawn }]), deps(f), f.horizon, despawn)
}

/// The certificate's carried phase: **one** certified cycle — the law stepped
/// `REST_MOVE_MODULUS` ticks once, when the claim was made — and the counters, which do not repeat,
/// as the law's own arithmetic.
struct Phase {
    rest: Rest,
    cycle: [ItemBody; REST_MOVE_MODULUS as usize],
}

impl Rest {
    /// Certify once: step the law through one cycle and keep it. This is the only place the sparse
    /// side touches `items::tick`.
    fn certifies(&self) -> Phase {
        let mut body = self.body;
        let mut cycle = [self.body; REST_MOVE_MODULUS as usize];
        for slot in cycle.iter_mut() {
            *slot = body;
            items::tick(&mut body, Fluid::None, Some(self.ground), STONE, 0.0);
        }
        Phase { rest: *self, cycle }
    }
}

impl Phase {
    /// The body at `t`, with no law call: the cycle's phase for the motion, arithmetic for the
    /// counters the cycle does not repeat.
    fn body_at(&self, t: u64) -> ItemBody {
        let k = (t - self.rest.born) as i32;
        let start = self.rest.body;
        let mut body = self.cycle[(t - self.rest.born) as usize % self.cycle.len()];
        body.tick_count = start.tick_count + k;
        body.age =
            if start.age == INFINITE_LIFETIME_AGE { start.age } else { start.age + k };
        body.pickup_delay = if start.pickup_delay > 0 && start.pickup_delay != INFINITE_PICKUP_DELAY {
            (start.pickup_delay - k).max(0)
        } else {
            start.pickup_delay
        };
        body
    }
}

/// Every field of the body as bits, so `+0.0` and `-0.0` are different answers.
fn bits(b: &ItemBody) -> (u64, u64, u64, u64, u64, u64, i32, i32, i32, i32, bool) {
    (
        b.position.x.to_bits(),
        b.position.y.to_bits(),
        b.position.z.to_bits(),
        b.velocity.x.to_bits(),
        b.velocity.y.to_bits(),
        b.velocity.z.to_bits(),
        b.age,
        b.pickup_delay,
        b.tick_count,
        b.id,
        b.on_ground,
    )
}

/// **One machine, two evaluation orders, identical bits at every tick.**
///
/// The machine: a dropped item at rest on stone. Sparse: three certificates made once and placed on
/// the wheel — the rest cadence as a phase of forty, the pickup delay's one crossing, the despawn's
/// one crossing — plus one certified cycle carried by the law. Dense: `items::tick`, stepped every
/// tick, which is the law's own `k = 1` face. The two must agree on every field of every tick and on
/// the events each tick carries.
#[test]
fn one_machine_two_orders() {
    let facts = Rest {
        seat: SEAT,
        pos: CELL,
        ground: GROUND,
        // A dropped stack: origin velocity zeroed by the landing, `pickup_delay = 40`, age 0.
        body: ItemBody {
            position: Vec3::new(3.5, GROUND, 5.5),
            velocity: Vec3::default(),
            age: 0,
            pickup_delay: 40,
            id: 0,
            tick_count: 0,
            on_ground: true,
        },
        born: 0,
        horizon: LIFETIME as u64,
    };
    let phase = facts.certifies();
    let entries = [cadence(&facts), pickable(&facts), despawn(&facts)];

    // The two events on one cell at one tick: the same three slots, two kinds, two keys.
    let keys: Vec<CertKey> = entries.iter().map(|e| e.key()).collect();
    assert_eq!(keys[0][..3], keys[1][..3], "the pickup delay and the merge cadence are due on one tick");
    assert_ne!(keys[0], keys[1], "and the kind is what tells them apart");
    assert_eq!(keys[2][0], LIFETIME as i64, "the item's end");

    // The sparse order: the wheel pops each entry's next event once, in key order, whatever order
    // the entries were placed in.
    let mut sequences: Vec<Vec<(u64, Edge)>> = Vec::new();
    for order in [[0usize, 1, 2], [2, 1, 0], [1, 0, 2], [2, 0, 1]] {
        let mut wheel: Wheel<Edge, Rest> = Wheel::new();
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
    let mut dense = facts.body;
    for t in 1..=LIFETIME as u64 {
        let delay = dense.pickup_delay;
        let events = items::tick(&mut dense, Fluid::None, Some(GROUND), STONE, 0.0);

        // The bits: what the certificate names for this tick against what the law computed.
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
        if delay > 0 && delay != INFINITE_PICKUP_DELAY && dense.pickup_delay == 0 {
            stepped.push(Edge::Pickable);
        }
        if events.despawn {
            stepped.push(Edge::Despawn);
        }
        stepped.sort_by_key(|edge| edge.kind());
        assert_eq!(sparse, stepped, "tick {t}: the certificate's events and the law's differ");
        assert!(!events.crossed_block_boundary, "tick {t}: a resting body crosses no boundary");
    }

    assert_eq!(dense.age, LIFETIME, "the walk ends where the certificate said it would");
    assert!(dense.pickup_delay == 0, "and the item has been pickable since tick forty");
}

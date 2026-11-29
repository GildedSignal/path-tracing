# Wave 6: the crowd index relocates, and the kind is five rows

Owned: `engine/law/src/entity_contact.rs`, `engine/law/src/shapes.rs`. Branch `w6/crowd`, base
`vibe/untangle-yarn-duplicates` @ `3c1a3c9d`. Four commits, nothing pushed, `sim.rs`, `world.rs`,
`basis/cell.rs`, `tests/jar.rs`, `map/`, `scripts/` untouched.

| file | base | now | Δ |
|---|---|---|---|
| `entity_contact.rs` | 556 | 625 | +69 |
| `shapes.rs` | 486 | 483 | −3 |
| **both** | **1,042** | **1,108** | **+66** |

`PER_FILE=1 perl scripts/law-lines.pl`, which excludes `#[cfg(test)]`; I verified the skip fires in
both files (counting each truncated before `#[cfg(test)]` gives the same number). The `+66` is the
relocatable grid — see the `Bought:` lines on `908f83cb` and `6e7540ad`. Five witnesses are new.

| commit | what | rows |
|---|---|---|
| `785c9846` | `Aabb::is_nonempty_finite` (the bin-a-box predicate, twice → once) + a view derefs to its shape + one flag constructor | `--lib` 101, jar 21 |
| `908f83cb` | **the relocatable crowd grid** — `relocate(i) = unlink(i) + bin(i)` | `--lib` 102, jar 21 |
| `6e7540ad` | **five contact rows for six kinds**, `Minecart`/`Other` settled | `--lib` 103, jar 21 |
| `151af4fe` | **the ten disagreement bodies**, as a table | `--lib` 105, jar 21 |

Replay: `--test replay -- --skip event_face` gives 30 passed, 5 ignored; `event_face` run alone
gives **1 passed in 389 s** — it is slow because four orphaned replay harnesses from a killed
foreground attempt were competing for the machine, which is also why it took 389 s where wave 5 saw
255 s. Together: **31 passed, 0 failed, 5 ignored.**

## 1. The relocate: a tick is O(N), not O(N²)

### The generator, in a form a programmer could write

```
Grid = ( sections: [[i32;3]; N],          # one section per body, packed 12 B
         next:     [u32; 4N],             # bucket lists, slot = body*4 + k
         prev:     [u32; 4N],
         slot_bucket: [u32; 4N],
         spans:    [u8; N],               # 0 = nowhere, 1..4 = cells, 255 = oversized
         heads:    [u32; buckets],
         large:    [u32] )

SLOTS = 4        # a box spans at most 2x2 of the 2x2-block XZ cells
NO    = u32::MAX

bin(i):                                  # where body i lives — the ONLY place that decides
    sections[i] = section(entity[i].position)
    if not is_nonempty_finite(entity[i].aabb): return            # 0: in no bucket, on no list
    cells = cell_span(entity[i].aabb)                            # 2x2-block XZ, inclusive
    if |cells| > SLOTS: spans[i] = 255; large += i; return
    k = 0
    for cell in cells: link(i, k++, bucket(cell))
    spans[i] = k

unlink(i):                               # O(1) per slot: doubly-linked, so no search, no shift
    span = spans[i]; spans[i] = 0
    if span == 255: large.swap_remove_at(i); return
    for k in 0..span:
        s = i*4 + k; b = slot_bucket[s]; p = prev[s]; q = next[s]
        if p != NO: next[p] = q else: heads[b] = q
        if q != NO: prev[q] = p
        slot_bucket[s] = next[s] = prev[s] = NO

rebuild(entities):  bump generation; clear heads/large; for i in 0..N: bin(i)      # O(N)
relocate(i):        unlink(i); bin(i)                                             # O(1)

query(m) -> out:                          # read-only: &self
    if not is_nonempty_finite(aabb[m]): return []
    frame = widen(aabb[m])                # sections (-2,-4,-2, +2,0,+2), the plain box tested
    route = if spans[m] in 1..4 then heads[slot_bucket[m*4+k]] for k < spans[m]
            else                  then probe cells of aabb[m]          # wide mover: no list of its own
    for slot in route: consider(slot / 4)
    for j in large: consider(j)                                        # oversized: in no bucket
    sort out by (sx, mojang_section_zy_key(sy,sz), j); dedup           # j unique => exact
```

`consider` is the one filter all three routes feed: widened section box → `intersects` → `pushable_by`.
The order is the key at the end, which is why a bucket's internal order never matters — and that is
what lets re-binning append anywhere in a list. `hash_key`/`mojang_section_zy_key`/`section_coord`
are unchanged from the prevision.

### Why it is safe

**`relocate` and `rebuild` are one implementation, not two that must agree**: `relocate` is
`unlink` + `bin`, and `rebuild` is `bin` over every body. There is no second binning rule to drift.

`relocate_one_body_equals_rebuilding_the_whole_index` moves 27 bodies one at a time in tick order
and compares **every** mover's list against a fresh `rebuild` of the same data, across cell
crossings, section crossings, a bucketed body becoming oversized, an oversized body becoming
bucketed, and a body a broad phase cannot bin. `rebuild` is in turn judged by
`spatial_crowd_index_is_bit_identical_to_mojang_section_order` against the literal O(N²) scan, so
`relocate` inherits that oracle without a third one.

**Ablated, and it bit.** Deleting the `unlink` moves an answer: mover 24 loses body 23
(`[6,7,8,13,21,22,26,12]` → `[6,7,8,21,22,26,12]`). The mechanism is worth writing down because it
corrects wave 5: I claimed a stale bucket entry "can only widen reachability". That is true only
while slots are **not reused**. Here they are reused (`slot = body*4 + k`), so overwriting a
reused slot's `next` while it is still linked in an old bucket *truncates that bucket's chain* and
loses bodies. The unlink is therefore load-bearing for correctness, not for tidiness.

### What it bought, measured

`bench_relocate_against_rebuild_per_mover` (`--release --ignored --nocapture`), one tick of N
movers over N bodies, both ways — the query is inside both columns:

| N | rebuild per mover | rebuild once + relocate per mover | ratio |
|---|---|---|---|
| 4,096 | 306,431 ns/mover | 9,541 ns/mover | **32.1×** |
| 8,192 | 510,567 ns/mover | 21,301 ns/mover | 24.0× |

The work removed is 297 µs/mover at 4k and 490 µs/mover at 8k: it grows with N, which *is* the
quadratic. The ratio does not double per doubling because the query is inside both columns and the
arena was widened with N — so read the removed-work column, not the ratio.

Resident state also falls: sections 24 → 12 bytes per body (the tuple's `u64` padding goes, and
`mojang_section_zy_key` is derived where order is decided), and `entries` — one `usize` per
(body, cell) pair, up to 32 bytes per body — is gone. Per-body index state is now **61 bytes
fixed**: sections 12 + `next`/`prev`/`slot_bucket` 16 each (4 slots × u32) + spans 1.

### The call-site patch — `sim.rs`, which is not mine

`sim.rs:2344` opens `for i in 0..living_len`; the body **moves** entity `i` at 2366 (`settle` on
`em.position`) and then rebuilds the index at 2383 and queries at 2384. That interleaving is
vanilla's — `aiStep` = travel then `pushEntities`, in spawn order — so it is behaviour and a hoist
is wrong. The patch is:

```rust
        // before the loop: the index is built once, from the positions at tick start
        let mut crowd_idx = std::mem::take(&mut self.crowd_index);
        contacts.clear();
        for e in &self.living_entities { contacts.push(e.as_contact_entity()); }
        for &bi in &active_boats {
            let b = &self.boats[bi].body.boat;
            contacts.push(ContactEntity::boat(b.position, b.velocity));
        }
        crowd_idx.rebuild(&contacts);

        for i in 0..living_len {
            {
                // ... unchanged motion block (2345..2373) ...
            }
            // per-entity pushEntities in spawn order
            contacts.clear();
            for e in &self.living_entities { contacts.push(e.as_contact_entity()); }
            for &bi in &active_boats { /* unchanged */ }
            crowd_idx.relocate(&contacts, i);          // <-- was: rebuild(&contacts)
            crowd_idx.query_pushable(&contacts, i, &mut neighbor_idx_scratch);
            // ... unchanged ...
        }
        self.crowd_index = crowd_idx;
```

Two things to keep exact when this is applied:

1. **`contacts` must still be rebuilt per mover** — it carries `velocity`, which the pushes write
   back, so it is not the index. Only the *index* is hoisted. Its 120 bytes × N is a separate
   allocation and a separate defect.
2. **`relocate(&contacts, i)` must come after the motion block and before the query**, because the
   index must hold body `i`'s post-move box when mover `i` asks. Body `i` is the only body that
   changed since the previous relocate: `push_pair` writes velocity only, and `bin` reads
   `position` and `aabb` only.
3. The boat arm is unchanged — boats enter `contacts` as candidates, never as movers, so nothing
   relocates them; if that ever changes they need one `relocate` each, the same way.

I could not verify the patch's rows without editing `sim.rs`, which this lane may not do. The
in-file witness proves the property the patch relies on: *a relocated index answers exactly as a
rebuilt one, for every mover, for the sequence of moves a tick makes.*

## 2. The kind row: five rows for six kinds

`isPushable`, `canBeCollidedWith`, `push(Entity)` and "does this kind run `pushEntities` at all"
were four independent `match`es over the same six kinds; three were the same partition. They are
one table now — `ContactRow { live, solid, push }` in `entity_contact.rs`.

**`Minecart` and `Other` are one row, and that is the answer to the question wave 5 left open:**

- the jar declares `AbstractMinecart` overriding `push`, `isPushable` and `canCollideWith` relative
  to `Entity` (the declaration lists are quoted from `ScanOverriders` over `server-26.2.jar`, in the
  doc comment above `ContactKind`);
- on the three columns this table carries, those overrides land on the **same value**, so they are
  one row — not two rows that happen to match;
- the one fact that does separate them, `canCollideWith`, **is not implemented anywhere in the law**:
  `grep -rn canCollideWith law/` finds one doc comment and nothing else. No function, no column, no
  witness;
- neither kind is constructed anywhere in this repo — `law`, `gpu`, `mind`, `tests` — except inside
  the in-file test. (`sim`'s `as_contact_entity` hard-codes `ContactKind::Living`, `sim.rs:439`.)

So: six kinds, five rows. Re-splitting them is one column away if `canCollideWith` is ever ported;
until then a second row is a claim with nothing behind it. `the_contact_row_is_the_class_tree` pins
the merge with `assert_eq!(Minecart.index(), Other.index())`, and ablating it (splitting into two
rows) fails by name — `left: 4, right: 5`.

## 3. Known disagreement: the ten bodies

`ShapeView::intersects` finds its overlap cells with `overlap_range` (the
`IndirectMerger.forMergedIndexes` port, `shapes.rs:542`); `ShapeView::collide_report` finds the same
cells with `find_index` ± 1 (`shapes.rs:430`). Two index searches over one set of planes, and they
**do not agree**. Re-measured on this base, every `shapes.tsv` shape against 83,470 bodies (the
row's own body, plus a body landing on every plane of the shape at offsets `0, ±1e-7, ±1e-8, ±0.5`):

> **exactly 10 disagree, every one at a ±1e-7 plane offset, always `overlap_range` = false,
> `find_index` = true.** The `find_index` form is strictly the more permissive at the epsilon.

| # | `shapes.tsv` row | body (min.x, min.y, min.z, max.x, max.y, max.z) bits | overlap_range | find_index |
|---|---|---|---|---|
| 1 | 11 | `bfe3ffffca501aca, 3ff3…, 3fe6…, 3fd800006b5fca6b, 4007e6666…, 3ff49999a…` | false | true |
| 2 | 42 | `bfd4…, 3fe2…, bfe7ffffca501aca, 3fd266668…, 4002e6666…, 3fd000006b5fca6b` | false | true |
| 3 | 104 | `bfe7ffffca501aca, 3fd4…, bfe4…, 3fd000006b5fca6b, 4000e6666…, bf999998…` | false | true |
| 4 | 290 | `3fec000035afe536, 3fe8…, 3fd4…, 3ffe00001ad7f29b, 400466666…, 3fed33334…` | false | true |
| 5 | 371 | `3fec000035afe536, 3ff0…, bfe2…, 3ffe00001ad7f29b, 400666666…, 3fa33334…` | false | true |
| 6 | 416 | `3e7ad7f29ac00000, 3fd0…, 3fd0…, 3ff000001ad7f29b, 400066666…, 3feb33334…` | false | true |
| 7 | 444 | `3fc0…, 3fe6…, bfe3ffffca501aca, 3fe733334…, 4003e6666…, 3fd800006b5fca6b` | false | true |
| 8 | 461 | `3fe8000035afe536, 3fd8…, bff2…, 3ffc00001ad7f29b, 400166666…, bfe0ccccc…` | false | true |
| 9 | 464 | `bfc0…, 3fe0…, c001fffff29406b2, 3fde666680…, 400266666…, bff3ffffe5280d65` | false | true |
| 10 | 466 | `3fb0…, c000fffff29406b2, bfe2…, 3fe533334…, bff1ffffe5280d65, 3fa33334…` | false | true |

The full 64-bit patterns are in `shapes.rs::known_disagreements::DISAGREEMENTS` (elided `…` here
only for the table's width). Two tests carry it: `ten_bodies_where_the_two_overlap_searches_disagree`
pins both answers per body, and `the_corpus_holds_exactly_ten` re-derives the whole set from the
corpus and asserts the vector equals the table — so a *new* disagreement cannot appear unnoticed.

Why this is not a fold: `world.rs` and `core.rs` call `intersects` with body corners that land on
exact planes, so the epsilon is reachable, and the two forms disagree exactly there. It is the same
question `rays.tsv` decides for `basis::ray`, and it belongs with that lane.

## Rows, with provenance — what each one is evidence *for*

Provenance matters here, because two of these are Mojang and three are ours.

| row | count | provenance | what it can prove |
|---|---|---|---|
| `E_BOAT_CROWD` (`world_sim.tsv`, `jar_world_sim`) | 8 | **Mojang** — server capture, `ServerLevel` coupled multi-tick | eight boats pushed through a crowd, tick by tick: the push order and the resulting velocities |
| `SHULKER_PUSH` (`world_items_vehicles.tsv`, `jar_world_items_vehicles`) | 1 | **Mojang** — server capture | the shulker absorbs a push (`push = Never` cell) |
| `shapes.tsv` (`jar_collision_corpus`) | 1,024 | **Mojang** — 26.2 jar collision oracle | `VoxelShape::intersects` and `sweep::shapes` |
| `intersections.tsv` / `rays.tsv` | 512 / 512 | **Mojang** — jar | `basis::ray` (not this lane's code) |
| `crowd_witness::*` in-file | — | **ours** — `against_mojang` is a literal O(N²) section scan re-derived from the dossiers | self-consistency: the order rule, the three routes, and `relocate ≡ rebuild`. **Not** Mojang's bytes |
| `known_disagreements::*` in-file | 10 | **ours** — the shapes are Mojang's, the fifty bodies per shape are a generator we wrote | a divergence in our own two index searches |

The honest summary: the *rule* (push order, `pushable_by`, `can_be_collided_with`) is witnessed by
Mojang on 9 rows; the *index* that implements it is witnessed only by our own O(N²) re-derivation.
That gap is unchanged by this wave and is the reason to keep `against_mojang` literal.

## What still cannot be binned

- **A zero-volume box.** `Aabb::intersects` is a strict interval overlap, so a body empty on an axis
  and inside a mover *does* intersect it, and the literal scan counts it; `bin` refuses it, so the
  index is one neighbour short. No vanilla entity has a zero-volume AABB (`EntityDimensions` widths
  are positive), so **no row can decide it**. Recorded in
  `boxes_a_broad_phase_cannot_bin_are_in_no_bucket` with both sides asserted, and the oracle was
  left literal rather than taught to skip what the index cannot bin. Found while writing that
  witness: `Aabb::new` **sanitises NaN away** (`f64::min`/`f64::max` ignore it), so `Aabb::new(NAN,
  ..)` is silently a zero-volume box; only `Aabb::ordered` builds a genuinely non-finite one.
- **A non-finite box** is binned by nobody and found by nobody, and the two agree — because a NaN
  box intersects nothing. That case is fine; it is the zero-volume one that is undecided.
- **A box wider than four 2×2 cells** is on `large_entities` and is a candidate for every mover.
  Correct, but O(|large|) per query: a world of wide bodies degrades the index to a linear scan.
  Nothing in the law makes a body wide today (`ContactEntity` boxes come from
  `EntityDimensions`), so this is a shape of the type, not a measured cost.

## For another lane

- **`sim.rs`**: the patch in section 1. This is the whole value of the wave; without it the grid
  still relocates but nobody calls it. `sim.rs` also rebuilds `contacts` (120 bytes × N) per mover —
  a separate defect, still quadratic, and *not* fixable by the same hoist (see the note in §1).
- **`sim.rs` + `world.rs`**: `collect_world_collisions` (`sim.rs:1891`) builds a `Vec<VoxelShape>`
  per body per tick, and each `VoxelShape::boxes(&[b])` for a moving-piston box (`sim.rs:1909`,
  `1922`) is 3 `Vec<f64>` + 1 `Vec<bool>` + an `Arc` — four allocations per box. `sweep::world`
  (`basis/sweep.rs:105`) already streams the same colliders borrowed into a 32-slot inline buffer.
  The fix is to override `visit_collisions` on `SimWorld` and delete `collect_world_collisions` +
  `collide_with_shapes`. One thing my file would have to give it: a `SharedCollider` that is a bare
  `Aabb`, because `piston::box_at`'s arithmetic cannot be decomposed into (local shape + offset)
  without changing rounding. I did not add it — nothing in these two files would use it, and dead
  law is worse than a note.
- **`entity_contact.rs`, for whoever owns it next**: `VoxelShape::collide` (`shapes.rs:361`) still
  has no caller anywhere in the repo. Three code lines of public API duplicating `view().collide()`.
  `can_be_collided_with` still has no caller outside its test — it is the `solid` column now, so it
  is cheap to keep and cheap to wire. `clearance` (`entity_contact.rs:14`) is the entity/block fold
  already written in one line and has one caller (`block_hooks.rs:259`).
- **`attributes`/`scale`**: the yardstick overcount I reported in wave 5 was fixed on this base
  (`2261fc29`), so the `law 17,4xx code lines` figure in `map/now.md` and `README.md` now counts
  law body. Nothing owed here.

## Where the wave-5 claims did not survive contact

Two, both now corrected in code and in this report, and neither is a row that moved:

1. **"A stale bucket entry can only widen reachability"** — false once slots are reused. Wave 5 used
   it to argue that `relocate` need not unlink. It unlinks, and the ablation above shows why.
2. **Per-body index state "37 bytes"** — it was up to 73: I counted `entries` as one `usize` per
   body when it is one per (body, cell) pair, up to four. The 61 bytes now claimed is measured from
   the field types, not from a run.

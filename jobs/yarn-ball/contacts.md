# The contacts: a box a broad phase can bin, and a crowd whose order is a key

Owned: `engine/law/src/entity_contact.rs`, `engine/law/src/shapes.rs`. Branch `w5/contacts`,
five commits, nothing pushed, `sim.rs` / `world.rs` / `map/` / `scripts/` untouched.

| file | before | after | Δ |
|---|---|---|---|
| `entity_contact.rs` | 556 | 548 | −8 |
| `shapes.rs` | 486 | 483 | −3 |
| **both** | **1,042** | **1,031** | **−11** |

`PER_FILE=1 perl scripts/law-lines.pl`. Both figures are law body, not test log: I verified the
script's `#[cfg(test)]` skip fires in these two files (counting the file truncated before
`#[cfg(test)]` gives the same number as counting it whole). See the last section — that skip does
*not* fire everywhere.

## The hypothesis, answered

**Both files are one mechanism, with one seam that is still two.**

The box side already agrees with itself, and this is landed:

| name | what it is | where |
|---|---|---|
| `Aabb` | one box | `shapes.rs:94` |
| `VoxelShape` | a cell's box **set**: shared planes + a full-cell bitset | `shapes.rs:261` |
| `ShapeView` | that set **plus a world offset**, borrowed, no allocation | `shapes.rs:379` |
| `SharedCollider` | the same, owned cheaply enough to stream into a fixed inline buffer | `shapes.rs:388` |
| `sweep::Boxes` | the one visitor; `[VoxelShape]`, `[SharedCollider]` and a `World` all implement it | `basis/sweep.rs:37` |

So "a block's boxes" and "an entity's box" differ by **the caller, not the type**: a body is a
`ShapeView` over a one-box shape (or a bare `Aabb`), a cell is a `ShapeView` over a many-box shape
at a cell offset. Fold 4 made the type say that out loud: a view *derefs* to its shape, so the
cell grid, the emptiness and the flags are one definition, and `coord` — the one accessor an
offset changes — is the only thing a view adds.

**The seam that is not one mechanism, measured.** `ShapeView::intersects` (`shapes.rs:522`)
finds its overlap cells with `overlap_range` (`shapes.rs:542`, the
`IndirectMerger.forMergedIndexes` port), while `ShapeView::collide_report` (`shapes.rs:444`) finds
the same cells with `find_index` (`shapes.rs:430`) ± 1. Two index searches over the same planes.
I ran both against every `shapes.tsv` shape and 83,470 bodies (its own row body, plus a body
landing on every plane of the shape at offsets `0, ±1e-7, ±1e-8, ±0.5`):

> **10 of 83,470 disagree, every one at a ±1e-7 plane offset, always `merge = false, find = true`.**

The `find_index` form is strictly more permissive at the epsilon. `world.rs` and `core.rs` call
`intersects` with body corners that land on exact planes, so this is **not** a safe fold. It is
the same epsilon question `rays.tsv` decides for `basis::ray`, and it belongs with that lane.
Not folded.

**The crowd is not a box set, and should not be forced into one.** A box set answers *"is any box
here"*; the crowd must answer *which* body, and *in what order*. So its state is boxes + identity
+ a total order — and the order is data, not code:

```
section(j) = ( floor(p.x) >> 4, floor(p.y) >> 4, floor(p.z) >> 4 )      # sx, sy, sz signed
key(j)     = ( sx, ((sz & 0x3FFFFF) << 20) | (sy & 0xFFFFF), j )        # signed sx, then masked (z,y), then index
```

`j` is unique, so `key` is a *strict* total order: two equal keys are the same body reached
through two buckets, which is why `dedup` is exact and why nothing in the query decides order any
more. That is the "the ordering is a row (index order) rather than code" question: **yes, now.**

## The generator, in a form a programmer could write

```
Crowd = ( boxes: [Aabb; n], sections: [[i32;3]; n], grid: CSR over 2x2-block cells, large: [j] )

build(boxes, pos):                                   # once per tick, not once per mover
    for j:
        sections[j] = section(pos[j])
        if not is_nonempty_finite(boxes[j]):  continue        # in no bucket, on no list
        if span_cells(boxes[j]) > 4:          large += j; continue
        for cell in cells_of(boxes[j]): counts[cell] += 1
    offsets = prefix_sum(counts); cursors = offsets
    for j: for cell in cells_of(boxes[j]): entries[cursors[cell]++] = j      # entity order

query(m):                                            # read-only: &self, no scratch in the type
    out = []
    if not is_nonempty_finite(boxes[m]): return out
    box = ( section(m.x-2, m.y-4, m.z-2) .. section(m.x+2, m.y, m.z+2) )     # asymmetric, Mojang's
    scan(ids):  for j in ids where j != m:
                    if sections[j] outside box:              continue
                    if boxes[m] intersects boxes[j]
                       and pushable_by(m, j):                out += j
    if bucket_count(m) > 0: for c in buckets_of(m): scan(entries[c])         # dense route
    else:                   for c in cells_spanning(m): scan(entries[c])     # probe route
    scan(large)                                                              # oversized route
    sort out by key; dedup                                                   # j unique => exact

push(m, out):                                        # vanilla's commit order
    if not (live(m) and in_push_entities(m)): return
    cram = max > 0 and len(out) >= max and roll(m) == 0 and standing(out) >= max
    for j in out: do_push(receiver = j, pusher = m, same_vehicle(m, j))

do_push(r, p):  match row(r).push of
                  Never          -> ()                            # Shulker.push @0, bare return
                  Boat           -> if p.min.y <= r.min.y { pair(r, p) }   # boat-vs-boat uses strict <
                  Sleeping       -> if not r.sleeping { pair(r, p) }
                  Always         -> pair(r, p)
```

and the contact table, one row per kind (`entity_contact.rs:80–107`):

| # | kind | `live` | `solid` | `push` |
|---|---|---|---|---|
| 0 | `Living` | ✓ | `Never` | `Sleeping` |
| 1 | `Boat` | · | `Always` | `Boat` |
| 2 | `Shulker` | ✓ | `Alive` | `Never` |
| 3 | `HappyGhast{baby}` | ✓ | `Grown` (`alive && !baby`) | `Sleeping` |
| 4 | `Minecart` | · | `Never` | `Always` |
| 5 | `Other` | · | `Never` | `Always` |

`live` is `isPushable`'s life-flag gate **and** "this kind runs `pushEntities` as a mover" — one
fact that was previously two partitions kept in step by hand.

## The folds, and the rows that judge each

| # | commit | fold | lines | rows |
|---|---|---|---|---|
| 1 | `eaa340ed` | the collidable-box predicate, twice in `entity_contact`, is one `Aabb::is_nonempty_finite` | `entity_contact` 556→542, `shapes` 486→492 | `--lib` 100, `--test jar` 21 (`shapes.tsv` 1,024, `intersections.tsv` 512, `rays.tsv` 512, `E_BOAT_CROWD` 8, `SHULKER_PUSH` 1) |
| 2 | `c083afb8` | `query_pushable` is `&self`, `hit_scratch` leaves the type, sections pack to `[i32;3]`, the order is one key sorted in place | 542→535 | + new `one_index_serves_every_mover_in_any_order`; `--lib` 101, jar 21, replay 30 |
| 3 | `ef15e423` | one `ContactRow` per kind replaces `is_pushable` + `can_be_collided_with` + `do_push` + the mover gate | 535→548 | + new `the_contact_row_is_the_class_tree`; `--lib` 102, jar 21 (incl. `SHULKER_PUSH`), replay 30 |
| 4 | `41dfdfa7` | a view derefs to its shape; `boxes` and `moved` share one flag constructor | `shapes` 492→483 | `--lib` 102, jar 21 (`shapes.tsv` 1,024), replay 30 |
| 5 | `7e8dbde9` | witness for the bins-a-box gate, and the divergence it found | 0 | + new `boxes_a_broad_phase_cannot_bin_are_in_no_bucket`; `--lib` 103, jar 21, replay 30 |

Replay during the work is `-- --skip event_face` (pre-existing 60 s+). The **full** `--test replay`
was also run once at the end on the finished branch: **31 passed, 0 failed, 5 ignored, 254.9 s**,
`event_face` included.

**Ablations I ran, so the witnesses are known to bite.** Fold 3: setting the shulker row's `push`
to `Always` fails `!moved(ContactKind::Shulker, false)` by name; setting the boat row's `solid` to
`Never` fails the `solid` column equality. Fold 2's new witness asks every mover twice through one
index and compares both against the literal O(N²) section scan; the scan was factored out of
`against_mojang` into `mojang_hits` so the push order and the index being read-only are judged by
one reference instead of two.

## The three biggest reductions, ranked

**1. The crowd index is one read-only fact (`c083afb8`).** −7 code lines, and the only change here
that is about scale rather than prose. `query_pushable` took `&mut self` for exactly one reason:
to hold the hit list in `self.hit_scratch`. That made a built index unshareable, and it made the
order a list of tuples rather than a rule over data. Now the caller's vector is the only list,
sorted in place by `key`, and the index is a fact about where the bodies are.
*Safe because* the order is the same function of the same data (`(sx, zy, j)` on unique `j`, so
`sort_unstable_by_key` and `sort_unstable` of materialised tuples cannot differ), and
`one_index_serves_every_mover_in_any_order` pins both directions against the literal scan.
*Could make it unsafe:* a caller relying on the query refreshing a field of the index — none does
today; or `dedup` on `j` if `j` were ever not unique.

**2. The contact table (`ef15e423`).** +13 code lines, and worth it. `isPushable`,
`canBeCollidedWith`, `push(Entity)` and "does this kind run `pushEntities`" were four independent
`match`es over the same six kinds; three of them were literally the same partition. The kind is
now a row, so a new kind is one line instead of four arms in four places — and writing it down
immediately showed that `Minecart` and `Other` have byte-identical rows, i.e. one of the two kinds
is deleteable if the jar agrees. `baby` is the only datum left on the kind.
*Safe because* `the_contact_row_is_the_class_tree` asserts all three columns for every kind plus
the four gates of `isPushable` per living kind, and two independent row-cell ablations fail it by
name.
*Could make it unsafe:* a jar override I cannot see that separates `Minecart` from `Other`, or a
future kind needing a fact the three columns cannot express (it would have to become a fourth
column, which the row makes obvious rather than hidden).

**3. A view is its shape (`41dfdfa7`).** −9 code lines. `ShapeView` re-declared `sizes`,
`is_empty`, `is_full` and `sizes` as delegates to the shape it already borrows; `Shapes.create`
and `VoxelShape.move` each recomputed `empty`, `block`, `within_cell` and `single` from the same
planes. One `Deref` and one `ShapeData::of`.
*Safe because* the 1,024 `shapes.tsv` rows judge `intersects` and `sweep::shapes`, and the
in-file `single_box_collide_equals_general_path` runs 96 trials × 4 bodies × 3 axes × 10
distances against the general path.
*Could make it unsafe:* `Deref` resolution — a future `view.moved(v)` would silently resolve to
`VoxelShape::moved` returning an owned shape where the caller meant the lazy view. Nothing calls
it today; it is the one trap in that fold.

## What `sim.rs` and `world.rs` should own

I did not touch either. These are the scale items, and the first one is the reason this section
exists.

### The crowd index is rebuilt once per mover — and the obvious fix is *wrong*

`sim.rs:2375` rebuilds `contacts` (n × **120 bytes**, measured `size_of::<ContactEntity>()`), and
`sim.rs:2383` rebuilds the index, both **inside** `for i in 0..living_len` — whose body also *moves*
entity `i` (`settle`, `sim.rs:2366`). So at iteration `i` the index reflects positions `0..=i`
post-move and `i+1..n` pre-move. That interleaving is vanilla's (`aiStep` = travel then
`pushEntities`, in spawn order), so it is behaviour, not an accident.

**Consequence: hoisting `crowd_idx.rebuild(&contacts)` above the loop is not bit-identical.** A
body that moved at iteration `j` would be binned by its pre-move section. It looks like a 3-line
win and is not one.

`rebuild` (`entity_contact.rs:477`) is six `O(n)` passes: `entity_sections` push, `entity_buckets`
resize, `entity_bucket_lens` resize, the bucket scatter, `offsets` prefix sum over buckets, the
`entries` scatter. Called per mover that is `O(n²)` per tick — at 10⁹ bodies, ~10¹⁸ index writes.

**The fix that is bit-identical**, and it needs both files:
1. `sim.rs`: `rebuild` once before the loop; after the `settle` at 2366 and before the query at
   2384, `crowd_idx.relocate(&contacts, i)` — one entity's section and boxes changed, since
   `push_pair` writes `velocity` only, and the index reads `position` and `aabb` only.
2. `entity_contact.rs`: a `relocate` that only *inserts* into the new cells. **Never removing the
   stale entry is safe and is the whole trick:** the scan re-tests `sections[j]` against the
   widened box, and the literal reference is "every `j` whose section is in that box". So extra
   reachability can only produce a superset, never a wrong or short list; only the insertion into
   the new cells is load-bearing. That makes `relocate` O(1) — except that a flat CSR bucket
   cannot grow, which is why this needs the index shape to change (per-bucket linked lists:
   `head[b]` + `next[slot]`, with bucket-internal order irrelevant precisely because the emit
   order is `key(j)`).

Index state today, measured: `entity_sections` 12 B + `entity_buckets` 16 B +
`entity_bucket_lens` 1 B + `entries` 8 B = **37 B per body, 37 GB at 10⁹**. `entries` could be
`u32` (−4 B/body) behind a documented `n < 2³²`, and `contacts` in sim is another **120 GB at
10⁹**. I did not take the `u32` change: it needs a precondition asserted in a caller I do not own.

### `sim.rs` builds a `Vec<VoxelShape>` per body per tick

`sim.rs:1891 collect_world_collisions` starts from `self.world.collisions(..)`
(`world.rs:512`, the *owned* form of `visit_collisions`) and then pushes
`VoxelShape::boxes(&[b])` for every moving-piston box (`sim.rs:1909`, `sim.rs:1922`). Each of
those is 3 `Vec<f64>` + 1 `Vec<bool>` + an `Arc` — **four heap allocations per box, per body, per
tick**.

The borrowed route already exists: `sweep::world` (`basis/sweep.rs:105`) streams
`visit_collisions`, holding up to 32 `SharedCollider`s inline and falling back to a second
streamed pass past 32. `sim.rs:2097` and `sim.rs:2363` use the owned route because the piston
boxes are *computed*, not stored.

**The fix belongs to `sim.rs` + `world.rs`:** override `visit_collisions` on `SimWorld` to stream
the world's colliders *and* the piston boxes, then delete `collect_world_collisions` and
`collide_with_shapes`. One thing my file would have to give it: a `SharedCollider` that is a bare
`Aabb` rather than a `VoxelShape`, because `piston::box_at`'s arithmetic cannot be decomposed into
(local shape + offset) without changing rounding. I did not add it, because nothing in my two
files would use it — dead code in the law is worse than a note here.

### Smaller things, for whoever owns them

- **`VoxelShape::collide` (`shapes.rs:361`) has no caller at all** — not in `src/`, `tests/`,
  `bot/`, `server-mod/`. Three code lines of public API that duplicate `view().collide()`. Delete
  it if his game does not call it; I did not, because I cannot see his game.
- **`can_be_collided_with` (`entity_contact.rs:294`) still has no caller outside its test.** It is
  now the `solid` column, so it is cheap to keep and cheap to wire: the settle cascade and
  `clearance` both want it.
- **`clearance` (`entity_contact.rs:14`) is the entity/block fold already written in one line:**
  `world.no_collision(bounds, ctx) && !bodies.any(|b| b.intersects(bounds))`. One caller,
  `block_hooks.rs:259`. Folding it onto `Boxes` would make "is this space free" one question over
  one visitor, but it interleaves a streaming world with a slice of bodies for no gain until the
  crowd index owns entity boxes. Then it is free.
- **`ensure_table_capacity` (413) and `get_or_insert_bucket` (427) are two growth algorithms for
  one hash table.** The first resizes and *loses* every live slot — correct only before any
  insert, which is exactly how `rebuild` uses it; the second re-probes live slots into a new
  table, which is the only thing that can grow mid-rebuild. One `grow(preserve: bool)` would be
  one mechanism. I left both: the distinction is what makes each correct, and it is carried by a
  comment and a call order, which is fragile — worth a comment-length fold by someone who can
  re-verify the load factor behaviour.

## Witness gaps, named before they bite

- **The zero-volume box: the index and the literal scan disagree.** `Aabb::intersects` is a strict
  interval overlap, so a zero-volume body inside a mover *does* intersect it, and the literal scan
  counts it; `rebuild` refuses to bin it, so the index is one neighbour short. No vanilla entity
  has a zero-volume AABB (`EntityDimensions` widths are positive), so **no row can decide it**.
  `boxes_a_broad_phase_cannot_bin_are_in_no_bucket` (`7e8dbde9`) records both sides so the choice
  cannot be made silently, and the oracle was left literal rather than taught to skip what the
  index cannot bin. Also found while writing it: `Aabb::new` **sanitises NaN away**, because
  `f64::min`/`f64::max` ignore it — so `Aabb::new(NAN, ..)` is silently a zero-volume box. Only
  `Aabb::ordered` can build a genuinely non-finite box.
- **The crowd is witnessed by 9 tsv rows, not by none.** No `--test jar` *function name* mentions
  the crowd (0 of 21), which is what `pushpath.md` saw, but the rows are there inside
  `jar_world_sim`: `E_BOAT_CROWD` 1–8 in `world_sim.tsv` (eight boats pushed through a crowd, tick
  by tick) and `SHULKER_PUSH` in `world_items_vehicles.tsv` (the shulker that absorbs a push,
  i.e. the `push = Never` cell of its row). Those nine rows judge every fold here that touches
  `do_push`. `shapes.tsv` (1,024 rows) pins `intersects` and `sweep::shapes`;
  `intersections.tsv` and `rays.tsv` pin `basis::ray`.
- **`perf_core` is not a controlled A/B, so I am not calling it a measurement.** Three runs gave
  `parade_2block` 90.8–101.6 ns/entity and `dense_clusters8` 238.6–301.4 ns/entity; wave 1
  recorded 95–127 and 254–340 for the same rows before this session's edits. My range is at or
  below that band, so no regression is visible — but the machine was compiling other lanes.

## The yardstick is overcounting the law by 1,443 code lines

`scripts/law-lines.pl` says in its header that it counts "non-blank, non-comment, outside
`#[cfg(test)]` items". Its `#[cfg(test)]` skip silently fails in six files, whose in-file witness
logs are therefore counted as law. Measured by counting each file truncated immediately before its
first `#[cfg(test)]`:

| file | yardstick | law body | counted test lines |
|---|---|---|---|
| `core.rs` | 815 | 137 | **678** |
| `mining.rs` | 518 | 137 | **381** |
| `basis/ray.rs` | 166 | 36 | **130** |
| `combat.rs` | 382 | 275 | **107** |
| `player.rs` | 270 | 169 | **101** |
| `codec.rs` | 272 | 226 | **46** |
| | | | **1,443** |

So the quoted `law 17,440 code lines` is ~15,997 of law plus 1,443 of test log. `inventory.md`
noticed the effect but put it down to the script's design; it is a bug in the skip, and it is the
one number the map and `README.md` both quote. My two files are clean (verified above), so the
1,042 → 1,031 figure is law body. `scripts/` is the integrator's, so: this is a report, not an
edit. A fix would be to count braces on the raw line rather than on the comment-and-string-stripped
one, or simply to require `mod … {` on the next non-blank line.

Two of my commit bodies quote a yardstick total (`17,432` in `41dfdfa7` and `7e8dbde9`); the
correct cumulative figure at that commit is `17,440`. I subtracted fold 4's 9 before adding fold
3's 13. The per-file figures above are the ones to trust.

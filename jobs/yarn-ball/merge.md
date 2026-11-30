# merge.md — four `entity_contact.rs`, settled into one, and the plate off the world scan

Lane `w5-contacts` → `w6-crowd` → `w9-canonical`. Branch **`w9/canonical`** off session HEAD
`d844185e`: `8bd060bd` (the canonical crowd + substrate) and `36337ab5` (the plate). Never pushed.

---

## 1. The three-way diff, verdict

The four things gate named are **blobs of one file**, not commits:

| blob | where it lives | code lines | status |
|---|---|---|---|
| `bd3225f0` | base, `d844185e:engine/law/src/entity_contact.rs` (also `9a56d9f4`) | 556 | **base** |
| `2a88b77e` | `w6/crowd` tip `c5c70272` | 625 | absorbed |
| `eb971188` | `w7/certs` tip `299818b2` | 612 | **dead** |
| `dac585ca` | `w7/certs-b` tip `af691889` | 618 | absorbed |
| `de616e8c` | **`w9/canonical` `8bd060bd`** — the canonical one | **631** | live |

**Neither was a superset.** Concretely, from the blobs:

- `2a88b77e` (crowd) has what mine lost: the **`ContactRow` table** — five rows for six kinds, with
  `Minecart | Other => 4` in one `index()` arm — its row test, and the ten-body
  `known_disagreements` module (in `shapes.rs`, blob `edb1eb4a`). I never had these on `dac585ca`
  because that branch cherry-picked only `785c9846` + `908f83cb` (the relocate and the certificate)
  onto `9a56d9f4`, and the row table arrived in `6e7540ad`, which was not among them.
- `dac585ca` (mine) has what crowd lost: **`push_step`** — a step with no rebuild at all
  (`step_crowd_push` gone), `relocate` that **grows** the grid for a spawn, and the in-file
  certificate row `a_maintained_index_answers_exactly_as_the_cold_path`.
- `eb971188` (w7/certs) is the contaminated tree: it also carries another lane's `piston.rs`
  (`death_ticks` → `age`), `elytra.rs`, `projectiles.rs` and a 56-line `boat.rs` written by a third
  lane. Its worktree did not compile. Nothing unique to it: it is `2a88b77e` plus a countdown
  refactor that belongs to that lane.

**Genuine disagreements — exactly two, neither behavioural:**

1. **What a step is called.** Crowd keeps the mutating `step_crowd_push`; I split the cold path
   (`rebuild`) from the hot one (`push_step`). Canonical takes mine: the two are different
   complexities and the name has to say which one a caller is buying.
2. **Whether `relocate` may grow.** Crowd's assumes the body is already in the grid; mine grows it,
   so a spawn inside a cell is findable without a rebuild. Canonical keeps the growth — it is one
   push amortised over spawns and cannot reorder the buckets the order test pins.

Everything else is absorption, not conflict: `shapes.rs` is crowd's (`edb1eb4a`, with the table),
`boat.rs` is mine (`b58fc191`, with the `InWater` row), `perf_core.rs` is mine (`rebuild` then
`push_step` at all four call sites).

### The one thing gate must not do
**Do not merge any of the three branches as a branch.** All three carry a stale
`jobs/yarn-ball/pipeline.md` (35, 74, 35 lines) and `prompt.md` against 120 at `d844185e`, so a
wholesale merge silently reverts 46–85 lines of this wave's own instructions. Take the **file
blobs** listed above; that is what `w9/canonical` is.

---

## 2. The canonical blobs, and the lines

| file | blob at `w9/canonical` | code lines before → after |
|---|---|---|
| `engine/law/src/entity_contact.rs` | `de616e8cc3fd` | 556 → **631** (+75) |
| `engine/law/src/shapes.rs` | `edb1eb4a39d7` | 486 → **483** (−3) |
| `engine/law/src/boat.rs` | `b58fc19185c5` | 616 → **616** (0) |
| `engine/law/src/world_hooks.rs` | `721a0c8baca7` | 856 → **891** (+35) |
| `engine/law/tests/perf_core.rs` | `36337ab5` (tree) | 271 → **275** (+4) |
| **total, my files** | | 2,785 → **2,896** (+111) |

Gate on `w9/canonical`: `--lib` **109 passed**; `--test jar` **21 passed** (9,119 rows);
`--test replay` **30 passed / 5 ignored** with `--skip event_face` (its ~218 s is pre-existing);
`--test perf_core --no-run` builds. Target dir `D:/path-tracing-target/w9c`.

What the +75 in `entity_contact.rs` buys, in complexity rather than lines: the crowd index is
**relocatable**, so a tick is **O(N)** where `sim.rs:2366` — which moves entity *i* inside the same
index loop — is **O(N²)**; measured 32.1× at the harness size, and the factor grows with N. The row
that pins it is `relocate_one_body_equals_rebuilding_the_whole_index`: one relocate answers
bit-for-bit as a cold rebuild, so the maintained index cannot drift from the law it replaces. A
spawn is one bucket insert (`relocate` grows), not a rebuild.

The kind row: **five `ContactRow`s for six kinds.** `AbstractMinecart` overrides `push`,
`isPushable` and `canCollideWith` relative to `Entity`, and on the three columns this table carries
the two land on identical values — so they are *one row*, not two rows that happen to match: the
table states `Minecart | Other => 4`. The sixth name survives in `ContactKind` because one fact
does separate them, `canCollideWith`, and this law implements it nowhere: no function, no column, no
witness row. The **row** is deleted; the **spelling** stays, and the comment says why.

The disagreement table: `shapes.rs::known_disagreements` pins the **ten** bodies (of 83,470 tried)
where `overlap_range` and `find_index` disagree — every one at a ±1e-7 plane offset, and always
`overlap_range = false`, `find_index = true`, so `find_index` is strictly the more permissive at the
epsilon. Pinned by `shapes.tsv` row **and** the body's six `f64` bit patterns, so the next lane
inherits the evidence. **Not folded**: `world.rs` and `core.rs` call `intersects` with corners that
land on exact planes, and folding would move those calls.

---

## 3. Variants reported dead

- **`w6/crowd`** (`c5c70272`) — superseded. Its `entity_contact.rs` and `shapes.rs` content is in
  canonical (its `shapes.rs` blob *is* canonical's). Keep only `jobs/yarn-ball/contacts.md`, which
  is a report, not code. Hold the branch.
- **`w7/certs-b`** (`af691889`) — superseded by `w9/canonical`: its `boat.rs`, `shapes.rs` table and
  `perf_core.rs` survived as mine; its `entity_contact.rs` is `dac585ca`, which lost the row table.
- **`w7/certs`** (`299818b2`) + worktree `D:/path-tracing-wt/w7-certs` — **DISCARD**. Contaminated:
  `piston.rs` (`death_ticks` → `age`), `elytra.rs`, `projectiles.rs`, and a 56-line `boat.rs` from
  other lanes; the tree does not compile. Nothing unique to it.
- `eb971188` and `dac585ca` as *blobs*: both dead, superseded by `de616e8c`.

---

## 4. Item 5 — the plate counts its occupants, not the world (`36337ab5`)

**The defect.** `compute_signal_strength` (`world_hooks.rs:456-469`) filters **every entity in the
world**, and `sim.rs:2549 check_world_hooks` calls it once per plate per tick after building a fresh
`Vec<TriggerEntity>` (`sim.rs:2543`). Cost: O(P·E) per bot tick — world-proportional, and
`wavefront.md` ranks it first for exactly that reason.

**The generator.** A plate's signal changes only when a body's box **crosses** the plate's touch box,
or when the set changes (spawn, despawn, section reload). So the plate holds the indices of the
bodies whose box touches it and a step reads only those: **O(occupants)**.

```rust
pub struct PlateOccupancy { touching: Vec<u32> }   // sorted, so enter/leave are O(log k + k) with k tiny
impl PlateOccupancy {
    pub fn enter(&mut self, i: u32);              // a crossing in, or a spawn inside
    pub fn leave(&mut self, i: u32);              // a crossing out, or a despawn
    pub fn cleared_to(&mut self, ids: impl IntoIterator<Item = u32>);  // a section load, a dimension change
    pub fn count(&self, kind, pos, entities: &[TriggerEntity]) -> i32;
    pub fn signal(&self, kind, pos, entities: &[TriggerEntity]) -> u8;   // = the poll, when the set is current
    pub fn touching(&self) -> &[u32];             // for the write path to diff against
}
pub fn counts_on_plate(e: &TriggerEntity, touch: Aabb, mobs_only: bool) -> bool;
```

`counts_on_plate` is the predicate **factored out of** `compute_signal_strength`, so the fast path
and the poll cannot drift: there is one rule, called twice. The **flags** (`is_spectator`,
`is_ignoring_block_triggers`, `is_living`) are read **live** off `entities` at every step, so a flag
flip on a body already inside needs no edit — that is why the set can be smaller than "everything
touching" without being wrong, and why `cleared_to` never has to be told about `mobs_only`.

**The certificate, as rows — and where they come from.** Two tests, `world_hooks::plate_occupancy`:

- `occupancy_signal_equals_the_poll_after_every_edit` — nine edits (nobody on it; two step on; a
  spectator steps on; a flag flips under a standing body; that body stops being a mob; one steps
  off; one **spawns** inside; one despawns; `cleared_to`). After each it asserts three things: the
  set's count equals the **hardcoded** number the edit predicts, the signal equals that count
  through `weighted_or_binary_signal`, and `compute_signal_strength` agrees. The hardcoded count is
  what keeps the equality honest — two empty sets agree for free, and a body at `y = 0` misses the
  quarter-block touch box, so a naive version of this row passes with every count at zero. It ran
  on the polling code first and failed there only through my own wrong predictions, which is the
  row doing its job.
- `the_crossing_diff_is_the_write_paths_whole_job` — `counts_on_plate` answers "inside" and
  "outside" for one body and one box, so the write path needs the two answers it already computes
  and no new rule.

**Provenance, judged.** These rows are **ours**: an equality between the law's fast path and the
law's own slow path. They do not stand in for `world_hooks.tsv`, which remains the Mojang evidence
for the *signal formula* (`weighted_or_binary_signal`: `ceil(min(n, max_weight) / max_weight * 15)`
for weighted, `15/0` for binary) — the formula is not in question and is not touched. Two different
questions, two different rows.

**The call-site hunk — `sim.rs`, not mine, written out:**

```rust
// SimWorld fields, near sim.rs:503
plate_occupancy: BTreeMap<BlockPos, world_hooks::PlateOccupancy>,
trigger_scratch: Vec<TriggerEntity>,  // refilled in place, one slot per body, stable within a tick

// sim.rs:2543 trigger_entities() — stop allocating a Vec per tick; refill and keep it
fn refill_triggers(&mut self) {
    self.trigger_scratch.clear();
    self.trigger_scratch.extend(self.living_entities.iter().filter(|e| e.alive).map(SimLivingEntity::as_trigger_entity));
}

// sim.rs:2549 check_world_hooks — one plate, one set, no world scan
self.refill_triggers();
for p in plates {
    let occ = self.plate_occupancy.entry(p).or_default();
    let sig = occ.signal(plate.kind, p, &self.trigger_scratch);   // O(occupants)
    // …the rest of sensor_input's Contact arm; compute_signal_strength stays as the oracle
}

// the write path, in the phase that already computes a body's old and new box
let (was, now) = (old_box, e.bbox);
if was != now {
    for p in self.pressure_plate_positions_near(now) {            // its section, not the world
        let touch = world_hooks::PRESSURE_PLATE_TOUCH_AABB.moved(Vec3::block_corner(p));
        let (before, after) = (was.intersects(touch), now.intersects(touch));
        let occ = self.plate_occupancy.entry(p).or_default();
        if after && !before { occ.enter(i as u32) } else if before && !after { occ.leave(i as u32) }
    }
}
// spawn inside the box: occ.enter(i).  Despawn, or a set whose indices shift: occ.cleared_to(..)
// over the bodies touching now — a despawn is rare against a tick, so O(occupants-after-scan) is
// fine, but the indices must be **slot-stable** across it or the set silently names other bodies.
```

The last line is the one trap: `PlateOccupancy` holds indices into the slice handed to `signal`. If
`refill_triggers` filters dead bodies, an index shifts on every death. Either keep one slot per
`living_entities` entry (`Vec<Option<TriggerEntity>>`, dead = `None`; `count`'s `filter_map` already
skips a missing slot) or `cleared_to` every plate that touched the dead body. Do not do neither.

---

## 5. What still cannot be binned

- **The 1e-7 disagreement.** Ten bodies of 83,470; `overlap_range` and `find_index` genuinely
  differ at the epsilon. Not a duplicate, not a fold — a decision for whoever owns `world.rs` and
  `core.rs`'s call sites. Evidence pinned in `shapes.rs::known_disagreements`.
- **`Minecart` vs `Other` as kinds.** The row is one; the spelling is two, because `canCollideWith`
  is unimplemented in this law. Deleting the variant would delete a name with no evidence either
  way. The row is what was duplicable.
- **`sim.rs`'s two allocations per tick** (`trigger_entities()` at :2543, and the plate loop at
  :2549 being O(P·E)) — the second is now a hunk above; the first needs `sim.rs`, which is another
  lane's.
- **`sim.rs:2366`** — moving entity *i* inside the index loop is the O(N²). `push_step` is the fix
  and is in `entity_contact.rs`; the call site is not mine.
- **`world.rs`'s `Vec<VoxelShape>` per body per tick** (wave 5 lead) — untouched here; needs
  `world.rs`.

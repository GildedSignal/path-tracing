# Certificates: items 3, 4, 5

Branch **`w7/certs-b`** in `D:/path-tracing-wt/w7b`, base `9a56d9f4`. Five commits, nothing pushed.

> **Read this first: `w7/certs` and its worktree `D:/path-tracing-wt/w7-certs` are not mine to merge.**
> I created that worktree, and while I worked in it another lane began writing `piston.rs`
> (`death_ticks` → `age`/`DEATH_AGE`) and `boat.rs` (56 lines) in the same tree — a violation of
> "nothing writes in a worktree another agent is using". It left the tree not compiling
> (`MovingPiston has no field named death_ticks` in syncing code). I copied my own file out and
> moved to a clean worktree rather than fight for it. `w7/certs` holds only two cherry-picks
> (`0bcc48c1`, `e63857fa`) and should be discarded; `w7/certs-b` is the lane.

| file | base | now | Δ |
|---|---|---|---|
| `entity_contact.rs` | 556 | 618 | +62 |
| `boat.rs` | 616 | 616 | 0 (`#[cfg(test)]` only) |
| `shapes.rs` | 486 | 483 | −3 |
| `world_hooks.rs` | 856 | 856 | **0 — not started** |

**Gate:** `--lib` **104 passed**, `--test jar` **21 passed**, `--test replay` **30 passed, 5 ignored** (`--skip event_face`, pre-existing), `--test perf_core --no-run` builds. 

The line counts use `PER_FILE=1 perl scripts/law-lines.pl`, which excludes `#[cfg(test)]`; verified against each file
truncated before its first `#[cfg(test)]`.

| commit | item | rows |
|---|---|---|
| `0bcc48c1` | substrate: `Aabb::is_nonempty_finite`, a view derefs to its shape | `--lib` 101, jar 21 |
| `e63857fa` | the relocatable grid: `relocate(i) = unlink(i) + bin(i)` | `--lib` 102, jar 21 |
| `f8b85d8d` | **item 4, half A** — the missing row, + `push_step`, + `relocate` covers a spawn | `--lib` 103, jar 21 |
| `e2d93eb9` | **item 4, half B** — the rebuild deleted from the step | `--lib` 103, jar 21, perf_core builds |
| `99d3e2e6` | **item 3, half A** — the boat's `InWater` row | `--lib` 104, jar 21 |

---

## Item 4 — the crowd index is not rebuilt per step. **Landed, both halves.**

### The discipline, followed literally

`f8b85d8d` writes `a_maintained_index_answers_exactly_as_the_cold_path` and leaves the poll in
place: `step_crowd_push` still calls `rebuild` from every position, and the new row compares six
steps of a walking 40-body crowd (a spawn part-way, cramming on) against that cold path, every
velocity by `to_bits` and the cram events in order. **103 `--lib` green.**

`e2d93eb9` deletes `step_crowd_push` and its rebuild. **Same row, same 103 green**, no test edited
between the two runs.

### The certificate

> The index is edited once per move **or spawn** — one function, `relocate` — and a step
> (`push_step`) re-derives nothing. What invalidates it is a body whose section, box or existence
> changed without a `relocate`: a move, a spawn, a despawn. A **section crossing is not an
> invalidation**: the order key `(sx, mojang_section_zy_key(sy,sz), j)` is read out of `sections[]`
> at sort time, so a crossing changes the emitted order with no edit beyond the one `relocate` that
> recorded the new section.

A spawn and a move are one edit because the index cannot know *why* a body changed, only that what
it recorded for slot `i` is stale: `relocate` grows the arrays when `i` is past the end, then runs
the same `unlink` + `bin`. That is what makes "one bucket edit per move or spawn" one word.

### What it buys, measured

`bench_relocate_against_rebuild_per_mover` (release, logged in the `e63857fa` message): one tick of
N movers, rebuild-per-mover versus rebuild-once-plus-relocate — **306,431 → 9,541 ns/mover at
4,096 bodies (32.1×)**, 510,567 → 21,301 at 8,192. The work removed (297 and 490 µs/mover) grows
with N, which is the quadratic; the ratio does not double per doubling because the query sits inside
both columns and the arena widened with N.

`step_crowd_push` is **deleted rather than kept as a cold wrapper**: its name promised a step and
did a rebuild, so a caller could neither take a step on a maintained index nor tell which cost it
was paying. A cold build is `rebuild`, a step is `push_step`. Its two callers moved to the explicit
pair — the in-file `against_mojang` and `perf_core.rs`'s benchmarks, which were measuring the poll
and can now measure the step.

### Also true, and worth keeping

`relocate` **must** unlink. Wave 5's claim that a stale bucket entry can only widen reachability is
false once slots are reused (`slot = body*4 + k`): overwriting a reused slot's `next` while it is
still linked truncates another bucket's chain and loses bodies. The recorded ablation (dropping
`unlink`) fails `relocate_one_body_equals_rebuilding_the_whole_index` by name: mover 24 loses body
23.

### Still owed to the world

`sim.rs` is not this lane's. Its loop moves body `i` at `sim.rs:2366` and rebuilds at `:2383`, so
it needs `rebuild` once before the loop, `relocate(&contacts, i)` after the motion block, then
`push_step`. The full patch with its three cautions is in `contacts.md` §1 (wave 6); the only one
that bites is that **`contacts` must still be rebuilt per mover** — it carries velocity — while
only the index is hoisted. Nothing in this lane reaches a player until that patch lands.

---

## Item 3 — boat: the row landed, the fold is **not available as stated**. Partially done.

### The premise was wrong, twice

- The stored `water_level` is **not** dead. `tests/jar.rs:1380` asserts
  `body.water_level.to_bits()` against five `BOAT_STATUS` rows; `float_boat` reads it for `d3`
  (the buoyancy term); and `jar.rs` *constructs* `BoatBody { water_level: -f64::MAX, .. }`, so
  deleting the field breaks a file this lane may not touch. Under "a witness row does not move",
  the field stays.
- `:446` is **not** overwritten at `:449`. `is_underwater` `return`s the status before
  `check_in_water` runs; the two writes are exclusive branches.

### What was actually missing, and is now there

`get_status` has three arms and only one had a row. Sections 6 and 7 of the existing boat test are
**submerged** — `is_underwater` returns `UnderWater`/`UnderFlowingWater` and `check_in_water`'s
true branch never runs; the five Mojang captures are all `ON_LAND` with the `-f64::MAX` sentinel.
So the `InWater` status *and* the `water_level` that buoyancy consumes were **unwitnessed**.

`99d3e2e6` adds `boat_at_the_surface_is_in_water_and_its_level_is_the_surface`: water only in
column `y = 63`, hull bottom at `surface - BOAT_HEIGHT`, so `is_underwater` scans `y = 64` (air) and
finds nothing and `check_in_water` decides — asserting `InWater` and
`water_level == 63 + amount/9` (`own_height = amount/9`, so `63 + 8/9` as `f32`, then `as f64`),
then the same boat one block up asserting the sentinel the capture rows carry.
**Provenance: ours.** It pins that `check_in_water` and `getWaterLevelAbove` cannot drift apart; it
cannot prove either matches vanilla.

### Why "one scan instead of three" is not a fold

The three scans do not compute one thing, so folding them changes which cells are visited:

| function | layer it scans | reduction | early exit |
|---|---|---|---|
| `check_in_water` | `floor(bb.min.y)` | OR, plus max surface | none |
| `is_underwater` | `floor(bb.max.y)..ceil(bb.max.y + 0.001)` | first flowing cell wins | **returns** from the loop |
| `water_level_above` | `floor(bb.max.y)..ceil(bb.max.y - last_yd)` | max `own_height` | two inner `break`s |

Different layers, different reductions, different exits — and the *order* of `is_underwater`'s early
return is what decides `UnderWater` versus `UnderFlowingWater`. What is genuinely shared is the XZ
footprint enumeration and `y as f32 + surface_height`: a helper of about eight lines across the
three, to be done behind its own row. **Not landed**; the row for it is the next step, and it is a
smaller prize than the item assumed.

---

## Item 5 — plate power. **Not started. This is the lane's gap.**

I was cleared to edit `world_hooks.rs` and did not get to it. Nothing is changed there
(856 → 856). What is known, so the next session starts at the code rather than at the search:

- The poll is `PressurePlateState::compute_signal_strength(pos, entities: &[TriggerEntity])`
  (`world_hooks.rs:465`), filtering **every entity in the world** through
  `!spectator && !ignoring_block_triggers && (!mobs_only || is_living) && bbox.intersects(touch)`,
  with one caller at `:510`.
- The certificate: the count changes only when an entity **crosses the plate's box** (either
  direction), or when the set changes — a spawn, a despawn, or a flag flip on an entity already
  inside (`is_ignoring_block_triggers`, `is_spectator`, `is_living`). Between those edits the
  signal cannot change, and the plate's `kind` and `pos` are fixed cell facts.
- The missing row is a plate whose count is asserted across a crossing in **and** out, plus a flag
  flip while an entity stands on it — `world_hooks.tsv` is the judging table and I did not check
  whether it covers a weighted plate with two occupants leaving in turn. **That check is where to
  start**, because item 5 and item 4 both carry the crate's weakest rows.

---

## Rows and provenance

Two kinds of evidence are in play and they are not interchangeable.

| row | provenance | what it can prove |
|---|---|---|
| `E_BOAT_CROWD` 1–8 (`world_sim.tsv`, `jar_world_sim`) | **Mojang**, server capture | eight boats pushed through a crowd, tick by tick |
| `SHULKER_PUSH` (`world_items_vehicles.tsv`) | **Mojang**, server capture | the shulker absorbs a push |
| `BOAT_STATUS` 5 rows (`vehicles_wormholes.tsv`) | **Mojang**, server capture | `get_status` on **one** arm (`ON_LAND`) and the sentinel |
| `shapes.tsv` 1,024 / `intersections.tsv` 512 | **Mojang**, jar collision oracle | `intersects`, `sweep::shapes`, `basis::ray` |
| `crowd_witness::*` | **ours** — literal O(N²) scan re-derived from the dossiers | self-consistency of the index and its order |
| `boat_at_the_surface_*` | **ours** — a world we built | that the two water functions cannot drift apart |
| `a_maintained_index_*` | **ours** — compared against the cold path | that one bucket edit equals a re-derivation |

The push *rule* and the boat's `ON_LAND` arm are witnessed by Mojang; the index that implements the
rule, and the boat's water arms, are not. No row moved in this lane.

Ablations, honestly: the `unlink` ablation is recorded and bites (wave 6, re-verified here by the
sibling row). For `a_maintained_index_*` I could **not** get a compiling ablation today — two
attempts broke the test build, the third was still building when the budget ran out. **Not
measured**, and the commit message says so.

## Where this leaves the three items

- **4: done**, both halves, in the discipline order. The world needs the `sim.rs` patch.
- **3: half done.** The missing row is in and it closes a genuinely unwitnessed branch; the fold is
  reported as unavailable because the three scans are three recurrences, not one.
- **5: not started.** Cleared to edit, left untouched, with the design and the next step written
  down above.

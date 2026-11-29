# the hook scan: an entry the body wakes, not a world walk

Lane `w4/hookscan`, branch `w4/hookscan`, worktree `D:/path-tracing-wt/w4-hookscan`, from session
HEAD `d844185e`, carrying this lane's four earlier commits (fire, regeneration, frost and their
rows) cherry-picked on top: `3c5bf691`, `26f02994`, `721509f7`, `010d5e5b`. Owned:
`engine/law/src/sim.rs`, `engine/law/src/core.rs`, `engine/law/tests/certificates.rs`, this file.
Not touched: `world.rs`, `basis/cell.rs`, `tests/jar.rs`, `tests/data/*.tsv`, `map/`.

`wavefront.md` rank 1, taken: `check_world_hooks` (`sim.rs:2547`) walked every plate and every
wire in the world, every tick, whenever any body existed.

| | before | after |
|---|---|---|
| work per tick | (P + W) touch tests against the body list, P + W from the **world** | the cells of each body's box (2-8) x 2 index lookups, from the **bodies** |
| allocations per tick | 3 (`trigger_entities`, two `Vec` collects) | 1 (`trigger_entities`) |
| measured, 10,000 plates + 100 bodies | **2,366.2 us/tick** | **290.8 us/tick** (8.1x) |
| code lines, `sim.rs` | 2,465 | 2,482 (+17) |
| new state | — | `hook_scratch: Vec<BlockPos>`, private to `SimWorld`. **No schema bump.** |

The measurement is `tests/hookbench.rs` (release, 60 ticks, 100x100 light weighted plates on a
stone floor, 100 bodies two blocks above them), run on the old tree and the new one and then
deleted — it is a number, not a test. The whole tick is in it, so 8.1x is a floor: the hook part
alone goes from `P x T` to `T x cells`, i.e. by the factor `P / cells` — about 1,250x at these
sizes — and the rest of the tick is unchanged.

---

## 1. The row, written first (`bf0b9fd`, on the polling scan)

`tests/certificates.rs`: **`HOOK_PLATE`** — a stone plate on a stone floor, a body standing in it
for 3 ticks and four blocks away for 27, stepped through `step_tick`, asserting the plate's
`powered` per tick: 15 for twenty ticks, then 0. It is the only row in the crate that drives a
pressure plate through the simulation rather than through `world_hooks` directly.

Two things it settled by measurement, and both decided the design:

1. **The scan only ever presses.** `sensor_events` accepts a `Contact` input only for an
   *inactive* plate (`world_hooks.rs:647`), and `tripwire_entity_inside` returns early once a wire
   is powered or has a recheck scheduled (`world_hooks.rs:975`). The **release is the hook's own
   scheduled tick** — a plate's `pressed_time` (20 for stone), a wire's recheck — and that path
   re-reads the bodies from its own input.
2. **A binary plate carries `powered`, not `power`** (`basis/cell.rs:574`); only weighted plates
   carry `power`. The first version of the row read `power` and saw 0 for every tick.

**`HOOK_WIRE`** is the same shape for a tripwire line and is in the scan's commit: recorded by
printing the *polling* code's per-tick `powered` (`[true x 10, false x 8]` — pressed on tick 1,
body gone at tick 4, released by the recheck at tick 10) and then asserted unchanged after the
scan was deleted.

---

## 2. The design

```rust
fn check_world_hooks(&mut self) {
    if self.pressure_plate_positions.is_empty() && self.tripwire_positions.is_empty() { return; }
    let triggers = self.trigger_entities();                 // O(bodies), unchanged
    if triggers.is_empty() { return; }
    let mut dirty = take(&mut self.hook_scratch);           // reused, no per-tick allocation
    for tr in &triggers {
        for p in block_pos(tr.bbox.min) ..= block_pos(tr.bbox.max) {   // 2-8 cells
            if (plate_at(p) || wire_at(p)) && !dirty.contains(&p) { dirty.push(p) }
        }
    }
    for p in dirty { if plate_at(p) { sensor_input(p, Contact{..}) } else { <the wire path, per body> } }
}
```

The certificate, in the words `pipeline.md` demands — class, key, dependencies, what breaks it:

- **class**: `Hook { PressurePlate | TripwireWire }`, one per cell, indexed already by the two
  `BTreeSet`s the write path maintains (`update_hook_tracking`, `sim.rs:606`).
- **key**: the cell position; at most one hook per cell.
- **the dependencies that wake it**: a body whose box covers its cell. The bodies are the
  per-tick causes of the entity phase, so the wake is a probe of the body's own cells, not a walk
  of the world. A hook is visited at most once a tick.
- **what breaks it (the invalidation set)**: a body entering the cell (probed next tick); a hook
  cell written (the index insert/remove in `update_hook_tracking`, and a plate placed under a body
  is probed on the same tick's phase 4); a body spawning (probed next tick). A body *leaving* does
  **not** break it — that is the hook's own scheduled tick, by design.

### The three traps, settled

1. **A body that leaves needs last-tick boxes** — *false, measured*. Because the scan only presses
   (§1), there is nothing to clear: the plate's scheduled tick and the wire's recheck re-read the
   bodies themselves. `HOOK_PLATE` and `HOOK_WIRE` are the rows that say so, and both would have
   failed had this been wrong. Had the press path been the clearing path too, the set would need
   each body's previous box; the row is what makes *not* keeping it safe.
2. **A filter box wider than its cell needs a grown probe** — *not for these two hooks*.
   `PRESSURE_PLATE_TOUCH_AABB = block_column(14, 0, 4)` and the wire's is `block_column(16, 0, 8)`;
   `block_column` (`shapes.rs:118`) builds `(8 - w/2)/16 .. (8 + w/2)/16`, so both are inside the
   cell (`1/16..15/16` and `0..1`) and `0..4/16` / `0..8/16` in y. A body intersecting them
   intersects the cell, so the body's own cell range is exact. Over-visiting a cell at a box
   boundary (a box whose max sits exactly on `n.0`) is harmless: the hook's own filter is the
   decision, so a visit is idempotent.
3. **The row does not exist** — written, and *first*. `HOOK_PLATE` was green on the polling scan
   in its own commit (`bf0b9fd`) before a line of `sim.rs` changed.

---

## 3. What is deleted, and what is left

Deleted from `check_world_hooks`: the two `BTreeSet`->`Vec` collects, the plate walk, the wire
walk over every wire in the world. Kept, because it is not world-proportional: the
`trigger_entities()` `Vec` (one per tick, O(bodies)) and, for a wire a body actually stands in, the
per-body `shape().moved(corner)` intersect — the same code, now reached only for near wires.

Left in place, and named rather than folded: `sensor_input` passes **all** bodies to a visited
plate, and `compute_signal_strength` filters them (`world_hooks.rs:465`). That is `O(D x T)` with
D the hooks a body stands in — independent of the world, but not of the crowd. Passing only the
bodies whose boxes cover the plate would make it `O(D)`; it needs a `&[TriggerEntity]` slice built
per hook, i.e. a second scratch, and it changes nothing observable. It is the next 10 lines in this
file if a crowd on one plate ever shows up in a profile.

---

## 4. The schema bump: not needed here, still owed for the entity phase

This lane's only new state is `hook_scratch: Vec<BlockPos>` — private to `SimWorld`, never read by
a witness, so **no `StateField`, no `LAW_HASH` bump, no codec change**. The hook *indices* already
existed and are maintained by the write path.

The **entity phase** (audit item 1.2) is the one that needs the bump, and this is the bump, written
out so the next lane can take it as one edit:

1. `engine/law/src/state.rs`: one field per entity kind is *not* what is wanted — entities are not
   `PlayerState`. The deadline belongs on the entity itself:
   `SimLivingEntity { ..., next_cause: i64 }`, `FallingEntity { ..., next_cause: i64 }`,
   `SimBoat`, `SimPearl` — `sim.rs` types, so the change is local to this file.
2. `state.rs`/`StateField` is only involved if the deadline must be *witnessed*. It must not: a
   deadline is derivable from the state it was computed from (`PHASE_REST`: a body at rest with no
   edit pending has no next cause), so it is a cache, not a fact. `LAW_HASH` covers `PlayerState`
   fields (`state.rs:127-145`), and none of the entity types is in it.
3. So the bump is **not** a schema version bump either: it is `sim.rs`-local, and the row that
   keeps it honest is `PHASE_REST` (a resting body changes nothing) plus `PHASE_FALL` (a falling
   body changes every tick) — both already committed. What is missing is the *invalidation*: a
   body's footprint edit. That is `footprint`/`WorldDelta::invalidates` (`sim.rs:128`), which today
   is wired to the player's sweep and not to each body's box.

That is the honest answer to "which and write the bump out": the hook scan needed none, and the
entity phase needs a `sim.rs`-local deadline plus footprint invalidation — not `PlayerState`, not
`LAW_HASH`.

---

## 5. Rows run

Every commit: `--lib` **101 passed**, `--test jar` **21 passed (9,119 rows)**, `--test replay`
**31 passed, 5 ignored**, `--test certificates` **7 passed** (`CARGO_TARGET_DIR=D:/path-tracing-target/w4-hookscan`).
Measured cost: 2,366.2 -> 290.8 us per tick at 10,000 plates and 100 bodies (release, 60 ticks).
Nothing pushed.

The four certificates from the previous round are on this branch unchanged: `FIRE_BURN`,
`REGEN_CROSS`, `FROST_CROSS` and the two entity-phase rows (`PHASE_FALL`, `PHASE_REST`), with
`core.rs` 815 -> 849 and their own report in `jobs/yarn-ball/certificates.md`.

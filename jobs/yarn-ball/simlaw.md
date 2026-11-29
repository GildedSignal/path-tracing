# sim.rs: the step, and the rows that ride it

Owned: `engine/law/src/sim.rs`, this file. Branch `w4/simlaw`, worktree `D:/path-tracing-wt/w4-simlaw`.
Every number below is `PER_FILE=1 perl scripts/law-lines.pl`. Baseline: HEAD `e4d1d8d0`,
sim.rs **2,465** code lines, crate 17,451.

---

## 1. The generator, so a programmer could write it

**The cascade after an edit is one step applied to one cell and one cause, drained from a queue.**

```
step(pos, cause) -> writes | schedule | event

state    the cell's canonical state (StateId: block + properties), plus, for the causes that
         need it: this pos's entry in the moving-piston map, and this pos's entries in the two
         tick queues. No other state is per-class.
cause    one of six (below).
returns  (a) a write to a cell with the Mojang flags for what that write triggers,
         (b) a schedule of (kind, delay, priority), or
         (c) a queued block event (id, param).
         (b) and (c) are not outputs — they are the *same causes later*, re-entering step().
```

The six causes, which are the whole of the "class tree" in sim.rs:

| cause | where it enters | queue and order |
|---|---|---|
| `Removed(old)` — the cell was overwritten by another block | `on_remove`, sim.rs:772 | immediate, inside `apply_set_cell` |
| `Placed(old)` — a cell appeared | `on_place`, sim.rs:813 | immediate |
| `Neighbour(source)` — a neighbour of a write | `handle_neighbor_event`, `UpdateEvent::Simple`, sim.rs:881 | `NeighborQueue`, FIFO, recursion-limited |
| `Shape(dir, flags, recursion_left)` — a shape of a neighbour of a write | same fn, `UpdateEvent::Shape`, sim.rs:923 | `NeighborQueue`, FIFO |
| `Scheduled(kind)` — a tick the cell itself asked for | `run_block_tick`, sim.rs:1956 / `run_fluid_tick` | `ticks::LevelTicks`, ordered by `(priority, sub_tick_order)` |
| `Event(id, param)` — a block event the cell queued (pistons only) | `run_block_events`, sim.rs:1591 | `VecDeque` + a set, FIFO |

A **row** is `(which causes this class answers, the guard on its own state, the outcome)`.
Every "class" in this file is one row. The class name is not the evidence; the row is.

---

## 2. The class table, measured: 17 x 8 = 136 cells, **39 non-empty**

The eight sites are the eight `match cell.kind()` dispatches. `x` = that class has an arm there.

| class | hook track | removed | placed | neighbour | shape | get_signal | direct_signal | block tick | n |
|---|---|---|---|---|---|---|---|---|---|
| Empty | | | | | | | | | 0 |
| Plain | | | | | | | | | 0 |
| Fluid | | x | x | x | | | | | 3 |
| RedstoneWire | | x | x | x | | x | x | | 5 |
| Lever | | x | | | | x | x | | 3 |
| Door | | | | x | x | | | | 2 |
| TrapDoor | | | | x | | | | | 1 |
| FenceGate | | | | x | | | | | 1 |
| Button | | x | | | | x | x | x | 4 |
| PressurePlate | x | x | | | | x | x | x | 5 |
| TripwireWire | x | x | | | | | | x | 3 |
| TripwireHook | | x | | | | x | x | x | 4 |
| Scaffolding | | | | | x | | | x | 2 |
| Piston | | | x | x | | | | | 2 |
| PistonHead | | | | | | | | | 0 |
| MovingPiston | | x | | | | | | | 1 |
| Falling | | | x | | x | | | x | 3 |
| **per-site** | 2 | 7 | 4 | 6 | 4 | 5 | 5 | 6 | **39** |

If site 8 is read as `wire_has_connections` instead of `run_block_tick`, the total is 34.
(The earlier pass's "30 of 136" is not reproducible from the code under either reading; my
count is the table above.)

**Two sites I did not count in the 8**, because they dispatch on the *entity* or on a guard,
not on the class: `spawn_falling_block` sim.rs:1928 (an anvil damage row, 1 non-empty of 17)
and `run_block_events` sim.rs:1596 (a piston guard, 1 of 17). `run_block_events`'s second
dispatch is over `piston::TriggerAction` (5 rows) and is already piston.rs's data, not sim's.

### What the table says

- **Eight classes carry 30 of the 39 rows**: Fluid 3, Wire 5, Lever 3, Button 4, Plate 5,
  Tripwire wire 3, Tripwire hook 4, Falling 3. **Three classes have exactly one row**
  (TrapDoor, FenceGate, MovingPiston) and PistonHead has none. A class with one row is not a
  class; it is a row.
- **Most of the eight sites *are* one site — in shape, not in meaning.** Six of them are a
  `match` on the same 17 variants with a default arm; three of those six (`Removed`, `Placed`,
  `Neighbour`) share the same default (do nothing) and three of the same row bodies (`Falling`,
  `Piston`, `Fluid` are the same call at two sites each, verbatim).
- **What is genuinely different, and keeps them apart: the default.** `Shape`'s default is the
  generic survive rule (`survive_rule() != Always && !can_survive`), the two signal queries'
  default is `0`, the other three default to nothing. That one parameter — not the arms — is
  why the eight sites cannot be one `match (cause, class)`. Folding the sites means folding
  their defaults, and that is a witness decision. Measured: A_CASCADE's iron_door row
  (`tests/data/world_sim.tsv`, tick 5) is the row that moves if the wire's `Removed` body is
  given the `Neighbour` body's survive guard.

---

## 3. What is a row, and what is a delegation

Worth stating because it decides what sim.rs is. Of the 39 arms, **18 are a single call to a
rule that lives in another file**: four removal hooks (`world_hooks`), three openables through
one `interact::openable_events`, eight in the two signal queries (`signal`/`own_signal`/
`direct_signal`), two tripwire ticks, one scaffolding. The rest are one or two lines of local
bookkeeping, with two real bodies: the door pair at the Shape site (46 lines, the largest
single arm in the file) and the wire's own scan. The liquid body and the piston move are rules
that live here but need the whole world. So sim.rs is not "the block classes": it is **the
world model** —

1. the edit journal (`WorldDelta`, 71..245): edited cells over a read-only world, undoable,
   with a footprint;
2. the step and its two queues (`apply_set_cell`, `with_neighbor_queue`, `handle_neighbor_event`,
   `execute_update_or_destroy`);
3. the phase order (`step_tick`, 2494): game time, block ticks, fluid ticks, block events,
   entities, block entities;
4. the six behaviours that need the whole world rather than one cell: the redstone wire scan,
   the liquid body, the piston move, the falling entity, the crowd push, the moving-piston
   collisions.

That is the reduction target, not the class list.

---

## 4. What landed, per commit (each green, each with its rows run)

| commit | the row it names | sim.rs before → after |
|---|---|---|
| `3568122` | a lava contact is the block it becomes; a piston reads its own state; the two polled classes claim one index | 2,465 → 2,425 (**−40**) |
| `a498fb7` | a wire's four sides are one probe, read by both the connection and the power | 2,425 → 2,412 (**−13**) |
| `4aedf3c` | a rule's writes *are* its events; one place builds and applies them | 2,412 → 2,395 (**−17**) |
| `c3a7723` | one swept move for every body; the falling block's six neighbours are `Direction::ALL` | 2,395 → 2,370 (**−25**) |
| `60ce807` | the wire's fan-out is `pos` plus its six neighbours, computed not compared; the lava's five are `ALL` minus `Down` | 2,370 → 2,356 (**−14**) |
| `266bb17` | the Shape site's commonest row, spelled three times in it: the cell a changed neighbour no longer holds goes | 2,356 → 2,348 (**−8**) |

**Total: sim.rs 2,465 → 2,348 code lines (−117, −4.7 %); crate 17,451 → 17,334.** No other file
touched. `interact.rs`, `world_hooks.rs`, `piston.rs`, `fluid.rs`, `neighbor.rs`: unchanged.

Rows run for every commit, all with `CARGO_TARGET_DIR=D:/path-tracing-target/w4-simlaw`:
`--lib` **100 passed**; `--test jar` **21 passed (9,119 rows)**; `--test replay` **31 passed,
5 ignored** — the same counts as the untouched baseline at `e4d1d8d0`. `event_face` was included
in every replay run (191 s, 218 s, 194 s, 260 s) except one intermediate check, where
`--skip event_face` gave 30 passed / 1 filtered.

### Per fold

1. **The lava contact row** (`lava_contact_block`). Three arms, each a `BlockId::of(..)` +
   `default_state()` + the same five-argument `apply_set_cell`, are one lookup of
   `LavaContact -> Option<BlockId>`. Rows: `world_sim.tsv` **B_FLUID** (7 rows) — obsidian at
   tick 0 and the water that keeps spreading around it. **Unwitnessed:** cobblestone and basalt
   are in no table (`grep -c cobblestone tests/data/*.tsv` = 0); the fold is safe because the
   three arms were byte-identical apart from the name, not because a row pins them.
2. **The piston row** (`piston_check_if_extend(pos, cell)`). `sticky` was the body's own
   `let _ = sticky;`; `block_id` and the three state fields were destructured at both call
   sites to be passed straight back. Two call sites, 5 and 6 lines of destructuring, one 2-line
   arm. Rows: `world_sim.tsv` **C_PISTON** (11 rows, `EXT` on ticks 1-4),
   `jar_cauldron_and_redstone`.
3. **The hook index** (`update_hook_tracking`). Three arms each removing both indexes; now both
   removed, then the one index the class owns is claimed. 15 → 11 lines. Rows: `world_hooks.tsv`
   **PLATE_WEIGHTED** (22), **PLATE_TRACE** (13), **TRIPWIRE_BOUNDARY** (9) — these reach the sim
   through `sensor_input` (jar.rs:789). Note `world_sim.tsv` mentions no plate and no tripwire,
   so the *index* itself (which cells the entity phase polls) has no multi-tick row.
4. **The wire side probe** (`wire_sides`). Both wire rules read the same three cells per side —
   the side, the cell above it, the cell below it — one for presence of a wire, one for its
   power, in a 22-line loop that repeated the same three reads behind three `match`. One probe,
   two maps. Reads are pure, so reading all three unconditionally cannot change an answer.
   Rows: `world_sim.tsv` **A_CASCADE** (9 rows: a lever at 15 through four wires to an iron door
   at tick 5).
5. **A rule's writes are its events** (`rule(queue, run)`). Eight sites spelled out "make an
   event list, call one ported rule with it, hand it to `apply_cell_events`", and five also
   built a `Pending` overlay by hand. `sensor_input`, `empty_bucket`, `pickup_bucket` and
   `use_bucket` now return the helper's `(out, events)` unchanged. The rules keep the world they
   had: tripwire rules still get the `Pending` overlay (deferred writes), bucket and sensor
   rules still get the sim itself (immediate cascades) — only the list and the apply are shared.
   Rows: `world_hooks.tsv` **TRIPWIRE_TRACE** (11), **TRIPWIRE_SHAPE** (6),
   **TRIPWIRE_HOOK_SIGNAL** (1), **BUCKET_CASE** (14), **PLATE_TRACE** (13); `world_sim.tsv`
   A_CASCADE. **Partly unwitnessed:** `world_sim.tsv` has no tripwire and no plate, so the two
   `run_block_tick` tripwire arms and `check_world_hooks`' contact loop — three of the eight
   sites — have no multi-tick row. That is why each rule kept the exact world it had.
6. **One swept move** (`swept_move(body, wanted, fall_distance)`). `tick_falling_blocks` and
   `tick_living_and_crowd_push` carried the same `CollisionContext`, the same
   `collect_world_collisions(bounds.expand(wanted))` and the same `collide_with_shapes`, twice,
   character for character apart from the body. Each keeps its own `body::settle` (ITEM for the
   falling block, LIVING + the 0.6 ground friction for the living body). Rows: `world_sim.tsv`
   **D_FALL** (22) and **E_BOAT_CROWD** (8 — four pigs on a boat's water, which is the living
   half), `falling.tsv` (20 rows).
7. **`Direction::ALL` for the falling block's six neighbours.** The literal was down, up, north,
   south, west, east — exactly `neighbor.rs:28`. **Unwitnessed:** no table names
   `concrete_powder`, so the solidify path this loop feeds has no row; the hunk is safe only
   because the two lists are order-identical.
8. **The wire's fan-out** (`60ce807`): `pos` + six distinct neighbours, so the
   `fan.contains(&np)` scan and its `Vec` are dead; the lava's five-neighbour check is
   `ALL` minus `Down` (never below — Mojang's own set), and the two flags it OR-s are
   independent booleans, so the order is free.
9. **The Shape site's default row, three times over** (`destroy_on_shape`). The same five-line
   `decide_update_or_destroy(true, true, …)` + `execute_update_or_destroy(…, None)` stood in the
   door's support arm, the door pair's fall-through and the generic survive arm. One 5-line row,
   three one-line calls. Rows: `world_sim.tsv` **A_CASCADE** (the iron_door row is a Door at the
   Shape site). **Unwitnessed for the generic arm:** the fold is textual, and only the door
   spelling has a row.

---

## 5. The three biggest reductions left in this file, ranked

**1. The four sparse sites become one `row(cause, pos, cell, queue)`. ~90 code lines.**
`on_remove` (40) + `on_place` (33) + the two arms of `handle_neighbor_event` (113 of its 127)
= 186 lines for 21 non-empty rows and one default each. Safe because: the five families in
`tests/data/world_sim.tsv` cross the four causes with every multi-site class present
(A_CASCADE wire/lever/door, B_FLUID fluid, C_PISTON piston, D_FALL falling, E_BOAT_CROWD crowd)
— a row that moved would move a tick in one of them. The one thing that makes it
unsafe: **the Shape site's generic default** (`survive_rule != Always && !can_survive`) and
**`on_place`'s `old_cell.block() != new_cell.block()` guards** on the wire and piston rows. Give
either to the wrong cause and A_CASCADE's iron_door moves from tick 5, or C_PISTON's first `EXT`
row drops. Plates and tripwires are absent from `world_sim.tsv`, so those rows are pinned by
`world_hooks.tsv`'s single-step tables only.

**2. One event type, one apply. ~25 code lines. Needs `interact.rs` and `world_hooks.rs` (not mine).**
`apply_redstone_event` (sim.rs:2343, 18 lines) and `apply_cell_events` (sim.rs:2381, 36) are the
same apply over two event types: set a cell with flags, poke the neighbours, schedule a fluid
tick. `CellEvent` is the superset (`DestroyBlock` included); `RedstoneEvent::SetBlock` carries
`(open, powered, waterlogged)` instead of a state. Safe because: A_CASCADE exercises all three
redstone arms (door, trapdoor, wire). Unsafe: the `(open, powered) -> StateId` conversion reads
the cell at **apply** time; building the state at **emit** time would differ whenever an earlier
event in the same batch touched the same cell — which is exactly what A_CASCADE does.
*Found while measuring:* `RedstoneEvent::SetBlock`'s `waterlogged` is written by
`interact.rs:339` and **never read** (sim.rs drops it with `..`); for a trapdoor it always equals
the current cell's own value, so the field is a parameter that never varies — deletable in
`interact.rs`.

**3. The fluid's "may the incoming fluid enter here" as one disposition. ~20 lines, and a false
belief gone. `can_hold_any_fluid` (9) + `can_hold_specific_fluid` (9) +
`fluid_can_be_replaced_with` (19) = 37 lines answer one question in three graded ways.**
Measured, not guessed: `can_hold_specific_fluid ⇒ can_hold_any_fluid` (case-split over the three
`WaterContainer` branches — `Accepts` is reachable only when `can_hold_any` is true, `Rejects` /
`Other` with a boundary are false, and the fall-through *is* `can_hold_any`). So the
`&& Self::can_hold_any_fluid(..)` conjunct at both call sites in `run_fluid_tick` (the below
test and the side test) **cannot change a value** — it is a second copy of a fact. I did not
take it: B_FLUID is 7 rows, and the witness tag omits `falling`, so a wrong fluid fold stays
green and moves lava's spread delay. Unsafe thing: that tag.

**Smaller, same file, each one hunk:**
- the block-name → `BlockTickKind` table is written **twice with different membership**:
  `apply_cell_events` (4 kinds, `unreachable!` otherwise) and `WorldMut::has_scheduled_tick`
  (2 kinds, `false` otherwise). Its only asker is `world_hooks.rs:969`, a tripwire. Folding
  them changes `has_scheduled_tick(pos, button)` from `false` to a queue lookup: report, don't take.
- `get_signal` / `get_direct_signal`'s four sensor arms (Lever/Button/Plate/Hook) are still four
  one-line delegations; `power_of(cell) -> Power` is the row (already reported by `signal.md`,
  item 1; needs `interact.rs` + `world_hooks.rs`).
- `can_pass_through_wall(&self, _dir, from, to)` — the direction is a dead parameter at 6 call
  sites. Deleting it saves no lines and removes a lie about what a wall test asks.
- `source_neighbor_count` (12) duplicates `compute_new_liquid`'s source count (40) **except** it
  omits `can_pass_through_wall`. One of the two is wrong; no row distinguishes them. Do not
  fold without a witness.

---

## 6. Scale defects found, for the GPU/bot lane (not line counts)

1. **`collect_world_collisions` (sim.rs:1835) is in the per-body, per-tick collision path** and
   does two things that a batch of bots cannot afford: it allocates a `Vec<VoxelShape>` per call,
   and for every moving piston it builds
   `StateId::of(BlockId::of("piston"), &[("extended","true"),("facing",…)])` — a *string-keyed*
   state construction — on every query. The piston base box is a constant per (direction); it is
   being recomputed, and its key hashed, once per body per tick.
2. **`tick_living_and_crowd_push` rebuilds `SpatialCrowdIndex` once per living entity**
   (`crowd_idx.rebuild(&contacts)` at sim.rs:2289, inside `for i in 0..living_len`) — O(n²) per
   tick; it rebuilds the `contacts` vector too. This is the inventory's "the crowd index rebuilt
   per mover".
3. The wire's fan `Vec` (7 allocations per wire update) is gone as of the last commit.

---

## 7. Anything another lane should own

| what | where | why not mine |
|---|---|---|
| one event type (`CellEvent` absorbs `RedstoneEvent`), and delete `SetBlock.waterlogged` | `interact.rs:280-310`, `interact.rs:339`, `world_hooks.rs:161` | not my files |
| `power_of(cell) -> Power` so sim's two signal matches become one call | `interact.rs`, `world_hooks.rs` | the signal lane already reported it; the sim half is −8 lines once it lands |
| flow `Amount`/`legacy()` for the fluid body | `fluid.rs` | my file consumes it; the fluid lane owns it |
| the two `Vec`-free collision paths above | `shapes.rs`, `entity_contact.rs` | mine is the caller |
| `has_scheduled_tick`'s kind set | `world_hooks.rs:969` decides whether a button ever asks | needs the asker's contract, not mine |

**The map change I would ask for (not mine to make):** the six causes in §1 are the words
sim.rs's step actually has, and they are not in `map/vocabulary.md`. "Cause" as
`Removed | Placed | Neighbour | Shape | Scheduled | Event` is the noun the cascade is missing;
the eight dispatch sites are one dispatch with six entries and 39 rows behind it.

---

## 8. What I did not do

- Did not merge the four sparse sites (§5.1). It is a ~90-line reduction and the single biggest
  thing in this file, but it moves 208 lines of a merge hotspot in one hunk, and its two unsafe
  points need a row decision first.
- Did not fold the two event types (§5.2) — needs two files I do not own.
- Did not take the redundant `can_hold_any_fluid` conjunct (§5.3) — the witness tag cannot see it.
- Added no `#[cfg(test)]` module to sim.rs. It has none, and the rows that pin it are the four
  families in `world_sim.tsv` plus `world_hooks.tsv`; a unit test here would pin the
  implementation, not a behaviour.

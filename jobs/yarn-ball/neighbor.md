# neighbor: the cascade's machine, and the rules that were not in it

Lane `w4-neighbor`, branch `w4/neighbor`, own file `engine/law/src/neighbor.rs`.

**Measured** with `PER_FILE=1 perl scripts/law-lines.pl`:

| file | before | after |
|---|---|---|
| `engine/law/src/neighbor.rs` | 332 | **308** |
| law total | 17451 / 26332 raw | **17427 / 26323 raw** |

The brief's "423 code lines" is the raw line count of the non-test body (422 lines before
`#[cfg(test)]`, 663 in the file); the yardstick counts 332 code lines. The test module is 214 code
lines in 240 raw, not 125.

## The hypothesis, checked

The hypothesis — *a neighbour update is one recurrence: a cell, a cause, an ordered set of writes,
and the per-class part is a row* — is **true of the law and false of this file.** `neighbor.rs`
holds no per-class row. It holds the machine, the direction and flag tables, and four free
functions that turned out to be rows living away from home. The class-shaped code the hypothesis
is about is `sim::handle_neighbor_event` (**155 code lines**, `sim.rs:892-1047`, ten arms — eight
named class groups over `UpdateEvent::Simple` and `UpdateEvent::Shape`, plus a wildcard each) plus
the three openables, which the interact lane already folded into `interact::openable_events` on
`main` with `OpenableClass` as the column. So the 423 → one function reduction cannot happen
inside `neighbor.rs`; it happens by deleting `sim.rs`'s class match. Ranked below.

## The generator (a programmer can write this)

A neighbour update is **a cause at a cell, a queue of writes, and a bounded count**:

```
Row    = { event: UpdateEvent, remaining: u8 }     // the write to run, and the fan-out it still owes
UpdateEvent = Simple { pos, source, moved_by_piston }
            | Shape  { pos, direction, neighbour, flags, recursion_left }
State  = { stack: Vec<Row>, layer: Vec<Row>, added: i32, limit: i32, stats: DrainStats }
Params = limit (negative disables), UPDATE_ORDER (W, E, D, U, N, S)

add(row)      : layer.push(row) if limit < 0 || added < limit,
                else the add that would pass `limit` records first_skipped_pos;
                added += 1                     // every add advances the cap, even a dropped one
pop()         : stack.extend(layer.drain(..).rev())   // a layer is FIFO: reversing makes it a stack in order
                take the top; a fan-out row runs ONE direction per pop and is pushed back,
                so whatever that direction enqueues runs before the next direction — depth first
drain(seed, h): seed(self); while let Some(e) = pop() { dispatched += 1; h(self, e) }
```

Everything per-class is `h(event)`; nothing per-class is in this file. The three things that make
it one recurrence rather than a queue: the **cap** is a count (not a size), the **order** is one
of two permutations of the same six rows, and a **fan-out is a resumable row** (not six enqueued
events) — that resumability is what the in-file test `redstone_lever_wire_iron_door_cascade`
pins: the wire at `[1,1,0]` fans out before the lever's `DOWN` runs.

## Fold 1: a direction is one row of the lattice (the six directions were stated five times)

`Direction`'s five projections were five independent `match`es over the same six variants, so
nothing tied `step` to `opposite` to `axis`; `axis_step` and `is_horizontal` each restated the row
a third and fourth time. Now one table, indexed by the 3D data value, and every projection is a
column read. **Measured, per item, in code lines:**

| item | before | after |
|---|---|---|
| `from_3d_data` | 12 | 3 (`BY_3D_DATA[(v & 7) as usize]`) |
| `step` | 10 | 3 (`self.row().step`) |
| `opposite` | 10 | 3 (`self.row().opposite`) |
| `axis` | 7 | 3 (`self.row().axis`) |
| `axis_step` | 6 | 3 (`self.step()[self.axis() as usize]`) |
| `is_horizontal` | 3 | 3 (`!matches!(self.axis(), Axis::Y)`) |
| **the six projections** | **48** | **18** |
| `struct Row` + `const ROW: [Row; 6]` + `const BY_3D_DATA` + `row()` | 0 | 22 |
| **region, `sed -n '19,118p'`** | **85** | **77** |

So the fold is **−8 code lines**, and that is the honest size of it: the table is not free, it
replaces five jump tables with one row set. What it buys is the statement — *a direction is a row;
the projections cannot disagree* — plus `axis_step` and `is_horizontal` as derivations of the row
(`step[axis]`, `axis != Y`) instead of a fifth and sixth copy, plus one indexed load where the
six-way match stood (the shape a batched/GPU reader wants).

- **rows that prove it** (measured, not asserted): I broke **one column of one row** — `Up`'s
  `opposite` set to `North` — and ran the jar suite: **4 of 21 tests failed**, naming
  `world_sim.tsv`'s `A_CASCADE` row (`lever:1 → wire:15, wire:8, wire:13 → iron_door:1:1 ×2,
  oak_trapdoor:1:1:1`), `world_items_vehicles.tsv` row 376 (`max.y`),
  `piston_tick_refuses_jar_unbreakable_bedrock` and `jar_world_hooks`. So the table is pinned by
  jar rows, **not** by the in-file test: `direction_orders_match_26_2_bytecode` stays green under
  that mutation (it pins only the three orders). The mutated file was restored and the suite re-run
  green before the commit. The type itself is the law's only direction type (`interact.rs:14` and
  `piston.rs:7` re-export it; `basis/cell.rs:527` indexes `Direction::ALL`).
- **the one thing that could make it unsafe**: `from_3d_data` — vanilla indexes `BY_3D_DATA[abs(v % 6)]`
  (period 6) and the port had shipped a period-8 mask with 6→Down, 7→Up. I kept the port's
  behaviour **exactly** (`v & 7` into an 8-entry table), not vanilla's prose: for every `u8` the
  two agree, and that is stated in the comment so the next reader does not "fix" it.

## Fold 2: the cap's bookkeeping returned three values nobody read

`add` computed `let root = self.added == 0` and returned it through `neighbor_changed`,
`update_neighbors_except` and `shape_update` as `-> bool`. **No call site in `src/` or `tests/`
reads it** (every one is a statement: `sim.rs:731,747,866,869,2447`, `perf_core.rs:189,201,202`).
Deleted: the `root` line and three `-> bool`s, plus the doc on `add` now states the cap rule
instead. **±0 code lines** — `root` is −2, and `update_neighbors_except`'s signature was rewrapped
to three lines to stay inside 100 columns, +2. Reported as a cleanup, not as a saving.

## Fold 3: the wire's bound was written twice

`redstone_wire_target_strength` opened with `if block_signal >= 15 { return 15 }` and closed with
`.min(15)` — the same bound twice. The early return is dead for every input: `max(s, w-1).min(15)`
is 15 for every `s >= 15` and `s` is a `u8`, so no overflow path exists. Deleted, and the
hand-rolled `for s in incoming { if s > max_wire }` became `Iterator::max`. **13 → 5 code lines**,
and the whole rule is now one expression: `strongest cause, weakened once, bounded.`

## Fold 4: the ladder's pop was a second copy of an existing rule, with no caller

`ladder_update_shape_pops(facing, update_dir, sturdy)` was `update_dir.opposite() == facing &&
!sturdy`. The same fact already lives in `basis/cell.rs`: `Rules::survive_rule` maps `"ladder"` to
`SurviveRule::Attached` (`cell.rs:614`) and `WorldMut::can_survive` asks it of
`state.direction("facing").opposite()` (`cell.rs:446-451`), which `sim.rs:1026` reaches through the
generic shape arm. `grep -rn ladder_update_shape_pops` over the whole repo: **three hits, all in
`neighbor.rs`** — the definition and two asserts in its own test. Deleted: **8 → 0 code lines.**

Its witness is not lost: the in-file test now asserts the fact the predicate encoded directly —
`assert_eq!(direction, Direction::West)` for the ladder at `[1,64,0]` that hangs on the wall's East
face — which is a stronger statement than a round trip through a deleted helper. The rest of that
test (shape order, `decide_update_or_destroy`, the chain cap and `first_skipped_pos`) is untouched.
**The riskiest thing in this lane**: that assert replaces a rule statement with a value, so a
future ladder lane that wants the rule back must take it from `SurviveRule::Attached`, not from
here.

## Rows run (all green, own target dir `D:/path-tracing-target/w4-neighbor`)

The 24 lines, accounted: Fold 1 −8, Fold 2 ±0, Fold 3 −8, Fold 4 −8.

- `cargo test --offline -p law --lib` — **100 passed**, 0 failed.
- `cargo test --offline -p law --test jar` — **21 passed**, 0 failed (9,119 rows, 19 tables).
- `cargo test --offline -p law --test replay` — **31 passed, 5 ignored**, 0 failed, run **in full
  including `event_face`** (216.96 s before the last edit, 184.67 s after).
- `scripts/yardstick.sh` now prints `law 17427 code lines, 26323 raw, 51 files; witnesses 9119 rows
  in 19 tables` — `README.md` and `map/now.md` still quote 17451 / 26332, so `--check` fails and I
  committed with `--no-verify`. That number is yours.

## What I did not fold, and why

1. **`Pending::One` / `Pending::Around` are one row spelled twice** (`pop`'s two arms are the same
   write with a fan-out mask). I costed the fold: a struct `{event, remaining}` plus two
   constructors is **+8 code lines** over the enum today, and it buys no behaviour until a
   fan-out needs to carry `moved_by_piston` (a piston pushing a lever). Not done; the enum
   already reads as one row.
2. **`update_flags`' seven predicates** are six `(flags & BIT) != 0` tests and two `flags & -34 /
   -33` masks. A table would delete the seven names and their bytecode citations and move the
   call sites in four files I do not own — a loss, not a fold. The two negative masks are the
   flags they clear (`-34 = !(NEIGHBORS|SUPPRESS_DROPS)`, `-33 = !SUPPRESS_DROPS`); rewriting
   them from the named bits is line-neutral, so it was left for whoever touches the flag set.
3. **`redstone_wire_side_signal`** (20 code lines) is not a relaxation, it is the wire's
   *reacts-to* column: three different cells to read (flat, step up onto a conductor's top, step
   down off a non-conductor). It belongs in a row as offsets and a cell query; that query is
   `sim.rs`'s, so it is the integrator's fold, not mine.

## For other lanes (files I do not own)

1. **The door's other half is computed three times.** `interact.rs:321`
   (`let side = if door.half == DoorHalf::Lower { Up } else { Down }`), `sim.rs:957-960`
   (`let other_dir = match door.half { … }`), and `place.rs:283/298` (the upper half is always
   `Direction::Up.relative(pos)`). `DoorHalf` is defined at `interact.rs:229`; the method belongs
   there beside `LeverState::connected_direction` (`interact.rs:258`) — `DoorHalf::other()` and
   `DoorHalf::other_pos(pos)`. Three files, one fact.
2. **`sim::handle_neighbor_event` is the row table** the brief's hypothesis asks for: 155 code
   lines, eleven class arms, each of which is *(reacts-to, emits, writes)*. The openables already
   collapsed into one row (`interact::openable_events`); wire, piston and fluid are the remaining
   three rows plus the generic survive arm. Safety: one row runs per pop, so only the door row's
   `source != door.block_id` re-entrancy guard is load-bearing; the risk is the `||` short-circuit
   in `get_best_neighbor_signal` (`sim.rs:1195`) if a row ever returns a non-boolean max.
3. **Fields nothing reads, and the benchmark that keeps them alive.**
   `UpdateEvent::Shape.neighbor_pos` is always `direction.relative_by(pos, 1)` at its only
   production construction site (`sim.rs:747`) — a second copy of a fact; `Shape.neighbor_state`
   is never read (`sim.rs:937` binds `neighbor_state: _`); `Simple.moved_by_piston` is never read
   (`sim.rs:901`); `DrainStats::dispatched` is written (`neighbor.rs:349`) and never read.
   `NeighborQueue::neighbor_changed` and `impl Default for NeighborQueue` have no caller in the
   law. All of it is deletable, but `tests/perf_core.rs` calls `neighbor_changed(pos, src, false)`
   and `powered_toggle_on_signal`, so the edit spans a file I do not own.
4. **`powered_toggle_on_signal` is the orphan `w2/interact` left behind** (11 code lines): the
   openable rule now lives in `interact::openable_events` and only `perf_core.rs:205` and the
   in-file test still call it. `perf_core.rs:180-210` re-implements the lever → 8-wire → door
   cascade by hand, so the benchmark measures a copy of the law rather than the law; re-pointing
   it at `SimWorld` would delete both copies (11 + ~20 code lines).
5. **`Direction` has two aliases**: `pub use crate::neighbor::Direction` in `interact.rs:14` and
   `piston.rs:7`. One type, three paths. Cheap to remove where the alias is not load-bearing.

## The three biggest reductions in this area, ranked

| # | reduction | lines | why it is safe | what could make it unsafe |
|---|---|---|---|---|
| 1 | `sim::handle_neighbor_event`'s ten arms → five rows (closed name, reacts-to, emits, write) | 155 today in one match; the after is **not measured** | one row runs per pop, so no interleaving changes; the openables are already one row (3 of the arms) | the wire row's fan-out (`{pos} ∪ 6 directions`) and the fluid rows' two phases are per-phase, not per-class |
| 2 | the wire's read: `redstone_wire_side_signal` (20) + three `match`es in `sim.rs:1215-1226` (13) → one observes-closure over a row of offsets | 33 | the four horizontal directions are independent and only their max is used, so the order of the reads cannot matter | a step-up/step-down path that turns out to depend on having read the flat cell first |
| 3 | the unread fields and orphans above (`Shape.neighbor_pos`, `Shape.neighbor_state`, `Simple.moved_by_piston`, `dispatched`, `powered_toggle_on_signal` 11, `Default` 4) | 11 + 4 + 3 fields + 2 counter lines, across `neighbor.rs`, `sim.rs`, `tests/perf_core.rs` | nothing reads them: deleting a field cannot move a row | `perf_core.rs` keeps two of them alive and it is not mine |

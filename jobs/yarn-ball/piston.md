# The piston: a set, an order, a refusal, a write

Lane: branch `w6/piston`, worktree `D:/path-tracing-wt/w6-piston`, from session HEAD `2261fc29`.
Owned: `engine/law/src/piston.rs`, plus the new `engine/law/tests/piston_witness.rs` and
`engine/law/tests/data/piston.tsv`. Code lines `679 -> 740` (`PER_FILE=1 perl scripts/law-lines.pl`),
`log10(679/740) = -0.037` decades — the file **grew**, and this is where the growth went and why.

## The generator

**An edit pushes or pulls a set of cells one step along a direction, in an order, and refuses when
the set is too big or blocked.** Four parts, each now a thing with a name:

1. **The candidate set** — `Set`: twelve `BlockPos` and a length, `MAX_PUSH_DEPTH` its cap. One
   write path (`extend`) and one bend (`splice`). It is decided before a cell is written.
2. **The order** — `to_push()` is a concatenation of **runs**. A run is a maximal stretch that
   steps one cell along `push_direction` (`facing` extending, its opposite retracting), nearest the
   piston first. `splice(added, seam)` is `reorderListAtCollision`: the cells a pull just collected
   take their place where the pull closed on a cell already in the set. **The order is therefore not
   a sort on position**: two cells the same distance out can stand in different runs, and a later
   run can precede an earlier one. That is the sentence the old code could not say, and `RUNS`
   rows now hold it: `RESOLVE sticky_chain` pushes `1,64,0;0,64,-1;1,64,-1`, which is the runs
   `1,64,0` and `0,64,-1;1,64,-1` — the second run reads nearest-first from the piston, and it
   precedes nothing because it was pulled second.
3. **The refusal predicate** — `pushable(state, y, bounds, move, destroy, piston_dir)` for one
   cell, `Refusal { TooDeep, Blocked, OwnBody }` for the set. `resolve` still answers `bool` (the
   world model wants the bit); `refusal()` now also answers *why*, which the law did not have
   before. A refused `resolve` still leaves the partial set readable, exactly as Mojang's buffer
   does — the `RESOLVE depth13` row pins that, and it is a trap worth knowing about.
4. **The two-phase write** — `set_block_flags`: pass one writes every pushed cell as a moving block
   with the carried state (`PUSHED_TO_MOVING`, `EXTEND_BODY`, `RETRACT_BODY_TO_MOVING`,
   `DESTROYED_TO_AIR`, `LEFTOVER_TO_AIR`, `EVENT_CANCEL`), pass two is the moving block's final
   tick (`FINAL_RESTORE`, `FINAL_RESTORE_ORPHAN`, `RETRACT_HEAD_TO_AIR`). The *passes* are executed
   in `sim.rs::move_piston_blocks`, which this lane does not own: the flags are data here, the two
   loops are there. Wiring the plan to them is `sim.rs` work, not a fold in this file.

## Where the lines went

| Change | Code lines |
|---|---|
| `Set` (the candidate set, its cap, `extend`, `splice`) replacing `to_push_buf` + `push_block` + the rotate | +27 |
| `runs()` — the order as a derived view, never stored beside the cells | +14 |
| `Refusal` and `refusal()` | +15 |
| `Bounds` + `pushable`: one cell predicate, a level and a `TriggerView` ask the same question | +19 |
| `resolve` split into `collect` (the refusal predicate) + the answer | +4 |
| `TriggerWorld` deleted — a whole `PistonWorld` impl to answer one cell | −8 |
| `move_collided_entities_into` deleted — the "zero-alloc variant" had no caller in the crate; `move_collided_entities` keeps the body | −26 |
| `check_order` (a tautology: the runs view splits exactly where a step breaks) → `check_once` (a cell enters the set once, which the write needs) | −6 |
| doc lines trimmed, `push_run` folded into the chain's `extend` loop | −14 |

Twelve in-file tests went with it (−330 raw lines, 12 names): their facts are rows now, and the
mapping is one to one — `push_limit_twelve_succeeds_thirteen_fails` → `RESOLVE depth12`/`depth13`;
`destroy_reaction_only_at_frontier` → `destroy_frontier`/`destroy_mid`/`destroy_start`;
`slime_honey_do_not_stick` → `STICK` + `slime_honey_line`/`side`;
`sticky_chain_pulls_behind` → `sticky_chain`; `sticky_branches_drag_sides` → `sticky_branch_up`;
`collision_reorder_moves_added_line_before_middle` → `seam0..seam7` + their `RUNS`;
`trigger_event_contract_and_drop` → 74 `TRIGGER`; `progress_steps_half_half` → 4 `PROGRESS`;
`slime_snap_and_push_distance` → 7 `PUSH`; `sweep_arithmetic_and_extended_progress` →
`BOX`/`AREA`; `fix_within_base_squeeze_and_honey_stuck` → `FIX`/`STUCK`;
`constants_match_the_jar` → 9 `FLAGS` + 7 `CONST`.

## The rows

**473 rows were written and committed before the port** (`147cc6fe`), from the pre-port law, so the
port is judged by rows it did not produce. They survived **byte-identical**: the emitter's
`RESOLVE`/`CELL`/`STICK`/`TRIGGER`/`PROGRESS`/`PUSH`/`BOX`/`AREA`/`FIX`/`STUCK`/`FLAGS` lines diff
clean against the committed table. Then 605 rows were added, all new information about the same
cases: `RUNS` 299 (the runs of every resolve case), `REFUSE` 299 (the reason), `CONST` 7 (the
numbers as bits). Table now 1078 rows.

The eight `seam*` worlds are the ones whose run closes on a cell already collected. They were
**found by search, not by reading**: a temporary counter in `reorderListAtCollision`, 400k random
slime-dense worlds, then each hit shrunk greedily to the cells the splice needs (7–9 cells), then
each verified one by one to still fire. Reading the code by hand got the branch order wrong twice;
the counter did not.

## Verification

- `cargo test -p law`: lib **89 passed** (101 − 12 deleted in-file tests), `--test jar` **21**,
  `--test piston_witness` **1 passed, 1 ignored**, `--test replay` **31 passed / 5 ignored**,
  doc-tests **2**. All on the final file.
- `debug_assert` in `check_once` runs on all 299 resolve cases and on every resolve the jar and
  replay suites reach: no cell enters the set twice.
- **`perf_core` piston is not measurable here**: two interleaved pairs, port `1326.7`/`1083.9`
  ns/op against pre-port `1116.5`/`1338.5`; the ranges overlap and the second pair reverses. Not a
  measurement, a coin toss on a machine with other lanes compiling.

## The riskiest thing

**The splice.** `splice(added, seam)` is the one place where a run's cells move *into* another
run's stretch, so it is where an order that "looks sorted" is not. It is pinned by nine rows
(`seam0..seam7` and `sweep44`), one of which (`seam0`) begins with a run that is contiguous with
the cell it lands before — a pure position sort reproduces every other row and fails that one.
What could still be wrong: a splice that splits a run in the middle and then another splice landing
inside the same split. The sweep's worlds are small; a bigger slime structure than 12 cells is
refused by `MAX_PUSH_DEPTH` before the second splice can happen, which is the argument that two
splices per resolve cannot nest — but that argument is mine, not a row's.

## For another wave

- **The two-phase write needs `sim.rs`**: `move_piston_blocks` is the only place the passes run
  (destroy pass reversed, install pass reversed, head, leftover air, notifications). The flags are
  now a table with the passes named; the loops are not.
- **`piston.rs` holds four behaviours, not one**: the settle resolver (`Set`, `Refusal`, runs), the
  moving-block **clock** (`MovingPiston`, which already calls `basis::clock::advance_progress`),
  the **box geometry** (`movement_area`, `get_movement`, `box_at`, `extended_progress` — a
  `basis::sweep` candidate), and the **entity pushes** (`Stroke`, `move_collided_entities`,
  `fix_entity_within_piston_base`, `stuck_entity` — the motion generator). Splitting it is a
  decomposition, not a fold, and it wants a lane that owns those basis files.
- **`Refusal` is new information** the world model ignores: `sim` only asks the bool. A planner
  that wants to know *why* a piston will not fire can ask `refusal()` now.
- The yardstick the integrator needs to paste into `README.md` and `map/now.md`:
  `law 17413 code lines, 26190 raw, 51 files; witnesses 10235 rows in 20 tables`.

# placements: one recurrence, four rules, one field generator

**Owner this wave:** `engine/law/src/place.rs` only. No `map/`, no `tests/data/*.tsv`, no other file.

## The answer, in code

`place.rs` was 399 code lines, 16 `pub fn` + 2 `pub const`, and of those **15 items have no caller
outside the file** (14 of the 16 functions + `SCAFFOLDING_MAX_DISTANCE`); only `scaffolding_state`
(`sim.rs:2057`), `scaffolding_supported` (`sim.rs:2058`) and `SCAFFOLDING_TICK_DELAY`
(`sim.rs:1021`) are reached from `sim`, and `PlaceContext` is never constructed outside the file.
No row in `tests/data/*.tsv` places a block: `slab`, `trapdoor`, `ladder`, `scaffolding` appear
there only as pre-set cells for other rules, so the placement law is judged by its own four rows.

**The recurrence is the facets, not the choice.** A click reads three facts — the half it enters
through, the direction it looks, and whether the target cell holds water — and each family maps
them into its own state:

```
PlaceContext::click_half() -> Half        the one facet rule two families share (slab, stairs)
PlaceContext::horizontal_direction()      the look, or NORTH (stairs, trapdoor-B, door, walk)
cell_is_water: bool                       the waterlogged every family carries unchanged (slab,
                                          stairs, trapdoor, ladder)
has_neighbor_signal                       open = powered = signal (trapdoor, door)
```

Fold landed: `fn click_top_half() -> bool` became `fn click_half() -> Half`. It was a `bool` that
both callers converted back to `Half` (`slab` to `SlabType`, `stairs` to `Half`) — a second
spelling of the facet. `slab` lost its `let is_top`, `stairs` lost a four-line `if`.

**The four are four, and each has the row that keeps it so:**

| rule | lines | why it is not a row of one parameterised recurrence | row that moves if folded |
|---|---|---|---|
| trapdoor | 29 | **one body, two half rules.** Branch A (`!replace_clicked && face is horizontal`) reads `click_y_offset() > 0.5`, which on a horizontal face *is* `click_half`; branch B reads `face != UP`. A per-family half cannot serve both | `part2_tests`, HEAD `place.rs:593`: `half` Top → **Bottom** (measured, exact) |
| door | 58 | the answer is **two cells**, not one state (`door_set_placed_by` writes `HALF=UPPER` at `pos.above()`, flags 3), `half` is fixed `Lower` whatever the click says, and the hinge is a signed score over 4 cells plus a quadrant tie-break on the click's x/z — no other rule reads two cells or x/z | `part3_tests` door rows (upper pos, flags 3, hinge L/R per quadrant) |
| ladder | 25 | the **facing comes from a cell, not the click**: the first candidate in `nearest_looking_directions` whose behind-face is sturdy decides | `B1` takes `dirs[1]`, not `dirs[0]` — a look-only fold changes no row (see "attempts") |
| stairs | 22 | half shared (folded), but the shape is a three-cell guard query (`stair_can_take_shape` on the cell behind the neighbour) and the facing is the look, where trapdoor's is the clicked face | `part2_tests` cfg1/cfg2/cfg3/cfg7/d1/d3 rows |

**Scaffolding is the field generator, not a click rule**: `scaffolding_state(world, pos, state)`
takes no `PlaceContext`; it is `distance = min(neighbour.distance + 1, 7)` and `bottom` over the
cell graph, re-run by the block tick to a fixed point (`sim.rs:2055`). That is the same recurrence
as redstone wire's bounded power — see "another lane should own".

New row `place::one_click::one_click_gives_one_half_and_four_rules` puts all five on **one click**
using only values the four rows above already pin: slab/stairs/trapdoor all answer `half: Bottom`,
the same click with `replace_clicked` moves trapdoor alone to `Top`, the door answers `Lower` plus
a second cell, the ladder answers `None` or `facing: South` from the cell behind it, and
scaffolding answers the same state for both clicks and different states for two cell graphs.

## Lines, measured (`PER_FILE=1 perl scripts/law-lines.pl`)

| file | before | after | what moved |
|---|---|---|---|
| engine/law/src/place.rs | **399** | **395** | −`click_top_half` (4); +`click_half` (5); −`slab` `let is_top` (1); −`stairs` `if` (4); −`ladder`'s redundant `d.is_horizontal()` (1) |

Total lines 800 → 887 (module doc +19, `one_click` module +68 — comments and `#[cfg(test)]` are
outside the code count). **−4 code lines is the honest size of this fold**, and it is small for a
measured reason: the file is 134 lines of four distinct decision rules, ~70 of a field generator
and ~90 of state records; the shared envelope is five lines. This lane's finding is that
`place.rs` is not fold-bound — it is **unwired** (below).

## Rows run

| command | result |
|---|---|
| `cargo test --offline -p law --lib` | **100 passed** (99 at HEAD, +1 = the new `one_click` row) |
| `cargo test --offline -p law --test jar` | **21 passed** |
| `cargo test --offline -p law --test replay` | **31 passed, 5 ignored** (220.61 s) |
| `cargo test --offline -p law --test perf_core` | 0 passed, 1 ignored |
| the four in-file rows | `part2_tests` slab (HEAD 492 → 508), `part2_tests` stair+trapdoor (542 → 558), `part3_tests` door (644 → 660), `part3_tests` ladder+scaffolding (682 → 698) — all bit-identical, no row moved |

Nothing in `tests/data/` places a block, so the jar suites pin `place.rs` by running unchanged.

## Two attempts, and what they measured

1. **trapdoor's half ← `click_half` in both branches.** Refused by a row: `part2_tests` (HEAD
   `place.rs:593`) moves `TrapDoorPlaceState { facing: South, half: Top }` → `half: Bottom`, one
   enum variant, no bits. Reverted. A weakened family parameter cannot be the answer.
2. **ladder's facing ← `ctx.horizontal_direction()`** (the scan deleted, all four look fallbacks
   gone). **Every row stayed green** — so this fold is not *refuted*, it is **unwitnessed**: the
   only row that needs a fallback (`B1`) happens to fall back onto the look direction itself.
   Reverted, because deleting a fallback that vanilla has (`@0-176` iterates the six nearest
   directions) on no evidence is a behaviour change with no witness. A row is needed first: a
   sturdy face on a candidate **later** than `dirs[0]` and different from the look.

## What the cell query gives a caller

The interface `WorldMut` today is `{cell, set, sturdy, can_survive, has_scheduled_tick}`
(`basis/cell.rs:418`). Against it, **13 of the 16 functions need a click and a cell and nothing
else** — this is the list a `use on block` handler can call the moment it exists:

`PlaceContext::horizontal_direction`, `slab_get_state_for_placement`, `slab_can_be_replaced`,
`stair_can_take_shape`, `get_stairs_shape`, `stair_get_state_for_placement`,
`trapdoor_get_state_for_placement` (signal = `Rules::is_signal_source`),
`door_get_hinge`, `door_set_placed_by`, `ladder_can_survive` (= `WorldMut::can_survive` for an
`Attached` state), `ladder_get_state_for_placement`, `scaffolding_state` (already takes
`&impl WorldMut`), `scaffolding_supported`.

Three are not:

- `door_get_state_for_placement` — also needs the level's `max_y`; `WorldMut` carries no bound.
- `scaffolding_update_placement_context` — also needs `in_world_bounds`; `WorldMut` carries no border.
- `scaffolding_collision_shape` — needs an entity's `feet_y`, `block_y`, `descending`: it is a
  shape, not a placement, and it belongs with `shapes`/`motion`.

Those two bounds are exactly `dims()/border()/within_border` from `cellquery.md`; with them, all 15
of the placement functions become callable from one query.

**The reason 14 functions have no caller is not the missing query — it is the missing encoder.**
`SlabState`, `StairState` and `LadderPlaceState` have no `StateId` projection anywhere in the law,
so no world can consume a placement result; `door` and `scaffolding` are the only two whose output
is already a state the cell representation holds.

## Another lane should own

1. **A second copy of the trapdoor record, in `basis/cell.rs`.** `CellState::TrapDoor { facing,
   half, open, powered, waterlogged }` (cell.rs:466, decoded inline at 526–528) is field-for-field
   `TrapDoorPlaceState` (place.rs). `cell.rs:413` already imports `DoorHinge, DoorPlaceState, Half,
   ScaffoldingState` from here. `CellState::TrapDoor(TrapDoorPlaceState)` is one import and one
   constructor, and it makes the placed trapdoor round-trip through the table — the first
   witnessable placement encoder in this file. Owner: cellquery / basis.
2. **`ladder_can_survive` is `WorldMut::can_survive`.** `SurviveRule::Attached` already derives the
   support face from `facing` (cell.rs:426–431) and calls `sturdy`. Two copies of "a ladder hangs
   on the face it faces away from". Owner: cellquery.
3. **`scaffolding_collision_shape` + `ScaffoldingCollision` = 22 code lines with no caller**, and
   they take an entity's feet. Moving them to shapes/motion deletes its in-file row, which is a
   witness-contract decision, not a lane's. Owner: shapes/motion + integrator.
4. **`scaffolding_state`'s relax is redstone wire's relax** — a bounded integer over the cell graph
   (`min(n+1, 7)` vs `max(n−1, 0)`), one neighbour sweep, one fixed point. One generator, two files.
   Owner: the settle/cascade lane.
5. **The missing encoder** (`SlabState`/`StairState`/`LadderPlaceState` → `StateId` via
   `with("facing"|"half"|"type"|"waterlogged"|"shape"|"hinge"|"open"|"powered")`). Owner: whoever
   wires `use on block` in `interact.rs`; without it placement cannot be flown.
6. **The ladder's look-order fallback is unwitnessed** (attempt 2). A row is needed before any fold.
7. **Considered and rejected here:** `SlabType::Top/Bottom`, `Half::Top/Bottom` and
   `DoorHalf::Upper/Lower` are three spellings of one two-valued fact. Folding `SlabType` into
   `Half` needs the `Double` case kept and turns a 2-line `match` into a nested one — more lines at
   every use, and `DoorHalf` lives in `interact.rs`. Not done.

## Riskiest thing touched

`PlaceContext::click_half`: the facet slab and stairs both build their half from. It is pinned by
`sweep.txt`-derived rows at the strict 0.5 boundary on both sides (`64.0 + 2^-46` below,
`64.0 + 2^-46` above), which is why the comparison stays `> 0.5` in `f64` and the `bool` became a
`Half` without moving the boundary. The trapdoor refutation above shows what happens to a reader
who assumes it is the shared rule for every family.

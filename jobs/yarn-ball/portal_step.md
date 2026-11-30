# portal_step: the frame comes out of the cells, and a body crosses in the engine's world

Branch `w7/portal_step` off the newest `compose/b` tip `227d4d14` (which carries `w6/portal_wire` and
`w6/rail_wire`). Two files, one of them the law:

| file | before | after |
|---|---|---|
| `engine/law/src/portal_wire.rs` | 101 code lines (`PER_FILE=1 perl scripts/law-lines.pl`) | **256** (+155) |
| `engine/law/tests/portal_wire_witness.rs` | 252 lines, 4 tests | 420 lines, **6 tests** |

Crate: `law 18122 → 18277` code lines, 58 files; witnesses unchanged at 9821 rows (this lane adds no
row: it makes five existing ones run through the world).

## The generator, as a programmer would write it

`BlockUtil.getLargestRectangleAround(pos, axis1, 21, axis2, 21, predicate)` is the frame read back
out of the cells: the largest `axis1` × `axis2` rectangle of held cells around `pos`. Ported from the
26.2 bytecode, not from memory:

```rust
get_limit(held, from, dir, limit)          // how many cells dir away hold, at most limit
max_rectangle_location(heights) -> (span, height)   // largest rectangle in a histogram, stack scan
largest_rectangle_around(world, pos, axis1, 21, axis2, 21, held)
    // per column along axis1: the run of held cells along ±axis2, capped by the neighbour's run
    // then, for each top `at` of the histogram: the widest run and the tallest bar above it
    // the best area wins; min_corner = pos + axis1*(span.lo - base) + axis2*(at - min_min)
frame_at(world, pos) -> Option<(FoundRectangle, PortalAxis)>
    // the cell's own state, its HORIZONTAL_AXIS, and the rectangle of cells holding that state
```

Both `NetherPortalBlock` call sites use it, and the law now does too:

| jar | arguments | here |
|---|---|---|
| `getExitPortal @33-91` | `record, recordState.HORIZONTAL_AXIS, 21, Y, 21, p -> state(p) == recordState` | `frame_at(world, record)` |
| `getDimensionTransitionFromExit @0-67` | `entryPos, entryState.HORIZONTAL_AXIS, 21, Y, 21, same predicate` | `frame_at(world, entry)` |

The predicate is **state identity** (`if_acmpne` on `BlockState`), not `is(NETHER_PORTAL)` — a portal
of the other axis does not extend the rectangle. That is why `frame_at` compares `StateId`s.

`exit_portal` lost its `existing_frame: impl FnOnce(BlockPos) -> FoundRectangle` parameter: the
rectangle is read now, so no caller supplies a frame shape. `cross_portal` is the step end to end —
entry frame from the cells, `findClosestPortalPosition` or `createPortal`, exit frame from the cells,
`relative_position` → `exit_position` → `transit` — and returns a `Crossing` with every rectangle and
the record it kept, so a witness reads the step, not only the body's new position.

## What runs on the engine world, judged

1. **The read-back against the builder** (inside `portal_build_rows_run_on_the_engine_world`): for all
   72 jar-witnessed `createPortal` rows, after the law builds the frame in `SimWorld` over a
   `BoxWorld`, `frame_at` must return exactly what `createPortal` returned — `2` wide, `3` tall, the
   same corner, the same axis. A wrong port cannot pass even one row.
2. **The five jar-witnessed `PORTAL_TRANSIT` rows of `data/vehicles_wormholes.tsv`**, re-run through
   `cross_portal` with both frames **read out of the world** instead of taken from the row:
   `portal_transit_rows_cross_with_frames_read_from_the_world`. Four rows are shapes cells can hold
   (4×5, 4×5, 4×5, 3×4 / 2×3) and are judged on the jar's eight absolute values, bit for bit; the
   fifth, `E_TINY_ENTRY`, has a **0-wide** entry rectangle — a shape no cell can hold, the jar harness
   feeding the arithmetic — so it is counted and named, not silently dropped, and stays judged by the
   jar test that reads its table.
3. **The reach test on the engine's saved world**: `the_portal_step_runs_on_the_engine_world` loads
   `engine/world/tests/fixtures/world` with `world::WorldSnapshot` (the room `commands.txt` builds,
   chunks 256–257), writes two frames into it through the engine's own edit path, and crosses a
   player-sized body X→Z: the record search finds the far frame with no caller's help, both rectangles
   come back off the cells and equal the written ones, the body lands inside the exit frame's 2×3, on
   its floor and in its plane, and the yaw turns by `yaw_offset(X, Z) = 90` with the pitch untouched.

**No new `impl WorldMut` was needed.** The engine's world is `SimWorld<'a, W>` (`sim.rs:2645`) over
any `law::World`, and `WorldSnapshot` is such a world; `Wire::engine(&snapshot, dims)` is the whole
hunk. The *read-only* problem is elsewhere — see the blockers.

Rows run: `--lib` 80, `--test jar` 51, `portal_wire_witness` **6 passed / 0 failed** (7.3 s), every
other witness binary green, `--test replay -- --test-threads=1` green; `cargo test --offline -p law
-- --skip event_face` → `EXIT=0`, 0 failed.

## What still blocks `solve` from reaching a portal or a cart — one line each

1. **`law::tick` is read-only.** `pub fn tick(s: &mut PlayerState, world: &impl World, input: &Input)`
   (`core.rs:31`) cannot write the frame `createPortal` makes, so a tick can never cross; the mutable
   side lives in `SimWorld`, which `tick` does not take.
2. **`sim.rs`'s entity phase has no portal process.** `step_tick` (`sim.rs:2585`) runs Phase 4 over
   `falling_blocks`, `boats`, `pearls`, `living_and_crowd_push` and nothing else, and `WorldTick`
   carries no portal counter; `PortalProcessState` (80-tick wait, 10/300 cooldown) has no owner there.
3. **Nothing calls the wires.** `grep -rn "portal_wire::\|rail_wire::" engine/` outside the two files
   and their tests returns nothing, so the step is reachable but unreached.
4. **The cart has no slot at all.** `sim.rs` contains zero occurrences of `minecart`, `rail` or a
   `SimCart`, while boats get `SimBoat` + `tick_boats` + a `WorldTick` counter — so `rail_wire::tick`
   has no entity to run on and no phase to run in.
5. **A crossing needs a second world.** `cross_portal` maps a position inside one `WorldMut`; the
   destination dimension's `dims`/`border` and its cells are another `SimWorld`, so the step's output
   is a *request* (position, yaw, cooldown) that the server applies — the law models one world, and
   that boundary is where the teleport belongs.
6. **`plan::solve` has no mutable world.** `solve<S: CorridorSource>` (`plan/src/solve.rs:326`) plans
   over read-only corridor queries, so a portal can only appear to it as an edge in the corridor
   graph, never as a step it performs.

## Riskiest thing touched

`portal_wire::exit_portal`'s signature (the closure is gone) and the read-back's predicate. Both are
inside this lane's file, and both are pinned by the rows above: the 72 build rows for the shape, the
four transit rows for the arithmetic. The one thing no row pins is a rectangle larger than 5 in either
axis (`getLargestRectangleAround`'s 21-limit and the histogram tie-break): every jar row is at most
4×5, so a portal 21 wide or 21 tall would exercise code no witness reaches.

## For other waves

- **`sim.rs`** (not mine): put the portal step in Phase 4 — one `SimLiving`-style record carrying
  `PortalProcessState`, `exit_portal`/`cross_portal` called there, and the crossing returned as a
  request rather than applied.
- **`core.rs` / the server boundary** (not mine): a tick variant that takes `&mut impl WorldMut`, or a
  `Vec<Edit>` out of the tick, which is the same hunk `rail_wire` and every other writer needs.
- **`minecart`/`SimCart`**: the cart needs the `SimBoat` treatment — a slot, a phase call, and a
  `WorldTick` counter — before `rail_wire::tick` can be said to run.

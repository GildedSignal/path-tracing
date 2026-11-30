# rail_wire: the rail law run on a world

**Lane:** `w6/rail_wire`, worktree `D:/path-tracing-wt/w6-rail_wire`, from session HEAD `2261fc29`.
Files: `engine/law/src/rail_wire.rs` (new), `engine/law/src/lib.rs` (+1: `pub mod rail_wire;`),
`engine/law/tests/rail_wire_witness.rs` (new), `engine/law/tests/data/rail_wire.tsv` (new).

## The generator

A track cell states a direction and a shape, so the cell **is a segment**, and the cart's motion is
a constraint along that segment plus the `basis::body::MINECART` table — that recurrence is
`minecart::Minecart::tick`, unchanged. What was missing is the world side of it: until now the tick
only ever ran on a test double with its conditions handed in, so it never asked a world anything.
`rail_wire` is that seam and nothing else:

```
rail_under(world, position) -> Option<(BlockPos, RailInfo)>   // floor(position), or the cell below
                                                              // when that one is in BlockTags.RAILS
RailStep { cell, rail }                                       // the rail the cart ended the tick on
tick(world, &mut Minecart, CartConditions) -> Option<RailStep>
```

`RailStep` carries `RailInfo` whole on purpose: three of the law's rows hang off three different
parts of it — the shape is the constraint, `is_powered_rail && powered` is the `+0.06` boost, and
`is_powered_rail && !powered` is the brake.

## Lines (`PER_FILE=1 perl scripts/law-lines.pl`)

| file | before | after |
|---|---:|---:|
| `engine/law/src/rail_wire.rs` | — | 20 |
| `engine/law/src/lib.rs` | 90 | 91 |
| **law crate** | **17,352 / 26,374** | **17,373 / 26,439** |

+21 code lines, +46 witness rows (9,119 → 9,165 in 19 → 20 tables). This lane **adds** lines: it
wires law that existed (368 code lines in `minecart.rs`, plus the rail lookups in `WorldMut`) so it
can run and be judged, which is pipeline bottleneck 3. The deletion it enables is named below.

## Rows run

`cargo test --offline -p law`, target dir `D:/path-tracing-target/w6-rail_wire`:

| suite | result |
|---|---|
| `--lib` | 101 passed, 0 failed |
| `--test jar` | 21 passed, 0 failed (all 9,119 jar rows) |
| `--test rail_wire_witness` | 1 passed, 0 failed — the new 46 rows |
| `--test replay` | 31 passed, 5 ignored (no fixtures) |

`tests/rail_wire_witness.rs` builds five of the jar's own scenes as **cells in a world**
(`HashMap<BlockPos, StateId>`, which is the law's `WorldMut`) and steps the cart through
`rail_wire::tick`, asserting two things per tick:

- **the position and velocity bits are `server-26.2.jar`'s**, read out of
  `data/world_items_vehicles.tsv`'s `MC_TICK` rows rather than copied into this table, so the
  wiring is shown to move no number;
- **the rail the cart read** — cell, shape, `is_powered_rail`, `powered` — is what
  `data/rail_wire.tsv` states. That is the fact the test double could not express.

The five scenes, all five the brief names: `S1_BRAKE` (straight, golden rail unpowered: the brake),
`S2_BOOST` (straight, powered: the boost), `S3_CLIMB_EAST` (ascending slope, its whole 26-tick trace
— the cart is braked on the slope cell, stalls at `x = 5.14` and holds a fixed point for the last
two ticks), `S4_DESCEND_EAST` (descending slope), `S5_CURVE_SE_IN` (curve; the cell goes
`south_east` → `north_south` at `z = 20` between ticks 2 and 3).

## Two things the rows found

**1. The slope cell is a golden rail with no signal, not a plain rail.** `tests/jar.rs`'s
`S3_CLIMB_EAST` calls `add_rail([5,0,8], AscendingEast, false, true)` — `powered = false`,
`is_powered_rail = true`, so the cart is *braked* on the slope. My first table collapsed the rail
state into one `lit` flag (`is_powered_rail && powered`), which cannot tell a plain rail from a
golden rail that is off; with the slope cell built as a plain rail the witness stayed green through
tick 23 and then diverged at tick 24 — `px` `4014b1643d86e5f1` against the jar's `40147b0af49d0aa1`,
`py` `3fce2c87b0dcbe20` against `3fc7615e93a15420`, `vx` `3fb8ba8b6a67a04c` against
`3fa8ba8b6a67a050` (three of the six values; `pz`, `vy` and `vz` agreed). The table now carries both
columns and `RailStep` carries `RailInfo` whole. That is the cheapest demonstration of why a summary
flag was the wrong shape.

**2. `rails_tag_below` is not reached by any of the 46 rows.** Probed: deleting the
`if world.rails_tag_below(cell) { cell[1] -= 1 }` step from `rail_under` leaves all 46 rows green,
because an on-rail cart's height is set from the rail line and its floor is always the rail's own
cell — the five precedence-checked jar scenes never put a cart a block above its rail. So the rule
is held by a labelled assertion at the end of the witness (a rail at `[7,3,7]`, a cart at
`y = 4.0625` → `[7,3,7]`; at `y = 5.0625` → nothing), not by a row. A jar scene with a cart
*falling onto* a rail would judge it; none exists in the table.

## What another lane should own

- **`minecart.rs` can drop its private `rail_at_position` (4 code lines) and call
  `rail_wire::rail_under`** — they are the same rule, and one of them should not exist. Net of that
  deletion this lane is +17. I did not make it: `minecart.rs` is not my file.
- **`in_water` and `on_ground` stay the caller's, and that is what keeps two jar scenes out of this
  witness.** `S6_OFF_GROUND`/`S6_OFF_AIR` (7 rows) need `onGround` from a swept contact
  (`basis::sweep`), and `S9_WATER_FLAT`/`S9_WATER_SLOPE` (8 rows) need `isInWater` from
  `Entity.updateFluidHeight` over the entity's box — the box is an `EntityType` fact the law does
  not hold, and inventing a `0.98 × 0.7` here would be a number with no witness. A cart scene on
  waterlogged rails (the `waterlogged` property exists on `rail` and `powered_rail`, and
  `StateId::fluid_info` answers it) would judge the fluid read; that is the movement/contact lane's
  to build with the box.
- **The detector rail is not wired either.** `detector_rail_search_bb` and
  `evaluate_entity_inside` in `block_hooks` have no caller outside `tests/jar.rs`, and the block's
  20-tick `POWERED` schedule is `ticks`'. A cart senses that block by asking them; nothing about it
  belongs in this file.
- **`sim` does not implement `WorldMut`, so the engine's own world still cannot run this.** The
  only `WorldMut` impls are the trait's defaults plus `HashMap<BlockPos, StateId>`; `SimWorld` has a
  `cell` reader of its own and 2,132 lines of methods, and no `impl WorldMut`. Two reads (`cell`,
  `rail_at`'s default) and one write (`set`) are all this law needs, so that impl is the step that
  lets `solve` reach a cart. Nothing in `sim` ticks a minecart today either: `grep -c minecart
  engine/law/src/sim.rs` is 0.
- **`map/now.md` + `README.md` carry the derived yardstick**, which my branch bumps to
  `law 17373 code lines, 26437 raw, 52 files; witnesses 9165 rows in 20 tables` because the
  `commit-msg` hook's `scripts/yardstick.sh --check` demands agreement in the same commit.

## The riskiest thing

The scene layouts are **re-declared** in the witness (`tests/jar.rs` builds them inside a closure
that no other test can call), so one fact — where each of the five scenes puts its rails — now lives
in two test files. If the jar's scene ever moves, both move; and the witness's numbers are the jar's
only through `world_items_vehicles.tsv`, so `rail_wire.tsv`, that table, and the layout must move
together. The row count is pinned (`judged == 46`) so a silently shrunken scene fails rather than
passing on fewer ticks.

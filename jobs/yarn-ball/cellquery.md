# cellquery: four world traits → one cell query

**Owner:** engine/law/src/{portal,piston,minecart}.rs, basis/cell.rs, sim.rs (WorldMut/PistonWorld impls),
tests/jar.rs (TestPortalWorld/TestRails). No `map/` edits, no commits.

## The generator

One query parameterises every rule that edits the world:

```
WorldMut
  cell(pos) -> StateId                 the one state at a position
  set(pos, state)                      the edit a rule makes (shape + neighbours)
  set_flags(pos, state, flags)         the same edit with Mojang's update flags
                                       (18: no neighbour cascade; 3: cascade)
  dims() / border() / column_top(x,z) / within_border(pos)   the level's four bounds
  -- and nothing else: these are projections of cell(pos):
  solid(p)                 = cell(p).is_solid()                       BlockState.isSolid
  replaceable(p)           = can_be_replaced && fluid state empty      canPortalReplaceBlock
  has_horizontal_axis(p)   = cell(p) has property axis = x | z         the POI filter
  rail_at(p)               = cell(p).rail_info()                       BlockTags.RAILS
  rails_tag_below(p)       = rail_at(p.below()).is_some()
  is_redstone_conductor(p) = cell(p).is_redstone_conductor()
  piston_block(p)          = cell(p).as_piston_block()                 (already so, sim.rs:2661)
  sturdy(p, face), can_survive(p, state), has_scheduled_tick(p, block) (already so)
```

`PortalWorld` (8 declarations) and `Rails` (3) are deleted; portal.rs and minecart.rs take
`&impl WorldMut` / `&mut impl WorldMut`. `PistonWorld` (4) is **not** folded — see "not done".

The portal's write vocabulary went with them: `PortalBlock` + `portal_state` (3 blocks + 2 axis
cases, 21 code lines) are replaced by the cells themselves (`obsidian`, `StateId::AIR`,
`nether_portal` with `axis`), so the forcer writes the same alphabet every other rule writes:
`world.set_flags(p, cell, 3)` for the ring, `..., 18)` for the inside (portal.rs:583–604).

## Lines, measured (`PER_FILE=1 perl scripts/law-lines.pl`, before = `git show HEAD:`)

| file | before | after | what moved |
|---|---|---|---|
| engine/law/src/portal.rs | 487 | **484** | −`PortalWorld` (11), −`PortalBlock`+`portal_state` (21); +`portal_cell` (5), +`DimensionHeightBounds::default_mc` (4), +Write cells |
| engine/law/src/minecart.rs | 365 | **368** | −`Rails` (5), −`RailInfo::new` (8, dead); +`RailShape::{ALL, property, of_property}` (9, the state table's name both ways) |
| engine/law/src/basis/cell.rs | 521 | **551** | +11 answers on the one trait (13), +`StateId::is_solid` (4), +`StateId::rail_info` (7), +2 imports |
| engine/law/src/sim.rs | 2458 | **2465** | +`set_flags` (3), +`dims` (3), `set` rerouted |
| engine/law/tests/jar.rs | 4690 | **4696** | `TestRails` answers cells (11 vs 9), `TestPortalWorld` answers cells (34 vs 33 incl. the write log) |
| engine/law/src/piston.rs | 679 | 679 | untouched (blocked, below) |
| **five files** | **8521** | **8564** | **+43** |

The fold is **43 code lines bigger**, not smaller, and the honest accounting is that the inventory's
"89" counts the scaffolding only (20 declarations + 43 sim impl lines + 26 test-world impl lines).
Scaffolding did fall — 4 traits/20 declarations/92 impl lines → 1 trait/16 declarations/90 impl
lines — but a query's projections have to be *written once* somewhere (cell.rs), and the two test
worlds now state what their blocks *are* (a cell) instead of answering `solid`/`replaceable`/
`rail_at` separately. What the lines bought:

- portal + rails now run against the engine's world (they were reachable only from `tests/jar.rs`);
- `solid`, `replaceable`, `has_horizontal_axis`, `rail_at`, `is_redstone_conductor` are table
  projections, so a new block state answers them without touching a trait impl;
- one place for a world to answer, so a rule is parameterised by one trait.

## Rows (all bit-identical; nothing moved)

`cargo test --offline -p law --lib` → **100 passed**.
`cargo test --offline -p law --test jar` → **21 passed** (the filters named in the task:
`vehicles` = `jar_vehicles_and_wormholes` + `jar_world_items_vehicles`; `mounts_breath_void` holds
the `portal`/`poi`/`spiral` rows).
`cargo test --offline -p law --test replay` → **31 passed, 5 ignored**.

What pins each fold:

- **portal writes (flags + order)**: 72 `portal` rows in `tests/data/mounts_breath_void.tsv` — each
  asserts the base corner, the write **count**, and an FNV hash of the exact write log
  `flag|BLOCK|x|y|z`. The log is now produced from cells (`cell.block().name()` + `axis`) and
  `set_flags(..., 3 | 18)`; any change in flag, order, or cell would move the hash. 4
  `portal_missing` rows in `world/tests/fixtures/jar-boundaries.tsv` pin the same path for
  `nether_exit`.
- **portal search**: 40 `poi` rows (`find_closest_portal_position`), 3 `spiral` rows (1,089 columns
  each), 72 `portal` rows (the Y run: `column_top` at three terrain kinds and 10 height-bounds
  combinations in `portal.rs`'s own in-file tests).
- **rails**: 151 `MC_TICK` + 30 `MC_GET_POS` rows in `world_items_vehicles.tsv`, driven through
  `TestRails::add_rail` → a `rail`/`powered_rail` cell (shape + powered), `rails_tag_below` from the
  cell below, and the two wall-push scenarios through a stone cell
  (`is_redstone_conductor`). Shapes, slopes, brake/boost and the wall push are all unchanged.
- **the sim's own edits** (WorldMut impl in sim.rs): the 21 `jar` suites plus replay, including
  `jar_world_sim`; `set` = `set_flags(ALL)` so every existing `world.set` keeps its cascade.

`tests/perf_core.rs` compiles and runs (1 ignored): `StickyWorld` still implements `PistonWorld`.

## What is not done, and whose it is

1. **`PistonWorld` is the last copy** (4 declarations, 15 impl lines in sim.rs, 8 in `TriggerWorld`,
   8 in piston.rs's in-file `PlainWorld`). It needs `tests/perf_core.rs:148`'s `StickyWorld` moved to
   `impl WorldMut` — a `HashMap<BlockPos, StateId>` with `slime_block`/`stone` states, ~6 lines in a
   file my task does not name, and I did not touch it. My file set: the deletion is otherwise
   mechanical — `is_pushable`/`Resolver` take `&impl WorldMut`, `min_y`/`max_y` become
   `dims().min_y`/`dims().max_y`, `within_world_border` becomes `within_border`, and
   `PistonWorld::block` is already `cell(p).as_piston_block()`.
2. **`sim.rs:1424`** (`run_fluid_tick`'s `below_solid`) is the same projection as the new
   `StateId::is_solid`, spelled inline. One line, in a method I do not own.
3. **`World` (world.rs) has no heightmap**, so `column_top` is a provided default of
   `dims().max_y` ("the sky"). Measured: `create_portal`'s Y run is *invariant* to a `column_top`
   above the surface — every higher start descends to the same first-replaceable cell, and the
   `0 < d < 3` gate then compares the same candidate — so the default reproduces a true heightmap
   for this law, but it is a default, not the query. The live world should override it.
4. **`logical_height`** for `SimWorld` is derived as `max_y - min_y + 1` (exact for every vanilla
   dimension; the table's `logical_height` ≠ span rows are custom dimensions). `World` carries only
   `getMinY`.
5. **The 26.2 table has no `washed away:solid` column** (`hasFluidAdmissionTag()` is 26.3 only), so
   `is_solid` falls back to `!is_air && blocks_motion` there. In the 26.3 table the fallback differs
   from the jar's `isSolid` on **28 of 1,456 rows** (`*_sign`, `bamboo_sapling`). No witness covers
   those blocks for the portal — but a 26.2 regeneration should carry the column.
6. **The POI axis filter is unwitnessed**: no row makes `has_horizontal_axis` refuse a record, so
   `TestPortalWorld` keeps answering `true` for its row data (as `PortalWorld` did). A stale-record
   row would pin it; it also means the test world's cells and its answer for the POI positions
   disagree by design.
7. `Rails` was `&(impl Rails + ?Sized)`; the fold drops the `?Sized` (no `&dyn` caller existed).

## Riskiest thing touched

`StateId::is_solid` — a projection that did not exist before, and the portal's frame host turns on it
(`can_host_frame` requires solid below the base). The only rows that witness it are the 72 `portal`
rows' stone/air terrain; the 26.3 column and the 26.2 fallback disagree on 28 states.

Also worth knowing: `TestPortalWorld::stone` caches the one stone state in a `OnceLock`, because
`BlockId::of` allocates a `String` per call and the forcer reads ~10⁶ cells per 72 rows. Measured on
`jar_mounts_breath_void`: **5.53 s / 5.61 s** with the allocating form, **0.63 s / 0.53 s** with the
cache (same binary, same run conditions).

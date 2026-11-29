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

## CERTIFICATE (wave 6): "what the body was in last tick"

The audit's items 9 and 10 are `dedup-data.md` **1.10** and **1.11** (that file exists only at
`130d2097`; at HEAD 9a56d9f4 it is gone), and both name the same defect: the body's medium is
stored and passed as a bool per medium instead of as one row.

**The behaviour.** A body's medium one step ago decides whether a sprint may start
(`core.rs:162,164` through `underwater`) and whether a powder-snow climb lifts it (`core.rs:365`),
so the step reads the medium of the position the body stood at *before* this step moved it.

### The decision, with the rows

*It is not derivable from the crossing, and it is not state either — it is a second copy of a
field the state already holds.*

- The eye's value read at `core.rs:584` (`underwater = was_eye_in_water && in_water`) and again
  at `core.rs:496`'s second `immerse` is `eye_in_water` **as of step entry**. `core.rs:61` copies
  it before this step's own writers clobber it (`core.rs:583`, once per `immerse` call). The value
  itself is the eye answered at the *previous* step's entry position — two positions old — so no
  query of the present world rebuilds it: **the crossing cannot answer its own before half, which
  is why vanilla stores `wasEyeInWater` at all** (`bot/src/pathtracing/PlayerSnapshot.java:93`).
- But the port already stores that answer under its own name: `eye_in_water` is a wire field
  (`state.rs:139`, wire `state.rs:232`). `was_eye_in_water` is the same bit in a second slot.
  The crate says so itself: `state_reads.rs:31` declares both "was" fields in
  **`TICK_WRITES_FIRST` — overwritten whole before the law reads them**, and
  `engine/words/src/segment.rs:17` cuts state changes on `underwater, eye_in_water,
  in_powder_snow` and never on the mirrors. No part of the law reads an incoming `was_*` value.
- `was_in_powder_snow` is weaker still: `core.rs:60` *moves* `in_powder_snow` into it, and the
  collector wrote `in_powder_snow` at `core.rs:647` **after** the previous step's move — so the
  bit is the body's `inside` answer at the position it still occupies at the start of this step.
  That is a cached **cell query at the current position**, not history: the certifying invalidator
  is an edit to the cell the body stands in (pipeline.md: "what breaks a certificate is an edit:
  the cell itself"). The crossing needs nothing from the past for it.

Rows, measured by mutating one line at a time in a scratch tree (reverted; `git status` clean, no
code committed):

| mutation | result |
|---|---|
| `core.rs:61` → `s.was_eye_in_water = false` | `--lib` 101 green; `--test jar` **20/21 tables green, exactly one row fails**: `data/player_elytra_damage.tsv:188` (`EFFECT_DOLPHIN 0 0 1 3f800000 …`, `jar.rs:2908` "sprint preserved") — the row where a seeded underwater sprint must survive the gate at `core.rs:162` |
| `core.rs:60` → `s.was_in_powder_snow = false; s.in_powder_snow = false` | `--lib` 101 green; `--test jar` **21/21 green, 9,231 rows in 34 tables unchanged** — no row in the corpus drives the powder-snow climb (`core.rs:365`), which needs `leather_boots` and powder snow across two ticks and has no column in any table |

Provenance: `player_elytra_damage.tsv:188` is **jar** (the `EFFECT_DOLPHIN` harness case, read by
`jar_player_elytra_damage`). The two fields themselves are **jar** observations
(`bot/src/pathtracing/PlayerSnapshot.java:93,99`; bool order `bot/src/pathtracing/StateBits.java:43`),
and `lab/fixtures/README.md` says no live recordings are in-tree, so no replay row exercises them.
Everything else above is **derived** from the crate (`core.rs:60,61,365,496,583,584,647`;
`state.rs:139,143,232,233`; `state_reads.rs:31`; `words/src/segment.rs:17`).

### The fold

One row type, taken twice. `basis/body.rs` already has the crossing **shape** —
`Medium::Steady(bool)` / `Medium::Crossing { water_before, water_after }` (`body.rs:73-77`), applied
before the move as inertia and after it as drag (`body.rs:127-132`) — and it is fed a bool, which is
the defect: `body.rs:149` (`tick(…, in_water)`), `pearl.rs:112,237,338` (`PearlState.in_water`,
written only at 338), `items.rs:433` (water vs `LAVA_DRAG`). `underwater`, `eye_in_water`,
`in_water`, `in_lava`, `in_powder_snow`, `water_height` and `lava_height` are seven folds of the
same row, computed in one place (`core.rs:559-593` walks the box three ways: `has_fluid_in`, then
`loaded` per column, then `fluid_block` per cell).

So the recurrence is **`basis::cell` + a one-step lag**, and the two "was" bits are that lag written
twice. The primitive it decomposes into is the cell query, read at two positions; of the existing
generators, `body::Medium` is the one I suspect is compound: it is the cell row at the crossing,
collapsed to a bool per medium.

### The schema bump, written out and not performed

`engine/law`'s codec is another lane's, so nothing below is edited:

1. `state.rs:232-233` — two entries leave the wire list, so `PlayerState::bits` (`state.rs:254`)
   loses two words and **every wire index above 37 shifts**. `engine/plan/src/deviation.rs:25`
   indexes its `FIELDS` table by that fixed prefix (`was_eye_in_water` 37, `was_in_powder_snow` 39)
   and must be renumbered; the recorded columns `wasEyeInWater`/`wasInPowderSnow` become
   `unobserved` unless a mirror keeps writing them.
2. `codec.rs:12` — `SCHEMA = LAW_HASH`, and `build.rs:7-13` hashes `engine/law/src/**`,
   `build.rs`, `engine/world/src/**` and `engine/law/tests/data/**`. The bump is not a number to
   increment: it is automatic, and every stored record then answers `Refusal::Version`
   (`codec_proof.rs:138`) — all `CorridorProof`s (`solve.rs:308,489`) and every `codec_proof`
   witness go stale.
3. `engine/native/examples/state-fixture.rs:10-11` (round-trip text) and
   `engine/law/tests/replay.rs:121-123` (seed map) lose two names.

**Recommendation: do not bump.** Keep the two slots as pure mirrors — they are already declared
write-before-read — and delete the *reads*, which is where the fold above lands. That needs no new
field and no wire change, and it keeps the recorder comparison that is the only witness either
field has.

### Item 1.11: what a medium row must be, and what it needs from me

The crossing certificate wants **one row per cell**, and the body's bool becomes a row parameter:

```
medium(pos) -> { loaded: bool, fluid: FluidKind, level: f32, flow: Vec3, inside: Inside }
mediums(lo, hi) -> the same rows for a box, walked once
```

- `basis/cell.rs` at HEAD answers **states**, not media: `StateId`, `Rules` (`is_solid`,
  `replaceable`, `has_horizontal_axis`, `rail_info`, `water_container`, `fluid_boundary`), and the
  whole 13-field `Block` through `World::fluid_block`. There is no fluid *fold* and no medium view.
- What I would add, if `basis/cell.rs` were still mine: `medium(pos)` as above plus the region
  walk, so `immerse` makes one call instead of `has_fluid_in` + `loaded` per column +
  `fluid_block` per cell (`core.rs:563-582`), and the eye cell falls out of the same walk instead
  of the coordinate test at `core.rs:575`.
- Why the bool cannot be `water`: powder snow is a block's `inside` (`Inside::PowderSnow`,
  `world.rs:148-164`), not a fluid, so a water-only crossing can never carry `core.rs:365`; the row
  must carry `inside` as well as `fluid`. And `Medium::Crossing`'s before half must stay a carried
  bit for the eye (history, above) and may become a fresh row for the body (cache, above) — the two
  halves are not symmetric, which is exactly what a bool per medium hides.

# World and shape surface: one row per block answer, one test per cell

Lane `w11/world-shape-fold`, base `7c5811ad`. Owned files: `engine/law/src/world.rs`,
`engine/law/src/shapes.rs`, `engine/law/src/world_hooks.rs`. Nothing else is touched.

## The generator

**A block is a cell, and a cell is a row.** `basis::cell` already says it for shapes, friction,
flags and the inside/step hooks; this lane says it for the answers `world_hooks` and `world`
were still writing as code:

```
sensor(row, field) -> write log
  row   = sensors::SENSORS[class]        # map, face, support, press, release, flags, feedback
        + TRIGGER_ROWS[class]            # hand_press, reads          (the two trigger-only columns)
  field = row.map.of(count)              # count from the trigger set the row reads
  write = SET(pos, state.with(field), row.flags)
        + NEIGHBOR(pos), NEIGHBOR(pos + row.support)
        + SCHED(pos, row.press) if field > 0
        + feedback(pos, field, previous) if row.feedback == Level
```

The plate, the button, the tripwire wire and the tripwire hook are four rows of that one writer
(`SensorPulse`). A class now contributes a payload and its row selector, never a write.

## Per rule: the generator it is a row of, and its parameters

### `world_hooks.rs`

| Rule | Generator | Parameters |
|---|---|---|
| bucket place / waterlog / sneak redirect / evaporation / pickup | `cell` (the write) + `step` (the held amount) | the fluid's `WaterContainer`, the replace tags, the dimension's water-evaporates bit, the game mode's infinite materials, the block's survival rule |
| the stack after a use (`create_filled_result`) | `step` (one saturating decrement, one placement) | content, count, creative, inventory-has-room |
| pressure plate: field, hold, face, announcement, flags, feedback | `sensors::SENSORS` row `plate_standard` | the signal `map` (`Binary`, or `Weighted { max }` from the state's weight), `press` 20 / 10 |
| which bodies a plate counts | row `map` + `TriggerEntity` filter | `mobs_only` (stone), touchdown box (14×4/16 column) |
| button: press by hand, hold, face, announcement, flags | rows `button_stone` / `button_wood` | `press` 20 / 30, the cell's connected direction |
| tripwire wire: body in its own shape, release echo | row `tripwire_wire` | `press` 10, `release` 0, `UPDATE_ALL` |
| tripwire hook: run sense, face, hold, feedback | row `tripwire_hook` | `press` 10, `Support::Attached` = `FACING.opposite()`, two-bit feedback |
| which class a cell is, what its recheck reads | `TRIGGER_ROWS` (2 rows) | `hand_press`, `reads` (`Bodies` / `Arrows`) |
| the pressed write, its neighbours and its tick | `SensorPulse` (one writer) | pos, row, cell, field, attached cell |
| tripwire line scan | `ray` (a 1..42 cell walk) | direction, `from`, changed distance, the changed wire |
| a cell's write with its flags | `cell` | the row's `flags` column (plate 2, button 3, wire 3, shears 260) |
| plate certificate (`PlateOccupancy`) | `contact` (a set edited only on a crossing) | the occupants' indices |

### `world.rs`

| Rule | Generator | Parameters |
|---|---|---|
| a cell's collision shape in the body's context | `cell` (the shape column, resolved by context) | feet_y, descending, fall_distance, leather boots |
| powder snow's three answers | `cell` — a hook the shape column cannot hold | fall distance, boots, above, descending |
| which cells a world can occupy | `sweep`'s cell set | the query box, the cell range |
| a cell's shape against a body | `sweep` (`shape_meets`: the full-cell fast path and the plane test) | bounds, offset |
| suffocation | `sweep`, the same test | bounds, context |
| which cells to skip | `sweep` (the row walk: one x-span per (z, y)) | the box's `collisionWithinCell` |
| fall-damage resetting clip | `ray` | from, to, the water surface or resetting column |
| fluid surface height and current | `cell` (fluid column) + the four horizontal faces | raw amount, falling, `blocks_motion`, `solid_faces` |
| contact damage | `contact` (a damage-type row) | amount, exhaustion, fire, armor bypass |
| the level's facts | `cell`/level row | min_y, fast_lava, difficulty, natural regeneration |

### `shapes.rs`

| Rule | Generator | Parameters |
|---|---|---|
| a box set as its cell grid | `cell` (the shape row) | the boxes; `ShapeData::of` derives the four flags once |
| per-box clamp along one axis | `sweep` | axis, body, distance, outcome |
| does a box set meet a body | `sweep` / `ray` presence | the axis index ranges |
| would a box set meet a moving body | `sweep` (moved against wanted) | movement, inflation |
| clip along a segment | `ray` | from, to, nearest |
| the vector and box algebra | `body` / `sweep` vocabulary | — |

## What changed, in code lines (`perl scripts/law-lines.pl`, `#[cfg(test)]` excluded)

| File | Before | After | Net |
|---|---|---|---|
| `engine/law/src/world_hooks.rs` | 1001 | 939 | **−62** |
| `engine/law/src/world.rs` | 596 | 595 | **−1** |
| `engine/law/src/shapes.rs` | 483 | 469 | **−14** |
| total | 2080 | 2003 | **−77** |

Whole-file totals (comments included): 2867 → 2838 (−29). The code shrank while the doc grew by 48
lines, because the generator is now named at each rule.

## The rows that prove it

Full `law` crate suite, my own target directory, offline: **every binary green, no row moved**.

- `--lib` 94 passed, 1 ignored; `--test jar` **52 passed** (the whole jar witness suite, not a filter).
- `--test sensors_witness` 12; `--test certificate_witness` 10; `--test replay` **31 passed, 5
  ignored**; `--test fluid_flow_witness` 11, `--test fire_witness` 2, `--test env_damage_witness` 2,
  `--test boat_witness` 2, `--test climb_witness` 3, `--test piston_witness` 5 (1 ignored),
  `--test rail_wire_witness` 2, `--test portal_wire_witness` 6, `--test items_law_witness` 4,
  `--test containers_witness` 1, `--test clock_wheel_witness` 7, `--test population_witness` 1,
  `--test growth_witness` 3, `--test light_witness` 4, `--test weather_witness` 3,
  `--test cooking_witness` 6, `--test anvil_witness` 3, `--test blast_witness` 2,
  `--test charge_witness` 3, `--test trading_witness` 16, `--test certificates` 5,
  `--test provenance` 3.
- The folds are pinned by: `jar::jar_world_hooks` (every plate, button, tripwire and bucket write log
  replayed against `tests/data/world_hooks.tsv`), `sensors_witness` (the six rows against the jar's
  `SET`/`NEIGHBOR`/`SCHED` logs), `world_hooks::plate_occupancy` (the certificate against the poll,
  every edit), `shapes::fast_path_tests` and `shapes::known_disagreements` (the two collision and
  overlap searches), `replay` (block worlds end to end).

## Hooks that are still code rather than rows: 8

Counted as block answers a row could state and does not:

1. `PRESSURE_PLATE_SHAPE` and `PRESSURE_PLATE_SHAPE_PRESSED` (the plate's `getShape`, two answers).
2. `PRESSURE_PLATE_TOUCH_AABB` (the plate's touch box).
3. `ButtonState::shape` + `wall_sensor_shape` — the button's `getShape`.
4. `tripwire_hook_shape` — the hook's `getShape`.
5. `TripwireWireState::shape` + its two constants — the wire's `getShape`.
6. `powder_snow_shape` (`world.rs`) — the one collision answer the shape column cannot hold, because
   it reads the body's fall distance and boots.
7. `emit_hook_state` — the hook's two-bit feedback (the jar's `emitState` edge).
8. the bucket's content → sound (`emit_empty_sound_and_event`), whose twin `bucket_source` (content →
   source state) is already three `OnceLock` rows rather than a match.

Five of the eight are the **selection** shape (`getShape`), which is a different jar getter from the
**collision** shape the `cell` table carries. These four classes are built `.noCollision()`, so their
collision column in `models.tsv` is empty on purpose, and their selection shape varies with state
(plate `SHAPE`/`SHAPE_PRESSED`, button `powered`, wire `attached`, hook `facing°`). Putting them in
the table would mean a second shape column generated from `getShape` — a generator change in
`engine/world`, not in my files.

## Gaps I refused to patch, and what a later wave should own

- **The ten-body disagreement stays.** `ShapeView::intersects` finds overlap cells with
  `overlap_range` and `collide_report` with `find_index`; `shapes::known_disagreements` pins the ten
  bodies where they differ (every one at a ±1e-7 plane, always `overlap_range` = no). Folding one
  onto the other would move those calls, so it is left as inherited evidence, not as a fold.
- **`PlateOccupancy` has no caller.** 55 code lines plus two `#[cfg(test)]` rows: the plate's
  certificate, documented as "a set edited only on a crossing answers exactly as the poll", and
  nothing in the law reads it. `sim.rs` still polls every body for every plate position
  (`check_world_hooks`). Wiring it means editing `sim.rs`, which I do not own; deleting it would
  delete its two witness rows, which I will not do.
- **The trait's visitor cannot become the primitive.** `ReplayWorld` (`tests/replay.rs`) implements
  only `extra_collisions`, so making `visit_extra_collisions` the source would drop its shapes from
  the sweep in a witness test. `BoxWorld` keeps both forms.
- **`BucketContent` is a second `FluidKind`.** Two three-valued enums for one fact (`Empty`, `Water`,
  `Lava`) in `world.rs` and `world_hooks.rs`. A `pub use FluidKind as BucketContent` fixes the law
  side but not `interact.rs`/`sim.rs`/`jar.rs`, which name `BucketContent` in their signatures.
- **`cell.rs` keeps `ButtonState::ticks_to_stay_pressed`**, a second copy of the row's `press` column
  that the law no longer reads (`ButtonState::sensor` selects the row and the row supplies the hold).
  Its owner should delete the field; I cannot.
- **`TRIPWIRE_DIST_MIN`/`MAX` (1, 42)** are a parameter of `Sense::Run`, still constants here because
  `sensors.rs` states the range in prose only.
- **The row columns `sense`, `until`** are not read yet: the shipping path still schedules through
  `CellEvent::ScheduleTick` rather than the wheel. That is the sensor certificate's half
  (`sensors::deadline`), owned by `sim.rs` and `certificate.rs`.

## Machine notes

- Every command ran with its own target directory: `CARGO_TARGET_DIR=/d/path-tracing-target/world-shape-fold`,
  `CARGO_BUILD_JOBS=2`, `--offline`, `-p law` only.
- Line numbers above come from this worktree's `scripts/law-lines.pl` (code lines, `#[cfg(test)]`
  excluded). The session's newer counter includes the tests and carries a row floor; it will read
  different numbers for the same files.
- The commit's one edit outside my files is the yardstick's own quoted block: `README.md` and
  `map/now.md` each carry the line `scripts/yardstick.sh --check` compares against the tree, and the
  law moved by 77 code lines, so the hook refuses any commit until both are re-pasted
  (`law 20604 code lines, 31716 raw, 71 files; witnesses 11414 rows in 85 tables`). No other byte of
  `map/` is touched. **`map/now.md` line 13 repeats the 20,681 figure in prose** — a second copy of
  the instrument's number that no command produces; only the integrator can reconcile it, and the
  merged tree will want a fresh paste of both.

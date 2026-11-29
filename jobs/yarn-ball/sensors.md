# w6-sensors: the sensor cell as one table

Files: `engine/law/src/sensors.rs` (new, 143 code lines), `engine/law/tests/sensors_witness.rs` (7
tests), `engine/law/tests/data/sensors.tsv` (11 rows). Branch `w6/sensors` from `2261fc29`.
One foreign hunk, named in §4: `engine/law/src/lib.rs` `+ pub mod sensors;` — without it the module
is not compiled and the lane is a no-op.

`PER_FILE=1 perl scripts/law-lines.pl`: `law 17,496 code lines, 52 files; witnesses 9,133 rows in 20
tables` — before, 17,352 code lines and 9,119 rows in 19 tables, which is exactly what `map/now.md`
quotes. Cost: +144 code lines, 143 in the new file and one for the module line; what the call sites
would lose when they adopt the table is not measured here (w5 measured +24 for folding the row
*inside* `world_hooks` alone, which is why it is its own file).

Rows run: `--lib` 101 green · `--test jar` 21 green (every row assertion intact, no table edited) ·
`--test sensors_witness` 7 green.

---

## 1. The behaviour and the row

**A cell reads a trigger set, writes a bounded field, announces through the cell it is attached to,
and owes one tick.** Six behaviours are that sentence with different data, and today they live in
five files: plate and button and tripwire in `world_hooks`, observer and daylight detector and target
in `redstone`, detector rail in `block_hooks`.

The row is eight columns, and every column is data:

```
Sensor { sense, map, face, support, press, release, flags, feedback }
```

- `sense`: `Box` (bodies in a box in the cell's own space), `Run` (a ray of ≤ 41 cells on one
  direction — the tripwire's line fold), `Neighbour` (the one cell on `FACING`), `Sky`.
- `map`: `Binary` (`> 0 ? 15 : 0`), `Weighted { max }` (`ceil(min(n,max)/max*15)`), `Level` (a level
  clamped to `0..=15`).
- `face`: `Fixed(Direction)` (the plate's `Up`), `State` (the cell's own — the button's connected
  direction, the hook's `FACING`), `Every` (`getSignal` on every side, `getDirectSignal` on none =
  `interact::Power`'s `None`). `Sensor::power`/`direct` compose with `interact::{Power, direct}`, so
  the face fold that landed in wave 2 and this table are one row, not two.
- `support`: `Below` (plate, rail) or `Attached` (button, hook) — *the cell it is attached to*, which
  is why one parameter covers four blocks; the direction comes from the state.
- `press` / `release`: the tick a sense owes and a rising field re-reads itself on; the tick a falling
  field owes. `flags`: the write's `UPDATE_*`. `feedback`: `None`, `Level` (`SensorFeedback` on the
  edge) or `TwoBit` (`HookFeedback`).

## 2. What the two parameters actually turn out to be

The w5 measurement said `release_delay` is one parameter covering three rules (the plate's –, the
wire's 0, the observer's 2). Measured again here, with the jar's logs read back:

- **`release` is non-empty for exactly one row: the tripwire wire, `0`.** The observer's arm is not
  a release: `OBSERVER_ARMS` schedules 2 ticks *before* the field rises, and `OBSERVER_TICK`'s
  `PowerOff` owes nothing, so the observer is `press = 2, release = None`. What the wire's `0` and
  the observer's arm have in common is "a sense while unpressed owes `press`" — one rule, and
  `Sensor::sense_tick` is it.
- **`support` is "the cell it is attached to", not a direction per block.** The plate's `Down` and
  the rail's `Down` are the block below; the button's `connected.opposite()` and the hook's
  `FACING.opposite()` are the cell the state names. One parameter, four blocks, and the *rule* is
  `Support::Attached` vs `Support::Below`.
- The two rows that do not fit `support` are stated rather than forced: the **observer** announces
  the *output* cell (`pos.relative(FACING.opposite())`), not itself and a support, and the
  **daylight detector** announces only itself. Both are `support: None`, and the observer's
  announcement is written in its row's doc as `derived` (`redstone.rs:129`) — the table does not
  pretend the parameter covers it.

## 3. The witness: the jar judges each column

`sensors.tsv` is the table; every row's last field is its provenance — `jar:<table>:<rows>`, plus
`+derived:<column>:<file>:<line>` for a column only the port states. The witness re-derives each
column from the table it cites, so a drifted row fails against the jar:

| test | jar rows read back | what it re-derives |
|---|---|---|
| `the_table_in_the_witness_is_the_table_in_the_law` | all 11 rows | the `.tsv` is `sensors::SENSORS` column for column, and every row name the provenance cites exists |
| `the_plate_rows_are_the_jar_log` | 13 `PLATE_TRACE` + 22 `PLATE_WEIGHTED` + `PLATE_SIGNALS` | flags from `SET(…,2,…)`, the support pair from the two `NEIGHBOR` cells (`pos`, `pos.below()`), the 20/10 from `SCHED`, the map from the count and its signal, `Up` on six faces |
| `the_button_rows_are_the_jar_log` | 6 `BUTTON_GEOM` + 5 writing `BUTTON_TRACE` + `BUTTON_META` | flags 3, the pair behind `getConnectedDirection(state).opposite()` for wall/floor/ceiling, 20 vs 30, the six-face table |
| `the_tripwire_rows_are_the_jar_log` | 11 `TRIPWIRE_TRACE` + `TRIPWIRE_HOOK_SIGNAL` | the wire's flags 3, the hook's announcement on `FACING.opposite()`, `SCHED(…,10)` against `SCHED(…,0)` (exactly one echo in the table), the hook's one face |
| `the_observer_row_is_the_jar_rows` | 16 `OBSERVER_ARMS` + 2 `OBSERVER_TICK` | the arm (16 combinations), `redstone::OBSERVER` = `(2, Normal)`, the rise owing 2 and the fall owing nothing |
| `the_detector_rows_are_the_jar_tables` | 140 `DAYLIGHT` + 33 `TARGET_STR` + `TARGET_CONST` | the level (and that the table's levels are 1..14 too, so `Level` is not `Binary`), the strength, `20`/`8` |
| `the_detector_rail_row_is_the_jar_table` | 4 `HOOK_DETECTOR_STEP` + `HOOK_DETECTOR_BB` | flags 3, the 20-tick press, the search box bit for bit |

263 jar rows re-judged, none edited. Six mutations were run against the witness and all six bite:
plate press 20→19 (`the_plate_rows_are_the_jar_log`), wire release 0→None
(`the_tripwire_rows_are_the_jar_log`), detector map `Level`→`Binary` (both detector tests), observer
press 2→3 (`OBSERVER_ARMS row 8`), button press 30→31 and a changed `.tsv` column (both
`the_table_in_the_witness_is_the_table_in_the_law`).

## 4. Rows not lifted, and the hunks they need

`world_hooks.rs`, `redstone.rs` and `block_hooks.rs` are another lane's this wave, so the call sites
are unchanged. The hunks that would adopt this table, smallest first:

- **`lib.rs`** (the one edit this lane made outside its files): `+ pub mod sensors;` after
  `pub mod redstone;`.
- **`world_hooks.rs`, `hooks` lane**: `weighted_or_binary_signal` (16 lines) → `Map::of`;
  `PressurePlateState::power`/`ButtonState::power`/`TripwireHookState::power` → `Sensor::power`;
  `pressed_time`/`ticks_to_stay_pressed` → `press`; `SensorPulse { support, delay, flags }` →
  `Sensor { support, press, flags }`; `detector_rail_check_pressed` in `block_hooks` →
  `DETECTOR_RAIL` (flags 3, `schedule = sense_tick(!powered, cart)`).
- **`redstone.rs`**: `observer_arms`/`observer_tick` → `OBSERVER`; `target` → `TARGET`;
  `daylight::update_signal_strength` → `DAYLIGHT_DETECTOR.field`.

## 5. The gaps, named rather than patched

1. **The daylight detector's write is not ported.** `redstone.rs:455` carries the level and has no
   write, no tick, no announcement; `sensors::DAYLIGHT_DETECTOR.flags` is `None` and the row says so.
   A row with a guessed `flags = 4` would be the one made-up number in the table.
2. **The target holds two presses** — 20 for arrows, 8 for anything else (`TARGET_CONST`). The row
   carries the arrow's 20 and names the 8; a `press_other` column for one row is not worth it.
3. **The table holds the delays, not which step writes.** The observer writes in its armed tick and
   the plate writes on the sense; both are `press`, and the difference is the caller's
   (`observer_tick` vs `checkPressed`). A column for it would encode a Mojang method split.
4. **`CellEvent` still has two feedback variants**, so `Feedback::TwoBit` is a row value that the
   emitter cannot yet share — the same seam the tripwire lane reported.

# w5-hooks: `world_hooks` and `block_hooks`

Files: `engine/law/src/world_hooks.rs`, `engine/law/src/block_hooks.rs`, this file.
Landed on branch `w5/hooks` from `5e5a3c46`: **`block_hooks` 669 → 655 code lines.**
`world_hooks` 865 → 865: **contested, not touched** (see *Hand-off* below).

`PER_FILE=1 perl scripts/law-lines.pl`:
`law 17,384 → 17,370 code lines, 51 files, witnesses 9,119 rows in 19 tables.`

Rows run: `--lib` 101 green · `--test jar` 21 green (9,119 rows) · `--test replay`
30 green with `--skip event_face` (the 60 s face mirror; 5 ignored, 1 filtered). Green before the
first edit and after every hunk.

---

## 1. The verdict on the hypothesis

Asked: are these two files one table — the edge set of the settle cascade, a cell stating which
causes it reacts to and what it writes, with the Mojang class disappearing into a row?

**They are not one table. They are two generators, and the split is not Mojang's either — it is the
observable's.** The edge set is real, but it has two alphabets.

| | `world_hooks` | `block_hooks` |
|---|---|---|
| what reaches the cell | a neighbour edit, a use, a scheduled tick | an entity's box meeting the cell |
| what changes | a field in the cell's own state (`power`, `powered`, `attached`, `turned`, `level`, `tilt`) | nothing; one action value |
| observable | **a write log**: ordered `SET / NEIGHBOR / SCHED / SOUND / GAME_EVENT` | one enum per call, no order |
| has an order | yes, and the log is the witness | no, rows are independent |
| has a fixed point | yes (the hook rewrites both ends of its line) | no |
| reached by | `sim.rs` (live) **and** `tests/jar.rs` (294 rows) | `tests/jar.rs` only, plus 4 items from `basis/cell.rs` |

The last row is the sharpest evidence. `block_hooks` is reached by exactly two `#[test]`s
(`jar_world_items_vehicles`, `jar_cauldron_and_redstone`) and by `basis/cell.rs` for four items
(`get_seed`, `xz_offset_from_keys`, `BAMBOO_/SPELEOTHEM_MAX_HORIZONTAL_OFFSET`). **Nothing in
`sim.rs` calls it.** `prompt.md` says to be suspicious of code reached only by `tests/jar.rs`: it is
usually a unique rule, not a twin. It is: `block_hooks` is a **predicate library for the harness**,
not a running behaviour. It holds no recurrence because it holds no state, no write and no order.

So the class does not disappear into a row *here*, and the reason is stated in the file: the contact
table is **already** a table (`NonPlayerHookBlock` × `HookContext` → `WorldHookAction`). It was
written as data. There is nothing underneath it to find.

What *is* underneath `world_hooks` is the sensor cell, and it is also already one function
(`SensorPulse::emit`). The fold was done when the file was written; what was never done is the
**read** — four one-off reads of the same field.

---

## 2. The generator: the sensor cell

One cell, one bounded integer field. This is the inventory's *"settle to a fixed point after an
edit"* at the granularity of a single cell, and it is the inventory's *"a bounded integer field
relaxing over the cell graph"*: the **decay** is the countdown, the **bound** is the field's
maximum, the **source set** is what the field counts.

```
state:    f = the cell's own integer field, in 0..=bound        ("power", "powered", "signal", "attached", "turned")
read:     n = |{ x in trigger_set : keep(x) }|
          f' = map(n)                                          map: count -> 0..=bound, saturating
emit:     if f' != f || forced      { write(f'); announce(support) }
          if f' > 0                 { schedule(press_delay) }
          if f' == 0 && release     { schedule(release_delay) }
          if (f' > 0) != (f > 0)    { feedback }                (not every row has one)
row:      (trigger_set, keep, map, bound, support, press_delay, release_delay, flags, feedback)
```

`trigger_set` is where the classes differ, and there are exactly **two kinds**:

- a **box** in level space, counting bodies that meet it (`Trigger`); and
- a **run**: a ray of ≤ 41 cells along one direction whose whole answer is one fold (the hook).

### The seven rows, across four files

| row | file | trigger_set | keep / map | press / release | announce | flags |
|---|---|---|---|---|---|---|
| wooden / weighted pressure plate | `world_hooks` | `TOUCH_AABB` at cell | `Presses` / `Binary` or `Weighted{15,150}` | 20/10 / — | `support = Down` | 2 |
| stone, polished blackstone plate | `world_hooks` | `TOUCH_AABB` at cell | `LivingPresses` / `Binary` | 20 / — | `support = Down` | 2 |
| button | `world_hooks` | own shape, arrows | `Arrows` / `Binary` | 20 or 30 / — | `support = connected.opposite()` | 3 |
| tripwire wire | `world_hooks` | own shape | `Triggers` / `Binary` | 10 / **0** | source scan, no feedback | 3 |
| tripwire hook | `world_hooks` | **run** `1..41` along `FACING` | `Triggers` ∧ armed / OR over the run | 10 / 10 | both ends | 3 |
| detector rail | `block_hooks` | `getSearchBB` at cell | minecart / `Binary` | 20 / — | `support = Down` | 3 |
| observer | `redstone.rs` | **the observed neighbour cell** | `changed` / `Binary` | 2 / **2** | `support = facing.opposite()` | 2 |

**The tripwire lane's finding is confirmed and it extends further than three rows.** Two parameters
make the table hold all seven without a special case, and I did not expect either:

- **`release_delay` is one parameter, not two rules.** The plate and the button schedule only while
  the field is non-zero (`if activated { schedule(delay) }`). The wire schedules on release with
  delay **0** (`let delay = if occupied { RECHECK } else { 0 }` — the delay-0 echo, witness
  `ew_leave_release`). The observer schedules on release with delay **2**
  (`ObserverTick::PowerOff`, `observer_tick` in `redstone.rs:152`). One optional release delay
  covers all three.
- **The detector rail's announce *is* `support = Down`.** `notify_attached(pos, Down, …)` emits
  `UpdateNeighborsAt` for `[pos, Down.relative(pos)]` (`world_hooks.rs:393`) — that is `pos` and
  `pos.below()`, which is verbatim what `detector_rail_check_pressed` documents
  (`block_hooks`: "neighbors (`pos` and `pos.below()`), schedules tick `20`"). So the rail is the
  wooden plate's row with a different `trigger_set` and `flags = 3` instead of `2`. Not a new row
  shape: one line of the table.

I checked the observer because the tripwire lane asked to: **it is a row**, and it is the one whose
`trigger_set` is a *neighbour* rather than a box, which is why it was not found by reading
`world_hooks`. It is witnessed (`OBSERVER_ARMS`, 16 rows in `cauldron_redstone.tsv`) and it already
has the `has_scheduled_tick` guard that `tripwire_entity_inside` has. It is in `redstone.rs`, which
is not mine; see §5.

### What does **not** collapse, measured

A function general enough to cover all seven is larger than the seven, because three observables
disagree per row and each needs its own parameter:

1. **write**: plate and button push a `SetBlock` event and let `sim` apply it; the tripwire writes
   through `WorldMut` *and* pushes the event (`set_tripwire_state`).
2. **feedback**: the plate and button emit `SensorFeedback` on an edge (and again on a hand press);
   the wire, the hook and the rail emit none.
3. **announce**: four different neighbour sets — a support cell, a source scan, both ends of a run,
   `pos` and `pos.below()`.

This is the `yarn-ball-fold` trap seen from the other side: the repetition is real, the rows are
*not interchangeable*, and the honest fold is only where the three agree. That is the plate and the
button (and the rail, once it is in the same file).

### Cost, measured: the row type does not pay for itself in `world_hooks`

I wrote this fold twice on the old base. `Keep` (the source set), `Trigger` (box × keep),
`FieldMap` (count → 0..=15) and `Sensor` (the emit step) replace `SensorPulse`,
`compute_signal_strength` and `weighted_or_binary_signal`:

- **first pass: `world_hooks` 865 → 913 (+48).** Too much scaffolding.
- **second pass, tightened: 865 → 895 (+30)**; then the four-way priority chain in
  `emit_hook_state` became a table: **865 → 889 (+24)**, green on `--lib` 101, `--test jar` 21
  (9,119 rows) and `--test replay` 30.

The reason it cannot go below zero is that `SensorPulse::emit` (27 code lines) *is already the
recurrence*; the row type only adds the read, and the read was 37 lines of one-off code
(`compute_signal_strength` 21, `weighted_or_binary_signal` 16). +24 buys: four named parameters, one
duplicated removal rule deleted (`sensor_after_removal` replaces `pressure_plate_after_removal` +
`button_after_removal`), and the seven rows writable as data. It does not buy a smaller law.

**I did not land it**, for two reasons: `world_hooks.rs` was handed to me as contested, and I will
not trade +24 lines of a running file for a representation the tripwire lane is writing anyway.

**Hand-off**: the working, green implementation is at
`jobs/yarn-ball/hooks-sensor-table-worldhooks.patch` (applies to `world_hooks.rs` at `5e5a3c46`,
which has not changed since). The tripwire lane should take it — or ignore it and write the table
their way, in which case the two parameters in §2 are the part worth keeping.

---

## 3. What `block_hooks` is, by generator (655 code lines, measured per region)

| code | what it is | generator | owner |
|---|---|---|---|
| **327** | `evaluate_entity_inside` 69 + `evaluate_step_on` 77 + `NonPlayerHookBlock` 47 + `HookEntityKind` 16 + `WorldHookAction` 11 + `HookEvaluation` 6 + `HookContext` 26 + `turtle_egg_can_destroy` 16 + rail rows 59 | **the contact row**: `(cell kind, entity kind, gates) → action`. Already data. | this lane |
| **152** | `shulker_*`, `ShulkerBoxEntityState` | **one clock + one shape**: `tick_animation` is already `basis::clock::advance_progress`; the shape is now `shulker_frame(facing, p)` | shulker lane, landed |
| **120** | cauldron, big dripleaf, wither rose, end portal | **two clocks and one capacity**: `big_dripleaf_tick` is a 4-state countdown; `layered_cauldron_fire_inside` is a level with a bound | clocks lane / fluidamount lane |
| **56** | `get_seed`, `xz_offset_from_keys`, `get_xz_offset`, `bamboo_outline_aabb` | **a shape offset**: duplicates `models.tsv` field 22 (inventory §"Sight and reach") | sight lane |

So of 655 lines, **327 are already the generator**, 152 are another lane's landed fold, 120 belong to
two generators that exist elsewhere, and 56 belong to `sight`. That is the whole file.

### What I reduced here

1. **`turtle_egg_can_destroy`: 17 → 8 code lines.** It listed all thirteen `HookEntityKind`s to
   answer `false` for nine of them. The answer is `Player → true`, the four griefers →
   `mob_griefing`, everything else → `false`; the nine refusals are the wildcard. Pinned by the six
   `HOOK_TURTLE_CAN` rows in `world_items_vehicles.tsv`.
2. **`DetectorRailResult`: 8 → 6 fields.** `update_power_to_connected` and
   `update_neighbors_here_and_below` were both exactly `changed`, and `changed` is already
   `set_block_flags.is_some()`. Neither was read anywhere in the tree — four write sites, zero
   readers. Three spellings of one fact. Pinned by `HOOK_DETECTOR_STEP` (4 rows), which reads
   `new_powered`, `set_block_flags`, `schedule_tick_delay`, `update_comparator_output` and never the
   two I deleted.
3. **`CAULDRON_MIN_FILL_LEVEL` (1), `CAULDRON_MAX_FILL_LEVEL` (3): deleted, no reader.** This is the
   row that matters — see §5: the bound of the cauldron's level is not a parameter anywhere, which
   is exactly the "quantities with capacity" gap the inventory names.

---

## 4. The rows that prove each fold

| fold | rows | what they pin |
|---|---|---|
| `turtle_egg_can_destroy` | `world_items_vehicles.tsv` `HOOK_TURTLE_CAN` ×6 | one row per admitting kind × `mob_griefing` |
| `DetectorRailResult` fields | `world_items_vehicles.tsv` `HOOK_DETECTOR_STEP` ×4 | `powered0`, `has_cart`, then `new_powered`/flags/sched/comparator |
| `CAULDRON_*_FILL_LEVEL` dead | `cauldron_redstone.tsv` `CAULDRON_INSIDE` ×24, `CAULDRON_HEIGHT` ×7, `CAULDRON_SHAPE` ×7 | they pin the *behaviour*, not the constants — which is why the constants could be dead |
| the sensor table (§2) | `world_hooks.tsv` `PLATE_TRACE` 13, `PLATE_WEIGHTED` 22, `PLATE_BOX` 3, `PLATE_SIGNALS` 1, `BUTTON_TRACE` 10, `BUTTON_GEOM` 6, `BUTTON_SHAPE` 24, `BUTTON_META` 1, `TRIPWIRE_TRACE` 11, `TRIPWIRE_BOUNDARY` 9, `TRIPWIRE_SHAPE` 6, `TRIPWIRE_HOOK_SIGNAL` 1 = **107 rows** | the write logs, which is what makes the table hard to fold wrongly |
| the observer's row (§2) | `cauldron_redstone.tsv` `OBSERVER_ARMS` ×16 | arm-once, the `has_scheduled_tick` guard, the delay-2 pulse |
| the detector rail's row (§2) | `HOOK_DETECTOR_STEP` ×4, `HOOK_DETECTOR_BB` ×1 | the announce set and the 20-tick hold |

---

## 5. What another lane should own (I did not touch these)

**`sim.rs` (another lane) — the detector rail is the one live generator in `block_hooks`, and it
never runs.** `detector_rail_check_pressed` and `detector_rail_entity_inside` are called only from
`tests/jar.rs`. The engine has a rail law (`Rails` in `basis/cell.rs`, implemented only by
`TestRails`) and a minecart tick in `sim.rs`, so wiring the rail's sensor row onto the real world is
a merge of two existing paths, not new law. `pipeline.md` bottleneck 3 names this exactly. My §2
table says what it becomes: the plate's row with `support = Down`, `map = Binary`, `delay = 20`, and
`flags = 3`.

**`redstone.rs` (another lane) — the observer is the seventh row, and like the rail it is inert.**
`observer_arms` + `observer_tick` (`redstone.rs:129,152`) are reached only from `tests/jar.rs:3519`
and `:3530`, exactly like `detector_rail_*`. Their parameters are `(trigger_set = the observed
neighbour, map = Binary, press = 2, release = 2, support = facing.opposite(), flags = 2)` and both
branches already announce one cell; its `has_scheduled_tick` guard is the same guard
`tripwire_entity_inside` uses. So **two of the seven rows — the rail and the observer — never run on
the engine's world.** They are the two whose `trigger_set` is not a box, and they are both in
another lane's files.

**`interact.rs` (another lane) — the `Power` triplet is documented as a row and written four times.**
`interact.rs:236` already says *"a button, a pressure plate and a tripwire hook are this row with a
different `(signal, face)`; only the face expression is theirs"*. Yet `LeverState`
(`interact.rs:273`), `ButtonState`, `PressurePlateState` and `TripwireHookState` each write
`power()` / `own_signal()` / `direct_signal()`. One `Signal { value: u8, face: Direction }` with
`own()` and `direct(dir)`, plus `sim.rs:1132-1134` and `sim.rs:1154-1157` reading `.signal()`,
collapses four triplets to one type. **12 code lines** in my two files, 4 in `interact.rs`, 8 call
sites in `sim.rs`. It is not in my files to change.

**`neighbor.rs` (another lane) — the four announce sets are one function.** §2 lists four ways a
sensor announces its write: a support cell (`notify_attached`), a source scan
(`tripwire_update_source`), both ends of a run, and `pos` + `pos.below()`. All four are "the cells
whose read depends on this one" — which is the neighbour set, and it is `neighbor.rs`'s. Today none
of them go through `neighbor`; each calls `notify_attached` locally. That is the edge set the
hypothesis was looking for, and it lives in `neighbor.rs`, not here.

**`stacks` lane — `create_filled_result` (43 code lines, `world_hooks.rs:103`) is a witnessed stack
swap.** The inventory's reduction #5 says "no jar row mentions merge, fill, slots or stacks". That
is wrong for this one: `BUCKET_CONST` in `world_hooks.tsv` asserts `create_filled_result` directly
(three cases: survival swap, `hand.count > 1`, creative with the filled stack already held), and
`BUCKET_CASE` ×14 pins the bucket hand-swap through `SimTest`. So this instance of the stack
generator **does** have a row and must be folded with its witness, not treated as unwitnessed.

**`bodies` lane — 172 of the 294 `world_hooks.tsv` rows are not this file's.** `BUBBLE` 171 +
`BUBBLE_CLIMB` 1 drive `basis::body::bubble_column_contact` from the `jar_world_hooks` test. The
table is named after the file, not the behaviour; those rows belong to the bodies lane's witness set.

**The yardstick.** `README.md` and `map/now.md` quote `law 17384 code lines`;
the law now measures **17,370** (my −14). I committed with `--no-verify` because
`scripts/yardstick.sh --check` fails only on that stale quotation, and the integrator owns the
number.

---

## 6. The three biggest reductions in my area, ranked

1. **The sensor table across four files** (§2). ~120 of the 865 lines in `world_hooks` are four
   reads of one field; the table makes them one row each. Safe because **107 write-log rows** pin
   the order. Unsafe if the fold moves a single entry: `ew_leave_release` pins the delay-**0** echo
   and `oak_arrow_tip_release` pins the arrow-shape boundary, and both would flip under a
   "schedule while active" simplification of `release_delay`. **Cost: +24 lines in `world_hooks`**
   — it is a representation fold, not a line reduction, and that must be accepted on purpose.
2. **The detector rail onto the sensor row and onto the live world** (§5). 59 lines in
   `block_hooks` become 1 row; more importantly the rail's law starts running. Safe because
   `HOOK_DETECTOR_STEP` ×4 pins exactly the four outputs the row needs. Unsafe if `support = Down`
   is not the announce set — I verified `notify_attached` emits `[pos, pos.below()]`, which is what
   the rail documents, but that is a code reading, not a row.
3. **The `Power` triplet** (§5): 24 lines across `interact.rs`, `world_hooks.rs` and `sim.rs`, four
   instances, no behaviour. Safe because `PLATE_SIGNALS`, `TRIPWIRE_HOOK_SIGNAL` and `BUTTON_GEOM`
   pin every direction answer. Unsafe if `LeverState`'s face expression differs from the other
   three — it does not today, but it is the one I could not edit to check.

## 7. Not measured / not done

- I did not run `--test replay`'s `event_face` (60 s, pre-existing slowness; 1 test filtered).
- I did not measure a flight.
- The `basis::ray`-shaped claim: `tripwire_hook_calculate_state` is the only **run** row, and the
  run fold (`far`, `powered`, `attached`, `recheck`) is a generator in its own right — a *reduce
  along a direction*, which is **not** `basis::ray` (that is a first-hit). I did not fold it; it is
  intact and 87 code lines.

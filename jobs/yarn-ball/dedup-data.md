# dedup-data: the law's polls, and the certificates they are missing

Recast after the owner's correction. A sensor does not sense and nothing is polled: at placement it
computes the future **crossings** of its output, enqueues each as a cause, and between crossings
nothing runs — the emptiness is a result. So a per-tick check is a **missing certificate**, and a
stored per-tick value is the same defect wearing data. Two questions per finding: *what cause
should have been scheduled at placement*, and *what edit breaks it*.

Audited at `eccd1e69` (w4/neighbor). Read-only on `engine/`. Every item: **D** = what it deletes,
**C** = the certificate it introduces and **what invalidates it**, **W** = the rows that judge it.

## 1. The missing certificates, ranked

### 1.1 An item at rest runs a whole tick that cannot change it — `items.rs:426-472`
Four polls in one function: `pickup_delay -= 1` (:428), the rest gait `(tick_count + id) % 4 == 0`
(:446, `REST_MOVE_MODULUS` :386), the merge cadence `tick_count % interval == 0` (:470),
`age += 1` (:472) with despawn at 6000. The body is at rest when `on_ground && h2 <= 1e-5`, so its
position cannot change; the law still steps it every tick and asks four questions.
**C**: on the transition into rest, compute and schedule the four crossings — pickup-eligible at
`t + pickup_delay`, the gait's next tick (`t ≡ -id mod 4`), merge at `t + interval`, despawn at
`t + 6000` — and run nothing between. **Invalidated by**: any move (leaving rest), a pickup
(inventory edit), a merge (two entities become one), a block edit under the body, and the player
changing the pickup delay. **D**: the four checks, the `tick_count` it needs its phase for, and
the `WorldTick` counters that report items ticked.
**W**: `world_items_vehicles.tsv` (item drop/pickup rows) and the `items` in-file tests; **no tsv
row names the rest gait or the merge cadence** — a fold here moves unpinned behaviour, so ship the
row with it.

### 1.2 Phase 4 of the world tick ticks every entity every tick — `sim.rs:2617-2621`
`tick_falling_blocks` / `tick_boats` / `tick_pearls` / `tick_living_and_crowd_push` /
`check_world_hooks` run unconditionally. Phases 1-2 are already certificate-shaped (`ticks.rs`
`LevelTicks`, `block_ticks`/`fluid_ticks` with `(triggerTick, priority, subtick)`); entities are not.
**C**: an entity's next cause is the minimum of its own crossings (rest gait, despawn, pickup, a
fluid surface, a scheduled push); the loop becomes "drain the due entity causes". **Invalidated by**:
the edits above plus a push from another entity and an input change.
**D**: the five unconditional loops and the `*_ticked` counters. **W**: `world_sim.tsv`,
`vehicles_wormholes.tsv`, `world_hooks.tsv`; crowd rows have **no tsv** (in-file only).

### 1.3 A boat scans ~40 cells every tick for a value it stores — `boat.rs:384-409`, used at `:443-452`
`check_in_water` walks the AABB's cells, accumulating `in_water` and `water_level` into
`BoatBody.water_level` (`:281`). Line `:446` writes `water_level = bb.max.y` and `:449` overwrites
it: a dead store. **C**: the boat's medium is a fact about the cells it overlays, so the crossings
are the ticks at which its box crosses a cell plane, re-derived on a fluid edit inside its box.
**Invalidated by**: the boat moving a cell in any axis, a fluid set/removed under it, a piston.
**D**: the per-tick 3-D scan, the stored `water_level`, and the dead store.
**W**: `vehicles_wormholes.tsv`, `boat` in-file tests.

### 1.4 The crowd index is rebuilt from the whole list every step — `entity_contact.rs:439`, `:641`
`step_crowd_push` calls `rebuild(entities)` per step: the index is a pure function of positions,
recomputed O(N) where each move invalidates exactly one bucket. **C**: one bucket edit per move and
per spawn/despawn. **Invalidated by**: a move across a section boundary, an add/remove, a size
change. **D**: the rebuild and its rehash paths (`:375-437`). **W**: the in-file
`spatial_crowd_index_is_bit_identical_to_mojang_section_order` pins the *order*, so the certificate
must reproduce it; **no tsv row**.

### 1.5 A plate counts every entity in the world every step — `world_hooks.rs:456-469`, `:493`
`compute_signal_strength` filters the whole `entities` slice against the plate's touch box; the
result is stored on the plate (`own_signal`, `:450`) and re-derived next step. The signal is a
function of `count`, and `count` changes only when one entity crosses one box.
**C**: per plate, the entities inside; per entity, the plates it can enter. **Invalidated by**: an
entity entering/leaving the box, spawn/despawn, a spectator or `ignoring_block_triggers` edit.
**D**: the per-step scan; keep `weighted_or_binary_signal` as the row it already is.
**W**: `world_hooks.tsv` (plate rows).

### 1.6 Five countdowns written as stored ticks plus a per-tick test
Each is one cause at a computed tick; each is already reset by an event that exists:
- `portal.rs:298` `portal_time += 1` (travel at 80) — **invalidated by** leaving the portal or a
  dimension change; **D** the counter; **W** `vehicles_wormholes.tsv`, `portal` rows.
- `projectiles.rs:276` `arrow.in_ground_time += 1` (despawn at 100) — **invalidated by** the arrow
  moving again (un-stick); **D** the counter; **W** `projectiles_redstone.tsv`.
- `piston.rs:744` `death_ticks += 1` — **invalidated by** the move finishing/being replaced;
  **D** the counter; **W** `world_sim.tsv` piston rows.
- `boat.rs:563` `out_of_control_ticks += 1.0f32`, tested at `:607 < 60.0` — a float clock;
  **invalidated by** regaining control; **D** the accumulator; **W** `vehicles_wormholes.tsv`.
- `elytra.rs:503` `i % 10 == 0`, `(i / 10) % 2 == 0` — a *phase* of `fall_fly_ticks`, not a poll,
  but read inside a per-tick loop; **D** the loop, keep the phase; **W** `player_elytra_damage.tsv`.

### 1.7 The fire burns on a modulo read of its own remaining ticks — `core.rs:66-70`
`fire % 20 == 0` is polled, then `fire - 1` is stored. **C**: ignition at `t` schedules a burn at
`t + 20`, re-armed per hit. **Invalidated by**: water, rain, a fire reset, entering lava (the `!in_lava`
term), death. **D**: the `% 20` test and the stored `remaining_fire_ticks` (it becomes the next
deadline). **W**: `world_hooks.tsv` fire rows.

### 1.8 Regeneration polls the world clock — `core.rs:955-963`
`tick % 20 == 0` (health/saturation) and `tick % 10 == 0` (food) inside the player's tick. **C**: one
scheduled `REGEN` cause at the next multiple of 10, carrying its phase. **Invalidated by**: difficulty
or `natural_regeneration` changing, a food/saturation/health edit, the player leaving. **D**: both
modulo tests and the call. **W**: **no tsv row** — in-file tests only.

### 1.9 Frost damage polls, and the thaw is a per-tick relaxation — `core.rs:964-970`
`tick_count % 40 == 0 && frozen >= 140`, and when not in powder snow `frozen = (frozen - 2).max(0)`
steps every tick. The decay is linear in elapsed ticks, so the next event is the tick it reaches 0.
**C**: on entering powder snow, the damage crossings `140 + 40k`; on leaving, the thaw tick
`t + frozen / 2`. **Invalidated by**: re-entering powder snow, `can_freeze` changing, feet losing
their block. **D**: the modulo test and the per-tick decay. **W**: **no tsv row**.

### 1.10 The previous tick's cell answers, stored — `core.rs:61`; fields in `state.rs`; `state_reads.rs:30`
`s.was_eye_in_water = s.eye_in_water` and `was_in_powder_snow` exist only because the tick begins by
copying them. Between crossings the value is constant, so it is derived at the crossing.
**C**: the eye's cell changing (a move across a fluid boundary or a fluid edit).
**Invalidated by**: that move or edit. **Edge of the rule**: these fields are in `StateField::ALL`
and `TICK_WRITES_FIRST`, so they are witnessed *as data* — `LAW_HASH`, `codec`/`state_schema`.
Deleting them is a schema version bump, not a refactor. **D** (with the bump): two fields, two
lines per tick, their `StateField` entries.

### 1.11 The medium is a bool, so each caller re-derives it — `basis/body.rs:73,90,103-129`; `items.rs:385,435`; `pearl.rs:112,237`
`Medium::Steady(bool)`/`in_water` cannot express lava, so `items::tick` re-decides the drag
(`Fluid::Water → ITEM.water_drag else LAVA_DRAG`) beside the body's own `inertia`/`drag`.
`PearlState.in_water` (`:112`) is **written nowhere in the law** (only `pearl.rs:338`, a test), so a
pearl runs air drag in water. **C**: the medium is a row (Empty / Water / Lava / Powder snow) read
from the cell, and the crossing is the body's box crossing a fluid surface. **Invalidated by**: a
move across the surface, a fluid edit. **D**: the bool, the `LAVA_DRAG` copy, one branch per caller.

### 1.12 The daylight detector is already right, and that is the proof — `redstone.rs:459-478`
`daylight::update_signal_strength(sky_brightness, sun_angle_deg, inverted)` is 20 code lines of pure
function, **no stored level, no per-tick check — and no caller at all**. The sensor does not exist
because its certificate does not: on placement, compute the next tick where
`round(sky_brightness * cos(0.2-blended angle))` changes and schedule it. **Invalidated by**: a block
edit that changes sky access above it, the dimension's time, the weather, `inverted` toggling.
**D**: nothing. **Adds**: the certificate. **W**: **no tsv row** — `daylight` appears in no table.

### 1.14 An effect's period is a modulo on its own countdown — `effects.rs:48-50`, stepped at `:168`
`period_fires(duration, amplifier, base)` asks `duration % interval == 0` once per tick, where
`interval = base >> (amplifier & 31)` is already an effect-kind row. The crossings are
`t + k*interval` up to the duration's end; **a stronger effect landing is the edit that re-derives
the interval**, and `COOLDOWN.cool(&mut self.duration)` (`:168`) is the countdown being polled.
**D**: the modulo and the decrement (the deadline carries them). **W**: **no tsv row** — `effect`
appears in no table.

### 1.13 Two stored phases with no deadline — `block_hooks.rs:362` (`DetectorRail.powered`), `:364` (`SculkSensor.phase_inactive`)
`detector_rail_check_pressed(:429)`/`detector_rail_entity_inside(:458)` re-decide the rail's power at
each entity-inside event, and `phase_inactive` is a bool where the sensor's cooldown has an end time.
**C**: a deadline (`active_until`) and, for the rail, a cart crossing its box. **Invalidated by**: a
cart entering/leaving, the cooldown expiring (a scheduled cause, not a flag). **D**: `phase_inactive`;
keep the rail's power as a projection of the carts over its box.

## 2. One fact, two computations (a defect even when they agree)

| # | copies | the single form | witness |
|---|---|---|---|
| 2.1 | `fluid.rs:114` (`from.amount as i8 - drop_off`, plus the `7` falling override) and `fluid.rs:141` (`max_neighbor_amount.saturating_sub(drop_off)`) | one relaxation `level' = clamp(max(causes) - decay, floor, bound)` with `drop_off` as the row's decay | `world_sim.tsv` fluid rows (`B_FLUID`) |
| 2.2 | the same form a third time: `neighbor.rs:365` wire `max(s, w-1).min(15)` — the same `-1` with a bound instead of a floor | one relaxation whose row carries `(decay, floor, bound)`: water 1, lava 2, wire 1/15 | `world_sim.tsv` `A_CASCADE`, `cauldron_redstone.tsv` |
| 2.3 | `fluid.rs:101` `legacy_level()` (`8 - min(8, amount) + 8*falling`) vs the level→amount direction | one bijection, one statement of the band | `world_sim.tsv` (legacy level tags) |
| 2.4 | `interact.rs:321`, `sim.rs:957-960`, `place.rs:283,298` — the door's other half | `DoorHalf::other()` / `other_pos()` beside `LeverState::connected_direction` (`interact.rs:258`) | `world_sim.tsv` `A_CASCADE`, `place` rows |
| 2.5 | `redstone.rs:461` daylight's `(0.5 - offset) / 0.5` grid sentinel vs `shapes.rs:295,315` `len().saturating_sub(1)` | one "last voxel" form | `shapes.tsv`, `rays.tsv` |
| 2.6 | `items.rs:515` `SLOT_CAP = 99` used once (`:599`) — the only 99 in the law; no second ceiling | keep, but it is a *row* of the item kind, not a global | `world_items_vehicles.tsv` |

## 3. What cannot be derived without moving a witness

- `StateField::ALL` / `TICK_WRITES_FIRST` (`state.rs`, `state_reads.rs`): the `was_*` and
  `phase_inactive` fields are part of the state wire and `LAW_HASH`, so deriving them on demand is a
  schema version change. That is the edge: the *behaviour* does not need the field, the *witness*
  does.
- `BoatBody.water_level` is read by `boat::tick(boat, water_level, …)` as a parameter, so it is a
  cached projection today; making it a crossing-supplied value is behaviour-neutral but changes
  the type at a public boundary.
- The rest gait `(tickCount + id) % 4` is *Mojang's own by-product*: it is a phase of the tick
  number, and the law cannot drop it — but it can be read as a phase at a crossing instead of
  tested per tick.

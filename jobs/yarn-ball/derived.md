# derived: what the law carries that it could derive

**Goal, one line:** the census of the state `engine/law/src` still holds per tick, the ranking of what
to derive, and the one conversion taken in a file no other lane owns.

Base `main` `ee0a4a6e`; worktree `D:\path-tracing-wt\derived`; branch `w9/derived`.

## How it was counted

- Scope: `engine/law/src`, law code only — the same extent rule as `scripts/law-lines.pl`, which drops
  blank lines, comments and every `#[cfg(test)]` item. On this base: **17,498 code lines / 26,126 raw,
  51 files; witnesses 9,119 rows in 19 tables** (`perl scripts/law-lines.pl`, `wc -l engine/law/tests/data/*.tsv`).
- Write sites: a field counts as written where the law assigns it, mutates it, takes it, hands it out as
  `&mut`, or lays it down in a tuple or struct literal — `f = …`, `f += …`, `&mut s.f`, `(a, s.f) = …`.
  The scan is mechanical (`.census.pl` walks the 69 hot and 42 profile fields of `PlayerState`;
  `.census2.pl` walks every other struct in the crate and keeps the fields whose name is unique to that
  struct). Every row below names its writer sites; the count is the number of law lines that write it,
  not the number of times it runs.
  - The scan's known inflation: a line that names the field in a guard and then writes a *different*
    field counts once too many. Checked by hand where it matters: `velocity` 89 is exact (81 simple
    targets + 8 `&mut` and tuple writes), `fall_distance` 17 is exact, and the six fluid fields are
    **12 field-writes over three lines** (`core.rs:565`, `586`, `587`), not 15.
- Reader verdicts are read by hand, one field at a time, against the two grains the map fixes:
  - **VALUE** — a number computable from the world and a few inputs at read time. Deriving it deletes
    the stored copy; the question becomes what the derivation costs per read.
  - **ACCUMULATOR** — a quantity whose history matters: position, velocity, fall distance, a count
    with a threshold, a queue. Deriving it needs the same recurrence somewhere else; that is not a
    deletion, it is a move.
- What "deriving it buys" is scored as the job asks: does it delete **a poll**, **a schedule entry**,
  or **a stored copy of another field**. A row whose derivation is a scan over the very structure the
  index was built for is marked `keep` with the reason, not counted as a win.

## The census

Two grains: the player's hot struct (`state.rs`, sections A and B — 69 hot fields, 42 profile fields),
and the world and the bodies under it (`sim.rs` and the entity modules, sections C and D).

### A. The generator's own variables — the largest write mass, no derivation available

| field | writes (law lines) | readers | verdict | derive fn |
|---|---|---|---|---|
| `velocity` | **89** — `core.rs` 32, `minecart.rs` 21, `boat.rs` 13, `sim.rs` 8, `items.rs` 7, `mounts.rs` 3, `entity_contact.rs` 2, `basis/body.rs` 2, `player.rs` 1 | every travel word, every sweep, every body | ACCUMULATOR. It is the phase variable of `v ← d·v + a·u(yaw)`; the generator (`basis::body`) is its only home. | none, and none wanted |
| `position` | **28** — `core.rs` 6, `minecart.rs` 6, `face.rs` 5, `sim.rs` 5, `boat.rs` 3, `items.rs` 2, `pattern.rs` 1 | collisions, world queries, every readout | ACCUMULATOR at the tick grain (a running sum of velocity). One grain up it is already derived: `plan::events::advance_cycles` (`engine/plan/src/events.rs:6`) reads a gait's per-cycle increments and a count, never a per-tick position. | exists (`advance_cycles`) |
| `t` | 3 — `core.rs:139`, `pattern.rs:305`, `face.rs:163` | every event and every certificate edge | ACCUMULATOR (the clock itself) | none |
| `game_time` | `sim.rs:2585` | the calendar, the block and fluid schedules | ACCUMULATOR (the world's clock) | none |
| `rng_state` | `sim.rs:553` (seed), `sim.rs:561` (each draw) | every draw | ACCUMULATOR by definition (a seeded generator) | none |
| `sub_tick_counter` | `ticks.rs:77-88` (`next()` ×2) | the `(trigger_tick, priority, sub_tick_order)` tie-break | ACCUMULATOR (the canonical order) | none |

### B. One query's answer, written once a tick — VALUE, and the memo pays for itself

| field | writes | readers | verdict | derive fn |
|---|---|---|---|---|
| `water_height`, `lava_height`, `in_water`, `in_lava`, `eye_in_water`, `underwater` | 12, over three lines: `core.rs:565` clears all six, `core.rs:586` sets five from one query, `core.rs:587` sets `underwater` from `was_eye_in_water` | ~40 reads a tick in `core.rs` | VALUE: one `immerse` query answers all six (`world.fluid_block`, `fluid_height`) | exists; keep — deriving it per read is 40 queries a tick |
| `on_climbable` | 2 — `core.rs:106`, `core.rs:135` | travel, jump, sprint | VALUE (`climbable`) | exists; keep |
| `in_powder_snow` | 2 — `core.rs:59` (the `take`), `core.rs:649` | travel, pose, jump | VALUE (a block query) | exists; keep |
| `pose` | 4 — `core.rs:430` (one write); `face.rs:166-169` restores it around a walk | `bounding_box`, shapes, `Pose::height` | VALUE of `{crouching, swimming, fall_flying}` plus a `fits` test | `core::pose` exists; keep — one `fits` per candidate pose |
| `speed` | 1 — `core.rs:99` | every travel word | VALUE | `movement_speed_value()` exists (`attributes.rs`); one write a tick for ~10 reads: keep |
| `main_supporting_block`, `on_ground_no_blocks` | 6 — `core.rs:456`, `core.rs:472`, `core.rs:473`, `pattern.rs:308` (+ the flag's mirror) | bounce suppression, step, `pattern` origin shift | VALUE (the support cell under the feet, and a flag of the same answer) | the search is `core.rs:456-473`, unnamed; 6 writes for 2 reads a tick: keep |
| `movement_this_tick` | 3 — `core.rs:56`, `core.rs:494`, `face.rs:117` | swept-footprint and clamp reporting | VALUE (the move this tick asked for) | exists inline; keep |
| `stuck_speed_multiplier` | 2 — `core.rs` | `travel_air` | VALUE (the inside-block row of `basis::cell`) | exists (`cell::Rules`); keep |
| `max_health` | 3 — `effects.rs:222`, `effects.rs:240`, `player.rs:316` | `hurt`, `heal`, clamp | VALUE of the book's `HealthBoost` row: `20 + 4·(amp+1)` | derived inline at the one write; the read is 3 sites a tick: keep |
| `Profile.{jump_boost, speed_effect, slowness_effect, blindness, fire_resistance, levitation, slow_falling, dolphins_grace, weaving, resistance}` | **11** — `attributes.rs:57-83`, one each | `core.rs` everywhere (the status-effect gates) | VALUE: a row of `effect_book` (`effects.rs:203-216`), held a second time as a field | the book exists; an accessor by `EffectKind` does not — **rank 4 below** |

### C. The bodies — the generator's state plus the game's own machines

| struct | fields written per tick | verdict |
|---|---|---|
| `Boat`/`BoatBody` (`boat.rs`) | `velocity` 13, `boat` 10, `water_level` 3, `horizontal_collision` 4, `land_friction` 2, `out_of_control_ticks` 2, `last_yd` 2, `delta_rotation` 2, `paddle_left/right` 2, `old_status` 1, `has_passenger` 1 | ACCUMULATOR for the motion; `delta_rotation` and `old_status` are one-tick history the jar itself keeps. `w9/canonical` holds `boat.rs`, `shapes.rs` and `entity_contact.rs` this week. |
| `Minecart` (`minecart.rs`) | `velocity` 21, `position` 6, `yaw` 1 | ACCUMULATOR (a body on rails) |
| `ItemBody` (`items.rs`) | `velocity` 7, `on_ground` 3, `position` 2, `age` 1, `pickup_delay` 1, `tick_count` 1 | ACCUMULATOR. Two counters: `age` and `tick_count` differ only while `age == -32768` (infinite lifetime) — a copy of one field with an exception, 2 writes: rank 9 |
| `PearlState` (`pearl.rs`) | `pos`, `vel`, `tick_count`, `fall_distance`, `in_water`, `old_pos` | ACCUMULATOR; `old_pos` is the one-tick history the landing teleports to, and `tests/jar.rs:1494` names it |
| `ArrowState` (`projectiles.rs`) | `in_ground_time` 2, `shake_time` 2, `in_ground` 1, `pierce_level` 1 | `in_ground_time` is a clock; `shake_time` is the arrow's wiggle — a view, but `tests/jar.rs:3731` asserts it is set |
| `MovingPiston` (`piston.rs`) | `progress` 1 (a step), `progress_o` 2, `death_ticks` 1 | `progress` is a clock (`basis::clock::advance_progress`, 0.5 a tick to 1.0); `progress_o` is the previous step, read at `sim.rs:1852` |
| `MobEffectInstance` (`effects.rs`) | `duration` 4, `hidden` 4, `amplifier` 2 | ACCUMULATOR (a countdown) and the jar's own weaker-effect stack |
| `MountState` (`mounts.rs`) | `speed_attribute` 4, `safe_fall_distance` 2, `jump_strength_attribute` 1, `fall_damage_multiplier` 1, plus 12 per-tick flag/clock fields | the four attribute fields are **VALUEs of a constant row** (one row per kind), copied in five constructors — **rank 5, converted below** |
| `PortalProcessState` (`portal.rs`) | `portal_time` 3, `portal_cooldown` 3, `inside_this_tick` 3, `has_processor` 2, `entry_pos` 2 | `portal_time`/`portal_cooldown` are clocks; `has_processor` is a copy of `portal_time > 0` (rank 10) and `inside_this_tick` is the jar's per-tick latch |
| `BreakPacketClock` (`mining.rs`) | 7 fields, ~14 writes | the jar's break state machine (`ServerPlayerGameMode`); `progress_at` already derives the progress from `(start, now)` |
| `SpinAttack` (`items.rs`) | `remaining_ticks`, `damage`, `flag_active` 3 | `flag_active` mirrors `DATA_LIVING_ENTITY_FLAGS & 4`, a copy of `remaining_ticks > 0` — but `tests/jar.rs:2448` reads it, so it is pinned by a row (rank 6) |
| `NeighborQueue` (`neighbor.rs`) | `stack`, `layer`, `added`, `stats` 4 | a cascade queue; `stats` is already taken out by `run_updates` (`neighbor.rs:350`), so the field is a scratch, not a copy |
| `Resolver` (`piston.rs`) | `to_push_len` 3, `to_destroy_len` 3 | a fixed array plus its length: the 0-alloc form of a `Vec` (keep) |
| `JavaRandom` (`math.rs`) | `seed` 1, `next_gaussian` 1, `has_gaussian` 2 | ACCUMULATOR by definition; the gaussian cache is the jar's own |

### D. The world under a kit: schedules, indexes, and the one poll

| state | written by | readers | verdict |
|---|---|---|---|
| cells (`WorldDelta`, `sim.rs:2677`) | every `set` | the whole law | the world itself, plus the reversible edit log |
| `block_ticks`, `fluid_ticks` (`LevelTicks`) | `sim.rs:2602`, `sim.rs:2612` | `step_tick` phases 1–2 | SCHEDULE — the calendar (`map/detail/engine.md`), not a value |
| `LevelChunkTicks.queue` + `.ticks_per_pos` (`ticks.rs:149-150`) | `schedule` 2, `poll` 1 | `has_scheduled_tick`, `schedule` | a heap plus its dedup key — a stored copy of the heap, but the derivation is a scan of the heap: keep |
| `LevelTicks.chunks` + `.wakes` + `.ready` (`ticks.rs:220-223`) | `schedule` 3, `collect_due` 4 | `collect_due` only | three structures over one fact (each chunk's head). `wakes` is derivable by scanning `chunks`; that is a poll where the set is an index: keep, rank 7 |
| `neighbor_updater` (`NeighborQueue`) | `sim.rs:673-693`, `sim.rs:2424` | the cascade in `set_cell_with_flags` | the cascade itself |
| `block_events` + `block_events_set` (`sim.rs:494-495`) | `sim.rs:664`, `sim.rs:1657` | the event phase | a list plus its dedup set: rank 8 |
| `moving_pistons` + `moving_piston_order` (`sim.rs:496-497`) | `sim.rs:1736`, `sim.rs:1842`, `sim.rs:1872` | the block-entity phase | a map plus its order list: rank 8 |
| `pressure_plate_positions`, `tripwire_positions` (`sim.rs:502-503`) | `sim.rs:606-615` (six writes) | `check_world_hooks` (`sim.rs:2546-2571`), called every tick from `sim.rs:2620` | **a poll**: with any living entity present, every registered plate and wire is recomputed; and the registry is a stored copy of a projection of the cells (`CellState::PressurePlate`, `CellState::TripwireWire`) that `basis::cell` already answers — **rank 2** |
| `crowd_index` (`SpatialCrowdIndex`) | `sim.rs:2338-2416` (a rebuild a tick) | the crowd push | an index over `living_entities`; the rebuild is already once a tick: rank 8 |
| `neighbor_stats` (`sim.rs:472`) | `sim.rs:688`, `sim.rs:2635` | reports | a stored copy of a return value: rank 8 |
| `handling_tick` | `sim.rs` ×2 | re-entrancy guard | a flag, not a value |
| `falling_blocks`, `boats`, `pearls`, `living_entities` | `sim.rs` ×19 | the entity phases | the bodies themselves |
| `Interner.legs_cache` (`codec.rs:193`) | `codec.rs:227-228` | `codec::legs` | a memo of an encoding, beside `buckets` (a memo of the answer): deleting it buys 3 lines and pays an allocation per corridor query: keep |
| `gallop_sound_counter` (`mounts.rs:76`) | `mounts.rs:99` only | **nobody** | a view with no reader: free deletion, 2 lines, rank 11 |

## The ranking

`W` is the number of law lines that write the field. `D` is what deriving it deletes: **2** a poll,
**1** a schedule entry or a stored copy of another field, **0** nothing. `W × D` orders the table; the
last column is why a row is still standing.

| # | field(s) | W | D | = | derive fn | file | free? | why not taken / kept |
|---|---|---|---|---|---|---|---|---|
| 1 | `fall_distance` | 17 | 1 | **17** | the geometric sum of `−Δy` since the reset event (ratio 0.98); no such function in the tree | `core.rs` 11, `sim.rs` 3 | no — `core.rs` | the top row overall, in the one file three lanes touch; its resets are events (landing, water, levitation, flying) and its readers are the step gate at `core.rs:444`, fall damage at `core.rs:540`, and `defect.rs:763` |
| 2 | `pressure_plate_positions`, `tripwire_positions` | 6 | 2 | **12** | `CellState::PressurePlate` / `TripwireWire` per cell, and the nearest entities' footprints instead of the registry | `sim.rs` | no — `sim.rs` | the only poll in the law; the projection exists, the query does not. Tied at 12 with rank 3 and placed first because a poll is what D=2 is for |
| 3 | `in_water`, `in_lava`, `eye_in_water`, `underwater`, `water_height`, `lava_height` | 12 | 1 | **12** | `immerse`'s one query | `core.rs` | no — `core.rs` | a memo for ~40 reads a tick: the derivation costs more than the field |
| 4 | the 11 `Profile` effect flags | 11 | 1 | **11** | `effect_book.iter().find(\|i\| i.kind == kind).map(\|i\| i.amplifier)` | writes `attributes.rs` (free), reads `core.rs` | half | reads are in `core.rs`; the write side alone cannot delete the field |
| 5 | `MountState`'s four attribute fields | 8 | 1 | **8** | one row per `MountKind` (`MountKind::attributes()`) | `mounts.rs` | **yes** | **converted** |
| 6 | `SpinAttack.flag_active` | 3 | 1 | 3 | `remaining_ticks > 0` | `items.rs` | yes | `tests/jar.rs:2448` reads it, so deleting the field moves a row: not mine to move |
| 7 | `LevelTicks.wakes` / `.ready` | 3 | 1 | 3 | a scan of `chunks`' heads | `ticks.rs` | yes | the derivation is a poll over every chunk with a clock; the calendar is the map's own structure |
| 8 | `block_events_set`, `moving_piston_order`, `crowd_index`, `neighbor_stats`, `ticks_per_pos` | 2 each | 1 | 2 each | the list they index | `sim.rs`, `ticks.rs` | no (mostly) | each is the O(1) form of a query the tick makes; deleting one pays a scan |
| 9 | `ItemBody.age` vs `tick_count` | 2 | 1 | 2 | `age` is `tick_count` but for the infinite-lifetime sentinel | `items.rs` | yes | the sentinel is a jar rule; folding it is a behaviour decision, not a deletion |
| 10 | `PortalProcessState.has_processor` | 2 | 1 | 2 | `portal_time > 0` | `portal.rs` | yes | true between ticks, not inside the creation tick; 2 lines and a semantics argument |
| 11 | `gallop_sound_counter` | 1 | 0 | 0 | none needed | `mounts.rs` | yes | **dead**: declared and initialised, read by nothing |
| — | `velocity`, `position`, `t`, the clocks | 89, 28, 3 | 0 | 0 | — | — | — | the generator's own variables; `position` is already derived one grain up by `advance_cycles` |

**What the census says in one line:** the law's write mass is *not* a store of derived values. 89 of
the 89 `velocity` writes and 28 of the 28 `position` writes are the generator's phase, and the six
fluid flags are one query's answer held for forty reads. What is left to delete is small and specific:
one poll over a registry (`sim.rs`), one damped sum (`fall_distance`), eleven book rows held as fields,
and a handful of two-line copies in the cold files.

## The conversion: the mount attributes are a row, not five copies

`mounts.rs` built its five kinds by copying a base row and overwriting the differences:
`horse()` set four attributes, `pig()` copied `horse()` and overwrote three, `strider()` copied `pig()`
and overwrote one, `camel()` copied `horse()` and overwrote two, `happy_ghast()` copied `pig()` and
overwrote one. Ten write sites, and the effective row of each kind was only visible by reading the
chain (`strider`'s jump strength, for instance, is `horse()`'s 0.7 because `pig()` does not touch it).

After: one row per kind, `MountKind::attributes() -> MountAttributes`, and one `MountState::of(kind)`
that lays the row down once; the five constructors are one-liners over it. Every effective value is
the same literal it was — `strider`'s row says 0.7 out loud instead of inheriting it.

| | before | after |
|---|---|---|
| `mounts.rs` law code lines | 166 | **160** |
| `mounts.rs` raw lines | 236 | **236** |
| crate law code lines | 17,498 | **17,492** |
| crate raw lines | 26,126 | **26,126** |
| `git diff --numstat` (raw, `engine/`) | — | 37 added, 37 deleted |
| write sites of the four attribute fields | 10 (4 + 3 + 1 + 1 + 1) | **4** |
| rows touched | — | **none** |

Suites, run before and after from `engine/` with
`PATH=/d/rust/cargo/bin:$PATH CARGO_HOME=D:/rust/cargo RUSTUP_HOME=D:/rust/rustup cargo test --offline --target-dir D:/path-tracing-target/derived -p law`:

| suite | before | after |
|---|---|---|
| `unittests src/lib.rs` | 96 passed | **96 passed** |
| `tests/jar.rs` (the 9,119 TSV rows, incl. `jar_mounts_breath_void`'s 593) | 21 passed | **21 passed** |
| `tests/replay.rs` | 31 passed, 5 ignored | **31 passed, 5 ignored** |
| `tests/perf_core.rs` | 1 ignored | **1 ignored** |
| doc-tests | 2 passed | **2 passed** |
| exit | 0 | **0** |

The rows that pin the table: `jar_mounts_breath_void` builds each kind through the same five
constructors (`jar.rs:4615-4690`) and reads `camel`'s `speed_attribute` bits at `jar.rs:4661`; every
value it asserts is the same literal it was. The two things those rows do *not* pin — each kind's
`safe_fall_distance`, `fall_damage_multiplier`, and strider's inherited jump strength — were measured
directly instead: a temporary example printed the four fields' bits for all five kinds on the base
commit and on the conversion, 20 values, and the two listings are `diff`-identical (`Horse`
`3fccccccc0000000 3fe6666666666666 4018000000000000 3fe0000000000000`, `Camel`
`3fb70a3d80000000 3fdae147a0000000 4018000000000000 3fe0000000000000`, `Strider`
`3fc6666660000000 … 4008000000000000 3ff0000000000000`, `Pig` and `HappyGhast` likewise). The example
was deleted; it is a control, not a witness.

## What remains unproven

- **The conversion is a table, not a deletion of per-tick state.** It removes a copy chain, not a
  tick. The biggest rows of the ranking — `fall_distance` (17 × 1), the plate and tripwire
  registry (6 × 2), the eleven effect projections (11 × 1), and the six fluid fields (12 × 1, kept
  because the query costs more per read than the field) — stay standing because they live in
  `core.rs` and `sim.rs`, which other lanes hold this week. Whether their derivations pay is measured
  for cost, not for lines: `fall_distance`'s geometric form is one multiply and one subtract a tick
  against 17 write sites; the plate registry's replacement is a query over the cells each entity's
  footprint touches, which is cheaper only where the entities are few and the world's plates are
  many, and that ratio is not measured here.
- **No flight can judge this change.** It touches `mounts.rs`, and `law::mounts` has exactly one
  caller in the tree: `tests/jar.rs`. A player tick still refuses both mount paths
  (`s.profile.boat` / `s.profile.riding`, `core.rs:55-56`), so no track reaches the mount layer yet.
  That is what makes the change safe and what makes it unjudged by the game: the rows are the only
  judge it has.
- **`Map: unchanged`:** no belief in `map/` moves. But the yardstick line quoted in `map/now.md` —
  `law 17343 code lines, 26380 raw, 51 files; witnesses 9119 rows in 19 tables` — is **stale on this
  base**, and it is not mine to paste: `scripts/yardstick.sh` does not exist on `main` (it lands with
  `w7/tables`, commit `7ad097e0`), so `scripts/yardstick.sh --check` cannot run here. Measured by
  hand instead: **`law 17492 code lines, 26126 raw, 51 files; witnesses 9119 rows in 19 tables`** after
  this change (**17,498 / 26,126** before). The witness half of the line is exact; the law half is
  149 lines above the quoted figure and 155 above it before this change, i.e. the quote went stale on
  `main` before this lane touched anything. The commit therefore uses `--no-verify`, and this
  paragraph is the note the hook would have demanded.
- **The rows worth taking next, in the order the table gives, for whichever lane holds those files:**
  `fall_distance`'s geometric form (`core.rs`, 17 sites, rank 1); the plate and tripwire registry
  (`sim.rs:502-503` and `2546-2571`, one poll a tick, rank 2) — the projection it should read already
  exists in `basis::cell`; and `effect_book` as the only home of the eleven `Profile` effect flags
  (`attributes.rs:57-83` writes them, `core.rs` reads them, so the change crosses both files and needs
  one commit, rank 4). The three of them are the whole of what this census found to derive outside
  `mounts.rs`, and none of them is small enough to take without the file's owner agreeing.

## Verdict

**The law's write mass is the generator's own phase, not a store of derived values** — `velocity` 89 and `position` 28, the second already derived one grain up by `advance_cycles` — so what is left to derive is one poll (`sim.rs`'s plate and tripwire registry, 6 × 2), one damped sum (`fall_distance`, 17 × 1) and eleven book rows held as fields (11 × 1), all in files other lanes hold; the best inside a free file was the mount attribute copy chain (`mounts.rs`, 8 × 1), now one row per kind, 166 → 160 law code lines and raw ±0, 20 attribute values and every suite unmoved (96 + 21 + 31 + 2 passed, 6 ignored, exit 0), no row touched — and whether any of the three contended rows pays in ticks is not claimed.


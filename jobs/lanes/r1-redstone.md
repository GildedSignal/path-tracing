# r1-redstone: every ported redstone component runs in the sim and is judged by nature

Lane goal: every redstone component the law has ported runs in the sim and is
judged by nature — note block, crafter, bell, lectern, lightning rod, detector
rail, observer, dispenser. One openable, one daylight. Data in code moved to
generated tables.

## Bought

**Scenarios** (7 new under `oracles/nature/scenarios/r1/`):

| Scenario | Verdict | First parting |
|---|---|---|
| `observer_pulse.txt` | PASS 18 lines | — (observer was already wired) |
| `lectern_page.txt` | PASS 94 lines | — (vacuous: `use_on` on a lectern returns `HandUse::Pass` in the law; nature's page turn needs a book interaction the law has no entry for) |
| `bell_lever.txt` | PASS 19 lines | — (was FAIL before wiring: nature `powered=true` at tick 2, law unchanged) |
| `note_block_lever.txt` | FAIL | level random parts at tick 2: law took 2 LCG steps fewer than nature (the note's sound draws are not modeled); the cell state write now matches |
| `crafter_lever.txt` | FAIL | cells part at tick 5: law clears `triggered=false` one tick before nature (same off-by-one as dispenser, pre-existing) |
| `dispenser_lever.txt` | FAIL | cells part at tick 5: law clears `triggered=false` one tick before nature (pre-existing, dispenser was already wired) |
| `detector_rail_cart.txt` | FAIL | cells part at tick 1: nature `powered=true`, law unchanged (the entity-inside hook for minecarts on detector rails has no world caller) |

Lightning rod: skipped — the law has no `lightning_bolt` body (`grep lightning
engine/law/src/bin/judge.rs` → no summon entry), so no scenario can strike a
rod. The module's signal reads are wired; the strike trigger is the entity
walk's lane.

**Wiring** (`engine/law/src/sim.rs`, `engine/law/src/block_hooks.rs`):

Six new `BlockTickKind` variants — `NoteBlock`, `Crafter`, `Bell`, `Lectern`,
`DetectorRail`, `LightningRod` — each with its `of()` decode, `Machine::kind()`
slot (14–19), `device_neighbor` arm, `run_device_tick`/`run_block_tick`
dispatch, and signal reads:

- **Note block, bell**: zero-delay `neighborChanged` writes (like the copper
  bulb) — `note::power_edge` and `bell::neighbor_changed` called from
  `device_neighbor`, the write lands in the tick that hears it.
- **Crafter**: the `TRIGGERED` edge at `CRAFTER`'s 4-tick delay (like the
  dispenser) — `device_neighbor` arms the turn, `scheduled::crafter` clears
  `TRIGGERED` when it lands.
- **Lectern, lightning rod**: `scheduled::lectern` / `scheduled::lightning_rod`
  clear `POWERED` when their queued tick lands; the triggers (page turn,
  lightning strike) are hand/entity causes, not neighbour causes.
- **Detector rail, lectern, lightning rod signal reads**: `own_signal` (15 on
  every face when powered) in `device_signal`; face-specific direct signals
  (UP for rail/lectern, FACING for rod) intercepted in `get_direct_signal`
  before `device_signal`.

**Folds**:

- **D7 openable**: `redstone::openable` deleted (8,549 B). Production uses
  `interact::openable_events` + `interact::use_without_item` + `place.rs`; the
  witness test rows (`the_openable_rows_are_the_jar`, ~129 lines) and the
  now-unused `f32_bits`/`lower` helpers go with it.
- **D8 daylight**: `redstone::daylight_schedule` + its `daylight_certificate`
  test deleted (~9,569 B). Production daylight is
  `sensors::daylight::level()` → `redstone::daylight::update_signal_strength()`.

Net: **-379 lines** across 4 files. Judge: **fell 0, rose 3** (bell_lever,
lectern_page, observer_pulse), PASS 550 (was 549). Tests: **809 passed, 0
failed**.

## What is left (seams, all named in the code)

1. **`certificate::daylight`** (certificate.rs:971-1076, ~4,055 B) — the second
   daylight scheduler, also test-only. Its deletion requires removing
   certificate.rs's entire test module (~255 lines) and
   `tests/certificate_witness.rs` (409 lines, entirely daylight). A follow-up.
2. **Note block sound draws** — `note_block_lever` parts on the level's random
   at tick 2: the note's sound takes 2 LCG steps the law does not model. Fix
   against `NoteBlock` bytecode (the jar extracts under
   `D:/path-tracing-target/r1-redstone/jar/`).
3. **Detector rail entity detection** — `detector_rail_cart` parts at tick 1:
   the `Hook::DetectorRail` arm in `evaluate_entity_inside` has no world caller
   for minecarts. The sensor row (`sensors::DETECTOR_RAIL`) states it has "no
   world caller yet" (sensors.rs:147). Wiring it means tracking detector rail
   positions (like `pressure_plate_positions`) and evaluating the hook from the
   cart tick.
4. **Crafter/dispenser scheduled-turn off-by-one** — both part at tick 5 (law)
   vs tick 6 (nature): the law clears `triggered` one tick early. Pre-existing
   (the dispenser was already wired); the `at T` op runs at `game_time T-1` in
   the judge's loop while nature's `scheduleTick` reads `gameTime T`. Affects
   every scheduled device whose trigger is an `at T` edit; the repeater/lamp
   scenarios pass because their triggers land differently.
5. **T1-T3 data in code** — `note::VOICES`, `crafter::FRONTS`,
   `neighbor::SUPPORTS_VEGETATION` still read as literals. The names are in
   `states.tsv` (lines 110, 1185); the Voice classification and Direction
   mapping are jar enum data not in any generated table. T3 needs a new tag
   table under `engine/world/data/`.
6. **`axis()` helper in `redstone_parts_witness.rs`** — now unused after the
   openable test deletion (warning, not error); remove with the `Axis` import.

## Notes for the next lane

- The dispenser/crafter off-by-one (seam 4) is the highest-value fix: it
  affects every scheduled device triggered by an `at T` edit, and the fix is
  one line in the judge's tick loop (run `at T` ops after `step_tick`'s
  increment, not before).
- The detector rail entity detection (seam 3) follows the pressure plate
  pattern: track positions on block write, evaluate the hook from the entity
  tick. The `detector_rail_check_pressed` machinery already exists in
  `block_hooks.rs`.

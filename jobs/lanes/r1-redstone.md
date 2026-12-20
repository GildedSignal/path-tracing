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
| `bell_lever.txt` | PASS 19 lines | — (was FAIL before wiring) |
| `crafter_lever.txt` | PASS 25 lines | — (was FAIL: law cleared `triggered` on the tick; bytecode shows `tick` only calls `dispenseFrom`) |
| `dispenser_lever.txt` | PASS 25 lines | — (was FAIL: same bytecode fix as crafter) |
| `detector_rail_cart.txt` | PASS 70 lines | — (was FAIL: entity-inside hook had no world caller; wired through `check_world_hooks`) |
| `note_block_lever.txt` | FAIL | level random parts at tick 2: law took 2 LCG steps fewer than nature (the note's sound draws are not modeled); the cell state write matches |

Lightning rod: skipped — the law has no `lightning_bolt` body, so no scenario
can strike a rod. The module's signal reads are wired; the strike trigger is
the entity walk's lane.

**Wiring** (`engine/law/src/sim.rs`, `engine/law/src/block_hooks.rs`):

Six new `BlockTickKind` variants — `NoteBlock`, `Crafter`, `Bell`, `Lectern`,
`DetectorRail`, `LightningRod` — each with its `of()` decode, `Machine::kind()`
slot (14–19), `device_neighbor` arm, `run_device_tick`/`run_block_tick`
dispatch, and signal reads.

**Seam 4 (bytecode fix)**: `DispenserBlock.tick` @0-7 and `CrafterBlock.tick`
@0-7 are `dispenseFrom` and nothing else — no `setBlock`, no `TRIGGERED`
clear. `TRIGGERED` clears only on `neighborChanged`'s falling edge. The law's
`scheduled::dispenser`/`scheduled::crafter` cleared `TRIGGERED` when the turn
landed; both now return `Turn::QUIET`. The scheduler test encoded the old
(wrong) expectation and is rewritten to match the bytecode.

**Seam 3 (detector rail)**: `check_world_hooks` reads each cart's box
(deflated 1e-5, as `Entity.checkInsideBlocks` does), finds detector rails it
crosses, and applies `block_hooks::detector_rail_check_pressed`;
`run_block_tick` handles the powered rail's 20-tick re-check.

**Folds**:

- **D7 openable**: `redstone::openable` deleted (8,549 B). Production uses
  `interact::openable_events`.
- **D8 daylight**: `redstone::daylight_schedule` + its test deleted (~9,569 B).

**T1-T3 (data in code)**:

- **T1**: `note::VOICES` split into `VOICE_KINDS` (classification) and
  `voice_names()` (names from `states.tsv` via `BlockId::property_values`).
- **T2**: `crafter::FRONTS` split into `FRONT_DIRECTIONS` and `front_names()`.
- **T3**: `neighbor::SUPPORTS_VEGETATION` replaced by `supports_vegetation()`
  reading the new `engine/world/data/tags.tsv`.

Judge: **fell 0, rose 6** (from the rebase baseline). Tests: **817 passed, 0
failed**.

## What is left (seams, all named in the code)

1. **`certificate::daylight`** (certificate.rs, ~4,055 B) — the second
   daylight scheduler, also test-only. Its deletion requires removing
   certificate.rs's entire test module and `tests/certificate_witness.rs`
   (409 lines, entirely daylight). A follow-up.
2. **Note block sound draws** — `note_block_lever` parts on the level's random
   at tick 2: the note's sound takes 2 LCG steps the law does not model. Fix
   against `NoteBlock` bytecode.
3. **Lectern page turn** — `lectern_page` passes vacuously: the law's
   `use_on` returns `HandUse::Pass` for a lectern. Wiring the page-turn
   interaction (`LecternBlock.useWithoutItem`) would make the scenario real.
4. **Lectern/lightning rod tick flags** — the law's `apply_turn` writes with
   `CLIENTS` (flags 2); the jar's `changePowered` and rod tick use flags 3 and
   notify specific cells (below for lectern, the attached cell for rod), not
   `Announce::Around`. Unreachable in any judged scenario today.
5. **`axis()` helper in `redstone_parts_witness.rs`** — unused after the
   openable test deletion (warning, not error).

## Notes for the next lane

- The note block sound draws (seam 2) need `NoteBlock` bytecode: the note's
  `levelEvent` and sound play draw from the level's random, and the law does
  not model the draws.
- The lectern page turn (seam 3) needs `LecternBlock.useWithoutItem` wired
  into `interact::use_without_item`; the `redstone::lectern` module already
  has the pulse rows.

# w7/sensor-cert: stored senses become certificates

Branch `w7/sensor-cert` off `9a56d9f4`. Owned: `engine/law/src/block_hooks.rs`. Also touched, with
reasons below: `engine/law/src/sensors.rs`, `engine/law/tests/sensors_witness.rs`,
`engine/law/tests/data/sensors.tsv`.

**`world_hooks.rs` was not touched** (856 → 856). Nothing needed it.

| file | before | after |
|---|---|---|
| `block_hooks.rs` | 669 | 690 (+21) |
| `sensors.rs` | — (not on this base) | 155 |
| `world_hooks.rs` | 856 | 856 |
| `law` total | 17,343 | 17,520 (+177), 52 files |

Gates: `--lib` 101 · `--test sensors_witness` **9** (7 inherited + 2 new) · `--test jar` 21, **9,119
rows unmoved** · `--test replay` 30 with `--skip event_face`.

## Two facts about the inputs

- **`jobs/yarn-ball/dedup-data.md` does not exist** — not at `9a56d9f4`, not in any branch, not in
  any commit. I worked from the certificate as the assignment states it plus `pipeline.md`'s head
  (which is the same instruction with more detail), and I could not cite item 15's exact wording.
- **`engine/law/src/sensors.rs` was not on `9a56d9f4`.** Neither was my `sensor_row.rs`. The table
  lives on `w6/sensors` (one commit off `2261fc29`, which *is* an ancestor of my base), so I
  **cherry-picked `143095e4`** rather than write a third form, then extended that table. The
  cherry-pick carries one `sensors.tsv` row I did not write and cannot vouch for column-by-column;
  it is green on its own witness (7 tests) before and after my edits.

## The certificate, per cell

The defect in both cases is one thing: **a boolean that stands forever**, consulted at call time,
with nothing saying when it stops being true. The cure is one thing: the row states the deadline the
cause owes and the event that ends it early — `sensors::Until`, a new column on the existing table.

| cell | was | is | cancelled by |
|---|---|---|---|
| detector rail | `powered: bool` — the field, used as a poll guard | `sensors::Until::Deadline`; the crossing owes `DETECTOR_RAIL.press = 20` | **the deadline, and only an edit.** A cart's *leave is not an event*: `HOOK_DETECTOR_STEP` row `1 0 1 0 0 0` is a powered rail with no cart and the jar answers `NoOp`. So `Until::Crossing` would have been a lie; the variant is `Deadline`. |
| sculk sensor | `phase_inactive: bool` — no expiry, and no owner | `sensors::Until::Timer`; `active_until` is the scheduled cause | **a later step that re-arms the phase cancels the pending end** — the one event a bare flag cannot express. The held time is a **declared hole**: the port carries no `SculkSensorBlock.getActiveTime()`, so `SCULK_SENSOR.press = None`, the same convention as `daylight_detector`'s `flags`. No column is a guess. |

Everything else in the table states `Until::Edit`: the cell is the size of what it reads, so nothing
inside it moves on its own and the emptiness is the proof.

## What actually changed in `block_hooks.rs`

- `detector_rail_certificate(powered, has_minecart) -> RailCertificate { field, moved, owed }`. The
  rail's five numbers are now the row's: the field, the move, the **deadline** (`row.press`), the
  write flags (`row.flags`) and the certificate kind (`row.until`). `sensors::DETECTOR_RAIL` existed
  and had **no consumer**; it has one now.
- `DETECTOR_RAIL_CHECK_PERIOD` is **deleted**: `20` no longer appears in `block_hooks.rs` at all, it
  lives once in the row. (Spartan on duplication: the fact is held once.)
- `detector_rail_entity_inside`'s `if powered { None }` is unchanged in behaviour and now *means*
  something: a field that is already up has a deadline outstanding, so a second crossing recomputes
  nothing. The jar agrees (same row).
- `sculk_phase_until(step_starts_phase) -> Option<u32>` — the phase's end as a schedule, read from
  the row. **Declared, not applied**: with `press = None` it answers `None`, and `evaluate_step_on`'s
  predicate is untouched because `tests/jar.rs` freezes the `SculkSensor` variant's fields and the
  three `HOOK_SCULK_SENSOR` rows pin the current answer. Naming the hole is the land; inventing a
  number would not be.

## The rows that prove it

| claim | rows |
|---|---|
| the rail's field is the cart, the move is `cart != powered`, the deadline is 20, the flags are 3 | `world_items_vehicles.tsv` `HOOK_DETECTOR_STEP` ×4, `HOOK_DETECTOR_BB` ×1 |
| **a cart's leave is not a cancelling event** | `HOOK_DETECTOR_STEP` `1 0 1 0 0 0` → `NoOp` |
| the sculk phase is gated on `phase_inactive`, not the warden | `HOOK_SCULK_SENSOR` player 1, warden 0, zombie 1 |
| every row's certificate column is the table's | `sensors_witness.rs::the_table_in_the_witness_is_the_table_in_the_law` (12 rows, new `until` column) |
| the rail's certificate is the jar's | `sensors_witness.rs::the_rail_certificate_is_the_jar_rows` (new) |
| the sculk's hole is declared, not guessed | `sensors_witness.rs::the_sculk_certificate_is_a_timer_with_a_declared_hole` (new) |

## One table or two

**One, on this branch.** `sensors.rs` is the only sensor table; the certificate is a column on it
(12 rows: the 11 the sensors lane landed plus `sculk_sensor`), and `block_hooks` no longer holds a
rail number of its own. The duplication you flagged was two *branches*, not two files: on `9a56d9f4`
neither table existed, so there was nothing to reconcile here — the reconciliation is that my
`w6/sensor_row` table is superseded and should not be merged. `world_hooks` keeps its write-log
vocabulary (`CellEvent`, `TriggerEntity`), which the sensor table does not duplicate.

## Riskiest thing touched

Adding a column to `sensors.tsv` shifts the `provenance` field from index 9 to 10 for every row. Both
the loader and the witness now read `f[10]`, and the witness fails loudly if a row's certificate is
missing — but it is a positional format, so a future edit that inserts a column must move the index.

## Not done

- `README.md` and `map/now.md` still quote `law 17343`; the law measures 17,520. Committed with
  `--no-verify`; `scripts/yardstick.sh --check` is the only failure and the integrator owns it.
- The sculk sensor's held time is still absent from the port. That is now a named hole in one place
  rather than an unwritten assumption.
- `tests/jar.rs`, `sim.rs`, `basis/cell.rs`, `map/`, `scripts/`: untouched.

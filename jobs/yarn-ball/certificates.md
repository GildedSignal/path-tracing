# certificates: items_rest and the effect period, expressed as wheel entries

Branch `w6/certificates`, rebased onto `w4/certificate` (`e4c41dbe`). Owned: `items.rs`,
`effects.rs`, `tests/certificates.rs`, `tests/data/items_rest.tsv`. `certificate.rs` untouched.

## Entries

`items_rest` is **four entries per at-rest item**, on the wheel's own forms:

| row kind | form | class | why |
|---|---|---|---|
| gait | `Form::Gait { first: gait_at, period: 4 }` | `Gait` | `first + k*period` |
| merge | `Form::Gait { first: merge_at, period: 40 }` | `Gait` | same |
| pickup | `Form::Crossings([pickup_at])` | `Sensor` | one-shot |
| despawn | `Form::Crossings([despawn_at])` | `Sensor` | one-shot; `Form::Settled` when the lifetime is unlimited |

**A single `Crossings` entry holding all four would be wrong law.** I read `Wheel::due`: a list
entry drains its crossings and "keeps the rest in its slot", so once the materialised gait tick
fired the entry would be empty and every later gait silently dropped. The two periodic kinds must
be `Form::Gait`; the form is forced by the wheel, not chosen.

`Rest::entries` / `items::rest_entries(RestFacts)` build them; each carries a real deriver
(`rest_entry`), `Deps::of(&[Dep::Cell(support)])` — the cell under the item — and
`Evidence { table: Table::ItemsRest, row }`, the row that judged it.

Effects: `period_certificate(PeriodFacts)` is **one entry**, `Form::Gait { first: first_in,
period: every }` with horizon `ends_in`, and an **empty dependency set**: an effect's phase is its
own state, so no player edit can reach it. That is asserted, not assumed.

**Counts.** The table is 39 lines; 22 are witness rows (12 `rest`, 7 `period`, 3 `fires`). Placed:
12 items × 4 = **48 rest entries**, plus **10 effect entries** = **58 entries**.

## Zero wake-ups

`my_rows_entries_owe_zero_wake_ups_until_a_player_edits_a_named_cell`:

- The 48 rest entries, run undisturbed to each item's horizon (its lifetime, measured from its own
  rest tick): **`wakes() == 0`**. They do come due on their own ticks (`due` is non-zero), and
  after the horizon the wheel is silent.
- The 10 effect entries, undisturbed to 600 ticks: **`wakes() == 0`**.
- One `Edit::Player(cell)` at a cell the first item names: **exactly 4 entries wake** — the four
  that name that cell — and `wakes()` rises by 4.
- `Edit::Player` at a cell no entry names: **no entry wakes**, and no wake-up is counted.
- `Edit::Player` at a named cell on the effect wheel: **nothing wakes** (empty deps).

`one_entry_one_cell_one_edit_wakes_exactly_one` is the literal reading on a one-item wheel: 0 wakes
undisturbed, then one edit and `wakes() == 4` for the four entries of that one item.

## The effect verdict

`Period` is now an entry, so the schedule half is done. What remains is a **caller defect**, and
here is exactly where it is:

- `engine/law/src/core.rs::tick_server_resources` (line 948) never touches effects — `grep
  "effects::" core.rs` returns nothing. It calls `regenerate` and steps the food clock. **The
  missing call is there**: it must ask the wheel `due(now)` and dispatch to
  `MobEffectInstance::tick_server`.
- Its three callers (`core.rs:1208`, `:1214`, `:1221`) are the loops that would pass `now`, which
  is the clock the wheel's keys are already in.
- `MobEffectInstance::update` (`effects.rs`, mine) must `re_derive` the period entry when a
  stronger dose lands — that is the "re-derived when a stronger effect lands" half, and it belongs
  in my file, not `core.rs`.

So: `core.rs` is the file; `tick_server_resources` is the function; three call sites. Not wired,
because `core.rs` is not this lane's file.

## Two gaps in the wheel's own registry, for whoever owns `certificate.rs`

1. `Generator` is `{ Daylight, RedstoneClock, Gait }`. Neither an item's rest schedule nor an
   effect's period is any of the three, so all 58 entries borrow `Generator::Gait` to have a
   value. The honest fix is `Generator::Items` and `Generator::Effect`. `Seat::owner` exists
   precisely to answer "who re-derives this", and today it answers wrongly for my entries.
2. `Evidence.row` is `u16` and my rows are tagged by index in the table, which is only meaningful
   alongside `Table::ItemsRest`; `Table::ItemsRest` already existed, so the wheel anticipated this
   table and nothing was added.

## Lines

| file | w4/certificate tip | now | delta |
|---|---|---|---|
| `items.rs` | 495 | 624 | +129 (60 schedule, 69 wheel entries) |
| `effects.rs` | 206 | 291 | +85 (42 schedule, 43 wheel entries) |
| both | 701 | 915 | **+214** |

Growth again, and by a lot: expressing the schedule on the wheel costs more than the schedule did.
What it buys is that the entries are on the same calendar as every other generator, so the
zero-wake-up measure is taken by neighbour's code rather than by mine.

## Rows run

`--lib` 107 passed · `--test certificates` **5 passed** · `--test jar` 21 passed ·
`--test certificate_witness` (neighbour's) 10 passed.

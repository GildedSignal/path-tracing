# The four redstone parts the port did not carry

**Owned files:** `engine/law/src/redstone.rs`, `engine/law/src/basis/body.rs`, and the new
`engine/law/tests/data/redstone_parts.tsv` + `engine/law/tests/redstone_parts_witness.rs`.
**Branch** `w12/redstone-parts` from `6635be7a`.

## What was missing, and where each fact went

The comparator, the repeater, the note block and the crafter. Checking what the port already had
first, most of the comparator was there — `calculate_output_signal`, `should_turn_on`,
`input_signal` (the behind and far reads), the container fill, `COMPARATOR`'s delay and priority —
and the repeater had its delay, its neighbour schedule and its landing. What was *not* there, and
what each of the four now is:

| fact | generator | where |
|---|---|---|
| `compare / subtract`, the analog read in front, `COMPARATOR`'s row | already a row | untouched |
| what a cell answers a control-input query (five branches) | `cell` | `Control`, `control_input` |
| the two cells a diode reads at its sides, and the greater of them | `cell` | `diode::{sides, alternate}` |
| a diode's answer on its `FACING` face; its direct signal is its own | `cell` | `diode::{get_signal, get_direct_signal}` |
| the read in front of a repeater, including a wire's own `POWER` | `cell` | `diode::input_signal` |
| a repeater's lock: diodes only, from either side, any reading | `cell` | `diode::locked` |
| the `LOCKED` property: a lateral shape update, server side, and nothing else | `cell` | `diode::lock_write` |
| the setting a use cycles, `1..4` | `cell` | `diode::delay_cycle` |
| a repeater's own `15` | `cell` | `diode::repeater_own_signal` |
| a comparator carries a **level** on its block entity, gated by `POWERED` | `cell` | `comparator::output_signal` |
| the comparator's queue entry, keyed on the level and not on the bit | `clock` | `comparator::neighbor_schedule` |
| the landing: the level carried, the `POWERED` write, the notify (and the `SUBTRACT` quirk) | `cell` + `clock` | `comparator::Refresh`, `comparator::refresh` |
| the mode a use cycles | `cell` | `comparator::cycle_mode` |
| 27 instruments, three voices, and only a base voice is tunable | `cell` | `note::VOICES`, `note::{voice, works_above, tunable, custom_sound}` |
| the instrument a cell above or below gives, with the `HARP` fallback | `cell` | `note::instrument` |
| the pitch of each of the 25 notes | `cell` | `note::pitch` |
| the `POWERED` edge, the note on the rising one | `clock` (`owes`) | `note::power_edge` |
| the note a use cycles | `cell` | `note::cycle` |
| the crafter's arm at `4` ticks | `clock` (`owes`) | `CRAFTER`, `crafter::edge` |
| the six-tick hold a craft is shown for | `clock` (cooldown onto a pin) | `crafter::HOLD`, `crafter::hold` |
| what one queued tick does (and the two-property disarm) | `cell` | `crafter::{craft, Craft}` |
| where and how fast the result leaves, and which face is the front | `body` + `cell` | `crafter::{eject, front, FRONTS}` |
| the crafter's analog read: a count of filled-or-disabled seats | `cell` | `crafter::analog` |

No seventh mechanism was built and none was needed. The one row that is not `clock`, `cell`,
`ray` or `contact` is the crafter's throw, which is `body` — one of the six, and the same
`RandomSource.triangle` the projectile launches already read. That form was spelled once in
`body::spread`; it is now `body::triangle` with `spread` reading it, so the crafter's eject and a
bow's spread cannot drift (bit-identical: `body::spread`'s arithmetic is unchanged).

## The table

`engine/law/tests/data/redstone_parts.tsv`, 196 rows in 22 kinds, walked with
`tests/support/walk.rs` (`Table::kinds`), judged by `tests/redstone_parts_witness.rs` (5 tests).
Every row's last column is a `javap -p -c` citation, `Class.method@offsets`; the witness fails a row
whose citation is not that shape, so no row can arrive unsourced. The header names the commit that
took the rows (`@1c9e240c`), the form `tests/provenance.rs` reads; the jar itself is named in the
comment block below it by the sha256 `versions.list` declares for the inner jar
(`183c0499c5f8…`), which `sha256sum` reproduces.

The jar's numbers in the rows: the 25 pitch floats are `(float) Math.pow(2.0, (note-12)/12.0)`
evaluated by the JDK on this machine; the 18 eject rows are that jar's own `spawnItem` arithmetic on
the same draws. Both were produced by running the bytecode's expressions, then pinned as bits.

`(2.0f64).powf((note - 12) as f64 / 12.0) as f32` reproduces all 25 Java values exactly (checked
bit for bit before the row was written). It is not *proved* correctly rounded — sound is out of
scope, so a pitch is a state a bot sets and a witness reads, never a number that moves T. If a libm
ever moves it, the row fails loudly, which is what the row is for.

## Refusals, named

1. **The crafter's recipe set is not a row.** Which grid makes what is the game's recipe data
   (`RecipeManager`, `data/minecraft/recipe/*.json`), not one of the six generators. The rows cover
   the trigger, the hold, the craft's writes and the throw; `CrafterBlock.getPotentialResults` is
   named here as the gap it is, for the lane that wants recipe rows (they would be a table like
   `cooking.tsv`, not a kernel).
2. **The push into a faced container is not re-expressed.** `dispenseItem` first offers the item to
   `HopperBlockEntity.getContainerAt(pos.relative(front))`; that is `containers::hand_over`, already
   a row and already witnessed. The eject rows are the fallback geometry, which is the crafter's own.
3. **`tests/provenance.rs` is red at this base, and not because of this lane.** Three of its tests
   panicked before my table was written and still do, on `crowd.tsv`'s first line (`# Entity.push…`,
   not `# source: …`). Five tables on this base carry no machine-readable header — `crowd.tsv`,
   `daylight.tsv`, `frost.tsv`, `judge.tsv`, `regen.tsv` — and none of them exists on `main`, so an
   unmerged lane left them. I did not touch them: their source kinds are that lane's to decide. What
   I did do is carry my table's weight in the count that test asserts: `87` tables with a header →
   `88`, and `jar` `27` → `28`, both in `provenance.rs`'s own commit line, so the count rises with
   the table instead of leaving a landmine under the lane that adds the five headers (which will
   raise it to `93` in total).
4. **`map/` and `scripts/yardstick*` untouched**, per the lane's rules; the floor moved because the
   rows moved.

## Measured

- Rows: **196 new**, in 22 kinds, in one new table. `scripts/witnesses.floor` **11,683 → 11,879**
  (rows may only go up; `tests/row_walk.rs`'s `every_table_walks_and_holds_the_witness_floor` reads
  the floor file, and passed at 11,879 against 93 files).
- Existing witness rows: **0 changed** (`git status` shows no `.tsv` of the 92 but the new one).
- Lines, `perl scripts/law-lines.pl`: `redstone.rs` 389 → 680 code (+291), raw 690 → 1199;
  `basis/body.rs` 164 → 172 code (+8), raw 250 → 262; the new witness 383 lines; the new table 196
  rows over 280 lines.
- Suites, `cargo test -p law --no-fail-fast` (38 targets, doc-tests included): **37 ok**, 1 red
  (`provenance`, above).
  Green includes `jar` 52, `replay` 31/31 (183 s), `sensors_witness` 12, `row_walk` 6,
  `clock_wheel_witness` 7, `containers_witness`, `certificates`, `ties`, `redstone_parts_witness` 5.
- Net lines against `6635be7a`, `git diff --numstat`:

```
engine/law/src/basis/body.rs                   +13   -1   net +12
engine/law/src/redstone.rs                     +515  -6   net +509
engine/law/tests/data/redstone_parts.tsv       +280  -0   net +280
engine/law/tests/provenance.rs                 +4    -2   net +2
engine/law/tests/redstone_parts_witness.rs     +473  -0   net +473
jobs/yarn-ball/redstone-parts.md               this report, not a measured line
scripts/witnesses.floor                        +1    -1   net 0
```

  The law's *code* line, which is what the yardstick counts, moves +299 (20856 → 21155) and the
  tests +383; the crate's counted total 40346 → 41028.
- `bash scripts/yardstick.sh`:

```
law 41028 lines with the tests (21155 code, 19873 test), 111 files; judged 3563 of 25064 (14.2%); witnesses 11879 rows in 92 tables, floor 11879, 67 count-protected
```

  against `6635be7a`'s `law 40346 lines with the tests (20856 code, 19490 test), 110 files; judged
  3499 of 24765 (14.1%); witnesses 11683 rows in 91 tables, floor 11683, 67 count-protected` — the
  judged count rises with the new rows because the new witness names the rules it judges.

## Riskiest thing touched

`body::spread` — a function every projectile row reads. It is now `body::triangle` applied three
times, with the identical expression (`center + spread * (d0 - d1)`, `center` `0.0`), so the bits
are the same by construction, and `jar`'s 547 projectile rows say so.

## The one thing to know before merging

The branch carries a red suite it did not break: `tests/provenance.rs` fails on five headerless
tables from an unmerged lane; its own counts are raised here to `88` files and `28` jar for this
table, and to `93` by whoever adds the five headers. A merge that expects a fully green `-p law`
will see that red and must attribute it to the five headers, not to this lane's 196 rows.

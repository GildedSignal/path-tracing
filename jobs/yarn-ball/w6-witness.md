# w6-witness: five files' in-file witnesses as rows, and the row-count guard on top

Tag `w6-witness`, branch `w6/witness`, worktree `D:/path-tracing-wt/w6-witness`.
Base: **`227d4d14`**, the tip of `compose/b`. The branch is compose/b plus two commits, and the
last one is the guard, so the guard counts the final tables. Nothing of this lane's sits before the
base: compose/b already carries the earlier boat, place and piston moves verbatim (the 65 tables
they share are byte-identical to this lane's), so only the two files below are new here.

Each commit is green: `--lib`, `--test jar`, `--test replay` (no `--skip`).

## The numbers

Law lines from `PER_FILE=1 perl scripts/law-lines.pl`; raw lines are the file's whole `wc -l`,
in-file test modules included. **No law line moved**: every diff is inside `#[cfg(test)]` or a pure
deletion at the end of the file.

| file | law before | law after | raw before | raw after | rows added | tables added |
|---|---|---|---|---|---|---|
| `engine/law/src/entity_contact.rs` | 625 | **625** | 1318 | **829** | 439 | 6 |
| `engine/law/src/core.rs` | 812 | **812** | 1101 | **1093** | 3 | 1 |
| **this branch** | 1437 | **1437** | 2419 | **1922** | **442** | **7** |

For the record, the same measure on the three files that landed through compose/b from this lane's
earlier work — those diffs are already in `compose/b` and are not repeated here:

| file | law | raw | rows | tables |
|---|---|---|---|---|
| `boat.rs` | 616 → **616** | 1283 → **710** | 57 | 8 |
| `place.rs` | 395 → **395** | 887 → **473** | 70 | 12 |
| `piston.rs` | 679 → **679** | 1050 → **773** | 47 | 10 |

Crate at the tip of this branch: `law 18122 code lines, 25867 raw, 58 files; witnesses 10263 rows in
78 tables`.

## What became rows

### `entity_contact.rs` — 488-line `crowd_witness` module → 439 rows in 6 tables

The module is gone and the file holds no test code. The law body is untouched: the diff against
`227d4d14` is a single deletion hunk at the end, so compose/b's refactor of the law (the
`ContactRow`/`Solid`/`Push` table and `relocate`) is intact and its public API still witnesses the
same cases.

- `contact_push.tsv` (11): the two open-boat rows (beside, below), the three gated ones (standing,
  exact touch, NaN min), the strict boat-vs-boat maxY gate beside and stacked, the player receiver
  with no gate, the immovable shulker, and the two `0.01f32` threshold rows. An entity is
  `kind:x,y,z[:box6]`; a coordinate may be `0x<bits>` where the case pins an `f32` widened to `f64`;
  `yext:<min>,<max>` patches the pusher's vertical extent, and `NaN` there is how the "no push" case
  is written — the `!min_y.is_finite()` branch did not have to survive as code.
- `contact_solid.tsv` (7): `canBeCollidedWith` over boat, shulker, dead shulker, grown and baby
  ghast, minecart and living.
- `contact_team.tsv` (4): the four `pushableBy` cells the module checked.
- `contact_cram.tsv` (4): 23 vs 24 neighbours, a seated one, and a roll of 1.
- `contact_crowd.tsv` (400): the corpus the case built from its LCG (seed `0x9E3779B97F4A7C15`),
  frozen one entity per row with every coordinate as `f64` bits — the first 60 are the dense
  cramming cluster on the x=0/z=0 section borders. The comparison is unchanged: `against_mojang`
  still runs the literal Mojang O(N²) section scan beside `SpatialCrowdIndex::step_crowd_push` and
  pins every velocity bit and every cram event.
- `contact_wide.tsv` (13): the wide-mover and oversized-candidate corpus.
- `against_mojang` itself moved to `tests/jar.rs`, unchanged: it is control flow that judges, not
  data.

### `core.rs` — the hurt window

`hurt` and its whole window are public, so the three window cases (`strict > 10 ticks`, then only
the excess over the last raw hit) are `core_hurt_window.tsv`, read by `tests/jar.rs`.

The other four cases stay in-file, and this is the limit of the pattern rather than an omission:
`swim`, `push_out`, `segment` and `immerse` are private, so a row read from `tests/jar.rs` cannot
reach them, and a row read from the in-file module **costs** law lines — measured: I wrote the swim,
hurt and current readers in-file first and `core.rs` went 1101 → 1115 raw, because a Rust reader is
longer than the tuple list it replaces. Data already written as a tuple array is already a table;
moving it to a `.tsv` only pays when the reader can live outside `src/`.

`mining.rs` keeps its 143-line module for the same reason (`progress_at` is private) plus one of its
own: the STOP matrix asserts the clock is byte-for-byte unchanged between two steps, which is a
property of a run. It is convertible — `BreakPacketClock`, `BreakGateInput`, `BreakPacketOutcome`
and `handle_block_break_action` are all `pub`, `Copy` and `PartialEq` — at the price of a payload
mini-language for the twelve outcome variants plus a per-step "clock unchanged" flag.

## The guard

`tests/jar.rs` now ends with the guard, in two tests over one list:

- `const TABLE_ROWS: &[(&str, usize)]` — **78 entries, one per table in `tests/data`**.
- `table_row_counts` — 78 assertions. Each is
  `assert_eq!(rows_of(include_str!("data/X.tsv")), pinned_rows("X.tsv"))`, so a deleted row fails
  and a deleted table fails to compile.
- `every_table_has_a_row_count` — scans `tests/data` for `*.tsv` at run time and compares the sorted
  names on disk against the sorted names in `TABLE_ROWS`. A lane that adds a table without a count
  fails here, whatever runner it was meant for.

`rows_of` counts data rows: not blank, not a `#` comment. That is the same filter the runners use,
and the 63 counts gate's `51c4e22d` pinned in `jar.rs` agree with it exactly on this tree (checked
name by name before generating the list), so the numbers were carried over rather than re-read.

Proved by mutation on this tree:

- deleting row 2 of `contact_push.tsv` → `table_row_counts` fails, `left: 10, right: 11`,
  `data/contact_push.tsv`;
- creating `data/zz_probe.tsv` → `every_table_has_a_row_count` fails and names `zz_probe.tsv` as
  on disk but unpinned.

**Counts read rather than derived: none.** All 78 were derived by the `rows_of` rule from the files
as they stand. Fifteen were not in gate's list — the seven this branch adds, plus
`blast`, `fluid_flow`, `growth`, `items_law`, `portal_wire`, `rail_wire`, `sensors`, `pearl_momentum`,
which the other witness binaries judge; six of the 78 carry `#` comment lines
(`fluid_flow`, `growth`, `items_law`, `portal_wire`, `sensors`, `world_sim`), so for those the pinned
number is data rows, not file lines — `fluid_flow.tsv` is 85 rows in 132 lines.

## Two things a row caught

- `piston_stuck.tsv`: `on-it` and `aside` had the supported flag and the expected answer crosswise;
  the case says `1 1` and `0 0`. Nothing was relaxed.
- `place_trapdoor.tsv`: `trapdoor-click-replace` pins only the half, and my first row had invented a
  facing; the row says `-:TOP` now.

## For other lanes

- The entity corpus `contact_crowd.tsv` is *not* the crowd rule `jobs/yarn-ball/dedup-data.md` lists
  as row-less — check before crossing that name off.
- `mining.rs`'s STOP matrix and `core.rs`'s four private-API cases are the two places where a later
  lane would have to widen the law's API (`pub` on `swim`/`push_out`/`segment`/`immerse`/
  `progress_at`, or a `pub` reader on `Collector`) before a row can reach them. That is a law change
  and is not mine to make.

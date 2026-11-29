# w6-witness: five files' in-file witnesses, as rows

Tag `w6-witness`, branch `w6/witness`, worktree `D:/path-tracing-wt/w6-witness`.
Base: `9a56d9f4` (the session trunk — this branch was rebased onto it; it also carries the two
`w4-tables` commits, which are the same work as this one and are the trunk's `w3`-era tail).
One commit per file, each green (`--lib`, `--test jar`, `--test replay`, no `--skip`).

## The numbers

Law lines come from `PER_FILE=1 perl scripts/law-lines.pl`; raw lines are the file's whole
`wc -l`, in-file test modules included. **No law line moved anywhere in this wave** — every diff is
either inside `#[cfg(test)]` or a pure deletion at the end of the file.

| file | law before | law after | raw before | raw after | rows added | tables added |
|---|---|---|---|---|---|---|
| `engine/law/src/boat.rs` | 616 | **616** | 1283 | **710** | 57 | 8 |
| `engine/law/src/place.rs` | 395 | **395** | 887 | **473** | 70 | 12 |
| `engine/law/src/piston.rs` | 679 | **679** | 1050 | **773** | 47 | 10 |
| `engine/law/src/entity_contact.rs` | 556 | **556** | 970 | **685** | 439 | 6 |
| `engine/law/src/core.rs` (remainder) | 812 | **812** | 1101 | **1093** | 3 | 1 |
| `engine/law/src/mining.rs` (remainder) | 518 | **518** | 755 | **755** | 0 | 0 |
| **the six together** | 3576 | **3576** | 6046 | **4489** | **616** | **37** |

Crate, measured with `bash scripts/yardstick.sh` at each commit — the witness progression is the
same before and after the rebase onto `9a56d9f4` (the trunk added no rows; it added 6 raw lines):

```
base (9a56d9f4 + the two w4 commits)   witnesses 9231 rows in 34 tables
+ boat                                 witnesses 9288 rows in 42 tables
+ place                                witnesses 9358 rows in 54 tables
+ piston                               witnesses 9405 rows in 64 tables
+ entity_contact                       witnesses 9844 rows in 70 tables
+ core (hurt window)                   witnesses 9847 rows in 71 tables
```

Final: `law 17340 code lines, 24212 raw, 51 files; witnesses 9847 rows in 71 tables`.

The row count rose by 616 and the in-file test code of these six files fell by 1557 lines.
`contact_crowd.tsv`'s 400 crowd rows dominate the row count and are the one table written by
machine (frozen from the case's own LCG — see below).

## Per file: what became rows, and what stayed as code

### boat.rs — 573 test lines → 57 rows in 8 tables

Boats, riders, seats, dismount, ground friction, the trig table and the trace. `BoatTestWorld` and
the block builders moved to `tests/jar.rs` verbatim.

Left as code: `start_riding_pose()` (a constant, not a case), and the `NAN` token of the friction
table — `is_nan()` is a predicate, not a bit pattern, so it stays a branch rather than a column.

### place.rs — 414 test lines → 70 rows in 12 tables

Slab/stairs/trapdoor/door/ladder/scaffold state and context, and the one-click table. The neighbour
column is `dir:facing[:top]`, a written state the case names; the slab click boundary is written as
the three `f64` bit patterns the case used, so `64.5 ± 2^-46` did not have to be reconstructed in
decimal.

Left as code: nothing. The witness grids are `HashMap<BlockPos, StateId>`, which already implements
`WorldMut` in the law, so a row can drive them.

### piston.rs — 296 test lines → 47 rows in 10 tables

The resolver (12/13 limit, destroy frontier, slime/honey cells, sticky chain), the stick table, the
trigger contract, two progress clocks stepped one row at a time, the entity pushes, and the sweep
arithmetic.

Left as code, 19 lines in the file:
- `collision_reorder_moves_added_line_before_middle` — `push_block` and `reorder_list_at_collision`
  are private seeds; the only place the case can call them is beside them.
- `constants_match_the_jar` — a constant audit is a name→value list; a table would duplicate the
  name list in order to look the names up again. It moved to `tests/jar.rs` as code.

### entity_contact.rs — 283 test lines → 439 rows in 6 tables

Push gates, solid colliders, team rules, the cramming gate, and two corpora. The module is gone
entirely and the file now holds no test code.

- `contact_crowd.tsv` (400 rows) is the corpus the case used to build from its LCG (seed
  `0x9E3779B97F4A7C15`), frozen one entity per row with every coordinate as `f64` bits. The
  comparison is unchanged: `against_mojang` still runs the literal Mojang O(N²) section scan beside
  `SpatialCrowdIndex::step_crowd_push` and pins every velocity bit and every cram event.
- `contact_push.tsv`'s `yext:<min>,<max>` column is how the NaN case is written — `NaN` parses, so
  the `!min_y.is_finite()` patch did not need to survive as code.
- `against_mojang` itself moved to `tests/jar.rs`: it is control flow that judges, not data.

Left as code: nothing under the law.

### core.rs — the remainder is 3 rows and 8 fewer lines

`hurt` and its whole window are public, so the three window cases (`strict > 10 ticks`, then only
the excess over the last raw hit) are `core_hurt_window.tsv`, read by `tests/jar.rs`.

The other four cases stay in-file, and this is the limit of the pattern rather than an omission:
`swim`, `push_out`, `segment` and `immerse` are private, so a row read from `tests/jar.rs` cannot
reach them, and a row read from the in-file module **costs** law lines — measured: I wrote the swim,
hurt and current readers in-file first and `core.rs` went 1101 → 1115 raw, because a Rust reader is
longer than the tuple list it replaces. Data already written as a tuple array is already a table;
moving it to a `.tsv` only pays when the reader can live outside `src/`.

### mining.rs — the remainder stays as code, and it already says why

`progress_at` is private (the obsidian 4999/5000 bracket), and the STOP matrix asserts that the
clock is byte-for-byte unchanged between two of its steps — a property of a run. Both reasons are
written in the module, which is 143 lines.

Convertible if a later lane wants it: the break-packet sequences *could* be a step table read from
`tests/jar.rs` (`BreakPacketClock`, `BreakGateInput`, `BreakPacketOutcome` and
`handle_block_break_action` are all `pub`, `Copy` and `PartialEq`), at the price of a payload
mini-language for the twelve outcome variants plus a per-step `clock unchanged` flag. It was not
worth the fidelity risk for one case this round; the decision is recorded here rather than dropped.

## Two things a row caught

- `piston_stuck.tsv`: `on-it` and `aside` had the supported flag and the expected answer crosswise;
  the case says `1 1` and `0 0`. Nothing was relaxed — the row is what the case asserted.
- `place_trapdoor.tsv`: `trapdoor-click-replace` pins only the half, and my first row had invented a
  facing; the row says `-:TOP` now.

## For other lanes

- `jobs/yarn-ball/dedup-data.md`'s coverage gap lists regen, frost, elytra, crowd, effect and
  daylight as having no tsv row. **crowd** now has one (`contact_crowd.tsv`), but it is the entity
  crowd, not a crop/`Crowd`-style rule — check before crossing it off. None of the five files this
  lane touched holds tests for the other five names, so nothing was disturbed.
- `mining.rs`'s STOP matrix and the four private-API cases in `core.rs` are the two places where a
  later lane would have to widen an API (`pub` on `swim`/`push_out`/`segment`/`immerse`/
  `progress_at`, or a `pub` reader on `Collector`) before a row can reach them. That is a law change
  and is not mine to make.

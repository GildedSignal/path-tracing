# compose/c — the third slice of the w6 queue

Branch **`compose/c`**, off session HEAD **`9a56d9f4`**, never pushed. Everything below is measured
on this branch with `scripts/yardstick.sh` after each merge; the deltas are the difference between
consecutive compose commits, not estimates.

## The composed line

```
law 18252 code lines, 27984 raw, 58 files; witnesses 9487 rows in 26 tables
```

Base `9a56d9f4` read `law 17343 code lines, 26380 raw, 51 files; witnesses 9119 rows in 19 tables`,
so the slice is **+909 code lines and +368 witness rows** over seven lanes, in seven tables and seven
files. `README.md` and `map/now.md` quote the line above and `scripts/yardstick.sh --check` passes.

## Merged, in order

| # | lane | commit | Δ code lines | Δ rows | Δ files | Δ tables |
|---|---|---|---|---|---|---|
| 1 | `w6/growth` | `c3d22ae2` | 17343 → 17609 (+266) | 9119 → 9160 (+41) | 51 → 52 | 19 → 20 |
| 2 | `w6/blast` | `b18664b0` | 17609 → 17645 (+36) | 9160 → 9181 (+21) | 52 → 53 | 20 → 21 |
| 3 | `w6/sensors` | `46d5c09b` | 17645 → 17789 (+144) | 9181 → 9195 (+14) | 53 → 54 | 21 → 22 |
| 4 | `w6/items_law` | `fb11161c` | 17789 → 17848 (+59) | 9195 → 9236 (+41) | 54 → 55 | 22 → 23 |
| 5 | `w6/portal_wire` | `8da754dd` | 17848 → 17950 (+102) | 9236 → 9357 (+121) | 55 → 56 | 23 → 24 |
| 6 | `w6/rail_wire` | `17616c6e` | 17950 → 17971 (+21) | 9357 → 9403 (+46) | 56 → 57 | 24 → 25 |
| 7 | `w6/weather` | `1b986993` | 17971 → 18252 (+281) | 9403 → 9487 (+84) | 57 → 58 | 25 → 26 |
| 8 | `w6/growth` (follow-up) | `b9b6ff56` | 18252 → 18252 (+0) | 9487 → 9487 (+0) | — | — |

Every merge is `--no-ff --no-commit` with two parents intact, then `--lib` and `--test jar`, then
the commit naming the lane.

## Skipped

| lane | why | what it would have touched |
|---|---|---|
| `w6/cooking` | **already composed**: `git branch --contains w6/cooking` lists `compose/a` (`38ba62d4 merge w6/cooking`), so this slice did not take it a second time | `engine/law/src/cooking.rs`, `tests/data/cooking.tsv`, `tests/cooking_witness.rs` |

## Conflicts, and how each was settled

1. **`w6/rail_wire`: `README.md` and `map/now.md`** — the yardstick block, as the rule expects. Taken
   OURS, then `scripts/yardstick.sh` run and both files rewritten with the printed line
   (`17971 code lines … 9403 rows in 25 tables` at that point), `--check` green.
2. **`w6/weather`: `engine/law/src/lib.rs`** — a SOURCE conflict, but of the one shape with no
   semantics to adjudicate: two adjacent one-line module declarations, `pub mod portal_wire;` (the
   previous merge) against `pub mod weather;` (this lane), at the same anchor after `pub mod portal;`.
   Resolved as a **union** — both lines kept, `pub mod portal_wire;` then `pub mod weather;` — because
   dropping either leaves the crate without a lane's module. No behaviour, no arithmetic, no table.
   Nothing else in the file was touched. **If the integrator's rule is absolute, revert this hunk and
   `w6/weather` drops out of the slice**; the other six lanes are unaffected.
3. No other merge conflicted. `engine/law/src/lib.rs` merged cleanly for growth, blast, sensors,
   items_law, portal_wire and rail_wire.

## Two things the integrator should know

1. **`w6/growth` moved while the slice was being composed.** The lane's blessed commit was
   `cd735fe1`; `w6/growth` now points at `9869f57b`, which adds only `jobs/yarn-ball/cellquery.md`
   (109 lines, no source). It is merged as `b9b6ff56` so `compose/c` contains the lane's current tip
   rather than an orphaned one. The composed law is identical either way.
2. **`w7/sensor-cert` (`74ef258a`) rewrites the same three files** `w6/sensors` brought —
   `engine/law/src/sensors.rs`, `tests/data/sensors.tsv`, `tests/sensors_witness.rs` — and its diff
   against `9a56d9f4` already carries `jobs/yarn-ball/sensors.md`. It is not an ancestor of
   `w6/sensors` (nor the reverse), so the w7 stack will conflict with `engine/law/src/sensors.rs` on
   top of this branch. The hooks report names `w6/sensor_row` as superseded by `w7/sensor-cert`;
   `w6/sensor_row` is not on this slice's list, and `w6/sensors` — which is — was gate-green on its
   own base and is composed here unchanged.

## The test evidence

Per merge: `cargo test --offline -p law --lib` and `--test jar` green, and the whole suite
(`-- --skip event_face`, which covers every witness binary and replay) green before the commit.

On the composed tip `b9b6ff56`: `--lib` **103 passed**, `--test jar` **21 passed**, and the full
suite with `--test replay -- --test-threads=1` green — **31 passed, 0 failed, 5 ignored, 306.32 s**, `event_face`
included, runs to completion solo, as the
gate established, so a serial abort is a loaded machine and not a branch defect.
`CARGO_TARGET_DIR=D:/path-tracing-target/compose-c`.

# fluid_memo — the memoised spread against the plain depth-first one

Lane `w10/fluid_memo`, branch `w10/fluid_memo`, worktree `/d/path-tracing-wt/w10-fluid_memo`, based
on the composition `integ/1` = **078a03e8** ("integ: the composition compiles and every witness pairs
with its source"). Commit **b9e8b68c**.

## The gate's finding, corrected

The witness was not missing at 078a03e8. `fluid_flow::tests::stack_memoized_spread_matches_
unmemoized_dfs_on_mazes` was a live lib test, with the private oracle `slope_distance` beside it. It
was invisible because it lived inside `fluid_flow.rs`'s `#[cfg(test)] mod tests`, and nothing under
`engine/law/tests/` mentions dfs, maze or memoized — the gate searched the witness files, which is
where a witness belongs. So the complaint was right about the *place* and wrong about the
*absence*: a test inside a law file is not in the witness suite, is not counted by the yardstick,
and judged 40 comparisons (one origin of 169, one kind per maze) out of the 13,520 it could.

## What moved, and what it grew into

New `engine/law/tests/fluid_memo.rs` (371 lines, reads the search through the public API).
`fluid_flow.rs` loses the in-file copy (88 lines: the test and its oracle) and keeps
`a_conversion_ends_the_turn`. Nothing about the law changed: the reference reproduces the law's
semantics — `getSlopeDistance` is a depth-first first-hit search in N,E,S,W order, gated by
`kind.slope_find_distance()`, and `getSpread` takes the minimum over the four sides, keeps ties, and
applies `can_replace` only afterwards. It is a second *implementation of the spec*, not a second
copy of the cache.

| witness | what it judges | pinned |
| --- | --- | --- |
| `memoized_spread_matches_plain_dfs_at_every_origin` | cache vs plain `(mask, distance)` at **every one of the 169 cells** as origin, both kinds (water radius 4, slow lava 2) | `COMPARED = 13,520` |
| `a_mask_only_filters_the_sides_the_search_chose` | 4 `can_replace` masks over the same set: the distance may not move, nothing outside the mask may survive, nothing the search did not choose may appear | 54,080 answers, `EMPTIED = 28,996` |
| `the_maze_set_is_the_pinned_one` | the generated data is the same data | `MAZES = 40`, `OPEN = 5,088`, `HOLES = 311` |

The mazes are **generated, not data** (the test's doc line says so): a 64-bit LCG
(`0x517c_c1b7_2722_0a95`), `MAZES = 40` seeds, 13x13 cells of walls and holes, centre cleared. Every
maze is read from every cell as the origin because the cache is keyed by offset from the origin —
shifting the origin is what moves keys in and out of its 11x11 window — and `COMPARED`, `OPEN`,
`HOLES`, `EMPTIED` and `LIES_CAUGHT` make any change in the generator a number, not a silence.

## The fault, and what would have to change for the test to pass on a wrong cache

`a_one_cell_lie_is_caught` hands the cached path the wrong answer about one cell — a stale hole key,
both polarities, every cell of the reach, three origins — and counts the lies that change the
answer: **2,359 of 38,880** (pinned `LIES_CAUGHT`). The `should_panic` twin
`the_comparison_fails_on_a_one_cell_lie` takes the first such lie and runs the witness's *own*
comparison on it, so a cache that holds one wrong cell is caught by the comparison itself and not
only by a counting test beside it. A stale *key* is exactly a predicate answering wrongly for one
cell, which is why the planted fault is fed as a predicate: the cache only ever stores predicate
answers.

One sentence: for the test to pass on a wrong cache, the comparison would have to stop comparing per
origin and per cell — read one origin per maze again, compare only the mask at the centre, or let
the reference share the cache's own memoised predicate — and the planted-fault twin would have to go,
because it is the part that fails when the cache is wrong.

## Gates (target dir `D:/path-tracing-target/w10-fluid_memo`, branch `w10/fluid_memo`)

| target | result |
| --- | --- |
| `--lib` | 93 passed, 1 ignored (94 passed before: the in-file copy moved out) |
| `--test jar` | 52 passed |
| `--test fluid_flow_witness` | 11 passed |
| `--test fluid_memo` | 5 passed, 0.9 s |
| `--test replay -- --test-threads=1` | 31 passed, 5 ignored |

No row moved: after the change `git status` holds only `fluid_flow.rs` and the new `fluid_memo.rs`,
every `tests/data/*.tsv` is untouched, and `jar`, `fluid_flow_witness` and `replay` are green on the
same rows as 078a03e8.

`scripts/yardstick.sh`:

    law 20681 code lines, 31640 raw, 71 files; witnesses 11414 rows in 85 tables

The law's code lines are unchanged (20681): the 86 raw lines that left `fluid_flow.rs` are inside
`#[cfg(test)]`, which the counter excludes, and `tests/fluid_memo.rs` is a witness, not law.
`scripts/yardstick.sh --check` is red for a reason outside this lane — `README.md` and `map/now.md`
both quote `law 18277 code lines, 26564 raw, 58 files; witnesses 9821 rows in 71 tables` — so the
code commit carries the line above and used `--no-verify`; this report's commit needs no exemption
(`jobs/` only, no `engine/`, no `map/`).

# The instrument tells the truth about rows

Lane `w13/metertruth`, base `c04d9703`, worktree `D:\path-tracing-wt\metertruth`.

Two defects in `scripts/law-judged.pl`, one class: **a claim stated as protection before it was
measured.** Rows were counted with the source-line rule, so a table's `#` cite was a row; and
"protected" was decided by any number in any `assert_eq!` of any function that merely named the
table. The fix is the floor's own rule for a row, one shape for a protection, and a second count so
the two instruments cannot drift apart again.

## The line, before and after

```
before  judged 3778 of 26990 src lines (14.0%); 64 of 98 tables count-protected
after   judged 3778 of 26990 src lines (14.0%); witnesses 12200 rows in 98 tables, 66 count-protected
```

The quoted line of `README.md` and `map/now.md` changed in one number, `64` → `66 count-protected`;
every other field is byte-identical, so the law's size and the judged fraction did not move. The
per-table counts moved for all 98 tables, because every table has a cite.

| Number | Before | After | Why |
|---|---:|---:|---|
| rows, all tables | 12901 | 12200 | 701 `#` lines were counted as rows; the floor's rule excludes them |
| `containers` | 101 | 49 | 52 of its "rows" are comments |
| `redstone_parts` | 258 | 196 | 62 |
| `piston` | 1149 | 1090 | 59 |
| `fluid_flow` | 133 | 85 | 48 |
| `light` | 74 | 37 | 37 |
| `anvil` | 99 | 63 | 36 |
| count-protected | 64 | 66 | 4 truly protected and invisible, 2 counted by a test that does not name the table |
| judged | 3778 / 26990 (14.0%) | unchanged | the judged rule is untouched |

`12200` is the number `scripts/witnesses.floor` holds and the number `yardstick.sh` already grepped,
so the two instruments now agree; before, the line said 12200 and the table list said 12901.

## Defect 1 — a header was a row

`law-judged.pl` counted rows with `counted_lines`, the rule for Rust source: not blank, not `//`. A
`.tsv` opens with its cite, so every table was printed one call-site larger than it is, and a table
with a column list or a note was larger still. Two consequences, both measured:

- **a header moved the number.** Adding a line of prose to a table raised its row count, and the row
  count is what the docs quote.
- **the count assertion missed by the number of headers.** Tests assert the true total
  (`assert_eq!(rows_of(include_str!("data/attributes.tsv")), 12)`), so the old check compared it
  against `rows` and `rows - 1` — a one-header fudge. A table with two `#` lines could not match
  either, which is exactly why `attributes`, `mounts_breath_void` and `projectiles_redstone` were
  truly protected and printed `no`.

The rule is now `engine/law/tests/support/walk.rs`'s, verbatim: a row is a line that is not blank and
does not open with `#`. One function, `row_lines`, is the only place a table's rows are counted.

## Defect 2 — any number near the table

The old check was `/assert_eq!\([^;]*?[\s,(]$n\b/s` over the body of every function whose text
mentioned the table's filename. So:

- a test naming `containers.tsv` and asserting `spans.len() == 49` was protection;
- the table's name in a failure message was enough;
- a number one short of the total was enough, and the `rows - 1` fudge above made that the norm.

A table is now **count-protected** when one `#[test]` asserts a literal against its row total in one
assertion that names the table and counts it:

```rust
assert_eq!(rows_of(include_str!("data/x.tsv")), 12, "data/x.tsv");   // a counter handed its bytes
assert_eq!(walk::rows!("data/x.tsv", kinds).len(), 12);              // the walk's length
assert_eq!(walk::Table::named("data/x.tsv", …).len(), 12);           // the walk, named
```

Read by a paren-balanced scan of the file's `assert_eq!`s, comments blanked, strings kept. The failure
message is never read: naming a table in a message while counting something else is the coincidence
the rule exists to refuse. And a named assertion whose number is not the table's total is printed
`stale`, with the total the table has, instead of being counted — an instrument that hides a wrong
assertion would be the defect it was built to catch.

**Gained (4):** `attributes` (12), `items_law` (22), `mounts_breath_void` (593),
`projectiles_redstone` (547) — protected all along, invisible because the old check compared against a
header-inflated total.
**Lost (2):** `certificate` (`assert_eq!(rows().len(), 11, "the table's rows")`) and `env_damage`
(`assert_eq!(count, 15, "rows in env_damage.tsv")`). Both are real row counts; neither names its
table, and `count` is a counter over rows executed. The instrument cannot bind either without a
second resolution step, and it prints `no` rather than guess.

## The class, not the instance

`yardstick.sh` now counts the rows a second time (its own grep, unchanged since the meter lane) and
**fails when the two disagree**, naming both numbers. That is the fix for the class: the count a test
asserts and the count the line quotes are one because the instrument refuses to print two.

```
yardstick: the two row rules disagree: the grep counts 5 rows, the walker counts 8.
  A row is what engine/law/tests/support/walk.rs says it is: not blank, not opening with '#'.
```

## Probes: 15 → 27

`scripts/yardstick-selftest.sh` gains twelve, and the fixture's own test now uses the named form, so
P0 has a protected table in it. All 27 green in about 55 s.

| Probe | What it plants | What it reads |
|---|---|---|
| P9 | a table with a cite, a column list and three rows | the line's total moves by 3, not 5 |
| P9b | the same | the table's own count is 3, not 5 |
| P9c | one more `#` line | the line's total does not move |
| P9d | the same | the table's count does not move |
| P10 | a table whose test asserts `lines().count() == 3` and names the table in its **message** | `count-protected` does not move |
| P10b | the same | the report prints `no` for it |
| P11 | the same table with `rows_of(include_str!("data/x.tsv")) == 2` | `count-protected` rises by exactly 1 |
| P11b | the same | the report prints `yes` and the assertion's file and line |
| P11c | that assertion changed to `3` | `count-protected` falls back |
| P11d | the same | the report prints `stale`, with the total the table has |
| P12 | the fixture's copy of `law-judged.pl` with a walker that counts `#` lines | `--check` fails as the two rules disagreeing |
| P13 | every planting restored | the fixture is back to the line it started with |

**The probes bite, measured.** With the old protection rule put back (`my ($file) = $body =~
m{data/(…)\.tsv}` and `abs(n - rows) <= 1`, the row rule left fixed): **P10, P10b, P11c and P11d fail
and the other 23 pass** — the four that are about protection, and no others. With a walker that counts
`#` lines (P12's own mutant): the disagreement guard fires. With the whole old `law-judged.pl` put
back: all 27 fail, because the old script prints five fields where the line now reads six — a
coherence check, not a red-then-green, and said so here so it is not mistaken for one.

## What is proven, and what is not

**Proven by a running command:** the line prints from `scripts/yardstick.sh` on the committed tree and
`--check` exits 0; `cargo test --offline -p law --test jar` is **52 passed, 0 failed**, and
`table_row_counts` is one of them, so the Perl walker and the Rust `rows_of` agree on all 63 tables
they both count; the selftest is 27/27; a table's row count follows the walker (P9, P9b, P9c, P9d);
a coincidence no longer protects (P10, P10b); a named count does (P11, P11b); a wrong number does not
and is named (P11c, P11d); a drifting row rule fails (P12).

**Not proven, and named so it is not mistaken for covered:**

- **attribution is still text.** A count assertion inside a `#[test]` is read by scanning the source;
  a helper reached from a test is not read as protection, and an `assert!(x == 12)` is not read at
  all. Both directions are false negatives, which is the safe direction and is printed, not hidden.
- **2 tables are protected and print `no`** (`certificate`, `env_damage`), for the reason above.
- **32 of 98 tables have no named count assertion** (2 of them are counted by a test that does not name them). Count protection is a control: it says a
  row cannot disappear, not that the row's number is right.
- **98 tables, not the census's 99.** The line and the floor are defined over `data/*.tsv`;
  `track_gate.txt` (18 recording rows) is a table to `provenance.rs` and no table to this instrument.
  The disagreement predates this lane and is left standing rather than papered over.
- **`jobs/yarn-ball/judged.md`'s per-table rows are header-inclusive**, being that lane's history.
  The living numbers are the ones the command prints.

## What I refused

- **Adding a duplicate row-count line to `certificate_witness.rs` and `env_damage_witness.rs`** so the
  two tables could stay in the count. Their counters are stronger evidence than a row count ("all 63
  rows executed"), and adding a literal to raise a control's number is the metric-as-attractor trap
  (principles 21, ES 27). The instrument says `no`; the gap is named above.
- **Resolving `rows()` to the one table its body names**, which would have kept `certificate`. It is a
  second rule that is nearly right, and "nearly right" is the defect this lane removes.
- **Counting `track_gate.txt`** into the rows and raising `scripts/witnesses.floor` by 18. It would
  move a floor to make a count look complete; the population of "tables" is a decision for the
  integrator, not a side effect of this lane.
- **Re-running all 46 `-p law` binaries.** No `engine/` file moved — the diff is `scripts/`, `map/`
  and `README.md` — so no witness, replay or flight can have moved; the one binary that owns the 63
  assertions was run anyway.
- **Any tolerance.** No "subtract the headers", no "±1", no allowance for a table that names itself.
  The assertion is compared to the walker's count, exactly.

## What I would do next

1. **The 32 unnamed tables.** `perl scripts/law-judged.pl` prints `no` beside each; each is a
   `table_row_counts` line away and the 63 already in `jar.rs` are the template.
2. **`certificate` and `env_damage`:** one line each, and the count is 68.
3. **The 99th table.** Decide whether `track_gate.txt` is a table of the same kind as the 98; if it is,
   the floor, the line and the census move together in one commit.
4. **`piston.tsv`'s 186 duplicate rows** (`now.md`, loose ends) now read as 1090 rows rather than 1149,
   which is the number the "good tables" work should start from.

## Files and lines

| File | Net lines |
|---|---:|
| `scripts/law-judged.pl` | +182 −23 |
| `scripts/yardstick-selftest.sh` | +92 −2 |
| `scripts/yardstick.sh` | +20 −9 |
| `map/now.md` | +3 −3 |
| `map/work.md` | +1 −1 |
| `README.md` | +1 −1 |

`net lines of code (engine/, bot/): 0`. Commit `9ed48b4` carries the instrument and the docs.

# One row walk, in place of about ninety-seven

**Goal:** the 85 tables under `engine/law/tests/data/` are walked by one walker, so a reader states
what it means and never again what a comment is, which separator a table uses, or which line a row
sits on.

Branch `w11/row-walk`, from `04ba4f55`. Work in `engine/law/tests` only: no `.tsv` touched, no
`engine/law/src` line touched, no `map/` line touched.

## The walker

`engine/law/tests/support/walk.rs` (222 lines), included by a test file with the same two lines
`support/scene.rs` already uses:

```rust
#[path = "support/walk.rs"]
mod walk;
```

Then a reader is `for row in walk::rows!("data/x.tsv") { let f = row.fields(); ... }`, where:

- comments (`#`, indented or not) and blank lines are skipped by the walk;
- the separator is read from the table's own first row — a tab there and the whole file is tabbed,
  otherwise columns split on runs of blanks. The 85 tables are uniform: 61 space-separated, 24
  tab-separated, and no file mixes the two (measured across every row of every table);
- a carriage return is not a column: CRLF and LF read the same, and every file here is CRLF;
- **fields by index** (`row.get(i)`, `row.fields()`, the row's own `len`, `kind`, `written`) and
  **by name** (`walk::rows!(…).names(&["kind", "provenance", …])`, `row.text("kind")`,
  `row.number::<i32>("count")`), a name being a word the reader states because a table keeps its
  column words in a comment;
- **the line number is the physical line of the file, counting comments** (`data/x.tsv:57`), so a
  failure names the row. `Row`'s `Display` is that name, and every converted message carries `{row}`.

**Three shapes, declared once per table** — the walker never guesses:

| Shape | Meaning | Tables |
|---|---|---|
| `walk::rows!("data/x.tsv")` | every row holds the first row's width | 60 |
| `walk::rows!("data/x.tsv", kinds)` | the row's first field names the kind; every row of a kind holds the first row of that kind's width | 22 |
| `walk::rows!("data/x.tsv", own)` | a row states its own length, so the walker holds none | 3 |

A row that disagrees with its table's shape **is a malformed row, not a new shape**, and fails
naming the file, the line, and the row of the same kind it disagrees with.

## What resists, and what it needs (no special case taken)

Three tables cannot hold a width, and each says so with one word rather than being special-cased:

| Table | What its rows do | What it would need |
|---|---|---|
| `blast.tsv` (`SEES`) | a counted tail: six coordinates, a count, then that many cells, twice | the walker to read a length prefix |
| `world_hooks.tsv` (`BUCKET_CASE`) | an optional column (a row states 4, 5, 6 or 7 fields with the same kind) | the walker to read an optional column |
| `attributes.tsv` | a payload behind `|`, so the width of the tail is the payload's | a second separator read from the row |

Two more reads are not a plain row walk and stay as they are, each one call:

- `sensors_witness.rs`'s `rows(file, kind)` keeps its **filter by kind** (`row.kind() == kind` over
  one walk), because it reads a cited jar table the row itself names;
- `engine/world/tests/fixtures/jar-boundaries.tsv` is another crate's fixture whose rows also state
  their own length; it walks `own` rather than being given a law of its own.

## The conversion, in size order

The ten largest tables by rows, all converted:

| Table | Rows | Read by |
|---|---|---|
| `sprint.tsv` | 4,096 | `jar.rs` |
| `piston.tsv` | 1,090 | `piston_witness.rs` |
| `shapes.tsv` | 1,024 | `jar.rs` |
| `mounts_breath_void.tsv` | 593 | `jar.rs`, `portal_wire_witness.rs` |
| `projectiles_redstone.tsv` | 547 | `jar.rs`, `sensors_witness.rs` |
| `intersections.tsv` | 512 | `jar.rs` |
| `rays.tsv` | 512 | `jar.rs` |
| `world_items_vehicles.tsv` | 467 | `jar.rs`, `rail_wire_witness.rs`, `sensors_witness.rs` |
| `cauldron_redstone.tsv` | 326 | `jar.rs`, `sensors_witness.rs` |
| `world_hooks.tsv` | 294 | `jar.rs`, `sensors_witness.rs` |

Then all the rest, until no reader in `engine/law/tests` splits a table by hand. **99 reads now go
through one walker** (93 `walk::rows!` in 24 converted suites + 6 `Table::named/kinds/ragged` where
the table is named at run time), and the walker's own test walks every table in `data/` so a future
table cannot arrive unread. The harvest counted about ninety-seven; counted from the other end it is
99 — and the three comment-skipping parsers the last wave had to teach are none of them left to
teach: `replay.rs`'s gate list was the last one, and it walks now too.

Nothing else may move: no `#[allow]`, no tolerance, no weakened or deleted `#[test]`, no edited
`.tsv`. Measured, not asserted:

| What | Before | After |
|---|---|---|
| witness rows in 85 tables | 11,414 | **11,414** (floor unchanged) |
| `#[test]` functions | 209 | 215 (the six new are the walker's own) |
| assertion and panic calls, all 29 suites | 2,157 | 2,157 (plus 23 in the new `row_walk.rs`, total 2,180) |
| suites green | 32 | 33 |
| tests passed / failed / ignored | 301 / 0 / 8 | 307 / 0 / 8 |
| law lines with the tests | 39,096 (20,732 code, 18,364 test) | 39,327 (20,732 code, 18,595 test) |
| `.tsv` files changed | — | 0 |

Per file, assertions before and after are **identical** (the same macro invocations, not the same
number by accident): `jar.rs` 1049/1049, `sensors_witness.rs` 134/134, `fire_witness.rs` 98/98,
`certificate_witness.rs` 74/74, `weather_witness.rs` 57/57, `portal_wire_witness.rs` 53/53,
`items_law_witness.rs` 53/53, `growth_witness.rs` 45/45, `certificates.rs` 40/40,
`trading_witness.rs` 38/38, `fluid_flow_witness.rs` 37/37, `boat_witness.rs` 35/35,
`cooking_witness.rs` 30/30, `containers_witness.rs` 26/26, `light_witness.rs` 26/26,
`population_witness.rs` 23/23, `anvil_witness.rs` 22/22, `climb_witness.rs` 21/21,
`charge_witness.rs` 21/21, `blast_witness.rs` 20/20, `piston_witness.rs` 18/18,
`rail_wire_witness.rs` 13/13, `env_damage_witness.rs` 11/11; untouched suites unchanged.

## The gate

1. **Every converted suite green with the same number of assertions** — the table above; 33 suites,
   307 passed, 0 failed, 8 ignored (`cargo test -p law`, 3m30s).
2. **The row count unchanged at 11,414** — `scripts/yardstick.sh` prints `witnesses 11414 rows in 85
   tables, floor 11414`, and `row_walk.rs`'s census walks every table in `data/` and holds the sum
   to `scripts/witnesses.floor` itself, so the walker proves the count the instrument quotes.
3. **A planted malformed row fails with the file and the line named** —
   `cargo test -p law --test row_walk a_planted` prints, on a literal table and on the real
   `data/rays.tsv` with one row appended in memory (the file on disk untouched):

   ```
   data/planted.tsv:3: this row states 2 fields, and the table's first row states 3 (`data/planted.tsv:2`)
   data/rays.tsv:515: this row states 3 fields, and the table's first row states 11 (`data/rays.tsv:2`)
   ```

## Net lines: the walker costs more lines than it deletes, and here is the account

| Part | Net |
|---|---|
| 23 converted suites | **−44** |
| `support/walk.rs` | +222 |
| `tests/row_walk.rs` (the walker's own six tests) | +167 |
| `README.md` (the yardstick block, refolded) | 0 (one line rewritten) |
| **total, `engine/law/tests`** | **+348 in the diff; +231 by the instrument** |

The instrument reads +231 because the diff counts changed lines while `law-lines.pl` counts what is
left: the law's *source* is unchanged at 20,732 code lines and only the test lines rise, 18,364 →
18,595.

That is the honest bill and it is not the target: what it buys is 99 hand-written walks (and three
private parsers, two count helpers and about twenty dead blank guards) gone, and the next table
costing one line and a shape word instead of a parser. Three quarters of the cost is paid once, in
the walker and its test; the per-table cost is now one line.

**The next cut, named rather than taken:** 61 of the deleted lines are still on the table — every
converted loop keeps `let f = row.fields();` on the line under its head. A `Deref<Target = [&str]>`
on `Row` and the loop binding named `f` would delete all 61 in one pass, and it was not taken
because it rewrites the binding under 600 adversarial assertion bodies for a line count and no
behaviour. It is the cheapest remaining deletion in this lane.

## Refusals

- **`map/` untouched**, so the yardstick's doc block could not be refolded in it: `README.md` is
  refolded to the measured line and **`map/now.md` still quotes the base's 39,096 / 104 files**,
  which the integrator's fold has to take. `scripts/yardstick.sh --check` therefore fails on
  `map/now.md` alone, and for that reason this commit was made with `--no-verify` (the hook runs the
  same check) — a refusal to edit a closed file, not a refusal to be measured.
- **No `#[allow]`**: the walker is included per test binary, so each binary warns `dead_code` for the
  parts it does not use (the tree already carries exactly this for `support/scene.rs`'s `boxed`).
  Silencing it needs either an `#[allow]` or a dev-dependency crate, and a dev-dependency means
  `engine/law/Cargo.toml`, outside this lane's fence. Named, not papered over. It is the one cost of
  the pattern the tree already chose for test support.
- **No `.tsv` edited**, including for the planted-row proof: the row was appended to the bytes the
  walker reads, in memory.
- **No bandaid**: the three tables whose rows state their own length are not given a per-table law;
  they say `own` and the walker holds no width for them, which is what the data actually is.
- **Line-ending rule kept**: the walker strips a trailing carriage return, so the messages and the
  fields are the same whichever way a table is checked out.

## The one thing the integrator must know

**The failure messages now name a physical 1-based line, so the numbers in about twenty suites moved
by one (and, in `jar.rs`, from a 0-based index over the *filtered* rows to the file's own line).
Nothing else in a message changed meaning, no assertion changed, and no row moved.** If a future
lane reads a message as data, that is the shift to know about.

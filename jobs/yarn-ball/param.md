# w9-param: name every table's generator

Lane `w9/param`, branch `w9/param`, worktree `D:/path-tracing-wt/param`, from `w6/witness`
(`42896954`, the only base on this repo carrying all 78 witness tables: `w7/portal_step` 71,
`w7/tables` 69, `main` 19).

**Goal:** every `.tsv` under `engine/law/tests/data` is one of three things — parameter rows of a
generator (1), an enumeration of Mojang's switch arms (2), or a duplicate (3). Name the generator
for each, rank by rows-per-generator, and convert the worst class 2 that no other lane owns.

**Verdict, up front:** 77 of 78 tables are parameter rows of a generator that exists; **one table
is a duplicate** (`portal_wire.tsv`, 112 of 112 rows a re-tag of `mounts_breath_void.tsv`); the
class-2 mass left is **one sub-table**, `HOOK_*` in `world_items_vehicles.tsv` (31 rows, 22 of them arm rows), and it
is the one this lane converts — the eleven `NonPlayerHookBlock` arms in `block_hooks` became one
rule table, **−38 code lines / −2 raw**, all 191 law tests green, and a throwaway differential of
506,880 (block × entity × context) points proved the two agree exactly.

## 0. What is on disk, measured

```
78 tables, 10,174 data rows (comment lines excluded), 10,263 non-blank lines (the yardstick's count)
```

The brief's "piston's 1,147 rows sit behind 12 match arms" is **not true on this base**, and that
is not a defect: those rows are `w6/piston`'s, unmerged here. Measured across branches
(`git ls-tree <b>:engine/law/tests/data`, non-blank lines):

| branch | piston rows |
|---|---|
| `w6/piston` | 1,147 |
| `w7/tables` | 57 |
| `w6/witness` (this base) | 47 |

So the 1,147-row piston table is that lane's to classify. On this base piston is ten small tables
over `piston.rs`'s parameterised functions, and its `BlockKind` (11 variants) **classifies an
input** rather than selecting code: `can_stick_to_each_other(a, b)` is one rule over two
parameters.

## 1. Method (never a guess from a name)

For each table I read, in the tree: (1) the table — its `#` header, its families, the shape of each
family's columns; (2) the decoder — `grep -n include_str engine/law/tests/*.rs` and that test
function's body; (3) the callee — the law function the row lands in, its signature and body. The
class follows from step 3 alone: **is the answer computed from parameters, or selected per name?**

| class | the test I applied | a new case is |
|---|---|---|
| 1 parameter rows | the columns are typed parameters of one function, and it computes the answer | a new **line** |
| 2 switch arms | the row's identity is a block/class/behaviour name and the law has an arm per name | a new **branch** |
| 3 duplicate | the same fact is stated twice: identical values, or a re-pin of another table's rows | nothing |

Two distinctions did most of the work, and a name-based reading gets both wrong:

- **An enum that classifies an input is a parameter; an enum whose variants run code is an arm.**
  `piston::BlockKind` is the first, `block_hooks::NonPlayerHookBlock` was the second.
- **The per-family `match c[0]` usually lives in the test, not the law.** `cauldron_redstone.tsv`
  (20 families), `projectiles_redstone.tsv` (26), `world_items_vehicles.tsv` (38),
  `mounts_breath_void.tsv` (17), `movement_wired.tsv` (14), `player_elytra_damage.tsv` (25) each
  match on the tag to *decode columns*, then call a parameterised function per family. Counting
  tags calls 26 tables class 2; reading the callee calls them class 1, which is what they are.

## 2. Result

Full census, one line per table, and the ranking: [`generators-audit.md`](generators-audit.md).

- **class 1** — 77 tables, 10,062 rows.
- **class 3** — `portal_wire.tsv`, 112 rows, 112 distinct, all of them a re-tag of
  `mounts_breath_void.tsv`'s `portal`/`poi` rows (measured by comparing every data row of every
  table against every other, first with tags and then without: 0 shared rows with tags, 112 without).
- **class 2** — 22 arm rows inside `world_items_vehicles.tsv`'s 31-row `HOOK_*` sub-table.

The ranking's headline is the opposite of what the brief feared: **the mass is already parameter
rows.** The largest generator is `core::sprint` (4,096 rows = all 2¹² bits it reads, one function);
`contact_crowd` is 400 rows on one crowd index; `shapes` is 1,024 rows on one sweep. The largest
*unparameterised* thing in the tree is 31 rows.

## 3. The three candidates the brief named turned out to be class 1

| candidate | what it is | evidence |
|---|---|---|
| `sensors.tsv` | **class 1**, generator already written | 11 rows × 9 columns are `sensors::Sensor`'s fields; `engine/law/src/sensors.rs` landed in `w6/sensors`. A sensor is a row. The residue is that `sensors::` has no caller outside its witness and the law still runs five per-class files — adoption, and it is the sensor lanes' |
| `shapes.tsv` | **class 1** | 1,024 rows of 31 typed columns (body box, offset, three boxes, expected delta, intersects flag) into `basis::sweep::shapes`; no name anywhere in it |
| `attributes.tsv` | **class 1** | 12 rows of `(base, sprinting) → bits`; the JVM dump became the parameter `Order::JavaMap` of `basis::scale::calculate` |
| `world_hooks.tsv` | **class 1** | 171 `BUBBLE` rows are a 4-parameter sweep of `basis::body::bubble_column_contact(state, world, pos, drag, intersects)`; the 107 button/plate/tripwire rows are the jar facts `sensors.tsv` cites as provenance; 15 `BUCKET_*` rows go through `bucket_empty_contents`, which reads `state.rules()` |

## 4. The conversion: `block_hooks`' eleven arms became one rule table

**Target:** the 22 arm rows among `world_items_vehicles.tsv`'s `HOOK_*` rows — 12 block classes, each pinning one arm
of `block_hooks::evaluate_entity_inside` (7 arms) or `evaluate_step_on` (4). Every arm was the same
shape, `if <guard over (entity, context)> { <action> } else { NoOp }`, and the two functions were
identical boilerplate around it. Not another lane's: `w4/hookscan` owned `sim.rs`/`core.rs` and
names `world.rs`, `basis/cell.rs`, `tests/jar.rs`, `tests/data/*.tsv` as untouched.

**What changed** (`engine/law/src/block_hooks.rs`, 136 insertions, 134 deletions):

- `INSIDE` and `STEP_ON` are two `&[Fire]` row tables — one line per hook, the stage is
  which table a row is in;
- `type Fire = fn(&Ask<'_>) -> Option<WorldHookAction>` — a row is one function from what it reads
  (block state, entity, context) to its answer, `None` meaning `NoOp`;
- one evaluator, `find_map` over the stage's rows;
- `evaluate_entity_inside` and `evaluate_step_on` keep their signatures, so every row still
  judges through the same entry point; the client-side rule for `entityInside` stays where it was
  (the stage's answer, not a fact of a row), and the four `stepOn` rows keep their own, because
  they disagree about it.

**No witness row moved:** `git status` shows one file changed under `engine/`, and it is source.
`engine/law/tests/data` is untouched. No `#[allow]`, no tolerance, no test edited.

## 5. What proves it

| run | result |
|---|---|
| `cargo test -p law --lib` | 69 passed, 0 failed (same count as the base) |
| `cargo test -p law` (all 13 targets) | **191 passed, 0 failed, 6 ignored** (the ignores are the base's); jar 60, replay 31, sensors_witness 7, item/portal/rail/fluid/growth/blast witnesses 2–11 each |
| `cargo check --workspace` | clean |
| throwaway differential `tests/hook_diff.rs` (written, run, deleted — a number, not a test) | **506,880 comparisons = 33 block field combinations × 15 entity kinds × 512 context flag combinations × 2 stages, 16,800 of them a non-`NoOp` action; the old arms and the new table agree on every one** |
| `scripts/yardstick.sh` | `law 18084 code lines, 25865 raw, 58 files; witnesses 10263 rows in 78 tables` |
| `scripts/yardstick.sh --check` | passes |

Measured net: **code lines 18122 → 18084 (−38), raw 25867 → 25865 (−2)**, witnesses unchanged at
10,263 rows in 78 tables. No `Bought:` line is needed: the commit deletes more than it adds.

The differential is the load-bearing proof, and it is a differential in the sense ES asks for: the
old implementation is still in the test file, not in the tree, and the comparison is over the whole
cross-product of what the arms read, not the 22 arm rows (they cover 22 of those 506,880 points;
the differential covers all of them, so the table's blind spots are covered too).

## 6. Class 3, proposed and not done

No witness row may move in this lane, so these are proposals for the owner of each row:

| proposal | rows | why |
|---|---:|---|
| `portal_wire.tsv`: let `portal_wire_witness.rs` read `mounts_breath_void.tsv`'s `portal` and `poi` families instead of the re-pinned copy | −112 | 112 of 112 rows are the same bits under a new tag; the only thing `portal_wire.tsv` adds is *which world* ran, which is a test parameter |
| `shapes.tsv`: drop line 917 (or 517) | −1 | identical 31-field row twice |
| `world_items_vehicles.tsv` lines 336–355: keep one of each adjacent pair | −10 | ten byte-identical twins (`OFFSET_BLOCK sulfur_spike …`, one per part × face) |

Each needs its owner's suite re-run, and the row-count guard at `jar.rs:6778` moves with it.

## 7. What is not proven

- **The map's other claims are not re-derived here.** I regenerated the yardstick line (it was
  stale on the base: it quoted 71 tables and 9,821 rows where the tree holds 78 and 10,263) and
  corrected `detail/engine.md`'s hook sentence; nothing else in `map/` was re-measured.
- **`sensors.rs` is written but not adopted**: the law still has per-class sensor code in five
  files. That is the largest generator-shaped gap left in the tree, and it belongs to the sensor
  lanes.
- **The 31 `HOOK_*` rows do not cover the client-side rule of the seven `entityInside` hooks** —
  no row pins it, before or after this change. The differential kept it identical, but nothing
  would catch a future change to it.
- **A flight was not run.** This lane changes no behaviour the game can see, and every law witness
  and replay is green offline; the map's rule is that only a flight is a test that matters, so this
  is `Flying` offline at best, not flown.

VERDICT: 77 of 78 tables are parameter rows of generators that exist, `portal_wire.tsv` is a 112-row duplicate of `mounts_breath_void.tsv` (proposed, not moved), and the only class-2 mass left — 22 arm rows in the `HOOK_*` sub-table — now runs through one rule table with the rows untouched, −38 code lines, 191 law tests green and a 506,880-point differential against the old arms.

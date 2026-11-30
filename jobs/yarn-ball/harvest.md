# Harvest: the duplications that survived the fold

**Goal:** find what the seventeen lanes left duplicated, in the tree as it stands at `7c5811ad`, ranked by what it is worth to delete; name the three folds no lane holds today and the one thing in the composition that is wrong.

Read-only. No code changed, no build run (nothing compiled changed), no row touched. Every line number below was read in this worktree at `7c5811ad`; every count came from a command, and the command is named.

The range `b3b0791b^..7c5811ad` is 127 commits: the w6→w10 waves folding law modules onto row tables plus `basis/` generators, the compose branches, and the integrator's provenance pass. The law is now **20,681 code lines / 31,745 raw / 71 files, 11,414 witness rows in 85 tables** (`scripts/yardstick.sh`). The fold did its job *inside* `engine/law/src`: a scan of every Mojang-origin comment (`// Class.method`) across those 60 files finds only seven origins claimed by two files, and each is a legitimate second world (`core.rs`/`sim.rs` share `Entity.checkFallDamage` because one is the rule and one is the spine). Cross-file duplication in the law is not where the remaining weight is.

What survived is at the seams the lanes did not own: **between crates**, and **in the test corpus**.

## The five hunts, mapped onto the findings

| Hunt | Findings |
|---|---|
| two files doing the same work under different names | **1**, **2** |
| a table duplicating another's, or no reader reads | **5** (rows: clean; see the negative result below) |
| two tests restating one another | **4**, **7** |
| one behaviour Mojang splits into classes but we hold twice | **1**, **2**, **4** |
| a generator that could absorb another with no witness moving | **2**, **3** |

---

## 1. A second Anvil `.mca` + NBT reader in `mind`, beside the one it already depends on

**Files.** `engine/mind/src/disk_world.rs` (521 lines) re-reads what `engine/world/src/region.rs` (353) + `engine/world/src/nbt.rs` (148) already read, and `engine/mind/Cargo.toml:8` already lists `world = { path = "../world" }`. `engine/world/src/inflate.rs` is the one piece `disk_world` does reuse (it calls `world::inflate::zlib`, `disk_world.rs:174`).

**Evidence, line for line.**

| Duplicate | In `mind` | In `world` |
|---|---|---|
| the same four bounds, byte-identical | `disk_world.rs:12-15` | `region.rs:7-10` (`MAX_REGION_BYTES = (2 + 1024 * 255) * 4096`, `MAX_NBT_BYTES = 16 MiB`, `MIN_SECTION = -4`, `MAX_SECTION = 19`) |
| the Windows share-mode open, `FILE_SHARE_READ|WRITE|DELETE` | `disk_world.rs:128-146` | `region.rs:133-136` |
| the Anvil location table: `8192` header, `location >> 8`, `location & 255`, `sector < 2 || count == 0`, `prefix[4] & 0x80` external chunk, `length + 4 > count * 4096` | `disk_world.rs:148-183` | `region.rs:151-162` |
| a borrowed NBT reader: `Cursor`, `take`, `byte`, `string_bytes`, `count`, `tag(depth)`, `root`, `Tag::{fields,get,required,int,byte,string,list,longs}`, `mutf8` | `disk_world.rs:308-500` | `nbt.rs:5-135` |

**Size.** 521 lines in `mind`; ≈**295 duplicated** (`chunk_payload` 36, the NBT tree 190, `mutf8` 25, region open 20, constants 4, plus the store). The `world` side is 501 lines for the same behaviour.

**The merge.** Make `world::nbt` reachable (`mod nbt;` at `world/src/lib.rs:3` becomes `pub mod nbt;`, or re-export `root`/`Tag` from a `ChunkBytes` type), and give `RegionReader` one method that returns an inflated chunk payload for a coord. `disk_world` then keeps only what is genuinely its own: `load_chunks_parallel` (the parallel prefetch, `disk_world.rs:59`), the `Region` cache, and the `Cell`/`RawDiskSection` palette mapping. ≈295 of 521 lines deleted.

**What makes it safe.** The decoded bytes are identical by construction — same file, same inflate, same NBT — so `mind`'s 20 tests keep their verdicts and no law row moves. **What could make it unsafe:** `world::nbt` returns `LoadError` where `disk_world` returns `String`; the merge needs one error adapter. Whether `BlockState` or `StateId` should come out of the shared reader is the real decision, and it is why the two exist — `world::WorldReader` yields `BlockState` per position, `disk_world` yields section palettes for speed. The *NBT* and *chunk payload* halves have no such reason.

**Nobody holds it today.** No `w11` branch touches `engine/mind` or `engine/world`.

---

## 2. The `16³` section / `4×4×4` collision-mask walk, written twice — and the two copies disagree

**Files.** `engine/plan/src/source.rs:450-481` (`GeneratorSuperflatSource`) and `engine/native/src/resident.rs:192-221` (`resident::Source`).

**Evidence.** The same six steps, in the same order, over two different mask providers:

```
near_lo/near_hi  = [bounds.min/max].map(floor)          source.rs:454-455   resident.rs:193-194
for z in lo[2]..=hi[2] { for y in lo[1]..=hi[1] {        source.rs:457-458   resident.rs:195-196
  row = <4×4×4 subcell index of (y,z)>                  source.rs:462 (local>>4)  resident.rs:197
  candidates  = <first mask>[row]                       source.rs:468 mask(1)  resident.rs:207 bits[1]
  candidates |= <second mask>[row] & x_mask(start,end)  source.rs:471 mask(0)  resident.rs:210 bits[0]
  candidates &= x_mask(a, b)                            source.rs:473       resident.rs:212
  while candidates != 0 { visit(trailing_zeros); &= -1 }source.rs:474-477   resident.rs:213-216
```

`x_mask` is **character-identical** in the two crates: `(u16::MAX << lo) & (u16::MAX >> (15 - hi))` at `source.rs:157` and `resident.rs:111`.

The two copies have already drifted where duplication always drifts — the encoding. The set consulted first is `mask(1)` in `source.rs:468` and `collision_bits[1][row]` in `resident.rs:207`, and the set masked to the near columns is `mask(0)` in `source.rs:471` and `collision_bits[0][row]` in `resident.rs:210`. In `source` the two bits are reach classes of one block (`base & (1<<i)`, `source.rs:465`, XOR-ed with a scar's `collision_xor`); in `resident` they are precomputed section masks. The walk is the same; the meaning of the two slots is not. Nothing pins that they agree — `native` is the JNI corridor and `plan` is the offline world, so a mismatch would show up only live.

**Size.** ≈**80 lines**: 30 (`resident.rs:192-221`) + 32 (`source.rs:450-481`) + `x_mask` ×2 + the near-identical `collision_cell_bounds` wrappers at `source.rs:441-449` and `resident.rs:183-191`. A third copy of the walk is the dense trait default at `law/src/world.rs:398-406`.

**The merge.** One `law::basis::cell::walk_collision_cells(lo, hi, bounds, mask)` where the caller supplies a `SectionMask` with `bits(section, row) -> (near: u16, halo: u16)`; `plan`'s superflat world, `native`'s corridor and `law`'s own default all implement that one trait. That also fixes the bit-order disagreement in one place instead of two.

**Map conflict this exposes.** `map/architecture.md:66` states there is "One `16³` section + `4×4×4` 64-bit mask spine" serving `O(1)` uniform-box queries. There are two spines, in two crates, with two encodings; `mind::WorldMirror` (`world_mirror.rs:763-897`) does not implement the walk at all and so falls back to the dense per-cell default, which is the one place where 10⁴–10⁹ bots would pay for it.

**What makes it safe.** The visit order is Mojang's `BlockCollisions.computeNext` z/y/x in all three, and `intersections.tsv` (512 rows) is exactly the corpus that fails if an order or a bound moves. **What could make it unsafe:** the two worlds' halo sets are built from different sources (`collision_xor` scars vs `collision_bits`), so the trait must carry both masks rather than one; a merge that assumes one is a rewrite, not a fold.

**Adjacent to today's `w11/primitive-hunt`.** It is a primitive fold, but outside `law/src` — the integrator should hand it there rather than open a twelfth lane.

---

## 3. One corpus, ~97 hand-written row walks, two column separators, and a CRLF dialect

**Files.** 27 test files under `engine/law/tests/` plus `engine/plan/src/deviation.rs:2` (`#[path = "../../law/tests/support/json.rs"]`).

**Evidence (commands in parentheses).**

- 85 tables in `engine/law/tests/data/`; **61 write their columns space-separated, 24 with tabs** (`grep -v '^#' $f | grep -q "$(printf '\t')"` per table). `piston.tsv:1` is space-separated with 1,090 rows; `shapes.tsv` is tab-separated — and `shapes.tsv`'s header is CRLF while its data rows are LF (`od -c`), so one file carries two line-ending dialects.
- **71 `split_whitespace` + 26 `split('\t')` + 94 `starts_with('#')`** call sites across the test corpus. Those three are the parts of one row walk: skip a comment, split the columns, keep the provenance field. `jar.rs` alone holds **57 + 65 of them inside its 6,427 lines**, the largest file in the law.
- `engine/law/tests/support/` already exists and already holds the *other* shared things — `json.rs` (83), `scene.rs` (53), `server_resources.rs` (430), all live via `#[path]` at `replay.rs:1,3`, `growth_witness.rs:13`, `light_witness.rs:14`, `plan/src/deviation.rs:2`. The row walk is the one shared thing that is not in it.

**The cost is already on the record, three times, in this range.** `4647dd95 integrator: trading's row walk learns what a comment is`, `6b13c264 integrator: weather's row walk learns what a comment is`, `20dc9749 integ: every table names its source, and each witness parser knows a comment`. Three commits taught three private parsers the same two facts. That is `map/detail/engine.md`'s own "no silent silo creep" appearing in the tests.

**Size.** ≈190 call sites; the `fn rows()`/`fn parse()` helpers they sit in total ≈**150 lines**, and the class of bug — a parser that does not know what a comment is, or keeps the `\r` in the last numeric field — is structural rather than per-lane.

**The merge.** One `engine/law/tests/support/rows.rs`: `Table::open(name)` that strips CRLF, skips `#`, declares the separator once (today: an explicit field in the `# source:` line, since 61/24 means the corpus cannot be inferred from one dialect), yields `Row` with the provenance column named. Every private `rows()` collapses to a call. Rows themselves never move — this is scaffolding only, and the row-count asserts (`51c4e22d`, 78 of them) keep guarding the data.

**What makes it safe.** A row's text is unchanged; only the code that splits it changes. **What could make it unsafe:** `split_whitespace` collapses runs, so a space-separated table cannot express an empty field; the helper must keep both dialects until the 61 space tables are normalised, or a row with a genuinely empty column silently shifts.

---

## 4. The wheel's acceptance property is asserted four times, in three files

**Files and lines.**

| Where | What it asserts |
|---|---|
| `law/src/certificate.rs:1005-1022` (in-file `mod`, the canonical home) | a gait's first cause fires once, then `wakes() == 0` for 10,000 ticks |
| `law/src/certificate.rs:1024-1044` (`an_edit_wakes_by_lookup_and_the_count_is_per_handle`) | one edit wakes exactly the handle naming the cell; an unnamed cell wakes none; the count is per handle |
| `tests/certificates.rs:248-334` (`my_rows_entries_owe_zero_wake_ups_until_a_player_edits_a_named_cell`) | the same three, over `items_rest.tsv`'s 12 items → 48 entries and 10 effect rows |
| `tests/certificates.rs:336-357` (`one_entry_one_cell_one_edit_wakes_exactly_one`) | the same three again, on **one** entry, with the identical `woken.len() == 4` expectation as the test above it |
| `tests/certificate_witness.rs:237-292` (`an_undisturbed_world_owes_zero_wake_ups`) | the same three, over 64 daylight entries, plus "a stranger's edit at `[200,70,200]` and at `[3,66,1]` wakes nothing" |

Five statements of one property; `certificates.rs:336` is a strict subset of `certificates.rs:248` (one entry instead of twelve, same four wakes), and both are a subset of `certificate.rs:1024`.

**Size.** ≈**185 lines** restating the ≈35 that `certificate.rs` already owns, spread over two test binaries that each pay their own compile.

**Is it known?** Yes, partly — `map/now.md:24` item 6 says "Two `tests/certificates.rs` (the wheel's spine and the crossing set) become one". The map's phrasing undercounts: it is **four** statements in **three** files, and the canonical one is already in the law. No `w11` lane holds it.

**The merge.** `certificate.rs`'s two in-file tests stay as the property's home. `certificate_witness.rs` keeps only the daylight-specific rows (`:113`, `:163`, `:176` — the four ways an edit breaks a *sensor*, `:192`, `:204`, `:293`, `:315`, `:328`, `:367`). `certificates.rs` keeps only what its tables add: that 12 rest rows yield 48 entries in four forms (`:278-279`), that an effect's dep set is empty by construction (`:330-331`), and the item-crossing rows that are its actual subject. No row moves; `items_rest.tsv` and `certificate.tsv` are untouched.

**What could make it unsafe.** Nothing in the data — but the *counts* (`48`, `10`, `64`) are themselves the assertion. They must move to the surviving test verbatim.

---

## 5. The rows: a clean negative result, and the one thing that is left

I looked for hunt 2 in three ways and found no duplication to report:

- **No two tables share a literal row.** All 85 tables' non-comment rows compared as a set: 0 collisions.
- **No table is unread.** Every one of the 85 is `include_str!`-ed (83) or read at run time (2: `items_law`, `items_rest`), and each has a test that asserts its row count (`51c4e22d`).
- **`piston.tsv` is the only table with echoed rows**: 1,090 rows, 904 distinct, 186 repeated — exactly the number `map/now.md:24` already names ("`piston.tsv`'s 186 duplicate rows go"). Correctly measured, already scheduled.

**What is left in this hunt is not duplication but provenance.** 58 of the 85 tables are `# source: derived from engine/law/src/X.rs:1` — the table was generated from the code it judges, so it can catch a regression and can never catch a deviation. `jobs/yarn-ball/judged.md` already says this in its last paragraph ("53 % of the rows are the kind that can be wrong and not know it"), `tests/provenance.rs:12-21` documents the grammar honestly, and `map/now.md:23` already names the remaining gap ("the judge never checks the commit"). I am not restating it as a find; I am recording that I measured it and it matches what is written.

---

## 6. One word, two type trees, and no edge between them

**Files.** `engine/law/src/certificate.rs` (1,123 lines: `Certificate`, `Wheel`, `Seat`, `Class`, `Form::Crossings`) versus `engine/plan/src/certify.rs` (302: `certify_route`, `Footprint`, `RecordingWorld`, `NoRegen`, `CachedRoute`).

**Evidence.** `grep -rn 'law::certificate\|certificate::' engine/plan engine/native engine/mind` returns **nothing**. The plan — the thing the map's vocabulary says a certificate belongs to — has never seen the law's `Certificate`. The law's type is the world's clock entry: `Seat { class: Class::{Sensor, Gait, Fluid, Cascade} }`, placed on a `Wheel`, woken by `Edit::{Player, Time, Weather}`. The plan's is the route claim: a footprint, a worldtube, an obligation ledger.

**Size.** Not lines — a name. 1,123 lines on one side, 302 + the route types on the other.

**The merge I would do.** Rename `law::certificate` → `law::calendar` (the map's own word, `map/detail/engine.md:98`, `map/detail/scales.md:124`), and leave "certificate" to the plan alone. Five code sites: `effects.rs:20`, `items.rs:18`, `sensors.rs:396`, plus `basis/clock.rs:69` in prose. Two test files. No behaviour, no rows, no witness.

**Why it is not cosmetic.** `jobs/yarn-ball/prompt.md` spends its whole first section separating the two — "a certificate is not a calendar", then "when a lane says 'certificate', it means: one entry on the wheel", which puts them back together in the next paragraph. The fleet lost time to this word; the code still has it both ways. It saves no lines, which is why it ranks sixth among the folds here and first among what a fresh reader trips on (see the last section).

---

## 7. Two smaller restatements, recorded so the next pass does not re-find them

- **`Edit::Prediction` has no producer.** Defined at `law/src/certificate.rs:235`, its `Dep::Prediction` at `:219`, and the module doc at `:41-47` states the mechanism ("an entry that stands on another's write names it … so no entry can be surprised by the law itself"). No code outside the law constructs it: the only non-test reference is `certificate.rs:980`, an in-file assertion. So a chain dependency exists as a promise and cannot be fired. One enum variant, four match arms (`:248`, `:292`, `:297`, `:607`, `:632`). Do **not** patch this with a producer to make the promise true — it belongs with `w11/wheel-world`'s "the world holds the wheel", and until the world holds one, an unfired `Edit::Prediction` is honest.
- **Three Java test rigs, three harnesses.** `bot/tests/TrackTests.java:50`, `TrackRaceTests.java:18-19`, `TrackModeTests.java:159,168` each define their own `check(boolean, String)` and `store(Path)`; `learn_ticks` is copied verbatim in `engine/plan/tests/generalize.rs:21` and `minton_gate.rs:10`. ≈40 lines, same shape as finding 3 at a smaller scale.

---

## The three most valuable folds nobody holds today

Today's ten `w11` lanes are all behaviour folds **inside `engine/law/src`**: `fluid-growth-weather`, `items-effects-projectiles`, `mining-hand-fold`, `mob-two-kinds`, `primitive-hunt`, `redstone-fold`, `server-chain`, `wheel-world`, `world-shape-fold`, `yarn-combat`, plus this harvest. Everything above is outside that surface, except where noted.

**1. The Anvil reader (finding 1). ≈295 lines, `engine/mind`, no lane.** It is the largest single duplication in the range, it sits in a crate that already compiles `world`, and it is on the `10⁹` path — the offloaded Virtual corridors read `.mca` through it. Worth more than any 300-line law fold because it is 300 lines *and* a second place a region format can be read wrong.

**2. The row walk (finding 3). ≈150 lines of scaffolding, 27 test files, no lane.** The cheapest way to score is the right work here: one helper deletes the *class* of bug that took three commits in this range to patch per lane. It also makes every later table fold cheaper, which is `map/principles.md` 21's test ("judged by how much cheaper it makes the next").

**3. The mask spine (finding 2). ≈80 lines, `plan` + `native`, adjacent to `w11/primitive-hunt`.** It makes `architecture.md:66` true instead of aspirational, reconciles the near/halo bit order that has already drifted, and is the spine a crowd at 10⁹ indexes through. Hand it to `primitive-hunt` rather than opening a lane.

*(Not on the list, and deliberately: `items::rest_entries` vs `effects::period_certificate` — one "count down, fire, reset" generator with two entry constructors — belongs to `w11/items-effects-projectiles` today, and the fleet's split is right. Same for `ticks::LevelTicks` vs `certificate::Wheel`, which `w11/wheel-world` owns.)*

---

## The one thing in the composition that looks wrong to a fresh reader

**The session's central noun names two mechanisms that share nothing, and one of them is the thing the map says a certificate is not.**

`map/vocabulary.md` fixes **certificate** as a *plan's* claim: "the claim 'this crossing takes k ticks from these entries', valid until its footprint changes". The code has two:

| Where | Lines | What it calls a certificate |
|---|---|---|
| `engine/law/src/certificate.rs` | 1,123 | `Certificate<C, F>` = **one entry on the world's clock**: `Seat { class: Class::{Sensor, Gait, Fluid, Cascade} }`, `Form::Crossings`, placed on a `Wheel`, woken by `Edit::{Player, Time, Weather}` |
| `engine/plan/src/certify.rs` + `word_store.rs` | 302 + route types | the **route claim**: `certify_route`, `Footprint`, `RecordingWorld`, `NoRegen`, `CachedRoute` |

`grep -rn 'law::certificate\|certificate::' engine/plan engine/native engine/mind` returns **nothing**. The crate that owns the word's definition — the plan — has never imported the law's type. There is no edge between the two in either direction.

This is not a naming quibble: `jobs/yarn-ball/prompt.md` opens with a section titled "the words: a certificate is not a calendar", defines them apart, and then says four paragraphs later "when a lane says 'certificate', it means: one entry on the wheel" — putting them back together. A fleet-wide prompt had to spend its first page on this, which is the strongest available evidence that a fresh reader hits it immediately.

**The merge I would do, and did not do:** rename `law::certificate` → `law::calendar` (the map's own word at `detail/engine.md:98` and `detail/scales.md:124`), leaving *certificate* to the plan. Five code sites — `effects.rs:20`, `items.rs:18`, `sensors.rs:396`, and `basis/clock.rs:69` in prose — plus two test files. No behaviour, no rows, no witness, no flight. I did not do it because the vocabulary is the integrator's to change and the rename touches files three of today's lanes hold.

### And the number I expected to report here is already repaired — recorded so the repair is checked, not assumed

At my base `7c5811ad` the same sentence had two values: `map/now.md:22` said the judged fraction is **10.1 %** (2,183 of 21,685) and `map/now.md:42` pointed for it at `jobs/yarn-ball/judged.md`, which says **36.7 %** (6,648 of 18,108). Both used the same definition ("lines inside a function a table-reading test names"), and no script in that tree computed either: `scripts/yardstick.sh` measured lines and rows only, and `scripts/law-lines.pl` had no judged mode.

On the session line that is fixed, and I verified it rather than taking it: `scripts/law-judged.pl` exists (on `w9/meter`, `w11/ties-seam`, `w11/ties-repair`, `vibe/untangle-yarn-duplicates`), it prints `--fields` = "judged base pct protected tables", the yardstick line now carries `judged $judged of $judged_base ($judged_pct%)`, and `scripts/witnesses.floor` holds `11414` — which matches the row count I measured independently (11,414 rows in 85 tables, `scripts/yardstick.sh`). So the composition now has one instrument for this number, guarded by the row floor and the unmarked-number check.

**What the integrator should still do:** `jobs/yarn-ball/judged.md` (36.7 %, measured at `0669313` before the naming pass) is now a *historical* reading and reads as current. Mark it so, or delete its headline number and keep its per-file list — otherwise the next fresh reader repeats exactly the confusion the instrument was built to end. Its own method section is still the best statement of why attribution by name is a floor, and `law-judged.pl` cites it.

---

## Refusals, and what this report does not claim

- **I changed no code.** One file added (this one). No `map/` edit, no row touched, no `#[allow]`, no test weakened.
- **I ran no build and no test.** Nothing compiled changed; the machine is the bottleneck and the full suite is the integrator's at merge. Every number above came from `grep`/`awk`/`wc`/`od`/`git` on this worktree, and the command is named beside it. Any build I do start uses a private target dir, `export CARGO_TARGET_DIR=/d/path-tracing-target/harvest`, because `engine/.cargo/config.toml` pins one shared `D:/path-tracing-target` that two lanes linking at once cannot share — and that config is committed and not mine to edit.
- **I read the post-`Rest` law.** At my base `items::tick` is already `(body, now, fluid, ground, friction, bounce_restitution)` at `items.rs:526` with `struct Rest` at `:410` and `rest_entries` at `:935`; the branch point I measured is the newer side of that change, not the older.
- **I did not restate known work as new.** Three of my first candidates were already written down and are marked as such: `piston.tsv`'s 186 rows (`now.md:24`), the derived-table problem (`judged.md` last paragraph, `now.md:23`), and the wheel having no production caller (`now.md:11`). I withdrew one candidate of my own: `engine/law/tests/support/{json,scene,server_resources}.rs` looked unreferenced and is not — all three are live via `#[path]` (`replay.rs:1,3`, `growth_witness.rs:13`, `light_witness.rs:14`, `deviation.rs:2`). I also withdrew the judged-fraction finding above once the landed instrument showed it repaired.
- **I did not name the certificate/calendar split as a fold to execute.** It is a rename whose warrant is the map's vocabulary, and the integrator owns the vocabulary; I have named the five sites.
- **Not measured:** whether `mind`'s second reader ever produced a different answer from `world`'s (I compared code, not outputs); the CPU cost of the two mask walks (no bench run); whether the naming pass is the whole cause of the judged-fraction move at my base (I reasoned from the two numerators and `judged.md`'s stated method, and mark it as reasoning, not measurement).

## Gate

The report's gate is reproducibility: every finding's file:line was read in this worktree, and every count re-runs from the command printed beside it. No witness row, verdict or flight can move, because nothing that compiles changed. `git status` in this worktree shows one added file under `jobs/`.

The one thing the integrator must know before merging: **`law::certificate` and `plan::certify` are two unrelated type trees sharing the word the map reserves for the plan, with zero references between them — rename the law's to `calendar` (5 sites) or the composition contradicts its own vocabulary in its most-used noun.**


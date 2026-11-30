# The meter: every number the docs print, produced by a command

Lane `w9/meter`, base `d844185e`, worktree `D:\path-tracing-wt\meter`.
Three defects, one class: **a claim stated as protection before it was measured.** The fix is one
instrument that counts the whole tree, and a tripwire that fails when a doc prints a number no
command here produces.

## The line, before and after

```
before  law 17343 code lines, 26380 raw, 51 files; witnesses 9119 rows in 19 tables
after   law 28320 lines with the tests (17400 code, 10920 test), 57 files; judged 2183 of 21685 (10.1%); witnesses 9119 rows in 19 tables, floor 9119, 9 count-protected
```

Every number on the new line comes from one run of `scripts/yardstick.sh`, and both docs quote it
byte for byte (the check compares them).

| Number | Where it comes from | Why it moved |
|---|---|---|
| 28320 lines | `perl scripts/law-lines.pl --with-tests`, src + tests/ + build.rs | was 17343: the law counted without its tests. **Defect 1.** |
| 17400 code / 10920 test | the same run, three fields | the split keeps `code` from being traded for `test`; `code` is 17343 + the crate's 57-line build script |
| 57 files | `find engine/law -name '*.rs'` | was 51: tests/ and the build script are in the tree |
| `raw 26380` | — | **deleted.** It counted blank lines and comments, so it rose when you wrote prose. A meter that pays for noise is not a meter. |
| judged 2183 of 21685 (10.1%) | `perl scripts/law-judged.pl --fields` | **new. Defect 3.** src lines a table-reading test names |
| witnesses 9119 rows in 19 tables | `tests/data/*.tsv`, unchanged | no witness row was edited: **verdicts unchanged** |
| floor 9119 | `scripts/witnesses.floor` | **new:** the rows can only go up |
| 9 count-protected | `law-judged.pl`, a count assertion per table | **new:** the gap "good tables" was hiding |

Proof the counting rule did not move under existing users: `perl scripts/law-lines.pl` still prints
`17343 / 26380`, and `PER_FILE=1` prints the same per-file numbers. The new behaviour is behind
`--with-tests`, `--test-spans` and a new script.

## Defect 1 — the instrument counted only half the law

`map/principles.md` 21: *"lines are counted with the tests, and the witness rows, which are data,
never fall."* The old `law-lines.pl` removed every `#[cfg(test)]` item before counting, so deleting
a test made the number better, and moving a test out of `src/` into `tests/` made it better still.

Now: `--with-tests` prints `counted code test`; the count is every `.rs` under `engine/law` —
`src/` with its 30 `#[cfg(test)]` items, `tests/`, and `build.rs`. **Probe P9:** moving
`#[cfg(test)]` item of `boat.rs` (lines 712–1283) into `tests/zz_moved.rs` left the law at
`28320` lines. It was `28320` before and after.

The rows get a floor (`scripts/witnesses.floor`), and the check fails in both directions: below it,
"witnesses fell … rows are data, so a deletion is proven by verdicts alone, never by lowering the
floor"; above it, "raise the floor in the same commit, so the record only ever goes up" (P4, P4b).

## Defect 2 — the docs' numbers were never produced by the instrument

`scripts/yardstick.sh --check` now fails in three ways: the quoted block is stale; a numeric claim
outside the block carries no mark; or the rows left the floor.

A number in `README.md` or `map/now.md` is legal in exactly two ways:

- **quoted** — inside `<!-- yardstick -->` … `<!-- /yardstick -->`, byte-compared against the
  command's output;
- **a proposal** — the line carries `<!-- proposal -->`, which says: *no command here produces this
  number.* It is a claim (a job report's figure, a flight, a Fermi floor, a plan), kept true by its
  author, and the tripwire will not pretend otherwise.

The audited classes are the ones this defect was about: lines, code lines, files, rows, tables,
witnesses, µs/ms/ns/s, and B/entry, B/bot, B, bytes, KB, MB, GB. A bare `B` needs whitespace before
it, so `1B-bot` is a name and not a byte count (measured both ways).

### Enforced (the block, in both docs)

`28320` lines · `17400` code · `10920` test · `57` files · `2183` judged of `21685` · `10.1%` ·
`9119` rows · `19` tables · floor `9119` · `9` count-protected.

### Still proposals (16 lines, each now marked)

| Where | The numbers on it |
|---|---|
| `README.md` L6 | `0.6–0.95 µs/tick` |
| `README.md` L67 | `0.6–0.95 µs/tick`, `~0.1–0.3 µs` |
| `README.md` L69 | `16.75`, `14.70`, `5.20`, `194.5`, `~1–10 µs` — `real_time.rs` prints them, the yardstick does not |
| `README.md` L84 | `< 40 KB` — a cap, enforced by `.git/hooks/pre-commit`, not by this instrument |
| `map/now.md` L7 | `483.1 ms` (the flight's own clock) |
| `map/now.md` L8 | `782.2 ms`, `140 µs`, `0` allocated bytes |
| `map/now.md` L11 | `< 1 MB` `KitView` |
| `map/now.md` L14 | `3.60 µs`, `561,938 B` |
| `map/now.md` L17 | `0.25`, `67.6`, `65.1`, `31.4`, `37.6`, `180.8 ms` |
| `map/now.md` L25 | `63.8 µs` |
| `map/now.md` L26 | `172 µs`, `0.418 ms/tick` |
| `map/now.md` L30 | `539 ms` |
| `map/now.md` L31 | `2.20 s` |
| `map/now.md` L32 | `32.47 ms`, `0.12–0.19 ms/tick`, `32 + 20 B`/bot |
| `map/now.md` L36 | `1 µs` |
| `map/now.md` L52 | `0.12–0.19 ms/tick` |

`88 B/entry` — the offender named in the job — **is not in this tree.** It lives in
`engine/law/src/certificate.rs:81` on `w4/certificate` and `w6/certificates`. It is now an audited
class, so a doc that prints it fails; a Rust doc comment is not a doc this instrument reads, and the
honest fix for that one is a `size_of` assertion in a test that prints the number, owned by that
lane. Writing the class is what this lane can do.

## Defect 3 — "good tables" is now a number

`scripts/law-judged.pl` reproduces the method in `jobs/yarn-ball/judged.md` as a command, so the
fraction is measured on whatever tree it runs on rather than pasted from another one:

> A counted line of `engine/law/src` is judged when it sits inside a function whose name a test that
> reads a table from `tests/data/` calls. Attribution is by name, and only for a name the law
> declares once.

On this tree: **2183 of 21685 lines = 10.1%**, 11276 of them in a function body. Beside it the
table side: **9 of 19 tables** assert their row total, so a deleted row is a red build; the other
**10 are protected by nothing but their runner** (a control, not evidence).

The number is a **floor**, and two measurements bound how far below the truth it is:

- allowing a name declared more than once (`new` 25 declarations, `take` 20, `default` 20, `put` 18,
  `tick` 10) reads **3524 = 16.3%**. That variant credits the wrong declaration, so the printed
  number is the strict one;
- the blind spot is naming, not judging: the tables reach the law through `SimWorld`, whose methods
  share names with other types (`cell` 9 declarations), so wrapper-reached law reads zero. Naming the
  wrapper inside a test is free and would move the number; nothing else about the rows would change.

Probes that show the measure bites: deleting `assert_eq!(count, 270)` from `jar.rs` took
count-protected from 9 to 8 (P6); adding a call to an unjudged unique function (`tick_falling_blocks`)
took judged from 2183 to 2346 (P7); the same name in a comment moved nothing (P8).

## What can fail — probes, all run against the worktree and restored

| Probe | Result |
|---|---|
| P0 baseline | `--check` exit 0 |
| P1 one digit in the quoted block | exit 1, "quotes … but the law measures" |
| P2 an unmarked claim (`12.5 us`) | exit 1, lists the line |
| P2b the same line with `<!-- proposal -->` | exit 0 |
| P3 an unmarked `88 B/entry` | exit 1 |
| P4 rows below the floor | exit 1, the rows message |
| P4b rows above the floor | exit 1, "raise the floor in the same commit" |
| P5 empty floor file | exit 2, "the instruments printed '', so there is no line to quote" |
| P6 count assertion deleted | count-protected 9 → 8 |
| P7 a real call added | judged 2183 → 2346 |
| P8 the same name only in a comment | judged unchanged |
| P9 a `#[cfg(test)]` item moved out of src | law 28320 → 28320 |

## The map's cost, and what had to be paid for it

The cap is 40,000 bytes of `map/*.md`. At the base it read **39,721** committed (LF) — and **40,046**
in the worktree, because `core.autocrlf=true` writes CRLF while the blobs are LF. The pre-commit
hook measures the worktree, so the number it enforced was the 40,046 one: **the stated cap was
really ~39,700.** This lane stripped the CRs in its own worktree (no blob changed) so the hook now
measures the commit; the hook itself is untouched — it is shared, and the one-line fix
(`git show :"$f"` per file instead of `cat "$f"`) belongs to whoever owns `scripts/git-hooks/`.

The block grew by 80 bytes and the 12 marks by 252, against 279 of headroom, so three copies went
(Spartan: every fact held once). Nothing was measured away; each figure is still in a file:

- `map/now.md` L8: dropped `(60 samples): standing med 16.75 µs, moving med 14.70 µs, repeat med 5.20 µs`
  — the same three medians are in `README.md` L69, and the section-spine report link stays.
- `map/now.md` L26: dropped `in 4.28 MB` and `129.8 µs max observer frame` — both in `map/goal.md`'s
  L3 row.
- `map/goal.md`: `later (step 9)` → `later`. A number that named work instead of measuring it, and a
  banned "step N".

Ends at **39,991 bytes**, 9 bytes of headroom. `map/work.md`'s if-then graph gained the edge, in the
row that already governed progress numbers: *a doc number is quoted by the yardstick or a proposal*,
code `scripts/scoreboard.ps1`, `scripts/yardstick.sh`.

## What is proven, and what is not

**Proven by a running command:** the line above prints from `scripts/yardstick.sh` on the committed
tree; `--check` fails on a stale block, an unmarked number and a fallen row (P1–P5); the counts move
with the evidence (P6–P9); `cargo test --offline -p law --lib` is **101 passed, 0 failed**, and no
`engine/` file was touched, so no jar witness, replay or flight can have moved.

**Not proven, and named so it is not mistaken for covered:**

- the judged fraction is by name, not executed lines; this tree has no instrumentation. 10.1% is a
  floor with a measured ceiling at 16.3%;
- count protection is a control: a table can assert 294 rows and still pin nothing true;
- 10 of 19 tables have no count assertion at all — the gap is printed, not closed;
- `rows` counts each table's `#` header line as a row; the semantics are unchanged from before so no
  verdict moved, and it is left as it was rather than "fixed" under a green suite;
- a proposal's number has no instrument behind it, by construction. The mark says so out loud, which
  is all this lane can do about a flight time or a job report's figure.

**Commits:** `01467d3e` scripts: the meter counts the whole tree and names the judged fraction;
`22362181` scripts, map, README: a doc number is either quoted by the yardstick or a proposal; then
this report. Each commit's tree passes `scripts/yardstick.sh --check` on its own, and no `engine/`
file moved in any of them.

verdict: the law now prints one line that counts its own tests, its judged fraction and its witness floor, and both docs fail the commit that prints a number nothing produces.

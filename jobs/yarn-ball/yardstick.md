# The yardstick: a number in a doc is a span its command recorded, or it fails

Lane `w11/yardstick`, base `7c5811ad`, worktree `D:\path-tracing-wt\yardstick`, scratch tree for the
map text `D:\path-tracing-wt\yardstick-map` (detached, never committed).

Julien: *"make sure the README stops lagging behind now.md"*. The failure class is one number with
three copies and no command: `map/goal.md`'s floors table read **12.75 µs standing, 13.90 moving,
5.10 repeat**, `map/now.md` read **16.75 / 14.70 / 5.20**, and `engine/plan/tests/real_time.rs` — the
one command either doc names as its source — printed **19.60 / 19.10 / 7.80** on this machine today.
Not one of the three could be reproduced from the document.

The meter lane (`w9/meter`) built the tripwire for `README.md` and `map/now.md`: a number is either
quoted in the `<!-- yardstick -->` block, or the line says `<!-- proposal -->`. This lane extends the
same instrument to **all of `map/`**, and — the part that was missing — gives the scoreboard's own
numbers a command and a recorded reading, so the floors table can quote it instead of remembering it.

## What a number in a doc may be, now

| Shape | Written as | Kept true by |
|---|---|---|
| quoted | `<!-- meter:real-time:median.standing -->19.60 µs<!-- /meter -->` | `scripts/meters/real-time`, the command; the span must equal what it recorded |
| live | the `<!-- yardstick -->` … `<!-- /yardstick -->` block | computed on every run; compared byte for byte |
| proposal | `<!-- proposal -->` on the line | its author. It says: *no command here produces this number* |

A number in none of the three is a failure, and the failure names the file, the line, the number the
doc prints and the number the command recorded.

`scripts/meters/` holds one executable per measurement. The file **is** the command, and it carries
the last reading it printed:

- `scripts/meters/real-time` → `engine/plan/tests/real_time.rs`, 60 new goals of one living store from
  standing, while moving, asked again; µs per goal, and the bytes and law ticks each series paid.
- `scripts/meters/law-tick` → `engine/law/src/bin/bench.rs` (`cargo run --release --bin bench` from
  `engine/`, which `map/detail/engine.md` already names), 20,000 plain ticks × 7 on each of four
  roads, ns/tick.

`scripts/yardstick.sh --record NAME` runs the command and writes what it printed into that file, and
then **exits with the check's status**: a moved reading is a failure until every doc that quotes it
follows, so a number cannot move without its docs moving with it. The recording is machine truth, not
reproducible across machines: the block records its date, and the docs quote one recording.

`scripts/yardstick.debt` is what is left to convert. It holds `file<TAB>count` — how many lines of
that doc still print a number no command produces — and `file<TAB>block` — that doc's yardstick block
still quotes an older line. A count may only fall; a rise fails the commit (a stale number arrived)
and a fall fails until the record falls with it. A doc absent from the file must print no unquoted
number and quote the line exactly; that is where `README.md` stands now, and where `map/goal.md`,
`map/detail/representation.md`, `map/detail/engine.md` and `map/now.md` stand once the text below is
in. **57 doc lines remain** in the other nine files.

`scripts/witnesses.floor` = **11,414** rows: non-blank and not a `#` header line in
`engine/law/tests/data/*.tsv`. Below it, "witnesses fell … a deletion is proven by verdicts alone";
above it, "raise the floor in the same commit". The meter lane's line counted all 11,870 non-blank
lines, headers included; a header line is not a witness row, so this lane keeps the map's own
definition and the floor is 11,414 (no row was added or removed: `git diff` of
`engine/law/tests/data/` is empty).

## What the commands print on this machine today

```
$ bash scripts/yardstick.sh
law 38600 lines with the tests (20738 code, 17862 test), 102 files; judged 3753 of 24550 (15.3%); witnesses 11414 rows in 85 tables, floor 11414, 67 count-protected
```

```
$ bash scripts/yardstick.sh --meters
scripts/meters/law-tick
  recorded = 2026-11-30
  n = 7 runs of 20,000 ticks per case
  median.walk = 0.71 µs
  median.sprint-jump = 0.51 µs
  median.ceiling = 0.65 µs
  median.bumpy = 0.70 µs
  range = 0.51–0.71 µs
scripts/meters/real-time
  recorded = 2026-11-30
  n = 60 commands per series
  median.standing = 19.60 µs
  median.moving = 19.10 µs
  median.repeat = 7.80 µs
  p90.standing = 107.80 µs
  p90.moving = 24.50 µs
  gap.standing = 0.292 order
  gap.moving = 0.281 order
  gap.repeat = 0.892 order
  refused = 0 of 60
  first = 182.00 µs
  first.allocated = 11,603 B
  standing.allocated = 0 B
  moving.allocated = 0 B
  repeat.allocated = 0 B
  standing.law_ticks = 0
  moving.law_ticks = 0
  repeat.law_ticks = 0
```

The `real_time` medians on this machine, same test, three runs of the day: `19.60 / 22.20 / 9.00`,
then `19.30 / 18.55 / 4.90`, then the recorded `19.60 / 19.10 / 7.80` (that run's p90 was 107.80 µs). The spread is the shared machine, not the law; the *median* is the doc's number and the
block's date is what says which run it is. `law-tick`'s medians moved between 0.42 and 1.18 µs across
the day's runs for the same reason. A reading is a reading; the drift this lane kills is a doc that
quotes a run nobody can find.

## The gate

`--check` fails a hand-edited number and names the file and the number. In a scratch worktree with
the text below applied, `bash scripts/yardstick.sh --check` is green; one digit changed by hand in
`map/goal.md`:

```
$ perl -i -pe 's{-->19\.60 µs<}{-->12.75 µs<}' map/goal.md
$ bash scripts/yardstick.sh --check ; echo "rc=$?"
yardstick: a doc prints a number its command does not:
  map/goal.md:36: prints "12.75 µs" for meter:real-time:median.standing, but the command recorded "19.60 µs"
rc=1

$ git add map/goal.md && bash scripts/git-hooks/pre-commit ; echo "hook rc=$?"
yardstick: a doc prints a number its command does not:
  map/goal.md:36: prints "12.75 µs" for meter:real-time:median.standing, but the command recorded "19.60 µs"
yardstick: this commit moves a number and leaves a doc that quotes it disagreeing.
hook rc=1
```

`bash scripts/yardstick-selftest.sh` builds a fixture tree (a hand-written law, one table, one stub
meter, two docs) and runs the gate on purpose — **15 probes, 15 pass**:

```
  ok    P0  a tree where every number is quoted or a proposal
  ok    P1  a hand-edited number in map/goal.md names the file and the number
  ok    P1b the same hand-edit in README.md is named too
  ok    P2  an unmarked number in README.md fails
  ok    P2b the same line carrying <!-- proposal --> passes
  ok    P3  a span naming a reading that does not exist fails
  ok    P4  a new unmarked number in a debt doc raises the debt and fails
  ok    P4b marking it <!-- proposal --> passes with the debt as recorded
  ok    P5  a deleted witness row falls below the floor
  ok    P6  re-recording a changed command leaves the docs stale, and fails
  ok    P7  a new line of the law makes the quoted line stale
  ok    P8  a stale block is named, with the line the law measures
  ok    P8b the debt may record that block as stale, and then the tree passes
  ok    P8c the recorded block may not stay recorded once it agrees
  ok    P8d dropping the record leaves the fixture green
```

### The commit path

`scripts/git-hooks/pre-commit` runs `scripts/yardstick.sh --check-staged` when a commit touches
`README.md`, `map/`, `engine/law/` or `scripts/`: it fails on the docs *this commit* moves, and
prints, without failing, what an earlier commit left behind. That distinction is the whole point —
a branch cannot be blocked by a doc another lane left stale, and it cannot land a number that its own
docs do not follow. `scripts/git-hooks/commit-msg` keeps its own duties (`Map:` when `engine/`
moves, net lines, `Bought:`) and no longer runs the whole-tree check twice.

**Refused: I did not install the hooks into the shared `.git/hooks` of
`C:/Users/PASCAL/Desktop/path tracing`.** That is every lane's commit path, and changing it for
everyone is the integrator's call. Run `scripts/install-hooks.sh` once to enable it; until then the
gate is `scripts/yardstick.sh --check`, which is what a merge runs anyway.

## The replacement text

Four files, 33 lines changed, and one line per file added or dropped in `scripts/yardstick.debt`.
Nothing else in `map/` moves: no witness row, no table, no verdict.

The blocks below are `git diff` against `7c5811ad`, produced and verified in a scratch worktree
(working tree only, never committed) and shipped whole as [`yardstick-map.patch`](yardstick-map.patch):
apply it on this branch and `scripts/yardstick.sh --check` comes back green. The blocks below elide
long lines with `…`; the patch does not. On your tree the **line**
(the block's one line) will print its own numbers — 39,118 lines there against 38,600 here. The
instrument compares it byte for byte, so run `bash scripts/yardstick.sh` after merging and paste what
it prints: `--check` names the doc that still quotes the other tree's line, which is exactly what
happened to me and why `map/now.md` carries a `block` record on my branch.

### `map/goal.md`

```diff
@@ -22,7 +22,7 @@
-| thinking per new command (standing, moving), p50 and p99 | `engine/plan/tests/real_time.rs` |
+| thinking per new command (standing, moving), p50 and p90 | `engine/plan/tests/real_time.rs` |
@@ -36,7 +36,7 @@
-| a new command on flat ground | ~1–10 µs | 12.75 µs standing, 13.90 µs moving (median, 0 B warm alloc); first on a ground 194.5 µs | ~0.11 order |
-| the same command asked again | ~1 µs | 5.10 µs (0 B alloc, 0 law ticks) | ~0.71 order |
-| a click to the bot's first input, in his game | ~1 tick | `track run` command to first input `8–15` ticks (`360–726 ms`, RCON preparation included; disk `plan-track` 2.4–3.4 s) | ~0.9–1.2 orders |
-| a law tick | 0.1–0.3 µs | 0.62 µs straight, 1.09 µs floored on the `16³` sections | ~0.3–0.6 order |
-| a new joint pattern | ~12 ms, once | 20.7–307 ms per track cold; 1.01 s across 11 shared-store tracks | ~0.2–1.4 orders |
-| 10⁴ bots deciding | ~0.03 core | — | — |
-| 10⁹ bots (ES Form-P + 10⁶ scars, offline probe) | L3 resident, O(1) edit split, < 1 ms observer frame | 4.28 MB (0.0045 B/bot), 172 µs split, 129.8 µs max frame | offline; server flight pending |
+| a new command on flat ground | ~1–10 µs | <!-- meter:real-time:median.standing -->19.60 µs<!-- /meter --> standing, <!-- meter:real-time:median.moving -->19.10 µs<!-- /meter --> moving (median of 60 new goals, <!-- meter:real-time:standing.allocated -->0 B<!-- /meter --> allocated); first on a ground the store has never seen <!-- meter:real-time:first -->182.00 µs<!-- /meter --> | <!-- meter:real-time:gap.standing -->0.292 order<!-- /meter --> | <!-- proposal -->
+| the same command asked again | ~1 µs | <!-- meter:real-time:median.repeat -->7.80 µs<!-- /meter --> (<!-- meter:real-time:repeat.allocated -->0 B<!-- /meter --> alloc, <!-- meter:real-time:repeat.law_ticks -->0<!-- /meter --> law ticks) | <!-- meter:real-time:gap.repeat -->0.892 order<!-- /meter --> | <!-- proposal -->
+| a click to the bot's first input, in his game | ~1 tick | `track run` command to first input `8–15` ticks (`360–726 ms`, RCON preparation included; disk `plan-track` 2.4–3.4 s) | ~0.9–1.2 orders | <!-- proposal -->
+| a law tick | 0.1–0.3 µs | <!-- meter:law-tick:range -->0.51–0.71 µs<!-- /meter --> per player tick (bench medians: walk <!-- meter:law-tick:median.walk -->0.71 µs<!-- /meter -->, sprint-jump <!-- meter:law-tick:median.sprint-jump -->0.51 µs<!-- /meter -->, under a ceiling <!-- meter:law-tick:median.ceiling -->0.65 µs<!-- /meter -->, bumpy <!-- meter:law-tick:median.bumpy -->0.70 µs<!-- /meter -->); the `16³` spine's floored `1.09 µs` is a job report's figure, with no command behind it | ~0.3–0.6 order | <!-- proposal -->
+| a new joint pattern | ~12 ms, once | 20.7–307 ms per track cold; 1.01 s across 11 shared-store tracks | ~0.2–1.4 orders | <!-- proposal -->
+| 10⁴ bots deciding | ~0.03 core | — | — | <!-- proposal -->
+| 10⁹ bots (ES Form-P + 10⁶ scars, offline probe) | L3 resident, O(1) edit split, < 1 ms observer frame | 4.28 MB (0.0045 B/bot), 172 µs split, 129.8 µs max frame | offline; server flight pending | <!-- proposal -->
```

Why each row reads as it does:

- rows 1 and 2 **quote the scoreboard**. Their `Measured` cell and their `Gap` cell are the command's
  own text; the Fermi floor on the left and the two rows that have no command (a `track run`'s first
  input, the joint ladder, the bot-count rows) carry `<!-- proposal -->`, and say so rather than
  pretending.
- row 4 (a law tick) **quotes the bench**, which the map already names as the way to regenerate it.
  The `16³` spine's `1.09 µs` was measured by one job and no command in this tree reproduces it, so
  the cell says that in words; it is a gap for the lane that owns the spine, not a number to keep
  quoting.
- the scoreboard row above the table said the `real_time` test prints `p50 and p99`. It prints
  `min, median, p90, max`. One word, and the doc no longer describes an instrument it does not have.

### `map/detail/representation.md`

```diff
@@ -13,7 +13,7 @@
-  | compiling the vocabulary, once per pattern | about 4 core-hours at 0.5 µs per tick, done in idle time |
+  | compiling the vocabulary, once per pattern | about 4 core-hours at 0.5 µs per tick, done in idle time | <!-- proposal -->
@@ -15,7 +15,7 @@
-  | fields for 10² goals | about 1 s in total |
+  | fields for 10² goals | about 1 s in total | <!-- proposal -->
@@ -19,7 +19,7 @@
-  | the server | about 3 ms per tick with one mind and lazy bots, against about 300 ms naive |
+  | the server | about 3 ms per tick with one mind and lazy bots, against about 300 ms naive | <!-- proposal -->
@@ -23,7 +23,7 @@
-- **Thinking floors** … Inputs: the law's tick 0.6–0.95 µs; an arc certificate about 0.7 µs; a memory miss about 80 ns; a new joint pattern about 10³ verifications × 12 ticks ≈ 12 ms of one core; the gait 4.276 blocks per 12 ticks. Derivations: `jobs/unified-plan/plan.md` section 7.
+- **Thinking floors** … Inputs: the law's tick <!-- meter:law-tick:range -->0.51–0.71 µs<!-- /meter -->; an arc certificate about 0.7 µs; a memory miss about 80 ns; a new joint pattern about 10³ verifications × 12 ticks ≈ 12 ms of one core; the gait 4.276 blocks per 12 ticks. Derivations: `jobs/unified-plan/plan.md` section 7. <!-- proposal -->
@@ -27,11 +27,11 @@
-  | one million blocks, plain, bare legs, Peaceful | about 5 µs (one label, one memo, about 20 binade events, a two-yaw count) | 12.75–13.90 µs warm (5.10 µs repeat, 0 B alloc); `straight800` 140 µs first, 6.0 µs repeat |
-  | his 21 tracks | 10–100 µs warm; 12 ms per new joint pattern, once | 782 ms total across 16 bare-legs tracks (3.8–1,422 µs repeat); 1.01 s across 11 shared-store tracks |
-  | `hardtrack` (easy-medium by his ruling, S166) | 0.5–1 ms warm; cold learning fits inside its 260-tick first ladder | T = 583 in 0.23 s |
-  | 10⁴ varied blocks | first word about 100 µs; planning outruns the body by about 3×10⁵ | not run |
-  | 10⁴ bots | 0.03 core; 240 KB hot | — |
+  | one million blocks, plain, bare legs, Peaceful | about 5 µs (one label, one memo, about 20 binade events, a two-yaw count) | <!-- meter:real-time:median.standing -->19.60 µs<!-- /meter --> standing, <!-- meter:real-time:median.moving -->19.10 µs<!-- /meter --> moving, <!-- meter:real-time:median.repeat -->7.80 µs<!-- /meter --> asked again with <!-- meter:real-time:repeat.allocated -->0 B<!-- /meter --> allocated; `straight800` 140 µs first, 6.0 µs repeat | <!-- proposal -->
+  | his 21 tracks | 10–100 µs warm; 12 ms per new joint pattern, once | 782 ms total across 16 bare-legs tracks (3.8–1,422 µs repeat); 1.01 s across 11 shared-store tracks | <!-- proposal -->
+  | `hardtrack` (easy-medium by his ruling, S166) | 0.5–1 ms warm; cold learning fits inside its 260-tick first ladder | T = 583 in 0.23 s | <!-- proposal -->
+  | 10⁴ varied blocks | first word about 100 µs; planning outruns the body by about 3×10⁵ | not run | <!-- proposal -->
+  | 10⁴ bots | 0.03 core; 240 KB hot | — | <!-- proposal -->
@@ -58,7 +58,7 @@
-- **Why the vocabulary is small** … A sprint-jump is a 12-tick cycle at 7.127 m/s; …
+- **Why the vocabulary is small** … A sprint-jump is a 12-tick cycle at 7.127 m/s; … <!-- proposal -->
@@ -60,7 +60,7 @@
-  - Evidence (the probe beside the law): 54 tiny feedback programs give 10–15 attractors per ground type. Among them, unnamed, are the head-hitter (9.734 m/s, period 3) and the ice tunnel (19.345 m/s). …
+  - Evidence (the probe beside the law): … <!-- proposal -->
@@ -108,7 +108,7 @@
-- **It deforms the light cone:** water lets you go down at 78 m/s and up at swimming speed; pearls carry you 50 blocks in about 3 s.
+- **It deforms the light cone:** … <!-- proposal -->
@@ -173,7 +173,7 @@
-- **Momentum's memory is derived.** … 53 bits ÷ 2.4 ≈ 22 cycles ≈ 268 ticks, against 263 measured. …
+- **Momentum's memory is derived.** … <!-- proposal -->
@@ -186,7 +186,7 @@
-- *Killed if:* … costs more cold thinking than a new joint pattern's floor (~12 ms, [goal.md](../goal.md)).
+- *Killed if:* … costs more cold thinking than a new joint pattern's floor (~12 ms, [goal.md](../goal.md)). <!-- proposal -->
@@ -190,7 +190,7 @@
-- **Wormholes** … a portal is an edge that exists once built: 80 ticks of wait, an 8:1 chart, a debt on both sheets; …
+- **Wormholes** … <!-- proposal -->
```

**The `+` lines for 58, 60, 108, 173, 186 and 190 are the same text as the `-` lines with
` <!-- proposal -->` appended**, and nothing else: the `…` above is my elision, not the file's
content. The only lines whose wording changes are 13, 15, 19, 23 and 27–31 (the marks on 13/15/19 add
nothing else; 23 and 27 quote the meter; 27–31 keep every digit they had and add the mark). Every
`+` line, whole, is in [`yardstick-map.patch`](yardstick-map.patch): it prints each changed line with
context and nothing elided.

### `map/detail/engine.md` (one line, kept separate because the job names two files)

```diff
@@ -11,7 +11,7 @@
-**Speed.** The law costs about 0.6–0.95 µs per player tick on one core of the 7800X3D: median 590–940 ns across walking, sprint-jumping, under a ceiling and bumpy ground (regenerate with `cargo run --release --bin bench` from `engine/`). That's about 5×10⁴ real time, bit-identical, against a Fermi floor of about 0.1–0.3 µs. Choosing what to simulate stays the larger lever.
+**Speed.** The law costs <!-- meter:law-tick:range -->0.51–0.71 µs<!-- /meter --> per player tick on one core of the 7800X3D: the median across walking, sprint-jumping, under a ceiling and bumpy ground, printed by `scripts/meters/law-tick` (`cargo run --release --bin bench` from `engine/`). That's about 5×10⁴ real time, bit-identical, against a Fermi floor of about 0.1–0.3 µs. Choosing what to simulate stays the larger lever. <!-- proposal -->
```

### `map/now.md`

```diff
@@ -9,1 +9,1 @@
-  law 20681 code lines, 31745 raw, 71 files; witnesses 11414 rows in 85 tables
+  law 38600 lines with the tests (20738 code, 17862 test), 102 files; judged 3753 of 24550 (15.3%); witnesses 11414 rows in 85 tables, floor 11414, 67 count-protected
@@ -11,1 +11,1 @@
-- **The wheel is built and unoccupied.** … a stranger's edit wakes none. No production path holds one yet: …
+- **The wheel is built and unoccupied.** … a stranger's edit wakes none. No production path holds one yet: … <!-- proposal -->
@@ -12,1 +12,1 @@
-- **The certificates exist as numbers, not as a faster tick.** 58 entries for the item at rest, 8 for the phases, one deadline per sensor, a drawn wake for fire. The tick is unchanged: 0.62 µs straight, 1.09 µs on the section spine, 0.1–0.3 µs the floor; `perf_core` is unmeasured, and `real_time` reads 16.75 standing / 14.70 moving / 5.20 repeat µs per new command. …
+- **The certificates exist as numbers, not as a faster tick.** 58 entries … a drawn wake for fire. The tick is unchanged: 0.62 µs straight, 1.09 µs on the section spine, 0.1–0.3 µs the floor (job report figures, no command here); `perf_core` is unmeasured, and `real_time` reads <!-- meter:real-time:median.standing -->19.60 µs<!-- /meter --> standing / <!-- meter:real-time:median.moving -->19.10 µs<!-- /meter --> moving / <!-- meter:real-time:median.repeat -->7.80 µs<!-- /meter --> asked again, per new command. <!-- proposal --> …
@@ -13,1 +13,1 @@
-- **What the law holds** (20,681 code lines, 11,414 witness rows in 85 tables): …
+- **What the law holds** (counted in the block above): …
@@ -14,1 +14,1 @@
-- **The instrument** (the meter lane, branch `w9/meter`): the yardstick counts the law **with its tests** (28,320 lines: 17,400 code, 10,920 test), prints the **judged fraction** (2,183 of 21,685, 10.1 %), … It lands together with `law-lines.pl --with-tests`.
+- **The instrument** ([`yardstick.sh`](../scripts/yardstick.sh), [`law-lines.pl`](../scripts/law-lines.pl), [`law-judged.pl`](../scripts/law-judged.pl), [`meters/`](../scripts/meters/)): the law is counted **with its tests**, so moving a test cannot shrink the number; the witness rows are a floor, a row leaving fails and a row arriving fails until the floor rises; the judged fraction prints beside the count of tables only a row-count assertion protects, a control and not evidence; and a number in a doc stands between a `meter:source:key` marker and a `/meter` marker, byte-equal to what the command in `scripts/meters/` recorded, or it carries the `proposal` mark and says no command here produces it. The lines that are neither are counted in `scripts/yardstick.debt`, which may only fall.
@@ -21,1 +21,1 @@
-3. **The dense order.** … (an item at rest, wheel against stepping, eleven fields at every one of 6,000 ticks) and for no other. …
+3. **The dense order.** … and for no other. … <!-- proposal -->
@@ -22,1 +22,1 @@
-4. **The judged fraction.** 10.1 % of the law's lines sit in a function a table-reading test names, …
+4. **The judged fraction.** The fraction in the block above (judged of counted src lines) is the share of the law that sits in a function a table-reading test names, …
@@ -33,1 +33,1 @@
-| `calendar::Wheel` and its entries | `Flying` offline | zero wake-ups, 100,000 ticks; no world holds it yet |
+| `calendar::Wheel` and its entries | `Flying` offline | zero wake-ups, 100,000 ticks; no world holds it yet | <!-- proposal -->
@@ -34,1 +34,1 @@
-| The world's laws (…) | `Sketch` to `Flying` per file | jar rows in 85 tables; one machine's sparse/dense equality |
+| The world's laws (…) | `Sketch` to `Flying` per file | jar rows in 85 tables; one machine's sparse/dense equality | <!-- proposal -->
```

Every `…` in this section is an elision of mine; the changed lines are exactly those above. The
block's line is the only tree-specific one — paste your tree's.

### `scripts/yardstick.debt` (in the same commit, or the check fails)

```diff
-map/detail/engine.md	9
+map/detail/engine.md	8
-map/detail/representation.md	15
-map/goal.md	6
-map/now.md	7
-map/now.md	block
```

`map/now.md`'s `block` record is the one my branch carries because the line moved on a base that
still quotes the oldest line. Once the line above is pasted, it must go, and the check says so.

## What I changed on this branch

| File | Net lines | What |
|---|---|---|
| `scripts/yardstick.sh` | +274 / −16 | the instrument: three legal shapes, `--check` over all of `map/` + `README.md`, `--record`, `--meters`, `--check-staged` |
| `scripts/yardstick-docs.pl` | +94 | the doc scan: span equality, unknown readings, unclosed spans, unmarked numbers, per file and line |
| `scripts/meters/real-time` | +92 | the scoreboard's command and its recorded reading |
| `scripts/meters/law-tick` | +39 | the law's tick command and its recorded reading |
| `scripts/yardstick.debt` | +32 | what is left to convert, and the stale-block records |
| `scripts/yardstick-selftest.sh` | +174 | the gate on purpose, 15 probes |
| `scripts/witnesses.floor` | +1 | 11,414 |
| `scripts/law-judged.pl` | +189 | from `w9/meter`, unchanged (`--fields` used by the line) |
| `scripts/law-lines.pl` | +25 / −8 | from `w9/meter`, unchanged (`--with-tests`, `--test-spans`) |
| `scripts/git-hooks/pre-commit` | +15 / −4 | map shape + `--check-staged` |
| `scripts/git-hooks/commit-msg` | +6 / −6 | its own duties; the yardstick gate moved to `pre-commit` |
| `README.md` | +7 / −7 | quotes the line and the two meters; five marked proposals |

Nothing under `engine/`, `bot/`, `server-mod/` or `map/` was touched: net lines of code 0, and
`git diff --stat 7c5811ad HEAD -- engine bot server-mod map` is empty.

## Measured, and what it cost

- `bash scripts/yardstick.sh --check` on this branch: exit 0 with `map/now.md`'s block recorded as
  debt; with the text above applied, exit 0 at **57 doc lines of debt and 0 stale blocks**.
- the gate: exit 1, `map/goal.md:36: prints "12.75 µs" … but the command recorded "19.60 µs"` (the
  same message from `pre-commit`).
- `bash scripts/yardstick-selftest.sh`: 15 passed, 0 failed.
- `real_time`, 60 goals per series, release, 2 jobs, private target dir
  (`CARGO_TARGET_DIR=/d/path-tracing-target/yardstick`): the block above. One run is a minute of one
  core; the build of `engine/plan` was 1 m 28 s from cold.
- `bench`: 13 s build, ~10 s run, four roads × 7 × 20,000 ticks.
- the map text: `cat map/*.md` reads 35,934 bytes against the 40,000 cap (it was 34,095), and the
  pre-commit shape check (cap, present tense, links) passes in the scratch tree.

## Not proven, refused, and where the gap is named

- **Percentages are not audited.** The class list is ticks, µs/ns/ms/s, orders, m/s, bytes
  (B, B/entry, B/bot, bytes, KB, MB, GB), and lines/files/rows/tables/witnesses, plus `T = n`.
  `10.1 %` in `map/now.md` item 4 was exactly the drift class and the class list missed it; I removed
  that copy by pointing at the block, but `map/detail/benchmarks.md` and `scales.md` still print
  percentages, and a stale one there fails nothing. Adding `%` is a one-line change to
  `yardstick-docs.pl` that raises the debt by those lines; it is a decision for the map's owner, so it
  is named here rather than taken.
- **Bare numbers are not audited.** `map/detail/representation.md` prints the law's steady gaits as
  "2.80, 7.84, 5.10, 8.72" with no unit on each, so no scan sees them. `T = 583` is audited; `T 583`
  is not.
- **The proposals are still unproduced.** `map/goal.md`'s joint ladder, first-input latency, bot-count
  rows and `10⁹`-bot probe numbers have no command in this tree: `lab/maps` is empty here, so
  `plan-track` cannot run, and `jobs/es-1b-probe` is a job crate outside the engine. The marks say
  so. The `16³` spine's `1.09 µs` has no command either, and its row now says that in words.
- **`Speeds.java` has no runner here.** `map/detail/engine.md` says to run `java lab/numbers/Speeds.java`;
  this machine has no JVM (`which java` is empty), so every speed in the map is a proposal. A meter for
  it is one command on a machine with a JDK.
- **The readings are not reproducible across machines or load.** They are recordings with a date.
  `--record` earns a new one and fails the commit until the docs follow.
- **The hooks are not installed** (see above). Until `scripts/install-hooks.sh` runs, a commit is
  guarded only by the installed `commit-msg` hook, which checks the whole tree when `README.md`,
  `map/now.md`, `engine/law/` or `scripts/yardstick.sh` moves — it does not look at `map/goal.md`.
- **I did not touch the map.** No witness row, no table, no verdict, no `#[test]`, no `#[allow]`; a
  deletion is proven by verdicts alone, and no verdict moved because no Rust file changed.

## Commits

```
fe70db60 yardstick: a doc's number is a span its command recorded, or it fails
90944a21 meter: the real_time series report what every command of the series allocated and ticked
         yardstick: the report, the map text it hands over, and the patch that applies it  (this one)
```

Each tree passes `scripts/yardstick.sh --check` on its own. The third carries
[`yardstick-map.patch`](yardstick-map.patch), which is not part of any tree's `map/`: it is the text
for the integrator to apply, and applying it to this commit in a scratch worktree gives exit 0 with 57
lines of debt and no stale block (verified).

verdict: a number in `map/` or `README.md` is now the text a command printed, or it says it is a
proposal, or the commit that prints it fails and names the file and the number — and the floors table
quotes the scoreboard, so the three copies of the thinking number are one.

## The one thing the integrator must know

**The block's line is the only thing in this patch that your tree must compute for itself:** run
`bash scripts/yardstick.sh` after merging and paste its line into `README.md` and `map/now.md` (mine
prints 38,600 lines; yours printed 39,118 before this lane; the check will name whichever doc still
quotes the other). Then apply [`yardstick-map.patch`](yardstick-map.patch) — four `map/` files and
the `scripts/yardstick.debt` lines that fall with them — and `--check` comes back green at 57 lines of
recorded debt and no stale block. If the line you paste differs from mine, the only other edit is that
`map/now.md`'s `block` record goes with it, which the patch already does.

# Lane v1-versions: a version is data plus scars

Goal: a Minecraft version is one directory of generated tables plus one table of scars. 26.3 builds
and tests from data alone; 26.4 should cost extraction + diff + scars, not hand re-reads.

Worktree `D:/path-tracing-wt/v1-versions` (branch `v1-versions`). Jars extracted under
`D:/path-tracing-target/v1-versions/jar/` (bundler inner jars + loot tables), never in the repo.

## Step 1 — 26.3 builds (commit 1)

`engine/law/build.rs` picks the data dir by `PATHTRACING_MC_VERSION`: empty or `26.2` reads
`engine/world/data/` (the root tables), any other `x.y` reads `engine/world/data/x.y/`. The 26.3
directory lacked `loot.tsv`, so the 26.3 build failed at `engine/law/src/items.rs:636`
(`include_str!(PATHTRACING_DATA_DIR/loot.tsv)`, os error 2) — the hole the Opus review predicted.

Generated `engine/world/data/26.3/loot.tsv` with the same extractor as 26.2's,
`perl engine/world/tools/loot.pl <unpacked jar>/data/minecraft/loot_table/blocks`, run against the
26.3 inner server jar (`D:/path-tracing-target/v1-versions/jar/26.3/`). The extractor was validated
first: run against the 26.2 inner jar it reproduces the checked-in `engine/world/data/loot.tsv`
byte-for-byte (1,003 rows, 110 named unmodelled).

26.3's table: 1,186 rows, 15 named unmodelled (26.2: 1,003 rows, 110 unmodelled). The jar's 26.3
loot tables dropped the `block_state_property` conditions and drawn `set_count`s 26.2 had (96 of
26.2's refusals are gone: doors and crops now drop unconditionally, e.g. `minecraft:acacia_door`
1 stack, `minecraft:wheat` 2 stacks `wheat|wheat_seeds`); the remaining refusals are `no pools`
(14) and one `entry dynamic` (`decorated_pot`).

26.3 `cargo test --release --no-fail-fast` on this commit's tree: 802 passed, 11 failed, 8 ignored
(26.2 on the same tree: 813 passed, 0 failed). Full log: `D:/path-tracing-target/v1-versions/test-26.3-full.log`.
**None of the 11 is a real behaviour version difference**; they classify into three groups:

- **9 failures, one extraction artifact** (not a jar difference): `jar_states_expose_expected_capabilities`
  and the eight stroll/wander mob witnesses (`mob_witness.rs`, `mob_calendar.rs`, `one_world.rs`).
  26.3's default `isSuffocating` predicate changed from `blocksMotion() && isCollisionShapeFullBlock`
  to `is(#causes_suffocation) && isCollisionShapeFullBlock` (`BlockBehaviour$Properties`
  `lambda$new$5`, bytecode compared on both jars; `blocksMotion()` no longer exists in 26.3).
  `ModelTable.java` extracts with runtime tags unbound (`Bootstrap.bootStrap()` binds no tags —
  probed: `stone.is(blocks_motion)` is false on 26.2 too), so the 26.3 `models.tsv` `suffocating`
  bit reads false for blocks that do suffocate in game. Verified against the jar's own data:
  `causes_suffocation.json` is `["#minecraft:blocks_motion"]` and stone is in that closure
  (1,000 entries), so real 26.3 behaviour equals 26.2. The law reads `isSolidRender` off this bit
  (the mob witnesses say so in their own comments), which is why every stroll point moved.
  Fix, named not done: the extractor must answer tag-based predicates from the tag JSON (its own
  `loadTag`, as it already does for CLIMBABLE/FENCES) or bind runtime tags before extracting, then
  regenerate the 26.3 tables. Regenerating the law-26.3 lane's tables is the integrator's call.
- **1 failure, the known 26.3 modeling gap**: `sim::rollback_tests::rollback_mixed_world_nested_is_bit_exact`
  builds with a `shulker_box` state, which the 26.3 tables refuse as `non-local shape` (the palette
  carries no lid progress) — documented in `jobs/law-26.3/report.md`.
- **1 failure, fixture environment**: `the_portal_step_runs_on_the_engine_world` loads the
  checked-in 4903 world and the 26.3 law refuses it (`law models have DataVersion 5023, world has
  4903`); the 26.3 suite needs the 5023 fixture in `PATHTRACING_TRACK_WORLD` (per the port report).

## Step 2 — no src reads unversioned data (commit 2)

Three `include_str!`/`include_bytes!` of `tests/data` from src moved to `PATHTRACING_DATA_DIR`, each
table now generated per version into `engine/world/data/<ver>/` by an extractor in
`engine/world/tools/` (26.2's lives at the data root, as build.rs selects):

| Table | src reader | Extractor | 26.2 output vs the table it replaces | 26.3 vs 26.2 |
|---|---|---|---|---|
| `mob_kinds.tsv` | `mob.rs` `KIND_TABLE` | `ModelTable.java --mob-kinds` | byte-identical | only the 12 `# source: jar 26.2`→`26.3` cite lines; all 90 kind rows identical |
| `shapes.tsv` | `shapes.rs` `known_disagreements` corpus | `ShapeCorpus.java` (new) | byte-identical (1,024 rows) | only the header cite line; all rows identical |
| `daylight.tsv` | `redstone.rs` `daylight_certificate` | `DaylightCertificate.java` (new) | all 29 rows byte-identical; the header prose differs (below) | only the header cite lines; all rows identical |

The daylight header differences, explained: (1) the checked-in header cites
`DaylightDetectorBlock.updateSignalStrength 0-127`, a hand-written cite of the arithmetic prefix (the
yarn-ball audit flagged it: the method runs to 148); the generated cite names the method's whole
body from the classfile, like every other table's cite — `0-148` on 26.2, `0-147` on 26.3 (26.3's
body is one byte shorter; the arithmetic itself is instruction-identical between the jars).
(2) The checked-in header's port reference `redstone.rs:461-476` is stale (those lines are now
comparator code; the port moved to `daylight::update_signal_strength`), so the generated header
names the item instead of a line number — a generated file should not carry a hand-maintained line
reference that goes stale on the next edit.

`ShapeCorpus.java` regenerates the `intersections.tsv`/`shapes.tsv` pair from one seeded draw
stream (`new Random(262)`, intersections first), the corpus `engine/probes/JarOracle.java` first
drew; run against the 26.2 runtime it reproduces both checked-in tables byte-for-byte, which also
proves the server inner jar and the client jar agree for this corpus. `DaylightCertificate.java`
marches the law's `daylight_schedule::schedule` (one sine-table entry a step, one full turn) with
the strength arithmetic going through the jar's own `Mth.cos`/`Mth.clamp` and the law's
`math::round`; its 29 rows match the checked-in certificate bit-for-bit.

`models.ps1` now compiles and runs all three extractors per selected version into the data
directory (and still refreshes the 26.2 `tests/data` witness copies `mob_witness.rs`/`jar.rs` read).
The `tests/data` copies stay: `scripts/port.map.tsv` and `engine/law/tests/data/judge.tsv` name
them, and both are outside this lane's touch list. That duplication is the remaining work below.

Also observed, not changed (out of the named scope): `engine/plan/src/bin/plan-track.rs:29` reads
`engine/world/tests/fixtures/tracks.txt` at compile time — a track-name list, not jar data.

## Step 3 — scars are rows (commit 3)

`basis::sweep::Delta`'s per-release struct literals (`MC_26_2`/`MC_26_3`) and `DATA_VERSION_26_3`
are gone. One scar table, `SCARS` in `engine/law/src/basis/sweep.rs`, holds one row per flag —
`flag`, `since: DataVersion`, `method` (the jar method whose control flow changed) — and
`Delta::at(v)` is `v >= since` per row, looked up by flag (a flag with no row fails the build).
26.2 (4903) plays every row off; every row so far starts at 26.3 (5023). A release adds a row, not
a struct literal.

The inline scar at `portal.rs` (`DATA_VERSION == 5023`, the spectator exit-portal refusal) moved
into the table as a fifth flag, `spectator_portal_refused` (`NetherPortalBlock.getExitPortal`), and
`portal.rs` reads `BUILD_DELTA.spectator_portal_refused`. The witness test
`engine/law/tests/delta_26_3_witness.rs` drives `Delta::at(4903)`/`Delta::at(5023)` and checks each
row flips at its own `since`.

After this, no file in `engine/law/src` but the scar table compares a data version (grepped:
`cell.rs` only defines `DATA_VERSION` by reading `version.txt`; `pearl.rs` passes it to
`Delta::at`). `engine/world/src/snapshot.rs` and `region.rs` still compare DataVersions — those
admit world file formats (palette encoding, level.dat), data plumbing rather than jar behaviour;
moving them into the scar table would misstate what they are. Flagged for the integrator.

## Step 4 — per-version verdicts (commit 4)

`oracles/nature/judge.sh` selects the version by `NATURE_VERSION` (default 26.2), the same variable
`nature.sh` selects the jar by: the law builds with `PATHTRACING_MC_VERSION=$version` and the
ratchet's baseline is `verdicts.txt` for 26.2, `verdicts-26.3.txt` (new, empty) for 26.3, beside it.
The work directory is per version too (`judge-<lane>-<version>`). The 26.3 corpus was NOT run in
nature (that is the integrator's); the selection was smoke-tested without running it:

- `NATURE_VERSION=26.4 bash oracles/nature/judge.sh` → exit 2, `judge: NATURE_VERSION is 26.2 or 26.3, not 26.4`.
- `NATURE_VERSION=26.3 bash -x oracles/nature/judge.sh zzz-no-such-scenario` → xtrace shows
  `version=26.3` and `base=.../oracles/nature/verdicts-26.3.txt`, then exit 2 at the filter check —
  before `nature.sh` or the cargo build, so no 26.3 trace was computed (the 26.3 work directory
  holds only the regenerated corpus).

The command for the integrator:

```bash
NATURE_VERSION=26.3 bash oracles/nature/judge.sh            # judge against the empty 26.3 baseline
NATURE_VERSION=26.3 bash oracles/nature/judge.sh --accept   # write verdicts-26.3.txt
```

## Gates run

- Commit 1 (26.3 loot.tsv): `bash oracles/nature/judge.sh` → `judged: INERT 8 PASS 547 FAIL 65; rose 0, fell 0`;
  `cargo test --release` (26.2) → 813 passed, 0 failed, 8 ignored; 26.3 build compiles and its full
  suite ran (11 failures classified above). Log: `D:/path-tracing-target/v1-versions/judge-gate1.log`,
  `test-26.2-gate1.log`, `test-26.3-full.log`.
- Commit 2 (per-version tables + includes): judge.sh → `rose 0, fell 0`; 26.2 `cargo test --release`
  → 813 passed, 0 failed (identical to commit 1: the new tables are byte-identical to what src read
  before); 26.3 `cargo build --release` → Finished. Logs: `judge-gate2.log`, `test-26.2-gate2.log`,
  `build-26.3-gate2.log`.
- Commit 3 (scar table): judge.sh → `rose 0, fell 0`; 26.2 `cargo test --release` → 813 passed,
  0 failed (the refactor is behaviour-identical at 4903: every row off, portal scar off); 26.3
  `cargo build --release` → Finished. Logs: `judge-gate3.log`, `test-26.2-gate3.log`,
  `build-26.3-gate3.log`.
- Commit 4 (per-version verdicts): the new judge.sh in default mode → `rose 0, fell 0` (and it used
  the per-version work dir `judge-v1-versions-26.2`); 26.2 `cargo test --release` → 813 passed,
  0 failed; 26.3 `cargo build --release` → Finished. Selection smoke tests in step 4 above. Logs:
  `judge-gate4.log`, `test-26.2-gate4.log`, `build-26.3-gate4.log`.
- Commit 5 (tag-predicate fix + 26.3 regeneration): judge.sh → `judged: INERT 8 PASS 570 FAIL 54;
  rose 0, fell 0`; 26.2 `cargo test --release` → 817 passed, 0 failed, 8 ignored; 26.3
  `cargo build --release` → Finished and full suite → 816 passed, 1 failed (the portal fixture
  gap), 8 ignored. Logs: `judge-gate5.log`, `test-26.2-gate5.log`, `test-26.3-fixed.log`.

## Integrator follow-up, step 1 — tag-predicate fix + 26.3 regeneration (commit 5)

**The fix** (`engine/world/tools/26.3/JarRules.java`, `26.2/JarRules.java`, `ModelTable.java`).
26.3's default `isSuffocating` is `Properties.lambda$new$5` = `is(#causes_suffocation) &&
isCollisionShapeFullBlock`; `blocksMotion()` no longer exists as a state method in 26.3 (the answer
moved to the `#blocks_motion` tag, which `JarRules.blocksMotion` already reads from the tag JSON).
The extractor runs with runtime tags unbound, so the jar cannot answer the default predicate.
Bytecode audit of `Blocks`: 65 blocks carry an EXPLICIT `isSuffocating` predicate (15 call sites,
4 distinct targets — `Blocks.always`, `Blocks.never`, `lambda$static$1` = `!PistonBaseBlock.EXTENDED`,
`lambda$static$0` = the shulker box's `isClosed()` block-entity probe); none reads a tag, so the
jar's dispatch answers them correctly unbound. The fix detects the default predicate by class
identity against `Properties.of()` and composes tag&&full only for those blocks; explicit-predicate
blocks keep the jar's dispatch. 26.2's `JarRules.suffocating` delegates to dispatch (its default
predicate is method-based, `blocksMotion() && full`, and answers unbound). `ModelTable`'s flags
array now calls `JarRules.suffocating` instead of `s.isSuffocating` directly. A first version of
this fix composed the default for ALL blocks; the probe below caught it clobbering the explicit
overrides (it cleared soul_sand/mud/dirt_path/farmland and set leaves/glass/grates), and the
class-identity detection replaced it.

**Verification.** `SuffocationProbe` (scratch, runs the jar): per state, default-vs-explicit
classification plus dispatch / tag-closure / full-shape answers. 26.3: 65 explicit blocks; 2,902
default-predicate states where unbound dispatch (false) disagrees with the composition (true) — the
artifact, state by state. 26.2: dispatch answers unbound everywhere. `VerifySuffocation` on the
regenerated tables: 35,711 modeled states, **0 mismatches** (bit equals dispatch for explicit
blocks, tag&&full for default blocks, PROBING set as `modelOf` runs). Cross-check: the of-record
`models.ps1` classpath construction (`common.ps1` `Get-VerifiedClientJar` + a fresh
`Get-ServerBundleClasspath` extraction) run into scratch reproduces the driver's burn.tsv
byte-for-byte; the library sets are identical, so the driver is faithful to the generator of record.

**26.2 regeneration: content-identical except burn.tsv's two moss rows (not installed).** All 15
tables regenerate content-identical to the checked-in root tables; the fix is 26.2-neutral. The two
`burn.tsv` rows (`moss_carpet 60/20`, `pale_moss_carpet 60/20`) match no reader of any jar in deps:
`FireBlock.bootStrap` bytecode in BOTH pinned client jars contains no `MOSS_CARPET` registration at
all (only `PALE_MOSS_*` at 5/100, registered directly after the `Blocks.CARPET` ColorCollection
sweep), and direct probes of both client jars and both server inner jars answer moss_carpet (0,0),
pale_moss_carpet (5,100), raw odds maps agreeing. The Dec 16 writer (82542fbb) called
`fire.getIgniteOdds(s)` directly, which cannot compile against the current jars (the methods are
private) — that day's table came from jar bytes no longer in deps (jar mtimes and sha pins predate
Dec 16; the earlier re-staging theory is not supported by mtimes). Left untouched: whether to
re-baseline 26.2's `burn.tsv` (2 rows) is the integrator's call.

**26.3 tables regenerated and installed** (authority granted). Every difference vs checked-in:
- `models.tsv`/`blocks.tsv`: 596 model-row flips, ALL the suffocating bit 0→2, across 494 blocks —
  default-predicate `#causes_suffocation` members with full collision shapes (stone, hay, magma,
  slime, the ices, redstone ores, wools, terracottas, concretes, …). Zero 2→0 flips, zero
  other-column changes. Explicit-predicate blocks keep their checked-in answers (leaves, glass,
  stained glass, copper grates, mangrove_roots = `never` → 0; soul_sand, mud, dirt_path, farmland =
  `always` → 1; pistons = `!EXTENDED`; shulker boxes = `isClosed`).
- 17 shulker boxes newly modeled (census: 17 rows `non-local shape`→`modeled`; defaults: +17;
  they share the unit-cube row with bit 1 set via the `isClosed` probe, as 26.2's tables already
  do). This is the 9f2703ec extractor change (Dec 17) that regenerated 26.2's tables but never
  reached 26.3's.
- `burn.tsv`: the checked-in file was **byte-identical to 26.2's root burn.tsv — a copy, never
  extracted from the 26.3 jar**. Regenerated from the pinned 26.3 client jar (sha 4508d006, matches
  versions.json): moss_carpet row removed (jar answers 0/0), pale_moss_carpet 60/20→5/100, and +47
  rows for blocks new in 26.3 (16 wool slabs/stairs at 30/60, the poplar family, red_shrub 60/100).
- All other tables content-identical (rules, hooks, maps, states, cell_rule_index, use-effects,
  version, mob_kinds, shapes, daylight; loot.tsv regenerates identical via loot.pl). use-effects.tsv
  and version.txt regenerate LF; installed CRLF to match the working tree, content unchanged.

**26.3 suite after the fix: 816 passed, 1 failed, 8 ignored** (70 binaries; was 802/11/8 on the
pre-r1 tree). The 10 fixed failures are the 9 suffocating-artifact witnesses plus the shulker
rollback test. The one remaining failure is `the_portal_step_runs_on_the_engine_world`, the known
fixture-environment gap (`law models have DataVersion 5023, world has 4903`; needs the 5023 fixture
via `PATHTRACING_TRACK_WORLD` — the integrator's), not a behaviour difference. No real version
difference surfaces in the suite. Count deltas vs the first session's log are r1's, not this
change's (r1 folded `the_openable_rows_are_the_jar` away; data-driven witness counts grow with the
newly modeled blocks). Log: `D:/path-tracing-target/v1-versions/test-26.3-fixed.log`.

**Also found:** the 26.3 `burn.tsv` copy suggests auditing other tables for copies; the regeneration
diffs above show every other 26.3 table matches a true extraction from the pinned jar, so none is a
copy today.

## What is left

- **26.2 `burn.tsv`'s two moss rows** (`moss_carpet 60/20`, `pale_moss_carpet 60/20`): they match no
  reader of any jar in deps (evidence in the follow-up section above). Regenerating from the pinned
  jar drops moss_carpet and sets pale_moss_carpet 5/100. Not installed — the integrator decides
  whether to re-baseline 26.2's table.
- **Integrator follow-up step 2 (not started):** repoint the witnesses of the per-version tables
  (`mob_kinds.tsv`, `shapes.tsv`, `intersections.tsv`, `daylight.tsv`, `spawn_cycle.tsv`) at the
  generated tables and delete the `tests/data` copies; `derived from engine/law/src` witness tables
  stay. `port.map.tsv`/`witnesses.floor` edits were not authorized — flag stale refs here instead.
- The `tests/data` copies of `mob_kinds.tsv`, `shapes.tsv`, `daylight.tsv` (and the other ~100
  unversioned witness tables) still exist beside the per-version tables; the witnesses
  (`mob_witness.rs`, `jar.rs`, `judge.rs`+`judge.tsv`, `port.map.tsv`) name the `tests/data` paths.
  The review's end state — witness tables become generated jar rows regenerated per version, or
  nothing — needs the integrator's call on `port.map.tsv`/`judge.tsv`, which this lane may not touch.
- `engine/world/src/snapshot.rs`/`region.rs` DataVersion format gates (see step 3).
- The 26.3 corpus in nature and `verdicts-26.3.txt`'s first fill (the integrator's).
- `engine/probes/JarOracle.java` still carries its own copy of the shapes/intersections corpus
  loops; `ShapeCorpus.java` is now the generator of record. Delegating JarOracle to it is a
  probes-lane cleanup.
- The 4903-fixture reuse in the portal step test (documented in `jobs/law-26.3/report.md`; needs
  `PATHTRACING_TRACK_WORLD`). The 26.3 shulker-box modeling gap is closed: the regenerated 26.3
  tables model the boxes and the rollback test passes.

# Where we are, for whoever picks this up (written 2026-11-30, end of session)

Compaction and a machine shutdown are coming, so this file is the whole state. Read it, then `jobs/fleet/contract.md`
(the rules a lane follows), then `map/` as always. Every number here was printed by a command; none is recalled.

## The tree

- Branch `vibe/untangle-yarn-duplicates`, **HEAD `889b7173`**, working tree clean, `bash scripts/yardstick.sh --check`
  exits 0. Nothing was ever pushed: pushing is closed, the integrator's alone.
- Worktree of the session: `C:/Users/PASCAL/.vibe/worktrees/path tracing-7be3aab47ff2/untangle-yarn-duplicates`.
  The machine's ref list also holds ~300 worktrees from earlier waves; they are disposable, and none of them may be
  merged — they predate wave 3's reshapes (deleted `MobWorld`, the one-world `sim.rs`, the union in `mob.rs`).

```
law 45807 lines with the tests (23270 code, 22537 test), 126 files; judged 4036 of 27179 (14.8%); witnesses 12215 rows in 98 tables, floor 12215, 66 count-protected
port 43.0 % (245 of 486) — rows 39.9 %, silos 2.5 % (48 named), judged 49.6 %; weighted 33.6 % of what a bot meets first
yarn 28 generators + 3 kernels, 48 silos named, 0 reduced
```

The law is green as measured: lib 102 (1 ignored), 47 test binaries of `-p law` at 0 failed, replay solo 30 passed /
5 ignored / 1 filtered, `cargo test --workspace --no-run` 0 errors. **The standing reds** are `world::blocks::julien_tracks_load`
(one missing chunk) and `plan`'s `replay::solve_scripts_reach_the_saved_track_finish` (three whole tracks absent), both
at base `005fbcde` too. **`port.sh` prints `FAIL 1`**: `port.map.tsv:18` cites `mob.rs::spawn`, which the one-world
merge deleted; the symbol is `sim.rs:1030`. The percentage cannot see it — a dangling cite still counts.

## What landed today, from the morning's `6635be7a`: 16 merges

Wave 2 (six): `provenance` (a jar cite names version, class, member, offsets — a commit hash now fails with file and
line), `mob-cadence` (a mob's turns are wheel entries), `scheduler` (five devices, one `Turn`; a sensor schedules its
first change at placement), `entity-kinds` (TNT, falling blocks, fireballs, orbs, the bobber, frames, armour stands — six
tables, 195 rows), `kinds` (86 kinds as `const Row`s, 126 rows), `redstone-parts` (comparator, repeater, note block,
crafter: 196 rows, no seventh mechanism).

Wave 3 (ten): `metertruth` (a table's rows are the walker's; protection is its own count; 27 selftest probes),
`portmeter` (the census, the rungs, the printed line), `denseorder` (three machines agree in both orders),
`spawns` (spawning is a **recording** — `Level.<init>` seeds from `nanoTime`), `coverage` (486 mechanisms, 145 spoken
for), `swim` (water is a mode; `observe_travel`), `oneworld` (one world, three columns; `MobWorld` deleted, −138 lines),
`goals` (`Goal::Leap`, `Goal::Ranged`), `cites` (173 cites, the plural form), `judge` (+214 lines of evidence, judged
14.1 → 14.8 %; its ruler widening was refused on purpose), plus the repair `907d471a` where the dense composite became
one world and corrected two of its own claims.

## In flight, gated, unmerged

| Branch | Sha | Verdict | What the merge needs |
|---|---|---|---|
| `w15/foldpearl` | `55c26a0b` | **PASS**, net **−28 code** (pearl 191→126, fireball 107→92, body 180→231) | a **four-line re-quote** in the merge commit: `README.md:73` and `map/now.md:9` (law line), `map/now.md:27` (port), `map/now.md:28` (yarn). Measured: that takes `--check` from rc=1 to rc=0 |
| `w14/portmeter` | `f7d1b7c4` | **PASS**; adds the `fold` population (`1 folded, 138 lines deleted`), fixes `port.map.tsv:18` → `FAIL 1` becomes 0, selftest 17/17 | conflicts with HEAD on `map/now.md` (it trims it to 39,989 bytes); its base is `907d471a` |
| `w15/foldspec-body` | `970cb69a` | **PASS**, one spec, 342 lines, no code | nothing; it names `Mob::idle` → `travel` as the first fold, ≈25–30 lines |
| `w15/foldspec-clock` | `4034d923` | **PASS**, one spec, 321 lines, −17 planned (4 folds, all four verified) | nothing |
| `w15/foldspec-cell` | none | cut at `907d471a`, 0 commits | re-run or drop |
| `w15/foldmobwalk` | dead | the child died on an API 520 before committing | re-spawn: `Mob::idle` → `travel`, headroom ≈25–30 lines |

After `foldpearl` and `portmeter` land, the line will read `judged 14.9 %` and `yarn 29 generators, 46 silos, 1 folded,
138 lines deleted`. **Re-measure it; never sum the two.**

## Decisions waiting on Julien

1. **The fold lanes collide with the yardstick.** Wave 15 forbids a lane touching `map/`/`README.md`, but a successful
   fold *must* move the instrument, so every winning fold lane ends with `--check` red and commits `--no-verify`. The
   integrator closes it with the four-line re-quote. Either that stays the integrator's job (it costs a minute a merge)
   or fold lanes get a "write only the two blocks" licence — his call.
2. **Install the port commit gate?** `scripts/install-hooks.sh` would wire `port.sh --staged` into `commit-msg`
   (installed copy is 1,286 bytes, the repo's is 1,984). Not installed all day, so no commit could have been refused;
   it also costs a full law suite per offending commit. Deliberately not installed — say the word.
3. **The `reduced` rung.** The census counts nature's mechanisms, so a fold of *our own* modules had no row.
   `portmeter` solved it with `internal-` names (`fold internal-mob-world absorbed-by:sim.rs::spawn deleted:138`).
   It is in the branch, not in the frozen spec — accept it or send it back to the spec.

## The next work, in order

1. Merge `w14/portmeter` (fixes `FAIL 1`, adds the fold record), then `w15/foldpearl` with its four lines, then the two
   specs. Re-measure once.
2. Re-spawn `foldmobwalk` (`Mob::idle` → `travel`, the deletion `foldspec-body` proved) and `foldspec-cell`.
3. **The bigger prize, named by `foldspec-body`:** hand `advance`'s move closure `&mut Vec3` so the sweep's answer can
   stop the velocity before the drag. That one signature is what `tnt`, `fishing`, `boat`, `experience` and `sim.rs`'s two
   bodies spell by hand — six copies of `gravity → sweep → settle → drag`.
4. **One red, one cause, one fix:** the fixture is short one chunk for `birchparkourmedium` (218 chunks present vs 9 needed)
   and 202 chunks for the three straight tracks, all inside `r.0.-1.mca`. Do not grow the fixture until green: name the
   uncovered tracks in a shrinking absent-list that both tests assert.
5. Then the absences the coverage lane priced: the mob body beyond the walker (~330 goal rows), the world's drivers
   (spawn, despawn, chunk levels, loot), 13 of 26 ticking block entities, the block alphabet's random tick, items that
   write state. `bash scripts/port.sh --gaps world` and `--gaps blocks_entity` list them.
6. Loose ends: `mob.rs`'s six `u16` seats are keyed by line, not by row tag (a cite line moves them); `Entity.push` has a
   law row and no producer; `perf_core` is `#[ignore]` and unmeasured; the replay corpus has never run here.

## How to work with the fleet, learned the expensive way

- 8 cores, **two lanes compile at a time** (`CARGO_BUILD_JOBS=3`); a lane that only reads or writes a spec costs nothing
  and may run twenty at once. That was Julien's correction and it is the contract's first rule.
- One target dir per lane, on `D:`; `C:` is 99 % full.
- **Lanes never touch `README.md`/`map/`.** Nine lanes quoting one line produced 15 conflicts in 15 pairs.
- A fold's deliverable is a deletion. A tip that says "folded" with positive net lines is a FAIL until it says why.
- Gate everything: `gate` child still alive, keeps `gate/state.md`, and now spends empty polls on measurements instead of
  on 46 dead branches.

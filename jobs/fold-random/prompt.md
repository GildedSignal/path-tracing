# Fold: the random is a generator, and a body's AI is its draw schedule

**Goal:** every draw the law makes comes from one LCG (and one Xoroshiro) with jump-ahead, seeded from nature's printed seed, and each body's AI is a schedule over it (which draws, in what order, per tick, per phase), so a mob, the Dragon's phases and an idle crowd are rows, not modules.

Read `AGENTS.md`, `map/` (loaded), `jobs/port-judge/generators.md` section 1 ("Randomness becomes a generator", "An idle mob is a gait over its random"), and `oracles/nature/README.md`.

## Where

Worktree `D:/path-tracing-wt/fold-random` on branch `fold/random` from `port/judge`. The law: `math.rs` and `mob.rs` (the two that hold a random today), every module that draws (`grep -n 'next_int\|next_float\|next_double\|next_gaussian' engine/law/src`), `basis/clock.rs` for timers.

## What

1. **One generator.** It exists: `math::JavaRandom` is the jar's `LegacyRandomSource`, bit for bit, with `consumeCount` as an O(log k) jump. Every draw site calls it (add Xoroshiro beside it only where a site needs it); the mob's recorded draws ("a record that runs out") go. Timers are `basis/clock.rs`: its fold is specified in `git show w15/foldspec-clock:jobs/yarn-ball/fold-clock.md` (six silos owe it 17 lines): do that one too.
2. **A schedule is data.** A body's AI per tick is a table: the goals in priority order, each one's gate draw (`nextInt(n) == 0`, `nextFloat() < p`), what it draws when it runs, and its flags (`GoalSelector`: a started goal locks its flags and the walk goes on; port-4 measured this). The cow, the zombie, the skeleton and the Dragon's phases (`DragonPhaseInstance`: each phase a target rule and a switch rule) are rows of one schedule interpreter.
3. **Idle is a jump.** While nothing is perceived a body's draws per tick are fixed, so `k` idle ticks are one `jump(m·k)` and its next decision a first passage: prove it on one scenario (a cow idle 400 ticks) against nature.

## Gate

1. `bash oracles/nature/judge.sh` exits 0: no `PASS` falls; the `its random parts` failures fall (print the count before and after).
2. `cargo test --release --manifest-path engine/law/Cargo.toml` passes.
3. The law is smaller: `git diff --shortstat port/judge -- engine/law/src ':!engine/law/src/bin'` deletes more than it adds; `bash scripts/port.sh` prints fewer silos. Print both.
4. One commit per folded site group, each judged. Never push; never touch `verdicts.txt` by hand or the harness.

## Report

`fold-random: law <+a -b> lines; silos <before> -> <after>; draw sites folded <n>; schedule rows <list>; random partings <before> -> <after>; PASS <before> -> <after>, none fell`

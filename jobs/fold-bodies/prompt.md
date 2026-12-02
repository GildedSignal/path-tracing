# Fold: every free body is one row of the body generator

**Goal:** every body the law moves (player, mob, item, falling block, arrow, pearl, TNT, minecart, boat, the Dragon's parts) is a row of `basis/body.rs` (a velocity recurrence, a medium, a sweep flag), so the law shrinks and a new body is a row, not a module.

Read `AGENTS.md`, `map/` (loaded), `jobs/port-judge/generators.md` sections 1 and 3, and `oracles/nature/README.md`.
The fold is already specified and begun; start there, do not redo it: the spec `git show w15/foldspec-body:jobs/yarn-ball/fold-body.md`
(body's six silos and the one to delete first) and the worked fold `w15/foldpearl` (the pearl's raytrace is body's; 285 commits
behind `port/judge`: re-apply its idea on your branch, never merge it).

## Where

Worktree `D:/path-tracing-wt/fold-bodies` on branch `fold/bodies` from `port/judge`. The law (`engine/law/src`): `basis/body.rs`, `basis/sweep.rs`, and every module that moves a body on its own: `items.rs`, `falling.rs`, `projectiles.rs`, `pearl.rs`, `minecart.rs`, `boat.rs`, `mob.rs`'s motion, `player.rs`, `elytra.rs` (a true kernel: keep it a kernel, feed it the row), the entity pass in `sim.rs`.

## What

1. **The row.** A body is `(gravity, drag in each medium, friction source, the sweep or no sweep, step height, the order its draws come in)`: data, one table, one recurrence. Write it from the jar (`Entity.move`, `LivingEntity.travel`, `ItemEntity.tick`, `FallingBlockEntity.tick`, `AbstractArrow.tick`, `ThrowableProjectile.tick`, `PrimedTnt.tick`, `AbstractMinecart`, `Boat`): what differs between them is a parameter, or a scar named in its row (one line, the jar's method).
2. **Fold.** Each module's own motion loop goes; it hands its row to the generator. A module that is left with nothing is deleted, with a `reduced` row naming what absorbed it (`scripts/port.sh --staged` refuses a deletion without one).
3. **No-collision is a flag.** A body that moves through the world (the Dragon, a body with `noPhysics`) is the same row with the sweep off; a body that breaks what it touches is one flag on the sweep. Prove it with one scenario each (`oracles/nature/scenarios/body/`): nature decides.

## Gate

1. `bash oracles/nature/judge.sh` exits 0: no `PASS` in `oracles/nature/verdicts.txt` falls.
2. `cargo test --release --manifest-path engine/law/Cargo.toml` passes.
3. The law is smaller: `git diff --shortstat port/judge -- engine/law/src ':!engine/law/src/bin'` prints more deletions than insertions, and `bash scripts/port.sh` prints fewer silos (`yarn … silos named`) than before. Print both before and after.
4. One commit per module folded, each judged. Never push; never touch `oracles/nature/verdicts.txt` by hand or the harness (`judge.rs`, `Nature.java`, `run.sh`, `nature.sh`).

## Report

`fold-bodies: law <+a -b> lines; silos <before> -> <after>; modules folded <list>; rows <n>; PASS <before> -> <after>, none fell; kept as kernels <list, why>`

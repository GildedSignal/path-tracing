# Fold: fluids, wire power and light are one tropical closure

**Goal:** fluid amounts, redstone wire power, block and sky light, the flow's slope search and their arrival times are one closure engine (`x = max(x0, max over neighbours (x - cost))`, and `(min, +)` for time) fed a cost table per field, so three silos become one mechanism and the jar's order quirks are named scars.

Read `AGENTS.md`, `map/` (loaded), `jobs/port-judge/generators.md` section 2, and `oracles/nature/README.md`.

## Where

Worktree `D:/path-tracing-wt/fold-closure` on branch `fold/closure` from `port/judge`. The law: `fluid.rs`, `fluid_flow.rs`, `redstone.rs`, `light.rs`, `weather.rs` (its light), `neighbor.rs` where it schedules them; a new `basis/closure.rs`.

## What

1. **The engine.** One closure over cells with a cost table: `(max, +)` for amounts (fluid `getNewLiquid`, wire `15 - distance`, light `emitted, neighbour - 1 - opacity`), `(min, +)` for the slope search (`getSlopeDistance`, depth 4) and for arrival times (a front every 5 ticks, lava 30; a repeater's delay).
2. **Each field is a row:** its source, its cost per edge, its cap, its tick rate. Where the jar's update order makes the result order-dependent (the wire's neighbour updates, a flow tie), that is a scar, one line naming the jar's method, judged by nature; not a second engine.
3. **Fold.** `fluid.rs`, `fluid_flow.rs`, the wire part of `redstone.rs` and `light.rs` hand their row to the engine; a module left empty is deleted with a `reduced` row (`scripts/port.sh --staged` refuses a deletion without one).

## Gate

1. `bash oracles/nature/judge.sh` exits 0: no `PASS` falls (the `fluid`, `wire`, `redstone`, `lamp`, `repeater` families especially).
2. `cargo test --release --manifest-path engine/law/Cargo.toml` passes.
3. The law is smaller: `git diff --shortstat port/judge -- engine/law/src ':!engine/law/src/bin'` deletes more than it adds; `bash scripts/port.sh` prints fewer silos. Print both.
4. One commit per field folded, each judged. Never push; never touch `verdicts.txt` by hand or the harness.

## Report

`fold-closure: law <+a -b> lines; silos <before> -> <after>; fields folded <list>; scars named <n>; PASS <before> -> <after>, none fell`

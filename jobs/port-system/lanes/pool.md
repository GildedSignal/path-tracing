# Lane `pool`: nature in milliseconds per scenario

**Goal:** nature reuses a fixed set of already-ticking regions, so a scenario costs its ticks (milliseconds), not a region's generation and settling (about a second), with traces byte-identical to fresh ones.

## Where

Only `oracles/nature/Nature.java`, and a new `oracles/nature/pool-check.sh`. This is the one lane allowed to edit
`Nature.java`; the integrator merges it alone.

## What

- Today each scenario gets a fresh region at `2048 * slot` and waits until its chunks tick with entities loaded
  (`Scenario.run`, the settle loop). Instead: a fixed pool of regions (start with 16), loaded once at boot; a scenario
  always lands in region `hash(scenario file name) % size`, so it has the same origin whatever runs before it.
- Before a scenario, restore the region exactly: every traced cell and its rim back to the flat world's state; no entity
  in the region; no scheduled block or fluid tick in it (`LevelTicks.clearArea`); no block event or block entity left;
  the level's random and `RandomSupport` reset as today. Find what else leaks with the control below, not by reading.
- The trace header keeps its format (`S name gametime ox oz`).

## Gate (the control)

`pool-check.sh` runs the whole corpus twice through the pool in two different orders, and a sample of 30 scenarios each
alone in a fresh JVM; every scenario's trace must be byte-identical across the three (the `S` line's gametime excepted).
Report the corpus's wall time before and after. Then `bash oracles/nature/judge.sh` must show no fall (the verdicts may
not change at all: the traces are the same).

## Report

`pool: corpus <before> s -> <after> s; identical traces <n>/<n> in two orders and 30/30 alone; leaks found: <list>`

# Lane `judge-bodies`: no body leaves nature's trace unjudged, and an item is judged whole

**Goal:** the three judge gaps the port lanes report as their blockers close: a body nature drops without a
`removed` row is still a parting, an item's own state is judged, and a body's id is nature's.

## Where

`engine/law/src/bin/judge.rs`, `oracles/nature/Nature.java` (the trace) when the trace must carry more,
`oracles/nature/README.md`, scenarios in `oracles/nature/scenarios/judge/`. The law's files only for the entry
points the judge reads (a field, an accessor); no mechanism. A harness change: it lands through the integrator,
who runs `--rebase`; say in your report whether the trace changed.

## What

1. **A body that leaves.** Today the judge walks nature's ticks; a body nature stops tracing with no `removed`
   row (`ItemEntity.mergeWithNeighbours` merges two drops: `N 4 6 Item.count 2`, then one body is gone) stays in
   the law and the scenario `PASS`es. Every body either side holds at a tick is compared at that tick: a body one
   side has and the other has not is a parting naming it (`item: the law keeps it, nature dropped it at tick t`).
   Find which of today's `PASS` rows this turns to `FAIL`: those are the false passes; list them.
2. **An item judged whole.** `Item.count`, `Item.id`, `Age`, `PickupDelay` become `state_of` paths, read from the
   law's item body where it models them (the unjudged counts in the judge's verdicts fall; print before and after).
3. **The body's id.** Nature resets the level's entity id counter per scenario (`Nature.resetEntityIds`); the
   law's body carries the same id (`Mob.serverAiStep` reads `(tickCount + getId()) % 2`). If the trace does not
   print it, `E` rows carry it, and the judge hands it to the law's body; a law body whose id differs is a parting.

## Gate

1. `bash oracles/nature/judge.sh` exits 0, except the rows item 1 shows were false passes: those are listed, each
   with its new parting, and the integrator accepts them falling.
2. A scenario per item above, wide seeds (two drops that merge; an item that ages; two mobs whose ids are known).
3. `cargo test --release --manifest-path engine/law/Cargo.toml` passes.

## Report

`judge-bodies: false passes <n> (<names>); unjudged item paths <a> -> <b>; ids on the trace: <yes/no>; trace changed: <yes/no>`

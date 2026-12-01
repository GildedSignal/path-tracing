# Lane `surface-state`: nature traces an entity's state, the judge compares what the law holds

**Goal:** nature prints every entity's state each tick as Mojang serializes it, and the judge compares each field the law keeps, so that health, effects, fire, air, a mob's phase or a player's food are judged without one harness change per field.

## Where

`oracles/nature/Nature.java`, `engine/law/src/bin/judge.rs`, `oracles/nature/README.md`, and scenarios in
`oracles/nature/scenarios/state/`. Nothing else. This is a harness change: it lands only through the integrator.

## What

**One mechanism: the entity's NBT.** After each tick, for each traced entity, take `saveWithoutId` (the game's own
serialization), flatten it to `path value` pairs (`Health 20.0`, `active_effects[0].id minecraft:poison`), and print one
new line per pair that changed since the entity's last tick (all of them at first sight):

`N t n path value`

Leave out the paths the `E` row already carries (`Pos`, `Motion`, `Rotation`, `OnGround`) and the ones that are
identity, not state (`UUID`). The `E` row and every other line stay exactly as they are: the trace only grows.

**The judge.** The law reports, per body, the paths it models and their values (a function beside where the judge
builds the law's `E` row). For each `N` line: a modeled path that differs is a `FAIL` naming the entity, tick, path and
both values; a path the law does not model is counted, per path, as unjudged, and the verdict line prints the count
(`unjudged: Health 40, Fire 12`). A path nobody models yet never fails a scenario: it is the frontier's list
(`jobs/port-system/frontier.md`).

## Gate

1. Every existing trace, with its `N` lines removed, is byte-identical to the one before your change (compare the
   whole corpus's cached traces before and after).
2. `bash oracles/nature/judge.sh` changes no verdict, and prints the unjudged paths.
3. Three scenarios in `scenarios/state/`, wide seeds: a zombie standing in lava (Health and Fire fall), a cow under a
   falling anvil, a skeleton in daylight. Their `N` lines show the change tick by tick.
4. A law that models `Health` for one body and gets it wrong by one tick fails with a message that names the path.

## Report

`surface-state: N lines on; corpus traces unchanged; unjudged paths: <the top five with counts>`

# Lane `surface-dim`: a scenario runs in the End or the Nether, including the dragon fight

**Goal:** a scenario names its dimension, and the End's own machinery (the dragon fight, its crystals, the exit portal, the arrival platform) runs in nature as in the game, so that beds, anchors, crystals and the Dragon are judged.

## Where

`oracles/nature/Nature.java`, `engine/law/src/bin/judge.rs` (parse the directive; the law plays the dimension it can,
`REFUSED` naming what it cannot), `oracles/nature/README.md`, scenarios in `oracles/nature/scenarios/dim/`. Nothing else.
A harness change: it lands only through the integrator. `surface-state` and `surface-player` edit the same files in
parallel: keep your change to new `case` lines and new methods so the merge stays a union.

## What

1. `dim the_nether|the_end` (a scenario directive, default the overworld): every op, trace line and settle uses that
   level. Pool slots stay at their origins; in the End keep them clear of the main island (radius 1000) and the
   outer islands' generation by building inside the box as today.
2. `arena` (End only): the scenario runs at the real main island, origin 0 0, with the level's `EndDragonFight` live:
   the dragon spawned the way a fresh world spawns it, the crystals on their pillars. One arena scenario at a time:
   reset the fight and the island's blocks between scenarios (find the jar's own path for a fresh fight; if none
   resets cleanly, run arena scenarios in their own server, one per process, and say so in the README).
3. Determinism: the fight's random and the dragon's are seeded like every other (`seed`, first sight); two runs identical.

## Gate

1. Every existing trace is byte-identical.
2. Scenarios with wide seeds, two runs identical: a bed placed and used in the Nether (it explodes; `use` comes from
   `surface-player`; until it lands, set off the explosion with a `cmd` or a block update and say how); a respawn anchor
   charged with glowstone in the overworld; an end crystal hit by an arrow in the End; `arena` for 200 ticks (the dragon
   flies its holding pattern, crystals heal it when it passes).
3. `bash oracles/nature/judge.sh` changes no verdict; the new scenarios are `FAIL` or `REFUSED` with a reason, never `PANIC`.

## Report

`surface-dim: nether + end + arena; <k> scenarios deterministic; arena reset: <how>`

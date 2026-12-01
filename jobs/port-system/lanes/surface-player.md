# Lane `surface-player`: a player in nature's scenarios who acts

**Goal:** a scenario can place a server player and make it act (use an item, use it on a block, attack, look, hold, sneak, sprint, jump), so that eating, shields, totems, ender eyes, crystals, fireworks and melee are judged by nature.

## Where

`oracles/nature/Nature.java` (new ops in `op`, a new method or class beside it; the existing ops and lines unchanged),
`engine/law/src/bin/judge.rs` (parse the new ops; play what the law can, `REFUSED` naming what it cannot),
`oracles/nature/README.md`, scenarios in `oracles/nature/scenarios/player/`. Nothing else: not the law's mechanisms.
A harness change: it lands only through the integrator. `surface-state` edits the same two files in parallel: keep your
change to new `case` lines and new methods so the merge stays a union.

## What

1. `player x y z yaw pitch` (build or `at T`): a real `ServerPlayer` in the scenario's level, survival mode, no
   network (find how the 26.2 game-test code makes its mock players and use that path; no new connection code if the
   jar has one). Nature traces it as an entity (`E ... player ...`) like any other, seeded at first sight.
2. Actions, each `at T <verb> ...`, through the same server methods a client packet reaches
   (`ServerGamePacketListenerImpl`'s handlers call them; call those methods, not shortcuts):
   `hold <slot> <item> [count]`, `select <slot>`, `use [main|off]`, `use_on x y z <face> [main|off]`, `release`
   (stop using), `attack <n>` (the nth traced entity), `look yaw pitch`, `move fwd strafe jump sneak sprint`
   (the player's input for this tick, held until changed).
3. Armour and state come from `cmd` (`item replace`, `effect give`, `attribute`), which already exists; add nothing for them.

## Gate

1. Every existing trace is byte-identical (no scenario uses the new ops).
2. Scenarios with wide seeds, two runs identical: a player eating bread from food 10 (use held 32+ ticks); a player
   blocking a skeleton's arrow with a shield; a player throwing an ender pearl; a player hitting a zombie twice within
   10 ticks; a player with a totem in the offhand taking a lethal `damage` command.
3. `bash oracles/nature/judge.sh` changes no verdict; the new scenarios are `FAIL` or `REFUSED` with a reason that names
   the op or the first parting, never `PANIC`.

## Report

`surface-player: player + <k> verbs; 5 scenarios deterministic; law verdicts: <word per scenario>`

# Lane `judge-play`: the judge plays every scenario op on the law, naming what it cannot

**Goal:** the judge stops refusing what the law could play: every summoned body reaches the law's row for its kind, the fields the judge prints come from the law (never a constant), and the common `cmd`s become law ops.

## Where

`engine/law/src/bin/judge.rs`, `oracles/nature/README.md`, scenarios in `oracles/nature/scenarios/judge/`. The law's
own files only for the entry points the judge needs (a constructor that takes the kind, a field the judge reads);
no mechanism. A harness change: it lands through the integrator.

## What

1. **Kinds.** `summon <kind>` builds the law body for that kind (`SimLivingEntity` and friends carry their kind), so a
   lane porting the mob tick (frontier `b2`) reaches its row from the judge. A kind the law has no body for is
   `REFUSED summon <kind>: no law body`, as today.
2. **No constants.** Every field of a law `E` row is the law's value: the pearl's yaw (today `0f32`, port-4 found it),
   and any other field the judge fills in itself. Find them all (`grep` the row builder); each becomes the law's.
3. **`cmd`.** Parse the commands the corpus and the frontier's families use, and play them as law ops:
   `setblock`, `fill`, `summon` (with NBT motion and the few tags the corpus writes), `effect give`, `item replace`,
   `damage`, `data merge entity`, `kill`, `time set`, `weather`. Anything else stays
   `REFUSED cmd <verb>: the judge cannot play it`, naming the verb. A command whose effect the law does not model
   (an effect the law ignores) is played and then judged: nature decides.

## Gate

1. `bash oracles/nature/judge.sh` exits 0 (nothing fell), and the `REFUSED` count drops; print before and after.
2. A scenario per `cmd` verb you play, wide seeds.
3. `cargo test --release --manifest-path engine/law/Cargo.toml` passes.

## Report

`judge-play: REFUSED <a> -> <b>; cmd verbs played: <list>; constants removed: <list>`

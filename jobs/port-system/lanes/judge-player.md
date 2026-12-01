# Lane `judge-player`: the judge plays nature's player on the law's player

**Goal:** a scenario's `player` and its verbs (hold, select, use, use_on, release, attack, look, move) are played on the law's own player (the bit-exact body the bot flies with), so eating, shields, totems, pearls, crystals, fireworks and melee are judged instead of refused.

## Where

`engine/law/src/bin/judge.rs`, `oracles/nature/README.md`, scenarios in `oracles/nature/scenarios/player/`. The law's
files only for entry points the judge needs (a player body in `SimWorld` driven by an input per tick; an item in a slot);
the mechanisms the verbs reach (eating, blocking, throwing) are port work: the judge plays the verb, and where the law
has no row the verdict is a `FAIL` naming the parting, or `REFUSED <verb>: no law row` when nothing can be played.

## What

1. `player x y z yaw pitch` makes the law's player at nature's position and seed (`R` line), in survival, traced as `E`
   rows and `N` lines like any body; its state paths (`Health`, `foodLevel`, `foodSaturationLevel`, `SelectedItemSlot`,
   `Inventory`) are the law's where it models them.
2. `move fwd strafe jump sneak sprint` and `look yaw pitch` become the law player's input for the tick, the same input
   the bot's planner feeds it: one mechanism for both.
3. `hold`, `select`, `use`, `use_on`, `release`, `attack` call the law's entry for each (`interact`, `place`, `combat`,
   `items`); a verb with no entry is `REFUSED <verb>: no law entry`, naming it.

## Gate

1. `bash oracles/nature/judge.sh` exits 0; `REFUSED` falls (print before and after); the player scenarios are `PASS`
   or `FAIL` naming a tick and a field, none `REFUSED op player`.
2. A player standing still for 100 ticks `PASS`es (gravity, ground, no drift); a player walking forward 40 ticks `PASS`es
   (the law's movement is bit-exact: if it fails, the parting names why, and that is the finding).
3. `cargo test --release --manifest-path engine/law/Cargo.toml` passes.

## Report

`judge-player: REFUSED <a> -> <b>; player scenarios <pass>/<n>; verbs played: <list>; first partings: <three>`

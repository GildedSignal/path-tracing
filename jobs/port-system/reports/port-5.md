port-5: tasks closed 0 of claimed 0; PASS 225 -> 235 on the lane and 248 -> 258 on the merge; ratchet ok (nothing fell); law +77 -8 lines; claimed build b3 (TNT and the minecart) — no step landed yet: its step 0 is the judge's, and the law half is measured and named below.

## This session in the order it happened

1. **The door family** (`oracles/nature/scenarios/door/`, eleven scenarios, ten passing) and its
   two rows: `interact::sound_draws` — a door, a trapdoor or a gate pays one `nextFloat` of the
   level's random for its sound's pitch, and only when its open state moves (nature priced it to
   the step); and `FenceGateBlock.updateShape` — `in_wall` read from the two cells on the gate's
   quarter-turn, with `neighbor`'s direction row carrying `clockwise`.
2. **`git merge port/judge`** (the integrator's 248 PASS into this lane): the only real conflict
   was one defect ported twice — my `OpenableClass::pitch_draws` and port/judge's
   `interact::sound_draws`. The integrator's name stays, mine goes, my test is adapted to it; the
   gate's shape row and `neighbor::clockwise` are mine alone and stand. `verdicts.txt` takes
   port/judge's baseline and `--accept` re-adds this lane's ten rows: **258 PASS** on the merge.
3. **The gate on the merge**: `judge.sh` exits 0 with nothing fallen, `cargo test --release`
   green, `--accept` recorded.

## What b3 needs, measured, so the next step is small

I hold `queue/family-b3` (`tnt_primed`, `minecart_on_rail` and their shrunk twins are its
scenarios). **b2 was taken** by another lane when I tried it. The law half is largely built and
unjudged: `law::tnt` carries `PRIMED` (an `AffineBody`), `DEFAULT_FUSE_TIME`, `fuse`,
`random_short_fuse`, `respond`, `spawn`; `law::minecart::Minecart::tick(world, CartConditions)`
is complete for rail motion and `come_off_track`, with `basis::body::MINECART` and `rail_wire`
beneath it; `items::ItemBody` + `items::tick` is the move-and-collide template a body copies.
What neither has is a body in `SimWorld` (`boats`, `pearls`, `items`, `living_entities`,
`falling_blocks` are the vectors today) and a line in `sim::step_tick` to run it.

**Step 0 is the judge's and it is not mine to write**: `Held` in `engine/law/src/bin/judge.rs`
has no TNT and no minecart variant and its `summon` arm refuses both, so both scenarios are
`REFUSED` and no law work can be judged until those rows exist. The recipe keeps `judge.rs` in
its *Never* list, so I have not touched it; the integrator's two rows (a `Held::Tnt`,
a `Held::Minecart`, and the two `summon` cases over `law::tnt`/`law::minecart`) unblock the
whole family. The law steps after that, each its own judged scenario and commit: (1) a primed TNT
falls and rests (a 20-tick world, no explosion); (2) its fuse burns and it explodes, cells judged
against `blast`; (3) a minecart falls onto stone and slows; (4) a cart rolls a straight rail,
`E` rows judged.

One thing to measure and not to guess when the fuse step starts: `tnt::random_short_fuse` is the
lightning path's, not the summon's, so whether `tnt_primed` spends a draw on its fuse is a
question for `tnt_primed`'s own trace (`R t n seed` and the fuse's `Fuse` path), not for the row.

## The wall the whole queue still stands on, unchanged

`Nature.resetEntityIds` now zeroes `ServerLevel.ENTITY_COUNTER` per scenario, so a body's id is
its creation order in that scenario and `Mob.serverAiStep`'s `(tickCount + id) % 2` is derivable
— b2 is playable by its own holder without a harness change. The item body has landed in the
judge (`Held::Item`), so b1 is done. What remains refused is `cmd`, and the two bodies above.

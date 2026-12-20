# Lane m1-mob-draws: mob own-random draw schedules vs the 26.2 jar

Goal: make every mob's own random draw schedule match the 26.2 jar tick by tick (AI goals,
look-around, ambient sound, idle), so the cow/skeleton/wolf scenarios stop parting on the mob's
random.

## Progress

- **berry_bush_hurt: landed by lane g1 on claude/untangle, not by this lane.** This lane first
  ported it independently (a `stuck` column on the entity table, a `stuck` parameter on
  `basis::body::travel_in`, the berry `entityInside` pass in `tick_living`); the integrator's
  rebase kept g1's wiring instead — `travel_in`'s `stuck` parameter fed fresh each tick from the
  `checkInsideBlocks` cell walk, honey slide and powder snow beside the berry hurt — and this
  lane's first commit carries only the hunt bound and the look delay below. The root cause g1
  fixed: nature's cow walking into a `sweet_berry_bush[age=2]` is hurt at tick 1
  (`SweetBerryBushBlock.entityInside` → `hurtServer(sweetBerryBush, 1.0)`; the two voice-pitch
  draws land after the AI draws, because `LivingEntity.aiStep` calls `applyEffectsFromBlocks` @638
  after `travel` @617), and from tick 2 its velocity is exactly zero (`Entity.makeStuckInBlock`
  writes `stuckSpeedMultiplier = (0.8, 0.75, 0.8)` and `Entity.move` multiplies the movement by
  it, then `setDeltaMovement(ZERO)`).
- **Falling-block knockback wired: cow_under_anvil ROSE (PASS, 427 lines).** The anvil lands in the
  cow's own column, so `dealDefaultKnockback`'s non-projectile direction (source position less the
  body's) is degenerate and the jar's `knockback` retries with four `nextDouble`s on the hurt
  body's random before normalizing — nature's t34 velocity is exactly `|v| = 0.4` along that retry
  direction (`vx 0.393`, `vz −0.074`, `vy = min(0.4, vy/2 + 0.4)`). The law applied the damage and
  no knockback at all. Ported into the one funnel: `apply_living_hurt` takes a
  `knockback: Option<(f64, f64)>` direction, applied in the landed arm after the damage and before
  the death check and the hurt sound's cosmetic draws — the jar's order (`hurtServer` @352-367),
  which matters because the retry draws must land before the cosmetic floats. The falling-block
  site passes `Some((fb.pos − body))`; every other site passes `None`, its type being in
  `NO_KNOCKBACK` (fire, lava, fall, berry, drown, cram, generic, explosion — tag read out of the
  jar's data) or wired just after the funnel (projectiles, player attacks — draw-order equivalent
  while their directions are not degenerate). Not modeled: `spear` alone among the player's blows
  is in `NO_KNOCKBACK`; no scenario plays one.
- **PanicGoal ported: mace_attack_cow, mace_attack_cow-min and spectral_arrow_glow ROSE.** The hurt
  cow panics: `PanicGoal.canUse` → `shouldPanic()` reads `getLastDamageSource().is(PANIC_CAUSES)`.
  The jar facts, all read off the 26.2 bytecode and data: `lastDamageSource` is written at
  `hurtServer` @449-451 — past the three early outs and the hold's early return, in **both**
  invulnerability arms (the difference arm falls through to the write; only `amount <= lastHurt`
  inside the hold returns before it) — gated on the pre-armour amount being positive (a shield's
  block would write too; the law's bodies never block), and it persists until the next landed hurt.
  Not on fire, `canUse` is `findRandomPosition` = `DefaultRandomPos.getPos(mob, 5, 4)` — ten
  candidates × three `nextInt`s = exactly the 30 steps mace_attack_cow was missing. Ported: a
  `panic_memory` bool on `Mob`, written by the `apply_living_hurt` funnel per the damage type's tag
  membership (true for fire, lava, projectiles, player attacks, explosions; false for fall, falling
  block, cram, berry, drown, generic), read into `Senses` for `Rule::Panic { speed_modifier }`
  (can_use = memory ∧ `random_pos(world, pos, 5, 4, false, r)`; start and continues as Stroll's;
  stop clears only the goal's own running flag, not the navigation), and the slot in each kind's
  schedule at the jar's priority 1 and speed — cow 2.0, pig 1.25, chicken 1.4, sheep 1.25, strider
  1.65. GRAZER split into COW/PIG/CHICKEN_SCHEDULE because the speeds differ (pig's stroll/look
  priorities are the jar's own 6/7/8); the strider's panic sits first, its registerGoals order.
  Not ported: the on-fire `lookForWater` branch — a strider's `isOnFire` is constant `false` and no
  scenario body panics on fire with water inside the (5, 1, 5) search, and the branch spends no
  draws either way. **spectral_arrow_glow's root cause was this same missing panic, not the effects
  system** — the arrow's hit panics the cow in nature too; the glowing effect itself stays unjudged.
- **noActionTime fixed: blaze_hover_draw, blaze_hover_draw-min and zombie_into_water ROSE.**
  The jar facts, all read off the 26.2 bytecode: `Monster.aiStep` = `updateSwingTime` +
  `updateNoActionTime` + `super.aiStep`, and `updateNoActionTime` adds **+2** when
  `getLightLevelDependentMagicValue() > 0.5f` — the value `LevelReader` computes as
  `lerp(ambientLight, raw/(4−3·raw), 1)` over `getMaxLocalRawBrightness` at the **eye** block
  position, which passes 0.5 exactly at brightness 13 (12 sits on 0.5 and fails). The level's tick
  runs `Mob.checkDespawn()` over every body **before** the body's own tick, and it zeroes
  `noActionTime` when the nearest player is inside the no-despawn distance — a constant **32**
  blocks for every category — or when persistence is required; `LivingEntity.hurtServer` zeroes it
  after its three early outs and **before** its invulnerability gate. Ported: a `monster` flag on
  `Row` (the 34 kinds whose `extends` chain reaches `Monster`, walked off `javap` over all 1131
  entity classes — `Ghast`/`Phantom` extend `Mob` directly, `Slime` `AgeableMob`, `Shulker` and
  `IronGolem` `AbstractGolem`, so none of them counts; `WitherBoss` does), the +2 in `Mob::ai`
  keyed on the same `Senses::sky` brightness the burn reads (pre-move eye), the checkDespawn
  near-player reset in `think`, and the hurt reset in `apply_living_hurt`. Gaps noted: the
  persistence arm and the far-despawn `nextInt(800)` roll (needs noActionTime > 600) are not
  ported, and the calendar path (`Mob::idle`/`Mob::tick`, unit-test only) keeps its +1 — it has no
  light read. Measured against the instrumented harness: zombie noAction = 3 × tickCount exactly
  (99 at t33, 102 at t34) even in water, cows near the player stay at 1.
- **strider_lava_walk-min ROSE (PASS); the full scenario's random parting is gone.** The strider had
  no schedule at all, so the law's body made no draws where nature's t1 spends six (ambient gate,
  the go-to-lava wait roll, its two start rolls, two look floats). Ported from the 26.2 bytecode:
  `STRIDER_SCHEDULE` (no float — a strider walks on lava; go-to-lava 4 MOVE|JUMP, stroll 7 interval
  60, look-at-player 8, look-around 8, look-at-strider 9; panic/breed/tempt/follow-parent are no
  slots, they draw nothing without a hurt, partner, food or parent), `Rule::GoToLava` over
  `MoveToBlockGoal` (in-lava gate with no draw, `nextStartTick` counting down one per selector turn
  and redrawing `reduced(200 + nextInt(200))` when spent, `findNearestBlock`'s ring — y zigzag
  {−1, 0, −2, +1, −3}, radius 0..8, first lava with air above, no draws — start's
  `nextInt(nextInt(1200)+1200)+1200` dropped, running MOVE|JUMP with the every-tick re-stroke, and
  `canContinueToUse` = `!isInLava && isValidTarget`), and `Rule::StrollDefault` for the plain
  `RandomStrollGoal`'s `DefaultRandomPos` point (no land roll, no water branch — the water-avoiding
  `Rule::Stroll` would draw an extra float). **The full scenario still FAILs, now at tick 6 on
  `on_ground` (nature 1, law 0) — the draw schedule matches; the parting is the movement mechanic
  below.**
- **strider_lava_walk t6 `on_ground`: `Strider.tick`'s `floatStrider()` is not ported.** After the
  whole living tick, a strider in lava whose box bottom stands above the liquid column's top —
  `Block.column(16, 0, 8)`, so cell y + 0.5, read as `entityBottom > cellY + 0.5 − 1e-5`
  (`EntityCollisionContext.isAbove`) — with no lava in the cell above, gets `setOnGround(true)`
  (nature stands on the surface, box bottom ≈ 1.855); still sinking, or with lava above, and the
  lava damps the velocity ×0.5 and lifts it +0.05. The law's generic travel sinks the strider
  through the lava instead. Also unported from `Strider.tick`: the suffocating-out-of-lava check
  (warm blocks / `getFluidHeight(LAVA)`) and the tempted/panicking happy sounds (both draw only
  when tempted or panicking, which no scenario here is). This is a travel mechanic, not a draw
  schedule — the next commit's work.
- **Rule::Hunt bound fixed.** The jar's `NearestAttackableTargetGoal` constructor stores
  `randomInterval = reducedTickDelay(10) = 5`; the law drew `next_int(10)`. Same step count,
  different roll values (f3-mob-ai had already flagged this as a latent bug). No verdict moved by
  itself (RNG-state partings are step-count based).
- **Rule::Look duration fixed, and the witness test corrected against the jar.** `LookAtPlayerGoal.start`
  is `lookTime = adjustedTickDelay(40 + nextInt(40))`; `Goal.adjustedTickDelay` is
  `requiresUpdateEveryTick() ? i : reducedTickDelay(i)` and the look inherits `false`, so the sum is
  halved (`Mth.positiveCeilDiv`) — 20..40 AI turns, not the raw 40..80. Verified empirically with an
  instrumented copy of the Nature harness (jobs/lanes/nature-dbg, original untouched): a cow whose
  look drew a 3 ran ceil(43/2) = 22 AI turns and stopped exactly on the 44th tick after its start.
  The old witness test encoded the raw-40 behavior; it now encodes the halved timeline (roll 0 → 20
  turns, gate re-asked at tick 41).

## Root causes found for the remaining mob-random partings (not yet fixed)

- **skeleton_in_daylight t11 — root cause found: the law's light model, not the goal model.**
  `Monster` overrides `getWalkTargetValue(pos)` to `-(getLightLevelDependentMagicValue(pos) − 0.5)`,
  so `FleeSunGoal.getHidePos` keeps the first candidate that is **not sky-visible AND bright**
  (magic > 0.5, brightness ≥ 13) and returns early — the law's comment ("`getWalkTargetValue` is
  0.0 for every kind") is wrong for every Monster. The instrumented harness shows nature's
  `FleeSunGoal` (prio 3) **running from t9** and `RestrictSunGoal` (prio 2) from t1 — nature kept a
  candidate on t9's whole turn after spending all thirty draws (the last candidate), started, and
  moved; the law's `Rule::FleeSun` never keeps one. The kept candidates are cells **under the
  platform edge, side-lit through the rim** (bright ≥ 13 with a block overhead) — exactly the
  horizontal sky-light propagation the law's `sky_level` declares it does not carry ("the closure
  that lights a shadow from its rim"). Porting this needs a real light-propagation model, not a
  goal-arm edit; it is the law's acknowledged light frontier, not a draw-schedule bug. Also seen in
  the trace: nature's noActionTime resets at t2 and t6 (fire hurts — `hurtServer`'s reset, already
  ported) and grows +3/tick otherwise (the noActionTime fix).
- **mace_attack_cow t26 (−30 steps, cow's own random) and -min — FIXED by the panic port above**
  (both ROSE). The root cause was the missing `PanicGoal`: `mace_smash` ∈ `is_player_attack` ⊆
  `PANIC_CAUSES` (tag chain read out of the jar's data), and `findRandomPosition` =
  `DefaultRandomPos.getPos(mob, 5, 4)` = exactly the 30 missing steps.
- **powder_snow_sink t160 (−2 steps)**: new since g1's powder-snow stuck landed (was y at t11).
  Cause unread.
- **wolf_and_sheep**: now position partings (wolf x t11, sheep x t16 — the law's mobs move when
  nature's stand still). f3's finding: the law's strolls start earlier than nature's, a
  draw-order or parity class issue; the min variant PASSes.
- **phantom_air / -min**: f3 attempted a full port (`PhantomMoveControl`, circle goal, anchor) and
  **reverted** it — the RNG matches through tick 1 but the movement does not. Known-hard; the
  attempt's notes are in f3's lane file.
- **cmd_effect t1 (−27)**: the effects system (poison) is not ported — a frontier gap, not a
  draw-schedule bug. spectral_arrow_glow is no longer here: its root cause was the missing panic
  (above), and it ROSE with the port.
- **cow_under_anvil t34 (vx) — FIXED by the falling-block knockback above** (ROSE, PASS). The root
  cause was the missing `dealDefaultKnockback` on the falling-block hurt: the anvil lands in the
  cow's column, the direction is degenerate, and the jar's retry spends four `nextDouble`s on the
  cow's random — the residual f6 measured after its own wiring attempt (vx 0.198 vs nature's
  0.393) was that wiring's own error, not the cow's random; with the retry inside the funnel
  before the cosmetic draws, the whole 60-tick scenario matches.

## Verdicts

Lane start (old base): `INERT 8 PASS 547 FAIL 65; rose 0, fell 0`.
Pre-rebase tip (old base): `INERT 8 PASS 552 FAIL 60; rose 5, fell 0`.
**Rebased onto claude/untangle** (g1's berry/stuck wiring kept; the one-body fold's accessors
adapted — the noActionTime hunks applied unchanged, the strider commit applied clean), then
**re-rebased onto the new tip 6177b552** (v1-versions' per-version tables + r1-redstone; all four
commits replayed with zero conflicts — `git merge-tree --write-tree` clean; the new judge.sh builds
with `PATHTRACING_MC_VERSION` and per-version baselines itself). After the first rebase:
`INERT 8 PASS 574 FAIL 50; rose 4, fell 0`; after the second: `INERT 8 PASS 580 FAIL 44; rose 4,
fell 0` — **blaze_hover_draw**, **blaze_hover_draw-min**, **zombie_into_water** and
**strider_lava_walk-min** rose on both bases (berry_bush_hurt is already PASS there via g1);
strider_lava_walk's first parting is the unported `floatStrider` mechanic at t6.
After the panic port: `INERT 8 PASS 583 FAIL 41; rose 3, fell 0` — **mace_attack_cow**,
**mace_attack_cow-min** and **spectral_arrow_glow** rose; every panic-affected PASS held
(tnt_fuse_blast, shulker_bullet_levitate-min, spectral_arrow_glow-min/-min-min,
strider_lava_walk-min, wolf_and_sheep-min, cmd_damage, berry_bush_hurt, powder_snow_sink-min), and
strider_lava_walk's first parting stayed at t6 on_ground.
After the falling-block knockback: `INERT 8 PASS 584 FAIL 40; rose 4, fell 0` against the committed
baseline — **cow_under_anvil** rose on top of the panic port's three (the baseline predates both
commits); relative to the panic commit only cow_under_anvil moved, and shulker_box_lid_lifts_cow's
t33/t39 x partings are unchanged (its falling block is not the parting's cause).
Full judge and `cargo test --release` (all suites, 0 failed) run before each commit.

Tooling left untracked in jobs/lanes/ (per lane convention): lcgsteps.pl, rngdiff.pl, decode.pl,
traces/, javap/ dumps, and nature-dbg/ — an instrumented *copy* of the Nature harness that dumps
per-tick goal-selector state (`G` lines) and was used to settle the look duration, the noActionTime
rate, and the strider's goal states empirically. Run it with
`bash jobs/lanes/nature-dbg/run-dbg.sh <scenario.txt>`.

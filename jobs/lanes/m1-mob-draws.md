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

- **blaze_hover_draw t35 (+1) and zombie_into_water t35 (+61) share one root cause:
  `noActionTime`.** `Mob.serverAiStep` raises it +1 every tick, and `Monster.aiStep` calls
  `updateNoActionTime()`, which adds **+2 more when `getLightLevelDependentMagicValue() > 0.5f`**
  (daylight). Monsters in daylight therefore gain +3/tick (measured: blaze noAction = 3 × tickCount)
  and cross `RandomStrollGoal`'s `checkNoActionTime && noActionTime >= 100` gate — which returns
  false *before* the roll — at tick 34 (3×34 = 102; t33 = 99). Nature's stroll roll disappears from
  t35 (whole turns lose one draw); the law increments only +1/tick (mob.rs `ai`/idle), so its gate
  closes at t100 and it still rolls at t35 — the zombie's roll is 0, so the law starts a stroll in
  water (+61 steps) where nature never asks. The law fix (not made in this lane): +2 per tick for
  Monster kinds when the light magic value at the body's position exceeds 0.5.
- **strider_lava_walk: fully decoded, schedule not yet written.** The instrumented harness shows
  `StriderGoToLavaGoal` running from tick 1: `MoveToBlockGoal.canUse` draws `nextInt(200)` (wait =
  ceil(282/2) = 141), then `findNearestBlock` — whose y search **zigzags down** (loop variable
  0, 1, −1, 2, −2; cell = blockPos + (m, local5−1, n), so y-offset ∈ {−1, 0, −2, +1, −3}) — reaches
  the lava at y=1 from blockY=3 and starts (start draws 2: `maxStayTicks =
  nextInt(nextInt(1200)+1200)+1200`). Running, it holds MOVE|JUMP and blocks the stroll (7) and
  look-around (8) on whole turns t3/t5 (the two look goals still draw: LOOK is free), giving t1 = 6,
  t3 = t5 = 3. It stops at t7's cleanup (`isInLava` true from t7's baseTick: the box bottom at
  y = 1.855 is inside the lava cell), and from t7 the in-lava `canUse` returns false with no draw,
  so every whole turn draws 5 (ambient + stroll I30 + look + look-around + look2) and every off turn
  1. A `STRIDER_SCHEDULE` plus a GoToLava rule (wait, ring search, start draws, running state,
  stroke to the block) is the remaining work.
- **skeleton_in_daylight t11**: nature's FleeSun 30-draw block stops at t11 though all five
  preconditions appear constant-true; noActionTime at t11 is 33, so it is not the stroll gate.
  Unresolved.
- **cmd_effect t1 (−27) and spectral_arrow_glow t9 (−28)**: the effects system (poison, glowing) is
  not ported — a frontier gap, not a draw-schedule bug.
- **cow_under_anvil t34 (vx)**: the f6 knockback + bury-in-`apply_living_hurt` wiring is still to be
  redone here (knockback parameter applied after damage before the cosmetic draws, passed from
  `tick_falling_blocks` and `hurt_by_projectile`; `bury` moved into `apply_living_hurt`). f6 measured
  the residual after that wiring as the cow's own random divergence — this lane's target.

## Verdicts

Lane start: `INERT 8 PASS 547 FAIL 65; rose 0, fell 0`.
After this lane's commits: `INERT 8 PASS 548 FAIL 64; rose 1, fell 0` — **berry_bush_hurt** bought.
Full judge and `cargo test --release` (all suites, 0 failed) run before each commit.

Tooling left untracked in jobs/lanes/ (per lane convention): lcgsteps.pl, rngdiff.pl, decode.pl,
traces/, javap/ dumps, and nature-dbg/ — an instrumented *copy* of the Nature harness that dumps
per-tick goal-selector state (`G` lines) and was used to settle the look duration, the noActionTime
rate, and the strider's goal states empirically. Run it with
`bash jobs/lanes/nature-dbg/run-dbg.sh <scenario.txt>`.

# Lane f4-projectiles — findings

Targets: ghast_fireball, ghast_fireball-min, wither_skulls, wither_skulls-min,
snowball_hurts_blaze, spectral_arrow_glow, egg_throw_hatch, egg_throw_hatch-min,
bow_threshold_shot-min.

## Bought this lane

- **bow_threshold_shot-min** (commit de11ea91): `Projectile.shootFromRotation` adds
  `shooter.getKnownMovement()`; for a ServerPlayer that is `lastKnownClientMovement`
  (Vec3.ZERO — nature's player sends no client move packets), not `deltaMovement`.
  The law passed the falling player's wanted movement, bending only vy. Added
  `known_movement: Vec3` to `SimPlayer`; three call sites now use it.
- **egg_throw_hatch, egg_throw_hatch-min** (commit 54a21c1e): nature's login
  constructs the `ServerPlayer`, and `Entity`'s constructor takes
  `ServerLevel.getNextEntityId()` from the same counter every later body draws its
  number from. The law installed the player without taking an id, so every later
  body's id was one low and its AI parity (`Mob.serverAiStep`'s
  `(tickCount + id) % 2`) was inverted. `SimWorld::place_player` now takes the id
  before installing the player; the judge's None-branch calls it. judge.rs was
  touched because the egg targets were blocked by the harness installing the player
  without the login's entity id.

Note: bow_threshold_shot-min re-shows as ROSE against the checked-in baseline
(verdicts.txt is out of lane scope and stays stale); that is expected.

## Remaining targets — all blocked on mob.rs AI, out of this lane's scope

Lane scope was engine/law/src/projectiles.rs, fireball.rs, pearl.rs, combat.rs and
the projectile parts of sim.rs; mob.rs only a post-hit hook call. Each remaining
target parts inside mob AI (goal selection, move control, customServerAiStep), so
no in-scope fix exists — these are findings, not patches.

### snowball_hurts_blaze (FAIL)

After the player-id fix the first parting moves to t4, on the blaze's y:
nature 1.6434288163842203, law 1.6359840156469347.

- Nature blaze per-tick LCG steps t1..t12: `9 38 1 1 1 1 1 1 1 1 1 1`; the law
  pre-fix ran `9 3 5 1 5 1 5…`. Probe `probe_idle_blaze` (player+blaze, no throw)
  proves nature's blaze has EVEN whole turns (t2: 36 draws = stroll gate passes +
  ~31 LandRandomPos draws; t4/t6: 5) — parity, not the hurt chain, caused the t2
  gap. The hurt chain itself draws only ~2 (getVoicePitch 2 nextFloats; the
  knockback randomization loop is not triggered since x²+z²≈2.15 ≫ 1e-5;
  `dealDefaultKnockback` uses the projectile's negated deltaMovement x,z as
  direction, strength 0.4).
- From t4 nature's blaze runs HurtByTargetGoal (target=player from the t2 hurt;
  locks TARGET, blocks the hunt gate) + BlazeAttackGoal (locks MOVE|LOOK → all
  gates blocked → 1 draw/tick) + `Blaze.customServerAiStep` hover:
  `vy += (0.3 − vy) * 0.3` when `target.getEyeY() > blaze.getEyeY() +
  allowedHeightOffset`; `allowedHeightOffset = (float)random.triangle(0.5, 6.891)`
  rerolled every 100 ticks (`nextHeightOffsetChangeTick`). The law models the
  draws (BLAZE_SCHEDULE `height: 100`) but not the movement — that is the t4 y
  parting.
- BlazeAttackGoal bytecode captured (javap dump in /tmp/bag.txt):
  requiresUpdateEveryTick; tick decrements attackTime; d3<4 → melee (attackTime=20,
  doHurtTarget) + moveControl.setWantedPosition; else d3<followDist² && los →
  attackStep++ (==1 → attackTime=60, setCharged(true); ≤4 → 6; else 100, step=0,
  setCharged(false)); attackStep>1 → ONE fireball/tick:
  `Vec3(triangle(dx, 2.297*sqrt(sqrt(d3))*0.5), dy, triangle(dz, …))` (2 triangles
  = 8 steps), `new SmallFireball(level, blaze, vec.normalize())`,
  setPos(x, blaze.getY(0.5)+0.5, z), addFreshEntity; lookControl.setLookAt(target,10,10).

Needs: mob.rs BlazeAttackGoal + HurtByTargetGoal + the customServerAiStep hover
movement. Out of scope.

### spectral_arrow_glow (FAIL)

Cow random parts at t9: the law took 28 LCG steps fewer. Nature cow steps
t1..t24: `4 1 4 1 4 1 6 1 32 1 32 1 34 1 32 1 32 1 34 1 34 1 34 1`; the law matches
through t8.

- Root cause: **PanicGoal** (priority 1, MOVE flag) activates after the t7 arrow
  hurt (`minecraft:arrow` ∈ `#minecraft:panic_causes`, verified in jar data).
- canUse → findRandomPosition → `DefaultRandomPos.getPos(mob,5,4)` =
  `RandomPos.generateRandomPos`: 10 attempts × `generateRandomDirection`
  (3 nextInts, bounds 11/9/11) + validity (isOutsideLimits / isRestricted /
  isNotStable = `isStableDestination` = block BELOW `isSolidRender` / hasMalus) =
  30 draws/whole turn; first valid candidate wins (all score 0.0).
- 32-draw turns = panic found a position → starts → locks MOVE (blocks
  stroll+lookaround); 34-draw turns = returned null.
- `start()` → `navigation.moveTo` → `GroundPathNavigation.canUpdatePath()` =
  onGround ‖ isInLiquid ‖ isPassenger — the cow is airborne at every panic-start
  turn here, so createPath returns null and the cow never runs (positions match
  the law through t24; only the random stream diverges).

Needs: mob.rs PanicGoal + a post-hit hook recording the last damage source.
Out of scope.

### ghast_fireball, ghast_fireball-min (FAIL)

- Partings: level random at t54 (min) / t75 (full), law 1435/1429 draws fewer;
  `fireball#t38/t56` nature has it, the law never made it; ghast parts at tick 1
  on yaw (min: nature −0.0, law −90.5) / x (full: law moves −0.047, nature still);
  player vx+Health at t54/t75; 6 fire cells at t75.
- Needs GhastShootFireballGoal (20-tick charge once the target is within 4096 sq
  blocks and seen; fireball spawned 4 blocks along the view vector) + ghast
  look/move control + the fireball body + blast. The ghast goal and controls are
  mob.rs; the fireball body/blast would be fireball.rs (in scope) but is
  unreachable without the goal that spawns it.

### wither_skulls, wither_skulls-min (FAIL)

- Partings: wither parts at tick 1 on x (nature +0.0085 east, law still);
  wither_skull bodies never made (born t11/t14/t17…); level random 1397/1392 draws
  fewer by t28/t30 (nine nextGaussian/tick head smoke + barrage draws); player vx
  at t28/t30; full also `item#t80` nature-only. Scenario comments cite
  `RangedAttackGoal(1.0, 40, 20)` throwing wither_skulls.
- Needs the WitherBoss AI (mob.rs). Out of scope.

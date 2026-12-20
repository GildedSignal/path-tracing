# Lane f3-mob-ai: Nature mob-AI targets

Goal: make warden_stand, warden_stand-min, wolf_and_sheep, skeleton_in_daylight, zombie_into_water,
enderman_in_water, phantom_air, phantom_air-min pass bit-exact.

## Progress

- **enderman_in_water: ROSE.** Root cause was the judge's `flat` preset margin (16 blocks) being
  smaller than the enderman's teleport range (32 blocks). Nature's teleport target landed at local
  x=37.11, outside the law's flat preset (max local x=31), so the law's `BoxWorld` returned AIR and
  the teleport pre-scan found no solid ground. Fixed by widening the margin to 48 in judge.rs
  (harness block: the flat preset must cover the widest block read a body can reach). Also added
  the jar's `randomTeleport` destination validation (`noCollision` + `!containsAnyLiquid` +
  restore-on-failure) to sim.rs — correct port of `LivingEntity.randomTeleport` regardless of
  whether it was the triggering gap.
- **phantom_air / phantom_air-min: port attempted, not bit-exact; reverted.** Ported
  `PhantomMoveControl` (`steer_phantom`), `PhantomCircleAroundAnchorGoal` (`Rule::PhantomCircle`,
  `phantom_select_next`, `phantom_circle_tick`), `Control::Phantom`, `flying: true` on the row, and
  the schedule entry, plus the `RandomSource::next_boolean` infrastructure. Verified line-by-line
  against the bytecode: `steer_phantom`, `phantom_select_next`, `phantom_circle_tick`, `start()`,
  `Mth.approach`/`approachDegrees`/`degreesDifference`/`wrapDegrees`, and the `sin.bin` table all
  match the jar exactly (sin.bin entries verified bit-for-bit against `(float)Math.sin(i /
  10430.378350470453D)`). The RNG matches nature through tick 1 (8 LCG steps). The phantom moves in
  the right direction with the right yaw (-4.0). The remaining gap is in the velocity magnitudes.
  **Key finding:** with the anchor at `blockPosition()` (current law behavior, matching the trace's
  `anchor_pos [20487,5,7]`), the tick-1 x parting is 0.00027. With the anchor at
  `blockPosition().above(5)` (what `finalizeSpawn` would set), the parting drops to 0.0000068 —
  40x closer. This strongly suggests nature's anchor is at `above(5)`, but the Nature harness's
  `summon` op does not call `finalizeSpawn` (verified: `type.create` → factory, `addFreshEntity` →
  `addEntity` → `entityManager.addNewEntity`, none call `finalizeSpawn`), and the trace shows
  `anchor_pos [20487,5,7]` (changed at tick 1, meaning it was null at tick 0 and set by
  `selectNext`). The contradiction is unresolved. Also found: the jar applies `reducedTickDelay`
  to `NearestAttackableTargetGoal`'s random interval (constructor bytecode: `randomInterval =
  reducedTickDelay(10) = 5`), but the law's `Rule::Hunt` uses raw `TARGET_INTERVAL = 10`. This
  doesn't affect the RNG state for the phantom seed (both take 1 LCG step) but is a latent bug.
  All phantom WIP changes reverted; only this finding is committed.

## Verdicts at lane start

| scenario | verdict | first parting |
|---|---|---|
| phantom_air.txt | FAIL | phantom x tick 1: nature 20487.5016, law 20487.5 |
| phantom_air-min.txt | FAIL | phantom x tick 1: nature 30727.5013, law 30727.5 |
| warden_stand.txt | FAIL | level random tick 3 (1 step short); warden random tick 1 (31 steps short) |
| warden_stand-min.txt | FAIL | level random tick 1 (1 short); warden random tick 1 (1 short) |
| enderman_in_water.txt | FAIL | enderman x tick 2: nature teleported to 24613.11, law stayed 24583.5 |
| skeleton_in_daylight.txt | FAIL | skeleton x tick 11: nature 8200.5625, law 8200.5; Fire 81, HurtTime 50, Health 6 unjudged |
| zombie_into_water.txt | FAIL | zombie random tick 35: law 61 LCG steps MORE than nature |
| wolf_and_sheep.txt | FAIL | wolf x tick 11 (law moved, nature still); sheep x tick 16 (law moved, nature still) |

Already PASS: enderman_in_water-min, enderman_in_water-min-min, skeleton_in_daylight-min,
skeleton_in_daylight-min-min, wolf_and_sheep-min, zombie_into_water-min.

## Findings per target

### phantom_air / phantom_air-min — missing flight AI (not ported)

The law's PHANTOM row is `kind("minecraft:phantom", &[])` with `control: Control::Ground`,
`flying: false`, and PHANTOM_SCHEDULE has `goals: &[]`. Nature's phantom at tick 1 has non-zero
velocity and has moved ~0.0017 in x; the law's stands still.

The jar's Phantom:
- `travel(Vec3)` calls `travelFlying(vec3, 0.2f)` = `travelFlying(vec3, 0.02f, 0.02f, 0.2f)`:
  no gravity, flat drag (0.8 water / 0.5 lava / 0.91 air) after the move. The `moveRelative`
  friction (0.2 air) is a no-op because PhantomMoveControl writes `deltaMovement` directly and
  leaves `xxa/zza` at zero.
- `PhantomMoveControl.tick()` writes `deltaMovement` directly:
  `current + (target_vel - current) * 0.2`, where target_vel is computed from the direction to
  `moveTargetPoint` with a speed that approaches 1.8 or 0.2 depending on the yaw difference.
- `PhantomCircleAroundAnchorGoal` (priority 3): `canUse()` true when no target;
  `start()` draws `nextFloat` (distance = 5 + f*10), `nextFloat` (height = -4 + f*9),
  `nextBoolean` (clockwise), then `selectNext()`; `tick()` draws
  `nextInt(adjustedTickDelay(350))` and `nextInt(adjustedTickDelay(250))`, then `selectNext()`.
- `selectNext()` sets `anchorPoint = blockPosition()` if null, then computes
  `moveTargetPoint = anchor + (distance*cos(angle), -4 + height, distance*sin(angle))`.
- `finalizeSpawn` sets `anchorPoint = blockPosition().above(5)` — the law does not model
  finalizeSpawn (README: "has no row: the parting names it"), so the law's anchor would be
  `blockPosition()` (from selectNext's null-check) instead of `above(5)`, a different point.

Porting this exactly needs: a `Control::Phantom` move control (~50 lines), the circle goal with
its draws (~40 lines), the finalizeSpawn anchor (~5 lines), `flying: true` on the row, and
schedule entries. The attack-strategy and sweep goals return false without a target and draw
nothing, so they can be absent from the schedule. Estimated ~100 lines; not attempted this lane.

### warden_stand / warden_stand-min — Brain AI (not ported)

The warden's random is 31 LCG steps short at tick 1 (full) / 1 step short (min); the level's
random is 1 step short at tick 3 (full) / tick 1 (min). The N paths `listener.event_delay` and
`listener.selector.tick` name the vibration listener. The warden is a Brain-based mob
(`WardenAi`); `Brain.tick()` runs sensors and behaviors that draw on the body's random and the
level's. The frontier (`jobs/port-system/frontier.md`) lists Warden under "do not port yet".
Porting a Brain AI exactly (activities, memories, sensors, behavior packages, the vibration
listener's selector cadence) is a large system; not attempted this lane.

### enderman_in_water — teleport destination validation missing

The water-sensitivity hurt and the `hurt_teleport_roll` nextInt(10) are in sim.rs:7921. The RNG
matches nature through tick 2 (both at 29ff1045fa89), but nature's enderman teleports at tick 2
while the law's stays in the water until tick 5.

The jar's `EnderMan.teleport()` draws 3 randoms (nextDouble x, nextInt(64) y, nextDouble z),
then `teleport(x, y, z)`:
1. Pre-scan: from `BlockPos.containing(x,y,z)` down while the block AT the position does not
   `blocksMotion()`; stop at the first solid block or min Y.
2. If that block is not solid OR is water: return false.
3. Call `LivingEntity.randomTeleport(x, y, z, true)` with the ORIGINAL (x, y, z):
   a. Scan down from `BlockPos.containing(x,y,z)` while the block BELOW is not solid,
      decrementing y by 1.0 each step.
   b. When the block below is solid: `teleportTo(x, adjusted_y, z)`.
   c. Validate: `level.noCollision(this)` AND `!level.containsAnyLiquid(getBoundingBox())`.
   d. If validation fails: restore the original position, return false.

The law's sim.rs:7930-7960 has the pre-scan and the second scan but **omits step 3c/3d** — the
`noCollision` and `containsAnyLiquid` validation and the restore-on-failure. It also does not
check `level.hasChunkAt(pos)` before scanning. The law teleports whenever the second scan finds
a solid block below, without validating the destination box.

Whether this explains the tick-2 vs tick-5 divergence is not confirmed: the RNG matches at
tick 2, so both sides drew the same teleport target; if the law's scan found a solid block and
teleported, the position would change. The law's enderman rising in the water for ticks 1-4
(y: 1.0 → 1.04 → 1.086 → 1.15 → 1.23) before teleporting at tick 5 suggests the teleport roll
returned zero on ticks 1-4 in the law but non-zero on tick 1 in nature — which cannot happen
with identical RNG state unless the roll is drawn at a different point in the sequence. The
hurt-sound draws (2 nextFloats in `apply_living_hurt` when the hit lands) and the invulnerability
window interaction are the suspected divergence point; not resolved this lane.

### skeleton_in_daylight — RNG diverges at tick 11 (FleeSun goal?)

RNG matches nature through tick 10, then diverges:
- ticks 2→3, 4→5, 6→7, 8→9: 38 steps each (whole AI turns; includes FleeSun's 30 draws)
- ticks 3→4, 5→6, 7→8, 9→10: 2 steps each (non-whole turns)
- tick 10→11: nature 9 steps, law 38 steps

The 38-step whole turns include `FleeSunGoal.getHidePos()`'s 30 draws (10 candidates × 3
nextInts). The jar's `getHidePos()` returns early when a candidate satisfies
`!canSeeSky(candidate) && getWalkTargetValue(candidate) < 0.0f`; the law's `Rule::FleeSun`
always draws all 30 and returns false (comment: "no candidate is ever kept").

At tick 11 the law draws 38 (FleeSun ran) but nature draws 9 (FleeSun did not run). With
identical RNG state at tick 10, the same `canUse` calls should draw the same randoms. The
divergence means either the AI parity (`(tickCount + id) % 2`) differs — the law's entity ID
has different parity than nature's — or nature's FleeSun preconditions failed at tick 11
(skeleton no longer on fire, or sky not visible). Nature's trace shows Fire=154 at tick 11, so
`isOnFire()` is true.

**Entity-ID parity ruled out.** The jar's `Entity.getId()` throws on id=0 ("Tried to access
entity ID before ID assignment"), so the first assigned ID is >= 1. The law's
`take_entity_id()` starts `next_entity_id` at 0, increments first, returns 1 — the first entity
gets ID 1 in both. The AI parity formula `(tickCount + getId()) % 2 == 0 || tickCount <= 1`
matches the law's `ai_turn` exactly (verified against `Mob.serverAiStep` bytecode). With both
at ID 1 (odd), whole turns fall on odd ticks in both.

**FleeSun pre-condition analysis.** Nature's tick 10→11 draws exactly 9 steps (verified:
state[10] + 9 LCG steps = state[11]). A whole turn without FleeSun's getHidePos draws ~8-9
steps; with getHidePos it draws 38 (30 from getHidePos's 10 candidates × 3 nextInts). Nature
draws 9, so FleeSun's `canUse()` returned false BEFORE `setWantedPos()` — one of the 5
pre-conditions failed. The jar's `FleeSunGoal.canUse()` checks: (1) no target, (2)
`level.isBrightOutside()`, (3) `mob.isOnFire()`, (4) `level.canSeeSky(blockPosition())`,
(5) head slot empty. The skeleton is on fire (Fire=154, which requires `isSunBurnTick()` →
`isBrightOutside() && canSeeSky()`), so conditions 2-4 must pass. No target, no helmet in the
trace NBT. All 5 should pass — yet nature's canUse returns false. The law's `Rule::FleeSun`
models conditions 1-4 as `self.target.is_some() || !s.sky.0 || !s.on_fire || !s.sky.1`, where
`s.sky.0` is `sky_level >= DAYLIGHT` (geometric block check) and the jar's `isBrightOutside()`
is `getSkyDarken() < 4` (time-of-day check). These are different mechanisms that could diverge.
Unresolved this lane.

### zombie_into_water — 61 extra LCG steps at tick 35 (root cause unresolved)

The law draws 61 MORE LCG steps than nature at tick 35 (verified: law's RNG state is exactly
LCG^61(nature's state)). The RNG matches through tick 34, so all 61 extra steps are drawn at
tick 35 alone. Nature's per-tick draw pattern (computed from the trace's RNG states): whole
turns draw 9 steps (ticks 30-34) then 8 steps (ticks 35+), non-whole turns draw 2 steps. The
zombie enters water at tick 13 (`InWaterTime` starts counting from 0); `DrownedConversionTime`
stays -1 throughout — the drowning conversion NEVER triggers in this scenario (`inWaterTime`
reaches only ~22 of the 600 needed in 80 ticks). So the missing `Zombie.aiStep` conversion
logic is NOT the cause. The jar's `MoveToBlockGoal.canUse()` (modelled by `Rule::Seek`) draws
`nextInt(200)` only when `nextStartTick <= 0`, matching the law. The jar's `serverAiStep()`
increments `noActionTime` once per tick and resets it only in `checkDespawn()` when a player is
near — no player here, so it increments every tick, matching the law. The AI parity formula
`(tickCount + getId()) % 2 == 0 || tickCount <= 1` matches the law's `ai_turn`. Root cause of
the 61 extra steps at tick 35 is unresolved this lane.

### wolf_and_sheep — goal schedule RNG divergence

The law's wolf moves at tick 11 (nature: tick 17); the law's sheep moves at tick 16 (nature:
never in 20 ticks). WOLF_SCHEDULE and SHEEP_SCHEDULE exist with their goals. The law's mobs
start their stroll goals earlier than nature's, meaning the RNG draws in the goal selector
diverge before the stroll's `nextInt(reduced(120))` returns zero. The suspected cause is the
same class of issue as the skeleton: a draw-order or entity-ID-parity difference in the AI
selector. Not resolved this lane.

## What would unblock each target

- phantom: port PhantomMoveControl + PhantomCircleAroundAnchorGoal + finalizeSpawn anchor +
  `flying: true`; ~100 lines, exact against the bytecode above.
- warden: port WardenAi (Brain, vibration listener); large system, on the frontier's
  "do not port yet" list.
- enderman: add the `noCollision`/`containsAnyLiquid` validation and restore-on-failure to the
  teleport in sim.rs:7930-7960; then re-judge to see if the tick-2 divergence resolves or the
  hurt-sound draw order is the remaining gap.
- skeleton: determine whether the tick-11 divergence is entity-ID parity or a FleeSun
  precondition; if ID parity, the fix belongs in how the judge assigns entity IDs, not in mob.rs.
- zombie: port `Zombie.aiStep`'s inWaterTime/DrownedConversionTime and the conversion.
- wolf_and_sheep: same root-cause investigation as the skeleton.

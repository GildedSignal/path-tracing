# mob: the goals a kind can carry, and the leap and the shot as rows

Branch `w14/goals`, base `18a415d9`. `engine/law/src/mob.rs` grows two `Goal` variants and the
functions that run them; `engine/law/tests/data/mob.tsv` grows 15 witness rows and 7 kinds get a goal
they did not have; `engine/law/tests/mob_witness.rs` grows 2 tests, both of which drive the new rows
through the same `Mob::tick`; `engine/law/tests/mob_calendar.rs` grows 15 lines (the schedule's
equality and the seats); `scripts/witnesses.floor` 12200 → 12215. **No kind gets a branch**:
`mob_witness`'s `a_third_kind_is_a_row` is untouched, and nothing in the module asks what it holds.

## The answer, in one paragraph

**Two goals write the body; every other goal writes the navigation or needs someone else.** The law
already had `Goal::Wander` (a drawn point through `PathNavigation`) and `Goal::Melee` (a chase and a
blow). The jar's other goals split cleanly: those whose effect is the body's own state, and those
whose effect needs a second entity, a hand, or a control loop the law does not hold. The first group
is two: `LeapAtTargetGoal` — whose `start` calls `setDeltaMovement` itself — and `RangedAttackGoal`
over a kind whose `performRangedAttack` is a `Projectile.shoot`. Both are now rows, and the count of
kinds naming a goal rose 36 → 38, with 45 → 52 goal rows. The second group is refused per kind, in
the table below, because a row that fires at the wrong tick or at a body the jar would not have
picked is worse than a named gap.

## What I measured, and where

The jar is the 26.2 artefact `scripts/versions.json` names. The class bytecode was read twice: from
the client jar the table already cites (`clientSha256 40896ee9…`) and from the **server** artefact's
own nested `META-INF/versions/26.2/server-26.2.jar` (`183c0499…`), with `javap -p -c`. Both agree on
every number below, and the `# source:` head cite of `mob.tsv` is unchanged.

| What | From | Value |
|---|---|---|
| the leap's band | `LeapAtTargetGoal.canUse` @44-61 | squared distance in `[4.0, 16.0]` — two to four blocks |
| the leap's draw | `canUse` @74-94 | `nextInt(reducedTickDelay(5))` — one in three |
| the leap's gate order | `canUse` | no controlling passenger, a target, the band, `onGround`, then the draw |
| the leap's write | `start` @79-99 | `setDeltaMovement(dir.x, yd, dir.z)`; `dir = normalize()*0.4 + deltaMovement*0.2` when `lengthSqr > 1e-7`, else the raw difference |
| the leap's end | `canContinueToUse` | `!onGround()`; `stop` is not overridden |
| each kind's `yd` | `Cat`/`Ocelot` @ldc 0.3f, `Fox`/`Spider`/`Wolf` @ldc 0.4f | `0.3f`, `0.4f` (CaveSpider inherits `Spider`) |
| the shot's clock | `RangedAttackGoal.<init>` @4-6 | `attackTime = -1` |
| the shot's sight guard | `tick` @76-81 | `seeTime >= 5` stops the navigation; a firing tick with no sight returns **before** the clock resets |
| the shot's cadence | `tick` @190-213 | `floor(f*(max-min)+min)`; the llama passes `min = max = 40` |
| the shot's clamp | `tick` @165-173 | `Mth.clamp(f, 0.1f, 1.0f)` — handed to `performRangedAttack`, **dropped** by `Llama.spit` |
| the llama's goal args | `Llama.registerGoals` @58-71 | `RangedAttackGoal(this, 1.25d, 40, 20.0f)` at priority 3 |
| the llama's shot | `Llama.spit` @0-107 | direction `(dx, dy+horiz, dz)` with `dy = target.getY(1/3) - (getEyeY()-0.1)` and `horiz = sqrt(dx²+dz²)*0.2`, then `Projectile.shoot(..., 1.5f, 10.0f)` |
| `getY(1/3)` | `Entity.getY(double)` | `position.y + getBbHeight()*scale` |
| the control order | `Mob.serverAiStep` @166,223,239,255 | navigation → **MoveControl** → **LookControl** → JumpControl |

That last row corrected me. I first wrote that a look goal "changes nothing the law can see, because
`MoveControl` rewrites `yRot`". The jar says the opposite: `LookControl.tick` runs **after**
`MoveControl.tick` and writes the yaw the body then walks in. The claim is fixed in `mob.rs` and the
look family is refused for the true reason.

## What a row may name now

```rust
Goal::Leap   { yd: f32 }                                     // LeapAtTargetGoal
Goal::Ranged { speed_modifier, interval, radius, power, inaccuracy }   // RangedAttackGoal + the kind's shot
```

* **`Leap`** is the jar's `setDeltaMovement`, not `jumpFromGround`: it replaces the velocity, takes no
  max with what the body had, and adds no sprint term. The band, the draw and the `!onGround` end are
  the goal's own and live as `LEAP_NEAR`/`LEAP_FAR`/`LEAP_ALONG`/`LEAP_KEEP`/`LEAP_INTERVAL`; the row
  carries the kind's `yd`. `stop` is the inherited `Goal.stop`: it does not touch the navigation, so
  `stop(m, index)` now takes the goal index and leaves the route alone for a leap.
* **`Ranged`** is `RangedAttackGoal`'s clock on top of `body`'s shot. The shot is `body::spread`,
  `body::shoot` and `body::facing` — the three functions `body::launch` is made of — with the jar's
  direction from `Llama.spit`. **I could not spend `body::launch` literally**: `launch` takes a pitch,
  a yaw and a roll, and the llama hands `Projectile.shoot` a *direction vector*. Faking a pitch and a
  yaw to reach `launch` would have moved the spit. The three functions are witnessed against the jar
  already (`tests/jar.rs`), so the row composes proven pieces rather than a new kernel.
* Two of the jar's lines have nothing left to do once the numbers are the llama's, and they are named
  in the code instead of written as dead arithmetic: the clamped distance factor (the kind drops it)
  and `floor(f*(max-min)+min)` (equal bounds make it the interval).
* `Draw::Double` and `Draws::next_double` are new: a shot takes six `nextDouble`, and recording them
  as `Float` would have read the record with the wrong generator.
* `Step.shot: Option<body::Launch>` says what left the body; `MobTick.shots` carries it through
  `MobWorld`. Spawning the entity is the caller's, as the route already is.
* `Cadences` grows `leap` and `shot`, so a scheduled kind's turn still names the row of the bound it
  will draw against (two new evidence rows, `mob.tsv` lines 183 and 184, asserted in
  `mob_calendar.rs`).

## The seven rows

| kind | goal | numbers | jar |
|---|---|---|---|
| `cat` | `Leap` | `yd` 0.3f, priority 8 | `Cat.registerGoals` |
| `cave_spider` | `Leap` | `yd` 0.4f, priority 3 | `Spider.registerGoals` |
| `fox` | `Leap` | `yd` 0.4f, priority 10 | `Fox.registerGoals` |
| `ocelot` | `Leap` | `yd` 0.3f, priority 7 | `Ocelot.registerGoals` |
| `spider` | `Leap` | `yd` 0.4f, priority 3 | `Spider.registerGoals` |
| `wolf` | `Leap` | `yd` 0.4f, priority 4, before `Melee` at 5 | `Wolf.registerGoals` |
| `llama` | `Ranged` | 1.25, 40, 20.0f, shot 1.5f / 10.0f, priority 3 | `Llama.registerGoals`, `Llama.spit` |

**38 of the 86 kinds name a goal** (was 36); **52 goal rows** (was 45): 32 `wander`, 13 `melee`,
6 `leap`, 1 `ranged`. Only `cat` and `ocelot` were without any row — the other five already carried
a `wander` or a `melee`, and gain the goal the jar lists *before* it.

## Five witness rows moved their index, and nothing else moved

The row's `goals` list is the jar's priority order, so implementing a goal the jar lists earlier
shifts the later goals' index: `cave_spider`, `llama` and `spider`'s `wander` went 0 → 1, and
`wolf`'s `melee` 0 → 1 with its `wander` 1 → 2. No witnessed value moved — the goal and every number
on those lines are byte-identical, and with the leading `+`/`-` and the index stripped, every removed
line finds its added twin. The check prints **only the seven added rows**, nothing else:

```text
git diff -U0 -- engine/law/tests/data/mob.tsv | grep -E '^[-+]goal' | sed -E 's/^[-+]//; s/ [0-9]+ / /' | sort | uniq -c | awk '$1!=2'
```

```text
      1 goal cat leap 3e99999a - - - jar:Cat.registerGoals
      1 goal cave_spider leap 3ecccccd - - - jar:Spider.registerGoals
      1 goal fox leap 3ecccccd - - - jar:Fox.registerGoals
      1 goal llama ranged 3ff4000000000000 40 41a00000 - jar:Llama.registerGoals
      1 goal ocelot leap 3e99999a - - - jar:Ocelot.registerGoals
      1 goal spider leap 3ecccccd - - - jar:Spider.registerGoals
      1 goal wolf leap 3ecccccd - - - jar:Wolf.registerGoals
```

This is the same judgement `kinds.md` recorded for its four `point` pointers: an index that no longer
names its goal is a lie in a witness row, and a lie is worse than a diff. I did **not** add the new
shapes to the table's header for the same reason in reverse: the header is above every row, and 4 new
header lines would have moved `goal cow 0` off line 16 and `wander reduced_interval` off line 28 — the
two rows `mob_calendar.rs` names as a seat's evidence. The new shapes are documented in a comment
block *after* the rows instead, so no seat moved and `mob_calendar.rs` keeps its numbers.

## What I refused, per kind

Each refusal names the mechanism the row would need. None is a stub: a `Goal` variant that no test
could distinguish from `Wander` or `Melee` would be a lie with a friendlier signature.

| Family | Kinds | Why not a row |
|---|---|---|
| `PanicGoal`, `TamableAnimalPanicGoal`, `FoxPanicGoal`, `RabbitPanicGoal`, `PandaPanicGoal`, `TurtlePanicGoal`, `MountPanicGoal`, `PolarBear`'s | chicken, cow, mooshroom, pig, sheep, rabbit, panda, polar_bear, turtle, strider, trader_llama, tadpole, cat, wolf, fox, horse, donkey, mule, skeleton_horse, zombie_horse, camel… | the trigger is `getLastHurtByMob()`: the body's own hurt record, which `Mob` does not carry, and the flee target is that body's position |
| `TemptGoal` (and `ForNonPathfinders`) | chicken, cow, pig, sheep, llama, strider, panda, turtle, happy_ghast, cat… | a **player** and the item in its hand; the law's foe slice holds bodies, not hands |
| `BreedGoal`, `PandaBreedGoal`, `FoxBreedGoal`, `TurtleBreedGoal` | 14 kinds | a partner of the same kind with its own in-love timer and age |
| `FollowParentGoal`, `FollowOwnerGoal`, `LandOnOwnersShoulderGoal`, `SitWhenOrderedToGoal`, `BegGoal`, `TradeWithPlayerGoal`, `LookAtTradingPlayerGoal` | 20+ kinds | a parent, an owner, a player, or an order; each carries the other body's state |
| `LookAtPlayerGoal`, `RandomLookAroundGoal`, `LookGoal`, `GhastLookGoal` | 30+ kinds | `LookControl` is a control loop of its own — a wanted point, `yMaxRotSpeed` 30°/tick, `yHeadRot` apart from `yRot`, and a pitch `Mob` has no field for — and it ticks **after** `MoveControl`, so what it writes is the frame the body walks in. A yaw-only row would move the body and be a second control loop |
| the witch's `RangedAttackGoal` | witch | her shot form *is* the llama's (`direction, y+0.2·horiz`, power `0.45f`/`0.75f`, inaccuracy `8.0f`), but the potion is chosen from the target's **health**, its **effects**, and whether it is a `Raider`, and she clears her target; the choice is not a row |
| the wither's `RangedAttackGoal` | wither | `performRangedAttack(head, target)` ignores the power; three heads, a charge state, a `WitherDoNothingGoal` at 0. A boss scar |
| `RangedBowAttackGoal`, `RangedCrossbowAttackGoal`, `DrownedTridentAttackGoal` | illusioner, pillager, drowned | the bow's charge and the crossbow's loaded state are the **hand's**; `DrownedTridentAttackGoal.canUse` reads the held item |
| `BlazeAttackGoal`, `GhastShootFireballGoal`, `GuardianAttackGoal`, `ShulkerAttackGoal`, `VexChargeAttackGoal`, `PhantomSweepAttackGoal`, `Evoker`'s three spells, `OcelotAttackGoal`, `SpearUseGoal` | blaze, ghast, guardian, elder_guardian, shulker, vex, phantom, evoker, ocelot, drowned, husk, zombie, zombie_villager, zombified_piglin | each its own class with its own gate and cadence; a `Ranged` row would fire on the wrong ticks |
| `FoxPounceGoal`, `PandaRollGoal`, `FoxMeleeAttackGoal`, `PandaAttackGoal`, `PolarBearMeleeAttackGoal`, `SpiderAttackGoal`, `BeeAttackGoal` | fox, panda, polar_bear, spider, cave_spider, bee | all override `canUse`/`canContinueToUse`/`checkAndPerformAttack`; a `Leap` or `Melee` row would leap and bite at the wrong ticks |
| `CubeMobKeepOnJumpingGoal` | slime, magma_cube, sulfur_cube | it sets the move control's wanted movement to 1; the hop lives in `CubeMobMoveControl`, a body branch, not a goal row |
| `FloatGoal`, `TryFindWaterGoal`, `TurtleGoToWaterGoal`, `StriderGoToLavaGoal` | 20+ kinds | `travelInFluid` is not landed (named since `mob-two-kinds.md`) |
| `AvoidEntityGoal`, `NearestAttackableTargetGoal`, `HurtByTargetGoal`, `ResetUniversalAngerTargetGoal`, `SpiderTargetGoal`, `LlamaAttackWolfGoal`, `NonTameRandomTargetGoal`, `OwnerHurtByTargetGoal` | most monsters | these are **target** goals: they need entity *types* to filter by, and the caller's foe slice is a list of bodies |
| `MoveThroughVillageGoal`, `MoveTowardsRestrictionGoal`, `RestrictSunGoal`, `FleeSunGoal`, `UseItemGoal`, `RandomStandGoal`, `RunAroundLikeCrazyGoal`, `LlamaFollowCaravanGoal`, `TurtleGoHomeGoal`, `SilverfishMergeWithStoneGoal`, `EndermanTakeBlockGoal`, `RaiderOpenDoorGoal`, `BreakDoorGoal`, `RandomSwimmingGoal`, `ParrotWanderGoal`, `WanderToPositionGoal`, `TurtleTravelGoal`, `Dolphin`'s four, `Squid`'s two, `FollowFlockLeaderGoal`, `FishSwimGoal`, `PufferfishPuffGoal`, `SwellGoal`, `HoldGroundAttackGoal` | the rest | a village or a POI, the day and the sky, a door flag, lava, a carried block, a flock, a ride, a swell — each names its own mechanism |
| `WaterAvoidingRandomStrollGoal` with a probability that is not `0.001f` | cat, ocelot (`1.0E-5f`), blaze, enderman (`0.0f`) | `wander_target` holds `PROBABILITY` at `0.001f`; a `Wander` row for those four would take the wrong branch. One more field on `Wander`, and four rows follow — but it means a fifth column on 32 existing rows, which is another lane's move |

## What I got wrong, and fixed

The look refusal, above: my first draft said a look row was a no-op, and the jar's control order says
otherwise. It is now the true reason. The two failing witness runs also taught something worth
writing down: when a leap's band or a shot's sight refuses, the **next** goal in the row takes the
turn and consumes the recorded draws — so a test that wants to prove "the leap drew nothing" must
give the goal behind it a record it can miss on. That is in the test's comments.

## Gaps this lane can name but not close

1. **No target goals.** `Leap` and `Ranged` read a target the jar's target goals would have picked;
   the law has the caller's foe slice and takes the nearest body in it whose sight line is clear
   (`target_of`). Same stand-in `Melee` already takes, now shared by three goals. Who counts as a foe
   is still the caller's, and `FOLLOW_RANGE` is still a distance and not a filter.
2. **`hasControllingPassenger` is constant false.** `LeapAtTargetGoal.canUse`'s first line and
   `CubeMobKeepOnJumpingGoal`'s both read it; `Mob` has no passenger, so no row can be ridden.
3. **`Ranged` carries the kind's shot.** `power` and `inaccuracy` sit in the goal row because
   `Llama.spit` drops the goal's clamped factor. A second ranged kind with its own numbers should move
   them onto `Row`; a kind that reads the clamp needs `interval_min != interval_max`.
4. **`attackIntervalMin` and `attackIntervalMax` are one number.** Every kind the variant carries
   passes the same one twice; a kind that passes two is a field away.
5. **The look family.** `LookControl` is unmodelled for *every* goal, including `MeleeAttackGoal`'s
   own `setLookAt`; a `Look` generator (wanted point, rate, `yHeadRot`, pitch) is the mechanism that
   would close it, and it is a control loop, not a row.
6. **`noActionTime` still never resets** (named in `mob-cadence.md`): `RandomStrollGoal.canUse`
   short-circuits at 100 ticks, so a cow stops strolling for good after a hundred idle ticks. Not
   touched; the gate windows stay inside 100 ticks for that reason.
7. **Health.** `Row` holds no `MAX_HEALTH`, so a fight still cannot be priced. Unchanged.
8. **A hop, a pounce and a roll are not leaps.** The cube mobs' motion is in `CubeMobMoveControl`;
   `FoxPounceGoal` and friends are their own classes. The leap row is `LeapAtTargetGoal` only.

## The gate: what it said

* `cargo test -p law --test mob_witness` — **12 / 12 green** (was 10). `every_row_of_the_mob_table`
  walks 171 rows and checks all four goal shapes, the `shot` row, and the `leap`/`ranged` rule rows;
  `the_leap_is_the_goals_band_and_numbers_on_the_bodys_own_velocity` pins the band, the draw, the
  velocity replace, the airborne end and a cow that never lifts;
  `the_llama_looses_a_shot_on_its_clock_through_the_bodys_shot` pins the shots at ticks 41 and 81, the
  six doubles, the velocity from the jar's direction, and a wall that looses nothing.
* `cargo test -p law --test mob_calendar` — **8 / 8 green**; `same` now compares `attack_time` and
  `see_time`, so the schedule's equality did not quietly stop covering two new fields, and the seat
  test reads back lines 183 and 184.
* `cargo test -p law --test provenance` — **5 / 5 green**. No table was added, so the census
  (99 tables, (37, 2, 60), 105 cites) is unchanged.
* `cargo test --no-fail-fast -p law` — **exit 0, 375 passed, 0 failed**, 46 result blocks. Run because
  `Goal`, `Step`, `Mob`, `MobTick`, `Cadences` and `Draw` are public and reshaped. Nothing outside
  `engine/law` names `mob::`:

```text
grep -rn "law::mob\|mob::" --include=*.rs engine/ bot/ | grep -v "engine/law/"
```

prints nothing.

`scripts/yardstick.sh`:

```text
law 44864 lines with the tests (23198 code, 21666 test), 124 files; judged 3782 of 27107 (14.0%); witnesses 12215 rows in 98 tables, floor 12215, 64 count-protected
```

Against the base (`44609` lines, `3778 of 26990`, `14.0%`, `12200`): +255 lines with the tests
(+117 code, +138 test), +4 judged lines, +15 witness rows. The judged fraction held at 14.0 %: the
mechanism is 117 code lines and the instrument names 4 of them, which is the honest shape of a
mechanism added as a row family. `bash scripts/yardstick.sh --check` exits **0**, with the line
pasted in `README.md` and `map/now.md` in this commit.

## The diff

| file | net |
|---|---|
| `engine/law/src/mob.rs` | +263 / −49 |
| `engine/law/tests/data/mob.tsv` | +27 / −6 (the six index moves) |
| `engine/law/tests/mob_witness.rs` | +156 / −0 |
| `engine/law/tests/mob_calendar.rs` | +15 / −0 |
| `scripts/witnesses.floor` | 12200 → 12215 |
| `README.md`, `map/now.md` | the line, and the kinds sentence |

465 insertions, 59 deletions, 7 files. The commit is 701 insertions over 8: these seven, plus this
report. `map/` is 39,113 bytes, under the 40,000 cap.

## What is next

1. **The `Wander` probability**, one field: it closes `cat`, `ocelot`, `blaze` and `enderman`, and it
   is a fifth column on 32 rows — a table-wide move, so it wants its own lane or the integrator's hand.
2. **A `Look` generator.** `LookControl` is the last thing every goal that aims touches and no goal
   owns; with it, `RandomLookAroundGoal` (which needs no other body) becomes a row and `Melee`'s and
   `Ranged`'s aims stop being gaps.
3. **A `Row` for the shot's numbers**, when a second ranged kind arrives with its own power.
4. **`MAX_HEALTH`**, so a fight can be priced.
5. **The `PanicGoal` family**, once `Mob` holds a hurt record — which the server chain already has.

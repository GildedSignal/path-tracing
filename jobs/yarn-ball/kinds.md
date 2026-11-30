# mob: the kinds, as rows

Branch `w12/kinds`, base `6635be7a`. `engine/law/src/mob.rs` grows 84 `const Row`s and an 86-entry
`KINDS`; `engine/law/tests/data/mob.tsv` grows 126 witness rows (84 `row`, 42 `goal`);
`scripts/witnesses.floor` 11683 → 11809. No `Goal` variant, no field, no function, no branch on a
name was added: `a_third_kind_is_a_row` passes untouched, and it now has 84 more kinds beside it.

## The answer, in one paragraph

**A kind is a row, and 86 of them are the same function.** `Row` is ten numbers and a goal list. The
ten came out of the jar mechanically: `MOVEMENT_SPEED`, `FOLLOW_RANGE`, `STEP_HEIGHT`,
`JUMP_STRENGTH` and `ATTACK_DAMAGE` resolved through each kind's own `create*Attributes` chain and
over the `Attributes.<clinit>` defaults; `width`, `height`, `eye` from `EntityTypes.<kind>`'s
`sized`/`eyeHeight` (eye is `height * 0.85f` where the kind sets none — pig, blaze). Each row's
goals are the ones the mechanism already implements and nothing else, in the selector's priority
order: `Goal::Wander` for `WaterAvoidingRandomStrollGoal(mob, speed)` and `Goal::Melee` for
`MeleeAttackGoal` or its one named subclass `ZombieAttackGoal`. Everything else a kind's selectors
hold is written in that row's doc comment and in the table below — a named gap, never a silence. 13
kinds name `Melee`, 32 name `Wander`, 9 name both; the other 50 name no goal, and their comment says
which goals they hold and why each has no row. (Those four numbers come straight off the table:
`awk '$1=="goal"{print $4}' engine/law/tests/data/mob.tsv | sort | uniq -c`.)

## How the numbers were read

The jar is the 26.2 client artefact `scripts/versions.json` names
(`clientSha256 40896ee9…`), disassembled with `javap -p -c`:

| what | from |
|---|---|
| the 86 kinds, their registry order, box and eye | `EntityTypes.<clinit>`'s `EntityTypeIds.X` → `Builder.of(factory, MobCategory.C)` → `sized(FF)` → `eyeHeight(F)`, in bytecode order; `MobCategory.MISC` excluded, which is the 86 the earlier lane counted (MONSTER 45, CREATURE 31, WATER_AMBIENT 4, WATER_CREATURE 3, UNDERGROUND_WATER_CREATURE 1, AXOLOTLS 1, AMBIENT 1) |
| each kind's attributes | `DefaultAttributes.<clinit>`'s `EntityTypes.X → Class.create*Attributes`, then that method's `Builder.add(Attributes.N, v)` ops over its `invokestatic` base chain; a `base` that names an inherited static (javac writes the caller) resolved up the chain |
| the attribute defaults a kind does not override | `Attributes.<clinit>`'s `new RangedAttribute(name, default, min, max)` |
| each kind's goals | the class chain's `registerGoals`, splicing every `super.registerGoals()` and `addBehaviourGoals()` call, then each `new <GoalClass>` between the selector's priority push and `GoalSelector.addGoal`, args typed by the constructor's descriptor |

Two independent checks that the reading is right: the extracted cow and zombie rows are **bit-equal**
to the two `const Row`s the earlier lane hand-wrote (`0.20000000298023224` / `16.0` / `0.6` /
`0.41999998688697815` / `0.9 × 1.4` / `1.3`, and `0.23000000417232513` / `35.0` / `3.0` / `0.6 × 1.95`
/ `1.74`), and the sheep the witness compiles is the extracted sheep to the bit
(`3fcd70a3e0000000`, `3f666666`, `3fa66666`, `3f9e147b`).

## What a row may name, and why the rest is a gap

The five families of goal a row does **not** name, each with the mechanism it would need:

- **panic, temptation, breeding, following a parent or owner, sitting, begging, trading** — each
  needs a second body or a player's hand; `Mob::tick` takes foes (bodies) and draws, not an
  inventory, and `follow` is only a distance.
- **leaps, pounces, rams, rolls, a cube mob's hop** (`LeapAtTargetGoal`, `FoxPounceGoal`,
  `PandaRollGoal`, `CubeMobKeepOnJumpingGoal`, …) — they write `setDeltaMovement` themselves. The
  mechanism's jump is the `JumpControl` gate: lift when the waypoint is above a step and close, or
  when the body stands inside a collision shape that is not a fence. A row cannot reach that.
- **ranged attacks** (`RangedAttackGoal`, `RangedBowAttackGoal`, `RangedCrossbowAttackGoal`,
  `BlazeAttackGoal`, `GhastShootFireballGoal`, `GuardianAttackGoal`, `ShulkerAttackGoal`,
  `VexChargeAttackGoal`, `PhantomSweepAttackGoal`, `OcelotAttackGoal`, evoker spells) — a shot or an
  area effect. `body::launch` can fly one, but no goal row spends it.
- **look goals** (`LookAtPlayerGoal`, `RandomLookAroundGoal`, `LookGoal`) — they write `yRot`, and
  `yRot` is the frame of the input vector, so a look moves the body as well as turning it.
- **water, walls, doors, sun, leads, blocks** (`FloatGoal`, `ClimbOnTopOfPowderSnowGoal`,
  `RestrictSunGoal`, `FleeSunGoal`, `RaiderOpenDoorGoal`, `EndermanTakeBlockGoal`,
  `SilverfishMergeWithStoneGoal`, `TurtleGoToWaterGoal`, …) — `travelInFluid` is not landed, the
  law's `Block` has no door flag, and a carried block is a kit change.

And the plainest gap of all: **no goal searches.** `PathNavigation` is the caller's; `Step::drawn`
hands the goal's point out and `Mob::route` walks the waypoints it is given.

## Which goals each row names, and which have no row yet

`row's goals` is what the `const Row` carries; `ATTACK_DAMAGE` is the jar's number whatever the row
can do with it; `body` names the navigation the kind builds, the move control it constructs, and the
class that owns `travel`/`getRiddenInput` — the four declarations scanned. A dash in `body` means its
own code names none of them; it does not mean the body is the plain walker (bat writes
`setDeltaMovement` in its own tick, and a cube mob's whole motion is its hop).

| kind | the row's goals | the row's hit | ATTACK_DAMAGE | goals no row holds yet | body |
|---|---|---|---|---|---|
| `allay` | — | — | 2.0 | — | brain; nav FlyingPathNavigation; move FlyingMoveControl; travel Allay |
| `armadillo` | — | — | — | — | brain |
| `axolotl` | — | — | 2.0 | — | brain; nav AmphibiousPathNavigation |
| `bat` | — | — | — | — | — |
| `bee` | — | — | 2.0 | Bee$BeeAttackGoal(0), Bee$BeeEnterHiveGoal(1), BreedGoal(2), TemptGoal(3), Bee$ValidateHiveGoal(3), Bee$ValidateFlowerGoal(3), FollowParentGoal(5), Bee$BeeLocateHiveGoal(5), Bee$BeeGrowCropGoal(7), Bee$BeeWanderGoal(8), FloatGoal(9) | move FlyingMoveControl |
| `blaze` | — | — | 6.0 | Blaze$BlazeAttackGoal(4), MoveTowardsRestrictionGoal(5), WaterAvoidingRandomStrollGoal(7), LookAtPlayerGoal(8), RandomLookAroundGoal(8) | — |
| `bogged` | wander(5) | — | 2.0 | RestrictSunGoal(2), FleeSunGoal(3), AvoidEntityGoal(3), LookAtPlayerGoal(6), RandomLookAroundGoal(6) | — |
| `breeze` | — | — | 3.0 | — | brain |
| `camel` | — | — | — | — | brain; nav GroundPathNavigation; travel Camel; ridden Camel |
| `camel_husk` | — | — | — | — | travel Camel; ridden Camel |
| `cat` | — | — | 3.0 | FloatGoal(1), TamableAnimal$TamableAnimalPanicGoal(1), SitWhenOrderedToGoal(2), Cat$CatRelaxOnOwnerGoal(3), CatLieOnBedGoal(5), FollowOwnerGoal(6), CatSitOnBlockGoal(7), LeapAtTargetGoal(8), OcelotAttackGoal(9), BreedGoal(10), WaterAvoidingRandomStrollGoal(11), LookAtPlayerGoal(12) | — |
| `cave_spider` | wander(5) | — | 2.0 | FloatGoal(1), AvoidEntityGoal(2), LeapAtTargetGoal(3), Spider$SpiderAttackGoal(4), LookAtPlayerGoal(6), RandomLookAroundGoal(6) | — |
| `chicken` | wander(5) | — | — | FloatGoal(0), PanicGoal(1), BreedGoal(2), TemptGoal(3), FollowParentGoal(4), LookAtPlayerGoal(6), RandomLookAroundGoal(7) | — |
| `cod` | — | — | — | FollowFlockLeaderGoal(5) | — |
| `cow` | wander(5) | — | — | FloatGoal(0), PanicGoal(1), BreedGoal(2), TemptGoal(3), FollowParentGoal(4), LookAtPlayerGoal(6), RandomLookAroundGoal(7) | — |
| `creaking` | — | — | 3.0 | — | brain; nav GroundPathNavigation |
| `creeper` | melee(4), wander(5) | 2.0 | 2.0 | FloatGoal(1), SwellGoal(2), AvoidEntityGoal(3), AvoidEntityGoal(3), LookAtPlayerGoal(6), RandomLookAroundGoal(6) | — |
| `dolphin` | melee(6) | 3.0 | 3.0 | BreathAirGoal(0), TryFindWaterGoal(0), Dolphin$DolphinSwimToTreasureGoal(1), Dolphin$DolphinSwimWithPlayerGoal(2), RandomSwimmingGoal(4), RandomLookAroundGoal(4), LookAtPlayerGoal(5), DolphinJumpGoal(5), Dolphin$PlayWithItemsGoal(8), FollowPlayerRiddenEntityGoal(8), FollowPlayerRiddenEntityGoal(8), AvoidEntityGoal(9) | nav WaterBoundPathNavigation; move SmoothSwimmingMoveControl |
| `donkey` | wander(6) | — | — | FloatGoal(0), RunAroundLikeCrazyGoal(1), AbstractHorse$MountPanicGoal(1), BreedGoal(2), TemptGoal(3), FollowParentGoal(4), LookAtPlayerGoal(7), RandomLookAroundGoal(8), RandomStandGoal(9) | ridden AbstractHorse |
| `drowned` | melee(3), wander(7) | 3.0 | 3.0 | SpearUseGoal(2), Zombie$ZombieAttackTurtleEggGoal(4), MoveThroughVillageGoal(6), LookAtPlayerGoal(8), RandomLookAroundGoal(8) | nav AmphibiousPathNavigation |
| `elder_guardian` | — | — | 8.0 | Guardian$GuardianAttackGoal(4), LookAtPlayerGoal(8), LookAtPlayerGoal(8), RandomLookAroundGoal(9) | — |
| `enderman` | melee(2) | 7.0 | 7.0 | FloatGoal(0), EnderMan$EndermanFreezeWhenLookedAt(1), WaterAvoidingRandomStrollGoal(7), LookAtPlayerGoal(8), RandomLookAroundGoal(8), EnderMan$EndermanLeaveBlockGoal(10), EnderMan$EndermanTakeBlockGoal(11) | — |
| `endermite` | melee(2), wander(3) | 2.0 | 2.0 | FloatGoal(1), ClimbOnTopOfPowderSnowGoal(1), LookAtPlayerGoal(7), RandomLookAroundGoal(8) | — |
| `ender_dragon` | — | — | — | — | no gravity |
| `evoker` | — | — | 2.0 | FloatGoal(0), Evoker$EvokerCastingSpellGoal(1), AvoidEntityGoal(2), AvoidEntityGoal(3), Evoker$EvokerSummonSpellGoal(4), Evoker$EvokerAttackSpellGoal(5), Evoker$EvokerWololoSpellGoal(6), RandomStrollGoal(8), LookAtPlayerGoal(9), LookAtPlayerGoal(10) | — |
| `fox` | wander(11) | — | 2.0 | Fox$FoxFloatGoal(0), ClimbOnTopOfPowderSnowGoal(0), Fox$FaceplantGoal(1), Fox$FoxPanicGoal(2), Fox$FoxBreedGoal(3), AvoidEntityGoal(4), AvoidEntityGoal(4), AvoidEntityGoal(4), Fox$StalkPreyGoal(5), Fox$FoxPounceGoal(6), Fox$SeekShelterGoal(6), Fox$FoxMeleeAttackGoal(7), Fox$SleepGoal(7), Fox$FoxFollowParentGoal(8), Fox$FoxStrollThroughVillageGoal(9), Fox$FoxEatBerriesGoal(10), LeapAtTargetGoal(10), Fox$FoxSearchForItemsGoal(11), Fox$FoxLookAtPlayerGoal(12), Fox$PerchAndSearchGoal(13) | — |
| `frog` | — | — | 10.0 | — | brain; move SmoothSwimmingMoveControl |
| `ghast` | — | — | — | Ghast$RandomFloatAroundGoal(5), Ghast$GhastLookGoal(7), Ghast$GhastShootFireballGoal(7) | travel Ghast |
| `happy_ghast` | — | — | — | HappyGhast$HappyGhastFloatGoal(3), TemptGoal$ForNonPathfinders(4), Ghast$RandomFloatAroundGoal(5) | brain; move FlyingMoveControl; travel HappyGhast; ridden HappyGhast |
| `giant` | — | — | 50.0 | — | — |
| `glow_squid` | — | — | — | Squid$SquidRandomMovementGoal(0), Squid$SquidFleeGoal(1) | travel Squid |
| `goat` | — | — | 2.0 | — | brain |
| `guardian` | — | — | 6.0 | Guardian$GuardianAttackGoal(4), LookAtPlayerGoal(8), LookAtPlayerGoal(8), RandomLookAroundGoal(9) | nav WaterBoundPathNavigation |
| `hoglin` | — | — | 6.0 | — | brain |
| `horse` | wander(6) | — | — | FloatGoal(0), RunAroundLikeCrazyGoal(1), AbstractHorse$MountPanicGoal(1), BreedGoal(2), TemptGoal(3), FollowParentGoal(4), LookAtPlayerGoal(7), RandomLookAroundGoal(8), RandomStandGoal(9) | ridden AbstractHorse |
| `husk` | melee(3), wander(7) | 3.0 | 3.0 | SpearUseGoal(2), Zombie$ZombieAttackTurtleEggGoal(4), MoveThroughVillageGoal(6), LookAtPlayerGoal(8), RandomLookAroundGoal(8) | — |
| `illusioner` | — | — | 2.0 | FloatGoal(0), SpellcasterIllager$SpellcasterCastingSpellGoal(1), AvoidEntityGoal(3), Illusioner$IllusionerMirrorSpellGoal(4), Illusioner$IllusionerBlindnessSpellGoal(5), RangedBowAttackGoal(6), RandomStrollGoal(8), LookAtPlayerGoal(9), LookAtPlayerGoal(10) | — |
| `llama` | wander(7) | — | — | FloatGoal(0), RunAroundLikeCrazyGoal(1), LlamaFollowCaravanGoal(2), RangedAttackGoal(3), PanicGoal(3), BreedGoal(4), TemptGoal(5), FollowParentGoal(6), LookAtPlayerGoal(8), RandomLookAroundGoal(9) | ridden AbstractHorse |
| `magma_cube` | — | — | 2.0 | AbstractCubeMob$CubeMobFloatGoal(1), AbstractCubeMob$CubeMobRandomDirectionGoal(4), AbstractCubeMob$CubeMobKeepOnJumpingGoal(5) | — |
| `mooshroom` | wander(5) | — | — | FloatGoal(0), PanicGoal(1), BreedGoal(2), TemptGoal(3), FollowParentGoal(4), LookAtPlayerGoal(6), RandomLookAroundGoal(7) | — |
| `mule` | wander(6) | — | — | FloatGoal(0), RunAroundLikeCrazyGoal(1), AbstractHorse$MountPanicGoal(1), BreedGoal(2), TemptGoal(3), FollowParentGoal(4), LookAtPlayerGoal(7), RandomLookAroundGoal(8), RandomStandGoal(9) | ridden AbstractHorse |
| `nautilus` | — | — | 3.0 | — | brain; ridden AbstractNautilus |
| `ocelot` | — | — | 3.0 | FloatGoal(1), LeapAtTargetGoal(7), OcelotAttackGoal(8), BreedGoal(9), WaterAvoidingRandomStrollGoal(10), LookAtPlayerGoal(11) | — |
| `panda` | wander(14) | — | 6.0 | FloatGoal(0), Panda$PandaPanicGoal(2), Panda$PandaBreedGoal(2), Panda$PandaAttackGoal(3), TemptGoal(4), Panda$PandaAvoidGoal(6), Panda$PandaAvoidGoal(6), Panda$PandaSitGoal(7), Panda$PandaLieOnBackGoal(8), Panda$PandaSneezeGoal(8), RandomLookAroundGoal(10), Panda$PandaRollGoal(12), FollowParentGoal(13) | — |
| `parched` | wander(5) | — | 2.0 | RestrictSunGoal(2), FleeSunGoal(3), AvoidEntityGoal(3), LookAtPlayerGoal(6), RandomLookAroundGoal(6) | — |
| `parrot` | — | — | 3.0 | TamableAnimal$TamableAnimalPanicGoal(0), FloatGoal(0), LookAtPlayerGoal(1), SitWhenOrderedToGoal(2), FollowOwnerGoal(2), Parrot$ParrotWanderGoal(2), LandOnOwnersShoulderGoal(3), FollowMobGoal(3) | nav FlyingPathNavigation; move FlyingMoveControl |
| `phantom` | — | — | 2.0 | Phantom$PhantomAttackStrategyGoal(1), Phantom$PhantomSweepAttackGoal(2), Phantom$PhantomCircleAroundAnchorGoal(3) | travel Phantom |
| `pig` | wander(6) | — | — | FloatGoal(0), PanicGoal(1), BreedGoal(3), TemptGoal(4), TemptGoal(4), FollowParentGoal(5), LookAtPlayerGoal(7), RandomLookAroundGoal(8) | ridden Pig |
| `piglin` | — | — | 5.0 | — | brain |
| `piglin_brute` | — | — | 7.0 | — | brain |
| `pillager` | — | — | 5.0 | FloatGoal(0), AvoidEntityGoal(1), Raider$HoldGroundAttackGoal(2), RangedCrossbowAttackGoal(3), RandomStrollGoal(8), LookAtPlayerGoal(9), LookAtPlayerGoal(10) | — |
| `polar_bear` | — | — | 6.0 | FloatGoal(0), PolarBear$PolarBearMeleeAttackGoal(1), PanicGoal(1), FollowParentGoal(4), RandomStrollGoal(5), LookAtPlayerGoal(6), RandomLookAroundGoal(7) | — |
| `pufferfish` | — | — | — | Pufferfish$PufferfishPuffGoal(1) | — |
| `rabbit` | wander(6) | — | 3.0 | FloatGoal(1), ClimbOnTopOfPowderSnowGoal(1), Rabbit$RabbitPanicGoal(1), BreedGoal(2), TemptGoal(3), Rabbit$RabbitAvoidEntityGoal(4), Rabbit$RabbitAvoidEntityGoal(4), Rabbit$RabbitAvoidEntityGoal(4), Rabbit$RaidGardenGoal(5), LookAtPlayerGoal(11) | — |
| `ravager` | melee(4), wander(5) | 12.0 | 12.0 | FloatGoal(0), LookAtPlayerGoal(6), LookAtPlayerGoal(10) | — |
| `salmon` | — | — | — | FollowFlockLeaderGoal(5) | — |
| `sheep` | wander(6) | — | — | FloatGoal(0), PanicGoal(1), BreedGoal(2), TemptGoal(3), FollowParentGoal(4), LookAtPlayerGoal(7), RandomLookAroundGoal(8) | — |
| `shulker` | — | — | — | LookAtPlayerGoal(1), Shulker$ShulkerAttackGoal(4), Shulker$ShulkerPeekGoal(7), RandomLookAroundGoal(8) | no gravity |
| `silverfish` | melee(4) | 1.0 | 1.0 | FloatGoal(1), ClimbOnTopOfPowderSnowGoal(1), Silverfish$SilverfishMergeWithStoneGoal(5) | — |
| `skeleton` | wander(5) | — | 2.0 | RestrictSunGoal(2), FleeSunGoal(3), AvoidEntityGoal(3), LookAtPlayerGoal(6), RandomLookAroundGoal(6) | — |
| `skeleton_horse` | wander(6) | — | — | FloatGoal(0), RunAroundLikeCrazyGoal(1), AbstractHorse$MountPanicGoal(1), BreedGoal(2), TemptGoal(3), FollowParentGoal(4), LookAtPlayerGoal(7), RandomLookAroundGoal(8), RandomStandGoal(9) | ridden AbstractHorse |
| `slime` | — | — | 2.0 | AbstractCubeMob$CubeMobFloatGoal(1), AbstractCubeMob$CubeMobRandomDirectionGoal(4), AbstractCubeMob$CubeMobKeepOnJumpingGoal(5) | — |
| `sniffer` | — | — | — | — | brain |
| `spider` | wander(5) | — | 2.0 | FloatGoal(1), AvoidEntityGoal(2), LeapAtTargetGoal(3), Spider$SpiderAttackGoal(4), LookAtPlayerGoal(6), RandomLookAroundGoal(6) | nav WallClimberNavigation |
| `squid` | — | — | — | Squid$SquidRandomMovementGoal(0), Squid$SquidFleeGoal(1) | travel Squid |
| `stray` | wander(5) | — | 2.0 | RestrictSunGoal(2), FleeSunGoal(3), AvoidEntityGoal(3), LookAtPlayerGoal(6), RandomLookAroundGoal(6) | — |
| `strider` | — | — | — | PanicGoal(1), BreedGoal(2), Strider$StriderGoToLavaGoal(4), FollowParentGoal(5), RandomStrollGoal(7), LookAtPlayerGoal(8), RandomLookAroundGoal(8), LookAtPlayerGoal(9) | ridden Strider |
| `sulfur_cube` | — | — | — | AbstractCubeMob$CubeMobFloatGoal(1), AbstractCubeMob$CubeMobRandomDirectionGoal(4), AbstractCubeMob$CubeMobKeepOnJumpingGoal(5) | — |
| `tadpole` | — | — | — | PanicGoal(0), AvoidEntityGoal(2), AbstractFish$FishSwimGoal(4) | brain; nav WaterBoundPathNavigation; move SmoothSwimmingMoveControl |
| `trader_llama` | — | — | — | PanicGoal(1) | ridden AbstractHorse |
| `tropical_fish` | — | — | — | FollowFlockLeaderGoal(5) | — |
| `turtle` | — | — | — | Turtle$TurtlePanicGoal(0), Turtle$TurtleBreedGoal(1), Turtle$TurtleLayEggGoal(1), TemptGoal(2), Turtle$TurtleGoToWaterGoal(3), Turtle$TurtleGoHomeGoal(4), Turtle$TurtleTravelGoal(7), LookAtPlayerGoal(8), Turtle$TurtleRandomStrollGoal(9) | — |
| `vex` | — | — | 4.0 | FloatGoal(0), Vex$VexChargeAttackGoal(4), Vex$VexRandomMoveGoal(8), LookAtPlayerGoal(9), LookAtPlayerGoal(10) | no gravity |
| `vindicator` | melee(5) | 5.0 | 5.0 | FloatGoal(0), AvoidEntityGoal(1), Vindicator$VindicatorBreakDoorGoal(2), AbstractIllager$RaiderOpenDoorGoal(3), Raider$HoldGroundAttackGoal(4), RandomStrollGoal(8), LookAtPlayerGoal(9), LookAtPlayerGoal(10) | — |
| `wandering_trader` | wander(8) | — | — | FloatGoal(0), UseItemGoal(0), UseItemGoal(0), TradeWithPlayerGoal(1), AvoidEntityGoal(1), AvoidEntityGoal(1), AvoidEntityGoal(1), AvoidEntityGoal(1), AvoidEntityGoal(1), AvoidEntityGoal(1), AvoidEntityGoal(1), PanicGoal(1), LookAtTradingPlayerGoal(1), WanderingTrader$WanderToPositionGoal(2), MoveTowardsRestrictionGoal(4), InteractGoal(9), LookAtPlayerGoal(10) | — |
| `warden` | — | — | 30.0 | — | brain |
| `witch` | wander(2) | — | 2.0 | FloatGoal(1), RangedAttackGoal(2), LookAtPlayerGoal(3), RandomLookAroundGoal(3) | — |
| `wither` | — | — | 2.0 | WitherBoss$WitherDoNothingGoal(0), RangedAttackGoal(2), WaterAvoidingRandomFlyingGoal(5), LookAtPlayerGoal(6), RandomLookAroundGoal(7) | nav FlyingPathNavigation; move FlyingMoveControl |
| `wither_skeleton` | wander(5) | — | 2.0 | RestrictSunGoal(2), FleeSunGoal(3), AvoidEntityGoal(3), LookAtPlayerGoal(6), RandomLookAroundGoal(6) | — |
| `wolf` | melee(5), wander(8) | 4.0 | 4.0 | FloatGoal(1), TamableAnimal$TamableAnimalPanicGoal(1), SitWhenOrderedToGoal(2), Wolf$WolfAvoidEntityGoal(3), LeapAtTargetGoal(4), FollowOwnerGoal(6), BreedGoal(7), BegGoal(9), LookAtPlayerGoal(10), RandomLookAroundGoal(10) | — |
| `zoglin` | — | — | 6.0 | — | brain |
| `zombie` | melee(3), wander(7) | 3.0 | 3.0 | SpearUseGoal(2), Zombie$ZombieAttackTurtleEggGoal(4), MoveThroughVillageGoal(6), LookAtPlayerGoal(8), RandomLookAroundGoal(8) | — |
| `zombie_horse` | wander(6) | — | — | FloatGoal(0), RunAroundLikeCrazyGoal(1), AbstractHorse$MountPanicGoal(1), BreedGoal(2), TemptGoal(3), FollowParentGoal(4), LookAtPlayerGoal(7), RandomLookAroundGoal(8), RandomStandGoal(9) | ridden AbstractHorse |
| `zombie_nautilus` | — | — | 3.0 | — | brain; ridden AbstractNautilus |
| `zombie_villager` | melee(3), wander(7) | 3.0 | 3.0 | SpearUseGoal(2), Zombie$ZombieAttackTurtleEggGoal(4), MoveThroughVillageGoal(6), LookAtPlayerGoal(8), RandomLookAroundGoal(8) | — |
| `zombified_piglin` | melee(3), wander(7) | 5.0 | 5.0 | SpearUseGoal(2), Zombie$ZombieAttackTurtleEggGoal(4), MoveThroughVillageGoal(6), LookAtPlayerGoal(8), RandomLookAroundGoal(8) | — |

## The gate

`cargo test -p law --test mob_witness` — **10 / 10 green**, `a_third_kind_is_a_row` among them, not
one line of it touched. The loop tests now carry the whole table:

| Witness | On this tree |
|---|---|
| `every_row_of_the_mob_table` | 169 rows of `mob.tsv` checked against the law: 86 `row`, 45 `goal`, 8 `attr`, 9 `wander`, 4 `offset`, 4 `point` |
| `both_kinds_obey_the_travel_recurrence` | 40 ticks × **86 rows**: position and velocity equal `travelInAir`'s identities to the last bit |
| `the_gait_each_row_buys` | 86 gaits printed, none asserted to a tolerance |
| `the_wander_fires_on_the_jars_interval`, `the_follow_range_is_the_rows`, `the_zombie_hits_on_its_interval_and_the_cow_never`, `a_cow_walks_and_the_jump_stays_in_the_row`, `a_third_kind_is_a_row`, `a_missing_draw_is_a_refusal`, `the_draw_refuses_the_water_and_lifts_out_of_the_solid` | unchanged, green |

`cargo test -p law --no-fail-fast`: **every test binary green except one — `provenance`, 0 passed /
3 failed**, all three at `provenance.rs:51` (the `# source:` first-line parser):

```
test the_source_line_is_the_first_line ... FAILED
test every_table_names_its_source ... FAILED
test the_derived_tables_are_the_ones_that_came_from_the_code ... FAILED
```

The table it trips on is `crowd.tsv`, whose first line is `# Entity.push(Entity): one call per row,
Mojang 26.2 server runtime, inputs frozen.` (with a BOM) at the base commit too — `git show
6635be7a:engine/law/tests/data/crowd.tsv` prints the same line, and `git diff 6635be7a -- crowd.tsv`
is empty. Pre-existing, another lane's table, not touched. `mob.tsv`'s first line is a legal
`# source: jar mojang-26.2-client@7c5811ad`.

`scripts/yardstick.sh`:

```
law 40937 lines with the tests (21447 code, 19490 test), 110 files; judged 3499 of 25356 (13.8%); witnesses 11809 rows in 91 tables, floor 11809, 67 count-protected
```

`witnesses`: 11683 → 11809, the 126 rows added here, raised in the same commit. The judged fraction
**fell** 14.1 % → 13.8 %: this lane adds 1,000 lines of data and no line a table-reading test names.
That is the honest cost of a table whose numbers are rows; raising it means naming the rows in a
function, not writing more of them.

## What I changed in the witness, and why it is not a weakening

Three edits in `mob_witness.rs`, each forced by the loop now covering every kind rather than two:

1. `ground()` fills ±1024 instead of ±64. A filled region is one box in `BoxWorld`, so the extent is
   free; without it 200 ticks of the fastest gait (`axolotl`, `frog`, `dolphin`) walks off the floor
   and the gait figure printed is a body in free fall.
2. The recurrence loop's route is `[0.5, 0.0, 10_000.5]` instead of `10.5`. At `10.5` the fastest
   row reaches the waypoint inside 40 ticks, the navigation empties, and the j$(v_0 + a)$ identity
   stops holding — a property of the test's route, not of the row. The gait test already used
   `10_000.5`.
3. The input-vector identity reads `min(speed, 1.0) * acceleration`: `moveRelative` normalizes the
   input when it is longer than one, and two rows exceed one (`dolphin` 1.2, `zombie_nautilus` 1.1).
   At or below one, this is the same expression as before.

Every assertion is still an exact equality; nothing was deleted, loosened or `#[allow]`ed; the loop
went from 2 kinds to 86.

### The four `point` rows — the one place an existing line moves

`mob.tsv`'s four `point` rows cite `derived:engine/law/src/mob.rs:300`, and 300 was `wander_target`'s
line. The pointer now reads 1192, which is where `wander_target` starts on this tree, and it is why
`mob.tsv`'s diff shows 4 deletions beside its 126 additions. **No witnessed value moved**: stripping
the pointer from both sides of the diff leaves the four rows character-identical —

```
git diff -U0 -- engine/law/tests/data/mob.tsv | grep -E '^[-+]point' | sed 's/derived:.*//'   # equal
```

The move is also not avoidable by layout. `KINDS` grows from two entries to 86 in place, which shifts
line 300 on its own; a kind table that lives anywhere above `wander_target` shifts it too, and putting
the 86 rows and the 86-entry `KINDS` below `wander_target` would file the data after the behaviour it
feeds. `wander_target`'s body and every constant in it are untouched, and both `provenance` (which
checks a table's first line, not a row's pointer) and `mob_witness` (which checks that the token is a
`derived:` citation) would pass either way — so this is a judgment, recorded here rather than hidden:
a citation that no longer names its law is a lie in a witness row, and a lie is worse than a diff.

## What I refused

- **No `Goal` variant for anything.** The stop condition was explicit: if a kind needed an enum
  variant, a branch or a function, stop and report. None did. The five families above are *named*,
  not stubbed: a `Goal::Panic` that no test could distinguish from `Wander` would be a lie with a
  friendlier signature.
- **No row for a kind whose goal is a subclass the mechanism does not implement.** `BeeAttackGoal`,
  `FoxMeleeAttackGoal`, `PandaAttackGoal`, `PolarBearMeleeAttackGoal` and `SpiderAttackGoal` all
  extend `MeleeAttackGoal`, and all five override `canUse`, `canContinueToUse` or
  `checkAndPerformAttack` — a gate or a pounce the row cannot hold. They get `hit: None` and a named
  gap, not a `Melee` row that would land blows at the wrong ticks. The spider's bite, the fox's
  pounce and the polar bear's stand-up are in the table above as `ATTACK_DAMAGE` with no row.
- **No `Wander` row for `RandomStrollGoal`.** `evoker`, `illusioner`, `pillager`, `polar_bear`,
  `strider`, `vindicator` stroll without the water test; `Goal::Wander` *is*
  `WaterAvoidingRandomStrollGoal` (it draws the 0.001 float), so giving them one would consume a
  draw the jar never takes. `strider`'s interval is 60 and `turtle`'s 100 — interval is a field, but
  the goal's class is not.
- **No touching `crowd.tsv`.** It fails `provenance` at the base; repairing another lane's table
  here would be a merge conflict, not a fix.
- **No `map/` edit.** The line below is for the integrator to paste.

## Gaps this lane can name but not close

1. **`FOLLOW_RANGE` is a distance, not a filter.** `Mob::tick` takes `foes: &[Body]`; who counts as a
   foe (a zombie's player, a wolf's sheep, a spider's everything-in-the-dark) is the caller's, and
   every target goal above is therefore "the caller's business" rather than a row.
2. **Health.** `Row` holds none, so no kind's `MAX_HEALTH` is anywhere in the law — every one of the
   86 is in `create*Attributes` and in the extraction, and a fight cannot be priced without it.
3. **The wander's water probability.** `wander_target` hard-codes `0.001f32`, which is
   `WaterAvoidingRandomStrollGoal.PROBABILITY`. `blaze` and `enderman` pass `0.0f` and `cat`/`ocelot`
   `1.0E-5f`; those four rows would take the wrong branch about one draw in a thousand (and never, at
   `0.0f`). One more `Goal::Wander` field closes it.
4. **`followingTargetEvenIfNotSeen`.** `dolphin`, `ravager` and `wolf` construct `MeleeAttackGoal`
   with `true`; the row's `Melee` models `false`, so a broken sight line stops the chase 20 ticks
   earlier than the jar does.
5. **`Ravager` and `ZombifiedPiglin` override `doHurtTarget`** (knockback, anger) — `Hit` carries the
   arm of `mob_attack`, not an extra shove or an anger bump.
6. **The body.** 11 kinds build a flying navigation or move control, 4 an amphibious or water-bound
   one, 3 a wall-climbing or creature-specific one, `spider`/`cave_spider` climb, `enderman` and
   `shulker` teleport, the cube mobs hop, the horses/camel/pig/strider/nautilus are ridden, and 18
   run on a `Brain` with no goals at all. Every one of them is still a `Row` — the numbers are the
   kind's — but `travelInAir` is the wrong tick for those bodies, and the row cannot say so.

## The one thing the integrator must know

`KINDS` is in registry-id order; `mob.tsv`'s 84 new rows are **appended after** the existing
`attr`/`wander`/`offset`/`point` block so that not one existing row moves — the cow's and the
zombie's `row`/`goal` lines stay first, byte for byte, and the reader sees two blocks. If the
composition would rather have one block, it is a `sort` and a floor that does not change. And the
judged fraction fell to 13.8 %: this lane is data, and data is exactly what that number does not see.

```git
Map: unchanged
```

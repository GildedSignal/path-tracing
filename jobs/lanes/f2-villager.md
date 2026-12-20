# f2-villager: villager Brain port — results and remaining gaps

Lane goal: make villager_finds_bed, villager_still, villager_still-min,
villager_still-min-min, villager_wants_the_loaf pass bit-exact.

## Bought (commit 6bda0f85)

`engine/law/src/brain.rs` (new) ports the Mojang Brain from the 26.2 jar
bytecode: Activity enum with Java String hashCode/HashMap bucket order,
CORE+REST behavior table, 9 sensors with scan rates [20x7,40,200], 17
shuffling randoms drawn at spawn, RunOne weighted shuffle
(`key = -pow(f, 1.0f/w)`, stable total_cmp sort), OneShot vs Behavior
try_start/tick_or_stop semantics, schedule timeline (villager_schedule.json,
wrap segment [0,10) -> Rest), and the per-tick order
sensors -> startEach -> tickEach. Wired in `mob.rs` (brain field, BrainCtx,
think_inner runs brain.tick + raid `nextInt(100)` between ai() and steer;
VILLAGER_SCHEDULE entry) and `sim.rs` (spawn_living constructs the brain
after construction_yaw: 17 unseeded_seed calls then 9 sensor draws on
entity.random; think passes BrainCtx).

Judge: rose 3, fell 0 — villager_still, villager_still-min,
villager_still-min-min PASS bit-exact. Release tests 814 passed, 0 failed.

## Remaining targets and why they still part

Both remaining targets diverge first on **walking**: nature's villager walks
toward a walk target; law has no navigation. Each gap below is a missing
system, not a patch — none was fudged.

### villager_wants_the_loaf (100 ticks)

- Tick 3, level random: law runs one LCG step fewer. Nature's
  ItemEntitySensor doTick fires and writes NEAREST_VISIBLE_ITEM etc.
  memories; law's sensor doTick writes nothing (ported as inert). The memory
  write itself is not a draw, but the sensor's target search and the
  GoToWantedItem arm that follows draw on level random.
- Tick 4, villager x: nature walks (MoveToTargetSink -> PathNavigation ->
  MoveControl steering). Navigation/pathfinding unported.
- Needs: sensor doTick memory writes (ItemEntitySensor nearest-item search),
  GoToWantedItem arm, then the whole navigation stack
  (PathNavigation/WalkNodeEvaluator/A* + MoveControl). Large; not started.

### villager_finds_bed (80 ticks)

- Tick 19, level random: AcquirePoi HOME trigger reaches its POI scan;
  law has no POI manager so the scan finds nothing and draws differ.
- Tick 20, x: walking (same navigation gap).
- Tick 45, cells: bed occupied=true write from SleepInBed unported.
- Needs: POI manager (isVillage/sectionsToVillage/findClosest/findAll in
  sections), AcquirePoi scan arm, SleepInBed + bed-occupied cell write,
  navigation. Large; not started.

## Other documented gaps (inert in the three passing targets)

- Sensor doTick memory writes unported generally (probe-verified no draw
  changes at sensor fire ticks in still); NEAREST_VISIBLE_LIVING_ENTITIES
  never set, so SetEntityLookTarget's gate fails in law where nature's
  trigger runs and finds no entity — same outcome, no draws either way.
- GoToClosestVillage: isVillage=false and sectionsToVillage=0 uniform in law
  (no POI system); trigger returns TRUE always (bytecode iconst_1) and the
  150-draw LandRandomPos burst is ported, so still/min/min-min match.
- InsideBrownianWalk underground arm uses nature's own non-deterministic
  Collections.shuffle (nanoTime-seeded) — unportable by construction; the
  canSeeSky arm (targets are open sky) is ported and returns false.
- Swim water arm unported (targets never in water).
- law day_time advances per tick; nature freezes it (advance_time false,
  Nature.java:138-141). Diverges only at schedule re-evaluations
  (t >= 21), beyond still's 20 ticks but inside loaf (100) / finds_bed (80).
- The other 7 activity packages (WORK, MEET, IDLE, PANIC, PRE_RAID, RAID,
  HIDE behaviors beyond the shared CORE rows) unported; inactive in targets.

## Verified facts for a continuation

- law's unseeded_seed() reproduces nature's counter seeds exactly
  (still #1=5893582539517144509, minmin #1=3447679086515839964).
- Shuffle orders verified via BigInt LCG + f32 division + pow: still
  REST-own [3,0,1,2], minlook [2,1,0]; minmin REST-own [1,2,3,0],
  minlook [2,0,1].
- SetClosestHome returns false BEFORE its nextInt(20) draw when the POI
  search is empty; OneShot behaviors draw no duration;
  getRunningBehaviors has no active-activity filter;
  Behavior.tryStart draws `min + level.nextInt(max+1-min)`;
  sensor tick = `timeToTick--; if <=0 { timeToTick=scanRate; doTick }`.
- Full mechanism notes with per-behavior semantics: session scratchpad
  f2-villager-mechanism.md; javap dumps in /tmp (Brain, Villager,
  VillagerGoalPackages, Behavior, Mob, Activity, Timelines).

## Bought (this commit): the ONE Brain — a table of rows per kind

`brain.rs` is now generic: `def(kind)` returns a row (memories, sensors with
scan rates and requires(), activity rows with behavior priorities, entry
conditions and stop-erase lists, RunOne rows with gates/weights/shuffling
random index, schedule kind, post-tick tail, update order). The villager is
row one, the warden row two (`WardenAi`'s eight ActivityData read from
bytecode). `Brain` itself is generic: registration (provider memories +
sensor requires() + every behavior's getRequiredMemories() — a Behavior's
entry-map keys, a declarative behavior's condition memories via
`BehaviorBuilder$1.getRequiredMemories` = the resolved builder's
`memories()` union — + RunOne gate keys), `checkMemory` (unregistered slot
answers false), active-activity bitmask, `setActiveActivity` /
`setActiveActivityToFirstValid` / `setActiveActivityIfPossible`, the
priority->bucket->insertion start order, and the per-kind tail
(`after_tick`: villager raid nextInt(100), warden `WardenAi.updateActivity`).

Wired: `mob.rs` Senses gained `on_ground`; `think_inner` runs
`brain.after_tick` instead of the hardcoded raid draw and mutes the ambient
hit's voice pitch while `brain.ambient_silenced()` (Warden.getAmbientSound
is null while roaring/digging/emerging); `WARDEN_SCHEDULE` (ambient 80,
Voice::Plain, no goals — Warden.registerGoals is empty) added to
`schedule()`; `sim.rs` senses literal passes `on_ground`.

Judge: rose 2, fell 0 — **warden_stand and warden_stand-min PASS
bit-exact** (full corpus: PASS 578, FAIL 46, INERT 8).

### The warden trace, explained bit-exact (26.2 bytecode)

- Spawn: provider memories [NEMESIS, RECENT_PROJECTILE, TOUCH_COOLDOWN,
  VIBRATION_COOLDOWN], 2 sensors (scanRate 20, delays drawn on
  entity.random pre-adopt), 1 ShufflingList turn (the IDLE RunOne).
  `addActivity` registers every behavior's required memories, so
  DIG_COOLDOWN is registered via DIG_COOLDOWN_SETTER's declarative
  `registered(DIG_COOLDOWN)` condition — DIG's conditions
  {ROAR_TARGET absent, DIG_COOLDOWN absent} are met at spawn, and
  `WardenAi.updateActivity` (after the brain tick, every tick) activates
  DIG at the end of tick 1. EMERGE needs IS_EMERGING present (never set —
  the harness summon runs no finalizeSpawn).
- Tick 1 (31 body steps): ambient gate nextInt(1000) + the IDLE RunOne
  shuffle puts RandomStroll first; its `LandRandomPos.getPos(mob,10,7)`
  search spends 30 body steps and FINDS (28682,1,0) — WALK_TARGET is set
  (codec-less memory: no NBT path, so its absence in traces proves
  nothing). DoNothing would have drawn on the level random (0 seen).
- Tick 2 (39 body steps, 0 level): MoveToTargetSink (CORE p3, WALK_TARGET
  present) runs `checkExtraStartConditions` -> `tryComputePath` ->
  `createPath` answers null because `GroundPathNavigation.canUpdatePath`
  is `onGround || isInLiquid || isPassenger` and the warden is not on
  ground yet at brain time (it first touches ground during tick 2's move,
  after the brain). The null path falls back to
  `DefaultRandomPos.getPosTowards(mob,10,7,target,PI/2)` — 10 attempts of
  `generateRandomDirectionWithinRadians` (nextFloat + nextDouble = 3
  steps, +nextInt = 4 when the radius check passes): 8 accepted + 2
  rejected = 38 steps, +1 ambient = 39. Verified by LCG simulation:
  end state 211b8ace76d8 matches nature's E2 bit-for-bit. The fallback's
  candidates all fail validation or the second createPath (still null),
  so `checkExtraStartConditions` erases WALK_TARGET and fails — no
  duration draw (Behavior.tryStart never reaches it).
- Tick 3 (1 body, 1 level): WALK_TARGET now absent, onGround true ->
  Digging's entry passes and `checkExtraStartConditions` (onGround) passes;
  `Behavior.tryStart` draws `level.nextInt(1)` (min=max=100) and starts
  (pose DIGGING — ambient silenced; the dig sound draws on the level's
  separate soundSeedGenerator, invisible in traces). Digging then runs
  100 ticks quietly (canStillUse = removalReason==null, no tick override).
- Ticks 4-30: ambient gate only (1 body step each).
- Sounds draw on `Level.soundSeedGenerator` (`RandomSource.createThreadSafe`),
  not `level.random` — invisible in E/L traces.
- `Behavior.tryStart` draws its duration on `ServerLevel.getRandom()`
  (verified bytecode), OneShot draws none, DoNothing overrides tickOrStop
  to run until its end timestamp.

### Still parting (unchanged, need large unported systems)

- villager_finds_bed, villager_wants_the_loaf: sensor doTick memory writes
  (POI/item sensing), GoToWantedItem/SleepInBed arms, and above all
  navigation — `createPath` answers null in law (no pathfinder), so no
  behavior ever walks; nature's villager walks (x parts) and its
  MoveToTargetSink start draws `level.nextInt(max+1-min)` where law's
  checkExtra fails first. Also law day_time advances per tick while
  nature freezes it (advance_time false), diverging at schedule
  re-evaluations (t >= 21).
- Not ported, named in brain.rs: sensor doTick writes, POI queries,
  createPath/pathfinding, vibration listener + anger management (no
  vibration is ever received in these worlds — canTargetEntity refuses
  wardens), Digging.stop's remove(DISCARDED), MoveToTargetSink's retry
  cooldown (stop never runs), hasMalus/build-height checks in the
  fallback search (no malus model; candidates here are inside any build
  height).

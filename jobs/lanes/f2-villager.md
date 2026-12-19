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

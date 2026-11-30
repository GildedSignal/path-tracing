# spawns: what makes a mob appear, and what a crowd of them costs

**Goal, one line:** plan mob spawning — the smallest set of rows that makes a mob appear and stay,
the substrate each row calls, where the draws enter, and the price of a crowd — and build none of it.

Branch `w13/spawns`, base `c04d9703` (`vibe/untangle-yarn-duplicates`). **No code, no rows, no
table.** The tree's only change is this file, so `scripts/witnesses.floor` does not move, the
provenance census does not move, and the yardstick line is the one the base already quotes:

```
law 44609 lines with the tests (23081 code, 21528 test), 124 files; judged 3778 of 26990 (14.0%); witnesses 12200 rows in 98 tables, floor 12200, 64 count-protected
```

Every jar number below was read with `javap -p -c -constants` against
`META-INF/versions/26.2/server-26.2.jar`, sha256
`183c0499c5f855570ee487dd38e141a53f0121f83a0b07a3bac2d8b6698823e8` (the artefact `anvil.rs` already
cites). The JDK is the rig's, `scripts/common.ps1`'s `$Jdk`
(`%LOCALAPPDATA%\ImmersiveMinecraft\data\java\java-runtime-epsilon\bin`), and it carries `javap`
(the mob-cadence lane reported that this machine had none; it has one there). Offsets are `javap`'s
bytecode offsets, `first-last` inclusive, and they are the form a `# source:` line wants.

## The answer, in one paragraph

**A spawn is not a scanner; it is the attempt pass of a relaxation this crate already has.** The jar
spends, per tick, one pass over the spawn-eligible chunks (`NaturalSpawner.spawnCategoryForChunk`),
which draws *one cell* per (chunk, category) and then walks a small random path around it
(3 × `ceil(nextFloat·4)` steps of ±5 in x/z). Each drawn cell is either refused by a predicate (the
spawnable block, the light, the 24…128-block distance, the free box, the kind's placement) or
accepted as a spawn, and the whole thing is bounded by a **cap on the field's own sum** —
`maxInstancesPerChunk × spawnableChunkCount / 289` — while what removes a spawn is not an age but a
**distance plus a 1-in-800 draw**. That is `population::relax` exactly: a field, a bound on its sum,
a draw that names a cell, a validity predicate, a timer. `population.rs` opens by saying its numbers
are unjudged and reconstructed from the item timer and the cramming cap; this lane read the numbers
out of the jar, and they are the four tables below. **What the substrate is missing is one cap that
is not a number and one timer that is not an age.** Nothing here needs a new kernel.

## What the jar says, member by member

### The cycle and its gates

| Fact | Value | Cite |
|---|---|---|
| a category is spawned when the chunk is spawn-eligible | per chunk, per tick | `ServerChunkCache.tickChunks 0-322` |
| friendlies (and every `isPersistent` category) only on | `gameTime % 400 == 0` | `ServerChunkCache.tickChunks 102-123` |
| enemy categories on when | `doMobSpawning && doMobSpawning-monsters` (two gamerules; **not** difficulty) | `ServerLevel.isSpawningMonsters 0-43`, `MinecraftServer`→`setSpawnSettings` |
| a chunk is a spawn candidate when its **centre** is within | `128` blocks, horizontal only (`< 16384`) of a non-spectator player | `ChunkMap.playerIsCloseEnoughForSpawning 0-31`, `ChunkMap.euclideanDistanceSquared 0-51` |
| the chunk must also be within | Chebyshev `8` chunks of a player (the tracker), and tickable and inside the world border | `DistanceManager.hasPlayersNearby 0-40`, `ServerLevel.canSpawnEntitiesInChunk 0-27` |
| the candidate list is shuffled with | `nextInt(i)` for `i = n…2` — **n−1 draws** of the level's stream | `Util.shuffle 0-56` |
| a drawn cell must be at least | `24` blocks from every player and from the world spawn | `NaturalSpawner.isRightDistanceToPlayerAndSpawnPoint 0-106` |
| …and no further than | `despawnDistance` (128, or 64 for `WATER_AMBIENT`) unless the type `canSpawnFarFromPlayer` | `NaturalSpawner.isValidSpawnPostitionForType 0-152` |
| one chunk's drawn cell | x,z uniform in the chunk; **y uniform in `[minY, WORLD_SURFACE+1]`** | `NaturalSpawner.getRandomPosWithin 0-81` (`Mth.randomBetweenInclusive`) |
| the walk around it | `3` outer × `ceil(nextFloat·4)` ∈ 1…4 inner; each inner `x += nextInt(6)−nextInt(6)`, same for z | `NaturalSpawner.spawnCategoryForPosition 0-504` |
| the pack size, once a mob is chosen | `minCount + nextInt(maxCount + 1 − minCount)` | same, `295-323` |
| the spawn's yaw | `nextFloat · 360` | same, `384-406` |
| the call stops after | `getMaxSpawnClusterSize()` spawns, default `4` | same, `468-478`; `Mob.getMaxSpawnClusterSize 0-1` |
| the first block test | the drawn cell must not be a redstone conductor | same, `21-38` |

### The caps

| Cap | Rule | Cite |
|---|---|---|
| global | `count[category] < maxInstancesPerChunk × spawnableChunkCount / 289`, integer division | `NaturalSpawner$SpawnState.canSpawnForCategoryGlobal 0-31` |
| `289` | `(int)17.0²` | `NaturalSpawner.<clinit> 19-29` |
| `spawnableChunkCount` | the size of the tracker holding chunks within **8** chunks of a player — up to `(2·8+1)² = 289` | `DistanceManager.getNaturalSpawnChunkCount 0-19` |
| local (per player) | any player near the chunk with `count[category] < maxInstancesPerChunk` lets it through | `LocalMobCapCalculator.canSpawn 0-67`, `$MobCounts.canSpawn 0-23` |
| `MobCategory` rows (max/chunk, friendly, persistent, despawn) | `MONSTER 70 f f 128` · `CREATURE 10 t t 128` · `AMBIENT 15 t f 128` · `AXOLOTLS 5 t f 128` · `UNDERGROUND_WATER_CREATURE 5 t f 128` · `WATER_CREATURE 5 t f 128` · `WATER_AMBIENT 20 t f 64` · `MISC −1 t t 128` | `MobCategory.<clinit>` |
| `getNoDespawnDistance` | `32` | `MobCategory.getNoDespawnDistance 0-2` |
| per biome, a charge and a budget | `charges = Σ_i charge_i / √distSqr_i`; a spawn needs `charges · charge ≤ energyBudget`; `0` charge means free | `NaturalSpawner$SpawnState.canSpawn 0-77`, `PotentialCalculator.getPotentialEnergyChange 0-62`, `$PointCharge.getPotentialChange 0-28` |

`MISC`'s `−1` is a real row and not an accident: `maxInstancesPerChunk × chunks / 289` is `≤ 0`, so
`count < 0` is never true. `MISC` is filtered out three times over (friendly, persistent, and this).

### The gate a kind passes

| Fact | Value | Cite |
|---|---|---|
| placement | `ON_GROUND`, `IN_WATER`, `IN_LAVA`, `NO_RESTRICTIONS` | `SpawnPlacements.<clinit>`, `SpawnPlacementTypes` |
| `ON_GROUND` | border, `below.isValidSpawn`, `isValidEmptySpawnBlock(pos)`, `isValidEmptySpawnBlock(pos.above())` | `SpawnPlacementTypes$1.isSpawnPositionOk 0-81` |
| `IN_WATER` | border, the cell's fluid is water, the cell above is not a redstone conductor | `SpawnPlacementTypes` lambda `$static$1` |
| a cell is empty enough when | not a full collision shape, not a signal source, no fluid, not `#PREVENT_MOB_SPAWNING_INSIDE`, and the type does not call the block dangerous | `NaturalSpawner.isValidEmptySpawnBlock 0-53` |
| monsters' light | `sky > nextInt(32)` refuses; then `block > limit` refuses when `limit < 15`; then `maxLocalRawBrightness ≤ sample(monsterSpawnLightLevel)` | `Monster.isDarkEnoughToSpawn 0-113` |
| …with the light numbers per dimension | overworld `uniform 0…7`, block limit `0`; nether `7`, limit `15`; end `15`, limit `0` | `data/minecraft/dimension_type/{overworld,the_nether,the_end}.json` |
| …and a thunderstorm dims the sky by | `10` instead of `skyDarken` | same, `60-91` |
| animals' light | `getRawBrightness(pos, 0) > 8`, i.e. raw daylight, and `below` is in `#ANIMALS_SPAWNABLE_ON` | `Animal.checkAnimalSpawnRules 0-51`, `isBrightEnoughToSpawn 0-18` |
| a mob's own last checks | `noCollision(type.getSpawnAABB)`, `checkSpawnRules`, `checkSpawnObstruction` (`!containsAnyLiquid && isUnobstructed`) | `NaturalSpawner.isValidSpawnPostitionForType 111-152`, `NaturalSpawner.isValidPositionForMob 0-61`, `Mob.checkSpawnObstruction 0-28` |
| the spawn-rule predicate | 83 registered types, each a row of (type, placement, heightmap, predicate) | `SpawnPlacements.<clinit>` (83 `register` sites) |
| peaceful | a type not `allowedInPeaceful` is refused, and is discarded on `checkDespawn` | `SpawnPlacements.checkSpawnRules 0-64`, `Mob.checkDespawn 0-28` |

**`skyDarken` is a clock now, not a sine.** `Level.updateSkyBrightness` is
`skyDarken = (int)(15.0f − environmentAttributes.getDimensionValue(SKY_LIGHT_LEVEL))`
(`Level.updateSkyBrightness 0-25`, `Level.getSkyDarken 0-4`), and the level's value comes from the
`gameplay/sky_light_level` track of `data/minecraft/timeline/day.json`: period `24000`, keyframes at
`133 → 1.0`, `11867 → 1.0`, `13670 → 0.26666668`, `22330 → 0.26666668`, `modifier: multiply`, over a
base of `15`. So noon is `0` and midnight is `11` — the two numbers `light.rs`'s own doc already
states — and they are a **4-keyframe row of a 24,000-tick clock**, not a table lookup in `sin.bin`.
Rain no longer darkens the sky in 26.2: `updateSkyBrightness` reads one attribute.

### The despawn

`Mob.checkDespawn 0-189`, in order:

1. Peaceful and the type is not allowed there → `discard`.
2. `isPersistenceRequired() || requiresCustomPersistence()` → `noActionTime = 0`, return.
3. `player = level.getNearestPlayer(this, -1.0)`; if there is one, with `d2` its squared distance:
   - `d2 > despawnDistance²` and `removeWhenFarAway(d2)` → `discard`;
   - `noActionTime > 600` **and** `random.nextInt(800) == 0` **and** `d2 > 32²` **and**
     `removeWhenFarAway(d2)` → `discard`;
   - `d2 < 32²` → `noActionTime = 0`.

`noActionTime` is `+1` at the top of `Mob.serverAiStep 0-7`. **So the mob-cadence lane's open gap is
answered:** the counter is reset by `Mob.checkDespawn` at `176-186` (nearer than 32 blocks, or a
persistence flag), and nowhere else; `mob.rs` never resetting it is a defect in `mob.rs`, not a
missing jar fact.

`removeWhenFarAway` is the per-kind switch, and it is **the** despawn row: `Mob` declares `true`,
`Animal` declares `false` — *a cow never despawns* — and 19 classes in `net/minecraft/world/entity`
declare their own, read one at a time with `javap`: **6 return `false`** (`Animal`, `Allay`,
`AbstractGolem`, `Warden`, `Villager`, `WanderingTrader`), **4 return `true`** (`CamelHusk`,
`ZombieHorse`, `AbstractNautilus`, `Hoglin`), and **9 delegate** to `super` or a flag (`Axolotl`,
`Chicken`, `Cat`, `Ocelot`, `AbstractFish`, `PatrollingMonster`, `Piglin`, `ZombieVillager`,
`Raider`). `getMaxSpawnClusterSize` is declared 7 times with values `AbstractHorse 6`,
`AbstractFish 8`, `Wolf 8`, `HappyGhast 1`, `Ghast 1`, `Pillager 1`, `AbstractSchoolingFish`
delegating; `isMaxGroupSizeReached` in 1 (`TropicalFish`); `checkSpawnRules` in 2 (`Zombie`,
`PathfinderMob`); `requiresCustomPersistence` in 7. That is the whole per-kind policy: **~30 rows on
top of the 86 kind rows already in `mob.rs`**, every one of them read rather than guessed.

### The spawner block and the trial spawner

`BaseSpawner` (`BaseSpawner.<clinit>`, `serverTick 0-746`, `delay 0-77`): delay `20`, min `200`,
max `800`, `spawnCount 4`, `maxNearbyEntities 6`, `requiredPlayerRange 16`, `spawnRange 4`; the
position is `pos + (nextDouble − nextDouble)·spawnRange + 0.5` in x and z and `pos.y + nextInt(3) − 1`
(`BaseSpawner.lambda$serverTick$0 0-80`); a kill of the delay aborts the whole tick
(`if count >= maxNearbyEntities → delay(); return`), and any successful spawn re-arms the delay.
`TrialSpawner`: cooldown `36000`, player range `14` (`TrialSpawner$FullConfig.<clinit> 11-34`),
config `spawnRange 4, totalMobs 6.0, simultaneousMobs 2.0, +2.0/player, +1.0/player, 40 ticks between
spawns`, items every `160` (`TrialSpawnerConfig$Builder.<init> 0-72`,
`TrialSpawnerConfig.ticksBetweenItemSpawners 0-3`), and six states with
`(light, spin, capable)` = `inactive (0, −1, no)`, `waiting_for_players (4, 200, yes)`,
`active (8, 1000, yes)`, `waiting_for_reward_ejection (8, −1, no)`, `ejecting_reward (8, −1, no)`,
`cooldown (0, −1, no)`, plus `40` before ejecting after the last kill and `30` between ejections
(`TrialSpawnerState.<clinit>`).

## The substrate: which of `cell`, `clock`, `contact` — and the walk or a scan

**Neither the walk nor the scan: the draw.** The jar's per-chunk loop is an implementation of a
relaxation, and this crate already has that relaxation (`population::relax`, judged by
`population_witness` 1/1 green on this tree). The walk is not a generator; it is *what the draw
returns* — a cell — and its constants (±5, range 6, three outer passes, `ceil(nextFloat·4)`) are a
row of the table that names the draw, the way `mob.tsv` names the wander's `(10, 7)`.

| What the jar does | Substrate | The call |
|---|---|---|
| per chunk, per category, one drawn cell and its walk | `population::relax`'s attempt pass | `relax(field, residents, live, rule, valid, draw)`; the walk is the `draw` closure's body |
| the spawnable-block rule | `cell` | the cell's model (`isCollisionShapeFullBlock`), its fluid, `Rules::is_signal_source`, and two columns `Rules` does not have yet |
| the light | `light::Plane` over `cell` + `sweep`'s ball | `plane.level(Channel::Sky, pos)`, `plane.level(Channel::Block, pos)`, `plane.brightness(pos, sky_darken)` — three reads, no derivation (`valueshape.md` says the same) |
| `noCollision(spawnAABB)` | `sweep` at zero velocity | the existing `World::no_collision(bounds, context)` |
| `checkSpawnObstruction`'s `isUnobstructed` | `contact` | a body-vs-body box query; today only writes exist, so this is one call the crate has not written |
| the caps | `population::total(field)` + a **predicate** | `Rule::cap` is an `i32` today; the jar has a global cap *and* a per-player cap, and composing two `relax` calls would double-spawn |
| the 400-tick friendly cycle | `clock::in_phase` | a period the world already owns (`gameTime % 400`) |
| the 600-tick / 1-in-800 despawn | `population::Resident::age` **plus a draw and a distance** | `expired(age, lifetime, persistent)` is an age only; the jar's timer is `age > 600 ∧ draw ∧ d² > 1024 ∧ removeWhenFarAway(d²)` |
| the spawner's 200…800 delay | `clock::Crossing` | a `Crossing { step: −1, at: 0, land: … }` on the count, re-armed on every success |
| the trial spawner's six states | `clock` per state + a player-radius gate | each state is a duration; `40`, `30`, `36000` are its rows |

**The phase question, answered.** Spawning is memoryless in *time* (`unify.md`'s line is right): it
shares no period with the sky, so no gate on `clock`'s phase may stand in for its draws. What it
shares is the **RNG's draw index**, and that index is not a world clock.

## Where the draws enter — and the fact that decides the whole design

**There are two streams, and both are seeded from `System.nanoTime()`.**

- `Level.random` is built once in `Level.<init> 36-40` as `RandomSource.create()`, i.e.
  `new LegacyRandomSource(RandomSupport.generateUniqueSeed())`, and
  `generateUniqueSeed` is `SEED_UNIQUIFIER.updateAndGet(x → x·1181783497276652981L) ^ System.nanoTime()`
  (`RandomSupport.generateUniqueSeed 0-15`). **It is not derived from the world seed.**
- Every entity gets its own `RandomSource.create()` in `Entity.<init> 43-46` — so a newly spawned
  mob's own stream is unrecordable too, and `mob.rs`'s `Draws` (a recorded slice, refusal on
  exhaustion) is the only honest form for it.

Consequences, in order of how much they cost:

1. **A live spawn cannot be predicted by any law.** Not by us and not by Mojang. The spawn *set* of
   a world is nature: it enters as `# source: recording <path>`, never `derived`, and a `jar` cite
   would be a lie about a bytecode offset.
2. **The level's stream is one stream for the whole level**, shared with random ticks, fluid ticks
   and weather. A rule that skips one consumer's draw moves every later draw. So *"sparse and dense
   give the same bits"* (`now.md` item 1) is not an optimisation here: it is a constraint on what may
   be skipped, and a lazy mob's turn still owes its draws unless the draws are recorded.
3. **The draw budget is the reason presence must stay small.** Per presence holder per tick: the
   shuffle's `n−1 = 200`, the three position draws per (chunk, category) `≈ 3·202·6 = 3,636`, and the
   outer walk's `≈ 18` per (chunk, category) `≈ 21,800` — about **25,650 draws a tick** for one
   player's disc. At 2 ns a draw that is 51 µs, five times the predicates' own floor. So the
   planner must not replay the cycle for a bot that is not *present*: presence is the switch the map
   already specifies ("by default a traveling bot is a body … the swarm switches presence on where it
   pays", `map/detail/server.md`), and this is the number that makes that rule load-bearing rather
   than tidy.
4. **A recording is level-scoped, not bot-scoped.** Because the stream is the level's, one recorded
   run answers every bot that later asks what spawned: the spawn of a world is a *shared* fact, like
   the weather. That is the only form in which a crowd's mobs are affordable at all.

**The one caveat that would change this.** If we ever take the other route — derive the draws from a
recorded seed — then the *order* the cycle consumes them in must be reproduced exactly, and the first
thing that order depends on is `collectSpawningChunks`' iteration over a `Long2ByteMap.keySet()`, a
hash order (`ChunkMap.collectSpawningChunks 0-78`, `DistanceManager.getSpawnCandidateChunks 0-24`).
Reproducing fastutil's hashing to get the chunk order is a bandaid wearing a generator's clothes. I
refuse it; see below.

## The smallest set of rows

Four tables, and two columns on the cell's own row. Rows are data; a kind is never code.

**1. `spawn_gate.tsv` — 83 rows, one per registered type** (`jar 26.2 SpawnPlacements.<clinit>`).
They are 80 of the 86 kinds plus `iron_golem`, `snow_golem` and `villager`; the six kinds with no
entry are `allay`, `bee`, `piglin_brute`, `sniffer`, `tadpole`, `zombie_nautilus` (86 − 6 + 3 = 83,
which is the check that the read is complete).
Columns: `kind · placement · heightmap · rule · remove_when_far_away · max_cluster · max_group ·
can_spawn_far_from_player · can_summon · allowed_in_peaceful`. (The despawn distance is a category's,
not a kind's, so it is held once, in table 3.)
Substrate: `cell` (model, fluid, `is_signal_source`, `valid_spawn`, `prevents_spawning`), `light`
(three reads), `sweep` (`no_collision`), `contact` (`isUnobstructed`).
Rows needed for a mob to appear *and persist*: all 83 are one read each; the ~30 per-kind
declarations listed above are where the behaviour differs. This table also carries the answer to
`Mob.checkDespawn`'s per-kind switch, so nothing in `mob.rs` grows a branch.

**2. `spawn_light.tsv` — 3 rows plus 4 keyframes** (`jar 26.2 Monster.isDarkEnoughToSpawn 0-113`,
`data/minecraft/dimension_type/*.json`, `data/minecraft/timeline/day.json`).
Columns: `dimension · block_light_limit · light_provider · thundering_darken(10)`; and
`sky_darken(t) = (int)(15 − 15·track(t))` with `track`'s four keyframes at `133/11867/13670/22330`.
Substrate: `light` + `clock` (period `24000`). This is the row that makes the light gate closable at
all; today `sky_darken` is an argument nothing computes.

**3. `spawn_cycle.tsv` — ~20 rows of the cycle's numbers**
(`jar 26.2 NaturalSpawner.<clinit>`, `spawnCategoryForPosition 0-504`,
`isRightDistanceToPlayerAndSpawnPoint 0-106`, `ChunkMap.playerIsCloseEnoughForSpawning 0-31`,
`MobCategory.<clinit>`, `Mob.checkDespawn 0-189`).
Columns: `min_distance 24 · spawn_distance_chunk 8 · distance_block 128 · inscribed_square 5 ·
magic 289 · friendly_period 400 · outer 3 · walk 6 · spawn_yaw 360 · max_cluster 4 ·
no_despawn 32 · no_action 600 · despawn_odds 800 · despawn_distance per category · cap per category`.
Substrate: `population::Rule` (attempts, cap, lifetime) + `clock::in_phase` + `mob::Draws`.

**4. `mob_spawn_table.tsv` — 795 rows, one per (biome, category, kind)**
(`jar 26.2 data/minecraft/worldgen/biome/*.json`, 66 files, counted `"weight":` occurrences).
Columns: `biome · category · kind · weight · min · max`; and `spawn_cost.tsv`, a handful of rows
(soul sand valley's four: `charge 0.7, energy_budget 0.15`), for `SpawnState.canSpawn`'s potential.
Substrate: `cell` (the biome is a cell's answer, keyed the way `cell` already keys terrain) + a
weighted draw.

**5. `Rules` gains two columns** — `valid_spawn` (always / never / the type's) and
`prevents_spawning` (`#PREVENT_MOB_SPAWNING_INSIDE`, which is `#rails` and descendants). Substrate:
`cell`, one column each, exactly as `valueshape.md` asks for `dampening`/`emission`. Without them a
mob can appear on a rail.

Out of the smallest set, planned but not needed for "a mob appears and persists":
`spawner_block.tsv` (7 defaults + the position walk), `trial_spawner.tsv` (6 states + 6 numbers),
`custom_spawner.tsv` (phantoms' `60 + nextInt(60)` × 20 and `72000`, patrols, cats, the wandering
trader). Each is a `clock` row over the same three callbacks; none of them is a new mechanism, and
none of them should be built before the gate has a caller.

## What it costs — measured, not claimed

One scratch binary outside the tree (`D:\path-tracing-scratch\w13-spawns\bench`, `law` by path,
`--release`, `cargo run`), and the law's own counters. Reproduce the shape with `cargo test -p law
--release --test population_witness --test light_witness` (1/1 and 4/4 green on this tree) and
`--test mob_calendar` (8/8).

| Measure | Number | How |
|---|---|---|
| `population::relax`, at the cap (70 of 201 cells) | **0.17 µs per tick** | 5,000 ticks × 1,206 attempts; the attempt pass breaks at the cap, so the tick costs the timer over 70 residents |
| `population::relax`, never at the cap | **9.1 µs per tick**, 7.5 ns per attempt | same with `cap = 100,000` |
| a light gate read (sky + block + brightness) | **11 ns** the triple | 1,206,000 triples through `Plane::level`/`brightness` |
| one `light::Plane::relight` (an edit, or a first read) | **8.0 ms** = 85,744 cell visits at 42–50 ns | `relight` at `[0,41,0]` over a flat stone world, twice |
| a mob's calendar, 250 cows standing | 214 µs/tick = **0.86 µs per mob-tick**, 1.66 µs per turn | `MobWorld::step_tick` × 60 ticks |
| …2,000 cows | 8.5 ms/tick = 4.2 µs per mob-tick | same |
| …8,000 cows | 126 ms/tick = **15.8 µs per mob-tick**, 30.6 µs per turn | same |
| candidate chunks per player | **193–208, mean 202.2** of the 16 sub-chunk positions | the jar's own test, evaluated |

Two facts fall out of the table.

**The light is a per-section object or it is nothing.** A relight is 8 ms — 16 % of a 50 ms tick for
one block changed — because its unit of work is the ball, `2·cells_in_ball(2·MAX)` reads and
`cells_in_ball(MAX)` writes per channel. A spawn gate that relights would cost that *per attempt*. A
spawn gate that reads costs 11 ns. So the plane must be built per `16³` section, once, and read; and
a spawn attempt's failure must never fall back to deriving.

**The mob calendar is quadratic, and that, not the law, is what a crowd hits.** Total cost per tick
measured at 250/500/1,000/2,000/4,000/8,000 cows: 214 µs, 631 µs, 2.2 ms, 8.5 ms, 28.9 ms, 126 ms —
a doubling of the crowd costs ×3–4, and the per-turn cost rises linearly with the crowd (1.66 → 30.6
µs). `Wheel::columns` is a `Vec<u32>` per class, so every turn's re-insertion is a memmove over the
column. Nothing in the spawn code caused that and nothing in the spawn code can fix it: it belongs to
`certificate.rs`. At 250 cows a tick is 0.4 % of the server's budget; at 8,000 it is 2.5 ticks.

### The crowd at 10⁹, with the light cone

| Quantity | Number | Derivation |
|---|---|---|
| spawn attempts per presence holder per tick | **1,213** | 202.2 candidate chunks × 6 categories (`CREATURE` and `MISC` filtered out on 399 of 400 ticks) |
| draws per presence holder per tick | **≈ 25,650** | shuffle 200 + 3·202·6 + 18·202·6 |
| predicate price of one presence holder | ~9 µs at the substrate's floor, ~30 µs with the gate's cell reads | 1,213 × 7.5 ns … × 25 ns |
| presence holders a 50 ms tick buys | **~1,650** | 50 ms ÷ 30 µs |
| mobs a presence holder's disc can hold | **~49 monsters** (+ ambient/water) | cap 70 of 289 chunks, 202 chunks in the disc → 70·202/289 |
| monsters per chunk at the cap | **0.242** | 70 / 289 |
| mobs, all 10⁹ bots present | 1.2×10¹² attempts/tick = **7,200 s per tick** at 6–7.5 ns | 10⁹ × 1,213 |
| mobs, all 10⁹ bots folded | **0** | a folded bot holds no ticket and no player-list entry |

So the sentence that matters is not about the law's speed. **Mobs scale with the area a presence
holder keeps loaded, not with the bot count**: 0.242 monsters per candidate chunk is the whole
population law, and the light cone bounds *which* chunks are candidates at all — the `8`-chunk
tracker and the `128`-block centre test are the cone, expressed as rows. At 10⁹ bots the answer is
that presence is an O(10³) tool, exactly as the map rules, and the mob count per presence holder is
50, not 50,000.

## What I refuse, and why

1. **A port of `NaturalSpawner` as a scan.** A per-chunk loop drawing positions would be a second
   mechanism for "a count settles to a cap", and `population::relax` is that mechanism. It is the
   same refusal `mob-two-kinds` made about two mechanisms for a cow and a zombie.
2. **A `Kind` enum, a `match` on a spawn rule, or a per-kind spawn function.** A kind's spawn facts
   are 5 columns of `spawn_gate.tsv`. `a_third_kind_is_a_row` stays the property.
3. **A `derived` or `jar` cite for the draws.** Both streams are seeded from `System.nanoTime()`.
   A row that says `derived` there would claim the port can reproduce what Mojang itself cannot.
4. **Deriving the draws from a recorded seed.** It would require reproducing
   `Long2ByteMap.keySet()`'s hash order to get the shuffle's input list. That is a special case
   dressed as a generator.
5. **A mean where a draw belongs.** The despawn is `nextInt(800) == 0` and the spawner's delay is
   `200 + nextInt(601)`; naming a period for either is the mistake `mob-cadence` refused for
   `reduced(interval)`.
6. **Relighting inside the gate**, or a fallback that derives a level it could not read. 8 ms.
7. **Building `BaseSpawner`, `TrialSpawner` and the four custom spawners now.** They are rows over
   the substrate above; building them before the gate has a caller is code without a witness.
8. **A spawn column in `sim.rs` before the wheel's column is fixed.** A spawning column would inherit
   the measured quadratic and turn a scheduling defect into a spawn defect.
9. **A test that asserts a spawn rate.** "n spawns in k ticks" tests the RNG. The witness is a
   recorded draw stream replayed bit for bit, and a record that runs out is a refusal.
10. **Any `#[allow]`, tolerance, weakened or deleted test.** None was touched; none will be.

## Gaps named, not patched

1. **`population::Rule` cannot say what the jar says.** `cap: i32` is one bound on one field; the jar
   has a global bound and a per-player bound, and two `relax` calls would spawn twice. `expired` is
   an age; the jar's timer is an age, a draw and a distance. The honest change is two callbacks —
   `local: impl FnMut(u32) -> bool` for the per-player cap, and `far: impl FnMut(u32) -> bool` for the
   distance — with `lifetime` left to the item timer that named it. That is a substrate change, so it
   is the integrator's call, and it is the first thing I would do.
2. **`Wheel`'s column is a `Vec`** (measured, above): a fit through the six points says a whole 50 ms
   tick holds about **5,000 mobs** and 8,000 cost two and a half of them. Until the column is not a
   `Vec`, that is the crowd a world has, and no spawn code can raise it.
3. **`sky_darken` has no producer.** Every light consumer takes it as an argument
   (`light.rs:111`, `growth.rs:126`, `redstone.rs:981`); the row that computes it from the 24,000-tick
   timeline does not exist. This is the one missing row that blocks the light gate.
4. **`Rules` has no `valid_spawn` / `prevents_spawning`**, and `states.tsv` has no dampening or
   emission column (`valueshape.md` names the second). Both are cell columns, not code.
5. **`SpawnState` is O(all entities) per tick** (`NaturalSpawner.createState 0-153` iterates
   `level.getAllEntities()`), and `PotentialCalculator.getPotentialEnergyChange` is O(charges) per
   attempt. Neither is a law; both are an index the map already asks for (`server.md` §3).
6. **`getNearestPlayer` is called per attempt and per mob per tick** — O(players) without the spatial
   index `server.md` promises, and it must keep vanilla's list-order tie-break behind a differential
   gate.
7. **Six kinds have no `SpawnPlacements` entry** — `allay`, `bee`, `piglin_brute`, `sniffer`,
   `tadpole`, `zombie_nautilus` — and three of the 83 entries are not kinds (`iron_golem`,
   `snow_golem`, `villager`), so 86 − 6 + 3 = 83. The six are summoned, not spawned: in the gate
   table an absent row must mean "cannot spawn naturally", never "unknown".
8. **The `noActionTime` reset** is `Mob.checkDespawn 176-186` (above); `mob.rs` should take it from
   there rather than inventing a site.

## What I would do next, in order

1. **Close the substrate** (a change to `population.rs`, small): `local` and `far` callbacks, and
   `Draws` reused for the 1-in-800. Witness it against `population.tsv`'s existing rows plus four new
   ones — the two caps and the two despawn branches — and raise `scripts/witnesses.floor` with them.
2. **`spawn_gate.tsv` + the two `Rules` columns.** This is where the 83 rows and the block's two
   answers land, and it is the table a witness can execute end to end: a drawn cell, a kind, a
   verdict. Substrate: `cell` + `light` + `sweep` + `contact`.
3. **`sky.tsv`** (the timeline's four keyframes) so `sky_darken` stops being an argument, and one
   light-gate row per dimension.
4. **`spawn_cycle.tsv` and one recorded tick** — the jar's shuffle, walk and pack, replayed from a
   recording, with the draws taken as inputs. That is the first witness that a mob appears.
5. **`mob_spawn_table.tsv` (795 rows)** only when a biome the bot stands in needs an answer. It is
   the largest table and the last one to earn its keep.
6. **The wheel's column**, before any crowd: it is the difference between 2,000 mobs and a crowd.
7. **The spawner and trial spawner rows** when a track or a farm needs one, and not before.

## The one thing the integrator must know

`map/detail/scales.md` §4.10 and `map/now.md` say mobs are "law and deterministic, precomputed like
everything that is not a human, their draws entering as inputs". **The body is; the spawn is not.**
Both streams that name a spawn — the level's and the new entity's — are seeded from
`System.nanoTime()` (`Level.<init> 36-40`, `Entity.<init> 43-46`,
`RandomSupport.generateUniqueSeed 0-15`), so a world's spawn history is nature and can only be a
`recording`. What the law owes is: replay a recording bit-exactly, and *bound* the unrecorded with the
cone and the caps. The line in the map should say that before a lane spends a week deriving draws it
cannot derive.

<!-- Map: unchanged, because this lane adds no code and no rows; the integrator folds the
     "spawn is nature, the body is law" correction above into map/now.md and scales.md §4.10. -->

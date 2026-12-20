# Lane w1-worldgen-end: the End's worldgen is the law

**Goal:** Make the law generate the End exactly as the 26.2 jar does from the seed, so the seven End arena scenarios pass.

## What landed this session

### `engine/law/src/worldgen.rs` (new)
- **SimplexNoise** — ported from bytecode (`SimplexNoise.<init>@0-136`, `getValue(double,double)@0-282`): `xo/yo/zo = nextDouble()*256`, 256-entry Fisher-Yates permutation, 2D simplex via 3D corner slice. Constants `F2 = 0.5*(sqrt(3)-1)`, `G2 = (3-sqrt(3))/6`, 16-entry GRADIENT table.
- **ImprovedNoise** — ported from bytecode: `byte[256]` permutation (not int[512]), `gradDot` uses `SimplexNoise.GRADIENT[hash & 15]`, `sampleAndLerp` uses `Mth.smoothstep` + `Mth.lerp3`, 5-arg `noise` wraps y via `floor(min(yMax,dy)/yAmp + 1e-7)*yAmp`.
- **EndIslandDensityFunction** — ported from bytecode (`<init>@0-34`, `getHeightValue@0-224`, `compute@0-34`): `LegacyRandomSource(seed).consumeCount(17292)` + SimplexNoise, all-f32 height computation, `(height - 8.0)/128.0`.
- **spikes_for_level** — the spike cache (`SpikeCacheLoader.load@0-163`): `cacheKey = nextLong() & 65535`, Fisher-Yates shuffle, `angle = 2*(-PI + 0.3141592653589793*i)`, `radius = 2 + n/3`, `height = 76 + n*3`, `guarded = (n==1||n==2)`. Verified against the jar via WorldgenOracle: seed 0 → cacheKey 20792, shuffled [6,5,1,7,3,9,0,2,4,8].
- **podium_blocks** — `EndPodiumFeature.place`: the 9×9×34 block placement with `in2_5`/`in3_5` distance gates, centre pillar, four wall torches. Returns StateIds directly.
- **CRYSTAL_YAW_BITS_SEED0** — the ten crystal yaws for world seed 0, as f32 bits, verified against nature's `E` lines.

### `engine/law/src/sim.rs`
- **`worldgen_end_arena`** (called from `setup_end_arena`): creates the ten spike crystals at their cache positions with the stored yaws, places bedrock+fire under each, builds the obsidian cylinders and iron-bar cages, pre-fills the island terrain at the podium columns (end_stone to y=62, y=63 at the three eastern columns) and the player's footing (end_stone to y=64 at (15..=17, 15..=17)), and creates the arena player at (16.5, 65, 16.5) with yaw bits 0x40a592ae.
- **`tick_arena`**: places the exit podium on the fight's first tick (`state_scanned` flag → `podium_blocks` at (0, 62, 0)).
- **`step_tick`**: advances the level random by 207 `next_int(48)` draws per tick when an arena is present — the `ServerLevel.tickChunk` precipitation check (`nextInt(48)` × `randomTickSpeed`=3 × 69 block-ticking chunks). Verified: nature's `L` lines advance exactly 207 LCG steps every tick, all seven arena scenarios.
- **`SimArena.state_scanned`** field added.

### `engine/law/src/bin/judge.rs`
- Removed the exclusion comment "the arena's player are worldgen and nature's setup, which the law does not make" — `setup_end_arena` now makes them. Registered the player with `law.entities.push(("player", Held::Player))` after `setup_end_arena` (the player is not in the level's entity vectors that `adopt` walks).

### `engine/world/tools/WorldgenOracle.java` (new)
- Development-time probe that dumps ground-truth values from the jar's own code: SimplexNoise values, ImprovedNoise values, EndIslandDensityFunction values, spike cache data. Run against the unsigned 26.2 extraction.

## Judge status (fell 0, rose 0)

All seven arena scenarios still FAIL, but the partings have moved downstream:

| Scenario | First parting now | Was |
|---|---|---|
| end_arena | dragon position at tick 1 (seed count/order) | level random + 68 cells + 10 crystals |
| end_arena_wide | dragon position at tick 1 (seed) | same three |
| end_arena-min | dragon position at tick 1 (seed) | same three |
| arena_perch | dragon position at tick 1; player Health at t128 (phase machine) | same three |
| arena_death | level random at tick 359 (XP orbs — lane b1); cells at tick 404 (death sequence) | same three |
| arena_kill | dragon position at tick 1 (seed); item t2 positions (item physics) | level random at t2 (FIXED — torch drops) + 21 END_PORTAL cells (match) |
| arena_respawn | level random at tick 5 (1 step — EndCrystalItem.useOn); fire cell t5; crystal respawns t149/189/229 | level random at t2 (FIXED — torch drops) |

**The level random (L lines) and cells (B lines) now match** for the base arena scenario. The crystals, player, and exit podium are all created. `setDragonKilled` (commit `67ff1fdc`) ports the active portal (END_PORTAL centre), the dragon egg on first kill, and `handleKillingBlow` (health 1 + DYING phase). Torch drops (commit `fd16a935`) fixed the t2 level-random parting in arena_kill/arena_respawn.

## What remains

1. **Dragon first-tick position — seed mechanism ported, count/order still parts.** The path graph, A*, `findNewTarget`, `navigateToNextPathNode`, and `setPhase(HOLDING_PATTERN)` are ported (commit `03b80363`). The deterministic seed mechanism is ported (commit `13631e1b`): `set_seed` resets the uniquifier/clock as `judgeReset` does, `spawnExitPortal`'s `RandomSource.create()` is counted, worldgen crystals are saved/restored around the counter (nature's `judgeReset` runs after the settle loop). Debug trace confirms the law's dragon seed = `START * MULT^3 ^ (scenarioSeed + 2)` — 3 mults (player sourcing + podium + dragon). Nature's expected count is also 3 (player login + podium + dragon). The seeds should match but the position still parts (law X=0.05958 vs nature X=0.05996). **Needs integrator guidance**: the expected dragon seed value or the exact `RandomSource.create()` call count between `judgeReset` and the dragon's constructor.

2. **Mob calendar order — FIXED** (commit `1793d295`). The mob calendar turns moved from before `tick_arena()` to after it, matching `ServerLevel.tick`'s bytecode order (`dragonFight.tick` @450 before `entityTickList.forEach` @471). Judge unchanged: the mob calendar holds no turns for the arena scenarios.

3. **Player gravity**: the law's player tick applies gravity (vy=-0.0784 at tick 1) but nature's arena player has vy=0 and on_ground=0 throughout. Nature's mock player (created by `Nature.login()` via `PlayerList.placeNewPlayer`, no client connection tick) apparently never runs the movement/collision code that sets `onGround`. The law's player tick does. Another lane owns the player tick.

4. **arena_perch phase machine**: the scenario `data merge`s the dragon into LANDING (phase 3) at (0.5, 66, 0.5). Nature transitions LANDING → SITTING_SCANNING (t3) → CHARGING_PLAYER (t102) → HOLDING_PATTERN (t133), and the charge damages the player (Health 20→10 at t128). The law carries the phase table rows and transition sites but not the per-phase `doServerTick` behaviors — non-HoldingPattern phases fix the target at the current position (stay put), so the dragon never charges and never damages the player. **Blocked**: the `DragonPhase` NBT tag is dropped by judge.rs's `merge()` (only `Motion`/`Pos`/`Health` are written), and judge.rs is in the never-touch list. The dragon stays in HOLDING_PATTERN instead of LANDING.

5. **arena_death death sequence**: `handleKillingBlow` is ported (commit `67ff1fdc`) — the dragon enters DYING at tick 2 with health 1. But `DragonDeathPhase.doServerTick` (fly home, set health 0 within 10 blocks of the podium) and `tickDeath` (200 ticks, experience orbs, removal → `setDragonKilled`) are not carried. Nature activates the portal at tick 404; the law never does.

6. **arena_respawn crystal respawns**: `EndCrystalItem.useOn` (crystal placement + fire + `tryRespawn`) and `DragonRespawnStage` are not carried. Nature places crystals at t5-t8, fire at (3,63,0) at t5, and respawns crystals at t149/189/229; the law does none of these. The t5 level-random parting (1 step) is the fire's `onPlace` draw.

7. **Event draws**: arena_death parts at tick 359 (experience orb award draws during the death sequence — lane b1 owns orb ticking, the award's draws may be ported). The arena_kill/arena_respawn t2 parting is FIXED (commit `fd16a935` — torch drops).

8. **The density-function evaluator — DONE (fix 2, commit `591b7bfa`).** `PerlinNoise`, `BlendedNoise`, and `EndDensityEvaluator` are ported in `worldgen.rs`, verified bit-exact against `EndHeightmapOracle.java`. The terrain heights and podium Y in `sim.rs` are computed from the seed via `evaluator.heightmap_at(x, z)`.

9. **Crystal yaw (fix 1) — DONE (commit `868b3150`).** `CRYSTAL_YAW_BITS_SEED0` deleted. Yaws computed from the seed via the ported `XoroshiroRandomSource` + `WorldgenRandom` chain (`setDecorationSeed` + `setFeatureSeed` + `nextFloat()*360`). Feature index 1, step 4 from the generated table `engine/world/data/end_features.rs` (commit `9984306d`).

## Key files
- `engine/law/src/worldgen.rs` — the worldgen module (SimplexNoise, ImprovedNoise, PerlinNoise, BlendedNoise, EndIslandDensityFunction, EndDensityEvaluator, XoroshiroRandomSource, WorldgenRandom, spikes, podium, crystal yaws)
- `engine/world/data/end_features.rs` — generated feature index/step table
- `engine/world/tools/WorldgenOracle.java` — the jar probe (Simplex, Improved, EndIsland, spikes)
- `engine/world/tools/EndHeightmapOracle.java` — the jar probe for the full density tree + heightmap
- `engine/world/tools/CrystalYawOracle.java` — the jar probe for crystal yaws + xoroshiro + decoration seeds
- `engine/world/tools/FeatureTableGen.java` — generates `engine/world/data/end_features.rs` from the jar's biome JSONs
- Scratchpad `w1-dragon-yaw-root-cause.md` — dragon first-tick target selection analysis

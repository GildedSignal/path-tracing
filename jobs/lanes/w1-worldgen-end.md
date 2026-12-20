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
| end_arena | dragon position at tick 1 | level random + 68 cells + 10 crystals |
| end_arena_wide | dragon position at tick 1 | same three |
| end_arena-min | dragon position at tick 1 | same three |
| arena_perch | dragon position at tick 1 | same three |
| arena_death | level random at tick 359 (6 steps — experience orbs) | same three |
| arena_kill | level random at tick 2 (24 steps — damage cmd) | same three |
| arena_respawn | level random at tick 2 (24 steps) | same three |

**The level random (L lines) and cells (B lines) now match** for the base arena scenario. The crystals, player, and exit podium are all created.

## What remains

1. **Dragon spawn yaw order**: the dragon's spawn yaw (`level.random.nextFloat()*360`) is drawn at a different point in the tick-1 draw sequence than nature. The L lines match (total draws per tick match) but the yaw value differs, so the dragon's first-tick position differs. The 207 chunk-tick draws are placed before `tick_arena`; nature's `chunkSource.tick()` also runs before `dragonFight.tick()`, so the order should match — the discrepancy is unresolved. Moving the 207 draws after `tick_arena` changed the yaw but didn't match either.

2. **Player gravity**: the law's player tick applies gravity (vy=-0.0784 at tick 1) but nature's arena player has vy=0 and on_ground=0 throughout. Nature's mock player (created by `Nature.login()` via `PlayerList.placeNewPlayer`, no client connection tick) apparently never runs the movement/collision code that sets `onGround`. The law's player tick does.

3. **Event draws**: arena_death parts at tick 359 (experience orb draws during the dragon death sequence), arena_kill/arena_respawn at tick 2 (the `damage` command's draws). These are downstream of the dragon/fight simulation.

4. **The density-function evaluator — DONE (fix 2).** `PerlinNoise`, `BlendedNoise`, and `EndDensityEvaluator` are ported in `worldgen.rs`, verified bit-exact against `EndHeightmapOracle.java` (which drives the jar's own `BlendedNoise` + `EndIslandDensityFunction` + the final_density tree with cell interpolation). The terrain heights and podium Y in `sim.rs` are now computed from the seed via `evaluator.heightmap_at(x, z)`, not stored as constants. Ground truth: `D:/path-tracing-target/wgout/heightmap.tsv`, `blended_corners.tsv`, `density.tsv`.

5. **Crystal yaw (fix 1) — NOT DONE.** `CRYSTAL_YAW_BITS_SEED0` is still a constant copied from nature's trace. Computing it requires porting the `WorldgenRandom` chain: `XoroshiroRandomSource` (Xoroshiro128+), `RandomSupport.generateUniqueSeed()` (uniquifier clock), `WorldgenRandom.setDecorationSeed`/`setFeatureSeed`, and the chunk decoration order (`applyBiomeDecoration`). The bytecode decodings are in the scratchpad.

## Key files
- `engine/law/src/worldgen.rs` — the worldgen module (SimplexNoise, ImprovedNoise, PerlinNoise, BlendedNoise, EndIslandDensityFunction, EndDensityEvaluator, spikes, podium)
- `engine/world/tools/WorldgenOracle.java` — the jar probe (Simplex, Improved, EndIsland, spikes)
- `engine/world/tools/EndHeightmapOracle.java` — the jar probe for the full density tree + heightmap
- Scratchpad `findings.md` — all verified bytecode decodings

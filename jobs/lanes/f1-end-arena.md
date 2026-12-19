# Lane f1-end-arena: the End arena scenarios

**Goal:** make `arena_death`, `arena_kill`, `arena_perch`, `arena_respawn`, `end_arena`, `end_arena_wide`, `end_arena-min` pass bit-exact.

**Verdict:** all seven FAIL at tick 1 with the same three partings. The law has no End island worldgen. Porting it exactly requires the full noise pipeline (SimplexNoise + PerlinNoise/BlendedNoise + EndIslandDensityFunction + NoiseRouter + NoiseBasedChunkGenerator + TheEndBiomeSource), which cannot be kept compact. Per the lane's method §3, this is written down instead of patched.

## Where each target parts (all seven identical)

```
the level's random parts at tick 1: the law took 207 LCG steps fewer than nature
cells part at tick 1: 68 cells, first (-3,62,-1) nature=minecraft:bedrock law=unchanged
end_crystal#t0@...: nature has it, the law never made it  (10 crystals)
```

1. **The 10 end crystals on the spikes** — worldgen (`EndSpikeFeature.placeSpike`), present at tick 0 in nature, never made by the law.
2. **The exit portal blocks** — the fight's first `scanState()` finds no exit portal and calls `spawnExitPortal(false)` → `EndPodiumFeature.place()`, changing 68 cells in the box at tick 1.
3. **207 missing LCG steps** on the level's random — entity UUIDs (`Mth.createInsecureUUID` = 2 `nextLong` = 4 steps each) for the 10 crystals + player + dragon, the dragon's spawn yaw, fire placement under crystals, and worldgen-entity creation draws, none of which the law makes.

## What the jar does (decoded from 26.2 bytecode)

### Spike positions — `EndSpikeFeature$SpikeCacheLoader.load`

```
cacheKey = RandomSource.createThreadLocalInstance(worldSeed).nextLong() & 65535
shuffled = Util.toShuffledList(IntStream.range(0, 10), RandomSource.createThreadLocalInstance(cacheKey))
for i in 0..10:
    angle  = 2.0 * (-PI + 0.3141592653589793 * i)       // PI/10 step
    x      = Mth.floor(42.0 * Math.cos(angle))
    z      = Mth.floor(42.0 * Math.sin(angle))           // sin(-PI) = -1.2e-16 → floor gives -1, not 0
    n      = shuffled[i]
    radius = 2 + n / 3                                    // integer division
    height = 76 + n * 3
    guarded = (n == 1 || n == 2)                          // iron bars cage
```

World seed is 0 (`GameTestServer.create(..., 0)` in `Nature.java`). For seed 0 the shuffled order is `[6,5,1,7,3,9,0,2,4,8]`, giving the 10 crystal positions seen in the trace: `(42.5,95,0.5)`, `(33.5,92,24.5)`, `(12.5,80,39.5)`, `(-12.5,98,39.5)`, `(-33.5,86,24.5)`, `(-41.5,104,-0.5)`, `(-33.5,77,-24.5)`, `(-12.5,83,-39.5)`, `(12.5,89,-39.5)`, `(33.5,101,-24.5)`.

### Crystal placement — `EndSpikeFeature.placeSpike` (all 10 spikes, guarded or not)

```
crystal = EntityTypes.END_CRYSTAL.create(level, STRUCTURE)   // UUID: 2 nextLong from level.random
crystal.setBeamTarget(config.getCrystalBeamTarget())
crystal.snapTo(centerX + 0.5, height + 1, centerZ + 0.5, worldgenRandom.nextFloat() * 360.0f, 0.0f)
level.addFreshEntity(crystal)
setBlock(crystal.blockPosition().below(), BEDROCK)
setBlock(crystal.blockPosition(), FireBlock.getState(level, pos))
```

Guarded spikes (n=1,2) additionally get a 5×5×4 iron bars cage around the crystal.

### Exit portal — `EnderDragonFight.spawnExitPortal(false)` → `EndPodiumFeature.place()`

```
exitPortalLocation = level.getHeightmapPos(MOTION_BLOCKING_NO_LEAVES, origin).below()
while (blockAt(exitPortalLocation).is(BEDROCK) && exitPortalLocation.y > 63) exitPortalLocation = below()
exitPortalLocation = exitPortalLocation.atY(max(level.getMinY() + 1, exitPortalLocation.y))
EndPodiumFeature(active=false).place(at exitPortalLocation)
```

`EndPodiumFeature.place(origin)` iterates `betweenClosed(origin-(4,1,4), origin+(4,32,4))`:

```
for each pos:
    in2_5 = pos.closerThan(origin, 2.5)    // 3D distSqr < 6.25
    if (!in2_5 && !pos.closerThan(origin, 3.5)) continue   // distSqr < 12.25
    if (pos.y < origin.y):
        if (in2_5) setBlock(pos, BEDROCK)
        else       setBlock(pos, END_STONE)               // active: dropPreviousAndSetBlock
    else if (pos.y > origin.y):
        setBlock(pos, AIR)                                  // active: dropPreviousAndSetBlock
    else:  // pos.y == origin.y
        if (!in2_5) setBlock(pos, BEDROCK)
        else        setBlock(pos, AIR)                     // inactive portal; active: END_PORTAL
for i in 0..4: setBlock(origin.above(i), BEDROCK)          // centre pillar
for dir in HORIZONTAL:                                      // 4 wall torches
    setBlock(origin.above(2).relative(dir), WALL_TORCH[FACING=dir])
```

For seed 0 the heightmap at (0,0) puts `exitPortalLocation` at y=62, producing the trace's blocks: y=61 bedrock in a 5×5-minus-corners (21 cells, distSqr<6.25 at dy=-1), y=62 bedrock ring (16 cells at distSqr 8..10) + air centre (20 cells) + pillar base, y=63..65 pillar, y=64 four wall torches.

### The fight's first tick — `EnderDragonFight.tick` → `scanState` → `findOrCreateDragon`

```
tick():
    ticksSinceLastPlayerScan++; if >= 20 { updatePlayers(); reset }   // starts at 21 → scans on tick 1
    if bossEvent.getPlayers().isEmpty(): removeTicket; return
    addTicket(DRAGON, ChunkPos(0,0), 9)
    if (!isArenaLoaded()) return
    if (needsStateScanning) { scanState(); needsStateScanning = false }
    if (!dragonKilled):
        if (dragonUUID == null || ++ticksSinceDragonSeen >= 1200) { findOrCreateDragon(); ticksSinceDragonSeen = 0 }
        if (++ticksSinceCrystalsScanned >= 100) { updateCrystalCount(); reset }

scanState():
    hasActive = hasActiveExitPortal()       // scans chunks -8..8 for TheEndPortalBlockEntity
    if (!hasActive && findExitPortal() == null) spawnExitPortal(false)
    dragons = level.getDragons()
    if (dragons.isEmpty()) dragonKilled = true
    else { dragonUUID = dragons[0].getUUID(); dragonKilled = false }

findOrCreateDragon() → createNewDragon():
    dragon = new EnderDragon(EntityTypes.ENDER_DRAGON, level)   // UUID: 2 nextLong from level.random
    dragon.snapTo(origin.x, origin.y + 128, origin.z, level.random.nextFloat() * 360.0f, 0.0f)
    dragon.getPhaseManager().setPhase(HOLDING_PATTERN)
    level.addFreshEntity(dragon)
    dragonUUID = dragon.getUUID()
```

### The island terrain — `DensityFunctions$EndIslandDensityFunction`

```
constructor(seed): LegacyRandomSource(seed).consumeCount(17292); islandNoise = new SimplexNoise(random)

getHeightValue(noise, x, z):           // x = blockX/8, z = blockZ/8 (integer division)
    i = x/2; j = z/2; k = x%2; l = z%2
    f = clamp(100.0f - sqrt(x*x + z*z) * 8.0f, -100.0f, 80.0f)
    for m in -12..12, n in -12..12:
        px = i+m; pz = j+n
        if (px*px + pz*pz > 4096) continue
        if (noise.getValue(px, pz) < -0.8999999761581421):
            g = (abs(px)*3439.0f + abs(pz)*147.0f) % 13.0f + 9.0f
            h = k - m*2; i2 = l - n*2
            f = max(f, clamp(100.0f - sqrt(h*h + i2*i2) * g, -100.0f, 80.0f))
    return f

compute(ctx) = (getHeightValue(noise, ctx.blockX()/8, ctx.blockZ()/8) - 8.0) / 128.0
```

The End's final density is `endIslands(seed) + base_3d_noise_end` where `base_3d_noise_end` is a `BlendedNoise.createUnseeded(0.25, ...)` (Perlin-based). The chunk generator samples this on a 4×4×4 cell grid, trilinearly interpolates, and fills end_stone where density > 0.

## Why this is not ported

The chain from `compute()` to the blocks in the trace requires, bit-exactly:

| component | bytecode lines | notes |
|---|---|---|
| `SimplexNoise` | 979 | permutation table from `LegacyRandomSource`, 2D + 3D gradient noise |
| `PerlinNoise` (inside `BlendedNoise`) | ~1500 | improved Perlin with perlin origin offsets |
| `BlendedNoise` | ~200 | wraps two Perlin octaves |
| `EndIslandDensityFunction` | ~250 | decoded above |
| `NoiseRouter` composition | ~800 | `NoiseRouterData.bootstrap` wires dozens of density functions |
| `NoiseBasedChunkGenerator` | ~2000 | cell grid sampling, interpolation, aquifer, block placement |
| `TheEndBiomeSource` | ~300 | biome per cell, affects surface blocks |
| `EndSpikeFeature` | ~400 | decoded above; needs the heightmap to place spike terrain |
| `EndPodiumFeature` | ~250 | decoded above; needs the heightmap for `exitPortalLocation` |

Roughly 5,000+ lines of Rust. The lane's method §3 says: a fix that is a patch (hardcoded crystal positions, a frozen heightmap, a scenario-keyed branch) is not written. The exact port is not compact. The gap is named here for Julien to decide.

## What a port would need, in order

1. `SimplexNoise` + `LegacyRandomSource` (the law has `JavaRandom`) → `EndIslandDensityFunction.getHeightValue`
2. `PerlinNoise` + `BlendedNoise` → `base_3d_noise_end`
3. The End's noise router: `final = endIslands + base_3d_noise_end`, sampled per-cell and interpolated by `NoiseBasedChunkGenerator`
4. The heightmap (`MOTION_BLOCKING_NO_LEAVES`) over the arena's 17 chunks
5. `EndSpikeFeature.getSpikesForLevel` + `placeSpike` (crystals, iron bars, bedrock+fire under each)
6. `EndPodiumFeature.place` (the exit portal, inactive then active)
7. `EnderDragonFight.tick`/`scanState`/`createNewDragon`/`setDragonKilled`/`tryRespawn`/`respawnDragon` wired into `SimWorld::tick_arena`
8. The dragon's phase graph (`dragon.rs` `TRANSITIONS`) evaluated per tick — the table exists, the tick does not evaluate it yet
9. `DragonRespawnStage` (START → PREPARING → SUMMONING_PILLARS → SUMMONING_DRAGON → END) for `arena_respawn`
10. The death sequence (`DragonDeathPhase`, `tickDeath`, the egg, the gateway) for `arena_death`/`arena_kill`

Items 5–10 are compact (the algorithms are decoded above and in `dragon.rs`). Items 1–4 are the wall.

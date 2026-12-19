# k1-chunk-tick: the jar's chunk tick — results and remaining seams

Lane goal: give the law the jar's chunk tick exactly — the set of ticking
chunks, their per-tick shuffle, thunder and precipitation checks, and random
ticks for every section — so growth, snow/ice, weather and every random-tick
block run as in 26.2.

## Bought

`engine/law/src/sim.rs` ports `ServerChunkCache.tick` → `tickChunks` whole,
 wired into `step_tick` between the fluid ticks and the block events (the
jar's position in `ServerLevel.tick`), one mechanism for every dimension:

- **Tickets and levels.** `add_chunk_ticket` holds chunk → least ticket
  level; a chunk's simulation level is the min over tickets of
  `level + Chebyshev distance` (`ChunkTracker`'s eight-neighbour +1 walk).
  Nature's setup tickets all land at 31: FORCED
  (`ChunkMap.FORCED_TICKET_LEVEL` = `byStatus(ENTITY_TICKING)`) and
  PLAYER_SIMULATION with radius 2 (`byStatus(FULL)` 33 − 2), plus the
  player's own ticket at `getPlayerTicketLevel()` = max(0, 31 −
  simulationDistance) — the harness never sets the simulation distance, so
  31.
- **The spawning set.** Candidates are the chunks within Chebyshev 8 of a
  registered player's chunk (`naturalSpawnChunkCounter`, source level 0,
  kept ≤ 8); kept when the chunk holds a ticking chunk (simulation level
  ≤ 32 — `ChunkHolder.getTickingChunk` promotes at BLOCK_TICKING) and stands
  within 128 blocks of a player's *current* position
  (`anyPlayerCloseEnoughForSpawningInternal`: chunk centre `chunk*16+8`,
  x/z only, `< 16384`). `Util.shuffle` then draws `nextInt(i)` for
  i = len down to 2 on the level's random, every tick, even with
  `spawn_mobs` false.
- **Registration.** `place_player` registers the chunk the body is
  constructed in and adds its ticket; `snap_player` moves the body and the
  disk position without re-registering (only `ServerChunkCache.move`
  re-registers, and the harness's connection never calls it).
- **`tickChunk`**: the precipitation loop draws `nextInt(48)` once per
  `randomTickSpeed` (the gamerule is the bound — weather.rs's old "16
  tries" constant was wrong and is removed); then, when speed > 0, every
  randomly-ticking section (counted on each write in
  `update_hook_tracking`, so a section with none costs nothing) takes
  `randomTickSpeed` positions from `getBlockRandomPos` — the level's own
  `randValue` int LCG (`randValue*3 + 1013904223`), not `random` — and
  dispatches `randomTick` on the level's random.
- **`tickThunder`**: gated on `raining && thundering` (fields, default
  false — no judged scenario rains), then `nextInt(100000)`.
- **Random-tick dispatch wired**: budding amethyst (`nextInt(5)` gate, then
  `nextInt(6)` direction, `block_hooks::budding_growth`), nylium (no
  draws), redstone ore lit-only (no draws), farmland
  (`entity_contact::farmland_random_tick`), copper (`growth::weathered`).

`engine/law/src/bin/judge.rs` mirrors nature's setup: the boot gamerules
(`random_tick_speed 0`, `spawn_mobs false`), the tickets (the pool's region
rectangle unioned over the batch in `--batch` mode, as `Nature.Pool` unions
it; a non-pooled scenario's own rectangle from the trace's S-header origin;
the arena's [-9..9]²), the player login at the origin followed by the op's
`snapTo`, and the arena player's registration.

Judge: **fell 0, rose 0, PASS 541 unchanged**. The level-random partings of
`end_arena`, `end_arena_wide`, `arena_perch`, `end_arena-min` and
`player_zombie_two_hits` are gone entirely (the shuffle aligns every tick,
verified step-by-step against the traces: arena 207/tick, region-0 48/tick,
arena_respawn's disk move 208→198 at its tick-3 player op aligns exactly).
`arena_kill`/`arena_respawn` now part first at tick 2 on the `cmd kill`
dragon-death feature draws (24 steps) and `arena_death` at tick 359 on the
dragon-death draws (6 steps) — other lanes' mechanisms, not the shuffle.
Release tests: 814 passed, 0 failed.

## What is left (seams, all named in the code)

1. **NaturalSpawner.spawnForChunk and tickCustomSpawners** — `spawn_mobs`
   is false in every judged scenario, so the categories list is `List.of()`
   and `tickSpawningChunk` returns before spawning. The shuffle and thunder
   still run, as the jar runs them.
2. **The thunder strike body** (findLightningTargetAround, isRainingAt, the
   skeleton-trap roll, the LightningBolt/SkeletonHorse bodies) — the gate
   and the `nextInt(100000)` draw are ported; the bodies are the entity
   walk's lane. No judged scenario rains (`advance_weather false`).
3. **The precipitation body** (heightmap, biome shouldFreeze/shouldSnow,
   cauldron fill) — the `nextInt(48)` loop is ported exactly; the body reads
   biome and sky the law does not map. Unreachable at speed 0.
4. **The light-reading random-tick rows** (growth.rs crops, cane, cactus,
   kelp, cocoa, saplings, berry, bamboo, vine, turtle egg, ice/snow melt):
   listed in `random_tick_kind` so sections count them, but
   `random_tick_block` refuses by name — they need a `Brightness` (light
   plane) over `SimWorld`, a follow-up lane. Unreachable at speed 0.
5. **`random_tick_kind`'s table** lists the rows the law ports; the jar's
   full `isRandomlyTicking` set is larger (leaves, …). Unjudged — no
   scenario runs random ticks.
6. **Iteration order** inside the chunk tick is sorted, not fastutil hash
   order; only draw interleaving when raining or speed > 0 would feel it.
7. **`randValue`** is seeded from the scenario seed (nature seeds it from
   netty's ThreadLocalRandom — a seed no run repeats, which is why the
   harness runs speed 0).
8. **The arena player** is registered without a body (the island is
   worldgen the law does not make); its top is the law's own column read.
   A second login with the same UUID replaces the first in nature; the law
   keeps both registrations and moves all positions on snap — equivalent
   here because every login constructs at the origin chunk (verified:
   arena_respawn's n drops 208→198 at the tick-3 op, exactly as traced).

## Notes for the next lane

- The wheel/certificate can later skip a section's position draws by
  jumping the `randValue` LCG (mul 3, add 1013904223 — its own jump struct,
  not `LcgJump`'s 48-bit one); the level-random draws (`nextInt(48)` per
  speed, shuffle, thunder) are already counted exactly.
- `weather.rs`'s `Sky` rows (effect_at, precipitation_at, cauldron fills,
  lightning_strikes) are the pieces seam 2/3 would wire.

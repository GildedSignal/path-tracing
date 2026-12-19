# Lane n1-corpus — findings

Scope: new scenarios under `oracles/nature/scenarios/n1/` for mechanics no scenario covered.
Judge runs only — no law, harness, engine, or `verdicts.txt` edits in this lane. 25 scenarios
kept (3 PASS, 22 FAIL), 3 REFUSED deleted, 5 deleted earlier in the lane. Verdicts from
`bash oracles/nature/judge.sh n1/` (judged: PASS 3 FAIL 22; rose 3, fell 0).

## Scenarios and verdicts

| scenario | mechanic | verdict | first parting |
|---|---|---|---|
| honey_land_stick.txt | honey_block | PASS | — (law models honey `fallOn` 0.2×) |
| honey_edge_slide.txt | honey_block | FAIL | L parts t14; boat vy nature -0.1274 (slide) vs law -0.56 (free fall) — honey slide unwired for non-player bodies |
| powder_snow_player_freeze.txt | powder_snow | PASS | — (law models player freeze) |
| powder_snow_sink.txt | powder_snow | FAIL | cow y parts t11 (4.7824 vs 4.8216) — sink divergence |
| berry_bush_hurt.txt | sweet_berry_bush | FAIL | cow random parts t1 (law 2 steps fewer); contact damage unwired |
| berry_bush_pick.txt | sweet_berry_bush | FAIL | L parts t5; bush age=1 and two items nature-only — pick unwired |
| scaffolding_column_fall.txt | scaffolding | FAIL | cells part t1 (placement tick unscheduled); law spawns falling_block where nature drops scaffolding items |
| scaffolding_distance_relax.txt | scaffolding | FAIL | cells part t1: nature relaxes (9,2,8)→distance=1,bottom=true and (10,2,8)→distance=2, law unchanged |
| fishing_cast_reel.txt | fishing | FAIL | L parts t2; fishing_bobber nature-only — rod use unwired |
| fishing_hook_cow.txt | fishing | FAIL | L parts t2; cow z pulled 10.5→9.9 at t50 (reel); bobber nature-only |
| horse_cow_passenger.txt | mounts | FAIL | passenger cow nature-only; horse random parts t1 (35 steps — finalizeSpawn); `cmd summon` Passengers unwired |
| strider_lava_walk.txt | mounts | FAIL | strider random parts t1 (law 6 steps fewer) |
| xp_orb_player_kill.txt | experience orbs | FAIL | L parts t25; experience_orb and item drops nature-only — orb spawn/follow/pickup unwired |
| natural_despawn_far.txt | natural spawning | PASS | — (law models >128 hard despawn; spawning itself is off: harness `spawn_mobs false`) |
| wind_charge_throw.txt | wind charge / mace | FAIL | L parts t2; wind_charge projectile nature-only — charge use unwired |
| mace_attack_cow.txt | wind charge / mace | FAIL | cow x knockback at t25 (30729.9 vs 30729.5) — mace item bonus in attack unwired |
| growth_wheat_bonemeal.txt | growth rows | FAIL | L parts t5; wheat age=4 nature-only — bonemeal use_on unwired |
| growth_bamboo_bonemeal.txt | growth rows | FAIL | L parts t5; new bamboo cell nature-only |
| growth_berry_bonemeal.txt | growth rows | FAIL | cells part t5: bush age=2 nature-only |
| growth_cocoa_bonemeal.txt | growth rows | FAIL | cells part t5: cocoa age=1 nature-only |
| chiseled_bookshelf_book.txt | bookshelf | FAIL | cells part t5: slot_4_occupied=true nature, law unchanged — chiseled bookshelf use unwired |
| tnt_fuse_blast.txt | TNT | FAIL | cow vx parts t80 (blast knockback 0.578 vs 0); item velocities part |
| tnt_redstone_prime.txt | TNT | FAIL | L parts t5; tnt→air at t5 in nature (redstone priming unwired), tnt body nature-only |
| rain_puts_out_fire.txt | weather | FAIL | L parts t37: law took 1 step fewer — the fire's `rain_puts_out` draw (law's RAINING is const false) |
| thunder_start_fire.txt | weather | FAIL | L parts t1: law took 48 steps fewer — the spawn-chunk shuffle (below); its comment says so |

## Missing ops and law rows (refused or unreachable mechanics)

- **`interact <n> [main\|off]` op** — needs `ServerboundInteractPacket(INTERACT)` →
  `Player.interactOn` → `Mob.interact` / `LeadItem` / saddle / barter. Without it: leash/lead
  (`lead_fence_knot.txt` deleted — `LeadItem.useOn` on a fence only re-ties mobs already
  leashed to the player), riding mounts, and piglin bartering (no scenario written).
- **Law body rows** `lightning_bolt`, `experience_orb` — `summon` REFUSED:
  - `lightning_summon.txt` — REFUSED `summon lightning_bolt: no law body`
  - `xp_orb_summon.txt` — REFUSED `summon experience_orb: no law body`
- **Law effect row** `mining_fatigue` — `mining_fatigue_effect.txt` — REFUSED
  `cmd effect give: minecraft:mining_fatigue is no row of the law's effect book`
- **Container/menu read surface**: anvil/grindstone use opens a menu no B/E/N/L line reads
  (`anvil_use_menu.txt`, `grindstone_use_menu.txt` deleted). Plain bookshelf enchanting power
  is menu-side too.
- **Firework/elytra**: `FireworkRocketItem.use` in 26.2 spawns a rocket only when the player is
  fall-flying; the harness player never fall-flies (`firework_rocket_use.txt` deleted).
- **Random-tick growth**: harness `random_tick_speed 0`; sugar cane and cactus are not
  `BonemealableBlock` in 26.2 (`growth_sugar_cane_bonemeal.txt` replaced by
  `growth_cocoa_bonemeal.txt`).

## Harness and jar facts learned (for future lanes)

- **Region = `floorMod(javaHash(fileName), 16)`** (Nature.java:423); region 0 = the world
  spawn. Near the spawn, with a player within ~128 blocks, the server keeps **49 spawning
  chunks**: `ServerChunkCache.tickChunks` shuffles them with `level.random` EVERY tick
  (`Util.shuffle`, Fisher-Yates from the end = 48 draws/tick, weather-independent) and, under
  thunder, each of the ~25 in entity-ticking range draws the lightning roll `nextInt(100000)`
  (`ServerLevel.tickThunder`). The law models neither — `player_zombie_two_hits.txt` (region 0,
  has a player) already FAILs on the shuffle at t1 in the checked-in baseline;
  `thunder_start_fire.txt` hashes to region 0 and parts there too. Only region-0 scenarios
  with a player near the origin draw the shuffle; the lightning rolls exist only there too.
- **Weather (26.2 bytecode)**: `/weather` sets the WeatherData flags at once; `rainLevel` /
  `thunderLevel` ramp LINEARLY 0.01/tick in `advanceWeatherCycle`, which runs even with
  `advance_weather false` (that gamerule only gates the timer draws). `isRaining()` =
  rainLevel > 0.2; `isThundering()` = thunderLevel × rainLevel > 0.9 (the product). Rain
  itself draws nothing from `level.random`.
- **Weather persists across scenarios in a batch JVM** (nothing in Nature.java resets it) and
  nature.sh's cache key is the scenario text only — a weather scenario must clear early enough
  for the levels to ramp back under their thresholds before it ends (rain: 81 ticks from 1.0
  to below 0.2), or it leaks sky into the next scenario and poisons the shared cache.
  `rain_puts_out_fire` now clears at t45 and ends at t90 (level back to 0);
  `thunder_start_fire` clears at t105 and ends at t190. Alone-vs-batch diffs of every
  post-rain scenario showed leftover rain (below thunder) has no mechanical effect on them;
  only thunder's own roll window shifted with leaked rain (the product threshold), which is
  why its clear moved earlier too.
- **The harness player is one persistent ServerPlayer per JVM** (constructed at login): its
  recipe book and its random carry across scenarios, so traces of player-random-sensitive
  scenarios (`wind_charge_throw`, `xp_orb_player_kill`) depend on batch composition, and
  recipe-unlock ORDER varies run to run (hash order). `recipeBook.*` paths are unjudged, so
  verdicts are unaffected — noted because nature.sh's "pure function of its text" claim does
  not hold for them. Their cached traces come from this lane's judge batch.
- Seeds must fit int64 (Java `Long.parseLong`); `NATURE_WORK` must be Windows-style; run.sh
  sends java stderr to `$NATURE_WORK/server.log`; `NATURE_DEBUG=1` gives dbg lines there.
- `attack n` targets adoption order (R lines) — the `player` op must precede `summon` for the
  player to be body 0.

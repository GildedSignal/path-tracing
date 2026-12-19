# Lane f5-player — findings for the targets not ported

Bought and committed this lane: `player_pearl_throw` (d9a496f9) and `cmd_summon_mob` (see git log).
The three remaining targets each need a large missing system; per the lane method they are written
here instead of patched. Everything below was read off the 26.2 jar (`javap -c -p`) or measured with
probe scenarios run through `oracles/nature/nature.sh` (batch-of-1 runs; the cache key is the scenario
text hash, so a comment line forces a fresh run).

## player_zombie_two_hits — three missing systems

Verdict partings (judge, at the cmd_summon_mob commit):

1. **The level's random parts at tick 1 and every tick after: the law takes 48 LCG steps fewer per
   tick** (nature `da2e26633de0` vs law `a1094caec530` at t=1, the gap growing 48/tick).
   Mechanism, read off the jar: `ServerChunkCache.tickChunks(ProfilerFiller,long)` calls
   **`Util.shuffle(spawningChunks, level.getRandom())` every tick, unconditionally** — even with the
   harness's `spawn_mobs false` (the gate only empties the spawn *categories*, not the list or the
   shuffle). `Util.shuffle` is Fisher-Yates from the tail — `for (j = size; j > 1; j--)
   swap(j-1, random.nextInt(j))` — so **size−1 `nextInt` draws on the level random per tick**.
   The list is filled by `ChunkMap.collectSpawningChunks`: the DistanceManager's spawn-candidate
   chunks (`naturalSpawnChunkCounter`, a `FixedPlayerDistanceChunkTracker` with maxDistance 8 around
   registered players) that are loaded (`visibleChunkMap.get != null`), entity-ticking
   (`getTickingChunk() != null`) and within 128 blocks of a non-spectator player
   (`playerIsCloseEnoughForSpawning`: `euclideanDistanceSquared(chunk, player) < 16384`).
   Measured with probes (same seed/box/origin as the scenario, one change at a time, each its own
   batch): a **lone player snapped near the world origin draws exactly 48 steps/tick, every tick,
   from the first tick** — list size 49. The zombie, the `move` op and the `attack` op are
   irrelevant to these draws (five isolation probes all reproduce the identical L-sequence).
   A player snapped far from the origin (pearl at ox 2048, shield at 6144, walk at 18432, torch at
   8192) draws **0/tick** — list ≤ 1. `damage_in_fire` (ox 4096) draws 0 shuffle steps; its 1 step/tick
   is `BaseFireBlock.fireIgnite`'s `nextInt(1,3)` for a server player standing in fire, already
   modeled (`player.rs::base_fire_ignite_ticks`, "the caller owns the step").
   Why the list is 49 near the origin and empty elsewhere: the harness's `player` op calls `login()`
   (`PlayerList.placeNewPlayer` — which registers the player, with its ticket, at the **world
   spawn**) and then **`snapTo` moves the body without re-registering it** (no move packet, so
   `DistanceManager.addPlayer` never sees the new section). The spawn-candidate set therefore stays
   anchored at the world spawn; the list is non-empty only when the snapped body is within 128 blocks
   of those spawn-anchored candidates — i.e. only scenarios with ox=0, playing near the origin.
   A batch-of-1 rerun of the exact scenario text (one comment added to force a cache miss) reproduces
   the cached full-batch L-lines **bit for bit**, so the count is scenario-intrinsic, not pool state.
   What porting it would take: a chunk/ticket model (registration sections, ticket levels, the
   loaded+ticking set) that the law does not have — the law's world is cells in a box, not chunks.
   Hardcoding "48 draws/tick near the origin" would be a position-keyed fudge, not a mechanism, so it
   was not written.
2. **zombie x parts at t=1** (nature 9.900000005960464 vs law 9.5): the player's attack knocks the
   zombie back (+0.4 in x, vx ≈ 0.36 decaying by 0.91/tick). Needs `Player.attack` ported — damage,
   `dealDefaultKnockback`, the attack's exhaustion — which the judge's `attack` op does not reach
   today (`combat.rs` holds AttackCharge/SHIELD rows; `player.rs` has HAND_ATTACK_DAMAGE 1.0,
   ATTACK_SPEED 4.0, ENTITY_ATTACK_RANGE 3.0).
3. **player vx t=33** (nature −0.21840002862060057 vs law 0), **Health t=33** (17.0 vs 20.0),
   **foodExhaustionLevel t=6** (0.2 vs 0.1 — both attacks add 0.1 exhaustion even inside the hurt
   window), **foodTickTimer t=33** (1 vs 0): the zombie's melee counter-attack — zombie melee AI
   (`MeleeAttackGoal`/`ZombieAttackGoal`, `doHurtTarget`, knockback on the player) plus the attack
   exhaustion above.

## cmd_effect — the effect book + hurt chain + PanicGoal

Verdict: the cow's own random parts at t=1, the law 27 LCG steps fewer (nature `d7b8e3053cc3` vs law
`a5d2aa5f3b16`). The scenario op-summons the cow at t=0 and runs
`cmd effect give @e[type=minecraft:cow,limit=1] minecraft:poison 5 0` at t=1. Nature's cow is hurt
(HurtTime/Health N-lines) and panics from t=3 (E-row pos/vel/yaw judged); the 27 draws at t=1 are the
hurt chain plus the panic target search on the cow's own random. The law has no status-effect book,
no mob hurt chain reached by an effect, and no PanicGoal row (the cow row holds only the Stroll
goal). Porting needs the effect tick, the mob hurt chain and PanicGoal with its movement — a large
system, not compact. (The `active_effects[…]` paths are unjudged — the law carries no field for
them — but the draws and the panic movement are judged.)

## player_shield_arrow — the skeleton's bow AI + the shield block

Verdict partings: skeleton random at t=1 (the law takes 1 step **more**), `arrow#t28` nature-has-it
the-law-never-made (the skeleton never looses), level random at t=29 (1 step fewer — the block/hit
event), player vx at t=29 (nature −0.2183999015550527 vs law 0 — the arrow's knockback through the
shield). The scenario op-summons the skeleton, gives it a bow by `cmd item replace`, and holds
`use main` (shield) from t=1 to t=75. Porting needs `RangedBowAttackGoal` (draw/charge/loose, draws
on the skeleton's random), the arrow spawn (the law has arrow bodies), and
`LivingEntity.applyItemBlocking`/ShieldItem (the block, the shield's own damage, the reduced
knockback, and the sound that is the 1 level step at t=29). The skeleton row exists but its goal
list has no ranged attack.

## Also measured, not targets

- Villager scenarios (`villager_still`, `villager_finds_bed`, `villager_wants_the_loaf` — none has a
  player) each draw **2 level steps/tick** from the first tick: a per-villager per-tick draw on the
  level random, mechanism not identified (not the spawn shuffle — no player, so no candidates). All
  three are REFUSED anyway (no villager row in `mob::KINDS`).
- Dragon/End arena scenarios draw ~207 level steps/tick (variable 197–231): the dragon fight, each in
  its own server; all FAIL (large system).
- `damage_in_fire` PASSes: its 1 level step/tick is the fire block's ignite draw, already modeled.
- Probe method note: `nature.sh`'s cache key is the scenario text hash, so appending a comment line
  forces a fresh run; keeping the basename keeps the pool region (`hash(file name) % 16`), so a probe
  lands at the same origin as the original. Batch-of-1 runs reproduce cached full-batch traces bit
  for bit — the traces are scenario-intrinsic, as `nature.sh` claims.

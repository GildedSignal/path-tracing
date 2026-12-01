# The frontier: which families the port takes next

**Goal:** an order, not a set of prompts. When the queue has no open task, a port lane takes the first family below
whose surface nature already observes, writes its scenarios (the recipe's step 3), judges them, and seeds the queue
with what fails (`queue.sh seed`). The scenarios and nature decide what the mechanism does; the numbers in a line are
claims to test, never constants to copy.

Source: a wish list from another model (2026-12-01), ordered by what the bot needs first (the Dragon race, then
fresh-world survival and 6B6T), kept where it serves completeness and re-ordered by what the judge can see.

## What nature observes today, and what each family waits for

| surface | today | lane |
|---|---|---|
| blocks, entity motion, the randoms | yes | done |
| entity state (health, hurt time, effects, fire, air, a mob's phase, food on a player) | yes: `N` lines; unjudged paths, most first: `Age`, `fall_distance`, `Time`, `PickupDelay`, `Fire` | done |
| a player that acts (use, attack, eat, equip, block) | yes: `player` and eight verbs; the law refuses `op player` until a lane ports it | done |
| the End and the Nether as the scenario's level | yes: `dim`, and `arena` for the dragon fight (one fresh world each) | done |
| 26.3 beside 26.2 | yes: `delta.sh`; the corpus parts in one scenario, `chaos/box_38` | done |

## Order

| # | family | needs | wish-list item |
|---|---|---|---|
| b1 | builds the queue returned: the item entity in `SimWorld` (drops, pickup, merging, despawn); it exists and is judged, its lateral collision is next | motion | 6, and every drop |
| b2 | a mob's tick in `SimWorld`: idle AI's random draws (4 LCG steps a tick, zombie 10), then goals and navigation | motion, state | 6, and every mob after it |
| b3 | primed TNT and the minecart as bodies in `SimWorld` | motion | 2 |
| b4 | (a judge lane, after the surface lanes merge, not a port lane) the judge prints the pearl's yaw from the law, not a constant 0 (port-4); the judge plays `cmd` (summon, setblock, fill, effect, item, damage, data) as law ops; `REFUSED` names the rest | all | every family that sets state with a command |
| 0 | judge what is called ported: `explosion`, `projectiles`, `combat` (receiving side), `pearl`, `items` pickup, `fluid` with lava | motion, then state | the "already ported" list: ported is not judged |
| 1 | damage received: armor, toughness, protection, `invulnerableTime`, the higher-hit override, fire, fall, drowning | state | 4 |
| 2 | food and healing: `FoodData.tick`, exhaustion, starvation, saturation regen | state, player | 5 |
| 3 | explosions that read the dimension: bed, respawn anchor; exposure through blocks | state, dim | 2 |
| 4 | End crystal: heal beam, explosion, being destroyed | state, dim | 1 |
| 5 | Ender Dragon: parts, damage routing, phases, wing knockback, breath cloud | state, dim | 1 |
| 6 | eye of ender flight and shatter; end portal frame; the End's arrival platform | state, player, dim | 3 |
| 7 | shield, totem, consuming items (use duration, golden apples) | state, player | 4, 5 |
| 8 | Blaze, Enderman, Piglin, Ghast, Iron Golem: movement and attacks as nature shows them | state, dim | 6 |
| 9 | firework boost on elytra; placing end crystals | player | 8 |
| 10 | furnace, brewing stand, villager restock and levels | state | 9 |

The 26.2→26.3 audit (item 7) is not a family: `nature-26.3` runs the whole corpus on both jars, and every scenario whose
trace differs is the delta, found by the machine.

Later, not never: the wish list's "do not port yet" (passive mobs, Warden, Breeze, Guardians, Wither, raids, fishing)
is an order. Completeness is the goal.

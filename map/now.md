# Now

What is in flight and what comes next. Rewritten freely; history lives in git.

## The port: the whole game's causal engine, untangled

The goal is the whole game's causal engine in the law, every mechanism the bot can touch or that can reach it, untangled into **the fewest useful generators**, scheduled the ES way: a cause fires its effect, a generator carries the state between causes, and nothing is polled (`calendar::Wheel`). Completeness is the goal and the width is the work; fewer lines are a proxy, never the target, and the floor moves as the port widens. The best bot does anything: Spiral and the Dragon are the measured bars, 6B6T and his own tests the qualitative ones, emergence the aim.

Numbers are printed, never quoted: `bash scripts/yardstick.sh` prints the law's size and judged fraction, `bash scripts/port.sh` the port's coverage and the yarn (generators, kernels, silos, folds).

## The judge comes before the army

Labour is cheap and verification is the bottleneck: a lane that ports a mechanism and writes its own expected values can be wrong twice in the same direction. The witness tables mostly cannot catch that: the rows produced by running Mojang's code are a few percent; the rest are a model's reading of the bytecode (`# source: jar`) or the law's own output (`# source: derived from engine/law/src/…`), which pins our behaviour, bugs included.

**Nature** ([oracles/nature](../oracles/nature/README.md)) is the judge: the real server jar's `GameTestServer`, driven in lockstep on one thread and deterministic, plays a scenario (a build, edits and summons at ticks) and prints every traced cell change, every entity's position, velocity, yaw, ground flag and random state as raw bits, and the level's random. `judge` (`engine/law/src/bin/judge.rs`) plays the same scenario on `SimWorld` at nature's coordinates and seeds, and names where each stream first parts: a cell and its states, a body's tick and field, or a random by how many draws apart. Nature also prints each entity's state as the game serializes it (`N` lines: health, fire, air, effects, a mob's phase), a scenario may name its level (the Nether, the End, the dragon's arena) and place a player who acts (hold, select, look, move, and the hands `use`, `use_on`, `release`, `attack`, each `SimWorld`'s own entry: `use_item`, `use_item_on`, `release_use`, `attack`) — the law's body, one input a tick, its slots and food the game's to judge; a server player's position is its client's, so a scenario's player never walks and only a teleport moves it — and either jar runs: `delta.sh` lists the scenarios whose trace parts between 26.2 and 26.3. A scenario may also write a server command (`at T cmd …`): the judge plays ten verbs as the law op the jar's command performs — `setblock`, `fill`, `summon` with its tags, `kill`, `damage`, `data merge` (an entity's fields; a block entity's tags are played and judged by the game, as a state's `{…}` is), `effect give`, `item replace`, `time set` (the law's day clock: `move_to_time_marker`, `set_day_time`), `weather` — and refuses the rest by name; a summoned body is its kind's row (`mob::KINDS`) or `SimWorld`'s own summon (a cart, an arrow — a spectral arrow and a trident are `AbstractArrow`s too —, a snowball, an egg, a shulker bullet, a crystal, a primed TNT); the bodies the world makes (a drop, a falling block, a thrown pearl, a lit TNT, a spawned mob) join the trace in entity-id order, and twins born at one point take nature's seeds in that order, an `arena` scenario starts the End's fight (`setup_end_arena`), and the `E` row prints the law's own fields.

**The system the lanes run on.** The integrator builds and owns it; the lanes port with it ([recipe](../jobs/port-lane/recipe.md)).

- **Nature is paid once per scenario, ever:** `nature.sh` caches each trace by the scenario's content and the harness, shared by every lane and worktree on D:. A lane's loop is its build plus about a second of judging.
- **One command:** `judge.sh [family]` generates the corpus (`corpus.pl`, the generator) plus the hand-written `scenarios/`, fetches nature, builds the law in the lane's worktree and judges every scenario in one process.
- **A generator beside the corpus:** `worldgen.sh <seed> <n>` samples worlds from the law's own registry tables (blocks from `defaults.txt` and `states.tsv`, entities the judge plays) and judges them from a root of the run's own on D:, so nothing generated enters git; failures are grouped by `queue.sh`'s signature, shrunk, and only what survives is kept in `scenarios/found/`. Its control is `recall.sh` over the generated worlds ([worldgen lane](../jobs/port-system/lanes/worldgen.md)).
- **The ratchet:** `verdicts.txt` holds every scenario's verdict; no `PASS` may fall, and `--accept` records new passes. Only the integrator rebases it, when the judge itself sees more.
- **Verdicts that point:** a `FAIL` names the first parting; `INERT` is a scenario that proves nothing; `REFUSED` is a rule the law does not carry yet (zero on the present corpus); `NO-NATURE` is a scenario nature itself could not play (`X` line, zero on the present corpus). A state path the law does not model is counted as unjudged, never failed: that count is the next surface to port.
- **The bridge:** a pool of sixteen regions makes nature cheap per scenario; `shrink.sh` cuts a failing world to its smallest; `queue.sh` groups failures by the defect they name and hands them out one claim each; law mutants (`recall.sh`) measure what the bridge finds; `worldgen` samples worlds the hand corpus never wrote.
- **The lanes:** headless Mistral 5 Flash runs through Vibe (`jobs/port-system/launch.sh`), each in its own worktree, surviving provider faults; `integrate.sh` lands a lane on `port/judge` only through the ratchet and the law's tests. When the queue is empty a lane takes the next family in [the frontier](../jobs/port-system/frontier.md): the bot's needs (the Dragon race, then survival and 6B6T), ordered by what nature observes.

## The order

1. **The folds:** `fluid`, `wire` and `light` are rows of `basis/closure.rs`; the free bodies (`boat`, `minecart` with `rail_wire.rs` reduced, `item`, `tnt`, `fishing_bobber`, `eye_of_ender`) are rows of `basis/body.rs`; `evoker_fangs`, `area_effect_cloud`, `weather` and `water_breathing` are rows of `basis/clock.rs`. Ten silos remain (`scheduled-tick`, `random-tick`, `firework_rocket`, `lightning_bolt`, `leash_knot`, `player`, the three portals, `TridentItem`), along with finishing [fold-random](../jobs/fold-random/prompt.md)'s schedule/idle-jump fold (`consumeCount`). A merge that grows the law outside the judge requires a declared `LAW_BUDGET`.
2. **The army** after the folds, by the census, on the rows they leave.
3. **The judge keeps widening** as lanes need it: what the hands start and the law makes but parts on (a thrown pearl's launch, a skeleton's arrow, the blast a TNT or a Nether bed sets off), and mob AI in the law runner; the arena's island, spikes and player, which are worldgen the law does not make; the state a command writes the law has no field for (a mob's effects, equipment, the sky; the player's effect book is the law's); scheduled ticks and block events in the trace; the derived and transcribed tables judged against nature.

The pathfinding algorithm is being rethought in parallel; the law serves any planner.

## Derived component state (ES rule)

| Component | Derived state | Scope |
|---|---|---|
| Player motion, collision, `16³` `StateId` spine, `WorldDelta` | `Flying` | bit-exact against the recorder; flown |
| `solve`, `Word`/`WordStore`, `TopoField`, `NoRegen` `certify` | `Flying` | 17/17 bare-legs tracks, `generalize` green |
| Kit edges in field (`kit.rs`, `kit_wire.rs`, `ResidentRunner`) | `Flying` live | 11/11 `track run` restored |
| Nature and `judge` | `Sketch` | deterministic (a counter, not the clock, seeds the jar's unseeded sources); the corpus by family, verdicts in [findings](../jobs/port-judge/findings.md) |
| The random (`math::JavaRandom`, the jar's `LegacyRandomSource`) | `Flying` offline | every draw the jar offers, bit for bit against the jar's own rows, `consumeCount` as an O(log k) jump; `SimWorld` holds the level's random and each body's, drawn only where the jar draws; seeds are inputs (nature prints them); a living body's AI is its kind's goals over its own random, one selector (`Mob`'s) for every kind: the world's mobs run their `Row`'s slots, nature's bodies their `mob::Schedule` (cow, pig, zombie, skeleton), and its draws a tick depend on their values (the ambient sound's gate), so idle is a walk, not a jump; the calendar's mob column draws only on its turns, which the jar does not |
| `calendar::Wheel` and `SimWorld` (cells, fluid, mobs in one wheel) | `Flying` offline | zero wake-ups over 100,000 undisturbed ticks |
| The world's laws (fluids, fire, growth, containers, redstone, sensors, portals, rails, boats, mounts, items, pearls, weather, light, mining, placing, explosions) | `Sketch` to `Flying` per file | jar rows per table (`SupportType.CENTER`, `BedBlock.updateShape`, `ServerExplosion` rays + resistance + `StackCollector`, `BrushableBlock`, `Conduit`, `ShulkerBox` lid, thrown snowball/egg/trident); End/Nether chunk ticks (`arena`, `nether_bed_use`) and `furnace` fuel/recipes wait |
| The block loot tables (`engine/world/tools/loot.pl` → `loot.tsv`, `items::cell_loot`) | `Sketch` | a destroy pays one `popResource` per stack, six LCG steps each from the level's random; the table's own draws are its `random_sequence`, not the level's, so the item is `Item.id` (unjudged); the rows whose stack count moves with a draw are named, not guessed |
| Server-owned outcomes (health, food, breaking, freeze, breath) | `Sketch` | `core::server_tick` holds the chain |
| The player's body in `SimWorld` (`SimPlayer`: the state, the connection's input, the slots) | `Sketch` | the judge's `player` op (`dim` forwarded) and its hands; standing, look, slots, `use_on` (torch, glowstone anchor, honeycomb wax, copper bulb, brush), potion/pearl flight and bread pickup are judged; long-draw bow/crossbow spread sources, shield and zombie hits stay on the frontier |
| Mobs, spawners | `Sketch` | `mob_kinds.tsv` holds all 90 `FOLLOW_RANGE` kinds (`ModelTable --mob-kinds`) and `spawn_cycle.tsv` holds `NaturalSpawner` (`ModelTable --spawn-cycle`); cube (`slime`, `magma_cube`) and `ghast` move controls, `FleeSunGoal`, `Enderman` water roll and `ShulkerBullet` flight/hit run against nature; Brain (`villager`, `warden`), `phantom` and levitation travel wait |
| `engine/mind`, `server-mod/`, `engine/gpu`, `engine/build` | `Flying` offline | server flight pending |

## Branches and open notes

- `main` is unpushed. Gated tips waiting: `w14/portmeter`, `w15/foldpearl`, `w15/foldspec-body`, `w15/foldspec-clock` ([state](../jobs/yarn-ball/state.md)).
- `scripts/port.map.tsv` claims every row of the census (zero absent; ten silos left to fold).
- The lane reports in `jobs/yarn-ball/` are handoffs: what each measured and refused; they are archived once merged.
- **Derived state, never declared** ([work.md](work.md)): `Sketch` (branch / jar tests) → `Flying` (wired and flown on `main`) → `Load-bearing` → `Frozen`.

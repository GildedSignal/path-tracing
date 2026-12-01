# Now

What is in flight and what comes next. Rewritten freely; history lives in git.

## The port: the whole game's causal engine, untangled

The goal is the whole game's causal engine in the law, every mechanism the bot can touch or that can reach it, untangled into **the fewest useful generators**, scheduled the ES way: a cause fires its effect, a generator carries the state between causes, and nothing is polled (`calendar::Wheel`). Completeness is the goal and the width is the work; fewer lines are a proxy, never the target, and the floor moves as the port widens. The best bot does anything: Spiral and the Dragon are the measured bars, 6B6T and his own tests the qualitative ones, emergence the aim.

Numbers are printed, never quoted: `bash scripts/yardstick.sh` prints the law's size and judged fraction, `bash scripts/port.sh` the port's coverage and the yarn (generators, kernels, silos, folds).

## The judge comes before the army

Labour is cheap and verification is the bottleneck: a lane that ports a mechanism and writes its own expected values can be wrong twice in the same direction. The witness tables mostly cannot catch that: the rows produced by running Mojang's code are a few percent; the rest are a model's reading of the bytecode (`# source: jar`) or the law's own output (`# source: derived from engine/law/src/…`), which pins our behaviour, bugs included.

**Nature** ([oracles/nature](../oracles/nature/README.md)) is the judge: the real 26.2 `GameTestServer`, driven in lockstep on one thread, plays a scenario (a build, edits and summons at ticks) and prints every traced cell change and every entity's position, velocity, yaw and ground flag as raw bits. `judge` (`engine/law/src/bin/judge.rs`) plays the same scenario on `SimWorld` and names the first tick and field where each stream parts, or refuses what the law cannot express. One JVM runs many scenarios; a server tick costs about 2 ms with the scenario's chunks loaded.

The smoke scenario agrees bit for bit on water spread and a sand fall, and a cow falls bit for bit until its first AI step (tick 30): the law's living body has no AI. That is where the port stands, measured by the game.

## The order

1. **The judge, rich.** A scenario corpus by family (fluids, redstone, pistons, falling blocks, items, TNT, boats, minecarts, mobs, growth, fire, portals), each with its extremes and seeded chaos, run against the law; nature's seeds pinned so random mechanics compare bit for bit; the derived and transcribed tables judged against nature.
2. **The scheduler**, from ES's calendar and principles (ES is unfinished; the port finishes the part it needs): every mechanism a cause with `(tick, id, kind)` and its invalidation set; wake-ups counted against Mojang's per-tick scans.
3. **The generators, checked.** The few generators are read for better math: the contraction and its closed forms, the event algebra, what a billion resident bodies need from them.
4. **One fold by hand**, the `advance` signature that six bodies spell out (`gravity → sweep → settle → drag`), judged by nature before and after.
5. **The lane recipe on three lanes**, serially, judged: census row → scenarios → nature → port onto the generators or a named silo → zero partings. The army goes out only if two of three pass unaided.
6. **The army**, by the census, what the bot meets first first; merges gated by the judge; a fold sweep by the strongest model every twenty silos.

The pathfinding algorithm is being rethought in parallel; the law serves any planner.

## Derived component state (ES rule)

| Component | Derived state | Scope |
|---|---|---|
| Player motion, collision, `16³` `StateId` spine, `WorldDelta` | `Flying` | bit-exact against the recorder; flown |
| `solve`, `Word`/`WordStore`, `TopoField`, `NoRegen` `certify` | `Flying` | 17/17 bare-legs tracks, `generalize` green |
| Kit edges in field (`kit.rs`, `kit_wire.rs`, `ResidentRunner`) | `Flying` live | 11/11 `track run` restored |
| Nature and `judge` | `Sketch` | deterministic (a counter, not the clock, seeds the jar's unseeded sources); the corpus by family, verdicts in [findings](../jobs/port-judge/findings.md) |
| The random (`math::JavaRandom`, the jar's `LegacyRandomSource`) | `Flying` offline | every draw the jar offers, bit for bit against the jar's own rows, `consumeCount` as an O(log k) jump; `SimWorld` holds the level's random and each body's, drawn only where the jar draws; seeds are inputs (nature prints them); the mob's draws are still records |
| `calendar::Wheel` and `SimWorld` (cells, fluid, mobs in one wheel) | `Flying` offline | zero wake-ups over 100,000 undisturbed ticks |
| The world's laws (fluids, fire, growth, containers, redstone, sensors, portals, rails, boats, mounts, items, pearls, weather, light, mining, placing, explosions) | `Sketch` to `Flying` per file | jar rows per table; nature judges them next |
| Server-owned outcomes (health, food, breaking, freeze, breath) | `Sketch` | `core::server_tick` holds the chain |
| Mobs, spawners | `Sketch` | 86 kind rows; no AI in `SimWorld`'s living body |
| `engine/mind`, `server-mod/`, `engine/gpu`, `engine/build` | `Flying` offline | server flight pending |

## Branches and open notes

- `port/judge` carries the yarn-ball composition (`vibe/untangle-yarn-duplicates`) and the judge; `main` is unpushed. Gated tips waiting: `w14/portmeter`, `w15/foldpearl`, `w15/foldspec-body`, `w15/foldspec-clock` ([state](../jobs/yarn-ball/state.md)).
- The lane reports in `jobs/yarn-ball/` are handoffs: what each measured and refused; they are archived once merged.
- **Derived state, never declared** ([work.md](work.md)): `Sketch` (branch / jar tests) → `Flying` (wired and flown on `main`) → `Load-bearing` → `Frozen`.

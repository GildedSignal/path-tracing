# Nature: the server judges the law

`judge.sh [family]` is the one command (nature cached, the law built, every scenario judged, the ratchet
against `verdicts.txt`); `nature.sh` caches traces by content; `run.sh <scenario>... > trace` plays scenarios on the real 26.2 server (`GameTestServer`, flat world,
seed 0), driven in lockstep on one thread: `MinecraftServer.tickServer` is called directly, then the
task queue and the chunk source are pumped, so nothing runs between two reads. Many scenarios run in
one JVM, each in its own region. `judge <scenario> <trace>` (`engine/law/src/bin/judge.rs`) plays the
same scenario on `law::sim::SimWorld` and names the first tick and field each stream parts at.

A scenario is text, one op per line (`#` comments):

| Line | Means |
|---|---|
| `box x0 y0 z0 x1 y1 z1` | the traced cells (local coordinates) |
| `ticks N`, `seed S` | ticks run after tick 0; the level's and each summoned entity's random seed |
| `set x y z state`, `fill x0 y0 z0 x1 y1 z1 state` | the build, written with flags `2\|16\|32`: no neighbour or shape updates |
| `at T set …`, `at T fill …` | an edit at tick `T`, flags `3`: what a placement does |
| `at T summon kind x y z vx vy vz [yaw]` | an entity, before tick `T`'s step |

The trace: `S name gametime ox oz`, then per tick `B t x y z state` for each traced cell that changed and
`E t n type x y z vx vy vz yaw on_ground removed random` per entity (doubles and floats as raw bits; positions
absolute, because the float grid depends on where a body is: the header `S name gametime ox oz` gives the origin
the law must play at; `random` is the body's 48-bit LCG state, `-` for another kind), `N t n path value` for the
entity's own state, `L t state` for the level's random, `R t n seed` when an entity is first seen and its random
seeded, then `Z`.

## The entity's state (`N`)

Each tick, for each entity, the game's own serialization of it (`Entity.saveWithoutId`, written into a tag and
flattened to `path value` pairs) is compared with the same entity's last tick: one `N t n path value` line per
pair that changed, all of them at first sight, and `path -` when a path goes away. Paths, not fields: `Health`,
`Fire`, `Air`, `HurtTime`, `active_effects[0].id`, `Brain.*`, so a mechanism ported into the law is judged the
day it lands, for every kind, with no harness change per field. `Pos`, `Motion`, `Rotation` and `OnGround` are
left out (the `E` row carries them, as raw bits), and so is `UUID`: identity, not state.

The judge holds the law to a path only where the law reports it: a function beside where it builds the law's `E`
row says which paths the law models and their values. A modeled path that differs is a `FAIL` naming the entity,
the tick, the path and both values; a path the law does not model is counted, per path, and the verdict line
prints the counts (`unjudged: Health 40, Fire 12`) - never a silent pass. That list is the frontier's
(`jobs/port-system/frontier.md`).

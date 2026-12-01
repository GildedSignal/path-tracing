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
| `dim the_nether\|the_end` | the level every op, trace line and settle uses (default the overworld) |
| `arena` | the End's own fight at the real main island (`dim the_end`), one scenario per server |
| `set x y z state`, `fill x0 y0 z0 x1 y1 z1 state` | the build, written with flags `2\|16\|32`: no neighbour or shape updates |
| `at T set …`, `at T fill …` | an edit at tick `T`, flags `3`: what a placement does |
| `at T summon kind x y z vx vy vz [yaw]` | an entity, before tick `T`'s step |
| `at T cmd …` | a server command at tick `T`; `~x` and `~z` stand for the origin |

## The End's arena

`arena` runs the scenario at the real main island, origin `0 0`, with the level's `EnderDragonFight` made
fresh the way the jar makes a fresh world's: `EnderDragonFight.createDefault()`, then `init(level, seed, 0 0)`
— the gateways shuffled from the scenario's `seed`, the boss bar's id drawn from the level's random, which
the scenario seeds just before. The fight ticks only while a player stands within 192 blocks of its origin,
so `arena` stands a mock `ServerPlayer` on the island the way the game-test framework makes its own
(`ServerPlayer` over an `EmbeddedChannel`, placed by `PlayerList.placeNewPlayer`, then stood on the
heightmap). Nature settles the arena's own 17 chunks before tick 0, so the island and the spikes' crystals
exist when the trace starts; the fight then finds no exit portal, makes one, and spawns its dragon.

No jar path resets a fight or an island: the fight is the level's saved data, and the crystals are worldgen.
So an arena scenario runs in a server of its own, from a world of its own, one scenario per process: given a
batch, `Nature` starts one for each arena scenario and plays the rest in its own.

The End's slots start one 2048 cell out — `0 0` is the main island, about a thousand blocks across — so an
End scenario that is not `arena` never lands on the island's terrain or its crystals, and builds its box as
every other scenario does.

A crystal heals the dragon only while the dragon's health is under its max and it passes within 32 blocks:
that is health in the trace, which `surface-state` adds as `N` lines. Until then an arena trace carries the
dragon's flight, the crystals' places and the exit portal's making.

The trace: `S name gametime`, then per tick `B t x y z state` for each traced cell that changed and
`E t n type x y z vx vy vz yaw on_ground removed random` per entity (doubles and floats as raw bits; positions
absolute, because the float grid depends on where a body is: the header `S name gametime ox oz` gives the origin
the law must play at; `random` is the body's 48-bit LCG state, `-` for another kind), `L t state` for the
level's random, `R t n seed` when an entity is first seen and its random seeded, then `Z`. Nature is
deterministic: the crystals on the End's spikes are worldgen, so `arena` makes each spike's chunk on its own
thread, in the spikes' order, before the trace — a body's id, and so the order of the `E` lines, is the same
in two runs.


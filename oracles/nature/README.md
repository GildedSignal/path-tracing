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
| `player x y z [yaw pitch]` | the scenario's one server player: survival, no socket (the game-test's own mock path); a second `player` moves it |
| `hold slot item [count]` | the stack a client puts in a slot: 0-8 the hotbar, 9-35 storage, 36-39 armour, 40 the offhand |
| `select slot` | the held hotbar slot |
| `use [main\|off]`, `use_on x y z face [main\|off]` | right click, on air or on a block (the hit is the middle of that face) |
| `release` | stop using |
| `attack n` | hit the `n`th body the trace lists |
| `look yaw pitch` | turn |
| `move fwd strafe jump sneak sprint` | the player's input, held until changed: `fwd` and `strafe` -1, 0 or 1, the rest 0 or 1 |

`at T` runs before tick `T`'s step, so the op's effect is that tick's. The verbs call what each packet's
handler in `ServerGamePacketListenerImpl` reaches (`ServerPlayerGameMode.useItem` and `.useItemOn`,
`Player.attack`, `releaseUsingItem`, `setLastClientInput`, `setShiftKeyDown`, `setSprinting`,
`absSnapRotationTo`), never a shortcut. A player has no client: its game tick is the one its connection
makes (`ServerGamePacketListenerImpl.tick` → `ServerPlayer.doTick`), so nature ticks it after each step,
and the server holds its position where the scenario puts it.

The trace: `S name gametime`, then per tick `B t x y z state` for each traced cell that changed and
`E t n type x y z vx vy vz yaw on_ground removed random` per entity (doubles and floats as raw bits; positions
absolute, because the float grid depends on where a body is: the header `S name gametime ox oz` gives the origin
the law must play at; `random` is the body's 48-bit LCG state, `-` for another kind), `L t state` for the
level's random, `R t n seed` when an entity is first seen and its random seeded, then `Z`.

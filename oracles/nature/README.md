# Nature: the server judges the law

`judge.sh [family]` is the one command (nature cached, the law built, every scenario judged, the ratchet
against `verdicts.txt`); `nature.sh` caches traces by content; `run.sh <scenario>... > trace` plays scenarios on the real server (`GameTestServer`, flat world,
seed 0), driven in lockstep on one thread: `MinecraftServer.tickServer` is called directly, then the
task queue and the chunk source are pumped, so nothing runs between two reads. Many scenarios run in
one JVM in a pool of sixteen regions (`hash(file name) % 16`), each flat again after a scenario (`pool-check.sh` is the control). `judge <scenario> <trace>` (`engine/law/src/bin/judge.rs`) plays the
same scenario on `law::sim::SimWorld` and names the first tick and field each stream parts at.

`delta.sh` plays the corpus on both jars and names every scenario whose trace parts: the 26.2→26.3 audit,
done by the machine instead of by reading. One line per scenario, `<family>/<name> same` or the first
line the two traces part at, then `delta: <k> of <n> scenarios differ`. The `S` header is skipped: its
game time is how many ticks the chunks took to settle on this machine, not what the scenario did.

The two sides are one batch, in the same order, each in its own cache under `D:/path-tracing-target/nature-delta/`,
and the pair is rebuilt together when the corpus changes: a scenario's slot in the batch is its region,
a region is where its floats live, so a trace of another batch is not comparable and is refused. An
unchanged corpus is played once per jar, ever.

## Two jars

`NATURE_VERSION=26.3` runs everything above on 26.3; 26.2 is the default. The version fixes the jar and
its libraries (`run.sh`'s table, `NATURE_JAR` and `NATURE_LIBS` override either), and the jar's name is
in nature's cache key, so the two versions never share a trace. 26.3 ships as a bundle: `run.sh` unpacks
its server jar from `META-INF/versions/` and its libraries from `META-INF/libraries/` beside 26.2's
extraction in `D:/path-tracing-target/nature-unsigned/`, removes the signature files as 26.2's
extraction had them removed, and compiles the harness against each jar in its own directory. The random
shadow is one file for both: `javap -p -c` prints the two jars' `RandomSupport` identically, so the
seeds are seeded the same way.

The ground is the scenario's, so it is made the same: 26.3's `GameTestServer` asks for the
`flat_all_dimensions` world preset (bedrock and sandstone, top y=3, inside every scenario's box) where
26.2's asks for `flat` (four layers, top y=-61, under it). A data pack in the world points that name at
the preset both jars carry for `flat`, so a trace parts only where the rules do.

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
| `player x y z [yaw pitch]` | the scenario's one server player: survival, no socket (the game-test's own mock path); a second `player` moves it |
| `hold slot item [count]` | the stack a client puts in a slot: 0-8 the hotbar, 9-35 storage, 36-39 armour, 40 the offhand |
| `select slot` | the held hotbar slot |
| `use [main\|off]`, `use_on x y z face [main\|off]` | right click, on air or on a block (the hit is the middle of that face) |
| `release` | stop using |
| `attack n` | hit the `n`th body the trace lists |
| `look yaw pitch` | turn |
| `move fwd strafe jump sneak sprint` | the player's input, held until changed: `fwd` and `strafe` -1, 0 or 1, the rest 0 or 1 |
| `at T cmd …` | a server command at tick `T`; `~x` and `~z` stand for the origin |

## What the judge plays of a command

`at T cmd …` is the server's own command, `~x`/`~z` substituted and run with suppressed output, exactly as nature
runs it. The judge parses the verbs the corpus and the frontier's families use and plays each as the law op the
jar's command performs:

| verb | what the law plays |
|---|---|
| `setblock`, `fill` | the cell write with `UPDATE_ALL`: the jar sets `UPDATE_CLIENTS\|UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS` and then calls `Level.updateNeighboursOnBlockSet`, which the law has no single entry for |
| `summon` | the body by kind — a mob is its `mob::Row`'s box and eye, an `Item` tag names the stack, a `Motion` tag the velocity — at `Vec3Argument`'s center-corrected position, with the tags' `Rotation` or the zero the game's load leaves. The `Mob.finalizeSpawn` a command runs (the baby roll, the kind's spawn equipment, drawn from the level's random) has no row: the parting names it |
| `kill` | a living body dies (its health spent), a plain entity is removed |
| `damage` | the amount comes off the body's health; the jar's hurt chain — armour, effects, `invulnerableTime` — is not in the law's body yet |
| `data merge entity` | `Motion`, `Pos` and `Health`: the tags the law's bodies have a field for |
| `effect give`, `item replace` | played, and nothing is written: the law's bodies hold no effects and no equipment, so the game's `active_effects[…]` and `equipment.*` are counted as unjudged, never passed over |
| `time set`, `weather` | played, and nothing is written: `SimWorld` holds no day time and no sky |

Anything else is `REFUSED cmd <verb>: the judge cannot play it`, naming the verb. A target the judge cannot resolve is
refused by name too: the selectors it reads are `@e` with `type=` and `limit=`, so a `@p`-family selector, or a `limit`
that would have to choose among several matches, names what the law does not have (a server player, a distance sort).

`~x` and `~z` are substituted as whole words, so a command can only name the box's origin column; a command that needs
another column has no spelling until the harness takes an offset.

## What the judge plays of a player

The scenario's player is the law's own body (`SimWorld::player`: `PlayerState`, the bit-exact state the bot flies
with, driven by the input its connection delivers), and it ticks where the bot's does — after the level's entities,
which is where nature runs `player.connection.tick()`. `player` places it (a second one is `snapTo`), `move` and
`look` write the input for the tick, `hold` and `select` fill its slots and its selection, and the `E` row and the
`N` paths are the law's: `Health`, `Air`, the food bar (`foodLevel`, `foodSaturationLevel`, `foodExhaustionLevel`,
`foodTickTimer`), `fall_distance`, `SelectedItemSlot` and `Inventory[i].{Slot,count,id}`. A command's `@p` and `@a`
name it now that the law holds a player; `@e` names it too, as the jar's does. `Fire` is counted, not claimed: the game
writes a player's fire grace every server tick and the law's row for it (`player::apply_effects_fire_tail`) has no
caller, so it stands in the unjudged list with the frontier's other paths.

`use`, `use_on`, `release` and `attack` call the law's entry for what the packet reaches; a verb with no entry is
`REFUSED <verb>: no law entry`, naming the entry it waits for. Eating, blocking, throwing and melee are port lanes' —
the item's and the block's own use and `Player.attack`'s hurt chain are not in the law — so a scenario that uses an
item refuses instead of guessing at it.

A server player's position is its client's: the movement tick runs (gravity, the ground, the food bar, the hurt
window) but the connection holds the body where the client last put it, so a scenario's player never walks, jumps or
falls by its own physics. `move` sets the input and moves nothing, and the one thing that moves a player is a
teleport (the pearl's landing is one). The law's body is the client's, so where the law walks, the trace does not:
`player_walk` parts on `z` at the first tick and `player_fall` on `y` (`player_fall` then parts on `Health` too — the
law falls seven blocks and takes four, the game's player falls nowhere). Those two partings are the harness's, and
they pass the day it plays the client's own position packet; the law's locomotion is judged by the recorder, bit for
bit, in the meantime. A player standing still, a rotation, and the slots a client fills are judged exactly today.

## The End's arena

`arena` runs the scenario at the real main island, origin `0 0`, with the level's `EnderDragonFight` made
fresh the way the jar makes a fresh world's: `EnderDragonFight.createDefault()`, then `init(level, seed, 0 0)`
— the gateways shuffled from the scenario's `seed`, the boss bar's id drawn from the level's random, which
the scenario seeds just before. The fight ticks only while a player stands within 192 blocks of its origin,
so `arena` stands a player on the island by the same `login` the `player` op uses (a `ServerPlayer` over an
`EmbeddedChannel`, placed by `PlayerList.placeNewPlayer`), then stood on the heightmap. Nature settles the
arena's own 17 chunks before tick 0, so the island and the spikes' crystals exist when the trace starts; the
fight then finds no exit portal, makes one, and spawns its dragon.

No jar path resets a fight or an island: the fight is the level's saved data, and the crystals are worldgen.
So an arena scenario runs in a server of its own, from a world of its own, one scenario per process: given a
batch, `Nature` starts one for each arena scenario and plays the rest in its own.

The End's slots start one 2048 cell out — `0 0` is the main island, about a thousand blocks across — so an
End scenario that is not `arena` never lands on the island's terrain or its crystals, and builds its box as
every other scenario does.

A crystal heals the dragon only while the dragon's health is under its max and it passes within 32 blocks:
that is health in the trace, which `N` lines carry. Until then an arena trace carries the dragon's flight,
the crystals' places and the exit portal's making.

A region of the overworld ticks from boot and is restored after its scenario (the pool); a scenario in
another level, or the arena, loads and settles its own chunks and takes them back at its end.

`at T` runs before tick `T`'s step, so the op's effect is that tick's. The verbs call what each packet's
handler in `ServerGamePacketListenerImpl` reaches (`ServerPlayerGameMode.useItem` and `.useItemOn`,
`Player.attack`, `releaseUsingItem`, `setLastClientInput`, `setShiftKeyDown`, `setSprinting`,
`absSnapRotationTo`), never a shortcut. A player has no client: its game tick is the one its connection
makes (`ServerGamePacketListenerImpl.tick` → `ServerPlayer.doTick`), so nature ticks it after each step,
and the server holds its position where the scenario puts it.

The trace: `S name gametime ox oz`, then per tick `B t x y z state` for each traced cell that changed and
`E t n type x y z vx vy vz yaw on_ground removed random` per entity (doubles and floats as raw bits; positions
absolute, because the float grid depends on where a body is: the header `S name gametime ox oz` gives the origin
the law must play at; `random` is the body's 48-bit LCG state, `-` for another kind), `N t n path value` for the
entity's own state, `L t state` for the level's random, `R t n seed` when an entity is first seen and its random
seeded, then `Z`. Nature is deterministic: the crystals on the End's spikes are worldgen, so `arena` makes each
spike's chunk on its own thread, in the spikes' order, before the trace — a body's id, and so the order of the
`E` lines, is the same in two runs.

## The entity's state (`N`)

Each tick, for each entity, the game's own serialization of it (`Entity.saveWithoutId`, written into a tag and
flattened to `path value` pairs) is compared with the same entity's last tick: one `N t n path value` line per
pair that changed, all of them at first sight, and `path -` when a path goes away. Paths, not fields: `Health`,
`Fire`, `Air`, `HurtTime`, `active_effects[0].id`, `Brain.*`, so a mechanism ported into the law is judged the
day it lands, for every kind, with no harness change per field. `Pos`, `Motion`, `Rotation` and `OnGround` are
left out (the `E` row carries them, as raw bits), and so is `UUID`: identity, not state. A scenario's player is
a body like any other here: its `Health`, `foodLevel`, `SaturationLevel`, `absorption_amount` and `Inventory`
change print as `N` lines, which is how eating, a shield and a totem are judged.

The judge holds the law to a path only where the law reports it: a function beside where it builds the law's `E`
row says which paths the law models and their values. A modeled path that differs is a `FAIL` naming the entity,
the tick, the path and both values; a path the law does not model is counted, per path, and the verdict line
prints the counts (`unjudged: Health 40, Fire 12`) - never a silent pass. That list is the frontier's
(`jobs/port-system/frontier.md`).

=======
## Worlds by sampling (`worldgen.sh`)

`judge.sh` judges what someone thought to write. `worldgen.sh <seed> <n>` writes `n` worlds from the
seed alone and judges those: the generator is `worldgen.pl`, every world a pure function of
`(seed, i)`, so the worlds are never kept in git (the seed regenerates them byte for byte). What
survives shrinking is kept, one file per signature, in `scenarios/found/` - the only path this tool
adds to the corpus.

What is drawn is the game's own registry through the tables the law already holds: blocks from
`engine/world/data/defaults.txt` and `states.tsv` (every state drawn is a state the table declares,
a third of them "wild" - each property from its own value list), weighted by `rules.tsv`'s columns (a
fluid, a signal source, a block entity, a push reaction) and by the registry names' own words
(gravity, plants, shapes); entities are the kinds `judge.rs` plays - the living kinds it has rows
for, the boats and rafts its item table names, the pearl. A world is one scene: a stone floor, a
subject block, and the relations that make two mechanisms meet - a block above it (a falling block
lands on it), a fluid beside it, a slippery floor with a body sliding across it, a redstone gadget (a
piston whose column is exactly the twelve it may move, a repeater with a delay and a lever that
switches mid-run, two sources reaching one wire line, an observer watching a piston, a piston whose
head has a body where it goes), a summoned body (sometimes a pair), an edit at tick `T`. 2 to 12 ops,
20 to 200 ticks, a wide seed.

The worlds are judged from a root of the run's own on D:, `<out>/root`: copies of the harness scripts
with an empty ratchet and a `corpus.pl` that writes nothing, and an `engine` junction to the
worktree's. `judge.sh` and `recall.sh` therefore run unmodified over the generated worlds, and the
copies are byte-identical, so nature's cache key is unchanged: a world's trace is the trace the
worktree's judge would have paid for. `--recall` runs the mutants lane's control over these worlds
instead of the hand corpus - the generator's own judge.

`worldgen.sh` prints `worlds <n>; fail <f>; signatures <k> (new <j> not in the queue)` - a signature
is `queue.sh signature`'s answer, called eight at a time and never copied - then the pass, inert,
refused and no-nature counts, the digest of every world's text and the run's wall time. The new
signatures are shrunk by `shrink.sh` (most-hit first) and seeded into the queue by `queue.sh seed`.

- `WORLDGEN_DIR` moves the run's root (default `D:/path-tracing-target/worldgen`).
- `WORLDGEN_SHRINK_MAX` caps the new signatures shrunk and kept in one run (default 8: a shrink is
  about three minutes here).
- `WORLDGEN_NATURE_JOBS` is how many nature JVMs trace at once (default 4; one JVM is one thread).
- `WORLDGEN_SEED=0` seeds nothing, `WORLDGEN_KEEP=0` shrinks nothing: a measurement, not a
  contribution.

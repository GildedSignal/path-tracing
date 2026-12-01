port-6: tasks closed 0 of claimed 1; PASS 249 -> 293; ratchet ok; law +230 -63 lines (this branch's own, against port/judge; the merge itself is the integrator's rows); returned: 425305e25df9 (the 23 worlds that part first on a water level: the measured row is the order two fluid ticks run inside one tick, not the level arithmetic); merged port/judge twice, the second time for this report, and the gate holds on both.

# This run: the merge the integrator lands, and the water level's row, measured

`port/judge` moved twice while this branch held the integrator's previous rows (74d59882 for the
fence and attach work, then 2def4e8f for the judge-player lane). Each merge met this lane in the
same two files — `basis/cell.rs` and `sim.rs` — and in each the two lanes had written the same
row twice. The merge keeps one of each:

- **The loot table.** `cell_loot` and `loot` were two tables for one question. `loot(state)` is
  the row and now carries port/judge's attachable cells (`wall_torch` -> `torch`, both redstone
  torches, lever, both buttons, the pressure stone plate, the tripwire hook), and `cell_loot` is
  gone. The first merge had quietly dropped `WIRE_DROP` — the branch failed to build, which is
  how that loss was caught at all.
- **The support.** `support_direction` is port/judge's `survive_support`; the floor set
  (`SurviveRule::FloorIn`: `VegetationBlock.mayPlaceOn` asks the block, not its sturdiness) and
  `reasks_survival_on` (a cell hears only the side it stands on) sit on it, beside the fence
  connection table.
- **The entity pass.** One field, port/judge's `entity_phase`, and the body's `first_tick`
  computed from it; the `born`/`waits` pair is gone. Every destroy site asks `drop_loot`, so no
  site can drop a different set.

Judged on each merge, both times by the whole corpus: the first `PASS 283` (276 + this lane's 7,
rose 7, fell 0), the second `PASS 293` (rose 0, fell 0). `cargo test --release` green both times, unit and integration tests.

## The queue: the largest group is not one defect, and its biggest cluster is measured

The claim moved the 80-world group to this lane. Its task file's signature is the bare word
`FAIL` — the queue's own fallback, written when a parting never reached a signature — so the
group is the corpus's leftovers, not one mechanism. 68 of its 80 worlds still fail, and the
largest cluster inside it is 23 worlds whose **first** parting is a water level.

Measured, on `box_09` (whose parting is one cell, tick 30, `(6,1,10)` `nature water[level=2]`
against `law water[level=1]`), from the cached trace and the law's own:

- nature writes `(6,1,9)` `water[level=8]` (fed from above) and `(6,1,10)` `water[level=2]` in
  the same tick, the first line before the second;
- the law wrote `(6,1,9)` `level=8` too, and then `(6,1,10)` `level=1`;
- `level=2` is amount 6 is `7 - 1`: the cell that spread into `(6,1,10)` read `(6,1,9)` at
  **level 1**, its value before that tick's own settle. `level=1` is amount 7 is `8 - 1`: the
  law's spread read `(6,1,9)` after it had been settled.

So `getNewLiquid` is not the row: its arithmetic (`drop_off`, the falling 8, the two-source
conversion, the strongest side) reproduces both numbers from the right states, and the law's
calendar already drains by the jar's `(triggerTick, priority, subTickOrder)`. What is missing is
the **order in which those two ticks were enqueued**, and that is a change to the calendar's
insertion order, not a constant to correct — a lane that makes it must hold the 283 that pass
today. The task went back to the queue with that measurement in its release line.

The rest of the group, named so the next claim starts from the parting and not from zero:

- `anvil_onto_cow` (and `zombie_drop_3`, `pig_drop_3`, the `cmd_*` cows) part on the **mob's own
  random at tick 1, 4 LCG steps fewer**: a cow's `baseTick` draw is not in the law at all. That
  is family b2's build, and b2 is unheld on the frontier.
- `box_01`, `box_05`, `box_14`, `box_20` part on the **level's random, 6 LCG steps more**: one
  destroyed cell's loot drawn twice, or two bodies the jar merged into one stack
  (`ItemEntity.tryToMerge`, still unmodelled).
- five worlds part on an item's `x` or `vy` at one tick, after the drop itself agrees.

## The lane

Nothing was returned as a defect this run: the group went back with the row it needs named.
This branch's own law delta is unchanged (+230 -63), because the run's work was the two merges;
the queue holds 0 tasks for this lane and 2 of its earlier ones are `done`.
port-6: tasks closed 1 of claimed 1; PASS 241 -> 249; ratchet ok; law +230 -63 lines; closed: 11abf8e29915 (the level's random was the missing drop — no scenario in the corpus carries that signature now); the item's move and the level's id counter are what was left of family b1 (the item entity); returned: nothing; what the group's remaining scenarios still need is named in the section below (fences, water levels, the fluid current on bodies, the piston's entity push, merging).

# This run: the drop, the item's move, and the body's id — the item family's three remaining rows

The queue's largest group (`11abf8e29915`, 46 scenarios: every chaos box plus the flowers,
the doors, the piston and `box_01-min`) parted on the **level's random**, by a multiple of six
every time: a destroyed block spends three `Mth.nextDouble` on `Block.popResource` and the law
never made the item. `items::loot` is that row — the block's loot table read with no tool, no
luck and no explosion — and every destroy site asks it once:

- `Level.destroyBlock(pos, drops)` and the `Destroy` arm of `Block.updateOrDestroy`, which is how
  a torch on a taken-away block, a ladder with no wall and a wire that cannot stand all leave
  their item (`Level.destroyBlock` in the jar calls `Block.dropResources` first);
- `PistonBaseBlock`'s destroy frontier (`dropResources` before the air write with flags 18);
- `FlowingFluid.spreadTo`'s `beforeDestroyingBlock`, which the two fluids answer differently:
  `WaterFluid` drops the cell, `LavaFluid` only fizzes.

Three rows fell out of the same measurements, each judged the day it landed:

- **A cell's survival is the floor's identity, not its sturdiness.** `VegetationBlock.mayPlaceOn`
  asks `BlockTags.SUPPORTS_VEGETATION` (eleven blocks: dirt, mud, moss, grass, podzol, mycelium,
  farmland), so a bed of dandelions on stone pops in the one shape cascade the water's edge
  reaches; `SurviveRule::FloorIn` is that row. The law said "a sturdy floor" and kept the bed.
- **`updateShape` tests the side a cell stands on.** A floor torch hears only `Direction::Down`, a
  ladder only its wall; `VegetationBlock` re-asks on any side. `StateId::reasks_survival_on` is the
  row, and `drop_wire_then_torch` / `drop_torch_then_wire` are its pair: a wire breaking at
  placement leaves the torch beside it standing, in both orders.
- **A body born before the entity pass ticks in that tick.** The jar's `entityTickList.forEach`
  walks what the list held when it began, so a drop made by a cell's turn, a fluid's turn or a
  block event is walked by the pass of the same tick, and one made during or after it — or
  outside any tick, as a scenario's build is — waits for the next (`SimItem::first_tick`).

Then the item's **move**: it was a floor plane, so a body slid through walls and rested on the
*height* of the cell below it whatever that cell's shape was. It is now `Entity.collide` with
`maxUpStep` 0 — the sweep the falling block already uses, moving pistons included, folded onto
`basis::sweep::moved` and `basis::body::settle`, which are the boat's and the falling block's
rows — and the friction is the cell `getBlockPosBelowThatAffectsMyMovement` names.

And the level's **id**: `ServerLevel.getNextEntityId` numbers *every* body from one counter, and
an item's rest cadence is `(tickCount + id) % 4`. Only items took a number, so a falling block
made first left the item it dropped with the first body's id; its gait ran one tick late and
`sand_onto_rail`, `sand_onto_slab`, `sand_onto_torch` parted at tick 39 on x. Every kind takes
its number now.

Judged: the new family `oracles/nature/scenarios/drop/` (`drop_unsupported_torch`,
`drop_water_wash`, `drop_lava_burn`, `drop_piston_torch`, `drop_wire_then_torch`,
`drop_torch_then_wire`) plus `box_01-min`, `sand_onto_rail`, `sand_onto_slab`, `sand_onto_torch`
and `sand_onto_rail-min`: PASS 241 -> 249, fell 0. `cargo test --release` green (390 tests).

## What the claimed group's scenarios still part on, named for the next lane

- **`oak_fence` connections** — 32 of the 40 boxes part on a fence's `east/north/south/west`
  shape after a neighbour changes (`FenceBlock.updateShape`, a connection table).
- **Water levels** — eight boxes (`box_09`, `box_12`, `box_14`, `box_27`, `box_31`,
  `box_38`, `box_39`, and `box_05` beside its fence) part on a `water[level=n]`: the flow's
  amount after a write, not its direction.
- **The fluid current on a body** — `water_against_doors`, `water_breaks_flowers`,
  `lava_against_doors`, `lava_breaks_flowers` part on the item's x: 26.2's
  `EntityFluidInteraction.update` + `applyCurrentTo(tag, entity, 0.014)` (lava 0.007/0.00233) and
  the fluid height that decides `isInWater` are not ported; the law says "in water" from the
  cell's fluid alone.
- **A moving piston shoves a body** — `pushes_torch_breaks` drops its torch correctly and then
  parts on the item's *birth position*: the head's `moveCollidedEntities` pushes the new item
  0.021 east before the trace reads it.
- **Merging** — `box_05` parts 6 LCG steps *more*: the law drops a torch the water reaches one
  tick early (its water level is ahead), and two of its items occupy one cell where the jar
  merged them into one stack (`ItemEntity.tryToMerge`, unmodelled).
- **The loot tables are hand-read** — twelve rows, each cited to its
  `data/minecraft/loot_table/blocks/<block>.json`. A table that draws (gravel's 0.1 flint) or
  asks for a tool (glass, ice) is not a row yet; the generator that would read all 1389 is the
  widening.

## The queue

`11abf8e29915` is marked done: its signature ("the law took # LCG steps *fewer* than nature",
the level's random) no longer occurs anywhere in the corpus, and the groups its scenarios now
fall into are new signatures for the integrator's seeding to hand out. Nothing was returned.

port-6: tasks closed 0 of claimed 1; PASS 202 -> 206; ratchet ok; law +249 -6 lines; family b1 (the item entity) claimed and its four scenarios pass; returned: afb57cf0a70e (54 scenarios) and 118e3a1b70ae (4): items exist and are judged now, but the body still needs its lateral collision (the move reads only a floor plane, so a wall parts at once) and lava destroying items; the sand drops are down to a 7e-4 slide after the landing.

# This run: the item entity, judged

The largest group in the queue (`afb57cf0a70e`, 54 scenarios, "the level's random parts: the
law took N LCG steps fewer") and 80 of the 80 FAIL rows came down to one thing the law did not
have: an item. `map/now.md`'s frontier calls it b1, and nothing held it, so the lane claimed the
family (`queue/family-b1`) and ported it instead of returning the task again.

What the law holds now, each row read from the 26.2 jar's bytecode and then judged by the server:

- **The spawn.** `Block.popResource` (26.2) draws three `Mth.nextDouble(level.getRandom(), -0.25,
  0.25)` — six LCG steps from the **level's** random, which is what the group was parting on — and
  lowers y by `EntityType.ITEM.getHeight()/2`. `ItemEntity`'s own constructor then takes the
  body's `bobOffs` and `setYRot(nextFloat() * 360.0f)` and its random motion.
- **The body's seed.** A body's random is the n-th unseeded source of the scenario
  (`RandomSupport.generateUniqueSeed`: the xored uniquifier and the judge's clock, which starts at
  the scenario's seed), and `Entity`'s constructor spends its first two `nextLong` on the body's
  insecure uuid **before** anything the item itself draws. Nature re-seeds at first sight (`R`
  line), i.e. after those construction draws, so the law must produce them itself. Measured: the
  same seed formula reproduces all sixteen box_01 item velocities and yaws bit for bit.
- **The body's id.** `ServerLevel` numbers every body from one counter, from 1, and nature resets
  it per scenario. An item's rest gait is `(tickCount + id) % 4`, and `tickCount` grows in
  `baseTick` — which `ItemEntity.tick` runs first — so the row's clock is the world tick minus the
  tick the body was born on. Both mistakes (id, clock) are one tick of gait, and nature names them.
- **The water.** `setUnderwaterMovement` replaces gravity; `Entity.updateFluidInteraction` at the
  *end* of the tick is what first reports water, so the next tick's `doWaterSplashEffect` pays its
  sound's two `nextFloat` and its two particle loops' `1 + width*20` particles (62 LCG steps for a
  0.25-wide body) from the body's own random.
- **The producer that needs no player.** `RedStoneWireBlock.neighborChanged` 44-56: a wire that
  cannot survive where it is laid **drops its loot table** (one `minecraft:redstone`) and is
  removed. The law removed the wire and dropped nothing; that is why the chaos boxes' level random
  parted at tick 0 by a multiple of six.

Judged by `oracles/nature/scenarios/item/`: `item_drop_rest` (the plain drop, falls and rests),
`item_drop_ice` (the ice floor: the friction row), `item_two_drops` (two bodies, so the id's gait
is what decides), `item_in_water` (the drop meets a fluid). All four `PASS`; the ratchet is green
and nothing that passed fell.

**Returned, with the rows it still needs** (the tasks now say what is missing instead of "needs an
item"): the item's **lateral collision** — the row moves against a floor plane, so box_01 parts at
tick 2 where a wall stops the body, while open ground, ice and water are exact; and **lava destroying
items** (`Entity.lavaHurt`). Also unmodelled and named: merging, pickup and despawn are rows
`items.rs` already carries, but no scenario in this family can produce two bodies at one cell or a
player, and 6000 ticks is a scenario nobody should pay for.

## The second producer: a falling block's drop

`FallingBlockEntity.tick` 741/784 leaves the carried block where the body stands when the landing
refuses it — `Entity.spawnAtLocation`, not `Block.popResource`: the position is the body's own, the
level's random is not asked, and the new body takes one more unseeded source. That is
`sand_onto_slab` / `_rail` / `_torch` (`118e3a1b70ae`), which parted with "item: nature has it, the
law never made it" and now agree to the bit until tick 39, where they part 7e-4 into the slide.
Two rows fell out of measuring it: a body created during a tick's entity phase waits for the next
tick (its first tick is not the pass already walking), and **every** body's own random is one
unseeded source at its creation — a falling block takes the scenario's next seed even where the law
draws nothing from it, or the item it drops gets the first body's velocity.

---

# port-6's first run (merged): returned the cow, closed the fluid write, returned the diode

port-6: tasks closed 1 of claimed 3; PASS 158 -> 161; ratchet ok; law +52 -14 lines; returned: 2679b992d062 (cow): SimWorld has no mob tick (the AI, its draws and the walk are a build, not a fix) and no trace line prints an entity id, so the AI's parity cannot be played at all; cc90aebaed35 (comparator): its redstone-block input now reads 15, but the lamp's `neighborChanged`/`tick` and the wire's `updateShape` are not carried (a build).

## The cow task, returned: a mob's turn is not judgeable through this trace

`Mob.serverAiStep` asks the goal selectors only when `(tickCount + id) % 2 == 0` (`Mob.serverAiStep
36-104`; the body's first tick is forced), and `id` is `ServerLevel.ENTITY_COUNTER`, a **static**
(`ServerLevel.getNextEntityId`) whose value no line of the trace prints. So which ticks a mob thinks
on is fixed by however many entities the JVM that traced the scenario had already made — the cache is
keyed by the scenario's text alone, so the parity is whatever that batch happened to give.

The control, measured on the real server (a scratch driver that shadows `LegacyRandomSource` and
prints every draw with its call site, at `D:/path-tracing-target/port6-probe`, never in git): the same
cow, same seed, same world, one extra entity created and discarded before it —

| pre-made entities | id | the cow's random | tick 1 | tick 2 |
|---|---|---|---|---|
| 0 | 1 | `ccbe3bc8c7a7` | 4 LCG steps | `3733b7d10c26` |
| 1 | 2 | `ccbe3bc8c7a7` | 4 LCG steps | `dda7dfe5081b` |

The cached `pig_drop_3` trace is bit-identical to the second row's stream (`ccbe3bc8c7a7`,
`dda7dfe5081b`): the pig was traced with an even id. So a lane can match a mob scenario only by
guessing the parity its batch froze, and two traces of one scenario can disagree — which the cache's
own doc comment denies.

**What the harness needs** (integrator's call, both sides of it): a trace line carrying the id — a new
line type keeps the trace growing, e.g. `I t n id` beside `R t n seed` — and `judge.rs` reading it
into `mob::Mob::new(row, position, id)`. Until then every mob task is unclosable: 2679b992d062 (cow),
b1d3921df7cb (zombie), 44dad2295694 (pig), 8ec71d5c10f8 (cow vx) all carry the same wall.

The port itself, for whoever takes it once the id is traced — measured, not guessed, from the same
probe on `cow_drop_3` (which reproduces nature's trace to the bit):

- every tick, **before** the selectors: `Mob.baseTick` spends one `nextInt(1000)` — the ambient-sound
  cadence, `this.random.nextInt(1000) < this.ambientSoundTime++`, with `ambientSoundTime` starting at
  0 and reset to `-getAmbientSoundInterval()` (−120 for a cow) when it fires, and
  `LivingEntity.getVoicePitch` spending two `nextFloat` on the fire;
- an AI turn, in `GoalSelector` priority order: `RandomStrollGoal.canUse` one `nextInt(60)` (a zero
  starts the walk), then `WaterAvoidingRandomStrollGoal.getPosition` one `nextFloat` and — whatever the
  score — **all ten** `RandomPos.generateRandomDirection` attempts, three `nextInt(21/15/21)` each, so
  thirty draws and the *best* candidate by `getWalkTargetValue`, not the first; then
  `LookAtPlayerGoal.canUse` one `nextFloat`; then `RandomLookAroundGoal.canUse` one `nextFloat` only
  while its `MOVE` flag is free (a running wander locks it), and, when it fires, its `start` one
  `nextDouble` (two LCG steps) and one `nextInt(20)` for the look's duration;
- the walk itself is `mob.rs`'s existing `Mob::tick`, whose `wander_target` is the one part that is
  wrong for nature: it draws one attempt, and it takes the first candidate.

## The task closed: a cell takes a fluid only where the write lands

`water_on_slabs` and `waterlogged_stairs` parted at tick 5 with nature's `water[level=1]` on four cells
the law never touched. The law's water source **did** take its turn: the down gate said the slab below
took the fluid and the write refused it. `FlowingFluid.spread 23-149` asks
`canHoldSpecificFluid(state, the new liquid's type)` before it writes, and for a
`LiquidBlockContainer` that question is `canPlaceLiquid` — a water **source** — so the gate and the
write must be one row. `fluid_flow::write_lands` is that row (`waterlogs` and nothing else for a
container), and `sim` now asks it where it asked "does the cell hold water": the down branch, the
side branch, `isWaterHole` and the slope search all hand it `getFlowing()` (`Amount { 7, false, false }`)
or the liquid they would write. `spread_fluid_to`'s own container check is the same row, so a write can
no longer land where its gate said it would not.

Three scenarios judge it: `water_on_slabs` and `waterlogged_stairs` (a flowing write meets a dry slab
and a dry stair from above), and the new `oracles/nature/scenarios/fluid/water_beside_dry_slab.txt` (a
flowing write meets a dry slab *beside* the source: the slab stays dry, the other three sides spread).

## The second task returned: a diode announces, the lamp and the wire do not answer

`comparator_subtract` parted on three silent cells; the comparator had read zero from the redstone
block feeding it because `get_signal` had no arm for a plain `redstone_block` (fifteen on every face,
`Blocks.REDSTONE_BLOCK.getSignal 0-9`). That level is now the one row both queries read
(`REDSTONE_BLOCK_SIGNAL`), and the comparator turns on at tick 2 exactly where nature does. What is
left is not that row: nature's lamp lights in the same tick and the wire beside the comparator
re-reads its shape, so `RedstoneLampBlock.neighborChanged`/`tick` (light at once, then the four-tick
sound tick) and `RedStoneWireBlock.updateShape` must exist before a diode's announcement is worth
anything. Corpus after this step: PASS 161, fell 0 — the step is kept because it is the jar's row and
because the repeater group has the same input.

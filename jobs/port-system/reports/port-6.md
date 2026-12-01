port-6: tasks closed 1 of claimed 3; PASS 158 -> 161; ratchet ok; law +52 -14 lines; returned: 2679b992d062 (cow): SimWorld has no mob tick (the AI, its draws and the walk are a build, not a fix) and no trace line prints an entity id, so the AI's parity cannot be played at all; cc90aebaed35 (comparator): its redstone-block input now reads 15, but the lamp's `neighborChanged`/`tick` and the wire's `updateShape` are not carried (a build).

# The cow task, returned: a mob's turn is not judgeable through this trace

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

# The task closed: a cell takes a fluid only where the write lands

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

# The second task returned: a diode announces, the lamp and the wire do not answer

`comparator_subtract` parted on three silent cells; the comparator had read zero from the redstone
block feeding it because `get_signal` had no arm for a plain `redstone_block` (fifteen on every face,
`Blocks.REDSTONE_BLOCK.getSignal 0-9`). That level is now the one row both queries read
(`REDSTONE_BLOCK_SIGNAL`), and the comparator turns on at tick 2 exactly where nature does. What is
left is not that row: nature's lamp lights in the same tick and the wire beside the comparator
re-reads its shape, so `RedstoneLampBlock.neighborChanged`/`tick` (light at once, then the four-tick
sound tick) and `RedStoneWireBlock.updateShape` must exist before a diode's announcement is worth
anything. Corpus after this step: PASS 161, fell 0 — the step is kept because it is the jar's row and
because the repeater group has the same input.

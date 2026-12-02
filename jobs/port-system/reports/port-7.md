port-7: tasks closed 3 of claimed 6; PASS 286 -> 291; ratchet ok; law +191 -8 lines; three mechanisms ported: the End's crystal as a body, a wall's sides and post as shape-update rows, and a sensor's press as the field write rather than the arrival; returned: 797a9f844680 and 9e16a04d7aa9 (family b1's item body — port-2 and port-8 hold it), 26cdf34d919e (the judge lists a body the world discarded; `judge.rs`'s `adopt`/`entity_line` is the integrator's file).

# This run: the End's crystal, a wall's sides, and a sensor's press — three mechanisms nature judged

The queue had nothing this lane could take. Every open group was family b1's (the item body: port-2, and port-8's
claim arrived mid-run), b2's (the mob tick, port-4) or b3's (TNT and minecart, port-5); family 0 (judge what is
called ported) is port-13's and family 1 (damage received) is port-8's. Three of the open groups were **stale** —
their scenarios already `PASS` in the merged law — and closing them (`8668f7d71617` the sticky piston's zero-tick,
`ed3ea9dce447`, `45b2fef8a25f` the `cmd` refusals judge-play closed) is work the queue needed: they sat at the top of
`claim`'s largest-first order, so every lane paid for them first.

The claim order is why this lane kept drawing held work: `claim` takes the largest file first, a release appends a
line and keeps the file largest, so a lane that releases a held group is handed the same group again. Nothing in
`queue.sh` lets a lane name the group it takes, so this lane claimed by hand through the queue's own protocol
(`mkdir .claim/<key>`, `mv`, `touch`) — the same directory claim, a different selector — and the choice was
recorded here rather than left silent. **The queue lane's next piece is a selector** (`claim <lane> --not-family
b1`, or a lane file each claim reads), otherwise a lane spends its first hour re-releasing the same group.

The frontier's next unheld family was the End's crystal (family 4), and its first step is a body.

## What the jar says, and what the law holds

`EndCrystal` extends `Entity`, not `LivingEntity`, and its `tick` (26.2) is five causes, none of which moves it:
`time++`, `applyEffectsFromBlocks`, `handlePortal`, and — only in a `ServerLevel` whose `getDragonFight()` is not
null and only where its cell is air — the `BaseFireBlock.getState` fire. `move` is never called, so there is no
gravity, the position a summon gives it is the position it keeps, the velocity is a field nothing spends, and
`onGround` stays the false `Entity`'s constructor leaves. `blocksBuilding` is true, `getMovementEmission` is `NONE`,
and `EntityTypes.END_CRYSTAL` is `sized(2.0f, 2.0f)` with the eye `EntityDimensions.scalable` leaves at
`height * 0.85`. The constructor spends one draw of the body's own random (`time = random.nextInt(100000)`), and
`time` is not in the game's save data — nature re-seeds every body at first sight (`R` line) — so the draw is
invisible in the trace and the law does not spend it; a lane that ports the fight reads `time` as the phase the heal
beam is drawn at, and the draw becomes a fact of the beam rather than of the body.

So the kind is a silo, not a `mob::Row`: a mob's row carries a movement speed, a follow range, a step height, a jump
strength, a melee row and a goal list, and a crystal holds none of them, having no AI to hold them for.
`engine/law/src/crystal.rs` is that row (`Row { name, width, height, eye }`), and `SimLivingEntity::of_kind` asks it
before `mob::row`, so a command's `summon end_crystal` reaches a body instead of a refusal.

## Three scenarios, and the lesson INERT teaches

`crystal/crystal_alone`, `crystal_motion`, `crystal_pair`. The first versions were **INERT** — a crystal that
nothing touches changes nothing, and the judge's own word for that is "the scenario proves nothing". So each
scenario takes the stone the crystal stands on away at tick 6: the trace wakes up, and the claim is the crystal's —
a body with gravity would be a block lower by tick 7, and `crystal_motion` summons the body with a velocity so that
a body which ran `Entity`'s motion would be off the box long before.

All three `PASS`; `crystal_pair` also pins the two bodies' numbering (each `R` seed decides a body's random) so the
box and the eye reach the right body. Ratchet: 286 -> 289, nothing fell.

## The second mechanism: a wall's sides and its post

It fell out of auditing the verdicts for defects no family owns: `door/fence_gate_in_wall` was `FAIL` and its
group sat in `done`, so no lane would ever be handed it. The claim is small and the jar's row is not: a gate built
alone, then a wall arriving on its side at tick 5 — nature writes **two** cells in that tick, the wall
(`west=low, up=true`) and the gate (`in_wall=true`), and the law wrote the wall as the scenario spelled it
(all sides `none`) because nothing asked it to shape itself.

`WallBlock.updateShape` is `FenceBlock.updateShape`'s *shape* with its own row, so it folds onto the same cell:
`connectsTo` (@148-68) connects to a `WALLS` block, to a side-solid neighbour the jar does not except from
connection (leaves, barrier, pumpkin, melon, jack o'lantern), to iron bars, and to a fence gate turned across the
change (`FenceGateBlock.connectsToDirection`: the gate's `facing` shares its axis with the change's quarter turn).
`makeWallState` makes that side `low`, or `tall` where the cell above covers the side's stub. `shouldRaisePost` is
the post: four `none` sides leave it up (a wall's default state is `up=true`), a disagreeing pair leaves it up, and
only a straight run whose two same-axis sides are both `tall` holds it down.

Both rules are rows on the cell (`wall_side_after`, `wall_up_after`), and `SimWorld`'s shape update asks them where
it already asked the fence's and the gate's. `fence_gate_in_wall` and its shrunk world pass; nothing fell
(289 -> 291, `FAIL` 91 -> 89).

**Not ported, and named instead of guessed:** the two rows that read the cell *above* — `tall` where
`isCovered(aboveFace, TEST_SHAPES_WALL[side])`, and the post's `isCovered(aboveFace, TEST_SHAPE_POST)` with
`BlockTags.WALL_POST_OVERRIDE`. Both are passed `false` today, which is a wall standing under air. A wall capped by
a block is the next row, and the shapes are in `WallBlock`'s static init: `TEST_SHAPE_POST = Block.column(2.0, 0,
16.0)`, `TEST_SHAPES_WALL = Shapes.rotateHorizontal(Block.boxZ(2.0, 16.0, 0.0, 9.0))` — the second one's argument
order is not settled from the bytecode, and a lane that ports it should measure the box with a wall under a slab
rather than trust a reading.


## The third mechanism: a press is the field write, not the arrival

`found/w7-10-min` is one cell: `set 2 3 0 polished_blackstone_pressure_plate[powered=true]`, twenty ticks. Nature
never touches it; the law un-pressed it at tick 20. The jar is plain about why: `BasePressurePlateBlock`,
`ButtonBlock` and `TripWireBlock` carry no `onPlace`, so a cell that **arrives** with its field already up is a
state nobody asks again — and the tick a press owes belongs to `checkPressed`'s own `setBlock(…, 2)` followed by its
`scheduleTick`. The law armed the row on any write, which conflated the two. Told apart by the block that was there
— the same block wrote itself, or a block arrived — only the first owes the tick.

Both `w7-10` worlds leave nature's side of the trace empty, so they can only ever be `INERT`; they are now, and the
law agrees with the world on the two cells it used to change. **This change is not tested by a `PASS`**, and it
should be: the claim it is missing is a body stepping on a plate and the un-press twenty ticks later, which nobody
has written (a scenario of mine would need the item body's landing — b1's — to be exact first). Counted honestly:
`FAIL` 89 -> 87, `INERT` 3 -> 5, `PASS` 291 unchanged.


## Returned, with the measurements

- **`26cdf34d919e`, the falling block the law makes and nature never did** (`box_07`, the concrete powder at
  (10,8,10) standing on the water source at (10,7,10)). The law is **right about the world**: at tick 2 its cells
  are nature's exactly — `(10,7,10) white_concrete`, `(10,8,10) air` — because the powder's body is born, moves
  its 0.04 into the water cell and lands there in the same tick (`ConcretePowderBlock.onLand` → `shouldSolidify`).
  What parts is the **listing**: nature prints the entities `level.getAllEntities()` holds, and a body the world
  discarded is not in that list — the trace of `box_07` has **0 rows with `removed 1`** across its 1382 bodies —
  while the law's vector keeps every body and the judge lists it, with `removed 1`, forever. `judge.rs`'s
  `adopt`/`entity_line` must skip a body once removed. That is the judge's file: the integrator's call, and the
  same defect is `box_02`'s second parting. Datapoint for whoever takes it: `Held::Falling(i)`/`Held::Item(i)`
  indices are positional, so the law cannot compact its vectors to fix this from `engine/law/` alone.

## Blocked, and on what — the frontier after the crystal

Every family below family 4 is held (b1 port-2, b2 port-4, b3 port-5, 0 port-13, 1 port-8). The rest are blocked on
another lane's surface or on the judge, measured here rather than guessed:

| family | blocked on |
|---|---|
| 2 food and healing, 7 shield and totem, 9 elytra and placing crystals | `op player` — the judge refuses every player op (`player`, `hold`, `use`, `use_on`, `attack`, `look`, `move`) until `judge-player` lands the player on the law |
| 3 bed and respawn anchor explosions | the same player op (`use_on`) |
| 4 the crystal's heal beam, its blast, being destroyed | the blast needs `kill`/`damage` to reach a **law** op; `judge.rs`'s `discard`/`hurt` write the body's fields per `Held` arm, so a crystal that dies in the law never explodes. The heal beam needs the fight |
| 5 the dragon, 6 the End's arrival platform | `arena` is refused outright (`judge.rs` line 604: "the law has no EnderDragonFight…"), and an eye of ender is a player's `use` |
| 8 the Nether's mobs | b2 (port-4) |
| 10 furnace, brewing stand, villager | `cmd item replace` is played and writes nothing, so the law's containers cannot be filled |

The three the judge could lift cheaply, in the order they unblock the most: **a player on the law** (four families),
**`kill`/`damage` reaching a law op** (the crystal's blast, and family 1's receiving side), **not listing a
discarded body** (two chaos boxes' first partings, and every body born and spent in one tick).

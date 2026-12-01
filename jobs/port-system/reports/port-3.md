port-3: tasks closed 0 of claimed 1; PASS 276 -> 334 (313 on this branch's own corpus, 334 on the merged tree); ratchet ok; law +312 -22 lines across five commits; returned: 425305e25df9 (8 of its 80 rows pass on this branch now; the rest parts on three things -- the mob tick, frontier b2, unheld and blocked by the judge, which prints no entity id so `Mob.serverAiStep`'s `(tickCount + id) % 2` cannot be played; the item body's lateral slide, b1, port-2; and the chaos boxes' level random by 6 or 12 steps, whose first parting hides what drew it). Two tasks whose scenarios all pass are unreachable by `claim` (largest-first): `ed3ea9dce447` (`up_under_sand-min`) and `8668f7d71617` (`sticky_zero_tick-min`) -- the integrator's sweep, or a lane that claims down to them.

# This run: the middle of a face, three cells that write their own sides, a plant's soil, and what a wash pays

The shape site asked a cell's floor for the **whole** face (`isFaceSturdy`'s full mask) where the game
asks `Block.canSupportCenter`, `SupportType.CENTER`: the last sixteenth of the shape covers the two
sixteenths column at the middle of the face. So a torch on a fence post, a wall post, a pane, bars or a
hopper was popped in the law and stands in nature -- `box_01`'s `(6,6,3)` and forty chaos boxes' first
parting. `ShapeView::face_covers` is that read; `CellState::center_sturdy` composes it with the
generated mask (a full face covers its middle; soul sand and mud answer full although their collision is
not; leaves answer no face at all, which the mask already says).

`scenarios/support/` (15) is the measurement: fifteen torches over fifteen support cells written at
tick 1. Nature keeps the torch on the fence, the wall, the pane, the bars, stone, glass, a top slab and
soul sand, and pops it above a bottom slab, a stair, a dirt path, a trapdoor, a hopper and leaves -- the
column, not the face. `torch_on_hopper` parts on the hopper's intake instead: both sides pop the torch,
and nature's hopper swallows the drop in the tick it is made.

Three more cells write their own sides, each its own row of the shape site:
`WallBlock.sideUpdate` (`scenarios/wall/`, 14) -- any wall joins any wall, a side-solid block the jar
does not except, a pane or bars, and a gate turned along the change; the side is `tall` where the cell
above covers the arm's strip (`makeWallState`'s `TEST_SHAPES_WALL`: a bottom slab yes, a torch no) --
its post (`shouldRaisePost`: a four-way junction under nothing drops it, under stone or a torch it
stays), and `IronBarsBlock.updateShape` (`scenarios/bars/`, 7), `attachsTo`. The gate's `in_wall`
change is what writes a wall's side in `fence_gate_in_wall`, so that task's two scenarios pass, and so
do `sticky_zero_tick-min` and `up_under_sand-min`.

`VegetationBlock` makes a cell ask on **every** change, not the one face: `canSurvive` reads
`BlockTags.SUPPORTS_VEGETATION` below it, so `SurviveRule::Soil` and `CellState::asks_on` are the row,
and `scenarios/plant/` (11) judges it -- a dandelion stands over dirt, a grass block, farmland, moss and
mud and pops over stone, sand, a bottom slab and a hopper, asked by a change *beside* it. A flower that
pops leaves its flower behind (`cell_loot` learns the flowers' tables), which is what
`water_breaks_flowers` and `lava_breaks_flowers` were missing: 247 dandelions over stone, the whole
field popping in one cascade at the first flow's tick.

What a wash pays, in two places: `FlowingFluid.spreadTo` destroys the block it washes away
(`Level.destroyBlock(pos, true)`) before its own state takes the cell, and so does
`PistonBaseBlock.moveBlocks` for a `DESTROY`-reaction block. `box_01`'s first parting moves from tick 10
to tick 30 on the flow, and `pushes_torch_breaks` from "no item at all" to the item body's motion.

**Leads, found and not taken:** `WallBlock.getStateForPlacement` (a placed wall's own sides, which the
harness's `set` never asks); the hopper's intake (a body its own tick absorbs is never on the trace);
the item body's motion and the mob tick (b1, b2); the chaos boxes' level random by 6 or 12 steps, now at
tick 30 in `box_01` with the cells parting later on the fluid's levels; and the piston-destroyed item's
spawn velocity, 0.02 off nature's, which is the item body's own random and b1's build.

---

# This run: the shape site -- the face a cell reads, and what a pop leaves behind

The queue's two biggest groups (the bare-`FAIL` rows and `11abf8e29915`'s boxes) had come down to one
mechanism the law was asking wrong: a cell's `updateShape` is **its own read**, and a block reads the one
face that holds it up. The law asked every cell's floor on any shape event, so a floating torch beside a
falling sand was popped where nature leaves it standing -- forty boxes' cell column.
`StateId::survive_support` is that one face (torch DOWN, a ladder's wall, a lever's
`getConnectedDirection(state).getOpposite()`), and the shape site asks it and nothing else.

What a pop leaves behind is the second half: `Block.updateOrDestroy`'s air branch is
`Level.destroyBlock(pos, true, ...)`, so the loot table is paid where the cell stood -- the level's three
jitter doubles and a body (`items::cell_loot`), on the shape site's pops and on `destroy_block`'s.

Two rows fell out of measuring the drop: a body born during the tick's entity pass waits for the next
tick, one born in the cells' or the fluids' phase ticks in its birth tick (`SimItem::waits`); and a
fence's four sides are state -- `FenceBlock.updateShape` writes the side the change names, and its gate
arm is the gate's axis against the change's, which nature settled against the reading I brought
(`fence_beside_gate_across` is true, the along-gate one unchanged).

Judged by `scenarios/attach/` (6) and `scenarios/connect/` (7): `255 PASS, fell 0`; `cargo test
--release` green. `box_01-min` rose with the first commit. The boxes' cells and fences are exact now, and
what still parts there is three other families: the fluid's spread levels, an item body's lateral motion
(port-6's 7e-4 slide), and the level random by 6 or 12 steps.

**Leads, found and not taken** (each needs its own bytecode read, so not a fix made in passing):

- the piston's retraction, and the row is now named: `PistonBaseBlock.triggerEvent` (26.2) writes the
  moving-piston body with `setBlock(pos, moving_piston, 276)` and then calls
  `movingState.updateNeighbourShapes(level, pos, 2)` (`javap`, bytecode 307-312), a shape phase on the **body's own
  six neighbours** that the law's retraction never runs. The head cell is one of them and is asked from
  behind (`PistonHeadBlock.updateShape` reads `FACING.opposite()`; `canSurvive` is a fitting extended base
  or a same-facing `moving_piston`), so it pops to air in that tick -- and its own write asks the sand,
  which falls two ticks later (`B 10 8 2 8 air`, `B 12 8 3 8 air`, `B 14 8 4 8 air`). The law has no
  `PistonHead` shape row at all, so `up_under_sand` and `sticky_zero_tick` are that one row plus that one
  call.
- a cell written where it cannot stand (`set 9 2 8 lever` in air) still parts one box: nature leaves it
  standing until its own face is asked. `box_01`'s `(6,6,3)` is that cell.

**For the integrator:** `queue.sh claim` hands a lane its largest open file, so a task that lanes keep
returning with a line grows and is handed out again forever -- port-3 was given the cow group twice, and
the fixable one-scenario tasks behind it (`ed3ea9dce447`, `8668f7d71617`) are unreachable by claiming. A
task returned with a line should sort last, or return to `open/` at its old size.

---

port-3: tasks closed 1 of claimed 4; PASS 202 -> 214; ratchet ok; law +302 -16 lines; returned: 425305e25df9 (a bare "FAIL" group, seeded from a run that printed no partings: its 80 rows are three defects and a build — the level's random at every block drop, which is `LootTable`'s draws plus the dropped `ItemEntity` the judge's `Held` has no row for; the mob tick; the pearl's yaw), 2679b992d062 (no AI turn in `SimWorld`, and no entity id on the trace, so `Mob.serverAiStep`'s `(tickCount + id) % 2` is unknowable — port-6's measurement, confirmed: it absorbs `cow_on_soul_sand`/`-min` now, whose vx parting the speed-factor row fixed), 205af4d4a8c6 (the pearl's yaw: `Held::Pearl` prints `0f32` and `PearlState` holds none — the harness must carry it); two families, both unheld and observable: the nether portal — `PortalShape`'s frame scan (`calculateBottomLeft`/`Width`/`getDistanceUntilTop`/`hasTopFrame`, the axis fallback), the fire's `onPlace` fill and the one draw its own tick costs, the inside's death when the ring goes, eight scenarios in `scenarios/portal/` — and the openables, whose redstone row was already right: what parted was the sound's pitch, one `nextFloat` of the level's random per open or close (`DoorBlock`/`TrapDoorBlock`/`FenceGateBlock`), four scenarios in `scenarios/door/` that judge the count as well as its presence (a trapdoor and a gate on the same tick); also folded `Entity.getBlockSpeedFactor` into one row (`basis::body::speed_factor` + `below_cell`) read by the player, a climb, a mob's turn and its idle ticks, and wired it into `SimWorld`'s living body, which closed the cow's vx task. For the integrator: every remaining open task's first parting is a harness row or a build the harness cannot see (the item entity, TNT and the minecart as bodies, the entity id, the pearl's yaw, the `cmd` op) — the port lanes are blocked by the judge now, not by the law, and `queue.sh seed` off a run that carries partings would split the bare-"FAIL" group into those. Lead, found and not fixed: a cell written where it cannot stand (`set 9 2 8 lever` in air) is popped by the law on the *next shape event in any direction*, while nature leaves it standing and its own rule names one direction (`TorchBlock.updateShape` reads `DOWN`); no scenario claims this yet, and it is the shape site's blanket `can_survive`, not the placement.

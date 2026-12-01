port-5: tasks closed 0 of claimed 0 (all ten open tasks are harness builds, returned rather than re-claimed); family door claimed (`queue/family-door`) and ported to nature: PASS 225 -> 235, ratchet ok at 235 (nothing fell), `cargo test --release` 50/50; law +77 -8 lines; returned/seeded: 4f7e6e11a737 (`fence_gate_in_wall`: a wall's side — `WallBlock`'s connection shape has no generator in the law; the bytecode is below).

## The two rows the family bought

`oracles/nature/scenarios/door/` — eleven scenarios (plain case, four extremes, three meetings
with another mechanism: a piston that moves the signal away, a water source beside the door, a
wire that powers it). Cells and the level's random judge them; none needs a judge entity row.

- **`interact::OpenableClass::pitch_draws`**, spent in `apply_redstone_event`: a door's, a
  trapdoor's and a gate's toggle plays its sound with `level.getRandom().nextFloat() * 0.1F +
  0.9F`, so a toggle that **moves** the open state spends one draw of the level's random. Nature
  priced it to the step: `door_by_placed_signal` parted at tick 5 by exactly one LCG step, and
  `door_opened_by_hand_then_powered` spends **none** at tick 5 (the door is already open, only
  `powered` is written) and one at tick 15 (it closes). `LeverBlock` passes a constant and draws
  nothing — its class carries `nextFloat` for another caller and no `getRandom`.
- **`FenceGateBlock.updateShape @0-82`**: a shape update along the gate's quarter-turn rewrites
  `IN_WALL` from the two cells on that axis, `isWall(neighbour) || isWall(opposite)`, read through
  `BlockTags.WALLS` (`basis::cell::StateId::is_wall`, the name row — every wall is `*_wall`).
  `neighbor`'s `Row` carries `clockwise` as a column, like every other projection of the six.

## What is still missing, named exactly

The gate's two cells now agree; the **wall's** does not, and it is a build, not a fix: the law has
no connection-shape generator (`CellState` has no wall, fence or pane row; `in_wall`, `west=low`,
`north=none` are built once by `lookup` and never rewritten). The jar's rows, from
`javap -p -c` on 26.2's `WallBlock`:

- `connectsTo(state, isSideSolid, dir) = state.is(BlockTags.WALLS) || (!isExceptionForConnection(state) && isSideSolid) || state.getBlock() instanceof IronBarsBlock || (state.getBlock() instanceof FenceGateBlock && FenceGateBlock.connectsToDirection(state, dir))`, with
  `connectsToDirection(state, dir) = state.FACING.getAxis() == dir.getClockWise().getAxis()`;
- `sideUpdate` computes one boolean per horizontal side from that read (`isFaceSturdy` of the
  neighbour toward this wall), `topUpdate` recomputes `UP` from `shouldRaisePost`;
- `updateSides`/`makeWallState`: `NONE` when not connected, else `TALL` when `isCovered(postShape,
  neighbourShape)` (a `VoxelShape.joinIsNotEmpty` test), `LOW` otherwise — so the wall's row needs
  the neighbour's shape, which is the collision table, not a state read.

## The wall the whole queue stands on

Every one of the ten open tasks needs `engine/law/src/bin/judge.rs`, which the recipe makes the
integrator's: `Held` has no item, minecart or TNT body, `op` has no `cmd`, and the trace prints no
entity id, so `Mob.serverAiStep`'s `(tickCount + id) % 2` parity cannot be played at all (the cow,
pig and zombie groups; `port-6` measured it on the real server). `--accept` this session recorded
225 -> 235 with nothing falling; the six groups those tasks name are unchanged and their barriers
are unchanged.

One consequence worth a decision: `surface-state` has merged, so nature now prints a body's state
(`Health`, `Fire`, `Air`, `HurtTime`), but the only place a modeled path can be declared is
`state_of` in that same judge, whose own comment invites "a lane that ports a mechanism adds its
path here". The recipe forbids a lane to edit it. Until that is settled, the frontier's families 1,
2 and 7 (damage, food, shields) stay closed to port lanes even though their surface is now
observed; the corpus prints them every run (`unjudged over the corpus: ... Fire 3644, Air 3466,
Health 1454, HurtTime 166, InWaterTime 73`).

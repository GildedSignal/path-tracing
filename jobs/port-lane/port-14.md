port-14: tasks closed 1 of claimed 1, plus two groups the queue never held (w7-10's forced press, iron_bars' sides); PASS 286 -> 291; ratchet ok; law +64 -31 lines; returned: pearl_throw.txt (the pearl leaves nature's entity-ticking chunks at x > 30768 and freezes there, `on_ground 0` and `vy -0.78`, while the law's world has no chunk loading and the trace has no row for the ticking region); cmd_time.txt (needs the judge to play `time set` into a day time the law does not hold: `SimWorld` has no sky, and a daylight detector's cell is what reads it)

# This run: the projectile's facing, the forced press, and the bars' sides

The queue's largest open file was the pearl's yaw, three lanes old. The judge had learnt to print
the pearl's yaw (b4 landed), so the port was the last piece: `ThrowableProjectile.tick` calls
`setPos` and then `Projectile.updateRotation`, a fifth of the way to the delta movement's facing,
from the `yRotO` of the tick before. It is `basis::body::lerp_rotation` over the target
`basis::body::facing` already named, and `pearl_tick` wires it. `facing` itself carried the
quotient `180.0f / (float)PI` widened from its double where the jar's bytecode multiplies by
`57.2957763671875d` -- one ulp -- so the row was wrong by exactly the amount the pearl's yaw parts
at (`0x418fffff` against `0x41800000` on tick 1). Nature judges the constant now, not a reading.
`pearl_throw-min` passes; `pearl_throw` parts at tick 50 on `x`, and that is a second defect the
law cannot express: nature stops ticking a body that leaves its entity-ticking chunks, the law
keeps moving it (`S pearl_throw.txt ... 30720 0`, the pearl at 30768.699 frozen from tick 50).

Two cells groups sat in no queue at all -- `found/w7-10` and `door/fence_gate_in_wall` -- because
they entered the corpus after the last `queue.sh seed`. The first is closed: `Block.onPlace` is
nothing for a plate, a button and a wire, so a cell written `powered=true` (a build carries the
state and no neighbour update) arms nothing, where the law armed a sensor's release from every
write and dropped the field 20 ticks later. The arm now runs on a write of the same block -- a
press or a fall -- and the new `attach/plate_forced_pressed` (a stone arriving far away keeps the
world from being inert) pins it. `w7-10` and `w7-10-min-min` go INERT, which is what they are.

The third is `iron_bars`: the cross-collision row was the fence's only, and `IronBarsBlock.attachsTo`
is another bar, a `BlockTags.WALLS` cell or a face -- no gate, where a fence reads a gate across it
and no bars. `StateId::cross_side_after` is that one row for both classes, `is_bars` its second arm,
and `scenarios/connect/bars_meet_bars` and `bars_beside_stone` judge it.

## What is left, and what it needs

- **The wall's side row** (`door/fence_gate_in_wall`, `-min`): a cobblestone wall beside a fence gate
  is `west=low` in nature and `west=none` in the law, because the law has no `WallBlock` shape row at
  all. Read: `updateShape` asks `canSurvive` on DOWN, `topUpdate` on UP, `sideUpdate` otherwise; a side
  is `makeWallState(connect, neighbour.getCollisionShape(level, pos).getFaceShape(DOWN),
  TEST_SHAPES_WALL.get(dir))` -- TALL when the neighbour's downward face covers the side's test column
  (`boxZ(2, 16, 0, 9)` rotated, i.e. `box(7,0,0,9,16,9)` for NORTH), LOW otherwise -- and `UP` is
  `shouldRaisePost`, which is true for a wall above with `UP`, for the "odd" side set
  (`w&&n&&s&&!e || w!=n || s!=e`), false for a straight run (n&s or e&w), else
  `isCovered(shape, TEST_SHAPE_POST)` or a `WALL_POST_OVERRIDE` cell. `connectsTo` is `!cannotAttach &&
  isFaceSturdy || iron_bars || gate-across`. The pieces the law lacks are `VoxelShape::getFaceShape`
  and `isCovered`; `VoxelShape`'s grid is already there (`shapes.rs`), so it is a day's work, not a
  redesign. This lane did not take it: the corpus has two scenarios for it and a half-written row is
  worse than a named one.
- **The sky** (`cmd_time`): `time set` writes `ServerLevel.dayTime`; the law holds `game_time` only,
  and `redstone::daylight::update_signal_strength` is already a row with no sky to read. The judge
  plays `time set` and writes nothing, so the fix needs judge.rs -- the integrator's, by the recipe.
  A trace row for the level's day time is the other half: the pool's clock is not reproducible from
  the `S` header alone, because a `time set` in any region stays in the level.
- **Everything else** names a build a lane holds (b1 the item's lateral collision, port-2; b2 a mob's
  tick, port-4; b3 TNT and the minecart, port-5), a judge row (`summon end_crystal`, `arena`,
  `op player`), or the damage family's `Health`/`HurtTime` paths in `judge.rs`'s `state_of`, which the
  recipe puts out of a port lane's hands.

## For the integrator

`queue.sh claim` hands a lane its largest open file, and a returned task grows by the `returned:`
line it is given, so the item group (returned twice now) is what every lane is handed first and the
tasks behind it are unreachable by claiming. A task returned with a line should sort last. This lane
took `w7-10` and `fence_gate_in_wall`'s group by hand, and `iron_bars` from a scenario of its own.

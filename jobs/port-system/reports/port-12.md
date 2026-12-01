port-12: tasks closed 0 of claimed 4; PASS 286 -> 292; ratchet ok; law +327 -12 lines; returned: box_02 (9e16a04d7aa9: a missing drop at tick 10, 4 water cells at 40, a falling block the law makes alone, and an item's move), sand_onto_* (797a9f844680: the item body's own move, b1, held by port-2), zombie_in_lava (3032a7c1ad72: b2, held by port-4), up_under_sand (ed3ea9dce447: stale, both scenarios PASS on the merged branch).

# This run: two survive-and-shape rows, judged by nature

## The plant's floor (`VegetationBlock`)

The largest single defect in the corpus was not a fluid or a piston: a field of flowers on stone.
`fill 0 1 0 15 1 15 dandelion` writes with flags `2|16|32`, so nothing validates them; the water's
first fluid tick then asks one flower, that flower pops, and every break asks its own neighbours --
247 cells and 247 items in one tick (`water_breaks_flowers`, 1482 LCG steps).

The jar: `VegetationBlock.mayPlaceOn` is `BlockTags.SUPPORTS_VEGETATION` under the cell, and its
`updateShape` reads **no face** -- it re-asks `canSurvive` for whatever neighbour changed. The law
knew two survive rules (a sturdy floor, a wall) and asked a cell about one face only. `SurviveRule::
FloorVegetation` is the third row: the tag's eleven names, `survive_asks_any_face`, and the flower
and sapling loot rows in `cell_loot` (`Block.updateOrDestroy`'s air branch pays them).

Judged by `scenarios/plant/plant_floor_tag` -- farmland holds a dandelion, stone does not, one
neighbour change asks each -- which PASSes. The two flower scenarios now part only on one item's
resting y (8.4e-3 low in the law), which is the item body's move (b1, port-2).

## The wall's four sides and its post (`WallBlock`)

`WallBlock` was a plain cell in the law: a wall's `north`/`south`/`east`/`west` were never asked, so
a gate's `in_wall` was the only side effect a wall had (`fence_gate_in_wall` parted on the wall's
own `west=none` against nature's `west=low`).

One row, from `connectsTo` + `makeWallState` + `shouldRaisePost`: a wall joins another wall, iron
bars, a fence gate turned across the change (`FACING.getAxis() == direction.getClockWise().getAxis()`)
and a sturdy face the jar does not except (`Block.cannotAttach`, the fence row's own list). A side
is `tall` where the cell above covers that arm's `TEST_SHAPES_WALL` rectangle with its bottom face,
`low` otherwise; the post rises on the jar's four "is none" reads and falls where both axes carry
tall arms. `shapes.rs::bottom_covers` is the one new query (a rectangle against a cell's bottom
layer), and the shape event now has a wall arm that re-reads all four sides and the post.

Judged by `scenarios/wall/` -- a line of walls placed one at a time (`wall_line`), two stacked walls
whose lower arm is tall (`wall_tall_arm`), a wall beside a melon that must not join
(`wall_beside_melon`) -- and `door/fence_gate_in_wall` rose with them. All four PASS.

## What the next lane should take

- **The item body's move** (b1) is the gate on ~15 scenarios: every drop scenario in the corpus
  ends on it (a flower's item lands 8.4e-3 low, a rail drop slides 7e-4).
- **The chaos boxes' water**: 30+ signatures are one or two cells of `water[level=]` off, usually
  `level=1` where nature has `2`; the slope search and the decay row are the suspects, and
  `box_06` (`nature=water[level=1] law=unchanged` one cell up) is the smallest of them.
- **A drop at tick 10 in box_02** that nature makes and the law does not (6 LCG steps): six steps is
  one `Block.popResource`, so the producer is a block the law keeps where nature breaks it.

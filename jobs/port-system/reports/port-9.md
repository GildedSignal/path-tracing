port-9: tasks closed 1 of claimed 5; PASS 289 -> 323; ratchet ok; law +7 -1 lines; returned: 797a9f844680 (the item body's own move, build b1 held by port-2).

# This run: a fluid's sides are written in the EnumMap's order, not the plane's

The queue's water group (`9e16a04d7aa9`, ten chaos boxes, "nature=unchanged `law=water[level=#]`")
would not shrink to anything I could read by hand, so I let the shrinker do it: 268 lines to 9.
Its smallest world was a stone floor, a water source, and a sand column falling into the flow.

## The row

`FlowingFluid.spreadToSides` walks the map `getSpread` filled, and that map is a `Maps.newEnumMap(Direction.class)`
(`getSpread 0-231`): the four writes land in `Direction`'s *ordinal* order — north, south, west, east —
not the plane's north, east, south, west. The order is state: every write schedules the target's fluid
tick, the calendar fires a tick's cells in insertion order, and so two cells due on the same tick settle
in one order in nature and the other in the law. In the shrunken world the pool's east arm chain
`(7,1,9) -> (7,1,10) -> (7,1,11)` settled in increasing levels in the law at tick 20 and in the right
levels in nature. One loop, eight lines, `[0, 2, 3, 1]` over `Direction::HORIZONTAL`.

Judged by six scenarios in `scenarios/fluid/`: a source falling onto a pool, a gravel column beside the
flow, sand landing in the flow at a level-1 and a level-2 cell, the two-source meeting, and the
shrinker's own witness (`scenarios/shrunk/box_21-min.txt`). The four probe scenarios that found nothing
stay in the corpus under their names: a scenario that passed may not be deleted (the ratchet reads it
as a fall), which is why they read `probe_*`.

The same fix closed three open queue groups whose representative the shrinker had already cut down:
`ad6340def8ff` (box_24-min), `1b47f147576b` (box_39-min), `718fb96ce91a` (box_40-min, lava meeting
water on a redstone wire). All four group representatives now PASS; the ten chaos boxes of the water
group no longer part on water at all and their first parting has moved on to the falling block and the
item body.

## What I could not take, and why

`26cdf34d919e` is the judge's own row (three lanes have said so: `judge.rs`'s adopt). `7b7e4935d663`,
`0ccc5ec619cd`, `5ce89fa02bbc`, `f963b14a748f`, `897621f116e8` are b2's mob draws (port-4) and
`4e7ce7f032e9`, `6d7c3d40760e`, `10172fdafb7e`, `797a9f844680` are b1's item body (port-2); the player
rows are judge-player's and `29d0a6974666` is the dragon's arena (family 5, refused by the judge).
`503c7819e4f9` (a daylight detector's power at night) needs the level's day time, which the law does not
hold — a family of its own, not a row.

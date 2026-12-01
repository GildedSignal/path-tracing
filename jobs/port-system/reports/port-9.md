port-9: tasks closed 0 of claimed 3; PASS 286 -> 289; ratchet ok; law +70 -52 lines; returned: 425305e25df9 (the item body and the mob tick, b1/port-2 and b2/port-4), 2ab9cbbb66f2 (the drop missing at tick 10, b1), 26cdf34d919e (a body the judge adopts after the world removed it, judge.rs's own row, port-7 returned it once before me).

# This run: a torch asks the centre column, not a full face

The queue's largest group was a junkyard: `425305e25df9` is 80 rows under the signature `FAIL`,
because the run that seeded it printed no partings. Its three defects are the item body (b1,
port-2), the mob tick (b2, port-4) and the pearl's yaw (the judge's own row, b4). Released with
that line, twice.

So I took the two groups whose defect is a law row and not a build: `2ab9cbbb66f2` (box_01,
box_20: "the level's random took 6 LCG steps **more** than nature") and, first, its own world.
box_01's first parting was two partings at one tick: the level's random six draws ahead **and**
the cell (6,6,3) turned to air where nature kept a torch on a fence post.

## The row

`BaseTorchBlock.canSurvive` is `Block.canSupportCenter`, which is `SupportType.CENTER`: the
support's *support shape* must cover a 2×2 column standing 10/16 deep against the face
(`SupportType$2`'s `Block.column(2, 0, 10)`, mirrored onto the face by `VoxelShape.calculateFace`
— read out of the 26.2 jar with a disassembler, never guessed). Every other survival rule the law
carries asks `isFaceSturdy`, the full face: I read `WallTorchBlock`, `LadderBlock.canAttachTo`,
`TripWireHookBlock`, `RedStoneWireBlock.canSurviveOn` (full + the hopper) and
`BasePressurePlateBlock.canSurvive` (`canSupportRigidBlock` **or** `canSupportCenter`) to be sure
the torch is the only CENTER reader among the cells the law watches.

The law answered that ask with the full-face bit, so it popped a torch on a post, on a wall, on a
pane — and paid the torch's loot table's six draws the jar never pays, which is the whole of the
level's-random parting in box_01. `StateId::supports_center` is the read (`is_sturdy`, or the
cell's own shape covers the column through `VoxelShape::covers`, exact on the jar's own grid),
`StateId::support_center` names the cells that ask it: the four standing torches, which also gain
their `survive_rule` row (`soul_torch` and `copper_torch` were unwatched).

Judged by four scenarios in `scenarios/attach/`: a torch on a fence post and on a wall asked by a
neighbour's place (both stand), a torch on a bottom slab asked by the water that waterlogs it (it
goes — `canSupportCenter` fails a slab's half), and box_01's own cascade, water on lava beside a
post. Three PASS; `torch_on_wall_beside_place` fails on a **different** row, now named: the wall
never turns its own side when a stone is placed beside it (`cobblestone_wall[east=low]` in nature,
`east=none` in the law) — the shape site's wall arm, which lane port-3 reports it holds.

box_01's first parting moved from the torch (tick 5, six draws more) to the next mechanism (tick
10, six draws **fewer**: a drop nature makes and the law does not — the loot table and the item
body, b1). That is the group returned, not closed.

## The second row: a sensor is armed by its press, never by a write

The queue had nothing else a law row could close, so I read the smallest failing world nobody had
claimed and did not need a body: `w7-10-min`, three lines, one `set` of
`polished_blackstone_pressure_plate[powered=true]` over air. Nature writes no cell in it for twenty
ticks; the law wrote `powered=false` at tick 20 — the plate's row's `press`, so the law had armed a
sensor's turn from the *write*. The jar arms nothing there: `BasePressurePlateBlock` and
`ButtonBlock` carry no `onPlace` (`BlockBehaviour.onPlace` is one empty method, read out of the 26.2
jar), and `checkPressed`, reached from `entityInside` or the button's `use`, is what schedules
`getPressedTime()`. `on_place`'s sensor arm and its two helpers (`schedule_sensor`, `sensor_owed`)
go; the four press paths already schedule their own turn, and the corpus says so: nothing fell.

`scheduler.rs`'s sensor test said a write owes a tick; it now says what the jar says (a write arms
nothing, the block's own use owes the row's tick), and passes.

**For the shrinker's lane:** both w7-10 scenarios are now `INERT`, and they always were — nature
changes no cell in that world, so the shrinker kept a smallest witness that proves nothing. A
shrunk world whose *nature* trace carries no `B` line is not a witness; refusing one would have
sent this defect to the plate's real world instead.

## What I could not take, and why

Every open family on the frontier is held or blocked: `family-0` and `family-1` went to port-13
and port-8 while I read, `family-2` (food) and `family-3` (a bed's explosion) both need the law's
player, which `judge-player` is building, `family-4` (an End crystal) needs a `summon` row in
`judge.rs` (the integrator's file), and `family-5` (the dragon) is refused by the judge's own
`arena` row before the law is asked. The rest of the open queue is b1's item bodies, b2's mob
draws, b3's TNT and the minecart, the player, and one judge-side row (`26cdf34d919e`, released).

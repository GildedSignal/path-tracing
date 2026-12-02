port-10: tasks closed 0 of claimed 1; PASS 286 -> 287; ratchet ok; law +61 -24 lines; returned: 0ccc5ec619cd (a pig's tick, family b2, is held by lane port-4); ported the block loot tables — 43 scenarios in the queue parted on the level's random, six or twelve LCG steps short, because a block the world destroyed paid no `Block.popResource`: the jar's own `loot_table/blocks` is now the generated table `engine/world/data/loot.tsv` (`engine/world/tools/loot.pl`: 1003 rows, 110 named unmodelled) and `sim::drop_cell_loot` pays it at the three sites the jar pays it — the shape destroy, `PistonBaseBlock.moveBlocks`, and `FlowingFluid.spreadTo`'s `beforeDestroyingBlock` (water's `dropResources`; lava's `fizz`, which pays nothing).

## This run: the loot table, judged

`Block.dropResources` is one mechanism with a row per block, and it was the largest single defect in
the queue: 40 chaos boxes plus `lava_breaks_flowers`, `water_breaks_flowers`, `pushes_torch_breaks`
all parted on the level's random, "the law took 6 LCG steps fewer" (or 12, 1482, 7, 18), because the
law's `cell_loot` knew nine blocks by hand and no destroy in the fluid or piston path paid anything.

- **The generator is the jar's data.** `engine/world/tools/loot.pl` reads
  `data/minecraft/loot_table/blocks/*.json` and writes `<block> <stacks> <items>`. It evaluates the
  world destroy the jar makes: TOOL is `ItemStack.EMPTY` (so `match_tool` fails — no silk touch, no
  shears), no explosion (`survives_explosion` passes), no block entity; a pool rolls once; an
  `alternatives` takes its first passing child, a `group` takes all; `set_count` with a constant is a
  stack, a drawn count is not a row. 1003 rows; 110 tables named `# ?`, each with its reason, because
  a table whose *stack count* moves with its own draws cannot be a row (a `random_chance` between a
  stack and nothing), and guessing it would be worse than naming it.
- **What the level's random sees.** Measured, not read: `zz_dead_bush` (a `set_count` with
  `uniform 0..2`) cost the level exactly six steps and made no body, and `zz_one_drop`/`loot_flowers_lava`
  cost six per stack with the table's own draws elsewhere. So a table's draws come from its
  `random_sequence` (`RandomSequences`), never from the level, and a destroy costs the level six steps
  per stack the table makes — including an *empty* stack, which draws and spawns nothing. That is
  `pop_resource_position` then a body, and it is why the row only needs the stack count.
- **Three sites, as the jar has three.** `Level.destroyBlock` (the shape path's air branch),
  `PistonBaseBlock.moveBlocks` before the flags-18 air write, and `FlowingFluid.spreadTo`'s
  `beforeDestroyingBlock`: water's `Block.dropResources`, lava's `fizz` (a level event, nothing paid).
- **Checked:** `judge.sh` over everything is green, none of the 286 that passed fell, `--accept`
  recorded 287, `cargo test --release` green. The 40 boxes no longer part on the level's random; what
  is left in them is water's levels (20), the item's lateral collision (8), the falling block (5).

**The next defect this run named, for whoever takes it.** `box_01`/`box_20` still take six steps
*more* than nature at the same tick: the law destroys a torch standing on an `oak_fence` (cell
`(6,6,3)`, `law=air`) that nature keeps, and pays its drop. The jar's torch asks
`Block.canSupportCenter` — `SupportType.CENTER`, "the support shape's face covers the 2×2 center
column" — where `SimWorld`'s `can_survive` (`basis/cell.rs`) asks `is_sturdy(face)`, a full-face
test; a fence post covers the center and not the face. `SupportType$1/2/3` in the 26.2 bytecode are
`Block.isFaceFull`, `Shapes.joinIsNotEmpty(faceShape, CENTER_SUPPORT_SHAPE, ONLY_SECOND)` and the
same with `RIGID_SUPPORT_SHAPE`.

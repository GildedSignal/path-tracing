port-11: tasks closed 1 of claimed 2; PASS 286 -> 290; ratchet ok; law +104 -43 lines; returned: 425305e25df9 (80 scenarios, a bare FAIL): its rows are b1/b2 builds other lanes hold, and its flower half is down to the items in flowing water; 425305e25df9 is still claimed and its file carries this run's line.

# This run, first task (closed): the item's move is `Entity.move`, and every body takes an id

The group (`118e3a1b70ae`, 4 scenarios: `sand_onto_rail`, `_slab`, `_torch`, `_rail-min`) was
"item: nature has it, the law never made it", then — after port-6 gave the law an item body — a
7e-4 slide and one item resting a step low. Both were one defect: the item's tick had no
`Entity.move`. It added the velocity and clamped a floor plane read from the cell under its own
centre, so it fell through a rail it only half overlapped (`sand_onto_rail-min`: the body's box
still reaches the stone beside the rail) and it could not be stopped sideways.

- **The move is the one mechanism**, not a second one: `items::tick` now takes `move_body`, the
  world's `Entity.move` (`SimWorld::swept_move`, the same call the falling block and the boat make),
  and finishes it with `basis::body::Moved` — `applies`, the position rule,
  `restituteMovementAfterCollisions` (the bounce row is that call with the block's restitution, still
  0 today, instead of a second vertical-only answer). `ItemBody::aabb` is
  `Aabb::from_bottom(position, 0.25, 0.25)`: `EntityType.ITEM`'s box.
- **The friction is the jar's own query**: `Entity.getBlockPosBelowThatAffectsMyMovement`
  (`basis::body::below_cell`) rather than the cell below the body's own cell.
- **Every body takes an id.** `Entity`'s constructor numbers it from `ServerLevel`'s one counter, and
  an item's rest gait is `(tickCount + id) % 4`: the falling block had no id, so the drop it left was
  numbered one early and moved on the wrong tick of four (`sand_onto_slab` parted at tick 39, exactly
  where its horizontal speed fell under 1e-5 and the gait took over).

Four `PASS` rose, none fell. `cargo test --release` green (the three tests that step `items::tick`
hand it their own plane as the world's move: the tick owns no collision of its own).

# This run, second task (open): the flowers, and what a shape event is worth

`425305e25df9` is the 80-row group whose signature is a bare `FAIL` (a run that printed no partings);
port-3 and port-9 both returned it, and the queue hands it out first because it is the largest. Its
rows are three defects and a build: the item body (b1, `port-2`), the mob tick (b2, `port-4`), the
pearl's yaw (b4), and the block drop's loot. The item body has landed, so I took the one part no
frontier row names — **the block's drop**, and with it the plant that drops it.

- **A plant's survival is a shape rule with no face.** `VegetationBlock.updateShape` asks
  `mayPlaceOn` on **every** change (`#supports_vegetation`: `#dirt`, `#mud`, `#moss_blocks`,
  `#grass_blocks`, and farmland — eleven blocks, transcribed in `neighbor.rs`), where a torch reads
  only the face below it. The rows are `cell::SurviveRule::Vegetation`, `survives_any_change`, and
  the ask in `WorldMut::can_survive`; the break and its drop were already there
  (`execute_update_or_destroy` → `cell_loot` → `pop_item`).
- **The flower family**: `cell::FLOWERS`, the 16 `FlowerBlock`s that keep `mayPlaceOn`
  (`CactusFlowerBlock` asks for a cactus, `WitherRoseBlock` for anything), whose loot table is the
  flower itself.
- Measured on `water_breaks_flowers` / `lava_breaks_flowers`: the 247 cells and the level's 1482
  draws (247 drops × the three `popResource` jitters) are nature's now. What still parts is **every
  dropped item, from the tick the water reaches it** (162 of them, ticks 20 to 24, on x): the jar
  pushes a body along a fluid's **flow** (`Entity.updateFluidInteraction` → `FluidState.getFlow`),
  and the law only drags it. That is the row the two scenarios wait for.

`item_wall_in_the_cell` (b1's, `port-2`'s) still parts at the same place it did: `ItemEntity.tick`
@139-218 defers to `Entity.moveTowardsClosestSpace` for a body a block has closed in on —
`Level.noCollision` on the box deflated by 1e-7, then the velocity × 0.75, the pushed axis set to
`±(0.1 + 0.2·nextFloat())` from the body's own random, `setPos`.

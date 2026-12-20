# Lane g1-contact-blocks — results

Scope: make the n1 contact-block scenarios PASS — honey, powder snow, sweet berry bush, scaffolding.
Worktree `D:/path-tracing-wt/g1-contact-blocks` (branch `g1-contact-blocks`). Never pushed.

## What rose

| scenario | verdict | what was unwired |
|---|---|---|
| `scaffolding_column_fall.txt` | PASS | `ScaffoldingBlock.onPlace` never scheduled the tick; `tick` always spawned a falling block where the jar distinguishes old-distance-7 (falls) from nearer (destroyBlock with drop) |
| `scaffolding_distance_relax.txt` | PASS | same onPlace gap — the placement's own scheduled tick never ran |
| `scaffolding_distance_relax-min.txt` | PASS | same |
| `honey_edge_slide.txt` | PASS | `HoneyBlock.entityInside`/`doSlideMovement` was wired only for the player (`core::inside_block` inline); boats and living bodies had no `checkInsideBlocks` walk for honey |
| `honey_edge_slide-min.txt` | PASS | same |
| `berry_bush_hurt.txt` | PASS | `SweetBerryBushBlock.entityInside` (stuck 0.8,0.75,0.8 + hurt) was wired only for the player; living bodies had no stick multiplier and no contact damage |
| `powder_snow_sink-min.txt` | PASS | `PowderSnowBlock.entityInside` stuck multiplier (0.9,1.5,0.9) was wired only for the player and falling blocks |

Judge: `INERT 8 PASS 554 FAIL 58; rose 7, fell 0` (from `PASS 550 FAIL 62; rose 3` at lane start
after the scaffolding commit).

## What is left, and the exact first parting

| scenario | first parting | what is missing |
|---|---|---|
| `powder_snow_sink.txt` | `cow#t0@22536.5,8,8.5: its random parts at tick 160: the law took 2 LCG steps fewer than nature` | The cow's y now matches (stuck multiplier wired through `travel_in`'s new `stuck` parameter). The remaining draw is the **freeze damage** at t160: when `ticks_frozen >= 140` and `tick_count % 40 == 0`, `LivingEntity` takes 1.0 freeze damage, which spends 2 draws of the body's own random (`apply_living_hurt`'s hurt sound). Mobs have no `ticks_frozen` field — the counter is not tracked outside `PlayerState`. |
| `berry_bush_pick.txt` | `player#t0@2056.5,1,6.5: parts at tick 14 on Inventory[1].count: nature 3 law 1` | The pick is wired (age reset, sound draw, item drops via `pop_item`, loot-table count roll on the `RandomSequences` stream `minecraft:harvest/sweet_berry_bush`). The remaining gap: pool 2 of `harvest/sweet_berry_bush` produces **one stack of a uniform 1-2 count**, but `spawn_item` hardcodes `count: 1` — a stack of 2 cannot be represented as one item body. Nature's pool 2 rolled count 2 (one body, count 2); the law drops two count-1 bodies or one count-1 body, so the picked-up inventory total differs. `Item.count` is unjudged; only the player's `Inventory[1].count` parts. |

## What changed

- `engine/law/src/sim.rs`:
  - `on_place`: added `CellState::Scaffolding` case scheduling `BlockTickKind::Scaffolding` at `place::SCAFFOLDING_TICK_DELAY`.
  - `run_block_tick` `BlockTickKind::Scaffolding`: new distance 7 with old distance 7 spawns a falling block carrying the **new** state; old distance under 7 calls `destroy_block(pos, true)` (drops items) — matching `ScaffoldingBlock.tick@44-98`.
  - `tick_boat`: added the `checkInsideBlocks` walk for `Inside::Honey` — `honey_is_sliding_down` → `honey_slide` → `honey_slide_effects` (two `nextInt(5)` draws of the level's random).
  - `tick_living`: hoisted `prev_pos`; computed the stuck multiplier on the fly from `climb::Surface::keep_of` over the body's box and passed it to `travel_in`; reset `fall` when stuck. Extended the post-move `checkInsideBlocks` walk to fire `growth::berry_hurts` → `apply_living_hurt(i, 1.0)` for `Inside::BerryBush { hurt: true }` and the honey slide for `Inside::Honey`.
  - `use_item_on`: added the `sweet_berry_bush` pick — pool 1 (age 3) one `pop_item`, pool 2 count rolled on the `RandomSequences` stream `minecraft:harvest/sweet_berry_bush`, sound pitch one `next_float` of the level's random, age written to 1 at flag 2.
- `engine/law/src/basis/body.rs`:
  - `travel_in` takes a new `stuck: Option<Vec3>` parameter: when present, the sweep takes `(*v).multiply(stuck)` as the wanted movement and `*v` is zeroed before restitution and drag — `Entity.move`'s opening (`stuckSpeedMultiplier` cuts the move, `setDeltaMovement(Vec3::ZERO)` spends the velocity). `travel_at` and the `mob.rs` caller pass `None`.
  - `honey_slide` in `block_hooks.rs`: `reset_fall_distance` is now always `true` — both bytecode branches converge at `@94` on `resetFallDistance()`; the port's comment had misread the first branch as resetting nothing.
- `engine/law/src/growth.rs`:
  - `berry_hurts`: the hurt condition was inverted — the jar hurts when `|dx| >= 0.003 || |dz| >= 0.003` (`entityInside@144-159`: `ifge` on either axis falls through to the hurt), the port had `< 0.003 && < 0.003`. Fixed to match the bytecode and `basis/meta.rs`'s `branch::berry_bush_hurt_delta`.
- `engine/law/tests/growth_witness.rs`: updated the `berry_hurts` witness to the jar's condition.
- `engine/law/src/mob.rs`: `travel_in` caller passes `None` for `stuck`.

## Map

Unchanged — the map already describes the support read (`place::scaffolding_state`), the stuck
multiplier row (`climb::Surface::keep_of`), and the contact-block family; this lane wires ports the
map already cites.

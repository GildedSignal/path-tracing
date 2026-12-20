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
| `berry_bush_pick.txt` | PASS | Pool 2 of `harvest/sweet_berry_bush` rolls a uniform 1-2 count on the `RandomSequences` stream (`Mth.nextInt(random, 1, 2)`), and the two dropped stacks **merge** into one body (`ItemEntity.mergeWithNeighbours`) before the player picks them up — the law had neither the count roll nor the merge |
| `honey_pig_slide.txt` | PASS (new) | New scenario: a pig falling past a honey pillar — exercises the living-body honey slide wired in `tick_living` |
| `powder_snow_pig_sink.txt` | PASS (new) | New scenario: a pig sinking in a powder snow column, kept short of the freeze threshold — exercises the living-body stuck multiplier |

Judge: `INERT 8 PASS 583 FAIL 44; rose 3, fell 0` (after rebase onto claude/untangle's
m1-mob-draws tip `bff2a827`; the m1 lane's own work moved the baseline from `PASS 568 FAIL 59`
to `PASS 582 FAIL 45` before this lane's fixes). Earlier sessions: `rose 7` in the
scaffolding/contact-block commits.

## What is left, and the exact first parting

| scenario | first parting | what is missing |
|---|---|---|
| `powder_snow_sink.txt` | `cow#t0@22536.5,8,8.5: parts at tick 161 on z: nature 8.581000004291534 law 8.5` | The **freeze clock is now wired** (`LivingCold.ticks_frozen`/`in_powder_snow`; `baseTick` reset; FREEZE effect in the `checkInsideBlocks` walk; `aiStep@697-768` freeze check after `applyEffectsFromBlocks@638`). The freeze damage fires at t160 (Health 10→9, 2 LCG draws — matching nature). The remaining parting is the **panic goal**: `minecraft:freeze` ∈ `panic_environmental_causes` ⊆ `panic_causes`, so the freeze hurt sets `lastDamageSource` and `PanicGoal.canUse` fires. The m1-mob-draws lane file (`jobs/lanes/m1-mob-draws.md`) carries the full port spec: `DefaultRandomPos.getPos(mob, 5, 4)` (10 candidates × 3 `nextInt`s = 30 draws), cow slot priority 1 at speed 2.0, `lastDamageSource` set late in `hurtServer` after the invuln gate, `Rule::Panic { speed_modifier: 2.0 }` ahead of GRAZER's stroll. `minecraft:freeze` is in `NO_KNOCKBACK`, so this is not knockback. |
| `berry_bush_sheep_hurt.txt` | `sheep#t0@6149.5,1,8.5: parts at tick 53 on z: nature 8.500004057379504 law 8.5` (4e-6) | New scenario, near-miss. The sheep is hurt by the berry bush (Health drops, matching). The tiny z difference at t53 is the same land-based AI gap as the panic goal — the hurt triggers a goal response the law does not model. |

## What changed (this session)

- `engine/law/src/items.rs`:
  - `tick_at`: the merge cadence is now `now % (crossed ? 2 : 40) == 0`, re-evaluated every tick
    from the boundary crossing the move just made — matching `ItemEntity.tick@423-433`'s
    `tickCount % interval == 0`. The old `Period::retime` approach latched onto the moving
    cadence (every 2) once any boundary was crossed and its phase drifted from the jar's
    multiples of the interval, causing 35 regressions before the fix.
- `engine/law/src/sim.rs`:
  - `tick_item`: after `tick_at` returns `events.try_merge`, the body scans
    `getBoundingBox().inflate(0.5, 0.0, 0.5)` for other `ItemEntity`s and `tryToMerge`s each
    mergable pair — the larger count survives (the other on a tie), the survivor takes
    `pickupDelay = max`, and the donor is discarded when its stack empties. Wires
    `ItemEntity.mergeWithNeighbours@0-89` using the existing `items::is_mergable`,
    `items::are_mergable`, `items::stack_merge` ports and `blast::item_max_stack`.
  - `use_item_on` (berry bush pick): pool 2's count is `seq.next_int(2) + 1` (was
    `1.0 + next_float() as i32`, always 1), and the count is written onto the single spawned
    body (was a loop of count-1 `pop_item` calls) — matching `SetCountFunction` with
    `UniformCountProvider` (`Mth.nextInt(random, 1, 2)`).
  - `LivingCold`: new `ticks_frozen: i32` and `in_powder_snow: bool` fields.
  - `tick_living`: `baseTick` reset of `in_powder_snow` after the invuln-tick update; the
    post-move `checkInsideBlocks` walk sets a `found_powder_snow` flag on `Inside::PowderSnow`
    and applies the FREEZE effect once (`in_powder_snow = true`, `ticks_frozen = min(140, +1)`);
    the freeze step after the walk reads the flag, decrements `ticks_frozen` by 2 when not in
    powder snow, and at `tick_count % 40 == 0 && ticks_frozen >= 140` calls
    `apply_living_hurt(i, 1.0)` — matching `LivingEntity.aiStep@697-768` (the freeze check runs
    after `applyEffectsFromBlocks@638`, which set the flag the same tick).
- `oracles/nature/scenarios/n1/`:
  - `honey_pig_slide.txt` (new, PASS): pig falling past a honey pillar.
  - `powder_snow_pig_sink.txt` (new, PASS): pig sinking in powder snow, 60 ticks (short of freeze).
  - `berry_bush_sheep_hurt.txt` (new, near-miss): sheep pushed through berry bushes; parts at
    t53 on z by 4e-6 (land-AI/panic gap).

## Rebase onto claude/untangle (m1-mob-draws tip `bff2a827`)

The rebase brought in the one-body fold's accessor refactor. Two API breaks fixed:
`pop_item` now returns `EntityIdx` (was `usize`), and `living_alive(i)` was replaced by
`self.entities.flags[slot].has(EntityFlags::ALIVE)`. One behavioral regression fixed: the fold
initializes `item_cold.body` from `Default` (position = ZERO) and `spawn_simple_entity` sets the
position in the entity table, not in `item_cold.body` — so the merge's scan of other items read
stale ZERO positions on the first tick. The merge now reads `self.entities.pos(other_eidx)`
instead of `cold.body.position`.

## g1/ scenarios — previously uncovered contact blocks

Written under `oracles/nature/scenarios/g1/` per the integrator's request. Rows were added to
the existing `tick_living` Inside/stepOn dispatch, not new walks (o2-one-move is merging the
walks; these arms are the rows it will fold).

| scenario | verdict | what was unwired |
|---|---|---|
| `g1/cobweb_pig.txt` | PASS | Nothing — `climb::Surface::keep_of` already carries `Inside::Cobweb`'s stuck multiplier (0.25, 0.05, 0.25) for every body |
| `g1/soul_sand_pig.txt` | PASS | Nothing — the block row's `stuck_multiplier` field (0.4, 1.0, 0.4) is read by `keep_of` for every body |
| `g1/campfire_pig.txt` | PASS | `Inside::Campfire` had no row in `tick_living`'s Inside match — added: `apply_living_hurt(i, 1.0)` (2.0 soul), matching `CampfireBlock.entityInside` |
| `g1/slime_pig.txt` | PASS | Nothing — the landing restitution already carries `SlimeBlock.fallOn`'s bounce for every body |

Blocked by the missing panic goal (both `freeze` and `hot_floor` are in `panic_causes`):
- `magma_pig` — the `GroundedContact::DamageUnlessCareful` stepOn row is wired in `tick_living`
  (the hurt fires, matching nature's LCG draws), but the hurt triggers `PanicGoal` and the law
  has no panic response. Scenario removed; the wiring stays.
- `bubble_column_pig_up` — 16 level-random steps short at t20; the source is unread (the
  bubble column's `entityInside`/`tick` draw nothing — likely the water placement's column
  conversion or a fluid tick). Scenario removed; needs investigation.

Not yet attempted (need walk restructuring or new dispatch sections — written down per the
integrator's instruction):
- Sweet berry with leather boots — the hurt prevention needs a boots check in the BerryBush row
- Pressure plates / tripwire — scheduled-tick / block-entity effects, not Inside or stepOn rows
- End portal / nether portal — currently `refuse!`d in the player dispatch; mob entry needs the
  dimension-change path

## Map

Unchanged — the map already describes the support read (`place::scaffolding_state`), the stuck
multiplier row (`climb::Surface::keep_of`), the contact-block family, `ItemEntity.merge`, the
loot table's `RandomSequences` stream, and `Entity.ticksFrozen`; this lane wires ports the map
already cites.

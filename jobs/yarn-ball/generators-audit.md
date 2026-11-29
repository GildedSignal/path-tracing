# Every table's generator

Base: `w6/witness` (`42896954`), branch `w9/param`, worktree `D:/path-tracing-wt/param`.
Scope: all **78** `.tsv` under `engine/law/tests/data` — **10,174 data rows** (comment lines
excluded), 10,263 non-blank lines, which is the yardstick's witness count.

The question for each table is the one the brief asks: are its columns a generator's parameters
(class 1), is its row-per-name an arm of a match in `engine/law/src` (class 2), or is the fact
already stated somewhere else (class 3)?

## 1. How a table was read (so the classifications can be checked)

For each table, three reads, in this order, all from the tree:

1. **the table**: its `#` header, its families (first column), and the shape of each family's
   columns;
2. **the decoder**: `grep -n include_str engine/law/tests/*.rs` gives the test function that reads
   it, and that function's body shows what each column becomes;
3. **the callee**: the law function the decoder calls — its signature and body.

The class follows from step 3 alone. Two traps that step 3 catches and the other two do not:

- **The tag `match` is usually in the test, not the law.** `cauldron_redstone.tsv` (20 families),
  `projectiles_redstone.tsv` (26), `world_items_vehicles.tsv` (38), `mounts_breath_void.tsv` (17),
  `movement_wired.tsv` (14), `player_elytra_damage.tsv` (25) each match on their tag to *decode
  columns*, then call a parameterised function per family. Counting tags calls them class 2;
  reading the callee calls them class 1. They are class 1.
- **An enum that classifies an input is a parameter; an enum whose variants run code is an arm.**
  `piston::BlockKind` (11 variants, `piston.rs:22`) is the first: `can_stick_to_each_other(a, b)`
  is one rule and `piston_stick.tsv`'s 4 rows are its combinations.
  `block_hooks::NonPlayerHookBlock` (11 variants, `block_hooks.rs:325`) is the second today.

Reproduce the census and the duplicate check:

```bash
# rows per table, and the total
perl -e 'my $t=0; for my $f (sort glob("engine/law/tests/data/*.tsv")){ open my $h,"<",$f; my $c=0;
  while(<$h>){ s/\r//; next if /^\s*$/ || /^\s*#/; $c++ } (my $b=$f)=~s{.*/}{}; $b=~s/\.tsv$//;
  printf "%-28s %5d\n",$b,$c; $t+=$c } print "TOTAL $t\n"'
# every data row of every table against every other table, tags stripped
perl -e '...'   # the two comparisons quoted in §4
```

## 2. One line per table, by rows

Class: **1** parameter rows, **2** arms, **3** duplicate. "Generator" is the function in
`engine/law/src` that the row's decoder calls and that computes the answer.

| table | rows | generator | class |
|---|---:|---|:--:|
| `sprint` | 4096 | `core::sprint` | 1 |
| `shapes` | 1024 | `basis::sweep::shapes` + `VoxelShape::intersects` | 1 |
| `mounts_breath_void` | 593 | `mounts::*`, `breath::tick_air`, `portal::{create_portal,find_closest_portal_position}`, `player::death::*`, `math::JavaRandom`, `apply_server_resource_event` | 1 |
| `projectiles_redstone` | 547 | `projectiles::*`, `redstone::{comparator,copper_bulb,daylight,target,torch,TickPriority}`, `basis::body::{launch,THROWABLE}` | 1 |
| `intersections` | 512 | `basis::ray::cells_along` | 1 |
| `rays` | 512 | `basis::ray::cells` | 1 |
| `world_items_vehicles` | 467 | `minecart::Minecart::{get_pos,get_pos_offs,tick}`, `items::*`, `block_hooks::{shulker_*,layered_cauldron_*,*_outline_aabb}`; **`HOOK_*` = 31 rows**, of which 22 drive `block_hooks::{evaluate_entity_inside,evaluate_step_on}` (4 more drive their guard helper `turtle_egg_can_destroy`, 3 pin shapes and constants) | 1 + **2** |
| `contact_crowd` | 400 | `entity_contact::{SpatialCrowdIndex,do_push,pushable_by,mojang_section_zy_key}` | 1 |
| `cauldron_redstone` | 326 | `block_hooks::{layered_cauldron_content_height,big_dripleaf_*,get_xz_offset,CauldronKind}`, `redstone::{observer,repeater,torch,TickPriority}` | 1 |
| `world_hooks` | 294 | `basis::body::bubble_column_contact`, `world_hooks::{weighted_or_binary_signal,pressure_plate_*,button_*,tripwire_*,bucket_*}` | 1 |
| `player_elytra_damage` | 280 | `elytra::*`, `effects::*`, `core::{hurt,fall_on}` | 1 |
| `movement_wired` | 270 | `core::{air_speed,tick}`, `player::GameType::by_id`, `attributes::*` | 1 |
| `portal_wire` | 112 | `portal_wire::{*}` — re-pins `mounts_breath_void` | **3** |
| `fluid_flow` | 85 | `fluid_flow::{relax,settle,spread_*,mask,...}` | 1 |
| `vehicles_wormholes` | 65 | `boat::*`, `portal::*`, `pearl::*` | 1 |
| `world_sim` | 63 | `law::tick`, `sim::SimWorld`, `fluid`, `piston`, `boat::tick`, `neighbor` | 1 |
| `rail_wire` | 46 | `rail_wire::*` | 1 |
| `growth` | 31 | `growth::{Rule,Draw,Ground,Light}` | 1 |
| `mining_destroy_speed` | 23 | `mining::{dig_speed_amplification,mob_effect_amplifier}` | 1 |
| `items_law` | 22 | `items_law::{item row, tool rule}` + `mining::evaluate_tool_rules` | 1 |
| `blast` | 21 | `blast::{exposure_in,damage}` | 1 |
| `falling` | 20 | `falling::*` + `basis::body::ITEM` | 1 |
| `core_food_ticks` | 19 | `core::tick_server_resources` | 1 |
| `combat_explosion` | 16 | `combat::living_knockback`, `explosion::*` | 1 |
| `boat_physics` | 15 | `boat::{tick_body,Boat,BoatBody}` | 1 |
| `boat_rider` | 15 | `boat::{clamp_rotation,position_rider_rotation}` | 1 |
| `landings` | 15 | `core::land` (through `law::tick`) | 1 |
| `contact_wide` | 13 | `entity_contact::{ContactEntity,SpatialCrowdIndex}` | 1 |
| `attributes` | 12 | `basis::scale::calculate` (from `attributes::movement_speed_value`) | 1 |
| `piston_progress` | 12 | `piston::MovingPiston::get_progress` | 1 |
| `contact_push` | 11 | `entity_contact::{do_push,push_pair}` | 1 |
| `core_sprint_steps` | 11 | `core::sprint` | 1 |
| `sensors` | 11 | `sensors::Sensor` (`sensors::row`) | 1 |
| `place_one_click` | 10 | `place::*` | 1 |
| `place_door_hinge` | 9 | `place::door_get_hinge` | 1 |
| `place_stairs` | 9 | `place::stair_get_state_for_placement` | 1 |
| `boat_dismount` | 8 | `boat::dismount_location` | 1 |
| `piston_trigger` | 8 | `piston::{trigger,trigger_event}` | 1 |
| `place_trapdoor` | 8 | `place::trapdoor_get_state_for_placement` | 1 |
| `contact_solid` | 7 | `entity_contact::can_be_collided_with` | 1 |
| `core_food_seeds` | 7 | `core::tick_server_resources` (seeds) | 1 |
| `core_sprint_states` | 7 | `core::sprint` (seeds) | 1 |
| `mining_destroy_block` | 7 | `mining::remove_block_write` + destroy log | 1 |
| `piston_resolve` | 7 | `piston::Resolver` | 1 |
| `place_slab_replace` | 7 | `place::slab_can_be_replaced` | 1 |
| `boat_mount` | 6 | `boat::can_mount` | 1 |
| `mining_reach` | 6 | `interact::is_within_block_interaction_range` | 1 |
| `place_scaffold_context` | 6 | `place::{scaffolding_supported,scaffolding_state}` | 1 |
| `boat_seats` | 5 | `boat::add_passenger_seat` | 1 |
| `core_knockback` | 5 | `apply_server_resource_event` | 1 |
| `mining_action_restricted` | 5 | `mining::block_action_restricted` | 1 |
| `place_ladder` | 5 | `place::ladder_get_state_for_placement` | 1 |
| `place_scaffold_shape` | 5 | `place::scaffolding_collision_shape` | 1 |
| `place_slab_state` | 5 | `place::slab_get_state_for_placement` | 1 |
| `boat_ground_friction` | 4 | `boat::get_ground_friction` | 1 |
| `contact_cram` | 4 | `entity_contact::push_entities` | 1 |
| `contact_team` | 4 | `entity_contact::pushable_by` | 1 |
| `core_flying_speed` | 4 | `core::air_speed` | 1 |
| `epsilons` | 4 | `math::equal` | 1 |
| `mining_can_destroy` | 4 | `mining::can_destroy_block` | 1 |
| `mining_exhaustion` | 4 | `mining::{add_exhaustion,cause_food_exhaustion}` | 1 |
| `mining_remove_block` | 4 | `mining::remove_block_write` | 1 |
| `piston_extended` | 4 | `piston::extended_progress` | 1 |
| `piston_stick` | 4 | `piston::can_stick_to_each_other` | 1 |
| `piston_stuck` | 4 | `piston::stuck_entity` | 1 |
| `boat_trig` | 3 | `math::{sin,cos}` + `boat::{seat,tick}` | 1 |
| `core_hurt_window` | 3 | `core::hurt` | 1 |
| `mining_durability` | 3 | `mining::item_mine_block_durability_cost` | 1 |
| `mining_tool_rules` | 3 | `mining::{evaluate_tool_rules,has_correct_tool_for_drops}` | 1 |
| `piston_entity` | 3 | `piston::move_collided_entities` | 1 |
| `place_door_state` | 3 | `place::door_get_state_for_placement` | 1 |
| `pearl_momentum` | 2 | `pearl` (`pearl.rs`, its own test module) | 1 |
| `piston_area` | 2 | `piston::movement_area` | 1 |
| `piston_base_fix` | 2 | `piston::fix_entity_within_piston_base` | 1 |
| `place_scaffold_state` | 2 | `place::scaffolding_state` | 1 |
| `boat_trace` | 1 | `boat::tick` (a trace, per-tick bits) | 1 |
| `piston_movement` | 1 | `piston::get_movement` | 1 |
| `place_door_signal_set` | 1 | `place::{door_set_placed_by,door_get_state_for_placement}` | 1 |

**Counts.** class 1: 77 tables, 10,062 rows. class 3: 1 table (`portal_wire`, 112 rows, whose rows
are class 1 in form — the same parameter rows, re-pinned). class 2: **one sub-table**, the 31 rows
of `HOOK_*` inside `world_items_vehicles.tsv`, of which 22 are arm rows through the two matches
(4 more go through their shared guard helper, 3 pin shapes and constants).

## 3. Ranked: the knots, by how many rows sit on how little generator

"Rows per generator" is rows ÷ the number of distinct functions in `engine/law/src` that compute
them. A large number with a **class 1** under it is good news: many points of one parameter space.
A large number with **no generator** is the knot.

| rank | table / sub-table | rows | generators | rows/gen | class | why it is where it is |
|---:|---|---:|---:|---:|:--:|---|
| 1 | `world_items_vehicles` `HOOK_*` | 22 | 2 | **11** | **2** | each row pins one `NonPlayerHookBlock` arm's guard; nothing computes, the arm *is* the code |
| 2 | `sensors` | 11 | 1 | 11 | 1 | the generator landed (`sensors::Sensor`, 8 columns); **the law's five files do not call it yet** — see §4 |
| 3 | `world_hooks` `BUTTON_*`/`PLATE_*`/`TRIPWIRE_*` | 107 | 6 | 17.8 | 1 | one function per block class (`button_*`, `pressure_plate_*`, `tripwire_*`) — the same behaviour `sensors.rs` names; not this lane's |
| 4 | `movement_wired` | 270 | 6 | 45 | 1 | 14 families over `core::{tick,air_speed}`; the tag match is the decoder |
| 5 | `mounts_breath_void` | 593 | 12 | 49 | 1 | 17 families, each a parameter grid (e.g. `jump_scale` 128 rows over one recurrence) |
| 6 | `cauldron_redstone` | 326 | 10 | 33 | 1 | 20 families over `block_hooks`/`redstone`; the cauldron is a `CauldronKind` parameter, not an arm |
| 7 | `projectiles_redstone` | 547 | 14 | 39 | 1 | 26 families over `projectiles`/`redstone` |
| 8 | `contact_crowd` | 400 | 1 | **400** | 1 | a frozen 400-body corpus against one crowd index — the best ratio in the tree, and it is *good*: one generator, 400 points |
| 9 | `sprint` | 4096 | 1 | **4096** | 1 | the 12 bits `core::sprint` reads, all 2¹² — the ideal class 1 |
| 10 | `shapes` | 1024 | 1 | 1024 | 1 | body × offset × 3 boxes against `basis::sweep` |

The ranking's headline is therefore the opposite of what the brief feared: **the mass is already
parameter rows**. The largest generator in the law is `core::sprint` (4,096 rows, one function) and
the largest *unparameterised* thing is 31 rows. What remains to do is not a fold of rows into
generators — it is (a) the one class-2 sub-table, (b) the class-3 re-pin, and (c) `sensors.rs`
being adopted at its five call sites, which is `w8/sensor-trunk`/`w9/sensor-entry`'s.

## 4. Class 2: what the arms are, and what the generator needs

### 4.1 `world_items_vehicles.tsv` `HOOK_*` — 22 arm rows over 12 blocks (the knot this lane takes)

`block_hooks::evaluate_entity_inside` (`block_hooks.rs:528`) has 7 arms and
`evaluate_step_on` (`:600`) has 4. Every arm is the same shape:

```
if <guard over (entity kind, context flags)> { <action> } else { NoOp }
```

and the two functions are byte-identical boilerplate around that shape. What the rows have in
common as behaviour: **a hook is a guard and an action, and the block class only selects which
guard reads which facts.** Its parameters, one row per hook:

| parameter | values seen in the arms |
|---|---|
| stage | `entityInside`, `stepOn` |
| entity match | any of the 13 `HookEntityKind`, with `Bee{has_poison}`, `Item{non_empty}` refinements |
| context flags read | `is_server_level`, `peaceful_difficulty`, `mob_griefing`, `stepping_carefully`, `entity_intersects_suck_aabb`, `detector_has_minecart`, `shrieker_has_player_source`, `random_hit_chance` |
| action | `DestroyBlock{drop}`, `PoisonBee`, `HopperTryMoveItems`, `DetectorRailCheck`, `SculkScheduleVibration`, `SculkShriek{delay,try_warn}`, `SetRedstoneOreLit{flags}`, `TurtleEggDecrease{eggs,flags}` |

A new hook becomes a row; today it is an arm (and a `NonPlayerHookBlock` variant). §5 does it.

### 4.2 The three candidates the brief named, and what they turned out to be

| candidate | verdict | evidence |
|---|---|---|
| `sensors.tsv` | **class 1** — the generator already exists | 11 rows × 9 columns are `sensors::Sensor`'s fields (`sense`, `map`, `face`, `support`, `press`, `release`, `flags`, `feedback` + provenance); `sensors.rs` was written by `w6/sensors`. Adding a sensor is a row. The residue is that the law still runs five per-class files (`world_hooks`, `redstone::{observer,daylight,target}`, `block_hooks::detector_rail_*`) and `sensors::` has no caller outside its witness — **adoption**, and it belongs to the sensor lanes |
| `shapes.tsv` | **class 1** | 1,024 rows of 31 typed columns (body box, offset, three boxes, expected delta, intersects flag) into `basis::sweep::shapes` and `VoxelShape::intersects`; nothing in it is a name |
| `attributes.tsv` | **class 1** | 12 rows of `(base, sprinting) → bits`; the JVM's ordering is the generator's parameter, `basis::scale::calculate(…, Order::JavaMap)`, and `attributes.rs` already lost its hand-written map emulation to it ([`inventory.md`](inventory.md)) |
| `world_hooks.tsv` | **class 1** | 171 `BUBBLE` rows are a 4-parameter sweep of `basis::body::bubble_column_contact(state, world, pos, drag, intersects)`; the 107 button/plate/tripwire rows are the sensor facts `sensors.tsv` cites as provenance; 15 `BUCKET_*` rows go through `world_hooks::bucket_empty_contents`, which reads `state.rules()` — data, not a name |

### 4.3 The class-2 that is *not* this lane's, named so the integrator can hand it out

`world_hooks.tsv`'s 107 sensor rows and `sim.rs`'s `BlockTickKind` dispatch (6 variants, arms per
block kind) are the same knot `sensors.rs` already untied: one `Sensor` row and one cell tick.
`w8/sensor-trunk` and `w9/sensor-entry` own it. `cauldron_redstone.tsv`'s `CAULDRON_INSIDE` (24
rows) sits on `CauldronKind` (2 variants) and is a rule, not an arm.

## 5. Class 3: the duplicates, measured

Two comparisons, both run over every table against every other (tags stripped, whitespace
normalised):

1. **identical data rows across tables:** 0 pairs.
2. **identical rows ignoring the leading tag:** one pair — `mounts_breath_void.tsv` ↔
   `portal_wire.tsv`, **112 rows, 112 distinct**. `portal_wire.tsv` is 112/112 rows a re-tag:

```
portal        flat -64 319 384 X 100 64 -200 100,64,-200 20 6412924546858921
PORTAL_BUILD  flat -64 319 384 X 100 64 -200 100,64,-200 20 6412924546858921
```

   Its own header says so: "every jar-witnessed `createPortal` row of `mounts_breath_void.tsv`,
   re-run". The claim it adds is *which world implementation* ran, not a new fact — and the
   expected columns are the same bits.

3. **within a table:** `shapes.tsv` lines 517 and 917 are one identical 31-field row;
   `world_items_vehicles.tsv` lines 336–355 are ten adjacent identical pairs
   (`OFFSET_BLOCK sulfur_spike BASE UP` twice, `… TIP_MERGE UP` twice, one pair per part × face).

### Proposed deletions — **not done here** (no witness row may move in this lane)

| proposal | rows | why it is safe | who |
|---|---:|---|---|
| `world_items_vehicles.tsv` 336–355: drop the ten duplicate twins (keep one of each pair) | −10 | the row is byte-identical to its neighbour; the decoder asserts the same value twice | needs the owner of `OFFSET_BLOCK`'s witness; the row-count guard at `jar.rs:6858` moves with it |
| `shapes.tsv`: drop line 917 or 517 | −1 | identical 31-field row; the sweep is deterministic | needs `basis::sweep`'s owner |
| `portal_wire.tsv`: let `portal_wire_witness.rs` read `mounts_breath_void.tsv`'s `portal`/`poi` families instead of the re-pinned copy | −112 (one fact held once, ES 1/24) | the 112 rows are the same bits; the second file's only added content is *which world* ran, which is a test parameter, not a row | the portal lane — the shape of the change is: `portal_wire.tsv` keeps `PORTAL_BUILD`'s *world* column and drops the duplicated expectations |

I did not touch any of the three: the brief forbids moving a witness row, and each of these needs
its owner's suite to be re-run on the change.

## 6. The conversion this lane landed

The eleven `NonPlayerHookBlock` arms in `block_hooks::evaluate_entity_inside` / `evaluate_step_on`
became two `&[Fire]` row tables (`INSIDE`, `STEP_ON`) and one evaluator, with the 31 witness rows
untouched and the two public entry points keeping their signatures. Measured: **code lines
18122 → 18084 (−38), raw 25867 → 25865 (−2)**, witnesses unchanged at 10,263 rows in 78 tables,
`--lib` 69 green, all 13 law targets 191 green, and a throwaway differential of **506,880**
(block field × entity × context) points proving the new table answers exactly what the old arms
answered. Full record: [`param.md`](param.md) §4–§5.

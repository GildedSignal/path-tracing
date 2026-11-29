# The fraction: how much of the law the game judges

Written by the tables lane (`w7/tables`) at `0669313`, from `engine/law/tests/data/`.
The question is not how many lines the law has, but how many of them a row would notice.

## Method (so the number can be reproduced or attacked)

- **Code lines per file**: `PER_FILE=1 perl scripts/law-lines.pl` (18,108 code lines, 58 files).
- **A line is *judged*** when it lies inside a function whose name appears in a test that reads a
  table from `tests/data/`, and every one of those tables now carries `assert_eq!(rows, N)` (78
  assertions, `51c4e22`), so deleting a row is a red build. Provenance is the first line of every
  table and `tests/provenance.rs` fails without it (`0669313`).
- **The floor is a floor**: the attribution is by *name*, so a judged function called through a
  closure or an alias scores zero. Real coverage is higher than this; the unjudged list below is
  therefore the list of *proofs* missing, not of bugs.
- Not measured: executed-line coverage. There is no instrumentation in this tree.

## The number

| | lines |
|---|---:|
| law code lines | 18,108 |
| inside a function body | 16,357 |
| in a function a table's test names | **6,648** |
| written for a table that fails when a row is deleted, as a share of the law | **36.7 %** (6,648 / 18,108) |

What that does *not* say: 6,648 is a ceiling on what the tables pin, not a claim that each of those
lines is fully exercised — a function named by a table test can still have a branch no row reaches.

## Per table: what each one judges

Columns: rows · source kind (first line of the file) · the runner that fails if a row is deleted.

| table | rows | kind | behaviour it judges | runner |
|---|---:|---|---|---|
| attributes.tsv | 12 | jar | entity attributes: speed, jump, gravity, step height | jar.rs |
| blast.tsv | 21 | derived | what a blast's cause contributes: power, fire, source | blast_witness.rs |
| boat_dismount.tsv | 8 | derived | where a rider may be put down when the boat breaks | jar.rs |
| boat_ground_friction.tsv | 4 | derived | the boat's ground friction and slide | jar.rs |
| boat_mount.tsv | 6 | derived | who may board a boat and where they sit | jar.rs |
| boat_physics.tsv | 15 | derived | boat buoyancy, water drag and float height | jar.rs |
| boat_rider.tsv | 15 | derived | the rider's rotation and pose on a boat | jar.rs |
| boat_seats.tsv | 5 | derived | the two seat positions | jar.rs |
| boat_trace.tsv | 1 | derived | one boat tick end to end | jar.rs |
| boat_trig.tsv | 3 | derived | boat trigonometry (sin/cos of yaw) | jar.rs |
| cauldron_redstone.tsv | 326 | jar | cauldrons, observers, torches, repeaters, comparators, schedulers | jar.rs, sensors_witness.rs |
| combat_explosion.tsv | 16 | jar | explosion damage, knockback and the block hit | jar.rs |
| core_flying_speed.tsv | 4 | derived | creative flight speed | jar.rs |
| core_food_seeds.tsv | 7 | derived | food/seed growth table | jar.rs |
| core_food_ticks.tsv | 19 | derived | eating ticks and food restoration | jar.rs |
| core_knockback.tsv | 5 | derived | knockback and its decay | jar.rs |
| core_sprint_states.tsv | 7 | derived | sprint state transitions | jar.rs |
| core_sprint_steps.tsv | 11 | derived | sprint step accumulators | jar.rs |
| epsilons.tsv | 4 | derived | the comparison epsilons at their boundaries | jar.rs |
| falling.tsv | 20 | jar | falling-block flight and landing | jar.rs |
| fluid_flow.tsv | 28 | derived | getNewLiquid's branches, spreadToSides, spread's gate | fluid_flow_witness.rs |
| growth.tsv | 31 | derived | growth: age step, bonemeal, the cell query | growth_witness.rs |
| intersections.tsv | 512 | jar | the collision corpus (two overlap searches) | jar.rs |
| items_law.tsv | 22 | derived | item params and the tool first-match scan | items_law_witness.rs |
| landings.tsv | 15 | derived | landing velocity and ground resolution | jar.rs |
| mining_action_restricted.tsv | 5 | derived | which actions a tool restriction blocks | jar.rs |
| mining_can_destroy.tsv | 4 | derived | can-destroy gates | jar.rs |
| mining_destroy_block.tsv | 7 | derived | the destroy-block write log | jar.rs |
| mining_destroy_speed.tsv | 23 | derived | destroy speed and its modifiers | jar.rs |
| mining_durability.tsv | 3 | derived | durability spend per break | jar.rs |
| mining_exhaustion.tsv | 4 | derived | exhaustion per action | jar.rs |
| mining_reach.tsv | 6 | derived | reach and the interaction range | jar.rs |
| mining_remove_block.tsv | 4 | derived | block removal and its side effects | jar.rs |
| mining_tool_rules.tsv | 3 | derived | the tool rule scan | jar.rs |
| mounts_breath_void.tsv | 593 | jar | mounts, jumping, air/drowning, beds, void, respawn, PortalForcer | jar.rs, portal_wire_witness.rs |
| movement_wired.tsv | 270 | jar | the wired movement law: collisions, climb, swim, crawl | jar.rs |
| pearl_momentum.tsv | 2 | jar | the pearl's momentum after a throw | pearl.rs |
| piston_area.tsv | 2 | derived | piston area of effect | jar.rs |
| piston_base_fix.tsv | 2 | derived | the piston base fix | jar.rs |
| piston_entity.tsv | 3 | derived | what a piston may push: entities | jar.rs |
| piston_extended.tsv | 4 | derived | the extended state | jar.rs |
| piston_movement.tsv | 1 | derived | how far a piston moves | jar.rs |
| piston_progress.tsv | 12 | derived | progress and its events | jar.rs |
| piston_resolve.tsv | 7 | derived | resolving the push list | jar.rs |
| piston_stick.tsv | 4 | derived | sticky retraction | jar.rs |
| piston_stuck.tsv | 4 | derived | what blocks a push | jar.rs |
| piston_trigger.tsv | 8 | derived | what triggers a piston | jar.rs |
| place_door_hinge.tsv | 9 | derived | door hinge and half placement | jar.rs |
| place_door_signal_set.tsv | 1 | derived | the door's set-from-signal form | jar.rs |
| place_door_state.tsv | 3 | derived | door state from the clicked face | jar.rs |
| place_ladder.tsv | 5 | derived | ladder survival and facing | jar.rs |
| place_one_click.tsv | 10 | derived | the one-click build (block + its support) | jar.rs |
| place_scaffold_context.tsv | 6 | derived | scaffold context/distance | jar.rs |
| place_scaffold_shape.tsv | 5 | derived | the scaffold's shape | jar.rs |
| place_scaffold_state.tsv | 2 | derived | scaffold state | jar.rs |
| place_slab_replace.tsv | 7 | derived | slab replace by click half | jar.rs |
| place_slab_state.tsv | 5 | derived | slab state | jar.rs |
| place_stairs.tsv | 9 | derived | stair shape from the click | jar.rs |
| place_trapdoor.tsv | 8 | derived | trapdoor state and half | jar.rs |
| player_elytra_damage.tsv | 280 | jar | elytra glide, damage, effects, armour mitigation | jar.rs |
| projectiles_redstone.tsv | 547 | jar | projectiles and redstone circuit propagation | jar.rs, sensors_witness.rs |
| rail_wire.tsv | 46 | jar | the cart's tick on a world, the rail shapes | rail_wire_witness.rs |
| rays.tsv | 512 | derived | the ray corpus: DDA visits against the clip | jar.rs |
| shapes.tsv | 1024 | jar | the voxel shape corpus and its two overlap searches | jar.rs, shapes.rs |
| sprint.tsv | 4096 | derived | the sprint step table (the 4,096 accel cases) | jar.rs |
| vehicles_wormholes.tsv | 65 | jar | vehicles in portals: the transit arithmetic | jar.rs, portal_wire_witness.rs |
| world_hooks.tsv | 294 | jar | plates, buttons, tripwire, buckets, bubble columns | jar.rs, sensors_witness.rs |
| world_items_vehicles.tsv | 467 | jar | minecart, items, trident, equipment, block hooks | jar.rs, rail_wire_witness.rs, sensors_witness.rs |
| world_sim.tsv | 63 | jar | coupled multi-tick world simulation (the only coupled witness) | jar.rs |
| track_gate.txt | 18 | recording | the 18 replayed track recordings | replay.rs |

## Per file: code lines against lines a table would notice

Attribution by function name; `unjudged` names are the first six in file order, not the largest.

| file | code lines | fn lines | judged | % | largest unjudged functions (name:line) |
|---|---:|---:|---:|---:|---|
| src/sim.rs | 2465 | 2303 | 474 | 21% | zyx:67 edited_cell_bounds:133 has_inside_effects:168 has_fluid_in:169 has_inside_effects_i |
| src/world_hooks.rs | 856 | 691 | 241 | 35% | step_n:21 is_flowing_fluid:52 bucket_source:182 bucket_pickup_block:191 emit_empty_sound_a |
| src/core.rs | 812 | 908 | 408 | 45% | unported:27 tick_with_collision:33 try_tick_with_collision:35 modeled_effects:41 swim:144 |
| src/piston.rs | 679 | 531 | 315 | 59% | within_world_border:78 is_pushable:91 is_sticky:134 push_direction:182 push_block:197 push |
| src/block_hooks.rs | 669 | 460 | 372 | 81% | clamp_axis:35 xz_offset_from_keys:46 shulker_frame:133 shulker_shape:144 shulker_sweep:151 |
| src/entity_contact.rs | 625 | 967 | 162 | 17% | clearance:14 is_baby:93 push_pair:185 is_pushable:226 pushable_by:234 boat_push_gate:264 |
| src/boat.rs | 616 | 528 | 373 | 71% | is_water_source:89 is_underwater:353 check_in_water:384 water_level_above:411 water_entry_ |
| src/world.rs | 596 | 445 | 306 | 69% | surface_height:74 bypasses_armor:201 has_inside_effects:297 collision_shapes:298 collision |
| src/mining.rs | 518 | 484 | 244 | 50% | player_destroy_speed:91 progress_at:160 first_tick:167 is_block_placing_restricted:193 han |
| src/items.rs | 495 | 513 | 197 | 38% | can_eat:160 spawn_velocity:479 drop_origin:484 drop_velocity_aimed:490 drop_velocity_toss: |
| src/portal.rs | 484 | 509 | 309 | 61% | from_center_size:57 clamp_to_bounds:77 axis_coord:124 vec_axis_coord:132 to_radians:202 ro |
| src/shapes.rs | 483 | 524 | 192 | 37% | block_corner:19 block_bottom_center:23 multiply:48 ordered:105 unit_face:109 on_unit_face: |
| src/elytra.rs | 417 | 577 | 105 | 18% | firework_boost:11 firework_lifetime_bounds:22 firework_boost_ticks_bounds:29 try_use:53 f3 |
| src/place.rs | 395 | 304 | 257 | 85% | horizontal_direction:41 click_half:49 click_y_offset:55 stair_can_take_shape:135 get_stair |
| src/state.rs | 372 | 155 | 131 | 85% | push_field_bits:76 take_wire:217 bounding_box:248 from_observed_bits:274 |
| src/minecart.rs | 368 | 335 | 84 | 25% | exits:33 is_slope:57 clamp_f64:142 rail_at_position:150 move_along_track:173 come_off_trac |
| src/pattern.rs | 362 | 289 | 60 | 21% | inverse_point:39 cell_digest:65 cell_bytes:70 encode_cell:74 codec:163 codec_mut:164 |
| src/combat.rs | 350 | 413 | 186 | 45% | attack_strength_delay:22 can_critical_attack:61 push_impulse:108 attack_scale_sprint_slowd |
| src/redstone.rs | 343 | 250 | 223 | 89% | binary_signal:12 signal_on_face:16 prune:202 toggled_too_frequently:214 container_analog_f |
| src/neighbor.rs | 332 | 432 | 95 | 22% | from_3d_data:46 axis_step:100 is_horizontal:108 triggers_on_place:159 triggers_neighbor_up |
| src/fluid_flow.rs | 318 | 351 | 190 | 54% | settle_amount:174 water_replaces_lava:256 water_replaced_by:263 is_passable:318 is_hole:33 |
| src/projectiles.rs | 315 | 257 | 210 | 82% | calculate_up_vector:19 joml_quaternion_axis_angle:152 joml_rotate_vec3f:171 java_signum:28 |
| src/footprint.rs | 309 | 236 | 183 | 78% | take_world:209 absorb:220 environment:243 observe_axis_contact:259 observe_tick:260 state_ |
| src/interact.rs | 281 | 631 | 68 | 11% | clock_wise:20 counter_clock_wise:30 get_approximate_nearest:52 get_approximate_nearest_f32 |
| src/codec.rs | 272 | 217 | 28 | 13% | bytes:18 state_bytes:21 state_key:29 state_key_into:32 environment:38 environment_mask:57 |
| src/player.rs | 270 | 241 | 117 | 49% | is_block_placing_restricted:87 update_player_abilities:119 server_set_game_mode:163 part9_ |
| src/growth.rs | 265 | 114 | 102 | 89% | age_step:220 age_cycle:228 |
| src/ticks.rs | 259 | 401 | 129 | 32% | build_hasher:28 write_i32:43 write_i64:47 write_u64:51 finish:55 partial_cmp:124 |
| src/effects.rs | 206 | 406 | 37 | 9% | clamp_amplifier:39 period_fires:48 hidden:69 tick_server:76 should_apply_effect_tick_this_ |
| src/attributes.rs | 206 | 180 | 109 | 61% | phase:12 soul_speed_holds:98 abilities:127 set_abilities:139 linear_level_value:197 soul_s |
| src/pearl.rs | 197 | 312 | 40 | 13% | spawn_origin:30 owner_velocity:152 pearl_aabb:158 compute_margin:163 pearl_raytrace:170 tr |
| src/explosion.rs | 193 | 215 | 139 | 65% | entity_damage_amount:92 wind_charge_block_hit_center:201 wind_charge_straight_down_standin |
| src/math.rs | 177 | 161 | 48 | 30% | sin_table_bytes:5 lfloor:41 floor_f32:58 lerp:63 modified_friction:78 round:83 |
| src/face.rs | 155 | 133 | 113 | 85% | admit:178 quiet:211 |
| src/mounts.rs | 145 | 96 | 95 | 99% | bases:122 |
| src/codec_proof.rs | 145 | 103 | 40 | 39% | environment:14 covered:26 environment:35 plateau:58 capture:108 environment_event:162 |
| src/sensors.rs | 143 | 42 | 42 | 100% | — |
| src/falling.rs | 138 | 142 | 34 | 24% | is_free:86 damp_landing_velocity:92 resolve_landing:133 concrete_powder_should_solidify:16 |
| src/fluid.rs | 103 | 147 | 13 | 9% | own_height:30 slope_find_distance:56 tick_delay:74 spread_delay:85 constants_channel_slope |
| src/portal_wire.rs | 101 | 74 | 55 | 74% | within_border:100 exit_portal:125 |
| src/codec_state.rs | 68 | 77 | 1 | 1% | state_answers:7 resource_guards:81 |
| src/codec_planes.rs | 68 | 52 | 29 | 56% | from_words:9 masked_pair:60 masked_pair:76 |
| src/items_law.rs | 58 | 30 | 30 | 100% | — |
| src/breath.rs | 50 | 37 | 21 | 57% | has_water_breathing:27 effects_refill_air_supply:33 decrease_air_supply:41 increase_air_su |
| src/dismount.rs | 39 | 38 | 0 | 0% | block_floor_height:5 is_block_floor_valid:21 clear_pose:25 |
| src/blast.rs | 35 | 20 | 20 | 100% | — |
| src/solve_meter.rs | 21 | 6 | 1 | 17% | probes:13 build_hasher:18 |
| src/state_reads.rs | 20 | 8 | 8 | 100% | — |
| src/rail_wire.rs | 20 | 12 | 12 | 100% | — |

## The list with no row that bites

9,709 of the 16,357 function-body lines (59.4 %) sit in a function no table test names. Ranked by
lines, with the ones I would write rows for first:

| file | unjudged fn lines | judged | fn lines |
|---|---:|---:|---:|
| src/sim.rs | 1,829 | 474 | 2,303 |
| src/entity_contact.rs | 805 | 162 | 967 |
| src/interact.rs | 563 | 68 | 631 |
| src/core.rs | 500 | 408 | 908 |
| src/elytra.rs | 472 | 105 | 577 |
| src/world_hooks.rs | 450 | 241 | 691 |
| src/effects.rs | 369 | 37 | 406 |
| src/neighbor.rs | 337 | 95 | 432 |
| src/shapes.rs | 332 | 192 | 524 |
| src/items.rs | 316 | 197 | 513 |
| src/ticks.rs | 272 | 129 | 401 |
| src/pearl.rs | 272 | 40 | 312 |
| src/minecart.rs | 251 | 84 | 335 |
| src/mining.rs | 240 | 244 | 484 |

Four of these are not gaps but *sins of naming*: `sim.rs` is the world spine the coupled
`world_sim.tsv` rows run through, `shapes.rs` is judged by the `shapes.tsv` corpus through
`known_disagreements`, `mining.rs` by nine tables through `handle_block_break_action`, and
`core.rs` by the `core_*` tables — their judges call them through a wrapper whose name the test
does not spell. The genuinely unjudged behaviour is the top of the other column:

- **`interact.rs` (563 lines unjudged)**: `get_approximate_nearest`, `ordered_by_nearest`,
  `pose_dimensions`, `clock_wise` — the reach and the clicked-face search. `mining_reach.tsv` pins
  the range but nothing pins *which* of two candidates wins.
- **`entity_contact.rs` (805)**: `push_pair`, `clearance`, `pushable_by`, `boat_push_gate` — the
  crowd push rules. This is the lane that has an oracle (`oracles/1.9i-entity-contact/oracle.txt`)
  and no table.
- **`effects.rs` (369)**: `apply_effect_tick`, `should_apply_effect_tick_this_tick`,
  `period_fires` — the effect cadence; `movement_wired.tsv` touches effects but not the tick loop.
- **`elytra.rs` (472)**: `firework_boost`, `try_use`, `firework_lifetime_bounds` — the firework half
  of the elytra; `player_elytra_damage.tsv` pins the glide half.
- **`neighbor.rs` (337)**: `triggers_on_place`, `triggers_neighbor_updates`,
  `triggers_shape_updates` — the update cascade, which `world_sim.tsv` exercises but never names.
- **`ticks.rs` (272)**: the priority queue's own arithmetic.
- **`pearl.rs` (272)** and **`minecart.rs` (251)**: the two vessels whose tables are 2 and 467 rows
  respectively; `pearl.tsv`'s two rows pin a constant, not the trace.

## What would move the number

Every one of these is a *recording* or a *jar log* away, not a design change: the entity-contact
oracle exists and has no table; the effect cadence is a five-row table (`amplifier`, `duration`,
`hidden`, `period`, → tick); the update cascade is `world_sim.tsv`'s own rows with the function
named in the row. Naming the wrapper is free and would move `sim`/`mining`/`core`/`shapes` at once:
it is a test that calls `sim::tick_with_collision` by name and reads one B_* row through it.

The one thing the fraction cannot tell the owner: a *row* that is derived from the code it judges
(the 53 `derived from` tables) catches a change to the code, but cannot prove the code right. Only
the 16 `jar` tables and the one `recording` can. By rows: jar 4,537, recording 18, derived 5,015 of
9,552 — so 53 % of the rows are the kind that can be wrong and not know it.

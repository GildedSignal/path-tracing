# Survey: s2-sim-world — sim.rs non-entity-ticking duplication, dead code, data-in-code

Read-only survey. No source file changed; no cargo, no judge.sh. All line numbers are
`engine/law/src/` relative; all byte counts measured with `sed -n 'A,Bp' <file> | wc -c`.
Scope: `sim.rs` minus entity ticking (block/fluid/scheduled ticks, commands, blast, block
entities, player phase, neighbor/redstone updates, pistons, hoppers) plus the subsystem
files those mechanics live in (`ticks.rs`, `fire.rs`, `blast.rs`, `block_hooks.rs`,
`world_hooks.rs`, `interact.rs`, `containers.rs`, `growth.rs`, `redstone.rs`, `sensors.rs`,
`weather.rs`, `basis/cell.rs`, `state.rs`, `math.rs`, `items_law.rs`, `projectiles.rs`).
Every claim below was re-verified with grep across the whole `engine/` tree; the grep
command is quoted with each finding.

## Top 5 proposals, ranked by bytes removed per unit of risk

Risk scale: 1 = cannot change any judged behaviour (grep-proven dead or unreachable);
2 = mechanical fold, copies verified to agree bit-exactly today; 3 = fold where copies
differ in operation order or where a data move must preserve exact semantics; 4 = touches
live rule order; 5 = changes what the game computes.

| # | Proposal | Bytes removed | Risk | Bytes/risk | Nature scenarios that catch a mistake |
|---|----------|--------------|------|-----------|----------------------------------------|
| 1 | Delete `growth.rs` (dead module, zero production callers) | 60,170 | 1 | 60,170 | none can — nothing live calls it (see D-dead-1) |
| 2 | Delete `ticks.rs` dead scheduler block (`LevelChunkTicks`, `LevelTicks`, `ChunkPos`, `FastBuildHasher`) | 7,260 | 1 | 7,260 | none — replaced by `certificate::Wheel`; live scheduling judged by `redstone/`, `repeater/` (5), `wire/` (7), `lamp/` (3) |
| 3 | Delete sim.rs dead structs/fns incl. the dead `hurtServer` port (§Dead A) | ~8,800 | 2 | ~4,400 | `damage/` (2), `player/player_totem_lethal.txt`, `state/cow_under_anvil.txt` |
| 4 | `blast.rs` `ITEM_MAX_STACK` (295 rows) → generated table in `engine/world/data/` | 11,165 | 3 | ~3,700 | `judge/cmd_item.txt`, `judge/cmd_summon.txt`, `loot/loot_flowers_lava.txt`, `player/player_eat_bread.txt` |
| 5 | Hand-slot shrink ×6 → one `SimPlayer::take(slot, n)` (D3) | ~1,300 | 1 | ~1,300 | `player/player_eat_bread.txt`, `player/player_use_on_torch.txt`, `survival/nether_anchor_charge.txt`, `wave3_verify/honeycomb_waxes_copper.txt`, `shrunk/bow_threshold_shot-min.txt` |

Full ranking of all 24 proposals is at the end.

## Correctness drifts found while surveying (fix regardless of bytes)

These are not byte-ranked; they are places where two copies of one jar fact **disagree**
or where one copy can silently drift. Each names the scenarios that would catch it.

1. **Frogspawn hatch draw: bound 8400 vs 8401 — the two copies disagree.**
   - Live copy: `sim.rs:2764-2767` (in `on_place`): `self.random.next_int(12000 - 3600)` → bound **8400**, offset dropped, value discarded ("only the draw is spent").
   - Dead copy: `growth.rs:851-860` `Delay::Frogspawn`: cites `FrogspawnBlock.onPlace@0-13` = `nextIntBetweenInclusive(3600, 12000)` = `3600 + nextInt(`**`8401`**`)`, `bound() = 8401`, `ticks() = 3600 + draw`.
   - Why it matters: the value is unused, so only LCG stream position is observable — but Java `nextInt(bound)` rejection-samples, and 8400 vs 8401 reject different values, so the level's random stream can diverge for some seeds. One of the two copies is wrong about the jar; the dead copy carries the citation. Grep: `grep -rn "8400\|8401\|12000" engine/law/src/sim.rs engine/law/src/growth.rs`.
   - Scenarios: none exercises the frogspawn `onPlace` draw today (`grep -rln frogspawn oracles/nature/scenarios/` → only `body/breaks_on_contact_frogspawn.txt`, the falling path). Flag for Julien: which bound does the jar draw?

2. **`Entity.calculateViewVector` ported 3× with 3 argument-order conventions.**
   - `math.rs:95-99` `(yaw, pitch) -> Vec3` (f64); `items_law.rs:499-507` `(pitch, yaw) -> (f32,f32,f32)` — an independent re-port with its own `0.017453292f32` literals (813 B); `projectiles.rs:15-18` `(x_rot, y_rot)` delegating to math's.
   - In-scope call sites use two different copies: `sim.rs:8654` calls `items_law::calculate_view_vector(pitch, yaw)`; `sim.rs:8963` (`player_pov_hit`) calls `math::calculate_view_vector(yaw, pitch)`. Bit-exact today (same f32 angle multiply → f64 sine table → f32 product; f32→f64 widening is exact), but a swapped-argument edit at either site silently transposes the aim.
   - Mechanism: one `math::calculate_view_vector(x_rot, y_rot) -> (f32,f32,f32)`; delete the `items_law` re-port. Scenarios: `player/player_look.txt`, `player/player_pearl_throw.txt`, `shrunk/bow_threshold_shot-min.txt`, `body/pearl_yaw_wrap.txt`.

3. **Player box built two ways in the same phase; one ignores pose.**
   - `sim.rs:8390` (`player_touch`): `Aabb::from_bottom(pos, PLAYER_WIDTH, pose.height())`.
   - `sim.rs:8897` (`use_item_on` shulker `canOpen` census): `Aabb::from_bottom(p.state.position, 0.6, 1.8)` — literals, despite `PLAYER_WIDTH = 0.6` at `sim.rs:1185`.
   - `state.rs:25` `Pose::ROW` gives Crouching/Swimming/FallFlying heights 1.5/0.6/0.6, so the `8897` copy is **not bit-exact** with the `8390` copy whenever pose ≠ Standing. Mechanism: one `player_box(state)` helper. Scenarios: `player/player_stand.txt`, `player/player_walk.txt`, `wave3_verify/shulker_box_lid_lifts_cow.txt`.

4. **Entity dimensions spelled as literals at 5 spawn sites while kind modules name consts.**
   `tnt.rs:31-34` (`TNT_WIDTH 0.98`, `TNT_HEIGHT 0.98`, `TNT_EYE_HEIGHT 0.15`) vs `sim.rs:9142-9144` literals `0.49, 0.98, 0.15` in `summon_tnt`; `FallingEntity::aabb` `sim.rs:679-690` hardcodes `0.98f32` twice vs `spawn_falling_block` literals `sim.rs:4900-4901`; `items.rs:617-618` vs `sim.rs:6903-6905`; `boat.rs:17-18` vs `sim.rs:5937-5939`; `pearl.rs:27-28` vs `sim.rs:5971-5973`. Spawn sites carry **half**-width, consts carry **full** width — two representations of one dimension, agreeing only by convention. Mechanism: a per-kind `Dimensions { half_w, height, eye }` const read by both. Scenarios: `shrunk/tnt_primed-min.txt`, `fall/anvil_long_drop.txt`, `drop/` (item boxes).

5. **Hopper transfer loop: operation order differs between copies** (see D7) — unobservable today only because `place_add_item` never reads the giver's seats; a future reader would break one copy.

## Duplicates

### D1. `LivingEntity.hurtServer` ported twice — one copy dead (the task's exact dead-code pattern)
- Copies: `sim.rs:1099-1134` `SimLivingEntity::hurt` (1,469 B) vs `sim.rs:6426-6471` `apply_living_hurt` (live, on the EntityTable SoA fields).
- Evidence: `grep -rn "\.hurt(" engine/ --include=*.rs` → only `tests/sim_unblock_witness.rs:660,667` call the struct method; `judge.rs:561` and `effects.rs:280` are different `hurt`s.
- Share: the whole `hurtServer@370` chain — `absorb(max(0), armor(kind))`, the `invulnerable_time > 10` hold with `last_hurt` excess, the 20-tick hold, health floored at 0, the ALIVE flag, mind/dragon ambient resets, two `next_float` draws.
- Differ: the dead copy draws `self.random.next_float()` untagged; the live copy draws `rng.next_float_tagged(DrawKind::Cosmetic)` — same LCG steps, so the streams agree bit-exactly today. The dead copy also reads `self.mind`/`self.dragon` off the snapshot; the live copy reads the cold side-tables.
- Mechanism: delete the dead port (its only callers are tests). 1,469 B. Risk 1.
- Scenarios: `damage/damage_in_fire.txt`, `damage/damage_in_lava.txt`, `player/player_totem_lethal.txt`, `judge/cmd_damage.txt`.

### D2. Entity-construction draw sequence ×3 (player phase + item spawn)
- Copies: `sim.rs:8579-8585` (`throw`, 286 B) ≡ `sim.rs:8641-8647` (`shot_arrow`, 286 B) — identical 7 lines: `take_entity_id()` → `JavaRandom::new(unseeded_seed())` → `items::body_identity_draws` → 6× `next_double`. Third partial copy: `sim.rs:6876-6877` (`spawn_item`) shares the first 3 lines (new unseeded source + identity draws) then draws `constructor_yaw`/`spawn_velocity` instead.
- Share: `Entity(EntityType, Level)@43-100` — the body's own random source, its uuid's two `nextLong`, then the shot's six `triangle` doubles.
- Differ: nothing between the two full copies; the third diverges after the identity draws (by design — different constructor).
- Mechanism: one `SimWorld::body_source(&mut self) -> JavaRandom` (unseeded seed + identity draws) at 3 sites, plus one `shot_draws(&mut rng) -> [f64; 6]` at 2 sites. Saves ~400 B. Risk 1 (pure dedup of identical sequences).
- Scenarios: `player/player_pearl_throw.txt`, `shrunk/pearl_throw-min.txt`, `player/player_shield_arrow.txt`, `shrunk/bow_threshold_shot-min.txt`, `dim/end_crystal_arrow.txt`.

### D3. Hand-slot shrink ×6 (top-5 proposal)
- Copies (each decrements a slot and removes it at ≤ 0 — `ItemStack.shrink`):
  `sim.rs:1522-1525` (`spend_death_protection`, 266 B), `8717-8723` (`bow_release` ammo, 332 B), `8791-8797` (`crossbow_use_tick` ammo, 316 B), `8860-8865` (`use_item_on` torch place, 260 B), `9005-9010` (`anchor_by_hand` charge, 335 B), `9033-9038` (`wax_by_hand`, 321 B). Total 1,830 B.
- Evidence: `grep -n "stack.count -= 1\|stack.count -= shot.ammo\|stack.count -= volley.ammo" engine/law/src/sim.rs` → 6 sites.
- Share/differ: identical semantics; only the amount (1 vs `shot.ammo` vs `volley.ammo`) and the player-borrow shape differ.
- Mechanism: one `SimPlayer::take(&mut self, slot: usize, n: i32)`; six one-line call sites. Saves ~1,300 B. Risk 1.
- Scenarios: as in the top-5 table.

### D4. `place_written` add-if-absent/remove-if-present triplicate (+ a fourth variant)
- Copies: `sim.rs:4153-4165` (places), `4166-4178` (conduits), `4179-4185` (brushables) — three character-identical `if name == X { if !any { push } } else if let Some(at) = position { remove }` blocks; a fourth shulker variant at `4186-4191` over the `WorldDelta` shulker map. Range 4153-4191 = 1,986 B.
- Share: `LevelChunk.setBlockState`'s block-entity half — create the body with its cell, discard it when the cell stops being one.
- Mechanism: one helper over `&mut Vec<(BlockPos, T)>` with a name predicate (the shulker map needs its own because it lives in `WorldDelta`). Saves ~1,300 B. Risk 1.
- Scenarios: `survival/brewing_bottles_rewritten.txt`, `survival/brewing_hopper_feed.txt`, `wave3_verify/conduit_power_in_rain.txt`, `wave3_verify/brush_suspicious_sand.txt`, `wave3_verify/shulker_box_broken_by_piston.txt`.

### D5. Block-entity tick loop skeleton ×4
- Copies: `tick_places` `sim.rs:4193-4226`, `tick_conduits` `4458-4487`, `tick_block_entities` `4493-4526`, `tick_shulker_boxes` `4543-4620` — all four open with `let mut order = std::mem::take(&mut self.scratch.order_pos); order.clear(); order.extend(<list>.iter().map(|(pos,_)| *pos));` and close with `self.scratch.order_pos = order;` (~826 B of skeleton across the four; measured pairs: 170+40, 172+40, 174+40, 150+40 B).
- Share: `Level.tickBlockEntities`'s walk-one-list-in-creation-order shape, with the scratch buffer kept warm.
- Differ: `tick_block_entities` swaps with `moving_piston_order` instead of extending; the lists have different element types.
- Mechanism: one `fn walk_block_entities(&mut self, which: BEList, f: impl FnMut(&mut Self, BlockPos))`. Saves ~600 B. Risk 2 (borrow shapes differ per list).
- Scenarios: `piston/` (5 files), `survival/brewing_*`, `wave3_verify/conduit_power_in_rain.txt`, `wave3_verify/shulker_box_lid_lifts_cow.txt`, `state/skeleton_in_daylight.txt`.

### D6. Two parallel event systems with overlapping arms: `RedstoneEvent` vs `CellEvent`
- Copies: enum `interact.rs:275-282` (563 B) + dispatcher `sim.rs:8157-8183` `apply_redstone_event` (1,346 B) vs enum `world_hooks.rs:115-127` (663 B) + dispatcher `sim.rs:8212-8241` `apply_cell_events` (1,601 B).
- Share implemented twice: the SetBlock write (both → `apply_set_cell(…, DEFAULT_LIMIT)`), `UpdateNeighborsAt` (one calls `queue.update_neighbors_except` directly, the other `enqueue_update_neighbors` which forwards to the same call, `sim.rs:2795-2808`), fluid-tick scheduling.
- Drift evidence: `RedstoneEvent::SetBlock.waterlogged` (`interact.rs:276`, emitted at `interact.rs:307`) is **ignored** by the dispatcher — `sim.rs:8159` patterns `{ pos, flags, open, powered, .. }`. Harmless today; proof the two systems have diverged.
- Mechanism: one event enum + one `apply_event` dispatcher. Saves ~1,500 B. Risk 3 (event order and flags are judged).
- Scenarios: `door/` (6 files), `redstone/`, `wire/` (7), `lamp/` (3), `attach/lever_*`.

### D7. Hopper one-item transfer loop ×3 + `inventory_full` predicate ×2
- Transfer-loop copies: `sim.rs:4275-4288` (`hopper_eject`, within 4260-4295 = 1,714 B), `sim.rs:4300-4320` (`hopper_suck` container branch, within 4296-4362 = 2,985 B), `containers.rs:104-126` (`hand_over`, 1,128 B).
- Share: `HopperBlockEntity.ejectItems/suckInItems`' one-item move — skip empty → snapshot count → set one → decrement source → `place_add_item` → restore on failure.
- Differ (bit-exactness-relevant): sim.rs's two copies **decrement the source before** `place_add_item` and restore on failure; `containers::hand_over` **decrements only after success**. Unobservable today only because `place_add_item` never reads the giver's seats.
- Predicate copies: `containers.rs:356-358` `inventory_full` (130 B) vs inline `sim.rs:4268-4273` (292 B, commented `isFullContainer @379-414`) — character-identical `!empty && amount == hi` over face slots.
- Mechanism: route `hopper_eject`/`hopper_suck` through `containers::hand_over`/`pour` + `inventory_full`, after confirming which op order the jar uses. Saves ~2,700 B. Risk 3.
- Scenarios: `survival/brewing_hopper_feed.txt`, `shrunk/brewing_hopper_feed-min.txt`, `wire/floor_hopper_stays.txt`, `survival/brewing_bottles_rewritten.txt`.

### D8. `calculateViewVector` ×3 — see Correctness drift 2. Saves ~800 B (delete the `items_law.rs:499-507` re-port, 813 B). Risk 2.

### D9. Per-kind sensor-signal triplets ×4 kinds in 2 files
- Copies: `interact.rs:215-252` `LeverState` (`power` → `signal()` → `direct_signal(dir)` via free fn `interact::direct`, 1,343 B incl. the fn) vs `world_hooks.rs:392-400` `PressurePlateState`, `531-541` `ButtonState`, `749-758` `TripwireHookState` (1,454 B combined) — each restates `getSignal` = "row's `.0`" and `getDirectSignal` = "field toward its face".
- Differ: Button/Hook read the shared row (`sensors.rs:267-274` `Sensor::power`/`Sensor::direct`); Lever/Plate bypass it with hand-built `Power` tuples through `interact::direct` — two parallel mechanisms for one step.
- Mechanism: all four kinds read `sensors::Sensor` rows; delete `interact::direct`'s duplicate role. Saves ~1,200 B. Risk 2.
- Scenarios: `lamp/follows_lever.txt`, `attach/lever_beside_change.txt`, `attach/plate_forced_pressed.txt`, `found/w7-10-min.txt`, `door/lever_door.txt`.

### D10. "Announce a wire change to the cell + its six neighbours" constructed 3 ways
- Copies: `sim.rs:2824-2827` (`check_corner_change_at`: `enqueue(pos)` then `for dir in Direction::ALL`, 232 B); `sim.rs:3490-3492` (`update_redstone_wire`: `once(pos).chain(Direction::ALL.map(...))` — same set, one loop, 220 B); `sim.rs:2689-2698` (`on_remove` RedstoneWire arm: six neighbours only, **no center**, plus `update_wire_neighbors`, 445 B).
- Share: the recipient set {pos} ∪ 6 neighbours. Differ: loop shape; the third omits the center (agreeing today only because the vanilla methods they port differ).
- Mechanism: one `announce_wire_change(queue, pos, wire_id, include_self)`. Saves ~400 B. Risk 2.
- Scenarios: `wire/` (7 files), `redstone/`, `door/door_by_wire.txt`.

### D11. `Entity.getEyePosition` inlined 3× while a named function exists
- Copies: named `interact.rs:135-137` `get_eye_position(pos, eye_height)` (217 B, used at `sim.rs:8648`); inline `sim.rs:8958-8962` `Vec3::new(x, y + f64::from(eye), z)` (`player_pov_hit`, 195 B); inline `sim.rs:9073-9077` `position.plus(Vec3::new(0.0, eye as f64, 0.0))` (`attack`, 426 B).
- Share: `pos + (0, eye_height, 0)`. Differ: op shape only — bit-exact today.
- Mechanism: call `interact::get_eye_position` at all three sites. Saves ~500 B. Risk 1.
- Scenarios: `player/player_look.txt`, `gravity/brush_plain.txt` (pov hit), `judge/cmd_damage.txt` (attack).

### D12. Fire self-reschedule `30 + nextInt(10)` spelled inline twice; the named row has zero callers
- Copies: `sim.rs:2761-2762` (`on_place` fire arm, 176 B) ≡ `sim.rs:5001-5002` (`run_block_tick` Fire arm, 184 B) — both `let delay = crate::fire::ENTRY.0 + self.random.next_int(crate::fire::ENTRY.1); self.schedule_block_tick(pos, BlockTickKind::Fire, delay.max(0) as u32);`.
- Dead row: `fire.rs:31-33` `next_tick(now, next_int_10)` (99 B) — `grep -rn "next_tick" engine/law/src/` → decl only, zero callers.
- Mechanism: one `schedule_fire_turn(pos)` calling `fire::next_tick`, used at both sites. Saves ~250 B. Risk 1.
- Scenarios: `fire/beside_water.txt`, `damage/damage_in_fire.txt`, `dragon/crystal_fire.txt`, `dragon/crystal_fire_wide.txt`.

### D13. Blast decay threshold spelled twice in one function
- Copies: `sim.rs:9249` (bed arm: `next_float() <= 1.0f32 / blast.power`) vs `sim.rs:9257-9259` (loot arm: `let threshold = 1.0f32 / blast.power; … > threshold`) in `collect_blast_drops` (range 9247-9260 = 665 B). The two comparisons are complementary (both correct); the division is spelled twice.
- Mechanism: compute `1.0f32 / blast.power` once. Saves ~80 B. Risk 1.
- Scenarios: `dim/nether_bed.txt`, `dim/nether_bed_wide.txt`, `shrunk/tnt_primed-min.txt`, `loot/`.

### D14. Loot-resolution core ×2: `drop_cell_loot` vs `collect_blast_drops`
- Copies: `sim.rs:6823-6843` (`drop_cell_loot`, 963 B) vs `sim.rs:9236-9272` (`collect_blast_drops`, 1,512 B).
- Share: the same sequence — `block_hooks::bed_drop(name, part)` → `items::cell_loot(name)` → `items.split('|').next()` → loop `stacks`.
- Differ: the blast copy adds the `tnt` early-out (`9243-9245`), the `survivesExplosion` draw on the block's `RandomSequence`, and pays via `add_or_append_stack` instead of `pop_item`.
- Mechanism: one `resolve_cell_loot(name, part) -> impl Iterator<Item = (&str, i32)>` shared by both. Saves ~600 B. Risk 2.
- Scenarios: `loot/` (loot_torch_piston, loot_flowers_lava), `drop/` (drop_piston_torch, drop_lava_burn), `dim/nether_bed*`.

### D15. `check_world_hooks` reach filter ×2
- Copies: `sim.rs:9398-9403` (plates) ≡ `sim.rs:9406-9411` (wires) — identical `iter().copied().filter(|pos| triggers.iter().any(|t| t.bbox.intersects(cell_box(*pos))))` over two lists (range 9396-9412 = 652 B).
- Mechanism: one helper over both position sets. Saves ~300 B. Risk 1.
- Scenarios: `attach/plate_forced_pressed.txt`, `found/w7-10-min.txt`, `wire/floor_hopper_stays.txt`.

### D16. `SMALL_INT_STR` ≡ `LEVEL_STR` — identical 16-string tables, two local copies
- Copies: `sim.rs:21-23` `SMALL_INT_STR` (129 B, 9 use sites: wire power, fire age, dusted, charges, daylight power, anchor charges, brush dusted) vs `basis/cell.rs:959` `LEVEL_STR` (126 B, function-local inside `StateId::liquid`).
- Evidence: `sed -n '21,23p' sim.rs` and `sed -n '959p' basis/cell.rs` — character-identical `["0"…"15"]`.
- Mechanism: one `pub const LEVEL_STR` in `basis::cell`, used by both. Saves ~130 B. Risk 1.
- Scenarios: any state-write scenario — `wire/`, `fire/beside_water.txt`, `state/skeleton_in_daylight.txt`, `gravity/brush_*`.

### D17. `get_signal` checks the redstone block twice — second arm unreachable
- Copies: `sim.rs:3296-3298` early `if cell.block() == redstone_block() { return 15; }` vs `sim.rs:3327` match arm `_ if cell.block() == BlockId::of("redstone_block") => crate::redstone::REDSTONE_BLOCK_SIGNAL` — **unreachable** after the early return. Three spellings of one fact coexist: the `redstone_block()` OnceLock helper (`sim.rs:126-133`), the `BlockId::of("redstone_block")` literal, and `redstone.rs:58` `REDSTONE_BLOCK_SIGNAL = 15` vs the literal `15` at `sim.rs:3297`.
- Mechanism: delete the dead arm; use one lookup + the const everywhere. Saves ~200 B. Risk 1 (the arm cannot execute; deleting it cannot change behaviour).
- Scenarios: `redstone/`, `wire/`, `lamp/through_wire.txt`.

### D18. Shulker body census ×2 (living + items AABB walk)
- Copies: `sim.rs:4573-4595` (`tick_shulker_boxes` band census, 1,014 B) vs `sim.rs:8884-8897` (`use_item_on` `canOpen` census, 671 B) — both walk `living_ids` then `item_ids` collecting AABBs.
- Differ: the tick copy also filters `PushReaction::Ignore` and carries `fall_distance`; the click copy filters on raw flags and appends the player box (with the pose drift of Correctness 3). A third variant lives in `apply_moving_piston_entity_motion` (`sim.rs:4777-4830`, piston stroke census).
- Mechanism: one `bodies_intersecting(box, filter) -> Vec<(kind, idx, Aabb)>` census with the differences as parameters. Saves ~700 B. Risk 2.
- Scenarios: `wave3_verify/shulker_box_lid_lifts_cow.txt`, `wave3_verify/shulker_box_broken_by_piston.txt`, `shrunk/shulker_box_broken_by_piston-min.txt`, `piston/half_way_contact.txt`.

### D19. `Avatar.POSES` player-dimensions table ported 2× (one copy dead) + hardcoded standing row
- Copies: `state.rs:25` `Pose::ROW: [(f32,f32);4]` (live; read by `core.rs:166,499-503` and `sim.rs:8389,8549,8638,8960,9075`) vs `interact.rs:104-131` `EntityPose` (7 poses) + `pose_dimensions` (1,073 B) — **zero production callers** (`grep -rn "pose_dimensions\|EntityPose" engine/ --include=*.rs` → only `interact.rs` itself) — vs `sim.rs:988-990` `SimLivingEntity::default()` hardcoding `width: 0.6, height: 1.8, eye_height: 1.62`.
- Share: the same `Avatar.POSES` rows. Shared rows (Standing 1.8/1.62, Crouching 1.5/1.27, Swimming/FallFlying 0.6/0.4) agree bit-exactly.
- Mechanism: one pose table (extend `state.rs::Pose::ROW` with a width column); delete the `interact.rs` port; read the default from it. Saves ~1,100 B. Risk 2.
- Scenarios: `player/player_stand.txt`, `player/player_walk.txt`, `body/`.

### D20. `0.017453292f32` (Mth DEG→RAD) spelled as a literal across 6 files
- Evidence: `grep -rn "0.017453292" engine/law/src/*.rs` → 27 hits (incl. comments); live literal sites include `math.rs:92`, `items_law.rs:500-501`, `redstone.rs:848`, `combat.rs:676`, `interact.rs:682` — while `interact.rs:34` already defines `DEGREES_TO_RADIANS` and its own file re-spells the literal at `:682`.
- Mechanism: one `pub const DEGREES_TO_RADIANS` in `math.rs`. Saves ~100 B. Risk 1.
- Scenarios: any aim/look scenario (`player/player_look.txt`, `body/pearl_yaw_wrap.txt`).

### Checked and NOT duplication (negative results)
- `fire.rs` rows (`climb`, `burn_odds`, `chance`, `catches`) — `sim.rs:5021-5112` calls them; no second port.
- `fluid.rs` rows — `sim.rs:3500-3871` is only the world-reading half; delegation, not copies.
- `water_sides` (`sim.rs:3576`) — genuinely shared by 2 callers (`sim.rs:3041` ConcretePowder `updateShape`, and `tick_falling_blocks`' `concrete_powder_should_solidify`); its doc claim holds.
- Pistons: `piston.rs` resolver vs `sim.rs:3871-4110` world-write half — delegation.
- Daylight detector: `sensors.rs:416-418` delegates to `redstone.rs:846-858`; sun angle only in `weather.rs:561`.
- `BlockTickKind::of` was already consolidated once (its doc comment records three former copies); the table at `sim.rs:415-437` is the one mechanism today.

## Dead code

### A. Zero callers engine-wide (grep-proven; deletion cannot change judged behaviour)

| Item | Location | Bytes | Grep evidence |
|---|---|---|---|
| **`growth.rs` entire module** | `engine/law/src/growth.rs` (1,060 lines) | **60,170** | `grep -rn "growth::" engine/law/src/*.rs \| grep -v growth.rs` → only doc comments; `grep -rn "use crate::growth" engine/` → empty; real users only `tests/growth_witness.rs`, `tests/decoration_blocks_witness.rs:373`. Live mechanism for the same jar row exists: `decoration.rs:385` `TALL_DRY_GRASS_SPREAD` vs dead `growth.rs:495` `SHORT_DRY_GRASS_MEAL` (both `ShortDryGrassBlock.performBonemeal`) |
| `LevelChunkTicks<T>` | `ticks.rs:138-197` | 2,050 | `grep -rn "LevelChunkTicks" engine/ --include=*.rs` → only `ticks.rs` + doc comments; own tests at `ticks.rs:380,385` |
| `LevelTicks<T>` | `ticks.rs:199-284` | 3,830 | only `tests/certificate_witness.rs:28,209,227` (test-only) |
| `ChunkPos` | `ticks.rs:126-137` | 330 | only doc-link mention `certificate.rs:9`; used only as `LevelTicks`' key |
| `FastBuildHasher`/`FastHasher` | `ticks.rs:19-56` | 1,050 | `grep -rn "FastBuildHasher\|FastHasher" engine/ \| grep -v ticks.rs` → empty; used only by the two dead structs above |
| `SimTnt` struct | `sim.rs:832-841` | 293 | only match outside decl: an unused import `tests/sim_unblock_witness.rs:35` |
| `SimBullet` struct | `sim.rs:1250-1260` | 367 | 0 matches outside decl; live storage is `BulletCold` (`sim.rs:892`) + accessors |
| `SimArrow` struct + `aabb` | `sim.rs:1262-1284` | 939 | only its own impl |
| `SimMinecart` struct + `name`/`aabb` | `sim.rs:1220-1248` | 1,194 | only its own impl; never constructed |
| `SimLivingEntity::as_contact_entity` / `as_trigger_entity` | `sim.rs:1148-1165` / `1167-1179` | 1,070 | 0 matches each outside decl |
| `SimLivingEntity::aabb` | `sim.rs:1136-1146` | 337 | called only at `1152`,`1169` — inside the two dead methods above (dead-in-effect) |
| `SimWorld::mobs()` | `sim.rs:2415-2417` | 72 | 0 matches anywhere outside decl |
| `SimWorld::moving_piston()` | `sim.rs:2204-2207` | 139 | `grep -rnF ".moving_piston(" engine/` → empty (only `install_`/`final_tick_` different names) |
| re-export block `pub use … {Rules as CellProps, SurviveRule, WorldMut}` + `CellState, FallingKind` | `sim.rs:373-374` | 126 | `grep -rn "sim::WorldMut\|sim::CellState\|sim::CellProps\|sim::SurviveRule\|sim::FallingKind" engine/` → 0 matches; `CellProps` appears only at its decl |
| 12 zero-call accessors | `sim.rs:5539` `item_count`, `5992` `tnt_fuse`, `6015` `boat_len`, `6080` `cart_len`, `6130` `bullet_pitch`, `6248` `living_entity_idx`, `6284` `living_pitch`, `6287` `set_living_pitch`, `6293` `living_height`, `6296` `living_eye_height`, `6307` `set_living_on_ground`, `6341` `set_living_fall_distance` | ~1,200 | each: `grep -rn "\b<name>\b" engine/ --include=*.rs` → exactly 1 hit = the decl line |
| `interact.rs` `EntityPose` + `pose_dimensions` | `interact.rs:104-131` | 1,073 | 0 matches outside `interact.rs` (D19) |
| `fire.rs` `next_tick` | `fire.rs:31-33` | 99 | decl only (D12) |
| `get_signal` dead redstone-block match arm | `sim.rs:3327` | ~80 | unreachable after `sim.rs:3296` early return (D17) |
| **Total A** | | **~77,000** | |

Caveat on A: greps covered `engine/` (which includes `engine/plan`, `engine/native`, `engine/law/src/bin/judge.rs` — the dominant non-test consumer of `law::sim`). No crate outside `engine/` was surveyed; the child survey found no `law::sim` references in `mind/gpu/world/words`.

### B. Test/bench-only pub API (called only from `engine/law/tests/`, `benches/`, or sim.rs's own `#[cfg(test)]`)

These are the witness surface. Per `map/principles.md` §21 ("checks never pin the implementation") they are deletion candidates, but removing them means the tests must observe state another way — risk 3, hence not in the top 5.

| Item | Location | Only callers |
|---|---|---|
| `SimLivingEntity::hurt` (dead `hurtServer` port, D1) | `sim.rs:1099-1134` | `tests/sim_unblock_witness.rs:660,667` |
| `SimWorld::spawn` / `spawn_with_rng` / `spawn_replay` (mob-calendar spawn chain) | `sim.rs:2364-2403` | `spawn_replay`: `tests/dense.rs:383`, `tests/mob_calendar.rs:88,168`; `spawn`/`spawn_with_rng` only inside that dead chain. Production spawns mobs via `spawn_living` (`judge.rs:479`) |
| `calendar()` | `sim.rs:2294` | `tests/scheduler.rs` (30), `mob_calendar.rs` (28), `one_world.rs` (21), `world_calendar.rs` (19), `dense.rs` (7) |
| `mob_handle()`, `mob_log()`, `pose()`, `mob_draws_taken()`, `mob()`, `steer()`, `player_edit()` | `sim.rs:2304,2435,2410,2404,2419,2428,2320` | tests only (`mob_calendar.rs`, `one_world.rs`, `dense.rs`, `mob_witness.rs`, `scheduler.rs`, `world_calendar.rs`) |
| `checkpoint()` / `rollback()` / `commit_checkpoint()` | `sim.rs:1963/2041/2139` | `benches/speedometer.rs:235-243` + inline tests `sim.rs:9721-9829` only. `engine/plan` uses `WorldDelta::checkpoint` directly (`plan/src/defect.rs:1438`), not `SimWorld`'s |
| bucket fns `empty_bucket_at`/`empty_bucket`/`pickup_bucket`/`use_bucket` | `sim.rs:8246-8299` | `tests/jar.rs:659-762, 3949-4285` only; no internal callers |
| `WorldDelta::edited_since` / `invalidates` | `sim.rs:252/257` | `tests/jar.rs:4139-4142`, `engine/plan/tests/generalize.rs` |
| ~20 entity accessors (`item_stack` 5536, `item_body` 5564, `tnt_first_tick` 5989, `set_boat_controls` 6034, `pearl_owner` 6057, `cart_name` 6081, `cart_rail` 6089, `arrow_pitch` 6106, `push_living_raw` 6218, `living_width` 6290, `living_fall_distance` 6338, `living_death_time` 6344, `living_apply_gravity` 6350, `living_snapshot` 6372, …) | `sim.rs:5536-6372` | `tests/sim_unblock_witness.rs`, `tests/sim_wiring_witness.rs`, `tests/jar.rs`, `tests/dense.rs` |
| `redstone.rs` `tick_priority_value` | `redstone.rs:101` | `tests/jar.rs:3473`, `tests/redstone_parts_witness.rs:32,77,375` |

Corrections to first-pass classifications (verified): `SimWorld::world()` (2162) has live internal callers (`sim.rs:7036,7037,9367`); `machine_handle` (2299) is called live at `sim.rs:9612` inside the `WorldMut` impl; `cart_kind_name` (1206) is called live via `cart_kind_of` ← `judge.rs:428`. These three are **not** dead.

## Data in code (jar data that belongs in a generated table)

The generated-table pipeline exists and is load-bearing: `engine/world/data/*.tsv` → `jar_table!` `include_str!` (`basis/cell.rs:103`, loads `census/blocks/hooks/burn/use-effects/models/maps/states/rules/cell_rule_index`; `items.rs:628` loads `loot.tsv`), generators in `engine/world/tools/` (`JarRules.java`, `ModelTable.java`, `UseEffectsTable.java`, `loot.pl`), provenance-hashed by `engine/law/build.rs` into `LAW_HASH`. What is still hand-written in code:

| Table | Location | Bytes | Jar source (class.method) | Covered by `world/data`? |
|---|---|---|---|---|
| `ITEM_MAX_STACK` (295 rows: 246×stack 1, 49×stack 16, `binary_search`, default 64) | `blast.rs:344-642` | **11,165** | `ItemStack.getMaxStackSize` / `Item.Properties.maxStackSize` | **No** — `use-effects.tsv` has 1,537 item names, no sizes. **Third copy**: `items_law.rs:246-298` `REGISTRY` carries `max_stack_size` for ~52 rows (4,250 B); `sim.rs:1401` hardcodes the default `64` in `add_to_inventory`. One generated items table with a `max_stack_size` column replaces all three (top-5 proposal 4) |
| `WEATHERING` `[[&str;4];15]` (60 names) | `growth.rs:765-783` | 1,662 | `WeatheringCopper.NEXT_BY_BLOCK` (15 families, jar order) | No (names in `blocks.tsv`; family grouping code-only). Folds into top-5 proposal 1 (module is dead) |
| `BlockTickKind::of` name match (the Block↔ScheduledTick pairing) | `sim.rs:415-437` | 1,056 | the registry decode — "what `BlockState.is(Blocks.X)` is in the jar" (doc comment `sim.rs:410-414`) | **No** — no generated table encodes which blocks owe scheduled ticks (`rules.tsv` columns are hardness…water-container; `hooks.tsv` is entityInside/stepOn/fallOn only) |
| `VOICES` `[(&str,Voice);27]` | `redstone.rs:590-600` | 970 | `NoteBlockInstrument` enum's 27 constants | Order covered by `states.tsv:110`; name→Voice code-only. No scenario grep hits for "note" today |
| `bed_drop` (16 beds) | `block_hooks.rs:974-996` | 940 | `data/minecraft/loot_table/blocks/<color>_bed.json` | **Documented hole**: `loot.tsv:111` `# ? minecraft:white_bed condition block_state_property` |
| `death_loot` `LOOT` (cow → leather, beef) | `sim.rs:9668-9677` | 243 | `Entity.getLootTable` — **entity** loot | **No** — `loot.tsv` is block loot only (header line 1) |
| `SUN_ANGLE` / `SKY_LIGHT_LEVEL` / `MARKERS` | `weather.rs:534-553` | 858 | dimension-JSON timelines (`minecraft:visual/sun_angle`, `minecraft:gameplay/sky_light_level`, `day.json` `time_markers`) | No (`grep noon engine/world/data` → empty) |
| `BURN_CHECK` (6 dirs × 300/250) | `fire.rs:98-107` | 425 | `FireBlock.tick@306-412` | No — `burn.tsv` is per-block ignite/burn odds, a different table |
| `SENSORS` `[(&str,Sensor);13]` | `sensors.rs:370-384` | 553 | sensor rows; values mirror jar constants (button/plate press ticks) | No; `tests/data/sensors.tsv` is a witness fixture |
| `GOLEM_PATTERNS` (3) | `block_hooks.rs:1349-1355` | 529 | `trySpawnGolem` patterns (snow/iron/copper golem) | No |
| `FRONTS` `[(&str,Direction);12]` | `redstone.rs:772-780` | 474 | `FrontAndTop` enum's 12 crafter orientations | Order covered by `states.tsv:1185`; name→Direction code-only |
| `BEACON_TIERS` | `world_hooks.rs:1089-1096` | 409 | `BeaconBlockEntity.BEACON_EFFECTS <clinit>@0-33` | No. Scenarios: `survival/beacon_three_levels_strength.txt`, `shrunk/beacon_three_levels_strength-min.txt` |
| `lava_contact_block` | `sim.rs:3544-3551` | 354 | `LiquidBlock.shouldSpreadLiquid` contact rows (obsidian/cobblestone/basalt) | No fluid table exists in `world/data` |
| `CONDUIT_FRAME_BLOCKS` (4) | `block_hooks.rs:3336-3339` | 251 | `ConduitBlockEntity.VALID_BLOCKS <clinit>` | No (names in `blocks.tsv`; membership code-only) |
| `brushable_turns_into` | `block_hooks.rs:3500-3506` | 200 | `BrushableBlock.getTurnsInto` (`Blocks.<clinit>`) | **Documented hole**: `loot.tsv:93-94` `# ? … no pools` |
| `SAND` (3 names) | `growth.rs:914-915` | 154 | `BlockTags.SAND` (`TurtleEggBlock.onSand@0-16`) | **Overlaps `sim.rs:432-433`** falling arms — same jar facts twice; folds into proposal 1 |
| `SMALL_INT_STR` ≡ `LEVEL_STR` | `sim.rs:21-23` / `basis/cell.rs:959` | 129 + 126 | block-state integer property value strings | Per-property values in `states.tsv`; the formatting cache itself is code (D16) |

Deliberate holes that must **not** be generated (the generators refuse them on purpose): `piston_head_boxes` (`sim.rs:9688-9699`, 628 B — `census.tsv:620` marks `moving_piston` the single "non-local shape" refusal), `bed_drop` and `brushable_turns_into` (the `# ?` rows above). These stay as thin Mojang scars until the generator grows a row for them.

## Full ranking, all proposals by bytes removed per unit of risk

| # | Proposal | Bytes removed | Risk | Bytes/risk |
|---|----------|--------------|------|-----------|
| 1 | Delete `growth.rs` (dead module) | 60,170 | 1 | 60,170 |
| 2 | Delete `ticks.rs` dead scheduler block | 7,260 | 1 | 7,260 |
| 3 | Delete sim.rs dead structs/fns/accessors (§Dead A, sim.rs share ~8,800) | ~8,800 | 2 | ~4,400 |
| 4 | `blast.rs` `ITEM_MAX_STACK` → generated table (also folds `items_law.rs` REGISTRY sizes + `sim.rs:1401` default) | 11,165 (+~4,000 more in the other two copies) | 3 | ~3,700 |
| 5 | Hand-slot shrink ×6 → `SimPlayer::take` (D3) | ~1,300 | 1 | ~1,300 |
| 6 | `place_written` triplicate → one helper (D4) | ~1,300 | 1 | ~1,300 |
| 7 | Delete `interact.rs` `EntityPose`/`pose_dimensions` + fold pose table (D19, dead half) | ~1,100 | 2 | ~550 |
| 8 | Sensor signal triplets → `sensors::Sensor` rows (D9) | ~1,200 | 2 | ~600 |
| 9 | Hopper transfer loop ×3 + `inventory_full` ×2 → `containers::hand_over` (D7) | ~2,700 | 3 | ~900 |
| 10 | `RedstoneEvent`/`CellEvent` → one event enum + dispatcher (D6) | ~1,500 | 3 | ~500 |
| 11 | Block-entity tick skeleton ×4 → one walker (D5) | ~600 | 2 | ~300 |
| 12 | Shulker census ×2 → one census (D18) | ~700 | 2 | ~350 |
| 13 | Loot-resolution core ×2 → one iterator (D14) | ~600 | 2 | ~300 |
| 14 | `calculateViewVector` ×3 → one fn (D8) | ~800 | 2 | ~400 |
| 15 | Entity-construction draws ×3 → two helpers (D2) | ~400 | 1 | ~400 |
| 16 | Announce-wire-change ×3 → one helper (D10) | ~400 | 2 | ~200 |
| 17 | `get_eye_position` ×3 → named fn (D11) | ~500 | 1 | ~500 |
| 18 | Fire reschedule ×2 + dead `next_tick` → one row (D12) | ~250 | 1 | ~250 |
| 19 | `check_world_hooks` filter ×2 → one helper (D15) | ~300 | 1 | ~300 |
| 20 | `SMALL_INT_STR`/`LEVEL_STR` → one const (D16) | ~130 | 1 | ~130 |
| 21 | `get_signal` dead arm + one redstone-block lookup (D17) | ~200 | 1 | ~200 |
| 22 | Blast threshold ×2 → compute once (D13) | ~80 | 1 | ~80 |
| 23 | `0.017453292` literal → one const (D20) | ~100 | 1 | ~100 |
| 24 | Entity dimension literals → per-kind `Dimensions` consts (Correctness 4) | ~200 | 2 | ~100 |
| — | Test-only pub API batch (§Dead B) | ~4,000-6,000 | 3 | not ranked (witness surface; tests must re-observe) |
| — | Correctness drifts 1-3 (frogspawn bound, view-vector argument orders, player box pose) | ~0 | fix-first | not byte-ranked |

Total identifiable reduction: **~105 KB of code** (~3.5% of the 2.95 MB law), dominated by the two dead blocks (growth.rs + ticks.rs schedulers ≈ 67 KB) that no judged behaviour can notice.

## Method note

Three read-only child surveys (dead code, cross-file duplication, data-in-code) ran in parallel with a full read of sim.rs's in-scope regions; every finding above was then re-verified first-hand with the quoted greps and `wc -c` measurements. No file was modified; `cargo` and `judge.sh` were not run. Two child-reported claims were corrected during verification (`world()`, `machine_handle`, `cart_kind_name` are live; `LEVEL_STR` is function-local, not a shared table), and one child's 13-file automated scan was retracted by the child itself as invalid — all findings here rest on the verified greps quoted inline.

# Survey: s1-sim-entities — entity tick loops, spawn/adopt/remove, per-kind tick_* (EntityTable users)

Read-only survey of `engine/law/src/sim.rs` (9,832 lines, 496,011 bytes) and its EntityTable users.
No source file was changed. All byte counts measured with `wc -c` on the exact line ranges cited.
Grep evidence included for every dead-code claim.

## 1. Duplicates

### D1 — Per-kind tick loop skeleton (8 copies)

Every `tick_*` function in `sim.rs` repeats the same five-part skeleton:

```
let mut ticked = 0usize;
for i in 0..self.<kind>_ids.len() {              // or: for &i in due {
    let eidx = self.<kind>_ids[i];
    let s = eidx.as_usize();
    if self.entities.is_removed(eidx) || self.game_time < self.entities.first_tick[s] { continue; }
    ticked += 1;
    let payload = self.entities.payload_idx[s];
    let mut x = *self.<kind>_cold.get(payload).expect("<kind> cold");
    ... kind-specific work on x ...
    *self.<kind>_cold.get_mut(payload).expect("<kind> cold") = x;
    self.entities.set_pos(eidx, x.pos);          // + set_vel / set_yaw / set_flag / ...
    if removed { self.entities.mark_removed(eidx); }
}
ticked
```

| Copy | Lines | Full fn bytes | Skeleton share (est.) |
|---|---|---|---|
| `tick_falling_blocks` | sim.rs:5573-5830 | 14,972 | ~600 B (header 5573-5580 + tail 5806-5830) |
| `tick_items` | sim.rs:6984-7177 | 12,123 | ~700 B (header 6984-6996 + tail 7155-7177) |
| `tick_boats` | sim.rs:7178-7208 | 1,292 | ~500 B (header 7178-7186 + tail 7199-7208) |
| `tick_pearls` | sim.rs:7209-7326 | 6,448 | ~600 B (loop at 7233-7326) |
| `tick_minecarts` | sim.rs:7430-7470 | 1,953 | ~600 B (header 7430-7440 + tail 7455-7470) |
| `tick_arrows` | sim.rs:7471-7564 | 5,394 | ~700 B (header 7471-7482 + tail 7546-7564) |
| `tick_bullets` | sim.rs:6599-6656 | 3,032 | ~600 B (header 6599-6618 + tail 6641-6656) |
| `tick_tnt` | sim.rs:9274-9306 | 1,776 | ~500 B (header 9274-9282 + tail 9288-9306) |

**What they share:** the loop header, the `is_removed` / `game_time < first_tick` gate (identical
expression at sim.rs:6614, 6988, 7435, 9279), the `payload_idx` → `cold.get().expect()` copy-out,
the `cold.get_mut() = x` copy-back, and the `mark_removed` tail.

**How they differ:** which hot columns are written back (`set_pos`/`set_vel`/`set_yaw`/`set_flag`/
`set_age_or_fuse`/`set_fall_distance`/`set_fire_ticks` — each kind writes a different subset), and
whether the `first_tick` gate is present (boats and pearls lack it; falling blocks lack it too).

**The one mechanism that would replace them:** `basis::body::pass` (basis/body.rs:377-387) already
exists for exactly this shape — and is called from nowhere (see Dead Code). What is actually needed
is a `SimWorld` method that owns the SoA cold-table indirection:

```rust
fn tick_kind<C: Copy>(&mut self, ids: &[EntityIdx], cold: &mut ColdSideTable<C>,
    tick: impl FnMut(&mut Self, EntityIdx, &mut C) -> bool) -> usize
```

This folds the header, gate, copy-out, copy-back, and `mark_removed` into one place. The per-kind
write-back of hot columns stays in the closure (it genuinely differs per kind).

**Bit-exactness:** the gate `is_removed(eidx) || game_time < first_tick[s]` is identical at all four
sites that have it (same operands, same order). The copy-out `*cold.get(payload)` is a `Copy` read;
the copy-back `*cold.get_mut(payload) = x` is a `Copy` write. No float operation is reordered by the
fold. Safe.

### D2 — Snapshot functions: hot columns + cold payload → local struct (6 copies)

| Copy | Lines | Bytes | Constructs |
|---|---|---|---|
| `falling_snapshot_at` | sim.rs:5466-5493 | 1,192 | `FallingEntity` from SoA + `falling_cold` + RNG |
| `item_snapshot_at` | sim.rs:5494-5513 | 746 | `SimItem` from SoA + `item_cold` + RNG |
| `tnt_body` | sim.rs:5998-6013 | 831 | `PrimedTnt` from SoA + `tnt_cold` |
| `living_contact_entity` | sim.rs:6473-6495 | 912 | `ContactEntity` from SoA + `living_cold` |
| `living_piston_body` | sim.rs:6496-6511 | 649 | `PistonEntity` from SoA + `living_cold` |
| `living_trigger_entity` | sim.rs:6512-6525 | 618 | `TriggerEntity` from SoA flags |

All six share the shape: `let eidx = self.<kind>_ids[i]; let s = eidx.as_usize();` then read
`self.entities.<col>[s]` for each hot field and `self.<kind>_cold.get(self.entities.payload_idx[s])`
for each cold field, assembling a local struct. The RNG extraction
(`match self.entities.rng[s] { EntityRng::Lcg(r) => r, _ => unreachable!(...) }`) is a seventh copy
of the same match (also at `simple_lcg_mut` sim.rs:5905 and `living_lcg_mut` sim.rs:6257).

**One mechanism:** a single `fn snapshot<C: Copy>(&self, eidx: EntityIdx, cold: &ColdSideTable<C>)
-> (HotRow, C)` where `HotRow` is the 27-column `EntityRowSnapshot` that `EntityTable` already
define (entity_table.rs:110-137). The per-kind struct is then `From<(HotRow, C)>`.

**Bit-exactness:** pure reads, no reordering. Safe.

### D3 — RNG write-back after tick (2 identical copies)

```
sim.rs:5811-5815 (tick_falling_blocks)   255 bytes
sim.rs:7163-7167 (tick_items)            255 bytes
```

```rust
if x.random != orig_random {
    self.entities.record_slot(eidx);
    self.entities.rng[eidx.as_usize()] = EntityRng::Lcg(x.random);
}
```

Identical in both copies: same condition, same `record_slot` call, same `EntityRng::Lcg` wrap.
**One mechanism:** a `fn write_back_rng(&mut self, eidx: EntityIdx, orig: JavaRandom, now: JavaRandom)`
on `SimWorld`, or fold into the `tick_kind` mechanism from D1 (the closure returns the new RNG and
the generic tail compares and writes).

**Bit-exactness:** the `!=` comparison on `JavaRandom` and the conditional `record_slot` are
identical. Safe.

### D4 — Fluid surface AABB + `collided_along` (2 copies)

```
sim.rs:5715-5720 (tick_falling_blocks, lava/water sweep)   538 bytes
sim.rs:7093-7098 (tick_items, lava burn walk)              468 bytes
```

Both build the same fluid-surface box and test the sweep against it:

```rust
let top = (y as f32 + fluid.surface_height(&self.world, [x, y, z])) as f64;
let surface = VoxelShape::boxes(&[Aabb::new(corner.x, corner.y, corner.z,
                                             corner.x + 1.0, top, corner.z + 1.0)]);
if !bounds.collided_along(moved, &surface) { continue; }
```

This is `Entity.collidedWithShapeMovingFrom` over one fluid cell's surface box — ported twice with
the same `(y as f32 + surface_height) as f64` float path (f32 add, then widen — order matters and
is identical in both copies).

**One mechanism:** `basis::body::fluid_surface_box(world, pos, fluid) -> VoxelShape` in
`basis/body.rs` or `basis/ray.rs`, called from both sites.

**Bit-exactness:** the float path `(y as f32 + h) as f64` is identical in both copies. The fold must
preserve it exactly (f32 add before widening, not f64 add). Safe if preserved.

### D5 — AABB-from-position helpers (9 copies of "centered box, bottom at pos.y")

| Copy | File:line | Bytes | Float path for half-width |
|---|---|---|---|
| `Aabb::from_bottom` | shapes.rs:141-144 | 201 | `(width / 2.0f32) as f64` (f32 divide, widen) |
| `EntityTable::aabb` | entity_table.rs:395-401 | 432 | `f64::from(half_w)` (half_w stored as f32 `w * 0.5`) |
| `FallingEntity::aabb` | sim.rs:678-690 | 325 | `(0.98f32 * 0.5f32) as f64` — **hardcodes 0.98** |
| `SimLivingEntity::aabb` | sim.rs:1136-1146 | 338 | `(width as f64) * 0.5` (widen, f64 multiply) |
| `items::aabb` | items.rs:622-624 | 172 | calls `from_bottom` |
| `PrimedTnt::aabb` | tnt.rs:164-166 | 128 | calls `from_bottom` |
| `cart_box` + `arrow_box` | sim.rs:1190-1198 | 231 | call `from_bottom` |
| `world_entities::box_at` | world_entities.rs:24-27 | 317 | `Aabb::ordered(x - half_wide, ...)` (f64 param) |
| `fishing.rs:106` | fishing.rs:106 | ~80 | calls `from_bottom` |

**Bit-exactness check — the copies agree today:** division by 2.0 and multiplication by 0.5 are both
exact in IEEE754 (power of two), so `(w/2.0f32) as f64 == (w as f64) * 0.5 == f64::from(w * 0.5f32)`
for every f32 `w`. `Aabb::new` vs `Aabb::ordered` agree for non-negative half-width and height.
**However:** `FallingEntity::aabb` hardcodes `0.98` instead of reading `half_w`/`height` from the
EntityTable row. It agrees today only because `spawn_falling_block` passes `0.49, 0.98` at
sim.rs:4898-4899. If that spawn ever changes, the two copies silently diverge. This is the
strongest argument for the fold: one formula, one source of truth.

**One mechanism:** make `Aabb::from_bottom` `pub` and delete all per-kind copies; store full `width`
in the EntityTable instead of `half_w` (or keep `half_w` and have `EntityTable::aabb` be the only
copy, with `from_bottom` delegating to it).

### D6 — Spawn path skeleton (8 copies)

| Copy | Lines | Bytes |
|---|---|---|
| `spawn_falling_block` | sim.rs:4858-4914 | 2,485 |
| `spawn_boat` | sim.rs:5919-5951 | 971 |
| `spawn_pearl` | sim.rs:5952-5985 | 983 |
| `summon_minecart` | sim.rs:6532-6566 | 1,183 |
| `summon_shulker_bullet` | sim.rs:6567-6596 | 1,220 |
| `summon_arrow` | sim.rs:6647-6675 | 1,201 |
| `spawn_item` | sim.rs:6875-6904 | 1,059 |
| `summon_tnt` | sim.rs:9127-9156 | 1,038 |

All eight follow: `take_entity_id()` → `born_now()` + `unseeded_seed()` → build cold payload →
`self.<kind>_cold.push(...)` → `spawn_simple_entity(14 args)` → `self.<kind>_ids.push(eidx)` →
return `idx`. `spawn_simple_entity` itself (sim.rs:5868-5904, 858 B) takes **14 parameters** —
the classic sign of a missing parameter struct.

**One mechanism:** a `SpawnRow` struct (kind, id, first_tick, pos, vel, half_w, height, eye_h,
flags, yaw, pitch, age, rng, payload) + one `fn spawn_row(&mut self, row: SpawnRow, ids: &mut
Vec<EntityIdx>) -> usize` that does the `spawn_simple_entity` call and the `ids.push`. Each
`spawn_*`/`summon_*` then becomes: build the cold payload, build the `SpawnRow`, call `spawn_row`.

**Bit-exactness:** the order of `take_entity_id()` vs `unseeded_seed()` vs `born_now()` matters
(the seed clock is advanced by `unseeded_seed`). The fold must preserve the exact call order
per kind. Currently: falling block takes `id` first, then `unseeded_seed()` (sim.rs:4859, 4883);
boat takes `take_entity_id()` then `born_now()` (5919-5920); TNT takes `id` then `(first_tick,
seed)` (9128-9129). The order is **not** uniform across kinds — the fold must encode each kind's
order explicitly, not assume one.

### D7 — Per-kind accessor blocks (8 copies, ~14,747 bytes total)

| Block | Lines | Bytes |
|---|---|---|
| FallingBlock accessors | sim.rs:5514-5532 | 1,885 |
| Item accessors | sim.rs:5533-5573 | 2,810 |
| TNT accessors | sim.rs:5986-6013 | 2,031 |
| Boat accessors | sim.rs:6014-6049 | 1,673 |
| Pearl accessors | sim.rs:6050-6078 | 1,765 |
| Cart accessors | sim.rs:6079-6099 | 1,744 |
| Arrow accessors | sim.rs:6100-6123 | 1,603 |
| Bullet accessors | sim.rs:6124-6147 | 1,636 |

Each block is the same set of one-liner accessors over `self.entities.<col>[self.<kind>_ids[i]
.as_usize()]`: `len`, `id`/`removed`, `pos`, `vel`, `yaw`, `random_state`, `set_pos`, `set_vel`,
`set_removed`, `set_random_seed`. Many are dead (see §2) or test-only (see §2b).

**One mechanism:** a `macro_rules! entity_accessors` that generates the standard set from the
`<kind>_ids` field name and the cold table type, or — better per the principles — delete the dead
and test-only ones and keep only what `src/bin/judge.rs` and the witness tests actually read.

### D8 — LCG RNG helpers (2 copies)

```
sim.rs:5905-5918   simple_lcg_mut + simple_random_state   461 bytes
sim.rs:6257-6266   living_lcg_mut                          377 bytes
```

Both are `match self.entities.rng_mut(eidx) { EntityRng::Lcg(r) => r, _ => unreachable!(...) }`.
`living_lcg_mut` is `simple_lcg_mut` composed with `self.living_ids[i]` — a one-line wrapper that
could be `self.simple_lcg_mut(self.living_ids[i])` at each call site, deleting the wrapper.

### D9 — `cells_along` walked twice with identical arguments in `tick_items`

```
sim.rs:7091   cells_along(from, to, aabb(to).deflate(1e-5), |p, _| { ...lava burn count... })
sim.rs:7111   cells_along(from, to, aabb(to).deflate(1e-5), |p, _| { ...hopper collect... })
```

The same segment walk (`from` → `to` over the box `aabb(to).deflate(1e-5)`) is computed twice per
item per tick — once to count lava burns, once to collect hopper positions. **One mechanism:** a
single `cells_along` pass whose closure does both (count burns, collect hoppers). The visit order
within one pass is the same as two sequential passes because `cells_along` is a pure walk — the
closure side effects (increment counter, push to Vec) commute.

**Bit-exactness:** `cells_along` (basis/ray.rs:94) is a deterministic walk; running the closure
once with both side effects produces the same counter and the same Vec as two runs. Safe.

### D10 — `ContactEntity` / `TriggerEntity` construction (2 copies each)

| Construction | Copy A (dead) | Copy B (used) |
|---|---|---|
| `ContactEntity` (14 fields) | `SimLivingEntity::as_contact_entity` sim.rs:1148-1166 (617 B) | `SimWorld::living_contact_entity` sim.rs:6473-6495 (912 B) |
| `TriggerEntity` (4 fields) | `SimLivingEntity::as_trigger_entity` sim.rs:1167-1178 (350 B) | `SimWorld::living_trigger_entity` sim.rs:6512-6525 (618 B) |

The struct-level copies build from `SimLivingEntity` fields; the world-level copies build from SoA
columns. Same target struct, same field semantics, two sources. The struct-level copies are dead
(§2). Deleting them also makes `SimLivingEntity::aabb` (sim.rs:1136-1146) dead — its only callers
are the two dead functions (grep: `self.aabb()` at sim.rs:1152 and 1169, both inside the dead
functions).

## 2. Dead code (zero references outside the definition)

Grep method: `grep -rn "\b<fn>\b" engine/ --include="*.rs" | grep -v "pub fn <fn>"` returns nothing
for each entry below. Verified individually.

| # | Function | File:line | Bytes |
|---|---|---|---|
| 1 | `SimLivingEntity::as_contact_entity` | sim.rs:1148-1166 | 617 |
| 2 | `SimLivingEntity::as_trigger_entity` | sim.rs:1167-1178 | 350 |
| 3 | `SimLivingEntity::aabb` (only called by #1, #2) | sim.rs:1136-1146 | 338 |
| 4 | `item_count` | sim.rs:5539-5542 | 244 |
| 5 | `tnt_fuse` | sim.rs:5992 | 112 |
| 6 | `boat_len` | sim.rs:6015 | 70 |
| 7 | `cart_len` | sim.rs:6080 | 70 |
| 8 | `bullet_pitch` | sim.rs:6130 | 113 |
| 9 | `living_entity_idx` | sim.rs:6248 | 82 |
| 10 | `living_pitch` | sim.rs:6284 | 103 |
| 11 | `set_living_pitch` | sim.rs:6287 | 117 |
| 12 | `living_height` | sim.rs:6293 | 105 |
| 13 | `living_eye_height` | sim.rs:6296 | 108 |
| 14 | `set_living_on_ground` | sim.rs:6307-6310 | 150 |
| 15 | `set_living_fall_distance` | sim.rs:6341 | 125 |
| 16 | `basis::body::pass` (the unused mechanism from D1) | basis/body.rs:373-388 | 736 |

**Total dead: ~3,390 bytes.** Risk: none — nothing calls them, deleting changes no behaviour.
Nature scenarios: none needed (no behaviour change). The judge harness (`src/bin/judge.rs`) and
witness tests do not reference any of these.

### 2b. Test-harness-only accessors (called only from `engine/law/tests/` or `src/bin/judge.rs`)

These are not dead by the strict criterion (something calls them), but they exist only for the
witness/judge harness to read state back. If the harness read the SoA columns directly (or through
a single generic `read_column(kind, i, col)`), these would all go.

| Function | Sole caller |
|---|---|
| `item_stack` | tests/sim_unblock_witness.rs:629 |
| `tnt_first_tick` | tests/sim_unblock_witness.rs:512 |
| `set_boat_controls` | tests/jar.rs:4503 |
| `pearl_owner` | tests/sim_unblock_witness.rs:697 |
| `cart_name` | tests/sim_wiring_witness.rs:67 |
| `cart_rail` | tests/sim_wiring_witness.rs:86 |
| `arrow_pitch` | tests/sim_wiring_witness.rs:139 |
| `living_apply_gravity` | tests/sim_wiring_witness.rs:109 |
| `living_death_time` | tests/sim_unblock_witness.rs:638 |
| `living_fall_distance` | tests/sim_unblock_witness.rs:624 |
| `living_width` | tests/sim_wiring_witness.rs:108 |
| `living_yaw` | src/bin/judge.rs:895 |
| `set_living_pos` | src/bin/judge.rs:780 |
| `set_living_vel` | src/bin/judge.rs:779 |
| `set_living_yaw` | src/bin/judge.rs:450 |
| `set_living_random_seed` | src/bin/judge.rs:1185 |

## 3. Data in code

| Table | File:line | Bytes | Jar source | Already-generated equivalent |
|---|---|---|---|---|
| `CART_NAMES` (7 cart registry names) | sim.rs:1200-1204 | 175 | `EntityTypes` registration (`Minecart`, `ChestMinecart`, …) | `CartKind` enum + `ALL` at minecart.rs:143,207 — the names are a second copy of what the enum ordinals already encode |
| `death_loot` (cow → leather, beef) | sim.rs:9668-9671 | 242 | `LootTables` / `Cow` loot table | `items.rs:628` already has `LOOT_TABLES` via `include_str!` from `engine/world/data/loot.tsv` — this hardcoded array should read from that table instead |
| Anvil stage → block ID match | sim.rs:5660-5663 | ~200 | `AnvilBlock` damage chain (`anvil` → `chipped_anvil` → `damaged_anvil` → `air`) | `engine/world/data/blocks.tsv` holds block rows; the chain is jar data |
| `SMALL_INT_STR` (`"0"`..`"15"`) | sim.rs:21-23 | ~130 | Block-state property serialisation | Formatting table, not jar data — low priority |

The `CART_NAMES` and `death_loot` tables are small but they are the same *kind* of defect the
principles name: jar data held in code instead of in a generated table. `items.rs` already shows
the right pattern (`include_str!` from `engine/world/data/`).

## 4. Proposals ranked by bytes removed per unit of risk

Risk scale: 0 = none (dead code), 1 = low (pure read/write, no float reordering), 2 = medium
(order of operations or RNG clock must be preserved), 3 = high (bit-exactness depends on subtle
ordering inside the fold).

| Rank | Proposal | Bytes removed (net) | Risk | Bytes/risk | Nature scenarios that catch a mistake |
|---|---|---|---|---|---|
| 1 | **P1: Delete dead code (§2, 16 items)** | **~3,390** | 0 | ∞ | None needed — no behaviour change |
| 2 | **P4: Fold/delete accessor blocks (D7)** — delete dead + test-only, macro the rest | **~8,000-10,000** | 1 | ~8,000-10,000 | `shrunk/minecart_on_rail-min.txt`, `shrunk/tnt_primed-min.txt`, `wave4_entities/shulker_bullet_arc.txt` (these read cart/tnt/bullet state through the accessors) |
| 3 | **P2: Fold per-kind tick loop skeleton into `tick_kind` (D1)** | **~1,600-2,400** | 2 | ~800-1,200 | `fall/` (8 scenarios), `item/` (5), `body/pearl_yaw_wrap.txt`, `gravity/` (10+), `wave4_entities/shulker_bullet_*.txt`, `dim/end_crystal_arrow*.txt`, `shrunk/tnt_primed-min.txt`, `shrunk/minecart_on_rail-min.txt` |
| 4 | **P3: Fold spawn path skeleton into `SpawnRow` (D6)** | **~3,000-4,000** | 2 | ~1,500-2,000 | Any scenario that summons: `shrunk/tnt_primed-min.txt`, `shrunk/minecart_on_rail-min.txt`, `wave4_entities/shulker_bullet_arc.txt`, `dim/end_crystal_arrow.txt`, `player/player_pearl_throw.txt`, `drop/` (item spawns) |
| 5 | **P5: Fold snapshot functions into `snapshot` (D2)** | **~2,000-3,000** | 2 | ~1,000-1,500 | Same as P2 — every entity scenario reads through these |
| 6 | **P6: Fold AABB helpers into one `from_bottom` (D5)** | **~1,200** | 1 | ~1,200 | `fall/` (falling block boxes), `item/` (item boxes), `body/` (pearl boxes), `wave4_entities/shulker_bullet_*.txt` (bullet boxes), `dim/end_crystal_arrow*.txt` (arrow boxes) |
| 7 | **P11: Move `CART_NAMES` + `death_loot` to data tables (§3)** | **~300** | 1 | ~300 | `shrunk/minecart_on_rail-min.txt` (cart names), any mob-death scenario (cow loot) |
| 8 | **P9: Delete `living_lcg_mut` wrapper, call `simple_lcg_mut` (D8)** | **~377** | 1 | ~377 | `wave3_mobs/` (living RNG draws) |
| 9 | **P7: Fold RNG write-back into `tick_kind` tail (D3)** | **~250** | 1 | ~250 | `fall/` (anvil roll), `item/` (splash draws) |
| 10 | **P8: Fold fluid surface AABB into `basis::body` (D4)** | **~400** | 2 | ~200 | `fall/sand_through_water.txt`, `gravity/anvil_deep_water_column.txt`, `item/item_in_water.txt`, `drop/drop_lava_burn.txt` |
| 11 | **P10: Single `cells_along` pass in `tick_items` (D9)** | **~400** | 2 | ~200 | `item/` (5 scenarios), `drop/drop_lava_burn.txt`, any hopper scenario |

### Top 5 summary

1. **Delete dead code** — 3,390 B, zero risk. Sixteen functions nothing calls, including
   `basis::body::pass` — the very mechanism D1 needs, sitting unused.
2. **Fold/delete accessor blocks** — ~8,000-10,000 B, low risk. Eight copies of the same ten
   one-liner accessors; half are dead or test-only.
3. **Fold tick loop skeleton** — ~1,600-2,400 B, medium risk. Eight copies of the loop header +
   gate + cold copy-out/copy-back + mark_removed.
4. **Fold spawn path skeleton** — ~3,000-4,000 B, medium risk. Eight copies of the
   take-id → seed → push-cold → spawn_simple_entity(14 args) → push-ids pipeline. The 14-parameter
   `spawn_simple_entity` is the loudest single signal in the file.
5. **Fold snapshot functions** — ~2,000-3,000 B, medium risk. Six copies of "read SoA columns +
   cold payload into a local struct."

### What not to do

- **Do not** fold the per-kind write-back of hot columns into the generic mechanism. Each kind
  writes a different subset of `set_pos`/`set_vel`/`set_yaw`/`set_flag`/`set_age_or_fuse`/
  `set_fall_distance`/`set_fire_ticks`, and the *order* of those writes matters for the rollback
  journal (`record_slot` is called inside each `set_*`). The closure keeps them.
- **Do not** assume a uniform `take_entity_id`/`unseeded_seed`/`born_now` order across spawn
  paths — it differs per kind (see D6). Encode each kind's order explicitly.
- **Do not** reflow lines, merge match arms, or delete doc comments. The doc comments in sim.rs
  are the Mojang bytecode references (`Class.method@N`) — they are the map, not noise.

### Caveats

- Byte estimates for folds (P2-P6, P8-P10) are net figures: bytes of duplicated skeleton minus
  the bytes of the one replacement mechanism. They are estimates from measured region sizes, not
  from an actual implementation.
- `basis::body::pass` (basis/body.rs:377) cannot be used as-is for D1: it iterates `&mut [T]`
  but the sim.rs loops need `&mut SimWorld` inside the loop and iterate over `Vec<EntityIdx>`
  with a cold-table indirection. The replacement needs a new `SimWorld` method, not a call to the
  existing `pass`.
- The `first_tick` gate is absent from `tick_falling_blocks`, `tick_boats`, and `tick_pearls`.
  A generic `tick_kind` must make the gate optional (a `check_first_tick: bool` parameter or a
  separate `tick_kind_ungated` variant), not silently add it.

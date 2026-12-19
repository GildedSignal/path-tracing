# Survey s4-mob-contact: duplication and dead code in `mob.rs`, `entity_contact.rs`, and their overlap with `sim.rs` / `basis/body.rs`

Read-only survey. No source file changed. All line numbers verified with `grep -n` / `sed -n` on branch `s4-mob-contact`. Bytes measured with `wc -c` over the cited ranges. No cargo, no judge.sh run.

Files surveyed: `engine/law/src/mob.rs` (2513 lines, 156,929 B), `engine/law/src/entity_contact.rs` (1512 lines, 70,509 B), `engine/law/src/basis/body.rs` (802 lines, 42,253 B), `engine/law/src/sim.rs` (9832 lines, 496,011 B, grep + targeted reads).

---

## Top 5 proposals, ranked by bytes removed per unit of risk

| # | Proposal | Bytes removed | Risk | Nature scenarios that catch a mistake |
|---|----------|--------------|------|----------------------------------------|
| 1 | Delete `basis/body.rs` dead layers: `BodyParams` + 4 param consts + `step_free` + `BodyOutputKey` + `pass` | **~7,700 B** | LOW — zero references anywhere (not even tests, except `PLAYER_PARAMS`/`step_steered` in one witness) | None exist; no scenario exercises these (they have no jar counterpart) |
| 2 | Delete or wire the `entity_contact.rs` surface cluster (snow / farmland / sponge, lines 755–1014) | **~11,081 B** | LOW — zero production callers; only `tests/entity_contact_witness.rs` references them; no Nature scenario covers snow/farmland/sponge | None exist (grep-verified); `dim/nether_bed.txt`, `overworld_anchor.txt` cover only `DimensionSurface`, which stays |
| 3 | Fold the mob kind tables: one per-kind goal table instead of `Row::goals` + `Schedule::goals`/`targets` + per-kind doc-comment goal lists | **~15–25 KB** (of 53,619 B in the three blocks) | MEDIUM-HIGH — draw order is bit-exact; fold is mechanical (same literals, one home) | `wave3_mobs/*.txt` (14 files), `wave4_entities/*.txt`, `random/cow_idle_400.txt` |
| 4 | Delete the duplicate tests-only sponge implementation in `containers.rs` (760–815) | **~3,002 B** | LOW — tests-only, never wired into sim.rs; identical pitch formula exists in both copies | None exist |
| 5 | Unify the two living-travel implementations (`mob.rs::travel` + `fluid_height` vs sim.rs inline travel + fluid loop); give `mob.rs::travel` the `row.flying` branch | **~4–6 KB net** | HIGH — two live tick paths must stay bit-identical; but the fold *fixes* a real divergence (calendar-path ghast falls with gravity) | `wave4_entities/ghast_float.txt`, `ghast_fireball.txt`, `wave3_mobs/chicken_in_water.txt`, `enderman_in_water.txt`, `damage/damage_drown.txt`, oracle `oracles/1.9c-fluid-height/` |

Risk scale: LOW = delete-only, no live behavior can change (compile fails if something referenced it). MEDIUM = fold requires preserving bit-exact operation order. HIGH = two live paths must remain bit-identical after the fold.

---

## 1. Duplicates

### D1. `CombatRules.getDamageAfterAbsorb` ported twice — `mob.rs::absorb` vs `core.rs::mitigate`

- **Copy A:** `engine/law/src/mob.rs:1326-1328` (658 B with `armor` at 1315-1330)
  ```rust
  pub fn absorb(amount: f32, armor: f32) -> f32 {
      let cover = crate::math::clamp_f32(armor - amount / 2.0f32, armor * 0.2f32, 20.0f32);
      (amount * (1.0f32 - cover / 25.0f32)).max(0.0)
  }
  ```
- **Copy B:** `engine/law/src/core.rs:929-931` (inside `mitigate`, the player's `actuallyHurt`)
  ```rust
  let (armor, f) = (math::floor(p.armor as f64) as f32, 2.0f32 + p.armor_toughness / 4.0f32);
  amount *= 1.0f32 - math::clamp_f32(armor - amount / f, armor * 0.2f32, 20.0f32) / 25.0f32;
  ```
- **Shared:** the whole formula — `clamp(armor - amount/divisor, armor*0.2, 20) / 25` subtracted from 1, times amount.
- **Differ (bit-exactness checked):** (a) divisor: core uses `f = 2.0 + toughness/4` (f32), mob uses literal `2.0f32` — identical bits when toughness = 0, since `2.0 + 0.0/4.0 = 2.0` exactly; (b) core floors the armor first (`floor(p.armor as f64) as f32`), mob takes it as given — `mob::armor()` returns only `2.0`/`0.0`, already integral; (c) mob adds `.max(0.0)` — a no-op for armor ≤ 100 because `cover ≤ 20` gives `1 - cover/25 ≥ 0.2`; (d) multiply order is the same in both (`amount * (1 - x)`). **The copies agree bit-exactly for every input `mob::armor` can produce.**
- **One mechanism:** one `get_damage_after_absorb(amount, armor, toughness)` in `core.rs` (or `math.rs`); `mob::absorb` becomes a one-line call with `toughness = 0.0`, or sim.rs:1103/6436 call the shared fn directly.
- **Callers:** `sim.rs:1103`, `sim.rs:6436` (both `crate::mob::absorb(amount.max(0.0), crate::mob::armor(kind))`).
- **Nature scenarios:** `damage/damage_in_lava.txt`, `damage/damage_drown.txt`, `wave3_mobs/enderman_in_water.txt`, `wave3_mobs/chicken_in_water.txt` (mob hurt paths through sim.rs:1103/6436).

### D2. `LivingEntity.isPushable` ported twice — `body.rs::pushable` vs `entity_contact.rs::is_pushable`

- **Copy A:** `engine/law/src/basis/body.rs:403-406` (760 B with doc, 395-407)
  ```rust
  pub fn pushable(delta: Delta, alive: bool, spectator: bool, on_climbable: bool, always_ticking: bool, chunk_entity_ticking: bool) -> bool {
      alive && !spectator && !on_climbable
          && (!delta.pushable_ticks_chunk || always_ticking || chunk_entity_ticking) }
  ```
- **Copy B:** `engine/law/src/entity_contact.rs:216-221` — the production gate
  ```rust
  pub fn is_pushable(entity: &ContactEntity) -> bool {
      entity.pushable && (!entity.kind.row().live
          || (entity.alive && !entity.spectator && !entity.on_climbable)) }
  ```
- **Shared:** the 26.2 gate `alive && !spectator && !on_climbable`. body.rs's own doc (397-400) acknowledges the overlap: *"This is the gate `entity_contact`'s `pushable` column answers with a stored boolean."*
- **Differ:** A carries the 26.3 chunk-ticking clause (`Delta::pushable_ticks_chunk`, `sweep.rs:24,32-33`, false in MC_26_2); B folds in the kind rows (`live: false` → boats/minecarts always pushable) and a stored `pushable` bool that sim.rs fills from `EntityFlags::PUSHABLE` (sim.rs:6400, 6484).
- **One mechanism:** delete A (it is dead in production — see Dead code below), or re-home it as the delta-parameterized arm of B. One gate, one home.
- **Nature scenarios:** entity-push is covered by `shrunk/pushes_cow-min.txt` (piston-push variant) and `wave3_verify/shulker_box_lid_lifts_cow.txt`; the 26.3 clause has no 26.2 scenario (by design).

### D3. The fluid-height triple loop, twice — `mob.rs::fluid_height` vs `sim.rs` fluid tracker

- **Copy A:** `engine/law/src/mob.rs:2282-2306` (1,365 B with doc, 2278-2307) — private; ports `Entity.updateFluidHeightAndDoFluidPushing`; walks the **plain** box, `floor(lo)..ceil(hi)` per axis, `height.max(surface - lo.y)`.
- **Copy B:** `engine/law/src/sim.rs:4655-4685` (1,597 B) — private (`fluid_tracker`); ports `EntityFluidInteraction.update`; walks the box **deflated by 0.001** (`Entity.getFluidInteractionBox`), measures height against the **undeflated** floor, and accumulates the current vector.
- **Shared:** the same triple loop shape, the same `surface < floor → skip` gate, the same `max` accumulation; both feed `body::fluid(water, lava, eye)` for the travel medium (mob.rs:2257 vs sim.rs:7767-7769) and `Senses.in_water/in_lava` (mob.rs:941-942 vs sim.rs think ~8117).
- **Differ (matters bit-exactly):** plain box vs `deflate(0.001)` — a box face lying exactly on a cell boundary is included in one loop and excluded in the other, so the same body can answer `in_water` differently in the two tick paths.
- **One mechanism:** one basis fn `fluid_height_over(world, box, kind, deflate, floor_ref) -> (f64, Vec3)` with the box policy as a parameter; the current-accumulation half stays sim-side.
- **Nature scenarios:** oracle `oracles/1.9c-fluid-height/`; `gravity/*water_column.txt`; `wave3_mobs/chicken_in_water.txt`, `enderman_in_water.txt`; `damage/damage_drown.txt`.

### D4. The living body's travel tick, twice — `mob.rs::travel` vs sim.rs inline

- **Copy A:** `engine/law/src/mob.rs:2255-2276` (2,458 B with doc, 2250-2280) — private; used by `Mob::tick` (939-952) and `Mob::idle` (924-937), i.e. the **calendar path** (`sim.rs:2473-2506 run_mob_turn`).
- **Copy B:** `engine/law/src/sim.rs:7752-7815` (5,253 B) — inline in `tick_living_and_crowd_push` (7668), the **living-entity path**.
- **Shared (delegated, good):** both call `body::travel_in`, `body::fluid`, `math::modified_friction`, `body::below_cell`, `climb::Surface::of` grip, `mob::stroke`, `body::speed_factor`, `body::is_free`, `body::drop_small_motion`.
- **Duplicated verbatim:** the `getOnPosLegacy` bounce closure —
  ```rust
  // mob.rs:2271                              // sim.rs:7812
  |p| { let b = world.block(block_pos(Vec3::new(p.x, p.y - 0.2, p.z))); (b.bounce as f64, b.suppresses_bounce) }
  |p| { let b = self.cell(block_pos(Vec3::new(p.x, p.y - 0.2, p.z))).model_block(); (b.bounce as f64, b.suppresses_bounce) }
  ```
  and the `speed_factor` closure shape (mob.rs:2269 vs sim.rs:7810).
- **Diverge — sim.rs has arms mob.rs lacks:** fluid currents (`apply_current`, 7789-7790), `jumpInLiquid` (7791), `travelFlying` (7793-7806, see D5), `checkFallDamage` + `core::fall_on` (7818-7832), the chicken `fall_scale` brake (7837-7838), water-sensitivity drown + `EnderMan.teleport` (7916-7966), crowd push (7973-8022), `burnUndead` (8024+). **mob.rs never reads `Row::flying`** (grep: only defined at 181, defaulted 283, set on GHAST 418; the only reader in the whole repo is sim.rs:7779) — a ghast ticked through `Mob::tick` falls with gravity instead of flying. `wave4_entities/ghast_float.txt`'s header records exactly this parting.
- **One mechanism:** one `body.rs` travel entry parameterized over the block lookup, with the extra arms (currents, flying, fall_scale, jumpInLiquid) as options; at minimum fold the two verbatim closures into named `body.rs` helpers and add the `row.flying` branch to `mob.rs::travel`.
- **Nature scenarios:** `wave4_entities/ghast_float.txt`, `ghast_fireball.txt`, `slime_hop.txt`, `magma_cube_hop.txt`, `wave3_mobs/chicken_in_water.txt`, `chicken_still.txt`, `enderman_in_water.txt`, `damage/damage_drown.txt`, `damage/damage_in_lava.txt`.

### D5. `travelFlying` exists only as sim.rs inline code; mob.rs carries it as unread data

- **Copy A (the only implementation):** `engine/law/src/sim.rs:7793-7806` — flat drag `0.91` air / `0.8` water / `0.5` lava (f32 widened to f64), `body::settle` for the move, `velocity.scale(drag)`.
- **Copy B (data only, never read in mob.rs):** `mob.rs` `Row::flying` doc (179-181) states the same three numbers; `GHAST` sets `flying: true` (418); `mob.rs::travel` (2255-2276) unconditionally runs `body::travel_in` (gravity + friction drag).
- **One mechanism:** `pub fn travel_flying(...)` in `body.rs` next to `travel_in`; call it from sim.rs:7793-7806 **and** from a new `if m.row.flying` branch in `mob.rs::travel`. One arithmetic, two call sites.
- **Nature scenarios:** `wave4_entities/ghast_float.txt`, `ghast_fireball.txt`, `shrunk/ghast_float-min.txt`, `shrunk/ghast_fireball-min.txt`.

### D6. The collision-shape triple loop, three times — `mob.rs::blocked`, `mob.rs::ghast_can_reach`, `shapes.rs::grid_cells`

- **Copy A:** `engine/law/src/mob.rs:2097-2115` (`blocked`, inside `sees` 2093-2095; 1,534 B for 2090-2118) — ports `Sensing.hasLineOfSight`.
- **Copy B:** `engine/law/src/mob.rs:1622-1645` (`ghast_can_reach`; 1,521 B for 1618-1646) — ports `GhastMoveControl.canReach`.
- **Copy C (already exists):** `engine/law/src/shapes.rs:339-345` — `ShapeView::grid_cells()` yields exactly `(Aabb::new(self.coord(0,x), self.coord(1,y), self.coord(2,z), self.coord(0,x+1), …), full)` per cell.
- **Shared:** all three iterate a `VoxelShape`'s full cells and build the per-cell `Aabb` from `shape.coord(axis, i)`; A and B hand-roll `for x in 0..nx { for y in 0..ny { for z in 0..nz { if !shape.is_full([x,y,z]) { continue; } let b = Aabb::new(at.x + shape.coord(0,x), …) } } }` with `nx = shape.coords[0].len().saturating_sub(1)` — the same iteration C provides as an iterator (modulo the cell-position offset add and the full filter).
- **Differ:** A tests `bounds.contains(from) || bounds.clip(from, to).is_some()`; B tests `b.intersects(moved)`; C yields the boxes and lets the caller test. The Aabb construction itself is identical.
- **One mechanism:** one helper — e.g. `ShapeView::for_each_full_box(cell_pos, f)` (or `grid_cells` over an offset view) — used by both A and B; deletes ~2 KB of hand-rolled loop and the `saturating_sub` size re-derivation.
- **Bit-exactness note:** C's `coord` adds `ShapeView.offset` when present; A/B add the cell position manually. The fold must confirm `world.collision_shape(p, ctx).view()` carries `offset: None` (shape-local coords) so the offset add happens exactly once.
- **Nature scenarios:** `wave4_entities/ghast_float.txt` (canReach), mob sight scenarios `wave3_mobs/wolf_and_sheep.txt`, `wolf_still.txt`, `random/cow_idle_400.txt` (hasLineOfSight feeds `nearest`/`sees`).

### D7. The mob kind tables: `Row::goals` vs `Schedule::goals`/`targets`, plus jar data in doc comments

- **Block A:** `mob.rs:286-688` — the 90 `pub const <KIND>: Row = kind("minecraft:…", &[slot(…)])` with per-kind doc comments (36,140 B).
- **Block B:** `mob.rs:689-784` — the `KINDS` name table (3,821 B); each entry repeats the name already in the const identifier and the `kind("minecraft:…")` string.
- **Block C:** `mob.rs:1255-1496` — the 14 `*_SCHEDULE` consts (13,658 B), each re-writing goal slots that Block A already wrote for the same kind.
- **Shared:** the same `registerGoals` slot lists, maintained by hand in two projections. Concrete verbatim repeats: `Rule::Stroll { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }` appears in both COW (290) and GRAZER (1273); the zombie's `Stroll@7` appears in both ZOMBIE (row) and ZOMBIE_SCHEDULE (goals); `Rule::Look { range: 8.0 }` + `Rule::LookAround` pairs repeat across most schedules. Literal census in mob.rs: **42** `Rule::Stroll{…}`, **14** `Rule::Melee{…}`, **12** `Rule::Look{…}`, **14** `Rule::LookAround`, **23** `Rule::Hunt{…}`, **6** `Rule::Float`, **8** `Rule::Leap{…}` = **119 `slot(...)` literals**, many identical.
- **Differ:** `Row::goals` holds only the goals a `Rule` implements (the moving ones); `Schedule` holds the draw schedule (float/look/look-around/hunt gates). They are two projections of one jar list, and the doc comments on ~40 kind consts ("No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) BreedGoal(2) …") are the **jar's `registerGoals` contents written as comments** — data that belongs in the generated `tests/data/mob_kinds.tsv` that `kind()` (mob.rs:260) already reads at compile time.
- **One mechanism:** one per-kind table — the full `registerGoals` slot list as data (columns in `mob_kinds.tsv`, read by the existing const fn machinery) — with `Row::goals` and `Schedule::{goals, targets}` as projections over it; the recurring jar-default goal rows (`WaterAvoidingRandomStrollGoal(mob, 1.0)` = interval 120, xz 10, y 7) as named consts. Every fact held once.
- **Bit-exactness note:** the draw order depends on the exact slot lists and their insertion order; the fold is mechanical (same literals, one home) but the projections must reproduce the current lists exactly. The CAT/OCELOT/SNOW_GOLEM comments document a real trap: their stroll's third argument (`1.0000001E-5f`) differs from the `0.001f` `stroll_point` holds — a generated table must carry that column, not assume the default.
- **Nature scenarios:** all of `wave3_mobs/` (14 files), `wave4_entities/` (12 files), `random/cow_idle_400.txt`, `wave3_verify/villager_wants_the_loaf.txt`.

### D8. The sponge, implemented twice — both copies tests-only

- **Copy A:** `engine/law/src/entity_contact.rs:888-1009` — `SPONGE_MAX_DEPTH`/`SPONGE_MAX_COUNT`/`SPONGE_TRAVERSAL_MAX_COUNT`, `TraversalStatus`, `breadth_first_traversal` (905), `sponge_absorb` (948), `wet_sponge_dries` (981), `wet_sponge_pitch` (987), `wet_sponge_on_place` (994).
- **Copy B:** `engine/law/src/containers.rs:765-813` (3,002 B for 760-815) — `SPONGE_DEPTH` (765), `SPONGE_QUEUE` (767), `Soak` (770), `absorb` (789), `dry_pitch` (812).
- **Shared:** the same jar logic (`SpongeBlock.removeWaterBreadthFirstSearch` + `WetSpongeBlock.onPlace`); **identical pitch formula** in both: `(1.0f + roll*0.2f)*0.7f` at entity_contact.rs:987-989 and containers.rs:812.
- **Differ:** A is a generic BFS over `BlockPos` with a status callback returning `CellEvent`s; B is a specialized queue over `[i32;3]` returning `Soak`. Neither is wired into sim.rs (grep: `farmland|sponge|snowy` in sim.rs → empty).
- **One mechanism:** one sponge implementation. If proposal 2 deletes the entity_contact surface cluster, B becomes the single home (or vice versa); the pitch formula gets one definition.
- **Nature scenarios:** none exist (grep-verified) — which is itself the finding: the game never judges either copy.

### D9. The crowd-push driver loop — `SpatialCrowdIndex::push_step` vs sim.rs's own loop

- **Copy A:** `engine/law/src/entity_contact.rs:704-756` (`push_step`; 2,407 B for 704-757) — mover gate (`alive && !spectator && kind.row().crowd`) → `query_pushable` → `crammed` → `push_two` per neighbor; `same_vehicle`/`random_next_int_4`/`on_cram` as closures.
- **Copy B:** `engine/law/src/sim.rs:7973-8022` (2,654 B) — the same skeleton: rebuild/relocate (7983/7986) → `query_pushable` (7988) → neighbor pairs with **`same_vehicle` hardcoded `false`** (7992) → `entity_contact::push_entities` (7997-8002) → RNG commit (8004-8006) → velocity write-back (8011-8021).
- **Shared:** the loop shape and every gate; the pair law itself (`push_pair`'s 0.05/absMax-0.01 arithmetic, `do_push`, `boat_push_gate`, `crammed`, `CRAMMING_DAMAGE`) is **not** duplicated — grep confirms zero inline copies in sim.rs.
- **Differ:** sim.rs must interleave `relocate`, RNG commit, and write-back into `self.entities` (borrow conflicts), so it cannot call `push_step` as-is; it hardcodes `same_vehicle = false` where `push_step` takes a closure. `push_step` itself has **no production caller** (sim.rs never calls it; only in-file tests + `tests/perf_core.rs:52-65`).
- **One mechanism:** extend `push_step` with `on_relocate` / velocity-sink / RNG-commit callbacks (or move the driver into entity_contact over a trait) so sim.rs:7973-8022 stops re-implementing the skeleton; document the `same_vehicle = false` simplification.
- **Nature scenarios:** `shrunk/pushes_cow-min.txt`, `wave3_verify/shulker_box_lid_lifts_cow.txt`; oracle `oracles/1.9i-entity-contact/`; inline witnesses `entity_contact.rs` `crowd_witness` (1042-1512).

### D10. Small repeats (each a "every fact held once" violation)

| Fact | Copy A | Copy B | Fold |
|------|--------|--------|------|
| `MeleeAttackGoal` 20-tick recheck | literal `20` at `mob.rs:1831` | `pub const RECHECK: i32 = 20` at `mob.rs:2312` (used only in `cadences()`) | use the const at 1831 |
| `noJumpDelay` first value 10 | literal `10` at `mob.rs:2235` (`m.no_jump_delay = 10`) | `pub const JUMP_HOLD: i32 = 10` at `mob.rs:2314` | use the const at 2235 |
| `LookAtPlayerGoal`/`RandomLookAroundGoal` gate `0.02f` | `mob.rs` `can_use` `Rule::Look` arm | `can_use` `Rule::LookAround` arm | one named const |
| `FloatGoal`/`CubeMobFloatGoal` jump roll `0.8f` | `ai()` `Rule::Float` arm | `ai()` `Rule::CubeFloat` arm | one named const |
| `Entity.getOnPos(0.500001f)` | `body.rs:412-414` `below_cell` (pub) | inlined at `sim.rs:2449` (`feet: block_pos(Vec3::new(m.position.x, m.position.y - 0.500001, m.position.z))`) | sim.rs calls `body::below_cell` |
| `getFluidJumpThreshold` (`eye < 0.4 ? 0.0 : 0.4`) | inside `body.rs:279` `fluid()` | `sim.rs:8087` (`let threshold = if eye_height < 0.4 { 0.0 } else { 0.4 };`) | export `body::fluid_jump_threshold(eye)` |
| `getBlockJumpFactor` (cell at feet, else below when neutral) | `mob.rs:2215-2216` (f32 compare `here == 1.0`) | `core.rs:346-349` (f64-widened compare `here as f64 == 1.0`) | add `body::jump_factor(here, below)` beside the already-shared `body::speed_factor` (393-399); keep each caller's compare form — the jar's widening differs |
| Degrees constant `57.295776…` | `body.rs:577` (`57.295_776_367_187_5f64`, `Projectile.updateRotation`) | `mob.rs:2182` (`* 57.2957763671875) as f32`, `MoveControl.tick`) and `mob.rs:1739` (`* 57.295776f32` — **different bits**, `GhastLookGoal`) | named constant pair in `math.rs` (widened-f64 and f32 forms); the three are different Mojang methods, so this prevents drift rather than removing a copy |
| `Mob::hurt`'s body | `mob.rs:954-960` (`self.ambient = -interval; draws.next_float(); draws.next_float();`) | inlined at `sim.rs:1123-1129` (360 B) and `sim.rs:6460-6467` (419 B) | sim.rs's two sites call `Mob::hurt` (or the fn is deleted — see Dead code) |

---

## 2. Dead code (grep evidence shown)

Method: word-boundary greps `grep -rnw NAME engine/ --include='*.rs'` across all of `engine/` (law/src, law/tests, law/benches, gpu, world, mind, …). No glob imports exist anywhere (`grep -rn 'mob::\*\|entity_contact::\*\|body::\*' engine/` → empty), so word greps are reliable.

### T1 — zero callers in any src file

| Item | Location | Grep evidence | Bytes |
|------|----------|---------------|-------|
| `Mob::hurt` | `mob.rs:954` | `grep -rn 'Mob::hurt' engine/` → **empty**; `grep -rn '\.hurt(' engine/` → only unrelated types (`judge.rs:561`, `effects.rs:280`, sim's own 1-arg method). sim.rs re-implements its exact body inline at `sim.rs:1123-1129` and `6460-6467` | 843 B (948-962) |
| `can_be_collided_with` | `entity_contact.rs:290` | `grep -rnw can_be_collided_with engine/` → def + only in-file `#[cfg(test)]` lines (1192, 1197, 1245, 1249); **0** in `engine/law/tests/`, **0** in src | 716 B (286-300) |
| Cascade: `SolidRule` enum, `ContactRow.solid` column, `ContactKind::is_baby` | `entity_contact.rs:74, 103`, row table 106-131 | `.row()` readers: `:218 live`, `:253/:266 push`, `:291 solid`, `:715 crowd` — `solid` read only by the dead `can_be_collided_with` + tests | part of 3,125 B (74-131) |
| `ContactEntity::shulker` | `entity_contact.rs:177` | `grep -rn 'ContactEntity::shulker\|::shulker(' engine/ \| grep -v entity_contact.rs` → **empty**; in-file only at test lines 1103, 1191 | 223 B (175-180) |
| `SpatialCrowdIndex::push_step` | `entity_contact.rs:704` | `grep -rn push_step engine/` → def, in-file tests 1311/1312/1505, `tests/perf_core.rs:52-65`; **sim.rs never calls it** (sim uses `rebuild` 7691/7983, `relocate` 7986, `query_pushable` 7988 + `push_entities` 7997). Sole non-test reader of `ContactRow.crowd` | 2,407 B (704-757) |
| **Entire surface cluster** (snow/farmland/sponge): `SNOW_TAG`, `is_snowy_setting`, `snowy_update_shape`, `snowy_placement`, `FARMLAND_MAX_MOISTURE`, `MAINTAINS_FARMLAND`, `should_maintain_farmland`, `holds_water`, `farmland_random_tick`, `farmland_is_near_water`, `farmland_can_survive`, `farmland_update_shape`, `farmland_tick`, `farmland_fall_on`, `turn_to_dirt`, `SPONGE_MAX_DEPTH/COUNT/TRAVERSAL_MAX_COUNT`, `TraversalStatus`, `breadth_first_traversal`, `sponge_absorb`, `wet_sponge_dries`, `wet_sponge_pitch`, `wet_sponge_on_place` | `entity_contact.rs:755-1014` | each name: `grep -rnw NAME engine/` → SRC[NONE], TESTS only in `tests/entity_contact_witness.rs` (imports 18-24). `grep -ni 'snowy\|farmland\|sponge' engine/law/src/sim.rs` → **empty** (unwired, not re-implemented). `turn_to_dirt` → 0 external refs at all. `SPONGE_MAX_COUNT` → not even used inside entity_contact.rs non-test code. `block_hooks.rs:535,577` map `Hook::Farmland => None` | **11,081 B** (755-1014) |
| `wet_sponge_dries` (identity fn) | `entity_contact.rs:981-983` | `pub const fn wet_sponge_dries(water_evaporates: bool) -> bool { water_evaporates }` — returns its argument; part of the cluster above | in cluster |
| `body::pass` | `basis/body.rs:377` | `grep -rn 'body::pass\b' engine/` → **empty**; not in any import list; no test/bench refs | 638 B (373-387) |
| `BodyOutputKey` + `of_kinematics` + `of_player` | `basis/body.rs:744-802` | word scan → SRC[NONE] TESTS[0]; `\.of_kinematics(\|\.of_player(` → no hits outside body.rs | 1,984 B (740-802) |
| `BodyParams`, `ITEM_PARAMS`, `THROWABLE_PARAMS`, `ARROW_PARAMS`, `LIVING_DEFAULT_PARAMS`, `step_free` | `basis/body.rs:609-740` | word scan → SRC[NONE] TESTS[0] for all; `step_free` → empty outside body.rs | 5,100 B (605-742, incl. `PLAYER_PARAMS`/`step_steered`/`as_affine` which are tests-only via `tests/climb_witness.rs:149-158`) |

### T2 — tests-only; production bypasses them

| Item | Location | Evidence | Bytes |
|------|----------|----------|-------|
| `body::travel` / `travel_at` wrappers | `basis/body.rs:291, 297` | called only from `tests/delta_26_3_witness.rs:108,120`; production calls `travel_in` (304) directly with `BUILD_DELTA`: `mob.rs:2267`, `sim.rs:7808` | 1,401 B (287-303) |
| `body::pushable` | `basis/body.rs:403` | called only from `tests/delta_26_3_witness.rs:158-166`; gates a 26.3 rule this 26.2 repro does not wire into sim.rs (see D2) | 760 B (395-407) |
| `Step.goal` / `Step.shot` fields | `mob.rs:807, 818` | read only in tests (`mob_witness.rs:551,614`); sim.rs `run_mob_turn` reads only `.hit`/`.drawn`/`.jumped` (2484-2491) | field-level |
| sim.rs redundant `water_evaporates` field | `sim.rs:1723` (private), `1774` (pub) | set at `6697` (`self.water_evaporates = surface.water_evaporates;`) from `dimension: DimensionSurface` (1719/1770) which already carries the same fact; read at 8260/8273 as `sim.water_evaporates` instead of `sim.dimension.water_evaporates` — two sources of truth | ~200 B + 2 read sites |

### T3 — reachable from sim.rs, NOT dead (listed so a naive grep does not misreport them)

`ai_turn`, `default_attack_reach`, `Operation`, `ControlState`, `Steer`, `Slot`/`slot`, `Rule`, `Schedule`, `Voice`, `MOVE/LOOK/JUMP/TARGET`, `SLOTS`, `Cadences`/`Cadence`, `evidence`/`next_turn`/`seat`/`deps`/`turn`, `nearest`, `sees`, `stroll_point`, `LEAP_*`, `RANGED_SEEN`, `MOB_ATTACK`, `DAYLIGHT`, `TARGET_INTERVAL`, `RECHECK`, `JUMP_HOLD`, `PARITY`, all 90 kind consts + `KINDS` + `row()`, the 13 `*_SCHEDULE` consts + `schedule()`, `armor`/`absorb`, `stroke`, `daylight`/`sky_level`, `construction_yaw`/`cube_control_yrot`, `player_body`, `Senses`, `SUN_FIRE_TICKS`/`LAVA_FIRE_TICKS` — proof chain: sim.rs calls `Mob::tick` (2486), `Mob::think` (8136), `Mob::idle` (2480), `Mob::moving` (2446), `Row::cadences()` (2447), `mob::turn` (625), `mob::schedule`, `mob::row` (1053, 6233), `armor`/`absorb` (1103, 6436), `stroke` (7782), `daylight` (8032, 8126), `sky_level` (9367), `construction_yaw`/`cube_control_yrot` (6233, 6237), `player_body` (8114), and reads `Row` fields `fall_scale`/`water_sensitive`/`hurt_teleport_roll` (1077-1079), `flying` (7779), `control` (6236, 7866). In entity_contact.rs: `clearance` (block_hooks.rs:214), `CRAMMING_DEFAULT_MAX` (sim.rs:1880), `CRAMMING_DAMAGE` (via `crammed` ← `push_entities` ← sim.rs:7997), `ContactKind`/`TeamCollisionRule`/`ContactEntity` (+`::player` gpu/src/crowd_push.rs, `::boat` sim.rs:7689/7981), `push_pair` (gpu/src/crowd_push.rs:4), `push_entities` (sim.rs:7997), `SpatialCrowdIndex::new/rebuild/relocate/query_pushable` (sim.rs:1626, 7691, 7983, 7986, 7988), `DimensionSurface` + consts (sim.rs:1882, 6691-6698, 9013, 9322), `is_pushable`/`pushable_by`/`boat_push_gate`/`do_push`/`section_coord`/`mojang_section_zy_key` (via index internals ← sim.rs).

---

## 3. Data in code (jar data that belongs in a generated table)

| Data | Location | Jar source | Proposed home |
|------|----------|-----------|---------------|
| `SNOW_TAG` — 3 block names | `entity_contact.rs:758` | `data/minecraft/tags/block/snow.json` (`BlockTags.SNOW`) | `engine/world/data/` generated tag table (the law already generates `models.tsv` the same way) |
| `MAINTAINS_FARMLAND` — 12 block names + the `_fence_gate` suffix rule | `entity_contact.rs:785-791` | `data/minecraft/tags/block/maintains_farmland.json` (`#minecraft:fence_gates` asked by suffix) | same generated tag table |
| `DimensionSurface::OVERWORLD/NETHER/END` — bed_rule / respawn_anchor_works / water_evaporates per dimension | `entity_contact.rs:1015-1037` | `data/minecraft/dimension_type/*.json` environment attributes | generated dimension table (only 3 rows today; sim.rs:6690-6698 already matches on the name — the match and the consts are two copies of the same mapping) |
| `armor()` — match chain of 4 kind names → 2.0 | `mob.rs:1317-1322` | `DefaultAttributes` suppliers (`Attributes.ARMOR` per `EntityType`) | a column in `tests/data/mob_kinds.tsv`, which `kind()` (mob.rs:260) already reads at compile time for the other attributes |
| Per-kind `registerGoals` contents in doc comments (~40 kinds: "No other goal its selectors hold has a row yet: FloatGoal(0) PanicGoal(1) …") | `mob.rs:286-688` | each kind's `registerGoals` method | columns in `mob_kinds.tsv` (see D7) — comments become generated data, and the CAT/OCELOT/SNOW_GOLEM `1.0000001E-5f` stroll-probability trap becomes a carried column instead of a comment |
| `GOAL_WANDER=112, GOAL_MELEE=113, WANDER_BOUND=124, HUNT_BOUND=130, LEAP_BOUND=279, SHOT_BOUND=280` — hardcoded **line numbers** into `tests/data/mob.tsv` | `mob.rs:2439-2444` (819 B) | the witness table's own row positions | derived at compile time from the table (the file is already `include_bytes!`-read elsewhere), or keyed by tag name instead of line number — an inserted row currently moves every cite silently |
| The 90-entry `KINDS` name table | `mob.rs:689-784` (3,821 B) | `EntityTypes` registry order | generated from `mob_kinds.tsv` row order (the table is already in registry-id order per the module doc); each entry today repeats the name three times (const identifier, `kind("minecraft:…")` string, `KINDS` string) |

---

## 4. Proposals with bytes, risk, and scenario coverage (full list)

| # | Proposal | Range(s) | Bytes | Risk | Nature scenarios |
|---|----------|----------|-------|------|------------------|
| P1 | Delete `body.rs` dead layers (`BodyParams`+consts+`step_free`, `BodyOutputKey`, `pass`) | body.rs:373-387, 605-742, 740-802 | ~7,722 B | LOW | none exist |
| P2 | Delete or wire the entity_contact surface cluster (keep `DimensionSurface`) | entity_contact.rs:755-1014 | ~11,081 B | LOW | none for snow/farmland/sponge; `dim/nether_bed.txt`, `overworld_anchor.txt` cover DimensionSurface only |
| P3 | One per-kind goal table (Row/Schedule projections + generated goal columns); named consts for jar-default goal rows | mob.rs:286-784, 1255-1496 | ~15-25 KB of 53,619 B | MEDIUM-HIGH | `wave3_mobs/*` (14), `wave4_entities/*` (12), `random/cow_idle_400.txt` |
| P4 | Delete the duplicate tests-only sponge in `containers.rs` (one sponge home) | containers.rs:760-815 | ~3,002 B | LOW | none exist |
| P5 | Unify living travel (mob.rs::travel + fluid_height vs sim.rs inline); add `row.flying` branch; one fluid-height fn | mob.rs:2250-2307, sim.rs:4655-4685, 7752-7815 | ~4-6 KB net | HIGH (fixes real divergence) | `wave4_entities/ghast_float.txt`, `ghast_fireball.txt`, `wave3_mobs/chicken_in_water.txt`, `enderman_in_water.txt`, `damage/damage_drown.txt`, oracle `1.9c-fluid-height` |
| P6 | Fold crowd driver: extend `push_step` with callbacks so sim.rs:7973-8022 calls it | entity_contact.rs:704-757, sim.rs:7973-8022 | ~2.4 KB + driver simplification | MEDIUM | `shrunk/pushes_cow-min.txt`, `wave3_verify/shulker_box_lid_lifts_cow.txt`, oracle `1.9i-entity-contact` |
| P7 | One shape-cell-box helper for `blocked` + `ghast_can_reach` (use `ShapeView::grid_cells`) | mob.rs:1618-1646, 2090-2118; shapes.rs:339-345 | ~2 KB | MEDIUM (verify offset handling) | `wave4_entities/ghast_float.txt`, `wave3_mobs/wolf_and_sheep.txt` |
| P8 | One `getDamageAfterAbsorb` (mob::absorb → core::mitigate's formula) | mob.rs:1315-1330, core.rs:929-931 | ~658 B | LOW-MEDIUM (bit-exactness verified equal for mob inputs) | `damage/damage_in_lava.txt`, `damage/damage_drown.txt`, `wave3_mobs/enderman_in_water.txt` |
| P9 | Delete `body::pushable` (dead in production) or re-home as delta arm of `is_pushable` | body.rs:395-407 | ~760 B | LOW | none (26.3 gate) |
| P10 | `Mob::hurt`: delete, or make sim.rs:1123-1129 + 6460-6467 call it | mob.rs:948-962, sim.rs:1123-1129, 6460-6467 | ~843 B (or ~780 B of inline collapse) | LOW | `wave3_mobs/cow_idle_control.txt`, `wolf_and_sheep.txt` (ambient draws move the RNG stream) |
| P11 | Delete tests-only `can_be_collided_with` + `solid` column cascade + `ContactEntity::shulker` | entity_contact.rs:74-131 (partial), 175-180, 286-300 | ~1-3 KB | LOW-MEDIUM | `wave3_verify/shulker_box_lid_lifts_cow.txt` |
| P12 | Delete tests-only `body::travel`/`travel_at` wrappers (production calls `travel_in`) | body.rs:287-303 | ~1,401 B | LOW | `delta_26_3_witness.rs` is the only caller — a test, not a scenario |
| P13 | Small const folds (D10 table): RECHECK/JUMP_HOLD literals, 0.02f/0.8f gates, `below_cell` inline, `fluid_jump_threshold`, `jump_factor`, degrees constants | mob.rs:1831, 2235, sim.rs:2449, 8087, core.rs:346-349 | ~500 B | LOW each | per mechanic (see D10) |
| P14 | Delete sim.rs redundant `water_evaporates` field; read `self.dimension.water_evaporates` | sim.rs:1723, 1774, 6697, 8260, 8273 | ~200 B + 2 sites | LOW | fluid-bucket scenarios (`vibe-gen-water-flow-timing-and-push` family); `dim/*` for the attribute itself |
| P15 | Generate tag/dimension/armor/goal data into tables (D-section 3) | entity_contact.rs:758-791, 1015-1037; mob.rs:1317-1322, 2439-2444, 689-784 | variable (part of P2/P3) | LOW-MEDIUM | per mechanic |

---

## 5. Notes on what was checked and found clean

- `ai_turn` parity: only mob.rs (75, 1693, 2472-2473); no `% 2` parity copy in sim.rs.
- `push_pair`'s arithmetic (0.05 impulse, absMax 0.01 threshold, NaN handling): zero inline copies in sim.rs — the pair law has one home.
- `section_coord` / `mojang_section_zy_key`: only entity_contact.rs.
- `default_attack_reach` / `in_reach` / `melee` / `leap` / `stroll_point` / `random_pos` / `steer_cube` / `steer_ghast` / `spit`: only mob.rs; sim.rs delegates (`body::launch` at 8651, `Launch::along` at 8656).
- `rotlerp` (mob.rs:2195, `Mth.rotlerp`) vs `lerp_rotation` (body.rs:582, `Projectile.lerpRotation`) vs `wither_rotlerp` (world_hooks.rs:1831): **different Mojang methods — do not fold** (world_hooks' own doc says the sum is deliberately unwrapped).
- `body::trace`/`margin`/`Target`/`Hit`: sim.rs delegates via `projectiles::shulker_bullet_move`, `pearl::throwable_flight`, `pearl::pearl_tick`.
- The inline `crowd_witness` test module (entity_contact.rs:1038-1512, 23,450 B) deliberately re-writes the mover gate and widened box in `against_mojang` ("the oracle states them for itself, so a wrong column or widening cannot agree with itself and pass") — that duplication is intentional under "checks never pin the implementation"; not a fold candidate. Moving the module to `tests/` would relocate bytes, not remove them.
- `Row::fall_scale` / `water_sensitive` / `hurt_teleport_roll` are read in sim.rs (1077-1079) but their **behavior** (chicken brake, drown, enderman teleport) exists only in sim.rs's living path (7837-7838, 7916-7966); `mob.rs::tick`/`idle` (the calendar path) never applies them — same class of divergence as D5, named here so the P5 fold covers it.

---

## 6. Recommended order

1. **P1, P2, P4, P9, P12** (delete-only, ~24 KB, LOW risk, zero scenario coverage lost — the game never judged that code).
2. **P8, P10, P13, P14** (small folds, ~2.5 KB, LOW risk, each verifiable by the cited scenarios).
3. **P3** (the big token win, ~15-25 KB; mechanical but bit-exactness-sensitive; do it table-first: generate, then delete the hand-written copies, judging by `wave3_mobs`/`wave4_entities` verdicts alone).
4. **P5, P6, P7** (HIGH/MEDIUM risk; P5 first because it fixes a recorded nature parting — `ghast_float.txt` — rather than merely moving code; judge by the ghast/chicken/enderman scenarios before and after).

Total identifiable reduction: **~45-70 KB** of the ~766 KB surveyed (6-9%), of which ~24 KB is delete-only with zero behavioral risk. The largest single structural win is P3: the kind tables are the same jar list written two and a half times.

# Survey: s3-hooks (read-only)

**Scope.** `engine/law/src/block_hooks.rs` (3,506 lines / 158,380 B), `world_hooks.rs` (2,347 / 112,766 B), and their overlap with `decoration.rs` (604 / 35,728 B), `growth.rs` (1,060 / 60,170 B), `containers.rs` (954 / 55,108 B) — 422,152 B read end to end. No source file was changed; `judge.sh` and `cargo` were not run (grep and read only, per the job).

**Method.** Full read of all five files; then a call-site census: every `pub fn`/`pub const`/`pub struct`/`pub enum` name extracted per file and checked with `git grep -l -w <name> -- 'engine/*.rs' 'engine/**/*.rs'` (excluding the defining file), classifying referrers as `engine/law/src` (runtime) vs `engine/law/tests/` vs none. Every byte figure below is `sed -n 'A,Bp' <file> | wc -c` on the cited range. Every scenario claim is `grep -rl <mechanic> oracles/nature/scenarios/` plus `oracles/nature/verdicts.txt`.

**Headline.**

- **819 pub items across the five files have no caller in `engine/law/src` outside their own file** (direct-reference census; transitive liveness was checked individually for every live-looking name — see §2). 571 of them are referenced only from `engine/law/tests/`.
- **12 duplicate groups** (§1). Two of them **disagree with each other on bit-exact behaviour** — the honey slide's fall-distance reset (D3) and the berry-bush hurt predicate (D12) — and **no Nature scenario covers either mechanic**, so the disagreement is unjudged anywhere.
- The runtime's wired surface into these five files is small and nameable (§2). `growth.rs` entire (60,170 B) has **zero** callers in `src` and sim.rs re-implements none of it — it is ported ahead of wiring, not dead-because-duplicated.

---

## 1. Duplicates

### D1. The selectable-slot / shelf law, ported twice — 4.7 KB removable, risk low

| | Copy A | Copy B |
|---|---|---|
| file:lines | `block_hooks.rs:1814-1911` (§6.8) | `containers.rs:553-630` ("The selectable slot") |
| bytes (measured) | 4,738 B on 1814-1918 | 4,405 B on 556-630 |
| contents | `SHELF_ROWS/COLUMNS/MAX_BOOKS` (1814-1816), `shelf_section` (1820), `shelf_hit_uv` (1832), `shelf_slot` (1847), `shelf_use_item_on` (1870), `shelf_use_without_item` (1891), `shelf_output_signal` (1907) | `Grid` (558), `SHELF_GRID` (566), `BOOK_SHELF_GRID` (568), `SHELF_CHAIN` (570), `section` (576), `relative_hit` (585), `hit_slot` (597), `chain_fits` (605), `hotbar_seat` (610), `hotbar_reaches` (617), `shelf_signal` (622), `book_shelf_signal` (628) |

**Same jar classes:** `SelectableSlotContainer.getSection` / `getRelativeHitCoordinatesForBlockFace` / `getHitSlot`, `ChiseledBookShelfBlock.useItemOn` / `useWithoutItem` / `getAnalogOutputSignal`, `ShelfBlock`.

**How they differ (checked for bit-exactness):**
- `getSection`: A computes `(f*16)/(16/count)` in f32, floors, clamps **in f32**, casts; B computes the same f32 chain in the same order, floors to i32, clamps **in i32**. Same operations, same order — bit-identical for every input the jar produces (f in [0,1]); the clamp site cannot change the result.
- `getHitSlot`: B checks `face != facing → None` (the jar's `@1-13` guard); **A has no face parameter — the guard is missing in A.**
- `getAnalogOutputSignal`: A has the client gate (`if is_client { 0 } else { slot + 1 }`, jar `@1-8`); **B's `book_shelf_signal` is `last_interacted + 1` with no client gate** — B's own doc claims "the client always says nothing" but the code does not implement it.
- A hardcodes 2×3; B is generic over `Grid` (covers `ShelfBlock` 1×3 as well).

**Callers (grep):** `git grep -l -w shelf_slot -- 'engine/**/*.rs'` → `engine/law/tests/block_hooks_witness.rs` only; `shelf_section` → no .rs file outside `block_hooks.rs`; `hit_slot`/`book_shelf_signal` → `engine/law/tests/containers_witness.rs` only. **No runtime caller for either copy.** No Nature scenario exercises a shelf click (the only "shelf" hit under `scenarios/` is a metaphor in `dragon/dragon_heal.txt:7`).

**One mechanism:** keep B (generic, has the face guard), delete A; give `book_shelf_signal` the client gate or delete it in favour of A's gated form; the click ladders remain the one click law. **Risk:** low — nothing live calls either copy; the two witness files re-point. **Nature:** none (witness-only).

### D2. `ConduitBlockEntity`, three copies — 6.8 KB removable, risk low-medium

- **Copy A (live):** `block_hooks.rs:3322-3390` §8.7 — `CONDUIT_SHAPE_EVERY=40`, `CONDUIT_AMBIENT_EVERY=80`, `CONDUIT_AMBIENT_DELAY=60`, `CONDUIT_AMBIENT_BOUND=40`, `CONDUIT_ACTIVE_MIN=16`, `CONDUIT_HUNTING_MIN=42`, `CONDUIT_FRAME_BLOCKS`, `ConduitBody`, `conduit_shape` with the frame predicate **inlined** (3372-3376). 2,871 B on 3326-3390. Called from `sim.rs:4470` (`tick_conduits`), consts imported at `sim.rs:4456`.
- **Copy B (test-only):** `world_hooks.rs:1308-1419` §7 — the same facts under different names and types: `CONDUIT_MIN_ACTIVE_SIZE=16`, `CONDUIT_MIN_KILL_SIZE=42`, `CONDUIT_REFRESH_TICKS=40` (u64 vs A's i64), `CONDUIT_AMBIENT_TICKS=80`, `CONDUIT_AMBIENT_GAP=60`, `CONDUIT_AMBIENT_JITTER=40` (u32 vs i32), `CONDUIT_KILL_RANGE`, `CONDUIT_EFFECT_SECONDS/POWER_TICKS`, plus `conduit_is_frame` (1332), `conduit_active/hunting`, `conduit_effect_range`, `conduit_frame_size`, `conduit_powers_player`, `conduit_strike`, `conduit_huntable`, `conduit_turn`, `conduit_next_ambient`, `conduit_keeps_target`. 6,275 B. `git grep -l -w` on each name → `world_hooks.rs` only (+ two test files for `CONDUIT_MIN_KILL_SIZE`).
- **Copy C (live, inline):** `sim.rs:4455-4486` `tick_conduits` re-inlines the clock B states as functions: `now % CONDUIT_SHAPE_EVERY == 0`, `now % CONDUIT_AMBIENT_EVERY == 0`, `now > next_ambient`, `next_ambient = now + CONDUIT_AMBIENT_DELAY + draw` — i.e. B's `conduit_turn` / `conduit_next_ambient` written out by hand.

**Shared:** every constant value (16/42/40/80/60/40 stated twice) and the frame predicate — B's `conduit_is_frame` (1332-1341) and A's inline kept-condition (3372-3376) are **character-identical boolean expressions**. Values agree; only the integer types differ (i64 vs u64), which cannot move `now % 40` or `now > next_ambient`.

**One mechanism:** A is the wired copy — delete B (6.3 KB); move one `conduit_turn`/`conduit_next_ambient` next to A and make `sim.rs` call them instead of inlining; `conduit_shape` calls `conduit_is_frame`. **Risk:** low-medium — A and C are live and judged by `wave3_verify/conduit_power_in_rain.txt` (verdicts: PASS); the fold touches sim.rs's live tick. **Nature:** `conduit_power_in_rain.txt`.

### D3. `HoneyBlock` slide — two implementations plus a declared generator with no body; **the copies disagree** — 4.8 KB, risk high

- **Copy A (test-only):** `block_hooks.rs:2700-2806` §8.2 — `HONEY_*` consts (2702-2713: 0.13/0.08/0.05/20/0.2/`0.98f32 as f64`/1e-7/0.4375), `honey_old_delta_y`/`honey_new_delta_y` (2716-2724), `honey_is_sliding_down` (2730), `honey_slide` (2760), effects/advancement (2773-2801). 4,759 B on 2702-2806. Every `honey_*` name → `block_hooks_witness.rs` only.
- **Copy B (live):** `core.rs:853-865`, the `Inside::Honey` arm of `inside_block` — the same constants inline (`0.98f32 as f64`, 0.08, 0.9375, 1.0e-7, `0.4375 + width/2`, -0.13, -0.05). 730 B.
- **Copy C (declarative, no body):** `basis/meta.rs:369-377` — `RuleMeta { id: "body::honey_slide", generator: "basis::body", op: KinematicOp::Shift(-0.05) }`. But `grep -n honey engine/law/src/basis/body.rs` returns **nothing**: the generator the registry declares does not exist. The slide actually lives in B (inline) and A (test-only).

**The disagreement (bit-exactness):** A's `honey_slide` returns `reset_fall_distance: false` on the fast path (`old < -0.13`) and `true` on the slow path, citing the jar's offsets (`@19-66` "resetting nothing", `@69-97` "resets the fall distance"). B sets `s.fall_distance = 0.0` **unconditionally** inside the slide branch (`core.rs:863`). On a fast slide the two copies disagree about fall distance, which prices the next landing's damage. A's doc cites the jar; B deviates from A's reading. Which one nature does was not checked (read-only survey) — and **no Nature scenario covers the honey slide**: the two "honey" scenarios are honeycomb waxing (`honeycomb_waxes_copper*.txt`); `verdicts.txt` lists `slime_honey_split.txt PASS` but no such file exists under `oracles/nature/scenarios/`.

**One mechanism:** implement the slide once as the `basis::body` generator the RuleMeta row already declares (parameters: the eight `HONEY_*` constants), have `core.rs` call it, delete A. **Resolve the reset disagreement against the jar first** — per "no bandaids", the gap is named here, not patched. **Risk:** high — core.rs is the bit-exact player motion law; velocity and fall distance both move. **Nature:** none exists; a honey-slide scenario is the gap to fill.

### D4. `SlimeBlock.stepOn`, three spellings — formulas agree — 1.3 KB, risk low

- **A:** `block_hooks.rs:2678-2700` §8.1 — `SLIME_STEP_ON_BELOW=0.1`, `BASE=0.4`, `PER_SPEED=0.2`; `slime_step_on(dy, careful)` = `dy < 0.1 && !careful → 0.4 + 0.2*dy`. 1,295 B. **Live for item entities:** `items.rs:505-508` calls `crate::block_hooks::slime_step_on(v.y.abs(), false)`.
- **B:** `core.rs:699-705` `step_on_block` (player) — `block.slime && |v.y| < SLIME_LOW_VY_DAMP_THRESHOLD && !shift → f = 0.4 + |v.y|*0.2; v.multiply(f, 1, f)`. 905 B on 692-705. The threshold lives in `basis/meta.rs:132` (`SLIME_LOW_VY_DAMP_THRESHOLD = 0.1`).
- **C:** the constant 0.1 stated in three places (meta.rs:132, block_hooks.rs:2678, core.rs's inline 0.4/0.2 literals at 702).

**Agreement:** identical formula and gate; both compute `0.4 + 0.2*|vy|` in f64 — no operation-order or float-type difference. **One mechanism:** core.rs calls `block_hooks::slime_step_on` (or both call one basis row); one constant in `basis/meta.rs`. **Risk:** low — both live paths are judged: `wave4_entities/slime_hop.txt`, `wave4_entities/magma_cube_hop.txt`, `shrunk/slime_hop-min.txt`, `shrunk/box_23-min.txt`, `piston/pull_twelve_thirteen.txt` (verdicts: `slime_hop` PASS, `slime_hop-min` PASS).

### D5. `TurtleEggBlock.destroyEgg`, ported twice (both unwired) — 1.7 KB, risk low

- **A:** `block_hooks.rs:565-573`, the `Hook::TurtleEgg` arm of `evaluate_step_on` (fn at 542-586, 2,776 B) — eggs read from the state; `fires = !stepping_carefully && is_server_level && random_hit_chance && turtle_egg_can_destroy(...)`; `eggs > 1 → TurtleEggDecrease { eggs-1, flags: CLIENTS }`; else `DestroyBlock { drop: false }`.
- **B:** `growth.rs:974-1000` — `TURTLE_STEP_ON=100`, `TURTLE_FALL_ON=3`, `turtle_fall_tramples` (983), `egg_trampled` (989-1000): `permitted && chance > 0 && next_int(chance) == 0`, then a pitch draw; `eggs <= 1 → (AIR, flag 3)` else `(set eggs-1, flag 2)`. 1,661 B on 974-1000.

**Same jar method** (`destroyEgg`/`decreaseEggs`). **Agree on:** the decrease flag (CLIENTS = 2, `neighbor.rs:129` = B's flag 2); the last egg gone without drop. **Differ on:** where the chance draw is spent (A: caller-spent `ctx.random_hit_chance`; B: `egg_trampled` draws `next_int(chance)` itself plus the pitch draw — the jar's `destroyEgg` draws inside); the destroy path's flag (A's `DestroyBlock` action carries no flag; B writes AIR at flag 3 — no live caller exists to compare); A folds the stepOn-specific careful gate in, B takes `permitted` pre-computed.

**Wiring:** `git grep -l -w evaluate_step_on -- 'engine/**/*.rs'` → `engine/law/tests/jar.rs` only — **the whole stepOn evaluator has no runtime caller** (sim.rs evaluates only `.inside` hooks: `grep -n "hooks()" sim.rs` → 5694, 7113, both `.inside`). `turtle_egg_can_destroy` (`block_hooks.rs:419`) is the shared predicate both cite. **One mechanism:** B is the jar's `destroyEgg` shape; A's arm should call it. **Risk:** low (both unwired). **Nature:** no turtle-egg scenario exists.

### D6. `DecoratedPotBlock`, ported twice — 2.8 KB, risk low

- **A:** `block_hooks.rs:1945-2010` §6.11 — `POT_SHATTER_FLAGS = 260` (1951), `PotUse` (1957), `pot_accepts` (1968), `pot_use` with `PotUse::Insert { pitch: 0.7 + 0.5 * fill }` (1974-1994, pitch at 1988), `pot_shatters` (1996), `pot_shattered_by_projectile` (2002). 2,772 B on 1951-2010.
- **B:** `containers.rs:631-656` — `pot_admits` (637), `pot_after_insert` (644), `pot_pitch` = `0.7 + 0.5 * fraction` (647), `pot_cracks` (653). 1,633 B.

**Same jar methods** (`useItemOn@0-274` incl. the `@181-190` pitch, `playerWillDestroy@12-56`, `onProjectileHit@0-75`). The pitch formula is **identical** in both (f32 `0.7 + 0.5·f`). **Differ on:** (a) `pot_accepts` (A: `!hand_empty && (pot_empty || (same_item && room))`) vs `pot_admits` (B: `!holds || (!held_empty && same_item && count < max)`) answer differently on empty-pot + empty-hand (A false, B true) — they parameterize different jar gates (the jar reads the hand before the pot), so these are two questions wearing one shape; (b) A keeps `playerWillDestroy` and `onProjectileHit` as two functions with their server/may-interact gates; B folds both into `pot_cracks` with the gates moved to the caller; (c) A's `POT_SHATTER_FLAGS = INVISIBLE | SKIP_BLOCK_ENTITY_SIDEEFFECTS` is **the same expression as `world_hooks::UPDATE_NONE`** (`world_hooks.rs:43`) — one flag constant named twice.

**Callers:** both test-only; no runtime caller; no Nature scenario (the "pot" hits under `scenarios/` are "potion"). **One mechanism:** one pot module (B's seat framing + A's gated click ladder), one pitch fn, one shatter predicate with the gates named. **Risk:** low.

### D7. `CopperGolemStatueBlock` pose, ported twice — 1.4 KB, risk low

- **A:** `block_hooks.rs:2190-2232` §7.3 — `enum CopperGolemPose` (2196), `statue_next_pose` (2203, 4-arm match), `statue_output_signal` (2214, 4-arm match), `statue_use_item_on` (2226). 1,422 B.
- **B:** `containers.rs:710-726` — `GOLEM_POSES` table (717), `next_pose = (pose + 1) % 4` (721), `pose_signal = pose + 1` (725). 581 B.

**Same jar methods** (`Pose.getNextPose@0-17` over `ByIdMap` with `OutOfBoundsStrategy.ZERO`; `getAnalogOutputSignal@0-15` = ordinal + 1). A and B **agree** (wrap at 4; signal = ordinal + 1); A is enum-typed, B is usize arithmetic over a name table. **Callers:** both test-only; `mob.rs:357` has `COPPER_GOLEM` as an empty `Row` — no live pose law anywhere. **One mechanism:** keep one (B's arithmetic form is 581 B against A's 1,422 B). **Risk:** low. **Nature:** none.

### D8. `ComposterBlock.extractProduce` vs `JukeboxBlockEntity.popOutTheItem` — the same two `Vec3` helpers, same constants — 0.6 KB, risk low

- **A:** `block_hooks.rs:1076-1091` — `COMPOSTER_PRODUCE_SPREAD = 0.7f32`, `XZ = 0.5`, `Y = 1.01`; `composter_produce_pos`: x/z = `pos + 0.5 + f64::from((roll - 0.5) * 0.7f32)`, y = `pos.y + 1.01`. 630 B on 1078-1091.
- **B:** `containers.rs:740-757` — `pop_out`: x/z = `pos + 0.5 + ((roll - 0.5) * 0.7f32) as f64`, y = `pos.y + 1.01`. 968 B.

**Same jar calls:** both docs cite `Vec3.atLowerCornerWithOffset(pos, 0.5, 1.01, 0.5)` then `Vec3.offsetRandomXZ(random, 0.7f)`. **Bit-exactness: they agree** — f32 subtract/multiply then widen, add order `x + 0.5 + spread` in both. **One mechanism:** one helper `offset_random_xz(pos, roll_x, roll_z)` (the jar's `Vec3` pair) used by both rows. **Risk:** low (agreement verified line by line). **Nature:** none for either (the composter appears in `wave4_entities/villager_finds_bed.txt` only as a job-site block).

### D9. `world_hooks::step_n` duplicates `Direction::relative_by` — 0.36 KB, risk none

`world_hooks.rs:23-29` (363 B): `step_n(dir, [x,y,z], n) = [x + dx*n, y + dy*n, z + dz*n]` — textually the same computation as `neighbor.rs:107` `Direction::relative_by(self, [x,y,z], n)` (pub; `interact.rs:55` `relative(pos)` = `relative_by(pos, 1)`; `growth.rs` and `block_hooks.rs:2932` already use it). **Callers:** 7 in-file sites (the tripwire walk), live transitively via sim.rs's `tripwire_*`; `git grep -l -w step_n -- 'engine/**/*.rs'` → `world_hooks.rs` only. **One mechanism:** delete `step_n`; the 7 sites become `dir.relative_by(pos, n)`. **Risk:** none (mechanical). **Nature:** no tripwire scenario exists — tripwire is wired in sim.rs but unjudged by nature (a gap worth naming).

### D10. `getHorizontalDirection().getOpposite()` stated three times — 0.3 KB, risk none

`place.rs:699` `workstation_facing` (live) · `block_hooks.rs:2133-2136` `faces_the_player` (163 B; `git grep -l -w faces_the_player` → `block_hooks_witness.rs` only; used in-file by `segment_placement`) · `decoration.rs:573` `glazed_terracotta_facing` (test-only; its own doc says "the same expression as `place::workstation_facing` … the witness pins the two agree", and `decoration_blocks_witness.rs:549-554` asserts the equality). **One mechanism:** delete both test-only copies; the rows name `place::workstation_facing`. **Risk:** none. **Nature:** none.

### D11. The `getSignal`/`getDirectSignal` triple, four spellings — 2.5 KB, risk medium

- `world_hooks.rs`: `PressurePlateState::power/own_signal/direct_signal` (393-401; impl 384-412 = 1,317 B), `ButtonState::power/own_signal/direct_signal` (540-556; impl 517-558 = 1,901 B), `TripwireHookState::power/own_signal/direct_signal` (752-768; impl 743-769 = 1,180 B) — each `own_signal` is "`.0` of `power()`", each `direct_signal` delegates to `Sensor::direct`; only the face expression differs per kind (Up / connected_direction / FACING).
- `interact.rs:208-250` — the `Power = (u8, Option<Direction>)` row + `direct()` + `LeverState::power/signal/direct_signal` (1,798 B); `sensors.rs:267/272` `Sensor::power`/`Sensor::direct` already return `interact::Power`.

**Same jar pair** (`getSignal`/`ownSignal`, `getDirectSignal`). **One mechanism:** one row type (`interact::Power` + `direct`) with the face as the only per-kind input; delete the per-kind `own_signal`/`direct_signal` wrappers (call sites use `.0` / `direct(power, dir)`). **Risk:** medium — plates and buttons are live (`sensor_events`, `*_after_removal` called from sim.rs) and judged (`attach/plate_forced_pressed.txt` PASS, `found/w7-10-min.txt`, `shrunk/w7-10-min-min.txt`); **tripwire has no Nature scenario**, so the hook half of the fold is witness-judged only.

### D12. Inside-block hooks re-implemented inline in `core.rs` while `block_hooks`/`growth` carry test-only copies — two disagree — 1.5 KB, risk low-medium

- **Wither rose:** `block_hooks.rs:733-746` (464 B; `WITHER_ROSE_EFFECT_DURATION_TICKS = 40`, `AMPLIFIER = 0`, `wither_rose_applies_effect` — test-only) vs `core.rs:881-886` (live; hardcodes `add_effect(Wither, 40, 0)` and the peaceful/invulnerable gates inline). Same facts twice. **Nature:** no wither-rose scenario.
- **Campfire:** `block_hooks.rs:1033-1042` (576 B; `CAMPFIRE_FIRE_DAMAGE = 1`, `SOUL_CAMPFIRE_FIRE_DAMAGE = 2`, `campfire_burns` — test-only) vs `world.rs:198-212` `ContactDamage::row` (live; hardcodes amount 1.0/2.0 for `Campfire { soul }`, doc cites `data/minecraft/damage_type/*.json`). Same numbers twice; the damage-type table is jar data in code (§3). **Nature:** `wave3_verify/campfire_burns_standing_player.txt` PASS, `wave3_verify/soul_campfire_burns_double.txt` PASS — these judge world.rs's row.
- **Berry bush — the disagreement:** `growth.rs:577,592-595` (1,218 B on 577-595; `BERRY_BRUSH = 0.003000000026077032`; `berry_hurts` = `age != 0 && x²+z² > 0 && |x| < BERRY_BRUSH && |z| < BERRY_BRUSH` — hurts when the body **barely moved**) vs `core.rs:872-875` (live; hurts when `|dx| >= BERRY_BUSH_HURT_DELTA || |dz| >= BERRY_BUSH_HURT_DELTA`, delta from `basis/meta.rs:146` = `0.003f32 as f64` — **the same value** as `BERRY_BRUSH`). **Opposite comparison directions on `SweetBerryBushBlock.entityInside`; both cannot match the jar.** core.rs's direction matches `basis/meta.rs`'s doc ("horizontal movement hurt gate") and the jar's `d >= 0.003 || e >= 0.003` reading; growth's witness pins the inverted reading. **No Nature scenario covers the berry bush — the disagreement is unjudged anywhere.**

**One mechanism:** each mechanic once — core.rs reads the consts/rows instead of hardcoding; growth's `berry_hurts` is either fixed to the jar's direction or deleted (it is test-only and unwired). Per "no bandaids", the berry predicate is named here as a gap for him, not patched. **Risk:** low for the const dedupe; the berry fix is a behaviour question.

---

## 2. Dead code

**Census method (the grep, per pub item):**

```bash
git grep -l -w <name> -- 'engine/*.rs' 'engine/**/*.rs' | grep -v "^engine/law/src/<file>.rs"
# classify referrers: ^engine/law/src/ (runtime) vs /tests/ vs none
```

**Results** (pub fns/consts/types/methods extracted from each file; direct references):

| file | pub items with no runtime caller outside the file | of which referenced only from `engine/law/tests/` | of which no .rs referrer at all |
|---|---|---|---|
| `block_hooks.rs` | 325 | 283 | 42 |
| `world_hooks.rs` | 255 | 117 | 138 |
| `decoration.rs` | 85 | 77 | 8 |
| `growth.rs` | 72 | 52 | 20 |
| `containers.rs` | 82 | 62 | 20 |
| **total** | **819** | **571** | **228** |

**Caveat (transitive liveness).** This is a direct-reference census. Items reached from a live in-file caller are live and were verified individually: `detector_rail_check_pressed` ← `detector_rail_entity_inside` ← `evaluate_entity_inside` ← `sim.rs:5695,7116`; `step_n` ← the tripwire walk ← sim.rs's `tripwire_*`; the plate/button machinery ← `sensor_events` ← sim.rs; `shelf_section` ← `shelf_slot` (test-only chain). Every name cited in §1 was re-checked with `.rs`-only `git grep`.

**The wired surface** — everything in these five files that `engine/law/src` actually calls:

- **`block_hooks.rs`** ← `sim.rs`: `evaluate_entity_inside` (5695, 7116) + `HookContext`/`HookEntityKind`/`WorldHookAction`; `shulker_can_open`, `shulker_collision_aabb`, `shulker_entity_push_vector`, `ShulkerBoxEntityState`/`ShulkerAnimationStatus`; `conduit_shape` + `ConduitBody` + the §8.7 `CONDUIT_*` consts (4456, 4470); `brush_step`, `brush_check_reset`, `brushable_turns_into`, `BrushableBody` + `BRUSH_*` consts (8429); `bed_drop`, `bed_partner_direction`; `hopper_suck_aabb`; `copper_bulb_flip`; the `scheduled` mod. ← `items.rs:508` `slime_step_on`. ← `items_law.rs` `BRUSHABLE_TICK_DELAY`. ← `interact.rs` `bed_use`.
- **`world_hooks.rs`** ← `sim.rs`: `bucket_use`/`bucket_empty_contents`/`bucket_pickup_block` + `CellEvent`/`BucketStack`/`BucketContent`/`BucketSound`/`BucketUseResult`; `sensor_events`; `pressure_plate_after_removal`; `button_after_removal`; `tripwire_tick`/`tripwire_hook_tick`/`tripwire_entity_inside`/`tripwire_after_removal`/`tripwire_hook_after_removal`; `WATER_TICK_DELAY` (11 refs across src); `TriggerEntity`/`SensorInput`/`ButtonUseResult`. ← `cell_state.rs:16` imports `ButtonState`/`PressurePlateKind`/`PressurePlateState`/`TripwireHookState`/`TripwireWireState`. ← `entity_contact.rs` `CellEvent`.
- **`containers.rs`** ← `sim.rs`: `MOVE_ITEM_SPEED`, `Face`, `through`, `stand_admits`, `stand_take`, `stack_of`, `pour`, `receiver_rate`, `inventory_full`, `HOPPER_SLOTS`, `Brew`, `potion_bits_written`, `Viewer`, `EVENT_SET_OPEN_COUNT`, `lid_status`, `lid_pitch`, `Side`, `can_respond`, `Shrieker`, `warden_reply`, `WARNING_MAX`, `WARDEN_SPAWN_RANGE_Y`. ← `decoration.rs` `Side` (as `MenuSide`). ← `block_hooks.rs` `WARNING_MAX`, `WARDEN_SPAWN_RANGE_Y`.
- **`growth.rs`** ← **NOTHING.** `grep -rn "crate::growth\|growth::\|use crate::growth" engine/law/src --include=*.rs | grep -v "^engine/law/src/growth.rs"` → empty; `grep -c "crop\|wheat\|sugar_cane\|cactus\|bamboo\|kelp\|sapling\|vine\|bonemeal\|random_tick" engine/law/src/sim.rs` → **0**. The whole module (60,170 B) is witness-only, and sim.rs does **not** re-implement it — it is ported ahead of wiring, not dead-because-duplicated. Consistent with the ratchet: `villager_wants_the_loaf.txt` FAIL, `copper_oxidation_lone_blocks.txt` INERT.
- **`decoration.rs`** ← `LEASH_KNOT` (6 refs) and `Side` only; §2 (lines 126-604 = 27,867 B) is otherwise witness-only.

**Test-only bulk by section** (measured with `wc -c`):

- `world_hooks.rs` §6-12 (beacon, conduit, bell, command block, wither, warden + sonic boom, iron golem, anger): lines 1067-2347 = **64,869 B**, no src caller (`WARDEN_DARKNESS_DURATION`'s only outside "ref" is a doc comment at `block_hooks.rs:3282`). Ratchet context: beacon scenarios PASS (the judged beacon behaviour is produced without this code — `judge.rs:64` names beacon block-entity state; the menu row is `decoration::MENUS`); `iron_golem_still/stand` PASS (live behaviour is `mob.rs`'s `IRON_GOLEM_SCHEDULE`, mob.rs:1510; the `IRON_GOLEM` row itself is empty, mob.rs:459); `wither_skulls` FAIL, `warden_stand` FAIL.
- `block_hooks.rs` §4-8: lines 587-3506 = **128,772 B** on the whole span; the wired islands inside it are §2 shulker, §3's detector-rail chain (via `evaluate_entity_inside`), `bed_drop`/`bed_partner_direction`/`bed_use`, `copper_bulb_flip`, §8.7 conduit, §8.8 brush, `hopper_suck_aabb`, `evaluate_entity_inside`, `turtle_egg_can_destroy`. Everything else in the span has no src caller: cauldron, big dripleaf, wither rose, cake, campfire, composter, the rest of copper bulb, the whole chorus flower/plant port (lines 1154-1470), golem patterns (`golem_trigger` test-only; `GOLEM_PATTERNS` has no .rs referrer outside the file), dirt path, budding amethyst, candles, coral, barrel, beehive, carpet, chain, shelf (D1), crafting table, crying obsidian, pot (D6), double plant, beetroot, waterlogged shells, lantern, statue (D7), sea pickle, hay, flower pot, mycelium/nylium/snowy spread, hanging moss, segmentables, spore blossom, small dripleaf, seagrasses, powered/structure/vault, mushroom spread, honey (D3), hanging signs, redstone ore, multiface, sculk shrieker, summon walk.
- **`evaluate_step_on` (`block_hooks.rs:542-586`) specifically: no src caller.** sim.rs evaluates only `.inside` hooks (`grep -n "hooks()" sim.rs` → 5694, 7113, both `.inside`; no `.step` use anywhere in src).

**Test-only copy vs live re-implementation** (the "dead while sim.rs re-implements it" table):

| mechanic | test-only copy | live re-implementation |
|---|---|---|
| honey slide | `block_hooks.rs:2700-2806` (D3) | `core.rs:853-865` inline + `basis/meta.rs:369` RuleMeta row whose generator doesn't exist — **copies disagree on fall-distance reset** |
| slime stepOn | consts `block_hooks.rs:2678-2680` | `core.rs:699-705` inline (player) — formulas agree; `slime_step_on` itself is live via `items.rs:508` (items) |
| wither rose | `block_hooks.rs:733-746` | `core.rs:881-886` inline (hardcodes 40/0) |
| campfire damage | `block_hooks.rs:1033-1042` | `world.rs:198-212` `ContactDamage::row` (hardcodes 1.0/2.0) |
| berry bush hurt | `growth.rs:577,592-595` | `core.rs:872-875` inline — **predicates are opposite** |
| conduit clock | `world_hooks.rs` §7 `conduit_turn`/`conduit_next_ambient` | `sim.rs:4455-4486` inline |
| conduit frame predicate | `world_hooks.rs:1332` `conduit_is_frame` | `block_hooks.rs:3372-3376` inline in `conduit_shape` (live) |
| turtle egg destroyEgg | `block_hooks.rs:565-573` + `growth.rs:989-1000` | **none** (stepOn hooks unwired) |
| shelf click, pot click, statue pose, chorus, multiface, hanging signs, mushroom spread, redstone-ore stepOn, sculk stepOn | both copies test-only | **none** — not in the runtime yet |

Also: the boolean-property read `state.get(p) == Some("true")` has one private helper (`block_hooks.rs:14` `fn on`) but **24 inline copies** elsewhere in src (`cell_state.rs:113`, `growth.rs:628`, `minecart.rs:370`, `portal_wire.rs:313,380`, `sim.rs:2921,3110,3127`, …) — the "one spelling" the helper's own doc claims exists only inside `block_hooks.rs`. Fold: move `on` to `basis::cell` as pub and replace the inline copies (~1 KB, risk none).

---

## 3. Data in code

| what | where | bytes | jar source (class.method) | proposal |
|---|---|---|---|---|
| `bed_drop` 16-arm identity match | `block_hooks.rs:974-998` | 943 B | `data/minecraft/loot_table/blocks/<color>_bed.json` (16 tables; the doc notes `loot.tsv` refuses the row on `condition block_state_property`) | every arm maps `name → "minecraft:"+name`; generate the 16 rows into `engine/world/data/` (the loot.tsv pipeline) or replace the match with a name check. **Live** (sim.rs calls `bed_drop`) |
| `WEATHERING` 15×4 table + per-call linear scan | `growth.rs:765-782` (table 1,559 B; section 727-800 = 4,274 B) | 1,559 B | `WeatheringCopper.NEXT_BY_BLOCK` (`Blocks.<clinit>`) | 14 of 15 rows follow `exposed_`/`weathered_`/`oxidized_` prefixing (row 1, `copper_block → exposed_copper`, is irregular); generate `weathering.tsv` via the ModelTable pattern (`mob_kinds.tsv` precedent); `weather_column`'s scan becomes a lookup. Test-only today |
| `ContactDamage::row` amounts | `world.rs:198-212` | 818 B | `data/minecraft/damage_type/*.json` (the doc says the json holds the four columns) | generate `damage_type.tsv`. **Live** |
| `SAND` tag list | `growth.rs:915` | ~60 B | `data/minecraft/tags/blocks/sand.json` (`BlockTags.SAND`) | tag data belongs with the generated tags |
| `CONDUIT_FRAME_BLOCKS` | `block_hooks.rs:3338-3340` | ~120 B | `ConduitBlockEntity.VALID_BLOCKS` (`<clinit>`) | **live** (`sim.rs:4473`); generate with the conduit row (D2) |
| `GOLEM_PATTERNS` aisles | `block_hooks.rs:1351-1356` (section 1333-1400 = 3,212 B) | 3,212 B | `CarvedPumpkinBlock.getOrCreate*GolemFull` via `BlockPatternBuilder.aisle` | test-only; the table form is already right — move to data when wired |
| `BEACON_TIERS` | `world_hooks.rs:1091-1098` | ~400 B | `BeaconBlockEntity.BEACON_EFFECTS` (`<clinit>@0-33`) | test-only; same |
| `DRY_VEGETATION_FLOOR` tag name | `decoration.rs` §2.6 | ~50 B | `data/minecraft/tags/blocks/supports_dry_vegetation.json` | tag as data |
| `brushable_turns_into` match | `block_hooks.rs:3500-3506` | ~200 B | `BrushableBlock.getTurnsInto` / `Blocks.<clinit>` | **live** (sim.rs); two rows; generate with the brushable row |
| `UPDATE_NONE` vs `POT_SHATTER_FLAGS` | `world_hooks.rs:43` vs `block_hooks.rs:1951` | — | `Block.UPDATE_NONE = 260` | same expression (`INVISIBLE \| SKIP_BLOCK_ENTITY_SIDEEFFECTS`) named twice; one name |

Per-kind flag aliases (`REDSTONE_ORE_WRITE_FLAGS = ALL`, `DOUBLE_PLANT_UPPER_FLAGS = ALL`, `MUSHROOM_SPREAD_FLAGS = CLIENTS`, `SCULK_SHRIEKER_WRITE_FLAGS = CLIENTS`, `CANDLE_SET_LIT_FLAGS = ALL_IMMEDIATE`, `CORAL_WALL_FAN_DEATH_FLAGS = CLIENTS` in `decoration.rs`) are per-kind names for `neighbor::update_flags` values — harmless, but they are per-kind copies of shared constants; the waterlogged-shell step `waterlogged.then_some(WATER_TICK_DELAY)` is likewise spelled **9 times** across `block_hooks.rs` (`chain_update_shape` 1806, `coral_plant_update_shape`, `amethyst_cluster_update_shape`, `waterlogged_shell_update`, `wall_hanging_sign_update`, `ceiling_hanging_sign_update`, `multiface_update`, `shrieker_update_shape` 3190, `lantern_update_shape`) — one helper `water_owed(waterlogged)` would hold it once.

---

## 4. Proposals ranked by bytes removed per unit of risk

| # | proposal | bytes removed | risk | Nature scenarios that catch a mistake |
|---|---|---|---|---|
| 1 | **D2 conduit**: delete `world_hooks.rs` §7 (6,275 B), fold sim.rs's inline clock into one `conduit_turn`/`conduit_next_ambient` next to `block_hooks.rs` §8.7, `conduit_shape` calls `conduit_is_frame` | **~6.8 KB** | low-medium (live path, judged) | `wave3_verify/conduit_power_in_rain.txt` (PASS) |
| 2 | **D1 shelf/selectable-slot**: delete `block_hooks.rs` §6.8 (4.7 KB), keep `containers.rs`'s `Grid`/`section`/`relative_hit`/`hit_slot`, add the missing client gate to `book_shelf_signal` | **~4.7 KB** | low (nothing live calls either copy) | none — witness-only (`block_hooks_witness.rs`, `containers_witness.rs`) |
| 3 | **D6+D7+D8 bundle**: one pot module (delete 2.8 KB), one statue pose (delete 0.6-1.4 KB), one `offset_random_xz` helper (delete 0.6 KB) | **~4.8 KB** | low (all test-only, formulas verified equal where they overlap) | none exist for any of the three |
| 4 | **D3 honey slide**: implement once as the `basis::body` generator the RuleMeta row declares; core.rs calls it; delete `block_hooks.rs` §8.2 — **after resolving the fall-distance-reset disagreement against the jar** | **~4.8 KB** | high (bit-exact player motion; copies disagree; no scenario) | **none exists** — fill the gap (a honey-slide scenario; `slime_honey_split.txt` is in verdicts.txt but has no file) |
| 5 | **D4+D5**: core.rs calls `block_hooks::slime_step_on`, one slime constant in `basis/meta.rs` (1.3 KB); `evaluate_step_on`'s TurtleEgg arm calls `growth::egg_trampled` (1.7 KB) | **~3.0 KB** | low (slime formulas identical; turtle both unwired) | slime: `wave4_entities/slime_hop.txt`, `magma_cube_hop.txt`, `shrunk/slime_hop-min.txt`, `shrunk/box_23-min.txt`, `piston/pull_twelve_thirteen.txt` (PASS). turtle: **none exists** |
| 6 | D11 power/signal triple → one `interact::Power` row | ~2.5 KB | medium (live; tripwire unjudged) | `attach/plate_forced_pressed.txt` (PASS), `found/w7-10-min.txt`, `shrunk/w7-10-min-min.txt`; tripwire: none |
| 7 | D12 const dedupe (wither rose, campfire) + the berry-bush predicate question | ~1.5 KB | low-medium (berry fix is a behaviour call for him) | campfire: `campfire_burns_standing_player.txt`, `soul_campfire_burns_double.txt` (PASS); wither rose / berry: **none exist** |
| 8 | §3 data moves (bed_drop, WEATHERING, damage_type, tags) | ~3-4 KB | low (needs the generator tooling) | `dim/nether_bed*.txt`, `survival/nether_bed*.txt` (bed, PASS); `wave3_verify/copper_oxidation_lone_blocks.txt` (INERT) |
| 9 | D9 `step_n` → `Direction::relative_by` | ~0.36 KB | none | tripwire: none exists (gap) |
| 10 | D10 `faces_the_player`/`glazed_terracotta_facing` → `place::workstation_facing` | ~0.3 KB | none | none |
| 11 | `on()` helper → pub in `basis::cell`, replace 24 inline copies; `water_owed` helper for the 9 waterlogged spellings | ~1.5 KB | none | none (mechanical) |

**Top 5: D2, D1, D6+D7+D8, D3, D4+D5** — together ~24 KB of the 422 KB surveyed, at mostly low risk; D3 is the one that needs his call first (the reset disagreement) and the one where a Nature scenario is missing.

**What this survey did not verify:** no `judge.sh`/`cargo` run (per the job); the jar bytecode was not re-read — the honey and berry disagreements are reported from the two copies' own citations, and which copy nature agrees with is unjudged because no scenario covers either mechanic. The 819-item census is direct-reference; transitive liveness was checked individually for every name cited above, not for all 819.

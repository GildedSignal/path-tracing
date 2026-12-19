# Survey s7-core: duplication and dead code in `core.rs`, `basis/*.rs`, `effects.rs`, `combat.rs`, `player.rs`, `env_damage.rs`, `fluid.rs`

Read-only survey. No source file was changed; `map/` unchanged. Method: every target file read end to end, then word-boundary greps across all of `engine/` (and repo-wide for the API-surface items) for every `pub` fn/const/type, plus `wc -c` on the cited ranges. Nature evidence from `oracles/nature/verdicts.txt` (533 PASS of 582 rows) and `oracles/nature/scenarios/`; judge.sh and cargo were not run.

Risk scale used for ranking: Low = 1, Medium = 3, High = 6. "Bytes/risk" = bytes removed divided by that number. All byte counts measured with `sed -n 'A,Bp' <file> | wc -c`.

## Top 5 proposals (bytes removed per unit of risk)

| # | Proposal | Bytes | Risk | Bytes/risk |
|---|---|---|---|---|
| 1 | Delete `basis/meta.rs` declarative apparatus (all but the 13 threshold constants) | 25,093 | Low | 25,093 |
| 2 | Delete `basis/cell.rs` `StateCapabilities` complex (flags, builder, queries, tests) + `WormholeEdge` | 14,456 | Low | 14,456 |
| 3 | Delete `effects.rs` unreachable methods (visibility, omens, removal events, attributes, period certificate) | 13,975 | Low | 13,975 |
| 4 | Delete `basis/body.rs` `BodyParams`/`BodyOutputKey`/`pass`/unused `*_PARAMS` | 5,639 | Low | 5,639 |
| 5 | Delete `player.rs` unreachable items (game-mode switch packets, `death::respawn`, `below_world`, bed consts, anchor find-and-use, farmland, wither copy) | 4,861 | Low | 4,861 |

Next, in order: `core.rs` `ServerResourceEvent` complex (4,800 B, Low → 4,800); `combat.rs` unreachable shield/sweep/mace sections (12,949 B, **Medium** → 4,316 — see the wire-vs-delete caveat in §3.3); `fluid.rs` `relax` complex (1,779 B, Low); `closure.rs` `close` (938 B, zero risk — not even tests call it); then the duplicate folds in §2 (best: slime stepOn ~500 B Low, wither copy 420 B Low).

Total dead code found: **~85.7 KB (~2,400 lines), ~2.9 % of the 2.95 MB law**, nearly all of it `pub` API with zero production callers. The duplicates are smaller in bytes but worse in kind: two copies of `LivingEntity.travel`, two copies of the fluid drags, two copies of the slime and honey block hooks, two hurt pipelines, two exhaustion functions.

---

## 1. Dead code (proof greps included)

Definition of dead used here: a `pub` item with **zero callers in any `engine/` src file outside its defining file** (repo-wide for the re-exported ones). "Test-only" means the only callers are `#[cfg(test)]` modules in the defining file or files under `engine/law/tests/`.

### 1.1 `basis/meta.rs` — 25,093 B dead, only the constants live (Proposal 1)

Everything except the threshold constants at lines 128–150 (`HORIZONTAL_VELOCITY_SNAP_SQR` … `SWIM_LOOK_PITCH_BRANCH`, which `core.rs` and `basis/body.rs` do use) has zero reference outside `meta.rs` itself:

```
$ grep -rn --include='*.rs' -e LAW_RULES -e BRANCH_RULES -e rules_writing -e rules_reading \
    -e rules_by_reversibility -e branches_writing -e branches_reading -e StateFieldMask \
    -e RuleMeta -e BranchRule -e KinematicOp -e Reversibility -e CostClass -e AxisMask engine/ \
    | grep -v '^engine/law/src/basis/meta.rs:'
<no output>
```

| Range | Content | Bytes |
|---|---|---|
| `meta.rs:1-127` | `StateFieldMask` (+25 consts), `AxisMask`, `Reversibility`, `CostClass`, `KinematicOp`, `RuleMeta`, `BranchRule` | 4,149 |
| `meta.rs:151-241` | `BRANCH_RULES` (11 rows restating the constants as data) | 3,929 |
| `meta.rs:243-551` | `LAW_RULES` (31 rows) | 13,449 |
| `meta.rs:553-635` | five query fns + the self-referential `mod tests` | 3,566 |

One mechanism that would replace them: nothing — they are a second statement of facts the code already states (the constants, the generators). If the planner needs rule metadata, it should be generated from the code (or from the jar tables), not hand-maintained beside it. Caveat: this apparatus was added in `80ef005a` "Phase 2A: declarative RuleMeta, BRANCH_RULES, and StateCapabilities(u64)" as planner scaffolding — confirm with the integrator that no in-flight planner consumes it before deleting.

### 1.2 `basis/cell.rs` — `StateCapabilities` complex, 14,456 B (Proposal 2)

```
$ grep -rn --include='*.rs' -e StateCapabilities -e combine_slice -e all_with_capability engine/ \
    | grep -v '^engine/law/src/basis/cell.rs:'
engine/law/tests/portal_wire_witness.rs:423,427  (PORTAL_WORMHOLE bit only)
$ grep -rn --include='*.rs' -e wormhole_edge -e WormholeEdge -e NETHER_PORTAL_EDGE engine/ \
    | grep -v '^engine/law/src/basis/cell.rs:'
engine/law/tests/portal_wire_witness.rs:421-434  (test only)
```

| Range | Content | Bytes |
|---|---|---|
| `cell.rs:33-100` | `StateCapabilities` struct, 32 flag consts, `union/contains/intersects/is_empty/combine_slice` | 2,486 |
| `cell.rs:402-501` | the `state_caps` builder loop inside `models()` (per-state bit aggregation) | 5,991 |
| `cell.rs:667-680` | `StateId::capabilities`, `all_with_capability` | 664 |
| `cell.rs:682-720` | `wormhole_edge`, `WormholeEdge`, `NETHER/END_PORTAL/END_GATEWAY_EDGE` | 1,279 |
| `cell.rs:1223-1313` | `mod capability_tests` (the only reader of most flags) | 4,036 |

The 32-bit capability word duplicates facts already in `models.tsv`/`rules.tsv` rows (friction, bounce, inside hooks, push reaction) — a derived cache nothing reads. One mechanism: delete; if a section mask is ever needed, derive it from the model row on demand.

### 1.3 `combat.rs` — unreachable shield, sweep fan-out, mace, wind burst: 12,949 B (caveat: wire vs delete)

```
$ grep -rn --include='*.rs' -e item_blocking -e incoming_angle -e BlocksAttacks -e SHIELD \
    -e is_swept -e sweep_damage -e sweep_amount -e sweeping_damage_ratio -e mace_attack_bonus \
    -e smash_bonus -e can_smash -e density_per_fallen_block -e wind_burst_knockback_multiplier \
    -e SWEEP_REACH_SQR engine/ | grep -v '^engine/law/src/combat.rs:'
<no output>   (only combat.rs's own #[cfg(test)] mod tests uses them)
```

| Range | Content | Bytes |
|---|---|---|
| `combat.rs:345-510` | `ticks()`, `BlocksAttacks` + impl (`blocked/ready/block_delay_ticks/disable_ticks/blocking_item_damage`), `SHIELD`, `AXE_DISABLE_SECONDS`, `incoming_angle`, `IncomingHit`, `ItemBlock`, `item_blocking` | 8,634 |
| `combat.rs:525-552` | `SWEEP_REACH_SQR`, `sweeping_damage_ratio`, `sweep_amount`, `sweep_damage`, `is_swept` | 1,793 |
| `combat.rs:554-596` | `SMASH_FALL_THRESHOLD`, `can_smash`, `smash_bonus`, `density_per_fallen_block`, `mace_attack_bonus`, `WIND_BURST`, `wind_burst_knockback_multiplier` | 2,522 |

Live and correctly wired: `resolve_player_attack` (`sim.rs:9100`), `swing` (`sim.rs:9103`), `living_knockback` (`core.rs:1019`, `sim.rs:7399`), `cause_extra_knockback`, `attack_strength_scale/delay`, `base_damage_scale_factor`, `CritGate`/`can_critical_attack`/`is_sweep` (inside `resolve_player_attack`), `AttackCharge` (`sim.rs:1334`). Note `sim.rs:9080-9098` hardcodes `holding_sword: false, weapon_knockback: 0.0`, so `is_sweep` can never fire in production either.

**Caveat (this is why risk is Medium, not Low):** these rows are the law for mechanics whose Nature scenarios currently **FAIL** — `player_shield_arrow.txt FAIL`, `player_zombie_two_hits.txt FAIL` (the `-min` variants PASS), `wither_skulls.txt FAIL`. Deleting forecloses wiring them; wiring them is the alternative that could turn FAILs into PASSes. That decision belongs to Julien; the survey records both readings. What is not in doubt: as the tree stands, 12,949 B executes nowhere.

### 1.4 `effects.rs` — unreachable methods: 13,975 B (Proposal 3)

```
$ grep -rn --include='*.rs' -e visibility_percent -e in_sight_range -e absorb_raid_omen -e gust_power \
    -e 'cobwebs(' -e 'slimes(' -e infested_spawn -e omen_to_trial -e effects_on_hurt -e effects_on_removal \
    -e period_certificate -e apply_instantaneous -e attribute_value -e effect_amplifier -e remove_effect \
    -e breath_effects -e mobility_restricted -e effect_glowing -e waypoint_transmit_range \
    engine/law/src/ | grep -v '^engine/law/src/effects.rs:' | grep -v 'tests/'
<no output>   (effects_witness.rs and jar.rs tests are the only callers)
```

| Range | Content | Bytes |
|---|---|---|
| `effects.rs:369-373` | `MobEffectInstance::tick_server` wrapper | 324 |
| `effects.rs:508-517` | `remove_effect` (called only by dead `omen_to_trial`) | 322 |
| `effects.rs:583-593` | `apply_instantaneous` | 559 |
| `effects.rs:594-604` | `has_effect`, `effect_amplifier` (used only by the dead wrappers below) | 601 |
| `effects.rs:606-652` | `attribute_value`, `luck`, `waypoint_transmit_range`, `effect_glowing`, `mobility_restricted` | 2,289 |
| `effects.rs:655-671` | `visibility_percent` (+ `Cover`/`Viewer`) | 688 |
| `effects.rs:673-726` | `omen_to_trial`, `effects_on_hurt`, `effects_on_removal` | 2,419 |
| `effects.rs:727-772` | `Removal`, `Ask`, `Neighbours`, `Cover`, `Viewer` types | 2,156 |
| `effects.rs:774-833` | `in_sight_range`, `absorb_raid_omen`, `gust_power`, `cobwebs`, `slimes`, `infested_spawn` | 3,043 |
| `effects.rs:899-933` | `PeriodCause`, `PeriodFacts`, `period_certificate` | 1,574 |

Live: `add_effect` (`core.rs` WitherRose arm, `player.rs` totem, `bin/judge.rs:612`), `remove_all_effects` (totem), `tick_effects`/`tick_effects_in` (`core.rs:103`), `MobEffectInstance::update`, `EffectKind::by_name` (`bin/judge.rs:597`), `ROWS`/`row`/`ALL` (wire codec). Two telling details: `core.rs:96` passes `breath::BreathEffects::default()` to `tick_air` instead of `s.breath_effects()`, so the book's conduit/nautilus reading is not wired into the server tick; and `judge/cmd_effect.txt` is marked unjudged ("a path the law has no field for yet") and currently FAILS — consistent with the omen/removal machinery being unreachable.

### 1.5 `basis/body.rs` — `BodyParams`, `BodyOutputKey`, `pass`: 5,639 B (Proposal 4)

```
$ grep -rn --include='*.rs' -e BodyParams -e BodyOutputKey -e of_kinematics -e of_player -e step_free \
    -e ARROW_PARAMS -e ITEM_PARAMS -e THROWABLE_PARAMS -e LIVING_DEFAULT_PARAMS -e 'body::pass' engine/ \
    | grep -v '^engine/law/src/basis/body.rs:'
engine/law/tests/climb_witness.rs:149-160   (PLAYER_PARAMS.step_steered, TRIDENT_RIPTIDE — the only test)
```

| Range | Content | Bytes |
|---|---|---|
| `body.rs:609-653` | `BodyParams` struct + `as_affine`/`step_free`/`step_steered` | 1,620 |
| `body.rs:715-742` | `PLAYER/ITEM/THROWABLE/ARROW/LIVING_DEFAULT_PARAMS` (four of five definition-only) | 1,465 |
| `body.rs:744-802` | `BodyOutputKey` + `of_kinematics` + `of_player` (`of_player` appears once: its definition) | 1,805 |
| `body.rs:377-391` | `pass` — zero callers anywhere, tests included | 749 |

These duplicate `AffineBody` (the live row type) with a second parameter shape; one mechanism is `AffineBody` itself.

### 1.6 `player.rs` — unreachable items: 4,861 B (Proposal 5)

| Range | Content | Bytes | Evidence |
|---|---|---|---|
| `player.rs:55-59` | `farmland_trample_threshold` | 229 | only a doc comment at `block_hooks.rs:435` + 1 test file |
| `player.rs:61-68` | `WITHER_DAMAGE_BASE_INTERVAL` + `wither_should_apply_effect_tick` | 420 | 2 test files; **duplicates `effects.rs:254`** (see §2.6) |
| `player.rs:194-263` | `GameModeSwitchPacket`, `ServerGameModeSwitchResult`, `server_set_game_mode` | 2,555 | zero src callers; `update_player_abilities` (live, `attributes.rs:137`) stays |
| `player.rs:343-346` | `death::below_world` | 92 | lib.rs:106 re-export + 1 test; `core.rs:93` inlines the same predicate (see §2.4) |
| `player.rs:409-428` | `death::respawn` | 927 | lib.rs re-export + 2 test files; no src caller |
| `player.rs:430-433` | `BED_BOUNCE_RESTITUTION`, `BED_FALL_DISTANCE_MULTIPLIER` | 255 | tests only; the live bed rows come from `models.tsv` (`block.bounce`, `fall_on_multiplier`) |
| `player.rs:507-523` | `respawn_anchor_find_and_use` | 383 | 1 test file; `respawn_anchor_charge`/`respawn_anchor_use` are live (`interact.rs:520`, `sim.rs:9013`) |
| `player.rs:126-142` | `GameType::by_id` (part) | ~200 | tests only; `GameType::ALL` is live (`state.rs:346`) |

### 1.7 `core.rs` — `ServerResourceEvent` complex and tick faces: 4,800 B

```
$ grep -rn --include='*.rs' -e apply_server_resource_event -e ServerResourceEvent --exclude-dir=target . \
    | grep -v '^./engine/law/src/core.rs:' | grep -v '^./engine/law/src/lib.rs:' | grep -v '^./engine/law/src/effects.rs:'
./engine/law/tests/env_damage_witness.rs:174        (comment)
./engine/law/tests/jar.rs:1641-4850                 (the only callers)
$ grep -rn --include='*.rs' -e apply_grounded_step engine/ | grep -v '^engine/law/src/core.rs:694'
<no output>   (definition at core.rs:694 has no caller anywhere, in-file included)
```

| Range | Content | Bytes |
|---|---|---|
| `core.rs:989-1039` | `ServerResourceEvent` (8 variants) + `apply_server_resource_event` | 3,216 |
| `core.rs:101-112` | `tick_with_collision`, `try_tick_with_collision`, `tick_with_contact` (lib.rs:39-41 re-exports; `jar.rs` tests only) | 794 |
| `core.rs:52-57` | `try_tick`, `unported`, `tick` (`tick` is used only by `benches/speedometer.rs:159`) | 481 |
| `core.rs:694-698` | `apply_grounded_step` — `cross()` inlines `step_on_block` instead | 309 |

The `FellOutOfWorld` arm (`core.rs:1024-1028`) is also a **duplicate** of `env_damage::window_only` (§2.4); deleting the complex removes both the dead API and the second copy. Live faces: `server_tick` (`sim.rs:8329`), `step` (`face.rs:60`), `hurt` (`sim.rs:7278`), `window`/`mitigate` (`effects.rs:849-850`).

### 1.8 Smaller dead items

| Item | Range | Bytes | Evidence |
|---|---|---|---|
| `fluid.rs` `Turn` + `contact_row` + `relax` | `fluid.rs:142-153, 195-200, 227-249` | 1,779 | zero src callers; `sim.rs:3804-3862` (`run_fluid_tick`) composes `settle`/`down_row`/`outward_row` itself with the writes between them — the "sim re-implements the composition" pattern. Only `fluid.rs`'s in-file test drives `relax`. |
| `closure.rs` `close` (the `(max,+)` heap fixed point) | `closure.rs:66-95` | 938 | zero callers repo-wide, tests included (definition is `pub fn close<C, I>(`, so plain `grep "close("` misses it; `grep closure::close` = 0 hits). `wire_target`/`wire_edge` are live (`neighbor.rs:538`, `sim.rs:3476-3478`) and don't use it. |
| `clock.rs` `sum` | `clock.rs:130-133` | 96 | `charge_witness.rs` only |
| `clock.rs` `RANDOM_TICK_CADENCE` | `clock.rs:284-287` | 120 | zero callers (`SectionCadence::next_age` is live, `growth.rs:286`) |
| `sweep.rs` `entity_query` | `sweep.rs:204-211` | 547 | `delta_26_3_witness.rs` only |
| `scale.rs` `Order::Key` variant + its arm in `calculate` | `scale.rs:44-52, 84-90` | ~400 | only `scale.rs`'s own tests; `Order::JavaMap` is live (`attributes.rs:168`) |

---

## 2. Duplicates (both copies read; differences that matter for bit-exactness named)

### 2.1 Fluid drags: `core::travel_fluid` vs `basis::body::{fluid_falling, lava_drag, water_drag, jump_out_of_fluid}` — HIGH risk fold

- Copy A: `core.rs:455-496` (2,623 B) — the player's `travelInWater`/`travelInLava`, with the `fall_adjust` closure at `core.rs:460-464` and the jump-out-of-fluid inline at `core.rs:485-488`.
- Copy B: `body.rs:212-221` (`fluid_falling`, private), `223-237` (`lava_drag`), `239-247` (`water_drag`), `249-254` (`jump_out_of_fluid`), `264-271` (`is_free`) — 2,697 B + 2364 B for `travel/travel_at/travel_in` at `body.rs:291-324`, the mob-generic `LivingEntity.travel` (called from `mob.rs:2267`, `sim.rs:7808`).

What they share: the `getFluidFallingAdjustedMovement` fixed point (`|vy − 0.005| ≥ 0.003 && |vy − g/16| < 0.003 → −0.003`, else `vy − g/16`), the lava `(0.5, 0.8, 0.5)` shallow / `0.5` deep scale then `−g/4`, the water `0.8` inertia, the climb bump `vy = 0.2` before the drag, the jump-out lift `vy + 0.6 − y1 + y0 → 0.3`.

How they differ (each is a bit-exactness decision, not a style choice):
1. **Water x/z drag**: core multiplies x/z by `drag` = `0.9` sprinting / `0.8` / lerped toward `0.54600006` by depth-strider efficiency / `0.96` dolphin's grace, and y by a **fixed** `0.8`. Body scales **all three axes** by `LIVING.water_drag = 0.8`. They agree only when `drag == 0.8`.
2. **Sprint gate**: core's `fall_adjust` runs only `if g != 0.0 && !s.sprinting`; body's `fluid_falling` has no sprint gate (its doc: "no body in the law sprints"). The player can sprint.
3. **Collision context in the jump-out**: core uses `CollisionContext::of(s)`; body's `is_free` uses `CollisionContext::empty(moved.min.y)`.
4. The fixed-point arithmetic itself is identical (core checks `|y| < 0.003` on `y = vy − g/16`; body checks `|y_in − g/16| < 0.003` — the same quantity).

One mechanism: extend the body rows with the player's parameters (sprint drag, efficiency lerp, dolphin, sprint gate, context) as row fields and have `core::travel_fluid` call them — or accept the player as a scar and delete body's unused-by-player twins. Estimated net saving ~1,200–1,800 B. **Risk High**: float order and the four differences above; Nature's coverage of player *motion* in fluid is thin (`damage_drown.txt` and `damage_in_lava.txt` PASS but seal the player in place — they judge `immerse` and the hurt clocks, not the drag), so a wrong fold may not be caught by nature at all; the water/lava gait witnesses under `jobs/vibe-gen-water-*` are the real judge here.

### 2.2 Two copies of `LivingEntity.travel` — structural, HIGH risk

- Copy A (player): `core.rs:380-453` — `travel`, `glide`, `travel_air`, `travel_fluid` (4,126 B), with sprint, efficiency, dolphin, levitation, elytra, climb cache.
- Copy B (mob/generic): `body.rs:291-324` — `travel`/`travel_at`/`travel_in` (2,364 B).

Same recurrence (input → move → restitution → speed factor → medium drag → jump-out), spelled twice with per-kind branches. One mechanism: one `travel_in` whose row carries the player's extra terms (the direction `basis/mod.rs` already argues for: "a body is a row of parameters, never its own code"). This is the largest token win in the survey long-term but not a quick deletion — rank it below the dead-code deletions.

### 2.3 Slime `stepOn`: `core::step_on_block` vs `block_hooks::slime_step_on` — LOW risk fold, ~500 B

- Copy A: `core.rs:700-713` (slime arm at 701-705): `if block.slime && |vy| < SLIME_LOW_VY_DAMP_THRESHOLD && !shift { f = 0.4 + |vy| * 0.2; v = v * (f, 1, f) }`, using `meta.rs:131` `SLIME_LOW_VY_DAMP_THRESHOLD = 0.1`.
- Copy B: `block_hooks.rs:2678-2693`: `SLIME_STEP_ON_BELOW = 0.1`, `SLIME_STEP_ON_BASE = 0.4`, `SLIME_STEP_ON_PER_SPEED = 0.2`, `slime_step_on(dy, carefully) -> Option<f64>` — called by `items.rs:508` for item entities.

Same formula, same constants — the `0.1` threshold is stated twice (`meta.rs:131` vs `block_hooks.rs:2678`). One mechanism: `block_hooks::slime_step_on` (or a basis row) called from both; delete the duplicate constant. Bit-exactness: the copies agree exactly (same `f32`/`f64` widths: core computes `0.4 + s.velocity.y.abs() * 0.2` in `f64`; block_hooks returns `0.4 + 0.2 * dy` in `f64` — same order). Scenarios judging slime: `wave4_entities/slime_hop.txt` PASS, `shrunk/slime_hop-min.txt` PASS, `wave4_entities/magma_cube_hop.txt` PASS, `cow_onto_slime.txt` PASS — note these judge the bounce; the stepOn damping itself is pinned mainly by `tests/block_hooks_witness.rs:1366-1372` and the item path.

### 2.4 Void damage and its predicate, stated twice — removed with Proposal 1.7

- Damage: `core.rs:1024-1028` (`ServerResourceEvent::FellOutOfWorld` arm: `window` + health debit inline) vs `env_damage.rs:205-212` (`window_only`) + the `RATES` OutOfWorld row at `env_damage.rs:139` — the live path (`core.rs:93` sets the bit, `core.rs:100` calls `env_damage::ask`). Same computation, two spellings; the core.rs one is inside the dead `apply_server_resource_event`.
- Predicate: `core.rs:93` `s.position.y < f64::from(world.min_y() - 64)` inline vs `player.rs:343-346` `death::below_world(y, min_y)` (dead except lib re-export).

One mechanism: `env_damage`'s row (the live one) plus one predicate function. **No Nature scenario judges the void** (`grep -rl void oracles/nature/scenarios/` = 0 files); only `jar.rs:4850` witnesses it. Flag: a fold here is judged by unit witnesses alone.

### 2.5 Exhaustion: `core::exhausted` vs `mining::add_exhaustion`/`cause_food_exhaustion` — LOW-MEDIUM risk, ~240 B

- Copy A: `core.rs:949-950` — `(e + amount).min(40.0)` with an inline `profile.invulnerable` gate; used by `core::exhaust`/`walked`/`jump` and `face.rs:119-122`.
- Copy B: `mining.rs:296-306` — `FOOD_EXHAUSTION_CAP = 40.0`, `add_exhaustion` (cap only, **no gate**), `cause_food_exhaustion` (invulnerable + client-side gates). `effects.rs:423` (Hunger verb) calls the **ungated** `add_exhaustion` directly.

One mechanism: `mining::cause_food_exhaustion(current, delta, invulnerable, is_client_side)` everywhere. Bit-exactness flag: folding `effects.rs:423` onto the gated form changes behaviour for an invulnerable player with Hunger — verify against the jar's `Player.causeFoodExhaustion` before folding (vanilla gates on `abilities.invulnerable`; if so, `effects.rs:423` is today a deviation, not a duplicate to preserve). Scenarios: `player/player_hunger.txt` PASS, `player/player_eat_bread.txt` PASS, `survival/effect_saturation_feeds.txt` PASS.

### 2.6 Wither period stated twice — LOW risk, 420 B deletion

- Copy A: `player.rs:61-68` — `WITHER_DAMAGE_BASE_INTERVAL = 40` + `wither_should_apply_effect_tick` (`in_phase(duration, interval(40, amp))`). Dead in production (2 test files).
- Copy B: `effects.rs:254` — the live row `Row::plain("wither", …).ticks(TickRule::Period(40)).verb(Verb::Wither)`, which `MobEffectInstance::should_apply_effect_tick_this_tick` reads.

One mechanism: the `effects.rs` row (already the one the book ticks by). Delete the `player.rs` copy. No Nature scenario judges the wither *effect* (`wither_skulls.txt` FAIL is the projectile).

### 2.7 Velocity snap: player joint vs mob per-axis — NOT a safe fold

- `core.rs:194-195`: `horizontal_sqr() < 9.0e-6 → (x,z) = 0`; `|vy| < 0.003 → vy = 0`.
- `body.rs:202-210` `drop_small_motion`: per-axis `|vx| < 0.003`, `|vy| < 0.003`, `|vz| < 0.003` (used by `mob.rs:933,941`, `sim.rs:7744`).

`x² + z² < 9e-6` is **not** `|x| < 0.003 && |z| < 0.003` (e.g. `x = z = 0.0029`: joint sum `1.68e-5 > 9e-6` keeps motion; per-axis zeroes it). `body.rs`'s own doc names the difference. One mechanism would need a joint/per-axis mode parameter; saving ~100 B. Low priority; do not fold blindly.

### 2.8 Hurt pipeline: `effects::hurt` vs `core::hurt` — MEDIUM risk, ~250 B

- Copy A: `effects.rs:843-853` — gates `health <= 0` and NaN→`f32::MAX`, then calls `core::window` + `core::mitigate(Hit::MAGIC)`. **No** `profile.invulnerable` / `fire_resistance` gate.
- Copy B: `core.rs:910-915` — gates `invulnerable || health <= 0 || (fire && fire_resistance)`, NaN/±inf handling, then the same `window` + `mitigate`.

One mechanism: `effects::hurt` becomes `core::hurt(player, Hit { amount, ..Hit::MAGIC })`. Bit-exactness flag: the missing invulnerable gate is a behaviour difference for creative players under poison/wither — verify against `LivingEntity.hurtServer`'s `isInvulnerableTo` before folding. Scenarios: `survival/effect_poison_bites.txt` PASS, `survival/effect_instant_damage_hurts.txt` PASS, `wave3_verify/campfire_burns_standing_player.txt` PASS.

### 2.9 Honey slide: two copies that DISAGREE — adjudicate before any fold

- Copy A (live, player): `core.rs:854-870` (`Inside::Honey` arm, 1,003 B) — inline literals `0.98f32`, `0.08`, `0.4375 + 0.6/2`, `0.9375 − 1e-7`, `−0.13`, `−0.05`; **always** sets `velocity.y = (−0.05 − 0.08) * 0.98` and `fall_distance = 0.0` when the slide gate passes.
- Copy B (dead in production, tests only): `block_hooks.rs:2702-2780` (3,553 B) — `HONEY_*` constants, `honey_old_delta_y`/`honey_new_delta_y`, `honey_is_sliding_down`, `honey_slide` returning `HonySlide { velocity, reset_fall_distance }` where the **fast** slide (`old < −0.13`) sets `reset_fall_distance: false` and the slow one `true`.

The copies agree on the gate and the velocity arithmetic but **disagree on the fall-distance reset for the fast slide** (core always resets; block_hooks resets only on the slow slide). One of them deviates from `HoneyBlock.doSlideMovement`. **No Nature scenario judges the honey slide** (only `tests/block_hooks_witness.rs:1380-1409`). Action: adjudicate against the jar first, then keep one copy — expected net saving ~600–3,500 B depending on which copy survives. Risk Medium-High precisely because nature cannot catch a wrong choice here.

### 2.10 Checked and NOT duplicates

- `combat.rs:345` `ticks()` (`floor(x + 0.5)`, `Math.round`) vs `items.rs:106-108` `consume_ticks()` (`(x * 20) as i32`, truncation): different rounding, different jar methods (`BlocksAttacks.blockDelayTicks` vs the consumable's tick count). Not a fold candidate.
- `env_damage::ask`/`RATES`/`Exposure` are live and single-courced (via `core::server_tick`); `Source::of` is its in-file helper. No second copy found.
- `basis/clock.rs` readings (`Cooldown`/`Crossing`/`Rate`/`Step`/`Period`) are one recurrence by design and each reading has live callers; no per-kind copies found inside the surveyed files.

---

## 3. Data in code (jar data that belongs in a generated table)

### 3.1 `effects.rs` `ROWS` vs `tests/data/effects.tsv` — ~2,500 B net

`effects.rs:252-285` (2,940 B) hand-writes 28 rows of `MobEffects.<clinit>` registration data (colours, particles, sounds, blend, modifier templates). The same data exists as jar-sourced text in `engine/law/tests/data/effects.tsv` (4,785 B, header: "source: jar 26.2 MobEffects.<clinit> 0-1101"). Two copies of the same jar fact, one in code and one in data. One mechanism: generate `ROWS` from the TSV at build time with the `jar_table!`/`include_str!` pattern `basis/cell.rs` already uses for `models.tsv`/`rules.tsv`/`states.tsv` — the code shrinks to a small parser and the TSV becomes the single store. Jar source: `MobEffects.<clinit>` and each `MobEffect` subclass (`javap -p -c -constants`). Risk Low-Medium (build-time parse; the wire codec indexes `ROWS` by discriminant, so row order must stay pinned — the TSV already carries it).

### 3.2 `basis/cell.rs` name-lists: jar tags and class hierarchy as string matches — ~2,000 B

| Range | Data | Jar source |
|---|---|---|
| `cell.rs:284-294` | `FLOWERS` (14 names), `ATTACHED` (7 names) | `BlockTags.SUPPORTS_VEGETATION`; `FaceAttachedHorizontalDirectionalBlock` subclasses |
| `cell.rs:1006-1057` | `survive_rule` name matches (torches, wire, plates) | `BaseTorchBlock.canSurvive`, `RedStoneWireBlock.canSurviveOn`, `BasePressurePlateBlock` |
| `cell.rs:1174-1199` | `piston_kind` name match | `PistonBaseBlock`/`SlimeBlock`/`HoneyBlock` classes |
| `cell.rs:1201-1221` | `gate_across`, `cannot_attach`, `wall_post_override` | `FenceGateBlock`, `Block.isExceptionForConnection`, `BlockTags.WALL_POST_OVERRIDE` |
| `cell.rs:998-1100` | `is_wall`/`is_fence`/`is_bars` suffix matches | `BlockTags.WALLS`, `BlockTags.FENCES`, `IronBarsBlock` |

These are jar facts (tags, class hierarchy) held as name strings in code, next to `engine/world/data/` tables (`rules.tsv`, `models.tsv`, `hooks.tsv`) that are already generated from the same jar. One mechanism: extend the generator to emit these as columns/rows (e.g. a `survive_rule` column in `rules.tsv`, a `connects` tag table), and read them off the row like `Hook::of` already does. Risk Medium (generator + consumer change; name-suffix heuristics like `ends_with("_wall")` are load-bearing today).

### 3.3 Smaller data-in-code

- `combat.rs:588-590` `WIND_BURST = [1.2, 1.75, 2.2]` — `data/minecraft/enchantment/wind_burst.json`.
- `combat.rs:367-379` `SHIELD` row — `Items` registry `lambda$static$150` (`BLOCKS_ATTACKS` component).
- `combat.rs:563-572` mace tiers — `MaceItem.getAttackDamageBonus` bytecode constants.
- `player.rs:355` `DEATH_PROTECTION = ["minecraft:totem_of_undying"]` — the `DEATH_PROTECTION` component registry.
- `player.rs:77-85` `BREAD` — `FoodProperties` (its own comment notes the registry has no bread row).

Each is small (~100-700 B); the mechanism is one generated items/enchantments table under `engine/world/data/` rather than per-file consts. Low priority next to §3.1-3.2.

---

## 4. Full ranking (bytes removed per unit of risk; Low=1, Medium=3, High=6)

| # | Proposal | Bytes | Risk | Bytes/risk |
|---|---|---|---|---|
| 1 | `meta.rs` declarative apparatus (§1.1) | 25,093 | Low | 25,093 |
| 2 | `cell.rs` `StateCapabilities` + `WormholeEdge` (§1.2) | 14,456 | Low | 14,456 |
| 3 | `effects.rs` unreachable methods (§1.4) | 13,975 | Low | 13,975 |
| 4 | `body.rs` `BodyParams`/`BodyOutputKey`/`pass` (§1.5) | 5,639 | Low | 5,639 |
| 5 | `player.rs` unreachable items (§1.6) | 4,861 | Low | 4,861 |
| 6 | `core.rs` `ServerResourceEvent` + tick faces + `apply_grounded_step` (§1.7) | 4,800 | Low | 4,800 |
| 7 | `combat.rs` unreachable shield/sweep/mace (§1.3) | 12,949 | Medium (wire-vs-delete decision) | 4,316 |
| 8 | `fluid.rs` `relax`/`contact_row`/`Turn` (§1.8) | 1,779 | Low | 1,779 |
| 9 | `effects.rs` `ROWS` → generated from `effects.tsv` (§3.1) | ~2,500 net | Low-Med | ~1,250 |
| 10 | `closure.rs` `close` (§1.8) | 938 | none (zero callers) | 938 |
| 11 | `cell.rs` name-lists → generated tables (§3.2) | ~2,000 | Medium | ~667 |
| 12 | Slime stepOn fold (§2.3) | ~500 | Low | 500 |
| 13 | Wither copy deletion (§2.6) | 420 | Low | 420 |
| 14 | `sweep.rs` `entity_query`, `clock.rs` `sum`/`RANDOM_TICK_CADENCE`, `scale.rs` `Order::Key` (§1.8) | ~1,160 | Low | ~1,160 |
| 15 | Honey slide fold after adjudication (§2.9) | ~800-3,500 | Medium-High | ~200-580 |
| 16 | Fluid drag fold (§2.1) | ~1,200-1,800 | High | ~200-300 |
| 17 | Exhaustion fold (§2.5) | ~240 | Low-Med | ~120 |
| 18 | `effects::hurt` fold (§2.8) | ~250 | Medium | ~83 |
| 19 | Two `LivingEntity.travel` copies (§2.2) | structural | High | — |
| 20 | Velocity snap fold (§2.7) | ~100 | Medium (semantic difference) | ~33 |

## 5. What this survey did not do

- Did not run `judge.sh` or `cargo` (per instructions); all verdicts quoted from `oracles/nature/verdicts.txt` as committed.
- Did not verify the two flagged behaviour deviations against the jar (exhaustion gate at `effects.rs:423`, invulnerable gate in `effects::hurt`, honey fall-distance reset): each is named where it appears, with the scenario or witness that would judge it.
- Did not survey files outside the named set, except as grep targets for callers (`sim.rs`, `mob.rs`, `block_hooks.rs`, `mining.rs`, `items.rs`, `interact.rs`, `attributes.rs`, `world_entities.rs`, `neighbor.rs`, `growth.rs`, `anvil.rs`, `boat.rs`, `pearl.rs`, `projectiles.rs`, `fishing.rs`, `tnt.rs`, `experience.rs`, `climb.rs`, `face.rs`, `breath.rs`, `blast.rs`, `entity_contact.rs`, `portal_wire.rs`, `bin/judge.rs`, `benches/speedometer.rs`) — several duplicates above were found exactly that way.

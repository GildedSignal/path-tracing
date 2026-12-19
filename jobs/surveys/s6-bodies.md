# Survey: s6-bodies — duplication and dead code in the body laws

Read-only survey. No source file was changed; no cargo, no judge.sh. Method: all ten files read end
to end; 987 `pub` items extracted and name-grepped across `engine/law/src` + `engine/law/tests`;
every claim below re-verified with a qualified grep (`crate::X::` / `X::` over `engine/law/src`
only, tests excluded); byte ranges measured with `sed -n 'A,Bp' | wc -c`; Nature coverage grepped
in `oracles/nature/scenarios/` per mechanic.

One caveat on method: a type used only through field access or return-type inference (e.g.
`PearlLanding`, `ItemRow`) does not appear in a name grep. Every "dead" claim below is a
*function or const* whose name was grepped, or a module whose every consumer chain was walked by
hand. `src=0` claims are conservative: the non-witness test files (`jar.rs`, `ties.rs`,
`certificates.rs`) would have counted as src hits, so `src=0` means no src reference exists.

Whole-file sizes (wc -c): projectiles.rs 75,097 · world_entities.rs 68,048 · items.rs 64,062 ·
items_law.rs 64,259 · pearl.rs 8,493 · fireball.rs 6,955 · boat.rs 24,101 · minecart.rs 43,575 ·
basis/body.rs 42,253 · basis/sweep.rs 11,153. Total 407,996 B.

---

## Top 5 proposals, ranked by bytes removed per unit of risk

Risk scale: **low** = nothing in `src/` calls the code, so no Nature verdict can change (the judge
runs `sim.rs`); the only cost is process — the witness tests that pin the code must move or be
deleted with it, and `map/principles.md` §21 says witness rows never fall, so that decision is
Julien's. **medium** = src-live code, bit-exactness must be re-proven per copy.

| # | Proposal | Bytes | Risk | Nature scenarios that would catch a mistake |
|---|----------|-------|------|---------------------------------------------|
| 1 | Move `world_entities.rs` out of `src/` (zero src-live behaviour) | 68,048 | low | none for cloud/eye/bolt/knot/golem/cube/blaze/enderman/villager/creeper/piglin/ominous; `wave4_entities/ghast_fireball.txt` + `shrunk/ghast_fireball-min.txt` exist but are judged through mob.rs's ghast rows, not this file (verify) |
| 2 | Move items_law.rs's test-only sections out of `src/` | 33,717 | low | none — no scenario names leash, map, brush, bundle, compass, crystal, dye, bottle, eye |
| 3 | Move projectiles.rs's test-only sections out of `src/` | 29,158 | low–medium | `wave4_entities/trident_flight.txt`, `survival/egg_throw_hatch.txt`, `survival/snowball_*.txt` exist — verify what judges them before moving (sim.rs uses only part of the throwable section) |
| 4 | Move boat.rs's test-only sections out of `src/` | 12,444 | low | none — no scenario names boat |
| 5 | Fold sim.rs's `add_to_inventory` onto items.rs's inventory-add law (delete the duplicate) | ~2,000 net + removes the divergence | medium | `wave3_verify/player_takes_bread.txt` (pickup), `item/item_*.txt` |

Then, in order: fireball.rs whole file (6,955 B, low); basis/body.rs tail 609–802 (6,769 B, low);
minecart.rs push/contact/furnace blocks (7,812 B, low–medium — resolve the entity_contact.rs
divergence first); items.rs riptide/spin + Unbreaking + drop-velocity sections (~8,900 B, low–medium);
and the src-live duplicate folds (D1–D14 below, hundreds to ~2,000 B each, medium risk —
bit-exactness).

---

## 1. Dead code — whole modules and sections with zero src callers

### 1.1 world_entities.rs — 68,048 B, no src-live behaviour at all

Evidence:

```
$ grep -rln "world_entities" engine/law/src --include="*.rs" | grep -v "src/world_entities.rs"
engine/law/src/items_law.rs      # import {Cloud, EyeOfEnder, CLOUD_LINGERING, CLOUD_RADIUS} + 2 re-exports
engine/law/src/lib.rs            # mod decl
engine/law/src/population.rs     # doc comment only
engine/law/src/portal.rs         # throw_eye -> EyeOfEnder::signal_to
$ grep -c "ireball\|Cloud\|Fangs\|Bolt\|EyeOfEnder" engine/law/src/sim.rs
0
$ grep -rn "throw_eye" engine/law/src engine/law/tests --include="*.rs" | grep -v "src/portal.rs"
engine/law/tests/progression_witness.rs:501,507,514,520   # only callers
```

Every consumer chain terminates in test-only code: `portal::throw_eye` is called only from
`tests/progression_witness.rs`; items_law's `LINGERING_CLOUD`, `eye_survives`, `eye_ends`,
`eye_target` all have zero src callers; projectiles.rs's `pub use crate::items_law::LINGERING_CLOUD`
re-export has zero src callers. Direct grep for the section functions outside the file returns
only false positives (clock.rs's own `BoltClock`, blast.rs banner strings, mob.rs's own rows):

```
$ grep -rn "cloud_tick\|fangs_hit\|fire_sites\|thunder_strike\|ghast_\|blaze_\|enderman_\|villager_\|creeper_\|piglin_\|cube_\|snow_trail\|knot_\|rocket_\|ominous_\|eye_delta" engine/law/src --include="*.rs" | grep -v "src/world_entities.rs" | grep -v lib.rs
(no hits)
```

Measured sections (wc -c): header 1–51 = 3,054 · AreaEffectCloud 52–207 = 8,303 · EvokerFangs
208–280 = 3,625 · EyeOfEnder 281–358 = 4,027 · FireworkRocket 359–406 = 2,866 · LightningBolt
407–523 = 5,972 · LeashKnot 524–569 = 2,624 · SnowGolem 570–608 = 2,488 · Cube 609–705 = 4,706 ·
Ghast 706–783 = 3,955 · Blaze 784–883 = 4,323 · EnderMan 884–966 = 4,380 · Villager 967–1026 =
3,366 · Creeper 1027–1099 = 4,022 · Piglin 1100–1186 = 4,349 · OminousItemSpawner 1187–1278 =
4,710.

The file's second half duplicates rows that ARE wired: mob.rs holds the src-live `Row`s for
`BLAZE` (mob.rs:317), `CREEPER` (365), `ENDERMAN` (391), `MAGMA_CUBE` (473, `Control::Cube {
jump_bonus: 0.1, jump_delay_mul: 4 }` — the same `CUBE_MAGMA_HOP = 4` as world_entities'
`cube_hop_delay`), `SLIME` (571), `PIGLIN` (516), and mob.rs:106–131/414–416 port
`GhastMoveControl.floatDuration` and `FLYING_SPEED * 5/3` — the same law as world_entities'
`ghast_float_delay`/`ghast_shove` (GHAST_FLYING_SPEED 0.06 · 5/3). That is why this file is
test-only: the wired port lives in mob.rs. **Proposal:** move the file to `engine/law/tests/` (or
wire the missing entities into sim.rs — his call); as src code it is 68 KB of context paid for no
sim behaviour. Risk: low for verdicts; the witness files (`world_entities_witness.rs`,
`day_timeline_witness.rs`, `entities_remaining_witness.rs`, parts of `jar.rs`) reference it and
must move with it.

### 1.2 fireball.rs — 6,955 B, zero src-live items

```
$ grep -rn "fireball::" engine/law/src --include="*.rs" | grep -v "src/fireball.rs"
engine/law/src/projectiles.rs: DRAGON_FIREBALL: AffineBody = crate::fireball::HURTING;   ( + 1 doc comment )
$ grep -rn "DRAGON_FIREBALL\|WITHER_SKULL\|wither_skull\|dragon_fireball" engine/law/src --include="*.rs" \
    | grep -v "src/projectiles.rs" | grep -v "src/fireball.rs"
engine/law/src/world_hooks.rs:1925: pub fn wither_skull_is_dangerous(...)   # own fn, own const; no reference to projectiles/fireball
```

`HURTING`'s only consumers (`DRAGON_FIREBALL`, `WITHER_SKULL`, `WITHER_SKULL_DANGEROUS`) are
themselves test-only (zero src callers). Everything else — `tick`, `Kind`, `FireballBody`,
`burst`, `damage`, `ignite`, `on_deflection`, `default_power`, `small_ignite_then_hurt`,
`small_places_fire`, 15 consts — is pinned only by `tests/fireball_witness.rs`. Measured:
lines 1–45 = 2,541 B, 50–151 = 4,180 B. sim.rs has no fireball entity at all (grep count 0), so
the ghast's fireball in `wave4_entities/ghast_fireball.txt` is judged through mob.rs's ghast rows,
not through this file — verify before moving. Risk: low.

### 1.3 projectiles.rs — 29,158 B of test-only sections

| Section | Lines | Bytes | src callers |
|---|---|---|---|
| SpectralArrow | 435–448 | 699 | none (`spectral_glow` tests-only) |
| ThrownTrident | 449–533 | 4,890 | none — `trident_returns`, `trident_acceptable_owner`, `TRIDENT` have zero references anywhere outside the file |
| Throwable bodies + landings (ThrownBody table, Lands, egg_hatch, splash_*, orbs_direction, burst_velocity, llama spit) | 692–867 | 9,627 | none — sim.rs uses `throw_item`/`ThrowUse`/`SNOWBALL`/`egg_chicks`/`snowball_damage` from 534–691, not this table |
| Firework + Dispense | 868–950 | 5,094 | none |
| FishingHook cast/pull | 951–991 | 2,040 | none |
| DragonFireball + WitherSkull | 992–1101 | 6,808 | none (see 1.2) |
| ShulkerBullet | 1102–1366 | 13,058 | **partial**: sim.rs uses `shulker_bullet_steer` (1204), `shulker_bullet_move` (1216), `rotate_towards_movement` (1340), `ShulkerBullet`; `shulker_bullet_select`/`_spawn`/`_maintain` and all 11 consts are test-only |

The src-live core is lines 1–433 (bow/crossbow/arrow — used by sim.rs and items_law.rs) and
534–691 (Throwable rows + `throw_item`). Nature scenarios that name these mechanics:
`wave4_entities/trident_flight.txt`, `shrunk/trident_flight-min.txt`,
`survival/egg_throw_hatch.txt`, `survival/snowball_hurts_blaze.txt`,
`survival/snowball_throw_arc.txt`, `shrunk/snowball_hurts_blaze-min.txt`,
`shrunk/shulker_bullet_arc-min.txt`, `shrunk/shulker_bullet_levitate-min.txt`. Since sim.rs
never calls the trident/egg-hatch/splash code, those scenarios either judge another path or do not
exercise it — check the judge's scenario list before moving anything.

### 1.4 items_law.rs — 33,717 B of test-only sections

src-live set (verified by qualified grep over sim.rs + player.rs + projectiles.rs): `row`,
`waxed`, `after_use`, `Hand`, `Remainder`, `UseOnCell`, `WAX_SET_FLAGS`, `bow_shot`,
`crossbow_volley`, `calculate_view_vector`, `should_emit_particles_and_sounds`,
`emit_particles_and_sounds_draws`, `consume_completion_draws`, plus the `ItemRow` type through
`row`'s return. Everything else has zero src callers:

| Section | Lines | Bytes |
|---|---|---|
| Ender eye | 509–551 | 2,576 |
| End crystal + bottle/potion + wind charge + fishing rod + firework + lingering cloud | 552–662 | 6,986 |
| Leash | 663–716 | 2,918 |
| Compass/lodestone | 717–760 | 2,158 |
| Map | 761–843 | 4,265 |
| Brush | 844–931 | 3,942 |
| Bundle (Weight/Fraction arithmetic) | 932–1045 | 5,333 |
| Name tag + steering + honeycomb + knowledge book + dye | 1046–1149 | 5,539 |

No Nature scenario names any of these mechanics (grep for leash/map/brush/bundle/lodestone/
crystal/dye/eye/bottle over `oracles/nature/scenarios/` returns nothing). Pinned by
`tests/items_law_witness.rs`. Risk: low for verdicts; witness rows must move with the code.

### 1.5 boat.rs — 12,444 B of test-only sections

src-live (qualified grep): `tick_body` (sim.rs:7188), `BoatBody`/`Controls`/`BoatStatus`
(sim.rs:26), `boat_aabb` (entity_contact.rs). Everything else:

| Section | Lines | Bytes | Note |
|---|---|---|---|
| `seat` | 36–54 | 1,069 | zero callers anywhere in src |
| BoatHurtState/hurt_server/tick_decay | 107–174 | 2,161 | `hurt_server` zero callers; `tick_decay` intra-file via `tick_body` |
| boat_pov_hit + place_boat + BoatPickTarget/BoatPlaceResult | 175–258 | 3,435 | zero src callers; sim.rs:5919 `spawn_boat` constructs a boat directly, no item-use path |
| can_mount/start_riding_pose/add_passenger_seat/clamp_rotation/position_rider_rotation/collision_horizontal_escape_vector/dismount_location | 403–521 | 5,779 | zero src callers |

`get_status`/`get_ground_friction`/`control_boat`/`float_boat`/`water_entry` are intra-file-live
via `tick_body` but their `pub` exposure is unused. No Nature scenario names boat. Risk: low.

### 1.6 minecart.rs — 7,812 B unreferenced + a live divergence

src-live (sim.rs only): `tick` (sim.rs:7456), `Minecart`, `Facing::summoned` (sim.rs:6541),
`CartKind::all` (sim.rs:1213), `CartConditions`, `RailStep`. Unreferenced in src (zero callers
even intra-file):

- `CartBody`/`Contact`/`contact`/`push`/`push_other_cart` — lines 656–761 = **5,646 B**. The full
  `AbstractMinecart.push`/`pushOtherMinecart`/`pushAndPickupEntities` port.
- `FurnaceCart`/`add_fuel`/`furnace_slowdown`/`push_along` — lines 616–655 = **2,166 B**.

The rail-query fns (`rail_at_position` 355, `rail_info` 363, `rail_at` 377, `rails_tag_below` 380,
`rail_under` 762) and ~30 pub consts (SLOPE_ACCEL…FACE_FULL_TURN, lines ~290–353) are
intra-file-live via `Minecart::step`/`move_along_track` but their pub exposure is unused;
`come_off_track`/`get_pos`/`get_pos_offs` (545–615 = 4,507 B) likewise.

**Divergence to resolve first:** entity_contact.rs wires a *simplified* cart push —
`entity_contact.rs:1239-1243` asserts "`Minecart` and `Other` are ONE row" — while
minecart.rs:710–760 ports the full `AbstractMinecart.push` law that nothing in src calls. Two
cart-push laws exist; only the simplified one is judged by sim. Nature: `shrunk/minecart_on_rail-min.txt`
and `shrunk/sand_onto_rail-min.txt` exercise `tick` (which stays), not `push`. Risk: low–medium.

### 1.7 items.rs — ~8,900 B test-only + the sim.rs duplicate

- Riptide / Auto-Spin-Attack section, lines 190–304 = **4,828 B**: `trident_spin_attack_strength`
  and `riptide_push` have zero callers in src (verified grep); `SpinAttack`,
  `check_auto_spin_attack`, `bounce`, `GROUNDED_HOP`, `SPIN_ATTACK_POSE_*` likewise. Note
  interact.rs:128 re-states the same pose dimensions inline (see D10).
- Unbreaking section, lines 802–850 = **2,953 B**: `unbreaking_remove_chance`, `remove_binomial`,
  `durability_change` have zero src callers outside items.rs (blast.rs and containers.rs use
  `are_mergable`/`stack_merge`/`add_resource`/`SlotStack`/`Stock`, which ARE src-live).
- Drop velocities, lines 666–692 (~1,200 B of the 1,733 B measured for 655–692): `drop_origin`,
  `drop_velocity_aimed`, `drop_velocity_toss` have zero src callers — pinned only by items.rs's
  inline `#[cfg(test)]` module. `Player.drop` is not simulated in src.
- **The duplicate:** sim.rs:1401–1420 `add_to_inventory` re-implements items.rs's
  `add`/`fill_order`/`free_slot`/`slot_with_remaining_space`/`add_resource`/`take` family
  (lines 693–801 = 5,106 B). Both doc comments cite the same jar methods (`Inventory.add(-1,
  stack)`, `getSlotWithRemainingSpace`: selected hotbar, offhand 40, then 0..36; `getFreeSlot`;
  `min(maxStackSize, 99)`). items.rs's `add`/`free_slot`/`slot_with_remaining_space` have zero src
  callers. Differences that a fold must preserve: items.rs's `add` carries the damaged-stack
  `whole` rule (a damaged stack never stacks, moves at once past the band) and
  `SlotStack::accepts` requires `hi > 1` (stackable); sim.rs's version has neither. Fill order is
  identical: `[selected, 40]` then `0..36`.

### 1.8 basis/body.rs — 6,769 B test-only tail (lines 609–802)

Verified zero src references outside body.rs for: `BodyParams` + `as_affine` + `step_free` +
`step_steered` (609–654), `PoweredBody` + `FIREWORK_ROCKET` (655–678 — its only src consumers are
world_entities' test-only `ROCKET_LIFT/DRAG/BLOCKED_DRAG` consts and `rocket_body`), `RiptidePush`
(680–709 — `TRIDENT_RIPTIDE` is named by items.rs:195–219, but items.rs's riptide fns are
themselves test-only, so the chain is transitively dead), `PLAYER_PARAMS`/`ITEM_PARAMS`/
`THROWABLE_PARAMS`/`ARROW_PARAMS`/`LIVING_DEFAULT_PARAMS` (715–743), `BodyOutputKey` +
`of_kinematics` + `of_player` (744–802 = 1,805 B). Grep:

```
$ grep -rn "BodyParams\|BodyOutputKey\|PoweredBody\|step_free\|step_steered\|PLAYER_PARAMS\|ITEM_PARAMS\|THROWABLE_PARAMS\|ARROW_PARAMS\|LIVING_DEFAULT_PARAMS\|of_kinematics\|of_player" engine/law/src --include="*.rs" | grep -v "src/basis/body.rs"
(no hits)
```

### 1.9 basis/sweep.rs and pearl.rs — small items

- `sweep::entity_query` (208–211): test-only (`delta_26_3_witness.rs`, 5 refs). `sweep::shapes`
  (143) IS src-live (sim.rs:51 `use crate::basis::sweep::shapes as collide_with_shapes`);
  `moved`/`collide` src-live (body.rs:534, core.rs:574, mob.rs:2268, sim.rs:4644).
  `DATA_VERSION_26_3` (29): test-only (6 refs), used intra-file by `Delta::at`.
- pearl.rs: `spawn_origin` (32–38) is pub but file-local (called only by `use_ender_pearl`);
  `pearl_tick_at` is test-only (`delta_26_3_witness.rs`); `PEARL_SHOOT_POWER`/`INACCURACY`/
  `PITCH_OFFSET`/`COOLDOWN_SECONDS` intra-file only; `PEARL_WIDTH`/`HEIGHT` (27–28) test-only +
  intra-file. Src-live: `use_ender_pearl`, `pearl_tick` (sim.rs:7268), `throwable_flight`,
  `PearlState::new`/`snapped_to`, `is_on_cooldown`/`add_cooldown_end_tick` (imported by
  projectiles.rs), `PEARL_COOLDOWN_TICKS` (items_law.rs).

---

## 2. Duplicates — same computation, two or more copies

For each: copies with file:line, what they share, how they differ, the one mechanism, and whether
the copies provably agree bit-exactly.

### D1. `Entity.calculateViewVector` ported three times — copies do NOT provably agree

- `math.rs:97` `calculate_view_vector(yaw, pitch) -> Vec3`: radians widened to f64, sin/cos in
  f64, products in f64, returns f64.
- `projectiles.rs:15` `calculate_view_vector(x_rot, y_rot) -> (f32,f32,f32)`: wraps math's,
  swaps the argument order, narrows each f64 product to f32 (double rounding).
- `items_law.rs:499` `calculate_view_vector(pitch, yaw) -> (f32,f32,f32)`: independent
  implementation, all arithmetic in f32 (`sy * cp` etc.).
- boat.rs uses `math::calculate_view_vector` directly; sim.rs calls items_law's.

**They can disagree by 1 ulp**: `f32(a) * f32(b)` vs `(f64(a) * f64(b)) as f32` is a classic
double-rounding pair. One mechanism: a single `calculate_view_vector` in math.rs with the jar's
own rounding path, all call sites converted. **Must be verified against the jar per call site
before folding** — the three ports took three different rounding paths, and at most one is the
jar's. Risk: medium. Nature: crossbow/arrow scenarios (`player/player_shield_arrow.txt`,
`dim/end_crystal_arrow*.txt`) exercise the view vector through sim.rs's items_law call.

### D2. `0.017453292f32` (degrees→radians) spelled as a literal 30 times

`interact.rs:34` already names it: `pub const DEGREES_TO_RADIANS: f32 = 0.017453292f32;`, but
30 literal spellings exist across 13 src files — 21 of them in the surveyed files: boat.rs ×3
(`seat` :38, `control_boat` :60-61), items.rs ×5 (`drop_velocity_aimed` :673-676 etc.),
items_law.rs ×3 (`calculate_view_vector` :500-501), minecart.rs ×1 (`push_other_cart` :735),
projectiles.rs ×5 (`shoot_from_rotation` in body.rs ×4, `fishing_cast`, `arrow_face`…),
basis/body.rs ×4. One mechanism: use `interact::DEGREES_TO_RADIANS` everywhere (or move the const
to math.rs, which is where `sin_cos_degrees` already re-spells it at math.rs:93). Bit-exactness:
identical literal, safe fold. Bytes: small (~200 B) but 30 sites of drift risk removed.

### D3. The deg-per-rad constant — five spellings, two of them NOT bit-identical

- `57.2957763671875` (the widened f32 quotient `180.0f / (float)π`): basis/body.rs:576 (`facing`),
  projectiles.rs:401 (`arrow_face`), projectiles.rs:1344 (`rotate_towards_movement`), mob.rs:2180,
  world_hooks.rs:1862-1863.
- minecart.rs:267 (`Facing::turned`) uses `atan2(dz, dx) * FACE_HALF_TURN as f64 / PI` — the f64
  quotient `180.0 / π = 57.29577951308232…`, a **different double** from `57.2957763671875`.
  The products differ in the last ulps and can round to different f32s.

The minecart comment cites the jar spelling `(float)(Mth.atan2(dz, dx) * 180.0 / PI)` — double
math then narrow — which is genuinely a different jar expression from Projectile's
`* 57.2957763671875`. So both may be faithful; the fold is one named constant *per jar form*
(`DEG_PER_RAD_WIDENED_F32` and `DEG_PER_RAD_F64`), not one constant. Do not merge the two forms.
Risk: medium if merged blindly; low if kept per-form.

### D4. `(int)(seconds * 20.0f)` truncation — three copies, identical

- pearl.rs:24 `PEARL_COOLDOWN_TICKS = (PEARL_COOLDOWN_SECONDS * 20.0f32) as i32`
- projectiles.rs:605 `use_cooldown_ticks(seconds) = (seconds * 20.0f32) as i32`
- items.rs:106 `consume_ticks(consume_seconds) = (consume_seconds * 20.0f32) as i32`

Same formula (`UseCooldown.ticks` / `Consumable.consumeTicks` are the same jar cast). One
mechanism: one `seconds_to_ticks(f32) -> i32` in math.rs or basis. Safe fold, identical
semantics. ~150 B.

### D5. The throwable spawn eye-drop — constant and function duplicated

- pearl.rs:22 `PEARL_SPAWN_EYE_DROP: f64 = 0.1f32 as f64` ≡ projectiles.rs:544
  `THROWABLE_SPAWN_EYE_DROP: f64 = 0.1f32 as f64` (same value, same cast).
- pearl.rs:32–38 `spawn_origin` ≡ projectiles.rs:614–618 `throw_spawn`: both compute
  `(owner.x, get_eye_position(owner, eye_height).y - drop, owner.z)`.

One mechanism: the pearl becomes a `Throwable` row (D6) and `spawn_origin`/`PEARL_SPAWN_EYE_DROP`
delete. Safe fold. ~400 B.

### D6. `use_ender_pearl` duplicates `throw_item`

- pearl.rs:82–104 `use_ender_pearl(input: &PearlUseInput)`: gate `is_spectator || stack_count <= 0
  || is_on_cooldown(...)`, then `launch(wrap(x_rot), wrap(y_rot), PITCH_OFFSET, SHOOT_POWER,
  INACCURACY, draws, known_movement, on_ground)`, `remaining_stack` (infinite ? count : count-1),
  `cooldown_end_tick = tick + PEARL_COOLDOWN_TICKS`.
- projectiles.rs:659–680 `throw_item(input: &ThrowUse)`: the same gate (imports `is_on_cooldown`
  and `add_cooldown_end_tick` *from pearl.rs*), the same `launch(...)` call, the same
  `remaining_stack`, a conditional cooldown. projectiles.rs's own doc says: *"The ender pearl is
  this row with a 20-tick cooldown and its own hit handler (`pearl::use_ender_pearl`)."*
- `PearlUseInput` (pearl.rs:48–63) and `ThrowUse` (projectiles.rs:621–641) are near-identical
  structs (13 vs 15 fields).

One mechanism: the pearl is a `Throwable` row `{ pitch_rotation: 0.0, power: 1.5, inaccuracy: 1.0,
body: THROWABLE, eye_drop: 0.1, cooldown_seconds: 1.0, stack_size: 16 }` plus its own landing
handler; `use_ender_pearl`, `PearlUseInput`, `PearlUseResult` delete. **Difference to preserve:**
`throw_item` takes a `sound_draw` input and computes `sound_pitch`; `use_ender_pearl` takes no
sound draw — the RNG draw count at the use differs, so the folded row needs a no-sound flag or the
pearl's witness draws shift. Risk: medium. Nature: `body/pearl_yaw_wrap.txt`,
`player/player_pearl_throw.txt`, `shrunk/pearl_throw-min.txt`,
`shrunk/player_pearl_throw-min-min.txt` — four scenarios judge the pearl use directly.

### D7. The half-turn lerp loop — two copies

- basis/body.rs:582–588 `lerp_rotation(old, target)`: two `while` loops bringing `target` within
  half a turn of `from`, then `from + 0.2 * (target - from)`.
- projectiles.rs:1340–1358 `rotate_towards_movement`: an inner `turn` closure with the *same two
  while loops*, then `from + speed * (new - from)`.

One mechanism: `lerp_rotation_factor(old, target, factor)`; `lerp_rotation` becomes the
`factor = 0.2` call. Bit-exactness: identical loop, parameterized factor — safe if the factor is
passed as f32 exactly as today (`0.2` literal vs `speed` param). ~200 B. Nature: shulker bullet
scenarios (`shrunk/shulker_bullet_arc-min.txt`) judge `rotate_towards_movement` via sim.rs.

### D8. The `atan2 * deg` facing pair — three copies

- basis/body.rs:575–580 `facing(v)`: `(atan2(v.x, v.z) * deg, atan2(v.y, horiz) * deg)`.
- projectiles.rs:401–414 `arrow_face`: recomputes the same two `atan2 * deg` expressions inline
  (with the no-physics negation) instead of calling `facing`.
- projectiles.rs:1344–1352 `rotate_towards_movement`: same pair again with +90/−90 offsets.

One mechanism: `facing` (plus the offset/negation at the call site). Careful: `arrow_face`'s
argument order is (x_rot, y_rot) and it lerps pitch toward the *second* component — the fold must
keep each site's component order. Risk: medium-low. Nature: arrow scenarios
(`player/player_shield_arrow.txt`, `dim/end_crystal_arrow*.txt`).

### D9. `Entity.igniteForTicks`'s "keep the longer burn" — three copies

- fireball.rs:133–136 `ignite(existing_ticks, seconds)`: `max(existing, floor_f32(seconds * 20))`.
- falling.rs:141–143 `ignited(remaining_fire_ticks)`: `max(remaining, 300)` — the same rule with
  `floor(15.0 * 20) = 300` precomputed (`LAVA_IGNITE_TICKS`).
- mob.rs:1262–1266: `SUN_FIRE_TICKS = 160` (`floor(8.0f * 20.0f)`) and `LAVA_FIRE_TICKS = 300` as
  bare constants, with the max spelled at each call site.

One mechanism: `ignite_for_ticks(existing: i32, seconds: f32) -> i32` in one place (fireball.rs's
`ignite` generalized), the constants derived from it. Bit-exactness: `floor_f32(15.0*20.0)` and
`floor_f32(8.0*20.0)` are exact, so the derived constants are identical. Safe fold. ~300 B.

### D10. Spin-attack pose dimensions — two spellings, same values

- items.rs:203–205: `SPIN_ATTACK_POSE_WIDTH/HEIGHT/EYE_HEIGHT = 0.6 / 0.6 / 0.4` (named consts).
- interact.rs:128: `EntityPose::FallFlying | Swimming | SpinAttack => PoseDimensions { width: 0.6,
  height: 0.6, eye_height: 0.4 }` (inline literals).
- population.rs:913: a third spelling of the concept, `Pose::SpinAttack`.

One mechanism: one pose-dimensions row per pose (interact.rs's table is the src-live one; items.rs's
consts delete with the test-only spin section 1.7). Safe fold (identical values). ~150 B.

### D11. The projectile flight shape — three copies of one loop

- pearl.rs:174–186 `throwable_flight`: `tick_count += 1`, `THROWABLE.advance(GravityDragMove, …,
  |delta| trace(...))`, `pos = endpoint`, yaw lerp.
- fireball.rs:105–118 `tick`: `tick_count += 1`, velocity += `normalize(v) * acceleration_power`,
  then the same `advance(GravityDragMove, …, trace)` + `pos = endpoint`.
- projectiles.rs:1216–1223 `shulker_bullet_move`: `tick_count += 1`, `trace(...)`, `pos += vel`.

One mechanism: a `flown_body` helper parameterized by the pre-move velocity term (none / fireball's
acceleration / none) and the post-move facing update. The fireball's acceleration term is the only
real difference; the trace-and-land shape is identical. Risk: medium (order of the acceleration
add vs gravity/drag must stay exactly as today). Nature: pearl + shulker + ghast_fireball
scenarios. ~400 B.

### D12. The firework lifetime — ported three times

- projectiles.rs:886 `firework_lifetime(flight_duration, draws) = 10 * (1 + flight) + draws[0] + draws[1]`
  (draws bounded 6 and 7).
- world_entities.rs:376–380 `rocket_lifetime(random, flight_duration)`: the same formula with
  `random.next_int(6) + random.next_int(7)` inline.
- elytra.rs:20 `firework_lifetime_bounds(flight_duration)`: `base = 10 * (1 + flight)`, bounds
  `(base, base + 11)` — the same row as bounds.

All three are test-only in src (zero src callers outside their files). One mechanism: one
`firework_lifetime` + one bounds derivation. deletes with sections 1.1/1.3. ~300 B net.

### D13. The ghast float law — ported twice, only one is wired

- world_entities.rs:706–783 (test-only): `ghast_float_delay`, `ghast_shove` =
  `normalize(wanted - pos) * (GHAST_FLYING_SPEED * 5.0 / 3.0)` with `GHAST_FLYING_SPEED = 0.06`.
- mob.rs:106–131, 414–416 (src-live): `GhastMoveControl.floatDuration` clock and
  `FLYING_SPEED * 5/3 (0.06 * 5/3 = 0.1)` in the ghast `Row`.

Same constants, same formula, two files; the wired one is mob.rs's. This is the pattern behind
section 1.1: world_entities' mob half re-ports laws that mob.rs already holds as rows
(`Control::Cube { jump_delay_mul: 4 }` ≡ `CUBE_MAGMA_HOP = 4`, etc.). One mechanism: the mob
table's row is the law; world_entities' copies delete with 1.1. Risk: low (the copies are
test-only).

### D14. Countdown-and-test patterns — four spellings

- world_entities.rs:33–37 `due(left)`: `*left -= 1; *left <= 0`.
- basis/clock.rs `Cooldown::cool`: steps while above the pin (the shared mechanism).
- items.rs:154–158 `use_item_tick`: `*remaining -= 1; *remaining == 0 && …`.
- minecart.rs `FurnaceCart::tick`: `if self.fuel > 0 { self.fuel -= 1; }`.

`basis/clock.rs` already provides `Cooldown`/`Crossing` for exactly this; `due` is a `Crossing`
row (`step: -1, at: 0`), `use_item_tick` a `Crossing` with a gate. One mechanism per reading,
already named in clock.rs's doc — the call sites should use them. Small bytes, real drift risk
removed. (All four sites are in test-only or intra-file code except `use_item_tick`, which sim.rs
calls.)

---

## 3. Data in code — literal tables that are jar data

Each cites its jar source in the code; each belongs in a generated table under `engine/world/data/`
(or `engine/law/tests/data/`), with the generator stored, not the generated.

| Table | Location | Bytes (measured) | Jar source (as cited in code) |
|---|---|---|---|
| `PIGLIN_BARTER_TABLE` (19 weighted entries) | world_entities.rs:1114–1125 | 1,026 (range 1112–1126) | `data/minecraft/loot_table/gameplay/piglin_bartering.json` — a loot table spelled as a Rust const |
| `MELTING_BIOMES` (7 biomes) + `MELTING_DIMENSION` | world_entities.rs:585–587 | ~300 | `gameplay/snow_golem_melts` + `data/minecraft/dimension_type/the_nether.json` |
| `VILLAGER_DAY` / `BABY_VILLAGER_DAY` (5 keyframes each) | world_entities.rs:984–991 | ~700 | `data/minecraft/timeline/villager_schedule.json` |
| `DYE_IDS` (16 dyes) | items_law.rs:227–233 | 595 | `DyeColor.<clinit>` order / `ColorCollection` registration |
| `REGISTRY` (~38 item rows) | items_law.rs:246–328 | 5,765 | `Items.<clinit>` + each item class; the file's own doc says *"A row is data; a derivation is a function"* |
| `RAIL_ROWS` (10 shapes × 5 columns) | minecart.rs:70–85 | 1,324 | `RailShape` enum + `AbstractMinecart.lambda$static$0` (`EXITS` map) |
| `KIND_ROWS` (7 cart kinds) | minecart.rs:190–208 | 1,530 | the seven `EntityType` minecart classes' overrides (`isRideable`, `isFurnace`, `getMaxSpeed`, `activateMinecart`) |
| Food `Consumable` consts (7 rows) | items.rs:93–103 | ~900 | `Items.<clinit>` + `FoodProperties.Builder.build()` |
| `Throwable` rows + `THROWABLES` (5+6 rows) | projectiles.rs:575–610, 726–740 | ~2,500 | `EggItem.use`, `SnowballItem.use`, `Items.<clinit>` `stacksTo` |
| `SURFACES` (5 boat statuses) | basis/body.rs:~490–500 | ~800 | `AbstractBoat.Status` ordinal order |
| `PADDLE` (4 floats) | boat.rs:52 | ~80 | `AbstractBoat.controlBoat @8-211` |
| Entity sizes scattered as consts | pearl.rs:27–28 (0.25×0.25) ≡ items.rs:617–618 (`WIDTH`/`HEIGHT` 0.25) ≡ body.rs `THROWABLE_PARAMS`; projectiles.rs `SHULKER_BULLET_SIZE` (0.3125) ≡ fireball.rs `SMALL_WIDTH` (0.3125); boat.rs:17–18; world_entities.rs `FANGS_WIDTH/HEIGHT`, `GOLEM_WIDTH/HEIGHT`; body.rs:715–743 `*_PARAMS` | ~1,500 total | `EntityTypes.<clinit>` `sized(w, h)` — one generated `entity_sizes` table would hold every row once |

The entity-size row is the worst offender for the "one mechanism" principle: the same
`EntityDimensions` fact (pearl = item = 0.25×0.25; shulker bullet = small fireball = 0.3125) is
stated in two to four files with no shared table, so a size correction must be made in N places.

---

## 4. Nature coverage map (grep of `oracles/nature/scenarios/`)

Judged directly (scenarios exist): pearl (4 files), minecart-on-rail (2), fireball via ghast (2 —
judged through mob.rs, not fireball.rs), arrow (4), snowball (3), egg hatch (1), trident (2),
shulker bullet (2), item entity (7: `item/item_*.txt`, `body/sweep_off_boxed_item.txt`,
`drop/drop_lava_burn.txt`), pickup (`wave3_verify/player_takes_bread.txt`).

**No scenario names:** boat, cloud, eye of ender, inventory/slots, wither skull, dragon fireball,
fishing hook, firework rocket, llama spit, wind charge, experience bottle, splash/lingering potion,
activator/powered rail, furnace cart, leash, map, brush, bundle, lodestone, end crystal, dye,
knowledge book, name tag, steering stick. For every proposal in sections 1.1–1.5 and most of 1.6–1.8,
Nature provides **no** catching scenario — the only safety net is the witness tests, which is why
those proposals are ranked by "low risk to verdicts" but carry the process caveat (witness rows
never fall; the move-out-of-src decision is Julien's).

---

## 5. What I did not do

- Did not run cargo or judge.sh (per instructions); all claims are from reading and grep.
- Did not verify bit-exactness of D1/D3 by computation — flagged as must-verify before folding.
- Did not walk every one of the 552 zero-src names individually; the module-level claims (1.1–1.8)
  were each verified with qualified greps, and the per-item lists in the working notes
  (scratchpad `s6-bodies-survey-findings.md`) record the full name-level tally for follow-up.
- Type-only deadness (e.g. `PearlLanding`, `Volley`, `UseCost`) was checked by hand only where
  claimed; field-access usage can hide a live type from a name grep.

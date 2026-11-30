# Wave 11: the server-owned chain gets a caller

Owned: `engine/law/src/core.rs`, `engine/law/src/env_damage.rs`, `engine/law/src/state.rs`,
`engine/law/src/lib.rs`, `engine/law/tests/server_tick_witness.rs` (new),
`engine/plan/src/flight.rs`, `engine/mind/src/pool.rs`, `engine/native/src/resident.rs`,
`README.md` (the yardstick block only). Branch `w11/server-chain`, base `7c5811ad`.
`engine/law/src/sim.rs`, `engine/law/src/certificate.rs`, `map/`, `scripts/`, `bot/` and
`server-mod/` untouched.

The job: the chain the map calls server-exact had no caller. `law::try_tick` is
`step(..).map(|_| ())`, so it dropped `Effect.contact`; `tick_server_resources`,
`PlayerState::tick_effects`, `breath::tick_air`, `core::server_freeze_step` and
`env_damage::ask` were reached only from tests. A bot in lava took 4.0 (the cell walk hurts
in-place), a bot on magma took nothing (its request went in the bin), a frozen body never thawed and
an air supply never moved. That is now false of the engine, and *only* of the engine: `try_tick`,
`tick` and `step` are bit-identical to before, so every witness row and the whole planner stand
still.

| file | base | now | Δ |
|---|---|---|---|
| `core.rs` | 1,040 | 1,113 | +73 |
| `env_damage.rs` | 185 | 216 | +31 |
| `state.rs` | 393 | 396 | +3 |
| `lib.rs` | 1 export | 2 exports | +1 |
| **law src** | **20,681 / 31,745** | **20,736 / 31,848** | **+55 / +103** |
| `tests/server_tick_witness.rs` | — | 191 | +191 |

`scripts/yardstick.sh`: `law 20736 code lines, 31848 raw, 71 files; witnesses 11414 rows in 85
tables`. Rows did not move (11,414 in 85 tables, the floor exactly).

## 1. One entry point, one order

```rust
pub fn server_tick(s: &mut PlayerState, world: &impl World, input: &Input) -> Result<Effect, Refusal>
```

One server tick of one body, in the order `ServerPlayer.doTick` runs it (jar: `ServerLevel
.tickNonPassenger` → `tickCount++`; `ServerPlayer.tick` → `invulnerableTime--`;
`ServerPlayer.doTick` → `Player.tick` → `LivingEntity.baseTick` (air, then `tickEffects`) →
`aiStep` (`tickRegeneration`, travel, `applyEffectsFromBlocks` = the cell walk, then the freezing
block) → `FoodData.tick`):

```
tick = s.t + 1                       # Entity.tickCount, raised before the body's tick
hurt window cools                    # ServerPlayer.tick, before doTick
step_with(.., ServerChain)           # Player.tick: the fluids, the fire clock, the move, the
                                     # cell walk, its contact request; NOT its food estimate
breath::tick_air → s.air, Drown bit  # LivingEntity.baseTick's air section
s.tick_effects(tick)                 # LivingEntity.baseTick, last cause
server_freeze_step → s.ticks_frozen  # Entity.getTicksRequiredToFreeze, aiStep's freezing block
  Freeze bit when the counter is full and canFreeze
checkBelowWorld → OutOfWorld bit     # Entity.baseTick, below minY - 64
env_damage::ask(the tick's requests) # one pipeline, the table's order
tick_server_resources(tick)          # ServerPlayer.tickRegeneration, then FoodData.tick
```

Three facts are each held once: `core::can_freeze` (`LivingEntity.canFreeze`: not a spectator, no
freeze-immune wearables) now serves both the powder-snow increment and the freeze step;
`core::FULLY_FROZEN_TICKS` (140) serves the counter's cap, the modifier's clamp and the threshold;
and `PlayerState::air` (`Entity.airSupply`, spawned full) carries the breath clock across ticks.
`step` grew a private `Resources` argument so the client's coupled food estimate stands aside when
the server's own `FoodData.tick` owns the clock — the one fact that was computed twice in the crate
(the README already called it a client estimate; the server replay always used
`tick_server_resources`, so nothing else moved).

`env_damage`: `Exposure` gained `contact: Option<ContactDamage>` — the request the cells made. It is
the cell walk's own request, so `ask` maps it to the table's row where the table names one
(`cactus`, `hot_floor`) and prices it through the same `Damage::Contact` arm where it does not
(`on_fire`, `in_fire`, `campfire`, `sweet_berry_bush`). One call answers the whole tick; no source
is asked twice. The masks speak about rows, so a request with no row is not in them — its outcome
is the state's, which is what a witness compares.

Callers wired: `plan::flight` (the plan side of the deviation stream — `Track::settled_start` and
`write_script`, whose `state_bits` the deviation tool compares field by field with the recording),
`mind::pool` (four sites), `pathtracing_native::resident` (two). `plan`'s `defect`, `certify`,
`word_store`, `store`, `source` and `kit` keep `try_tick`: a plan's damage accounting is its own
decision, and wiring it there would move every track's T.

## 2. The gate

`engine/law/tests/server_tick_witness.rs`, 7 passed, on the frozen gate's own rig (stone pad, the
case's block swapped in under a body that stays put, `natural_health_regeneration false`):

| case | measured |
|---|---|
| a bot standing in lava | 4.0 lands on ticks 0, 10, 20, 30, 40; health 20 → 0; every debit exactly 4.0 |
| a bot on magma (`magma-standing`, 1.9a) | accepted on 0, 10, 20, 30; health 16 after 32 ticks; exhaustion 0.4 |
| a careful bot on magma (`magma-sneaking`, 1.9a) | asked nothing, health 20, window 0 |
| a bot on plain ground (`netherrack-standing`, 1.9a) | nothing |
| a frozen body leaves powder snow | 140 → 0 by two a tick, exactly 70 ticks, no damage on the way |
| a body that stays in powder snow | counter held 140; the 1.0 lands on world ticks 160 and 200; health 18 |
| breath runs out and comes back | 300 → 0 in 300 ticks, the 2.0 at the crossing (tick 319) and again 20 later; 4 a tick back to 300 in air |

## 3. Rows run

`cargo test -p law`: **32 suites, 0 failed** — `--lib` 94 (+1 ignored), `jar` 52, `replay` 31
(+5 ignored live fixtures), `provenance` 3, `clock_wheel_witness` 7, `env_damage_witness` 2,
`certificate_witness` 10, and the new 7. The whole 26.2 law is byte-identical where it was
witnessed: no `#[allow]`, no tolerance, no test changed except two `Exposure` literals in
`env_damage_witness.rs` gaining `contact: None`, which changes no row's verdict.

`cargo test -p mind` 20/20, `-p pathtracing_native` 12 + 2, `plan`: `generalize` 5/5,
`hard_track` 5/5, `far_field` 3/3, `kit_field_edges` 4/4, `face_touch` (in `deviation`) green,
`kit_unfold` 6/7, `deviation` 32/33.

## 4. What I refused, and the gaps the integrator must judge

**The gate's own wording, on magma.** The job's gate says "a bot on magma takes nothing". That is
the *defect's* sentence, and implementing it as a post-condition would contradict the frozen gate
`oracles/1.9a-contact-damage-witness/gate.md` (`magma-standing`: one `hot_floor` request of raw
`1.0F` per tick, accepted on relative ticks 0, 10, 20, 30, end health 16) and the witness row
`env_damage_witness::the_window_makes_a_per_tick_source_a_rate` (health 16 after 32 hot-floor
ticks). I implemented the frozen gate: **magma hurts at the window's rate; the case that takes
nothing is the careful one (`sneak`), which is 1.9a's `magma-sneaking` control**, and both are in
the witness. If the intent really was a magma exemption, it is a special case and a rule no jar
supports, so it is refused rather than patched.

**One stated rule now has a caller; the crashing half is untouched.** `server_freeze_step`'s third
return (the freeze damage request) is now the *duplicate*: the condition it computes and
`env_damage`'s `freeze` row (`every: 40`) are the same gate, and the row is the one the driver
fires. Deleting the third return would move `movement_wired.tsv:251/252` (the FREEZE_STEP rows), so
it is left standing, named here. Same shape for `tryAddFrost`'s speed modifier: it stays
server-driven (the map's own exactness class: recorded per tick, read as input, never simulated),
so `server_freeze_step`'s second return is still read by tests only.

**The table's order is not the jar's site order.** `RATES` asks drown, freeze, cactus, hot_floor,
void, wall; the jar's sites run void (`Entity.baseTick`), air (same method, after it), the cell walk
(`applyEffectsFromBlocks`), freeze (end of `aiStep`), the glide's collision. A tick that exposes a
body to two of them can differ in which one the window accepts (the void's 4.0 against a drown's
2.0). The order is witnessed data (`drown-and-freeze-one-window`), so I took one `ask` per tick in
the table's order and name the difference instead of reordering rows.

**One sub-tick phase.** The chain runs after `step` returns, so all of a tick's hits land after the
movement (vanilla: the drown and the cell walk land inside it). Per-tick outcomes — what the
deviation stream compares — are exact; the corner that differs is a body that dies *within* the tick
it also moved. `tickRegeneration` likewise runs at `doTick`'s tail with `FoodData.tick` instead of
at the head of `Player.aiStep`. Both are one tick wide and named, not patched; closing them means
phases inside `step`, which the wheel lane is restructuring.

**`air` is not on the bot wire.** It is a `PlayerState` hot field but deliberately absent from
`wire!`: the frozen `bot/tests/fixtures/native-state.hex` and `recorded-state.hex` pin `bits()`
(`native::state_schema` asserts `state.bits() == bits`), and the deviation tool indexes that layout
by word number. So the engine predicts `air`, and the mod does not send it; the recorder needs a
field and the two fixtures need a re-capture before the deviation stream can compare air with the
server. `StateField::ALL` gained one bit (94 < 128, `StateReads` is a `u128`).

**`BreathEffects` has no source in the law's book.** `EffectKind` has no Water Breathing / Conduit
Power / Breath of the Nautilus row, so the driver passes the empty set and `oxygen_bonus = 0.0`
(the draw that would need the server's RNG cannot happen without Respiration). A body that carries
one is refused by `step`'s `modeled_effects` gate — *if* the snapshot sets `unmodeled_effects`; a
snapshot that sets the effect without that flag would mispredict. That is a row to add to
`effects.rs` and a wire flag, not something to guess here.

**Two `plan` tests fail at world-fixture load, not at the law.** `deviation::replay::
solve_scripts_reach_the_saved_track_finish` and `minton_gate::minton_warm_store_never_regresses_cold_across_tracks`
fail in `plan::flight::track` with `MissingChunk`, before any tick: at `7c5811ad` the committed
`engine/world/tests/fixtures/world/.../r.0.-1.mca` is a 32,768-byte stub, while the checkout carries
a 3,387,989-byte version **uncommitted** (plus two `.bak-20261114` files). Proven not mine: the
failing call loads a region, and the fixture differs between the two trees.

**One wall-clock gate fails at base too.** `kit_unfold::e2_zero_tax_flat_and_mixed_ground` measures a
debug-build median: **27.75 µs at base** (stashed tree) and 32.8–34.3 µs with the chain, against a
25 µs ceiling — and the same test's own min/max spread within a run is 17.9–102.6 µs on this loaded
machine. The behaviour it also checks is identical (`bare_T=60 kit_T=60`). A judge should run it in
release on an idle machine.

**`map/now.md` is stale by one number.** Its yardstick block must become
`law 20736 code lines, 31848 raw, 71 files; witnesses 11414 rows in 85 tables`
(`scripts/yardstick.sh --check` prints exactly that). `README.md`'s block is updated here; the map
is the integrator's.

## 5. What the map should say, when you fold this in

- `detail/engine.md`, the server-exact row: health, food, saturation, exhaustion, fall damage,
  breaking **and now ticksFrozen, air supply, the effect book and the tick's damage requests** are
  server-exact, and the engine reaches them through `law::server_tick` (`core.rs`), the one entry
  point that carries the chain. `law::try_tick` remains the movement-only tick the planner uses.
- `detail/engine.md`, the `server-driven` row: the frost *speed modifier* is still read as input;
  the frost *counter* is now predicted from `Entity.aiStep`'s own arithmetic, and the deviation
  stream can compare it (`ticks_frozen` is already a compared field).
- `architecture.md` §8, the `engine/law` row: add `env_damage` (the rate table) and `server_tick`
  (its caller) beside `basis/`, `core`, `sim`.
- `now.md`: the next caller is the planner's own damage accounting (`certify`/`NoRegen`), and the
  schedule the deleted forward version wanted is still a `calendar::Wheel` entry over this driver.

Map: unchanged, because this lane's report is folded in by the integrator

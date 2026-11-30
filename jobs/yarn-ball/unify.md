# unify: the unifications the ~20 lanes did not take

Read after `inventory.md`, `pipeline.md` and every lane report. Nothing here repeats a lane. Every
claim is cited `file:line` in the tree of this worktree (branch `vibe/untangle-yarn-duplicates`,
which carries `basis/scale.rs`); the wave-6 modules live on `w6/*` and are cited from there by
path and line, since none is merged.

The doctrine I am testing against is the owner's (`prompt.md`): **nothing is polled** — a schedule is
computed forward at the cause and carries its certificate; a per-tick check of a condition is a
missing certificate; a stored per-tick value is the same defect wearing data; the sky may be a phase
with no object at all.

---

## Answers, in the order asked

### 1. Which generators are the same generator

The five-primitive claim is **right about what it names and wrong twice**.

What holds, with the lines:

| primitive | where it really is | verdict |
|---|---|---|
| band: an amount pinned to both interval ends | `items::Stock{amount,lo,hi}`; `fluid::Amount` 0..=8; `Map::Weighted`'s clamp (`sensors.rs:65-73`); `redstone_wire_target_strength` = `.max(max.saturating_sub(1)).min(15)` (`neighbor.rs:358-370`); `scaffolding_state` = `min(neighbour+1, 7)` (`place.rs:378-395`) | real, and the most re-spelled |
| edge: the pin saturating and firing | `Clock::tick` i32 (`clock.rs:15-20`) **and** `advance_progress` f32 (`clock.rs:35-39`) — one edge, two bodies, in the file that names it | real, and already doubled |
| gate: ordered selection | `scale::calculate`'s three-phase loop (`scale.rs:56-85`); `Pivot`/`donors` (`containers.rs:95-97`); `fill_order` | real |
| tie-break: the only ULP-bearing order | `Order::JavaMap` (`scale.rs:42-47`, `98-120`) | **wrong as stated** — see below |
| one indexed read | `StateId::rules()` = `m.rules[m.state_rules[s.0] as usize]` (`cell.rs:58`, `244-247`) | **true of the table, false of the code** — see below |

**Wrong once: the tie-break is not "the only ULP-bearing order".** Two exact orders decide witness
rows without bearing a float: the cascade's `UPDATE_ORDER` / `UPDATE_SHAPE_ORDER`
(`neighbor.rs:121-138`; `:120` says in as many words that it "differs from both `Direction::ALL` and
`UPDATE_SHAPE_ORDER`") and the drain key `SchedKey = [trigger_tick, priority, sub_tick_order]`
(`ticks.rs:92-110`). Those decide *which cell changes first*, which is a write log, not a mantissa.
The property that matters is not "carries a ULP", it is "is data rather than a comparison chain" —
which is exactly why `lib.rs`'s `face_comparisons` deletion (residue.md §1) was free and why
`scale`'s scar is not.

**Wrong twice: there is a sixth primitive and the law needs it — a draw.** A memoryless event at a
rate is written four ways today: `Wait::NextInt(n)`/`NextDouble(p)` with `fires` (`growth.rs:40-47`,
`56-64`), a bare `nextInt(48) == 0` and `nextInt(100000) == 0` (`weather.rs:59-64`, `388-390`), a
bare `nextFloat() < 0.05/0.1` (`weather.rs:365-371`), and a budget of `attempts` each spending one
draw (`population.rs:114-124`). Only the first has a name. This matters because the claim's five are
all *deterministic*: they describe a world in which every per-tick value could be derived. The draw
is the one thing in the law that cannot be, and so it is the true boundary of "no ticks" (§8).

**"One indexed read" is two reads.** `rules()` indexes one table (`cell.rs:246`). `kind()`
(`cell.rs:531-580`) re-reads the *same* `StateId` by decoding property strings through
`StateId::get` → `Self::parse` (`cell.rs:241`), and 54 non-test call sites take the parsing path —
including the hot ones: `sim.rs:605`, `sim.rs:1111-1160` (`get_signal`/`get_direct_signal`, run per
neighbour of every wire in the relax), `place.rs:378-386`. So the primitive exists and the law's
settle cascade does not use it.

**Pairs that are one generator under two names:**

1. **The schedule, in two units.** `ScheduledTick{trigger_tick: i64}` + `SchedKey` (`ticks.rs:92-110`)
   is the absolute form, and `pearl::add_cooldown_end_tick(tick_count, duration) = tick_count + duration`
   with `is_on_cooldown` (`pearl.rs:44`, `83`) is already written in it. `basis::clock::Clock::cool`
   (`clock.rs:11`) is the same fact stored backwards: `left = due - now`. Both spellings are live in
   the same law — `trading.rs:147-150` stores `last_restock_game_time` and adds `RESTOCK_GAP_TICKS`
   (absolute), while `containers::fires` (`containers.rs:115-120`) stores `left` and decrements it.
2. **The settle operator.** `redstone_wire_target_strength` (`neighbor.rs:358`) and `scaffolding_state`
   (`place.rs:378`) are one monotone field over the cell graph with ±1 and a clamp (placements.md
   item 4 found this). One level up, and not yet said: the *cascade* (`NeighborQueue` + `drain_with`,
   `neighbor.rs:440-600` region) is that same generator with a queue instead of repeated sweeps and a
   class row instead of ±1. So "settle" is one generator whose operator is a row — which is what
   inventory.md's "the settle cascade is the biggest object" is asking for.
3. **The dependency set.** `footprint::Query`/`Footprint` (`footprint.rs:12-40`) is "what a
   computation read" over cells; `codec_state::state_answers` (`codec_state.rs:7-75`) is "which
   decisions a state field can flip" over fields. The map's certificate is "valid until its footprint
   changes": that is these two files, and neither names the relation (§9).
4. The edge, doubled in `clock.rs:15-20` / `35-39` (above).
5. The draw, four ways (§8).

### 2. Is the clock recursive, and what does that delete

**One phase, many readers.** `game_time` (`sim.rs:464`, `482`; incremented once at `sim.rs:2586`) is
the only absolute clock, and its readers are already many: scheduled ticks (`sim.rs:641`, `652`),
`last_ticked` (`sim.rs:1644`, `1745`, `1852`), the torch's prune (`redstone.rs:202`, `214`), the
villager's restock gap (`trading.rs:147-150`), the pearl's cooldown end (`pearl.rs:44`, `83`), the
freeze's `% 40` (`core.rs:969`) and `env_damage`'s `every` (`env_damage.rs:150`), the item's
`tick_count` (`items.rs:400`).

The proof that the sky is *not* on that list, and that the defect is structural rather than
cosmetic: `Sky::advance` (`weather.rs:128-166`) takes no tick number at all. It has `rules` and a
sampler. A thing that cannot be told what time it is cannot date anything; it can only be
incremented. That is why the level has to be stored: there is nothing to derive it from.

**The owner's example is already true in the law, and that is the finding.** The daylight detector
needs no object and no tick today: `daylight::update_signal_strength(sky_brightness, sun_angle_deg,
inverted)` (`redstone.rs:461-476`) is a pure function of (sky light, sun angle, inverted), and 140
`DAYLIGHT` rows (`projectiles_redstone.tsv`) pin it. The sensor row exists
(`sensors.rs:41-42` `Sense::Sky`, `:244-247`) with `press: None, release: None, flags: None`, and
its own doc calls itself "the table's one hole rather than a guess". So the recursion
sky → detector → (a comparator's analogue → a door) collapses at the first step: what a reader of the
detector needs is the *phase*, and the phase is `game_time mod 24000` + the weather switches. The
daylight sensor is one phase read by one reader.

**Genuinely independent counters** — the ones a phase cannot replace, each for a stated reason:

- `ticks_frozen` (`core.rs:648`, `966-969`): +1 in powder snow, −2 out of it. Path-dependent, so a
  function of history, not of elapsed time. It stays; its *reader* does not (§6).
- The air clock (`clock.rs:32`, `breath.rs`): −1 while submerged, +4 while refilling. Also
  path-dependent — but its crossings (enter water, leave water) are causes, so the trajectory
  between them is derivable from the two segment ends; only the *segments* are state.
- The food timers (`clock.rs:27-29`, `core.rs:876-879`): they step only at certain food levels.
- **The RNG** (`math::JavaRandom`): a *second global phase*, independent of `game_time`. Every
  `Wait` and every `ODDS` constant is a reader of it, and a random tick's firing tick is a function
  of the draw index — not of the world clock. This is the honest answer to "mob spawning has the
  same shape": spawning is memoryless in *time*, so the phase it shares is the RNG's, not the sky's.
- The sub-tick orders: `sub_tick_order` (`ticks.rs:97`), `(tick_count + id) % 4` (`items.rs:446`).
  Counters of *order*, not of time.

**What state would delete if a phase is derived instead of stored, and what would break:**

| state | file:line | what breaks if the derivation is wrong |
|---|---|---|
| `o_rain_level`, `o_thunder_level` | `weather.rs:103-104`, written `:160`, `:163`, read `:170-178` | nothing else holds a previous sample; a wrong `o` moves `rain_level_at(1.0)` and hence `is_raining`'s `> 0.2` (`weather.rs:183`) — the `DAYLIGHT` 140 rows and every `cauldron` fill row (`CAULDRON_INSIDE` 24) |
| `rain_level`, `thunder_level` | `weather.rs:101-102`, stepped `:162`, `:165` | `0.01f` accumulated 100× is *not* `0.01f * n`; deriving the level from a count must keep the fold or the ramp's last ULP moves |
| `Cook.progress` | `cooking.rs:73`, stepped `:95` | wave-6 `cooking.tsv`; the reset-on-new-ingredient (`cooking.rs:80-85`) is the edit that must re-derive |
| `Resident.age` | `population.rs:56`, stepped `:102` | wave-6 `population.tsv`, and the arena order the witness compares |
| `ItemBody.age` | `items.rs:397`, stepped `:471-473` | `ITEM_COUNTDOWN` 5; and `merge_survivor_state`'s `min(age)` (`items.rs:570`) becomes a `max(born_at)` — a sign flip |
| `ItemBody.pickup_delay` | `items.rs:398`, stepped `:427-429` | `pickup_box_and_delay_match_26_2_jar_witness` (in-file), `can_pickup` `:743` |
| `HurtCooldown.remaining_ticks` | `core.rs:825-832`, stepped `core.rs:930` | `core.rs:1070-1078` (three in-file rows assert the counter itself) and `effects.rs:431-432`, a *test* that hand-steps the counter to make an assertion — the stored form leaks into the witnesses |
| hopper `left` | `containers.rs:116` | wave-6 `containers.tsv`; `receiver_rate`'s `receiver_ticked >= giver_ticked` (`containers.rs:126-129`) is a tick-order tie-break that only exists because two countdowns are compared |
| `Sky.rain_time`/`thunder_time`/`clear_weather_time` | `weather.rs:96-98` | a deadline is fine; what breaks is the *draw order*: two samples per phase transition, at the cause (`weather.rs:146-156`) |

Nothing here needs a tick between causes, except the witness (`sim::step_tick`, `sim.rs:2585-2638`),
which *is* the server check and stays.

### 3. What is held that should be computed, and what is computed twice

**(a) A stored field that is a pure function of other state**

| field | it is a function of | file:line |
|---|---|---|
| `Sky.o_rain_level`, `o_thunder_level` | the level one tick ago — i.e. of the switch and the elapsed count | `weather.rs:103-104` |
| `Sky.rain_level`, `thunder_level` | ticks since the toggle, folded through `+0.01f, clamp` | `weather.rs:101-102` |
| `ItemBody.age` | `tick_count` + a constant, except at the `INFINITE_LIFETIME_AGE` sentinel | `items.rs:397` vs `:400`; both stepped in the same function (`:426`, `:471-473`) |
| `ItemBody.pickup_delay` | `spawned_at + delay − now` | `items.rs:398`, `:427-429` |
| `Cook.progress` | `now − cook_start` | `cooking.rs:73` |
| `Resident.age` | `now − born_at` | `population.rs:56` |
| `server_freeze_step`'s `frost` | `−0.05 · frozen/140` — a quotient of the counter | `core.rs:968` |
| `HurtCooldown.remaining_ticks` | `invulnerable_until − now`, read at two thresholds | `core.rs:826-829`, `codec_state.rs:66` |
| the plate/tripwire index | which cells are plates — already in the cell | `sim.rs:503-504`, maintained `:607-616` |

**(b) A value computed more than once from the same inputs**

- `population::total(field)` (`population.rs:79`) is recomputed every tick (`:113`) over the whole
  field, while `keep` (`:98-111`) *is* the same count one line earlier. The module doc
  (`:13-14`) argues the total must be derived "so it cannot drift from the field" and then pays an
  O(cells) scan per tick for a number it already holds.
- The freeze's period is spelled twice: `tick_count % 40 == 0` in `core.rs:969` and `every: 40` in
  `env_damage.rs:121`, applied at `:150`.
- The ceiling 140 is spelled four times in three files, in two idioms: `.min(140)` (`core.rs:648`),
  `frozen.min(140)` and `>= 140` (`core.rs:968-969`), and `ticks_frozen + 1 < 140`
  (`codec_state.rs:64`).
- `HurtCooldown.remaining_ticks` is stepped at `core.rs:930` and stepped *again* in a witness
  (`effects.rs:431-432`).
- The hopper's `left` and the villager's restock are one predicate, two computations (§1 pair 1).
- `get_signal` (`sim.rs:1111-1142`) and `get_direct_signal` (`sim.rs:1144-1160`) decode the same
  four sensor cells twice per query (signal.md's leftover, confirmed at these lines).

**(c) A tick loop that exists only because a value is stored per tick**

1. `Sky::advance` (`weather.rs:128-166`): 39 lines and two draws whose only job is to decrement three
   numbers and re-derive two it could read.
2. `Cook::tick` (`cooking.rs:90-96`): steps a counter to answer one comparison per tick.
3. `population::relax`'s timer pass (`population.rs:96-111`): ages every resident to expire a few.
4. `containers::fires` (`containers.rs:115-120`): `COOLDOWN.cool` then a threshold read.
5. The nine `COOLDOWN.cool` call sites (`boat.rs:160`, `core.rs:97`, `:101`, `:155`, `:930`,
   `effects.rs:168`, `portal.rs:290`, `projectiles.rs:273`, `containers.rs:116`) plus the hand-rolled
   ones (`items.rs:335`, `:427-429`, `:471-473`, `core.rs:876-879`) — the same defect twelve times.
6. `check_world_hooks` (`sim.rs:2547-2572`): the only per-tick scan of the *world* left, over an
   index it maintains itself (`:503-504`, `:607-616`).
7. `env_damage::ask`'s `tick % every` (`env_damage.rs:150`) and the `Exposure.tick` field
   (`:136-137`) that exists only to feed it.
8. `items::tick`'s three modulo polls (`items.rs:446`, `:470`; period constants `:380-381`, `:386`).

---

## The ranked merge list

Ranked by how much representation the merge deletes, not by lines. Each item: the behaviour in one
sentence; the sites it unifies; what it deletes; the rows that judge it; the certificate it
introduces (what invalidates it, so what an edit must do); the risk. "Not measured" means I did not
count it.

### 1. A countdown is a deadline read backwards — one schedule, no relative clock

**Behaviour.** Something happens at a tick; a stored "how many are left" is that tick minus now, so
it exists only because a reader asks every tick whether it is over.

**Sites unified.** `basis/clock.rs:11` (`cool`), `:15-20` (`tick`), `:25-32` (the four rows) —
against the form the law already has and already uses: `pearl::add_cooldown_end_tick` +
`is_on_cooldown` (`pearl.rs:44`, `83`) and `trading::restock_allowed` (`trading.rs:147-150`). The
readers to convert: `boat.rs:160` (`hurt_time`), `core.rs:97` (`jump_trigger_time`), `core.rs:101`
(`no_jump_delay`), `core.rs:155`, `core.rs:930` (`hurt_cooldown.remaining_ticks`),
`effects.rs:168` (effect duration), `portal.rs:290` (`portal_cooldown`), `projectiles.rs:273`
(`shake_time`), `containers.rs:116` (hopper `left`), `items.rs:335`, `:427-429`, `:471-473`,
`core.rs:876-879` (the food timer, which is `clock::FOOD_*` spelled by hand), `cooking.rs:95`,
`population.rs:102`, and the sky's three (`weather.rs:133-157`).

**Deletes.** `Clock::cool` and the relative-clock shape; eleven fields (`hurt_time`,
`jump_trigger_time`, `no_jump_delay`, `remaining_ticks`, `portal_cooldown`, `shake_time`, `left`,
`food_tick_timer`, `progress`, `age` ×2, `pickup_delay`); twelve step sites; the `cool` call each of
them makes from a `*Tick` event in `sim`'s phase list. Twelve files. Not measured in lines — the
fields, not the lines, are the point.

**Rows that judge it.** `cargo test -p law --test jar` (9,119 rows) and specifically
`world_sim.tsv` `A_CASCADE` (the button/plate/torch delays, 9 rows), `mounts_breath_void.tsv`
`air` ×120 (an FNV hash of the whole air trajectory — one extra or missing step moves it),
`portal` ×72, `movement_wired.tsv` `EXHAUSTION` 4, `REGEN_GUARD` 6, and the in-file rows that assert
the counter itself (`core.rs:1070-1078`, `effects.rs:431-432`).

**Certificate.** `due = now + d`, enqueued as a `SchedKey` the tick the value is set — and the
emptiness is the certificate: between the set and the due, nobody asks. Invalidated by the edit that
set it and by nothing else: a new ingredient (`cooking.rs:80-85`), the receiver's capacity
(`containers.rs:126-129`), the body leaving powder snow (`core.rs:967`), the effect being re-applied
(`effects.rs:168`), the weather rule (`weather.rs:129-132`). An edit must re-derive the due.

**Risk.** Two kinds. (i) Two witnesses assert the *value*, not the outcome (`core.rs:1070-1078`,
`effects.rs:431-432`), so they move by construction — that is a witness-contract decision, and
`map/` decides it, not a lane. (ii) `no_jump_delay` is *both* the countdown and a this-tick marker:
`core.rs:114` sets 10, `core.rs:117` reads `== 10`, and `core.rs:101` cools it. Collapsing it to a
deadline silently loses "jumped this tick", and no row would say so — the jump rows pass either way.
Split it into the event and the deadline, or leave it.

### 2. A body entering a plate is the mover's own continuation — delete the world poll and its index

**Behaviour.** A pressure plate's field changes when a body's box enters or leaves its box, which is
an event the mover already computes; the law instead asks every plate about every body, every tick.

**Sites unified.** `sim.rs:2547-2572` (`check_world_hooks`), called from `sim.rs:2621`; its two
inputs `sim.rs:503-504` (`pressure_plate_positions`, `tripwire_positions`), maintained at
`sim.rs:607-616`; `sim.rs:2548` (`trigger_entities` allocates a `Vec` per tick), `:2550` and `:2555`
(two more `Vec`s per tick).

**Deletes.** The two set fields and their ten-line maintenance, the whole `check_world_hooks`
(26 lines), three allocations per tick, and the O(plates × bodies) cross product per tick. The
press is already a row — `sensors.rs:169-204` (`PLATE_STANDARD`, `PLATE_WEIGHTED_*`), with
`press`/`release` as its columns — so nothing replaces it.

**Rows that judge it.** `world_hooks.tsv`: `PLATE_TRACE` (`wood_press`, `wood_held_tick`,
`wood_release_tick`), `PLATE_SIGNALS`, `PLATE_WEIGHTED` 15/150 (22 rows), `BUTTON_TRACE`,
`TRIPWIRE_TRACE` 11, `TRIPWIRE_BOUNDARY` 9; and `world_sim.tsv` `A_CASCADE`, whose iron_door lands at
tick 5 and is the row a wrong plate face or a missed press moves. Wave 6's `sensors.tsv`.

**Certificate.** The plate's field changes exactly when a body's box crosses the plate's box — so the
cause is the mover's move (the `sweep` it already runs) and the invalidation set is: an edit to the
plate's cell, a shape update to the plate's geometry, or a body arriving without a move (a spawn, a
portal, a piston push, a dismount). Those three must be routed as edits or the plate never fires.

**Risk.** The third class of invalidation is the whole risk: `pushpath`'s crowd step
(`entity_contact.rs`) moves bodies without passing the sensor path today, and a body can appear
inside a plate's box from a portal (`portal.rs:290`) or a piston. Miss one and `A_CASCADE` moves from
tick 5 to "no event" — a silent green, because no row covers a body that teleports onto a plate.

### 3. The sky is a phase, not nine numbers

**Behaviour.** Rain and thunder are two toggles at known ticks; the two levels are ramps of how long
ago the last toggle happened, so storing them stores what the phase already says.

**Sites unified.** `weather.rs:93-105` (the nine fields), `:128-166` (`advance`), `:160-165` (the
`o_*` copies), `:170-178` (the two lerps), `:182-190` (`is_raining`/`is_thundering` read the derived
level), `:305-352` (`precipitation_at`/`effect_at` read it again). The readers are the precipitation
predicate and, through it, `cauldron_fills` (`:365-371`), the snow row (`:333-350`), `ice_melts`
(`:357`), `lightning_strikes` (`:388`).

**Deletes.** `o_rain_level`, `o_thunder_level` (a previous sample of a derived value — the purest
stored-derived field in the law), `rain_level`, `thunder_level` (a fold of the elapsed count), and
the whole 39-line `advance` loop with its two inline draws. What remains per channel is one deadline
plus one parity, which is two `SchedKey` entries in a store the law already drains (`ticks.rs:272`).
Four of nine fields, one loop, one file.

**Rows that judge it.** Wave-6 `weather.tsv`; `weather.rs:430-451` (`the_clock_toggles_on_the_tick_a_timer_reaches_zero`
— it asserts the *sampler's bounds*, so it pins the draw order) and `:453-462`
(`a_skyless_dimension_never_advances`); `projectiles_redstone.tsv` `DAYLIGHT` 140 (the level the ramp
feeds); `cauldron_redstone.tsv` `CAULDRON_INSIDE` 24, `CAULDRON_HEIGHT` 7.

**Certificate.** The next toggle is a cause at `now + sample(...)`, sampled at the toggle — same
draw, same order, at the event instead of in the poll. Invalidated only by `SkyRules`
(`weather.rs:70-83`: `can_have_weather`, `advance_weather`) and by a dimension change. The level needs
no certificate at all, because it is read at the crossing and never stored.

**Risk.** `0.01f` accumulated is not `0.01f * n`: after 100 steps the f32 sum clamps at 1.0, but at
n = 37 it is not `0.37f`. Deriving `rain_level` from a count must fold the same addition, i.e. store
the count and fold — not multiply. Get this wrong and the `is_raining` threshold (`:183`, `> 0.2` on
`rain_level_at(1.0f32)`, which reads the level *one tick ahead*) flips two ticks early; the
`DAYLIGHT` rows and every cauldron fill then move.

### 4. A resident expires at a tick, and the population is its own length

**Behaviour.** A resident dies `lifetime` after it was last refreshed, and the region's count is the
number of residents.

**Sites unified.** `population.rs:56` (`age`), `:96-111` (the timer pass that exists to increment and
expire), `:79` + `:113` (`total(field)` recomputed), `:121` (`age: 0` on spawn).

**Deletes.** The `age` field, the timer pass (~16 lines), and the `total(field)` scan — because
`keep` (`population.rs:98-111`) is already the count of residents, so the tick pays O(cells) for a
number it holds. One of the two must go; the doc at `:13-14` argues for the derived one, which means
the `keep` scan is the one to keep and the `total` is to delete.

**Rows that judge it.** Wave-6 `population.tsv` + `population_witness.rs`. **No jar table exists**
(the module says so at `:30-37`), so this fold is witnessed only by its own in-file test — the
weakest judge on this list, and the reason it ranks below the sky despite deleting more.

**Certificate.** `born_at + lifetime`, enqueued at spawn; invalidated by a refresh (any rule that
resets the age — the same edit that resets `age` today), by a merge, or by a `lifetime` change. A
`persistent` resident (`:57`) schedules nothing, and that emptiness is its certificate.

**Risk.** The arena is compacted in place (`keep`), so the *order* of residents is part of what the
witness sees; an event-ordered despawn must reproduce it. And the "no expiry" case (`persistent`, or
a lifetime longer than the run) is the fixed point the module doc claims (`:24-28`) — it must remain
observable as "nothing scheduled", not as "a schedule that never fires".

### 5. An item's age and its tick count are one counter, and a period is not a poll

**Behaviour.** An item's age, pickup delay and tick count all advance by one per tick, and two of the
rules that read them are "every nth tick".

**Sites unified.** `items.rs:397` (`age`), `:400` (`tick_count`), `:426` and `:471-473` (both
stepped in the same function), `:446` (`(tick_count + id) % 4`), `:470` (`tick_count % interval`),
`:474` (`age >= LIFETIME`), `:552` (`age < LIFETIME`), `:743` (`pickup_delay == 0`), constants
`:377-381`, `:386`.

**Deletes.** `age` — a pure function of `tick_count` except at the `INFINITE_LIFETIME_AGE` sentinel
(`:378`), where it is an offset instead of a second field; `pickup_delay` as a countdown; and the two
modulo conditions as *polls* (the periods stay as data, the "which tick" becomes a computed next
tick). Three fields → one counter and two deadlines.

**Rows that judge it.** `world_items_vehicles.tsv`: `ITEM_COUNTDOWN` 5, `ITEM_EAT_FOOD` 5,
`ITEM_CAN_CONSUME` 12, `ITEM_CONSUME_TICKS` 7; the in-file
`pickup_box_and_delay_match_26_2_jar_witness`; `movement_wired.tsv` for the drop path.

**Certificate.** `spawned_at + 6000` and `spawned_at + pickup_delay`; the merge cadence's next tick is
`ceil_to(interval, now)`. Invalidated by `merge_survivor_state` (`items.rs:570`, which writes
`min(age)`) — that is the edit that must re-derive, and it is the only one.

**Risk.** `merge_survivor_state`'s `min(age)` becomes `max(born_at)`: a sign flip in a rule whose row
(`items.rs:814`) asserts the pair `(77, 40)` directly. And `tick_count` is `Entity.tickCount`, shared
with the parity `(tick_count + id) % 4` — the parity is *not* temporal, so deleting a counter must not
delete the parity's input.

### 6. One period and one ceiling: the freeze's `% 40` and the four `140`s

**Behaviour.** A per-tick source damages at a rate, and a fully-frozen body takes its hit on the
fortieth tick.

**Sites unified.** `env_damage.rs:108-109` (`Rate.every`), `:118-126` (`RATES`; only `:121` is
non-zero), `:136-137` (`Exposure.tick`, read only at `:150`), `:150` (the modulo); `core.rs:966-969`
(`server_freeze_step`: `% 40` *and* `>= 140`), `core.rs:648` (`.min(140)`), `codec_state.rs:64`
(`ticks_frozen + 1 < 140`).

**Deletes.** `Rate.every`, the `Exposure.tick` field, and the modulo in `ask` (three of the seven
rows' columns and a field of the exposure struct); the second `% 40` in `server_freeze_step`; and
three of the four spellings of 140 — one constant, one "when does the counter next reach it".

**Rows that judge it.** `movement_wired.tsv`: `FREEZE_STEP` 24, `COLLECTOR_FREEZE` 8, `FROST_MOD` 12;
wave-6 `env_damage.tsv`.

**Certificate.** The first landing is at `ceil_to_40(the tick the counter reaches 140)`, enqueued when
the counter crosses; invalidated by the body leaving powder snow (`core.rs:967`, the counter falls by
2) or hitting the 140 cap. Note that the *rate* afterwards is the hurt window's own ten
(`core.rs:826`), not the 40: 40 is a phase, 10 is a window, and today the table carries both meanings
in one column.

**Risk.** `frozen >= 140` (`core.rs:969`) and `ticks_frozen + 1 < 140` (`codec_state.rs:64`) are the
same boundary in two idioms; `codec_state`'s word for the field is what tells a plan whether the
field can flip a decision (`player.rs:303` lists it in the reads), so deleting a spelling must not
delete the codec's answer.

### 7. One read of a state, not two

**Behaviour.** A cell's state answers both "which class am I" and "what are my facts"; the law parses
property strings for the first and indexes a table for the second, over the same `StateId`.

**Sites unified.** `cell.rs:58` (`state_rules`), `:244-247` (`rules()`, one index), `:531-580`
(`kind()`, a string decode), `:241` (`StateId::parse`, a linear string search per property); the 54
non-test `.kind()` sites, of which the load-bearing ones are `sim.rs:605`, `sim.rs:1111-1160`
(`get_signal`/`get_direct_signal`, run for every neighbour of every wire in the relax),
`place.rs:378-386`, `interact.rs:322`.

**Deletes.** Not `kind()` — a `class: u8` column beside `state_rules` so `kind()` becomes one index
plus a match on the class, and the property strings are read only for the class that has them. It
removes the `parse` round trip from the hot path and makes the two reads one.

**Rows that judge it.** Everything that reads a cell: all 9,119, and specifically `rays.tsv` 512,
`shapes.tsv` 1,024, `world_sim.tsv` `A_CASCADE`/`B_FLUID`/`C_PISTON`/`D_FALL`.

**Certificate.** None, and that is correct: this is the read side of the same index, not a schedule.
There is no poll to move.

**Risk.** `kind()` panics on a state missing a property (`cell.rs:97`), and `CellState` has 17
variants; the class column must be generated for every row of the table
(`engine/world/data/*/states.tsv`) or the panic moves from the parser to the table.

### 8. The sixth primitive is a draw, and a draw's phase is the RNG

**Behaviour.** A memoryless event at a rate — one draw in n, or a draw under p — fires on the draw
that names it, so its clock is the draw index and not the world tick.

**Sites unified.** `growth.rs:40-47` + `:56-64` (`Wait`, the only named form), `:307-316`
(`crop`/`crop_bound`); `weather.rs:59-64` (16 draws of `nextInt(48)`), `:63-64` + `:388-390`
(`nextInt(100000) == 0`), `:365-371` (`nextFloat() < 0.05/0.1`); `population.rs:114-124` (attempts
spending draws); `containers.rs:102-110` (`uniform_pivot`); `items.rs:642-651` (`remove_binomial`).

**Deletes.** The bare spellings: `roll == 0` (`weather.rs:389`) and `draw.next_int == 0`
(`growth.rs:61`) are one row, and `nextFloat() < p` and `draw.next_double < p` are one row. One
`Rate` in `basis` with (bound, fires-on) absorbs four files' constants into rows. Line delta: small,
possibly negative — this is a *correctness* item. Not measured.

**Rows that judge it.** Wave-6 `growth.tsv`, `weather.tsv`, `population.tsv`; `world_hooks.tsv`
`PLATE_WEIGHTED` for the counted draw.

**Certificate.** None can exist: a draw's firing tick is not a function of the world phase. The only
certificate is the RNG index, which means every "compute the crossings forward" fold must treat
`JavaRandom` as the clock it is reading, and must not promise a time it cannot know. This is the one
place where the tick is behaviour.

**Risk.** Treating `Wait` as a clock (a step and a threshold) is the error the doctrine invites:
`growth.rs:10-14` explicitly refuses it, and the refusal is right. Keep the refusal, and add the
counterpart: a `Wait` row must carry its *draw* as an argument, never draw inside itself, exactly as
`growth::Wait::fires(draw)` does today.

### 9. `footprint` and `codec_state` are one relation: what a computation depends on

**Behaviour.** A computation's answer is a function of a set of facts, and "what would change it" is
that same set — the certificate's invalidation set.

**Sites unified.** `footprint.rs:12-19` (`Query` — block, shape, fluid, hooks, loaded) and `:37-40+`
(`Footprint`); `state_reads`'s `StateField`; `codec_state.rs:7-75` (`state_answers`: for each field,
the comparisons that can flip a decision — `F::food_level > 6`, `F::hurt_cooldown > 0 / > 10`,
`F::ticks_frozen + 1 < 140`).

**Deletes.** The need for a third thing. The map's certificate is "valid until its footprint changes"
(`map/vocabulary.md`), and the law already holds that relation twice — once over the world, once over
the state. Naming them one relation deletes the certificate *object* before anyone builds it.

**Rows that judge it.** None directly; the judge is "no row moves", the same as every item here.

**Risk.** They are at different granularities and `codec_state` is lossy on purpose (`F::position`
becomes four comparisons at `codec_state.rs:23-26`, citing `world.rs:195-196`). Calling them one
relation is only sound if that lossiness belongs to the row's tolerance and not to the
representation — which is the same witness-contract question as `attributes.tsv`'s 1 ULP
(inventory.md). If it is the representation's, item 9 is false and the two stay separate.

---

## The one thing I would delete first

**The countdown** — `basis::clock::Clock::cool` and the twelve fields that are a `due` read backwards.

Not because it is the largest (the sky and the plate index are larger objects), but because it is
the representation that *makes ticks necessary*. Every remaining per-tick loop in the law is either a
countdown's step or a poll of an index; delete the countdown and the ones that survive are the ones
that can name their cause. It is also the only item whose correct form is already written, twice, in
the same tree — `pearl::add_cooldown_end_tick` (`pearl.rs:44`) and `trading::restock_allowed`
(`trading.rs:147-150`) — so the merge is not a design, it is the removal of the other spelling. And
it is the item that makes the owner's example answerable: once a value is `due − now`, the sky does
not need to be stepped, the daylight detector needs no sense, and "nothing is polled" stops being a
rule to obey and becomes a property of the representation.

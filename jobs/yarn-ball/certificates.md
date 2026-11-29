# certificates: the rows first, then the polls

Lane `w4/certs`, branch `w4/certs`, worktree `D:/path-tracing-wt/w4-certs`, from session HEAD
`9a56d9f4`. Owned: `engine/law/src/sim.rs`, `engine/law/src/core.rs`, this file, and
`engine/law/tests/certificates.rs` (new). Not touched: `world.rs`, `basis/cell.rs`,
`tests/jar.rs`, `tests/data/*.tsv`, `map/`.

The order the owner set, kept literally: **rows first, committed on a tree where nothing is
folded** (`a8837e2f`), then one certificate at a time, each with the rows still green.

| item | the poll | the certificate | core.rs lines |
|---|---|---|---|
| 6 fire | `core.rs:66-70` `fire % 20 == 0` **and** the count read twice | `fire_burn_crossings(remaining, now)`; the tick reads it at `k = 0` | 815 → 824 (+9) |
| 7 regeneration | `core.rs:955-963` `tick % 20` **and** `tick % 10` | `regen_phase(tick)` + `next_regeneration(state, world, now)` | 824 → 838 (+14) |
| 8 frost | `core.rs:964-970` `tick_count % 40` and a bare `2` | `frost_thaw_tick`, `frost_damage_crossings`, `frost_phase` names (140/2/40) | 838 → 849 (+11) |
| 2 entity phase | `sim.rs:2617-2621`, five loops, every entity every tick | **not landed** — see §4, and the hook scan inside it is rank 1 of `wavefront.md` | 2465 (unchanged) |

`engine/law/tests/certificates.rs`: 5 rows, 215 raw lines. Nothing in `tests/data/` moved,
because three of the four had no tsv row; the row had to be written, and it is a *sequence*,
not a step — the existing single-step tables (`FIRE_BASETICK`, `REGEN_GUARD`, `FREEZE_STEP`)
cannot see a cadence.

---

## 1. The rows (commit `a8837e2f`, green with every poll still in place)

| row | shape | what it pins |
|---|---|---|
| `FIRE_BURN` | 9 ignition counts x 45 ticks -> the ticks damage is asked at, and the count left | 300 burns at 1, 21, 41; 41 at 2, 22; 39 only at 20; 19 never; a negative count is the grace and is never stepped |
| `REGEN_CROSS` | 6 guard/state cases x 40 server ticks -> the ticks `(health, food, saturation)` changes at, and the triple at the end | food every 10, health+saturation every 20, and `food`'s own `Clock` healing 1/6 in between (row 1 changes at 10 for *that* reason) |
| `FROST_CROSS` | 6 cases -> the ticks the counter moves on, the thaw tick, the damage ticks, the counter at the end | held in powder snow (the inside-block collector raises it, not this step), `-2` a tick out of it, so 141 thaws at 71 and never reaches 140 |
| `PHASE_FALL` | a falling block, 6 ticks -> the ticks its carried position changes on | **every** tick, which is item 2's problem |
| `PHASE_REST` | a body on a floor, 8 ticks -> the ticks its position or velocity changes on | `[1]`: it settles on the first tick it is walked and is still after that |

Every one of them passed before a line of certificate code existed. That is the whole proof
structure: the same five assertions, unchanged, on both sides of the diff.

---

## 2. Item 6 — fire

Was, in `step`:

```rust
let fire = s.remaining_fire_ticks;                 // read 1
let burn = (fire > 0 && fire % 20 == 0 && !s.in_lava).then_some(ContactDamage::OnFire);
if fire > 0 { set_fire(s, fire - 1); }             // read 2, through the invulnerable rule
```

Now one recurrence, read twice:

```rust
pub fn fire_burn_crossings(remaining: i32, now: i32) -> impl Iterator<Item = i32>   // the schedule
fn fire_burns(remaining: i32) -> bool { fire_burn_crossings(remaining, 0).next() == Some(0) }  // k = 0
fn fire_tick(s: &mut PlayerState) { ... }
```

and in `step`:

```rust
let burn = (!s.in_lava && fire_burns(s.remaining_fire_ticks)).then_some(ContactDamage::OnFire);
fire_tick(s);
```

The row checks both halves: the observed burns, and that
`fire_burn_crossings(fire, 1).take_while(|t| *t <= 45)` **is** the observed list, for every one
of the nine counts. The schedule is the certificate, and it is the same arithmetic the tick
reads — one computation, two readings, which is the spartan rule.

**Deleted:** the `% 20` test, the second read of the count, and the `fire > 0` guard spelled
inside the tick (it is `fire_tick`'s).
**Invalidates it:** any `set_fire` — ignition at 20 × k, lava ignite (300), the extinguisher,
`base_fire_ignite_ticks`, the `-20` grace, and the effects tail at `core.rs:709`; plus the
`in_lava` term, which can make a crossing produce no damage for a tick, and death (the tick
stops). All of them already write the count, so the schedule is *re-derived from the count*:
no bookkeeping to invalidate.

## 3. Item 7 — regeneration

Was two modulo polls in one function: `tick % 20` (health, saturation) and
`tick % 10 && food < 20` (food). Now one period, one phase, one forward schedule:

```rust
const REGEN_PERIOD: i32 = 10;
pub enum RegenPhase { Food, FoodAndVitals }
pub fn regen_phase(tick: i32) -> Option<RegenPhase>          // the crossing this tick sits on
pub fn next_regeneration(s, world, now) -> Option<i32>       // the next one that changes anything
```

`next_regeneration` returns `None` for a guard (difficulty, `natural_regeneration`) or for full
bars — **the empty answer is the certificate**, which is the doctrine's own words. The row
drives 40 ticks and asserts, at every tick, that a tick the schedule names is a tick the triple
changes: a certificate may under-promise an event, never invent one.

**Deleted:** the two modulos, and the duplicated `< 20` test (`food` was tested at both phases).
**Invalidates it:** difficulty, `natural_regeneration`, and any food/saturation/health edit.
The last one needs no wiring: `next_regeneration` reads the state, so `drain`'s or a hurt's
edit re-derives the schedule on the next read. That is why the certificate is a function of
state and not a stored deadline.

## 4. Item 8 — frost

`server_freeze_step` is a *single-step* function with 24 `FREEZE_STEP` rows calling it at an
arbitrary `tick_count`, so its arithmetic may not change. What was missing was the forward form,
and the two magic numbers:

```rust
pub const FROST_THRESHOLD: i32 = 140;  pub const FROST_THAW_RATE: i32 = 2;  pub const FROST_DAMAGE_PERIOD: i32 = 40;
pub fn frost_thaw_tick(frozen, now) -> i32          // now + ceil(frozen / 2) - 1
pub fn frost_damage_crossings(now) -> impl Iterator  // now when aligned, then every 40th tick
fn frost_damage_due(tick) -> bool                    // the same recurrence at k = 0
```

The row asserts the three forward facts against the observed run: the thaw tick
(`141 -> 71`), the damage crossings filtered by the counter's own forward path (so a body whose
counter has decayed below 140 is not damaged — that is the threshold gate, not a tick test), and
the counter at the end. The damage test inside `server_freeze_step` now asks
`frost_damage_due(tick_count)` instead of `tick_count % 40 == 0`, so 40 is named once.

**Deleted:** the literal 40, the two literals 140, and the bare `2`.
**Not deleted, and why:** the per-tick decay `(ticks_frozen - 2).max(0)` stays. It *is* the
`k = 1` evaluation of the thaw schedule, and deleting it would mean the caller must not call
`server_freeze_step` per tick — but 24 `FREEZE_STEP` rows call it exactly that way, and that file
(`tests/jar.rs`) is not mine. The hand-off for whoever owns it: those 24 rows are single-step,
so replacing the per-tick call with "schedule the thaw at `frost_thaw_tick`" is a change to the
*harness*, and the rows would keep passing because they never drive a tick.
**Invalidates it:** entering or leaving powder snow, `can_freeze` (spectator, `leather_boots`),
the counter being raised by the inside-block collector, and any edit under the feet
(`feet_non_air`).

---

## 5. Item 2 — the entity phase: measured, not landed

`sim.rs:2617-2621` runs five loops unconditionally: `tick_falling_blocks`, `tick_boats`,
`tick_pearls`, `tick_living_and_crowd_push`, `check_world_hooks`. Phases 1-2 are certificates
already (`ticks::LevelTicks`, keyed `(trigger_tick, priority, sub_tick_order)`); an entity has no
such key.

Two rows decide whether the loops can go, and they were written first:

- **`PHASE_FALL`**: a falling block's carried position changes on **every** tick it is walked.
  `world_sim.tsv`'s 22 `D_FALL` rows observe position, velocity and `time` every tick, so a
  falling entity's next crossing *is* the next tick. Draining it from a cause queue is
  therefore the same work with more machinery — an entity in flight is the degenerate schedule.
- **`PHASE_REST`**: a body on a floor settles on its **first** tick and changes nothing on any
  tick after it (`[1]`, then nothing). So a certificate *does* exist for a body at rest, and it
  is worth having — but its crossing is not a tick, it is an **edit**: the block under it, or a
  push from a neighbour. Nothing in `sim.rs` knows when a body's footprint was edited; that is
  `footprint`/`WorldDelta::invalidates` (`sim.rs:128`), and it is wired to the *player's* sweep,
  not to each body's.

What that means, concretely:

- A per-entity deadline needs somewhere to live. The only carrier is a field on
  `SimLivingEntity`/`FallingEntity`/`SimBoat`/`SimPearl` — `sim.rs` types, but the *state* story
  is `state.rs` + `StateField::ALL` + `LAW_HASH` + the codec (`unify.md` §10 calls that same
  trade for `was_eye_in_water`: "a schema version bump, not a refactor"). Not this lane's.
- Without it, every entity is due every tick, and the five loops are the honest drain of a
  five-entry queue. Deleting them means either moving `D_FALL` (22 rows) and `E_BOAT_CROWD`
  (8 rows), or writing a queue that fires every tick for every entity — machinery that changes
  no behaviour.
- I attempted the smallest version first — skip a body whose `position` and `velocity` did not
  change (a "resting skip") — and `PHASE_REST` killed it: the body's state changes on the tick
  it enters rest, so a skip keyed on "unchanged since last tick" drops that tick. Second
  attempt (skip only when `on_ground && velocity == 0` for two consecutive ticks) has the same
  hole plus the push invalidation. **Reverted, nothing landed** — the two rows are the report.

### The hook scan, which `wavefront.md` ranks first

`check_world_hooks` (`sim.rs:2547`) is the one part of item 2 that is a *poll of state* rather
than a schedule of bodies: while any living body exists it walks **both** `BTreeSet`s (every
pressure plate, every tripwire in the world) and, per wire, every body. Work per tick is
proportional to the world, not to the edit, and it is the term that decides a batch of bots.

It converts to a dirty set fed by the write path, and I did not take it, because the two traps
below each need a row this session did not have room to write and verify:

1. **A body that leaves must clear its plate.** The dirty set cannot be "hooks near bodies that
   moved *now*": a plate whose body walked away is 2+ cells away and would never be visited, so
   it would stay powered. The set must include each body's *previous* box (one tick of history,
   per body) — or the plate must carry a "was occupied" bit, which is state.
2. **The plate's filter box is not necessarily inside its own cell.** `compute_signal_strength`
   filters the body list against its own box; if that box is grown (the weighted-plate path), a
   body one cell away can count. Probing a body's own cell range is then wrong by a cell, so the
   probe range must be the body box grown by one cell in each axis (27 cells per body, still
   O(bodies)).
3. **The witness does not exist yet**: `world_sim.tsv` names no plate and no tripwire (measured:
   `grep -ci plate world_sim.tsv` = 0), so `check_world_hooks` has **no** multi-tick row. The row
   to write first is a plate and a tripwire line stepped through `step_tick` with a body walking
   on and off — the leaving case is exactly what trap 1 breaks.

## 6. What a later lane should take, in order

1. **The hook scan as a dirty set** (`wavefront.md` rank 1; `sim.rs:2547`), with the three
   traps above and the plate/tripwire `step_tick` row written first.
2. **The per-entity deadline** (item 2 proper): a field on the four entity types, one schema
   bump, and `PHASE_REST`'s edit-invalidation wired from `footprint`. Then the five loops become
   one drain.
3. **The frost harness** (§4): call `server_freeze_step` only at `frost_thaw_tick` and
   `frost_damage_crossings`, so the last per-tick decay in `core.rs` goes. `FREEZE_STEP`'s 24
   rows are single-step and would still pass.
4. **`remaining_fire_ticks`'s second clock** (`unify.md` §1: "the schedule, in two units"): the
   count is a deadline *and* a phase. One field could carry both (`due`, with the phase = how far
   the count is from the next multiple of 20), which would delete `fire_burns`'s `k = 0` read
   entirely — but that is the same schema bump as item 2.

## 7. Rows run

Every commit: `--lib` **101 passed**, `--test jar` **21 passed (9,119 rows)**, `--test replay`
**31 passed, 5 ignored**, `--test certificates` **5 passed**, all with
`CARGO_TARGET_DIR=D:/path-tracing-target/w4-certs`. The rows-first commit (`a8837e2f`) was run
on a tree where all four behaviours were still polled; the fire+regeneration commit
(`d6f1d176`) and the frost commit after it were run on theirs. Nothing pushed.

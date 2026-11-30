# w12/mob-cadence — a mob's cadences have a caller

**Goal (one line):** place a mob's cadences on `certificate::Wheel`, so a world drives a mob by its
own turns and a mob at rest is not asked anything between them; judged by the world's own
`consulted()` / `looked()` / `wakes()`, the way `world_calendar.rs` judges a cell.

Branch `w12/mob-cadence` from `6635be7a`. Files, net:

| file | net |
|---|---|
| `engine/law/src/mob.rs` | +473 / −1 |
| `engine/law/src/certificate.rs` | +18 / −2 |
| `engine/law/tests/mob_calendar.rs` (new) | +395 |
| `scripts/witnesses.floor` | untouched: no row was added, so the floor does not move |

Net **+883** lines, of which 290 are the law and 395 the new witness file (the yardstick's own
split: code 20856 → 21145, test 19490 → 19782).

Yardstick, measured on this branch:

```
law 40927 lines with the tests (21145 code, 19782 test), 111 files; judged 3546 of 25054 (14.2%); witnesses 11683 rows in 91 tables, floor 11683, 67 count-protected
```

Against the base (`40346` lines, `3499 of 24765`, `14.1%`): +581 lines with the tests, +47 judged
lines, the witness rows unchanged at 11,683 in 91 tables.

## The finding this lane is actually worth: a cadence is not a period

The prompt names four cadences — the wander interval `reduced(interval)`, the hunt's `reduced(10)`,
its twenty-tick re-check, the jump delay. Read against the jar, **only the AI's parity is a period**
and the other four are not, and making them periods would change behaviour:

- `RandomStrollGoal.canUse` draws `nextInt(reducedTickDelay(interval))` on **every AI turn** and
  starts a walk on a zero. The wait is geometric, not fixed. `reduced(120)` is 60 because the AI runs
  every second tick, and 60 AI turns is 120 ticks — so an entry with `interval` as its period would
  reproduce the **mean** of a geometric draw. `certificate.rs` opens by saying there is no expected
  value anywhere in it; a mean with a period's name is worse than no entry.
- Same for `NearestAttackableTargetGoal`'s `reduced(10)`: a draw a turn, not a turn every five.
- The twenty-tick re-check is checked **after** the draw (`MeleeAttackGoal.canUse` draws, then
  `gameTime - lastCanUseCheck < 20`), so it refuses a look *inside* a turn. It never defers a turn.
- The ten-tick `noJumpDelay` is read by `jump_gate`, which runs on every tick the body runs anyway.

So what is honestly a period, and what this lane places, is the **turn**:

| cadence | period | source |
|---|---|---|
| `Cadence::Move` | 1 tick | the body has somewhere to be: a route, an input, no ground, or a horizontal velocity the box can still feel |
| `Cadence::Ai` | 2 ticks | `ai_turn(tickCount, id)` — `(tickCount + id) % 2 == 0`, plus the body's first tick |

`mob::ai_turn` is now the one expression: `Mob::tick` asks it and `mob::next_turn` asks it, so the
schedule and the tick cannot disagree about which mob runs when. The four numbers are still read, and
they are read *where they act*: `Cadences` (from `Row::cadences()`) carries the parity, the two draw
bounds and the two holds; the entry's evidence names the tsv row of the gate the turn will draw
against (`wander reduced_interval` for a wandering kind, `wander target_interval` for a hunting one);
and the turn consumes the record, which is where the bounds are enforced.

## The world holds the wheel

`mob::MobWorld<'a, W>` — `mobs`, the recorded `Draws` per mob, the posed bodies, one
`Wheel<MobCause, Facts>` and one handle per mob. `step_tick`:

1. `game_time += 1`;
2. **one** column read: `calendar.due_class_into(Class::Mob, now, MAX_TICKS_PER_TICK, ..)`;
3. each due cause: carry the ticks since the mob's last turn (`Mob::idle`), then `Mob::tick`;
4. re-derive the mob's next turn under the same handle (`renew`) — one slot for the life of the mob.

An entry is a crossing of one, never a gait: a walking body's turns end when its route does, and a
resting body's gait phase would have to be read per tick, which is the poll this replaces.
`Mob::idle` is `travel` specialised, not a second tick: the clip's answer is known because
`Mob::moving` says the wanted horizontal move is below the box's last bit, and the two cells the tick
reads (the ground's friction, its speed factor) are the entry's dependencies (`Dep::Cell(feet)`,
`Dep::Cell(here)`), so nothing can change them between two turns. What is left per carried tick is
the zero input vector, `getBlockSpeedFactor`'s multiply, and `after_move`'s drag — the jar's own
helpers, in the jar's order.

An edit is the caller's write and the law's wake: `MobWorld::edit(pos)` wakes every entry that named
the cell and re-derives it under its handle. Steering is the caller's other lever and it is an
**input**: `MobWorld::steer(slot, route)` re-derives the entry in place, because a body handed
somewhere to be owes the next tick and a schedule that did not hear that would carry a walking body
as though it stood still.

## What was measured

All through `MobWorld::step_tick`; no test in `mob_calendar.rs` loops over entries.

- **A cow standing in a world, 64 ticks:** `consulted() == 64` (one column a tick), `looked() ==
  fired() == 33` (tick 1 the body's, then every even tick's parity turn), `wakes() == 0`, and one
  interval draw a turn — 33 draws off a 128-draw record. A scan would be `entries × ticks = 64`; the
  world's account is 33. Before the first turn: `consulted() == looked() == 0`.
- **A zombie hunting, 60 ticks:** the turns are the parity's (31); the target goal's draw is a hit
  from the first turn, but `lastCanUseCheck` starts at 0, so the looks that pass land at
  `gameTime` 20, 40, 60 — and the blows land on those same ticks, `MeleeAttackGoal`'s twenty. The
  record is consumed exactly and not one draw beyond.
- **The schedule changes nothing:** a cow the world turns over and the same cow ticked by hand from
  the same record stand in the same state after 64 ticks — position, velocity, `y_rot`, `speed`,
  `zza`/`xxa`, `onGround`, `horizontalCollision`, `jumping`, `noJumpDelay`, the three counts, the
  route, the running goal, `wanted`, the target, the attack cooldown, `lastCanUseCheck`,
  `speedModifier`, all compared field by field.
- **The carried tick is the tick:** on stone, ice and soul sand, over residual velocities
  `{0, 1e-17, −3e-17, 5e-18}` and 1, 2, 3, 7, 32 ticks, `Mob::idle(n)` is bit-identical to `n` calls
  of `Mob::tick`. Three distinct friction/speed-factor pairs, so the ground's two numbers are
  exercised and not just stone's.
- **Refusals stay refusals:** a one-draw record over ten ticks panics with `the record ends at`; the
  cadence's bounds are enforced by `Draws::next_int`'s own range check, unchanged.
- **Evidence is checkable:** the four `data/mob.tsv` lines the seats name (16, 17, 28, 34) are read
  back through `walk::rows!` and their tags and numbers asserted, so an inserted row fails loudly
  instead of pointing a certificate at a stranger.

## Additions to `certificate.rs`, and why

1. `Class::Mob`. The class **is** the phase: `ServerLevel.tick` drains block ticks, then fluid ticks,
   then entities, so a mob's turn sorted into the gait column or the cell column would drain on the
   wrong side of the fluids — a different order, and therefore a different law. `Class::ALL` grows
   5 → 6; `COLUMNS` is derived from it and nothing asserts the count. `SimWorld::step_tick` names
   `Class::Cell` and `Class::Fluid` explicitly, so the cell path is untouched (the sim's mob column
   is simply never drained).
2. `Generator::Mob`. The registry's job is to answer "who re-derives this", and a mob's turn is
   re-derived by `mob::turn` from the mob's own `Row` and clock. `items::rest_seat` borrows
   `Generator::Gait` for the same reason and names the gap in its own comment; this lane was allowed
   to add the variant and did.
3. `Table::Mob` → `tests/data/mob.tsv`, so a seat can name the row that judged it.

## What was refused, and why

- **A wheel entry with `reduced(interval)` (or `reduced(10)`) as its period.** That is the mean of a
  geometric draw, and `certificate.rs` holds no expected values. Refused; named in the module doc
  and in `Cadences`' own doc instead.
- **Entries for the twenty-tick re-check and the ten-tick jump hold.** They refuse a gate *inside* a
  turn (the gate draws before it checks; the jump gate runs on every body tick). An entry each would
  add a look per hold and hand over a tick the parity already owes. Refused; carried in `Cadences`.
- **Skipping the held gates' ticks altogether** (making an at-rest mob free of all work). The drag is
  not a closed form — `v` multiplied `n` times is not `v · h^n` — and the two numbers that *are*
  closed are the ones this lane does not own. So the carried tick applies the jar's own arithmetic;
  the next step is a certificate for the resting box (its whole box's cells as deps, and
  `advance_cycles`' skip for the drag), which is a lane of its own.
- **Touching `sim.rs`' cell path.** Untouched: the mob column is a different class and `step_tick`
  still names `Class::Cell` then `Class::Fluid`.
- **Guessing where the jar resets `noActionTime`.** Named below instead. `#[allow]`, tolerances and
  weakened tests: none; no existing witness row, tick or test was touched.

## Two gaps, named

1. **`mob::Mob::no_action_time` never resets.** `RandomStrollGoal.canUse` short-circuits on
   `noActionTime >= 100` *before* drawing, and `mob.rs` only ever increments the field — so after a
   hundred idle ticks a cow stops strolling for good. The reset site is not in the law, and with no
   `javap` on this machine I could not read it out of `minecraft-26.2-server.jar`, so I did not
   invent one. The gate windows above stay inside 100 ticks for that reason. This is a behaviour
   defect in `mob.rs`, not in the schedule, and it wants the jar's bytecode.
2. **The carried tick's drag is a loop.** `O(gap)` multiplies per turn, not one `pow`. Exact, and
   cheaper than the same ticks would have been (no sweep, no shape walk, two block reads per turn
   instead of three per tick), but not free. The closed form is not the jar's arithmetic.

Also not mine, and present at `6635be7a`: `cargo test -p law` fails `tests/provenance.rs`
(3 tests) on `tests/data/crowd.tsv`'s first line, which is not a `# source:` line. Untouched by this
branch — `git show 6635be7a:engine/law/tests/data/crowd.tsv | head -1` is the same line.

## The gate

- a cow standing in a world wakes zero times until its wander is due: **8 of 8** tests in
  `tests/mob_calendar.rs`, with `consulted() == 64`, `looked() == fired() == 33`, `wakes() == 0` over
  64 ticks of a one-entry world;
- a zombie's hunt fires on its own ticks: looks and blows at 20, 40, 60, the record consumed exactly;
- the draws arrive as recorded inputs and a record that runs out is a refusal: `the record ends at`.

Every test binary in `law` was run (`cargo test -p law`), since `Class`, `Generator` and `Table` were
widened; no other crate names them (`grep` over `engine/`, `bot/`, `server-mod/`).

## The one thing the integrator must know before merging

`Class::Mob` moves the phase order: the calendar now has a mob column between the fluid's and the
cascade's, and `Wheel::due` (which walks `Class::ALL`) will ask it. It is empty for every world that
does not spawn a `MobWorld`, so `sim`'s tick is bit-identical — but any future code that assumes
five columns, or that `Cascade` is the fifth, must be read again.

<!-- Map: unchanged, because this lane's report is folded in by the integrator. -->

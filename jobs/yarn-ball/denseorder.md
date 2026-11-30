# denseorder: the dense order, on a second machine

Branch `w13/denseorder` from `c04d9703`. Owned: `engine/law/tests/dense.rs` (new),
`map/now.md`, `map/detail/engine.md`, `README.md`'s yardstick line, `scripts/yardstick.debt`.
No law source file is touched: the proof is a test, and the dense walk it compares against is the
world's own.

## The claim and the two orders

ES's representation.md section 7: **sparse** (certificates, the causal frontier) and **dense**
(cells in lockstep) are two evaluation orders of one event graph and must give the same bits.
`ties.rs` proved it for one machine — a dropped item at rest, certificates against `items::tick` —
and said in its own doc comment that it is "not a dense order: no lockstep over cells". This lane
adds the two machines that were missing.

**The dense walk is the world's own tick, unchanged.** `SimWorld::step_tick` drains its calendar
once per phase through `due_class_into` and runs exactly the turns it hands over; `MobWorld` does
the same for its column. Nothing in `dense.rs` evaluates a cell's or a body's rule a second time, so
the repeater line has one redstone implementation and not two, and there is no third execution path
to drift. A dense walk over cells cannot be a blind visit of every cell either: a repeater's rule is
not idempotent per tick — running it on a tick the queue did not name would flip a field early — so
the *when* comes from the wheel in both orders. The dense column runs the law on every tick; the
sparse column is a claim about every tick and runs nothing.

**Sparse is a claim, not a second world.** For the line, one certificate per flip per cell, built
from `redstone::repeater_game_delay` and the chain (each cell's write is the next cell's cause), then
placed on a `Wheel` and read off. For the bodies, the claim is what a tick with no cause writes:
nothing, but for the counters a body advances at its turns. If a claim is wrong, the test names the
tick and the field; it is not widened until it passes.

## Machine 1: a repeater line with a lever

`a_repeater_line_gives_the_same_bits_from_certificates_as_from_the_dense_walk`.

A lever at `[-1, 64, 0]` and four repeaters at `[0..3, 64, 0]` facing west (`delay=1`, so one link
is `repeater_game_delay(1)` ticks — the row's number), pulled on at tick 0 and off at the end of
tick 20.

| order | what it runs | what it costs |
|---|---|---|
| sparse | the eight crossings `2 4 6 8 22 24 26 28`, from the row and the chain; the cells read off them | 8 crossings, 0 law ticks |
| dense | `SimWorld::step_tick` 32 times, every cell's `StateId` read back after each | `consulted() = 2 × 32`, `looked() = 8`, `wakes() = 0` |

Equal on: every cell's whole canonical state at every tick (not the one field the certificate
names), the number of turns the world ran on each tick, and the eight turns in total.

## Machine 2: one world holding a bot and a mob

`a_world_holding_a_bot_and_a_mob_gives_the_same_bits_in_both_orders`.

The world holds three kinds of participant at once: the line on its own shelf, a bot
(`SimLivingEntity`, the crowd's body) standing on the floor, and a cow on the mobs' column. One
clock, in the jar's phase order (`Class::Cell < Class::Fluid < Class::Mob`, asserted): the cells'
tick, the crowd's, the mob's.

- The **bot** is a positive control first: one tick moves its vertical term to the recurrence's rest
  `(0 − gravity) · drag` and moves its position by no bit, so the claim below cannot pass in a world
  that never ticked the body. From the warm-up's end, all 18 fields it exports are compared to the
  claim at every tick.
- The **cow** is spawned with a record of misses, so it stands; its schedule is the row's parity
  (`mob::ai_turn`), and every field but three is compared to the claim at every tick, with the three
  counters and the draw count compared to the ticks they should have reached.
- The **edits** are the same at the same ticks: the lever pull reaches the sim at tick 4, and at tick
  20 the mobile world is woken at the cell under the cow (`MobWorld::edit`) — one wake, one
  re-derivation, and no field moves, which is the half of an edit that world owns.

Equal on: every cell's state, both bodies' every field, the turns each world ran per tick, and the
wheels' own accounts (`looked`, `fired`, `consulted`, `wakes`).

## What the comparison caught while it was being built

Three disagreements, all named by tick and field, all fixed at the driver and not in the law:

1. **`tick 21, cell 0`** — certificate powered, dense unpowered. An edit's tick is the world's
   `game_time` when it lands, not the tick about to run: applying "the edit at tick 20" before
   stepping tick 20 puts it at 19 and moves the whole chain one tick early. The driver's off-by-one.
2. **`tick 2, cell 0`** with `on_ground` — a body dropped with zero velocity is **not grounded** on
   its first tick: `basis::body::settle` answers `below()` from the *clip*, and a body with no
   downward move to clip has not been carried by the floor yet. It grounds on the second tick. The
   law is right and the test's control was wrong; the control is now the velocity, and the comment
   says why.
3. **`tick 5: cow.tickCount` 4 against 5** — a mob's `tickCount`, `gameTime` and `noActionTime` are
   the **last turn's** count, not the wall clock: the carried ticks are run at the turn that owes
   them (`Mob::idle` inside `run_turn`), so between turns the body's clock reads behind the world's.
   This is the sparse order's own semantics and the claim now states it.

## The teeth

Each mutation was applied, run, and reverted; each names the first tick and the field.

| mutation | where it fails |
|---|---|
| the link's delay one tick long | the certificate's tick list |
| a crossing applied one tick late (`at < t`) | `tick 2, cell 0` (line), `tick 6, cell 0` (world) |
| the third link's field flipped | `tick 6, cell 2` (line), `tick 10, cell 2` (world) |
| the line's edit one tick late | the certificate's tick list `[7, 9, 11, 13]` |
| the cow's parity read with the wrong id | `tick 5: cow.tickCount is the last turn's count (5)` |
| the bot arriving with a horizontal velocity | `tick 5: bot.position.x moved on a tick no cause named` |
| the cow's draw record shortened | the law's own refusal: `the record ends at 12` |

## Measured

| what | number |
|---|---|
| `cargo test -p law --test dense` | 2 passed, 0 failed (0.1 s) |
| `cargo test --no-fail-fast -p law` | 43 binaries, 375 passed, 0 failed, 8 ignored — every binary, not `--lib` |
| yardstick | `law 44942 lines with the tests (23081 code, 21861 test), 125 files; judged 3778 of 26990 (14.0%); witnesses 12200 rows in 98 tables, floor 12200, 64 count-protected` |
| the row the line costs | 8 crossings, `consulted() = 2 × ticks`, `looked() = fired() = turns`, `wakes() = 0` |
| the world with both bodies | the same two columns plus one mob column a tick; one wake for one edit |

No table is added, so `scripts/witnesses.floor`, `provenance.rs`'s census and the witness rows are
untouched: **12200 rows in 98 tables** before and after, floor unmoved.

## Refused, and why

- **A jump driver for `MobWorld`** (a clock setter, `advance_to`, or a `step` that visits only due
  ticks). It would be the sparse order as a *second driver* over the same wheel, and the first thing
  a reviewer would ask is which of the two is the law. The sparse side is a claim about bits; it
  drives nothing. Named as the next step below, not written.
- **The one-world mob column in `sim.rs`.** now.md item 0 asks for one calendar carrying the cell,
  the fluid and the mob column; that is another lane's item (`w13/oneworld`), and building it here
  would collide with it. The composite in `dense.rs` shares a base world and a clock, **not a
  wheel**: an edit lands in one world or the other, and the test says so instead of implying a union
  it does not have.
- **A zombie hunting the bot.** A cow's row takes no foe, so the posed body would never be read and
  the line would be decoration; the zombie *would* be read, and its turns would move
  `lastCanUseCheck` and the attack cooldown, which a claim would then have to predict tick by tick.
  Named, not posed.
- **A crowd.** Two bodies inside each other's push make `pushEntities` write every tick from a draw;
  a certificate there breaks every tick and the dense order is the right one. That is the regime the
  dense path exists for, and no equality is claimed for it.
- **Any tolerance.** Every comparison is on bits (`f64::to_bits`, `f32::to_bits`) or on a canonical
  `StateId`; there is no epsilon anywhere in the file, and no `#[allow]`.

## What this proves, and what it does not

Proves: a redstone line and a world holding a bot and a mob give identical bits in both orders, every
tick, on every field, with the same starting bits and the same edits — the dense order being the
world's own `step_tick` reading `due_class_into`, and the sparse order a certificate made from the
rows.

Does not prove: that the sparse order is *cheaper* (it is, by construction — 8 crossings against 64
column reads — and no timing was taken, because a timing without a floor is a number, not evidence);
a moving body, whose certificate is `plan`'s `Word`; a crowd; or a single calendar over cell, fluid
and mob.

## Next

1. `w13/oneworld` lands the mob column beside the cell's and the fluid's; then `dense.rs`'s second
   test becomes one world and one wheel instead of a composite, and an edit at a cell the mob stands
   on moves both.
2. A zombie hunting the bot: the claim becomes the hunt's clock — `lastCanUseCheck` at 20, 40, 60 and
   the attack cooldown's countdown per turn — which is the first place a sparse claim must predict a
   *decision* and not only a stasis.
3. The jumped driver, once one world holds both: `SimWorld` already exposes `game_time`, so a sparse
   driver is a clock and a drain; the claim then becomes a run, compared tick for tick against the
   stepped one. It needs `w13/oneworld` first, or a `MobWorld` clock setter that is a driver and not
   a path.
4. The crowd: two bots inside each other's push, where the certificate must be *refused* — the test
   that shows the density number choosing the order, which is the thing ES actually asks for.

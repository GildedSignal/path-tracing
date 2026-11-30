# w13/oneworld — one world holds a bot and a cow

**Goal, one line.** One world holds both a bot and a mob: `sim.rs` names no mob today — `MobWorld`
holds its own `Wheel` and drains `Class::Mob` while a bot's world drains the cell's and the fluid's —
so make one calendar hold all three columns, with the mob column empty for a world that spawns none
and every existing tick bit-identical; judged through the world's own `consulted()` / `looked()` /
`wakes()`, never a loop over entries in a test.

Branch `w13/oneworld` from `c04d9703`. Worktree `D:/path-tracing-wt/oneworld`.

## What changed, per file (net lines)

| file | net | what |
|---|---|---|
| `engine/law/src/certificate.rs` | +47 / −0 | `Certificate::widen` (a claim in a wider alphabet) and `Wheel::holds` (does this column hold a turn) |
| `engine/law/src/sim.rs` | +320 / −37 | `Turn` / `TurnFacts` / `turn_entry`; `SimWorld.calendar: Wheel<Turn, TurnFacts>`; the mobs, their draws, the posed bodies, one handle each, the carried-gap ticks, `MobTurnLog`; `spawn` / `pose` / `mob` / `mobs` / `steer` / `draws_taken` / `mob_handle` / `mob_log`; `mob_ticks_ran` on `WorldTick`; the mob column read in the entity phase |
| `engine/law/src/mob.rs` | +8 / −201 | `MobWorld`, `MobTick` and the `Wheel` imports deleted; the module doc points at the world |
| `engine/law/tests/mob_calendar.rs` | +35 / −30 | re-pointed from `MobWorld` to `SimWorld`; **every claim and every turn count kept**; `consulted()` 1×→3× a tick |
| `engine/law/tests/one_world.rs` | **new, 312** | the gate: a cow beside a walking bot |
| `map/now.md` | +5 / −5 lines | the two claims that named two worlds, and the yardstick line |
| `README.md` | 1 line | the yardstick line |
| **total (engine)** | **+412 / −257** | **+160 net source lines, +312 test lines** |

No witness row moved: `scripts/witnesses.floor` is untouched (12,200 rows in 98 tables — no table was
added, so the floor does not move) and `tests/provenance.rs`'s census (`99` tables, `(37, 2, 60)`,
`105` sources) is untouched for the same reason.

Yardstick, `bash scripts/yardstick.sh` on this branch:

```
law 44875 lines with the tests (23142 code, 21733 test), 125 files; judged 3818 of 27051 (14.1%); witnesses 12200 rows in 98 tables, floor 12200, 64 count-protected
```

Against the base (`44609` lines, `23081` code, `21528` test, `124` files, `judged 3778 of 26990`,
`14.0%`): **+270 lines with the tests (+65 code, +205 test), +1 file, +40 judged lines**, rows
unchanged. The judged fraction rose `14.0% → 14.1%`: the new code is largely a function a
table-reading test names (`turn_entry`, `spawn`, `step_tick`).

## The mechanism

One cause type, one wheel, three columns.

```rust
pub enum Turn      { Cell(CellCause), Mob(mob::MobCause) }   // impl Kind
pub enum TurnFacts { Cell(CellTurn),  Mob(mob::Facts) }
pub fn turn_entry(facts: &TurnFacts) -> Certificate<Turn, TurnFacts>   // the one re-deriver
```

`cell_calendar` and `mob::turn` are **unchanged**: each still builds its own entry in its own
alphabet. `Certificate::widen` is the join — a claim's seat, deps, horizon and form carried into the
wider alphabet, with the wider re-deriver stored in place of the narrow one — so neither generator
learns the other's name and a third generator joins by adding an arm to `turn_entry` and a `Class`.

`SimWorld`'s calendar is now `Wheel<Turn, TurnFacts>`, and its four fields `mobs` / `mob_draws` /
`mob_posed` / `mob_handles` / `mob_last` sit beside `boats` and `pearls`. `step_tick` reads the
cells' column, the fluid's, and then the mobs' **in the entity phase** (the jar's
`entityTickList.forEach`, phase 5 of `SERVER_TICK_PHASES`), which is where a mob's turn belongs.

### The one decision that keeps the tick bit-identical

**The mob column is read only when it holds a turn** (`calendar.holds(Class::Mob)`), and that is why
a world that spawns no mob reads two columns and gives the account it always gave.

- The refused alternative: always read three columns and move `world_calendar.rs`'s two assertions
  from `2 * ticks` to `3 * ticks`. That test is the witness that the bot's world is unchanged, so
  editing it to fit the change is the "adjust the witness until it passes" shape, refused.
- The rule as stated: iterating an empty collection is not work, and `consulted` counts columns
  *read*. `Wheel::holds` is one `is_empty` on a `Vec`, independent of the number of entries, so it
  cannot be a scan (`looked` is the counter that would catch one, and it is unchanged).
- The jar's own asymmetry, stated rather than hidden: `LevelTicks` are two queues that exist in
  every level, so the world always drains those two; the entity list is iterated when it has
  something in it.

`world_calendar.rs` is **untouched and green**: `consulted() == 2 * ticks`, `looked() == fired() ==
ran`, `wakes() == 0`, through `SimWorld::step_tick`. That unedited file is the proof that a
mob-less world's tick is the tick it was, and the digest below is the proof for the bot itself.

## What was measured

All through `SimWorld::step_tick`; no test in `one_world.rs` loops over entries.

- **One world, one cow, one walking bot, 64 ticks** (`a_cow_beside_a_walking_bot_wakes_the_world_zero_times_until_its_turn_is_due`):
  `consulted() == 3 * 64 = 192`, `looked() == fired() == 33` (tick 1 the body's, then every even
  tick's parity turn), `wakes() == 0`, `block_ticks_ran == fluid_ticks_ran == 0`, and a scan of the
  same world would be 64 looks. The bot ticks on the same world between the world's ticks and walks
  (z 0.5 → 36.08 in 128 ticks).
- **The bot's tick is the tick before the change** (`the_bot_tick_is_the_tick_before_the_change`):
  a 128-tick FNV-1a digest over every `WorldTick` field the base had and every `PlayerState` bit is
  **`0x5d893d256da54fe0`** — measured at `c04d9703` by running the same expression in a throwaway
  probe on a second worktree, and reproduced on this branch **with a cow in the world and without
  one**. The constant is pinned in the test with the commit it came from.
- **One clock** (`the_cow_and_the_bot_are_on_one_clock`): `WorldTick::game_time == sim.game_time ==
  tick` for 20 ticks; the cow's next turn is 1–2 ticks in the world's future; a zombie posed beside
  the same bot leaves `wakes() == 0` and puts a `Class::Mob` turn on the world.
- **The column is read when it holds a turn and not before**
  (`the_mob_column_is_read_when_it_holds_a_turn_and_not_before`): 8 ticks with no mob →
  `consulted() == 2 * 8`; after `spawn`, the next tick reads exactly 3 columns.
- **A cow reads the ground a bot wrote** (`a_cow_reads_the_ground_a_bot_wrote`): the same cow, the
  same route, the same twelve ticks — on stone x = **5.45138348530793**, on the cell a bot rewrote to
  soul sand x = **5.056137816499344**. This is the half of "one world" two wheels could not give:
  `MobWorld` read a read-only base, so a cow walked on the ground it was spawned over.
- **The mob tests keep their turn counts** on `SimWorld` (`mob_calendar.rs`, 8/8): a cow standing
  64 ticks, 33 turns and 33 looks; a zombie hunting 60 ticks, 31 turns, blows and looks at 20/40/60,
  the record consumed exactly; the world's turns bit-identical to hand-ticking, field by field; the
  carried tick bit-identical to the tick on stone, ice and soul sand.
- **Every test binary**: `cargo test --no-fail-fast -p law` → **47 binaries, 0 failures**, including
  `world_calendar` (5/5, unedited), `certificates` (5/5), `clock_wheel_witness` (7/7), `provenance`
  (5/5) and `jar` (the bit-exact `server-26.2.jar` rows). `cargo test --workspace --exclude plan
  --no-run` and `cargo test -p plan --no-run` both build; `cargo build --workspace` is clean.

## What I refused, and why

- **Reading the mob column unconditionally.** It would move `world_calendar.rs`'s `2 * ticks` and
  `64`, the two numbers that say the bot's world is unchanged. Refused; the rule is `holds`.
- **Keeping `MobWorld` as a facade or a thin wrapper over `SimWorld`.** A facade is two worlds with
  one of them lying. `MobWorld` and `MobTick` are deleted; the verbs moved to `SimWorld` with their
  names (`spawn`, `pose`, `mob`, `steer`, `draws_taken`, `mob_log`), and `handle` became
  `mob_handle` because one world now has two kinds of handle.
- **A `Vec` in `WorldTick`.** The per-turn detail (causes, hits, drawn points, jumps) would have
  killed `Copy` and `Eq` on a public struct every existing test constructs. It lives on the world as
  `MobTurnLog`, cleared at the top of each tick, read after it — so `WorldTick` gained exactly one
  counter, `mob_ticks_ran`, and stays `Copy + Default + PartialEq + Eq`. Its `drew` field did not
  come across: `draws_taken(slot)` already answers it, so a field nothing reads is deleted rather
  than moved.
- **A mob entry for a cell's facts.** A cell's facts are read back off its own entry (the schedule is
  the claim); a mob's are read from the body (the body is the claim). One `player_edit` handles both
  through `turn_cause`, and the asymmetry is the jar's, written in the doc.
- **Touching `world_calendar.rs`.** Not one byte; it is the witness.
- **A `Gait` for a mob's turn.** Still wrong for the same reason the mob lane gave: a walking body's
  turns end when its route does, and an idle body's phase would have to be read per tick.
- `#[allow]`, tolerances, weakened or deleted tests: none. One pre-existing warning is left alone
  (`world_calendar.rs` imports `CellCause` and never uses it — that is red at the base too).

## Gaps named, not patched

1. **A mob is not in the crowd.** `SimWorld` ticks `living_entities` and the crowd index separately,
   and a `mob::Mob` is neither, so a cow does not push a bot and `push_pair` does not see it. A cow
   and a bot now share a calendar, a clock and the world's cells; they do not yet share the contact
   loop. That is the next lane, and it is the one that makes "share a tick" load-bearing for
   movement as well as for time.
2. **A mob's `SimLivingEntity`.** A mob has its own box, health and fall distance inside `mob::Mob`;
   a second body model beside `SimLivingEntity` is a real duplication and it is not this lane's to
   fold. Named here so the fold is a decision and not a discovery.
3. **`mob::Mob::no_action_time` never resets** (carried from the mob lane, untouched): after a
   hundred idle ticks a cow stops strolling. The reset site is not in the law.
4. **The position inside the entity phase is unobservable.** The mob column drains before the
   falling-block / boat / pearl / crowd passes. Nothing reads the other today, so the order is
   written down and not measured; the first subsystem that reads a mob will have to fix it against
   the jar's one `forEach`.
5. **`Turn::Mob` in `run_turn`.** `step_tick` passes the tick number for the carried gap; `run_turn`
   recomputes it from `game_time`. One path, but the double entry is there because `run_turn` is the
   one dispatcher for every column — a third generator that needs a number `step_tick` has would
   make the argument explicit rather than derived.
6. **`certificate.rs`'s two remaining `debug_assert!`s** (ascending crossings, horizon bound) are
   left as the wheel lane left them: reachable only from a generator, and this lane is one.

## What I would do next

1. **Put the mob in the push loop.** Give `mob::Mob` the `ContactEntity`/`PushReaction` projection
   `SimLivingEntity` already has and let `tick_living_and_crowd_push` see it, so a cow and a bot
   really push each other in one tick. That is when a shared calendar starts paying for movement,
   and the cheap attack is one `Vec<ContactEntity>` per tick built from both slices.
2. **One body.** Fold `mob::Mob`'s box, health and fall distance onto `SimLivingEntity`'s, so the
   world has one body and a mob is a row plus a row of goals rather than a second body model.
3. **Read the column by name.** `holds(Class::Mob)` names one column in `step_tick`; the tidy is a
   loop over `Class::ALL` that skips the columns a world cannot have, which is only honest once the
   cell and fluid columns' emptiness is allowed to be free too — and that moves two existing
   witnesses, so it waits for the integrator's ruling, not for a lane.

## The one thing the integrator must know

`world_calendar.rs` is the proof that a world which spawns no mob is unchanged, and it passes
**because the mob column is not read when it is empty**. Any future change that reads
`Class::Mob` unconditionally makes that file fail — which is the mechanism working, not a test to
edit. And a mob now reads `SimWorld`'s delta, not a caller's base: a `Mob`'s block reads are the
world's edits, so a cow standing where a bot has just written a block walks on the block the bot
wrote.

<!-- Map: map/now.md changes in the same commit: the two claims that named two worlds, and the yardstick line. -->

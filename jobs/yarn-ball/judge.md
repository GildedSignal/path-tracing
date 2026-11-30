# The judged fraction, measured from both ends

Lane `w13/judge`, branch `w13/judge`, base `c04d9703`. The job: raise the judged fraction honestly.
The answer: **14.0 % → 15.7 %**, in two halves that are not the same thing, and a measured ceiling
that says where the next point has to come from.

## 1. The numbers, and what each is

```
before  law 44609 lines with the tests (23081 code, 21528 test), 124 files; judged 3778 of 26990
        (14.0%); witnesses 12200 rows in 98 tables, floor 12200, 64 count-protected
after   law 44710 lines with the tests (23081 code, 21629 test), 124 files; judged 4225 of 26990
        (15.7%); witnesses 12200 rows in 98 tables, floor 12200, 64 count-protected
```

| what moved | lines | how |
|---|---:|---|
| a witness that asks a row of the function its cite names | +214 | five witnesses, §2 |
| the instrument crediting a `module::name(` path | +233 | `scripts/law-judged.pl`, §3 |
| total | **+447** | 3,778 → 4,225 |

No witness row moved. No assertion was weakened or deleted. No table was added, so
`scripts/witnesses.floor` and `provenance.rs`'s census stand at 12,200 rows / 99 tables / (37, 2, 60)
/ 105 cites. Nothing under `engine/law/src/` changed: the diff is three test files, one script, the
two docs that quote the line, and this report.

## 2. What the rows already say, and what a witness was asking

The pattern is one sentence: **the rows are asked of the outermost function, and every function
under it goes unnamed.** Five places, each with the row's own expected value:

| table | rows | the function the row's columns actually name | lines |
|---|---:|---|---:|
| `place_stairs.tsv` | 9 | `place::get_stairs_shape` — the last column *is* `getStairsShape`'s answer; the witness asked `stair_get_state_for_placement`, its caller | 16 |
| `movement_wired.tsv` `ABILITY_SWITCH` | 32 | `player::update_player_abilities` **and** `player::server_set_game_mode` — the row is a `setGameMode`; the witness asked `PlayerState::set_game_mode`, a convenience that models neither the early return nor the packet list | 59 |
| `cauldron_redstone.tsv` `REPEATER_TICK` | 8 | `block_hooks::scheduled::diode` — the row's three expectation columns are the *turn* (`write`, `next`, `announce`); the witness asked `diode_tick`, the branch inside it, which never reads the state or writes the field | 16 |
| `cauldron_redstone.tsv` `OBSERVER_TICK` | 2 | `block_hooks::scheduled::observer` — same shape | 10 |
| `sensors.tsv` | 17 | `sensors::Sensor::deadline` — the row's `press` and `until` columns are the deadline; the witness built the `Facts` by hand, so no test had ever called the function that builds them | 19 |
| `certificate.tsv` | 11 | `certificate::Wheel::due_class_into`, `next_at_or_after`, `release` — the row states the crossing set, so a drain of that column, the phase read at every tick, and a released slot are all decidable from it; nothing had asked the wheel | 84 |

`certificate_witness.rs` gained one test, `the_wheels_drain_hands_back_the_rows_crossings`: for each
row, `next_at_or_after(t)` for every `t` up to the row's own horizon, a `due_class_into` at the row's
own cap, and a release. A wrong row fails it; a wrong drain fails it.

**What a planted fault showed, and what it did not.** I broke two things on purpose and reverted
both. A wrong row (`place_stairs.tsv:2`'s `OUTER_RIGHT` → `STRAIGHT`) fails; a wrong
`get_stairs_shape` (its `left`/`right` branch swapped) fails at the same line. In both cases the
**earlier** assert fires first, because the caller calls the callee. So the honest claim is not that
the new assert doubles a row's power: it gives the same verdict a second address — the function the
row's own column names — which is what the instrument measures and what makes the callee's own drift
visible when the wrapper is patched to match it. The drain test is the exception: nothing else in the
tree asks the wheel for a row's crossings.

## 3. The instrument was refusing names its witnesses state

`scripts/law-judged.pl` credited a function only when its **bare** name was called and the whole law
declared that name once. So a test writing `comparator::level(` — which states exactly which `level`
is meant — scored zero, and so did `items::tick(`, `fishing::tick(`, `tnt::tick(`. Measured on the
base tree, that hid **174 lines in 21 functions** whose path the test had already written out.

The rule now: a qualified path is a name. `module::name(` credits the file whose stem is that module
when that file declares `name` once inside it; a two-segment path additionally requires the whole law
to declare one module of that name, and a three-segment path (`certificate::daylight::at(`) names the
file as well, so it resolves on its own. A bare name keeps the old once-in-the-law rule. Everything
else still scores zero — a wrapper, a trait impl, an alias.

Measured effect: **+233 lines**. The largest are `items::tick` 48, `fishing::tick` 17, `tnt::tick`
16, `fireball::tick` 13 (+ `fireball::damage` 5 and `fireball::burst` 2), `trading::open` 12,
`boat::seat` 6, `portal_wire::cross` 5.

**This is what the six entity tables were missing.** Their witnesses do call the code the rows
describe — `tnt_witness.rs` calls `tnt::tick`, `fireball_witness.rs` calls `fireball::tick`,
`fishing_witness.rs` calls `fishing::tick` — but `tick` is declared in a dozen modules, so under the
old rule every one of those calls scored zero and the tables looked unwitnessed in the function they
name. What the six tables still cannot reach is their kind data: `tnt.rs`, `fireball.rs`,
`experience.rs`, `decoration.rs` and `fishing.rs` are largely `const Row`s and parameter blocks
outside any function body, which is the same fact §4 measures from the other side.

This is a change to the ruler, not to the law, so it is **independently revertible**: drop the
`%qualified`/`%path` clauses and the tree reads **3,992 lines, 14.8 %**, which is the honest
test-only number. The integrator should decide whether the ruler moves in the same commit as the
tests or in one of its own.

## 4. The ceiling, measured

`--fields` divides by 26,990 counted lines of `engine/law/src`. Only **13,676** of those sit inside a
function body at all; the other 13,314 are struct and enum declarations, `const Row` tables, the
`items_law`-style data blocks and the crate's own `#[cfg(test)]` items, which no `tests/` file can
name. So the metric's own arithmetic caps it at 50.7 %, and the number that is comparable across
changes is **4,225 of 13,676 function-body lines = 30.9 %**.

Of the **9,684** unjudged body lines, by visibility:

| where | lines |
|---|---:|
| `pub`, in a `pub mod`, declared once — a test could name it today | **1,315** in 217 functions |
| `pub` but its name is declared twice or more in the law | 2,960 |
| `pub(crate)` | 382 |
| private (inherent methods and free `fn`s) | 5,057 |
| private, name shadowed | 608 |

Three consequences, each measured rather than argued:

- **The largest unjudged functions cannot be named by any test.** `sim.rs` keeps 2,157 unjudged body
  lines; its step methods (`tick_falling_blocks` 144, `handle_neighbor_event` 142, `run_fluid_tick`
  111, `run_block_events` 76) are private inherent methods, and 304 of the file's lines are
  `pub`. `core.rs`'s `step_with` 86 and `inside_block` 47 are free `fn`s. `shapes.rs`'s
  `collide_report` is `pub(crate)`.
- **A big table does not imply big code.** `redstone.rs` counts 758 lines and only 306 of them are in
  a function body: the rest is the state and row furniture the four devices read. After the
  attribution rule it is at 261 judged of 758, and **88 body lines are left**, of which 56 are
  callable. `mob.rs` is 1,203 counted, 389 in a body, 91 judged: a kind is a `const Row`, and the
  calendar's methods are private.
- **What is left is 1,315 lines in 217 functions, most of them under 12 lines each.** The biggest are
  `mining::handle_block_break_action` 82, `combat::resolve_player_attack` 58, `math::atan2` 50,
  `entity_contact::query_pushable` 34 and `push_step` 33, `sim::spawn_falling_block` 26. For each one
  I checked whether a table's rows state its answer, and for these five **none does**: the break
  packet's dispatch, the attack composition and `Mth.atan2` have no rows, and `query_pushable`/
  `push_step` are the neighbour loop over a pair, while `crowd.tsv`'s 179 rows are a *single*
  `push_pair` call. Writing a call and an assert whose expectation I invented would be a bandaid,
  so I did not.

## 5. What I refused, and why

1. **`count-protected` did not fall, and cannot without deleting an assertion.** The printed 64 is
   `law-judged.pl`'s `$protected`: the number of tables where a test asserts the row total. Every one
   of the 64 also asserts something besides the total — I checked all 64, and a reader that asserts
   only a count does not exist in the tree. So the yardstick's gloss, "how many tables only a
   row-count assertion protects", is a claim about a set that is empty, and the honest reading of 64
   is *the tables where a deleted row would be caught*. That can only rise. The alternative I refused
   was to redefine the column so my own commit made it fall.
2. **I did not rename functions to dodge the once-in-the-law rule.** 3,491 unjudged lines sit behind a
   name the law declares twice (`level`, `signal`, `read`, `next`, `default`, `kind`). Renaming them
   would be a source edit whose only product is a number; the qualified-path rule recovers the ones
   the tests actually name.
3. **I did not add a table read to `perf_core.rs`.** It calls `combat::resolve_player_attack`,
   `entity_contact::push_step` and about a dozen other hot functions, and it reads no table, so one
   `include_str!` line there would judge several hundred lines with zero new evidence. That is the
   cheapest way to move this number and it is a lie about what the game judges.
4. **I did not count the call graph.** Every one of `sim.rs`'s private step methods runs under
   `world_sim.tsv`'s 65 rows, so crediting the transitive closure of a judged function would take the
   fraction past 80 %. It is a ceiling, not a floor, and it is the one change that would make the
   number stop meaning anything.
5. **I did not touch `movement_wired.tsv`,** though it holds a real deviation — see §6.

## 6. One deviation found, not decided

`movement_wired.tsv`'s `ABILITY_SWITCH` rows 2 and 3 (mode 0 → mode 0, i.e. Survival to Survival)
state that `flying` becomes `false`. Both law paths disagree with each other and one disagrees with
the jar:

- `PlayerState::set_game_mode` calls `update_player_abilities` unconditionally, so `flying` clears —
  which is what the row states;
- `player::server_set_game_mode` returns early on an unchanged mode, so nothing moves;
- the jar's `ServerPlayer.setGameMode` returns `false` at `@13-17` before `onUpdateAbilities`
  (`javap` of `26.2`'s `ServerPlayer`, offsets `10: changeGameModeForPlayer; 13: ifne 18; 16:
  iconst_0; 17: ireturn`), so the **row** is the one that does not match nature.

A witness row may not move, so it stands, and the new test asserts only `!changed` for those two
rows — the part both the jar and `server_set_game_mode` agree on. The choice between fixing the row
and fixing the harness is the integrator's, and it is worth settling before the next lane adds rows
to that section.

## 7. What I would do next, in order

1. **`mining::handle_block_break_action`, 82 lines, and the break packet needs a table anyway.**
   `spgm-full.txt` is not in the tree and there is no JDK on this machine, so the rows have to come
   from the bytecode dump by hand: `(eye, range, pos, max_y, action, spawn_protection, may_interact,
   instabuild, restricted, target_is_air, destroy_progress, clock)` → the outcome variant. That is a
   `jar 26.2 ServerPlayerGameMode.handleBlockBreakAction 0-740` cite and about 20 rows, and it is the
   largest single unjudged callable function in the law.
2. **`entity_contact`, 190 callable lines, backed by an oracle that already exists.** The crowd table
   is one `push_pair`; `query_pushable`, `push_step`, `rebuild` and `do_push` are the neighbour loop,
   the index rebuild and the push-rule gate, and `oracles/1.9i-entity-contact/` has the jar's own
   log. Rows of `(mover, neighbours, same_vehicle, random, cramming cap)` → the pusher set and the
   draws spent is the table those four functions describe.
3. **`math::atan2` and `math::next_gaussian`, 67 lines.** `Mth.atan2` reads two 257-entry tables the
   law builds from the sine table; a row of `(y, x) → bits` is a jar evaluation, not a derived one,
   so it proves the port rather than restating it.
4. **Then decide the denominator.** 13,314 of the 26,990 lines the fraction divides by are not in a
   function body. Reporting `judged / body lines` beside `judged / counted lines` would make the
   number comparable across commits without lowering the bar — but it changes a published figure, so
   it is the integrator's call, not mine.

## 8. Reproducing every number here

```
bash scripts/yardstick.sh                     # the line above
perl scripts/law-judged.pl --fields           # judged base pct protected tables
perl scripts/law-judged.pl --names            # the functions that carry the unjudged lines
```

The ceiling table in §4 needs a pass over the law's own function spans by visibility; the script is
outside the tree (`D:/path-tracing-wt/judge-scratch/reachable.pl`) because it is a measurement of the
instrument and not of the law. Its three numbers are `body lines 13,676`, `unjudged 9,684`,
`callable 1,315`, and it agrees with `law-judged.pl` on every judged function.

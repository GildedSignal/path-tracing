# Now

What is in flight and what comes next. Rewritten freely; history lives in git.

## In flight

- **The composition.** Seventeen lanes meet in one tree for the first time: the wheel, the clock split, the sensor entry, the item and effect schedules, canonical contacts, the piston table, the port wave, the portal step, fire, containers, trading, the brightness readers, charge on the anvil, the damage wire, the tables, and the naming pass. 27 of 27 targets green, 295 tests, the jar's rows and the zero-wake-up test passing beside each other. Quoted by both docs ([`yardstick.sh`](../scripts/yardstick.sh)):
  <!-- yardstick -->
law 44609 lines with the tests (23081 code, 21528 test), 124 files; judged 3778 of 26990 (14.0%); witnesses 12200 rows in 98 tables, floor 12200, 66 count-protected
  <!-- /yardstick -->
- **The world holds the wheel.** `calendar::Wheel` ([certificate.rs](../engine/law/src/certificate.rs)) holds the class-major calendar: entries keyed `[root tick, priority, id, kind]` — ES's `(time, id, kind)`, so the pop order is a law and not insertion order. The tests prove it: 64 entries, 100,000 ticks, `wakes() == 0`, one edit at a named cell wakes exactly the entry naming it, a stranger's edit wakes none. The kinds are derived from each cause, never declared: a sensor's signal level, the sensor deadline's `Recheck` and `End`, an item's four crossings in the tick's own read order (`Pickup` < `Gait` < `Merge` < `Despawn`), and a period's `Fire`. `sim.rs` keeps `Wheel<CellCause, CellTurn>` and reads two classes per tick, cell then fluid, through `due_class_into`; an edit wakes one entry through `wake(Edit::Player(pos))`, and the forward rules (`basis::clock::next_wake`, `items::on_or_after`, `effects::period_fires`) now feed the entries instead of being asked every tick. The undisturbed-world test drives the world's own `step_tick` and asserts `wakes() == 0`, `looked() == fired() == ran`, and `consulted() == 2 * ticks`, so the zero is measured through the world and not in a test's `for now in 0..`. It costs code - sim.rs and certificate.rs together about two hundred lines - because a capability is bought, not folded, and this one is worth it.
- **The server chain has a caller.** `core::server_tick` is one server tick of one body in `ServerPlayer.doTick`'s order: the hurt window's countdown, the movement tick without its food estimate, the air clock, the effect book, the move and the cell walk, the freeze counter, `checkBelowWorld`, one `env_damage::ask` for the whole tick's requests, then `tick_server_resources`. `step`, `tick` and `try_tick` are bit-identical — the chain sits behind a private resource argument — so the planner and every witness stand still. Judged: lava 4.0 every ten ticks to death; a body on magma loses one health per ten ticks and a sneaking one on it loses nothing; a frozen body thaws off powder snow in exactly seventy ticks; breath runs 300 to 0 and back at four a tick.
- **What the capture corrected.** `now.md` said "a bot on magma takes nothing". The frozen `1.9a` gate (`magma-standing`, health 16 after thirty-two ticks) and the rate witness say magma hurts; the case that takes nothing is `magma-sneaking`. The law follows the capture, and the sentence that contradicted it was mine.
- **The certificates exist as numbers, not as a faster tick.** 58 entries for the item at rest, 8 for the phases, one deadline per sensor, a drawn wake for fire. The tick is unchanged: 0.62 µs straight, 1.09 µs on the section spine, 0.1–0.3 µs the floor; `perf_core` is unmeasured, and `real_time` reads 16.75 standing / 14.70 moving / 5.20 repeat µs per new command. A schedule's saving is a tick not taken, so its number is wake-ups, not µs — and `wakes()` counts edit-driven re-derivations only, so the zero says nothing about a driver that scans. <!-- proposal -->

- **What the law holds** (counted in the block above): player motion and collision bit-exact; fluids, fire, growth, containers, furnaces, cooking, redstone's blocks and wires, sensors, portals and their step, rails, boats, mounts, items, pearls, weather, light, mining, placing, explosions, primed TNT, falling blocks, fireballs, experience orbs, the fishing bobber, item frames and armour stands (six new tables, each row driven), trading (marked scenery, not law).
- **The instrument is the law's own count** ([`yardstick.sh`](../scripts/yardstick.sh), [`law-lines.pl`](../scripts/law-lines.pl), [`law-judged.pl`](../scripts/law-judged.pl)): the law is counted **with its tests**, so moving a test cannot shrink the number; the witness rows are a floor in `scripts/witnesses.floor`, a row leaving fails and a row arriving fails until the floor rises; a row is what `tests/support/walk.rs` says it is — not blank, not a `#` header — both instruments that count rows are compared on every run and a disagreement fails the commit, and the judged fraction prints beside the count of tables a row-count assertion names, one table named per assertion, which is a control and not evidence; and any number in `README.md` or here that no command produces fails the commit unless it carries `<!-- proposal -->`. It also refuses an unmarked number on either doc.

## The port, as one number (spec: jobs/port-meter/spec.md)

The port is finished when the law reproduces every mechanism of the game the bot can touch and every mechanism that can reach it — and when those mechanisms are *folds*: a row of a generator, or a kernel with a written folding condition. A mechanism with a module and a witness is spoken for, not finished. `scripts/port.census` is the denominator, frozen from the jar and hashed beside its version in `scripts/versions.json`; `scripts/port.map.tsv` is the numerator, one line per claimed mechanism with its rung; `scripts/port.sh --check` is the gate, and `scripts/port-selftest.sh` proves it catches eight planted failures.

<!-- port -->
port 43.0 % (245 of 486) — rows 39.9 %, silos 2.5 % (48 named), judged 49.6 %; weighted 33.6 % of what a bot meets first
yarn 28 generators + 3 kernels, 48 silos named, 0 reduced
<!-- /port -->

The yarn is the finding his amendment asked for: the law is built from 28 code paths, and the *basis* — `body`, `sweep`, `ray`, `clock`, `cell` — carries none of the rows the map claims, so every row lives in a module that has not folded yet. The silos are named in the map line by line, each with what it would fold into; the next waves read that list. The kinds and their counts are in `scripts/port.census`, and `scripts/port.sh --gaps <kind>` prints what is absent.
Three facts the meter cannot show, kept here so they are not lost with the list it replaced:

- **The dense order is not proven.** Sparse and dense agree on one machine (an item at rest) and, since `w13/denseorder`, for a repeater line and a bot-and-mob world whose "dense" column is the world's own `step_tick` — that is the wheel's claim, not the order's. Visit-every-cell against event order is still open.
- **The deviation oracle is alive and red.** `plan`'s law-against-plan differential builds and runs, and fails on `stonesimple` with `MissingChunk` 350 blocks from the track: the search leaves the snapshot instead of stopping at its edge. `first_uncovered` exists and has no reader; wiring it is the repair.
- **Loose ends, each named.** Two `tests/certificates.rs` become one; `piston.tsv`'s 186 duplicate rows go; two tables are read at run time rather than by `include_str!`; `law::certificate` and `plan::certify` share a word while referencing each other zero times; and `mob.rs` holds four `u16` line numbers into `mob.tsv`, so the seat should be keyed by the row's tag.

## Derived component state (ES rule)

| Component | Derived state | Scope |
|---|---|---|
| Player motion, collision, `16³` `StateId` spine, `WorldDelta` | `Flying` | bit-exact against the recorder; flown |
| `solve`, `Word`/`WordStore`, `TopoField`, `NoRegen` `certify` | `Flying` | 17/17 bare-legs tracks, `generalize` green |
| Kit edges in field (`kit.rs`, `kit_wire.rs`, `ResidentRunner`) | `Flying` live | 11/11 `track run` restored |
| `calendar::Wheel` and its entries | `Flying` offline | zero wake-ups, 100,000 ticks; `sim` holds two classes a tick, `MobWorld` one |
| The world's laws (fluids, fire, growth, containers, furnaces, redstone's blocks, sensors, portals, rails, boats, mounts, items, pearls, weather, light, mining, placing, explosions) | `Sketch` to `Flying` per file | jar rows in every table; one machine's sparse/dense equality |
| Server-owned outcomes (health, food, breaking, freeze, breath) | `Sketch` | ported, no caller |
| Mobs, spawners | `Sketch` | 86 kind rows and a calendar of their own; no host in `sim` reaches them yet |
| `engine/mind`, `server-mod/`, `engine/gpu`, `engine/build` | `Flying` offline | `mind` 21/21 (the Anvil differential is the 21st), `gpu` 4/4, `build` 6/6; server flight pending |

## Branches and open notes

- This branch carries the composition, the instrument and the fleet's first wave; `main` is unpushed.
- **The fleet, in flight.** Thirteen lanes on one partition: the world holds the wheel (`sim.rs`, `certificate.rs`); the server chain gets a caller (never `sim.rs`); one mob done right in a new module; seven folds, one slice each (the hand and mining, combat and neighbours, fluids and growth and weather, redstone and sensors and hooks, items and effects and projectiles, carried motion, the world and its shapes); the primitive hunt; the harvest; and the instrument's own extension. A lane that needs another's file asks the integrator.
- **What the fleet has taught so far.** The fold holds *inside* `law/src`: every rule the mining and hand lane read is a row of `cell`, `ray`, `body` or `clock`, so what it deleted was seven rules spelled twice, not a kernel. And the weight is at the seams no lane owns — a second Anvil reader beside `world`'s, the `16³` mask walk written twice and already disagreeing about a bit slot, one row walk copied about 97 times, the wheel's acceptance property asserted four times in three files.
- The lane reports are in [`jobs/yarn-ball/`](../jobs/yarn-ball/), each on the branch that wrote it: the table audit names every table's generator (77 of 78 are parameter rows of one that already exists), the write census finds the law's mass in the gait's phase (`velocity`, 89 sites), the harvest ranks the seams, the mining fold's per-rule table, the ties report, the meter's own account.
- Branches dropped rather than merged, because they would delete what the composition has: `w6/witness` and `w4/hookscan`. Three merged branches are dead (`w6/crowd`, `w7/certs`, `w7/certs-b`).

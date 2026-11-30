# Now

What is in flight and what comes next. Rewritten freely; history lives in git.

## In flight

- **The composition.** Seventeen lanes meet in one tree for the first time: the wheel, the clock split, the sensor entry, the item and effect schedules, canonical contacts, the piston table, the port wave, the portal step, fire, containers, trading, the brightness readers, charge on the anvil, the damage wire, the tables, and the naming pass. 27 of 27 targets green, 295 tests, the jar's rows and the zero-wake-up test passing beside each other. Quoted by both docs ([`yardstick.sh`](../scripts/yardstick.sh)):
  <!-- yardstick -->
  law 39134 lines with the tests (20523 code, 18611 test), 104 files; judged 3470 of 24354 (14.2%); witnesses 11414 rows in 85 tables, floor 11414, 67 count-protected
  <!-- /yardstick -->
- **The world holds the wheel.** `calendar::Wheel` ([certificate.rs](../engine/law/src/certificate.rs)) holds the class-major calendar: entries keyed `[root tick, priority, id, kind]` — ES's `(time, id, kind)`, so the pop order is a law and not insertion order. The tests prove it: 64 entries, 100,000 ticks, `wakes() == 0`, one edit at a named cell wakes exactly the entry naming it, a stranger's edit wakes none. The kinds are derived from each cause, never declared: a sensor's signal level, the sensor deadline's `Recheck` and `End`, an item's four crossings in the tick's own read order (`Pickup` < `Gait` < `Merge` < `Despawn`), and a period's `Fire`. `sim.rs` keeps `Wheel<CellCause, CellTurn>` and reads two classes per tick, cell then fluid, through `due_class_into`; an edit wakes one entry through `wake(Edit::Player(pos))`, and the forward rules (`basis::clock::next_wake`, `items::on_or_after`, `effects::period_fires`) now feed the entries instead of being asked every tick. The undisturbed-world test drives the world's own `step_tick` and asserts `wakes() == 0`, `looked() == fired() == ran`, and `consulted() == 2 * ticks`, so the zero is measured through the world and not in a test's `for now in 0..`. It costs code - sim.rs and certificate.rs together about two hundred lines - because a capability is bought, not folded, and this one is worth it.
- **The certificates exist as numbers, not as a faster tick.** 58 entries for the item at rest, 8 for the phases, one deadline per sensor, a drawn wake for fire. The tick is unchanged: 0.62 µs straight, 1.09 µs on the section spine, 0.1–0.3 µs the floor; `perf_core` is unmeasured, and `real_time` reads 16.75 standing / 14.70 moving / 5.20 repeat µs per new command. A schedule's saving is a tick not taken, so its number is wake-ups, not µs — and `wakes()` counts edit-driven re-derivations only, so the zero says nothing about a driver that scans. <!-- proposal -->

- **What the law holds** (counted in the block above): player motion and collision bit-exact; fluids, fire, growth, containers, furnaces, cooking, redstone's blocks and wires, sensors, portals and their step, rails, boats, mounts, items, pearls, weather, light, mining, placing, explosions, trading (marked scenery, not law).
- **The instrument is the law's own count** ([`yardstick.sh`](../scripts/yardstick.sh), [`law-lines.pl`](../scripts/law-lines.pl), [`law-judged.pl`](../scripts/law-judged.pl)): the law is counted **with its tests**, so moving a test cannot shrink the number; the witness rows are a floor in `scripts/witnesses.floor`, a row leaving fails and a row arriving fails until the floor rises; the judged fraction prints beside the count of tables that only a row-count assertion protects, which is a control and not evidence; and any number in `README.md` or here that no command produces fails the commit unless it carries `<!-- proposal -->`. It also refuses an unmarked number on either doc.

## What is left, in order

0. **The server-owned chain has no caller.** `law::try_tick` discards `Effect.contact`; `tick_server_resources`, `tick_effects`, `breath::tick_air`, `server_freeze_step` are reached only from tests. A bot in lava takes 4.0 while a bot on magma takes nothing, and a frozen body never thaws. `detail/engine.md`'s claim that health, food and breaking are server-exact is true of the law and not yet of the engine.
1. **Mobs are law.** Deterministic and precomputed like everything that is not a human: behaviour-exact, its draws entering as inputs. The port holds none of it yet — no mob tick, no sensing, no spawners — and a cow is planned for as the cone of where it can be, which is the planner's coarse read of a deterministic body, never a wildcard.
2. **The dense order.** Sparse and dense give identical bits for exactly one machine (an item at rest, wheel against stepping, eleven fields at every one of 6,000 ticks) and for no other. A redstone computer, a mob farm, a crowd at 10⁹ want lockstep over cells; ES chooses the order by events per cell per light-crossing and requires both to give the same bits.
3. **The judged fraction.** 14.2 % of the law's lines sit in a function a table-reading test names, and 67 of the tables are protected only by a row count, which is a control and not evidence. Good tables are the next number to move, not lines. <!-- proposal -->
4. **Provenance's grammar.** A `jar` cite still names the commit that read the bytecode (eleven name lane commits), the judge never checks the commit, and a dual-version table (`pearl_momentum.tsv`, one row per DataVersion) has no plural form to say so.
5. **Loose ends, each named.** Two `tests/certificates.rs` (the wheel's spine and the crossing set) become one; `piston.tsv`'s 186 duplicate rows go; two tables (`items_law`, `items_rest`) are read at run time rather than by `include_str!`, so a rename of either fails a test instead of the build; and `law::certificate` and `plan::certify` share the one word the map gives the plan's claim while referencing each other zero times, which is a rename with no behaviour and no rows.

## Derived component state (ES rule)

| Component | Derived state | Scope |
|---|---|---|
| Player motion, collision, `16³` `StateId` spine, `WorldDelta` | `Flying` | bit-exact against the recorder; flown |
| `solve`, `Word`/`WordStore`, `TopoField`, `NoRegen` `certify` | `Flying` | 17/17 bare-legs tracks, `generalize` green |
| Kit edges in field (`kit.rs`, `kit_wire.rs`, `ResidentRunner`) | `Flying` live | 11/11 `track run` restored |
| `calendar::Wheel` and its entries | `Flying` offline | zero wake-ups, 100,000 ticks; no world holds it yet |
| The world's laws (fluids, fire, growth, containers, furnaces, redstone's blocks, sensors, portals, rails, boats, mounts, items, pearls, weather, light, mining, placing, explosions) | `Sketch` to `Flying` per file | jar rows in every table; one machine's sparse/dense equality |
| Server-owned outcomes (health, food, breaking, freeze, breath) | `Sketch` | ported, no caller |
| Mobs, spawners | not built | law and contract known; deterministic |
| `engine/mind`, `server-mod/`, `engine/gpu`, `engine/build` | `Flying` offline | `mind` 21/21 (the Anvil differential is the 21st), `gpu` 4/4, `build` 6/6; server flight pending |

## Branches and open notes

- This branch carries the composition, the instrument and the fleet's first wave; `main` is unpushed.
- **The fleet, in flight.** Thirteen lanes on one partition: the world holds the wheel (`sim.rs`, `certificate.rs`); the server chain gets a caller (never `sim.rs`); one mob done right in a new module; seven folds, one slice each (the hand and mining, combat and neighbours, fluids and growth and weather, redstone and sensors and hooks, items and effects and projectiles, carried motion, the world and its shapes); the primitive hunt; the harvest; and the instrument's own extension. A lane that needs another's file asks the integrator.
- **What the fleet has taught so far.** The fold holds *inside* `law/src`: every rule the mining and hand lane read is a row of `cell`, `ray`, `body` or `clock`, so what it deleted was seven rules spelled twice, not a kernel. And the weight is at the seams no lane owns — a second Anvil reader beside `world`'s, the `16³` mask walk written twice and already disagreeing about a bit slot, one row walk copied about 97 times, the wheel's acceptance property asserted four times in three files.
- The lane reports are in [`jobs/yarn-ball/`](../jobs/yarn-ball/), each on the branch that wrote it: the table audit names every table's generator (77 of 78 are parameter rows of one that already exists), the write census finds the law's mass in the gait's phase (`velocity`, 89 sites), the harvest ranks the seams, the mining fold's per-rule table, the ties report, the meter's own account.
- Branches dropped rather than merged, because they would delete what the composition has: `w6/witness` and `w4/hookscan`. Three merged branches are dead (`w6/crowd`, `w7/certs`, `w7/certs-b`).

# The world holds the wheel: the calendar is `SimWorld`'s

**The claim.** Until this lane, `certificate::Wheel` was a proof nobody used: `sim.rs` scheduled on
Mojang's queue (`ticks::LevelTicks`, two heaps) and the periodic rules were forward functions the
caller asked every tick. Now the world keeps the calendar, asks it **once per phase per tick**, and
the only numbers it publishes are ones a scanning driver could not produce.

The trap `map/now.md` names is real and is answered in the shape of the accounting, not in prose:
`Wheel::wakes` counts *edit-driven re-derivations*, so a driver that walked every entry every tick
and tested each one itself reports zero wakes and looks undisturbed. Two counters were added beside
it — `Wheel::consulted` (columns read) and `Wheel::looked` (entries materialised) — and the gate
asserts them through `SimWorld::step_tick`, where a scan would show up as `entries × ticks`.

## What changed, per file

`PER_FILE=1 perl scripts/law-lines.pl`; before = `e38955c1` (the `ties` spine I built on), after =
the tree.

| file | before | after | what |
|---|---|---|---|
| `engine/law/src/certificate.rs` | 644 | 719 | `Class::Cell` (a fifth column, and the phase order the jar drains in); `Generator::Cell`; `Wheel::{due_class, due_class_into, renew}`; `looked`/`consulted`; a spent entry leaves its column; the zero-period guard is now `assert!` |
| `engine/law/src/sim.rs` | 2465 | 2572 | `Machine`/`CellCause`/`CellTurn`/`cell_calendar`/`turn_of`; `calendar` + the `(machine, cell)` locator replace `block_ticks`/`fluid_ticks`; `schedule_turn`, `player_edit`, `machine_handle`, `owned`; `step_tick` reads two columns |
| `engine/law/src/items.rs` | 624 | 635 | `impl Kind for RestCause` (the integrator's order) |
| `engine/law/src/effects.rs` | 291 | 297 | `impl Kind for PeriodCause` |
| `engine/law/tests/clock_wheel_witness.rs` | 180 | 194 | `impl Kind for Site`; the test itself unchanged |
| `engine/law/tests/world_calendar.rs` | — | 139 | **new**: the gate, through the world's own tick |
| `engine/law/tests/sensors_witness.rs` | 571 | 572 | `a_re_armed_deadline_has_nowhere_to_go`: the spent-slot gap it measured is closed (see below) |
| **total (src)** | **20678 code / 31721 raw** | **20877 code / 32168 raw** | **+199 code, +447 raw** |

That is a **growth**, and it is the honest direction here: the mechanism the map demands did not
exist, and the deletions it enables are named at the end rather than half-taken.

## 1. What the world's calendar is

One entry per **turn a cell owes** — the jar's scheduled tick, which is the machine `sim.rs` already
ran. The entry is `Certificate<CellCause, CellTurn>`:

```
CellTurn { pos, machine: Machine::Block(BlockTickKind) | Machine::Fluid(FluidTickKind),
           at, priority, order }             // the facts
CellCause { pos, machine }                   // what runs; Kind = machine.kind()
deps      = Dep::Cell(pos)                   // the cell the machine belongs to
form      = Crossings([at])                  // or Gait, when a machine has a real period
seat      = class = machine.class(), priority, id = order, owner = Generator::Cell
```

`order` is the jar's `sub_tick_order`, so `(tick, priority, id)` is exactly `ScheduledTick`'s
`DRAIN_ORDER`, and the `ties` lane's `(tick, priority, id, kind)` gains its `kind` from the machine
(`Machine::kind`, an explicit total match: falling `0` … scaffolding `5`, water `8`, lava `9`).

Three decisions, written down because the map leaves them open:

1. **The two columns are the two queues.** `Class::Cell` drains before `Class::Fluid`, which is
   `ServerLevel.tick`'s own order (`blockTicks.tick`, then `fluidTicks.tick`). One column would
   interleave the two by `sub_tick_order` and move rows.
2. **The cap is the column's**, because the jar's cap is a property of a queue
   (`MAX_TICKS_PER_TICK`, alone in each of the two `collect_due` calls). What the cap cannot reach
   stays owed in the column with a key still `<= now`, so the next tick reaches it first — which is
   `LevelChunkTicks`' "excess due ticks remain queued for the next tick".
3. **"Owed" is read off the entry** (`first_tick() != u64::MAX`), so the jar's first-wins refusal
   (`ticksPerPosition`) and the schedule are one fact instead of a queue plus a set beside it.

`LevelTicks` itself is untouched: `ticks.rs` keeps it with its `TickCap` unit tests (A1–A4, B1–C1)
and `Certificate::as_scheduled` still feeds it. In this world it now has **no user**, which is
stated here rather than papered over.

## 2. `Wheel::renew`, and why the world needed a second verb

`place` appends, so a machine that re-schedules itself every few ticks was a slot per turn — that is
a queue with extra steps. `renew(handle, &facts)` re-derives an entry from its own facts and puts it
back where its new key belongs, **under the same handle**; a `Crossings` entry that has spent every
crossing becomes `Form::Settled` and **leaves its column**, so its slot is free to be filled again.
The index is only ever widened: a stale `4×4×4` bit is a candidate the entry's own deps then reject,
so renewal buys no walk of the sections it sits in.

That is also the verb an edit uses: `SimWorld::player_edit` writes the cell, asks the index which
entries named it, and re-derives each from the facts recovered off the entry itself
(`turn_of(entry)`), so no parallel facts table exists.

**What the re-derivation says is a fact about the jar, not a shortcut:** `setBlock` does not touch
`LevelChunkTicks`, so a turn an edit lands on still runs and the block re-reads itself when it does.
The wake is what the world must not lose; the outcome is decided at the turn. The gate asserts the
re-derivation is idempotent (`first_tick` unchanged) rather than inventing a cancellation the game
does not perform.

## 3. The gate, as measured

`cargo test -p law --test world_calendar`, five tests, all through `SimWorld::step_tick`:

```
world calendar: 10 machines to start, 67 entries after 64 ticks, 116 turns, 116 looks; a scan would be 4288
```

- **Zero wake-ups through the world's own tick**: `wakes() == 0` over 64 ticks of a world that ran
  **116 turns**; `looked() == 116 == Σ (block_ticks_ran + fluid_ticks_ran)` — the wheel materialised
  an entry exactly when it came due, never to find out. `consulted() == 2 × 64`: two columns a tick.
  A scan of the same world is `67 × 64 = 4288` looks, and the test prints both numbers.
- **One edit at a named cell wakes exactly the entry naming it**: `player_edit(cell, stone)` returns
  `[handle]` for the handle `machine_handle(cell, Block(FallingBlock))` reports, `wakes() == 1`, and
  the woken entry's deps name that cell.
- **A stranger's edit wakes none**: a cell with no machine, in the *same* `16³` section, returns
  `[]` and leaves `wakes()` at zero — so the index had to reject it rather than never have heard of
  it.
- **A machine that re-schedules keeps one entry**: a water source turns repeatedly over 48 ticks and
  every `machine_handle` answer is the same handle.
- **The columns are the jar's phases and a tie is the scheduling order**: two turns due on one tick
  drain in scheduling order, blocks before fluid, and a second request for an owed machine is
  refused whatever its delay.

## 4. The primitive hunt's red, taken

`clock_wheel_witness::an_interval_an_amplifier_zeroed_is_not_a_gait` failed under `--release` at the
base commit: `Certificate::gait` guarded a zero period with `debug_assert!`, so the shipped binary
built the one form it cannot answer and `phase_of` then took `(t - first) % period`. The guard is
now `assert!` — refused in every profile — because a zero period is a caller's defect
(`base >> amplifier` reaching 0 means "every tick", i.e. no period, which is
`Certificate::nothing`), not a runtime condition. No caller passes 0 (`items::rest_entry` uses 2/4/40,
`effects::period_derived` clamps with `.max(1)`). Verified: `cargo test --release -p law --test
clock_wheel_witness` → 7/7, and the same 7/7 debug.

The two remaining `debug_assert!`s in `certificate.rs` (`new`'s ascending crossings and its horizon
bound) are **not** fixed here: they are reachable only from a generator that hands over unsorted or
out-of-horizon crosses, they do not divide by anything, and making them always-on is a change to
every placer's cost. Named as the same shape, left for the lane that owns the generators.

## 5. Cross-lane edits, for the merge

- `items.rs`, `effects.rs`: `impl Kind` for `RestCause` (pickup `0` < gait `1` < merge `2` <
  despawn `3`, the order you gave) and for `PeriodCause` (`0`). `w11/ties-repair` was **red** at
  `cargo test -p law --test certificates` without them; that is not my lane's doing and is worth a
  look at the source branch.
- `tests/clock_wheel_witness.rs`: `impl Kind for Site` in the law's call order (`0..7`).
- `tests/sensors_witness.rs`: `a_re_armed_deadline_has_nowhere_to_go` measured two wheel gaps — a
  slot that never empties and no way to replace an entry. Both are now closed by `renew` and the
  spent-entry rule, so its last three lines assert the closure instead of the gap. The test's spine
  (a re-armed `Until::Timer` still fires twice, because `place` appends and the sensor lane has not
  adopted `renew`) is unchanged.

## 6. What I refused, and what is not done

- **I did not make a cell machine a `Gait`.** No machine in this world is periodic yet: every turn
  is decided at the previous turn, and the fluid's delay is computed at each turn
  (`spread_delay`). A gait would be a claim the jar does not make. The form is there for the first
  machine that truly repeats (a redstone clock, a crop's wait) — `clock_wheel_witness` already pins
  that a gait rests.
- **I did not delete `LevelTicks`.** It is the jar's own structure with its own witness rows, and
  deleting a witness table is not this lane's to do. It has no user in the world now; that is the
  named next deletion.
- **I did not touch the map.** No witness row moved: the `jar`, `sensors`, `piston`, `fluid_flow`,
  `rail_wire`, `portal_wire`, `items_law`, `env_damage`, `fire`, `growth`, `certificate`,
  `certificates`, `clock_wheel` suites are green, and `cargo test -p law` is green in full.
- **Not measured**: the world tick's cost in µs. `perf_core` is `#[ignore]`d and pins the *player*
  tick, which this lane does not touch. The cost claim made here is structural and counted
  (`consulted == 2 × ticks`, `looked == turns`), not timed.
- **Not claimed**: that `Wheel::renew`'s removal from the column is sub-linear. `Wheel::insert_at` is
  still a linear scan over the due prefix (its own doc says so), so a world with a large active
  front pays that per schedule and per renewal. Storing the key in the column (`Vec<(CertKey, u32)>`)
  makes it a binary search; it is not done here because the `ties` key is four slots of `i64` and
  that re-shape belongs with it.

## 7. The one thing the integrator must know

`engine/law/tests/world_calendar.rs` is the first test in the law that asserts **the world** does no
per-entry work. Any future machine added to `sim.rs` must go through `schedule_turn` and be run from
`step_tick`'s two `due_class_into` calls, or the ratio it prints stops meaning anything: `looked ==
Σ turns` is the assertion, and a driver that scans passes `wakes() == 0` and fails this.

The yardstick line has moved and I did not paste it into `README.md`/`map/now.md` (neither is mine):

```
law 39503 lines with the tests (20934 code, 18569 test), 105 files; judged 3636 of 24724 (14.7%); witnesses 11414 rows in 85 tables, floor 11414, 67 count-protected
```

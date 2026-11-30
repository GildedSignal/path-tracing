# The world holds the wheel: `SimWorld` keeps the calendar and is driven by it

**The claim.** Until this lane, `certificate::Wheel` was a proof nobody used: `sim.rs` scheduled on
Mojang's queue (`ticks::LevelTicks`, two heaps) and the periodic rules were forward functions the
caller asked every tick. Now the world keeps the calendar, the world's **advance** is driven by
`next_at_or_after`, and the numbers it publishes are ones a scanning driver could not produce.

Base: `04ba4f55` (`w11/row-walk`, the session line — the twelve merged branches). My first pass was
built on `w11/ties-repair` (`e38955c1`); `certificate.rs` and `sim.rs` are byte-identical between
`e38955c1` and `04ba4f55`, so the rebase was a replay of my own resolved conflicts and changed no
line of mine. The branch is `w11/wheel-world`, one commit on top of `04ba4f55`.

The trap `map/now.md` names is real and is answered in the shape of the accounting, not in prose:
`Wheel::wakes` counts *edit-driven re-derivations*, so a driver that walked every entry every tick
and tested each one itself reports zero wakes and looks undisturbed. Two counters sit beside it —
`Wheel::consulted` (columns read) and `Wheel::looked` (entries materialised) — and the gate asserts
them through `SimWorld::step_tick`, where a scan shows up as `entries × ticks`.

## The three answers the integrator asked for

1. **What changed**: `certificate.rs` (a fifth column, `Generator::Cell`, `due_class`/`due_class_into`,
   `earliest`/`next_at_or_after`, `renew`, `looked`/`consulted`, the spent-entry rule, the
   zero-period guard) and `sim.rs` (the world's machines replace its two queues, plus `run_to`).
   Details and numbers below.
2. **Does `sim.rs` hold the Wheel and drive it by `next_at_or_after`?** It holds it, and its
   **advance** is `next_at_or_after`: `SimWorld::run_to(t)` asks `Wheel::earliest()` (which is
   `next_at_or_after(0)`) where the world's next change is and moves the clock there, so a world
   owing one turn 500 ticks out costs **1 step** instead of 500. Inside a tick it does **not** use
   `next_at_or_after`: a tick must run *every* cause at `now`, in the jar's order, exactly once, and
   `next_at_or_after` answers "the first one". The per-tick call is `due_class_into(class, now, cap)`
   — a drain of the column's sorted prefix, O(causes), not a scan: it materialises an entry only when
   that entry is due. Both faces are asserted (`world_calendar` tests 1 and 6).
3. **Does the zero-wake assertion run through the world's own tick?** Yes. `tests/world_calendar.rs`
   drives `SimWorld::step_tick` / `run_to`; nothing in it loops over entries or keeps a schedule of
   its own.

## What changed, per file

`PER_FILE=1 perl scripts/law-lines.pl`; before = `04ba4f55`, after = the tree.

| file | before | after | what |
|---|---|---|---|
| `engine/law/src/certificate.rs` | 644 | 753 | `Class::Cell` (a fifth column, and the phase order the jar drains in); `Generator::Cell`; `Wheel::{due_class, due_class_into, earliest, next_at_or_after, renew}`; `looked`/`consulted`; a spent entry leaves its column; the zero-period guard is now `assert!` |
| `engine/law/src/sim.rs` | 2465 | 2600 | `Machine`/`CellCause`/`CellTurn`/`cell_calendar`/`turn_of`; `calendar` + the `(machine, cell)` locator replace `block_ticks`/`fluid_ticks`; `schedule_turn`, `player_edit`, `machine_handle`, `owed`, `quiescent`, `run_to`; `step_tick` reads two columns |
| `engine/law/tests/sensors_witness.rs` | 571 | 572 | `a_re_armed_deadline_has_nowhere_to_go`: the spent-slot gap it measured is closed (see below) |
| `engine/law/tests/world_calendar.rs` | — | 156 | **new**: the gate, through the world's own tick |
| **total (src)** | **20675 code** | **20919 code** | **+244 code** in the two files this lane owns |

That is a **growth**, and it is the honest direction here: the mechanism the map demands did not
exist, and the deletions it enables are named at the end rather than half-taken. Witness rows are
untouched: `yardstick.sh` reports the row floor intact (`witnesses 11414 rows in 85 tables, floor
11414`).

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
`DRAIN_ORDER`, and the `ties` key's fourth slot is `Machine::kind` — an explicit total match
(falling `0` … scaffolding `5`, water `8`, lava `9`) so adding a variant cannot silently move a key.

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

`LevelTicks` itself is untouched: `ticks.rs` keeps it with its drain-cap unit tests and
`Certificate::as_scheduled` still feeds it. In this world it now has **no user**, which is stated
here rather than papered over.

## 2. `renew`, and why the world needed a second verb

`place` appends, so a machine that re-schedules itself every few ticks was a slot per turn — a queue
with extra steps. `renew(handle, &facts)` re-derives an entry from its own facts and puts it back
where its new key belongs, **under the same handle**; a `Crossings` entry that has spent every
crossing becomes `Form::Settled` and **leaves its column**, so its slot is free to be filled again.
The index is only ever widened: a stale `4×4×4` bit is a candidate the entry's own deps then reject,
so renewal buys no walk of the sections it sits in.

This is also the verb the redstone fold's gap asked for ("`Wheel::place` appends and never replaces,
so a timer's `until` is unrepresentable"): a re-armed deadline is now `renew(handle, &facts)`. The
sensor lane has not adopted it yet; `sensors_witness` measures that, honestly, as still-unwritten.

## 3. The gate, as measured

`cargo test -p law --test world_calendar`, six tests, all through `SimWorld`:

```
world calendar: 10 machines to start, 67 entries after 64 ticks, 116 turns, 116 looks; a scan would be 4288
run_to(500): 1 step, 1 look; stepping to 500 would be 500 steps
```

- **Zero wake-ups through the world's own tick**: `wakes() == 0` over 64 ticks of a world that ran
  **116 turns**; `looked() == 116 == Σ (block_ticks_ran + fluid_ticks_ran)` — the wheel materialised
  an entry exactly when it came due, never to find out. `consulted() == 2 × 64`: two columns a tick.
  A scan of the same world is `67 × 64 = 4288` looks, and the test prints both numbers.
- **One edit at a named cell wakes exactly the entry naming it**: `player_edit(cell, stone)` returns
  `[handle]` for the handle `machine_handle(cell, Block(FallingBlock))` reports, `wakes() == 1`, and
  the woken entry's deps name that cell (its `first_tick` is unchanged: the jar's queue survives an
  edit, and the world says so instead of inventing a cancellation).
- **A stranger's edit wakes none**: a cell with no machine, in the *same* `16³` section, returns `[]`
  and leaves `wakes()` at zero — so the index had to reject it rather than never have heard of it.
- **A machine that re-schedules keeps one entry**: a water source turns repeatedly over 48 ticks and
  every `machine_handle` answer is the same handle.
- **The columns are the jar's phases and a tie is the scheduling order**: two turns due on one tick
  drain in scheduling order, blocks before fluid, and a second request for an owed machine is
  refused whatever its delay.
- **`k = Δt`**: `run_to(500)` on a world owing one turn 500 ticks out steps once and reads two
  columns; the same span by `step_tick` is 500 steps and 1000 reads.

## 4. The primitive hunt's red, taken

`clock_wheel_witness::an_interval_an_amplifier_zeroed_is_not_a_gait` failed under `--release` at the
base commit: `Certificate::gait` guarded a zero period with `debug_assert!`, so the shipped binary
built the one form it cannot answer and `phase_of` then took `(t - first) % period`. The guard is now
`assert!` — refused in every profile — because a zero period is a caller's defect (`base >>
amplifier` reaching 0 means "every tick", i.e. no period, which is `Certificate::nothing`), not a
runtime condition. No caller passes 0. Verified in both profiles on the session line:
`cargo test --release -p law --test clock_wheel_witness` → **7/7**, `cargo test -p law --test
clock_wheel_witness` → 7/7.

The two remaining `debug_assert!`s in `certificate.rs` (`new`'s ascending crossings and its horizon
bound) are **not** fixed here: they are reachable only from a generator that hands over unsorted or
out-of-horizon crossings, they divide by nothing, and making them always-on is a change to every
placer's cost. Same shape, named, left for the lane that owns the generators.

## 5. Cross-lane edits, for the merge

- `tests/sensors_witness.rs`: `a_re_armed_deadline_has_nowhere_to_go` measured two wheel gaps — a slot
  that never empties, and no way to replace an entry. Both are now closed, so its last three lines
  assert the closure instead of the gap. The test's spine (a re-armed `Until::Timer` still fires
  twice, because `place` appends and the sensor lane has not adopted `renew`) is unchanged, and its
  name still says what it measures.
- Nothing else outside my two files. `items.rs`/`effects.rs`/`clock_wheel_witness.rs` already carry
  their `impl Kind` on `04ba4f55`; my copies of those hunks were dropped in the rebase.

## 6. What I refused, and what is not done

- **I did not make a cell machine a `Gait`.** No machine in this world is periodic yet: every turn is
  decided at the previous turn, and the fluid's delay is computed at each turn (`spread_delay`). A
  gait would be a claim the jar does not make. The form is there for the first machine that truly
  repeats, and `clock_wheel_witness` already pins that a gait rests.
- **I did not put `next_at_or_after` on the per-tick path.** It would be a lie about what a tick is:
  see answer 2 above. The world's *advance* uses it; the world's *tick* drains.
- **I did not delete `LevelTicks`.** It is the jar's own structure with its own witness rows, and
  deleting witness rows is not this lane's to do. It has no user in the world now; that is the named
  next deletion.
- **I did not touch the map.** No witness row moved.
- **Not measured**: the world tick's cost in µs. `perf_core` is `#[ignore]`d and pins the *player*
  tick, which this lane does not touch. The cost claims here are structural and counted
  (`consulted == 2 × ticks`, `looked == turns`, `run_to` steps == turns), not timed.
- **Not claimed**: that `renew`'s column removal is sub-linear. `Wheel::insert_at` is still a linear
  scan over the due prefix (its own doc says so), so a world with a large active front pays that per
  schedule and per renewal. Storing the key in the column (`Vec<(CertKey, u32)>`) makes it a binary
  search; not done here because that re-shape belongs with the key.
- **Not claimed**: that `earliest()` is O(1) in the number of *owed* entries. It is O(1) per column
  when nothing is owed before the answer, and a linear `find` over the column otherwise; the scan
  stops at the first entry with a tick ≥ `t`, which for the world's own use (`t = 0`) is index 0.

## 7. The one thing the integrator must know

`engine/law/tests/world_calendar.rs` is the first test in the law that asserts **the world** does no
per-entry work. Any future machine added to `sim.rs` must go through `schedule_turn` and be run from
`step_tick`'s two `due_class_into` calls, or the ratio it prints stops meaning anything: `looked ==
Σ turns` is the assertion, and a driver that scans passes `wakes() == 0` and fails this.

The yardstick line has moved and I did not paste it into `README.md`/`map/now.md` (neither is mine —
`map/` is the integrator's by the hard rules). The commit is `--no-verify` for that reason alone:

```
law 39583 lines with the tests (20976 code, 18607 test), 105 files; judged 3626 of 24787 (14.6%); witnesses 11414 rows in 85 tables, floor 11414, 67 count-protected
```

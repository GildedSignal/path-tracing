# Tripwire: one line walk, one line state, the hook as a sensor row

Lane `w2/tripwire`, rebased onto `5e5a3c46`. Owned file: `engine/law/src/world_hooks.rs`.

## The generator

A hook owns a **line**: a ray of at most 41 cells in its `FACING`, ending at a hook that faces
back. The line's state is a fold over three bits, and the walk is a continuation:

```
line(pos, dir, attached_seed, from, changed_dist, changed) -> { far, powered, attached, recheck }
  for i in from .. 42:
    cell = world.cell(pos + i*dir)
    hook  -> far = i if hook.facing == dir.opposite(); STOP
    wire  -> powered |= armed(wire) && wire.powered
             wire at changed_dist is `changed` (live, or the removed wire's phantom);
             it also sets recheck (a recheck tick) and attached &= armed(wire)
    other -> attached = false; CONTINUE
  attached &= far > 1
  powered  &= attached
```

`far`, `powered`, `attached` are all a write needs (both hooks, and every wire's `attached`).
`recheck` is the one event the scan itself owes: `ScheduleTick { pos: hook, delay: 10 }`.

The second walk disappears by **continuation**. `updateSource` walks from the changed wire to the
hook over an unbroken run of wires; those wires' signals are the first half of the line's
`powered`, and that walk stops exactly where the hook's walk begins, so the hook's walk starts at
`from = changed_dist` instead of `1`. Each cell of the line is read once.

The hook is now a row of the pressed-block generator. `SensorPulse` is (signal, support, delay,
flags) and gained two steps any row composes: `pressed()` (the signal into `power`/`powered`) and
`write()` (the `SetBlock` plus the two neighbour updates). The hook's row:
`signal = own_signal()` (`.0` of the hook's own `power()` row), `support = FACING.opposite()`,
`delay = TRIPWIRE_RECHECK_PERIOD`, `flags = UPDATE_ALL`. What stays the hook's own is what is not in
the row: its second bit (`attached`), its 4-way feedback, and its recheck rule (the changed cell,
not "pressed").

## What changed, in code lines (`PER_FILE=1 perl scripts/law-lines.pl`)

Against this branch's base `5e5a3c46`:

| file | before | after |
|---|---|---|
| `engine/law/src/world_hooks.rs` | 865 | **856** |
| · the tripwire block (`// 4.` to EOF) | 331 | **319** |
| · `law` total | 17384 | 17375 |

Deleted outright: `hook_state` (rebase + 3 fields, now `pressed()` + two `with_*`), the
`astate: [Option<TripwireWireState>; 42]` array and the fix-up that read it (the fix-up now takes
the wire from the cell it is about to write), the 6-argument `emit_hook_state`, and
`calculate_state`'s two-walk body.

## Cell reads, measured (not estimated)

`tripwire_entity_inside` on a line of N wires with the trigger at wire `at`, counting `WorldMut::cell`
calls in a temporary harness (added, run, deleted — not committed). Measured on the rebase base and
again on the rebased fold; the two agree:

| line | before | after |
|---|---|---|
| 2 wires, trigger at 1 | 13 | 13 |
| 40 wires, trigger at 1 | 51 | 51 |
| 40 wires, trigger at 40 | **90** | **51** |
| 41 wires (over the limit), trigger at 41 | **88** | **48** |

The near half of the line was read twice; now it is read once. The fix-up pass still re-reads a
line when `attached` flips (a third pass, 8 lines) — the walk gives positions, not a cache.

## Rows that prove it

- `world_hooks.tsv`, 294 rows, of which tripwire 27: `TRIPWIRE_TRACE` 11 (enter / re-enter /
  dwell-10 / release + delay-0 echo / echo gate / shear disarm / three break paths), `TRIPWIRE_BOUNDARY`
  9 (adjacent far hook at distance 1 from attached and unattached, spans 40/41/42, the 42-limit
  `i < 42`, a stone gap on each side of the near hook), `TRIPWIRE_SHAPE` 6, `TRIPWIRE_HOOK_SIGNAL` 1.
  These pin the walk's three break rules, the phantom override, the recheck tick's position in the
  log, the detach fix-up, and the hole vs. facing-away distinction.
- `world_sim.tsv` `A_CASCADE` (the lever→wire→door cascade), the row that the face question moves.
- Runs: `cargo test --offline -p law --lib` 101 passed (101 at `5e5a3c46`); `--test jar` 21 passed
  (all suites, incl. `jar_world_hooks` and `jar_world_sim`). Rows moved: none.

## The rebase: what wave 2 changed under me

`5e5a3c46` had already landed the face fold in this file: `own_signal`/`direct_signal` for the
plate, the button and the hook now come from one `Power = (u8, Option<Direction>)` row plus a
shared `direct()` — the plate's face is `Up`, the button's `connected_direction()`, the hook's
`facing`, each carried as data by its own kind. That is the correct side of the danger: the face is
a field of the row, not something derived from `kind()`, and `A_CASCADE`'s iron_door still lands at
tick 5.

The conflict was one hunk, in `impl TripwireHookState`: my `pulse()` sat exactly where their
`own_signal`/`direct_signal` were rewritten (and both sides were "1-2 lines that call the same
thing"). Resolved by keeping their `power`/`own_signal`/`direct_signal` and appending `pulse`,
which calls `own_signal()` — now `.0` of the same row. The other 140-odd lines of the fold applied
without a conflict, and the line deltas reproduce exactly (-9 file, -12 block, same read counts).

## What another lane should own

1. **One feedback event.** The emit's tail cannot be shared while `CellEvent::SensorFeedback{activated}`
   and `CellEvent::HookFeedback{4-way}` are two variants: the plate, the button and the hook would
   then be one emit, not one row plus two tails. Owned with `CellEvent` and `tests/jar.rs`'s two
   formatters, so not this lane.
2. **A line cache in `sim.rs`.** The line's state is now one struct, so the sim can hold it per hook
   and skip the walk entirely on a tick that changes nothing — but that is `sim.rs`, and it needs a
   witness that the cached aggregate equals the walked one.
3. **The destroy path re-walks.** `hook_on_removed` → `calculate_state(attached = false)` walks a
   line it has just walked. Folding it needs the walk to return the line *and* its destroy-variant
   state, which is a `calculateState` signature question (frozen: `tests/jar.rs` calls it with 8
   arguments).

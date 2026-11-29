# Redstone tick answers: one `write + schedule`, and the cast goes

**Owned file:** `engine/law/src/redstone.rs` (plus the four decoder lines in `engine/law/tests/jar.rs`
that the fold needs; no row in `tests/data/` changed). **Landed:** `Tick`, and `tick_priority_value` gone.

## The generator

A delayed block tick answers with two things, and nothing else: the state write it performs and the
one tick it schedules. `Delay` is already the scheduled entry (the previous lane's row), so the answer
is that row plus its write:

```rust
/// A delayed block tick's answer: the state it writes and the one tick it schedules —
/// `setBlock(..., flags = 2)` beside `LevelTicks.schedule(now + ticks, priority)`.
pub struct Tick {
    pub write: Option<bool>,
    pub schedule: Option<Delay>,
}

impl Tick {
    pub const IDLE: Tick = Tick { write: None, schedule: None };
    pub const fn set(write: bool, schedule: Option<Delay>) -> Tick { Tick { write: Some(write), schedule } }
}

/// `Option<Delay>` from its guard: the entry exists only when the row fires.
const fn scheduled(fires: bool, delay: Delay) -> Option<Delay> { if fires { Some(delay) } else { None } }
```

`bool::then_some` is not a `const fn` on this toolchain (`E0658`), which is why the guard is a named
`const fn` and not a method call. Every rule is now that row:

| rule | before | after |
|---|---|---|
| `diode_tick` | `DiodeTick` (9) + guard and 4-arm `match` on `(powered, should_turn_on)` (21) | one guard `locked \|\| (powered && should_turn_on)`, then `Tick::set(!powered, scheduled(!powered && !should_turn_on, (game_delay, VeryHigh)))` (12) |
| `observer_tick` | `ObserverTick` (5) + if/else (8) | `Tick::set(!powered, scheduled(!powered, OBSERVER))` (4) |
| `dispenser_neighbor_changed` | `DispenserEdge` (6) + 3-arm `match` (13) | `if powered == triggered { Tick::IDLE }` then `Tick::set(powered, scheduled(powered, DISPENSER))` (12) |
| `tick_priority_value` | `priority as i32` behind a name (4) | gone; the row asserts `p as i32` |
| `Tick` + `Tick::set`/`IDLE` + `scheduled` | — | the one row the three stand on (12 + 4) |
| `diode_neighbor_schedule`, `observer_arms`, `TorchTick.restart_after` | `Option<(i32, TickPriority)>` | `Option<Delay>` (same type, one spelling) |

Those regions measure **66 code lines before, 44 after** (per-item counts with
`perl scripts/law-lines.pl`-style counting: non-blank, non-comment).

Three case enums and their guards are one row. `IgnoredLocked` was not a case either: a dropped tick
writes nothing and schedules nothing, which is `Tick::IDLE`, the same value as `NoChange`.

**One thing the fold found.** The tick rule's no-change guard is `powered && should_turn_on`, *not*
`powered == should_turn_on`, which is `diode_neighbor_schedule`'s guard one function above. My first
attempt used the `==` form and `REPEATER_TICK` row 237 (`0 0 0 1 1 6:-2`, the pulse-hold) caught it:
`left: Tick { write: None, schedule: None }`, `right: Tick { write: Some(true), schedule: Some((6, VeryHigh)) }`.
Two rules, two guards, one row apart. Second attempt (the `&&` form) is green.

## Lines (`PER_FILE=1 perl scripts/law-lines.pl engine/law/src/redstone.rs`)

`343 -> 321` code lines, raw (`478 -> 454` total): **−22**. Formatted (`rustfmt --edition 2024`):
`351 -> 333`, **−18** — the tuple rows and the one-line `Tick` literals are what rustfmt re-explodes.
The file is not rustfmt-clean at base either (`signal_on_face` is 103 columns), so I kept the file's
own style rather than reformat a file I would then have to grow.

## Rows run (all unchanged, bit for bit)

`cargo test --offline -p law` in this worktree: **lib 99, jar 21, replay 31, doctests 2 — all green**,
same counts as the base commit, no new warning (`law` (lib) keeps its one pre-existing
`codec_proof.rs` dead-field warning).

The two redstone suites, unchanged rows: `jar_cauldron_and_redstone` and `jar_projectiles_and_redstone`
ok. Rows behind them that this fold touches directly: `TICK_PRIORITY` 4, `REPEATER_TICK` 8,
`OBSERVER_TICK` 2, `DISPENSER_NEIGHBOR` 8; untouched but in the same tests: `REPEATER_NEIGHBOR` 32,
`REPEATER_DELAY` 4, `OBSERVER_ARMS` 16, `TORCH_CONST` 1, `TORCH_SIG` 18, `TORCH_STEP` 18,
`COMP_PRIO` 1, `COMP_MATH` 50, `COMP_CONTAINER` 7, `BULB` 8, and the 546 `projectiles_redstone` /
325 `cauldron_redstone` wire rows. The yardstick reports the same `witnesses 9119 rows in 19 tables`.

## The four decoder lines in `tests/jar.rs` (authorised, asked and granted)

The rows are data; the decoder that turns a row into an expected value spelled the three enums out by
variant name, so it pinned the representation (principles 21). Every row still passes through its own
columns, nothing is hard-coded:

```rust
// REPEATER_TICK      let expected = Tick { write: exp_updated.then_some(exp_powered), schedule: exp_held };
// OBSERVER_TICK      let expected = Tick { write: Some(exp_powered), schedule: exp_sched };
// DISPENSER_NEIGHBOR let expected = Tick { write: exp_upd.then_some(exp_trig), schedule: exp_sched };
// TICK_PRIORITY      assert_eq!(p as i32, exp, ...)
```

`4 insertions, 22 deletions` there. The old decoders' `panic!` arms are gone with them: a column
combination the fold cannot express is now a failed row instead of a comment in a `match`.

## Found, for other owners

- **`TorchTick` is the same shape, minus one field.** `lit` is the write and `restart_after` is the
  schedule; `burnt_out` equals `restart_after.is_some()` on all 18 `TORCH_STEP` rows — but exactly
  **one** row (38, `... 160 8`) has `burnt_out=1`, so that correlation is witnessed once, and
  `BURNT_OUT` is a blockstate write of its own. Worth `Tick` + ~6 lines, but it wants a row that makes
  burnout bind without a restart (or a decision that the two are one fact). `TorchTick.lit/burnt_out/
  restart_after` is read by name in `TORCH_STEP`.
- **`tick_priority_value` was the last hand-written `TickPriority` accessor**; `ComparatorBlock`'s
  `shouldPrioritize` priority is the `COMPARATOR[..].1` row, so `TickPriority` now reaches the law only
  as `as i32` in the row and as a field of `Delay`.
- **The wire arithmetic is still three spellings** and I did not touch it: `signal_on_face` (a wire's
  signal on its queried face), `torch::wall_get_signal` (the same lattice with the opposite polarity —
  a torch answers on every face *but* its own), and `daylight::update_signal_strength` (a 0..=15 value
  from a bool-ish brightness). `torch::standing_get_signal` and `torch::get_direct_signal` both reduce to
  one `wall_get_signal` call (`wall_facing.unwrap_or(Direction::Up)`, since a standing torch's blanking
  face is Up): that is ~7 lines in `redstone.rs` alone, with `TORCH_SIG` 18 rows as the whole risk.
- **`comparator::container_analog_from_fill` has no caller outside this file** (one call, from
  `container_analog_from_slots`): inlining it is ~4 more lines, `COMP_CONTAINER` 7 rows the whole risk.
  I left both of those unlands because the lane's brief was the tick answers, not the wire.
- **Nothing in the crate calls `diode_tick` / `observer_tick` / `dispenser_neighbor_changed`
  except `tests/jar.rs`** (unchanged from the previous lane's finding). Each `BlockTickKind` dispatch in
  `sim.rs` is now literally `let Tick { write, schedule } = ROW;`.

## Riskiest thing touched

The diode guard. `REPEATER_TICK`'s 8 rows are the only thing that separates the tick rule's
`powered && should_turn_on` from `diode_neighbor_schedule`'s `powered == should_turn_on` — 8 rows, and
my first attempt at exactly that distinction failed on row 237 before I had committed anything.
Second-riskiest: the four `tests/jar.rs` decoder lines, which are harness, not witness — a fold that
had moved a value would show up as a failed row, not a silently weaker comparison, because every
expected value still comes from its own row's columns.

## Branches

`w2/redstone2` on worktree `D:/path-tracing-wt/w2-redstone2`, three commits:

1. `redstone: carry the (delay, priority) table as this lane's base` — the redstonedelays landing was
   uncommitted in the session tree, so HEAD 3cf0589 does not carry the premise this lane starts from.
   Taken verbatim (`351 -> 343`).
2. `redstone: a delayed block tick's answer is one write and one schedule` — this fold (`343 -> 321`).
3. `jobs: redstone2's per-item line counts, measured` — this report's table.

`map/now.md` and `README.md`: only the yardstick quote moved (`17567 -> 17537` code, `26272 -> 26254`
raw), because the commit hook fails when either doc disagrees with `scripts/yardstick.sh`. No prose
changed. If the integrator would rather own that line, it is the only `map/` edit in the branch.

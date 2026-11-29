# Redstone delays: one row, one call

**Owned file:** `engine/law/src/redstone.rs`. **Landed:** the (delay, priority) table.

## The generator

A delayed block tick is a row, and a row is the scheduled entry itself:

```rust
/// One scheduling law: a delayed block tick is a delay in game ticks and the priority its queue
/// entry drains at — `LevelTicks.schedule(now + ticks, priority)`.
pub type Delay = (i32, TickPriority);

pub const OBSERVER: Delay = (2, TickPriority::Normal);
pub const DISPENSER: Delay = (4, TickPriority::Normal);
pub const COMPARATOR: [Delay; 2] = [(2, TickPriority::Normal), (2, TickPriority::High)];
pub const TORCH: Delay = (2, TickPriority::Normal);
pub const TORCH_RESTART: Delay = (160, TickPriority::Normal);

/// `DiodeBlock.checkTickOnNeighbor`'s priority: `prioritize` beats `powered` beats the default.
pub const DIODE_PRIORITY: [[TickPriority; 2]; 2] = [
    [TickPriority::High, TickPriority::VeryHigh],
    [TickPriority::ExtremelyHigh, TickPriority::ExtremelyHigh],
];
```

Every rule is now a row read, and no rule carries a delay of its own:

| rule | before | after |
|---|---|---|
| `diode_neighbor_schedule` | `if prioritize {ExtremelyHigh} else if powered {VeryHigh} else {High}` (7 lines) | `DIODE_PRIORITY[prioritize][powered]` (1) |
| `diode_tick` (pulse-hold) | `(game_delay, VeryHigh)` | unchanged — its delay is the repeater's setting; the row's priority is the one constant |
| `observer_arms` / `observer_tick` | `(2, Normal)` and `off_after: 2` | `OBSERVER` and `OBSERVER.0` |
| `dispenser_neighbor_changed` | `dispense_after: 4` | `DISPENSER.0` |
| `torch::TOGGLE_DELAY` / `RESTART_DELAY` | `2` / `160`, each spelled twice | `TORCH.0` / `TORCH_RESTART.0` |
| `torch::tick` restart | 5-line if/else on `(RESTART_DELAY, Normal)` | `burnt_out.then_some(TORCH_RESTART)` (1) |
| `comparator::DELAY` / `priority` | `2` + 5-line `HIGH`/`NORMAL` branch | `COMPARATOR[0].0` / `COMPARATOR[should_prioritize].1` |
| `torch::standing_get_signal` | its own `if query == Up {0} else {own}` | `wall_get_signal(lit, Direction::Up, query_dir)` — one face rule |
| `torch::own_signal`, `copper_bulb::analog_output` | `if lit {15} else {0}` twice more | `binary_signal(lit) as i32` |

Four facts that were spelled twice (observer 2, torch 2, torch 160, comparator 2/priority) are now one row each.

## Lines (measured, `PER_FILE=1 perl scripts/law-lines.pl engine/law/src/redstone.rs`)

`351 → 343` code lines, raw. After `rustfmt --edition 2024`: `351 → 347`, because rustfmt
(`struct_lit_width = 18`) re-explodes the two one-line enum payloads the file already had, and it
would explode any `Delay { .. }` struct literal — which is why the row is a tuple and not a struct:
a `pub struct Delay { ticks, priority }` version measured 397 lines formatted, +46 against HEAD.

The five-rule region (HEAD `26-166`, 105 code lines) is now 113: the rows cost 10, and the rules
that live in it lost 6 (the precedence chain). The other −14 came from the comparator, the torch
restart branch and the torch's face rule, which sit below the region.

## Rows run (all unchanged, bit for bit)

`cd engine && cargo test --offline -p law --test jar redstone` → `jar_cauldron_and_redstone`,
`jar_projectiles_and_redstone` ok. Whole `-p law`: lib 99, jar 21, replay 31, doctests 2 — all ok.
Row counts behind those two tests: `TICK_PRIORITY` 4, `REPEATER_DELAY` 4, `REPEATER_NEIGHBOR` 32,
`REPEATER_TICK` 8, `OBSERVER_ARMS` 16, `OBSERVER_TICK` 2, `DISPENSER_NEIGHBOR` 8, `TORCH_CONST` 1,
`TORCH_SIG` 18, `TORCH_STEP` 18, `COMP_PRIO` 1, `COMP_MATH` 50, `COMP_CONTAINER` 7, `BULB` 8.

**Not run in this worktree.** The shared tree does not compile while other waves are mid-edit
(`fluid.rs`, `items.rs`, `effects.rs`, `player.rs`, `shapes.rs`, `ticks.rs`, `world.rs`, `lib.rs`,
`basis/sweep.rs` are modified and broken at the time of writing: `E0428` triple definitions in
`items.rs`, `E0599 own_height` from `fluid.rs`). I verified against `git archive HEAD` unpacked at
`D:/path-tracing-target/w2-redstonedelays/check` with only `engine/law/src/redstone.rs` replaced, my
own `CARGO_TARGET_DIR`, then re-ran the full suite. The integrator must re-run in-tree once those
waves land. `engine/law/tests/jar.rs` is also modified in the tree right now by one of them; its
redstone rows (`REPEATER_*`, `OBSERVER_*`, `DISPENSER_*`, `TORCH_*`, `TICK_PRIORITY`, `COMP_*`,
`BULB`) are untouched, so the API this file now answers is the committed one.

## Found, for other owners

- **The three case enums are the next 20 lines and need `tests/jar.rs`.** `DiodeTick` (9),
  `ObserverTick` (5), `DispenserEdge` (6) are one recurrence: a `POWERED`/`TRIGGERED` write plus
  `Option<Delay>`. The rows destructure them by variant name (`DiodeTick::TurnOn { held_off_after }`
  with `Option<(i32, TickPriority)>`), so `redstone.rs` alone cannot fold them. Re-point those rows
  at one `Tick { write: Option<bool>, schedule: Option<Delay> }` and ~40 lines go with the guards.
- **The table belongs in `basis`, next to `clock`.** `Delay` is the row shape for every scheduled
  tick, not a redstone fact: `ticks` (falling block 2, button, pressure plate) and `sim.rs`'s
  `schedule_block_tick_prio` take the same pair. Moving it to `basis/delay.rs` costs `redstone.rs`
  the 6 lines it now spends declaring rows and hands the shape to `fluid`, `piston` and `ticks`.
- **`target` 20/8 and `daylight` 20 are rows without a priority.** `target::ACTIVATION_TICKS_ARROWS`
  / `_OTHER` are pinned by `TARGET_CONST` as durations and no rule in `redstone.rs` schedules with
  them, so I did not invent a no-priority row for them: that variant should come with the first
  block that actually queues a tick without ranking it.
- **Nothing in the crate calls these rules** (grep: only `tests/jar.rs`). They are witness-only until
  `sim.rs` grows `BlockTickKind::Repeater/Observer/Dispenser/Torch/Comparator`; each dispatch there is
  then `let (delay, priority) = ROW;`.

## Riskiest thing touched

`then_some` on the torch restart. `torch::tick` is not a `const fn`, so it is legal, and
`burnt_out.then_some(TORCH_RESTART)` is the same `Option<(i32, TickPriority)>` the `TORCH_STEP 38 1 1 0 1 160 8` row
(burnt out, restart `160`) compares against. The second-riskiest is the
`standing_get_signal` fold: it relies on a standing torch's blanking face being `Direction::Up`,
which is `RedstoneTorchBlock`'s `FACING`; `TORCH_SIG`'s 12 standing rows and 6 wall rows pin it.

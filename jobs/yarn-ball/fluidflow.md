# One relaxation, with the order as data

Worktree `D:/path-tracing-wt/w6-fluid_flow`, branch `w6/fluid_flow`, base `2261fc29` (session HEAD).
Changes are in the working tree, uncommitted.

## The generator

A fluid cell is a bounded integer level with three marks (`amount` 0..=8, `falling`, `source`) and a
turn that reads its neighbourhood once and writes in a fixed order:

```
turn(kind, cell, around) =
  order: [ Contact, Settle, Down, Outward ]
    Contact  lava touching water above/beside, or soul soil under blue ice
             -> the cell becomes obsidian | cobblestone | basalt, and the turn ends
    Settle   cell is a source                     -> keeps its level
             2+ source neighbours && converts && below solid-or-same-source -> becomes a source
             fed from above                   -> full and falling
             else                             -> strongest side - drop_off, floored (0 = dries)
             (a dry cell ends the turn)
    Down     below takes this fluid              -> the below cell settles too, written below
    Outward  sides = the nearest-hole mask, ties in N,E,S,W order, replace filtered after
             downhill took it this turn          -> sides need 3 source neighbours
             else                                -> a source, or a blocked not-hole, spreads
             carried = falling ? 7 : amount - drop_off,   None writes nothing
  write shape per direction: lava into water -> stone (liquid block) | fizz; container -> waterlogged
  only for a water source; else the settled level.
```

The order is `fluid_flow::ORDER`, an array, so a later rule reads what an earlier one decided: the
settle decides whether the cell is a source before the outward gate reads `source`, and downhill
feeds the gate's 3-neighbour threshold. `Around`/`Neighbours` are the facts a caller answers once
(the law asks its cell query, never the world); `Turn` is what one turn writes.

## Files

| file | before | after |
|---|---|---|
| `engine/law/src/fluid.rs` | **348** | **103** |
| `engine/law/src/fluid_flow.rs` (new) | — | **318** |
| `engine/law/src/lib.rs` | 90 | 91 |
| `engine/law/tests/fluid_flow_witness.rs` (new) | — | test binary, 10 tests |
| `engine/law/tests/data/fluid_flow.tsv` (new) | — | **74 rows** |

`PER_FILE=1 perl scripts/law-lines.pl`: the crate went **17,352 → 17,426 (+74)**. `fluid.rs` holds
the quantity (`Amount`), the kind's parameters (`FlowKind`), the write vocabulary (`TargetCell`,
`SpreadWrite`, `LavaContact`) and a `pub use` block so `sim`, `basis::cell`, `perf_core` and
`tests/jar.rs` still reach the same names; `fluid_flow.rs` holds every rule that moves the level.
One line outside my files: `pub mod fluid_flow;` in `lib.rs` — a module that is not registered does
not exist, and the assignment names a top-level file.

**The +74 is the order's price and it has a named repayment.** About 24 of `fluid_flow`'s lines are
adapters that exist only because `sim` calls the rules one at a time (`get_new_liquid` 12,
`settle_amount` 5, `waterlogs` 4, `should_spread_liquid`'s flag 3). When a wave owns `sim.rs`, one
edit pays it back: build `Around` from the six queries `sim` already makes and call `relax` once.
That deletes those adapters (~24), the `pub use` block (4), the `Tail` of `sim`'s ladder
(`run_fluid_tick`'s if-chain, ~35) and `can_waterlog_container` (4) — about 67 lines, turning this
lane's +74 into −0. Splitting the port from the caller is what makes the first half grow the crate;
that is the one thing I would do differently.

## Rows

`cargo test --offline -p law` (target dir `D:/path-tracing-target/w6-fluid_flow`), all green:

| target | result |
|---|---|
| `--test fluid_flow_witness` (new) | **10 passed**, 74 rows |
| `--lib` (includes the moved maze test + the fluid constants test) | **102 passed** |
| `--test jar` (world_sim B_FLUID, A_CASCADE, D_FALL, the 21 amount rows) | **21 passed** |
| `--test replay` (the `rawAmount`/`rawFalling` snapshots) | **31 passed, 5 ignored** |
| `--perf_core` | 1 ignored (as before) |

One caveat, measured: a replay run started while three other cargo builds shared the machine failed
once, and the serialized re-run of the same binary passed 31/31 (389 s). `event_face` is the only
wall-clock judge in that binary (it compares `face_time`/`step_time` ratios and took over 60 s in
both runs), so it is the suspect; the failing run's detail is lost to the `tail` filter, so the test
is not named. Nothing in this lane changes replay: the law's fluid functions were moved, not changed
(§ "Nothing moved").

The families, one rule each: `SETTLE` 15 (source thresholds 1/2, converts, below-solid, fed, the
decrement, a source keeping its level), `SIDE` 10 (water/lava/fast-lava drop, the falling override
7), `GATE` 8 (downhill before outward, the 3-source rule), `MASK` 8 (nearest hole, ties N,E,S,W,
`can_replace` after selection, and the radius: one grid where water reaches a hole three steps east
and lava does not), `SHAPE` 10, `WATERLOG` 5, `CONTACT` 7, `TURN` 11 (whole turns: settle-then-gate,
downhill feeding the gate, no directions, a dry cell, a contact ending the turn, falling 7 vs lava
source 6).

**Where the rows come from.** They are *transcribed from the decompiled rules already cited in the
port* (bytecode ranges on each rule) and from the jar-witnessed `B_FLUID` walk 8→7→6→5 in
`world_sim.tsv` — no server run was made for this lane. Three rows were wrong when first written
and were fixed against the decompiled rule, not against the code: a `TURN` row expected `7:0` below
where the below cell's own strongest side was 0 (so it dries), a `CONTACT` row expected a conversion
from a water cell (water never converts), and a `TURN` row expected obsidian from a flowing lava
cell (obsidian needs a source). They are the honest deltas: expected against seen, fixed when seen.

## Is the crate's amount handling a second copy of the level arithmetic?

Three answers, measured.

**1. One dead copy: the level is computed on the write path and never read.**
`TargetCell::new_legacy_level` is read only to build `SpreadWrite::ReplaceFluid { legacy_level }`,
and `sim.rs:1480` matches that variant with `{ .. }`. So `new_legacy_level` (4 lines, plus `sim`'s
`legacy_level()` call) is a second copy of the level that no rule consumes. The patch is small but
it needs `sim.rs`: drop the field, make the variant a unit variant, and `sim`'s `TargetCell` loses
one line. It did **not** land here; `spread_write` still fills the payload.

**2. One live copy, folded: the decrement.** `side_amount` did `amount - drop_off` behind a `> 0`
gate; `get_new_liquid` did `max_neighbor - drop_off` behind `saturating_sub`; the level encode capped
with `8 - min(8, amount)`. All three are "the level minus a decay, floored". They are now one
`after_drop(amount, drop_off) -> Option<Amount>`, used by the carry and by the settle, with the level
encode's cap written as the same saturation (`8u8.saturating_sub(amount)`). What stays is the *two
absence conventions*: the carry says "nothing" with `None`, the settle says it with amount 0 because
`sim` tests `new_liquid.amount == 0`. That is a `sim.rs` decision too (`run_fluid_tick` lines
1511-1514), and the `fluid_flow_settle` rows pin the 0.

**3. Not a copy: the 4/9 cutoff.** `water_replaces_lava(height) >= 4/9` *is* level 4 of 8 seen
through `own_height`, and Mojang's `canBeReplacedWith` compares heights, so the float comparison is
the rule, not a duplicate of it. The waste is the caller: `sim.rs:1392` converts a level to a height
(`ex_cell.own_height()`) only to compare it against 4/9. `ex_cell.amount >= 4` is the same decision
on every reachable amount (the in-file test pins 1..=8), and it would let `water_replaces_lava` go
entirely (−4).

`Amount::legacy_level`/`basis::cell.rs:511` remain the only encode/decode pair of the level itself.
`from_legacy` is still not written, for the reason the last lane measured: its only caller is
`cell.rs:511`, and adding it here while that inline decode stays would be two decoders.

## Nothing moved

`relax` has no caller in the law yet, so the law itself runs exactly the arithmetic it ran before:
the rules moved between files and `should_spread_liquid` was rewritten from three early returns to
one `if/else if/else` with the same mapping (`!lava` -> none and keeps ticking; water -> obsidian
when the source, cobblestone otherwise and stops; soul soil under blue ice -> basalt and stops;
else -> none and keeps ticking). What changed on purpose: `side_amount`'s gate and
`get_new_liquid`'s floor are now one `after_drop` (proved identical by the SIDE/SETTLE rows), and
`slope_distance` (the unmemoized twin) is a test oracle instead of law (−33 law lines, the maze test
that judges the memoized search moved with it and still passes).

## Riskiest thing touched

The **order itself**, specifically that the settle feeds the outward gate. In `sim`, the spread reads
`fcell` *after* the level update, so a cell that becomes a source this tick spreads sideways under
the source rule, and a cell that dries writes nothing. My first `relax` read the cell as it arrived
and would have spread a source's 7 from a level-2 flowing cell and carried on after a dry settle —
both silent, because `world_sim.tsv` tags a cell `source:amount` and drops `falling`. Two `TURN` rows
(`settle-then-gate`, `a dry cell writes nothing`) exist for exactly that; they fail on the first
version.

## Handoffs

- `sim.rs`'s `run_fluid_tick` ladder → `relax` (the repayment above; also makes the two absence
  conventions one).
- `TargetCell::new_legacy_level` + `SpreadWrite::ReplaceFluid { legacy_level }` → delete (the dead
  copy).
- `water_replaces_lava` → `Amount::amount >= 4` at `sim.rs:1392` (the float round trip).
- `basis/cell.rs:487,511` → `fluid_flow`'s names and the `legacy()`/`from_legacy()` pair, when that
  file is in scope.
- `scripts/`: `law-lines.pl` reports the moved search's test oracle correctly (`slope_distance` is
  now `#[cfg(test)]` inside `fluid_flow`, and the maze test that judges the memoized search moved
  with it).

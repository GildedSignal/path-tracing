# Dedup item 12: the bounded decrement, and the two debts

Branch `w6/fluid_flow`, base `9a56d9f4`. The dedup lands in `fluid.rs` + `fluid_flow.rs`; the
`neighbor.rs` hunk and the `sim.rs` patch are written out below and **not applied** (other lanes own
those files).

## 1. Which form survives

```rust
/// `value - decay`, floored at 0 and capped at `cap`. Total on `u8`.
#[inline]
pub const fn relax_level(value: u8, decay: u8, cap: u8) -> u8 {
    // Rust has no `min` on integers in a `const fn` yet; this is the same cap as `.min(cap)`.
    let relaxed = value.saturating_sub(decay);
    if relaxed > cap { cap } else { relaxed }
}
```

The saturating-`u8`-plus-cap form survives, for four reasons:

1. **Only it can express all three sites.** The wire needs the cap (15); the fluid's level needs the
   floor. The signed form cannot state a cap at all, and the plain saturating form cannot state one
   without a second operator at the use site.
2. **It is total.** No signed intermediate, and no `as` cast whose safety is a *later* comparison's
   job. Every `u8` in, every `u8` out, for every input.
3. **The bound is a parameter, not a literal at the use site** — `cap` is where the caller's
   quantity says how strong it can get, which is the one thing the three copies disagreed about
   (8 implied, 15 literal, none at all).
4. **It is the one whose value is consumed.** Of the three sites, only the wire's writes the number
   it computes (see §3); the fluid's two are a level and a gate.

The fluid now reaches it through one adapter, which keeps the fluid's own absence convention:

```rust
pub const fn after_drop(amount: Amount, drop_off: u8) -> Option<Amount> {
    let level = relax_level(amount.amount, drop_off, Amount::CAP);   // CAP = 8
    if level > 0 { Some(Amount { amount: level, falling: false, source: false }) } else { None }
}
```

`settle` (the cell's level) and `side_amount` (the outward gate) both call `after_drop`, so the
*arithmetic* is stated once and the gate/zero difference is only the caller's convention.

## 2. What the other two did

**`fluid.rs:114` — the signed form (was `side_amount`).** Two defects, one of them invisible to
every row:

- It computes `from.amount as i8 - drop_off as i8` and then asks `level > 0`. The floor is not in
  the arithmetic; it is in the test that follows. The `as u8` back is safe only because of that
  test, and the cast *in* silently reinterprets any amount above 127 (`128 as i8 = -128`), so the
  same input means "dry" here and "8" after the fix. Unreachable today (`Amount.amount` is 0..=8 by
  construction), which is exactly why the form was worth retiring rather than documenting.
- Its **value is dead in the law**: `sim.rs:1552` reads `side_amount(..).is_none()` and throws the
  amount away; each written direction takes its *own* settle (`compute_new_liquid(np)`). So the
  forced-7 falling override (`bipush 7`) was arithmetic nobody consumed.

**`fluid.rs:141` — the saturating form (was `get_new_liquid`'s third branch).** The floor was right
(`max_neighbor.saturating_sub(drop_off)`), but the bound existed only as the representation's
invariant, written in a comment ("`amount` in `0..=8`"), not in the arithmetic. That is why the same
value had two spellings: one bounded by construction, one not.

**`neighbor.rs:365` — the third copy.** The most general already (floor + bound), but the floor and
the bound are two operators in one expression, `15` is a literal at the use site, and the cap is
applied to a `max` rather than to the level. Its hunk is a one-line swap (§4).

## 3. What writing the `sim.rs` patch found

Two things the wave-6 report could not see before the patch existed:

- **`Turn.outward` carried one amount and wrote four.** `relax` said
  `outward: Option<(Amount, u8)>` — a carry plus a mask — but the law writes *each direction's own
  settle*. Fixed in this lane: `Around` now carries the four sides (`side: [Neighbours; 4]`,
  `side_takes: [bool; 4]`) and `Turn.outward` is `[Option<Amount>; 4]`, so one turn computes each
  written level once. The rows caught it: `TURN` row 10 (a falling lava cell) writes **6** — the
  side's lava settle — not the carry's forced 7.
- **The repayment is smaller than reported.** Wave 6 said "~67 lines" for the `sim.rs` edit. The
  patch below does not reach that: `fluid_around` must re-express the ~34 query lines the ladder
  made inline, so the true net is **≈ −40**, not −67. The number is now measured from the patch
  text, not estimated.

## 4. The `neighbor.rs` hunk (reported, not applied)

`engine/law/src/neighbor.rs`, in `redstone_wire_target_strength` (the function at line ~357; its
last expression is line 365):

```diff
     let mut max_wire = 0u8;
     for s in incoming_wire_signals {
         if s > max_wire {
             max_wire = s;
         }
     }
-    block_signal.max(max_wire.saturating_sub(1)).min(15)
+    block_signal.max(crate::fluid_flow::relax_level(max_wire, 1, 15))
```

and the doc line above it changes `Returns `max(block_signal, max_incoming.saturating_sub(1)).min(15)``
to `Returns `max(block_signal, relax_level(max_incoming, 1, 15))``.

Identical on every input: the early `if block_signal >= 15 { return 15 }` keeps `block_signal < 15`,
`relax_level` floors the wire signal at 0 and caps it at 15, and the old outer `.min(15)` capped the
same maximum.

**Where it should live.** A redstone wire's power is not a fluid, so `neighbor.rs` reaching into
`fluid_flow` is the wrong direction. The honest home is a basis module for the quantities-with-
capacity generator the inventory already names (`basis::level::relax`, or `basis::quantity::relax`),
with `fluid_flow` and `neighbor` both calling it. I did not create that file: it is outside this
lane, and moving `relax_level` there is a two-line change for whoever owns `basis/`.

## 5. The rows that judge it

`cargo test --offline -p law` (target dir `D:/path-tracing-target/w6-fluid_flow`), green:
**`--lib` 102, `--test fluid_flow_witness` 11 tests / 85 rows, `--test jar` 21, `--test replay` 31
passed + 5 ignored.**

| family | rows | what it pins |
|---|---|---|
| `RELAX` (new, 11) | `8/1/8→7`, `7/1/8→6`, `2/1/8→1`, `8/2/8→6`, `1/1/8→0`, `0/2/8→0`, `9/1/8→8`, `255/1/8→8`, `15/1/15→14`, `15/2/15→13`, `255/1/15→15` | the one form: the floor, the cap binding (9 and 15 exceed their cap), the wire's shape (decay 1, cap 15), and the input the signed form got wrong (`255`) |
| `SIDE` (10) | water/lava/fast-lava drop, amount 1 → `-`, falling → 7 | the gate and the carry that `after_drop` serves |
| `SETTLE` (15) | source thresholds, fed-from-above, `strongest - drop_off`, dries at 0 | the settle, which is where `get_new_liquid`'s copy of the form lived |
| `TURN` (11) | order: settle-then-gate (rows 1-2 differ only in `converts`), downhill gates the sides, a contact ends the turn, a dry cell writes nothing, a side takes its own settle (6, not the carry's 7) | the composition, and the new per-side `Turn.outward` |
| jar | `world_sim.tsv` B_FLUID (the 8→7→6→5 walk) and A_CASCADE (`wire:15` … `wire:8` … `wire:13`) | the same arithmetic through the coupled run: no row moved |

The `255` and `9`/`15` rows are the only witness the *cap* has; nothing in the fluid's own reachable
domain makes it bind, so without them the cap would be prose.

## 6. The `sim.rs` patch (reported, not applied — `sim.rs` belongs to simlaw)

Imports (near the other `crate::fluid` use):

```rust
use crate::fluid_flow::{relax, Around, Level, Neighbours};
```

Delete `source_neighbor_count` (sim.rs:1441-1453). Its loop is `fluid_around`'s side loop.

Replace the whole body of `run_fluid_tick` (sim.rs:1499-1607, the settle block, the downhill block,
the side-candidate loop, and the `compute_spread_directions` call) with:

```rust
    fn run_fluid_tick(&mut self, pos: BlockPos, tick_kind: FluidTickKind) {
        let current = self.cell(pos);
        let Some((kind, fcell)) = current.fluid_info(self.fast_lava) else {
            return;
        };
        if FluidTickKind::from(kind) != tick_kind {
            return;
        }
        let turn = relax(kind, fcell, self.fluid_around(pos, kind));
        // Settle: the cell's own level, in the order the turn decided it.
        let settled = match turn.level {
            Level::Keeps => fcell,
            Level::Dries => FluidCell::EMPTY,
            Level::Takes(next) => next,
        };
        if settled != fcell {
            let r4 = self.next_int_4();
            let delay = kind.spread_delay(fcell, settled, r4) as u32;
            if settled.amount == 0 {
                self.set_cell_with_flags(pos, StateId::AIR, update_flags::ALL);
            } else {
                let next = self.fluid_cell_from_kind(kind, settled);
                self.set_cell_with_flags(pos, next, update_flags::ALL);
                self.schedule_fluid_tick(pos, FluidTickKind::from(kind), delay);
            }
        }
        if settled.amount == 0 {
            return;
        }
        // Down first, then outward: the turn has already decided both, and each written cell takes
        // its own settle.
        if let Some(amount) = turn.down {
            self.spread_fluid_to(Direction::Down.relative_by(pos, 1), Direction::Down, kind, amount);
        }
        for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
            if let Some(amount) = turn.outward[i] {
                self.spread_fluid_to(dir.relative_by(pos, 1), dir, kind, amount);
            }
        }
    }
```

Add, next to the fluid helpers:

```rust
    /// The neighbourhood one turn reads, from the queries the tick already makes. The contact facts
    /// are left at their default: `LiquidBlock.shouldSpreadLiquid` is the neighbour handler's rule,
    /// not the tick's, so this turn can never convert the cell.
    fn fluid_around(&self, pos: BlockPos, kind: FlowKind) -> Around {
        let neighbours = |at: BlockPos| {
            let mut around = Neighbours::default();
            for dir in Direction::HORIZONTAL {
                let np = dir.relative_by(at, 1);
                if let Some((nk, nfluid)) = self.cell(np).fluid_info(self.fast_lava) {
                    if Self::same_fluid_kind(kind, nk) && self.can_pass_through_wall(dir, at, np) {
                        if nfluid.source {
                            around.source_neighbors += 1;
                        }
                        around.strongest_side = around.strongest_side.max(nfluid.amount);
                    }
                }
            }
            let above = Direction::Up.relative_by(at, 1);
            around.fed_from_above = self
                .cell(above)
                .fluid_info(self.fast_lava)
                .is_some_and(|(ak, _)| Self::same_fluid_kind(kind, ak))
                && self.can_pass_through_wall(Direction::Up, at, above);
            let below = Direction::Down.relative_by(at, 1);
            let below_cell = self.cell(below);
            let rules = below_cell.rules();
            let solid = rules
                .fluid_boundary
                .map_or(!rules.is_air && rules.blocks_motion, |b| b.solid);
            around.below_solid_or_same_source = solid
                || below_cell
                    .fluid_info(self.fast_lava)
                    .is_some_and(|(bk, bf)| Self::same_fluid_kind(kind, bk) && bf.source);
            around
        };
        let below_pos = Direction::Down.relative_by(pos, 1);
        let below_cell = self.cell(below_pos);
        let below_fluid = below_cell.fluid_info(self.fast_lava);
        let below_takes = !below_fluid
            .is_some_and(|(bk, bf)| Self::same_fluid_kind(kind, bk) && bf.source)
            && Self::can_hold_any_fluid(&below_cell)
            && self.can_pass_through_wall(Direction::Down, pos, below_pos)
            && Self::fluid_can_be_replaced_with(below_fluid, kind, Direction::Down)
            && Self::can_hold_specific_fluid(&below_cell, kind);
        let down_is_hole = self.can_pass_through_wall(Direction::Down, pos, below_pos)
            && (below_fluid.is_some_and(|(bk, _)| Self::same_fluid_kind(kind, bk))
                || Self::can_hold_specific_fluid(&below_cell, kind));
        let y = pos[1];
        let (sides, _min_dist) = fluid::compute_spread_directions(
            kind,
            (pos[0], pos[2]),
            |x, z| {
                if x == pos[0] && z == pos[2] {
                    return true;
                }
                let c = self.cell([x, y, z]);
                let f = c.fluid_info(self.fast_lava);
                !f.is_some_and(|(fk, fl)| Self::same_fluid_kind(kind, fk) && fl.source)
                    && Self::can_hold_specific_fluid(&c, kind)
            },
            |x, z| {
                let here = [x, y, z];
                let below = [x, y - 1, z];
                let bc = self.cell(below);
                let bf = bc.fluid_info(self.fast_lava);
                self.can_pass_through_wall(Direction::Down, here, below)
                    && (bf.is_some_and(|(fk, _)| Self::same_fluid_kind(kind, fk))
                        || Self::can_hold_specific_fluid(&bc, kind))
            },
            |dir| self.side_takes(pos, kind, dir),
        );
        Around {
            cell: neighbours(pos),
            below: neighbours(below_pos),
            side: Direction::HORIZONTAL.map(|dir| neighbours(dir.relative_by(pos, 1))),
            side_takes: Direction::HORIZONTAL.map(|dir| self.side_takes(pos, kind, dir)),
            below_takes,
            down_is_hole,
            sides,
            converts: self.fluid_can_convert_to_source(kind),
            ..Around::default()
        }
    }

    /// One side of a cell: not a same-kind source, holds any fluid, a passable wall, and this fluid
    /// may be written there.
    fn side_takes(&self, pos: BlockPos, kind: FlowKind, dir: Direction) -> bool {
        let np = dir.relative_by(pos, 1);
        let nc = self.cell(np);
        let nf = nc.fluid_info(self.fast_lava);
        !nf.is_some_and(|(nk, nfl)| Self::same_fluid_kind(kind, nk) && nfl.source)
            && Self::can_hold_any_fluid(&nc)
            && self.can_pass_through_wall(dir, pos, np)
            && Self::can_hold_specific_fluid(&nc, kind)
            && Self::fluid_can_be_replaced_with(nf, kind, dir)
    }
```

Then these become dead and go in the same edit: `fluid::side_amount`, `fluid::spreads_to_sides`
(their bodies are `relax`'s gate and carry now) and the `side_*` arrays. `compute_new_liquid` stays
only if another caller appears; after this patch `fluid_around` + `relax` cover it, so it goes too,
together with `fluid::get_new_liquid` and `fluid::can_waterlog_container` (the waterlog rule is
`waterlogs(kind, amount)`), and `fluid.rs`'s `pub use` block shrinks with them.

Two things the patch does **not** do, deliberately:

- The contact rule stays in `handle_liquid_block_place_or_neighbor`: the tick is not the neighbour
  handler, and a turn that fires `Contact` from the tick would convert twice.
- `TargetCell::new_legacy_level` still fills `SpreadWrite::ReplaceFluid { legacy_level }` with a
  level nobody reads; that deletion needs `spread_fluid_to` (same file, same visit).

## 7. What is left, and the risk

- **The cap has no witness in the fluid's reachable domain.** `RELAX`'s `9`, `15` and `255` rows are
  the only thing that pins it; every fluid amount is already ≤ 8, so a cap that was wrong for the
  fluid alone would stay green. The wire's rows (`world_sim` A_CASCADE) are the coupled witness, and
  they do not reach the cap either (no wire reads a signal above 15).
- **`relax_level` sits in the wrong module** for its third caller (§4). Move it to `basis` when that
  lane opens; the wire's hunk is then `basis::level::relax(max_wire, 1, 15)` with no `fluid_flow`
  dependency.
- **`Turn.outward` changed shape in this lane**, so a branch that already took the wave-6 commit
  needs the `TURN` rows re-read: `outward` is `[Option<Amount>; 4]` and each entry is that side's
  settle.

## Wave 6, corrected numbers

`engine/law/src/fluid.rs` **348 → 104**, `engine/law/src/fluid_flow.rs` **331** (was 318 before the
`Turn.outward` fix, the one form, and the `CAP`), `lib.rs` 90 → 91. Crate **17,343 → 17,431 (+88)**,
both measured with `PER_FILE=1 perl scripts/law-lines.pl` at `9a56d9f4` (detached worktree) and on
this branch; tables 19 → 20, with 85 rows added in the new table. `perf_core` unchanged (1 ignored).
The README quote (`17,352`, `9,119 rows in 19 tables`) was already 9 lines stale at the session
HEAD, so the yardstick line the integrator must paste is
`law 17431 code lines, 26622 raw, 52 files; witnesses 9251 rows in 20 tables` — the exact line
`scripts/yardstick.sh` prints on this branch.
This lane's work is two commits on `w6/fluid_flow`; nothing was pushed.

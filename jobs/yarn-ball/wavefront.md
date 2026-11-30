# The wavefront: what bounds the set an edit settles

**Goal:** before the settle cascade is rewritten from a poll into an event wavefront, know what bounds
the affected set — per kind of cause, in cells, with the argument — and say plainly which causes have
no bound today.

Read-only study of `engine/law/src/{sim,neighbor,ticks,redstone,fluid,piston}.rs`. No code changed.
Every number below is read from the crate; nothing is estimated. Where a bound is a *cap* rather than
a structural limit, it is named a cap.

## 0. The shape of the settle today

A write enters `apply_set_cell` (`sim.rs:700`) and seeds one shared `NeighborQueue`; `drain_with`
(`neighbor.rs:339`) pops until empty:

```
while let Some(event) = self.pop() { handle(self, event) }
```

FIFO within a layer, depth-first across layers (`neighbor.rs:308-337`). Two event kinds: `Simple`
(six neighbours in `UPDATE_ORDER` = W,E,D,U,N,S — `neighbor.rs:121`) and `Shape` (six in
`UPDATE_SHAPE_ORDER` = W,E,N,S,D,U — `neighbor.rs:131`). Every handler may write again, which
re-seeds the same queue. Work that spans ticks is not in this loop at all: it is scheduled into
`LevelTicks` (`ticks.rs:181,248`) and drained by `step_tick` in five phases (`sim.rs:2584-2637`).

So there are two settles, and they are bounded differently:

| | synchronous settle | asynchronous settle |
|---|---|---|
| mechanism | `NeighborQueue`, one call, runs to empty | `LevelTicks`, one phase, `collect_due` |
| bound | a **recursion cap** (512) and a **queue cap** (1,000,000) | a **per-tick drain cap** (65,536) |
| where | `neighbor.rs:159`, `sim.rs:528` | `ticks.rs:15` |

## 1. Per-cause bounds

| cause | cells, max | the argument | code |
|---|---|---|---|
| **a cell write, neighbour phase** | 6 seeds; **no structural bound** on the closure | each `Simple` event fans 6; each handler may write and re-seed. The only limit is the queue cap of 1,000,000 *additions* (later additions are counted in `DrainStats.overflowed` and **not run**) | `sim.rs:700-759`, `neighbor.rs:310-322,528` |
| **a cell write, shape phase** | 6 seeds × depth ≤ **512** | `recursion_limit` starts at `DEFAULT_LIMIT = 512`, decremented per shape hop; `recursion_left < 0` drops the event | `neighbor.rs:159`, `sim.rs:746,951` |
| **a redstone-signal change on a wire** | depth ≤ **15**, area **unbounded** | power is `max(block_signal, max_incoming − 1).min(15)` — one per hop, so a change reaches 15 hops; a net's *cross-section* is level design, so the changed set is 15 layers × the net's width, unbounded in the world. The write uses flags `CLIENTS` (2) = no neighbour update, so propagation is the explicit 7-cell fan | `neighbor.rs:358`, `sim.rs:1240-1257` |
| **a wire net re-derivation (one cell)** | **121 reads**, ≤ 4 deep | the spread cache is an 11×11 `[u8; 121]` array and `recurse` stops at `slope_find_distance` (4 water, 2 slow lava) | `fluid.rs:256-278,295` |
| **a fluid level** | ≤ **5 writes** per tick; horizontal reach ≤ 7 | `side_amount` = `amount − drop_off` (1 water, 2 lava), falling forces 7; spread targets are down + 4 sides | `fluid.rs:109-124`, `sim.rs:1498-1616` |
| **a fluid body over a fall** | **O(world height)** = 384 | `get_new_liquid` with `fed_from_above` returns `amount 8, falling`, and `side_amount` resets falling cells to 7 — so each vertical drop restores the horizontal budget. The settle is a column, bounded by `min_y..max_y`, not by a constant | `fluid.rs:126-147`, `sim.rs:2662-2665` |
| **a piston move** | ≤ **12 pushed + 64 destroyed = 76** writes | `MAX_PUSH_DEPTH = 12`, `MAX_DESTROY_DEPTH = 64`; each destination is its own `set_cell_with_flags`, i.e. 76 settles composed | `piston.rs:85,88`, `sim.rs:1754-1829` |
| **a tripwire** | ≤ **41 wires + 2×41 read** per event, then 41 writes | `TRIPWIRE_DIST_MAX = 42`; `update_source` walks S and W (2×41), each hit re-scans 41 from the hook and rewrites the wire line | `world_hooks.rs:682,815-940` |
| **scaffolding distance** | 4 neighbours, field ≤ **7** | `SCAFFOLDING_MAX_DISTANCE = 7`, `min(neighbour.distance + 1)` | `place.rs:363-380`, `sim.rs:1035-1045` |
| **a rail state** | **0 cells today** | there is no `CellState::Rail`; `Rails` has one test-world implementor (`tests/jar.rs:1991`), so a rail change settles nothing in the sim. When ported, `move_along_track` reads `rail_at` at O(1) cells per cart per tick — a per-body cost, not a per-net one | `minecart.rs:87-97,173-363` |
| **a scheduled tick, any class** | 65,536 per phase per tick | `collect_due(game_time, MAX_TICKS_PER_TICK, …)` — a drain budget. It bounds how many run per tick, **not how many exist** | `ticks.rs:15,264-308` |
| **a falling column** | **O(world height)** | one `FallingEntity` per cell, each scheduling its own tick at +2; `falling::discards(time, y, min_y, max_y)` bounds a cell's lifetime, not the count | `sim.rs:1983-2009,2068-2237` |
| **a piston chain / block events** | **unbounded** | `block_events` dedups identical `(pos, block, id, param)`; distinct pistons chain freely, each firing the next tick | `sim.rs:657-667,1654-1730` |
| **the world-hook scan (per tick)** | **O(every plate + wire in the world)** | `check_world_hooks` walks *both* `BTreeSet`s and, for each tripwire, every trigger body — whenever any living body exists. This is the poll in its purest form: work per tick proportional to the world, not to the edit | `sim.rs:503-504,2546-2571` |

**Unbounded, named:** (a) the neighbour-phase closure of a cell write; (b) a wire net's area; (c) a
fluid basin across a vertical drop; (d) piston chains via `block_events`; (e) falling columns; and
(f) the per-tick world-hook scan, which is unbounded per tick regardless of any edit.

## 2. Does the bound compose, and does decay make the set finite?

**For decaying fields, yes, and it is the same argument three times.** Wire power, scaffolding
distance and fluid level are all a bounded integer relaxing over the cell graph with a fixed decay,
so the set a change can reach is a ball whose radius is the decay range, and the settle is finite:

- wire: `max_incoming − 1`, clamped `0..15` → radius ≤ 15 (`neighbor.rs:358-370`)
- scaffolding: `min(neighbour + 1)`, clamped `0..7` → radius ≤ 7 (`place.rs:363-380`)
- fluid: `amount − drop_off`, `amount ∈ 0..8` → radius ≤ 7 (`fluid.rs:109-124`)

The composition is `fan × radius`, not `fan ^ depth`: a write re-derives a cell's value from its
neighbours, so a change crosses one cell per hop, and the hop budget is the decay. **The exception is
where the rule is not a decay**: a `Falling` cell schedules a tick, a piston schedules an event, a
wire schedules a 7-cell fan. Those have no potential function that shrinks, so nothing but the caps
(512, 1,000,000, 65,536) stops them. That is the whole answer to "does decay make the set finite":
**only for the three fields; not for the four scheduling rules.**

**And the decay argument does not survive a vertical drop.** `get_new_liquid` restores `amount 8` on
`fed_from_above` (`fluid.rs:126-147`), so water's potential function is reset by gravity and the
radius bound becomes a height bound.

## 3. The certificate

An edit `e` at cell `p`, of cause kind `κ`, schedules

```
Settle { origin: p, cause: κ, radius: r(κ), span: [t, t + k(κ)], reads: footprint, seed: rng_state }
```

with

- `r(κ)` = the radius from the table: 15 wire, 7 scaffolding, 7 fluid, 12/64 piston, 41 tripwire,
  512 shape depth, 6 neighbour fan with the cap as its only bound.
- `k(κ)` = the tick span: **0** for the synchronous causes (write, piston, wire, tripwire,
  scaffolding — they close inside one `drain_with`); **5** per hop water, **10/30** (± the ×4
  `spread_delay` draw, `fluid.rs:55-73`) lava, **2** falling, **20/30** button, **20/10** plate,
  **10** tripwire recheck, **1** scaffolding.
- `reads` = `ball(p, r)` plus the cells the rule reads beyond it: 121 for a fluid spread decision,
  the two 41-cell rays for a tripwire.

**What invalidates it** — three, and all three already exist as machinery:

1. **A write to a cell in `reads`.** `WorldDelta::invalidates` (`sim.rs:128`) tests exactly this over
   the journal, and `edited_cell_bounds` (`sim.rs:133`) tightens a collision query to the edited box.
   The certificate needs the radius wired into that footprint — the footprint today is the *player's*
   sweep, not the settle's ball.
2. **An RNG draw inside the span.** `run_fluid_tick` calls `next_int_4` (`sim.rs:565`) to pick lava's
   spread delay, so the certificate must carry `rng_state`, not just the cells.
3. **A scheduled tick inside the ball** — the asynchronous half; `has_scheduled_tick` (`cell.rs:436`)
   answers for one class today (tripwire), and the certificate needs it for all of them.

**Cost per edit.** `O(f · |changed|)` where `f` is the fan (6 neighbour, 6 shape, 7 wire, 5 fluid,
76 piston), which is `O(f · r²)` for a surface field, `O(f · r · w)` for a thin net of width `w`,
and — for the unbounded causes — `O(min(1e6, 6^d))` and `O(world height)`. The point of the wavefront
is that for the first three quarters of the table this is a function of `r` alone, and therefore
independent of the world.

## 4. Ranking the unbounded, by what planning needs

1. **The per-tick world-hook scan** (`sim.rs:2546`) — unbounded per tick, and it is the one that
   scales worst with bots: every bot tick walks every plate and wire in the world. This is a poll of
   *state*, so it converts cleanly to a dirty set fed by the cell writes: the plates and wires are
   already tracked in two `BTreeSet`s, and the write path already knows the cell.
2. **The neighbour-phase closure of a cell write** — every break and place in a plan. It is unbounded
   by construction, and the cap silently *drops* events (`DrainStats.overflowed`), which means a plan
   that assumes the fixed point was reached can be wrong without a signal.
3. **The fluid basin across a drop** — the only cause whose reach is the world height, and the T of a
   water track is exactly the wait for that basin to close.
4. **A wire net's area** — depth is bounded at 15, so this is bounded for every door/lever circuit the
   flown tracks use; it matters only for large redstone builds.
5. **Piston chains and falling columns** — bounded per move (76) and per height; scenery for planning.

**What a plan may assume today:** a settle of the three field kinds closes inside a ball of radius
≤ 15, synchronously, with no RNG; everything else closes only because of a cap, and a cap means the
law may stop before the fixed point. The wavefront's first deliverable is not speed: it is making
"nothing changes again" a fact the plan can check, rather than a loop that happened to drain.

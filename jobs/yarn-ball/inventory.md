# The generators: behaviour first

**Goal:** uncover the generators the port writes out by hand, so the law shrinks, new words and
cycles become visible, looser arithmetic is allowed where a decision cannot flip, and a batch of
bots fits a GPU. Lines are the proxy, never the target.

**Why the earlier fold found nothing to fold.** [`yarn-ball-fold`](../yarn-ball-fold/report.md)
looked for line twins — the same code twice — and found unique, jar-witnessed rule logic. Correct
answer to the wrong question. The repetition is not in the lines: it is one behaviour reached
through many parameter sets, each written where Mojang's class tree put it. Two files can share
zero lines and still be one generator used twice.

**How this file is organised.** By what the state does over time, never by Mojang's classes. Each
row: the behaviour, its observable (what a witness can pin), the generator, and where the law
writes it today.

## The six behaviours

| Behaviour | Observable | Generator | Written today in |
|---|---|---|---|
| **Smooth motion under forces and contacts** | position and velocity each tick between impacts | `basis::body` (affine presets) × `basis::sweep` | `core`, `boat`, `minecart`, `items`, `falling`, `projectiles`, `pearl`, `mounts`, `entity_contact` |
| **Sight and reach** | the first cell or face a segment meets; what is within reach | `basis::ray` (DDA + clip) | `interact`, `portal`, `place`, `block_hooks` (shape and offset), `shapes` |
| **Count down, fire, reset** | the tick a threshold is crossed | `basis::clock` | `ticks`, `breath`, `effects`, `fluid` (delays), `redstone` (delays), `mining` (progress), `combat` (attack strength), `projectiles` (charge), `interact` (use duration) |
| **Settle to a fixed point after an edit** | the world state once nothing changes again, and the order it changed in | cell rewrite × cascade | `neighbor`, `sim`, `redstone`, `world_hooks`, `block_hooks`, `piston`, `fluid`, `place`, `interact` |
| **Quantities with capacity** | stack sizes, durability, fluid levels, air, bucket contents | *no generator — this is the gap* | `items`, `interact`, `world_hooks`, `fluid`, `breath` |
| **A value under gated factors** | speed, damage, destroy speed, knockback scale | `basis::scale` (landed) | `attributes`, `mining`, `combat`, `explosion`, `effects`, `boat` (friction) |

`sweep`, `ray`, `clock`, `cell` and `body` are in the basis. `scale` joined them this session.
**Quantities with capacity is the one behaviour with no generator at all**, and it is the one that
appears in five files — the largest single fold left.

## The settle cascade is the biggest object

The four traits that look like class scaffolding are the cascade asking for a query:

- `PistonWorld` (block, min_y, max_y, within border), `PortalWorld` (dims, border, height,
  within border, replaceable, solid, has_horizontal_axis, set_block), `Rails` (rail_at,
  rails_tag_below, is_redstone_conductor) and `WorldMut` (cell, set, sturdy, can_survive,
  has_scheduled_tick).
- `PortalWorld` and `Rails` are implemented **only by test worlds** (`TestPortalWorld`,
  `TestRails` in `tests/jar.rs`), so the portal and rail behaviour has never run on the engine's
  world. Folding them onto `WorldMut` is not tidying: it is what lets `solve` reach that law.
- `sim.rs` is 2,458 code lines in **one `impl SimWorld` block of 2,132 lines** with 76 methods:
  `set_cell_with_flags`, `with_neighbor_queue`, `enqueue_update_neighbors`, `handle_neighbor_event`,
  `update_redstone_wire`, `run_fluid_tick`, `run_block_tick`, `run_block_events`,
  `install_moving_piston`, `spawn_falling_block`, `tick_boats`, `use_bucket`, `step_tick`. The
  class list exists only in those names; as data it is one loop over `(phase, class, step)`.

## What `scale` bought, measured

Landed: `engine/law/src/basis/scale.rs`, used by `attributes::movement_speed_value` and ready for
`mining::player_destroy_speed` and combat's multipliers.

- `attributes.rs` lost the hand-written `modifier_hash` + `operation_order`, 33 lines of JVM
  `Object2ObjectOpenHashMap` emulation (probe, 3/4-load rehash, reverse iteration). It is now
  `scale::key` + `scale::calculate(base, mods, Order::JavaMap)`.
- `movement_speed_value` no longer builds `SpeedModifier { id: String:: … }` three times and a
  32-slot `Vec` per call. It passes `[Modifier; …]` with a precomputed `u32` key and a `f64`.
  The caller is `core.rs:99`, once per tick.
- **The scar is load-bearing for exactly one ULP.** `Order::Key` (identifier order, the GPU path)
  reproduces 11 of the 12 rows in `attributes.tsv` and misses the sprint case by 1 ULP. The rows
  assert `to_bits()` equality, so the scar stays until the rows are graded as state with a
  tolerance. That is a witness-contract decision, not a code decision.
- Two things the table had to keep exactly, both found by that row: the map stores **each phase's
  terms in its own table** (so the slot order depends only on that phase), and it **rehashes the
  moment the load passes 3/4**, even on the last term — a 25-term phase reads back from 64 slots.

## What a build from this inventory should do

1. **Quantities with capacity** as one generator over `(container, amount, capacity)`: stacks,
   durability, fluid amounts, air, buckets. Five files, no representation today.
2. **The settle cascade** as one loop over class rows, with the four capability traits folded onto
   `WorldMut` so portal and rail run on the real world.
3. **`scale` for the fixed chains**: `mining::player_destroy_speed` (with `Step::AddIfAbove` for
   the efficiency gate), combat's shield, smash and density factors, `boat::get_ground_friction`.
4. **The three capability traits** then disappear, because what they wanted was a cell query.

Each slice is judged by the rows it does not touch plus the rows that exist: `cargo test -p law`,
`perf_core`, and a flight when it reaches his game.

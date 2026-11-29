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

## Sight and reach, measured (2,680 code lines across seven files)

**One cell query replaces four traits — 89 code lines, 20 method declarations.** `PortalWorld` 8,
`PistonWorld` 4, `Rails` 3, `WorldMut` 5 declarations, plus their impls in `sim.rs` (14 + 15 + 14).
Every answer is already a projection of a fact with its own witness: `Rules` in `basis/cell.rs` is
the source of `PistonBlock` (already so), of `Rails::is_redstone_conductor`, and of portal
`replaceable`/`solid`/`has_horizontal_axis`. The query is `level()`, `cell(p) -> Cell`, `column_top`,
`colliders`, `set`, `scheduled`, `observe`. Two things it must not absorb: a shape that depends on a
block entity, and `column_top`, which is the start of the portal's Y run — answering it by scanning
`cell` moves the 72 `portal` rows.

**186 lines are a second copy of shape facts.** 171 of shulker shapes are functions of the block
entity's animation progress, not of a cell, so they need a seam keyed by (state, progress), not a
fold. The other 15 (`get_xz_offset` + `bamboo_outline_aabb`) duplicate `models.tsv` field 22, which
`ModelId::block_at` already applies; re-point the 60 `OFFSET_SEED`/`OFFSET_BLOCK` rows and the copy
goes.

**72 lines fold onto one `scan` and one `clip_shape`.** `fall_reset_clip` 23→5, `clip_face` −24,
`get_approximate_nearest_f32` −13, the portal tiers −10, `can_host_frame` −8. Safety is one strict
`<` (first wins) and one `inside` predicate; the predicates are *not* equal today (`find_index`
accepts `== max`, `contains` is half-open), so the 511 `rays.tsv` rows decide it and must run first.

**38 code lines have no caller at all:** `sweep::tick` + `ContactRecorder` (30),
`face_comparisons` + `CONTACT_ZERO`/`CONTACT_HIT` (8). Nothing reaches them; they are the only
free deletion in the law.

**Reach is three units under one name:** a metric 4.5 (+0.5 creative, +1.0 server tolerance) on the
unit cube; a segment length (`boat.rs` is the only place a range becomes a ray end); and an L∞ box
count (16 nether, 128 overworld, spiral 16 → 1,089 columns).

## The reduction order, measured by the five readers

Ranked by code lines removed per unit of risk. Every number is `PER_FILE=1 perl scripts/law-lines.pl`.

| # | reduction | lines | why it is safe | what could make it unsafe |
|---|---|---|---|---|
| 1 | the observer copy of the sweep: `sweep::tick` + `ContactRecorder` + `body::run` | **38, landed** | zero references anywhere; no row, no test | only that a future observer wants the passes as data |
| 2 | four traits → one cell query (`PortalWorld`, `PistonWorld`, `Rails`, `WorldMut`) | 89 | every answer is already a projection of `Rules`; 72 `portal` rows pin the behaviour | answering `column_top` from `cell` moves the portal's base corner |
| 3 | five redstone delay rules → one `(delay, priority)` table | 104 | 92 rows already parse straight into `(delay, priority)`; nothing outside `tests/jar.rs` calls them | losing the precedence order of the three priority branches |
| 4 | one value-shape generator: elapsed ticks → progress (mining, bow, crossbow, attack, shield) | ~89 | 16 + 26 + 27 + 5 + 4 rows are `(f, at, step)` shapes | re-expressing the closed form as an accumulate: **16.4 % of 5,172 values differ, max 20 ticks**; keep `p * n`, never `+ p` |
| 5 | stack and inventory transfer → one `take` | 97 | no jar row mentions merge, fill, slots or stacks; two in-file tests only | `add` exits on progress, not on room; the capacity is spelled twice (`items.rs:554` vs `592`) |
| 6 | fluid amount → one `Amount` with `legacy()/from_legacy()` | 79 | 21 `world_sim.tsv` rows carry the amount explicitly; the bucket pair pins source-only | the witness tag drops `falling`, so a wrong fold stays green and moves lava's spread delay |
| 7 | food, saturation, exhaustion, health → one chained `Stock` | 74 | `to_bits` rows pin the sums; `drain` is already the canonical instance | **no row makes a clamp bind** (14.9 against 20, 0.014 against 40), so cap order is witnessed by prose |
| 8 | bodies: `drag` gains the friction it already has; `FALLING_BLOCK` merges into `ITEM`; unread params go | ~60 | the recurrence is pinned as a recurrence (`THROW_TRAJ` 40, `MC_TICK` 151, `falling.tsv` 20) | folding the vertical term naively: `travel_air`'s gravity is replaced by levitation after a climbable bump |
| 9 | the push path: one 6-row contact table, one scan closure | ~43 | the result order is a total order on `(sx, zy, j)` | dropping the `lookup_bucket` probe or the `large_entities` route returns a silently short list |
| 10 | the wither period twin (`player.rs` copy of `EffectKind::Wither`) | 9 | bit-identical for every amplifier the constructor holds | none found |

**The witness gaps the folds will meet, named so they are decided before the code moves:** no row makes
the food or exhaustion cap bind; the fluid witness tag omits `falling`; the cross-chunk
`(priority, sub_tick_order)` merge is unwitnessed (every due fluid cell in `B_FLUID` sits at `z ≥ 0`);
and `attributes.tsv` pins a JVM sum order that `Order::Key` misses by 1 ULP on the sprint row.

## Where the mass is now (measured on the session branch, not remembered)

`law-lines.pl` counts law code: non-blank, non-comment, **outside** `#[cfg(test)]` items. A file
therefore has two numbers, and they are not interchangeable:

| file | law | test | note |
|---|---|---|---|
| `sim` | 2,465 | 0 | one impl, ~76 methods — the whole remaining cascade |
| `world_hooks` | 865 | 0 | the settle step at one cell; contested by three lanes |
| `core` | 815 | 231 | **not** a test log: 22 % test |
| `piston` | 679 | 270 | |
| `block_hooks` | 669 | 0 | a contact table already; nothing beneath it to fold |
| `boat` | 616 | 511 | the worst ratio: 45 % of the file is its own witness |
| `world` | 596 | 0 | |
| `entity_contact` | 556 | 246 | |
| `basis/cell` | 551 | 0 | the one query |
| `mining` | 518 | 583 | 53 % test — the real case for the `tables` lane |
| `items` | 495 | 167 | |
| `shapes` | 486 | 30 | |
| `portal` | 484 | 95 | |
| `elytra` | 417 | 190 | |
| `place` | 395 | 334 | 46 % test |

Law total **17,352**; in-file test code **4,342** across the crate — 20 % of everything the count
sees, and the single largest reducible block that is not law at all.

Two corrections, both measured. The "off-basis surface" is 1,232 law lines, not the 2,596 the
handoff carried (that was raw). And an earlier reading of this table said `core` was 84 % test log
— wrong: it cut at the *first* `#[cfg(test)]`, which in `core.rs` is a twenty-line helper, not
the `witnesses` module. `law-lines.pl` was right; the heuristic reading it was not.

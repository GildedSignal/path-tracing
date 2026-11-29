# `block_hooks`: the shulker shape has one parameter, and it is progress

Lane `w2/shulker`, owned file: `engine/law/src/block_hooks.rs` only. Session HEAD `3cf0589`.

## The generator a programmer could write

```
frame(facing, p)          = SHULKER_FRAME.expandTowards(facing.step() * (p as f64))
shape(facing, p, cell)    = frame(facing, p).moved(bottom_centre(cell))
sweep(facing, a, b, cell) = frame(facing, max(a, b))
                              .contract(facing.step() * -(1.0 + min(a, b) as f64))
                              .moved(bottom_centre(cell))
progress(state, t)        = state.progress_old + t * (state.progress - state.progress_old)   // f32
```

`SHULKER_FRAME` is the shape's own frame: the cell's unit cube about its bottom centre,
`Aabb::ordered(-0.5, 0, -0.5, 0.5, 1, 0.5)` — what `Shulker.getProgressAabb` builds from
`width = 1` before the pivot. `width` is gone: every call site in the law passed `1.0`, so the
parameter was a generality nothing exercised.

State: `ShulkerBoxEntityState { status, progress, progress_old }` with
`status ∈ {Closed, Opening, Opened, Closing}`. The animation is `basis::clock::advance_progress`
over four rows `(step, start, end, settled)` = `(±0.1, 0|1, 1|0, Opened|Closed)`; `Closed` and
`Opened` hold the lid still. That part was already one clock and did not move.

Everything the shulker asks of a box is the one shape, at one or two progresses:

| caller | what it is now | code lines |
|---|---|---|
| `local_bounding_box` | `shulker_shape(facing, 0.5 · progress, [0,0,0])` | 8 → 3 |
| `shulker_collision_aabb` | that, or `Aabb::UNIT` when there is no block entity | 7 → 4 |
| `shulker_open_support_aabb` | the same shape at `progress = 0` while closed, else the 1/16 plate on `facing.opposite()` | 7 → 4 |
| `shulker_can_open_box` | `shulker_sweep(facing, 0.0, 0.5, pos).deflate(1e-6)` | 4 → 4 |
| `tick_animation` sweep | `shulker_sweep(facing, progress_old, progress, pos)` | 32 → 29 |
| the two cores they shared | `shulker_progress_delta_aabb` + `shulker_progress_aabb` → `shulker_frame` + `shulker_shape` + `shulker_sweep` | 30 → 21 |

So the seam is `state → progress → shulker_shape(facing, progress, cell) -> Aabb`, keyed by
**(state, progress)**, exactly as the cell-query lane needs it: the cell query must not absorb
these, and cannot (progress is the block entity's, not the cell's).

## Lines measured (`PER_FILE=1 perl scripts/law-lines.pl`)

| file | before | after |
|---|---|---|
| `engine/law/src/block_hooks.rs` | 693 | **669** |

693 / 669 = 1.036, i.e. **0.015 decades**. Not a decade, and not claimed as one: the other 151
lines of the shulker section are not shape duplication (see "what did not move" below).

Per part (code lines, section 2 of the file): shape core 30 → 21, `local_bounding_box` 8 → 3,
`shulker_collision_aabb` 7 → 4, `shulker_open_support_aabb` 7 → 4, `tick_animation` 32 → 29,
`FULL_CUBE` (a second name for `Aabb::UNIT`, dead once the support shape took the seam) 1 → 0.
Section total 175 → 151, which is the whole of the file's change.

Deleted: `shulker_progress_aabb`, `shulker_progress_delta_aabb`, `FULL_CUBE`, the `width`
parameter, `shulker_open_support_aabb`'s `const fn` (no const caller; only `tests/jar.rs` at
runtime).

## Rows run

- `cargo test --offline -p law --test jar jar_world_items_vehicles` — the whole file's witness,
  467 rows (the test asserts `count == 467`), of which 134 pin this file: 71 shulker rows
  (`SHULKER_SHAPE` 18, `SHULKER_SUPPORT` 12, `SHULKER_ANIM` 20, `SHULKER_CAN_OPEN` 7,
  `SHULKER_PUSH` 1, `SHULKER_CONTRACT` 3, `SHULKER_PLACE` 6, `SHULKER_BREAK` 4) and 63 offset
  rows (`OFFSET_SEED` 20, `OFFSET_BLOCK` 40, `OFFSET_BAMBOO_OUTLINE` 3).
  **ok on the first attempt; no row moved** (the box assertions compare
  `to_bits()`, so a signed zero or one rounding step anywhere would have shown).
- `cargo test --offline -p law` — the gate: 99 lib, 21 jar, 31 replay (5 ignored), 2 doc-tests;
  all ok. Committed on that run.

## The offset half: measured, and it is not a fold

The brief said `get_xz_offset` + `bamboo_outline_aabb` (15 lines) duplicate `models.tsv` field 22,
which `ModelId::block_at` already applies. Measured, that is half true, and the half that is false
is the half with the lines.

- The offset *formula* is already held once. `basis/cell.rs` builds its per-cell offset variants
  with `block_hooks::get_seed` + `block_hooks::xz_offset_from_keys` and the two cap constants, so
  `ModelId::block_at` applies the same generator `get_xz_offset` composes. `get_xz_offset` is
  **5 code lines** (not 4), and its only callers are `bamboo_outline_aabb` and the 40
  `OFFSET_BLOCK` rows.
- `bamboo_outline_aabb` is **13 code lines** and is a *different shape* from the table's bamboo:
  `models.tsv` row 190 (spec `bamboo`) holds `0.40625,0,0.40625 .. 0.59375,1,0.59375`, i.e. 3/16
  across, while the outline is 6/16 (`None`, `Small`) or 10/16 (`Large`) — rows 333–335 of
  `world_items_vehicles.tsv` say 6/16, 6/16, 10/16. Re-pointing it at `block_at` would move all
  three rows by 3/16 (or 7/16) on each edge. Plus `BambooLeaves` (6 lines), a property column the
  table does not have. **So this is a report, not a hunk:** 24 lines stay (5 + 13 + 6).
- The 40 `OFFSET_BLOCK` rows assert the same seed twice: the arm calls
  `get_xz_offset(x, z, c[6])` and, in the same row, compares `state.block_at([x,0,z]).shape`
  against the same recorded box; `c[6]` is the table's cap (`0.25` bamboo, `0.125` speleothem), so
  the two assertions are one computation. Dropping the offset columns loses nothing — but that is
  `engine/law/tests/jar.rs`, which this lane does not own.

## What did not move, and why it is not a miss

After the fold the shulker section is 151 lines: the animation state machine 29, the break
outcome 26 + its enum 12, the entity push vector 13, the `canOpen` gate 14, the placement
identity 4, status/state/tick-result 21, the constants 4, the shape seam 21, `aabb_contract` 3.
Each is a rule with its own rows and no twin: `shulker_entity_push_vector` is
`(sweep size + 0.01) · step` (a projection of the band, not a shape), `shulker_break_outcome` is a
three-way table on `(client, preventsBlockDrops, empty)`, and `shulker_can_open` is the
`status != Closed` gate plus a clearance query.

## What another lane should own

1. **Tests lane** (`engine/law/tests/jar.rs`) — 11 more lines out of this file: drop
   `get_xz_offset` (5) and the offset columns of the `OFFSET_BLOCK` arm; call `Aabb::contract` in
   the `SHULKER_CONTRACT` arm instead of the `aabb_contract` wrapper (3); `shulker_placement_facing`
   (4) is the identity, and "facing = clicked face, not its opposite" is a fact 6 `SHULKER_PLACE`
   rows can pin without a function.
2. **Table lane** (`engine/world/data/*/models.tsv`) — if a model row gains the leaves-dependent
   outline box (6/16 | 10/16), `bamboo_outline_aabb` + `BambooLeaves` (19 lines) go and the 3
   `OFFSET_BAMBOO_OUTLINE` rows read `block_at`. That is a data change, not a re-point.
3. **Cell-query lane** — the join is `Block::shape_at(pos)` asking the block entity for `progress`
   and calling `shulker_shape(facing, progress, pos)`. The query must stay a query: it cannot
   derive a progress from a cell.
4. **Integrator** — `map/` changes only on the yardstick line: the repo's own `commit-msg` gate
   refuses a law commit whose quoted numbers are stale, so `README.md` and `map/now.md` now read
   `law 17543 code lines, 26258 raw, 51 files; witnesses 9119 rows in 19 tables` (nothing else in
   either file moved). **A trap for every law lane:** `pre-commit` caps `cat map/*.md` at 40,000
   bytes, but this checkout has `core.autocrlf=true`, so the cap counts CRLF bytes — it reports
   **40,058** for a map whose stored size is **39,733**. Any lane that stages a `map/` file must
   make the worktree match the stored bytes first (`sed -i 's/\r$//' map/*.md`, stage, commit,
   `git checkout -- map/`), or the map must shrink by 267 bytes. Nothing in git changes either way.

## Riskiest thing touched

`shulker_open_support_aabb` stopped being a `const fn` and its closed branch now goes through the
shape arithmetic (`expandTowards(0)` then `moved(bottom_centre)`), where it used to return the
`FULL_CUBE` constant. A signed zero or one rounding step there moves the 6 `SHULKER_SUPPORT … 1`
rows. They did not move: `-0.5 + (-0.0) + 0.5` is `+0.0`, and the 12 `SHULKER_SUPPORT` rows
compare `to_bits()`.

# bodies: one recurrence, three faces, five rows

## The generator

A body is a row of numbers; the pipeline is the call site's. Per tick:

```
row = (gravity, water gravity?, air drag, vertical drag, water inertia)

G  = v.y -= (water ? water_gravity or gravity : gravity)
D  = v      *= water ? water_inertia                          (water)
            : (friction*air_drag, drag_y)                     (air)
M  = the caller's move

pipeline (order, caller picks):
  G M D  advance(Order::GravityMoveDrag, …)  falling block, item, arrow
  G D M  advance(Order::GravityDragMove,  …) throwable (the move uses the post-drag v)
  M V D  after_move(v, friction, vertical)   a body whose move has side effects
                                             (travelInAir: V = climbable bump, levitation,
                                              or slow-falling-gated gravity)
k = 1   tick(order, p, v, in_water)          free flight, friction 1
```

`friction` is the block under the body, `1` off the ground. `advance` owns the move
only where the move is a pure function of the delta (`pos + delta`, a raytrace).
`after_move` is the same drag with the vertical term supplied by the caller, because
`LivingEntity.travelInAir` computes it *after* the move and *after* a climbable bump.

## Files, measured (`PER_FILE=1 perl scripts/law-lines.pl`)

| file | before | after | what |
|---|---|---|---|
| `basis/body.rs` | 168 | **164** | `FALLING_BLOCK` merged into `ITEM`; `order` leaves the row; `water_gravity` becomes `Option` (5 duplicate values gone); `drag`'s hardcoded `1.0` gone; `advance` 4 order tests → 2, `MoveGravityDrag`'s 2 dead branches gone; `after_move` added |
| `core.rs` (travel_air + move_body) | 818 | **815** | the tail is one `after_move` call; `0.98` in `restitute`'s factors is `LIVING.drag_y` |
| `falling.rs` | 137 | **138** | `ITEM.tick(Order::GravityMoveDrag, …)` + its import (the one line added) |
| `pearl.rs` | 197 | 197 | `THROWABLE.advance(Order::GravityDragMove, …, 1.0, …)` |
| `projectiles.rs` | 315 | 315 | `ARROW.advance(Order::GravityMoveDrag, …, 1.0, …)` |
| `minecart.rs` | 368 | 368 | `MINECART.drag(v, true/false)` → `inertia(v)` / `friction_drag(v, v.y, 1.0)` |
| `sim.rs` | 2465 | 2465 | the falling block reads `ITEM`; the mob-tick copy is one `after_move` call |
| `tests/jar.rs` | 4696 | 4696 | `FALLING_BLOCK` → `ITEM` (2 asserts), `tick` gains its order |

**−6 code lines, not ~60.** The estimate counted the rows' bodies; a row is one line
whatever it holds, so deleting values (5 water gravities, 3 orders, 1 water drag, 2 dead
branches) is a *duplicate* reduction, not a line one. The other place the estimate looked
for lines — `travel_air`'s tail (`advance(MoveGravityDrag)`) — cannot shrink: the vertical
term (bump, levitation, slow-falling gate) is the player's, and only the drag around it folds.

## Rows that prove it

- `cargo test -p law --lib` → **100 passed**, `--test jar` → **21 passed** (9,119 rows in
  `tests/data/*.tsv`), `--test replay` → **31 passed, 5 ignored** (220 s), run after the last
  edit. Nothing moved: `falling.tsv` 20, `movement_wired.tsv` (72 `BUBBLE_COLUMN`, 36
  `FLY_TRAVEL`, …), `THROW_TRAJ` 40 + `ARROW_*` in `projectiles_and_redstone`, `MC_TICK` 151
  in `vehicles_and_wormholes`. `replay`'s `event_face` also passed: it jumps the event face
  over its extremes and requires it to equal stepping the core tick by tick, so the new
  `travel_air` tail is bit-identical to the old one on that corpus too.
- **Not judged here, out loud:** `--test replay` says `No recorder fixtures in lab/fixtures;
  L0 has not run`, and `tracks` returns early (`no recordings at …/recordings`). So the 18
  replays in `track_gate.txt` and the 5 L0 control pairs were **not measured** in this
  worktree, and the 5 L0 pairs/4 mutants claim is **not verified**.
  Of the 4 mutants, only `mutant-axis-tie` is caught locally (`jar_collision_corpus`,
  `jar_intersection_corpus` both FAIL under it, as they should); `mutant-step-up`,
  `mutant-edge-backoff` and `mutant-ceiling` leave lib 100/100, jar 21/21 and replay green
  here — their witnesses live in the recordings/L0, so this fold's riskiest hunk
  (`after_move`) is pinned locally only by the jar tables and `event_face`.
- Bit-identity argued, not assumed: `friction_drag(v, vy, f)` writes `vy` only to `v.y`
  and reads nothing else, so `v.y = <vertical>; friction_drag(v, v.y, f)` is the old
  `friction_drag(v, <vertical>, f)`, bit for bit; and `0.98f32` → `LIVING.drag_y` is the
  same literal (the row's `drag_y` *is* the living vertical drag).

## Design decisions worth your veto

1. **`after_move`, not `advance(MoveGravityDrag)`.** `travel_air`'s move is `move_body`,
   which rewrites `s.velocity` (restitute, speed factor) and needs `&mut s`; a vertical
   hook closure needs `&s` at the same time, so one call cannot hold both (`&mut s` in the
   move closure conflicts with `&s` in the hook, and `s.velocity` cannot be lent to
   `advance` while `s` is captured). So the MGD pipeline is the row's second face and
   `Order` keeps only `GravityMoveDrag`/`GravityDragMove` — which is where
   `MoveGravityDrag`'s two unreachable branches go. If you want the literal
   `advance(Order::MoveGravityDrag, …)`, it needs `advance`'s move closure to take
   `&mut Vec3` and write the moved velocity back, plus a dummy move at `core`/`sim`.
2. **`water_gravity: Option<f64>`** (`None` = same number in both media): `AbstractMinecart`
   is the only row that returns another number (0.005). Reads only inside `gravity`.
3. **`LIVING.water_drag` (0.8) is kept — your list said deletable and I could not.** It is
   unread through the row, but the field is read by `drag`'s water branch, `ITEM.water_drag`
   (`items::tick`) and `MINECART`, so an `Option` would need a fabricated identity at
   `items.rs:410`. Its 0.8 also equals `travel_fluid`'s water drag literal; the dossiers give
   `travelInWater` 0.8/0.9 as *that method's* constant and `getWaterInertia` as the arrow's
   0.6, so merging the two is a guess. A jar check decides it.
4. **`drag_y` is still written twice per row** (it equals `air_drag` in 5 of 6 rows; only
   `LIVING` 0.91/0.98 differs). Same species as `water_gravity`; not in my list, so not done.
5. `ITEM` now carries the falling block: a falling path must not read `water_drag` (0.99
   instead of 0.98). Nothing does — `gravity`, `friction_drag(…,1.0)`, `settle`,
   `tick(…, false)` — and `jar_falling_block_flight` + `jar_world_sim` pass.

## Left for a different wave

- `sim.rs`'s `FallingBlockEntity` pipeline (2084/2231) is still three calls: gravity, the
  bespoke `collide_with_shapes` + `settle` move (which returns the flags the landing gate
  reads), drag — `G M D` with a move `advance` cannot own. Folding it needs the move to
  become a pure function, which is the landing gate's business.
- `items::tick` runs the same drag with its own rest cadence and a caller friction
  (`ITEM.friction_drag(…, if on_ground { friction } else { 1.0 })` at `items.rs:436`); its
  order is `G (or fluid) M D` with a skipped move, so it is a scar by the module doc, but it
  is the next place `after_move`/`advance` should be judged.
- `bubble_column_contact` (17 lines, `body.rs`) is a block-inside rule parked in `body`; it
  reads like `block_hooks`, not a body row.

## Note on the checkout

The worktree is shared: `cell.rs`, `entity_contact.rs`, `items.rs`, `ticks.rs`, `sim.rs`,
`portal.rs` and others carry other waves' edits, and the green numbers above are that tree
at the time of my last run (`tests/jar.rs` also carried another wave's edits). My three
files are untouched by anyone else (`git diff`: body 112 changed lines, core 17, falling 3).

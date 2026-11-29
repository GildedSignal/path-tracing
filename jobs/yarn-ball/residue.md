# residue: what the sweep/shapes pair has left that nothing reads

Owned: `engine/law/src/basis/sweep.rs`, `engine/law/src/shapes.rs`. One line of `engine/law/src/lib.rs`
(say why below). Nothing else touched.

## 1. Landed: the contact-comparison chain

| where | what went | code lines |
|---|---|---|
| `shapes.rs:94-102` (was) | `face_comparisons(body, axis, plane) -> [bool;9]` + its 3-line doc | 6 |
| `basis/sweep.rs:10-11` (was) | `CONTACT_ZERO = 1e-7`, `CONTACT_HIT = 1e-5f32 as f64` | 2 |
| `lib.rs:37` (was) | `face_comparisons,` out of `pub use shapes::{…}` | 1 |

Why it was free. The function was reached by exactly two things: `lib.rs`'s re-export and its own array
literal (`shapes.rs:99-101` is a `[bool; 9]` value, not a struct — same conclusion: nothing reads it).
`grep -rn face_comparisons` over the whole tree (target/ and .git/ excluded) finds only those two lines plus
historical job prose (`jobs/law-grouping-audit`, `jobs/pin-rederive`, `jobs/u2b*`, `jobs/warm-floor`). No test,
no `tests/data/*.tsv` row, no replay, no flight names it. `jobs/pin-rederive/pinx` — the only thing in the
repo that calls into a law `ShapeView` from outside the crate — depends on
`D:/path-tracing-wt/u2b-astra/engine/law`, a different worktree, and does not name it.

The doc comment claimed "Set compilation pulls these predicates back through its exact addition maps". Checked:
there is no second copy anywhere — `grep 1e-7 engine/law/src/pattern.rs` is empty. The live copies of those
comparisons are inside `ShapeView::collide_report` (`shapes.rs:438-513`), untouched.

Rows did not move. Full `cargo test -p law` on a frozen copy of `HEAD` (3cf05892) with only my three files
applied: lib 99/99, jar 21/21, replay 31 passed / 5 ignored, perf_core 2/2. The same jar binary on unmodified
`HEAD` is also 21/21, so the verdicts are identical, not merely green. `cargo check --workspace --all-targets`
passes; the two `law` warnings are pre-existing (`codec_proof.rs:89` unread fields, `core.rs:1140` unneeded
`mut`), none caused by this edit.

Code lines (`PER_FILE=1 perl scripts/law-lines.pl`, before → after): `shapes.rs` 492 → 486, `sweep.rs` 130 →
128, `lib.rs` 91 → 90; the three together 713 → 704.

**The `lib.rs` line is outside the two files I own.** The task names it explicitly ("delete the chain and the
re-export"); leaving it would not compile, since it is a re-export of the deleted item. One line, no other file
touched.

## 2. What still has no caller outside its own `#[cfg(test)]`

Method, because the compiler cannot answer this: `dead_code` never fires on `pub` items of a lib, so the crate
being warning-clean says nothing about them. I enumerated every `pub`/`pub(crate)`/private item in the two files
(87 `fn`/`struct`/`enum`/`const` declaration lines: 70 in `shapes.rs`, 17 in `sweep.rs`, one the in-file test) and grepped each,
with receiver-typed greps (`\.collide(`, `\.coord(`, `.get(axis`, `\.kind()`,
`\.intersects(`, `\.multiply(`, …) for the names that collide with unrelated identifiers. The `pub(crate)` and
private ones are covered by the compiler: they produce no warning, so they all have callers.

| symbol | where | callers | note |
|---|---|---|---|
| `Outcome::kind` | `sweep.rs:13` | **none at all**, not even a test | 1 line. The only function whose job is to let a consumer classify a contact; nothing classifies one. |
| `VoxelShape::collide` | `shapes.rs:353-355` | only `shapes::fast_path_tests::single_box_collide_equals_general_path` (`shapes.rs:607-608`) | exactly the requested case: no caller outside its own `#[cfg(test)]`. |
| `ShapeView::collide` | `shapes.rs:435-437` | `VoxelShape::collide` and the same in-file test | so: test-only by transitivity. It is also the only door into `collide_report` that passes a throwaway `&mut Outcome::Free` — a report that goes nowhere. |
| `ShapeView::coord` | `shapes.rs:415-418` | `sweep.rs:133` (step-up) and `tests/jar.rs:2474-2475` | no non-test law code outside the sweep pair. The jar harness reconstructs Aabbs with it, so it does touch a witness file. |
| `ShapeData` (the type name) | `shapes.rs:255-262` | name used only inside `shapes.rs`; `engine/native/src/resident.rs:47` and `engine/plan/src/source.rs:163` read `shape.coords` through `Deref` | alive through `Deref`; `pub` on the type and on `coords` is what makes that readable. Not dead, but no one names it. |
| the contact payload: `AxisContact.{axis,bounds,body,wanted,moved,outcome}` | `sweep.rs:18` | written at `sweep.rs:24` and inside `axes` (`sweep.rs:78-98`); every other impl is a forwarder (`footprint.rs:259`, `plan/src/source.rs:26,93`) or the no-op default (`world.rs:356`) | **no reader of any field anywhere in the tree.** The side-channel is write-only: 6 fields carried per axis to a method that does nothing with them. |
| `Outcome` payload (`plane`, `remainder`), the `Clamp`/`Hold` distinction | `sweep.rs:11` | `plane()` is read inside `sweep.rs:87`; outside the file, nothing | the classification `Outcome` exists for is never consumed; `kind()` (above) is the proof. |

Rows: none of these has one. I deleted nothing here — `pass`/`Outcome`/`AxisContact` leave my two files
(`world.rs`, `footprint.rs`, `plan/src/source.rs`), and the surface is `pub`, so removing it is a decision, not a
cleanup. Report only, as asked.

## 3. The "4 x 5 box walk" in `shapes.rs`: not found; here is what is there

I could not find a 4 x 5 walk in `shapes.rs` at HEAD (486 code lines post-edit). Searched: every `for` in the
file, `0..4`/`0..5`/`0..=4`/`0..=5`, `[4]`/`[5]`, the strings `4 x 5` / `4x5` / `box_cells`, and the git history
of the file (`git log -S"0..4"`, `-S"0..5"` → no commit ever had such a loop). `basis::ray::between_corners` has
exactly four call sites, all in `ray.rs` (96, 112, 113; plus the static branch at 87-92), and no caller in
`shapes.rs`.

Three walks do exist in `shapes.rs`, none a duplicate of `between_corners`:

1. `ShapeView::intersects` (`shapes.rs:516-532`) — the only walk whose *set* is a corner-derived box: per axis the
   index range from `overlap_range`, then `for x { for y { for z } }` with an early return on the first full cell.
   This is the closest twin, and `between_corners` (`ray.rs:57-73`) is `BlockPos.betweenCornersInDirection`: same
   shape of loop, different element (shape grid index vs `BlockPos`), different order (x,y,z vs `axis_order`).
2. `Aabb::collided_along_view` (`shapes.rs:220-242`, nest at 225-227) — walks one shape's boxes `0..nx × 0..ny ×
   0..nz`, skipping empty cells, testing `contains`/`clip` of a swept centre segment. A box set of a shape, not a
   cell box.
3. `VoxelShape::boxes` (`shapes.rs:276-311`, the same nest at 296-298) — builds the `full` grid.

Why not one `box_cells` helper even for the closest pair. The enumeration is 5 lines; what differs is the
contract, not the lines:

- **The order is witness-pinned.** `between_corners` iterates `axis_order(direction)` (Y, then the larger
  horizontal) because that is the order `BlockGetter.forEachBlockIntersectedBetween` visits cells, and the order
  is what makes a ray report a cell first; `sweep::axis_order` even carries a `mutant-axis-tie` feature because the
  tie is a decision. `intersects` iterates x,y,z. A shared helper must take the order as a parameter — it then
  saves the nest and nothing else, an indirection on three witness-pinned paths.
- **`between_corners` folds the sign and the start corner into the loop** (`start[i] = min or max` by sign). A
  generic helper must either take a corner pair + direction (i.e. become `between_corners`) or take normalized
  lo/hi, and then each caller re-derives the corner — a second computation of the same fact, which the principles
  forbid.
- **The lines are not in the walk.** In `intersects` the 5-line nest is the cheap part; `overlap_range`
  (`shapes.rs:536-580`, the `IndirectMerger` merge with its 1e-7 tolerance and `pending`/`previous` state) is what
  decides *which* indices are walked, and a shared walk leaves all of it in place. So the fold buys nothing where
  the code actually is.

## 4. `sweep::collide`'s step-up candidates: not a cell walk, cannot share one

`sweep::collide` (`sweep.rs:119-152`) never walks cells. It calls `world.visit_collisions(bounds, context, …)`
(`sweep.rs:134`); the *world* enumerates cells × shapes (`visit_collision_cells` in `world.rs`/`sim.rs`), and the
closure only reads each collider's Y planes (`shape.coord(1, i)`, `sweep.rs:136`) to build a set of candidate
heights: non-negative, not the tick's landed height, `≤ step`, `total_cmp`-ascending, de-duplicated
(`sweep.rs:136-143`). So:

- the element differs (a collider shape vs a cell),
- the producer differs (the world query vs a corner pair),
- the order differs (float `total_cmp` ascending vs an axis order).

One `box_cells` helper cannot serve both. What the step-up *does* share with the shapes module is already shared:
`ShapeView::coord` / `coords[1]`, and `World::visit_collisions`' contract (`ShapeView` + `&mut bool`) — no new
helper needed, no lines to save.

## 5. For another wave (not my files)

- **The write-only contact channel.** `Pass::report` (`sweep.rs:26-28`) + `AxisContact` + `Outcome` cost a per-axis
  call carrying 6 fields into `world.rs:356`'s no-op. Nothing reads a field (table above). If the integrator
  wants it gone it is ~12 lines in my pair (`Pass`, `AxisContact`, `Outcome`, `Outcome::kind`) plus `world.rs`,
  `footprint.rs:259`, `plan/src/source.rs:26,93`. It is `pub` API, so it was left.
- **`overlap_range` + `ShapeView::intersects` ↔ `ray::clip_shape`'s `grid_cells` walk** (`ray.rs:168`): both walk the
  same grid with the same `is_full` predicate, and `intersects`' whole job is "does the sweep touch a full cell".
  Ray owner's fold, judged by the 511 `rays.tsv` rows.
- **Pre-existing, not mine:** `codec_proof.rs:89` unread fields; `core.rs:1140` unneeded `mut`.

## 6. What is not done, and one caveat about the numbers

- **Not measured:** A/B timing; no `perf_core` delta is expected (the deleted symbols were unreachable) and
  `perf_core` 2/2 passes.
- **Caveat, important for reproducing:** the shared worktree was mid-flight while I worked — `fluid.rs` was
  deleted and re-created, and 17 other files under `law/src` changed under me. Every before/after number above
  therefore comes from a frozen copy of `HEAD` 3cf05892 (`git archive`) with only my three files applied, built in
  its own target dir: that is the measurement of *my* change, against a tree no one else was editing.
- **In place, at the end of my work:** `cargo build -p law` is clean, `cargo test -p law --lib` is 99/99. The jar
  test binary does **not** compile in place right now, and not because of me: `tests/jar.rs:1977,1997,4517` still
  import `law::minecart::Rails`, `law::portal::PortalWorld` and `WorldMut`, which reduction #2 (four traits → one
  cell query) is removing in real time. Whoever lands that fold has to re-point those three imports; my three
  files are untouched by it.
- Two attempts rule: no hunk was reverted, no test weakened, no tolerance added.

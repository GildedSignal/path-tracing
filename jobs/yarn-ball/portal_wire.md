# portal_wire: the portal law gets a world

**The law's biggest unflown block now flies.** Measured at `2261fc29`: `grep -rn "portal::" engine/law/src`
finds two type imports and no caller — the 484 law lines of `portal.rs` were reached only by
`tests/jar.rs`, on a `TestPortalWorld` that answered `column_top` with its own synthetic ground and
swallowed the writes. `portal_wire.rs` is the seam that hands them `SimWorld` over the engine's
`World`, and 112 jar-witnessed rows now run through it.

Files: `engine/law/src/portal_wire.rs` (**0 → 101 law code lines**, `PER_FILE=1 perl
scripts/law-lines.pl`), `engine/law/tests/portal_wire_witness.rs` (252 lines, 4 tests),
`engine/law/tests/data/portal_wire.tsv` (112 rows), and **one line in `engine/law/src/lib.rs`**
(`pub mod portal_wire;`) — a new src file cannot be a module without it, and nothing else in that
file changed. Crate: `law 17,352 → 17,454` code lines in 51 → 52 files, `9,119 → 9,240` counted
witness lines in 19 → 20 tables; every other file is untouched.

## The generator, as a programmer would write it

A portal is three facts, and the law already had all three; what it lacked was a world to ask:

```rust
column_top(cell, x, z, dims) = first y at or above the column's topmost cell that
                               blocks_motion() or holds a fluid          // MOTION_BLOCKING
Wire { world, dims, writes }  : WorldMut — cells and edits from `world`, `dims` from the
                               dimension, `column_top` from `column_top`, every `set_flags`
                               logged in order with its flags            // the write log
exit_portal(world, dest, axis, is_nether, candidates, existing_frame, spectator)
    = find_closest_portal_position(world, ...) -> Some(at) => existing_frame(at)   // no write
                                             -> None      => nether_exit(.., None, ..)  // build
cross(entry, entry_axis, exit, exit_axis, (w, h), from)
    = transit(from, entry_axis, exit_axis, exit_position(exit, exit_axis,
              relative_position(entry, entry_axis, from.position, w, h), w, h))
```

`column_top` is the jar's `Heightmap.Types.MOTION_BLOCKING`, and the law already carried its
predicate as data: `Rules::blocks_motion` (`basis/cell.rs`), the same field `is_solid` reads. No
number is invented anywhere in the file.

## Rows run

- `cargo test --offline -p law --test portal_wire_witness` — **4 passed, 0 failed** (12–15 s;
  the cost is the heightmap scan, 1,089 columns × the column height per build, named below).
- `cargo test --offline -p law -- --skip event_face` — **101 lib + 21 jar + 4 portal_wire + 30
  replay + 2, 0 failed, EXIT=0**. `event_face` is the pre-existing hang (`5 ignored`, `1 filtered`),
  unchanged by this branch.

**112 rows, and every expectation is the jar's, byte for byte.** Both row sets were generated from
`engine/law/tests/data/mounts_breath_void.tsv` with a `sed` of the tag — `portal` → `PORTAL_BUILD`
(72 rows: frame corner, write count, FNV hash of the write log) and `poi` → `PORTAL_POI` (40 rows:
the closest record). The source table and its 21-test jar suite are untouched; `git status` on this
branch shows four paths, three new and one line.

What each re-run buys:

| table | what it ran on before | what it runs on now |
|---|---|---|
| `PORTAL_BUILD` 72 | `TestPortalWorld::cell` = a formula, `column_top` = `ground(x, z)`, writes counted in a field | `SimWorld` over a `BoxWorld` of the same cells — the engine's `cell`, the engine's `set_flags` cascade (flag 3 updates neighbours, flag 18 withholds them), and `column_top` read from those cells |
| `PORTAL_POI` 40 | `has_horizontal_axis` = constant `true` | the candidate records are `nether_portal` cells in the world, so the filter is the world's answer |

The fourth test is the crossing, which has no row to inherit: it builds an entry and an exit frame in
the engine's world for the four axis pairs, crosses a player-sized body through
`relative_portal_position -> exit_position -> transit`, and asserts what the *world* adds — the body
lands inside the exit frame's own cells (2 across, 3 up, on its floor, in its plane), the yaw turns
only on an axis change (`yaw_offset`), the pitch is unchanged, and a same-axis crossing does not turn
the velocity. The arithmetic's bits are already judged by the 36-field `PORTAL_TRANSIT` rows of
`vehicles_wormholes.tsv`; duplicating them here would be a second copy of one fact.

## The witness gaps, named

1. **The exit frame's read-back from cells is not ported.** `NetherPortalBlock.getExitPortal` calls
   `BlockUtil.getLargestRectangleAround(pos, axis1, limit, axis2, limit, pred)` to turn the found
   record into a `BlockUtil.FoundRectangle`. `portal.rs` documents that "the caller reconstructs the
   existing POI's rectangle" and no caller exists, so `exit_portal` takes it as
   `existing_frame: impl FnOnce(BlockPos) -> FoundRectangle`. That is a seam, not a rule: the port is
   ~60 lines (`getLimit`, `IntBounds`, `getMaxRectangleLocation`, a histogram maximum) and its
   witness is the round trip against `createPortal`'s frames — every one of the 72 rows builds a 2×3
   inside that the read-back must recover exactly. **This is the next lane on this file.**
2. **`SimWorld` reports `max_y = 319` for every world and has no heightmap.** `portal_wire::Wire`
   supplies the row's `dims` and the heightmap per call; the *sim* still carries neither. A portal
   step inside `sim.rs` must pass the dimension's bounds in, not read `SimWorld::dims`.
3. **The heightmap read is only sound before a write.** `createPortal` reads every column's top
   before its first write, which is why reading the cells rather than a stored map gives the jar's
   answers on all 72 rows; a rule that wrote and then asked would need a captured heightmap. The cost
   is the 12–15 s the suite takes: 1,089 columns × the column height per build, in debug.

## Riskiest thing touched

`lib.rs` (one line). Everything else is new files. The law's own behaviour is untouched — the diff
adds no rule to `portal.rs`, and the 112 rows it adds are the jar's numbers re-pointed at the
engine's world, so a wrong seam shows up as a moved row rather than as a new green test.

## For other waves

- **`sim.rs` (not mine)**: the portal step itself — `Entity.handlePortal`'s place in the tick calls
  `portal_wire::exit_portal` (or `portal.rs` directly with a `Wire`), and `PortalProcessState`
  already holds the 80/10-tick clock. That is what makes a player actually cross.
- **`basis/cell.rs`**: `WorldMut::column_top`'s default is the sky. A world that carries a heightmap
  should override it; `portal_wire::column_top` is the reference implementation of the answer, and
  the inventory's warning stands — absorbing it into the trait's default would move the 72 `portal`
  rows of `mounts_breath_void.tsv` if it disagreed with their `ground(x, z)`.
- **`BlockUtil.getLargestRectangleAround`** (gap 1 above): a port lane, ~60 lines, witnessed by the
  round trip. It is the only thing between `exit_portal` and a crossing that needs no caller-supplied
  frame.

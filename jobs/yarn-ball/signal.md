# signal: the redstone power row (interact.rs, world_hooks.rs)

## The generator, as a programmer would write it

A redstone source is one row and one query:

```rust
pub type Power = (u8, Option<Direction>);          // (signal every side sees, the one face it reaches)

pub const fn direct(power: Power, dir: Direction) -> u8 {   // getDirectSignal(d)
    match power.1 {
        Some(face) => crate::redstone::signal_on_face(power.0, face, dir),
        None => 0,
    }
}
```

`getSignal`/`ownSignal` = `power.0` to every side; `getDirectSignal(d)` = `power.0` when
`Some(d) == power.1`, otherwise `0`. State: the block's own `powered`/`signal` field plus its attach
geometry. Parameters: `.0` the signal scalar, `.1` the single emitting face. Pure, no allocation, no
world access beyond nothing at all. The arithmetic is not restated: `binary_signal` supplies `.0`
where the source is on/off, `signal_on_face` supplies the face test.

Each class is one parameter row, `power()`:

| instance | where (before) | `.0` | `.1` |
|---|---|---|---|
| lever | `interact.rs:253-262` | `binary_signal(powered)` | `connected_direction()` |
| pressure plate | `world_hooks.rs:448-456` | `signal` (0..=15, binary or weighted count) | `Direction::Up`, hardcoded |
| button | `world_hooks.rs:566-573` | `binary_signal(powered)` | `connected_direction()` |
| tripwire hook | `world_hooks.rs:719-730` | `binary_signal(powered)` | `facing` |

**Differences that are parameters:** the face expression (three different ones, one hardcoded), and
whether `.0` is a binary 15 or a counted 0..=15.

**Differences that are not:** all four answer on exactly one face, none emits a different signal on
its two sides, and the face test is the same one in every case. `.1 = None` is unreachable from
these four; it is the row's parameter for a cell that powers nothing directly — which is what the
`_ => 0` arm of sim's dispatch is today.

**The face is not a function of `kind()`.** Plate = `Direction::Up` by hardcode, lever/button =
`getConnectedDirection` (`Floor→Up`, `Ceiling→Down`, `Wall→FACING`), hook = `FACING`. Reading it
from the block kind flips the plate's powered bit and moves `A_CASCADE`'s iron_door row in
`tests/data/world_sim.tsv` from tick 5 to tick 4. Each class therefore keeps its own face
expression, inside its own `power()`.

## Files changed (`PER_FILE=1 perl scripts/law-lines.pl`)

| file | before (HEAD) | after | Δ |
|---|---|---|---|
| `engine/law/src/interact.rs` | 283 | 289 | **+6** (the row lands here) |
| `engine/law/src/world_hooks.rs` | 874 | 865 | **−9** |
| the two files together | 1157 | 1154 | **−3** |

`signal_on_face` call sites in the two files: 4 → 0. `binary_signal` sites: 4 → 4 (three are now the
`.0` parameter of a row; the fourth is `update_button`'s *next* pulse, not a current source). Four
hand-written `(signal, face)` compositions → one row; four pairs of bodies → four one-line
delegations (`signal`/`own_signal` = `self.power().0`, `direct_signal` = `direct(self.power(), dir)`)
plus the three `#[inline]` attributes they carried, deleted.

## Rows that prove it (all bit-identical; nothing moved)

- `cargo test -p law --lib`: **99 passed** on HEAD+this change (100 in the worktree with the other
  waves' new test). Includes `interact::part6_tests::lever_pull_support_cells_and_signal_table`,
  which pins all six directions of the lever row.
- `cargo test -p law --test jar`: **21 passed**, incl. `jar_world_hooks` (lever / plate / button /
  tripwire hook ⇄ `world_hooks.tsv`) and `jar_world_sim` (the `A_CASCADE` cascade — the row a wrong
  plate face would move).
- `cargo test -p law --test replay`: **31 passed, 5 ignored** — the same counts as before the change.
- `cargo test -p law --doc`: 2 passed. No warning from either file.

## Left over, and whose file it needs

1. **sim.rs (not mine).** The four delegations stay because sim.rs calls them: `l.signal()` (1129),
   `b/p/h.own_signal()` (1131-1133), `x.direct_signal(dir)` (1153-1156). With
   `power_of(cell) -> Power` — five arms: the four `power()` rows plus `_ => (0, None)` — sim's two
   sensor matches become `power_of(cell).0` and `direct(power_of(cell), dir)`: about −8 lines there
   and the 8 delegation lines here. That hunk needs sim.rs, so it is reported, not made.
2. `own_signal` is a scalar-only view of the row; world_hooks' three internal callers (518, 613,
   663) can take `.power().0` and the wrapper then has no caller of its own.
3. Also not mine: `connected_direction`/`support_pos` are exact twins between the lever (interact)
   and the button (hooks), 8 code lines. Same row, different query — the support face is
   `.1.opposite()`, which is why `Option` must not be unwrapped blindly there.

## The riskiest thing I touched

Dropping the three `#[inline]`s. They are codegen hints on `const fn`s that are now one-line
delegations; the release profile is `codegen-units = 1` + `lto = "thin"`, so no cross-CGU inlining
decision can depend on them, and no witness can see them. **Not measured:** `perf_core`'s benchmark
is `#[ignore]`d and exercises only `redstone_wire_target_strength`, not the sensor path; if a debug
benchmark later regresses, these three lines are the knob.

## Two red things in the shared worktree, not from my files

While I worked, the tree failed to compile twice from other waves' edits in flight: `world.rs:69`
`Amount::from_raw` not found, duplicate `is_mergable` / `are_mergable` / `stack_merge` /
`merge_survivor_state` in `items.rs:570-593`, and once `unexpected closing delimiter` building the
`jar` target. All the evidence above was taken in an isolated copy — HEAD with only these two files
changed (`/d/path-tracing-target/w2-signal-tree`, target dir `w2-signal-iso`) — so the numbers are
this change's, not the worktree's mixture.

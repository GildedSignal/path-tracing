# fold-cell: a cell is a row, read once or read around

Spec and measurement only. Base `907d471a`, worktree `D:/path-tracing-wt/foldspec-cell`, branch
`w15/foldspec-cell`. **`engine/` is untouched** — nothing here is compiled against the tree, and
every number below is printed by a command quoted beside it. One file is written: this one.

The fold: `cell` (661 lines) becomes a generator by exposing the pair a generator needs — **one read
(`around`) and one write (`Writes`)**, both already written once elsewhere in the tree — so that
`fluid`, the fire spread and the hook table stop being modules because each is that read applied to a
row. The deletions total **687 measured lines**, and the measurement that decides the class tree is
in §5: the jar's 41 hook bodies inherit **nothing**, so the tree is a column.

---

## 0. What is already true, so the fold can be checked rather than believed

**`cell` is not a generator, and the basis says so itself.** `basis/mod.rs:5-12` opens by listing
the generators — `body`, `sweep`, `ray`, `clock`, `scale` — and `cell` is not among them; it is
declared at `mod.rs:14` and the prose never reaches it. That is the map's sentence
(`map/architecture.md` §1: "`cell` is not a generator — a table loader") written by the code.

**The cycle is exactly six modules wide.** `basis/cell.rs` imports from ten feature modules
(lines 8, 9, 408–416); of those, exactly six import `basis::cell` back:

| back-edge | what `cell` takes from it | where |
|---|---|---|
| `block_hooks` | `xz_offset_from_keys`, `get_seed`, `BAMBOO_MAX_HORIZONTAL_OFFSET`, `SPELEOTHEM_MAX_HORIZONTAL_OFFSET` | 8, 300, 396–397 |
| `interact` | `AttachFace`, `DoorHalf`, `LeverState` | 410 |
| `minecart` | `RailInfo`, `RailShape` | 411 |
| `place` | `DoorHinge`, `DoorPlaceState`, `Half`, `ScaffoldingState` | 414 |
| `portal` | `DimensionHeightBounds`, `WorldBorderBounds` | 415 |
| `world_hooks` | `ButtonState`, `PressurePlateKind`, `PressurePlateState`, `TripwireHookState`, `TripwireWireState` | 416 |

Sixteen types, two functions, two constants — **and every one of the sixteen is a payload of
`CellState`'s variants** (`basis/cell.rs:493-512`). The cycle is not a file layout accident: the
basis cannot stop importing the features while the basis is the thing that decodes feature state.

**The generator already answers every hook, and the table drops most of the answers.**
`engine/world/tools/ModelTable.java:36-81` holds `HOOKS`, keyed by the class that implements each of
`entityInside` / `stepOn` / `fallOn` — and `ModelTable.java:82` holds `HOOK_BASE`, which is nothing
but the parent of each of the three (`BlockBehaviour`, `Block`, `Block`): the generator already names
the `parent` value §5 finds the tree does not need.

```
entityInside 26 entries    stepOn 7 entries    fallOn 9 entries        = 42 class→answer pairs
```

(26, not 25: the first entry is `BlockBehaviour`, the base. 25 of the 26 are block classes.)

`models.tsv` (591 rows, 22 columns) emits the `entityInside` answer in column 14 and the `stepOn`
answer in column 15 — and drops the rest at `ModelTable.java:197`,
`inside.equals("world") ? "none" : inside`, and `step.equals("hotFloor") ? "hotFloor" : "none"`.
**Thirty-three of the 42 pairs carry a fact** (the other nine are the base's `none`); the table keeps
**15** of the 33 — fourteen `entityInside` answers and `hotFloor` — and **drops 18**: eleven
`entityInside` `world`s, four `stepOn` `world`s, two `fallOn` `world`s and `dripstone`. Here are
all eighteen, and where each is re-derived by hand today:

| dropped answer | classes | re-derived in |
|---|---:|---|
| `entityInside` `world` | 11 | `NonPlayerHookBlock` (7: Crop, PitcherCrop, Eyeblossom, LilyPad, Frogspawn, Hopper, DetectorRail) · `big_dripleaf_entity_inside` (1) · `world_hooks`' button/plate/tripwire (3) |
| `stepOn` `world` | 4 | `NonPlayerHookBlock` (SculkSensor, SculkShrieker, RedStoneOre, TurtleEgg) |
| `fallOn` `world` | 2 | `player.rs:47 farmland_trample_threshold` (6 `FALL_FARMLAND` rows) for Farmland; **TurtleEgg's crush is in no module** |
| `fallOn` `dripstone` | 1 | **no module** — `grep -rn dripstone engine/law/src` finds only the offset constant |

Sixteen of the eighteen are a second copy of a fact the generator already computed; two are simply
missing, and one of those, `TurtleEggBlock.fallOn`, is the only hook answer in the jar with no
witness anywhere.

**Three silos have no production caller.** Measured with `grep -rn "fire::" engine/`,
`grep -rn "fluid_flow::" engine/`, `grep -rn "evaluate_entity_inside\|evaluate_step_on\|HookContext"`:

| module | production callers | witnesses |
|---|---|---|
| `fire.rs` (248) | **0** — `fire.rs` is declared at `lib.rs:87` and nothing calls it | `tests/fire_witness.rs` (339), `fire.tsv` 35 rows |
| `fluid_flow.rs`'s composed turn (`Rule`, `ORDER`, `Level`, `Turn`, `Neighbours`, `Around`, `relax`; 26–156) | **0** — `sim` calls the *row functions* (`should_spread_liquid`, `get_new_liquid`, `spread_write`, `compute_spread_directions`) and re-states the turn itself | `tests/fluid_flow_witness.rs` (328), `fluid_memo.rs` (371), `fluid_flow.tsv` 85 rows |
| `block_hooks.rs`'s hook table | **0** — `NonPlayerHookBlock` is constructed only in `tests/jar.rs` | 31 `HOOK_*` rows in `world_items_vehicles.tsv` |

That is the shape of the wave: three rules whose only reader is the witness that proves them. The
fold is therefore **not** "delete the module" (that would move a witness). It is: the rule becomes a
row, the row is read by the same function the world already uses, and the witness reads the same row
and gives the same verdict.

---

## 1. The interface: one read and one write

```rust
/// One cell's row. Exists today as `StateId::block_at(p)` (`basis/cell.rs:289`); the fold widens
/// the row, it does not move the function.
impl StateId { pub fn row(self, p: BlockPos) -> &'static Block }

/// The same read, eleven times, in one order: the cell, six faces, four sides.
/// The shape of `growth::around` (`growth.rs:123`) with the light left to the caller.
pub fn around<W: WorldMut>(w: &W, p: BlockPos) -> Around

/// What a rule answers: the writes it makes, or nothing. `growth::Writes` (`growth.rs:215`),
/// which is already general enough — a cell and the cell above it, each with an update flag.
pub struct Writes { pub own: Option<StateId>, pub above: Option<StateId>, pub own_flag: i32, pub above_flag: i32 }
```

**One function to read and one to write — and both are already in the tree.** `growth.rs:123` is the
read (`pub fn around(world: &impl WorldMut, pos, sky_darken, light) -> Around`, which asks
`world.dims()` and walks the column below through `world.cell`); `growth.rs:250` is the write
(`pub fn act(cell: StateId, around: &Around, rule: &Rule, draw: Draw) -> Option<Writes>`, returning
`growth.rs:215`'s four-field `Writes`). That pair is the interface this spec asks for, already
written — in a 410-line feature module, which is the wrong side of the cycle. Answering the brief's
"one function, or two": **two, and they are the two `growth` wrote** — a read (`around`) and a write
(`Writes`); everything else in this spec is a row.

`fluid_flow::Around` (`fluid_flow.rs:85-108`, "the facts a level row reads for one cell: the cell
query's answers, taken once") is the same read declared a second time, and it has **no constructor at
all**: no production code builds one (the only `Around {` in the module is inside its own `#[test]`,
line 461), while `sim.rs` builds the same eleven reads by hand in six functions
(`can_pass_through_wall` 1879, `can_hold_any_fluid` 1887, `can_hold_specific_fluid` 1897,
`fluid_can_be_replaced_with` 1907, `compute_new_liquid` 1927, `source_neighbor_count` 1968 —
**102 lines**, 1879–1980). Two copies of one read is the same defect as two copies of one rule.

So the read is `around`, and the order it reads in is the sweep's:

```rust
/// The cells of a box, in the jar's own order. Fire's window is 53 cells of it
/// (`fire.rs::spread_cells`, 135–139, `x` outer, `z` middle, `y` inner); the fluid's slope search is
/// radius 5 of it (`fluid_flow.rs:397-446`, memoised in `StackSpreadCache`); a hopper's suck box, a
/// shulker's band and a blast's exposure walk are the same walk with other bounds.
pub fn cells_in(lo: [i32; 3], hi: [i32; 3]) -> impl Iterator<Item = BlockPos>
```

Placement of `cells_in` is the one naming decision I hand over (see §7): `sweep` owns **the order**
(`basis/sweep.rs:32`, `axis_order`) and never walks cells; `ray` owns **the walk**
(`ray::cells`, `ray::cells_along`). The port map's own `folds-when` for fire says *"ray takes a face
set and an ignition row"* (`scripts/port.map.tsv:16`), so `ray::cells_in` is probably the right home
and `sweep` keeps `axis_order`. Either way it is one function and the five lines of `spread_cells`
(135–139) go.

**Why not three functions, and why not a trait.** A trait would be the four world adapters again
(`cellquery.md` already folded four traits into `WorldMut`, 16 declarations). What is missing is not
an abstraction over worlds — `WorldMut` is sufficient — it is that **the row is not wide enough and
its widening has no reader**. Every silo today re-derives the same row: `CellState::kind()` 72 lines,
`NonPlayerHookBlock` 49, `fire::odds` 67. One function returning one row makes those three decodes
the same decode.

---

## 2. The three silos, before → after

**fluid** — "a relaxation of a height field over a cell neighbourhood" (`port.map.tsv:15`).
Before: the turn lives twice — `fluid_flow::relax` over `Around` (witness-only) and
`sim::run_fluid_tick` re-deriving it inline (production-only), each with its own neighbourhood.
After: `around` builds the neighbourhood once; `relax` is the turn; `sim::run_fluid_tick` becomes
`relax(...)` plus the six writes it already makes. The rows do not move: `fluid_flow.tsv`'s 85 rows
(11 `TURN`, 8 `GATE`, 8 `MASK`, 10 `SIDE`, 15 `SETTLE`, 11 `RELAX`, 7 `CONTACT`, 10 `SHAPE`,
5 `WATERLOG`) keep watching those functions, and `world_sim.tsv`'s 63 rows keep watching the world's
write log.

**fire** — "its odds and delays are rows, but its spread is a walk over a face set"
(`port.map.tsv:16`). Before: `fire::odds` is a 67-line name match over 175 `bootStrap`
registrations folded into 11 pairs and 2 colour collections — a *table written in Rust* — while
`fire.tsv` already carries the same fact as 14 `ODDS` rows. After: `ignite` and `burn` are two
columns of the model row, generated from `FireBlock.bootStrap` (measured `0-1819`; the table's
`8-1584` is the span its rows cite, per `provenance.md`); `spread_cells` is `ray::cells_in`.

**the hooks** — "`entityInside` / `stepOn` / `fallOn` as one rule table". Before: `HOOKS` in the
generator (42 class→answer pairs, 33 of them a fact) → 15 survive into `models.tsv` → the other 18
are re-derived in Rust (an 11-variant enum, ten `fn` arms, two arrays and a `find_map`), and two are
in no module at all. After: columns 14/15 stop collapsing `world`, a `fallOn` column arrives, and
one evaluator reads `row.hook`; the arms are rows.

**and `growth`, which already has the shape.** `growth.rs`'s 410 lines keep their rows (`Rule`,
`Need`, `Own`, `Above`, `Light` — `growth.tsv`'s 31 rows watch them) and lose only the cell reads
inside `growth::around` (`growth.rs:123-152`), which become `cell::around` plus the light the row
needs. It is not a fourth silo in this fold: it is the precedent the other three are folded towards,
and the reason the interface needs no invention.

---

## 3. The imports that break the cycle

The cycle breaks at **one point**, not sixteen: delete `CellState` and its payload types stop being
the basis's business.

- **`basis/cell.rs:493-512`** `CellState` (18 variants) and `486-491` `FallingKind` go: the family
  becomes a column of the row (`states.tsv`/`models.tsv`), and a rule that needs the family reads
  `state.row(p).family`.
- **The sixteen payload types stay where they are.** A rule in `interact` decodes its own inputs
  from the row (`state.direction("facing")`, `state.get("powered")`) — that is what `kind()` did for
  it, and it is four lines in the rule instead of a variant in the basis.
- **The two functions and two constants in `block_hooks`** (`get_seed`, `xz_offset_from_keys`,
  `BAMBOO…`, `SPELEOTHEM…`) are shape arithmetic over a position, and `models.tsv` column 22 already
  carries the offset spec (`parse_model` at `cell.rs:394-399` decodes `bamboo`/`speleothem` into
  those very constants). `get_seed` moves next to `WorldMut`; the constants become the row's
  `offset: Option<f32>`.
- **`portal`'s two bound types** are the level's bounds, not a portal rule; they are already the
  defaults of two provided `WorldMut` methods (`cell.rs:430-434`) and belong beside them.

After that, `cell` imports from `crate` (the row types) and from nothing that imports it: **six
back-edges → 0, and the ten imports → one.** The features keep importing `cell` — one way.

---

## 4. The deletions, with line counts

Measured spans (`wc -l` and `awk NR>=` on this base); "survives as" is what must exist afterwards.

| file | lines | span | deleted | survives as |
|---|---|---:|---|---|
| `basis/cell.rs` | 661 | 486–491 `FallingKind` + 493–512 `CellState` | 26 | a `family` column |
| | | 514–516 `DIRECTION`/`FACE`/`ANVILS` | 3 | the property names `states.tsv` already writes |
| | | 530–601 `kind()` — 53 quoted names, 6 `ends_with` families | 72 | `state.get(..)` at each rule |
| | | 611–617 `survive_rule()` | 7 | a `survive` column (3 values) |
| | | 634–649 `piston_kind()` | 16 | a `piston_kind` column (11 values) |
| | | 592–601 `rail_info()` | 10 | `rail_shape` + `powered_rail` columns |
| | | 619–628 `fluid_info()` | 10 | the row's `fluid` + `waterlogged` (already there) |
| | | 630–632 `is_waterlogged_container()` | 3 | `rules.water_container` (already there) |
| | | 8, 9, 408–416 the six back-edges | 11 | 0 |
| **cell.rs** | | | **158** | **+0 code, 11 generated columns** |
| `sim.rs` | 3548 | 1879–1980 the fluid neighbourhood query (6 fns) | 102 | `cell::around` |
| | | 2026–2145 the turn inside `run_fluid_tick` | 120 | `fluid_flow::relax` + the 6 writes |
| **sim.rs** | | | **222** | **~30 call sites** |
| `fire.rs` | 248 | 182–248 `odds()` | 67 | `ignite` + `burn` columns |
| | | 135–139 `spread_cells()` | 5 | `ray::cells_in` |
| **fire.rs** | | | **72** | **0** |
| `block_hooks.rs` | 1046 | 324–372 `NonPlayerHookBlock` (11 variants) | 49 | a `hook` column |
| | | 493–528 `turtle_egg_can_destroy` (34-line kind match) | 36 | a 3-value `permission` column |
| | | 579–655 `Ask`, `Fire`, `INSIDE`, `STEP_ON`, `evaluate*` | 77 | one evaluator |
| | | 657–729 the ten `fn` arms | 73 | 0 |
| **block_hooks.rs** | | | **235** | **~25 (the evaluator)** |
| **four files** | **2503** | | **687** | **~65** |

Net **≈ −622 lines** of law, and the generator grows by the two columns it already computes
(`ModelTable.java` 394 lines: stop collapsing `world` at 197, emit `fallOn`, emit the family). A new
block is then a row: its family, its odds and its three hook answers are columns, and no arm, no
enum and no name match is written.

---

## 5. The one measurement that settles whether a class tree is needed at all

**The question a class tree answers is whether behaviour composes.** A row can state a leaf: guards,
one action, done. It cannot state "my parent's body, then a delta" — that needs a parent pointer, and
a parent pointer is a column. So the tree is needed only if some block class's hook body is another
block class's body plus a delta.

**Command** (no JDK on this machine; the reader follows `lab/numbers/classdump.rs` — 482 lines,
committed — and adds JVMS §6.5's instruction-length table so an `invokespecial` operand can be
resolved; an opcode it does not know panics rather than shifting the decode). The whole probe is
**`probe.rs`, 524 lines, outside the tree in `D:/path-tracing-target/w15-foldspec-cell-probe/`**
beside the extracted `ex/` it reads — throwaway, not committed, re-runnable as-is:

```bash
cd /d/path-tracing-target/w15-foldspec-cell-probe
unzip -o -q /d/path-tracing-deps/minecraft-26.2-server.jar \
    "META-INF/versions/26.2/server-26.2.jar" -d .
unzip -o -q META-INF/versions/26.2/server-26.2.jar -d ex          # the whole class tree
rustc -O -o probe.exe probe.rs          # walks every Code attribute of every block class
./probe.exe ex
```

**Output** (26.2, `sha256 183c0499…8223e8`, the jar `fire.tsv` already names), verbatim but for the
per-class lines the block below omits:

```
ex/net/minecraft/world/level: 1312 class files, 9898671 bytes, every Code attribute walked instruction by instruction

## the jar's block tree: 326 classes in `world/level/block`, by steps up to BlockBehaviour
  0 steps: 1 classes
  1 steps: 92 classes
  2 steps: 125 classes
  3 steps: 62 classes
  4 steps: 10 classes
  5 steps: 1 classes
  35 classes do not reach BlockBehaviour inside the extracted tree
  deepest: WeatheringCopperChestBlock at 5 steps

## the three hook methods, per declaring class
  == entityInside: 25 declare, 4 invoke super, 1473 bytes of body, 0 inherit a non-base body (nearest declaring parent: 25 → BlockBehaviour (1b))
  == stepOn: 7 declare, 6 invoke super, 335 bytes of body, 0 inherit a non-base body (nearest declaring parent: 6 → Block (1b))
  == fallOn: 9 declare, 4 invoke super, 426 bytes of body, 0 inherit a non-base body (nearest declaring parent: 8 → Block (18b))
```

The 35 that do not reach `BlockBehaviour` are not block classes at all — interfaces, enums and
records that live in the same package (`Portal`, `SupportType`, `SoundType`, `SculkBehaviour`, …) —
so the package holds **291 block classes**, and 326 class files.

**The numbers.** 41 declared hook bodies over 291 block classes; **0** of them inherit a body from a
class that is not the base. Every `entityInside` body's nearest declaring ancestor is
`BlockBehaviour`, whose own body is 1 byte — a bare `return` — so even the 4 `super` calls resolve
to nothing. Every `stepOn` body's is `Block.stepOn`, also 1 byte, also `return`. Every `fallOn`
body's is `Block.fallOn`, 18 bytes, three invokes and no field reads: the fall-damage default. One
body is a bare pass-through (`BedBlock.fallOn`, 16 bytes, one `invokespecial`, nothing else).
**The deepest chain is 2, and the parent at its top is always the base.**

**The number it must beat: 1.** A class tree is needed only if at least one block class's hook body
is another block class's body plus a delta. Measured: **0**.
With 0, the tree carries no composition, and the honest representation is one row per block with one
`parent` value — which is the table that already exists, extended by the columns §2 names.

**Two controls, because a number from a class file is only worth its reader.**

1. *The reader against committed offsets.* `classdump.exe` on `FireBlock.class` reproduces every
   offset `fire.rs` and `fire.tsv` already cite: `canSurvive 0-40`, `tick 0-655`, `isNearRain 0-57`,
   `getBurnOdds 0-41`, `getIgniteOdds 0-73`, `checkBurnOut 0-121`, `getFireTickDelay 0-11`,
   `isValidFireLocation 0-52`, `bootStrap 0-1819`.
2. *The scan against the generator.* `ModelTable.java`'s `HOOKS` map — hand-written from the jar —
   names 26 `entityInside` classes, 7 `stepOn` and 9 `fallOn`; one of the 26 is `BlockBehaviour`,
   which lives in `block/state` and is therefore outside the package the scan walks. My bytecode
   scan, which shares no code with it, finds the other **25**, and **7** and **9**, class for class.
   Two instruments, one answer: the answers are a finite, enumerable, non-composing set — 41 bodies
   over 291 classes — and a set that size is a column.

**The census that sizes the column** (`states.tsv`, 1 196 blocks, decoded by `kind()`'s own rules):
`Plain` 1076, `TrapDoor` 21, `Door` 21, `PressurePlate` 16, `Falling(powder)` 16, `Button` 14,
`FenceGate` 12, and **twelve of the eighteen buckets hold three blocks or fewer**. **120 of 1 196
blocks (10.0 %) need a family at all.** An 18-variant tree over 1 196 rows, where one bucket holds
90 % and twelve hold ≤ 3, is a `u8` column wearing an enum.

---

## 6. What must give the same verdict, or the fold is not sound

The folds are sound only if each witness below is unchanged; these are the obligations, not
intentions.

- **`fluid_flow.tsv` 85 rows** (`tests/fluid_flow_witness.rs`, `fluid_memo.rs`) read the row functions
  through the public API. Only `Around`'s *constructor* changes owner. Verdicts identical by
  construction.
- **`world_sim.tsv` 63 rows** and `tests/jar.rs::jar_world_sim` drive `sim`'s fluid path, which after
  the fold is `relax` — a different code path reaching the same `set_cell_with_flags`. What proves
  it: the write log (flags, order, cells) these rows already pin. **This is the sharpest obligation
  of the wave**: a different order of the four rules, or a `Down` write that lands after an
  `Outward` write, moves a hash.
- **`fire.tsv` 35 rows, 14 `ODDS`** — `fire_witness.rs:278-285` asserts
  `fire::odds(BlockId::of(name)) == (n2, n3)`; after the fold it asserts the same pair off the row.
  The row is the same row; the assertion is the same assertion.
- **`growth.tsv` 31 rows** (`tests/growth_witness.rs`, whose every row stands a cell in a world and
  asks `growth::around` at line 197) watch the read this fold moves into `cell`. The rows do not move;
  `growth::around` keeps its name and its signature and forwards. `growth` has no production caller
  either (`grep -rn "growth::" engine/law/src` outside `growth.rs` is empty), which is why the
  witnesses are the whole proof there and why the fold must leave its signature alone.
- **`world_items_vehicles.tsv` 31 `HOOK_*` rows**, 22 of which drive `evaluate_*`. These *do* change
  construction: today `tests/jar.rs:2685` builds the family in Rust (`NonPlayerHookBlock::LilyPad
  { block_id: BlockId(3) }` — an arbitrary id, because the enum does not need a real block); after
  the fold the family comes from the column, so the test must name a real block. **No row moves; one
  test's construction changes.** Say so in the commit or the integrator will read it as a row move.
- **`scripts/witnesses.floor` unchanged**: no row arrives and none moves.
- `cell.rs` carries no `#[test]` of its own, and `tests/jar.rs`'s worlds are built from
  `StateId::of`/`parse`, which the fold does not touch — `of`, `parse`, `with` and `get` are the
  decode of *properties*, and properties are what the fold makes the rules read.

---

## 7. What I refused, and the one thing the integrator must know

1. **Refused: deleting `fluid_flow::relax` (or `Around`) as "the unused copy".** It is unused by
   production *today* and it is the only copy the 11 `TURN` and 11 `RELAX` rows watch; `sim`'s copy
   has no row of its own name. The copy that goes is `sim`'s — 222 lines against 131.
2. **Refused: wiring the fire spread into `sim` in the same commit.** The fold of `odds` is sound
   now (the table is the truth and the witness reads it). The fold of `spread_cells` into
   `ray::cells_in` is only worth a line once something calls the spread; doing both at once would
   hide a deletion inside a feature. **If the integrator wants the fire spread alive, wire it
   first, then fold the walk** — otherwise the fold looks like a gain and is a table getting better
   manners.
3. **Refused: moving any witness row, re-cutting the `CellState` payload types in this commit, or
   touching `README.md` and `map/`.** The sixteen payload types stay put; only the basis stops
   decoding them.
4. **Refused: naming `ray::cells_in` as final.** The port map's `folds-when` for fire already says
   `ray`; `sweep` never walks a cell. One function either way, but the home is the integrator's call
   because it is a cross-lane name.
5. **Refused: `#[allow]`, a tolerance, or a weakened test.** Nothing here needs one: every deletion
   above is a decode, and a decode has no arithmetic to be tolerant about.

**The one thing to know before merging.** The fold is 687 measured lines and its centre of gravity is
*not* the three silos — it is `ModelTable.java:197`. The generator already computes 33 hook answers,
emits 15 and throws 18 away, and three Rust modules exist to compute sixteen of those again by name.
Fold the table first (stop collapsing `world`, add the `fallOn` and `family` columns, one evaluator
in the law) and the three silos lose their reason to be modules without a single witness moving; fold
the law first and the same lines come back as a wide enum nobody generated. The measurement in §5 is
what says the column is enough: **41 bodies, 0 inherited, deepest chain 2, and the number it must
beat is 1.**

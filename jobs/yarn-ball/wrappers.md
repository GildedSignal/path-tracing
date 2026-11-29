# wrappers: one forwarding list, written once

Branch `w2/wrappers` from `3cf0589`. Owned files only: `engine/plan/src/{source,word_store}.rs`,
`engine/native/src/resident.rs`, `engine/mind/src/world_mirror.rs`. Not one byte of `engine/law`.

## The generator

**One table of forwarding bodies, and each wrapper names the field that holds the world it wraps
plus the methods it hands over; the body is generated once.**

```rust
#[macro_export]
macro_rules! world_forwards {
    ($field:tt; $($method:ident),* $(,)?) => {
        $( $crate::world_forwards!(@method $field, $method); )*
    };
    (@method $field:tt, observe_tick) => { fn observe_tick(&self) { self.$field.observe_tick() } };
    (@method $field:tt, block) => { fn block(&self, p: law::BlockPos) -> &law::Block { self.$field.block(p) } };
    /* … 24 more, one per `World` method that is a pure pass-through … */
}
```

A wrapper is then its exceptions and one call:

```rust
impl<W:World> World for MeteredWorld<'_,W> {
    world_forwards!(world; observe_axis_contact, block, known_block, …, visit_extra_collisions);
    fn observe_tick(&self) {self.ticks.set(self.ticks.get()+1);self.world.observe_tick();}
}
```

`$field` is a `tt`, not an `expr`: `self` must be written literally inside the macro body, or the
expansion loses the method's `self` (E0424). So a wrapper can name `world`, `source` or `0`, but not
`self.a.b`.

## Measured: what was duplicate, and what the fold removed

Pure forwarding bodies (body is exactly one call to the inner world, arguments unchanged),
counted line by line, not estimated:

| wrapper | file | forwards before | after |
|---|---|---|---|
| `ObservedWorld` | `plan/src/source.rs` | 8 | 0 |
| `MeteredWorld` | `plan/src/source.rs` | 25 | 0 |
| `NoRegen` | `plan/src/word_store.rs` | 21 | 0 |
| `ResidentCorridor` | `native/src/resident.rs` | 7 | 0 |
| `WorldMirror` | `mind/src/world_mirror.rs` | **0** | 0 |
| `RecordingWorld` | `law/src/footprint.rs` | 2 | (law, not mine) |
| `WorldDelta` | `law/src/sim.rs` | 7 | (law, not mine) |

**61 → 26.** Every one of the 26 arms is used by at least one wrapper; no arm is dead.
`ContactRecorder` is gone (the sweep deletion). `PortalWorld` and `Rails` are gone.

Code lines, `PER_FILE=1 perl scripts/law-lines.pl <files>`:

| file | before | after | delta |
|---|---|---|---|
| `engine/plan/src/source.rs` | 543 | 547 | **+4** (39 lines of table, 35 of forwards gone) |
| `engine/plan/src/word_store.rs` | 960 | 937 | **−23** |
| `engine/native/src/resident.rs` | 913 | 908 | **−5** |
| `engine/mind/src/world_mirror.rs` | 1114 | 1114 | 0 (nothing to fold) |
| **four files** | **3530** | **3506** | **−24** |
| `engine/law/src` (untouched) | 17567 / 26272 | 17567 / 26272 | 0 |

## The measurement the plan did not survive

1. **295 lines of `fn x(&self,p){self.w.x(p)}` is not what is in the tree: 70 exist, 61 in my
   files.** `RecordingWorld` has 21 methods but only **2** forward — the rest record a cell read,
   an environment read or a swept region. `WorldDelta` has 20 methods but only **7** forward —
   the rest fold a delta cell over the base. Those bodies cannot be generated without deleting
   the recording.
2. **`WorldMirror` is not a forwarding wrapper.** Its 14 are not forwards: it is a leaf world whose
   13 `World` methods answer from its own section palette (`known_block`/`block`/`state_id` from
   `cell_state`, `uniform` by scanning section palettes, `has_fluid_in`/`has_inside_effects_in`
   from section flags, `visit_collision_cells` from `slice_has_collision_in`). Nothing to fold; it
   is unchanged.
3. **The list is nearly a wash in my four files, and only pays if `law` can use it.** Deduplication
   saves `(users − 1) × bodies`, so the arms used by one wrapper only (`state_footprint`,
   `observe_region`, `observe_sweep`) pay for themselves, the arms used by four
   (`difficulty`, `fast_lava`) pay 3×, and the 26-line table costs 39 code lines because a
   signature is longer than a call. Before the compaction the same fold measured **+17**. −24 is
   the honest floor for these files; the 9 forwards left in `law` would then be free.
4. **"Each wrapper naming only its overrides" is not expressible.** `macro_rules!` cannot test
   whether a name is in a list, so "emit every forward except the ones I override" needs a compare
   per name. The alternative — a tag per wrapper inside the macro — moves each wrapper's 25-name
   list into the macro, which renames the duplication instead of deleting it. So the wrapper names
   the forwards it takes. The selection is the only thing that differs, and it is information.

## Rows run

| row | result |
|---|---|
| `cargo test --offline -p law` | **153 passed, 0 failed, 6 ignored** (99 lib, 21, 31 jar/replay with 5 ignored, 2, 1 ignored = `perf_core`) |
| `cargo test --offline -p plan --lib` | **5 passed, 0 failed** — including `source::tests::unknown_shape_in_corridor_is_an_exception`, restored (below) |
| `cargo test --offline -p pathtracing_native` | **14 passed, 0 failed** (12 `resident`/`kit_wire`, 2 schema witnesses). The package is `pathtracing_native`; `-p native` runs nothing. |
| `cargo test --offline -p plan` (whole crate) | 1 failed: `tests/deviation.rs replay::solve_scripts_reach_the_saved_track_finish` — **pre-existing**: it fails identically with my three files stashed, at `deviation.rs:7`, `MissingChunk { x: 18, z: -31 }` at `[292, -64, -496]`. A fixture chunk is absent; no number moved. |
| `perf_core` | **not run, not measured.** It is `#[ignore]`d and needs `--release --ignored`. It cannot move: `engine/law` is untouched and `law` does not depend on `plan`, so `cargo build -p law` was a no-op (`Finished in 0.01s`, no `Compiling law`) after the whole change. That is an argument, not a measurement. |

The jar rows prove the fold because they are the only rows that reach `RecordingWorld` and
`WorldDelta` (`tests/jar.rs:3970`, `tests/replay.rs:1123`) — and law is untouched, so they pin the
half of the forwarding that did not move. `plan`'s own rows reach the four wrappers I folded:
`tests/generalize.rs:399` (`MeteredWorld`), `certify.rs:41/173` (`ObservedWorld`, `NoRegen`),
`flight.rs:62/89` (the flown path).

## A witness I deleted, and restored

Building the table meant splicing `source.rs` at a stale line number, and the splice cut the last
52 lines of the file: `#[cfg(test)] mod tests`, holding
`unknown_shape_in_corridor_is_an_exception` — a behaviour witness that an isolated unknown cell at
`[0,1,15]` is either steered around or surfaced as a `NeedsJoints` exception, plus the full wall at
`z = 15`. **`law-lines.pl` excludes `#[cfg(test)]` items, so the yardstick did not move and could not
see it**: `-p plan --lib` went 5/5 → 4/4 while the four-file code count read 3506 either way. The
gate caught it. The module is restored byte-identical to base (`source.rs` now 634 raw lines, base
572–624 = now 582–634, `diff` empty) and the witness is **green**, its assertions untouched —
base 1.47 s, now 1.56 s. `-p plan --lib` is **5/5**.

Item-by-item check that nothing else left, per file, base vs now:
`source.rs` −7 (ObservedWorld's `state_id`, `uniform`, `min_y`, `difficulty`,
`natural_regeneration`, `fast_lava`, `observe_axis_contact`; `observe_tick` nets out because
`MeteredWorld` keeps one and the table texts one), `word_store.rs` −21 (exactly NoRegen's forwards),
`resident.rs` −7 (exactly ResidentCorridor's), `world_mirror.rs` 0 — and no `struct`, `enum`,
`trait`, `mod`, `const` or `type` differs in any of the four. Every removed `fn` still exists as a
generated method: the compiler refuses a `World` impl that lacks one, and 5 + 14 + 153 rows run
through them.

**Lesson for the next lane:** the line count is a proxy that skips `cfg(test)`; a splice by line
number is not checked by any counter. Count the items, not only the lines.

## Zero codegen change, measured

LLVM IR (`cargo rustc -- --emit=llvm-ir`) of every `<wrapper as law::World>` instantiation, before
vs after, debug metadata and SSA value names stripped:

| wrapper | IR functions compared | diff |
|---|---|---|
| `ObservedWorld` + `NoRegen` (plan lib) | 523 | **0** |
| `ResidentCorridor` (native lib) | 500 | **0** |
| `MeteredWorld` (plan test `generalize`) | 722 | **0** |

The only difference before stripping is the macro's parameter names (`b`→`bounds`, `v`→`visit`,
`c`→`context`) as IR value names and `#dbg_declare`; parameter names do not reach codegen.

## What another lane must own — the one that must move

**`world_forwards!` belongs in `engine/law/src/world.rs`, beside the trait.** It sits in
`plan/src/source.rs` only because a macro defined in `plan` cannot be seen from `law`: `plan`
depends on `law`, never the reverse. So `RecordingWorld` (2) and `WorldDelta` (7) cannot adopt it.
When the trait lane moves the table (39 code lines) into `law`:

- `plan`, `native`, `mind` change `plan::world_forwards!` / `crate::world_forwards!` to `law::world_forwards!` (4 call sites);
- `RecordingWorld` and `WorldDelta` each lose their forwards and name them instead (2 + 7 bodies, 2 call lines);
- the total becomes 26 bodies once, 0 duplicated, **−33 additional code lines**.

Every arm must move with the trait: a new `World` method is one arm plus one name in each wrapper
that needs it, which is the whole point.

**`PistonWorld` (the cellquery addition).** On this base the only `StickyWorld` is
`engine/law/tests/perf_core.rs:148`, not `engine/plan`'s `perf_core.rs` — and it is under
`engine/law`, so I did not touch it. The deletion is 4 declarations + 4 impls:

```rust
// engine/law/src/piston.rs:70 — delete
pub trait PistonWorld {
    fn block(&self, position: BlockPos) -> PistonBlock;
    fn min_y(&self) -> i32 { -64 }
    fn max_y(&self) -> i32 { 319 }
    fn within_world_border(&self, _position: BlockPos) -> bool { true }
}
// every `world.block(p)` becomes `world.cell(p).as_piston_block()`   (basis/cell.rs:597 already exists)
// impl sites: piston.rs:486 TriggerWorld, piston.rs:771 PlainWorld (test),
//             sim.rs:2661 SimWorld (already one line: self.cell(position).as_piston_block()),
//             law/tests/perf_core.rs:148 StickyWorld {"blocks": HashMap<BlockPos, PistonBlock>} + 3-line impl
```

`StickyWorld` becomes nothing: `impl WorldMut for HashMap<BlockPos, StateId>` already exists
(`basis/cell.rs:445`), so the struct and its impl disappear and the two loops insert slime/stone
`StateId`s instead of `PistonBlock`s. On **this** base `WorldMut` has no `min_y`/`max_y`/
`within_world_border` and no piston projection, so the trait must grow those three defaults (or
read the level's bounds) in the same edit — which is what cellquery's `WorldMut` already carries on
the session branch. Then `PistonWorld`'s ~23 lines go and the resolver takes `&impl WorldMut`.

**`sim.rs:1424` duplicates `is_solid`** (simlaw's file, reported not touched):

```rust
let below_solid = below_rules.fluid_boundary.map_or(!below_rules.is_air && below_rules.blocks_motion, |b| b.solid);
```

On this base `basis::cell` has no `is_solid`; the nearest projections are `Rules::is_air` /
`Rules::blocks_motion` / `fluid_boundary.solid`. Once cellquery lands, that expression is
`below_cell.is_solid()` and the four-term `map_or` goes.

**Why my four wrappers are not projections of `WorldMut::cell`.** They decorate another `World`,
not a cell map: `MeteredWorld` counts the shared tick entry, `NoRegen` answers
`natural_regeneration` false, `ObservedWorld` discards a replay that reads an unmodeled cell, and
`ResidentCorridor` guards a border around a streamed `Source`. None of them owns cells, so
`cell(pos)` has nothing to project — the forwarding list stays their mechanism.
`GeneratorSuperflatSource` and `WorldMirror` do own cells and already answer from them.

## Found, not fixed (a different wave's)

- **Every wrapper silently drops two observations.** `observe_air_travel` and `observe_speed_factor`
  have defaults on `World`, are called from `core.rs:370/512`, are implemented only by
  `plan/src/store.rs:19` (`Sample`), and **no** wrapper forwards them — not `MeteredWorld`,
  `NoRegen`, `ObservedWorld` (mine), not `RecordingWorld` or `WorldDelta` (law). Whether a decorator
  is meant to drop an observation is a witness-contract decision, so I preserved it exactly and
  did not add the arms.
- `MeteredWorld` forwards the three region observations and `NoRegen` does not. Under `NoRegen
  (ObservedWorld (world))` the inner observations are lost. Preserved, not straightened.

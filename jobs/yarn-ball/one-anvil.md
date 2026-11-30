# One Anvil: the second reader deleted, and what it knew

Branch `w11/one-anvil` off `c3de58df` (the session line; `04ba4f5b` from the job text is not in this
clone — see *Decisions*). `engine/mind/src/disk_world.rs` was a second `.mca` + NBT reader beside
`engine/world/src/{region.rs,nbt.rs}`. It is now 135 lines of adapter over `world`'s reader.

| file | before | after | net |
|---|---|---|---|
| `engine/mind/src/disk_world.rs` (reader) | 521 | **135** | **−386** |
| `engine/mind/src/disk_world.rs` (the differential, new) | 0 | 163 | +163 |
| `engine/mind/src/world_mirror.rs` | 1194 | 1190 | −4 |
| `engine/world/src/region.rs` | 353 | 372 | +19 |
| `engine/world/src/nbt.rs` | 148 | 151 | +3 |
| `engine/world/src/lib.rs` | 44 | 44 | 0 |
| **the fold's commit** | | | **−373** |
| **branch against `c3de58df`** | | | **−204** (the 163-line instrument is new) |

## The gate

- **The differential passes on every fixture in the tree.** The five checked-in region files
  (`engine/world/tests/fixtures/world/dimensions/minecraft/overworld/region/r.*.mca`) hold **61
  chunks, 1464 sections** (`24 × 61`). Every section's canonical `StateId` palette and its packing
  digest, produced by **the deleted reader** (`3f642b1b`) and by the folded one:

  ```
  chunks 61 sections 1464                                              both
  sha256 803d4590721c32b1ce5e78518680c3a90885b56ea27fd143a0b813e55090e0b2  both
  ```

  Byte-identical, 45,092 bytes, and identical again after `mutf8`'s ASCII path was folded in. The
  dump is re-made by `PATHTRACING_MIND_DUMP=<path> cargo test -p mind every_fixture`.
- **mind's own suites stay green: 21/21** (`cargo test -p mind`; the 20 the map counts, plus the
  differential). `every_fixture_section_is_the_states_the_world_reader_answers` compares all 4096
  canonical states of all 1464 sections against `WorldReader::block_state` cell by cell — 5,996,544
  states — and asserts the converse too: a chunk the disk loader skips is a chunk the world reader
  refuses.
- **`world` stays green**: `--lib` 7/7 (the four decoder refusal tests among them),
  `--test world` 7/7 (the four-course fill ground truth among them). `--test blocks` is 7/8 at
  `julien_tracks_load`, which fails **identically at the base commit** (it needs
  `PATHTRACING_TRACK_WORLD`; the checked-in fixture has no chunk `(2,-1)`). Not this lane's, verified
  by stashing.
- `plan`, `law`, `build`, `pathtracing_native` compile.
- **No witness row moved**: nothing under `engine/law/` is touched, no `#[test]` deleted, weakened or
  `#[allow]`ed. The one test written is new.

## How the proof was built, and why it is not an oracle in the tree

The differential had to compare the file read by two readers, one of which was about to go. A frozen
copy of the deleted reader in a test file would have eaten the deletion (−386 becomes −200) and would
have been the same code judging itself. So the comparison is the **same test file at two commits**:

1. `3f642b1b` adds the test against the reader that existed (169 lines). Run with
   `PATHTRACING_MIND_DUMP=…` → `before.txt`, `sha256 803d4590…`.
2. this commit deletes the reader and leaves the test's only change its `cells()` mapping, from the
   old three-variant enum to the one struct. Run → `after.txt`, **same digest**.
3. `diff before.txt after.txt` → empty. Repeated after the `mutf8` fold → empty.

The test that survives is not a snapshot: it judges mind's sections against `WorldReader`'s own
per-cell answer, which is the other consumer of the same file, so it catches an index order, a
dropped section, or a bad all-air/layer-uniform collapse forever. The dump is the byte-for-byte row.

## What mind's reader had that world's lacked, and where each went

| behaviour | where it went |
|---|---|
| **`mutf8`'s ASCII fast path** — a name, a property key and a property value in a chunk are ASCII, and mind decoded them straight from the bytes instead of through `Vec<u16>` + `from_utf16` | **folded into `world`**: `nbt.rs:129`, three lines. Without it, every palette entry of every section would pay two allocations. Verdicts cannot move: ASCII bytes cannot be overlong and `str::from_utf8` is identity there. |
| **region bytes cached across calls** (`HashMap<[i32;2], Option<Arc<[u8]>>>`) | **stays in mind** (`DiskWorld::get_region`): `WorldReader` caches *decoded chunks* under a byte budget, and mind needs the bytes to spread the decode over threads. The read itself is `world::region_bytes` — the one shared-mode, bounded `.mca` open. |
| **every failure is "no data"** (`Result<_, String>` whose errors were all `.ok()`-ed away) | **stays in mind**: `decode_chunk` maps `LoadError` to `None`, so a refused chunk is absent. `world` keeps refusing loudly; that is its contract and its tests judge it. |
| **the parallel prefetch** (file reads on the caller thread, decode over ≤12 scoped threads, sequential below 4 tasks) | **stays in mind**, verbatim. One reader, two speeds: `world`'s per-cell query is single-threaded; a corridor load is not. |
| **palette → `Cell` = `Result<StateId, String>`**, so a state the law refuses stays a *cell that names its refusal* instead of becoming air | **stays in mind**: `world::state_id` per palette entry. The fixture holds exactly one such entry (`!non-local shape`) and both readers refuse it at the same cell. |
| **a section stored as `AllAir` or one-state-per-layer**, not as 4096 indices | **moved to `Section::from_raw`** in `world_mirror.rs`, and it now serves three callers: the disk load, `set_section_rle`, and (via `recompute_meta`) the per-layer fast path. That walk was written three times in mind and is now written once. |
| **no DataVersion gate** | **split, on purpose**: the decoder (`world::raw_chunk`) reads the chunk's *own* `DataVersion` to know how its palette is written and gates nothing; `WorldReader` keeps the gate, because a version-matched law snapshot is *its* requirement. Consequence: mind now decodes the 26.3 compact form (`5023`: string entries, NbtOps wraps, `id`/`properties`) where the old reader failed `required("Name")` and **silently dropped every disk chunk of a 26.3 world**. |

Refused rather than folded, and named: mind's reader tolerated a chunk that is **missing a section**,
a section holding `block_states` **outside the build height**, a **duplicate palette entry**, and a
one-entry palette carrying packed data. `world` refuses all four, and after the fold so does mind —
whole chunks, not partial ones. This can only narrow in the safe direction: an absent section makes
`cell_state` answer `Err("unloaded cell")`, so a corridor is *refused*, never planned through air that
the file did not write. On the checked-in fixtures it costs nothing: 61 in, 61 out.

What mind gains for free, being `world`'s reader now: the compact 26.3 palettes above; refusal of
overlong modified UTF-8 and duplicate compound fields; the `LoadError` taxonomy with a path and a
byte in the message; and one sorting rule for `properties` (`palette_state`) instead of a second copy
of it.

## Files

- `engine/world/src/region.rs` (+19): `RawSection`/`RawChunk` public, `MIN_SECTION`/`MAX_SECTION`
  public, `pub fn region_bytes`, `pub fn raw_chunk`; `decode_chunk` (no gate) under `parse_chunk`
  (the gate `WorldReader` needs, its refusal test unmoved).
- `engine/world/src/nbt.rs` (+3): the ASCII path.
- `engine/world/src/lib.rs` (0): the re-exports.
- `engine/mind/src/disk_world.rs` (−386): `DiskSection { y, palette: Vec<Cell>, indices }`,
  `DiskWorld::{open, get_region, load_chunks_parallel}`, `decode_chunk`; the 200-line NBT tree, the
  36-line location/compression walk, the 20-line region open and the four bound constants are gone.
  `load_chunks_parallel` no longer takes `air`: what air is, is `Section::from_raw`'s business.
- `engine/mind/src/world_mirror.rs` (−4): `Section::from_raw` (+35), `ensure_chunks_from_disk` and
  `set_section_rle` lose their two copies of the uniform-layer walk (−70).

## Decisions taken (not stopped on)

- **Base.** The job names `04ba4f5b`; it is not in this clone (`git log 04ba4f5b` → unknown). Used
  `c3de58df`, the session worktree's head, which is the same line by the job's own description.
- **One decoder, gate where the law needs it** (above) rather than an `Option<i32>` version parameter
  on the shared function — a bimodal flag on an API is the bandaid, and the two callers genuinely
  want different things.
- **The differential is the same test at two commits** rather than a frozen oracle, for the reason
  given above.
- **`load_chunks_parallel(coords)`**, not `(coords, air)`: after `Section::from_raw` the loader has
  nothing to say about what air is.

## Refusals

- Nothing under `map/` was edited. No push, no merge, no other branch.
- `engine/world/tests/blocks.rs::julien_tracks_load` fails at the base commit too (needs a real track
  world); I left it exactly as it was rather than point it at the fixture.
- I did not delete `world`'s `VersionMismatch` refusal, `CacheTooSmall`, or the `WorldReader` cache:
  mind does not use them, but `world`'s own tests judge them and a caller I cannot see may.

## The one thing the integrator must know

**`mind` is 21/21 now, not 20/20** — `map/now.md`'s derived-state row still says 20/20, and the extra
one is the differential this job asked for, which reads the checked-in `world` fixture and therefore
costs mind's suite about 4 s. Merge order does not matter for it, but `map/now.md` needs that number
corrected when this branch is folded in. Second, smaller: **mind now decodes 26.3 (`5023`) chunks**
that the deleted reader dropped in silence, so a 26.3 server's disk terrain reaches corridors for the
first time — that is a widening of what mind can answer, not a change to any verdict a test holds.

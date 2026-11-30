# Are the tables good? An audit of `engine/law/tests/data/`

Read-only. The tree audited is **`compose/b` @ `8798ef2b`** (the composed branch: 71 files in
`engine/law/tests/data/`, **9,675 data rows in 70 `.tsv` tables**, plus `track_gate.txt`), read through `git archive` so the integrator's
in-flight edits in that worktree could not distort it. Rows are non-blank, non-`#` lines.
"Count-protected" means the test that reads the table asserts the **row total**, so deleting a
row fails; a per-row `assert_eq!(fields.len(), N)` pins the row's *shape*, not its count.

The four codes per table: **S** rows (Y = independent observations whose columns are the
behaviour's parameters; N = one run's transcript, or fewer than two rows) · **B** bites (Y = a
row deleted fails the build) · **U** unique (Y = no other table pins the same arithmetic) ·
**P** provenance (Y = stated and independent of the code it judges; **D** = stated but derived
from the very code or table it judges; N = no statement in the row or the header).

## The answer in one line

**No table passes all four. Eight pass three, and all eight fail the same one: P. Exactly one
table states an independent source (`world_sim.tsv`), and it fails B.** The five newest tables
(`portal_wire` 112, `fluid_flow` 74, `sensors` 11, `blast` 21, `growth` 31 — 249 rows) are the least independent
in the crate: their provenance is the law's own source or another table's rows.

## The matrix

| table | rows | cols | S B U P | runner |
|---|---|---|---|---|
| attributes.tsv | 12 | 297 | N N Y N | jar |
| blast.tsv | 21 | 21 | Y N Y D | blast_witness |
| boat_dismount.tsv | 8 | 12 | Y N Y N | jar |
| boat_ground_friction.tsv | 4 | 6 | Y N Y N | jar |
| boat_mount.tsv | 6 | 6 | Y N Y N | jar |
| boat_physics.tsv | 15 | 20 | Y N Y N | jar |
| boat_rider.tsv | 15 | 9 | Y N Y N | jar |
| boat_seats.tsv | 5 | 5 | Y N Y N | jar |
| boat_trace.tsv | 1 | 12 | N N Y N | jar |
| boat_trig.tsv | 3 | 15 | Y N Y N | jar |
| cauldron_redstone.tsv | 326 | 8 | Y **Y** Y N | jar |
| combat_explosion.tsv | 16 | 14 | Y N Y N | jar |
| core_flying_speed.tsv | 4 | 4 | Y N Y N | jar |
| core_food_seeds.tsv | 7 | 8 | Y N Y N | jar |
| core_food_ticks.tsv | 19 | 8 | Y N Y N | jar |
| core_knockback.tsv | 5 | 12 | Y N Y N | jar |
| core_sprint_states.tsv | 7 | 9 | Y N Y N | jar |
| core_sprint_steps.tsv | 11 | 12 | Y N Y N | jar |
| epsilons.tsv | 4 | 3 | Y N Y N | jar |
| falling.tsv | 20 | 5 | Y N Y N | jar |
| fluid_flow.tsv | 74 | 22 | Y N **N** D | fluid_flow_witness |
| growth.tsv | 31 | 28 | Y N Y D | growth_witness |
| intersections.tsv | 512 | 13 | Y N Y N | jar |
| items_law.tsv | 22 | 9 | Y N Y N | items_law_witness |
| landings.tsv | 15 | 5 | Y N Y N | jar |
| mining_action_restricted.tsv | 5 | 6 | Y N Y N | jar |
| mining_can_destroy.tsv | 4 | 4 | Y N Y N | jar |
| mining_destroy_block.tsv | 7 | 22 | Y N Y N | jar |
| mining_destroy_speed.tsv | 23 | 15 | Y N Y N | jar |
| mining_durability.tsv | 3 | 7 | Y N Y N | jar |
| mining_exhaustion.tsv | 4 | 7 | Y N Y N | jar |
| mining_reach.tsv | 6 | 9 | Y N Y N | jar |
| mining_remove_block.tsv | 4 | 5 | Y N Y N | jar |
| mining_tool_rules.tsv | 3 | 6 | Y N Y N | jar |
| mounts_breath_void.tsv | 593 | 12 | Y N Y N | jar |
| movement_wired.tsv | 270 | 10 | Y **Y** Y N | jar |
| pearl_momentum.tsv | 2 | 4 | Y N Y N | jar |
| piston_area.tsv | 2 | 5 | Y N Y N | jar |
| piston_base_fix.tsv | 2 | 12 | Y N Y N | jar |
| piston_entity.tsv | 3 | 18 | Y N Y N | jar |
| piston_extended.tsv | 4 | 4 | Y N Y N | jar |
| piston_movement.tsv | 1 | 3 | N N Y N | jar |
| piston_progress.tsv | 12 | 6 | Y N Y N | jar |
| piston_resolve.tsv | 7 | 10 | Y N Y N | jar |
| piston_stick.tsv | 4 | 4 | Y N Y N | jar |
| piston_stuck.tsv | 4 | 11 | Y N Y N | jar |
| piston_trigger.tsv | 8 | 10 | Y N Y N | jar |
| place_door_hinge.tsv | 9 | 10 | Y N Y N | jar |
| place_door_signal_set.tsv | 1 | 17 | N N Y N | jar |
| place_door_state.tsv | 3 | 11 | Y N Y N | jar |
| place_ladder.tsv | 5 | 9 | Y N Y N | jar |
| place_one_click.tsv | 10 | 5 | Y N Y N | jar |
| place_scaffold_context.tsv | 6 | 10 | Y N Y N | jar |
| place_scaffold_shape.tsv | 5 | 9 | Y N Y N | jar |
| place_scaffold_state.tsv | 2 | 7 | Y N Y N | jar |
| place_slab_replace.tsv | 7 | 10 | Y N Y N | jar |
| place_slab_state.tsv | 5 | 13 | Y N Y N | jar |
| place_stairs.tsv | 9 | 6 | Y N Y N | jar |
| place_trapdoor.tsv | 8 | 15 | Y N Y N | jar |
| player_elytra_damage.tsv | 280 | 12 | Y **Y** Y N | jar |
| portal_wire.tsv | 112 | 12 | Y N **N** D | portal_wire_witness |
| projectiles_redstone.tsv | 547 | 16 | Y **Y** Y N | jar |
| rays.tsv | 512 | 11 | Y N Y N | jar |
| sensors.tsv | 11 | 11 | Y N **N** D | sensors_witness |
| shapes.tsv | 1024 | 31 | Y N Y N | jar |
| sprint.tsv | 4096 | 2 | Y N Y N | jar |
| track_gate.txt | 18 | 1 | Y **Y** Y N | replay |
| vehicles_wormholes.tsv | 65 | 36 | Y **Y** Y N | jar |
| world_hooks.tsv | 294 | 18 | Y **Y** Y N | jar |
| world_items_vehicles.tsv | 467 | 16 | Y **Y** Y N | jar |
| world_sim.tsv | 63 | 21 | Y N Y **Y** | jar |

Distribution over the 71 files (70 tables + `track_gate.txt`): 53 × `YNYN`, 8 × `YYYN`, 4 × `NNYN`, 3 × `YNND`, 2 × `YNYD`, 1 × `YNYY`.

## 1. Rows or a code dump?

- **`attributes.tsv` is a dump** — 12 rows × **297 columns**: one attribute calculation written out
  as a modifier table. The behaviour's parameters are `(base, sprinting, modifier list)`; the file
  encodes the JVM map's 297-slot state instead.
- **Three files are not tables**: `boat_trace.tsv` (1 row), `piston_movement.tsv` (1 row),
  `place_door_signal_set.tsv` (1 row). A one-row file is an assertion with a file extension.
- **The file boundary is not the behaviour boundary, in both directions.** `place_*` is split into
  13 files of 1–9 rows and `piston_*` into 11 files of 1–12 rows; but `cauldron_redstone.tsv`
  carries **five** unrelated behaviours (`BIG_DRIPLEAF_INSIDE` 72, `WITHER_EFFECT_TICK` 63,
  `OFFSET_SPELEOTHEM` 50, `REPEATER_NEIGHBOR` 32, `CAULDRON_INSIDE` 24), `projectiles_redstone.tsv`
  carries three (`DAYLIGHT` 140 rows among them), `world_hooks.tsv` two, `world_items_vehicles.tsv`
  three. Split where it should merge, merged where it should split.
- Wide-but-honest: `vehicles_wormholes.tsv` 36 cols, `shapes.tsv` 31, `growth.tsv` 28,
  `fluid_flow.tsv` 22, `mining_destroy_block.tsv` 22 — each row is one independent observation with
  its outputs; the width is the behaviour's, not a transcript's.
- **`sprint.tsv` (4,096 rows × 2 cols) is the best-shaped table in the crate**: the complete truth
  table of a 12-flag boolean, one case per line, nothing else.

## 2. Does it have a judge that bites?

- **8 of 70 tables are count-protected**: `cauldron_redstone` (326), `movement_wired` (270),
  `player_elytra_damage` (280), `projectiles_redstone` (547), `vehicles_wormholes` (65),
  `world_hooks` (294), `world_items_vehicles` (467) — `assert_eq!(count/row_count, N)` at
  `tests/jar.rs:3570,1952,3195,3894,1644,1126,2737` — and `track_gate.txt` (`tests/replay.rs`).
- **62 tables would pass with every row but one deleted.** `jar.rs` holds 47 `jar_*` test functions
  over 62 tables and only 7 with a total; the loops are `for row in include_str!(…)` with no closing
  count. Deleting 4,095 of `sprint.tsv`'s 4,096 rows builds green.
- **All six `*_witness.rs` runners have zero count assertions** (`blast_witness`, `fluid_flow_witness`,
  `growth_witness`, `items_law_witness`, `portal_wire_witness`, `sensors_witness`): every table a
  wave-6 lane added is deletion-blind.
- Mutation strength where it exists is good: `jar.rs` has 340 `to_bits()` comparisons (bit-exact,
  so a one-ULP edit fails), `items_law_witness` 5, `blast_witness` 4 — but `fluid_flow_witness` and
  `portal_wire_witness` have **0** `to_bits`: they compare parsed values, so a last-bit change in
  those 186 rows passes.
- No table lacks a runner. Six tables are read by two runners (`mounts_breath_void`,
  `vehicles_wormholes` in both `jar.rs` and `portal_wire_witness.rs`; `cauldron_redstone`,
  `world_hooks`, `world_items_vehicles`, `projectiles_redstone` in `jar.rs` and
  `sensors_witness.rs`) — the same rows judged twice, which is how the duplicate below stayed
  invisible.

## 3. Is it a duplicate?

- **`portal_wire.tsv` ≡ `mounts_breath_void.tsv`.** Its 72 `PORTAL_BUILD` rows are the file's own 72
  `portal` rows, and its 40 `PORTAL_POI` rows the 40 `poi` rows, re-run on `SimWorld` and recorded
  with *the same answers* — its header says so: "the frame, the write count and the write hash are
  the jar's, unchanged". 112 rows, 0 new facts. What it actually tests is "the forcer runs on the
  engine's world", which one 3-line test asserts.
- **`fluid_flow.tsv` (74) re-pins `world_sim.tsv`'s decay.** Its header: "these rows are transcribed
  from them [the rules in `fluid_flow.rs`]… the B_FLUID walk (8 → 7 → 6 → 5) in the jar-witnessed
  `world_sim.tsv` is the same arithmetic in a coupled run." One recurrence (a level minus a decay
  inside a band) is pinned twice, and the second time from the code.
- **`sensors.tsv` (11) is a summary of `world_hooks.tsv`'s rows.** Its provenance column reads
  `jar:world_hooks.tsv:PLATE_TRACE/wood_press,…`: it cites another table's rows as its source.
- **Two lanes created the same path**: `engine/law/tests/certificates.rs` exists on `w4/certs`
  (215 lines, rows inline as Rust `const FIRE_BURN: […; 9]`, `REGEN_CROSS: […; 6]`) and on
  `w6/certificates` (235 lines, rows in `data/items_rest.tsv`). Different schemas, one path, neither
  merged. w4/certs' rows are invisible to the yardstick (not in `data/`, not counted as witnesses).
- Not duplicates, checked: `core_*` (6 files) against `movement_wired.tsv` share no tags;
  `places_*` vs `place_one_click.tsv` pin different rules; `blast.tsv` vs `combat_explosion.tsv` are
  different halves of the blast (power table vs damage).

## 4. Is the provenance honest?

| class | tables | rows |
|---|---|---|
| per-row provenance tag | 2 (`blast` 21, `sensors` 11) | 32 |
| header names a source | 4 (`fluid_flow`, `growth`, `portal_wire`, `world_sim`) | 280 |
| **no statement at all** | **64** | **9,363** |

- **Rows by kind**: `jar` — no row cites the jar itself. The only `jar:` tags are `blast.tsv:15`
  (`jar:tests/data/combat_explosion.tsv#EXP_TNT`) and `sensors.tsv`'s (`jar:world_hooks.tsv:…`,
  `jar:cauldron_redstone.tsv:…`, `jar:projectiles_redstone.tsv:…`): 12 rows whose "jar" evidence is
  **another table**. The one direct jar claim in the crate is `world_sim.tsv`'s header ("Mojang
  26.2 ServerLevel coupled multi-tick world simulation witness") and the *names* of the `jar_*`
  test functions. `recording` — 0 rows. `derived` — 31 marked (`blast` 20, `sensors` 11).
- **Majority derived from the code they judge**: `blast.tsv` 20/21 rows
  (`derived:explosion.rs:32-39`, `derived:basis/ray.rs:178-200`), `growth.tsv` (`derived:` per rule
  with `player.rs`/`crop` line ranges), `fluid_flow.tsv` (transcribed from `fluid_flow.rs`),
  `portal_wire.tsv` (the law's own output), `sensors.tsv` (columns "only the port states" +
  another table's rows). Together **249 rows: every wave-6 table except `items_law.tsv` (22).**
- `items_law.tsv` (22) is the one new table with a good shape and no provenance: an item per row,
  columns are the item's parameters.

## The decision

**Stop converting, start deleting.** The evidence is not that rows are the wrong direction — it is
that rows added in the last wave are snapshots of the code with a table's shape. 9,675 rows hold
fewer than 9,675 independent facts, and 62 of 70 tables can lose their rows without a red build.
Converting more code to rows in this form multiplies snapshots faster than it multiplies knowledge.

Order of work, cheapest evidence per line:

1. **Add one `assert_eq!(count, N)` per runner** (62 lines, one per jar test function and one per
   witness file). This alone moves 62 tables from `…N` to `…Y` on B. Do it before any new rows.
2. **Delete the duplicates**: `portal_wire.tsv`'s 112 rows (keep a 3-line wiring test),
   `fluid_flow.tsv`'s B_FLUID family, `sensors.tsv`'s 11 rows folded back into `world_hooks.tsv`.
   −130 rows, 0 facts lost (112 + 11 + 7).
3. **Split the four catch-all files by behaviour** (`cauldron_redstone` 5, `projectiles_redstone` 3,
   `world_hooks` 2, `world_items_vehicles` 3) and **merge the 24 fragments** under 5 rows
   (`place_*`, `piston_*`, `mining_*`). Same row count, one boundary.
4. **Put the provenance in the row**, not in the job prompt: a last column on all 70 tables.
   Where the source is the law, say `derived:` — that is not a failure, it is a confession that
   lets the next reader weigh the row.

## The one table I would rewrite first

**`fluid_flow.tsv`** — 74 rows, 22 columns, transcribed from the code it judges, one of its
families already re-pinned by a jar-witnessed table, and a runner with zero count assertions and
zero bit comparisons. It is the purest snapshot in the crate.

Shape it should have: **one row per rule crossing, the rule's parameters as the columns, the level
as the only output.** `kind · from_amount · drop_off · source_neighbors · fed_from_above ·
can_convert_to_source · below_solid_or_same_source → amount` — about 20 rows covering every branch
of `getNewLiquid` (`fluid.rs:126-284`) once, each with `jar:FluidState`/bytecode range in a last
column, plus 4 rows for `spreadToSides` and 4 for `spread`. Delete the `SETTLE`/`MASK`/`SHAPE`
families that restate `world_sim.tsv`'s B_FLUID walk and the `getSpread` constants the code already
holds. Then one `assert_eq!(count, 28)` in `fluid_flow_witness.rs`, and `to_bits` on the amount.

## In flight, not composed

My lane `w6/daylight` (5 tables, 239 rows) is not in `compose/b`. By these codes its `crowd.tsv`
(170 rows of `Entity.push` from the stored server runtime, `oracles/1.9i-entity-contact/oracle.txt`)
is the crate's only `recording`-provenance table; `frost.tsv` and `regen.tsv` are `derived:` by a
second implementation, `daylight.tsv` likewise; the three carry per-row tags. They pass S and P and
fail B except where the judge asserts counts — which it does, via `judge.tsv`.

# entity kinds: TNT, fireballs, orbs, decorations, the bobber, and the falling kinds

**Lane:** `entity-kinds` (branch `w12/entity-kinds`, base `6635be7a`).
**Goal, as given:** the entity kinds the port still lacks, each as body + sweep rows with their draws
as inputs; a kind that needs a new mechanism is reported, not built.

## What a kind is, as the fleet writes it

Read from `pearl.rs` / `projectiles.rs`, which is the shape: a **body row** (`basis::body::AffineBody`
or, where the recurrence is not affine, a row of its own numbers), a **sweep** (the move, a ray, or an
entity sweep), the **draws** as arguments (never a source), and an **exit event**. One module per
family, one `tests/data/<family>.tsv`, one witness that executes every row.

## The decision each kind forced

| Kind | Row? | The row | Why not a new mechanism |
|---|---|---|---|
| TNT (`PrimedTnt`, `TntBlock`) | **row** | `tnt::PRIMED` = `{gravity 0.04, air 0.98, y 0.98, water 0.98}` + the ground damp `(0.7, -0.5, 0.7)`; fuse 80; the burst is `blast::Blast::TNT` | `applyGravity` → `move` → `scale(getAirDrag())` is `Order::GravityMoveDrag` at friction 1, which `body` already states. The six mouths are a `match` on a cause, not a mechanism. |
| Fireballs (`AbstractHurtingProjectile` + Large/Small) | **row** | `fireball::HURTING` = `{gravity 0.0, air 0.95, y 0.95, water 0.8}` plus **one scar**: the velocity gains `normalize(v) * accelerationPower` before the drag | The self-acceleration is not a gravity term and not a drag, so it is one line at the call site (the same way an arrow's drag-around-the-move is a scar). Everything else is the row. |
| Experience orbs (`ExperienceOrb`) | **row** + one basis method | `experience::ORB` = `{gravity 0.03, air 0.98, y 0.98, water 0.99}`; the ladder, the merge, the pickup, the follow are rows | Its drag scales **all three axes** by `air_drag * friction` — `friction_drag` cannot say that (it keeps the vertical column separate), so `AffineBody::whole_drag` was added to `basis/body.rs` rather than a second drag rule in a feature module. |
| Fishing bobber (`FishingHook`) | **row** + a clock row | `fishing::HOOK` = `{gravity 0.03, drag 0.92, 0.92, 0.92}`; the four draws and the dry/wet counters | The cast was already a row in `projectiles`. The bobber's drag is the jar's `double 0.92` (not an `f32` widened) — the only body where that is so, and the module says it out loud. |
| Item frame and armour stand | **row** (a body that never moves) | `decoration`: the frame's box per facing axis, its 8 steps, its comparator; the stand's three boxes and its 45-degree aim | Neither has a recurrence: they are boxes, steps and one rounding. Poses are rendering and stay out. |
| Falling blocks other than the anvil | **rows in an existing module** | `falling::DELAY_AFTER_PLACE` = 2, `ANVIL_HURT` = `(2.0, 40)`, `INERT_HURT` = `None`, `stalactite_hurt` | Sand, gravel, the eight concrete powders, suspicious sand and gravel **never hurt**: `FallingBlockEntity.fall` leaves `hurtEntities` false and only `AnvilBlock` and `SpeleothemBlock` call `setHurtsEntities` (checked with `grep -rl setHurtsEntities` over the whole 26.2 jar: three classes, one of them the entity). |

## What was measured

| | before | after |
|---|---|---|
| the yardstick line | `law 40346 lines with the tests (20856 code, 19490 test), 110 files; judged 3499 of 24765 (14.1%); witnesses 11683 rows in 91 tables, floor 11683` | `law 41814 lines with the tests (21431 code, 20383 test), 121 files; judged 3635 of 25340 (14.3%); witnesses 11878 rows in 97 tables, floor 11878, 67 count-protected` |
| rows | 11,683 | **11,878** (+195: tnt 34, fireball 26, experience 41, decoration 32, fishing 26, falling_kind 36) |
| tables | 91 | 97 (+6) |
| modules | — | 5 new (`tnt`, `fireball`, `experience`, `decoration`, `fishing`) + `falling` extended |
| judged | 3,499 | 3,635 (+136 src lines a table-reading test names) |
| `cargo test -p law` | 41/42 binaries green | 41/42 green; the one red is `provenance`, and it is red at the base commit too (see below) |

## Refusals, each named

- **`provenance.rs` is red at `6635be7a` and not because of this lane.** `data/crowd.tsv`'s first line
  is a prose comment, not `# source: …`, so all three `provenance` tests panic on it. This lane raised
  the census it asserts (`87 → 93` tables, jar `27 → 33`) so the numbers are right when the header
  arrives, and did **not** invent a header for another lane's table: the honest one for those rows is
  a claim about where they came from, and only their author can make it.
- **The dragon fireball and the fishing loot roll are not built.** `DragonFireball` leaves an
  area-effect cloud, which is the cloud mechanism and not a row; the fishing loot
  (`BuiltInLootTables.FISHING`) needs a loot-table reader and the `openWater` area scan is a
  five-by-five-by-five box test. Both are named in the modules where they would live, so a later lane
  sees the hole instead of a silence.
- **`ArmorStand`'s poses are out.** No pose changes the stand's box, so they change nothing the bot
  can touch or be touched by; they are rendering, and rendering stays out.
- **Nothing in `sim.rs`, `certificate.rs`, `mob.rs` or the redstone files was touched.** `sim.rs`
  already drives falling blocks; a second falling-block tick in `falling.rs` would have been the
  "second Anvil reader" this map already names as a seam defect, so `falling` gained **rows only**.
- **No tolerance anywhere.** Two rows moved when the law was wrong and the row was right
  (`experience`'s underwater rise had an invented guard; `fishing`'s drag read `f32` where the jar
  reads a `double`). Both are recorded in the commit's body, not silently fixed.

## The gate

- Every kind has a witness with the jar's constants: `tnt_witness`, `fireball_witness`,
  `experience_witness`, `decoration_witness`, `fishing_witness`, `falling_witness` — each executes
  every row of its table with the row's provenance in its last column, and each fails on a kind it
  does not know.
- The floor rose with the rows in the same commit (11,683 → 11,878).
- Every new table walks with `tests/support/walk.rs` (`walk::rows!`), never a private parser.

## The one thing the integrator must know

`provenance.rs`'s three tests are red on this base because `data/crowd.tsv` has no `# source:` line.
This lane changed that test's census numbers and left the header alone; if the integrator wants the
suite green before merging, the line `# source: jar crowd@041c4772` is the one that fits what those
rows say they are, and it is a one-line change in a table this lane does not own.

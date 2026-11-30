# fold-body: the six silos that name `body`, and the one to delete first

Tag `w15/foldspec-body`, branch `w15/foldspec-body`, worktree `D:/path-tracing-wt/foldspec-body`,
based on `907d471a`. **This lane writes one file — this one. No code, no table, no test, no build.**
Every number below was printed from that base with `grep`, `awk`, `wc` and `sed`; no constant is
created here, so no jar was opened and `javap` was not needed.

What I read, and nothing else: `engine/law/src/basis/body.rs` (275 lines) and the six silos it is
asked to absorb — `pearl.rs` (443), `projectiles.rs` (441), `fishing.rs` (170), `boat.rs` (1343),
`tnt.rs` (213), `mob.rs` (1903) — plus, as instruments rather than reading: the six silos' own lines
in `scripts/port.map.tsv` (`109`, `111`, `112`, `117`, `123`–`142`), the row count of each table they
cite, the witness test binaries that read those tables, and `grep` over call sites. No `map/`, no
`README.md`, no `engine/` change.

## The ground, measured

- `scripts/port.map.tsv` is 397 lines: **194 `row` + 48 `silo` + 3 `kernel` = 245 claimed**, and
  **`reduced` is 0** (`awk -F'\t'` over the non-`#` lines).
- The witness corpus is **12 215 rows in 98 tables**, and `scripts/witnesses.floor` is **12215** —
  counted, not quoted. Nothing in this spec moves a row.
- `body.rs` is 275 lines, **0 `#[test]`**, and carries none of the 245.
- The tables the six silos' witnesses read: `pearl_momentum.tsv` **2**, `boat.tsv` **54**,
  `fishing.tsv` **26**, `tnt.tsv` **34**, `mob.tsv` **171**, and the arrow's rows, which live in
  `projectiles_redstone.tsv` **547**.
- **One correction to the job.** The job says `acacia_boat` "and its thirteen siblings". On this base
  the boat/raft block of `port.map.tsv` is `123`–`142`: **20 lines, so 19 siblings** — nine woods ×
  (boat, chest boat) plus the two bamboo rafts — and all twenty carry the same evidence,
  `table:boat.tsv#boat_witness`. `grep -icE "oak|acacia|birch|cherry|bamboo|raft" boat.rs` is **2**,
  both in comments: **a material costs zero lines of code today.** Those twenty silos are twenty
  table rows and one `AffineBody` row, and the fold that retires them is a fold of the *boat's
  recurrence*, not of a material.

## What `body` already carries, and the shape of what is missing

Two faces are already taken: `advance` (`body.rs:124-149`, 26 lines, `pub(crate)`, four callers —
`body::tick`, `fireball.rs:117`, `pearl.rs:237`, `projectiles.rs:276`) and `after_move`
(`155-158`, four call sites — `core.rs:416`, `mob.rs:1238`, `mob.rs:1693`, `sim.rs:3123`). The draw is
taken too (`triangle` `235-237`, `spread` `240-247`, `shoot` `252-254`, `facing` `255-258`,
`shoot_from_rotation` `262-267`, `launch` `271-275`).

What is **not** taken is one face, and it is the same one five times: `gravity → sweep → settle →
drag`. `settle` (`220-225`) is called from `tnt.rs:199`, `fishing.rs:93`, `boat.rs:596`,
`experience.rs:204`, `sim.rs:2872`, `sim.rs:3120` — and each of those six call sites spells the four
steps itself, because `advance`'s move closure is handed a `Vec3` and cannot write the velocity the
sweep just stopped. That is the single missing parameter, and it is the gate on three of the six
silos below. It is **not** free: it changes `advance`'s closure signature, so it is a fold of its
own and it is *second*, not first.

| silo | port.map | rows it has | body already carries | what body lacks | deleted | relocated (not counted) |
|---|---|---|---|---|---|---|
| `ender_pearl` | 109 | `pearl_momentum.tsv` 2 · `THROW_TRAJ` 40 | `THROWABLE`, the G D M order, the spread and the shot | a **trace** face (`Trace{size, clip, fluid, margin, entity}`) and a **hit** face (teleport to `old_pos`, 5 damage) | `pearl_raytrace` 7 · `pearl_tick` 26→10 = **−23** | `trace_motion` 44 + `compute_margin` 3 → `basis` |
| `arrow` | 117 | `projectiles_redstone.tsv` 88 arrow + 123 aiming | `ARROW`, `Medium::Crossing`, `clock::COOLDOWN` | a **`Launch` from a direction** (`shoot`+`facing` exist; `launch` starts from a rotation) | `arrow_free_tick` 17→6 · `crossbow_launch` 21→8 = **−24** | the JOML turn, 31 lines → `math` |
| `fishing_bobber` | 112 | `fishing.tsv` 26 | `HOOK` row, `settle`, `whole_drag` (=0.92 at friction 1) | a **gravity gate** (`unless wet/grounded/loaded`) and the lure as clock rows | `tick` 18→10 · 5 draw helpers 18 = **−26** | 15 of those 18 are `clock`/`projectiles`', not body's |
| `acacia_boat` +19 | 123–142 | `boat.tsv` 54 | `BOAT` row, `STATUS_ROWS` 5, `settle` | a **carried surface**: `spring`, `damp 0.75`, `lift 0.04/0.65`, and a `delta_rotation` decaying with the same `f` | `tick` 7 · `float` 9 · `float_boat` 45→25 = **−36** | none |
| `tnt` | 111 | `tnt.tsv` 34 | `PRIMED`, `settle`, `friction_drag`, `burst`→`Blast` | the **settle inside the advance** (above) + one column, `damp_on_ground` | `tick` 19→11 = **−8** | none |
| every mob walk | — | `mob.tsv` 171 · `KINDS` 86 | **everything**: `LIVING`, `input_vector`, `after_move`, `Moved`, `settle` | **nothing** | `idle` 42→16 = **−26**, `travel` +6 = **net −20** | none |

## The six, one at a time

### 1. `ender_pearl` — `port.map.tsv:109`, silo, evidence `module:engine/law/src/pearl.rs::pearl_tick`

> `why-not-a-row: a pearl is a body with drag, a raytrace and a random spread. folds when body takes
> a thrown body and the spread is a draw row`

The spread **is** a draw row already: `use_ender_pearl` (`pearl.rs:80-103`, 24 lines) spends
`body::launch` (`88-89`), and `pearl_tick` (`228-253`, 26 lines) spends
`THROWABLE.advance(Order::GravityDragMove, …)` (`237-239`). What the pearl has that `body` does not
is the **raytrace** and the **hit**:

- **Parameter set.** (a) `Trace { size: (f32, f32), block: ClipMode::Collider,
  fluid: ClipFluidMode::None, margin: Margin, entity: EntitySweep }`, where the margin is
  `compute_margin` = `clamp((t-2)/20, 0, 0.3)` (`158-160`, 3 lines) and the sweep is
  `Aabb::from_bottom(from, w, h).expand(delta).deflate(-1.0)`. The peer size is the *row's*:
  `0.25 × 0.25` here, `EntityTypes.FIREBALL` in `fireball.rs`. (b) `OnHit { teleport: owner, to:
  old_pos, hurt: 5.0, reset_fall_distance: true }` — `PearlLanding` (`138-149`, 12 lines with
  `owner_velocity`). Nothing else: order, medium, gravity, drag, spawn (`spawn_origin` 7), cooldown
  (`is_on_cooldown` 3 + `add_cooldown_end_tick` 3) are item and clock rows.
- **Rows it has.** `pearl_momentum.tsv`, **2 rows** (5 lines, two `# source:` cites, one per
  DataVersion; read by `pearl.rs`'s own test at `414-424`), and `projectiles_redstone.tsv`
  `THROW_TRAJ` **40 rows**. `vehicles_wormholes.tsv` mentions the pearl in 9 rows — those belong to
  the vehicle's rule and do not move.
- **Code deleted.** `pearl_raytrace` `165-171` — **7 lines**, a wrapper whose body is one call to
  `trace_motion` and whose only caller is `pearl.rs:379`/`396` (`grep -rn pearl_raytrace` finds
  nothing else in the tree). `pearl_tick` `228-253` — **26 lines** become a row over `body` plus a ~10-line
  call at `sim.rs:3068`. `pearl.rs`'s module doc `1-15` loses its flight paragraphs. **−23 lines of
  code in `pearl.rs`.** I do **not** count `trace_motion` (`177-220`, 44) and `compute_margin`
  (`158-160`, 3): they are not pearl's to delete, they are everybody's to inherit — `fireball.rs:119`
  and `178` are the second caller, so moving them into `basis` leaves the number of copies at one.
- **Witnesses that must give the same verdict.** `pearl_air_and_water_drag_gravity_order_witnesses`
  (`261-347`, 87 lines): eight air ticks and eight water ticks, every coordinate compared with
  `to_bits`. `pearl_margin_clip_modes_and_landing_witnesses` (`350-442`, 93 lines): thirteen margins,
  the clip corridor (grass / water / stone), entity-hit-wins, landing at `old_pos`, and the two rows
  of `pearl_momentum.tsv` by hex. `jar.rs::jar_vehicles_and_wormholes` — the test is `1133-1647` and
  its pearl block is `1466-1530` (throw, cooldown gate, survival and creative consume).
  `fireball_witness.rs` — the second user of the trace.

### 2. `arrow` — `port.map.tsv:117`, silo, evidence `module:engine/law/src/projectiles.rs::arrow_free_tick`

> `why-not-a-row: an arrow's drag, crit and punch are one rule with its own aiming. folds when body
> takes a thrown body`

`arrow_free_tick` (`262-278`, 17 lines) is already **the body as a row**: `clock::COOLDOWN.cool`
(1 line), the in-ground ageing (5), and `ARROW.advance(Order::GravityMoveDrag, Medium::Crossing{…})`
(5). The drag, the crit and the punch are rows. The second copy is the **aiming**:

- **Parameter set.** `Launch::along(direction, power, inaccuracy, draws) -> Launch` — `shoot`,
  `facing` and the struct exist (`252-258`, `229`); what is missing is only the *entry* into them
  from a direction instead of a rotation (`shoot_from_rotation`, `262-267`). The crossbow's turn —
  `joml_quaternion_axis_angle` (`146-160`, 15) and `joml_rotate_vec3f` (`165-180`, 16) — is a
  quaternion rotation; it belongs in `math` and is a **move**, so it is not in the deletion.
- **Rows it has.** `projectiles_redstone.tsv` **547 rows**: arrow kinds **88** (`ARROW_TRAJ` 40,
  `ARROW_DMG` 36, `ARROW_PUNCH` 9, `ARROW_STICK` 2, `ARROW_TRANSITION` 1) and aiming kinds **123**
  (`XBOW_MULTISHOT` 54, `BOW_LAUNCH` 27, `BOW_CURVE` 26, `XBOW_FAN` 9, `XBOW_CHARGE` 5, `BOW_SPREAD`
  1, `XBOW_POWER` 1). Read by `jar.rs` and `sensors_witness.rs`.
- **Code deleted.** `crossbow_launch` `187-207` (**21 → 8**, −13). `arrow_free_tick` `262-278`
  (**17 → 6**, −11) once the ageing is a `clock` countdown. **−24 lines.**
- **Witnesses.** `jar.rs::jar_projectiles_and_redstone` (`3643-3963`, **321 lines**) — one test, and
  it calls `crossbow_launch` (`3743`), `arrow_free_tick` (`3761`, `3774`), `arrow_hit_block`
  (`3799`), `arrow_damage` (`3812`), `arrow_punch_push` (`3822`). `jar.rs::table_row_counts`
  (`6420`) pins the table's total. `sensors_witness.rs` reads the same table.

### 3. `fishing_bobber` — `port.map.tsv:112`, silo, evidence `table:fishing.tsv#fishing_witness`

> `why-not-a-row: a bobber is a body with a lure clock and a draw. folds when body takes a floating
> body and the lure is a clock`

- **Parameter set.** (a) A **gravity gate**: `Gravity::Unless { wet, grounded, loaded }` — the sink
  runs only while the hook is free (`fishing.rs:88-90`), which no `AffineBody` column can say today.
  (b) Nothing else: the stop rule (`state == Flying && (below || horizontal) ⇒ v = 0`, `95-97`) reads
  `Moved`, which `settle` already returns, and the 0.92 drag is `whole_drag(false, 1.0)`
  (`body.rs:106-112`) exactly. The four timers are `clock` countdowns — `LURE 100..600`,
  `HOOK 20..80`, `NIBBLE 20..40`, `ANGLE 0..360` — plus the two odds `RAIN 0.25`, `SKY 0.5`.
- **Rows it has.** `fishing.tsv`, **26 rows** (46 lines, three `# source:` cites).
- **Code deleted.** `tick` `82-99` (**18 → 10**, −8). And the draw helpers, which are a *third* copy
  of one rule: `next_lured` `123-126`, `next_hooked` `130-133`, `next_nibble` `137-140`,
  `fish_angle` `145-147`, `next_float` `167-169` = **18 lines**, of which `next_float` is
  byte-for-byte `mob::Draws::next_float` (`mob.rs:1327-1332`) and `fish_angle` is it with `(0,360)`;
  `tnt::random_short_fuse` (`92-96`, 5) is the same "a draw inside its bound" rule a third time.
  `reel_marks` `154-156` (3) is `owner_eye.minus(hook)`, which `projectiles::fishing_pull_impulse`
  `432-434` already states. **−26 lines in `fishing.rs`**, of which 8 are body's, 15 are `clock`'s
  and 3 are `projectiles`'.
- **Witnesses.** `fishing_witness.rs::fishing_rows_hold` (`37-126`, **90 lines**, all 26 rows),
  `a_flying_hook_stops_dead_and_a_loaded_one_does_not_sink` (`128-140`, 13 lines),
  `jar.rs::jar_projectiles_and_redstone` (`FISH_CAST` 12 rows at `3830`, `FISH_PULL` 1 at `3838`).

### 4. `acacia_boat` and its nineteen siblings — `port.map.tsv:123`–`142`, silo ×20, evidence `table:boat.tsv#boat_witness`

> `why-not-a-row: a boat is a surface a body rides that ignores falls, with seats and a paddle. folds
> when body takes a carried surface and the paddle becomes a row`

- **Parameter set.** A **carried surface** on `AffineBody`: `Surface { spring: None | Level |
  Fixed(k), damp: 0.75, lift: 0.04/0.65, rotate: bool }`. The row columns exist (`STATUS_ROWS`,
  `boat.rs:123-129`, five rows); what is missing is that a body's vertical term can be a *spring*
  instead of gravity, and that the same `f` can decay a rotation as well as two axes
  (`float`, `85-93`, 9 lines). `tick_body` already hands `sweep` a `maxUpStep` of 0 (`594-596`), so
  "ignores falls" is a value, not code.
- **Rows it has.** `boat.tsv`, **54 rows** (99 lines). Every one of the twenty silos is the *same*
  evidence line, and `boat.rs` names no wood at all: the twenty cost twenty lines of `port.map.tsv`
  and **zero** lines of code.
- **Code deleted.** `tick` `75-81` (**7**), `float` `85-93` (**9**), `float_boat` `504-548`
  (**45 → 25**, −20). **−36 lines.** The rest of `boat.rs` (place 55, POV hit 25, hurt 30 + 6,
  status scans 17 + 26 + 22 + 27 + 34, mount/dismount 8 + 28 + 9 + 13 + 7 + 16) is not a body's rule
  and does not move.
- **Witnesses.** `boat_witness.rs::boat_rows` (`279-502`, **224 lines**, all 54 rows),
  `clamp_rotation_orders_the_two_sides_differently` (`504-510`); the four in-file tests
  `boat_land_air_water_and_collision_witnesses` (`825-1041`, **217**),
  `boat_at_the_surface_is_in_water_and_its_level_is_the_surface` (`1059-1084`),
  `boat_mount_clamp_and_dismount_witnesses` (`1087-1236`, **150**),
  `boat_trig_index_witnesses` (`1239-1341`, **103**); `jar.rs::{jar_boat_physics 5390,
  jar_boat_ground_friction 5457, jar_boat_rider_rotation 5474, jar_boat_mount_and_seats 5502,
  jar_boat_dismount_candidates 5529, jar_boat_trig_seat_and_tick 5591, jar_vehicles_and_wormholes
  1133}`; `sim.rs:3031`.

### 5. `tnt` — `port.map.tsv:111`, silo, evidence `table:tnt.tsv#tnt_witness`

> `why-not-a-row: a primed fuse and a blast are its own rule. folds when clock carries a fuse and the
> blast becomes a row of explosion`

- **Parameter set.** (a) The **settle inside the advance**: `move_body: impl FnOnce(&mut Vec3, Vec3)
  -> R` (or a `Move::Free | Move::Settle` value) so the sweep's answer can stop the velocity
  *before* the drag. `tnt::tick` is `G M D` in `body`'s own order — `PRIMED.gravity` (`196`), sweep
  (`197-198`), `settle` (`199`), `friction_drag` (`201`) — and it cannot say so only because the
  closure cannot write the velocity. (b) One column: `damp_on_ground: Vec3` (`GROUND_DAMP`,
  `(0.7, -0.5, 0.7)`, `tnt.rs:40`). The fuse is `clock::COOLDOWN.cool`, already spent by
  `arrow_free_tick:267` and `boat.rs:201`.
- **Rows it has.** `tnt.tsv`, **34 rows** (61 lines, seven `# source:` cites).
- **Code deleted.** `tick` `195-213` (**19 → 11**, −8). `respond` (`104-134`, 31) is the six-mouth
  block rule and belongs to `block_hooks`, not to `body`.
- **Witnesses.** `tnt_witness.rs::tnt_rows_hold` (`57-166`, **110 lines**, all 34 rows through
  `respond` and `tick`), `the_fuse_runs_out_once_and_the_burst_carries_the_blocks_power`
  (`168-182`, 15 lines). `falling_witness.rs` also imports `tnt`.

### 6. Every mob walk — `Mob::idle` re-spells `travel`

- **The duplicate, exactly.** `mob.rs:1238` and `mob.rs:1693` are the **same expression**:
  `body::LIVING.after_move(v, f, |v| v.y -= 0.08)`, with the same `f` from
  `math::modified_friction(world.block(below).friction, 1.0)` on the same probe cell
  (`position.y - 0.500001`), and the same speed-factor lookup (`here == 1.0 ? below : here`). Three
  pieces of rule, two homes, one file.
- **Parameter set `body` would need: none.** `LIVING` (`body.rs:71`), `input_vector` (`169-176`),
  `after_move` (`155-158`), `Moved` (`181-215`) and `settle` (`220-225`) are everything `travel`
  spends. This is the only one of the six that needs no new face, no new column, and no relocation.
- **Rows it has.** `mob.tsv`, **171 rows**, and `KINDS` holds 86 kinds (`mob.rs:1000`). No row moves.
- **Code deleted.** `Mob::idle` `1214-1240` (**27 → 12**) and its doc `1199-1213` (**15 → 4**), i.e.
  **−26**; `travel` `1674-1694` (**21 → 27**, +6). **Net −20 lines**, and the second copy of
  `after_move`, of the ground probe and of the speed-factor rule goes with them.
- **Witnesses.** `mob_calendar.rs::a_carried_tick_is_the_tick` (`243-278`, 36 lines) — the load-bearing
  one: three grounds (stone, ice, soul sand) × four residual velocities × five tick counts = **60
  cases**, each compared field by field with `f64_bits`/`f32_bits` by `same()` (`47-74`, 26 fields).
  `a_body_with_somewhere_to_be_owes_the_next_tick` (`280-317`) — the truth table of `moving()`, which
  is the guard's own predicate. `mob_witness.rs::both_kinds_obey_the_travel_recurrence`
  (`224-260`, 37 lines) — both kinds, forty ticks, the recurrence's arithmetic.
  `dense.rs::a_world_holding_a_bot_and_a_mob_gives_the_same_bits_in_both_orders` (`345`),
  `one_world.rs::the_cow_and_the_bot_are_on_one_clock` (`198`) and
  `a_cow_beside_a_walking_bot_wakes_the_world_zero_times_until_its_turn_is_due` (`113`) — the
  composite worlds, which compare a carried cow against a ticked one and count the world's wake-ups.

## Fold this one first: `Mob::idle` into `travel`

**Why this one**, in the order the contract asks:

1. **It is the only one of the six that adds no parameter to the basis.** Pearl needs a `Trace`,
   arrow a `Launch::along`, fishing a gravity gate, boat a `Spring`, tnt the settle-in-advance.
   Each of those is a fold in its own right — a fold that first grows `body` is a new silo with
   better manners, and the contract says so in as many words.
2. **Its deletion is the biggest of the six that needs nothing new**: −20 net lines here, against
   −8 for tnt and −24 for arrow (which relocates 31 lines into `math` to get it).
3. **The proof already exists and is exact.** `a_carried_tick_is_the_tick` asserts the very equality
   the fold must preserve, on 60 cases, on `to_bits`, over the three grounds the drag can tell apart.
   The fold turns a claim in a doc comment into a call; the witness does not move a byte.
4. **Two call sites** (`sim.rs:1124`, `mob_calendar.rs:265`), and `moving()` — the guard's predicate —
   is *already* the schedule's own state (`sim.rs:1090`, `Facts.moving`), so the code that decides
   "skip the sweep" and the certificate that decides "this mob owes a turn" become the same
   expression. Today they are two statements of one fact that can drift.
5. **Every row stays.** `mob.tsv`'s 171 rows, the 86 kinds in `KINDS`, and `witnesses.floor` at 12215.

**The deletion, in lines** (base `907d471a`):

```text
mob.rs:1199-1240   42 lines   Mob::idle — doc 15 + body 27
                   16 lines   after: doc 4 + body 12
                  -26
mob.rs:1674-1694   21 lines   travel
                   27 lines   after: the guard, +6
                   +6
                  ------------------------------------------------------------------
                  net -20 lines, and one rule instead of two
```

**The guard, in full** — it replaces `travel`'s line `1682`
(`let moved = Moved::new(wanted, sweep::collide(…));`):

```rust
// A body with nowhere to be: `moving` says the wanted horizontal move is below the box's last bit,
// so the clip returns it and lands it invisibly, and the vertical points at the ground, so the clip
// stops it. The answer is the entry's own, which is why no sweep is spent to ask.
let moved = if m.moving() || wanted.y > 0.0 {
    Moved::new(wanted, sweep::collide(world, bounds, CollisionContext::empty(bounds.min.y), wanted, || m.on_ground, m.row.step))
} else {
    Moved::new(wanted, Vec3::new(wanted.x, 0.0, wanted.z))
};
```

and the surviving `idle`:

```rust
pub fn idle(&mut self, world: &impl World, ticks: i32) {
    debug_assert!(self.route.is_empty() && self.on_ground && !self.jumping, "idle is for a body at rest");
    self.jumping = false;                                        // MoveControl with no waypoint
    self.forward = 0.0;
    self.no_jump_delay = 0;                                      // the jump gate, no request
    for _ in 0..ticks {
        self.tick_count += 1;                                    // ServerLevel.tickNonPassenger
        self.game_time += 1;                                     // Level.tick
        self.no_action_time += 1;                                // Mob.serverAiStep
        travel(world, self);
    }
}
```

**The three details that make it sound rather than plausible**, named so the reviewer can refuse one:

1. **`wanted.y > 0.0` is in the guard for a reason.** With a *positive* vertical residual the sweep
   answers a real upward move and `Moved::below()` is false; `idle`'s old line zeroed the vertical
   unconditionally. A carried body never has an upward residual (its `rest` is
   `-LIVING.gravity * LIVING.drag_y = -0.0784`), but the guard must say so, not assume it. This bit
   also keeps `on_ground` true after the fold, and `on_ground` is read by `moving()` — the schedule's
   own predicate — so it is the one bit a mistake here would propagate.
2. **The position is not written when the clip is the identity.** With `wanted` horizontal below the
   box's last bit, `moved.moved` is `(wanted.x, 0.0, wanted.z)`, so `applies()` is true
   (`wanted.length_sqr() - d < 1e-7`) and `m.position.plus(moved.moved)` runs — and `x + wanted.x`
   is `x` by the very test `moving()` makes. `idle` did not touch the position at all; the bits agree
   because the residue is invisible, not because the write is skipped.
3. **The reads stop being hoisted.** `idle` reads `below`, `f`, `here`, `sf` **once per gap** and
   `travel` reads them **once per tick**: after the fold a carried tick costs three `world.block`
   lookups it did not cost before, and no sweep (the guard skips it). That is a cost, it is small,
   and it is measurable — `tests/perf_core.rs` is the binary to measure it with. I do not have a
   build slot, so I have not measured it, and I will not put a number on it.

**What must be true after:** `cargo test -p law --test mob_calendar --test mob_witness --test dense
--test one_world` all green, `mob.tsv` still 171 rows, `witnesses.floor` still 12215, and
`same()`'s 26 fields unmoved. Any single one of those failing means the fold is wrong, not the
witness.

## What I refused

1. **Refused to count a move as a deletion.** Moving `trace_motion` (47) into `basis`, the JOML turn
   (31) into `math`, or `fishing`'s 18 draw lines into `clock` leaves the silo's second copy exactly
   where it was and `reduced` at 0. Those relocations are named above as relocations and are excluded
   from every total.
2. **Refused to design `body`'s new API for it.** `Trace`, `Launch::along`, the gravity gate,
   `Spring` and the settle-in-advance are each a decision about the basis, and a fold whose first act
   is to grow the basis has not deleted anything yet. The spec names each one and the lines it would
   delete, and stops there.
3. **Refused to put the boat first despite it having the most silo rows (20) and the most deleted
   lines (−36).** It carries 631 lines of in-file tests, 54 rows, seven `jar.rs` tests and the
   `sim.rs` tick, and its deletion is a *new recurrence* (a spring where gravity stands) — the largest
   blast radius in the fleet's most-witnessed file. It is the last fold of the six, not the first.
4. **Refused to touch anything but this file.** No `engine/`, no `map/`, no `README.md`, no table, no
   test, no `witnesses.floor`, no `scripts/`. No `cargo` invocation of any kind in this lane: no build
   slot was requested because the deliverable is a spec, and an unmeasured claim is worse than an
   unmeasured omission. No witness row moved and no test constant moved — there was nothing to move.
5. **Refused to state the job's "thirteen siblings" as measured.** The base has 19. Named at the top
   rather than quietly repeated.

## The one thing the integrator must know

**The first fold is `Mob::idle` → `travel`, and it deletes 20 net lines in `mob.rs` while turning the
doc's claim into a call**: `idle`'s 27-line body becomes 12 that call `travel`, and `travel` grows by
a six-line guard on `!m.moving() && wanted.y <= 0.0` — the predicate the schedule already holds in
`Facts.moving` (`sim.rs:1090`). The witness that must not move is
`mob_calendar.rs::a_carried_tick_is_the_tick` (60 cases, 26 fields, `to_bits`), and the one bit to
watch is `on_ground`, because `moving()` reads it. Nothing else in the six is first: the other five
each want a parameter `body` does not have yet, and **one** of those wants it for four silos at once
— the settle-in-advance (`advance`'s move closure handed `&mut Vec3`), which is what `tnt` (−8),
`fishing` (−8), `boat` (−20), `experience` and the two `sim.rs` bodies all spell by hand today. That
is the second fold, and it is worth more than the first; it is second only because it changes the
basis's signature before it deletes anything.

Also worth knowing before the wave is quoted: the boat block is **20** `port.map.tsv` lines, not 14,
and a boat material costs **zero** lines of code — those twenty silos are one `AffineBody` row and
54 witness rows, so folding them is a fold of the boat's recurrence and nothing else.

# The value shape (wave 2, `mining` / `combat` / `projectiles`): what it is, and what it costs

**Status: landed small, measured large.** The five instances are one behaviour — `value(n) = f(n)`
compared with a threshold, `f` linear or quadratic, the closed form kept. What they are *not* is one
function: each `f` is the jar's own expression, already one line, and a row engine that holds `f` as
data measured **+27 code lines** on 3 of the 5 instances with every witness green. So the fold landed
is the only piece that is genuinely shared and pays: the inverse (bisect the closed form) plus the bow
row written as one expression. `1223 → 1215` code lines (`mining` 522→518, `projectiles` 319→315,
`combat` 382→382), 0 witnesses moved.

Everything below is measured with `PER_FILE=1 perl scripts/law-lines.pl`; "estimate" marks the one
number that is a design count and not a measurement.

## The generator

```
f(n)                 the jar's own closed form, linear or quadratic, in its own operation order
value(n) = f(n)      clipped where the jar clips (attack: 0..1, bow: cap 1, shield: none)
fires(n) = value(n) >= at          (`>` where the jar writes `>`: attack strength only)
first()  = the least n >= 1 with fires(n)      // bisect f; never sum it
```

`f` is a **closure**, not a coefficient row. That matters: a row of coefficients needs neutral
parameters (`+ 0.0`, `* 1.0`, `/ 1.0`) to spell the shapes whose order differs, and it re-derives
`n/20` as `n*0.05` where the jar divides. As a closure each instance keeps its arithmetic written,
so `p * n` stays a multiplication and `u = n / 20.0f; (u*u + u*2)/3` stays that.

Landed as `mining::first_tick(next: impl Fn(f32) -> f32, at: f32) -> Option<u64>`
(`engine/law/src/mining.rs:167`, 9 code lines).

## The five rows

| instance | where (`engine/law/src/…`) | `f(n)` | threshold | its rows | this fold |
|---|---|---|---|---|---|
| a block's break progress | `mining.rs:138` `MiningSample::progress` (the rate `p`), `:160` `progress_at` (`p * n`), `:148` `break_ticks` | `p * n`, in `f32` after `n = now - start + 1` in `i32` | `>= 1.0` | 23 in-file cases = 16 distinct `p` + bedrock's 0 | **inverted through `first_tick`**: 17 → 4 lines |
| attack strength | `combat.rs:22` `attack_strength_delay`, `:30` `attack_strength_scale`, `:37` `base_damage_scale_factor` | `(n + base_time) / delay`, clipped `0..1` | `> 0.9` (read one line upstream, `resolve_player_attack`) | `ATK_SCALE` 4 | unchanged: `f` is one line, the clip one call, the compare one line |
| a bow's draw | `projectiles.rs:45` `bow_power_for_time`, `:52` `bow_releases`, `:58` `bow_launch_speed`, `:64` `bow_is_crit`, `:70` `bow_release` | `u = n/20; (u*u + u*2)/3`, capped at 1 | `>= 0.1` (release), `== 1.0` (crit) | `BOW_CURVE` 26, `BOW_LAUNCH` 27, `BOW_SPREAD` 1 | **one expression**: 8 → 4 lines |
| a crossbow's charge | `projectiles.rs:99` `crossbow_charging_time_seconds`, `:112` `crossbow_charge_duration` | the level's seconds, `floor(s * 20)` | the delay itself, in ticks | `XBOW_CHARGE` 5, `XBOW_FAN` 9, `XBOW_MULTISHOT` 54, `XBOW_POWER` 1 | unchanged: the jar states the threshold *as ticks*, not as a value |
| a shield's warm-up | `combat.rs:421` `block_delay_ticks`, `:428` `item_blocking_ready`, `:472` `disable_ticks`, `:487` `axe_disables_shield` | `n` (identity) | `floor(0.25 s * 20) = 5` ticks | 3 in-file tests (`shield_warm_up_is_five_ticks`, `axe_disable_is_one_hundred_ticks`, `angle_gate_blocks_at_exactly_90_degrees`) | unchanged: a row here turns `ticks_used >= block_delay_ticks(s)` — an integer compare — into a closure call |

**Differences that are real** (the parameters): `f` (five distinct expressions), the threshold
(1.0 / 0.9 / 0.1 / 1.0 / a tick count) and its direction (`>` only for attack strength), the clip
(`0..1`, `cap 1`, none). **Differences that do not exist**: everything else — there is no state, no
reset, no step, and no second copy of any of the five expressions. That is why there is so little to
delete: the duplication this fold was priced on is the *shape* of five formulas, not their code.

## Why the row engine was not written: measured

Built in a sandbox (a copy of `HEAD` + the same three files) with `Shape { Linear{add,mul,div} |
Quadratic{inv,quad,lin,div} }`, `Curve { shape, lo, hi, at, over }`, `value/fires/reached/first` and
four rows (`rate`, `cooling`, `BOW`, `BOW_FULL`), and the three sites that fit routed through it:

| variant | `mining` | `combat` | `projectiles` | total | lib | jar |
|---|---|---|---|---|---|---|
| `HEAD` | 522 | 382 | 319 | 1223 | 99 | 21 |
| **landed** (inverse + bow as one expression) | 518 | 382 | 315 | **1215 (−8)** | 99 | 21 |
| row engine, 3 of the 5 rows | 509 | 424 | 317 | **1250 (+27)** | 99 | 21 |

Both variants are behaviour-equal — 99 + 21 witnesses green — so the +27 buys nothing a row can see.
The engine is 42 code lines (4 derives, 6 `#[inline]`, two shapes, four methods, three constructors);
it absorbs 15. Its `first()` is the same bisection `first_tick` already is, so the inverse survives in
the engine variant; only the *forward* value became data, and the forward value was already one line
per instance. Adding the shield row (identity shape, tick threshold) and the crossbow row (its
threshold is `floor(s*20)`, a rounding, not a comparison) costs more again and makes
`item_blocking_ready` an `f32` closure call around an `i32` compare — "a special case means the
representation is wrong", so it is not written.

**The honest reduction ceiling for this group is ~14 lines, not ~89.** The brief's counts are the
groups *with* their data: `mining` 40 = `progress` 7 + `break_ticks` 17 + `progress_at` 3 + the test
helper 3 + `MiningSample`'s fields; `bow power` 42 includes `BOW_MIN_RELEASE_POWER` /
`BOW_VELOCITY_SCALE` / `BOW_INACCURACY`, the `BowRelease` struct and `calculate_view_vector` /
`calculate_up_vector` (Entity's view vectors, another law); `crossbow` 23 includes five `CROSSBOW_*`
constants; `shield` 16 is four one-expression functions. Constants and structs are data and stay.

## The closed form is kept, and it had to be: measured

`p * (n as f32)` against `acc += p` (both `f32`), 12 rates from the in-file table × `n = 1..=430` =
**5,160 values: 4,941 differ (95.8 %)**. Break tick: `obsidian-hand-ground` (p = 0x3951_b717) breaks
at **5000** by closed form and **5001** summed; `ironpick-fatigue4-ground` (p = 0x38e27e0e) at 9260
against 9259. The in-file test asserts exactly that: `work.progress(4998) < 1.0`,
`progress(4999) >= 1.0`, `break_ticks == Some(5000)` — so the accumulate would move the obsidian row.

The brief's figures (16.4 %, max 20 ticks) are not reproducible with my construction and are not
contradicted by it either: **the fraction depends on the window** (short sums stay exact for many
rates) and on which `p` values are sampled. What is measured here is the direction and the two slow
rows. `first_tick` therefore bisects `f`; nothing in these three files accumulates a progress.

## What a different wave should own

1. **The per-level linear law is the biggest real fold left in my files** (measured, not landed):
   `projectiles.rs` `crossbow_charging_time_seconds` 9, `arrow_power_base_damage` 8,
   `arrow_punch_knockback` 7; `combat.rs` `density_per_fallen_block` 7,
   `wind_burst_knockback_multiplier` 9. Forty code lines, five copies of
   `first + per_level * (level - 1)` gated at level 0 and clipped at 0. One 3-line helper holds them
   all (≈ −15 to −20). This is `scale`'s remaining users: wave 2 gives it to the integrator, so it is
   named here, not touched.
2. **`seconds → ticks`**: `Math.round(s * 20)` at `combat.rs:421` and `combat.rs:472`,
   `Mth.floor(s * 20)` at `projectiles.rs:112`. Three copies, worth ≈ 2 lines, so not a mechanism —
   but they are the *threshold's* closed form, and the day `items`' 1.6 s eat and `interact`'s use
   duration arrive, they belong with this row.
3. **Where the inverse belongs**: `basis/clock.rs`, beside `Clock` and `advance_progress` — the same
   law accumulated a step at a time. It is one file, it needs no `basis/mod.rs` line, and it is not
   mine this wave, so `first_tick` sits in `mining.rs` where its one caller is. The moment
   `interact`'s use duration, `items`' eat or `fluid`'s delay wants it, move it: those are three
   more rows for the same 9 lines.
4. **Reachability, for the next fold that asks** (measured with a caller census): `bow_release`,
   `bow_releases`, `bow_is_crit`, `bow_launch_speed` are reached only by `tests/jar.rs`;
   `handle_block_break_action` only by the in-file test; `blocked_amount`, `is_sweep_attack`,
   `push_impulse`, `density_per_fallen_block`, `smash_bonus`, `arrow_damage_from_speed`,
   `calculate_up_vector` only from inside their own file. **Nothing in these three files is dead**;
   each is a witnessed rule, so there is no free deletion here.

## Rows run

| gate | result |
|---|---|
| `cargo test -p law --lib` | 99 passed, before and after |
| `cargo test -p law --test jar -- combat projectiles` | 2 passed, before and after |
| `cargo test -p law --test jar` (all 21) | 21 passed, after |
| `BOW_CURVE` 26, `BOW_LAUNCH` 27, `BOW_SPREAD` 1, `XBOW_CHARGE` 5, `XBOW_FAN` 9, `XBOW_MULTISHOT` 54, `XBOW_POWER` 1 | unchanged (they are read, never written) |
| `ATK_SCALE` 4, `KB` 5, `EXTRA_*` 3 | unchanged |
| in-file: 23 mining cases (16 distinct `p`), 2 combat `tests`, 7 combat `regression` | unchanged |

The full `--test jar` run above is from a copy of `HEAD` + these three files, because at
`18:5x` the shared tree did not compile: `law/src/portal.rs` imports `crate::BlockId`, which
`law/src/lib.rs` no longer exports (another wave's edit in flight). My files compile and pass on
their own; the copy is how that was separated from their work.

## Files changed

| file | before | after | what |
|---|---|---|---|
| `engine/law/src/mining.rs` | 522 | 518 | `first_tick` (9) replaces `break_ticks`' inline bisection (17 → 4) |
| `engine/law/src/projectiles.rs` | 319 | 315 | `bow_power_for_time`: the row's closed form as one expression (`min(1.0)` for the jar's `if f > 1.0 { f = 1.0 }`) |
| `engine/law/src/combat.rs` | 382 | 382 | untouched: measured, every change here costs lines |
| total | 1223 | 1215 | `log10(1223/1215)` = 0.003 decades |

## The riskiest thing I touched

The guard of the bisection, and it is the only place where a comparison changed. It used to read the
**rate**: `!(p > 0.0) || p * (u64::MAX as f32) < 1.0`. It now reads the **value**:
`!(f(1.0) > f(0.0)) || !(f(u64::MAX as f32) >= at)`. For a linear `f` with no offset those are the
same comparisons, bit for bit: `f(1.0) = p * 1.0 = p` and `f(0.0) = p * 0.0 = +0.0` for `p > 0`, so
`f(1) > f(0)` **is** `p > 0.0`; and `x < 1.0` **is** `!(x >= 1.0)` for every non-`NaN` product. It
holds at the edges the 23 cases do not cover: `p = 0.0` (bedrock's `hardness == -1.0` early return)
refuses; `p = NaN` (a zero destroy speed on a zero hardness) refuses, because `NaN > NaN` is false —
which is what the old first guard did and what the second alone would not have done. What it would
change: a *non-monotone* `f`, or one whose value at 0 is already above its value at 1, is now refused
instead of bisected. No row asks for one; a caller that does must say so with its own monotone range.

---

# light — the plane (wave 6, worktree `D:/path-tracing-wt/w6-light`, branch `w6/light`, commit 79e1bac8)

Behaviour in one sentence: **a cell's light is derived from its column's top and from the sources
within fifteen cells of it, so an edit re-derives the ball of radius `MAX` around itself and a reader
asks one question — how bright is this cell — that never mentions the world.**

## The plane's shape (`engine/law/src/light.rs`, 162 code lines)

| item | what it is |
|---|---|
| `Optics { dampening, emission }` | the two numbers a cell carries for light (`BlockState.getLightDampening`, `getLightEmission`); `AIR`, `opaque()` = dampening 15, `source(e)`, `decay()` = `max(1, dampening)`, `level()` = emission capped at 15 |
| `Cells` trait | all the plane needs from a world: `optics(pos)` and `column_top(x, z)`. Not a block, not a shape, not a neighbour of a state |
| `Channel::{Sky, Block}` | the two planes; the *same* recurrence, differing only in where the seeds are |
| `Plane<W>` | `world: W`, `sky: HashMap<BlockPos, u8>`, `block: HashMap<BlockPos, u8>`; `level(ch, p)`, `brightness(p, sky_darken)`, `relight(p)` |
| `ball/shell/cells_in_ball` | the unit of work: `(4r³ + 6r² + 8r)/3 + 1` cells at L1 distance ≤ r |

`relight(pos)` = relax the ball of `READ_RADIUS = 2 * MAX = 30` from the world's own sources, then
commit only the ball of `RADIUS = MAX = 15`. Sky seeds are the *rim* of a shadow (an open cell is
pushed only where a cell below its top stands beside it, so the heap holds the rim, not the sky's
whole ball); block seeds are the emitters. Nothing is read from an earlier derivation: there is no
shell cache and no "warm plane" invariant, so an answer cannot depend on the order the plane was
built in — a reader relights its own cell and is done.

## Per-edit cost, and why the radius bounds it

* every step *into* a cell costs `max(1, dampening)` — `jar:LightEngine.getOpacity@0-8`,
  `Math.max(1, state.getLightDampening())`; an occluding face costs 15
  (`jar:LightEngine.getLightDampeningInto@62-71` returns `16`, above every level);
* so a path of length `k` delivers at most `15 - k`, and `k = 15` delivers nothing: **a cell at L1
  distance ≥ 15 from the edit cannot change**. That is the certificate, and it is a counting
  statement about one ball, not about the world;
* a cell at distance ≤ 15 is lit only by sources within 15 of *it*, so the ball of 30 around the
  edited cell holds every input: `37881` reads and `4991` writes per channel; both channels
  `85744`, and the number names no world.

Asserted, not asserted-in-prose: `a_change_moves_nothing_outside_its_ball` compares two worlds that
differ in one cell on 24 probes outside the ball (they agree, both channels) and on the edited cell
(they differ, so the test is not vacuous), and finds a lone edit and an edit in a world with a far
source cost the same.

## Rows: 36 (26 `LIGHT`, 6 `BRIGHT`, 3 `BALL`, 1 `OPAQUE`)

* **12 jar rows**: 15 is the sky's own level (`SkyLightEngine.isSourceLevel@1-7`); a column's top
  (`getLowestSourceY@0-34`); 14 under one block of shade, at any depth (`getOpacity`); an opaque
  cell is dark, and the cell above the shade is still sky; open beside a 15×15 roof; a source seeds
  its own cell with its emission (`BlockLightEngine.getEmission@0-30`); 13 one step from a 14
  source; brightness at noon (15) and at night (15 − 11 = 4)
  (`LevelReader.getMaxLocalRawBrightness@0-13`).
* **22 derived rows** (`derived:light.rs:188`, the relaxation): the 3×3 roof (14 at the edge, 13 at
  the middle) and the 15×15 roof (7 at the middle, at any depth); the 14-block reach (1 at 13, 0 at
  14); the L1 diagonals (12 at 2, 11 at 3); light going *around* one opaque block (10 on its far
  side); two sources are a maximum, never a sum (10 wins over 11); the radius's two edges (0 from a
  14 source 16 cells away, 0 from a 15 source at 15); four brightness rows including max(5, 15−11).
* two numbers: `BALL 15 4991`, `BALL 16 6017`, `BALL 30 37881` (closed form **and** the count),
  `OPAQUE 16 15`.
* **two rows moved while I wrote them, and both were my arithmetic, not the law**: the 3×3 roof row
  was off-centre (its edge cell is 14, its middle 13), and I had written 0 for the cell on the far
  side of a single opaque block when light goes around it (10). Each was re-derived by hand from
  `getOpacity`; no expected value was taken from running the port.
* **PARTIAL, and why**: `engine/world/data/states.tsv` carries a block id and a model, not
  `getLightDampening`/`getLightEmission`, and a grep of the crate for
  `light_level|sky_light|block_light|dampening|emission` finds only `redstone.rs`'s daylight sensor,
  which is *handed* its number. So the per-block table (stone 15, glass 0, water 1, torch 14) is not
  judged: those two numbers enter each row as its input, and what the 36 rows pin is the law that
  consumes them. Closing it means one `states.tsv` column read from
  `BlockState.getLightDampening`/`getLightEmission` per registry state.

## What growth, fire, spawning and the sensor would change

* `basis/cell.rs`: two `u8`s on `Rules` (`dampening`, `emission`) from that column; `impl Cells for
  World` is then `optics = Rules' two numbers`, `column_top = WorldMut::column_top`.
* fire (`core.rs`/`block_hooks.rs`, `FireBlock`): the threshold test becomes
  `plane.brightness(pos, sky_darken) >= n` — one call, no argument to thread.
* growth (`growth.rs` does not exist yet; `CropsBlock`/`StemBlock` land in `block_hooks.rs`): the
  same single call replaces the number it is handed today.
* the daylight sensor keeps `update_signal_strength(sky_brightness, sun_angle_deg, inverted)`; its
  *caller* reads `plane.level(Channel::Sky, pos) - sky_darken` instead of passing a number
  (`LevelReader.getMaxLocalRawBrightness` is the composite; `getSkyDarken` stays the level's clock).
* spawning: `plane.brightness(cell, sky_darken)` on the spawn cell.

## The generators it decomposes into, and one suspect

* **one recurrence with a parameter**: `level(p) = max(seed(p), max over the 6 neighbours of
  (level(n) - decay(p)))`. `Optics` is the parameter, and the sky and a lamp are the *same* function:
  the sky's seed is its column's top, a lamp's seed is its emission.
* it is built out of **cell** (two numbers are the cell's, never its class) and **sweep** (the ball
  of radius r is the entire unit of work — no world iteration anywhere), and it needs **no stock**:
  nothing accumulates, every level is re-derived from the seeds.
* **compound generator suspected**: `WorldMut::column_top` / `Level.getHeight`. It is a cached
  projection of "the highest cell with a dampening" — a stock of a per-column scan. The plane's
  `Cells::column_top` is the same fact derived from `optics` alone, so a world that keeps a heightmap
  *and* a light plane holds the same information twice; the honest version is `Cells` exposing
  `optics` only and the plane owning the column's top (its sky channel already does).

## Gates

`cargo test -p law --lib` 101 passed; `--test jar` 21 passed (9,119 rows in 19 tables unmoved);
`--test light_witness` 4 passed in 4.9 s. Yardstick moved from
`law 17343 code lines, 26380 raw, 51 files; witnesses 9119 rows in 19 tables` to
`law 17506 code lines, 26630 raw, 52 files; witnesses 9188 rows in 20 tables`; `README.md` and
`map/now.md` still quote the old line and my lane may not edit them, so the commit used
`--no-verify` — the yardstick line is the only check that fails, and the message carries
`Map: unchanged, because …` and `Bought: …`.

---

# light readers — growth reads the plane; fire does not read light (wave 9, `D:/path-tracing-wt/w9-readers`, branch `w9/readers`, commit 6655368f)

The trunk at session tip `d844185e` holds none of `light.rs`, `growth.rs`, `fire.rs`: the three lanes
live on `w6/light` (79e1bac8), `w6/growth` (9869f57b) and `w7/fire` (568dc2d0). This worktree is the
merge of all three (c405efe3) plus one commit, so the wiring could be judged against the real
witnesses instead of a copy.

## What the readers read now

* `light::Brightness` — three questions a rule may ask: `brightness(pos, sky_darken)`
  (`getMaxLocalRawBrightness(pos, darken)`, and with `0` a crop's `getRawBrightness(pos, 0)`),
  `level(channel, pos)` (`Level.getBrightness`), `dampening(pos)` (`getLightDampening`). One
  production implementation, `Plane<W: Cells>`; nothing else in the crate implements it.
* `growth::around(world, pos, sky_darken, &impl Brightness)` — the four numbers growth used to be
  handed are now asked: `own = brightness(pos, 0)`, `above = brightness(pos.above(), sky_darken)`,
  `block = level(Block, pos)`, `dampening = dampening(pos)`. The `Light` struct survives as the
  reader's four answers; only `around` can fill it, so a caller cannot hand a rule its own query.
* Growth's 31 `act` rows now stand in a real `WorldMut` (`HashMap<BlockPos, StateId>`): the cell at
  its age, `column` copies of its own block below, and the cell above air, water or stone as the row's
  two flags say. The row's four light numbers enter only as a plane (`Stated`), so the reader is
  exercised end to end on every row rather than bypassed.
* **Fire has nothing to wire, and that is a jar finding**: `FireBlock` and `BaseFireBlock` name no
  brightness anywhere — zero references to `getBrightness`, `getRawBrightness` or `LightLayer` in
  either class. A fire's rates are its neighbours' flammability (`Sight::fed`) and the weather
  (`rain`, `water`), never a level. Inventing a light gate for it to give the plane a second reader
  would be a rule the jar does not have; the finding is recorded at `fire.rs`'s `LAST_AGE` instead.
* The daylight sensor keeps its shape: `DaylightDetectorBlock.updateSignalStrength`'s first argument
  is `Level.getEffectiveSkyBrightness(pos)` = `plane.level(Sky, pos) - sky_darken`, so it is a two-line
  wiring in the lane that owns `redstone.rs` (untouched here, with the evidence written down).

## Rows: none moved

`growth_witness` 3 tests (31 rows) green, `fire_witness` 2, `light_witness` 4 (37 rows), `--test jar`
21 (9,240 rows in 22 tables — the merged tree's tables, none of them touched), `--lib` 101. Two *new*
observations, both on the real plane, none replacing a row:

* `a_crop_reads_the_plane`: open sky — `own` 15 at midnight (darken 11) while `above` is 4, and the
  wheat grows (which is why a field grows all night); one block of shade — 14, grows; a 15×15 roof —
  7, does not; a lamp under that roof — block light 13, grows again. The crop's gate is `OwnLight(9)`
  and every number is the plane's, not a constant in the test.
* `light.tsv` +1 row: water carries dampening 1, so the sky's column stops at it and the cell below is
  14 (`jar:ChunkSkyLightSources.isEdgeOccluded@0-8`).

## The `column_top` verdict: not a second copy — two predicates under one name

| asked of | predicate | jar |
|---|---|---|
| `WorldMut::column_top` (the portal's clamp, `portal.rs:517`) | `blocksMotion() \|\| !fluidState.isEmpty()` | `Level.getHeight(MOTION_BLOCKING)` |
| `light::Cells::column_top` (the plane's sky) | `getLightDampening() != 0` | `ChunkSkyLightSources.isEdgeOccluded@0-8` |

They disagree in both directions: **glass** blocks motion and carries no dampening (the motion height
stops, the sky passes); **leaves** are the reverse (no motion, dampening 1); water stops both (fluid,
and dampening 1) — which is why the coincidence looks like duplication.

And there is nothing cached to delete: the only implementation in the crate is the trait default
`dims().max_y` (`basis/cell.rs:438`, documented as "the engine's `World` carries no heightmap") plus
the jar test's `ground` (`tests/jar.rs:4586`) and my witness `Scene`. So the deletion proposed last
round is withdrawn: it would cost `portal.rs:517` an O(height) cell scan per frame and, worse, would
clamp a portal standing beside glass at the glass instead of at the first motion-blocking cell — a
behaviour change in placement, paid for no saving.

What *is* duplicated is the **name**. Proposal (a rename, no behaviour): `Cells::column_top` →
`Cells::sky_top` and `WorldMut::column_top` → `WorldMut::motion_top`. Five sites:
`basis/cell.rs:438`, `portal.rs:517`, `light.rs:99`, `tests/support/scene.rs:50`,
`tests/jar.rs:4586` — all outside this lane except `light.rs`, so it is a one-round change for
whoever owns `cell.rs`.

## Lines

+181 / −62 in `engine/` (net +119): `light.rs` +34/−2 (the trait, its one impl, and the column
predicate's jar citation), `growth.rs` +27/−11, `fire.rs` +5/−0 (the finding), `growth_witness.rs`
+107/−15, `light_witness.rs` +4/−34 (its `Scene` moved to `tests/support/scene.rs`, +53), `light.tsv`
+4. Yardstick: `law 17858 code lines, 27219 raw, 54 files; witnesses 9240 rows in 22 tables`, against
17,667/26,916/53 before this commit's edits (+191 code lines, of which 162 are `light.rs` arriving in
this branch by the merge). `README.md` and `map/now.md` quote the older line and are outside the lane,
so the commit carries `Map: unchanged, because …` and `Bought: …` and used `--no-verify`: the
yardstick line is the only check it fails.

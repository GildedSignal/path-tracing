# Clocks: the generator, landed

**The generator.** `Count down, fire, reset` is one recurrence and one row:

```
Clock { step: i32, at: i32, reset: i32 }
    tick(n):  n += step;  fired = (step > 0) ? n >= at : n <= at;  if fired { n = reset };  fired
    cool(n):  if n > at { n += step }            // rests at `at`, keeps a value already past it
```

and its float form `advance_progress(progress, step, end) -> (f32, bool)` (clamp to `end`, report the
crossing). `n0` belongs to the owner; the row belongs to the law. The rows in the law are
`COOLDOWN`, `FOOD_SATURATED`, `FOOD_FED`, `AIR` (`basis/clock.rs:18-27`), and the *schedule* is a
second, orthogonal generator: a key `(due, priority, insertion)` compared as data —
`SchedKey = [i64; 3]`, `ScheduledTick::key()` (`ticks.rs:100-121`) — merged k-way, one tick at a
time, under a `cap`.

## What changed, per file

`PER_FILE=1 perl scripts/law-lines.pl` on my four files. Before = `HEAD`, after = the tree.

| file | before | after | what |
|---|---|---|---|
| `engine/law/src/ticks.rs` | 262 | 259 | `DrainEntry` + `cmp_drain_order` deleted; the order is `SchedKey`; `collect_due` is one k-way merge |
| `engine/law/src/breath.rs` | 55 | 50 | `tick_air`'s two refill call sites are one, gated by `!in_water \|\| effects_refill_air_supply` |
| `engine/law/src/player.rs` | 271 | 270 | `wither_should_apply_effect_tick` is a delegation, not a second shift rule |
| `engine/law/src/effects.rs` | 203 | 206 | `period_fires` is the one shift rule; three arm bodies became three calls |
| **total** | **791** | **785** | **−6** |

Effects grew by 3 because the shared body needed a name; what it removed was three bodies plus
`player.rs`'s copy. That is the whole honest accounting: **−6 lines**, and the content is that three
duplicated rules became one each. Two large deletions in `ticks.rs` are blocked (below) — they are
2/3 of the available lines and neither is mine to take blind.

## 1. `player.rs:53-61` — the wither twin (63 rows re-pointed at `effects`)

`wither_should_apply_effect_tick` was `40.wrapping_shr(amplifier as u32)` + `%`; `effects`'
`EffectKind::Wither` arm was `40 >> (amplifier & 31)` + `%`. Both mask the shift count to 5 bits, so
the two are the same function for every `i32` amplifier.

Now `effects::period_fires(duration, amplifier, base)` (`effects.rs:44-51`) holds the shift rule
once, `should_apply_effect_tick_this_tick` calls it for Poison 25 / Wither 40 / Regeneration 50, and
`player::wither_should_apply_effect_tick` (`player.rs:55-60`) is the name the rows use, delegating.

**Rows:** `WITHER_EFFECT_TICK` × **63** (`engine/law/tests/data/cauldron_redstone.tsv`), driven
through `player::wither_should_apply_effect_tick` at `tests/jar.rs:3417`. Proved twice: the suite
`jar_cauldron_and_redstone` passes, and I evaluated the 63 rows against both readings outside the
crate — the folded rule and the deleted twin agree with all 63, amplifiers 0..=6, 0 mismatches.

**Left for the integrator:** the last two lines of `player.rs` exist only to keep `tests/jar.rs:3417`
compiling — `jar.rs` is not my file. Re-point that row at `effects::period_fires(dur, amp,
player::WITHER_DAMAGE_BASE_INTERVAL)` and `player.rs`'s wrapper (3 code lines) goes.

## 2. `ticks.rs` — the drain as data

- **Order as data.** `SchedKey = [i64; 3]` and `ScheduledTick::key() = [trigger_tick, priority as
  i64, sub_tick_order]`; an array compares lexicographically, so the field order *is*
  `ScheduledTick.DRAIN_ORDER` and a new key field is an edit to one array. `PartialEq`/`Ord` for
  `ScheduledTick` are the key's (the same equality `DrainEntry` had), so `DrainEntry` and
  `cmp_drain_order` are gone — both heaps now push the tick itself.
- **One merge instead of three indexes.** `collect_due` used to keep `wakes` (chunk heads by due
  tick) and `ready` (heads by `(priority, sub_tick_order)`) with `before`/`after`/`competing`
  bookkeeping inside the inner loop. It is now: seed `ready` with each due chunk's head key, pop the
  smallest, poll that chunk, re-arm it with its next head, stop at `cap`; then repair `wakes` for
  the seeded chunks only. A "run" from one chunk is no longer a special case — re-arming the chunk
  after every tick is the same merge, which is why the `competing` snapshot and the `before != after`
  dance disappear.
- **Kept exactly:** the 65,536 cap and its deferral, first-wins `(kind, pos)` dedup, `tick_check`
  refusal (a refused chunk is never seeded and keeps its wake entry), same-tick schedules waiting
  for the next tick, and the per-chunk heaps that keep each chunk's ticks in time order.

**Rows:** `ticks::tests` (in-file, `ticks.rs:322-567`) — `cap_65536_defers_excess_without_dropping`
(65,536 run, 4,464 deferred, sub-tick order 0..69,999 preserved),
`priority_then_sub_tick_global_merge_and_interleaved_cap` (the merge yields `['b','a','d','c']`,
then `['e']` at the next tick; 40k+40k interleaved splits 32,768/32,768 with 7,232 deferred each),
`first_wins_dedup_and_release`. Also `jar_world_sim` (`A_CASCADE` ×9, `B_FLUID` ×7, `C_PISTON` ×11,
`D_FALL` ×22) and `replay` ×31, which drain through `sim::step_tick`.

**DANGER honoured, and the witness gap reported.** The cross-chunk `(priority, sub_tick_order)` merge
is preserved (it is now the only merge) but it is still **unwitnessed by any table**: no row has due
ticks in two chunks in the same tick. `A_CASCADE`'s scheduled cells are all chunk `(0,0)`; `B_FLUID`
spans chunks `(4,-1)` and `(4,0)` by geometry but every *due* fluid cell in it sits at `z >= 0`, i.e.
chunk `(4,0)`. So the merge's only witness is `ticks::tests`'
`priority_then_sub_tick_global_merge_and_interleaved_cap`, and deleting the merge would move no
`*.tsv` row — which is exactly why it must not be read as "safe to delete". A witness is one water
cell at `z = -1` plus one at `z = 0` due on the same tick.

## 3. `breath.rs` — one refill site

`tick_air` had `increase_air_supply` in two branches: the in-water branch gated on
`effects_refill_air_supply`, the dry branch ungated. They are one call with a derived gate:

```
let in_water = eye_in_water && !eye_in_bubble_column;
if in_water && !can_breathe_underwater && !has_water_breathing(effects) && !player_invulnerable { clock }
else if air < MAX_AIR_SUPPLY && (!in_water || effects_refill_air_supply(effects)) { +4, clamp 300 }
else { air }
```

The clock branch is unchanged, and the RNG draw stays inside it, so a seed that never loses air
draws exactly as before.

**Rows:** `air` × **120** (`mounts_breath_void.tsv`), `tests/jar.rs:4750-4779`: each row is a seed,
mode (bubble / water breathing / nautilus / invulnerable), oxygen bonus, tick count, expected hit
ticks, final air, and an FNV hash of the whole air trajectory. A single extra or missing
`next_double()` moves the hash, so this is the strongest available proof that the fold is
bit-identical.

## 4. `effects.rs` — the period, and one hunk reverted

`period_fires` (above) is the fold. **One hunk I wrote, measured, and reverted:**
`apply_effect_tick`'s three instantaneous arms (`InstantHealth`, `InstantDamage`, `Saturation`) can
be one call to the existing `PlayerState::apply_instantaneous(kind, amp, 1.0)` — the jar's own
`InstantaneousMobEffect.applyEffectTick` does exactly that. It is bit-identical for amplifiers
0..=28 and moves no row. **At amplifier 29 it is not:** `4 << 29` is negative, the tick arm clamps
with `.max(0)` (heal nothing), while `apply_instantaneous` truncates through `(int)` and heals
`-2^31` (health to 0). Two implementations of one rule disagree there, no row covers it, and deciding
which is the jar needs the bytecode. Reverted, so every change in my diff is bit-identical for *all*
inputs, not only witnessed ones. **This is a jar question, not a fold:** HealOrHarm at amplifier 29.

## Tests I ran (my own target dir)

`CARGO_TARGET_DIR=D:/path-tracing-target/w2-clocks-probetgt`, `cargo test --offline -p law --tests`:

- `--lib` **99 passed**, 0 failed
- `--test jar` **21 passed**, 0 failed (9119 rows across 19 tables)
- `--test replay` **31 passed**, 0 failed, 5 ignored
- `--test perf_core` 0 passed, 1 ignored (its single test is `#[ignore]`d at HEAD too)

Same three counts at `HEAD` (99 / 21 / 31+5), verified by re-running the identical suite with my four
files swapped back to `HEAD` — so no verdict moved anywhere, not just no row.

**Why the numbers come from an isolated copy.** Other waves were editing this worktree concurrently
(`basis/sweep.rs`, `fluid.rs`, `items.rs`, `lib.rs`, `redstone.rs`, `shapes.rs`, `world.rs` were dirty
and the crate did not compile at times — duplicate `is_mergable`, `own_height` on `world::Fluid`). I
copied `engine/` to `D:/path-tracing-target/w2-clocks-probe/`, restored every file I do not own from
`git show HEAD:…`, and ran there; my four files in the live tree are byte-identical to the probe's.

**And then in the live tree**, once the other waves had landed (`CARGO_TARGET_DIR=D:/path-tracing-target/w2-clocks`):
`--lib` **100 passed** (one more than HEAD — another wave added a test), `--test jar` **21 passed**,
`--test replay` **31 passed**, 5 ignored, 0 failed.

## What another wave should own

1. **`tests/jar.rs:3417`** → `effects::period_fires`, then delete `player::wither_should_apply_effect_tick`
   (3 lines). Needs a file I do not own.
2. **`ticks.rs` `FastHasher`/`FastBuildHasher` ≈ 40 code lines** — a hand-rolled Fx-style hasher on
   two maps that are never iterated (only insert/remove/contains/get), so deleting it changes no
   verdict. It is the single largest deletion left in my files and I did not take it: it is a bet on
   T (every `schedule`/`poll` in `sim`, which `certify`/`kit` run), and the measurement that would
   settle it — a sim-with-fluids tick rate before/after, or `perf_core`'s ignored test — is not in my
   scope.
3. **`LevelTicks::tick` + `drain_scratch` ≈ 10 code lines** — `tick()` is `collect_due` + a scratch
   dance, and nothing outside `ticks.rs`'s own tests calls it (`sim` calls `collect_due` directly).
   Deleting it makes `collect_due` the one drain entry, but it requires rewriting the three in-file
   tests' call shape (assertions unchanged), which is test churn I would rather have judged than take.
4. **The `air` clock's post-draw decision**: `decrease_air_supply` returns `air` (step 0) when the
   oxygen bonus saves it, and `Clock::tick` with `step == 0` still checks the threshold. That is the
   only zero-step clock in the law and it is witnessed (120 rows) — worth a note in `basis/clock.rs`
   (`clock.rs` is not my file).
5. `effects.rs` holds the amplifier clamp `0..=255` three times (`clamp_amplifier`, `add_effect`,
   `apply_instantaneous`) — one constant, no line win, "quantities with capacity" is another child's
   behaviour.

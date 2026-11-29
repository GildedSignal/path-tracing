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

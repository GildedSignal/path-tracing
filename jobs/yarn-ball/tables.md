# tables: the in-file witnesses of `mining` and `core` as rows

Tag `w4-tables`, branch `w4/tables`, worktree `D:/path-tracing-wt/w4-tables`.
Representation only: not one law line changed, not one expected bit, tick or log entry moved.

## The premise, corrected by measurement

The task says the in-file test modules are counted as law code by the yardstick. **They are not.**
`scripts/law-lines.pl` arms on `#[cfg(test)]` and skips to the matching brace, so
`mod destroy_speed_tests` / `mod part4_and_part5_tests` in `mining.rs` and `mod witnesses` in
`core.rs` were already outside the code count. Measured, not estimated:

| file | code lines before | after | raw lines before | after |
|---|---|---|---|---|
| `engine/law/src/mining.rs` | 518 | **518** | 1243 | **755** |
| `engine/law/src/core.rs` | 815 | **815** | 1224 | **1100** |
| `engine/law/tests/jar.rs` (not a law file, not counted) | — | — | 4841 | 5221 |
| `engine/law/src`, all 51 files | 17451 | **17451** | 26332 | **25720** |

So the thing this lane buys is not code lines. It is the two numbers the owner measures:

```
before:  law 17451 code lines, 26332 raw, 51 files; witnesses 9119 rows in 19 tables
after:   law 17451 code lines, 25720 raw, 51 files; witnesses 9231 rows in 34 tables
```

**+112 rows, +15 tables.** No new table carries a `#` comment line, so the yardstick's
non-blank-line count is exactly the case count: **98 case rows + 14 seed rows = 112**, listed below.
The law bodies are byte-identical to `HEAD` (checked by slicing lines 1–617 of `mining.rs` and
1–971 of `core.rs` out of `git show HEAD:` and `diff`-ing: `core.rs` identical, `mining.rs`
identical except one blank line collapsed).

## What now proves each former in-file test

| was | rows now | file |
|---|---|---|
| `mining::destroy_speed_tests::jar_destroy_speed_and_progress_witnesses`, the 23-case array | 23 (progress bits + k_break each) | `mining_destroy_speed.tsv` |
| `mining::tool_rules_first_match_scans_independently`, 3 cases | 3 (speed, correct_for_drops, has_correct) | `mining_tool_rules.tsv` |
| `mining::part4_and_part5_tests`, the 6 `in_range` asserts | 6 | `mining_reach.tsv` |
| `mining::part4_and_part5_tests`, the 5 `block_action_restricted` asserts | 5 | `mining_action_restricted.tsv` |
| `mining::part4_and_part5_tests`, 4 `remove_block_write` asserts | 4 (replacement + flags) | `mining_remove_block.tsv` |
| `mining::...side_effects_witnesses`, 4 `can_destroy_block` asserts | 4 | `mining_can_destroy.tsv` |
| `mining::...side_effects_witnesses`, 3 `item_mine_block_durability_cost` asserts | 3 | `mining_durability.tsv` |
| `mining::...side_effects_witnesses`, the 4 exhaustion asserts | 4 | `mining_exhaustion.tsv` |
| `mining::...side_effects_witnesses`, the 7 `destroy_block` cases | 7 (the whole write log each) | `mining_destroy_block.tsv` |
| `core::witnesses::flying_speed_witnesses`, 4 cases | 4 | `core_flying_speed.tsv` |
| `core::witnesses::knockback_branches`, 6 cases | 5 rows + 1 code line (NaN) | `core_knockback.tsv` |
| `core::witnesses::server_resource_cadences_precede_food_data`, 19 cases | 19 tick rows + 7 seed rows | `core_food_ticks.tsv`, `core_food_seeds.tsv` |
| `core::witnesses::sprint_window_food_and_item_witnesses`, 11 asserts | 11 step rows + 7 seed rows | `core_sprint_steps.tsv`, `core_sprint_states.tsv` |
| `core::witnesses::jar_sprint_latch_corpus` (already read `sprint.tsv`) | 4096 rows unchanged, the reader moved to `jar.rs` | `sprint.tsv` |

Two cases grew in strength, and only in the direction of pinning more: `destroy_block` cases that
used to read `effects[0]` or `effects[2]` now pin the whole write log, and the tool-rule cases now
assert `correct_for_drops` itself instead of the `has_correct_tool_for_drops` value derived from it.
Nothing was dropped, nothing got a tolerance, no `#[allow]`.

## What stayed as code, and why

| case | why it is not a row |
|---|---|
| `mining::witnesses::obsidian_break_bracket_is_five_thousand_ticks` | The assertion is a two-sided inequality on `progress_at` (`mining.rs:160`), reached only through the `#[cfg(test)] impl MiningWork`. A row would need a new `pub` on the law. It is the only witness that the closed form `p * (n as f32)` and `first_tick`'s bisection agree at the 5000th tick. |
| `mining::witnesses::break_packet_clock_sequences` | Each case is a sequence of packets against one live `BreakPacketClock`, and the STOP matrix asserts the clock is *byte-for-byte unchanged* between two steps (`assert_eq!(c5, snap)`). "No write happened" is a property of a run, not of a row. |
| `core::witnesses::swim_machine_oracle_cases` | `swim` (`core.rs:144`) is private, so `tests/jar.rs` cannot call it. The 6 tuple rows could be a table the moment `swim` is public or the row goes through `try_tick`. |
| `core::witnesses::lava_hurt_and_collector_witnesses` | Needs `Collector` and the private `FREEZE`/`CLEAR_FREEZE` constants (`core.rs:626`); the interesting part is an ordering *within one flush*, which is control flow. The three standalone `hurt` cases in it could be a row set (see "another lane" below). |
| `core::witnesses::push_out_direction_order_and_suffocation` | `push_out` is `#[cfg(test)]`-only (`core.rs:176`). |
| `core::witnesses::fluid_only_intersection_is_visited_and_extinguishes` | Needs the private `segment` (`core.rs:715`) and a caller-owned `seen` set. |
| `core::witnesses::flying_takes_no_current` | Needs the private `immerse` (`core.rs:559`). |
| the NaN knockback case | The gate is `is_nan()`, not a value; pinning a NaN payload would pin how a comparison propagates inside the law, not what it returns. Kept as a 6-line assert in `jar.rs` beside the rows. |

`-` in an expected column means "the case never pinned this field" (S6 pins only `sprinting`, A3 only
the window, `saturation-rollover` only saturation, two knockback rows only the axis they assert).
`-` in `core_sprint_steps.tsv`'s item columns means "carried from the previous step". The rows are
exactly as strong as the code they replace.

## The generator of mining's law body

With the 488 raw lines of scaffolding gone, `mining.rs` is 755 raw / 518 code lines and is **three
shapes**, not seven concerns. A programmer can write the whole file like this:

```
destroy_speed = chain(tool_base, [
    AddIfAbove(1.0, efficiency),            // the gate reads the value the chain has reached
    Mul(haste), Mul(fatigue), Mul(block_break_speed), Mul(submerged), Div(grounded),
])
    haste     = 1 + 0.2 * (amp + 1)                                  // amp = max(haste, conduit)
    fatigue   = row lookup in the amplifier: {None 1, 0 0.3, 1 0.09, 2 0.0027, _ 8.1e-4}
    submerged = pick(eye_in_water, submerged_mining_speed, 1.0)
    grounded  = pick(on_ground, 1.0, 5.0)
progress      = destroy_speed / hardness / pick(correct_tool, 30.0, 100.0)     // 0 if hardness = -1
break_ticks   = least n >= 1 with progress * n >= 1.0        // bisection on the closed form
progress_at   = per_tick * (now - start + 1)                 // never a sum of per_tick
```

1. **A linear gain chain whose parameters are data** — "a value under gated factors". `scale::chain`
   already is the generator (`mining.rs:91`); what mining still spells by hand is the four parameter
   *tables*: the haste line, the fatigue bucket table at `mining.rs:95-100`, and the two `pick`s.
   The fatigue table is **not** a power: `0.09 * 0.3 = 0.027 ≠ 0.0027`, so `0.3^n` is refuted by the
   third bucket, and any fold of it into a recurrence must keep the lookup.
2. **First-match scan over rows, applied to the same list twice** — `evaluate_tool_rules`
   (`mining.rs:22`) runs "first row that matches and carries this column, else the default" once for
   `speed` and once for `correct_for_drops`. `PartnerRemovalRule` in `destroy_block`
   (`mining.rs:507`) is the second instance: a row says which gate, which offset, what to write.
   `handle_block_break_action` (`mining.rs:280`) is the third: ordered guards, first match wins, and
   each refusal names itself in the outcome. One generator: *ordered guards whose decision is data*.
3. **One saturating quantity or counter per tick** — `progress_at` (linear closed form),
   `first_tick` (a monotone predicate inverted by bisection: `p*n` and `n` additions of `p` disagree
   on 95.8 % of sampled values, so it must never be summed), `add_exhaustion` (`min(current+delta,40)`,
   `mining.rs:372`). "Settle to a fixed point" is not here; "count down, fire, reset" (`basis::clock`)
   and "quantities with capacity" are, and the latter is the inventory's named gap.

The only thing in the file that is *not* one of the three is `BreakPacketClock`: a `basis::clock`
with three latched fields (`is_destroying_block`, `destroy_pos`, `delayed_*`) and an outcome enum as
"what firing does". It is already the right shape; it is not refactored here.

## What another lane should own

- **`interact`** — the 6 rows of `mining_reach.tsv` are `interact::is_within_block_interaction_range`
  (`interact.rs:165`) against `SERVER_INTERACTION_RANGE_TOLERANCE` (`interact.rs:12`). They sit in a
  mining table only because they lived in mining's in-file module; they belong in the reach set.
- **`scale`** — the fatigue bucket table (`mining.rs:95-100`) and the 30/100 divisor pick in
  `MiningSample::progress` (`mining.rs:138`) are `Step` rows. `player_destroy_speed` already calls
  `chain`; the four parameters are the remaining hand-written part.
- **Quantities with capacity (the gap)** — `mining::add_exhaustion` (cap `FOOD_EXHAUSTION_CAP = 40.0`)
  and `core::exhausted` (`core.rs:858`, the same `.min(40.0f32)`, gated on `invulnerable`) are one
  saturating quantity with the cap spelled twice, in two files that are now both mine to read. Only
  `mining_exhaustion.tsv`'s `cap-45` row makes a cap bind; the food rows never do (14.9 against 20).
- **Integrator / `map/`** — `README.md` and `map/now.md` quote the yardstick, which moved from
  `9119 rows in 19 tables` to `9231 rows in 34 tables`. `scripts/yardstick.sh --check` therefore fails
  and I committed with `--no-verify`, as instructed. The new line is the one above; the code-line part
  did not change.
- **`core`** — the three standalone `hurt` window cases (10 ticks → debit, 11 with a smaller raw hit
  → refuse, 11 with a larger one → excess only) are pure `(HurtCooldown, Hit::LAVA) -> (bool, state)`
  rows and could leave `core.rs` for good once `Hit`/`HurtCooldown` are read from a row reader; they
  are still in-file, inside the collector test that needs private helpers.

## How it was checked

- `cargo test --offline -p law --lib` → **93 passed** (was 100: 7 in-file tests became 10 `jar.rs`
  tests; `mining.rs` keeps one `#[cfg(test)] mod` of 2 cases, `core.rs` one of 5).
- `cargo test --offline -p law --test jar` → **31 passed** (was 21; 10 new table readers).
- `cargo test --offline -p law --test replay` → **31 passed, 5 ignored**, no `--skip`: `event_face`
  ran its full ~60 s, 198.7 s wall against the 194.8 s baseline.
- Every row passed on the first run except one (`core_sprint_steps.tsv`'s S2 second step): I had
  written `using_item = 0` where the original calls `using(&mut s, false)`, which sets
  `using_item = true` and `use_item_can_sprint = Some(false)`. Fixed by making the row say
  what the case said — not by relaxing the assertion. The 7 `destroy_block` write logs, including the
  four the original never spelled out in full, were derived by hand from the law and passed first
  time.
- Not run: `perf_core` (no law code path changed).

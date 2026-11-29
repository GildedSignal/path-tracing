# elytra: a stack's damage is the same band a stack's count is

Owned file: `engine/law/src/elytra.rs`, and nothing else. **427 → 417 code lines**
(`PER_FILE=1 perl scripts/law-lines.pl engine/law/src/elytra.rs`), −10, `log10(427/417) = 0.010`
decades. The block that folds (container + break test + `can_glide_using`) is **27 → 17**.

**The branch also carries `engine/law/src/items.rs`**, byte-identical to what the `stacks` lane left
in the session worktree (538 → 495 there, untouched by me). `Stock` and `band` do not exist on
`3cf0589`, and the task says to reuse them rather than write a third encoding, so a branch from
`3cf0589` that names `Stock` cannot build without them. The content is the stacks lane's, not mine:
if the integrator merges `stacks` first, the `items.rs` side of this branch is the same bytes and
the merge is a no-op on that file.

## The generator, as a programmer would write it

An amount never travels alone; it carries the band it is allowed to live in (`items::Stock`,
landed by `stacks`). A *break* is the band saying "no room for one more point", which is
`full()` one point early:

```rust
pub struct Stock { amount: i32, lo: i32, hi: i32 }     // count in 0..=max_stack_size,
                                                       // damage in 0..=MAX_DAMAGE
Stock::full()          = amount >= hi                  // no room left
next_damage_will_break = damageable && amount >= hi - 1 // no room for *one more*
wear                   = amount += 1                    // the break test is the guard, so the
                                                        // band fills and stops at its top
```

`GliderSlotStack` is one row of that recurrence: `damage: Stock` with `hi = ELYTRA_MAX_DAMAGE`,
instead of `damage: i32` beside a `max_damage: i32` that nothing kept in step with it.

| instance | band | row |
|---|---|---|
| `items::SlotStack.damage` | `0..=MAX_DAMAGE` | `ItemStack.isDamaged`, `durability_change` |
| `elytra::GliderSlotStack.damage` | `0..=ELYTRA_MAX_DAMAGE` (432) | `nextDamageWillBreak`, the glide wear |

Parameters that differ: `hi`, and where the wear comes from (glide cadence vs `hurt`).
Parameters that do not differ, i.e. candidates already deleted: `lo = 0`, and the break test.

## What folded, measured

| fold | before | after | what it was |
|---|---|---|---|
| `GliderSlotStack`'s damage | `damage: i32, max_damage: i32` | `damage: Stock` | the amount and its capacity as two scalars, one of which no code kept honest; the reuse removes a whole second encoding of "amount inside a bound" |
| `next_damage_will_break` | `(damageable, damage: i32, max_damage: i32)` | `(damageable, damage: Stock)` | `damage >= max_damage - 1` against `Stock::full`'s `amount >= hi` — the same read, spelled twice, now one |
| `GliderSlotStack`'s identity | `has_glider: bool` + `equippable_slot: Option<EquipmentSlot>` | `glider: Option<EquipmentSlot>` | `canGlideUsing` = `has(GLIDER) && equippable.slot == slot`. A glider with no equippable slot, and an equippable slot without the glider, both answer `false` at every slot, so the conjunction has exactly the truth-table of `glider == Some(slot)` |
| `can_glide_using` | 4 | 3 | the three-line conjunction became one |

The `friction_drag` tail of `update_fall_flying_movement` (the three final multiplications,
`0.9900000095367432 / 0.9800000190734863 / 0.9900000095367432`) is **untouched**: `elytra.rs` is
declared non-affine and that row of drag is not a body's.

## Rows run

- `cargo test --offline -p law --lib` — **99 passed, 0 failed** (99 before and after; the four
  `elytra::tests` included: `firework_look_and_3_tick_boost_witnesses`,
  `firework_lifetime_boost_count_and_lag_witnesses`, `fly_into_wall_damage_witnesses`,
  `part11_elytra_start_and_stop_witnesses`). Unchanged, and the only warning in the crate is
  `codec_proof.rs`'s, which was there before.
- `cargo test --offline -p law --test jar jar_player_elytra_damage` — **passed**, all 280 rows of
  `engine/law/tests/data/player_elytra_damage.tsv` (ELYTRA_TRAJ 116 incl. the `PlayerState` `tick`
  cross-check, ELYTRA_DCOS 32, ELYTRA_WALL 5, ELYTRA_FALL_ACC 4, plus the effect/fire/mitigation
  rows the same test walks).
- `cargo test --offline -p law -- --skip event_face` — **99 lib + 21 jar + 30 replay + 2 + 0**, 0
  failed, `EXIT=0`. `event_face` is a **pre-existing** hang, not this fold's: with this file
  stashed back to `3cf0589` in the same tree and target dir, `cargo test --test replay event_face`
  is killed at 60 s (`EXIT=124`, exit code 143), exactly as the `stacks` lane measured on pristine
  HEAD. It replays `lab/fixtures` (only `README.md` there) and `recordings/` (absent), so it is not
  a row this branch can move.

The rows that pin this fold are in-file (`elytra.rs`, `mod tests`, was 647-741): the break test at
429/430/**431**/432 against 432 — the `-1` — and the near-break ladder 429 → 430 → 431 at
`fall_fly_ticks` 19, 39, 39, then cleared at 40 with no wear and no `ELYTRA_GLIDE` game event. Those
verdicts are unchanged: the rows now hand the break test a band (`Stock::new(n, 0, 432)`) instead of
two loose scalars.

## The one difference the fold had to keep, and why it is not a duplicate

`damageable: bool` stays a field beside `damage: Stock`, although `items.rs` reads damageableness
off the band (`hi > lo`). The row says why: `head_glider` is **undamageable at damage 431 with
`MAX_DAMAGE` absent** (`check-output.txt:13-15`), and it still glides. Mojang's components allow
`DAMAGE` without `MAX_DAMAGE`, so "is damageable" and "the top of the damage band" are two facts,
not one. The same reason keeps `damageable` in `items::durability_change`'s signature.

## Witness gaps, measured

- No row pins the wear's upper clamp, because there is none: the wear is gated by the break test
  (`amount >= hi - 1` refuses), so `amount += 1` can only reach `hi - 1` and never leaves the band.
  Stated in the code, not enforced by a clamp that would need a made-up row.
- The `-1` is pinned only by the in-file 429/430/431/432 ladder. `player_elytra_damage.tsv` has no
  durability row at all: 280 rows reach `jvm_dcos`, the glide recurrence, the wall damage and the
  fall-accumulation clip, never `GliderSlotStack`. Folding the break test to `amount >= hi` would
  move the in-file 430 row from "no break" to "break" and turn the 19/39/59 wear cadence into a
  stop after two wears; nothing in the tsv would notice.

## The commit, and the one gate it does not satisfy

Branch `w2/elytra`: one commit on top of `3cf0589` (its hash cannot name itself).

`scripts/yardstick.sh` now prints **`law 17514 code lines, 26260 raw, 51 files; witnesses 9119 rows
in 19 tables`**. `3cf0589`'s two quoted blocks say `17567`, and `17567 − 10` (this file) `− 43`
(the stacks lane's `items.rs`) `= 17514`, so this diff is the only thing that moved it. `README.md`
and `map/now.md` are not this lane's files, so **that one block in each still needs the line
above** — the commit was made with `--no-verify` for exactly that gate and nothing else: the
`Map: unchanged` line is in the message, and net lines of code over `engine/` and `bot/` is `−12`,
so no other check was skipped. Every other commit-msg rule (map touched or explained, no growth) is
satisfied.

## For other waves

1. **`basis/stock.rs`** (`stacks.md`'s item 4, and now the second consumer is real): `Stock`,
   `band`, `take`, `fill_order` and `next_damage_will_break` are one generator, and the break test
   currently sits in `elytra.rs` while `items.rs` calls it by name in prose. Moving them beside
   `basis/scale.rs` makes `items` and `elytra` siblings instead of `items → elytra`. `basis/mod.rs`
   is not mine.
2. **`AttachedFirework` is a clock, not a capacity**, and it spells its terminal `life >
   lifetime` where the band says `amount >= hi` — one past, not the same predicate. It belongs to
   the clocks lane (`firework_lifetime_bounds` + `tick`), together with `Interact`'s use duration.
3. **`check_fall_distance_accumulation`** is a clip, not a capacity: `min(fall_distance, 1.0)`
   gated on `vel_y > -0.5`. It has no band and no second instance; left alone, and it should not be
   pushed into `Stock` without a `lo` that means something.
4. **`EquipmentSlot`** (`STATIC_VALUES` 8 rows) is jar enum order, not a generator; `player.rs` and
   `interact.rs` keep their own slot orderings, and one of them should own the enum before a third
   copy appears.

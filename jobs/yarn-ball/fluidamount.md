# A fluid amount is one bounded integer

## The generator

A bounded integer relaxing over the cell graph, its capacity, its decay and its source set as
parameters, plus the vanilla `LEVEL` as a projection. No class, one number.

```
state      amount: u8 in 0..=8, falling: bool, source: bool      // 0 = no fluid, not a level
parameters CAP = 8, decay drop_off (water 1, fast lava 1, lava 2), falling override 7

level(a)        = source ? 0 : CAP - min(CAP, amount) + 8*falling          // getLegacyLevel, 0..=15
spread(a)       = falling ? 7 : amount - drop_off,   None when <= 0        // spreadToSides
new_liquid      = source_neighbors >= 2 && can_convert && below_solid_or_same_source -> source
                  fed_from_above                                                     -> (8, falling)
                  else                                       max_neighbor - drop_off, floored at 0
height(a)       = amount / 9                                               // getOwnHeight
```

Three places held that number (`amount/falling/source`, the legacy level `0..=15`, and
`Option<u8> + Option<bool>`). One type holds it now: `fluid::Amount`. `FluidCell` is a one-line
alias so the five other files still compile; it dies with the migrations in §4.

## 1. Landed

| file | before | after | what changed |
|---|---|---|---|
| `engine/law/src/fluid.rs` | **354** | **348** | `FluidCell` → `Amount` (+alias); `side_amount` returns the amount, not a level; `get_new_liquid` returns the amount through the two named states; the `if > 8 { 8 }` hand-roll is the decrement's own `saturating_sub` |
| `engine/law/src/world.rs` | **598** | **596** | one `Fluid::raw` decode replaces `own_height` + the `FALLING` panic closure; the height formula is now computed once, in `Amount::own_height` |

`PER_FILE=1 perl scripts/law-lines.pl`: 952 / 1298 → **944 / 1305**. The amount region of
fluid.rs (struct + `legacy_level` + `side_amount` + `get_new_liquid`, old lines 76-145) went
55 → 49 code lines.

Why only −8: most of the 79 measured lines *are* the recurrence (the three branches, the falling
override, the enum, the height). The duplicated part is one decode (3 lines in `sim.rs`, 1 in
`cell.rs`), one field pair (7 lines in `world.rs`) and one dead payload (4 lines) — all in files
this task does not own.
A first attempt that also wrote `from_legacy`/`from_raw` in fluid.rs measured **371** lines — two
decoders in two files, which is the defect, not the fold. It was reverted and is §4.

The two shapes that did collapse, and the behaviour that proves they are the same rule:

- `side_amount` used to answer a bare level `u8` and the caller rebuilt a cell from it
  (`FluidCell { amount: amt, falling: false, source: false }`, in the in-file test only). The
  answer *is* the amount, so it returns `Option<Amount>`: `None` is the gate, and `sim.rs:1551`
  already only asks `.is_none()`. Nothing outside fluid.rs rebuilt the cell, so this is −3 lines
  and one fewer encoding of the number on the API.
- `get_new_liquid`'s three constructions are the two named states (`WATER_SOURCE`, and the
  fed-from-above `(8, falling)`) and one floored decrement. Behaviour identical: `saturating_sub`
  is still the 0, still "the cell drains to air".
- `world.rs`: `Fluid::own_height` (a second `/ 9`, with its own `1..=8` panic) and the
  `raw_falling.unwrap_or_else(panic)` closure are one `raw()` decode, and `raw()` is the only
  place that says a raw state needs an amount and `FALLING`. `Amount::own_height` is now the one
  height. `source: amount == 8 && !falling` is `sim.rs:582`'s rule, unchanged.

## 2. Rows that pin it

`cargo test --offline -p law --test jar` → **21/21 pass**, before and after (same names).
`--test replay` → **31 passed, 5 ignored** (the `rawAmount`/`rawFalling` JSON path through
`Fluid`). `--lib` → **100 passed**. Counts after; before, `--lib fluid` and `--test jar` were the
same names and the same verdicts on this tree.

| rows | what they pin |
|---|---|
| `world_sim.tsv` B_FLUID, 7 rows | the channel walk 8→7→6→5 and the amount tags; the only `falling` cell in the data is `water:0:8` (t = 20, 30, 35) |
| `world_sim.tsv` A_CASCADE (4 rows with `water:0:7`), D_FALL (10 rows) | the other 17 of the 21 rows carrying an explicit amount |
| `world_sim.tsv` B_FLUID `water:1:8` on obsidian + `stone` at t = 30 | water/lava contact and `spread_delay` on the real path |
| `jar_vehicles_and_wormholes` (`water_block(8)`, `water_block(1)`), `bucket_*`, `jar_world_items_vehicles` | `Fluid::surface_height`/`current` from raw snapshots |

`--lib fluid` → 3/3 pass, before and after.

**The filter in the brief matches nothing.** `cargo test --test jar -- --list` prints 21 test
names and none contains `fluid` or `cascade`; `--test jar fluid` therefore runs 0 tests and is
green by vacuity. The amount rows live in `jar_world_sim`, the boat rows in
`jar_vehicles_and_wormholes`. This is the same trap as the tag gap below: the pass was green
before it started.

**Not run:** `cargo test -p law` as one command. The worktree is shared with three other waves, so
it broke and recovered three times under me (`crate::BlockId` unresolved, `sim.rs` missing `set`,
`jar.rs` importing a `WorldMut` that had just moved). Each target was run on its own at a green
moment: `--lib` 100, `--test jar` 21, `--test replay` 31 / 5 ignored, all passing.

## 3. The in-file witnesses I added (the tag cannot see these)

`world_sim.tsv`'s tag is `format!("{name}:{}:{}", source, amount)` (`tests/jar.rs:4006`): it drops
`falling`, so `water:0:8` cannot tell a fed-from-above cell from a full non-falling one, and the
level-7 sideways override and lava's ×4 delay gate both read `falling`. Four asserts in
`fluid::tests` pin exactly those degrees of freedom, state in → state out:

- `get_new_liquid(.., fed_from_above = true, ..) == (8, falling, not source)` and its
  `legacy_level() == 8`;
- `side_amount(falling, Lava { fast: false }) == Some(flow(7))` — lava's `drop_off` 2 would give 6,
  so this is the `bipush 7` override;
- `spread_delay(flow(2), falling, 1) == 30` and `spread_delay(flow(2), flow(4), 0) == 30` — the
  ×4 is gated on neither cell falling and on a non-zero `next_int_4`; only the 120 case existed.

## 4. The rest of the fold — blocked on files I do not own

**(a) The decode belongs with the encode, in one edit.** `basis/cell.rs:511` decodes the level
inline (`amount: if l == 0 || l >= 8 { 8 } else { 8 - l }, falling: l >= 8, source: l == 0`) and
`Amount::legacy_level` encodes it. Land together:

```rust
    /// The one decode of a level: 0 is the source, `8..=15` falls, `1..=7` flows at `8 - level`.
    #[inline]
    pub const fn from_legacy(level: u8) -> Option<Self> {
        if level > 15 { return None; }
        Some(Self {
            amount: if level == 0 || level >= 8 { 8 } else { 8 - level },
            falling: level >= 8,
            source: level == 0,
        })
    }
```

with `cell.rs:511` → `let cell = FluidCell::from_legacy(l).expect("level in 0..=15");` (the same
one line; note today `l >= 16` decodes as falling, this returns `None`), and the name
`legacy_level` → `legacy` at `cell.rs:487` and `sim.rs:1476`. Cost: +4 here, −0 there; the value
is one decoder, not two. That is why it is not in this diff.

**(b) `Fluid` is the third encoding, 8 code lines of struct for one number.**

```rust
pub struct Fluid { pub kind: FluidKind, pub height: f32, pub flow: Vec3, pub raw: Option<Amount> }
```

22 accesses in nine files (measured by grep): `world.rs` (this fold: `raw()` and both panic arms
go, −5), `sim.rs:580-582` (3 → 1: `b.fluid.raw.unwrap_or(FluidCell::WATER_SOURCE)`),
`boat.rs:92-93,209,743-744,755-756,1144-1145`, `interact.rs:478` and `:544` (`== Some(8)` →
`== Some(Amount::WATER_SOURCE)`), `pattern.rs:383-389` (the digest's `255` for absent),
`codec.rs:304`, `pearl.rs:368-369`, `core.rs:1161`, `tests/replay.rs:235-236` (the JSON read
becomes one `from_legacy(8 - amount + 8*falling)`), `tests/jar.rs:1142-1143`. The win is not
lines: `raw_amount: Some(0)` and `raw_falling: None` become unrepresentable, so `own_height`'s
panic and `current`'s `FALLING` panic stop being possible states.

**(c) The decrement's two encodings of absence.** `side_amount` gates with `None`;
`get_new_liquid`'s third branch returns amount 0 and `sim.rs:1511` tests `new_liquid.amount == 0`.
One of the two should be the gate (`get_new_liquid -> Option<Amount>`, `sim.rs:1511-1514` reading
`None`), −1 line, one absence. Needs `sim.rs`.

**(d) 4 dead lines in fluid.rs.** `TargetCell::new_legacy_level` (`fluid.rs:364`) is read only to
build `SpreadWrite::ReplaceFluid { legacy_level }` (`fluid.rs:370`), whose payload **no one reads**
(`sim.rs:1491` matches `{ .. }`). The level crosses the spread-write boundary and is dropped. It is
also the only reader of `legacy_level` that no row can see — the encode is witnessed only through
the round trip. Deleting the field and the payload is fluid.rs 364/370/386-387 plus `sim.rs:1476`
and the two in-file `TargetCell` literals.

## 5. For another wave, not mine to change

- **The tag.** `tests/jar.rs:4006` should print `falling` too (`water:0:8:1`). It would move 3
  B_FLUID cells and needs the `.tsv` re-witnessed, so it is a witness-contract decision, not a
  code edit — but until it lands, every fluid fold here is green-blind on `falling`.
- **`FlowKind`'s three constants** (`slope_find_distance`, `drop_off`, `tick_delay`, 3 × 7 lines
  with the same two-arm match) are one parameter row: `params() -> Flow { slope_find, drop_off,
  tick_delay }` with `Lava { fast }` split into two rows. −2 lines keeping three one-line
  accessors, −5 moving the call sites in `sim.rs`. Not the amount, so not touched here.

## 6. Riskiest thing touched

`world.rs`'s raw decode. `surface_height` used to need only `raw_amount` and `current` needed both
fields plus `FALLING`, so a state with one `Some` and one `None` was readable by one caller and a
panic in the other. `raw()` now makes all three callers panic on it. Every producer writes the pair
together (`replay.rs:232-236` asserts the amount is 1..=8 and writes both, and the seven `Fluid`
literals in `boat.rs`/`interact.rs`/`pearl.rs`/`core.rs`/`tests/jar.rs` all set both), so the state
is not constructible — but that is the assumption the fold rests on, and it is unwitnessed.

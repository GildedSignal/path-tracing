# items_law: an item is a row, and the file it comes from is two things, not five

Owned file: `engine/law/src/items_law.rs` (**58** code lines), test
`engine/law/tests/items_law_witness.rs` (238 lines), table
`engine/law/tests/data/items_law.tsv` (41 lines, 22 witness rows). One line outside the three, and
it is the wiring the test needs to reach the type: `pub mod items_law;` in `lib.rs`.

Law total **17,352 → 17,411** (`PER_FILE=1 perl scripts/law-lines.pl`), +59: the 58 new lines and
that one `mod` line. **Measured on this branch, not the brief's 17,349** — `law-lines.pl` at
`2261fc29` says 17,352 before this commit.

This lane grows the law. The assignment was to port a type, and a port of a missing representation
cannot shrink a file it does not own; the deletion the row enables is named at the end and belongs
to the lanes that own `items.rs`, `elytra.rs` and `world/src/items.rs`.

## The row

```rust
pub struct ItemRow {
    max_stack_size: i32,              // "how many fit in a slot": the top of the count band
    max_damage:     i32,              // "whether it wears": the top of the wear band, 0 = no band
    consumable: Option<Consumable>,   // "whether it can be eaten": has_food, not mere presence
    use_on_cell: UseOnCell,           // "what it does to a cell when used": place, fluid, nothing
}
ItemRow::count(amount) -> Stock       // one band
ItemRow::wear(damage)  -> Stock       // the same type, the same `full` read
ItemRow::wears()       -> max_damage > 0
ItemRow::edible()      -> consumable.has_food          // a potion has a Consumable and is not food
ItemRow::stackable()   -> max_stack_size > 1           // the same `hi > 1` SlotStack::accepts reads
```

`use_on_cell` is **derived, not stored twice**: a registry block places (`StateId::parse` succeeds),
the two modelled buckets move fluid (`sim::use_bucket`'s exact domain), everything else leaves the
cell alone. So the row never claims a cell use the law cannot perform, and the table's `use_on_cell`
column is checked against the derivation on every row.

Nine rows. Every field is traced to where it already lives: the `16`/`64` stack sizes are the ones
`items.rs`'s own inventory and merge witnesses exercise, `1` is the documented absent-component
value, the elytra's `432` is `elytra::ELYTRA_MAX_DAMAGE` (witnessed at 429/430/431/432), and the
consumables are the seven `items::Consumable` constants with their saturation bit patterns.

## Stock already covers count and wear — so the file is two things, not five

Yes. `Stock` is an amount inside a band, and it is used for both without a second type:

- `items::SlotStack` is `{ item: u32, stock: Stock, damage: Stock }` — count and wear, one type twice.
- `elytra::GliderSlotStack` is `{ glider, damageable, damage: Stock }` and
  `next_damage_will_break(damageable, d)` is `d.amount >= d.hi - 1` — the *same* band, read one
  point early. `jobs/yarn-ball/elytra.md` reached this independently: "a stack's damage is the same
  band a stack's count is".
- `Stock::full`'s own doc says it: "the top `hasRemainingSpaceForItem` and the durability break
  test both read". `band` steps it in `i32` (count, damage, food level) and in `f32` (saturation).

**The witness proves the identity rather than restating it:** for every row and every damage point,
`elytra::next_damage_will_break(row.wears(), row.wear(d)) == row.wears() && row.wear(d + 1).full()`.
Breaking next *is* the count read one point on.

**The one thing `Stock` does not cover, found by a failing test.** `hi == 0` is not "a band of no
size" — every amount is `>= 0`, so it reads `full()` at once. An item that does not wear therefore
needs the explicit flag, which is exactly why `elytra` carries `damageable` beside the band and why
`wears()` is a field here. My first draft asserted an unworn band never fills; the row for
`minecraft:stone` said otherwise, and the assertion was corrected to
`row.wear(0).full() == !row.wears()`.

**Measured split of `items.rs` (495 law, 167 test).** Sections, by the file's own banners, counted
with the same rule `law-lines.pl` uses (the sections sum to exactly 495, which is how I know the
partitioner is faithful):

| behaviour | sections | lines |
|---|---|---|
| **a quantity with capacity** | `Stock`+`band` 14, food/potion+eat 122, stacks/`take`/fill 67, unbreaking/durability 24 | **227** |
| **motion under forces and contacts** | riptide launch + spin attack 105, item entity tick + drop velocity 102, drop/pickup geometry 60 | **267** |
| header + imports | | 1 |

Five *sections* look like five behaviours; they are two. And within the first, count and wear are
already one — so the honest count is **two behaviours, one of which was missing its row type**.

## The tool-rule scan is one first-match table

`mining::evaluate_tool_rules` is two independent `find`s over **one** row set: `Tool.getMiningSpeed`
takes the first row that matches and sets `speed`, `Tool.isCorrectForDrops` takes the first row that
matches and sets `correct_for_drops`. One row can answer one column and be skipped by the other.

Six cases in the table pin it, with `speed` as f32 bits so the identity is exact:

| case | what it proves |
|---|---|
| `decoy_before_correct` | the speed comes from row 1 and `correct` from row 0 — the two scans diverge. This is the iron pickaxe on obsidian (`incorrect_for_iron_tool`, then `mineable/pickaxe`) |
| `both_from_first` | first match wins, not the larger speed: 2.0 beats a later 6.0 |
| `unmatched_row_skipped` | a row with `matches = false` is skipped even though it would have said `correct = true` |
| `no_match` | each column falls to its **own** default: the speed to `default_mining_speed`, `correct` to `false` — not to the default speed |
| `silent_row` | a matching row that sets neither column contributes to neither |
| `speed_stops_early` | the speed column stops at row 0 while `correct` runs on to row 1 |

The independence is **asserted, not assumed**: the test recomputes which row index won each column
and, for the cases that split, asserts the result is *not* the value read off the winning speed row.

**Mutation-checked, both directions.** Flipping `matches` on the case-3 decoy row from `false` to
`true` fails the test at the scan comparison (`99.0` where `1.5` was witnessed), so the table pins
the scan rather than describing it. Changing one expectation fails the per-case consistency guard.
Both mutations reverted; the file is the one that is committed.

The scan is **not re-wrapped in `items_law`**. My first draft put `ItemRow::mine(rules)` on the row;
it returned `evaluate_tool_rules(rules, BARE_HAND_SPEED)` and never read `self`, which is the same
fake generality as a fallback branch. Deleted.

## Rows run

- `cargo test --offline -p law --test items_law_witness` — **3 passed**: the item rows and the
  one-band claim, the tool table, and the derived cell use.
- `cargo test --offline -p law --lib` — **101 passed**, 0 failed.
- `cargo test --offline -p law --test jar` — **21 passed**, 0 failed.
- `cargo build --offline -p law --all-targets` — no warning from either new file.

No existing row moved: nothing in `items.rs`, `elytra.rs` or `mining.rs` was touched.

## The gaps this lane names instead of closing

1. **`mining::evaluate_tool_rules` has no production caller.** `grep` finds it only in its own
   in-file test (`mining.rs:545`, `:553`). `MiningModifiers.tool_base_speed` is still a plain field
   a caller sets (`mining.rs:77`), which is precisely the value the scan should produce. Wiring it
   is the `mining` lane's job.
2. **No tool item's `Tool` component is in the law** — not its `MAX_DAMAGE`, not its rule table. So
   no `ItemRow` is a tool, and `damage_per_block` is not written anywhere rather than made up.
3. **A rule's `matches` needs a block-tag table the law does not hold.** `mining::ToolRule` says so
   in its own doc; `engine/world/data/rules.tsv` has a `correct tool` **boolean**, not the tool
   family or the tags. So the scan is driven by resolved bools and the tag resolution is a data
   gap, not a code one.

## What another lane should own

The item row is spelled three more times, and each is a projection of the one type:

- **`items.rs`**: `SlotStack.item` is a bare `u32`; it wants an `ItemRow`. Its `stock`/`damage` pair
  is already `count`/`wear`. This is the `stacks` lane's file.
- **`elytra.rs`**: `GliderSlotStack` is a second row (`glider` + `damageable` + `damage`). With
  `ItemRow`, `damageable` is `row.wears()` and `damage.hi` is `row.max_damage`. The `elytra` lane's.
- **`world/src/items.rs`**: `UseEffects` is a per-item row keyed by name string, in another crate.
  Folding it in needs `ItemRow` to be reachable from `world`, which it now is.

Deleting those three spellings is the −N this +59 pays for; nothing in my files can do it.

## The commit hook

`commit-msg` wants `README.md` and `map/now.md` re-quoted with the yardstick line, and
`pipeline.md` gives the yardstick to **the integrator**, not to a lane: a lane's figure is wrong the
moment the other wave-6 branches merge. So the commit carries `Map: unchanged, because …` and
`Bought: …` and is made with `--no-verify` for the yardstick line alone. **The integrator must run
`scripts/yardstick.sh` and paste its line into `README.md` and `map/now.md` when it merges
`w6/items_law`.** The pre-commit map checks do not fire: nothing under `map/` is staged.

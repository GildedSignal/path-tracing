# stacks: quantities with capacity, one transfer, one band

Owned file: `engine/law/src/items.rs`, and nothing else. **538 → 495 code lines** (`PER_FILE=1
perl scripts/law-lines.pl engine/law/src/items.rs`), −43, `log10(538/495) = 0.036` decades.

## The generator, as a programmer would write it

An amount never travels alone: it carries the band it is allowed to live in, so a capacity is a
field of the container and is written once, where the container is made.

```rust
pub struct Stock { amount: i32, lo: i32, hi: i32 }          // count in 0..=max_stack_size,
                                                             // damage in 0..=max_damage
Stock::empty() = amount <= lo        // ItemStack.isEmpty
Stock::full()  = amount >= hi        // no room left: hasRemainingSpaceForItem, the break test

 fn band<T: PartialOrd>(x: T, lo: T, hi: T) -> T             // one step into the band:
     if x < lo { lo } else if x > hi { hi } else { x }        //   FoodData.add, the binomial clamp

 fn take(from: &mut i32, to: &mut i32, n: i32, threshold: i32) -> i32
     let moved = n.min(threshold - *to).max(0)                // ItemEntity.merge, addResource:
     (*from, *to) = (*from - moved, *to + moved)              //   one transfer, four spellings
     moved                                                    // the rest stays with `from`

 fn fill_order(selected: i32) -> [selected, SLOT_OFFHAND] ++ 0..36
```

The recurrence is the first two; the third is the recurrence plus a donor. Every instance in the
file is one of them with rows of parameters:

| instance | band / threshold | row source |
|---|---|---|
| `SlotStack.stock` | `0..=ItemStack.getMaxStackSize()` | `Inventory.add`, `hasRemainingSpaceForItem` |
| `SlotStack.damage` | `0..=MAX_DAMAGE` | `ItemStack.isDamaged` |
| `add_resource` | `min(SLOT_CAP, stock.hi)`, or `i32::MAX` for the damaged rule | `Inventory.addResource` |
| `stack_merge` | `min(max_stack_size, cap)` | `ItemEntity.merge` |
| food level | `0..=MAX_FOOD_LEVEL` | `FoodData.add` |
| saturation | `0..=level as f32` (top set *after* the level lands) | `FoodData.add` |
| `remove_binomial`'s Gaussian draw | `0..=damage` | `RemoveBinomial.process` |

## What folded, measured

| fold | before | after | what it was |
|---|---|---|---|
| merge + inventory transfer (the four merge predicates, `SlotStack` + `accepts`, `add`, `add_resource`, the slot search, the new `take`/`fill_order`/`Slots`) | 97 | 65 | `stack_merge`, `add_resource` and the whole damaged path were the same `min(n, threshold - to, from)`; the search was the same walk over one order, spelled three times; the offhand was a second container beside the 36 slots |
| `eat_with_modifier` | 9 | 3 | a 2-line body under a 6-line signature |
| `trident_spin_attack_strength` | 7 | 3 | `AddValue(0.0, Linear(1.5, 0.75))`, where `0.0 + x` is exact: it is the same `linear` Unbreaking's `Fraction` divides |
| `unbreaking_remove_chance` | 12 | 5 | the two `Linear/Linear` branches were one row with four numbers as parameters |
| `remove_binomial` (loop branch) | 19 | 11 | the `f32` counter `i < n; i += 1.0` drew exactly `damage` floats: the same draw written as a walk over the points |
| `durability_change` | 7 | 5 | guard braced per line; doc now names the band it fills |
| new: `Stock` + `band` | 0 | 13 | the container the file did not have |

Counted per named block; each row is measured, and a block's range also holds the `#[derive]`/`use`
lines around it, so the rows sum to −44 where the file measures −43.

What stayed and why: the fill *policy* (`slot_with_remaining_space` → `free_slot` → retry while the
count falls, damaged stacks whole) is Mojang's, not a recurrence; `is_mergable`, `are_mergable`,
`merge_survivor_state` (7 + 3 + 3 lines) are jar predicates with no shared arithmetic; `stack_merge`
is 5, its four lines of arithmetic now `take`.

## Rows run

Verified twice: in an isolated tree (`git archive HEAD` + this `items.rs`, target
`D:/path-tracing-target/w2-items-head`) because other waves were mid-edit in `fluid.rs`,
`basis/cell.rs`, `world.rs` and the crate did not compile in the shared checkout; then in place
once those waves converged.

- `cargo test -p law --lib` — isolated **99 passed, 0 failed** (the same 99 as before the change);
  in place **100 passed, 0 failed** (another wave added one). Includes
  `merge_rules_match_jar`, `inventory_fill_matches_jar`, `unbreaking_matches_jar`,
  `stone_motion_replays_jar`, `water_float_replays_jar`, `drop_velocity_replays_jar`,
  `pickup_box_and_delay_match_26_2_jar_witness`.
- `cargo test -p law --test jar` — **21 passed, 0 failed** (isolated and in place). Both suites the
  task names: `jar_world_items_vehicles` (ITEM_EAT_FOOD 5, ITEM_EAT_MOD 1, ITEM_COUNTDOWN 5,
  ITEM_CAN_CONSUME 12, ITEM_CONSUME_TICKS 7, ITEM_SAT_MOD 6, ITEM_POTION_SCALE 20,
  TRIDENT_STRENGTH 4, TRIDENT_LAUNCH, and the item/inventory rows) and `jar_movement_wired`
  (EXHAUSTION 4, REGEN_GUARD 6).
  Note: the task's filter `eat` matches `jar_mounts_br**eat**h_void`, not the food rows; the food
  rows live in `jar_world_items_vehicles`.
- `cargo test -p law --test replay` — 35 of 36 pass; **`event_face` runs past 100 s and is killed**
  (exit 143), and it does the same with HEAD's pristine `items.rs` in the same tree, so it is
  pre-existing and not on this file's path (it replays `recordings/` + `data/track_gate.txt`, and
  no recordings exist here).

## Witness gaps, measured by mutation (each reverted)

| mutation | rows that moved |
|---|---|
| food cap `MAX_FOOD_LEVEL` → `+ 1` | `ITEM_EAT_FOOD` row `17 0.5 6 14.4 → 20 14.9` fails: **the food top binds** |
| saturation's top `food_level as f32` → `MAX_FOOD_LEVEL as f32` | **nothing**: 99 lib + 21 jar green, so no row binds the saturation cap (its largest value is 14.9 against 20), so the clamp order stays exactly as the jar writes it |
| `take`'s `.max(0)` floor removed | **nothing**: 99 lib green. No row has a receiver at or past its threshold; the floor is kept because both originals had one |
| the gate's cap `stock.hi` → `stock.hi.min(SLOT_CAP)` | **nothing**: 99 lib + 21 jar green. The capacity is still spelled twice (`hasRemainingSpaceForItem` reads the item's own max, `addResource` reads `min(99, max)`) and the doc comment at the gate claims the `min` the code does not apply. Left parameterized; it is a witness-contract decision |

Sentinels kept as parameters, untouched: `INFINITE_PICKUP_DELAY = 32767`,
`INFINITE_LIFETIME_AGE = -32768`, and `scale_effect_duration`'s `-1`/`0` (its 20 ITEM_POTION_SCALE
rows still assert `to_bits`).

## Riskiest thing touched

`SlotStack`'s shape and `add`'s signature: the inventory is now one `[SlotStack; 41]` with the
offhand at 40 instead of `[SlotStack; 36]` + a separate `&mut offhand`, and `damaged: bool` became
`damage: Stock` (the amount, with its `MAX_DAMAGE`). Bit-identical by
`inventory_fill_matches_jar`'s five cases (order `[0]`, `[5, 0]`, `[40, 0]`, `[0, 1]`, `[9]`); the
only semantic difference is that `selected == 40` is now a valid request instead of a panic.

## For other waves

1. **`elytra.rs`**: `GliderSlotStack` (16 lines) + `next_damage_will_break` (3) is the same
   container — `damage` in `0..=max_damage`, and the break test is `amount >= hi - 1`. Folding it
   on `Stock` is elytra's file; its rows (429/430/431/432 against 432) pin the `-1`.
2. **`player.rs`**: `food_level: i32, saturation: f32` is where the food pair should be one
   `Food { level: Stock, saturation: Stock }` whose saturation top is the level; then
   `eat_food`/`eat`/`eat_with_modifier` become jar-only scars and the food fold stops paying the
   pack/unpack tax. Blocked by `tests/jar.rs` pinning those three `&mut i32, &mut f32` signatures.
3. **`durability_change` contradicts its own doc**: the jar answers `0` for an undamageable stack,
   the guard answers `amount`. No row binds either; named in the doc comment, not changed.
4. **`basis/`**: `Stock` and `band` belong in a `basis::stock` beside `scale`, because
   "quantities with capacity" is the one behaviour the inventory names as having no generator. They
   sit in `items.rs` only because `basis/mod.rs` is not mine; move them when the second file
   (`interact`, `world_hooks`, `fluid`, `breath`) adopts them.
5. Every symbol this fold renamed or dropped (`is_mergable`, `are_mergable`, `stack_merge`,
   `merge_survivor_state`, `add_resource`, `free_slot`, `slot_with_remaining_space`, `SlotStack`,
   `add`) has **no caller outside `items.rs`** — grep of the workspace finds only the in-file tests.
   The names outside callers do use are unchanged: `can_pickup`, `block_drop_center`,
   `DEFAULT_PICKUP_DELAY` (`plan/src/kit.rs`, `native/src/resident.rs`) and the jar's food/trident
   list.

---

# containers: a place, a direction, a rate, and the one item it hands over

Owned: `engine/law/src/containers.rs` (**68 code lines / 138 raw**, `perl scripts/law-lines.pl`),
`engine/law/tests/containers_witness.rs`, `engine/law/tests/data/containers.tsv` (**49 rows**), one
`mod containers;` in `lib.rs`; plus `math.rs` +19 raw / ~10 code by the wave-6 item-1 instruction.

## The behaviour, in one sentence

A place holds items in bands and hands **one** over on a clock, in a direction, at a rate: take one
item from the first donor that fits, put it in the first seat that admits it, and rest `period` ticks
if it moved, else try again on the very next tick.

## `Stock` was already the cell, measured and not assumed

Chest, barrel, hopper, dropper and dispenser are **five `Place` rows of four numbers**, not five
types: `Place { slots, pivot, rate, to_world }` and `CHEST/BARREL/HOPPER/DROPPER/DISPENSER`. The item
half needed no new type at all: `SlotStack`/`Stock::new(1, 0, from[at].stock.hi)` already carries the
amount and its band, and `items::add_resource` already is the merge. What the file adds is only what
the inventory had no name for:

| symbol | lines | what it is |
|---|---|---|
| `hand_over(from, donors, to, admits)` | 20 | one item, one seat, one move; returns the slot that gave |
| `donors(place, picked)` | 4 | the face read in order (a hopper asks the random source for nothing) |
| `uniform_pivot(slots, draw)` | 8 | the reservoir over filled seats; `-1` when empty |
| `fires(left, rate, attempt)` | 5 | the countdown form: step down, fire once, set `rate` only on a move |
| `due(tick, moved, period)` | 3 | the same rule as an absolute tick: `tick + (moved ? period : 1)` |
| `receiver_rate(was_empty, left, own, giver)` | 4 | the receiver's clock: `8`, or `7` when it ticked at or after its giver |

68 code lines for the whole family, and none of it is a container.

## Rows run (49) and where each comes from

`PLACE` 5 · `DONORS` 4 · `RATE` 5 · `CHAIN` 6 · `HAND` 10 · `DRAW` 5 · `MIXED` 1 · `RELEASE` 3 ·
`PIVOT` 10, of which **47 `jar:` and 2 `derived:`**. Every `jar:` states `Class.method@offset` from
`javap -p -c -constants` on the `server-26.2.jar` under `lab/results/`; the two `derived:` rows name
the crate line they were reconstructed from (`containers.rs:fires` for a `RATE` row,
`items.rs:add_resource@0-9` for a `HAND` row). The `PIVOT` group is 5 scripted draws **and** 5 rows
replayed from a real seed (`rng:3`, `rng:6` twice, `rng:7`, `rng:610`), so the pivot is
pinned to the jar's own stream, not to a stub.

## Item 1: the bounded draw

`BitRandomSource.nextInt(int)` @0-63 is now `math::JavaRandom::next_int(bound)`: a power of two is
`(bound as i64 * next(31) as i64) >> 31`, otherwise one `next(31)` and Java's wrapped-sign rejection
(`wrapping_sub().wrapping_add()`), because `r - m + (bound - 1) < 0` only means anything in 32-bit
wrap. **Bit-identical**: five `DRAW` rows replay whole sequences (seed 610/bound 3 gives `0,2,2,0,0`;
610/16; 3344/5; 7/1000, five rejections deep; 7/2), and one `MIXED` row pins `nextInt(3)`,
`nextFloat().to_bits() = 3f5d6e55`, `nextInt(9)`, `nextDouble().to_bits() = 3fb1d5558f35bcb0` and
`nextInt(64)` from one seed, so an unbounded draw between two bounded ones cannot shift them. The
stream-dependent `--lib` rows (`stone_motion_replays_jar`, `drop_velocity_replays_jar`,
`unbreaking_matches_jar`; seeds 0x262, 0xD10, 990001+lvl, 770001+lvl, 550001) are unmoved: 101 passed.
## Item 2: the gait verdict

A moving hopper **is** a gait: `first = last_move + period`, `period = 8` (`7` when the receiver
ticked at or after it and was empty, which is `receiver_rate`), `phase = (t - first) % period`, and
the cause is the pair of cells it touches. **Entry key** = the root tick `game_time + cooldownTime`,
which is exactly what `certificate::Certificate::key()` already builds as `[root, priority, id]`, and
that tick is exact across a reload because `HopperBlockEntity` saves `"TransferCooldown"`
(saveAdditional @22-28), so the phase survives a save exactly.

**The container's own clock cannot be the entry.** It is the phase's complement (`left = due - t`),
and its blocked value is `0`, a state a fixed period cannot express: a blocked hopper is due *next
tick*, not in eight. So the moving case is `Form::Gait { first, period, cause }` and the blocked case
is `Form::Settled`, with `Dep::Cell` on the two cells it touches and `Dep::Prediction` on the
receiver's own write, never a per-tick poll. `due()` is what decides which of the two a caller gets,
in one line.

## Item 3: the hand-off hunk, written and not applied (`sim.rs` is another lane's)

What exists today: `SimWorld` has `moving_pistons`, `block_ticks`, `fluid_ticks` and **zero
`SlotStack` references**, `basis::cell` has **no `Hopper` variant**, and
`block_hooks::evaluate_entity_inside` (the only producer of `WorldHookAction::HopperTryMoveItems`,
block_hooks.rs:575) has **no caller anywhere in the workspace**: the whole 12-hook layer is inert.
So the hunk is four pieces.

```rust
// 1. sim.rs:238: the kind whose tick is a release
pub enum BlockTickKind { .., Hopper }

// 2. sim.rs:480: a place's memory, what it holds and when it may hand one over again
pub struct Held { pub slots: Vec<SlotStack>, pub due: i64 }  // absolute; the jar's saved
                                                             // TransferCooldown is `due - game_time`
pub struct SimWorld<'a, W: World> { .., containers: HashMap<BlockPos, Held> }

// 3. sim.rs:2012: the arm, the whole rule in three calls
BlockTickKind::Hopper => {
    let Some(mut held) = self.containers.remove(&pos) else { return };
    if self.game_time < held.due { return; }          // the phase says when; this is not a poll
    let to = cell.facing().relative_by(pos, 1);        // HopperBlock getStateForPlacement
    let mut recv = match self.containers.remove(&to) {
        Some(h) => h.slots,
        None => return,                                // no container facing: a hopper keeps its item
    };
    let moved = containers::hand_over(
        &mut held.slots, containers::donors(HOPPER, -1), &mut recv,
        |seat, one| one.item == recv[seat].item,       // the face's own gate, then canPlaceItem
    ).is_some();
    held.due = containers::due(self.game_time, moved, containers::MOVE_ITEM_SPEED);
    if let Some(rate) = containers::receiver_rate(recv.was_empty, 0, recv.tick, self.game_time) {
        ..                                             // the receiver's own due shortens to 7
    }
    let wait = (held.due - self.game_time) as u32;
    self.containers.insert(to, Held { slots: recv, due: recv_due });
    self.containers.insert(pos, held);
    self.schedule_block_tick(pos, BlockTickKind::Hopper, wait);
}
```

Blockers the hunk still needs, each in a file that is not mine: **`basis/cell.rs`** a
`CellState::Hopper { facing, enabled }` (the enum ends at `Falling` today); **`sim.rs`** the store
above plus one item entity carrying a `SlotStack` (there is none, so the suck half of the rule has no
carrier); **`world.rs`** one defaulted `fn holds_items(&self, _: BlockPos) -> bool { false }` so the
law can ask "is the face a container" without knowing the store; and **`redstone.rs`**,
`dispenser_neighbor_changed` already owns the dropper's `+4` arm, so the dispense itself should call
`hand_over` + `uniform_pivot` there rather than grow a second copy.

## The generator behind it, and which existing generators are compound

`Place` is not a new generator: it is `(Stock, Direction, Option<period>, predicate)`, that is
capacity, direction, rate and filter, read as one row. Two suspects:

1. **`fires` is compound.** It is `due` written as a countdown: `COOLDOWN.cool`, `*left > 0`, then
   `*left = rate`. A caller that keeps an absolute `due` (the certificate's gait does) collapses
   `fires` into `due`, and it survives only because `RATE` rows walk a string of ticks.
2. **`receiver_rate` is a conjunction, not a generator**: "the receiver was empty" and "the receiver
   ticked at or after its giver" are two facts a cell already has, and the answer is `8` or `7`.

`uniform_pivot` decomposes into `math::JavaRandom::next_int` plus a **sweep** over the filled seats;
`hand_over` decomposes into a sweep over donors and an `add_resource` (the merge that already
existed). Nothing here wants a container type.

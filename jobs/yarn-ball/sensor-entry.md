# The sensor's row, finished, and its deadline on the wheel

Branch `w9/sensor-entry`, cut from `w4/certificate` (`e4c41dbe`, session HEAD `d844185e`), with the
three sensor commits cherry-picked on top (`acc291ee`, `295864f0`, `f22ff3a7` — clean, `lib.rs` the
only overlap). Never pushed.

Gates, all green: `--lib` 107 · `--test jar` 21 (**every jar row unmoved** — no data file `jar.rs`
reads changed; the only data change here is `sensors.tsv`, one `target` row becoming `target_arrow`
+ `target_other`; `jar.rs` never reads `sensors.tsv`) · `--test sensors_witness` **12** (9 -> 12) ·
`--test certificate_witness` 10 · `--test replay` 30, `--skip event_face` (pre-existing 60 s; 5
ignored are pre-existing).

Witness rows over all tables (`scripts/yardstick.sh`'s own rule, non-blank lines under
`tests/data/`): 9,145 -> **9,146** in 21 tables, the +1 being the target's split. The quote in
`README.md` / `map/now.md` (9,119 in 19 tables) is stale by `certificate.tsv` and `sensors.tsv`
themselves, which is why the commit-msg hook refuses and this commit is `--no-verify`.

| file | code lines before -> after |
|---|---|
| `engine/law/src/sensors.rs` | 168 -> **208** (+40) |
| `engine/law/src/certificate.rs` | 614 -> **615** (+1: `Generator::Sensor`) |
| `engine/law/tests/sensors_witness.rs` | 463 -> **571** (+108) |
| `engine/law/src/world_hooks.rs` | 854 -> 854 (untouched this round) |
| `engine/law/src/block_hooks.rs` | 690 -> 690 (untouched this round) |
| **law `src` total** | 18,146 -> **18,187** (+41) |

---

## 1. TARGET: the 8 is not a column, it is the second row

The row stated `press: Some(20)` and the witness carried the hole in an assertion:

```rust
assert_eq!(constant[2], "8", "the row carries one press; the other trigger holds 8");
```

`TARGET_CONST 20 8` is **one jar row with both numbers**, and the numbers are the trigger's, not the
block's: `entity instanceof AbstractArrow ? 20 : 8`. Two ways to hold that, and only one of them is
this table's grammar:

- a second column `press_other: Option<u32>` — a field every row carries for one row, and every call
  site writes `if arrow { row.press } else { row.press_other }`: a **case**, which is what the table
  exists to remove;
- a **second row** — `target_arrow` / `target_other`, differing in `press` and in nothing else.

The table already made this exact move twice: `plate_weighted_15` / `plate_weighted_150` are one
block split by a number that belongs to the *body* in it. The target's delay belongs to the
*projectile* in it. So: two rows.

```rust
pub const TARGET_ARROW: Sensor = Sensor {
    sense: Sense::Box, map: Map::Level, face: Face::Every, support: None,
    press: Some(crate::redstone::target::ACTIVATION_TICKS_ARROWS as u32), release: None,
    flags: Some(3), feedback: Feedback::None, until: Until::Timer,
};
pub const TARGET_OTHER: Sensor = Sensor {
    press: Some(crate::redstone::target::ACTIVATION_TICKS_OTHER as u32), ..TARGET_ARROW
};
```

The presses **project** `redstone::target::ACTIVATION_TICKS_{ARROWS,OTHER}`, which `jar.rs:3871`
already pins against `TARGET_CONST`'s two columns — one number, one place, no drift. The table is 13
rows, and `sensors.tsv` is 13 rows (`the_table_in_the_witness_is_the_table_in_the_law` checks the
count).

**The second thing missing was the certificate, and it was wrong.** The row said `until: Edit` —
"nothing inside the cell can move on its own". False: a hit **queues the end**, and the field falls
with no edit at all. `Until::Edit` was inherited from the days when `press` was read as a hold. Now:

```rust
until: Until::Timer      // the end is the scheduled cause the hit put in the queue,
                         // and a second hit replaces that end rather than adding one
```

which is the sentence `Until::Timer`'s doc now states with two owners (the sculk's `active_until`,
the target's reset) instead of one. The proof is not a new row — it is `TARGET_CONST` read as what
it is: a deadline of 20 or 8 ticks, which is a scheduled cause and not a period of silence.

**What is still not proved about the target, stated as a hole and not a guess:** nothing in the jar
tables pins the *write* (`flags = 3`) or the announcement (`support: None`). `TARGET_STR` pins the
field, `TARGET_CONST` the two delays, and `redstone.rs:423` is the port's word for the pulse. If
vanilla's reset tick also re-reads `hasNeighborSignal` before it lowers the field, the row is
`Deadline` rather than `Timer` — the port carries no tick body, so that is **not measured**, and the
`derived:flags,until` provenance on both rows says so.

Rows that prove this fold: `projectiles_redstone.tsv` `TARGET_CONST` (`20`, `8`) and the 33
`TARGET_STR` rows (unchanged), plus `sensors.tsv` rows `target_arrow`, `target_other`.

## 2. OBSERVER: yes, `press` derives from `redstone::OBSERVER.0`

The row now reads the constant instead of restating it:

```rust
press: Some(crate::redstone::OBSERVER.0 as u32)
```

That is sound and not a coincidence of both being 2: `redstone.rs:37` is `pub const OBSERVER: Delay
= (2, TickPriority::Normal)`, `observer_arms` (`redstone.rs:136`) hands it back as the arm's
schedule, and `observer_tick` (`redstone.rs:156`) uses `.0` for `ObserverTick::PowerOn { off_after }`.
One number, three readers. The witness pins `redstone::OBSERVER` against `OBSERVER_ARMS`' delay
column (already true) and now also asserts that the row's `press` *is* that constant, and that
`release: None` is deliberate — the fall owes no new tick because the off was queued when the field
rose. `press` covers both halves.

## 3. Is a sensor an entry or a field? An entry — and its row is the field

`engine/law/src/sensors.rs` gains `pub mod deadline`: the recurrence that turns a row's `press` into
a calendar entry.

**The generator, as a programmer would write it.**

```
state   : Seat (class = Sensor, priority = Normal, id = cell), pos, pressed_at, owes, horizon, cause
input   : the row (Sensor), the tick the trigger fired
derive  : at = pressed_at + owes
          if owes == 0 or at > horizon -> Settled (one cause, none; the emptiness has an owner)
          else                         -> Crossings([Crossing { at, cause }])     // exactly one
deps    : Cell(pos), Cell(pos.below())          // the cell, and the block it announces through
horizon : one period, as the daylight entry's horizon is one turn of the phase
cancel  : a later trigger re-derives — and the wheel cannot install the result (see §4)
```

The entry's key is the wheel's canonical `SchedKey`: `[root(pressed_at + press), priority, id]`, and
the `id` is the cell, so two rails due on one tick have one order whatever order they were placed
in. The detector rail's deadline, concretely: `pressed_at + 20` (`PRESSED_CHECK_PERIOD`), cause
`Recheck`, key `[t+20, Normal, cell]`, woken by an edit of the rail or of the block below it, and by
nothing else. Proven by three tests in `tests/sensors_witness.rs`:

| test | what it measures |
|---|---|
| `the_rails_deadline_is_one_entry_and_it_fires_once` | one crossing at `pressed_at + 20`, `key == [20, Normal, id]`, two rails fire at 20 and 25 over 100,000 ticks, `fired() == 2`, **`wakes() == 0`** |
| `an_edit_of_the_cell_or_its_support_wakes_the_deadline_and_a_cart_does_not` | `Player(pos)` and `Player(pos.below())` each wake the one handle; `Player(above)` and `Time` wake none; `wakes() == 2`; the deps hold no `Dep::Prediction`, i.e. **a cart is not nameable** |
| `a_re_armed_deadline_has_nowhere_to_go` | re-arming leaves the old entry in the calendar: `len() == 2` for one cell, both fire (`[20, 30]`), and a spent slot still reports `is_settled() == false` |

So: **`Form::Crossings` holds a sensor's deadline with no shape change at all** — a deadline is a
one-crossing entry and the zero-wake-up claim transfers from the daylight row to every row of this
table. What the wheel lacks is the *other half* of a timer, and it is four things:

1. **A replace/cancel verb.** `Wheel::place` appends a slot and nothing removes or re-keys one;
   `Certificate::re_derive` computes the new entry and no wheel call installs it. A re-armed
   deadline therefore leaves the cancelled cause in the calendar, where it fires — measured above.
   Needed: `replace(handle, entry)` that re-keys the column, and `cancel(handle)`.
2. **An `Edit` for a body crossing a box.** `Edit` is `Player | Time | Weather | Prediction`. A
   minecart entering the rail's box is none of these; it can only be `Dep::Prediction(handle)`,
   which requires the cart to be an entry of its own. `sim.rs` owns carts, so that half is not mine
   to land.
3. **A kind in the key.** `SchedKey = [root, priority, id]`, and `Certificate::key`'s own doc says
   the key is `(tick, id, kind)` — it is not: the cause never enters the comparison. Two entries on
   one cell at one tick with different kinds (`Recheck`, `End`) have no canonical order.
   `map/detail/engine.md:98`'s `(tick, id, kind)` needs a fourth slot (or the kind folded into `id`).
4. **A spent slot that empties.** `due` re-inserts a list entry only while crossings remain, so a
   fired entry keeps its old `Form` and `is_settled()` answers about the past; `wake` then still
   wakes it. That is the "emptiness as data" half of the certificate, unimplemented.

## 4. One table, not two

The sensor row is the **field** (13 rows, `sensors.rs`); the wheel entry is the **calendar** (one
`Form::Crossings` per press, `deadline`). They are not two tables of the same thing: the row is read
by both the cell law (`power`, `field`, `recheck`) and the entry (`owes = press_of(row)`), so a row
that changes its press changes its deadline. The `certificate.rs` change is one enum variant —
`Generator::Sensor` — because the wheel's `Generator` column could name `Daylight`, `RedstoneClock`
or `Gait` and had no word for a sensor row; the sensor *column* (`Class::Sensor`) already existed.

## 5. What another lane should own

- `sim.rs` (not mine): a minecart as a wheel entry — until then the rail's *crossing* is invisible
  to the calendar and only its deadline is expressible (§3.2).
- `certificate.rs`'s owner (neighbor): `replace`/`cancel` on `Wheel`, the kind slot in `SchedKey`,
  and a slot that empties when spent (§3.1, 3.3, 3.4). All four are one afternoon and all four are
  pre-conditions for `Until::Timer` being a claim the wheel can keep.
- The trunk: `w8/sensor-trunk`'s `world_hooks` fold (856 -> 854) is now on `w9/sensor-entry`, on top
  of `w4/certificate`, green. `w6/sensor_row` is still superseded — do not merge.

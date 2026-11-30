# names: behaviour selected by a named thing, in `engine/law/src`

Owner's criterion: *"we'll know we're right when we have good tables and we stop thinking in
boat or horse."* Inclusive: a `match Kind`, a `CellState` arm that exists because a block
class has a name, an `if is_boat`/`name() ==` shape, or a per-class constant table written as
code. Excluded by ownership: `map/`, `scripts/`, `sim.rs`, `basis/cell.rs`, `tests/jar.rs`.
Branch `w8/names`, based on session HEAD `d844185e`. Every conversion here keeps every
witness row bit-identical, and `row()` is the only name-to-number site in each family.

## 1. Inventory, ranked by how much behaviour hangs off the name

| # | site | named thing | behaviour mass | state |
|---|------|-------------|----------------|-------|
| 1 | `entity_contact.rs:37-58` + `:179, :220, :231, :252, :650` | `ContactKind` (6 variants) | 4 public predicates + the crowd-pass filter: `isPushable`, `push(Entity)` (4-way), `canBeCollidedWith` (4-way), `boat_push_gate`'s "is the pusher a boat", and which entities enter `pushEntities` at all. ~20 arms, each a different jar override list. | **converted → `CONTACT_ROWS`** |
| 2 | `minecart.rs:14-68, :190-207, :336-356` | `RailShape` (10 shapes) | the `EXITS` map, `isSlope`, the slope gravity (which axis, which sign, +1 on y) and the powered wall push (which axis, which sign, or give up). 20 arms over 4 consumers. | **converted → `RAIL_ROWS`** |
| 3 | `boat.rs:79-85, :517-543, :621` | `BoatStatus` (5 statuses) | `floatBoat`'s three numbers (`d1` gravity override, `d3` buoyancy spring, `f` drag/ground-friction) and the submerged flag behind the out-of-control count. 13 arms. | **converted → `STATUS_ROWS`** |
| 4 | `world_hooks.rs:634-660, :778-790, :892-1030` (pre-edit) | `CellState` (17 variants), the sensor/tripwire half | which class is a trigger, what `Use` does to it, which bodies its recheck reads, and — on a tripwire line — whether a cell ends the walk or takes the hook's `attached` write. 11 arms over 7 walkers, and it is the settle cascade's own entry point. | **converted → `TRIGGER_ROWS`, `LINE_ROWS`** |
| 5 | `world_hooks.rs:197, :265, :184-185`; `portal.rs:399` | `cell.block().name()` compares and `BlockId::of("…")` | the bucket's pickup/place class and the portal's inside cell chosen by a literal block name. `BlockId::of` `format!`s its key and hashes it, so each call allocates. | **converted → `kind()` facts + one `OnceLock` row per class** |

Not counted: `mounts.rs` (`BASES` + `MountState::of(kind)` is the exemplar this list aims at),
`piston.rs` (grew a `Set`/`Refusal` shape under another lane), `sim.rs`, `basis/cell.rs`
(`CellState`/`StateId::kind()` are the enum and its one parse site, not a dispatch),
`tests/jar.rs`, and the `BlockId::of` call sites that are test fixtures
(`place.rs:740,742,881,883`, `portal.rs:567,579`, `interact.rs:611`).

## 2. The five conversions

Each is a **value table read by the consumers**, keyed by the enum's own ordinal or a one-line
`row()`; no consumer matches a name. Arithmetic, operand order and guards are untouched, so
every witness row is bit-identical.

### `entity_contact.rs` — `ContactRow` (6 rows)

Columns: `living_gate` (does `isPushable` also require `alive && !spectator && !on_climbable`),
`crowd` (enters `LivingEntity.pushEntities`), `push` (`Never` bare return / `BoatYGate` /
`UnlessSleeping` / `Always`), `solid` (`Never` / `Always` / `WhileAlive` / `WhileGrown`).
`HappyGhast`'s `baby` stays payload (`is_baby`): the row says *grown or not*, not *which ghast*.
`boat_push_gate` asks `push == BoatYGate` of the **pusher's** row, so a second boat-like class
pushes like a boat by adding a row.

### `minecart.rs` — `RailRow` (10 rows)

Columns: `a`, `b` (the `EXITS` pair, each carrying the `.below()` step of a slope side), `rise`
(`isSlope()` and the `+1` on the exit y), `fall` (unit horizontal of the slope gravity; `[0,0]`
touches no axis, so a flat shape keeps its signed zeros), `wall` (unit axis of the straight run
the powered wall push reads; zero = the old `_ => return`), `name` (the `shape` property,
absorbing the parallel `NAMES` array).

### `boat.rs` — `StatusRow` (5 rows)

Columns: `gravity` (`Option<f64>`; only `UnderFlowingWater` sets `-7.0e-4`, which in vanilla
overrides even `no_gravity`), `spring` (`None` / `Level` = `(waterLevel - y)/bbHeight` /
`Fixed(0.01)`), `drag` (`Constant(f)` / `Ground` = the world friction, halved after being read
while a player steers), `submerged` (the gate on `out_of_control_ticks`).

### `world_hooks.rs` — `TriggerRow` (2 rows) and `LineRow` (3 rows)

`CellState::trigger()` is the only place a cell name becomes a sensor; it returns `Trigger`,
the payload (`Plate(..)`/`Button(..)`). `TriggerRow` columns: **`hand_press`** — does `Use`
press it by hand (`ButtonBlock.use`) or answer nothing; **`reads`** (`Bodies` / `Arrows`) —
which entities the contact/scheduled recheck reads. The write set is not a column because it
is already shared: every row writes through `SensorPulse` in one order (state, then `pos` and
its support, then one feedback, then a recheck tick while pressed). `sensor_events` now has no
arm on a name at all: `trigger()?` → `row().hand_press` → `press()` / `recheck()`.

`CellState::line_role()` is the only place a cell name becomes a line walker; it returns
`LineRole::{Wire(payload), Hook(payload), Off}`. `LineRow` columns: **`ends`** — the walk stops
here (a hook; `owning_hook` returns it and `write_hook_line` re-checks the near cell through it);
**`takes_attached`** — the last of the hook's writes (`writeHook` order: recheck tick, far hook,
its neighbour notify, the far feedback, this feedback, this hook, then every wire whose
`attached` moved) applies to it. The eight name matches in `walk`, `write_hook_line`,
`owning_hook`, `tripwire_entity_inside`, `tripwire_tick`, `tripwire_hook_tick` and
`tripwire_player_will_destroy` read the role and its row instead.

### `world_hooks.rs` + `portal.rs` — name strings, replaced by the state's own facts

- `bucket_pickup_block`'s `match cell.block().name() { "water" if level == "0" … }` is
  `match cell.kind() { CellState::Fluid { kind, cell: amount } if amount.source => … }`: a
  source is `amount.source`, a lava is `FlowKind::Lava { .. }`, and the name compare and its
  per-read `get("level")` string compare are gone.
- `bucket_empty_contents`'s `!matches!(name, "water" | "lava")` is
  `!matches!(state.kind(), CellState::Fluid { .. })`.
- `bucket_source`'s and `portal_cell`'s `BlockId::of("…")` are resolved **once** into a row
  indexed by the class ordinal (`static SOURCES: [OnceLock<StateId>; 3]`,
  `static CELLS: [OnceLock<StateId>; 2]`), because `BlockId::of` allocates its
  `minecraft:`-prefixed key and hashes it on every call. The row *is* the state.

Arms removed: 20 (`ContactKind`) + 20 (`RailShape`) + 13 (`BoatStatus`) + 11 (`CellState`:
3 in `sensor_events`, 8 in the tripwire walkers) = **64 arms**, replaced by 4 tables
(`CONTACT_ROWS` 6, `RAIL_ROWS` 10, `STATUS_ROWS` 5, `TRIGGER_ROWS` 2 + `LINE_ROWS` 3 = 5 rows).
Tables added: 5, plus 4 classifiers (`ContactKind::row`, `RailShape::row`, `BoatStatus::row`,
`CellState::trigger`/`line_role`).

**Signature changes: none.** Every converted function keeps its name and parameters
(`sensor_events`, `bucket_pickup_block`, `bucket_empty_contents`, `bucket_source`,
`portal_cell`, `is_pushable`, `do_push`, `can_be_collided_with`, `boat_push_gate`, `exits`,
`is_slope`, `property`). New public items are additive: `ContactKind::row`/`is_baby`,
`RailShape::row`, `BoatStatus::row`, `Trigger`, `TriggerRow`, `Reads`, `CellState::trigger`,
`LineRole`, `LineRow`, `CellState::line_role` — plus `TRIGGER_ROWS`/`LINE_ROWS` private consts.

## 3. Bit-identical, measured

`cargo test --offline -p law` in `D:/path-tracing-wt/w8-names`: **155 tests green**
(101 lib, 21 `jar.rs`, 31 `replay.rs`, 2 doc; 6 ignored), no witness row moved. The f32/f64
expressions were preserved operand-for-operand: `x += fall * slope` replaces `x -= slope` only
for a `-1` column, and a flat shape touches no axis at all.

Lines (`PER_FILE=1 perl scripts/law-lines.pl`), before = session HEAD `d844185e`:

| file | before | after | Δ |
|------|--------|-------|---|
| `engine/law/src/boat.rs` | 616 | 632 | +16 |
| `engine/law/src/entity_contact.rs` | 556 | 572 | +16 |
| `engine/law/src/minecart.rs` | 368 | 351 | −17 |
| `engine/law/src/world_hooks.rs` | 856 | 966 | +110 |
| `engine/law/src/portal.rs` | 484 | 488 | +4 |
| **law total** | **17,343** | **17,472** | **+129** |

The growth is the table machinery (5 payload enums, 5 row structs, 5 tables, 5 classifiers),
not new behaviour: 64 arms went away. The hook half is the expensive one — it needed a payload
enum per family because `CellState` carries per-class data that a row of booleans cannot hold.

## 4. What another lane should own

- **`basis/cell.rs`: a const `StateId` handle per block.** `BlockId::of` allocates and hashes;
  the reachable fix inside my files was the `OnceLock` row. The real hunk belongs there and
  no lane owns it:
  ```rust
  // basis/cell.rs, next to `StateId::AIR`
  impl BlockId { pub const NETHER_PORTAL: Self = Self(/* id */); }   // a const table row
  // `StateId::with` allocates a String, so a const state needs the property bytes
  impl StateId {
      pub const NETHER_PORTAL_X: Self = Self(/* id << 9 | axis_x */);
      pub const NETHER_PORTAL_Z: Self = Self(/* id << 9 | axis_z */);
  }
  ```
  With those, `portal_cell` becomes a two-row `const` lookup and the `OnceLock` disappears;
  the same goes for `bucket_source` (`WATER_SOURCE`/`LAVA_SOURCE` already exist in `fluid.rs`).
- **`sim.rs`** (`:2482`, `:2664` `match block.name()`, `:1287`/`:1292` `BlockId::of("blue_ice")`
  and `"soul_soil"`) is the same shape as item 5 and is the largest remaining name dispatch in
  the crate. It is excluded by ownership; whoever owns it should read `StateId::kind()` and
  `rules()` before adding a row.
- **`interact.rs`/`place.rs`** still reach behaviour through `CellState` arms for doors, trapdoors
  and fence gates (`interact.rs:611` is only a test helper); those want the same
  `(class, flags, write set)` row, and their columns should be agreed with the settle cascade's
  lane, not invented per file.

## 5. Composed landing (`w10/names`, on `integ/1` = `078a03e8`)

The w8 lane's entity_contact conversion was replaced at composition by the canonical blob
(`w9/canonical`), which the tree needs for its one entry point and `PlateOccupancy`. What that
blob already carried: `ContactRow`, the `index()` merge of `Minecart`/`Other`, and the tripwire
and sensor rows in `world_hooks.rs` (`CellState::trigger()` / `CellState::line_role()` as the only
name→row sites), plus the `bucket_source`/`portal_cell` `OnceLock` rows. What this lane adds on
the composed tip:

- `Push` → **`PushRule`** (`Always | BoatYGate | UnlessSleeping | Never`) and `Solid` →
  **`SolidRule`** (`Never | WhileAlive | WhileGrown | Always`), the names the report quotes.
- **`crowd` is its own column** beside `live`: `live` is `isPushable`'s life-flags gate,
  `crowd` is `pushEntities` running as a mover (`push_step`'s filter reads it). They answer alike
  on every row today, and the table's witness asserts that rather than assuming it — so a kind
  joins one without the other by editing one cell.
- `boat_push_gate`'s `other.kind == ContactKind::Boat` is `other.kind.row().push ==
  PushRule::BoatYGate`: the pusher's class comes from its row, not its name.

`entity_contact.rs`: 631 code lines before, 631 after (the two new columns are cells on existing
row lines). Arms deleted on the composed tip: 2 name→row sites (`boat_push_gate`'s kind test and
`push_step`'s three-kind `matches!`); the other 14 sites of items 1–5 were already rows at
`078a03e8`. Witness: `cargo test --offline -p law --lib`, `--test jar` (52),
`--test piston_witness` (5), `--test certificate_witness` (10), `--test sensors_witness` (12) and
`--test replay -- --test-threads=1` all green, every row bit-identical.

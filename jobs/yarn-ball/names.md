# names: behaviour selected by a named thing, in `engine/law/src`

Owner's criterion: *"we'll know we're right when we have good tables and we stop thinking in
boat or horse."* Inclusive: a `match Kind`, a `CellState` arm that exists because a block
class has a name, an `if is_boat`/`name() ==` shape, or a per-class constant table written as
code. Excluded by ownership: `map/`, `scripts/`, `sim.rs`, `basis/cell.rs`, `tests/jar.rs`.
Session HEAD `821b4bd4`. Branch `w8/names`.

## 1. Inventory, ranked by how much behaviour hangs off the name

| # | site | named thing | behaviour mass | state |
|---|------|-------------|----------------|-------|
| 1 | `entity_contact.rs:37-58` + `:179, :220, :231, :252, :650` | `ContactKind` (6 variants) | 4 public predicates + the crowd-pass filter read it: `isPushable`, `push(Entity)` (4-way), `canBeCollidedWith` (4-way), `boat_push_gate`'s "is the pusher a boat", and which entities enter `pushEntities` at all. ~20 arms, and every arm is a different jar override list. | **converted → `CONTACT_ROWS`** |
| 2 | `minecart.rs:14-68, :190-207, :336-356` | `RailShape` (10 shapes) | the `EXITS` map, `isSlope`, the slope gravity (which axis, which sign, +1 on y) and the powered wall push (which axis, which sign, or give up). 20 arms over 4 consumers; a wrong shape is a cart that leaves the track. | **converted → `RAIL_ROWS`** |
| 3 | `boat.rs:79-85, :517-543, :621` | `BoatStatus` (5 statuses) | `floatBoat`'s three numbers (`d1` gravity override, `d3` buoyancy spring, `f` drag/ground-friction) and the submerged flag behind the out-of-control count. 13 arms; the numbers are exactly the "0.75 buoyancy spring / air_drag as water drag" the brief names. | **converted → `STATUS_ROWS`** |
| 4 | `world_hooks.rs:634-660, :778-790, :892-1030` | `CellState` (17 variants) | which class is a redstone signal source, which answers `press`/`release`, and the tripwire line walk (hook vs wire). ~19 arms over the hook plumbing; the biggest remaining, and the one that decides *which hook exists* by block name. | open |
| 5 | `portal.rs:399`, `world_hooks.rs` `name() == "…"` ×2, `place.rs:740,742,881,883` | `BlockId::of("…")` / state-property strings compared by name | the portal frame's `axis` property and the scaffolding/stone fixtures: behaviour picked by a literal block name rather than by the state's own row. Small behaviour, but it is the shape that stops `basis/cell.rs`'s `StateId` from being the only key. | open |

Not counted: `mounts.rs` (`BASES` + `MountState::of(kind)` is the exemplar this list aims at),
`piston.rs` (grew a `Set`/`Refusal` shape under another lane), `sim.rs`, `basis/cell.rs`
(`CellState`/`StateId::kind()` are the enum itself, not a dispatch), `tests/jar.rs`.

## 2. The three conversions

All three are **value tables read by the consumers**, keyed by the enum's own ordinal or a
one-line `row()`; no consumer matches a name any more. Every witness row is unchanged: the
arithmetic, the operand order and the guards are the same, only the selection moved into a
column (see "bit-identical" below).

### `entity_contact.rs` — `ContactRow` (6 rows)

Columns: `living_gate` (does `isPushable` also require `alive && !spectator && !on_climbable`),
`crowd` (does it enter `LivingEntity.pushEntities`), `push` (`PushRule`: `Never` bare return /
`BoatYGate` / `UnlessSleeping` / `Always`), `solid` (`SolidRule`: `Never` / `Always` /
`WhileAlive` / `WhileGrown`). `HappyGhast`'s `baby` stays payload (`is_baby`), because the row
says *grown or not*, not *which ghast*. A new entity class is one line here plus its number in
`ContactKind::row()`; `is_pushable`, `do_push`, `can_be_collided_with`, `boat_push_gate` and
the crowd filter all read columns. `boat_push_gate` now asks `push == BoatYGate` of the
*pusher*'s row, so a second boat-like class pushes like a boat by adding a row.

### `minecart.rs` — `RailRow` (10 rows)

Columns: `a`, `b` (the `EXITS` pair, each carrying the `.below()` step of a slope side),
`rise` (`isSlope()` and the `+1` on the exit y), `fall` (the unit horizontal the slope gravity
pulls along; `[0,0]` for a flat shape, so the untouched axis keeps its signed zero), `wall`
(the unit axis of the straight run the powered wall push reads; zero when the shape has no
straight run, which is the old `_ => return`), and `name` (the `shape` property string, which
absorbed the two-parallel-arrays `NAMES` table). The four consumers became: `exits()` returns
the row's pair, `is_slope()` returns `rise`, the slope gravity walks a two-element `fall`, and
the wall push derives both probes and the sign from one axis. A new rail shape is a line.

### `boat.rs` — `StatusRow` (5 rows)

Columns: `gravity` (`Option<f64>` — set only by `UnderFlowingWater`'s `-7.0e-4`, which in
vanilla overrides even `no_gravity`), `spring` (`Spring`: `None` / `Level` = `(waterLevel - y)/
bbHeight` / `Fixed(0.01)`), `drag` (`Drag`: `Constant(f)` / `Ground` = the world's friction,
halved after reading it while a player steers), `submerged` (the
`UnderWater | UnderFlowingWater` gate on `out_of_control_ticks`). `floatBoat`'s 13-arm match is
now two short reads; a sixth status (a "stuck on a lily pad" status, say) is a line.

## 3. Bit-identical, measured

`cargo test --offline -p law` in `D:/path-tracing-wt/w8-names`: **155 tests green**
(101 lib, 21 `jar.rs`, 31 `replay.rs`, 2 doc; 6 ignored), no witness row moved. The
f32/f64 expressions were preserved operand-for-operand: `x += fall * slope` replaces
`x -= slope` only for a `-1` column, and a flat shape touches no axis at all.

Lines (`PER_FILE=1 perl scripts/law-lines.pl`):

| file | before | after | Δ |
|------|--------|-------|---|
| `engine/law/src/boat.rs` | 616 | 632 | +16 |
| `engine/law/src/entity_contact.rs` | 556 | 572 | +16 |
| `engine/law/src/minecart.rs` | 368 | 351 | −17 |
| **law total** | **17,343** | **17,358** | **+15** |

+15 code lines buys the removal of 20 arms and three per-class tables; the tables are written
one row per line on purpose, so the next row is one line.

## 4. What another lane should own

- **item 4 (`world_hooks.rs`, `CellState`)**: the hook family is the same shape — one row per
  block class with columns `signal` (is a redstone source / how much), `press`/`release`
  behaviour, `tripwire` (hook vs wire vs neither) — but it needs the settle cascade's own lane
  to agree on the column set first. Converting it alone would split the cascade.
- **item 5 (`BlockId::of`/`name() ==`)**: `portal.rs:399` is the only live one; it needs a
  `StateId`-keyed property write, i.e. a `basis/cell.rs` change, which no lane owns yet.
- The remaining per-class constant families (`BOAT` 7, `ARROW` 6, `SHULKER` 3, `PORTAL` 3) are
  already columns-in-waiting: fold them into the row tables of the files that own them, not
  into a new module.

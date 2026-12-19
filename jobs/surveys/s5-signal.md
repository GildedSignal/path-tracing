# Survey s5-signal: duplication and dead code in `engine/law/src`

**Scope:** `redstone.rs` (1555 lines, 78166 B), `certificate.rs` (1358 lines, 61260 B), `piston.rs` (712 lines, 29880 B), `neighbor.rs` (723 lines, 36233 B), `shapes.rs` (659 lines, 28131 B), `basis/closure.rs` (171 lines, 7826 B). Read-only. No source changed.

**Method:** every claim below is backed by a grep shown inline. Byte counts are `wc -c` on the exact line ranges. Nature scenario coverage is `grep -rl <mechanic> oracles/nature/scenarios/`.

---

## Top 5 proposals, ranked by bytes removed per unit of risk

| # | Proposal | Bytes | Risk | Nature scenarios that catch a mistake |
|---|----------|------:|------|---------------------------------------|
| 1 | Delete `redstone::daylight_schedule` + its test module | 9569 | **None** — zero production uses, zero Nature scenarios reference it | None exist. Production daylight is `sensors.rs::daylight::level` → `redstone::daylight::update_signal_strength`, polled every 20 ticks. |
| 2 | Delete `redstone::openable` (test-only duplicate of `interact::openable_events`) | 8549 | **Low** — production openable logic lives in `interact.rs:288`; Nature door/trapdoor/fence_gate scenarios (25 files) exercise that path, not this one | `scenarios/door/` (14), `scenarios/` trapdoor (2), fence_gate (9) — all test `interact::openable_events` |
| 3 | Delete `redstone::crafter` | 6421 | **None** — zero production uses, zero Nature scenarios, no `CellState::Crafter` variant exists | None exist (`grep -rl crafter oracles/nature/scenarios/` → 0) |
| 4 | Delete `redstone::bell` | 5792 | **None** — zero production uses, zero Nature scenarios | None exist (`grep -rl bell oracles/nature/scenarios/` → 0) |
| 5 | Delete `redstone::note` | 4863 | **None** — zero production uses, zero Nature scenarios | None exist (`grep -rl note oracles/nature/scenarios/` → 0) |

**Combined top-5: 35,194 bytes** (≈ 14.6% of the six files' 241,496 B).

Further zero-risk deletions not in the top 5: `redstone::lectern` (3143 B), `redstone::lightning_rod` (3189 B), `redstone::detector_rail` (1839 B), `certificate::daylight` (4055 B, test-only duplicate of the wheel entry), `redstone::copper_bulb` minus its one production call (`check_and_flip`, used by `block_hooks.rs:1137`), `control_input`+`Control` (1472 B), `tick_priority_value` (84 B), `signal_on`+`signal_up` (used only by dead modules). **Additional ≈ 13,800 B** at zero or near-zero risk.

---

## 1. Duplicates

### D1. `own_signal` — the same `if bool { 15 } else { 0 }` written three times

| Copy | Location | Body |
|------|----------|------|
| 1 | `redstone.rs:91` | `pub const fn own_signal(powered: bool) -> i32 { binary_signal(powered) as i32 }` |
| 2 | `redstone.rs:279` (`diode::repeater_own_signal`) | `pub const fn repeater_own_signal(powered: bool) -> i32 { if powered { 15 } else { 0 } }` |
| 3 | `containers.rs:489` | `pub fn own_signal(playing: bool) -> i32 { if playing { 15 } else { 0 } }` |

Copy 2 is byte-identical in behaviour to copy 1 (`binary_signal` returns `u8` 15/0, cast to `i32`). Copy 3 is the same formula in a different module. `world_hooks.rs` has four more `own_signal` methods on different types (lines 397, 536, 643, 754), all reading `self.power().0`.

**Evidence:**
```
$ grep -rn "repeater_own_signal" --include="*.rs"
law/src/redstone.rs:279:    pub const fn repeater_own_signal(powered: bool) -> i32 { if powered { 15 } else { 0 } }
law/tests/redstone_parts_witness.rs:282:        let own = diode::repeater_own_signal(bit(f[1]));
```
`repeater_own_signal` is called only from the test. `own_signal` (copy 1) is re-exported by `torch`, `lectern`, `lightning_rod`, `detector_rail`, `copper_bulb` submodules — all but `torch` are themselves dead (see §2).

**Fold:** delete `diode::repeater_own_signal` (92 B) and `containers::own_signal` (73 B); call `redstone::own_signal` (or `binary_signal`) at both sites. **165 B removed, zero risk** — the functions are bit-identical.

### D2. `dispenser_neighbor_changed` vs `crafter::edge` — identical edge detector, different names

`redstone.rs:329-340` (dispenser):
```rust
pub const fn dispenser_neighbor_changed(triggered: bool, signal_at_dispenser: bool, signal_at_cell_above: bool) -> DispenserEdge {
    let powered = signal_at_dispenser || signal_at_cell_above;
    match owes(triggered, powered) {
        false => DispenserEdge::NoChange,
        true if powered => DispenserEdge::Arm { dispense_after: DISPENSER.0 },
        true => DispenserEdge::Disarm,
    }
}
```
`redstone.rs:703-707` (crafter):
```rust
pub const fn edge(triggered: bool, has_signal: bool) -> Edge {
    match super::owes(triggered, has_signal) {
        false => Edge::NoChange,
        true if has_signal => Edge::Arm { after: super::CRAFTER.0 },
        true => Edge::Disarm,
    }
}
```
Same `owes` predicate, same three-way return (`NoChange` / `Arm { after }` / `Disarm`), same operation order. The only differences are the enum name (`DispenserEdge` vs `Edge`), the field name (`dispense_after` vs `after`), the delay constant (`DISPENSER.0` vs `CRAFTER.0`), and the dispenser's quasi-connectivity pre-read (`signal_at_dispenser || signal_at_cell_above`).

**Fold:** one function `edge(field: bool, input: bool, delay: i32) -> Edge` with `Edge::{NoChange, Arm{after}, Disarm}`. The dispenser call site computes `powered` first, then calls `edge(triggered, powered, DISPENSER.0)`. Both enum types collapse to one. **Bit-exactness: safe** — same `owes` call, same match order, same constants.

### D3. Four more `owes`-based edge detectors that each re-implement the pattern

| Function | Location | Shape |
|----------|----------|-------|
| `note::power_edge` | `redstone.rs:651-653` | `owes(powered, has_signal)` → `Option<(bool, bool)>` |
| `copper_bulb::check_and_flip` | `redstone.rs:664-667` | `owes(powered, signal)` → `Option<(bool, bool)>` |
| `bell::neighbor_changed` | `redstone.rs:1331-1337` | `owes(powered, has_signal)` → `Option<Edge>` |
| `powered_toggle_on_signal` | `neighbor.rs:445-452` | `has_neighbor_signal != current_powered` → `Option<(bool, i32)>` — **re-implements `owes` inline** instead of calling it |
| `lamp_edge` | `redstone.rs:136-142` | `match (lit, signal)` → 3-way `Light`/`Darken`/`NoChange` — `owes` with the edge direction named |

`powered_toggle_on_signal` (neighbor.rs:449) literally writes `if has_neighbor_signal != current_powered` where `owes(current_powered, has_neighbor_signal)` is the same expression. It is used only from `neighbor.rs`'s own test and `perf_core.rs` test — not from production.

**Evidence:**
```
$ grep -rn "powered_toggle_on_signal" --include="*.rs" law/src/
law/src/neighbor.rs:445:pub const fn powered_toggle_on_signal(
law/src/neighbor.rs:554:                            if let Some((new_state, flags)) = powered_toggle_on_signal(open, sig) {
```
Line 554 is inside `#[cfg(test)] mod tests`.

### D4. `diode::get_direct_signal` is a pure wrapper around `diode::get_signal`

`redstone.rs:250-251`:
```rust
pub const fn get_direct_signal(facing: Direction, query: Direction, own: i32) -> i32 { get_signal(facing, query, own) }
```
The doc comment says "`DiodeBlock.getDirectSignal` @0-8 is `getSignal`" — the jar itself delegates. The wrapper exists only to give the call site a Mojang-shaped name. Called from `sim.rs:5241`.

**Fold:** delete the wrapper (125 B), call `diode::get_signal` at `sim.rs:5241`. **Zero risk** — identical function.

### D5. `Cooldown { step: -1, pin: 0 }` — three copies of the same constant

```
law/src/basis/clock.rs:206: pub const COOLDOWN: Cooldown = Cooldown { step: -1, pin: 0 };
law/src/fishing.rs:42:      pub const SOAK: Cooldown = Cooldown { step: -1, pin: 0 };
law/src/redstone.rs:717:   pub const HOLD: Cooldown = Cooldown { step: -1, pin: 0 };   (inside crafter, which is dead)
```
**Fold:** `crafter::HOLD` and `fishing::SOAK` both equal `clock::COOLDOWN`. Delete the two aliases, use `clock::COOLDOWN` at both sites.

### D6. `Delay` tuple `.0` projection aliases — five names for the same integer

| Alias | Location | Projects |
|-------|----------|----------|
| `torch::TOGGLE_DELAY` | `redstone.rs:347` | `TORCH.0` |
| `torch::RESTART_DELAY` | `redstone.rs:350` | `TORCH_RESTART.0` |
| `comparator::DELAY` | `redstone.rs:443` | `COMPARATOR[0].0` |
| `lectern::PULSE_TICKS` | `redstone.rs:1166` | `LECTERN.0` |
| `lightning_rod::ACTIVATION_TICKS` | `redstone.rs:1231` | `LIGHTNING_ROD.0` |

Each is `pub const X: i32 = SUPER_CONST.0;` — a name that adds no information. Four of the five parent modules are dead (see §2), so these die with them. `comparator::DELAY` is used inside `comparator::neighbor_schedule`.

### D7. `redstone::openable` vs `interact::openable_events` — two complete implementations of the same Mojang classes

`redstone::openable` (`redstone.rs:973-1162`, 8549 B) has `door::{placed, can_survive, hand, wind_charge_open}`, `fence_gate::{placed, hand, wind_charge_open}`, `trapdoor::{toggle, hand, wind_charge_toggles}`, plus shared `wind_charge`, `sound_pitch`, and flag constants.

`interact::openable_events` (`interact.rs:288-315`) is the **production** implementation: it reads `CellState::Door`/`TrapDoor`/`FenceGate`, computes `powered = has_signal(pos) || other_half`, and emits `RedstoneEvent::SetBlock`/`Sound`/`ScheduleWaterTick`.

**Evidence that `redstone::openable` is test-only:**
```
$ grep -rn "openable::" --include="*.rs" law/src/ | grep -v "^law/src/redstone.rs"
(no results)
$ grep -rn "openable::" --include="*.rs" law/tests/ | head -5
law/tests/redstone_parts_witness.rs:468:  openable::door::placed(...)
law/tests/redstone_parts_witness.rs:479:  openable::door::can_survive(...)
...
```
Nature scenarios for door (14 files), trapdoor (2), fence_gate (9) all exercise `interact::openable_events` via `sim.rs:2884`, not `redstone::openable`.

**Fold:** delete `redstone::openable` entirely (8549 B). The production behaviour is already implemented in `interact.rs`. The witness test `redstone_parts_witness.rs` rows for openable (lines 468-581) would need to be deleted or rewritten against `interact::openable_events`.

### D8. `redstone::daylight_schedule` vs `certificate::daylight` — two complete daylight schedulers, neither used in production

`redstone::daylight_schedule` (`redstone.rs:870-972`, 4873 B): marches 65536 sine-table entries, collects changes into a fixed `[Change; 34]` array. Has its own `Key`, `Edit`, `Change`, `Certificate` types.

`certificate::daylight` (`certificate.rs:995-1101`, 4055 B): bisection-based, produces a `Certificate<Signal, Facts>` wheel entry. Has its own `Facts`, `Phase`, `next_change`, `changes_in`, `derive`.

**Production daylight path** (what actually runs): `sensors.rs:403-430` — `sensors::daylight::level()` calls `redstone::daylight::update_signal_strength()` directly, polled on the block entity's 20-tick cadence. No certificate wheel entry is constructed for daylight in production.

**Evidence:**
```
$ grep -rn "daylight_schedule::" --include="*.rs"
law/src/redstone.rs:1471:    use super::daylight_schedule::*;   (inside #[cfg(test)])

$ grep -rn "certificate::daylight\|daylight::derive\|daylight::Facts" --include="*.rs" law/src/ | grep -v "^law/src/certificate.rs"
(no results)
```

**Fold:** delete both. Keep `redstone::daylight::update_signal_strength` (the signal function, used by `sensors.rs:418` and `certificate.rs:1018`). **9569 + 4055 = 13,624 B removed.**

### D9. shapes.rs: `Aabb::contract` vs `Aabb::deflate`

`shapes.rs:101-112` (`contract`): per-axis signed shrink — negative delta expands min, positive delta shrinks max.
`shapes.rs:160-162` (`deflate`): `Self::new(min+d, ..., max-d, ...)` — uniform shrink by `d` on all six faces.

`deflate(d)` for `d >= 0` equals `contract(Vec3::new(d, d, d))`. But `contract` also handles negative deltas (expansion), which `deflate` does not. They are **not** bit-identical for all inputs.

**Fold:** if all `deflate` call sites pass `d >= 0`, replace `deflate(d)` with `contract(Vec3::new(d,d,d))` and delete `deflate`. Need to audit the 21 call sites first. **Low priority** — the byte saving is small (~200 B) and the semantic difference for negative `d` is a risk.

### D10. shapes.rs: three `intersects` methods, two `collide` wrappers

```
shapes.rs:205  Aabb::intersects(Aabb) -> bool              (box-box, the real implementation)
shapes.rs:305  VoxelShape::intersects(Aabb) -> bool         (wrapper: self.view().intersects(bounds))
shapes.rs:442  ShapeView::intersects(Aabb) -> bool          (the real shape-box implementation)

shapes.rs:297  VoxelShape::collide(...) -> f64              (wrapper: self.view().collide(...))
shapes.rs:373  ShapeView::collide(...) -> f64               (wrapper: collide_report with dummy Outcome::Free)
shapes.rs:376  ShapeView::collide_report(...) -> f64        (the real implementation)
```
The `VoxelShape` → `ShapeView` delegation is intentional (a view is the shape plus an offset). The `ShapeView::collide` → `collide_report` split exists so callers who want the `Outcome` can get it. These are **not** redundant — they are the API surface. No fold proposed.

### D11. shapes.rs: `overlap_range` vs `find_index` — **acknowledged, cannot fold**

The file itself documents this in `mod known_disagreements` (shapes.rs, bottom): two index searches over the same planes that **do not agree** at the `1e-7` epsilon. Exactly 10 disagreement cases are pinned by `shapes.tsv` row and body bit patterns. The comment states: *"folding `overlap_range` onto `find_index` would move those calls."*

This is a known scar, correctly preserved. **No fold proposed.** It is listed here because the task asks about overlap with `basis/closure.rs` — but the real overlap issue is that `Shapes::collide_report` (shapes.rs) and `basis::sweep` (referenced via `crate::basis::sweep::Outcome`) are two sweep implementations that must agree bit-exactly, and the `known_disagreements` test is the evidence that they currently do not fully agree.

### D12. piston.rs: `set_block_flags` intentional aliases

`EXTEND_BODY = 67` and `FINAL_RESTORE = 67` (piston.rs:425, 438) — same value, two names.
`RETRACT_BODY_TO_MOVING = 276` and `RETRACT_HEAD_TO_AIR = 276` (piston.rs:428-430) — same value, two names.

The comment says *"the two call sites cannot drift apart"* — these are **intentional** aliases, not accidental duplication. **No fold proposed.** Naming the same flags value at two call sites is correct practice.

---

## 2. Dead code (grep proof)

### Dead modules in `redstone.rs` — zero production uses, zero Nature scenarios

The `CellState` enum (`cell_state.rs:29-47`) has **no variants** for note blocks, crafters, bells, lecterns, lightning rods, detector rails, observers, or dispensers. These blocks fall through to `CellState::Plain`. The corresponding `redstone.rs` modules are pure functions exercised only by witness tests.

| Module | Lines | Bytes | Production uses | Nature scenarios | Evidence |
|--------|-------|------:|-----------------|------------------|----------|
| `note` | 574-657 | 4863 | 0 | 0 | `grep -rn "note::" law/src/ \| grep -v redstone.rs` → empty |
| `crafter` | 680-810 | 6421 | 0 | 0 | `grep -rn "crafter::" law/src/ \| grep -v redstone.rs` → empty |
| `bell` | 1293-1426 | 5792 | 0 | 0 | `grep -rn "bell::" law/src/ \| grep -v redstone.rs` → empty |
| `openable` | 973-1162 | 8549 | 0 (production uses `interact::openable_events`) | door/trapdoor/gate scenarios test `interact.rs` | see D7 |
| `lectern` | 1163-1226 | 3143 | 0 | 0 | `grep -rn "lectern::" law/src/ \| grep -v redstone.rs` → empty |
| `lightning_rod` | 1227-1292 | 3189 | 0 | 0 | `grep -rn "lightning_rod::" law/src/ \| grep -v redstone.rs` → empty |
| `detector_rail` | 1427-1467 | 1839 | 0 | 0 | `grep -rn "detector_rail::" law/src/ \| grep -v redstone.rs` → empty |
| `daylight_schedule` | 870-972 | 4873 | 0 | 0 (daylight scenarios test `update_signal_strength`) | see D8 |
| `daylight_certificate` (test) | 1468-1555 | 4696 | n/a (test-only) | n/a | dies with `daylight_schedule` |

**Nature scenario grep proof:**
```
$ for m in note crafter bell lectern lightning detector_rail observer dispenser; do
    echo -n "$m: "; grep -rl "$m" oracles/nature/scenarios/ 2>/dev/null | wc -l
done
note: 0
crafter: 0
bell: 0
lectern: 0
lightning: 0
detector_rail: 0
observer: 0
dispenser: 0
```

### Dead modules in `certificate.rs`

| Module | Lines | Bytes | Evidence |
|--------|-------|------:|----------|
| `certificate::daylight` | 995-1101 | 4055 | `grep -rn "certificate::daylight\|daylight::derive\|daylight::Facts" law/src/ \| grep -v certificate.rs` → empty. Used only from `law/tests/certificate_witness.rs`. |

The rest of `certificate.rs` (`Wheel`, `Certificate`, `Seat`, `Deps`, `SpaceTimeIndex`, `Phase`, etc., lines 57-994, ~39,761 B) **is** used in production: `sim.rs:52`, `sensors.rs:449`, `items.rs:18`, `effects.rs:20`, `mob.rs:62`.

### Dead top-level functions in `redstone.rs`

| Item | Line | Bytes | Evidence |
|------|------|------:|----------|
| `control_input` + `Control` enum | 43-73 | 1472 | `grep -rn "redstone::control_input\|redstone::Control" law/src/ law/tests/` → only `law/tests/redstone_parts_witness.rs:151`. The 19 `Control` matches outside redstone.rs are all `mob::Control`, a different type. Inside redstone.rs, `control_input` is referenced only in doc comments. |
| `tick_priority_value` | 101 | 84 | `grep -rn "tick_priority_value" law/src/` → only the definition. Used only in tests (`jar.rs:3473`, `redstone_parts_witness.rs:32,77,375`). |
| `signal_on` | 84-88 | ~200 | 0 uses outside redstone.rs. Called only by `signal_up` (line 96) and `lightning_rod::get_direct_signal` (line 1286) — both themselves dead. |
| `signal_up` | 95-97 | ~150 | 0 uses outside redstone.rs. Re-exported only by dead modules (`lectern`, `detector_rail`). |
| `CRAFTER` (Delay const) | 115 | ~80 | 0 uses outside redstone.rs. Used only by dead `crafter` module. |
| `LECTERN` (Delay const) | 121 | ~80 | 0 uses outside redstone.rs. Used only by dead `lectern` module. |
| `diode_priority` | 161-163 | ~200 | 0 uses outside redstone.rs. Called only inside redstone.rs by `diode_neighbor_schedule` and `diode_tick`. The table `DIODE_PRIORITY` it reads has 1 external reference (a comment in `sim.rs:5289`). |

### Dead code in `piston.rs`

| Item | Evidence |
|------|----------|
| `movement_direction` (line 545) | `pub` but 0 uses outside piston.rs. Called only by `Stroke::movement` (line 590). Should be `pub(crate)` or private. |
| `Stroke` (line 578) | `pub(crate)`, 1 use outside piston.rs (`sim.rs:4763`). Correctly scoped. |

### Dead code in `shapes.rs`

| Item | Evidence |
|------|----------|
| `ShapeData` (line 218) | `pub` but 0 uses outside shapes.rs. Used only via `Deref` from `VoxelShape`. Should be `pub(crate)`. |

### Dead code in `neighbor.rs`

| Item | Evidence |
|------|----------|
| `powered_toggle_on_signal` (line 445) | Used only from `neighbor.rs`'s own `#[cfg(test)]` (line 554) and `law/tests/perf_core.rs:210`. Not called from production. Also re-implements `owes` inline (see D3). |
| `wire_is_cross` (line 397) | 0 uses outside neighbor.rs. Used only inside `wire_after_side_change` and tests. Could be private. |

---

## 3. Data in code (jar data that belongs in a generated table)

### T1. `note::VOICES` — 27-entry literal table duplicating `states.tsv`

`redstone.rs:589-600`:
```rust
pub const VOICES: [(&str, Voice); 27] = [
    ("harp", Voice::BaseBlock), ("basedrum", Voice::BaseBlock), ...
];
```
The 27 instrument names are **byte-identical** to the `instrument` property values in `engine/world/data/states.tsv:119`:
```
minecraft:note_block  1  instrument:harp,basedrum,snare,hat,bass,flute,bell,guitar,chime,xylophone,iron_xylophone,cow_bell,didgeridoo,bit,banjo,pling,trumpet,trumpet_exposed,trumpet_oxidized,trumpet_weathered,zombie,skeleton,creeper,dragon,wither_skeleton,piglin,custom_head  note:0..24  powered:true,false
```
The `Voice` classification (BaseBlock/MobHead/Custom) is the only information not in `states.tsv`. It comes from `NoteBlockInstrument$Type` static init (jar class `NoteBlockInstrument`).

**Proposal:** generate the name list from `states.tsv`; keep only the 3-value `Voice` classification as a 27-entry `u8` array (or a bitmask: 20 BaseBlock, 6 MobHead, 1 Custom). **Jar source:** `NoteBlockInstrument.<clinit>`.

### T2. `crafter::FRONTS` — 12-entry literal table duplicating `states.tsv`

`redstone.rs:788-800`:
```rust
pub const FRONTS: [(&str, Direction); 12] = [
    ("down_east", Direction::Down), ("down_north", Direction::Down), ...
];
```
The 12 orientation names are **byte-identical** to `states.tsv:1275`:
```
minecraft:crafter  45  crafting:true,false  orientation:down_east,down_north,down_south,down_west,up_east,up_north,up_south,up_west,west_up,east_up,north_up,south_up  triggered:true,false
```
The `Direction` mapping is the only additional data. **Jar source:** `FrontAndTop` enum.

**Proposal:** generate names from `states.tsv`; keep only the 12-entry `Direction` array. (Dies with the `crafter` module anyway — see §2.)

### T3. `neighbor::SUPPORTS_VEGETATION` — 11-entry literal table duplicating a block tag

`neighbor.rs:432-436`:
```rust
pub const SUPPORTS_VEGETATION: [&str; 11] = [
    "dirt", "coarse_dirt", "rooted_dirt", "farmland", "mud", "muddy_mangrove_roots",
    "moss_block", "pale_moss_block", "grass_block", "podzol", "mycelium",
];
```
This is the closure of `data/minecraft/tags/block/supports_vegetation.json` (`#minecraft:substrate_overworld` + farmland). **Jar source:** block tag JSON files.

**Proposal:** move to `engine/world/data/` as a generated table. It **is** used in production (`basis/cell.rs:906`), so this is a data-location change, not a deletion.

---

## 4. Full proposal table

| # | Proposal | File:lines | Bytes | Risk | Nature scenarios |
|---|----------|-----------|------:|------|------------------|
| 1 | Delete `redstone::daylight_schedule` + test | redstone.rs:870-972, 1468-1555 | 9569 | None | None exist |
| 2 | Delete `redstone::openable` | redstone.rs:973-1162 | 8549 | Low — production uses `interact::openable_events` | door(14), trapdoor(2), fence_gate(9) — all test interact.rs |
| 3 | Delete `redstone::crafter` | redstone.rs:680-810 | 6421 | None | None exist |
| 4 | Delete `redstone::bell` | redstone.rs:1293-1426 | 5792 | None | None exist |
| 5 | Delete `redstone::note` | redstone.rs:574-657 | 4863 | None | None exist |
| 6 | Delete `certificate::daylight` | certificate.rs:995-1101 | 4055 | Low — test-only wheel entry | None directly; `certificate_witness.rs` would need updating |
| 7 | Delete `redstone::lightning_rod` | redstone.rs:1227-1292 | 3189 | None | None exist |
| 8 | Delete `redstone::lectern` | redstone.rs:1163-1226 | 3143 | None | None exist |
| 9 | Delete `redstone::detector_rail` | redstone.rs:1427-1467 | 1839 | None | None exist |
| 10 | Delete `control_input` + `Control` enum | redstone.rs:43-73 | 1472 | None | None exist |
| 11 | Delete `diode::repeater_own_signal` | redstone.rs:279 | 92 | None — bit-identical to `own_signal` | repeater(8) — but the fold is identity |
| 12 | Delete `containers::own_signal` | containers.rs:489 | 73 | None — bit-identical to `redstone::own_signal` | None directly |
| 13 | Delete `diode::get_direct_signal` wrapper | redstone.rs:250-251 | 125 | None — pure wrapper | comparator(1), repeater(8) |
| 14 | Delete `tick_priority_value` | redstone.rs:101 | 84 | None — test-only | None exist |
| 15 | Delete `powered_toggle_on_signal` | neighbor.rs:445-452 | ~300 | Low — test-only, re-implements `owes` | door(14) — but production uses `interact::openable_events` |
| 16 | Fold `dispenser_neighbor_changed` + `crafter::edge` into one `edge()` | redstone.rs:329-340, 703-707 | ~400 | Low — same `owes` predicate, same match order | None for either (0 scenarios each) |
| 17 | Delete `crafter::HOLD`, `fishing::SOAK` aliases | redstone.rs:717, fishing.rs:42 | ~150 | None — both equal `clock::COOLDOWN` | None |
| 18 | Delete `Delay` `.0` projection aliases | redstone.rs:347,350,443,1166,1231 | ~350 | None — die with parent modules or are trivial | None |
| 19 | `ShapeData` → `pub(crate)` | shapes.rs:218 | 0 | None — visibility only | None |
| 20 | `movement_direction` → private | piston.rs:545 | 0 | None — visibility only | piston(21) |
| 21 | Move `SUPPORTS_VEGETATION` to generated table | neighbor.rs:432-436 | ~200 | Low — data relocation, not deletion | attach, connect scenarios |
| 22 | Move `note::VOICES` names to `states.tsv`-generated | redstone.rs:589-600 | ~500 | None — dies with `note` module | None exist |
| 23 | Move `crafter::FRONTS` names to `states.tsv`-generated | redstone.rs:788-800 | ~300 | None — dies with `crafter` module | None exist |

**Total identifiable reduction: ≈ 49,000 bytes** (≈ 20% of the six files), of which **≈ 35,000 bytes is zero-risk** (dead modules with no Nature coverage and no production callers).

---

## 5. What NOT to fold (and why)

1. **`shapes.rs` `overlap_range` vs `find_index`** — the file's own `known_disagreements` test pins 10 cases where they differ at the `1e-7` epsilon. Folding them would change behaviour. This is a correctly preserved scar.
2. **`piston::set_block_flags` duplicate values** (`EXTEND_BODY`=`FINAL_RESTORE`=67) — intentional aliases so two call sites cannot drift. Correct practice.
3. **`certificate.rs` core `Wheel`/`Certificate`/`Deps`/`SpaceTimeIndex`** (lines 57-994) — heavily used in production (`sim.rs`, `sensors.rs`, `items.rs`, `effects.rs`, `mob.rs`). Not dead.
4. **`neighbor.rs` wire shape functions** (`wire_connecting_side`, `wire_connection_state`, `wire_should_connect_to`, etc.) — used in production by `sim.rs:2965-3274`.
5. **`basis/closure.rs`** — `wire_target`, `wire_edge`, `slope`, `close`, `step` all used in production (`sim.rs:3476-3478, 3715`, `fluid.rs:12,370`, `light.rs:28`). No dead code found.
6. **`redstone::torch`, `redstone::diode`, `redstone::comparator`, `redstone::target`** — all have production callers in `sim.rs`, `block_hooks.rs`, `sensors.rs`. Not dead. (Individual dead functions within them are listed in §2.)

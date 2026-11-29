# boat: buoyancy is the body row, and the witness is a table

**Owned this wave:** `engine/law/src/boat.rs`, `engine/law/tests/boat_witness.rs`,
`engine/law/tests/data/boat.tsv`. Nothing else touched (no `map/`, no other file).

## The generator

A boat is a `basis::body::AffineBody` row plus one term:

```
row = ( gravity 0.04, water_gravity 7.0e-4 (flowing water), air_drag 0.9, drag_y 0.75 )

per tick   v.y -= g(medium)                                  the row's gravity
           if draft > 0:  v.y = (v.y + draft * g/0.65) * drag_y     buoyancy: the row's vertical
                                                                   drag applied to the spring
           v.x *= f;  v.z *= f;  delta_rotation *= f         f = the medium's drag
motion     sweep::moved + body::settle                       unchanged (maxUpStep 0, bounciness 0)
```

`f` is not a row drag and the status only chooses `(draft, f, which gravity)`:

| status | draft | f | gravity |
|---|---|---|---|
| `InWater` | `(water_level - y) / 0.5625` | 0.9 | air |
| `UnderWater` | 0.01 | 0.45 | air |
| `UnderFlowingWater` | 0.0 | 0.9 | water, 7.0e-4 |
| `InAir` | 0.0 | 0.9 | air |
| `OnLand` | 0.0 | the ground's friction (halved while a player drives) | air |

`noGravity` clears the air gravity and nothing else: the flowing-water number survives it because
vanilla writes it after the gate. That is the one fact the `(draft, f, gravity)` triple needed a
comment for.

## Files, measured (`PER_FILE=1 perl scripts/law-lines.pl`)

| file | before | after | what moved |
|---|---|---|---|
| `engine/law/src/boat.rs` | **616 law** / 1283 raw | **599 law** / 705 raw | −`float_boat`'s five-arm match and its five drag lines (46) → one `(draft, f, gravity)` table and one `buoyed()` call; −`tick`'s hand-written copy of the `InWater` arm (12 → 6); +`BOAT` row (1) and `buoyed` (6); −the whole `#[cfg(test)] mod tests` (511 code lines) |
| `engine/law/tests/boat_witness.rs` | — | new, 464 code / 512 raw | the harness: two worlds, 19 scenes, the row driver |
| `engine/law/tests/data/boat.tsv` | — | new, **54 rows** / 98 raw | every pin the in-file witness made |
| **crate law** (`engine/law/src/**`) | **17,352** | **17,335** | −17 |

In-file witness in `boat.rs`: **511 code lines → 0**. The crate's in-file test mass drops by 511;
the table count is 19 → 20 and `engine/law/tests/data` rows 9,118 → 9,172 (+54).

**The honest arithmetic:** 511 lines of in-file witness → 54 rows + a 464-line harness. Raw lines
went **up 32**. The claim is not line count: the pins became data the other harnesses, a replay and
a flight can read, `boat.rs` carries no witness, and the next row this table gains costs one line.
The harness is written once, like `cellquery.md`'s projections: +43 there, −21 here in law.

## What folded, and the rows that prove it

- **`tick` was a second copy of `float_boat`'s `InWater` arm.** Same 0.9, same `-0.04`, same
  `0.04/0.65`, same `0.75`, but a plain `p += v` instead of the sweep. Both are now one `buoyed()`
  call. Judged by `TRIG` (3 rows, `tick` to the bit) + `TRACE` (the 800-tick W+A trace, the settled
  speed to the bit) + all 14 `TICK` rows (`tick_body` to the bit) — the two copies were pinned by
  *different* witnesses, which is what made this a fold and not a rewrite.
- **`float_boat`'s match was a table.** The gravity/drag/spring literals are now the row's and the
  match only says which of three numbers the status picks.
- Bit-identity argued, not assumed: `f as f64` with `f = BOAT.air_drag` is `0.9f32 as f64`, the
  original's widening; `BOAT.drag_y as f64` is `0.75f32 as f64 = 0.75`, exact; `BOAT.gravity/0.65`
  is the literal `0.04f64/0.65`; and the components are independent, so moving the `y` terms before
  the `x`/`z` multiplies cannot change a bit.

## Rows run

| command | result |
|---|---|
| `cargo test --offline -p law --lib` | **98 passed** (the 3 in-file boat tests are gone; the file's pins now live in the table) |
| `cargo test --offline -p law --test boat_witness` | **2 passed** (54 rows + the one expression case) |
| `cargo test --offline -p law --test jar` | **21 passed** |
| `cargo test --offline -p law --test replay` | **31 passed, 5 ignored** (339 s) |
| `cargo test --offline -p law --test perf_core` | 0 passed, 1 ignored |

**The table is the same witness, not a smaller one.** 14 `TICK`, 12 `CLAMP`, 8 `DISMOUNT`,
6 `MOUNT`, 4 `FRICTION`, 3 `TRIG`, 2 `SEAT`, 2 `PRIDER`, 1 `TRACE`, 1 `POSE`, 1 `EJECT`. Each row
compares what the deleted case compared, the way it compared it: `to_bits` where the case pinned
bits, a literal where its gold prints `%.4f`/`%.6f`, and `~x` (|Δ| < 1e-6) for the two dismount rows
that used a tolerance. No pin was dropped, loosened, or added; the gold citations
(`evidence.txt:2-98`, `check-extra.out:3-40`, `check-extra2.out:19-22`, `run1.txt:3-28`,
`adversarial-final.txt:3-20`, `jar_bits.txt:1-448`) are carried in the table's comments.

**One case could not become a row.** `clampRotation` at `ry = 105.1` compares against an
*expression*, `(ry + f1) - f`, not a number — its whole point is that the `yRot` order lands a ULP
off the 105.0 the gold prints for `yRotO`. A row would have to carry either an expression or a
number the law computed itself, so it stays a two-line test
(`clamp_rotation_orders_the_two_sides_differently`). One case, named, not silently dropped.

## What I did not fold, and why

- **`water_entry` (public, 6 arguments, jar-witnessed) and `float_boat`'s inline air→water snap**
  are the same rule written twice. Folding the inline block onto `water_entry` needs `ceiling_clear`,
  which needs the snapped target — so the call must compute the target *before* the gate, i.e. a
  `no_collision` world scan on every tick where the gate fails. That is a hot-path regression for a
  duplicate of 6 lines; reported instead of done.
- **The surface constraint** (`get_status`, `check_in_water`, `water_level_above`, `is_underwater`,
  `get_ground_friction`) is world scanning, not body arithmetic. It is already one rule: "which
  medium is the hull in, and what is its water line".

## For another lane

1. **The row belongs in `basis/body.rs`**, one line beside `ITEM`/`MINECART`/`LIVING`. It is in
   `boat.rs` only because that is the file I own.
2. **`drag_y` is not a vertical drag for this row.** Bodies' note 4 ("`drag_y` equals `air_drag` in
   5 of 6 rows") invites making it equal here too; for the boat it is the fraction of the buoyancy
   spring kept per tick, and the 800-tick `TRACE` row is what would move. Worth a comment where the
   row lands.
3. **`friction_drag(v, vy, friction)` is the living form** (`friction × air_drag`). A boat's medium
   factor **replaces** the drag on land (`getGroundFriction()` where a living body uses
   `0.91 × friction`); the minecart's `applyNaturalSlowdown` is the same shape. Any fold of `drag`
   has to carry "the caller's factor may replace the row's".
4. **`BOAT.water_drag` (0.9) is unread** by the boat's composition — `inertia` is never called.
   Kept, not deleted: it is the row's water number for a future call site, and flagging beats a
   fabricated identity.
5. **The gold this table cites is not in the tree** (`evidence.txt`, `check-extra*.out`, `run1.txt`,
   `adversarial-final.txt`, `jar_bits.txt`). The 54 rows are now the only copy of those numbers;
   they should land beside the other golds before anyone regenerates them.

## Riskiest thing touched

`buoyed()`'s use of the row. For this body `drag_y` (0.75) is a *spring* fraction, not a vertical
drag, and `air_drag` (0.9) doubles as the water drag, so
`{gravity 0.04, water_gravity 7.0e-4, air_drag 0.9, drag_y 0.75, water_drag 0.9}` does not read like
`ITEM` or `MINECART`. Anyone editing it to look like them changes buoyancy silently; the pins that
catch it are `TRACE` (settled speed, 800 ticks, to the bit) and the 14 `TICK` rows (each of the five
statuses to the bit).

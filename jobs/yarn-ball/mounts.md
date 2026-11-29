# mounts: a mount kind is a row

**Lane:** `w2/mounts`, worktree `D:/path-tracing-wt/w2-mounts`, from session HEAD `3cf05892`.
Owned and changed: `engine/law/src/mounts.rs`, nothing else.

## The generator

A mount *kind* is a row — the attribute bases its instances start at, plus the parameters
`getRiddenSpeed` runs with. A `MountState` is the instance (attribute values, flags, velocity);
it carries no per-kind constant of its own any more.

```
struct MountBases { speed, jump, safe_fall, fall_mult, factor, suffocating, boosts, sprint_bonus }
const BASES: [MountBases; 5]                   // indexed by `MountKind as usize`, declaration order
MountState::of(kind) -> MountState             // the one constructor
MountState::{horse,pig,strider,camel,happy_ghast}()   // 5 names, one line each, for the witness
MountState::bases(&self) -> MountBases         // the row the instance was built from
```

and the ridden speed is one shape for all five kinds — `speed * factor * boostFactor + bonus`,
which is Mojang's per-class formula with the per-class numbers moved into the row:

```
let factor = if suffocating { b.suffocating } else { b.factor };
let boost  = if b.boosts { boost_factor(m.boosting, m.boost_time, m.boost_time_total) as f64 } else { 1.0 };
let bonus  = if player_sprinting && m.dash_cooldown == 0 { b.sprint_bonus } else { 0.0 };
(m.speed_attribute * factor * boost) as f32 + bonus
```

| kind | speed | jump | safe_fall | fall_mult | factor | suffocating | boosts | sprint_bonus |
|---|---|---|---|---|---|---|---|---|
| Horse | 0.22499999403953552 | 0.7 | 6.0 | 0.5 | 1.0 | 1.0 | no | 0.0 |
| Pig | 0.25 | 0.7 | 3.0 | 1.0 | 0.225 | 0.225 | **yes** | 0.0 |
| Strider | 0.17499999701976776 | 0.7 | 3.0 | 1.0 | `0.55f32 as f64` | `0.35f32 as f64` | **yes** | 0.0 |
| Camel | 0.09000000357627869 | 0.41999998688697815 | 6.0 | 0.5 | 1.0 | 1.0 | no | 0.1 |
| HappyGhast | 0.05 | 0.7 | 3.0 | 1.0 | 1.0 | 1.0 | no | 0.0 |

Two columns are `f32`-widened on purpose: Strider's own bytecode holds `float 0.35f / 0.55f`,
so its factor is `0.3499999940395355`/`0.550000011920929` seen as `f64`; Pig's is the `double`
0.225. Writing Strider's as `0.225`-style decimal literals would move 22 rows.

The five constructors' old inheritance chain (`pig` from `horse`, `strider` from `pig`,
`happy_ghast` from `pig`, `camel` from `horse`) is now spelled out in each row, so nothing is
read off another class.

## Lines (`PER_FILE=1 perl scripts/law-lines.pl`)

| section | before | after |
|---|---:|---:|
| `impl MountState` (the five constructors) | 50 | 19 |
| `MountBases` + `BASES` (new) | — | 11 + 7 |
| `ridden_speed` | 15 | 7 |
| **`engine/law/src/mounts.rs`** | **166 / 236** | **145 / 233** |

`law` crate: 17,567 → 17,546 code lines (26,272 → 26,269 total); the whole delta is this file.
`log10(166/145) = 0.059` decades. Not large: the file was 50 code lines of constructors, not the
20 the estimate said, and 18 of the 21 lines saved by the constructors went back into the row
type and the table. The gain that is not in the line count is that a mount kind is now data one
load wide, `bases()` is the only place a kind is consulted, and no recurrence branches on kind.

## Rows run

`cargo test --offline -p law`, target dir `D:/path-tracing-target/w2-mounts`, all green:

| suite | result |
|---|---|
| `--lib` | 99 passed, 0 failed |
| `--test jar` | 21 passed, 0 failed (incl. `jar_mounts_breath_void`, which asserts `rows == 593`) |
| `--test replay` | 31 passed, 5 ignored (no fixtures, L0 has not run) |
| `--doc` | 2 passed |

No row moved. The rows that decide each column, in `engine/law/tests/data/mounts_breath_void.tsv`:

- `speed`: `horse_speed` 1, `pig_speed` 11, `strider_speed` 22, `camel_speed` 4 (which also
  asserts `speed_attribute.to_bits()`), `ghast_in` 18 through the flying speed.
- `factor`, `suffocating`, `boost_factor`: the same 38 speed rows — `pig_speed`/`strider_speed`
  run with `boosting = true`, so dropping either the factor or the boost moves them.
- `jump`: `horse_jump` 48 and `camel_dash` 16 pin `jump_strength_attribute`.
- `sprint_bonus`: `camel_speed` (both the sprinting and the `dash_cooldown != 0` cases).
- The five constructors themselves: `camel attr` (bits of 0.09…), plus every row above.

## Measured, not claimed: the one bit that can differ

A scratch differential (outside the repo) ran the old per-kind `ridden_speed` against the new
row-driven one over 5,760 states: 5 kinds × 18 speed attributes (the five row values, `±0.0`,
`±1.0`, `1/3`, `±1e-30`, `±inf`, `NaN`, `1e300`, `0.1`) × `boosting` × 4 `(boost_time,
boost_time_total)` including `total = 0` × `dashCooldown` 0/1 × sprint × suffocating.

**240 of 5,760 differ, and every one is the sign of zero**: with `speed_attribute == -0.0`, the
old Horse/HappyGhast arm returned `-0.0f32` (`0x80000000`) and the new one returns `+0.0f32`
(`0x00000000`), because the expression adds the row's `sprint_bonus` (`+0.0`). No constructor
produces a non-positive speed (the five bases are 0.224…, 0.25, 0.174…, 0.09, 0.05) and no row
sets the field, so no witness can reach it; and the sign of zero cannot move a position
(`x + ±0.0 == x`, and `±0.0 * drag == ±0.0`). Nothing else — no ULP on any finite non-zero
value, no NaN, no infinity, no subnormal.

## The column no row pins

**`boosts`.** Probed: replacing `if b.boosts { boost_factor(..) } else { 1.0 }` with an
unconditional `boost_factor(..)` leaves all 593 rows green, because every row for a non-Pig,
non-Strider kind has `boosting == false` and `boost_factor(false)` is exactly `1.0`. The flag is
therefore kept on Mojang's word (only `Pig` and `Strider` carry `ItemBasedSteering`), not on a
row. Whoever wires mounts into the world model should add the row that decides it — a horse with
`boosting = true`.

## The riskiest thing I touched

`BASES` is indexed by `kind as usize`, so the table's order *is* the enum's declaration order
(documented on the const). A `MountKind` variant inserted in the middle would silently re-map
every row, and only `camel attr` and the speed rows would catch it. The alternative — a `match`
per lookup — costs the branch this fold removed, so I kept the dense array.

## What another lane should own

- **Motion.** `mounts.rs` is the ridden layer only: nothing in the law runs a mount's `travel`
  recurrence or calls `ridden_speed` outside the witness. `MountState.velocity`, `.on_ground`,
  `.yaw` are written by the kernels and read by nobody, and `sim` never spawns a mount. This is
  pipeline bottleneck 3 ("the law only the jar tests reach") and it is not a fold.
- **Four dead fields, two of them facts.** `safe_fall_distance`, `fall_damage_multiplier`
  (attribute bases), `gallop_sound_counter` (sound cadence) and `is_jumping` are written by the
  constructor and read nowhere. The first two belong to the fall-damage split
  (`FALL_DAMAGE_MULTIPLIER` is the `LivingEntity` attribute the fall path multiplies by); the
  other two are gates nobody ported. Deleting them is 4 code lines and a decision about whether
  the law keeps unread jar state — not mine to make.
- **`tick_ridden_happy_ghast` carries `let _ = player_pitch * 0.5f32;`** — a statement that
  computes nothing. Either `HappyGhast.tickRidden` also sets `XRot` from the rider's pitch or the
  line is a leftover. The witness passes `pitch = 0.0`, so no row can tell. Left alone.
- **One attribute or two on the ghast?** The table calls the ghast's `0.05` `speed`, but
  `ridden_input_happy_ghast` takes it as `flying_speed` and the witness feeds it
  `m.speed_attribute`. If the jar's 0.05 is `FLYING_SPEED` (a separate attribute instance from
  `MOVEMENT_SPEED`), the row is one column where the jar has two and the fold hid the seam. Not
  measured: I did not read the jar for this lane.
- **The `+0.0` term.** If a later lane makes `speed_attribute` settable to `-0.0` (or grades
  signed zero against the jar), `epsilons.tsv` wants a row for it before anyone argues about it
  again.

# What nature says about the law: the first corpus

`bash oracles/nature/judge-all.sh` (154 scenarios in six families; nature plays them in about a
minute or two). Nature is deterministic: an unsigned copy of the jar runs with `RandomSupport` seeding
from a per-scenario counter instead of the clock, every entity is seeded when first seen (`R` lines),
and two full runs give identical traces. Positions are absolute, so the law plays at nature's origin
(the float grid depends on where a body is). Run of 2026-12-01 on `port/judge`:

| Family | PASS | FAIL | REFUSED | INERT |
|---|---|---|---|---|
| fluid | 20 | 6 | 0 | 0 |
| gravity | 34 | 11 | 0 | 0 |
| piston | 4 | 9 | 0 | 0 |
| redstone | 2 | 7 | 1 | 0 |
| body | 5 | 12 | 3 | 0 |
| chaos | 0 | 40 | 0 | 0 |

INERT means nature changed nothing after tick 0 (the scenario proves nothing); the traced box has a
rim of three cells around the floor, so a flow or a body leaving the floor is still seen. A REFUSED
scenario names what `SimWorld` does not hold (minecarts, primed TNT, items) or the judge cannot play (`cmd`).

## The partings, by cause (each a port gap the game named)

1. **A falling block in water is pushed up by the law.** Nature: gravity only (`vy` −0.3585 at
   tick 11 in `gravel_through_water_column`); the law: +0.1829. Most chaos partings are this one.
2. **No item entities in `SimWorld`.** A broken torch, rail or slab under sand, a door or flower
   in the water's way: nature drops an item, the law makes none.
3. **Redstone components ignore a placed power source.** A redstone block beside a piston, a
   repeater, a comparator or a lamp: nature extends, powers, lights at once; `SimWorld` does not
   (`push_*`, `sticky_*`, `repeater_delay_*`, `torch_and_lamp`, `comparator_subtract`).
4. **Wire shapes are not recomputed on placement** (`torch_clock`: nature's wire connects
   `north=up`, the law's stays `none`).
5. **Water does not spread over bottom slabs or stairs** (`water_on_slabs`, `waterlogged_stairs`).
6. **Concrete powder landing in water turns into the wrong block** (law writes `stone` where nature
   writes `white_concrete`).
7. **A living body is not bounced by slime** (`cow_onto_slime`: nature `vy` +1.1016 at tick 19),
   and **has no water physics** (`cow_into_water` parts at tick 10).
8. **A living body ignores the block under it**: `cow_on_ice` parts at tick 3 on `vx` (nature
   0.3692, law 0.2261): `SimWorld` applies the default friction 0.6, not the ice's 0.98.
   Boats agree (a boat dropped, a boat on water); **a pearl agrees except its yaw**, which the law's
   pearl does not carry.
9. **Suspicious sand does not fall** in the law.
10. **The random (folded):** `SimWorld` drew from a xorshift (the level's, every tick a fluid
    ticked) where the jar draws from a 48-bit LCG per level and per body, and only on its own branch.
    The law now holds the jar's generator (`math::JavaRandom`, every draw bit for bit against
    `oracles/nature/RandomOracle.java`'s rows, `consumeCount` as an O(log k) jump) at the jar's
    places. The `random` family (96 anvils at near-even odds, wide seeds): nature chips 44, the law
    with nature's seeds agrees on 96; the control, the law on its own seed, parts on exactly 44. Small
    seeds never test a roll: `java.util.Random`'s first `nextFloat` is about 0.73 for every one.
11. **Mob AI**: a cow's first stroll (`cow_drop_3`, tick 30) — the law's living body has no AI.

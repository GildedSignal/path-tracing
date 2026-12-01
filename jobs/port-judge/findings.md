# What nature says about the law: the first corpus

`bash oracles/nature/judge-all.sh` (154 scenarios in six families; nature plays them in about a
minute, 0.17 ms per server tick). First run, 2026-12-01, on `port/judge`:

| Family | PASS | FAIL | REFUSED | INERT |
|---|---|---|---|---|
| fluid | 18 | 6 | 0 | 2 |
| gravity | 32 | 13 | 0 | 0 |
| piston | 4 | 9 | 0 | 0 |
| redstone | 2 | 7 | 1 | 0 |
| body | 4 | 10 | 6 | 0 |
| chaos | 0 | 40 | 0 | 0 |

INERT means nature changed nothing after tick 0 (the scenario proves nothing; `water_corner` and
`lava_corner` are suspects for the harness, not the law). A REFUSED scenario names what the judge
cannot play on the law yet (boats, pearls, minecarts, primed TNT, items, `cmd`).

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
8. **Friction on ice parts in the last bits** (`cow_on_ice`, tick 3: `x` ends `…a800` in nature,
   `…a512` in the law): an operation order, since the law aims at bit-exact.
9. **Suspicious sand does not fall** in the law.
10. **An anvil's chipping roll is not nature's** (`anvil_h16`): the law's random stream is not the
    server's `RandomSource`; random mechanics need the jar's generators and its seeding.
11. **Mob AI**: a cow's first stroll (`cow_drop_3`, tick 30) — the law's living body has no AI.

# shrink

shrink: 18 groups; median scenario 6 -> 4 lines; nature runs per shrink median 61; all signatures kept: yes

`oracles/nature/shrink.sh <scenario>`: delta debugging over a scenario's lines (a half, a quarter, an eighth, then single lines; then each `fill` cut along its longest axis down to a piece), `box` and `ticks` held as the frame, then `ticks` down to the parting's tick plus a few. The signature is `queue.sh`'s rule **copied verbatim** (queue.sh is not this lane's to edit): the first parting with numbers, coordinates and parenthesised states replaced. A candidate is kept only when nature and the law, judged fresh, hand that signature back; the `<name>-min.txt` header repeats it, so queue v1 can point a group at its representative. The gate's 18 are the queue's 18 groups as of 16:05 today (11 open, 6 claimed, 1 done), one scenario each, 4 at a time, 34 min wall.

| group | source | lines | blocks | shrunk | lines | blocks | nature runs |
|---|---|---|---|---|---|---|---|
| afb57cf0a70e | box_01 | 290 | 542 | box_01-min | 4 | 2 | 240 |
| 1625aa4af55d | minecart_on_rail | 19 | 270 | minecart_on_rail-min | 3 | 0 | 111 |
| bf3a6ec05701 | torch_clock | 10 | 262 | torch_clock-min | 8 | 7 | 116 |
| cc90aebaed35 | comparator_subtract | 9 | 261 | comparator_subtract-min | 6 | 67 | 66 |
| a8ae3eb0437d | repeater_delay_1 | 8 | 260 | repeater_delay_1-min | 5 | 3 | 91 |
| 972e925544e3 | concrete_powder_into_water | 7 | 1100 | concrete_powder_into_water-min | 4 | 2 | 73 |
| 185ec4fd12f8 | torch_and_lamp | 6 | 258 | torch_and_lamp-min | 4 | 2 | 27 |
| 1c9a2182b789 | water_on_slabs | 6 | 513 | water_on_slabs-min | 4 | 2 | 61 |
| 696b600f49f4 | gravel_through_water_column | 6 | 269 | gravel_through_water_column-min | 5 | 3 | 112 |
| 8ec71d5c10f8 | cow_on_soul_sand | 6 | 512 | cow_on_soul_sand-min | 4 | 1 | 61 |
| b4ef03e333d1 | sand_onto_rail | 6 | 258 | sand_onto_rail-min | 5 | 3 | 63 |
| b3a416fa737a | tnt_primed | 6 | 499 | tnt_primed-min | 3 | 0 | 38 |
| ca7f50b319f9 | item_on_ice | 6 | 512 | item_on_ice-min | 3 | 0 | 38 |
| 2679b992d062 | cow_drop_3 | 5 | 256 | cow_drop_3-min | 3 | 0 | 23 |
| 205af4d4a8c6 | pearl_throw | 5 | 256 | pearl_throw-min | 3 | 0 | 23 |
| 44dad2295694 | pig_drop_3 | 5 | 256 | pig_drop_3-min | 3 | 0 | 23 |
| 25ecfdc8813c | suspicious_sand_h1 | 5 | 257 | suspicious_sand_h1-min | 3 | 1 | 23 |
| b1d3921df7cb | zombie_drop_3 | 5 | 256 | zombie_drop_3-min | 3 | 0 | 23 |

Totals: 410 lines to 73, 6797 blocks to 93, 1212 nature runs. Every shrunk scenario was judged fresh against its source's signature (`18 / 18` kept), and each source's fresh signature equals its queue group's, so a group and its representative agree by the queue's own rule. `judge.sh shrunk --accept`: `refused 3, fail 15; rose 0, fell 0`.

- The 290-line chaos box is four lines: `set 2 3 6 sand` and `set 2 4 6 torch` at `ticks 2`; the level's random draws in nature and never in the law. The three REFUSED groups (tnt, minecart, `op cmd`) shrink to the one op with the frame: nothing to play, one law row to write.
- torch_clock is the least reduced (10 -> 8 lines): the ring is all load-bearing.
- The cost is the **round**, not the candidate: a nature call pays a JVM and a world (about 13 s) whatever runs in it, then about 0.7 s a candidate; box_01 took 12 rounds. `pool`'s fixed regions turn the candidate into milliseconds and this into seconds.
- `oracles/nature/verdicts.txt` gained the 18 rows and no existing row moved; the integrator can drop that hunk and re-accept.

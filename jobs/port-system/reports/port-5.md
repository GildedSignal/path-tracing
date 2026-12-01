port-5: tasks closed 2 of claimed 2 (4f7e6e11a737, the wall beside a gate; 052b6e2e0e96, the plate a `set` pressed); PASS 276 -> 289 on the merge, rose 13, fell 0, and two rows FAIL -> INERT (the plate written pressed: nature never moves it now that the law does not either); ratchet ok; law +175 -13 lines; `cargo test --release` green on the merge; returned: 797a9f844680 (the item body's lateral motion, a family this lane is not porting); b3 still held: `summon tnt` and `summon end_crystal` have no row in the judge's `op`, so `tnt_primed`, `minecart_on_rail`, `nether_bed` and the two crystal rows stay REFUSED until the integrator lands a `Held::Tnt`, a `Held::Minecart` and a `Held::EndCrystal`.

## This session in the order it happened

1. **The gate was already green** on the branch the queue left me: `judge.sh` over 375
   scenarios, PASS 276 REFUSED 21 FAIL 78, rose 0, fell 0.
2. **Build b3's step 0 is still the judge's**, unchanged from the last session: `Held` in
   `engine/law/src/bin/judge.rs` has no TNT and no minecart and its `summon` arm refuses both, and
   `judge.rs` is in the recipe's *Never* list. So b3 waits on the integrator; the wall work below
   is the next thing the queue's control showed (`4f7e6e11a737`, two scenarios, one mechanism).
3. **The wall's own row** — `WallBlock.updateShape` had no law at all (`jobs/yarn-ball/coverage.md`
   named it: "the wall's own connection is a gap"). It is the fence's row plus three terms, read
   off 26.2's bytecode:

   | jar method | what the law now reads |
   |---|---|
   | `WallBlock.connectsTo` | any wall (`#walls`, any family), a full face `cannotAttach` does not except, `IronBarsBlock` (bars and panes), a fence gate across the change |
   | `makeWallState` | `low`, or `tall` where the cell above's DOWN face covers the arm |
   | `shouldRaisePost` | a wall above that keeps its post, a lone cell, an uneven junction, a straight run of `tall` arms, and otherwise the above cell covering the post's square (`WALL_POST_OVERRIDE` or a full face) |

   The gate rule and the exception list moved to `gate_across` and `cannot_attach`, which the
   fence and the wall now both read; `IronBarsBlock.attachsTo` is the wall's row without the gate,
   so the panes got their side row in the same shape (`bars_side_after`).

4. **Judged** by `oracles/nature/scenarios/wall/` (seven) and `scenarios/bars/` (three):
   `fence_gate_in_wall` and `fence_gate_in_wall-min` rose from FAIL (the queue's task, closed), and
   `wall_beside_bars` named the panes' row, which is the second commit.

5. **The queue's next shape row: a sensor is not armed by a write** (`052b6e2e0e96`,
   `w7-10-min`). A `polished_blackstone_pressure_plate[powered=true]` set in the air stayed
   unchanged in nature forever and fell in the law at tick 20: `on_place` armed the row's crossing
   on any write, so a scenario's `set` looked like a press. `PressurePlateBlock`, `ButtonBlock`,
   `TripwireBlock` and `TripwireHookBlock` have no `onPlace` -- their tick is `checkPressed`'s, at
   `scheduleTick(pos, this, getPressedTime())` -- so the arm moved to `sensor_input`, where the
   rule that presses writes the field, and `on_place` no longer arms a sensor. Judged by the two
   `w7-10` worlds: both go FAIL -> INERT (nature moves nothing, and now the law does not either).
   My own `sensor_set_pressed` (a plate, a button and a tripwire hook written pressed, 40 ticks)
   reached INERT in the same run and was dropped rather than kept as a row that proves nothing.

## Leads, found and not taken

- **A press that is not a write.** The release a body's press owes is unjudged: the only scenario
  that puts a body on a plate (`pig` in the plate's cell) parts first on the pig's own random
  (`0ccc5ec619cd`, b2's mob tick), so `sensor_input`'s arm is exercised by no row yet. A body with
  no AI in the cell -- an item or an arrow on a wooden plate -- is the scenario to write.

- **A partial cover over an arm.** `makeWallState` asks `isCovered(above's DOWN face,
  TEST_SHAPES_WALL[side])`, whose test strip is 2 wide and runs to 9/16 -- so a wall standing on a
  wall's own arm goes `tall` and a stair's step over an arm can go `low`. The law reads the whole
  face (`sturdy_faces`' DOWN bit, `SupportType.FULL`), which is exact for a full block, a slab or a
  stair's bottom and wrong only where the above shape is narrower than the strip. `wall_above_arm`
  is the scenario that would settle it.
- **The post's own square.** `isCovered(aboveDown, TEST_SHAPE_POST)` is a 2x2 post test; the law
  reads a full face, so a `moving_piston` above (a mask the jar will not answer without a world)
  reads as no post. Nothing judges it today.
- **`getStateForPlacement`** of a wall reads `connectsTo` for its four sides the way `updateShape`
  does; `place.rs` still writes the default state, so a wall placed by the bot has no arms until a
  neighbour changes. Nothing in the corpus places a wall through a player yet.

port-5: tasks closed 0 of claimed 13 (every one returned with the build, lane or file it needed); PASS 299 -> 318 (rose 19, fell 0), ratchet ok; law +675 -133 (the merge's lines, and one shape block where port/judge read two); family 1 claimed: its environment half now judged, `damage_drown` PASS, `damage_in_fire` and `damage_in_lava` name one shared draw in the hurt path plus the fire block's own age tick; b3 still waits on the judge's `summon` arm (b4).

## This session in the order it happened

1. **The merge waited for a hand.** `port/judge` had 38 commits and both lanes had ported the
   fence/bars/wall shape block twice: mine reads `fence_side_after`, `bars_side_after` and
   `wall_shape_after` through `gate_across` and `cannot_attach`, with `tall` arms and a post;
   port/judge's `cross_side_after` folds the fence and the bars into one arm that writes `low` and
   nothing else. Mine is the successor, so the merge keeps it and keeps port/judge's own new rows
   (`SurviveRule::FloorIn`, `SUPPORTS_VEGETATION`, `reasks_survival_on` — a flower stands on dirt
   and pops off stone). Three scenarios had two homes (mine in `bars/` and `wall/`, the connect
   lane's in `connect/`): the name is the baseline's key, so the connect lane's copies stayed and
   mine went. Gate on the merge: PASS 299 -> 317, fell 0; `cargo test --release` green.

2. **The queue has nothing a port lane can close.** Thirteen claims, thirteen returns, each with
   the thing it waits on: the mob tick (b2, port-4), the item body (b1, port-2), fluid and the
   pearl (family 0, port-13), the judge's verbs (`attack`, `use`, `use_on`, `damage`, `effect`,
   `time set`, `summon end_crystal`, the arena, and the body it adopts after the world removed it),
   the harness's pinned player (`player_walk`, `player_fall`: a server player's position is its
   client's), and the effect book (`player_hunger`: the hunger effect's `0.005*(amplifier+1)` a
   tick with no field to land in). Two chaoses (`box_07`, `box_37`) are a body the judge adopts and
   two draws at a landing with no small scenario to name either.

3. **Family 1, claimed: `damage received`.** Its mitigation half (armour, toughness, protection,
   the window, the higher-hit override) needs the judge's `damage` arm to call `core::hurt` — today
   it writes `state.health` straight, and the law's chain sits unread. Its *environment* half needs
   nothing: `core::server_tick` runs `env_damage::ask` itself, so a scenario can hurt a player with
   the world. Four rows, three kept:

   | row | nature's answer |
   |---|---|
   | `damage_drown` | **PASS** over 420 ticks: the air clock, the two a window, and the food the hurt costs are the law's already |
   | `damage_in_fire` | the level's random one draw short at tick 1; the fire block `age=1` at tick 31 where the law leaves the cell still; the in-fire hit's 0.1 exhaustion landing one hit late |
   | `damage_in_lava` | the player's random one draw short at tick 1 — the **same** draw `player_totem_lethal` is short of, so the queue's signature groups them: one draw in the hurt path, not the lava's |
   | `damage_cactus` | dropped: its first parting is the player's `y` (nature pins the body, the law's push-out moves it), which is the harness's, not a law row |

## Leads, found and not taken

- **One draw in the hurt path.** `damage_in_lava` and `player_totem_lethal` both take one LCG step
  fewer than nature on the body's own random at the tick it is hurt, so one call in the jar's hurt
  chain draws once and the law draws none. `LivingEntity.getVoicePitch` is two (`nextFloat` twice),
  so it is not the hurt sound's pitch alone; the seed and the state after the step are in nature's
  cache, and the replay against `math::JavaRandom` names the call. Three rows close together.
- **The fire block's own age.** A `set` fire cell in nature ages at tick 31 and the law's never
  schedules the tick: `FireBlock.tick`'s `AGE` bump and whatever scheduled it from a `set` (no
  `onPlace`, so it is not the placement).
- **`Effect` still has no home in the law's body.** Four returned tasks and `player_hunger` all end
  at the same wall: `active_effects[…]` is unjudged because nothing holds one. It is b4's `effect
  give` and family 7's book.
- **`HurtTime` and `Fire` are unjudged paths that would catch what these rows only infer.** Both
  are in the law (`s.hurt_time`'s row, `s.fire`) and neither is printed by the judge's `state_of`.
- **The wall's partial cover.** `makeWallState`'s `tall` asks `isCovered(above's DOWN face,
  TEST_SHAPES_WALL[side])`, a 2-wide strip to 9/16; the law reads the whole face. `wall_above_arm`
  is still the scenario that would settle it, and `getStateForPlacement` of a wall still writes the
  default state in `place.rs`.

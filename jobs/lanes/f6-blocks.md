# Lane f6-blocks: findings on the seven Nature targets

Each target was run through `judge.sh`, the parting read, and the 26.2 jar disassembled
(`javap -p -c` on `D:/path-tracing-lab/server/versions/26.2/server-26.2.jar`) for the
responsible method. None of the seven yielded to a compact exact port inside this lane's
scope; what each needs is named below.

## cow_under_anvil — knockback and death loot on a falling block's hit

**Parting:** tick 34 on `vx`: nature `0.39305088663125853`, law `0`. Two `item#t34` bodies
nature has and the law never made.

**What the jar does** (`FallingBlockEntity.causeFallDamage` → `LivingEntity.hurtServer`):
the anvil's damage type (`falling_anvil`) is not in `#no_knockback` (checked
`data/minecraft/tags/damage_type/no_knockback.json` in the jar), so a landed hit takes
`dealDefaultKnockback` (@367): strength `0.4f` widened, direction
`getSourcePosition() - getX/getZ` (the falling block's post-move position less the body's).
When the anvil lands directly on the cow the direction degenerates (`x²+z² < 1e-5`) and
`knockback`'s retry loop draws four `nextDouble` on the body's own random per iteration.
The hurt sound's two `nextFloat` (`getVoicePitch`) come *after* the knockback (@395/418 vs
@367), and `die`'s `dropAllDeathLoot` after the sound (@405).

**What the law has:** `combat::living_knockback` matches the jar's `knockback` exactly,
and `bury`/`death_loot` hold the cow's drops. But `tick_falling_blocks` calls
`apply_living_hurt` which applies only damage + two cosmetic draws — no knockback, and
`bury` is called only from the living pass, which a body killed by a falling block (ticks
before the living pass) never reaches.

**What was tried:** adding a `knockback: Option<(f64, f64)>` parameter to
`apply_living_hurt`, applied after damage and before the cosmetic draws (the jar's order),
passing `Some((fb.pos.x - body_pos.x, fb.pos.z - body_pos.z))` from `tick_falling_blocks`
and `Some((-motion.x, -motion.z))` from `hurt_by_projectile`, moving `bury` into
`apply_living_hurt` (and the pearl-landing path), and removing the living pass's `bury`.
This built clean, `fell 0`, and moved the law's `vx` from `0` to `0.198` — but nature has
`0.393`. The residual gap is the cow's *own random state* at tick 34: the degenerate
knockback loop reads it, and the cow's AI has drawn a different number of LCG steps from
its random over the 34 ticks it stood before the anvil landed (the same divergence
`shulker_box_lid_lifts_cow` shows at tick 6: "the law took 3 LCG steps fewer"). The
knockback and loot wiring is correct; the scenario cannot pass until the cow's ambient/AI
draw schedule matches the jar's. That schedule is `mob.rs`'s, outside this lane's scope.

## shulker_box_lid_lifts_cow — `cmd summon` runs `Mob.finalizeSpawn`

**Parting:** level random at tick 5 (law 7 LCG steps fewer), cow's random at tick 6 (law 3
fewer). The shulker mechanism itself — `shulker_can_open`, `tick_animation`,
`shulker_entity_push_vector`, the sweep push in `tick_shulker_boxes` — is fully wired in
`sim.rs` (@8870-8910, @4550+); the scenario comment's "refused at the build's first `set`"
is outdated.

**What the jar does:** `SummonCommand.createEntity` calls `Mob.finalizeSpawn` for a mob
(unlike the scenario's `at T summon` op, which does not). For a cow the chain is
`AgeableMob.finalizeSpawn` → `Mob.finalizeSpawn`:
- `AgeableMob` creates `AgeableMobGroupData(true)` with `groupSize = 0`; the baby roll
  (`nextFloat() < 0.05`) is skipped because `getGroupSize() <= 0`.
- `Mob.finalizeSpawn` draws `random.triangle(0.0, 0.11485)` on the `FOLLOW_RANGE`
  attribute (2 `nextDouble` = 4 LCG steps on `LegacyRandomSource`) and `nextFloat() < 0.05`
  for `setLeftHanded` (1 step) — 5 steps accounted, 7 measured. The remaining 2 are not
  located; they are somewhere in `EntityType.loadEntityRecursive`'s create/load path.

**What's needed:** a `finalize_spawn` row in the law (the triangle draw, the left-handed
roll, and the attribute modifier they set — the modifier changes the cow's follow range,
which its AI reads), called from the `cmd summon` path in `judge.rs` only (the `at T summon`
op must not draw). This touches `judge.rs`, which the lane scope allows only when a target
is blocked by the harness — this one is: the judge plays `cmd summon` and `at T summon`
through the same `summon_body` with no spawn-reason distinction. The cow's own 3-step
divergence at tick 6 is the same AI-schedule gap as `cow_under_anvil`.

## shulker_bullet_levitate — levitation effect and its kinematics

**Parting:** pig `x` at tick 7: nature `12296.99765625596`, law `12296.90000000596`.

**What the jar does:** `ShulkerBullet.onHitEntity` hurts for 4 and adds
`MobEffectInstance(LEVITATION, 200)`. `LivingEntity.travelInAir` reads `LEVITATION`:
`(0.05 * (amplifier + 1) - vy) * 0.2` added to `vy`, gravity skipped, fall distance reset.
The lift changes the pig's trajectory, which is the `x` parting.

**What the law has:** `tick_bullets` applies the damage via `hurt_by_projectile` but the
comment at `sim.rs:6597` names the gap: "The levitation `onHitEntity` leaves is an effect,
and the law's bodies hold none." `effects.rs`'s `EffectKind` has no `Levitation` row, and
no mob body carries an effect book. Porting this needs the effect row, the effect book on
`SimLivingEntity`, and the `travelInAir` levitation arm — a compact but three-file change.

## cow_fling-min — one-tick landing difference in free fall

**Parting:** tick 55 on `x`: nature `30733.444120212545`, law `30733.43859335373` — the
law's tick-55 `x` equals nature's tick-54 `x`. The cow (summoned at `y=1` with
`(0.9, 0.6, -0.2)`, no floor) lands on the bedrock at `y=-60` one tick later in the law
than in nature. `cow_fling.txt` (same summon, stone floor, `seed 1`) passes; the min
version's 61-block fall accumulates a sub-ulp difference in the living-body travel
integration (`basis::body::travel_in`) that shifts the landing tick. The cow's AI random
divergence (above) may also contribute. Not located to a single operation; needs a
tick-by-tick bit comparison of the fall integration against the jar.

## furnace_lit_then_dark — blocked by the harness

**Parting:** tick 1, cell `(0,1,0)`: nature `furnace[lit=true]`, law unchanged.

The scenario fills the furnace slots with `at 1 cmd data merge block ~x 1 ~z {Items:[...]}`.
`judge.rs:564-577` plays `data merge block` but writes nothing: "the law holds no block
entity, so the command is played, the law holds nothing." The furnace never receives its
fuel and input, so `AbstractFurnaceBlockEntity.serverTick` never lights it. Fixing this
needs the judge to parse the NBT and write the slots into a law-side furnace block entity,
plus the `serverTick` lighting rule (`litTimeRemaining` from `getBurnDuration`, cell write
on `wasLit != isLit`). `cooking.rs` holds the counter row; the fuel and cell-write halves
have no caller. This is a harness gap first (the judge declines to write the tags), then a
law gap (no furnace block entity).

## nether_bed_use — bed explosion in a `bed_rule { explodes: true }` dimension

**Parting:** level random at tick 2 (law 3565 LCG steps fewer), 97 cells part (fire
appears), two items spawn, player `vy` differs.

`BedBlock.useWithoutItem` reads `EnvironmentAttributes.BED_RULE`; `the_nether`'s dimension
type has `bed_rule {can_sleep: never, explodes: true}`, so it calls `explodeBed` — a
power-5 blast with fire whose damage source is `badRespawn_point`. The law has `blast.rs`
and `explosion.rs` but no bed-use entry that reads the dimension's bed rule and triggers
the explosion. This is a large missing system (explosion block destruction, fire
placement, entity damage and knockback, item drops from destroyed blocks, and the 3565
level-random draws the blast makes). Outside a compact port.

## sand_onto_rail-min-min — not in this worktree's corpus

The file exists only in another lane's target directory
(`D:/path-tracing-target/judge-w14-levitate-rail/corpus/shrunk/sand_onto_rail-min-min.txt`);
it is named in `oracles/nature/verdicts.txt` as FAIL but no scenario file under
`oracles/nature/scenarios/` generates it here, so `judge.sh` never plays it in this
worktree. The scenario text (from the other lane's copy): a sand placed at `8 8 8` above a
rail at `8 1 8` on a stone cell at `8 0 8`; the parting signature is `item: parts at tick #
on y`. Without the file in this corpus there is nothing to judge.

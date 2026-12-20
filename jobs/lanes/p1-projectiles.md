# Lane p1-projectiles

Goal: make ghast_fireball, blaze_hover_draw, snowball_hurts_blaze, wither_skulls,
shulker_bullet_levitate, spectral_arrow_glow, player_shield_arrow, cmd_effect, then
furnace_lit_then_dark, nether_bed_use, note_block_lever, horse_cow_passenger (and -min twins) PASS.
Worktree `D:/path-tracing-wt/p1-projectiles`, branch `p1-projectiles`. Never push, never `git stash`.

## Rose (committed)

- `ed123fc5` — note block sounds on the rising edge (`redstone::note::sound_draw_owed`,
  `playSeededSound` nextLong on the level random). Bought: note_block_lever.
- `1f4e367d` — `Monster.updateNoActionTime`: the +2 a light-magic value over 0.5f adds ahead of
  `Mob.serverAiStep`'s own +1, the Raider's unconditional two, and `LivingEntity.hurtServer @53-55`
  zeroing the count on every hurt. Bought: blaze_hover_draw, blaze_hover_draw-min, zombie_into_water.
  Full judge after: PASS 580 FAIL 44 INERT 8, rose 4 fell 0; cargo test 70 suites 0 failed.

### The noActionTime mechanism (bytecode-verified 26.2, all offsets first-hand)

- `Monster.aiStep @0-12` = updateSwingTime, updateNoActionTime, super.aiStep().
  `Monster.updateNoActionTime @0-22`: `if (getLightLevelDependentMagicValue() > 0.5f) noActionTime += 2`.
- `Mob.serverAiStep @0-7`: `noActionTime++` first, every tick. So a Monster in light grows 3/tick.
- `RandomStrollGoal.canUse`: hasControllingPassenger gate (unmodeled), forceTrigger gate (unmodeled),
  then `checkNoActionTime && getNoActionTime() >= 100` → return false BEFORE `nextInt(reducedTickDelay(interval))`.
  The law's stroll gate (mob.rs `Rule::Stroll`) already matched; only the growth rate was wrong.
- Light-magic value: `Entity.getLightLevelDependentMagicValue @0-42` (hasChunkAt gate, else 0.0) at
  `BlockPos.containing(x, eyeY, z)` → `LevelReader.getLightLevelDependentMagicValue @0-36`:
  `f = getMaxLocalRawBrightness(pos)/15`, `f3 = f/(4-3f)`, `Mth.lerp(ambientLight, f3, 1.0)` =
  `f3 + ambient*(1-f3)` (`Mth.lerp(a,b,c)` = `b + a*(c-b)`). Brightness =
  `LevelLightEngine.getRawBrightness` = `max(blockLight, skyLight - skyDarken)`; the law models no
  block light (named in the doc). Overworld ambient 0.0 → magic > 0.5 ⟺ brightness ≥ 13 (the law's
  DAYLIGHT constant already encoded this). Dimension `ambient_light`: overworld 0.0, nether 0.1,
  end 0.25 (jar dimension_type JSONs) — now `DimensionSurface::ambient_light`.
- Kind overrides of the magic value (constant 1.0f): Blaze, Vex, MagmaCube (SulfurCube per earlier
  notes). Hierarchy (javap-verified): of the 17 scheduled kinds the Monsters are zombie, skeleton,
  creeper, enderman, blaze, witch; cube mobs extend AgeableMob, ghast/phantom extend Mob, iron golem
  extends AbstractGolem→PathfinderMob, animals/villager extend AgeableMob.
- `Raider.updateNoActionTime @0-10`: `noActionTime += 2` UNCONDITIONALLY (witch's chain dispatches
  here). `Raider.aiStep @120-122` zeroes the count while the target is a player or iron golem
  (named in the WITCH row doc, not landed — no schedule holds such a target).
- `LivingEntity.hurtServer @53-55`: `noActionTime = 0` on every hurt past the first gates
  (isInvulnerableTo / isDeadOrDying / IS_FIRE+fire_resistance), BEFORE the invulnerable-frames
  refusal — so a body hurt every tick (lava, fire) never accumulates the count. Wired in
  `SimWorld::apply_living_hurt` (the one hurt funnel) before the invuln early-return.
- `Mob.checkDespawn` also writes noActionTime (persistence required → 0; player within
  noDespawnDistance → 0; >600 && nextInt(800)==0 && far → discard) — not landed; no scenario has a
  player near a mob or a persistent mob.
- Law shape: `Row::no_action_boost` (`NoActionBoost::{None, Monster, Raider}`) + `Row::light_magic`
  (`Option<f32>`, blaze Some(1.0)) + `Senses::light` (computed in sim.rs `think()` from
  `sky_level(eye) - sky_darken(day_time)` over `dimension.ambient_light`) + the match in
  `Mob::think_inner` before `self.ai(...)`. `Mob::tick`/`Mob::idle` (the run_mob_turn steered path)
  run no aiStep chain and take no arm — named in the think_inner comment.
- Proof method that worked: count LCG steps between consecutive E-line random fields (awk fields
  2 and 14) in nature vs law traces; the stroll gate's skip shows as one fewer step on whole
  (odd) ticks. Nature's blaze trace reproduced exactly by a TypeScript LCG simulator with +3/tick
  and the gate skipping the draw at noActionTime ≥ 100 (first visible skip t35; t34 is off-parity).

## Left (exact first partings at 1f4e367d)

- cmd_effect: cow random parts t1, law 27 fewer (nature d7b8e3053cc3, law a5d2aa5f3b16) — effect
  book on mob bodies + poison application chain (player has `effect_book`; judge's `effect give`
  on mobs plays-and-holds-nothing). cmd_effect-min PASS.
- shulker_bullet_levitate: pig x parts t7 (nature 12296.99765625596 vs law 12296.90000000596) —
  levitation effect (Motion) + knockback parity; bullet hurt itself wired. -min PASS.
- spectral_arrow_glow: cow random parts t9, law 28 fewer — PanicGoal after arrow hurt
  (`minecraft:arrow` ∈ `#minecraft:panic_causes`; f4 lane notes in jobs/lanes/f4-projectiles.md).
  -min/-min-min PASS.
- snowball_hurts_blaze: blaze y parts t4 (nature 1.6434288163842203 vs law 1.6359840156469347) —
  blaze hover movement + HurtByTargetGoal + BlazeAttackGoal after the t2 hurt. NOTE: `Blaze.aiStep
  @0-34` also applies the falling brake `deltaMovement.multiply(1.0, 0.6, 1.0)` when `!onGround &&
  vy < 0` — the BLAZE row's `fall_scale` is still 1.0 (the chicken's 0.6 is modeled; the blaze's
  is not). -min PASS.
- player_shield_arrow: level random parts t29 (law 1 fewer); arrow#t28 nature-only (skeleton never
  shoots — `cmd item replace` holds nothing); player vx t29. -min PASS.
- furnace_lit_then_dark: cells part t1, (0,1,0) nature furnace[lit=true] — judge's
  `data merge block` parses-and-discards; cooking.rs holds the counter row with no caller.
- nether_bed_use: level random parts t2 (law 3565 fewer), 97 fire cells t2, item#t2 nature-only —
  `BedBlock.useWithoutItem` → `explodeBed` (power-5, fire, badRespawnPointExplosion) unwired;
  explosion machinery exists (blast.rs/explosion.rs/tnt.rs).
- horse_cow_passenger(+min): cow nature-only (judge's summon ignores `Passengers` NBT); horse
  random parts t1, law 35 fewer (horse has no schedule in mob.rs `schedule()`).
- ghast_fireball(+min): level random parts t75/t54 (law ~1430 fewer); fireball#t56/t38 nature-only;
  6 fire cells t75. Needs GhastShootFireballGoal + fireball body (new EntityKind — `tick_entity`
  is never-touch; likely blocked this lane).
- wither_skulls(+min): level random parts t30/t28 (law ~1390 fewer); wither_skull bodies
  nature-only; player vx t30/t28; item#t80. Needs full WitherBoss AI — likely blocked.

## Environment reminders

- Build: `CARGO_BUILD_JOBS=8 CARGO_TARGET_DIR=D:/path-tracing-target/p1-projectiles cargo build
  --release --manifest-path engine/law/Cargo.toml --bin judge` (~1m30s warm).
- Commits MUST run via a background process (`tools.process.start`) — the pre-commit hook exceeds
  the 120s shell limit; write the message to a file, `git commit -F <file>`.
- Law trace dump: `D:/path-tracing-target/p1-projectiles/release/judge.exe <scenario.txt>
  <nature.trace> --print` (law trace → stderr). Nature traces cached in
  `D:/path-tracing-target/nature-cache/`; scenario→trace map in
  `D:/path-tracing-target/judge-p1-projectiles-26.2/list.txt`. Generated corpus scenarios live
  under `D:/path-tracing-target/judge-p1-projectiles-26.2/corpus/` (corpus.pl regenerates them).
- Bytecode: `"/d/path-tracing-deps/data/java/java-runtime-epsilon/bin/javap.exe" -c -p -classpath
  "D:/path-tracing-target/p1-projectiles/jar" <binary.name>` (26.2 jar extracted there; note 26.2
  packages: animal/cow/Cow, monster/zombie/Zombie, monster/cubemob/..., raid/Raider,
  monster/PatrollingMonster, npc/villager/AbstractVillager).
- E-line fields (awk 1-based): `E t n kind x y z vx vy vz yaw ground removed random` → random =
  field 14; positions are hex f64 bits; nature runs scenarios at a world x-offset (the verdict's
  @pos shows nature's raw coordinates; the judge subtracts the offset when comparing).

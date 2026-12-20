# Lane g3-orbs-tnt-weather — findings

Scope: make the n1 orb, TNT and weather scenarios PASS on the k1-chunk-tick base.
Worktree `D:/path-tracing-wt/g3-orbs-tnt-weather` (branch `g3-orbs-tnt-weather`). Never pushed.
Gate at commit 9393c03a: `bash oracles/nature/judge.sh` → fell 0, rose 5, PASS 552, INERT 8, FAIL 60;
`cargo test --release` (engine/law) → 813 passed, 0 failed.

## What rose (5)

| scenario | mechanic wired |
|---|---|
| rain_puts_out_fire.txt | weather as level state: `/weather` writes `Sky` (`WeatherCommand` → `setWeatherParameters`), `advanceWeatherCycle` ramps the levels 0.01/tick at the tick head even with `advance_weather` false, `isRaining` = rainLevel > 0.2; `FireBlock.tick`'s rain gate (`infiniburn_below` + `isRaining` + sky sight + `rain_puts_out` draw) and `checkBurnOut`'s gate before the rung draw |
| thunder_start_fire.txt | `tickThunder` gated on the sky levels (`isThundering` = thunderLevel·rainLevel > 0.9), lightning fire placement |
| tnt_redstone_prime.txt | `TntBlock.onPlace`/`neighborChanged` priming → `prime_tnt`: the block-prime `PrimedTnt` constructor's one level-`nextDouble` push (`tnt::prime_push`, angle × 2πf, −sin·0.02 / 0.2f / −cos·0.02), fuse 80, then `removeBlock` |
| tnt_fuse_blast.txt | `ServerExplosion.hurtEntities`: box = center ± (diameter+1) floored, `getSeenPercent` exposure, damage via `hurt_living`, knockback impulse via `explosion_entity_effect` + `blast::misses`; **plus dead-body movement** (below) |
| cow_fling-min.txt | the same dead-body movement wire (a killed body keeps coasting) |

## Mechanisms wired (all jar-cited in the code)

- **Weather as level state** (`weather.rs`, `sim.rs`, `fire.rs`, `bin/judge.rs`): `WeatherVerb` +
  `Sky::set_weather`; the sim's `raining`/`thundering` bools became `sky: weather::Sky`;
  `advance_weather` flag (judge boots it false, matching the harness); `is_raining_at` wires
  `Level.precipitationAt` through the existing `mob::sky_level` sight wire; farmland's random tick
  folded onto the same wire.
- **Dead bodies keep moving** (`sim.rs` `tick_living`): the jar's `LivingEntity.tick` calls `aiStep`
  for any non-removed body; `aiStep`'s `isImmobile()` — which *is* `isDeadOrDying` — zeroes the input
  and skips `serverAiStep`, but the small-motion drop, the move and `pushEntities` still run, and
  `baseTick`'s tail runs `hurtTime--`/`invulnerableTime--`/`tickDeath` whatever the health. The law's
  dead arm now runs the death clock (removal at 20 returns before the move, as the jar's removed body
  never reaches `aiStep`), then flows through the shared path with `mind_idx` forced to `None`
  (zero input, body's own velocity, no AI draws) — one mechanism, no second path. Verified against
  nature: the tnt_fuse_blast cow coasts +0.5776x at t81, lands t86, stops at t94 (drop under 0.003),
  random constant, removed during t100.
- **Death loot at the kill**: `bury` moved into `apply_living_hurt`'s health==0 transition (die()
  drops where the body stands on the turn its health ran out).
- **Per-kind max health** (`mob.rs`, `sim.rs`): `mob::Row` now reads the census's `max_health`
  column (`Attributes.MAX_HEALTH`; `LivingEntity.<init>` starts the body at `getMaxHealth()`), and
  `SimLivingEntity::of_kind` starts the body at it — the cow at 10, not the old flat 20. This was the
  root blocker for xp_orb's kill: with 20 the `/damage 9` left 11 and one bare-hand hit could not
  kill, so no death, no drops, no orb. `JUDGE_MODEL=health` now matches nature at tick 0.

## What is left

**xp_orb_player_kill.txt — FAIL** (the only one of the lane's five targets still failing).
Exact first partings, from the final `judge.sh` verdicts:

1. `the level's random parts at tick 25: the law took 2 LCG steps fewer than nature (nature
   1eb549eaceb, law 9cc0b1031489)` — the orb award's level-random draws
   (`LivingEntity.dropExperience` → `ExperienceOrb.award`); no orb body exists to draw them.
2. `cow#t0@14345.5,1,8.5: parts at tick 25 on x: nature 14345.90000000596 (40cc04f333334000) law
   14345.5 (40cc04c000000000)` — the melee hurt knockback is unwired (spec below).
3. `experience_orb#t25@14345.290030708808,1.113985832669288,8.60541102406623: nature has it, the law
   never made it` — the `experience_orb` body row itself.
4. `player#t0@14344.5,1,8.5: its random parts at tick 25: the law took 1 LCG steps fewer than nature
   (nature 1eb3311687e9, law 9cc0b1031496)` — nature's player gains `XpTotal 1` at t25 (the orb is
   picked up the same tick it spawns, one block away); the pickup draw belongs to the orb mechanism.

The kill's **item drops now work** (the n1 note's "item drops nature-only" parting is gone): the
health row lets the hit kill, and `bury` drops leather + beef at the kill.

### Blocker 1: the orb body is the o1-one-body lane's fold

`ExperienceOrb` needs a body kind on the one entity walk — `tick_entity` dispatch, `EntityKind`,
storage, and judge.rs `Held`/`adopt`/`entity_line` — all inside this lane's never-touch list (the
entity walk and the body accessors, owned by the active o1-one-body worktree). `experience.rs`
exists but is witness-only. Not attempted here; the award/merge/follow/pickup mechanics
(`LivingEntity.dropExperience`, `ExperienceOrb.award`) should be wired by the lane that lands the
body row.

### Blocker 2: the melee hurt knockback — spec for the next lane (jar-cited, verified)

`LivingEntity.hurtServer` @352-367 calls `dealDefaultKnockback(source, amount, flag)` for every
landed hurt whose damage type is not `NO_KNOCKBACK`. `dealDefaultKnockback` @3110: a projectile
source takes `calculateHorizontalHurtKnockbackDirection` negated (the law wires this in
`hurt_by_projectile`); **any other source with a position takes direction = source position − body
position** (a player swing: the attacker's feet), then `knockback(0.4f widened, dx, dz, …)`.
`knockback` @4039: strength × (1 − KNOCKBACK_RESISTANCE); a degenerate direction (x²+z² < 1e-5)
draws four `nextDouble`s and retries; otherwise impulse = `old/2 − normalize(dir)·strength` with
y = `min(0.4, old.y/2 + strength)` on ground. `SimWorld::attack` never applies it (it calls
`apply_living_hurt` directly), and its `causeExtraKnockback` port is gated on `extra_knockback > 0`
(bare hand = 0), so a player melee hit moves nothing in the law.

Verified decomposition, xp_orb t25: nature's impulse is (0.4, 0.36, 0) — x moves +0.4 exactly
(14345.5 → 14345.90000000596) — and nature's E-25 velocity (0.2187, 0.2756, 0) is exactly one
travel tick after it (0.4 × 0.6·0.91 grass friction; (0.36 − 0.08) × 0.98 air drag). The wire:
after `apply_living_hurt` lands, apply `combat::living_knockback` (the one copy) at strength 0.4
with direction (attacker − target) on the target's current velocity, drawing on the target's
random, before the swing's `set_vel` — and compose the swing's extra knockback on the post-hurt
velocity (jar order: hurtServer's knockback first, `Player.attack`'s `causeExtraKnockback` after).

Same gap, pre-existing FAILs outside this lane's targets: `player_zombie_two_hits.txt` (zombie x
parts t1: nature 9.9 vs law 9.5) and `mace_attack_cow.txt` (cow x at t25).

### Open draw: one extra step on the target's random at a melee kill

Nature's cow random takes **3** LCG steps at the t25 melee kill (t24→t25); the law takes **2**
(the sound's two `nextFloat`s in `apply_living_hurt`). The blast kill takes 2 in both (tnt_fuse_blast
passes). Checked and cleared: `Player.attack` (no random calls; `hurtOrSimulate` → `hurtServer`
directly on the server), `causeExtraKnockback` (gated on the knockback param > 0, no draws),
`getKnockback`, `die()` (no draws), `playSecondaryHurtSound` (thorns-only), `makeSound`/
`getVoicePitch` (2 `nextFloat`s, already wired), the knockback jitter (non-degenerate direction
here, no draw). One single-step draw in the melee-kill path on the target's random is still
unfound; until it is, wiring the knockback velocity alone moves the parting from cow x to cow
random without passing the scenario.

## Known gaps of the dead-body wire (no scenario exercises them)

- A dead *flying* body (ghast) moves with `flying = false` (the mind is detached); the jar would run
  `Ghast.travel` → `travelFlying`.
- A dead dragon runs the death clock only (`tick_dragon` skipped) — prior behavior preserved.
- Fire ticks decrement for dead bodies (the shared `Entity.baseTick` fire block runs; the hurt
  no-ops on a dead body, as the jar's `hurt` refuses the dying).
- The knockback-jitter draw order vs the sound draws is only observable on a degenerate direction;
  no scenario has one.

## Notes for the integrator

- `player_zombie_two_hits-min.txt` still PASSes; the full judge after every change here read
  fell 0, so the dead-body and health wires broke nothing.
- The health row change is verdict-neutral on the corpus (PASS 552 before and after) but changes
  what the law *means*: mobs now start at their jar health, so damage outcomes match nature where
  they previously could not.
- o1-one-body (active, same base) does not touch `mob.rs` or `SimLivingEntity::of_kind`; its
  sim.rs fold does not overlap this lane's `tick_living` dead-arm edit beyond the shared file.

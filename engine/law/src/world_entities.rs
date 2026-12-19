//! The seven entities the mob table does not hold (26.2): the dragon's breath cloud, the evoker's
//! fangs, the eye of ender, the firework rocket, the lightning bolt, the lead knot and the snow golem.
//! Read out of `server-26.2.jar` with `javap -p -c -constants`; `Class.method@N` is a bytecode offset
//! in that method. Rows held once elsewhere are used, not copied: a strike's fire count is
//! [`crate::weather::strike_fire_spread`], the rocket's boost [`crate::elytra`]'s, the effects
//! [`crate::effects`]' — whose table is also the register of the instantaneous three. The two that were
//! carried twice are here once: [`Cloud::shrinking`] is the creeper's cloud and `items_law`'s lingering
//! potion's, and [`eye_ends`] and [`eye_survives_roll`] are the flight's one reading of its own clocks.
//!
//! The last half of the file is the behaviour the mob table holds no row for: the cube's hop and split,
//! the ghast's float and charge, the blaze's hover and burst, the enderman's stare and teleports, the
//! villager's day, the creeper's fuse and the piglin's barter — one clock each, in the jar's own order.

use crate::basis::clock::{self, Crossing};
use crate::effects::{EffectKind, MobEffectInstance, TickRule};
use crate::math::{self, JavaRandom, RandomSource};
use crate::weather::Difficulty;
use crate::{Aabb, BlockPos, Vec3};

// ------------------------------------------------------------------ The generators the kinds share

/// A body's box from its position: half-width in x and z, and how far it reaches below and above. An
/// `EntityTypes` `sized(w, h)` row is `below 0`; an `AABB.inflate` of a zero-sized box is the rest.
fn box_at(pos: Vec3, half_wide: f64, below: f64, above: f64) -> Aabb {
    Aabb::ordered(pos.x - half_wide, pos.y - below, pos.z - half_wide,
                  pos.x + half_wide, pos.y + above, pos.z + half_wide)
}

/// `--n <= 0`, the countdown-and-act: the blaze's hover (`Blaze.customServerAiStep@0-14`) and a villager's
/// merchant timer (`Villager.customServerAiStep@53-67`) are this, true when the counter reaches zero. The
/// cube's hop is its mirror image, the count read before it falls (`CubeMobMoveControl.tick@141-152`).
#[inline]
pub fn due(left: &mut i32) -> bool {
    *left -= 1;
    *left <= 0
}

/// `MobEffectInstance.withScaledDuration@387-401` through `mapDuration@403-418` and
/// `lambda$withScaledDuration$0@897-906`: an infinite (`-1`) or spent (`0`) duration comes back unchanged,
/// everything else is `max(Mth.floor(duration * scale), 1)`. The cloud and the potion share the row.
pub use crate::items::scale_effect_duration as scaled_duration;

/// `LivingEntity.aiStep@848-877` over `isSensitiveToWater`: a body sensitive to water, in water or rain,
/// takes a `drown()` of [`WATER_DAMAGE`] and nothing in lava (`Blaze@0`, `EnderMan@0`).
pub fn water_hurt(sensitive: bool, in_water_or_rain: bool) -> Option<f32> {
    (sensitive && in_water_or_rain).then_some(WATER_DAMAGE)
}

/// `LivingEntity.aiStep@872`: the `fconst_1` of that drown.
pub const WATER_DAMAGE: f32 = 1.0;

// --------------------------------------------------------------------- AreaEffectCloud

/// `HEIGHT`, `defineSynchedData@4`'s `3.0f` radius, `serverTick@92`'s `0.5f` floor (under it the cloud
/// discards), `setRadius@18-21`'s `32` cap, `INFINITE_DURATION`, `DEFAULT_LINGERING_DURATION`,
/// `DEFAULT_WAIT_TIME`, `DEFAULT_REAPPLICATION_DELAY` and the fifth of `serverTick@110`.
pub const CLOUD_HEIGHT: f32 = 0.5;
pub const CLOUD_RADIUS: f32 = 3.0;
pub const CLOUD_FLOOR: f32 = 0.5;
pub const CLOUD_RADIUS_CAP: f32 = 32.0;
pub const CLOUD_INFINITE: i32 = -1;
pub const CLOUD_LINGERING: i32 = 600;
pub const CLOUD_WAIT_TIME: i32 = 20;
pub const CLOUD_REAPPLICATION_DELAY: i32 = 20;
pub const CLOUD_SWEEP: i32 = 5;
/// The two numbers both of the jar's spawners set beside the radius and the duration: a `10`-tick wait
/// and the `-0.5` of radius one victim costs.
pub const CLOUD_SPAWN_WAIT: i32 = 10;
pub const CLOUD_SPAWN_SPEND: f32 = -0.5;

/// The cloud's four clocks, its radius and its three ways of spending it (`<init>(EntityType, Level)@6-62`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cloud {
    /// `getRadius()`, with [`Cloud::set_radius`]'s clamp already applied.
    pub radius: f32,
    /// `duration`: `-1` never expires (`serverTick@0-28` skips the test).
    pub duration: i32,
    /// `waitTime`: nothing happens until `tickCount` reaches it (`@34-65`).
    pub wait_time: i32,
    /// `reapplicationDelay`: how long a victim stays spared (`@352-375`).
    pub reapplication_delay: i32,
    /// `durationOnUse` and `radiusOnUse`, spent inside the sweep (`@480-557`).
    pub duration_on_use: i32,
    pub radius_on_use: f32,
    /// `radiusPerTick`, the shrink of a lingering potion (`@72-108`).
    pub radius_per_tick: f32,
    /// `DATA_WAITING`, the announced bit (`setWaiting@253`, read by `isWaiting@263`).
    pub waiting: bool,
}

impl Cloud {
    /// The constructor's own values: a radius-3 cloud that never expires and spends nothing.
    pub const DEFAULT: Self = Self {
        radius: CLOUD_RADIUS, duration: CLOUD_INFINITE, wait_time: CLOUD_WAIT_TIME,
        reapplication_delay: CLOUD_REAPPLICATION_DELAY, duration_on_use: 0, radius_on_use: 0.0,
        radius_per_tick: 0.0, waiting: false };

    /// What both of the jar's spawners set, and all they set: `setRadius(r)`, `setDuration(d)`,
    /// `setWaitTime(10)`, `setRadiusOnUse(-0.5)` and `radiusPerTick = -getRadius() / getDuration()`.
    /// They differ in two numbers — `ThrownLingeringPotion.onHitAsPotion@55-97` is `(3, 600)` and
    /// `Creeper.spawnLingeringCloud@13-138` is `(2.5, 300)` — so the lingering cloud is one row here,
    /// not two clouds written out.
    pub const fn shrinking(radius: f32, duration: i32) -> Self {
        Self { radius, duration, wait_time: CLOUD_SPAWN_WAIT, duration_on_use: 0,
               radius_on_use: CLOUD_SPAWN_SPEND, radius_per_tick: -radius / duration as f32,
               reapplication_delay: CLOUD_REAPPLICATION_DELAY, waiting: false }
    }

    /// `getDimensions@0-12`: `EntityDimensions.scalable(radius * 2.0f, 0.5f)`.
    pub fn dimensions(&self) -> (f32, f32) { (self.radius * 2.0, CLOUD_HEIGHT) }

    /// `setRadius@0-30`: a client's set is a no-op, a server's stores `Mth.clamp(r, 0, 32)`.
    pub fn set_radius(&mut self, radius: f32) { self.radius = math::clamp_f32(radius, 0.0, CLOUD_RADIUS_CAP) }
}

impl Default for Cloud { fn default() -> Self { Self::DEFAULT } }

/// One candidate the sweep may reach, carrying the cloud's own record of it: `victims` (`@30`) is a
/// `Map<Entity, Integer>` of the tick each victim is free again, held here as `until`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CloudVictim {
    /// `entity.getX() - cloud.getX()` and the same for Z (`@303-325`).
    pub dx: f64,
    pub dz: f64,
    /// `LivingEntity.isAffectedByPotions` (`@265-270`).
    pub affected: bool,
    /// `effects.stream().noneMatch(e -> entity.hasEffect(e))` (`@273-297`): nothing on the cloud's list is already on it.
    pub clear: bool,
    /// `victims.get(entity)`; `None` when the cloud holds no deadline for it.
    pub until: Option<i32>,
}

/// The four ways one server tick of `AreaEffectCloud.serverTick` (`@453-706`) ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloudTick {
    /// `@0-28`: `tickCount - waitTime >= duration`; the cloud is gone before it does anything.
    Expired,
    /// `@34-65`: still inside `waitTime`. The waiting bit is announced on the first such tick.
    Waiting,
    /// `@561`: the sweep ran and applied to these candidates, in the jar's order.
    Swept(Vec<usize>),
    /// `@99-103`, `@507-511`, `@553-557`: a step took the radius under the floor or the duration to zero.
    Consumed(Vec<usize>),
}

/// One server tick of a cloud. `tick` is `Entity.tickCount`, already advanced by `Entity.tick`; `effects`
/// is the potion contents as `forEachEffect` publishes them (its emptiness is `PotionContents.hasEffects`,
/// `@140-159`); `victims` is every `LivingEntity` in its box (`@194-208`).
pub fn cloud_tick(cloud: &mut Cloud, tick: i32, effects: &[MobEffectInstance], victims: &mut [CloudVictim]) -> CloudTick {
    if cloud.duration != CLOUD_INFINITE && tick - cloud.wait_time >= cloud.duration { return CloudTick::Expired; }
    cloud.waiting = tick < cloud.wait_time;
    if cloud.waiting { return CloudTick::Waiting; }
    // The jar keeps the stepped radius in a local `f` and stores it through `setRadius`, whose clamp
    // can disagree past 32 — the local is what the sweep tests.
    let mut radius = cloud.radius;
    if cloud.radius_per_tick != 0.0 && !step_radius(cloud, &mut radius, cloud.radius_per_tick) {
        return CloudTick::Consumed(Vec::new());
    }
    if !clock::in_phase(tick, CLOUD_SWEEP) { return CloudTick::Swept(Vec::new()); }
    // `@119-159`: the purge on a due deadline (`tickCount >= value`), then the outright clear an
    // empty effect list takes.
    let empty = effects.is_empty();
    for victim in victims.iter_mut() {
        if empty || victim.until.is_some_and(|until| until <= tick) { victim.until = None; }
    }
    if empty { return CloudTick::Swept(Vec::new()); }
    // `@340-348`: the reach is `(double) (radius * radius)`, the square taken in f32.
    let reach = f64::from(radius * radius);
    let mut applied = Vec::new();
    for (index, victim) in victims.iter_mut().enumerate() {
        if victim.until.is_some() || !victim.affected || !victim.clear { continue; }
        if victim.dx * victim.dx + victim.dz * victim.dz > reach { continue; }
        victim.until = Some(tick + cloud.reapplication_delay);
        applied.push(index);
        if cloud.radius_on_use != 0.0 && !step_radius(cloud, &mut radius, cloud.radius_on_use) {
            return CloudTick::Consumed(applied);
        }
        if cloud.duration_on_use != 0 && cloud.duration != CLOUD_INFINITE {
            cloud.duration += cloud.duration_on_use;
            if cloud.duration <= 0 { return CloudTick::Consumed(applied); }
        }
    }
    CloudTick::Swept(applied)
}

/// One step of a cloud's radius that spends the body: the step lands in the local the sweep reads, the
/// floor is tested on it, and only then does it reach [`Cloud::set_radius`] (`@72-108`, `@498-515`).
/// False when the step took it under [`CLOUD_FLOOR`] — the cloud discards.
fn step_radius(cloud: &mut Cloud, radius: &mut f32, by: f32) -> bool {
    *radius += by;
    if *radius < CLOUD_FLOOR { return false; }
    cloud.set_radius(*radius);
    true
}

/// `MobEffect.isInstantaneous`: false in the base (`@142-145`), true in the `InstantenousMobEffect`
/// subclasses — the kinds `serverTick@407-476` applies rather than adds, which is the effects table's own
/// row (`TickRule::Instant`), read here rather than copied.
pub fn is_instantaneous(kind: EffectKind) -> bool { kind.row().tick == TickRule::Instant }

/// One effect of the cloud's list as the sweep lands it: the instance with its duration scaled by
/// `potionDurationScale`, and whether it is applied at once or added (`@407-476`).
pub fn cloud_effect(effect: MobEffectInstance, scale: f32) -> (MobEffectInstance, bool) {
    (MobEffectInstance::new(effect.kind, scaled_duration(effect.duration, scale), effect.amplifier),
     is_instantaneous(effect.kind))
}

// ----------------------------------------------------------------------- EvokerFangs

/// `lifeTicks`' start (`<init>@11-14`), the tick the bite lands on (`tick@238-244`), the damage both
/// sources carry (`dealDamageTo@37`, `@89`), the bite's `0.2` inflate (`@257-264`), the box
/// `EntityTypes.EVOKER_FANGS@2087` gives it and the rise's `20.0f` (`getAnimationProgress@22-30`).
pub const FANGS_LIFE: i32 = 22;
pub const FANGS_BITE: i32 = -8;
pub const FANGS_DAMAGE: f32 = 6.0;
pub const FANGS_REACH: f64 = 0.2;
pub const FANGS_WIDTH: f64 = 0.5;
pub const FANGS_HEIGHT: f64 = 0.8;
pub const FANGS_RISE: f32 = 20.0;

/// The fangs' one count, `warmupDelayTicks`: `lifeTicks` and `sentSpikeEvent` (`@305-323`) are readings of
/// it, and [`FANGS`] steps it to the discard, `lifeTicks` under zero 23 ticks past its end (`@326-341`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fangs { pub warmup: i32 }
pub const FANGS: Crossing<i32> = Crossing { step: -1, at: -FANGS_LIFE - 1, land: -FANGS_LIFE - 1 };

/// What one server tick of fangs did (`tick@224-344`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FangsTick {
    /// `@238-244`: the bite, on the one tick the warmup is `-8`; the caller hurts everything the reach covers.
    pub bite: bool,
    /// `@305-323`: entity event 4, sent once, which is what starts a client's animation.
    pub announced: bool,
    /// `@326-341`: `lifeTicks` went under zero and the fangs discard.
    pub gone: bool,
}

impl Fangs {
    /// `<init>(Level, x, y, z, yRot, warmupDelayTicks, owner)@8-11`: the warmup is the caster's.
    pub const fn new(warmup: i32) -> Self { Self { warmup } }

    /// The server half of `tick@224-344`: the warmup counts down and does nothing at or above zero, the bite
    /// fires once on `-8`, the spike event goes out once below zero, and `lifeTicks` runs out 23 ticks after.
    pub fn tick(&mut self) -> FangsTick {
        let gone = FANGS.tick(&mut self.warmup);
        FangsTick { bite: self.warmup == FANGS_BITE, announced: self.warmup == -1, gone }
    }

    /// The bite's reach at `pos` (`@247-267`): the fangs' `0.5` by `0.8` box, inflated by `0.2` sideways.
    pub fn reach(&self, pos: Vec3) -> Aabb { box_at(pos, FANGS_WIDTH / 2.0 + FANGS_REACH, 0.0, FANGS_HEIGHT) }
}

/// Where one target stands against the fangs' owner, the two tests of `dealDamageTo@5-50`: the owner itself
/// (`@19-24`), `owner.isAlliedTo(target)` (`@45-53`), or neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alliance { Owner, Ally, Other }

/// What `dealDamageTo@0-104` does to one target: nothing for the dead, the invulnerable, the owner and its
/// allies (`@5-24`, `@45-53`), `magic()` with no owner (`@25-42`) and `indirectMagic` with one (`@54-101`),
/// both for [`FANGS_DAMAGE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FangsHit { Nothing, Magic, Owned }

/// `EvokerFangs.dealDamageTo`'s two gates and two sources.
pub fn fangs_hit(alive: bool, invulnerable: bool, owner: Option<Alliance>) -> FangsHit {
    if !alive || invulnerable { return FangsHit::Nothing; }
    match owner {
        None => FangsHit::Magic,
        Some(Alliance::Owner | Alliance::Ally) => FangsHit::Nothing,
        Some(Alliance::Other) => FangsHit::Owned,
    }
}

/// `getAnimationProgress@0-32`: nothing before entity event 4, fully risen at `lifeTicks <= 2`, and
/// otherwise `1 - (lifeTicks - 2 - partial) / 20`.
pub fn fangs_rise(life: i32, started: bool, partial: f32) -> f32 {
    let left = life - 2;
    if !started { 0.0 } else if left <= 0 { 1.0 } else { 1.0 - (left as f32 - partial) / FANGS_RISE }
}

// ----------------------------------------------------------------------- EyeOfEnder

/// The flight's 80 ticks (`tick@108-114`), the `nextInt(5)` survival draw (`signalTo@69-88`), the `12` and
/// `8` of a far signal (`@14-19`, `TOO_FAR_*`), and the approach's three numbers:
/// `Mth.lerp(0.0025, delta.horizontalDistance, len)`, the `0.8` under a block (`@53-74`) and the `0.015`
/// climb (`@102-124`).
pub const EYE_LIFE: i32 = 80;
pub const EYE_SURVIVE_DRAWS: i32 = 5;
pub const EYE_FAR: f64 = 12.0;
pub const EYE_LIFT: f64 = 8.0;
pub const EYE_APPROACH: f64 = 0.0025;
pub const EYE_NEAR: f64 = 0.8;
pub const EYE_CLIMB: f64 = 0.015;

/// The eye's flight: its position and velocity, the place it was signalled to, and the survival draw
/// `signalTo` makes (`@116-167`); `surviveAfterDeath` is whether it becomes an item or bursts (`@140-197`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyeOfEnder {
    pub pos: Vec3,
    pub delta: Vec3,
    pub target: Vec3,
    pub life: i32,
    pub survive: bool,
}

/// How the eye's flight ended: still flying (`@88-114`), survived the shatter and drops its item where it
/// fell (`@147-182`), or level event 2003 and nothing drops (`@185-197`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EyeOutcome { Flew, Dropped, Burst }

impl EyeOfEnder {
    /// `signalTo@0-91`: the target pulled to twelve blocks and lifted eight when the aim is further off, the
    /// life reset to zero, and the survival draw. A thrown eye starts with no velocity (`Entity`'s zero), so
    /// the first tick's approach reads a horizontal speed of zero.
    pub fn signal_to(pos: Vec3, aim: Vec3, survive: bool) -> Self {
        let off = aim.minus(pos);
        let far = off.horizontal_sqr().sqrt();
        let target = if far > EYE_FAR {
            pos.plus(Vec3::new(off.x / far * EYE_FAR, EYE_LIFT, off.z / far * EYE_FAR))
        } else {
            aim
        };
        Self { pos, delta: Vec3::default(), target, life: 0, survive }
    }

    /// The server face of `tick@167-200`: the eye moves by its velocity, is pulled toward the signal, and on
    /// [`eye_ends`]`(life)` shatters — into an item when it survived, into particles when not.
    pub fn tick(&mut self) -> EyeOutcome {
        let target = self.target;
        crate::basis::body::drift(&mut self.pos, &mut self.delta, |delta, at| eye_delta(delta, at, target));
        self.life += 1;
        if !eye_ends(self.life) { EyeOutcome::Flew } else if self.survive { EyeOutcome::Dropped } else { EyeOutcome::Burst }
    }
}

/// `EyeOfEnder.updateDeltaMovement@0-128`, in the jar's own order: `g = lerp(0.0025,
/// delta.horizontalDistance, len)`, both speeds `* 0.8` under one block, the climb `h + (±1 - h) * 0.015`,
/// and the direction scaled by `g / len`; `len == 0` divides by zero, as the jar does. The climb reads
/// `pos.y - delta.y` (`@76-100`), which is the eye's own Y: up when the signal is above it.
pub fn eye_delta(delta: Vec3, pos: Vec3, target: Vec3) -> Vec3 {
    let dir = Vec3::new(target.x - pos.x, 0.0, target.z - pos.z);
    let len = dir.length_sqr().sqrt();
    let (mut g, mut h) = (math::lerp(EYE_APPROACH, delta.horizontal_sqr().sqrt(), len), delta.y);
    if len < 1.0 { g *= EYE_NEAR; h *= EYE_NEAR; }
    let climb = if pos.y - delta.y < target.y { 1.0 } else { -1.0 };
    dir.scale(g / len).plus(Vec3::new(0.0, h + (climb - h) * EYE_CLIMB, 0.0))
}

/// `signalTo@69-88`: the survival draw, `nextInt(5) > 0` — the predicate is [`eye_survives_roll`], which the
/// item row that reads a roll re-exports, so the draw and the rule are one copy.
pub fn eye_survives(random: &mut JavaRandom) -> bool { eye_survives_roll(random.next_int(EYE_SURVIVE_DRAWS)) }

/// `signalTo@71-88`: `surviveAfterDeath = random.nextInt(5) > 0`, four times in five.
pub const fn eye_survives_roll(roll: i32) -> bool { roll > 0 }

/// `tick@108-114`: `life++` past `80` ends the flight. The one test a shatter is read off.
pub const fn eye_ends(life: i32) -> bool { life > EYE_LIFE }

// ------------------------------------------------------------------ FireworkRocketEntity

/// `tick@267-301`'s lift and drag (`1.15`, or `1.0` once the rocket has hit something sideways),
/// `<init>@111-141`'s `lifetime = 10 * (1 + flight)` plus `nextInt(6)` and `nextInt(7)`, and
/// `dealExplosionDamage`'s `5.0f + 2.0f * explosions` (`@16-29`) over `inflate(5.0)` with the
/// `distanceToSqr > 25.0` gate (`@77-104`).
pub const ROCKET_LIFT: f64 = crate::basis::body::FIREWORK_ROCKET.lift;
pub const ROCKET_DRAG: f64 = crate::basis::body::FIREWORK_ROCKET.drag;
pub const ROCKET_BLOCKED_DRAG: f64 = crate::basis::body::FIREWORK_ROCKET.blocked_drag;
pub const ROCKET_LIFETIME_STEP: i32 = 10;
pub const ROCKET_FLIGHT_DRAWS: [i32; 2] = [6, 7];
pub const ROCKET_DAMAGE: f32 = 5.0;
pub const ROCKET_DAMAGE_PER_EXPLOSION: f32 = 2.0;
pub const ROCKET_RADIUS: f64 = 5.0;

/// `<init>(Level, double, double, double, ItemStack)@111-141`: `10 * (1 + flightDuration)` plus the two
/// draws, in that order. [`crate::elytra::firework_lifetime_bounds`] is the same row's bounds.
pub fn rocket_lifetime(random: &mut JavaRandom, flight_duration: i32) -> i32 {
    ROCKET_LIFETIME_STEP * (1 + flight_duration)
        + random.next_int(ROCKET_FLIGHT_DRAWS[0])
        + random.next_int(ROCKET_FLIGHT_DRAWS[1])
}

/// `tick@260-301`: an unattached rocket's velocity for the tick it moves. `isShotAtAngle` (a crossbow's
/// rocket) skips the whole rewrite, and the drag is `1.0` while `horizontalCollision`.
pub fn rocket_body(delta: Vec3, horizontal_collision: bool, shot_at_angle: bool) -> Vec3 {
    crate::basis::body::FIREWORK_ROCKET.step(delta, horizontal_collision, shot_at_angle)
}

/// `dealExplosionDamage@0-29`: `5.0f + 2.0f * explosions`, or `0.0f` — which is the blast not happening at
/// all (`@30-33`).
pub fn rocket_damage(explosions: usize) -> f32 {
    if explosions == 0 { 0.0 } else { ROCKET_DAMAGE + ROCKET_DAMAGE_PER_EXPLOSION * explosions as f32 }
}

/// `dealExplosionDamage@140-310`: whether a target `offset` away is hurt, and for how much —
/// `f * (float) Math.sqrt((5.0 - distanceTo) / 5.0)` where `f` is [`rocket_damage`]; `clear` is the
/// two-probe `level.clip` answer of `@174-258`. The gate and the fade are the same five blocks read twice,
/// and the readings are not reciprocal: `distanceToSqr` stays in f64, `distanceTo` (`Entity.distanceTo@0-50`)
/// narrows each axis to f32 before squaring.
pub fn rocket_hurt(explosions: usize, offset: Vec3, clear: bool) -> Option<f32> {
    let f = rocket_damage(explosions);
    if f == 0.0 || !clear || offset.length_sqr() > ROCKET_RADIUS * ROCKET_RADIUS { return None; }
    let (dx, dy, dz) = (offset.x as f32, offset.y as f32, offset.z as f32);
    let distance = math::sqrt(dx * dx + dy * dy + dz * dz);
    Some(f * ((ROCKET_RADIUS - f64::from(distance)) / ROCKET_RADIUS).sqrt() as f32)
}

// --------------------------------------------------------------------- LightningBolt

/// `START_LIFE`, `DAMAGE_RADIUS` with the `6.0` its box reaches up (`tick@414-486`), `flashes =
/// nextInt(3) + 1` (`<init>@31-44`), the `nextInt(10)` a re-light is tested against (`tick@327-343`), and
/// `Entity.thunderHit`'s `5.0f` and eight seconds (`@17-37`).
pub const BOLT_LIFE: i32 = crate::basis::clock::LIGHTNING_BOLT.initial_life;
pub const BOLT_DAMAGE_RADIUS: f64 = 3.0;
pub const BOLT_HEIGHT: f64 = 6.0;
pub const BOLT_FLASHES: i32 = 3;
pub const BOLT_FLASH_SPAN: i32 = crate::basis::clock::LIGHTNING_BOLT.flash_span;
pub const BOLT_DAMAGE: f32 = 5.0;
pub const BOLT_IGNITE: f32 = 8.0;

/// The bolt's four fields (`<init>@6-47`): `flashes` is how often it can re-light, `seed` is drawn once per
/// flash for the renderer alone, and `visualOnly` is a lightning rod's charge, which draws no fire and hurts
/// nobody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bolt {
    pub life: i32,
    pub flashes: i32,
    pub seed: i64,
    pub visual_only: bool,
}

/// What one tick of a bolt did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoltTick {
    /// `tick@4-156`: the strike tick, `life == 2`, when the rod is powered and the copper cleared.
    pub struck: bool,
    /// `spawnFire`'s spread: [`crate::weather::strike_fire_spread`] on the strike (`@118-136` spares it),
    /// `Some(0)` on a re-light (`@374-376`); `None` when the bolt is visual-only.
    pub fire: Option<u32>,
    /// `tick@379-411`: the bolt is alight, so the damage pass runs over the `3.0` box.
    pub alight: bool,
    /// `tick@327-376`: the flash re-lit; the seed was drawn again.
    pub relit: bool,
    /// `tick@176-324`: the last flash is spent and the bolt discards.
    pub gone: bool,
}

impl Bolt {
    /// `<init>@13-44`: `life = 2`, then `seed = nextLong()`, then `flashes = nextInt(3) + 1` — the seed's draw
    /// comes first, and both are the entity's own RNG.
    pub fn new(random: &mut JavaRandom) -> Self {
        let seed = random.next_long();
        let flashes = random.next_int(BOLT_FLASHES) + 1;
        Self { life: BOLT_LIFE, flashes, seed, visual_only: false }
    }

    /// `tick@102-379` on the server: the strike, the flash countdown, and the `random.nextInt(10)` of a
    /// re-light, drawn only when a flash is left (`@327-343`). The alight test is on the decremented (and
    /// possibly re-lit) life (`@379-411`), and a visual-only bolt skips the damage pass.
    pub fn tick(&mut self, difficulty: Difficulty, random: &mut JavaRandom) -> BoltTick {
        let struck = self.life == BOLT_LIFE;
        let spread = (struck && !self.visual_only).then(|| crate::weather::strike_fire_spread(difficulty));
        let mut tick = BoltTick { struck, fire: spread.filter(|s| *s > 0), alight: false, relit: false, gone: false };
        let (next_life, expired) = crate::basis::clock::LIGHTNING_BOLT.decay(self.life);
        self.life = next_life;
        if expired {
            if self.flashes == 0 {
                tick.gone = true;
            } else if self.life < -random.next_int(BOLT_FLASH_SPAN) {
                self.flashes -= 1;
                self.life = crate::basis::clock::LIGHTNING_BOLT.relight_life;
                self.seed = random.next_long();
                tick.relit = true;
                tick.fire = (!self.visual_only).then_some(0);
            }
        }
        tick.alight = self.life >= 0 && !self.visual_only;
        tick
    }

    /// `tick@414-486`: the box the damage pass hurts — `AABB.inflate(3.0)` of the bolt's zero-sized box, which
    /// reaches `6.0` up rather than `3.0`.
    pub fn reach(&self, pos: Vec3) -> Aabb { box_at(pos, BOLT_DAMAGE_RADIUS, BOLT_DAMAGE_RADIUS, BOLT_HEIGHT + BOLT_DAMAGE_RADIUS) }
}

/// `Entity.thunderHit@0-24`: the strike adds one to the fire count and, when that lands on zero — a mob at the
/// `-1` reset — lights it for [`BOLT_IGNITE`] seconds. Then [`BOLT_DAMAGE`].
pub fn thunder_ignite(remaining_fire: i32) -> Option<f32> { (remaining_fire + 1 == 0).then_some(BOLT_IGNITE) }

/// The three mobs whose `thunderHit` is more than the base one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThunderTarget { Pig, Creeper, Villager, Other }

/// What a strike leaves behind besides the fire and the damage: the base `Entity.thunderHit` only, a
/// `convertTo(type, single(...))` (`Pig.thunderHit@11-44`, `Villager.thunderHit@23-46`), or
/// `DATA_IS_POWERED = true` (`Creeper.thunderHit@6-20`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strike { Hurt, Converted(&'static str), Charged }

/// `Pig.thunderHit@408-437` (`ZOMBIFIED_PIGLIN`), `Villager.thunderHit@1560-1594` (`WITCH`) and
/// `Creeper.thunderHit@450-462`: the first two convert only above peaceful (`@0-7` of each, with the base
/// `thunderHit` as the fallback a refused conversion takes), the creeper always charges.
pub fn thunder_strike(target: ThunderTarget, peaceful: bool) -> Strike {
    match target {
        ThunderTarget::Pig if !peaceful => Strike::Converted("minecraft:zombified_piglin"),
        ThunderTarget::Villager if !peaceful => Strike::Converted("minecraft:witch"),
        ThunderTarget::Creeper => Strike::Charged,
        _ => Strike::Hurt,
    }
}

/// `LightningBolt.spawnFire@28-195`: the cells a strike visits, its own cell first (`@42-85`) and then `spread`
/// draws of `BlockPos.offset(nextInt(3) - 1, ...)` (`@91-192`), three draws per cell in x, y, z order. Whether
/// a cell takes the fire is the world's: [`crate::weather::strike_ignites`].
pub fn fire_sites(pos: BlockPos, spread: u32, random: &mut JavaRandom) -> Vec<BlockPos> {
    let mut sites = Vec::with_capacity(1 + spread as usize);
    sites.push(pos);
    for _ in 0..spread {
        let (dx, dy, dz) = (random.next_int(3) - 1, random.next_int(3) - 1, random.next_int(3) - 1);
        sites.push([pos[0] + dx, pos[1] + dy, pos[2] + dz]);
    }
    sites
}

// --------------------------------------------------------------- LeashFenceKnotEntity

/// `OFFSET_Y` and `recalculateBoundingBox@21-24`: the knot sits a 0.5, 0.375, 0.5 above the fence's corner, in
/// `EntityTypes.LEASH_KNOT@3503`'s `sized(0.375f, 0.5f)` box, whose box is `(x ± w/2, y .. y + h, z ± w/2)`
/// around that anchor (`@40-107`); `getPickResult@379-385` hands back a lead.
pub const KNOT_OFFSET_Y: f64 = crate::decoration::LEASH_KNOT.offset_y;
pub const KNOT_WIDTH: f64 = crate::decoration::LEASH_KNOT.width;
pub const KNOT_HEIGHT: f64 = crate::decoration::LEASH_KNOT.height;
pub const KNOT_DROP: &str = crate::decoration::LEASH_KNOT.drop;

/// `recalculateBoundingBox@0-107`: the anchor the knot's box is built from.
pub fn knot_anchor(pos: BlockPos) -> Vec3 { crate::decoration::LEASH_KNOT.anchor(pos) }

/// `recalculateBoundingBox@40-107`: the `sized(0.375f, 0.5f)` box on that anchor.
pub fn knot_box(pos: BlockPos) -> Aabb { crate::decoration::LEASH_KNOT.aabb(pos) }

/// `survives@246-257`: a knot lives while its own cell is still in `BlockTags.FENCES`.
pub fn knot_survives(fence: bool) -> bool { fence }

/// `notifyLeasheeRemoved@0-16`: a knot that holds no leash discards. One rule, not two: the knot exists exactly
/// while it holds something.
pub fn knot_holds(leashes: usize) -> bool { leashes > 0 }

/// What one click on a knot moved, and whether it was claimed (`interact@128-243`): the mobs leashed to the
/// player that took the knot (`Leashable.setLeashedTo(knot, true)`), the mobs leashed to the knot that went
/// back to the player (`@144-204`), and `@207-232`'s `BLOCK_ATTACH`, `LEAD_TIED` and `SUCCESS` — otherwise the
/// block's own click.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnotClick {
    pub tied: Vec<usize>,
    pub released: Vec<usize>,
    pub claimed: bool,
}

/// `LeashFenceKnotEntity.interact@63-243`: first every leashable the player holds that will take the knot, and
/// — only when none did and the click is not a secondary use — every leashable the knot holds that will take
/// the player. `tied` and `bound` carry `canHaveALeashAttachedTo`, the leashable's own answer.
pub fn knot_interact(tied: &[bool], bound: &[bool], secondary_use: bool) -> KnotClick {
    let attached = |flags: &[bool]| -> Vec<usize> {
        flags.iter().enumerate().filter(|(_, attachable)| **attachable).map(|(index, _)| index).collect()
    };
    let tied = attached(tied);
    let released = if tied.is_empty() && !secondary_use { attached(bound) } else { Vec::new() };
    KnotClick { claimed: !tied.is_empty() || !released.is_empty(), tied, released }
}

// ------------------------------------------------------------------------- SnowGolem

/// `PUMPKIN_FLAG`, the bit `setPumpkin@0-60` writes in `DATA_PUMPKIN_ID`; the four-cell trail and its
/// quarter-block corner (`aiStep@87-145`); the melt's `1.0f` of `damageSources().onFire()` (`aiStep@44-57`);
/// and `EntityTypes.SNOW_GOLEM@5594-5602`'s `sized(0.7f, 1.9f)`.
pub const GOLEM_PUMPKIN: i8 = 16;
pub const GOLEM_TRAIL: usize = 4;
pub const GOLEM_CORNER: f32 = 0.25;
pub const GOLEM_MELT: f32 = 1.0;
pub const GOLEM_WIDTH: f32 = 0.7;
pub const GOLEM_HEIGHT: f32 = 1.9;
/// `data/minecraft/loot_table/shearing/snow_golem.json`: one roll of one carved pumpkin.
pub const GOLEM_SHEAR_DROP: &str = "minecraft:carved_pumpkin";
/// The seven biomes whose `gameplay/snow_golem_melts` is `true` in the 26.2 data, and the dimension type
/// `data/minecraft/dimension_type/the_nether.json` that states it too — every nether biome melts a golem.
pub const MELTING_BIOMES: [&str; 7] =
    ["badlands", "desert", "eroded_badlands", "savanna", "savanna_plateau", "windswept_savanna", "wooded_badlands"];
pub const MELTING_DIMENSION: &str = "the_nether";

/// `EnvironmentAttributeSystem.getValue(SNOW_GOLEM_MELTS, pos)`: a biome that states it answers, one that does
/// not inherits the dimension type's, and the default is false.
pub fn snow_golem_melts(biome: Option<bool>, dimension: bool) -> bool { biome.unwrap_or(dimension) }

/// `aiStep@87-145`: the four cells the trail visits, `floor(pos + ((i % 2 * 2 - 1) * 0.25f, 0, ((i / 2) % 2 - 1) *
/// 0.25f))`. Whether a cell takes the snow is the world's: air, and `Blocks.SNOW.defaultBlockState().canSurvive`.
pub fn snow_trail(pos: Vec3) -> [BlockPos; GOLEM_TRAIL] {
    let corner = |i: usize| f64::from(((i % 2 * 2) as i32 - 1) as f32 * GOLEM_CORNER);
    std::array::from_fn(|i| [math::floor(pos.x + corner(i)), math::floor(pos.y), math::floor(pos.z + corner(i / 2))])
}

/// `hasPumpkin@392-406`: `(DATA_PUMPKIN_ID & 16) != 0`; `setPumpkin@408-438`: `flags | 16` or `flags & -17`.
pub fn has_pumpkin(flags: i8) -> bool { flags & GOLEM_PUMPKIN != 0 }

pub fn set_pumpkin(flags: i8, pumpkin: bool) -> i8 { if pumpkin { flags | GOLEM_PUMPKIN } else { flags & !GOLEM_PUMPKIN } }

/// `mobInteract@0-79` with `readyForShearing@386-390`: only shears on a golem still wearing the pumpkin shear
/// it, and anything else is a `PASS` the caller must not claim.
pub fn shearable(flags: i8, shears: bool) -> bool { shears && has_pumpkin(flags) }

// -------------------------------------------------------- The cube: Slime / MagmaCube (hop, split)

/// `AbstractCubeMob`: `setSize@0-7`'s clamp (`MIN_SIZE` 1, `MAX_SIZE` 127), the spawn's roll
/// (`setSpawnSize@0-55`), the hop (`getJumpDelay@0-14`, `MagmaCube@0-6`), the squish (`tick@8-26`,
/// `decreaseSquish@0-9`), the split (`remove@0-146`, `getSplitCount@0-12`) and the two rows the size rewrites
/// (`setSize@30-51`, `Slime.setSize@23-37`, `MagmaCube.setSize@23-51`).
pub const CUBE_MIN: i32 = 1;
pub const CUBE_MAX: i32 = 127;
pub const CUBE_HOP_BOUND: i32 = 20;
pub const CUBE_HOP_ADD: i32 = 10;
pub const CUBE_MAGMA_HOP: i32 = 4;
pub const CUBE_HUNT_DIVISOR: i32 = 3;
pub const CUBE_SPLIT_BOUND: i32 = 3;
pub const CUBE_SPLIT_ADD: i32 = 2;
pub const CUBE_SQUISH_RATE: f32 = 0.5;
pub const CUBE_SQUISH_SLIME: f32 = 0.6;
pub const CUBE_SQUISH_MAGMA: f32 = 0.9;

/// `setSize@0-66`'s four rows from the clamped size: `MAX_HEALTH = size²`, `MOVEMENT_SPEED = 0.2 + 0.1·size`,
/// `ATTACK_DAMAGE = size` (`Slime.setSize@23-32`), magma's `ARMOR = 3·size`.
pub fn cube_size(size: i32) -> i32 { size.clamp(CUBE_MIN, CUBE_MAX) }
pub fn cube_health(size: i32) -> f32 { (size * size) as f32 }
pub fn cube_speed(size: i32) -> f32 { 0.2 + 0.1 * size as f32 }
pub fn cube_attack(size: i32) -> f32 { size as f32 }
pub fn cube_armour(size: i32) -> f32 { 3.0 * size as f32 }

/// `setSpawnSize@0-55`: the *level's* random draws `nextInt(3)`, and a second draw lifts the size while it is
/// under two and falls under half the difficulty's multiplier (0.75 easy, 1.5 hard).
pub fn cube_spawn_size(random: &mut JavaRandom, special_multiplier: f32) -> i32 {
    let mut i = random.next_int(3);
    if i < 2 && random.next_float() < 0.5 * special_multiplier { i += 1; }
    1 << i
}

/// `getJumpDelay@0-14`: `nextInt(20) + 10`; `MagmaCube.getJumpDelay@0-6`: four times that, which is why a
/// magma cube hops in slow bounds where a slime dribbles.
pub fn cube_hop_delay(random: &mut JavaRandom, magma: bool) -> i32 {
    let delay = random.next_int(CUBE_HOP_BOUND) + CUBE_HOP_ADD;
    if magma { delay * CUBE_MAGMA_HOP } else { delay }
}

/// `CubeMobMoveControl.tick@141-196`: the delay is spent on the ground alone and refilled from the kind's own
/// draw the tick it runs out, cut to a third while the cube is hunting (`@169-183`), and the jump follows; off
/// the ground nothing moves (`@291-317`). The test is on the delay *before* it falls (`if (jumpDelay-- > 0)
/// return`, `@141-152`), so a delay of one still leaves a whole turn before the hop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CubeHop {
    pub delay: i32,
    /// `isAggressive`, set from `isDealsDamage` (`CubeMobAttackGoal@24-59`).
    pub hunting: bool,
}

impl CubeHop {
    pub const fn new(delay: i32) -> Self { Self { delay, hunting: false } }

    /// One move-control tick: the refilled delay on the tick the cube jumps, `None` otherwise.
    pub fn tick(&mut self, on_ground: bool, magma: bool, random: &mut JavaRandom) -> Option<i32> {
        if !on_ground { return None; }
        let spent = self.delay <= 0;
        self.delay -= 1;
        if !spent { return None; }
        self.delay = cube_hop_delay(random, magma);
        if self.hunting { self.delay /= CUBE_HUNT_DIVISOR; }
        Some(self.delay)
    }
}

/// `tick@8-26` and `decreaseSquish@0-9`: the squish chases its target by half the gap, and the target decays by
/// `0.6` a tick on a slime and `0.9` on a magma cube; a landing sets it to `-0.5` (`@222-226`), a take-off to
/// `1.0` (`@232-248`).
pub fn cube_squish(squish: f32, target: f32) -> f32 { squish + (target - squish) * CUBE_SQUISH_RATE }

pub fn cube_squish_decay(target: f32, magma: bool) -> f32 { target * if magma { CUBE_SQUISH_MAGMA } else { CUBE_SQUISH_SLIME } }

/// One cube a death leaves behind (`setUpSplitCube@0-47`): half the size, its place on the grid, its yaw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubeSplit {
    pub size: i32,
    pub dx: f64,
    pub dz: f64,
    pub yaw: f32,
}

/// `remove@0-146`: a cube above size one that is dying splits into `2 + nextInt(3)` cubes of half its size, laid
/// on the half-width's grid `(i % 2 - 0.5)·f`, `((i / 2) % 2 - 0.5)·f`, each spun by its own `nextFloat()·360`,
/// the children at one, two or four.
pub fn cube_split(size: i32, width: f32, random: &mut JavaRandom) -> Vec<CubeSplit> {
    let f = f64::from(width / 2.0);
    let count = random.next_int(CUBE_SPLIT_BOUND) + CUBE_SPLIT_ADD;
    (0..count).map(|i| CubeSplit {
        size: size / 2,
        dx: ((i % 2) as f64 - 0.5) * f,
        dz: (((i / 2) % 2) as f64 - 0.5) * f,
        yaw: random.next_float() * 360.0,
    }).collect()
}

// ---------------------------------------------------------------- Ghast: the float and the charge

/// `Ghast`: the shot's reach and four marks (`Ghast$GhastShootFireballGoal.tick@13-366`), the mouth four blocks
/// out (`@263-311`), the float's draw and its shove (`Ghast$GhastMoveControl.tick@51-166`) and the wander's box
/// (`Ghast$RandomFloatAroundGoal.canUse@0-96`).
pub const GHAST_REACH: f64 = 4096.0;
pub const GHAST_CHARGE_SOUND: i32 = 10;
pub const GHAST_CHARGE_FIRE: i32 = 20;
pub const GHAST_CHARGE_SPENT: i32 = -40;
pub const GHAST_MOUTH: f64 = 4.0;
pub const GHAST_FLYING_SPEED: f64 = 0.06;
pub const GHAST_FLOAT_BOUND: i32 = 5;
pub const GHAST_FLOAT_ADD: i32 = 2;
pub const GHAST_WANDER: f32 = 16.0;
pub const GHAST_WANDER_NEAR: f64 = 1.0;
pub const GHAST_WANDER_FAR: f64 = 3600.0;

/// One tick of `Ghast$GhastShootFireballGoal.tick@0-369`: `chargeTime`, which is `-40` the tick after a shot and
/// climbing again, the level 1015 announcement a player hears first (`@62-98`), and whether a large fireball
/// left (`@98-325`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GhastCharge {
    pub charge: i32,
    pub announce: bool,
    pub fire: bool,
}

/// The goal's machine (`@13-366`): inside `4096` squared and in sight the counter rises, announces at ten, fires
/// at twenty and is spent to `-40`; out of reach it falls by one while it is above zero. The `else` is the outer
/// test's, so a ghast that loses its target winds the charge down instead.
pub fn ghast_charge(charge: i32, target_in_reach: bool) -> GhastCharge {
    let mut out = GhastCharge { charge, announce: false, fire: false };
    if target_in_reach {
        out.charge += 1;
        out.fire = out.charge == GHAST_CHARGE_FIRE;
        if out.fire { out.charge = GHAST_CHARGE_SPENT; } else { out.announce = out.charge == GHAST_CHARGE_SOUND; }
    } else if charge > 0 {
        out.charge = charge - 1;
    }
    out
}

/// `setCharging(chargeTime > 10)` (`@348-366`), written every tick: lit from eleven to nineteen.
pub fn ghast_charging(charge: i32) -> bool { charge > 10 }

/// `@263-311`: four blocks along the view it faces, `getY(0.5) + 0.5` up (`Entity.getY(double)` adds).
pub fn ghast_mouth(pos: Vec3, view: Vec3) -> Vec3 {
    Vec3::new(pos.x + view.x * GHAST_MOUTH, pos.y + 1.0, pos.z + view.z * GHAST_MOUTH)
}

/// `@112-258`: the line from the mouth to the target's half-block centre, at `explosionPower` 1 (`<init>@6-8`).
pub fn ghast_shot(mouth: Vec3, target: Vec3) -> Vec3 { target.minus(mouth).normalize() }

/// `Ghast$RandomFloatAroundGoal.canUse@0-96`: the goal re-asks when it has nowhere to be, or its point is under a
/// block or past sixty blocks.
pub fn ghast_wanders(has_wanted: bool, dist_sqr: f64) -> bool {
    !has_wanted || dist_sqr < GHAST_WANDER_NEAR || dist_sqr > GHAST_WANDER_FAR
}

/// `chooseRandomPosition@0-74`: three draws, `(nextFloat·2 − 1)·16` per axis in x, y, z order. The goal's
/// `distanceToBlocks` is zero, so `isGoodTarget@0-5` answers true at once and the sixty-four attempts end on the
/// first candidate.
pub fn ghast_wander_point(pos: Vec3, random: &mut JavaRandom) -> Vec3 {
    let axis = |r: &mut JavaRandom| f64::from(r.next_float() * 2.0 - 1.0) * f64::from(GHAST_WANDER);
    let (dx, dy, dz) = (axis(random), axis(random), axis(random));
    Vec3::new(pos.x + dx, pos.y + dy, pos.z + dz)
}

/// `Ghast$GhastMoveControl.tick@51-166`: the float's countdown is post-decremented — it reads zero a tick before it
/// is spent — and is topped up on what is left by a draw, `2..6`; the shove is the wanted direction normalized,
/// scaled by `FLYING_SPEED·5/3`.
pub fn ghast_float_delay(left: i32, random: &mut JavaRandom) -> i32 {
    let rest = left - 1;
    if left <= 0 { rest + random.next_int(GHAST_FLOAT_BOUND) + GHAST_FLOAT_ADD } else { rest }
}

pub fn ghast_shove(wanted: Vec3, pos: Vec3) -> Vec3 { wanted.minus(pos).normalize().scale(GHAST_FLYING_SPEED * 5.0 / 3.0) }

// --------------------------------------------------------------- Blaze: the hover and the burst

/// `Blaze`: the hover's period, centre and spread (`customServerAiStep@0-40`), the rise's `0.3` (`@79-105`), and
/// the burst's three cooldowns, its reach and its follow range (`Blaze$BlazeAttackGoal.tick@0-517`,
/// `getFollowDistance@0-10` over `FOLLOW_RANGE` 48).
pub const BLAZE_HOVER_PERIOD: i32 = 100;
pub const BLAZE_HOVER_CENTRE: f64 = 0.5;
pub const BLAZE_HOVER_SPREAD: f64 = 6.891;
pub const BLAZE_RISE: f64 = 0.30000001192092896;
pub const BLAZE_MELEE_REACH: f64 = 4.0;
pub const BLAZE_MELEE_COOLDOWN: i32 = 20;
pub const BLAZE_FOLLOW: f64 = 48.0;
pub const BLAZE_BURST_INTERVAL: [i32; 3] = [60, 6, 100];
pub const BLAZE_SHOT_SPREAD: f64 = 2.297;
pub const BLAZE_CHASE_UNSEEN: i32 = 5;

/// `customServerAiStep@0-40`: the height it holds is one triangle draw every hundred ticks; while the target's
/// eyes are above its own plus that offset it rises by a third of the gap to `0.3`. The draw is
/// `random.triangle(0.5d, 6.891d)` @28-34, narrowed `d2f` @39 into `allowedHeightOffset`; the count
/// decrements first (@2-7) and draws when it comes round (@14), re-armed at `bipush 100` @18.
pub fn blaze_hover<R: RandomSource + ?Sized>(mut left: i32, offset: f32, random: &mut R) -> (i32, f32) {
    if due(&mut left) {
        (BLAZE_HOVER_PERIOD, random.triangle(BLAZE_HOVER_CENTRE, BLAZE_HOVER_SPREAD) as f32)
    } else {
        (left, offset)
    }
}

pub fn blaze_rises(target_eye: f64, eye: f64, offset: f32) -> bool { target_eye > eye + f64::from(offset) }

pub fn blaze_rise(delta_y: f64) -> f64 { (BLAZE_RISE - delta_y) * BLAZE_RISE }

/// The one small fireball: its direction, and the column it starts from half a block up (`tick@416-442`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlazeShot {
    pub dir: Vec3,
    pub spawn: Vec3,
}

/// What one turn of the goal did: the two-block melee with the cooldown spent (`doHurtTarget`, `@92-107`), the one
/// small fireball a step (`@286-457`), and `setCharged`, lit from the burst's first step until it resets
/// (`@231-275`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlazeTick {
    pub melee: bool,
    pub shot: Option<BlazeShot>,
    pub charged: bool,
}

/// `Blaze$BlazeAttackGoal`, whose `requiresUpdateEveryTick` makes a turn of it a tick: `attackStep` (0 outside a
/// burst, 1 to 4 inside it), `attackTime`, spent a tick a turn whatever the goal then does, and `lastSeen`, which
/// is what keeps the blaze walking (`@482-510`, under [`BLAZE_CHASE_UNSEEN`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlazeBurst {
    pub step: i32,
    pub cooldown: i32,
    pub unseen: i32,
}

impl BlazeBurst {
    pub const fn new() -> Self { Self { step: 0, cooldown: 0, unseen: 0 } }

    /// `setCharged(true)` at the first step and `false` when the burst resets.
    pub fn charged(&self) -> bool { (1..=4).contains(&self.step) }

    /// One turn, in the jar's order: the cooldown, the sight counter, the two-block melee, then the burst between
    /// two blocks and the follow range, with its one shot a step.
    pub fn tick(&mut self, sight: bool, pos: Vec3, target: Vec3, random: &mut JavaRandom) -> BlazeTick {
        self.cooldown -= 1;
        self.unseen = if sight { 0 } else { self.unseen + 1 };
        let off = target.minus(pos);
        let dist = off.length_sqr();
        let mut out = BlazeTick { melee: false, shot: None, charged: self.charged() };
        if dist < BLAZE_MELEE_REACH {
            if !sight { return out; }
            if self.cooldown <= 0 {
                self.cooldown = BLAZE_MELEE_COOLDOWN;
                out.melee = true;
            }
            return out;
        }
        if dist >= BLAZE_FOLLOW * BLAZE_FOLLOW || !sight { return out; }
        if self.cooldown <= 0 {
            self.step += 1;
            self.cooldown = match self.step {
                1 => BLAZE_BURST_INTERVAL[0],
                2..=4 => BLAZE_BURST_INTERVAL[1],
                _ => { self.step = 0; BLAZE_BURST_INTERVAL[2] }
            };
        }
        out.charged = self.charged();
        if self.step > 1 {
            let spread = BLAZE_SHOT_SPREAD * dist.sqrt().sqrt() * 0.5;
            let dir = Vec3::new(off.x, random.triangle(off.y, spread), random.triangle(off.z, spread));
            out.shot = Some(BlazeShot { dir: dir.normalize(), spawn: Vec3::new(pos.x, pos.y + 1.0, pos.z) });
        }
        out
    }
}

impl Default for BlazeBurst { fn default() -> Self { Self::new() } }

// ------------------------------------------------------- EnderMan: the stare, the teleport, water

/// `EnderMan`: the stare's cone and reach (`isBeingStaredBy@0-34`, `LivingEntity.isLookingAtMe@89-135`), the random
/// teleport's three draws (`teleport@19-85`), the flight from a stare (`teleportTowards@47-142`,
/// `EndermanLookForPlayerGoal.tick@73-178`) and the attack's speed (`<clinit>@0-25`).
pub const ENDERMAN_STARE: f64 = 0.025;
pub const ENDERMAN_CLOSE: f64 = 16.0;
pub const ENDERMAN_CHASE: f64 = 256.0;
pub const ENDERMAN_CLOCK: i32 = 30;
pub const ENDERMAN_SPAN: f64 = 64.0;
pub const ENDERMAN_LIFT: i32 = 64;
pub const ENDERMAN_DROP: i32 = 32;
pub const ENDERMAN_TOWARDS_SPAN: f64 = 8.0;
pub const ENDERMAN_TOWARDS_LIFT: i32 = 16;
pub const ENDERMAN_TOWARDS_DROP: i32 = 8;
pub const ENDERMAN_TOWARDS_AWAY: f64 = 16.0;
pub const ENDERMAN_ANGRY_SPEED: f64 = 0.15000000596046448;

/// `isBeingStaredBy@0-34` over `LivingEntity.isLookingAtMe@89-135`: the player's view has to point within `0.025`
/// of the line from the enderman's eyes to the player's — `dot > 1 - 0.025/len`, so the cone opens with distance —
/// and the ray has to be clear, which is the caller's answer.
pub fn enderman_stared(view: Vec3, eye: Vec3, player_eye: Vec3) -> bool {
    let to = player_eye.minus(eye);
    let len = to.length_sqr().sqrt();
    let (v, to) = (view.normalize(), to.normalize());
    v.x * to.x + v.y * to.y + v.z * to.z > 1.0 - ENDERMAN_STARE / len
}

/// One teleport's landing: `nextDouble` across `±span/2`, `nextInt(lift) − drop` up or down, and `nextDouble`
/// across `±span/2` again, thrown `away` from where it stood. Two rows: the random teleport (`teleport@19-85`, 32 a
/// side and `-32..32` up) and the flight from a stare (`teleportTowards@47-142`, an eighth of the span and `-8..8`
/// up, sixteen blocks *away*).
fn enderman_landing(pos: Vec3, random: &mut JavaRandom, span: f64, lift: i32, drop: i32, away: Vec3) -> Vec3 {
    let jitter = |r: &mut JavaRandom| (r.next_double() - 0.5) * span;
    Vec3::new(
        pos.x + jitter(random) - away.x,
        pos.y + f64::from(random.next_int(lift) - drop) - away.y,
        pos.z + jitter(random) - away.z,
    )
}

/// `teleport@19-85`: three draws across `±32`, `nextInt(64) − 32` up or down, `nextDouble` across `±32`. Whether the
/// ground there takes it (`teleport(x, y, z)@0-183`) is the world's.
pub fn enderman_teleport(pos: Vec3, random: &mut JavaRandom) -> Vec3 {
    enderman_landing(pos, random, ENDERMAN_SPAN, ENDERMAN_LIFT, ENDERMAN_DROP, Vec3::default())
}

/// `teleportTowards@47-142`: the same shape thrown sixteen blocks *away* from the target — `pos + jitter − v·16`,
/// with `v` normalized from the enderman's own side of the line: its x and z against the target's, its `getY(0.5)`
/// against the target's *eye*.
pub fn enderman_teleport_away(pos: Vec3, target: Vec3, target_eye_y: f64, random: &mut JavaRandom) -> Vec3 {
    let v = Vec3::new(pos.x - target.x, pos.y + 0.5 - target_eye_y, pos.z - target.z).normalize();
    enderman_landing(pos, random, ENDERMAN_TOWARDS_SPAN, ENDERMAN_TOWARDS_LIFT, ENDERMAN_TOWARDS_DROP,
                     v.scale(ENDERMAN_TOWARDS_AWAY))
}

/// Which of the enderman's two teleports a turn asks for (`EndermanLookForPlayerGoal.tick@73-178`): none, the random
/// teleport at once from inside two blocks, or the flight from the stare, from past sixteen blocks for thirty turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnderTeleport { None, Now, Away }

/// The chase's clock. A stare resets it, and out past sixteen blocks every thirty turns asks for a flight, restarted
/// only when the landing was taken; a refused one asks again on the next turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EndermanChase { pub ticks: i32 }

impl EndermanChase {
    pub fn tick(&mut self, stared_at: bool, dist_sqr: f64) -> EnderTeleport {
        if stared_at {
            self.ticks = 0;
            return if dist_sqr < ENDERMAN_CLOSE { EnderTeleport::Now } else { EnderTeleport::None };
        }
        if dist_sqr > ENDERMAN_CHASE {
            self.ticks += 1;
            if self.ticks >= ENDERMAN_CLOCK { return EnderTeleport::Away; }
        }
        EnderTeleport::None
    }

    /// The world took the landing: `teleportTime = 0`.
    pub fn arrived(&mut self) { self.ticks = 0; }
}

// -------------------------------------------------------------- Villager: the day and its trades

/// `data/minecraft/timeline/villager_schedule.json` (26.2): one period and two tracks of five keyframes each on the
/// overworld clock. The villager's day is `10 idle, 2000 work, 9000 meet, 11000 idle, 12000 rest` — `rest` is the
/// bed, `work` the job site its profession claims — and a baby's is `10 idle, 3000 play, 6000 idle, 10000 play, 12000
/// rest`.
pub const VILLAGER_PERIOD: i64 = 24000;
/// `Villager.<clinit>`'s `GOSSIP_COOLDOWN` and `GOSSIP_DECAY_INTERVAL` (`MAX_GOSSIP_TOPICS` is the ten of `gossip`'s
/// transfer), and `golemSpawnConditionsMet@0-24`'s sleep window.
pub const VILLAGER_GOSSIP_COOLDOWN: i64 = 1200;
pub const VILLAGER_GOSSIP_DECAY: i64 = 24000;
pub const VILLAGER_SLEEP_WINDOW: i64 = 24000;

/// What a villager is doing, the schedule's five values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VillagerActivity { Idle, Work, Meet, Rest, Play }

pub const VILLAGER_DAY: [(i64, VillagerActivity); 5] = [
    (10, VillagerActivity::Idle), (2000, VillagerActivity::Work), (9000, VillagerActivity::Meet),
    (11000, VillagerActivity::Idle), (12000, VillagerActivity::Rest)];

pub const BABY_VILLAGER_DAY: [(i64, VillagerActivity); 5] = [
    (10, VillagerActivity::Idle), (3000, VillagerActivity::Play), (6000, VillagerActivity::Idle),
    (10000, VillagerActivity::Play), (12000, VillagerActivity::Rest)];

/// The timeline's reading: the value of the last keyframe at or before the tick, wrapped by the period. Before the
/// first keyframe the track says nothing and the villager idles, its first value anyway.
pub fn villager_activity(tick: i64, baby: bool) -> VillagerActivity {
    let day = tick.rem_euclid(VILLAGER_PERIOD);
    let track = if baby { &BABY_VILLAGER_DAY[..] } else { &VILLAGER_DAY[..] };
    track.iter().rev().find(|(at, _)| day >= *at).map_or(VillagerActivity::Idle, |(_, what)| *what)
}

/// `golemSpawnConditionsMet@0-24`: a `LAST_SLEPT` memory and a sleep inside the last day. The same memory is what
/// `wantsToSpawnGolem@0-34` tests, so a villager that has not slept gathers no golem.
pub fn villager_slept_recently(last_slept: Option<i64>, now: i64) -> bool {
    last_slept.is_some_and(|slept| now - slept < VILLAGER_SLEEP_WINDOW)
}

/// `gossip@0-79`: two villagers may gossip when each is off its twelve-hundred-tick cooldown, and then both clocks
/// are set; the container moves at most ten entries (`transferFrom(other, random, 10)`). `maybeDecayGossip@0-49`
/// dates the decay the same way.
pub fn villager_gossips(now: i64, mine: i64, theirs: i64) -> bool {
    let clear = |at: i64| now < at || now >= at + VILLAGER_GOSSIP_COOLDOWN;
    clear(mine) && clear(theirs)
}

pub fn villager_gossip_decay(last_decay: i64, now: i64) -> Option<i64> {
    if last_decay == 0 { return Some(now); }
    (now >= last_decay + VILLAGER_GOSSIP_DECAY).then_some(now)
}

/// `rewardTradeXp@0-98`: the orb is worth `3 + nextInt(4)`, five more when the trade levels the villager — which also
/// arms the forty-tick merchant timer and the two-hundred-tick regeneration of `customServerAiStep@46-105`. The draw
/// is taken either way.
pub fn villager_trade_xp(random: &mut JavaRandom, levels_up: bool) -> i32 {
    let base = 3 + random.next_int(4);
    if levels_up { base + 5 } else { base }
}

// --------------------------------------------------------------- Creeper: swell, fuse and ignite

/// `Creeper`: `DEFAULT_MAX_SWELL` 30 and `DEFAULT_EXPLOSION_RADIUS` 3 (`<init>@7-14`), the two reaches of
/// `SwellGoal` (`canUse@37`, `tick@37`), the prime's sound and event (`tick@43-57`), the doubling a charged creeper's
/// blast takes (`explodeCreeper@17-29`), the two numbers of the cloud it leaves (`spawnLingeringCloud@38-84`, the
/// rest of the row is [`Cloud::shrinking`]'s) and the two items that light it (`mobInteract@6-35`).
pub const CREEPER_MAX_SWELL: i32 = 30;
pub const CREEPER_RADIUS: i32 = 3;
pub const CREEPER_CHARGED: f32 = 2.0;
pub const CREEPER_CLOSE: f64 = 9.0;
pub const CREEPER_REACH: f64 = 49.0;
pub const CREEPER_PRIME_SOUND: (f32, f32) = (1.0, 0.5);
pub const CREEPER_CLOUD_RADIUS: f32 = 2.5;
pub const CREEPER_CLOUD_DURATION: i32 = 300;
pub const CREEPER_CLOUD_SCALE: f32 = 0.25;
pub const CREEPER_IGNITERS: [&str; 2] = ["minecraft:fire_charge", "minecraft:flint_and_steel"];

/// `SwellGoal.canUse@0-49`: the goal keeps the fuse lit while it is already burning, and lights it when a live target
/// stands inside three blocks. `tick@0-87` then holds it at `1` only while the target is alive, inside seven blocks
/// and in sight, and drops it to `-1` otherwise.
pub fn creeper_wants_to_swell(dir: i32, target_alive: bool, dist_sqr: f64) -> bool {
    dir > 0 || (target_alive && dist_sqr < CREEPER_CLOSE)
}

pub fn creeper_swell_dir(target_alive: bool, dist_sqr: f64, sight: bool) -> i32 {
    if !target_alive || dist_sqr > CREEPER_REACH || !sight { -1 } else { 1 }
}

/// The fuse's state. `isIgnited()` (`tick@15-24`) forces the direction to `1` before anything else, which is what a
/// flint and steel buys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CreeperFuse {
    pub swell: i32,
    pub dir: i32,
}

/// What one tick of the fuse did, and the two one-shot facts it carries: `swellDir > 0 && swell == 0` before the step
/// (`tick@33-57`, the prime sound and `GameEvent.PRIME_FUSE`, once per fuse), and `swell >= maxSwell` after it
/// (`tick@82-102`: `explodeCreeper`, which clamps the swell to the top and marks the body dead before the blast).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CreeperTick {
    pub swell: i32,
    pub primed: bool,
    pub exploded: bool,
}

/// `Creeper.tick@0-102`: the step is added, the swell is floored at zero, and at the top it explodes.
pub fn creeper_fuse(fuse: CreeperFuse, max_swell: i32) -> CreeperTick {
    let primed = fuse.dir > 0 && fuse.swell == 0;
    let swell = (fuse.swell + fuse.dir).max(0);
    let exploded = swell >= max_swell;
    CreeperTick { swell: if exploded { max_swell } else { swell }, primed, exploded }
}

/// `getSwelling@0-22`: `lerp(partial, oldSwell, swell) / (maxSwell - 2)`, the scale the flash is drawn by — the
/// two-tick head start is why a fuse of thirty looks full at twenty-eight.
pub fn creeper_swelling(old_swell: i32, swell: i32, partial: f32, max_swell: i32) -> f32 {
    let lerped = math::lerp(f64::from(partial), f64::from(old_swell), f64::from(swell));
    (lerped / f64::from(max_swell - 2)) as f32
}

/// `explodeCreeper@17-56`: a charged creeper's power is twice the radius it holds, and the blast is
/// `ExplosionInteraction.MOB`'s — the caller's [`crate::blast`] row, not a second one.
pub fn creeper_power(radius: i32, charged: bool) -> f32 { radius as f32 * if charged { CREEPER_CHARGED } else { 1.0 } }

/// `spawnLingeringCloud@13-138`: a creeper that died carrying effects leaves a radius-`2.5` cloud lasting
/// `300` ticks — the two numbers [`Cloud::shrinking`] takes — and its effects are scaled by
/// [`CREEPER_CLOUD_SCALE`].
pub const fn creeper_cloud() -> Cloud { Cloud::shrinking(CREEPER_CLOUD_RADIUS, CREEPER_CLOUD_DURATION) }

/// `mobInteract@6-23` and `@61-118`: anything in [`CREEPER_IGNITERS`] lights the fuse with one pitch draw.
pub fn creeper_ignite_pitch(random: &mut JavaRandom) -> f32 { random.next_float() * 0.4 + 0.8 }

// ----------------------------------------------------- Piglin: the barter, the anger and the crossbow

/// `PiglinAi`: the anger's life, the admire's length and a player's blow's memory (`<clinit>@17-58`), and the fight's
/// three rows — the crossbow's minimum distance, its strafe, the melee's cooldown (`initFightActivity@19-62`).
pub const PIGLIN_ANGER_DURATION: i64 = 600;
pub const PIGLIN_ADMIRE: i32 = 119;
pub const PIGLIN_HIT_MEMORY: i64 = 400;
pub const PIGLIN_BABY_FLEE: i64 = 100;
pub const PIGLIN_CROSSBOW_DIST: f64 = 5.0;
pub const PIGLIN_STRAFE: f32 = 0.75;
pub const PIGLIN_MELEE_COOLDOWN: i32 = 20;
pub const PIGLIN_BARTER_ITEM: &str = "minecraft:gold_ingot";
/// `data/minecraft/loot_table/gameplay/piglin_bartering.json` (26.2): one roll over nineteen entries, total weight 469.
pub const PIGLIN_BARTER_TOTAL: i32 = 469;
pub const PIGLIN_BARTER_TABLE: [(&str, i32); 19] = [
    ("minecraft:book", 5), ("minecraft:iron_boots", 8), ("minecraft:potion", 8),
    ("minecraft:splash_potion", 8), ("minecraft:potion", 10), ("minecraft:iron_nugget", 10),
    ("minecraft:ender_pearl", 10), ("minecraft:dried_ghast", 10), ("minecraft:string", 20),
    ("minecraft:quartz", 20), ("minecraft:obsidian", 40), ("minecraft:crying_obsidian", 40),
    ("minecraft:fire_charge", 40), ("minecraft:leather", 40), ("minecraft:soul_sand", 40),
    ("minecraft:nether_brick", 40), ("minecraft:spectral_arrow", 40), ("minecraft:gravel", 40),
    ("minecraft:blackstone", 40),
];

/// `getBarterResponseItems@0-49` over that table: one weighted draw. It is the *table's* own `random_sequence`
/// (`LootContextParamSets.PIGLIN_BARTER`), never the piglin's.
pub fn piglin_barter(roll: i32) -> &'static str {
    let mut left = roll;
    for (item, weight) in PIGLIN_BARTER_TABLE {
        left -= weight;
        if left < 0 { return item; }
    }
    PIGLIN_BARTER_TABLE[PIGLIN_BARTER_TABLE.len() - 1].0
}

/// What a piglin's off hand does when it is emptied (`stopHoldingOffHandItem@0-149`): an adult that finished admiring
/// a bartering item throws the loot to its player, anything else adult is worn and what will not fit goes to the
/// inventory, and gold still being admired is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffHand { Throw, Equip, Hold }

pub fn piglin_off_hand(adult: bool, barter_currency: bool, admire_finished: bool) -> OffHand {
    if !adult { return OffHand::Equip; }
    match (barter_currency, admire_finished) {
        (true, true) => OffHand::Throw,
        (true, false) => OffHand::Hold,
        (false, _) => OffHand::Equip,
    }
}

/// Who a piglin was hit by, the cases `wasHurtBy@0-150` sorts apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PiglinFoe { Piglin, Player, Hoglin, Other }

/// What one blow grants: a player's disables admiring for [`PIGLIN_HIT_MEMORY`], a baby flees for [`PIGLIN_BABY_FLEE`]
/// instead of answering, and anything else is retaliation — the attacker becomes the anger target for
/// [`PIGLIN_ANGER_DURATION`] (`setAngerTarget@0-104`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PiglinHurt {
    pub admiring_disabled: i64,
    pub flee: i64,
    pub anger: bool,
}

pub fn piglin_hurt(by: PiglinFoe, baby: bool) -> PiglinHurt {
    if by == PiglinFoe::Piglin { return PiglinHurt { admiring_disabled: 0, flee: 0, anger: false }; }
    let player = by == PiglinFoe::Player;
    PiglinHurt {
        admiring_disabled: if player { PIGLIN_HIT_MEMORY } else { 0 },
        flee: if player && baby { PIGLIN_BABY_FLEE } else { 0 },
        anger: !baby,
    }
}

/// `BackUpIfTooClose.create(5, 0.75f)` (`initFightActivity@19-22`): a piglin whose target stands inside five blocks
/// strafes back at `-0.75` instead of closing.
pub fn piglin_backs_off(dist_sqr: f64) -> bool { dist_sqr < PIGLIN_CROSSBOW_DIST * PIGLIN_CROSSBOW_DIST }

/// `CrossbowItem.getChargeDuration@0-17` over `EnchantmentHelper.modifyCrossbowChargingTime@0-28`:
/// `floor(max(0, 1.25 - 0.25·level) * 20)` — twenty-five ticks plain, twenty at Quick Charge I, ten at III. The shot
/// follows when the charge is full (`CrossbowAttack`); the melee sharing the same fight row waits
/// [`PIGLIN_MELEE_COOLDOWN`].
pub fn piglin_crossbow_charge(quick_charge: i32) -> i32 {
    let base = 1.25 - 0.25 * quick_charge as f32;
    math::floor_f32(base.max(0.0) * 20.0)
}

// ------------------------------------------------------------------ OminousItemSpawner
//
// The trial spawner's throw: a marker that holds one piece of a stack, one clock, and the body it makes
// when the clock runs out. The clock's three numbers and the tick that reads them are `population`'s
// (`create@12-27`, `tickServer@0-54`); what is here is what the spawner *makes*, where, and how it goes.

/// `SPAWN_ITEM_DELAY_MIN`, `SPAWN_ITEM_DELAY_MAX`, `TICKS_BEFORE_ABOUT_TO_SPAWN_SOUND`, `create` and
/// `tickServer` are [`crate::population`]'s rows: this module reads them and states none of them twice.
pub use crate::population::{
    ominous_tick, spawn_item_after, Ominous, SPAWN_ITEM_DELAY_MAX, SPAWN_ITEM_DELAY_MIN,
    SPAWN_ITEM_SOUND_LEAD,
};

/// `readAdditionalSaveData@0-37` and `addAdditionalSaveData@0-37`: the clock's tag is a `long` that
/// `getLongOr(…, 0L)` defaults to `0`, so a spawner loaded without it spawns on its next tick; the
/// stack's own key (`item`) is written only while the stack is not empty.
pub const OMINOUS_TAG_SPAWN_AFTER: &str = "spawn_item_after_ticks";
pub const OMINOUS_SAVED_SPAWN_AFTER: i64 = 0;

/// What one server tick of the spawner owes, in the jar's order (`@0-54`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OminousTurn {
    /// `@0-31`: neither test holds.
    Wait,
    /// `@0-31`: `tickCount == spawnItemAfterTicks - 36`, the `TRIAL_SPAWNER_ABOUT_TO_SPAWN_ITEM` sound at
    /// the spawner's own cell, neutral source, no volume and no pitch.
    Sound,
    /// `@32-53`: `tickCount >= spawnItemAfterTicks` — the item first, then `kill(ServerLevel)`, so the
    /// body removes *itself* on the tick it spawns and is never seen holding a spent stack.
    Spawn,
}

/// The two tests are independent in the jar and cannot both hold — the sound is `36` ticks *before* the
/// spawn, and from `spawn_after` on the spawn's `>=` holds every tick — so the turn is one ladder.
#[inline]
pub const fn ominous_turn(tick_count: i64, spawn_after: i64) -> OminousTurn {
    if tick_count >= spawn_after {
        OminousTurn::Spawn
    } else if tick_count == spawn_after - SPAWN_ITEM_SOUND_LEAD {
        OminousTurn::Sound
    } else {
        OminousTurn::Wait
    }
}

/// `tickClient@0-20`: the client draws nothing but its own particles, and only on every fifth game tick.
pub const OMINOUS_PARTICLE_PERIOD: i64 = 5;

#[inline]
pub const fn ominous_particles_due(game_time: i64) -> bool { game_time % OMINOUS_PARTICLE_PERIOD == 0 }

/// `addParticles@9-60`: `nextIntBetweenInclusive(1, 3)` — `1 + nextInt(3)` — once per call, and each
/// particle thrown to `getX() + 0.4 * (nextGaussian - nextGaussian)` on each axis in x, y, z order, two
/// draws an axis with the second subtracted (`@122-164` hands that target as `vectorTo`, the velocity).
pub const OMINOUS_PARTICLES: (i32, i32) = (1, 3);
pub const OMINOUS_PARTICLE_SPREAD: f64 = 0.4;

#[inline]
pub fn ominous_particle_count(draw: i32) -> i32 {
    OMINOUS_PARTICLES.0 + draw.rem_euclid(OMINOUS_PARTICLES.1 - OMINOUS_PARTICLES.0 + 1)
}

#[inline]
pub fn ominous_particle_target(pos: Vec3, draws: [[f64; 2]; 3]) -> Vec3 {
    let axis = |base: f64, d: [f64; 2]| base + OMINOUS_PARTICLE_SPREAD * (d[0] - d[1]);
    Vec3::new(axis(pos.x, draws[0]), axis(pos.y, draws[1]), axis(pos.z, draws[2]))
}

/// What `spawnItem@26-94` makes of the stack it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OminousSpawn {
    /// `@40-64`: the item implements `ProjectileItem`, so it is thrown by `spawnProjectile`.
    Projectile,
    /// `@67-94`: an `ItemEntity` at the spawner's own `(getX(), getY(), getZ())`, added fresh — it is not
    /// thrown and it starts at rest.
    Item,
}

/// `@26-33` refuses an empty stack before the level is read, so a spawner that lost its item ends without
/// a sound and without a body.
#[inline]
pub const fn ominous_spawn_kind(item_empty: bool, is_projectile_item: bool) -> Option<OminousSpawn> {
    if item_empty { None } else if is_projectile_item { Some(OminousSpawn::Projectile) } else { Some(OminousSpawn::Item) }
}

/// `spawnProjectile@23-26` and `@37-83`: the shot is `Direction.DOWN`'s step, `(0.0, -1.0, 0.0)`, handed to
/// `Projectile.spawnProjectileUsingShoot` with the item's own `DispenseConfig.power()` and `uncertainty()`;
/// the new projectile is then given the spawner as its owner, so a potion it throws is the spawner's.
/// `spawnItem@95-118` raises the level event at the spawner's cell with datum `1` and the `ENTITY_PLACE`
/// game event at its own position, thrown body or dropped item.
pub const OMINOUS_SHOT: [f64; 3] = [0.0, -1.0, 0.0];
pub const OMINOUS_SPAWN_EVENT: (i32, i32) = (3021, 1);

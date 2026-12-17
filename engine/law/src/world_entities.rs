//! The seven entities the mob table does not hold (26.2): the dragon's breath cloud, the evoker's
//! fangs, the eye of ender, the firework rocket, the lightning bolt, the lead knot and the snow golem.
//! Read out of `server-26.2.jar` with `javap -p -c -constants`; `Class.method@N` is a bytecode offset
//! in that method. Rows held once elsewhere are used, not copied: a strike's fire count is
//! [`crate::weather::strike_fire_spread`], the rocket's boost [`crate::elytra`]'s, the effects [`crate::effects`]'.

use crate::effects::{EffectKind, MobEffectInstance};
use crate::math::{self, JavaRandom};
use crate::weather::Difficulty;
use crate::{Aabb, BlockPos, Vec3};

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

/// The cloud's four clocks, its radius and its three ways of spending it
/// (`AreaEffectCloud.<init>(EntityType, Level)@6-62`).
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

/// One server tick of a cloud. `tick` is `Entity.tickCount`, already advanced by `Entity.tick`. `effects`
/// is the potion contents as `forEachEffect` publishes them — its emptiness is `PotionContents.hasEffects`
/// (`@140-159`) — and `victims` is every `LivingEntity` in its bounding box (`@194-208`).
pub fn cloud_tick(cloud: &mut Cloud, tick: i32, effects: &[MobEffectInstance], victims: &mut [CloudVictim]) -> CloudTick {
    if cloud.duration != CLOUD_INFINITE && tick - cloud.wait_time >= cloud.duration {
        return CloudTick::Expired;
    }
    let waiting = tick < cloud.wait_time;
    if waiting != cloud.waiting {
        cloud.waiting = waiting;
    }
    if waiting {
        return CloudTick::Waiting;
    }
    // The jar keeps the stepped radius in a local `f` and stores it through `setRadius`, whose clamp
    // can disagree past 32 — the local is what the sweep tests.
    let mut radius = cloud.radius;
    if cloud.radius_per_tick != 0.0 {
        radius += cloud.radius_per_tick;
        if radius < CLOUD_FLOOR {
            return CloudTick::Consumed(Vec::new());
        }
        cloud.set_radius(radius);
    }
    if tick % CLOUD_SWEEP != 0 {
        return CloudTick::Swept(Vec::new());
    }
    // `@119-159`: the purge on a due deadline (`tickCount >= value`), then the outright clear an
    // empty effect list takes.
    for victim in victims.iter_mut() {
        if effects.is_empty() || victim.until.is_some_and(|until| until <= tick) {
            victim.until = None;
        }
    }
    if effects.is_empty() {
        return CloudTick::Swept(Vec::new());
    }
    // `@340-348`: the reach is `(double) (radius * radius)`, the square taken in f32.
    let reach = f64::from(radius * radius);
    let mut applied = Vec::new();
    for (index, victim) in victims.iter_mut().enumerate() {
        if victim.until.is_some() || !victim.affected || !victim.clear {
            continue;
        }
        if victim.dx * victim.dx + victim.dz * victim.dz > reach {
            continue;
        }
        victim.until = Some(tick + cloud.reapplication_delay);
        applied.push(index);
        if cloud.radius_on_use != 0.0 {
            radius += cloud.radius_on_use;
            if radius < CLOUD_FLOOR {
                return CloudTick::Consumed(applied);
            }
            cloud.set_radius(radius);
        }
        if cloud.duration_on_use != 0 && cloud.duration != CLOUD_INFINITE {
            cloud.duration += cloud.duration_on_use;
            if cloud.duration <= 0 {
                return CloudTick::Consumed(applied);
            }
        }
    }
    CloudTick::Swept(applied)
}

/// `MobEffectInstance.withScaledDuration@387-401` through `mapDuration@403-418` and
/// `lambda$withScaledDuration$0@897-906`: an infinite (`-1`) or spent (`0`) duration comes back
/// unchanged, everything else is `max(Mth.floor(duration * scale), 1)`.
pub fn scaled_duration(duration: i32, scale: f32) -> i32 {
    if duration == CLOUD_INFINITE || duration == 0 { duration } else { math::floor_f32(duration as f32 * scale).max(1) }
}

/// `MobEffect.isInstantaneous`: false in the base (`@142-145`), true in the `InstantenousMobEffect`
/// subclasses — three of the nine kinds [`EffectKind`] holds, which `serverTick@407-476` applies
/// rather than adds.
pub fn is_instantaneous(kind: EffectKind) -> bool {
    matches!(kind, EffectKind::InstantHealth | EffectKind::InstantDamage | EffectKind::Saturation)
}

/// One effect of the cloud's list as the sweep lands it: the instance with its duration scaled by
/// `potionDurationScale`, and whether it is applied at once or added (`@407-476`).
pub fn cloud_effect(effect: MobEffectInstance, scale: f32) -> (MobEffectInstance, bool) {
    let scaled = MobEffectInstance::new(effect.kind, scaled_duration(effect.duration, scale), effect.amplifier);
    (scaled, is_instantaneous(effect.kind))
}

// ----------------------------------------------------------------------- EvokerFangs

/// `lifeTicks`' start (`<init>@11-14`), the tick the bite lands on (`tick@238-244`), the damage both sources
/// carry (`dealDamageTo@37`, `@89`), the bite's `0.2` inflate (`@257-264`), the box
/// `EntityTypes.EVOKER_FANGS@2087` gives it and the rise's `20.0f` (`getAnimationProgress@22-30`).
pub const FANGS_LIFE: i32 = 22;
pub const FANGS_BITE: i32 = -8;
pub const FANGS_DAMAGE: f32 = 6.0;
pub const FANGS_REACH: f64 = 0.2;
pub const FANGS_WIDTH: f64 = 0.5;
pub const FANGS_HEIGHT: f64 = 0.8;
pub const FANGS_RISE: f32 = 20.0;

/// The fangs' server state: `warmupDelayTicks`, `lifeTicks`, `sentSpikeEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fangs {
    pub warmup: i32,
    pub life: i32,
    /// `sentSpikeEvent` (`@305-323`).
    pub announced: bool,
}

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
    pub const fn new(warmup: i32) -> Self { Self { warmup, life: FANGS_LIFE, announced: false } }

    /// The server half of `tick@224-344`: the warmup counts down and does nothing at or above zero,
    /// the bite fires once on `-8`, the spike event goes out once below zero, and `lifeTicks` runs out
    /// 23 ticks after that.
    pub fn tick(&mut self) -> FangsTick {
        self.warmup -= 1;
        if self.warmup >= 0 {
            return FangsTick { bite: false, announced: false, gone: false };
        }
        let bite = self.warmup == FANGS_BITE;
        let announced = !self.announced;
        self.announced = true;
        self.life -= 1;
        FangsTick { bite, announced, gone: self.life < 0 }
    }

    /// The bite's reach at `pos` (`@247-267`): the fangs' `0.5` by `0.8` box, inflated by `0.2` sideways.
    pub fn reach(&self, pos: Vec3) -> Aabb {
        let (half, out) = (FANGS_WIDTH / 2.0, FANGS_REACH);
        let (x, z) = (pos.x - half - out, pos.z - half - out);
        Aabb::ordered(x, pos.y, z, pos.x + half + out, pos.y + FANGS_HEIGHT, pos.z + half + out)
    }
}

/// Where one target stands against the fangs' owner, the two tests of `dealDamageTo@5-50`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alliance {
    /// The owner itself (`@19-24`).
    Owner,
    /// `owner.isAlliedTo(target)` (`@45-53`).
    Ally,
    /// Neither.
    Other,
}

/// What `dealDamageTo@0-104` does to one target: nothing for the dead, the invulnerable, the owner and
/// its allies (`@5-24`, `@45-53`), `magic()` with no owner (`@25-42`) and `indirectMagic` with one
/// (`@54-101`), both for [`FANGS_DAMAGE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FangsHit {
    Nothing,
    Magic,
    Owned,
}

/// `EvokerFangs.dealDamageTo`'s two gates and two sources.
pub fn fangs_hit(alive: bool, invulnerable: bool, owner: Option<Alliance>) -> FangsHit {
    if !alive || invulnerable {
        return FangsHit::Nothing;
    }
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

/// The flight's 80 ticks (`tick@108-114`), the `nextInt(5)` survival draw (`signalTo@69-88`), the `12`
/// and `8` of a far signal (`@14-19`, `TOO_FAR_*`), and the approach's three numbers:
/// `Mth.lerp(0.0025, delta.horizontalDistance, len)`, the `0.8` under a block (`@53-74`) and the
/// `0.015` climb (`@102-124`).
pub const EYE_LIFE: i32 = 80;
pub const EYE_SURVIVE_DRAWS: i32 = 5;
pub const EYE_FAR: f64 = 12.0;
pub const EYE_LIFT: f64 = 8.0;
pub const EYE_APPROACH: f64 = 0.0025;
pub const EYE_NEAR: f64 = 0.8;
pub const EYE_CLIMB: f64 = 0.015;

/// The eye's flight: its position and velocity, the place it was signalled to, and the survival draw
/// `signalTo` makes (`@116-167`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyeOfEnder {
    pub pos: Vec3,
    pub delta: Vec3,
    pub target: Vec3,
    pub life: i32,
    /// `surviveAfterDeath`: whether the eye becomes an item or bursts (`@140-197`).
    pub survive: bool,
}

/// How the eye's flight ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EyeOutcome {
    /// `@88-114`: still flying.
    Flew,
    /// `@147-182`: the eye survived the shatter and drops its item where it fell.
    Dropped,
    /// `@185-197`: level event 2003, the eye is gone and nothing drops.
    Burst,
}

impl EyeOfEnder {
    /// `signalTo@0-91`: the target pulled to twelve blocks and lifted eight when the aim is further off, the
    /// life reset to zero, and the survival draw. A thrown eye starts with no velocity (`Entity`'s zero), so
    /// the first tick's approach reads a horizontal speed of zero.
    pub fn signal_to(pos: Vec3, aim: Vec3, survive: bool) -> Self {
        let off = aim.minus(pos);
        let far = (off.x * off.x + off.z * off.z).sqrt();
        let target = if far > EYE_FAR {
            pos.plus(Vec3::new(off.x / far * EYE_FAR, EYE_LIFT, off.z / far * EYE_FAR))
        } else {
            aim
        };
        Self { pos, delta: Vec3::default(), target, life: 0, survive }
    }

    /// The server face of `tick@167-200`: the eye moves by its velocity, is pulled toward the signal,
    /// and on `life > 80` shatters — into an item when it survived, into particles when not.
    pub fn tick(&mut self) -> EyeOutcome {
        let next = self.pos.plus(self.delta);
        self.delta = eye_delta(self.delta, next, self.target);
        self.pos = next;
        self.life += 1;
        if self.life <= EYE_LIFE { EyeOutcome::Flew } else if self.survive { EyeOutcome::Dropped } else { EyeOutcome::Burst }
    }
}

/// `EyeOfEnder.updateDeltaMovement@0-128`, in the jar's own order: `g = lerp(0.0025,
/// delta.horizontalDistance, len)`, both speeds `* 0.8` under one block, the climb `h + (±1 - h) * 0.015`,
/// and the direction scaled by `g / len`. `len == 0` divides by zero, as the jar does.
pub fn eye_delta(delta: Vec3, pos: Vec3, target: Vec3) -> Vec3 {
    let dir = Vec3::new(target.x - pos.x, 0.0, target.z - pos.z);
    let len = dir.length_sqr().sqrt();
    let horizontal = (delta.x * delta.x + delta.z * delta.z).sqrt();
    let (mut g, mut h) = (math::lerp(EYE_APPROACH, horizontal, len), delta.y);
    if len < 1.0 {
        g *= EYE_NEAR;
        h *= EYE_NEAR;
    }
    // `@76-100` reads `pos.y - delta.y`, which is the eye's own Y: up when the signal is above it.
    let climb = if pos.y - delta.y < target.y { 1.0 } else { -1.0 };
    dir.scale(g / len).plus(Vec3::new(0.0, h + (climb - h) * EYE_CLIMB, 0.0))
}

/// `signalTo@69-88`: the survival draw, `nextInt(5) > 0`.
pub fn eye_survives(random: &mut JavaRandom) -> bool { random.next_int(EYE_SURVIVE_DRAWS) > 0 }

// ------------------------------------------------------------------ FireworkRocketEntity

/// `tick@267-301`'s lift and drag (`1.15`, or `1.0` once the rocket has hit something sideways),
/// `<init>@111-141`'s `lifetime = 10 * (1 + flight)` plus `nextInt(6)` and `nextInt(7)`, and
/// `dealExplosionDamage`'s `5.0f + 2.0f * explosions` (`@16-29`) over `inflate(5.0)` with the
/// `distanceToSqr > 25.0` gate (`@77-104`).
pub const ROCKET_LIFT: f64 = 0.04;
pub const ROCKET_DRAG: f64 = 1.15;
pub const ROCKET_BLOCKED_DRAG: f64 = 1.0;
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
    if shot_at_angle {
        return delta;
    }
    let drag = if horizontal_collision { ROCKET_BLOCKED_DRAG } else { ROCKET_DRAG };
    Vec3::new(delta.x * drag, delta.y * drag, delta.z * drag).plus(Vec3::new(0.0, ROCKET_LIFT, 0.0))
}

/// `dealExplosionDamage@0-29`: `5.0f + 2.0f * explosions`, or `0.0f` — which is the blast not happening
/// at all (`@30-33`).
pub fn rocket_damage(explosions: usize) -> f32 {
    if explosions == 0 { 0.0 } else { ROCKET_DAMAGE + ROCKET_DAMAGE_PER_EXPLOSION * explosions as f32 }
}

/// `dealExplosionDamage@140-310`: whether a target `offset` away is hurt, and for how much —
/// `f * (float) Math.sqrt((5.0 - distanceTo) / 5.0)` where `f` is [`rocket_damage`]; `clear` is the two-probe
/// `level.clip` answer of `@174-258`. The gate and the fade are the same five blocks read twice, and the
/// readings are not reciprocal: `distanceToSqr` stays in f64, `distanceTo` (`Entity.distanceTo@0-50`)
/// narrows each axis to f32 before squaring.
pub fn rocket_hurt(explosions: usize, offset: Vec3, clear: bool) -> Option<f32> {
    let f = rocket_damage(explosions);
    if f == 0.0 || !clear || offset.length_sqr() > ROCKET_RADIUS * ROCKET_RADIUS {
        return None;
    }
    let (dx, dy, dz) = (offset.x as f32, offset.y as f32, offset.z as f32);
    let distance = math::sqrt(dx * dx + dy * dy + dz * dz);
    Some(f * ((ROCKET_RADIUS - f64::from(distance)) / ROCKET_RADIUS).sqrt() as f32)
}

// --------------------------------------------------------------------- LightningBolt

/// `START_LIFE`, `DAMAGE_RADIUS` with the `6.0` its box reaches up (`tick@414-486`), `flashes = nextInt(3) +
/// 1` (`<init>@31-44`), the `nextInt(10)` a re-light is tested against (`tick@327-343`), and
/// `Entity.thunderHit`'s `5.0f` and eight seconds (`@17-37`).
pub const BOLT_LIFE: i32 = 2;
pub const BOLT_DAMAGE_RADIUS: f64 = 3.0;
pub const BOLT_HEIGHT: f64 = 6.0;
pub const BOLT_FLASHES: i32 = 3;
pub const BOLT_FLASH_SPAN: i32 = 10;
pub const BOLT_DAMAGE: f32 = 5.0;
pub const BOLT_IGNITE: f32 = 8.0;

/// The bolt's four fields (`<init>@6-47`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bolt {
    pub life: i32,
    /// `flashes`, the number of times the bolt can re-light.
    pub flashes: i32,
    /// `seed`, drawn once per flash; the renderer's only.
    pub seed: i64,
    /// `visualOnly`: a lightning rod's charge, which draws no fire and hurts nobody.
    pub visual_only: bool,
}

/// What one tick of a bolt did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoltTick {
    /// `tick@4-156`: the strike tick, `life == 2`, when the rod is powered and the copper cleared.
    pub struck: bool,
    /// `spawnFire`'s spread: [`crate::weather::strike_fire_spread`] on the strike, `Some(0)` on a re-light
    /// (`@374-376`), `None` when the difficulty spares the strike (`@118-136`) or the bolt is visual-only.
    pub fire: Option<u32>,
    /// `tick@379-411`: the bolt is alight, so the damage pass runs over the `3.0` box.
    pub alight: bool,
    /// `tick@327-376`: the flash re-lit; the seed was drawn again.
    pub relit: bool,
    /// `tick@176-324`: the last flash is spent and the bolt discards.
    pub gone: bool,
}

impl Bolt {
    /// `<init>@13-44`: `life = 2`, then `seed = nextLong()`, then `flashes = nextInt(3) + 1` — the seed's
    /// draw comes first, and both are the entity's own RNG.
    pub fn new(random: &mut JavaRandom) -> Self {
        let seed = random.next_long();
        let flashes = random.next_int(BOLT_FLASHES) + 1;
        Self { life: BOLT_LIFE, flashes, seed, visual_only: false }
    }

    /// `tick@102-379` on the server: the strike, the flash countdown, and the `random.nextInt(10)` of a
    /// re-light, drawn only when a flash is left (`@327-343`).
    pub fn tick(&mut self, difficulty: Difficulty, random: &mut JavaRandom) -> BoltTick {
        let mut tick = BoltTick { struck: false, fire: None, alight: false, relit: false, gone: false };
        if self.life == BOLT_LIFE {
            tick.struck = true;
            if !self.visual_only {
                let spread = crate::weather::strike_fire_spread(difficulty);
                tick.fire = (spread > 0).then_some(spread);
            }
        }
        self.life -= 1;
        if self.life < 0 {
            if self.flashes == 0 {
                tick.gone = true;
            } else if self.life < -random.next_int(BOLT_FLASH_SPAN) {
                self.flashes -= 1;
                self.life = 1;
                self.seed = random.next_long();
                tick.relit = true;
                tick.fire = (!self.visual_only).then_some(0);
            }
        }
        // `@379-411`: the alight test is on the decremented (and possibly re-lit) life, and a visual-only
        // bolt skips the damage pass.
        tick.alight = self.life >= 0 && !self.visual_only;
        tick
    }

    /// `tick@414-486`: the box the damage pass hurts — `AABB.inflate(3.0)` of the bolt's zero-sized box,
    /// which reaches `6.0` up rather than `3.0`.
    pub fn reach(&self, pos: Vec3) -> Aabb {
        let (r, up) = (BOLT_DAMAGE_RADIUS, BOLT_HEIGHT);
        Aabb::ordered(pos.x - r, pos.y - r, pos.z - r, pos.x + r, pos.y + up + r, pos.z + r)
    }
}

/// `Entity.thunderHit@0-24`: the strike adds one to the fire count and, when that lands on zero — a mob
/// at the `-1` reset — lights it for [`BOLT_IGNITE`] seconds. Then [`BOLT_DAMAGE`].
pub fn thunder_ignite(remaining_fire: i32) -> Option<f32> { (remaining_fire + 1 == 0).then_some(BOLT_IGNITE) }

/// The three mobs whose `thunderHit` is more than the base one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThunderTarget {
    Pig,
    Creeper,
    Villager,
    Other,
}

/// What a strike leaves behind besides the fire and the damage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strike {
    /// The base `Entity.thunderHit` only: the fire and the `5.0`.
    Hurt,
    /// `Pig.thunderHit@11-44` and `Villager.thunderHit@23-46`: `convertTo(type, single(...))`.
    Converted(&'static str),
    /// `Creeper.thunderHit@6-20`: `DATA_IS_POWERED = true`.
    Charged,
}

/// `Pig.thunderHit@408-437` (`ZOMBIFIED_PIGLIN`), `Villager.thunderHit@1560-1594` (`WITCH`) and
/// `Creeper.thunderHit@450-462`: the first two convert only above peaceful (`@0-7` of each, with the
/// base `thunderHit` as the fallback a refused conversion takes), the creeper always charges.
pub fn thunder_strike(target: ThunderTarget, peaceful: bool) -> Strike {
    match target {
        ThunderTarget::Pig if !peaceful => Strike::Converted("minecraft:zombified_piglin"),
        ThunderTarget::Villager if !peaceful => Strike::Converted("minecraft:witch"),
        ThunderTarget::Creeper => Strike::Charged,
        _ => Strike::Hurt,
    }
}

/// `LightningBolt.spawnFire@28-195`: the cells a strike visits, its own cell first (`@42-85`) and then
/// `spread` draws of `BlockPos.offset(nextInt(3) - 1, ...)` (`@91-192`), three draws per cell in x, y, z
/// order. Whether a cell takes the fire is the world's: [`crate::weather::strike_ignites`].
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

/// `OFFSET_Y` and `recalculateBoundingBox@21-24`: the knot sits a 0.5, 0.375, 0.5 above the fence's corner,
/// in `EntityTypes.LEASH_KNOT@3503`'s `sized(0.375f, 0.5f)` box; `getPickResult@379-385` hands back a lead.
pub const KNOT_OFFSET_Y: f64 = 0.375;
pub const KNOT_WIDTH: f64 = 0.375;
pub const KNOT_HEIGHT: f64 = 0.5;
pub const KNOT_DROP: &str = "minecraft:lead";

/// `recalculateBoundingBox@0-107`: the anchor the knot's box is built from.
pub fn knot_anchor(pos: BlockPos) -> Vec3 {
    Vec3::new(pos[0] as f64 + 0.5, pos[1] as f64 + KNOT_OFFSET_Y, pos[2] as f64 + 0.5)
}

/// `recalculateBoundingBox@40-107`: `(x ± w/2, y .. y + h, z ± w/2)` around the anchor.
pub fn knot_box(pos: BlockPos) -> Aabb {
    let (a, half) = (knot_anchor(pos), KNOT_WIDTH / 2.0);
    Aabb::ordered(a.x - half, a.y, a.z - half, a.x + half, a.y + KNOT_HEIGHT, a.z + half)
}

/// `survives@246-257`: a knot lives while its own cell is still in `BlockTags.FENCES`.
pub fn knot_survives(fence: bool) -> bool { fence }

/// `notifyLeasheeRemoved@0-16`: a knot that holds no leash discards. One rule, not two: the knot exists
/// exactly while it holds something.
pub fn knot_holds(leashes: usize) -> bool { leashes > 0 }

/// What one click on a knot moved, and whether it was claimed (`interact@128-243`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnotClick {
    /// The mobs leashed to the player that took the knot, `Leashable.setLeashedTo(knot, true)`.
    pub tied: Vec<usize>,
    /// The mobs leashed to the knot that went back to the player, `@144-204`.
    pub released: Vec<usize>,
    /// `@207-232`: `BLOCK_ATTACH`, `LEAD_TIED` and a `SUCCESS`; otherwise the block's own click.
    pub claimed: bool,
}

/// `LeashFenceKnotEntity.interact@63-243`: first every leashable the player holds that will take the knot,
/// and — only when none did and the click is not a secondary use — every leashable the knot holds that
/// will take the player. `tied` and `bound` carry `canHaveALeashAttachedTo`, the leashable's own answer.
pub fn knot_interact(tied: &[bool], bound: &[bool], secondary_use: bool) -> KnotClick {
    let mut click = KnotClick { tied: Vec::new(), released: Vec::new(), claimed: false };
    for (index, attachable) in tied.iter().enumerate() {
        if *attachable {
            click.tied.push(index);
        }
    }
    if click.tied.is_empty() && !secondary_use {
        for (index, attachable) in bound.iter().enumerate() {
            if *attachable {
                click.released.push(index);
            }
        }
    }
    click.claimed = !click.tied.is_empty() || !click.released.is_empty();
    click
}

// ------------------------------------------------------------------------- SnowGolem

/// `PUMPKIN_FLAG`, the bit `setPumpkin@0-60` writes in `DATA_PUMPKIN_ID`; the four-cell trail and its
/// quarter-block corner (`aiStep@87-145`); the melt's `1.0f` of `damageSources().onFire()`
/// (`aiStep@44-57`); and `EntityTypes.SNOW_GOLEM@5594-5602`'s `sized(0.7f, 1.9f)`.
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

/// `EnvironmentAttributeSystem.getValue(SNOW_GOLEM_MELTS, pos)`: a biome that states it answers, one that
/// does not inherits the dimension type's, and the default is false.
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

/// `mobInteract@0-79` with `readyForShearing@386-390`: only shears on a golem still wearing the pumpkin
/// shear it, and anything else is a `PASS` the caller must not claim.
pub fn shearable(flags: i8, shears: bool) -> bool { shears && has_pumpkin(flags) }

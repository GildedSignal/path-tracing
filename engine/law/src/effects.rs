//! The status-effect law of the 26.2 server jar: `LivingEntity.tickEffects` (server branch),
//! `LivingEntity.removeAllEffects`, `MobEffectInstance.tickServer`, and the per-effect rules.
//!
//! An effect is a [`Row`]: `MobEffects.<clinit>`'s registration data (category, colour, particle,
//! `withSoundOnAdded`, `setBlendDuration`, the one `addAttributeModifier` template) plus the three
//! answers every `MobEffect` subclass gives — `shouldApplyEffectTickThisTick` ([`TickRule`]),
//! `applyEffectTick` ([`Verb`]), and the event hooks `onMobRemoved` / `onMobHurt` ([`Removed`],
//! [`Hurt`]). `MobEffectInstance` asks its row instead of matching on the kind, so a new effect is a
//! row of `tests/data/effects.tsv` and one line of the table, not a new arm in four functions.
//!
//! The book cannot see the level, so the two effects that read it (bad and raid omen) take its
//! facts as an argument, the way `env_damage::Exposure` passes a contact down. The removal events
//! (`wind_charged`, `weaving`, `oozing`) and the hurt event (`infested`) take the two randoms the
//! jar splits them across — the body's and the level's — and hand back what the level executes.
//!
//! The tick state machine is copied from `MobEffectInstance.tickServer`
//! (javap offsets cited per function). Resource deltas execute the jar's own
//! `heal` / `hurtServer`+`actuallyHurt` semantics for a bare survival player
//! (no armor, no resistance, no enchantments): the hurt cooldown window is the
//! same `LivingEntity.hurtServer` offsets 184-258 law already ported as
//! `HurtCooldown`/`core::window` in `core.rs`; `p.absorption`
//! covers `LivingEntity.actuallyHurt` offsets 27-144; health clamps are
//! `LivingEntity.setHealth` (`Mth.clamp(v, 0, max)`).
//!
//! Server wiring: `LivingEntity.baseTick` calls `tickEffects` at offset 604,
//! before `Player.aiStep` runs the food/exhaustion law, and decrements the hurt
//! cooldown in the same pass. A tick here assumes that decrement already
//! happened (`ServerResourceEvent::HurtCooldownTick`).

use crate::basis::clock::in_phase;
use crate::certificate::{Certificate, Class, Deps};
use crate::items::rest_seat;
use crate::math::JavaRandom;
use crate::state::PlayerState;

/// The kit's verbs for the effects the bot's plan consumes. A block is its
/// answers to the kit's verbs; an effect is its answers to these.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EffectKind {
    Poison,
    Wither,
    Regeneration,
    Hunger,
    InstantHealth,
    InstantDamage,
    Saturation,
    Absorption,
    HealthBoost,
    /// `MobEffects.<clinit>` offset 332: BENEFICIAL, colour 16750848, no particle, no modifier.
    /// Its law is `LivingEntity.hurtServer`'s fire gate (offset 20-41), not a tick.
    FireResistance,
    /// Offset 834: NEUTRAL, 745784, `withSoundOnAdded(APPLY_EFFECT_BAD_OMEN)`, every tick.
    BadOmen,
    /// Offset 942: NEUTRAL, 14565464, particle `RAID_OMEN`, `APPLY_EFFECT_RAID_OMEN`, at duration 1.
    RaidOmen,
    /// Offset 911: NEUTRAL, 1484454, particle `TRIAL_OMEN`, `APPLY_EFFECT_TRIAL_OMEN`, never ticks.
    TrialOmen,
    /// Offset 862: BENEFICIAL, 4521796, no tick; `trading::hero_diff` is its price law.
    HeroOfTheVillage,
    Blindness,
    NightVision,
    Nausea,
    Darkness,
    Glowing,
    ConduitPower,
    BreathOfTheNautilus,
    Invisibility,
    Luck,
    Unluck,
    Infested,
    Oozing,
    Weaving,
    WindCharged,
}

impl EffectKind {
    /// `MobEffectInstance` static init: amplifier = `Mth.clamp(amp, 0, 255)`.
    fn clamp_amplifier(amp: i32) -> i32 {
        amp.clamp(0, 255)
    }
}

/// A periodic effect's schedule is the same row an item at rest carries: the first landing, the
/// spacing after it, and the tick the countdown is spent (a fire must land strictly before it).
/// Computed once — at `new`, and again in `update` when a stronger dose lands — instead of asking
/// `duration % interval` on every tick: the modulo was the crossing discovered late, and this row is
/// the same crossing computed forward.
pub use crate::basis::clock::Period;

impl Period {
    /// `base >> amplifier` ticks between fires. `None` when there is no countdown to schedule: an
    /// infinite duration reads the entity's tick count, which is the entity's phase, not this
    /// effect's.
    pub const fn of(duration: i32, amplifier: i32, base: i32) -> Option<Self> {
        if duration < 0 {
            return None;
        }
        let every = interval(base, amplifier);
        // The jar fires every tick when the shift leaves nothing (`interval <= 0`).
        if every <= 0 {
            return Some(Self { first: 0, every: 1, ends: duration });
        }
        Some(Self { first: duration % every, every, ends: duration })
    }
}

/// `MobEffect.shouldApplyEffectTickThisTick`'s spacing: `base >> amplifier`, with the shift masked
/// to 5 bits as the jar's does, so a large amplifier is the same rule in both media.
#[inline]
pub const fn interval(base: i32, amplifier: i32) -> i32 {
    base >> (amplifier & 31)
}

// ============================================================================
// The row
// ============================================================================

/// `MobEffectCategory`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Beneficial,
    Harmful,
    Neutral,
}

/// `AttributeModifier.Operation`, the two the book carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operation {
    AddValue,
    AddMultipliedTotal,
}

/// One `MobEffect.addAttributeModifier(attribute, id, amount, operation)` template.
/// `MobEffect$AttributeTemplate.create(amplifier)` = `amount * (amplifier + 1)` (offset 0-24).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Modifier {
    pub attribute: &'static str,
    pub id: &'static str,
    pub amount: f64,
    pub operation: Operation,
}

impl Modifier {
    /// The `AttributeModifier` the effect's amplifier turns this template into.
    #[inline]
    pub fn at(&self, amplifier: i32) -> f64 {
        self.amount * (amplifier + 1) as f64
    }
}

/// `MobEffect.shouldApplyEffectTickThisTick(int duration, int amplifier)` as four rows of data.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TickRule {
    /// `MobEffect`'s base: never applies. Its law is an event hook or another code path.
    Never,
    /// `BadOmenMobEffect` / `HungerMobEffect` / `AbsorptionMobEffect`: every tick.
    Every,
    /// `RaidOmenMobEffect`: `duration == 1`.
    AtRemaining(i32),
    /// `InstantaneousMobEffect`: `duration >= 1`.
    Instant,
    /// `PoisonMobEffect` 25, `WitherMobEffect` 40, `RegenerationMobEffect` 50:
    /// `duration % (base >> amplifier) == 0`, and every tick once the shift empties it.
    Period(i32),
}

impl TickRule {
    /// The tick the rule answers for one instance.
    pub fn applies(self, duration: i32, amplifier: i32) -> bool {
        match self {
            Self::Never => false,
            Self::Every => true,
            Self::AtRemaining(remaining) => duration == remaining,
            Self::Instant => duration >= 1,
            Self::Period(base) => in_phase(duration, interval(base, amplifier)),
        }
    }
}

/// `MobEffect.applyEffectTick(ServerLevel, LivingEntity, int)` per subclass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verb {
    /// `MobEffect`'s base (health boost, the registration rows): nothing, true.
    Nothing,
    Poison,
    Wither,
    Regeneration,
    Hunger,
    /// `HealOrHarmMobEffect` with `isHarm = false`.
    Heal,
    /// `HealOrHarmMobEffect` with `isHarm = true`.
    Harm,
    Saturation,
    /// `AbsorptionMobEffect`: true while any shield remains.
    Absorption,
    /// `BadOmenMobEffect.applyEffectTick` (offset 0-105): in a village, a raid omen below the
    /// maximum becomes a 600-tick raid omen and the bad omen is dropped.
    BadOmen,
    /// `RaidOmenMobEffect.applyEffectTick` (offset 0-52): at duration 1, the level starts or extends
    /// the raid at the stored position, the effect is dropped and the position cleared.
    RaidOmen,
}

/// `MobEffect.onMobRemoved(level, entity, amplifier, reason)`, the two that write the world.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Removed {
    Nothing,
    /// `WindChargedMobEffect`: a gust of `3.0f + nextFloat() * 2.0f`.
    Gust,
    /// `WeavingMobEffect`: `randomBetweenInclusive(2, 3)` cobwebs around the body.
    Cobwebs,
    /// `OozingMobEffect`: `randomBetweenInclusive(1, 2)` size-2 slimes, minus the ones already near.
    Slimes,
}

/// `MobEffect.onMobHurt(level, entity, amplifier, source, amount)`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hurt {
    Nothing,
    /// `InfestedMobEffect`: `nextFloat() <= 0.1f` spawns two silverfish on the body's heading.
    Infested,
}

/// One effect of `MobEffects.<clinit>`: its registration data and its four answers. Read by
/// `MobEffectInstance` and by `tests/data/effects.tsv`, which is the same row written as text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// The registry id `MobEffects.register` gives it (`minecraft:` aside).
    pub name: &'static str,
    pub category: Category,
    /// `MobEffect.getColor()`: the ARGB the particle and the HUD use.
    pub colour: i32,
    /// `ParticleTypes.` name; `None` is `MobEffect`'s own colour-coded `ENTITY_EFFECT`.
    pub particle: Option<&'static str>,
    /// `SoundEvents.` name from `withSoundOnAdded`; `None` is the silent default (`onEffectAdded`,
    /// offset 0-13, plays nothing).
    pub sound_on_added: Option<&'static str>,
    /// `setBlendDuration(in, out, advance)`; `setBlendDuration(a)` is `(a, a, a)`.
    pub blend: Option<(i32, i32, i32)>,
    pub modifier: Option<Modifier>,
    pub tick: TickRule,
    pub verb: Verb,
    pub removed: Removed,
    pub hurt: Hurt,
    /// `LivingEntity.hurtServer`'s fire gate: `source.is(IS_FIRE) && hasEffect(FIRE_RESISTANCE)`.
    pub fire_immune: bool,
}

impl Row {
    /// The fields every row starts from, stated once so a row reads as its differences.
    const fn plain(name: &'static str, category: Category, colour: i32) -> Self {
        Self {
            name,
            category,
            colour,
            particle: None,
            sound_on_added: None,
            blend: None,
            modifier: None,
            tick: TickRule::Never,
            verb: Verb::Nothing,
            removed: Removed::Nothing,
            hurt: Hurt::Nothing,
            fire_immune: false,
        }
    }

    const fn particle(mut self, particle: &'static str) -> Self {
        self.particle = Some(particle);
        self
    }

    const fn sound(mut self, sound: &'static str) -> Self {
        self.sound_on_added = Some(sound);
        self
    }

    const fn blend(mut self, in_ticks: i32, out_ticks: i32, advance_ticks: i32) -> Self {
        self.blend = Some((in_ticks, out_ticks, advance_ticks));
        self
    }

    const fn modifier(mut self, attribute: &'static str, id: &'static str, amount: f64, operation: Operation) -> Self {
        self.modifier = Some(Modifier { attribute, id, amount, operation });
        self
    }

    const fn ticks(mut self, tick: TickRule) -> Self {
        self.tick = tick;
        self
    }

    const fn verb(mut self, verb: Verb) -> Self {
        self.verb = verb;
        self
    }

    const fn removed(mut self, removed: Removed) -> Self {
        self.removed = removed;
        self
    }

    const fn hurt(mut self, hurt: Hurt) -> Self {
        self.hurt = hurt;
        self
    }

    const fn fire(mut self) -> Self {
        self.fire_immune = true;
        self
    }
}

/// One row per kind, in `EffectKind`'s declaration order: `Row::of` indexes it by the discriminant.
/// The offsets are `MobEffects.<clinit>`'s, and the colour is the int the jar passes.
const ROWS: [Row; 28] = [
    Row::plain("poison", Category::Harmful, 8889187).ticks(TickRule::Period(25)).verb(Verb::Poison),
    Row::plain("wither", Category::Harmful, 7561558).ticks(TickRule::Period(40)).verb(Verb::Wither),
    Row::plain("regeneration", Category::Beneficial, 13458603).ticks(TickRule::Period(50)).verb(Verb::Regeneration),
    Row::plain("hunger", Category::Harmful, 5797459).ticks(TickRule::Every).verb(Verb::Hunger),
    Row::plain("instant_health", Category::Beneficial, 16262179).ticks(TickRule::Instant).verb(Verb::Heal),
    Row::plain("instant_damage", Category::Harmful, 11101546).ticks(TickRule::Instant).verb(Verb::Harm),
    Row::plain("saturation", Category::Beneficial, 16262179).ticks(TickRule::Instant).verb(Verb::Saturation),
    Row::plain("absorption", Category::Beneficial, 2445989)
        .modifier("MAX_ABSORPTION", "effect.absorption", 4.0, Operation::AddValue)
        .ticks(TickRule::Every)
        .verb(Verb::Absorption),
    Row::plain("health_boost", Category::Beneficial, 16284963)
        .modifier("MAX_HEALTH", "effect.health_boost", 4.0, Operation::AddValue),
    Row::plain("fire_resistance", Category::Beneficial, 16750848).fire(),
    Row::plain("bad_omen", Category::Neutral, 745784)
        .sound("APPLY_EFFECT_BAD_OMEN")
        .ticks(TickRule::Every)
        .verb(Verb::BadOmen),
    Row::plain("raid_omen", Category::Neutral, 14565464)
        .particle("RAID_OMEN")
        .sound("APPLY_EFFECT_RAID_OMEN")
        .ticks(TickRule::AtRemaining(1))
        .verb(Verb::RaidOmen),
    Row::plain("trial_omen", Category::Neutral, 1484454)
        .particle("TRIAL_OMEN")
        .sound("APPLY_EFFECT_TRIAL_OMEN"),
    Row::plain("hero_of_the_village", Category::Beneficial, 4521796),
    Row::plain("blindness", Category::Harmful, 2039587),
    Row::plain("night_vision", Category::Beneficial, 12779366),
    Row::plain("nausea", Category::Harmful, 5578058).blend(150, 20, 60),
    Row::plain("darkness", Category::Harmful, 2696993).blend(22, 22, 22),
    Row::plain("glowing", Category::Neutral, 9740385),
    Row::plain("conduit_power", Category::Beneficial, 1950417),
    Row::plain("breath_of_the_nautilus", Category::Beneficial, 65518),
    Row::plain("invisibility", Category::Beneficial, 16185078).modifier(
        "WAYPOINT_TRANSMIT_RANGE",
        "effect.waypoint_transmit_range_hide",
        -1.0,
        Operation::AddMultipliedTotal,
    ),
    Row::plain("luck", Category::Beneficial, 5882118).modifier("LUCK", "effect.luck", 1.0, Operation::AddValue),
    Row::plain("unluck", Category::Harmful, 12624973).modifier("LUCK", "effect.unluck", -1.0, Operation::AddValue),
    Row::plain("infested", Category::Harmful, 9214860).particle("INFESTED").hurt(Hurt::Infested),
    Row::plain("oozing", Category::Harmful, 10092451).particle("ITEM_SLIME").removed(Removed::Slimes),
    Row::plain("weaving", Category::Harmful, 7891290).particle("ITEM_COBWEB").removed(Removed::Cobwebs),
    Row::plain("wind_charged", Category::Harmful, 12438015).particle("SMALL_GUST").removed(Removed::Gust),
];

impl EffectKind {
    /// This effect's row.
    #[inline]
    pub const fn row(self) -> &'static Row {
        &ROWS[self as usize]
    }

    /// The kind a registry name names, for a caller reading a name (a table, an id on the wire, a
    /// command): `minecraft:` may be left out, as `cell::named` reads a block. An effect this book has
    /// no row for (one the profile keeps as a bit, like `speed`) is `None`, so the caller refuses it.
    pub fn by_name(name: &str) -> Option<Self> {
        let name = name.strip_prefix("minecraft:").unwrap_or(name);
        Self::ALL.into_iter().find(|kind| kind.row().name == name)
    }
}

/// `MobEffect.applyEffectTick`'s answer: whether the effect lives on, and the instance its verb asked
/// the book for (bad omen's raid omen). The caller adds it after the pass, because the pass walks the
/// book the jar would be iterating — and the jar's `tickEffects` retries that walk on the concurrent
/// modification.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Answer {
    pub kept: bool,
    pub added: Option<(EffectKind, i32, i32)>,
}

impl Answer {
    const fn keep() -> Self {
        Self { kept: true, added: None }
    }

    const fn drops() -> Self {
        Self { kept: false, added: None }
    }

    const fn adds(kept: bool, kind: EffectKind, duration: i32, amplifier: i32) -> Self {
        Self { kept, added: Some((kind, duration, amplifier)) }
    }
}

/// The level facts `BadOmenMobEffect` and `RaidOmenMobEffect` read at their tick. The book cannot see
/// the level; a caller that can passes them here, the way `env_damage::Exposure` passes a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Omen {
    /// the body is a `ServerPlayer` (only a player carries a raid omen position)
    pub player: bool,
    pub spectator: bool,
    /// `level.getDifficulty() == PEACEFUL` — `BadOmenMobEffect` offset 21-28
    pub peaceful: bool,
    /// `level.isVillage(blockPosition())` — offset 31-40
    pub village: bool,
    /// `level.getRaidAt(blockPosition())`'s `getRaidOmenLevel()`, `None` when the level has no raid
    /// there — offset 43-52
    pub raid: Option<i32>,
    /// `getRaidOmenPosition() != null` — `RaidOmenMobEffect` offset 20-31
    pub position: bool,
}

/// `Raid.getMaxRaidOmenLevel()`: `5` (`Raid.getMaxRaidOmenLevel@0-1`).
pub const MAX_RAID_OMEN_LEVEL: i32 = 5;
/// `BadOmenMobEffect` offset 81: the raid omen a bad omen becomes.
pub const RAID_OMEN_DURATION: i32 = 600;
/// `TrialSpawnerStateData.transformBadOmenIntoTrialOmen@0-51`: `18000 * (amplifier + 1)`.
pub const TRIAL_OMEN_DURATION: i32 = 18000;
/// `InfestedMobEffect` offset 9: `chanceToSpawn` in `MobEffects.<clinit>` offset 1062.
pub const INFESTED_CHANCE: f32 = 0.1;
/// `TargetingConditions.MIN_VISIBILITY_DISTANCE_FOR_INVISIBLE_TARGET`.
pub const MIN_VISIBILITY_DISTANCE: f64 = 2.0;
/// `Attributes.LUCK`: default `0.0`, range `-1024..1024`.
pub const LUCK_BASE: f64 = 0.0;
pub const LUCK_RANGE: (f64, f64) = (-1024.0, 1024.0);
/// `Attributes.WAYPOINT_TRANSMIT_RANGE`: default `0.0`, range `0..6.0E7`; a player's own base is
/// `6.0E7` (`Player.createAttributes`), so invisibility's `-1.0 ADD_MULTIPLIED_TOTAL` is what hides it.
pub const WAYPOINT_TRANSMIT_RANGE_BASE: f64 = 6.0E7;
pub const WAYPOINT_TRANSMIT_RANGE: (f64, f64) = (0.0, 6.0E7);

/// `net.minecraft.world.effect.MobEffectInstance` in the tick-relevant fields.
/// `duration` -1 is infinite; `hidden` is the stack of weaker, longer effects
/// kept when a stronger, shorter one is merged over it (`MobEffectInstance.update`).
#[derive(Clone, Debug, PartialEq)]
pub struct MobEffectInstance {
    pub kind: EffectKind,
    pub duration: i32,
    pub amplifier: i32,
    hidden: Option<Box<MobEffectInstance>>,
}

impl MobEffectInstance {
    pub fn new(kind: EffectKind, duration: i32, amplifier: i32) -> Self {
        Self { kind, duration, amplifier: EffectKind::clamp_amplifier(amplifier), hidden: None }
    }

    pub fn hidden(&self) -> Option<&MobEffectInstance> {
        self.hidden.as_deref()
    }

    /// `MobEffectInstance.tickServer(ServerLevel, LivingEntity, Runnable)`,
    /// javap offsets 0-100. Returns the jar's boolean: false means the effect
    /// is removed (`tickEffects` iterator.remove + onEffectsRemoved).
    pub fn tick_server(&mut self, player: &mut PlayerState, tick_count: i32) -> bool {
        self.tick_server_in(player, tick_count, Omen::default()).kept
    }

    /// The same tick with the level facts a verb may read. `Omen::default()` is the bot's tick: it
    /// holds no village, so an omen stands and no raid is started.
    pub fn tick_server_in(&mut self, player: &mut PlayerState, tick_count: i32, omen: Omen) -> Answer {
        // 0-8: hasRemainingDuration — infinite (-1) or duration > 0.
        if !(self.duration > 0 || self.duration == -1) {
            return Answer::drops();
        }
        // 9-27: the period test reads entity.tickCount while infinite.
        let clock = if self.duration == -1 { tick_count } else { self.duration };
        // 29-78: apply, and drop the effect if applyEffectTick returns false.
        let mut answer = Answer::keep();
        if self.should_apply_effect_tick_this_tick(clock) {
            answer = self.apply_effect_tick(player, omen);
            if !answer.kept {
                return answer;
            }
        }
        // 79-82: duration -= 1, but -1 and 0 map to themselves; hidden ticks first.
        self.tick_down_duration();
        // 83-95: at 0 with a hidden stack, take its details and notify (onEffectUpdated).
        if self.duration == 0 && self.hidden.is_some() {
            let hidden = *self.hidden.take().expect("hidden presence checked");
            // `MobEffectInstance.setDetailsFrom`: the hidden stack's duration and amplifier, and the
            // visibility flags this grade does not hold; the runnable is onEffectUpdated(force=true),
            // which re-adds the attribute modifiers and changes no resource here.
            (self.duration, self.amplifier) = (hidden.duration, hidden.amplifier);
            self.hidden = hidden.hidden;
        }
        // 96-100.
        answer.kept = self.duration > 0 || self.duration == -1;
        answer
    }

    /// `MobEffect.shouldApplyEffectTickThisTick(int duration, int amplifier)`: the row's rule.
    pub fn should_apply_effect_tick_this_tick(&self, duration: i32) -> bool {
        self.kind.row().tick.applies(duration, self.amplifier)
    }

    /// `MobEffect.applyEffectTick(ServerLevel, LivingEntity, int amplifier)` for each subclass: the
    /// row's verb, and whether the effect lives on (only absorption and the two omens say no).
    fn apply_effect_tick(&mut self, player: &mut PlayerState, omen: Omen) -> Answer {
        let amp = self.amplifier;
        match self.kind.row().verb {
            // PoisonMobEffect offsets 0-24: only if health > 1.0f, then 1.0f
            // magic damage. The guard is the poison floor: from 1.5 the debit
            // lands at 0.5; from 1.0 or below, nothing.
            Verb::Poison => {
                if player.health > 1.0 {
                    hurt(player, 1.0);
                }
                Answer::keep()
            }
            // WitherMobEffect offsets 0-15: unconditional 1.0f wither damage, lethal.
            Verb::Wither => { hurt(player, 1.0); Answer::keep() }
            // RegenerationMobEffect offsets 0-18: heal(1.0f) only under max.
            Verb::Regeneration => {
                if player.health < player.max_health {
                    heal(player, 1.0);
                }
                Answer::keep()
            }
            // HungerMobEffect offsets 0-25: Player.causeFoodExhaustion(0.005f * (amp+1)).
            Verb::Hunger => {
                player.exhaustion = crate::mining::add_exhaustion(player.exhaustion, 0.005f32 * (amp + 1) as f32);
                Answer::keep()
            }
            // HealOrHarmMobEffect.applyEffectTick offsets 0-45: a player is not
            // inverted, so HEAL heals max(4 << amp, 0) and HARM deals 6 << amp magic.
            Verb::Heal => { heal(player, (4i32 << (amp & 31)).max(0) as f32); Answer::keep() }
            Verb::Harm => { hurt(player, (6i32 << (amp & 31)) as f32); Answer::keep() }
            // SaturationMobEffect offsets 0-25: FoodData.eat(amp + 1, 1.0f).
            Verb::Saturation => {
                eat(player, amp + 1, 1.0f32);
                Answer::keep()
            }
            // AbsorptionMobEffect offsets 0-14: keep while any absorption remains.
            Verb::Absorption => Answer { kept: player.absorption > 0.0, added: None },
            // BadOmenMobEffect offsets 31-105: a non-spectator player on a difficulty above PEACEFUL,
            // in a village, with no raid there or a raid below the maximum omen level, gets a
            // 600-tick raid omen at its own amplifier; the bad omen is dropped either way it fires.
            Verb::BadOmen => {
                if !omen.player || omen.spectator || omen.peaceful || !omen.village {
                    return Answer::keep();
                }
                match omen.raid {
                    Some(level) if level >= MAX_RAID_OMEN_LEVEL => Answer::keep(),
                    _ => Answer::adds(false, EffectKind::RaidOmen, RAID_OMEN_DURATION, amp),
                }
            }
            // RaidOmenMobEffect offsets 13-50: the stored position is the level's to use; the effect
            // asks for the raid and is dropped, and the position is cleared with it.
            Verb::RaidOmen => {
                if omen.player && !omen.spectator && omen.position { Answer::drops() } else { Answer::keep() }
            }
            // MobEffect's base: nothing, and the effect stays.
            Verb::Nothing => Answer::keep(),
        }
    }

    /// `MobEffectInstance.tickDownDuration` + `mapDuration` + `lambda$tickDownDuration$0`.
    fn tick_down_duration(&mut self) {
        if let Some(hidden) = self.hidden.as_deref_mut() {
            hidden.tick_down_duration();
        }
        crate::basis::clock::COOLDOWN.cool(&mut self.duration);
    }

    /// `MobEffectInstance.update(MobEffectInstance)`, javap offsets 0-227: merge
    /// a freshly applied instance into this one. Returns whether anything changed.
    pub fn update(&mut self, other: &MobEffectInstance) -> bool {
        let mut changed = false;
        if other.amplifier > self.amplifier {
            // 39-71: a stronger (even shorter) dose hides the running one.
            let chained = self.hidden.take();
            let mut hidden = Box::new(self.clone());
            hidden.hidden = chained;
            self.hidden = Some(hidden);
            self.amplifier = other.amplifier;
            self.duration = other.duration;
            changed = true;
        } else if other.amplifier == self.amplifier && other.duration > self.duration {
            // 93-122: same level, longer: extend.
            self.duration = other.duration;
            changed = true;
        } else if other.amplifier < self.amplifier {
            // 125-155: weaker dose merges into the hidden stack.
            match self.hidden.as_deref_mut() {
                None => self.hidden = Some(Box::new(other.clone())),
                Some(hidden) => { hidden.update(other); }
            }
        }
        changed
    }
}

/// The effect book the server holds per entity lives in the player's state
/// (`effect_book`, in the order `LivingEntity.activeEffects` iterates it), with the
/// two effect-owned resources: `absorption` (`LivingEntity.absorptionAmount`, floor 0,
/// cap 4*(amp+1) while ABSORPTION runs) and `max_health` (20.0 bare).
impl PlayerState {
    /// `LivingEntity.addEffect` + `MobEffectInstance.onEffectStarted`:
    /// merge into a running instance of the same kind, else push; then the
    /// start hooks (AbsorptionMobEffect.onEffectStarted: absorption =
    /// max(absorption, 4*(amp+1)); HEALTH_BOOST's MAX_HEALTH modifier).
    pub fn add_effect(&mut self, kind: EffectKind, duration: i32, amplifier: i32) {
        let fresh = MobEffectInstance::new(kind, duration, amplifier);
        // The row's own clamp, once: `MobEffectInstance`'s constructor already applied it.
        let amp = fresh.amplifier;
        if let Some(existing) = self.effect_book.iter_mut().find(|i| i.kind == kind) {
            existing.update(&fresh);
        } else {
            self.effect_book.push(fresh);
        }
        match kind {
            // setAbsorptionAmount clamps to [0, max_absorption]; the modifier
            // is already in place when onEffectStarted runs, so 4*(amp+1) fits.
            EffectKind::Absorption => self.absorption = self.absorption.max(4.0f32 * (amp + 1) as f32),
            // addAttributeModifiers: MAX_HEALTH + 4.0 * (amp+1), ADD_VALUE.
            EffectKind::HealthBoost => self.max_health = 20.0 + 4.0f32 * (amp + 1) as f32,
            // The fire gate is in `hurt`'s pipeline, which reads the profile; the book writes the
            // medium that gate reads, as health boost writes `max_health`. A state whose whole book
            // is cleared elsewhere (`player::respawn`) keeps the flag until its recorder resends it:
            // the one path this module does not own, named so it is not mistaken for covered.
            EffectKind::FireResistance => self.profile.fire_resistance = true,
            _ => {}
        }
    }

    /// `LivingEntity.removeEffect(Holder)`: take the instance out and run its removal hook.
    pub fn remove_effect(&mut self, kind: EffectKind) -> bool {
        let before = self.effect_book.len();
        self.effect_book.retain(|instance| instance.kind != kind);
        let removed = self.effect_book.len() != before;
        if removed {
            self.effect_left(kind);
        }
        removed
    }

    /// `LivingEntity.onEffectsRemoved`'s attribute step for one kind: the modifier leaves the
    /// attribute map, and the resource that read it is clamped back.
    fn effect_left(&mut self, kind: EffectKind) {
        match kind {
            // MAX_ABSORPTION modifier leaves: absorption clamps to 0.
            EffectKind::Absorption => self.absorption = 0.0,
            // MAX_HEALTH modifier leaves: max returns to 20.0 and health
            // clamps to it (attribute-changed handler).
            EffectKind::HealthBoost => { self.max_health = 20.0; self.health = self.health.min(20.0); }
            EffectKind::FireResistance => self.profile.fire_resistance = false,
            _ => {}
        }
    }

    /// `LivingEntity.removeAllEffects` (`@0-54`, server branch): the map is copied and cleared
    /// (`@26-42`), then `onEffectsRemoved` (`@43-50`) runs the same attribute step an expiry runs.
    /// **No instance's `tickServer` runs**: a clear is not a tick, so no periodic effect fires as its
    /// instance leaves; an empty book is the jar's `@16-25` early `false`, writing nothing.
    pub fn remove_all_effects(&mut self) {
        if self.effect_book.is_empty() { return; }
        let book = std::mem::take(&mut self.effect_book);
        for instance in &book { self.effect_left(instance.kind); }
        self.effects = false;
    }

    /// `LivingEntity.tickEffects` (server branch, javap offsets 12-125) for one server tick: every
    /// instance ticks; `false` removes it and runs the removal hooks (`onEffectsRemoved` ->
    /// removeAttributeModifiers -> refreshDirtyAttributes). The %600 branch only resyncs packets.
    pub fn tick_effects(&mut self, tick_count: i32) {
        self.tick_effects_in(tick_count, Omen::default());
    }

    /// The same tick with the level facts an omen reads. An instance a verb adds lands after the
    /// pass — the jar's own `addEffect` during `tickEffects` is exactly what its catch retries for.
    pub fn tick_effects_in(&mut self, tick_count: i32, omen: Omen) {
        let mut book = std::mem::take(&mut self.effect_book);
        let mut added = Vec::new();
        book.retain_mut(|instance| {
            let answer = instance.tick_server_in(self, tick_count, omen);
            if let Some(pending) = answer.added {
                added.push(pending);
            }
            if !answer.kept {
                self.effect_left(instance.kind);
            }
            answer.kept
        });
        self.effect_book = book;
        for (kind, duration, amplifier) in added {
            self.add_effect(kind, duration, amplifier);
        }
    }

    /// `HealOrHarmMobEffect.applyInstantaneousEffect` (and the base default for
    /// Saturation, which ignores potency): `(int)(potency * (4|6 << amp) + 0.5)`.
    pub fn apply_instantaneous(&mut self, kind: EffectKind, amplifier: i32, potency: f64) {
        let amp = amplifier.clamp(0, 255);
        match kind {
            EffectKind::InstantHealth => heal(self, (potency * ((4i32 << (amp & 31)) as f64) + 0.5) as i32 as f32),
            EffectKind::InstantDamage => hurt(self, (potency * ((6i32 << (amp & 31)) as f64) + 0.5) as i32 as f32),
            EffectKind::Saturation => eat(self, amp + 1, 1.0f32),
            _ => {}
        }
    }

    /// `LivingEntity.hasEffect(Holder)`: the book holds this kind.
    pub fn has_effect(&self, kind: EffectKind) -> bool {
        self.effect_book.iter().any(|instance| instance.kind == kind)
    }

    /// `LivingEntity.getEffect(Holder).getAmplifier()`; `None` when the book does not hold it.
    pub fn effect_amplifier(&self, kind: EffectKind) -> Option<i32> {
        self.effect_book.iter().find(|instance| instance.kind == kind).map(|instance| instance.amplifier)
    }

    /// `AttributeInstance.calculateValue` over the book, for the four attributes the effect rows
    /// carry: `(base + Σ ADD_VALUE) × Π (1 + ADD_MULTIPLIED_TOTAL)`, each modifier at
    /// `amount * (amplifier + 1)`, clamped to the attribute's range (`RangedAttribute.sanitizeValue`).
    pub fn attribute_value(&self, attribute: &str, base: f64, range: (f64, f64)) -> f64 {
        let mut sum = base;
        let mut product = 1.0;
        for instance in &self.effect_book {
            let Some(modifier) = instance.kind.row().modifier.filter(|modifier| modifier.attribute == attribute) else {
                continue;
            };
            let amount = modifier.at(instance.amplifier);
            match modifier.operation {
                Operation::AddValue => sum += amount,
                Operation::AddMultipliedTotal => product *= 1.0 + amount,
            }
        }
        (sum * product).clamp(range.0, range.1)
    }

    /// `Player.getLuck` = `(float) getAttributeValue(LUCK)`: `Attributes.LUCK`'s base and the book's
    /// luck and unluck. `LootParams.withLuck` is what reads it (`FishingHook.retrieve`, `trading`).
    pub fn luck(&self) -> f32 {
        self.attribute_value("LUCK", LUCK_BASE, LUCK_RANGE) as f32
    }

    /// `Attributes.WAYPOINT_TRANSMIT_RANGE` on a player: `6.0E7` and invisibility's modifier, which
    /// multiplies it by zero.
    pub fn waypoint_transmit_range(&self) -> f64 {
        self.attribute_value("WAYPOINT_TRANSMIT_RANGE", WAYPOINT_TRANSMIT_RANGE_BASE, WAYPOINT_TRANSMIT_RANGE)
    }

    /// The book's half of `LivingEntity.isCurrentlyGlowing` (offset 0-32): glowing, or the shared
    /// flag 6 the entity keeps beside it.
    pub fn effect_glowing(&self) -> bool {
        self.has_effect(EffectKind::Glowing)
    }

    /// `LivingEntity.isMobilityRestricted` = `hasEffect(BLINDNESS)`, and `Player.canCriticalAttack`'s
    /// `blind` term (`combat::CritGate`).
    pub fn mobility_restricted(&self) -> bool {
        self.has_effect(EffectKind::Blindness)
    }

    /// `MobEffectUtil.hasWaterBreathing` / `shouldEffectsRefillAirsupply`'s three facts, read off the
    /// book: water breathing is not a row of this module yet, so it is `false` here and the caller's
    /// profile says whether the body holds it.
    pub fn breath_effects(&self) -> crate::breath::BreathEffects {
        crate::breath::BreathEffects {
            water_breathing: false,
            conduit_power: self.has_effect(EffectKind::ConduitPower),
            breath_of_the_nautilus: self.has_effect(EffectKind::BreathOfTheNautilus),
        }
    }

    /// `LivingEntity.getVisibilityPercent(Entity)` offsets 0-177: the share of its range a seer keeps.
    /// `cover` is the two facts of the body the state does not carry, `viewer` the one of the seer.
    pub fn visibility_percent(&self, cover: Cover, viewer: Option<Viewer>) -> f64 {
        let mut percent = 1.0;
        if cover.discrete {
            percent *= 0.8;
        }
        if self.has_effect(EffectKind::Invisibility) {
            // The jar multiplies twice (offsets 42-51): the 0.7 first, then the f32 cover as a double.
            percent *= 0.7;
            percent *= f64::from(cover.armor_cover.max(0.1));
        }
        if viewer.is_some_and(|viewer| viewer.matching_mob_head) {
            percent *= 0.5;
        }
        percent
    }

    /// `TrialSpawnerStateData.transformBadOmenIntoTrialOmen` offsets 0-51: the bad omen is removed and
    /// a trial omen of `18000 * (amplifier + 1)` ticks at amplifier 0 takes its place.
    pub fn omen_to_trial(&mut self, amplifier: i32) {
        self.remove_effect(EffectKind::BadOmen);
        self.add_effect(EffectKind::TrialOmen, TRIAL_OMEN_DURATION * (amplifier + 1), 0);
    }

    /// `LivingEntity.hurtServer`'s kept-hit hook (offset 504): every active effect's `onMobHurt`.
    /// Only infested has one, so a kept hit on an infested body is the only answer here.
    pub fn effects_on_hurt(&self, entity: &mut JavaRandom, level: &mut JavaRandom) -> Option<Ask> {
        self.has_effect(EffectKind::Infested).then(|| Ask::Silverfish(infested_spawn(entity, level)))
    }

    /// `LivingEntity.remove(RemovalReason)`'s effect step (`triggerOnDeathMobEffects`): every row's
    /// `onMobRemoved`, in book order, the removal hook for each, and the book emptied. All three
    /// removal events gate on `KILLED` themselves (`WindChargedMobEffect` 2-5, `WeavingMobEffect` 2-5,
    /// `OozingMobEffect` 2-8), so another reason asks nothing of the level and only runs the hooks.
    pub fn effects_on_removal(
        &mut self,
        reason: Removal,
        entity: &mut JavaRandom,
        level: &mut JavaRandom,
        neighbours: Neighbours,
        mut free: impl FnMut(crate::BlockPos) -> bool,
    ) -> Vec<Ask> {
        let killed = reason == Removal::Killed;
        let mut asks = Vec::new();
        for instance in std::mem::take(&mut self.effect_book) {
            self.effect_left(instance.kind);
            if !killed {
                continue;
            }
            match instance.kind.row().removed {
                Removed::Nothing => {}
                Removed::Gust => asks.push(Ask::Gust {
                    power: gust_power(entity),
                    at: crate::Vec3::new(
                        self.position.x,
                        self.position.y + f64::from(self.pose.height() / 2.0f32),
                        self.position.z,
                    ),
                }),
                Removed::Cobwebs => {
                    let at = crate::world::block_pos(self.position);
                    asks.push(Ask::Cobwebs(cobwebs(entity, at, &mut free)));
                }
                Removed::Slimes => {
                    asks.push(Ask::Slimes(slimes(entity, level, neighbours.cramming, neighbours.slimes)));
                }
            }
        }
        asks
    }
}

/// `Entity$RemovalReason`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Removal {
    Killed,
    Discarded,
    Unloaded,
    ChangedDimension,
}

/// What a dying body's effects ask the level for, in book order: the level executes each one, the
/// draws already taken here.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// `WindChargedMobEffect` offsets 50-80: `level.explode` of `power` at the body's middle, with
    /// `AbstractWindCharge.EXPLOSION_DAMAGE_CALCULATOR` and the two gust emitters.
    Gust { power: f32, at: crate::Vec3 },
    /// `WeavingMobEffect` offsets 168-192: one cobweb per cell, `setBlock(pos, COBWEB, 3)` then
    /// `levelEvent(3018, pos, 0)`.
    Cobwebs(Vec<crate::BlockPos>),
    /// `OozingMobEffect.spawnSlimeOffspring`: a `SLIME` at `(x, y + 0.5, z)`, `setSize(2, true)`, and
    /// its yaw — one per entry.
    Slimes(Vec<f32>),
    /// `InfestedMobEffect.spawnSilverfish`: a `SILVERFISH` at `(x, y + bbHeight/2, z)`, one heading
    /// (`Mth.randomBetween(random, -1.5707964f, 1.5707964f)`, the y rotation it is thrown on) and one
    /// yaw per entry.
    Silverfish(Vec<(f32, f32)>),
}

/// The level facts the removal events read: `maxEntityCramming`, and the slimes already within two
/// blocks of the body (`OozingMobEffect$NearbySlimes.closeTo`). The body is a player here, which is
/// the branch that skips weaving's `mobGriefing` test.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Neighbours {
    pub cramming: i32,
    pub slimes: i32,
}

/// The two body facts `getVisibilityPercent` reads and the state does not carry:
/// `getArmorCoverPercentage`'s fraction and `Entity.isDiscrete`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cover {
    pub armor_cover: f32,
    pub discrete: bool,
}

/// The seer: `getVisibilityPercent` halves the share against a viewer wearing the head of the body's
/// kind (`Items.SKELETON_SKULL` against a skeleton, and the four others).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewer {
    pub matching_mob_head: bool,
}

/// `TargetingConditions.test` (offsets 95-166): the effective range is `max(range × visibility, 2.0)`
/// — `MIN_VISIBILITY_DISTANCE_FOR_INVISIBLE_TARGET` — and the target is inside when
/// `distanceToSqr <= that²`. This is where invisibility's number becomes a decision.
pub fn in_sight_range(range: f64, distance_sqr: f64, visibility: f64) -> bool {
    let reach = (range * visibility).max(MIN_VISIBILITY_DISTANCE);
    distance_sqr <= reach * reach
}

/// `Raid.absorbRaidOmen` (offset 0-67): the raid's omen level after one player's raid omen lands,
/// `Mth.clamp(level + amplifier + 1, 0, 5)`.
pub fn absorb_raid_omen(level: i32, amplifier: i32) -> i32 {
    (level + amplifier + 1).clamp(0, MAX_RAID_OMEN_LEVEL)
}

/// `WindChargedMobEffect.onMobRemoved` offsets 34-48: `3.0f + entity.getRandom().nextFloat() * 2.0f`.
pub fn gust_power(entity: &mut JavaRandom) -> f32 {
    3.0f32 + entity.next_float() * 2.0f32
}

/// `WeavingMobEffect.spawnCobwebsRandomlyAround` offsets 0-137: `Mth.randomBetweenInclusive(2, 3)`
/// cells, walked from the jar's own 15-candidate cube around `at` (radius 1; one `nextInt(3)` per
/// axis, x then y then z, drawn lazily so the walk stops drawing the moment the count is reached).
/// `free` is the level's test — `canBeReplaced` and a face-sturdy block below — asked per candidate.
pub fn cobwebs(entity: &mut JavaRandom, at: crate::BlockPos, mut free: impl FnMut(crate::BlockPos) -> bool) -> Vec<crate::BlockPos> {
    let count = entity.next_int_between_inclusive(2, 3);
    let mut cells: Vec<crate::BlockPos> = Vec::with_capacity(count as usize);
    for _ in 0..15 {
        let cell = [
            at[0] - 1 + entity.next_int(3),
            at[1] - 1 + entity.next_int(3),
            at[2] - 1 + entity.next_int(3),
        ];
        if cells.contains(&cell) || !free(cell) {
            continue;
        }
        cells.push(cell);
        if cells.len() as i32 >= count {
            break;
        }
    }
    cells
}

/// `OozingMobEffect.numberOfSlimesToSpawn` offsets 0-21 and `spawnSlimeOffspring` offsets 21-47: the
/// count is `randomBetweenInclusive(1, 2)` capped by the room left under `maxEntityCramming`
/// (`clamp(0, cramming - nearby, spawned)`; a gamerule below 1 spawns the count whole), then one
/// `level.getRandom().nextFloat() * 360.0f` per slime for its yaw.
pub fn slimes(entity: &mut JavaRandom, level: &mut JavaRandom, cramming: i32, nearby: i32) -> Vec<f32> {
    let spawned = entity.next_int_between_inclusive(1, 2);
    let count = if cramming < 1 { spawned } else { (cramming - nearby).max(0).min(spawned) };
    (0..count).map(|_| level.next_float() * 360.0f32).collect()
}

/// `InfestedMobEffect.onMobHurt` offsets 0-76: one `nextFloat() <= 0.1f` gate, then two silverfish,
/// each taking one entity draw for the heading it is thrown on (`Mth.randomBetween(random,
/// -1.5707964f, 1.5707964f)`) and one level draw for its yaw. `spawnedCount` is the constant `2`
/// (`MobEffects.lambda$static$1`).
pub fn infested_spawn(entity: &mut JavaRandom, level: &mut JavaRandom) -> Vec<(f32, f32)> {
    if entity.next_float() > INFESTED_CHANCE {
        return Vec::new();
    }
    let (min, max) = (-1.5707964f32, 1.5707964f32);
    (0..2).map(|_| (entity.next_float() * (max - min) + min, level.next_float() * 360.0f32)).collect()
}

// LivingEntity.heal offsets 0-18: only the living heal, and setHealth clamps.
fn heal(player: &mut PlayerState, amount: f32) {
    if player.health > 0.0 {
        player.health = (player.health + amount).clamp(0.0, player.max_health);
    }
}

// LivingEntity.hurtServer offsets 0-10, 164-181, 184-262 + actuallyHurt offsets
// 10-154 for a bare player: the hurt window gates, absorption eats, health pays.
fn hurt(player: &mut PlayerState, amount: f32) {
    // isDeadOrDying gate; NaN amounts cap to Float.MAX_VALUE in the jar.
    if player.health <= 0.0 {
        return;
    }
    let amount = if amount.is_nan() { f32::MAX } else { amount };
    if let Some(debit) = crate::core::window(&mut player.hurt_cooldown, amount) {
        crate::core::mitigate(player, debit, crate::core::Hit::MAGIC);
    }
}


// `FoodData.eat(int, float)`'s two band steps are `items`' row, not a second copy of the clamps.
fn eat(player: &mut PlayerState, food: i32, modifier: f32) {
    crate::items::eat_with_modifier(&mut player.food_level, &mut player.saturation, food, modifier);
}

impl EffectKind {
    /// Every kind the book holds, in `ROWS`' order: the wire's codebook and the table's index.
    pub const ALL: [Self; 28] = [
        Self::Poison, Self::Wither, Self::Regeneration, Self::Hunger, Self::InstantHealth,
        Self::InstantDamage, Self::Saturation, Self::Absorption, Self::HealthBoost,
        Self::FireResistance, Self::BadOmen, Self::RaidOmen, Self::TrialOmen, Self::HeroOfTheVillage,
        Self::Blindness, Self::NightVision, Self::Nausea, Self::Darkness, Self::Glowing,
        Self::ConduitPower, Self::BreathOfTheNautilus, Self::Invisibility, Self::Luck, Self::Unluck,
        Self::Infested, Self::Oozing, Self::Weaving, Self::WindCharged,
    ];
}
/// An instance on the wire: kind, duration, amplifier, then its hidden stack.
impl crate::state::Wire for MobEffectInstance {
    fn put(&self, out: &mut Vec<u64>) {
        out.extend([self.kind as u64, self.duration as u64, self.amplifier as u64]);
        self.hidden.is_some().put(out);
        if let Some(hidden) = &self.hidden { hidden.put(out); }
    }
    fn take(b: &mut crate::state::Bits<'_>) -> Result<Self, crate::BitsRefusal> {
        let kind = EffectKind::ALL[b.code(EffectKind::ALL.len() as u64, "effect kind")? as usize];
        let (duration, amplifier) = (i32::take(b)?, i32::take(b)?);
        let hidden = if bool::take(b)? { Some(Box::new(Self::take(b)?)) } else { None };
        Ok(Self { kind, duration, amplifier, hidden })
    }
}
impl crate::state::Wire for Vec<MobEffectInstance> {
    fn put(&self, out: &mut Vec<u64>) { out.push(self.len() as u64); for i in self { i.put(out); } }
    fn take(b: &mut crate::state::Bits<'_>) -> Result<Self, crate::BitsRefusal> {
        let at = b.at; let count = b.word()?;
        if count > (b.words.len() - b.at) as u64 / 4 { return Err(crate::BitsRefusal { position: at, reason: "effect count" }); }
        (0..count).map(|_| MobEffectInstance::take(b)).collect()
    }
}

// ============================================================================
// The period as a wheel entry (`certificate::Wheel`)
// ============================================================================

/// The one cause a periodic effect produces: a fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeriodCause {
    Fire,
}

/// An effect produces one kind of event, so its kind is a constant: the key's last slot exists to
/// separate two *different* events that share a tick, and a fire is a fire.
impl crate::certificate::Kind for PeriodCause {
    #[inline]
    fn kind(&self) -> i64 {
        0
    }
}

/// What re-derives an effect's period entry. An effect's phase is its own state, not a cell fact,
/// so the dependency set is empty: nothing a player edits can break it. What ends it is the owner
/// re-deriving — a stronger dose landing in `MobEffectInstance::update`, or the countdown spending.
#[derive(Clone, Copy, Debug)]
pub struct PeriodFacts {
    pub duration: i32,
    pub amplifier: i32,
    pub base: i32,
    pub row: u16,
}

/// The effect's period as one wheel entry: a period is a gait `first + k*every`, ending when the
/// countdown is spent, so the entry owes nothing past that end. The derive is this same function,
/// which is why it has no second name.
pub fn period_certificate(facts: &PeriodFacts) -> Certificate<PeriodCause, PeriodFacts> {
    match Period::of(facts.duration, facts.amplifier, facts.base) {
        Some(period) => crate::items::gait_entry(
            rest_seat(Class::Gait, 0, facts.row), Deps::of(&[]), period.ends.max(0) as u64, period_certificate, period, PeriodCause::Fire,
        ),
        // An infinite duration reads the entity's tick count: no countdown, so no schedule.
        None => Certificate::nothing(rest_seat(Class::Gait, 0, facts.row), Deps::of(&[]), u64::MAX, period_certificate),
    }
}

#[cfg(test)]
mod jar_regression {
    use super::*;

    fn player(health: f32) -> PlayerState {
        PlayerState { health, ..Default::default() }
    }

    /// Jar: shouldApplyEffectTickThisTick first-applies at these durations.
    #[test]
    fn periods_match_the_jar_tables() {
        let first = |kind, amp| {
            let inst = MobEffectInstance::new(kind, 0, amp);
            (1..=1000).find(|d| inst.should_apply_effect_tick_this_tick(*d))
        };
        for (kind, amp, want) in [
            (EffectKind::Poison, 0, Some(25)), (EffectKind::Poison, 1, Some(12)),
            (EffectKind::Poison, 2, Some(6)), (EffectKind::Poison, 3, Some(3)),
            (EffectKind::Wither, 0, Some(40)), (EffectKind::Wither, 1, Some(20)),
            (EffectKind::Wither, 2, Some(10)), (EffectKind::Wither, 3, Some(5)),
            (EffectKind::Regeneration, 0, Some(50)), (EffectKind::Regeneration, 1, Some(25)),
            (EffectKind::Regeneration, 2, Some(12)), (EffectKind::Regeneration, 3, Some(6)),
            (EffectKind::Hunger, 3, Some(1)), (EffectKind::Saturation, 0, Some(1)),
            (EffectKind::InstantHealth, 2, Some(1)), (EffectKind::InstantDamage, 3, Some(1)),
            (EffectKind::Absorption, 1, Some(1)),
            (EffectKind::HealthBoost, 0, None),
        ] {
            assert_eq!(first(kind, amp), want, "{kind:?} amp {amp}");
        }
    }

    /// Jar: `BuiltInRegistries.MOB_EFFECT`'s ids, each one the kind the wire indexes beside it.
    #[test]
    fn the_book_names_the_jars_effects() {
        for (row, kind) in EffectKind::ALL.into_iter().enumerate() {
            let name = kind.row().name;
            assert_eq!(row, kind as usize, "{name}: the wire's index is the row");
            assert_eq!(EffectKind::by_name(name), Some(kind), "{name}");
            assert_eq!(EffectKind::by_name(&format!("minecraft:{name}")), Some(kind), "minecraft:{name}");
        }
        assert_eq!(EffectKind::by_name("minecraft:speed"), None, "a profile bit is not a row of the book");
        assert_eq!(EffectKind::by_name("poisonous_potato"), None, "an item's name is not an effect's");
    }

    /// Jar: hunger exhaustion f32 bits after ticks 1..5, levels 0..=3.
    #[test]
    fn hunger_exhaustion_bits_match_the_jar() {
        let want: [[u32; 5]; 4] = [
            [0x3BA3D70A, 0x3C23D70A, 0x3C75C28F, 0x3CA3D70A, 0x3CCCCCCC],
            [0x3C23D70A, 0x3CA3D70A, 0x3CF5C28F, 0x3D23D70A, 0x3D4CCCCC],
            [0x3C75C28F, 0x3CF5C28F, 0x3D3851EB, 0x3D75C28F, 0x3D999999],
            [0x3CA3D70A, 0x3D23D70A, 0x3D75C28F, 0x3DA3D70A, 0x3DCCCCCC],
        ];
        for amp in 0..=3 {
            let mut p = player(20.0);
            p.add_effect(EffectKind::Hunger, 10, amp);
            for t in 0..5 {
                p.tick_effects(0);
                assert_eq!(p.exhaustion.to_bits(), want[amp as usize][t as usize], "amp {amp} tick {}", t + 1);
            }
        }
    }

    /// Jar: saturation eats (amp+1) food and 2*(amp+1) saturation per tick from empty.
    #[test]
    fn saturation_feeds_like_the_jar() {
        let mut p = player(20.0);
        p.food_level = 0;
        p.saturation = 0.0;
        p.add_effect(EffectKind::Saturation, 3, 3);
        for (food, sat, kept) in [(4i32, 4.0f32, true), (8, 8.0, true), (12, 12.0, false)] {
            p.tick_effects(0);
            assert_eq!((p.food_level, p.saturation.to_bits(), !p.effect_book.is_empty()), (food, sat.to_bits(), kept));
        }
    }

    /// Jar: regeneration heals 1.0f each 50>>amp ticks and clamps at max health.
    #[test]
    fn regeneration_cadence_matches_the_jar() {
        let mut p = player(0.5);
        p.add_effect(EffectKind::Regeneration, 260, 2);
        let mut changes = Vec::new();
        for t in 1..=260 {
            let before = p.health;
            p.tick_effects(0);
            if p.health != before {
                changes.push((t, p.health));
            }
        }
        assert_eq!(&changes[..6], &[(9, 1.5), (21, 2.5), (33, 3.5), (45, 4.5), (57, 5.5), (69, 6.5)][..]);
        // The jar's last change is @237:20.0 (setHealth clamp from 20.5).
        assert_eq!(*changes.last().expect("regen healed"), (237, 20.0));
    }

    /// Jar: poison never fires at or below 1.0f; from 1.5 the debit lands at
    /// 0.5; absorption eats the debit first.
    #[test]
    fn poison_floor_and_absorption_eat_like_the_jar() {
        let mut p = player(1.0);
        p.add_effect(EffectKind::Poison, 25, 0);
        p.tick_effects(0);
        assert_eq!(p.health, 1.0, "the guard blocks at exactly 1.0f");

        let mut p = player(1.5);
        p.add_effect(EffectKind::Poison, 25, 0);
        p.tick_effects(0);
        assert_eq!(p.health.to_bits(), 0.5f32.to_bits());

        let mut p = player(1.5);
        p.add_effect(EffectKind::Absorption, 100, 0);
        p.add_effect(EffectKind::Poison, 25, 0);
        p.tick_effects(0);
        assert_eq!((p.health.to_bits(), p.absorption.to_bits()), (1.5f32.to_bits(), 3.0f32.to_bits()));
    }

    /// Jar: wither is lethal; repeated 1.0f debits take a bare player to 0.
    #[test]
    fn wither_kills() {
        let mut p = player(20.0);
        p.add_effect(EffectKind::Wither, 1000, 0);
        let mut ticks = 0;
        while p.health > 0.0 && ticks < 1000 {
            // baseTick decrements the hurt window each server tick.
            if p.hurt_cooldown.remaining_ticks > 0 {
                p.hurt_cooldown.remaining_ticks -= 1;
            }
            p.tick_effects(0);
            ticks += 1;
        }
        assert_eq!(p.health, 0.0);
    }

    /// Jar: absorption is 4*(amp+1) on add, max() on re-add, removed when
    /// drained, and its shield is clamped away on expiry.
    #[test]
    fn absorption_lifecycle_matches_the_jar() {
        for amp in 0..=3 {
            let mut p = player(20.0);
            p.add_effect(EffectKind::Absorption, 10, amp);
            assert_eq!(p.absorption, 4.0 * (amp + 1) as f32);
            p.add_effect(EffectKind::Absorption, 10, amp);
            assert_eq!(p.absorption, 4.0 * (amp + 1) as f32, "re-add is max()");
            // One raw 1.0f magic debit eats one absorption point.
            super::hurt(&mut p, 1.0);
            assert_eq!((p.absorption, p.health), (4.0 * (amp + 1) as f32 - 1.0, 20.0));
            // Drain the shield the way the harness drained it with the jar's
            // actuallyHurt: repeated equal debits, outside the hurt window
            // (inside the window, 4.0 <= lastHurt 4.0 is refused).
            while p.absorption > 0.0 {
                let debit = 4.0f32.min(p.absorption);
                p.absorption -= debit;
            }
            p.tick_effects(0);
            assert!(p.effect_book.is_empty(), "drained absorption effect removes itself");
            // Duration expiry on a fresh book zeroes the shield via MAX_ABSORPTION.
            let mut p2 = player(20.0);
            p2.add_effect(EffectKind::Absorption, 3, amp);
            for _ in 0..5 {
                p2.tick_effects(0);
            }
            assert!(p2.effect_book.is_empty());
            assert_eq!(p2.absorption, 0.0, "onEffectsRemoved clamps the shield to the new max");
        }
    }

    /// Jar: `removeAllEffects` (`@0-54`) clears the book, ticks nothing, and runs the hook an expiry
    /// runs (`onEffectsRemoved`, `@0-142`): MAX_HEALTH and MAX_ABSORPTION leave with their instances.
    #[test]
    fn remove_all_effects_ticks_nothing_and_runs_the_hooks() {
        // 12 % (25 >> 1) == 0: this instance lands when the book ticks.
        let mut ticking = player(2.0);
        ticking.add_effect(EffectKind::Poison, 12, 1);
        ticking.tick_effects(0);
        assert_eq!(ticking.health, 1.0);
        let mut p = player(2.0);
        p.add_effect(EffectKind::Poison, 12, 1);
        p.add_effect(EffectKind::Wither, 40, 0);
        p.add_effect(EffectKind::HealthBoost, 100, 2);
        p.add_effect(EffectKind::Absorption, 100, 0);
        p.add_effect(EffectKind::FireResistance, 100, 0);
        p.effects = true;
        p.remove_all_effects();
        assert!(p.effect_book.is_empty() && !p.effects);
        assert_eq!((p.health, p.max_health, p.absorption), (2.0, 20.0, 0.0), "hooks only, no debit");
        assert!(!p.profile.fire_resistance, "the fire gate's flag leaves with its instance");
    }

    /// Jar: instant heal is max(4<<amp,0) per tick and (int)(potency*(4<<amp)+0.5)
    /// per potion; instant damage is 6<<amp; the harm side floors at 0 health.
    #[test]
    fn instant_effects_scale_like_the_jar() {
        let heal_from_1 = |amp, potency| {
            let mut p = player(1.0);
            p.apply_instantaneous(EffectKind::InstantHealth, amp, potency);
            p.health
        };
        assert_eq!(heal_from_1(0, 1.0), 5.0);
        assert_eq!(heal_from_1(2, 0.5), 9.0, "(int)(0.5*16+0.5) = 8");
        assert_eq!(heal_from_1(3, 0.5), 17.0, "(int)(0.5*32+0.5) = 16");
        // 6<<amp magic through a fresh hurt window from full health.
        let harm_from_full = |amp| {
            let mut p = player(20.0);
            p.apply_instantaneous(EffectKind::InstantDamage, amp, 1.0);
            p.health
        };
        assert_eq!(harm_from_full(0), 14.0);
        assert_eq!(harm_from_full(1), 8.0);
        assert_eq!(harm_from_full(2), 0.0, "24 damage floors a bare player");
    }
    /// Jar: health boost adds 4*(amp+1) max health and clamps health back on removal.
    #[test]
    fn health_boost_bounds_match_the_jar() {
        for amp in 0..=3 {
            let mut p = player(20.0);
            p.add_effect(EffectKind::HealthBoost, 100, amp);
            assert_eq!(p.max_health, 20.0 + 4.0 * (amp + 1) as f32);
            p.health = p.max_health;
            // Expire it: the MAX_HEALTH modifier leaves and health clamps to 20.
            p.effect_book[0].duration = 1;
            p.tick_effects(0);
            assert_eq!((p.max_health, p.health), (20.0, 20.0));
        }
    }

    /// Jar: a stronger shorter dose hides the running one; at 0 the stack
    /// downgrades and runs out at 10 + 90 ticks.
    #[test]
    fn hidden_stack_downgrades_and_expires_like_the_jar() {
        let mut p = player(20.0);
        p.add_effect(EffectKind::Hunger, 100, 0);
        p.add_effect(EffectKind::Hunger, 10, 1);
        let stored = p.effect_book.last().unwrap();
        assert_eq!((stored.amplifier, stored.duration), (1, 10));
        assert!(stored.hidden().is_some(), "the weak dose is hidden, not dropped");
        let mut downgraded_at = None;
        let mut expired_at = None;
        for t in 1..=120 {
            // The harness samples the amplifier before each tick, so its
            // downgradedAtTick is the tick after the in-tick downgrade.
            if let Some(stored) = p.effect_book.last() {
                if downgraded_at.is_none() && stored.amplifier == 0 {
                    downgraded_at = Some(t);
                }
            }
            p.tick_effects(0);
            if p.effect_book.is_empty() {
                expired_at = Some(t);
                break;
            }
        }
        assert_eq!((downgraded_at, expired_at), (Some(11), Some(100)));
    }

    /// Jar: infinite (-1) duration never decrements; a 0-duration instance is dropped.
    #[test]
    fn infinite_and_zero_durations_match_the_jar() {
        let mut p = player(20.0);
        p.add_effect(EffectKind::Hunger, -1, 0);
        for _ in 0..50 {
            p.tick_effects(0);
        }
        assert_eq!(p.effect_book[0].duration, -1);
        let mut zero = MobEffectInstance::new(EffectKind::Hunger, 0, 0);
        let mut p = player(20.0);
        assert!(!zero.tick_server(&mut p, 0));
    }
    /// The book rides the state's wire as its last tail, hidden stacks included.
    #[test]
    fn the_book_round_trips_on_the_wire() {
        let mut p = player(20.0);
        let spawn = p.bits().len();
        p.add_effect(EffectKind::Hunger, 100, 0);
        p.add_effect(EffectKind::Hunger, 10, 1);
        p.add_effect(EffectKind::HealthBoost, 50, 2);
        let bits = p.bits();
        assert!(bits.len() > spawn + 26);
        let back = PlayerState::from_bits(&bits).unwrap();
        assert_eq!((back.bits(), back.effect_book, back.max_health), (bits, p.effect_book, p.max_health));
    }
}

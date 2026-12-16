// Mojang 26.2 air supply, ported from the jar: LivingEntity.baseTick offsets 206..419,
// LivingEntity.decreaseAirSupply / increaseAirSupply / shouldTakeDrowningDamage,
// MobEffectUtil.hasWaterBreathing / shouldEffectsRefillAirsupply, Entity.getMaxAirSupply.
// Executed against the 26.2 server jar in
// lab/results/local-20261122-145218-28368-1-0-port-air-drowning-and-breath.

use crate::basis::clock;

/// Entity.getMaxAirSupply — sipush 300; Entity's constructor defines air to this.
pub const MAX_AIR_SUPPLY: i32 = 300;
/// LivingEntity.baseTick offset 327 — hurtServer(damageSources().drown(), 2.0F).
pub const DROWN_DAMAGE: f32 = 2.0;
/// LivingEntity.increaseAirSupply — Math.min(air + 4, getMaxAirSupply()).
pub const REFILL_PER_TICK: i32 = 4;
/// The refill as the clock's crossing: four a tick, landing on the maximum, which is
/// `increaseAirSupply`'s `min(air + 4, 300)` with the bound as the landing. It fires nothing — a
/// refill has no effect — so only its value is read.
const REFILL: clock::Crossing<i32> = clock::Crossing { step: REFILL_PER_TICK, at: MAX_AIR_SUPPLY, land: MAX_AIR_SUPPLY };

/// The three effects the breath gates read (MobEffectUtil).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BreathEffects {
    /// MobEffects.WATER_BREATHING
    pub water_breathing: bool,
    /// MobEffects.CONDUIT_POWER
    pub conduit_power: bool,
    /// MobEffects.BREATH_OF_THE_NAUTILUS (26.2)
    pub breath_of_the_nautilus: bool,
}

/// MobEffectUtil.hasWaterBreathing: any of water breathing, conduit power,
/// breath of the nautilus. All three stop air loss.
pub fn has_water_breathing(effects: &BreathEffects) -> bool {
    effects.water_breathing || effects.conduit_power || effects.breath_of_the_nautilus
}

/// MobEffectUtil.shouldEffectsRefillAirsupply: false only under a pure Breath of the
/// Nautilus — nautilus present without water breathing and without conduit power.
pub fn effects_refill_air_supply(effects: &BreathEffects) -> bool {
    !(effects.breath_of_the_nautilus && !effects.water_breathing && !effects.conduit_power)
}

/// The air clock's crossing fired this tick: `LivingEntity.baseTick`'s drown, which resets air to 0,
/// broadcasts entity event 67 and then hurts (offsets 306..331). What the hurt costs is the Drown
/// row's (`env_damage::RATES`), the one place its amount is stated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drown;

/// One server tick of the breath section of LivingEntity.baseTick, after Entity.baseTick
/// (fire, fluid trackers) and before aiStep/travel — breath judges the pre-move position.
///
/// The whole section is two deciders and one clock: does this tick lose air, and does it refill?
/// `in_water` is the eye in the water column and not in a bubble column (offset 241); the loss
/// branch is `LivingEntity.decreaseAirSupply` gated by CAN_BREATHE_UNDER_WATER, the three water
/// breathing effects and creative; the refill branch is `increaseAirSupply` (min(air + 4, 300)),
/// gated by `shouldEffectsRefillAirsupply` only while the eye is in water.
///
/// Both branches are one read of `basis::clock`: the loss steps `clock::AIR` (a tick is −1, −20 is
/// the drown and 0 the reset the jar does on it), the refill steps [`REFILL`] to its pin.
/// `oxygen_bonus` is the OXYGEN_BONUS attribute, and it is the loss's step: Respiration's draw
/// passes when `nextDouble() >= 1 / (bonus + 1)` and costs no air, and at bonus 0 no draw happens at
/// all, exactly as the bytecode orders it (enchantment/respiration.json: linear, base 1.0,
/// per_level_above_first 1.0, add_value, head slot).
///
/// `eye_in_water`: Entity.isEyeInFluid(FluidTags.WATER) — the fluid trackers hold it when
/// the eye point sits inside the fluid column at its own block X/Z, waterlogged blocks
/// included (EntityFluidInteraction.update, blockY <= eyeY <= blockY + fluidHeight).
/// `eye_in_bubble_column`: the block at the eye position is a bubble column; its fluid
/// still counts as water, but baseTick skips the loss branch for it (offset 241).
/// `can_breathe_underwater`: EntityTypeTags.CAN_BREATHE_UNDER_WATER; false for players.
/// `player_invulnerable`: Player.getAbilities().invulnerable (creative); it also leaves
/// the refill gate open, so creative air regenerates underwater.
pub fn tick_air(
    air: i32,
    eye_in_water: bool,
    eye_in_bubble_column: bool,
    effects: &BreathEffects,
    oxygen_bonus: f64,
    player_invulnerable: bool,
    can_breathe_underwater: bool,
    random: &mut crate::math::JavaRandom,
) -> (i32, Option<Drown>) {
    let in_water = eye_in_water && !eye_in_bubble_column;
    let (mut air, mut drown) = (air, None);
    if in_water && !can_breathe_underwater && !has_water_breathing(effects) && !player_invulnerable {
        let passed = oxygen_bonus > 0.0 && random.next_double() >= 1.0 / (oxygen_bonus + 1.0);
        drown = clock::Crossing { step: if passed { 0 } else { -1 }, ..clock::AIR }.tick(&mut air).then_some(Drown);
    } else if air < MAX_AIR_SUPPLY && (!in_water || effects_refill_air_supply(effects)) {
        REFILL.tick(&mut air);
    }
    (air, drown)
}

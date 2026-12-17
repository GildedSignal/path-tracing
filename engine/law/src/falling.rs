//! Mojang 26.2 falling blocks (sand, gravel, concrete powder, anvil, dragon egg, stalactite):
//! flight recurrence, timeout discard, anvil/stalactite/stalagmite damage, and the
//! grounded landing placement two-conjunct gate.
//!
//! The family is three types in the jar: `FallingBlock` (sand, red sand, gravel, the anvil, the
//! dragon egg, the sixteen concrete powders), `BrushableBlock` (suspicious sand and gravel) and
//! `SpeleothemBlock` (pointed dripstone's stalactite), the three implementers of `Fallable`. Two
//! blocks that fall are *not* in it and are named here so nobody adds them twice: `ScaffoldingBlock`
//! has no `Fallable` and drops its own body from `tick` (`ScaffoldingBlock.tick @44-98`: a cell
//! whose distance is 7 and was already 7 falls, one that was nearer is destroyed), and
//! `SnowLayerBlock` never falls at all (`SnowLayerBlock.randomTick @0-25`: block light above 11
//! drops the layer). The delay a place owes is the family's, not one number: five for the egg.
//!
//! Ported from:
//! - `lab/results/local-20261118-2344-1-0-port-falling-block-flight-and-anvil/dossier.md`
//! - `lab/results/local-20261114-1226-1-0-port-falling-block-landing-place/dossier.md`

use crate::basis::body::{Order, ITEM};
use crate::cell_state::FallingKind;
use crate::neighbor::update_flags;
use crate::{math, Vec3};

/// `FallingBlockEntity.fall(level, pos, state) 5-32`: center X/Z (`+ 0.5`), raw block Y, `Vec3::ZERO`.
#[inline]
pub fn spawn(x: i32, y: i32, z: i32) -> (f64, f64, f64) {
    let pos = Vec3::block_bottom_center([x, y, z]);
    (pos.x, pos.y, pos.z)
}

/// One free-air flight tick (vertical): `vy -= 0.04`, `y += vy`, `vy *= (double)0.98f`.
#[inline]
pub fn flight_tick(y: f64, vy: f64) -> (f64, f64) {
    let (mut p, mut v) = (Vec3::new(0.0, y, 0.0), Vec3::new(0.0, vy, 0.0));
    ITEM.tick(Order::GravityMoveDrag, &mut p, &mut v, false);
    (p.y, v.y)
}

/// `FallingBlockEntity.tick 800-847`: timeout discard check after `time += 1` and `move`.
#[inline]
pub const fn discards(time: i32, block_y: i32, min_y: i32, max_y: i32) -> bool {
    (time > 100 && (block_y <= min_y || block_y > max_y)) || time > 600
}

/// `FallingBlockEntity.causeFallDamage 9-15`: `Mth.ceil(fall_distance - 1.0)`.
#[inline]
pub fn fall_distance_cells(fall_distance: f64) -> i32 {
    math::ceil(fall_distance - 1.0)
}

/// `FallingBlockEntity.causeFallDamage 82-100`: `min(Mth.floor(cells * per_distance), max)` in `f32`.
#[inline]
pub fn fall_damage(cells: i32, per_distance: f32, max: i32) -> f32 {
    if cells < 0 {
        return 0.0;
    }
    math::floor_f32(cells as f32 * per_distance).min(max) as f32
}

/// `FallingBlock.getDelayAfterPlace @0-1`: two ticks after a place or a shape update, in the
/// scheduled-tick queue (`FallingBlock.onPlace @0-10`, `updateShape @0-30`).
pub const DELAY_AFTER_PLACE: i32 = 2;

/// `DragonEggBlock.getDelayAfterPlace @0-1`: the egg names five, so a placed egg stands four ticks
/// longer than a sand before its own `tick` asks whether it falls.
pub const DRAGON_EGG_DELAY_AFTER_PLACE: i32 = 5;

/// The delay the scheduled tick is owed after a place or a shape update, by the block that owes it.
/// Every kind of the family takes [`DELAY_AFTER_PLACE`] but the egg; the block name is the law's
/// own spelling (`dragon_egg`, no namespace).
#[inline]
pub fn delay_after_place(block: &str) -> i32 {
    if block == "dragon_egg" {
        DRAGON_EGG_DELAY_AFTER_PLACE
    } else {
        DELAY_AFTER_PLACE
    }
}

/// `DragonEggBlock.teleport @15-20`: up to a thousand tries for a cell to teleport into.
pub const DRAGON_EGG_TELEPORT_TRIES: i32 = 1000;

/// `DragonEggBlock.teleport @23-81`: one try's offset, six draws in order — `nextInt(16)` minus
/// `nextInt(16)` for X, `nextInt(8)` minus `nextInt(8)` for Y, `nextInt(16)` minus `nextInt(16)` for
/// Z. The draws are passed in as the caller read them, so the order is the row.
#[inline]
pub fn dragon_egg_offset(draws: [i32; 6]) -> [i32; 3] {
    [
        draws[0] - draws[1],
        draws[2] - draws[3],
        draws[4] - draws[5],
    ]
}

/// `DragonEggBlock.teleport @86-129`: a tried cell is taken when it is air, the cell below it is
/// **not** air, and it lies inside the world border and the build height.
#[inline]
pub fn dragon_egg_accepts(
    is_air: bool,
    below_is_air: bool,
    in_border: bool,
    in_build_height: bool,
) -> bool {
    is_air && !below_is_air && in_border && in_build_height
}

/// `Entity.move`'s fall reset, which runs before the move: a body that already carries a fall
/// distance and moves at least a block (length squared `>= 1.0`) looks `min(|movement|, 8)` cells
/// ahead for a cell that stops a fall — a water cell or a block the jar's `fall_damage_resetting`
/// row names — and starts its distance again from zero. A slower body looks at nothing, however deep
/// the water it is in.
pub fn resets_fall_ahead(from: Vec3, movement: Vec3, reaches: impl FnMut(crate::BlockPos) -> bool) -> bool {
    if movement.length_sqr() < 1.0 {
        return false;
    }
    let reach = movement.length_sqr().sqrt().min(8.0);
    crate::basis::ray::cells(from, from.plus(movement.normalize().scale(reach)), reaches)
}

/// `FallingBlockEntity.fall` leaves `hurtEntities` `false` (`-…`); only two classes call
/// `setHurtsEntities`, and this is the row of each: an anvil hurts `2.0f` a cell to `40`, a
/// stalactite hurts its own height rule (see [`stalactite_hurt`]) to the same `40`, and every other
/// falling block -- sand, red sand, gravel, the eight concrete powders, suspicious sand and gravel --
/// hurts nothing at all.
pub const ANVIL_HURT: Option<(f32, i32)> = Some((ANVIL_PER_DISTANCE, ANVIL_MAX_DAMAGE));
/// The kinds that fall and never hurt.
pub const INERT_HURT: Option<(f32, i32)> = None;

pub const ANVIL_PER_DISTANCE: f32 = 2.0;
pub const ANVIL_MAX_DAMAGE: i32 = 40;
/// `FallingBlockEntity`'s `fallDamageMax` field as its constructor leaves it: forty for every kind,
/// an anvil's `setHurtsEntities` naming the same number. A sand that hurts nothing still carries it.
pub const FALL_HURT_MAX: i32 = 40;

/// `Entity.lavaIgnite @0-15` → `igniteForSeconds(15)` → `igniteForTicks(300)`: a body that already
/// carries a longer burn keeps it (`igniteForTicks @0-17` writes only when the count is short), so
/// a falling block that stays in lava stays at three hundred.
pub const LAVA_IGNITE_TICKS: i32 = 300;

/// `Entity.lavaIgnite` on a body whose fire is already counted down: the longer of the two.
#[inline]
pub const fn ignited(remaining_fire_ticks: i32) -> i32 {
    if remaining_fire_ticks < LAVA_IGNITE_TICKS { LAVA_IGNITE_TICKS } else { remaining_fire_ticks }
}

/// `Entity.clearFire @0-12`: `setRemainingFireTicks(min(0, remainingFireTicks))` — the water's
/// `InsideBlockEffectType.EXTINGUISH` row.
#[inline]
pub const fn cleared_fire(remaining_fire_ticks: i32) -> i32 {
    if remaining_fire_ticks < 0 { remaining_fire_ticks } else { 0 }
}

/// `Entity.applyEffectsFromBlocks @76-113` and `Entity.playEntityOnFireExtinguishedSound @0-67`: a
/// body that was on fire and is not any more plays the extinguish sound, whose pitch is
/// `1.6f + (nextFloat - nextFloat) * 0.4f` — **two** draws of the body's own random. The sound is the
/// transition's, not the state's, and a world with no player in earshot still pays the draws.
#[inline]
pub fn extinguished_sound(was_on_fire: bool, now_on_fire: bool, random: &mut crate::math::JavaRandom) {
    if was_on_fire && !now_on_fire {
        random.next_float();
        random.next_float();
    }
}

/// `SpeleothemBlock.MAX_STALACTITE_HEIGHT_FOR_DAMAGE_CALCULATION` (`<clinit>` `bipush 6`).
pub const STALACTITE_MIN_DAMAGE_HEIGHT: i32 = 6;

/// `SpeleothemBlock.spawnFallingStalactite @34-65`: `max(1 + break_y - tip_y, 6)` per block, max 40.
/// Six is a floor and not a cap: a break a single cell above the tip still hurts as a six-cell
/// stalactite, and a chain twenty cells long only ever hurts forty.
#[inline]
pub fn stalactite_hurt(break_y: i32, tip_y: i32) -> (f32, i32) {
    ((1 + break_y - tip_y).max(STALACTITE_MIN_DAMAGE_HEIGHT) as f32, ANVIL_MAX_DAMAGE)
}

/// `FallingBlockEntity.causeFallDamage 131-204`: anvil degradation roll when `dmg > 0`.
#[inline]
pub fn anvil_degrades(cells: i32, next_float: f32) -> bool {
    next_float < (0.05f32 + cells as f32 * 0.05f32)
}

/// `AnvilBlock.damage(BlockState)` progression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnvilStage {
    Intact,
    Chipped,
    Damaged,
    Broken,
}

impl AnvilStage {
    #[inline]
    pub const fn damage(self) -> Self {
        match self {
            Self::Intact => Self::Chipped,
            Self::Chipped => Self::Damaged,
            Self::Damaged | Self::Broken => Self::Broken,
        }
    }
}

/// `FallingBlock.isFree(BlockState) 0-36`: `isAir || is(FIRE) || liquid || canBeReplaced`.
#[inline]
pub const fn is_free(is_air: bool, is_fire: bool, is_liquid: bool, can_be_replaced: bool) -> bool {
    is_air || is_fire || is_liquid || can_be_replaced
}

/// `BrushableBlock.tick 28-67`: a suspicious block falls like sand and `disableDrop` means it leaves
/// no item behind. Nothing brushable ever comes to rest: nature's `suspicious_sand_h*` has the
/// entity gone on the tick its box reaches the floor, no cell written where it fell, no item born.
/// The landing gate is where that shows — the carried state cannot survive the landing.
#[inline]
pub const fn breaks_on_landing(kind: FallingKind) -> bool {
    matches!(kind, FallingKind::Brushable)
}

/// `ConcretePowderBlock` solidifies into its own colour: its name with `_powder` dropped
/// (`white_concrete_powder` → `white_concrete`).
#[inline]
pub fn concrete_of(powder: &str) -> &str {
    powder.strip_suffix("_powder").unwrap_or(powder)
}

/// `FallingBlockEntity.tick @263-280`: velocity is damped before checking landing predicates.
#[inline]
pub fn damp_landing_velocity(vel: Vec3) -> Vec3 {
    Vec3::new(vel.x * 0.7, vel.y * -0.5, vel.z * 0.7)
}

/// Server-side inputs for `FallingBlockEntity.tick @241-797`.
#[derive(Clone, Copy, Debug)]
pub struct LandingContext {
    pub on_ground: bool,
    /// The jar's `bl5`: a concrete powder is "in water" when the cell it stands in holds water
    /// (`@104-131`), or when its own sweep crossed a water source above one block a tick
    /// (`@133-239`). `resolve_landing` conjoins it with `is_concrete_powder` (`@242-253`); water
    /// alone never lands a fall.
    pub in_water: bool,
    pub landing_is_moving_piston: bool,
    pub cancel_drop: bool,
    pub landing_can_be_replaced: bool,
    pub carried_can_survive: bool,
    pub below_is_free: bool,
    pub is_concrete_powder: bool,
    pub carried_has_waterlogged: bool,
    pub landing_fluid_is_water: bool,
    pub drop_item: bool,
    pub entity_drops_gamerule: bool,
    pub set_block_succeeded: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LandingOutcome {
    /// Neither `onGround` nor `bl2` (`@242-253 -> 800`): stays airborne to timeout check / drag.
    Airborne,
    /// Landing cell is `MOVING_PISTON` (`@285 -> 797`): survives to drag without placement or drop.
    SurviveMovingPiston,
    /// `cancelDrop` (`@295 -> 787`): discarded + `callOnBrokenAfterFall`, no item drop.
    DiscardCancelledNoDrop,
    /// Both conjuncts hold & `setBlock(..., 3)` succeeds (`@451-530`): placed, discarded, `onLand`.
    Placed { flags: i32, waterlogged: bool },
    /// Precondition refused (`@390/395 -> 741`): discards first, drops item if `drop_item && entity_drops`.
    PreconditionRefuse { spawn_drop: bool },
    /// `setBlock` returned `false` with `drop_item == false` (`@699 -> 784`): retries next tick.
    SetBlockRejectedRetry,
    /// `setBlock` returned `false` with `drop_item == true` (`@722-734`): discards, spawns item if gamerule.
    SetBlockRejectedDiscard { spawn_drop: bool },
}

/// Exact `FallingBlockEntity.tick @241-797` grounded placement decision gate (claims C2–C7).
pub const fn resolve_landing(ctx: LandingContext) -> LandingOutcome {
    // `@242-253`: on the ground, or `bl2` — concrete powder whose own cell holds water. Water alone
    // never lands a fall; `bl2` is asked again below, where it ignores the free cell under the powder.
    let powder_in_water = ctx.is_concrete_powder && ctx.in_water;
    if !ctx.on_ground && !powder_in_water {
        return LandingOutcome::Airborne;
    }
    if ctx.landing_is_moving_piston {
        return LandingOutcome::SurviveMovingPiston;
    }
    if ctx.cancel_drop {
        return LandingOutcome::DiscardCancelledNoDrop;
    }
    let can_replace = ctx.landing_can_be_replaced;
    let keep_falling = ctx.below_is_free && !powder_in_water;
    let survives_and_supported = ctx.carried_can_survive && !keep_falling;
    if !can_replace || !survives_and_supported {
        return LandingOutcome::PreconditionRefuse {
            spawn_drop: ctx.drop_item && ctx.entity_drops_gamerule,
        };
    }
    if ctx.set_block_succeeded {
        LandingOutcome::Placed {
            flags: update_flags::ALL, // 3
            waterlogged: ctx.carried_has_waterlogged && ctx.landing_fluid_is_water,
        }
    } else if !ctx.drop_item {
        LandingOutcome::SetBlockRejectedRetry
    } else {
        LandingOutcome::SetBlockRejectedDiscard {
            spawn_drop: ctx.entity_drops_gamerule,
        }
    }
}

/// `ConcretePowderBlock.touchesLiquid @0-114`: water beside the cell, behind a face that does not
/// hold it. `neighbor_water_and_non_sturdy` is the six faces' answers, indexed by `Direction::ALL`
/// `[D, U, N, S, W, E]`. The loop `continue`s over `Down` only when the cell itself cannot solidify
/// (`@43-59`), so a powder standing in the lake reads the water below it *and* every side, while a
/// dry powder never reads the cell below at all: water under a dry powder is a hole it falls in.
#[inline]
pub const fn touches_liquid(cell_is_water: bool, neighbor_water_and_non_sturdy: [bool; 6]) -> bool {
    let mut i = if cell_is_water { 0 } else { 1 }; // Down counts only for a cell that can solidify
    while i < 6 {
        if neighbor_water_and_non_sturdy[i] {
            return true;
        }
        i += 1;
    }
    false
}

/// `ConcretePowderBlock.shouldSolidify @0-20`: `canSolidify(oldState) || touchesLiquid(...)` — the
/// state a landing replaces is water itself, or water touches the cell. `updateShape` asks
/// [`touches_liquid`] alone; the landing asks both.
#[inline]
pub const fn concrete_powder_should_solidify(
    cell_is_water: bool,
    neighbor_water_and_non_sturdy: [bool; 6],
) -> bool {
    cell_is_water || touches_liquid(cell_is_water, neighbor_water_and_non_sturdy)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reproduces `Witness.java` cases A, B, C and `patch.out` C3/C7 from
    /// `local-20261114-1226-1-0-port-falling-block-landing-place`.
    #[test]
    fn landing_two_conjunct_gate_and_concrete_powder() {
        let eligible = LandingContext {
            on_ground: true,
            in_water: false,
            landing_is_moving_piston: false,
            cancel_drop: false,
            landing_can_be_replaced: true,
            carried_can_survive: true,
            below_is_free: false,
            is_concrete_powder: false,
            carried_has_waterlogged: false,
            landing_fluid_is_water: false,
            drop_item: true,
            entity_drops_gamerule: true,
            set_block_succeeded: true,
        };
        assert_eq!(
            resolve_landing(eligible),
            LandingOutcome::Placed { flags: 3, waterlogged: false }
        );
        // Case B: blocked cell (e.g. stone) -> precondition refuse
        assert_eq!(
            resolve_landing(LandingContext { landing_can_be_replaced: false, ..eligible }),
            LandingOutcome::PreconditionRefuse { spawn_drop: true }
        );
        // Case C: replaceable air over free air -> precondition refuse
        assert_eq!(
            resolve_landing(LandingContext { below_is_free: true, ..eligible }),
            LandingOutcome::PreconditionRefuse { spawn_drop: true }
        );
        // Concrete powder in water ignores below_is_free!
        assert_eq!(
            resolve_landing(LandingContext {
                on_ground: false,
                in_water: true,
                below_is_free: true,
                is_concrete_powder: true,
                ..eligible
            }),
            LandingOutcome::Placed { flags: 3, waterlogged: false }
        );
        // Water alone lands nothing: a block dropped into a lake keeps its flight.
        assert_eq!(
            resolve_landing(LandingContext { on_ground: false, in_water: true, ..eligible }),
            LandingOutcome::Airborne
        );
        // A brushable is destroyed where it lands and drops nothing: the gate refuses it and
        // `disableDrop` leaves the refuse without a drop.
        assert_eq!(
            resolve_landing(LandingContext {
                carried_can_survive: false,
                drop_item: false,
                ..eligible
            }),
            LandingOutcome::PreconditionRefuse { spawn_drop: false }
        );
        // A powder solidifies into its own colour, not a stand-in.
        assert_eq!(concrete_of("white_concrete_powder"), "white_concrete");
        assert_eq!(concrete_of("red_concrete_powder"), "red_concrete");
        assert!(breaks_on_landing(FallingKind::Brushable));
        assert!(!breaks_on_landing(FallingKind::Sand));
        // Moving piston survival + setBlock rejection retry vs discard
        assert_eq!(
            resolve_landing(LandingContext { landing_is_moving_piston: true, ..eligible }),
            LandingOutcome::SurviveMovingPiston
        );
        assert_eq!(
            resolve_landing(LandingContext { set_block_succeeded: false, drop_item: false, ..eligible }),
            LandingOutcome::SetBlockRejectedRetry
        );
        // Concrete powder ignores water below unless cell itself is water
        assert!(!concrete_powder_should_solidify(false, [true, false, false, false, false, false]));
        assert!(concrete_powder_should_solidify(false, [false, false, true, false, false, false]));
        assert_eq!(AnvilStage::Intact.damage().damage().damage(), AnvilStage::Broken);
    }

    /// `ConcretePowderBlock.touchesLiquid`: the shape update's only question. Water in the cell
    /// counts through the face below it, water beside the cell through any face but that one — and
    /// reading the face below is a skip, not a return: a powder standing in the lake still reads
    /// the faces beside it.
    #[test]
    fn a_powder_touches_the_water_that_reaches_it() {
        assert!(touches_liquid(false, [false, false, true, false, false, false]), "water north of it");
        assert!(!touches_liquid(false, [true, false, false, false, false, false]), "water under a dry powder is a hole it falls in");
        assert!(touches_liquid(true, [true, false, false, false, false, false]), "water under a powder standing in it");
        assert!(!touches_liquid(true, [false, false, false, false, false, false]), "waterlogged and nothing below");
        assert!(touches_liquid(true, [false, true, false, false, false, false]), "water above a powder standing in water");
        assert!(touches_liquid(true, [false, false, false, false, false, true]), "water east of a powder standing in water");
    }

    /// `FallingBlockEntity.tick 400-451`: the landing writes `WATERLOGGED = true` only when the
    /// carried state *has* the property (`@401-410`) and the landing cell's own fluid is water
    /// (`@413-427`) — the write is the gate's, so a sand lands dry in a lake and a waterlogged slab
    /// landed on stone keeps `waterlogged=false`.
    #[test]
    fn a_landing_waterlogs_only_the_state_that_can_hold_water() {
        let eligible = LandingContext {
            on_ground: true,
            in_water: false,
            landing_is_moving_piston: false,
            cancel_drop: false,
            landing_can_be_replaced: true,
            carried_can_survive: true,
            below_is_free: false,
            is_concrete_powder: false,
            carried_has_waterlogged: true,
            landing_fluid_is_water: true,
            drop_item: true,
            entity_drops_gamerule: true,
            set_block_succeeded: true,
        };
        assert_eq!(resolve_landing(eligible), LandingOutcome::Placed { flags: 3, waterlogged: true });
        assert_eq!(
            resolve_landing(LandingContext { landing_fluid_is_water: false, ..eligible }),
            LandingOutcome::Placed { flags: 3, waterlogged: false },
            "a dry cell never waterlogs what lands in it"
        );
        assert_eq!(
            resolve_landing(LandingContext { carried_has_waterlogged: false, ..eligible }),
            LandingOutcome::Placed { flags: 3, waterlogged: false },
            "sand has no WATERLOGGED property to set"
        );
    }

    /// `FallingBlock.getDelayAfterPlace @0-1` is the family's two, and the egg its own five
    /// (`DragonEggBlock.getDelayAfterPlace @0-1`): the only override in the jar's block package.
    #[test]
    fn a_place_is_owed_two_ticks_and_the_egg_five() {
        assert_eq!(delay_after_place("sand"), 2);
        assert_eq!(delay_after_place("white_concrete_powder"), 2);
        assert_eq!(delay_after_place("pointed_dripstone"), 2);
        assert_eq!(delay_after_place("dragon_egg"), 5);
    }

    /// `DragonEggBlock.teleport`: a thousand tries of `nextInt(16) - nextInt(16)` across,
    /// `nextInt(8) - nextInt(8)` down, `nextInt(16) - nextInt(16)` across (@23-81), taken by a cell
    /// that is air over a cell that is not, inside the border and the build height (@86-129).
    #[test]
    fn an_egg_teleports_a_thousand_tries_of_six_draws() {
        assert_eq!(DRAGON_EGG_TELEPORT_TRIES, 1000);
        assert_eq!(dragon_egg_offset([9, 4, 5, 1, 12, 3]), [5, 4, 9]);
        assert_eq!(dragon_egg_offset([0, 15, 0, 7, 3, 3]), [-15, -7, 0]);
        assert!(dragon_egg_accepts(true, false, true, true));
        assert!(!dragon_egg_accepts(true, true, true, true), "an egg never rests on air");
        assert!(!dragon_egg_accepts(false, false, true, true), "a cell it cannot stand in");
        assert!(!dragon_egg_accepts(true, false, false, true), "outside the border");
        assert!(!dragon_egg_accepts(true, false, true, false), "outside the build height");
    }
}

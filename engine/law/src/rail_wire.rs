//! The rail law wired onto a world: the one read the law needs, and the step it answers.
//!
//! The behaviour is one generator. A track cell states a direction and a shape, so the cell is a
//! segment; the cart's motion is a constraint along that segment plus the `basis::body::MINECART`
//! table, which is `minecart::Minecart::tick`. Until this module existed the recurrence only ran
//! on a test double (`TestRails` in `tests/jar.rs`), with the cart's conditions handed to it by
//! the test and the rails read from a map no world model produces. What a world has to supply is
//! here, so the same tick runs on any `&impl WorldMut`:
//!
//! - [`rail_under`]: `AbstractMinecart.tick`'s rail lookup — `floor(position)`, or the cell below
//!   it when that cell is in `BlockTags.RAILS` (`BaseRailBlock.isRail`).
//! - [`tick`]: the law's tick, then the rail the cart is on afterwards as data ([`RailStep`]).
//!   Which cell, which shape, and whether it is a lit golden rail is the whole observable a
//!   follower needs, and every field of it is a world fact rather than a number of this module's.
//!   The one thing the tick answers besides its rail is the activator rail's question: the cart's
//!   kind decides what a powered one asks for ([`Activation`]), and the cell is the one the cart
//!   was over before the move — `OldMinecartBehavior.tick` reads its state once (`@70-93`) and
//!   asks that state after `moveAlongTrack` (`@119-162`), so a cart that crosses onto an activator
//!   rail this tick is asked on the next one.
//!   The facing is written the same way and for the same reason: `@173-341` turns the cart to the
//!   direction its own move points at, which is a body fact the caller carries between ticks
//!   ([`Facing`]), so it is handed in and written back rather than returned.
//!
//! Three things are deliberately *not* answered here, because they are another generator's:
//!
//! - **Contact.** `Entity.move`'s swept collision is `basis::sweep`'s. A cart on rails never needs
//!   it — the law sets `position.y` from the rail line — but `comeOffTrack` reads `onGround`, so a
//!   caller that leaves the track supplies it (as `tests/jar.rs` does with its floor clamp). The
//!   box the tick sweeps for pickup and the push it gives (`minecart::contact`, `minecart::push`)
//!   are the same: the cart's box is its entity type's, and this crate holds no boxes.
//! - **Fluid.** `isInWater` is `Entity.updateFluidHeight` over the entity's box, and the box is an
//!   entity-type fact this crate does not hold. A cart's `in_water` is passed in, as the jar rows
//!   pass it; inventing a box here would be a number with no witness.
//! - **The detector rail.** `DetectorRailBlock`'s search box and its 20-tick schedule are
//!   `block_hooks` and `ticks`. A cart senses that block by asking them, not by moving — a cart on
//!   a detector rail runs the plain rail's rows even when the rail is powered, because the brake
//!   and the boost are `state.is(Blocks.POWERED_RAIL)` and not the `powered` property.

use crate::basis::cell::WorldMut;
use crate::minecart::{
    rail_at, rails_tag_below, Activation, CartConditions, Facing, Minecart, RailInfo,
};
use crate::{BlockPos, Vec3};

/// The rail a cart at `position` reads. `AbstractMinecart.tick` takes `floor(position)` and then,
/// when the cell *below* that one is in `BlockTags.RAILS`, takes the cell below — the cell the
/// position is in is not consulted first, so a cart a block above its rail reads the rail and a
/// cart on a rail reads the rail it stands in.
pub fn rail_under(world: &impl WorldMut, position: Vec3) -> Option<(BlockPos, RailInfo)> {
    let mut cell = crate::world::block_pos(position);
    if rails_tag_below(world, cell) {
        cell[1] -= 1;
    }
    rail_at(world, cell).map(|rail| (cell, rail))
}

/// The rail a cart is on after one tick: the cell the law read, the state that cell holds, and the
/// activator rail's question when the cell was one.
///
/// The state is `RailInfo` whole rather than a summary, because three of the law's rows hang off
/// three different parts of it: the shape is the line the cart is constrained to, `powered` with
/// `is_powered_rail` decide the `+0.06` boost, and `is_powered_rail` *without* `powered` is the
/// brake. A summary that folded `powered && is_powered_rail` into one "lit" flag would read the
/// same on a lit gold rail and hide the brake on an unlit one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailStep {
    /// The cell the law read: `floor(position)`, lowered when the rail is under it.
    pub cell: BlockPos,
    /// What that cell states: `BaseRailBlock.getRailShape` and `PoweredRailBlock.isPowered`.
    pub rail: RailInfo,
    /// `activateMinecart`'s question, `None` when the cell the cart was over is not an activator
    /// rail at all — the difference between "no rail of that kind" and "one asking for nothing"
    /// (an unpowered activator rail asks a hopper to *enable* it, and a TNT cart for nothing).
    pub activation: Option<Activation>,
}

/// One server tick of the rail law on a world, and the rail the cart ended on. `None` when the
/// cart left the track, which is the law's `come_off_track` branch.
///
/// `facing` is the body's rotation: the tick starts from it (`yRotO`, and the base a still cart
/// keeps) and leaves the one this tick's move points at, whichever branch the cart took.
pub fn tick(
    world: &impl WorldMut,
    cart: &mut Minecart,
    conditions: CartConditions,
    facing: &mut Facing,
) -> Option<RailStep> {
    // The state the tick asks the activator question of is the one it read before the move.
    let before = rail_under(world, cart.position);
    let from = cart.position;
    cart.tick(world, conditions);
    *facing = facing.turned(from, cart.position);
    let (cell, rail) = rail_under(world, cart.position)?;
    let activation = before
        .filter(|(_, rail)| rail.activator)
        .map(|(_, rail)| conditions.kind.activation(rail.powered));
    Some(RailStep { cell, rail, activation })
}

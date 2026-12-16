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
//!
//! Three things are deliberately *not* answered here, because they are another generator's:
//!
//! - **Contact.** `Entity.move`'s swept collision is `basis::sweep`'s. A cart on rails never needs
//!   it — the law sets `position.y` from the rail line — but `comeOffTrack` reads `onGround`, so a
//!   caller that leaves the track supplies it (as `tests/jar.rs` does with its floor clamp).
//! - **Fluid.** `isInWater` is `Entity.updateFluidHeight` over the entity's box, and the box is an
//!   entity-type fact this crate does not hold. A cart's `in_water` is passed in, as the jar rows
//!   pass it; inventing a box here would be a number with no witness.
//! - **The detector rail.** `DetectorRailBlock`'s search box and its 20-tick schedule are
//!   `block_hooks` and `ticks`. A cart senses that block by asking them, not by moving.

use crate::basis::cell::WorldMut;
use crate::minecart::{rail_at, rails_tag_below, CartConditions, Minecart, RailInfo};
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

/// The rail a cart is on after one tick: the cell the law read, and the state that cell holds.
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
}

/// One server tick of the rail law on a world, and the rail the cart ended on. `None` when the
/// cart left the track, which is the law's `come_off_track` branch.
pub fn tick(world: &impl WorldMut, cart: &mut Minecart, conditions: CartConditions) -> Option<RailStep> {
    cart.tick(world, conditions);
    let (cell, rail) = rail_under(world, cart.position)?;
    Some(RailStep { cell, rail })
}

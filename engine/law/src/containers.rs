//! A place hands over: slots in bands, one item per fire, on a clock, into the face it looks at.
//!
//! Behaviour: **a place with slots holds stacks in bands and, when its clock releases it, hands one
//! item to the neighbour it faces if that neighbour's seat admits it.** A chest, a barrel, a hopper,
//! a dropper and a dispenser are rows of that one rule — capacity, pivot, rate, and where an item
//! nobody admits goes — not five laws.
//!
//! The cell is already `items::Stock` (an amount with its band, `lo..=hi`) and the move into a seat
//! is already `items::add_resource` (empty seat adopts the giver's band, then `take` fills to the
//! top). What this file adds is what the five places share and the player inventory does not need:
//! which filled slot gives, how a place chooses it, and the counter that releases a place.
//!
//! Sources, `javap -p -c` of `D:/path-tracing-lab/server/versions/26.2/server-26.2.jar`:
//! `HopperBlockEntity` (`pushItemsTick` @0-46, `tryMoveItems` @0-90, `ejectItems` @0-132,
//! `suckInItems` @0-193, `tryTakeInItemFromSlot` @0-92, `tryMoveInItem` @0-197, `canMergeItems`
//! @0-25, `isOnCooldown` @0-14, `isOnCustomCooldown` @0-15, `inventoryFull` @0-52, `MOVE_ITEM_SPEED`
//! = `8`, `HOPPER_CONTAINER_SIZE` = `5`), `DispenserBlockEntity` (`CONTAINER_SIZE` = `9`,
//! `getRandomSlot` @0-66), `DropperBlock.dispenseFrom` @0-193, `ChestBlockEntity.getContainerSize`
//! @0-2 (`27`), `BarrelBlockEntity.<init>` @9-18 (`27`), `Container.canPlaceItem` / `canTakeItem`
//! (both `true` by default).

use crate::basis::clock::COOLDOWN;
use crate::items::{add_resource, SlotStack, Stock};

/// `HopperBlockEntity.MOVE_ITEM_SPEED`: what a place that moved rests for.
pub const MOVE_ITEM_SPEED: i32 = 8;

/// How a place chooses the filled slot it gives from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pivot {
    /// `HopperBlockEntity.ejectItems` @36-40: the first filled slot, then the next, until one lands.
    First,
    /// `DispenserBlockEntity.getRandomSlot` @42-57: one filled slot drawn evenly.
    Uniform,
}

/// One place's row: its capacity, its pivot, the counter that releases it (`None`: nothing in this
/// file drives it — a chest is only a receiver, a dropper is released by its redstone edge), and
/// whether a place that faces no container at all hands the item to the world instead of keeping it.
/// A place that faces a container which refuses the item keeps it, dropper or not
/// (`DropperBlock.dispenseFrom` @125-193: the world is reached only when there is no container).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub slots: usize,
    pub pivot: Pivot,
    pub rate: Option<i32>,
    pub to_world: bool,
}

/// `ChestBlockEntity.getContainerSize` @0-2: `27`.
pub const CHEST: Place = Place { slots: 27, pivot: Pivot::First, rate: None, to_world: false };
/// `BarrelBlockEntity.<init>` @9-18: `27`.
pub const BARREL: Place = Place { slots: 27, pivot: Pivot::First, rate: None, to_world: false };
/// `HopperBlockEntity.HOPPER_CONTAINER_SIZE`: `5`, and `pushItemsTick` drives it every `8`.
pub const HOPPER: Place = Place { slots: 5, pivot: Pivot::First, rate: Some(MOVE_ITEM_SPEED), to_world: false };
/// `DispenserBlockEntity.CONTAINER_SIZE`: `9`; a dropper is released by its redstone edge
/// (`redstone::dispenser_neighbor_changed`) and hands to the world when no container faces it.
pub const DROPPER: Place = Place { slots: 9, pivot: Pivot::Uniform, rate: None, to_world: true };
/// The same nine seats; its world fallback is the item's own `DispenseItemBehavior`.
pub const DISPENSER: Place = Place { slots: 9, pivot: Pivot::Uniform, rate: None, to_world: true };

/// One fire's move: one item leaves the first slot among `donors` that can place it and lands in the
/// first seat of `to` that admits it. `donors` is the face the giver is read through, in its order;
/// `admits` is the receiver's own gate (`Container.canPlaceItem`, then the face's). Returns the slot
/// that gave, or `None` when the item stayed home.
pub fn hand_over(
    from: &mut [SlotStack],
    donors: impl Iterator<Item = usize>,
    to: &mut [SlotStack],
    admits: impl Fn(usize, &SlotStack) -> bool,
) -> Option<usize> {
    for at in donors {
        if from[at].stock.empty() { continue; }
        let mut one = SlotStack { stock: Stock::new(1, 0, from[at].stock.hi), ..from[at] };
        for seat in 0..to.len() {
            if one.stock.empty() { break; }
            // tryMoveInItem @31-63: an empty seat takes any item whole, a filled one only the same
            // item, and the room is read from the incoming stack's own band.
            let merges = to[seat].item == one.item && to[seat].stock.amount <= to[seat].stock.hi;
            if (to[seat].stock.empty() || merges) && admits(seat, &one) {
                add_resource(&mut to[seat], &mut one, false);
            }
        }
        if one.stock.empty() {
            from[at].stock.amount -= 1;
            return Some(at);
        }
    }
    None
}

/// The slots a place gives from, in the order its pivot names: every slot in turn, or the one slot
/// the draw landed on. `picked` is `uniform_pivot`'s answer and is ignored by a `First` place, so a
/// hopper asks the random source for nothing.
pub fn donors(place: Place, picked: i32) -> impl Iterator<Item = usize> {
    (0..place.slots).filter(move |&at| place.pivot == Pivot::First || at as i32 == picked)
}

/// `DispenserBlockEntity.getRandomSlot` @0-66: a reservoir over the filled slots — one draw with
/// bound `1`, `2`, `3` … per filled slot, and the slot whose draw lands on `0` wins, later draws
/// replacing earlier ones. `-1` when the place holds nothing.
pub fn uniform_pivot(slots: &[SlotStack], mut draw: impl FnMut(i32) -> i32) -> i32 {
    let (mut picked, mut bound) = (-1, 1);
    for (at, slot) in slots.iter().enumerate() {
        if slot.stock.empty() { continue; }
        if draw(bound) == 0 { picked = at as i32; }
        bound += 1;
    }
    picked
}

/// `HopperBlockEntity.pushItemsTick` @0-45 + `tryMoveItems` @10-88: the counter steps down every
/// tick; a place that is not resting (`isOnCooldown` @0-14: `left > 0`) is released once, and only a
/// move sets it to `rate` — so a place that could not move is released again on the next tick.
pub fn fires(left: &mut i32, rate: i32, attempt: impl FnOnce() -> bool) -> bool {
    COOLDOWN.cool(left);
    if *left > COOLDOWN.pin || !attempt() { return false; }
    *left = rate;
    true
}

/// The tick a place is released on next: a place that moved is due one `period` later, and a place
/// that could not move is due on the very next tick, because `tryMoveItems` @69-88 sets the counter
/// to its rate only when something moved and `pushItemsTick` @18-27 pins it to `0` otherwise. That
/// pair is the whole difference between a cycle (a gait: one entry per period, zero wake-ups between)
/// and a poll (an entry per tick while the receiver has no room).
pub const fn due(tick: i64, moved: bool, period: i32) -> i64 {
    tick + if moved { period as i64 } else { 1 }
}

/// `HopperBlockEntity.tryMoveInItem` @114-188: a place that receives into a completely empty
/// inventory, while not on a custom cooldown (`isOnCustomCooldown` @0-15: `left > 8`), is set back to
/// `MOVE_ITEM_SPEED`, less one when it ticked at or after the giver — so a chain of places moves one
/// item per eight and not two. `None`: the receiver's own clock keeps it.
pub fn receiver_rate(receiver_was_empty: bool, receiver_left: i32, receiver_ticked: i64, giver_ticked: i64) -> Option<i32> {
    (receiver_was_empty && receiver_left <= MOVE_ITEM_SPEED)
        .then(|| MOVE_ITEM_SPEED - (receiver_ticked >= giver_ticked) as i32)
}

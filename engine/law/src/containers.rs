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
//! What a place does while nobody is looking is the second face of the same sentence, and the block
//! entities of the `blocks_entity` census are that face: **a place is its seats, the side that ticks
//! it, the stream it draws from, and the clock it runs.** [`Body`] is the row, and the six below are
//! its rows; the lid's animation and its box are `block_hooks`' (`ShulkerBoxEntityState`,
//! `shulker_shape`, `shulker_sweep`), and this file carries the count that starts them.
//!
//! Sources, `javap -p -c` of `D:/path-tracing-lab/server/versions/26.2/server-26.2.jar`:
//! `HopperBlockEntity` (`pushItemsTick` @0-46, `tryMoveItems` @0-90, `ejectItems` @0-132,
//! `suckInItems` @0-193, `tryTakeInItemFromSlot` @0-92, `tryMoveInItem` @0-197, `canMergeItems`
//! @0-25, `isOnCooldown` @0-14, `isOnCustomCooldown` @0-15, `inventoryFull` @0-52, `MOVE_ITEM_SPEED`
//! = `8`, `HOPPER_CONTAINER_SIZE` = `5`), `DispenserBlockEntity` (`CONTAINER_SIZE` = `9`,
//! `getRandomSlot` @0-66), `DropperBlock.dispenseFrom` @0-193, `ChestBlockEntity.getContainerSize`
//! @0-2 (`27`), `BarrelBlockEntity.<init>` @9-18 (`27`), `Container.canPlaceItem` / `canTakeItem`
//! (both `true` by default). The bodies of these five places: `BrewingStandBlockEntity` (`serverTick`
//! @0-305, `isBrewable` @0-75, `doBrew` @0-127, `getPotionBits` @0-39, `getSlotsForFace` @0-25,
//! `static {}` @0-63), `BrewingStandBlock.getTicker` @0-23, `ShulkerBoxBlockEntity` (`startOpen`
//! @0-131, `stopOpen` @0-118, `triggerEvent` @0-41), `ShulkerBoxBlock.getTicker` @0-13,
//! `JukeboxBlockEntity` (`setTheItem` @0-81, `notifyItemChangedInJukebox` @0-77,
//! `getComparatorOutput` @0-36, `getMaxStackSize` @0-1), `JukeboxBlock` (`getTicker` @0-30,
//! `ownSignal` @0-39), `JukeboxSongPlayer` (`tick` @0-79, `shouldEmitJukeboxPlayingEvent` @0-18,
//! `spawnMusicParticles` @0-70, `stop` @0-58), `JukeboxSong.hasFinished` @0-18,
//! `SignBlockEntity` (`tick` @0-19, `playerIsTooFarAwayToEdit` @0-32, `clearInvalidPlayerWhoMayEdit`
//! @0-13, `getTextLineHeight` @0-2, `getMaxTextLineWidth` @0-2), `SignBlock.getTicker` @0-12,
//! `Player.isWithinBlockInteractionRange` @0-37, `EnchantingTableBlockEntity.bookAnimationTick`
//! @0-457 and its `static {}` @8-11, `EnchantingTableBlock.getTicker` @0-23.
//!
//! Below those bodies sit the gates: **a place is a face divided into seats, a stack that admits one
//! more, and a signal that says which seat moved.** A shelf's seat is where the ray crossed its face;
//! a pot's is its one seat and the whole stack of it; a sign's is an editor; a copper chest's is the
//! weather it agreed to on the tick it joined a neighbour; a sponge's is every cell of water within
//! six steps. What each of them adds is a gate on that seat — a wax, a note, a record, a warning —
//! and the rows are those gates:
//! `SelectableSlotContainer` (`getHitSlot` @0-25, `getRelativeHitCoordinatesForBlockFace` @20-209,
//! `getSection` @0-24), `SideChainPartBlock.canConnect` @0-24, `ShelfBlock` (`swapHotbar` @0-193,
//! `getAnalogOutputSignal` @0-122), `ChiseledBookShelfBlock.getAnalogOutputSignal` @0-40,
//! `DecoratedPotBlock` (`useItemOn` @0-274, `playerWillDestroy` @0-69, `onProjectileHit` @0-75),
//! `BannerBlock.canSurvive` @0-13, `SignBlock.useWithoutItem` @0-174,
//! `CopperChestBlock` (`getLeastOxidizedChestOfConnectedBlocks` @0-168, `updateShape` @0-75),
//! `CopperGolemStatueBlock$Pose.getNextPose` @0-17, `NoteBlock` (`playNote` @0-50, `useItemOn` @0-40),
//! `JukeboxBlockEntity.popOutTheItem` @0-119, `SpongeBlock.removeWaterBreadthFirstSearch` @0-29 and
//! its visitor, `WetSpongeBlock.onPlace` @0-72, `SculkCatalystBlock.tick` @0-37, `SculkSensorBlock`
//! (`tick` @0-91, `activate` @0-144, `deactivate` @0-50, `getActiveTicks` @0-2,
//! `getAnalogOutputSignal` @0-43, `getDirectSignal` @0-18), `SculkShriekerBlockEntity` (`tryShriek`
//! @0-56, `tryRespond` @0-42, `playWardenReplySound` @0-101). Two mouths of the same family stay
//! where they were folded: TNT's is `tnt::respond`, and the note block's instrument and pitch are
//! `redstone::note`.

use crate::basis::clock::COOLDOWN;
use crate::block_hooks::ShulkerAnimationStatus;
use crate::items::{add_resource, SlotStack, Stock};
use crate::neighbor::Direction;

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
pub struct Place { pub slots: usize, pub pivot: Pivot, pub rate: Option<i32>, pub to_world: bool }

/// `ChestBlockEntity.getContainerSize` @0-2: `27`.
pub const CHEST: Place = Place { slots: 27, pivot: Pivot::First, rate: None, to_world: false };
/// `BarrelBlockEntity.<init>` @9-18: `27`, the chest's row a block name apart.
pub const BARREL: Place = CHEST;
/// `HopperBlockEntity.HOPPER_CONTAINER_SIZE`: `5`, and `pushItemsTick` drives it every `8`.
pub const HOPPER: Place = Place { slots: 5, pivot: Pivot::First, rate: Some(MOVE_ITEM_SPEED), to_world: false };
/// The five seats a hopper exposes when it is not read through a face — it is not a
/// `WorldlyContainer`, so `getSlots` falls back to `createFlatSlots(5)`.
pub const HOPPER_SLOTS: [usize; 5] = [0, 1, 2, 3, 4];
/// `DispenserBlockEntity.CONTAINER_SIZE`: `9`; a dropper is released by its redstone edge
/// (`redstone::dispenser_neighbor_changed`) and hands to the world when no container faces it.
pub const DROPPER: Place = Place { slots: 9, pivot: Pivot::Uniform, rate: None, to_world: true };
/// The same nine seats; a dispenser's world fallback is the item's own `DispenseItemBehavior`.
pub const DISPENSER: Place = DROPPER;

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
            if (to[seat].stock.empty() || merges) && admits(seat, &one) { add_resource(&mut to[seat], &mut one, false); }
        }
        if one.stock.empty() { from[at].stock.amount -= 1; return Some(at); }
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

// ---------------------------------------------------------------------------------------------------
// The place's own body: the side that ticks it, the clock it runs, and who has it open.
// ---------------------------------------------------------------------------------------------------

/// The side that runs a place's ticker. `BaseEntityBlock.getTicker` is asked once per block, so the
/// side belongs to the block, not to the tick; a menu's `useWithoutItem` asks the same three values,
/// which is why `decoration`'s `MenuSide` is this type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side { Client, Server, Both }

impl Side {
    /// Whether a row of this side runs on the side asking (`is_client`): a client row only there, a
    /// server row only on the server, a row of both sides everywhere.
    pub const fn runs(self, is_client: bool) -> bool {
        match self { Side::Client => is_client, Side::Server => !is_client, Side::Both => true }
    }
}

/// Where a place's draws come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    /// It draws nothing.
    None,
    /// `level.getRandom()`: the stream every other law draws from, so a draw here moves them all.
    Level,
    /// `RandomSource.create()`: a stream of the place's own, so the level's is untouched.
    Own,
}

/// One place's body as one row: its seats, the side that ticks it, and its stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Body { pub seats: usize, pub side: Side, pub stream: Stream }

/// `BrewingStandBlock.getTicker@0-23`: the client is handed no ticker at all, the server one that
/// runs `serverTick` every tick. Five seats, and the ticker itself draws nothing: the stand's smoke
/// is `BrewingStandBlock.animateTick`'s three `nextFloat`, on the client's own level.
pub const BREWING_STAND: Body = Body { seats: 5, side: Side::Server, stream: Stream::None };
/// `ShulkerBoxBlockEntity.CONTAINER_SIZE` = `27`, and `ShulkerBoxBlock.getTicker@0-13` ticks both
/// sides: the lid is a shape, so the client animates it too. The two sounds are the level's —
/// `startOpen@109-128` and `stopOpen@96-115` each take one `nextFloat` for the pitch.
pub const SHULKER_BOX: Body = Body { seats: 27, side: Side::Both, stream: Stream::Level };
/// `JukeboxBlockEntity.getMaxStackSize@0-1` = `1`, and `JukeboxBlock.getTicker@0-30` installs a
/// ticker only while `HAS_RECORD` — but on both sides. The note's pitch is the level's one
/// `nextInt(4)` (`JukeboxSongPlayer.spawnMusicParticles@26-41`), drawn by the server alone.
pub const JUKEBOX: Body = Body { seats: 1, side: Side::Both, stream: Stream::Level };
/// A sign has no seats and draws nothing, but it does tick: `SignBlock.getTicker@0-12` installs
/// `SignBlockEntity.tick@0-19` on both sides, and that tick only drops an editor who has walked off.
pub const SIGN: Body = Body { seats: 0, side: Side::Both, stream: Stream::None };
/// `CeilingHangingSignBlock.getTicker` and `WallHangingSignBlock.getTicker`: the same tick, the same
/// nothing to draw; `HangingSignBlockEntity` narrows the text and nothing else.
pub const HANGING_SIGN: Body = SIGN;
/// `EnchantingTableBlock.getTicker@0-23`: the client alone, and its book draws from `RANDOM`, the
/// `RandomSource.create()` of `EnchantingTableBlockEntity.<clinit>@8-11`.
pub const ENCHANTING_TABLE: Body = Body { seats: 0, side: Side::Client, stream: Stream::Own };

// ---------------------------------------------------------------------------------------------------
// The brewing stand: a face's seats, and four hundred ticks on twenty charges.
// ---------------------------------------------------------------------------------------------------

/// The face a neighbour reads a place's seats through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face { Up, Down, Side }

/// The stand's slots: the bottles `0..=2`, the ingredient `INGREDIENT_SLOT` and the fuel
/// `FUEL_SLOT`, in the jar's own field order.
pub const INGREDIENT_SLOT: usize = 3;
pub const FUEL_SLOT: usize = 4;

/// `BrewingStandBlockEntity.getSlotsForFace@0-25`: `{3}` from above, `{0,1,2,3}` from below and
/// `{0,1,2,4}` from a side — an ingredient only from above, a bottle out below, fuel only from a side.
pub const fn through(face: Face) -> &'static [usize] {
    match face { Face::Up => &[INGREDIENT_SLOT], Face::Down => &[0, 1, 2, INGREDIENT_SLOT], Face::Side => &[0, 1, 2, FUEL_SLOT] }
}

/// `BrewingStandBlockEntity.FUEL_USES` = `20`: one fuel item is twenty ticks of the stand.
pub const FUEL_USES: i32 = 20;
/// `BrewingStandBlockEntity.serverTick@193-197`: a brew is `400` ticks.
pub const BREW_TICKS: i32 = 400;

/// The stand's clock: the ticks left in the running brew, the charges left in the fuel, and the item
/// the running brew belongs to (`ingredient` is the jar's `Item`, kept to notice a swapped slot).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Brew { pub time: i32, pub fuel: i32, pub ingredient: Option<u32> }

impl Brew {
    /// `serverTick@13-212`, one tick. A fuel item tops the charges up to twenty (@13-46); a running
    /// brew counts down (@94-101), brews on the tick it reaches zero when the slots still brew
    /// (@118-137), and is otherwise cancelled — by a mix that no longer exists or by an ingredient
    /// slot that no longer holds the item the brew started with (@140-159). With no brew running, a
    /// brewing mix and a charge start one (@171-212). The fuel a cancelled brew spent is not given
    /// back. `true` when this tick brewed (`doBrew` @0-127).
    pub fn tick(&mut self, fuel_item: bool, brewable: bool, slot: Option<u32>) -> bool {
        if self.fuel <= 0 && fuel_item { self.fuel = FUEL_USES; }
        if self.time > 0 {
            self.time -= 1;
            if self.time == 0 && brewable { return true; }
            if !brewable || slot != self.ingredient { self.time = 0; }
            return false;
        }
        if brewable && self.fuel > 0 { (self.fuel, self.time, self.ingredient) = (self.fuel - 1, BREW_TICKS, slot); }
        false
    }
}

/// `getPotionBits@0-39` and `serverTick@215-304`: one `HAS_BOTTLE` bit per bottle, written into the
/// block state (`setBlock(..., 2)`) only on the tick the three bits change — the tick that also
/// stops dead when the state is no longer a `BrewingStandBlock` (@239-253). `true` when it wrote.
pub fn bottles_changed(last: &mut [bool; 3], seats: &[SlotStack]) -> bool {
    let mut bits = [false; 3];
    for (bit, seat) in bits.iter_mut().zip(seats) { *bit = !seat.stock.empty(); }
    if *last == bits { return false; }
    *last = bits;
    true
}

/// [`bottles_changed`] with the field's own null: `lastPotionCount` is a `boolean[]` that
/// `BrewingStandBlockEntity.<init>` never sets, and `Arrays.equals(bits, null)` (`serverTick@221-230`)
/// is false — so the first tick of a body writes the bits whatever the cell already says, and every
/// later tick compares. The bits are kept `Some` from the first tick on.
pub fn potion_bits_written(last: &mut Option<[bool; 3]>, seats: &[SlotStack]) -> bool {
    let first = last.is_none();
    let wrote = bottles_changed(last.get_or_insert([false; 3]), seats);
    first || wrote
}

// ---------------------------------------------------------------------------------------------------
// The hopper's hand: one item per fire into the face it looks at, and a whole stack sucked in.
// ---------------------------------------------------------------------------------------------------

/// A seat's item identity: `SlotStack.item` equality stands for `isSameItemSameComponents`, so the
/// key is any stable hash of the registry name — FNV-1a over the bytes, const so the gates below
/// can name their items as constants.
pub const fn item_key(name: &str) -> u32 {
    let bytes = name.as_bytes();
    let mut h = 0x811c9dc5u32;
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u32;
        h = h.wrapping_mul(0x01000193);
        i += 1;
    }
    h
}

/// The bottle family `BrewingStandBlockEntity.canPlaceItem@45-101` names, and the fuel tag's only
/// member (`data/minecraft/tags/item/brewing_fuel.json`).
pub const KEY_GLASS_BOTTLE: u32 = item_key("minecraft:glass_bottle");
pub const KEY_POTION: u32 = item_key("minecraft:potion");
pub const KEY_SPLASH_POTION: u32 = item_key("minecraft:splash_potion");
pub const KEY_LINGERING_POTION: u32 = item_key("minecraft:lingering_potion");
pub const KEY_BLAZE_POWDER: u32 = item_key("minecraft:blaze_powder");

/// One stack of a named item, as a seat holds it: the key, the count band `0..=max_stack_size`
/// ([`crate::items_law::row`]'s field; a name the registry has no row for takes the absent-component
/// default `1`), and no wear.
pub fn stack_of(name: &str, count: i32) -> SlotStack {
    let hi = crate::items_law::row(name).map_or(1, |row| row.max_stack_size);
    SlotStack { item: item_key(name), stock: Stock::new(count, 0, hi), damage: Stock::default() }
}

/// `BrewingStandBlockEntity.canPlaceItem` @0-101 (and `canPlaceItemThroughFace@503-509`, which is
/// the same answer): the ingredient slot asks `PotionBrewing.isIngredient` — a table this world
/// holds none of, so it answers false; the fuel slot asks the `BREWING_FUEL` tag; the three bottle
/// slots take the bottle family, and only into an empty seat.
pub const fn stand_admits(slot: usize, key: u32, seat_empty: bool) -> bool {
    if slot == INGREDIENT_SLOT {
        false
    } else if slot == FUEL_SLOT {
        key == KEY_BLAZE_POWDER
    } else {
        seat_empty
            && (key == KEY_GLASS_BOTTLE || key == KEY_POTION || key == KEY_SPLASH_POTION || key == KEY_LINGERING_POTION)
    }
}

/// `BrewingStandBlockEntity.canTakeItemThroughFace@511-521`: the ingredient slot gives back only a
/// glass bottle; every other slot gives whatever it holds.
pub const fn stand_take(slot: usize, key: u32) -> bool {
    slot != INGREDIENT_SLOT || key == KEY_GLASS_BOTTLE
}

/// `HopperBlockEntity.inventoryFull@0-52`: every seat non-empty **and** exactly at its top — an
/// empty seat, or one over its top, reads as not full.
pub fn inventory_full(seats: &[SlotStack]) -> bool {
    seats.iter().all(|s| !s.stock.empty() && s.stock.amount == s.stock.hi)
}

/// `HopperBlockEntity.addItem` @588-645 over the receiver's slots, each move `tryMoveInItem`
/// @699-195: an empty seat takes the whole incoming stack (`setItem`, unclamped), a seat holding
/// the same item merges `min(incoming, incoming.hi - seat)` — the incoming stack's own top, not the
/// seat's — and anything else is refused by `admits` (the receiver's `canPlaceItem` and face gate).
/// Returns whether anything moved; the receiver-cooldown rule (`@119-188`) is the caller's, who
/// holds the receiver's clock.
pub fn pour(
    to: &mut [SlotStack],
    slots: &[usize],
    incoming: &mut SlotStack,
    mut admits: impl FnMut(usize, &SlotStack) -> bool,
) -> bool {
    let mut moved = false;
    for &slot in slots {
        if incoming.stock.empty() {
            break;
        }
        if !admits(slot, &to[slot]) {
            continue;
        }
        let seat = &mut to[slot];
        if seat.stock.empty() {
            *seat = *incoming;
            incoming.stock.amount = 0;
            moved = true;
        } else if seat.item == incoming.item {
            // `@66-112`: `space = incoming.hi - seat.amount`, `amount = min(incoming.amount, space)`
            // — negative when the seat sits over its top, and the jar's shrink/grow carry the sign.
            let amount = incoming.stock.amount.min(incoming.stock.hi - seat.stock.amount);
            incoming.stock.amount -= amount;
            seat.stock.amount += amount;
            moved |= amount > 0;
        }
    }
    moved
}

// ---------------------------------------------------------------------------------------------------
// The shulker box: who has it open, and the two sounds that costs.
// ---------------------------------------------------------------------------------------------------

/// `ShulkerBoxBlockEntity.EVENT_SET_OPEN_COUNT` = `1`: the block event that carries a box's count.
pub const EVENT_SET_OPEN_COUNT: i32 = 1;

/// Who has a box open, as the count its block event carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Viewer { pub count: i32 }

/// One view change: the count to send with `blockEvent(..., EVENT_SET_OPEN_COUNT, count)`, and
/// whether the level's random is asked once for the sound's pitch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View { pub count: i32, pub sound: bool }

impl Viewer {
    /// `startOpen@0-131` and `stopOpen@0-118`: the count moves by one and the event carries it. The
    /// sound — with `CONTAINER_OPEN` / `CONTAINER_CLOSE` — belongs to the first viewer alone (@64-128)
    /// and to the count reaching zero and below (@52-115), so a close on a box nobody has open draws
    /// one too. A count below zero is lifted to zero before a viewer starts.
    pub fn shift(&mut self, open: bool) -> View {
        if open && self.count < 0 { self.count = 0; }
        self.count += if open { 1 } else { -1 };
        View { count: self.count, sound: if open { self.count == 1 } else { self.count <= 0 } }
    }

    pub fn start(&mut self) -> View { self.shift(true) }

    pub fn stop(&mut self) -> View { self.shift(false) }
}

/// `triggerEvent@0-41`: `(EVENT_SET_OPEN_COUNT, count)` writes the count, and `0` closes the lid
/// while `1` opens it; any other count leaves the animation where it is, and any other event id is
/// not this entity's.
pub fn lid_status(event: i32, count: i32) -> Option<ShulkerAnimationStatus> {
    if event != EVENT_SET_OPEN_COUNT { return None; }
    match count {
        0 => Some(ShulkerAnimationStatus::Closing),
        1 => Some(ShulkerAnimationStatus::Opening),
        _ => None,
    }
}

/// `startOpen@121-127`, `stopOpen@108-115`: both sounds are played at volume `0.5` and their pitch
/// is `level.getRandom().nextFloat() * 0.1F + 0.9F`, in f32 as the jar multiplies and adds it.
pub fn lid_pitch(roll: f32) -> f32 { roll * 0.1 + 0.9 }

// ---------------------------------------------------------------------------------------------------
// The jukebox: one song on one seat, a note every twentieth tick, and two signals.
// ---------------------------------------------------------------------------------------------------

/// `JukeboxSongPlayer.PLAY_EVENT_INTERVAL_TICKS` = `20`: a playing song is announced, and the
/// server draws the note's one `nextInt(4)`, every twentieth tick.
pub const PLAY_EVENT_INTERVAL_TICKS: i64 = 20;
/// `JukeboxSong.hasFinished@0-18`: `ticks >= length + 20` — a song keeps its last twenty ticks.
pub const SONG_GRACE_TICKS: i64 = 20;

/// What one tick of a loaded song did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beat {
    /// Nothing was announced, and the clock rose.
    Idle,
    /// A twentieth tick: `JUKEBOX_PLAY`, and the server's one `nextInt(4)`.
    Announce,
    /// The song had finished: `stop` cleared it and the clock with it.
    Stop,
}

/// `JukeboxSongPlayer.tick@0-79`: no song, no tick (the block installs no ticker without a record);
/// a finished song stops and clears its clock (@8-36); a twentieth tick is announced (@37-68); the
/// clock rises last (@69-78).
pub fn song_tick(ticks: &mut i64, length: i64) -> Beat {
    if *ticks >= length + SONG_GRACE_TICKS { *ticks = 0; return Beat::Stop; }
    let announce = *ticks % PLAY_EVENT_INTERVAL_TICKS == 0;
    *ticks += 1;
    if announce { Beat::Announce } else { Beat::Idle }
}

/// What a seat's stack does to a jukebox: the block state's record bit, and whether a song plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record { pub has: bool, pub plays: bool }

/// `setTheItem@0-81`: the seat decides `HAS_RECORD` — any stack, record or not (@15-31) — and a song
/// plays only when the seat holds one that is playable (@34-63); anything else stops the song.
pub fn set_item(empty: bool, playable: bool) -> Record {
    let has = !empty;
    Record { has, plays: has && playable }
}

/// `JukeboxBlock.ownSignal@0-39`: fifteen while a song is loaded, nothing otherwise. A record still
/// in the seat whose song has stopped is not a signal.
pub fn own_signal(playing: bool) -> i32 { if playing { 15 } else { 0 } }

/// `JukeboxBlockEntity.getComparatorOutput@0-36`: the song's own `comparatorOutput`, or nothing when
/// the seat holds no song at all.
pub fn song_signal(song: Option<i32>) -> i32 { song.unwrap_or(0) }

// ---------------------------------------------------------------------------------------------------
// The signs: no draw, and one tick that drops an editor who walked off.
// ---------------------------------------------------------------------------------------------------

/// A sign's text metrics: the width a line wraps at, and the height a line takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Text { pub line_width: u16, pub line_height: u8 }

/// `SignBlockEntity.getMaxTextLineWidth@0-2` = `90` and `getTextLineHeight@0-2` = `10`.
pub const SIGN_TEXT: Text = Text { line_width: 90, line_height: 10 };
/// `HangingSignBlockEntity.MAX_TEXT_LINE_WIDTH` = `60`, `TEXT_LINE_HEIGHT` = `9`.
pub const HANGING_SIGN_TEXT: Text = Text { line_width: 60, line_height: 9 };

/// `SignBlockEntity.tick@0-19` → `clearInvalidPlayerWhoMayEdit@0-13` → `playerIsTooFarAwayToEdit`
/// @0-32 → `Player.isWithinBlockInteractionRange@0-37`: the editor a sign admits is dropped once
/// that player's eye is `reach + 4.0` from the sign's box, squared — the number in the jar is the
/// four added to the player's own `block_interaction_range` (`4.5` by default), never the four. A
/// player who is not in the level at all has left the sign too.
pub fn editor_dropped(reach: f64, eye_distance_sqr: Option<f64>) -> bool {
    eye_distance_sqr.map_or(true, |distance| distance >= (reach + 4.0) * (reach + 4.0))
}

// ---------------------------------------------------------------------------------------------------
// The enchanting table: a book whose draws are its own, so the level's stream never sees them.
// ---------------------------------------------------------------------------------------------------

/// `bookAnimationTick@8-51`: the nearest player within three of the table's centre.
pub const ENCHANT_RANGE: f64 = 3.0;
/// `bookAnimationTick@104-112`: a book with a reader opens a tenth a tick.
pub const BOOK_OPEN_STEP: f32 = 0.1;
/// `bookAnimationTick@115-135`: a page turns while the book is **less** than half open, and once in
/// forty once it is at least half open.
pub const BOOK_FLIP_GATE: i32 = 40;
/// `bookAnimationTick@149-162`: a turn is `nextInt(4) - nextInt(4)`, drawn until it moves.
pub const BOOK_FLIP_STEP: i32 = 4;

/// `bookAnimationTick@104-183` and `@365-375`: one client tick of the book, returning how far its
/// page turned. With a reader it opens a tenth and turns a page under the gate above, re-drawing
/// until the turn is not zero; with nobody there it closes a tenth and draws nothing at all. Every
/// draw is the table's own stream (`Stream::Own`), so no draw here reaches `level.getRandom()`. What
/// is absent is the reader's bearing and the spring that renders the turn (`@208-362`, `@388-454`);
/// the jar adds the turn to an `f32` `flipT` and repeats while that sum has not moved, which is the
/// `turned != 0` here for every magnitude a table reaches.
pub fn book_tick(open: &mut f32, near: bool, mut draw: impl FnMut(i32) -> i32) -> i32 {
    *open += if near { BOOK_OPEN_STEP } else { -BOOK_OPEN_STEP };
    let mut turned = 0;
    if near && (*open < 0.5 || draw(BOOK_FLIP_GATE) == 0) {
        loop {
            turned = draw(BOOK_FLIP_STEP) - draw(BOOK_FLIP_STEP);
            if turned != 0 { break; }
        }
    }
    *open = crate::math::clamp_f32(*open, 0.0, 1.0);
    turned
}

// ---------------------------------------------------------------------------------------------------
// The selectable slot: a click's own coordinates choose the seat, not the face it hit.
// ---------------------------------------------------------------------------------------------------

/// The seats a place divides one face into: the two dimensions its `getRows` and `getColumns` give,
/// and the count those imply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid { pub rows: usize, pub columns: usize }

impl Grid {
    /// The seats a place has: `getRows * getColumns`, the container size both shelves report.
    pub const fn seats(self) -> usize { self.rows * self.columns }
}

/// `ShelfBlock.getRows@0-1` = `1`, `getColumns@0-1` = `3`: one row of three.
pub const SHELF_GRID: Grid = Grid { rows: 1, columns: 3 };
/// `ChiseledBookShelfBlock.getRows@0-1` = `2`, `getColumns@0-1` = `3`: two rows of three.
pub const BOOK_SHELF_GRID: Grid = Grid { rows: 2, columns: 3 };
/// `ShelfBlock.getMaxChainLength@0-1` = `3`: a run of shelves is at most three blocks long.
pub const SHELF_CHAIN: i32 = 3;

/// `SelectableSlotContainer.getSection@0-24`: `Mth.floor(f * 16.0f / (16.0f / count))`, clamped to
/// `0..=count - 1`. The step is a **float** division (`16.0f / (float)count`), so three sections are
/// `5.333…` sixteenths wide and a bookshelf's rows and columns split evenly; `16 / 3` in integer
/// arithmetic would have made the last column a single sixteenth.
pub fn section(fraction: f32, count: usize) -> usize {
    let step = 16.0f32 / count as f32;
    crate::math::floor_f32(fraction * 16.0f32 / step).clamp(0, count as i32 - 1) as usize
}

/// `getRelativeHitCoordinatesForBlockFace@20-209`: the face's own point — the hit's location less the
/// corner of the cell the ray entered, which is the block's own corner for the face it crossed —
/// turned into the `(u, v)` the player looking at that side reads: `u` rightwards, `v` upwards. The
/// two vertical faces divide nothing and answer `None` (`@206`).
pub fn relative_hit(face: Direction, local: [f64; 3]) -> Option<(f32, f32)> {
    let [x, y, z] = local;
    let u = match face {
        Direction::North => 1.0 - x, Direction::South => x, Direction::West => z, Direction::East => 1.0 - z,
        Direction::Up | Direction::Down => return None,
    };
    Some((u as f32, y as f32))
}

/// `getHitSlot@0-25` → `lambda$getHitSlot$0@0-43`: the seat is `column + row * columns`, the row read
/// from `1 - v` so the **top** row is row zero. `None` when the ray crossed a face other than the one
/// the shelf presents (`@1-13`) — a shelf clicked from behind, above or below.
pub fn hit_slot(grid: Grid, facing: Direction, face: Direction, local: [f64; 3]) -> Option<usize> {
    if face != facing { return None; }
    let (u, v) = relative_hit(face, local)?;
    Some(section(u, grid.columns) + section(1.0 - v, grid.rows) * grid.columns)
}

/// `SideChainPartBlock.canConnect@0-24`: a neighbour joins the run while its own side parts fit in
/// [`SHELF_CHAIN`] beside the run already there — `parts > 0 && parts + run <= max`.
pub const fn chain_fits(parts: i32, run: i32) -> bool { parts > 0 && parts + run <= SHELF_CHAIN }

/// `ShelfBlock.swapHotbar@80-102`: the hotbar seat a chain's seat draws from —
/// `9 - (chain - at) * seats + k`, the chain counted from its far end, so the last shelf's last seat
/// is hotbar `8`.
pub const fn hotbar_seat(chain: i32, at: i32, seats: i32, k: i32) -> i32 {
    9 - (chain - at) * seats + k
}

/// `ShelfBlock.swapHotbar@104-121`: the bound the index is read through, off-by-one intact — the jar
/// tests `index >= 0 && index <= inventory.getContainerSize()`, one **past** the last hotbar seat. A
/// chain of three shelves reaches `8` of the nine a hotbar has, so the counting error never bites.
pub const fn hotbar_reaches(index: i32, inventory: usize) -> bool { index >= 0 && index as usize <= inventory }

/// `ShelfBlock.getAnalogOutputSignal@0-122`: one bit per seat, seat zero the lowest, and the reader
/// must be behind the shelf — the comparator's own side is `FACING.getOpposite()` or the answer is
/// nothing at all (`@21-28`). Three seats therefore say `0..=7`, not a fill level.
pub fn shelf_signal(occupied: [bool; 3]) -> i32 {
    occupied.iter().enumerate().filter(|(_seat, filled)| **filled).map(|(seat, _filled)| 1 << seat).sum()
}

/// `ChiseledBookShelfBlock.getAnalogOutputSignal@0-40`: the seat last touched plus one, so a shelf
/// nobody has touched (`lastInteractedSlot` `-1`) says nothing, and the client always says nothing.
pub const fn book_shelf_signal(last_interacted: i32) -> i32 { last_interacted + 1 }

// ---------------------------------------------------------------------------------------------------
// The pot: one seat, one item kind, and the whole stack of it.
// ---------------------------------------------------------------------------------------------------

/// `DecoratedPotBlock.useItemOn@43-82`: the mouth refuses when the pot holds something and the click
/// brings nothing, another item, or the pot is already at that stack's top; anything else inserts
/// **one** of the held item.
pub const fn pot_admits(holds: bool, same_item: bool, held_empty: bool, count: i32, max: i32) -> bool {
    !holds || (!held_empty && same_item && count < max)
}

/// `DecoratedPotBlock.useItemOn@117-189`: the count the pot holds after the click and the pitch
/// factor that count makes — the pot's stack over its own max, divided in `f32` as the jar divides
/// it, and the sound at `0.7f + 0.5f * f`, `@181-190`.
pub fn pot_after_insert(count: i32, max: i32) -> (i32, f32) { (count + 1, (count + 1) as f32 / max as f32) }

/// `useItemOn@181-190`: `0.7f + 0.5f * f` — a pot that is filling up sounds higher.
pub fn pot_pitch(fraction: f32) -> f32 { 0.7 + 0.5 * fraction }

/// `DecoratedPotBlock.playerWillDestroy@2-55` and `onProjectileHit@7-71`: the pot **cracks** — its
/// `CRACKED` property is set and the pot is then destroyed — when the hand's tool carries
/// `BREAKS_DECORATED_POTS` and no enchantment prevents shattering, or when a projectile that may
/// interact and may break reaches it. `@33-61`: the write carries flags `260`.
pub const fn pot_cracks(main_hand_breaks: bool, prevents_shattering: bool, projectile_breaks: bool) -> bool {
    (main_hand_breaks && !prevents_shattering) || projectile_breaks
}

// ---------------------------------------------------------------------------------------------------
// The banner and the sign: a mouth that stands on a cell, and one that admits an editor.
// ---------------------------------------------------------------------------------------------------

/// `BannerBlock.canSurvive@0-13`: a banner stands on a solid cell, and `updateShape@2-24` answers air
/// the moment the cell below stops being solid. Its only property is `ROTATION`, which
/// `place::standing_rotation` owns — a banner carries no law of its own beyond where it may stand.
pub const fn banner_survives(solid_below: bool) -> bool { solid_below }

/// What a bare-hand click on a sign answers (`SignBlock.useWithoutItem@0-174`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignUse {
    /// It ran the sign's click commands (`@80-125`), which pre-empt the wax and the editor.
    Command,
    /// It is waxed: the sign answers and nothing opens (`@87-115`).
    Waxed,
    /// It opened the text editor for this player (`@130-170`).
    Edit,
    /// Somebody else is editing, the player may not build, or no line is writable: the click falls
    /// through to whatever the hand holds (`@171`).
    Pass,
}

/// `SignBlock.useWithoutItem@0-174`, in the jar's order: the commands first, then the wax, then the
/// editor — which needs a builder, no other editor, and at least one line that is empty or still
/// plain text (`hasEditableText` lambda `@0-29`: a line that is neither is not writable).
pub const fn sign_use(has_command: bool, waxed: bool, other_editor: bool, may_build: bool, writable_line: bool) -> SignUse {
    if has_command { return SignUse::Command; }
    if waxed { return SignUse::Waxed; }
    if !other_editor && may_build && writable_line { SignUse::Edit } else { SignUse::Pass }
}

// ---------------------------------------------------------------------------------------------------
// Copper: a chest that joins takes the neighbour's weather, and a statue's pose is a signal.
// ---------------------------------------------------------------------------------------------------

/// A copper block's own weather: `WeatheringCopper$WeatherState`'s ordinal — unaffected, exposed,
/// weathered, oxidised — and whether a honeycomb has been on it. Wax is not an oxidation level, it
/// hides one, so the two travel together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copper { pub oxidised: u8, pub waxed: bool }

/// `CopperChestBlock.getLeastOxidizedChestOfConnectedBlocks@0-168`: a copper chest placed against a
/// chest of another weather becomes the **least oxidised** of the two, carrying its own properties —
/// `FACING`, `TYPE`, `WATERLOGGED` (`@159-166`). Wax is no property, so a pair that disagrees on wax
/// is read unwaxed first (`@82-125`) and the result wears the winner's wax. A single chest, a
/// neighbour that is no copper chest, or a `SINGLE` one, keeps what it was placed as (`@167-168`).
pub fn least_oxidised(here: Copper, beside: Option<Copper>) -> Copper {
    let Some(beside) = beside else { return here; };
    let (here, beside) = if here.waxed == beside.waxed { (here, beside) } else { (Copper { waxed: false, ..here }, Copper { waxed: false, ..beside }) };
    if here.oxidised <= beside.oxidised { here } else { beside }
}

/// `CopperChestBlock.updateShape@62-72`: a chest that connects to a copper neighbour becomes **that
/// neighbour's block** with its own properties — so the pair agrees on the weather of the shape
/// update that ran last, and `shouldChangedStateKeepBlockEntity@0-7` keeps the seats across the
/// change while the new state is one of the copper chests.
pub const fn copper_connect(neighbour: Copper) -> Copper { neighbour }

/// `CopperGolemStatueBlock$Pose`, in the enum's order and with its codec's names.
pub const GOLEM_POSES: [&str; 4] = ["standing", "sitting", "running", "star"];

/// `Pose.getNextPose@0-17`: `BY_ID.apply(ordinal + 1)` over the four, and `ByIdMap`'s
/// `OutOfBoundsStrategy.ZERO` (`<clinit>@66-80`) hands the first pose back for the fourth's next.
pub const fn next_pose(pose: usize) -> usize { (pose + 1) % GOLEM_POSES.len() }

/// `CopperGolemStatueBlock.getAnalogOutputSignal@0-15`: `pose.ordinal() + 1`, so even a standing
/// statue says one and a comparator never reads a statue as nothing.
pub const fn pose_signal(pose: usize) -> i32 { pose as i32 + 1 }

// ---------------------------------------------------------------------------------------------------
// The note block's mouth — `redstone::note` owns the instrument, the pitch and the note.
// ---------------------------------------------------------------------------------------------------

/// `NoteBlock.playNote@0-28`: a voice that sounds from above is swallowed when the cell above is not
/// air; one that sounds from below never reads that cell.
pub const fn note_sounds(works_above: bool, above_air: bool) -> bool { works_above || above_air }

/// `NoteBlock.useItemOn@0-24`: a top instrument clicked on the `UP` face is that instrument's own use
/// — the head is what the player meant — and every other click belongs to the block.
pub const fn note_claims_use(top_instrument: bool, up: bool) -> bool { !top_instrument || !up }

// ---------------------------------------------------------------------------------------------------
// The jukebox's mouth: the record it spits out, and where it lands.
// ---------------------------------------------------------------------------------------------------

/// `JukeboxBlockEntity.popOutTheItem@42-63`: `Vec3.atLowerCornerWithOffset(pos, 0.5, 1.01, 0.5)` then
/// `Vec3.offsetRandomXZ(random, 0.7f)` — two draws of the level's stream, each
/// `(nextFloat - 0.5f) * 0.7f` on its own axis and each widened to a double, so the record leaves the
/// lid at `y + 1.01` inside a `0.7`-wide square.
pub fn pop_out(pos: [i32; 3], roll_x: f32, roll_z: f32) -> [f64; 3] {
    let [x, y, z] = pos;
    [
        x as f64 + 0.5 + ((roll_x - 0.5) * 0.7f32) as f64,
        y as f64 + 1.01,
        z as f64 + 0.5 + ((roll_z - 0.5) * 0.7f32) as f64,
    ]
}

/// `JukeboxBlock.useWithoutItem@1-46` and `useItemOn@1-19`: a box holding a record pops it out on a
/// bare-hand click and refuses the item in hand; an empty one holds nothing to pop and takes an item.
pub const fn jukebox_ejects(has_record: bool) -> bool { has_record }

// ---------------------------------------------------------------------------------------------------
// The sponge: a flood six deep and sixty-five wide, answered four ways.
// ---------------------------------------------------------------------------------------------------

/// `SpongeBlock.MAX_DEPTH` = `6`: how many steps from the sponge the flood reaches.
pub const SPONGE_DEPTH: i32 = 6;
/// `SpongeBlock.MAX_COUNT` = `64`, and `@3` passes `65`: the queue the flood may fill, root included.
pub const SPONGE_QUEUE: usize = 65;

/// What one cell of the flood is, as the visitor answers it
/// (`lambda$removeWaterBreadthFirstSearch$1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Soak {
    /// Not water: the flood does not pass through it (`@25-39`).
    Dry,
    /// Water with a `BucketPickup` that gave a stack (`@46-81`) — a waterlogged slab, a cauldron.
    Bucket,
    /// A `LiquidBlock` (`@82-105`): set to air.
    Liquid,
    /// Kelp or seagrass (`@108-186`): broken, and its resources drop.
    Plant,
}

/// `SpongeBlock.removeWaterBreadthFirstSearch@0-29`: the cells the flood accepts, in the traversal's
/// order — the root first, then its neighbours in `Direction.values()` order, breadth first — or
/// `None` when it accepted nothing beyond the sponge's own cell: `@20-29` asks `count > 1`, and the
/// root always accepts (`@0-11`). A node at [`SPONGE_DEPTH`] expands nothing, and a neighbour joins
/// the queue only while fewer than [`SPONGE_QUEUE`] are already waiting there — the jar's own two
/// bounds, and the reason a sponge in the open sea takes a ball of water and not the ocean.
pub fn absorb(here: [i32; 3], mut at: impl FnMut([i32; 3]) -> Soak) -> Option<Vec<[i32; 3]>> {
    let mut queue = std::collections::VecDeque::from([(here, 0i32)]);
    let mut seen = std::collections::HashSet::from([here]);
    let mut taken = Vec::new();
    while let Some((cell, depth)) = queue.pop_front() {
        if cell != here {
            if at(cell) == Soak::Dry { continue; }
            taken.push(cell);
        }
        if depth >= SPONGE_DEPTH { continue; }
        let waiting = queue.len();
        for step in Direction::ALL {
            let [dx, dy, dz] = step.step();
            let next = [cell[0] + dx, cell[1] + dy, cell[2] + dz];
            if seen.insert(next) && waiting < SPONGE_QUEUE { queue.push_back((next, depth + 1)); }
        }
    }
    (!taken.is_empty()).then_some(taken)
}

/// `WetSpongeBlock.onPlace@0-72`: a wet sponge dries back where the level's `WATER_EVAPORATES`
/// attribute is true (`@0-17`), and the sound's pitch is `(1.0f + nextFloat * 0.2f) * 0.7f`
/// (`@57-68`) — one draw on the level's stream. The drain is not a chance and not a clock.
pub fn dry_pitch(roll: f32) -> f32 { (1.0 + roll * 0.2) * 0.7 }

// ---------------------------------------------------------------------------------------------------
// The sculk three: a pulse cleared, a phase with a clock, and a warning that may summon.
// ---------------------------------------------------------------------------------------------------

/// `SculkCatalystBlock.tick@1-33`: a cell whose `PULSE` (the `bloom` property) is up writes it down on
/// the tick it is scheduled. The spread is `population`'s, not this file's.
pub const fn catalyst_pulse_clears(pulse: bool) -> bool { pulse }

/// `SculkSensorPhase`, in the enum's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensorPhase { Inactive, Active, Cooldown }

/// `SculkSensorBlock.getActiveTicks@0-2` = `30`: how long a heard vibration sounds for.
pub const SENSOR_ACTIVE_TICKS: i32 = 30;
/// `SculkSensorBlock.deactivate@36-41`: the cooldown a silenced sensor sits on, ten ticks.
pub const SENSOR_COOLDOWN_TICKS: i32 = 10;

/// A sensor's state: the phase, the level it is holding, and the frequency it last heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sensor { pub phase: SensorPhase, pub power: i32, pub frequency: i32 }

/// What a sensor's scheduled tick did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensorTick {
    /// A sounding sensor fell silent: `COOLDOWN`, level `0`, ten ticks on (`@85-91`).
    Silenced,
    /// A cooling sensor went `INACTIVE` and clicked (`@20-83`).
    Cooled,
    /// Nothing was due here.
    Settled,
}

impl Sensor {
    /// `SculkSensorBlock.canActivate@0-15`: only an inactive sensor takes a vibration.
    pub const fn can_activate(&self) -> bool { matches!(self.phase, SensorPhase::Inactive) }

    /// `activate@0-144`: `ACTIVE` at the level the vibration carries, the frequency kept, thirty
    /// ticks scheduled (`@39-46`) and the top and the cell below notified (`@47-53`).
    pub fn activate(&mut self, power: i32, frequency: i32) {
        (self.phase, self.power, self.frequency) = (SensorPhase::Active, power, frequency);
    }

    /// `deactivate@3-47`: `COOLDOWN`, level `0`, ten ticks scheduled, the neighbours notified.
    pub fn deactivate(&mut self) { (self.phase, self.power) = (SensorPhase::Cooldown, 0); }

    /// `tick@1-91`, on the tick the phase was due: a sounding sensor is silenced (`@85-91`), a
    /// cooling one goes `INACTIVE` and clicks (`@20-83`).
    pub fn tick(&mut self) -> SensorTick {
        match self.phase {
            SensorPhase::Active => { self.deactivate(); SensorTick::Silenced }
            SensorPhase::Cooldown => { self.phase = SensorPhase::Inactive; SensorTick::Cooled }
            SensorPhase::Inactive => SensorTick::Settled,
        }
    }

    /// `getAnalogOutputSignal@0-43`: the frequency it last heard, while it is sounding, and nothing
    /// once the phase has moved — so a comparator reads a sensor's frequency only inside its thirty.
    pub const fn signal(&self) -> i32 { if matches!(self.phase, SensorPhase::Active) { self.frequency } else { 0 } }

    /// `ownSignal@0-13` = `POWER`, and `getDirectSignal@0-18`: the level reaches a comparator through
    /// the top face alone, and every other side reads nothing of it.
    pub const fn direct_signal(&self, up: bool) -> i32 { if up { self.power } else { 0 } }
}

/// `SculkSensorBlock.tick@41-83` and `activate@75-142`: both click at `nextFloat * 0.2f + 0.8f`, one
/// draw on the level's stream, and only while the cell is not waterlogged.
pub fn sensor_click_pitch(roll: f32) -> f32 { roll * 0.2 + 0.8 }

/// `SculkShriekerBlockEntity.WARDEN_SPAWN_ATTEMPTS` = `20`.
pub const WARDEN_SPAWN_ATTEMPTS: i32 = 20;
/// `WARDEN_SPAWN_RANGE_XZ` = `5` and `WARDEN_SPAWN_RANGE_Y` = `6`.
pub const WARDEN_SPAWN_RANGE_XZ: i32 = 5;
pub const WARDEN_SPAWN_RANGE_Y: i32 = 6;
/// `trySummonWarden@1-9`: a warning already at `4` summons nothing.
pub const WARNING_MAX: i32 = 4;
/// `playWardenReplySound@26-73`: each axis offset by `randomBetweenInclusive(-10, 10)`.
pub const WARDEN_REPLY_SPREAD: i32 = 10;

/// `SculkShriekerBlockEntity.canRespond@1-52`: a shrieker answers only while its state allows a
/// summon, the difficulty is not peaceful, and the `doWardenSpawning` game rule is on.
pub const fn can_respond(can_summon: bool, peaceful: bool, do_warden_spawning: bool) -> bool {
    can_summon && !peaceful && do_warden_spawning
}

/// What a player standing on a shrieker got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shriek {
    /// `tryShriek@1-4`: there was no player to scream at.
    Silent,
    /// The warning rose and `tryToWarn` took it, so nothing screamed (`@28-49`).
    Warned,
    /// `shriek@18-63`: `SHRIEKING` up, ninety ticks scheduled, the sound and the game event.
    Shrieking,
}

/// A shrieker's own state: the warning level its tracker is raising, and whether the state still says
/// `CAN_SUMMON`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shrieker { pub warning: i32, pub can_summon: bool }

impl Shrieker {
    /// `tryShriek@0-56`: with `CAN_SUMMON` up and a shrieker that can respond, the player is handed to
    /// `WardenSpawnTracker.tryWarn@2-17` first — `warned` is that tracker's answer, the level it
    /// raised to, or `None` when it refused — and the shrieker screams only when the warning was
    /// refused. Without `CAN_SUMMON`, or with a shrieker that cannot respond, it screams at once.
    pub fn try_shriek(&mut self, has_player: bool, can_respond: bool, warned: Option<i32>) -> Shriek {
        if !has_player { return Shriek::Silent; }
        if !self.can_summon || !can_respond { return Shriek::Shrieking; }
        let Some(level) = warned else { return Shriek::Shrieking; };
        self.warning = level;
        Shriek::Warned
    }

    /// `tryRespond@0-42`: a shrieker that may answer and whose warning is above zero either attempts a
    /// warden (`trySummonWarden@1-36`: only below [`WARNING_MAX`], twenty attempts in a `5` by `6` box
    /// atop a collider) or — when the warning is already at the top, or the attempt found no room —
    /// answers with a sound. Either way it lays darkness forty blocks around (`DARKNESS_RADIUS`).
    pub const fn try_respond(&self, can_respond: bool) -> Reply {
        if !can_respond || self.warning <= 0 { return Reply::Nothing; }
        if self.warning < WARNING_MAX { Reply::Attempt } else { Reply::Reply }
    }
}

/// What a shrieker's removal answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// The state may not summon, or the warning never rose.
    Nothing,
    /// It tried to summon a warden; whether the attempt found a spot is the world's to say.
    Attempt,
    /// It answered with the warning level's sound, three draws for where from.
    Reply,
}

/// `playWardenReplySound@26-73`: the cell the sound comes from — `(x, y, z)` each moved by
/// `randomBetweenInclusive(-10, 10)`, one `nextInt(21) - 10` per axis in that order on the level's
/// stream, at volume `5.0f` and pitch `1.0f`.
pub fn warden_reply(pos: [i32; 3], mut draw: impl FnMut(i32) -> i32) -> [i32; 3] {
    let mut axis = |base: i32| base + draw(2 * WARDEN_REPLY_SPREAD + 1) - WARDEN_REPLY_SPREAD;
    [axis(pos[0]), axis(pos[1]), axis(pos[2])]
}

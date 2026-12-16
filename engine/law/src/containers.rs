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
//! entities of the `blocks_entity` census are that face: **a place is its seats, the side that
//! ticks it, the stream it draws from, and the clock it runs.** [`Body`] is the row; the brewing
//! stand's four hundred ticks on twenty charges of fuel, the shulker box's open count and the two
//! sounds it costs, the jukebox's song that stops twenty ticks past its own length, a sign's editor
//! dropped at reach plus four, and an enchanting table's book that draws only from a stream of its
//! own are rows of it. The lid's animation and its box are `block_hooks`' (`ShulkerBoxEntityState`,
//! `shulker_shape`, `shulker_sweep`); this file carries the count that starts them.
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

use crate::basis::clock::COOLDOWN;
use crate::block_hooks::ShulkerAnimationStatus;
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

// ---------------------------------------------------------------------------------------------------
// The place's own body: the side that ticks it, the clock it runs, and who has it open.
// ---------------------------------------------------------------------------------------------------

/// The side that runs a place's ticker. `BaseEntityBlock.getTicker` is asked once per block, so the
/// side belongs to the block, not to the tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Client,
    Server,
    Both,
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
pub struct Body {
    pub seats: usize,
    pub side: Side,
    pub stream: Stream,
}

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
pub const HANGING_SIGN: Body = Body { seats: 0, side: Side::Both, stream: Stream::None };
/// `EnchantingTableBlock.getTicker@0-23`: the client alone, and its book draws from `RANDOM`, the
/// `RandomSource.create()` of `EnchantingTableBlockEntity.<clinit>@8-11`.
pub const ENCHANTING_TABLE: Body = Body { seats: 0, side: Side::Client, stream: Stream::Own };

// ---------------------------------------------------------------------------------------------------
// The brewing stand: a face's seats, and four hundred ticks on twenty charges.
// ---------------------------------------------------------------------------------------------------

/// The face a neighbour reads a place's seats through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Up,
    Down,
    Side,
}

/// The stand's slots: the bottles `0..=2`, the ingredient `INGREDIENT_SLOT` and the fuel
/// `FUEL_SLOT`, in the jar's own field order.
pub const INGREDIENT_SLOT: usize = 3;
pub const FUEL_SLOT: usize = 4;

/// `BrewingStandBlockEntity.getSlotsForFace@0-25`: `{3}` from above, `{0,1,2,3}` from below and
/// `{0,1,2,4}` from a side — an ingredient only from above, a bottle out below, fuel only from a side.
pub const fn through(face: Face) -> &'static [usize] {
    match face {
        Face::Up => &[INGREDIENT_SLOT],
        Face::Down => &[0, 1, 2, INGREDIENT_SLOT],
        Face::Side => &[0, 1, 2, FUEL_SLOT],
    }
}

/// `BrewingStandBlockEntity.FUEL_USES` = `20`: one fuel item is twenty ticks of the stand.
pub const FUEL_USES: i32 = 20;
/// `BrewingStandBlockEntity.serverTick@193-197`: a brew is `400` ticks.
pub const BREW_TICKS: i32 = 400;

/// The stand's clock: the ticks left in the running brew, the charges left in the fuel, and the item
/// the running brew belongs to (`ingredient` is the jar's `Item`, kept to notice a swapped slot).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Brew {
    pub time: i32,
    pub fuel: i32,
    pub ingredient: Option<u32>,
}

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
        if brewable && self.fuel > 0 {
            self.fuel -= 1;
            self.time = BREW_TICKS;
            self.ingredient = slot;
        }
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

// ---------------------------------------------------------------------------------------------------
// The shulker box: who has it open, and the two sounds that costs.
// ---------------------------------------------------------------------------------------------------

/// `ShulkerBoxBlockEntity.EVENT_SET_OPEN_COUNT` = `1`: the block event that carries a box's count.
pub const EVENT_SET_OPEN_COUNT: i32 = 1;

/// Who has a box open, as the count its block event carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Viewer {
    pub count: i32,
}

/// One view change: the count to send with `blockEvent(..., EVENT_SET_OPEN_COUNT, count)`, and
/// whether the level's random is asked once for the sound's pitch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub count: i32,
    pub sound: bool,
}

impl Viewer {
    /// `startOpen@0-131`: a viewer who is not a spectator starts. A count below zero is lifted to
    /// zero first, then raised, and the event carries the new count; the sound — with
    /// `CONTAINER_OPEN` — belongs to the first viewer alone (@64-128).
    pub fn start(&mut self) -> View {
        if self.count < 0 { self.count = 0; }
        self.count += 1;
        View { count: self.count, sound: self.count == 1 }
    }

    /// `stopOpen@0-118`: the count falls and the event carries it; the sound is the count reaching
    /// zero and below (@52-115), so a close on a box nobody has open draws one too.
    pub fn stop(&mut self) -> View {
        self.count -= 1;
        View { count: self.count, sound: self.count <= 0 }
    }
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
    if *ticks >= length + SONG_GRACE_TICKS {
        *ticks = 0;
        return Beat::Stop;
    }
    let announce = *ticks % PLAY_EVENT_INTERVAL_TICKS == 0;
    *ticks += 1;
    if announce { Beat::Announce } else { Beat::Idle }
}

/// What a seat's stack does to a jukebox: the block state's record bit, and whether a song plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    pub has: bool,
    pub plays: bool,
}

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
pub struct Text {
    pub line_width: u16,
    pub line_height: u8,
}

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
    match eye_distance_sqr {
        None => true,
        Some(distance) => distance >= (reach + 4.0) * (reach + 4.0),
    }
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
    let mut turned = 0;
    if near {
        *open += BOOK_OPEN_STEP;
        if *open < 0.5 || draw(BOOK_FLIP_GATE) == 0 {
            loop {
                turned = draw(BOOK_FLIP_STEP) - draw(BOOK_FLIP_STEP);
                if turned != 0 { break; }
            }
        }
    } else {
        *open -= BOOK_OPEN_STEP;
    }
    *open = crate::math::clamp_f32(*open, 0.0, 1.0);
    turned
}

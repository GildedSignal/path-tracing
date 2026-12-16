//! An item is a row.
//!
//! The four questions a caller asks of an item — how many fit in a slot, whether it wears, what
//! it does to a cell when used, whether it can be eaten — are four fields of one value. Today
//! they are four lookups in four files: `items::SlotStack` carries a bare `u32` for identity,
//! `elytra::GliderSlotStack` is a second spelling of the same row, `world::UseEffects` is keyed
//! by name string, and `mining::ToolRule` holds a per-tool table with nothing tying it to an
//! item. This file is that row.
//!
//! **A use is the fifth question, and it is three answers.** `own_hold_ticks` is
//! `Item.getUseDuration` where the item states its own clock; a consumable's clock is its
//! `consume_ticks` (`Item.getUseDuration@0-45` reads that first), so `ItemRow::hold_ticks` is the
//! one read and no row spells a clock twice. `cooldown` is the ticks a use puts the item's own
//! group on, from the two places the jar computes one — `InstrumentItem.use@52-69` passes the
//! hold's own length, and `UseCooldown.ticks` is `(int)(seconds * 20.0f)`. `use_cost` is what one
//! use takes from the stack: a count, a wear, and the item a spent stack becomes —
//! `USE_REMAINDER.convertIntoRemainder` at the count band and `hurtAndConvertOnBreak`'s convert at
//! the wear band are that one field.
//!
//! **Count and wear are one thing, and it is `items::Stock`.** Both are an amount inside a band:
//! `ItemRow::count` and `ItemRow::wear` return the same type, `Stock::full` is `ItemStack.isFull`
//! for a slot and the durability read for a stack (`elytra::next_damage_will_break` is that same
//! band read one point early), and `items::band` steps it in `i32` and in `f32` alike. Nothing
//! here invents a second amount type.
//!
//! **The tool rule scan is one table with two columns.** `Tool.getMiningSpeed` and
//! `Tool.isCorrectForDrops` each take the FIRST row that matches and sets *their own* column, so
//! one row set answers both and a row may answer one while another row answers the other. The
//! scan itself is `mining::evaluate_tool_rules` and this file does not wrap it: a rule's
//! `matches` is block-tag membership, a tool item's `Tool` component is not in the law at all,
//! and a wrapper that ignored its own row would say the data lives here when it does not. The
//! property is witnessed in `tests/items_law_witness.rs` instead, over rows that split the two
//! columns.
//!
//! What the law does *not* hold, and this file therefore does not claim: any tool item's
//! `MAX_DAMAGE`, its rule table, or a caller for the scan — `evaluate_tool_rules` is reached
//! only by `mining.rs`'s own in-file test, and `MiningModifiers.tool_base_speed` is still a
//! plain field a caller sets. Nor the rules behind the two cell answers that are neither a block
//! nor a bucket: the wax set (`HoneycombItem.WAXABLES`, fifteen weathering collections; the block
//! table holds the sixty `waxed_*` ids they pair with), the frame's eye
//! (`EndPortalFrameBlock.HAS_EYE`), the brush's stroke gate (`BrushableBlockEntity`: ten strokes,
//! ten ticks apart, the count resetting after forty), the rod's reel (`FishingHook.retrieve` wears
//! the rod `0`–`5` by what it caught and the row's wear is `0`, the cast's), the bundle's contents,
//! the map's saved data, the leash's knot, the crystal's body (`crystal.rs` owns it), the eye's
//! flight (`projectiles.rs`), the knowledge book's recipe unlock, and the debug stick's game-master
//! edit — `DebugStickItem.handleInteraction` writes the clicked state's one property only for a
//! player of `canUseGameMasterBlocks`, which a survival use never is, so its cell answer is
//! `Nothing`. A row states the item's own answer and names the gap; it never claims a mechanism
//! the law does not have.

use crate::basis::cell::StateId;
use crate::items::{Consumable, Stock};

/// What using an item on a cell does to that cell. Five answers: two the law performs, one the
/// block table holds the twins of, one the frame holds, and the common one — the cell is
/// unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseOnCell {
    /// The item's own name is a registry block, so a use asks `place` for a state
    /// (`BlockItem.useOn`). Derived from the block table, never spelled a second time.
    Place,
    /// A bucket: `sim::use_bucket` moves the cell's fluid in or out — the empty bucket takes one,
    /// the full one places it — in the two fluids the law models (`BucketContent::Water`,
    /// `BucketContent::Lava`). A powder-snow bucket is a third content the law does not have, so
    /// its item is not a row here rather than a row that answers `Nothing`.
    Fluid,
    /// The cell's state becomes its waxed twin (`HoneycombItem.getWaxed`), paid for by one
    /// `shrink(1)` (`useOn@40-41`). The set is not a field of this row: the honeycomb's answer is
    /// the same state→state rule for every waxable block, and the pairing is the block table's.
    Wax,
    /// A `minecraft:end_portal_frame` without its eye gains one (`EndPortalFrameBlock.HAS_EYE`)
    /// for one `shrink(1)` (`EnderEyeItem.useOn@105-109`), and a full ring opens the portal.
    Eye,
    /// `Item.useOn` is not overridden: the cell is unchanged.
    Nothing,
}

/// The ticks a use puts the item's cooldown group on (`ItemCooldowns.addCooldown`), as the jar
/// states it: `none`, the use's own length, or a constant the item carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cooldown {
    /// The item adds no cooldown.
    None,
    /// The hold's own length: `addCooldown(stack, getUseDuration)`, which is the same
    /// `Mth.floor(useDuration * 20.0f)` `getUseDuration` returns (`InstrumentItem.use@52-69` and
    /// `lambda$getUseDuration$0@0-21`).
    UseTicks,
    /// `USE_COOLDOWN.ticks` = `(int)(seconds * 20.0f)`: a number the item's registration states.
    Ticks(i32),
}

/// What one use takes from the stack, in the two bands the row already has plus the item a spent
/// stack becomes.
///
/// Three rows' costs are conditional on what the use met, and they state the answer a survival use
/// gives: an empty bucket's fill is one of the three fluids' buckets, a glass bottle's fill is a
/// water potion or a dragon's breath, and a compass's lodestone click is `setInPlace` on a single
/// one and a `transmuteCopy` + `consume(1)` on a larger stack. A row never spells a number it
/// cannot state for all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UseCost {
    /// `ItemStack.consume(1, …)` / `shrink(1)`: **0 or 1** — every use the jar makes takes one.
    pub count: i32,
    /// `hurtAndBreak(n, …)`: the wear one use takes. One class, two numbers: a pig's carrot on a
    /// stick takes `7` and a strider's fungus `1` (`Items.lambda$static$53`/`$54`, the
    /// `consumeItemDamage` `FoodOnAStickItem.use@77-86` spends), which is why this is a field and
    /// not a constant of the class.
    pub wear: i32,
    /// The item a spent stack becomes. `USE_REMAINDER.convertIntoRemainder` (a potion's glass
    /// bottle, a placed bucket's empty one) and `hurtAndConvertOnBreak`'s convert (an arrow on a
    /// stick's fishing rod) are this one answer read at the row's two bands.
    pub becomes: Option<&'static str>,
}

/// One item: the four questions, and the use's three answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemRow {
    /// `ItemStack.getMaxStackSize()`: the top of the count band. 26.2 makes this a data
    /// component and an ABSENT component means 1, not 64 (`items::SlotStack` doc).
    pub max_stack_size: i32,
    /// `MAX_DAMAGE`: the top of the wear band, and `0` when the item carries no band at all —
    /// "whether it wears" is `max_damage > 0`, not a second flag.
    pub max_damage: i32,
    /// `Consumable` + `FOOD`: present for anything with a consume duration. `has_food` is what
    /// separates a food from a drink, and `items::can_consume` gates only on the food.
    pub consumable: Option<Consumable>,
    /// What a use does to the cell it lands on.
    pub use_on_cell: UseOnCell,
    /// `Item.getUseDuration` where the item states it, `0` where it states none. A consumable's
    /// clock is its `consume_ticks`, so this field is only the item's own statement and
    /// `hold_ticks` is the one read.
    pub own_hold_ticks: i32,
    /// The cooldown a use adds, and where its length comes from.
    pub cooldown: Cooldown,
    /// What one use takes from the stack.
    pub use_cost: UseCost,
}

impl ItemRow {
    /// The slot band: `0..=max_stack_size`, the `Stock` a `SlotStack` holds.
    pub const fn count(self, amount: i32) -> Stock {
        Stock::new(amount, 0, self.max_stack_size)
    }

    /// The wear band: `0..=max_damage`, the same `Stock` a `GliderSlotStack` holds. `hi == 0`
    /// means no band, so the stack never fills and never breaks.
    pub const fn wear(self, damage: i32) -> Stock {
        Stock::new(damage, 0, self.max_damage)
    }

    /// "Whether it wears": the band has room in it.
    pub const fn wears(self) -> bool {
        self.max_damage > 0
    }

    /// "Whether it can be eaten": a `Consumable` with `FOOD` behind it. A potion has a
    /// `Consumable` and is not edible, and `can_consume` says a drink is always allowed.
    pub const fn edible(self) -> bool {
        match self.consumable {
            Some(item) => item.has_food,
            None => false,
        }
    }

    /// "How many fit in a slot": `ItemStack.isStackable`, the same `hi > 1` that
    /// `items::SlotStack::accepts` reads before it will merge.
    pub const fn stackable(self) -> bool {
        self.max_stack_size > 1
    }

    /// `Item.getUseDuration`: the ticks a hold lasts, and `0` for an item that holds no use. The
    /// ender eye starts a use whose duration is literally `0` (`getUseDuration@0-1`); a consumable
    /// is its `consume_ticks`; anything else is what the item says itself.
    pub const fn hold_ticks(self) -> i32 {
        match self.consumable {
            Some(item) => item.consume_ticks,
            None => self.own_hold_ticks,
        }
    }

    /// The ticks the use puts the item's cooldown group on, `0` when it adds none.
    pub const fn cooldown_ticks(self) -> i32 {
        match self.cooldown {
            Cooldown::None => 0,
            Cooldown::UseTicks => self.hold_ticks(),
            Cooldown::Ticks(ticks) => ticks,
        }
    }
}

/// The sixteen `DyeItem` ids are one row: 26.2 registers the dye from a `ColorCollection`, and
/// there is no plain `minecraft:dye`, so the colour is the id's argument and not a field of the
/// law. Each colour is one `shrink(1)` on a sheep, a sign or a cauldron (`DyeItem.interactLivingEntity
/// @0-104`).
const DYE: ItemRow = ItemRow {
    max_stack_size: 64,
    max_damage: 0,
    consumable: None,
    use_on_cell: UseOnCell::Nothing,
    own_hold_ticks: 0,
    cooldown: Cooldown::None,
    use_cost: UseCost { count: 1, wear: 0, becomes: None },
};

/// The bundle: a hold of `getUseDuration@493-496` = `200`, and not one item taken from the stack —
/// `onUseTick@0-65` drops one of the bundle's *contents* (`TICKS_AFTER_FIRST_THROW 10`,
/// `TICKS_BETWEEN_THROWS 2`, `TICKS_MAX_THROW_DURATION 200`). 26.2 registers a bundle per colour
/// beside this plain id; that family is this row over the colour axis and is spelled when
/// something asks for one.
const BUNDLE: ItemRow = ItemRow {
    max_stack_size: 1,
    max_damage: 0,
    consumable: None,
    use_on_cell: UseOnCell::Nothing,
    own_hold_ticks: 200,
    cooldown: Cooldown::None,
    use_cost: UseCost { count: 0, wear: 0, becomes: None },
};

/// The item rows the law can state today, each field traced to where it already lives.
///
/// Stack sizes: `16` for an ender pearl and `64` for an ordinary stack are the two the inventory
/// and merge witnesses in `items.rs` exercise; `1` is the absent-component value. Wear: the
/// elytra's `432` is `elytra::ELYTRA_MAX_DAMAGE`, the brush's `64` and the rods' `25`/`100`/`64`
/// are their `durability(…)`. Every number here was read off 26.2's `Items.<clinit>` and the
/// item class beside it, not off an older version's memory — the filled map stacks to `64`, the
/// bucket to `16`, and the pig's stick wears `7` a boost.
///
/// Edible: the seven `Consumable` constants below, with their saturation bit patterns. A use's
/// cost: `BlockItem.place@265`, `EnderpearlItem.use@96`, `EndCrystalItem.useOn@215-219`,
/// `HoneycombItem.useOn@40-41`, `EnderEyeItem.useOn@105-109`/`use@230-232`,
/// `EmptyMapItem.use@29-31`, `KnowledgeBookItem.use@25-27`, `NameTagItem@69-70`,
/// `DyeItem@93-94`, `BrushItem.onUseTick@316-321`, `FoodOnAStickItem.use`,
/// `BucketItem@210`/`PotionItem@105-111` (`createFilledResult`).
const REGISTRY: &[(&str, ItemRow)] = &[
    ("minecraft:stone", ItemRow { max_stack_size: 64, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Place, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:ender_pearl", ItemRow { max_stack_size: 16, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::Ticks(20), use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:elytra", ItemRow { max_stack_size: 1, max_damage: crate::elytra::ELYTRA_MAX_DAMAGE, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 0, becomes: None } }),
    ("minecraft:water_bucket", ItemRow { max_stack_size: 1, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Fluid, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: Some("minecraft:bucket") } }),
    ("minecraft:bucket", ItemRow { max_stack_size: 16, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Fluid, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:potion", ItemRow { max_stack_size: 1, max_damage: 0, consumable: Some(crate::items::POTION), use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: Some("minecraft:glass_bottle") } }),
    ("minecraft:golden_carrot", ItemRow { max_stack_size: 64, max_damage: 0, consumable: Some(crate::items::GOLDEN_CARROT), use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:cooked_beef", ItemRow { max_stack_size: 64, max_damage: 0, consumable: Some(crate::items::COOKED_BEEF), use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:golden_apple", ItemRow { max_stack_size: 64, max_damage: 0, consumable: Some(crate::items::GOLDEN_APPLE), use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:dried_kelp", ItemRow { max_stack_size: 64, max_damage: 0, consumable: Some(crate::items::DRIED_KELP), use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    // The two cell writers that are neither a block nor a bucket, and the bottle a potion leaves.
    ("minecraft:honeycomb", ItemRow { max_stack_size: 64, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Wax, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:ender_eye", ItemRow { max_stack_size: 64, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Eye, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:glass_bottle", ItemRow { max_stack_size: 64, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    // The two items whose use spawns an entity, and the four that hold.
    ("minecraft:end_crystal", ItemRow { max_stack_size: 64, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:lead", ItemRow { max_stack_size: 64, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 0, becomes: None } }),
    ("minecraft:brush", ItemRow { max_stack_size: 1, max_damage: 64, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 200, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 1, becomes: None } }),
    ("minecraft:bundle", BUNDLE),
    ("minecraft:goat_horn", ItemRow { max_stack_size: 1, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 140, cooldown: Cooldown::UseTicks, use_cost: UseCost { count: 0, wear: 0, becomes: None } }),
    ("minecraft:spyglass", ItemRow { max_stack_size: 1, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 1200, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 0, becomes: None } }),
    // The arrows on sticks, whose wear a boost spends and whose break hands back a rod.
    ("minecraft:carrot_on_a_stick", ItemRow { max_stack_size: 1, max_damage: 25, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 7, becomes: Some("minecraft:fishing_rod") } }),
    ("minecraft:warped_fungus_on_a_stick", ItemRow { max_stack_size: 1, max_damage: 100, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 1, becomes: Some("minecraft:fishing_rod") } }),
    ("minecraft:fishing_rod", ItemRow { max_stack_size: 1, max_damage: 64, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 0, becomes: None } }),
    // The stack the use writes: a map made, a map marked, a tracker set, a name given.
    ("minecraft:map", ItemRow { max_stack_size: 64, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: Some("minecraft:filled_map") } }),
    ("minecraft:filled_map", ItemRow { max_stack_size: 64, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 0, becomes: None } }),
    ("minecraft:compass", ItemRow { max_stack_size: 64, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 0, becomes: None } }),
    ("minecraft:name_tag", ItemRow { max_stack_size: 64, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    // The stat, the GUI packet and the game-master edit: no world law, and no item taken but where
    // the jar takes one (`consume(1)` in `KnowledgeBookItem.use`).
    ("minecraft:debug_stick", ItemRow { max_stack_size: 1, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 0, becomes: None } }),
    ("minecraft:knowledge_book", ItemRow { max_stack_size: 1, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:writable_book", ItemRow { max_stack_size: 1, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 0, becomes: None } }),
    ("minecraft:written_book", ItemRow { max_stack_size: 16, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 0, becomes: None } }),
    // The one colour collection the table spells id by id, in `DyeColor`'s own order.
    ("minecraft:white_dye", DYE),
    ("minecraft:orange_dye", DYE),
    ("minecraft:magenta_dye", DYE),
    ("minecraft:light_blue_dye", DYE),
    ("minecraft:yellow_dye", DYE),
    ("minecraft:lime_dye", DYE),
    ("minecraft:pink_dye", DYE),
    ("minecraft:gray_dye", DYE),
    ("minecraft:light_gray_dye", DYE),
    ("minecraft:cyan_dye", DYE),
    ("minecraft:purple_dye", DYE),
    ("minecraft:blue_dye", DYE),
    ("minecraft:brown_dye", DYE),
    ("minecraft:green_dye", DYE),
    ("minecraft:red_dye", DYE),
    ("minecraft:black_dye", DYE),
];

/// The row for an item, or `None` when the law states none.
pub fn row(item: &str) -> Option<ItemRow> {
    REGISTRY.iter().find(|(name, _)| *name == item).map(|(_, row)| *row)
}

/// What a use of `item` does to a cell, derived where the law can derive it and named where the
/// answer is the item's own identity: a registry block places (`StateId::parse` over the block
/// table — the one answer a family gives), the three bucket ids move fluid, the honeycomb waxes,
/// the ender eye fills a frame, and everything else leaves the cell alone. The witness holds
/// every row to this, so a row cannot claim a cell write the derivation does not give it, and the
/// two named writers are named rather than folded into `Nothing`, which would say the cell does
/// not change.
pub fn use_on_cell(item: &str) -> UseOnCell {
    if StateId::parse(item, |_| None).is_ok() {
        return UseOnCell::Place;
    }
    match item {
        "minecraft:bucket" | "minecraft:water_bucket" | "minecraft:lava_bucket" => UseOnCell::Fluid,
        "minecraft:honeycomb" => UseOnCell::Wax,
        "minecraft:ender_eye" => UseOnCell::Eye,
        _ => UseOnCell::Nothing,
    }
}

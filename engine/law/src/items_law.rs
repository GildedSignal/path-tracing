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
//! **A use is a window and a hand.** `Item.getUseDuration` opens the window — `72000` for the two
//! weapons that hold a draw, `0` for a throw — `ItemStack.use` runs the item, and
//! `ItemStack.applyAfterUseComponentSideEffects` then moves two amounts: the count the use took, and
//! the `USE_REMAINDER` it leaves, which is `after_use`. Everything a use *launches* stays where it
//! already lives — `projectiles.rs` holds the throw, the bow's curve, the crossbow's charge and the
//! rocket's boost, `explosion.rs` holds the wind charge's blast — so the laws below are the two
//! stacks a use moves, the cell it fills and the cooldown it leaves, never a second copy of a body.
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
//! table holds the sixty `waxed_*` ids they pair with), the frame's ring (which twelve frames make
//! one, and which of them is `frontTopLeft`; the frame's own eye is `eye_in_frame` and the portal's
//! nine cells are `portal_cells`), the brush's stroke gate (`BrushableBlockEntity`: ten strokes,
//! ten ticks apart, the count resetting after forty), the bundle's contents, the map's saved data,
//! the leash's knot, the crystal's body (`crystal.rs` owns it), the eye's throw (`projectiles.rs`
//! hands it the spawn; its heading and its step are `eye_target` and `eye_step`), the rod's line
//! (`fishing.rs` owns the hook; the retract's `0`/`3`/`5`/`1`/`2` ladder is `retrieve_use`), the
//! knowledge book's recipe unlock, and the debug stick's game-master
//! edit — `DebugStickItem.handleInteraction` writes the clicked state's one property only for a
//! player of `canUseGameMasterBlocks`, which a survival use never is, so its cell answer is
//! `Nothing`. A row states the item's own answer and names the gap; it never claims a mechanism
//! the law does not have.

use crate::basis::cell::StateId;
use crate::items::{Consumable, Stock};
use crate::projectiles as weapons;
use crate::{Aabb, BlockPos, Vec3};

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
    ("minecraft:potion", ItemRow { max_stack_size: 1, max_damage: 0, consumable: Some(crate::items::POTION), use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: Some(GLASS_BOTTLE) } }),
    ("minecraft:golden_carrot", ItemRow { max_stack_size: 64, max_damage: 0, consumable: Some(crate::items::GOLDEN_CARROT), use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:cooked_beef", ItemRow { max_stack_size: 64, max_damage: 0, consumable: Some(crate::items::COOKED_BEEF), use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:golden_apple", ItemRow { max_stack_size: 64, max_damage: 0, consumable: Some(crate::items::GOLDEN_APPLE), use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:dried_kelp", ItemRow { max_stack_size: 64, max_damage: 0, consumable: Some(crate::items::DRIED_KELP), use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    // The two weapons that hold a draw: damageable, so `ItemStack.isStackable` gives them one a slot,
    // and `getUseDuration` opens the draw for the whole `72000`. A release takes nothing from the
    // weapon's own stack but its point of wear; the arrow it spends comes off the quiver, which is
    // `bow_shot`'s `ammo` and `crossbow_volley`'s, not this row's count.
    ("minecraft:bow", ItemRow { max_stack_size: 1, max_damage: weapons::BOW_DURABILITY, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: HELD_USE_TICKS, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 1, becomes: None } }),
    ("minecraft:crossbow", ItemRow { max_stack_size: 1, max_damage: weapons::CROSSBOW_DURABILITY, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: HELD_USE_TICKS, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 1, becomes: None } }),
    // The throwables' `stacksTo` columns are the numbers `projectiles` already carries on each row:
    // `16` for the egg and the snowball, `1` for the two potions, the absent `64` for the bottle and
    // the charge. Each use spends one of the stack; only the charge adds a cooldown, its `0.5f`.
    ("minecraft:egg", ItemRow { max_stack_size: weapons::EGG.stack_size, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:snowball", ItemRow { max_stack_size: weapons::SNOWBALL.stack_size, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:experience_bottle", ItemRow { max_stack_size: weapons::EXPERIENCE_BOTTLE.stack_size, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:splash_potion", ItemRow { max_stack_size: weapons::SPLASH_POTION.stack_size, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:lingering_potion", ItemRow { max_stack_size: weapons::LINGERING_POTION.stack_size, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
    ("minecraft:wind_charge", ItemRow { max_stack_size: weapons::WIND_CHARGE.stack_size, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::Ticks(WIND_CHARGE_COOLDOWN_TICKS), use_cost: UseCost { count: 1, wear: 0, becomes: None } }),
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
    ("minecraft:fishing_rod", ItemRow { max_stack_size: 1, max_damage: FISHING_ROD_MAX_DAMAGE, consumable: None, use_on_cell: UseOnCell::Nothing, own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost { count: 0, wear: 0, becomes: None } }),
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

/// Every name the registry states a row for, in written order — so a witness can hold the data
/// table and the registry to the same set instead of reading one of them twice.
pub fn names() -> impl Iterator<Item = &'static str> {
    REGISTRY.iter().map(|(name, _)| *name)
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

// ============================================================================
// The use: how long it holds, and what it leaves in the hand
// ============================================================================

/// `Item.getUseDuration @0-45`: `72000` for a `BLOCKS_ATTACKS` or `KINETIC_WEAPON` row, so a bow or
/// a crossbow ends its use on a release and never on the countdown — `LivingEntity.updateUsingItem
/// @0-48` only calls `completeUsingItem` at zero. Both weapons state that same number, so this is
/// `projectiles::BOW_USE_DURATION` read once rather than a second spelling of `72000`.
pub const HELD_USE_TICKS: i32 = weapons::BOW_USE_DURATION;

/// The item a `USE_REMAINDER` hands back, and the count it hands back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remainder {
    pub item: &'static str,
    pub count: i32,
}

/// `Items.<clinit> @13779`: `usingConvertsTo(GLASS_BOTTLE)` on the potion row — the drink's
/// remainder, and the item the potion row's `use_cost.becomes` names, so it is spelled once.
pub const GLASS_BOTTLE: &str = "minecraft:glass_bottle";
pub const POTION_REMAINDER: Remainder = Remainder { item: GLASS_BOTTLE, count: 1 };

/// What a use leaves in the hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    /// A stack the use emptied is replaced by its remainder (`ItemUseRemainder.convertIntoRemainder`).
    Replaced,
    /// The hand keeps its item and shrinks by the count the use took; the remainder goes elsewhere.
    Shrinks { remaining: i32 },
    /// Nothing moved: a reader with infinite materials keeps the stack whole.
    Untouched,
}

/// `ItemUseRemainder.convertIntoRemainder @0-…`, reached from
/// `ItemStack.applyAfterUseComponentSideEffects @32-59`: `hasInfiniteMaterials` returns the stack
/// untouched; a stack of exactly the count the use took (`held <= taken`) becomes the remainder;
/// a longer one shrinks and the remainder is added to the inventory or dropped.
pub const fn after_use(held: i32, taken: i32, remainder: Option<Remainder>, has_infinite_materials: bool) -> Hand {
    if has_infinite_materials {
        return Hand::Untouched;
    }
    match remainder {
        Some(_) if held <= taken => Hand::Replaced,
        _ => Hand::Shrinks { remaining: held - taken },
    }
}

// ============================================================================
// BowItem
// ============================================================================

/// The two stacks one release moves and the shot between them. The curve is
/// `projectiles::bow_power_for_time`, the arrow spend `projectiles::ammo_use`, the wear
/// `projectiles::weapon_durability_use`; no module held the three together, and `releaseUsing` is
/// where they meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Release {
    /// `BowItem.getPowerForTime @0-26`, the release's gate and the crit's input at once.
    pub power: f32,
    /// `power * 3.0f` (`releaseUsing @112-116`).
    pub speed: f32,
    /// `power == 1.0f` (`@117-121`).
    pub crit: bool,
    /// The arrows the shot takes from the ammo stack: one, and none for a `copyWithCount(1)`.
    pub ammo: i32,
    /// The points the shot takes off the bow: `getDurabilityUse` is one.
    pub wear: i32,
}

/// `BowItem.releaseUsing @0-196`: with a projectile in hand and a power of at least `0.1` the
/// release fires — `f = getPowerForTime(72000 - time_left)`, `shoot(..., f * 3.0f, 1.0f, f == 1.0f)`,
/// then the bow wears one point and the ammo one arrow. `None` is the `false` it returns: no
/// projectile, or a draw under three ticks (the curve is `0.07` at two and `0.1075` at three).
pub fn bow_shot(
    draw_ticks: i32,
    has_projectile: bool,
    has_infinite_materials: bool,
    is_server: bool,
    infinite_quiver: bool,
) -> Option<Release> {
    if !has_projectile {
        return None;
    }
    let shot = weapons::bow_release(draw_ticks)?;
    Some(Release {
        power: shot.power,
        speed: shot.speed,
        crit: shot.crit,
        ammo: weapons::ammo_use(false, has_infinite_materials, is_server, infinite_quiver),
        wear: weapons::weapon_durability_use(false),
    })
}

// ============================================================================
// CrossbowItem
// ============================================================================

/// `data/minecraft/enchantment/multishot.json`: `projectile_spread add 10.0`.
pub const MULTISHOT_SPREAD_DEGREES: f32 = 10.0;

/// One `performShooting`: the speed the loaded ammo shoots at, how many projectiles it makes, the
/// ammo they cost, the wear the crossbow takes, and the fan in spawn order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volley {
    pub power: f32,
    pub count: i32,
    pub ammo: i32,
    pub wear: i32,
    pub fan: [f32; 3],
}

/// `CrossbowItem.performShooting @0-111` with `getShootingPower @0-15`, `getDurabilityUse @0-15`,
/// `ProjectileWeaponItem.useAmmo @0-123` and `draw`'s `processProjectileCount`: `1.6f` for a
/// firework rocket and `3.15f` for an arrow; the Multishot copies are `INTANGIBLE_PROJECTILE`
/// copies, so three arrows cost one arrow and one point, while a firework costs three points.
/// `shoot @0-200` fans them by `f1 = 2f / (size - 1)` around `0`.
pub fn crossbow_volley(is_firework: bool, multishot: bool, has_infinite_materials: bool, is_server: bool) -> Volley {
    let count = weapons::projectile_count(u8::from(multishot));
    let spread = if multishot { MULTISHOT_SPREAD_DEGREES } else { 0.0f32 };
    Volley {
        power: weapons::crossbow_shooting_power(is_firework),
        count,
        ammo: weapons::ammo_use(false, has_infinite_materials, is_server, false),
        wear: weapons::weapon_durability_use(is_firework),
        fan: std::array::from_fn(|index| weapons::projectile_fan_angle(index, count as usize, spread)),
    }
}

// ============================================================================
// EnderEyeItem and EyeOfEnder
// ============================================================================

/// `EnderEyeItem.use @99-118`: `findNearestMapStructure(StructureTags.EYE_OF_ENDER_LOCATED,
/// blockPosition, 100, false)` — the stronghold search, and the reason a throw with no structure in
/// range answers `CONSUME` having taken nothing.
pub const EYE_STRUCTURE_RADIUS: i32 = 100;

/// `EnderEyeItem.useOn @17-48`: a frame that already holds its eye answers `PASS`.
pub const fn frame_takes_eye(has_eye: bool) -> bool {
    !has_eye
}

/// `EnderEyeItem.useOn @86-118`: the frame's eye set, on the state the row already holds —
/// `Block.pushEntitiesUp` comes first so a body standing in the frame is lifted, not trapped.
pub fn eye_in_frame(state: StateId) -> StateId {
    state.with_bool("eye", true)
}

/// `EnderEyeItem.useOn @163-224`: the twelfth eye fills the portal's `3 × 3`. The shape's
/// `frontTopLeft.offset(-3, 0, -3)` corner opens it, then `offset(i, 0, j)` for `i, j` in `0..3`:
/// nine cells, each destroyed with its drop and set to `minecraft:end_portal` at flag `2`.
pub fn portal_cells(front_top_left: BlockPos) -> [BlockPos; 9] {
    std::array::from_fn(|n| {
        let (i, j) = ((n % 3) as i32, (n / 3) as i32);
        [front_top_left[0] - 3 + i, front_top_left[1], front_top_left[2] - 3 + j]
    })
}

/// `EyeOfEnder.signalTo @0-91`: the eye flies at the structure's origin, but never more than twelve
/// blocks of it horizontally and eight above where it was thrown.
pub const EYE_SIGNAL_RANGE: f64 = 12.0;
pub const EYE_SIGNAL_RISE: f64 = 8.0;

/// `EyeOfEnder.signalTo @0-91`: over twelve blocks the target is shortened to the range's own
/// heading, `pos + (dir.x / d * 12, 8, dir.z / d * 12)`; inside it the target is the structure.
pub fn eye_target(from: Vec3, to: Vec3) -> Vec3 {
    let reach = Vec3::new(to.x - from.x, 0.0, to.z - from.z);
    let distance = reach.horizontal_sqr().sqrt();
    if distance > EYE_SIGNAL_RANGE {
        let scale = EYE_SIGNAL_RANGE / distance;
        Vec3::new(from.x + reach.x * scale, from.y + EYE_SIGNAL_RISE, from.z + reach.z * scale)
    } else {
        to
    }
}

/// `EnderEyeItem.use @155-166`: `Mth.lerp(level.random.nextFloat(), 0.33f, 0.5f)` — one draw on the
/// level's random, before the eye's own.
pub fn eye_sound_pitch(draw: f32) -> f32 {
    0.33f32 + draw * (0.5f32 - 0.33f32)
}

/// `EyeOfEnder.signalTo @80-91`: `surviveAfterDeath = random.nextInt(5) > 0` — one draw on the eye's
/// own random, four times in five leaving the eye on the ground when its flight ends.
pub const fn eye_survives(roll: i32) -> bool {
    roll > 0
}

/// `EyeOfEnder.tick @0-200`: `life++`, and past eighty the eye either drops itself as an `ItemEntity`
/// (surviving) or bursts (`levelEvent(2003)`).
pub const EYE_LIFETIME: i32 = 80;

pub const fn eye_ends(life: i32) -> bool {
    life > EYE_LIFETIME
}

/// The three constants `EyeOfEnder.updateDeltaMovement @0-128` pushes a velocity with.
pub const EYE_STEP_MIN: f64 = 0.0025;
pub const EYE_STEP_DAMPED: f64 = 0.8;
pub const EYE_STEP_LIFT: f64 = 0.015;

/// `EyeOfEnder.updateDeltaMovement @0-128`, as `tick @33-43` calls it:
/// `updateDeltaMovement(deltaMovement, position().add(deltaMovement), target)`.
///
/// The heading is `reach = (target.x - moved.x, 0, target.z - moved.z)`, `len = reach.length()`; the
/// grip is `Mth.lerp(0.0025, delta.horizontalDistance(), len)` — the current horizontal speed moved
/// a quarter of a percent of the way toward `len`; **a reach of one block or more damps the grip and
/// the fall by `0.8`** (`dcmpg len, 1.0; iflt` skips the damping); the vertical term settles toward
/// `-1` while the eye is below its target and `+1` while it is above (`moved.y - delta.y < target.y`,
/// which is `position().y` up to the one addition's rounding), through `fall + (settle - fall) *
/// 0.015`; and the horizontal step is `reach.scale(grip / len)`.
///
/// `moved` is the position the jar hands over, not the eye's position: the caller adds the velocity
/// first. Nothing here guards `len == 0`; the jar divides by it too.
pub fn eye_step(moved: Vec3, target: Vec3, delta: Vec3) -> Vec3 {
    let reach = Vec3::new(target.x - moved.x, 0.0, target.z - moved.z);
    let len = reach.horizontal_sqr().sqrt();
    let mut grip = crate::math::lerp(EYE_STEP_MIN, delta.horizontal_sqr().sqrt(), len);
    let mut fall = delta.y;
    if len >= 1.0 {
        grip *= EYE_STEP_DAMPED;
        fall *= EYE_STEP_DAMPED;
    }
    let settle = if moved.y - delta.y < target.y { -1.0 } else { 1.0 };
    let step = grip / len;
    Vec3::new(reach.x * step, fall + (settle - fall) * EYE_STEP_LIFT, reach.z * step)
}

// ============================================================================
// EndCrystalItem
// ============================================================================

/// `EndCrystalItem.useOn @17-42`: the crystal stands on obsidian or bedrock and nothing else.
pub const CRYSTAL_BASES: [&str; 2] = ["minecraft:obsidian", "minecraft:bedrock"];

pub fn crystal_base_ok(block: &str) -> bool {
    CRYSTAL_BASES.contains(&block)
}

/// `EndCrystalItem.useOn @0-225`: three gates before the spawn — the block, the cell above it
/// (`isEmptyBlock`), and the two-block box the crystal fills, which must hold no entity at all. Then
/// `shrink(1)`, the `ENTITY_PLACE` game event, and `getDragonFight().tryRespawn()` when a fight is
/// listening at the position.
pub const fn crystal_places(base_ok: bool, above_empty: bool, box_empty: bool) -> bool {
    base_ok && above_empty && box_empty
}

/// `EndCrystalItem.useOn @62-133`: the box `(x, y, z) → (x + 1, y + 2, z + 1)` the emptiness test
/// reads, and the spawn `(x + 0.5, y, z + 0.5)` inside it with `setShowBottom(false)`. Both are built
/// from the cell **above** the clicked base — the crystal stands there, not on the base.
pub fn crystal_box(above: BlockPos) -> Aabb {
    let [x, y, z] = above;
    Aabb::new(x as f64, y as f64, z as f64, x as f64 + 1.0, y as f64 + 2.0, z as f64 + 1.0)
}

pub fn crystal_spawn(above: BlockPos) -> Vec3 {
    let [x, y, z] = above;
    Vec3::new(x as f64 + 0.5, y as f64, z as f64 + 0.5)
}

// ============================================================================
// BottleItem and PotionItem
// ============================================================================

/// `BottleItem.use @0-151`: the dragon's cloud — the first living `AreaEffectCloud` in
/// `boundingBox.inflate(2)` whose owner is an `EnderDragon`. The bottle takes `0.5` of its radius and
/// the hand becomes a dragon's breath.
pub const BOTTLE_CLOUD_REACH: f64 = 2.0;
pub const BOTTLE_CLOUD_COST: f32 = 0.5;
pub const DRAGON_BREATH: &str = "minecraft:dragon_breath";

/// `BottleItem.use @0-151`: the breath, and the radius the cloud keeps — one bottle never empties a
/// cloud, the shrink is what a second bottle measures.
pub fn breath_from(owner_is_dragon: bool, alive: bool, radius: f32) -> Option<(&'static str, f32)> {
    (owner_is_dragon && alive).then_some((DRAGON_BREATH, radius - BOTTLE_CLOUD_COST))
}

/// `BottleItem.use @152-281`: the water fill needs a block hit, `mayInteract`, and a `#water` fluid,
/// and its `fill` is `PotionContents.createItemStack(Items.POTION, Potions.WATER)` — the potion row
/// with water contents, never a plain one.
pub const POTION_OF_WATER: &str = "minecraft:potion";

pub fn water_fill(block_hit: bool, may_interact: bool, is_water: bool) -> Option<&'static str> {
    (block_hit && may_interact && is_water).then_some(POTION_OF_WATER)
}

/// `PotionItem.useOn @0-238`: a water potion on a `#convertable_to_mud` block, clicked on any face
/// but the block's bottom (`getClickedFace() != Direction.DOWN`, so mud is never made underfoot),
/// sets the cell to mud and leaves a glass bottle in the hand through `createFilledResult`.
pub const MUD: &str = "minecraft:mud";

pub const fn potion_makes_mud(clicked_bottom: bool, convertable: bool, is_water: bool) -> bool {
    !clicked_bottom && convertable && is_water
}

// ============================================================================
// WindChargeItem
// ============================================================================

/// `Items.<clinit> @15061`: `useCooldown(0.5f)` — the charge is the only row of the throwable family
/// with a cooldown, ten ticks by `UseCooldown.ticks`' truncation. The seconds are the throwable
/// row's own field, so `projectiles::WIND_CHARGE` states them once and the ticks are its
/// `use_cooldown_ticks`.
pub const WIND_CHARGE_COOLDOWN_SECONDS: f32 = weapons::WIND_CHARGE.cooldown_seconds;
pub const WIND_CHARGE_COOLDOWN_TICKS: i32 = weapons::use_cooldown_ticks(WIND_CHARGE_COOLDOWN_SECONDS);

/// `AbstractWindCharge.shoot(DDDFF) @0`: the override returns at once, so a player's throw spends
/// none of the six `nextDouble` a `Projectile.shoot` takes for its spread — the charge's own random
/// is still where its constructor left it when its first tick runs. The sound is played after the
/// spawn (`WindChargeItem.use @40-80`), the reverse of the other five rows.
///
/// Not stated here: the charge's initial velocity. `WindChargeItem.lambda$use$0 @0-30` builds
/// `new WindCharge(player, level, x, eyeY, z)`, and the `(EntityType, Entity, Level, DDD)`
/// constructor chain in `AbstractHurtingProjectile` was not read; the spawn point is
/// `projectiles::throw_spawn` and the velocity is still that chain's.
pub const WIND_CHARGE_SPREAD_DRAWS: usize = 0;

// ============================================================================
// FishingRodItem
// ============================================================================

/// `Items.<clinit>`: `durability(64)` on the rod — one point a retract, and none for a cast.
pub const FISHING_ROD_MAX_DAMAGE: i32 = 64;

/// `FishingRodItem.use @7-95`: with a hook out the use retracts it — `hurtAndBreak(retrieve(stack))`
/// — and otherwise casts one through `spawnProjectile` for `ITEM_USED`. The rod states no
/// `UseCooldown`, so `ServerPlayerGameMode.useItem @14-28` never turns the second press aside.
pub const fn rod_retracts(has_hook: bool) -> bool {
    has_hook
}

/// `FishingHook.retrieve @0-437`: the durability a retract costs — `0` when the hook should already
/// have stopped (`fishing::stops`), `3` for a hooked item, `5` for any other hooked body, `1` for a
/// bite, `2` for a hook resting on the ground, `0` otherwise. A bite outranks the ground.
pub fn retrieve_use(stop: bool, item_entity: bool, entity: bool, nibble: bool, on_ground: bool) -> i32 {
    if stop {
        0
    } else if item_entity {
        3
    } else if entity {
        5
    } else if nibble {
        1
    } else if on_ground {
        2
    } else {
        0
    }
}

// ============================================================================
// FireworkRocketItem
// ============================================================================

/// `FireworkRocketItem.useOn @10-24`: a player already fall-flying answers `PASS` — a standing
/// player places the rocket, and the flying player's own rocket is `projectiles::firework_use`.
pub const fn firework_places(is_fall_flying: bool) -> bool {
    !is_fall_flying
}

// ============================================================================
// The lingering potion's cloud
// ============================================================================

/// `ThrownLingeringPotion.onHitAsPotion @0-112` on the `AreaEffectCloud.<init> @0-62` defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cloud {
    pub radius: f32,
    pub radius_on_use: f32,
    pub duration: i32,
    pub wait_time: i32,
}

pub const LINGERING_CLOUD: Cloud = Cloud { radius: 3.0, radius_on_use: -0.5, duration: 600, wait_time: 10 };

/// `ThrownLingeringPotion.onHitAsPotion @95-110`: `radiusPerTick = -radius / duration`, so the cloud
/// dies of its own shrink exactly at `duration`.
pub fn cloud_radius_per_tick(cloud: Cloud) -> f32 {
    -cloud.radius / cloud.duration as f32
}

/// `AreaEffectCloud.serverTick @72-107`: the cloud discards itself under a radius of `0.5`.
pub const CLOUD_MIN_RADIUS: f32 = 0.5;

/// `Items.<clinit> @16538-16559`: `POTION_DURATION_SCALE 0.25f` on the lingering row — the cloud's
/// scale, not the throw's.
pub const LINGERING_DURATION_SCALE: f32 = 0.25;

/// `MobEffectInstance.withScaledDuration @0-…`: `max(floor(duration * scale), 1)`.
pub fn scaled_duration(duration: i32, scale: f32) -> i32 {
    crate::math::floor_f32(duration as f32 * scale).max(1)
}

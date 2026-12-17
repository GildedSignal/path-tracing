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
//! nor a bucket: the frame's ring (which twelve frames make one, and which of them is
//! `frontTopLeft`; the frame's own eye is `eye_in_frame` and the portal's nine cells are
//! `portal_cells`), the crystal's body (`crystal.rs` owns it), the eye's throw (`projectiles.rs`
//! hands it the spawn; its heading and its step are `eye_target` and `eye_step`), the rod's line
//! (`fishing.rs` owns the hook; the retract's `0`/`3`/`5`/`1`/`2` ladder is `retrieve_use`), and the
//! debug stick's game-master edit — `DebugStickItem.handleInteraction` writes the clicked state's one
//! property only for a player of `canUseGameMasterBlocks`, which a survival use never is, so its
//! cell answer is `Nothing`. A row states the item's own answer and names the gap; it never claims a
//! mechanism the law does not have.
//!
//! **Eleven classes were one row and no law; they are five mechanisms and six gates.** The
//! mechanisms: a distance ladder is the leash's (`leash_pull`, `can_have_leash_attached`,
//! `lead_bind`), a rational capacity is the bundle's (`Weight`, `bundle_max_amount_to_add`,
//! `bundle_insert`, `bundle_bar_width`), a square per scale is the map's (`map_centre`,
//! `map_rotation`, `water_brightness`, `land_brightness`), a repeat count on a clock is the brush's
//! (`Brush::brush`, `Brush::reset`, `brush_stroke`), and one boost window is the steering's
//! (`boost_duration`, `boost_factor`). The gates say one thing between them: the item takes one and
//! the body says yes — `lodestone_click`, `LodestoneTracker::tick`, `name_tag_applies`,
//! `knowledge_book_use`, `waxed`, `dye_sheep`/`dye_collar`/`dye_sign`. Still not held, and named:
//! the list of stacks a bundle carries and its selected index, the 16384 colour bytes a map saves,
//! the recipe manager a book unlocks, the fifteen `WAXABLES` collections (`waxed` reads the twin off
//! the block table instead), and `LeashFenceKnotEntity`'s own body.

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

// ============================================================================
// Leashable and LeadItem: three distances, and the knot a lead ties to
// ============================================================================

/// `Leashable.leashSnapDistance@0-3` and `leashElasticDistance@0-3`: twelve breaks a lead, six pulls.
pub const LEASH_SNAP_DISTANCE: f64 = 12.0;
pub const LEASH_ELASTIC_DISTANCE: f64 = 6.0;
/// `Leashable.leashableInArea@0-60`: `AABB.ofSize(pos, 32, 32, 32)`, the box a fence's click sweeps.
pub const LEASH_AREA: f64 = 32.0;

/// What `tickLeash@142-252` does at a distance: break the lead, pull it, or nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeashPull {
    /// Past the snap distance: `LEAD_BREAK` sounds and `leashTooFarBehaviour` drops the lead.
    Snap,
    /// Past the elastic distance less both bodies' widths: the spring pulls (`Wrench`), if it finds
    /// anything to pull at all.
    Elastic,
    /// Inside: `closeRangeLeashBehaviour`, which is a no-op on every body.
    Close,
}

/// `tickLeash@142-252`: `d > 12` snaps; else `d > 6 - holder.width - leashed.width` pulls — the
/// subtraction at `@205-216` is `holder.getBbWidth()` and then the **leashed** body's own; else close.
pub fn leash_pull(distance: f64, holder_width: f64, leashed_width: f64) -> LeashPull {
    if distance > LEASH_SNAP_DISTANCE {
        LeashPull::Snap
    } else if distance > LEASH_ELASTIC_DISTANCE - holder_width - leashed_width {
        LeashPull::Elastic
    } else {
        LeashPull::Close
    }
}

/// `Leashable.canHaveALeashAttachedTo@0-32`: `e != this && leashDistanceTo(e) <= 12 && canBeLeashed()`.
/// A knot is never the body it ties, so the `e != this` term is the caller's.
pub const fn can_have_leash_attached(distance: f64, may_be_leashed: bool) -> bool {
    may_be_leashed && distance <= LEASH_SNAP_DISTANCE
}

/// `LeadItem.bindPlayerMobs@0-155`: how many bodies the click tied, and whether the knot survives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeadBind {
    /// Bodies tied to the knot: the ones `canHaveALeashAttachedTo` answered yes for.
    pub tied: usize,
    /// A knot that tied one body stays; otherwise the knot this click created is `discard`ed
    /// (`@139-152`) and the use answers `PASS` having changed nothing.
    pub knot_kept: bool,
}

/// `LeadItem.bindPlayerMobs@0-155`, over the leashables the fence's 32³ box already holds leashed to
/// the player: each pair is `(leashDistanceTo(knot), canBeLeashed())`.
pub fn lead_bind(leashables: &[(f64, bool)], knot_exists: bool) -> LeadBind {
    let tied = leashables.iter().filter(|(distance, may)| can_have_leash_attached(*distance, *may)).count();
    LeadBind { tied, knot_kept: tied > 0 || knot_exists }
}

// ============================================================================
// CompassItem and LodestoneTracker: a lock, and a target that stops being there
// ============================================================================

/// The `LODESTONE_TRACKER` component: the `GlobalPos` a compass points at, and whether it is still
/// tracked. 26.2's `CompassItem` has no spawn-point logic, so this record is the compass's whole
/// state and `RECOVERY_COMPASS` is a plain `Item`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LodestoneTracker {
    /// `target`: the lodestone's dimension and cell, once a click locked one.
    pub target: Option<(&'static str, BlockPos)>,
    /// `tracked`: a compass whose lodestone is gone keeps its place with the target cleared.
    pub tracked: bool,
}

impl LodestoneTracker {
    /// `LodestoneTracker.tick@0-89`: an untracked tracker, one with no target, and a target in
    /// another dimension all stand; a target outside the world's bounds or on a cell whose POI is no
    /// lodestone becomes `(empty, tracked)`. No RNG.
    pub fn tick(self, dimension: &str, in_world_bounds: bool, lodestone: bool) -> Self {
        match (self.target, self.tracked) {
            (Some((target_dimension, _)), true) if target_dimension == dimension => {
                if in_world_bounds && lodestone { self } else { Self { target: None, tracked: true } }
            }
            _ => self,
        }
    }
}

/// `Blocks.LODESTONE`: the one block `CompassItem.useOn@10-21` reads before it locks anything.
pub const LODESTONE_BLOCK: &str = "minecraft:lodestone";

/// What a click on a lodestone does to the compass in hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LodestoneClick {
    /// `hasInfiniteMaterials || getCount() == 1` (`CompassItem.useOn@50-72`): the tracker is set on
    /// the stack itself and nothing is taken — the row's `count: 0`.
    InPlace,
    /// Otherwise `transmuteCopy(Items.COMPASS, 1)` then `consume(1, …)` (`@114-130`): one compass of
    /// the stack becomes one compass with the tracker, so the row's remainder is a compass.
    Transmute,
}

pub const fn lodestone_click(has_infinite_materials: bool, count: i32) -> LodestoneClick {
    if has_infinite_materials || count == 1 { LodestoneClick::InPlace } else { LodestoneClick::Transmute }
}

// ============================================================================
// EmptyMapItem and MapItem: one square of 128 cells per scale
// ============================================================================

/// `MapItemSavedData.createFresh@0-88`: the square is `128 * (1 << scale)` cells wide, and a map
/// zooms by one scale at a time up to `4` (`scaled@14-23`, `Mth.clamp(scale + 1, 0, 4)`).
pub const MAP_SIDE: i32 = 128;
pub const MAP_SCALE_MAX: i8 = 4;

/// `createFresh@0-88`: `i = 128 << scale`, `j = floor((x + 64) / i)`, centre `j * i + i / 2 - 64` on
/// each axis — the square the map draws, which is not the point the map was made at.
pub const fn map_side(scale: i8) -> i32 {
    MAP_SIDE * (1 << scale)
}

pub fn map_centre(x: f64, z: f64, scale: i8) -> (i32, i32) {
    let side = map_side(scale);
    let centre = |v: f64| crate::math::floor((v + 64.0) / side as f64) * side + side / 2 - 64;
    (centre(x), centre(z))
}

/// `scaled@14-23`: the next zoom, clamped into `0..=4` by `Mth.clamp`.
pub const fn map_zoomed(scale: i8) -> i8 {
    let next = scale + 1;
    if next < 0 { 0 } else if next > MAP_SCALE_MAX { MAP_SCALE_MAX } else { next }
}

/// `EmptyMapItem.use@61-77`: `MapItem.create(server, getBlockX(), getBlockZ(), (byte) 0, true,
/// false)` — a blank map makes a scale `0` map that tracks its holder and is bounded by the world.
pub const EMPTY_MAP_SCALE: i8 = 0;
pub const EMPTY_MAP_TRACKING: bool = true;
pub const EMPTY_MAP_UNLIMITED: bool = false;

/// `clampMapCoordinate@0-35`: `f <= -63 → -128`, `f >= 63 → 127`, else `(byte)(int)(f * 2 + 0.5)`.
pub fn clamp_map_coordinate(f: f32) -> i8 {
    if f <= -63.0 { -128 } else if f >= 63.0 { 127 } else { (f as f64 * 2.0 + 0.5) as i32 as i8 }
}

/// `isInsideMap@0-40`: `x >= -63 && z >= -63 && x <= 63 && z <= 63`.
pub const fn inside_map(x: f32, z: f32) -> bool {
    x >= -63.0 && z >= -63.0 && x <= 63.0 && z <= 63.0
}

/// `Level.NETHER`: the one dimension whose decoration rotation is a clock hash instead of a heading.
pub const NETHER: &str = "minecraft:the_nether";

/// `calculateRotation@0-83`: in the nether `i = gameTime / 10` and the rotation is
/// `(i * i * 34187121 + i * 121 + 15) >> 15 & 15` in wrapping `int` arithmetic — no draw anywhere;
/// elsewhere `(byte)((rot < 0 ? rot - 8 : rot + 8) * 16 / 360)`, truncated toward zero.
pub fn map_rotation(dimension: &str, game_time: i64, rot: f64) -> i8 {
    if dimension == NETHER {
        let i = (game_time / 10) as i32;
        let hash = i.wrapping_mul(i).wrapping_mul(34_187_121).wrapping_add(i.wrapping_mul(121)).wrapping_add(15);
        (hash >> 15 & 15) as i8
    } else {
        let d = if rot < 0.0 { rot - 8.0 } else { rot + 8.0 };
        (d * 16.0 / 360.0) as i32 as i8
    }
}

/// `MapColor.Brightness`: the three shades `MapColor.getPackedId` picks between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brightness { Low, Normal, High }

/// `MapItem.update@755-824`: over water `f = t * 0.1 + ((o + p) & 1) * 0.2`, `t` being the fluid
/// depth over the square's cells — `f < 0.5` is high, `f > 0.9` low, the band between is normal.
pub fn water_brightness(fluid_depth: i32, cells: i32, o: i32, p: i32) -> Brightness {
    let f = (fluid_depth / cells) as f64 * 0.1 + ((o + p) & 1) as f64 * 0.2;
    if f < 0.5 { Brightness::High } else if f > 0.9 { Brightness::Low } else { Brightness::Normal }
}

/// `MapItem.update@827-898`: on land `f = (average - previous) * 4 / (cells + 4) +
/// (((o + p) & 1) - 0.5) * 0.4` — the slope to the last column, dithered by the cell's parity:
/// `f > 0.6` high, `f < -0.6` low.
pub fn land_brightness(average: f64, previous: f64, cells: i32, o: i32, p: i32) -> Brightness {
    let f = (average - previous) * 4.0 / (cells + 4) as f64 + ((((o + p) & 1) as f64) - 0.5) * 0.4;
    if f > 0.6 { Brightness::High } else if f < -0.6 { Brightness::Low } else { Brightness::Normal }
}

/// `toggleBanner@56-95`: a banner further than `±63` from the centre is off the map and the click
/// answers `false`; `isTrackedCountOverLimit(256)` turns the next one away (`@144-151`).
pub const BANNER_RANGE: f64 = 63.0;
pub const MAP_TRACKED_LIMIT: i32 = 256;

pub const fn banner_in_reach(dx: f64, dz: f64) -> bool {
    dx >= -BANNER_RANGE && dz >= -BANNER_RANGE && dx <= BANNER_RANGE && dz <= BANNER_RANGE
}

// ============================================================================
// BrushItem and BrushableBlockEntity: ten strokes, ten ticks apart
// ============================================================================

/// `BrushItem.onUseTick@65-96`: the stroke is `i = getUseDuration - remaining + 1`, and only
/// `i % 10 == 5` touches the block — a brush ticks every tick and brushes every tenth.
pub const BRUSH_STROKE_PERIOD: i32 = 10;
pub const BRUSH_STROKE_PHASE: i32 = 5;
/// `BrushableBlockEntity`'s three: one stroke per ten ticks, the count decaying after forty, and
/// ten strokes to break the block. `BrushableBlock.TICK_DELAY` is the two-tick re-arm.
pub const BRUSH_COOLDOWN_TICKS: i64 = 10;
pub const BRUSH_RESET_TICKS: i64 = 40;
pub const REQUIRED_BRUSHES: i32 = 10;
pub const BRUSH_RESET_PERIOD: i64 = 4;
pub const BRUSH_TICK_DELAY: i32 = 2;

/// `onUseTick@0-25`: a use past its end, or one held by anything but a player, releases the item.
pub const fn brush_holds(remaining: i32) -> bool {
    remaining >= 0
}

/// `onUseTick@65-76`: the stroke's index in the hold.
pub const fn brush_elapsed(duration: i32, remaining: i32) -> i32 {
    duration - remaining + 1
}

/// `onUseTick@78-92`: `i % 10 == 5`.
pub const fn brush_stroke(elapsed: i32) -> bool {
    elapsed % BRUSH_STROKE_PERIOD == BRUSH_STROKE_PHASE
}

/// `BrushableBlockEntity.getCompletionState@0-31`: `0` at no brushes, `1` under three, `2` under
/// six, `3` from six to nine — four `DUSTED` stages for ten strokes.
pub const fn brush_stage(count: i32) -> i32 {
    if count == 0 { 0 } else if count < 3 { 1 } else if count < 6 { 2 } else { 3 }
}

/// What one stroke did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrushStroke {
    /// The ten-tick cooldown had not run out: the stroke did not land (`false` at `@22-32`).
    Cooling,
    /// The tenth stroke: the block gives its loot and turns into its twin (`true` at `@68-83`).
    Done,
    /// The stage `DUSTED` takes, or `None` when the stroke changed no stage.
    Stage(Option<i32>),
}

/// `BrushableBlockEntity`'s three fields, and the two methods its block ticks with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Brush {
    /// `brushCount`: how many strokes have landed since the count was last reset.
    pub count: i32,
    /// `brushCountResetsAtTick`.
    pub resets_at: i64,
    /// `coolDownEndsAtTick`.
    pub cooldown_ends_at: i64,
}

impl Brush {
    pub const EMPTY: Self = Self { count: 0, resets_at: 0, cooldown_ends_at: 0 };

    /// `brush@0-150`: the reset clock is armed before the cooldown gate, so a refused stroke still
    /// postpones the decay; then the gate, the count, and the tenth stroke's break.
    pub fn brush(&mut self, now: i64) -> BrushStroke {
        self.resets_at = now + BRUSH_RESET_TICKS;
        if now < self.cooldown_ends_at {
            return BrushStroke::Cooling;
        }
        self.cooldown_ends_at = now + BRUSH_COOLDOWN_TICKS;
        let before = brush_stage(self.count);
        self.count += 1;
        if self.count >= REQUIRED_BRUSHES {
            return BrushStroke::Done;
        }
        let after = brush_stage(self.count);
        BrushStroke::Stage((before != after).then_some(after))
    }

    /// `checkReset@0-131`: forty ticks after the last stroke the count falls by two and the clock
    /// re-arms for four; at zero the direction and both clocks are cleared. `Some(stage)` is a
    /// `DUSTED` write, and only when the stage moved.
    pub fn reset(&mut self, now: i64) -> Option<i32> {
        if self.count == 0 || now < self.resets_at {
            return None;
        }
        let before = brush_stage(self.count);
        self.count = (self.count - 2).max(0);
        let after = brush_stage(self.count);
        self.resets_at = now + BRUSH_RESET_PERIOD;
        if self.count == 0 {
            self.resets_at = 0;
            self.cooldown_ends_at = 0;
        }
        (before != after).then_some(after)
    }
}

// ============================================================================
// BundleItem and BundleContents: one capacity, counted in fractions of a stack
// ============================================================================

/// `org.apache.commons.lang3.math.Fraction`, reduced: a bundle's weight is exact rational arithmetic
/// and never a float, because `weight >= 1` decides whether a stack still fits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weight {
    pub numerator: i64,
    pub denominator: i64,
}

const fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a
}

impl Weight {
    pub const ZERO: Self = Self { numerator: 0, denominator: 1 };
    pub const ONE: Self = Self { numerator: 1, denominator: 1 };

    /// `Fraction.getFraction(num, den)`: reduced, with a positive denominator.
    pub const fn new(numerator: i64, denominator: i64) -> Self {
        let (n, d) = if denominator < 0 { (-numerator, -denominator) } else { (numerator, denominator) };
        if n == 0 {
            return Self { numerator: 0, denominator: 1 };
        }
        let g = gcd(if n < 0 { -n } else { n }, d);
        Self { numerator: n / g, denominator: d / g }
    }

    pub fn add(self, other: Self) -> Self {
        Self::new(self.numerator * other.denominator + other.numerator * self.denominator, self.denominator * other.denominator)
    }

    pub fn subtract(self, other: Self) -> Self {
        self.add(Self::new(-other.numerator, other.denominator))
    }

    pub fn multiply_by(self, times: i64) -> Self {
        Self::new(self.numerator * times, self.denominator)
    }

    /// `Fraction.divideBy`; `None` where the jar throws instead.
    pub fn divide_by(self, other: Self) -> Option<Self> {
        (other.numerator != 0).then(|| Self::new(self.numerator * other.denominator, self.denominator * other.numerator))
    }

    /// `Fraction.intValue`: truncated toward zero.
    pub fn int_value(self) -> i64 {
        self.numerator / self.denominator
    }

    /// `Mth.mulAndTruncate`: `getNumerator() * factor / getDenominator()`.
    pub fn mul_truncate(self, factor: i64) -> i64 {
        self.numerator * factor / self.denominator
    }

    pub const fn at_least_one(self) -> bool {
        self.numerator >= self.denominator
    }
}

/// `BundleContents.<clinit>@68-83`: an empty bundle inside a bundle weighs `1/16`, and a body that
/// carries bees weighs one whatever its stack size (`getWeight@32-63`).
pub const BUNDLE_IN_BUNDLE_WEIGHT: Weight = Weight::new(1, 16);
pub const BEEHIVE_WEIGHT: Weight = Weight::ONE;

/// `BundleContents.getWeight@64-77`: `1 / getMaxStackSize()` — so 64 of a 64-stack fills the bundle,
/// and one bee item fills it alone.
pub const fn bundle_unit_weight(max_stack_size: i32) -> Weight {
    Weight::new(1, max_stack_size as i64)
}

/// `computeContentWeight@0-94`: the sum of `weight * count` over the contents.
pub fn bundle_content_weight(entries: &[(Weight, i32)]) -> Weight {
    entries.iter().fold(Weight::ZERO, |total, (unit, count)| total.add(unit.multiply_by(i64::from(*count))))
}

/// `Mutable.getMaxAmountToAdd@0-23`: `max(0, (ONE - weight).divideBy(unit).intValue())` — how many of
/// an item of that unit weight still fit.
pub fn bundle_max_amount_to_add(weight: Weight, unit: Weight) -> i32 {
    let room = Weight::ONE.subtract(weight).divide_by(unit).map(Weight::int_value).unwrap_or(0);
    room.max(0) as i32
}

/// `Mutable.tryInsert@0-160`'s arithmetic: of `count` offered, how many went in, and the weight after.
pub fn bundle_insert(weight: Weight, unit: Weight, count: i32) -> (i32, Weight) {
    let taken = count.min(bundle_max_amount_to_add(weight, unit));
    if taken == 0 { (0, weight) } else { (taken, weight.add(unit.multiply_by(i64::from(taken)))) }
}

/// `BundleItem.onUseTick@35-62`: the first drop is the first tick of the hold (`remaining ==
/// duration`), then one every other tick once ten have passed — the three constants of `BundleItem`.
pub const BUNDLE_THROW_FIRST: i32 = 10;
pub const BUNDLE_THROW_PERIOD: i32 = 2;

pub fn bundle_throws(remaining: i32, duration: i32) -> bool {
    remaining == duration || (remaining < duration - BUNDLE_THROW_FIRST && remaining % BUNDLE_THROW_PERIOD == 0)
}

/// `BundleItem.getBarWidth@0-31`: `min(13, 1 + Mth.mulAndTruncate(weight, 12))`, visible from any
/// weight at all (`isBarVisible@0-32`).
pub fn bundle_bar_width(weight: Weight) -> i32 {
    (1 + weight.mul_truncate(12)).min(13) as i32
}

pub const fn bundle_bar_visible(weight: Weight) -> bool {
    weight.numerator > 0
}

/// `BundleItem.<clinit>@0-28`: `BAR_COLOR = ARGB(1, 0.44, 0.53, 1.0)` and `FULL_BAR_COLOR =
/// ARGB(1, 0.33, 0.33, 0.33)`, picked by `weight >= 1` (`getBarColor@0-36`).
pub const BUNDLE_BAR_COLOR: [f32; 3] = [0.44, 0.53, 1.0];
pub const BUNDLE_FULL_BAR_COLOR: [f32; 3] = [0.33, 0.33, 0.33];

pub const fn bundle_bar_color(weight: Weight) -> [f32; 3] {
    if weight.at_least_one() { BUNDLE_FULL_BAR_COLOR } else { BUNDLE_BAR_COLOR }
}

/// `BundleContents.getNumberOfItemsToShow@0-44`: twelve in a `4 × 3` grid, eleven once a fourth row
/// would start, and the last row padded — `min(n, max - pad)` with `pad = (4 - n % 4) % 4`.
pub const fn bundle_items_shown(count: i32) -> i32 {
    let max = if count > 12 { 11 } else { 12 };
    let pad = if count % 4 == 0 { 0 } else { 4 - count % 4 };
    if count < max - pad { count } else { max - pad }
}

// ============================================================================
// NameTagItem: a name, on a body that can keep it
// ============================================================================

/// `NameTagItem.interactLivingEntity@0-80`: a `CUSTOM_NAME` on the stack, a body whose type
/// `canSerialize`, a server call, and a live body — then the name is set, a `Mob` is made persistent,
/// and the tag is one `shrink(1)`. Short of all four the use is a `PASS` and takes nothing, which is
/// why the row's cost is the one number a client call never pays.
pub const fn name_tag_applies(has_custom_name: bool, can_serialize: bool, is_client_side: bool, alive: bool) -> bool {
    has_custom_name && can_serialize && !is_client_side && alive
}

// ============================================================================
// FoodOnAStickItem and ItemBasedSteering: one boost, and the nine hundred ticks it can last
// ============================================================================

/// `ItemBasedSteering.boost@19-43`: `boostTime = random.nextInt(841) + 140`. `MAX_BOOST_TIME` (`700`)
/// is a field `boost` never reads, so the band is `140..=980` and not `140..=700`.
pub const BOOST_MIN_TICKS: i32 = 140;
pub const BOOST_ROLL_BOUND: i32 = 841;

/// The boost a roll of the steered body's own random opens.
pub const fn boost_duration(roll: i32) -> i32 {
    BOOST_MIN_TICKS + roll
}

/// `boost@0-8`: a boost already running refuses, and that refusal is the whole gate the stick's `use`
/// reads before it spends a point of wear.
pub const fn boost_starts(boosting: bool) -> bool {
    !boosting
}

/// `tickBoost@0-30`: `if (boosting && ++boostTime > boostTimeTotal()) boosting = false` — the count
/// only climbs while it is boosting, and the boost ends the tick past its total.
pub fn boost_step(boosting: bool, boost_time: i32, total: i32) -> (bool, i32) {
    if !boosting { return (false, boost_time) }
    let next = boost_time + 1;
    (next <= total, next)
}

/// `boostFactor@0-32`: `1.0f + 1.15f * Mth.sin((boostTime / boostTimeTotal) * PI)`, and `1.0f` while
/// nothing is boosting — the one speed multiplier the stick's boost applies.
pub fn boost_factor(boosting: bool, boost_time: i32, total: i32) -> f32 {
    if !boosting { return 1.0 }
    let phase = boost_time as f32 / total as f32 * std::f32::consts::PI;
    1.0 + 1.15 * crate::math::sin(phase as f64)
}

// ============================================================================
// HoneycombItem: the waxed twin of a copper block
// ============================================================================

/// `HoneycombItem.getWaxed@0-35`: the waxed twin of a copper block, carrying the clicked state's
/// property values (`withPropertiesOf`). The pairing is derived — every waxed twin is `waxed_` plus
/// the un-waxed path, and the block table is the judge of which pairs exist — so the fifteen
/// weathering collections are not spelled here, and `WAX_OFF_BY_BLOCK` is this function's inverse.
pub fn waxed(state: StateId) -> Option<StateId> {
    let twin = format!("minecraft:waxed_{}", state.block().name());
    StateId::parse(&twin, |_| None).ok()?;
    let described = state.describe();
    let props = described.split_once('[').map(|(_, rest)| rest.trim_end_matches(']')).unwrap_or("");
    let pairs: Vec<(&str, &str)> = props.split(',').filter_map(|pair| pair.split_once('=')).collect();
    StateId::parse(&twin, |name| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| *value)).ok()
}

/// `HoneycombItem.useOn@44-53`: the waxed state is written at flag `11` — block update and clients,
/// without the neighbour shape pass waxing changes nothing in — and paid for by `shrink(1)`.
pub const WAX_SET_FLAGS: i32 = 11;

/// `lambda$useOn$0@80-139`: the other half of a double chest gets the same `BLOCK_CHANGE` game event
/// and the same `3003` level event, so waxing one box never leaves its neighbour un-waxed.
pub const fn waxes_second_half(chest_type_single: bool) -> bool {
    !chest_type_single
}

// ============================================================================
// KnowledgeBookItem: the recipe list, or a shouted error
// ============================================================================

/// `KnowledgeBookItem.use@0-183`, after the count is already taken (`consume(1)` at `@23-29`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookUse {
    /// No recipes on the stack (`@30-43`), or a key the recipe manager does not know, which logs and
    /// answers `FAIL` (`@143-158`).
    Fail,
    /// A client call awards nothing: the unlock is the server's (`@44-48`).
    Nothing,
    /// Every key resolved: the recipes are awarded and the use is a `SUCCESS`.
    Unlock,
}

pub const fn knowledge_book_use(has_recipes: bool, all_resolved: bool, is_client_side: bool) -> BookUse {
    if !has_recipes {
        BookUse::Fail
    } else if is_client_side {
        BookUse::Nothing
    } else if all_resolved {
        BookUse::Unlock
    } else {
        BookUse::Fail
    }
}

// ============================================================================
// DyeItem: one shrink, three bodies
// ============================================================================

/// `DyeItem.interactLivingEntity@0-104`: a live, un-sheared sheep whose colour is not the dye's takes
/// it. The `setColor` and the `shrink(1)` are both inside the server gate (`@79-94`) and the sound is
/// not, so a client call answers `SUCCESS` having taken nothing.
pub const fn dye_sheep(alive: bool, sheared: bool, dye_present: bool, same_colour: bool) -> bool {
    alive && !sheared && dye_present && !same_colour
}

/// `Wolf.mobInteract@47-105` / `Cat.mobInteract@15-87`: a tamed collar owned by the clicking player
/// takes a dye that is not already its colour. The sheep's `isAlive` is the body read here; a collar
/// has none.
pub const fn dye_collar(tame: bool, owned: bool, dye_present: bool, same_colour: bool) -> bool {
    tame && owned && dye_present && !same_colour
}

/// `DyeItem.tryApplyToSign@0-53`: the sign's `updateText` is the gate — a sign that refuses the colour
/// leaves the stack whole and the `DYE_USE` sound unplayed.
pub const fn dye_sign(dye_present: bool, accepted: bool) -> bool {
    dye_present && accepted
}

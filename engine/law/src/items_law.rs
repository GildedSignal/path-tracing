//! An item is a row.
//!
//! The four questions a caller asks of an item — how many fit in a slot, whether it wears, what
//! it does to a cell when used, whether it can be eaten — are four fields of one value. Today
//! they are four lookups in four files: `items::SlotStack` carries a bare `u32` for identity,
//! `elytra::GliderSlotStack` is a second spelling of the same row, `world::UseEffects` is keyed
//! by name string, and `mining::ToolRule` holds a per-tool table with nothing tying it to an
//! item. This file is that row.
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
//! plain field a caller sets.

use crate::basis::cell::StateId;
use crate::items::{Consumable, Stock};

/// What using an item on a cell does to that cell. Three answers, each one a rule the law
/// already holds, so the row never claims a use the law cannot perform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseOnCell {
    /// The item's own name is a registry block, so a use asks `place` for a state
    /// (`BlockItem.useOn`). Derived from the block table, never spelled a second time.
    Place,
    /// A bucket: `sim::use_bucket` replaces the fluid in the cell. Exactly the two fluids the
    /// law models (`BucketContent::Water`, `BucketContent::Lava`).
    Fluid,
    /// `Item.useOn` is not overridden: the cell is unchanged.
    Nothing,
}

/// One item: four questions, four fields.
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
}

/// The item rows the law can state today, each field traced to where it already lives.
///
/// Stack sizes: `16` for an ender pearl and `64` for an ordinary stack are the two the
/// inventory and merge witnesses in `items.rs` exercise; `1` is the absent-component value.
/// Wear: the elytra's `432` is `elytra::ELYTRA_MAX_DAMAGE`, witnessed at 429/430/431/432.
/// Edible: the seven `Consumable` constants below, with their saturation bit patterns.
const REGISTRY: &[(&str, ItemRow)] = &[
    ("minecraft:stone", ItemRow { max_stack_size: 64, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Place }),
    ("minecraft:ender_pearl", ItemRow { max_stack_size: 16, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing }),
    ("minecraft:elytra", ItemRow { max_stack_size: 1, max_damage: crate::elytra::ELYTRA_MAX_DAMAGE, consumable: None, use_on_cell: UseOnCell::Nothing }),
    ("minecraft:water_bucket", ItemRow { max_stack_size: 1, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Fluid }),
    ("minecraft:potion", ItemRow { max_stack_size: 1, max_damage: 0, consumable: Some(crate::items::POTION), use_on_cell: UseOnCell::Nothing }),
    ("minecraft:golden_carrot", ItemRow { max_stack_size: 64, max_damage: 0, consumable: Some(crate::items::GOLDEN_CARROT), use_on_cell: UseOnCell::Nothing }),
    ("minecraft:cooked_beef", ItemRow { max_stack_size: 64, max_damage: 0, consumable: Some(crate::items::COOKED_BEEF), use_on_cell: UseOnCell::Nothing }),
    ("minecraft:golden_apple", ItemRow { max_stack_size: 64, max_damage: 0, consumable: Some(crate::items::GOLDEN_APPLE), use_on_cell: UseOnCell::Nothing }),
    ("minecraft:dried_kelp", ItemRow { max_stack_size: 64, max_damage: 0, consumable: Some(crate::items::DRIED_KELP), use_on_cell: UseOnCell::Nothing }),
];

/// The row for an item, or `None` when the law states none.
pub fn row(item: &str) -> Option<ItemRow> {
    REGISTRY.iter().find(|(name, _)| *name == item).map(|(_, row)| *row)
}

/// What a use of `item` does to a cell, derived rather than stored: a registry block places,
/// the two modelled buckets move fluid, and everything else leaves the cell alone.
pub fn use_on_cell(item: &str) -> UseOnCell {
    if StateId::parse(item, |_| None).is_ok() {
        UseOnCell::Place
    } else if matches!(item, "minecraft:water_bucket" | "minecraft:lava_bucket") {
        UseOnCell::Fluid
    } else {
        UseOnCell::Nothing
    }
}

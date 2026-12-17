//! An item is a row: the four questions a caller asks — how many fit in a slot, whether it wears, what it
//! does to a cell, whether it can be eaten — are four fields of one value, where `items::SlotStack`,
//! `elytra::GliderSlotStack`, `world::UseEffects` and `mining::ToolRule` each hold one of them today.
//!
//! **A use is the fifth question, and it is three answers.** `own_hold_ticks` is
//! `Item.getUseDuration` where the item states its own clock, and a consumable's clock is its
//! `consume_ticks` (`getUseDuration@0-45` reads that first), so `ItemRow::hold_ticks` is the one
//! read. `cooldown` is the ticks a use puts the item's own group on, from the jar's two sources
//! (`InstrumentItem.use@52-69` passes the hold's length; `UseCooldown.ticks` is
//! `(int)(seconds * 20.0f)`). `use_cost` is what one use takes — a count, a wear, and the item a
//! spent stack becomes: `convertIntoRemainder` and `hurtAndConvertOnBreak` are that one field at the
//! row's two bands.
//!
//! **A use is a window and a hand.** `getUseDuration` opens the window, `ItemStack.use` runs the
//! item, and `applyAfterUseComponentSideEffects` moves the count it took and the `USE_REMAINDER` it
//! leaves (`after_use`). Everything a use *launches* stays where it lives — `projectiles.rs` the
//! throw, the bow's curve and the volley, `explosion.rs` the charge's blast — so these laws are the
//! two stacks a use moves, the cell it fills and the cooldown it leaves, never a second copy of a
//! body. Count and wear are one amount inside a band, `items::Stock`: `ItemRow::count` and
//! `ItemRow::wear` return the same type, `Stock::full` is `ItemStack.isFull` for a slot and the
//! durability read for a stack, and `elytra::next_damage_will_break` is that band read one point
//! early.
//!
//! **A row is data; a derivation is a function.** `ItemRow` has const builders and `REGISTRY` is one
//! line a row, grouped by the family that registers it; `use_on_cell` derives a block's answer from
//! the block table, `row` reads the sixteen dyes off one colour list, and a field is spelled only
//! where the item's own registration states it.
//!
//! **One mechanism, one file.** The lingering cloud is `world_entities::Cloud`, and `LINGERING_CLOUD` is
//! `Cloud::shrinking` — the same row the creeper's cloud is; the eye's flight is
//! `world_entities::EyeOfEnder` (`eye_target` reads its signal, and `eye_ends` and `eye_survives` are that
//! module's, re-exported); the leash's two thresholds and its attach rule are `population`'s; the scaled
//! duration is `world_entities::scaled_duration`. None of them is written here.
//!
//! **One rule still twice, and named:** `leash_pull` restates `population::pull` at `f64` widths where the
//! jar's `getBbWidth()` is a `float`, so the spring's copy is the faithful one and this one parts from it
//! where `f32` rounds; deleting it moves `leash_pull(4.8, 0.6, 0.6)` from `Close` to `Elastic`.
//!
//! **The tool rule scan is one table with two columns,** and it is `mining::evaluate_tool_rules`, not
//! this file: a rule's `matches` is block-tag membership, a tool item's `Tool` component is not in the
//! law at all, and a wrapper that ignored its own row would say the data lives here when it does not.
//! `tests/items_law_witness.rs` holds the property, over rows that split the two columns.
//!
//! **What the law does not hold, and does not claim:** a tool's `MAX_DAMAGE`, its rule table or a
//! caller for the scan, the frame's ring, the crystal's body (`crystal.rs`), the eye's throw
//! (`projectiles.rs`), the rod's line (`fishing.rs`; the retract's ladder is `retrieve_use`), the
//! debug stick's game-master edit (`handleInteraction` writes only for a player of
//! `canUseGameMasterBlocks`, which a survival use never is), a bundle's stacks, a map's 16384 colour
//! bytes, a book's recipes, the fifteen `WAXABLES` collections (`waxed` reads the twin off the block
//! table instead) and `LeashFenceKnotEntity`'s body. A row states the item's own answer and names the
//! gap; each family's section below carries the `Class.method@offset` its numbers were read from.
//!
//! **Eleven classes were one row and no law; they are five mechanisms and six gates.** The
//! mechanisms: a distance ladder is the leash's (`leash_pull`, `can_have_leash_attached`,
//! `lead_bind`), a rational capacity the bundle's (`Weight`, `bundle_max_amount_to_add`,
//! `bundle_insert`, `bundle_bar_width`), a square per scale the map's (`map_centre`, `map_rotation`,
//! `water_brightness`, `land_brightness`), a repeat count on a clock the brush's (`Brush::brush`,
//! `Brush::reset`, `brush_stroke`), and one boost window the steering's (`boost_duration`,
//! `boost_step`, and `mounts::boost_factor`, which the mount holds). The gates say one thing between
//! them: the item takes one and the body says yes — `lodestone_click`, `LodestoneTracker::tick`,
//! `name_tag_applies`, `knowledge_book_use`, `waxed`, `dye_sheep`/`dye_collar`/`dye_sign`.

use crate::basis::cell::StateId;
use crate::items::{Consumable, Stock};
use crate::projectiles as weapons;
use crate::world_entities::{Cloud, EyeOfEnder, CLOUD_LINGERING, CLOUD_RADIUS};
use crate::{Aabb, BlockPos, Vec3};

// ====================================================================================== the row

/// What using an item on a cell does to that cell. Five answers: two the law performs, one the
/// block table holds the twins of, one the frame holds, and the common one — the cell is unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseOnCell {
    /// The item's own name is a registry block, so a use asks `place` for a state
    /// (`BlockItem.useOn`). Derived from the block table, never spelled a second time.
    Place,
    /// A bucket: `sim::use_bucket` moves the cell's fluid in or out, in the two fluids the law
    /// models. A powder-snow bucket is a third content the law does not have, so it is not a row.
    Fluid,
    /// The cell becomes its waxed twin (`HoneycombItem.getWaxed`) for one `shrink(1)`
    /// (`useOn@40-41`); the pairing is the block table's, not a field of this row.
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
    /// The hold's own length: `addCooldown(stack, getUseDuration)`, the same
    /// `Mth.floor(useDuration * 20.0f)` `getUseDuration` returns (`InstrumentItem.use@52-69`).
    UseTicks,
    /// `USE_COOLDOWN.ticks` = `(int)(seconds * 20.0f)`: a number the item's registration states.
    Ticks(i32),
}

/// What one use takes from the stack: the count band, the wear band, and the item a spent stack
/// becomes.
///
/// Three rows' costs are conditional on what the use met, and they state the answer a survival use
/// gives: an empty bucket's fill is one of the three fluids' buckets, a glass bottle's fill is a
/// water potion or a dragon's breath, and a compass's lodestone click is `setInPlace` on a single
/// one and a `transmuteCopy` + `consume(1)` on a larger stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UseCost {
    /// `ItemStack.consume(1, …)` / `shrink(1)`: **0 or 1** — every use the jar makes takes one.
    pub count: i32,
    /// `hurtAndBreak(n, …)`: the wear one use takes. One class, two numbers: a pig's carrot on a
    /// stick takes `7` and a strider's fungus `1` (`Items.lambda$static$53`/`$54`), which is why
    /// this is a field and not a constant of the class.
    pub wear: i32,
    /// The item a spent stack becomes. `USE_REMAINDER.convertIntoRemainder` (a potion's glass
    /// bottle, a placed bucket's empty one) and `hurtAndConvertOnBreak`'s convert (an arrow on a
    /// stick's fishing rod) are this one answer read at the row's two bands.
    pub becomes: Option<&'static str>,
}

impl UseCost {
    /// The common use: one of the stack, no wear, no remainder.
    pub const ONE: Self = Self { count: 1, wear: 0, becomes: None };

    const fn keeping(self) -> Self { Self { count: 0, ..self } }
    const fn costing(self, wear: i32) -> Self { Self { wear, ..self } }
    const fn leaving(self, becomes: &'static str) -> Self { Self { becomes: Some(becomes), ..self } }
}

/// One item: the four questions, and the use's three answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemRow {
    /// `ItemStack.getMaxStackSize()`: the top of the count band. 26.2 makes this a data component
    /// and an ABSENT component means 1, not 64 (`items::SlotStack` doc).
    pub max_stack_size: i32,
    /// `MAX_DAMAGE`: the top of the wear band, and `0` when the item carries no band at all —
    /// "whether it wears" is `max_damage > 0`, not a second flag.
    pub max_damage: i32,
    /// `Consumable` + `FOOD`: present for anything with a consume duration. `has_food` is what
    /// separates a food from a drink, and `items::can_consume` gates only on the food.
    pub consumable: Option<Consumable>,
    /// What a use does to the cell it lands on.
    pub use_on_cell: UseOnCell,
    /// `Item.getUseDuration` where the item states it, `0` where it states none: a consumable's
    /// clock is its `consume_ticks`, so `hold_ticks` is the one read.
    pub own_hold_ticks: i32,
    /// The cooldown a use adds, and where its length comes from.
    pub cooldown: Cooldown,
    /// What one use takes from the stack.
    pub use_cost: UseCost,
}

/// A row's fields are its item's own registration; a builder states one of them.
impl ItemRow {
    /// A row that takes one of the stack and answers nothing else — the shape of six families.
    pub const fn new(max_stack_size: i32) -> Self {
        Self { max_stack_size, max_damage: 0, consumable: None, use_on_cell: UseOnCell::Nothing,
               own_hold_ticks: 0, cooldown: Cooldown::None, use_cost: UseCost::ONE }
    }

    /// The cell the use writes.
    pub const fn cell(self, use_on_cell: UseOnCell) -> Self { Self { use_on_cell, ..self } }
    /// The `Consumable` the row carries — a food or a drink.
    pub const fn consumable(self, consumable: Consumable) -> Self { Self { consumable: Some(consumable), ..self } }
    /// `MAX_DAMAGE`: the top of the wear band.
    pub const fn band(self, max_damage: i32) -> Self { Self { max_damage, ..self } }
    /// The item's own `getUseDuration`.
    pub const fn hold(self, ticks: i32) -> Self { Self { own_hold_ticks: ticks, ..self } }
    /// The cooldown a use adds.
    pub const fn cooldown(self, cooldown: Cooldown) -> Self { Self { cooldown, ..self } }
    /// A use that takes nothing of the stack (`UseCost::NOTHING`).
    pub const fn keeps(self) -> Self { Self { use_cost: self.use_cost.keeping(), ..self } }
    /// The `hurtAndBreak` points one use spends.
    pub const fn costing(self, wear: i32) -> Self { Self { use_cost: self.use_cost.costing(wear), ..self } }
    /// The item a spent stack becomes.
    pub const fn leaving(self, item: &'static str) -> Self { Self { use_cost: self.use_cost.leaving(item), ..self } }

    /// The slot band: `0..=max_stack_size`, the `Stock` a `SlotStack` holds.
    pub const fn count(self, amount: i32) -> Stock { Stock::new(amount, 0, self.max_stack_size) }

    /// The wear band: `0..=max_damage`, the same `Stock` a `GliderSlotStack` holds. `hi == 0` means
    /// no band, so the stack never fills and never breaks.
    pub const fn wear(self, damage: i32) -> Stock { Stock::new(damage, 0, self.max_damage) }

    /// "Whether it wears": the band has room in it.
    pub const fn wears(self) -> bool { self.max_damage > 0 }

    /// "Whether it can be eaten": a `Consumable` with `FOOD` behind it. A potion has a `Consumable`
    /// and is not edible, and `can_consume` says a drink is always allowed.
    pub const fn edible(self) -> bool { matches!(self.consumable, Some(item) if item.has_food) }

    /// "How many fit in a slot": `ItemStack.isStackable`, the same `hi > 1` that
    /// `items::SlotStack::accepts` reads before it will merge.
    pub const fn stackable(self) -> bool { self.max_stack_size > 1 }

    /// `Item.getUseDuration`: the ticks a hold lasts, and `0` for an item that holds no use. The
    /// ender eye starts a use whose duration is literally `0` (`getUseDuration@0-1`).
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

// ==================================================================================== the table

/// The sixteen `DyeItem` ids are one row: 26.2 registers the dye from a `ColorCollection`, and there
/// is no plain `minecraft:dye`, so the colour is the id's argument and not a field of the law. Each
/// colour is one `shrink(1)` on a sheep, a sign or a cauldron (`DyeItem.interactLivingEntity@0-104`).
const DYE: ItemRow = ItemRow::new(64);

/// `DyeColor.<clinit>`'s order, which is the order the registries are built in.
const DYE_IDS: [&str; 16] = [
    "minecraft:white_dye", "minecraft:orange_dye", "minecraft:magenta_dye", "minecraft:light_blue_dye",
    "minecraft:yellow_dye", "minecraft:lime_dye", "minecraft:pink_dye", "minecraft:gray_dye",
    "minecraft:light_gray_dye", "minecraft:cyan_dye", "minecraft:purple_dye", "minecraft:blue_dye",
    "minecraft:brown_dye", "minecraft:green_dye", "minecraft:red_dye", "minecraft:black_dye",
];

/// The item rows the law can state today, each field traced to where it already lives.
///
/// Stack sizes: `16` for an ender pearl and `64` for an ordinary stack are the two the inventory and
/// merge witnesses in `items.rs` exercise; `1` is the absent-component value. Wear: the elytra's
/// `432` is `elytra::ELYTRA_MAX_DAMAGE`, the brush's `64` and the rods' `25`/`100`/`64` are their
/// `durability(…)`. Every number here was read off 26.2's `Items.<clinit>` and the item class beside
/// it, not off an older version's memory — the filled map stacks to `64`, the bucket to `16`, and
/// the pig's stick wears `7` a boost. A use's cost: `BlockItem.place@265`, `EnderpearlItem.use@96`,
/// `EndCrystalItem.useOn@215-219`, `HoneycombItem.useOn@40-41`,
/// `EnderEyeItem.useOn@105-109`/`use@230-232`, `KnowledgeBookItem.use@25-27`, `NameTagItem@69-70`,
/// `DyeItem@93-94`, `BrushItem.onUseTick@316-321`, `FoodOnAStickItem.use`,
/// `BucketItem@210`/`PotionItem@105-111` (`createFilledResult`).
const REGISTRY: &[(&str, ItemRow)] = &[
    ("minecraft:stone", ItemRow::new(64).cell(UseOnCell::Place)),
    ("minecraft:ender_pearl", ItemRow::new(16).cooldown(Cooldown::Ticks(crate::pearl::PEARL_COOLDOWN_TICKS))),
    ("minecraft:elytra", ItemRow::new(1).band(crate::elytra::ELYTRA_MAX_DAMAGE).keeps()),
    ("minecraft:water_bucket", ItemRow::new(1).cell(UseOnCell::Fluid).leaving("minecraft:bucket")),
    ("minecraft:bucket", ItemRow::new(16).cell(UseOnCell::Fluid)),
    ("minecraft:potion", ItemRow::new(1).consumable(crate::items::POTION).leaving(GLASS_BOTTLE)),
    ("minecraft:golden_carrot", ItemRow::new(64).consumable(crate::items::GOLDEN_CARROT)),
    ("minecraft:cooked_beef", ItemRow::new(64).consumable(crate::items::COOKED_BEEF)),
    ("minecraft:golden_apple", ItemRow::new(64).consumable(crate::items::GOLDEN_APPLE)),
    ("minecraft:dried_kelp", ItemRow::new(64).consumable(crate::items::DRIED_KELP)),
    // The two weapons that hold a draw: damageable, so `ItemStack.isStackable` gives them one a slot,
    // and `getUseDuration` opens the draw for the whole `72000`. A release takes nothing from the
    // weapon's own stack but its point of wear; the arrow it spends comes off the quiver, which is
    // `bow_shot`'s `ammo` and `crossbow_volley`'s, not this row's count.
    ("minecraft:bow", ItemRow::new(1).band(weapons::BOW_DURABILITY).hold(HELD_USE_TICKS).keeps().costing(1)),
    ("minecraft:crossbow", ItemRow::new(1).band(weapons::CROSSBOW_DURABILITY).hold(HELD_USE_TICKS).keeps().costing(1)),
    // The throwables' `stacksTo` columns are the numbers `projectiles` already carries on each row:
    // `16` for the egg and the snowball, `1` for the two potions, the absent `64` for the bottle and
    // the charge. Each use spends one of the stack; only the charge adds a cooldown, its `0.5f`.
    ("minecraft:egg", ItemRow::new(weapons::EGG.stack_size)),
    ("minecraft:snowball", ItemRow::new(weapons::SNOWBALL.stack_size)),
    ("minecraft:experience_bottle", ItemRow::new(weapons::EXPERIENCE_BOTTLE.stack_size)),
    ("minecraft:splash_potion", ItemRow::new(weapons::SPLASH_POTION.stack_size)),
    ("minecraft:lingering_potion", ItemRow::new(weapons::LINGERING_POTION.stack_size)),
    ("minecraft:wind_charge", ItemRow::new(weapons::WIND_CHARGE.stack_size).cooldown(Cooldown::Ticks(WIND_CHARGE_COOLDOWN_TICKS))),
    // The two cell writers that are neither a block nor a bucket, and the bottle a potion leaves.
    ("minecraft:honeycomb", ItemRow::new(64).cell(UseOnCell::Wax)),
    ("minecraft:ender_eye", ItemRow::new(64).cell(UseOnCell::Eye)),
    ("minecraft:glass_bottle", ItemRow::new(64)),
    // The item whose use spawns a body, the lead that ties one, and the four that hold.
    ("minecraft:end_crystal", ItemRow::new(64)),
    ("minecraft:lead", ItemRow::new(64).keeps()),
    ("minecraft:brush", ItemRow::new(1).band(64).hold(200).keeps().costing(1)),
    ("minecraft:bundle", ItemRow::new(1).hold(200).keeps()),
    ("minecraft:goat_horn", ItemRow::new(1).hold(140).keeps().cooldown(Cooldown::UseTicks)),
    ("minecraft:spyglass", ItemRow::new(1).hold(1200).keeps()),
    // The arrows on sticks, whose wear a boost spends and whose break hands back a rod.
    ("minecraft:carrot_on_a_stick", ItemRow::new(1).band(25).keeps().costing(7).leaving("minecraft:fishing_rod")),
    ("minecraft:warped_fungus_on_a_stick", ItemRow::new(1).band(100).keeps().costing(1).leaving("minecraft:fishing_rod")),
    ("minecraft:fishing_rod", ItemRow::new(1).band(FISHING_ROD_MAX_DAMAGE).keeps()),
    // The stack the use writes: a map made, a map marked, a tracker set, a name given.
    ("minecraft:map", ItemRow::new(64).leaving("minecraft:filled_map")),
    ("minecraft:filled_map", ItemRow::new(64).keeps()),
    ("minecraft:compass", ItemRow::new(64).keeps()),
    ("minecraft:name_tag", ItemRow::new(64)),
    // The stat, the GUI packet and the game-master edit: no world law, and no item taken but where the
    // jar takes one (`consume(1)` in `KnowledgeBookItem.use`).
    ("minecraft:debug_stick", ItemRow::new(1).keeps()),
    ("minecraft:knowledge_book", ItemRow::new(1)),
    ("minecraft:writable_book", ItemRow::new(1).keeps()),
    ("minecraft:written_book", ItemRow::new(16).keeps()),
];

/// The row for an item, or `None` when the law states none.
pub fn row(item: &str) -> Option<ItemRow> {
    if DYE_IDS.contains(&item) {
        return Some(DYE);
    }
    REGISTRY.iter().find(|(name, _)| *name == item).map(|(_, row)| *row)
}

/// Every name the registry states a row for, in written order — so a witness can hold the data table
/// and the registry to the same set instead of reading one of them twice.
pub fn names() -> impl Iterator<Item = &'static str> { REGISTRY.iter().map(|(name, _)| *name).chain(DYE_IDS) }

/// What a use of `item` does to a cell, derived where the law can derive it and named where the
/// answer is the item's own identity: a registry block places (`StateId::parse` over the block
/// table), the three bucket ids move fluid, the honeycomb waxes, the ender eye fills a frame, and
/// everything else leaves the cell alone. The witness holds every row to this, so a row cannot claim
/// a cell write the derivation does not give it.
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

// =================================================================== the use: window and hand

/// `Item.getUseDuration @0-45`: `72000` for a `BLOCKS_ATTACKS` or `KINETIC_WEAPON` row, so a bow or a
/// crossbow ends its use on a release and never on the countdown — `LivingEntity.updateUsingItem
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
/// untouched; a stack of exactly the count the use took (`held <= taken`) becomes the remainder; a
/// longer one shrinks and the remainder is added to the inventory or dropped.
pub const fn after_use(held: i32, taken: i32, remainder: Option<Remainder>, has_infinite_materials: bool) -> Hand {
    if has_infinite_materials {
        return Hand::Untouched;
    }
    match remainder {
        Some(_) if held <= taken => Hand::Replaced,
        _ => Hand::Shrinks { remaining: held - taken },
    }
}

// ============================================================================== consumable emit

/// `Consumable.shouldEmitParticlesAndSounds @0-45`: the use-tick emit's gate — the ticks the use has
/// run (`consumeTicks - remaining`) past `(int)(consumeTicks * 0.21875f)`, and the remaining count a
/// multiple of four. Both read the pre-decrement remaining: `LivingEntity.updateUsingItem @0-48`
/// calls `ItemStack.onUseTick` before it spends the tick.
pub fn should_emit_particles_and_sounds(consume_ticks: i32, remaining: i32) -> bool {
    let elapsed = consume_ticks - remaining;
    let threshold = (consume_ticks as f32 * 0.21875f32) as i32;
    elapsed > threshold && remaining % 4 == 0
}

/// The draws one `Consumable.emitParticlesAndSounds @0-141` takes from the entity's random:
/// `nextBoolean`, the float `triangle(1.0f, 0.2f)` (two `nextFloat`), `Mth.randomBetween(0.9f, 1.0f)`,
/// then `LivingEntity.spawnItemParticles`' four `nextFloat` a particle. The particle loop is gated on
/// `hasConsumeParticles`, which the law's `items::Consumable` does not carry; it is modelled as
/// always on — bread is the only consumable the corpus exercises. The trailing `playSound` draws
/// from the level's sound-seed source, which no trace line tracks.
pub fn emit_particles_and_sounds_draws(rng: &mut crate::math::JavaRandom, particles: i32) {
    rng.next_boolean();
    rng.next_float();
    rng.next_float();
    rng.next_float();
    for _ in 0..particles {
        for _ in 0..4 {
            rng.next_float();
        }
    }
}

/// `Consumable.onConsume @0-16` into the `ConsumableListener` stream: the completion emit (sixteen
/// particles) and then `FoodProperties.onConsume @0-108`'s two sounds off the same random — the eat
/// sound's `triangle(1.0f, 0.4f)` and the player burp's `Mth.randomBetween(0.9f, 1.0f)`, the burp
/// gated on the stack carrying a food component.
pub fn consume_completion_draws(rng: &mut crate::math::JavaRandom, has_food: bool) {
    emit_particles_and_sounds_draws(rng, 16);
    if has_food {
        rng.next_float();
        rng.next_float();
        rng.next_float();
    }
}

// ========================================================================================= bow

/// The two stacks one release moves and the shot between them: the curve is
/// `projectiles::bow_power_for_time`, the arrow spend `projectiles::ammo_use`, the wear
/// `projectiles::weapon_durability_use`, and `releaseUsing` is where they meet.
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

/// `BowItem.releaseUsing @0-196`: with a projectile in hand and a power of at least `0.1` the release
/// fires — `f = getPowerForTime(72000 - time_left)`, `shoot(..., f * 3.0f, 1.0f, f == 1.0f)`, then the
/// bow wears one point and the ammo one arrow. `None` is the `false` it returns: no projectile, or a
/// draw under three ticks (the curve is `0.07` at two and `0.1075` at three).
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

// ===================================================================================== crossbow

/// `data/minecraft/enchantment/multishot.json`: `projectile_spread add 10.0`.
pub const MULTISHOT_SPREAD_DEGREES: f32 = 10.0;

/// One `performShooting`: the speed the loaded ammo shoots at, how many projectiles it makes, the ammo
/// they cost, the wear the crossbow takes, and the fan in spawn order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volley {
    pub power: f32,
    pub count: i32,
    pub ammo: i32,
    pub wear: i32,
    pub fan: [f32; 3],
}

/// `CrossbowItem.performShooting @0-111` with `getShootingPower @0-15`, `getDurabilityUse @0-15`,
/// `ProjectileWeaponItem.useAmmo @0-123` and `draw`'s `processProjectileCount`: `1.6f` for a firework
/// rocket and `3.15f` for an arrow; the Multishot copies are `INTANGIBLE_PROJECTILE` copies, so three
/// arrows cost one arrow and one point, while a firework costs three points. `shoot @0-200` fans them
/// by `f1 = 2f / (size - 1)` around `0`.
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

/// `Entity.calculateViewVector @0-67` — the aim `CrossbowItem.shootProjectile @91-148` turns by the
/// fan quaternion (the identity at one projectile's zero angle: joml's `transform` has no identity
/// shortcut, but a zero vector part leaves every non-zero component exact) and fires through plain
/// `Projectile.shoot`: the table cos/sin of `-yaw * 0.017453292f` and `pitch * 0.017453292f` — float
/// ops, the negated yaw looked up at the mirrored index — multiplied in float. The components stay
/// floats: `toVector3f` and `shoot`'s widening are exact round-trips.
pub fn calculate_view_vector(pitch: f32, yaw: f32) -> (f32, f32, f32) {
    let p = pitch * 0.017453292f32;
    let y = -yaw * 0.017453292f32;
    let cy = crate::math::cos(y as f64);
    let sy = crate::math::sin(y as f64);
    let cp = crate::math::cos(p as f64);
    let sp = crate::math::sin(p as f64);
    (sy * cp, -sp, cy * cp)
}

// =================================================================================== ender eye

/// `EnderEyeItem.use @99-118`: `findNearestMapStructure(StructureTags.EYE_OF_ENDER_LOCATED,
/// blockPosition, 100, false)` — the stronghold search, and the reason a throw with no structure in
/// range answers `CONSUME` having taken nothing.
pub const EYE_STRUCTURE_RADIUS: i32 = 100;

/// `EnderEyeItem.useOn @17-48`: a frame that already holds its eye answers `PASS`.
pub const fn frame_takes_eye(has_eye: bool) -> bool { !has_eye }

/// `EnderEyeItem.useOn @86-118`: the frame's eye set, on the state the row already holds —
/// `Block.pushEntitiesUp` comes first so a body standing in the frame is lifted, not trapped.
pub fn eye_in_frame(state: StateId) -> StateId { state.with_bool("eye", true) }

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
/// blocks of it horizontally and eight above where it was thrown. The flight is
/// `world_entities::EyeOfEnder`, so this reads its signal rather than computing a second heading; its
/// step is `world_entities::eye_delta` and its life `world_entities::EYE_LIFE`.
pub fn eye_target(from: Vec3, to: Vec3) -> Vec3 { EyeOfEnder::signal_to(from, to, false).target }

/// `EnderEyeItem.use @155-166`: `Mth.lerp(level.random.nextFloat(), 0.33f, 0.5f)` — one draw on the
/// level's random, before the eye's own.
pub fn eye_sound_pitch(draw: f32) -> f32 { 0.33f32 + draw * (0.5f32 - 0.33f32) }

/// `EyeOfEnder.signalTo@80-91`: `surviveAfterDeath = random.nextInt(5) > 0`, four times in five leaving
/// the eye on the ground when its flight ends. The predicate is the entity's own; this is the name the item
/// row calls it by, not a second copy of it.
pub use crate::world_entities::eye_survives_roll as eye_survives;

/// `EyeOfEnder.tick@108-114`: `life++`, and past eighty the eye either drops itself as an `ItemEntity`
/// (surviving) or bursts (`levelEvent(2003)`). The test is the entity's own.
pub use crate::world_entities::eye_ends;

// ================================================================================ end crystal

/// `EndCrystalItem.useOn @17-42`: the crystal stands on obsidian or bedrock and nothing else.
pub fn crystal_base_ok(block: &str) -> bool { matches!(block, "minecraft:obsidian" | "minecraft:bedrock") }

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

// ======================================================================== bottle and potion

/// `BottleItem.use @0-151`: the dragon's cloud — the first living `AreaEffectCloud` in
/// `boundingBox.inflate(2)` whose owner is an `EnderDragon`. The bottle takes `0.5` of its radius and
/// the hand becomes a dragon's breath.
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

/// `PotionItem.useOn @0-238`: a water potion on a `#convertable_to_mud` block, clicked on any face but
/// the block's bottom (`getClickedFace() != Direction.DOWN`, so mud is never made underfoot), sets the
/// cell to `minecraft:mud` and leaves a glass bottle in the hand through `createFilledResult`.
pub const fn potion_makes_mud(clicked_bottom: bool, convertable: bool, is_water: bool) -> bool {
    !clicked_bottom && convertable && is_water
}

// ================================================================================= wind charge

/// `Items.<clinit> @15061`: `useCooldown(0.5f)` — the charge is the only row of the throwable family
/// with a cooldown, ten ticks by `UseCooldown.ticks`' truncation. The seconds are the throwable row's
/// own field, so `projectiles::WIND_CHARGE` states them once and the ticks are its `use_cooldown_ticks`.
pub const WIND_CHARGE_COOLDOWN_SECONDS: f32 = weapons::WIND_CHARGE.cooldown_seconds;
pub const WIND_CHARGE_COOLDOWN_TICKS: i32 = weapons::use_cooldown_ticks(WIND_CHARGE_COOLDOWN_SECONDS);

/// `AbstractWindCharge.shoot(DDDFF) @0`: the override returns at once, so a player's throw spends none
/// of the six `nextDouble` a `Projectile.shoot` takes for its spread — the charge's own random is
/// still where its constructor left it when its first tick runs, and its sound plays after the spawn
/// (`WindChargeItem.use @40-80`), the reverse of the other five rows. Not stated here: the charge's
/// initial velocity — `lambda$use$0 @0-30` builds `new WindCharge(player, level, x, eyeY, z)` and the
/// `(EntityType, Entity, Level, DDD)` constructor chain in `AbstractHurtingProjectile` was not read;
/// the spawn point is `projectiles::throw_spawn` and the velocity is still that chain's.
pub const WIND_CHARGE_SPREAD_DRAWS: usize = 0;

// ================================================================================= fishing rod

/// `Items.<clinit>`: `durability(64)` on the rod — one point a retract, and none for a cast. The row
/// is `fishing::ROD_MAX_DAMAGE` read, not a second spelling of the 64.
pub const FISHING_ROD_MAX_DAMAGE: i32 = crate::fishing::ROD_MAX_DAMAGE;

/// `FishingRodItem.use @7-95`: with a hook out the use retracts it — `hurtAndBreak(retrieve(stack))`
/// — and otherwise casts one through `spawnProjectile` for `ITEM_USED`. The rod states no
/// `UseCooldown`, so `ServerPlayerGameMode.useItem @14-28` never turns the second press aside.
pub const fn rod_retracts(has_hook: bool) -> bool { has_hook }

/// `FishingHook.retrieve@0-437`: the durability a retract costs, as the jar's first-match ladder — a
/// stopped hook `0`, a hooked item `3`, any other hooked body `5`, a bite `1`, a hook resting on the
/// ground `2`, and `0` for an empty retract. The order is the table's; a bite outranks the ground.
pub fn retrieve_use(stop: bool, item_entity: bool, entity: bool, nibble: bool, on_ground: bool) -> i32 {
    let ladder = [(item_entity, 3), (entity, 5), (nibble, 1), (on_ground, 2)];
    if stop { 0 } else { ladder.iter().find(|(held, _)| *held).map_or(0, |(_, wear)| *wear) }
}

// ================================================================================= firework rocket

/// `FireworkRocketItem.useOn @10-24`: a player already fall-flying answers `PASS` — a standing player
/// places the rocket, and the flying player's own rocket is `projectiles::firework_use`. The census
/// names this row (`port.map.tsv`: `FireworkRocketItem`), so the gate stays beside the item.
pub const fn firework_places(is_fall_flying: bool) -> bool { !is_fall_flying }

// =========================================================================== the lingering cloud

/// `ThrownLingeringPotion.onHitAsPotion@55-97`: the cloud a lingering potion leaves. It differs from the
/// creeper's only in `setRadius(3.0f)` and `setDuration(600)`, so it is [`Cloud::shrinking`]'s row with
/// those two numbers and nothing of its own. The cloud's clocks are `world_entities`'s.
pub const LINGERING_CLOUD: Cloud = Cloud::shrinking(CLOUD_RADIUS, CLOUD_LINGERING);

/// `Items.<clinit> @16538-16559`: `potionDurationScale 0.25f` on the lingering row — the cloud's
/// scale, not the throw's, and the `scale` of `world_entities::scaled_duration`
/// (`MobEffectInstance.withScaledDuration`: `max(floor(duration * scale), 1)`).
pub const LINGERING_DURATION_SCALE: f32 = 0.25;

// ========================================================================================= leash

/// `Leashable.leashSnapDistance@0-3` and `leashElasticDistance@0-3`: twelve breaks a lead, six pulls. The
/// spring's own row is `population`'s, so these are its constants under the names the item row reads them by.
/// `Leashable.leashableInArea@0-60` is `AABB.ofSize(pos, 32, 32, 32)`, the box a fence's click sweeps.
pub use crate::population::LEASH_TOO_FAR_DIST as LEASH_SNAP_DISTANCE;
pub use crate::population::LEASH_ELASTIC_DIST as LEASH_ELASTIC_DISTANCE;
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
    let slack = LEASH_ELASTIC_DISTANCE - holder_width - leashed_width;
    if distance > LEASH_SNAP_DISTANCE { LeashPull::Snap }
    else if distance > slack { LeashPull::Elastic }
    else { LeashPull::Close }
}

/// `Leashable.canHaveALeashAttachedTo@0-32`: `e != this && leashDistanceTo(e) <= 12 && canBeLeashed()`.
/// The rule is the spring's (`population::can_attach_to`); a knot is never the body it ties, so the
/// `e != this` term is passed as false here and nowhere else.
pub const fn can_have_leash_attached(distance: f64, may_be_leashed: bool) -> bool {
    crate::population::can_attach_to(false, distance, may_be_leashed)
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

// ======================================================================================= compass

/// The `LODESTONE_TRACKER` component: the `GlobalPos` a compass points at, and whether it is still
/// tracked. 26.2's `CompassItem` has no spawn-point logic, so this record is the compass's whole state
/// and `RECOVERY_COMPASS` is a plain `Item`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LodestoneTracker {
    /// `target`: the lodestone's dimension and cell, once a click locked one.
    pub target: Option<(&'static str, BlockPos)>,
    /// `tracked`: a compass whose lodestone is gone keeps its place with the target cleared.
    pub tracked: bool,
}

impl LodestoneTracker {
    /// `LodestoneTracker.tick@0-89`: an untracked tracker, one with no target, and a target in another
    /// dimension all stand; a target outside the world's bounds or on a cell whose POI is no lodestone
    /// becomes `(empty, tracked)`. No RNG.
    pub fn tick(self, dimension: &str, in_world_bounds: bool, lodestone: bool) -> Self {
        let gone = !in_world_bounds || !lodestone;
        match self.target {
            Some((at, _)) if self.tracked && at == dimension && gone => Self { target: None, tracked: true },
            _ => self,
        }
    }
}

/// `Blocks.LODESTONE`: the one block `CompassItem.useOn@10-21` reads before it locks anything.
pub const LODESTONE_BLOCK: &str = "minecraft:lodestone";

/// What a click on a lodestone does to the compass in hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LodestoneClick {
    /// `hasInfiniteMaterials || getCount() == 1` (`CompassItem.useOn@50-72`): the tracker is set on the
    /// stack itself and nothing is taken — the row's `count: 0`.
    InPlace,
    /// Otherwise `transmuteCopy(Items.COMPASS, 1)` then `consume(1, …)` (`@114-130`): one compass of the
    /// stack becomes one compass with the tracker, so the row's remainder is a compass.
    Transmute,
}

pub const fn lodestone_click(has_infinite_materials: bool, count: i32) -> LodestoneClick {
    if has_infinite_materials || count == 1 { LodestoneClick::InPlace } else { LodestoneClick::Transmute }
}

// =========================================================================================== map

/// `MapItemSavedData.createFresh@0-88`: the square is `128 * (1 << scale)` cells wide, and a map zooms
/// by one scale at a time up to `4` (`scaled@14-23`, `Mth.clamp(scale + 1, 0, 4)`). `i = 128 << scale`,
/// `j = floor((x + 64) / i)`, centre `j * i + i / 2 - 64` on each axis — the square the map draws, which
/// is not the point the map was made at.
pub const MAP_SIDE: i32 = 128;
pub const MAP_SCALE_MAX: i8 = 4;

pub const fn map_side(scale: i8) -> i32 { MAP_SIDE * (1 << scale) }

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

/// `isInsideMap@0-40`: `x >= -63 && z >= -63 && x <= 63 && z <= 63` — the map's own box, which is
/// [`banner_in_reach`]'s square read off the same `63`.
pub const fn inside_map(x: f32, z: f32) -> bool { banner_in_reach(x as f64, z as f64) }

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

/// `MapItem.update@755-824`: over water `f = t * 0.1 + ((o + p) & 1) * 0.2`, `t` being the fluid depth
/// over the square's cells — `f < 0.5` is high, `f > 0.9` low, the band between is normal.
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

// ========================================================================================= brush

/// `BrushItem.onUseTick@65-96`: the stroke is `i = getUseDuration - remaining + 1`, and only
/// `i % 10 == 5` touches the block — a brush ticks every tick and brushes every tenth.
pub const BRUSH_STROKE_PERIOD: i32 = 10;
pub const BRUSH_STROKE_PHASE: i32 = 5;
/// `BrushableBlockEntity`'s three: one stroke per ten ticks, the count decaying after forty, and ten
/// strokes to break the block. The two-tick re-arm is `BrushableBlock.TICK_DELAY`, read off the block's own
/// row rather than spelled again.
pub const BRUSH_COOLDOWN_TICKS: i64 = 10;
pub const BRUSH_RESET_TICKS: i64 = 40;
pub const REQUIRED_BRUSHES: i32 = 10;
pub const BRUSH_RESET_PERIOD: i64 = 4;
pub const BRUSH_TICK_DELAY: i32 = crate::block_hooks::BRUSHABLE_TICK_DELAY as i32;

/// `onUseTick@0-25`: a use past its end, or one held by anything but a player, releases the item.
pub const fn brush_holds(remaining: i32) -> bool { remaining >= 0 }

/// `onUseTick@65-76`: the stroke's index in the hold, and `i % 10 == 5` at `@78-92`.
pub const fn brush_elapsed(duration: i32, remaining: i32) -> i32 { duration - remaining + 1 }

pub const fn brush_stroke(elapsed: i32) -> bool { elapsed % BRUSH_STROKE_PERIOD == BRUSH_STROKE_PHASE }

/// `BrushableBlockEntity.getCompletionState@0-31`: four `DUSTED` stages, which is the three thresholds
/// `0`, `3` and `6` counted — `0` at no brushes, and one more a stage as each is reached.
pub const fn brush_stage(count: i32) -> i32 { (count > 0) as i32 + (count >= 3) as i32 + (count >= 6) as i32 }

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
    /// re-arms for four; at zero both clocks are cleared. `Some(stage)` is a `DUSTED` write, and only
    /// when the stage moved.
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

// ======================================================================================== bundle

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

    /// `Fraction.add` / `subtract` / `multiplyBy` / `divideBy` / `intValue`, in that order below.
    pub fn add(self, other: Self) -> Self {
        Self::new(self.numerator * other.denominator + other.numerator * self.denominator, self.denominator * other.denominator)
    }

    pub fn subtract(self, other: Self) -> Self { self.add(Self::new(-other.numerator, other.denominator)) }

    pub fn multiply_by(self, times: i64) -> Self { Self::new(self.numerator * times, self.denominator) }

    /// `None` where the jar throws instead.
    pub fn divide_by(self, other: Self) -> Option<Self> {
        (other.numerator != 0).then(|| Self::new(self.numerator * other.denominator, self.denominator * other.numerator))
    }

    /// Truncated toward zero.
    pub fn int_value(self) -> i64 { self.numerator / self.denominator }

    /// `Mth.mulAndTruncate`: `getNumerator() * factor / getDenominator()`.
    pub fn mul_truncate(self, factor: i64) -> i64 { self.numerator * factor / self.denominator }

    pub const fn at_least_one(self) -> bool { self.numerator >= self.denominator }
}

/// `BundleContents.<clinit>@68-83`: an empty bundle inside a bundle weighs `1/16`, and a body that
/// carries bees weighs one whatever its stack size (`getWeight@32-63`). `getWeight@64-77` is
/// `1 / getMaxStackSize()`, so 64 of a 64-stack fills the bundle and one bee item fills it alone.
pub const BUNDLE_IN_BUNDLE_WEIGHT: Weight = Weight::new(1, 16);
pub const BEEHIVE_WEIGHT: Weight = Weight::ONE;

pub const fn bundle_unit_weight(max_stack_size: i32) -> Weight { Weight::new(1, max_stack_size as i64) }

/// `computeContentWeight@0-94`: the sum of `weight * count` over the contents.
pub fn bundle_content_weight(entries: &[(Weight, i32)]) -> Weight {
    entries.iter().fold(Weight::ZERO, |total, (unit, count)| total.add(unit.multiply_by(i64::from(*count))))
}

/// `Mutable.getMaxAmountToAdd@0-23`: `max(0, (ONE - weight).divideBy(unit).intValue())` — how many of an
/// item of that unit weight still fit. `tryInsert@0-160`'s arithmetic is `bundle_insert`: of `count`
/// offered, how many went in, and the weight after.
pub fn bundle_max_amount_to_add(weight: Weight, unit: Weight) -> i32 {
    let room = Weight::ONE.subtract(weight).divide_by(unit).map(Weight::int_value).unwrap_or(0);
    room.max(0) as i32
}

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
pub fn bundle_bar_width(weight: Weight) -> i32 { (1 + weight.mul_truncate(12)).min(13) as i32 }

pub const fn bundle_bar_visible(weight: Weight) -> bool { weight.numerator > 0 }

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

// ===================================================================================== name tag

/// `NameTagItem.interactLivingEntity@0-80`: a `CUSTOM_NAME` on the stack, a body whose type
/// `canSerialize`, a server call, and a live body — then the name is set, a `Mob` is made persistent,
/// and the tag is one `shrink(1)`. Short of all four the use is a `PASS` and takes nothing, which is
/// why the row's cost is the one number a client call never pays.
pub const fn name_tag_applies(has_custom_name: bool, can_serialize: bool, is_client_side: bool, alive: bool) -> bool {
    has_custom_name && can_serialize && !is_client_side && alive
}

// ===================================================================================== steering

/// `ItemBasedSteering.boost@19-43`: `boostTime = random.nextInt(841) + 140`. `MAX_BOOST_TIME` (`700`)
/// is a field `boost` never reads, so the band is `140..=980` and not `140..=700`.
pub const BOOST_MIN_TICKS: i32 = 140;
pub const BOOST_ROLL_BOUND: i32 = 841;

/// The boost a roll of the steered body's own random opens.
pub const fn boost_duration(roll: i32) -> i32 { BOOST_MIN_TICKS + roll }

/// `boost@0-8`: a boost already running refuses, and that refusal is the whole gate the stick's `use`
/// reads before it spends a point of wear.
pub const fn boost_starts(boosting: bool) -> bool { !boosting }

/// `tickBoost@0-30`: `if (boosting && ++boostTime > boostTimeTotal()) boosting = false` — the count
/// only climbs while it is boosting, and the boost ends the tick past its total.
pub fn boost_step(boosting: bool, boost_time: i32, total: i32) -> (bool, i32) {
    if !boosting { return (false, boost_time) }
    let next = boost_time + 1;
    (next <= total, next)
}

// The third steer read, `boostFactor@0-32`, is `mounts::boost_factor` — the mount is where
// `ItemBasedSteering`'s state lives and `tests/jar.rs` holds it to the jar's rows, so this file does
// not spell the sine twice.

// ===================================================================================== honeycomb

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
pub const fn waxes_second_half(chest_type_single: bool) -> bool { !chest_type_single }

// =============================================================================== knowledge book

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

// =========================================================================================== dye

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
pub const fn dye_sign(dye_present: bool, accepted: bool) -> bool { dye_present && accepted }

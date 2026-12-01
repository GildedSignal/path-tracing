//! Core L2-resident types for `engine/hyper`.
//! Every quantity lives in the form where its change is an addition (ES Thesis #3):
//! counts/ticks are linear integers, survival probabilities live in `log` space,
//! and applicability/effect classes live in fixed-width bitboards.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TagId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EdgeId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CompoundId(pub u32);

/// Physical effect classes derived directly from jar components and block behavior
/// ("law read backwards", never item-name pruning).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct EffectMask(pub u64);

impl EffectMask {
    pub const SOLID_BLOCK: Self = Self(1 << 0);
    pub const STEP_SLICE: Self = Self(1 << 1);
    pub const FLUID_WATER: Self = Self(1 << 2);
    pub const FLUID_LAVA: Self = Self(1 << 3);
    pub const FLUID_SNOW: Self = Self(1 << 4);
    pub const FALL_RESET: Self = Self(1 << 5);
    pub const BOAT_SURFACE: Self = Self(1 << 6);
    pub const RANGED_IMPULSE: Self = Self(1 << 7);
    pub const EXPLOSIVE_END: Self = Self(1 << 8);
    pub const PORTAL_FRAME: Self = Self(1 << 9);
    pub const PORTAL_IGNITE: Self = Self(1 << 10);
    pub const TOOL_PICK: Self = Self(1 << 11);
    pub const TOOL_AXE: Self = Self(1 << 12);
    pub const TOOL_SHOVEL: Self = Self(1 << 13);
    pub const TOOL_SHEARS: Self = Self(1 << 14);
    pub const WEAPON: Self = Self(1 << 15);
    pub const FOOD: Self = Self(1 << 16);
    pub const PEARL_WORMHOLE: Self = Self(1 << 17);
    pub const EYE_LOCATOR: Self = Self(1 << 18);
    pub const ELYTRA: Self = Self(1 << 19);
    pub const SHIELD: Self = Self(1 << 20);
    pub const STATION_CRAFT: Self = Self(1 << 21);
    pub const STATION_SMELT: Self = Self(1 << 22);
    pub const STATION_BREW: Self = Self(1 << 23);
    pub const FUEL: Self = Self(1 << 24);

    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[inline]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemMeta {
    pub id: NodeId,
    pub base_item: u16,
    pub component_tag: u16,
    pub max_stack: u8,
    pub food_nutrition: u8,
    pub food_sat_milli: u16,
    pub effect_mask: EffectMask,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QtyRef {
    Item(NodeId),
    Tag(TagId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QtyTerm {
    pub target: QtyRef,
    pub count: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct PackedQtyTerm {
    pub target_packed: u16, // bit 15 = 1 => Tag(val & 0x7FFF), else Item(val)
    pub count: u16,
}

impl PackedQtyTerm {
    #[inline]
    pub fn pack(t: QtyTerm) -> Self {
        let tp = match t.target {
            QtyRef::Item(NodeId(id)) => id & 0x7FFF,
            QtyRef::Tag(TagId(id)) => 0x8000 | (id & 0x7FFF),
        };
        Self { target_packed: tp, count: t.count }
    }

    #[inline]
    pub fn unpack(self) -> QtyTerm {
        let target = if (self.target_packed & 0x8000) != 0 {
            QtyRef::Tag(TagId(self.target_packed & 0x7FFF))
        } else {
            QtyRef::Item(NodeId(self.target_packed))
        };
        QtyTerm { target, count: self.count }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Station {
    None = 0,
    Hand2x2 = 1,
    CraftingTable = 2,
    Furnace = 3,
    BlastFurnace = 4,
    Smoker = 5,
    Campfire = 6,
    Stonecutter = 7,
    SmithingTable = 8,
    BrewingStand = 9,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EdgeKind {
    Recipe = 0,
    Loot = 1,
    Trade = 2,
    LawEffect = 3,
    Compound = 4,
    DollBoundary = 5,
}

/// Four-state epistemic/completeness contract from `map/detail/learning.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    Found,
    Refused(u16),
    Forbidden,
    Searched,
}

/// Exact discrete yield distribution for a single attempt/roll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum YieldDist {
    Exact(u16),
    Uniform { min: u16, max: u16 },
    BernoulliUniform { prob_num: u32, prob_den: u32, min: u16, max: u16 },
    Pmf { start: u32, len: u16 },
}

/// One packed discrete yield outcome `(count, probability)` in CSR arena.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PmfTerm {
    pub count: u16,
    pub prob: f64,
}

/// Compact 20-byte CSR hyperedge record (L2-resident).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hyperedge {
    pub id: EdgeId,
    pub kind: EdgeKind,
    pub station: Station,
    pub status: Status,
    pub base_ticks: u32,
    pub input_start: u32,
    pub input_len: u16,
    pub output_start: u32,
    pub output_len: u16,
    pub condition_mask: u32,
    pub yield_idx: u32,
    pub obligation_ticks: u32,
}

/// Loot condition flags matching `ExtractHyper.java`.
pub const COND_KILLED_BY_PLAYER: u32 = 1 << 0;
pub const COND_SILK_TOUCH: u32 = 1 << 1;
pub const COND_NO_SILK_TOUCH: u32 = 1 << 2;
pub const COND_FORTUNE: u32 = 1 << 3;
pub const COND_SURVIVES_EXPL: u32 = 1 << 4;
pub const COND_SHEARS: u32 = 1 << 5;
pub const COND_RANDOM_CHANCE: u32 = 1 << 6;
pub const COND_ENTITY_PROPS: u32 = 1 << 7;
pub const COND_UNMODELED: u32 = 1 << 8;

/// Compact per-node mining rule loaded from `mining.tsv` (`4` bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct MiningRule {
    pub min_pick_tier: u8,
    pub requires_tool: u8,
    pub ticks_min_tool: u16,
}

/// Compact per-trade metadata (`4` bytes) indexed via `Hyperedge.yield_idx` when `kind == Trade`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct TradeMeta {
    pub prof_id: u16,
    pub level: u8,
    pub max_uses: u8,
}

/// Observed or bracketed villager/wandering-trader presence in the light cone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraderPresence {
    pub profession: String,
    pub max_level: u8,
    pub travel_p50: u32,
}

/// World source available to the player/bot in the local or far light cone.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldSource {
    pub node: NodeId,
    pub travel_lb: u32,
    pub travel_p50: u32,
    pub travel_p95: u32,
    pub per_unit_ticks: u32,
    pub yield_dist: YieldDist,
    pub stock_limit: Option<u32>,
    /// Safe craft window `M(x)` at/near this source (0 if active threat prevents crafting).
    pub safe_craft_window: u32,
    /// Structured physical perturbation delta `ΔT` (ticks) for Taleb-Douady fragility `H`.
    pub fragility_delta: u32,
    /// Optional non-consumed catalyst required to harvest this source (e.g., `hyper:pickaxe_tier_2`).
    pub required_catalyst: Option<QtyRef>,
}

/// Nested ES Doll boundary contract (e.g., EndArena, Stronghold, ContactSingularity).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DollBracket {
    pub lb_ticks: u32,
    pub p50_ticks: u32,
    pub p95_ticks: u32,
    pub ruin_veto: bool,
    pub log_survive: f64,
    pub fragility_h: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KitSummary {
    pub effect_mask: EffectMask,
    pub explosives: u16,
    pub ranged_ammo: u16,
    pub pearls: u16,
    pub blocks: u16,
    pub has_fall_reset: bool,
    pub best_weapon_tier: u8,
    pub best_pick_tier: u8,
}

pub trait DollContract {
    fn name(&self) -> &'static str;
    fn evaluate(&self, kit: &KitSummary) -> DollBracket;
}

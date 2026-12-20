//! `cell`: a cell holds a canonical block state, and its physics is the world crate's
//! generated tables' row for it. `states.tsv` names every block in registry order (its row is the
//! block's id) with its properties' values, so a state's id is Mojang's own; `blocks.tsv` holds the
//! model of each state its relevant properties select (`maps.tsv`); `models.tsv` holds one row per
//! distinct model: boxes, friction, speed and jump factors, the inside and step hooks; `census.tsv`
//! names the blocks refused. `rules.tsv` holds the generated state-local answers used by edits;
//! `cell_rule_index.tsv` maps the canonical states to those rows.
use crate::fluid::{FlowKind, FluidCell};
use crate::piston::{BlockKind as PistonKind, PushReaction};
use crate::{Aabb, Block, ContactDamage, Fluid, FluidFlowBlock, FluidKind, GroundedContact, Inside, Vec3, VoxelShape};
use std::{collections::BTreeMap, sync::OnceLock};

/// A block's row in `states.tsv`: its registry id in the selected jar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub u16);
/// A cell's identity: `Block.BLOCK_STATE_REGISTRY` in the selected jar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StateId(pub u16);
/// A state's physics: its row in `models.tsv` (states the law treats alike share one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModelId(pub u16);

/// How far a model's collision reaches, in any context.
pub const NOWHERE: u8 = 0;
pub const OWN_CELL: u8 = 1;
pub const BEYOND: u8 = 2;
const NO_MODEL: u16 = u16::MAX;
pub const MINECRAFT_VERSION: &str = env!("PATHTRACING_LAW_VERSION");

/// Bitflags summarizing per-`StateId` physical, kinematic, contact, redstone, and world capabilities.
/// Aggregatable over `4^3` section masks via bitwise OR without duplicating model tables.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct StateCapabilities(pub u64);

impl StateCapabilities {
    pub const EMPTY: Self = Self(0);
    pub const COLLIDABLE: Self = Self(1 << 0);
    pub const FULL_CUBE: Self = Self(1 << 1);
    pub const COLLIDES_BEYOND_CELL: Self = Self(1 << 2);
    pub const CLIMBABLE: Self = Self(1 << 3);
    pub const FLUID_WATER: Self = Self(1 << 4);
    pub const FLUID_LAVA: Self = Self(1 << 5);
    pub const BUBBLE_UP: Self = Self(1 << 6);
    pub const BUBBLE_DOWN: Self = Self(1 << 7);
    pub const BOUNCY: Self = Self(1 << 8);
    pub const CANCELS_FALL_DAMAGE: Self = Self(1 << 9);
    pub const ALTERS_FALL_DAMAGE: Self = Self(1 << 10);
    pub const SLIPPERY_OR_FRICTION: Self = Self(1 << 11);
    pub const SPEED_MODIFIER: Self = Self(1 << 12);
    pub const JUMP_MODIFIER: Self = Self(1 << 13);
    pub const STUCK_SLOWDOWN: Self = Self(1 << 14);
    pub const HONEY_SLIDE: Self = Self(1 << 15);
    pub const HURTS_ON_CONTACT: Self = Self(1 << 16);
    pub const EXTINGUISHES_FIRE: Self = Self(1 << 17);
    pub const PORTAL_WORMHOLE: Self = Self(1 << 18);
    pub const SIGNAL_SOURCE: Self = Self(1 << 19);
    pub const REDSTONE_CONDUCTOR: Self = Self(1 << 20);
    pub const PUSHABLE_NORMAL: Self = Self(1 << 21);
    pub const PUSH_DESTROYS: Self = Self(1 << 22);
    pub const PUSH_IMMOVABLE: Self = Self(1 << 23);
    pub const HAS_BLOCK_ENTITY: Self = Self(1 << 24);
    pub const WORLD_HOOK: Self = Self(1 << 25);
    pub const REPLACEABLE: Self = Self(1 << 26);
    pub const MINABLE: Self = Self(1 << 27);
    pub const SUFFOCATING: Self = Self(1 << 28);
    pub const FLAMMABLE: Self = Self(1 << 29);
    pub const SCAFFOLDING: Self = Self(1 << 30);
    pub const OFFSET_MODEL: Self = Self(1 << 31);

    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[inline]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Aggregates capabilities across a slice of cell states (e.g. a `4^3` section) via bitwise OR.
    #[inline]
    pub fn combine_slice(states: &[StateId]) -> Self {
        let caps = &models().state_caps;
        let mut bits = 0u64;
        for &state in states {
            bits |= caps[state.0 as usize].0;
        }
        Self(bits)
    }
}

macro_rules! jar_table {
    ($name:literal) => { include_str!(concat!(env!("PATHTRACING_DATA_DIR"), "/", $name)) };
}

/// `BlockBehaviour.getMaxHorizontalOffset()` default (`0.25f`), used by `BambooStalkBlock`.
pub const BAMBOO_MAX_HORIZONTAL_OFFSET: f32 = 0.25;
/// `SpeleothemBlock.MAX_HORIZONTAL_OFFSET` (`0.125f`), shared by `SulfurSpikeBlock` and
/// `PointedDripstoneBlock`.
pub const SPELEOTHEM_MAX_HORIZONTAL_OFFSET: f32 = 0.125;

/// `Mth.getSeed(int x, int y, int z)` (`@0-33`):
/// `x * 3129871` is a 32-bit `imul` widened via `i2l` AFTER multiplication, while `z` uses
/// 64-bit multiplication (`i2l; ldc 116129781L; lmul`).
#[inline]
pub fn get_seed(x: i32, y: i32, z: i32) -> i64 {
    let mut l = (x.wrapping_mul(3129871) as i64) ^ (z as i64).wrapping_mul(116129781) ^ y as i64;
    l = l
        .wrapping_mul(l)
        .wrapping_mul(42317861)
        .wrapping_add(l.wrapping_mul(11));
    l >> 16
}

/// `Mth.clamp(double v, double min, double max)`: `v < min ? min : Math.min(v, max)`.
#[inline]
fn clamp_axis(k: i64, max: f64) -> f64 {
    let v = (((k as f32) / 15.0f32) as f64 - 0.5) * 0.5;
    if v < -max {
        -max
    } else {
        v.min(max)
    }
}

/// Computes the XZ offset directly from 4-bit seed nibbles `(kx, kz)` (`kx = l & 15`, `kz = (l >> 8) & 15`).
#[inline]
pub fn xz_offset_from_keys(kx: u8, kz: u8, max_horizontal_offset: f32) -> Vec3 {
    let max = max_horizontal_offset as f64;
    Vec3::new(
        clamp_axis((kx & 15) as i64, max),
        0.0,
        clamp_axis((kz & 15) as i64, max),
    )
}

pub const DATA_VERSION: i32 = match i32::from_str_radix(jar_table!("version.txt").trim_ascii(), 10) {
    Ok(version) => version,
    Err(_) => panic!("invalid generated DataVersion"),
};
pub const STATE_CENSUS: &str = jar_table!("census.tsv");
pub const BLOCK_MODELS: &str = jar_table!("blocks.tsv");
pub const BLOCK_HOOKS: &str = jar_table!("hooks.tsv");
pub const BLOCK_BURN: &str = jar_table!("burn.tsv");
pub const DEFAULT_STATES: &str = jar_table!("defaults.txt");
pub const ITEM_USE_EFFECTS: &str = jar_table!("use-effects.tsv");
/// `block_tags.tsv`, generated by `engine/world/tools/tags.pl` from the jar's
/// `data/minecraft/tags/block`: one row per member, `<tag>\t<block>`, both full ids, tag
/// references flattened.
pub const BLOCK_TAGS: &str = jar_table!("block_tags.tsv");

/// One generated tag table (`block_tags.tsv`, `damage_type_tags.tsv`): `<tag>\t<member>` rows,
/// both full ids, parsed once into the bare names the law spells. A tag the table does not name
/// holds no members.
pub(crate) struct TagTable {
    table: &'static str,
    map: OnceLock<BTreeMap<String, Vec<&'static str>>>,
}

impl TagTable {
    pub(crate) const fn new(table: &'static str) -> Self {
        Self { table, map: OnceLock::new() }
    }

    /// The bare names the tag `tag` holds, parsed once from the table.
    pub(crate) fn members(&'static self, tag: &str) -> &'static [&'static str] {
        let map = self.map.get_or_init(|| {
            let mut map: BTreeMap<String, Vec<&'static str>> = BTreeMap::new();
            for line in self.table.lines() {
                if line.starts_with('#') { continue; }
                let (tag, member) = line.split_once('\t').expect("generated tag row");
                map.entry(tag.trim_start_matches("minecraft:").to_string())
                    .or_default()
                    .push(member.trim_start_matches("minecraft:"));
            }
            map
        });
        map.get(tag).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Whether the bare `name` is in the tag `tag`.
    pub(crate) fn contains(&'static self, tag: &str, name: &str) -> bool {
        self.members(tag).contains(&name)
    }
}

static BLOCK_TAG_TABLE: TagTable = TagTable::new(BLOCK_TAGS);

/// The bare names a block tag holds — `BlockId::name` spells them without `minecraft:` — parsed
/// once from `block_tags.tsv`. A tag the table does not name holds no members.
pub fn tag_members(tag: &str) -> &'static [&'static str] {
    BLOCK_TAG_TABLE.members(tag)
}

/// Whether the block `name` (bare, as `BlockId::name` spells it) is in the block tag `tag` —
/// the jar's `state.is(BlockTags.<tag>)`, read off the generated table instead of a name list.
pub fn in_block_tag(tag: &str, name: &str) -> bool {
    BLOCK_TAG_TABLE.contains(tag, name)
}

/// A block's states: the first one's id, its default's index, each property's values in order
/// (the first property is the most significant digit of a state's index).
struct States { first: u16, default: u16, properties: Vec<(&'static str, Vec<&'static str>)> }

/// The class whose body answers one of the three per-tick hooks (`Entity.move` asks `stepOn`,
/// `checkFallDamage` `fallOn`, `checkInsideBlocks` `entityInside`), for the answers that change only
/// the world. It is the jar's 41 bodies folded to the sixteen families that survive a row: a crop
/// eaten by a ravager, a pad under a boat, a plate under a foot, an egg under a fall. The state's
/// own `inside` and `step` columns answer every other hook, because those change the body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hook {
    #[default]
    None,
    // `entityInside`
    Crop,
    PitcherCrop,
    Eyeblossom,
    LilyPad,
    Frogspawn,
    Hopper,
    DetectorRail,
    Button,
    PressurePlate,
    Tripwire,
    BigDripleaf,
    // `stepOn`
    SculkSensor,
    SculkShrieker,
    RedStoneOre,
    TurtleEgg,
    // `fallOn`
    Farmland,
}

impl Hook {
    /// The answer a generated `hooks.tsv` cell holds, or `None` for the word the row leaves out.
    fn of(text: &str) -> Self {
        match text {
            "none" => Hook::None,
            "world:crop" => Hook::Crop, "world:pitcher_crop" => Hook::PitcherCrop, "world:eyeblossom" => Hook::Eyeblossom,
            "world:lily_pad" => Hook::LilyPad, "world:frogspawn" => Hook::Frogspawn, "world:hopper" => Hook::Hopper,
            "world:detector_rail" => Hook::DetectorRail, "world:button" => Hook::Button, "world:pressure_plate" => Hook::PressurePlate,
            "world:tripwire" => Hook::Tripwire, "world:big_dripleaf" => Hook::BigDripleaf,
            "world:sculk_sensor" => Hook::SculkSensor, "world:sculk_shrieker" => Hook::SculkShrieker,
            "world:redstone_ore" => Hook::RedStoneOre, "world:turtle_egg" => Hook::TurtleEgg, "world:farmland" => Hook::Farmland,
            other => panic!("generated hook answer {other}"),
        }
    }
}

/// A block's three hook answers: the row a rule reads instead of a name match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HookRow {
    pub inside: Hook,
    pub step: Hook,
    pub fall: Hook,
}

pub struct Models {
    names: Vec<&'static str>,
    rows: crate::math::FxMap<&'static str, BlockId>,
    states: Vec<States>,
    /// `STATE_TO_BLOCK` and `STATE_TO_MODEL`, by state id; a refused state has no model.
    state_block: Box<[BlockId]>,
    state_model: Box<[u16]>,
    /// `HOOKS`, by block id: the three per-tick answers that change only the world.
    hooks: Box<[HookRow]>,
    /// `FireBlock.bootStrap`, by block id: the odds a fire catches it and the odds it burns.
    burn: Box<[(u16, u16)]>,
    pub blocks: Vec<Block>,
    pub offset_variants: Vec<Option<Box<[Block]>>>,
    pub reach: Vec<u8>,
    refusals: Vec<Option<&'static str>>,
    rules: Vec<Rules>,
    state_rules: Box<[u16]>,
    state_caps: Box<[StateCapabilities]>,
}

/// State-local facts from the jar. `None` on a context-sensitive getter means it needs a world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub destroy_speed: f32,
    pub requires_correct_tool: bool,
    pub redstone_conductor: Option<bool>,
    pub sturdy_faces: Option<u8>,
    pub push_reaction: PushReaction,
    pub blocks_motion: bool,
    pub replaceable_by_water: bool,
    pub replaceable_by_lava: bool,
    pub can_be_replaced: bool,
    pub is_signal_source: bool,
    pub has_block_entity: bool,
    pub is_air: bool,
    pub water_container: WaterContainer,
    pub fluid_boundary: Option<FluidBoundary>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FluidBoundary { pub washed_away: bool, pub solid: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaterContainer { None, Accepts, Rejects, Other }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SurviveRule {
    #[default]
    Always,
    /// Requires a sturdy UP face below (`SupportType.FULL`).
    FloorSturdy,
    /// Requires the block below to cover the center of its UP face (`SupportType.CENTER`):
    /// `BaseTorchBlock.canSurvive` asks `Block.canSupportCenter(level, below, UP)`, which tests
    /// `isFaceSturdy(UP, SupportType.CENTER)` — the support shape's top silhouette covers
    /// `Block.column(2.0, 0.0, 10.0)`, the center 2x2 column `box(7/16, 0, 7/16, 9/16, 10/16, 9/16)`.
    /// A fence post covers the center though its top face is not full, so a torch stands on a
    /// fence where a redstone wire (which asks `SupportType.FULL`) does not.
    FloorCenter,
    /// Requires the block below to be one `#supports_vegetation` names: `VegetationBlock.mayPlaceOn`
    /// asks the floor's **identity**, not its sturdiness — a flower stands on dirt and pops off
    /// stone, though both hold a face. The tag is `neighbor::supports_vegetation`, stated once.
    FloorIn,
    /// Requires a sturdy face on the attachment side.
    Attached,
}

/// The flowers the jar gives `VegetationBlock`'s tag question: `FlowerBlock` declares neither
/// `mayPlaceOn` nor `canSurvive`, so the whole family is `#supports_vegetation`.
const FLOWERS: &[&str] = &[
    "dandelion", "poppy", "blue_orchid", "allium", "azure_bluet", "red_tulip", "orange_tulip",
    "white_tulip", "pink_tulip", "oxeye_daisy", "cornflower", "lily_of_the_valley", "torchflower", "wither_rose",
];

/// `FaceAttachedHorizontalDirectionalBlock`: the cells a face holds, hanging from, standing on or
/// holding the face they name.
const ATTACHED: &[&str] = &[
    "wall_torch", "redstone_wall_torch", "lever", "stone_button", "oak_button", "tripwire_hook", "ladder",
];

pub fn models() -> &'static Models {
    static MODELS: OnceLock<Models> = OnceLock::new();
    MODELS.get_or_init(|| {
        let (mut blocks, mut offset_variants, mut reach) = (Vec::new(), Vec::new(), Vec::new());
        for line in jar_table!("models.tsv").lines() {
            let (block, offset) = parse_model(line);
            let (variants, r) = match offset {
                None => (None, if block.never_collides() { NOWHERE } else if block.collision_within_cell() { OWN_CELL } else { BEYOND }),
                Some(cap) => {
                    let list = (0..256).map(|k| {
                        // The jar row is measured at the origin, with seed keys (0, 0).
                        let offset = xz_offset_from_keys((k >> 4) as u8, (k & 15) as u8, cap);
                        let shifted = block.shape.moved(Vec3::new(offset.x + f64::from(cap), 0.0, offset.z + f64::from(cap)));
                        let mut v = block.clone();
                        v.shape = shifted.clone();
                        v.above_shape = Some(shifted.clone());
                        v.below_shape = Some(shifted.clone());
                        v.sneak_shape = Some(shifted.clone());
                        v.inside_cell_shape = Some(shifted);
                        assert!(!v.never_collides() && v.collision_within_cell(), "offset collision must remain within cell");
                        v
                    }).collect();
                    (Some(list), OWN_CELL)
                }
            };
            blocks.push(block);
            offset_variants.push(variants);
            reach.push(r);
        }
        // maps.tsv: relevant properties, then "values:slot" entries in that property order.
        let maps = jar_table!("maps.tsv").lines().map(|line| {
            let (properties, entries) = line.split_once('\t').expect("generated map row");
            let slots: BTreeMap<_, usize> = entries.split(' ').map(|e| {
                let (key, slot) = e.rsplit_once(':').expect("generated map entry");
                (key, slot.parse().expect("generated slot"))
            }).collect();
            (properties.split(',').filter(|p| !p.is_empty()).collect::<Vec<_>>(), slots)
        }).collect::<Vec<_>>();
        // blocks.tsv: block, its map, then the model id of each slot.
        let tables = BLOCK_MODELS.lines().map(|line| {
            let [name, map, ids] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("generated block row") };
            let ids = ids.split(',').map(|id| id.parse().expect("generated model id")).collect::<Vec<u16>>();
            (name, (&maps[map.parse::<usize>().expect("generated map index")], ids))
        }).collect::<BTreeMap<_, _>>();
        // census.tsv: block, bucket, state count; every bucket other than "modeled" names a refusal.
        let census: BTreeMap<_, _> = STATE_CENSUS.lines().filter(|l| !l.starts_with('#')).map(|line| {
            let [block, bucket, _] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("generated census row") };
            (block, bucket)
        }).collect();
        // states.tsv: every block in registry order, its default's index, its properties' values.
        let (mut names, mut states, mut refusals, mut state_block, mut state_model) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for line in jar_table!("states.tsv").lines() {
            let mut f = line.split('\t');
            let name = f.next().expect("generated state row");
            let default = f.next().and_then(|d| d.parse().ok()).expect("generated default");
            let properties: Vec<_> = f.map(|p| { let (k, v) = p.split_once(':').expect("generated property"); (k, v.split(',').collect::<Vec<_>>()) }).collect();
            let count: usize = properties.iter().map(|(_, v)| v.len()).product();
            let bucket = census[name];
            for local in 0..count {
                state_block.push(BlockId(names.len() as u16));
                state_model.push(tables.get(name).filter(|_| bucket == "modeled").map_or(NO_MODEL, |((relevant, slots), ids)| {
                    ids[slots[relevant.iter().map(|p| digit(&properties, local, p).expect("relevant property")).collect::<Vec<_>>().join(",").as_str()]]
                }));
            }
            states.push(States { first: (state_block.len() - count) as u16, default, properties });
            refusals.push((bucket != "modeled").then_some(bucket));
            names.push(name);
        }
        assert!(state_block.len() < u16::MAX as usize, "registry ids must fit in a StateId");
        let rows: crate::math::FxMap<_, _> = names.iter().enumerate().map(|(i, &n)| (n, BlockId(i as u16))).collect();
        let (mut rules, mut rule_rows, mut rule_ids) = (Vec::new(), Vec::new(), BTreeMap::new());
        for line in jar_table!("rules.tsv").lines().filter(|line| !line.starts_with('#')) {
            let (_, row) = line.split_once('\t').expect("generated rule name");
            rule_rows.push(*rule_ids.entry(row).or_insert_with(|| {
                let id = u16::try_from(rules.len()).expect("rule id fits in u16");
                rules.push(parse_rules(row));
                id
            }));
        }
        let mut state_rules = Vec::with_capacity(state_block.len());
        for line in jar_table!("cell_rule_index.tsv").lines().filter(|line| !line.starts_with('#')) {
            let (end, id) = line.split_once('\t').expect("generated rule index");
            let (end, row): (usize, usize) = (end.parse().unwrap(), id.parse().unwrap());
            assert!(end > state_rules.len() && end <= state_block.len());
            state_rules.resize(end, rule_rows[row]);
        }
        assert_eq!(state_rules.len(), state_block.len());
        // hooks.tsv: a block, then its `entityInside`, `stepOn` and `fallOn` answers. The two tables
        // are one table split in two: a block has a hook row exactly when its model row says one of
        // its hooks changes the world (bit 12), so this asserts the pair, not the file.
        let hook_rows: BTreeMap<_, _> = BLOCK_HOOKS.lines().filter(|line| !line.starts_with('#')).map(|line| {
            let [block, inside, step, fall] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("generated hook row") };
            (block, HookRow { inside: Hook::of(inside), step: Hook::of(step), fall: Hook::of(fall) })
        }).collect();
        for (name, (_, ids)) in &tables {
            let named = hook_rows.contains_key(name);
            let world = ids.iter().any(|&id| blocks[id as usize].world_hook);
            assert_eq!(named, world, "hooks.tsv and the model row disagree about {name}");
        }
        let hooks = names.iter().map(|name| hook_rows.get(name).copied().unwrap_or_default()).collect::<Vec<_>>();
        // burn.tsv: a block, then the odds a fire catches it and the odds it burns. A block with no
        // row is `(0, 0)`: `bootStrap` never named it, so stone refuses fire rather than resisting it.
        let burn_rows: BTreeMap<_, _> = BLOCK_BURN.lines().filter(|line| !line.starts_with('#')).map(|line| {
            let [block, ignite, burn] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("generated burn row") };
            (block, (ignite.parse().expect("generated ignite odds"), burn.parse().expect("generated burn odds")))
        }).collect();
        let burn = names.iter().map(|name| burn_rows.get(name).copied().unwrap_or((0, 0))).collect::<Vec<_>>();
        let mut state_caps = Vec::with_capacity(state_block.len());
        for s_idx in 0..state_block.len() {
            let blk_idx = state_block[s_idx].0 as usize;
            let rule = &rules[state_rules[s_idx] as usize];
            let hook = hooks[blk_idx];
            let burn_entry = burn[blk_idx];
            let mut bits = 0u64;
            if rule.is_signal_source { bits |= StateCapabilities::SIGNAL_SOURCE.0; }
            if rule.redstone_conductor == Some(true) { bits |= StateCapabilities::REDSTONE_CONDUCTOR.0; }
            let short_name = names[blk_idx].strip_prefix("minecraft:").unwrap_or(names[blk_idx]);
            let piston_wall = matches!(
                short_name,
                "obsidian" | "crying_obsidian" | "respawn_anchor" | "reinforced_deepslate" | "piston_head" | "moving_piston"
            ) || rule.destroy_speed < 0.0;
            if piston_wall {
                bits |= StateCapabilities::PUSH_IMMOVABLE.0;
            } else {
                match rule.push_reaction {
                    PushReaction::Normal => {
                        if rule.has_block_entity {
                            bits |= StateCapabilities::PUSH_IMMOVABLE.0;
                        } else {
                            bits |= StateCapabilities::PUSHABLE_NORMAL.0;
                        }
                    }
                    PushReaction::Destroy => bits |= StateCapabilities::PUSH_DESTROYS.0,
                    PushReaction::Block | PushReaction::Ignore => bits |= StateCapabilities::PUSH_IMMOVABLE.0,
                    PushReaction::PushOnly => {}
                }
            }
            if rule.has_block_entity { bits |= StateCapabilities::HAS_BLOCK_ENTITY.0; }
            if rule.can_be_replaced || rule.is_air { bits |= StateCapabilities::REPLACEABLE.0; }
            if rule.destroy_speed >= 0.0 && !rule.is_air { bits |= StateCapabilities::MINABLE.0; }
            if burn_entry.0 > 0 || burn_entry.1 > 0 { bits |= StateCapabilities::FLAMMABLE.0; }
            if hook.inside != Hook::None || hook.step != Hook::None || hook.fall != Hook::None {
                bits |= StateCapabilities::WORLD_HOOK.0;
            }
            let mid = state_model[s_idx];
            if mid != NO_MODEL {
                let m = mid as usize;
                let b = &blocks[m];
                if !b.never_collides() { bits |= StateCapabilities::COLLIDABLE.0; }
                if b.shape.is_block() { bits |= StateCapabilities::FULL_CUBE.0; }
                if reach[m] == BEYOND { bits |= StateCapabilities::COLLIDES_BEYOND_CELL.0; }
                if b.climbable { bits |= StateCapabilities::CLIMBABLE.0; }
                if b.fluid.kind == FluidKind::Water { bits |= StateCapabilities::FLUID_WATER.0; }
                if b.fluid.kind == FluidKind::Lava { bits |= StateCapabilities::FLUID_LAVA.0; }
                match b.inside {
                    Inside::BubbleColumn { drag: false } => bits |= StateCapabilities::BUBBLE_UP.0,
                    Inside::BubbleColumn { drag: true } => bits |= StateCapabilities::BUBBLE_DOWN.0,
                    Inside::Honey => bits |= StateCapabilities::HONEY_SLIDE.0,
                    _ => {}
                }
                if b.slime || b.bounce > 0.0 { bits |= StateCapabilities::BOUNCY.0; }
                let cancels_fall = b.resets_fall_distance
                    || b.slime
                    || b.climbable
                    || b.fluid.kind == FluidKind::Water
                    || matches!(
                        b.inside,
                        Inside::PowderSnow | Inside::Cobweb | Inside::Honey | Inside::BubbleColumn { .. } | Inside::BerryBush { .. }
                    )
                    || b.fall_on_multiplier == 0.0;
                if cancels_fall { bits |= StateCapabilities::CANCELS_FALL_DAMAGE.0; }
                if cancels_fall || b.bed || b.fall_on_multiplier != 1.0 {
                    bits |= StateCapabilities::ALTERS_FALL_DAMAGE.0;
                }
                if b.friction != 0.6 { bits |= StateCapabilities::SLIPPERY_OR_FRICTION.0; }
                if b.speed_factor != 1.0 { bits |= StateCapabilities::SPEED_MODIFIER.0; }
                if b.jump_factor != 1.0 { bits |= StateCapabilities::JUMP_MODIFIER.0; }
                if b.stuck_multiplier.is_some()
                    || matches!(b.inside, Inside::Cobweb | Inside::PowderSnow | Inside::BerryBush { .. })
                {
                    bits |= StateCapabilities::STUCK_SLOWDOWN.0;
                }
                if b.fluid.kind == FluidKind::Lava
                    || matches!(b.grounded_contact, GroundedContact::DamageUnlessCareful(_))
                    || matches!(
                        b.inside,
                        Inside::Cactus | Inside::Campfire { .. } | Inside::Fire { .. } | Inside::BerryBush { hurt: true } | Inside::Lava | Inside::WitherRose
                    )
                {
                    bits |= StateCapabilities::HURTS_ON_CONTACT.0;
                }
                if b.fluid.kind == FluidKind::Water
                    || matches!(b.inside, Inside::Extinguish | Inside::PowderSnow | Inside::BubbleColumn { .. })
                {
                    bits |= StateCapabilities::EXTINGUISHES_FIRE.0;
                }
                if b.end_portal_or_gateway || matches!(b.inside, Inside::EndPortal | Inside::NetherPortal) {
                    bits |= StateCapabilities::PORTAL_WORMHOLE.0;
                }
                if b.world_hook { bits |= StateCapabilities::WORLD_HOOK.0; }
                if b.suffocating { bits |= StateCapabilities::SUFFOCATING.0; }
                if b.scaffolding { bits |= StateCapabilities::SCAFFOLDING.0; }
                if offset_variants[m].is_some() { bits |= StateCapabilities::OFFSET_MODEL.0; }
            } else if short_name == "moving_piston" {
                bits |= StateCapabilities::COLLIDABLE.0;
            }
            state_caps.push(StateCapabilities(bits));
        }
        Models { names, rows, states, state_block: state_block.into(), state_model: state_model.into(), hooks: hooks.into(), burn: burn.into(), blocks, offset_variants, reach, refusals, rules, state_rules: state_rules.into(), state_caps: state_caps.into() }
    })
}

/// The value of property `name` in the state of local index `local`.
fn digit(properties: &[(&'static str, Vec<&'static str>)], mut local: usize, name: &str) -> Option<&'static str> {
    for (p, values) in properties.iter().rev() {
        if *p == name { return Some(values[local % values.len()]); }
        local /= values.len();
    }
    None
}

impl BlockId {
    /// The block named `name` (`minecraft:` may be left out).
    pub fn of(name: &str) -> Self {
        let m = models();
        let hit = if name.contains(':') {
            m.rows.get(name).copied()
        } else if name.len() <= 86 {
            let mut buf = [0u8; 96];
            buf[..10].copy_from_slice(b"minecraft:");
            buf[10..10 + name.len()].copy_from_slice(name.as_bytes());
            let full = std::str::from_utf8(&buf[..10 + name.len()]).expect("valid utf8");
            m.rows.get(full).copied()
        } else {
            let full = format!("minecraft:{name}");
            m.rows.get(full.as_str()).copied()
        };
        hit.unwrap_or_else(|| {
            if name.contains(':') {
                panic!("{name} is not a {MINECRAFT_VERSION} block")
            } else {
                panic!("minecraft:{name} is not a {MINECRAFT_VERSION} block")
            }
        })
    }
    /// The name without `minecraft:`.
    pub fn name(self) -> &'static str {
        models().names[self.0 as usize].trim_start_matches("minecraft:")
    }
    pub fn default_state(self) -> StateId {
        let s = &models().states[self.0 as usize];
        StateId(s.first + s.default)
    }

    pub fn rules(self) -> Rules { self.default_state().rules() }

    /// The block's three per-tick hook answers: a row, not a name match.
    pub fn hooks(self) -> HookRow { models().hooks[self.0 as usize] }

    /// `FireBlock.getIgniteOdds` and `getBurnOdds` of the block: what a fire takes to catch and to
    /// burn it, `(0, 0)` for a block `bootStrap` never named.
    pub fn odds(self) -> (i32, i32) {
        let (ignite, burn) = models().burn[self.0 as usize];
        (i32::from(ignite), i32::from(burn))
    }
}

impl Rules {
    pub fn replaces_with(self, kind: FlowKind) -> bool {
        match kind {
            FlowKind::Water => self.replaceable_by_water,
            FlowKind::Lava { .. } => self.replaceable_by_lava,
        }
    }
}

impl StateId {
    /// The state of block `name` whose properties `value` names; one it leaves out takes the
    /// default state's value.
    pub fn parse<'a>(name: &str, value: impl Fn(&str) -> Option<&'a str>) -> Result<Self, String> {
        let m = models();
        let block = *m.rows.get(name).ok_or_else(|| format!("{name} is not a {MINECRAFT_VERSION} registry block"))?;
        let s = &m.states[block.0 as usize];
        let (mut local, mut place) = (0, 1);
        for (p, values) in s.properties.iter().rev() {
            let v = value(p).or_else(|| digit(&s.properties, s.default as usize, p));
            local += values.iter().position(|x| Some(*x) == v).ok_or_else(|| format!("state unknown to the {MINECRAFT_VERSION} table of {name}"))? * place;
            place *= values.len();
        }
        Ok(Self(s.first + local as u16))
    }
    /// The state of `block` with `properties`, the rest at the default's values.
    pub fn of(block: BlockId, properties: &[(&str, &str)]) -> Self {
        let m = models();
        let s = &m.states[block.0 as usize];
        let (mut local, mut place) = (0, 1);
        for (p, values) in s.properties.iter().rev() {
            let v = properties.iter().find(|(k, _)| *k == *p).map(|(_, v)| *v).or_else(|| digit(&s.properties, s.default as usize, p));
            local += values.iter().position(|x| Some(*x) == v).unwrap_or_else(|| panic!("{} {properties:?}: state unknown to the {MINECRAFT_VERSION} table", m.names[block.0 as usize])) * place;
            place *= values.len();
        }
        Self(s.first + local as u16)
    }
    pub fn block(self) -> BlockId { models().state_block[self.0 as usize] }
    /// The cell's three per-tick hook answers, read off its block's row.
    pub fn hooks(self) -> HookRow { self.block().hooks() }
    pub fn rules(self) -> Rules {
        let m = models();
        m.rules[m.state_rules[self.0 as usize] as usize]
    }

    /// Set a single property without losing any of the state's other digits.
    pub fn with(self, name: &str, value: &str) -> Self {
        let s = &models().states[self.block().0 as usize];
        let local = usize::from(self.0 - s.first);
        let mut stride = 1;
        for (property, values) in s.properties.iter().rev() {
            if *property == name {
                let old = local / stride % values.len();
                let new = values.iter().position(|v| *v == value).expect("valid state property value");
                return Self((usize::from(self.0) - old * stride + new * stride) as u16);
            }
            stride *= values.len();
        }
        panic!("{} has no {name} property", self.block().name());
    }

    pub fn with_bool(self, name: &str, value: bool) -> Self {
        self.with(name, if value { "true" } else { "false" })
    }
    /// The value of property `name`, if the block has it.
    pub fn get(self, name: &str) -> Option<&'static str> {
        let s = &models().states[self.block().0 as usize];
        digit(&s.properties, (self.0 - s.first) as usize, name)
    }
    /// A state's boolean property, `false` where the block does not carry it: the one spelling of
    /// the read every guard, every scheduled turn and every rail makes of a row.
    #[inline]
    pub fn on(self, name: &str) -> bool {
        self.get(name) == Some("true")
    }
    /// The state as the jar's `BlockStateParser.serialize` writes it: `minecraft:water[level=0]`,
    /// properties sorted by name (the jar's `StateDefinition` keeps them in a sorted map).
    pub fn describe(self) -> String {
        let s = &models().states[self.block().0 as usize];
        let mut props: Vec<&str> = s.properties.iter().map(|(p, _)| *p).collect();
        props.sort_unstable();
        let mut out = models().names[self.block().0 as usize].to_owned();
        if !props.is_empty() {
            let local = (self.0 - s.first) as usize;
            let kv: Vec<String> = props.iter().map(|p| format!("{p}={}", digit(&s.properties, local, p).unwrap_or("?"))).collect();
            out.push('[');
            out.push_str(&kv.join(","));
            out.push(']');
        }
        out
    }
    /// The model row; a refused state (a non-local shape) has none.
    pub fn model(self) -> Option<ModelId> {
        Some(models().state_model[self.0 as usize]).filter(|&m| m != NO_MODEL).map(ModelId)
    }
    /// The model's row, unshifted. A moving piston's shape lives in its block entity, not here.
    pub fn model_block(self) -> &'static Block {
        match self.model() {
            Some(ModelId(id)) => &models().blocks[id as usize],
            None => {
                assert_eq!(self.block().name(), "moving_piston", "the law refuses this state");
                static MOVING: OnceLock<Block> = OnceLock::new();
                MOVING.get_or_init(|| Block { air: false, fluid_flow: Some(FluidFlowBlock { blocks_motion: true, solid_faces: [false; 4] }), ..Block::default() })
            }
        }
    }
    /// What the law reads of the cell at `p` holding this state.
    pub fn block_at(self, p: crate::BlockPos) -> &'static Block {
        self.model().map_or_else(|| self.model_block(), |m| m.block_at(p))
    }
    /// Precomputed causal capability bitflags for this canonical state.
    #[inline]
    pub fn capabilities(self) -> StateCapabilities {
        models().state_caps[self.0 as usize]
    }
    /// Total number of canonical block states in the selected jar's registry.
    #[inline]
    pub fn count() -> usize {
        models().state_block.len()
    }
    /// Yields every canonical `StateId` satisfying all bits in `cap`.
    pub fn all_with_capability(cap: StateCapabilities) -> impl Iterator<Item = StateId> {
        let caps = &models().state_caps;
        (0..caps.len()).filter(move |&i| caps[i].contains(cap)).map(|i| StateId(i as u16))
    }
    /// Cross-dimension / wormhole edge carried by portal cells, or `None` for non-portal cells.
    #[inline]
    pub fn wormhole_edge(self) -> Option<WormholeEdge> {
        match self.block().name() {
            "nether_portal" => Some(NETHER_PORTAL_EDGE),
            "end_portal" => Some(END_PORTAL_EDGE),
            "end_gateway" => Some(END_GATEWAY_EDGE),
            _ => None,
        }
    }
}

/// Declarative cross-dimension / wormhole edge carried by portal blocks (`NetherPortalBlock`,
/// `EndPortalBlock`, `EndGatewayBlock`), avoiding per-block silo glue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WormholeEdge {
    pub coord_scale_to_overworld: f64,
    pub coord_scale_from_overworld: f64,
    pub default_warmup_ticks: i32,
    pub builds_exit: bool,
}

pub const NETHER_PORTAL_EDGE: WormholeEdge = WormholeEdge {
    coord_scale_to_overworld: 8.0,
    coord_scale_from_overworld: 0.125,
    default_warmup_ticks: crate::portal::NETHER_PORTAL_DEFAULT_DELAY_TICKS,
    builds_exit: true,
};

pub const END_PORTAL_EDGE: WormholeEdge = WormholeEdge {
    coord_scale_to_overworld: 1.0,
    coord_scale_from_overworld: 1.0,
    default_warmup_ticks: 0,
    builds_exit: true,
};

pub const END_GATEWAY_EDGE: WormholeEdge = WormholeEdge {
    coord_scale_to_overworld: 1.0,
    coord_scale_from_overworld: 1.0,
    default_warmup_ticks: 0,
    builds_exit: true,
};

impl ModelId {
    /// The row the law reads at `p`: shifted there for an offset model (bamboo, dripstone).
    #[inline]
    pub fn block_at(self, p: crate::BlockPos) -> &'static Block {
        let m = models();
        if let Some(variants) = &m.offset_variants[self.0 as usize] {
            let l = get_seed(p[0], 0, p[2]);
            return &variants[(((l & 15) as usize) << 4) | (((l >> 8) & 15) as usize)];
        }
        &m.blocks[self.0 as usize]
    }
    /// Whether the row is the same at every cell (no offset model).
    pub fn fixed(self) -> bool {
        models().offset_variants[self.0 as usize].is_none()
    }
}

/// A state, or the reason the law refuses it.
pub fn lookup<'a>(name: &str, properties: impl Fn(&str) -> Option<&'a str>) -> Result<StateId, String> {
    let state = StateId::parse(name, properties)?;
    match models().refusals[state.block().0 as usize] { Some(reason) => Err(reason.into()), None => Ok(state) }
}

fn parse_rules(row: &str) -> Rules {
    let f: Vec<_> = row.split('\t').collect();
    assert!((12..=13).contains(&f.len()), "generated rule schema: {row}");
    let yes = |i: usize| f[i].parse::<bool>().expect("generated rule flag");
    let push_reaction = match f[4] {
        "NORMAL" | "PUSH_PULL" => PushReaction::Normal, "DESTROY" | "POPPED" => PushReaction::Destroy,
        "BLOCK" | "IMMOVEABLE" => PushReaction::Block, "IGNORE" | "IGNORE_ENTITY" => PushReaction::Ignore,
        "PUSH_ONLY" | "PUSH" => PushReaction::PushOnly, s => panic!("generated push reaction {s}"),
    };
    let (air, water_container) = f[11].split_once(':').expect("generated air and water flags");
    let water_container = match water_container {
        "no" => WaterContainer::None, "accepts" => WaterContainer::Accepts,
        "rejects" => WaterContainer::Rejects, "other" => WaterContainer::Other, s => panic!("generated water container {s}"),
    };
    Rules {
        destroy_speed: f[0].parse().expect("generated hardness"),
        requires_correct_tool: f[1] == "y", redstone_conductor: (f[2] != "-").then(|| yes(2)),
        sturdy_faces: (f[3] != "-").then(|| f[3].parse().expect("generated sturdy mask")),
        push_reaction, blocks_motion: yes(5), replaceable_by_water: yes(6), replaceable_by_lava: yes(7),
        can_be_replaced: yes(8), is_signal_source: yes(9), has_block_entity: f[10] == "y",
        is_air: air.parse().expect("generated air flag"), water_container,
        fluid_boundary: f.get(12).map(|flags| {
            let (washed_away, solid) = flags.split_once(':').expect("generated fluid boundary");
            FluidBoundary { washed_away: washed_away.parse().unwrap(), solid: solid.parse().unwrap() }
        }),
    }
}

fn shape(raw: &str) -> VoxelShape {
    let boxes = raw.split(';').filter(|s| !s.is_empty()).map(|s| {
        let v = s.split(',').map(|s| s.parse::<f64>().expect("generated box number")).collect::<Vec<_>>();
        assert_eq!(v.len(), 6);
        Aabb::new(v[0], v[1], v[2], v[3], v[4], v[5])
    }).collect::<Vec<_>>();
    VoxelShape::boxes(&boxes)
}

fn parse_model(line: &str) -> (Block, Option<f32>) {
    let f: Vec<_> = line.split('\t').collect();
    assert_eq!(f.len(), 22, "generated model schema");
    let fp = |i: usize| f32::from_bits(u32::from_str_radix(f[i], 16).expect("generated float bits"));
    let bits: u16 = f[5].parse().unwrap();
    let flag = |i: usize| bits & (1u16 << i) != 0;
    let direction = |i: usize| match f[i] { "-1" => None, s => Some(s.parse().unwrap()) };
    let amount: u8 = f[9].parse().unwrap();
    let faces: u8 = f[12].parse().unwrap();
    let block = Block {
        shape: shape(f[15]), inside_shape: Some(shape(f[16])),
        above_shape: Some(shape(f[17])), below_shape: Some(shape(f[18])), sneak_shape: Some(shape(f[19])), inside_cell_shape: Some(shape(f[20])),
        friction: fp(0), speed_factor: fp(1), jump_factor: fp(2), bounce: fp(3), fall_on_multiplier: fp(4),
        air: flag(0), suffocating: flag(1), water_block: flag(2), climbable: flag(3), scaffolding: flag(4),
        slime: flag(5), bed: flag(6), fence: flag(7), wall_or_gate: flag(8), suppresses_bounce: flag(9),
        resets_fall_distance: flag(10), end_portal_or_gateway: flag(11), world_hook: flag(12),
        ladder_facing: direction(6), open_trapdoor_facing: direction(7),
        fluid: Fluid {
            kind: match f[8] { "0" => FluidKind::Empty, "1" => FluidKind::Water, "2" => FluidKind::Lava, _ => panic!("generated fluid kind") },
            raw_amount: (amount != 0).then_some(amount),
            raw_falling: (amount != 0).then(|| f[10].parse().unwrap()),
            ..Fluid::default()
        },
        fluid_flow: Some(FluidFlowBlock { blocks_motion: f[11].parse().unwrap(), solid_faces: std::array::from_fn(|i| faces & (1 << i) != 0) }),
        inside: match f[13] {
            "none" => Inside::None, "cobweb" => Inside::Cobweb, "powderSnow" => Inside::PowderSnow, "honey" => Inside::Honey,
            "bubbleColumnUp" => Inside::BubbleColumn { drag: false }, "bubbleColumnDown" => Inside::BubbleColumn { drag: true },
            "cactus" => Inside::Cactus, "campfire" => Inside::Campfire { soul: false }, "soulCampfire" => Inside::Campfire { soul: true },
            "fire" => Inside::Fire { soul: false }, "soulFire" => Inside::Fire { soul: true },
            "berryBush" => Inside::BerryBush { hurt: false }, "berryBushHurt" => Inside::BerryBush { hurt: true },
            "extinguish" => Inside::Extinguish, "lava" => Inside::Lava, "endPortal" => Inside::EndPortal,
            "netherPortal" => Inside::NetherPortal, "witherRose" => Inside::WitherRose,
            other => panic!("generated inside hook {other}"),
        },
        grounded_contact: match f[14] { "none" => GroundedContact::None, "hotFloor" => GroundedContact::DamageUnlessCareful(ContactDamage::HotFloor), _ => panic!("generated step hook") },
        ..Block::default()
    };
    let offset = match f[21].split(':').next().unwrap() {
        "none" => None, "bamboo" => Some(BAMBOO_MAX_HORIZONTAL_OFFSET),
        "speleothem" => Some(SPELEOTHEM_MAX_HORIZONTAL_OFFSET), other => panic!("generated offset spec {other}"),
    };
    (block, offset)
}


// ============================================================================
// The cell: a block id and its family's state, one canonical state; one world to edit
// ============================================================================

/// The level's Y bounds, read by `WorldMut::dims`: a rule occupies a level, not a class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DimensionHeightBounds {
    pub min_y: i32,
    pub max_y: i32,
    pub logical_height: i32,
}

/// `WorldBorder`'s bounds, read by `WorldMut::border`: the level's, not a portal's rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldBorderBounds {
    pub min_x: f64,
    pub max_x: f64,
    pub min_z: f64,
    pub max_z: f64,
}

use crate::neighbor::Direction;
use crate::piston::PistonBlock;
use crate::BlockPos;

/// `SupportType.CENTER.isSupporting` on the UP face (`SupportType$2@18-29`): the support shape's
/// top-face silhouette covers `Block.column(2.0, 0.0, 10.0)` — the center 2x2 column
/// `box(7/16, 0, 7/16, 9/16, 10/16, 9/16)`. The silhouette reads as the XZ projection: a cell
/// column is in the face when any of its Y cells is full, and the face spans the column's whole
/// Y range, so the 3D `joinIsNotEmpty(face, center, ONLY_SECOND)` reduces to XZ coverage.
/// `Block.canSupportCenter` also refuses `BlockTags.UNSTABLE_BOTTOM_CENTER` on DOWN, which the
/// UP ask never reaches.
fn supports_center_up(shape: &VoxelShape) -> bool {
    const LO: f64 = 7.0 / 16.0;
    const HI: f64 = 9.0 / 16.0;
    if shape.is_empty() {
        return false;
    }
    let ny = shape.coords[1].len().saturating_sub(1);
    let cover = |axis: usize| {
        (0..shape.coords[axis].len().saturating_sub(1))
            .filter(|&i| shape.coords[axis][i] < HI && shape.coords[axis][i + 1] > LO)
            .collect::<Vec<_>>()
    };
    let (xs, zs) = (cover(0), cover(2));
    !xs.is_empty() && !zs.is_empty() && xs.iter().all(|&x| {
        zs.iter().all(|&z| (0..ny).any(|y| shape.is_full([x, y, z])))
    })
}

/// The edit side of the world: one cell representation, read and written by every rule. Every
/// question a rule asks is either the state of one cell or one of the level's bounds, so a rule is
/// parameterised by this trait and nothing else: the port's class-shaped world adapters are these
/// two methods and their projections.
pub trait WorldMut {
    fn cell(&self, pos: BlockPos) -> StateId;
    /// `Level.setBlock(pos, state)`: the edit a rule makes, updating the shape and the neighbours.
    fn set(&mut self, pos: BlockPos, cell: StateId);
    /// The same edit with Mojang's flags: `18` writes the cell and leaves the neighbours alone
    /// (a portal's inside), `3` updates them (its obsidian ring). A world with no cascade to
    /// withhold (a rule's scratch buffer, a map) answers `set`.
    fn set_flags(&mut self, pos: BlockPos, cell: StateId, _flags: i32) { self.set(pos, cell) }
    /// `Level.getMinY`/`getMaxY`/`getLogicalHeight`.
    fn dims(&self) -> DimensionHeightBounds { DimensionHeightBounds::default_mc() }
    /// `WorldBorder.clampToBounds`'s bounds.
    fn border(&self) -> WorldBorderBounds { WorldBorderBounds::default_mc() }
    /// `Level.getHeight(MOTION_BLOCKING, x, z)`: the Y a column's blocks stop at. Not a projection
    /// of cells: the engine's `World` carries no heightmap, and a scan of `cell` is another query.
    /// A world without one answers the sky, so the read starts above every block it has.
    fn column_top(&self, _x: i32, _z: i32) -> i32 { self.dims().max_y }
    /// `WorldBorder.isWithinBounds`.
    fn within_border(&self, _pos: BlockPos) -> bool { true }
    fn sturdy(&self, pos: BlockPos, face: Direction) -> bool { self.cell(pos).is_sturdy(face) }
    fn can_survive(&self, pos: BlockPos, state: StateId) -> bool {
        let Some(support) = state.survive_support() else { return true };
        let under = support.relative(pos);
        // A floor set is not sturdiness: `VegetationBlock.mayPlaceOn` asks the block's identity.
        if let SurviveRule::FloorIn = state.survive_rule() {
            return crate::neighbor::supports_vegetation(self.cell(under).block().name());
        }
        // `BaseTorchBlock.canSurvive` asks `Block.canSupportCenter(level, below, UP)` —
        // `SupportType.CENTER`, not the `SupportType.FULL` a wire or a plate asks. A fence post
        // covers the center of its top face though the face is not full, so the torch stands.
        if let SurviveRule::FloorCenter = state.survive_rule() {
            let below = self.cell(under);
            return supports_center_up(&below.block_at(under).shape);
        }
        let sturdy = self.sturdy(under, support.opposite());
        // `RedStoneWireBlock.canSurviveOn` names the hopper on its own: its funnel top is not a
        // sturdy face, and a wire stood on one does not pop.
        if state.block().name() == "redstone_wire" {
            return crate::neighbor::wire_can_survive_on(sturdy, self.cell(under).block().name() == "hopper");
        }
        sturdy
    }
    /// `LevelTicks.hasScheduledTick`: a tick of `block` is pending at `pos`.
    fn has_scheduled_tick(&self, _pos: BlockPos, _block: BlockId) -> bool {
        false
    }
    /// `BlockState.isSolid`, as a portal's frame host asks it.
    fn solid(&self, pos: BlockPos) -> bool { self.cell(pos).is_solid() }
    /// The cell is `NetherPortalBlock.canPortalReplaceBlock`'s: `canBeReplaced()` and no fluid in
    /// it. The fluid is read off the row's own properties — water and lava are the two blocks whose
    /// `level` is their amount, and a waterlogged cell holds one too.
    fn replaceable(&self, pos: BlockPos) -> bool {
        let cell = self.cell(pos);
        let fluid = matches!(cell.block().name(), "water" | "lava") || cell.on("waterlogged");
        cell.rules().can_be_replaced && !fluid
    }
    /// `BlockState.hasProperty(BlockStateProperties.HORIZONTAL_AXIS)`, the POI record filter.
    fn has_horizontal_axis(&self, pos: BlockPos) -> bool { matches!(self.cell(pos).get("axis"), Some("x" | "z")) }
    /// `BlockState.isRedstoneConductor` beside a powered rail.
    fn is_redstone_conductor(&self, pos: BlockPos) -> bool { self.cell(pos).is_redstone_conductor() }
}

/// A plain map world (unset cells are air), for rules run on their own.
impl WorldMut for std::collections::HashMap<BlockPos, StateId> {
    fn cell(&self, pos: BlockPos) -> StateId {
        self.get(&pos).copied().unwrap_or(StateId::AIR)
    }
    fn set(&mut self, pos: BlockPos, cell: StateId) {
        self.insert(pos, cell);
    }
}

pub const DIRECTION: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

impl StateId {
    pub const AIR: Self = Self(0);

    pub fn liquid(name: &str, cell: FluidCell) -> Self {
        const LEVEL_STR: [&str; 16] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15"];
        let lvl = cell.legacy_level() as usize;
        if name == "water" {
            static WATER_LEVELS: OnceLock<[StateId; 16]> = OnceLock::new();
            return WATER_LEVELS.get_or_init(|| {
                let block = BlockId::of("water");
                std::array::from_fn(|i| StateId::of(block, &[("level", LEVEL_STR[i])]))
            })[lvl];
        }
        if name == "lava" {
            static LAVA_LEVELS: OnceLock<[StateId; 16]> = OnceLock::new();
            return LAVA_LEVELS.get_or_init(|| {
                let block = BlockId::of("lava");
                std::array::from_fn(|i| StateId::of(block, &[("level", LEVEL_STR[i])]))
            })[lvl];
        }
        Self::of(BlockId::of(name), &[("level", LEVEL_STR[lvl])])
    }

    pub fn direction(self, name: &str) -> Direction {
        let value = self.get(name).expect("direction property");
        Direction::ALL[DIRECTION.iter().position(|d| *d == value).expect("direction value")]
    }

    pub fn is_air(self) -> bool { self.rules().is_air }

    /// `BlockState.isSolid`. The table carries the getter only where the jar has a fluid admission
    /// tag; without the column, air is not solid and nothing else moves a body.
    pub fn is_solid(self) -> bool {
        let rules = self.rules();
        rules.fluid_boundary.map_or(!rules.is_air && rules.blocks_motion, |boundary| boundary.solid)
    }

    pub fn is_redstone_conductor(self) -> bool {
        self.rules().redstone_conductor.expect("redstone conductor needs a world context")
    }

    /// `BlockState.is(BlockTags.WALLS)`: every wall the jar registers is named `*_wall` and the
    /// tag holds nothing else, so the name is the row (as `survive_rule` reads its classes).
    pub fn is_wall(self) -> bool {
        self.block().name().ends_with("_wall")
    }

    pub fn is_sturdy(self, face: Direction) -> bool {
        self.rules().sturdy_faces.expect("sturdy face needs a world context") & (1 << face as u8) != 0
    }

    pub fn survive_rule(self) -> SurviveRule {
        let name = self.block().name();
        // `BaseTorchBlock.canSurvive` asks `SupportType.CENTER` on the cell below's UP face;
        // `RedStoneWireBlock.canSurviveOn` and `BasePressurePlateBlock.canSurvive` ask
        // `SupportType.FULL` (the wire names the hopper on its own, handled in `can_survive`).
        if matches!(name, "torch" | "redstone_torch" | "soul_torch" | "copper_torch") {
            return SurviveRule::FloorCenter;
        }
        if matches!(name, "redstone_wire" | "stone_pressure_plate") {
            return SurviveRule::FloorSturdy;
        }
        // `FlowerBlock` declares neither `mayPlaceOn` nor `canSurvive`: the whole family is
        // `VegetationBlock`'s tag question. The rest of `VegetationBlock`'s subclasses (grass,
        // ferns, saplings, berry bushes) override one or the other and are not named yet.
        if FLOWERS.contains(&name) {
            return SurviveRule::FloorIn;
        }
        if ATTACHED.contains(&name) {
            return SurviveRule::Attached;
        }
        SurviveRule::Always
    }

    /// The one face a cell's `updateShape` reads. `Block.updateShape` asks a block whether it can
    /// still stand on the face that holds it, and only when that face is the change:
    /// `TorchBlock.updateShape` reads DOWN, `LadderBlock` the wall behind it (`facing.opposite()`),
    /// `LeverBlock` `getConnectedDirection(state).getOpposite()` -- a floor lever's floor, a wall
    /// lever's wall. `None` for a block with no shape rule, which no change is ever asked about.
    pub fn survive_support(self) -> Option<Direction> {
        match self.survive_rule() {
            SurviveRule::Always => None,
            SurviveRule::FloorSturdy | SurviveRule::FloorCenter | SurviveRule::FloorIn => Some(Direction::Down),
            // `FaceAttachedHorizontalDirectionalBlock.getConnectedDirection`: a ceiling cell hangs
            // from above, a floor cell stands on below, a wall cell holds its facing.
            SurviveRule::Attached => Some(match self.get("face") {
                Some("ceiling") => Direction::Down,
                Some("floor") => Direction::Up,
                _ => self.direction("facing"),
            }.opposite()),
        }
    }

    /// Whether a neighbour change on `changed`'s side re-asks this cell's survival. The jar's
    /// `updateShape` tests the side it stands on and ignores every other one — a floor torch hears
    /// only the cell below it, a ladder only its wall — so a cell does not pop because something
    /// happened beside it. `VegetationBlock.updateShape` is the exception: it re-asks wherever the
    /// change comes from.
    pub fn reasks_survival_on(self, changed: Direction) -> bool {
        matches!(self.survive_rule(), SurviveRule::FloorIn) || self.survive_support() == Some(changed)
    }

    /// `BlockTags.FENCES`, read off the name: every fence the jar has is a `FenceBlock`
    /// (`nether_brick_fence` included), and `FenceGateBlock` is not one.
    pub fn is_fence(self) -> bool { self.block().name().ends_with("_fence") }

    /// `FenceBlock.updateShape`: a fence's four sides are state, and a **horizontal** change writes
    /// the one it names -- `connectsTo(neighbourState, isSideSolid, direction)`:
    ///
    /// - `isSameFence`: another fence of the same family (`BlockTags.WOODEN_FENCES`, which
    ///   `nether_brick_fence` is not in) -- a fence carries no side-solid face, so nothing else
    ///   holds two fences together;
    /// - a `FenceGateBlock` that sits **across** the change: a gate's `facing` is the way through
    ///   it, so the fences beside a gate share no axis with that facing. Nature writes the side
    ///   true for a gate turned across the change and leaves it alone for one turned along it
    ///   (`scenarios/connect/fence_beside_gate_across` and `fence_beside_fence_gate`);
    /// - a side-solid neighbour the jar does not except from connection (`Block.cannotAttach`:
    ///   leaves, a barrier, a pumpkin, a melon, a jack o'lantern).
    ///
    /// `None` when this cell is no fence or the change is not horizontal, which leaves the state
    /// alone.
    pub fn fence_side_after(self, neighbour: Self, direction: Direction, side_sturdy: bool) -> Option<bool> {
        if !self.is_fence() || !direction.is_horizontal() {
            return None;
        }
        let other = neighbour.block().name();
        let same_fence = neighbour.is_fence()
            && (other == "nether_brick_fence") == (self.block().name() == "nether_brick_fence");
        Some(same_fence || gate_across(neighbour, direction) || (!cannot_attach(other) && side_sturdy))
    }

    /// `IronBarsBlock`, read off the name: `iron_bars`, the copper bars, and every `*_pane`
    /// (`StainedGlassPaneBlock` is an `IronBarsBlock` too).
    pub fn is_bars(self) -> bool {
        let name = self.block().name();
        name.ends_with("bars") || name.ends_with("_pane")
    }

    /// `WallBlock.connectsTo(neighbour, faceFullSquare, direction)`: another wall of **any**
    /// family (`BlockState.is(BlockTags.WALLS)`, which also carries the fence beside it), a full
    /// face the jar does not except, `IronBarsBlock` (the bars and every pane), and the fence
    /// gate rule above. The wall reads `direction.getOpposite()` where the fence reads
    /// `direction`; both compare axes, so the gate arm is the fence's own (`gate_across`).
    pub fn wall_connects(neighbour: Self, direction: Direction, full_face: bool) -> bool {
        neighbour.is_wall()
            || (!cannot_attach(neighbour.block().name()) && full_face)
            || neighbour.is_bars()
            || gate_across(neighbour, direction)
    }

    /// `IronBarsBlock.updateShape`: a pane's four sides are state as a fence's are, and a
    /// horizontal change writes the one it names -- `attachsTo(neighbourState,
    /// neighbourState.isFaceSturdy(level, neighbourPos, direction.getOpposite()))`: a full face
    /// the jar does not except, any other bars or pane, and a wall. A fence gate is not one of
    /// them, so the pane's row is the wall's without the gate.
    pub fn bars_side_after(self, neighbour: Self, direction: Direction, full_face: bool) -> Option<bool> {
        if !self.is_bars() || !direction.is_horizontal() {
            return None;
        }
        Some((!cannot_attach(neighbour.block().name()) && full_face) || neighbour.is_bars() || neighbour.is_wall())
    }

    /// `WallBlock.updateShape`: `DOWN` is the base's, and a wall stands on nothing (`@34-60`);
    /// `UP` is `topUpdate`, which rewrites the post alone; any other change rewrites the one side
    /// it names -- the other three are the state's own (`isConnected`) -- and then the post.
    ///
    /// The arm a side writes is `LOW` unless the cell above covers it: `makeWallState` asks
    /// `isCovered(above's DOWN face, TEST_SHAPES_WALL[side])`, and the law's test is the whole
    /// face (`sturdy_faces`' DOWN bit, `SupportType.FULL`), so an arm under a full block goes
    /// `TALL` and an arm under nothing, or under a shape narrower than the arm's strip, stays
    /// `LOW`. A partial cover (`wall_above_arm`, a wall's arms over an arm) is a lead.
    pub fn wall_shape_after(self, neighbour: Self, direction: Direction, full_face: bool, above: Self) -> Option<Self> {
        if !self.is_wall() || direction == Direction::Down {
            return None;
        }
        let mut next = self;
        if direction.is_horizontal() {
            let side = match Self::wall_connects(neighbour, direction, full_face) {
                false => "none",
                true if above.face_full(Direction::Down) => "tall",
                true => "low",
            };
            next = next.with(DIRECTION[direction as usize], side);
        }
        Some(next.with_bool("up", next.wall_raises_post(above)))
    }

    /// `WallBlock.shouldRaisePost`: a wall above that still carries its own post keeps this one's
    /// (`UP` pairs), so does a cell with no arms at all and an uneven junction (an end, a corner,
    /// a T); a straight run of `TALL` arms drops it; otherwise the cell above decides by covering
    /// the post's own square (`TEST_SHAPE_POST`), which the law reads as a full face or one of
    /// `BlockTags.WALL_POST_OVERRIDE`'s blocks.
    fn wall_raises_post(self, above: Self) -> bool {
        if above.is_wall() && above.on("up") {
            return true;
        }
        let side = ["north", "east", "south", "west"].map(|name| self.get(name).unwrap_or("none"));
        let [n, e, s, w] = side.map(|side| side != "none");
        if !(n || e || s || w) || n != s || e != w {
            return true;
        }
        let [n, e, s, w] = side.map(|side| side == "tall");
        if n && s || e && w {
            return false;
        }
        above.face_full(Direction::Down) || wall_post_override(above.block().name())
    }

    /// `BlockState.isFaceSturdy(level, pos, face)` (`SupportType.FULL`) from the jar's row: a state
    /// whose mask the jar would not answer without a world (`moving_piston`, a shulker box) has no
    /// full face, which is what the shape site asks of a neighbour.
    pub fn face_full(self, face: Direction) -> bool {
        self.rules().sturdy_faces.is_some_and(|mask| mask & (1 << face as u8) != 0)
    }

    pub fn is_waterlogged_container(self) -> bool {
        self.rules().water_container == WaterContainer::Accepts
    }

    pub fn piston_kind(self) -> PistonKind {
        let extended = || self.on("extended");
        match self.block().name() {
            "obsidian" => PistonKind::Obsidian, "crying_obsidian" => PistonKind::CryingObsidian,
            "respawn_anchor" => PistonKind::RespawnAnchor, "reinforced_deepslate" => PistonKind::ReinforcedDeepslate,
            "slime_block" => PistonKind::SlimeBlock, "honey_block" => PistonKind::HoneyBlock,
            "piston" => PistonKind::Piston { extended: extended() }, "sticky_piston" => PistonKind::StickyPiston { extended: extended() },
            "piston_head" => PistonKind::PistonHead, "moving_piston" => PistonKind::MovingPiston,
            _ => PistonKind::Other,
        }
    }

    pub fn as_piston_block(self) -> PistonBlock {
        let props = self.rules();
        PistonBlock {
            air: props.is_air,
            destroy_speed: props.destroy_speed,
            has_block_entity: props.has_block_entity,
            push_reaction: props.push_reaction,
            kind: self.piston_kind(),
        }
    }
}

/// `FenceGateBlock.connectsToDirection(state, side)`: a gate read from the side a fence or a wall
/// stands on. Its `facing` is the way through it, so a gate **across** the change connects and one
/// turned along it does not (nature, `scenarios/connect/fence_beside_gate_across`).
fn gate_across(neighbour: StateId, direction: Direction) -> bool {
    neighbour.block().name().ends_with("_fence_gate")
        && neighbour.get("facing").is_some_and(|_| neighbour.direction("facing").axis() != direction.axis())
}

/// `Block.isExceptionForConnection` (`cannotAttach`): the blocks a fence or a wall never joins,
/// whatever face they present.
fn cannot_attach(name: &str) -> bool {
    name.ends_with("_leaves")
        || matches!(name, "barrier" | "carved_pumpkin" | "jack_o_lantern" | "melon" | "pumpkin")
}

/// `BlockTags.WALL_POST_OVERRIDE`, read off the names: the tag holds four torches, `tripwire`,
/// `cactus_flower`, and everything in `#signs`, `#banners` and `#pressure_plates`.
fn wall_post_override(name: &str) -> bool {
    matches!(name, "torch" | "soul_torch" | "redstone_torch" | "copper_torch" | "tripwire" | "cactus_flower")
        || name.ends_with("_sign")
        || name.ends_with("_banner")
        || name.ends_with("_pressure_plate")
}

#[cfg(test)]
mod capability_tests {
    use super::*;

    #[test]
    fn jar_states_expose_expected_capabilities() {
        let cap = |name: &str| BlockId::of(name).default_state().capabilities();

        let air = cap("air");
        assert!(!air.contains(StateCapabilities::COLLIDABLE));
        assert!(air.contains(StateCapabilities::REPLACEABLE));

        let stone = cap("stone");
        assert!(stone.contains(
            StateCapabilities::COLLIDABLE
                .union(StateCapabilities::FULL_CUBE)
                .union(StateCapabilities::REDSTONE_CONDUCTOR)
                .union(StateCapabilities::PUSHABLE_NORMAL)
                .union(StateCapabilities::MINABLE)
                .union(StateCapabilities::SUFFOCATING)
        ));

        let slime = cap("slime_block");
        assert!(slime.contains(
            StateCapabilities::COLLIDABLE
                .union(StateCapabilities::FULL_CUBE)
                .union(StateCapabilities::BOUNCY)
                .union(StateCapabilities::CANCELS_FALL_DAMAGE)
                .union(StateCapabilities::SLIPPERY_OR_FRICTION)
        ));

        let honey = cap("honey_block");
        assert!(honey.contains(
            StateCapabilities::HONEY_SLIDE
                .union(StateCapabilities::CANCELS_FALL_DAMAGE)
                .union(StateCapabilities::SPEED_MODIFIER)
                .union(StateCapabilities::JUMP_MODIFIER)
        ));

        let water = cap("water");
        assert!(water.contains(
            StateCapabilities::FLUID_WATER
                .union(StateCapabilities::CANCELS_FALL_DAMAGE)
                .union(StateCapabilities::EXTINGUISHES_FIRE)
        ));

        let lava = cap("lava");
        assert!(lava.contains(StateCapabilities::FLUID_LAVA.union(StateCapabilities::HURTS_ON_CONTACT)));

        assert!(cap("cobweb").contains(StateCapabilities::STUCK_SLOWDOWN.union(StateCapabilities::CANCELS_FALL_DAMAGE)));
        assert!(cap("powder_snow").contains(StateCapabilities::STUCK_SLOWDOWN.union(StateCapabilities::CANCELS_FALL_DAMAGE)));
        assert!(cap("oak_fence").contains(
            StateCapabilities::COLLIDABLE
                .union(StateCapabilities::COLLIDES_BEYOND_CELL)
                .union(StateCapabilities::FLAMMABLE)
        ));
        assert!(cap("ladder").contains(StateCapabilities::CLIMBABLE.union(StateCapabilities::CANCELS_FALL_DAMAGE)));
        assert!(cap("magma_block").contains(StateCapabilities::HURTS_ON_CONTACT));
        assert!(cap("nether_portal").contains(StateCapabilities::PORTAL_WORMHOLE));
        assert!(cap("redstone_block").contains(StateCapabilities::SIGNAL_SOURCE));
        assert!(cap("obsidian").contains(StateCapabilities::PUSH_IMMOVABLE));
        assert!(cap("moving_piston").contains(
            StateCapabilities::COLLIDABLE
                .union(StateCapabilities::PUSH_IMMOVABLE)
                .union(StateCapabilities::HAS_BLOCK_ENTITY)
        ));
        assert!(cap("bamboo").contains(StateCapabilities::OFFSET_MODEL));
        assert!(cap("scaffolding").contains(StateCapabilities::SCAFFOLDING.union(StateCapabilities::CLIMBABLE)));
    }

    #[test]
    fn combine_slice_and_all_with_capability_match_jar() {
        let slice = [
            BlockId::of("air").default_state(),
            BlockId::of("slime_block").default_state(),
            BlockId::of("magma_block").default_state(),
        ];
        let expected = slice[0]
            .capabilities()
            .union(slice[1].capabilities())
            .union(slice[2].capabilities());
        assert_eq!(StateCapabilities::combine_slice(&slice), expected);

        let cancel_blocks: Vec<&'static str> = StateId::all_with_capability(StateCapabilities::CANCELS_FALL_DAMAGE)
            .map(|s| s.block().name())
            .collect();
        for expected_name in ["water", "slime_block", "powder_snow", "cobweb", "honey_block", "ladder"] {
            assert!(cancel_blocks.contains(&expected_name), "missing {expected_name}");
        }
        assert!(StateId::count() > 20_000);
    }
}

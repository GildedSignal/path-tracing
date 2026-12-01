//! `fire`: a cell that can burn, beside a cell that is burning, catches with odds that fall as the
//! fire ages; the fire climbs one age rung each scheduled tick and goes out — to air, so a burnt
//! bridge is a wall a plan must place around, never a toll it can cross.
//!
//! Judged: `server-26.2.jar` sha256 `183c0499c5f855570ee487dd38e141a53f0121f83a0b07a3bac2d8b6698823e8`,
//! `net.minecraft.world.level.block.FireBlock` — `getFireTickDelay`, `tick`, `checkBurnOut`,
//! `getIgniteOdds` (both), `getBurnOdds`, `canSurvive`, `isNearRain`, `bootStrap` — with
//! `BaseFireBlock.getState`. Every rate below is a bytecode row (`tests/data/fire.tsv`), and the
//! arithmetic keeps the jar's order: the integer division lands before the add, the max before the
//! chance, the chance before the draw — that order is where these folds break, not the constants.
//!
//! The cell itself is the law's own: `states.tsv:197-198` gives `age` 0..=15 with five joins (east,
//! north, south, up, west — never down), so 512 states, no collision, `Inside::Fire`.

use crate::basis::cell::BlockId;
use crate::neighbor::Direction;

/// The gap to a burning cell's next tick: `30 + nextInt(10)` (`getFireTickDelay@0-11`), scheduled at
/// the head of every tick (`tick@0-10`).
pub const ENTRY: (i32, i32) = (30, 10);

/// A burning cell is one wheel entry, not a step in a cascade: `tick` opens by scheduling itself
/// `ENTRY` ticks on and nothing reads the cell in between (`tick@0-10`), so its wake is
/// `now + 30 + nextInt(10)` and its invalidation set is an edit to the cell, its floor, its sky, or a
/// cell it can reach. The age it will have then is a draw, so the entry carries the next tick and
/// not a death time: a fire's life is bounded, its end is not a closed form.
pub fn next_tick(now: i64, next_int_10: i32) -> i64 {
    now + i64::from(ENTRY.0 + next_int_10)
}

/// The last age: `Math.min(15, …)` caps the climb (`tick@128-143`), and 16 is not a state.
pub const LAST_AGE: i32 = 15;

/// The directions a fire's state joins, in the property order of `states.tsv:197` — there is no
/// `down` among them, so a fire never reaches the cell below it.
pub const REACH: [Direction; 5] =
    [Direction::East, Direction::North, Direction::South, Direction::Up, Direction::West];

/// The rung a fire climbs in one tick: `min(15, age + nextInt(3)/2)`, divided before the add
/// (`tick@134-143`).
pub const STEP: (i32, i32) = (3, 2);

pub fn age_step(age: i32, next_int_3: i32) -> i32 {
    (age + next_int_3 / STEP.1).min(LAST_AGE)
}

/// A cell that catches takes `min(15, age + nextInt(5)/4)` (`tick@600-615`).
pub const CATCH_AGE: (i32, i32) = (5, 4);

pub fn catch_age(age: i32, next_int_5: i32) -> i32 {
    (age + next_int_5 / CATCH_AGE.1).min(LAST_AGE)
}

/// Rain puts a fire out: `nextFloat() < 0.2f + age*0.03f` (`tick@100-117`), and only when the level
/// is raining and rain reaches the cell (`tick@83-95`), never over an infiniburn floor (`@77-79`).
pub const RAIN: (f32, f32) = (0.2, 0.03);

pub fn rain_puts_out(age: i32, next_float: f32) -> bool {
    next_float < RAIN.0 + age as f32 * RAIN.1
}

/// Rain reaches a fire if it reaches the cell or one of its four sides, in the jar's order: the cell,
/// west, east, north, south (`isNearRain@0-57`).
pub const RAIN_SIDES: [Direction; 4] = [
    Direction::West,
    Direction::East,
    Direction::North,
    Direction::South,
];

pub fn near_rain(at: bool, sides: [bool; 4]) -> bool {
    at || sides.iter().any(|&side| side)
}

/// A fire stays where it is if the cell below has a sturdy top or any of the six cells around it can
/// burn (`canSurvive@0-40`, `isValidFireLocation@0-52`).
pub fn survives(sturdy_up: bool, around_can_burn: [bool; 6]) -> bool {
    sturdy_up || around_can_burn.iter().any(|&burns| burns)
}

/// A fire that may not stay is kept by a sturdy floor while its age is at most 3, and removed after
/// — even on that floor (`tick@213-228`).
pub const GRACE: i32 = 3;

pub fn keeps_burning(sturdy_up: bool, age: i32) -> bool {
    sturdy_up && age <= GRACE
}

/// At its last age a fire goes out on `nextInt(4) == 0`, unless the cell below can burn
/// (`tick@233-273`): the end of a fire's life is this draw, not the age alone.
pub const LATE: i32 = 4;

pub fn burns_out_late(age: i32, next_int_4: i32, below_burns: bool) -> bool {
    age == LAST_AGE && next_int_4 == 0 && !below_burns
}

/// The six cells a burning cell tries to burn, in the jar's order — east, west, below, above, north,
/// south — and the odds each is given: 300 for the five, 250 for below and above (`tick@306-412`).
pub const BURN_CHECK: [(Direction, i32); 6] = [
    (Direction::East, 300),
    (Direction::West, 300),
    (Direction::Down, 250),
    (Direction::Up, 250),
    (Direction::North, 300),
    (Direction::South, 300),
];

/// What increased fire burnout takes off every one of those odds (`tick@295-303`): they become 250
/// and 200, and the odds are never clamped — the label's subtraction is the whole of it.
pub const BURNOUT: i32 = -50;

pub fn burn_odds(cell: usize, burnout: bool) -> i32 {
    BURN_CHECK[cell].1 + if burnout { BURNOUT } else { 0 }
}

/// A neighbour burns when `nextInt(odds) < burn` (`checkBurnOut@14-21`); of those it keeps fire when
/// `nextInt(age + 10) < 5` and no rain falls at it (`@35-52`), and it is removed otherwise
/// (`@93-96`). A lit TNT is primed after (`@107-120`) — that is a light, not damage.
pub const RELIGHT: (i32, i32) = (10, 5);

pub fn ignites(next_int_odds: i32, burn: i32) -> bool {
    next_int_odds < burn
}

pub fn relight_bound(age: i32) -> i32 {
    age + RELIGHT.0
}

pub fn relights(next_int_bound: i32) -> bool {
    next_int_bound < RELIGHT.1
}

/// The cells a fire offers itself to, in the jar's scan order — x outer, z middle, y inner,
/// `-1..=1` by `-1..=1` by `-1..=4` — never its own cell (`tick@429-468`): 53 cells.
pub fn spread_cells() -> impl Iterator<Item = (i32, i32, i32)> {
    (-1..=1)
        .flat_map(|dx| (-1..=1).flat_map(move |dz| (-1..=4).map(move |dy| (dx, dy, dz))))
        .filter(|&cell| cell != (0, 0, 0))
}

/// What a fire offers a neighbour: `100`, plus `(dy-1)*100` for a cell above it (`tick@474-493`), so
/// a fire is least likely to take the cell directly beneath the one above it.
pub const TAKE: (i32, i32) = (100, 100);

pub fn spread_odds(dy: i32) -> i32 {
    if dy > 1 {
        TAKE.0 + (dy - 1) * TAKE.1
    } else {
        TAKE.0
    }
}

/// The odds a fire gives an empty cell: the greatest ignite odds of the six cells around it, and 0 in
/// a cell that is not empty (`getIgniteOdds(LevelReader,BlockPos)@0-73`) — a max, never a sum.
pub fn ignite_odds(empty: bool, around: [i32; 6]) -> i32 {
    if empty {
        around.iter().copied().max().unwrap_or(0)
    } else {
        0
    }
}

/// A neighbour's chance to catch: `(ignite + 40 + 7*difficulty) / (age + 30)`, halved under
/// increased fire burnout, all in integers and in that order (`tick@526-558`).
pub const CHANCE: (i32, i32, i32) = (40, 7, 30);

pub fn chance(ignite: i32, difficulty: i32, age: i32, burnout: bool) -> i32 {
    let chance = (ignite + CHANCE.0 + difficulty * CHANCE.1) / (age + CHANCE.2);
    if burnout { chance / 2 } else { chance }
}

/// The draw that decides: the cell catches when `nextInt(odds) <= chance`, and a chance of zero or
/// less skips the draw and never catches (`tick@561-577`).
pub fn catches(next_int_odds: i32, chance: i32) -> bool {
    chance > 0 && next_int_odds <= chance
}

/// What a fire takes to catch and to burn, by block: `bootStrap`'s 175 registrations fold into 11
/// pairs, and the two colour collections into two more — wool (30, 60) and carpet (60, 20)
/// (`bootStrap@1373-1436`). A waterlogged cell and a block `bootStrap` never named are both 0
/// (`getIgniteOdds@0-27`, `getBurnOdds@0-27`), so stone refuses fire rather than resisting it.
#[rustfmt::skip]
pub fn odds(block: BlockId) -> (i32, i32) {
    let name = block.name();
    if name.ends_with("_wool") { return (30, 60); }
    if name.ends_with("_carpet") { return (60, 20); }
    match name {
        // (5, 5)
        "acacia_log" | "acacia_wood" | "bamboo_block" | "birch_log" | "birch_wood" | "cherry_log"
        | "cherry_wood" | "coal_block" | "dark_oak_log" | "dark_oak_wood" | "jungle_log" | "jungle_wood"
        | "mangrove_log" | "mangrove_wood" | "oak_log" | "oak_wood" | "pale_oak_log" | "pale_oak_wood"
        | "spruce_log" | "spruce_wood" | "stripped_acacia_log" | "stripped_acacia_wood" | "stripped_bamboo_block" | "stripped_birch_log"
        | "stripped_birch_wood" | "stripped_cherry_log" | "stripped_cherry_wood" | "stripped_dark_oak_log" | "stripped_dark_oak_wood" | "stripped_jungle_log"
        | "stripped_jungle_wood" | "stripped_mangrove_log" | "stripped_mangrove_wood" | "stripped_oak_log" | "stripped_oak_wood" | "stripped_pale_oak_log"
        | "stripped_pale_oak_wood" | "stripped_spruce_log" | "stripped_spruce_wood"
        => (5, 5),
        // (5, 20)
        "acacia_fence" | "acacia_fence_gate" | "acacia_planks" | "acacia_slab" | "acacia_stairs" | "bamboo_fence"
        | "bamboo_fence_gate" | "bamboo_mosaic" | "bamboo_mosaic_slab" | "bamboo_mosaic_stairs" | "bamboo_planks" | "bamboo_slab"
        | "bamboo_stairs" | "beehive" | "birch_fence" | "birch_fence_gate" | "birch_planks" | "birch_slab"
        | "birch_stairs" | "cherry_fence" | "cherry_fence_gate" | "cherry_planks" | "cherry_slab" | "cherry_stairs"
        | "composter" | "dark_oak_fence" | "dark_oak_fence_gate" | "dark_oak_planks" | "dark_oak_slab" | "dark_oak_stairs"
        | "jungle_fence" | "jungle_fence_gate" | "jungle_planks" | "jungle_slab" | "jungle_stairs" | "mangrove_fence"
        | "mangrove_fence_gate" | "mangrove_planks" | "mangrove_roots" | "mangrove_slab" | "mangrove_stairs" | "oak_fence"
        | "oak_fence_gate" | "oak_planks" | "oak_slab" | "oak_stairs" | "pale_oak_fence" | "pale_oak_fence_gate"
        | "pale_oak_planks" | "pale_oak_slab" | "pale_oak_stairs" | "spruce_fence" | "spruce_fence_gate" | "spruce_planks"
        | "spruce_slab" | "spruce_stairs"
        => (5, 20),
        // (5, 100)
        "pale_hanging_moss" | "pale_moss_block" | "pale_moss_carpet"
        => (5, 100),
        // (15, 20)
        "target"
        => (15, 20),
        // (15, 60)
        "cave_vines" | "cave_vines_plant"
        => (15, 60),
        // (15, 100)
        "glow_lichen" | "tnt" | "vine"
        => (15, 100),
        // (30, 20)
        "acacia_shelf" | "bamboo_shelf" | "bee_nest" | "birch_shelf" | "bookshelf" | "cherry_shelf"
        | "dark_oak_shelf" | "jungle_shelf" | "lectern" | "mangrove_shelf" | "oak_shelf" | "pale_oak_shelf"
        | "spruce_shelf"
        => (30, 20),
        // (30, 60)
        "acacia_leaves" | "azalea" | "azalea_leaves" | "birch_leaves" | "cherry_leaves" | "dark_oak_leaves"
        | "dried_kelp_block" | "flowering_azalea" | "flowering_azalea_leaves" | "hanging_roots" | "jungle_leaves" | "mangrove_leaves"
        | "oak_leaves" | "pale_oak_leaves" | "spruce_leaves"
        => (30, 60),
        // (60, 20)
        "hay_block"
        => (60, 20),
        // (60, 60)
        "bamboo" | "scaffolding"
        => (60, 60),
        // (60, 100)
        "allium" | "azure_bluet" | "big_dripleaf" | "big_dripleaf_stem" | "blue_orchid" | "bush"
        | "cactus_flower" | "closed_eyeblossom" | "cornflower" | "dandelion" | "dead_bush" | "fern"
        | "firefly_bush" | "golden_dandelion" | "large_fern" | "leaf_litter" | "lilac" | "lily_of_the_valley"
        | "open_eyeblossom" | "orange_tulip" | "oxeye_daisy" | "peony" | "pink_petals" | "pink_tulip"
        | "pitcher_plant" | "poppy" | "red_tulip" | "rose_bush" | "short_dry_grass" | "short_grass"
        | "small_dripleaf" | "spore_blossom" | "sunflower" | "sweet_berry_bush" | "tall_dry_grass" | "tall_grass"
        | "torchflower" | "white_tulip" | "wildflowers" | "wither_rose"
        => (60, 100),
        _ => (0, 0),
    }
}

/// `ServerLevel.canSpreadFireAround`: a burning cell only burns where a player is near — the
/// `fire_spread_radius_around_player` rule, 128 by default and `-1` for the whole world
/// (`GameRules.registerInteger`: 128, min -1). A world with no player in it therefore owes a fire
/// only its turn: `tick` names the next one and returns, so the age, the burn-out and the 53-cell
/// scan are all behind this gate.
pub const NEAR_PLAYER_RADIUS: i32 = 128;

pub fn can_spread_fire_around(radius: i32, player_within_radius: bool) -> bool {
    radius < 0 || player_within_radius
}

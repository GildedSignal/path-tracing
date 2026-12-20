//! `fire`: a cell that can burn, beside a cell that is burning, catches with odds that fall as the
//! fire ages; the fire climbs one age rung each scheduled tick and goes out — to air, so a burnt
//! bridge is a wall a plan must place around, never a toll it can cross.
//!
//! Judged: `server-26.2.jar` sha256 `183c0499c5f855570ee487dd38e141a53f0121f83a0b07a3bac2d8b6698823e8`,
//! `net.minecraft.world.level.block.FireBlock` — `getFireTickDelay`, `tick`, `checkBurnOut`,
//! `canSurvive`, `isNearRain`, `bootStrap` — with `BaseFireBlock.getState`. Every rate below is a
//! bytecode row (`tests/data/fire.tsv`), and the arithmetic keeps the jar's order: the integer
//! division lands before the add, the max before the chance, the chance before the draw — that order
//! is where these folds break, not the constants.
//!
//! What a block takes to catch and to burn is not here: `getIgniteOdds` and `getBurnOdds` are
//! `bootStrap`'s registrations, so they are a column of the block's row (`burn.tsv`,
//! `BlockId::odds`), and the cells a fire offers itself to are `ray::cells_in`'s walk. The module is
//! the clock and the odds-to-draw arithmetic over those two rows.
//!
//! The cell itself is the law's own: `states.tsv:197-198` gives `age` 0..=15 with five joins (east,
//! north, south, up, west — never down), so 512 states, no collision, `Inside::Fire`.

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

/// The age ladder: `min(15, age + nextInt(bound)/divisor)`, the division before the add and the last
/// age the cap. Two rows climb it — a burning cell one rung a tick (`STEP`, `tick@134-143`) and a
/// cell that catches, from its ignite draw (`CATCH_AGE`, `tick@600-615`).
pub const STEP: (i32, i32) = (3, 2);

pub const CATCH_AGE: (i32, i32) = (5, 4);

/// The rung a row of the ladder reaches: its own divisor, the same cap.
pub fn climb(age: i32, draw: i32, (_, divisor): (i32, i32)) -> i32 {
    (age + draw / divisor).min(LAST_AGE)
}

/// Rain puts a fire out: `nextFloat() < 0.2f + age*0.03f` (`tick@100-117`), and only when the level
/// is raining and rain reaches the cell (`tick@83-95`), never over an infiniburn floor (`@77-79`).
pub const RAIN: (f32, f32) = (0.2, 0.03);

/// `DimensionType.infiniburn` at the cell below the fire — the tag each dimension type names
/// (`data/minecraft/dimension_type/*.json`): the overworld's and the nether's is
/// `#minecraft:infiniburn_overworld` (netherrack, magma block), and the End's
/// `#minecraft:infiniburn_end` adds bedrock (`data/minecraft/tags/block/infiniburn_*.json`).
/// `end` is the level being the End.
pub fn infiniburn_below(end: bool, below_block: &str) -> bool {
    matches!(below_block, "netherrack" | "magma_block") || (end && below_block == "bedrock")
}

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


/// `ServerLevel.canSpreadFireAround`: a burning cell only burns where a player is near — the
/// `fire_spread_radius_around_player` rule, 128 by default and `-1` for the whole world
/// (`GameRules.registerInteger`: 128, min -1). A world with no player in it therefore owes a fire
/// only its turn: `tick` names the next one and returns, so the age, the burn-out and the 53-cell
/// scan are all behind this gate.
pub const NEAR_PLAYER_RADIUS: i32 = 128;

pub fn can_spread_fire_around(radius: i32, player_within_radius: bool) -> bool {
    radius < 0 || player_within_radius
}

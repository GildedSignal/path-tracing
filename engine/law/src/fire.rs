//! `fire`: a cell burns, ages, reaches what it can reach, and goes out. What it leaves is air, so a
//! burnt bridge is a barrier a plan must pay a placement for, never a toll it can walk over.
//!
//! The law's own jar-generated block tables pin what a fire cell *is* (`states.tsv:197-198`,
//! `census.tsv:408,949`, `models.tsv:4,116`, `rules.tsv:198`, and the hook at `basis/cell.rs:385`):
//! `age` 0..=15 with five joins — east, north, south, up, west, never down — so 16 × 2^5 = 512
//! states; no collision shape and the whole cell hurts a body (`Inside::Fire`); soul fire has one
//! state, so it has no age to climb and can only be put out.
//!
//! What no table here pins is every *rate*: the delay between a fire's ticks, the burn and ignite
//! odds, the rain rule, and the order of the three extinguishers. This tree has no dossier under
//! `lab/results/`, no recording and no crate line for them, so they are this file's arguments and
//! never its literals: `draw` is the row's answer, drawn where the row is written, exactly as
//! `fluid::spread_delay` takes `next_int_4` already drawn. `tests/data/fire.tsv` holds only the rows
//! the block tables can judge, and says so.

use crate::basis::clock::Clock;
use crate::neighbor::Direction;

/// The fire block's `age` values are 0..=15 (`states.tsv:197`), so 15 is the last age and 16 is not
/// a state a fire can be in.
///
/// A fire reads no light, and that is a jar fact, not a gap: `FireBlock` and `BaseFireBlock` name no
/// brightness at all (zero references to `getBrightness`, `getRawBrightness` or `LightLayer` in
/// either class), so its rates are flammability of its neighbours and the weather, and the plane has
/// nothing to answer here. What a fire is *fed* by is `Sight::fed`, which the world decides.
pub const LAST_AGE: i32 = 15;

/// The age is `basis::clock`'s counter with the fire's row: one a tick, firing on reaching the age
/// the state table does not have. Its siblings are `COOLDOWN`, `FOOD_SATURATED`, `FOOD_FED`, `AIR`.
pub const AGE: Clock = Clock { step: 1, at: LAST_AGE + 1, reset: 0 };

/// The directions a fire's state joins, in the property order of `states.tsv:197`. There is no
/// `down` among them, so a fire never reaches the cell below it.
pub const REACH: [Direction; 5] =
    [Direction::East, Direction::North, Direction::South, Direction::Up, Direction::West];

/// Why a fire is out. A cell that burned is air: the block it held is destroyed, not dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gone {
    /// It reached its last age and burned out.
    Burnt,
    /// Rain or thunder reached it.
    Rain,
    /// Water was in the cell or in a cell it joins to.
    Water,
    /// Nothing under it or beside it can burn, so nothing feeds it.
    NoFuel,
}

/// A burning cell. Soul fire has one state and no `age` property, so it has no age at all: the type
/// does not let one be written for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fire {
    Burning { age: i32 },
    Soul,
}

impl Fire {
    /// A fire that has just taken a cell: the state's default, age 0 (`defaults.txt:403`).
    pub const fn new(soul: bool) -> Self { if soul { Self::Soul } else { Self::Burning { age: 0 } } }

    /// The age it carries, for the states that have one.
    pub const fn age(self) -> Option<i32> { match self { Self::Burning { age } => Some(age), Self::Soul => None } }
}

/// What the world answers a burning cell, all of it decided outside this file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sight {
    /// Rain or thunder reaches the cell.
    pub rain: bool,
    /// Water is in the cell or in a cell it joins to.
    pub water: bool,
    /// Something that can burn is under it or beside it.
    pub fed: bool,
    /// The cells `REACH` names, in `REACH` order: the row's answer for that cell's block — its odds,
    /// read from the cell under it and around it and from the sky.
    pub may_take: [bool; 5],
}

/// One tick's answer: the cell burns on at an age and takes cells, or it is out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// Still burning. `age` is `None` for soul fire, which has none. `take` is in `REACH` order.
    Burns { age: Option<i32>, take: [bool; 5] },
    /// Out; the cell becomes air.
    Out(Gone),
}

/// One tick of a burning cell, in the order this port runs it: it is put out first (rain, then water,
/// then no fuel), then it ages, then it reaches. Which of the three is checked first, and whether a
/// fire that dies on this tick still reaches, are not witnessed anywhere in this tree — the rows in
/// `tests/data/fire.tsv` cannot judge them, and its header says so.
pub fn tick(fire: Fire, sight: Sight, mut draw: impl FnMut(Direction) -> bool) -> Next {
    let gone = if sight.rain {
        Some(Gone::Rain)
    } else if sight.water {
        Some(Gone::Water)
    } else if !sight.fed {
        Some(Gone::NoFuel)
    } else {
        None
    };
    let mut age = None;
    if let Fire::Burning { age: current } = fire {
        if gone.is_none() {
            let mut next = current;
            if AGE.tick(&mut next) { return Next::Out(Gone::Burnt); }
            age = Some(next);
        }
    }
    match gone {
        Some(gone) => Next::Out(gone),
        None => Next::Burns { age, take: std::array::from_fn(|i| sight.may_take[i] && draw(REACH[i])) },
    }
}

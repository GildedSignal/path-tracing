//! cooking: a station's counter runs while an ingredient sits in it; at the row's tick the
//! ingredient becomes the output and the counter starts again; when the ingredient changes the
//! counter starts again from zero.
//!
//! The counting is `basis::clock`'s, exactly: `step +1`, `at` = the row's `ticks`, reset to 0 on
//! firing (basis/clock.rs:17-26). What this file adds is the row, and the *second* reset the clock
//! does not have: the count belongs to the ingredient, so a new ingredient returns it to zero
//! without firing.
//!
//! The five stations are rows, not code paths: furnace, smoker, blast furnace and campfire differ
//! only in which rows their block draws, and in the row's `ticks` (the jar's 26.3 data says 200 for
//! the first three and 600 for the campfire). The brewing stand has no data-driven row at all —
//! its mixes are code, and no dossier exists here — so the station is named and left without rows.
//!
//! Not this behaviour, and deliberately absent: fuel (`litTime`), the experience a row grants, the
//! output slot's capacity, and the campfire's four slots. Each of those is another generator; a row
//! here says only "this much in, this many ticks, that much out".

use crate::basis::clock::Crossing;

/// A station that cooks. It selects rows and nothing else; two stations may hold the same
/// (ingredient, output) at the same `ticks` and still be different rows (beef is furnace, smoker
/// and campfire).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    Furnace,
    Smoker,
    BlastFurnace,
    Campfire,
    BrewingStand,
}

/// One cooking row: the ingredient keys it accepts, the tick its counter fires at, and what comes
/// out. `inputs` is a set: an ingredient may be a plain item, a `#tag` key the item carries, or a
/// list of sixteen tools that all smelt to one nugget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recipe<'a> {
    pub station: Station,
    pub inputs: &'a [&'a str],
    pub ticks: i32,
    pub output: &'a str,
}

impl<'a> Recipe<'a> {
    /// The counter one tick of this row runs. The row is the clock's parameter set, nothing more.
    #[inline]
    pub const fn clock(&self) -> Crossing<i32> {
        Crossing { step: 1, at: self.ticks, land: 0 }
    }
}

/// The row a station draws for a full slot: the first row of that station whose ingredient names
/// the `item` or one of the `tags` it carries. Resolving a `#tag` to the items it holds is the item
/// registry's job, not a row's: the caller passes the keys the held item answers to.
pub fn row<'a, 'b>(
    rows: &'b [Recipe<'a>],
    station: Station,
    item: &str,
    tags: &[&str],
) -> Option<&'b Recipe<'a>> {
    rows.iter().find(|row| {
        row.station == station && row.inputs.iter().any(|key| *key == item || tags.iter().any(|tag| tag == key))
    })
}

/// One station's slot and counter. `input` is the key the count belongs to; `progress` is the
/// counter. Nothing else of a station is state, and the default is an empty slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cook<'a> {
    /// The ingredient key the count belongs to; `None` is an empty slot.
    pub input: Option<&'a str>,
    /// The counter: `basis::clock`'s value, one per cooking slot.
    pub progress: i32,
}

impl<'a> Cook<'a> {
    /// The slot was written. The same ingredient keeps the count — a counter that restarted on
    /// every write would never finish — and any other ingredient (or an emptied slot) starts it
    /// again at zero. This is the reset a clock does not have.
    pub fn set_input(&mut self, input: Option<&'a str>) {
        if input != self.input {
            self.input = input;
            self.progress = 0;
        }
    }

    /// One tick. `row` is `row(rows, station, input, tags)`, or `None` when this tick cannot cook
    /// for any reason the caller knows (empty slot, no row for the ingredient, no fuel, a full
    /// output) — a tick that cannot cook returns the count to zero without producing anything.
    pub fn tick(&mut self, row: Option<&Recipe<'a>>) -> Option<&'a str> {
        let Some(row) = row else {
            self.progress = 0;
            return None;
        };
        row.clock().tick(&mut self.progress).then_some(row.output)
    }
}

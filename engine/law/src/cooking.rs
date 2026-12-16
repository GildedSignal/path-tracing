//! cooking: a station's counter runs while an ingredient sits in it; at the station's tick the
//! ingredient becomes the row's output and the count lands on zero; when the ingredient changes the
//! count starts again.
//!
//! The counting is `basis::clock`'s, exactly: a [`Crossing`] of `step +1` firing at the station's
//! tick and landing on `0`. The **station** owns the tick — the jar's 26.3 data states one
//! `cookingtime` on every row a station draws (200 for the furnace, the smoker and the blast furnace,
//! 600 for the campfire) — so a recipe row is only its keys and its output. What this file adds to
//! the clock is the row, and the *second* reset the clock does not have: the count belongs to the
//! ingredient, so a new ingredient returns it to zero without firing.
//!
//! Not this behaviour, and deliberately absent: fuel (`litTime`), the experience a row grants, the
//! output slot's capacity, and the campfire's four slots. Each of those is another generator; a slot
//! here says only "this much in, this many ticks, that much out". The brewing stand is not this
//! behaviour either — its mixes are code and no dossier exists here — so it has no station and no row.

use crate::basis::clock::Crossing;

/// A station that cooks: the tick its counter fires at, and nothing else. It selects rows, and two
/// stations may hold the same (ingredient, output) at the same tick and still be different rows (beef
/// is furnace, smoker and campfire).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    Furnace,
    Smoker,
    BlastFurnace,
    Campfire,
}

impl Station {
    /// The counter every row the station draws runs: `+1` a tick, firing at the station's tick and
    /// landing on zero. One fact for the station, not 116 rows restating it.
    #[inline]
    pub const fn clock(self) -> Crossing<i32> {
        Crossing { step: 1, at: match self { Self::Campfire => 600, Self::Furnace | Self::Smoker | Self::BlastFurnace => 200 }, land: 0 }
    }
}

/// One cooking row: the ingredient keys the station accepts, and what comes out. `inputs` is a set: an
/// ingredient may be a plain item, a `#tag` key the item carries, or a list of sixteen tools that all
/// smelt to one nugget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recipe<'a> {
    pub station: Station,
    pub inputs: &'a [&'a str],
    pub output: &'a str,
}

/// The row a station draws for a full slot: the first row of that station whose ingredient names the
/// `item` or one of the `tags` it carries. Resolving a `#tag` to the items it holds is the item
/// registry's job, not a row's: the caller passes the keys the held item answers to.
pub fn row<'a, 'b>(rows: &'b [Recipe<'a>], station: Station, item: &str, tags: &[&str]) -> Option<&'b Recipe<'a>> {
    rows.iter().find(|row| row.station == station && row.inputs.iter().any(|key| *key == item || tags.contains(key)))
}

/// One station's slot and counter. `input` is the key the count belongs to; `progress` is the
/// counter. Nothing else is state, and the default is an empty slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cook<'a> {
    /// The ingredient key the count belongs to; `None` is an empty slot.
    pub input: Option<&'a str>,
    /// The counter: `basis::clock`'s value, one per cooking slot.
    pub progress: i32,
}

impl<'a> Cook<'a> {
    /// The slot was written. The same ingredient keeps the count — a counter that restarted on every
    /// write would never finish — and any other ingredient (or an emptied slot) starts it again at
    /// zero. This is the reset a clock does not have.
    pub fn set_input(&mut self, input: Option<&'a str>) {
        if input != self.input {
            self.input = input;
            self.progress = 0;
        }
    }

    /// One tick. `row` is `row(rows, station, input, tags)`, or `None` when this tick cannot cook for
    /// any reason the caller knows (empty slot, no row for the ingredient, no fuel, a full output) — a
    /// tick that cannot cook returns the count to zero without producing anything.
    pub fn tick(&mut self, row: Option<&Recipe<'a>>) -> Option<&'a str> {
        let Some(row) = row else {
            self.progress = 0;
            return None;
        };
        row.station.clock().tick(&mut self.progress).then_some(row.output)
    }
}

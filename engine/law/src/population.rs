//! `population`: creatures appear from nothing and vanish, and the count settles to a cap.
//!
//! One relaxation over the loaded cell graph, not a rule per creature. The state is an
//! integer field (`field[cell]` = how many stand in that cell) with a bound (`cap`) on
//! the field's own sum, and each tick is two passes in a fixed order: the **timer pass**
//! ages every unrefreshed resident, drops the expired and decrements its cell; the
//! **attempt pass** spends `attempts` draws, each naming a cell, and a draw holds only
//! when the cell's validity predicate accepts it and the region is still under the cap.
//! A rejected draw is spent, never retried on another cell.
//!
//! The rule is data — `Rule { attempts, cap, lifetime }` plus two callbacks: where a draw
//! lands, and whether a cell can hold a creature. Nothing matches on a kind, nothing
//! reads a block, nothing allocates, and the total is the field's own sum rather than a
//! stored counter, so it cannot drift from the field.
//!
//! Nothing diffuses. A fluid level moves *between* neighbouring cells, so a levelling
//! reads the neighbour graph (`fluid.rs:281`); a population only adds and removes, so
//! the graph enters through the cell indices and the predicate alone. That is the whole
//! difference between the two relaxations, and why this file has no neighbour list: the
//! shape is shared, the operator is not. The same shape is the crowd's: a count of
//! bodies in a box, a bound, and a roll that fires only at the bound
//! (`entity_contact.rs:270-278`).
//!
//! What settles is the count, not the identities. At the cap with a finite `lifetime`
//! the total holds while a resident expires and a draw refills its cell every `lifetime`
//! ticks — `Settled::at_rest` stays false and the total never moves. With no expiry (a
//! persistent population, or a `lifetime` longer than the run) the state stops changing
//! outright. Both are the fixed point of the same recurrence.
//!
//! Not judged here, because this crate holds no witness for it: the numbers. No dossier,
//! harness output, recording or jar table for natural spawning exists under `lab/results/`
//! (that directory holds only `README.md`), so `attempts`, `cap` and `lifetime` are
//! arguments and every row that fixes a value is reconstructed from an implementation
//! already in this crate — the item despawn timer (`items.rs:377,471,474`) and the
//! cramming cap (`entity_contact.rs:23-28,270-278`). The distance-to-player despawn, the
//! light and heightmap gates, and the per-category caps are predicates and numbers a
//! caller supplies; none of them is written here.

/// The settling rule for one region. Its rows are the parameters; there is no per-kind code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    /// Draws spent per tick over the loaded graph.
    pub attempts: u32,
    /// The most the region may hold at once.
    pub cap: i32,
    /// Ticks an unrefreshed resident survives; a persistent one ignores the timer.
    pub lifetime: i32,
}

/// One live creature: the cell it stands in, how long it has gone unrefreshed, and whether
/// it is exempt from the timer — the same exemption a dropped item spells
/// `age == INFINITE_LIFETIME_AGE` (`items.rs:378,471`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resident {
    pub cell: u32,
    pub age: i32,
    pub persistent: bool,
}

/// What one tick moved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settled {
    pub spawns: u32,
    pub despawns: u32,
}

impl Settled {
    /// Nothing appeared and nothing vanished: the field is at its fixed point.
    #[inline(always)]
    pub fn at_rest(self) -> bool { self.spawns == 0 && self.despawns == 0 }
}

/// The timer's one question: an unrefreshed resident goes at `age >= lifetime`.
#[inline(always)]
pub fn expired(age: i32, lifetime: i32, persistent: bool) -> bool { !persistent && age >= lifetime }

/// The region's population, derived from the field that holds it.
#[inline(always)]
pub fn total(field: &[i32]) -> i32 { field.iter().sum() }

/// One tick of the relaxation: the timer pass, then the attempt pass.
///
/// `field` is the state (`field[cell] >= 0`, the cell graph's counts). `residents[..live]`
/// are the live records, compacted to the front, in their old order. Returns the new live
/// count and what moved.
pub fn relax(
    field: &mut [i32],
    residents: &mut [Resident],
    live: usize,
    rule: Rule,
    mut valid: impl FnMut(u32) -> bool,
    mut draw: impl FnMut(u32) -> Option<u32>,
) -> (usize, Settled) {
    let mut out = Settled::default();
    let end = live.min(residents.len());
    // The timer pass: a survivor is written back in its old order, so the arena stays
    // compact and the field stays in step with it.
    let mut keep = 0usize;
    for read in 0..end {
        let mut r = residents[read];
        if !r.persistent {
            r.age += 1;
            if expired(r.age, rule.lifetime, r.persistent) {
                if let Some(count) = field.get_mut(r.cell as usize) { *count -= 1; }
                out.despawns += 1;
                continue;
            }
        }
        residents[keep] = r;
        keep += 1;
    }
    // The attempt pass: the cap and the arena are the only stops; a refused draw is spent.
    let mut held = total(field);
    for attempt in 0..rule.attempts {
        if keep == residents.len() || held >= rule.cap { break; }
        let Some(cell) = draw(attempt) else { continue };
        let Some(count) = field.get_mut(cell as usize) else { continue };
        if !valid(cell) { continue; }
        *count += 1;
        held += 1;
        residents[keep] = Resident { cell, age: 0, persistent: false };
        keep += 1;
        out.spawns += 1;
    }
    (keep, out)
}

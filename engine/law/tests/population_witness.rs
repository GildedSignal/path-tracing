//! `population_witness`: one row of `data/population.tsv` is one observation.
//!
//! No jar row and no recording for natural spawning exists in this repository
//! (`lab/results/` holds only `README.md`; `lab/tracks/*.json` hold A/B points and no
//! entities), so every expected value here is derived by hand from the clause the row
//! names, and two families are not literals at all but equality checks against the
//! crate's own jar-pinned code: `P_TIMER_EQ_ITEM` against `items::tick`'s despawn clause,
//! `P_CROWD` against `entity_contact::push_entities`' cap-and-roll gate.
//!
//! Every row also carries the law's own invariant, checked after it runs: the region's
//! total is the field's sum, and the field's sum is the live count. The total is never a
//! stored counter, so the two cannot drift.

use law::entity_contact::{CRAMMING_DAMAGE, ContactEntity, push_entities};
use law::items::{INFINITE_LIFETIME_AGE, ItemBody, LIFETIME, Rest};
use law::population::{Rule, Resident, expired, relax, total};

const TABLE: &str = include_str!("data/population.tsv");

fn num<T: std::str::FromStr>(s: &str) -> T
where T::Err: std::fmt::Debug {
    s.trim().parse().expect("row number")
}

fn cycle(spec: &str) -> Vec<u32> { spec.split(',').map(num).collect() }

fn arena() -> Vec<Resident> { vec![Resident::default(); 128] }

fn holds(mask: u32, cells: usize) -> impl FnMut(u32) -> bool {
    move |cell| (cell as usize) < cells && (mask >> cell) & 1 == 1
}

fn draws(cycle: &[u32]) -> impl FnMut(u32) -> Option<u32> + '_ {
    move |attempt| cycle.get(attempt as usize % cycle.len()).copied()
}

#[test]
fn population_witness() {
    let mut rows = 0usize;
    for (index, raw) in TABLE.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let f: Vec<&str> = line.split('\t').collect();
        let row = index + 1;
        let provenance = *f.last().expect("provenance field");
        assert!(
            ["jar:", "recording:", "derived:"].iter().any(|p| provenance.starts_with(p)),
            "row {row}: undeclared provenance {provenance}"
        );
        rows += 1;
        match f[0] {
            // The cap binds on the region's own sum and is never exceeded; a draw past the
            // loaded graph is spent.
            "P_CAP" => {
                let cells: usize = num(f[2]);
                let rule = Rule { attempts: num(f[3]), cap: num(f[1]), lifetime: i32::MAX };
                let cycle = cycle(f[4]);
                let mut field = vec![0; cells];
                let mut residents = arena();
                let (live, settled) = relax(&mut field, &mut residents, 0, rule, holds(u32::MAX, cells), draws(&cycle));
                assert_eq!(total(&field), live as i32, "row {row}: field vs live");
                assert_eq!(total(&field), num::<i32>(f[5]), "row {row}: total");
                assert_eq!(settled.spawns, num(f[6]), "row {row}: spawns");
            }
            // The validity predicate is the only gate on a draw, and a refused draw is spent.
            "P_VALID" => {
                let cells: usize = num(f[2]);
                let rule = Rule { attempts: num(f[3]), cap: num(f[1]), lifetime: i32::MAX };
                let cycle = cycle(f[4]);
                let mut field = vec![0; cells];
                let mut residents = arena();
                let (live, settled) = relax(&mut field, &mut residents, 0, rule, holds(num(f[5]), cells), draws(&cycle));
                assert_eq!(total(&field), live as i32, "row {row}: field vs live");
                assert_eq!(total(&field), num::<i32>(f[6]), "row {row}: total");
                assert_eq!(settled.spawns, num(f[7]), "row {row}: spawns");
            }
            // The timer: an unrefreshed resident goes at age >= lifetime; a persistent one
            // never ages.
            "P_TIMER" => {
                let rule = Rule { attempts: 0, cap: 8, lifetime: num(f[1]) };
                let mut field = vec![1];
                let mut residents = arena();
                residents[0] = Resident { cell: 0, age: num(f[2]), persistent: f[3] == "1" };
                let mut live = 1usize;
                for _ in 0..num::<u32>(f[4]) {
                    live = relax(&mut field, &mut residents, live, rule, holds(u32::MAX, 1), |_| None).0;
                }
                assert_eq!(live, num::<usize>(f[5]), "row {row}: live");
                assert_eq!(total(&field), live as i32, "row {row}: field vs live");
            }
            // Equality with the crate's despawn, not a literal: the item's `age >= LIFETIME`
            // and its `age == INFINITE_LIFETIME_AGE` exemption are the same rule as `expired`.
            "P_TIMER_EQ_ITEM" => {
                let items_age0: i32 = num(f[1]);
                let persistent = items_age0 == INFINITE_LIFETIME_AGE;
                // The schedule is the rule now: `at_rest` puts the lifetime crossing at
                // `now + (LIFETIME - age)`, so "dead by tick 1" is exactly `age + 1 >= LIFETIME`,
                // the literal this row compared before the countdown became an entry.
                let body = ItemBody { rest: Rest::at_rest(0, 0, 0, items_age0), ..Default::default() };
                let despawned = body.rest.despawn_at.is_some_and(|at| at <= 1);
                let rule = Rule { attempts: 0, cap: 8, lifetime: LIFETIME };
                let mut field = vec![1];
                let mut residents = arena();
                residents[0] = Resident { cell: 0, age: items_age0, persistent };
                let (live, settled) = relax(&mut field, &mut residents, 1, rule, holds(u32::MAX, 1), |_| None);
                let aged = if persistent { items_age0 } else { items_age0 + 1 };
                assert_eq!(expired(aged, LIFETIME, persistent), despawned, "row {row}: expired vs items");
                assert_eq!(live == 0, despawned, "row {row}: the timer disagrees with items::tick");
                assert_eq!(settled.despawns, u32::from(despawned), "row {row}: despawns");
                assert_eq!(despawned, f[2] == "1", "row {row}: expected");
                assert_eq!(total(&field), live as i32, "row {row}: field vs live");
            }
            // The settling run: the count reaches the cap and stops moving, or holds at the
            // cap while the identities cycle.
            "P_SETTLE" => {
                let cells: usize = num(f[3]);
                let rule = Rule { attempts: num(f[4]), cap: num(f[1]), lifetime: num(f[2]) };
                let cycle = cycle(f[5]);
                let mask = num(f[6]);
                let ticks: u32 = num(f[7]);
                let mut field = vec![0; cells];
                let mut residents = arena();
                let mut live = 0usize;
                let (mut spawns, mut despawns, mut at_rest) = (0u32, 0u32, false);
                for _ in 0..ticks {
                    let (next, settled) = relax(&mut field, &mut residents, live, rule, holds(mask, cells), draws(&cycle));
                    live = next;
                    spawns += settled.spawns;
                    despawns += settled.despawns;
                    at_rest = settled.at_rest();
                }
                assert_eq!(total(&field), live as i32, "row {row}: field vs live");
                assert_eq!(total(&field), num::<i32>(f[8]), "row {row}: total");
                assert_eq!(spawns, num(f[9]), "row {row}: spawns");
                assert_eq!(despawns, num(f[10]), "row {row}: despawns");
                assert_eq!(at_rest, f[11] == "1", "row {row}: at rest");
            }
            // The cap clause is the cramming gate: a region at its cap and a box with
            // `len >= max` are one predicate, and the roll must be 0.
            "P_CROWD" => {
                let mut me = ContactEntity::default();
                let mut neighbors = vec![(ContactEntity::default(), false); num(f[2])];
                let fired = push_entities(&mut me, &mut neighbors, num(f[1]), num(f[3]));
                assert_eq!(fired.is_some(), f[4] == "1", "row {row}: cramming gate");
                if let Some(damage) = fired { assert_eq!(damage.to_bits(), CRAMMING_DAMAGE.to_bits()); }
            }
            tag => panic!("row {row}: unknown tag {tag}"),
        }
    }
    assert!(rows >= 40, "the table lost rows: {rows}");
}

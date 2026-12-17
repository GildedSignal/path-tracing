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
//!
//! The four sources are the 26.2 bytecode, not the law's own output: the spawner, the hive, the
//! creaking heart and the sculk spreader each state the expression at the offsets their provenance
//! names, with the draws written out — a `-` in a draw column is a path that spends nothing. Their
//! rows are the only `jar:` rows of this table.
#[path = "support/walk.rs"]
mod walk;


use law::entity_contact::{CRAMMING_DAMAGE, ContactEntity, push_entities};
use law::items::{INFINITE_LIFETIME_AGE, ItemBody, LIFETIME, Rest};
use law::population::{
    BEES_STAY_IN_HIVE, CREAKING_ACTIVE, DISTANCE_CREAKING_TOO_FAR, Growth, Heart, LEVEL_SPREADER,
    MAX_CHARGE, MAX_CURSORS, MAX_GROWTH_RATE_RADIUS, MAX_NEARBY_ENTITIES, MAX_OCCUPANTS,
    MAX_SPAWN_DELAY, MIN_OCCUPATION_TICKS_NECTAR, MIN_OCCUPATION_TICKS_NECTARLESS, MIN_SPAWN_DELAY,
    PLAYER_DETECTION_RANGE, REQUIRED_PLAYER_RANGE, Release, Rule, Resident, SHRIEKER_PLACEMENT_RATE,
    SPAWN_COUNT, SPAWN_DELAY, SPAWN_RANGE, Tick, UPDATE_TICKS, UPDATE_TICKS_VARIANCE,
    WORLD_GEN_SPREADER, bloom_pitch, crowded, decay_penalty, expired, flower_taken, growth,
    growth_charge, heart_signal, heart_state, heart_ticker, hive_work, honey_after, keeps_flower,
    occupation_ticks, occupant_due, protector_spawns, protector_stays, pulse_data, relax,
    release_pos, released, resin_calls, spawn_box, spawn_delay, spawn_yaw, spawner_tick,
    split_charge, stores, total, vein_charge,
};

fn num<T: std::str::FromStr>(s: &str) -> T
where T::Err: std::fmt::Debug {
    s.trim().parse().expect("row number")
}

fn cycle(spec: &str) -> Vec<u32> { spec.split(',').map(num).collect() }

/// A row's flag: `0` or `1`, nothing else.
fn flag(s: &str) -> bool {
    match s.trim() {
        "0" => false,
        "1" => true,
        other => panic!("a flag is 0 or 1, not `{other}`"),
    }
}

/// A draw the jar did not take: `-`.
fn maybe<T: std::str::FromStr>(s: &str) -> Option<T>
where T::Err: std::fmt::Debug {
    if s.trim() == "-" { None } else { Some(num(s)) }
}

fn f32_bits(s: &str) -> u32 { u32::from_str_radix(s.trim(), 16).expect("row f32 bits") }

fn f32_of(s: &str) -> f32 { f32::from_bits(f32_bits(s)) }

fn f64_bits(s: &str) -> u64 { u64::from_str_radix(s.trim(), 16).expect("row f64 bits") }

/// A draw of `nextBoolean`: `-` when the jar did not take it.
fn coin(s: &str) -> Option<bool> { (s.trim() != "-").then(|| flag(s)) }

/// The draws of a run row, cycled; `-` is a run that takes none.
fn cycled(spec: &str) -> Vec<i32> { spec.split(',').filter(|part| *part != "-").map(num).collect() }

/// One draw of a run: none when the re-roll range is empty, else the next of the cycle.
fn take(cycle: &[i32], at: &mut usize, min: i32, max: i32) -> Option<i32> {
    if max <= min {
        return None;
    }
    let drawn = cycle[*at % cycle.len()];
    *at += 1;
    Some(drawn)
}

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
    for row in walk::rows!("data/population.tsv", kinds) {
        let f = row.fields();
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
                let fired = push_entities(&mut me, &mut neighbors, num(f[1]), || num(f[3]));
                assert_eq!(fired.is_some(), f[4] == "1", "row {row}: cramming gate");
                if let Some(damage) = fired { assert_eq!(damage.to_bits(), CRAMMING_DAMAGE.to_bits()); }
            }
            // A boolean environment attribute on the overworld's day timeline: on between its two
            // keyframes, and the boundary tick is the one that flips.
            "P_ATTR" => {
                let window = match f[1] {
                    "bees" => BEES_STAY_IN_HIVE,
                    "creaking" => CREAKING_ACTIVE,
                    name => panic!("row {row}: unknown attribute {name}"),
                };
                assert_eq!(window.on(num(f[2])), flag(f[3]), "row {row}: attribute window");
            }
            // The spawner's seven defaults, its counter, its box, and the two gates after the box.
            "P_SPAWNER_CONSTS" => assert_eq!(
                [
                    SPAWN_DELAY,
                    MIN_SPAWN_DELAY,
                    MAX_SPAWN_DELAY,
                    SPAWN_COUNT,
                    MAX_NEARBY_ENTITIES,
                    REQUIRED_PLAYER_RANGE,
                    SPAWN_RANGE,
                ],
                [num(f[1]), num(f[2]), num(f[3]), num(f[4]), num(f[5]), num(f[6]), num(f[7])],
                "row {row}: the spawner's seven numbers"
            ),
            "P_SPAWNER_TICK" => {
                let step = spawner_tick(num(f[3]), flag(f[1]), flag(f[2]), maybe(f[4]));
                let expect = match f[5].split_once(':') {
                    Some(("counting", held)) => Tick::Counting(num(held)),
                    Some((kind, _)) => panic!("row {row}: unknown step {kind}"),
                    None if f[5] == "idle" => Tick::Idle,
                    None if f[5] == "attempt" => Tick::Attempt,
                    None => panic!("row {row}: unknown step {}", f[5]),
                };
                assert_eq!(step, expect, "row {row}: the counter's one tick");
            }
            "P_SPAWNER_DELAY" => assert_eq!(
                spawn_delay(num(f[1]), num(f[2]), maybe(f[3])),
                num::<i32>(f[4]),
                "row {row}: the re-rolled counter"
            ),
            "P_SPAWNER_BOX" => {
                let at = spawn_box(
                    [num(f[1]), num(f[2]), num(f[3])],
                    num(f[4]),
                    [num(f[5]), num(f[6])],
                    num(f[7]),
                    [num(f[8]), num(f[9])],
                );
                let want = [num::<f64>(f[10]), num(f[11]), num(f[12])];
                assert_eq!(at.map(f64::to_bits), want.map(f64::to_bits), "row {row}: the box");
            }
            "P_SPAWNER_CROWD" => assert_eq!(
                crowded(num(f[1]), num(f[2])),
                flag(f[3]),
                "row {row}: the crowd gate"
            ),
            "P_SPAWNER_YAW" => assert_eq!(
                spawn_yaw(f32_of(f[1])).to_bits(),
                f32_bits(f[2]),
                "row {row}: the spawn's yaw"
            ),
            // The counter across ticks: one roll per pass and one for the `-1` marker, and a
            // `min == max` re-roll takes no draw at all.
            "P_SPAWNER_RUN" => {
                let (min, max): (i32, i32) = (num(f[1]), num(f[2]));
                let cycle = cycled(f[4]);
                let (mut delay, mut rolls, mut at) = (num::<i32>(f[3]), 0u32, 0usize);
                for _ in 0..num::<u32>(f[5]) {
                    let fresh = (delay == -1).then(|| {
                        rolls += 1;
                        spawn_delay(min, max, take(&cycle, &mut at, min, max))
                    });
                    match spawner_tick(delay, true, true, fresh) {
                        Tick::Idle => unreachable!("row {row}: the run is never gated"),
                        Tick::Counting(held) => delay = held,
                        Tick::Attempt => {
                            rolls += 1;
                            delay = spawn_delay(min, max, take(&cycle, &mut at, min, max));
                        }
                    }
                }
                assert_eq!((delay, rolls), (num::<i32>(f[6]), num(f[7])), "row {row}: the counter run");
            }
            // The hive: three occupants, a clock that fires one tick past its bound, and two doors
            // an EMERGENCY walks through.
            "P_HIVE_CONSTS" => assert_eq!(
                (MAX_OCCUPANTS, MIN_OCCUPATION_TICKS_NECTAR, MIN_OCCUPATION_TICKS_NECTARLESS),
                (num::<usize>(f[1]), num(f[2]), num(f[3])),
                "row {row}: the hive's numbers"
            ),
            "P_HIVE_OCCUPATION" => assert_eq!(
                occupation_ticks(flag(f[1])),
                num::<i32>(f[2]),
                "row {row}: what a bee is owed"
            ),
            "P_HIVE_DUE" => assert_eq!(
                occupant_due(num(f[1]), num(f[2])),
                (num::<i32>(f[3]), flag(f[4])),
                "row {row}: a bee's clock"
            ),
            "P_HIVE_RELEASE" => {
                let status = match f[3] {
                    "released" => Release::BeeReleased,
                    "honey" => Release::HoneyDelivered,
                    "emergency" => Release::Emergency,
                    name => panic!("row {row}: unknown release {name}"),
                };
                assert_eq!(
                    released(flag(f[1]), flag(f[2]), status),
                    flag(f[4]),
                    "row {row}: the hive's doors"
                );
            }
            "P_HIVE_POS" => {
                let at = release_pos(
                    [num(f[1]), num(f[2]), num(f[3])],
                    [num(f[4]), num(f[5]), num(f[6])],
                    flag(f[7]),
                    f32_of(f[8]),
                    f32_of(f[9]),
                );
                let want = [f64_bits(f[10]), f64_bits(f[11]), f64_bits(f[12])];
                assert_eq!(at.map(f64::to_bits), want, "row {row}: where the bee appears");
            }
            "P_HIVE_WORK" => assert_eq!(
                hive_work(num(f[1]), maybe(f[2])),
                flag(f[3]),
                "row {row}: the working sound"
            ),
            "P_HIVE_FLOWER" => assert_eq!(
                keeps_flower(flag(f[1]), flag(f[2]), (f[3] != "-").then(|| f32_of(f[3]))),
                flag(f[4]),
                "row {row}: the hive's flower"
            ),
            "P_HIVE_HONEY" => assert_eq!(
                honey_after(num(f[1]), maybe(f[2])),
                num::<i32>(f[3]),
                "row {row}: honey"
            ),
            "P_HIVE_STORES" => assert_eq!(
                stores(num(f[1])),
                flag(f[2]),
                "row {row}: the fourth bee"
            ),
            "P_HIVE_TAKE" => assert_eq!(
                flower_taken(flag(f[1]), coin(f[2])),
                flag(f[3]),
                "row {row}: the hive's flower is taken"
            ),
            // The heart: a ticker that fires below zero, a protector kept while the attribute reads
            // active and the creaking is near, and a signal that falls a step per 2.13 blocks.
            "P_HEART_CONSTS" => {
                assert_eq!(PLAYER_DETECTION_RANGE, num::<i32>(f[1]), "row {row}: reach");
                assert_eq!(
                    DISTANCE_CREAKING_TOO_FAR.to_bits(),
                    num::<f64>(f[2]).to_bits(),
                    "row {row}: too far"
                );
                assert_eq!(
                    [UPDATE_TICKS, UPDATE_TICKS_VARIANCE],
                    [num::<i32>(f[3]), num(f[4])],
                    "row {row}: the ticker's numbers"
                );
            }
            "P_HEART_STATE" => {
                let state = heart_state(flag(f[1]), flag(f[2]), flag(f[3]));
                let expect = match f[4] {
                    "uprooted" => Heart::Uprooted,
                    "awake" => Heart::Awake,
                    "dormant" => Heart::Dormant,
                    name => panic!("row {row}: unknown heart state {name}"),
                };
                assert_eq!(state, expect, "row {row}: heart state");
            }
            "P_HEART_TICKER" => assert_eq!(
                heart_ticker(num(f[1]), maybe(f[2])),
                (num::<i32>(f[3]), flag(f[4])),
                "row {row}: the ticker"
            ),
            "P_HEART_STAYS" => assert_eq!(
                protector_stays(flag(f[1]), flag(f[2]), num(f[3]), flag(f[4])),
                flag(f[5]),
                "row {row}: the protector stays"
            ),
            "P_HEART_SPAWNS" => assert_eq!(
                protector_spawns(flag(f[1]), flag(f[2]), flag(f[3]), flag(f[4])),
                flag(f[5]),
                "row {row}: the protector is made"
            ),
            "P_HEART_SIGNAL" => assert_eq!(
                heart_signal(num(f[1])),
                num::<i32>(f[2]),
                "row {row}: the analog signal"
            ),
            "P_HEART_CALLS" => assert_eq!(
                resin_calls(num(f[1])),
                num::<i32>(f[2]),
                "row {row}: the resin clumps"
            ),
            // The spreader: 1,000 of charge per cursor, 32 cursors, a decay penalty of at least one
            // level, and a growth that costs its full price whether it is placed or refused.
            "P_SCULK_CONSTS" => {
                let spreader = if flag(f[9]) { WORLD_GEN_SPREADER } else { LEVEL_SPREADER };
                assert_eq!(
                    [
                        MAX_CHARGE,
                        MAX_CURSORS as i32,
                        MAX_GROWTH_RATE_RADIUS,
                        SHRIEKER_PLACEMENT_RATE,
                        spreader.spawn_cost,
                        spreader.no_growth_radius,
                        spreader.decay_rate,
                        spreader.additional_decay_rate,
                    ],
                    [num(f[1]), num(f[2]), num(f[3]), num(f[4]), num(f[5]), num(f[6]), num(f[7]), num(f[8])],
                    "row {row}: the spreader's numbers"
                );
            }
            "P_SCULK_SPLIT" => assert_eq!(
                split_charge(num(f[1])),
                (num::<usize>(f[2]), num::<i32>(f[3])),
                "row {row}: the charge split"
            ),
            "P_SCULK_PENALTY" => assert_eq!(
                decay_penalty(num(f[1]), num(f[2]), num(f[3])),
                num::<i32>(f[4]),
                "row {row}: the decay penalty"
            ),
            "P_SCULK_GROWTH" => {
                let used = growth_charge(
                    LEVEL_SPREADER,
                    num(f[1]),
                    flag(f[2]),
                    flag(f[3]),
                    num(f[4]),
                    maybe(f[5]),
                    maybe(f[6]),
                    maybe(f[7]),
                );
                assert_eq!(
                    (used.left, used.grew),
                    (num::<i32>(f[8]), flag(f[9])),
                    "row {row}: the charge used"
                );
            }
            "P_SCULK_KIND" => {
                let placed = growth(num(f[1]), flag(f[2]));
                let expect = match f[3] {
                    "sensor" => Growth::Sensor,
                    "shrieker:0" => Growth::Shrieker { can_summon: false },
                    "shrieker:1" => Growth::Shrieker { can_summon: true },
                    name => panic!("row {row}: unknown growth {name}"),
                };
                assert_eq!(placed, expect, "row {row}: the growth");
            }
            "P_SCULK_VEIN" => assert_eq!(
                vein_charge(num(f[1]), flag(f[2]), flag(f[3]), LEVEL_SPREADER.decay_rate, maybe(f[4])),
                num::<i32>(f[5]),
                "row {row}: the vein's charge"
            ),
            "P_SCULK_BLOOM" => assert_eq!(
                bloom_pitch(f32_of(f[1])).to_bits(),
                f32_bits(f[2]),
                "row {row}: the bloom's pitch"
            ),
            "P_SCULK_PULSE" => assert_eq!(
                pulse_data(num(f[1]), num(f[2])),
                num::<i32>(f[3]),
                "row {row}: the pulse's data"
            ),
            tag => panic!("row {row}: unknown tag {tag}"),
        }
    }
    assert!(rows >= 190, "the table lost rows: {rows}");
}

/// `data/spawn_cycle.tsv` is the natural cycle as `ModelTable --spawn-cycle` read it off the 26.2 jar:
/// every `MobCategory` is a row of `CATEGORIES` in its order, every `NaturalSpawner` static and
/// `Mob.checkDespawn` operand is the crate's constant, and every `cap` row — the jar's own
/// `SpawnState.canSpawnForCategoryGlobal`, run — is `Category::spawns` on the same counts.
#[test]
fn the_spawn_cycle_is_the_jars() {
    use law::population as p;
    let (mut categories, mut constants, mut caps) = (0usize, 0usize, 0usize);
    for row in walk::rows!("data/spawn_cycle.tsv", kinds) {
        let category = |name: &str| *p::CATEGORIES.iter().find(|c| c.name == name.to_lowercase()).unwrap_or_else(|| panic!("{row}: {name}"));
        let yes = |i: usize| match row.get(i) { "true" => true, "false" => false, s => panic!("{row}: {s}") };
        match row.kind() {
            "category" => {
                let c = p::CATEGORIES[categories];
                assert_eq!(c.name, row.get(2), "{row}: declaration order");
                assert_eq!((c.max, c.friendly, c.persistent), (num(row.get(3)), yes(4), yes(5)), "{row}");
                assert_eq!((c.despawn, c.no_despawn, c.spawning), (num(row.get(6)), num(row.get(7)), yes(8)), "{row}");
                categories += 1;
            }
            "const" => {
                let law = match row.get(1) {
                    "MIN_SPAWN_DISTANCE" => p::MIN_SPAWN_DISTANCE,
                    "SPAWN_DISTANCE_CHUNK" => p::SPAWN_DISTANCE_CHUNK,
                    "SPAWN_DISTANCE_BLOCK" => p::SPAWN_DISTANCE_BLOCK,
                    "INSCRIBED_SQUARE_SPAWN_DISTANCE_CHUNK" => p::INSCRIBED_SQUARE_SPAWN_DISTANCE_CHUNK,
                    "MAGIC_NUMBER" => p::MAGIC_NUMBER,
                    "NO_ACTION_TIME" => p::NO_ACTION_TIME,
                    "DESPAWN_CHANCE" => p::DESPAWN_CHANCE,
                    other => panic!("{row}: a constant the law does not hold: {other}"),
                };
                assert_eq!(law, num::<i32>(row.get(2)), "{row}");
                constants += 1;
            }
            "cap" => {
                assert_eq!(category(row.get(1)).spawns(num(row.get(2)), num(row.get(3))), yes(4), "{row}");
                caps += 1;
            }
            kind => panic!("{row}: row kind {kind}"),
        }
    }
    assert_eq!((categories, constants, caps), (p::CATEGORIES.len(), 7, 115), "the table holds every row");
}

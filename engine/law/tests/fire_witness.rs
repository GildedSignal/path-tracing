//! `fire.tsv`: what the jar says a fire's rates are, judged against `fire`'s laws.
//!
//! Every numeric row here is a bytecode row from `server-26.2.jar` (`sha256 183c0499c5f855570ee487dd
//! 38e141a53f0121f83a0b07a3bac2d8b6698823e8`), read with `javap -p -c -constants` and cited
//! `FireBlock.method@offset-of-start-offset-of-end`. The `AGES`/`STATES`/`REACH`/`MODEL`/`RULES` rows
//! are the law's own block tables and stay `derived:`. A row that moves means the port lost the jar's
//! arithmetic — the order of a division, a max that became a sum, a `<` that became `<=`.
//!
//! `fire_walk` is **not** a row: it runs the recurrence over a stated draw stream and pins the shape
//! of a fire's life (15 rungs of 30 ticks, then the death draw). It may change with the code; the
//! rows above may not.
#[path = "support/walk.rs"]
mod walk;


use law::basis::cell::{BlockId, StateId};
use law::fire;
use law::basis::ray;
use law::neighbor::Direction;
use law::{Aabb, Inside, piston::PushReaction};

/// The rows: tag, then its fields, then the provenance the table's last column carries.
fn rows() -> impl Iterator<Item = Vec<&'static str>> {
    walk::rows!("data/fire.tsv", kinds).into_iter().map(|row| row.fields().to_vec())
}

#[test]
fn fire_rows() {
    let fire_block = BlockId::of("fire");
    let soul_block = BlockId::of("soul_fire");
    let (mut ages, mut states, mut models, mut rule_rows, mut odds_rows, mut check_rows) =
        (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    let mut reach = Vec::new();
    for (line, f) in rows().enumerate() {
        let provenance = *f.last().unwrap();
        assert!(
            provenance.starts_with("jar:") || provenance.starts_with("derived:"),
            "row {line} states no provenance: {f:?}"
        );
        let n = |i: usize| -> i32 { f[i].parse().unwrap_or_else(|_| panic!("row {line}: {} is not an integer", f[i])) };
        match f[0] {
            // A burning cell is one wheel entry: `now + 30 + nextInt(10)`, and nothing wakes it sooner.
            "ENTRY" => {
                let (base, spread) = (n(2), n(3));
                assert_eq!(fire::ENTRY, (base, spread), "row {line}: the gap");
                for now in [0i64, 37, 1_000] {
                    for draw in 0..spread {
                        let wake = fire::next_tick(now, draw);
                        assert_eq!(wake - now, i64::from(base + draw), "row {line}: the wake of a fire");
                        assert!(wake - now >= i64::from(base), "row {line}: no entry wakes sooner");
                        assert!(wake - now < i64::from(base + spread), "row {line}: and none later");
                    }
                }
            }
            // The ends of the age ladder, and that nothing past the last age is a state.
            "AGES" => {
                let block = if f[1] == "fire" { fire_block } else { assert_eq!(f[1], "soul_fire"); soul_block };
                let (first, last) = (n(2), n(3));
                assert_eq!(fire::LAST_AGE, last, "row {line}: the law's bound");
                assert_eq!(first, 0, "row {line}: a new fire starts at the default");
                for age in first..=last {
                    let text = age.to_string();
                    let state = StateId::of(block, &[("age", text.as_str())]);
                    assert_eq!(state.get("age"), Some(text.as_str()), "row {line}: age {age}");
                    ages += 1;
                }
                assert!(StateId::parse(f[1], |p| (p == "age").then_some("16")).is_err(),
                    "row {line}: age {} must not be a state", last + 1);
            }
            // The state space is the ages times the joins, and nothing else.
            "STATES" => {
                let expected: usize = f[2].parse().unwrap();
                let mut ids = std::collections::BTreeSet::new();
                for age in 0..=fire::LAST_AGE {
                    for joins in 0u8..32 {
                        let mut properties = vec![("age", age.to_string())];
                        for (i, direction) in fire::REACH.into_iter().enumerate() {
                            let name = property_name(direction);
                            properties.push((name, (if joins & (1 << i) != 0 { "true" } else { "false" }).to_string()));
                        }
                        let named: Vec<(&str, &str)> = properties.iter().map(|(k, v)| (*k, v.as_str())).collect();
                        ids.insert(StateId::of(fire_block, &named).0);
                        states += 1;
                    }
                }
                assert_eq!(ids.len(), expected, "row {line}: distinct fire states");
                assert_eq!(ids.len(), states, "row {line}: every combination is its own state");
            }
            // Which way a fire reaches: five joins, in the state's own property order, and no down.
            "REACH" => {
                let named: Vec<&str> = f[2].split(',').collect();
                let driver: Vec<&str> = fire::REACH.into_iter().map(property_name).collect();
                assert_eq!(named, driver, "row {line}: the driver's reach is the state's joins, in order");
                for &direction in &named {
                    let state = StateId::of(fire_block, &[(direction, "true")]);
                    assert_eq!(state.get(direction), Some("true"), "row {line}: {direction} joins");
                }
                assert!(StateId::parse("fire", |p| (p == "down").then_some("true")).is_err(),
                    "row {line}: fire has no down join");
                reach.push(named.len());
            }
            // No collision, and the whole cell hurts a body: the same `Inside::Fire` the law applies.
            "MODEL" => {
                let block = BlockId::of(f[1]);
                let model = block.default_state().model_block();
                assert_eq!(model.shape.is_empty(), f[2] == "empty", "row {line}: collision");
                let whole_cell = Aabb::new(0.001, 0.001, 0.001, 0.999, 0.999, 0.999);
                let inside = model.inside_shape.as_ref().expect("fire has an inside shape");
                assert_eq!(inside.intersects(whole_cell), f[3] == "cell", "row {line}: inside covers the cell");
                let soul = f[4] == "soulFire";
                assert_eq!(model.inside, Inside::Fire { soul }, "row {line}: the hook");
                models += 1;
            }
            // Fire is instant to break, can be replaced, and a piston destroys it.
            "RULES" => {
                let rules = BlockId::of(f[1]).rules();
                assert_eq!(rules.destroy_speed.to_bits(), f[2].parse::<f32>().unwrap().to_bits(), "row {line}: destroy speed");
                assert_eq!(rules.can_be_replaced, f[3] == "true", "row {line}: replaceable");
                assert_eq!(rules.push_reaction, match f[4] { "DESTROY" => PushReaction::Destroy, other => panic!("row {line}: {other}") },
                    "row {line}: push reaction");
                rule_rows += 1;
            }
            // `min(15, age + nextInt(step)/divisor)`: the division is before the add, and 15 caps it.
            "STEP" => {
                let (bound, divisor, cap) = (n(2), n(3), n(4));
                assert_eq!((fire::STEP.0, fire::STEP.1, fire::LAST_AGE), (bound, divisor, cap), "row {line}: the rung");
                for age in 0..=cap {
                    for draw in 0..bound {
                        assert_eq!(fire::climb(age, draw, fire::STEP), (age + draw / divisor).min(cap), "row {line}: age {age}, draw {draw}");
                    }
                }
                assert_eq!(fire::climb(cap, bound - 1, fire::STEP), cap, "row {line}: the last age holds");
            }
            // A cell that catches takes the same rung with `nextInt(5)/4`.
            "CATCH_AGE" => {
                let (bound, divisor, cap) = (n(2), n(3), n(4));
                assert_eq!((fire::CATCH_AGE.0, fire::CATCH_AGE.1, fire::LAST_AGE), (bound, divisor, cap), "row {line}: the rung");
                assert_eq!(fire::climb(0, bound - 1, fire::CATCH_AGE), (bound - 1) / divisor, "row {line}: a fresh cell");
                assert_eq!(fire::climb(cap, bound - 1, fire::CATCH_AGE), cap, "row {line}: the last age holds");
            }
            // Rain: `nextFloat() < 0.2 + age*0.03`, an f32 sum with the product first.
            "RAIN" => {
                let (base, per_age): (f32, f32) = (f[2].parse().unwrap(), f[3].parse().unwrap());
                assert_eq!((fire::RAIN.0.to_bits(), fire::RAIN.1.to_bits()), (base.to_bits(), per_age.to_bits()), "row {line}: the odds");
                for age in 0..=fire::LAST_AGE {
                    let edge = base + age as f32 * per_age;
                    assert!(!fire::rain_puts_out(age, edge), "row {line}: age {age} at the edge");
                    assert!(fire::rain_puts_out(age, f32::from_bits(edge.to_bits() - 1)), "row {line}: age {age} just under");
                    assert!(!fire::rain_puts_out(age, edge + 0.01), "row {line}: age {age} just over");
                }
            }
            // Rain reaches the cell itself or one side, and the sides are named in the jar's order.
            "RAIN_SIDES" => {
                let named: Vec<&str> = f[2].split(',').collect();
                let law: Vec<&str> = fire::RAIN_SIDES.into_iter().map(direction_name).collect();
                assert_eq!(named, law, "row {line}: the sides, in order");
                for i in 0..named.len() {
                    let mut sides = [false; 4];
                    sides[i] = true;
                    assert!(fire::near_rain(false, sides), "row {line}: {} reaches it", named[i]);
                }
                assert!(!fire::near_rain(false, [false; 4]), "row {line}: no rain anywhere");
                assert!(fire::near_rain(true, [false; 4]), "row {line}: rain in the cell");
            }
            // A fire that may not stay is kept by a sturdy floor only while its age is at most the grace.
            "SURVIVE" => {
                let grace = n(2);
                assert_eq!(fire::GRACE, grace, "row {line}: the grace");
                assert!(fire::survives(true, [false; 6]), "row {line}: a sturdy floor holds it");
                for i in 0..6 {
                    let mut around = [false; 6];
                    around[i] = true;
                    assert!(fire::survives(false, around), "row {line}: neighbour {i} feeds it");
                }
                assert!(!fire::survives(false, [false; 6]), "row {line}: nothing holds it and nothing feeds it");
                assert!(fire::keeps_burning(true, grace), "row {line}: at the grace");
                assert!(!fire::keeps_burning(true, grace + 1), "row {line}: past it, the floor does not save it");
                assert!(!fire::keeps_burning(false, 0), "row {line}: no floor, no grace");
            }
            // At its last age a fire goes out on `nextInt(4) == 0` unless the floor can burn.
            "LATE" => {
                let draw = n(2);
                assert_eq!(fire::LATE, draw, "row {line}: the death draw");
                assert!(fire::burns_out_late(fire::LAST_AGE, 0, false), "row {line}: the last age, the low draw");
                assert!(!fire::burns_out_late(fire::LAST_AGE, 1, false), "row {line}: any other draw");
                assert!(!fire::burns_out_late(fire::LAST_AGE, 0, true), "row {line}: a floor that burns keeps it");
                assert!(!fire::burns_out_late(fire::LAST_AGE - 1, 0, false), "row {line}: before the last age");
            }
            // The six checks: order and odds, and the burnout subtraction is not clamped.
            "CHECK" => {
                let listed: Vec<(&str, i32)> = f[2].split(',').map(|p| { let (d, o) = p.split_once(':').unwrap(); (d, o.parse().unwrap()) }).collect();
                assert_eq!(listed.len(), fire::BURN_CHECK.len(), "row {line}: six cells");
                for (i, &(name, odds)) in listed.iter().enumerate() {
                    let (direction, base) = fire::BURN_CHECK[i];
                    assert_eq!(direction_name(direction), name, "row {line}: cell {i}");
                    assert_eq!(base, odds, "row {line}: the odds of {name}");
                    assert_eq!(fire::burn_odds(i, false), odds, "row {line}: {name} under no burnout");
                }
                check_rows += 1;
            }
            // Increased fire burnout takes a fixed amount off, with no floor at zero.
            "BURNOUT" => {
                let delta = n(2);
                assert_eq!(fire::BURNOUT, delta, "row {line}: the subtraction");
                for i in 0..fire::BURN_CHECK.len() {
                    assert_eq!(fire::burn_odds(i, true), fire::BURN_CHECK[i].1 + delta, "row {line}: cell {i}");
                }
            }
            // The spread's window and its scan: x outer, z middle, y inner, its own cell skipped.
            "SPREAD" => {
                let (x0, x1, z0, z1, y0, y1, count) = (n(2), n(3), n(4), n(5), n(6), n(7), f[8].parse::<usize>().unwrap());
                let cells: Vec<(i32, i32, i32)> = ray::cells_in([x0, y0, z0], [x1, y1, z1])
                    .filter(|&cell| cell != [0, 0, 0]).map(|[dx, dy, dz]| (dx, dy, dz)).collect();
                assert_eq!(cells.len(), count, "row {line}: how many cells a fire offers itself to");
                let (mut xs, mut ys, mut zs) = (vec![], vec![], vec![]);
                for &(dx, dy, dz) in &cells {
                    assert!((x0..=x1).contains(&dx), "row {line}: dx {dx}");
                    assert!((z0..=z1).contains(&dz), "row {line}: dz {dz}");
                    assert!((y0..=y1).contains(&dy), "row {line}: dy {dy}");
                    assert_ne!((dx, dy, dz), (0, 0, 0), "row {line}: its own cell");
                    xs.push(dx); ys.push(dy); zs.push(dz);
                }
                assert_eq!(cells.first(), Some(&(x0, y0, z0)), "row {line}: x outermost, then z, then y");
                assert_eq!(cells.last(), Some(&(x1, y1, z1)), "row {line}: and the last cell");
                let expected: usize = (x1 - x0 + 1) as usize * (z1 - z0 + 1) as usize * (y1 - y0 + 1) as usize - 1;
                assert_eq!(count as usize, expected, "row {line}: the window minus its own cell");
                assert!(cells.contains(&(0, y1, 0)), "row {line}: a fire reaches up");
            }
            // The offer: 100, plus 100 for each step above the fire's own level.
            "TAKE" => {
                let (base, per_step) = (n(2), n(3));
                assert_eq!(fire::TAKE, (base, per_step), "row {line}: the offer");
                for dy in -1..=4 {
                    let expected = if dy > 1 { base + (dy - 1) * per_step } else { base };
                    assert_eq!(fire::spread_odds(dy), expected, "row {line}: dy {dy}");
                }
            }
            // The chance: `(ignite + 40 + 7*difficulty) / (age + 30)`, integers, halved under burnout.
            "CHANCE" => {
                let (add, per_difficulty, per_age) = (n(2), n(3), n(4));
                assert_eq!(fire::CHANCE, (add, per_difficulty, per_age), "row {line}: the chance's parts");
                for ignite in [5, 15, 30, 60] {
                    for difficulty in 0..=3 {
                        for age in [0, 1, 7, 15] {
                            let plain = (ignite + add + difficulty * per_difficulty) / (age + per_age);
                            assert_eq!(fire::chance(ignite, difficulty, age, false), plain, "row {line}: {ignite}/{difficulty}/{age}");
                            assert_eq!(fire::chance(ignite, difficulty, age, true), plain / 2, "row {line}: under burnout");
                        }
                    }
                }
            }
            // The draw decides, and a chance of zero or less never catches.
            "CATCH" => {
                let zero = n(2);
                assert_eq!(zero, 0, "row {line}: the chance that skips the draw");
                assert!(!fire::catches(0, zero), "row {line}: a zero chance never catches, even on the lowest draw");
                assert!(fire::catches(0, 1), "row {line}: the lowest draw catches a chance of 1");
                assert!(fire::catches(1, 1), "row {line}: the draw equal to the chance catches");
                assert!(!fire::catches(2, 1), "row {line}: past the chance it does not");
            }
            // The ignition odds are a max over the six cells around an empty one, and 0 elsewhere.
            "IGNITE" => {
                let around = [5, 60, 20, 0, 0, 0];
                assert_eq!(f[2], "max", "row {line}: the reducer");
                assert_eq!(fire::ignite_odds(true, around), 60, "row {line}: the greatest, not the sum");
                assert_eq!(fire::ignite_odds(false, around), 0, "row {line}: a cell that is not empty takes nothing");
                assert_eq!(fire::ignite_odds(true, [0; 6]), 0, "row {line}: nothing around it");
            }
            // The burnout of a neighbour: `nextInt(odds) < burn`, then `nextInt(age+10) < 5`.
            "BURN" => {
                let (add, aim) = (n(2), n(3));
                assert_eq!((fire::RELIGHT.0, fire::RELIGHT.1), (add, aim), "row {line}: the relight draw");
                assert!(fire::ignites(19, 20), "row {line}: one under the burn odds");
                assert!(!fire::ignites(20, 20), "row {line}: at them it does not");
                assert_eq!(fire::relight_bound(0), add, "row {line}: a fresh fire");
                assert!(fire::relights(aim - 1), "row {line}: one under");
                assert!(!fire::relights(aim), "row {line}: at the aim");
            }
            // The jar's own table: what a block takes to catch and to burn.
            "ODDS" => {
                let block = BlockId::of(f[1]);
                assert_eq!(block.odds(), (n(2), n(3)), "row {line}: {} in the jar's fire table", f[1]);
                if block.name() != "fire" {
                    assert_eq!(BlockId::of(f[1]).odds(), block.odds(), "row {line}: by name, not by id");
                }
                odds_rows += 1;
            }
            other => panic!("row {line}: unknown kind {other}"),
        }
    }
    assert_eq!((ages, states, models, rule_rows, odds_rows, check_rows), (16, 512, 2, 1, 14, 1), "the table's rows");
    assert_eq!(reach, vec![5], "the reach's join count");
}

/// A direction's name in the state table: `up` is a join, and `down` is not.
fn property_name(direction: Direction) -> &'static str {
    match direction {
        Direction::Down => "down",
        Direction::Up => "up",
        other => direction_name(other),
    }
}

/// A direction's name in a jar citation: `below` and `above`, as `BlockPos.below()` says.
fn direction_name(direction: Direction) -> &'static str {
    match direction {
        Direction::Down => "below",
        Direction::Up => "above",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

/// **Not a row** (see this file's header): one fire's life under a stated draw stream — always the
/// slowest age rung and no death — then the death draw. It pins the shape: 15 rungs, 30 ticks apart.
#[test]
fn fire_walk() {
    let mut now = 0i64;
    let mut age = 0;
    let mut ladder = vec![(now, age)];
    // The slowest climb the jar allows: `nextInt(3)/2` = 1 only on a draw of 2.
    while age < fire::LAST_AGE {
        now = fire::next_tick(now, 0);
        age = fire::climb(age, fire::STEP.0 - 1, fire::STEP);
        ladder.push((now, age));
    }
    assert_eq!(ladder.len(), 16, "one rung per wake, the first age included");
    assert_eq!((ladder[1].0, ladder[1].1), (30, 1), "the first wake is 30 ticks on and climbs one");
    assert_eq!(*ladder.last().unwrap(), (450, 15), "15 rungs, 30 ticks apart");
    assert!(!fire::burns_out_late(age, 1, false), "a fire at its last age is still burning");
    // The death is a draw on the next wake, on a floor that cannot burn: 480, not 450 + a formula.
    let out = fire::next_tick(now, 0);
    assert_eq!(out, 480, "the wake that can end it");
    assert!(fire::burns_out_late(age, 0, false), "and it does end");
    // What it leaves is air, so a burnt bridge is a wall for a plan, never a toll.
    assert_eq!(StateId::of(BlockId::of("air"), &[]).get("age"), None, "air has no age");
    assert!(BlockId::of("air").rules().is_air, "the cell burned to air");
    assert!(BlockId::of("fire").rules().can_be_replaced, "and a plan can place there again");
}

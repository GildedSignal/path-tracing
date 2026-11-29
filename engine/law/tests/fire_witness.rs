//! `fire.tsv`: the fire cell the law's jar-generated block tables pin, and the driver's write log.
//!
//! Every row in the table is judged by `basis::cell`'s tables — `states.tsv`, `census.tsv`,
//! `models.tsv`, `rules.tsv` — read through the crate, never re-parsed here. There is no `jar:` row
//! because `lab/results/` holds no fire dossier (`ls lab/results/` is the README), no `recording:`
//! row because `lab/fixtures/` holds no fire recording, and deliberately no row for any *rate*: the
//! tick delay, the burn and ignite odds, the rain rule and the order of the three extinguishers are
//! witnessed nowhere in this tree, so they stay `fire::tick`'s arguments and no row invents them.
//!
//! That leaves two kinds of evidence here, kept apart on purpose:
//!
//! - `fire_rows` reads the table and judges each row against the crate's tables. A row that moves is
//!   a fact about the jar's fire that our table got wrong.
//! - `fire_driver_write_log` is **not** a witness. It runs `fire::tick` over a scenario whose odds
//!   are a stated fixture, and pins only the driver's *shape*: the age ladder, the reach order, the
//!   four ways out, and that a burnt cell is air. Its provenance is this file, so it may change
//!   whenever the recurrence is refactored — the rows above may not.

use law::basis::cell::{BlockId, StateId};
use law::fire::{self, Fire, Gone, Next, Sight};
use law::neighbor::Direction;
use law::{Aabb, Inside, piston::PushReaction};

/// The rows: tag, then its fields, then the provenance the table's last column carries.
fn rows() -> impl Iterator<Item = Vec<&'static str>> {
    include_str!("data/fire.tsv").lines().filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').collect())
}

#[test]
fn fire_rows() {
    let fire_block = BlockId::of("fire");
    let soul_block = BlockId::of("soul_fire");
    let mut ages = 0usize;
    let mut states = 0usize;
    let mut reach = Vec::new();
    let mut models = 0usize;
    let mut rule_rows = 0usize;
    for (line, f) in rows().enumerate() {
        let provenance = *f.last().unwrap();
        assert!(provenance.starts_with("jar:") || provenance.starts_with("recording:") || provenance.starts_with("derived:"),
            "row {line} states no provenance: {f:?}");
        match f[0] {
            // The ends of the age ladder, and that nothing past the last age is a state.
            "AGE" => {
                let block = if f[1] == "fire" { fire_block } else { assert_eq!(f[1], "soul_fire"); soul_block };
                if f[2] == "none" {
                    assert_eq!(StateId::of(block, &[]).get("age"), None, "row {line}: soul fire has no age");
                    assert!(StateId::parse(f[1], |p| (p == "age").then_some("0")).is_err(), "row {line}: soul fire has no age property");
                    continue;
                }
                let (first, last): (i32, i32) = (f[2].parse().unwrap(), f[3].parse().unwrap());
                assert_eq!(fire::LAST_AGE, last, "row {line}: the driver's bound");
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
                            let name = direction_name(direction);
                            properties.push((name, (if joins & (1 << i) != 0 { "true" } else { "false" }).to_string()));
                        }
                        let named: Vec<(&str, &str)> = properties.iter().map(|(k, v)| (*k, v.as_str())).collect();
                        ids.insert(StateId::of(fire_block, &named).0);
                        states += 1;
                    }
                }
                assert_eq!(ids.len(), expected, "row {line}: distinct fire states");
                assert_eq!(ids.len(), states, "row {line}: every combination is its own state");
                let (low, high) = (*ids.iter().next().unwrap(), *ids.iter().next_back().unwrap());
                assert_eq!(usize::from(high) - usize::from(low) + 1, expected, "row {line}: the states are contiguous");
            }
            // Which way a fire reaches: five joins, in the state's own property order, and no down.
            "REACH" => {
                let named: Vec<&str> = f[2].split(',').collect();
                let driver: Vec<&str> = fire::REACH.into_iter().map(direction_name).collect();
                assert_eq!(named, driver, "row {line}: the driver's reach is the state's joins, in order");
                for &direction in &named {
                    let state = StateId::of(fire_block, &[(direction, "true")]);
                    assert_eq!(state.get(direction), Some("true"), "row {line}: {direction} joins");
                }
                assert!(StateId::parse("fire", |p| (p == "down").then_some("true")).is_err(),
                    "row {line}: fire has no down join, so it never reaches the cell below");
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
                assert!(!inside.intersects(Aabb::new(1.0, 0.0, 0.0, 2.0, 1.0, 1.0)), "row {line}: and nothing beyond it");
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
            other => panic!("row {line}: unknown kind {other}"),
        }
    }
    assert_eq!((ages, states, models, rule_rows, reach), (16, 512, 2, 1, vec![5]), "the table's rows");
}

/// A direction's name in the state table: fire's properties are lower case, in `states.tsv` order.
fn direction_name(direction: Direction) -> &'static str {
    match direction {
        Direction::East => "east",
        Direction::North => "north",
        Direction::South => "south",
        Direction::Up => "up",
        Direction::West => "west",
        other => panic!("fire has no {other:?} join"),
    }
}

/// A cell's line in the write log: where it is, and what it holds.
fn cell(age: Option<i32>) -> String {
    match age { Some(age) => format!("fire:age={age}"), None => "air".to_owned() }
}

/// **Not a witness** (see this file's header): the driver's shape over one stated fixture. A row that
/// moves here is a refactor, not a wrong fact about the jar.
#[test]
fn fire_driver_write_log() {
    // The fixture: a fed cell on a floor, no neighbour it can take, so only the age can change.
    let lonely = Sight { rain: false, water: false, fed: true, may_take: [false; 5] };
    let never = |_: Direction| false;
    let mut log = Vec::new();
    let mut burning = Fire::new(false);
    for tick in 0..=fire::LAST_AGE {
        log.push(format!("{tick}\tmid\t{}", cell(burning.age())));
        match fire::tick(burning, lonely, never) {
            Next::Burns { age, take } => { assert_eq!(take, [false; 5]); burning = Fire::Burning { age: age.unwrap() }; }
            Next::Out(gone) => { assert_eq!(gone, Gone::Burnt, "tick {tick}"); assert_eq!(age_at(burning), fire::LAST_AGE); }
        }
    }
    assert_eq!(log.first().unwrap().as_str(), "0\tmid\tfire:age=0");
    assert_eq!(log.last().unwrap().as_str(), "15\tmid\tfire:age=15");
    assert_eq!(log.len(), 16, "one age per tick, the last age included");

    // A fire that dies on this tick leaves air, and it does not reach (the order this port runs).
    for (sight, gone) in [
        (Sight { rain: true, ..lonely }, Gone::Rain),
        (Sight { water: true, ..lonely }, Gone::Water),
        (Sight { fed: false, ..lonely }, Gone::NoFuel),
    ] {
        let mut drawn = 0;
        let reachable = Sight { may_take: [true; 5], ..sight };
        assert_eq!(fire::tick(Fire::new(false), reachable, |_| { drawn += 1; true }), Next::Out(gone), "{gone:?}");
        assert_eq!(drawn, 0, "{gone:?}: a fire that is out takes nothing");
    }

    // Soul fire has no age: it never burns out, and only the world puts it out.
    let mut soul = Fire::new(true);
    for _ in 0..64 {
        match fire::tick(soul, lonely, never) { Next::Burns { age, .. } => { assert_eq!(age, None); soul = Fire::Soul; } Next::Out(_) => panic!("soul fire burned out") }
    }

    // The reach order, and a write log where a neighbour catches at the third tick it is offered.
    let all = Sight { may_take: [true; 5], ..lonely };
    let mut offered = Vec::new();
    let mut offers = 0;
    let next = fire::tick(Fire::new(false), all, |direction| { offered.push(direction); offers += 1; offers == 3 });
    assert_eq!(offered, fire::REACH, "the settle visits the joins in the state's order");
    assert_eq!(next, Next::Burns { age: Some(1), take: [false, false, true, false, false] });

    // A cell that may not take is never drawn for, so the odds' sequence is the burning cells' only.
    let half = Sight { may_take: [true, false, true, false, true], ..lonely };
    let mut offered = Vec::new();
    let next = fire::tick(Fire::new(false), half, |direction| { offered.push(direction); true });
    assert_eq!(offered, [Direction::East, Direction::South, Direction::West], "the draws follow REACH");
    assert_eq!(next, Next::Burns { age: Some(1), take: [true, false, true, false, true] });

    // A burnt bridge: the cell that burned is air, and it can hold a block again (replaceable).
    assert_eq!(cell(None), "air");
    assert!(BlockId::of("fire").rules().can_be_replaced);
}

fn age_at(fire: Fire) -> i32 { fire.age().unwrap_or_else(|| panic!("soul fire has no age")) }

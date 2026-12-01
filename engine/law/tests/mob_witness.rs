//! The mob witness: a kind is a row, and a cow's tick and a zombie's tick are one mechanism.
//!
//! `data/mob.tsv` holds the jar's numbers — the attributes `createAttributes` builds, the box
//! `EntityTypes` sizes, the goal rows `registerGoals` adds, and the arithmetic of the wander draw —
//! one observation per row. On top of it four properties:
//!
//! - **the recurrence** (`body` + `sweep`): every tick obeys `LivingEntity.travelInAir`'s own
//!   identities, with the acceleration `getFrictionInfluencedSpeed` gives the row's speed;
//! - **the wander** (`clock`): the interval draw is `reducedTickDelay(120)` and the point is
//!   `LandRandomPos`' rule;
//! - **the melee**: `ATTACK_DAMAGE` on the `MeleeAttackGoal` interval, inside `DEFAULT_ATTACK_REACH`,
//!   for a body found within `FOLLOW_RANGE`;
//! - **one mechanism**: both kinds, and a third one built here as a row, run through the same
//!   `tick` with nothing but their rows differing.

use law::mob::{self, Draw, Draws, Goal, Mob, Row, COW, KINDS, MOB_ATTACK, ZOMBIE};
use law::{Block, BoxWorld, Vec3};

fn f64_of(hex: &str) -> f64 { f64::from_bits(u64::from_str_radix(hex, 16).expect("f64 bits")) }
fn f32_bits(v: f32) -> String { format!("{:08x}", v.to_bits()) }
fn f64_bits(v: f64) -> String { format!("{:016x}", v.to_bits()) }

/// The provenance rule every `tests/data` table keeps: each token names a source.
fn provenance(field: &str) {
    for token in field.split('+') {
        let (source, where_) = token.split_once(':').unwrap_or_else(|| panic!("provenance {token} names no source"));
        assert!(matches!(source, "jar" | "derived" | "recording"), "provenance source {source}");
        assert!(!where_.is_empty() && where_.contains(|c| c == ':' || c == '.' || c == '/'), "provenance {token} names nowhere");
    }
}

/// The jar's stone, from the generated tables.
fn stone() -> &'static Block { law::basis::cell::BlockId::of("stone").default_state().model_block() }

/// Flat stone: a floor at y = -1 and air above, out past the follow range and past two hundred ticks
/// of the fastest row's gait (a filled region is one box, so the extent costs nothing).
fn ground() -> BoxWorld {
    let mut world = BoxWorld::default();
    world.fill([-1024, -1, -1024], [1024, -1, 1024], stone().clone());
    world
}

fn row_of(kind: &str) -> &'static Row {
    KINDS.iter().find(|(name, _)| *name == format!("minecraft:{kind}")).unwrap_or_else(|| panic!("no kind {kind}")).1
}

/// Every gate of a row missing, on the AI turns `first..first + turns`: the wander's interval and the
/// melee's target draw are `nextInt`s, the two look goals are `nextFloat`s, and a leap or a shot needs
/// a body to aim at and draws nothing without one. `Mob.baseTick`'s ambience is the body's own tick,
/// not the AI's, so a record of the AI's draws does not hold it. `RandomStrollGoal.canUse` reads
/// `noActionTime` before its draw, so past the hundredth tick the wander asks nothing at all.
fn quiet(row: &Row, first: i32, ticks: i32) -> Vec<Draw> {
    let mut values = Vec::new();
    for tick in first..first + ticks {
        if !mob::ai_turn(tick, 0) { continue; }
        for goal in row.goals {
            match *goal {
                Goal::Wander { .. } if tick < 100 => values.push(Draw::Int(1)),
                Goal::Wander { .. } => {}
                Goal::Melee { .. } => values.push(Draw::Int(1)),
                Goal::Look { .. } | Goal::LookAround { .. } => values.push(Draw::Float(0.5)),
                Goal::Leap { .. } | Goal::Ranged { .. } => {}
            }
        }
    }
    values
}

/// Every row of `data/mob.tsv`, against the law.
#[test]
fn every_row_of_the_mob_table() {
    let mut seen = 0;
    for line in include_str!("data/mob.tsv").lines() {
        if line.starts_with('#') || line.trim().is_empty() { continue; }
        let f: Vec<&str> = line.split_whitespace().collect();
        provenance(f.last().expect("a row states its provenance"));
        seen += 1;
        match f[0] {
            // A kind's whole body: `createAttributes`' attributes, `EntityTypes`' box and eye, and
            // `Mob.doHurtTarget`'s damage under `mob_attack`'s gates.
            "row" => {
                let row = row_of(f[1]);
                assert_eq!(f64_bits(row.speed), f[2], "{} speed", f[1]);
                assert_eq!(f64_bits(row.follow), f[3], "{} follow", f[1]);
                assert_eq!(f32_bits(row.step), f[4], "{} step", f[1]);
                assert_eq!(f64_bits(row.jump), f[5], "{} jump", f[1]);
                assert_eq!(f32_bits(row.width), f[6], "{} width", f[1]);
                assert_eq!(f32_bits(row.height), f[7], "{} height", f[1]);
                assert_eq!(f32_bits(row.eye), f[8], "{} eye", f[1]);
                match (row.hit, f[9]) {
                    (None, "-") => assert_eq!(row.attack_interval, 0, "{} lands nothing", f[1]),
                    (Some(hit), amount) => {
                        assert_eq!(f32_bits(hit.amount), amount, "{} attack", f[1]);
                        assert_eq!(hit.exhaustion, MOB_ATTACK.exhaustion, "{} exhaustion", f[1]);
                        assert_eq!((hit.fire, hit.armor, hit.effects, hit.fall), (false, true, true, false), "{} gates", f[1]);
                    }
                    (None, amount) => panic!("{} lands {amount} where the row says no attack", f[1]),
                }
                assert_eq!(row.attack_interval.to_string(), f[10], "{} interval", f[1]);
            }
            // Which behaviours the kind's `registerGoals` gives it, in priority order.
            "goal" => {
                let row = row_of(f[1]);
                let index: usize = f[2].parse().expect("goal index");
                let goal = *row.goals.get(index).unwrap_or_else(|| panic!("{} has no goal {}", f[1], f[2]));
                match goal {
                    Goal::Wander { speed_modifier, interval, xz, y } => {
                        assert_eq!(f[3], "wander", "{line}");
                        assert_eq!(f64_bits(speed_modifier), f[4], "{line}");
                        assert_eq!(interval.to_string(), f[5], "{line}");
                        assert_eq!(xz.to_string(), f[6], "{line}");
                        assert_eq!(y.to_string(), f[7], "{line}");
                    }
                    Goal::Melee { speed_modifier } => {
                        assert_eq!(f[3], "melee", "{line}");
                        assert_eq!(f64_bits(speed_modifier), f[4], "{line}");
                        assert_eq!(f[5], "-", "{line}");
                    }
                    // The goal that writes the body's velocity: its own vertical, the kind's.
                    Goal::Leap { yd } => {
                        assert_eq!(f[3], "leap", "{line}");
                        assert_eq!(f32_bits(yd), f[4], "{line}");
                        assert_eq!((f[5], f[6], f[7]), ("-", "-", "-"), "{line}");
                    }
                    // The goal that keeps a clock and spends a shot: its speed, its countdown, its
                    // reach. The shot's own numbers are the `shot` row below, from another member.
                    Goal::Ranged { speed_modifier, interval, radius, .. } => {
                        assert_eq!(f[3], "ranged", "{line}");
                        assert_eq!(f64_bits(speed_modifier), f[4], "{line}");
                        assert_eq!(interval.to_string(), f[5], "{line}");
                        assert_eq!(f32_bits(radius), f[6], "{line}");
                        assert_eq!(f[7], "-", "{line}");
                    }
                    // The two goals that spend a draw a turn and nothing the trace carries: their
                    // probability, which is the whole of what `canUse` reads.
                    Goal::Look { probability } => {
                        assert_eq!(f[3], "look", "{line}");
                        assert_eq!(f32_bits(probability), f[4], "{line}");
                        assert_eq!((f[5], f[6], f[7]), ("-", "-", "-"), "{line}");
                    }
                    Goal::LookAround { probability } => {
                        assert_eq!(f[3], "look_around", "{line}");
                        assert_eq!(f32_bits(probability), f[4], "{line}");
                        assert_eq!((f[5], f[6], f[7]), ("-", "-", "-"), "{line}");
                    }
                }
            }
            // The numbers a kind's `performRangedAttack` hands `Projectile.shoot`.
            "shot" => {
                let row = row_of(f[1]);
                let index: usize = f[2].parse().expect("shot index");
                match row.goals.get(index) {
                    Some(Goal::Ranged { power, inaccuracy, .. }) => {
                        assert_eq!(f32_bits(*power), f[3], "{line}");
                        assert_eq!(f32_bits(*inaccuracy), f[4], "{line}");
                    }
                    other => panic!("{} has no ranged goal {index}: {other:?}", f[1]),
                }
            }
            // An attribute default a row rests on, from `Attributes.<clinit>`.
            "attr" => {
                let value = f64_of(f[2]);
                match f[1] {
                    "follow_range" => assert_eq!(f64_bits(COW.follow), f64_bits(value), "Mob.createMobAttributes over 32"),
                    "jump_strength" => assert_eq!(f64_bits(COW.jump), f64_bits(value), "the default both kinds hold"),
                    "gravity" => assert_eq!(f64_bits(law::basis::body::LIVING.gravity), f64_bits(value)),
                    "step_height" => assert_eq!(COW.step, value as f32, "LivingEntity.maxUpStep narrows the attribute"),
                    "horizontal_drag" => assert_eq!(f64_bits(law::basis::body::LIVING.air_drag as f64), f64_bits(value)),
                    "vertical_drag" => assert_eq!(f64_bits(law::basis::body::LIVING.drag_y as f64), f64_bits(value)),
                    "mob_attack_exhaustion" => assert_eq!(f64_bits(MOB_ATTACK.exhaustion as f64), f64_bits(value)),
                    "default_attack_reach" => assert_eq!(f64_bits(mob::default_attack_reach()), f64_bits(value)),
                    other => panic!("attr {other} is not one the rows rest on"),
                }
            }
            // The wander rule's numbers: `RandomStrollGoal`'s interval, `reducedTickDelay`, the
            // `generateRandomDirection` widths, the attempts, and the target goal's own interval.
            "wander" => {
                let value: i32 = f[2].parse().expect("a wander row carries an integer");
                let (interval, xz, y) = match COW.goals.first() { Some(Goal::Wander { interval, xz, y, .. }) => (*interval, *xz, *y), _ => panic!("a cow wanders") };
                match f[1] {
                    "interval" => assert_eq!(interval, value),
                    "reduced_interval" => assert_eq!(law::basis::clock::reduced(interval), value),
                    "xz" => assert_eq!(xz, value),
                    "y" => assert_eq!(y, value),
                    "candidate_width_xz" => assert_eq!(2 * xz + 1, value),
                    "candidate_width_y" => assert_eq!(2 * y + 1, value),
                    "attempts" => assert_eq!(value, 10),
                    "target_interval" => assert_eq!(law::basis::clock::reduced(10), value),
                    "attack_interval" => assert_eq!(ZOMBIE.attack_interval, value),
                    other => panic!("wander {other} is not a number of the draw"),
                }
            }
            // The leap's rule numbers: the band `canUse` reads, the two scales `start` writes, and
            // the draw's bound.
            "leap" => match f[1] {
                "near" => assert_eq!(f64_bits(mob::LEAP_NEAR), f64_bits(f64_of(f[2])), "{line}"),
                "far" => assert_eq!(f64_bits(mob::LEAP_FAR), f64_bits(f64_of(f[2])), "{line}"),
                "along" => assert_eq!(f64_bits(mob::LEAP_ALONG), f64_bits(f64_of(f[2])), "{line}"),
                "keep" => assert_eq!(f64_bits(mob::LEAP_KEEP), f64_bits(f64_of(f[2])), "{line}"),
                "interval" => assert_eq!(mob::LEAP_INTERVAL.to_string(), f[2], "{line}"),
                "reduced_interval" => assert_eq!(law::basis::clock::reduced(mob::LEAP_INTERVAL).to_string(), f[2], "{line}"),
                other => panic!("leap {other} is not a number of the leap's rule"),
            },
            // The shot's sight guard.
            "ranged" => {
                assert_eq!(f[1], "seen", "{line}");
                assert_eq!(mob::RANGED_SEEN.to_string(), f[2], "{line}");
            }
            // `generateRandomDirection`: `nextInt(2*xz+1) - xz` and `nextInt(2*y+1) - y`.
            "offset" => {
                let (i0, i1, i2): (i32, i32, i32) = (f[1].parse().unwrap(), f[2].parse().unwrap(), f[3].parse().unwrap());
                assert_eq!((i0 - 10).to_string(), f[4], "{line}");
                assert_eq!((i1 - 7).to_string(), f[5], "{line}");
                assert_eq!((i2 - 10).to_string(), f[6], "{line}");
            }
            // The drawn point for a body at (0.5, 0, 0.5) on clear ground: `BlockPos.containing` of
            // the offset added to the body, then `Vec3.atBottomCenterOf`.
            "point" => {
                let world = ground();
                let values = [Draw::Float(0.5), Draw::Int(f[1].parse().unwrap()), Draw::Int(f[2].parse().unwrap()), Draw::Int(f[3].parse().unwrap())];
                let mut draws = Draws::new(&values);
                let at = mob::wander_target(&world, Vec3::new(0.5, 0.0, 0.5), 10, 7, &mut draws).expect("a point");
                assert_eq!((f64_bits(at.x), f64_bits(at.y), f64_bits(at.z)), (f[4].to_string(), f[5].to_string(), f[6].to_string()), "{line}");
                assert_eq!(draws.taken(), 4, "one float and three ints: {line}");
            }
            kind => panic!("mob.tsv row kind {kind}"),
        }
    }
    assert!(seen > 20, "the table holds the rows: {seen}");
}

/// The terrains the draw's refusals need: a solid cell, and a wet one.
#[test]
fn the_draw_refuses_the_water_and_lifts_out_of_the_solid() {
    let mut wet = ground();
    wet.fill([0, 0, 0], [0, 0, 0], law::basis::cell::BlockId::of("water").default_state().model_block().clone());
    // The first candidate is the body's own cell, which is water: the draw takes the next one.
    let values = [Draw::Float(0.5), Draw::Int(10), Draw::Int(7), Draw::Int(10), Draw::Int(0), Draw::Int(0), Draw::Int(0)];
    let mut draws = Draws::new(&values);
    let at = mob::wander_target(&wet, Vec3::new(0.5, 0.0, 0.5), 10, 7, &mut draws).expect("a point");
    assert_eq!((at.x, at.y, at.z), (-9.5, -7.0, -9.5), "the second candidate");
    assert_eq!(draws.taken(), 7, "two attempts, the first refused");
    // One draw in a thousand takes the plain stroll, which does not care that the cell is wet.
    let values = [Draw::Float(0.0005), Draw::Int(10), Draw::Int(7), Draw::Int(10)];
    let mut draws = Draws::new(&values);
    assert_eq!(mob::wander_target(&wet, Vec3::new(0.5, 0.0, 0.5), 10, 7, &mut draws), Some(Vec3::new(0.5, 0.0, 0.5)));
    // A drawn cell inside stone is lifted to the first cell above it that is not solid.
    let mut buried = ground();
    buried.fill([0, 3, 0], [0, 3, 0], stone().clone());
    let values = [Draw::Float(0.5), Draw::Int(10), Draw::Int(7), Draw::Int(10)];
    let mut draws = Draws::new(&values);
    assert_eq!(mob::wander_target(&buried, Vec3::new(0.5, 3.0, 0.5), 10, 7, &mut draws), Some(Vec3::new(0.5, 4.0, 0.5)));
}

/// `LivingEntity.travelInAir`'s own identities on both kinds: the input vector through the sine
/// table, `getFrictionInfluencedSpeed`'s acceleration, the sweep, the drag.
#[test]
fn both_kinds_obey_the_travel_recurrence() {
    for (name, row) in KINDS {
        let world = ground();
        let mut m = Mob::new(row, Vec3::new(0.5, 0.0, 0.5), 0);
        m.on_ground = true;
        // The resting vertical velocity: gravity and the drag already at their fixed point, which is
        // what keeps the sweep reporting the ground under the body.
        m.velocity = Vec3::new(0.0, (0.0 - law::basis::body::LIVING.gravity) * law::basis::body::LIVING.drag_y as f64, 0.0);
        m.speed_modifier = 1.0;
        m.route = vec![[0.5, 0.0, 10_000.5]];             // the route a caller gives for a point, out past
                                                          // forty ticks of the fastest row's gait
        // The AI's draws, tick by tick: each goal of the row fails its gate on the ticks the selector
        // is asked (`ai_turn`), so the route stays the one written here. `Mob.baseTick`'s ambience is
        // not in a record: it is the body's own tick, and `tick_live` spends it.
        let mut values = Vec::new();
        for tick in 1..=40 {
            if mob::ai_turn(tick, 0) {
                for goal in row.goals {
                    match *goal {
                        Goal::Wander { .. } => values.push(Draw::Int(1)),             // nextInt(reduced) != 0
                        Goal::Melee { .. } => values.push(Draw::Int(1)),              // the target goal's draw
                        Goal::Look { .. } | Goal::LookAround { .. } => values.push(Draw::Float(0.5)),
                        Goal::Leap { .. } | Goal::Ranged { .. } => {}                 // no target, no draw
                    }
                }
            }
        }
        let mut draws = Draws::new(&values);
        let f = law::math::modified_friction(stone().friction, 1.0);
        let g = (f * law::basis::body::LIVING.air_drag) as f64;
        let acceleration = (row.speed as f32) * (0.21600002f32 / (f * f * f));   // getFrictionInfluencedSpeed
        for tick in 0..40 {
            let (p0, v0) = (m.position, m.velocity);
            let step = m.tick(&world, &[], &mut draws);
            // MoveControl takes the attribute's speed, and Mob.setSpeed writes zza with it.
            assert_eq!(m.speed, (1.0 * row.speed) as f32, "{name}: {tick} MoveControl's speed");
            assert_eq!(m.forward, m.speed, "{name}: {tick} zza");
            // moveRelative normalizes the input when it is longer than one: the vector is the row's
            // speed (a unit direction at most), times getFrictionInfluencedSpeed's acceleration.
            let a = (m.speed.min(1.0) as f64) * (acceleration as f64);      // moveRelative's input vector
            // The position advances by the pre-drag velocity; the drag lands on v * (f * 0.91).
            assert_eq!(m.position.z, p0.z + (v0.z + a), "{name}: {tick} z position");
            assert_eq!(m.position.x, p0.x + v0.x, "{name}: {tick} no sideways input");
            assert_eq!(m.velocity.z, (v0.z + a) * g, "{name}: {tick} z velocity");
            assert_eq!(m.velocity.x, v0.x * g, "{name}: {tick} x velocity");
            // On the floor the vertical move is clamped, so the drag lands on zero: gravity alone.
            assert_eq!(m.velocity.y, (0.0 - law::basis::body::LIVING.gravity) * law::basis::body::LIVING.drag_y as f64, "{name}: {tick} y velocity");
            assert!(!step.jumped, "{name}: {tick} nothing asked it to step up");
        }
    }
}

/// The steady gait each row buys, printed so the figure is read rather than asserted to a tolerance.
#[test]
fn the_gait_each_row_buys() {
    for (name, row) in KINDS {
        let world = ground();
        let mut m = Mob::new(row, Vec3::new(0.5, 0.0, 0.5), 0);
        m.on_ground = true;
        m.speed_modifier = 1.0;
        m.route = vec![[0.5, 0.0, 10_000.5]];
        let values = quiet(row, 1, 260); let mut draws = Draws::new(&values);
        for _ in 0..200 { m.tick(&world, &[], &mut draws); }
        let start = m.position.z;
        m.tick(&world, &[], &mut draws);
        let per_tick = m.position.z - start;
        println!("{name}: {} m/tick, {:.6} m/s, {:.3} blocks in 200 ticks", per_tick, per_tick * 20.0, start);
    }
}

/// The wander's gate is `RandomStrollGoal.canUse`: one draw in `reducedTickDelay(120)`, and a zero
/// starts the walk to the point the next four draws name.
#[test]
fn the_wander_fires_on_the_jars_interval() {
    let world = ground();
    let mut m = Mob::new(&COW, Vec3::new(0.5, 0.0, 0.5), 0);
    // id 0: the AI runs on tick 1 and every even tick after it. Six turns of a missed interval with
    // the two look gates behind it, then a zero and the point.
    let mut values: Vec<Draw> = Vec::new();
    for _ in 0..6 { values.extend([Draw::Int(1), Draw::Float(0.5), Draw::Float(0.5)]); }
    values.extend([Draw::Int(0), Draw::Float(0.5), Draw::Int(10), Draw::Int(7), Draw::Int(10)]);
    let mut draws = Draws::new(&values);
    let mut ai_ticks = 0;
    for tick in 1..=12 {
        let ran = tick % 2 == 0 || tick <= 1;
        let step = m.tick(&world, &[], &mut draws);
        if !ran { continue; }
        ai_ticks += 1;
        if ai_ticks <= 6 {
            assert_eq!(step.goal, None, "tick {tick}: the interval has not come round");
        } else {
            assert_eq!(step.goal, Some(0), "tick {tick}: the wander starts");
            assert_eq!(step.drawn, Some([0.5, 0.0, 0.5]), "tick {tick}: the draw names the body's own cell");
        }
    }
    assert_eq!(ai_ticks, 7, "tick 1 and the even ticks of twelve");
    assert_eq!(draws.taken(), values.len(), "every draw the seven turns and the point name");
    assert!(m.route.is_empty(), "the route is the caller's: `Step::drawn` says where it goes");
}

/// Follow range, the sight line and the reach: what a target goal and a melee see.
#[test]
fn the_follow_range_is_the_rows() {
    let world = ground();
    let zombie = Mob::new(&ZOMBIE, Vec3::new(0.5, 0.0, 0.5), 0);
    let cow = Mob::new(&COW, Vec3::new(0.5, 0.0, 0.5), 0);
    let at = |x: f64| mob::player_body(Vec3::new(x, 0.0, 0.5));
    assert_eq!(mob::nearest(&world, &zombie, &[at(34.0)]), Some(0), "inside the zombie's 35");
    assert_eq!(mob::nearest(&world, &zombie, &[at(36.0)]), None, "outside the zombie's 35");
    assert_eq!(mob::nearest(&world, &cow, &[at(15.0)]), Some(0), "inside the cow's 16");
    assert_eq!(mob::nearest(&world, &cow, &[at(17.0)]), None, "outside the cow's 16");
    assert_eq!(mob::nearest(&world, &zombie, &[at(20.0), at(3.0)]), Some(1), "the nearest body wins");
    let mut walled = ground();
    walled.fill([2, 0, -1], [2, 3, 1], stone().clone());
    assert_eq!(mob::nearest(&walled, &zombie, &[at(4.0)]), None, "a wall breaks the sight line");
}

/// `MeleeAttackGoal`: `ATTACK_DAMAGE` on its interval, inside `DEFAULT_ATTACK_REACH`. The cow lands
/// nothing, because its row has no melee goal and no damage.
#[test]
fn the_zombie_hits_on_its_interval_and_the_cow_never() {
    let world = ground();
    let mut m = Mob::new(&ZOMBIE, Vec3::new(0.5, 0.0, 0.5), 0);
    m.game_time = 100;                                    // a mob that spawned long after tick 0
    m.no_action_time = 100;                               // and past its wander's hundred ticks: the hunt is the row's one draw
    let foe = [mob::player_body(Vec3::new(1.5, 0.0, 0.5))];
    let mut draws = Draws::new(&[Draw::Int(0); 64]);
    let mut hits = Vec::new();
    for tick in 0..61 {
        m.route = vec![[1.5, 0.0, 0.5]];                  // the caller keeps the route current
        if let Some((index, hit)) = m.tick(&world, &foe, &mut draws).hit {
            assert_eq!(index, 0);
            assert_eq!(hit, ZOMBIE.hit.unwrap(), "tick {tick}: mob_attack for ATTACK_DAMAGE");
            assert_eq!(hit.amount, 3.0);
            hits.push(tick);
        }
    }
    assert_eq!(hits, vec![0, 20, 40, 60], "MeleeAttackGoal's twenty ticks");
    // Past the reach it walks in and lands its first blow only once it is close enough: the reach is
    // box to box, so the centres close to `DEFAULT_ATTACK_REACH` plus the two half-widths.
    let mut far = Mob::new(&ZOMBIE, Vec3::new(0.5, 0.0, 0.5), 0);
    far.game_time = 100;
    far.no_action_time = 100;
    let beyond = [mob::player_body(Vec3::new(2.5, 0.0, 0.5))];
    let mut draws = Draws::new(&[Draw::Int(0); 64]);
    let gap = mob::default_attack_reach() + 0.6;            // reach plus the two half-widths
    let mut first = None;
    for tick in 0..40 {
        far.route = vec![[2.5, 0.0, 0.5]];
        let before = beyond[0].position.x - far.position.x;   // the blow is read before the walk
        let step = far.tick(&world, &beyond, &mut draws);
        if step.hit.is_some() {
            first = Some(tick);
            break;
        }
        assert!(before > gap, "a blow before the reach at {tick}: {before}");
    }
    assert!(first.is_some_and(|tick| tick > 0), "the walk in comes first: {first:?}");
    assert_eq!(far.target, Some(0), "still chased");
    // The cow: the same ground, the same body standing next to it, no hit and no target.
    let mut cow = Mob::new(&COW, Vec3::new(0.5, 0.0, 0.5), 0);
    cow.game_time = 100;
    let values = quiet(&COW, 1, 120); let mut draws = Draws::new(&values);
    for tick in 0..100 {
        cow.route = vec![[1.5, 0.0, 0.5]];
        assert!(cow.tick(&world, &foe, &mut draws).hit.is_none(), "a cow lands nothing at {tick}");
        assert_eq!(cow.target, None, "a cow has no target goal");
    }
}

/// The third kind: a sheep, exactly as `Sheep.createAttributes`, `EntityTypes.SHEEP` and
/// `Sheep.registerGoals` describe it. It runs through the same `tick` with no line of its own, which
/// is the whole cost of a kind.
#[test]
fn a_third_kind_is_a_row() {
    const SHEEP: Row = Row {
        speed: 0.23f32 as f64,      // Sheep.createAttributes MOVEMENT_SPEED 0.23000000417232513d
        follow: 16.0,               // Mob.createMobAttributes FOLLOW_RANGE 16 over the attribute's 32
        step: 0.6,
        jump: 0.42f32 as f64,
        width: 0.9,                 // EntityTypes.SHEEP sized(0.9f, 1.3f), eye 1.235f
        height: 1.3,
        eye: 1.235,
        hit: None,
        attack_interval: 0,
        goals: &[Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
    };
    let world = ground();
    let mut sheep = Mob::new(&SHEEP, Vec3::new(0.5, 0.0, 0.5), 3);
    sheep.on_ground = true;
    sheep.route = vec![[0.5, 0.0, 10.5]];
    sheep.speed_modifier = 1.0;                     // the caller steers at the goal's modifier
    let values = quiet(&SHEEP, 1, 260); let mut draws = Draws::new(&values);
    for _ in 0..20 { assert!(sheep.tick(&world, &[], &mut draws).hit.is_none()); }
    assert!(sheep.position.z > 0.5, "the sheep walked its row's speed");
    // Only the numbers matter: the same box and the zombie's speed walks as a row that says so.
    const HALF: Row = Row { speed: ZOMBIE.speed, ..COW };
    let mut a = Mob::new(&HALF, Vec3::new(0.5, 0.0, 0.5), 0);
    let mut b = Mob::new(&COW, Vec3::new(0.5, 0.0, 0.5), 0);
    (a.on_ground, b.on_ground) = (true, true);
    (a.speed_modifier, b.speed_modifier) = (1.0, 1.0);
    (a.route, b.route) = (vec![[0.5, 0.0, 10.5]], vec![[0.5, 0.0, 10.5]]);
    let (av, bv) = (quiet(&HALF, 1, 30), quiet(&COW, 1, 30));
    let (mut ad, mut bd) = (Draws::new(&av), Draws::new(&bv));
    for _ in 0..20 { a.tick(&world, &[], &mut ad); b.tick(&world, &[], &mut bd); }
    assert!(b.position.z < a.position.z, "the faster row goes further on the same body");
}

/// A cow never leaves the ground it walks, and the reason is its goal table: the body holds the
/// jar's jump (`JUMP_STRENGTH` 0.42, `JumpControl` on every `Mob`), and only a goal that steers the
/// waypoint above a step can spend it — which nothing a cow does asks for.
#[test]
fn a_cow_walks_and_the_jump_stays_in_the_row() {
    let world = ground();
    let resting = Vec3::new(0.0, (0.0 - law::basis::body::LIVING.gravity) * law::basis::body::LIVING.drag_y as f64, 0.0);
    let mut cow = Mob::new(&COW, Vec3::new(0.5, 0.0, 0.5), 0);
    (cow.on_ground, cow.velocity) = (true, resting);
    // AI tick 1 draws a point five blocks along +x; every later draw is a miss, so one walk.
    let mut values: Vec<Draw> = vec![Draw::Int(0), Draw::Float(0.5), Draw::Int(15), Draw::Int(7), Draw::Int(10)];
    values.extend(quiet(&COW, 2, 400));
    let mut draws = Draws::new(&values);
    let mut jumps = 0;
    let mut hits = 0;
    for _ in 0..400 {
        let step = cow.tick(&world, &[mob::player_body(cow.position)], &mut draws);
        if let Some([x, y, z]) = step.drawn { cow.route = vec![[x, y, z]]; }
        jumps += step.jumped as i32;
        hits += step.hit.is_some() as i32;
    }
    assert_eq!(jumps, 0, "the wander never lifts a cow");
    assert_eq!(hits, 0, "a cow lands nothing");
    assert!(cow.position.x > 2.0, "it walked the drawn point: {}", cow.position.x);
    // The body's jump is the jar's, and the steer is the only thing that spends it.
    let mut up = Mob::new(&COW, Vec3::new(0.5, 0.0, 0.5), 0);
    (up.on_ground, up.velocity) = (true, resting);
    up.speed_modifier = 1.0;
    up.route = vec![[0.5, 1.5, 0.5]];                   // a waypoint above a step
    let upv = quiet(&COW, 1, 8); let mut draws = Draws::new(&upv);
    assert!(up.tick(&world, &[], &mut draws).jumped, "the same body lifts when the steer asks");
    assert_eq!(up.velocity.y, (0.42f32 as f64 - law::basis::body::LIVING.gravity) * law::basis::body::LIVING.drag_y as f64, "jumpFromGround and the drag");
}

/// A draw the record does not hold is a refusal, never a guess.
#[test]
#[should_panic(expected = "the record ends at")]
fn a_missing_draw_is_a_refusal() {
    let world = ground();
    let mut m = Mob::new(&COW, Vec3::new(0.5, 0.0, 0.5), 0);
    let mut draws = Draws::new(&[Draw::Int(0)]);
    m.tick(&world, &[], &mut draws);
}


/// `LeapAtTargetGoal`: the goal writes the body's velocity itself, so a leap is the row's `yd` and
/// `body`'s direction — not `jumpFromGround`, which takes a max with what the body had and adds the
/// sprint term. The band, the ground and the draw are the goal's own; a cow beside the same body stays
/// on the floor for a hundred ticks because its row holds no leap.
#[test]
fn the_leap_is_the_goals_band_and_numbers_on_the_bodys_own_velocity() {
    let world = ground();
    let spider = row_of("spider");
    let at = |x: f64| mob::player_body(Vec3::new(x, 0.0, 0.5));
    let resting = Vec3::new(0.0, (0.0 - law::basis::body::LIVING.gravity) * law::basis::body::LIVING.drag_y as f64, 0.0);
    // A body already moving, so the `0.2` term shows: the leap keeps a fifth of what it had.
    let mut m = Mob::new(spider, Vec3::new(0.5, 0.0, 0.5), 0);
    (m.on_ground, m.velocity) = (true, resting.plus(Vec3::new(0.05, 0.0, 0.0)));
    let foe = [at(3.5)];                                    // three blocks: nine squared, in the band
    let mut draws = Draws::new(&[Draw::Int(0); 8]);
    let step = m.tick(&world, &foe, &mut draws);
    assert_eq!(step.goal, Some(0), "the leap is the spider's first goal");
    assert_eq!(draws.taken(), 1, "one draw in `reduced(5)`, and no other goal asked");
    // `start`: dir = (3, 0, 0); `normalize() * 0.4 + deltaMovement * 0.2` = (0.4, 0, 0) + (0.01, 0, 0),
    // and the position advances by that velocity before the drag.
    let along = 0.4f64 + 0.05 * 0.2;
    assert_eq!(m.position.x, 0.5 + along, "the leap's horizontal");
    assert_eq!(m.position.y, 0.4f32 as f64, "the row's yd leaves the floor");
    assert_eq!(m.position.z, 0.5, "no sideways part");
    assert_eq!(m.velocity.y, (0.4f32 as f64 - law::basis::body::LIVING.gravity) * law::basis::body::LIVING.drag_y as f64, "gravity and the drag after the leap");
    assert!(!step.jumped, "a leap is not the jump gate");
    assert!(!m.on_ground, "and the body is airborne");
    assert_eq!(m.running, Some(0), "`canContinueToUse` is `!onGround`, so it holds the goal");
    // The band is the goal's — two to four blocks, on the squared distance — and it is read before
    // the draw: a body out of the band draws nothing, so the wander behind it takes the very same
    // zero and walks instead of leaping.
    for x in [1.9, 4.6] {
        let mut m = Mob::new(spider, Vec3::new(0.5, 0.0, 0.5), 0);
        (m.on_ground, m.velocity) = (true, resting);
        let mut draws = Draws::new(&[Draw::Int(0), Draw::Float(0.5), Draw::Int(10), Draw::Int(7), Draw::Int(10)]);
        let step = m.tick(&world, &[at(x)], &mut draws);
        assert_eq!(step.goal, Some(1), "{x} is outside the band, so the wander takes the turn");
        assert_eq!(draws.taken(), 5, "{x}: the leap drew nothing, and the wander drew its point");
        assert_eq!(m.position.y, 0.0, "{x}: and nothing left the floor");
    }
    // In the air, and on a non-zero draw, nothing leaps.
    let mut air = Mob::new(spider, Vec3::new(0.5, 0.0, 0.5), 0);
    air.on_ground = false;
    let mut air_draws = Draws::new(&[Draw::Int(0), Draw::Float(0.5), Draw::Int(10), Draw::Int(7), Draw::Int(10)]);
    assert_ne!(air.tick(&world, &foe, &mut air_draws).goal, Some(0), "a body in the air cannot leap");
    let mut missed = Mob::new(spider, Vec3::new(0.5, 0.0, 0.5), 0);
    (missed.on_ground, missed.velocity) = (true, resting);
    let mut missed_draws = Draws::new(&[Draw::Int(1); 8]);
    assert!(missed.tick(&world, &foe, &mut missed_draws).goal.is_none(), "one draw in three leaps");
    assert_eq!(missed_draws.taken(), 2, "the leap drew and missed, and the wander missed behind it");
    // A cow, beside the same body, for a hundred ticks: the floor holds it.
    let mut cow = Mob::new(&COW, Vec3::new(0.5, 0.0, 0.5), 0);
    (cow.on_ground, cow.velocity) = (true, resting);
    let values = quiet(&COW, 1, 120); let mut draws = Draws::new(&values);
    for tick in 0..100 {
        assert!(!cow.tick(&world, &foe, &mut draws).jumped, "a cow lifts at {tick}");
        assert_eq!(cow.position.y, 0.0, "a cow leaves the floor at {tick}");
    }
}

/// `RangedAttackGoal` over `Llama.spit`: the clock starts at -1, the shot leaves on the forty-first
/// tick and every fortieth after, six doubles are its spread, and the velocity is `body`'s three
/// functions on the jar's direction — the target's third height from the mouth, lifted by a fifth of
/// the horizontal distance. A wall means no shot at all, because the goal returns before it resets.
#[test]
fn the_llama_looses_a_shot_on_its_clock_through_the_bodys_shot() {
    let world = ground();
    let llama = row_of("llama");
    let foe = [mob::player_body(Vec3::new(10.5, 0.0, 0.5))];
    let six = [Draw::Double(0.25), Draw::Double(0.5), Draw::Double(0.125), Draw::Double(0.75), Draw::Double(0.5), Draw::Double(0.5)];
    let mut values: Vec<Draw> = Vec::new();
    for _ in 0..8 { values.extend(six); }
    let mut m = Mob::new(llama, Vec3::new(0.5, 0.0, 0.5), 0);
    m.on_ground = true;
    m.velocity = Vec3::new(0.0, (0.0 - law::basis::body::LIVING.gravity) * law::basis::body::LIVING.drag_y as f64, 0.0);
    let mut draws = Draws::new(&values);
    let mut ticks = Vec::new();
    let mut shots = Vec::new();
    for tick in 1..=90 {
        let step = m.tick(&world, &foe, &mut draws);
        if let Some(shot) = step.shot { ticks.push(tick); shots.push(shot); }
    }
    assert_eq!(ticks, vec![41, 81], "attackTime -1 and then forty: the first tick sets the clock");
    assert_eq!(draws.taken(), 12, "six doubles a shot, and no other goal of the row draws");
    assert_eq!(m.position, Vec3::new(0.5, 0.0, 0.5), "the llama stood still: no route was supplied");
    // `Llama.spit`'s direction, spelled out: dx, the target's `getY(1/3)` against the mouth
    // `getEyeY() - 0.1`, dz, and the vertical lifted by `0.2` of the horizontal distance.
    let (dx, dz): (f64, f64) = (10.5 - 0.5, 0.5 - 0.5);      // the target stands straight along x
    let mouth = 0.0 + llama.eye as f64 - 0.10000000149011612;
    let dy = (0.0 + 1.8f32 as f64 * (1.0 / 3.0)) - mouth;
    let lift = (dx * dx + dz * dz).sqrt() * 0.20000000298023224;
    let spread = law::basis::body::spread(10.0, [0.25, 0.5, 0.125, 0.75, 0.5, 0.5]);
    let expected = law::basis::body::shoot(Vec3::new(dx, dy + lift, dz), 1.5, spread);
    assert_eq!(shots[0].velocity, expected, "the row's power and inaccuracy on the jar's direction");
    assert!(expected.z == 0.0 && expected.x > 0.0, "the shot goes at the body it aimed at");
    assert_eq!(shots[0].y_rot, law::basis::body::facing(shots[0].velocity).0, "`Projectile.shoot` takes the facing from the velocity");
    assert_eq!(shots[0].x_rot, law::basis::body::facing(shots[0].velocity).1);
    // A wall between the two. The target stands — the caller's foe slice says so, which is what a
    // target goal would have done — and the shot does not leave: the goal returns on its firing tick
    // before it resets, so the clock restarts and not one of the six doubles is taken.
    let mut walled = ground();
    walled.fill([5, 0, 0], [5, 3, 1], stone().clone());
    let mut blocked = Mob::new(llama, Vec3::new(0.5, 0.0, 0.5), 0);
    blocked.on_ground = true;
    blocked.target = Some(0);
    let mut draws = Draws::new(&values);
    for tick in 1..=90 {
        assert!(blocked.tick(&walled, &foe, &mut draws).shot.is_none(), "a shot through a wall at {tick}");
    }
    assert_eq!(draws.taken(), 0, "and not one draw: the sight is read before the spread");
    assert!(blocked.see_time == 0, "the sight counter never rises through a wall");
}

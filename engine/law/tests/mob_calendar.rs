//! A mob's cadence, on the world's own calendar.
//!
//! Every claim here is made by running [`MobWorld::step_tick`] and reading what the world says it
//! did: `consulted` (the columns it read), `looked` (the turns it materialised), `fired` (the causes
//! the wheel handed over) and `wakes` (the re-derivations an edit bought). Nothing in this file
//! loops over entries or asks an entry a question, and no schedule of its own is kept: a test's
//! `for now in 0..N { wheel.due(now) }` proves a wheel rests, but about a wheel the test drives.
//! Here the world holds the calendar, the world reads it once per tick, and the numbers are the
//! world's.
//!
//! The three sentences this file exists for:
//!
//! - a cow standing in a world wakes nothing until its own wander is due, and costs one column a
//!   tick and one look a turn — not `entries × ticks`;
//! - a zombie's hunt fires on its own ticks: the target goal's draw at each parity turn, its
//!   twenty-tick re-check, and the blow on `MeleeAttackGoal`'s interval;
//! - the draws arrive as recorded inputs, and a record that runs out is a refusal.

#[path = "support/walk.rs"]
mod walk;

use law::certificate::{Class, Dep, Evidence, Generator, Table};
use law::mob::{self, Cadence, Draw, Mob, Row, COW, KINDS, ZOMBIE};
use law::sim::SimWorld;
use law::{Block, Vec3, World};

fn f32_bits(v: f32) -> String { format!("{:08x}", v.to_bits()) }
fn f64_bits(v: f64) -> String { format!("{:016x}", v.to_bits()) }

/// The jar's stone, from the generated tables.
fn stone() -> &'static Block { law::basis::cell::BlockId::of("stone").default_state().model_block() }

/// Flat stone: a floor at y = -1 and air above, out past every follow range.
fn ground() -> law::BoxWorld {
    let mut world = law::BoxWorld::default();
    world.fill([-64, -1, -64], [64, -1, 64], stone().clone());
    world
}

fn row_of(kind: &str) -> &'static Row {
    KINDS.iter().find(|(name, _)| *name == format!("minecraft:{kind}")).unwrap_or_else(|| panic!("no kind {kind}")).1
}

/// A cow's idle turn, `turns` of them: the wander's failing interval and the two look gates, in the
/// order `GoalSelector` asks them. `Mob.baseTick`'s ambience is the body's own tick, so a record of
/// the AI's draws does not hold it.
fn cow_turns(turns: usize) -> Vec<Draw> {
    let mut values = Vec::new();
    for _ in 0..turns { values.extend([Draw::Int(1), Draw::Float(0.5), Draw::Float(0.5)]); }
    values
}

/// One mob's state, field by field: the boundary a witness compares, with every field naming itself
/// in a failure. A whole-struct `PartialEq` would also compare the row pointer and hide which field
/// moved.
fn same(left: &Mob, right: &Mob, what: &str) {
    assert_eq!(f64_bits(left.position.x), f64_bits(right.position.x), "{what}: position.x");
    assert_eq!(f64_bits(left.position.y), f64_bits(right.position.y), "{what}: position.y");
    assert_eq!(f64_bits(left.position.z), f64_bits(right.position.z), "{what}: position.z");
    assert_eq!(f64_bits(left.velocity.x), f64_bits(right.velocity.x), "{what}: velocity.x");
    assert_eq!(f64_bits(left.velocity.y), f64_bits(right.velocity.y), "{what}: velocity.y");
    assert_eq!(f64_bits(left.velocity.z), f64_bits(right.velocity.z), "{what}: velocity.z");
    assert_eq!(f32_bits(left.y_rot), f32_bits(right.y_rot), "{what}: y_rot");
    assert_eq!(f32_bits(left.speed), f32_bits(right.speed), "{what}: speed");
    assert_eq!(f32_bits(left.forward), f32_bits(right.forward), "{what}: zza");
    assert_eq!(f32_bits(left.sideways), f32_bits(right.sideways), "{what}: xxa");
    assert_eq!(left.on_ground, right.on_ground, "{what}: on_ground");
    assert_eq!(left.horizontal_collision, right.horizontal_collision, "{what}: horizontalCollision");
    assert_eq!(left.jumping, right.jumping, "{what}: jumping");
    assert_eq!(left.no_jump_delay, right.no_jump_delay, "{what}: noJumpDelay");
    assert_eq!(left.tick_count, right.tick_count, "{what}: tickCount");
    assert_eq!(left.game_time, right.game_time, "{what}: gameTime");
    assert_eq!(left.no_action_time, right.no_action_time, "{what}: noActionTime");
    assert_eq!(left.route, right.route, "{what}: route");
    assert_eq!(left.running, right.running, "{what}: running goal");
    assert_eq!(left.wanted, right.wanted, "{what}: wanted");
    assert_eq!(left.target, right.target, "{what}: target");
    assert_eq!(left.ticks_until_next_attack, right.ticks_until_next_attack, "{what}: attack cooldown");
    assert_eq!(left.last_can_use_check, right.last_can_use_check, "{what}: lastCanUseCheck");
    assert_eq!(left.attack_time, right.attack_time, "{what}: attackTime");
    assert_eq!(left.see_time, right.see_time, "{what}: seeTime");
    assert_eq!(f64_bits(left.speed_modifier), f64_bits(right.speed_modifier), "{what}: speedModifier");
}

/// A cow standing in a world: nothing is looked at until its own turn, the world asks one column a
/// tick, every look was a turn it ran, and no edit bought a wake-up.
#[test]
fn a_cow_standing_in_a_world_wakes_nothing_until_its_wander_is_due() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    // Every interval draw is a miss, so the cow stands for the whole window: the state the claim is
    // about, and the wander is never anything but due.
    let draws = cow_turns(128);
    let cow = world.spawn(&COW, Vec3::new(0.5, 0.0, 0.5), 0, &draws);

    // Before its first turn: one entry, nothing asked, nothing looked at, nothing woken.
    assert_eq!(world.calendar().len(), 1, "a mob is one entry, not one per cadence");
    assert_eq!(world.calendar().consulted(), 0, "the world has not ticked yet");
    assert_eq!(world.calendar().looked(), 0, "and no entry has been materialised");
    assert_eq!(world.calendar().wakes(), 0);
    let handle = world.mob_handle(cow);
    let placed = world.calendar().entry(handle).expect("a placed entry");
    assert_eq!(placed.first_tick(), 1, "a body with ground to find owes the next tick");
    assert_eq!(placed.seat().class, Class::Mob, "the mobs' own column");
    assert_eq!(placed.seat().owner, Generator::Mob, "re-derived by `mob::turn`");
    assert_eq!(
        placed.seat().evidence,
        Evidence { table: Table::Mob, row: 112 },
        "the goal row that gives this kind somewhere to be"
    );

    let ticks = 64u64;
    let mut turns = 0u64;
    for _ in 0..ticks {
        let tick = world.step_tick();
        turns += tick.mob_ticks_ran as u64;
        assert_eq!(tick.mob_ticks_ran, world.mob_log().causes.len(), "every cause the world ran was a turn");
        assert!(world.mob_log().causes.iter().all(|c| c.mob == cow), "only the cow's turns");
    }

    // The claim: the world asked its calendar once a tick and looked at an entry only when that
    // entry had something to say — one look per turn, and none to find out.
    assert_eq!(
        world.calendar().consulted(),
        3 * ticks,
        "three columns a tick — the cells', the fluid's and the mobs' — and no question per entry"
    );
    assert_eq!(world.calendar().looked(), turns, "one look per turn, and none to find out");
    assert_eq!(world.calendar().fired(), turns, "every turn was a cause the wheel handed over");
    assert_eq!(world.calendar().wakes(), 0, "nothing in this world was edited");
    // Tick 1 is the body's (it has ground to find), then the AI's parity: every even tick of 64.
    assert_eq!(turns, 1 + 32, "the body's first turn, then the parity's");
    // The cadence's own price: one interval draw an AI turn, taken from the record.
    assert_eq!(world.draws_taken(cow), 3 * turns as usize, "the wander's interval and the two look gates an AI turn");

    // The entry now: the AI's, judged by the bound the gate will draw against.
    let entry = world.calendar().entry(handle).expect("a placed entry");
    assert_eq!(entry.seat().evidence, Evidence { table: Table::Mob, row: 124 }, "`wander reduced_interval`");
    assert_eq!(entry.first_tick(), 66, "the cow's next parity turn, one period on");

    // What a driver that was in fact scanning would have cost, printed so the zero is a number: one
    // look per entry per tick. The world's account of the same window is `looked` above.
    let entries = world.calendar().len() as u64;
    let scan = entries * ticks;
    println!(
        "mob calendar: {entries} entry, {turns} turns in {ticks} ticks, {} looks, {} wakes; a scan would be {scan}",
        world.calendar().looked(),
        world.calendar().wakes()
    );
    assert!(turns < scan, "a world that scanned would look at {scan} entries to run {turns} turns");
}

/// A zombie's hunt, on its own ticks: the target goal draws at each parity turn, its twenty-tick
/// re-check refuses the look until `lastCanUseCheck` is twenty old, and the blow lands on
/// `MeleeAttackGoal`'s interval. Every number below is the world's.
#[test]
fn a_zombies_hunt_fires_on_its_own_ticks() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    // The hunt's draw is a hit (`nextInt(5) == 0`) and the wander's is a miss (`nextInt(60) == 1`):
    // the two gates an idle zombie's turn asks, in `GoalSelector`'s priority order. A look the
    // twenty-tick re-check lets through takes one draw, not two, because the melee starts there.
    let mut record: Vec<Draw> = Vec::new();
    for tick in 1..=60 {
        if !(tick <= 1 || tick % 2 == 0) {
            continue;
        }
        let look = tick >= 20 && (tick - 20) % 20 == 0;
        record.push(Draw::Int(0));
        if !look {
            record.push(Draw::Int(1));
        }
    }
    let zombie = world.spawn(&ZOMBIE, Vec3::new(0.5, 0.0, 0.5), 0, &record);
    world.pose(mob::player_body(Vec3::new(1.5, 0.0, 0.5)));

    let mut turns = 0u64;
    let mut hits = Vec::new();
    let mut looks = Vec::new();
    let mut last_check = world.mob(zombie).last_can_use_check;
    for _ in 0..60 {
        let tick = world.step_tick();
        turns += tick.mob_ticks_ran as u64;
        let at = world.game_time;
        hits.extend(world.mob_log().hits.iter().map(|_| at));
        let check = world.mob(zombie).last_can_use_check;
        if check != last_check {
            looks.push(at);
            last_check = check;
        }
    }

    // The turns are the AI's parity turns and the body's first, and nothing else was looked at.
    assert_eq!(turns, 1 + 30, "tick 1 and every even tick of sixty");
    assert_eq!(world.calendar().consulted(), 3 * 60, "three columns a tick");
    assert_eq!(world.calendar().looked(), turns, "one look per turn, and none to find out");
    assert_eq!(world.calendar().wakes(), 0);
    // The twenty-tick re-check: `lastCanUseCheck` starts at 0, so the first look a target can come
    // from is `gameTime == 20` — not tick 1, where the draw was already a hit.
    assert_eq!(looks, vec![20, 40, 60], "the look lands on the re-check's own ticks");
    // The blow: `MeleeAttackGoal.attackInterval`, on `Row::attack_interval`.
    assert_eq!(hits, vec![20, 40, 60], "the zombie hits on its interval, and only then");
    assert_eq!(world.mob(zombie).row.hit.expect("a melee row").amount, 3.0, "mob_attack on ATTACK_DAMAGE");
    // The draws: the record consumed exactly, in the order the two gates ask.
    assert_eq!(world.draws_taken(zombie), record.len(), "the record is consumed exactly");
    // One slot for the whole life of the mob, and it stood where it was put.
    assert_eq!(world.calendar().len(), 1, "the same handle, re-derived");
    assert_eq!(world.mob_handle(zombie), 0);
    assert!(world.mob(zombie).on_ground, "it stood where it was put");
}

/// The schedule changes nothing: a mob the world turns over and a mob ticked by hand from the same
/// record stand in exactly the same state, to the bit, on every field. This is what lets the ticks
/// between two turns be [`mob::Mob::idle`] — a carried tick **is** the tick.
#[test]
fn a_world_that_turns_a_mob_is_the_mob_ticked_every_tick() {
    // The cow's first AI turn starts a walk ten blocks along +x, so the walk is the whole of the
    // window and no gate below it is asked again. The ten attempts are drawn whatever the cells hold,
    // so the other nine land on the body's own cell and never beat the first.
    let mut record: Vec<Draw> = vec![Draw::Int(0), Draw::Float(0.5), Draw::Int(20), Draw::Int(7), Draw::Int(10)];
    record.extend(std::iter::repeat_n([Draw::Int(10), Draw::Int(7), Draw::Int(10)], 9).flatten());
    // The look gate is asked on every AI turn the walk runs through — the selector does not stop at
    // the first goal that starts, and `LookAtPlayerGoal`'s LOOK is not the stroll's MOVE — so a turn
    // whose walk is running spends one draw, and the walk's own start turn spends it too.
    for _ in 0..80 { record.push(Draw::Float(0.5)); }
    // Once the walk is over the gates are asked again: the wander's interval and the two look gates.
    for _ in 0..256 { record.extend([Draw::Int(1), Draw::Float(0.5), Draw::Float(0.5)]); }

    let base = ground();
    let mut hand = Mob::new(&COW, Vec3::new(0.5, 0.0, 0.5), 0);
    let mut hand_draws = mob::Draws::new(&record);
    for _ in 0..64 {
        let step = hand.tick(&base, &[], &mut hand_draws);
        if let Some([x, y, z]) = step.drawn {
            hand.route = vec![[x, y, z]];      // the caller fills the route, as the module says
        }
    }
    assert!(hand.position.x != 0.5, "the cow really walked: {}", hand.position.x);

    let mut world = SimWorld::new(&base);
    let cow = world.spawn(&COW, Vec3::new(0.5, 0.0, 0.5), 0, &record);
    for _ in 0..64 {
        world.step_tick();
        if let Some((_, [x, y, z])) = world.mob_log().drawn.first().copied() {
            world.steer(cow, vec![[x, y, z]]);
        }
    }
    same(world.mob(cow), &hand, "the world's turns against the hand's ticks");
    assert_eq!(world.draws_taken(cow), hand_draws.taken(), "and the same draws were taken");
    assert_eq!(world.calendar().wakes(), 0);
}

/// The carried ticks **are** the ticks: for every ground the friction and the speed factor
/// distinguish, and every residual velocity a resting box can hold, [`Mob::idle`] is bit-identical
/// to ticking — the same field out, on every field. That is the claim that lets the ticks between
/// two turns skip the sweep: the entry's own two cells are the whole of what the tick reads, and the
/// wanted horizontal move is below the box's last bit, so the clip's answer is known.
#[test]
fn a_carried_tick_is_the_tick() {
    let mut grounds = Vec::new();
    for name in ["stone", "ice", "soul_sand"] {
        let mut base = law::BoxWorld::default();
        base.fill([-8, -1, -8], [8, -1, 8], law::basis::cell::BlockId::of(name).default_state().model_block().clone());
        let below = base.block([0, -1, 0]);
        let pair = (below.friction.to_bits(), below.speed_factor.to_bits());
        if !grounds.contains(&pair) {
            grounds.push(pair);
        }
        // The top of the ground's own shape: a soul sand's box is short, and a body placed through
        // it is falling, not resting. The grid stands where the tick would have put it.
        let shape = base.collision_shape([0, -1, 0], law::CollisionContext::empty(0.0));
        let top = shape.coords[1].last().copied().unwrap_or(1.0) - 1.0;
        for velocity in [0.0, 1.0e-17, -3.0e-17, 5.0e-18] {
            for ticks in [1, 2, 3, 7, 32] {
                let rest = (0.0 - law::basis::body::LIVING.gravity) * law::basis::body::LIVING.drag_y as f64;
                let mut carried = Mob::new(&COW, Vec3::new(0.5, top, 0.5), 0);
                carried.on_ground = true;
                carried.velocity = Vec3::new(velocity, rest, -velocity);
                let mut ticked = carried.clone();
                let values = cow_turns(64); let mut draws = mob::Draws::new(&values);
                carried.idle(&base, ticks);
                for _ in 0..ticks {
                    ticked.tick(&base, &[], &mut draws);
                }
                same(&carried, &ticked, &format!("{name} v={velocity:?} n={ticks}"));
                assert!(!ticked.moving(), "the ground the test stands on is a rest: {name}");
            }
        }
    }
    assert_eq!(grounds.len(), 3, "three grounds the drag can tell apart: stone, ice, soul sand");
}

/// A body that is not at rest is never carried: it owes a tick every tick, so the world's next turn
/// is the next tick and the carried path is never taken.
#[test]
fn a_body_with_somewhere_to_be_owes_the_next_tick() {
    let base = ground();
    let mut m = Mob::new(&COW, Vec3::new(0.5, 0.0, 0.5), 0);
    assert!(m.moving(), "a body with ground to find has somewhere to be");
    m.on_ground = true;
    assert!(!m.moving(), "and it rests once it has found it");
    m.route = vec![[8.5, 0.0, 0.5]];
    assert!(m.moving(), "a route is somewhere to be");
    m.route.clear();
    m.velocity.x = 0.2;
    assert!(m.moving(), "a knockback is somewhere to be");
    m.velocity.x = 0.0;
    m.jumping = true;
    assert!(m.moving(), "a jump is somewhere to be");
    m.jumping = false;
    assert!(!m.moving());

    let mut world = SimWorld::new(&base);
    let values = cow_turns(64); let cow = world.spawn(&COW, Vec3::new(0.5, 0.0, 0.5), 0, &values);
    // The caller steers it: the entry moves to the next tick, and the cause says whose turn it is.
    world.steer(cow, vec![[8.5, 0.0, 0.5]]);
    let entry = world.calendar().entry(world.mob_handle(cow)).expect("a placed entry");
    assert_eq!(entry.first_tick(), 1);
    world.step_tick();
    assert_eq!(world.mob_log().causes, vec![mob::MobCause { mob: cow, cadence: Cadence::Move }]);
    assert_eq!(world.mob(cow).route, vec![[8.5, 0.0, 0.5]], "the route is the caller's and the tick kept it");
    // The aim of the entry follows the body's own state, tick by tick, with no wake-up spent.
    assert_eq!(world.calendar().wakes(), 0);
    for _ in 0..8 {
        let tick = world.step_tick();
        assert_eq!(tick.mob_ticks_ran, 1, "a walking body owes every tick");
        assert_eq!(world.mob_log().causes[0].cadence, Cadence::Move);
    }
    assert_eq!(world.calendar().consulted(), 3 * 9, "three columns a tick, whatever the mob does");
    assert_eq!(world.calendar().looked(), 9, "and one look a turn");
}

/// The draws are the input, and a record that runs out is a refusal, never a guess.
#[test]
#[should_panic(expected = "the record ends at")]
fn a_record_that_runs_out_is_a_refusal() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    // One interval draw for ten ticks: the second AI turn asks for a draw the record does not hold.
    let values = cow_turns(1); world.spawn(&COW, Vec3::new(0.5, 0.0, 0.5), 0, &values);
    for _ in 0..10 {
        world.step_tick();
    }
}

/// One edit at the cell under a mob wakes exactly that mob's entry, through the world; a stranger's
/// edit wakes nothing. The wake re-derives the same turn — `setBlock` does not move the jar's AI.
#[test]
fn one_edit_under_a_mob_wakes_exactly_its_turn() {
    let base = ground();
    let mut world = SimWorld::new(&base);
    let draws = cow_turns(64);
    let cow = world.spawn(&COW, Vec3::new(0.5, 0.0, 0.5), 0, &draws);
    let zombie = world.spawn(&ZOMBIE, Vec3::new(40.5, 0.0, 40.5), 1, &draws);
    let handle = world.mob_handle(cow);
    assert_ne!(handle, world.mob_handle(zombie));
    assert_eq!(world.calendar().wakes(), 0, "the law's own spawn is not an edit");

    // A stranger: a cell in the cow's own `16^3` section that no entry named.
    assert!(world.player_edit([6, -1, 6], law::basis::cell::BlockId::of("stone").default_state()).is_empty());
    assert_eq!(world.calendar().wakes(), 0, "a stranger's edit wakes none");

    let before = world.calendar().entry(handle).expect("a placed entry").first_tick();
    let woken = world.player_edit([0, -1, 0], law::basis::cell::BlockId::of("stone").default_state());
    assert_eq!(woken, vec![handle], "exactly the entry that named the cell under it");
    assert_eq!(world.calendar().wakes(), 1);
    let after = world.calendar().entry(handle).expect("a placed entry");
    assert_eq!(after.first_tick(), before, "the turn still runs at the same tick");
    assert!(
        after.deps().cells().any(|d| d == Dep::Cell([0, -1, 0])),
        "the woken entry is the one naming the cell under it"
    );
    assert!(
        after.deps().cells().any(|d| d == Dep::Cell([0, 0, 0])),
        "and the cell it stands in, whose speed factor a carried tick applies"
    );

    // The other mob's entry is untouched, and its own cell wakes it and only it.
    assert_eq!(world.player_edit([40, -1, 40], law::basis::cell::BlockId::of("stone").default_state()), vec![world.mob_handle(zombie)]);
    assert_eq!(world.calendar().wakes(), 2);
}

/// The cadences a kind holds, and the rows that state them: the table is the evidence, so the line a
/// seat names is checked against the table's own — an inserted row fails here, loudly, instead of
/// pointing a certificate at a stranger.
#[test]
fn the_cadences_are_the_rows_and_the_seat_names_them() {
    let cow = row_of("cow").cadences();
    assert_eq!((cow.parity, cow.wander, cow.hunt, cow.recheck, cow.jump), (2, 60, 0, 0, 10));
    let zombie = row_of("zombie").cadences();
    assert_eq!((zombie.parity, zombie.wander, zombie.hunt, zombie.recheck, zombie.jump), (2, 60, 5, 20, 10));

    let table = walk::rows!("data/mob.tsv", kinds);
    let line = |n: u16| {
        table
            .rows()
            .iter()
            .find(|row| row.line() == n as usize)
            .unwrap_or_else(|| panic!("data/mob.tsv has no line {n}"))
    };
    // The four lines the seats name, each with the tag and the number it states.
    let goal = line(mob::evidence(Cadence::Move, cow)).fields().to_vec();
    assert_eq!((goal[0], goal[1], goal[2], goal[3]), ("goal", "cow", "0", "wander"));
    let goal = line(mob::evidence(Cadence::Move, zombie)).fields().to_vec();
    assert_eq!((goal[0], goal[1], goal[2], goal[3]), ("goal", "zombie", "0", "melee"));
    let wander = line(mob::evidence(Cadence::Ai, cow)).fields().to_vec();
    assert_eq!((wander[0], wander[1]), ("wander", "reduced_interval"));
    assert_eq!(wander[2].parse::<i32>().expect("a number"), cow.wander);
    let hunt = line(mob::evidence(Cadence::Ai, zombie)).fields().to_vec();
    assert_eq!((hunt[0], hunt[1]), ("wander", "target_interval"));
    assert_eq!(hunt[2].parse::<i32>().expect("a number"), zombie.hunt);

    // The numbers are the jar's own rule and not this lane's: `Goal.reducedTickDelay` halves.
    assert_eq!(law::basis::clock::reduced(120), cow.wander, "`wander interval 120`");
    assert_eq!(law::basis::clock::reduced(mob::TARGET_INTERVAL), zombie.hunt, "`wander target_interval 5`");
    assert_eq!(ZOMBIE.attack_interval, zombie.recheck, "the same twenty, twice: the look and the blow");
    assert_eq!(mob::JUMP_HOLD, cow.jump, "`noJumpDelay`, the hold both kinds share");

    // The two goals that write the body's own state carry a bound of their own, and their seats name
    // their own rows: the leap's draw and the shot's sight guard.
    let spider = row_of("spider").cadences();
    assert_eq!((spider.leap, spider.shot), (3, 0), "`leap reduced_interval 3`");
    let llama = row_of("llama").cadences();
    assert_eq!((llama.leap, llama.shot, llama.wander), (0, 40, 60), "the shot's forty, and the wander behind it");
    let leap = line(mob::evidence(Cadence::Ai, spider)).fields().to_vec();
    assert_eq!((leap[0], leap[1]), ("leap", "reduced_interval"));
    assert_eq!(leap[2].parse::<i32>().expect("a number"), spider.leap);
    let shot = line(mob::evidence(Cadence::Ai, llama)).fields().to_vec();
    assert_eq!((shot[0], shot[1]), ("ranged", "seen"));
    assert_eq!(shot[2].parse::<i32>().expect("a number"), mob::RANGED_SEEN);
}

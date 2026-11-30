//! `mob`: a mob is a body with a fixed future, so its tick is the law's, not a second engine.
//!
//! A cow's tick and a zombie's tick are **one mechanism**: a *row* of the jar's own numbers run by
//! the basis. `body` gives the recurrence (gravity, the input vector through the sine table, the
//! drag), `sweep` the collision, and `clock` every cadence the AI owns — the parity it thinks on,
//! the wander's interval, the attack's cooldown, `noJumpDelay`. Per tick, in `Mob.serverAiStep`'s
//! order: the AI balance, the goal rows, the route's waypoint, `MoveControl`'s turn and speed, the
//! jump gate, then `LivingEntity.travelInAir`. Nothing in the tick asks what kind the body is, so a
//! third kind is a third `Row`: its numbers, its box, and the goals its `registerGoals` holds.
//!
//! The draws are **inputs**. `Draws` is what the game's `RandomSource` returned, recorded, the way
//! `body::launch` takes a shot's six draws: the interval's one draw, the wander's four, the target
//! goal's one in five. A record that runs out is a refusal, never a guess.
//!
//! What the module does not own is the **route**. `PathNavigation` searches for a path, and the
//! planner already answers that question for its own body: `Step::drawn` hands a goal's point out,
//! and `Mob::route` takes the waypoints a caller filled in for it, advancing them by
//! `PathNavigation.followThePath`'s own rule. On clear ground a route is the point itself.
//!
//! The **schedule** is the last piece and it is the world's: [`MobWorld`] holds a
//! [`Wheel`](crate::certificate::Wheel) whose entries are a mob's *turns*, and the world reads one
//! column per tick and nothing per mob. A turn is due when the body has somewhere to be (a route to
//! steer at, ground to find, an input, a velocity the box can feel), and otherwise on the AI's own
//! parity — `(tickCount + id) % 2`, the expression [`ai_turn`] states once and both the tick and the
//! schedule ask. Between its turns a mob is not asked anything: no goal selector, no sight ray, no
//! draw, no sweep. The ticks it spends there are carried by [`Mob::idle`], which is `travel`'s own
//! arithmetic with the clip's answer known, and a witness pins it bit-identical to the ticks.
//!
//! The four numbers a kind's cadences come down to ([`Cadences`]) are read where they act, and the
//! module says plainly what each is: the **parity** is a period; the wander's `reduced(interval)`
//! and the hunt's `reduced(10)` are the **bounds of the draws** a gate takes on each of its turns;
//! and the twenty-tick re-check and the ten-tick jump delay are **holds that refuse a gate inside a
//! turn**, because the gate draws before it checks. Each is named in [`Cadences`].

use crate::basis::body::Moved;
use crate::basis::sweep;
use crate::basis::{body, clock};
use crate::certificate::{
    Certificate, Class, Crossing, Dep, Deps, Edit, Evidence, Generator, Kind, Local, Seat, Table, Wheel,
};
use crate::core::Hit;
use crate::ticks::{TickPriority, MAX_TICKS_PER_TICK};
use crate::world::BlockPos;
use crate::{block_pos, math, Aabb, CollisionContext, Vec3, World};

/// `Entity.tickCount` parity: `Mob.serverAiStep` is asked when `(tickCount + id)` is even, and on
/// the body's own first tick whatever its id. One expression, because a schedule that disagreed with
/// the tick by one tick would be the schedule of a different mob.
#[inline]
pub fn ai_turn(tick_count: i32, id: i32) -> bool {
    tick_count <= 1 || tick_count.wrapping_add(id) % 2 == 0
}

/// `Mob.isWithinMeleeAttackRange`'s reach when the hand holds nothing with an `ATTACK_RANGE`
/// component: `Math.sqrt(2.0399999618530273) - 0.6000000238418579`, the mace's reach less the
/// body's.
pub fn default_attack_reach() -> f64 { 2.0399999618530273f64.sqrt() - 0.6000000238418579f64 }

/// A kind of mob, as numbers: `createAttributes`' rows, the entity's box, and the moving goals its
/// `registerGoals` holds. Nothing else about a kind exists.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// `Attributes.MOVEMENT_SPEED`. The jar's attribute is a `double`; `MoveControl` narrows the
    /// product to `f32` at `Mob.setSpeed`, so the narrowing happens there and nowhere else.
    pub speed: f64,
    /// `Attributes.FOLLOW_RANGE`: how far `TargetGoal.getFollowDistance` looks.
    pub follow: f64,
    /// `Attributes.STEP_HEIGHT`, read by `Entity.collide` through `LivingEntity.maxUpStep`.
    pub step: f32,
    /// `Attributes.JUMP_STRENGTH`, read by `LivingEntity.getJumpPower`.
    pub jump: f64,
    /// `EntityTypes.<kind>.sized(width, height)`.
    pub width: f32,
    pub height: f32,
    /// `EntityTypes.<kind>.eyeHeight()`: the sight line's end.
    pub eye: f32,
    /// `Mob.doHurtTarget`'s row: `(f32) ATTACK_DAMAGE` under its damage type's gates. `None` is a
    /// kind whose goal list has no melee.
    pub hit: Option<Hit>,
    /// `MeleeAttackGoal.getAttackInterval`, which for `Zombie.ZombieAttackGoal` is
    /// `adjustedTickDelay(20)` and `requiresUpdateEveryTick` leaves at 20.
    pub attack_interval: i32,
    /// The goals that move the body, lowest priority first: the kind's behaviour.
    pub goals: &'static [Goal],
}

/// The few recurring behaviours a mob's goals come down to, each a row of the jar's numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    /// `WaterAvoidingRandomStrollGoal` over `RandomStrollGoal`: every `interval` ticks, one draw in
    /// `clock::reduced(interval)` starts a walk to a point drawn `xz` blocks out and `y` up or down.
    /// Both kinds hold the same row.
    Wander { speed_modifier: f64, interval: i32, xz: i32, y: i32 },
    /// `MeleeAttackGoal` (a zombie's `ZombieAttackGoal`): walk at the body the target goal found and
    /// hit it on `Row::attack_interval` while it is within reach.
    Melee { speed_modifier: f64 },
}

/// `mob_attack`'s row (`data/minecraft/damage_type/mob_attack.json`): armour applies, exhaustion
/// 0.1, scaled when a living non-player caused it. The amount is the attacker's.
pub const MOB_ATTACK: Hit = Hit { amount: 0.0, fire: false, armor: true, effects: true, fall: false, exhaustion: 0.1 };

/// `AbstractCow.createAttributes` over `Animal.createAnimalAttributes` and `Mob.createMobAttributes`
/// (MAX_HEALTH 10, MOVEMENT_SPEED 0.2f, FOLLOW_RANGE 16, TEMPT_RANGE 10), `EntityTypes.COW`'s box
/// and eye, and `AbstractCow.registerGoals`' one moving goal: the wander at priority 5. Its other
/// seven goals need a player holding wheat, a calf, a partner or a hurt of its own, which a lone cow
/// on a plain does not have.
pub const COW: Row = Row {
    speed: 0.2f32 as f64,
    follow: 16.0,
    step: 0.6,
    jump: 0.42f32 as f64,
    width: 0.9,
    height: 1.4,
    eye: 1.3,
    hit: None,
    attack_interval: 0,
    goals: &[Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
};

/// `Zombie.createAttributes` over `Monster.createMonsterAttributes` and `Mob.createMobAttributes`
/// (FOLLOW_RANGE 35, MOVEMENT_SPEED 0.23f, ATTACK_DAMAGE 3, ARMOR 2), `EntityTypes.ZOMBIE`'s box and
/// eye, and `Zombie.addBehaviourGoals`' two moving goals: the attack at priority 3 and the same
/// wander row a cow holds at priority 7. The target goal that feeds the attack is
/// `NearestAttackableTargetGoal(Player, mustSee = true)` at priority 2, one draw in five.
pub const ZOMBIE: Row = Row {
    speed: 0.23f32 as f64,
    follow: 35.0,
    step: 0.6,
    jump: 0.42f32 as f64,
    width: 0.6,
    height: 1.95,
    eye: 1.74,
    hit: Some(Hit { amount: 3.0, ..MOB_ATTACK }),
    attack_interval: 20,
    goals: &[Goal::Melee { speed_modifier: 1.0 }, Goal::Wander { speed_modifier: 1.0, interval: 120, xz: 10, y: 7 }],
};

/// The kinds this module lands, with the jar's name for each. A row is the whole cost of a kind.
pub const KINDS: [(&str, &Row); 2] = [("minecraft:cow", &COW), ("minecraft:zombie", &ZOMBIE)];

/// A body a mob can perceive. `Mob.isWithinMeleeAttackRange` reads the target's box; the sight line
/// runs eye to eye.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body { pub position: Vec3, pub width: f32, pub height: f32, pub eye: f32 }

impl Body {
    /// `Entity.makeBoundingBox`: the position is the box's bottom centre.
    pub fn box_of(self) -> Aabb { Aabb::from_bottom(self.position, self.width, self.height) }
    fn eye(self) -> Vec3 { self.position.plus(Vec3::new(0.0, self.eye as f64, 0.0)) }
}

/// `Player`'s box and eye height, for a body at a position.
pub fn player_body(position: Vec3) -> Body { Body { position, width: 0.6, height: 1.8, eye: 1.62 } }

/// One tick's report: what the AI decided and what it landed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    /// The goal that ran, as an index into `Row::goals`.
    pub goal: Option<usize>,
    /// The point the goal drew this tick: the answer a route search would take from here.
    pub drawn: Option<[f64; 3]>,
    /// The body this tick hit (its index in the tick's slice) and the damage row it lands.
    pub hit: Option<(usize, Hit)>,
    /// `Entity.jumping` on the tick the jump gate fired.
    pub jumped: bool,
}

/// A mob's state: the body (`Entity`'s position, velocity and turn), the AI's counters, the route.
#[derive(Clone, Debug)]
pub struct Mob {
    pub row: &'static Row,
    /// `Entity.position`: the box's bottom centre.
    pub position: Vec3,
    pub velocity: Vec3,
    pub y_rot: f32,
    pub on_ground: bool,
    pub horizontal_collision: bool,
    /// `LivingEntity.speed`, written by `MoveControl`.
    pub speed: f32,
    /// `LivingEntity.zza`, `xxa`.
    pub forward: f32,
    pub sideways: f32,
    /// `Entity.jumping`: what `JumpControl.tick` wrote from the move control's request.
    pub jumping: bool,
    /// `LivingEntity.noJumpDelay`.
    pub no_jump_delay: i32,
    /// `Entity.tickCount`, which `ServerLevel` raises once per tick before the body ticks.
    pub tick_count: i32,
    /// `Level.getGameTime`: the world's clock, which a goal's `lastCanUseCheck` is measured against.
    pub game_time: i32,
    /// `Entity.getId()`. The AI's parity is `(tickCount + id) % 2`, so the id is body state.
    pub id: i32,
    /// `LivingEntity.noActionTime`, raised every tick.
    pub no_action_time: i32,
    /// The waypoints `PathNavigation` holds, in order: the caller's route.
    pub route: Vec<[f64; 3]>,
    /// The running goal, as an index into `Row::goals`.
    pub running: Option<usize>,
    /// The point the running goal wants walked to.
    pub wanted: Option<Vec3>,
    /// The body the melee chases, as an index into the tick's slice.
    pub target: Option<usize>,
    /// `MeleeAttackGoal.ticksUntilNextAttack`.
    pub ticks_until_next_attack: i32,
    /// `MeleeAttackGoal.lastCanUseCheck`: the goal may only look for a path once in twenty ticks.
    pub last_can_use_check: i32,
    /// `PathNavigation.speedModifier`, set by whichever goal started the walk.
    pub speed_modifier: f64,
}

impl Mob {
    pub fn new(row: &'static Row, position: Vec3, id: i32) -> Self {
        Self {
            row, position, velocity: Vec3::default(), y_rot: 0.0, on_ground: false, horizontal_collision: false,
            speed: 0.0, forward: 0.0, sideways: 0.0, jumping: false, no_jump_delay: 0, tick_count: 0, game_time: 0, id,
            no_action_time: 0, route: Vec::new(), running: None, wanted: None, target: None,
            ticks_until_next_attack: 0, last_can_use_check: 0, speed_modifier: 0.0,
        }
    }

    /// `Entity.makeBoundingBox`.
    pub fn box_of(&self) -> Aabb { Aabb::from_bottom(self.position, self.row.width, self.row.height) }

    pub fn body(&self) -> Body { Body { position: self.position, width: self.row.width, height: self.row.height, eye: self.row.eye } }

    /// The body has somewhere to be: a route `MoveControl` is steering at, an input that asks for
    /// motion, ground it has not found, or a horizontal velocity the box's own last bit can still
    /// feel. A body with none of those is the recurrence's rest — a tick writes the same box back —
    /// and the only turn it owes is the AI's parity turn.
    ///
    /// The vertical velocity is deliberately not read: on the ground the sweep clips it to nothing,
    /// which is why the resting vertical term is the gravity fixed point and not zero.
    pub fn moving(&self) -> bool {
        !self.route.is_empty()
            || !self.on_ground
            || self.jumping
            || self.forward != 0.0
            || self.sideways != 0.0
            || self.position.x + self.velocity.x != self.position.x
            || self.position.z + self.velocity.z != self.position.z
    }

    /// The ticks between two of a mob's turns, for a body at rest on the ground: the counts, and the
    /// body's own recurrence with its sweep's answer already known.
    ///
    /// This is [`travel`] specialised, not a second tick, and the claim that lets it skip the sweep
    /// is the entry's own: [`moving`] says the wanted horizontal move is below the box's last bit,
    /// so the clip returns it unchanged and the position is not touched; and the two cells the tick
    /// reads — the ground's friction and its speed factor — are the entry's dependencies
    /// ([`deps`]), so nothing can change them between two turns. What is left is
    /// `getBlockSpeedFactor`'s multiply and `after_move`'s drag, in the jar's order, and the vertical
    /// term `restitute` zeroes and gravity then re-makes.
    ///
    /// The witness that pins it is the grid: for stone, ice and soul sand, over a range of residual
    /// velocities and tick counts, this is bit-identical to the ticks themselves. What a turned-over
    /// mob does **not** cost the world between its turns is the AI: no goal selector, no sight ray,
    /// no draw.
    pub fn idle(&mut self, world: &impl World, ticks: i32) {
        debug_assert!(self.route.is_empty() && self.on_ground && !self.jumping, "idle is for a body at rest");
        let below = block_pos(Vec3::new(self.position.x, self.position.y - 0.500001, self.position.z));
        let f = math::modified_friction(world.block(below).friction, 1.0);
        let here = world.block(block_pos(self.position));
        let sf = if here.speed_factor as f64 == 1.0 { world.block(below).speed_factor } else { here.speed_factor };
        self.jumping = false;                                        // MoveControl with no waypoint
        self.forward = 0.0;
        self.no_jump_delay = 0;                                      // the jump gate, no request
        self.horizontal_collision = false;                           // the sweep's answer, unchanged
        self.on_ground = true;
        for _ in 0..ticks {
            self.tick_count += 1;                                    // ServerLevel.tickNonPassenger
            self.game_time += 1;                                     // Level.tick
            self.no_action_time += 1;                                // Mob.serverAiStep
            // `handleRelativeFrictionAndCalculateMovement` with the move's answer known: the input
            // is the zero vector `getInputVector` returns for no input, the clip changes nothing
            // (`restituteMovementAfterCollisions` zeroes the vertical term it clipped, and neither
            // horizontal axis is a hit), the block's speed factor, then the drag.
            self.velocity = self.velocity.plus(Vec3::default());
            self.velocity.y = 0.0;
            if sf != 1.0 {
                self.velocity = self.velocity.multiply(Vec3::new(sf as f64, 1.0, sf as f64));
            }
            self.velocity = body::LIVING.after_move(self.velocity, f, |v| v.y -= 0.08);
        }
    }

    /// One tick, in `Mob.serverAiStep`'s order.
    pub fn tick(&mut self, world: &impl World, foes: &[Body], draws: &mut Draws) -> Step {
        self.tick_count += 1;                                        // ServerLevel.tickNonPassenger
        self.game_time += 1;                                         // Level.tick
        self.no_action_time += 1;                                    // Mob.serverAiStep
        let ai = ai_turn(self.tick_count, self.id);
        let mut out = Step::default();
        if ai {
            // GoalSelector.tick: stop a running goal that cannot continue, then start the first goal
            // of the row that can. The first to start holds its flags, so the rest wait.
            if self.running.is_some_and(|i| !continues(self, i, foes)) { stop(self); }
            if self.running.is_none() {
                for (i, goal) in self.row.goals.iter().enumerate() {
                    if can_use(world, self, *goal, foes, draws, &mut out) { start(self, i, *goal, foes); break; }
                }
            }
        }
        out.goal = self.running;
        // GoalSelector.tickRunningGoals: off the AI's tick only a goal that requires an update every
        // tick runs, and `MeleeAttackGoal.requiresUpdateEveryTick` is true. The wander has no tick.
        if let Some(Goal::Melee { .. }) = self.running.and_then(|i| self.row.goals.get(i)) { melee(world, self, foes, &mut out); }
        // PathNavigation.tick: drop the waypoints the body stands on, then steer at the next.
        advance(self);
        let steer = match self.route.first().copied() {
            Some([x, y, z]) => Steer::To { at: Vec3::new(x, y, z), speed_modifier: self.speed_modifier },
            None => Steer::Wait,
        };
        move_control(world, self, steer);                            // MoveControl.tick, JumpControl.tick
        out.jumped = jump_gate(world, self);                         // LivingEntity.aiStep: the jump
        travel(world, self);                                        // LivingEntity.aiStep: travelInAir
        out
    }
}

/// Where the move control is being sent this tick: `MoveControl`'s operations less `STRAFE`, which
/// no landed goal asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Steer {
    /// `MoveControl.Operation.WAIT`.
    Wait,
    /// `MoveControl.setWantedPosition`: a waypoint and the goal's speed modifier.
    To { at: Vec3, speed_modifier: f64 },
}

// ---------------------------------------------------------------------------------------------
// The draws.

/// One recorded draw: what the game's `RandomSource` gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Draw { Int(i32), Float(f32) }

/// The draws, in the order the AI takes them, taken once each. The record is the input: a run that
/// needs a draw the record does not have is a refusal, never a guess.
#[derive(Clone, Copy, Debug, Default)]
pub struct Draws<'a> { values: &'a [Draw], at: usize }

impl<'a> Draws<'a> {
    pub const fn new(values: &'a [Draw]) -> Self { Self { values, at: 0 } }
    pub const fn taken(&self) -> usize { self.at }

    #[inline]
    fn next(&mut self, want: &str) -> Draw {
        let Some(&draw) = self.values.get(self.at) else {
            panic!("mob: the AI asked for draw {} ({want}) and the record ends at {}", self.at, self.values.len())
        };
        self.at += 1;
        draw
    }

    /// `RandomSource.nextInt(bound)`: a recorded value in `0..bound`.
    pub fn next_int(&mut self, bound: i32) -> i32 {
        match self.next("nextInt") {
            Draw::Int(v) if v >= 0 && v < bound => v,
            other => panic!("mob: nextInt({bound}) recorded {other:?}, which is not a draw in range"),
        }
    }

    /// `RandomSource.nextFloat`.
    pub fn next_float(&mut self) -> f32 {
        match self.next("nextFloat") {
            Draw::Float(v) if (0.0..1.0).contains(&v) => v,
            other => panic!("mob: nextFloat recorded {other:?}, which is not a draw in [0, 1)"),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The goals: `RandomStrollGoal` and `MeleeAttackGoal`, as the jar runs them.

/// `WaterAvoidingRandomStrollGoal.getPosition` through `LandRandomPos.getPos(mob, xz, y)`: one
/// `nextFloat` (the `>= 0.001f` that skips the water detour), then `RandomPos.generateRandomPos`'s
/// ten attempts, each a `generateRandomDirection` draw (three `nextInt`s, `2*xz+1` and `2*y+1`
/// wide) walked `xz` blocks out from the body, lifted out of solid ground and refused where it is
/// water. The score is `PathfinderMob.getWalkTargetValue`, which neither kind overrides, so it is
/// `0.0` everywhere and the **first** candidate wins.
pub fn wander_target(world: &impl World, at: Vec3, xz: i32, y: i32, draws: &mut Draws) -> Option<Vec3> {
    // The one draw in a thousand that takes `RandomStrollGoal.getPosition` instead: `LandRandomPos`
    // only seeks dry ground, so the fallback skips the lift and the water test.
    let land = draws.next_float() >= 0.001f32;
    for _ in 0..10 {
        let (dx, dy, dz) = (draws.next_int(2 * xz + 1) - xz, draws.next_int(2 * y + 1) - y, draws.next_int(2 * xz + 1) - xz);
        let mut cell = [math::floor(at.x) + dx, math::floor(at.y) + dy, math::floor(at.z) + dz];
        if land {
            // RandomPos.moveUpOutOfSolid: the first cell above the column that is not solid.
            while solid(world, cell) { cell[1] += 1; }
            // GoalUtils.isWater: a liquid cell is not ground to walk to.
            let block = world.block(cell);
            if block.fluid.kind == crate::FluidKind::Water || block.water_block { continue; }
        }
        return Some(Vec3::new(cell[0] as f64 + 0.5, cell[1] as f64, cell[2] as f64 + 0.5));  // Vec3.atBottomCenterOf
    }
    None
}

/// A cell a body cannot be inside: `BlockState.isSolid`'s `legacySolid`, read as the collision shape
/// the law carries (a cell with no collision shape is never solid).
fn solid(world: &impl World, cell: BlockPos) -> bool {
    !world.block(cell).air && !world.collision_shape(cell, CollisionContext::empty(cell[1] as f64)).is_empty()
}

fn can_use(world: &impl World, m: &mut Mob, goal: Goal, foes: &[Body], draws: &mut Draws, out: &mut Step) -> bool {
    match goal {
        // RandomStrollGoal.canUse: no action for a hundred ticks, one draw in `reduced(interval)`, a
        // drawn point.
        Goal::Wander { interval, xz, y, .. } => {
            if m.no_action_time >= 100 || draws.next_int(clock::reduced(interval)) != 0 { return false; }
            let Some(point) = wander_target(world, m.position, xz, y, draws) else { return false };
            m.wanted = Some(point);
            out.drawn = Some([point.x, point.y, point.z]);
            true
        }
        // NearestAttackableTargetGoal.canUse (one draw in `reduced(10)`) into MeleeAttackGoal.canUse:
        // twenty ticks between looks, a live target, and a way to it — a path, or the reach.
        Goal::Melee { .. } => {
            if draws.next_int(clock::reduced(10)) != 0 { return false; }
            if m.game_time.wrapping_sub(m.last_can_use_check) < 20 { return false; }
            m.last_can_use_check = m.game_time;
            let Some(i) = nearest(world, m, foes) else { return false };
            m.target = Some(i);
            !m.route.is_empty() || in_reach(m, foes[i])
        }
    }
}

fn start(m: &mut Mob, index: usize, goal: Goal, foes: &[Body]) {
    m.running = Some(index);
    match goal {
        // RandomStrollGoal.start: navigation.moveTo(x, y, z, speedModifier) replaces the path.
        Goal::Wander { speed_modifier, .. } => {
            m.speed_modifier = speed_modifier;
            m.route.clear();            // the caller fills the route from `Step::drawn`
        }
        // MeleeAttackGoal.start: navigation.moveTo(path, speedModifier) — the path `canUse` found
        // stays, so the route the caller supplied is the one walked.
        Goal::Melee { speed_modifier } => {
            m.speed_modifier = speed_modifier;
            m.ticks_until_next_attack = 0;
            if let Some(i) = m.target { m.wanted = foes.get(i).map(|f| f.position); }
        }
    }
}

/// A goal that stops. `RandomStrollGoal.stop` and `MeleeAttackGoal.stop` both stop the navigation;
/// the melee also reaches nothing any more.
fn stop(m: &mut Mob) {
    m.running = None;
    m.route.clear();
    m.wanted = None;
    m.forward = 0.0;
    m.speed = 0.0;
}

fn continues(m: &Mob, index: usize, foes: &[Body]) -> bool {
    match m.row.goals.get(index) {
        // RandomStrollGoal.canContinueToUse: `!navigation.isDone()`.
        Some(Goal::Wander { .. }) => !m.route.is_empty(),
        // MeleeAttackGoal.canContinueToUse with `followingTargetEvenIfNotSeen` false: a live target
        // and a path still being walked.
        Some(Goal::Melee { .. }) => m.target.is_some_and(|i| i < foes.len()) && !m.route.is_empty(),
        None => false,
    }
}

/// `NearestAttackableTargetGoal.findTarget` under `TargetGoal.getFollowDistance`: the nearest body
/// within `FOLLOW_RANGE` whose sight line is clear (`mustSee`).
pub fn nearest(world: &impl World, m: &Mob, foes: &[Body]) -> Option<usize> {
    let reach = m.row.follow * m.row.follow;
    let eye = m.body();
    foes.iter().enumerate()
        .filter(|(_, f)| f.position.minus(m.position).length_sqr() <= reach && sees(world, eye, **f))
        .min_by(|(_, a), (_, b)| a.position.minus(m.position).length_sqr().total_cmp(&b.position.minus(m.position).length_sqr()))
        .map(|(i, _)| i)
}

/// `MeleeAttackGoal.tick`: the cooldown falls by one, and the blow lands when it is time, the body is
/// within reach and the sight line is clear.
fn melee(world: &impl World, m: &mut Mob, foes: &[Body], out: &mut Step) {
    m.ticks_until_next_attack = (m.ticks_until_next_attack - 1).max(0);   // MeleeAttackGoal.tick
    let Some(i) = m.target.filter(|i| *i < foes.len()) else { return };
    let target = foes[i];
    if m.ticks_until_next_attack > 0 || !in_reach(m, target) || !sees(world, m.body(), target) { return; }
    m.ticks_until_next_attack = m.row.attack_interval;                     // resetAttackCooldown
    if let Some(hit) = m.row.hit { out.hit = Some((i, hit)); }
}

/// `Mob.isWithinMeleeAttackRange`: the body's box inflated by the reach on the two horizontal axes
/// meets the target's hitbox.
fn in_reach(m: &Mob, target: Body) -> bool {
    let (b, r) = (m.box_of(), default_attack_reach());
    Aabb::new(b.min.x - r, b.min.y, b.min.z - r, b.max.x + r, b.max.y, b.max.z + r).intersects(target.box_of())
}

/// `Sensing.hasLineOfSight`: `Level.clip` from eye to eye against the collision shapes
/// (`ClipContext.Block.COLLIDER`, `ClipContext.Fluid.NONE`) misses.
pub fn sees(world: &impl World, from: Body, to: Body) -> bool { !blocked(world, from.eye(), to.eye()) }

fn blocked(world: &impl World, from: Vec3, to: Vec3) -> bool {
    let context = CollisionContext::empty(from.y);
    crate::basis::ray::cells(from, to, |p| {
        let shape = world.collision_shape(p, context).view();
        if shape.is_empty() { return false; }
        let at = Vec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
        let n = [shape.coords[0].len().saturating_sub(1), shape.coords[1].len().saturating_sub(1), shape.coords[2].len().saturating_sub(1)];
        let [nx, ny, nz] = n;
        for x in 0..nx { for y in 0..ny { for z in 0..nz {
            if !shape.is_full([x, y, z]) { continue; }
            let bounds = Aabb::new(
                at.x + shape.coord(0, x), at.y + shape.coord(1, y), at.z + shape.coord(2, z),
                at.x + shape.coord(0, x + 1), at.y + shape.coord(1, y + 1), at.z + shape.coord(2, z + 1));
            if bounds.contains(from) || bounds.clip(from, to).is_some() { return true; }
        } } }
        false
    })
}

// ---------------------------------------------------------------------------------------------
// The body: `PathNavigation`, `MoveControl`, the jump gate, `travelInAir`.

/// `PathNavigation.followThePath`: a waypoint is reached when the horizontal distance is under
/// `bbWidth > 0.75 ? bbWidth/2 : 0.75 - bbWidth/2` and the vertical under
/// `getMaxVerticalDistanceToWaypoint`, which is 1.
fn advance(m: &mut Mob) {
    let max = if m.row.width > 0.75 { m.row.width / 2.0 } else { 0.75 - m.row.width / 2.0 } as f64;
    while let Some([x, y, z]) = m.route.first().copied() {
        let (dx, dz) = ((m.position.x - (x + 0.5)).abs(), (m.position.z - (z + 0.5)).abs());
        if dx < max && dz < max && (m.position.y - y).abs() < 1.0 { m.route.remove(0); } else { break }
    }
}

/// `MoveControl.tick` then `JumpControl.tick`: turn up to 90° a tick toward the waypoint, take the
/// goal's speed, and read the jump rule — lift when the waypoint is more than a step up and close, or
/// when the body stands inside a cell's collision shape that is not a fence.
fn move_control(world: &impl World, m: &mut Mob, steer: Steer) {
    m.jumping = false;
    let Steer::To { at, speed_modifier } = steer else { m.forward = 0.0; return };
    let (dx, dz, dy) = (at.x - m.position.x, at.z - m.position.z, at.y - m.position.y);
    if dx * dx + dy * dy + dz * dz < 2.500000277905201e-7 { m.forward = 0.0; return; }
    let facing = (math::atan2(dz, dx) * 57.2957763671875) as f32 - 90.0;
    m.y_rot = rotlerp(m.y_rot, facing, 90.0);
    m.speed = (speed_modifier * m.row.speed) as f32;
    m.forward = m.speed;                     // Mob.setSpeed writes zza with the speed
    let pos = block_pos(m.position);
    let block = world.block(pos);
    let shape = world.collision_shape(pos, CollisionContext::empty(m.position.y));
    let top = shape.coords[1].last().copied().unwrap_or(0.0);
    m.jumping = if dy > m.row.step as f64 { dx * dx + dz * dz < (1.0f32.max(m.row.width) as f64).powi(2) }
        else if shape.is_empty() { false }
        else if m.position.y >= top + pos[1] as f64 { false }
        else { !block.fence };
}

/// `Mth.rotlerp`: turn `from` toward `to` by at most `limit` degrees, wrapped into `[0, 360)`.
fn rotlerp(from: f32, to: f32, limit: f32) -> f32 {
    let mut d = math::wrap_degrees(to - from);
    if d > limit { d = limit; }
    if d < -limit { d = -limit; }
    let mut out = from + d;
    if out < 0.0 { out += 360.0; }
    else if out > 360.0 { out -= 360.0; }
    out
}

/// `LivingEntity.aiStep`'s jump gate: with a request in hand and the body on the ground,
/// `jumpFromGround` fires unless `noJumpDelay` holds it; no request clears the delay. The water
/// branch above it (`jumpInLiquid`) is not landed: no goal in a row asks for it yet.
fn jump_gate(world: &impl World, m: &mut Mob) -> bool {
    if !m.jumping { m.no_jump_delay = 0; return false; }
    if !m.on_ground || m.no_jump_delay != 0 { return false; }
    let below = block_pos(Vec3::new(m.position.x, m.position.y - 0.500001, m.position.z));
    // getBlockJumpFactor: the cell at the feet, or the one under it when that one is neutral.
    let here = world.block(block_pos(m.position)).jump_factor;
    let factor = if here == 1.0 { world.block(below).jump_factor } else { here };
    let power = m.row.jump as f32 * factor;                          // getJumpPower x getBlockJumpFactor
    if power <= 1.0e-5 { return false; }
    m.velocity.y = (power as f64).max(m.velocity.y);                  // jumpFromGround
    m.no_jump_delay = 10;
    true
}

/// `LivingEntity.travelInAir` through `handleRelativeFrictionAndCalculateMovement`: the acceleration
/// of the medium, the input vector, the sweep, the block's speed factor, the drag.
fn travel(world: &impl World, m: &mut Mob) {
    let below = block_pos(Vec3::new(m.position.x, m.position.y - 0.500001, m.position.z));
    let f = if m.on_ground { math::modified_friction(world.block(below).friction, 1.0) } else { 1.0 };
    // getFrictionInfluencedSpeed, in f32 as the jar computes it.
    let speed = if !m.on_ground { 0.02f32 } else if f as f64 > 0.6 { m.speed * (0.21600002f32 / (f * f * f)) } else { m.speed };
    m.velocity = m.velocity.plus(body::input_vector(Vec3::new(m.sideways as f64, 0.0, m.forward as f64), speed, m.y_rot));
    let wanted = m.velocity;
    let bounds = m.box_of();
    let moved = Moved::new(wanted, sweep::collide(world, bounds, CollisionContext::empty(bounds.min.y), wanted, || m.on_ground, m.row.step));
    if moved.applies() { m.position = m.position.plus(moved.moved); }
    // Entity.move's restituteMovementAfterCollisions: neither kind carries `Attributes.BOUNCINESS`,
    // so a hit axis stops here (a row with bounciness, or a slime, is a scar this does not take yet).
    moved.restitute(&mut m.velocity, 0.0, 0.0, || (0.0, 1.0));
    m.horizontal_collision = moved.horizontal();
    m.on_ground = moved.below();
    // getBlockSpeedFactor: the cell at the feet, or the one under them when that one is neutral.
    let here = world.block(block_pos(m.position));
    let factor = if here.speed_factor as f64 == 1.0 { world.block(below).speed_factor } else { here.speed_factor };
    if factor != 1.0 { m.velocity = m.velocity.multiply(Vec3::new(factor as f64, 1.0, factor as f64)); }
    m.velocity = body::LIVING.after_move(m.velocity, f, |v| v.y -= 0.08);   // Attributes.GRAVITY
}

// ============================================================================
// The cadences: a mob's turns on the world's calendar
// ============================================================================

/// `NearestAttackableTargetGoal.init`'s random interval, before `Goal.reducedTickDelay` halves it.
pub const TARGET_INTERVAL: i32 = 10;
/// `MeleeAttackGoal.lastCanUseCheck`: twenty ticks between the looks that found a target.
pub const RECHECK: i32 = 20;
/// `LivingEntity.noJumpDelay`'s first value after `jumpFromGround`.
pub const JUMP_HOLD: i32 = 10;
/// `Mob.serverAiStep`'s rate: the AI is asked on every second tick ([`ai_turn`]).
pub const PARITY: i32 = 2;

/// The cadences a kind's AI owns, as the jar's numbers — one [`Row`] buys all five, and no kind has
/// a cadence of its own.
///
/// One of them is a **period**, two are the **bounds of a draw** and two are **holds**, and the
/// difference is the whole of what a schedule can honestly say:
///
/// - the parity is a period: the AI's turn comes round every [`PARITY`] ticks, whatever the mob is
///   doing;
/// - [`Cadences::wander`] and [`Cadences::hunt`] are bounds, not periods.
///   `RandomStrollGoal.canUse` draws `nextInt(reduced(interval))` on *every* AI turn and starts a
///   walk on a zero, so the wait is geometric with mean `interval` ticks — a wheel entry with
///   `interval` as its period would be that mean, and the law holds no expected values;
/// - [`Cadences::recheck`] and [`Cadences::jump`] are holds that refuse a gate inside a turn: the
///   hunt draws before it checks `lastCanUseCheck`, so its twenty ticks refuse a look rather than
///   defer a turn, and the jump gate is read by the body's own tick, which happens anyway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cadences {
    pub parity: i32,
    pub wander: i32,
    pub hunt: i32,
    pub recheck: i32,
    pub jump: i32,
}

impl Row {
    /// The cadences this kind's goals own, read off the row's goal list: a row with no melee goal
    /// has no hunt and no re-check, and a row with no wander goal draws nothing against an interval.
    pub fn cadences(&self) -> Cadences {
        let mut out = Cadences { parity: PARITY, wander: 0, hunt: 0, recheck: 0, jump: JUMP_HOLD };
        for goal in self.goals {
            match *goal {
                Goal::Wander { interval, .. } => out.wander = clock::reduced(interval),
                Goal::Melee { .. } => {
                    out.hunt = clock::reduced(TARGET_INTERVAL);
                    out.recheck = RECHECK;
                }
            }
        }
        out
    }
}

/// Which cadence makes a mob's next turn due. Two, and neither is a goal's: the goal's numbers are
/// what the turn reads, and the turn is the body's or the AI's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cadence {
    /// The body has somewhere to be — a route to steer at, or ground to find — so it owes a tick
    /// every tick: `MoveControl` steers at the waypoint, the sweep moves the box.
    Move,
    /// The body is at rest: its only turn is the AI's parity, where the goal selector asks its
    /// gates and draws against their rows.
    Ai,
}

impl Kind for Cadence {
    /// The cadence as the key's last slot. Written out, not read off a discriminant: an entry whose
    /// cadence moves must be a compile error here, not a silently re-ordered key.
    #[inline]
    fn kind(&self) -> i64 {
        match self {
            Cadence::Move => 0,
            Cadence::Ai => 1,
        }
    }
}

/// What a turn carries into the world: which mob, and which cadence made it due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MobCause {
    /// The mob's slot in the world.
    pub mob: u32,
    pub cadence: Cadence,
}

impl Kind for MobCause {
    #[inline]
    fn kind(&self) -> i64 {
        self.cadence.kind()
    }
}

/// What re-derives a mob's entry: its own two clocks, the body's rest, its kind's cadences, and the
/// one cell an edit can move — the ground under its feet.
#[derive(Clone, Copy, Debug)]
pub struct Facts {
    /// The mob's slot: the cause's own name for it, and the key's tie slot.
    pub mob: u32,
    /// `Entity.tickCount` and `Entity.getId()`: the parity's two numbers.
    pub tick_count: i32,
    pub id: i32,
    /// [`Mob::moving`]: the body has somewhere to be, so it owes a tick every tick.
    pub moving: bool,
    pub cadences: Cadences,
    /// The cell the body stands on, which is what a player's edit can change under it.
    pub feet: BlockPos,
    /// The cell the body stands in: `getBlockSpeedFactor` reads its `speed_factor` before the
    /// ground's, so an edit there changes the drag a carried tick applies.
    pub here: BlockPos,
    /// The tick the claim starts at: the world's own clock.
    pub from: u64,
    pub horizon: u64,
}

/// The rows of `tests/data/mob.tsv` that judge a cadence, as the table counts its lines
/// ([`walk::Row::line`](file:///tests/support/walk.rs), one-based with the comments included). The
/// witness that walks the table asserts the tag at each line, so an inserted row fails loudly
/// instead of pointing a seat at a stranger.
const GOAL_WANDER: u16 = 16;   // `goal cow 0 wander 3ff0000000000000 120 10 7`
const GOAL_MELEE: u16 = 17;    // `goal zombie 0 melee 3ff0000000000000 - - -`
const WANDER_BOUND: u16 = 28;  // `wander reduced_interval 60`
const HUNT_BOUND: u16 = 34;    // `wander target_interval 5`

/// The row that judges one turn: a body on its way is judged by the goal row that gives it
/// somewhere to be, and an AI turn by the bound of the gate it will draw against.
pub fn evidence(cadence: Cadence, cadences: Cadences) -> u16 {
    match (cadence, cadences.hunt > 0) {
        (Cadence::Move, false) => GOAL_WANDER,
        (Cadence::Move, true) => GOAL_MELEE,
        (Cadence::Ai, false) => WANDER_BOUND,
        (Cadence::Ai, true) => HUNT_BOUND,
    }
}

/// The next tick this mob owes the world a turn, and the cadence that names it.
///
/// A body with somewhere to be owes the next tick. A body at rest owes the next AI turn, which is
/// [`ai_turn`] itself — the expression the tick asks — so the schedule and the tick cannot disagree
/// about which mob runs when. Two ticks are enough to find it: the parity's period is two, so one of
/// `tick_count + 1` and `tick_count + 2` is even, and the first-tick clause can only make it earlier.
pub fn next_turn(f: &Facts) -> (u64, Cadence) {
    if f.moving {
        return (f.from + 1, Cadence::Move);
    }
    let k = if ai_turn(f.tick_count + 1, f.id) { 1 } else { 2 };
    debug_assert!(ai_turn(f.tick_count + k, f.id), "the parity lands inside one period");
    (f.from + k as u64, Cadence::Ai)
}

/// The seat a mob's turn sits in: the mob column, the mob's slot for the tie, this generator as
/// owner, and the row of the kind's table that judged the cadence.
pub fn seat(f: &Facts, cadence: Cadence) -> Seat {
    Seat {
        class: Class::Mob,
        priority: TickPriority::Normal,
        id: f.mob as i64,
        owner: Generator::Mob,
        evidence: Evidence { table: Table::Mob, row: evidence(cadence, f.cadences) },
        local: Local::ROOT,
    }
}

/// What the claim read: the two cells the body's tick reads — the ground under it for the friction,
/// and its own cell for the speed factor. A player's edit there is the only outside act that can
/// change what the body owes: a hole under it and the next tick is the body's, not the AI's; soul
/// sand under it and a carried tick's drag is a different number.
pub fn deps(f: &Facts) -> Deps {
    Deps::of(&[Dep::Cell(f.feet), Dep::Cell(f.here)])
}

/// One mob's turn as an entry: a crossing of one, re-derived under the same handle after every turn
/// (`Wheel::renew`), so a mob costs one slot for its whole life and its next turn is never a second
/// slot. A period would be wrong here for a body on its way — its turns end when its route does —
/// and for an idle body the gait's phase would have to be read per tick, which is the poll this
/// replaces.
pub fn turn(f: &Facts) -> Certificate<MobCause, Facts> {
    let (at, cadence) = next_turn(f);
    Certificate::new(
        seat(f, cadence),
        Box::new([Crossing { at, cause: MobCause { mob: f.mob, cadence } }]),
        deps(f),
        f.horizon.max(at),
        turn,
    )
}

/// What one world tick did. Every number is the world's own, so a claim about a mob's cost is made
/// by running [`MobWorld::step_tick`] and reading this — never by a test looping over entries.
#[derive(Clone, Debug, Default)]
pub struct MobTick {
    pub game_time: i64,
    /// The turns the wheel handed over.
    pub turns: usize,
    pub causes: Vec<MobCause>,
    /// `(mob, body, row)` for every blow landed.
    pub hits: Vec<(usize, usize, Hit)>,
    /// `(mob, point)` for every point a goal drew: what a route search would take from here.
    pub drawn: Vec<(usize, [f64; 3])>,
    /// `(mob, draws taken)` on the turn: the cadence's own price.
    pub drew: Vec<(usize, usize)>,
    /// The mobs whose jump gate fired.
    pub jumped: Vec<usize>,
}

/// The world's mobs, on the world's own calendar.
///
/// The world reads **one column per tick** (`Wheel::consulted`) and the wheel hands over exactly the
/// turns that came due (`Wheel::looked`); between them no mob is asked anything — not its parity,
/// not its gate, not its sight line, not its draw. A mob's turn is re-derived under its own handle
/// after it runs, so a mob that turns a thousand times costs one slot, and an edit at the cell under
/// it wakes that one entry.
///
/// The world's base is read-only: it is the caller's world, and an edit's write is the caller's.
/// [`MobWorld::edit`] is what the law owes an edit — the wake and the re-derivation it buys.
pub struct MobWorld<'a, W: World> {
    base: &'a W,
    mobs: Vec<Mob>,
    draws: Vec<Draws<'a>>,
    /// The bodies a mob can perceive: `Sensing`'s entries, in the caller's order.
    posed: Vec<Body>,
    calendar: Wheel<MobCause, Facts>,
    handles: Vec<u32>,
    /// The tick each mob last ran a turn under; the gap is the ticks it was carried over.
    last: Vec<u64>,
    scratch: Vec<Crossing<MobCause>>,
    game_time: i64,
}

impl<'a, W: World> MobWorld<'a, W> {
    pub fn new(base: &'a W) -> Self {
        Self {
            base,
            mobs: Vec::new(),
            draws: Vec::new(),
            posed: Vec::new(),
            calendar: Wheel::new(),
            handles: Vec::new(),
            last: Vec::new(),
            scratch: Vec::new(),
            game_time: 0,
        }
    }

    /// A mob in the world, with the draws it will take, in the order the AI takes them. A record
    /// that runs out is a refusal, never a guess: the world holds the record, not a source.
    pub fn spawn(&mut self, row: &'static Row, position: Vec3, id: i32, draws: &'a [Draw]) -> u32 {
        let slot = self.mobs.len() as u32;
        self.mobs.push(Mob::new(row, position, id));
        self.draws.push(Draws::new(draws));
        self.last.push(self.game_time.max(0) as u64);
        let facts = self.facts(slot);
        let handle = self.calendar.place(turn(&facts));
        self.handles.push(handle);
        slot
    }

    /// A body the mobs can perceive. The nearest within `FOLLOW_RANGE` whose sight line is clear
    /// wins, whatever position in the slice it holds.
    pub fn pose(&mut self, body: Body) -> usize {
        self.posed.push(body);
        self.posed.len() - 1
    }

    pub fn game_time(&self) -> i64 {
        self.game_time
    }

    pub fn mobs(&self) -> &[Mob] {
        &self.mobs
    }

    pub fn mob(&self, slot: u32) -> &Mob {
        &self.mobs[slot as usize]
    }

    /// The caller's one lever on a mob: its route. `Step::drawn` is where a wander's point comes
    /// from, and a route is the caller's — `PathNavigation` searches, this module does not. Steering
    /// is an **input**, so it re-derives the mob's entry in place: a body handed somewhere to be
    /// owes the next tick, and a schedule that did not hear that would carry a walking body as
    /// though it stood still.
    pub fn steer(&mut self, slot: u32, route: Vec<[f64; 3]>) {
        self.mobs[slot as usize].route = route;
        self.renew(slot);
    }

    /// The draws this mob has taken: the cadence's own price, read off the record.
    pub fn draws_taken(&self, slot: u32) -> usize {
        self.draws[slot as usize].taken()
    }

    /// The world's calendar: the wake-up, look-up and fire counts a world is judged by.
    pub fn calendar(&self) -> &Wheel<MobCause, Facts> {
        &self.calendar
    }

    /// The handle a mob's turn sits under: one for the whole life of the mob.
    pub fn handle(&self, slot: u32) -> u32 {
        self.handles[slot as usize]
    }

    /// The facts behind a mob's entry: the whole of what an edit's wake needs to re-derive it.
    fn facts(&self, slot: u32) -> Facts {
        let m = &self.mobs[slot as usize];
        Facts {
            mob: slot,
            tick_count: m.tick_count,
            id: m.id,
            moving: m.moving(),
            cadences: m.row.cadences(),
            // `Entity.getOnPos`: the cell the body stands on, by the expression `travel` reads.
            feet: block_pos(Vec3::new(m.position.x, m.position.y - 0.500001, m.position.z)),
            here: block_pos(m.position),
            from: self.game_time.max(0) as u64,
            horizon: u64::MAX,
        }
    }

    fn renew(&mut self, slot: u32) {
        let facts = self.facts(slot);
        if let Some(&handle) = self.handles.get(slot as usize) {
            self.calendar.renew(handle, &facts);
        }
    }

    /// One server tick: the world's clock, one column of the calendar, and the turns it hands over.
    ///
    /// The ticks a mob spends between two of its turns are not skipped: [`Mob::idle`] runs the
    /// body's own tick for each of them, so a turned-over mob stands exactly where a ticked-every-
    /// tick mob stands, to the bit. What is not run is the AI: no parity, no gate, no draw.
    pub fn step_tick(&mut self) -> MobTick {
        self.game_time += 1;
        let now = self.game_time.max(0) as u64;
        let mut scratch = std::mem::take(&mut self.scratch);
        self.calendar.due_class_into(Class::Mob, now, MAX_TICKS_PER_TICK, &mut scratch);
        let causes: Vec<MobCause> = scratch.iter().map(|c| c.cause).collect();
        self.scratch = scratch;
        let mut out = MobTick { game_time: self.game_time, turns: causes.len(), causes: causes.clone(), ..Default::default() };
        for cause in &causes {
            self.run_turn(*cause, now, &mut out);
        }
        out
    }

    /// One turn: the body's carried ticks, then the tick the calendar asked for.
    fn run_turn(&mut self, cause: MobCause, now: u64, out: &mut MobTick) {
        let i = cause.mob as usize;
        let gap = now.saturating_sub(self.last[i]);
        {
            let Self { base, mobs, draws, posed, .. } = self;
            if gap > 1 {
                mobs[i].idle(*base, (gap - 1) as i32);
            }
            let taken = draws[i].taken();
            let step = mobs[i].tick(*base, posed, &mut draws[i]);
            out.drew.push((i, draws[i].taken() - taken));
            if let Some((body, hit)) = step.hit {
                out.hits.push((i, body, hit));
            }
            if let Some(point) = step.drawn {
                out.drawn.push((i, point));
            }
            if step.jumped {
                out.jumped.push(i);
            }
        }
        self.last[i] = now;
        self.renew(cause.mob);
    }

    /// A **player's** edit at a cell: every entry that named it wakes and is re-derived under its
    /// own handle. For a turn that re-derivation is the same claim — `setBlock` does not move the
    /// jar's AI — so the wake is what the law owes, and the outcome is decided at the turn.
    pub fn edit(&mut self, pos: BlockPos) -> Vec<u32> {
        let woken = self.calendar.wake(Edit::Player(pos));
        for &handle in &woken {
            if let Some(slot) = self.handles.iter().position(|h| *h == handle) {
                self.renew(slot as u32);
            }
        }
        woken
    }
}

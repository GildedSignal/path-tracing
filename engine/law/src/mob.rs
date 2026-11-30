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

use crate::basis::body::Moved;
use crate::basis::sweep;
use crate::basis::{body, clock};
use crate::core::Hit;
use crate::world::BlockPos;
use crate::{block_pos, math, Aabb, CollisionContext, Vec3, World};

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

    /// One tick, in `Mob.serverAiStep`'s order.
    pub fn tick(&mut self, world: &impl World, foes: &[Body], draws: &mut Draws) -> Step {
        self.tick_count += 1;                                        // ServerLevel.tickNonPassenger
        self.game_time += 1;                                         // Level.tick
        self.no_action_time += 1;                                    // Mob.serverAiStep
        let ai = (self.tick_count.wrapping_add(self.id)) % 2 == 0 || self.tick_count <= 1;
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

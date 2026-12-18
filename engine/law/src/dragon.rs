//! `dragon`: the End's boss is a body with the sweep off, a phase table, a ring of twenty-four
//! stations, and a fight that watches it from the centre. Every decision is a table: the eleven phase
//! rows ([`PHASES`], [`turn_speed`]); the phase graph keyed by the gate the sim evaluates
//! ([`TRANSITIONS`], [`Cause`], with [`Clocks`] the state a phase's own `begin()` clears); the stations
//! the holding pattern walks ([`BANDS`], [`ADJACENCY`], [`next_station`]); and the fight's three
//! cadences ([`Fight`]). A crystal's rows live in [`crate::crystal`].
//!
//! `noPhysics` (`EnderDragon.<init>@274`) makes `Entity.move` return at its first branch
//! (`Entity@0-@58`): the body takes the whole delta, no clip is asked, all four collision flags stay
//! false ([`move_no_physics`]). Read from the 26.2 jar's bytecode (`javap -p -c`); where this file and
//! `survival-dragon-rows.md` part the jar wins: the stations stand at `Math.max(73, height + dy)` with
//! `dy` 5 on the twelve, `5 + 10` on the eight and 5 again on the four (`findClosestNode@17`, `@139`,
//! `@198-@230`; the dossier reads `max(height, 5)`, `max(height, 10)`, `max(height, 15)`), and the boss
//! bar's UUID spends two `nextLong`s.
//!
//! Not carried, named: `findPath`'s A* (`@0-@488`), whose tie-break is not witnessed, so the ring
//! answers *which station next* and the path's own nodes wait for a scenario that parts on them; the
//! parts' boxes and placement (`@65-@263`, `@1163-@1735`); `checkWalls`, so [`Dragon::in_wall`] is
//! held false; the phase graph's gates ([`TRANSITIONS`]) are tables the tick does not evaluate yet,
//! so a dragon holds its initial phase; and the death payout's gateways (`spawnNewGateway@0-@109`:
//! twenty blocks on a 96-block ring at y 75). What a part costs a body is here ([`hurt`]): the head
//! takes a blow whole and every other box quarters it.
//!
//! The flight itself is carried: [`fly_step`] is `aiStep @531-@992` operation for operation, verified
//! bit-exact against nature's own trace for eighty ticks of a hovering dragon (position, velocity,
//! yaw and the body's random all match), with [`ambient_tick`] the `Mob.baseTick` gate and
//! [`Dragon`] the state the tick reads.

use crate::basis::body::Moved;
use crate::math::{self, JavaRandom};
use crate::{BlockPos, Vec3};

// `EnderDragonPhase.<clinit>`: eleven `create(Class, name)` rows, in id order.

/// The eleven phases, in the order `EnderDragonPhase.getId` hands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    HoldingPattern = 0, StrafePlayer, LandingApproach, Landing, Takeoff, SittingFlaming,
    SittingScanning, SittingAttacking, ChargingPlayer, Dying, Hover,
}

/// `getTurnSpeed`'s two rows: `0.7 / min(f, 40) / f` (`AbstractDragonPhaseInstance@0-@27`), or
/// `min(f, 40) / f` for a dragon close enough to sit (`DragonLandingPhase@0-@24`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turning { Base, Landing }

/// One `EnderDragonPhase` row: the name `DATA_PHASE` carries, the instance class, whether it sits, its
/// `getFlySpeed`, and the turn-speed rule it reads.
#[derive(Clone, Copy, Debug)]
pub struct Row { pub phase: Phase, pub name: &'static str, pub instance: &'static str, pub sitting: bool, pub fly_speed: f32, pub turning: Turning }

pub const PHASES: [Row; 11] = [
    Row { phase: Phase::HoldingPattern, name: "HoldingPattern", instance: "DragonHoldingPatternPhase", sitting: false, fly_speed: 0.6, turning: Turning::Base },
    Row { phase: Phase::StrafePlayer, name: "StrafePlayer", instance: "DragonStrafePlayerPhase", sitting: false, fly_speed: 0.6, turning: Turning::Base },
    Row { phase: Phase::LandingApproach, name: "LandingApproach", instance: "DragonLandingApproachPhase", sitting: false, fly_speed: 0.6, turning: Turning::Base },
    Row { phase: Phase::Landing, name: "Landing", instance: "DragonLandingPhase", sitting: false, fly_speed: 1.5, turning: Turning::Landing },
    Row { phase: Phase::Takeoff, name: "Takeoff", instance: "DragonTakeoffPhase", sitting: false, fly_speed: 0.6, turning: Turning::Base },
    Row { phase: Phase::SittingFlaming, name: "SittingFlaming", instance: "DragonSittingFlamingPhase", sitting: true, fly_speed: 0.6, turning: Turning::Base },
    Row { phase: Phase::SittingScanning, name: "SittingScanning", instance: "DragonSittingScanningPhase", sitting: true, fly_speed: 0.6, turning: Turning::Base },
    Row { phase: Phase::SittingAttacking, name: "SittingAttacking", instance: "DragonSittingAttackingPhase", sitting: true, fly_speed: 0.6, turning: Turning::Base },
    Row { phase: Phase::ChargingPlayer, name: "ChargingPlayer", instance: "DragonChargePlayerPhase", sitting: false, fly_speed: 3.0, turning: Turning::Base },
    Row { phase: Phase::Dying, name: "Dying", instance: "DragonDeathPhase", sitting: false, fly_speed: 3.0, turning: Turning::Base },
    Row { phase: Phase::Hover, name: "Hover", instance: "DragonHoverPhase", sitting: true, fly_speed: 1.0, turning: Turning::Base },
];

impl Phase {
    /// `EnderDragonPhase.getById @0-@15`: out of range lands on `HOLDING_PATTERN`. [`PHASES`] is the
    /// eleven in `getId`'s order, so the table is the list and the enum keeps no second copy of it.
    pub fn of(id: i32) -> Self {
        usize::try_from(id).ok().and_then(|i| PHASES.get(i)).map_or(Self::HoldingPattern, |row| row.phase)
    }
    pub fn id(self) -> u8 { self as u8 }
    pub fn row(self) -> &'static Row { &PHASES[self as usize] }
    pub fn name(self) -> &'static str { self.row().name }
    pub fn is_sitting(self) -> bool { self.row().sitting }
    pub fn fly_speed(self) -> f32 { self.row().fly_speed }
}

/// `EnderDragonPhaseManager.<init>@20`: a new manager begins hovering, not holding.
pub const INITIAL: Phase = Phase::Hover;

/// `f = (float)horizontal + 1`, `m = min(f, 40)`, the answer `0.7 / m / f` or `m / f`, in `f32`.
pub fn turn_speed(phase: Phase, horizontal: f32) -> f32 {
    let f = horizontal + 1.0;
    let m = f.min(40.0);
    match phase.row().turning {
        Turning::Base => 0.7 / m / f,
        Turning::Landing => m / f,
    }
}

// The phase graph: one row per branch, keyed by the gate the sim evaluates. `from: None` is the jar's
// "any phase" row. Each `site` names the branch's own bytecode, and the constants below are its bounds.

/// One gate that moves a phase: the condition is the sim's to compute, the destination is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Spawned, KillingBlow, SittingHurt, DrewLanding, DrewStrafe, CrystalDestroyed, TargetLost,
    FiredFireball, PathDone, ReachedPodium, ScanSawPlayer, ScanIdle, ScanIdleCharges, RoarOver,
    FlameOver, FlameRoundsLeft, LeftPodium, ChargeOver,
}

/// One branch of the phase graph, and the site it was read at.
#[derive(Clone, Copy, Debug)]
pub struct Step { pub from: Option<Phase>, pub cause: Cause, pub to: Phase, pub site: &'static str }

pub const TRANSITIONS: &[Step] = &[
    Step { from: None, cause: Cause::Spawned, to: Phase::HoldingPattern, site: "EnderDragonFight.createNewDragon@78" },
    Step { from: None, cause: Cause::KillingBlow, to: Phase::Dying, site: "EnderDragon.handleKillingBlow@0: not sitting" },
    Step { from: None, cause: Cause::SittingHurt, to: Phase::Takeoff, site: "EnderDragon.hurt@119-@163: sitting, over a quarter" },
    Step { from: Some(Phase::HoldingPattern), cause: Cause::DrewLanding, to: Phase::LandingApproach, site: "DragonHoldingPatternPhase.findNewTarget@64: nextInt(alive + 3) == 0" },
    Step { from: Some(Phase::HoldingPattern), cause: Cause::DrewStrafe, to: Phase::StrafePlayer, site: "findNewTarget@148-@196: two draws, a player at the podium" },
    Step { from: Some(Phase::HoldingPattern), cause: Cause::CrystalDestroyed, to: Phase::StrafePlayer, site: "onCrystalDestroyed@17-@23: a player within 64" },
    Step { from: Some(Phase::StrafePlayer), cause: Cause::TargetLost, to: Phase::HoldingPattern, site: "DragonStrafePlayerPhase.doServerTick@4" },
    Step { from: Some(Phase::StrafePlayer), cause: Cause::FiredFireball, to: Phase::HoldingPattern, site: "DragonStrafePlayerPhase.doServerTick@372-@628" },
    Step { from: Some(Phase::LandingApproach), cause: Cause::PathDone, to: Phase::Landing, site: "DragonLandingApproachPhase.findNewTarget@207: path null or walked" },
    Step { from: Some(Phase::Landing), cause: Cause::ReachedPodium, to: Phase::SittingScanning, site: "DragonLandingPhase.doServerTick@31-@93: distSqr < 1.0, resetFlameCount, scan" },
    Step { from: Some(Phase::SittingScanning), cause: Cause::ScanSawPlayer, to: Phase::SittingAttacking, site: "DragonSittingScanningPhase.doServerTick@48: seen after 25" },
    Step { from: Some(Phase::SittingScanning), cause: Cause::ScanIdle, to: Phase::Takeoff, site: "DragonSittingScanningPhase.doServerTick@363-@415: 100 ticks" },
    Step { from: Some(Phase::SittingScanning), cause: Cause::ScanIdleCharges, to: Phase::ChargingPlayer, site: "DragonSittingScanningPhase.doServerTick@418-@470: 100 ticks, a player within 150" },
    Step { from: Some(Phase::SittingAttacking), cause: Cause::RoarOver, to: Phase::SittingFlaming, site: "DragonSittingAttackingPhase.doServerTick@11: 40 ticks" },
    Step { from: Some(Phase::SittingFlaming), cause: Cause::FlameOver, to: Phase::Takeoff, site: "DragonSittingFlamingPhase.doServerTick@10-@41: 200 ticks, four rounds" },
    Step { from: Some(Phase::SittingFlaming), cause: Cause::FlameRoundsLeft, to: Phase::SittingScanning, site: "DragonSittingFlamingPhase.doServerTick@10-@17, @44-@54: 200 ticks, rounds left" },
    Step { from: Some(Phase::Takeoff), cause: Cause::LeftPodium, to: Phase::HoldingPattern, site: "DragonTakeoffPhase.doServerTick@26-@71: off the ten-block skirt" },
    Step { from: Some(Phase::ChargingPlayer), cause: Cause::ChargeOver, to: Phase::HoldingPattern, site: "DragonChargePlayerPhase.doServerTick@4-@49: no target, or 10 ticks" },
];

/// The branch a cause takes from a phase: the first row that names the phase, or names none.
pub fn transition(from: Phase, cause: Cause) -> Option<Phase> {
    TRANSITIONS.iter().find(|s| (s.from.is_none() || s.from == Some(from)) && s.cause == cause).map(|s| s.to)
}

/// `findNewTarget@64`: `random.nextInt(aliveCrystals + 3) == 0`, one draw per new target wanted.
pub fn draws_landing(rng: &mut JavaRandom, alive_crystals: usize) -> bool { rng.next_int(alive_crystals as i32 + 3) == 0 }

/// `findNewTarget@148-@196`: with a player found, `nextInt((int)(f + 2.0)) == 0` and then — only if that
/// came up zero — `nextInt(aliveCrystals + 2) == 0`, `f` being the podium's `distToCenterSqr` over the
/// player divided by 512.
pub fn draws_strafe(rng: &mut JavaRandom, alive_crystals: usize, podium_dist_sqr: f64) -> bool {
    rng.next_int((podium_dist_sqr / 512.0 + 2.0) as i32) == 0 && rng.next_int(alive_crystals as i32 + 2) == 0
}

/// The counters a phase's own `begin()` clears (`@0` of each class). `SittingFlaming` is the one that
/// does not clear its count: `begin@5-@12` is `flameCount += 1` — a sitting spends a round on arrival —
/// so the count runs across the visit's four trips through the flame, and only a landing that reaches
/// the podium puts it back to zero ([`Clocks::reset_flame_count`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clocks { pub scanning_time: i32, pub flame_ticks: i32, pub flame_count: i32, pub attacking_ticks: i32, pub time_since_charge: i32, pub first_tick: bool }

impl Clocks {
    pub fn begin(&mut self, phase: Phase) {
        match phase {
            Phase::SittingScanning => self.scanning_time = 0,
            Phase::SittingFlaming => { self.flame_ticks = 0; self.flame_count += 1; }
            Phase::SittingAttacking => self.attacking_ticks = 0,
            Phase::ChargingPlayer => self.time_since_charge = 0,
            Phase::Takeoff => self.first_tick = true,
            _ => {}
        }
    }
    /// `DragonSittingFlamingPhase.resetFlameCount@0-@5`: `flameCount = 0`, asked by the landing as it
    /// hands over to the scan (`DragonLandingPhase.doServerTick@64-@80`) — the only caller in the jar.
    pub fn reset_flame_count(&mut self) { self.flame_count = 0; }
}

pub const ROAR_DURATION: i32 = 40;
pub const FLAME_DURATION: i32 = 200;
pub const FLAME_ROUNDS: i32 = 4;
pub const SCAN_TARGET_TICKS: i32 = 25;
pub const SCAN_IDLE_TICKS: i32 = 100;
pub const CHARGE_RECOVERY_TIME: i32 = 10;
pub const SITTING_ATTACK_RANGE: f64 = 20.0;
pub const SITTING_ATTACK_Y_RANGE: f64 = 10.0;
pub const CHARGE_RANGE: f64 = 150.0;
pub const CRYSTAL_DESTROY_RANGE: f64 = 64.0;
pub const PODIUM_CLEARANCE: f64 = 10.0;
pub const FIREBALL_CHARGE: i32 = 5;
pub const SITTING_TAKEOFF_FRACTION: f32 = 0.25;
pub const MIN_HURT: f32 = 0.01;
// The twenty-four stations: `EnderDragon.findClosestNode @0-@490`.

/// One ring: how many stations, at what radius, at what angle step (`2 * (-π + step * k)`), and how far
/// above the heightmap. `findClosestNode@17` puts `5` in the local inside the loop's body, `@139` adds
/// `10` on the eight alone (`i >= 12 && i < 20`), and the four's own branch (`@145-@196`) never touches
/// it: the outer twelve and the inner four stand at one lift, the middle eight ten higher.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band { pub count: usize, pub radius: f32, pub step: f32, pub dy: i32 }

pub const BANDS: [Band; 3] = [
    Band { count: 12, radius: 60.0, step: 0.2617994, dy: 5 },
    Band { count: 8, radius: 40.0, step: 0.3926991, dy: 15 },
    Band { count: 4, radius: 20.0, step: 0.7853982, dy: 5 },
];

pub const STATIONS: usize = 24;
/// The floor every station keeps: `Math.max(73, heightmap + dy)`.
pub const FLOOR_Y: i32 = 73;
/// The ring a station belongs to, and where its angles start.
fn ring(index: usize) -> (usize, &'static Band) {
    let (mut base, mut i) = (0, 0);
    while i + 1 < BANDS.len() && index >= base + BANDS[i].count { base += BANDS[i].count; i += 1; }
    (base, &BANDS[i])
}
/// One station: `Mth.floor(radius * Mth.cos(2 * (-π + step * k)))`, its sine twin, and
/// `Math.max(73, height + dy)` (`findClosestNode@198-@230`) — the angle in `f32`, widened to the double
/// `Mth.cos` takes (`@42 f2d`), read through the one sine table `math::cos` carries.
pub fn station(index: usize, heights: impl Fn(i32, i32) -> i32) -> BlockPos {
    let (base, band) = ring(index);
    let angle = 2.0f32 * (-3.1415927f32 + band.step * (index - base) as f32);
    let (x, z) = (math::floor_f32(band.radius * math::cos(angle as f64)), math::floor_f32(band.radius * math::sin(angle as f64)));
    [x, FLOOR_Y.max(heights(x, z) + band.dy), z]
}

/// The whole ring, built once per arena: `heights` is `Level.getHeightmapPos(MOTION_BLOCKING_NO_LEAVES,
/// (x, 0, z))`'s `y`.
pub fn stations(heights: impl Fn(i32, i32) -> i32) -> [BlockPos; STATIONS] { std::array::from_fn(|i| station(i, &heights)) }

/// `nodeAdjacency`, read at `@257-@490`: bit `j` of row `i` is an arm between stations `i` and `j`.
pub const ADJACENCY: [i32; STATIONS] = [
    6146, 8197, 8202, 16404, 32808, 32848, 65696, 131392, 131712, 263424, 526848, 525313,
    1581057, 3166214, 2138120, 6373424, 4358208, 12910976, 9044480, 9706496, 15216640, 13688832,
    11763712, 8257536,
];

pub fn adjacent(a: usize, b: usize) -> bool { ADJACENCY[a] & (1 << b) != 0 }

/// The stations one arm away from `index`.
pub fn neighbours(index: usize) -> impl Iterator<Item = usize> { (0..STATIONS).filter(move |&j| adjacent(index, j)) }

/// `Node.distanceToSqr`: the three differences squared in `f32`, in that order.
fn distance_sqr(a: BlockPos, b: BlockPos) -> f32 {
    let (dx, dy, dz) = ((a[0] - b[0]) as f32, (a[1] - b[1]) as f32, (a[2] - b[2]) as f32);
    dx * dx + dy * dy + dz * dz
}

/// `findClosestNode(x, y, z) @0-@114`: the nearest station to the floored point, searched from station
/// 12 when no crystal stands (the outer twelve are the ones a dragon with crystals may use), within
/// `10000` squared blocks; station 0 answers when nothing is that near.
pub fn closest_station(stations: &[BlockPos; STATIONS], at: Vec3, outer_ring: bool) -> usize {
    let here = [math::floor(at.x), math::floor(at.y), math::floor(at.z)];
    let (mut best, mut nearest) = (0usize, 10000.0f32);
    for (i, station) in stations.iter().enumerate().skip(if outer_ring { 0 } else { 12 }) {
        let d = distance_sqr(*station, here);
        if d < nearest { (nearest, best) = (d, i); }
    }
    best
}

/// `findNewTarget @225-@328`: one `nextInt(8)`; on zero the ring reverses and the walk skips six, then
/// one step clockwise or counter; the answer wraps onto the outer twelve while a crystal stands and onto
/// the middle eight once none does (`(k - 12) & 7 + 12`, the jar's own arithmetic).
pub fn next_station(rng: &mut JavaRandom, from: usize, outer_ring: bool, clockwise: &mut bool) -> usize {
    let mut k = from as i32;
    if rng.next_int(8) == 0 {
        *clockwise = !*clockwise;
        k += 6;
    }
    k += if *clockwise { 1 } else { -1 };
    if outer_ring { k.rem_euclid(12) as usize } else { ((k - 12) & 7) as usize + 12 }
}

/// `navigateToNextPathNode @45-@78`: the station's own x and z, and `y = node.y + nextFloat * 20` (the
/// add in `f32`). The jar loops until the draw lifts its target above the node, which `nextFloat`'s range
/// makes unreachable.
pub fn fly_target(rng: &mut JavaRandom, station: BlockPos) -> Vec3 {
    let y = station[1] as f32 + rng.next_float() * 20.0f32;
    Vec3::new(station[0] as f64, y as f64, station[2] as f64)
}

// The fight: `EnderDragonFight`'s constants, its spawn and its counters.

pub const TIME_BETWEEN_CRYSTAL_SCANS: i32 = 100;
pub const TIME_BETWEEN_PLAYER_SCANS: i32 = 20;
pub const MAX_TICKS_BEFORE_DRAGON_RESPAWN: i32 = 1200;
pub const ARENA_SIZE_CHUNKS: i32 = 8;
pub const ARENA_TICKET_LEVEL: i32 = 9;
pub const DRAGON_SPAWN_Y: i32 = 128;
pub const PLAYER_SCAN_RADIUS: f64 = 192.0;

/// `EnderDragon.createAttributes`: `Attributes.MAX_HEALTH, 200.0` — the health a fresh fight gives its
/// dragon, and the ceiling the crystal heal's gate ([`crate::crystal::heal`]) is short of.
pub const MAX_HEALTH: f32 = 200.0;

/// `ServerLevel.<init>@517` hands the fight `BlockPos.ZERO`; the podium sits at it.
pub const ORIGIN: BlockPos = [0, 0, 0];

/// `createNewDragon@84-@130`: `origin + (0, 128, 0)`, snap-to.
pub fn spawn_point(origin: BlockPos) -> Vec3 {
    Vec3::new(origin[0] as f64, (origin[1] + DRAGON_SPAWN_Y) as f64, origin[2] as f64)
}

/// The same call's yaw: the level's random, one `nextFloat * 360`.
pub fn spawn_yaw(level_random: &mut JavaRandom) -> f32 {
    level_random.next_float() * 360.0
}

/// What one tick of the fight owes: the scans it runs and whether it must find a dragon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Due { pub players: bool, pub crystals: bool, pub dragon: bool }

/// `tick @19-@261`: `players` starts at 21, so a fight scans on its first tick; a killed fight spawns
/// nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fight { pub dragon_killed: bool, pub dragon_absent: bool, pub players: i32, pub crystals: i32, pub dragon: i32 }

/// One counter stepped and wrapped: `tick @19-@261`'s three cadences are this one rule with three
/// periods, and the player scan's counter starts at `21` so a fresh fight scans on its first tick.
fn cadence(counter: &mut i32, period: i32) -> bool {
    *counter += 1;
    if *counter < period { return false; }
    *counter = 0;
    true
}

impl Fight {
    pub fn new() -> Self { Self { dragon_killed: false, dragon_absent: true, players: 21, crystals: 0, dragon: 0 } }
    /// One tick, in the jar's order: the player scan, then the dragon, then the crystal count. A dragon
    /// that is away is not counted against (`@204-@233` increments only one that is here), and a fight
    /// that was killed looks for none.
    pub fn tick(&mut self) -> Due {
        let players = cadence(&mut self.players, TIME_BETWEEN_PLAYER_SCANS);
        let dragon = match (self.dragon_killed, self.dragon_absent) {
            (false, true) => true,
            (false, false) => cadence(&mut self.dragon, MAX_TICKS_BEFORE_DRAGON_RESPAWN),
            (true, _) => false,
        };
        let crystals = cadence(&mut self.crystals, TIME_BETWEEN_CRYSTAL_SCANS);
        Due { players, crystals, dragon }
    }
}

// The body's own rows: the move and the two hit rules; the head is the one box that takes a blow whole.

pub const HEAD: usize = 0;
/// `EnderDragon.body`, the third of the parts (`head`, `neck`, `body`, …): the one
/// `hurtServer` hands every blow that names the dragon itself, a command's among them.
pub const BODY: usize = 2;

/// `Entity.move`'s `noPhysics` branch (`@0-@58`): the body takes the whole delta, no clip is asked and
/// all four collision flags stay false.
pub fn move_no_physics(p: Vec3, delta: Vec3) -> (Vec3, Moved) { (p.plus(delta), Moved::new(delta, delta)) }

/// The direct entity of a blow, as far as a sitting dragon cares (`AbstractDragonSittingPhase.onHurt
/// @0-@30`): an arrow or a wind charge is set alight and does nothing to the boss.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blow { Arrow, WindCharge, Other }

/// The blow's own account, for the gate `EnderDragon.hurt@70-@87` puts in front of the health row: the
/// damage's causing entity is a `Player` (`@70-@77`, `instanceof`), or its type is in
/// `#always_hurts_ender_dragons` (`@80-@87`), whose one entry in 26.2 is `#is_explosion`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attacker { Player, Explosion, Other }

/// `EnderDragon.hurt @0-@87`, every refusal the health row answers to: a dying dragon takes nothing
/// (`@0-@19`), a sitting one takes nothing from a projectile (`@20-@35`), every part but the head
/// quarters the blow (`a / 4 + min(a, 1)`, `@37-@57`), anything under [`MIN_HURT`] is refused
/// (`@59-@69`), and a blow that is neither a player's nor an explosion's does nothing either
/// (`@70-@87`). The jar answers `true` from that last gate and `false` from the two refusals before it;
/// both are `None` here, because what the health row is handed is the same nothing.
pub fn hurt(phase: Phase, part: usize, blow: Blow, attacker: Attacker, amount: f32) -> Option<f32> {
    if phase == Phase::Dying || (phase.is_sitting() && blow != Blow::Other) { return None; }
    let amount = if part == HEAD { amount } else { amount / 4.0 + amount.min(1.0) };
    (amount >= MIN_HURT && attacker != Attacker::Other).then_some(amount)
}

/// `@119-@163`: a sitting dragon takes off once its seat has taken over a quarter of its health.
pub fn sitting_takeoff(sitting_damage: f32, max_health: f32) -> bool { sitting_damage > SITTING_TAKEOFF_FRACTION * max_health }

/// `handleKillingBlow @0-@30`: a blow that would kill a standing dragon leaves it at one and dying; a
/// sitting one is spared (the jar's `isSitting` gate).
pub fn killing_blow(phase: Phase) -> Option<f32> { (!phase.is_sitting()).then_some(1.0) }

/// `Mob.getAmbientSoundInterval @437`: the ambient clock's reset value, negated.
pub const AMBIENT_INTERVAL: i32 = 80;

/// The `f32` the turn gate and `Vec3.normalize` compare against, widened: `1.0e-5f`.
const SMALL: f64 = 1.0e-5f32 as f64;

/// The `f32` radians-per-degree a yaw is multiplied by before `Mth.sin`/`Mth.cos`.
const RAD: f32 = 0.017453292;

/// `EnderDragon`'s own tick state, carried on the body ([`crate::sim::SimLivingEntity::dragon`]).
/// Read from the 26.2 jar's bytecode; each field names the site that writes it.
#[derive(Clone, Debug)]
pub struct Dragon {
    /// `EnderDragonPhaseManager.getCurrentPhase`: a fresh manager begins at [`INITIAL`], and the
    /// tick does not evaluate [`TRANSITIONS`] yet, so the phase holds.
    pub phase: Phase,
    /// `EnderDragon.yRotA`, the turn gate's smoothed rate (`aiStep @814-@858`).
    pub y_rot_a: f32,
    /// `Mob.ambientSoundTime`: counts up in `Mob.baseTick @36-@47`, reset to `-80` when the growl fires.
    pub ambient: i32,
    /// `DragonHoverPhase.targetLocation`: fixed at the dragon's position on the phase's first
    /// server tick (`doServerTick @0-@18`).
    pub target: Option<Vec3>,
    /// `EnderDragon.nearestCrystal`: the crystal the heal reads, `None` until a scan finds one.
    pub nearest_crystal: Option<usize>,
    /// `Entity.tickCount`, which `ServerLevel.tickNonPassenger @9-@15` adds to before the tick.
    pub tick_count: i32,
    /// `EnderDragon.inWall`: `checkWalls` sets it and is not carried, so it is held false and named.
    pub in_wall: bool,
}

impl Dragon {
    /// `EnderDragon.<init>`'s fields the tick reads: the hover phase, a zero turn rate and ambient
    /// clock (Java's field default — the `Mob` constructor does not write it), no target, no crystal.
    pub fn new() -> Self {
        Self { phase: INITIAL, y_rot_a: 0.0, ambient: 0, target: None, nearest_crystal: None, tick_count: 0, in_wall: false }
    }
}

impl Default for Dragon {
    fn default() -> Self { Self::new() }
}

/// `Mob.baseTick @17-@55`'s ambient gate, for a body the caller has already found alive: one
/// `nextInt(1000)` drawn against the clock's value *before* it counts up; a draw under it resets
/// the clock (`resetAmbientSoundTime @0-@9`) and spends the growl's two `nextFloat`s
/// (`playAmbientSound` → `makeSound` → `getVoicePitch`).
pub fn ambient_tick(rng: &mut JavaRandom, ambient: &mut i32) {
    let draw = rng.next_int(1000);
    let old = *ambient;
    *ambient = old + 1;
    if draw < old {
        *ambient = -AMBIENT_INTERVAL;
        rng.next_float();
        rng.next_float();
    }
}

// The `Vec3` rows the integrator reads that [`Vec3`] does not carry: `dot`, `horizontalDistance`,
// `add(DDD)` and `multiply(DDD)`, each in the jar's operation order.
fn dot(a: Vec3, b: Vec3) -> f64 { (a.x * b.x + a.y * b.y) + a.z * b.z }
fn horizontal_distance(v: Vec3) -> f64 { (v.x * v.x + v.z * v.z).sqrt() }
fn add3(v: Vec3, x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(v.x + x, v.y + y, v.z + z) }
fn multiply3(v: Vec3, x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(v.x * x, v.y * y, v.z * z) }

/// `Mth.clamp(DDD) @184`: under the minimum it answers the minimum, else the smaller of the value
/// and the maximum.
fn clamp_f64(v: f64, min: f64, max: f64) -> f64 { if v < min { min } else { v.min(max) } }

/// `Entity.getInputVector @4672`: the relative move vector a speed and a yaw turn into world space —
/// zero under `1.0e-7` squared, normalized over one, scaled by the speed widened, then turned by
/// the yaw's sine and cosine (both `f32`, widened to the multiply).
fn input_vector(rel: Vec3, speed: f32, yaw: f32) -> Vec3 {
    let len_sqr = rel.length_sqr();
    if len_sqr < 1.0e-7 {
        return Vec3::default();
    }
    let v = if len_sqr > 1.0 { rel.normalize() } else { rel };
    let sc = v.scale(speed as f64);
    let arg = (yaw * RAD) as f64;
    let (s, c) = (math::sin(arg) as f64, math::cos(arg) as f64);
    Vec3::new(sc.x * c - sc.z * s, sc.y, sc.z * c + sc.x * s)
}

/// The flight integrator `EnderDragon.aiStep @531-@992`, which runs when the phase answers a fly
/// target: the vertical step toward it (`@595-@651`), the facing vector (`@665-@731`), the turn
/// gate (`@755-@858`), the speed (`@861-@891`), `moveRelative`'s input (`@892-@904`), the
/// `noPhysics` move (`@907-@942`) and the drag (`@945-@992`). Every rounding is the jar's — `f32`
/// where the bytecode narrows, `f64` elsewhere. Answers the moved position, the dragged delta, the
/// yaw and the turn rate.
pub fn fly_step(pos: Vec3, delta: Vec3, yaw: f32, y_rot_a: f32, phase: Phase, target: Vec3, in_wall: bool) -> (Vec3, Vec3, f32, f32) {
    let d6 = target.x - pos.x;
    let d8 = target.y - pos.y;
    let d10 = target.z - pos.z;
    let d12 = (d6 * d6 + d8 * d8) + d10 * d10;
    let f14 = phase.fly_speed();
    let d15 = (d6 * d6 + d10 * d10).sqrt();
    let d8 = if d15 > 0.0 { clamp_f64(d8 / d15, -(f14 as f64), f14 as f64) } else { d8 };
    let mut delta = add3(delta, 0.0, d8 * 0.01, 0.0);
    let mut yaw = math::wrap_degrees(yaw);
    let v17 = target.minus(pos).normalize();
    let arg = (yaw * RAD) as f64;
    let v18 = Vec3::new(math::sin(arg) as f64, delta.y, -(math::cos(arg) as f64)).normalize();
    let f19 = ((dot(v18, v17) as f32 + 0.5f32) / 1.5f32).max(0.0f32);
    let mut y_rot_a = y_rot_a;
    if d6.abs() > SMALL || d10.abs() > SMALL {
        let a = math::atan2(d6, d10) as f32;
        let b = a * 57.295776f32;
        let c = 180.0f32 - b;
        let d = c - yaw;
        let f20t = math::clamp_f32(math::wrap_degrees(d), -50.0f32, 50.0f32);
        y_rot_a = y_rot_a * 0.8f32;
        let ts = turn_speed(phase, horizontal_distance(delta) as f32);
        y_rot_a = y_rot_a + f20t * ts;
        yaw = yaw + y_rot_a * 0.1f32;
    }
    let f20 = (2.0f64 / (d12 + 1.0f64)) as f32;
    let speed = 0.06f32 * ((f19 * f20) + (1.0f32 - f20));
    let input = input_vector(Vec3::new(0.0, 0.0, -1.0), speed, yaw);
    delta = delta.plus(input);
    let mv = if in_wall { delta.scale(0.800000011920929f64) } else { delta };
    let (pos, _) = move_no_physics(pos, mv);
    let v22 = delta.normalize();
    let d23 = 0.8f64 + (0.15f64 * (dot(v22, v18) + 1.0f64)) / 2.0f64;
    delta = multiply3(delta, d23, 0.9100000262260437f64, d23);
    (pos, delta, yaw, y_rot_a)
}

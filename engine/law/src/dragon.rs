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
//! flight integrator (`aiStep @526-@995`); the parts' boxes and placement (`@65-@263`, `@1163-@1735`);
//! and the death payout's gateways (`spawnNewGateway@0-@109`: twenty blocks on a 96-block ring at y 75).
//! What a part costs a body is here ([`hurt`]): the head takes a blow whole and every other box quarters
//! it.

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
    pub const ALL: [Phase; 11] = [
        Phase::HoldingPattern, Phase::StrafePlayer, Phase::LandingApproach, Phase::Landing,
        Phase::Takeoff, Phase::SittingFlaming, Phase::SittingScanning, Phase::SittingAttacking,
        Phase::ChargingPlayer, Phase::Dying, Phase::Hover,
    ];

    /// `EnderDragonPhase.getById @0-@15`: out of range lands on `HOLDING_PATTERN`.
    pub fn of(id: i32) -> Self {
        usize::try_from(id).ok().and_then(|i| Self::ALL.get(i).copied()).unwrap_or(Self::HoldingPattern)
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
pub fn draws_landing(rng: &mut JavaRandom, alive_crystals: usize) -> bool {
    rng.next_int(alive_crystals as i32 + 3) == 0
}

/// `findNewTarget@148-@196`: with a player found, `nextInt((int)(f + 2.0)) == 0` and then — only if that
/// came up zero — `nextInt(aliveCrystals + 2) == 0`, `f` being the podium's `distToCenterSqr` over the
/// player divided by 512.
pub fn draws_strafe(rng: &mut JavaRandom, alive_crystals: usize, podium_dist_sqr: f64) -> bool {
    rng.next_int((podium_dist_sqr / 512.0 + 2.0) as i32) == 0
        && rng.next_int(alive_crystals as i32 + 2) == 0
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
    while i + 1 < BANDS.len() && index >= base + BANDS[i].count {
        base += BANDS[i].count;
        i += 1;
    }
    (base, &BANDS[i])
}
/// One station: `Mth.floor(radius * Mth.cos(2 * (-π + step * k)))`, its sine twin, and
/// `Math.max(73, height + dy)` (`findClosestNode@198-@230`) — the angle in `f32`, widened to the double
/// `Mth.cos` takes (`@42 f2d`), read through the one sine table `math::cos` carries.
pub fn station(index: usize, heights: impl Fn(i32, i32) -> i32) -> BlockPos {
    let (base, band) = ring(index);
    let angle = 2.0f32 * (-3.1415927f32 + band.step * (index - base) as f32);
    let x = math::floor_f32(band.radius * math::cos(angle as f64));
    let z = math::floor_f32(band.radius * math::sin(angle as f64));
    [x, FLOOR_Y.max(heights(x, z) + band.dy), z]
}

/// The whole ring, built once per arena: `heights` is `Level.getHeightmapPos(MOTION_BLOCKING_NO_LEAVES,
/// (x, 0, z))`'s `y`.
pub fn stations(heights: impl Fn(i32, i32) -> i32) -> [BlockPos; STATIONS] {
    std::array::from_fn(|i| station(i, &heights))
}

/// `nodeAdjacency`, read at `@257-@490`: bit `j` of row `i` is an arm between stations `i` and `j`.
pub const ADJACENCY: [i32; STATIONS] = [
    6146, 8197, 8202, 16404, 32808, 32848, 65696, 131392, 131712, 263424, 526848, 525313,
    1581057, 3166214, 2138120, 6373424, 4358208, 12910976, 9044480, 9706496, 15216640, 13688832,
    11763712, 8257536,
];

pub fn adjacent(a: usize, b: usize) -> bool { ADJACENCY[a] & (1 << b) != 0 }

/// The stations one arm away from `index`.
pub fn neighbours(index: usize) -> impl Iterator<Item = usize> {
    (0..STATIONS).filter(move |&j| adjacent(index, j))
}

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
        if d < nearest {
            nearest = d;
            best = i;
        }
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

impl Fight {
    pub fn new() -> Self {
        Self { dragon_killed: false, dragon_absent: true, players: 21, crystals: 0, dragon: 0 }
    }
    /// One tick, in the jar's order: the player scan, then the dragon, then the crystal count. A dragon
    /// that is away is not counted against (`@204-@233` increments only one that is here).
    pub fn tick(&mut self) -> Due {
        let mut due = Due::default();
        self.players += 1;
        if self.players >= TIME_BETWEEN_PLAYER_SCANS {
            due.players = true;
            self.players = 0;
        }
        if !self.dragon_killed && self.dragon_absent {
            due.dragon = true;
        } else if !self.dragon_killed {
            self.dragon += 1;
            if self.dragon >= MAX_TICKS_BEFORE_DRAGON_RESPAWN {
                due.dragon = true;
                self.dragon = 0;
            }
        }
        self.crystals += 1;
        if self.crystals >= TIME_BETWEEN_CRYSTAL_SCANS {
            due.crystals = true;
            self.crystals = 0;
        }
        due
    }
}

// The body's own rows: the move and the two hit rules; the head is the one box that takes a blow whole.

pub const HEAD: usize = 0;

/// `Entity.move`'s `noPhysics` branch (`@0-@58`): the body takes the whole delta, no clip is asked and
/// all four collision flags stay false.
pub fn move_no_physics(p: Vec3, delta: Vec3) -> (Vec3, Moved) {
    (p.plus(delta), Moved::new(delta, delta))
}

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
    if phase == Phase::Dying || (phase.is_sitting() && blow != Blow::Other) {
        return None;
    }
    let amount = if part == HEAD { amount } else { amount / 4.0 + amount.min(1.0) };
    (amount >= MIN_HURT && attacker != Attacker::Other).then_some(amount)
}

/// `@119-@163`: a sitting dragon takes off once its seat has taken over a quarter of its health.
pub fn sitting_takeoff(sitting_damage: f32, max_health: f32) -> bool {
    sitting_damage > SITTING_TAKEOFF_FRACTION * max_health
}

/// `handleKillingBlow @0-@30`: a blow that would kill a standing dragon leaves it at one and dying; a
/// sitting one is spared (the jar's `isSitting` gate).
pub fn killing_blow(phase: Phase) -> Option<f32> {
    (!phase.is_sitting()).then_some(1.0)
}

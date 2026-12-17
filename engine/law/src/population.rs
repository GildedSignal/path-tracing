//! `population`: creatures appear from nothing and vanish, and the count settles to a cap.
//!
//! One relaxation over the loaded cell graph, not a rule per creature. The state is an integer field
//! (`field[cell]` = how many stand in that cell) with a bound (`cap`) on the field's own sum, and
//! each tick is two passes in a fixed order: the **timer pass** ages every unrefreshed resident,
//! drops the expired and decrements its cell; the **attempt pass** spends `attempts` draws, each
//! naming a cell, and a draw holds only when the cell's validity predicate accepts it and the region
//! is still under the cap. A rejected draw is spent, never retried on another cell.
//!
//! The rule is data — `Rule { attempts, cap, lifetime }` plus two callbacks: where a draw lands, and
//! whether a cell can hold a creature. Nothing matches on a kind, nothing reads a block, nothing
//! allocates, and the total is the field's own sum rather than a stored counter, so it cannot drift.
//!
//! Nothing diffuses: a fluid level moves *between* cells, so a levelling reads the neighbour graph
//! (`fluid.rs:281`), while a population only adds and removes, so the graph enters through the cell
//! indices and the predicate alone — the shape the crowd's count of bodies in a box shares
//! (`entity_contact.rs:270-278`), the operator not. What settles is the count, not the identities: at
//! the cap with a finite `lifetime` the total holds while a resident expires and a draw refills its
//! cell (`at_rest` stays false); with no expiry it stops changing outright. Both are the fixed point
//! of the same recurrence.
//!
//! The natural cycle's numbers are the jar's: each `MobCategory`'s cap per chunk and despawn
//! distances, `NaturalSpawner`'s radii and its `MAGIC_NUMBER`, `Mob.checkDespawn`'s idle clock
//! ([`CATEGORIES`], [`Category::cap`]), held to `tests/data/spawn_cycle.tsv`, which the jar wrote. The
//! light and heightmap gates and which cell a draw names are the caller's; `relax`'s other rows are
//! rebuilt from the item despawn timer (`items.rs:377,471,474`) and the cramming cap
//! (`entity_contact.rs:23-28,270-278`). The four sources below are the jar's own.

use crate::math;
use crate::shapes::{Aabb, Vec3};

/// The settling rule for one region. Its rows are the parameters; there is no per-kind code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    /// Draws spent per tick over the loaded graph.
    pub attempts: u32,
    /// The most the region may hold at once.
    pub cap: i32,
    /// Ticks an unrefreshed resident survives; a persistent one ignores the timer.
    pub lifetime: i32,
}

/// One live creature: the cell it stands in, how long it has gone unrefreshed, and whether
/// it is exempt from the timer — the same exemption a dropped item spells
/// `age == INFINITE_LIFETIME_AGE` (`items.rs:378,471`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resident {
    pub cell: u32,
    pub age: i32,
    pub persistent: bool,
}

/// What one tick moved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settled {
    pub spawns: u32,
    pub despawns: u32,
}

impl Settled {
    /// Nothing appeared and nothing vanished: the field is at its fixed point.
    #[inline(always)]
    pub fn at_rest(self) -> bool { self.spawns == 0 && self.despawns == 0 }
}

/// The timer's one question: an unrefreshed resident goes at `age >= lifetime`.
#[inline(always)]
pub fn expired(age: i32, lifetime: i32, persistent: bool) -> bool { !persistent && age >= lifetime }

/// The region's population, derived from the field that holds it.
#[inline(always)]
pub fn total(field: &[i32]) -> i32 { field.iter().sum() }

/// One `nextInt(bound)` the jar took, checked against the bound it drew in: a row writes `-` where a
/// path spends nothing, so every draw that does arrive is inside it.
#[inline(always)]
fn drew(drawn: i32, bound: i32) -> i32 {
    debug_assert!((0..bound).contains(&drawn), "a nextInt(bound) draw is inside its bound");
    drawn
}

/// One tick of the relaxation: the timer pass, then the attempt pass.
///
/// `field` is the state (`field[cell] >= 0`, the cell graph's counts). `residents[..live]`
/// are the live records, compacted to the front, in their old order. Returns the new live
/// count and what moved.
pub fn relax(
    field: &mut [i32],
    residents: &mut [Resident],
    live: usize,
    rule: Rule,
    mut valid: impl FnMut(u32) -> bool,
    mut draw: impl FnMut(u32) -> Option<u32>,
) -> (usize, Settled) {
    let mut out = Settled::default();
    let end = live.min(residents.len());
    // The timer pass: a survivor is written back in its old order, so the arena stays
    // compact and the field stays in step with it.
    let mut keep = 0usize;
    for read in 0..end {
        let mut r = residents[read];
        if !r.persistent {
            r.age += 1;
            if expired(r.age, rule.lifetime, r.persistent) {
                if let Some(count) = field.get_mut(r.cell as usize) { *count -= 1; }
                out.despawns += 1;
                continue;
            }
        }
        residents[keep] = r;
        keep += 1;
    }
    // The attempt pass: the cap and the arena are the only stops; a refused draw is spent.
    let mut held = total(field);
    for attempt in 0..rule.attempts {
        if keep == residents.len() || held >= rule.cap { break; }
        let Some(cell) = draw(attempt) else { continue };
        let Some(count) = field.get_mut(cell as usize) else { continue };
        if !valid(cell) { continue; }
        *count += 1;
        held += 1;
        residents[keep] = Resident { cell, age: 0, persistent: false };
        keep += 1;
        out.spawns += 1;
    }
    (keep, out)
}

// The natural cycle: `NaturalSpawner`'s numbers, the region's `Rule` per category. The cap is the
// attempt pass's bound — `relax` stops at `held >= cap`, the jar's `SpawnState.canSpawnForCategoryGlobal`
// at `count >= max * chunks / MAGIC_NUMBER` — and the despawn distances and the idle clock are the timer
// pass's inputs for a body the player has walked away from. `tests/data/spawn_cycle.tsv` is these rows
// as `ModelTable --spawn-cycle` reads them off the jar, the cap run on the jar's own `SpawnState`.

/// One `MobCategory` (`MobCategory.<clinit>`): its cap per loaded chunk, whether it is friendly and
/// persistent, the distance past which a body goes at once, the distance inside which its idle clock
/// rests, and whether `NaturalSpawner.SPAWNING_CATEGORIES` spawns it at all (`MISC`, whose cap is `-1`,
/// it does not).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Category {
    pub name: &'static str,
    pub max: i32,
    pub friendly: bool,
    pub persistent: bool,
    pub despawn: i32,
    pub no_despawn: i32,
    pub spawning: bool,
}

const fn category(name: &'static str, max: i32, friendly: bool, persistent: bool, despawn: i32) -> Category {
    Category { name, max, friendly, persistent, despawn, no_despawn: 32, spawning: max > 0 }
}

/// `MobCategory.values()`, in declaration order.
pub const CATEGORIES: [Category; 8] = [
    category("monster", 70, false, false, 128),
    category("creature", 10, true, true, 128),
    category("ambient", 15, true, false, 128),
    category("axolotls", 5, true, false, 128),
    category("underground_water_creature", 5, true, false, 128),
    category("water_creature", 5, true, false, 128),
    category("water_ambient", 20, true, false, 64),
    category("misc", -1, true, true, 128),
];

/// `NaturalSpawner`'s statics: the closest a spawn may be to a player, the chunk and block radius a
/// player loads spawning in, the square inscribed in it, and `(int) Math.pow(17, 2)`, the chunks one
/// player's square holds, which the cap divides by.
pub const MIN_SPAWN_DISTANCE: i32 = 24;
pub const SPAWN_DISTANCE_CHUNK: i32 = 8;
pub const SPAWN_DISTANCE_BLOCK: i32 = 128;
pub const INSCRIBED_SQUARE_SPAWN_DISTANCE_CHUNK: i32 = 5;
pub const MAGIC_NUMBER: i32 = 289;
/// `Mob.checkDespawn`: past `600` idle ticks a body between the two distances goes on one
/// `nextInt(800)` in its own random.
pub const NO_ACTION_TIME: i32 = 600;
pub const DESPAWN_CHANCE: i32 = 800;

impl Category {
    /// `SpawnState.canSpawnForCategoryGlobal`: the region's cap over `chunks` spawnable chunks, the
    /// bound `relax`'s attempt pass stops at (`Rule::cap`), integer division as the jar's `idiv`.
    #[inline(always)]
    pub const fn cap(self, chunks: i32) -> i32 { self.max * chunks / MAGIC_NUMBER }

    /// Whether the region still spawns this category with `count` of it alive.
    #[inline(always)]
    pub const fn spawns(self, chunks: i32, count: i32) -> bool { count < self.cap(chunks) }
}

// The sources: the four block entities whose server tick adds a body or spends a charge.
//
// `relax` is the field; these are what feed it. Four blocks, one shape each: a counter that fires, a
// bound the region may not pass, and draws in an order the jar fixed. The numbers are the 26.2
// server's (`META-INF/versions/26.2/server-26.2.jar`), read with `javap -p -c -constants`, and every
// offset below is a bytecode offset in that class; a witness states the draw and the answer, never a
// seed.
//
// The spawner is `relax`'s attempt pass with the counter in front of it (`attempts` = `spawnCount`,
// `cap` = `maxNearbyEntities`) and a box where `relax` has a cell; the hive is the timer pass with a
// bound of three, where the occupant's own clock is its release; the heart spends one protector and a
// ticker; the catalyst's cursor is the one thing here that moves — a random walk over the arena that
// carries a charge, which is why it is a cursor and not a field.

/// A boolean environment attribute read on a dimension's day timeline
/// (`data/minecraft/timeline/day.json`, `period_ticks` 24,000, `default_clock: overworld`): `on`
/// from a keyframe until the next one. Both attributes below default to `false`
/// (`EnvironmentAttributes.<clinit>`) and take the `or` modifier, so a dimension with no timeline
/// (`has_fixed_time`: the Nether, the End) reads `false` all day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// The keyframe the value turns `true` at, inclusive.
    pub from: i64,
    /// The keyframe it turns `false` at, exclusive.
    pub at: i64,
}

impl Window {
    /// Whether the attribute reads `true` at `day_time`, a tick of the day in `0..24,000`.
    #[inline(always)]
    pub const fn on(self, day_time: i64) -> bool { day_time >= self.from && day_time < self.at }
}

/// `gameplay/bees_stay_in_hive`, `data/minecraft/timeline/day.json`: `true` from 12,542 to 23,460 —
/// dusk to dawn, when a hive holds its bees (`BeehiveBlockEntity.releaseOccupant@1-29`).
pub const BEES_STAY_IN_HIVE: Window = Window { from: 12_542, at: 23_460 };

/// `gameplay/creaking_active`, same timeline: `true` from 12,600 to 23,401 — the night, when the
/// heart is `AWAKE` and keeps its creaking (`CreakingHeartBlockEntity.updateCreakingState@30-73`).
pub const CREAKING_ACTIVE: Window = Window { from: 12_600, at: 23_401 };

/// The seven numbers a fresh spawner carries, in the order `BaseSpawner.<init>@4-50` writes them: the
/// counter, the range it is re-rolled in, the attempts per pass, the bound on the box, the range a
/// player must be in, and the range the box spans.
pub const SPAWN_DELAY: i32 = 20;
pub const MIN_SPAWN_DELAY: i32 = 200;
pub const MAX_SPAWN_DELAY: i32 = 800;
pub const SPAWN_COUNT: i32 = 4;
pub const MAX_NEARBY_ENTITIES: i32 = 6;
pub const REQUIRED_PLAYER_RANGE: i32 = 16;
pub const SPAWN_RANGE: i32 = 4;

/// What one server tick does with the spawner's counter (`BaseSpawner.serverTick@0-48`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    /// `!isNearPlayer(level, pos) || !level.isSpawnerBlockEnabled()` (`@0-16`): nothing moves and no
    /// draw is taken — not the re-roll, not the box. The gate is a player within
    /// `requiredPlayerRange` of the block's centre and the `spawner_blocks_work` game rule.
    Idle,
    /// The counter still had ticks (`@31-48`): one fewer, and the pass waits.
    Counting(i32),
    /// The counter reached zero: the attempt pass runs this tick (`@49-736`).
    Attempt,
}

/// One tick of the counter. `fresh` is the value `delay()` writes when the counter still holds the
/// jar's `-1` marker (`@17-30`) — one `nextInt`, so `None` on every other tick, which keeps the draw
/// count in the signature instead of in a comment.
pub fn spawner_tick(delay: i32, near_player: bool, spawners_work: bool, fresh: Option<i32>) -> Tick {
    if !near_player || !spawners_work {
        debug_assert!(fresh.is_none(), "a gated tick takes no draw, not even the re-roll");
        return Tick::Idle;
    }
    debug_assert!(delay == -1 || fresh.is_none(), "only the -1 marker draws a re-roll");
    let delay = if delay == -1 { fresh.expect("the -1 marker is re-rolled by one nextInt") } else { delay };
    if delay > 0 { Tick::Counting(delay - 1) } else { Tick::Attempt }
}

/// The counter re-rolled: `BaseSpawner.delay@5-48`, `min + nextInt(max - min)` while `max > min` and
/// `min` itself otherwise — which takes no draw, so `draw` is `Option`.
pub fn spawn_delay(min: i32, max: i32, draw: Option<i32>) -> i32 {
    if max <= min {
        debug_assert!(draw.is_none(), "a max <= min re-roll takes no draw");
        return min;
    }
    min + drew(draw.expect("a max > min re-roll takes one nextInt(max - min)"), max - min)
}

/// Where an attempt lands when its spawn data carries no `Pos`: `BaseSpawner.lambda$serverTick$0@0-80`,
/// from five draws **in this order** — `x`'s two `nextDouble`s, then `nextInt(3)` for `y`, then `z`'s
/// two. `x = pos.x + (first - second) * spawnRange + 0.5`, `y = pos.y + nextInt(3) - 1`, `z` likewise.
pub fn spawn_box(pos: [i32; 3], spawn_range: i32, x: [f64; 2], up: i32, z: [f64; 2]) -> [f64; 3] {
    let span = spawn_range as f64;
    [
        pos[0] as f64 + (x[0] - x[1]) * span + 0.5,
        pos[1] as f64 + (up - 1) as f64,
        pos[2] as f64 + (z[0] - z[1]) * span + 0.5,
    ]
}

/// `BaseSpawner.serverTick@438-458`: the pass ends and the counter is re-rolled when the box already
/// holds `maxNearbyEntities` bodies of the spawn's exact class — `count >= max`, never `>`.
#[inline(always)]
pub const fn crowded(nearby: i32, max_nearby: i32) -> bool { nearby >= max_nearby }

/// `BaseSpawner.serverTick@459-488`: `snapTo(x, y, z, random.nextFloat() * 360.0F, 0.0F)`. The draw
/// comes **after** the crowd gate, so an attempt refused by the box spends none of it.
#[inline(always)]
pub fn spawn_yaw(draw: f32) -> f32 { draw * 360.0 }

/// `BeehiveBlockEntity.MAX_OCCUPANTS`, `MIN_OCCUPATION_TICKS_NECTAR` and
/// `MIN_OCCUPATION_TICKS_NECTARLESS` are constant fields, so there is no code to cite: three
/// occupants, and the two occupation timers.
pub const MAX_OCCUPANTS: usize = 3;
pub const MIN_OCCUPATION_TICKS_NECTAR: i32 = 2_400;
pub const MIN_OCCUPATION_TICKS_NECTARLESS: i32 = 600;

/// `BeeReleaseStatus`: what the release was asked for. Only `EMERGENCY` overrules the hive's two
/// doors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    /// The clock ran out on a bee without nectar.
    BeeReleased,
    /// The clock ran out on a bee carrying nectar: the honey level rises by one or two.
    HoneyDelivered,
    /// Fire, shears, a broken hive: the doors do not hold.
    Emergency,
}

/// `Occupant.of@75-90`: a bee with nectar is owed 2,400 ticks inside, one without 600.
#[inline(always)]
pub const fn occupation_ticks(has_nectar: bool) -> i32 { if has_nectar { MIN_OCCUPATION_TICKS_NECTAR } else { MIN_OCCUPATION_TICKS_NECTARLESS } }

/// `BeeData.tick@0-26`: the count steps first and the comparison is strict, so a 600-tick bee is due
/// on the tick its count becomes 601 — not 600.
#[inline(always)]
pub fn occupant_due(ticks_in_hive: i32, min_ticks: i32) -> (i32, bool) {
    let ticks = ticks_in_hive + 1;
    (ticks, ticks > min_ticks)
}

/// `releaseOccupant@0-89`: two doors before the body is made — the hive's attribute (at night a bee
/// stays in) and the front face's collision shape (a blocked exit) — and `EMERGENCY` walks through
/// both.
#[inline(always)]
pub const fn released(stay_in_hive: bool, blocked: bool, status: Release) -> bool { matches!(status, Release::Emergency) || !stay_in_hive && !blocked }

/// `releaseOccupant@268-355`: where the body appears. Along the hive's facing `d = blocked ? 0 :
/// 0.55 + bbWidth / 2` — the halving in `f32`, then widened — and it stands `bbHeight / 2` below the
/// block's centre.
pub fn release_pos(pos: [i32; 3], step: [i32; 3], blocked: bool, width: f32, height: f32) -> [f64; 3] {
    let d = if blocked { 0.0 } else { 0.55 + f64::from(width / 2.0) };
    [
        pos[0] as f64 + 0.5 + d * step[0] as f64,
        pos[1] as f64 + 0.5 - f64::from(height / 2.0),
        pos[2] as f64 + 0.5 + d * step[2] as f64,
    ]
}

/// `BeehiveBlockEntity.serverTick@14-39`: the hive's working sound on `nextDouble() < 0.005`, and
/// only on a hive that holds a bee — an empty hive takes no draw.
pub fn hive_work(occupants: usize, draw: Option<f64>) -> bool {
    debug_assert!(occupants > 0 || draw.is_none(), "an empty hive takes no draw");
    occupants > 0 && draw.expect("a hive with a bee in it takes one nextDouble") < 0.005
}

/// `releaseOccupant@124-155`: a released bee without a flower of its own takes the hive's on
/// `nextFloat() < 0.9F`. The draw is taken only when the hive knows a flower and the bee does not.
pub fn keeps_flower(hive_flower: bool, bee_flower: bool, draw: Option<f32>) -> bool {
    debug_assert!(hive_flower && !bee_flower || draw.is_none(), "no flower to give takes no draw");
    hive_flower && !bee_flower && draw.expect("a flower to give takes one nextFloat") < 0.9
}

/// `releaseOccupant@158-252`: only a nectar-delivering bee raises the honey level, and only on a hive
/// below 5 — so a full hive takes no draw. `nextInt(100) == 0` pays two levels, anything else one,
/// and a rise that would pass 5 pays one less.
pub fn honey_after(level: i32, draw: Option<i32>) -> i32 {
    debug_assert!(level < 5 || draw.is_none(), "a hive at 5 takes no draw");
    if level >= 5 { return level; }
    let drawn = drew(draw.expect("a hive below 5 takes one nextInt(100)"), 100);
    let mut rise = if drawn == 0 { 2 } else { 1 };
    if level + rise > 5 { rise -= 1; }
    level + rise
}

/// `addOccupant@0-13`: the hive holds three and refuses the fourth.
#[inline(always)]
pub const fn stores(occupants: usize) -> bool { occupants < MAX_OCCUPANTS }

/// `addOccupant@41-75`: the hive's saved flower is rewritten by a bee that has one when the hive has
/// none; when it has one, a coin decides, and the coin is drawn only then.
pub fn flower_taken(had_flower: bool, coin: Option<bool>) -> bool {
    debug_assert!(had_flower || coin.is_none(), "a hive with no flower takes no coin");
    !had_flower || coin.expect("a hive with a flower draws one nextBoolean")
}

/// `CreakingHeartBlockEntity`'s constant fields: how far a player is seen from, the distance a
/// creaking is too far at, and the ticker's two.
pub const PLAYER_DETECTION_RANGE: i32 = 32;
pub const DISTANCE_CREAKING_TOO_FAR: f64 = 34.0;
pub const UPDATE_TICKS: i32 = 20;
pub const UPDATE_TICKS_VARIANCE: i32 = 5;

/// `CreakingHeartState`: the attribute's answer on a heart that still has its logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heart {
    /// No pale-oak logs on both axis neighbours and no creaking to hold it
    /// (`updateCreakingState@0-29`); `CreakingHeartBlock.getTicker@0-36` gives such a heart no ticker
    /// at all, so it never reaches another tick of this file.
    Uprooted,
    /// `CREAKING_ACTIVE` reads `true` (`@30-53`): the night, when the protector is made and kept.
    Awake,
    /// The day: the protector is torn down and none is made.
    Dormant,
}

/// `updateCreakingState@0-73`: no logs and no protector uproots the heart; otherwise the attribute
/// picks the state.
#[inline(always)]
pub const fn heart_state(logs: bool, protector: bool, active: bool) -> Heart { if !logs && !protector { Heart::Uprooted } else if active { Heart::Awake } else { Heart::Dormant } }

/// `serverTick@216-260`: the ticker is stepped first and fires below zero, so a re-arm of 20 fires on
/// the 21st tick; the re-arm is `20 + nextInt(5)`, one draw, `None` while the ticker still counts.
pub fn heart_ticker(ticker: i32, draw: Option<i32>) -> (i32, bool) {
    let ticker = ticker - 1;
    if ticker >= 0 {
        debug_assert!(draw.is_none(), "a ticker still counting takes no draw");
        return (ticker, false);
    }
    let drawn = drew(draw.expect("a spent ticker re-arms on one nextInt(5)"), UPDATE_TICKS_VARIANCE);
    (UPDATE_TICKS + drawn, true)
}

/// `serverTick@333-377`: the protector stands while the attribute reads active, it is not persistent,
/// it is no more than 34 blocks off, and it is not holding a player.
#[inline(always)]
pub const fn protector_stays(active: bool, persistence: bool, distance: f64, holding: bool) -> bool {
    active && !persistence && distance <= DISTANCE_CREAKING_TOO_FAR && !holding
}

/// `serverTick@386-449`: a protector is made on an `AWAKE` heart only, with monsters spawning, off
/// peaceful, and a player within 32 blocks (`getNearestPlayer(x, y, z, 32.0, false)`).
#[inline(always)]
pub const fn protector_spawns(awake: bool, spawning_monsters: bool, peaceful: bool, player_near: bool) -> bool {
    awake && spawning_monsters && !peaceful && player_near
}

/// `computeAnalogOutputSignal@0-49`: `15 - floor(clamp(d, 0, 32) / 32 * 15.0)`, so the signal falls a
/// step every 2.13 blocks and pins at 0 from 32 out.
pub fn heart_signal(distance: f64) -> i32 {
    let reach = PLAYER_DETECTION_RANGE as f64;
    15 - math::floor(distance.clamp(0.0, reach) / reach * 15.0)
}

/// `creakingHurt@66-107`: `nextIntBetweenInclusive(2, 3)` resin clumps, which is `nextInt(2) + 2` —
/// one draw, and each clump its own depth-2 walk over at most 64 cells (`spreadResin@0-52`).
#[inline(always)]
pub const fn resin_calls(draw: i32) -> i32 { 2 + draw }

/// `SculkSpreader`'s constant fields: the charge ceiling, the cursor ceiling, the radius the decay is
/// measured against, and the bound of the growth's kind draw.
pub const MAX_CHARGE: i32 = 1_000;
pub const MAX_CURSORS: usize = 32;
pub const MAX_GROWTH_RATE_RADIUS: i32 = 24;
pub const SHRIEKER_PLACEMENT_RATE: i32 = 11;

/// The four numbers a spreader is built with (`SculkSpreader.createLevelSpreader@0-17`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spreader {
    /// `growthSpawnCost`: the charge a growth costs, and the bound of its `nextInt`.
    pub spawn_cost: i32,
    /// `noGrowthRadius`: inside it a growth is never placed and a level of charge is lost instead.
    pub no_growth_radius: i32,
    /// `chargeDecayRate`: one `nextInt` of this, and a zero halves the charge.
    pub decay_rate: i32,
    /// `additionalDecayRate`: the second gate, on the branch that places no growth.
    pub additional_decay_rate: i32,
}

/// `createLevelSpreader@0-17`: the catalyst's, `(false, #sculk_replaceable, 10, 4, 10, 5)`.
pub const LEVEL_SPREADER: Spreader =
    Spreader { spawn_cost: 10, no_growth_radius: 4, decay_rate: 10, additional_decay_rate: 5 };

/// `createWorldGenSpreader@0-17`: the world generator's, `(true, #sculk_replaceable_world_gen, 50, 1,
/// 5, 10)` — its shriekers can summon.
pub const WORLD_GEN_SPREADER: Spreader =
    Spreader { spawn_cost: 50, no_growth_radius: 1, decay_rate: 5, additional_decay_rate: 10 };

/// `addCursors@0-32` with `addCursor@0-26`: the charge is spent in chunks of at most 1,000, one
/// cursor each, of which 32 are kept — the rest are built and dropped, so the charge drains either
/// way. Returns the cursors added and the charge the last of them carries.
pub fn split_charge(charge: i32) -> (usize, i32) {
    let (mut left, mut added, mut last) = (charge, 0usize, 0i32);
    while left > 0 {
        let chunk = left.min(MAX_CHARGE);
        if added < MAX_CURSORS {
            added += 1;
            last = chunk;
        }
        left -= chunk;
    }
    (added, last)
}

/// `SculkBlock.getDecayPenalty@0-59`: `f = Mth.square((float) sqrt(distance_sqr) - noGrowthRadius)`,
/// `g = Mth.square(24 - noGrowthRadius)`, `h = min(1.0F, f / g)`, and `max(1, (int)(charge * h *
/// 0.5F))` — at least one level, so even a far cursor pays.
pub fn decay_penalty(charge: i32, distance_sqr: f64, no_growth_radius: i32) -> i32 {
    let apart = distance_sqr.sqrt() as f32 - no_growth_radius as f32;
    let f = apart * apart;
    let g = (MAX_GROWTH_RATE_RADIUS - no_growth_radius) * (MAX_GROWTH_RATE_RADIUS - no_growth_radius);
    let h = 1.0f32.min(f / g as f32);
    ((charge as f32 * h * 0.5) as i32).max(1)
}

/// What one cursor's charge became (`SculkBlock.attemptUseCharge@0-191`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Used {
    /// The charge the cursor still carries.
    pub left: i32,
    /// The cursor placed a growth above itself this tick.
    pub grew: bool,
}

/// `SculkBlock.attemptUseCharge@0-191`: the charge's arithmetic with its three draws in the jar's
/// order — `nextInt(chargeDecayRate)` while the charge is not zero, then
/// `nextInt(additionalDecayRate)` on the branch that places no growth, then
/// `nextInt(growthSpawnCost)` on the branch that may. `near` is `closerThan(centre, noGrowthRadius)`
/// and `can_place` a growth above; `distance_sqr` is the cursor's distance to the centre that
/// `decay_penalty` reads. A refused growth still costs the full `growthSpawnCost`.
pub fn growth_charge(
    spreader: Spreader,
    charge: i32,
    near: bool,
    can_place: bool,
    distance_sqr: f64,
    decay: Option<i32>,
    additional: Option<i32>,
    spawn: Option<i32>,
) -> Used {
    if charge == 0 {
        debug_assert!(decay.is_none() && spawn.is_none(), "an empty charge draws nothing at all");
        return Used { left: 0, grew: false };
    }
    let drawn = drew(decay.expect("a charge that is not zero draws nextInt(chargeDecayRate)"), spreader.decay_rate);
    if drawn != 0 {
        return Used { left: charge, grew: false };
    }
    if near || !can_place {
        let drawn = drew(additional.expect("the decay branch draws nextInt(additionalDecayRate)"), spreader.additional_decay_rate);
        if drawn != 0 {
            return Used { left: charge, grew: false };
        }
        let penalty = if near { 1 } else { decay_penalty(charge, distance_sqr, spreader.no_growth_radius) };
        return Used { left: charge - penalty, grew: false };
    }
    let cost = spreader.spawn_cost;
    let drawn = drew(spawn.expect("the growth branch draws nextInt(growthSpawnCost)"), cost);
    Used { left: (charge - cost).max(0), grew: drawn < charge }
}

/// What a placed charge puts above itself (`SculkBlock.getRandomGrowthState@0-84`): one draw of
/// `SHRIEKER_PLACEMENT_RATE`, zero being the shrieker — whose `CAN_SUMMON` is the spreader's own
/// flag — and anything else the sensor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Growth {
    Sensor,
    Shrieker { can_summon: bool },
}

pub fn growth(draw: i32, world_generation: bool) -> Growth {
    if drew(draw, SHRIEKER_PLACEMENT_RATE) == 0 { Growth::Shrieker { can_summon: world_generation } } else { Growth::Sensor }
}

/// `SculkVeinBlock.attemptUseCharge@0-61`: a scatter that placed a sculk costs one level and takes no
/// draw; otherwise `nextInt(chargeDecayRate) == 0` halves the charge (`Mth.floor(charge * 0.5F)`) and
/// anything else keeps all of it.
pub fn vein_charge(charge: i32, scatter: bool, placed: bool, rate: i32, draw: Option<i32>) -> i32 {
    if scatter && placed {
        debug_assert!(draw.is_none(), "a placed sculk takes no draw");
        return charge - 1;
    }
    let drawn = drew(draw.expect("the decay branch draws nextInt(chargeDecayRate)"), rate);
    if drawn == 0 { math::floor_f32(charge as f32 * 0.5) } else { charge }
}

/// `CatalystListener.bloom@76-102`: the bloom's one draw is its pitch, `0.6F + nextFloat() * 0.4F` —
/// the pulse and its 8-tick scheduled tick are the block's and draw nothing.
#[inline(always)]
pub fn bloom_pitch(draw: f32) -> f32 { 0.6 + draw * 0.4 }

/// `SculkSpreader.updateCursors@349-395`: the level event's data is `(1 + (int)(log1p(charge) /
/// 2.3F)) << 6` plus the packed faces, so a cursor's strength is the high bits and its faces the low
/// six.
pub fn pulse_data(charge: i32, faces: u8) -> i32 {
    let strength = 1 + (f64::from(charge).ln_1p() / f64::from(2.3f32)) as i32;
    (strength << 6) + i32::from(faces)
}

// =========================================================== the bodies the field never counts
//
// The remaining kinds of 26.2: a marker, an interaction box, a display and its three subclasses, an
// ominous item spawner, a copper golem with its brain's transport, a mannequin, a leash, and the lines
// the two golems and the villager still owe. None of them is a population — they carry a cell and no
// count — so this is not `relax`; it is the answers `Entity` gives a body that never moves, the clocks
// those bodies carry, and the one spring in the game. Every number is a bytecode row of `server-26.2`; a
// witness states the draw and the answer, never a seed.

/// `PushReaction`, the two answers these kinds give a piston.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piston { Ignore, Normal }

/// The questions the server asks a body it never ticks. `no_physics` is `noPhysics = true` in every
/// `<init>`; the rest is one override each, and a missing override is the base class's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inert {
    pub no_physics: bool,
    /// `isPickable`: whether a ray hits the body at all.
    pub pickable: bool,
    /// `hurtServer`: false for all four, so no damage source reaches them.
    pub damageable: bool,
    /// `isIgnoringBlockTriggers`: a tripwire, a sculk sensor and a plate look past them.
    pub ignores_triggers: bool,
    pub piston: Piston,
    /// `couldAcceptPassenger` — true by the base class, false where the kind overrides it. The body's own
    /// `canAddPassenger` admits a rider only while it carries none.
    pub carries: bool,
}

/// `Marker`: `noPhysics@6-8`, no `isPickable` override, `hurtServer@0-1`, `isIgnoringBlockTriggers@0-1`,
/// `getPistonPushReaction@0-3`, both passenger gates false — and `getAddEntityPacket@0-9` throws
/// `"Markers should never be sent"`, so no client ever holds one.
pub const MARKER: Inert = Inert {
    no_physics: true, pickable: false, damageable: false, ignores_triggers: true,
    piston: Piston::Ignore, carries: false,
};
/// `Interaction`: `isPickable@0-1` is its one difference — a click lands on the box — and it keeps the
/// base's passenger rules.
pub const INTERACTION: Inert = Inert { pickable: true, ..MARKER };
/// `Display`, and `BlockDisplay`/`ItemDisplay`/`TextDisplay` with it (synced data only): `hurtServer@0-1`,
/// `getPistonPushReaction@0-3`, `isIgnoringBlockTriggers@0-1`, no `isPickable` and no passenger override,
/// so a display carries one rider because the base does.
pub const DISPLAY: Inert = Inert { carries: true, ..MARKER };
/// `OminousItemSpawner`: the three refusals of `@276-404`, the two passenger overrides, the base packet.
pub const OMINOUS_ITEM_SPAWNER: Inert = MARKER;

/// `Interaction.DEFAULT_WIDTH`, `DEFAULT_HEIGHT` and `DEFAULT_RESPONSE`; its five NBT keys are `width`,
/// `height`, `attack`, `interaction` and `response`.
pub const INTERACTION_WIDTH: f32 = 1.0;
pub const INTERACTION_HEIGHT: f32 = 1.0;
pub const INTERACTION_RESPONSE: bool = false;

/// `readAdditionalSaveData@0-91`: the saved size, defaulted field by field, then `setBoundingBox` — the box
/// follows the synced size and not the other way round.
#[inline(always)]
pub fn interaction_size(width: Option<f32>, height: Option<f32>) -> (f32, f32) { (width.unwrap_or(INTERACTION_WIDTH), height.unwrap_or(INTERACTION_HEIGHT)) }
/// `getDimensions@0-11` with `makeBoundingBox(vec)@0-8`: `scalable(width, height)` about the feet, the
/// halving done in `f32` before it is widened.
pub fn interaction_box(pos: Vec3, width: f32, height: f32) -> Aabb { Aabb::from_bottom(pos, width, height) }

/// What a click on an interaction box answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click { Consume, Success }
/// `interact@0-52`: the client mirrors the `response` flag, the server records the player and the game time
/// and consumes the click either way.
#[inline(always)]
pub const fn interaction_click(response: bool, client: bool) -> Click { if client && response { Click::Success } else { Click::Consume } }
/// `skipAttackInteraction@64-72`: the swing is recorded and `!response` is the answer, so a `response` box
/// lets the swing through to whatever is behind it.
#[inline(always)]
pub const fn interaction_attacked(response: bool) -> bool { !response }

/// `Display.defineSynchedData@0-200`'s defaults: three clocks, four numbers, two triples and two "no
/// override" markers (`-1` is not a colour).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayData {
    pub pos_rot_duration: i32, pub transform_start_delta: i32, pub transform_duration: i32,
    pub translate: [f32; 3], pub scale: [f32; 3], pub view_range: f32,
    pub shadow_radius: f32, pub shadow_strength: f32, pub width: f32, pub height: f32,
    pub brightness: i32, pub glow: i32,
}
impl Default for DisplayData {
    fn default() -> Self {
        Self {
            pos_rot_duration: 0, transform_start_delta: 0, transform_duration: 0,
            translate: [0.0; 3], scale: [1.0; 3], view_range: DISPLAY_VIEW_RANGE, shadow_radius: 0.0,
            shadow_strength: DISPLAY_SHADOW_STRENGTH, width: 0.0, height: 0.0, brightness: -1, glow: -1,
        }
    }
}

pub const DISPLAY_VIEW_RANGE: f32 = 1.0;
pub const DISPLAY_SHADOW_STRENGTH: f32 = 1.0;
/// `readAdditionalSaveData@63-71`: `Mth.clamp(v, 0, 59)` on the way in.
pub const DISPLAY_TELEPORT_MAX: i32 = 59;
/// `TextDisplay.defineSynchedData`: line width 200, background `0x40000000`, opacity `-1`, no style flags —
/// the four rows that are data and never a clock.
pub const TEXT_DISPLAY_LINE_WIDTH: i32 = 200;
pub const TEXT_DISPLAY_BACKGROUND: i32 = 0x4000_0000;
pub const TEXT_DISPLAY_OPACITY: i32 = -1;

/// `readAdditionalSaveData@52-71`: a saved 60 is a 59-tick glide.
#[inline(always)]
pub const fn teleport_duration(saved: i32) -> i32 { if saved < 0 { 0 } else if saved > DISPLAY_TELEPORT_MAX { DISPLAY_TELEPORT_MAX } else { saved } }
/// `updateCulling@11-28`: culling is off unless a width *and* a height are known — a zero on either axis
/// turns it off, because both branches of the bytecode fall through to the same `true`.
#[inline(always)]
pub const fn culled(width: f32, height: f32) -> bool { width != 0.0 && height != 0.0 }
/// `updateCulling@31-88`: `f = width / 2`, then `(x ± f, y .. y + height, z ± f)` about the feet — the box a
/// display is culled by, not one it collides with.
pub fn cull_box(pos: Vec3, width: f32, height: f32) -> Aabb { Aabb::from_bottom(pos, width, height) }
/// `calculateInterpolationProgress@0-51` (the render's): a duration of zero or less is finished by
/// definition; anything else is `(tickCount − start + partial) / duration` clamped to `0..=1`.
pub fn interpolation_progress(duration: i32, start_tick: i64, tick_count: i64, partial: f32) -> f32 {
    if duration <= 0 { return 1.0; }
    let elapsed = (tick_count - start_tick) as f32 + partial;
    (elapsed / duration as f32).clamp(0.0, 1.0)
}

/// `OminousItemSpawner.SPAWN_ITEM_DELAY_MIN`, `SPAWN_ITEM_DELAY_MAX`, `TICKS_BEFORE_ABOUT_TO_SPAWN_SOUND`;
/// the NBT key is `spawn_item_after_ticks`, a `long`.
pub const SPAWN_ITEM_DELAY_MIN: i32 = 60;
pub const SPAWN_ITEM_DELAY_MAX: i32 = 120;
pub const SPAWN_ITEM_SOUND_LEAD: i64 = 36;

/// `create(level, stack)@12-27`: one `nextIntBetweenInclusive(60, 120)` — `60 + nextInt(61)` — kept in a
/// `long`, so the spawn is a tick the world's clock passes and never a count.
pub fn spawn_item_after(draw: i32) -> i64 {
    i64::from(SPAWN_ITEM_DELAY_MIN + drew(draw, SPAWN_ITEM_DELAY_MAX - SPAWN_ITEM_DELAY_MIN + 1))
}
/// What one server tick of the spawner did (`tickServer@0-54`). The sound is an equality and the spawn a
/// `>=`, so a tick that skips the equality still spawns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ominous { pub about_to_spawn: bool, pub spawns: bool }
pub fn ominous_tick(tick_count: i64, spawn_after: i64) -> Ominous {
    Ominous {
        about_to_spawn: tick_count == spawn_after - SPAWN_ITEM_SOUND_LEAD,
        spawns: tick_count >= spawn_after,
    }
}

// ------------------------------------------------------------------------------- CopperGolem
//
// Three rules and a clock: the oxidation step, the two tools that stop or unwind it, and the transport
// state machine its brain runs. All three are data, so the golem's law is arithmetic over them.

/// `WeatheringCopper$WeatherState`, the four steps. `next` pins at `OXIDIZED` and `previous` at
/// `UNAFFECTED`, and the golem's own guards (`!oxidized` before a step, `state != UNAFFECTED` before a
/// scrape) keep both pins out of reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weather { Unaffected, Exposed, Weathered, Oxidized }

impl Weather {
    /// The four steps in the order the jar's `WeatherState` declares them: `next` and `previous` are
    /// this one ladder read forward and back, so a fifth step would be one row here.
    const LADDER: [Weather; 4] = [Weather::Unaffected, Weather::Exposed, Weather::Weathered, Weather::Oxidized];

    pub const fn next(self) -> Self {
        if self as usize >= 3 { Weather::Oxidized } else { Weather::LADDER[self as usize + 1] }
    }
    pub const fn previous(self) -> Self { Weather::LADDER[(self as usize).saturating_sub(1)] }
    #[inline(always)]
    pub const fn oxidized(self) -> bool { matches!(self, Weather::Oxidized) }
}

pub const WEATHERING_TICK_FROM: i64 = 504_000;
pub const WEATHERING_TICK_TO: i64 = 552_000;
/// `TURN_TO_STATUE_CHANCE`, rolled `nextFloat() <= 0.0058F` — an inclusive bound.
pub const TURN_TO_STATUE_CHANCE: f32 = 0.0058;
/// The two sentinels of `nextWeatheringTick`: `-2` is waxed, where `@0-11` returns at once, and `-1` is
/// unwaxed with the clock unarmed, which takes one roll to arm.
pub const COPPER_WAXED: i64 = -2;
pub const COPPER_UNARMED: i64 = -1;
pub const COPPER_GOLEM_HEALTH: f32 = 12.0;
/// `0.20000000298023224d` is `0.2f` widened, so the row keeps the narrowing.
pub const COPPER_GOLEM_SPEED: f64 = 0.2f32 as f64;
pub const COPPER_GOLEM_STEP: f64 = 1.0;
/// `mobInteract@130-345`'s three level events: wax on, wax off, one oxidation step back.
pub const WAX_EVENT: i32 = 3003;
pub const SCRAPE_WAX_EVENT: i32 = 3004;
pub const SCRAPE_OXIDATION_EVENT: i32 = 3005;

/// What one server tick of the weathering left, and whether the statue replaced the golem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weathering { pub next_tick: i64, pub state: Weather, pub to_statue: bool }

/// `nextIntBetweenInclusive(504000, 552000)` widened: the tick the next step is owed at, from the old one.
fn weathering_span(draw: i32) -> i64 {
    WEATHERING_TICK_FROM + i64::from(drew(draw, (WEATHERING_TICK_TO - WEATHERING_TICK_FROM + 1) as i32))
}
/// `updateWeathering@0-154`. A waxed golem draws nothing and an unarmed one draws its first span; a due clock
/// steps the state, the step to `OXIDIZED` writing `0` — the statue clock — instead of another span. The statue
/// is rolled only on a golem that was **already** oxidized when the tick began (`iload 6` is the pre-step flag).
pub fn weathering(
    next_tick: i64, state: Weather, now: i64, air: bool, draw: Option<i32>, statue: Option<f32>,
) -> Weathering {
    if next_tick == COPPER_WAXED {
        debug_assert!(draw.is_none() && statue.is_none(), "a waxed golem takes no draw");
        return Weathering { next_tick, state, to_statue: false };
    }
    if next_tick == COPPER_UNARMED {
        debug_assert!(statue.is_none(), "an unarmed golem rolls no statue");
        let armed = now + weathering_span(draw.expect("an unarmed clock rolls one nextInt(48,001)"));
        return Weathering { next_tick: armed, state, to_statue: false };
    }
    let was_oxidized = state.oxidized();
    let mut out = Weathering { next_tick, state, to_statue: false };
    if now >= next_tick && !was_oxidized {
        let stepped = state.next();
        out.state = stepped;
        out.next_tick = if stepped.oxidized() {
            0
        } else {
            next_tick + weathering_span(draw.expect("a due step rolls one nextInt(48,001)"))
        };
    }
    if was_oxidized {
        debug_assert!(air || statue.is_none(), "an airless cell takes no statue draw");
        out.to_statue = air && statue.expect("an oxidized golem in air rolls nextFloat") <= TURN_TO_STATUE_CHANCE;
    } else {
        debug_assert!(statue.is_none(), "the statue is rolled on an oxidized golem only");
    }
    out
}

/// The three answers `mobInteract@130-345` gives a held stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopperUse { Honeycomb, Axe, Other }
/// What a click with a tool left behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Worn { pub next_tick: i64, pub state: Weather, pub event: i32 }
/// `mobInteract@130-345`, in the jar's order: honeycomb waxes only what is not already waxed, an axe takes
/// wax off a waxed golem without touching its state, and an axe on any non-`UNAFFECTED` golem steps the state
/// back and re-arms the clock. `None` is "ask the golem's own rules" — `super.mobInteract`.
pub fn copper_use(held: CopperUse, next_tick: i64, state: Weather) -> Option<Worn> {
    if held == CopperUse::Honeycomb && next_tick != COPPER_WAXED {
        return Some(Worn { next_tick: COPPER_WAXED, state, event: WAX_EVENT });
    }
    if held == CopperUse::Axe && next_tick == COPPER_WAXED {
        return Some(Worn { next_tick: COPPER_UNARMED, state, event: SCRAPE_WAX_EVENT });
    }
    if held == CopperUse::Axe && state != Weather::Unaffected {
        return Some(Worn { next_tick: COPPER_UNARMED, state: state.previous(), event: SCRAPE_OXIDATION_EVENT });
    }
    None
}

/// `TransportItemsBetweenContainers`' constants: the interaction's length, the memory of a visited cell, the
/// pickup cap, the two ceilings on remembered cells, the idle cooldown, the four distances, and the box
/// `CopperGolemAi.initIdleActivity@4-31` builds the behaviour with.
pub const TARGET_INTERACTION_TIME: i32 = 60;
pub const VISITED_POSITIONS_MEMORY_TIME: i64 = 6_000;
pub const TRANSPORTED_ITEM_MAX_STACK_SIZE: i32 = 16;
pub const MAX_VISITED_POSITIONS: usize = 10;
pub const MAX_UNREACHABLE_POSITIONS: usize = 50;
pub const PASSENGER_MOB_TARGET_SEARCH_DISTANCE: i32 = 1;
pub const IDLE_COOLDOWN: i32 = 140;
pub const QUEUE_DISTANCE: f64 = 3.0;
pub const INTERACT_DISTANCE: f64 = 0.5;
pub const INTERACT_PATH_END_DISTANCE: f64 = 1.0;
pub const CONTINUE_INTERACTION_DISTANCE: f64 = 2.0;
pub const TRANSPORT_SEARCH: [i32; 3] = [32, 8, 32];

/// `isPickingUpItems@0-7`: an empty main hand is going out to fetch, and `isWantedBlock@0-30` takes the source
/// block (a copper chest) for such a golem and the destination (a chest) for a carrying one.
#[inline(always)]
pub const fn picking_up(hand_empty: bool) -> bool { hand_empty }
#[inline(always)]
pub const fn wanted(hand_empty: bool, source: bool, destination: bool) -> bool { if hand_empty { source } else { destination } }
/// `getInteractionRange@0-14`: a golem whose path is done reaches a block further than one still walking, and
/// only the first range starts the interaction.
#[inline(always)]
pub const fn interaction_range(finished_path: bool) -> f64 { if finished_path { INTERACT_PATH_END_DISTANCE } else { INTERACT_DISTANCE } }
/// `onReachedTarget@42-88`: the counter steps first and the comparison is `>=`, so the 60th tick after
/// arrival acts.
#[inline(always)]
pub const fn reached_target(ticks_since_reaching: i32) -> bool {
    ticks_since_reaching >= TARGET_INTERACTION_TIME
}
/// `pickupItemFromContainer@29-55`: `min(count, 16)` out of the first non-empty slot.
#[inline(always)]
pub const fn pickup_count(count: i32) -> i32 { if count < TRANSPORTED_ITEM_MAX_STACK_SIZE { count } else { TRANSPORTED_ITEM_MAX_STACK_SIZE } }
/// What one `putDownItem` moved: the slot's new count and what stayed in the hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Portion { pub slot: i32, pub hand: i32 }
/// `addItemsToContainer@60-146`: a matching slot takes `min(capacity − slot, carried)`, keeps the sum and leaves
/// the rest in the hand. The dump's `slot.setCount(slot + hand)`/`hand.setCount(moved)` pair reads as an
/// operand-order slip; this is the reading that conserves the count.
#[inline(always)]
pub const fn place_count(max_stack: i32, slot: i32, hand: i32) -> Portion {
    let capacity = max_stack - slot;
    let moved = if capacity < hand { capacity } else { hand };
    Portion { slot: slot + moved, hand: hand - moved }
}
/// `setVisitedBlockPos@35-50`: the eleventh visited cell is one too many and starts the cooldown;
/// `markVisitedBlockPosAsUnreachable@68-83` says the same of the 51st unreachable one.
#[inline(always)]
pub const fn visited_over(visited: usize) -> bool { visited > MAX_VISITED_POSITIONS }
#[inline(always)]
pub const fn unreachable_over(unreachable: usize) -> bool { unreachable > MAX_UNREACHABLE_POSITIONS }
/// `getHorizontalSearchDistance@0-15` and `getVerticalSearchDistance@0-15`: a ridden golem searches one block
/// around itself, whatever it was built with.
#[inline(always)]
pub const fn search_distance(passenger: bool, configured: i32) -> i32 { if passenger { PASSENGER_MOB_TARGET_SEARCH_DISTANCE } else { configured } }
/// `matchesGettingItemsRequirement@0-14` and `matchesLeavingItemsRequirement@0-22`: anything in the container is
/// worth the walk when fetching, and an empty one takes anything when carrying — a stocked one only the hand's
/// own item.
#[inline(always)]
pub const fn gets_from(container_empty: bool) -> bool { !container_empty }
#[inline(always)]
pub const fn leaves_to(container_empty: bool, has_matching: bool) -> bool { container_empty || has_matching }

// ---------------------------------------------------------------------------------- Mannequin
//
// An avatar with nothing behind it: a pose, a hidden-layer byte, a main hand and a profile. Every row is a
// table lookup, and the only law is which pose answers which box.

/// The three numbers a pose answers (`EntityDimensions`: width, height, eye height).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size { pub width: f32, pub height: f32, pub eye: f32 }
/// `Pose`: the seven `Avatar.POSES` holds a box for — the five a mannequin may save, and the two only a living
/// body reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose { Standing, Sleeping, FallFlying, Swimming, SpinAttack, Crouching, Dying }
/// `Avatar.<clinit>@21-177`, with `LivingEntity.SLEEPING_DIMENSIONS` for the one row outside the avatar:
/// `STANDING` is `scalable(0.6, 1.8)` with a 1.62 eye, `SLEEPING` `fixed(0.2, 0.2)` with a 0.2 eye, the three
/// 0.6-cubes a 0.4 eye, the crouch 1.5 high with a 1.27 eye, and `DYING` the standing eye on a 0.2 box.
pub const fn pose_size(pose: Pose) -> Size {
    match pose {
        Pose::Standing => Size { width: 0.6, height: 1.8, eye: 1.62 },
        Pose::Sleeping => Size { width: 0.2, height: 0.2, eye: 0.2 },
        Pose::Dying => Size { width: 0.2, height: 0.2, eye: 1.62 },
        Pose::FallFlying | Pose::Swimming | Pose::SpinAttack => Size { width: 0.6, height: 0.6, eye: 0.4 },
        Pose::Crouching => Size { width: 0.6, height: 1.5, eye: 1.27 },
    }
}

/// `Avatar.DEFAULT_VEHICLE_ATTACHMENT`: where a rider sits, as a fraction of the pose's box.
pub const DEFAULT_VEHICLE_ATTACHMENT: [f64; 3] = [0.0, 0.6, 0.0];
/// `Mannequin.VALID_POSES@<clinit>64-82`: the five a saved mannequin may name. Anything else fails the codec,
/// which is why [`saved_pose`] is total.
pub const VALID_POSES: [Pose; 5] =
    [Pose::Standing, Pose::Crouching, Pose::Swimming, Pose::FallFlying, Pose::Sleeping];
/// `readAdditionalSaveData@94-97`: a pose outside the five never loads, so `STANDING` is what the field holds.
#[inline(always)]
pub fn saved_pose(pose: Option<Pose>) -> Pose { pose.filter(|p| VALID_POSES.contains(p)).unwrap_or(Pose::Standing) }

/// `Mannequin.DEFAULT_DESCRIPTION@<clinit>133-139`, the right hand `Avatar.DEFAULT_MAIN_HAND@<clinit>0-3` names,
/// and `ALL_LAYERS@<clinit>33-61` — the `or` of every `PlayerModelPart.getMask`, every bit of the byte.
pub const DEFAULT_DESCRIPTION: &str = "entity.minecraft.mannequin.label";
pub const DEFAULT_MAIN_HAND_RIGHT: bool = true;
pub const ALL_LAYERS: u8 = 0xff;
/// `Avatar.isModelPartShown@0-33`: a customisation byte *shows* the parts it names; `Mannequin.lambda$static$6`
/// reads a mannequin's own byte the other way, so `hidden & mask == 0` is the same part shown. The saved list
/// folds into that byte with `lambda$static$4`, `all & ~parts`.
#[inline(always)]
pub const fn avatar_shows(customisation: u8, mask: u8) -> bool { customisation & mask == mask }
#[inline(always)]
pub const fn mannequin_shows(hidden: u8, mask: u8) -> bool { hidden & mask == 0 }
#[inline(always)]
pub const fn hidden_layers(named_parts: u8) -> u8 { ALL_LAYERS & !named_parts }
/// `isImmobile@0-19` and `isEffectiveAi@0-19`: the immovable flag wins over both.
#[inline(always)]
pub const fn immobile(immovable: bool, base: bool) -> bool { immovable || base }
#[inline(always)]
pub const fn effective_ai(immovable: bool, base: bool) -> bool { !immovable && base }
/// `addAdditionalSaveData@86-126`: `(hide_description, description)`. The flag is the default's own spelling, so
/// a mannequin that was never named costs one boolean and no string.
pub fn description_saved(description: &'static str) -> (bool, Option<&'static str>) { if description == DEFAULT_DESCRIPTION { (true, None) } else { (false, Some(description)) } }

// ------------------------------------------------------------------------------------ Leash
//
// The one spring in the game: a distance, two thresholds and a damped force. A knot is a fence with a lead on
// it and its box is `world_entities.rs`'s; what is here is where the force points, how much of it the body
// keeps, and the yaw it spins.

/// `Leashable.LEASH_TOO_FAR_DIST`, `LEASH_ELASTIC_DIST` and `MAXIMUM_ALLOWED_LEASHED_DIST`, then the spring's
/// four constants: the torque gain, the stiffness, the damping of a force the body already moves along, and the
/// quarter the four-point leash keeps.
pub const LEASH_TOO_FAR_DIST: f64 = 12.0;
pub const LEASH_ELASTIC_DIST: f64 = 6.0;
pub const MAXIMUM_ALLOWED_LEASHED_DIST: f64 = 16.0;
pub const TORSIONAL_ELASTICITY: f64 = 10.0;
pub const STIFFNESS: f64 = 0.11;
pub const SPRING_DAMPING: f64 = 0.3;
pub const QUAD_SHARE: f64 = 0.25;
/// `Leashable.<clinit>@0-124`: the elasticity is axis-specific — a leash pulls a body sideways and up far less
/// than along its own attempt — and the three attachment sets.
pub const AXIS_SPECIFIC_ELASTICITY: Vec3 = Vec3::new(0.8, 0.2, 0.8);
pub const ENTITY_ATTACHMENT_POINT: Vec3 = Vec3::new(0.0, 0.5, 0.5);
pub const LEASHER_ATTACHMENT_POINT: Vec3 = Vec3::new(0.0, 0.5, 0.0);
pub const SHARED_QUAD_ATTACHMENT_POINTS: [Vec3; 4] = [
    Vec3::new(-0.5, 0.5, 0.5),
    Vec3::new(-0.5, 0.5, -0.5),
    Vec3::new(0.5, 0.5, -0.5),
    Vec3::new(0.5, 0.5, 0.5),
];

/// The dot the spring's damping reads.
fn dot(a: Vec3, b: Vec3) -> f64 { a.x * b.x + a.y * b.y + a.z * b.z }
/// `leashDistanceTo@0-20`: between the two boxes' centres, not their feet.
pub fn leash_distance(a: Aabb, b: Aabb) -> f64 {
    let centre = |b: Aabb| Vec3::new((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0, (b.min.z + b.max.z) / 2.0);
    centre(a).minus(centre(b)).length_sqr().sqrt()
}
/// `canHaveALeashAttachedTo@0-32`: never itself, never past the snap distance, and only if the body still has
/// room for a leash.
#[inline(always)]
pub const fn can_attach_to(same: bool, distance: f64, can_be_leashed: bool) -> bool {
    !same && distance <= LEASH_TOO_FAR_DIST && can_be_leashed
}

/// What the leash did this tick: past `12` it snaps (`LEAD_BREAK`, `dropLeash`), past
/// `6 − holder.width − body.width` the spring runs, and inside both the body's own close-range rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pull { Snap, Elastic, Close }
/// `tickLeash@142-252`: the elastic threshold is narrowed by both bodies' widths, so a wide pair stretches
/// later than two thin ones.
#[inline(always)]
pub fn pull(distance: f64, holder_width: f32, body_width: f32) -> Pull {
    let slack = LEASH_ELASTIC_DIST - f64::from(holder_width) - f64::from(body_width);
    if distance > LEASH_TOO_FAR_DIST { Pull::Snap } else if distance > slack { Pull::Elastic } else { Pull::Close }
}
/// `angularFriction@0-43`: the ground's own friction times `0.91`, `0.8` in a liquid, `0.91` in air.
#[inline(always)]
pub fn angular_friction(on_ground: bool, block_friction: f32, in_liquid: bool) -> f32 { if on_ground { block_friction * 0.91 } else if in_liquid { 0.8 } else { 0.91 } }
/// `tickLeash@257-283`: the yaw is written `yRot − momentum`, `10 · torque` is added to the momentum before it
/// is read, and the momentum is scaled by the friction once a tick.
#[inline(always)]
pub fn yaw_after(yaw: f32, momentum: f64) -> f32 { (f64::from(yaw) - momentum) as f32 }
#[inline(always)]
pub fn momentum_after(momentum: f64, torque: f64) -> f64 { momentum + TORSIONAL_ELASTICITY * torque }
#[inline(always)]
pub fn decayed(momentum: f64, friction: f32) -> f64 { momentum * f64::from(friction) }
/// `Wrench.torqueFromForce@0-19`: `f.z · o.x − f.x · o.z`.
#[inline(always)]
pub fn torque_from_force(force: Vec3, offset: Vec3) -> f64 { force.z * offset.x - force.x * offset.z }

/// `Leashable$Wrench`: a force and the torque it generates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wrench { pub force: Vec3, pub torque: f64 }
pub const NO_WRENCH: Wrench = Wrench { force: Vec3::new(0.0, 0.0, 0.0), torque: 0.0 };
impl Wrench {
    /// `Wrench.accumulate@0-119`: the forces and the torques sum, and an empty list is zero.
    pub fn accumulate(wrenches: &[Wrench]) -> Wrench {
        wrenches.iter().fold(NO_WRENCH, |sum, w| {
            Wrench { force: sum.force.plus(w.force), torque: sum.torque + w.torque }
        })
    }
    /// `Wrench.scale@0-21`.
    #[inline(always)]
    pub fn scaled(self, scale: f64) -> Wrench {
        Wrench { force: self.force.scale(scale), torque: self.torque * scale }
    }
}

/// `computeDampenedSpringInteraction@0-92`: nothing inside `elastic`; otherwise the unit pull from the body's
/// point to the holder's, scaled by how far past the slack it is, with the torque of the body's own offset. The
/// force is damped when the body's movement already runs along it (`dot(movement, force) >= 0` at `@44-76`): a body
/// being pulled the way it is already going is not pulled again at full strength.
pub fn spring(body_point: Vec3, holder_point: Vec3, elastic: f64, movement: Vec3, offset: Vec3) -> Option<Wrench> {
    let apart = holder_point.minus(body_point);
    let distance = apart.length_sqr().sqrt();
    if distance < elastic { return None; }
    let force = apart.normalize().scale(distance - elastic);
    let torque = torque_from_force(force, offset);
    let force = if dot(movement, force) >= 0.0 { force.scale(SPRING_DAMPING) } else { force };
    Some(Wrench { force, torque })
}
/// `checkElasticInteractions@125-151`: the body's share is the force on its own axes plus `0.11` of how far the
/// holder's movement runs ahead of its own — the whole of what a pull adds to a tick.
pub fn elastic_gain(force: Vec3, holder_movement: Vec3, body_movement: Vec3) -> Vec3 {
    force.multiply(AXIS_SPECIFIC_ELASTICITY).plus(holder_movement.minus(body_movement).scale(STIFFNESS))
}
// ------------------------------------------------------- IronGolem, SnowGolem and the Villager
//
// What the three still owe: the golem's crackiness and its repair, the snow golem's throw, and the villager's
// gossip, its golem and its love — each a counter or a step in a table.

/// `Crackiness.<clinit>@0-32`: the health fraction each crack appears below. `GOLEM` is `(0.75, 0.5, 0.25)` and
/// `WOLF_ARMOR` `(0.95, 0.69, 0.32)`, written here as the fractions they are tested against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crackiness { pub high_below: f32, pub medium_below: f32, pub low_below: f32 }
pub const GOLEM_CRACKINESS: Crackiness = Crackiness { high_below: 0.25, medium_below: 0.5, low_below: 0.75 };
pub const WOLF_ARMOR_CRACKINESS: Crackiness =
    Crackiness { high_below: 0.32, medium_below: 0.69, low_below: 0.95 };
/// `Crackiness$Level`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crack { High, Medium, Low, None }
/// `byFraction@0-42`: three strict comparisons from the bottom up, so exactly a quarter of a golem's health is
/// already `MEDIUM` and a whole one is `NONE`.
#[inline(always)]
pub fn crackiness(crackiness: Crackiness, fraction: f32) -> Crack {
    if fraction < crackiness.high_below {
        Crack::High
    } else if fraction < crackiness.medium_below {
        Crack::Medium
    } else if fraction < crackiness.low_below {
        Crack::Low
    } else {
        Crack::None
    }
}

/// `IronGolem.mobInteract@34-81`: one ingot heals 25 and only a golem that took some is repaired — at full health
/// the click is a `PASS` and takes no draw. The pitch is `1 + (f1 − f2) · 0.2` from two `nextFloat`s in that
/// order, and `canAttack@0-36` refuses a player to a player-made golem and a creeper to every golem.
pub const IRON_GOLEM_REPAIR: f32 = 25.0;
pub fn repaired(health: f32, max_health: f32, draws: Option<[f32; 2]>) -> Option<(f32, f32)> {
    let healed = (health + IRON_GOLEM_REPAIR).min(max_health);
    if healed == health {
        debug_assert!(draws.is_none(), "a golem at full health takes no draw");
        return None;
    }
    let [first, second] = draws.expect("a repair takes two nextFloat");
    Some((healed, 1.0 + (first - second) * 0.2))
}
/// `None` is "every other target is `super.canAttack`'s answer", which the caller owns.
pub const fn golem_targets(player_created: bool, player: bool, creeper: bool) -> Option<bool> { if (player_created && player) || creeper { Some(false) } else { None } }

/// `SnowGolem.performRangedAttack@31-139`: the throw is aimed `sqrt(dx² + dz²) · 0.2` above the target's eye
/// less 1.1, leaves at power 1.5 with 12.0 of uncertainty, and its pitch is `0.4 / (nextFloat · 0.4 + 0.8)`,
/// which never leaves `0.4..0.5`.
pub const SNOWBALL_POWER: f32 = 1.5;
pub const SNOWBALL_UNCERTAINTY: f32 = 12.0;
#[inline(always)]
pub fn snowball_pitch(draw: f32) -> f32 { 0.4 / (draw * 0.4 + 0.8) }

/// `Villager.setUnhappy@0-23`: the counter the trade screen reads. `GossipType` is the five kinds a villager
/// keeps and `ReputationEventType` the four it answers.
pub const UNHAPPY_TICKS: i32 = 40;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gossip { MajorPositive, MinorPositive, Trading, MinorNegative, MajorNegative }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reputation { ZombieVillagerCured, Trade, VillagerHurt, VillagerKilled }
/// `Villager.onReputationEventFrom@0-116`: a cure writes two positives, a trade two points of trading, and the
/// two crimes one negative each — 25 apiece, which is the whole of the table.
pub const CURED_GOSSIP: [(Gossip, i32); 2] = [(Gossip::MajorPositive, 20), (Gossip::MinorPositive, 25)];
pub const TRADE_GOSSIP: [(Gossip, i32); 1] = [(Gossip::Trading, 2)];
pub const HURT_GOSSIP: [(Gossip, i32); 1] = [(Gossip::MinorNegative, 25)];
pub const KILLED_GOSSIP: [(Gossip, i32); 1] = [(Gossip::MajorNegative, 25)];
pub fn gossip(event: Reputation) -> &'static [(Gossip, i32)] {
    match event {
        Reputation::ZombieVillagerCured => &CURED_GOSSIP,
        Reputation::Trade => &TRADE_GOSSIP,
        Reputation::VillagerHurt => &HURT_GOSSIP,
        Reputation::VillagerKilled => &KILLED_GOSSIP,
    }
}
/// `maybeDecayGossip@0-49` and `gossip@0-79`: gossip fades a day after the last decay, and a meeting transfers
/// at most ten entries.
pub const GOSSIP_DECAY_TICKS: i64 = 24_000;
pub const GOSSIP_TRANSFER: i32 = 10;

/// `golemSpawnConditionsMet@0-24` with `lambda$golemSpawnConditionsMet$0`: the villager must have slept within
/// the last day — `now − lastSlept < 24,000`, strict — and `wantsToSpawnGolem@0-34` adds "no recent detection".
/// `spawnGolemIfNeeded@0-126` looks ten blocks around, caps the wanting neighbours at five, and spawns only when
/// that list is at least `need` long — the call site's five — and a place was found.
#[inline(always)]
pub const fn golem_conditions(last_slept: Option<i64>, now: i64) -> bool { matches!(last_slept, Some(slept) if now - slept < GOSSIP_DECAY_TICKS) }
#[inline(always)]
pub const fn wants_golem(last_slept: Option<i64>, now: i64, detected: bool) -> bool {
    golem_conditions(last_slept, now) && !detected
}
pub const GOLEM_SEARCH: f64 = 10.0;
pub const GOLEM_NEARBY_LIMIT: usize = 5;
pub const GOLEM_VILLAGERS: i32 = 5;
pub const GOLEM_SPAWN_SPREAD: [i32; 3] = [10, 8, 6];
#[inline(always)]
pub const fn golem_spawns(wanting_villagers: usize, need: i32, spawned: bool) -> bool {
    wanting_villagers >= need as usize && spawned
}

/// `VillagerMakeLove`: the 350-tick behaviour, the birth at `275 + nextInt(50)`, the heart every thirty-fifth
/// tick, and `distanceToSqr > 5.0` as the gate that stops the courtship.
pub const LOVE_DELAY: i32 = 350;
pub const LOVE_BIRTH_DELAY: i64 = 275;
pub const LOVE_BIRTH_SPREAD: i32 = 50;
pub const LOVE_HEART_RATE: i32 = 35;
pub const LOVE_DISTANCE_SQR: f64 = 5.0;
pub fn birth_timestamp(now: i64, draw: i32) -> i64 {
    now + LOVE_BIRTH_DELAY + i64::from(drew(draw, LOVE_BIRTH_SPREAD))
}
#[inline(always)]
pub fn hearts(draw: i32) -> bool { drew(draw, LOVE_HEART_RATE) == 0 }
/// `tick@21-67`: the birth fires on the first tick the two are close and the timestamp has passed.
#[inline(always)]
pub const fn gives_birth(distance_sqr: f64, now: i64, birth: i64) -> bool {
    distance_sqr <= LOVE_DISTANCE_SQR && now >= birth
}

/// `Villager.rewardTradeXp@0-120`: the player is paid `3 + nextInt(4)`, five more when the trade carries the
/// villager a level, and a level-up arms the 40-tick merchant refresh.
pub const TRADE_XP_BASE: i32 = 3;
pub const TRADE_XP_SPREAD: i32 = 4;
pub const TRADE_LEVEL_BONUS: i32 = 5;
pub const MERCHANT_UPDATE_TIMER: i32 = 40;
pub fn trade_xp(draw: i32, levels_up: bool) -> i32 {
    let base = TRADE_XP_BASE + drew(draw, TRADE_XP_SPREAD);
    if levels_up { base + TRADE_LEVEL_BONUS } else { base }
}

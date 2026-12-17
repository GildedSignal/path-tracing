//! `population`: creatures appear from nothing and vanish, and the count settles to a cap.
//!
//! One relaxation over the loaded cell graph, not a rule per creature. The state is an
//! integer field (`field[cell]` = how many stand in that cell) with a bound (`cap`) on
//! the field's own sum, and each tick is two passes in a fixed order: the **timer pass**
//! ages every unrefreshed resident, drops the expired and decrements its cell; the
//! **attempt pass** spends `attempts` draws, each naming a cell, and a draw holds only
//! when the cell's validity predicate accepts it and the region is still under the cap.
//! A rejected draw is spent, never retried on another cell.
//!
//! The rule is data — `Rule { attempts, cap, lifetime }` plus two callbacks: where a draw
//! lands, and whether a cell can hold a creature. Nothing matches on a kind, nothing
//! reads a block, nothing allocates, and the total is the field's own sum rather than a
//! stored counter, so it cannot drift from the field.
//!
//! Nothing diffuses. A fluid level moves *between* neighbouring cells, so a levelling
//! reads the neighbour graph (`fluid.rs:281`); a population only adds and removes, so
//! the graph enters through the cell indices and the predicate alone. That is the whole
//! difference between the two relaxations, and why this file has no neighbour list: the
//! shape is shared, the operator is not. The same shape is the crowd's: a count of
//! bodies in a box, a bound, and a roll that fires only at the bound
//! (`entity_contact.rs:270-278`).
//!
//! What settles is the count, not the identities. At the cap with a finite `lifetime`
//! the total holds while a resident expires and a draw refills its cell every `lifetime`
//! ticks — `Settled::at_rest` stays false and the total never moves. With no expiry (a
//! persistent population, or a `lifetime` longer than the run) the state stops changing
//! outright. Both are the fixed point of the same recurrence.
//!
//! Not judged here, because this crate holds no witness for it: the numbers. No dossier,
//! harness output, recording or jar table for natural spawning exists under `lab/results/`
//! (that directory holds only `README.md`), so `attempts`, `cap` and `lifetime` are
//! arguments and every row that fixes a value is reconstructed from an implementation
//! already in this crate — the item despawn timer (`items.rs:377,471,474`) and the
//! cramming cap (`entity_contact.rs:23-28,270-278`). The distance-to-player despawn, the
//! light and heightmap gates, and the per-category caps are predicates and numbers a
//! caller supplies; none of them is written here.

use crate::math;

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

// The sources: the four block entities whose server tick adds a body or spends a charge.
//
// `relax` is the field; these are what feed it. Four blocks, one shape each: a counter that fires, a
// bound the region may not pass, and draws in an order the jar fixed. The numbers are the 26.2
// server's (`META-INF/versions/26.2/server-26.2.jar`), read with `javap -p -c -constants`, and every
// offset below is a bytecode offset in that class. Nothing here matches on a block: the block's
// numbers are its row, and every draw is an argument, so a witness states the draw and the answer
// and never a seed.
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
    let delay = match delay {
        -1 => fresh.expect("the -1 marker is re-rolled by one nextInt"),
        held => {
            debug_assert!(fresh.is_none(), "only the -1 marker draws a re-roll");
            held
        }
    };
    if delay > 0 { Tick::Counting(delay - 1) } else { Tick::Attempt }
}

/// The counter re-rolled: `BaseSpawner.delay@5-48`, `min + nextInt(max - min)` while `max > min` and
/// `min` itself otherwise — which takes no draw, so `draw` is `Option`.
pub fn spawn_delay(min: i32, max: i32, draw: Option<i32>) -> i32 {
    if max <= min {
        debug_assert!(draw.is_none(), "a max <= min re-roll takes no draw");
        return min;
    }
    let drawn = draw.expect("a max > min re-roll takes one nextInt(max - min)");
    debug_assert!((0..max - min).contains(&drawn), "a nextInt(bound) draw is inside its bound");
    min + drawn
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
pub const fn occupation_ticks(has_nectar: bool) -> i32 {
    if has_nectar { MIN_OCCUPATION_TICKS_NECTAR } else { MIN_OCCUPATION_TICKS_NECTARLESS }
}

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
pub const fn released(stay_in_hive: bool, blocked: bool, status: Release) -> bool {
    match status {
        Release::Emergency => true,
        _ => !stay_in_hive && !blocked,
    }
}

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
    if occupants == 0 {
        debug_assert!(draw.is_none(), "an empty hive takes no draw");
        return false;
    }
    draw.expect("a hive with a bee in it takes one nextDouble") < 0.005
}

/// `releaseOccupant@124-155`: a released bee without a flower of its own takes the hive's on
/// `nextFloat() < 0.9F`. The draw is taken only when the hive knows a flower and the bee does not.
pub fn keeps_flower(hive_flower: bool, bee_flower: bool, draw: Option<f32>) -> bool {
    if !hive_flower || bee_flower {
        debug_assert!(draw.is_none(), "no flower to give takes no draw");
        return false;
    }
    draw.expect("a flower to give takes one nextFloat") < 0.9
}

/// `releaseOccupant@158-252`: only a nectar-delivering bee raises the honey level, and only on a hive
/// below 5 — so a full hive takes no draw. `nextInt(100) == 0` pays two levels, anything else one,
/// and a rise that would pass 5 pays one less.
pub fn honey_after(level: i32, draw: Option<i32>) -> i32 {
    if level >= 5 {
        debug_assert!(draw.is_none(), "a hive at 5 takes no draw");
        return level;
    }
    let drawn = draw.expect("a hive below 5 takes one nextInt(100)");
    debug_assert!((0..100).contains(&drawn), "a nextInt(100) draw is inside its bound");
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
    if !had_flower {
        debug_assert!(coin.is_none(), "a hive with no flower takes no coin");
        return true;
    }
    coin.expect("a hive with a flower draws one nextBoolean")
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
pub const fn heart_state(logs: bool, protector: bool, active: bool) -> Heart {
    if !logs && !protector { Heart::Uprooted } else if active { Heart::Awake } else { Heart::Dormant }
}

/// `serverTick@216-260`: the ticker is stepped first and fires below zero, so a re-arm of 20 fires on
/// the 21st tick; the re-arm is `20 + nextInt(5)`, one draw, `None` while the ticker still counts.
pub fn heart_ticker(ticker: i32, draw: Option<i32>) -> (i32, bool) {
    let ticker = ticker - 1;
    if ticker >= 0 {
        debug_assert!(draw.is_none(), "a ticker still counting takes no draw");
        return (ticker, false);
    }
    let drawn = draw.expect("a spent ticker re-arms on one nextInt(5)");
    debug_assert!((0..UPDATE_TICKS_VARIANCE).contains(&drawn), "a nextInt(5) draw is inside its bound");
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
    let drawn = decay.expect("a charge that is not zero draws nextInt(chargeDecayRate)");
    debug_assert!((0..spreader.decay_rate).contains(&drawn), "a nextInt(bound) draw is inside its bound");
    if drawn != 0 {
        return Used { left: charge, grew: false };
    }
    if near || !can_place {
        let drawn = additional.expect("the decay branch draws nextInt(additionalDecayRate)");
        debug_assert!(
            (0..spreader.additional_decay_rate).contains(&drawn),
            "a nextInt(bound) draw is inside its bound"
        );
        if drawn != 0 {
            return Used { left: charge, grew: false };
        }
        let penalty = if near { 1 } else { decay_penalty(charge, distance_sqr, spreader.no_growth_radius) };
        return Used { left: charge - penalty, grew: false };
    }
    let cost = spreader.spawn_cost;
    let drawn = spawn.expect("the growth branch draws nextInt(growthSpawnCost)");
    debug_assert!((0..cost).contains(&drawn), "a nextInt(bound) draw is inside its bound");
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
    debug_assert!((0..SHRIEKER_PLACEMENT_RATE).contains(&draw), "a nextInt(11) draw is inside its bound");
    if draw == 0 { Growth::Shrieker { can_summon: world_generation } } else { Growth::Sensor }
}

/// `SculkVeinBlock.attemptUseCharge@0-61`: a scatter that placed a sculk costs one level and takes no
/// draw; otherwise `nextInt(chargeDecayRate) == 0` halves the charge (`Mth.floor(charge * 0.5F)`) and
/// anything else keeps all of it.
pub fn vein_charge(charge: i32, scatter: bool, placed: bool, rate: i32, draw: Option<i32>) -> i32 {
    if scatter && placed {
        debug_assert!(draw.is_none(), "a placed sculk takes no draw");
        return charge - 1;
    }
    let drawn = draw.expect("the decay branch draws nextInt(chargeDecayRate)");
    debug_assert!((0..rate).contains(&drawn), "a nextInt(bound) draw is inside its bound");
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

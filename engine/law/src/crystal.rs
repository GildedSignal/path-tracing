//! `crystal`: the End's crystal is a body whose tick never moves it, and the two causes that end it.
//! `EndCrystal` extends `Entity`, not `LivingEntity`: its `tick` is `time++`, the blocks it stands in,
//! the portal, and — in a `ServerLevel` whose fight is not null — the fire the fight would put there.
//! `move` is never called (`blocksBuilding` true, `getMovementEmission` NONE), so the position is the
//! summon's, the velocity a field nothing spends, and `onGround` the false `Entity`'s constructor
//! leaves; the box is `sized(2.0f, 2.0f)` with the eye `height * 0.85`. Its own draw
//! (`time = random.nextInt(100000)`) is invisible in the trace: nature re-seeds every body at sight.
//!
//! The rows a fight needs: the heal (`EnderDragon.checkCrystals @25-@54` repairs one health every tenth
//! tick while a crystal stands in sight and the dragon is short of its maximum; `@57-@63` spends one
//! `nextInt(10)` every living tick whose zero rescans the nearest crystal within 32), and the death
//! (`hurtServer @0-@104` removes it in one blow and bursts for a radius of six, fire off unless the blow
//! was itself an explosion). Not a [`mob`](crate::mob): a kind's row there carries a speed, a follow
//! range, a step height, a jump and a goal list, and a crystal holds none of them, having no AI — so the
//! kind is a silo of its own, and `SimLivingEntity::of_kind` asks it first.

use crate::explosion::{self, ExplosionProfile};
use crate::math::JavaRandom;

/// One kind's numbers: the name `EntityTypes` registers it by, and the box `sized(w, h)` gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// `EntityTypes`' name for the kind, as [`crate::mob::KINDS`] spells one: the registry's path.
    pub name: &'static str,
    /// `sized(width, height)`.
    pub width: f32,
    pub height: f32,
    /// `EntityType.eyeHeight()`: `height * 0.85` unless the kind's builder asked for its own.
    pub eye: f32,
}

/// `EntityTypes.END_CRYSTAL`: `sized(2.0f, 2.0f)`, no eye of its own, so `2.0 * 0.85`.
pub const END_CRYSTAL: Row = Row { name: "end_crystal", width: 2.0, height: 2.0, eye: 1.7 };

/// Every kind this module holds a row for.
pub const ROWS: &[Row] = &[END_CRYSTAL];

/// The row for a kind, by the name a scenario or a command spells it (`end_crystal` or
/// `minecraft:end_crystal`).
pub fn row(kind: &str) -> Option<&'static Row> {
    let want = kind.strip_prefix("minecraft:").unwrap_or(kind);
    ROWS.iter().find(|r| r.name == want)
}

pub const HEAL_TICKS: i32 = 10;
pub const HEAL: f32 = 1.0;
pub const SCAN_RADIUS: f64 = 32.0;
pub const RADIUS: f32 = 6.0;
pub const FIRE: bool = false;

/// `explode(..., 6.0f, fire = false, BLOCK)` at the crystal's feet, through the standard calculator:
/// 85 damage at the centre, 1 at the rim of 12.
pub const BLAST: ExplosionProfile = ExplosionProfile { radius: RADIUS, damages_entities: true, knockback_multiplier: 1.0, zero_kb_for_flying_player: false };

/// The heal: every tenth tick, one health, and only while the health row is short of its maximum.
pub fn heal(tick_count: i32, health: f32, max_health: f32) -> Option<f32> {
    (tick_count % HEAL_TICKS == 0 && health < max_health).then(|| health + HEAL)
}

/// The tick's draw: one `nextInt(10)`, a zero rescanning [`SCAN_RADIUS`] for the nearest crystal.
pub fn rescans(rng: &mut JavaRandom) -> bool { rng.next_int(10) == 0 }

/// The burst's damage on one body: its distance squared from the centre and the share of its rays that
/// reach it (`blast::exposure`).
pub fn damage(dist_sqr: f64, exposure: f32) -> f32 {
    explosion::entity_damage_amount(RADIUS, dist_sqr, exposure)
}

/// What one blow leaves of a crystal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit { pub destroyed: bool, pub explodes: bool }

/// `hurtServer @0-@104`: an invulnerable blow or the dragon's own does nothing; any other removes the
/// crystal and, unless the blow was itself an explosion, bursts at its feet.
pub fn hurt(invulnerable: bool, by_dragon: bool, by_explosion: bool) -> Hit {
    let destroyed = !invulnerable && !by_dragon;
    Hit { destroyed, explodes: destroyed && !by_explosion }
}

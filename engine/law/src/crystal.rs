//! `crystal`: the End's crystal is a body whose tick never moves it — one row, and five causes that
//! change nothing the trace prints.
//!
//! `EndCrystal` extends `Entity`, not `LivingEntity`, and its `tick` does exactly this, in this order
//! (26.2): `time++`, `applyEffectsFromBlocks`, `handlePortal`, then — only in a `ServerLevel` whose
//! `getDragonFight()` is not null, and only where the cell it stands in is air — the
//! `BaseFireBlock.getState` the fight would put there. `move` is never called, so the body keeps the
//! position its summon gave it, its velocity is a field the trace prints unchanged, and `onGround`
//! stays the false `Entity`'s constructor leaves: a crystal's `E` row is a constant, and that constant
//! is the whole of what a scenario can judge before a fight exists to be judged with.
//!
//! The row is the box. `EntityTypes.END_CRYSTAL` is `Builder.of(EndCrystal::new, MobCategory.MISC)
//! .noLootTable().fireImmune().sized(2.0f, 2.0f).clientTrackingRange(16)
//! .updateInterval(Integer.MAX_VALUE)`: a 2 x 2 box, and the eye `EntityDimensions.scalable` leaves at
//! `height * 0.85`. `blocksBuilding` is true and `getMovementEmission` is `NONE`, so the body neither
//! falls nor is pushed, and the crowd push (`pushEntities`) passes through it.
//!
//! One draw belongs to the body's own random: `EndCrystal`'s constructor sets `time =
//! random.nextInt(100000)`, and `time` is not in the game's save data (`addAdditionalSaveData` writes
//! `beam_target` and `ShowBottom` and nothing else). Nature re-seeds every body at first sight (`R`
//! line), so the draw is invisible in the trace and the law does not spend it; the ticks after it spend
//! nothing either. A lane that ports the fight reads `time` as the phase the `EnderDragonFight`'s own
//! heal beam is drawn at, and the draw becomes a fact of the beam, not of the body.
//!
//! Not a [`mob`](crate::mob): a kind's row there carries a movement speed, a follow range, a step
//! height, a jump strength, a melee row and a goal list, and a crystal holds none of them — it has no
//! AI to hold them for. So the kind is a silo of its own, and `SimLivingEntity::of_kind` asks it first.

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

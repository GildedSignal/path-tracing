//! The sensor row: one cell, one bounded integer field, one write.
//!
//! Eight cells in the law are this one row: the four pressure plates, the button, the tripwire's
//! wire, its hook, the detector rail and the observer. They differ only in
//! `(reading, map, support, press, release, flags, feedback)` — and in **when** the field is
//! written, which is [`Apply`].
//!
//! The field is the inventory's *"bounded integer field relaxing over the cell graph"*: the
//! **decay** is `press`/`release`, the **bound** is the map's maximum (15, or a weighted plate's
//! 15/150), and the **source set** is the reading's `Keep`. It is the same quantity as a redstone
//! wire's `power`, a fluid's `level`, a cauldron's `level` and a shulker's `progress`.
//!
//! # Two parameters make the table hold without a special case
//!
//! - **`release`.** The plate and the button never re-check after the field falls to zero
//!   (`release: None`). The tripwire wire schedules the delay-**0** echo (`release: Some(0)`,
//!   witness `world_hooks.tsv` `TRIPWIRE_TRACE ew_leave_release`). One optional countdown covers
//!   both; the difference is a value, not a rule.
//! - **`support`.** The detector rail's announce is `pos` and `pos.below()`
//!   (`DetectorRailBlock.checkPressed`), which is exactly what `notify_attached(pos,
//!   Direction::Down, ..)` emits. So the rail is the wooden plate's row with a different reading
//!   and `flags = 3` instead of `2` — not a new row shape.
//!
//! # One row type or two?
//!
//! **One.** Every reading answers one number, so the data is one shape. What is not one shape is
//! the **order of the write log**, and that is [`Apply`], a field of the row:
//!
//! - [`Apply::Now`] — write the field, announce it, then hold the countdown. The plate, the button,
//!   the rail.
//! - [`Apply::Own`] — the field is written and announced here, but the countdown is emitted by the
//!   caller, in the caller's place in the log: the wire interleaves a source scan between the write
//!   and the countdown, and the hook pushes its countdown inside the run fold, *before* it writes.
//!   Both rows are rows of this table; their log order is simply not this function's.
//! - [`Apply::Deferred`] — arm on the edge and write the field at the tick. The observer:
//!   `ObserverBlock.updateShape` schedules `+2`, and `tick` is what writes `POWERED`
//!   (`redstone.rs` `OBSERVER`, witnesses `cauldron_redstone.tsv` `OBSERVER_ARMS`).
//!
//! # PROVENANCE
//!
//! Every row carries `(table, tag)`: the witness table and the row tag that pins it. The test at
//! the foot of this file opens each named table and asserts the tag is there, so a row cannot be
//! added without a witness and a witness cannot be renamed out from under a row.

use crate::interact::{BlockId, Direction};
use crate::basis::cell::StateId;
use crate::world_hooks::{CellEvent, TriggerEntity};
use crate::{Aabb, BlockPos};

/// A row's source set: which bodies it counts at all. Mojang's three sensitivities, spelled once.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// `Sensitivity.EVERYTHING` (wooden and weighted plates): everything that can stand on a block.
    Presses,
    /// `Sensitivity.MOBS` (stone and polished blackstone plates): the same, living only.
    LivingPresses,
    /// `entityInside` (the tripwire): everything but what ignores block triggers. A spectator counts.
    Triggers,
}

impl Keep {
    pub fn counts(self, body: &TriggerEntity) -> bool {
        let eligible = !body.is_ignoring_block_triggers;
        match self {
            Self::Presses => eligible && !body.is_spectator,
            Self::LivingPresses => body.is_living && !body.is_spectator && eligible,
            Self::Triggers => eligible,
        }
    }
}

/// A reading of the `Bodies` kind: the box in level space, and the bodies it counts.
#[derive(Clone, Copy)]
pub struct Trigger {
    pub box_: Aabb,
    pub keep: Keep,
}

impl Trigger {
    /// The count a row's [`FieldMap`] turns into the field.
    pub fn count(self, bodies: &[TriggerEntity]) -> i32 {
        let hit = |b: &TriggerEntity| self.keep.counts(b) && b.bbox.intersects(self.box_);
        bodies.iter().filter(|b| hit(b)).count() as i32
    }
}

/// How a count becomes the field: `PressurePlateBlock` saturates at 15, a weighted plate scales.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FieldMap {
    /// `count > 0 ? 15 : 0` — the button, the tripwire, the observer, the rail, the plated wood.
    Binary,
    /// `Mth.ceil((float) min(count, maxWeight) / (float) maxWeight * 15.0F)`.
    Weighted { max: i32 },
}

impl FieldMap {
    pub fn of(self, count: i32) -> u8 {
        let Self::Weighted { max } = self else { return crate::redstone::binary_signal(count > 0) };
        let i = count.min(max);
        if i == 0 {
            return 0;
        }
        let f = (max.min(i) as f32) / (max as f32);
        (f * 15.0f32).ceil() as u8
    }
}

/// When the field is written, relative to the countdown it holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Apply {
    /// Write, announce, hold. The plate, the button, the rail.
    Now,
    /// Write and announce here; the caller emits the countdown where its own log puts it.
    Own,
    /// Arm on the edge, write at the tick. The observer.
    Deferred,
}

/// One sensor cell's row.
#[derive(Clone, Copy)]
pub struct Sensor {
    /// The cell the write is announced to: `pos` and `support.relative(pos)`. `None` when the row
    /// announces by its own rule and the caller does it — the wire's source scan.
    pub support: Option<Direction>,
    /// How the reading's count becomes the field.
    pub map: FieldMap,
    /// The re-check countdown, in ticks, held while the field is non-zero.
    pub press: u32,
    /// The countdown after the field falls to zero, for the rows that echo a release.
    pub release: Option<u32>,
    /// `Block.UPDATE_*`: the flags the write carries.
    pub flags: i32,
    /// Whether the row reports its edge as [`CellEvent::SensorFeedback`]. The hook's click/detach
    /// events are [`CellEvent::HookFeedback`], a different entry, so its row is `false` here.
    pub feedback: bool,
    pub apply: Apply,
    /// `(table stem, row tag)`: the witness that pins this row. Checked by `provenance` below.
    pub provenance: (&'static str, &'static str),
}

/// What a row's read settles to, before any event is pushed. The whole recurrence: the field, what
/// moved, and the countdown the field holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settled {
    pub field: u8,
    pub changed: bool,
    pub recheck: Option<u32>,
}

impl Sensor {
    /// The recurrence, with no world and no allocation.
    pub const fn settle(self, previous: u8, signal: u8) -> Settled {
        Settled {
            field: signal,
            changed: signal != previous,
            recheck: if signal > 0 { Some(self.press) } else { self.release },
        }
    }

    /// The write log for [`Apply::Now`]: write the field, announce the support, report the edge,
    /// then hold the countdown. Bit-identical to the order the jar rows pin.
    pub(crate) fn emit(
        self, pos: BlockPos, state: StateId, previous: u8, signal: u8, forced: bool,
        events: &mut Vec<CellEvent>,
    ) {
        let block_id = state.block();
        let Settled { field, changed, recheck } = self.settle(previous, signal);
        if changed || forced {
            let next = if state.get("power").is_some() {
                state.with("power", &field.to_string())
            } else {
                state.with_bool("powered", field != 0)
            };
            events.push(CellEvent::SetBlock { pos, flags: self.flags, state: next });
            if let Some(support) = self.support {
                notify_attached(pos, support, block_id, events);
            }
        }
        let activated = field > 0;
        if self.feedback && activated != (previous > 0) && !forced {
            events.push(CellEvent::SensorFeedback { pos, activated });
        }
        if let Some(delay) = recheck {
            events.push(CellEvent::ScheduleTick { pos, block_id, delay });
        }
        if forced {
            events.push(CellEvent::SensorFeedback { pos, activated });
        }
    }
}

/// `Level.updateNeighborsAt` for `pos` and for the cell the trigger hangs off.
pub(crate) fn notify_attached(
    pos: BlockPos, support: Direction, source_id: BlockId, events: &mut Vec<CellEvent>,
) {
    events.extend([pos, support.relative(pos)].map(|pos| CellEvent::UpdateNeighborsAt { pos, source_id }));
}

// ---- the rows ----
//
// The seven rows of the table. `press` and `map` are the block's where the block decides them
// (a plate's sensitivity, a button's material), so those rows are constructors rather than
// constants; the rest are fixed.

/// `BasePressurePlateBlock` + `PressurePlateBlock` / `WeightedPressurePlateBlock`: `TOUCH_AABB` at
/// the cell, `UPDATE_CLIENTS`, and the support below (`Direction::Down`). `press` is 20 for wood,
/// stone and polished blackstone, 10 for the weighted plates; `map` is the plate's sensitivity.
pub const fn pressure_plate(press: u32, map: FieldMap) -> Sensor {
    Sensor {
        support: Some(Direction::Down),
        map,
        press,
        release: None,
        flags: crate::neighbor::update_flags::CLIENTS,
        feedback: true,
        apply: Apply::Now,
        provenance: ("world_hooks", "PLATE_TRACE"),
    }
}

/// `ButtonBlock` + `FaceAttachedHorizontalDirectionalBlock`: arrows in the button's own shape,
/// `UPDATE_ALL`, the support is the connected face's opposite, no release echo. `press` is 20 for
/// stone and polished blackstone, 30 for all twelve wooden buttons.
pub const fn button(press: u32, support: Direction) -> Sensor {
    Sensor {
        support: Some(support),
        map: FieldMap::Binary,
        press,
        release: None,
        flags: crate::neighbor::update_flags::ALL,
        feedback: true,
        apply: Apply::Now,
        provenance: ("world_hooks", "BUTTON_TRACE"),
    }
}

/// `TripWireBlock.checkPressed`: the wire's own shape, `UPDATE_ALL`, no edge event, the delay-0 echo
/// on release, and no support of its own — it announces through `TripWireBlock.updateSource`.
pub const TRIPWIRE_WIRE: Sensor = Sensor {
    support: None,
    map: FieldMap::Binary,
    press: crate::world_hooks::TRIPWIRE_RECHECK_PERIOD,
    release: Some(0),
    flags: crate::neighbor::update_flags::ALL,
    feedback: false,
    apply: Apply::Own,
    provenance: ("world_hooks", "TRIPWIRE_TRACE"),
};

/// `TripWireHookBlock.calculateState`: a run of at most 41 cells along `FACING`, the support is
/// `FACING`'s opposite, `UPDATE_ALL`, and the countdown is pushed inside the fold so the hook
/// schedules *before* it writes — which is why `apply` is `Own` and not `Now`.
pub const fn tripwire_hook(facing: Direction) -> Sensor {
    Sensor {
        support: Some(facing.opposite()),
        map: FieldMap::Binary,
        press: crate::world_hooks::TRIPWIRE_RECHECK_PERIOD,
        release: None,
        flags: crate::neighbor::update_flags::ALL,
        feedback: false,
        apply: Apply::Own,
        provenance: ("world_hooks", "TRIPWIRE_HOOK_SIGNAL"),
    }
}

/// `DetectorRailBlock.checkPressed`: `getSearchBB` at the cell for a minecart, `flags = 3`, a 20-tick
/// re-check while a cart is in the box, and `pos` + `pos.below()` — which is `support = Down`.
pub const DETECTOR_RAIL: Sensor = Sensor {
    support: Some(Direction::Down),
    map: FieldMap::Binary,
    press: crate::block_hooks::DETECTOR_RAIL_CHECK_PERIOD,
    release: None,
    flags: crate::neighbor::update_flags::ALL,
    feedback: false,
    apply: Apply::Now,
    provenance: ("world_items_vehicles", "HOOK_DETECTOR_STEP"),
};

/// `ObserverBlock.updateShape` + `tick`: the reading is the neighbour on `FACING`, the support is
/// `FACING`'s opposite, `flags = 2`, and the field is written at the tick, not on the edge.
pub const fn observer(facing: Direction) -> Sensor {
    Sensor {
        support: Some(facing.opposite()),
        map: FieldMap::Binary,
        // The observer's delay already has a home: redstone's `(delay, priority)` table.
        press: crate::redstone::OBSERVER.0 as u32,
        release: None,
        flags: crate::neighbor::update_flags::CLIENTS,
        feedback: false,
        apply: Apply::Deferred,
        provenance: ("cauldron_redstone", "OBSERVER_ARMS"),
    }
}

#[cfg(test)]
mod provenance {
    use super::*;

    /// Every row names a witness tag that is really in the table it names.
    ///
    /// This is the row table's own judge: a row cannot be added without a witness, and a witness
    /// tag cannot be renamed out from under a row without this failing.
    #[test]
    fn every_row_names_a_witness_that_exists() {
        let rows = [
            pressure_plate(20, FieldMap::Binary),
            pressure_plate(20, FieldMap::Weighted { max: 15 }),
            button(20, Direction::Up),
            TRIPWIRE_WIRE,
            tripwire_hook(Direction::East),
            DETECTOR_RAIL,
            observer(Direction::East),
        ];
        let mut proven = 0;
        for row in rows {
            let (table, tag) = row.provenance;
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");
            let text = std::fs::read_to_string(format!("{path}{table}.tsv"))
                .unwrap_or_else(|e| panic!("row {tag}: cannot read {table}.tsv: {e}"));
            assert!(
                text.lines().any(|l| l.split_whitespace().next() == Some(tag)),
                "row (press {}, {:?}) names `{tag}`, which is not a row tag in {table}.tsv",
                row.press,
                row.map,
            );
            proven += 1;
        }
        assert_eq!(proven, 7, "the long table has seven rows");
    }
}

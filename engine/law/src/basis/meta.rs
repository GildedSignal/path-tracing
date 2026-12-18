//! Declarative invertible law metadata, single-source-of-truth kinematic branch thresholds,
//! and zero-allocation backward-query helpers for planner-agnostic inspection.

/// Bitmask over causal state fields read or written by a law rule or discontinuity branch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct StateFieldMask(pub u64);

impl StateFieldMask {
    pub const EMPTY: Self = Self(0);
    pub const POS_X: Self = Self(1 << 0);
    pub const POS_Y: Self = Self(1 << 1);
    pub const POS_Z: Self = Self(1 << 2);
    pub const VEL_X: Self = Self(1 << 3);
    pub const VEL_Y: Self = Self(1 << 4);
    pub const VEL_Z: Self = Self(1 << 5);
    pub const ON_GROUND: Self = Self(1 << 6);
    pub const COLLISION_FLAGS: Self = Self(1 << 7);
    pub const FALL_DISTANCE: Self = Self(1 << 8);
    pub const HEALTH: Self = Self(1 << 9);
    pub const FIRE_TICKS: Self = Self(1 << 10);
    pub const AIR_SUPPLY: Self = Self(1 << 11);
    pub const FOOD_EXHAUSTION: Self = Self(1 << 12);
    pub const SPRINT_POSE: Self = Self(1 << 13);
    pub const FLUID_FLAGS: Self = Self(1 << 14);
    pub const CLIMBABLE_FLAG: Self = Self(1 << 15);
    pub const STUCK_MULT: Self = Self(1 << 16);
    pub const CELL_STATE: Self = Self(1 << 17);
    pub const CELL_COLLIDABLE: Self = Self(1 << 18);
    pub const CELL_SIGNAL: Self = Self(1 << 19);
    pub const INVENTORY_ITEM: Self = Self(1 << 20);
    pub const ENTITY_LIFECYCLE: Self = Self(1 << 21);
    pub const CLOCK_TIMER: Self = Self(1 << 22);
    pub const RNG_STATE: Self = Self(1 << 23);
    pub const DIMENSION_POS: Self = Self(1 << 24);

    pub const POS_XZ: Self = Self(Self::POS_X.0 | Self::POS_Z.0);
    pub const POS_ALL: Self = Self(Self::POS_X.0 | Self::POS_Y.0 | Self::POS_Z.0);
    pub const VEL_XZ: Self = Self(Self::VEL_X.0 | Self::VEL_Z.0);
    pub const VEL_ALL: Self = Self(Self::VEL_X.0 | Self::VEL_Y.0 | Self::VEL_Z.0);

    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[inline]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// Spatial axis mask for kinematic resets and impulses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AxisMask(pub u8);

impl AxisMask {
    pub const X: Self = Self(1);
    pub const Y: Self = Self(2);
    pub const Z: Self = Self(4);
    pub const XZ: Self = Self(Self::X.0 | Self::Z.0);
    pub const XYZ: Self = Self(Self::X.0 | Self::Y.0 | Self::Z.0);
}

/// Reversibility classification of a causal rule for backward planning and undo reasoning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reversibility {
    SelfReversible,
    StateReversible,
    Irreversible,
}

/// Resource/hazard cost classification of applying a law rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CostClass {
    Zero,
    Tick,
    Resource,
    Hazard,
    Permanent,
}

/// Abstract kinematic / structural operator tag for static backward queries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KinematicOp {
    Contract(f64),
    Reset(AxisMask),
    Reflect(f64),
    Shift(f64),
    Branch,
    Consume,
    Produce,
}

/// Declarative metadata row describing a single causal law operator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RuleMeta {
    pub id: &'static str,
    pub generator: &'static str,
    pub reads: StateFieldMask,
    pub writes: StateFieldMask,
    pub reversibility: Reversibility,
    pub cost: CostClass,
    pub op: KinematicOp,
}

/// Declarative discontinuity / branching threshold exposed as static data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BranchRule {
    pub id: &'static str,
    pub threshold: f64,
    pub condition: &'static str,
    pub reads: StateFieldMask,
    pub writes: StateFieldMask,
    pub op: KinematicOp,
}

/// `LivingEntity.aiStep` horizontal velocity snap threshold (`lengthSqr < 9.0e-6`, `0.003^2`).
pub const HORIZONTAL_VELOCITY_SNAP_SQR: f64 = 9.0e-6;
/// `LivingEntity.aiStep` vertical velocity snap threshold (`|v_y| < 0.003`).
pub const VERTICAL_VELOCITY_SNAP: f64 = 0.003;
/// `SlimeBlock.stepOn` low-vertical-speed horizontal damping threshold (`|v_y| < 0.1`).
pub const SLIME_LOW_VY_DAMP_THRESHOLD: f64 = 0.1;
/// `Player.isHorizontalCollisionMinor` squared distance floor (`1.0e-5f` widened to `f64`).
pub const MINOR_HORIZONTAL_COLLISION_MIN_SQR: f64 = 1.0e-5f32 as f64;
/// `Player.isHorizontalCollisionMinor` maximum steering/actual angle (`acos(...) < 0.13962633907794952`, 8 deg).
pub const MINOR_HORIZONTAL_COLLISION_ANGLE_RAD: f64 = 0.13962633907794952;
/// `Entity.getFluidFallingAdjustedMovement` minimum delta magnitude (`0.003`).
pub const FLUID_FALLING_FIXED_POINT_THRESHOLD: f64 = 0.003;
/// `Entity.getFluidFallingAdjustedMovement` terminal reference `v_y` (`0.005`).
pub const FLUID_FALLING_REF_VY: f64 = 0.005;
/// `Entity.updateFluidInteraction` minimum push norm when velocity is tiny (`0.0045`).
pub const FLUID_MIN_PUSH_NORM: f64 = 0.0045000000000000005;
/// `LivingEntity.handleRelativeFrictionAndCalculateMovement` climbable speed clamp (`0.15f`).
pub const CLIMBABLE_CLAMP_SPEED: f64 = 0.15f32 as f64;
/// `SweetBerryBushBlock.entityInside` horizontal movement hurt gate (`0.003f`).
pub const BERRY_BUSH_HURT_DELTA: f64 = 0.003f32 as f64;
/// `Player.travel` swim look-pitch vertical factor jump (`look_y < -0.2`).
pub const SWIM_LOOK_PITCH_BRANCH: f64 = -0.2;

/// Static catalog of every real kinematic discontinuity and rounding threshold in the law.
pub const BRANCH_RULES: &[BranchRule] = &[
    BranchRule {
        id: "branch::horizontal_velocity_snap",
        threshold: HORIZONTAL_VELOCITY_SNAP_SQR,
        condition: "v_x^2 + v_z^2 < 9e-6",
        reads: StateFieldMask::VEL_XZ,
        writes: StateFieldMask::VEL_XZ,
        op: KinematicOp::Reset(AxisMask::XZ),
    },
    BranchRule {
        id: "branch::vertical_velocity_snap",
        threshold: VERTICAL_VELOCITY_SNAP,
        condition: "|v_y| < 0.003",
        reads: StateFieldMask::VEL_Y,
        writes: StateFieldMask::VEL_Y,
        op: KinematicOp::Reset(AxisMask::Y),
    },
    BranchRule {
        id: "branch::slime_low_vy_damp",
        threshold: SLIME_LOW_VY_DAMP_THRESHOLD,
        condition: "|v_y| < 0.1 && on_ground && !shift_key_down",
        reads: StateFieldMask::VEL_ALL.union(StateFieldMask::ON_GROUND).union(StateFieldMask::SPRINT_POSE),
        writes: StateFieldMask::VEL_XZ,
        op: KinematicOp::Contract(0.4),
    },
    BranchRule {
        id: "branch::vertical_bounce_impact_gate",
        threshold: 0.08,
        condition: "-v_y >= gravity && !shift && !suppresses_bounce (sub-tick r = moved.y / before.y)",
        reads: StateFieldMask::VEL_Y.union(StateFieldMask::COLLISION_FLAGS).union(StateFieldMask::SPRINT_POSE),
        writes: StateFieldMask::VEL_Y,
        op: KinematicOp::Reflect(1.0),
    },
    BranchRule {
        id: "branch::minor_horizontal_collision",
        threshold: MINOR_HORIZONTAL_COLLISION_ANGLE_RAD,
        condition: "a >= 1e-5f && b >= 1e-5f && acos(dot / sqrt(a*b)) < 0.13962633907794952",
        reads: StateFieldMask::POS_XZ.union(StateFieldMask::COLLISION_FLAGS).union(StateFieldMask::SPRINT_POSE),
        writes: StateFieldMask::COLLISION_FLAGS,
        op: KinematicOp::Branch,
    },
    BranchRule {
        id: "branch::fluid_falling_fixed_point",
        threshold: FLUID_FALLING_FIXED_POINT_THRESHOLD,
        condition: "|v_y - 0.005| >= 0.003 && |v_y - g/16| < 0.003",
        reads: StateFieldMask::VEL_Y.union(StateFieldMask::FLUID_FLAGS),
        writes: StateFieldMask::VEL_Y,
        op: KinematicOp::Shift(-0.003),
    },
    BranchRule {
        id: "branch::fluid_min_push_norm",
        threshold: FLUID_MIN_PUSH_NORM,
        condition: "|v_x| < 0.003 && |v_z| < 0.003 && |flow| < 0.0045000000000000005",
        reads: StateFieldMask::VEL_XZ.union(StateFieldMask::FLUID_FLAGS),
        writes: StateFieldMask::VEL_ALL,
        op: KinematicOp::Shift(FLUID_MIN_PUSH_NORM),
    },
    BranchRule {
        id: "branch::climbable_clamp",
        threshold: CLIMBABLE_CLAMP_SPEED,
        condition: "on_climbable -> clamp(|v_x|, |v_z|) <= 0.15f and v_y >= -0.15f",
        reads: StateFieldMask::VEL_ALL.union(StateFieldMask::CLIMBABLE_FLAG),
        writes: StateFieldMask::VEL_ALL.union(StateFieldMask::FALL_DISTANCE),
        op: KinematicOp::Contract(CLIMBABLE_CLAMP_SPEED),
    },
    BranchRule {
        id: "branch::berry_bush_hurt_delta",
        threshold: BERRY_BUSH_HURT_DELTA,
        condition: "|dx| >= 0.003f || |dz| >= 0.003f inside sweet_berry_bush",
        reads: StateFieldMask::POS_XZ.union(StateFieldMask::CELL_STATE),
        writes: StateFieldMask::HEALTH,
        op: KinematicOp::Branch,
    },
    BranchRule {
        id: "branch::swim_look_pitch_branch",
        threshold: SWIM_LOOK_PITCH_BRANCH,
        condition: "swimming && look_y < -0.2 ? 0.085 : 0.06",
        reads: StateFieldMask::SPRINT_POSE.union(StateFieldMask::VEL_Y).union(StateFieldMask::FLUID_FLAGS),
        writes: StateFieldMask::VEL_Y,
        op: KinematicOp::Branch,
    },
    BranchRule {
        id: "branch::living_small_motion_drop",
        threshold: VERTICAL_VELOCITY_SNAP,
        condition: "|v_x| < 0.003 || |v_y| < 0.003 || |v_z| < 0.003 (non-player aiStep)",
        reads: StateFieldMask::VEL_ALL,
        writes: StateFieldMask::VEL_ALL,
        op: KinematicOp::Reset(AxisMask::XYZ),
    },
];

/// Declarative metadata table of core kinematic and cell/world law operators.
pub const LAW_RULES: &[RuleMeta] = &[
    RuleMeta {
        id: "body::gravity",
        generator: "basis::body",
        reads: StateFieldMask::VEL_Y.union(StateFieldMask::FLUID_FLAGS),
        writes: StateFieldMask::VEL_Y,
        reversibility: Reversibility::StateReversible,
        cost: CostClass::Tick,
        op: KinematicOp::Shift(-0.08),
    },
    RuleMeta {
        id: "body::air_drag",
        generator: "basis::body",
        reads: StateFieldMask::VEL_ALL.union(StateFieldMask::ON_GROUND).union(StateFieldMask::CELL_STATE),
        writes: StateFieldMask::VEL_ALL,
        reversibility: Reversibility::StateReversible,
        cost: CostClass::Tick,
        op: KinematicOp::Contract(0.91),
    },
    RuleMeta {
        id: "body::water_drag",
        generator: "basis::body",
        reads: StateFieldMask::VEL_ALL.union(StateFieldMask::FLUID_FLAGS).union(StateFieldMask::CLIMBABLE_FLAG),
        writes: StateFieldMask::VEL_ALL,
        reversibility: Reversibility::StateReversible,
        cost: CostClass::Tick,
        op: KinematicOp::Contract(0.8),
    },
    RuleMeta {
        id: "body::lava_drag",
        generator: "basis::body",
        reads: StateFieldMask::VEL_ALL.union(StateFieldMask::FLUID_FLAGS),
        writes: StateFieldMask::VEL_ALL,
        reversibility: Reversibility::StateReversible,
        cost: CostClass::Tick,
        op: KinematicOp::Contract(0.5),
    },
    RuleMeta {
        id: "body::sweep_collide",
        generator: "basis::sweep",
        reads: StateFieldMask::POS_ALL.union(StateFieldMask::VEL_ALL).union(StateFieldMask::CELL_COLLIDABLE),
        writes: StateFieldMask::POS_ALL.union(StateFieldMask::VEL_ALL).union(StateFieldMask::ON_GROUND).union(StateFieldMask::COLLISION_FLAGS),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Tick,
        op: KinematicOp::Branch,
    },
    RuleMeta {
        id: "body::step_up",
        generator: "basis::sweep",
        reads: StateFieldMask::POS_ALL.union(StateFieldMask::VEL_XZ).union(StateFieldMask::ON_GROUND).union(StateFieldMask::CELL_COLLIDABLE),
        writes: StateFieldMask::POS_ALL.union(StateFieldMask::ON_GROUND).union(StateFieldMask::COLLISION_FLAGS),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Tick,
        op: KinematicOp::Branch,
    },
    RuleMeta {
        id: "body::jump",
        generator: "basis::body",
        reads: StateFieldMask::ON_GROUND.union(StateFieldMask::VEL_ALL).union(StateFieldMask::CELL_STATE).union(StateFieldMask::SPRINT_POSE),
        writes: StateFieldMask::VEL_ALL.union(StateFieldMask::FOOD_EXHAUSTION),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Tick,
        op: KinematicOp::Shift(0.42),
    },
    RuleMeta {
        id: "body::restitute_slime_bounce",
        generator: "basis::body",
        reads: StateFieldMask::VEL_Y.union(StateFieldMask::COLLISION_FLAGS).union(StateFieldMask::CELL_STATE),
        writes: StateFieldMask::VEL_Y,
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Zero,
        op: KinematicOp::Reflect(1.0),
    },
    RuleMeta {
        id: "body::restitute_bed_bounce",
        generator: "basis::body",
        reads: StateFieldMask::VEL_Y.union(StateFieldMask::COLLISION_FLAGS).union(StateFieldMask::CELL_STATE),
        writes: StateFieldMask::VEL_Y,
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Zero,
        op: KinematicOp::Reflect(0.66),
    },
    RuleMeta {
        id: "body::slime_low_vy_damp",
        generator: "basis::body",
        reads: StateFieldMask::VEL_ALL.union(StateFieldMask::ON_GROUND).union(StateFieldMask::CELL_STATE),
        writes: StateFieldMask::VEL_XZ,
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Zero,
        op: KinematicOp::Contract(0.4),
    },
    RuleMeta {
        id: "body::bubble_column_up",
        generator: "basis::body",
        reads: StateFieldMask::VEL_Y.union(StateFieldMask::CELL_STATE),
        writes: StateFieldMask::VEL_Y.union(StateFieldMask::FALL_DISTANCE),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Tick,
        op: KinematicOp::Shift(0.1),
    },
    RuleMeta {
        id: "body::bubble_column_down",
        generator: "basis::body",
        reads: StateFieldMask::VEL_Y.union(StateFieldMask::CELL_STATE),
        writes: StateFieldMask::VEL_Y.union(StateFieldMask::FALL_DISTANCE),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Tick,
        op: KinematicOp::Shift(-0.03),
    },
    RuleMeta {
        id: "body::climbable_clamp",
        generator: "basis::body",
        reads: StateFieldMask::VEL_ALL.union(StateFieldMask::CLIMBABLE_FLAG).union(StateFieldMask::SPRINT_POSE),
        writes: StateFieldMask::VEL_ALL.union(StateFieldMask::FALL_DISTANCE),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Tick,
        op: KinematicOp::Contract(CLIMBABLE_CLAMP_SPEED),
    },
    RuleMeta {
        id: "body::stuck_slowdown",
        generator: "basis::body",
        reads: StateFieldMask::POS_ALL.union(StateFieldMask::CELL_STATE),
        writes: StateFieldMask::STUCK_MULT.union(StateFieldMask::FALL_DISTANCE).union(StateFieldMask::VEL_ALL),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Tick,
        op: KinematicOp::Contract(0.25),
    },
    RuleMeta {
        id: "body::honey_slide",
        generator: "basis::body",
        reads: StateFieldMask::POS_ALL.union(StateFieldMask::VEL_Y).union(StateFieldMask::CELL_STATE),
        writes: StateFieldMask::VEL_Y.union(StateFieldMask::FALL_DISTANCE),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Tick,
        op: KinematicOp::Shift(-0.05),
    },
    RuleMeta {
        id: "body::fall_damage",
        generator: "basis::body",
        reads: StateFieldMask::FALL_DISTANCE.union(StateFieldMask::ON_GROUND).union(StateFieldMask::CELL_STATE),
        writes: StateFieldMask::HEALTH.union(StateFieldMask::FALL_DISTANCE),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Hazard,
        op: KinematicOp::Branch,
    },
    RuleMeta {
        id: "body::fall_cancel_medium",
        generator: "basis::body",
        reads: StateFieldMask::FLUID_FLAGS.union(StateFieldMask::CLIMBABLE_FLAG),
        writes: StateFieldMask::FALL_DISTANCE,
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Zero,
        op: KinematicOp::Reset(AxisMask::Y),
    },
    RuleMeta {
        id: "body::fall_cancel_landing",
        generator: "basis::body",
        reads: StateFieldMask::ON_GROUND.union(StateFieldMask::CELL_STATE).union(StateFieldMask::FALL_DISTANCE),
        writes: StateFieldMask::FALL_DISTANCE,
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Zero,
        op: KinematicOp::Reset(AxisMask::Y),
    },
    RuleMeta {
        id: "cell::door_toggle",
        generator: "basis::cell",
        reads: StateFieldMask::CELL_STATE,
        writes: StateFieldMask::CELL_STATE.union(StateFieldMask::CELL_COLLIDABLE),
        reversibility: Reversibility::SelfReversible,
        cost: CostClass::Zero,
        op: KinematicOp::Branch,
    },
    RuleMeta {
        id: "cell::trapdoor_toggle",
        generator: "basis::cell",
        reads: StateFieldMask::CELL_STATE,
        writes: StateFieldMask::CELL_STATE.union(StateFieldMask::CELL_COLLIDABLE),
        reversibility: Reversibility::SelfReversible,
        cost: CostClass::Zero,
        op: KinematicOp::Branch,
    },
    RuleMeta {
        id: "cell::fence_gate_toggle",
        generator: "basis::cell",
        reads: StateFieldMask::CELL_STATE,
        writes: StateFieldMask::CELL_STATE.union(StateFieldMask::CELL_COLLIDABLE),
        reversibility: Reversibility::SelfReversible,
        cost: CostClass::Zero,
        op: KinematicOp::Branch,
    },
    RuleMeta {
        id: "cell::lever_toggle",
        generator: "basis::cell",
        reads: StateFieldMask::CELL_STATE,
        writes: StateFieldMask::CELL_STATE.union(StateFieldMask::CELL_SIGNAL),
        reversibility: Reversibility::SelfReversible,
        cost: CostClass::Zero,
        op: KinematicOp::Branch,
    },
    RuleMeta {
        id: "cell::button_press",
        generator: "basis::clock",
        reads: StateFieldMask::CELL_STATE.union(StateFieldMask::CLOCK_TIMER),
        writes: StateFieldMask::CELL_STATE.union(StateFieldMask::CELL_SIGNAL).union(StateFieldMask::CLOCK_TIMER),
        reversibility: Reversibility::StateReversible,
        cost: CostClass::Tick,
        op: KinematicOp::Branch,
    },
    RuleMeta {
        id: "cell::pressure_plate_step",
        generator: "basis::clock",
        reads: StateFieldMask::POS_ALL.union(StateFieldMask::CELL_STATE),
        writes: StateFieldMask::CELL_STATE.union(StateFieldMask::CELL_SIGNAL).union(StateFieldMask::CLOCK_TIMER),
        reversibility: Reversibility::StateReversible,
        cost: CostClass::Tick,
        op: KinematicOp::Branch,
    },
    RuleMeta {
        id: "cell::piston_push_pull",
        generator: "piston",
        reads: StateFieldMask::CELL_STATE.union(StateFieldMask::CELL_SIGNAL).union(StateFieldMask::POS_ALL),
        writes: StateFieldMask::CELL_STATE.union(StateFieldMask::CELL_COLLIDABLE).union(StateFieldMask::POS_ALL),
        reversibility: Reversibility::SelfReversible,
        cost: CostClass::Tick,
        op: KinematicOp::Branch,
    },
    RuleMeta {
        id: "cell::shulker_lid_animate",
        generator: "block_hooks",
        reads: StateFieldMask::CELL_STATE.union(StateFieldMask::CLOCK_TIMER),
        writes: StateFieldMask::CELL_COLLIDABLE.union(StateFieldMask::POS_ALL),
        reversibility: Reversibility::StateReversible,
        cost: CostClass::Tick,
        op: KinematicOp::Branch,
    },
    RuleMeta {
        id: "cell::fluid_spread",
        generator: "basis::closure",
        reads: StateFieldMask::CELL_STATE.union(StateFieldMask::CLOCK_TIMER),
        writes: StateFieldMask::CELL_STATE.union(StateFieldMask::FLUID_FLAGS).union(StateFieldMask::CLOCK_TIMER),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Tick,
        op: KinematicOp::Produce,
    },
    RuleMeta {
        id: "cell::place_block",
        generator: "place",
        reads: StateFieldMask::INVENTORY_ITEM.union(StateFieldMask::CELL_STATE),
        writes: StateFieldMask::CELL_STATE.union(StateFieldMask::CELL_COLLIDABLE).union(StateFieldMask::INVENTORY_ITEM),
        reversibility: Reversibility::StateReversible,
        cost: CostClass::Resource,
        op: KinematicOp::Consume,
    },
    RuleMeta {
        id: "cell::mine_block",
        generator: "mining",
        reads: StateFieldMask::CELL_STATE.union(StateFieldMask::INVENTORY_ITEM),
        writes: StateFieldMask::CELL_STATE.union(StateFieldMask::CELL_COLLIDABLE).union(StateFieldMask::ENTITY_LIFECYCLE),
        reversibility: Reversibility::StateReversible,
        cost: CostClass::Tick,
        op: KinematicOp::Produce,
    },
    RuleMeta {
        id: "cell::fire_burn",
        generator: "fire",
        reads: StateFieldMask::CELL_STATE.union(StateFieldMask::RNG_STATE),
        writes: StateFieldMask::CELL_STATE.union(StateFieldMask::CELL_COLLIDABLE).union(StateFieldMask::FIRE_TICKS),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Hazard,
        op: KinematicOp::Consume,
    },
    RuleMeta {
        id: "cell::tnt_detonate",
        generator: "explosion",
        reads: StateFieldMask::CELL_STATE.union(StateFieldMask::POS_ALL).union(StateFieldMask::CLOCK_TIMER).union(StateFieldMask::RNG_STATE),
        writes: StateFieldMask::CELL_STATE.union(StateFieldMask::CELL_COLLIDABLE).union(StateFieldMask::POS_ALL).union(StateFieldMask::VEL_ALL).union(StateFieldMask::HEALTH).union(StateFieldMask::ENTITY_LIFECYCLE),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Permanent,
        op: KinematicOp::Consume,
    },
    RuleMeta {
        id: "cell::portal_teleport",
        generator: "portal_wire",
        reads: StateFieldMask::POS_ALL.union(StateFieldMask::CELL_STATE).union(StateFieldMask::DIMENSION_POS),
        writes: StateFieldMask::POS_ALL.union(StateFieldMask::DIMENSION_POS).union(StateFieldMask::CLOCK_TIMER),
        reversibility: Reversibility::StateReversible,
        cost: CostClass::Tick,
        op: KinematicOp::Branch,
    },
    RuleMeta {
        id: "cell::ender_pearl_land",
        generator: "pearl",
        reads: StateFieldMask::POS_ALL.union(StateFieldMask::VEL_ALL).union(StateFieldMask::CELL_COLLIDABLE),
        writes: StateFieldMask::POS_ALL.union(StateFieldMask::FALL_DISTANCE).union(StateFieldMask::HEALTH).union(StateFieldMask::ENTITY_LIFECYCLE),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Resource,
        op: KinematicOp::Consume,
    },
    RuleMeta {
        id: "cell::contact_damage",
        generator: "basis::body",
        reads: StateFieldMask::POS_ALL.union(StateFieldMask::CELL_STATE).union(StateFieldMask::FIRE_TICKS).union(StateFieldMask::AIR_SUPPLY),
        writes: StateFieldMask::HEALTH.union(StateFieldMask::FIRE_TICKS).union(StateFieldMask::FOOD_EXHAUSTION),
        reversibility: Reversibility::Irreversible,
        cost: CostClass::Hazard,
        op: KinematicOp::Branch,
    },
];

/// Zero-allocation backward query over [`LAW_RULES`] returning every rule writing any bit in `mask`.
pub fn rules_writing(mask: StateFieldMask) -> impl Iterator<Item = &'static RuleMeta> {
    LAW_RULES.iter().filter(move |r| r.writes.intersects(mask))
}

/// Zero-allocation backward query over [`LAW_RULES`] returning every rule reading any bit in `mask`.
pub fn rules_reading(mask: StateFieldMask) -> impl Iterator<Item = &'static RuleMeta> {
    LAW_RULES.iter().filter(move |r| r.reads.intersects(mask))
}

/// Zero-allocation query over [`LAW_RULES`] returning every rule with the given reversibility class.
pub fn rules_by_reversibility(rev: Reversibility) -> impl Iterator<Item = &'static RuleMeta> {
    LAW_RULES.iter().filter(move |r| r.reversibility == rev)
}

/// Zero-allocation query over [`BRANCH_RULES`] returning every discontinuity writing any bit in `mask`.
pub fn branches_writing(mask: StateFieldMask) -> impl Iterator<Item = &'static BranchRule> {
    BRANCH_RULES.iter().filter(move |b| b.writes.intersects(mask))
}

/// Zero-allocation query over [`BRANCH_RULES`] returning every discontinuity reading any bit in `mask`.
pub fn branches_reading(mask: StateFieldMask) -> impl Iterator<Item = &'static BranchRule> {
    BRANCH_RULES.iter().filter(move |b| b.reads.intersects(mask))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_writing_collidable_names_cell_mutators() {
        let ids: Vec<_> = rules_writing(StateFieldMask::CELL_COLLIDABLE).map(|r| r.id).collect();
        for expected in [
            "cell::door_toggle",
            "cell::trapdoor_toggle",
            "cell::fence_gate_toggle",
            "cell::piston_push_pull",
            "cell::shulker_lid_animate",
            "cell::place_block",
            "cell::mine_block",
        ] {
            assert!(ids.contains(&expected), "missing {expected} in {ids:?}");
        }
    }

    #[test]
    fn rules_writing_fall_distance_names_cancel_and_damage() {
        let ids: Vec<_> = rules_writing(StateFieldMask::FALL_DISTANCE).map(|r| r.id).collect();
        for expected in [
            "body::fall_damage",
            "body::fall_cancel_medium",
            "body::fall_cancel_landing",
        ] {
            assert!(ids.contains(&expected), "missing {expected} in {ids:?}");
        }
    }

    #[test]
    fn rules_by_reversibility_separates_toggles_from_tnt() {
        let ids: Vec<_> = rules_by_reversibility(Reversibility::SelfReversible).map(|r| r.id).collect();
        for expected in [
            "cell::lever_toggle",
            "cell::door_toggle",
            "cell::trapdoor_toggle",
            "cell::fence_gate_toggle",
            "cell::piston_push_pull",
        ] {
            assert!(ids.contains(&expected), "missing {expected} in {ids:?}");
        }
        assert!(!ids.contains(&"cell::tnt_detonate"));
    }

    #[test]
    fn branches_writing_vel_expose_exact_thresholds() {
        let xz: Vec<_> = branches_writing(StateFieldMask::VEL_XZ).collect();
        let y: Vec<_> = branches_writing(StateFieldMask::VEL_Y).collect();
        let cols: Vec<_> = branches_writing(StateFieldMask::COLLISION_FLAGS).collect();
        assert!(xz.iter().any(|b| b.threshold == HORIZONTAL_VELOCITY_SNAP_SQR && b.threshold == 9.0e-6));
        assert!(xz.iter().any(|b| b.threshold == SLIME_LOW_VY_DAMP_THRESHOLD && b.threshold == 0.1));
        assert!(y.iter().any(|b| b.threshold == VERTICAL_VELOCITY_SNAP && b.threshold == 0.003));
        assert!(cols.iter().any(|b| b.threshold == MINOR_HORIZONTAL_COLLISION_ANGLE_RAD && b.threshold == 0.13962633907794952));
        assert_eq!(BRANCH_RULES.len(), 11);
    }
}

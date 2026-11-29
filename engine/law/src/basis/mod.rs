//! The basis: a game of boxes that never rotate. A body is position, velocity, a box
//! and a row; the law is these generators run over rows, plus thin scars named in the
//! rows where Mojang breaks its own pattern.
//!
//! - `body`: per tick, velocity += input + gravity, move with `sweep`, velocity × drag.
//! - `sweep`: an AABB through a box set, axis by axis; step-up is the same sweep lifted.
//! - `ray`: DDA through cells, each clipped against its boxes.
//! - `clock`: one step toward a bound, read three ways -- a cooldown resting on the pin, a
//!   crossing that fires and lands, a phase that recurs (asked forward: `next_wake`, which the
//!   wheel calls to name a gait's next cause).
//! - `scale`: a base under a list of modifiers, in three phases or one written chain.
//! - `step`: one affine recurrence on an integer amount, saturating at the width.
pub mod body;
pub mod cell;
pub mod clock;
pub mod ray;
pub mod scale;
pub mod step;
pub mod sweep;

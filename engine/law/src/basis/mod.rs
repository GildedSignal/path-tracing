//! The basis: a game of boxes that never rotate. A body is position, velocity, a box
//! and a row; the law is these generators run over rows, plus thin scars named in the
//! rows where Mojang breaks its own pattern.
//!
//! - `body`: per tick, velocity += input + gravity, move with `sweep`, velocity × drag.
//! - `sweep`: an AABB through a box set, axis by axis; step-up is the same sweep lifted.
//! - `ray`: DDA through cells, each clipped against its boxes.
//! - `clock`: one integer recurrence, read four ways -- the value it steps to (`step`), a
//!   cooldown resting on the pin, a crossing that fires and lands, a phase that recurs (asked
//!   forward: `next_wake`, which the wheel calls to name a gait's next cause). The value reading
//!   was its own module until it was measured against this one.
//! - `closure`: `x = max(x0, max over neighbours (x - cost))` over a row per field, `(min, +)` for distance.
//! - `scale`: a base under a list of modifiers, in three phases or one written chain.
pub mod body;
pub mod cell;
pub mod closure;
pub mod clock;
pub mod meta;
pub mod ray;
pub mod scale;
pub mod sweep;

//! The speedrun timer's data and timing (FR-RUN): a Game's Categories, each a LiveSplit `.lss`
//! file (ADR 0012), and the timer that times a Run of one. No screens and no input here.
//!
//! A Run goes: [`files::list`] or [`files::load`] a [`Category`], make a [`Timer`] from it, call
//! [`Timer::split`] and the other controls, and hand the [`Run`] that [`Timer::reset`] returns to
//! [`files::record`], which gives back the Category to make the next Timer from.

mod best;
pub mod bindings;
mod category;
pub mod files;
pub mod live;
mod time;
mod timer;
mod xml;

pub use category::{Category, CategoryError, FinishedRun, Run, Split};
pub use time::TimeSpan;
pub use timer::{Comparison, Phase, Row, Standing, Timer};

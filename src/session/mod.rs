//! The embedded game session: an Embedded System's Game running on its libretro Core inside
//! Panthalassa's window (FR-EMB-*). The pure parts (input mapping, frame timing, audio rate control,
//! In-game Saves) live here, apart from the SDL parts, so they can be tested without a window.

pub mod border;
pub mod gl;
pub mod glx;
pub mod input;
pub mod ps2_card;
pub mod saves;
pub mod sdl;
pub mod states;
pub mod switch_saves;
pub mod switch_update;
pub mod timing;

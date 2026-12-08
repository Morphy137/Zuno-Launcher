//! Native building blocks of the dock (S2): the layered micro-notch / hot-zone window, the
//! click-through shadow window, WinEvent hooks (fullscreen, foreground, window changes) and the
//! system media session. Running-app detection lives in [`crate::window`]. The Tauri host only wires them together.

pub mod layered;
pub mod media;
pub mod notch;
pub mod thumbnails;
pub mod winevents;

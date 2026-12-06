//! Native building blocks of the dock (S2): the layered micro-notch / hot-zone window, the
//! click-through shadow window, WinEvent hooks (fullscreen, foreground, window changes), running
//! app detection and the system media session. The Tauri host only wires them together.

pub mod identity;
pub mod layered;
pub mod media;
pub mod notch;
pub mod windows;
pub mod winevents;

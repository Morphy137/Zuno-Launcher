//! Native building blocks of the dock (S2): the layered micro-notch / hot-zone window, the
//! click-through shadow window, WinEvent hooks (fullscreen, foreground, window changes) and the
//! system media session, and the UI-agnostic view model ([`view`]). Running-app detection lives
//! in [`crate::window`]. The app only wires them together and draws.

pub mod layered;
pub mod media;
pub mod notch;
pub mod thumbnails;
pub mod view;
pub mod volume;
pub mod winevents;

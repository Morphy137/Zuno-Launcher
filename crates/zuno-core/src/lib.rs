//! Zuno Launcher core. No UI framework dependency: the Tauri app is a thin host around this crate.

pub mod config;
pub mod geometry;
pub mod i18n;
#[cfg(windows)]
pub mod platform;
pub mod theme;

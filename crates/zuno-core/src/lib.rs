//! Zuno Launcher core. No UI framework dependency: the Tauri app is a thin host around this crate.

#[cfg(windows)]
pub mod autostart;
pub mod catalog;
pub mod config;
#[cfg(windows)]
pub mod dialog;
#[cfg(windows)]
pub mod dock;
mod fsutil;
pub mod geometry;
pub mod i18n;
#[cfg(windows)]
pub mod launch;
pub mod placement;
#[cfg(windows)]
pub mod platform;
pub mod recent;
pub mod theme;
pub mod widgets;
pub mod window;

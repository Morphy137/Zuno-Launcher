//! Zuno Launcher core. No UI framework dependency: the GPUI app (`zuno-app`) draws what this crate
//! models and reads.

#[cfg(feature = "agent-usage")]
pub mod agent_usage;
#[cfg(all(windows, feature = "agents"))]
pub mod agents;
#[cfg(any(feature = "agent-usage", feature = "agents"))]
pub mod antigravity;
#[cfg(windows)]
pub mod autostart;
pub mod catalog;
mod color;
pub mod config;
#[cfg(debug_assertions)]
mod dev_resources;
#[cfg(debug_assertions)]
pub use dev_resources::dev_resources_dir;
#[cfg(windows)]
pub mod dialog;
pub mod discord;
#[cfg(windows)]
pub mod dock;
pub mod ffi;
pub mod focus;
mod fsutil;
pub mod geometry;
pub mod github;
pub mod hub;
pub mod i18n;
pub mod icons;
#[cfg(windows)]
pub mod launch;
pub mod material;
pub mod material_preview;
pub mod money;
pub mod net;
pub mod open_apps;
pub mod personalize;
pub mod placement;
#[cfg(windows)]
pub mod platform;
pub mod rates;
pub mod recent;
pub mod theme;
pub mod tokens;
pub mod update;
pub mod user_themes;
pub mod widgets;
pub mod window;

//! One module per widget kind: its [`super::Spec`] and its card body.

pub mod agent_usage;
#[cfg(any(feature = "github", feature = "service-status"))]
pub mod netui;
pub mod github;
pub mod service_status;
#[cfg(feature = "focus")]
pub mod focus;
#[cfg(feature = "game-reminders")]
pub mod game_reminders;
#[cfg_attr(not(feature = "media"), path = "media_off.rs")]
pub mod media;
#[cfg_attr(not(feature = "open-apps"), path = "open_apps_off.rs")]
pub mod open_apps;
pub mod running_sets;
pub mod subscriptions;
#[cfg_attr(not(feature = "zuno-actions"), path = "zuno_actions_off.rs")]
pub mod zuno_actions;

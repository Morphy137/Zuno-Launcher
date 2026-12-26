//! One module per widget kind: its [`super::Spec`] and its card body.

pub mod agent_usage;
pub mod agents;
pub mod discord;
#[cfg(feature = "focus")]
pub mod focus;
#[cfg(feature = "game-reminders")]
pub mod game_reminders;
pub mod gauge;
pub mod github;
#[cfg_attr(not(feature = "media"), path = "media_off.rs")]
pub mod media;
// Agent usage borrows only its segmented choice.
#[cfg(any(feature = "github", feature = "agent-usage"))]
#[cfg_attr(not(feature = "github"), allow(dead_code))]
pub mod netui;
#[cfg_attr(not(feature = "open-apps"), path = "open_apps_off.rs")]
pub mod open_apps;
pub mod running_sets;
pub mod subscriptions;
#[cfg_attr(not(feature = "zuno-actions"), path = "zuno_actions_off.rs")]
pub mod zuno_actions;

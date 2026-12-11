//! One module per widget kind: its [`super::Spec`] and its card body.

pub mod media;
#[cfg_attr(not(feature = "open-apps"), path = "open_apps_off.rs")]
pub mod open_apps;
pub mod running_sets;
pub mod subscriptions;

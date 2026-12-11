//! One module per widget kind: its [`super::Spec`] and its card body.

pub mod media;
pub mod running_sets;
pub mod subscriptions;
#[cfg_attr(not(feature = "zuno-actions"), path = "zuno_actions_off.rs")]
pub mod zuno_actions;

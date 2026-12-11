//! One module per widget kind: its [`super::Spec`] and its card body.

#[cfg_attr(not(feature = "media"), path = "media_off.rs")]
pub mod media;
pub mod running_sets;
pub mod subscriptions;

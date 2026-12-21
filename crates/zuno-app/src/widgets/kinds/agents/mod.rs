//! Agents: live coding-agent sessions and their permission requests (Claude Code through its
//! hooks, Codex from its session files). Everything beyond the [`SPEC`] needs the `agents` feature;
//! nothing runs until the widget is placed.

#[cfg(feature = "agents")]
mod card;
#[cfg(feature = "agents")]
pub mod dock;
#[cfg(feature = "agents")]
pub mod feed;
#[cfg(feature = "agents")]
mod panel;
#[cfg(feature = "agents")]
pub mod settings;
#[cfg(feature = "agents")]
mod ui;

#[cfg(feature = "agents")]
pub use self::{
    card::desktop_card,
    panel::{hint, panel_card, rail},
};
use super::super::Spec;

pub const SPEC: Spec = Spec { key: "agents", label: "widgets.kind.agents", glyph: "shield" };

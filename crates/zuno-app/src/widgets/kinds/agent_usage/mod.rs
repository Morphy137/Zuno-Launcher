//! Agent usage: tokens and cost of the coding agents on this PC, read from their local logs.
//! Everything beyond the [`SPEC`] needs the `agent-usage` feature; nothing runs until the widget
//! is placed and one of its surfaces shows.

#[cfg(feature = "agent-usage")]
mod card;
#[cfg(feature = "agent-usage")]
pub mod currency;
#[cfg(feature = "agent-usage")]
pub mod dock;
#[cfg(feature = "agent-usage")]
pub mod feed;
#[cfg(feature = "agent-usage")]
mod format;
#[cfg(feature = "agent-usage")]
mod gauges;
#[cfg(feature = "agent-usage")]
mod panel;
#[cfg(feature = "agent-usage")]
pub mod settings;
#[cfg(feature = "agent-usage")]
pub mod ui;
#[cfg(feature = "agent-usage")]
mod views;

#[cfg(feature = "agent-usage")]
pub use self::{
    card::desktop_card,
    panel::{hint, panel_card, rail},
};
use super::super::Spec;

pub const SPEC: Spec = Spec { key: "agentUsage", label: "widgets.kind.agentUsage", glyph: "layers" };

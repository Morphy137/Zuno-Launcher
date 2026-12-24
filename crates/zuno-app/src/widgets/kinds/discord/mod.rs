//! Discord: direct messages and mentions read from Discord's Windows notifications. Zuno never
//! signs in, holds no token and sends nothing; a click anywhere opens the Discord app. Everything
//! beyond the [`SPEC`] needs the `discord` feature, and nothing runs until the widget is placed.

#[cfg(feature = "discord")]
mod card;
#[cfg(feature = "discord")]
pub mod feed;
#[cfg(feature = "discord")]
mod list;
#[cfg(feature = "discord")]
pub mod pieces;
#[cfg(feature = "discord")]
pub mod settings;
#[cfg(feature = "discord")]
pub mod ui;

#[cfg(feature = "discord")]
pub use self::card::{hint, own_card, rail};
use super::super::Spec;

pub const SPEC: Spec = Spec { key: "discord", label: "widgets.kind.discord", glyph: "text" };

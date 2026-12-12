//! GitHub: pull requests, CI and the contribution graph of the user's account. Everything beyond
//! the [`SPEC`] needs the `github` feature; nothing runs until the widget is placed.

use super::super::Spec;

pub const SPEC: Spec = Spec { key: "github", label: "widgets.kind.github", glyph: "github" };

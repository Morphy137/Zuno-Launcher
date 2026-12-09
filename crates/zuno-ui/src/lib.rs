//! Zuno's component library on GPUI. Surfaces (dock, hub, widgets, settings) compose these
//! components; none of them styles GPUI elements directly.
//!
//! - [`theme`]: `zuno_core`'s resolved theme as a GPUI global (colors, gradients, shadows, radii,
//!   fonts, interface size), switchable live.
//! - [`motion`]: the theme's durations and easings; values animate only while they change.
//! - [`assets`]: glyph SVGs and cached catalog icons; [`i18n`]: UI strings, switchable live.
//! - [`components`]: buttons, tiles, sections, fields, menus, overlays… each sets its
//!   accessibility role, label and focus behaviour here, once.
//!
//! Text input is the editing engine of `gpui-component` 0.13 (its headless core, `gpui-base`),
//! painted with Zuno's tokens.

#![cfg(windows)]

pub mod actions;
pub mod assets;
pub mod components;
pub mod i18n;
pub mod motion;
pub mod style;
pub mod theme;

pub use gpui_base::input::InputState;
pub use zuno_shell::gpui;

use zuno_core::{i18n::Language, tokens::ResolvedTheme};
use zuno_shell::gpui::App;

pub use crate::{assets::Assets, i18n::I18n, theme::Theme};

/// Installs the theme, the strings, the key bindings and the text input engine. Call once at
/// start-up, after `Application::with_assets(Assets::…)`.
pub fn init(tokens: ResolvedTheme, language: Language, cx: &mut App) {
    gpui_base::init(cx);
    let theme = Theme::new(tokens, &cx.text_system().all_font_names());
    cx.set_global(theme);
    cx.set_global(I18n::new(language));
    actions::bind(cx);
}

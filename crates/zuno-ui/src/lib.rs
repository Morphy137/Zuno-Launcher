//! Zuno's component library on GPUI. Surfaces (dock, hub, widgets, settings) compose these
//! components; none of them styles GPUI elements directly.
//!
//! - [`theme`]: `zuno_core`'s resolved theme as a GPUI global (colors, gradients, shadows, radii,
//!   fonts, interface size), switchable live.
//! - [`motion`]: the theme's durations and easings; values animate only while they change.
//! - [`marker`]: what marks one item of a group glides between them; lists enter in a cascade.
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
pub mod marker;
pub mod motion;
pub mod style;
pub mod surface;
pub mod theme;
mod veil;

pub use gpui_base::input::InputState;
pub use zuno_shell::gpui;

use zuno_core::{i18n::Language, tokens::ResolvedTheme};
use zuno_shell::gpui::App;

pub use crate::{assets::Assets, i18n::I18n, theme::Theme};

/// The system caret blink: like every Windows text box it stops after the caret timeout, so a
/// focused field does not repaint forever (idle CPU stays at zero).
fn cursor_blink() -> gpui_base::input::CursorBlink {
    use gpui_base::input::CursorBlink;
    use std::time::Duration;
    #[cfg(windows)]
    {
        let (interval, timeout) = zuno_core::platform::caret_blink();
        match interval {
            Some(ms) => CursorBlink::blinking(Duration::from_millis(ms.into()))
                .with_idle_timeout(Duration::from_millis(timeout.into())),
            None => CursorBlink::blinking(Duration::ZERO),
        }
    }
    #[cfg(not(windows))]
    CursorBlink::default().with_idle_timeout(Duration::from_secs(5))
}

/// Installs the theme, the strings, the key bindings and the text input engine. Call once at
/// start-up, after `Application::with_assets(Assets::…)`.
pub fn init(tokens: ResolvedTheme, language: Language, cx: &mut App) {
    gpui_base::init(cx);
    gpui_base::Theme::global_mut(cx).cursor_blink = cursor_blink();
    let theme = Theme::new(tokens, &cx.text_system().all_font_names());
    cx.set_global(theme);
    cx.set_global(I18n::new(language));
    actions::bind(cx);
}

//! Open apps left out of the build (no `open-apps` feature): nothing is listed, drawn or sampled.

use zuno_core::widgets::WidgetSize;
use zuno_shell::gpui::{AnyElement, App, SharedString, Window};

use super::super::{Actions, Host, Spec};

pub const SPEC: Spec = Spec { key: "openApps", label: "widgets.kind.openApps", glyph: "cpu" };

pub fn body(_: WidgetSize, _: Host, _: &Actions, _: &mut Window, _: &mut App) -> Vec<AnyElement> {
    Vec::new()
}

pub fn rail_hint(_: &App) -> SharedString {
    SharedString::default()
}

pub fn rail(_: &mut Window, _: &mut App) -> Vec<AnyElement> {
    Vec::new()
}

pub fn card_redraws(_: &App) -> bool {
    true
}

//! Open apps left out of the build (no `open-apps` feature): nothing is listed, drawn or sampled.

use zuno_core::widgets::WidgetSize;
use zuno_shell::gpui::{AnyElement, App, Context, SharedString, Window};

use super::super::Spec;

pub const ENABLED: bool = false;
pub const SPEC: Spec = Spec { key: "openApps", label: "widgets.kind.openApps", glyph: "cpu" };

pub fn body(_: WidgetSize, _: &mut Window, _: &mut App) -> Vec<AnyElement> {
    Vec::new()
}

pub fn observe<V: 'static>(_: impl Fn(&V) -> bool + 'static, _: &mut Context<V>) {}

pub fn in_hub(_: Option<isize>, _: &mut App) {}

pub fn on_desktop(_: Option<(i32, i32, i32, i32)>, _: &mut App) {}

pub fn rail_hint(_: &App) -> SharedString {
    SharedString::default()
}

pub fn rail(_: &mut App) -> Vec<AnyElement> {
    Vec::new()
}

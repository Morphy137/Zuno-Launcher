//! Stands in for [`zuno_actions.rs`](zuno_actions.rs) when the `zuno-actions` feature is off: the
//! kind is not [`available`](super::super::available), so none of this is reached.

use std::rc::Rc;

use zuno_core::widgets::{
    WidgetSize,
    zuno_actions::{Command, State, View},
};
use zuno_shell::gpui::{AnyElement, App, IntoElement as _, Pixels, Point, SharedString, Window, div};
use zuno_ui::Theme;

use super::super::Spec;
use crate::app::Modules;

pub const SPEC: Spec = Spec { key: "zunoActions", label: "widgets.kind.zunoActions", glyph: "dock" };

pub type Press = Rc<dyn Fn(String, &mut Window, &mut App)>;

pub fn press() -> Press {
    Rc::new(|_, _, _| {})
}

pub fn send(_: Command, _: &mut App) {}

pub fn edit(_: Option<String>, _: &mut App) {}

pub fn status(_: &State, _: Option<bool>, _: &App) -> SharedString {
    SharedString::default()
}

pub fn radius(_: WidgetSize) -> f32 {
    8.0
}

#[allow(clippy::too_many_arguments)]
pub fn card(
    _: &str,
    _: &View,
    _: WidgetSize,
    _: bool,
    _: Press,
    _: Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App)>,
    _: &mut Window,
    _: &mut App,
) -> AnyElement {
    div().into_any_element()
}

pub fn rail(_: &View, _: &Theme) -> AnyElement {
    div().into_any_element()
}

pub fn handle(_: &Modules, _: Command, _: &mut App) {}

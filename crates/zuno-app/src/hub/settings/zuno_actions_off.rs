//! Stands in for [`zuno_actions.rs`](zuno_actions.rs) when the `zuno-actions` feature is off: the
//! widget has no settings page.

use zuno_shell::gpui::{AnyElement, App, Context, IntoElement as _, Window, div};

use super::super::Hub;

pub struct Ui;

#[allow(clippy::unused_self)]
impl Ui {
    pub fn new(_: &mut Window, _: &mut Context<Hub>) -> Self {
        Self
    }

    pub fn stop(&mut self, _: &mut App) {}

    pub fn reset(&mut self, _: &mut App) {}
}

#[allow(clippy::unused_self)]
impl Hub {
    pub(in crate::hub) fn select_action_key(&mut self, _: &str, _: &mut Window, _: &mut Context<Self>) {}

    pub fn action_hotkey_probed(&mut self, _: &str, _: bool, _: &mut Context<Self>) {}
}

pub fn page(_: &mut Hub, _: &mut Window, _: &mut Context<Hub>) -> AnyElement {
    div().into_any_element()
}

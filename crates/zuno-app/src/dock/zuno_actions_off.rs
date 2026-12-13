//! Stands in for [`zuno_actions.rs`](zuno_actions.rs) when the `zuno-actions` feature is off: the
//! dock has no actions well.

use zuno_core::{config::Config, dock::view::DockView};
use zuno_shell::gpui::{AnyElement, App, Bounds, Context, Div, Pixels, Point, Window};
use zuno_ui::Theme;

use super::{Control, Dock};

pub const TIMER_PREVIEW: usize = 20;

#[derive(Default)]
pub struct Preview;

pub fn count(_: &DockView) -> Option<usize> {
    None
}

pub fn needs_room(_: &Config) -> bool {
    false
}

pub fn section_changed(_: &mut App) {}

#[allow(clippy::unused_self)]
impl Dock {
    pub(super) fn actions_click(&self, _: usize, _: &mut App) {}

    pub(super) fn actions_right_click(&mut self, _: Point<Pixels>, _: &mut Context<Self>) {}

    pub(super) fn actions_pointer(&mut self, _: Option<Control>, _: Point<Pixels>, _: &mut Context<Self>) {}

    pub(super) fn actions_leave(&mut self, _: &mut Context<Self>) {}

    pub(super) fn actions_timer(&mut self, _: &mut Context<Self>) {}

    pub(super) fn actions_open(&self) -> bool {
        false
    }

    pub(super) fn actions_close(&mut self, _: &mut Context<Self>) {}

    #[allow(clippy::too_many_arguments)]
    pub(super) fn actions_well(
        &self,
        _: Div,
        _: Div,
        _: f32,
        _: f32,
        _: &Theme,
        _: &mut Vec<(Control, Bounds<Pixels>)>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<AnyElement> {
        None
    }

    pub(super) fn render_actions_preview(
        &mut self,
        _: f32,
        _: f32,
        _: &Theme,
        _: &mut Window,
        _: &mut App,
    ) -> Option<(AnyElement, Bounds<Pixels>)> {
        None
    }
}

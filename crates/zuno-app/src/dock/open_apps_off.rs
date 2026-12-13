//! Open apps left out of the build: no well and no preview.

use zuno_shell::gpui::{AnyElement, App, Bounds, Context, Div, IntoElement as _, Pixels, Window};
use zuno_ui::Theme;

use super::{Control, Dock};

pub(super) const TIMER_PREVIEW: usize = 15;

#[derive(Default)]
pub struct Preview;

pub(super) fn well_width(_: &Window, _: &App) -> Option<f32> {
    None
}

pub(super) fn window_height(_: f32, _: &App) -> f32 {
    0.0
}

impl Dock {
    pub(super) fn observe_open_apps(_: &mut Context<Self>) {}

    pub(super) fn sync_open_apps(&self, _: &mut Context<Self>) {}

    pub(super) fn apps_hover(&mut self, _: Option<Control>, _: &mut Context<Self>) {}

    pub(super) fn apps_timer(&mut self, _: &mut Context<Self>) {}

    pub(super) fn apps_preview_open(&self) -> bool {
        false
    }

    pub(super) fn close_apps_preview(&mut self, _: &mut Context<Self>) {}

    pub(super) fn open_apps_well(&self, well: Div, _: &Theme, _: &mut Window, _: &mut Context<Self>) -> AnyElement {
        well.into_any_element()
    }

    pub(super) fn render_apps_preview(
        &mut self,
        _: f32,
        _: f32,
        _: &Theme,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<(AnyElement, Bounds<Pixels>)> {
        None
    }
}

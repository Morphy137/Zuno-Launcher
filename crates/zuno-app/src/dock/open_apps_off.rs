//! Open apps left out of the build: no well and no preview.

use zuno_shell::gpui::{App, Context, Div, Stateful, Window};
use zuno_ui::Theme;

use super::{Dock, flyout::Card};

pub(super) const TIMER_PREVIEW: usize = 15;

#[derive(Default)]
pub struct Preview;

pub(super) fn well_width(_: &App) -> Option<f32> {
    None
}

pub(super) fn icon_hits(_: &App) -> Vec<(usize, f32, f32)> {
    Vec::new()
}

impl Dock {
    pub(super) fn open_apps_click(&mut self, _: usize, _: &App) {}

    pub(super) fn sync_open_apps(&self, _: &mut Context<Self>) {}

    pub(super) fn open_apps_preview(&mut self, _: &mut Context<Self>) {}

    pub(super) fn leave_apps_preview(&mut self, _: &App) {}

    pub(super) fn apps_timer(&mut self, _: &mut Context<Self>) {}

    pub(super) fn apps_preview_open(&self) -> bool {
        false
    }

    pub(super) fn close_apps_preview(&mut self, _: &mut Context<Self>) {}

    pub(super) fn open_apps_well(
        &self,
        well: Stateful<Div>,
        _: &Theme,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Stateful<Div> {
        well
    }

    pub(super) fn render_apps_preview(
        &mut self,
        _: f32,
        _: f32,
        _: &Theme,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Card> {
        None
    }
}

//! Discord left out of the build: no well and no preview.

use zuno_shell::gpui::{App, Div, Window, div};
use zuno_ui::Theme;

use super::{Dock, flyout::Card, layout};

pub(super) fn well_width(_: &App) -> Option<f32> {
    None
}

impl Dock {
    pub(super) fn discord_well(&self, _: &Theme, _: &App) -> Div {
        div()
    }

    pub(super) fn discord_preview(
        &mut self,
        _: f32,
        _: &layout::Row,
        _: f32,
        _: &Theme,
        _: &Window,
        _: &App,
    ) -> Option<Card> {
        None
    }
}

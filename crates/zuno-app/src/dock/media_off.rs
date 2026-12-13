//! Stand-in for the dock's Music well in a build without the `media` feature. The source never
//! starts, so none of this is reached.

use zuno_core::dock::view::MediaView;
use zuno_shell::gpui::{AnyElement, App, Bounds, Context, Div, Pixels, Point, Stateful, Window};
use zuno_ui::Theme;

use super::{Control, Dock, layout};

pub(super) const WINDOW_HEIGHT: f32 = 124.0;
pub(super) const TIMER_PREVIEW: usize = 14;

#[derive(Default)]
pub struct State {
    pub art: crate::widgets::Artwork,
    pub well: Option<Bounds<Pixels>>,
}

impl Control {
    pub(super) fn is_media(self) -> bool {
        false
    }
}

pub(super) fn measure(_: Option<&MediaView>, _: impl Fn(&str, f32, bool) -> f32, _: &App) -> Option<layout::Media> {
    None
}

impl Dock {
    pub(super) fn hover_media(&mut self, _: &mut Context<Self>) {}

    pub(super) fn open_preview(&mut self, _: &mut Context<Self>) {}

    pub(super) fn preview_open(&self) -> bool {
        false
    }

    pub(super) fn close_preview(&mut self) {}

    pub(super) fn media_wheel(&mut self, _: Point<Pixels>, _: f32, _: &mut Context<Self>) -> bool {
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn media_well(
        &mut self,
        well: Stateful<Div>,
        _: &layout::Media,
        _: (f32, f32, f32),
        _: &Theme,
        _: &mut Vec<(Control, Bounds<Pixels>)>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Stateful<Div> {
        well
    }

    pub(super) fn media_click(&mut self, _: Control, _: &mut Context<Self>) {}

    pub(super) fn render_preview(
        &mut self,
        _: f32,
        _: &Theme,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<(AnyElement, Bounds<Pixels>)> {
        None
    }
}

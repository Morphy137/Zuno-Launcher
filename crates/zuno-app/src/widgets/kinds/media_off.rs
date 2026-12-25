//! Stand-in for the Music widget in a build without the `media` feature: nothing is watched or
//! drawn, and the config entry is kept.

use zuno_core::{
    config::Config,
    dock::media::MediaInfo,
    widgets::{MediaSettings, WidgetSize},
};
use zuno_shell::gpui::{AnyElement, App, Window};

use super::super::{Host, Spec};

pub const SPEC: Spec = Spec { key: "media", label: "widgets.kind.media", glyph: "music" };

#[derive(Default)]
pub struct Artwork {}

impl Artwork {
    pub fn clear(&mut self, _window: &mut Window) {}
}

pub fn added(_: &Config) -> Option<&MediaSettings> {
    None
}

pub fn sync_source(_: &App) {}

pub fn card_radius(_: Host, _: Option<&MediaInfo>, _: &App) -> f32 {
    8.0
}

pub fn body(
    _: Option<&MediaInfo>,
    _: Host,
    _: WidgetSize,
    _: f32,
    _: &mut Artwork,
    _: &mut Window,
    _: &mut App,
) -> Vec<AnyElement> {
    Vec::new()
}

pub fn rail(_: Option<&MediaInfo>, _: isize, _: &mut Artwork, _: &mut Window, _: &mut App) -> AnyElement {
    zuno_shell::gpui::IntoElement::into_any_element(zuno_shell::gpui::Empty)
}

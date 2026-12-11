//! Focus: a Pomodoro timer under a sky that follows the time of day.

pub mod card;
pub mod runtime;
pub mod scene;

use zuno_core::dock::view::FocusWell;
use zuno_shell::gpui::{
    App, Div, ParentElement as _, PathBuilder, PathStyle, Pixels, Point, SharedString, StrokeOptions, Styled as _,
    canvas, div, point, px,
};
use zuno_ui::{Theme, i18n::t_with, theme::hsla};

use super::super::Spec;

pub use card::{Place, card};
pub use runtime::{Command, Snapshot, command, shutdown, snapshot, sync};

pub const SPEC: Spec = Spec { key: "focus", label: "widgets.kind.focus", glyph: "focusCup" };

/// Size of the rail icon, logical px.
pub const RAIL: f32 = 48.0;

/// One line for the rail tooltip.
pub fn hint(snapshot: &Snapshot, cx: &App) -> SharedString {
    t_with(cx, "widgets.focus.hint", &[("name", &card::title(snapshot, cx)), ("time", &snapshot.time())])
}

/// What the dock shows: only while a session is under way and the user keeps it there.
pub fn dock_well(cx: &App) -> Option<FocusWell> {
    let snapshot = runtime::session(cx)?;
    Some(FocusWell { time: snapshot.time(), running: snapshot.running, scene: snapshot.scene })
}

/// The rail icon: the sky disc inside the progress ring of the phase.
pub fn rail_icon(snapshot: &Snapshot, theme: &Theme) -> Div {
    let track = theme.tokens().colors.track;
    let accent = scene::palette(snapshot.scene).accent;
    let progress = if snapshot.in_session { snapshot.progress } else { 0.0 };
    let width = theme.px(3.0);
    let radius = theme.px((RAIL - 3.0) / 2.0);
    let ring = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let arc = |turns: f32| -> Vec<Point<Pixels>> {
                let steps = 72;
                (0..=steps)
                    .map(|i| {
                        // From twelve o'clock, clockwise.
                        let a = (turns * i as f32 / steps as f32 - 0.25) * std::f32::consts::TAU;
                        point(center.x + radius * a.cos(), center.y + radius * a.sin())
                    })
                    .collect()
            };
            let stroke = || {
                PathBuilder::fill().with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: f32::from(width),
                    ..StrokeOptions::default()
                }))
            };
            for (turns, color, closed) in [(1.0, track, true), (progress, accent, false)] {
                if turns <= 0.0 {
                    continue;
                }
                let mut path = stroke();
                path.add_polygon(&arc(turns), closed);
                if let Ok(path) = path.build() {
                    window.paint_path(path, hsla(color));
                }
            }
        },
    )
    .absolute()
    .left(px(0.0))
    .top(px(0.0))
    .size_full();
    div().relative().flex_none().size(theme.px(RAIL)).child(ring).children(scene::disc(theme, snapshot.scene))
}

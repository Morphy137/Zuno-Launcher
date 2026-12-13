//! The folded panel's live icon: the current game inside a ring of how full its bar is, with the
//! reminder's type as a badge.

use zuno_core::{tokens::Shadow, widgets::games::GameReminders};
use zuno_shell::gpui::{
    AnyElement, App, IntoElement, ParentElement as _, PathBuilder, PathStyle, Pixels, Point, SharedString,
    StrokeOptions, Styled as _, canvas, div, point, px,
};
use zuno_ui::{Theme, components::Glyph, i18n::t, theme::hsla};

use super::{Now, accent, fraction, game_icon, time_text, type_glyph};

/// Diameter of the icon, logical px.
pub const SIZE: f32 = zuno_core::tokens::sizes::RAIL_TILE;
const STROKE: f32 = 3.4;

fn arc(center: Point<Pixels>, radius: f32, to: f32) -> Vec<Point<Pixels>> {
    let (cx, cy) = (f32::from(center.x), f32::from(center.y));
    let steps = 64;
    (0..=steps)
        .map(|i| {
            let a = (-90.0 + to * i as f32 / steps as f32).to_radians();
            point(px(cx + radius * a.cos()), px(cy + radius * a.sin()))
        })
        .collect()
}

/// The icon's content at `scale` (hover and press) and its one-line hint.
pub fn content(data: &GameReminders, scale: f32, cx: &mut App) -> (Vec<AnyElement>, SharedString) {
    let now = Now::of(data, "rail", false, cx);
    let Some(entry) = now.current().copied() else {
        let theme = Theme::of(cx);
        let glyph = Glyph::new("boltLine").size(18.0 * scale).color(hsla(theme.tokens().colors.glyph));
        return (vec![glyph.into_any_element()], t(cx, "games.empty"));
    };
    let hint = format!("{} · {}", entry.reminder.name, time_text(cx, &entry));
    let theme = Theme::of(cx);
    let icon = game_icon(theme, entry.game, 28.0 * scale, 8.0 * scale, cx);
    let c = &theme.tokens().colors;
    let color = accent(entry.game, theme);
    let (track, progress) = (hsla(c.track), fraction(&entry));
    let (width, radius) = (theme.px(STROKE * scale), theme.px((SIZE - STROKE) / 2.0 * scale));
    let ring = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            for (sweep, color) in [(360.0, track), (360.0 * progress, color)] {
                if sweep <= 0.0 {
                    continue;
                }
                let mut path = PathBuilder::fill().with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: f32::from(width),
                    ..Default::default()
                }));
                path.add_polygon(&arc(bounds.center(), f32::from(radius), sweep), sweep >= 360.0);
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full();
    let badge = div()
        .absolute()
        .right_0()
        .bottom_0()
        .size(theme.px(16.0 * scale))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(hsla(c.card_solid))
        .shadow(vec![theme.shadow(&Shadow::new(0.0, 1.0, 2.0, c.shadow_popup))])
        .child(Glyph::new(type_glyph(&entry.reminder.schedule)).size(10.0 * scale).color(color));
    (vec![ring.into_any_element(), icon, badge.into_any_element()], hint.into())
}

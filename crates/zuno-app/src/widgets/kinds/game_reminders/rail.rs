//! The folded panel's live icon: the current game inside a ring of how full its bar is, with the
//! reminder's type as a badge.

use zuno_core::{tokens::Shadow, widgets::games::GameReminders};
use zuno_shell::gpui::{AnyElement, App, IntoElement, ParentElement as _, SharedString, Styled as _, div};
use zuno_ui::{Theme, components::Glyph, i18n::t, theme::hsla};

use super::{super::gauge, Now, accent, fraction, game_icon, time_text, type_glyph};

/// Diameter of the icon, logical px.
pub const SIZE: f32 = zuno_core::tokens::sizes::RAIL_TILE;
const STROKE: f32 = 3.4;

/// The icon's content at `scale` (hover and press) and its one-line hint.
pub fn content(data: &GameReminders, scale: f32, cx: &mut App) -> (Vec<AnyElement>, SharedString) {
    let now = Now::of(data, "rail", false, cx);
    let (game, progress, glyph, hint) = if let Some(entry) = now.current() {
        let hint = format!("{} · {}", entry.reminder.name, time_text(cx, entry));
        (entry.game, fraction(entry), type_glyph(&entry.reminder.schedule), hint)
    } else if let Some(game) = now.resting {
        (game, 1.0, "checkCircleFilled", format!("{} · {}", game.name, t(cx, "games.allDone")))
    } else {
        let theme = Theme::of(cx);
        let color = hsla(theme.tokens().colors.glyph);
        let ring = gauge::ring(theme, SIZE * scale, 3.0 * scale, 0.0, color, color.opacity(0.15));
        let glyph = Glyph::new("boltLine").size(18.0 * scale).color(color);
        return (vec![ring, glyph.into_any_element()], t(cx, "games.empty"));
    };
    let theme = Theme::of(cx);
    let icon = game_icon(theme, game, 28.0 * scale, 14.0 * scale, cx);
    let c = &theme.tokens().colors;
    let color = accent(game, theme);
    let badge_color = if now.current().is_none() { hsla(c.success) } else { color };
    let ring = gauge::ring(theme, SIZE * scale, STROKE * scale, progress, color, hsla(c.track));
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
        .child(Glyph::new(glyph).size(10.0 * scale).color(badge_color));
    (vec![ring, icon, badge.into_any_element()], hint.into())
}

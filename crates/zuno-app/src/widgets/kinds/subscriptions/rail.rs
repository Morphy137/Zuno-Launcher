//! The folded panel's 48 px icon: the next logo inside its cycle ring, amber while the charge is
//! within the highlight, with its days as a badge.

use zuno_core::{tokens::Shadow, widgets::subs::Data};
use zuno_shell::gpui::{AnyElement, App, IntoElement, ParentElement as _, SharedString, Styled as _, div};
use zuno_ui::{Theme, components::Glyph, i18n::t, theme::hsla};

use super::{amber, logo, renewal, ring, short_days};

/// Diameter of the icon, logical px.
pub const SIZE: f32 = 48.0;
const STROKE: f32 = 3.4;

/// The icon's content at `scale` (hover and press) and its one-line hint.
pub fn content(data: &Data, scale: f32, cx: &App) -> (Vec<AnyElement>, SharedString) {
    let theme = Theme::of(cx);
    let c = &theme.tokens().colors;
    let Some(next) = data.next() else {
        let glyph = Glyph::new("calendar").size(18.0 * scale).color(hsla(c.glyph));
        return (vec![glyph.into_any_element()], t(cx, "widgets.subscriptions.none"));
    };
    let soon = data.soon(next.days);
    let color = if soon { amber(theme) } else { hsla(c.accent) };
    let ring = ring(theme, SIZE * scale, STROKE * scale, next.progress, color, hsla(c.track));
    let inner = 30.0 * scale;
    let logo = logo(theme, next, inner, inner * 0.28);
    let badge = div()
        .absolute()
        .right(theme.px(-2.0 * scale))
        .bottom(theme.px(-1.0 * scale))
        .min_w(theme.px(20.0 * scale))
        .h(theme.px(16.0 * scale))
        .px(theme.px(4.0 * scale))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.px(8.0 * scale))
        .bg(color)
        .shadow(vec![theme.shadow(&Shadow { spread: 2.0, ..Shadow::new(0.0, 0.0, 0.0, c.panel) })])
        .text_size(theme.px(9.0 * scale))
        .font_weight(theme.semibold())
        .text_color(hsla(c.text_on_accent))
        .child(short_days(next.days, cx));
    let hint = format!("{} · {}", next.name, renewal(next.days, cx));
    (vec![ring, logo, badge.into_any_element()], hint.into())
}

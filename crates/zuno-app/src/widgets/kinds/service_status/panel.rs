//! The panel card (also the small desktop card) and the folded panel's ring.

use zuno_core::{net::time::local_clock, service_status::Health};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    actions::{CONTEXT, ShowContextMenu},
    i18n::{plural, t, t_with},
    style::{focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    feed::{self, Overview},
    parts::{self, logo, short_incident},
};
use crate::widgets::kinds::netui::{self, Look, OnMenu, icon};

/// "Claude · API errors" or "All services up".
fn headline(overview: &Overview, cx: &App) -> (SharedString, Health) {
    match overview.worst() {
        Some(row) => {
            let short = row.incident.as_ref().map(|i| short_incident(&i.name)).unwrap_or_else(|| row.description.clone());
            let health = row.health;
            (if short.is_empty() { row.name.clone().into() } else { format!("{} · {short}", row.name).into() }, health)
        }
        None if overview.rows.iter().all(|r| !r.known) => (t(cx, "widgets.serviceStatus.checking"), Health::Unknown),
        None => (t(cx, "widgets.serviceStatus.allUp"), Health::Up),
    }
}

/// The time on the right of the header: when the incident began, else the last check.
fn stamp(overview: &Overview) -> Option<String> {
    let at = overview.worst().and_then(|r| r.incident.as_ref()).map(|i| i.started).unwrap_or(overview.checked_at);
    (at > 0).then(|| local_clock(at))
}

fn tile(look: &Look, row: &feed::Row) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .gap(look.px(5.0))
        .child(logo(look, row, 24.0))
        .child(div().w_full().px(look.px(2.0)).child(parts::day_bars(look, &row.series, 12, 5.0, 1.0)))
}

/// The card of the panel: the incident line and a 2 × 3 grid of services.
pub fn panel_card(on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    let focus = focus_handle(&ElementId::from("status-panel-card"), window, cx);
    let ring = focus_visible(&focus, window);
    let look = Look::new(cx);
    let overview = feed::overview(cx).unwrap_or_default();
    let theme = &look.theme;
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    let (text, health) = headline(&overview, cx);
    let header = div()
        .flex()
        .items_center()
        .gap(look.px(6.0))
        .child(icon(&look, "pulse", 14.0, look.health_text(health)))
        .child(look.clipped(text, 10.0, look.health_text(health)).font_weight(look.semibold()).flex_1())
        .children(stamp(&overview).map(|s| look.text(s, 10.0, look.tertiary())));
    let rows: Vec<_> = overview.rows.iter().take(6).collect();
    let grid = div().flex().flex_col().gap(look.px(10.0)).children(
        rows.chunks(3).map(|line| {
            let mut row = div().flex().gap(look.px(8.0));
            for r in line {
                row = row.child(tile(&look, r));
            }
            // A short last line keeps its tiles the width of the others.
            for _ in line.len()..3 {
                row = row.child(div().flex_1());
            }
            row
        }),
    );
    let key = on_menu.clone();
    div()
        .id("status-panel-card")
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .when(ring, |el| el.child(focus_ring(theme, look.px(8.0), 1.0)))
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(look.px(12.0))
        .p(look.px(12.0))
        .rounded(look.px(8.0))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .text_color(hsla(c.text_primary))
        .child(header)
        .child(grid)
        .on_mouse_down(MouseButton::Right, move |e, window, cx| on_menu(e.position, window, cx))
        .on_action(move |_: &ShowContextMenu, window, cx| key(window.mouse_position(), window, cx))
        .into_any_element()
}

/// The rail's tooltip.
pub fn hint(cx: &App) -> SharedString {
    let Some(overview) = feed::overview(cx) else { return SharedString::default() };
    match overview.worst() {
        Some(row) => {
            let more = overview.problems().saturating_sub(1);
            let text = row.incident.as_ref().map(|i| i.name.clone()).unwrap_or_else(|| row.description.clone());
            let line = format!("{}: {text}", row.name);
            if more > 0 { format!("{line} (+{more})").into() } else { line.into() }
        }
        None if overview.rows.iter().all(|r| !r.known) => t(cx, "widgets.serviceStatus.checking"),
        None => plural(cx, "widgets.serviceStatus.upCount", overview.rows.len() as u64, &[]),
    }
}

/// The folded panel's icon: a ring split by how many services are up, degraded or down, and a
/// pulse in the worst state's colour.
pub fn rail(cx: &mut App) -> Vec<AnyElement> {
    let look = Look::new(cx);
    let overview = feed::overview(cx).unwrap_or_default();
    let total = overview.rows.len().max(1) as f32;
    let count = |h: Health| overview.rows.iter().filter(|r| r.health == h).count() as f32 / total;
    let unknown = overview.rows.iter().filter(|r| r.health == Health::Unknown).count() as f32 / total;
    let worst = overview.rows.iter().map(|r| r.health).max().unwrap_or(Health::Unknown);
    let parts = vec![
        (count(Health::Up), look.ok()),
        (count(Health::Degraded), look.warn()),
        (count(Health::Down), look.bad()),
        (unknown, look.ink(0.12)),
    ];
    let track = look.ink(0.08);
    let glyph = if worst == Health::Up { look.ok_text() } else { look.health_text(worst) };
    vec![
        div()
            .relative()
            .flex_none()
            .size(look.px(48.0))
            .flex()
            .items_center()
            .justify_center()
            .child(netui::ring(&look, 48.0, 3.4, parts, track))
            .child(icon(&look, "pulse", 20.0, glyph))
            .into_any_element(),
    ]
}

#[allow(dead_code)]
fn ago_hint(overview: &Overview, cx: &App) -> SharedString {
    t_with(cx, "widgets.serviceStatus.checked", &[("when", &parts::ago_text(cx, zuno_core::net::time::unix_now() - overview.checked_at))])
}

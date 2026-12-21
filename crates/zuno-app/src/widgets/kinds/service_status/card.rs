//! The desktop card: uptime over the range, the incident, every service with its bars and the
//! user's URLs. Small is the panel's card.

use zuno_core::{
    net::time::{local_clock, unix_now},
    service_status::Health,
    widgets::{ServiceStatusSettings, WidgetSize},
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    actions::{CONTEXT, ShowContextMenu},
    components::ScrollArea,
    i18n::{plural, t, t_with},
    style::{Feedback as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    feed::{self, Overview, Row},
    panel,
    parts::{self, ago_text, logo},
};
use crate::widgets::kinds::netui::{self, Look, OnMenu, icon};

pub fn desktop_card(
    _settings: &ServiceStatusSettings,
    size: WidgetSize,
    on_menu: OnMenu,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    if size == WidgetSize::Small {
        return panel::desktop_small_card(on_menu, window, cx);
    }
    let look = Look::of(zuno_ui::Theme::for_window(window, cx).clone());
    let overview = feed::overview(cx).unwrap_or_default();
    let theme = &look.theme;
    let c = &theme.tokens().colors;
    let large = size == WidgetSize::Large;
    let gap = if large { 14.0 } else { 12.0 };
    let key = on_menu.clone();

    let services = overview.rows.iter().filter(|r| r.official).count() + overview.urls().count();
    let sub = if overview.checked_at > 0 {
        t_with(
            cx,
            "widgets.serviceStatus.summary",
            &[
                ("services", &plural(cx, "widgets.serviceStatus.services", services as u64, &[])),
                ("when", &ago_text(cx, unix_now() - overview.checked_at).to_lowercase()),
            ],
        )
    } else {
        t(cx, "widgets.serviceStatus.checking")
    };
    let uptime = overview.uptime().map_or_else(|| "—".to_string(), |u| format!("{u:.1}%"));
    let head = div()
        .flex_none()
        .flex()
        .items_start()
        .justify_between()
        .child(
            div()
                .flex()
                .flex_col()
                .child(look.text(t(cx, "widgets.kind.serviceStatus"), 13.0, look.primary()).font_weight(look.bold()))
                .child(look.text(sub, 9.0, look.tertiary())),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .child(look.text(uptime, 14.0, look.primary()).font_weight(look.bold()))
                .child(look.text(
                    t_with(cx, "widgets.serviceStatus.uptimeRange", &[("days", &overview.range_days)]),
                    9.0,
                    look.tertiary(),
                )),
        );

    let mut body = div().w_full().flex_1().h_full().min_h_0().flex().flex_col().gap(look.px(gap)).child(head);
    if let Some(row) = overview.worst() {
        body = body.child(incident(&look, row, cx));
    }
    if overview.rows.is_empty() {
        body = body.child(div().w_full().flex_1().min_h_0().flex().items_center().justify_center().child(look.text(
            t(cx, "widgets.serviceStatus.empty"),
            11.0,
            look.tertiary(),
        )));
    } else {
        let mut rows_box =
            div().w_full().min_w_0().pl(look.px(4.0)).pr(look.px(14.0)).flex().flex_col().gap(look.px(gap));
        let official: Vec<&Row> = overview.official().collect();
        if !official.is_empty() {
            rows_box = rows_box.child(div().flex().flex_col().gap(look.px(9.0)).children(
                official.iter().enumerate().map(|(i, r)| service_row(&look, r, ("status-official", i), true)),
            ));
        }
        let urls: Vec<&Row> = overview.urls().collect();
        if !urls.is_empty() {
            rows_box = rows_box.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(look.px(9.0))
                    .child(
                        look.text(t(cx, "widgets.serviceStatus.yourUrls"), 9.0, look.tertiary())
                            .font_weight(look.bold()),
                    )
                    .children(urls.iter().enumerate().map(|(i, r)| service_row(&look, r, ("status-url", i), false))),
            );
        }
        body = body
            .child(
                ScrollArea::new("service-status-desktop-scroll")
                    .flex_1()
                    .min_h_0()
                    .ml(look.px(-4.0))
                    .mr(look.px(-14.0))
                    .child(rows_box),
            )
            .child(axis(&look, &overview, cx));
    }

    let focus = focus_handle(&ElementId::from("status-desktop-card"), window, cx);
    let ring = focus_visible(&focus, window);
    let corner = look.px(look.theme.corners(14.0));
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    div()
        .id("status-desktop-card")
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .w_full()
        .min_w_0()
        .h_full()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .p(look.px(if large { 20.0 } else { 16.0 }))
        .rounded(corner)
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .text_color(hsla(c.text_primary))
        .child(body)
        .when(ring, |el| el.child(focus_ring(theme, corner, 1.0)))
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            on_menu(e.position, window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| key(window.mouse_position(), window, cx))
        .into_any_element()
}

/// The incident row: the service's mark, what is wrong, since when, and a link to its page.
fn incident(look: &Look, row: &Row, cx: &App) -> Div {
    let color = look.health_text(row.health);
    let title = row.incident.as_ref().map_or_else(|| row.description.clone(), |i| i.name.clone());
    let since = row.incident.as_ref().map(|i| local_clock(i.started));
    let detail = match since {
        Some(since) => {
            t_with(cx, "widgets.serviceStatus.since", &[("name", &row.name), ("time", &since), ("host", &row.host)])
        }
        None => format!("{} · {}", row.name, row.host).into(),
    };
    let link =
        row.incident.as_ref().map(|i| i.link.clone()).filter(|l| !l.is_empty()).unwrap_or_else(|| row.link.clone());
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(look.px(10.0))
        .child(logo(look, row, 28.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(look.clipped(title, 12.0, color).font_weight(look.semibold()))
                .child(look.clipped(detail, 9.0, look.tertiary())),
        )
        .child(icon(look, "pulse", 20.0, color))
        .child(
            div()
                .id("status-incident-open")
                .m(look.px(-3.0))
                .p(look.px(3.0))
                .rounded(look.theme.radius_control())
                .pressable(&look.theme)
                .child(
                    zuno_ui::components::Glyph::new("arrowUpRight").size(14.0 * look.scale()).color(look.secondary()),
                )
                .on_click(move |_, _, _| netui::open(link.clone())),
        )
}

/// One service: mark, name, its days and the uptime (or latency for a URL).
fn service_row(look: &Look, row: &Row, id: (&'static str, usize), official: bool) -> impl IntoElement {
    let value = if official {
        row.series.uptime.map_or_else(|| "—".to_string(), |u| format!("{u:.1}%"))
    } else {
        row.latency_ms.map_or_else(|| "—".to_string(), |ms| format!("{ms} ms"))
    };
    let color = if row.health == Health::Up || row.health == Health::Unknown {
        look.secondary()
    } else {
        look.health_text(row.health)
    };
    let link = row.link.clone();
    div()
        .id(ElementId::from(id))
        .flex()
        .items_center()
        .gap(look.px(10.0))
        .mx(look.px(-4.0))
        .px(look.px(4.0))
        .rounded(look.theme.radius_control())
        .pressable(&look.theme)
        .child(div().flex_none().w(look.px(16.0)).flex().justify_center().child(logo(look, row, 15.0)))
        .child(look.clipped(row.name.clone(), 11.0, look.primary()).w(look.px(74.0)).flex_none())
        .child(div().flex_1().min_w_0().child(parts::day_bars(look, &row.series, 60, 11.0, 1.0)))
        .child(
            div()
                .flex_none()
                .w(look.px(48.0))
                .flex()
                .justify_end()
                .child(look.text(value, 10.0, color).font_weight(look.semibold())),
        )
        .on_click(move |_, _, _| netui::open(link.clone()))
}

fn axis(look: &Look, overview: &Overview, cx: &App) -> Div {
    div()
        .flex_none()
        .flex()
        .justify_between()
        .pl(look.px(100.0))
        .pr(look.px(58.0))
        .child(look.text(
            t_with(cx, "widgets.serviceStatus.daysAgo", &[("days", &overview.range_days)]),
            9.0,
            look.tertiary(),
        ))
        .child(look.text(t(cx, "widgets.serviceStatus.today"), 9.0, look.tertiary()))
}

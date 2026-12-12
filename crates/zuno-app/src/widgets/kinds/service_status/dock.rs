//! The dock well (the service with a problem, or a summary) and the preview that opens under it.
//! The dock places both (`dock::netflyout`).

use zuno_core::{
    net::time::local_clock,
    service_status::Health,
    tokens::Shadow,
    widgets::service_status::DockShows,
};
use zuno_shell::gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, rgb,
};
use zuno_ui::{
    Theme,
    i18n::{plural, t, t_with},
    theme::hsla,
};

use super::{
    feed::{self, Overview, Row},
    parts::{day_bars, logo, short_incident},
};
use crate::{
    state::Store,
    widgets::kinds::netui::{self, Look, icon},
};

pub const PREVIEW_W: f32 = 264.0;
const PAD_LEFT: f32 = 6.0;
const PAD_RIGHT: f32 = 12.0;
const GAP: f32 = 8.0;
const MARK: f32 = 22.0;

/// The picture to draw a well for, when the widget is placed and the settings want it shown now.
pub fn shows(cx: &App) -> Option<Overview> {
    let settings = Store::of(cx).config.service_status()?;
    let overview = feed::overview(cx)?;
    match settings.dock {
        DockShows::Never => None,
        DockShows::Always => Some(overview),
        DockShows::Incidents => overview.worst().is_some().then_some(overview),
    }
}

/// The two lines of the well: the service and what is wrong, or the summary.
pub fn lines(overview: &Overview, cx: &App) -> (SharedString, SharedString, Health) {
    match overview.worst() {
        Some(row) => {
            let small = row.incident.as_ref().map(|i| short_incident(&i.name)).unwrap_or_else(|| row.description.clone());
            (row.name.clone().into(), small.into(), row.health)
        }
        None if overview.rows.iter().all(|r| !r.known) => (t(cx, "widgets.kind.serviceStatus"), t(cx, "widgets.serviceStatus.checking"), Health::Unknown),
        None => (
            t(cx, "widgets.serviceStatus.allUp"),
            plural(cx, "widgets.serviceStatus.services", overview.rows.len() as u64, &[]),
            Health::Up,
        ),
    }
}

/// Texts the well measures: the widest of the two lines at their sizes.
pub fn measurements(overview: &Overview, cx: &App) -> [(SharedString, f32, bool); 2] {
    let (big, small, _) = lines(overview, cx);
    [(big, 11.0, true), (small, 9.0, false)]
}

/// The well's width, given the widest text.
pub fn width(text: f32) -> f32 {
    PAD_LEFT + 18.0 + GAP + MARK + 4.0 + GAP + text.ceil().min(120.0) + PAD_RIGHT
}

/// The inside of the well, `height` tall.
pub fn well(theme: Theme, height: f32, overview: &Overview, cx: &App) -> Div {
    let look = Look::of(theme);
    let (big, small, health) = lines(overview, cx);
    let row = overview.worst().or(overview.rows.first());
    let color = look.health_text(health);
    let mark = row.map(|row| {
        div()
            .flex_none()
            .relative()
            .size(look.px(MARK + 4.0))
            .flex()
            .items_center()
            .justify_center()
            .child(netui::ring(&look, MARK + 4.0, 2.0, vec![(1.0, look.health(health))], look.ink(0.1)))
            .child(logo(&look, row, MARK - 4.0))
    });
    div()
        .absolute()
        .left_0()
        .top_0()
        .h(look.px(height))
        .flex()
        .items_center()
        .gap(look.px(GAP))
        .pl(look.px(PAD_LEFT))
        .child(icon(&look, "pulse", 18.0, color))
        .children(mark)
        .child(
            div()
                .flex()
                .flex_col()
                .child(look.text(big, 11.0, look.primary()).font_weight(look.semibold()).line_height(look.px(13.0)))
                .child(look.text(small, 9.0, color).line_height(look.px(11.0))),
        )
}

/// What the preview holds, for the dock's window height.
pub fn preview_height(overview: &Overview) -> f32 {
    if overview.worst().is_some() { 118.0 } else { 40.0 + overview.rows.len().min(6) as f32 * 24.0 }
}

/// The preview card's content: the incident with its days and the others, or a short list.
pub fn preview(theme: &Theme, overview: &Overview, cx: &App) -> AnyElement {
    let look = Look::of(theme.clone());
    let c = &theme.tokens().colors;
    let _ = c;
    match overview.worst() {
        Some(row) => incident_preview(&look, overview, row, cx),
        None => list_preview(&look, overview, cx),
    }
}

fn incident_preview(look: &Look, overview: &Overview, row: &Row, cx: &App) -> AnyElement {
    let color = look.health_text(row.health);
    let title = row.incident.as_ref().map_or_else(|| row.description.clone(), |i| i.name.clone());
    let detail = match &row.incident {
        Some(i) => t_with(cx, "widgets.serviceStatus.sinceShort", &[("name", &row.name), ("time", &local_clock(i.started))]),
        None => row.name.clone().into(),
    };
    let link = row.incident.as_ref().map(|i| i.link.clone()).filter(|l| !l.is_empty()).unwrap_or_else(|| row.link.clone());
    let others: Vec<&Row> = overview.rows.iter().filter(|r| r.id != row.id && !r.health.is_problem()).collect();
    let stack = div().flex_none().flex().children(others.iter().take(5).enumerate().map(|(i, r)| {
        div()
            .flex_none()
            .ml(look.px(if i == 0 { 0.0 } else { -4.0 }))
            .size(look.px(16.0))
            .rounded_full()
            .bg(rgb(0xFFFFFF))
            .shadow(vec![look.theme.ring(look.theme.tokens().colors.card_stroke)])
            .flex()
            .items_center()
            .justify_center()
            .child(logo(look, r, 11.0))
    }));
    div()
        .flex()
        .flex_col()
        .gap(look.px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(look.px(8.0))
                .child(logo(look, row, 26.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(look.clipped(title, 11.0, look.primary()).font_weight(look.semibold()))
                        .child(look.clipped(detail, 9.0, color)),
                )
                .child(
                    div()
                        .id("status-preview-open")
                        .cursor_pointer()
                        .child(zuno_ui::components::Glyph::new("arrowUpRight").size(14.0).color(look.secondary()))
                        .on_click(move |_, _, _| netui::open(link.clone())),
                ),
        )
        .child(day_bars(look, &row.series, 30, 10.0, 1.0))
        .when_some((!others.is_empty()).then_some(others.len()), |el, n| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(look.px(6.0))
                    .child(stack)
                    .child(look.text(plural(cx, "widgets.serviceStatus.othersUp", n as u64, &[]), 9.0, look.tertiary())),
            )
        })
        .into_any_element()
}

fn list_preview(look: &Look, overview: &Overview, cx: &App) -> AnyElement {
    let rows = overview.rows.iter().take(6).enumerate().map(|(i, r)| {
        let link = r.link.clone();
        let value = r.series.uptime.map_or_else(|| "—".to_string(), |u| format!("{u:.1}%"));
        div()
            .id(("status-preview-row", i))
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(look.px(8.0))
            .h(look.px(24.0))
            .child(logo(look, r, 16.0))
            .child(look.clipped(r.name.clone(), 11.0, look.primary()).flex_1())
            .child(look.text(value, 10.0, look.secondary()))
            .on_click(move |_, _, _| netui::open(link.clone()))
    });
    div()
        .flex()
        .flex_col()
        .gap(look.px(4.0))
        .child(look.text(t(cx, "widgets.serviceStatus.allUp"), 11.0, look.ok_text()).font_weight(look.semibold()))
        .children(rows)
        .into_any_element()
}

/// The shadow of the preview card, as the other previews draw it.
pub fn shadows(theme: &Theme) -> Vec<zuno_shell::gpui::BoxShadow> {
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.popup_shadows(10.0, 28.0, c.shadow_popup));
    let _ = Shadow::new(0.0, 0.0, 0.0, c.shadow_popup);
    let _ = hsla(c.card_solid);
    shadows
}

use zuno_shell::gpui::prelude::FluentBuilder as _;

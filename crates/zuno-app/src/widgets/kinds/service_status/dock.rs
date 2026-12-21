//! The dock well (the service with a problem, or a summary) and the preview that opens under it.
//! The dock places both (`dock::netflyout`).

use zuno_core::{
    net::time::local_clock,
    service_status::Health,
    tokens::sizes,
    widgets::{WidgetKind, service_status::DockShows},
};
use zuno_shell::gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, rgb,
};
use zuno_ui::{
    Theme,
    i18n::{plural, t, t_with},
    style::{Feedback as _, Numeric as _},
};

use super::{
    feed::{self, Logo, Overview, Row},
    parts::{day_bars, logo, round_logo, short_incident},
};
use crate::{
    state::Store,
    widgets::kinds::netui::{self, Look, icon},
};

pub const PREVIEW_W: f32 = sizes::preview::NARROW;
const PAD_LEFT: f32 = sizes::WELL_PAD_COMPACT;
const PAD_RIGHT: f32 = sizes::WELL_PAD_X;
const GAP: f32 = sizes::WELL_GAP_TIGHT;
const MARK: f32 = 22.0;
/// The service and what is wrong with it, or the summary.
const TEXT_W: f32 = 84.0;
/// The well's one width, whatever it says (its lines truncate).
pub const WIDTH: f32 = PAD_LEFT + 18.0 + GAP + MARK + 4.0 + GAP + TEXT_W + PAD_RIGHT;

/// The picture to draw a well for, when the widget is enabled in the dock and settings want it shown now.
pub fn shows(cx: &App) -> Option<Overview> {
    let config = &Store::of(cx).config;
    if !config.widget_in_dock(WidgetKind::ServiceStatus) {
        return None;
    }
    let settings = config.service_status()?;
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
            let small =
                row.incident.as_ref().map(|i| short_incident(&i.name)).unwrap_or_else(|| row.description.clone());
            (row.name.clone().into(), small.into(), row.health)
        }
        None if overview.rows.iter().all(|r| !r.known) => {
            (t(cx, "widgets.kind.serviceStatus"), t(cx, "widgets.serviceStatus.checking"), Health::Unknown)
        }
        None => (
            t(cx, "widgets.serviceStatus.allUp"),
            plural(cx, "widgets.serviceStatus.services", overview.rows.len() as u64, &[]),
            Health::Up,
        ),
    }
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
            .child(round_logo(&look, row, MARK - 4.0))
    });
    div()
        .absolute()
        .left_0()
        .top_0()
        .w(look.px(WIDTH))
        .h(look.px(height))
        .flex()
        .items_center()
        .gap(look.px(GAP))
        .pl(look.px(PAD_LEFT))
        .pr(look.px(PAD_RIGHT))
        .child(icon(&look, "pulse", 18.0, color))
        .children(mark)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(look.clipped(big, 11.0, look.primary()).font_weight(look.semibold()).line_height(look.px(13.0)))
                .child(look.clipped(small, 9.0, color).numeric().line_height(look.px(11.0))),
        )
}

/// The preview card's content: the incident with its days and the others, or a short list.
pub fn preview(theme: &Theme, overview: &Overview, cx: &App) -> AnyElement {
    let look = Look::of(theme.clone());
    match overview.worst() {
        Some(row) => incident_preview(&look, overview, row, cx),
        None => list_preview(&look, overview, cx),
    }
}

fn incident_preview(look: &Look, overview: &Overview, row: &Row, cx: &App) -> AnyElement {
    let color = look.health_text(row.health);
    let title = row.incident.as_ref().map_or_else(|| row.description.clone(), |i| i.name.clone());
    let detail = match &row.incident {
        Some(i) => {
            t_with(cx, "widgets.serviceStatus.sinceShort", &[("name", &row.name), ("time", &local_clock(i.started))])
        }
        None => row.name.clone().into(),
    };
    let link =
        row.incident.as_ref().map(|i| i.link.clone()).filter(|l| !l.is_empty()).unwrap_or_else(|| row.link.clone());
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
            .child(match r.logo {
                Logo::Brand(_) => round_logo(look, r, 16.0),
                _ => logo(look, r, 11.0),
            })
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
                        .m(look.px(-3.0))
                        .p(look.px(3.0))
                        .rounded(look.theme.radius_control())
                        .pressable(&look.theme)
                        .child(zuno_ui::components::Glyph::new("arrowUpRight").size(14.0).color(look.secondary()))
                        .on_click(move |_, _, _| netui::open(link.clone())),
                ),
        )
        .child(day_bars(look, &row.series, 30, 10.0, 1.0))
        .when_some((!others.is_empty()).then_some(others.len()), |el, n| {
            el.child(div().flex().items_center().gap(look.px(6.0)).child(stack).child(look.text(
                plural(cx, "widgets.serviceStatus.othersUp", n as u64, &[]),
                9.0,
                look.tertiary(),
            )))
        })
        .into_any_element()
}

fn list_preview(look: &Look, overview: &Overview, cx: &App) -> AnyElement {
    let rows = overview.rows.iter().take(6).enumerate().map(|(i, r)| {
        let link = r.link.clone();
        let value = r.series.uptime.map_or_else(|| "—".to_string(), |u| format!("{u:.1}%"));
        div()
            .id(("status-preview-row", i))
            .flex()
            .items_center()
            .gap(look.px(8.0))
            .mx(look.px(-4.0))
            .px(look.px(4.0))
            .rounded(look.theme.radius_control())
            .pressable(&look.theme)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_well_width() {
        assert_eq!(WIDTH, 155.0);
    }
}

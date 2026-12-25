//! The panel card (also the small desktop card) and the folded panel's icon.

use zuno_core::{
    agent_usage::{
        report::{Snapshot, weekday},
        views::View,
    },
    widgets::{
        WidgetKind, WidgetSize,
        agent_usage::{RailShows, Range},
    },
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    actions::{CONTEXT, ShowContextMenu},
    i18n::{t, t_with},
    motion::swap,
    style::{focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    feed, format, gauges,
    ui::{self, Column, Look, OnMenu},
    views::{self, Surface},
};

const PANEL_H: f32 = 244.0;
/// What a card holds besides the chart and the providers: its margins, the tabs, the figure, the
/// day names and the gaps between them.
const AROUND_CHART: f32 = 120.0;

/// The card of the panel: the last 7 days.
pub fn panel_card(_size: WidgetSize, on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    card(false, on_menu, window, cx)
}

/// The Small desktop card: same 7-day layout inside a fixed desktop height.
pub fn desktop_small_card(on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    card(true, on_menu, window, cx)
}

fn card(desktop: bool, on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    let id = if desktop { "usage-small-card" } else { "usage-panel-card" };
    let focus = focus_handle(&ElementId::from(id), window, cx);
    let ring = focus_visible(&focus, window);
    let look = Look::of(zuno_ui::Theme::for_window(window, cx).clone());
    let data = feed::data(cx);
    let theme = &look.theme;
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    let height = if desktop { WidgetSize::Small.height_for(WidgetKind::AgentUsage) } else { PANEL_H };
    let surface = if desktop { Surface::Desktop } else { Surface::Panel };
    let (view, tabs) = views::tabs(&look, surface, window, cx);
    let state = (view, data.is_some());
    let shown = swap(SharedString::from(format!("{id}-body")), state, state, window, cx);
    let details = match (shown.value.0, data.as_deref()) {
        (View::Limits, data) => div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .child(gauges::columns(&look, id, data, 76.0, window, cx))
            .children(views::refresh_button(cx)),
        (_, None) => loading(&look, cx),
        (view, Some(data)) => week(&look, data, view == View::Costs, height - AROUND_CHART, window, cx),
    };
    let content = div()
        .flex()
        .flex_col()
        .gap(look.px(10.0))
        .child(tabs)
        .child(div().flex_1().min_h_0().w_full().opacity(shown.opacity).child(details));
    let key = on_menu.clone();
    content
        .id(id)
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .when(ring, |el| el.child(focus_ring(theme, look.px(theme.corners(8.0)), 1.0)))
        .w_full()
        .min_w_0()
        .when(!desktop, |el| el.h(look.px(PANEL_H)))
        .when(desktop, |el| el.h_full().min_h_0().overflow_hidden())
        .p(look.px(12.0))
        .rounded(look.px(look.theme.corners(8.0)))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .text_color(hsla(c.text_primary))
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            on_menu(e.position, window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| key(window.mouse_position(), window, cx))
        .into_any_element()
}

fn loading(look: &Look, cx: &App) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(look.px(8.0))
        .child(ui::agents(look, &ui::shown_agents(None, cx), 22.0, 14.0, look.ink(0.08)))
        .child(look.text(t(cx, "widgets.agentUsage.loading"), 11.0, look.tertiary()))
}

/// The last 7 days: the figure, a bar per day and the providers. The chart takes what the
/// providers leave of `room`, so nothing scrolls.
fn week(look: &Look, data: &Snapshot, costs: bool, room: f32, window: &mut Window, cx: &mut App) -> Div {
    let report = data.report(Range::Week);
    let column = div().w_full().min_w_0().flex().flex_col().gap(look.px(9.0));
    if report.totals.tokens == 0 {
        let empty = look.text(t(cx, "widgets.agentUsage.empty"), 12.0, look.tertiary());
        return column.h(look.px(150.0)).items_center().justify_center().child(empty);
    }
    let weekdays = t(cx, "widgets.agentUsage.weekdays");
    let weekdays: Vec<&str> = weekdays.split(' ').collect();
    let columns: Vec<Column> = report
        .days
        .iter()
        .map(|day| {
            let today = day.ordinal == data.ordinal;
            let label: SharedString = if today {
                t(cx, "widgets.agentUsage.today")
            } else {
                weekdays.get(weekday(day.ordinal)).copied().unwrap_or("").to_string().into()
            };
            let (parts, tip) = if costs {
                (views::by_agent(&day.cost_by_agent), views::priced(day.total()))
            } else {
                (views::by_agent(&day.tokens.map(|count| count as f64)), format::tokens(day.tokens.iter().sum()))
            };
            Column { parts, label, strong: today, tip: tip.into() }
        })
        .collect();
    let max = columns.iter().map(Column::total).fold(0.0, f64::max);
    let id = if costs { "usage-week-cost" } else { "usage-week-tokens" };
    let hero = views::hero(look, report, costs, 21.0, window, cx);
    let aside = if costs {
        None
    } else {
        let hit = format!("{:.0}%", report.cache_hit * 100.0);
        let label = t(cx, "widgets.agentUsage.kpi.cacheHit");
        Some(views::mini(look, "usage-week-cache", "cache", hit, label))
    };
    let chart = room - views::providers_height(views::providers_count(report));
    let bars = ui::bars(look, id, &columns, max, chart, 16.0, window, cx);
    let labels = ui::bar_labels(look, &columns);
    let providers = views::providers(look, report, costs, true, window, cx);
    column
        .child(div().h(look.px(26.0)).flex().items_center().justify_between().child(hero).children(aside))
        .child(div().flex().flex_col().gap(look.px(4.0)).child(bars).child(labels))
        .child(providers)
}

/// What the folded panel shows today, as text.
fn rail_value(shows: RailShows, data: Option<&Snapshot>) -> String {
    match (data, shows) {
        (None, _) => "…".into(),
        (Some(d), RailShows::Tokens) => format::tokens(d.today.totals.tokens),
        (Some(d), RailShows::Cost) => format::cost(&d.today.totals),
    }
}

/// The folded panel's live icon: the agents and today's tokens or cost inside the 48 px circular card.
pub fn rail(shows: RailShows, cx: &App) -> AnyElement {
    let look = Look::new(cx);
    let data = feed::data(cx);
    let agents = ui::shown_agents(data.as_deref(), cx);
    let ring = hsla(look.theme.tokens().colors.card_solid);
    let (circle, offset) = match agents.len() {
        0 | 1 => (20.0, 12.0),
        2 => (18.0, 11.0),
        3 => (16.0, 9.5),
        _ => (15.0, 7.5),
    };
    div()
        .max_w(look.px(42.0))
        .overflow_hidden()
        .flex()
        .flex_col()
        .items_center()
        .gap(look.px(2.0))
        .child(ui::agents(&look, &agents, circle, offset, ring))
        .child(look.text(rail_value(shows, data.as_deref()), 10.0, look.primary()).font_weight(look.bold()))
        .into_any_element()
}

/// The rail's tooltip: today's cost and tokens.
pub fn hint(cx: &App) -> SharedString {
    match feed::data(cx) {
        Some(d) => t_with(
            cx,
            "widgets.agentUsage.hint",
            &[("cost", &format::cost(&d.today.totals)), ("tokens", &format::tokens(d.today.totals.tokens))],
        ),
        None => t(cx, "widgets.agentUsage.loading"),
    }
}

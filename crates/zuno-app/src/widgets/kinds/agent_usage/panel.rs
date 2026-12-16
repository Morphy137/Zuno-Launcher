//! The panel card (also the small desktop card) and the folded panel's icon.

use zuno_core::{
    agent_usage::report::{Snapshot, weekday},
    widgets::agent_usage::{RailShows, Range},
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    actions::{CONTEXT, ShowContextMenu},
    components::ScrollArea,
    i18n::{t, t_with},
    style::{focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    feed,
    format::{self, delta, money},
    ui::{self, Look, OnMenu},
};

/// The card of the panel: the last 7 days.
pub fn panel_card(on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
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
    let look = Look::new(cx);
    let data = feed::data(cx);
    let theme = &look.theme;
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    let content = match data.as_deref() {
        Some(data) => week(&look, data, desktop, cx),
        None => loading(&look, desktop, cx),
    };
    let key = on_menu.clone();
    content
        .id(id)
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .when(ring, |el| el.child(focus_ring(theme, look.px(theme.corners(8.0)), 1.0)))
        .w_full()
        .min_w_0()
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

fn loading(look: &Look, desktop: bool, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .when(desktop, |el| el.items_center().justify_center())
        .gap(look.px(8.0))
        .child(ui::agents(look, &ui::shown_agents(None, cx), 22.0, 14.0, look.ink(0.08)))
        .child(look.text(t(cx, "widgets.agentUsage.loading"), 11.0, look.tertiary()))
}

fn week(look: &Look, data: &Snapshot, desktop: bool, cx: &App) -> Div {
    let report = data.report(Range::Week);
    let header = div()
        .flex_none()
        .flex()
        .items_end()
        .gap(look.px(6.0))
        .child(look.text(money(report.totals.cost), 20.0, look.primary()).font_weight(look.bold()))
        .child(look.text(t(cx, "widgets.agentUsage.range.week"), 10.0, look.tertiary()).pb(look.px(4.0)))
        .child(div().flex_1())
        .children(delta(report.totals.cost, report.previous.cost).map(|d| ui::trend(look, d, None).pb(look.px(4.0))));

    let max = report.days.iter().map(|d| d.total()).fold(0.0, f64::max);
    let weekdays = t(cx, "widgets.agentUsage.weekdays");
    let weekdays: Vec<&str> = weekdays.split(' ').collect();
    let bars = div().flex_none().flex().children(report.days.iter().map(|day| {
        let today = day.ordinal == data.ordinal;
        let label: SharedString = if today {
            t(cx, "widgets.agentUsage.today")
        } else {
            weekdays.get(weekday(day.ordinal)).copied().unwrap_or("").to_string().into()
        };
        let mut text = look.text(label, 9.0, if today { look.primary() } else { look.tertiary() });
        if today {
            text = text.font_weight(look.bold());
        }
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(look.px(4.0))
            .child(ui::stack(look, &day.cost, max, 46.0, 8.0))
            .child(text)
    }));

    let stat = |value: String, key: &str| {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .child(look.text(value, 13.0, look.primary()).font_weight(look.bold()))
            .child(look.text(t(cx, key), 9.0, look.tertiary()))
    };
    let models = ui::model_grid(look, &report.models, |m| money(m.cost), 10.0, cx);
    let models = if desktop {
        ScrollArea::new("agent-usage-small-desktop-scroll")
            .flex_1()
            .min_h_0()
            .mr(look.px(-10.0))
            .child(div().w_full().min_w_0().pr(look.px(12.0)).child(models))
            .into_any_element()
    } else {
        models.into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .gap(look.px(10.0))
        .child(header)
        .child(bars)
        .child(models)
        .child(div().flex_none().h(look.px(1.0)).bg(look.ink(0.06)))
        .child(
            div()
                .flex_none()
                .flex()
                .child(stat(format::tokens(report.totals.tokens), "widgets.agentUsage.stat.tokens"))
                .child(stat(report.totals.sessions.to_string(), "widgets.agentUsage.stat.sessions"))
                .child(stat(format!("{:.0}%", report.cache_hit * 100.0), "widgets.agentUsage.stat.cacheHit")),
        )
}

/// What the folded panel shows today, as text.
fn rail_value(shows: RailShows, data: Option<&Snapshot>) -> String {
    match (data, shows) {
        (None, _) => "…".into(),
        (Some(d), RailShows::Tokens) => format::tokens(d.today.totals.tokens),
        (Some(d), RailShows::Cost) => money(d.today.totals.cost),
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
            &[("cost", &money(d.today.totals.cost)), ("tokens", &format::tokens(d.today.totals.tokens))],
        ),
        None => t(cx, "widgets.agentUsage.loading"),
    }
}

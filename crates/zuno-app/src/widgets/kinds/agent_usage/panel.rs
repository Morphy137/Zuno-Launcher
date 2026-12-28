//! The panel card at its three heights, the small desktop card and the folded panel's icon.
//!
//! Small is today's cost and tokens, the week as bars and the limit closest to its end. Medium adds
//! the week's cost and a gauge per agent, and Large the models and the kinds of tokens.

use zuno_core::{
    agent_usage::{
        Agent,
        limits::Limit,
        report::{ModelUse, Report, Snapshot, weekday},
        store::unix_now,
        views::View,
    },
    widgets::{
        WidgetKind, WidgetSize,
        agent_usage::{RailShows, Range},
        agents::model_label,
    },
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, Hsla, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, relative,
};
use zuno_ui::{
    actions::{CONTEXT, ShowContextMenu},
    components::Tooltip,
    i18n::{t, t_with},
    motion::{Transition, swap},
    style::{Numeric as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    feed, format, gauges,
    ui::{self, Column, Look, OnMenu},
    views,
};
use crate::{
    picture::Shape,
    widgets::kinds::gauge::{self, Run},
};

/// What the small desktop card holds besides the chart and the providers: its margins, the tabs,
/// the figure, the day names and the gaps between them.
const AROUND_CHART: f32 = 120.0;
const PAD: f32 = 12.0;

/// The surface of both cards, with the menu.
fn surface(
    look: &Look,
    id: &'static str,
    content: Div,
    on_menu: OnMenu,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let focus = focus_handle(&ElementId::from(id), window, cx);
    let ring = focus_visible(&focus, window);
    let theme = &look.theme;
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    let radius = look.px(theme.corners(8.0));
    let key = on_menu.clone();
    div()
        .id(id)
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .size_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .p(look.px(PAD))
        .rounded(radius)
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .text_color(hsla(c.text_primary))
        .child(content.size_full())
        .when(ring, |el| el.child(focus_ring(theme, radius, -2.0)))
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            on_menu(e.position, window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| key(window.mouse_position(), window, cx))
        .into_any_element()
}

/// What the panel card has to tell; another one fades in.
#[derive(Clone, Copy, PartialEq)]
enum Shows {
    Loading,
    Empty,
    Usage,
}

pub fn panel_card(size: WidgetSize, on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    let look = Look::new(cx);
    let data = feed::data(cx);
    let shows = match &data {
        None => Shows::Loading,
        Some(d) if d.report(Range::Week).totals.tokens == 0 && d.limits.is_empty() => Shows::Empty,
        Some(_) => Shows::Usage,
    };
    let shown = swap("usage-panel-shows", shows, shows, window, cx);
    let content = match (shown.value, data.as_deref()) {
        (Shows::Usage, Some(data)) => match size {
            WidgetSize::Small => small(&look, data, window, cx),
            WidgetSize::Medium => medium(&look, data, window, cx),
            WidgetSize::Large => {
                let report = data.report(Range::Week);
                medium(&look, data, window, cx)
                    .child(models(&look, report, window, cx))
                    .child(mix(&look, report, window, cx))
            }
        },
        (shows, _) => blank(&look, size, shows == Shows::Loading, cx),
    };
    surface(&look, "usage-panel-card", content.opacity(shown.opacity), on_menu, window, cx)
}

/// Today's cost, eased, with the tokens under or next to it.
fn cost_today(data: &Snapshot, window: &mut Window, cx: &mut App) -> String {
    let totals = &data.today.totals;
    let cost = ui::figure("usage-panel-today", totals.cost, window, cx);
    format::cost_short(&zuno_core::agent_usage::report::Totals { cost, ..totals.clone() })
}

fn small(look: &Look, data: &Snapshot, window: &mut Window, cx: &mut App) -> Div {
    let cost = cost_today(data, window, cx);
    // "CL$95,710" leaves the bars the room "$91.05" does.
    let size = if cost.chars().count() > 7 { 16.0 } else { 20.0 };
    let tokens = ui::figure("usage-panel-tokens", data.today.totals.tokens as f64, window, cx) as u64;
    let figures = div()
        .id("usage-panel-figures")
        .flex_none()
        .max_w(look.px(92.0))
        .flex()
        .flex_col()
        .gap(look.px(1.0))
        .child(look.text(cost, size, look.primary()).truncate().numeric().font_weight(look.bold()))
        .child(
            div()
                .flex()
                .items_center()
                .gap(look.px(4.0))
                .child(ui::icon(look, "layers", 11.0, look.tertiary()))
                .child(look.text(format::tokens(tokens), 11.0, look.secondary()).numeric()),
        )
        .tooltip(Tooltip::text(hint(cx)));
    div()
        .flex()
        .items_center()
        .gap(look.px(14.0))
        .child(figures)
        .child(div().flex_1().min_w_0().child(week_bars(look, data, 40.0, 7.0, false, window, cx)))
        .child(closest(look, data, window, cx))
}

/// The limit closest to its end as a ring; without any, how much came from the cache.
fn closest(look: &Look, data: &Snapshot, window: &mut Window, cx: &mut App) -> impl IntoElement {
    const SIZE: f32 = 54.0;
    let now = unix_now();
    let agents = gauges::quota_agents(cx);
    let open = data.limits.iter().filter(|l| agents.contains(&l.agent) && l.resets_at > now);
    let limit = open.copied().max_by(|a, b| a.used_percent.total_cmp(&b.used_percent));
    let middle = |value: String, under: AnyElement| {
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(look.text(value, 12.0, look.primary()).numeric().font_weight(look.bold()))
            .child(under)
    };
    let (ring, tip) = match limit {
        Some(limit) => {
            let window_name = look.text(gauges::window_label(&limit), 9.0, look.tertiary()).into_any_element();
            let badge = div()
                .absolute()
                .right(look.px(-3.0))
                .bottom(look.px(-3.0))
                .p(look.px(2.0))
                .rounded_full()
                .bg(hsla(look.theme.tokens().colors.card_solid))
                .child(ui::agent_icon(look, limit.agent, 16.0, Shape::Circle));
            let ring = gauges::ring(look, "usage-panel-closest", &limit, SIZE, 5.0, window, cx)
                .child(middle(format::percent(limit.used_percent), window_name))
                .child(badge);
            (ring, limit_tip(&limit, now, cx))
        }
        None => {
            let hit = data.report(Range::Week).cache_hit;
            let color = ui::mix_colors()[0];
            let part = gauge::jump_from("usage-panel-cache", 0.0, hit, 0.02, Transition::data(cx), window, cx);
            let ring = gauge::ring(&look.theme, SIZE, 5.0, part, color, look.ink(0.1));
            let value = format::percent(f64::from(hit) * 100.0);
            let tip = format!("{}: {value}", t(cx, "widgets.agentUsage.kpi.cacheHit"));
            let glyph = ui::icon(look, "cache", 11.0, color);
            (div().flex_none().relative().size(look.px(SIZE)).child(ring).child(middle(value, glyph)), tip)
        }
    };
    ring.id("usage-panel-ring").tooltip(Tooltip::text(tip))
}

fn limit_tip(limit: &Limit, now: i64, cx: &App) -> String {
    let reset = t_with(cx, "usage.limits.resets", &[("time", &format::duration(limit.resets_at - now))]);
    let used = format::percent(limit.used_percent);
    format!("{} · {}: {used} · {reset}", ui::agent_name(limit.agent), gauges::window_label(limit))
}

/// Today and the week, the gauges and a bar per day.
fn medium(look: &Look, data: &Snapshot, window: &mut Window, cx: &mut App) -> Div {
    let report = data.report(Range::Week);
    let block = |label: SharedString, figure: Div| {
        div().flex().flex_col().child(look.text(label, 10.0, look.tertiary())).child(figure)
    };
    let cost = cost_today(data, window, cx);
    let tokens = ui::figure("usage-panel-tokens", data.today.totals.tokens as f64, window, cx) as u64;
    let run = |text: String, size: f32, weight, color: Hsla| Run { text: text.into(), size, weight, color };
    let today = gauge::on_baseline(
        &look.theme,
        6.0,
        vec![
            run(cost, 18.0, look.bold(), look.primary()),
            run(format::tokens(tokens), 11.0, look.semibold(), look.tertiary()),
        ],
        window,
    );
    let total = ui::figure("usage-panel-week", report.totals.cost, window, cx);
    let total = format::cost_short(&zuno_core::agent_usage::report::Totals { cost: total, ..report.totals.clone() });
    let week = div()
        .h(look.px(23.0))
        .flex()
        .items_center()
        .justify_end()
        .gap(look.px(6.0))
        .children(views::change(&report.totals, &report.previous, true).map(|d| ui::trend(look, d, None)))
        .child(look.text(total, 13.0, look.secondary()).font_weight(look.semibold()));
    let head = div()
        .flex_none()
        .flex()
        .justify_between()
        .numeric()
        .child(block(t(cx, "widgets.agentUsage.today"), today))
        .child(block(t(cx, "widgets.agentUsage.range.week"), week).items_end());
    div()
        .flex()
        .flex_col()
        .justify_between()
        .child(head)
        .child(gauges::strip(look, data, report, window, cx))
        .child(week_bars(look, data, 36.0, 16.0, true, window, cx))
}

/// The cost of the last 7 days, a bar each in the colours of the agents, over the days' initials.
fn week_bars(
    look: &Look,
    data: &Snapshot,
    height: f32,
    width: f32,
    words: bool,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let columns = week_columns(data, true, words, cx);
    let max = columns.iter().map(Column::total).fold(0.0, f64::max);
    let bars = ui::bars(look, "usage-panel-days", &columns, max, height, width, window, cx);
    div()
        .flex_none()
        .w_full()
        .flex()
        .flex_col()
        .gap(look.px(3.0))
        .child(bars.border_b_1().border_color(look.ink(0.1)))
        .child(ui::bar_labels(look, &columns))
}

/// The models that cost the most, a bar each, two to a row.
fn models(look: &Look, report: &Report, window: &mut Window, cx: &mut App) -> Div {
    const MODELS: usize = 4;
    let mut models: Vec<&ModelUse> = report.models.iter().collect();
    models.sort_by(|a, b| b.cost.total_cmp(&a.cost).then(b.tokens.cmp(&a.tokens)));
    models.truncate(MODELS);
    let max = models.first().map_or(0.0, |m| m.cost);
    let mut grid = div().flex_none().h(look.px(48.0)).w_full().flex().flex_wrap().content_between().justify_between();
    for (i, model) in models.into_iter().enumerate() {
        let part = if max > 0.0 { (model.cost / max) as f32 } else { 0.0 };
        let name: SharedString =
            if model.name.is_empty() { ui::family_name(model.family, cx) } else { model_label(&model.name).into() };
        let tip = format!("{name} · {} · {}", views::priced(model.cost), format::tokens(model.tokens));
        let line = div()
            .flex()
            .items_center()
            .gap(look.px(4.0))
            .child(look.text(name, 10.0, look.secondary()).flex_1().min_w_0().truncate())
            .child(look.text(views::priced(model.cost), 10.0, look.primary()).numeric().font_weight(look.semibold()));
        grid = grid.child(
            div()
                .id(("usage-panel-model", i))
                .w(relative(0.46))
                .flex()
                .flex_col()
                .gap(look.px(3.0))
                .child(line)
                .child(ui::meter(look, format!("usage-panel-model-{i}"), part, 4.0, look.model(model), window, cx))
                .tooltip(Tooltip::text(tip)),
        );
    }
    grid
}

/// The tokens of the week split in read from the cache, sent and written.
fn mix(look: &Look, report: &Report, window: &mut Window, cx: &mut App) -> Div {
    let mix = &report.mix;
    let [read, sent, _, output] = ui::mix_colors();
    let cache = mix.cache_read + mix.cache_write + mix.cache_write_long;
    let parts = [(cache, read, "cache"), (mix.input, sent, "in"), (mix.output, output, "out")];
    let bar = ui::split(look, "usage-panel-mix", &parts.map(|(value, color, _)| (value, color)), 7.0, window, cx);
    let legend = parts.map(|(value, color, key)| {
        let text = t_with(cx, &format!("widgets.agentUsage.{key}"), &[("value", &format::tokens(value))]);
        div()
            .flex()
            .items_center()
            .gap(look.px(3.5))
            .child(ui::square(look, 6.0, color))
            .child(look.text(text, 10.0, look.secondary()).numeric())
    });
    div()
        .flex_none()
        .w_full()
        .flex()
        .flex_col()
        .gap(look.px(5.0))
        .child(bar)
        .child(div().flex().justify_between().children(legend))
}

/// No figures yet: the agents over a week without bars.
fn blank(look: &Look, size: WidgetSize, loading: bool, cx: &App) -> Div {
    const WEEK: [f32; 7] = [0.45, 0.7, 0.35, 0.85, 0.6, 1.0, 0.5];
    let text = t(cx, if loading { "widgets.agentUsage.loading" } else { "widgets.agentUsage.empty" });
    let agents: Vec<Agent> = ui::shown_agents(None, cx).into_iter().take(4).collect();
    let ring = hsla(look.theme.tokens().colors.card_solid);
    let bars = |height: f32, width: f32| {
        div().flex().items_end().justify_between().h(look.px(height)).children(WEEK.map(|part| {
            let round = look.px(width / 4.0);
            div().w(look.px(width)).h(look.px(height * part)).rounded_t(round).bg(look.ink(0.07))
        }))
    };
    let words = look.text(text, 12.0, look.secondary());
    if size == WidgetSize::Small {
        return div()
            .flex()
            .items_center()
            .justify_between()
            .gap(look.px(14.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(look.px(8.0))
                    .child(ui::agents(look, &agents, 24.0, 28.0, ring))
                    .child(words),
            )
            .child(bars(44.0, 8.0).w(look.px(82.0)));
    }
    let (circle, tall) = if size == WidgetSize::Large { (40.0, 96.0) } else { (32.0, 58.0) };
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(look.px(10.0))
                .child(ui::agents(look, &agents, circle, circle * 1.25, ring))
                .child(words),
        )
        .child(bars(tall, 18.0).w_full())
}

/// The Small desktop card: the views of the larger ones over 7 days.
pub fn desktop_small_card(on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    let look = Look::of(zuno_ui::Theme::for_window(window, cx).clone());
    let data = feed::data(cx);
    let (view, tabs) = views::tabs(&look, window, cx);
    let state = (view, data.is_some());
    let shown = swap("usage-small-body", state, state, window, cx);
    let room = WidgetSize::Small.height_for(WidgetKind::AgentUsage) - AROUND_CHART;
    let details = match (shown.value.0, data.as_deref()) {
        (View::Limits, data) => div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .child(gauges::columns(&look, "usage-small", data, 76.0, window, cx))
            .children(views::refresh_button(cx)),
        (_, None) => loading(&look, cx),
        (view, Some(data)) => week(&look, data, view == View::Costs, room, window, cx),
    };
    let content = div()
        .flex()
        .flex_col()
        .gap(look.px(10.0))
        .child(tabs)
        .child(div().flex_1().min_h_0().w_full().opacity(shown.opacity).child(details));
    surface(&look, "usage-small-card", content, on_menu, window, cx)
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

/// The last 7 days, split by agent. Today is said with its word (`words`) or its initial.
fn week_columns(data: &Snapshot, costs: bool, words: bool, cx: &App) -> Vec<Column> {
    let weekdays = t(cx, "widgets.agentUsage.weekdays");
    let weekdays: Vec<&str> = weekdays.split(' ').collect();
    let column = |day: &zuno_core::agent_usage::report::Day| {
        let today = day.ordinal == data.ordinal;
        let label: SharedString = if today && words {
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
    };
    data.report(Range::Week).days.iter().map(column).collect()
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
    let columns = week_columns(data, costs, true, cx);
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
        3 => (16.0, 10.0),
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

//! The desktop card: header with the range, then the sections the settings keep, in their order.
//! Half-width sections that follow each other share a row. Small shows the panel card instead.

use zuno_core::{
    agent_usage::{
        Family,
        report::{ByFamily, Report, SLOTS, Snapshot},
        views::View,
    },
    widgets::{
        AgentUsageSettings, WidgetKind, WidgetSize,
        agent_usage::{Range, Section},
        agents::model_label,
    },
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, Entity, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _, px, rgb,
};
use zuno_ui::{
    actions::{CONTEXT, ShowContextMenu},
    components::ScrollArea,
    i18n::{plural, t, t_with},
    motion::{Transition, animate, swap},
    style::{Numeric as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    currency, feed, format, gauges,
    panel::desktop_small_card,
    ui::{self, Column, Look, OnMenu},
    views,
};
use crate::widgets::{kinds::gauge::jump, live};

/// Medium is the designed card; Large draws it this much bigger.
const LARGE: f32 = 1.2;
const PLOT_HEIGHT: f32 = 88.0;
/// Tokens have the view almost to themselves.
const TALL_PLOT: f32 = 150.0;
const AXIS: f32 = 32.0;

pub fn desktop_card(
    settings: &AgentUsageSettings,
    size: WidgetSize,
    on_menu: OnMenu,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    if size == WidgetSize::Small {
        return desktop_small_card(on_menu, window, cx);
    }
    let look = Look::scaled(
        zuno_ui::Theme::for_window(window, cx).clone(),
        if size == WidgetSize::Large { LARGE } else { 1.0 },
    );
    // The card's own range, until the default changes.
    let default = settings.range;
    let choice: Entity<(Range, Range)> =
        window.use_keyed_state(ElementId::from("usage-range"), cx, |_, _| (default, default));
    if choice.read(cx).1 != default {
        choice.update(cx, |c, _| *c = (default, default));
    }
    let range = choice.read(cx).0;
    let data = feed::data(cx);
    let (view, tabs) = views::tabs(&look, window, cx);

    let theme = &look.theme;
    let c = &theme.tokens().colors;
    let tab_index = view_index(view);
    let dir_state: Entity<(usize, f32)> =
        window.use_keyed_state(ElementId::from("usage-tab-dir"), cx, |_, _| (tab_index, 0.0));
    let slide_dir = dir_state.update(cx, |(prev, dir), _| {
        if *prev != tab_index {
            *dir = if tab_index > *prev { 1.0 } else { -1.0 };
            *prev = tab_index;
        }
        *dir
    });
    let key = (view, if view == View::Limits { default } else { range }, data.is_some());
    let shown = swap("usage-body", key, key, window, cx);
    let (drawn, drawn_range, _) = shown.value;
    let motion = &theme.tokens().motion;
    // Spatial slide runs only under Full motion; Reduced keeps the brief opacity crossfade, Off is instant.
    let spatial = motion.enabled && motion.spring != motion.enter;
    let tab_shift = tab_slide_offset(slide_dir, shown.opacity, shown.leaving, spatial);
    let content = match (drawn, data.as_deref()) {
        (View::Limits, data) => div()
            .size_full()
            .flex()
            .flex_col()
            .gap(look.px(10.0))
            .child(
                ScrollArea::new(views::scroll_id(drawn))
                    .flex_1()
                    .min_h_0()
                    .mr(look.px(-14.0))
                    .child(div().pr(look.px(14.0)).child(gauges::cards(&look, data, window, cx))),
            )
            .children(views::refresh_button(cx)),
        (_, None) => div().size_full().flex().items_center().justify_center().child(look.text(
            t(cx, "widgets.agentUsage.loading"),
            11.0,
            look.tertiary(),
        )),
        (_, Some(data)) => div().size_full().flex().flex_col().child(
            ScrollArea::new(views::scroll_id(drawn)).flex_1().min_h_0().mr(look.px(-14.0)).child(sections(
                &look,
                settings,
                data,
                drawn,
                drawn_range,
                window,
                cx,
            )),
        ),
    };
    let body = div()
        .size_full()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(look.px(14.0))
        .child(header(&look, data.as_deref(), range, choice, view, window, cx))
        .child(tabs)
        .child(
            div().relative().left(look.px(tab_shift)).flex_1().min_h_0().w_full().opacity(shown.opacity).child(content),
        );

    let focus = focus_handle(&ElementId::from("usage-card"), window, cx);
    let ring = focus_visible(&focus, window);
    let radius = look.px(look.theme.corners(14.0));
    let key = on_menu.clone();
    div()
        .id("usage-card")
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .overflow_hidden()
        .size_full()
        .min_h_0()
        .flex()
        .flex_col()
        .p(look.px(20.0))
        .rounded(radius)
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(vec![theme.ring(c.card_stroke)])
        .text_color(hsla(c.text_primary))
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            on_menu(e.position, window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| key(window.mouse_position(), window, cx))
        .child(body)
        .when(ring, |el| el.child(focus_ring(theme, radius, -3.0)))
        .into_any_element()
}

const TAB_SLIDE_PX: f32 = 12.0;

fn view_index(view: View) -> usize {
    match view {
        View::Usage => 0,
        View::Limits => 1,
        View::Costs => 2,
    }
}

fn tab_slide_offset(direction: f32, opacity: f32, leaving: bool, spatial: bool) -> f32 {
    if !spatial || opacity >= 1.0 || direction == 0.0 {
        return 0.0;
    }
    let sign = if leaving { -1.0 } else { 1.0 };
    direction * sign * TAB_SLIDE_PX * (1.0 - opacity)
}

/// The view's figure and providers, then the sections the user keeps.
fn sections(
    look: &Look,
    settings: &AgentUsageSettings,
    data: &Snapshot,
    view: View,
    range: Range,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let report = data.report(range);
    let costs = view == View::Costs;
    let mut out = div().w_full().min_w_0().pr(look.px(14.0)).flex().flex_col().gap(look.px(14.0));
    if report.totals.tokens == 0 {
        let empty = look.text(t(cx, "widgets.agentUsage.empty"), 12.0, look.tertiary());
        return out.h(look.px(280.0)).items_center().justify_center().child(empty);
    }
    let key_numbers = settings.sections.iter().any(|s| s.section == Section::KeyNumbers && s.shown);
    let hero = views::hero(look, report, costs, 30.0, window, cx);
    let aside = if costs {
        div().children(views::saved(look, report, cx))
    } else if key_numbers {
        key_figures(look, report, window, cx)
    } else {
        div()
    };
    out = out.child(div().h(look.px(46.0)).flex().items_center().justify_between().child(hero).child(aside));
    if !costs {
        out = out.child(tokens_chart(look, data, report, range, window, cx));
    }
    out = out.child(views::providers(look, report, costs, false, window, cx));
    let mut halves: Vec<AnyElement> = Vec::new();
    let flush = |halves: &mut Vec<AnyElement>, out: Div| {
        if halves.is_empty() {
            return out;
        }
        let row = halves.drain(..).map(|half| div().flex_1().min_w_0().child(half)).collect::<Vec<_>>();
        out.child(div().flex().gap(look.px(20.0)).children(row))
    };
    for choice in settings.sections.iter().filter(|s| s.shown && views::includes(view, s.section)) {
        let half = match choice.section {
            Section::KeyNumbers => continue,
            Section::DailyCost => {
                out = flush(&mut halves, out);
                out = out.child(daily(look, data, report, range, window, cx));
                continue;
            }
            Section::TokenMix => token_mix(look, report, window, cx),
            Section::ByModel => by_model(look, report, window, cx),
            Section::TopProjects => projects(look, report, window, cx),
            Section::Activity => activity(look, report, settings, cx),
        };
        halves.push(half.into_any_element());
        if halves.len() == 2 {
            out = flush(&mut halves, out);
        }
    }
    flush(&mut halves, out)
}

fn header(
    look: &Look,
    data: Option<&Snapshot>,
    range: Range,
    choice: Entity<(Range, Range)>,
    view: View,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let agents = ui::shown_agents(data, cx);
    let ring: Hsla = if look.theme.is_dark() { ui::text_on(look) } else { rgb(0xF4F6F9).into() };
    let labels = Range::ALL.map(|option| {
        t(
            cx,
            match option {
                Range::Today => "widgets.agentUsage.today",
                Range::Week => "widgets.agentUsage.short.week",
                Range::Fortnight => "widgets.agentUsage.short.fortnight",
                Range::Month => "widgets.agentUsage.short.month",
            },
        )
    });
    let at = Range::ALL.iter().position(|r| *r == range).unwrap_or(0);
    let pick = move |i: usize, cx: &mut App| {
        choice.update(cx, |c, _| c.0 = Range::ALL[i]);
        live::changed(WidgetKind::AgentUsage, cx);
    };
    // Limits have their own windows: the range steps aside.
    let lit =
        animate("usage-range-lit", if view == View::Limits { 0.0 } else { 1.0 }, Transition::enter(cx), window, cx);
    let title = look.text(t(cx, "widgets.kind.agentUsage"), 15.0, look.primary()).font_weight(look.bold());
    div()
        .flex_none()
        .h(look.px(28.0))
        .flex()
        .items_center()
        .gap(look.px(10.0))
        .child(ui::agents(look, &agents, 28.0, 20.0, ring))
        .child(title.flex_1().min_w_0().truncate())
        .when(lit > 0.0, |el| {
            let range = ui::segments(look, "usage-range", &labels, at, pick, window, cx);
            el.child(range.w(look.px(176.0)).opacity(lit))
        })
}

/// How much of the prompts came from the cache, as a ring, and the sessions.
pub(super) fn key_figures(look: &Look, report: &Report, window: &mut Window, cx: &mut App) -> Div {
    let label = |value: String, key: &str| {
        div()
            .flex()
            .flex_col()
            .child(look.text(value, 14.0, look.primary()).numeric().font_weight(look.bold()))
            .child(look.text(t(cx, key), 10.0, look.tertiary()))
    };
    let sessions = label(report.totals.sessions.to_string(), "widgets.agentUsage.stat.sessions");
    let hit = label(format!("{:.0}%", report.cache_hit * 100.0), "widgets.agentUsage.stat.cacheHit");
    let tile = |glyph: AnyElement| {
        div().relative().flex_none().size(look.px(38.0)).flex().items_center().justify_center().child(glyph)
    };
    let chat = tile(ui::icon(look, "chat", 17.0, look.secondary())).rounded_full().bg(look.ink(0.05));
    let used = jump("usage-cache-ring", report.cache_hit, 0.02, Transition::data(cx), window, cx);
    let color = ui::mix_colors()[0];
    let ring = crate::widgets::kinds::subscriptions::ring(
        &look.theme,
        38.0 * look.scale(),
        4.0 * look.scale(),
        used,
        color,
        look.ink(0.1),
    );
    let cache = tile(ui::icon(look, "cache", 15.0, color)).child(ring);
    let pair = |mark: Div, text: Div| div().flex().items_center().gap(look.px(8.0)).child(mark).child(text);
    div().flex_none().flex().gap(look.px(18.0)).child(pair(chat, sessions)).child(pair(cache, hit))
}

/// A section heading with its right-hand text.
fn title(look: &Look, key: &str, cx: &App) -> Div {
    look.text(t(cx, key), 11.0, look.primary()).font_weight(look.semibold())
}

/// The families of a period, in chart order.
fn by_family(look: &Look, cost: &ByFamily) -> Vec<(f64, Hsla)> {
    Family::ALL.into_iter().map(|family| (cost[family.index()], look.family(family))).collect()
}

/// The columns of the range: a day each, or an hour each for today.
fn columns(
    data: &Snapshot,
    report: &Report,
    range: Range,
    hour: impl Fn(usize) -> Vec<(f64, Hsla)>,
    day: impl Fn(usize) -> Vec<(f64, Hsla)>,
    say: fn(f64) -> String,
    cx: &App,
) -> Vec<Column> {
    let hourly = range == Range::Today;
    let count = if hourly { data.today.hours.len() } else { report.days.len() };
    let every = if hourly { 6 } else { count.div_ceil(14).max(1) };
    (0..count)
        .map(|i| {
            let parts = if hourly { hour(i) } else { day(i) };
            let last = !hourly && i + 1 == count;
            let name: SharedString = match () {
                () if last => t(cx, "widgets.agentUsage.today"),
                () if hourly => format!("{i:02}").into(),
                () => format::day_of_month(report.days[i].ordinal).to_string().into(),
            };
            // Counted from the end so today is always labelled.
            let labelled = if hourly { i % every == 0 } else { (count - 1 - i) % every == 0 };
            let total: f64 = parts.iter().map(|p| p.0).sum();
            Column {
                tip: format!("{name} · {}", say(total)).into(),
                label: if labelled { name } else { SharedString::default() },
                strong: last,
                parts,
            }
        })
        .collect()
}

/// The columns over a grid, with the average across them.
#[allow(clippy::too_many_arguments)]
fn plot(
    look: &Look,
    id: &str,
    columns: Vec<Column>,
    height: f32,
    average: Option<f64>,
    // What the axis counts for each unit of the columns.
    rate: f64,
    axis: fn(f64, f64) -> String,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let max = columns.iter().map(Column::total).fold(average.unwrap_or(0.0), f64::max);
    let round = format::grid_step(max * rate);
    let step = round / rate;
    let top = step * (max / step).ceil().max(1.0);
    let lines = (top / step).round() as usize;
    // The plot starts half a label down so the highest amount is not cut.
    let inset = 7.0;
    let mut plot = div().relative().h(look.px(height + inset)).w_full();
    for i in 0..=lines {
        let value = step * i as f64;
        let y = inset + height * (1.0 - (value / top) as f32);
        plot = plot
            .child(
                look.text(axis(round * i as f64, round), 9.0, look.tertiary())
                    .absolute()
                    .left_0()
                    .top(look.px(y - 6.0)),
            )
            .child(div().absolute().left(look.px(AXIS)).right_0().top(look.px(y)).h(px(1.0)).bg(look.ink(0.06)));
    }
    let width = match columns.len() {
        0..=7 => 26.0,
        8..=14 => 16.0,
        _ => 8.0,
    };
    let bars = ui::bars(look, id, &columns, top, height, width, window, cx);
    let bars = div().absolute().left(look.px(AXIS)).right_0().top(look.px(inset)).child(bars);
    let average = average.map(|average| {
        let y = animate(
            ElementId::from(SharedString::from(format!("{id}-average"))),
            inset + height * (1.0 - (average / top) as f32) - 1.0,
            Transition::data(cx),
            window,
            cx,
        );
        div()
            .absolute()
            .left(look.px(AXIS))
            .right_0()
            .top(look.px(y))
            .h(look.px(2.0))
            .rounded_full()
            .bg(look.accent().opacity(0.55))
    });
    div()
        .flex()
        .flex_col()
        .gap(look.px(6.0))
        .child(plot.child(bars).children(average))
        .child(ui::bar_labels(look, &columns).pl(look.px(AXIS)))
}

fn range_id(name: &str, range: Range) -> String {
    format!("{name}-{range:?}")
}

/// Tokens over the range, stacked by provider.
fn tokens_chart(look: &Look, data: &Snapshot, report: &Report, range: Range, window: &mut Window, cx: &mut App) -> Div {
    let columns = columns(
        data,
        report,
        range,
        |i| views::by_agent(&data.today.hours[i].tokens_by_agent.map(|count| count as f64)),
        |i| views::by_agent(&report.days[i].tokens.map(|count| count as f64)),
        |total| format::tokens(total as u64),
        cx,
    );
    let axis = |value: f64, _: f64| if value > 0.0 { format::axis(value) } else { "0".into() };
    plot(look, &range_id("usage-tokens-plot", range), columns, TALL_PLOT, None, 1.0, axis, window, cx)
}

/// Cost over the range, stacked by model family, with the average line.
fn daily(look: &Look, data: &Snapshot, report: &Report, range: Range, window: &mut Window, cx: &mut App) -> Div {
    let hourly = range == Range::Today;
    let columns = columns(
        data,
        report,
        range,
        |i| by_family(look, &data.today.hours[i].cost),
        |i| by_family(look, &report.days[i].cost),
        views::priced,
        cx,
    );
    let average = if hourly { report.totals.cost / (data.today.hour + 1) as f64 } else { report.average };
    let text = t_with(cx, "widgets.agentUsage.average", &[("value", &views::priced(average))]);
    let legend = div()
        .flex()
        .items_center()
        .gap(look.px(4.0))
        .child(div().w(look.px(10.0)).h(look.px(2.0)).rounded_full().bg(look.accent()))
        .child(look.text(text, 10.0, look.accent()).numeric().font_weight(look.semibold()));
    let rate = currency::shown().rate;
    let key = if hourly { "widgets.agentUsage.hourly" } else { "widgets.agentUsage.daily" };
    div()
        .flex()
        .flex_col()
        .gap(look.px(4.0))
        .child(div().flex().items_center().justify_between().child(title(look, key, cx)).child(legend))
        .child(plot(
            look,
            &range_id("usage-cost-plot", range),
            columns,
            PLOT_HEIGHT,
            Some(average),
            rate,
            format::money_axis,
            window,
            cx,
        ))
}

fn token_mix(look: &Look, report: &Report, window: &mut Window, cx: &mut App) -> Div {
    let mix = &report.mix;
    let values = [mix.cache_read, mix.input, mix.cache_write + mix.cache_write_long, mix.output];
    let colors = ui::mix_colors();
    let parts: Vec<(u64, Hsla)> = values.into_iter().zip(colors).collect();
    let bar = ui::split(look, "usage-mix", &parts, 12.0, window, cx);
    let cell = |i: usize| {
        let key = ["cacheRead", "input", "cacheWrite", "output"][i];
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div().flex().items_center().gap(look.px(5.0)).child(ui::square(look, 8.0, colors[i])).child(look.text(
                    t(cx, &format!("widgets.agentUsage.mix.{key}")),
                    10.0,
                    look.tertiary(),
                )),
            )
            .child(look.text(format::tokens(values[i]), 14.0, look.primary()).numeric().font_weight(look.semibold()))
    };
    let row = |a: usize, b: usize| div().flex().gap(look.px(10.0)).child(cell(a)).child(cell(b));
    div()
        .flex()
        .flex_col()
        .gap(look.px(9.0))
        .child(title(look, "widgets.agentUsage.mix.types", cx))
        .child(bar)
        .child(row(0, 1))
        .child(row(2, 3))
}

fn by_model(look: &Look, report: &Report, window: &mut Window, cx: &mut App) -> Div {
    let mut models: Vec<_> = report.models.iter().collect();
    models.sort_by(|a, b| b.cost.total_cmp(&a.cost).then(b.tokens.cmp(&a.tokens)));
    let max = models.first().map_or(0.0, |m| m.cost);
    let rows: Vec<_> = models
        .into_iter()
        .map(|m| {
            let part = if max > 0.0 { (m.cost / max) as f32 } else { 0.0 };
            let name: SharedString =
                if m.name.is_empty() { ui::family_name(m.family, cx) } else { model_label(&m.name).into() };
            let id = format!("usage-model-{}", m.name);
            div()
                .flex()
                .flex_col()
                .gap(look.px(3.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(look.px(6.0))
                        .child(look.text(name, 11.0, look.secondary()).flex_1().min_w_0().truncate())
                        .child(
                            look.text(views::priced(m.cost), 11.0, look.primary())
                                .numeric()
                                .font_weight(look.semibold()),
                        ),
                )
                .child(ui::meter(look, id, part, 5.0, look.family(m.family), window, cx))
        })
        .collect();
    let title = title(look, "widgets.agentUsage.byModel", cx);
    div().flex().flex_col().gap(look.px(8.0)).child(title).children(rows)
}

fn projects(look: &Look, report: &Report, window: &mut Window, cx: &mut App) -> Div {
    let (more, _, more_cost) = report.more_projects;
    let mut listed: Vec<(&str, SharedString, f64)> = report
        .projects
        .iter()
        .map(|p| {
            let name = if p.name.is_empty() { t(cx, "widgets.agentUsage.noProject") } else { p.name.clone().into() };
            ("folder", name, p.cost)
        })
        .collect();
    if more > 0 {
        listed.push(("folders", plural(cx, "widgets.agentUsage.more", more as u64, &[]), more_cost));
    }
    let max = listed.iter().map(|l| l.2).fold(0.0, f64::max);
    let rows: Vec<_> = listed
        .into_iter()
        .enumerate()
        .map(|(i, (icon, name, cost))| {
            let part = if max > 0.0 { (cost / max) as f32 } else { 0.0 };
            let bar = ui::meter(look, format!("usage-project-{i}"), part, 5.0, look.ink(0.4), window, cx);
            div()
                .flex()
                .flex_col()
                .gap(look.px(3.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(look.px(5.0))
                        .child(ui::icon(look, icon, 12.0, look.tertiary()))
                        .child(look.text(name, 11.0, look.secondary()).flex_1().min_w_0().truncate())
                        .child(
                            look.text(views::priced(cost), 11.0, look.primary()).numeric().font_weight(look.semibold()),
                        ),
                )
                .child(bar)
        })
        .collect();
    let title = title(look, "widgets.agentUsage.topProjects", cx);
    div().flex().flex_col().gap(look.px(8.0)).child(title).children(rows)
}

/// Which step of the 4-colour ramp a cell takes; `None` for no usage.
pub(super) fn level(value: u64, max: u64) -> Option<usize> {
    (value > 0).then(|| ((value as f64 / max.max(1) as f64 * 4.0).ceil() as usize).clamp(1, 4) - 1)
}

fn activity(look: &Look, report: &Report, settings: &AgentUsageSettings, cx: &App) -> Div {
    let ramp = settings.activity_colors.ramp();
    let max = report.activity.iter().flatten().copied().max().unwrap_or(0);
    let weekdays = t(cx, "widgets.agentUsage.weekdays");
    let weekdays: Vec<&str> = weekdays.split(' ').collect();
    let rows = report.activity.iter().enumerate().map(|(day, slots)| {
        let label = weekdays.get(day).copied().unwrap_or("").to_string();
        div()
            .flex()
            .items_center()
            .gap(look.px(2.0))
            .child(look.text(label, 9.0, look.tertiary()).w(look.px(10.0)))
            .children((0..SLOTS).map(|slot| {
                let color: Hsla = level(slots[slot], max).map_or(look.ink(0.05), |l| rgb(ramp[l]).into());
                div().flex_1().h(look.px(10.0)).rounded(look.px(2.0)).bg(color)
            }))
    });
    let hours = div()
        .flex()
        .justify_between()
        .pl(look.px(12.0))
        .children(["00", "06", "12", "18", "24"].map(|h| look.text(h, 9.0, look.tertiary())));
    div()
        .flex()
        .flex_col()
        .gap(look.px(6.0))
        .child(title(look, "widgets.agentUsage.activity", cx))
        .child(div().flex().flex_col().gap(look.px(2.0)).children(rows))
        .child(hours)
}

#[cfg(test)]
mod tab_motion_tests {
    use super::*;

    #[test]
    fn directional_slide_matches_tab_order_and_respects_reduced_motion() {
        assert_eq!([View::Usage, View::Limits, View::Costs].map(view_index), [0, 1, 2]);
        // Forward entering comes from the right; leaving exits left.
        assert!(tab_slide_offset(1.0, 0.5, false, true) > 0.0);
        assert!(tab_slide_offset(1.0, 0.5, true, true) < 0.0);
        // Backward entering comes from the left; leaving exits right.
        assert!(tab_slide_offset(-1.0, 0.5, false, true) < 0.0);
        assert!(tab_slide_offset(-1.0, 0.5, true, true) > 0.0);
        // Settled, cold mount (direction 0), or Reduced/Off motion never translate.
        assert_eq!(tab_slide_offset(1.0, 1.0, false, true), 0.0);
        assert_eq!(tab_slide_offset(0.0, 0.5, false, true), 0.0);
        assert_eq!(tab_slide_offset(1.0, 0.5, false, false), 0.0);
    }
}

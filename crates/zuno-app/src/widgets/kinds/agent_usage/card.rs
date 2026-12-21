//! The desktop card: header with the range, then the sections the settings keep, in their order.
//! Half-width sections that follow each other share a row. Small shows the panel card instead.

use zuno_core::{
    agent_usage::report::{Report, SLOTS, Snapshot},
    tokens::Shadow,
    widgets::{
        AgentUsageSettings, WidgetSize,
        agent_usage::{Range, Section},
    },
};
use zuno_shell::gpui::{
    AnyElement, App, BoxShadow, Div, ElementId, Entity, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, point,
    prelude::FluentBuilder as _, px, relative, rgb,
};
use zuno_ui::{
    actions::{CONTEXT, ShowContextMenu},
    components::ScrollArea,
    i18n::{plural, t, t_with},
    style::{Feedback as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    feed,
    format::{self, delta, money},
    panel::desktop_small_card,
    ui::{self, Look, OnMenu},
    views::{self, View},
};

/// Medium is the designed card; Large draws it this much bigger.
const LARGE: f32 = 1.2;
const PLOT_HEIGHT: f32 = 128.0;
const AXIS: f32 = 30.0;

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
    let mut body = div()
        .w_full()
        .flex_1()
        .h_full()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(look.px(16.0))
        .child(header(&look, data.as_deref(), range, choice, view, cx))
        .child(tabs);
    match (view, data.as_deref()) {
        (View::Limits, data) => {
            body = body
                .child(
                    ScrollArea::new(view.scroll_id())
                        .flex_1()
                        .min_h_0()
                        .child(div().pr(look.px(14.0)).child(views::limits(&look, data, false, cx))),
                )
                .children(views::refresh_button(cx));
        }
        (_, None) => {
            body =
                body.child(div().w_full().flex_1().min_h_0().flex().items_center().justify_center().child(look.text(
                    t(cx, "widgets.agentUsage.loading"),
                    11.0,
                    look.tertiary(),
                )));
        }
        (_, Some(data)) => {
            let report = data.report(range);
            let mut halves: Vec<AnyElement> = Vec::new();
            let flush = |halves: &mut Vec<AnyElement>, sections: Div| {
                if halves.is_empty() {
                    return sections;
                }
                let row = halves.drain(..).map(|half| div().w(look.px(220.0)).flex_none().child(half));
                sections.child(div().flex().gap(look.px(20.0)).children(row.collect::<Vec<_>>()))
            };
            let mut sections = div().w_full().min_w_0().pr(look.px(14.0)).flex().flex_col().gap(look.px(16.0));
            sections = sections.child(views::breakdown(&look, report, view == View::Costs, false, cx));
            for choice in settings.sections.iter().filter(|s| s.shown) {
                if !view.includes(choice.section) {
                    continue;
                }
                let half = match choice.section {
                    Section::KeyNumbers | Section::DailyCost => {
                        sections = flush(&mut halves, sections);
                        sections = sections.child(if choice.section == Section::KeyNumbers {
                            key_numbers(&look, report, cx)
                        } else {
                            daily(&look, data, report, range, cx)
                        });
                        continue;
                    }
                    Section::TokenMix => token_mix(&look, report, cx),
                    Section::ByModel => by_model(&look, report, cx),
                    Section::TopProjects => projects(&look, report, cx),
                    Section::Activity => activity(&look, report, settings, cx),
                };
                halves.push(half.into_any_element());
                if halves.len() == 2 {
                    sections = flush(&mut halves, sections);
                }
            }
            sections = flush(&mut halves, sections);
            body = body.child(ScrollArea::new(view.scroll_id()).flex_1().min_h_0().mr(look.px(-14.0)).child(sections));
        }
    }

    // A soft clay light in the top right corner.
    let glow =
        div().absolute().top(look.px(-20.0)).right(look.px(-20.0)).size(look.px(40.0)).rounded_full().shadow(vec![
            BoxShadow {
                color: Hsla { a: 0.20, ..rgb(0xE07A5F).into() },
                offset: point(px(0.0), px(0.0)),
                blur_radius: look.px(70.0),
                spread_radius: look.px(30.0),
                inset: false,
            },
        ]);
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
        .w_full()
        .h_full()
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
        .child(glow)
        .child(body)
        .when(ring, |el| el.child(focus_ring(theme, radius, 1.0)))
        .into_any_element()
}

fn header(
    look: &Look,
    data: Option<&Snapshot>,
    range: Range,
    choice: Entity<(Range, Range)>,
    view: View,
    cx: &App,
) -> Div {
    let agents = ui::shown_agents(data, cx);
    let names = agents.iter().map(|&a| ui::agent_name(a)).collect::<Vec<_>>().join(" · ");
    let ring: Hsla = if look.theme.is_dark() { ui::text_on(look) } else { rgb(0xF4F6F9).into() };
    let segments = Range::ALL.into_iter().enumerate().map(|(i, option)| {
        let key = match option {
            Range::Today => "widgets.agentUsage.today",
            Range::Week => "widgets.agentUsage.short.week",
            Range::Fortnight => "widgets.agentUsage.short.fortnight",
            Range::Month => "widgets.agentUsage.short.month",
        };
        let selected = option == range;
        let choice = choice.clone();
        let mut label = look.text(t(cx, key), 12.0, if selected { look.primary() } else { look.secondary() });
        if selected {
            label = label.font_weight(look.semibold());
        }
        let lift = Shadow::new(0.0, 1.0, 2.0, look.theme.tokens().colors.shadow);
        div()
            .id(("usage-range", i))
            .h(look.px(20.0))
            .px(look.px(8.0))
            .flex_none()
            .flex()
            .justify_center()
            .items_center()
            .rounded(look.px(4.0))
            .map(|el| {
                if selected {
                    el.bg(ui::text_on(look)).shadow(vec![look.theme.shadow(&lift)])
                } else {
                    el.pressable(&look.theme)
                }
            })
            .child(label)
            // The press must not start a card drag.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, _, cx| {
                choice.update(cx, |c, cx| {
                    c.0 = option;
                    cx.notify();
                })
            })
    });
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(look.px(10.0))
        .child(ui::agents(look, &agents, 28.0, 20.0, ring))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    look.text(t(cx, "widgets.kind.agentUsage"), 14.0, look.primary())
                        .truncate()
                        .font_weight(look.bold()),
                )
                .child(look.text(names, 10.0, look.secondary()).truncate()),
        )
        .when(view != View::Limits, |el| {
            el.child(
                div()
                    .flex_none()
                    .flex()
                    .h(look.px(24.0))
                    .p(look.px(2.0))
                    .gap(look.px(2.0))
                    .rounded(look.px(6.0))
                    .bg(look.ink(0.04))
                    .children(segments),
            )
        })
}

fn key_numbers(look: &Look, report: &Report, cx: &App) -> Div {
    let tile = |icon: &str, key: &str, value: String, line: Option<Div>| {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(look.px(3.0))
            .p(look.px(10.0))
            .rounded(look.px(8.0))
            .bg(look.ink(0.03))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(look.px(4.0))
                    .child(ui::icon(look, icon, 11.0, look.tertiary()))
                    .child(look.text(t(cx, key), 10.0, look.tertiary()).font_weight(look.semibold())),
            )
            .child(look.text(value, 18.0, look.primary()).font_weight(look.bold()))
            .child(line.unwrap_or_else(|| look.text(" ", 10.0, look.tertiary())))
    };
    let versus = |now: f64, previous: f64| {
        delta(now, previous).map(|d| {
            let text = t_with(cx, "widgets.agentUsage.vsPrevious", &[("value", &d.abs())]);
            ui::trend(look, d, Some(text))
        })
    };
    let saved = div().flex().items_center().gap(look.px(3.0)).child(ui::icon(look, "leaf", 11.0, look.down())).child(
        look.text(t_with(cx, "widgets.agentUsage.saved", &[("value", &money(report.saved))]), 10.0, look.down())
            .font_weight(look.semibold()),
    );
    div()
        .flex()
        .gap(look.px(8.0))
        .child(tile(
            "wallet",
            "widgets.agentUsage.kpi.cost",
            format::cost(&report.totals),
            if report.totals.unpriced_tokens > 0 {
                Some(look.text(t(cx, "usage.views.partial"), 10.0, look.secondary()).truncate())
            } else if report.previous.unpriced_tokens > 0 {
                None
            } else {
                versus(report.totals.cost, report.previous.cost)
            },
        ))
        .child(tile(
            "layers",
            "widgets.agentUsage.kpi.tokens",
            format::tokens(report.totals.tokens),
            versus(report.totals.tokens as f64, report.previous.tokens as f64),
        ))
        .child(tile(
            "chat",
            "widgets.agentUsage.kpi.sessions",
            report.totals.sessions.to_string(),
            versus(report.totals.sessions as f64, report.previous.sessions as f64),
        ))
        .child(tile(
            "cache",
            "widgets.agentUsage.kpi.cacheHit",
            format!("{:.0}%", report.cache_hit * 100.0),
            (report.saved >= 0.005).then_some(saved),
        ))
}

/// A section heading with its right-hand text.
fn title(look: &Look, key: &str, aside: SharedString, color: Hsla, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(look.text(t(cx, key), 11.0, look.primary()).font_weight(look.semibold()))
        .child(look.text(aside, 10.0, color))
}

/// Cost per day as stacked bars with the average line (per hour when the range is today).
fn daily(look: &Look, data: &Snapshot, report: &Report, range: Range, cx: &App) -> Div {
    let hourly = range == Range::Today;
    let bars: Vec<_> = if hourly {
        data.today.hours.iter().map(|h| h.cost).collect()
    } else {
        report.days.iter().map(|d| d.cost).collect()
    };
    let average = if hourly { report.totals.cost / (data.today.hour + 1) as f64 } else { report.average };
    let max = bars.iter().map(|b| b.iter().sum::<f64>()).fold(average, f64::max);
    let step = format::grid_step(max);
    let top = step * (max / step).ceil().max(1.0);
    let lines = (top / step).round() as usize;

    let average_text = t_with(cx, "widgets.agentUsage.average", &[("value", &views::priced(average))]);
    let legend = div()
        .flex()
        .items_center()
        .gap(look.px(8.0))
        .children(report.models.iter().map(|m| {
            div().flex().items_center().gap(look.px(4.0)).child(ui::square(look, 7.0, look.family(m.family))).child(
                look.text(
                    if m.name.is_empty() { ui::family_name(m.family, cx) } else { m.name.clone().into() },
                    10.0,
                    look.secondary(),
                ),
            )
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(look.px(4.0))
                .child(div().w(look.px(10.0)).h(look.px(2.0)).bg(look.accent()))
                .child(look.text(average_text, 10.0, look.accent()).font_weight(look.semibold())),
        );

    // The plot starts half a label down so the highest amount is not cut.
    let inset = 7.0;
    let mut plot = div().relative().h(look.px(PLOT_HEIGHT + inset)).w_full();
    for i in 0..=lines {
        let value = step * i as f64;
        let y = inset + PLOT_HEIGHT * (1.0 - (value / top) as f32);
        let label = if step < 1.0 { format!("${value:.2}") } else { format!("${value:.0}") };
        plot = plot
            .child(look.text(label, 9.0, look.tertiary()).absolute().left_0().top(look.px(y - 6.0)))
            .child(div().absolute().left(look.px(AXIS)).right_0().top(look.px(y)).h(px(1.0)).bg(look.ink(0.06)));
    }
    let width = match bars.len() {
        0..=7 => 24.0,
        8..=14 => 16.0,
        _ => 8.0,
    };
    let columns =
        bars.iter().map(|b| div().flex_1().flex().justify_center().child(ui::stack(look, b, top, PLOT_HEIGHT, width)));
    let average_y = inset + PLOT_HEIGHT * (1.0 - (average / top) as f32) - 1.0;
    plot =
        plot.child(div().absolute().left(look.px(AXIS)).right_0().top(look.px(inset)).flex().children(columns)).child(
            div()
                .absolute()
                .left(look.px(AXIS))
                .right_0()
                .top(look.px(average_y))
                .h(look.px(2.0))
                .bg(Hsla { a: 0.55, ..look.accent() }),
        );

    let count = bars.len();
    let every = if hourly { 6 } else { count.div_ceil(14).max(1) };
    let labels = div().flex().pl(look.px(AXIS)).children((0..count).map(|i| {
        let last = !hourly && i + 1 == count;
        // Counted from the end so today is always labelled.
        let shown = if hourly { i % every == 0 } else { (count - 1 - i) % every == 0 };
        let text: SharedString = match () {
            () if last => t(cx, "widgets.agentUsage.today"),
            () if !shown => "".into(),
            () if hourly => format!("{i:02}").into(),
            () => format::day_of_month(report.days[i].ordinal).to_string().into(),
        };
        let mut label = look.text(text, 9.0, if last { look.primary() } else { look.tertiary() });
        if last {
            label = label.font_weight(look.bold());
        }
        let cell = div().flex_1().min_w_0().flex();
        if last { cell.justify_end().child(label) } else { cell.justify_center().child(label) }
    }));

    let key = if hourly { "widgets.agentUsage.hourly" } else { "widgets.agentUsage.daily" };
    div()
        .flex()
        .flex_col()
        .gap(look.px(6.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(look.text(t(cx, key), 11.0, look.primary()).font_weight(look.semibold()))
                .child(legend),
        )
        .child(plot)
        .child(labels)
}

fn mix_colors() -> [Hsla; 4] {
    [rgb(0x7FA8F5).into(), rgb(0x2F6BEB).into(), rgb(0xB9A4F8).into(), rgb(0x7C3AED).into()]
}

fn token_mix(look: &Look, report: &Report, cx: &App) -> Div {
    let mix = &report.mix;
    let values = [mix.cache_read, mix.input, mix.cache_write + mix.cache_write_long, mix.output];
    let keys = ["cacheRead", "input", "cacheWrite", "output"];
    let colors = mix_colors();
    let total = mix.total().max(1);
    let parts: Vec<(u64, Hsla)> = values.into_iter().zip(colors).collect();
    let rows = (0..4).map(|i| {
        let percent = values[i] as f64 * 100.0 / total as f64;
        let percent = if percent > 0.0 && percent < 1.0 { "<1%".to_string() } else { format!("{percent:.0}%") };
        div()
            .flex()
            .items_center()
            .gap(look.px(6.0))
            .child(ui::square(look, 8.0, colors[i]))
            .child(look.text(t(cx, &format!("widgets.agentUsage.mix.{}", keys[i])), 11.0, look.secondary()).flex_1())
            .child(look.text(format::tokens(values[i]), 11.0, look.primary()).font_weight(look.semibold()))
            .child(div().w(look.px(28.0)).flex().justify_end().child(look.text(percent, 10.0, look.tertiary())))
    });
    let total = format::tokens(report.totals.tokens).into();
    div()
        .flex()
        .flex_col()
        .gap(look.px(8.0))
        .child(title(look, "widgets.agentUsage.mix.title", total, look.secondary(), cx))
        .child(ui::split(look, &parts, 3.0))
        .children(rows)
}

fn by_model(look: &Look, report: &Report, cx: &App) -> Div {
    let max = report.models.iter().map(|m| m.cost).fold(0.0, f64::max);
    let mut models = report.models.clone();
    models.sort_by(|a, b| b.cost.total_cmp(&a.cost));
    let rows = models.iter().map(|m| {
        let part = if max > 0.0 { (m.cost / max) as f32 } else { 0.0 };
        div()
            .flex()
            .flex_col()
            .gap(look.px(3.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(look.px(6.0))
                    .child(look.text(
                        if m.name.is_empty() { ui::family_name(m.family, cx) } else { m.name.clone().into() },
                        11.0,
                        look.primary(),
                    ))
                    .child(look.text(format::tokens(m.tokens), 10.0, look.tertiary()).flex_1())
                    .child(look.text(views::priced(m.cost), 11.0, look.primary()).font_weight(look.semibold())),
            )
            .child(div().h(look.px(2.0)).w(relative(part.max(0.01))).bg(look.family(m.family)))
    });
    let total = format::cost(&report.totals).into();
    div()
        .flex()
        .flex_col()
        .gap(look.px(8.0))
        .child(title(look, "widgets.agentUsage.byModel", total, look.secondary(), cx))
        .children(rows)
}

fn projects(look: &Look, report: &Report, cx: &App) -> Div {
    let row = |icon: &str, name: SharedString, sessions: usize, cost: f64, muted: bool| {
        let color = if muted { look.tertiary() } else { look.primary() };
        let mut label = look.text(name, 11.0, color).min_w_0().overflow_hidden().text_ellipsis();
        if !muted {
            label = label.font_weight(look.semibold());
        }
        let sessions = sessions.to_string();
        div()
            .flex()
            .items_center()
            .gap(look.px(6.0))
            .child(ui::icon(look, icon, 13.0, if muted { look.tertiary() } else { look.secondary() }))
            .child(label)
            .child(look.text(sessions, 10.0, look.tertiary()).flex_1())
            .child(look.text(views::priced(cost), 11.0, color).font_weight(look.semibold()))
    };
    let sessions = plural(cx, "widgets.agentUsage.sessions", report.totals.sessions as u64, &[]);
    let (more, more_sessions, more_cost) = report.more_projects;
    div()
        .flex()
        .flex_col()
        .gap(look.px(8.0))
        .child(title(look, "widgets.agentUsage.topProjects", sessions, look.tertiary(), cx))
        .children(report.projects.iter().map(|p| {
            let name: SharedString =
                if p.name.is_empty() { t(cx, "widgets.agentUsage.noProject") } else { p.name.clone().into() };
            row("folder", name, p.sessions, p.cost, false)
        }))
        .when(more > 0, |el| {
            let name = plural(cx, "widgets.agentUsage.more", more as u64, &[]);
            el.child(row("folders", name, more_sessions, more_cost, true))
        })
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
        .child(title(look, "widgets.agentUsage.activity", t(cx, "widgets.agentUsage.byHour"), look.tertiary(), cx))
        .child(div().flex().flex_col().gap(look.px(2.0)).children(rows))
        .child(hours)
}

//! The dock well (agents, today's cost or tokens, the day hour by hour) and the preview shown
//! while the pointer rests on it. The dock places both.

use zuno_core::{
    agent_usage::{
        Agent,
        limits::Limit,
        report::{ModelUse, Snapshot},
        store::unix_now,
    },
    tokens::{Rgba, sizes},
    widgets::{WidgetKind, agent_usage::DockShows},
};
use zuno_shell::gpui::{App, Div, Hsla, ParentElement as _, SharedString, Styled as _, div, rgb};
use zuno_ui::{
    Theme,
    i18n::{plural, t, t_with},
    style::Numeric as _,
    theme::hsla,
};

use super::{
    card::level,
    feed,
    format::{self, money},
    ui::{self, Look},
};
use crate::{picture::Shape, state::Store, widgets::kinds::subscriptions};

const PAD_LEFT: f32 = sizes::WELL_PAD_X;
const PAD_RIGHT: f32 = sizes::WELL_PAD_X;
const GAP: f32 = sizes::WELL_GAP;
const STACK_W: f32 = sizes::well_stack::WIDTH;
const CELL: f32 = 7.0;
const CELL_GAP: f32 = 2.0;
const GRID: f32 = 12.0 * CELL + 11.0 * CELL_GAP;
/// Families listed in the preview: two rows, the costliest first.
const PREVIEW_MODELS: usize = 4;
/// The cost and tokens column (`$999.99`, `99.9M tok` in tabular digits; longer truncates).
const TEXT_W: f32 = 54.0;

pub const PREVIEW_WIDTH: f32 = sizes::preview::REGULAR;
pub const PREVIEW_HEIGHT: f32 = sizes::preview::USAGE_HEIGHT;

/// What the well shows, when the widget is enabled in the dock.
pub fn shows(cx: &App) -> Option<DockShows> {
    let config = &Store::of(cx).config;
    config
        .widget_in_dock(WidgetKind::AgentUsage)
        .then(|| config.agent_usage().map(|s| s.dock).filter(|s| *s != DockShows::Hidden))
        .flatten()
}

/// The big and small lines of the well.
fn lines(shows: DockShows, data: Option<&Snapshot>, cx: &App) -> (SharedString, SharedString) {
    let today = data.map(|d| &d.today.totals);
    let cost: SharedString = today.map_or("…".into(), |t| format::cost(t).into());
    let count: SharedString = today.map_or("…".into(), |t| format::tokens(t.tokens).into());
    let tokens = t_with(cx, "widgets.agentUsage.tokens", &[("value", &count)]);
    if shows == DockShows::TokensActivity {
        (count, t_with(cx, "widgets.agentUsage.cost", &[("value", &cost)]))
    } else {
        (cost, tokens)
    }
}

/// Fixed width of the well for `shows`, independent of how many sources are active.
fn width_for(shows: DockShows) -> f32 {
    let grid = if shows == DockShows::Cost { 0.0 } else { GAP + 1.0 + GAP + GRID };
    PAD_LEFT + STACK_W + GAP + TEXT_W + grid + PAD_RIGHT
}

/// The well's width for its settings, whatever today's numbers or source count are; `None` when
/// hidden.
pub fn width(cx: &App) -> Option<f32> {
    shows(cx).map(width_for)
}

/// Up to three active agent icons in a fixed 42 px slot with adaptive circular sizes and an opaque
/// cutout ring matching the well fill when stacked.
fn dock_agents(look: &Look, agents: &[Agent]) -> Div {
    let shown = &agents[..agents.len().min(sizes::well_stack::MAX)];
    let layout = sizes::well_stack::layout(shown.len());
    let stacked = shown.len() >= 2;
    let ring = hsla(Rgba { a: 255, ..look.theme.tokens().colors.well });
    let pad = sizes::well_stack::RING;
    let mut out = div().flex_none().relative().w(look.px(STACK_W)).h(look.px(layout.icon));
    for (i, &agent) in shown.iter().enumerate().rev() {
        let x = layout.start_x + layout.step * i as f32;
        let icon = ui::agent_icon(look, agent, layout.icon, Shape::Circle);
        out = out.child(if stacked {
            div()
                .absolute()
                .left(look.px(x - pad))
                .top(look.px(-pad))
                .size(look.px(layout.icon + 2.0 * pad))
                .rounded_full()
                .bg(ring)
                .flex()
                .items_center()
                .justify_center()
                .child(icon)
        } else {
            div().absolute().left(look.px(x)).top_0().size(look.px(layout.icon)).child(icon)
        });
    }
    out
}

fn quota_agents(cx: &App) -> Vec<Agent> {
    let settings = Store::of(cx).config.agent_usage();
    [Agent::Codex, Agent::ClaudeCode].into_iter().filter(|agent| settings.is_some_and(|s| agent.is_on(s))).collect()
}

fn windows(limits: &[Limit], agent: Agent, now: i64) -> Vec<Limit> {
    let mut active: Vec<_> = limits.iter().copied().filter(|v| v.agent == agent && v.resets_at > now).collect();
    active.sort_by(|a, b| b.used_percent.total_cmp(&a.used_percent).then(a.window_minutes.cmp(&b.window_minutes)));
    active.truncate(2);
    active
}

fn limits_well(look: &Look, height: f32, data: Option<&Snapshot>, cx: &App) -> Div {
    let row = div()
        .absolute()
        .left_0()
        .top_0()
        .w(look.px(width_for(DockShows::Limits)))
        .h(look.px(height))
        .flex()
        .items_center()
        .justify_center()
        .px(look.px(PAD_LEFT));
    let agents = quota_agents(cx);
    if agents.is_empty() {
        return row.child(look.text(t(cx, "usage.dock.disabled"), 12.0, look.secondary()).truncate());
    }
    let now = unix_now();
    let limits = data.map_or(&[][..], |d| d.limits.as_slice());
    row.children(agents.into_iter().map(|agent| {
        let active = windows(limits, agent, now);
        let highest = active.first();
        let text = highest
            .map_or_else(|| if data.is_some() { "—" } else { "…" }.to_string(), |v| format::percent(v.used_percent));
        let mut icon = div()
            .relative()
            .size(look.px(28.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(ui::agent_icon(look, agent, 20.0, Shape::Circle));
        if let Some(value) = highest {
            icon = icon.child(subscriptions::ring(
                &look.theme,
                28.0,
                2.0,
                value.used_percent as f32 / 100.0,
                look.accent(),
                look.ink(0.14),
            ));
        }
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .justify_center()
            .gap(look.px(GAP))
            .child(icon)
            .child(look.text(text, 13.0, look.primary()).numeric().font_weight(look.bold()).truncate())
    }))
}

fn limits_preview(look: &Look, card: Div, data: &Snapshot, cx: &App) -> Div {
    let agents = quota_agents(cx);
    let now = unix_now();
    let mut card = card
        .gap(look.px(6.0))
        .child(look.text(t(cx, "usage.dock.quota"), 14.0, look.primary()).font_weight(look.bold()));
    if agents.is_empty() {
        return card.child(look.text(t(cx, "usage.dock.disabled"), 12.0, look.secondary()).whitespace_normal());
    }
    let mut has_quota = false;
    for agent in agents {
        let active = windows(&data.limits, agent, now);
        let mut body = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(look.text(ui::agent_name(agent), 12.0, look.primary()).font_weight(look.semibold()));
        if active.is_empty() {
            body = body.child(look.text(t(cx, "usage.dock.noQuota"), 11.0, look.secondary()).truncate());
        }
        for limit in active {
            has_quota = true;
            let label = t_with(
                cx,
                "usage.dock.reset",
                &[
                    ("window", &format::duration(i64::from(limit.window_minutes) * 60)),
                    ("value", &format::percent(limit.used_percent)),
                    ("time", &format::duration(limit.resets_at - now)),
                ],
            );
            body = body.child(look.text(label, 11.0, look.secondary()).truncate().numeric());
        }
        card = card.child(
            div()
                .flex()
                .items_center()
                .gap(look.px(8.0))
                .child(ui::agent_icon(look, agent, 24.0, Shape::Circle))
                .child(body),
        );
    }
    let hint = t(cx, if has_quota { "usage.dock.explain" } else { "usage.dock.empty" });
    card.child(look.text(hint, 11.0, look.secondary()).whitespace_normal())
}

/// The inside of the well, `height` tall.
pub fn well(theme: Theme, height: f32, cx: &App) -> Div {
    let look = Look::of(theme);
    let Some(shows) = shows(cx) else { return div() };
    let data = feed::data(cx);
    if shows == DockShows::Limits {
        return limits_well(&look, height, data.as_deref(), cx);
    }
    let (big, small) = lines(shows, data.as_deref(), cx);
    let shown: Vec<Agent> = ui::shown_agents(data.as_deref(), cx).into_iter().take(sizes::well_stack::MAX).collect();
    let ramp = Store::of(cx).config.agent_usage().map(|s| s.activity_colors.ramp()).unwrap_or_default();
    let mut row = div()
        .absolute()
        .left_0()
        .top_0()
        .h(look.px(height))
        .flex()
        .items_center()
        .gap(look.px(GAP))
        .pl(look.px(PAD_LEFT))
        .child(dock_agents(&look, &shown))
        .child(
            div()
                .flex_none()
                .w(look.px(TEXT_W))
                .flex()
                .flex_col()
                .child(
                    look.text(big, 13.0, look.primary())
                        .truncate()
                        .numeric()
                        .font_weight(look.bold())
                        .line_height(look.px(15.0)),
                )
                .child(look.text(small, 9.0, look.secondary()).truncate().numeric().line_height(look.px(11.0))),
        );
    if shows != DockShows::Cost {
        row = row.child(div().w(look.px(1.0)).h(look.px(18.0)).bg(look.ink(0.12))).child(hours(
            &look,
            data.as_deref(),
            ramp,
        ));
    }
    row
}

/// Two rows of twelve hours; the current one is clay with a light edge.
fn hours(look: &Look, data: Option<&Snapshot>, ramp: [u32; 4]) -> Div {
    let max = data.map_or(0, |d| d.today.hours.iter().map(|h| h.tokens).max().unwrap_or(0));
    let now = data.map_or(0, |d| d.today.hour);
    let cell = |hour: usize| {
        let tokens = data.map_or(0, |d| d.today.hours[hour].tokens);
        let color: Hsla = match level(tokens, max) {
            _ if hour > now => look.ink(0.03),
            _ if hour == now && data.is_some() => rgb(0xD97757).into(),
            Some(l) => rgb(ramp[l]).into(),
            None => look.ink(0.08),
        };
        let cell = div().flex_none().size(look.px(CELL)).rounded(look.px(1.5)).bg(color);
        if hour == now && data.is_some() {
            cell.border_1().border_color(Hsla { a: 0.7, ..rgb(0xFFFFFF).into() })
        } else {
            cell
        }
    };
    div()
        .flex()
        .flex_col()
        .gap(look.px(CELL_GAP))
        .children([0, 12].map(|start| div().flex().gap(look.px(CELL_GAP)).children((start..start + 12).map(cell))))
}

/// Today at a glance. The dock's preview card draws its background (`popup`), corners, stroke
/// and shadow.
pub fn preview(theme: Theme, cx: &App) -> Div {
    let look = Look::of(theme);
    let card = div()
        .w(look.px(PREVIEW_WIDTH))
        .h(look.px(PREVIEW_HEIGHT))
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(look.px(10.0))
        .p(look.px(sizes::preview::PAD))
        .text_color(look.primary());
    let Some(data) = feed::data(cx) else {
        return card.child(look.text(t(cx, "widgets.agentUsage.loading"), 11.0, look.tertiary()));
    };
    if shows(cx) == Some(DockShows::Limits) {
        return limits_preview(&look, card, &data, cx);
    }
    let today = &data.today;

    let line = |icon: &str, text: SharedString, color: Hsla| {
        div()
            .flex()
            .items_center()
            .gap(look.px(4.0))
            .child(ui::icon(&look, icon, 11.0, color))
            .child(look.text(text, 10.0, color).font_weight(look.semibold()))
    };
    let tokens = t_with(cx, "widgets.agentUsage.tokens", &[("value", &format::tokens(today.totals.tokens))]);
    let partial = today.totals.unpriced_tokens > 0;
    let rate = if partial {
        t(cx, if today.totals.cost > 0.0 { "usage.dock.partial" } else { "usage.dock.unpriced" })
    } else {
        t_with(cx, "widgets.agentUsage.rate", &[("value", &money(today.last_hour))])
    };
    let header = div()
        .flex()
        .items_start()
        .justify_between()
        .child(
            div()
                .flex()
                .flex_col()
                .child(look.text(t(cx, "widgets.agentUsage.today"), 10.0, look.tertiary()).font_weight(look.semibold()))
                .child(
                    look.text(format::cost(&today.totals), 24.0, look.primary()).font_weight(look.bold()).truncate(),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .gap(look.px(3.0))
                .child(line("layers", tokens, look.secondary()))
                .child(line(
                    "chat",
                    plural(cx, "widgets.agentUsage.sessions", today.totals.sessions as u64, &[]),
                    look.secondary(),
                ))
                .child(line("fire", rate, look.up())),
        );

    let value = |m: &ModelUse| if partial { m.tokens as f64 } else { m.cost };
    let max = today.hours.iter().map(|h| h.models.iter().map(value).sum::<f64>()).fold(0.0, f64::max);
    let bars = div()
        .flex()
        .flex_col()
        .gap(look.px(3.0))
        .child(div().flex().gap(look.px(2.0)).children(today.hours.iter().map(|h| {
            let mut bar = div().flex().flex_col().justify_end().items_center().h(look.px(36.0));
            for model in h.models.iter().rev().filter(|m| value(m) > 0.0 && max > 0.0) {
                let height = ((value(model) / max) as f32 * 36.0).max(1.0);
                bar = bar.child(div().flex_none().w(look.px(9.0)).h(look.px(height)).bg(look.model(model)));
            }
            div().flex_1().flex().justify_center().child(bar)
        })))
        .child(
            div()
                .flex()
                .justify_between()
                .children(["00", "06", "12", "18", "24"].map(|h| look.text(h, 9.0, look.tertiary()))),
        );

    let mix = &today.mix;
    let cached = mix.cache_read + mix.cache_write + mix.cache_write_long;
    let parts: [(u64, Hsla, &str); 3] = [
        (mix.input, rgb(0x2F6BEB).into(), "widgets.agentUsage.in"),
        (mix.output, rgb(0x7C3AED).into(), "widgets.agentUsage.out"),
        (cached, rgb(0x7FA8F5).into(), "widgets.agentUsage.cache"),
    ];
    let legend = div().flex().gap(look.px(10.0)).children(parts.map(|(value, color, key)| {
        div().flex().items_center().gap(look.px(4.0)).child(ui::square(&look, 6.0, color)).child(look.text(
            t_with(cx, key, &[("value", &format::tokens(value))]),
            10.0,
            look.secondary(),
        ))
    }));
    let mix = div()
        .flex()
        .flex_col()
        .gap(look.px(6.0))
        .child(ui::split(&look, &parts.map(|p| (p.0, p.1)), 2.0))
        .child(legend);

    let models = ui::model_grid_colored(
        &look,
        &costliest(&today.models),
        |m| {
            if partial { format::tokens(m.tokens) } else { money(m.cost) }
        },
        11.0,
        cx,
        |model| look.model(model),
    );
    card.child(header).child(bars).child(models).child(mix)
}

/// The costliest families, in chart order, so the legend keeps its two rows.
fn costliest(models: &[ModelUse]) -> Vec<ModelUse> {
    let mut kept = models.to_vec();
    kept.sort_by(|a, b| b.cost.total_cmp(&a.cost).then(b.tokens.cmp(&a.tokens)));
    kept.truncate(PREVIEW_MODELS);
    kept.sort_by_key(|m| m.family);
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_windows_prioritize_highest_current_percentage_per_agent() {
        let sample =
            Limit { agent: Agent::Codex, used_percent: 23.0, window_minutes: 300, observed_at: 5, resets_at: 50 };
        let samples = [
            sample,
            Limit { used_percent: 81.0, window_minutes: 10080, ..sample },
            Limit { resets_at: 10, used_percent: 100.0, ..sample },
            Limit { agent: Agent::ClaudeCode, used_percent: 93.0, ..sample },
        ];
        let current = windows(&samples, Agent::Codex, 10);
        assert_eq!(current, [samples[1], sample]);
        assert_eq!(windows(&samples, Agent::ClaudeCode, 10), [samples[3]]);
        assert!(windows(&samples, Agent::Codex, 50).is_empty());
    }

    #[test]
    fn well_width_is_fixed_and_icon_size_adapts_by_source_count() {
        assert_eq!(width_for(DockShows::Limits), 240.0);
        assert_eq!(width_for(DockShows::Cost), 119.0);
        assert_eq!(width_for(DockShows::CostActivity), 240.0);
        assert_eq!(width_for(DockShows::TokensActivity), 240.0);

        let one = sizes::well_stack::layout(1);
        let two = sizes::well_stack::layout(2);
        let three = sizes::well_stack::layout(3);
        let four = sizes::well_stack::layout(4);
        assert!(one.icon > two.icon && two.icon > three.icon);
        assert_eq!(four, three);
        assert_eq!((one.icon, one.start_x), (26.0, 8.0));
        assert_eq!((two.icon, two.step, two.start_x), (23.0, 13.0, 3.0));
        assert_eq!((three.icon, three.step, three.start_x), (20.0, 11.0, 0.0));
    }
}

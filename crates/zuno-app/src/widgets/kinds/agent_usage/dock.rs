//! The dock well (agents, today's cost or tokens, the day hour by hour) and the preview shown
//! while the pointer rests on it. The dock places both.

use zuno_core::{
    agent_usage::{
        Agent,
        alerts::WARN,
        report::{ModelUse, Snapshot},
        store::unix_now,
    },
    money::symbol,
    tokens::{Rgba, sizes},
    widgets::{WidgetKind, agent_usage::DockShows},
};
use zuno_shell::gpui::{App, Div, Hsla, ParentElement as _, SharedString, Styled as _, Window, div, rgb};
use zuno_ui::{
    Theme,
    i18n::{plural, t, t_with},
    style::Numeric as _,
    theme::hsla,
};

use super::{
    card::level,
    currency, feed,
    format::{self, money},
    gauges,
    ui::{self, Column, Look},
};
use crate::{picture::Shape, state::Store};

const PAD_LEFT: f32 = sizes::WELL_PAD_X;
const PAD_RIGHT: f32 = sizes::WELL_PAD_X;
const GAP: f32 = sizes::WELL_GAP;
const STACK_W: f32 = sizes::well_stack::WIDTH;
const CELL: f32 = 7.0;
const CELL_GAP: f32 = 2.0;
const GRID: f32 = 12.0 * CELL + 11.0 * CELL_GAP;
/// Families listed in the preview: two rows, the costliest first.
const PREVIEW_MODELS: usize = 4;
/// The cost and tokens column (`$999.99`, `99.9M tok` in tabular digits; longer truncates), and
/// the one for amounts such as `CL$134,351`.
const TEXT_W: f32 = 54.0;
const WIDE_TEXT_W: f32 = 82.0;

fn text_width() -> f32 {
    if symbol(&currency::shown().code).chars().count() > 1 { WIDE_TEXT_W } else { TEXT_W }
}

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
    PAD_LEFT + STACK_W + GAP + text_width() + grid + PAD_RIGHT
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

fn limits_well(look: &Look, height: f32, data: Option<&Snapshot>, window: &mut Window, cx: &mut App) -> Div {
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
    let agents = gauges::quota_agents(cx);
    if agents.is_empty() {
        return row.child(look.text(t(cx, "usage.dock.disabled"), 12.0, look.secondary()).truncate());
    }
    let now = unix_now();
    let limits = data.map_or(&[][..], |d| d.limits.as_slice());
    let cells: Vec<_> = agents
        .into_iter()
        .map(|agent| {
            let active = gauges::windows(limits, agent, now);
            let highest = active.iter().max_by(|a, b| a.used_percent.total_cmp(&b.used_percent));
            let text = highest.map_or_else(
                || if data.is_some() { "—" } else { "…" }.to_string(),
                |v| format::percent(v.used_percent),
            );
            // The figure stays plain until there is something to warn about.
            let tint = highest
                .filter(|v| v.used_percent >= WARN)
                .map_or(look.primary(), |v| gauges::tint(look, v.used_percent));
            let mut icon = div()
                .relative()
                .size(look.px(28.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(ui::agent_icon(look, agent, 20.0, Shape::Circle));
            if let Some(value) = highest {
                icon = icon.child(gauges::ring(look, "usage-well", value, 28.0, 2.5, window, cx).absolute().inset_0());
            }
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .justify_center()
                .gap(look.px(GAP))
                .child(icon)
                .child(look.text(text, 13.0, tint).numeric().font_weight(look.bold()).truncate())
        })
        .collect();
    row.children(cells)
}

fn limits_preview(look: &Look, card: Div, data: &Snapshot, window: &mut Window, cx: &mut App) -> Div {
    let now = unix_now();
    let any = gauges::quota_agents(cx).into_iter().any(|agent| !gauges::windows(&data.limits, agent, now).is_empty());
    let title = look.text(t(cx, "usage.dock.quota"), 13.0, look.primary()).font_weight(look.bold());
    let card = card.child(title).child(gauges::columns(look, "usage-preview-limits", Some(data), 108.0, window, cx));
    if any {
        return card;
    }
    card.child(look.text(t(cx, "usage.dock.empty"), 11.0, look.secondary()).whitespace_normal())
}

/// The inside of the well, `height` tall.
pub fn well(theme: Theme, height: f32, window: &mut Window, cx: &mut App) -> Div {
    let look = Look::of(theme);
    let Some(shows) = shows(cx) else { return div() };
    let data = feed::data(cx);
    if shows == DockShows::Limits {
        return limits_well(&look, height, data.as_deref(), window, cx);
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
                .w(look.px(text_width()))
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
pub fn preview(theme: Theme, window: &mut Window, cx: &mut App) -> Div {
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
        return limits_preview(&look, card, &data, window, cx);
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
    let columns: Vec<Column> = today
        .hours
        .iter()
        .enumerate()
        .map(|(i, hour)| Column {
            parts: hour.models.iter().map(|m| (value(m), look.model(m))).collect(),
            label: SharedString::default(),
            strong: false,
            tip: format!("{i:02}").into(),
        })
        .collect();
    let max = columns.iter().map(Column::total).fold(0.0, f64::max);
    let bars = div()
        .flex()
        .flex_col()
        .gap(look.px(3.0))
        .child(ui::bars(&look, "usage-preview-hour", &columns, max, 36.0, 9.0, window, cx))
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
        .child(ui::split(&look, "usage-preview-mix", &parts.map(|p| (p.0, p.1)), 4.0, window, cx))
        .child(legend);

    let models = ui::model_grid(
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

//! The dock well (agents, today's cost or tokens, the day hour by hour) and the preview shown
//! while the pointer rests on it. The dock places both.

use zuno_core::{
    agent_usage::report::{ModelUse, Snapshot},
    tokens::sizes,
    widgets::agent_usage::DockShows,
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
use crate::state::Store;

const PAD_LEFT: f32 = sizes::WELL_PAD_X;
const PAD_RIGHT: f32 = sizes::WELL_PAD_X;
const GAP: f32 = sizes::WELL_GAP;
const CIRCLE: f32 = 22.0;
const OFFSET: f32 = 12.0;
const CELL: f32 = 7.0;
const CELL_GAP: f32 = 2.0;
const GRID: f32 = 12.0 * CELL + 11.0 * CELL_GAP;
/// Families listed in the preview: two rows, the costliest first.
const PREVIEW_MODELS: usize = 4;
/// The cost and tokens column (`$999.99`, `99.9M tok` in tabular digits; longer truncates).
const TEXT_W: f32 = 54.0;

pub const PREVIEW_WIDTH: f32 = sizes::preview::REGULAR;
pub const PREVIEW_HEIGHT: f32 = sizes::preview::USAGE_HEIGHT;

/// What the well shows, when the widget is placed and the well is not turned off.
pub fn shows(cx: &App) -> Option<DockShows> {
    Store::of(cx).config.agent_usage().map(|s| s.dock).filter(|s| *s != DockShows::Hidden)
}

/// The big and small lines of the well.
pub fn lines(cx: &App) -> Option<(SharedString, SharedString)> {
    let shows = shows(cx)?;
    let data = feed::data(cx);
    let today = data.as_deref().map(|d| &d.today.totals);
    let cost: SharedString = today.map_or("…".into(), |t| money(t.cost).into());
    let count: SharedString = today.map_or("…".into(), |t| format::tokens(t.tokens).into());
    let tokens = t_with(cx, "widgets.agentUsage.tokens", &[("value", &count)]);
    Some(if shows == DockShows::TokensActivity {
        (count, t_with(cx, "widgets.agentUsage.cost", &[("value", &cost)]))
    } else {
        (cost, tokens)
    })
}

/// Width of the overlapping agent icon stack for `count` shown sources (1..=4).
fn stack_width(count: usize) -> f32 {
    let n = count.clamp(1, 4);
    CIRCLE + OFFSET * (n - 1) as f32
}

/// Width of the well for `shows` and `shown_count` active sources.
fn width_for(shows: DockShows, shown_count: usize) -> f32 {
    let grid = if shows == DockShows::Cost { 0.0 } else { GAP + 1.0 + GAP + GRID };
    PAD_LEFT + stack_width(shown_count) + GAP + TEXT_W + grid + PAD_RIGHT
}

/// The well's width for its settings and shown sources, whatever today's numbers are; `None` when
/// hidden.
pub fn width(cx: &App) -> Option<f32> {
    let shows = shows(cx)?;
    let data = feed::data(cx);
    let shown = ui::shown_agents(data.as_deref(), cx);
    Some(width_for(shows, shown.len()))
}

/// The inside of the well, `height` tall.
pub fn well(theme: Theme, height: f32, cx: &App) -> Div {
    let look = Look::of(theme);
    let Some(shows) = shows(cx) else { return div() };
    let Some((big, small)) = lines(cx) else { return div() };
    let data = feed::data(cx);
    let shown = ui::shown_agents(data.as_deref(), cx);
    let ring: Hsla =
        if look.theme.is_dark() { hsla(look.theme.tokens().colors.surface_solid) } else { rgb(0xE0E5EC).into() };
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
        .child(
            div()
                .flex_none()
                .w(look.px(stack_width(shown.len())))
                .child(ui::agents(&look, &shown, CIRCLE, OFFSET, ring)),
        )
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
    let rate = t_with(cx, "widgets.agentUsage.rate", &[("value", &money(today.last_hour))]);
    let header = div()
        .flex()
        .items_start()
        .justify_between()
        .child(
            div()
                .flex()
                .flex_col()
                .child(look.text(t(cx, "widgets.agentUsage.today"), 10.0, look.tertiary()).font_weight(look.semibold()))
                .child(look.text(money(today.totals.cost), 24.0, look.primary()).font_weight(look.bold())),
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

    let max = today.hours.iter().map(|h| h.cost.iter().sum::<f64>()).fold(0.0, f64::max);
    let bars = div()
        .flex()
        .flex_col()
        .gap(look.px(3.0))
        .child(
            div().flex().gap(look.px(2.0)).children(
                today
                    .hours
                    .iter()
                    .map(|h| div().flex_1().flex().justify_center().child(ui::stack(&look, &h.cost, max, 36.0, 9.0))),
            ),
        )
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

    let models = ui::model_grid(&look, &costliest(&today.models), |m| money(m.cost), 11.0, cx);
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
    fn compact_well_widths_follow_shown_sources() {
        assert_eq!(stack_width(1), 22.0);
        assert_eq!(stack_width(2), 34.0);
        assert_eq!(stack_width(3), 46.0);
        assert_eq!(stack_width(4), 58.0);
        assert_eq!(width_for(DockShows::CostActivity, 2), 232.0);
        assert_eq!(width_for(DockShows::TokensActivity, 2), 232.0);
        assert_eq!(width_for(DockShows::Cost, 2), 111.0);
    }
}

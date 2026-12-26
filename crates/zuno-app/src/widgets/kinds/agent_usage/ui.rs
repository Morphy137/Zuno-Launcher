//! Drawing pieces shared by the surfaces. The design is drawn for Frost: text, tracks and rings
//! come from the theme, the chart colours are the widget's own.

use zuno_core::{
    agent_usage::{
        Agent, Family,
        report::{ModelUse, Snapshot},
    },
    tokens::Shadow,
    widgets::agents::model_label,
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Toggled, Window, div,
    prelude::FluentBuilder as _, relative, rgb, svg, white,
};
use zuno_ui::{
    Theme,
    actions::{Activate, CONTEXT},
    components::Tooltip,
    i18n::t,
    motion::{Transition, animate},
    style::{Feedback as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

pub use crate::widgets::MenuAction as OnMenu;
use crate::{
    brand::{self, Brand},
    picture::Shape,
    state::Store,
    widgets::kinds::gauge::{jump, jump_from},
};

/// The theme at the scale of the surface being drawn.
#[derive(Clone)]
pub struct Look {
    pub theme: Theme,
    k: f32,
}

impl Look {
    pub fn new(cx: &App) -> Self {
        Self { theme: Theme::of(cx).clone(), k: 1.0 }
    }

    /// Everything drawn `k` times larger.
    pub fn scaled(theme: Theme, k: f32) -> Self {
        Self { theme, k }
    }

    /// With another theme (the dock has its own).
    pub fn of(theme: Theme) -> Self {
        Self { theme, k: 1.0 }
    }

    /// How much larger than the design it draws, for pieces that take a theme and unscaled px.
    pub fn scale(&self) -> f32 {
        self.k
    }

    pub fn px(&self, value: f32) -> Pixels {
        self.theme.px(value * self.k)
    }

    pub fn primary(&self) -> Hsla {
        hsla(self.theme.tokens().colors.text_primary)
    }

    pub fn secondary(&self) -> Hsla {
        hsla(self.theme.tokens().colors.text_secondary)
    }

    pub fn tertiary(&self) -> Hsla {
        hsla(self.theme.tokens().colors.text_tertiary)
    }

    pub fn accent(&self) -> Hsla {
        hsla(self.theme.tokens().colors.accent)
    }

    /// A neutral wash of the text colour: tracks, tiles, dividers.
    pub fn ink(&self, alpha: f32) -> Hsla {
        Hsla { a: alpha, ..self.primary() }
    }

    /// Spending went up.
    pub fn up(&self) -> Hsla {
        rgb(if self.theme.is_dark() { 0xFB923C } else { 0xC2410C }).into()
    }

    /// Spending went down, or money saved.
    pub fn down(&self) -> Hsla {
        rgb(if self.theme.is_dark() { 0x4ADE80 } else { 0x15803D }).into()
    }

    pub fn family(&self, family: Family) -> Hsla {
        rgb(match family {
            Family::Fable => 0x7C2D12,
            Family::Opus => 0xB4532A,
            Family::Sonnet => 0xE07A5F,
            Family::Haiku => 0xF2B48C,
            Family::Gpt if self.theme.is_dark() => 0xC9CFDA,
            Family::Gpt => 0x2B3340,
            Family::Gemini => 0x4796E3,
            Family::Other => 0x8A92A0,
        })
        .into()
    }

    /// Related model tiers share a hue; higher-capability tiers are brighter.
    pub fn model(&self, model: &ModelUse) -> Hsla {
        let name = model.name.to_ascii_lowercase();
        let color = match model.family {
            Family::Fable | Family::Opus => 0xFFB17E,
            Family::Sonnet => 0xE57B54,
            Family::Haiku => 0xA64C31,
            Family::Gpt if name.contains("nano") || name.contains("luna") => 0x2850A0,
            Family::Gpt if name.contains("mini") || name.contains("terra") => 0x3973CE,
            Family::Gpt if name.contains("pro") || name.contains("astra") => 0xA5D0FF,
            Family::Gpt if name.contains("sol") => 0x85B8F6,
            Family::Gpt => 0x6CA9F4,
            Family::Gemini if name.contains("flash-lite") => 0x6651A5,
            Family::Gemini if name.contains("flash") => 0x8D72C9,
            Family::Gemini if name.contains("pro") => 0xC9ADFF,
            Family::Gemini => 0xAA8BE3,
            Family::Other => 0x8A92A0,
        };
        rgb(color).into()
    }

    pub fn semibold(&self) -> FontWeight {
        self.theme.semibold()
    }

    pub fn bold(&self) -> FontWeight {
        FontWeight::BOLD
    }

    /// A line of text.
    pub fn text(&self, text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        div()
            .whitespace_nowrap()
            .text_size(self.px(size))
            .line_height(self.px((size * 1.3).round()))
            .text_color(color)
            .child(text.into())
    }
}

pub fn family_name(family: Family, cx: &App) -> SharedString {
    match family {
        Family::Fable => "Fable".into(),
        Family::Opus => "Opus".into(),
        Family::Sonnet => "Sonnet".into(),
        Family::Haiku => "Haiku".into(),
        Family::Gpt => "GPT-5".into(),
        Family::Gemini => "Gemini".into(),
        Family::Other => t(cx, "widgets.agentUsage.family.other"),
    }
}

pub fn agent_name(agent: Agent) -> &'static str {
    agent.name()
}

/// A glyph of `icons/usage/` in `color`.
pub fn icon(look: &Look, name: &str, size: f32, color: Hsla) -> AnyElement {
    svg()
        .flex_none()
        .path(zuno_core::icons::style_path(look.theme.tokens().icons, "usage", name))
        .size(look.px(size))
        .text_color(color)
        .into_any_element()
}

/// The agent's app icon cut to `shape`; one without a free logo shows its initials on its colour.
pub fn agent_icon(look: &Look, agent: Agent, size: f32, shape: Shape) -> AnyElement {
    let brand = match agent {
        Agent::ClaudeCode => Brand::Claude,
        Agent::Codex => Brand::OpenAi,
        Agent::OpenCode => Brand::OpenCode,
        Agent::GeminiCli => Brand::Gemini,
        Agent::Antigravity => Brand::Antigravity,
        Agent::Copilot => Brand::Copilot,
        Agent::Qwen => Brand::Qwen,
        Agent::Kimi => Brand::Kimi,
        Agent::Cline => Brand::Cline,
        Agent::DeepSeek => Brand::DeepSeek,
        Agent::ZCode => Brand::ZCode,
        Agent::Pi => Brand::Pi,
        Agent::Grok => return initials(look, agent, "GK", size, shape),
        Agent::Kilo => return initials(look, agent, "KC", size, shape),
        Agent::Amp => return initials(look, agent, "A", size, shape),
        Agent::Droid => return initials(look, agent, "D", size, shape),
        Agent::Goose => return initials(look, agent, "G", size, shape),
        Agent::OpenClaw => return initials(look, agent, "OC", size, shape),
        Agent::Hermes => return initials(look, agent, "H", size, shape),
        Agent::Codebuff => return initials(look, agent, "CB", size, shape),
    };
    brand::icon(brand, look.px(size), shape, &look.theme)
}

fn initials(look: &Look, agent: Agent, text: &'static str, size: f32, shape: Shape) -> AnyElement {
    let corner = match shape {
        Shape::Rounded(corner) => corner,
        _ => look.px(size / 2.0),
    };
    div()
        .flex_none()
        .size(look.px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(corner)
        .bg(agent_color(agent))
        .text_size(look.px(size * if text.chars().count() > 1 { 0.4 } else { 0.55 }))
        .font_weight(look.bold())
        .text_color(white())
        .child(text)
        .into_any_element()
}

/// The agents with usage in the snapshot, most used first; every source the settings read
/// before there is any.
pub fn shown_agents(data: Option<&Snapshot>, cx: &App) -> Vec<Agent> {
    let settings = Store::of(cx).config.agent_usage();
    let on = |agent: &Agent| settings.is_none_or(|s| agent.is_on(s));
    match data {
        Some(data) if data.agents.iter().any(on) => data.agents.iter().copied().filter(on).collect(),
        _ => Agent::ALL.into_iter().filter(on).collect(),
    }
}

/// The agents' app icons in overlapping circles, the first on top. Past the first few, more of
/// them would only crowd the title next to them.
pub fn agents(look: &Look, agents: &[Agent], circle: f32, offset: f32, ring: Hsla) -> Div {
    const MOST: usize = 4;
    let agents = &agents[..agents.len().min(MOST)];
    let width = circle + offset * agents.len().saturating_sub(1) as f32;
    let mut out = div().flex_none().relative().w(look.px(width)).h(look.px(circle));
    for (i, &agent) in agents.iter().enumerate().rev() {
        // The ring is an outer circle 2 px wider on each side.
        out = out.child(
            div()
                .absolute()
                .left(look.px(offset * i as f32 - 2.0))
                .top(look.px(-2.0))
                .size(look.px(circle + 4.0))
                .rounded_full()
                .bg(ring)
                .flex()
                .items_center()
                .justify_center()
                .child(agent_icon(look, agent, circle, Shape::Circle)),
        );
    }
    out
}

pub fn square(look: &Look, size: f32, color: Hsla) -> Div {
    div().flex_none().size(look.px(size)).rounded(look.px(1.0)).bg(color)
}

/// Colours of cache reads, input, cache writes and output.
pub fn mix_colors() -> [Hsla; 4] {
    [rgb(0x7FA8F5).into(), rgb(0x2F6BEB).into(), rgb(0xB9A4F8).into(), rgb(0x7C3AED).into()]
}

/// The provider's colour in charts.
pub fn agent_color(agent: Agent) -> Hsla {
    rgb(match agent {
        Agent::ClaudeCode => 0xE07A5F,
        Agent::Codex => 0x5B8AF0,
        Agent::OpenCode => 0x8A92A0,
        Agent::GeminiCli => 0x9B72CB,
        Agent::Antigravity => 0x2FB8A6,
        Agent::Copilot => 0x6E7F96,
        Agent::Qwen => 0x615CED,
        Agent::Kimi => 0x1783FF,
        Agent::Grok => 0x52525B,
        Agent::DeepSeek => 0x4D6BFE,
        Agent::Cline => 0x8B7CF6,
        Agent::Kilo => 0xB58A00,
        Agent::Amp => 0xE5484D,
        Agent::Droid => 0xD9622B,
        Agent::Goose => 0x3F8F6B,
        Agent::Pi => 0xC2477F,
        Agent::OpenClaw => 0xD13B3B,
        Agent::Hermes => 0xA0742A,
        Agent::ZCode => 0x3C82C4,
        Agent::Codebuff => 0x4E9A2E,
    })
    .into()
}

/// The share of a bar that is worth a transition: usage creeps while an agent works, and less than
/// this moves a pixel at most.
const STEP: f32 = 0.02;

/// A figure on its way to `value`; it does not count through small changes.
pub fn figure(id: &'static str, value: f64, window: &mut Window, cx: &mut App) -> f64 {
    let step = value.abs() as f32 * STEP;
    let shown = jump(id, value as f32, step, Transition::data(cx), window, cx);
    // f32 only carries the way there; at rest it is the figure itself.
    if shown == value as f32 { value } else { f64::from(shown) }
}

/// A rounded horizontal bar with `part` of it filled, growing from empty when it appears.
pub fn meter(look: &Look, id: String, part: f32, height: f32, color: Hsla, window: &mut Window, cx: &mut App) -> Div {
    let part = jump_from(SharedString::from(id), 0.0, part, STEP, Transition::data(cx), window, cx);
    let fill = div().h_full().rounded_full().w(relative(part.clamp(0.0, 1.0))).bg(color);
    let fill = if part > 0.0 { fill.min_w(look.px(height)) } else { fill };
    div().h(look.px(height)).rounded_full().bg(look.ink(0.08)).child(fill)
}

/// One bar of a chart: its stacked parts from the bottom up.
pub struct Column {
    pub parts: Vec<(f64, Hsla)>,
    /// Under the bar; may be empty.
    pub label: SharedString,
    pub strong: bool,
    pub tip: SharedString,
}

impl Column {
    pub fn total(&self) -> f64 {
        self.parts.iter().map(|part| part.0).sum()
    }
}

/// `columns` side by side, `max` being `height` tall. They grow from the floor when they appear.
#[allow(clippy::too_many_arguments)]
pub fn bars(
    look: &Look,
    id: &str,
    columns: &[Column],
    max: f64,
    height: f32,
    width: f32,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let data = Transition::data(cx);
    let mut row = div().w_full().flex().h(look.px(height));
    for (i, column) in columns.iter().enumerate() {
        let id = SharedString::from(format!("{id}-{i}"));
        let total = column.total();
        let target = if max > 0.0 { (total / max) as f32 } else { 0.0 };
        let share = jump_from(id.clone(), 0.0, target, STEP, data, window, cx);
        let mut bar = div().w(look.px(width)).max_w_full().flex().flex_col();
        if total > 0.0 {
            let tall = (share * height).max(2.0);
            bar = bar.h(look.px(tall));
            let shown: Vec<_> = column.parts.iter().filter(|part| part.0 > 0.0).rev().collect();
            for (j, (value, color)) in shown.into_iter().enumerate() {
                let part = div().w_full().h(relative((value / total) as f32)).bg(*color);
                let round = look.px((width / 3.0).min(4.0).min(tall));
                bar = bar.child(part.when(j == 0, |el| el.rounded_t(round)));
            }
        }
        let cell = div().id(id).flex_1().min_w_0().h_full().flex().flex_col().justify_end().items_center().child(bar);
        row = row.child(cell.when(total > 0.0, |el| el.tooltip(Tooltip::text(column.tip.clone()))));
    }
    row
}

/// The labels under [`bars`].
pub fn bar_labels(look: &Look, columns: &[Column]) -> Div {
    div().w_full().flex().children(columns.iter().map(|column| {
        let mut label =
            look.text(column.label.clone(), 9.0, if column.strong { look.primary() } else { look.tertiary() });
        if column.strong {
            label = label.font_weight(look.bold());
        }
        let cell = div().flex_1().min_w_0().flex();
        // The word for today is wider than a narrow bar: it ends with it.
        if column.strong && columns.len() > 7 {
            cell.justify_end().child(label)
        } else {
            cell.justify_center().child(label)
        }
    }))
}

/// A horizontal bar split in proportion; the parts move to their new share.
pub fn split(look: &Look, id: &str, parts: &[(u64, Hsla)], height: f32, window: &mut Window, cx: &mut App) -> Div {
    let total: u64 = parts.iter().map(|p| p.0).sum();
    let data = Transition::data(cx);
    let mut bar = div().w_full().flex().gap(look.px(2.0)).h(look.px(height));
    if total == 0 {
        return bar.rounded_full().bg(look.ink(0.08));
    }
    for (i, &(value, color)) in parts.iter().enumerate() {
        let id = SharedString::from(format!("{id}-{i}"));
        let share = jump(id, value as f32 / total as f32, STEP, data, window, cx);
        if share <= 0.0 {
            continue;
        }
        let mut part = div().h_full().min_w(look.px(3.0)).rounded(look.px((height / 3.0).min(4.0))).bg(color);
        part.style().flex_grow = Some(share);
        part.style().flex_basis = Some(relative(0.0).into());
        bar = bar.child(part);
    }
    bar
}

/// Choices side by side in a track, the pill sliding to the chosen one.
pub fn segments(
    look: &Look,
    id: &'static str,
    labels: &[SharedString],
    chosen: usize,
    pick: impl Fn(usize, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let share = 1.0 / labels.len().max(1) as f32;
    let at = animate(id, chosen as f32, Transition::data(cx), window, cx);
    let radius = look.px(look.theme.corners(5.0));
    let lift = Shadow::new(0.0, 1.0, 2.0, look.theme.tokens().colors.shadow);
    let pill = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(relative(at * share))
        .w(relative(share))
        .rounded(radius)
        .bg(text_on(look))
        .shadow(vec![look.theme.shadow(&lift)]);
    let mut row = div().relative().size_full().flex().child(pill);
    for (i, label) in labels.iter().enumerate() {
        let selected = i == chosen;
        let id = ElementId::from((id, i));
        let focus = focus_handle(&id, window, cx);
        let ring = focus_visible(&focus, window);
        let (click, key) = (pick.clone(), pick.clone());
        row = row.child(
            div()
                .id(id)
                .relative()
                .track_focus(&focus)
                .key_context(CONTEXT)
                .aria_toggled(if selected { Toggled::True } else { Toggled::False })
                .role(Role::Button)
                .aria_label(label.clone())
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius)
                .when(!selected, |el| el.dimming())
                .child(
                    look.text(label.clone(), 12.0, if selected { look.primary() } else { look.secondary() })
                        .truncate()
                        .font_weight(look.semibold()),
                )
                // The press must not start a card drag.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| click(i, cx))
                .on_action(move |_: &Activate, _, cx| key(i, cx))
                .when(ring, |el| el.child(focus_ring(&look.theme, radius, 1.0))),
        );
    }
    div()
        .flex_none()
        .h(look.px(24.0))
        .p(look.px(2.0))
        .rounded(look.px(look.theme.corners(7.0)))
        .bg(look.ink(0.06))
        .child(row)
}

/// Arrow and percent against the previous period.
pub fn trend(look: &Look, percent: i64, label: Option<SharedString>) -> Div {
    let (name, color) = if percent >= 0 { ("trendUp", look.up()) } else { ("trendDown", look.down()) };
    let text = label.unwrap_or_else(|| format!("{}%", percent.abs()).into());
    div()
        .flex()
        .items_center()
        .gap(look.px(2.0))
        .child(icon(look, name, 11.0, color))
        .child(look.text(text, 10.0, color).font_weight(look.semibold()))
}

/// Legend of the models: square, name and value, two to a row.
pub fn model_grid(
    look: &Look,
    models: &[ModelUse],
    value: impl Fn(&ModelUse) -> String,
    size: f32,
    cx: &App,
    color: impl Fn(&ModelUse) -> Hsla,
) -> Div {
    let mut grid = div().w_full().flex().flex_wrap().justify_between().gap_y(look.px(size - 5.0));
    for model in models {
        grid = grid.child(
            div()
                .w(relative(0.47))
                .flex()
                .items_center()
                .gap(look.px(5.0))
                .child(square(look, size - 3.0, color(model)))
                .child(
                    look.text(
                        if model.name.is_empty() {
                            family_name(model.family, cx)
                        } else {
                            model_label(&model.name).into()
                        },
                        size,
                        look.secondary(),
                    )
                    .flex_1()
                    .min_w_0()
                    .truncate(),
                )
                .child(look.text(value(model), size, look.primary()).font_weight(look.semibold())),
        );
    }
    grid.when(models.is_empty(), |g| g.child(look.text(t(cx, "widgets.agentUsage.empty"), size, look.tertiary())))
}

pub(super) fn text_on(look: &Look) -> Hsla {
    hsla(look.theme.tokens().colors.card_solid)
}

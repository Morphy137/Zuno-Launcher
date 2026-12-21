//! Drawing pieces shared by the surfaces. The design is drawn for Frost: text, tracks and rings
//! come from the theme, the chart colours are the widget's own.

use zuno_core::agent_usage::{
    Agent, Family,
    report::{ByFamily, ModelUse, Snapshot},
};
use zuno_shell::gpui::{
    AnyElement, App, Div, FontWeight, Hsla, IntoElement, ParentElement as _, Pixels, SharedString, Styled as _, div,
    prelude::FluentBuilder as _, relative, rgb, svg,
};
use zuno_ui::{Theme, i18n::t, theme::hsla};

pub use crate::widgets::MenuAction as OnMenu;
use crate::{
    brand::{self, Brand},
    picture::Shape,
    state::Store,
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
    match agent {
        Agent::ClaudeCode => "Claude Code",
        Agent::Codex => "Codex",
        Agent::OpenCode => "OpenCode",
        Agent::GeminiCli => "Gemini CLI",
        Agent::Antigravity => "Antigravity",
    }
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

/// The agent's app icon (Claude, ChatGPT / Codex, OpenCode, Gemini) cut to `shape`.
pub fn agent_icon(look: &Look, agent: Agent, size: f32, shape: Shape) -> AnyElement {
    let brand = match agent {
        Agent::ClaudeCode => Brand::Claude,
        Agent::Codex => Brand::OpenAi,
        Agent::OpenCode => Brand::OpenCode,
        Agent::GeminiCli => Brand::Gemini,
        Agent::Antigravity => Brand::Antigravity,
    };
    brand::icon(brand, look.px(size), shape, &look.theme)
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

/// The agents' app icons in overlapping circles, the first on top.
pub fn agents(look: &Look, agents: &[Agent], circle: f32, offset: f32, ring: Hsla) -> Div {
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

/// A bar of stacked families, `total / max` of `height` tall, in a column of that height.
pub fn stack(look: &Look, cost: &ByFamily, max: f64, height: f32, width: f32) -> Div {
    let mut bar = div().flex().flex_col().justify_end().items_center().h(look.px(height));
    // The first family sits at the bottom.
    for family in Family::ALL.into_iter().rev() {
        let value = cost[family.index()];
        if value > 0.0 && max > 0.0 {
            let part = ((value / max) as f32 * height).max(1.0);
            bar = bar.child(div().flex_none().w(look.px(width)).h(look.px(part)).bg(look.family(family)));
        }
    }
    bar
}

/// A thin horizontal bar split in proportion; empty parts take no room.
pub fn split(look: &Look, parts: &[(u64, Hsla)], height: f32) -> Div {
    let total: u64 = parts.iter().map(|p| p.0).sum();
    let mut bar = div().w_full().flex().gap(look.px(1.0)).h(look.px(height));
    if total == 0 {
        return bar.bg(look.ink(0.08));
    }
    for &(value, color) in parts.iter().filter(|p| p.0 > 0) {
        let mut part = div().h_full().min_w(look.px(1.0)).bg(color);
        part.style().flex_grow = Some(value as f32 / total as f32);
        part.style().flex_basis = Some(relative(0.0).into());
        bar = bar.child(part);
    }
    bar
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

/// Legend of the families: square, name and value, two to a row.
pub fn model_grid(look: &Look, models: &[ModelUse], value: impl Fn(&ModelUse) -> String, size: f32, cx: &App) -> Div {
    model_grid_colored(look, models, value, size, cx, |model| look.family(model.family))
}

pub fn model_grid_colored(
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
                        if model.name.is_empty() { family_name(model.family, cx) } else { model.name.clone().into() },
                        size,
                        look.secondary(),
                    )
                    .flex_1()
                    .min_w_0(),
                )
                .child(look.text(value(model), size, look.primary()).font_weight(look.semibold())),
        );
    }
    grid.when(models.is_empty(), |g| g.child(look.text(t(cx, "widgets.agentUsage.empty"), size, look.tertiary())))
}

pub(super) fn text_on(look: &Look) -> Hsla {
    hsla(look.theme.tokens().colors.card_solid)
}

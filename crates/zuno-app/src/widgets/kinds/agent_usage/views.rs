//! The three views share the same controls and accounting on every card size.
use zuno_core::{
    agent_usage::{
        Agent,
        report::{Report, Snapshot},
        store::unix_now,
    },
    tokens::Shadow,
    widgets::agent_usage::Section,
};
use zuno_shell::gpui::{
    App, Div, ElementId, InteractiveElement as _, MouseButton, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, div, prelude::FluentBuilder as _, relative,
};
use zuno_ui::{
    actions::{Activate, CONTEXT},
    components::Button,
    i18n::{t, t_with},
    style::{Feedback as _, focus_handle, focus_ring, focus_visible},
};

use super::{
    feed::{self, QuotaStatus},
    format::{cost, duration, money, percent, tokens},
    ui::{self, Look},
};
use crate::{picture::Shape, state::Store};

#[derive(Clone, Copy, PartialEq)]
pub enum View {
    Usage,
    Limits,
    Costs,
}

impl View {
    pub fn includes(self, section: Section) -> bool {
        match section {
            Section::KeyNumbers | Section::TokenMix | Section::Activity => self == View::Usage,
            Section::DailyCost | Section::ByModel | Section::TopProjects => self == View::Costs,
        }
    }

    pub fn scroll_id(self) -> &'static str {
        match self {
            Self::Usage => "usage-tokens-scroll",
            Self::Limits => "usage-limits-scroll",
            Self::Costs => "usage-costs-scroll",
        }
    }
}

pub fn tabs(look: &Look, window: &mut Window, cx: &mut App) -> (View, Div) {
    let choice = window.use_keyed_state(ElementId::from("usage-view"), cx, |_, _| View::Usage);
    let current = *choice.read(cx);
    let options =
        [(View::Usage, "usage.views.usage"), (View::Limits, "usage.views.limits"), (View::Costs, "usage.views.costs")];
    let tabs = options.into_iter().enumerate().map(|(i, (view, key))| {
        let id = ElementId::from(("usage-tab", i));
        let focus = focus_handle(&id, window, cx);
        let ring = focus_visible(&focus, window);
        let choice = choice.clone();
        let select = move |cx: &mut App| {
            choice.update(cx, |v, cx| {
                *v = view;
                cx.notify();
            });
        };
        let activate = select.clone();
        let selected = view == current;
        let label = t(cx, key);
        let lift = Shadow::new(0.0, 1.0, 2.0, look.theme.tokens().colors.shadow);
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
            .h(look.px(20.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(look.px(4.0))
            .map(|el| {
                if selected {
                    el.bg(ui::text_on(look)).shadow(vec![look.theme.shadow(&lift)])
                } else {
                    el.pressable(&look.theme)
                }
            })
            .child(
                look.text(label, 12.0, if selected { look.primary() } else { look.secondary() })
                    .truncate()
                    .font_weight(look.semibold()),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, _, cx| select(cx))
            .on_action(move |_: &Activate, _, cx| activate(cx))
            .when(ring, |el| el.child(focus_ring(&look.theme, look.px(4.0), 1.0)))
    });
    (
        current,
        div()
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .h(look.px(24.0))
            .p(look.px(2.0))
            .gap(look.px(2.0))
            .rounded(look.px(6.0))
            .bg(look.ink(0.05))
            .children(tabs),
    )
}

fn row(look: &Look, label: SharedString, value: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(look.px(4.0))
        .child(look.text(label, 12.0, look.secondary()).min_w_0().flex_1().truncate())
        .child(look.text(value, 13.0, look.primary()).font_weight(look.semibold()).flex_none())
}

fn bar(look: &Look, share: f64) -> Div {
    div()
        .w_full()
        .h(look.px(5.0))
        .rounded_full()
        .bg(look.ink(0.12))
        .child(div().h_full().rounded_full().w(relative(share.clamp(0.0, 1.0) as f32)).bg(look.accent()))
}

fn provider(look: &Look, agent: Agent, value: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(look.px(5.0))
        .child(ui::agent_icon(look, agent, 14.0, Shape::Circle))
        .child(look.text(ui::agent_name(agent), 12.0, look.primary()).flex_1().min_w_0().truncate())
        .child(look.text(value, 13.0, look.primary()).flex_none().font_weight(look.semibold()))
}

fn stack(look: &Look) -> Div {
    div().w_full().min_w_0().flex().flex_col().gap(look.px(6.0))
}

pub fn breakdown(look: &Look, report: &Report, costs: bool, compact: bool, cx: &App) -> Div {
    let totals = &report.totals;
    let mix = &report.mix;
    let mut content = stack(look);
    if totals.tokens == 0 && report.previous.tokens == 0 {
        return content.child(look.text(t(cx, "widgets.agentUsage.empty"), 12.0, look.secondary()));
    }
    let total = if costs {
        cost(totals)
    } else {
        t_with(cx, "widgets.agentUsage.tokens", &[("value", &tokens(totals.tokens))]).to_string()
    };
    content = content.child(
        div()
            .flex()
            .items_center()
            .gap(look.px(6.0))
            .child(look.text(total, 19.0, look.primary()).font_weight(look.bold()).min_w_0().truncate())
            .when(compact, |el| {
                el.child(look.text(t(cx, "widgets.agentUsage.range.week"), 12.0, look.secondary()).flex_none())
            }),
    );
    if costs {
        if totals.unpriced_tokens > 0 {
            let key = if totals.cost > 0.0 { "usage.views.partial" } else { "usage.views.unpriced" };
            content = content.child(look.text(t(cx, key), 12.0, look.secondary()).font_weight(look.semibold()));
        }
        for (key, amount) in
            [("usage.views.reported", totals.reported_cost), ("usage.views.estimated", totals.estimated_cost)]
        {
            content = content.child(row(look, t(cx, key), priced(amount)));
        }
        content = content.child(row(look, t(cx, "usage.views.noPrice"), tokens(totals.unpriced_tokens)));
    } else {
        for (key, count) in [
            ("widgets.agentUsage.mix.input", mix.input),
            ("widgets.agentUsage.mix.output", mix.output),
            ("usage.views.reasoning", mix.reasoning),
            ("widgets.agentUsage.mix.cacheRead", mix.cache_read),
            ("widgets.agentUsage.mix.cacheWrite", mix.cache_write + mix.cache_write_long),
        ] {
            content = content.child(row(look, t(cx, key), tokens(count)));
        }
    }
    content = content
        .child(div().h(look.px(1.0)).bg(look.ink(0.12)))
        .child(look.text(t(cx, "usage.views.providers"), 12.0, look.secondary()).font_weight(look.semibold()));
    for p in &report.providers {
        let (now, previous, share) = if costs {
            (cost(&p.totals), cost(&p.previous), p.totals.cost / totals.cost.max(f64::MIN_POSITIVE))
        } else {
            (tokens(p.totals.tokens), tokens(p.previous.tokens), p.totals.tokens as f64 / totals.tokens.max(1) as f64)
        };
        let mut detail = stack(look).child(provider(look, p.agent, now)).child(bar(look, share)).child(row(
            look,
            t(cx, "usage.views.previous"),
            previous,
        ));
        if costs && p.totals.unpriced_tokens > 0 {
            detail = detail.child(row(look, t(cx, "usage.views.noPrice"), tokens(p.totals.unpriced_tokens)));
        }
        content = content.child(detail);
    }
    content
}

pub fn priced(value: f64) -> String {
    if value > 0.0 { money(value) } else { "—".into() }
}

pub fn limits(look: &Look, data: Option<&Snapshot>, compact: bool, cx: &App) -> Div {
    let mut content = stack(look).when(compact, |el| el.gap(look.px(3.0)));
    let settings = Store::of(cx).config.agent_usage();
    let now = unix_now();
    let mut any = false;
    for sample in data.into_iter().flat_map(|snapshot| &snapshot.limits) {
        if sample.resets_at <= now || !settings.is_some_and(|s| sample.agent.is_on(s)) {
            continue;
        }
        any = true;
        let window = duration(i64::from(sample.window_minutes) * 60);
        let reset = duration(sample.resets_at - now);
        let age = duration(now - sample.observed_at);
        let label = t_with(cx, "usage.views.used", &[("percent", &percent(sample.used_percent))]);
        content = content
            .child(provider(look, sample.agent, label.to_string()))
            .child(bar(look, sample.used_percent / 100.0))
            .child(row(look, t_with(cx, "usage.views.reset", &[("window", &window)]), reset))
            .child(row(look, t(cx, "usage.views.age"), age))
            .child(div().h(look.px(1.0)).bg(look.ink(0.12)));
    }
    if !any {
        let key = if data.is_none() { "widgets.agentUsage.loading" } else { "usage.views.noLimits" };
        content = content.child(look.text(t(cx, key), 12.0, look.secondary()));
    }
    content
}

pub fn refresh_button(cx: &App) -> Option<Div> {
    Store::of(cx).config.agent_usage().is_some_and(|s| s.codex).then(|| {
        let status = feed::quota_status(cx);
        let key = match status {
            QuotaStatus::Loading => "usage.views.loading",
            QuotaStatus::Updated => "usage.views.updated",
            QuotaStatus::Unavailable => "usage.views.unavailable",
            QuotaStatus::Idle => "usage.views.refresh",
        };
        div().flex_none().w_full().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(
            Button::secondary("usage-codex-refresh", t(cx, key))
                .wide()
                .caption()
                .disabled(status != QuotaStatus::Idle)
                .on_click(|_, cx| feed::refresh_codex(cx)),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_custom_section_remains_available_in_one_view() {
        for section in Section::ALL {
            assert_ne!(View::Usage.includes(section), View::Costs.includes(section));
            assert!(!View::Limits.includes(section));
        }
    }

    #[test]
    fn unknown_model_cost_does_not_look_free() {
        assert_eq!(priced(0.0), "—");
        assert_eq!(priced(0.001), "<$0.01");
    }
}

//! Limits as gauges: how much of each window is used, amber near the end and red at it, with the
//! time gone in a thin inner ring and the countdown to the reset.
use zuno_core::agent_usage::{
    Agent,
    alerts::{HIGH, WARN},
    limits::Limit,
    report::{Report, Snapshot},
    store::unix_now,
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    actions::{Activate, CONTEXT},
    components::Tooltip,
    i18n::{t, t_with},
    motion::Transition,
    style::{Feedback as _, Numeric as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    card::key_figures,
    feed::{self, QuotaStatus},
    format::{duration, percent},
    ui::{self, Look},
};
use crate::{
    picture::Shape,
    state::Store,
    widgets::kinds::{gauge::jump_from, subscriptions},
};

/// The agents that report limits and are on.
pub fn quota_agents(cx: &App) -> Vec<Agent> {
    let settings = Store::of(cx).config.agent_usage();
    [Agent::ClaudeCode, Agent::Codex].into_iter().filter(|agent| settings.is_some_and(|s| agent.is_on(s))).collect()
}

/// The open windows of `agent`, the shortest first; at most the two most used.
pub fn windows(limits: &[Limit], agent: Agent, now: i64) -> Vec<Limit> {
    let mut active: Vec<_> = limits.iter().copied().filter(|v| v.agent == agent && v.resets_at > now).collect();
    active.sort_by(|a, b| b.used_percent.total_cmp(&a.used_percent));
    active.truncate(2);
    active.sort_by_key(|v| v.window_minutes);
    active
}

/// Green, amber from 75 % and red from 90 %. Not the accent: it can be any colour, red included.
pub fn tint(look: &Look, used: f64) -> Hsla {
    let c = &look.theme.tokens().colors;
    match used {
        _ if used >= HIGH => hsla(c.danger),
        _ if used >= WARN => hsla(c.warning),
        _ => hsla(c.success),
    }
}

pub fn window_label(limit: &Limit) -> String {
    duration(i64::from(limit.window_minutes) * 60)
}

/// Part of the window already gone.
fn gone(limit: &Limit, now: i64) -> f32 {
    let length = f64::from(limit.window_minutes) * 60.0;
    (1.0 - (limit.resets_at - now) as f64 / length).clamp(0.0, 1.0) as f32
}

/// `limit` as a ring of `size`, filling from empty when it appears.
pub fn ring(look: &Look, place: &str, limit: &Limit, size: f32, stroke: f32, window: &mut Window, cx: &mut App) -> Div {
    let id = SharedString::from(format!("{place}-{}-{}", ui::agent_name(limit.agent), limit.window_minutes));
    let used = jump_from(id, 0.0, limit.used_percent as f32 / 100.0, 0.02, Transition::data(cx), window, cx);
    div().flex_none().relative().size(look.px(size)).child(subscriptions::ring(
        &look.theme,
        size * look.scale(),
        stroke * look.scale(),
        used,
        tint(look, limit.used_percent),
        look.ink(0.1),
    ))
}

fn centered(child: Div) -> Div {
    div().absolute().inset_0().flex().items_center().justify_center().child(child)
}

/// The big gauge: percentage and window in the middle, the countdown under it.
fn gauge(look: &Look, limit: &Limit, now: i64, window: &mut Window, cx: &mut App) -> Div {
    const SIZE: f32 = 104.0;
    const INNER: f32 = 80.0;
    let inner =
        div().absolute().left(look.px((SIZE - INNER) / 2.0)).top(look.px((SIZE - INNER) / 2.0)).size(look.px(INNER));
    let time = subscriptions::ring(
        &look.theme,
        INNER * look.scale(),
        2.0 * look.scale(),
        gone(limit, now),
        look.ink(0.35),
        look.ink(0.08),
    );
    let middle = div()
        .flex()
        .flex_col()
        .items_center()
        .child(look.text(percent(limit.used_percent), 20.0, look.primary()).numeric().font_weight(look.bold()))
        .child(look.text(window_label(limit), 11.0, look.tertiary()).font_weight(look.semibold()));
    let reset = t_with(cx, "usage.limits.resets", &[("time", &duration(limit.resets_at - now))]);
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .gap(look.px(8.0))
        .child(ring(look, "usage-gauge", limit, SIZE, 9.0, window, cx).child(inner.child(time)).child(centered(middle)))
        .child(look.text(reset, 11.0, look.secondary()).numeric())
}

/// Medium and Large: a card per agent.
pub fn cards(look: &Look, data: Option<&Snapshot>, window: &mut Window, cx: &mut App) -> Div {
    let now = unix_now();
    let limits = data.map_or(&[][..], |d| d.limits.as_slice());
    let mut out = div().w_full().flex().flex_col().gap(look.px(12.0));
    for agent in quota_agents(cx) {
        let active = windows(limits, agent, now);
        let seen = active.iter().map(|l| l.observed_at).max();
        let mut card = div()
            .w_full()
            .flex_none()
            .p(look.px(14.0))
            .rounded(look.px(look.theme.corners(12.0)))
            .bg(look.ink(0.03))
            .flex()
            .flex_col()
            .gap(look.px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(look.px(8.0))
                    .child(ui::agent_icon(look, agent, 22.0, Shape::Circle))
                    .child(look.text(ui::agent_name(agent), 13.0, look.primary()).flex_1().font_weight(look.semibold()))
                    .children(seen.map(|at| {
                        let ago = t_with(cx, "usage.limits.seen", &[("time", &duration(now - at))]);
                        look.text(ago, 10.0, look.tertiary()).numeric()
                    })),
            );
        if active.is_empty() {
            card = card.child(empty_gauge(look, None, data.is_none(), 72.0, cx));
        } else {
            let gauges: Vec<_> = active.iter().map(|limit| gauge(look, limit, now, window, cx)).collect();
            card = card.child(div().flex().children(gauges));
        }
        out = out.child(card);
    }
    out
}

/// An empty ring that says nothing was reported yet, around the mark of `agent`.
fn empty_gauge(look: &Look, agent: Option<Agent>, loading: bool, size: f32, cx: &App) -> Div {
    let key = if loading { "widgets.agentUsage.loading" } else { "usage.dock.noQuota" };
    let middle = match agent {
        Some(agent) => div().opacity(0.5).child(ui::agent_icon(look, agent, size * 0.36, Shape::Circle)),
        None => look.text("—", 14.0, look.tertiary()),
    };
    let track =
        subscriptions::ring(&look.theme, size * look.scale(), 6.0 * look.scale(), 0.0, look.accent(), look.ink(0.1));
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(look.px(6.0))
        .child(div().relative().size(look.px(size)).child(track).child(centered(middle)))
        .child(look.text(t(cx, key), 10.0, look.tertiary()).max_w_full().truncate())
}

/// In little room: a column per agent, its windows as rings around its mark and a line for each.
pub fn columns(look: &Look, place: &str, data: Option<&Snapshot>, size: f32, window: &mut Window, cx: &mut App) -> Div {
    let now = unix_now();
    let limits = data.map_or(&[][..], |d| d.limits.as_slice());
    let agents = quota_agents(cx);
    if agents.is_empty() {
        let text = look.text(t(cx, "usage.dock.disabled"), 11.0, look.secondary()).whitespace_normal();
        return div().w_full().flex().justify_center().child(text);
    }
    let mut out = div().w_full().flex().gap(look.px(8.0));
    for agent in agents {
        let active = windows(limits, agent, now);
        let mut marks = div().relative().flex_none().size(look.px(size));
        // The longest window is the outer ring.
        for (i, limit) in active.iter().rev().enumerate() {
            let inset = 8.0 * i as f32;
            let ring = ring(look, place, limit, size - 2.0 * inset, 6.0, window, cx);
            marks = marks.child(ring.absolute().left(look.px(inset)).top(look.px(inset)));
        }
        if active.is_empty() {
            out = out.child(div().flex_1().min_w_0().child(empty_gauge(look, Some(agent), data.is_none(), size, cx)));
            continue;
        }
        let mark = ui::agent_icon(look, agent, size * 0.36, Shape::Circle);
        let lines = active.iter().map(|limit| {
            let bold = |text: Div| text.numeric().font_weight(FontWeight::BOLD);
            div()
                .id(SharedString::from(format!("{place}-line-{}-{}", ui::agent_name(agent), limit.window_minutes)))
                .h(look.px(15.0))
                .flex()
                .items_center()
                .gap(look.px(5.0))
                .child(look.text(window_label(limit), 10.0, look.tertiary()).w(look.px(16.0)))
                .child(
                    bold(look.text(percent(limit.used_percent), 11.0, tint(look, limit.used_percent))).w(look.px(32.0)),
                )
                .child(look.text(duration(limit.resets_at - now), 10.0, look.secondary()).numeric())
                .tooltip(Tooltip::text(t_with(
                    cx,
                    "usage.limits.resets",
                    &[("time", &duration(limit.resets_at - now))],
                )))
        });
        out = out.child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_center()
                .gap(look.px(7.0))
                .child(marks.child(centered(div().child(mark))))
                .child(div().flex().flex_col().children(lines)),
        );
    }
    out.when(data.is_none(), |el| el.opacity(0.6))
}

/// In one row: a ring per agent around its mark, with a line for each of its windows. Pressing
/// Codex's asks its app for the limits now. Without agents that report any, the sessions and the
/// cache stand in.
pub fn strip(look: &Look, data: &Snapshot, report: &Report, window: &mut Window, cx: &mut App) -> Div {
    const SIZE: f32 = 50.0;
    let now = unix_now();
    let row = div().flex_none().w_full().h(look.px(SIZE)).flex().items_center().gap(look.px(6.0));
    let agents: Vec<_> = quota_agents(cx)
        .into_iter()
        .map(|agent| (agent, windows(&data.limits, agent, now)))
        .filter(|(agent, active)| *agent == Agent::Codex || !active.is_empty())
        .collect();
    if agents.iter().all(|(_, active)| active.is_empty()) {
        return row.justify_center().child(key_figures(look, report, window, cx));
    }
    let alone = agents.len() == 1;
    row.children(
        agents
            .into_iter()
            .map(|(agent, active)| agent_gauge(look, agent, &active, SIZE, alone, now, window, cx))
            .collect::<Vec<_>>(),
    )
}

/// An agent of [`strip`]; `alone` it has room for when each window starts again.
#[allow(clippy::too_many_arguments)]
fn agent_gauge(
    look: &Look,
    agent: Agent,
    active: &[Limit],
    size: f32,
    alone: bool,
    now: i64,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    const STROKE: f32 = 5.0;
    let status = feed::quota_status(cx);
    let asks = agent == Agent::Codex;
    let mut marks = div().relative().flex_none().size(look.px(size));
    // The longest window is the outer ring.
    for (i, limit) in active.iter().rev().enumerate() {
        let inset = 7.0 * i as f32;
        let ring = ring(look, "usage-strip", limit, size - 2.0 * inset, STROKE, window, cx);
        marks = marks.child(ring.absolute().left(look.px(inset)).top(look.px(inset)));
    }
    if active.is_empty() {
        let track = subscriptions::ring(&look.theme, size, STROKE, 0.0, look.accent(), look.ink(0.1));
        marks = marks.child(track);
    }
    let mark = div().child(ui::agent_icon(look, agent, 18.0, Shape::Circle));
    let mut lines = div().flex_1().min_w_0().flex().flex_col().gap(look.px(2.0));
    let mut tip = Vec::new();
    for limit in active {
        let left = duration(limit.resets_at - now);
        let used = percent(limit.used_percent);
        let tint = tint(look, limit.used_percent);
        tip.push(format!(
            "{} · {used} · {}",
            window_label(limit),
            t_with(cx, "usage.limits.resets", &[("time", &left)])
        ));
        lines = lines.child(
            div()
                .flex()
                .items_center()
                .gap(look.px(4.0))
                .child(look.text(window_label(limit), 10.0, look.tertiary()).w(look.px(15.0)))
                .child(look.text(used, 12.0, tint).numeric().font_weight(FontWeight::BOLD))
                .when(alone, |el| {
                    el.child(div().flex_1())
                        .child(ui::icon(look, "calendar", 11.0, look.tertiary()))
                        .child(look.text(left, 10.0, look.secondary()).numeric())
                }),
        );
    }
    let ask = match status {
        QuotaStatus::Loading => "usage.views.loading",
        QuotaStatus::Updated => "usage.views.updated",
        QuotaStatus::Unavailable => "usage.views.unavailable",
        QuotaStatus::Idle => "usage.views.refresh",
    };
    if active.is_empty() {
        lines = lines.child(look.text(t(cx, ask), 10.0, look.secondary()).whitespace_normal().line_clamp(2));
    }
    if asks {
        tip.push(t(cx, ask).to_string());
    }
    let id = SharedString::from(format!("usage-strip-{}", ui::agent_name(agent)));
    let el = div()
        .id(id)
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(look.px(7.0))
        .child(marks.child(centered(mark)))
        .child(lines)
        .tooltip(Tooltip::text(format!("{}\n{}", ui::agent_name(agent), tip.join("\n"))));
    if !asks {
        return el.into_any_element();
    }
    let name = t(cx, "usage.views.refresh");
    let id = ElementId::from(SharedString::from("usage-strip-refresh"));
    let focus = focus_handle(&id, window, cx);
    let radius = look.px(look.theme.corners(8.0));
    let focused = focus_visible(&focus, window);
    let act = move |cx: &mut App| {
        if status == QuotaStatus::Idle {
            feed::refresh_codex(cx);
        }
    };
    el.relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .role(Role::Button)
        .aria_label(name)
        .rounded(radius)
        .pressable(&look.theme)
        .on_click(move |_, _, cx| act(cx))
        .on_action(move |_: &Activate, _, cx| act(cx))
        .when(focused, |el| el.child(focus_ring(&look.theme, radius, 1.0)))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_most_used_open_windows_show_shortest_first() {
        let sample =
            Limit { agent: Agent::Codex, used_percent: 23.0, window_minutes: 300, observed_at: 5, resets_at: 50 };
        let samples = [
            sample,
            Limit { used_percent: 81.0, window_minutes: 10080, ..sample },
            Limit { used_percent: 2.0, window_minutes: 43200, ..sample },
            Limit { resets_at: 10, used_percent: 100.0, window_minutes: 60, ..sample },
            Limit { agent: Agent::ClaudeCode, used_percent: 93.0, ..sample },
        ];
        assert_eq!(windows(&samples, Agent::Codex, 10), [sample, samples[1]]);
        assert_eq!(windows(&samples, Agent::ClaudeCode, 10), [samples[4]]);
        assert!(windows(&samples, Agent::Codex, 50).is_empty());
    }

    #[test]
    fn the_inner_ring_is_the_time_gone() {
        let limit =
            Limit { agent: Agent::Codex, used_percent: 1.0, window_minutes: 60, observed_at: 1, resets_at: 3600 };
        assert_eq!((gone(&limit, 0), gone(&limit, 1800), gone(&limit, 9000)), (0.0, 0.5, 1.0));
    }
}

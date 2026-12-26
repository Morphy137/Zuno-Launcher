//! The three views, their tabs and the pieces every size shares.
use zuno_core::{
    agent_usage::{
        Agent,
        report::{ProviderUse, Report, Totals},
        views::{View, Views},
    },
    widgets::agent_usage::Section,
};
use zuno_shell::gpui::{
    App, AppContext as _, BorrowAppContext as _, Div, Global, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, relative,
};
use zuno_ui::{
    components::{Button, Tooltip},
    i18n::{t, t_with},
    style::Numeric as _,
    theme::hsla,
};

use super::{
    feed::{self, QuotaStatus},
    format::{self, delta, money, tokens},
    ui::{self, Look},
};
use crate::{picture::Shape, state::Store};

pub fn includes(view: View, section: Section) -> bool {
    match section {
        Section::KeyNumbers | Section::TokenMix | Section::Activity => view == View::Usage,
        Section::DailyCost | Section::ByModel | Section::TopProjects => view == View::Costs,
    }
}

pub fn scroll_id(view: View) -> &'static str {
    match view {
        View::Usage => "usage-tokens-scroll",
        View::Limits => "usage-limits-scroll",
        View::Costs => "usage-costs-scroll",
    }
}

/// The tab last chosen, read once from the local state of this PC.
struct Chosen(Views);
impl Global for Chosen {}

fn current(cx: &mut App) -> View {
    if !cx.has_global::<Chosen>() {
        cx.set_global(Chosen(Views::load()));
    }
    cx.global::<Chosen>().0.desktop
}

fn choose(view: View, cx: &mut App) {
    let views = cx.update_global::<Chosen, _>(|chosen, _| {
        chosen.0.desktop = view;
        chosen.0
    });
    cx.background_spawn(async move { views.save() }).detach();
    crate::widgets::live::changed(zuno_core::widgets::WidgetKind::AgentUsage, cx);
}

/// The tabs of the desktop card (the panel's shows its views at once).
pub fn tabs(look: &Look, window: &mut Window, cx: &mut App) -> (View, Div) {
    const TABS: [(View, &str); 3] =
        [(View::Usage, "usage.views.usage"), (View::Limits, "usage.views.limits"), (View::Costs, "usage.views.costs")];
    let current = current(cx);
    let labels = TABS.map(|(_, key)| t(cx, key));
    let at = TABS.iter().position(|(view, _)| *view == current).unwrap_or(0);
    let tabs = ui::segments(look, "usage-tab-desktop", &labels, at, move |i, cx| choose(TABS[i].0, cx), window, cx);
    (current, tabs.w_full())
}

/// The change against the previous period; `None` when one of them has unknown prices.
pub fn change(now: &Totals, previous: &Totals, costs: bool) -> Option<i64> {
    if !costs {
        return delta(now.tokens as f64, previous.tokens as f64);
    }
    (now.unpriced_tokens == 0 && previous.unpriced_tokens == 0).then(|| delta(now.cost, previous.cost)).flatten()
}

/// The view's figure: tokens or cost of the period, and its change against the one before.
pub fn hero(look: &Look, report: &Report, costs: bool, size: f32, window: &mut Window, cx: &mut App) -> Div {
    let totals = &report.totals;
    let trend = change(totals, &report.previous, costs);
    let (text, tip) = if costs {
        let cost = ui::figure("usage-hero-cost", totals.cost, window, cx);
        let shown = Totals { cost, ..totals.clone() };
        let both = totals.reported_cost > 0.0 && totals.estimated_cost > 0.0;
        let parts = [("usage.views.reported", totals.reported_cost), ("usage.views.estimated", totals.estimated_cost)]
            .map(|(key, value)| format!("{} {}", t(cx, key), money(value)));
        (format::cost(&shown), both.then(|| parts.join(" · ")))
    } else {
        (tokens(ui::figure("usage-hero-tokens", totals.tokens as f64, window, cx) as u64), None)
    };
    let unit = (!costs).then(|| {
        // On the figure's baseline.
        look.text(t(cx, "widgets.agentUsage.stat.tokens"), 11.0, look.tertiary()).pb(look.px(size * 0.17))
    });
    let partial = (costs && totals.unpriced_tokens > 0).then(|| {
        let tint = hsla(look.theme.tokens().colors.warning);
        let tip = format!("{} · {}", t(cx, "usage.views.noPrice"), tokens(totals.unpriced_tokens));
        chip(look, None, t(cx, "usage.views.partial"), tint).id("usage-partial").tooltip(Tooltip::text(tip))
    });
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(look.px(7.0))
        .child(
            div()
                .id("usage-hero")
                .flex()
                .items_end()
                .gap(look.px(5.0))
                .child(look.text(text, size, look.primary()).numeric().font_weight(look.bold()))
                .children(unit)
                .when_some(tip, |el, tip| el.tooltip(Tooltip::text(tip))),
        )
        .children(trend.map(|d| ui::trend(look, d, None)))
        .children(partial)
}

/// A small tinted pill: glyph and value.
pub fn chip(look: &Look, icon: Option<&str>, text: SharedString, tint: Hsla) -> Div {
    div()
        .flex_none()
        .h(look.px(20.0))
        .px(look.px(7.0))
        .flex()
        .items_center()
        .gap(look.px(4.0))
        .rounded_full()
        .bg(tint.opacity(0.14))
        .children(icon.map(|icon| ui::icon(look, icon, 11.0, tint)))
        .child(look.text(text, 10.0, tint).numeric().font_weight(look.semibold()))
}

/// Glyph and figure, its name in the tooltip.
pub fn mini(look: &Look, id: &'static str, icon: &str, value: String, label: SharedString) -> impl IntoElement {
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .gap(look.px(4.0))
        .child(ui::icon(look, icon, 12.0, look.tertiary()))
        .child(look.text(value.clone(), 11.0, look.secondary()).numeric().font_weight(look.semibold()))
        .tooltip(Tooltip::text(format!("{label}: {value}")))
}

/// The providers side by side: mark, share of the most used one, figure and change.
/// Providers the small cards show one under another; more of them take two columns.
const PROVIDER_LINES: usize = 3;
/// The most providers a card lists, the most used ones.
const PROVIDER_MOST: usize = 6;
const PROVIDER_H: f32 = 20.0;
const PROVIDER_GAP: f32 = 6.0;

fn used(report: &Report) -> impl Iterator<Item = &ProviderUse> {
    report.providers.iter().filter(|p| p.totals.tokens > 0)
}

/// Height of [`providers`], unscaled px, in a small card (`tight`).
pub fn providers_height(count: usize) -> f32 {
    let count = count.min(PROVIDER_MOST);
    let lines = if count > PROVIDER_LINES { count.div_ceil(2) } else { count };
    lines as f32 * (PROVIDER_H + PROVIDER_GAP) - if lines > 0 { PROVIDER_GAP } else { 0.0 }
}

pub fn providers_count(report: &Report) -> usize {
    used(report).count().min(PROVIDER_MOST)
}

pub fn providers(look: &Look, report: &Report, costs: bool, tight: bool, window: &mut Window, cx: &mut App) -> Div {
    let value = |totals: &Totals| if costs { totals.cost } else { totals.tokens as f64 };
    let mut shown: Vec<_> = used(report).collect();
    shown.sort_by(|a, b| value(&b.totals).total_cmp(&value(&a.totals)));
    shown.truncate(PROVIDER_MOST);
    let max = shown.first().map_or(0.0, |p| value(&p.totals));
    let columns = tight && shown.len() > PROVIDER_LINES;
    // One width for every row, so the bars compare.
    let long = shown.iter().any(|p| format::cost_short(&p.totals).chars().count() > 7);
    let mut rows = div().w_full().flex_none().flex().gap_y(look.px(PROVIDER_GAP));
    rows = if columns { rows.flex_wrap().justify_between() } else { rows.flex_col() };
    for p in shown {
        let name = ui::agent_name(p.agent);
        let part = if max > 0.0 { (value(&p.totals) / max) as f32 } else { 0.0 };
        let color = ui::agent_color(p.agent);
        let bar = |height, window: &mut Window, cx: &mut App| {
            ui::meter(look, format!("usage-provider-{name}-{costs}"), part, height, color, window, cx)
        };
        let text = if costs { format::cost_short(&p.totals) } else { tokens(p.totals.tokens) };
        let figure = if costs && long { 62.0 } else { 48.0 };
        let text = look.text(text, 12.0, look.primary()).numeric().font_weight(look.semibold());
        let trend = change(&p.totals, &p.previous, costs).map(|d| ui::trend(look, d, None));
        let row = div()
            .id(SharedString::from(format!("usage-provider-{name}")))
            .h(look.px(PROVIDER_H))
            .flex()
            .items_center()
            .gap(look.px(8.0))
            .tooltip(Tooltip::text(name))
            .child(ui::agent_icon(look, p.agent, 18.0, Shape::Circle));
        rows = rows.child(if columns {
            let figures = div().flex().items_center().justify_between().child(text).children(trend);
            let stack = div().flex_1().min_w_0().flex().flex_col().gap(look.px(1.0)).child(figures);
            row.w(relative(0.47)).child(stack.child(bar(3.0, window, cx).w_full()))
        } else {
            row.child(bar(8.0, window, cx).flex_1())
                .child(div().flex_none().w(look.px(figure)).flex().justify_end().child(text))
                .child(div().flex_none().w(look.px(42.0)).children(trend))
        });
    }
    rows
}

pub fn priced(value: f64) -> String {
    if value > 0.0 { money(value) } else { "—".into() }
}

/// A bar of a chart split by agent, in the colours of [`providers`].
pub fn by_agent(values: &[f64; Agent::ALL.len()]) -> Vec<(f64, Hsla)> {
    Agent::ALL.into_iter().map(|agent| (values[agent as usize], ui::agent_color(agent))).collect()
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

/// "$12 saved" by reading from the cache.
pub fn saved(look: &Look, report: &Report, cx: &App) -> Option<Div> {
    (report.saved >= 0.005).then(|| {
        chip(
            look,
            Some("leaf"),
            t_with(cx, "widgets.agentUsage.saved", &[("value", &money(report.saved))]),
            look.down(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_custom_section_remains_available_in_one_view() {
        for section in Section::ALL {
            assert_ne!(includes(View::Usage, section), includes(View::Costs, section));
            assert!(!includes(View::Limits, section));
        }
    }

    #[test]
    fn unknown_model_cost_does_not_look_free() {
        assert_eq!(priced(0.0), "—");
        assert_eq!(priced(0.001), "<$0.01");
    }

    #[test]
    fn a_cost_with_missing_prices_has_no_trend() {
        let now = Totals { cost: 2.0, tokens: 20, ..Totals::default() };
        let before = Totals { cost: 1.0, tokens: 10, ..Totals::default() };
        assert_eq!((change(&now, &before, true), change(&now, &before, false)), (Some(100), Some(100)));
        let partial = Totals { unpriced_tokens: 1, ..before };
        assert_eq!((change(&now, &partial, true), change(&now, &partial, false)), (None, Some(100)));
    }

    #[test]
    fn small_cards_fit_every_provider() {
        assert_eq!([0, 1, 2, 3].map(providers_height), [0.0, 20.0, 46.0, 72.0]);
        for count in 4..=Agent::ALL.len() {
            assert!(providers_height(count) <= providers_height(PROVIDER_LINES));
        }
    }
}

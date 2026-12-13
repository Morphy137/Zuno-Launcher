//! The panel card (a ring per session), the folded panel's 48 × 48 icon and its hint.

use zuno_core::agents::sessions::Session;
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    actions::{CONTEXT, ShowContextMenu},
    i18n::{plural, t},
    style::{Feedback as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    feed,
    ui::{self, Look, OnMenu},
};
use crate::state::Store;

/// Rings in the panel card.
const PANEL_MAX: usize = 4;

/// The card of the panel: the most urgent sessions side by side.
pub fn panel_card(on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    let focus = focus_handle(&ElementId::from("agents-panel-card"), window, cx);
    let ring = focus_visible(&focus, window);
    let look = Look::new(cx);
    let theme = &look.theme;
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    let open_on_click = Store::of(cx).config.agents().is_some_and(|s| s.open_on_click);
    let group = Store::of(cx).config.agents().is_some_and(|s| s.group_by_project);
    let sessions: Vec<Session> = feed::sessions(cx)
        .map(|s| ui::listed(s, group).into_iter().take(PANEL_MAX).cloned().collect())
        .unwrap_or_default();
    let content: Div = if sessions.is_empty() {
        empty(&look, cx)
    } else {
        div().flex().gap(look.px(4.0)).children(sessions.into_iter().enumerate().map(|(i, session)| {
            let (label, agent, state) = (session.project.clone(), session.agent, session.state);
            div()
                .id(("agents-panel-session", i))
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_center()
                .gap(look.px(6.0))
                .my(look.px(-3.0))
                .py(look.px(3.0))
                .rounded(look.px(6.0))
                .when(open_on_click, |el| el.pressable(&look.theme).on_click(move |_, _, cx| feed::open(&session, cx)))
                .child(ui::ring(&look, agent, state, 40.0))
                .child(look.line(label, 10.0, look.secondary()))
        }))
    };
    let key = on_menu.clone();
    content
        .id("agents-panel-card")
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .when(ring, |el| el.child(focus_ring(theme, look.px(theme.corners(8.0)), 1.0)))
        .w_full()
        .min_w_0()
        .py(look.px(10.0))
        .px(look.px(8.0))
        .rounded(look.px(theme.corners(8.0)))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .text_color(hsla(c.text_primary))
        .on_mouse_down(MouseButton::Right, move |e, window, cx| on_menu(e.position, window, cx))
        .on_action(move |_: &ShowContextMenu, window, cx| key(window.mouse_position(), window, cx))
        .into_any_element()
}

fn empty(look: &Look, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap(look.px(10.0))
        .px(look.px(4.0))
        .child(ui::agents_stack(look, &[zuno_core::agents::Agent::Claude, zuno_core::agents::Agent::Codex], 24.0))
        .child(look.line(t(cx, "widgets.agents.empty"), 11.0, look.tertiary()))
}

/// The folded panel's live icon: the most urgent session's ring and the session count.
pub fn rail(cx: &App) -> AnyElement {
    let look = Look::new(cx);
    let Some(sessions) = feed::sessions(cx) else { return div().into_any_element() };
    let Some(first) = sessions.most_urgent() else {
        return div()
            .size(look.px(zuno_core::tokens::sizes::RAIL_TILE))
            .flex()
            .items_center()
            .justify_center()
            .child(ui::agents_stack(&look, &[zuno_core::agents::Agent::Claude], 30.0))
            .into_any_element();
    };
    let total = sessions.all().len();
    let edge = hsla(look.theme.tokens().colors.panel);
    div()
        .relative()
        .size(look.px(zuno_core::tokens::sizes::RAIL_TILE))
        .child(ui::ring(&look, first.agent, first.state, zuno_core::tokens::sizes::RAIL_TILE))
        .when(total > 1, |el| {
            el.child(div().absolute().left(look.px(-5.0)).top(look.px(-3.0)).child(ui::count(&look, total, edge, 16.0)))
        })
        .into_any_element()
}

/// The rail's tooltip: sessions and what waits.
pub fn hint(cx: &App) -> SharedString {
    let Some(sessions) = feed::sessions(cx) else { return t(cx, "widgets.agents.empty") };
    let (working, waiting, done) = sessions.counts();
    let total = working + waiting + done;
    if total == 0 {
        return t(cx, "widgets.agents.empty");
    }
    let mut text = plural(cx, "widgets.agents.sessions", total as u64, &[]).to_string();
    if waiting > 0 {
        text.push_str(" · ");
        text.push_str(&plural(cx, "widgets.agents.waitingCount", waiting as u64, &[]));
    }
    text.into()
}

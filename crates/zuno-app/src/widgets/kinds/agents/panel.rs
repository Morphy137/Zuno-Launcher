//! The panel card (a ring per session, or the request that waits), the folded panel's 48 × 48 icon and its hint.

use zuno_core::agents::{Agent, sessions::Session};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, relative,
};
use zuno_ui::{
    actions::{Activate, CONTEXT, ShowContextMenu},
    components::Tooltip,
    i18n::{plural, t},
    motion::{self, Transition, animate},
    style::{Feedback as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    card, feed,
    ui::{self, Look, OnMenu},
};
use crate::state::Store;

/// Rings in the panel card.
const PANEL_MAX: usize = 4;
const RING: f32 = 40.0;
/// A ring and the project under it.
const ROW_H: f32 = RING + 6.0 + 13.0;

/// The card of the panel: the most urgent sessions side by side.
pub fn panel_card(
    _size: zuno_core::widgets::WidgetSize,
    on_menu: OnMenu,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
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
    let request = feed::sessions(cx).and_then(|s| s.first_request()).map(|(session, _)| session.clone());
    let asked = request.as_ref().and_then(|s| s.request.as_ref()).map(|r| r.id);
    let shown = motion::swap("agents-panel-shows", asked, request, window, cx);
    let content = match &shown.value {
        Some(session) => asking(&look, session, window, cx),
        None => rings(&look, sessions, open_on_click, window, cx),
    };
    let content = div().h(look.px(ROW_H)).child(content.opacity(shown.opacity));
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
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            on_menu(e.position, window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| key(window.mouse_position(), window, cx))
        .into_any_element()
}

/// A request in place of the rings: who asks, for what, the time left and the two answers.
fn asking(look: &Look, session: &Session, window: &mut Window, cx: &mut App) -> Div {
    let id = format!("agents-panel-ask:{}:{}", session.agent.name(), session.id);
    let total = feed::sessions(cx).map_or(0, |s| s.all().len());
    let text = session.request.as_ref().map(|r| (r.headline(), r.text.clone())).unwrap_or_default();
    let edge = hsla(look.theme.tokens().colors.panel);
    let ring =
        div().flex_none().relative().child(ui::ring(look, &id, session, RING, window, cx)).when(total > 1, |el| {
            el.child(div().absolute().left(look.px(-4.0)).top(look.px(-4.0)).child(ui::count(look, total, edge, 14.0)))
        });
    let command = div()
        .id(ElementId::from(SharedString::from(format!("{id}:command"))))
        .flex_1()
        .min_w_0()
        .child(look.mono(text.0, 10.0, look.primary()))
        .tooltip(Tooltip::text(text.1));
    let left = ui::time_left(session)
        .map(|left| look.text(left, 11.0, ui::waiting_text(look)).flex_none().font_weight(look.semibold()));
    div().size_full().flex().items_center().gap(look.px(10.0)).px(look.px(4.0)).child(ring).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(look.px(8.0))
            .child(div().flex().items_center().gap(look.px(8.0)).child(command).children(left))
            .children(card::answers(look, session, &id, window, cx)),
    )
}

/// The rings side by side, sharing the width. Each slides to its place when others come or go.
fn rings(look: &Look, sessions: Vec<Session>, open_on_click: bool, window: &mut Window, cx: &mut App) -> Div {
    let data = Transition::data(cx);
    let idle = animate("agents-panel-empty", if sessions.is_empty() { 1.0 } else { 0.0 }, data, window, cx);
    let columns = animate("agents-panel-columns", sessions.len().max(1) as f32, data, window, cx);
    let items = sessions.into_iter().map(|s| (format!("agents-panel:{}:{}", s.agent.name(), s.id), s)).collect();
    let mut out = div().relative().size_full();
    for row in motion::rows("agents-panel-rings", items, window, cx) {
        let session = row.item;
        let id = format!("agents-panel:{}:{}", session.agent.name(), session.id);
        let key = ElementId::from(SharedString::from(id.clone()));
        let ring = ui::ring(look, &id, &session, RING, window, cx);
        let label = look.line(session.project.clone(), 10.0, look.secondary()).max_w_full();
        let name = SharedString::from(format!("{} · {}", session.title, ui::status(look, &session, cx).2));
        let focus = focus_handle(&key, window, cx);
        let focused = focus_visible(&focus, window);
        let radius = look.px(6.0);
        let by_key = session.clone();
        let cell = div()
            .id(key)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(look.px(6.0))
            .px(look.px(2.0))
            .rounded(radius)
            .child(ring)
            .child(label)
            .tooltip(Tooltip::text(name.clone()))
            .when(open_on_click && !row.leaving, |el| {
                el.track_focus(&focus)
                    .key_context(CONTEXT)
                    .role(Role::Button)
                    .aria_label(name)
                    .pressable(&look.theme)
                    .on_action(move |_: &Activate, _, cx| feed::open(&by_key, cx))
                    .on_click(move |_, _, cx| feed::open(&session, cx))
            })
            .when(focused, |el| el.child(focus_ring(&look.theme, radius, 1.0)));
        out = out.child(
            div()
                .absolute()
                .top_0()
                .h_full()
                .left(relative(row.place / columns))
                .w(relative(1.0 / columns))
                .opacity(row.opacity)
                .child(cell),
        );
    }
    if idle > 0.0 {
        let agents = [Agent::Claude, Agent::Codex];
        out = out.child(
            div()
                .absolute()
                .inset_0()
                .opacity(idle)
                .flex()
                .items_center()
                .gap(look.px(10.0))
                .px(look.px(4.0))
                .child(ui::agents_stack(look, &agents, 24.0))
                .child(look.line(t(cx, "widgets.agents.empty"), 11.0, look.tertiary())),
        );
    }
    if feed::pipe_failed(cx) {
        let notice = ui::icon(look, "destructive", 13.0, ui::waiting_text(look));
        out = out.child(
            div()
                .id("agents-panel-notice")
                .absolute()
                .top(look.px(-4.0))
                .right(look.px(-2.0))
                .child(notice)
                .tooltip(Tooltip::text(t(cx, "widgets.agents.notice.pipe"))),
        );
    }
    out
}

/// The folded panel's live icon: the most urgent session's ring and the session count.
pub fn rail(window: &mut Window, cx: &mut App) -> AnyElement {
    let look = Look::new(cx);
    let tile = zuno_core::tokens::sizes::RAIL_TILE;
    let Some(first) = feed::sessions(cx).and_then(|s| s.most_urgent()).cloned() else {
        return ui::idle_ring(&look, tile).into_any_element();
    };
    let total = feed::sessions(cx).map_or(0, |s| s.all().len());
    let edge = hsla(look.theme.tokens().colors.panel);
    div()
        .relative()
        .size(look.px(tile))
        .child(ui::ring(&look, "agents-rail", &first, tile, window, cx))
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

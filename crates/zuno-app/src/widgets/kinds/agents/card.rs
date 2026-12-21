//! The desktop card (Small 280, Medium 364 as designed, Large 440: the same card scaled) and the
//! request buttons it shares with the dock preview.

use zuno_core::{
    agents::{
        protocol::Decision,
        sessions::{Session, State},
    },
    widgets::{AgentsSettings, WidgetKind, WidgetSize},
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    actions::{CONTEXT, ShowContextMenu},
    components::ScrollArea,
    i18n::{plural, t},
    style::{Feedback as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    feed,
    ui::{self, Look, OnMenu},
};

/// Width the card is designed at.
const DESIGN_WIDTH: f32 = 364.0;

/// Allow, deny, allow for the session and open, as bare coloured icons.
pub fn actions(look: &Look, session: &Session, id: &str, big: bool, gap: f32, cx: &App) -> Div {
    let (check, other) = if big { (20.0, 18.0) } else { (16.0, 14.0) };
    let mut row = div().flex().items_center().gap(look.px(gap));
    if let Some(request) = &session.request {
        let rid = request.id;
        row = row
            .child(ui::icon_button(
                look,
                ElementId::from(format!("{id}-allow")),
                "check",
                check,
                ui::color(ui::ALLOW),
                t(cx, "widgets.agents.allow"),
                move |_, cx| feed::answer(rid, Decision::Allow, cx),
            ))
            .child(ui::icon_button(
                look,
                ElementId::from(format!("{id}-deny")),
                "close",
                check,
                ui::color(ui::DENY),
                t(cx, "widgets.agents.deny"),
                move |_, cx| feed::answer(rid, Decision::Deny, cx),
            ))
            .child(ui::icon_button(
                look,
                ElementId::from(format!("{id}-session")),
                "shield",
                other,
                look.secondary(),
                t(cx, "widgets.agents.allowSession"),
                move |_, cx| feed::allow_for_session(rid, cx),
            ));
    }
    let owned = session.clone();
    row.child(ui::icon_button(
        look,
        ElementId::from(format!("{id}-open")),
        "open",
        other,
        look.secondary(),
        t(cx, "widgets.agents.open"),
        move |_, cx| feed::open(&owned, cx),
    ))
}

/// One session: ring, title, project and time, then what it does or asks.
fn session_card(look: &Look, session: &Session, settings: &AgentsSettings, index: usize, cx: &App) -> AnyElement {
    let waiting = session.request.is_some();
    let meta = div()
        .flex()
        .items_center()
        .gap(look.px(6.0))
        .min_w_0()
        .child(ui::project_chip(look, &session.project, 10.0))
        .child(ui::icon(look, "clock", 10.0, look.tertiary()))
        .child(look.text(ui::elapsed(session, cx), 10.0, look.tertiary()));
    let head =
        div().flex().items_center().gap(look.px(10.0)).child(ui::ring(look, session.agent, session.state, 32.0)).child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(look.px(3.0))
                .child(look.line(session.title.clone(), 12.0, look.primary()).font_weight(look.semibold()))
                .child(meta),
        );
    let tokens = settings
        .show_tokens
        .then_some(session.tokens)
        .flatten()
        .map(|n| look.text(plural(cx, "widgets.agents.tokens", n, &[]), 10.0, look.tertiary()));
    let changed = !session.files.is_empty() || session.added > 0 || session.removed > 0;
    let diff = match (settings.show_diff && changed, tokens) {
        (true, tokens) => Some(ui::diff_row(look, session).children(tokens)),
        (false, Some(tokens)) => Some(div().flex().child(tokens)),
        (false, None) => None,
    };
    let id = format!("agents-desktop-{index}");
    let mut card = div()
        .id(ElementId::from(id.clone()))
        .w_full()
        .flex()
        .flex_col()
        .gap(look.px(7.0))
        .p(look.px(10.0))
        .rounded(look.px(9.0))
        .child(head);
    if waiting {
        let request = session.request.as_ref().expect("waiting");
        card = card
            .bg(ui::color(0xD97706).opacity(0.06))
            .border_1()
            .border_color(ui::color(0xD97706).opacity(0.35))
            .when(settings.show_command, |el| el.child(ui::terminal(look, &request.text, 11.0, 3)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .children(diff)
                    .child(div().flex_1())
                    .child(actions(look, session, &id, false, 11.0, cx)),
            );
    } else {
        card = card.bg(look.card()).border_1().border_color(look.ink(0.06));
        if session.state != State::Done && settings.show_command {
            card = card.child(ui::status_line(look, session, 10.0, cx));
        }
        card = card.children(diff);
        if settings.open_on_click {
            let owned = session.clone();
            card = card.cursor_pointer().on_click(move |_, _, cx| feed::open(&owned, cx)).veiled(
                SharedString::from(id.clone()),
                look.px(9.0),
                &look.theme,
            );
        }
    }
    card.into_any_element()
}

/// The header: agents, "4 sessions", and working / waiting / done counts.
fn header(look: &Look, cx: &App) -> Div {
    let sessions = feed::sessions(cx);
    let (working, waiting, done) = sessions.map_or((0, 0, 0), |s| s.counts());
    let mut agents = sessions.map(|s| s.agents()).unwrap_or_default();
    if agents.is_empty() {
        agents = vec![zuno_core::agents::Agent::Claude, zuno_core::agents::Agent::Codex];
    }
    let stat =
        |glyph: Option<&str>, value: usize, look: &Look| {
            let icon = match glyph {
                Some(glyph) => {
                    let tint = if glyph == "check" { ui::color(ui::DONE) } else { ui::color(ui::WAITING) };
                    ui::icon(look, glyph, 14.0, tint)
                }
                None => div()
                    .size(look.px(13.0))
                    .relative()
                    .child(ui::ring(look, zuno_core::agents::Agent::Claude, State::Working, 13.0))
                    .into_any_element(),
            };
            div().flex().items_center().gap(look.px(4.0)).child(icon).child(
                look.text(value.to_string(), 12.0, look.primary()).font_weight(zuno_shell::gpui::FontWeight::BOLD),
            )
        };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(look.px(10.0))
        .pb(look.px(2.0))
        .child(ui::agents_stack(look, &agents, 30.0))
        .child(
            look.line(
                plural(cx, "widgets.agents.sessions", (working + waiting + done) as u64, &[]),
                15.0,
                look.primary(),
            )
            .font_weight(zuno_shell::gpui::FontWeight::BOLD),
        )
        .child(div().flex_1())
        .child(stat(None, working, look))
        .child(stat(Some("handshake"), waiting, look))
        .child(stat(Some("check"), done, look))
}

/// The desktop card at `size`.
pub fn desktop_card(
    settings: &AgentsSettings,
    size: WidgetSize,
    on_menu: OnMenu,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let focus = focus_handle(&ElementId::from("agents-desktop-card"), window, cx);
    let ring = focus_visible(&focus, window);
    let look =
        Look::scaled(zuno_ui::Theme::for_window(window, cx).clone(), size.width_for(WidgetKind::Agents) / DESIGN_WIDTH);
    let theme = &look.theme;
    let c = &theme.tokens().colors;
    let list: Vec<Session> = feed::sessions(cx)
        .map(|s| ui::listed(s, settings.group_by_project).into_iter().cloned().collect())
        .unwrap_or_default();
    let mut card = div()
        .id("agents-desktop-card")
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .when(ring, |el| el.child(focus_ring(theme, look.px(14.0), 1.0)))
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(look.px(9.0))
        .p(look.px(14.0))
        .text_color(hsla(c.text_primary))
        .child(header(&look, cx));
    if list.is_empty() {
        card = card.child(div().w_full().flex_1().min_h_0().flex().items_center().justify_center().child(look.text(
            t(cx, "widgets.agents.empty"),
            11.0,
            look.tertiary(),
        )));
    } else {
        let (mr, pr) = match size {
            WidgetSize::Small => (-8.0, 12.0),
            WidgetSize::Medium => (-12.0, 12.0),
            WidgetSize::Large => (-14.0, 14.0),
        };
        let rows = list.iter().enumerate().map(|(i, session)| session_card(&look, session, settings, i, cx));
        card =
            card.child(
                ScrollArea::new("agents-desktop-scroll").flex_1().min_h_0().mr(theme.px(mr)).child(
                    div().w_full().min_w_0().pr(theme.px(pr)).flex().flex_col().gap(look.px(9.0)).children(rows),
                ),
            );
    }
    let key = on_menu.clone();
    card.on_mouse_down(MouseButton::Right, move |e, window, cx| {
        cx.stop_propagation();
        on_menu(e.position, window, cx);
    })
    .on_action(move |_: &ShowContextMenu, window, cx| key(window.mouse_position(), window, cx))
    .into_any_element()
}

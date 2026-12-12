//! The dock well (the session the dock follows: its request with Allow and Deny, or what it is
//! doing) and the preview under it. The dock places both and routes the well's two buttons.

use zuno_core::{
    agents::sessions::{Session, State},
    widgets::agents::DockShows,
};
use zuno_shell::gpui::{
    App, Div, Hsla, ParentElement as _, SharedString, Styled as _, div, prelude::FluentBuilder as _, rgb,
};
use zuno_ui::{
    Theme,
    i18n::t,
    theme::{box_shadow, hsla},
};

use super::{
    card, feed,
    ui::{self, Look},
};
use crate::state::Store;

const PAD_LEFT: f32 = 5.0;
const PAD_RIGHT: f32 = 10.0;
const GAP: f32 = 8.0;
const RING: f32 = 24.0;
const PILL_PAD: f32 = 7.0;
const BUTTON: f32 = 18.0;
const TEXT_MAX: f32 = 104.0;
const COMMAND_MAX: f32 = 120.0;
/// Advance of Cascadia Mono, in em.
const MONO_EM: f32 = 0.6;

/// Width of the request preview and of the session list preview.
pub const REQUEST_WIDTH: f32 = 290.0;
pub const LIST_WIDTH: f32 = 300.0;
/// Sessions the list preview shows.
const LIST_MAX: usize = 5;

/// Width of `text` in the mono font at `size`.
pub fn mono_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * MONO_EM
}

/// The session the well follows, when the widget is placed and the well is not turned off.
pub fn followed(cx: &App) -> Option<Session> {
    let settings = Store::of(cx).config.agents()?;
    let sessions = feed::sessions(cx)?;
    let session = match settings.dock {
        DockShows::Hidden => return None,
        DockShows::MostUrgent => sessions.most_urgent(),
        // A request always comes first: it waits for an answer.
        DockShows::Latest => sessions.first_request().map(|(s, _)| s).or_else(|| sessions.latest()),
    };
    session.cloned()
}

/// Whether the dock may show the well at all (it then needs a taller window for its preview).
pub fn enabled(cx: &App) -> bool {
    Store::of(cx).config.agents().is_some_and(|s| s.dock != DockShows::Hidden)
}

/// Empty when the diff is hidden or nothing changed.
fn diff_label(session: &Session, cx: &App) -> String {
    let shown = Store::of(cx).config.agents().is_some_and(|s| s.show_diff) && (session.added > 0 || session.removed > 0);
    if shown { format!("+{} −{}", session.added, session.removed) } else { String::new() }
}

fn command_label(session: &Session) -> String {
    session.request.as_ref().map(|r| r.text.lines().next().unwrap_or_default().to_string()).unwrap_or_default()
}

fn doing_label(session: &Session, cx: &App) -> SharedString {
    match (&session.state, &session.doing) {
        (State::Done, _) => t(cx, "widgets.agents.finished"),
        (_, Some((_, text))) => text.rsplit(['/', '\\']).next().unwrap_or(text).to_string().into(),
        _ => t(cx, "widgets.agents.thinking"),
    }
}

/// The well's width; `measure` gives the width of a line in the UI font.
pub fn width(session: &Session, measure: &dyn Fn(&str, f32, bool) -> f32, cx: &App) -> f32 {
    let lead = PAD_LEFT + RING + GAP;
    if session.request.is_some() {
        let pill = PILL_PAD * 2.0 + mono_width(&command_label(session), 10.0).min(COMMAND_MAX);
        return lead + pill.ceil() + GAP + BUTTON + GAP + BUTTON + PAD_RIGHT;
    }
    let text = measure(&session.title, 11.0, true).max(14.0 + mono_width(&doing_label(session, cx), 9.0));
    lead + text.min(TEXT_MAX).ceil() + GAP + mono_width(&diff_label(session, cx), 10.0).ceil() + PAD_RIGHT
}

/// Left edges of Allow and Deny in the well, unscaled, when it shows a request.
pub fn buttons(session: &Session) -> Option<(f32, f32)> {
    session.request.as_ref()?;
    let pill = PILL_PAD * 2.0 + mono_width(&command_label(session), 10.0).min(COMMAND_MAX);
    let allow = PAD_LEFT + RING + GAP + pill.ceil() + GAP;
    Some((allow, allow + BUTTON + GAP))
}

pub const BUTTON_SIZE: f32 = BUTTON;

/// The inside of the well, `height` tall. `hot` lights Allow (0) or Deny (1) under the pointer.
pub fn well(theme: Theme, session: &Session, total: usize, height: f32, hot: Option<usize>, cx: &App) -> Div {
    let look = Look::of(theme);
    let well: Hsla =
        if look.theme.is_dark() { hsla(look.theme.tokens().colors.surface_solid) } else { rgb(0xE0E5EC).into() };
    let mut ring = div().relative().child(ui::ring(&look, session.agent, session.state, RING));
    if total > 1 && session.request.is_none() {
        ring = ring.child(div().absolute().left(look.px(13.0)).top(look.px(-4.0)).child(ui::count(&look, total, well, 12.0)));
    }
    let row = div()
        .absolute()
        .left_0()
        .top_0()
        .h(look.px(height))
        .flex()
        .items_center()
        .gap(look.px(GAP))
        .pl(look.px(PAD_LEFT))
        .child(ring);
    if session.request.is_some() {
        let pill = div()
            .h(look.px(22.0))
            .px(look.px(PILL_PAD))
            .max_w(look.px(COMMAND_MAX + PILL_PAD * 2.0))
            .flex()
            .items_center()
            .rounded(look.px(5.0))
            .bg(ui::color(ui::TERMINAL))
            .child(look.mono(command_label(session), 10.0, ui::color(0xE6E9EF)));
        let button = |glyph: &str, tint: u32, lit: bool| {
            div()
                .size(look.px(BUTTON))
                .rounded(look.px(4.0))
                .when(lit, |el| el.bg(look.ink(0.08)))
                .flex()
                .items_center()
                .justify_center()
                .child(ui::icon(&look, glyph, BUTTON, ui::color(tint)))
        };
        return row
            .child(pill)
            .child(button("check", ui::ALLOW, hot == Some(0)))
            .child(button("close", ui::DENY, hot == Some(1)));
    }
    let doing = match (&session.state, &session.doing) {
        (State::Done, _) => ui::icon(&look, "check", 10.0, ui::color(ui::DONE)),
        (_, Some((doing, _))) => ui::icon(&look, ui::doing_glyph(*doing), 10.0, ui::agent_color(&look, session.agent)),
        _ => ui::icon(&look, "clock", 10.0, look.tertiary()),
    };
    row.child(
        div()
            .w(look.px(TEXT_MAX))
            .max_w(look.px(TEXT_MAX))
            .min_w_0()
            .flex()
            .flex_col()
            .child(look.line(session.title.clone(), 11.0, look.primary()).font_weight(look.semibold()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(look.px(4.0))
                    .min_w_0()
                    .child(doing)
                    .child(look.mono(doing_label(session, cx), 9.0, look.secondary())),
            ),
    )
    .when(!diff_label(session, cx).is_empty(), |row| row.child(ui::diff_text(&look, session.added, session.removed, 10.0)))
}

/// The preview under the well: the request with its command and buttons, else the sessions.
pub fn preview(theme: Theme, cx: &App) -> Option<Div> {
    let look = Look::of(theme);
    let c = &look.theme.tokens().colors;
    let sessions = feed::sessions(cx)?;
    let settings = Store::of(cx).config.agents()?.clone();
    let shadow = zuno_core::tokens::Shadow::new(0.0, 10.0, 28.0, c.shadow_popup);
    let base = |width: f32| {
        div()
            .w(look.px(width))
            .flex()
            .flex_col()
            .p(look.px(12.0))
            .rounded(look.px(10.0))
            .bg(look.theme.gradient(&look.theme.tokens().gradients.card))
            .bg(hsla(c.popup))
            .shadow(vec![look.theme.ring(c.card_stroke), box_shadow(&shadow, look.theme.tokens().ui_scale)])
            .text_color(look.primary())
    };
    if let Some((session, request)) = sessions.first_request() {
        let tool = div()
            .flex()
            .items_center()
            .gap(look.px(4.0))
            .child(ui::icon(&look, "console", 12.0, ui::color(ui::WAITING)))
            .child(look.text(request.tool.clone(), 11.0, ui::color(0xB45309)).font_weight(look.semibold()));
        let head = div()
            .flex()
            .items_center()
            .gap(look.px(8.0))
            .child(ui::agent_mark(&look, session.agent, 16.0))
            .child(ui::project_chip(&look, &session.project, 10.0).max_w(look.px(150.0)))
            .child(div().flex_1())
            .child(tool);
        let actions = div()
            .flex()
            .justify_end()
            .pr(look.px(4.0))
            .child(card::actions(&look, session, "agents-dock", true, 14.0, cx));
        return Some(
            base(REQUEST_WIDTH)
                .gap(look.px(10.0))
                .child(head)
                .child(ui::terminal(&look, &request.text, 11.0, 4))
                .child(actions),
        );
    }
    let list = ui::listed(sessions, settings.group_by_project);
    if list.is_empty() {
        return None;
    }
    let mut out = base(LIST_WIDTH).gap(look.px(12.0));
    let mut divided = false;
    for session in list.into_iter().take(LIST_MAX) {
        if session.state == State::Done && !divided {
            divided = true;
            out = out.child(div().h(look.px(1.0)).bg(look.ink(0.06)));
        }
        let row = div()
            .flex()
            .items_center()
            .gap(look.px(10.0))
            .when(session.state == State::Done, |el| el.opacity(0.6))
            .child(ui::ring(&look, session.agent, session.state, 28.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(look.px(2.0))
                    .child(look.line(session.title.clone(), 12.0, look.primary()).font_weight(look.semibold()))
                    .child(ui::status_line(&look, session, 10.0, cx)),
            )
            .children(settings.show_diff.then(|| ui::diff_text(&look, session.added, session.removed, 10.0)));
        out = out.child(row);
    }
    Some(out)
}

/// The label of the well for screen readers.
pub fn label(session: &Session, cx: &App) -> SharedString {
    format!("{} · {}", t(cx, "widgets.kind.agents"), session.title).into()
}

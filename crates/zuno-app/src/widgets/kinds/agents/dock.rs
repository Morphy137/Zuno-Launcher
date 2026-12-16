//! The dock well (the session the dock follows: its request with Allow and Deny, or what it is
//! doing) and the preview under it. The dock places both and routes the well's two buttons.

use zuno_core::{
    agents::sessions::{Session, State},
    tokens::sizes,
    widgets::{WidgetKind, agents::DockShows},
};
use zuno_shell::gpui::{
    App, Div, Hsla, ParentElement as _, SharedString, Styled as _, div, prelude::FluentBuilder as _, rgb,
};
use zuno_ui::{Theme, i18n::t, theme::hsla};

use super::{
    card, feed,
    ui::{self, Look},
};
use crate::state::Store;

const PAD_LEFT: f32 = sizes::WELL_PAD_COMPACT;
const PAD_RIGHT: f32 = sizes::WELL_PAD_X;
const GAP: f32 = sizes::WELL_GAP_TIGHT;
const RING: f32 = 24.0;
const PILL_PAD: f32 = 7.0;
const BUTTON: f32 = 18.0;
/// The title and what the session is doing.
const TEXT_W: f32 = 90.0;
/// The diff column: `+999 −999` in the mono font (compact width).
const DIFF_W: f32 = 44.0;
const LEAD: f32 = PAD_LEFT + RING + GAP;

/// The well's fixed width for `show_diff`, request or not (texts and command pill truncate).
pub fn width_for(show_diff: bool) -> f32 {
    let diff = if show_diff { GAP + DIFF_W } else { 0.0 };
    LEAD + TEXT_W + diff + PAD_RIGHT
}

/// The well's width for the current settings.
pub fn width(cx: &App) -> f32 {
    let show_diff = Store::of(cx).config.agents().is_some_and(|s| s.show_diff);
    width_for(show_diff)
}

/// Left edges of Allow and Deny inside a well `well_w` wide.
fn button_xs(well_w: f32) -> (f32, f32) {
    let allow = well_w - PAD_RIGHT - BUTTON - GAP - BUTTON;
    (allow, allow + BUTTON + GAP)
}

/// Width of the request preview and of the session list preview.
pub const REQUEST_WIDTH: f32 = sizes::preview::REGULAR;
pub const LIST_WIDTH: f32 = sizes::preview::REGULAR;
/// Sessions the list preview shows.
const LIST_MAX: usize = 5;

/// The session the well follows, when the widget is shown in the dock.
pub fn followed(cx: &App) -> Option<Session> {
    let config = &Store::of(cx).config;
    if !config.widget_in_dock(WidgetKind::Agents) {
        return None;
    }
    let settings = config.agents()?;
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
    let config = &Store::of(cx).config;
    config.widget_in_dock(WidgetKind::Agents) && config.agents().is_some_and(|s| s.dock != DockShows::Hidden)
}

/// Empty when the diff is hidden or nothing changed.
fn diff_label(session: &Session, cx: &App) -> String {
    let shown =
        Store::of(cx).config.agents().is_some_and(|s| s.show_diff) && (session.added > 0 || session.removed > 0);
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

/// Left edges of Allow and Deny in the well, unscaled, when it shows a request.
pub fn buttons(session: &Session, cx: &App) -> Option<(f32, f32)> {
    session.request.as_ref()?;
    Some(button_xs(width(cx)))
}

pub const BUTTON_SIZE: f32 = BUTTON;

/// The inside of the well, `height` tall. `hot` lights Allow (0) or Deny (1) under the pointer.
pub fn well(theme: Theme, session: &Session, total: usize, height: f32, hot: Option<usize>, cx: &App) -> Div {
    let look = Look::of(theme);
    let well_w = width(cx);
    let well: Hsla =
        if look.theme.is_dark() { hsla(look.theme.tokens().colors.surface_solid) } else { rgb(0xE0E5EC).into() };
    let mut ring = div().flex_none().relative().child(ui::ring(&look, session.agent, session.state, RING));
    if total > 1 && session.request.is_none() {
        ring = ring
            .child(div().absolute().left(look.px(13.0)).top(look.px(-4.0)).child(ui::count(&look, total, well, 12.0)));
    }
    let row = div()
        .absolute()
        .left_0()
        .top_0()
        .w(look.px(well_w))
        .h(look.px(height))
        .flex()
        .items_center()
        .gap(look.px(GAP))
        .pl(look.px(PAD_LEFT))
        .pr(look.px(PAD_RIGHT))
        .child(ring);
    if session.request.is_some() {
        let pill = div()
            .flex_1()
            .min_w_0()
            .h(look.px(22.0))
            .px(look.px(PILL_PAD))
            .overflow_hidden()
            .flex()
            .items_center()
            .rounded(look.px(5.0))
            .bg(ui::color(ui::TERMINAL))
            .child(look.mono(command_label(session), 10.0, ui::color(0xE6E9EF)));
        let button = |glyph: &str, tint: u32, lit: bool| {
            div()
                .flex_none()
                .size(look.px(BUTTON))
                .rounded(look.px(4.0))
                .when(lit, |el| el.bg(look.ink(0.08)))
                .flex()
                .items_center()
                .justify_center()
                .child(ui::icon(&look, glyph, BUTTON, ui::color(tint)))
        };
        return row.child(pill).child(button("check", ui::ALLOW, hot == Some(0))).child(button(
            "close",
            ui::DENY,
            hot == Some(1),
        ));
    }
    let doing = match (&session.state, &session.doing) {
        (State::Done, _) => ui::icon(&look, "check", 10.0, ui::color(ui::DONE)),
        (_, Some((doing, _))) => ui::icon(&look, ui::doing_glyph(*doing), 10.0, ui::agent_color(&look, session.agent)),
        _ => ui::icon(&look, "clock", 10.0, look.tertiary()),
    };
    row.child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(look.line(session.title.clone(), 11.0, look.primary()).font_weight(look.semibold()))
            .child(div().flex().items_center().gap(look.px(4.0)).min_w_0().child(doing).child(look.mono(
                doing_label(session, cx),
                9.0,
                look.secondary(),
            ))),
    )
    .when(!diff_label(session, cx).is_empty(), |row| {
        row.child(div().flex_none().max_w(look.px(DIFF_W)).overflow_hidden().child(ui::diff_text(
            &look,
            session.added,
            session.removed,
            10.0,
        )))
    })
}

/// The preview under the well: the request with its command and buttons, else the sessions. The
/// dock's preview card draws its background (`popup`), corners, stroke and shadow.
pub fn preview(theme: Theme, cx: &App) -> Option<Div> {
    let look = Look::of(theme);
    let sessions = feed::sessions(cx)?;
    let settings = Store::of(cx).config.agents()?.clone();
    let base = |width: f32| {
        div().w(look.px(width)).flex().flex_col().p(look.px(sizes::preview::PAD)).text_color(look.primary())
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
        let actions = div().flex().justify_end().pr(look.px(4.0)).child(card::actions(
            &look,
            session,
            "agents-dock",
            true,
            14.0,
            cx,
        ));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_well_widths_and_request_buttons_fit() {
        assert_eq!(width_for(true), 185.0);
        assert_eq!(width_for(false), 135.0);
        for show_diff in [false, true] {
            let w = width_for(show_diff);
            let (allow, deny) = button_xs(w);
            assert!(allow > LEAD + GAP, "pill room exists for show_diff={show_diff}");
            assert_eq!(deny, allow + BUTTON + GAP);
            assert_eq!(deny + BUTTON + PAD_RIGHT, w);
        }
    }
}

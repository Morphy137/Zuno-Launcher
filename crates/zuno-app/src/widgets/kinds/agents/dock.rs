//! The dock well (the session the dock follows: its request with Allow and Deny, or what it is
//! doing) and the preview under it. The dock places both and routes the well's two buttons.

use zuno_core::{
    agents::sessions::{Session, State},
    tokens::sizes,
    widgets::{
        WidgetKind,
        agents::{DockShows, Requests},
    },
};
use zuno_shell::gpui::{
    App, Div, ElementId, Hsla, InteractiveElement as _, MouseButton, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    i18n::t,
    motion::{self, Transition, animate, swap},
    theme::hsla,
};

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
const LIST_ROW: f32 = 32.0;
const LIST_GAP: f32 = 12.0;

pub fn attention(cx: &App) -> Option<&Session> {
    if !enabled(cx) || Store::of(cx).config.agents()?.requests != Requests::Widget {
        return None;
    }
    feed::sessions(cx)?.most_urgent().filter(|s| s.state == State::Waiting)
}

/// The session the well follows, when the widget is shown in the dock.
pub fn followed(cx: &App) -> Option<Session> {
    let config = &Store::of(cx).config;
    if !config.widget_in_dock(WidgetKind::Agents) {
        return None;
    }
    let settings = config.agents()?;
    let sessions = feed::sessions(cx)?;
    if let Some(waiting) = attention(cx) {
        return Some(waiting.clone());
    }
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
    session.request.as_ref().map(|r| r.headline()).unwrap_or_default()
}

/// What the session does, in the little room of the well: the file or command alone.
fn doing_label(look: &Look, session: &Session, cx: &App) -> SharedString {
    match (&session.state, &session.doing) {
        (State::Working, Some((_, text))) if !text.is_empty() => {
            text.rsplit(['/', '\\']).next().unwrap_or(text).to_string().into()
        }
        _ => ui::status(look, session, cx).2,
    }
}

/// Left edges of Allow and Deny in the well, unscaled, when it shows a request.
pub fn buttons(session: &Session, cx: &App) -> Option<(u64, f32, f32)> {
    let request = session.request.as_ref()?;
    let (allow, deny) = button_xs(width(cx));
    (request.tool != "AskUserQuestion").then_some((request.id, allow, deny))
}

pub const BUTTON_SIZE: f32 = BUTTON;

/// The inside of the well, `height` tall. `hot` lights Allow (0) or Deny (1) under the pointer.
/// Another session, or a request, fades in over what was there.
pub fn well(
    theme: Theme,
    session: &Session,
    total: usize,
    height: f32,
    hot: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let key = (session.agent, session.id.clone(), session.request.as_ref().map(|r| r.id));
    let shown = swap("agents-well", key, session.clone(), window, cx);
    // Never leave an old command under a new request's active buttons.
    let immediate = session.request.is_some() || shown.value.request.is_some();
    let session = if immediate { session } else { &shown.value };
    let look = Look::of(theme);
    let well_w = width(cx);
    let well: Hsla = hsla(look.theme.tokens().dock.well);
    let mut ring = div().flex_none().relative().child(ui::ring(&look, "agents-well", session, RING, window, cx));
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
        .opacity(if immediate { 1.0 } else { shown.opacity })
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
        if session.request.as_ref().is_some_and(|r| r.tool == "AskUserQuestion") {
            return row.child(pill);
        }
        let mut button = |index: usize, glyph: &str, tint: u32| {
            let lit = if hot == Some(index) { 1.0 } else { 0.0 };
            let lit = animate(("agents-well-button", index), lit, Transition::hover(cx), window, cx);
            div()
                .flex_none()
                .size(look.px(BUTTON))
                .rounded(look.px(4.0))
                .bg(look.ink(0.1 * lit))
                .flex()
                .items_center()
                .justify_center()
                .child(ui::icon(&look, glyph, BUTTON, ui::color(tint)))
        };
        let (allow, deny) = (button(0, "check", ui::ALLOW), button(1, "close", ui::DENY));
        return row.child(pill).child(allow).child(deny);
    }
    let (glyph, tint, _) = ui::status(&look, session, cx);
    let doing = doing_label(&look, session, cx);
    let doing = swap("agents-well-doing", doing.clone(), (glyph, tint, doing), window, cx);
    let (glyph, tint, text) = doing.value;
    let line = div()
        .flex()
        .items_center()
        .gap(look.px(4.0))
        .min_w_0()
        .opacity(doing.opacity)
        .child(ui::icon(&look, glyph, 10.0, tint))
        .child(look.mono(text, 9.0, look.secondary()));
    row.child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(look.line(session.title.clone(), 11.0, look.primary()).font_weight(look.semibold()))
            .child(line),
    )
    .when(!diff_label(session, cx).is_empty(), |row| {
        row.child(div().flex_none().max_w(look.px(DIFF_W)).overflow_hidden().child(ui::diff_text(
            &look,
            session.added,
            session.removed,
            9.0,
        )))
    })
}

fn form(look: &Look, id: u64, cx: &App) -> Option<Div> {
    let form = feed::questions(id, cx)?;
    let mut body = div().flex().flex_col().gap(look.px(6.0));
    for (q, item) in form.items.iter().enumerate() {
        body = body.child(
            look.text(item.question.clone(), 12.0, look.primary()).whitespace_normal().font_weight(look.semibold()),
        );
        if item.multi_select {
            body = body.child(look.text(t(cx, "widgets.agents.multiple"), 10.0, look.secondary()));
        }
        for (i, option) in item.options.iter().enumerate() {
            let selected = item.selected(i);
            let row = div()
                .id(ElementId::from(SharedString::from(format!("option:{id}:{q}:{i}"))))
                .w_full()
                .flex_none()
                .flex()
                .gap(look.px(6.0))
                .p(look.px(7.0))
                .rounded(look.px(6.0))
                .cursor_pointer()
                .bg(if selected { ui::color(ui::ALLOW).opacity(0.16) } else { look.ink(0.05) })
                .hover(|style| style.bg(look.ink(0.12)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    feed::choose(id, q, i, cx);
                })
                .child(
                    div()
                        .flex_none()
                        .size(look.px(14.0))
                        .border_1()
                        .border_color(look.secondary())
                        .rounded(look.px(if item.multi_select { 3.0 } else { 7.0 }))
                        .when(selected, |el| el.child(ui::icon(look, "check", 12.0, look.primary()))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            look.text(option.label.clone(), 12.0, look.primary())
                                .whitespace_normal()
                                .font_weight(look.semibold()),
                        )
                        .when(!option.description.is_empty(), |el| {
                            el.child(look.text(option.description.clone(), 11.0, look.secondary()).whitespace_normal())
                        }),
                );
            body = body.child(row);
        }
    }
    Some(body)
}

/// The preview under the well: the request with its command and buttons, else the sessions. The
/// dock's preview card draws its background (`popup`), corners, stroke and shadow.
pub fn preview(theme: Theme, window: &mut Window, cx: &mut App) -> Option<Div> {
    let look = Look::of(theme);
    let settings = Store::of(cx).config.agents()?.clone();
    let sessions = feed::sessions(cx)?;
    let base = |width: f32| {
        div().w(look.px(width)).flex().flex_col().p(look.px(sizes::preview::PAD)).text_color(look.primary())
    };
    if let Some(session) = sessions.first_request().map(|(session, _)| session.clone()) {
        let request = session.request.as_ref()?;
        let count = sessions.all().iter().map(|s| s.requests().count()).sum::<usize>();
        let head = card::compact(&look, "agents-preview-request", &session, &settings, 32.0, window, cx)
            .relative()
            .when(count > 1, |head| {
                head.child(div().absolute().left(look.px(-5.0)).top(look.px(-5.0)).child(ui::count(
                    &look,
                    count,
                    look.card(),
                    14.0,
                )))
            });
        let id = request.id;
        let body = form(&look, id, cx).unwrap_or_else(|| {
            div()
                .p(look.px(10.0))
                .rounded(look.px(6.0))
                .bg(ui::color(ui::TERMINAL))
                .font_family(ui::MONO)
                .text_color(ui::color(0xE6E9EF))
                .text_size(look.px(11.0))
                .line_height(look.px(15.0))
                .whitespace_normal()
                .child(request.text.clone())
        });
        let scroll = div()
            .id(ElementId::from(SharedString::from(format!("agents-scroll:{id}"))))
            .max_h(look.px(210.0))
            .overflow_y_scroll()
            .child(body);
        let actions = card::actions(&look, &session, "agents-dock", window, cx);
        return Some(base(REQUEST_WIDTH).gap(look.px(10.0)).child(head).child(scroll).children(actions));
    }
    if let Some(session) = attention(cx).cloned() {
        let head = card::compact(&look, "agents-native", &session, &settings, 32.0, window, cx);
        let text = session.doing.as_ref().map(|(_, text)| text.clone()).unwrap_or_default();
        let open = ui::button(
            &look,
            "agents-native-open".into(),
            "open",
            ui::Tone::Allow,
            t(cx, "widgets.agents.open"),
            move |cx| feed::open(&session, cx),
            window,
            cx,
        );
        return Some(
            base(REQUEST_WIDTH)
                .gap(look.px(10.0))
                .child(head)
                .when(!text.is_empty(), |el| {
                    el.child(
                        look.text(text, 12.0, look.primary())
                            .whitespace_normal()
                            .max_h(look.px(130.0))
                            .overflow_hidden(),
                    )
                })
                .child(div().flex().child(open)),
        );
    }
    let list: Vec<Session> =
        ui::listed(sessions, settings.group_by_project).into_iter().take(LIST_MAX).cloned().collect();
    if list.is_empty() {
        return None;
    }
    // Rows of one height, each at its place, so they can slide past each other.
    let step = LIST_ROW + LIST_GAP;
    let height = look.px(step * list.len() as f32 - LIST_GAP);
    let items = list.into_iter().map(|s| ((s.agent, s.id.clone()), s)).collect();
    let mut rows = div().relative().w_full().h(height);
    for row in motion::rows("agents-preview-rows", items, window, cx) {
        let session = row.item;
        let id = format!("agents-preview:{}:{}", session.agent.name(), session.id);
        let done = if session.state == State::Done { 0.65 } else { 1.0 };
        rows = rows.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(look.px(row.place * step))
                .h(look.px(LIST_ROW))
                .opacity(row.opacity * done)
                .child(card::compact(&look, &id, &session, &settings, LIST_ROW, window, cx)),
        );
    }
    Some(base(LIST_WIDTH).child(rows))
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

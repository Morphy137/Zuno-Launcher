//! The desktop card (Small has its own compact rows; Medium 364 as designed, Large 440: the same
//! card scaled) and the pieces of a session it shares with the dock preview.

use zuno_core::{
    agents::{
        Agent,
        protocol::Decision,
        sessions::{Session, State},
    },
    widgets::{
        AgentsSettings, WidgetKind, WidgetSize,
        agents::{Then, model_label},
    },
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, linear_color_stop, linear_gradient,
    prelude::FluentBuilder as _, relative,
};
use zuno_ui::{
    actions::{Activate, CONTEXT, ShowContextMenu},
    components::{ScrollArea, Tooltip},
    i18n::{plural, t},
    motion::{self, Transition, animate, swap},
    style::{Feedback as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    feed,
    ui::{self, Look, OnMenu, Tone},
};

/// Width the card is designed at.
const DESIGN_WIDTH: f32 = 364.0;
/// Radius of a session's card.
const ROW_RADIUS: f32 = 9.0;
/// Space between the head of a request, its command and its buttons.
const REQUEST_GAP: f32 = 8.0;

/// Measures of a session's card, unscaled px. They depend on the settings and on whether it asks
/// for something, never on its texts, so the list can place the cards itself.
#[derive(Clone, Copy)]
struct Fit {
    compact: bool,
    pad: f32,
    ring: f32,
    /// The ring and the lines next to it.
    head: f32,
    /// The same while it asks: the command is shown under it.
    asking: f32,
    gap: f32,
    /// The most lines of the command shown, and how many characters fit in one.
    lines: usize,
    columns: usize,
}

impl Fit {
    const SMALL: Self =
        Self { compact: true, pad: 8.0, ring: 32.0, head: 33.0, asking: 33.0, gap: 6.0, lines: 2, columns: 30 };
    const FULL: Self =
        Self { compact: false, pad: 8.0, ring: 38.0, head: 58.0, asking: 38.0, gap: 7.0, lines: 3, columns: 42 };

    fn height(&self, session: &Session, show_command: bool) -> f32 {
        // The hairline around the card.
        let edge = 2.0 * (self.pad + 1.0);
        match &session.request {
            Some(request) => {
                let command = if show_command {
                    {
                        let lines = ui::wrap(&request.text, self.columns, self.lines).len();
                        ui::terminal_height(COMMAND_SIZE, lines) + REQUEST_GAP
                    }
                } else {
                    0.0
                };
                edge + self.asking + REQUEST_GAP + command + ui::BUTTON_H
            }
            None => edge + self.head,
        }
    }
}

const COMMAND_SIZE: f32 = 11.0;

/// The key of a session's elements: it keeps its state wherever it moves in the list.
fn key_of(place: &str, session: &Session) -> String {
    format!("{place}:{}:{}", session.agent.name(), session.id)
}

/// Allow and Deny, sharing the width; `narrow` leaves it all to their words.
pub fn answers(
    look: &Look,
    session: &Session,
    id: &str,
    narrow: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<Div> {
    let rid = session.request.as_ref()?.id;
    let row = div().flex_none().w_full().flex().items_center().gap(look.px(6.0));
    let question = feed::questions(rid, cx);
    let dock = id == "agents-dock";
    let handoff = question.is_some() && !dock;
    let ready = handoff || question.is_none_or(|form| form.ready());
    let allow = t(
        cx,
        if handoff {
            "widgets.agents.open"
        } else if question.is_some() {
            "widgets.agents.submit"
        } else {
            "widgets.agents.allow"
        },
    );
    let deny = t(cx, "widgets.agents.deny");
    let id = |name: &str| format!("{id}:{rid}:{name}");
    let owned = handoff.then(|| session.clone());
    let submit = ui::button(
        look,
        id("allow"),
        if narrow { "" } else { "check" },
        Tone::Allow,
        allow,
        move |cx| {
            if let Some(session) = &owned {
                feed::answer(rid, Decision::Pass, cx);
                feed::open(session, cx);
            } else {
                feed::answer(rid, Decision::Allow, cx);
            }
        },
        window,
        cx,
    );
    Some(row.child(div().flex_1().min_w_0().flex().opacity(if ready { 1.0 } else { 0.45 }).child(submit)).child(
        ui::button(
            look,
            id("deny"),
            if narrow { "" } else { "close" },
            Tone::Deny,
            deny,
            move |cx| feed::answer(rid, Decision::Deny, cx),
            window,
            cx,
        ),
    ))
}

/// Allow, Deny, allow for the session and open.
pub fn actions(look: &Look, session: &Session, id: &str, window: &mut Window, cx: &mut App) -> Option<Div> {
    let rid = session.request.as_ref()?.id;
    let row = answers(look, session, id, false, window, cx)?;
    let question = feed::questions(rid, cx).is_some();
    if question && id != "agents-dock" {
        return Some(row);
    }
    let once = question || session.agent == zuno_core::agents::Agent::Codex;
    let always = t(cx, "widgets.agents.allowSession");
    let open = t(cx, "widgets.agents.open");
    let owned = session.clone();
    let id = |name: &str| format!("{id}:{rid}:{name}");
    Some(
        row.when(!once, |row| {
            row.child(ui::button(
                look,
                id("session"),
                "shield",
                Tone::Quiet,
                always,
                move |cx| feed::allow_for_session(rid, cx),
                window,
                cx,
            ))
        })
        .child(ui::button(
            look,
            id("open"),
            "open",
            Tone::Quiet,
            open,
            move |cx| {
                if question {
                    feed::answer(rid, Decision::Pass, cx);
                }
                feed::open(&owned, cx);
            },
            window,
            cx,
        )),
    )
}

/// How long the turn has been going; for a request, the time left to answer it.
pub fn clock(look: &Look, session: &Session, then: Then, cx: &App) -> Div {
    let row = div().flex_none().flex().items_center().gap(look.px(3.0));
    let Some(left) = ui::time_left(session) else {
        return row.child(look.text(ui::when(session, cx), 10.0, look.tertiary()));
    };
    // What the last second brings: denied, or asked in the terminal.
    let glyph = if then == Then::Deny { "minusCircle" } else { "console" };
    let tint = ui::waiting_text(look);
    row.child(ui::icon(look, glyph, 11.0, tint)).child(look.text(left, 11.0, tint).font_weight(FontWeight::BOLD))
}

/// Lines added and removed, with their share as a small bar.
fn diff(look: &Look, id: &str, session: &Session, bar: bool, window: &mut Window, cx: &mut App) -> Option<Div> {
    let share = added_share(id, session, window, cx)?;
    let text = ui::diff_text(look, session.added, session.removed, 10.0);
    let bar = bar.then(|| share_bar(look, share, 5.0).flex_none().w(look.px(26.0)));
    Some(div().flex_none().flex().items_center().gap(look.px(6.0)).child(text).children(bar))
}

/// The part of the changed lines that were added; `None` while nothing changed.
fn added_share(id: &str, session: &Session, window: &mut Window, cx: &mut App) -> Option<f32> {
    let total = session.added + session.removed;
    let id = ElementId::from(SharedString::from(format!("{id}:diff")));
    (total > 0).then(|| animate(id, session.added as f32 / total as f32, Transition::data(cx), window, cx))
}

fn share_bar(look: &Look, share: f32, height: f32) -> Div {
    div()
        .h(look.px(height))
        .rounded_full()
        .overflow_hidden()
        .flex()
        .bg(ui::color(ui::DENY))
        .child(div().h_full().w(relative(share)).bg(ui::color(ui::DONE)))
}

/// The lines added and removed at the ends of a bar as wide as its place.
pub fn diff_bar(look: &Look, id: &str, session: &Session, window: &mut Window, cx: &mut App) -> Option<Div> {
    let share = added_share(id, session, window, cx)?;
    let (added, removed) = ui::diff_ends(look, session.added, session.removed, 11.0);
    let bar = share_bar(look, share, 6.0).flex_1();
    Some(div().w_full().flex().items_center().gap(look.px(8.0)).child(added).child(bar).child(removed))
}

/// The same share as a thin line, for the edge of a row.
pub fn diff_edge(look: &Look, id: &str, session: &Session, window: &mut Window, cx: &mut App) -> Option<Div> {
    added_share(id, session, window, cx).map(|share| share_bar(look, share, 2.5))
}

fn helper_badge(look: &Look, id: &str, session: &Session, cx: &App) -> Option<AnyElement> {
    (session.helpers > 0).then(|| {
        let description = plural(cx, "widgets.agents.helpers", session.helpers as u64, &[]);
        div()
            .id(ElementId::from(SharedString::from(format!("{id}:helpers"))))
            .aria_label(description.clone())
            .flex_none()
            .rounded(look.px(4.0))
            .px(look.px(4.0))
            .bg(look.ink(0.08))
            .child(
                look.text(
                    plural(cx, "widgets.agents.helperCount", session.helpers as u64, &[]),
                    10.0,
                    look.secondary(),
                )
                .font_weight(look.semibold()),
            )
            .tooltip(Tooltip::text(description))
            .into_any_element()
    })
}

/// The two lines of a session in little room: title and time, what it does and its changes.
pub fn compact(
    look: &Look,
    id: &str,
    session: &Session,
    settings: &AgentsSettings,
    ring: f32,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let mark = ui::ring(look, id, session, ring, window, cx);
    // A request says what it wants on its own.
    let status = if session.request.is_some() {
        div().min_w_0().flex().child(ui::project_chip(look, &session.project, 10.0))
    } else {
        ui::status_line(look, id, session, 10.0, settings.show_command, window, cx)
    };
    let changes = settings.show_diff.then(|| diff(look, id, session, false, window, cx)).flatten();
    let title = look.line(session.title.clone(), 12.0, look.primary()).flex_1().font_weight(look.semibold());
    div().w_full().flex().items_center().gap(look.px(9.0)).child(mark).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(look.px(3.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(look.px(6.0))
                    .child(title)
                    .children(helper_badge(look, id, session, cx))
                    .child(clock(look, session, settings.then, cx)),
            )
            .child(div().flex().items_center().gap(look.px(6.0)).child(status.flex_1()).children(changes)),
    )
}

/// The head of a session with room: title and time, what it does, then where, with what and how
/// much it changed.
#[allow(clippy::too_many_arguments)]
pub fn full(
    look: &Look,
    id: &str,
    session: &Session,
    settings: &AgentsSettings,
    ring: f32,
    bar: bool,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let mark = ui::ring(look, id, session, ring, window, cx);
    let status =
        session.request.is_none().then(|| ui::status_line(look, id, session, 10.0, settings.show_command, window, cx));
    let changes = settings.show_diff.then(|| diff(look, id, session, bar, window, cx)).flatten();
    let model = model_label(&session.model);
    let tokens = settings.show_tokens.then_some(session.tokens).flatten();
    let title = look.line(session.title.clone(), 12.0, look.primary()).flex_1().font_weight(look.semibold());
    let meta = div()
        .h(look.px(18.0))
        .flex()
        .items_center()
        .gap(look.px(7.0))
        .min_w_0()
        .child(ui::project_chip(look, &session.project, 10.0).flex_shrink_1().min_w_0())
        .when(!model.is_empty(), |el| el.child(look.text(model, 10.0, look.tertiary()).flex_none()))
        .children(tokens.map(|n| look.line(plural(cx, "widgets.agents.tokens", n, &[]), 10.0, look.tertiary())))
        .child(div().flex_1())
        .children(changes);
    div().w_full().flex().items_center().gap(look.px(11.0)).child(mark).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(look.px(if status.is_some() { 5.0 } else { 4.0 }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(look.px(6.0))
                    .child(title)
                    .children(helper_badge(look, id, session, cx))
                    .child(clock(look, session, settings.then, cx)),
            )
            .children(status)
            .child(meta),
    )
}

/// One session's card, filling the box the list gives it.
fn session_card(
    look: &Look,
    fit: Fit,
    id: &str,
    session: &Session,
    settings: &AgentsSettings,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let radius = look.px(look.theme.corners(ROW_RADIUS));
    let head = if fit.compact {
        compact(look, id, session, settings, fit.ring, window, cx)
    } else {
        full(look, id, session, settings, fit.ring, true, window, cx)
    };
    let id = ElementId::from(SharedString::from(id.to_string()));
    let card = div()
        .id(id.clone())
        .relative()
        .size_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(look.px(REQUEST_GAP))
        .p(look.px(fit.pad))
        .rounded(radius)
        .border_1();
    if let Some(request) = &session.request {
        let command = settings.show_command.then(|| {
            ui::terminal(look, &ui::wrap(&request.text, fit.columns, fit.lines), COMMAND_SIZE)
                .id("command")
                .tooltip(Tooltip::text(request.text.clone()))
        });
        let head = head.flex_none().h(look.px(fit.asking));
        return card
            .bg(ui::color(ui::WAITING).opacity(0.08))
            .border_color(ui::color(ui::WAITING).opacity(0.4))
            .child(head)
            .children(command)
            .children(actions(look, session, &key_of("agents-desktop", session), window, cx))
            .into_any_element();
    }
    let card = card.bg(look.card()).border_color(look.ink(0.07)).child(head.h_full());
    if !settings.open_on_click {
        return card.into_any_element();
    }
    let focus = focus_handle(&id, window, cx);
    let ring = focus_visible(&focus, window);
    let (owned, by_key) = (session.clone(), session.clone());
    card.track_focus(&focus)
        .key_context(CONTEXT)
        .role(Role::Button)
        .aria_label(SharedString::from(format!("{} · {}", session.title, t(cx, "widgets.agents.open"))))
        .cursor_pointer()
        .on_click(move |_, _, cx| feed::open(&owned, cx))
        .on_action(move |_: &Activate, _, cx| feed::open(&by_key, cx))
        .veiled(SharedString::from(format!("{id}")), radius, &look.theme)
        .when(ring, |el| el.child(focus_ring(&look.theme, radius, -3.0)))
        .into_any_element()
}

/// A session and its box in the list, unscaled px.
#[derive(Clone)]
struct Placed {
    session: Session,
    top: f32,
    height: f32,
}

fn list_height(fit: Fit, sessions: &[Session], show_command: bool) -> f32 {
    let cards: f32 = sessions.iter().map(|s| fit.height(s, show_command) + fit.gap).sum();
    (cards - fit.gap).max(0.0)
}

/// Height of the fade at the end of a list that goes on below; the list ends with as much room, so
/// its last card is clear of it.
const END_FADE: f32 = 18.0;

/// Fades the end of the list into the card, whose colour is taken at `at` (0 top, 1 bottom).
fn end_fade(look: &Look, at: f32) -> Div {
    let tokens = look.theme.tokens();
    let sheen = &tokens.gradients.card;
    // The card is a see-through gradient over the solid colour of the widget's window.
    let under = hsla(tokens.colors.card_solid).blend(hsla(sheen.bottom().mix(at, sheen.top())));
    div().absolute().left_0().right_0().bottom_0().h(look.px(END_FADE)).bg(linear_gradient(
        180.,
        linear_color_stop(under.opacity(0.0), 0.0),
        linear_color_stop(under, 1.0),
    ))
}

/// The sessions one under another. Cards come and go fading, and slide when one above them grows,
/// leaves or takes another place.
fn list(
    look: &Look,
    fit: Fit,
    sessions: Vec<Session>,
    settings: &AgentsSettings,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let mut top = 0.0;
    let placed = sessions.into_iter().map(|session| {
        let height = fit.height(&session, settings.show_command);
        let item = Placed { top, height, session };
        top += height + fit.gap;
        (key_of("agents-desktop", &item.session), item)
    });
    let placed: Vec<_> = placed.collect();
    let data = Transition::data(cx);
    let total = animate("agents-desktop-height", (top - fit.gap).max(0.0), data, window, cx);
    let mut out = div().relative().w_full().h(look.px(total));
    for row in motion::rows("agents-desktop-rows", placed, window, cx) {
        let Placed { session, top, height } = row.item;
        let id = key_of("agents-desktop", &session);
        let mut at = |name: &str, target: f32| {
            animate(ElementId::from(SharedString::from(format!("{id}:{name}"))), target, data, window, cx)
        };
        let (top, height) = (at("top", top), at("height", height));
        out = out.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(look.px(top + 6.0 * (1.0 - row.opacity)))
                .h(look.px(height))
                .opacity(row.opacity)
                .child(session_card(look, fit, &id, &session, settings, window, cx)),
        );
    }
    out
}

/// A count of the header, dimmed at zero or (`small`) folded away. A new figure fades in.
fn stat(look: &Look, state: State, value: usize, small: bool, window: &mut Window, cx: &mut App) -> Div {
    let (name, glyph) = match state {
        State::Working => ("working", None),
        State::Waiting => ("waiting", Some(("handshake", ui::WAITING))),
        State::Done => ("done", Some(("check", ui::DONE))),
    };
    let shown = swap(ElementId::from(SharedString::from(format!("agents-count:{name}"))), value, value, window, cx);
    let lit = animate(
        ElementId::from(SharedString::from(format!("agents-lit:{name}"))),
        if value > 0 { 1.0 } else { 0.35 },
        Transition::hover(cx),
        window,
        cx,
    );
    let mark = match glyph {
        Some((glyph, tint)) => ui::icon(look, glyph, 14.0, ui::color(tint)),
        None => ui::working_mark(look, 13.0).into_any_element(),
    };
    let figure = shown.value.to_string();
    let width = 18.0 + 8.0 * figure.len() as f32;
    let stat = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(look.px(4.0))
        .child(mark)
        .child(look.text(figure, 12.0, look.primary()).font_weight(FontWeight::BOLD).opacity(shown.opacity));
    if !small {
        return stat.opacity(lit);
    }
    let open = ((lit - 0.35) / 0.65).clamp(0.0, 1.0);
    // The header's own gap goes with it.
    stat.w(look.px(width * open)).ml(look.px(-8.0 * (1.0 - open))).overflow_hidden().opacity(open)
}

/// The header: agents, "4 sessions", and working / waiting / done counts.
pub fn header(look: &Look, small: bool, window: &mut Window, cx: &mut App) -> Div {
    let (counts, mut agents) = feed::sessions(cx).map(|s| (s.counts(), s.agents())).unwrap_or_default();
    let (working, waiting, done) = counts;
    if agents.is_empty() {
        agents = feed::enabled(cx);
    }
    let total = plural(cx, "widgets.agents.sessions", (working + waiting + done) as u64, &[]);
    let stats = [(State::Working, working), (State::Waiting, waiting), (State::Done, done)]
        .map(|(state, value)| stat(look, state, value, small, window, cx));
    let (mark, size) = if small { (22.0, 13.0) } else { (28.0, 15.0) };
    div()
        .flex_none()
        .h(look.px(if small { 26.0 } else { 34.0 }))
        .flex()
        .items_center()
        .gap(look.px(if small { 8.0 } else { 10.0 }))
        .child(ui::agents_stack(look, &agents, mark))
        .child(look.line(total, size, look.primary()).flex_1().font_weight(FontWeight::BOLD))
        .children(stats)
}

/// Said when the hooks of the agents cannot reach this Zuno; it goes away when they can.
fn notice(look: &Look, window: &mut Window, cx: &mut App) -> Option<Div> {
    let failed = feed::pipe_failed(cx);
    let shown = animate("agents-notice", if failed { 1.0 } else { 0.0 }, Transition::data(cx), window, cx);
    if shown <= 0.0 {
        return None;
    }
    let tint = ui::waiting_text(look);
    Some(
        div()
            .flex_none()
            .h(look.px(24.0 * shown))
            .opacity(shown)
            .overflow_hidden()
            .rounded(look.px(look.theme.corners(6.0)))
            .bg(ui::color(ui::WAITING).opacity(0.1))
            .px(look.px(8.0))
            .flex()
            .items_center()
            .gap(look.px(6.0))
            .child(ui::icon(look, "destructive", 13.0, tint))
            .child(look.line(t(cx, "widgets.agents.notice.pipe"), 11.0, tint)),
    )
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
    let small = size == WidgetSize::Small;
    let scale = if small { 1.0 } else { size.width_for(WidgetKind::Agents) / DESIGN_WIDTH };
    let look = Look::scaled(zuno_ui::Theme::for_window(window, cx).clone(), scale);
    let (fit, pad) = if small { (Fit::SMALL, 12.0) } else { (Fit::FULL, 14.0) };
    let theme = &look.theme;
    let c = &theme.tokens().colors;
    let radius = theme.px(theme.corners(crate::widgets::own_radius(WidgetKind::Agents, size)));
    let sessions: Vec<Session> = feed::sessions(cx)
        .map(|s| ui::listed(s, settings.group_by_project).into_iter().cloned().collect())
        .unwrap_or_default();
    let idle = sessions.is_empty();
    let empty = animate("agents-desktop-empty", if idle { 1.0 } else { 0.0 }, Transition::enter(cx), window, cx);
    let header = header(&look, small, window, cx);
    let notice = notice(&look, window, cx);
    let content = list_height(fit, &sessions, settings.show_command);
    let list = list(&look, fit, sessions, settings, window, cx);
    let card_h = size.height_for(WidgetKind::Agents) / scale;
    let room = card_h - 2.0 * pad - if small { 34.0 } else { 44.0 };
    let fade =
        animate("agents-desktop-fade", if content > room { 1.0 } else { 0.0 }, Transition::enter(cx), window, cx);
    // The bar sits in the card's margin.
    let edge = look.px(pad);
    let body = div()
        .relative()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            ScrollArea::new("agents-desktop-scroll")
                .flex_1()
                .min_h_0()
                .mr(-edge)
                .child(div().w_full().min_w_0().pr(edge).pb(look.px(END_FADE * fade)).child(list)),
        )
        .when(fade > 0.0, |el| el.child(end_fade(&look, 1.0 - pad / card_h).opacity(fade)))
        .when(empty > 0.0, |el| {
            el.child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(empty)
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(look.px(10.0))
                    .child(ui::idle_ring(&look, Agent::Claude, if small { 56.0 } else { 72.0 }))
                    .child(look.text(t(cx, "widgets.agents.empty"), 12.0, look.tertiary())),
            )
        });
    let key = on_menu.clone();
    div()
        .id("agents-desktop-card")
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(look.px(if small { 8.0 } else { 10.0 }))
        .p(edge)
        .rounded(radius)
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(vec![theme.ring(c.card_stroke)])
        .text_color(hsla(c.text_primary))
        .child(header)
        .children(notice)
        .child(body)
        .when(ring, |el| el.child(focus_ring(theme, radius, -3.0)))
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            on_menu(e.position, window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| key(window.mouse_position(), window, cx))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use zuno_core::{
        agents::{protocol::HookEvent, sessions::Sessions},
        widgets::agents::Category,
    };

    use super::*;

    #[test]
    fn cards_only_grow_for_a_request() {
        let mut sessions = Sessions::default();
        let event = |id: &str, command: &str| HookEvent {
            session_id: id.into(),
            tool_name: "Bash".into(),
            tool_input: [("command", command)].into_iter().collect(),
            ..HookEvent::default()
        };
        sessions.entry(Agent::Claude, "a", "/w/site", 1).set_title("A title of any length");
        sessions.entry(Agent::Claude, "b", "/w/site", 1);
        for id in ["one", "many"] {
            let command = if id == "one" { "ls" } else { "a\nb\nc\nd\ne" };
            sessions.ask(Agent::Claude, &event(id, command), Category::OtherCommands, &[], 60, 1);
        }
        let height = |id: &str, fit: Fit, command| fit.height(sessions.get(Agent::Claude, id).unwrap(), command);
        assert_eq!(height("a", Fit::FULL, true), height("b", Fit::FULL, false));
        assert!(height("one", Fit::FULL, true) < height("many", Fit::FULL, true));
        assert_eq!(height("one", Fit::FULL, false), height("many", Fit::FULL, false));
        // Small shows less of the command; a request and another session fit in it.
        let body = 260.0 - 24.0 - 26.0 - 8.0;
        assert!(height("many", Fit::SMALL, true) + Fit::SMALL.gap + height("a", Fit::SMALL, true) <= body);
    }
}

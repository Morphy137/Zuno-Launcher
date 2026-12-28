//! The panel card at its three heights, the folded panel's 48 × 48 icon and its hint.
//!
//! Small is one row: the only session in three lines, or a ring per session. Medium puts the most
//! urgent one over a tray with the others (or with the figures of the only one), and Large lists
//! them. A request takes the first place at any size, with its two answers. When nothing goes on,
//! the last sessions that ended take their place, with how long ago they did.

use zuno_core::{
    agents::{
        Agent,
        sessions::{Session, State},
    },
    widgets::{AgentsSettings, WidgetKind, WidgetSize, agents::model_label},
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
    relative,
};
use zuno_ui::{
    actions::{Activate, CONTEXT, ShowContextMenu},
    components::Tooltip,
    i18n::{plural, t},
    motion::{self, Transition, animate},
    style::{Feedback as _, Numeric as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    card, feed,
    ui::{self, Look, OnMenu},
};
use crate::{
    app::{HubRequest, Input, Inputs},
    state::Store,
};

const PAD: f32 = 12.0;
/// Rings side by side; more sessions than these share the last one.
const RINGS: usize = 4;
/// The tray under the main session, and the space over it.
const TRAY_H: f32 = 78.0;
const GAP: f32 = 10.0;
/// The list of the Large card: its header, its rows and the space between them.
const HEADER_H: f32 = 26.0;
const ROW_GAP: f32 = 6.0;
const ROWS: usize = 4;

/// What the card is about; another one fades in.
#[derive(Clone, Copy, PartialEq)]
enum Shows {
    /// The request with this id.
    Ask(u64),
    /// Sessions going on, and whether it is only one (or two, which say more).
    Live(usize),
    /// The last ones that ended.
    Recent(usize),
    Nothing,
}

/// The sessions the card draws, the most urgent first.
fn listing(settings: &AgentsSettings, cx: &App) -> (Shows, Vec<Session>) {
    let Some(sessions) = feed::sessions(cx) else { return (Shows::Nothing, Vec::new()) };
    if let Some((asking, request)) = sessions.first_request() {
        let id = request.id;
        // The one that asks first, whatever its project.
        let mut list = vec![asking.clone()];
        let others = ui::listed(sessions, settings.group_by_project).into_iter();
        list.extend(others.filter(|s| s.key() != asking.key()).cloned());
        return (Shows::Ask(id), list);
    }
    let live: Vec<Session> = ui::listed(sessions, settings.group_by_project).into_iter().cloned().collect();
    if !live.is_empty() {
        return (Shows::Live(live.len().min(3)), live);
    }
    let recent = feed::recent(cx);
    if recent.is_empty() { (Shows::Nothing, recent) } else { (Shows::Recent(recent.len().min(3)), recent) }
}

pub fn panel_card(size: WidgetSize, on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    let focus = focus_handle(&ElementId::from("agents-panel-card"), window, cx);
    let ring = focus_visible(&focus, window);
    let look = Look::new(cx);
    let settings = Store::of(cx).config.agents().cloned().unwrap_or_default();
    let (shows, sessions) = listing(&settings, cx);
    // Medium and Large keep their first part while the others come and go.
    let key = match shows {
        Shows::Live(_) if size != WidgetSize::Small => Shows::Live(0),
        Shows::Recent(_) if size != WidgetSize::Small => Shows::Recent(0),
        shows => shows,
    };
    // Each size has its own: another size already fades in whole.
    let id = ElementId::from(("agents-panel-shows", size as usize));
    let shown = motion::swap(id, key, (shows, sessions), window, cx);
    let (shows, sessions) = &shown.value;
    let card = Card { look: &look, settings: &settings, sessions, asks: matches!(shows, Shows::Ask(_)) };
    let content = match (size, shows) {
        (_, Shows::Nothing) => blank(&look, size, &settings, window, cx),
        (WidgetSize::Small, _) => card.small(window, cx),
        (WidgetSize::Medium, _) => card.medium(window, cx),
        (WidgetSize::Large, _) => card.large(window, cx),
    };
    let theme = &look.theme;
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    let radius = look.px(theme.corners(8.0));
    let menu = on_menu.clone();
    div()
        .id("agents-panel-card")
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .size_full()
        .min_w_0()
        .overflow_hidden()
        .p(look.px(PAD))
        .rounded(radius)
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .text_color(hsla(c.text_primary))
        .child(content.size_full().opacity(shown.opacity))
        .children(notice(&look, cx))
        .when(ring, |el| el.child(focus_ring(theme, radius, -2.0)))
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            on_menu(e.position, window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| menu(window.mouse_position(), window, cx))
        .into_any_element()
}

/// The hooks of the agents cannot reach this Zuno.
fn notice(look: &Look, cx: &App) -> Option<impl IntoElement> {
    feed::pipe_failed(cx).then(|| {
        div()
            .id("agents-panel-notice")
            .absolute()
            .top(look.px(5.0))
            .right(look.px(5.0))
            .child(ui::icon(look, "destructive", 12.0, ui::waiting_text(look)))
            .tooltip(Tooltip::text(t(cx, "widgets.agents.notice.pipe")))
    })
}

/// Makes `el` open `session`, when the settings want a click to.
fn opens(look: &Look, id: &str, session: &Session, el: Div, on: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let key = ElementId::from(SharedString::from(format!("{id}:open")));
    let name = SharedString::from(format!("{} · {}", session.title, ui::status(look, session, cx).2));
    let el = el.id(key.clone()).relative();
    if !on {
        return el.into_any_element();
    }
    let focus = focus_handle(&key, window, cx);
    let focused = focus_visible(&focus, window);
    let radius = look.px(look.theme.corners(7.0));
    let (click, by_key) = (session.clone(), session.clone());
    el.track_focus(&focus)
        .key_context(CONTEXT)
        .role(Role::Button)
        .aria_label(name)
        .rounded(radius)
        .pressable(&look.theme)
        .on_action(move |_: &Activate, _, cx| feed::open(&by_key, cx))
        .on_click(move |_, _, cx| feed::open(&click, cx))
        .when(focused, |el| el.child(focus_ring(&look.theme, radius, 1.0)))
        .into_any_element()
}

/// The key of a session's elements in the panel: it keeps its state wherever it moves.
fn key_of(session: &Session) -> String {
    format!("agents-panel:{}:{}", session.agent.name(), session.id)
}

struct Card<'a> {
    look: &'a Look,
    settings: &'a AgentsSettings,
    sessions: &'a [Session],
    asks: bool,
}

impl Card<'_> {
    fn small(&self, window: &mut Window, cx: &mut App) -> Div {
        match self.sessions {
            [first, others @ ..] if self.asks => self.asking_row(first, others.len(), window, cx),
            [only] => div().flex().items_center().child(self.lead(only, true, window, cx)),
            all => self.rings("agents-panel-rings", all, 40.0, window, cx),
        }
    }

    fn medium(&self, window: &mut Window, cx: &mut App) -> Div {
        let [first, others @ ..] = self.sessions else { return div() };
        if self.asks {
            return self.asking(first, others.len(), window, cx);
        }
        let top = self.main(first, others, window, cx);
        div().flex().flex_col().gap(self.look.px(GAP)).child(top).child(self.tray(first, others, window, cx))
    }

    /// The most urgent session over the tray; another one fades in.
    fn main(&self, first: &Session, others: &[Session], window: &mut Window, cx: &mut App) -> Div {
        let key = key_of(first);
        let shown = motion::swap("agents-panel-main", key, first.clone(), window, cx);
        let alone = others.is_empty();
        div().flex_1().min_h_0().flex().items_center().opacity(shown.opacity).child(self.lead(
            &shown.value,
            !alone,
            window,
            cx,
        ))
    }

    fn large(&self, window: &mut Window, cx: &mut App) -> Div {
        let look = self.look;
        match self.sessions {
            [first, others @ ..] if self.asks => div()
                .flex()
                .flex_col()
                .gap(look.px(GAP))
                .child(self.asking(first, 0, window, cx).flex_1().min_h_0())
                .child(self.tray(first, others, window, cx)),
            [only] => {
                let top = self.main(only, &[], window, cx).flex_none().h(look.px(60.0));
                div().flex().flex_col().gap(look.px(GAP)).child(top).child(self.work(only, cx)).child(self.tray(
                    only,
                    &[],
                    window,
                    cx,
                ))
            }
            all => div()
                .flex()
                .flex_col()
                .gap(look.px(8.0))
                .child(self.header(window, cx))
                .child(self.list(all, window, cx)),
        }
    }

    /// A session in three lines: title and time, what it does, then where and how much it changed.
    /// `whole` leaves nothing for the tray of figures to say.
    fn lead(&self, session: &Session, whole: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        let (mut settings, mut session) = (self.settings.clone(), session.clone());
        let id = key_of(&session);
        if !whole {
            settings.show_diff = false;
        }
        // Its room is for the project and the changes.
        let model = std::mem::take(&mut session.model);
        let row = card::full(self.look, &id, &session, &settings, 48.0, false, window, cx);
        session.model = model;
        opens(self.look, &id, &session, row, self.settings.open_on_click, window, cx)
    }

    /// Small's request: who asks, for what, the time left and the two answers.
    fn asking_row(&self, session: &Session, others: usize, window: &mut Window, cx: &mut App) -> Div {
        let look = self.look;
        let id = key_of(session);
        let edge = look.card();
        let text = session.request.as_ref().map(|r| (r.headline(), r.text.clone())).unwrap_or_default();
        let ring =
            div().flex_none().relative().child(ui::ring(look, &id, session, 48.0, window, cx)).when(others > 0, |el| {
                let count = ui::count(look, others + 1, edge, 15.0);
                el.child(div().absolute().left(look.px(-4.0)).top(look.px(-4.0)).child(count))
            });
        let command = div()
            .id(ElementId::from(SharedString::from(format!("{id}:command"))))
            .flex_1()
            .min_w_0()
            .child(look.mono(text.0, 11.0, look.primary()))
            .tooltip(Tooltip::text(text.1));
        div().flex().items_center().gap(look.px(12.0)).child(ring).child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(look.px(9.0))
                .child(div().flex().items_center().gap(look.px(8.0)).child(command).child(card::clock(
                    look,
                    session,
                    self.settings.then,
                    cx,
                )))
                .children(card::answers(look, session, &id, true, window, cx)),
        )
    }

    /// A request with room: who asks (and how many `others` wait their turn), every line of it that
    /// fits and the two answers.
    fn asking(&self, session: &Session, others: usize, window: &mut Window, cx: &mut App) -> Div {
        const LINES: usize = 3;
        const COLUMNS: usize = 27;
        let look = self.look;
        let id = key_of(session);
        let text = session.request.as_ref().map(|r| r.text.clone()).unwrap_or_default();
        let head = card::compact(look, &id, session, self.settings, 34.0, window, cx);
        let block = ui::terminal(look, &ui::wrap(&text, COLUMNS, LINES), 11.0);
        let head = head.flex_none().relative().when(others > 0, |el| {
            let count = ui::count(look, others + 1, look.card(), 14.0);
            el.child(div().absolute().left(look.px(-4.0)).top(look.px(-4.0)).child(count))
        });
        div()
            .flex()
            .flex_col()
            .gap(look.px(8.0))
            .child(head)
            .child(block.flex_1().min_h_0().justify_center().id("command").tooltip(Tooltip::text(text)))
            .children(card::answers(look, session, &id, false, window, cx))
    }

    /// Under the main session: the others, or the figures of the only one.
    fn tray(&self, first: &Session, others: &[Session], window: &mut Window, cx: &mut App) -> Div {
        let look = self.look;
        let alone = others.is_empty().then(|| key_of(first));
        let key = (alone, others.len().min(3));
        let shown = motion::swap("agents-panel-tray", key, (first.clone(), others.to_vec()), window, cx);
        let (first, others) = shown.value;
        let content = if others.is_empty() {
            self.figures(&first, window, cx)
        } else {
            self.rings("agents-panel-others", &others, 34.0, window, cx)
        };
        div()
            .flex_none()
            .w_full()
            .h(look.px(TRAY_H))
            .px(look.px(if others.is_empty() { 12.0 } else { 4.0 }))
            .py(look.px(10.0))
            .rounded(look.px(look.theme.corners(8.0)))
            .bg(look.ink(0.045))
            .child(content.size_full().opacity(shown.opacity))
    }

    /// Lines added against removed, then files, model and tokens.
    fn figures(&self, session: &Session, window: &mut Window, cx: &mut App) -> Div {
        let look = self.look;
        let id = key_of(session);
        let figure = |glyph: &str, value: String, name: SharedString| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(look.px(7.0))
                .child(ui::icon(look, glyph, 16.0, look.tertiary()))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(look.line(value, 12.0, look.primary()).numeric().font_weight(look.semibold()))
                        .child(look.line(name, 9.0, look.tertiary())),
                )
        };
        let mut figures = Vec::new();
        if !session.files.is_empty() {
            let count = session.files.len();
            figures.push(figure("files", count.to_string(), t(cx, "widgets.agents.figure.files")));
        }
        let model = model_label(&session.model);
        if !model.is_empty() {
            figures.push(figure("console", model, t(cx, "widgets.agents.figure.model")));
        }
        if let Some(tokens) = session.tokens.filter(|n| *n > 0 && (self.settings.show_tokens || figures.len() < 2)) {
            figures.push(figure("otherCommands", ui::tokens(tokens), t(cx, "widgets.agents.figure.tokens")));
        }
        let bar = self.settings.show_diff.then(|| card::diff_bar(look, &id, session, window, cx)).flatten();
        let column = div().flex().flex_col().justify_around().children(bar);
        if figures.is_empty() {
            return column.items_center().child(look.line(ui::status(look, session, cx).2, 11.0, look.tertiary()));
        }
        column.child(div().w_full().flex().gap(look.px(8.0)).children(figures))
    }

    /// The last files the only session changed, or what it does, in the room of the Large card.
    fn work(&self, session: &Session, cx: &App) -> Div {
        const FILES: usize = 4;
        let look = self.look;
        let area = div().flex_1().min_h_0().w_full().flex().flex_col();
        if session.files.is_empty() || !self.settings.show_command {
            let (glyph, tint, text) = ui::status(look, session, cx);
            return area
                .items_center()
                .justify_center()
                .gap(look.px(8.0))
                .rounded(look.px(look.theme.corners(8.0)))
                .bg(look.ink(0.03))
                .child(ui::icon(look, glyph, 24.0, tint))
                .child(look.line(text, 11.0, look.secondary()).max_w_full().px(look.px(10.0)));
        }
        let hidden = session.files.len().saturating_sub(FILES);
        let rows = session.files.iter().take(FILES).enumerate().map(|(i, path)| {
            let path = path.replace('\\', "/");
            let (folder, name) = path.rsplit_once('/').map_or(("", path.as_str()), |(folder, name)| (folder, name));
            let folder = folder.rsplit('/').next().unwrap_or_default().to_string();
            div()
                .flex()
                .items_center()
                .gap(look.px(6.0))
                .child(ui::icon(look, "readFiles", 12.0, ui::agent_color(look, session.agent)))
                .child(look.line(name.to_string(), 11.0, look.primary()).flex_shrink_1())
                .child(look.line(folder, 10.0, look.tertiary()).flex_1())
                .when(hidden > 0 && i + 1 == FILES, |el| {
                    el.child(look.text(format!("+{hidden}"), 10.0, look.secondary()).font_weight(look.semibold()))
                })
        });
        area.justify_around().px(look.px(4.0)).children(rows)
    }

    /// The agents, how many sessions and their states.
    fn header(&self, window: &mut Window, cx: &mut App) -> Div {
        let look = self.look;
        if feed::sessions(cx).is_some_and(|s| !s.all().is_empty()) {
            return card::header(look, true, window, cx);
        }
        let mut agents: Vec<Agent> = self.sessions.iter().map(|s| s.agent).collect();
        agents.sort_unstable();
        agents.dedup();
        div()
            .flex_none()
            .h(look.px(HEADER_H))
            .flex()
            .items_center()
            .gap(look.px(8.0))
            .child(ui::agents_stack(look, &agents, 22.0))
            .child(
                look.line(t(cx, "widgets.agents.recent"), 13.0, look.primary()).flex_1().font_weight(FontWeight::BOLD),
            )
            .child(ui::icon(look, "clock", 14.0, look.tertiary()))
    }

    /// The sessions one under another, sharing the height: the fewer they are, the more each says.
    /// More than [`ROWS`] share the last place as rings.
    fn list(&self, all: &[Session], window: &mut Window, cx: &mut App) -> Div {
        let look = self.look;
        let room = WidgetSize::Large.panel_height() - 2.0 * PAD - HEADER_H - 8.0;
        let slots = all.len().clamp(2, ROWS);
        let listed = if all.len() > ROWS { ROWS - 1 } else { all.len() };
        let data = Transition::data(cx);
        let tall = (room - (slots - 1) as f32 * ROW_GAP) / slots as f32;
        let tall = animate("agents-panel-row", tall, data, window, cx);
        let step = tall + ROW_GAP;
        let items = all[..listed].iter().map(|s| (key_of(s), s.clone())).collect();
        let mut out = div().relative().w_full().flex_1().min_h_0();
        for row in motion::rows("agents-panel-list", items, window, cx) {
            out = out.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(look.px(row.place * step))
                    .h(look.px(tall))
                    .opacity(row.opacity)
                    .child(self.row(&row.item, tall, window, cx)),
            );
        }
        let rest = &all[listed..];
        let more = animate("agents-panel-rest", f32::from(u8::from(!rest.is_empty())), data, window, cx);
        if more > 0.0 {
            out = out.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(look.px(tall))
                    .opacity(more)
                    .child(self.strip(rest, window, cx)),
            );
        }
        out
    }

    /// A row of the list, with as many lines as `tall` holds.
    fn row(&self, session: &Session, tall: f32, window: &mut Window, cx: &mut App) -> AnyElement {
        let look = self.look;
        let id = key_of(session);
        let content = match tall {
            _ if tall < 62.0 => card::compact(look, &id, session, self.settings, 32.0, window, cx),
            _ if tall < 90.0 => card::full(look, &id, session, self.settings, 42.0, false, window, cx),
            _ => {
                let settings = AgentsSettings { show_diff: false, ..self.settings.clone() };
                let bar = self.settings.show_diff.then(|| card::diff_bar(look, &id, session, window, cx)).flatten();
                div()
                    .flex()
                    .flex_col()
                    .gap(look.px(9.0))
                    .child(card::full(look, &id, session, &settings, 46.0, false, window, cx))
                    .children(bar)
            }
        };
        let edge =
            (tall < 90.0 && self.settings.show_diff).then(|| card::diff_edge(look, &id, session, window, cx)).flatten();
        let boxed = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .flex()
            .flex_col()
            .justify_center()
            .px(look.px(8.0))
            .bg(look.ink(0.045))
            .rounded(look.px(look.theme.corners(7.0)))
            .child(content)
            .when_some(edge, |el, edge| {
                let side = look.px(8.0);
                el.pb(look.px(2.0)).child(edge.absolute().left(side).right(side).bottom_0())
            });
        opens(look, &id, session, boxed, self.settings.open_on_click, window, cx)
    }

    /// The sessions that found no row, as rings side by side.
    fn strip(&self, rest: &[Session], window: &mut Window, cx: &mut App) -> Div {
        const MAX: usize = 5;
        let look = self.look;
        let shown = if rest.len() > MAX { MAX - 1 } else { rest.len() };
        let mut row = div()
            .size_full()
            .flex()
            .items_center()
            .justify_around()
            .px(look.px(8.0))
            .rounded(look.px(look.theme.corners(7.0)))
            .bg(look.ink(0.045));
        for session in &rest[..shown] {
            let id = format!("{}:strip", key_of(session));
            let ring = div().child(ui::ring(look, &id, session, 30.0, window, cx));
            let name = SharedString::from(format!("{} · {}", session.title, ui::status(look, session, cx).2));
            let ring = opens(look, &id, session, ring, self.settings.open_on_click, window, cx);
            row = row.child(div().id(SharedString::from(format!("{id}:tip"))).child(ring).tooltip(Tooltip::text(name)));
        }
        row.when(rest.len() > shown, |el| el.child(self.more(&rest[shown..], 30.0)))
    }

    /// The ring of the sessions without one of their own.
    fn more(&self, rest: &[Session], size: f32) -> impl IntoElement {
        let look = self.look;
        let names = rest.iter().map(|s| s.title.clone()).collect::<Vec<_>>().join("\n");
        div()
            .id("agents-panel-more")
            .flex_none()
            .size(look.px(size))
            .rounded_full()
            .border_2()
            .border_color(look.ink(0.08))
            .bg(look.ink(0.05))
            .flex()
            .items_center()
            .justify_center()
            .child(look.text(format!("+{}", rest.len()), 11.0, look.secondary()).font_weight(FontWeight::BOLD))
            .tooltip(Tooltip::text(names))
    }

    /// The rings side by side, sharing the width, each sliding to its place when others come or go.
    /// One or two have room for words next to them; more have their project under them.
    fn rings(&self, id: &'static str, all: &[Session], ring: f32, window: &mut Window, cx: &mut App) -> Div {
        let look = self.look;
        let listed = if all.len() > RINGS { RINGS - 1 } else { all.len() };
        let count = all.len().min(RINGS);
        let columns = animate(id, count.max(1) as f32, Transition::data(cx), window, cx);
        let items = all[..listed].iter().map(|s| (key_of(s), s.clone())).collect();
        let cell = |place: f32, opacity: f32| {
            div()
                .absolute()
                .top_0()
                .h_full()
                .left(relative(place / columns))
                .w(relative(1.0 / columns))
                .px(look.px(2.0))
                .opacity(opacity)
        };
        let mut out = div().relative();
        for row in motion::rows(ElementId::from((id, 1usize)), items, window, cx) {
            let session = &row.item;
            let key = format!("{}:{id}", key_of(session));
            let content = match count {
                1 => div().size_full().flex().items_center().px(look.px(6.0)).child(card::compact(
                    look,
                    &key,
                    session,
                    self.settings,
                    ring + 4.0,
                    window,
                    cx,
                )),
                2 => self.beside(&key, session, ring, window, cx),
                _ => div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(look.px(6.0))
                    .child(ui::ring(look, &key, session, ring, window, cx))
                    .child(look.line(session.project.clone(), 10.0, look.secondary()).max_w_full()),
            };
            let name = SharedString::from(format!("{} · {}", session.title, ui::status(look, session, cx).2));
            let content = opens(look, &key, session, content, self.settings.open_on_click && !row.leaving, window, cx);
            let tip = div().id(SharedString::from(format!("{key}:tip"))).size_full().child(content);
            out = out.child(cell(row.place, row.opacity).child(tip.tooltip(Tooltip::text(name))));
        }
        if all.len() > listed {
            let more = div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(look.px(6.0))
                .child(self.more(&all[listed..], ring))
                .child(look.line(t(cx, "widgets.agents.more"), 10.0, look.tertiary()));
            out = out.child(cell(listed as f32, 1.0).child(more));
        }
        out
    }

    /// Half a row: the ring, the project, and the changes or the time.
    fn beside(&self, id: &str, session: &Session, ring: f32, window: &mut Window, cx: &mut App) -> Div {
        let look = self.look;
        let (glyph, tint, _) = ui::status(look, session, cx);
        let time = look.line(ui::when(session, cx), 10.0, look.tertiary());
        let changed = self.settings.show_diff && session.added + session.removed > 0;
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(look.px(8.0))
            .px(look.px(3.0))
            .child(ui::ring(look, id, session, ring, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(look.px(2.0))
                    .child(look.line(session.project.clone(), 11.0, look.primary()).font_weight(look.semibold()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(look.px(4.0))
                            .when(session.state != State::Done, |el| el.child(ui::icon(look, glyph, 11.0, tint)))
                            .child(time),
                    )
                    .when(changed && ring > 36.0, |el| {
                        el.child(ui::diff_text(look, session.added, session.removed, 9.0))
                    }),
            )
    }
}

/// No session, past or present: the agents Zuno follows, waiting, and the way to set them up.
fn blank(look: &Look, size: WidgetSize, settings: &AgentsSettings, window: &mut Window, cx: &mut App) -> Div {
    let agents = [
        (Agent::Claude, settings.claude),
        (Agent::Codex, settings.codex),
        (Agent::Antigravity, settings.antigravity),
        (Agent::OpenCode, settings.open_code),
        (Agent::Gemini, settings.gemini),
    ];
    let mut agents: Vec<Agent> = agents.into_iter().filter(|(_, on)| *on).map(|(agent, _)| agent).collect();
    if agents.is_empty() {
        agents.push(Agent::Claude);
    }
    let (ring, step): (f32, f32) = match size {
        WidgetSize::Small => (40.0, 26.0),
        WidgetSize::Medium => (48.0, 60.0),
        WidgetSize::Large => (56.0, 68.0),
    };
    let step = if agents.len() > 3 { step.min(52.0) } else { step };
    let width = ring + step * (agents.len() - 1) as f32;
    let mut marks = div().flex_none().relative().w(look.px(width)).h(look.px(ring));
    for (i, agent) in agents.into_iter().enumerate().rev() {
        let mark = div().rounded_full().bg(look.card()).child(ui::idle_ring(look, agent, ring));
        marks = marks.child(div().absolute().top_0().left(look.px(step * i as f32)).child(mark));
    }
    let text = look.text(t(cx, "widgets.agents.empty"), 12.0, look.secondary());
    let setup = t(cx, "widgets.agents.setup");
    let button = ui::button(
        look,
        "agents-panel-setup".into(),
        "open",
        ui::Tone::Plain,
        setup,
        |cx| cx.global::<Inputs>().send(Input::Hub(HubRequest::WidgetSettings(WidgetKind::Agents))),
        window,
        cx,
    );
    let row = div().flex().items_center().justify_center();
    if size == WidgetSize::Small {
        return row
            .gap(look.px(12.0))
            .child(marks)
            .child(div().flex_1().min_w_0().flex().flex_col().gap(look.px(6.0)).child(text).child(button));
    }
    row.flex_col()
        .gap(look.px(if size == WidgetSize::Large { 18.0 } else { 14.0 }))
        .child(marks)
        .child(text)
        .child(div().flex_none().flex().child(button))
}

/// The folded panel's live icon: the most urgent session's ring and the session count.
pub fn rail(window: &mut Window, cx: &mut App) -> AnyElement {
    let look = Look::new(cx);
    let tile = zuno_core::tokens::sizes::RAIL_TILE;
    let Some(first) = feed::sessions(cx).and_then(|s| s.most_urgent()).cloned() else {
        return ui::idle_ring(&look, Agent::Claude, tile).into_any_element();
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

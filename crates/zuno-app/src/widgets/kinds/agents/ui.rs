//! Drawing pieces shared by the surfaces. The design is drawn for Frost: text, tracks and cards
//! come from the theme; the state colours (waiting amber, done green, allow and deny) and the
//! terminal block are the widget's own, the same in every theme.

use zuno_core::agents::{
    Agent,
    rules::Doing,
    sessions::{Session, State},
    unix_now,
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, PathBuilder, PathStyle, Pixels, Role, SharedString, StatefulInteractiveElement as _,
    StrokeOptions, Styled as _, Window, canvas, div, point, prelude::FluentBuilder as _, px, rgb, svg,
};
use zuno_ui::{
    Theme,
    actions::{Activate, CONTEXT},
    components::Tooltip,
    i18n::{t, t_with},
    motion::{Transition, animate, swap},
    style::{Feedback as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

pub use crate::widgets::MenuAction as OnMenu;
use crate::{
    brand::{self, Brand},
    picture::Shape,
    state::Store,
};

pub const WAITING: u32 = 0xD97706;
pub const DONE: u32 = 0x16A34A;
pub const ALLOW: u32 = 0x16A34A;
pub const DENY: u32 = 0xDC2626;
/// Allow and Deny under or as text: dark or light enough to read.
const ALLOW_FILL: u32 = 0x15803D;
const DENY_ON_DARK: u32 = 0xF87171;
const ADDED_ON_DARK: u32 = 0x4ADE80;
pub const TERMINAL: u32 = 0x1B1F27;
pub const MONO: &str = "Cascadia Mono";

/// The theme at the scale of the surface being drawn.
#[derive(Clone)]
pub struct Look {
    pub theme: Theme,
    k: f32,
}

impl Look {
    pub fn new(cx: &App) -> Self {
        Self { theme: Theme::of(cx).clone(), k: 1.0 }
    }

    pub fn scaled(theme: Theme, k: f32) -> Self {
        Self { theme, k }
    }

    /// With another theme (the dock has its own).
    pub fn of(theme: Theme) -> Self {
        Self { theme, k: 1.0 }
    }

    pub fn px(&self, value: f32) -> Pixels {
        self.theme.px(value * self.k)
    }

    pub fn primary(&self) -> Hsla {
        hsla(self.theme.tokens().colors.text_primary)
    }

    pub fn secondary(&self) -> Hsla {
        hsla(self.theme.tokens().colors.text_secondary)
    }

    pub fn tertiary(&self) -> Hsla {
        hsla(self.theme.tokens().colors.text_tertiary)
    }

    /// A neutral wash of the text colour: tracks, chips, dividers.
    pub fn ink(&self, alpha: f32) -> Hsla {
        Hsla { a: alpha, ..self.primary() }
    }

    /// The solid card colour (session cards, the white inside the rings).
    pub fn card(&self) -> Hsla {
        hsla(self.theme.tokens().colors.card_solid)
    }

    pub fn semibold(&self) -> FontWeight {
        self.theme.semibold()
    }

    pub fn text(&self, text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        div()
            .whitespace_nowrap()
            .text_size(self.px(size))
            .line_height(self.px((size * 1.3).round()))
            .text_color(color)
            .child(text.into())
    }

    /// One line that ends in an ellipsis when it does not fit.
    pub fn line(&self, text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        self.text(text, size, color).min_w_0().overflow_hidden().text_ellipsis()
    }

    pub fn mono(&self, text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        self.line(text, size, color).font_family(MONO)
    }
}

pub fn color(value: u32) -> Hsla {
    rgb(value).into()
}

/// Amber text, readable on the card.
pub fn waiting_text(look: &Look) -> Hsla {
    color(if look.theme.is_dark() { 0xFBBF24 } else { 0xB45309 })
}

/// The agent's colour: its mark and its working arc.
pub fn agent_color(look: &Look, agent: Agent) -> Hsla {
    color(match agent {
        Agent::Claude => 0xD97757,
        Agent::Codex if look.theme.is_dark() => 0xC9CFDA,
        Agent::Codex => 0x141922,
        Agent::Gemini => 0x4285F4,
        Agent::OpenCode if look.theme.is_dark() => 0xA8AFBB,
        Agent::OpenCode => 0x4B5563,
    })
}

/// A glyph of `icons/agents/` in `color`.
pub fn icon(look: &Look, name: &str, size: f32, color: Hsla) -> AnyElement {
    svg()
        .flex_none()
        .path(zuno_core::icons::style_path(look.theme.tokens().icons, "agents", name))
        .size(look.px(size))
        .text_color(color)
        .into_any_element()
}

/// The agent's app icon (Claude, ChatGPT / Codex, Gemini) cut to `shape`.
pub fn agent_icon(look: &Look, agent: Agent, size: f32, shape: Shape) -> AnyElement {
    let brand = match agent {
        Agent::Claude => Brand::Claude,
        Agent::Codex => Brand::OpenAi,
        Agent::Gemini => Brand::Gemini,
        Agent::OpenCode => Brand::OpenCode,
    };
    brand::icon(brand, look.px(size), shape, &look.theme)
}

/// The agent's app icon in a circle.
pub fn agent_mark(look: &Look, agent: Agent, size: f32) -> AnyElement {
    agent_icon(look, agent, size, Shape::Circle)
}

/// A circle of `fraction` turns from the top, `width` thick, centred in `side`.
fn arc(side: Pixels, width: Pixels, from: f32, turns: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let (cx, cy) = (f32::from(center.x), f32::from(center.y));
            let w = f32::from(width);
            let radius = (f32::from(side) - w) / 2.0;
            let steps = (96.0 * turns).ceil().max(8.0) as usize;
            let points: Vec<_> = (0..=steps)
                .map(|i| {
                    let a = (from + 360.0 * turns * i as f32 / steps as f32).to_radians();
                    point(px(cx + radius * a.cos()), px(cy + radius * a.sin()))
                })
                .collect();
            let mut path = PathBuilder::fill()
                .with_style(PathStyle::Stroke(StrokeOptions { line_width: w, ..StrokeOptions::default() }));
            path.add_polygon(&points, turns >= 1.0);
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size(side)
}

/// A small round badge with a white edge, its corner on the ring.
fn badge(look: &Look, fill: Hsla, glyph: &str, at: f32, scale: f32) -> Div {
    let side = 20.0 * scale;
    div()
        .absolute()
        .left(look.px(at - 2.0 + (20.0 - side) / 2.0))
        .top(look.px(at - 2.0 + (20.0 - side) / 2.0))
        .size(look.px(side))
        .rounded_full()
        .bg(color(0xFFFFFF))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(look.px(16.0 * scale))
                .rounded_full()
                .bg(fill)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(look, glyph, 10.0 * scale, color(0xFFFFFF))),
        )
}

/// Subtle empty track ring around the centred agent mark when no session is active.
pub fn idle_ring(look: &Look, agent: Agent, size: f32) -> Div {
    let side = look.px(size);
    let width = look.px(size * 0.07);
    let inner = size * 0.625;
    div()
        .flex_none()
        .relative()
        .size(side)
        .flex()
        .items_center()
        .justify_center()
        .child(arc(side, width, -90.0, 1.0, look.ink(0.08)))
        .child(agent_mark(look, agent, inner))
}

/// The part of the ring a working session draws.
const WORKING_TURNS: f32 = 110.0 / 360.0;

/// The arc of a working session on its own.
pub fn working_mark(look: &Look, size: f32) -> Div {
    let (side, width) = (look.px(size), look.px(size * 0.16));
    let track = arc(side, width, -90.0, 1.0, look.ink(0.12));
    div().flex_none().relative().size(side).child(track).child(arc(
        side,
        width,
        -90.0,
        WORKING_TURNS,
        agent_color(look, Agent::Claude),
    ))
}

/// The session's ring around the agent's mark: working (an arc in the agent's colour), waiting
/// (amber with a hand, emptying as the time to answer runs out), done (green with a check) or
/// stopped before its end (grey with a cross).
pub fn ring(look: &Look, id: &str, session: &Session, size: f32, window: &mut Window, cx: &mut App) -> Div {
    let side = look.px(size);
    let width = look.px(size * 0.08);
    let inner = size * 0.7;
    let key = (session.state, session.interrupted);
    let shown = swap(ElementId::from(SharedString::from(format!("{id}:ring"))), key, key, window, cx);
    let turns = match (session.state, &session.request) {
        (State::Working, _) => WORKING_TURNS,
        (State::Waiting, Some(request)) => request.left(unix_now()) as f32 / request.wait.max(1) as f32,
        _ => 1.0,
    };
    // Counting down moves the arc a degree or two a second: too little to spend frames on.
    let counting = session.request.as_ref().is_some_and(|r| r.left(unix_now()) + 1 < i64::from(r.wait));
    let moving = if counting { Transition::INSTANT } else { Transition::data(cx) };
    let turns = animate(ElementId::from(SharedString::from(format!("{id}:turns"))), turns, moving, window, cx);
    let (tint, glyph) = match shown.value {
        (State::Working, _) => (agent_color(look, session.agent), None),
        (State::Waiting, _) => (color(WAITING), Some("handshake")),
        (State::Done, true) => (look.tertiary(), Some("close")),
        (State::Done, false) => (color(DONE), Some("tick")),
    };
    let scale = 0.6 + 0.4 * shown.opacity;
    div()
        .flex_none()
        .relative()
        .size(side)
        .child(arc(side, width, -90.0, 1.0, look.ink(0.08)))
        .when(turns > 0.0, |el| el.child(arc(side, width, -90.0, turns, tint.opacity(shown.opacity))))
        .child(
            div().absolute().left(look.px((size - inner) / 2.0)).top(look.px((size - inner) / 2.0)).child(agent_mark(
                look,
                session.agent,
                inner,
            )),
        )
        .children(glyph.map(|glyph| badge(look, tint, glyph, size - 14.0, scale).opacity(shown.opacity)))
}

/// The dark count bubble of the rail and the dock well.
pub fn count(look: &Look, count: usize, edge: Hsla, size: f32) -> Div {
    div()
        .h(look.px(size + 3.0))
        .min_w(look.px(size + 3.0))
        .px(look.px(2.0))
        .rounded_full()
        .bg(edge)
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .h(look.px(size))
                .min_w(look.px(size))
                .px(look.px(size * 0.3))
                .rounded_full()
                .bg(color(TERMINAL))
                .flex()
                .items_center()
                .justify_center()
                .child(look.text(count.to_string(), size * 0.6, color(0xFFFFFF)).font_weight(FontWeight::BOLD)),
        )
}

/// A grey pill with the project's folder.
pub fn project_chip(look: &Look, project: &str, size: f32) -> Div {
    div()
        .flex_none()
        .h(look.px(size + 8.0))
        .px(look.px(6.0))
        .flex()
        .items_center()
        .gap(look.px(3.0))
        .rounded_full()
        .bg(look.ink(0.04))
        .child(icon(look, "folder", size, look.tertiary()))
        .child(look.line(project.to_string(), size, look.secondary()))
}

/// Height of the terminal block for `lines` lines of `size` text.
pub fn terminal_height(size: f32, lines: usize) -> f32 {
    16.0 + (size * 1.3).round() * lines as f32 + 3.0 * lines.saturating_sub(1) as f32
}

/// `command` in lines of at most `columns` characters, broken between words, at most `max` of
/// them. What does not fit ends in an ellipsis. The flag tells the lines that start a command.
pub fn wrap(command: &str, columns: usize, max: usize) -> Vec<(bool, String)> {
    let mut lines: Vec<(bool, String)> = Vec::new();
    for source in command.lines().filter(|line| !line.trim().is_empty()) {
        lines.push((true, String::new()));
        for word in source.split_whitespace() {
            let mut word: Vec<char> = word.chars().collect();
            loop {
                let (_, line) = lines.last_mut().expect("pushed above");
                let used = line.chars().count();
                let gap = usize::from(used > 0);
                if used + gap + word.len() <= columns {
                    line.extend(std::iter::repeat_n(' ', gap).chain(word));
                    break;
                }
                if used == 0 {
                    line.extend(word.drain(..columns.max(1)));
                }
                lines.push((false, String::new()));
            }
        }
    }
    if lines.is_empty() {
        lines.push((true, String::new()));
    }
    if lines.len() > max {
        lines.truncate(max);
        if let Some((_, last)) = lines.last_mut() {
            while last.chars().count() + 1 > columns {
                last.pop();
            }
            last.push('…');
        }
    }
    lines
}

/// The command in the dark terminal block: program, words, then flags in their colours.
pub fn terminal(look: &Look, lines: &[(bool, String)], size: f32) -> Div {
    let mut block = div()
        .w_full()
        .flex_none()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(look.px(3.0))
        .py(look.px(8.0))
        .px(look.px(10.0))
        .rounded(look.px(6.0))
        .bg(color(TERMINAL))
        .font_family(MONO)
        .text_size(look.px(size))
        .line_height(look.px((size * 1.3).round()));
    let mut flags = false;
    for (first, line) in lines {
        flags &= !first;
        let prompt = if *first { "$\u{a0}" } else { "\u{a0}\u{a0}" };
        let mut row = div()
            .flex()
            .flex_none()
            .whitespace_nowrap()
            .min_w_0()
            .overflow_hidden()
            .child(div().text_color(color(0x8A92A0)).child(prompt));
        for (i, word) in line.split(' ').enumerate() {
            flags |= word.starts_with('-');
            let tint = match i {
                0 if *first => 0xF0A577,
                _ if flags => 0x9CDCFE,
                _ => 0xE6E9EF,
            };
            row = row.child(div().text_color(color(tint)).child(format!("{word}\u{a0}")));
        }
        block = block.child(row);
    }
    block
}

/// `148`, `1.2k`, `48k`: a count of lines in four characters at most.
fn lines(count: u32) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..10_000 => format!("{}.{}k", count / 1000, count % 1000 / 100),
        _ => format!("{}k", count / 1000),
    }
}

/// `+214 −58` in green and red.
/// Empty while nothing changed.
pub fn diff_text(look: &Look, added: u32, removed: u32, size: f32) -> Div {
    if added == 0 && removed == 0 {
        return div();
    }
    let (added, removed) = diff_ends(look, added, removed, size);
    div().flex_none().flex().gap(look.px(size * 0.6)).child(added).child(removed)
}

/// `+214` in green and `−58` in red.
pub fn diff_ends(look: &Look, added: u32, removed: u32, size: f32) -> (Div, Div) {
    let (plus, minus) = if look.theme.is_dark() { (ADDED_ON_DARK, DENY_ON_DARK) } else { (ALLOW, DENY) };
    let part = |text: String, tint: u32| look.text(text, size, color(tint)).flex_none().font_family(MONO);
    (part(format!("+{}", lines(added)), plus), part(format!("−{}", lines(removed)), minus))
}

/// `950`, `48K`, `1.2M`: a count of tokens in four characters at most.
pub fn tokens(count: u64) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..999_500 => format!("{:.0}K", count as f64 / 1e3),
        999_500..9_950_000 => format!("{:.1}M", count as f64 / 1e6),
        _ => format!("{:.0}M", count as f64 / 1e6),
    }
}

pub fn doing_glyph(doing: Doing) -> &'static str {
    match doing {
        Doing::Command | Doing::Other => "console",
        Doing::Edit => "pen",
        Doing::Read => "files",
        Doing::Search => "search",
        Doing::Web => "network",
    }
}

/// "Editing docs/decisions.md", "Running cargo test…".
pub fn doing_text(doing: Doing, text: &str, cx: &App) -> SharedString {
    let key = match doing {
        Doing::Command => "widgets.agents.doing.command",
        Doing::Edit => "widgets.agents.doing.edit",
        Doing::Read => "widgets.agents.doing.read",
        Doing::Search => "widgets.agents.doing.search",
        Doing::Web => "widgets.agents.doing.web",
        Doing::Other => "widgets.agents.doing.other",
    };
    t_with(cx, key, &[("text", &text)])
}

/// How a session's turn ended.
fn end_label(session: &Session, cx: &App) -> SharedString {
    t(cx, if session.interrupted { "widgets.agents.interrupted" } else { "widgets.agents.finished" })
}

/// The glyph, its colour and the text of what a session does now.
pub fn status(look: &Look, session: &Session, cx: &App) -> (&'static str, Hsla, SharedString) {
    match (session.state, &session.doing, &session.request) {
        (State::Done, ..) if session.interrupted => ("close", look.tertiary(), end_label(session, cx)),
        (State::Done, ..) => ("check", color(DONE), end_label(session, cx)),
        (State::Waiting, _, Some(request)) => ("handshake", color(WAITING), request.headline().into()),
        (State::Waiting, ..) => ("handshake", color(WAITING), t(cx, "widgets.agents.waitingTerminal")),
        (_, Some((doing, text)), _) if !text.is_empty() => {
            (doing_glyph(*doing), agent_color(look, session.agent), doing_text(*doing, text, cx))
        }
        _ => ("clock", look.tertiary(), t(cx, "widgets.agents.thinking")),
    }
}

/// The session's current line. A new one fades in over the old.
pub fn status_line(
    look: &Look,
    id: &str,
    session: &Session,
    size: f32,
    show_command: bool,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let (glyph, tint, text) = match status(look, session, cx) {
        (glyph, tint, _) if session.state == State::Working && !show_command => {
            (glyph, tint, t(cx, "widgets.agents.working"))
        }
        status => status,
    };
    let id = ElementId::from(SharedString::from(format!("{id}:status")));
    let shown = swap(id, text.clone(), (glyph, tint, text), window, cx);
    let (glyph, tint, text) = shown.value;
    div()
        .flex()
        .items_center()
        .gap(look.px(5.0))
        .min_w_0()
        .opacity(shown.opacity)
        .child(icon(look, glyph, size + 1.0, tint))
        .child(if session.state == State::Working {
            look.mono(text, size, look.secondary())
        } else {
            look.line(text, size, look.secondary())
        })
}

/// "2 min": how long the turn has been going, or took.
fn elapsed(session: &Session, cx: &App) -> SharedString {
    span(session.elapsed(unix_now()), cx)
}

/// How long the turn has been going, or took; of a session that ended a while ago, since when.
pub fn when(session: &Session, cx: &App) -> SharedString {
    let keep = Store::of(cx).config.agents().map_or(0, |s| i64::from(s.keep_minutes) * 60);
    let ended = session.finished.map(|at| unix_now() - at).filter(|ago| *ago >= keep.max(60));
    match ended {
        Some(ago) => t_with(cx, "widgets.agents.ago", &[("time", &span(ago, cx))]),
        None => elapsed(session, cx),
    }
}

fn span(seconds: i64, cx: &App) -> SharedString {
    let minutes = (seconds / 60) as u64;
    match minutes {
        0 => t(cx, "widgets.agents.underMinute"),
        1..60 => t_with(cx, "widgets.agents.minutes", &[("count", &minutes)]),
        _ => t_with(cx, "widgets.agents.hours", &[("count", &(minutes / 60))]),
    }
}

/// "1:24": the time left to answer.
pub fn time_left(session: &Session) -> Option<SharedString> {
    let left = session.request.as_ref()?.left(unix_now());
    Some(format!("{}:{:02}", left / 60, left % 60).into())
}

/// The agents' app icons in overlapping circles, as the desktop card's header shows them.
pub fn agents_stack(look: &Look, agents: &[Agent], size: f32) -> Div {
    let offset = size * 0.73;
    let width = size + offset * agents.len().saturating_sub(1) as f32;
    let mut out = div().flex_none().relative().w(look.px(width + 2.0)).h(look.px(size));
    let edge = look.card();
    for (i, &agent) in agents.iter().enumerate().rev() {
        out = out.child(
            div()
                .absolute()
                .left(look.px(offset * i as f32 - 2.5))
                .top(look.px(-2.5))
                .size(look.px(size + 5.0))
                .rounded_full()
                .bg(edge)
                .flex()
                .items_center()
                .justify_center()
                .child(agent_mark(look, agent, size)),
        );
    }
    out
}

/// The sessions a surface lists, most urgent first; with "group by project" the sessions of a
/// project stay together, the group of the most urgent first.
pub fn listed(sessions: &zuno_core::agents::sessions::Sessions, group: bool) -> Vec<&Session> {
    let ordered = sessions.ordered();
    if !group {
        return ordered;
    }
    let mut projects: Vec<&str> = Vec::new();
    for s in &ordered {
        if !projects.contains(&s.project.as_str()) {
            projects.push(&s.project);
        }
    }
    projects.iter().flat_map(|p| ordered.iter().copied().filter(move |s| s.project == *p)).collect()
}

/// How a request button looks.
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    /// Filled: the answer that lets the agent go on.
    Allow,
    Deny,
    /// A bare glyph.
    Quiet,
    /// A neutral pill as wide as its words.
    Plain,
}

/// Height of the request buttons.
pub const BUTTON_H: f32 = 28.0;

/// A request button. With a label it takes its share of the row, without its glyph where only the
/// words fit (an empty `glyph`); the quiet ones are squares. It
/// answers the pointer, Enter and Space, and says its name to screen readers.
#[allow(clippy::too_many_arguments)]
pub fn button(
    look: &Look,
    id: String,
    glyph: &str,
    tone: Tone,
    label: SharedString,
    action: impl Fn(&mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = ElementId::from(SharedString::from(id));
    let focus = focus_handle(&id, window, cx);
    let ring = focus_visible(&focus, window);
    let radius = look.px(look.theme.corners(7.0));
    let key = action.clone();
    let base = div()
        .id(id)
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .role(Role::Button)
        .aria_label(label.clone())
        .h(look.px(BUTTON_H))
        .rounded(radius)
        .flex()
        .items_center()
        .justify_center()
        .gap(look.px(5.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            action(cx)
        })
        .on_action(move |_: &Activate, _, cx| {
            cx.stop_propagation();
            key(cx)
        });
    let text = |tint: Hsla| look.line(label.clone(), 12.0, tint).font_weight(look.semibold());
    let mark = |tint: Hsla| (!glyph.is_empty()).then(|| icon(look, glyph, 13.0, tint));
    let filled =
        |el: zuno_shell::gpui::Stateful<Div>, fill: Hsla| el.flex_1().min_w_0().px(look.px(2.0)).bg(fill).dimming();
    match tone {
        Tone::Allow => filled(base, color(ALLOW_FILL)).children(mark(color(0xFFFFFF))).child(text(color(0xFFFFFF))),
        Tone::Deny => {
            let tint = if look.theme.is_dark() { color(DENY_ON_DARK) } else { color(DENY) };
            filled(base, tint.opacity(0.12)).children(mark(tint)).child(text(tint))
        }
        Tone::Quiet => base
            .flex_none()
            .w(look.px(BUTTON_H))
            .pressable(&look.theme)
            .child(icon(look, glyph, 15.0, look.secondary()))
            .tooltip(Tooltip::text(label.clone())),
        Tone::Plain => base
            .flex_none()
            .h(look.px(26.0))
            .px(look.px(12.0))
            .bg(look.ink(0.07))
            .dimming()
            .child(look.text(label.clone(), 11.0, look.primary()).font_weight(look.semibold())),
    }
    .when(ring, |el| el.child(focus_ring(&look.theme, radius, 0.0)))
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_counts_take_four_characters_at_most() {
        assert_eq!([7, 999, 1_000, 9_960, 48_200].map(lines), ["7", "999", "1.0k", "9.9k", "48k"]);
    }

    #[test]
    fn token_counts_take_four_characters_at_most() {
        assert_eq!([950, 48_200, 999_600, 1_240_000, 71_900_000].map(tokens), ["950", "48K", "1.0M", "1.2M", "72M"]);
    }

    #[test]
    fn commands_wrap_between_words_and_say_when_they_go_on() {
        let text = |lines: Vec<(bool, String)>| lines.into_iter().map(|l| l.1).collect::<Vec<_>>();
        assert_eq!(text(wrap("git push origin main", 12, 3)), ["git push", "origin main"]);
        assert_eq!(wrap("a\n\nb", 10, 3), [(true, "a".into()), (true, "b".into())]);
        assert_eq!(text(wrap("aaaaaaaa b", 5, 3)), ["aaaaa", "aaa b"]);
        assert_eq!(text(wrap("one two three four", 9, 2)), ["one two", "three…"]);
        assert_eq!(text(wrap("aaaa bbbb cccc", 9, 1)), ["aaaa bbb…"]);
        assert_eq!(wrap("", 9, 1).len(), 1);
        assert_eq!(terminal_height(11.0, 2), 16.0 + 28.0 + 3.0);
    }
}

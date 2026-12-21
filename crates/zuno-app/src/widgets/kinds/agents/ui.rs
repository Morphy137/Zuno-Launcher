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
    AnyElement, App, Div, FontWeight, Hsla, IntoElement, ParentElement as _, PathBuilder, PathStyle, Pixels,
    SharedString, StrokeOptions, Styled as _, canvas, div, point, px, rgb, svg,
};
use zuno_ui::{
    Theme,
    i18n::{t, t_with},
    theme::hsla,
};

pub use crate::widgets::MenuAction as OnMenu;
use crate::{
    brand::{self, Brand},
    picture::Shape,
};

pub const WAITING: u32 = 0xD97706;
pub const DONE: u32 = 0x16A34A;
pub const ALLOW: u32 = 0x16A34A;
pub const DENY: u32 = 0xDC2626;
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

/// The agent's colour: its mark and its working arc.
pub fn agent_color(look: &Look, agent: Agent) -> Hsla {
    color(match agent {
        Agent::Claude => 0xD97757,
        Agent::Codex if look.theme.is_dark() => 0xC9CFDA,
        Agent::Codex => 0x141922,
        Agent::Gemini => 0x4285F4,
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
pub fn badge(look: &Look, fill: Hsla, glyph: &str, at: f32) -> Div {
    div()
        .absolute()
        .left(look.px(at - 2.0))
        .top(look.px(at - 2.0))
        .size(look.px(20.0))
        .rounded_full()
        .bg(color(0xFFFFFF))
        .flex()
        .items_center()
        .justify_center()
        .child(div().size(look.px(16.0)).rounded_full().bg(fill).flex().items_center().justify_center().child(icon(
            look,
            glyph,
            10.0,
            color(0xFFFFFF),
        )))
}

/// Subtle empty track ring around the centred agent mark when no session is active.
pub fn idle_ring(look: &Look, size: f32) -> Div {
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
        .child(agent_mark(look, Agent::Claude, inner))
}

/// The session's ring: working (an arc in the agent's colour), waiting (amber with a hand) or
/// done (green with a check), around the agent's mark.
pub fn ring(look: &Look, agent: Agent, state: State, size: f32) -> Div {
    let side = look.px(size);
    let width = look.px(size * 0.07);
    let inner = size * 0.72;
    let mut out = div().flex_none().relative().size(side);
    out = match state {
        State::Working => out.child(arc(side, width, -90.0, 1.0, look.ink(0.08))).child(arc(
            side,
            width,
            -90.0,
            110.0 / 360.0,
            agent_color(look, agent),
        )),
        State::Waiting => out.child(arc(side, width, -90.0, 1.0, color(WAITING))),
        State::Done => out.child(arc(side, width, -90.0, 1.0, color(DONE))),
    };
    out = out.child(
        div()
            .absolute()
            .left(look.px((size - inner) / 2.0))
            .top(look.px((size - inner) / 2.0))
            .child(agent_mark(look, agent, inner)),
    );
    let at = size - 14.0;
    match state {
        State::Waiting => out.child(badge(look, color(WAITING), "handshake", at)),
        State::Done => out.child(badge(look, color(DONE), "tick", at)),
        State::Working => out,
    }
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

/// The command in the dark terminal block: program, words, then flags in their colours.
pub fn terminal(look: &Look, command: &str, size: f32, lines: usize) -> Div {
    let mut block = div()
        .w_full()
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
    for (i, line) in command.lines().filter(|l| !l.trim().is_empty()).take(lines).enumerate() {
        let mut row = div().flex().flex_wrap().min_w_0().overflow_hidden();
        if i == 0 {
            row = row.child(div().text_color(color(0x8A92A0)).child("$\u{a0}"));
        } else {
            row = row.child(div().text_color(color(0x8A92A0)).child("\u{a0}\u{a0}"));
        }
        let mut flags = i > 0;
        for (j, word) in line.split_whitespace().enumerate() {
            flags |= word.starts_with('-');
            let tint = match (i, j) {
                _ if i > 0 => 0x8A92A0,
                (0, 0) => 0xF0A577,
                _ if flags => 0x9CDCFE,
                _ => 0xE6E9EF,
            };
            row = row.child(div().text_color(color(tint)).child(format!("{word}\u{a0}")));
        }
        block = block.child(row);
    }
    block
}

/// `+214 −58` in green and red.
/// Empty while nothing changed.
pub fn diff_text(look: &Look, added: u32, removed: u32, size: f32) -> Div {
    if added == 0 && removed == 0 {
        return div();
    }
    div()
        .flex_none()
        .flex()
        .font_family(MONO)
        .text_size(look.px(size))
        .line_height(look.px((size * 1.3).round()))
        .child(div().text_color(color(ALLOW)).child(format!("+{added}\u{a0}")))
        .child(div().text_color(color(DENY)).child(format!("−{removed}")))
}

/// Five squares like a pull request's: green and red in proportion, grey for the rest.
pub fn diff_squares(look: &Look, added: u32, removed: u32) -> Div {
    let total = (added + removed).max(1) as f32;
    let green = ((added as f32 / total) * 5.0).floor() as usize;
    let red = (((removed as f32 / total) * 5.0).floor() as usize).min(5 - green);
    div().flex_none().flex().gap(look.px(2.0)).children((0..5).map(|i| {
        let fill = if i < green {
            color(ALLOW)
        } else if i < green + red {
            color(DENY)
        } else {
            look.ink(0.12)
        };
        div().size(look.px(7.0)).rounded(look.px(1.5)).bg(fill)
    }))
}

/// Files, `+a −r` and the squares.
pub fn diff_row(look: &Look, session: &Session) -> Div {
    div()
        .flex()
        .items_center()
        .gap(look.px(6.0))
        .child(icon(look, "files", 11.0, look.tertiary()))
        .child(look.text(session.files.len().to_string(), 10.0, look.secondary()))
        .child(diff_text(look, session.added, session.removed, 10.0))
        .child(diff_squares(look, session.added, session.removed))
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

/// The session's current line: what it does, finished, or waiting.
pub fn status_line(look: &Look, session: &Session, size: f32, cx: &App) -> Div {
    let row = div().flex().items_center().gap(look.px(5.0)).min_w_0();
    match (&session.state, &session.doing, &session.request) {
        (State::Done, ..) => row.child(icon(look, "check", size + 1.0, color(DONE))).child(look.text(
            t(cx, "widgets.agents.finished"),
            size,
            look.secondary(),
        )),
        (State::Waiting, _, Some(request)) => row
            .child(icon(look, "handshake", size + 1.0, color(WAITING)))
            .child(look.mono(request.text.clone(), size, look.secondary())),
        (State::Waiting, ..) => row.child(icon(look, "handshake", size + 1.0, color(WAITING))).child(look.text(
            t(cx, "widgets.agents.waitingTerminal"),
            size,
            look.secondary(),
        )),
        (_, Some((doing, text)), _) => row
            .child(icon(look, doing_glyph(*doing), size + 1.0, agent_color(look, session.agent)))
            .child(look.mono(doing_text(*doing, text, cx), size, look.secondary())),
        _ => row.child(look.text(t(cx, "widgets.agents.thinking"), size, look.tertiary())),
    }
}

/// "2 min" since the session started, "Done" once finished.
pub fn elapsed(session: &Session, cx: &App) -> SharedString {
    if session.state == State::Done {
        return t(cx, "widgets.agents.done");
    }
    let minutes = ((unix_now() - session.started).max(0) / 60) as u64;
    if minutes < 60 {
        t_with(cx, "widgets.agents.minutes", &[("count", &minutes)])
    } else {
        t_with(cx, "widgets.agents.hours", &[("count", &(minutes / 60))])
    }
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

/// A bare icon button (allow, deny, shield, open) that runs `action` on click.
pub fn icon_button(
    look: &Look,
    id: impl Into<zuno_shell::gpui::ElementId>,
    glyph: &str,
    size: f32,
    tint: Hsla,
    label: SharedString,
    action: impl Fn(&mut zuno_shell::gpui::Window, &mut App) + 'static,
) -> AnyElement {
    use zuno_shell::gpui::{InteractiveElement as _, StatefulInteractiveElement as _};
    use zuno_ui::style::Feedback as _;
    div()
        .id(id.into())
        .flex_none()
        .p(look.px(2.0))
        .rounded(look.px(4.0))
        .pressable(&look.theme)
        .child(icon(look, glyph, size, tint))
        .tooltip(zuno_ui::components::Tooltip::text(label))
        .on_mouse_down(zuno_shell::gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            action(window, cx)
        })
        .into_any_element()
}

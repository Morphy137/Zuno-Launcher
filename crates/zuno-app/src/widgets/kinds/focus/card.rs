//! The Focus card: the sun or the moon crossing the sky as the phase goes by, and under its arc the
//! countdown, its name, the rounds and the controls. One layout with the
//! measures of each place it shows in (panel, desktop sizes, dock preview).

use zuno_core::{
    focus::{Dot, FocusSettings, Phase},
    tokens::{DurationToken, EasingToken, Shadow, sizes},
    widgets::WidgetSize,
};
use zuno_shell::gpui::{
    App, Div, ElementId, FontWeight, ParentElement as _, SharedString, Stateful, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::{t, t_with},
    motion::{Swap, Transition, animate, swap},
    style::{Numeric as _, focus_ring, mix},
    theme::hsla,
};

use super::{
    super::gauge,
    runtime::{self, Command, Snapshot},
    scene::{self, Path, Travel},
};
use crate::hub::ui::{self, handler, interactive};

/// Where the card shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The desktop widgets (S, M, L).
    Widget(WidgetSize),
    /// The hub panel's cards, as tall as every widget's of their size.
    Panel(WidgetSize),
    /// The card under the dock well.
    DockPreview,
}

/// Everything stands at a fixed place, logical px from the card's top-left.
struct Metrics {
    width: f32,
    height: f32,
    radius: f32,
    /// The way of the sun or the moon, over the time.
    path: Path,
    time: f32,
    time_top: f32,
    title: f32,
    title_top: f32,
    dot: f32,
    dots_top: f32,
    button: f32,
    button_top: f32,
    button_glyph: f32,
    /// From the middle of the main button to the middle of the ones beside it.
    reach: f32,
    side_text: f32,
    stop_glyph: f32,
    /// Top of the "Next · …" line, where there is room for it.
    footer: Option<f32>,
    /// Left edge and width of the time and the rounds under it, and of the name.
    texts: (f32, f32),
    names: (f32, f32),
    /// Middle of the main button.
    button_x: f32,
    /// Height the sky is drawn for: a flat card shows only the upper part of a taller one.
    sky: f32,
    today: Tally,
}

/// The focus sessions finished today, in the corner of the sky.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tally {
    None,
    Count,
    /// With the minutes they add up to.
    Minutes,
}

const MEDIUM: Metrics = Metrics {
    width: 240.0,
    height: 190.0,
    radius: 10.0,
    path: Path { x: 120.0, base: 114.0, rx: 98.0, ry: 92.0, orb: 22.0 },
    time: 34.0,
    time_top: 40.0,
    title: 10.0,
    title_top: 86.0,
    dot: 5.0,
    dots_top: 106.0,
    button: 36.0,
    button_top: 144.0,
    button_glyph: 14.0,
    reach: 55.0,
    side_text: 9.0,
    stop_glyph: 12.0,
    footer: None,
    texts: (0.0, 240.0),
    names: (0.0, 240.0),
    button_x: 120.0,
    sky: 190.0,
    today: Tally::None,
};

fn metrics(place: Place) -> Metrics {
    match place {
        Place::Widget(WidgetSize::Medium) => MEDIUM,
        Place::Widget(WidgetSize::Small) => Metrics {
            width: 208.0,
            height: 168.0,
            radius: 9.0,
            path: Path { x: 104.0, base: 101.0, rx: 86.0, ry: 82.0, orb: 19.0 },
            time: 30.0,
            time_top: 34.0,
            title_top: 74.0,
            dots_top: 93.0,
            button: 32.0,
            button_top: 127.0,
            button_glyph: 13.0,
            reach: 50.0,
            stop_glyph: 11.0,
            texts: (0.0, 208.0),
            names: (0.0, 208.0),
            button_x: 104.0,
            sky: 168.0,
            ..MEDIUM
        },
        Place::Widget(WidgetSize::Large) => Metrics {
            width: 300.0,
            height: 390.0,
            radius: 22.0,
            path: Path { x: 150.0, base: 218.0, rx: 120.0, ry: 154.0, orb: 40.0 },
            time: 58.0,
            time_top: 108.0,
            title: 13.0,
            title_top: 188.0,
            dot: 7.0,
            dots_top: 216.0,
            button: 54.0,
            button_top: 290.0,
            button_glyph: 22.0,
            reach: 80.0,
            side_text: 13.0,
            stop_glyph: 17.0,
            footer: Some(357.0),
            texts: (0.0, 300.0),
            names: (0.0, 300.0),
            button_x: 150.0,
            sky: 390.0,
            today: Tally::None,
        },
        // The time under its arc on the left, the name over the buttons on the right.
        Place::Panel(WidgetSize::Small) => Metrics {
            height: WidgetSize::Small.panel_height(),
            path: Path { x: 66.0, base: 66.0, rx: 52.0, ry: 52.0, orb: 15.0 },
            time: 26.0,
            time_top: 27.0,
            title_top: 11.0,
            dots_top: 63.0,
            button: 34.0,
            button_top: 34.0,
            reach: 37.0,
            texts: (0.0, 132.0),
            names: (130.0, 104.0),
            button_x: 182.0,
            sky: 128.0,
            ..MEDIUM
        },
        Place::Panel(WidgetSize::Medium) => Metrics {
            height: WidgetSize::Medium.panel_height(),
            path: Path { x: 120.0, base: 108.0, rx: 98.0, ry: 87.0, orb: 22.0 },
            time_top: 37.0,
            title_top: 82.0,
            dots_top: 101.0,
            button_top: 133.0,
            sky: 178.0,
            today: Tally::Count,
            ..MEDIUM
        },
        Place::Panel(WidgetSize::Large) => Metrics {
            height: WidgetSize::Large.panel_height(),
            path: Path { x: 120.0, base: 156.0, rx: 98.0, ry: 116.0, orb: 28.0 },
            time: 44.0,
            time_top: 69.0,
            title: 12.0,
            title_top: 128.0,
            dot: 6.0,
            dots_top: 151.0,
            button: 44.0,
            button_top: 192.0,
            button_glyph: 18.0,
            reach: 64.0,
            side_text: 11.0,
            stop_glyph: 14.0,
            footer: Some(248.0),
            sky: 272.0,
            today: Tally::Minutes,
            ..MEDIUM
        },
        // The dock's shared preview card: its width and radius.
        Place::DockPreview => Metrics {
            width: sizes::preview::NARROW,
            height: 290.0,
            radius: sizes::preview::RADIUS,
            path: Path { x: 130.0, base: 160.0, rx: 104.0, ry: 118.0, orb: 28.0 },
            time: 42.0,
            time_top: 74.0,
            title: 11.0,
            title_top: 131.0,
            dot: 6.0,
            dots_top: 153.0,
            button: 42.0,
            button_top: 206.0,
            button_glyph: 17.0,
            reach: 62.0,
            side_text: 10.0,
            stop_glyph: 14.0,
            footer: Some(264.0),
            texts: (0.0, 260.0),
            names: (0.0, 260.0),
            button_x: 130.0,
            sky: 290.0,
            today: Tally::None,
        },
    }
}

/// Card size in a place, logical px.
pub fn size(place: Place) -> (f32, f32) {
    let m = metrics(place);
    (m.width, m.height)
}

/// Corner radius of the card in a place, logical px.
pub fn radius(place: Place) -> f32 {
    metrics(place).radius
}

/// The name of the running phase.
pub fn title(snapshot: &Snapshot, cx: &App) -> SharedString {
    match snapshot.phase {
        Phase::Focus if snapshot.settings.label.is_empty() => t(cx, "widgets.focus.defaultLabel"),
        Phase::Focus => snapshot.settings.label.clone().into(),
        Phase::ShortBreak => t(cx, "widgets.focus.shortBreak"),
        Phase::LongBreak => t(cx, "widgets.focus.longBreak"),
    }
}

/// "+30s", "+1m" or "+5m".
fn extension(seconds: u32, cx: &App) -> SharedString {
    if seconds < 60 {
        t_with(cx, "widgets.focus.add.seconds", &[("count", &seconds)])
    } else {
        t_with(cx, "widgets.focus.add.minutes", &[("count", &(seconds / 60))])
    }
}

/// "Next · 5 min break".
pub fn phase_line(next: Phase, settings: &FocusSettings, cx: &App) -> SharedString {
    let key = match next {
        Phase::Focus => "widgets.focus.next.focus",
        Phase::ShortBreak => "widgets.focus.next.break",
        Phase::LongBreak => "widgets.focus.next.longBreak",
    };
    t_with(cx, key, &[("count", &settings.minutes(next))])
}

/// What the main button does now.
pub fn toggle_label(snapshot: &Snapshot, cx: &App) -> SharedString {
    t(
        cx,
        if snapshot.running {
            "widgets.focus.pause"
        } else if snapshot.in_session {
            "widgets.focus.resume"
        } else {
            "widgets.focus.start"
        },
    )
}

/// A control of the card: keyboard-focusable, runs `command` when enabled.
fn control(
    id: ElementId,
    label: SharedString,
    command: Option<Command>,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, ui::Interact) {
    let run = command.map(|command| handler(move |_, cx| runtime::command(command, cx)));
    let enabled = run.is_some();
    let (el, i) = interactive(id, label, run, window, cx);
    (el.when(enabled, |el| el.cursor_pointer()), i)
}

/// Moves of the play and side buttons, and the way between ready, running, paused and the phases.
struct Motion {
    /// Fades the time and the body while another countdown replaces them.
    time: Swap<SharedString>,
    title: Swap<(SharedString, bool)>,
    footer: Swap<(SharedString, bool)>,
    glyph: Swap<&'static str>,
    /// Where the body stands, held while it sets at the end of a phase.
    body: Swap<f32>,
    /// 1 while it counts or waits to start, less while paused.
    awake: f32,
    /// How far out the + and stop buttons are.
    add: f32,
    stop: f32,
}

impl Motion {
    fn of(snapshot: &Snapshot, id: &impl Fn(&'static str) -> ElementId, window: &mut Window, cx: &mut App) -> Self {
        let paused = snapshot.in_session && !snapshot.running;
        let (data, spring) = (Transition::data(cx), Transition::spring(cx));
        let slow = Transition::token(cx, DurationToken::Slow, EasingToken::Enter);
        let progress = if snapshot.in_session { snapshot.progress } else { 0.0 };
        // One second of the phase is a step; stop and added time are jumps. A new phase starts over.
        let step = 1.6 / snapshot.total_seconds.max(1) as f32;
        let phase = snapshot.phase as u8;
        let place = SharedString::from(format!("{}:{phase}", id("progress")));
        let at = gauge::jump(place, progress, step, slow, window, cx);
        let rest = snapshot.phase != Phase::Focus;
        let title = (title(snapshot, cx), rest);
        let next = (phase_line(snapshot.next, &snapshot.settings, cx), snapshot.next != Phase::Focus);
        Self {
            time: swap(id("time"), snapshot.jumps, snapshot.time().into(), window, cx),
            title: swap(id("title"), title.clone(), title, window, cx),
            footer: swap(id("next"), next.clone(), next, window, cx),
            glyph: {
                let glyph = if snapshot.running { "pause" } else { "playFilled" };
                swap(id("glyph"), glyph, glyph, window, cx)
            },
            body: swap(id("body"), phase, at, window, cx),
            awake: animate(id("awake"), if paused { 0.5 } else { 1.0 }, data, window, cx),
            // +30 s only adds to a session; stop also skips a break that has not started.
            add: animate(id("add-out"), f32::from(u8::from(snapshot.in_session)), spring, window, cx),
            stop: animate(id("stop-out"), f32::from(u8::from(can_stop(snapshot))), spring, window, cx),
        }
    }
}

fn can_stop(snapshot: &Snapshot) -> bool {
    snapshot.in_session || snapshot.phase != Phase::Focus
}

/// The card in `place`. `key` keeps element ids apart between places in one window. The caller
/// adds what surrounds it (shadow, menu, drag).
pub fn card(snapshot: &Snapshot, place: Place, key: &'static str, window: &mut Window, cx: &mut App) -> Div {
    let m = metrics(place);
    let theme = Theme::for_window(window, cx).clone();
    let s = |v: f32| theme.px(v);
    let id = |part: &'static str| -> ElementId { SharedString::from(format!("focus-{key}-{part}")).into() };
    let shown = scene::shown(id("scene"), snapshot.scene, window, cx);
    let p = shown.palette();
    let motion = Motion::of(snapshot, &id, window, cx);
    // A line centred in a column of the card, `top` px down.
    let line = |(left, width): (f32, f32), top: f32, height: f32| {
        div()
            .absolute()
            .left(s(left))
            .w(s(width))
            .top(s(top))
            .h(s(height))
            .line_height(s(height))
            .flex()
            .items_center()
            .justify_center()
    };

    let fill = Transition::data(cx);
    let dots: Vec<Div> = snapshot
        .dots
        .iter()
        .enumerate()
        .map(|(i, dot)| {
            let id = |part: &str| SharedString::from(format!("focus-{key}-dot-{part}-{i}"));
            let done = animate(id("done"), f32::from(u8::from(*dot == Dot::Done)), fill, window, cx);
            let current = animate(id("current"), f32::from(u8::from(*dot == Dot::Current)), fill, window, cx);
            let accent = hsla(p.accent);
            // The round under way is a wider mark with an outline that fills once it is done.
            div()
                .flex_none()
                .h(s(m.dot))
                .w(s(m.dot * (1.0 + 1.4 * current)))
                .rounded_full()
                .bg(mix(hsla(p.todo), accent, done.max(0.35 * current)))
                .border(s(1.0))
                .border_color(accent.opacity(done.max(current)))
        })
        .collect();

    let can_add = snapshot.in_session;
    let can_stop = can_stop(snapshot);
    let (middle, side) = (m.button_top + m.button / 2.0, m.button * 0.8);
    // The side buttons slide out from behind the main one.
    let beside = |out: f32, way: f32| {
        div()
            .absolute()
            .left(s(m.button_x + way * m.reach * out - side / 2.0))
            .top(s(middle - side / 2.0))
            .size(s(side))
            .opacity(out.clamp(0.0, 1.0))
    };
    let dress = |el: Stateful<Div>, i: ui::Interact| {
        el.size(s(side))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(hsla(p.control).opacity(0.10 * i.hover))
            .when(i.ring, |el| el.child(focus_ring(&theme, s(side / 2.0), 0.0)))
    };
    let grow = |i: ui::Interact| if i.pressed { 0.92 } else { 1.0 + 0.12 * i.hover };

    let add = (motion.add > 0.0).then(|| {
        let label = extension(snapshot.settings.extend_secs, cx);
        let (el, i) = control(id("add"), label.clone(), can_add.then_some(Command::Extend), window, cx);
        let el = dress(el, i).child(
            div()
                .text_size(s(m.side_text * grow(i)))
                .font_weight(theme.semibold())
                .text_color(hsla(p.control))
                .child(label),
        );
        beside(motion.add, -1.0).child(ui::measure(&id("add"), el, window, cx))
    });
    let stop = (motion.stop > 0.0).then(|| {
        let (el, i) = control(id("stop"), t(cx, "widgets.focus.stop"), can_stop.then_some(Command::Stop), window, cx);
        let el = dress(el, i).child(Glyph::new("focusStop").size(m.stop_glyph * grow(i)).color(hsla(p.control)));
        beside(motion.stop, 1.0).child(ui::measure(&id("stop"), el, window, cx))
    });

    let (toggle, i) = control(id("toggle"), toggle_label(snapshot, cx), Some(Command::Toggle), window, cx);
    let button = m.button * if i.pressed { 0.95 } else { 1.0 + 0.04 * i.hover };
    let white = hsla(zuno_core::tokens::Rgba::new(255, 255, 255, 255));
    let glyph = Glyph::new(motion.glyph.value)
        .size(m.button_glyph * (0.7 + 0.3 * motion.glyph.opacity))
        .color(white.opacity(motion.glyph.opacity));
    let toggle = toggle
        .size(s(m.button))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .flex_none()
                .size(s(button))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(scene::vertical(p.button[0], p.button[1]))
                .shadow(vec![theme.shadow(&Shadow::new(0.0, 5.0, 12.0, p.button_shadow))])
                .child(glyph),
        )
        .when(i.ring, |el| el.child(focus_ring(&theme, s(m.button / 2.0), 2.0)));
    let toggle = div().absolute().left(s(m.button_x - m.button / 2.0)).top(s(m.button_top)).child(ui::measure(
        &id("toggle"),
        toggle,
        window,
        cx,
    ));

    let footer = m.footer.map(|top| {
        let (text, rest) = motion.footer.value.clone();
        let (glyph, size) = if rest { ("focusCup", 12.0) } else { ("playFilled", 8.0) };
        line((0.0, m.width), top, 13.0)
            .gap(s(5.0))
            .text_size(s(10.0))
            .text_color(hsla(p.sub))
            .opacity(motion.footer.opacity)
            .child(Glyph::new(glyph).size(size).color(hsla(p.sub)))
            .child(text)
    });
    let (name, rest) = motion.title.value.clone();
    let title = line(m.names, m.title_top, 16.0)
        .px(s(m.names.1 * if m.names.1 < m.width { 0.0 } else { 0.14 }))
        .gap(s(4.0))
        .opacity(motion.title.opacity)
        .children(rest.then(|| Glyph::new("focusCup").size(m.title + 2.0).color(hsla(p.accent))))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(s(m.title))
                .font_weight(theme.semibold())
                .text_color(hsla(p.text))
                .child(name),
        );
    // The old countdown leaves upwards, the new one comes from below.
    let slide = (1.0 - motion.time.opacity) * m.time * if motion.time.leaving { -0.2 } else { 0.2 };
    let time = line(m.texts, m.time_top + slide, (m.time * 1.33).round())
        .text_size(s(m.time))
        .font_weight(FontWeight::LIGHT)
        .text_color(hsla(p.text))
        .opacity(motion.time.opacity * motion.awake)
        .numeric()
        .child(motion.time.value.clone());
    let travel =
        Travel { path: m.path, progress: motion.body.value, opacity: motion.body.opacity, trail: motion.awake };

    let today = snapshot.today;
    let counted = m.today != Tally::None && today.sessions > 0;
    let tally = animate(id("today"), f32::from(u8::from(counted)), fill, window, cx);
    let tally = (tally > 0.0).then(|| {
        let text = match m.today {
            Tally::Minutes => t_with(
                cx,
                "widgets.focus.todayMinutes",
                &[("count", &today.sessions), ("minutes", &today.minutes)],
            ),
            _ => t_with(cx, "widgets.focus.today", &[("count", &today.sessions)]),
        };
        div()
            .absolute()
            .left(s(12.0))
            .top(s(9.0))
            .flex()
            .items_center()
            .gap(s(4.0))
            .opacity(tally)
            .text_size(s(9.5))
            .font_weight(theme.semibold())
            .text_color(hsla(p.text))
            .child(Glyph::new("checkCircleFilled").size(11.0).color(hsla(p.text)))
            .child(text)
    });

    div()
        .relative()
        .w_full()
        .h(s(m.height))
        .flex_none()
        .flex()
        .justify_center()
        // The dock preview's corners are the shared preview card's; widget cards follow Corners.
        .rounded(s(if place == Place::DockPreview { m.radius } else { theme.corners(m.radius) }))
        .overflow_hidden()
        .bg(hsla(p.base))
        .children(scene::sky(&theme, shown, m.width, m.sky, m.radius, snapshot.elapsed(), snapshot.settings.animate))
        .child(scene::hills(&theme, shown, m.path.base + m.path.orb * 0.75))
        .child(
            // Keeps its layout, centred, while the card changes size around it.
            div()
                .relative()
                .flex_none()
                .w(s(m.width))
                .h(s(m.height))
                .children(scene::traveller(&theme, shown, travel))
                .child(time)
                .child(title)
                .child(line(m.texts, m.dots_top, m.dot).gap(s(m.dot)).children(dots))
                .children(add)
                .children(stop)
                .child(toggle)
                .children(footer)
                .children(tally),
        )
}

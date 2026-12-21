//! The Focus card: sky, label, countdown, session dots and the controls. One layout with the
//! measures of each place it shows in (panel, desktop sizes, dock preview).

use zuno_core::{
    focus::{Dot, Phase},
    tokens::{Shadow, sizes},
    widgets::WidgetSize,
};
use zuno_shell::gpui::{
    App, Div, ElementId, FontWeight, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _, relative,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::{t, t_with},
    style::focus_ring,
    theme::hsla,
};

use super::{
    runtime::{self, Command, Snapshot},
    scene,
};
use crate::hub::ui::{self, handler, interactive};

/// Where the card shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The panel and desktop widgets (S, M, L).
    Widget(WidgetSize),
    /// The card under the dock well.
    DockPreview,
}

struct Metrics {
    width: f32,
    height: f32,
    radius: f32,
    /// Top, sides, bottom.
    pad: (f32, f32, f32),
    label: f32,
    above_time: f32,
    time: f32,
    sub: f32,
    dot: f32,
    controls_gap: f32,
    side: f32,
    side_text: f32,
    button: f32,
    button_glyph: f32,
    stop_glyph: f32,
    /// The "Next · …" line.
    footer: bool,
}

const PANEL: Metrics = Metrics {
    width: 240.0,
    height: 190.0,
    radius: 10.0,
    pad: (12.0, 14.0, 10.0),
    label: 10.0,
    above_time: 8.0,
    time: 34.0,
    sub: 9.0,
    dot: 5.0,
    controls_gap: 22.0,
    side: 30.8,
    side_text: 9.0,
    button: 36.0,
    button_glyph: 14.0,
    stop_glyph: 12.0,
    footer: false,
};

fn metrics(place: Place) -> Metrics {
    match place {
        Place::Widget(WidgetSize::Medium) => PANEL,
        Place::Widget(WidgetSize::Small) => Metrics {
            width: 208.0,
            height: 168.0,
            radius: 9.0,
            pad: (10.0, 12.0, 9.0),
            above_time: 5.0,
            time: 30.0,
            controls_gap: 18.0,
            button: 32.0,
            button_glyph: 13.0,
            stop_glyph: 11.0,
            ..PANEL
        },
        Place::Widget(WidgetSize::Large) => Metrics {
            width: 300.0,
            height: 390.0,
            radius: 22.0,
            pad: (22.0, 24.0, 20.0),
            label: 12.0,
            above_time: 40.0,
            time: 58.0,
            sub: 11.0,
            dot: 6.0,
            controls_gap: 30.0,
            side: 44.0,
            side_text: 13.0,
            button: 54.0,
            button_glyph: 22.0,
            stop_glyph: 17.0,
            footer: true,
        },
        // The dock's shared preview card: its width, radius and padding.
        Place::DockPreview => Metrics {
            width: sizes::preview::NARROW,
            height: 290.0,
            radius: sizes::preview::RADIUS,
            pad: (sizes::preview::PAD, sizes::preview::PAD, sizes::preview::PAD),
            label: 11.0,
            above_time: 26.0,
            time: 40.0,
            sub: 10.0,
            side: 35.2,
            side_text: 10.0,
            button: 42.0,
            button_glyph: 17.0,
            stop_glyph: 14.0,
            footer: true,
            ..PANEL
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

fn length(seconds: u64, cx: &App) -> SharedString {
    if seconds.is_multiple_of(60) {
        t_with(cx, "widgets.focus.minutes", &[("count", &(seconds / 60))])
    } else {
        zuno_core::focus::clock_text(seconds).into()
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

fn next_line(snapshot: &Snapshot, cx: &App) -> SharedString {
    let key = match snapshot.next {
        Phase::Focus => "widgets.focus.next.focus",
        Phase::ShortBreak => "widgets.focus.next.break",
        Phase::LongBreak => "widgets.focus.next.longBreak",
    };
    t_with(cx, key, &[("count", &snapshot.settings.minutes(snapshot.next))])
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
) -> (zuno_shell::gpui::Stateful<Div>, ui::Interact) {
    let run = command.map(|command| handler(move |_, cx| runtime::command(command, cx)));
    let enabled = run.is_some();
    let (el, i) = interactive(id, label, run, window, cx);
    (el.when(enabled, |el| el.cursor_pointer()), i)
}

/// The card in `place`. `key` keeps element ids apart between places in one window. The caller
/// adds what surrounds it (shadow, menu, drag).
pub fn card(snapshot: &Snapshot, place: Place, key: &'static str, window: &mut Window, cx: &mut App) -> Div {
    let m = metrics(place);
    let theme = Theme::for_window(window, cx).clone();
    let s = |v: f32| theme.px(v);
    let p = scene::palette(snapshot.scene);
    // Segoe UI's line is 1.33 × its size, as the design measures it.
    let line = |size: f32| s((size * 1.33).round());
    let id = |part: &'static str| -> ElementId { SharedString::from(format!("focus-{key}-{part}")).into() };

    let dots = snapshot.dots.iter().map(|dot| {
        let el = div().flex_none().size(s(m.dot)).rounded_full();
        match dot {
            Dot::Done => el.bg(hsla(p.accent)),
            Dot::Current => el.border(s(1.5)).border_color(hsla(p.accent)),
            Dot::Todo => el.bg(hsla(p.todo)),
        }
    });

    // +30 s only adds to a session; stop also skips a break that has not started.
    let can_add = snapshot.in_session;
    let can_stop = snapshot.in_session || snapshot.phase != Phase::Focus;
    let side = |el: zuno_shell::gpui::Stateful<Div>, i: ui::Interact, enabled: bool| {
        el.flex_none()
            .w(s(m.side))
            .h(s(m.button * 0.7))
            .flex()
            .items_center()
            .justify_center()
            .when(!enabled, |el| el.opacity(0.4))
            .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 0.0)))
    };
    let grow = |i: ui::Interact| if i.pressed { 0.92 } else { 1.0 + 0.12 * i.hover };

    let add_label = extension(snapshot.settings.extend_secs, cx);
    let (add, i) = control(id("add"), add_label.clone(), can_add.then_some(Command::Extend), window, cx);
    let add = side(add, i, can_add).child(
        div()
            .text_size(s(m.side_text * grow(i)))
            .font_weight(theme.semibold())
            .text_color(hsla(p.control))
            .child(add_label),
    );
    let add = ui::measure(&id("add"), add, window, cx);

    let (toggle, i) = control(id("toggle"), toggle_label(snapshot, cx), Some(Command::Toggle), window, cx);
    let button = m.button * if i.pressed { 0.95 } else { 1.0 + 0.04 * i.hover };
    let toggle = toggle
        .flex_none()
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
                .child(
                    Glyph::new(if snapshot.running { "pause" } else { "playFilled" })
                        .size(m.button_glyph)
                        .color(hsla(zuno_core::tokens::Rgba::new(255, 255, 255, 255))),
                ),
        )
        .when(i.ring, |el| el.child(focus_ring(&theme, s(m.button / 2.0), 2.0)));
    let toggle = ui::measure(&id("toggle"), toggle, window, cx);

    let (stop, i) = control(id("stop"), t(cx, "widgets.focus.stop"), can_stop.then_some(Command::Stop), window, cx);
    let stop =
        side(stop, i, can_stop).child(Glyph::new("focusStop").size(m.stop_glyph * grow(i)).color(hsla(p.control)));
    let stop = ui::measure(&id("stop"), stop, window, cx);

    let footer = m.footer.then(|| {
        let glyph = if snapshot.next == Phase::Focus { "playFilled" } else { "focusCup" };
        div()
            .flex_none()
            .h(s(13.0))
            .mt(s(12.0))
            .flex()
            .items_center()
            .gap(s(5.0))
            .text_size(s(10.0))
            .line_height(s(13.0))
            .text_color(hsla(p.sub))
            .child(Glyph::new(glyph).size(if glyph == "focusCup" { 12.0 } else { 8.0 }).color(hsla(p.sub)))
            .child(next_line(snapshot, cx))
    });

    div()
        .relative()
        .w_full()
        .h(s(m.height))
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .pt(s(m.pad.0))
        .px(s(m.pad.1))
        .pb(s(m.pad.2))
        // The dock preview's corners are the shared preview card's; widget cards follow Corners.
        .rounded(s(if place == Place::DockPreview { m.radius } else { theme.corners(m.radius) }))
        .overflow_hidden()
        .bg(hsla(p.base))
        .children(scene::sky(
            &theme,
            snapshot.scene,
            m.width,
            m.height,
            m.radius,
            snapshot.elapsed(),
            snapshot.settings.animate,
        ))
        .child(
            div()
                .relative()
                .flex_none()
                .w_full()
                .h(s(14.0))
                .text_size(s(m.label))
                .line_height(s(14.0))
                .font_weight(theme.semibold())
                .text_color(hsla(p.text))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(title(snapshot, cx)),
        )
        .child(div().flex_none().h(s(m.above_time)))
        .child(
            div()
                .relative()
                .flex_none()
                .h(line(m.time))
                .text_size(s(m.time))
                .line_height(line(m.time))
                .font_weight(FontWeight::LIGHT)
                .text_color(hsla(p.text))
                .child(snapshot.time()),
        )
        .child(
            div()
                .relative()
                .flex_none()
                .h(s(14.0))
                .flex()
                .items_center()
                .gap(s(8.0))
                .text_size(s(m.sub))
                .line_height(relative(1.0))
                .text_color(hsla(p.sub))
                .child(t_with(cx, "widgets.focus.of", &[("length", &length(snapshot.total_seconds, cx))]))
                .child(div().flex().items_center().gap(s(m.dot)).children(dots)),
        )
        .child(div().flex_1())
        .child(
            div()
                .relative()
                .flex_none()
                .flex()
                .items_center()
                .gap(s(m.controls_gap))
                .child(add)
                .child(toggle)
                .child(stop),
        )
        .children(footer.map(|el| el.relative().into_any_element()))
}

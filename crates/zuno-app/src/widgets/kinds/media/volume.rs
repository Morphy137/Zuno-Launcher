//! The volume of the player as a bar in the panel card. It is read off the UI thread when the card
//! shows a player and when the pointer comes to it, and written from one short-lived thread while the
//! bar is held.

use std::{
    cell::Cell,
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
};

use zuno_core::dock::volume;
use zuno_shell::gpui::{
    AnyElement, App, Bounds, DispatchPhase, Entity, InteractiveElement as _, IntoElement as _, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Role, StatefulInteractiveElement as _,
    Styled as _, Window, canvas, div, prelude::FluentBuilder as _, relative,
};
use zuno_ui::{
    components::Glyph,
    i18n::t,
    motion::{Transition, animate},
    theme::hsla,
};

use super::{
    Now,
    parts::{self, Kit},
};

/// A reading older than this is taken again when the card is drawn.
const FRESH: Duration = Duration::from_secs(15);

#[derive(Default)]
struct Level {
    source: String,
    /// `None` until the first reading.
    level: Option<f32>,
    read: Option<Instant>,
    hovered: bool,
    held: bool,
    writer: Option<mpsc::Sender<(String, f32)>>,
    track: Rc<Cell<Bounds<Pixels>>>,
}

fn read(state: &Entity<Level>, source: &str, cx: &mut App) {
    state.update(cx, |s, _| {
        if s.source != source {
            s.source = source.to_string();
            s.level = None;
        }
        s.read = Some(Instant::now());
    });
    let source = source.to_string();
    let weak = state.downgrade();
    let level = cx.background_executor().spawn(async move { (volume::get(&source), source) });
    cx.spawn(async move |cx| {
        let (level, source) = level.await;
        let _ = weak.update(cx, |s, cx| {
            if s.source == source && !s.held && s.level != level {
                s.level = level;
                cx.notify();
            }
        });
    })
    .detach();
}

fn choose(s: &mut Level, x: Pixels) {
    let track = s.track.get();
    let level = ((x - track.origin.x) / track.size.width.max(zuno_shell::gpui::px(1.0))).clamp(0.0, 1.0);
    s.level = Some(level);
    let writer = s.writer.get_or_insert_with(|| {
        let (sender, receiver) = mpsc::channel::<(String, f32)>();
        std::thread::spawn(move || {
            while let Ok(mut next) = receiver.recv() {
                // A drag sends faster than the audio service answers: take the latest.
                while let Ok(newer) = receiver.try_recv() {
                    next = newer;
                }
                volume::set(&next.0, next.1);
            }
        });
        sender
    });
    let _ = writer.send((s.source.clone(), level));
}

/// The speaker and its bar, as wide as there is room.
pub fn bar(kit: &Kit, now: &Now, window: &mut Window, cx: &mut App) -> AnyElement {
    let state = window.use_keyed_state("music-volume", cx, |_, _| Level::default());
    let s = state.read(cx);
    let stale = s.source != now.info.source || s.read.is_none_or(|at| at.elapsed() > FRESH);
    if stale && !s.held {
        read(&state, &now.info.source, cx);
    }
    let s = state.read(cx);
    let (level, held, on, track) = (s.level, s.held, s.held || s.hovered, s.track.clone());
    // Under the pointer the knob is where it points; a reading glides.
    let glide = if held { Transition::INSTANT } else { Transition::data(cx) };
    let shown = animate("music-volume-level", level.unwrap_or(0.0), glide, window, cx).clamp(0.0, 1.0);
    let grown = animate("music-volume-grown", f32::from(u8::from(on)), Transition::hover(cx), window, cx);
    let c = kit.theme.tokens().colors.clone();
    let (thick, knob) = (3.0 + 2.0 * grown, 10.0 * grown);
    let ink = zuno_ui::style::mix(hsla(c.text_secondary), hsla(now.accent), grown);
    let (hover, press, source) = (state.clone(), state.clone(), now.info.source.clone());
    let zone = div()
        .id("music-volume")
        .role(Role::Slider)
        .aria_label(t(cx, "widgets.media.volume"))
        .flex_1()
        .min_w_0()
        .h(kit.px(14.0))
        .flex()
        .items_center()
        .cursor_pointer()
        .on_hover(move |hovered, _, cx| {
            hover.update(cx, |s, cx| {
                s.hovered = *hovered;
                cx.notify();
            });
            if *hovered && !hover.read(cx).held {
                read(&hover, &source, cx);
            }
        })
        .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, _, cx| {
            // Not a drag of the card.
            cx.stop_propagation();
            press.update(cx, |s, cx| {
                s.held = true;
                choose(s, e.position.x);
                cx.notify();
            });
        })
        .child(
            parts::bar(kit.px(thick), shown, ink, hsla(c.track))
                .relative()
                .w_full()
                .child(
                    canvas(
                        move |bounds, _, _| track.set(bounds),
                        move |_, _, window, _| {
                            let moves = state.clone();
                            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                                if phase != DispatchPhase::Capture || !moves.read(cx).held {
                                    return;
                                }
                                moves.update(cx, |s, cx| {
                                    if e.pressed_button == Some(MouseButton::Left) {
                                        choose(s, e.position.x);
                                    } else {
                                        // The release went elsewhere.
                                        (s.held, s.writer) = (false, None);
                                    }
                                    cx.notify();
                                });
                            });
                            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                                if phase == DispatchPhase::Capture
                                    && e.button == MouseButton::Left
                                    && state.read(cx).held
                                {
                                    state.update(cx, |s, cx| {
                                        (s.held, s.writer) = (false, None);
                                        cx.notify();
                                    });
                                }
                            });
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
                .when(grown > 0.01 && level.is_some(), |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(relative(shown))
                            .ml(kit.px(-knob / 2.0))
                            .top(kit.px((thick - knob) / 2.0))
                            .size(kit.px(knob))
                            .rounded_full()
                            .bg(ink)
                            .shadow(vec![kit.drop(1.0, 3.0, c.shadow)]),
                    )
                }),
        );
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(kit.px(7.0))
        .child(Glyph::new("volume").size(14.0 * kit.k).color(ink))
        .child(zone)
        .into_any_element()
}

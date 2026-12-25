//! Pieces every Music surface draws: the artwork in its three shapes, the progress ring and bar,
//! the bare transport icons, the accent play button and the player's icon.

use std::{
    cell::Cell,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
    time::{Duration, Instant},
};

use zuno_core::{
    dock::media::MediaCommand,
    tokens::{DurationToken, EasingToken, Shadow},
    widgets::media::{ArtworkLook, clock},
};
use zuno_shell::gpui::{
    AnyElement, App, Bounds, DispatchPhase, Div, ElementId, Entity, Hsla, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, PathBuilder, PathStyle, Pixels,
    Point, Role, SharedString, StatefulInteractiveElement as _, StrokeOptions, Styled as _, StyledImage as _, Task,
    Window, canvas, div, img, linear_color_stop, linear_gradient, point, prelude::FluentBuilder as _, px, relative,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Glyph, ItemKind},
    i18n::t,
    motion::{Transition, Tween, animate, child_id},
    style::focus_ring,
    theme::hsla,
};

use super::{Artwork, Now, art};
use crate::hub::ui::{self, handler, interactive};

/// A theme and the factor the design's logical px are drawn at.
pub struct Kit {
    pub theme: Theme,
    pub k: f32,
    /// The factor images are made at: the one the surface rests at, so a card that changes its
    /// size stretches them instead of making them again on every frame.
    pub raster: f32,
}

impl Kit {
    pub fn new(theme: Theme, k: f32) -> Self {
        Self { theme, k, raster: k }
    }

    pub fn raster(self, raster: f32) -> Self {
        Self { raster, ..self }
    }

    pub fn px(&self, v: f32) -> Pixels {
        self.theme.px(v * self.k)
    }

    /// Text never gets smaller than 9 px.
    pub fn text(&self, v: f32) -> Pixels {
        self.theme.px((v * self.k).max(9.0))
    }

    pub fn device(&self, v: f32, window: &Window) -> u32 {
        (f32::from(self.theme.px(v * self.raster)) * window.scale_factor()).round().max(1.0) as u32
    }

    /// A drop shadow `y` down with `blur`, in design px.
    pub fn drop(&self, y: f32, blur: f32, color: zuno_core::tokens::Rgba) -> zuno_shell::gpui::BoxShadow {
        self.theme.shadow(&Shadow::new(0.0, y * self.k, blur * self.k, color))
    }
}

/// The cover cropped to `w` × `h` design px, rounded by `radius`; `step` turns it.
#[allow(clippy::too_many_arguments)]
pub fn picture(
    kit: &Kit,
    now: &Now,
    art: &mut Artwork,
    slot: &'static str,
    (w, h): (f32, f32),
    radius: f32,
    step: u16,
    window: &mut Window,
) -> Div {
    let size = (kit.device(w, window), kit.device(h, window));
    let image = art.turning(slot, size, (now.cover.as_ref(), now.art_accent), step, window);
    let fade = kit.theme.tokens().motion.duration(DurationToken::Normal);
    let layer = |image| img(image).size_full().rounded(kit.px(radius)).object_fit(zuno_shell::gpui::ObjectFit::Fill);
    let old = art
        .leaving(slot, fade, window)
        .map(|(old, opacity)| div().absolute().top_0().left_0().size_full().opacity(opacity).child(layer(old)));
    div()
        .flex_none()
        .w(kit.px(w))
        .h(kit.px(h))
        .rounded(kit.px(radius))
        .child(div().relative().size_full().child(layer(image)).children(old))
}

/// A round cover with its accent shadow and light rim.
pub fn disc(
    kit: &Kit,
    now: &Now,
    art: &mut Artwork,
    slot: &'static str,
    side: f32,
    step: u16,
    window: &mut Window,
) -> Div {
    let rim = zuno_core::tokens::Rgba { r: 255, g: 255, b: 255, a: 0x4D };
    picture(kit, now, art, slot, (side, side), side / 2.0, step, window)
        .relative()
        .shadow(vec![kit.drop(side * 0.05, side * 0.125, now.accent.with_opacity(0.35))])
        .child(div().absolute().top_0().left_0().size_full().rounded_full().shadow(vec![kit.theme.ring(rim)]))
}

/// The record with the cover as its label.
pub fn vinyl(
    kit: &Kit,
    now: &Now,
    art: &mut Artwork,
    (record, label): (&'static str, &'static str),
    side: f32,
    step: u16,
    window: &mut Window,
) -> Div {
    let device = kit.device(side, window);
    let image = art.image(record, (device, device), 1, window, |w, _| art::vinyl_pixels(w));
    let inner = side * 0.36;
    let dot = side * 0.05;
    let black = zuno_core::tokens::Rgba { r: 0, g: 0, b: 0, a: 0x4D };
    div()
        .relative()
        .flex_none()
        .size(kit.px(side))
        .rounded_full()
        .shadow(vec![kit.drop(side / 24.0, side / 10.0, black)])
        .child(img(image).size_full())
        .child(
            picture(kit, now, art, label, (inner, inner), inner / 2.0, step, window)
                .absolute()
                .left(kit.px((side - inner) / 2.0))
                .top(kit.px((side - inner) / 2.0)),
        )
        .child(
            div()
                .absolute()
                .left(kit.px((side - dot) / 2.0))
                .top(kit.px((side - dot) / 2.0))
                .size(kit.px(dot))
                .rounded_full()
                .bg(hsla(kit.theme.tokens().colors.card_solid)),
        )
}

/// The width the artwork of `look` takes at `side` (a vinyl sleeve shows its record peeking out).
pub fn cover_width(look: ArtworkLook, side: f32, peek: bool) -> f32 {
    if peek && look == ArtworkLook::Vinyl { side * 70.0 / 48.0 } else { side }
}

/// The artwork as `look` draws it in a `side` px row: round, square, or (with `peek`) a sleeve
/// with the record behind it, else the record alone.
#[allow(clippy::too_many_arguments)]
pub fn cover(
    kit: &Kit,
    now: &Now,
    art: &mut Artwork,
    slots: (&'static str, &'static str),
    side: f32,
    radius: f32,
    peek: bool,
    step: u16,
    window: &mut Window,
) -> Div {
    match now.look {
        ArtworkLook::Vinyl if peek => div()
            .relative()
            .flex_none()
            .w(kit.px(cover_width(now.look, side, true)))
            .h(kit.px(side))
            .child(vinyl(kit, now, art, slots, side, step, window).absolute().left(kit.px(side * 22.0 / 48.0)).top_0())
            .child(square(kit, now, art, "sleeve", side, side / 12.0, window).absolute().left_0().top_0()),
        ArtworkLook::Vinyl => vinyl(kit, now, art, slots, side, step, window),
        ArtworkLook::Square => square(kit, now, art, slots.1, side, radius, window),
        _ => disc(kit, now, art, slots.1, side, step, window),
    }
}

/// A square cover with its accent shadow.
pub fn square(
    kit: &Kit,
    now: &Now,
    art: &mut Artwork,
    slot: &'static str,
    side: f32,
    radius: f32,
    window: &mut Window,
) -> Div {
    picture(kit, now, art, slot, (side, side), radius, 0, window).shadow(vec![kit.drop(
        side * 0.055,
        side * 0.143,
        now.accent.with_opacity(0.3),
    )])
}

/// The progress ring around a cover: a faint full circle and the played arc from the top.
pub fn ring(side: Pixels, thickness: Pixels, progress: f32, color: Hsla) -> impl IntoElement {
    let progress = progress.clamp(0.0, 1.0);
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let (cx, cy) = (f32::from(center.x), f32::from(center.y));
            let width = f32::from(thickness);
            let radius = (f32::from(side) - width) / 2.0;
            let arc = |turns: f32| -> Vec<Point<Pixels>> {
                let steps = 96;
                (0..=steps)
                    .map(|i| {
                        let a = (-90.0 + 360.0 * turns * i as f32 / steps as f32).to_radians();
                        point(px(cx + radius * a.cos()), px(cy + radius * a.sin()))
                    })
                    .collect()
            };
            let mut paint = |turns: f32, closed: bool, color: Hsla| {
                let mut path = PathBuilder::fill()
                    .with_style(PathStyle::Stroke(StrokeOptions { line_width: width, ..StrokeOptions::default() }));
                path.add_polygon(&arc(turns), closed);
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            paint(1.0, true, color.opacity(0.15));
            if progress > 0.0 {
                paint(progress, false, color);
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size(side)
}

/// A thin straight bar.
pub fn bar(height: Pixels, progress: f32, fill: Hsla, track: Hsla) -> Div {
    div()
        .h(height)
        .rounded(height / 2.0)
        .bg(track)
        .child(div().h_full().w(relative(progress.clamp(0.0, 1.0))).rounded(height / 2.0).bg(fill))
}

/// 0 → 1 after each change of `key` (at rest on 1 at first): what replaced something comes in.
fn arrival(id: ElementId, key: impl Hash, transition: Transition, window: &mut Window, cx: &mut App) -> f32 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    let key = hasher.finish();
    let state = window.use_keyed_state(id, cx, |_, _| (key, Tween::settled(1.0)));
    let now = Instant::now();
    let (value, running) = state.update(cx, |(shown, tween), _| {
        if *shown != key {
            *shown = key;
            *tween = Tween { from: 0.0, to: 1.0, start: now, transition };
        }
        (tween.value_at(now), tween.is_running(now))
    });
    if running {
        zuno_ui::motion::frame(window, cx);
    }
    value
}

/// How far the text of a new track has come in (its opacity).
pub fn track_arrival(id: &'static str, now: &Now, window: &mut Window, cx: &mut App) -> f32 {
    let transition = Transition::token(cx, DurationToken::Normal, EasingToken::Enter);
    arrival(id.into(), (&now.info.title, &now.info.artist), transition, window, cx)
}

/// The play / pause glyph's scale: it pops when it changes.
pub fn glyph_pop(id: impl Into<ElementId>, playing: bool, window: &mut Window, cx: &mut App) -> f32 {
    0.6 + 0.4 * arrival(id.into(), playing, Transition::spring(cx), window, cx)
}

/// A change of the position beyond this is a jump (a seek, another track), not the track running.
const JUMP_MS: f32 = 2500.0;
/// How long a chosen position waits for the player to report it.
const SEEK_WAIT: Duration = Duration::from_millis(1500);

/// The shown position of one progress bar or ring, and the pointer choosing another.
#[derive(Default)]
pub struct Scrub {
    /// The last true share, and how far the shown one still is from it after a jump.
    at: f32,
    lag: Option<Tween>,
    hovered: bool,
    held: bool,
    /// The share chosen here, until the player reports a new position.
    chosen: Option<Chosen>,
    track: Rc<Cell<Bounds<Pixels>>>,
}

#[derive(Clone, Copy)]
struct Chosen {
    share: f32,
    since: Instant,
    /// When the player's last report was from.
    report: u64,
}

impl Scrub {
    /// The share to show for the true one `at`, and whether it is still moving there.
    fn follow(&mut self, at: f32, duration_ms: f32, transition: Transition, now: Instant) -> (f32, bool) {
        if (at - self.at).abs() * duration_ms > JUMP_MS && !self.held {
            let shown = self.at + self.lag.map_or(0.0, |l| l.value_at(now));
            self.lag = Some(Tween { from: shown - at, to: 0.0, start: now, transition });
        }
        self.at = at;
        self.lag = self.lag.filter(|l| l.is_running(now));
        (at + self.lag.map_or(0.0, |l| l.value_at(now)), self.lag.is_some())
    }

    /// The chosen share while it is held or the player has not answered yet.
    fn pending(&mut self, report: u64, now: Instant) -> Option<f32> {
        let chosen = self.chosen?;
        if !self.held && (chosen.report != report || now.duration_since(chosen.since) >= SEEK_WAIT) {
            self.chosen = None;
            return None;
        }
        Some(chosen.share)
    }
}

/// What a surface shows of the track's position.
pub struct Played {
    /// `None` without a timeline or with the progress off.
    pub share: Option<f32>,
    /// Elapsed and total; `None` without a timeline or with times off.
    pub times: Option<(SharedString, SharedString)>,
    /// The time under the pointer that is choosing one.
    pub choosing: Option<(SharedString, SharedString)>,
    scrub: Entity<Scrub>,
    seekable: bool,
}

/// The position of the track in the surface `id`: it glides over jumps and follows the pointer
/// while it chooses another one ([`seek_bar`], [`seek_ring`]).
pub fn played(id: &'static str, now: &Now, window: &mut Window, cx: &mut App) -> Played {
    let scrub = window.use_keyed_state(id, cx, |_, _| Scrub { at: now.progress().unwrap_or(0.0), ..Scrub::default() });
    let Some(timeline) = now.timeline() else {
        return Played { share: None, times: None, choosing: None, scrub, seekable: false };
    };
    let instant = Instant::now();
    let transition = Transition::token(cx, DurationToken::Normal, EasingToken::Enter);
    let duration = timeline.duration_ms;
    let (share, moving, pending, held) = scrub.update(cx, |s, _| {
        let pending = s.pending(timeline.updated_ms, instant);
        let at = pending.or(now.progress());
        let (share, moving) = at.map_or((None, false), |at| {
            let (share, moving) = s.follow(at, duration as f32, transition, instant);
            (Some(share), moving)
        });
        (share, moving, pending, s.held)
    });
    if moving {
        zuno_ui::motion::frame(window, cx);
    }
    let at = |share: f32| (clock((share * duration as f32) as u64).into(), clock(duration).into());
    let times = match pending {
        Some(share) if now.settings.times => Some(at(share)),
        _ => now.times(),
    };
    let choosing = pending.filter(|_| held).map(at);
    Played { share, times, choosing, scrub, seekable: now.info.can_seek && duration > 0 }
}

/// The share of a bar at `p`.
fn share_on_bar(track: Bounds<Pixels>, p: Point<Pixels>) -> f32 {
    (f32::from(p.x - track.origin.x) / f32::from(track.size.width).max(1.0)).clamp(0.0, 1.0)
}

/// The share of a ring at `p`, clockwise from the top.
fn share_on_ring(track: Bounds<Pixels>, p: Point<Pixels>) -> f32 {
    let c = track.center();
    let (dx, dy) = (f32::from(p.x - c.x), f32::from(p.y - c.y));
    (dy.atan2(dx).to_degrees() + 90.0).rem_euclid(360.0) / 360.0
}

/// The next share while a held ring is turned: it stops at the ends instead of wrapping around.
fn turn_ring(from: f32, to: f32) -> f32 {
    if (to - from).abs() <= 0.5 { to } else { from.round() }
}

/// Lets the pointer choose a position over `el`, a bar or (`ring`) a ring. Pressing
/// where `hit` says no reaches what is under it.
fn seekable(
    el: Div,
    id: &'static str,
    now: &Now,
    played: &Played,
    ring: bool,
    hit: impl Fn(Bounds<Pixels>, Point<Pixels>) -> bool + 'static,
    cx: &mut App,
) -> zuno_shell::gpui::Stateful<Div> {
    let el = el.id(id);
    let share_at = if ring { share_on_ring } else { share_on_bar };
    let Some(timeline) = now.timeline().filter(|_| played.seekable) else { return el };
    let scrub = played.scrub.clone();
    let track = scrub.read(cx).track.clone();
    let label = t(cx, "widgets.media.seek");
    let press = scrub.clone();
    let hover = scrub.clone();
    let pressed_track = track.clone();
    let (report, duration) = (timeline.updated_ms, timeline.duration_ms);
    el.role(Role::Slider)
        .aria_label(label)
        .on_hover(move |hovered, _, cx| {
            hover.update(cx, |s, cx| {
                s.hovered = *hovered;
                cx.notify();
            });
        })
        .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, _, cx| {
            let track = pressed_track.get();
            if !hit(track, e.position) {
                return;
            }
            // Not a drag of the card, nor a click on the cover under a ring.
            cx.stop_propagation();
            press.update(cx, |s, cx| {
                s.held = true;
                s.chosen = Some(Chosen { share: share_at(track, e.position), since: Instant::now(), report });
                cx.notify();
            });
        })
        .child(
            canvas(
                {
                    let track = track.clone();
                    move |bounds, _, _| track.set(bounds)
                },
                move |_, _, window, _| {
                    // Also while nothing is held: a quick click is released before the next frame.
                    let moves = scrub.clone();
                    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                        if phase != DispatchPhase::Capture || !moves.read(cx).held {
                            return;
                        }
                        moves.update(cx, |s, cx| {
                            let Some(chosen) = s.chosen.as_mut() else { return };
                            if e.pressed_button == Some(MouseButton::Left) {
                                let to = share_at(track.get(), e.position);
                                chosen.share = if ring { turn_ring(chosen.share, to) } else { to };
                            } else {
                                // The release went elsewhere: nothing was chosen.
                                s.held = false;
                                s.chosen = None;
                            }
                            cx.notify();
                        });
                    });
                    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture || e.button != MouseButton::Left || !scrub.read(cx).held {
                            return;
                        }
                        let share = scrub.update(cx, |s, cx| {
                            s.held = false;
                            cx.notify();
                            let chosen = s.chosen.as_mut()?;
                            chosen.since = Instant::now();
                            Some(chosen.share)
                        });
                        let Some(share) = share else { return };
                        super::command(MediaCommand::Seek((share * duration as f32) as u64));
                        // A player that ignores it: back to where the track really is.
                        let scrub = scrub.downgrade();
                        window
                            .spawn(cx, async move |cx| {
                                cx.background_executor().timer(SEEK_WAIT).await;
                                let _ = scrub.update(cx, |_, cx| cx.notify());
                            })
                            .detach();
                    });
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
}

/// The progress bar, `height` thick in its row: a press or drag chooses the position. Under the
/// pointer it grows and shows a knob.
pub fn seek_bar(
    kit: &Kit,
    id: &'static str,
    now: &Now,
    height: f32,
    played: &Played,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    const REACH: f32 = 14.0;
    let c = &kit.theme.tokens().colors;
    let share = played.share.unwrap_or(0.0).clamp(0.0, 1.0);
    let (hovered, held) = {
        let s = played.scrub.read(cx);
        (s.hovered, s.held)
    };
    let on = played.seekable && (hovered || held);
    let grown = animate(child_id(&id.into(), "grown"), f32::from(u8::from(on)), Transition::hover(cx), window, cx);
    let thick = height + 2.0 * grown;
    let knob = 10.0 * grown;
    let fill = hsla(now.accent);
    let zone = div()
        .absolute()
        .left_0()
        .top(kit.px((height - REACH) / 2.0))
        .w_full()
        .h(kit.px(REACH))
        .flex()
        .items_center()
        .when(played.seekable, |el| el.cursor_pointer())
        .child(bar(kit.px(thick), share, fill, hsla(c.track)).relative().w_full().when(grown > 0.01, |el| {
            el.child(
                div()
                    .absolute()
                    .left(relative(share))
                    .ml(kit.px(-knob / 2.0))
                    .top(kit.px((thick - knob) / 2.0))
                    .size(kit.px(knob))
                    .rounded_full()
                    .bg(fill)
                    .shadow(vec![kit.drop(1.0, 3.0, c.shadow)]),
            )
        }));
    let zone = seekable(zone, id, now, played, false, |_, _| true, cx);
    div().relative().h(kit.px(height)).child(zone)
}

/// The progress ring over its cover, `side` wide: a press or drag on the ring itself chooses the
/// position. Draw it after the cover.
pub fn seek_ring(
    kit: &Kit,
    id: &'static str,
    now: &Now,
    (side, thickness): (f32, f32),
    played: &Played,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let share = played.share?;
    let held = played.scrub.read(cx).held;
    let grown = animate(child_id(&id.into(), "grown"), f32::from(u8::from(held)), Transition::hover(cx), window, cx);
    // The pointer reaches a little past the ring on both sides.
    let (outer, inner) = (f32::from(kit.px(side / 2.0 + 3.0)), f32::from(kit.px(side / 2.0 - thickness - 3.0)));
    let zone = div().absolute().top_0().left_0().size(kit.px(side)).child(ring(
        kit.px(side),
        kit.px(thickness * (1.0 + 0.4 * grown)),
        share,
        hsla(now.accent),
    ));
    let on_ring = move |track: Bounds<Pixels>, p: Point<Pixels>| {
        let c = track.center();
        let distance = f32::from(p.x - c.x).hypot(f32::from(p.y - c.y));
        (inner..=outer).contains(&distance)
    };
    Some(seekable(zone, id, now, played, true, on_ring, cx).into_any_element())
}

/// The icon of the app that plays, or a note in the accent.
pub fn source_icon(kit: &Kit, now: &Now, side: f32) -> AnyElement {
    match &now.icon {
        Some(icon) => AppIcon::new(ItemKind::App, Some(icon.clone())).size(side * kit.k).into_any_element(),
        None => Glyph::new("music").size(side * kit.k).color(hsla(now.accent)).into_any_element(),
    }
}

/// A bare icon that runs a media command; `color` while it works, faint while it cannot.
#[allow(clippy::too_many_arguments)]
pub fn transport(
    kit: &Kit,
    id: &'static str,
    glyph: &'static str,
    side: f32,
    color: Hsla,
    command: MediaCommand,
    enabled: bool,
    label: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id: ElementId = id.into();
    let on = enabled.then(|| handler(move |_, _| super::command(command)));
    let (el, i) = interactive(id.clone(), label, on, window, cx);
    let scale = if i.pressed { 0.9 } else { 1.0 + 0.12 * i.hover };
    let box_side = side * 1.4;
    let el = el
        .flex_none()
        .size(kit.px(box_side))
        // The hit box is larger than the icon; the layout keeps the icon's own size.
        .m(kit.px((side - box_side) / 2.0))
        .flex()
        .items_center()
        .justify_center()
        .when(enabled, |el| el.cursor_pointer())
        .child(Glyph::new(glyph).size(side * kit.k * scale).color(if enabled { color } else { color.opacity(0.35) }))
        .when(i.ring, |el| el.child(focus_ring(&kit.theme, kit.px(4.0), 1.0)));
    ui::measure(&id, el, window, cx).into_any_element()
}

/// The round accent play / pause button.
pub fn play_button(
    kit: &Kit,
    now: &Now,
    id: &'static str,
    (diameter, glyph): (f32, f32),
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id: ElementId = id.into();
    let playing = now.info.playing;
    let label = t(cx, if playing { "dock.media.pause" } else { "dock.media.play" });
    let on = Some(handler(|_, _| super::command(MediaCommand::TogglePlayPause)));
    let (el, i) = interactive(id.clone(), label, on, window, cx);
    let scale = if i.pressed { 0.94 } else { 1.0 + 0.05 * i.hover };
    let pop = glyph_pop(child_id(&id, "glyph"), playing, window, cx);
    let el = el.cursor_pointer().flex_none().size(kit.px(diameter)).flex().items_center().justify_center().child(
        div()
            .flex_none()
            .size(kit.px(diameter * scale))
            .rounded_full()
            .bg(hsla(now.accent))
            .shadow(vec![kit.drop(diameter * 0.1, diameter * 0.25, now.accent.with_opacity(0.4))])
            .flex()
            .items_center()
            .justify_center()
            .child(
                Glyph::new(if playing { "pause" } else { "playFilled" })
                    .size(glyph * kit.k * scale * pop)
                    .color(hsla(now.on_accent)),
            ),
    );
    let el = el.when(i.ring, |el| el.child(focus_ring(&kit.theme, kit.px(diameter / 2.0), 1.0)));
    ui::measure(&id, el, window, cx).into_any_element()
}

/// A top-down accent tint of a card.
pub fn tint(accent: zuno_core::tokens::Rgba, alpha: f32, until: f32) -> zuno_shell::gpui::Background {
    linear_gradient(
        180.,
        linear_color_stop(hsla(accent.with_opacity(alpha)), 0.0),
        linear_color_stop(hsla(accent.with_opacity(0.0)), until),
    )
}

#[derive(Default)]
struct Ticker {
    armed: Option<(Duration, Task<()>)>,
}

/// Draws the current view again after `every`. Drawing arms the next one, so nothing runs once
/// the view stops drawing this, or its window `hwnd` is hidden.
pub fn tick(id: &'static str, every: Duration, hwnd: isize, window: &mut Window, cx: &mut App) {
    let state = window.use_keyed_state(id, cx, |_, _| Ticker::default());
    if state.read(cx).armed.as_ref().is_some_and(|(d, _)| *d <= every) {
        return;
    }
    let view = window.current_view();
    let weak = state.downgrade();
    let task = cx.spawn(async move |cx| {
        cx.background_executor().timer(every).await;
        cx.update(|cx| {
            let _ = weak.update(cx, |ticker, _| ticker.armed = None);
            if super::is_shown(hwnd) {
                cx.notify(view);
            }
        });
    });
    state.update(cx, |ticker, _| ticker.armed = Some((every, task)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use zuno_core::tokens::CubicBezier;
    use zuno_shell::gpui::size;

    const LINEAR: Transition = Transition { duration: Duration::from_millis(100), easing: CubicBezier::LINEAR };

    #[test]
    fn the_shown_position_glides_over_jumps_only() {
        let start = Instant::now();
        let mut scrub = Scrub { at: 0.10, ..Scrub::default() };
        // One second of a 200 s track.
        assert_eq!(scrub.follow(0.105, 200_000.0, LINEAR, start), (0.105, false));
        let (shown, moving) = scrub.follow(0.605, 200_000.0, LINEAR, start);
        assert!((shown - 0.105).abs() < 1e-4 && moving, "a seek starts from where the bar was");
        let (shown, _) = scrub.follow(0.605, 200_000.0, LINEAR, start + Duration::from_millis(50));
        assert!((shown - 0.355).abs() < 1e-3);
        assert_eq!(scrub.follow(0.605, 200_000.0, LINEAR, start + Duration::from_millis(100)), (0.605, false));
    }

    #[test]
    fn a_chosen_position_waits_for_the_next_report_but_not_forever() {
        let since = Instant::now();
        let chosen = Some(Chosen { share: 0.7, since, report: 5 });
        let mut scrub = Scrub { chosen, held: true, ..Scrub::default() };
        assert_eq!(scrub.pending(6, since + SEEK_WAIT), Some(0.7), "held: it follows the pointer");
        scrub.held = false;
        assert_eq!(scrub.pending(5, since), Some(0.7));
        assert_eq!(scrub.pending(6, since), None, "the player answered");
        scrub.chosen = chosen;
        assert_eq!(scrub.pending(5, since + SEEK_WAIT), None);
    }

    #[test]
    fn bars_and_rings_read_the_share_under_the_pointer() {
        let track = Bounds::new(point(px(100.0), px(50.0)), size(px(200.0), px(200.0)));
        assert_eq!(share_on_bar(track, point(px(150.0), px(0.0))), 0.25);
        assert_eq!(share_on_bar(track, point(px(20.0), px(0.0))), 0.0);
        let near = |p: (f32, f32), share: f32| (share_on_ring(track, point(px(p.0), px(p.1))) - share).abs() < 1e-3;
        assert!(near((200.0, 50.0), 0.0) && near((300.0, 150.0), 0.25) && near((200.0, 250.0), 0.5));
        assert_eq!((turn_ring(0.98, 0.02), turn_ring(0.02, 0.98), turn_ring(0.4, 0.5)), (1.0, 0.0, 0.5));
    }
}

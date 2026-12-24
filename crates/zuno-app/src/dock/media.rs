//! The Music widget in the dock: the well (cover, title, the chosen buttons over an accent glow)
//! and the hover preview with progress and the player's volume. Volume is read when the preview
//! opens and written from one short-lived thread; nothing runs while the preview is closed.

use std::{cell::Cell, rc::Rc, sync::mpsc, time::Instant};
use zuno_core::tokens::sizes::{WELL_HEIGHT, WELL_PAD_X};
use zuno_ui::style::Feedback as _;

use zuno_core::{
    config::PreviewMode,
    dock::{
        media::{MediaCommand, Repeat},
        volume,
    },
    tokens::Shadow,
    widgets::media::{ArtworkLook, WellShows},
};
use zuno_shell::gpui::{
    App, Bounds, Context, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement as _, Pixels, Point, Role, ScrollEvent, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Window, canvas, div, img, point, prelude::FluentBuilder as _, px, relative, size,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::{t, t_with},
    motion::{Transition, animate},
    theme::hsla,
};

use super::{
    Control, Dock, Mode,
    flyout::{self, Card, Kind},
    layout,
};
use crate::{
    hub::ui::NavTargets,
    state::Store,
    widgets::kinds::media::{self as music, Artwork, Blob, Now, parts::Kit},
};

const PREVIEW_W: f32 = zuno_core::tokens::sizes::preview::NARROW;
/// One wheel notch.
const VOLUME_STEP: f32 = 0.05;

/// The dock's Music state.
#[derive(Default)]
pub struct State {
    pub art: Artwork,
    /// When the preview opened.
    preview: Option<Instant>,
    /// The last level read; kept between previews so the slider never starts from zero.
    volume: Option<f32>,
    /// The volume slider is held: it follows the pointer over the whole preview.
    sliding: bool,
    writer: Option<mpsc::Sender<(String, f32)>>,
    /// The volume track as last painted.
    track: Rc<Cell<Bounds<Pixels>>>,
    /// The well, where the wheel changes the volume.
    pub well: Option<Bounds<Pixels>>,
    wheel: super::wheel::WheelSteps,
}

/// Pushes hit rectangles for the Music well, ending with a full-well [`Control::Media`] fallback
/// so right-clicking anywhere on the well (idle or playing, including margins and disabled buttons)
/// always resolves to the Music widget.
fn push_media_hits(
    playing: bool,
    media: &layout::Media,
    buttons: &[(Control, bool)],
    (x, well_y, w): (f32, f32, f32),
    z: f32,
    hits: &mut Vec<(Control, Bounds<Pixels>)>,
) {
    let u = |v: f32| v * z;
    let rect = |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
    if playing {
        let info_w = u(layout::media_info_width(media));
        hits.push((Control::Track, rect(x + u(4.0), well_y, info_w, u(WELL_HEIGHT))));
        if media.buttons > 0 {
            let start = u(4.0) + info_w + u(layout::CONTROLS_LEAD);
            for (k, &(control, enabled)) in buttons.iter().enumerate() {
                if enabled {
                    let bx = start + k as f32 * u(layout::CONTROL);
                    hits.push((control, rect(x + bx, well_y, u(layout::CONTROL), u(WELL_HEIGHT))));
                }
            }
        }
    }
    hits.push((Control::Media, rect(x, well_y, w, u(WELL_HEIGHT))));
}

/// What the row layout needs of the well: whether it has a text column and its button count.
/// Both come from the settings only, so the well keeps its width whatever plays (or nothing).
pub(super) fn measure(media: Option<&zuno_core::dock::view::MediaView>, cx: &App) -> Option<layout::Media> {
    media?;
    let settings = music::settings(cx);
    let text = settings.dock_shows != WellShows::Artwork;
    let b = settings.buttons;
    let buttons = match settings.dock_shows {
        WellShows::ArtworkControls => {
            [b.shuffle, b.previous, b.play_pause, b.next, b.repeat].iter().filter(|b| **b).count()
        }
        _ => 0,
    };
    Some(layout::Media { text, buttons })
}

impl Dock {
    pub(super) fn open_preview(&mut self, cx: &mut Context<Self>) {
        if self.mode != Mode::Expanded {
            return;
        }
        let Some(source) = self.media.as_ref().map(|m| m.source.clone()) else { return };
        self.notch.kill_timer(super::TIMER_GRACE);
        self.music.preview = Some(Instant::now());
        let level = cx.background_executor().spawn(async move { volume::get(&source) });
        cx.spawn(async move |this, cx| {
            let level = level.await;
            let _ = this.update(cx, |dock, cx| {
                dock.music.volume = level;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn preview_open(&self) -> bool {
        self.music.preview.is_some()
    }

    pub(super) fn close_preview(&mut self) {
        self.music.preview = None;
        self.music.sliding = false;
        // Ends the writer thread.
        self.music.writer = None;
    }

    /// The wheel over the well changes the player's volume: one step per notch, or per stretch
    /// of a touchpad pan.
    pub(super) fn media_wheel(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) -> bool {
        if !self.music.well.is_some_and(|b| b.contains(&self.on_screen(e.position)))
            || !music::settings(cx).scroll_volume
        {
            return false;
        }
        let Some(source) = self.media.as_ref().map(|m| m.source.clone()) else { return false };
        let steps = self.music.wheel.feed(e.delta, e.touch_phase, false, Instant::now());
        if steps == 0 {
            return true;
        }
        // Wheel up (a negative step) turns it up.
        let step = -VOLUME_STEP * steps as f32;
        let level = cx.background_executor().spawn(async move { volume::nudge(&source, step) });
        cx.spawn(async move |this, cx| {
            let level = level.await;
            let _ = this.update(cx, |dock, cx| {
                dock.music.volume = level;
                cx.notify();
            });
        })
        .detach();
        true
    }

    fn set_volume_at(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let track = self.music.track.get();
        let width = f32::from(track.size.width);
        let Some(source) = self.media.as_ref().map(|m| m.source.clone()) else { return };
        if width <= 0.0 {
            return;
        }
        let level = (f32::from(at.x - track.origin.x) / width).clamp(0.0, 1.0);
        self.music.volume = Some(level);
        let writer = self.music.writer.get_or_insert_with(|| {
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
        let _ = writer.send((source, level));
        cx.notify();
    }

    /// The well's content over `well` (the carved background, `w` css px wide), with its hit areas.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn media_well(
        &mut self,
        mut well: zuno_shell::gpui::Stateful<zuno_shell::gpui::Div>,
        media: &layout::Media,
        (x, well_y, w): (f32, f32, f32),
        theme: &Theme,
        hits: &mut Vec<(Control, Bounds<Pixels>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> zuno_shell::gpui::Stateful<zuno_shell::gpui::Div> {
        let z = theme.tokens().ui_scale;
        let u = |v: f32| v * z;
        let rect = |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        let c = &theme.tokens().colors;
        self.music.well = Some(rect(x, well_y, w, u(WELL_HEIGHT)));
        let kit = Kit::new(theme.clone(), 1.0);
        let text_x = u(4.0 + layout::ART + layout::MEDIA_GAP);
        let line = |top: f32, size: f32, text: SharedString, width: f32| {
            div()
                .absolute()
                .left(px(text_x))
                .top(px(u(top)))
                .w(px(u(width)))
                .h(px(u(13.0)))
                .text_size(px(u(size)))
                .line_height(px(u(13.0)))
                .truncate()
                .child(text)
        };
        let Some(info) = self.media.clone() else {
            push_media_hits(false, media, &[], (x, well_y, w), z, hits);
            let note = Glyph::new("music").size(16.0).color(hsla(c.text_secondary));
            // Nothing plays: the note and the idle text take the whole well, buttons' room included.
            let idle = (w / z - 4.0 - layout::ART - layout::MEDIA_GAP - WELL_PAD_X).max(0.0);
            return well
                .child(div().absolute().left(px(u(9.0))).top(px(u(9.0))).child(note))
                .child(line(10.5, 11.0, t(cx, "widgets.media.idle"), idle).text_color(hsla(c.text_secondary)));
        };
        let now = Now::of(&info, theme, cx).glide_accent("well-accent", window, cx);
        let arrival = music::parts::track_arrival("well-title", &now, window, cx);
        let pop = music::parts::glyph_pop("well-play", info.playing, window, cx);
        let glow_w = (w / z).min(110.0);
        let opacity = if theme.tokens().dock.well_glow > 0.5 { 0.5 } else { 0.35 };
        let device = (
            (u(glow_w) * window.scale_factor() / 2.0).round() as u32,
            (u(WELL_HEIGHT) * window.scale_factor() / 2.0).round() as u32,
        );
        let accent = now.accent;
        let scale = device.0 as f32 / glow_w;
        let stamp = music::image_stamp(&[
            u64::from(u32::from_be_bytes([accent.r, accent.g, accent.b, 0])),
            (opacity * 100.0) as u64,
        ]);
        let glow = self.music.art.image("well-glow", device, stamp, window, |gw, gh| {
            let blob = Blob { x: -14.0, y: -16.0, w: 84.0, h: 66.0, blur: 18.0, opacity };
            music::glow_pixels(accent, &[blob], gw, gh, scale)
        });
        well = well.child(
            img(glow)
                .absolute()
                .left_0()
                .top_0()
                .w(px(u(glow_w)))
                .h(px(u(WELL_HEIGHT)))
                .object_fit(zuno_shell::gpui::ObjectFit::Fill)
                .rounded(px(u(theme.tokens().dock.well_radius))),
        );
        let cover = music::parts::cover(
            &kit,
            &now,
            &mut self.music.art,
            ("well-record", "well-art"),
            layout::ART,
            5.0,
            false,
            0,
            window,
        );
        well = well.child(cover.absolute().left(px(u(4.0))).top(px(u(4.0))));
        if media.text {
            let width = layout::MEDIA_TEXT;
            if info.artist.is_empty() {
                well = well.child(
                    line(10.5, 11.0, info.title.clone().into(), width).font_weight(theme.semibold()).opacity(arrival),
                );
            } else {
                well = well
                    .child(
                        line(4.0, 11.0, info.title.clone().into(), width)
                            .font_weight(theme.semibold())
                            .opacity(arrival),
                    )
                    .child(
                        line(17.0, 10.0, info.artist.clone().into(), width)
                            .text_color(hsla(c.text_secondary))
                            .opacity(arrival),
                    );
            }
        }
        let info_w = u(layout::media_info_width(media));
        if media.buttons == 0 {
            push_media_hits(true, media, &[], (x, well_y, w), z, hits);
            return well;
        }
        let b = now.settings.buttons;
        let hover = Transition::hover(cx);
        let enter = Transition::enter(cx);
        let toggled = |on: bool| if on { hsla(now.accent) } else { hsla(c.glyph) };
        let buttons = [
            (
                b.shuffle,
                Control::Shuffle,
                "shuffle",
                13.0,
                info.can_shuffle,
                toggled(info.shuffle),
                "widgets.media.shuffle",
            ),
            (b.previous, Control::Previous, "previous", 12.0, info.can_previous, hsla(c.glyph), "dock.media.previous"),
            (
                b.play_pause,
                Control::PlayPause,
                if info.playing { "pause" } else { "playFilled" },
                14.0,
                true,
                hsla(c.glyph),
                if info.playing { "dock.media.pause" } else { "dock.media.play" },
            ),
            (b.next, Control::Next, "next", 12.0, info.can_next, hsla(c.glyph), "dock.media.next"),
            (
                b.repeat,
                Control::Repeat,
                if info.repeat == Repeat::One { "repeatOne" } else { "repeat" },
                13.0,
                info.can_repeat,
                toggled(info.repeat != Repeat::Off),
                "widgets.media.repeat",
            ),
        ];
        let start = u(4.0) + info_w + u(layout::CONTROLS_LEAD);
        let mut hit_buttons = Vec::with_capacity(media.buttons);
        for (k, (_, control, glyph, glyph_size, enabled, color, key)) in buttons.into_iter().filter(|b| b.0).enumerate()
        {
            let bx = start + k as f32 * u(layout::CONTROL);
            let hot = enabled && self.hot(control);
            let grow = animate(("media-scale", k), if hot { 1.10 } else { 1.0 }, enter, window, cx);
            let press =
                animate(("media-press", k), if enabled && self.active(control) { 0.9 } else { 1.0 }, hover, window, cx);
            well = well.child(
                div()
                    .id(("media-control", k))
                    .role(Role::Button)
                    .aria_label(t(cx, key))
                    .absolute()
                    .left(px(bx))
                    .top_0()
                    .w(px(u(layout::CONTROL)))
                    .h(px(u(WELL_HEIGHT)))
                    .opacity(if enabled { 1.0 } else { 0.35 })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Glyph::new(glyph)
                            .size(glyph_size * grow * press * if control == Control::PlayPause { pop } else { 1.0 })
                            .color(color),
                    ),
            );
            hit_buttons.push((control, enabled));
        }
        push_media_hits(true, media, &hit_buttons, (x, well_y, w), z, hits);
        well
    }

    pub(super) fn media_click(&mut self, control: Control, cx: &mut Context<Self>) {
        match control {
            Control::Previous => music::command(MediaCommand::Previous),
            Control::PlayPause => music::command(MediaCommand::TogglePlayPause),
            Control::Next => music::command(MediaCommand::Next),
            Control::Shuffle => music::command(MediaCommand::ToggleShuffle),
            Control::Repeat => music::command(MediaCommand::CycleRepeat),
            Control::Track => self.open_current_player(cx),
            _ => {}
        }
    }

    fn open_current_player(&mut self, cx: &mut Context<Self>) {
        if !music::added(&Store::of(cx).config).is_some_and(|s| s.click_opens) {
            return;
        }
        if let Some(source) = self.media.as_ref().map(|m| m.source.clone()) {
            self.hovered = None;
            self.close_all_previews(cx);
            self.hide_tooltip(cx);
            music::open_player(&source, cx);
        }
    }

    /// The hover preview under the well and the region it needs.
    pub(super) fn render_preview(
        &mut self,
        body_h: f32,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Card> {
        if !self.flyouts.shows(Kind::Media) {
            return None;
        }
        let info = self.media.clone()?;
        let well = self.music.well?;
        let z = theme.tokens().ui_scale;
        let u = |v: f32| px(v * z);
        let c = &theme.tokens().colors;
        let now = Now::of(&info, theme, cx).glide_accent("preview-accent", window, cx);
        let step = now.animate("music-preview", self.hwnd, true, window, cx);
        let kit = Kit::new(theme.clone(), 1.0);
        let round = now.look == ArtworkLook::Round;
        let played = music::parts::played("preview-played", &now, window, cx);
        let arrival = music::parts::track_arrival("preview-title", &now, window, cx);
        let art = &mut self.music.art;
        let cover = if round {
            let disc = music::parts::disc(&kit, &now, art, "preview-art", 50.0, step, window);
            div()
                .relative()
                .flex_none()
                .size(u(62.0))
                .child(disc.absolute().left(u(6.0)).top(u(6.0)))
                .children(music::parts::seek_ring(&kit, "preview-seek", &now, (62.0, 3.0), &played, window, cx))
        } else {
            let side = if now.look == ArtworkLook::Vinyl { 48.0 } else { 56.0 };
            music::parts::cover(&kit, &now, art, ("preview-record", "preview-art"), side, 8.0, true, step, window)
        };
        let title: SharedString = info.title.clone().into();
        let detail: SharedString = match (info.artist.is_empty(), info.album.is_empty()) {
            (false, false) => format!("{} · {}", info.artist, info.album).into(),
            (true, false) => info.album.clone().into(),
            _ => now.artist(cx),
        };
        let times = played.times.clone();
        // The ring shows the progress of a round cover, so its times go with the text.
        let ring_times = times
            .as_ref()
            .filter(|_| round)
            .or(played.choosing.as_ref().filter(|_| round))
            .map(|(elapsed, total)| t_with(cx, "widgets.media.timeOf", &[("elapsed", elapsed), ("total", total)]));
        let head = div()
            .flex()
            .items_center()
            .gap(u(if now.look == ArtworkLook::Vinyl { 10.0 } else { 12.0 }))
            .child(
                div()
                    .id("preview-cover")
                    .role(Role::Button)
                    .aria_label(t(cx, "widgets.media.openPlayer"))
                    .flex_none()
                    .dimming()
                    .child(cover)
                    .on_click(cx.listener(|this, _, _, cx| this.open_current_player(cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(u(2.0))
                    .opacity(arrival)
                    .child(
                        div()
                            .text_size(u(12.0))
                            .line_height(u(16.0))
                            .font_weight(theme.semibold())
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(u(11.0))
                            .line_height(u(15.0))
                            .text_color(hsla(c.text_secondary))
                            .truncate()
                            .child(detail),
                    )
                    .children(ring_times.map(|text| {
                        div()
                            .text_size(u(10.0))
                            .line_height(u(13.0))
                            .text_color(hsla(c.text_tertiary))
                            .truncate()
                            .child(text)
                    })),
            )
            .when(now.look != ArtworkLook::Vinyl, |el| el.child(music::parts::source_icon(&kit, &now, 16.0)));
        // The rows come from the settings only: a track without a duration keeps their room.
        let (bar_h, times_h) = (3.0, 13.0);
        let rows = [(now.settings.progress, bar_h), (now.settings.times, times_h)];
        let progress_h = if round || rows.iter().all(|r| !r.0) {
            None
        } else {
            let shown = rows.iter().filter(|r| r.0);
            Some(shown.clone().map(|r| r.1).sum::<f32>() + 4.0 * (shown.count() - 1) as f32)
        };
        let progress = progress_h.map(|h| {
            div()
                .h(u(h))
                .flex()
                .flex_col()
                .gap(u(4.0))
                .when(now.settings.progress, |el| {
                    el.child(music::parts::seek_bar(&kit, "preview-seek", &now, bar_h, &played, window, cx))
                })
                .children(times.map(|(elapsed, total)| {
                    div()
                        .flex()
                        .justify_between()
                        .text_size(u(10.0))
                        .line_height(u(times_h))
                        .text_color(hsla(c.text_tertiary))
                        .child(elapsed)
                        .child(total)
                }))
        });
        // The transport is always here: the well may show only the artwork.
        let play_d = 32.0;
        // The buttons register as arrow-key targets of the hub; the dock takes no keys.
        let nav = cx.default_global::<NavTargets>().0.len();
        let skip = |id, glyph, command, enabled, label, window: &mut Window, cx: &mut Context<Self>| {
            let label = t(cx, label);
            music::parts::transport(&kit, id, glyph, 16.0, hsla(c.glyph), command, enabled, label, window, cx)
        };
        let previous = skip(
            "preview-previous",
            "previous",
            MediaCommand::Previous,
            info.can_previous,
            "dock.media.previous",
            window,
            cx,
        );
        let play = music::parts::play_button(&kit, &now, "preview-play", (play_d, 14.0), window, cx);
        let next = skip("preview-next", "next", MediaCommand::Next, info.can_next, "dock.media.next", window, cx);
        cx.default_global::<NavTargets>().0.truncate(nav);
        let controls = div()
            .h(u(play_d))
            .flex()
            .items_center()
            .justify_center()
            .gap(u(22.0))
            .child(previous)
            .child(play)
            .child(next);
        // Under the pointer the knob is where it points; a wheel step or the first reading glides.
        let level = self.music.volume.map(|level| {
            let transition = if self.music.sliding { Transition::INSTANT } else { Transition::hover(cx) };
            animate("preview-level", level, transition, window, cx)
        });
        let knob = 12.0;
        let track = self.music.track.clone();
        let white = zuno_shell::gpui::white();
        let volume_row = div()
            .flex()
            .items_center()
            .gap(u(8.0))
            .child(Glyph::new("volume").size(14.0).color(hsla(c.text_secondary)))
            .child(
                div()
                    .id("preview-volume")
                    .role(Role::Slider)
                    .aria_label(t(cx, "widgets.media.volume"))
                    .flex_1()
                    .h(u(14.0))
                    .flex()
                    .items_center()
                    .rounded(u(4.0))
                    .pressable(theme)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, _, cx| {
                            this.music.sliding = true;
                            this.set_volume_at(e.position, cx);
                        }),
                    )
                    // Half the knob passes the end of the track.
                    .pr(u(knob / 2.0))
                    .child(
                        music::parts::bar(u(4.0), level.unwrap_or(0.0), hsla(c.glyph), hsla(c.track))
                            .relative()
                            .w_full()
                            .child(
                                canvas(move |bounds, _, _| track.set(bounds), |_, _, _, _| {})
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .size_full(),
                            )
                            .children(level.map(|level| {
                                div()
                                    .absolute()
                                    .left(relative(level))
                                    .ml(u(-knob / 2.0))
                                    .top(u((4.0 - knob) / 2.0))
                                    .size(u(knob))
                                    .rounded_full()
                                    .bg(white)
                                    .shadow(vec![
                                        theme.ring(c.stroke_strong),
                                        theme.shadow(&Shadow::new(0.0, 1.0, 2.0, c.shadow)),
                                    ])
                            })),
                    ),
            );
        let head_h = match now.look {
            ArtworkLook::Vinyl => 48.0,
            ArtworkLook::Square => 56.0,
            _ => 62.0,
        };
        let height = 12.0 + head_h + 10.0 + progress_h.map_or(0.0, |h| h + 10.0) + play_d + 10.0 + 14.0 + 12.0;
        let at = flyout::slot(f32::from(well.center().x), PREVIEW_W * z, body_h, self.screen_width(window), z);
        let element = div()
            .id("media-preview")
            .role(Role::Dialog)
            .aria_label(t(cx, "widgets.kind.media"))
            .w(u(PREVIEW_W))
            .p(u(zuno_core::tokens::sizes::preview::PAD))
            .flex()
            .flex_col()
            .gap(u(10.0))
            .text_color(hsla(c.text_primary))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if !this.music.sliding {
                    return;
                }
                if e.pressed_button == Some(MouseButton::Left) {
                    this.set_volume_at(e.position, cx);
                } else {
                    this.music.sliding = false;
                }
            }))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if *hovered {
                    this.notch.kill_timer(super::TIMER_GRACE);
                } else if this.preview_mode(cx) != PreviewMode::Click {
                    this.notch.set_timer(super::TIMER_GRACE, super::tokens::LEAVE_GRACE_MS);
                }
                cx.notify();
            }))
            .child(head)
            .children(progress)
            .child(controls)
            .child(volume_row);
        let bounds = Bounds::new(at, size(u(PREVIEW_W), u(height)));
        Some(Card::new(element.into_any_element(), bounds, theme))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::menu::widget_of;
    use zuno_core::widgets::WidgetKind;

    fn hit_at(hits: &[(Control, Bounds<Pixels>)], x: f32, y: f32) -> Option<Control> {
        let p = point(px(x), px(y));
        hits.iter().find(|(_, b)| b.contains(&p)).map(|(c, _)| *c)
    }

    #[test]
    fn idle_media_well_covers_full_rect_with_media_fallback() {
        let spec = layout::Media { text: true, buttons: 3 };
        let w = 206.0;
        let mut hits = Vec::new();
        push_media_hits(false, &spec, &[], (100.0, 7.0, w), 1.0, &mut hits);
        assert_eq!(hits.len(), 1);
        for dx in [0.5, 2.0, 50.0, 150.0, w - 0.5] {
            let hit = hit_at(&hits, 100.0 + dx, 20.0);
            assert_eq!(hit, Some(Control::Media), "dx={dx}");
            assert_eq!(hit.and_then(widget_of), Some(WidgetKind::Media));
        }
    }

    #[test]
    fn playing_media_well_keeps_controls_and_fills_gaps_with_fallback() {
        let spec = layout::Media { text: true, buttons: 3 };
        let w = 206.0;
        let buttons = [(Control::Previous, false), (Control::PlayPause, true), (Control::Next, false)];
        let mut hits = Vec::new();
        push_media_hits(true, &spec, &buttons, (100.0, 7.0, w), 1.0, &mut hits);
        // Left margin falls back to Control::Media.
        assert_eq!(hit_at(&hits, 101.0, 20.0), Some(Control::Media));
        // Artwork + text hits Control::Track.
        assert_eq!(hit_at(&hits, 120.0, 20.0), Some(Control::Track));
        // Disabled previous button falls back to Control::Media.
        let prev_x = 100.0 + 4.0 + layout::media_info_width(&spec) + layout::CONTROLS_LEAD + 5.0;
        assert_eq!(hit_at(&hits, prev_x, 20.0), Some(Control::Media));
        // Enabled play/pause button still wins over the fallback.
        let play_x = prev_x + layout::CONTROL;
        assert_eq!(hit_at(&hits, play_x, 20.0), Some(Control::PlayPause));
        // Right edge falls back to Control::Media.
        assert_eq!(hit_at(&hits, 100.0 + w - 1.0, 20.0), Some(Control::Media));
        // Every point maps to WidgetKind::Media.
        for x in (0..w as usize).step_by(3) {
            assert_eq!(hit_at(&hits, 100.0 + x as f32 + 0.5, 20.0).and_then(widget_of), Some(WidgetKind::Media));
        }
    }
}

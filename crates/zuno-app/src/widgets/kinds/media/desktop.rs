//! The desktop cards: a spinning round cover in its progress ring, a large square cover, or a
//! record on a turntable. Each is drawn at its design width and scaled to the S, M or L width.

use zuno_core::{
    dock::media::{MediaCommand, Repeat},
    tokens::{Rgba, Shadow},
    widgets::{
        WidgetKind,
        media::{ArtworkLook, Player},
    },
};
use zuno_shell::gpui::{
    AnyElement, App, IntoElement, ParentElement as _, PathBuilder, PathStyle, StrokeOptions, Styled as _,
    StyledImage as _, Window, canvas, div, img, linear_color_stop, linear_gradient, point, px,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::{t, t_with},
    motion::{Transition, animate},
    theme::hsla,
};

use super::{
    Artwork, Blob, Now, art,
    parts::{self, Kit, Played},
};
use crate::{hub::ui, state::Store};

pub fn radius(look: ArtworkLook) -> f32 {
    if look == ArtworkLook::Vinyl { 16.0 } else { 14.0 }
}

pub fn card(
    now: &Now,
    hwnd: isize,
    width: f32,
    art: &mut Artwork,
    theme: Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let step = now.animate("music-desktop", hwnd, uncovered(hwnd), window, cx);
    let design = match now.look {
        ArtworkLook::Square => 290.0,
        ArtworkLook::Vinyl => 260.0,
        _ => 300.0,
    };
    let rest = zuno_core::config::Config::desktop_widget(&Store::of(cx).config, WidgetKind::Media)
        .map_or(width, |w| w.size.width_for(WidgetKind::Media));
    let kit = Kit::new(theme, width / design).raster(rest / design);
    match now.look {
        ArtworkLook::Square => square(&kit, now, art, window, cx),
        ArtworkLook::Vinyl => turntable(&kit, now, art, step, window, cx),
        _ => round(&kit, now, art, step, window, cx),
    }
}

/// Nothing plays: the empty ring with its note over the text, in the middle of the card.
pub fn idle(width: f32, theme: Theme, cx: &App) -> AnyElement {
    let kit = Kit::new(theme, width / 240.0);
    let c = &kit.theme.tokens().colors;
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(kit.px(14.0))
        .p(kit.px(16.0))
        .child(
            div()
                .relative()
                .flex_none()
                .size(kit.px(72.0))
                .flex()
                .items_center()
                .justify_center()
                .child(parts::ring(kit.px(72.0), kit.px(3.0), 0.0, hsla(c.glyph)))
                .child(Glyph::new("music").size(28.0 * kit.k).color(hsla(c.text_secondary))),
        )
        .child(
            line(&kit, t(cx, "widgets.media.idle"), 13.0, 18.0)
                .w_full()
                .text_center()
                .text_color(hsla(c.text_secondary)),
        )
        .into_any_element()
}

/// Whether the card's window is on top at its own centre: a covered widget does not spin.
fn uncovered(hwnd: isize) -> bool {
    use windows::Win32::{
        Foundation::{HWND, POINT, RECT},
        UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetWindowRect, WindowFromPoint},
    };
    let window = HWND(hwnd as *mut _);
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(window, &mut rect) }.is_err() {
        return true;
    }
    let centre = POINT { x: (rect.left + rect.right) / 2, y: (rect.top + rect.bottom) / 2 };
    let top = unsafe { GetAncestor(WindowFromPoint(centre), GA_ROOT) };
    top == window
}

/// Soft accent shapes behind the card's content, clipped to the card.
fn glow(
    kit: &Kit,
    now: &Now,
    art: &mut Artwork,
    (w, h): (f32, f32),
    radius: f32,
    blobs: &[Blob],
    window: &mut Window,
) -> AnyElement {
    // Soft shapes need no device resolution.
    let size = (kit.device(w, window) / 2, kit.device(h, window) / 2);
    let scale = size.0 as f32 / w;
    let stamp = super::image_stamp(&[art::color_stamp(now.accent), blobs.len() as u64]);
    let accent = now.accent;
    let image = art.image("card-glow", size, stamp, window, |dw, dh| art::glow_pixels(accent, blobs, dw, dh, scale));
    img(image)
        .absolute()
        .left_0()
        .top_0()
        .size_full()
        .object_fit(zuno_shell::gpui::ObjectFit::Fill)
        .rounded(kit.px(radius))
        .into_any_element()
}

/// Shuffle, previous, play, next, repeat; `play` is the diameter of the play button.
fn controls(kit: &Kit, now: &Now, play: f32, window: &mut Window, cx: &mut App) -> AnyElement {
    let side = |v: f32| v * play / 50.0;
    let c = &kit.theme.tokens().colors;
    let info = &now.info;
    let toggled = |on: bool| if on { hsla(now.accent) } else { hsla(c.text_tertiary) };
    let main = hsla(c.glyph);
    let shuffle = parts::transport(
        kit,
        "music-shuffle",
        "shuffle",
        side(18.0),
        toggled(info.shuffle),
        MediaCommand::ToggleShuffle,
        info.can_shuffle,
        t(cx, "widgets.media.shuffle"),
        window,
        cx,
    );
    let previous = parts::transport(
        kit,
        "music-previous",
        "previous",
        side(22.0),
        main,
        MediaCommand::Previous,
        info.can_previous,
        t(cx, "dock.media.previous"),
        window,
        cx,
    );
    let play = parts::play_button(kit, now, "music-play", (play, side(22.0)), window, cx);
    let next = parts::transport(
        kit,
        "music-next",
        "next",
        side(22.0),
        main,
        MediaCommand::Next,
        info.can_next,
        t(cx, "dock.media.next"),
        window,
        cx,
    );
    let repeat = parts::transport(
        kit,
        "music-repeat",
        if info.repeat == Repeat::One { "repeatOne" } else { "repeat" },
        side(18.0),
        toggled(info.repeat != Repeat::Off),
        MediaCommand::CycleRepeat,
        info.can_repeat,
        t(cx, "widgets.media.repeat"),
        window,
        cx,
    );
    div()
        .w_full()
        .flex()
        .justify_between()
        .items_center()
        .px(kit.px(6.0))
        .child(shuffle)
        .child(previous)
        .child(play)
        .child(next)
        .child(repeat)
        .into_any_element()
}

/// A line of the card's own height, so the card measures the same whatever the text.
fn line(kit: &Kit, text: impl Into<zuno_shell::gpui::SharedString>, size: f32, height: f32) -> zuno_shell::gpui::Div {
    ui::ellipsis(text).flex_none().h(kit.px(height)).line_height(kit.px(height)).text_size(kit.text(size))
}

fn time_row(kit: &Kit, played: &Played) -> Option<zuno_shell::gpui::Div> {
    let c = &kit.theme.tokens().colors;
    let (elapsed, total) = played.times.clone()?;
    Some(
        div()
            .flex()
            .justify_between()
            .text_size(kit.text(10.0))
            .line_height(kit.px(13.0))
            .text_color(hsla(c.text_tertiary))
            .child(elapsed)
            .child(total),
    )
}

/// The progress bar with the times under it.
fn progress(kit: &Kit, now: &Now, height: f32, window: &mut Window, cx: &mut App) -> Option<zuno_shell::gpui::Div> {
    let played = parts::played("music-played", now, window, cx);
    let bar = played.share.map(|_| parts::seek_bar(kit, "music-seek", now, height, &played, window, cx));
    let times = time_row(kit, &played);
    (bar.is_some() || times.is_some()).then(|| div().flex().flex_col().gap(kit.px(4.0)).children(bar).children(times))
}

fn round(kit: &Kit, now: &Now, art: &mut Artwork, step: u16, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &kit.theme.tokens().colors;
    let blobs = [
        Blob { x: -60.0, y: -80.0, w: 280.0, h: 240.0, blur: 60.0, opacity: 0.2 },
        Blob { x: 160.0, y: 120.0, w: 240.0, h: 220.0, blur: 60.0, opacity: 0.12 },
    ];
    let behind = glow(kit, now, art, (300.0, 374.0), 14.0, &blobs, window);
    let hole = 20.0;
    let disc = parts::disc(kit, now, art, "desktop-art", 168.0, step, window).child(
        div()
            .absolute()
            .left(kit.px((168.0 - hole) / 2.0))
            .top(kit.px((168.0 - hole) / 2.0))
            .size(kit.px(hole))
            .rounded_full()
            .bg(hsla(c.card_solid))
            .shadow(vec![kit.theme.ring(c.stroke)]),
    );
    let cover = super::opens_player("music-open", now, disc, window, cx);
    let played = parts::played("music-played", now, window, cx);
    let ringed = div()
        .relative()
        .flex_none()
        .size(kit.px(184.0))
        .child(div().absolute().left(kit.px(8.0)).top(kit.px(8.0)).child(cover))
        .children(parts::seek_ring(kit, "music-seek", now, (184.0, 5.0), &played, window, cx));
    let arrival = parts::track_arrival("music-title", now, window, cx);
    // While a position is being chosen its time takes the artist's line.
    let detail = match &played.choosing {
        Some((elapsed, total)) => t_with(cx, "widgets.media.timeOf", &[("elapsed", elapsed), ("total", total)]),
        None => now.artist(cx),
    };
    let controls = controls(kit, now, 50.0, window, cx);
    div()
        .relative()
        .w_full()
        .h_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_between()
        .gap(kit.px(12.0))
        .p(kit.px(20.0))
        .child(behind)
        .child(div().w_full().h(kit.px(18.0)).flex().items_center().child(parts::source_icon(kit, now, 18.0)))
        .child(ringed)
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(kit.px(2.0))
                .opacity(arrival)
                .child(
                    line(kit, now.info.title.clone(), 17.0, 22.0)
                        .w_full()
                        .text_center()
                        .font_weight(zuno_shell::gpui::FontWeight::BOLD),
                )
                .child(line(kit, detail, 12.0, 16.0).w_full().text_center().text_color(hsla(c.text_secondary))),
        )
        .child(controls)
        .into_any_element()
}

fn square(kit: &Kit, now: &Now, art: &mut Artwork, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &kit.theme.tokens().colors;
    let badge_name = match now.player {
        Player::YoutubeMusic => Some("Music".into()),
        Player::Spotify | Player::AppleMusic => Some(super::player_name(now.player, cx)),
        Player::Browser | Player::Other => now.app_name.clone(),
    };
    // A label on the cover, not a capsule: small corners, like every control.
    let badge = div()
        .absolute()
        .left(kit.px(10.0))
        .top(kit.px(10.0))
        .h(kit.px(24.0))
        .flex()
        .items_center()
        .gap(kit.px(5.0))
        .px(kit.px(8.0))
        .rounded(kit.px(4.0))
        .bg(zuno_shell::gpui::white().opacity(0.9))
        .text_size(kit.text(10.0))
        .font_weight(kit.theme.semibold())
        .text_color(hsla(Rgba { r: 0x14, g: 0x19, b: 0x22, a: 255 }))
        .child(parts::source_icon(kit, now, 12.0))
        .children(badge_name.map(|name| ui::ellipsis(name).max_w(kit.px(160.0))));
    let picture = parts::picture(kit, now, art, "desktop-art", (258.0, 174.0), 10.0, 0, window)
        .relative()
        .shadow(vec![kit.drop(10.0, 24.0, now.accent.with_opacity(0.35))])
        .child(badge);
    let cover = super::opens_player("music-open", now, picture, window, cx);
    let detail: zuno_shell::gpui::SharedString = if now.info.album.is_empty() {
        now.artist(cx)
    } else {
        format!("{} · {}", now.artist(cx), now.info.album).into()
    };
    let controls = controls(kit, now, 50.0, window, cx);
    div()
        .w_full()
        .h_full()
        .flex()
        .flex_col()
        .justify_between()
        .gap(kit.px(10.0))
        .p(kit.px(16.0))
        .rounded(kit.px(14.0))
        .bg(parts::tint(now.accent, 0.18, 0.6))
        .child(cover)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(kit.px(2.0))
                .opacity(parts::track_arrival("music-title", now, window, cx))
                .child(line(kit, now.info.title.clone(), 16.0, 21.0).font_weight(zuno_shell::gpui::FontWeight::BOLD))
                .child(line(kit, detail, 12.0, 16.0).text_color(hsla(c.text_secondary))),
        )
        .children(progress(kit, now, 4.0, window, cx))
        .child(controls)
        .into_any_element()
}

const fn rgb(value: u32) -> Rgba {
    Rgba { r: (value >> 16) as u8, g: (value >> 8) as u8, b: value as u8, a: 255 }
}

/// The turntable's own colours: it is an object, the same in every theme.
const DECK_TOP: Rgba = rgb(0xF1F3F7);
const DECK_BOTTOM: Rgba = rgb(0xD8DDE5);
const PLATTER_TOP: Rgba = rgb(0xC9CED6);
const PLATTER_BOTTOM: Rgba = rgb(0x9AA1AD);
const STEEL: Rgba = rgb(0xAEB5C1);
const KNOB: Rgba = rgb(0xB9C0CC);
const DARK: Rgba = rgb(0x535B69);
const PIVOT: Rgba = rgb(0x262D3A);
const INK: Rgba = rgb(0x1B263B);

type Point2 = (f32, f32);

/// The tonearm on its rest (0) and on the record (1): start, elbow and needle, deck px. The
/// counterweight sits on the start.
fn arm(on: f32) -> [Point2; 3] {
    let mix = |a: Point2, b: Point2| (a.0 + (b.0 - a.0) * on, a.1 + (b.1 - a.1) * on);
    [mix((198.7, 6.0), (213.2, 8.6)), mix((206.0, 128.0), (140.0, 116.0)), mix((206.8, 142.0), (131.6, 128.3))]
}

pub(super) fn deck(
    kit: &Kit,
    now: &Now,
    art: &mut Artwork,
    step: u16,
    window: &mut Window,
    cx: &mut App,
) -> zuno_shell::gpui::Div {
    let playing = now.info.playing;
    let on = animate("music-arm", f32::from(u8::from(playing)), Transition::spring(cx), window, cx);
    let dot = |x: f32, y: f32, d: f32, color: Rgba| {
        div().absolute().left(kit.px(x)).top(kit.px(y)).size(kit.px(d)).rounded_full().bg(hsla(color))
    };
    let gradient = |top: Rgba, bottom: Rgba| {
        linear_gradient(180., linear_color_stop(hsla(top), 0.0), linear_color_stop(hsla(bottom), 1.0))
    };
    let record = parts::vinyl(kit, now, art, ("desktop-record", "desktop-label"), 144.0, step, window);
    let record = super::opens_player("music-open", now, record, window, cx);
    let [start, elbow, needle] = arm(on);
    let k = f32::from(kit.px(1.0));
    let lines = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let at = |p: (f32, f32)| point(bounds.origin.x + px(p.0 * k), bounds.origin.y + px(p.1 * k));
            let mut stroke = |from: (f32, f32), to: (f32, f32), width: f32, color: zuno_shell::gpui::Hsla| {
                let mut path = PathBuilder::fill().with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: width * k,
                    line_cap: zuno_shell::gpui::LineCap::Round,
                    ..StrokeOptions::default()
                }));
                path.add_polygon(&[at(from), at(to)], false);
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            // The arm's shadow, then the arm and its head.
            let shadow = hsla(INK.with_opacity(0.18));
            stroke((start.0 + 2.0, start.1 + 4.0), (elbow.0 + 2.0, elbow.1 + 4.0), 4.0, shadow);
            stroke(start, elbow, 4.0, hsla(STEEL));
            stroke(elbow, needle, 8.0, hsla(DARK));
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full();
    let speed = |color: Rgba| div().w(kit.px(14.0)).h(kit.px(8.0)).rounded(kit.px(2.0)).bg(hsla(color));
    div()
        .relative()
        .flex_none()
        .w(kit.px(236.0))
        .h(kit.px(172.0))
        .rounded(kit.px(14.0))
        .border_1()
        .border_color(zuno_shell::gpui::white())
        .bg(gradient(DECK_TOP, DECK_BOTTOM))
        .shadow(vec![
            kit.theme.shadow(&Shadow::inset(0.0, -2.0 * kit.k, 0.0, INK.with_opacity(0.12))),
            kit.drop(2.0, 4.0, INK.with_opacity(0.15)),
        ])
        .child(
            div()
                .absolute()
                .left(kit.px(13.0))
                .top(kit.px(7.0))
                .size(kit.px(156.0))
                .rounded_full()
                .bg(gradient(PLATTER_TOP, PLATTER_BOTTOM))
                .shadow(vec![kit.drop(3.0, 6.0, INK.with_opacity(0.25))]),
        )
        .child(div().absolute().left(kit.px(19.0)).top(kit.px(13.0)).child(record))
        .child(dot(200.0, 130.0, 10.0, KNOB).border_1().border_color(zuno_shell::gpui::white()))
        .child(
            dot(184.0, 12.0, 30.0, rgb(0xE4E7EC)).border_1().border_color(hsla(PLATTER_BOTTOM)).shadow(vec![kit.drop(
                2.0,
                4.0,
                INK.with_opacity(0.2),
            )]),
        )
        .child(lines)
        .child(dot(start.0 - 8.0, start.1 - 8.0, 14.0, DARK).border_1().border_color(hsla(rgb(0x8A92A0))))
        .child(dot(194.0, 22.0, 10.0, PIVOT))
        .child(
            div()
                .absolute()
                .left(kit.px(185.0))
                .top(kit.px(149.0))
                .flex()
                .gap(kit.px(3.0))
                .child(speed(if playing { now.accent } else { KNOB }))
                .child(speed(KNOB)),
        )
}

fn turntable(kit: &Kit, now: &Now, art: &mut Artwork, step: u16, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &kit.theme.tokens().colors;
    let blobs = [Blob { x: -40.0, y: 120.0, w: 240.0, h: 180.0, blur: 60.0, opacity: 0.16 }];
    let behind = glow(kit, now, art, (260.0, 325.0), 16.0, &blobs, window);
    let deck = deck(kit, now, art, step, window, cx);
    let controls = controls(kit, now, 42.0, window, cx);
    div()
        .relative()
        .w_full()
        .h_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_between()
        .gap(kit.px(6.0))
        .px(kit.px(12.0))
        .py(kit.px(14.0))
        .child(behind)
        .child(deck)
        .child(
            div()
                .flex_none()
                .w_full()
                .px(kit.px(4.0))
                .flex()
                .flex_col()
                .gap(kit.px(1.0))
                .opacity(parts::track_arrival("music-title", now, window, cx))
                .child(line(kit, now.info.title.clone(), 14.0, 19.0).font_weight(zuno_shell::gpui::FontWeight::BOLD))
                .child(line(kit, now.artist(cx), 11.0, 15.0).text_color(hsla(c.text_secondary))),
        )
        .children(progress(kit, now, 3.0, window, cx).map(|el| el.w_full().px(kit.px(4.0))))
        .child(controls)
        .into_any_element()
}

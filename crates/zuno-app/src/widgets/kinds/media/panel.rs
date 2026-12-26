//! The panel card. Small is the designed strip: cover, track, play and progress. Medium gives the
//! cover room and adds previous, next and the volume. Large puts the cover on stage (its ring, the
//! picture or the turntable) over every control. The look decides what holds the progress: a round
//! cover its ring, the others a bar.

use zuno_core::{
    dock::media::{MediaCommand, Repeat},
    widgets::{WidgetSize, media::ArtworkLook},
};
use zuno_shell::gpui::{
    AnyElement, App, Div, Hsla, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::t,
    motion::{self, Transition, animate_from},
    style::Numeric as _,
    theme::hsla,
};

use super::{
    Artwork, Now, desktop, opens_player,
    parts::{self, Kit, Played},
    volume,
};
use crate::hub::ui;

/// The cover of a track without a progress bar takes the bar's room.
const BAR_ROOM: f32 = 14.0;

pub fn card(now: &Now, size: WidgetSize, hwnd: isize, art: &mut Artwork, window: &mut Window, cx: &mut App) -> Div {
    // The cover stands still: a frame here draws the whole hub.
    now.follow("music-panel", hwnd, window, cx);
    let kit = Kit::new(Theme::for_window(window, cx).clone(), 1.0);
    let played = parts::played("music-played", now, window, cx);
    let (pad, content) = match size {
        WidgetSize::Small => (10.0, small(&kit, now, &played, art, window, cx)),
        WidgetSize::Medium => (12.0, medium(&kit, now, &played, art, window, cx)),
        WidgetSize::Large => (14.0, large(&kit, now, &played, art, window, cx)),
    };
    let strength = if size == WidgetSize::Small { 0.12 } else { 0.18 };
    content
        .size_full()
        .min_h_0()
        .flex()
        .flex_col()
        .justify_between()
        .p(kit.px(pad))
        .rounded(kit.px(kit.theme.card_radius()))
        .bg(parts::tint(now.accent, strength, 1.0))
}

/// Title over artist, `size` px the title.
fn track(kit: &Kit, now: &Now, size: f32, lines: usize, window: &mut Window, cx: &mut App) -> Div {
    let c = &kit.theme.tokens().colors;
    let title = now.info.title.clone();
    let title = if lines > 1 { div().w_full().line_clamp(lines).child(title) } else { ui::ellipsis(title).flex_none() };
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(kit.px(1.0))
        .opacity(parts::track_arrival("music-title", now, window, cx))
        .child(title.text_size(kit.px(size)).line_height(kit.px(size * 1.3)).font_weight(kit.theme.semibold()))
        .child(
            ui::ellipsis(now.artist(cx))
                .flex_none()
                .text_size(kit.px(11.0))
                .line_height(kit.px(15.0))
                .text_color(hsla(c.text_secondary)),
        )
}

fn time(kit: &Kit, text: SharedString) -> Div {
    let c = &kit.theme.tokens().colors;
    div()
        .flex_none()
        .numeric()
        .text_size(kit.px(9.0))
        .line_height(kit.px(11.0))
        .text_color(hsla(c.text_tertiary))
        .child(text)
}

/// Elapsed, the bar and the total in one line.
fn progress(kit: &Kit, now: &Now, played: &Played, window: &mut Window, cx: &mut App) -> Option<Div> {
    let times = played.times.clone();
    (played.share.is_some() || times.is_some()).then(|| {
        let bar = match played.share {
            Some(_) => parts::seek_bar(kit, "music-seek", now, 3.0, played, window, cx).flex_1(),
            None => div().flex_1(),
        };
        div()
            .flex_none()
            .h(kit.px(11.0))
            .flex()
            .items_center()
            .gap(kit.px(8.0))
            .children(times.clone().map(|(elapsed, _)| time(kit, elapsed)))
            .child(bar)
            .children(times.map(|(_, total)| time(kit, total)))
    })
}

fn small(kit: &Kit, now: &Now, played: &Played, art: &mut Artwork, window: &mut Window, cx: &mut App) -> Div {
    let progress = progress(kit, now, played, window, cx);
    let side = if progress.is_some() { 42.0 } else { 42.0 + BAR_ROOM };
    let cover = parts::cover(kit, now, art, ("panel-record", "panel-art"), side, 6.0, true, 0, window);
    let row = div()
        .flex_1()
        .min_h_0()
        .flex()
        .items_center()
        .gap(kit.px(10.0))
        .child(opens_player("music-open", now, cover, window, cx))
        .child(track(kit, now, 12.0, 1, window, cx))
        .child(parts::play_button(kit, now, "music-play", (30.0, 13.0), window, cx));
    div().gap(kit.px(6.0)).child(row).children(progress)
}

/// A round cover in its progress ring, `side` px with the ring.
fn ringed(
    kit: &Kit,
    now: &Now,
    played: &Played,
    side: f32,
    art: &mut Artwork,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let thickness = if side > 110.0 { 5.0 } else { 4.0 };
    let air = thickness + 3.0;
    let disc = parts::disc(kit, now, art, "panel-art", side - 2.0 * air, 0, window);
    div()
        .relative()
        .flex_none()
        .size(kit.px(side))
        .child(div().absolute().left(kit.px(air)).top(kit.px(air)).child(opens_player(
            "music-open",
            now,
            disc,
            window,
            cx,
        )))
        .children(parts::seek_ring(kit, "music-seek", now, (side, thickness), played, window, cx))
}

struct Button {
    id: &'static str,
    glyph: &'static str,
    command: MediaCommand,
    enabled: bool,
    label: &'static str,
}

fn button(kit: &Kit, b: Button, side: f32, color: Hsla, window: &mut Window, cx: &mut App) -> AnyElement {
    let label = t(cx, b.label);
    parts::transport(kit, b.id, b.glyph, side, color, b.command, b.enabled, label, window, cx)
}

/// Previous, play and next.
fn transport(kit: &Kit, now: &Now, play: f32, window: &mut Window, cx: &mut App) -> Div {
    let ink = hsla(kit.theme.tokens().colors.glyph);
    let previous = Button {
        id: "music-previous",
        glyph: "previous",
        command: MediaCommand::Previous,
        enabled: now.info.can_previous,
        label: "dock.media.previous",
    };
    let next = Button {
        id: "music-next",
        glyph: "next",
        command: MediaCommand::Next,
        enabled: now.info.can_next,
        label: "dock.media.next",
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(kit.px(13.0))
        .child(button(kit, previous, 17.0, ink, window, cx))
        .child(parts::play_button(kit, now, "music-play", (play, play * 0.42), window, cx))
        .child(button(kit, next, 17.0, ink, window, cx))
}

fn medium(kit: &Kit, now: &Now, played: &Played, art: &mut Artwork, window: &mut Window, cx: &mut App) -> Div {
    let round = now.look == ArtworkLook::Round;
    let progress = if round { None } else { progress(kit, now, played, window, cx) };
    // A round cover keeps its times beside it: the ring is its bar.
    let times = played.times.clone().filter(|_| round).map(|(elapsed, total)| {
        div()
            .flex()
            .gap(kit.px(4.0))
            .child(time(kit, elapsed).text_color(hsla(now.accent)).font_weight(kit.theme.semibold()))
            .child(time(kit, "/".into()))
            .child(time(kit, total))
    });
    let cover = if round {
        ringed(kit, now, played, 106.0, art, window, cx).into_any_element()
    } else {
        let side = match (now.look, progress.is_some()) {
            (ArtworkLook::Vinyl, _) => 76.0,
            (_, true) => 82.0,
            (_, false) => 82.0 + BAR_ROOM,
        };
        let cover = parts::cover(kit, now, art, ("panel-record", "panel-art"), side, 8.0, true, 0, window);
        opens_player("music-open", now, cover, window, cx)
    };
    let text = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(kit.px(6.0))
        .child(parts::source_icon(kit, now, 14.0))
        .child(track(kit, now, 13.0, 2, window, cx).flex_none())
        .children(times);
    div()
        .child(div().flex_1().min_h_0().flex().items_center().gap(kit.px(12.0)).child(cover).child(text))
        .children(progress)
        .child(
            div()
                .flex_none()
                .h(kit.px(36.0))
                .mt(kit.px(8.0))
                .flex()
                .items_center()
                .gap(kit.px(18.0))
                .child(transport(kit, now, 34.0, window, cx))
                .child(volume::bar(kit, now, window, cx)),
        )
}

/// The volume between shuffle and repeat.
fn last_row(kit: &Kit, now: &Now, window: &mut Window, cx: &mut App) -> Div {
    let c = &kit.theme.tokens().colors;
    let lit = |on: bool| if on { hsla(now.accent) } else { hsla(c.text_tertiary) };
    let info = &now.info;
    let shuffle = Button {
        id: "music-shuffle",
        glyph: "shuffle",
        command: MediaCommand::ToggleShuffle,
        enabled: info.can_shuffle,
        label: "widgets.media.shuffle",
    };
    let repeat = Button {
        id: "music-repeat",
        glyph: if info.repeat == Repeat::One { "repeatOne" } else { "repeat" },
        command: MediaCommand::CycleRepeat,
        enabled: info.can_repeat,
        label: "widgets.media.repeat",
    };
    div()
        .flex_none()
        .h(kit.px(16.0))
        .flex()
        .items_center()
        .gap(kit.px(14.0))
        .child(button(kit, shuffle, 15.0, lit(info.shuffle), window, cx))
        .child(volume::bar(kit, now, window, cx))
        .child(button(kit, repeat, 15.0, lit(info.repeat != Repeat::Off), window, cx))
}

fn large(kit: &Kit, now: &Now, played: &Played, art: &mut Artwork, window: &mut Window, cx: &mut App) -> Div {
    let last = last_row(kit, now, window, cx);
    if now.look == ArtworkLook::Round {
        let corner = |text: Option<SharedString>| {
            div().flex_1().h_full().flex().flex_col().justify_end().children(text.map(|text| time(kit, text)))
        };
        let (elapsed, total) = played.times.clone().unzip();
        let ring = ringed(kit, now, played, 126.0, art, window, cx);
        let stage = div()
            .relative()
            .flex_none()
            .h(kit.px(126.0))
            .flex()
            .child(corner(elapsed).items_start())
            .child(ring)
            .child(corner(total).items_end())
            .child(div().absolute().top_0().left_0().child(parts::source_icon(kit, now, 16.0)));
        let track = track(kit, now, 14.0, 1, window, cx).flex_none().w_full().text_center();
        let controls = div().flex_none().flex().justify_center().child(transport(kit, now, 38.0, window, cx));
        return div().child(stage).child(track).child(controls).child(last);
    }
    let progress = progress(kit, now, played, window, cx);
    let room = if progress.is_some() { 0.0 } else { BAR_ROOM };
    let stage = if now.look == ArtworkLook::Vinyl {
        let deck = Kit::new(kit.theme.clone(), (211.0 / 236.0) * 0.98);
        div().flex().justify_center().child(desktop::deck(&deck, now, art, 0, window, cx)).into_any_element()
    } else {
        let picture = parts::picture(kit, now, art, "panel-art", (211.0, 150.0 + room), 9.0, 0, window)
            .relative()
            .shadow(vec![kit.drop(6.0, 16.0, now.accent.with_opacity(0.35))])
            .child(div().absolute().left(kit.px(8.0)).top(kit.px(8.0)).child(parts::source_icon(kit, now, 16.0)));
        opens_player("music-open", now, picture, window, cx)
    };
    let row = div()
        .flex_none()
        .h(kit.px(38.0))
        .flex()
        .items_center()
        .gap(kit.px(10.0))
        .child(track(kit, now, 13.0, 1, window, cx))
        .child(transport(kit, now, 36.0, window, cx));
    div().child(stage).child(row).children(progress).child(last)
}

/// Nothing plays: a silent record, its grooves fading outwards.
pub fn idle(size: WidgetSize, theme: &Theme, window: &mut Window, cx: &mut App) -> Div {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let side = match size {
        WidgetSize::Small => 52.0,
        WidgetSize::Medium => 104.0,
        WidgetSize::Large => 164.0,
    };
    let ink = hsla(c.glyph);
    let come = animate_from("music-idle-come", 0.0, 1.0, Transition::data(cx), window, cx);
    let grooves = (0..if size == WidgetSize::Small { 2 } else { 4 }).map(|i| {
        let i = i as f32;
        // They open out of the note.
        let across = side * (1.0 - 0.17 * i) * motion::lerp(0.8, 1.0, come);
        let at = (side - across) / 2.0;
        div().absolute().left(s(at)).top(s(at)).size(s(across)).child(parts::ring(
            s(across),
            s(if i == 0.0 { 2.5 } else { 1.0 }),
            0.0,
            ink.opacity(1.0 - 0.12 * i),
        ))
    });
    let record = div()
        .relative()
        .flex_none()
        .size(s(side))
        .flex()
        .items_center()
        .justify_center()
        .children(grooves)
        .child(Glyph::new("music").size((side * 0.2).max(16.0)).color(hsla(c.text_secondary)));
    let small = size == WidgetSize::Small;
    div()
        .size_full()
        .flex()
        .when(!small, |el| el.flex_col())
        .items_center()
        .justify_center()
        .gap(s(if small { 14.0 } else { 12.0 }))
        .p(s(12.0))
        .child(record)
        .child(div().text_size(s(12.0)).text_color(hsla(c.text_secondary)).child(t(cx, "widgets.media.idle")))
}

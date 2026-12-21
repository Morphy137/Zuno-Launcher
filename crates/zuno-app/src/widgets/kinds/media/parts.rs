//! Pieces every Music surface draws: the artwork in its three shapes, the progress ring and bar,
//! the bare transport icons, the accent play button and the player's icon.

use std::time::Duration;

use zuno_core::{dock::media::MediaCommand, tokens::Shadow, widgets::media::ArtworkLook};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, Hsla, IntoElement, ParentElement as _, PathBuilder, PathStyle, Pixels, Point,
    SharedString, StrokeOptions, Styled as _, StyledImage as _, Task, Window, canvas, div, img, linear_color_stop,
    linear_gradient, point, prelude::FluentBuilder as _, px,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Glyph, ItemKind},
    style::focus_ring,
    theme::hsla,
};

use super::{Artwork, Now, art};
use crate::hub::ui::{self, handler, interactive};

/// A theme and the factor the design's logical px are drawn at.
pub struct Kit {
    pub theme: Theme,
    pub k: f32,
}

impl Kit {
    pub fn new(theme: Theme, k: f32) -> Self {
        Self { theme, k }
    }

    pub fn px(&self, v: f32) -> Pixels {
        self.theme.px(v * self.k)
    }

    /// Text never gets smaller than 9 px.
    pub fn text(&self, v: f32) -> Pixels {
        self.theme.px((v * self.k).max(9.0))
    }

    pub fn device(&self, v: f32, window: &Window) -> u32 {
        (f32::from(self.px(v)) * window.scale_factor()).round().max(1.0) as u32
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
    let stamp = art::stamp(&[
        u64::from(now.cover.as_ref().map_or(0, |c| c.generation)),
        now.cover.as_ref().map_or_else(|| art::color_stamp(now.accent), |_| 0),
        u64::from(step),
    ]);
    let image =
        art.image(slot, size, stamp, window, |dw, dh| art::art_pixels(now.cover.as_ref(), now.accent, dw, dh, step));
    div()
        .flex_none()
        .w(kit.px(w))
        .h(kit.px(h))
        .rounded(kit.px(radius))
        .child(img(image).size_full().rounded(kit.px(radius)).object_fit(zuno_shell::gpui::ObjectFit::Fill))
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
        .child(div().h_full().w(zuno_shell::gpui::relative(progress.clamp(0.0, 1.0))).rounded(height / 2.0).bg(fill))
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
    let label = zuno_ui::i18n::t(cx, if playing { "dock.media.pause" } else { "dock.media.play" });
    let on = Some(handler(|_, _| super::command(MediaCommand::TogglePlayPause)));
    let (el, i) = interactive(id.clone(), label, on, window, cx);
    let scale = if i.pressed { 0.94 } else { 1.0 + 0.05 * i.hover };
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
                    .size(glyph * kit.k * scale)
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

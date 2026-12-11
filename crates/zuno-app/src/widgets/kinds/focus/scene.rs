//! The sky art. These colours are the illustration itself (the same in every theme), not UI
//! chrome. Nothing here animates by itself: clouds drift and stars twinkle in one-second steps,
//! with the redraw the countdown already causes, so an idle or paused timer is a still picture.

use std::f32::consts::TAU;

use zuno_core::{
    focus::Scene,
    tokens::{Rgba, Shadow},
};
use zuno_shell::gpui::{
    AnyElement, Div, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div, linear_color_stop,
    linear_gradient, svg,
};
use zuno_ui::{Theme, theme::hsla};

const fn rgb(hex: u32) -> Rgba {
    rgba(hex, 0xff)
}

const fn rgba(hex: u32, alpha: u8) -> Rgba {
    Rgba::new((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, alpha)
}

/// The colours of one time of day.
pub struct Palette {
    /// The card under the sky, which the sky fades into.
    pub base: Rgba,
    /// Sky at the top, at 60 % and at its lower edge.
    sky: [Rgba; 3],
    /// Dock well, top and bottom.
    pub well: [Rgba; 2],
    pub text: Rgba,
    pub sub: Rgba,
    pub control: Rgba,
    pub accent: Rgba,
    pub todo: Rgba,
    pub button: [Rgba; 2],
    pub button_shadow: Rgba,
}

const DAY: Palette = Palette {
    base: rgb(0xF5F9FD),
    sky: [rgb(0x78B6EA), rgb(0xA9D4F4), rgb(0xD4EAFA)],
    well: [rgb(0x78B6EA), rgb(0xB9DDF6)],
    text: rgb(0x16314F),
    sub: rgb(0x5F7A96),
    control: rgb(0x4D6680),
    accent: rgb(0x2F76D2),
    todo: rgba(0x16314F, 0x26),
    button: [rgb(0x4C9BEF), rgb(0x2F76D2)],
    button_shadow: rgba(0x2F76D2, 0x59),
};

const AFTERNOON: Palette = Palette {
    base: rgb(0xFFF7F0),
    sky: [rgb(0xEE9A7A), rgb(0xF6BE97), rgb(0xFBDDC4)],
    well: [rgb(0xEE9A7A), rgb(0xFBDDC4)],
    text: rgb(0x4A2A1E),
    sub: rgb(0x9A6E5C),
    control: rgb(0x8C6352),
    accent: rgb(0xD2603F),
    todo: rgba(0x4A2A1E, 0x26),
    button: [rgb(0xEC8A64), rgb(0xD2603F)],
    button_shadow: rgba(0xD2603F, 0x59),
};

const NIGHT: Palette = Palette {
    base: rgb(0x181D30),
    sky: [rgb(0x081030), rgb(0x16245A), rgb(0x202B57)],
    well: [rgb(0x081030), rgb(0x202B57)],
    text: rgb(0xF3F5FF),
    sub: rgb(0x9AA6CC),
    control: rgb(0xB4BDE0),
    accent: rgb(0xB4BEFF),
    todo: rgba(0xFFFFFF, 0x33),
    button: [rgb(0x9AA7F7), rgb(0x6574DA)],
    button_shadow: rgba(0x6574DA, 0x66),
};

pub fn palette(scene: Scene) -> &'static Palette {
    match scene {
        Scene::Day => &DAY,
        Scene::Afternoon => &AFTERNOON,
        Scene::Night => &NIGHT,
    }
}

const WHITE: Rgba = rgb(0xFFFFFF);
const SUN: Rgba = rgb(0xFFD66B);
const SUN_GLOW: Rgba = rgba(0xFFE29A, 0xB3);
const LOW_SUN: Rgba = rgb(0xFFC98A);
const LOW_SUN_GLOW: Rgba = rgba(0xFFB46B, 0xAA);
const MOON: Rgba = rgb(0xF4E7C3);
const MOON_GLOW: Rgba = rgba(0xF4E7C3, 0x66);

/// Night sky of the 300 px card: x, y, diameter, opacity.
const STARS: [(f32, f32, f32, f32); 16] = [
    (46.0, 54.0, 3.0, 0.6),
    (112.0, 40.0, 4.0, 0.85),
    (150.0, 14.0, 2.0, 0.5),
    (176.0, 58.0, 3.0, 0.7),
    (30.0, 92.0, 2.0, 0.5),
    (66.0, 108.0, 3.0, 0.6),
    (200.0, 26.0, 2.0, 0.6),
    (128.0, 88.0, 2.0, 0.45),
    (244.0, 104.0, 3.0, 0.5),
    (96.0, 136.0, 2.0, 0.35),
    (20.0, 146.0, 3.0, 0.4),
    (188.0, 124.0, 2.0, 0.4),
    (266.0, 138.0, 2.0, 0.3),
    (150.0, 160.0, 2.0, 0.25),
    (262.0, 76.0, 2.0, 0.45),
    (16.0, 62.0, 2.0, 0.5),
];

pub fn vertical(top: Rgba, bottom: Rgba) -> zuno_shell::gpui::Background {
    linear_gradient(180., linear_color_stop(hsla(top), 0.0), linear_color_stop(hsla(bottom), 1.0))
}

fn at(theme: &Theme, x: f32, y: f32, w: f32, h: f32) -> Div {
    div().absolute().left(theme.px(x)).top(theme.px(y)).w(theme.px(w)).h(theme.px(h))
}

/// A disc with a soft halo.
fn orb(theme: &Theme, x: f32, y: f32, d: f32, color: Rgba, glow: Rgba) -> Div {
    at(theme, x, y, d, d).rounded_full().bg(hsla(color)).shadow(vec![theme.shadow(&Shadow::new(
        0.0,
        0.0,
        d / 2.0,
        glow,
    ))])
}

/// A cloud `width` wide; its three puffs are one silhouette, so overlaps do not darken.
fn cloud(theme: &Theme, x: f32, y: f32, width: f32, opacity: f32) -> Div {
    let height = width * 15.0 / 36.0;
    at(theme, x, y, width, height).child(
        svg()
            .path("icons/solar/focusCloud.svg")
            .w(theme.px(width))
            .h(theme.px(height))
            .text_color(hsla(WHITE).opacity(opacity)),
    )
}

fn moon(theme: &Theme, x: f32, y: f32, size: f32) -> Div {
    let halo = size * 0.6;
    at(theme, x, y, size, size)
        .child(
            at(theme, (size - halo) / 2.0, (size - halo) / 2.0, halo, halo)
                .rounded_full()
                .shadow(vec![theme.shadow(&Shadow::new(0.0, 0.0, size * 0.45, MOON_GLOW))]),
        )
        .child(
            svg()
                .path("icons/solar/focusMoon.svg")
                .absolute()
                .left_0()
                .top_0()
                .size(theme.px(size))
                .text_color(hsla(MOON)),
        )
}

fn star(theme: &Theme, x: f32, y: f32, d: f32, opacity: f32) -> Div {
    at(theme, x, y, d, d).rounded_full().bg(hsla(WHITE).opacity(opacity))
}

fn streak(theme: &Theme, x: f32, y: f32, w: f32, h: f32, opacity: f32) -> Div {
    at(theme, x, y, w, h).rounded(theme.px(h / 2.0)).bg(hsla(WHITE).opacity(opacity))
}

/// The sky behind a card `width` × `height` (logical px) with top corners of `radius`: the
/// gradient, the sun or moon and what floats in it, fading into the card half way down.
/// `elapsed` moves the clouds and stars when `animate` is on.
#[allow(clippy::too_many_arguments)]
pub fn sky(
    theme: &Theme,
    scene: Scene,
    width: f32,
    height: f32,
    radius: f32,
    elapsed: u64,
    animate: bool,
) -> Vec<AnyElement> {
    let p = palette(scene);
    // The art is drawn for a 300 px card.
    let k = width / 300.0;
    let elapsed = if animate { elapsed } else { 0 };
    // A slow drift, one swing every four minutes.
    let drift = (elapsed as f32 * TAU / 240.0).sin() * 8.0 * k;
    let sky_height = (height * 0.62).round();
    let middle = (sky_height * 0.6).round();
    let mut out: Vec<Div> = vec![
        div()
            .absolute()
            .left_0()
            .right_0()
            .top_0()
            .h(theme.px(middle))
            .rounded_tl(theme.px(radius))
            .rounded_tr(theme.px(radius))
            .bg(vertical(p.sky[0], p.sky[1])),
        div()
            .absolute()
            .left_0()
            .right_0()
            .top(theme.px(middle))
            .h(theme.px(sky_height - middle))
            .bg(vertical(p.sky[1], p.sky[2])),
    ];
    match scene {
        Scene::Day => {
            out.push(orb(theme, 216.0 * k, 20.0 * k, 48.0 * k, SUN, SUN_GLOW));
            out.push(cloud(theme, 10.0 * k + drift, 56.0 * k, 68.4 * k, 0.95));
            out.push(cloud(theme, 226.0 * k - drift * 0.7, 92.0 * k, 50.4 * k, 0.85));
            out.push(cloud(theme, 26.0 * k + drift * 0.5, 146.0 * k, 39.6 * k, 0.6));
        }
        Scene::Afternoon => {
            // Placed by height, so it stays inside the fade on the short cards too.
            out.push(orb(theme, 218.0 * k, height * 132.0 / 390.0, 66.0 * k, LOW_SUN, LOW_SUN_GLOW));
            out.push(streak(theme, 160.0 * k + drift, 48.0 * k, 110.0 * k, 5.0 * k, 0.45));
            out.push(streak(theme, 192.0 * k - drift * 0.7, 60.0 * k, 70.0 * k, 4.0 * k, 0.3));
            out.push(streak(theme, 16.0 * k + drift * 0.5, 150.0 * k, 50.0 * k, 4.0 * k, 0.25));
        }
        Scene::Night => {
            for (i, &(x, y, d, opacity)) in STARS.iter().enumerate() {
                let dim = elapsed > 0 && (elapsed + i as u64 * 7).is_multiple_of(11);
                out.push(star(theme, x * k, y * k, d * k, if dim { opacity * 0.35 } else { opacity }));
            }
            out.push(moon(theme, 230.0 * k, 18.0 * k, 40.0 * k));
        }
    }
    // Fade into the card: clear at 30 % of the height, solid by 58 %.
    let (from, mid, to) = ((height * 0.30).round(), (height * 0.47).round(), (height * 0.58).round());
    let clear = Rgba { a: 0, ..p.base };
    let haze = Rgba { a: 0xB3, ..p.base };
    out.push(div().absolute().left_0().right_0().top(theme.px(from)).h(theme.px(mid - from)).bg(vertical(clear, haze)));
    out.push(div().absolute().left_0().right_0().top(theme.px(mid)).h(theme.px(to - mid)).bg(vertical(haze, p.base)));
    // The low sun's halo reaches further down than the sky.
    let solid = if scene == Scene::Afternoon { height - radius - to } else { sky_height - to + 1.0 };
    out.push(div().absolute().left_0().right_0().top(theme.px(to)).h(theme.px(solid)).bg(hsla(p.base)));
    out.into_iter().map(IntoElement::into_any_element).collect()
}

/// The small picture of a scene in Settings, with a sample time. Its width follows the column.
pub fn tile(theme: &Theme, scene: Scene, time: SharedString) -> Div {
    let p = palette(scene);
    let height = 92.0;
    let right = |x: f32, el: Div| el.left_auto().right(theme.px(x));
    let radius = theme.px(8.0);
    let mut el = div()
        .relative()
        .w_full()
        .h(theme.px(height))
        .rounded(radius)
        .overflow_hidden()
        .bg(hsla(p.base))
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top_0()
                .h(theme.px(55.0))
                .rounded_tl(radius)
                .rounded_tr(radius)
                .bg(vertical(p.sky[0], p.sky[1])),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(theme.px(55.0))
                .h(theme.px(height - 55.0))
                .rounded_bl(radius)
                .rounded_br(radius)
                .bg(vertical(p.sky[1], if scene == Scene::Night { p.base } else { p.sky[2] })),
        );
    match scene {
        Scene::Day => {
            el = el
                .child(cloud(theme, 10.0, 14.0, 36.0, 0.95))
                .child(right(3.0, cloud(theme, 0.0, 40.0, 24.0, 0.85)))
                .child(right(-12.0, orb(theme, 0.0, 14.0, 14.0, SUN, SUN_GLOW)));
        }
        Scene::Afternoon => {
            el = el
                .child(streak(theme, 14.0, 17.0, 50.0, 3.0, 0.45))
                .child(right(-14.0, orb(theme, 0.0, 42.0, 30.0, LOW_SUN, LOW_SUN_GLOW)));
        }
        Scene::Night => {
            for (x, y, d, opacity) in [(14.0, 12.0, 2.0, 0.8), (40.0, 30.0, 2.0, 0.7), (24.0, 50.0, 2.0, 0.5)] {
                el = el.child(star(theme, x, y, d, opacity));
            }
            for (x, y, d, opacity) in [(52.0, 9.0, 2.0, 0.6), (16.0, 27.0, 2.0, 0.7), (36.0, 49.0, 2.0, 0.5)] {
                el = el.child(right(x, star(theme, 0.0, y, d, opacity)));
            }
        }
    }
    el.child(
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .text_size(theme.px(18.0))
            .font_weight(FontWeight::LIGHT)
            .text_color(hsla(p.text))
            .child(time),
    )
}

/// The 24 × 22 picture at the start of the dock well.
pub fn mini(theme: &Theme, scene: Scene) -> Div {
    let el = div().relative().flex_none().w(theme.px(24.0)).h(theme.px(22.0));
    match scene {
        Scene::Day => el.child(orb(theme, 9.0, 1.0, 13.0, SUN, SUN_GLOW)).child(cloud(theme, 0.0, 10.0, 22.0, 1.0)),
        Scene::Afternoon => el
            .child(orb(theme, 6.0, 4.0, 13.0, LOW_SUN, LOW_SUN_GLOW))
            .child(streak(theme, 0.0, 15.0, 18.0, 2.0, 0.8))
            .child(streak(theme, 5.0, 19.0, 15.0, 2.0, 0.6)),
        Scene::Night => el
            .child(moon(theme, 4.0, 2.0, 17.0))
            .child(star(theme, 1.0, 5.0, 2.0, 0.8))
            .child(star(theme, 20.0, 15.0, 2.0, 0.6)),
    }
}

/// The 34 px sky disc of the rail icon, inside its 48 px box (the progress ring goes around it).
pub fn disc(theme: &Theme, scene: Scene) -> Vec<Div> {
    let p = palette(scene);
    let mut out = vec![at(theme, 7.0, 7.0, 34.0, 34.0).rounded_full().bg(vertical(p.sky[0], p.sky[2]))];
    match scene {
        Scene::Day => {
            out.push(orb(theme, 22.0, 13.0, 10.0, SUN, SUN_GLOW));
            out.push(cloud(theme, 11.0, 22.0, 26.0, 1.0));
        }
        Scene::Afternoon => {
            out.push(orb(theme, 20.0, 19.0, 12.0, LOW_SUN, LOW_SUN_GLOW));
            out.push(streak(theme, 12.0, 28.0, 22.0, 2.0, 0.8));
            out.push(streak(theme, 17.0, 33.0, 16.0, 2.0, 0.6));
        }
        Scene::Night => {
            out.push(moon(theme, 16.0, 13.0, 19.0));
            out.push(star(theme, 14.0, 16.0, 2.0, 0.8));
            out.push(star(theme, 17.0, 31.0, 2.0, 0.6));
        }
    }
    out
}

/// The cloud (or star) that sits behind the controls of the dock well.
pub fn well_art(theme: &Theme, scene: Scene) -> Vec<Div> {
    match scene {
        Scene::Day => vec![cloud(theme, 74.0, 3.0, 36.0, 0.55)],
        Scene::Afternoon => {
            vec![streak(theme, 70.0, 7.0, 40.0, 3.0, 0.45), streak(theme, 86.0, 13.0, 26.0, 2.0, 0.3)]
        }
        Scene::Night => vec![
            star(theme, 78.0, 6.0, 2.0, 0.7),
            star(theme, 96.0, 24.0, 2.0, 0.45),
            star(theme, 120.0, 8.0, 2.0, 0.55),
        ],
    }
}

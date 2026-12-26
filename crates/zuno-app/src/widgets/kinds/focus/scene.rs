//! The sky art. These colours are the illustration itself (the same in every theme), not UI
//! chrome. Nothing here keeps animating by itself (a new scene crossfades once): clouds drift and
//! stars twinkle in one-second steps, with the redraw the countdown already causes, so an idle or
//! paused timer is a still picture.

use std::{
    f32::consts::{PI, TAU},
    time::Instant,
};

use zuno_core::{
    focus::Scene,
    tokens::{DurationToken, EasingToken, Rgba, Shadow},
};
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Div, ElementId, FontWeight, IntoElement, ParentElement as _, PathBuilder, Pixels,
    SharedString, Styled as _, Window, canvas, div, fill, linear_color_stop, linear_gradient, point,
    prelude::FluentBuilder as _, px, size, svg,
};
use zuno_ui::{
    Theme,
    motion::{Transition, Tween},
    theme::hsla,
};

use super::super::gauge;

const fn rgb(hex: u32) -> Rgba {
    rgba(hex, 0xff)
}

const fn rgba(hex: u32, alpha: u8) -> Rgba {
    Rgba::new((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, alpha)
}

/// The colours of one time of day.
#[derive(Clone, Copy)]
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

impl Palette {
    /// `t` of the way to `to`.
    fn towards(&self, to: &Palette, t: f32) -> Palette {
        let mix = |a: Rgba, b: Rgba| b.mix(t, a);
        Palette {
            base: mix(self.base, to.base),
            sky: std::array::from_fn(|i| mix(self.sky[i], to.sky[i])),
            well: std::array::from_fn(|i| mix(self.well[i], to.well[i])),
            text: mix(self.text, to.text),
            sub: mix(self.sub, to.sub),
            control: mix(self.control, to.control),
            accent: mix(self.accent, to.accent),
            todo: mix(self.todo, to.todo),
            button: std::array::from_fn(|i| mix(self.button[i], to.button[i])),
            button_shadow: mix(self.button_shadow, to.button_shadow),
        }
    }
}

/// The scene a surface shows, or the way from one to the next.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    from: Scene,
    to: Scene,
    t: f32,
}

impl Shown {
    pub fn palette(&self) -> Palette {
        if self.t >= 1.0 { *palette(self.to) } else { palette(self.from).towards(palette(self.to), self.t) }
    }

    /// What `draw` makes of each scene that can be seen, the leaving one fading under the new one.
    fn layers<E: IntoElement>(&self, draw: impl Fn(Scene) -> Vec<E>) -> Vec<Div> {
        [(self.from, 1.0 - self.t), (self.to, self.t)]
            .into_iter()
            .filter(|(_, opacity)| *opacity > 0.0)
            .map(|(scene, opacity)| {
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .size_full()
                    .when(opacity < 1.0, |el| el.opacity(opacity))
                    .children(draw(scene))
            })
            .collect()
    }
}

/// Crossfades surface `id` to `scene` when it changes; at rest it asks for no frames.
pub fn shown(id: impl Into<ElementId>, scene: Scene, window: &mut Window, cx: &mut App) -> Shown {
    let transition = Transition::token(cx, DurationToken::Slow, EasingToken::Standard);
    let state = window.use_keyed_state(id.into(), cx, |_, _| (scene, scene, Tween::settled(1.0)));
    let now = Instant::now();
    let (shown, running) = state.update(cx, |(from, to, tween), _| {
        if scene != *to {
            (*from, *to) = (*to, scene);
            *tween = Tween::settled(0.0);
            tween.retarget(1.0, transition, now);
        }
        (Shown { from: *from, to: *to, t: tween.value_at(now) }, tween.is_running(now))
    });
    if running {
        zuno_ui::motion::frame(window, cx);
    }
    shown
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

/// The way the sun or the moon takes across a card, logical px: half an ellipse standing on `base`
/// around `x`.
#[derive(Clone, Copy, Debug)]
pub struct Path {
    pub x: f32,
    pub base: f32,
    pub rx: f32,
    pub ry: f32,
    /// Diameter of the sun or the moon.
    pub orb: f32,
}

impl Path {
    /// Where it stands after `progress` of the phase: rising on the left, setting on the right.
    fn at(&self, progress: f32) -> (f32, f32) {
        let angle = PI * progress.clamp(0.0, 1.0);
        (self.x - self.rx * angle.cos(), self.base - self.ry * angle.sin())
    }
}

/// How far the sun or the moon is.
#[derive(Clone, Copy, Debug)]
pub struct Travel {
    pub path: Path,
    /// 0..=1.
    pub progress: f32,
    /// Fades the body and its trail while a phase replaces another.
    pub opacity: f32,
    /// Opacity of the trail (dimmed while paused).
    pub trail: f32,
}

/// Dots of the way still to go.
const STEPS: usize = 36;

/// The dotted way across the sky and, up to `progress`, the trail left on it.
fn trail(theme: &Theme, travel: Travel, ink: Rgba, todo: Rgba) -> AnyElement {
    let zoom = f32::from(theme.px(1.0));
    let Travel { path, progress, opacity, trail } = travel;
    let (ink, todo) = (hsla(ink).opacity(opacity * trail), hsla(todo));
    // The body covers the way around it.
    let clear = path.orb * 0.75;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let place = |(x, y): (f32, f32)| bounds.origin + point(px(x * zoom), px(y * zoom));
            let here = path.at(progress);
            for i in 0..=STEPS {
                let p = i as f32 / STEPS as f32;
                let (x, y) = path.at(p);
                if p < progress || (x - here.0).hypot(y - here.1) < clear {
                    continue;
                }
                let d = px(2.0 * zoom);
                let dot = Bounds::new(place((x, y)) - point(d / 2.0, d / 2.0), size(d, d));
                window.paint_quad(fill(dot, todo).corner_radii(d / 2.0));
            }
            if progress > 0.0 && opacity > 0.0 {
                let points: Vec<_> = (0..=64).map(|i| place(path.at(progress * i as f32 / 64.0))).collect();
                gauge::stroke(&points, false, px(2.5 * zoom), ink, window);
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full()
    .into_any_element()
}

/// Two low ridges under the way of the sun, `top` logical px down, fading into the card.
pub fn hills(theme: &Theme, shown: Shown, top: f32) -> AnyElement {
    let p = shown.palette();
    let zoom = f32::from(theme.px(1.0));
    let ridge = move |bounds: Bounds<Pixels>, top: f32, tall: f32, turn: f32, strength: f32, window: &mut Window| {
        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let y = |t: f32| top - tall * ((t * TAU * 0.8 + turn).sin() + 0.35 * (t * TAU * 1.9 + turn * 2.0).sin());
        let mut points = vec![point(px(width), px(height)), point(px(0.0), px(height))];
        points.extend((0..=48).map(|i| i as f32 / 48.0).map(|t| point(px(width * t), px(y(t)))));
        let points: Vec<_> = points.into_iter().map(|at| bounds.origin + at).collect();
        let mut path = PathBuilder::fill();
        path.add_polygon(&points, true);
        if let Ok(path) = path.build() {
            window.paint_path(path, vertical(p.accent.with_opacity(strength), p.accent.with_opacity(0.0)));
        }
    };
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let unit = f32::from(bounds.size.width) / 300.0;
            ridge(bounds, top * zoom, 9.0 * unit, 0.6, 0.13, window);
            ridge(bounds, top * zoom + 20.0 * unit, 7.0 * unit, 3.4, 0.16, window);
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full()
    .into_any_element()
}

/// The sky behind a card `width` × `height` (logical px) with top corners of `radius`: the
/// gradient and what floats in it, fading into the card half way down. `elapsed` moves the clouds
/// and stars when `animate` is on.
pub fn sky(
    theme: &Theme,
    shown: Shown,
    width: f32,
    height: f32,
    radius: f32,
    elapsed: u64,
    animate: bool,
) -> Vec<AnyElement> {
    let p = shown.palette();
    // The art is drawn for a 300 px card.
    let k = width / 300.0;
    let elapsed = if animate { elapsed } else { 0 };
    // A slow drift, one swing every four minutes.
    let drift = (elapsed as f32 * TAU / 240.0).sin() * 8.0 * k;
    let sky_height = (height * 0.62).round();
    let middle = (sky_height * 0.6).round();
    let band = |top: f32, h: f32| div().absolute().left_0().right_0().top(theme.px(top)).h(theme.px(h));
    let mut out: Vec<AnyElement> = vec![
        band(0.0, middle)
            .rounded_tl(theme.px(radius))
            .rounded_tr(theme.px(radius))
            .bg(vertical(p.sky[0], p.sky[1]))
            .into_any_element(),
        band(middle, sky_height - middle).bg(vertical(p.sky[1], p.sky[2])).into_any_element(),
    ];
    // A flat card has room for less of it, between its texts.
    let flat = height < 150.0;
    let floating = shown.layers(|scene| match scene {
        Scene::Day if flat => {
            vec![cloud(theme, 8.0 + drift, 7.0, 34.0, 0.9), cloud(theme, 202.0 - drift * 0.7, 46.0, 32.0, 0.85)]
        }
        Scene::Afternoon if flat => vec![
            streak(theme, 14.0 + drift, 12.0, 36.0, 4.0, 0.4),
            streak(theme, 204.0 - drift * 0.7, 48.0, 30.0, 3.0, 0.4),
            streak(theme, 212.0 - drift * 0.7, 55.0, 22.0, 3.0, 0.25),
        ],
        Scene::Day => vec![
            cloud(theme, 10.0 * k + drift, 40.0 * k, 68.4 * k, 0.95),
            cloud(theme, 226.0 * k - drift * 0.7, 70.0 * k, 50.4 * k, 0.85),
            cloud(theme, 26.0 * k + drift * 0.5, 146.0 * k, 39.6 * k, 0.6),
        ],
        Scene::Afternoon => vec![
            streak(theme, 180.0 * k + drift, 40.0 * k, 96.0 * k, 5.0 * k, 0.45),
            streak(theme, 206.0 * k - drift * 0.7, 52.0 * k, 70.0 * k, 4.0 * k, 0.3),
            streak(theme, 16.0 * k + drift * 0.5, 96.0 * k, 50.0 * k, 4.0 * k, 0.25),
        ],
        Scene::Night => STARS
            .iter()
            .enumerate()
            .map(|(i, &(x, y, d, opacity))| {
                let dim = elapsed > 0 && (elapsed + i as u64 * 7).is_multiple_of(11);
                star(theme, x * k, y * k, d * k, if dim { opacity * 0.35 } else { opacity })
            })
            .collect(),
    });
    out.extend(floating.into_iter().map(IntoElement::into_any_element));
    // Fade into the card: clear at 30 % of the height, solid by 58 %.
    let (from, mid, to) = ((height * 0.30).round(), (height * 0.47).round(), (height * 0.58).round());
    let clear = Rgba { a: 0, ..p.base };
    let haze = Rgba { a: 0xB3, ..p.base };
    out.push(band(from, mid - from).bg(vertical(clear, haze)).into_any_element());
    out.push(band(mid, to - mid).bg(vertical(haze, p.base)).into_any_element());
    out.push(band(to, sky_height - to + 1.0).bg(hsla(p.base)).into_any_element());
    out
}

/// The sun or the moon on its way, with the trail it leaves.
pub fn traveller(theme: &Theme, shown: Shown, travel: Travel) -> Vec<AnyElement> {
    let p = shown.palette();
    let (x, y) = travel.path.at(travel.progress);
    let body = shown.layers(|scene| {
        let at = |d: f32| (x - d / 2.0, y - d / 2.0, d);
        vec![match scene {
            Scene::Day => {
                let (x, y, d) = at(travel.path.orb);
                orb(theme, x, y, d, SUN, SUN_GLOW)
            }
            Scene::Afternoon => {
                let (x, y, d) = at(travel.path.orb * 1.1);
                orb(theme, x, y, d, LOW_SUN, LOW_SUN_GLOW)
            }
            Scene::Night => {
                let (x, y, d) = at(travel.path.orb * 1.15);
                moon(theme, x, y, d)
            }
        }]
    });
    let body = div()
        .absolute()
        .left_0()
        .top_0()
        .size_full()
        .when(travel.opacity < 1.0, |el| el.opacity(travel.opacity))
        .children(body);
    vec![trail(theme, travel, p.accent, p.sub.with_opacity(0.45)), body.into_any_element()]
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
pub fn mini(theme: &Theme, shown: Shown) -> Div {
    let art = shown.layers(|scene| match scene {
        Scene::Day => vec![orb(theme, 9.0, 1.0, 13.0, SUN, SUN_GLOW), cloud(theme, 0.0, 10.0, 22.0, 1.0)],
        Scene::Afternoon => vec![
            orb(theme, 6.0, 4.0, 13.0, LOW_SUN, LOW_SUN_GLOW),
            streak(theme, 0.0, 15.0, 18.0, 2.0, 0.8),
            streak(theme, 5.0, 19.0, 15.0, 2.0, 0.6),
        ],
        Scene::Night => {
            vec![moon(theme, 4.0, 2.0, 17.0), star(theme, 1.0, 5.0, 2.0, 0.8), star(theme, 20.0, 15.0, 2.0, 0.6)]
        }
    });
    div().relative().flex_none().w(theme.px(24.0)).h(theme.px(22.0)).children(art)
}

/// The 34 px sky disc of the rail icon, inside its 48 px box (the progress ring goes around it).
pub fn disc(theme: &Theme, shown: Shown) -> Vec<Div> {
    let p = shown.palette();
    let mut out = vec![at(theme, 7.0, 7.0, 34.0, 34.0).rounded_full().bg(vertical(p.sky[0], p.sky[2]))];
    out.extend(shown.layers(|scene| match scene {
        Scene::Day => vec![orb(theme, 22.0, 13.0, 10.0, SUN, SUN_GLOW), cloud(theme, 11.0, 22.0, 26.0, 1.0)],
        Scene::Afternoon => vec![
            orb(theme, 20.0, 19.0, 12.0, LOW_SUN, LOW_SUN_GLOW),
            streak(theme, 12.0, 28.0, 22.0, 2.0, 0.8),
            streak(theme, 17.0, 33.0, 16.0, 2.0, 0.6),
        ],
        Scene::Night => {
            vec![moon(theme, 16.0, 13.0, 19.0), star(theme, 14.0, 16.0, 2.0, 0.8), star(theme, 17.0, 31.0, 2.0, 0.6)]
        }
    }));
    out
}

/// The cloud (or star) that sits behind the controls of the dock well.
pub fn well_art(theme: &Theme, shown: Shown) -> Vec<Div> {
    shown.layers(|scene| match scene {
        Scene::Day => vec![cloud(theme, 74.0, 3.0, 36.0, 0.55)],
        Scene::Afternoon => vec![streak(theme, 70.0, 7.0, 40.0, 3.0, 0.45), streak(theme, 86.0, 13.0, 26.0, 2.0, 0.3)],
        Scene::Night => vec![
            star(theme, 78.0, 6.0, 2.0, 0.7),
            star(theme, 96.0, 24.0, 2.0, 0.45),
            star(theme, 120.0, 8.0, 2.0, 0.55),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_body_rises_on_the_left_and_sets_on_the_right() {
        let path = Path { x: 120.0, base: 110.0, rx: 98.0, ry: 90.0, orb: 22.0 };
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
        assert!(near(path.at(0.0), (22.0, 110.0)));
        assert!(near(path.at(0.5), (120.0, 20.0)));
        assert!(near(path.at(1.0), (218.0, 110.0)));
        assert!(near(path.at(7.0), path.at(1.0)));
    }

    #[test]
    fn a_crossfade_ends_in_the_new_palette() {
        let shown = |t| Shown { from: Scene::Day, to: Scene::Night, t }.palette();
        assert_eq!(shown(0.0).base, DAY.base);
        assert_eq!(shown(1.0).base, NIGHT.base);
        assert_eq!(shown(0.5).text, NIGHT.text.mix(0.5, DAY.text));
    }
}

//! Native, static theme ornaments. The same paths paint the live surfaces and the theme gallery.
use zuno_core::{
    theme::SurfaceTreatment,
    tokens::{Colors, ResolvedTheme, Rgba},
};
use zuno_shell::gpui::{
    Background, Bounds, BoxShadow, Hsla, IntoElement, PathBuilder, Pixels, Point, Styled as _, Window, canvas,
    linear_color_stop, linear_gradient, point, px, size,
};

use crate::{Theme, theme::hsla};

type Coordinate = (f32, f32);
type Curve = (Coordinate, Coordinate, Coordinate);

/// Paint the palette's window artwork behind the content, over the material's normal backdrop.
pub fn window_decoration(theme: &Theme) -> impl IntoElement {
    window_decoration_with_opacity(theme, 1.0)
}

/// A quieter finish behind dense reading views, with the same backdrop and artwork geometry.
pub fn window_decoration_with_opacity(theme: &Theme, opacity: f32) -> impl IntoElement {
    let theme = theme.clone();
    canvas(|_, _, _| (), move |bounds, _, window, _| paint_window(window, bounds, theme.tokens(), opacity))
        .absolute()
        .size_full()
}

/// Preview the same dock details on a rounded body in the theme gallery.
pub fn dock_decoration(theme: &Theme) -> impl IntoElement {
    let theme = theme.clone();
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let inset = (bounds.size.height / 3.0).min(theme.radius_window());
            let height = bounds.size.height - px(4.0);
            let width = bounds.size.width - inset * 2.0;
            paint_dock(
                window,
                Bounds::new(bounds.origin + point(inset, px(2.0)), size(width, height)),
                theme.tokens(),
                1.0,
            );
        },
    )
    .absolute()
    .size_full()
}

/// Paint a restrained edge glint inside the dock's safe inner rectangle.
pub fn paint_dock(window: &mut Window, bounds: Bounds<Pixels>, theme: &ResolvedTheme, alpha: f32) {
    if bounds.size.width < px(12.0) || bounds.size.height < px(4.0) {
        return;
    }
    let length = (bounds.size.height * 1.7 / bounds.size.width).min(0.18);
    let depth = (px(2.5) / bounds.size.height).min(0.14);
    let mut art = Artwork { window, bounds, alpha };
    let tint = theme.colors.sheen;
    art.polygon(&[(0., 0.), (length, 0.), (length * 0.65, depth * 0.35), (0., depth)], art.fade(tint, 0.20, 90.));
    art.polygon(&[(1. - length, 1.), (1., 1. - depth), (1., 1.)], art.fade(tint, 0.26, 270.));
}

fn paint_window(window: &mut Window, bounds: Bounds<Pixels>, theme: &ResolvedTheme, opacity: f32) {
    if bounds.size.width < px(12.0) || bounds.size.height < px(12.0) || opacity <= 0.0 {
        return;
    }
    let c = &theme.colors;
    // Keep the illustrations in a small, aspect-ratio independent corner so they scale in
    // the gallery and leave room for the main window's controls even on wide displays.
    let extent = (bounds.size.height * 0.56).min(bounds.size.width * 0.48).min(px(420.0));
    let origin = bounds.origin + point(px(0.), bounds.size.height - extent);
    let mut art = Artwork { window, bounds: Bounds::new(origin, size(extent, extent)), alpha: opacity.clamp(0.0, 1.0) };
    let tint = c.sheen;

    // A soft counterlight gives the other corner some depth without adding another illustration.
    let upper_right = bounds.origin + point(bounds.size.width - extent, px(0.));
    art.bounds.origin = upper_right;
    art.glow((0.89, 0.15), 0.13, 0.19, tint, 0.22);
    art.bounds.origin = origin;

    // The footer covers roughly the lowest 13 % of the square: scenes stand on the window's bottom
    // edge, and what grows (branches) comes in from the left edge above it.
    match theme.treatment {
        SurfaceTreatment::Frost => paint_peaks(&mut art, c),
        SurfaceTreatment::Graphite => paint_lattice(&mut art, c),
        SurfaceTreatment::Midnight => paint_night(&mut art, c),
        SurfaceTreatment::Aurora => paint_aurora(&mut art, c),
        SurfaceTreatment::Ember => paint_fire(&mut art, c),
        SurfaceTreatment::Forest => paint_foliage(&mut art, c),
        SurfaceTreatment::Sand => paint_dunes(&mut art, c),
        SurfaceTreatment::Rose => paint_blossom(&mut art, c),
    }
}

/// Snowy peaks, each split at its ridge into a lit face and a shaded one.
fn paint_peaks(art: &mut Artwork, c: &Colors) {
    let (light, ice, shade) = (c.highlight, c.sheen, c.icon_script);
    art.glow((0.24, 0.70), 0.20, 0.20, ice, 0.30);
    // Distant peak, cut where the main one stands before it.
    art.polygon(
        &[(0.55, 0.50), (0.58, 0.72), (0.57, 0.769), (0.478, 0.608)],
        art.gradient((light, 0.50), (ice, 0.16), 180.),
    );
    art.polygon(
        &[(0.55, 0.50), (0.94, 1.), (0.70, 1.), (0.57, 0.769), (0.58, 0.72)],
        art.gradient((shade, 0.16), (shade, 0.02), 160.),
    );
    // Main peak.
    art.polygon(
        &[(0.27, 0.24), (0.31, 0.47), (0.26, 0.67), (0.35, 1.), (0., 1.), (0., 0.60)],
        art.gradient((light, 0.70), (ice, 0.34), 190.),
    );
    art.polygon(
        &[(0.27, 0.24), (0.70, 1.), (0.35, 1.), (0.26, 0.67), (0.31, 0.47)],
        art.gradient((shade, 0.27), (shade, 0.05), 165.),
    );
    // Its snow, with a ragged hem on both faces.
    art.polygon(
        &[(0.27, 0.24), (0.31, 0.47), (0.27, 0.42), (0.24, 0.49), (0.20, 0.42), (0.17, 0.45), (0.15, 0.40)],
        art.gradient((light, 0.90), (light, 0.45), 180.),
    );
    art.polygon(
        &[(0.27, 0.24), (0.383, 0.44), (0.36, 0.41), (0.34, 0.47), (0.325, 0.43), (0.31, 0.47)],
        art.gradient((light, 0.62), (light, 0.28), 180.),
    );
    // Foothill.
    art.polygon(&[(0.09, 0.67), (0.12, 0.80), (0.08, 1.), (0., 1.), (0., 0.75)], art.fade(light, 0.62, 180.));
    art.polygon(&[(0.09, 0.67), (0.38, 1.), (0.08, 1.), (0.12, 0.80)], art.gradient((shade, 0.22), (ice, 0.10), 160.));
    for (x, y, r) in [(0.10, 0.36, 0.010), (0.43, 0.30, 0.013), (0.52, 0.40, 0.007), (0.67, 0.57, 0.009)] {
        art.star((x, y), r, light, 0.85);
    }
}

/// The carbon lattice of graphite: hexagons that dissolve away from the corner.
fn paint_lattice(art: &mut Artwork, c: &Colors) {
    const SIDE: f32 = 0.105;
    let step = SIDE * 3f32.sqrt();
    art.glow((0.14, 0.80), 0.16, 0.20, c.sheen, 0.16);
    for row in 0..6 {
        for column in 0..5 {
            let center =
                (step * (column as f32 + if row % 2 == 0 { 0.0 } else { 0.5 }) + 0.03, 0.985 - SIDE * 1.5 * row as f32);
            // 1 in the corner, 0 where the lattice ends.
            let near = 1.0 - (center.0 * 1.2).hypot((0.985 - center.1) * 1.05) / 0.86;
            if near <= 0.04 {
                continue;
            }
            let corners: Vec<Coordinate> = (0..6)
                .map(|i| {
                    let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_3 + std::f32::consts::FRAC_PI_6).sin_cos();
                    (center.0 + SIDE * cos, center.1 + SIDE * sin)
                })
                .collect();
            // A few cells are plates that catch the light.
            if (row * 2 + column * 3) % 5 == 1 {
                art.polygon(&corners, art.gradient((c.highlight, 0.30 * near), (c.sheen, 0.05 * near), 150.));
            }
            // Three sides per cell, so shared ones are drawn once.
            for side in 2..5 {
                art.line(corners[side], corners[side + 1], 0.005, c.sheen, 0.42 * near);
            }
            art.disk(corners[3], 0.0085, art.color(c.highlight, 0.62 * near).into());
            art.disk(corners[4], 0.0085, art.color(c.highlight, 0.62 * near).into());
        }
    }
}

/// A crescent whose dark side is barely lit, among stars.
fn paint_night(art: &mut Artwork, c: &Colors) {
    let moon = (0.25, 0.54);
    art.glow(moon, 0.14, 0.20, c.icon_script, 0.40);
    art.glow((0.20, 0.90), 0.14, 0.18, c.chart_memory, 0.22);
    art.disk(moon, 0.176, art.gradient((c.icon_script, 0.05), (c.icon_script, 0.13), 225.));
    art.crescent(moon, 0.18, (0.075, -0.045), 0.150, art.gradient((c.highlight, 0.66), (c.icon_script, 0.26), 160.));
    for (x, y, radius, strength) in [
        (0.07, 0.26, 0.011, 0.52),
        (0.38, 0.22, 0.015, 0.58),
        (0.52, 0.37, 0.022, 0.68),
        (0.34, 0.47, 0.009, 0.50),
        (0.60, 0.62, 0.011, 0.36),
        (0.47, 0.78, 0.013, 0.42),
        (0.74, 0.47, 0.008, 0.30),
    ] {
        art.star((x, y), radius, c.highlight, strength);
    }
    for (x, y) in [(0.20, 0.17), (0.46, 0.53), (0.66, 0.27), (0.06, 0.78), (0.68, 0.78), (0.29, 0.81)] {
        art.disk((x, y), 0.003, art.color(c.highlight, 0.42).into());
    }
    // A shooting star.
    let tail = art.fade(c.highlight, 0.55, 235.);
    art.polygon(&[(0.560, 0.160), (0.563, 0.166), (0.70, 0.075)], tail);
}

/// Curtains of light hanging in folds over a line of pines.
fn paint_aurora(art: &mut Artwork, c: &Colors) {
    const RAYS: usize = 26;
    art.glow((0.20, 0.66), 0.16, 0.20, c.chart_gpu, 0.26);
    art.glow((0.52, 0.56), 0.10, 0.20, c.chart_memory, 0.18);
    // (foot of the curtain, its height, where the fold starts, colour, strength)
    for (foot, height, phase, color, strength) in
        [(0.50, 0.34, 2.2, c.chart_memory, 0.34), (0.72, 0.42, 0.0, c.chart_gpu, 0.52)]
    {
        let at = |x: f32| {
            let fold = (x * 7.5 + phase).sin() * 0.055 + (x * 3.1 + phase).cos() * 0.03;
            foot - x * 0.20 + fold
        };
        let width = 1.0 / RAYS as f32;
        for ray in 0..RAYS {
            let (left, right) = (ray as f32 * width, (ray + 1) as f32 * width);
            let x = left + width / 2.0;
            // Rays differ in length and light; the curtain thins out to the right.
            let vary = 0.5 + 0.5 * (x * 23.0 + phase * 1.7).sin();
            let tall = height * (0.62 + 0.38 * vary) * (1.0 - x * 0.35);
            let light = strength * (0.55 + 0.45 * vary) * (1.0 - x).powf(1.3);
            art.polygon(
                &[(left, at(left)), (right, at(right)), (right, at(right) - tall), (left, at(left) - tall)],
                art.fade(color, light, 0.),
            );
        }
        let hem: Vec<Coordinate> = (0..=RAYS).map(|i| (i as f32 * width, at(i as f32 * width))).collect();
        art.ribbon(&hem, |t| 0.004 * (1.0 - t), art.gradient((c.sheen, strength * 0.7), (c.sheen, 0.), 90.));
    }
    for (x, y, r) in [(0.10, 0.20, 0.008), (0.34, 0.12, 0.011), (0.60, 0.17, 0.007), (0.80, 0.33, 0.009)] {
        art.star((x, y), r, c.highlight, 0.55);
    }
    let dark = c.well;
    art.shape(
        (0., 0.88),
        &[
            ((0.20, 0.83), (0.42, 0.86), (0.62, 0.93)),
            ((0.74, 0.97), (0.84, 0.99), (0.94, 1.)),
            ((0.6, 1.), (0.3, 1.), (0., 1.)),
        ],
        art.gradient((dark, 0.75), (dark, 0.), 90.),
    );
    for (x, foot, h) in [
        (0.02, 0.90, 0.17),
        (0.075, 0.90, 0.12),
        (0.13, 0.90, 0.19),
        (0.19, 0.89, 0.13),
        (0.25, 0.90, 0.10),
        (0.32, 0.90, 0.15),
        (0.38, 0.91, 0.09),
        (0.47, 0.92, 0.11),
        (0.56, 0.94, 0.08),
    ] {
        art.pine((x, foot), h, dark, 0.72 * (1.0 - x));
    }
}

/// Tongues of fire behind the footer, hotter towards their heart, and rising sparks.
fn paint_fire(art: &mut Artwork, c: &Colors) {
    art.glow((0.24, 0.86), 0.20, 0.20, c.icon_script, 0.42);
    for (x, half, height, lean) in [(0.06, 0.13, 0.57, -0.35), (0.46, 0.13, 0.51, 0.55), (0.25, 0.19, 0.83, 0.25)] {
        for (scale, tall, color, low, high) in [
            (1.0, 1.0, c.danger, 0.40, 0.10),
            (0.70, 0.70, c.icon_script, 0.46, 0.16),
            (0.40, 0.44, c.sheen, 0.60, 0.22),
        ] {
            art.flame((x, 1.09), half * scale, height * tall, lean, art.gradient((color, low), (color, high), 0.));
        }
    }
    for (x, y, r, strength) in [
        (0.12, 0.38, 0.0055, 0.60),
        (0.40, 0.30, 0.0070, 0.65),
        (0.36, 0.44, 0.0045, 0.70),
        (0.52, 0.42, 0.0050, 0.50),
        (0.47, 0.18, 0.0040, 0.40),
        (0.62, 0.55, 0.0045, 0.40),
        (0.21, 0.22, 0.0045, 0.45),
        (0.60, 0.30, 0.0035, 0.35),
    ] {
        art.disk((x, y), r * 2.6, art.color(c.warning, strength * 0.22).into());
        art.disk((x, y), r, art.color(c.warning, strength).into());
    }
}

/// Two leafy branches: every leaf hangs from its stem and leans with it.
fn paint_foliage(art: &mut Artwork, c: &Colors) {
    let tint = c.sheen;
    art.glow((0.18, 0.72), 0.17, 0.20, tint, 0.22);
    art.branch(
        &Branch { path: [(-0.01, 0.80), (0.20, 0.84), (0.42, 0.78), (0.74, 0.65)], pairs: 6, leaf: 0.14 },
        tint,
        0.17,
    );
    art.branch(
        &Branch { path: [(-0.01, 0.74), (0.14, 0.66), (0.24, 0.46), (0.50, 0.17)], pairs: 6, leaf: 0.225 },
        tint,
        0.36,
    );
    // Fireflies.
    for (x, y, strength) in [(0.52, 0.47, 0.60), (0.08, 0.30, 0.45), (0.63, 0.36, 0.40), (0.33, 0.13, 0.35)] {
        art.disk((x, y), 0.014, art.color(c.warning, strength * 0.20).into());
        art.disk((x, y), 0.005, art.color(c.warning, strength).into());
    }
}

/// A low sun over dunes; each crest parts the lit slope from the shaded one.
fn paint_dunes(art: &mut Artwork, c: &Colors) {
    let (tint, warm) = (c.sheen, c.icon_script);
    art.glow((0.30, 0.50), 0.13, 0.21, tint, 0.45);
    art.disk((0.30, 0.50), 0.105, art.gradient((tint, 0.40), (c.highlight, 0.25), 160.));
    // Far ridge.
    art.shape(
        (0., 0.70),
        &[
            ((0.12, 0.66), (0.22, 0.655), (0.34, 0.69)),
            ((0.54, 0.75), (0.72, 0.84), (1., 0.88)),
            ((1., 0.92), (1., 0.96), (1., 1.)),
            ((0.6, 1.), (0.3, 1.), (0., 1.)),
        ],
        art.fade(tint, 0.34, 90.),
    );
    // Middle dune: its crest falls from the peak in a slow S.
    art.shape(
        (0.10, 1.),
        &[
            ((0.20, 0.90), (0.30, 0.78), (0.44, 0.735)),
            ((0.60, 0.80), (0.74, 0.92), (0.98, 1.)),
            ((0.7, 1.), (0.4, 1.), (0.10, 1.)),
        ],
        art.gradient((warm, 0.10), (tint, 0.04), 90.),
    );
    art.shape(
        (0.44, 0.735),
        &[
            ((0.60, 0.80), (0.74, 0.92), (0.98, 1.)),
            ((0.80, 1.), (0.66, 1.), (0.52, 1.)),
            ((0.60, 0.92), (0.40, 0.86), (0.44, 0.735)),
        ],
        art.gradient((warm, 0.24), (warm, 0.03), 120.),
    );
    // Near dune.
    art.shape(
        (0., 0.79),
        &[
            ((0.10, 0.775), (0.17, 0.79), (0.23, 0.82)),
            ((0.36, 0.89), (0.48, 0.97), (0.66, 1.)),
            ((0.4, 1.), (0.2, 1.), (0., 1.)),
        ],
        art.gradient((tint, 0.40), (tint, 0.10), 120.),
    );
    art.shape(
        (0.23, 0.82),
        &[
            ((0.36, 0.89), (0.48, 0.97), (0.66, 1.)),
            ((0.50, 1.), (0.38, 1.), (0.26, 1.)),
            ((0.33, 0.95), (0.19, 0.90), (0.23, 0.82)),
        ],
        art.gradient((warm, 0.30), (warm, 0.06), 120.),
    );
}

/// A cherry branch in bloom, with buds at its end and petals carried away.
fn paint_blossom(art: &mut Artwork, c: &Colors) {
    let (petal, heart, light) = (c.sheen, c.icon_script, c.highlight);
    art.glow((0.20, 0.68), 0.19, 0.20, petal, 0.42);
    let main = [(-0.01, 0.80), (0.16, 0.76), (0.28, 0.56), (0.56, 0.42)];
    let twig = [(0.14, 0.72), (0.12, 0.60), (0.12, 0.46), (0.20, 0.32)];
    // (centre, radius, turn, strength)
    let flowers =
        [((0.43, 0.51), 0.105, 0.5, 0.36), ((0.13, 0.48), 0.095, 2.0, 0.36), ((0.23, 0.68), 0.165, 0.0, 0.44)];
    // Petals are translucent, so the wood behind them is left out instead of showing through.
    let covered = |(x, y): Coordinate| flowers.iter().any(|&((fx, fy), r, ..)| (x - fx).hypot(y - fy) < r * 0.82);
    for (path, width) in [(&main, 0.011), (&twig, 0.007)] {
        art.stem(path, width, heart, 0.40, covered);
    }
    for (path, t, length, turn) in
        [(&main, 1.0, 0.055, 0.0), (&main, 0.90, 0.05, -0.9), (&twig, 1.0, 0.05, 0.1), (&twig, 0.74, 0.045, 0.9)]
    {
        art.bud(path, t, length, turn, petal, heart, 0.55);
    }
    for (center, radius, turn, strength) in flowers {
        art.flower(center, radius, turn, petal, heart, light, strength);
    }
    for (base, tip) in [
        ((0.60, 0.62), (0.655, 0.575)),
        ((0.40, 0.24), (0.46, 0.215)),
        ((0.72, 0.40), (0.745, 0.35)),
        ((0.50, 0.76), (0.545, 0.79)),
    ] {
        art.leaf(base, tip, 0.30, 0.10, petal, 0.42);
    }
}

/// A stem with alternating leaves.
struct Branch {
    path: [Coordinate; 4],
    pairs: usize,
    /// Length of the longest leaf.
    leaf: f32,
}

/// The point of a cubic curve at `t` and its unit direction there.
fn along([a, b, c, d]: &[Coordinate; 4], t: f32) -> (Coordinate, Coordinate) {
    let u = 1.0 - t;
    let mix = |a: f32, b: f32, c: f32, d: f32| {
        (
            u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d,
            u * u * (b - a) + 2.0 * u * t * (c - b) + t * t * (d - c),
        )
    };
    let ((x, dx), (y, dy)) = (mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1));
    let length = dx.hypot(dy).max(f32::EPSILON);
    ((x, y), (dx / length, dy / length))
}

fn turned((x, y): Coordinate, angle: f32) -> Coordinate {
    let (sin, cos) = angle.sin_cos();
    (x * cos - y * sin, x * sin + y * cos)
}

struct Artwork<'a> {
    window: &'a mut Window,
    bounds: Bounds<Pixels>,
    alpha: f32,
}

impl Artwork<'_> {
    fn point(&self, (x, y): Coordinate) -> Point<Pixels> {
        self.bounds.origin + point(self.bounds.size.width * x, self.bounds.size.height * y)
    }

    fn paint(&mut self, path: PathBuilder, fill: impl Into<Background>) {
        if let Ok(path) = path.build() {
            self.window.paint_path(path, fill);
        }
    }

    // Artistic opacity is independent of how the same token is used on UI strokes or fills.
    fn color(&self, mut color: Rgba, opacity: f32) -> Hsla {
        color.a = 255;
        hsla(color).opacity(opacity * self.alpha)
    }

    fn gradient(&self, (from, start): (Rgba, f32), (to, end): (Rgba, f32), angle: f32) -> Background {
        linear_gradient(
            angle,
            linear_color_stop(self.color(from, start), 0.),
            linear_color_stop(self.color(to, end), 1.),
        )
    }

    fn fade(&self, color: Rgba, opacity: f32, angle: f32) -> Background {
        self.gradient((color, opacity), (color, 0.), angle)
    }

    fn polygon(&mut self, points: &[Coordinate], fill: Background) {
        let mut path = PathBuilder::fill();
        path.add_polygon(&points.iter().map(|&p| self.point(p)).collect::<Vec<_>>(), true);
        self.paint(path, fill);
    }

    fn curve(&self, path: &mut PathBuilder, (a, b, end): Curve) {
        path.cubic_bezier_to(self.point(end), self.point(a), self.point(b));
    }

    fn shape(&mut self, start: Coordinate, curves: &[Curve], fill: Background) {
        let mut path = PathBuilder::fill();
        path.move_to(self.point(start));
        for &curve in curves {
            self.curve(&mut path, curve);
        }
        path.close();
        self.paint(path, fill);
    }

    /// A straight line between two points.
    fn line(&mut self, from: Coordinate, to: Coordinate, width: f32, color: Rgba, opacity: f32) {
        let mut path = PathBuilder::stroke((self.bounds.size.height * width).clamp(px(0.5), px(2.)));
        path.move_to(self.point(from));
        path.line_to(self.point(to));
        self.paint(path, self.color(color, opacity));
    }

    /// A band along `spine` whose half width at `t` (0 to 1) is `half(t)`.
    fn ribbon(&mut self, spine: &[Coordinate], half: impl Fn(f32) -> f32, fill: Background) {
        let last = spine.len() - 1;
        let edge = |side: f32| {
            let half = &half;
            (0..=last).map(move |i| {
                let (before, after) = (spine[i.saturating_sub(1)], spine[(i + 1).min(last)]);
                let (dx, dy) = (after.0 - before.0, after.1 - before.1);
                let reach = side * half(i as f32 / last as f32) / dx.hypot(dy).max(f32::EPSILON);
                (spine[i].0 - dy * reach, spine[i].1 + dx * reach)
            })
        };
        let outline: Vec<Coordinate> = edge(1.0).chain(edge(-1.0).collect::<Vec<_>>().into_iter().rev()).collect();
        self.polygon(&outline, fill);
    }

    /// A woody stem that tapers to its end, interrupted where `hidden` says so.
    fn stem(
        &mut self,
        path: &[Coordinate; 4],
        width: f32,
        color: Rgba,
        opacity: f32,
        hidden: impl Fn(Coordinate) -> bool,
    ) {
        const STEPS: usize = 40;
        let fill: Background = self.color(color, opacity).into();
        let taper = |i: usize| width / 2.0 * (1.0 - i as f32 / STEPS as f32 * 0.75);
        let mut run: Vec<Coordinate> = Vec::new();
        for i in 0..=STEPS + 1 {
            let spot = (i <= STEPS).then(|| along(path, i as f32 / STEPS as f32).0).filter(|&p| !hidden(p));
            if let Some(spot) = spot {
                run.push(spot);
                continue;
            }
            if run.len() > 1 {
                let (first, last) = (taper(i - run.len()), taper(i - 1));
                self.ribbon(&run, |t| first + (last - first) * t, fill);
            }
            run.clear();
        }
    }

    fn branch(&mut self, branch: &Branch, color: Rgba, opacity: f32) {
        self.stem(&branch.path, 0.010, color, opacity * 1.25, |_| false);
        let count = branch.pairs * 2;
        for i in 0..count {
            // Leaves shorten and close up towards the tip.
            let t = 0.10 + 0.86 * (i as f32 / count as f32);
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let (base, direction) = along(&branch.path, t);
            let (dx, dy) = turned(direction, side * (0.95 - 0.35 * t));
            let length = branch.leaf * (0.72 + 0.6 * t - 0.95 * t * t);
            self.leaf(base, (base.0 + dx * length, base.1 + dy * length), 0.24, -side * 0.10, color, opacity);
        }
        let (tip, (dx, dy)) = along(&branch.path, 1.0);
        let length = branch.leaf * 0.5;
        self.leaf(tip, (tip.0 + dx * length, tip.1 + dy * length), 0.22, 0.05, color, opacity);
    }

    fn glow(&mut self, center: Coordinate, radius: f32, blur: f32, color: Rgba, opacity: f32) {
        let r = self.bounds.size.height * radius;
        let p = self.point(center);
        self.window.paint_drop_shadows(
            Bounds::new(p - point(r, r), size(r * 2., r * 2.)),
            r.into(),
            &[BoxShadow {
                color: self.color(color, opacity),
                offset: point(px(0.), px(0.)),
                blur_radius: self.bounds.size.height * blur,
                spread_radius: px(0.),
                inset: false,
            }],
        );
    }

    fn disk(&mut self, (x, y): Coordinate, r: f32, fill: Background) {
        let k = r * 0.552_284_8;
        self.shape(
            (x - r, y),
            &[
                ((x - r, y - k), (x - k, y - r), (x, y - r)),
                ((x + k, y - r), (x + r, y - k), (x + r, y)),
                ((x + r, y + k), (x + k, y + r), (x, y + r)),
                ((x - k, y + r), (x - r, y + k), (x - r, y)),
            ],
            fill,
        );
    }

    fn star(&mut self, (x, y): Coordinate, r: f32, color: Rgba, opacity: f32) {
        let n = r * 0.26;
        self.polygon(
            &[
                (x, y - r),
                (x + n, y - n),
                (x + r, y),
                (x + n, y + n),
                (x, y + r),
                (x - n, y + n),
                (x - r, y),
                (x - n, y - n),
            ],
            self.color(color, opacity).into(),
        );
    }

    /// A pointed leaf bent by `bend`, folded at its midrib so that one half catches more light.
    fn leaf(&mut self, base: Coordinate, tip: Coordinate, width: f32, bend: f32, color: Rgba, opacity: f32) {
        let (dx, dy) = (tip.0 - base.0, tip.1 - base.1);
        let at = |along: f32, offset: f32| (base.0 + dx * along - dy * offset, base.1 + dy * along + dx * offset);
        for (side, light) in [(width, 1.0), (-width, 0.62)] {
            self.shape(
                base,
                &[(at(0.18, bend + side), at(0.66, bend + side * 0.82), tip), (at(0.66, bend), at(0.33, bend), base)],
                self.gradient((color, opacity * light), (color, opacity * light * 0.45), 30.),
            );
        }
    }

    /// The part of a disk that a second one, moved by `shift`, leaves uncovered.
    fn crescent(&mut self, center: Coordinate, r: f32, shift: Coordinate, inner: f32, fill: Background) {
        let gap = shift.0.hypot(shift.1);
        let along = (gap * gap + r * r - inner * inner) / (2.0 * gap);
        let across = (r * r - along * along).max(0.0).sqrt();
        let (ux, uy) = (shift.0 / gap, shift.1 / gap);
        let horn = |side: f32| {
            self.point((center.0 + ux * along - uy * across * side, center.1 + uy * along + ux * across * side))
        };
        let (from, to) = (horn(1.0), horn(-1.0));
        let radii = |r: f32| point(self.bounds.size.width * r, self.bounds.size.height * r);
        let mut path = PathBuilder::fill();
        path.move_to(from);
        path.arc_to(radii(r), px(0.), true, true, to);
        path.arc_to(radii(inner), px(0.), true, false, from);
        path.close();
        self.paint(path, fill);
    }

    /// A tongue of fire standing on `foot`, its tip leaning by `lean` half widths.
    fn flame(&mut self, foot: Coordinate, half: f32, height: f32, lean: f32, fill: Background) {
        let at = |across: f32, up: f32| (foot.0 + half * across, foot.1 - height * up);
        self.shape(
            at(0., 0.),
            &[
                (at(-0.70, 0.), at(-1.08, 0.14), at(-0.96, 0.34)),
                (at(-0.84, 0.54), at(-0.05 + lean * 0.2, 0.62), at(lean, 1.)),
                (at(lean + 0.22, 0.78), at(0.98, 0.62), at(0.96, 0.32)),
                (at(0.96, 0.12), at(0.66, 0.), at(0., 0.)),
            ],
            fill,
        );
    }

    /// A pine seen from afar: three tiers and a trunk hidden by the ground.
    fn pine(&mut self, foot: Coordinate, height: f32, color: Rgba, opacity: f32) {
        let at = |across: f32, up: f32| (foot.0 + height * across, foot.1 - height * up);
        let half = [(0., 1.), (0.12, 0.70), (0.07, 0.70), (0.19, 0.38), (0.11, 0.38), (0.25, 0.)];
        let outline: Vec<Coordinate> =
            (half.iter().map(|&(x, y)| at(x, y))).chain(half.iter().skip(1).rev().map(|&(x, y)| at(-x, y))).collect();
        self.polygon(&outline, self.color(color, opacity).into());
    }

    /// A closed bud on a short stalk, `turn` radians off the branch.
    #[allow(clippy::too_many_arguments)]
    fn bud(&mut self, path: &[Coordinate; 4], t: f32, length: f32, turn: f32, petal: Rgba, stalk: Rgba, opacity: f32) {
        let (from, direction) = along(path, t);
        let (dx, dy) = turned(direction, turn);
        let at = |reach: f32| (from.0 + dx * length * reach, from.1 + dy * length * reach);
        self.line(from, at(0.55), 0.005, stalk, opacity * 0.6);
        self.leaf(at(0.45), at(1.35), 0.42, 0., petal, opacity);
        self.disk(at(0.52), length * 0.13, self.color(stalk, opacity * 0.8).into());
    }

    #[allow(clippy::too_many_arguments)]
    fn flower(
        &mut self,
        center: Coordinate,
        radius: f32,
        turn: f32,
        petal: Rgba,
        heart: Rgba,
        light: Rgba,
        opacity: f32,
    ) {
        let spoke = |i: usize, count: usize, along: f32, side: f32| {
            let (sin, cos) = (i as f32 * std::f32::consts::TAU / count as f32 - 1.1 + turn).sin_cos();
            (center.0 + radius * (along * cos - side * sin), center.1 + radius * (along * sin + side * cos))
        };
        for i in 0..5 {
            let at = |along: f32, side: f32| spoke(i, 5, along, side);
            self.shape(
                at(0.02, 0.),
                &[
                    (at(0.26, -0.46), at(0.86, -0.68), at(0.99, -0.16)),
                    (at(0.98, -0.08), at(0.93, -0.03), at(0.90, 0.)),
                    (at(0.93, 0.03), at(0.98, 0.08), at(0.99, 0.16)),
                    (at(0.86, 0.68), at(0.26, 0.46), at(0.02, 0.)),
                ],
                self.gradient((petal, opacity), (light, opacity * 0.6), 145.),
            );
        }
        for i in 0..10 {
            let reach = if i % 2 == 0 { 0.40 } else { 0.30 };
            self.line(center, spoke(i, 10, reach, 0.), 0.003, heart, opacity * 0.9);
            self.disk(spoke(i, 10, reach, 0.), radius * 0.028, self.color(heart, opacity * 1.6).into());
        }
        self.disk(center, radius * 0.085, self.color(heart, opacity * 1.5).into());
    }
}

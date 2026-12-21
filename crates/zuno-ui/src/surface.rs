//! Native, static theme ornaments. The same paths paint the live surfaces and the theme gallery.
use zuno_core::{
    theme::SurfaceTreatment,
    tokens::{ResolvedTheme, Rgba},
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

    match theme.treatment {
        SurfaceTreatment::Frost => {
            // Translucent ice facets. The pale, upward-facing planes catch the light.
            art.glow((0.18, 0.82), 0.19, 0.19, tint, 0.32);
            art.polygon(&[(0., 0.52), (0.26, 0.27), (0.58, 1.), (0., 1.)], art.fade(tint, 0.40, 35.));
            art.polygon(
                &[(0., 0.52), (0.26, 0.27), (0.17, 0.80), (0., 0.91)],
                art.gradient((c.highlight, 0.68), (tint, 0.06), 210.),
            );
            art.polygon(&[(0.17, 0.80), (0.26, 0.27), (0.58, 1.)], art.fade(c.icon_script, 0.20, 10.));
            art.polygon(
                &[(0., 0.84), (0.18, 0.65), (0.40, 1.), (0., 1.)],
                art.gradient((c.highlight, 0.50), (tint, 0.12), 150.),
            );
            art.polygon(&[(0.26, 0.27), (0.29, 0.42), (0.23, 0.47)], art.fade(c.highlight, 0.75, 180.));
        }
        SurfaceTreatment::Graphite => {
            // Two overlapping bevelled plates, with short engraved marks on the lower bevel.
            art.glow((0.14, 0.89), 0.16, 0.18, tint, 0.14);
            art.polygon(
                &[(0., 0.62), (0.12, 0.62), (0.40, 0.90), (0.67, 0.90), (0.77, 1.), (0., 1.)],
                art.fade(tint, 0.15, 45.),
            );
            art.polygon(
                &[
                    (0., 0.62),
                    (0.12, 0.62),
                    (0.40, 0.90),
                    (0.67, 0.90),
                    (0.69, 0.92),
                    (0.39, 0.92),
                    (0.11, 0.65),
                    (0., 0.65),
                ],
                art.fade(c.highlight, 0.21, 60.),
            );
            art.polygon(
                &[(0., 0.80), (0.07, 0.80), (0.25, 0.98), (0.51, 1.), (0., 1.)],
                art.gradient((c.well, 0.33), (c.well, 0.), 40.),
            );
            for x in [0.035, 0.075, 0.115] {
                art.polygon(
                    &[(x, 0.91), (x + 0.02, 0.89), (x + 0.03, 0.90), (x + 0.01, 0.92)],
                    art.fade(tint, 0.26, 45.),
                );
            }
        }
        SurfaceTreatment::Midnight => {
            // A small crescent in a violet haze, surrounded by a loose scatter of starlight.
            art.glow((0.24, 0.58), 0.12, 0.19, c.icon_script, 0.40);
            art.glow((0.20, 0.86), 0.14, 0.18, c.chart_memory, 0.25);
            art.shape(
                (0.37, 0.35),
                &[
                    ((0.21, 0.28), (0.09, 0.40), (0.09, 0.53)),
                    ((0.09, 0.67), (0.21, 0.76), (0.37, 0.70)),
                    ((0.25, 0.67), (0.20, 0.61), (0.20, 0.51)),
                    ((0.20, 0.43), (0.27, 0.37), (0.37, 0.35)),
                ],
                art.gradient((c.highlight, 0.58), (c.icon_script, 0.14), 145.),
            );
            for (x, y, radius, strength) in [
                (0.06, 0.28, 0.010, 0.52),
                (0.40, 0.22, 0.014, 0.58),
                (0.49, 0.40, 0.020, 0.65),
                (0.34, 0.54, 0.008, 0.45),
                (0.57, 0.70, 0.009, 0.27),
                (0.43, 0.83, 0.012, 0.40),
                (0.12, 0.88, 0.006, 0.42),
            ] {
                art.star((x, y), radius, c.highlight, strength);
            }
        }
        SurfaceTreatment::Aurora => {
            // Soft folds converge toward a high, vanishing tip like an aurora in the sky.
            art.glow((0.12, 0.83), 0.18, 0.19, c.chart_gpu, 0.35);
            art.glow((0.39, 0.75), 0.13, 0.20, c.chart_memory, 0.22);
            art.shape(
                (0., 0.42),
                &[((0.23, 0.66), (0.47, 0.83), (0.88, 0.21)), ((0.52, 0.86), (0.24, 0.93), (0., 0.69))],
                art.fade(c.chart_memory, 0.30, 55.),
            );
            art.shape(
                (0., 0.68),
                &[((0.21, 0.92), (0.43, 0.67), (0.78, 0.24)), ((0.44, 0.85), (0.22, 0.99), (0., 0.91))],
                art.fade(c.chart_gpu, 0.46, 45.),
            );
            art.shape(
                (0., 0.72),
                &[((0.24, 0.96), (0.49, 0.59), (0.78, 0.24)), ((0.48, 0.64), (0.24, 0.99), (0., 0.75))],
                art.fade(tint, 0.46, 45.),
            );
        }
        SurfaceTreatment::Ember => {
            // Fluid, overlapping flame tongues and small sparks rising out of the warmer light.
            art.glow((0.18, 0.87), 0.19, 0.19, c.icon_script, 0.42);
            art.shape(
                (0., 1.),
                &[
                    ((0.30, 0.72), (0.06, 0.62), (0.30, 0.36)),
                    ((0.21, 0.68), (0.52, 0.65), (0.47, 0.87)),
                    ((0.46, 0.92), (0.43, 0.95), (0.43, 1.)),
                ],
                art.gradient((c.danger, 0.29), (c.danger, 0.04), 30.),
            );
            art.shape(
                (0.04, 1.),
                &[
                    ((0.20, 0.86), (0.22, 0.74), (0.18, 0.57)),
                    ((0.44, 0.77), (0.34, 0.87), (0.59, 0.60)),
                    ((0.58, 0.83), (0.51, 0.92), (0.47, 1.)),
                ],
                art.fade(c.icon_script, 0.40, 20.),
            );
            art.shape(
                (0.12, 1.),
                &[((0.34, 0.82), (0.26, 0.76), (0.38, 0.63)), ((0.28, 0.86), (0.48, 0.9), (0.39, 1.))],
                art.fade(tint, 0.43, 10.),
            );
            for (x, y, radius) in [
                (0.08, 0.47, 0.007),
                (0.38, 0.32, 0.009),
                (0.43, 0.52, 0.006),
                (0.61, 0.49, 0.012),
                (0.54, 0.75, 0.006),
            ] {
                art.star((x, y), radius, c.warning, 0.50);
            }
        }
        SurfaceTreatment::Forest => {
            // A botanical sprig rising out of moss-coloured light.
            art.glow((0.18, 0.79), 0.17, 0.20, tint, 0.25);
            art.stroke((0.08, 1.), &[((0.24, 0.84), (0.24, 0.53), (0.62, 0.26))], tint, 0.43);
            for (base, tip, width, strength) in [
                ((0.15, 0.90), (0.03, 0.66), 0.30, 0.32),
                ((0.19, 0.83), (0.44, 0.78), 0.32, 0.30),
                ((0.25, 0.72), (0.10, 0.43), 0.30, 0.29),
                ((0.31, 0.60), (0.54, 0.59), 0.32, 0.26),
                ((0.39, 0.49), (0.29, 0.24), 0.30, 0.26),
                ((0.49, 0.39), (0.70, 0.36), 0.28, 0.24),
                ((0.60, 0.28), (0.68, 0.12), 0.24, 0.22),
            ] {
                art.leaf(base, tip, width, tint, strength);
            }
            for (x, y) in [(0.07, 0.55), (0.50, 0.70), (0.58, 0.48)] {
                art.star((x, y), 0.007, c.warning, 0.44);
            }
        }
        SurfaceTreatment::Sand => {
            // A sun and three soft dune ridges, layered from distant to foreground.
            art.glow((0.22, 0.56), 0.13, 0.21, tint, 0.45);
            art.disk((0.26, 0.48), 0.10, art.gradient((tint, 0.38), (c.highlight, 0.25), 160.));
            art.shape(
                (0., 0.69),
                &[
                    ((0.18, 0.59), (0.43, 0.64), (0.55, 0.78)),
                    ((0.68, 0.88), (0.79, 0.97), (0.93, 1.)),
                    ((0.53, 1.), (0.24, 1.), (0., 1.)),
                ],
                art.fade(tint, 0.26, 45.),
            );
            art.shape(
                (0., 0.90),
                &[
                    ((0.15, 0.94), (0.25, 0.69), (0.44, 0.75)),
                    ((0.61, 0.80), (0.65, 0.94), (0.80, 1.)),
                    ((0.50, 1.), (0.25, 1.), (0., 1.)),
                ],
                art.gradient((c.icon_script, 0.27), (tint, 0.03), 45.),
            );
            art.shape(
                (0., 0.89),
                &[
                    ((0.18, 0.80), (0.33, 0.84), (0.48, 0.94)),
                    ((0.54, 0.98), (0.60, 1.), (0.64, 1.)),
                    ((0.40, 1.), (0.20, 1.), (0., 1.)),
                ],
                art.gradient((c.icon_script, 0.31), (tint, 0.08), 30.),
            );
        }
        SurfaceTreatment::Rose => {
            // Porcelain pink blossoms with translucent overlapping petals and drifting petals.
            art.glow((0.18, 0.82), 0.20, 0.19, tint, 0.45);
            art.flower((0.21, 0.77), 0.20, tint, c.icon_script, c.highlight, 0.36);
            art.flower((0.43, 0.85), 0.13, tint, c.icon_script, c.highlight, 0.25);
            art.flower((0.13, 0.50), 0.105, tint, c.icon_script, c.highlight, 0.28);
            art.leaf((0.50, 0.60), (0.55, 0.51), 0.40, tint, 0.24);
            art.leaf((0.37, 0.39), (0.48, 0.35), 0.38, tint, 0.22);
        }
    }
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

    fn stroke(&mut self, start: Coordinate, curves: &[Curve], color: Rgba, opacity: f32) {
        let width = (self.bounds.size.height * 0.004).clamp(px(0.7), px(1.5));
        let mut path = PathBuilder::stroke(width);
        path.move_to(self.point(start));
        for &curve in curves {
            self.curve(&mut path, curve);
        }
        self.paint(path, self.color(color, opacity));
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

    fn leaf(&mut self, base: Coordinate, tip: Coordinate, width: f32, color: Rgba, opacity: f32) {
        let (x, y) = base;
        let dx = tip.0 - x;
        let dy = tip.1 - y;
        let at = |along: f32, offset: f32| (x + dx * along - dy * offset, y + dy * along + dx * offset);
        self.shape(
            base,
            &[(at(0.23, width), at(0.75, width * 0.9), tip), (at(0.65, -width), at(0.19, -width * 0.9), base)],
            self.gradient((color, opacity), (color, opacity * 0.3), 30.),
        );
    }

    fn flower(&mut self, center: Coordinate, radius: f32, petal: Rgba, heart: Rgba, light: Rgba, opacity: f32) {
        for i in 0..5 {
            let angle = i as f32 * std::f32::consts::TAU / 5.0 - 1.1;
            let (sin, cos) = angle.sin_cos();
            let at = |along: f32, side: f32| {
                (center.0 + radius * (along * cos - side * sin), center.1 + radius * (along * sin + side * cos))
            };
            self.shape(
                at(0.03, 0.),
                &[
                    (at(0.34, -0.39), at(1.01, -0.40), at(0.93, -0.11)),
                    (at(0.89, -0.04), at(0.89, 0.04), at(0.93, 0.11)),
                    (at(1.01, 0.40), at(0.34, 0.39), at(0.03, 0.)),
                ],
                self.gradient((petal, opacity), (light, opacity * 0.55), 145.),
            );
        }
        self.disk(center, radius * 0.11, self.color(heart, opacity * 1.3).into());
        self.star(center, radius * 0.06, light, opacity);
    }
}

//! Native, static theme ornaments. The same paths paint the live surfaces and the theme gallery.
use zuno_core::{
    theme::SurfaceTreatment,
    tokens::{ResolvedTheme, Rgba},
};
use zuno_shell::gpui::{
    Background, Bounds, IntoElement, PathBuilder, Pixels, Point, Styled as _, Window, canvas, linear_color_stop,
    linear_gradient, point, px, size,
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

/// Paint ornament inside the dock's safe inner rectangle, already inset from its live outline.
pub fn paint_dock(window: &mut Window, bounds: Bounds<Pixels>, theme: &ResolvedTheme, alpha: f32) {
    if bounds.size.width < px(12.0) || bounds.size.height < px(4.0) {
        return;
    }
    let c = &theme.colors;
    let a = c.accent;
    let light = c.mark_start;
    let h = c.highlight;
    let mut art = Artwork { window, bounds, alpha, weight: 0.85 };
    match theme.treatment {
        SurfaceTreatment::Frost => {
            art.polygon(&[(0., 0.), (0.25, 0.), (0.36, 1.), (0.12, 1.)], a, h, 125., 0.2);
            art.polygon(&[(0.70, 0.), (0.85, 0.), (1., 1.), (0.81, 1.)], h, a, 125., 0.25);
            art.line(&[(0.06, 0.), (0.19, 1.)], h, 0.75);
            art.line(&[(0.72, 0.), (0.86, 1.)], light, 0.5);
        }
        SurfaceTreatment::Graphite => {
            art.line(&[(0., 0.70), (0.025, 0.90), (0.975, 0.90), (1., 0.70)], light, 0.55);
            art.line(&[(0., 0.30), (0.025, 0.10), (0.975, 0.10), (1., 0.30)], h, 0.7);
            art.polygon(&[(0.03, 0.14), (0.97, 0.14), (0.86, 0.47), (0.14, 0.47)], h, a, 180., 0.18);
        }
        SurfaceTreatment::Midnight => {
            art.curves((0., 0.90), &[((0.35, 0.10), (0.67, -0.05), (1., 0.43))], light, 0.46);
            art.curves((0., 0.64), &[((0.33, -0.10), (0.72, 0.06), (1., 0.68))], c.chart_memory, 0.5);
            for (x, y) in [(0.06, 0.14), (0.21, 0.84), (0.41, 0.12), (0.65, 0.89), (0.90, 0.13)] {
                art.star(x, y, 1.15, light, 0.7);
            }
        }
        SurfaceTreatment::Aurora => {
            art.ribbon(
                (0.025, 0.32),
                ((0.35, 0.86), (0.62, 0.02), (0.975, 0.67)),
                ((0.62, 0.24), (0.35, 0.98), (0.025, 0.32)),
                a,
                c.chart_memory,
                98.,
                0.28,
            );
            art.curves((0.025, 0.32), &[((0.35, 0.88), (0.62, 0.08), (0.975, 0.67))], light, 0.35);
        }
        SurfaceTreatment::Ember => {
            art.ribbon(
                (0.025, 0.76),
                ((0.18, 0.22), (0.78, 0.88), (0.975, 0.43)),
                ((0.78, 0.98), (0.18, 0.47), (0.025, 0.76)),
                a,
                c.warning,
                95.,
                0.34,
            );
            art.curves((0.025, 0.76), &[((0.18, 0.22), (0.78, 0.88), (0.975, 0.43))], light, 0.48);
        }
        SurfaceTreatment::Forest => {
            art.curves((0., 0.88), &[((0.31, 0.64), (0.68, 0.37), (1., 0.15))], c.warning, 0.58);
            for x in [0.08, 0.32, 0.57, 0.82] {
                art.ribbon(
                    (x, 0.75 - x * 0.6),
                    ((x + 0.05, 0.03), (x + 0.10, 0.10), (x + 0.13, 0.12)),
                    ((x + 0.10, 0.58), (x + 0.05, 0.82), (x, 0.75 - x * 0.6)),
                    a,
                    c.warning,
                    120.,
                    0.36,
                );
            }
        }
        SurfaceTreatment::Sand => {
            art.curves(
                (0., 0.92),
                &[((0.26, 0.08), (0.30, 0.08), (0.55, 0.92)), ((0.76, 0.16), (0.88, 0.16), (1., 0.56))],
                a,
                0.55,
            );
            art.curves(
                (0., 0.67),
                &[((0.26, 0.02), (0.30, 0.02), (0.55, 0.67)), ((0.76, 0.06), (0.88, 0.06), (1., 0.32))],
                h,
                0.75,
            );
        }
        SurfaceTreatment::Rose => {
            art.ribbon(
                (0., 0.94),
                ((0.25, -0.18), (0.48, 0.05), (0.62, 0.72)),
                ((0.43, 0.98), (0.22, 0.66), (0., 0.94)),
                a,
                light,
                90.,
                0.33,
            );
            art.curves((0.41, 0.98), &[((0.70, -0.25), (0.89, 0.12), (1., 0.71))], c.mark_end, 0.55);
        }
    }
}

fn paint_window(window: &mut Window, bounds: Bounds<Pixels>, theme: &ResolvedTheme, opacity: f32) {
    if bounds.size.width < px(12.0) || bounds.size.height < px(12.0) {
        return;
    }
    let c = &theme.colors;
    let a = c.accent;
    let light = c.mark_start;
    let h = c.highlight;
    let weight = (f32::from(bounds.size.height) / 300.0).clamp(0.65, 1.3);
    let mut art = Artwork { window, bounds, alpha: opacity.clamp(0.0, 1.0), weight };
    match theme.treatment {
        SurfaceTreatment::Frost => {
            // Broad transparent prism planes and a thin reflected bevel.
            art.polygon(&[(0., 0.76), (0.25, 0.40), (0.65, 1.), (0., 1.)], a, h, 145., 0.16);
            art.polygon(&[(0.25, 0.40), (0.46, 0.70), (0.20, 1.), (0., 1.)], h, light, 155., 0.20);
            art.polygon(&[(0.56, 0.), (1., 0.), (1., 0.63), (0.81, 0.36)], light, h, 125., 0.19);
            art.line(&[(0., 0.76), (0.25, 0.40), (0.65, 1.)], light, 0.25);
            art.line(&[(0.56, 0.), (0.81, 0.36), (1., 0.63)], h, 0.6);
            art.line(&[(0.63, 0.), (1., 0.49)], light, 0.23);
        }
        SurfaceTreatment::Graphite => {
            // Machined chamfers and precision inlays along the perimeter.
            art.polygon(&[(0., 0.), (0.53, 0.), (0.37, 0.16), (0.06, 0.16), (0., 0.25)], light, h, 150., 0.11);
            art.polygon(&[(0.68, 0.73), (1., 0.41), (1., 1.), (0.41, 1.)], h, a, 130., 0.12);
            art.line(&[(0.017, 0.31), (0.017, 0.17), (0.12, 0.065), (0.43, 0.065)], light, 0.26);
            art.line(&[(0.09, 0.92), (0.54, 0.92), (0.68, 0.78), (0.98, 0.78)], h, 0.35);
            for y in [0.43, 0.47, 0.51] {
                art.line(&[(0.02, y), (0.04, y - 0.025)], light, 0.38);
            }
        }
        SurfaceTreatment::Midnight => {
            // Orbital chart with a small constellation and luminous stars.
            art.ribbon(
                (0., 0.73),
                ((0.21, 0.21), (0.61, 0.47), (0.87, 1.)),
                ((0.44, 0.64), (0.21, 0.43), (0., 0.96)),
                c.chart_memory,
                light,
                35.,
                0.115,
            );
            art.curves((0., 0.54), &[((0.28, 0.18), (0.70, 0.69), (0.84, 1.))], c.chart_memory, 0.27);
            art.curves((0., 0.63), &[((0.32, 0.20), (0.62, 0.62), (0.75, 1.))], light, 0.42);
            let constellation = [(0.06, 0.24), (0.17, 0.18), (0.23, 0.32), (0.36, 0.26)];
            art.line(&constellation, light, 0.35);
            for (x, y) in
                constellation.into_iter().chain([(0.46, 0.10), (0.12, 0.60), (0.79, 0.15), (0.87, 0.66), (0.34, 0.88)])
            {
                art.star(x, y, 1.6 * weight, light, 0.82);
            }
        }
        SurfaceTreatment::Aurora => {
            art.ribbon(
                (0., 0.12),
                ((0.35, 0.04), (0.42, 0.60), (1., 0.08)),
                ((0.66, 0.60), (0.41, 0.68), (0., 0.35)),
                a,
                c.chart_memory,
                105.,
                0.23,
            );
            art.ribbon(
                (0., 0.72),
                ((0.43, 0.95), (0.58, 0.16), (1., 0.56)),
                ((0.58, 0.37), (0.42, 1.10), (0., 0.94)),
                c.chart_memory,
                a,
                90.,
                0.22,
            );
            art.curves((0., 0.19), &[((0.35, 0.10), (0.42, 0.64), (1., 0.16))], light, 0.25);
            art.curves((0., 0.80), &[((0.30, 0.99), (0.64, 0.22), (1., 0.62))], light, 0.32);
        }
        SurfaceTreatment::Ember => {
            art.ribbon(
                (0., 0.72),
                ((0.16, 0.83), (0.36, 0.36), (1., 0.97)),
                ((0.41, 0.58), (0.22, 0.98), (0., 0.98)),
                c.mark_end,
                a,
                165.,
                0.28,
            );
            art.ribbon(
                (0.55, 0.),
                ((0.70, 0.18), (0.76, 0.48), (1., 0.43)),
                ((0.91, 0.04), (0.76, 0.02), (0.80, 0.)),
                a,
                light,
                175.,
                0.14,
            );
            art.curves((0., 0.76), &[((0.16, 0.85), (0.36, 0.40), (1., 0.98))], light, 0.4);
            art.curves((0., 0.84), &[((0.16, 0.93), (0.39, 0.52), (0.87, 1.))], a, 0.26);
        }
        SurfaceTreatment::Forest => {
            art.ribbon(
                (0.02, 1.),
                ((0.11, 0.88), (0.26, 0.46), (0.54, 0.39)),
                ((0.50, 0.72), (0.24, 0.96), (0.02, 1.)),
                a,
                c.warning,
                125.,
                0.19,
            );
            art.ribbon(
                (0.12, 0.82),
                ((0.04, 0.58), (0.12, 0.32), (0.29, 0.24)),
                ((0.32, 0.59), (0.19, 0.83), (0.12, 0.82)),
                a,
                light,
                150.,
                0.15,
            );
            art.curves((0.02, 1.), &[((0.15, 0.78), (0.33, 0.61), (0.54, 0.39))], c.warning, 0.34);
            art.curves((0.12, 0.82), &[((0.16, 0.59), (0.20, 0.45), (0.29, 0.24))], light, 0.29);
            art.line(&[(0.22, 0.74), (0.34, 0.69), (0.44, 0.66)], c.warning, 0.24);
            art.line(&[(0.37, 0.55), (0.38, 0.47)], c.warning, 0.24);
            art.ribbon(
                (0.76, 0.),
                ((0.82, 0.17), (0.94, 0.30), (1., 0.33)),
                ((0.97, 0.11), (0.91, 0.03), (0.89, 0.)),
                light,
                a,
                140.,
                0.15,
            );
        }
        SurfaceTreatment::Sand => {
            // Layered architectural arches, like a warm plaster relief.
            art.ribbon(
                (0.03, 1.),
                ((0.02, 0.23), (0.47, 0.23), (0.48, 1.)),
                ((0.40, 1.), (0.08, 1.), (0.03, 1.)),
                h,
                a,
                180.,
                0.15,
            );
            art.curves((0.03, 1.), &[((0.02, 0.23), (0.47, 0.23), (0.48, 1.))], a, 0.35);
            art.curves((0.075, 1.), &[((0.065, 0.39), (0.42, 0.39), (0.43, 1.))], a, 0.26);
            art.curves((0.12, 1.), &[((0.12, 0.55), (0.37, 0.55), (0.38, 1.))], a, 0.20);
            art.ribbon(
                (0.63, 0.),
                ((0.68, 0.42), (0.94, 0.46), (1., 0.17)),
                ((1., 0.05), (0.94, 0.0), (0.63, 0.)),
                a,
                h,
                155.,
                0.16,
            );
        }
        SurfaceTreatment::Rose => {
            // Overlapping porcelain petals with translucent berry-coloured edges.
            art.ribbon(
                (0.08, 1.),
                ((-0.03, 0.46), (0.31, 0.35), (0.42, 0.83)),
                ((0.26, 0.98), (0.16, 0.98), (0.08, 1.)),
                light,
                h,
                145.,
                0.25,
            );
            art.ribbon(
                (0.10, 1.),
                ((0.23, 0.49), (0.53, 0.63), (0.58, 0.96)),
                ((0.43, 1.), (0.28, 1.), (0.10, 1.)),
                a,
                h,
                165.,
                0.18,
            );
            art.ribbon(
                (0.69, 0.),
                ((0.65, 0.31), (0.82, 0.50), (1., 0.39)),
                ((0.94, 0.10), (0.85, 0.00), (0.69, 0.)),
                light,
                c.mark_end,
                120.,
                0.12,
            );
            art.curves((0.10, 1.), &[((0.23, 0.49), (0.53, 0.63), (0.58, 0.96))], c.mark_end, 0.29);
            art.curves((0.08, 1.), &[((-0.03, 0.46), (0.31, 0.35), (0.42, 0.83))], a, 0.24);
        }
    }
}

struct Artwork<'a> {
    window: &'a mut Window,
    bounds: Bounds<Pixels>,
    alpha: f32,
    weight: f32,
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

    fn gradient(&self, from: Rgba, to: Rgba, angle: f32, opacity: f32) -> Background {
        let from = hsla(from).opacity(opacity * self.alpha);
        let to = hsla(to).opacity(opacity * self.alpha * 0.35);
        linear_gradient(angle, linear_color_stop(from, 0.), linear_color_stop(to, 1.))
    }

    fn polygon(&mut self, points: &[Coordinate], from: Rgba, to: Rgba, angle: f32, opacity: f32) {
        let mut path = PathBuilder::fill();
        path.add_polygon(&points.iter().map(|&p| self.point(p)).collect::<Vec<_>>(), true);
        self.paint(path, self.gradient(from, to, angle, opacity));
    }

    fn line(&mut self, points: &[Coordinate], color: Rgba, opacity: f32) {
        let mut path = PathBuilder::stroke(px(self.weight));
        path.add_polygon(&points.iter().map(|&p| self.point(p)).collect::<Vec<_>>(), false);
        self.paint(path, hsla(color).opacity(opacity * self.alpha));
    }

    fn curve(&self, path: &mut PathBuilder, (a, b, end): Curve) {
        path.cubic_bezier_to(self.point(end), self.point(a), self.point(b));
    }

    fn curves(&mut self, start: Coordinate, curves: &[Curve], color: Rgba, opacity: f32) {
        let mut path = PathBuilder::stroke(px(self.weight));
        path.move_to(self.point(start));
        for &curve in curves {
            self.curve(&mut path, curve);
        }
        self.paint(path, hsla(color).opacity(opacity * self.alpha));
    }

    #[allow(clippy::too_many_arguments)]
    fn ribbon(
        &mut self,
        start: Coordinate,
        forward: Curve,
        back: Curve,
        from: Rgba,
        to: Rgba,
        angle: f32,
        opacity: f32,
    ) {
        let mut path = PathBuilder::fill();
        path.move_to(self.point(start));
        self.curve(&mut path, forward);
        self.curve(&mut path, back);
        path.close();
        self.paint(path, self.gradient(from, to, angle, opacity));
    }

    fn star(&mut self, x: f32, y: f32, radius: f32, color: Rgba, opacity: f32) {
        let p = self.point((x, y));
        let r = px(radius);
        let mut path = PathBuilder::fill();
        path.add_polygon(
            &[p - point(r, px(0.)), p - point(px(0.), r), p + point(r, px(0.)), p + point(px(0.), r)],
            true,
        );
        self.paint(path, hsla(color).opacity(opacity * self.alpha));
    }
}

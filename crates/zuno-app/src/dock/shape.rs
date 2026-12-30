//! The dock outline (one shape: concave shoulders where it meets the screen edge, body, rounded
//! outer corners), morphing between the micro notch and the expanded dock, and the vertical
//! gradients the D2 slab paints over it. Lengths are logical px of the dock window. Pure.

use zuno_core::tokens::Rgba;

/// Segments per quarter arc: smooth at 24 px radii on a 2x display.
const ARC_SEGMENTS: usize = 12;
/// How far a docked shape's material goes on above the screen.
const ABOVE: f32 = 24.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outline {
    /// Left end of the top edge (the outer end of the left shoulder).
    pub left: f32,
    pub width: f32,
    pub height: f32,
    pub shoulder: f32,
    pub corner: f32,
    /// Vertical gap from the screen edge (E5 floating island).
    pub top: f32,
    /// Top outer corner radius when detached from the edge (E5 floating island).
    pub top_corner: f32,
}

pub struct Contour {
    pub fill: Vec<(f32, f32)>,
    pub rim: Vec<(f32, f32)>,
}

impl Outline {
    #[cfg(test)]
    pub fn new(left: f32, spec: &zuno_core::geometry::NotchSpec) -> Self {
        Self {
            left,
            width: spec.width as f32,
            height: spec.height as f32,
            shoulder: spec.shoulder as f32,
            corner: spec.corner as f32,
            top: spec.top_gap as f32,
            top_corner: spec.top_corner as f32,
        }
    }

    /// `a` → `b` by `t` (overshoot curves pass `t` beyond 1).
    pub fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        let l = |x: f32, y: f32| x + (y - x) * t;
        Self {
            left: l(a.left, b.left),
            width: l(a.width, b.width).max(0.0),
            height: l(a.height, b.height).max(0.0),
            shoulder: l(a.shoulder, b.shoulder).max(0.0),
            corner: l(a.corner, b.corner).max(0.0),
            top: l(a.top, b.top).max(0.0),
            top_corner: l(a.top_corner, b.top_corner).max(0.0),
        }
    }

    pub fn right(&self) -> f32 {
        self.left + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.top + self.height
    }

    pub fn rim_closed(&self) -> bool {
        self.top_corner > 0.0
    }

    /// Left and right edges of the body (between the shoulders).
    pub fn body(&self) -> (f32, f32) {
        (self.left + self.shoulder, self.right() - self.shoulder)
    }

    /// A rectangle wholly inside the live outline, with room for thin ornamental strokes.
    pub fn decoration_bounds(&self) -> Option<[f32; 4]> {
        let (left, right) = self.body();
        let inset = self.corner.max(self.top_corner) + 2.0;
        let width = right - left - 2.0 * inset;
        let height = self.height - 4.0;
        (width > 12.0 && height > 4.0).then_some([left + inset, self.top + 2.0, width, height])
    }

    /// Keeps the outline inside `[0.0, screen_w]` centred on the same axis so reveal spring
    /// overshoot never clips shoulders outside the monitor.
    pub fn clamp_to_screen(self, screen_w: f32) -> Self {
        if screen_w <= 0.0 {
            return self;
        }
        let width = self.width.min(screen_w);
        let center = self.left + self.width / 2.0;
        let left = (center - width / 2.0).clamp(0.0, (screen_w - width).max(0.0));
        Self { left, width, ..self }
    }

    /// Closed outline, clockwise from the top-left end of the left shoulder.
    pub fn points(&self) -> Vec<(f32, f32)> {
        let (s, h) = (self.shoulder, self.height);
        let (x0, x1) = (self.left, self.right());
        let (y0, y1) = (self.top, self.bottom());
        let half_w = ((x1 - x0 - 2.0 * s) * 0.5).max(0.0);
        let mut pts = Vec::with_capacity(4 * (ARC_SEGMENTS + 1));
        if self.top_corner > 0.0 {
            let tc = self.top_corner.min(h * 0.5).min(half_w);
            let c = self.corner.min((h - tc).max(0.0)).min(half_w);
            arc(&mut pts, (x1 - s - tc, y0 + tc), tc, 270.0, 360.0);
            arc(&mut pts, (x1 - s - c, y1 - c), c, 0.0, 90.0);
            arc(&mut pts, (x0 + s + c, y1 - c), c, 90.0, 180.0);
            arc(&mut pts, (x0 + s + tc, y0 + tc), tc, 180.0, 270.0);
        } else if s <= 0.0 {
            let c = self.corner.min(h).min(half_w);
            pts.push((x1, y0));
            arc(&mut pts, (x1 - c, y1 - c), c, 0.0, 90.0);
            arc(&mut pts, (x0 + c, y1 - c), c, 90.0, 180.0);
            pts.push((x0, y0));
        } else {
            let c = self.corner;
            // Right shoulder: concave, centred on the screen edge beside the body.
            arc(&mut pts, (x1, y0 + s), s, 270.0, 180.0);
            arc(&mut pts, (x1 - s - c, y1 - c), c, 0.0, 90.0);
            arc(&mut pts, (x0 + s + c, y1 - c), c, 90.0, 180.0);
            arc(&mut pts, (x0, y0 + s), s, 0.0, -90.0);
        }
        pts
    }

    /// Both paths traverse the flat lower edge halfway through, in opposite directions.
    /// Inserting the tab here leaves no seam for the glass, fill, sheen or stroke to cross.
    pub fn contour(&self, tab: Option<Outline>) -> Contour {
        let mut fill = self.points();
        let mut rim = self.rim();
        if let Some(tab) = tab {
            let mid = fill.len() / 2;
            fill.splice(mid..mid, tab.points());
            let mid = rim.len() / 2;
            rim.splice(mid..mid, tab.rim());
        }
        Contour { fill, rim }
    }

    /// A docked shape goes on above the screen, so its material never lights the top edge.
    pub fn material(&self, fill: &[(f32, f32)], shift: f32) -> Vec<(f32, f32)> {
        let mut path = Vec::with_capacity(fill.len() + 2);
        path.extend(fill.iter().map(|&(x, y)| (x - shift, y)));
        if !self.rim_closed() {
            path.extend([(self.left - shift, self.top - ABOVE), (self.right() - shift, self.top - ABOVE)]);
        }
        path
    }

    /// The 1 px rim light along the outline (closed for detached shapes, open along the screen edge
    /// for docked ones), 0.5 px inside the shape, to be stroked 1 px wide.
    pub fn rim(&self) -> Vec<(f32, f32)> {
        let (s, h) = (self.shoulder, self.height);
        let (x0, x1) = (self.left, self.right());
        let (y0, y1) = (self.top, self.bottom());
        let half_w = ((x1 - x0 - 2.0 * s) * 0.5).max(0.0);
        let mut pts = Vec::with_capacity(4 * (ARC_SEGMENTS + 1));
        if self.top_corner > 0.0 {
            let tc = self.top_corner.min(h * 0.5).min(half_w);
            let c = self.corner.min((h - tc).max(0.0)).min(half_w);
            arc(&mut pts, (x0 + s + tc, y0 + tc), (tc - 0.5).max(0.0), 270.0, 180.0);
            arc(&mut pts, (x0 + s + c, y1 - c), (c - 0.5).max(0.0), 180.0, 90.0);
            arc(&mut pts, (x1 - s - c, y1 - c), (c - 0.5).max(0.0), 90.0, 0.0);
            arc(&mut pts, (x1 - s - tc, y0 + tc), (tc - 0.5).max(0.0), 0.0, -90.0);
        } else if s <= 0.0 {
            let c = self.corner.min(h).min(half_w);
            pts.push((x0 + 0.5, y0));
            arc(&mut pts, (x0 + c, y1 - c), (c - 0.5).max(0.0), 180.0, 90.0);
            arc(&mut pts, (x1 - c, y1 - c), (c - 0.5).max(0.0), 90.0, 0.0);
            pts.push((x1 - 0.5, y0));
        } else {
            let c = self.corner;
            arc(&mut pts, (x0, y0 + s), s + 0.5, -90.0, 0.0);
            arc(&mut pts, (x0 + s + c, y1 - c), (c - 0.5).max(0.0), 180.0, 90.0);
            arc(&mut pts, (x1 - s - c, y1 - c), (c - 0.5).max(0.0), 90.0, 0.0);
            arc(&mut pts, (x1, y0 + s), s + 0.5, 180.0, 270.0);
        }
        pts
    }
}

/// Points of a circular arc from `from` to `to` degrees (0° = +x, 90° = +y, screen coordinates).
fn arc(pts: &mut Vec<(f32, f32)>, (cx, cy): (f32, f32), r: f32, from: f32, to: f32) {
    for i in 0..=ARC_SEGMENTS {
        let a = (from + (to - from) * i as f32 / ARC_SEGMENTS as f32).to_radians();
        pts.push((cx + r * a.cos(), cy + r * a.sin()));
    }
}

/// A two-stop vertical gradient: colour at `from` and at `to`, as fractions of the painted
/// height (GPUI paints gradients over the path's bounds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stops {
    pub from: (Rgba, f32),
    pub to: (Rgba, f32),
}

/// The slab: `solid` at the screen edge to `top` at the full dock height `full`, painted over a
/// shape `height` tall. The colours never shift while the shape grows (like the CSS background
/// sized to the full dock).
pub fn slab(solid: Rgba, top: Rgba, height: f32, full: f32) -> Stops {
    if height <= full {
        Stops { from: (solid, 0.0), to: (solid.mix(1.0 - height / full.max(1.0), top), 1.0) }
    } else {
        Stops { from: (solid, 0.0), to: (top, full / height) }
    }
}

/// The sheen: clear until 40 % of the full height, then `sheen` at the full height. `None` while
/// the shape is still above the 40 % line.
pub fn sheen(sheen: Rgba, height: f32, full: f32) -> Option<Stops> {
    let start = 0.4 * full;
    if height <= start + 0.01 {
        return None;
    }
    let clear = Rgba { a: 0, ..sheen };
    let reached = ((height - start) / (full - start)).min(1.0);
    let end = Rgba { a: (f32::from(sheen.a) * reached).round() as u8, ..sheen };
    Some(Stops { from: (clear, start / height), to: (end, (full / height).min(1.0)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use zuno_core::geometry::MICRO;

    fn dock() -> Outline {
        Outline { left: 100.0, width: 400.0, height: 48.0, shoulder: 10.0, corner: 10.0, top: 0.0, top_corner: 0.0 }
    }

    fn island() -> Outline {
        Outline { left: 100.0, width: 400.0, height: 48.0, shoulder: 0.0, corner: 16.0, top: 6.0, top_corner: 16.0 }
    }

    fn flush() -> Outline {
        Outline { left: 100.0, width: 400.0, height: 48.0, shoulder: 0.0, corner: 16.0, top: 0.0, top_corner: 0.0 }
    }

    #[test]
    fn outline_spans_the_top_edge_and_the_body() {
        let o = dock();
        let pts = o.points();
        let (min_x, max_x) = pts.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
        let max_y = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        assert!((min_x - 100.0).abs() < 1e-3 && (max_x - 500.0).abs() < 1e-3);
        assert!((max_y - 48.0).abs() < 1e-3);
        // Starts and ends on the screen edge at both ends of the top edge.
        assert!((pts[0].0 - 500.0).abs() < 1e-3 && pts[0].1.abs() < 1e-3);
        let last = pts.last().unwrap();
        assert!((last.0 - 100.0).abs() < 1e-3 && last.1.abs() < 1e-3);
        assert_eq!(o.body(), (110.0, 490.0));
        assert!(!o.rim_closed());
    }

    #[test]
    fn a_label_extends_the_same_fill_and_rim_without_a_horizontal_seam() {
        for body in [dock(), island(), flush()] {
            let tab = Outline {
                left: 250.0,
                top: body.bottom(),
                width: 80.0,
                height: 30.0,
                shoulder: 10.0,
                corner: 13.0,
                top_corner: 0.0,
            };
            let Contour { fill, rim } = body.contour(Some(tab));
            for (path, inset) in [(&fill, 0.0), (&rim, 0.5)] {
                let joint = body.bottom() - inset;
                let bottom = tab.bottom() - inset;
                assert!(path.iter().any(|p| (p.1 - bottom).abs() < 0.001));
                assert!(!path.windows(2).any(|pair| pair.iter().all(|p| (p.1 - joint).abs() < 0.001)
                    && pair[0].0.min(pair[1].0) < 290.0
                    && pair[0].0.max(pair[1].0) > 290.0));
            }
            let material = body.material(&fill, 0.0);
            assert!(material.starts_with(&fill));
            assert_eq!(material.iter().any(|p| p.1 < 0.0), !body.rim_closed());
            assert_eq!(body.contour(None).fill, body.points());
            assert_eq!(body.contour(None).rim, body.rim());
        }
    }

    #[test]
    fn rim_runs_half_a_pixel_inside() {
        let o = dock();
        let rim = o.rim();
        // Bottom edge at 47.5, sides 0.5 px inside the body.
        assert!(rim.iter().any(|p| (p.1 - 47.5).abs() < 1e-3));
        // Where the left shoulder ends and the side begins (y = shoulder).
        let left_side = rim.iter().find(|p| (p.1 - 10.0).abs() < 1e-3).map_or(0.0, |p| p.0);
        assert!((left_side - 110.5).abs() < 0.01, "{left_side}");
    }

    #[test]
    fn floating_island_and_flush_tab_geometry_and_rim() {
        let e5 = island();
        assert!(e5.rim_closed());
        assert_eq!(e5.bottom(), 54.0);
        assert_eq!(e5.body(), (100.0, 500.0));
        let pts = e5.points();
        let min_y = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        let max_y = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        assert!((min_y - 6.0).abs() < 1e-3 && (max_y - 54.0).abs() < 1e-3);
        let rim = e5.rim();
        let rim_min_y = rim.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        let rim_max_y = rim.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        assert!((rim_min_y - 6.5).abs() < 1e-3 && (rim_max_y - 53.5).abs() < 1e-3);

        let e6 = flush();
        assert!(!e6.rim_closed());
        assert_eq!(e6.body(), (100.0, 500.0));
        let f_pts = e6.points();
        assert_eq!(f_pts.first().copied(), Some((500.0, 0.0)));
        assert_eq!(f_pts.last().copied(), Some((100.0, 0.0)));
        let f_rim = e6.rim();
        assert_eq!(f_rim.first().copied(), Some((100.5, 0.0)));
        assert_eq!(f_rim.last().copied(), Some((499.5, 0.0)));
    }

    #[test]
    fn morph_interpolates_from_the_notch() {
        let notch = Outline::new(272.0, &MICRO);
        let o = Outline::lerp(&notch, &dock(), 0.5);
        assert_eq!(o.height, 28.0);
        assert_eq!(o.shoulder, 7.0);
        assert_eq!(Outline::lerp(&notch, &dock(), 1.0), dock());

        let detached = Outline::lerp(&dock(), &island(), 0.5);
        assert_eq!(detached.top, 3.0);
        assert_eq!(detached.top_corner, 8.0);
        assert_eq!(detached.shoulder, 5.0);
        assert_eq!(detached.corner, 13.0);
    }

    #[test]
    fn decoration_bounds_stay_inside_the_morphing_outline() {
        let notch = Outline::new(272.0, &MICRO);
        for expanded in [dock(), island(), flush()] {
            for step in 0..=10 {
                let outline = Outline::lerp(&notch, &expanded, step as f32 / 10.0);
                if let Some([left, top, width, height]) = outline.decoration_bounds() {
                    let (body_left, body_right) = outline.body();
                    let corner = outline.corner.max(outline.top_corner);
                    assert!(left > body_left + corner && left + width < body_right - corner);
                    assert!(top > outline.top && top + height < outline.bottom());
                }
            }
        }
    }

    #[test]
    fn slab_keeps_the_full_height_colours() {
        let (solid, top) = (Rgba::new(0, 0, 0, 255), Rgba::new(200, 200, 200, 255));
        let full = slab(solid, top, 48.0, 48.0);
        assert_eq!(full.to, (top, 1.0));
        let half = slab(solid, top, 24.0, 48.0);
        assert_eq!(half.to.0, Rgba::new(100, 100, 100, 255));
        let over = slab(solid, top, 60.0, 48.0);
        assert_eq!(over.to, (top, 0.8));
    }

    #[test]
    fn sheen_starts_at_forty_percent() {
        let s = Rgba::new(255, 255, 255, 100);
        assert!(sheen(s, 10.0, 48.0).is_none());
        let full = sheen(s, 48.0, 48.0).unwrap();
        assert_eq!(full.from, (Rgba::new(255, 255, 255, 0), 0.4));
        assert_eq!(full.to, (s, 1.0));
    }

    #[test]
    fn clamp_to_screen_keeps_overshoot_within_monitor_bounds() {
        let overshot = Outline { left: -18.0, width: 1956.0, ..dock() };
        let clamped = overshot.clamp_to_screen(1920.0);
        assert_eq!(clamped.left, 0.0);
        assert_eq!(clamped.width, 1920.0);
        assert_eq!(clamped.right(), 1920.0);

        let fitting = Outline { left: 260.0, width: 1400.0, ..dock() };
        assert_eq!(fitting.clamp_to_screen(1920.0), fitting);
    }
}

//! Notch shape math: the single source for the dock SVG, its window region and the native notch.
//!
//! A notch is symmetric: concave shoulders of radius `shoulder` where it meets the screen edge,
//! straight sides, and convex outer corners of radius `corner`. All values are logical pixels and
//! rows start at the screen edge (y = 0). Only the top edge exists in v0.1.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct NotchSpec {
    pub width: f64,
    pub height: f64,
    pub shoulder: f64,
    pub corner: f64,
}

/// v6 dock body (B = 420 between the shoulders).
pub const DOCK: NotchSpec = NotchSpec { width: 468.0, height: 64.0, shoulder: 24.0, corner: 12.0 };

/// Collapsed micro notch.
pub const MICRO: NotchSpec = NotchSpec { width: 56.0, height: 8.0, shoulder: 4.0, corner: 3.0 };

/// Transparent margin around the dock body that hosts the soft shadow (left, right, bottom).
pub const DOCK_PAD: f64 = 8.0;

/// How far the click region extends past the body (covers the visible part of the shadow).
pub const REGION_MARGIN: f64 = 4.0;

/// Physical-pixel rectangle; `right`/`bottom` are exclusive, as in Win32 `RECT`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

impl NotchSpec {
    /// Left edge of the filled span on row `y`. The right edge is `width - left_at(y)`.
    pub fn left_at(&self, y: f64) -> f64 {
        let (s, c, h) = (self.shoulder, self.corner, self.height);
        let y = y.clamp(0.0, h);
        if y < s {
            // Concave shoulder: outside of the circle centred at (0, s).
            (s * s - (y - s) * (y - s)).max(0.0).sqrt()
        } else if y > h - c {
            // Convex outer corner centred at (s + c, h - c).
            let dy = y - (h - c);
            (s + c) - (c * c - dy * dy).max(0.0).sqrt()
        } else {
            s
        }
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        if !(0.0..=self.height).contains(&y) {
            return false;
        }
        let l = self.left_at(y);
        x >= l && x <= self.width - l
    }

    /// Anti-aliased coverage (0..=1) of the physical pixel (px, py) at `scale`,
    /// with the shape origin at logical (ox, oy). 4×4 supersampling.
    pub fn coverage(&self, scale: f64, px: i32, py: i32, ox: f64, oy: f64) -> f32 {
        const N: i32 = 4;
        let mut hits = 0;
        for sy in 0..N {
            for sx in 0..N {
                let x = (px as f64 + (sx as f64 + 0.5) / N as f64) / scale - ox;
                let y = (py as f64 + (sy as f64 + 0.5) / N as f64) / scale - oy;
                if self.contains(x, y) {
                    hits += 1;
                }
            }
        }
        hits as f32 / (N * N) as f32
    }

    /// Horizontal spans `(row, x0, x1)` in physical pixels (x1 exclusive) of the shape dilated by
    /// `margin` logical px, relative to the shape origin. Every span covers partially covered
    /// pixels so anti-aliased edges are never clipped.
    pub fn region_spans(&self, scale: f64, margin: f64) -> Vec<(i32, i32, i32)> {
        let body_rows = (self.height * scale).ceil() as i32;
        let m = margin * scale;
        let mi = m.ceil() as i32;
        let lefts: Vec<f64> = (0..body_rows)
            .map(|r| {
                // Leftmost point of the row band [r, r+1): min of the edge at the band's two ends.
                let y0 = r as f64 / scale;
                let y1 = ((r + 1) as f64 / scale).min(self.height);
                self.left_at(y0).min(self.left_at(y1)) * scale
            })
            .collect();
        let width = self.width * scale;
        (0..body_rows + mi)
            .filter_map(|r| {
                let mut best = f64::INFINITY;
                for dr in -mi..=mi {
                    let src = r + dr;
                    if src < 0 || src >= body_rows {
                        continue;
                    }
                    let reach = (m * m - (dr as f64) * (dr as f64)).max(0.0).sqrt();
                    best = best.min(lefts[src as usize] - reach);
                }
                best.is_finite().then(|| {
                    let x0 = best.floor() as i32;
                    let x1 = (width - best).ceil() as i32;
                    (r, x0, x1)
                })
            })
            .collect()
    }

    /// SVG path of the shape in logical px, origin at the top-left of the shape.
    pub fn svg_path(&self) -> String {
        let (w, h, s, c) = (self.width, self.height, self.shoulder, self.corner);
        format!(
            "M0 0 A{s} {s} 0 0 1 {s} {s} L{s} {} A{c} {c} 0 0 0 {} {h} L{} {h} A{c} {c} 0 0 0 {} {} \
             L{} {s} A{s} {s} 0 0 1 {w} 0 Z",
            h - c,
            s + c,
            w - s - c,
            w - s,
            h - c,
            w - s,
        )
    }
}

/// Physical size of a logical length, rounded like Windows rounds window sizes.
pub fn phys(v: f64, scale: f64) -> i32 {
    (v * scale).round() as i32
}

/// Dock window rectangle (body plus shadow pad) centred on the top edge of `monitor`.
pub fn dock_window_rect(monitor: Rect, scale: f64) -> Rect {
    let w = phys(DOCK.width + 2.0 * DOCK_PAD, scale);
    let h = phys(DOCK.height + DOCK_PAD, scale);
    let left = monitor.left + (monitor.width() - w) / 2;
    Rect { left, top: monitor.top, right: left + w, bottom: monitor.top + h }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALES: [f64; 3] = [1.0, 1.25, 1.5];

    #[test]
    fn edges_match_svg_path_points() {
        assert!((DOCK.left_at(0.0) - 0.0).abs() < 1e-9);
        assert!((DOCK.left_at(24.0) - 24.0).abs() < 1e-9);
        assert!((DOCK.left_at(52.0) - 24.0).abs() < 1e-9);
        assert!((DOCK.left_at(64.0) - 36.0).abs() < 1e-9);
        assert!((MICRO.left_at(4.0) - 4.0).abs() < 1e-9);
        assert!((MICRO.left_at(8.0) - 7.0).abs() < 1e-9);
        // Shoulder is concave: the 45° point lies outside a straight chamfer.
        assert!(DOCK.left_at(12.0) > 12.0);
        assert!(!DOCK.contains(5.0, 12.0));
        assert!(DOCK.contains(234.0, 32.0));
    }

    #[test]
    fn svg_path_matches_v6_design() {
        assert_eq!(
            DOCK.svg_path(),
            "M0 0 A24 24 0 0 1 24 24 L24 52 A12 12 0 0 0 36 64 L432 64 A12 12 0 0 0 444 52 \
             L444 24 A24 24 0 0 1 468 0 Z"
        );
        assert_eq!(
            MICRO.svg_path(),
            "M0 0 A4 4 0 0 1 4 4 L4 5 A3 3 0 0 0 7 8 L49 8 A3 3 0 0 0 52 5 L52 4 A4 4 0 0 1 56 0 Z"
        );
    }

    #[test]
    fn window_sizes_are_integral_at_common_scales() {
        for s in SCALES {
            for v in [DOCK.width + 2.0 * DOCK_PAD, DOCK.height + DOCK_PAD, MICRO.width, MICRO.height] {
                assert!(((v * s) - (v * s).round()).abs() < 1e-9, "{v} at {s}");
            }
        }
    }

    #[test]
    fn region_is_symmetric_and_bounded() {
        for s in SCALES {
            let w = phys(DOCK.width, s);
            let spans = DOCK.region_spans(s, REGION_MARGIN);
            assert_eq!(spans.len() as i32, phys(DOCK.height + REGION_MARGIN, s));
            for &(_, x0, x1) in &spans {
                assert_eq!(x0 + x1, w, "span not symmetric at {s}");
                assert!(x0 >= -phys(REGION_MARGIN, s) - 1);
            }
            // Bottom of the body is narrower than the edge row (rounded corner).
            let edge = spans[0];
            let bottom = spans[phys(DOCK.height, s) as usize - 1];
            assert!(bottom.1 > edge.1);
            // Without margin, the top row starts at the screen-edge end of the shoulder.
            assert_eq!(DOCK.region_spans(s, 0.0)[0].1, 0);
        }
    }

    #[test]
    fn coverage_is_full_inside_and_empty_in_shoulder_gap() {
        for s in SCALES {
            assert_eq!(DOCK.coverage(s, phys(234.0, s), phys(32.0, s), 0.0, 0.0), 1.0);
            assert_eq!(DOCK.coverage(s, phys(3.0, s), phys(20.0, s), 0.0, 0.0), 0.0);
        }
    }

    #[test]
    fn dock_window_is_centred_on_the_top_edge() {
        let monitor = Rect { left: -1920, top: 0, right: 0, bottom: 1080 };
        for s in SCALES {
            let r = dock_window_rect(monitor, s);
            assert_eq!(r.top, monitor.top);
            assert_eq!(r.width(), phys(484.0, s));
            assert_eq!(r.height(), phys(72.0, s));
            assert!((r.left - monitor.left) - (monitor.right - r.right) <= 1);
        }
    }
}

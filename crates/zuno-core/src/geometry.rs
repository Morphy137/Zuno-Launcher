//! Notch shape math: the single source for the dock window region, its native shadow and the
//! native micro notch (the page draws the same shape as an SVG path, see [`NotchSpec::svg_path`]).
//!
//! A notch is symmetric: concave shoulders of radius `shoulder` where it meets the screen edge,
//! straight sides, and convex outer corners of radius `corner`. All values are logical pixels and
//! rows start at the screen edge (y = 0). Only the top edge exists in v0.1.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NotchSpec {
    pub width: f64,
    pub height: f64,
    pub shoulder: f64,
    pub corner: f64,
    #[serde(default)]
    pub top_gap: f64,
    #[serde(default)]
    pub top_corner: f64,
}

/// Default E1 dock shape: compact concave shoulders 10 px, outer bottom corners 10 px.
pub const SHOULDER: f64 = 10.0;
pub const CORNER: f64 = 10.0;
/// Expanded dock body height: the Windows 11 taskbar at 100 % (v9). The live height follows the
/// real taskbar, see [`dock_height`].
pub const DOCK_HEIGHT: f64 = 48.0;
/// Taskbar heights outside this range (logical px) are not a plausible Windows 11 taskbar.
const DOCK_HEIGHT_RANGE: (f64, f64) = (40.0, 72.0);

/// Hairline hidden state (H2): a 44 × 3 line, 3 px below the edge.
pub const HAIRLINE_WIDTH: f64 = 44.0;
pub const HAIRLINE_HEIGHT: f64 = 3.0;
pub const HAIRLINE_TOP: f64 = 3.0;

/// Collapsed micro notch (H1).
pub const MICRO: NotchSpec =
    NotchSpec { width: 56.0, height: 8.0, shoulder: 4.0, corner: 3.0, top_gap: 0.0, top_corner: 0.0 };

/// Height of the dock window: the body plus room for custom tooltips, shadows and hover motion.
pub const DOCK_WINDOW_HEIGHT: f64 = 124.0;
/// Dock window height while the rich hover card (v12 T5) is on: the card hangs about 200 px under
/// the body (up to 72 px tall) with its shadow.
pub const DOCK_WINDOW_HEIGHT_RICH: f64 = 340.0;

/// Invisible but hit-testable band along the screen edge of the micro notch window.
pub const EDGE_BAND: f64 = 2.0;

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
    /// The dock shape for a body that is `width` px wide between the screen-edge ends.
    pub fn dock(width: f64) -> Self {
        Self::dock_with(width, DOCK_HEIGHT)
    }

    pub fn dock_with(width: f64, height: f64) -> Self {
        Self { width, height, shoulder: SHOULDER, corner: CORNER, top_gap: 0.0, top_corner: 0.0 }
    }

    /// Rejects shapes the page could report by mistake (NaN, negative, absurdly large).
    pub fn is_sane(&self) -> bool {
        let ok = |v: f64, max: f64| v.is_finite() && (0.0..=max).contains(&v);
        let top_r = if self.top_corner > 0.0 { self.top_corner } else { self.shoulder };
        ok(self.width, 8192.0)
            && ok(self.top_gap, DOCK_WINDOW_HEIGHT)
            && ok(self.height, DOCK_WINDOW_HEIGHT - self.top_gap)
            && ok(self.shoulder, self.height)
            && ok(self.top_corner, self.height)
            && ok(self.corner, self.height - top_r)
            && self.width >= 2.0 * (self.shoulder + self.corner.max(self.top_corner))
    }

    /// Left edge of the filled span on row `y` (`0.0..=self.height`). The right edge is `width - left_at(y)`.
    pub fn left_at(&self, y: f64) -> f64 {
        let (s, c, h, tc) = (self.shoulder, self.corner, self.height, self.top_corner);
        let y = y.clamp(0.0, h);
        if tc > 0.0 {
            if y < tc {
                (s + tc) - (tc * tc - (tc - y).powi(2)).max(0.0).sqrt()
            } else if c > 0.0 && y > h - c {
                (s + c) - (c * c - (y - (h - c)).powi(2)).max(0.0).sqrt()
            } else {
                s
            }
        } else if s > 0.0 && y < s {
            // Concave shoulder: outside of the circle centred at (0, s).
            (s * s - (y - s) * (y - s)).max(0.0).sqrt()
        } else if c > 0.0 && y > h - c {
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
        let top_px = phys(self.top_gap, scale);
        let lefts: Vec<f64> = (0..body_rows)
            .map(|r| {
                // Leftmost point of the row band [r, r+1): min of the edge at the band's two ends.
                let y0 = r as f64 / scale;
                let y1 = ((r + 1) as f64 / scale).min(self.height);
                self.left_at(y0).min(self.left_at(y1)) * scale
            })
            .collect();
        let width = self.width * scale;
        if margin <= 0.0 {
            return lefts
                .into_iter()
                .enumerate()
                .map(|(r, l)| {
                    let x0 = l.floor() as i32;
                    let x1 = (width - l).ceil() as i32;
                    (top_px + r as i32, x0, x1)
                })
                .collect();
        }
        let m = margin * scale;
        let mi = m.ceil() as i32;
        let start = if self.top_gap > 0.0 { (-mi).max(-top_px) } else { 0 };
        (start..body_rows + mi)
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
                    (top_px + r, x0, x1)
                })
            })
            .collect()
    }

    /// SVG path of the shape in logical px, origin at the top-left of the shape.
    pub fn svg_path(&self) -> String {
        let (w, h, s, c, tc) = (self.width, self.height, self.shoulder, self.corner, self.top_corner);
        if tc > 0.0 {
            format!(
                "M{} 0 L{} 0 A{tc} {tc} 0 0 1 {} {tc} L{} {} A{c} {c} 0 0 1 {} {h} \
                 L{} {h} A{c} {c} 0 0 1 {s} {} L{s} {tc} A{tc} {tc} 0 0 1 {} 0 Z",
                s + tc,
                w - s - tc,
                w - s,
                w - s,
                h - c,
                w - s - c,
                s + c,
                h - c,
                s + tc,
            )
        } else if s <= 0.0 {
            format!("M0 0 L{w} 0 L{w} {} A{c} {c} 0 0 1 {} {h} L{c} {h} A{c} {c} 0 0 1 0 {} Z", h - c, w - c, h - c,)
        } else {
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
}

/// Dock body height (logical px) matching a taskbar `thickness` physical px thick at `scale`,
/// whole device pixels; [`DOCK_HEIGHT`] when the taskbar is unknown or implausible.
pub fn dock_height(thickness: Option<i32>, scale: f64) -> f64 {
    let Some(px) = thickness else { return DOCK_HEIGHT };
    let logical = px as f64 / scale;
    if (DOCK_HEIGHT_RANGE.0..=DOCK_HEIGHT_RANGE.1).contains(&logical) { logical } else { DOCK_HEIGHT }
}

/// Physical size of a logical length, rounded like Windows rounds window sizes.
pub fn phys(v: f64, scale: f64) -> i32 {
    (v * scale).round() as i32
}

/// Left edge (logical px) of a shape `width` wide centred in a window `window_px` physical px
/// wide, snapped to a whole device pixel. The dock page applies the same rule, so the region
/// built from the reported shape lines up with what it paints at any scale.
pub fn centred_left(window_px: i32, width: f64, scale: f64) -> f64 {
    let window = window_px as f64 / scale;
    (((window - width) / 2.0) * scale).round() / scale
}

/// Soft drop shadow, CSS style: `0 offset_y blur color`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub offset_y: f64,
    pub blur: f64,
    /// Non-premultiplied RGBA.
    pub color: [u8; 4],
}

/// Premultiplied BGRA pixels, top-down, positioned relative to the shape origin (physical px).
#[derive(Clone, Debug, PartialEq)]
pub struct Bitmap {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

/// Parses `#RRGGBB` or `#RRGGBBAA` theme colors.
pub fn parse_hex_color(v: &str) -> Option<[u8; 4]> {
    let hex = v.strip_prefix('#')?;
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    match hex.len() {
        6 => Some([byte(0)?, byte(2)?, byte(4)?, 255]),
        8 => Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]),
        _ => None,
    }
}

/// Alpha mask (0..=1) of `spec` at `scale` in a `w`×`h` grid whose origin sits at physical
/// (`ox`, `oy`) relative to the shape origin.
fn coverage_mask(spec: &NotchSpec, scale: f64, ox: i32, oy: i32, w: i32, h: i32) -> Vec<f32> {
    let mut mask = vec![0.0f32; (w * h) as usize];
    let body_w = (spec.width * scale).ceil() as i32;
    let body_h = (spec.height * scale).ceil() as i32;
    let spans = spec.region_spans(scale, 0.0);
    let top_edge = (spec.shoulder.max(spec.top_corner) * scale) as i32 + 1;
    for py in 0..h {
        let sy = py + oy;
        if sy < 0 || sy >= body_h {
            continue;
        }
        // Fully inside pixels between the anti-aliased edges skip supersampling.
        let (_, x0, x1) = spans[sy as usize];
        for px in 0..w {
            let sx = px + ox;
            if sx < x0 || sx >= x1.min(body_w) {
                continue;
            }
            let edge = sx <= x0 + 1 || sx >= x1 - 2 || sy <= top_edge || sy >= body_h - 2;
            mask[(py * w + px) as usize] = if edge { spec.coverage(scale, sx, sy, 0.0, 0.0) } else { 1.0 };
        }
    }
    mask
}

/// Box sizes whose three successive passes approximate a Gaussian of `sigma`.
fn gauss_boxes(sigma: f64) -> [usize; 3] {
    let n = 3.0;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut lower = ideal.floor() as i64;
    if lower % 2 == 0 {
        lower -= 1;
    }
    let upper = lower + 2;
    let m = ((12.0 * sigma * sigma - n * (lower * lower) as f64 - 4.0 * n * lower as f64 - 3.0 * n)
        / (-4.0 * lower as f64 - 4.0))
        .round() as i64;
    let size = |i: i64| if i < m { lower } else { upper };
    [0, 1, 2].map(|i| ((size(i).max(1) - 1) / 2) as usize)
}

/// One horizontal box-blur pass of radius `r` over rows of `w` values.
fn box_blur_rows(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    if r == 0 {
        dst.copy_from_slice(src);
        return;
    }
    let norm = 1.0 / (2 * r + 1) as f32;
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let out = &mut dst[y * w..(y + 1) * w];
        let at = |i: isize| if i < 0 || i >= w as isize { 0.0 } else { row[i as usize] };
        let mut acc: f32 = (-(r as isize)..=r as isize).map(at).sum();
        for (x, o) in out.iter_mut().enumerate() {
            *o = acc * norm;
            acc += at(x as isize + r as isize + 1) - at(x as isize - r as isize);
        }
    }
}

fn transpose(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0; w * h];
    for y in 0..h {
        for x in 0..w {
            out[x * h + y] = src[y * w + x];
        }
    }
    out
}

fn gaussian_blur(mask: Vec<f32>, w: usize, h: usize, sigma: f64) -> Vec<f32> {
    let boxes = gauss_boxes(sigma);
    let mut a = mask;
    let mut b = vec![0.0; w * h];
    for &r in &boxes {
        box_blur_rows(&a, &mut b, w, h, r);
        std::mem::swap(&mut a, &mut b);
    }
    let mut t = transpose(&a, w, h);
    let mut tb = vec![0.0; w * h];
    for &r in &boxes {
        box_blur_rows(&t, &mut tb, h, w, r);
        std::mem::swap(&mut t, &mut tb);
    }
    transpose(&t, h, w)
}

/// The shape's drop shadow as a bitmap for a click-through layered window behind the dock.
/// `blur` follows CSS (Gaussian sigma = blur / 2); rows above the screen edge are dropped. A
/// `hollow` one is left out under the shape, for a dock that can be seen through.
pub fn shadow_bitmap(spec: &NotchSpec, scale: f64, shadow: &Shadow, hollow: bool) -> Bitmap {
    let sigma = shadow.blur / 2.0 * scale;
    let pad = (sigma * 3.0).ceil() as i32;
    let dy = (shadow.offset_y * scale).round() as i32;
    let top_px = phys(spec.top_gap, scale);
    let top_pad = top_px.min(pad);
    let width = (spec.width * scale).ceil() as i32 + 2 * pad;
    let height = top_pad + (spec.height * scale).ceil() as i32 + dy + pad;
    // Shape pixels at (sx, sy) land at (sx + pad, sy + top_pad + dy) in the bitmap.
    let mask = coverage_mask(spec, scale, -pad, -(top_pad + dy), width, height);
    let blurred = if sigma > 0.0 { gaussian_blur(mask, width as usize, height as usize, sigma) } else { mask };
    let shape = hollow.then(|| coverage_mask(spec, scale, -pad, -top_pad, width, height));
    let [r, g, b, a] = shadow.color;
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    for (i, v) in blurred.iter().enumerate() {
        let open = shape.as_ref().map_or(1.0, |shape| 1.0 - shape[i].clamp(0.0, 1.0));
        let alpha = (v.clamp(0.0, 1.0) * open * a as f32 / 255.0).min(1.0);
        let px = &mut pixels[i * 4..i * 4 + 4];
        px[0] = (b as f32 * alpha).round() as u8;
        px[1] = (g as f32 * alpha).round() as u8;
        px[2] = (r as f32 * alpha).round() as u8;
        px[3] = (alpha * 255.0).round() as u8;
    }
    Bitmap { left: -pad, top: top_px - top_pad, width, height, pixels }
}

/// The collapsed micro notch: `fill` shape with its shadow, centred in a band `band_width` wide
/// whose top `EDGE_BAND` rows are invisible (alpha 1) but still catch the mouse.
pub fn micro_notch_bitmap(scale: f64, band_width: f64, fill: [u8; 4], shadow: &Shadow) -> Bitmap {
    let shadow_bmp = shadow_bitmap(&MICRO, scale, shadow, false);
    let width = phys(band_width, scale).max(shadow_bmp.width);
    let height = shadow_bmp.height.max(phys(EDGE_BAND, scale));
    let notch_x = (width - phys(MICRO.width, scale)) / 2;
    let fill_mask = coverage_mask(&MICRO, scale, -notch_x, 0, width, height);
    let band_rows = phys(EDGE_BAND, scale);
    let [r, g, b, a] = fill;
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    for py in 0..height {
        for px in 0..width {
            let i = (py * width + px) as usize;
            let sx = px - notch_x - shadow_bmp.left;
            let under = if (0..shadow_bmp.width).contains(&sx) && py < shadow_bmp.height {
                let j = ((py * shadow_bmp.width + sx) * 4) as usize;
                &shadow_bmp.pixels[j..j + 4]
            } else {
                &[0, 0, 0, 0][..]
            };
            let fa = fill_mask[i] * a as f32 / 255.0;
            // Fill over shadow, premultiplied "source over".
            let out = &mut pixels[i * 4..i * 4 + 4];
            for (c, src) in [b, g, r].into_iter().enumerate() {
                out[c] = (src as f32 * fa + under[c] as f32 * (1.0 - fa)).round() as u8;
            }
            out[3] = (fa * 255.0 + under[3] as f32 * (1.0 - fa)).round() as u8;
            if out[3] == 0 && py < band_rows {
                out[3] = 1;
            }
        }
    }
    Bitmap { left: -notch_x, top: 0, width, height, pixels }
}

/// Hairline hidden state (H2): a rounded `color` line centred in a band `band_width` wide whose
/// top `EDGE_BAND` rows stay hit-testable.
pub fn hairline_bitmap(scale: f64, band_width: f64, color: [u8; 4]) -> Bitmap {
    marker_bitmap(scale, band_width, color, HAIRLINE_WIDTH, HAIRLINE_HEIGHT, HAIRLINE_TOP)
}

/// Rounded marker centered in the hit-testable edge band.
pub fn marker_bitmap(
    scale: f64,
    band_width: f64,
    color: [u8; 4],
    marker_width: f64,
    marker_height: f64,
    marker_top: f64,
) -> Bitmap {
    let width = phys(band_width, scale).max(phys(marker_width, scale));
    let height = phys(marker_top + marker_height, scale).max(phys(EDGE_BAND, scale)) + 1;
    let (w, h, top) = (marker_width * scale, marker_height * scale, marker_top * scale);
    let left = (f64::from(width) - w) / 2.0;
    let radius = h / 2.0;
    // Distance-based coverage of a capsule, sampled 4 × 4 per pixel.
    let inside = |x: f64, y: f64| {
        let cx = x.clamp(left + radius, left + w - radius);
        let cy = top + radius;
        (x - cx).powi(2) + (y - cy).powi(2) <= radius * radius
    };
    let [r, g, b, a] = color;
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let band_rows = phys(EDGE_BAND, scale);
    for py in 0..height {
        for px in 0..width {
            let mut hits = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let x = f64::from(px) + (f64::from(sx) + 0.5) / 4.0;
                    let y = f64::from(py) + (f64::from(sy) + 0.5) / 4.0;
                    hits += i32::from(inside(x, y));
                }
            }
            let alpha = f32::from(a) / 255.0 * hits as f32 / 16.0;
            let out = &mut pixels[((py * width + px) * 4) as usize..][..4];
            for (c, src) in [b, g, r].into_iter().enumerate() {
                out[c] = (f32::from(src) * alpha).round() as u8;
            }
            out[3] = (alpha * 255.0).round() as u8;
            if out[3] == 0 && py < band_rows {
                out[3] = 1;
            }
        }
    }
    Bitmap { left: 0, top: 0, width, height, pixels }
}

/// A shaded bubble with a soft highlight; pixels remain premultiplied for layered windows.
pub fn bubble_bitmap(scale: f64, band_width: f64, color: [u8; 4]) -> Bitmap {
    let mut bmp = marker_bitmap(scale, band_width, color, 14.0, 14.0, 1.0);
    let cx = f64::from(bmp.width) / 2.0;
    for y in 0..bmp.height {
        for x in 0..bmp.width {
            let dx = (f64::from(x) + 0.5 - cx) / (7.0 * scale);
            let dy = (f64::from(y) + 0.5 - 8.0 * scale) / (7.0 * scale);
            if dx.abs() > 1.0 || dy.abs() > 1.0 {
                continue;
            }
            let pixel = &mut bmp.pixels[((y * bmp.width + x) * 4) as usize..][..4];
            if pixel[3] <= 1 {
                continue;
            }
            let glow = (1.0 - ((dx + 0.35).powi(2) + (dy + 0.4).powi(2)).sqrt() / 0.55).clamp(0.0, 1.0) * 0.8;
            let shade = (0.84 - 0.16 * dy).clamp(0.65, 1.0);
            let alpha = f64::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = (f64::from(*channel) * shade * (1.0 - glow) + alpha * glow).round() as u8;
            }
        }
    }
    bmp
}

/// `bmp` at `opacity` (0–1). Every pixel that caught the mouse still does: Windows hit-tests a
/// layered window on its final alpha, so the invisible edge band must stay at alpha >= 1 rather
/// than fade through a constant window alpha.
pub fn faded(bmp: &Bitmap, opacity: f64) -> Bitmap {
    let mut pixels = bmp.pixels.clone();
    for px in pixels.as_chunks_mut::<4>().0 {
        let hit_testable = px[3] > 0;
        for c in px.iter_mut() {
            *c = (f64::from(*c) * opacity).round() as u8;
        }
        if hit_testable && px[3] == 0 {
            px[3] = 1;
        }
    }
    Bitmap { pixels, ..*bmp }
}

/// Invisible hidden state (H3): only the hit-testable edge band, nothing drawn.
pub fn edge_band_bitmap(scale: f64, band_width: f64) -> Bitmap {
    let width = phys(band_width, scale);
    let height = phys(EDGE_BAND, scale);
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    pixels.iter_mut().skip(3).step_by(4).for_each(|a| *a = 1);
    Bitmap { left: 0, top: 0, width, height, pixels }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faded_keeps_every_hit_testable_pixel() {
        let bmp =
            Bitmap { left: 0, top: 0, width: 3, height: 1, pixels: vec![0, 0, 0, 1, 100, 100, 100, 200, 0, 0, 0, 0] };
        let out = faded(&bmp, 0.4);
        assert_eq!(out.pixels, vec![0, 0, 0, 1, 40, 40, 40, 80, 0, 0, 0, 0]);
        assert_eq!((out.width, out.height), (3, 1));
    }

    #[test]
    fn hairline_is_a_centred_line_over_a_hot_band() {
        for s in SCALES {
            let bmp = hairline_bitmap(s, 468.0, [0x1A, 0x1A, 0x1A, 0x40]);
            assert_eq!(bmp.width, phys(468.0, s));
            let px = |x: i32, y: i32| &bmp.pixels[((y * bmp.width + x) * 4) as usize..][..4];
            assert_eq!(px(bmp.width / 2, phys(4.5, s))[3], 0x40);
            assert_eq!(px(0, 0)[3], 1);
            // Outside the 44 px line nothing is drawn below the band.
            assert_eq!(px(bmp.width / 2 - phys(30.0, s), phys(4.5, s))[3], 0);
        }
    }

    #[test]
    fn bubble_has_shading_and_preserves_premultiplied_alpha() {
        for scale in SCALES {
            let bubble = bubble_bitmap(scale, 468.0, [40, 100, 200, 220]);
            let plain = marker_bitmap(scale, 468.0, [40, 100, 200, 220], 14.0, 14.0, 1.0);
            assert_ne!(bubble.pixels, plain.pixels);
            assert!(bubble.pixels.as_chunks::<4>().0.iter().all(|p| p[..3].iter().all(|&c| c <= p[3])));
            assert!(
                bubble
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(plain.pixels.as_chunks::<4>().0.iter())
                    .all(|(a, b)| a[3] == b[3])
            );
        }
    }

    #[test]
    fn new_markers_preserve_the_edge_band_at_multiple_scales() {
        for scale in SCALES {
            for (width, height, top) in [(14.0, 14.0, 1.0), (58.0, 8.0, 2.0)] {
                let bmp = marker_bitmap(scale, 468.0, [50, 100, 200, 220], width, height, top);
                let pixel = |x: i32, y: i32| &bmp.pixels[((y * bmp.width + x) * 4) as usize..][..4];
                assert_eq!(pixel(0, 0)[3], 1);
                assert_eq!(pixel(bmp.width / 2, phys(top + height / 2.0, scale))[3], 220);
                let faded = faded(&bmp, 0.3);
                assert!(
                    faded
                        .pixels
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(bmp.pixels.as_chunks::<4>().0.iter())
                        .all(|(a, b)| b[3] == 0 || a[3] > 0)
                );
            }
        }
    }

    #[test]
    fn edge_band_is_invisible_but_hit_testable() {
        let bmp = edge_band_bitmap(1.5, 468.0);
        assert_eq!((bmp.width, bmp.height), (702, 3));
        assert!(bmp.pixels.as_chunks::<4>().0.iter().all(|&p| p == [0, 0, 0, 1]));
    }

    const SCALES: [f64; 3] = [1.0, 1.25, 1.5];
    const DOCK: NotchSpec =
        NotchSpec { width: 468.0, height: 64.0, shoulder: 10.0, corner: 10.0, top_gap: 0.0, top_corner: 0.0 };
    const ISLAND: NotchSpec =
        NotchSpec { width: 468.0, height: 48.0, shoulder: 0.0, corner: 16.0, top_gap: 6.0, top_corner: 16.0 };
    const FLUSH: NotchSpec =
        NotchSpec { width: 468.0, height: 48.0, shoulder: 0.0, corner: 16.0, top_gap: 0.0, top_corner: 0.0 };

    #[test]
    fn edges_match_svg_path_points() {
        assert!((DOCK.left_at(0.0) - 0.0).abs() < 1e-9);
        assert!((DOCK.left_at(10.0) - 10.0).abs() < 1e-9);
        assert!((DOCK.left_at(54.0) - 10.0).abs() < 1e-9);
        assert!((DOCK.left_at(64.0) - 20.0).abs() < 1e-9);
        assert!((MICRO.left_at(4.0) - 4.0).abs() < 1e-9);
        assert!((MICRO.left_at(8.0) - 7.0).abs() < 1e-9);
        // Shoulder is concave: the 45° point lies outside a straight chamfer.
        assert!(DOCK.left_at(5.0) > 5.0);
        assert!(!DOCK.contains(2.0, 5.0));
        assert!(DOCK.contains(234.0, 32.0));

        // E5 floating island: convex top & bottom corners, 0 shoulder.
        assert!((ISLAND.left_at(0.0) - 16.0).abs() < 1e-9);
        assert!((ISLAND.left_at(16.0) - 0.0).abs() < 1e-9);
        assert!((ISLAND.left_at(32.0) - 0.0).abs() < 1e-9);
        assert!((ISLAND.left_at(48.0) - 16.0).abs() < 1e-9);
        assert!(!ISLAND.contains(2.0, 2.0));
        assert!(ISLAND.contains(234.0, 24.0));

        // E6 flush tab: straight vertical sides from y = 0 down to h - corner.
        assert!((FLUSH.left_at(0.0) - 0.0).abs() < 1e-9);
        assert!((FLUSH.left_at(32.0) - 0.0).abs() < 1e-9);
        assert!((FLUSH.left_at(48.0) - 16.0).abs() < 1e-9);
        assert!(FLUSH.contains(1.0, 1.0));
    }

    #[test]
    fn svg_path_matches_dock_shapes() {
        assert_eq!(NotchSpec::dock_with(468.0, 64.0), DOCK);
        assert_eq!(NotchSpec::dock(468.0).height, 48.0);
        assert_eq!(
            DOCK.svg_path(),
            "M0 0 A10 10 0 0 1 10 10 L10 54 A10 10 0 0 0 20 64 L448 64 A10 10 0 0 0 458 54 \
             L458 10 A10 10 0 0 1 468 0 Z"
        );
        // E1 at 48 px height: 10 px shoulders, 10 px bottom corners.
        assert_eq!(
            NotchSpec::dock(468.0).svg_path(),
            "M0 0 A10 10 0 0 1 10 10 L10 38 A10 10 0 0 0 20 48 L448 48 A10 10 0 0 0 458 38 \
             L458 10 A10 10 0 0 1 468 0 Z"
        );
        assert_eq!(
            MICRO.svg_path(),
            "M0 0 A4 4 0 0 1 4 4 L4 5 A3 3 0 0 0 7 8 L49 8 A3 3 0 0 0 52 5 L52 4 A4 4 0 0 1 56 0 Z"
        );
        assert_eq!(FLUSH.svg_path(), "M0 0 L468 0 L468 32 A16 16 0 0 1 452 48 L16 48 A16 16 0 0 1 0 32 Z");
        assert_eq!(
            ISLAND.svg_path(),
            "M16 0 L452 0 A16 16 0 0 1 468 16 L468 32 A16 16 0 0 1 452 48 L16 48 A16 16 0 0 1 0 32 \
             L0 16 A16 16 0 0 1 16 0 Z"
        );
    }

    #[test]
    fn sanity_rejects_bad_reports() {
        assert!(NotchSpec::dock(632.0).is_sane());
        assert!(NotchSpec::dock_with(228.0, 64.0).is_sane());
        assert!(ISLAND.is_sane());
        assert!(FLUSH.is_sane());
        assert!(!NotchSpec::dock(f64::NAN).is_sane());
        assert!(!NotchSpec::dock(30.0).is_sane());
        assert!(!NotchSpec { height: 500.0, ..DOCK }.is_sane());
        assert!(!NotchSpec { top_gap: DOCK_WINDOW_HEIGHT, ..ISLAND }.is_sane());
    }

    #[test]
    fn region_is_symmetric_and_bounded_for_any_width() {
        for s in SCALES {
            // Content-driven widths are fractional: text, odd numbers of slots.
            for width in [228.0, 468.0, 632.0, 517.5, 333.25] {
                for spec in [NotchSpec::dock(width), NotchSpec::dock_with(width, 64.0)] {
                    let spans = spec.region_spans(s, 0.0);
                    assert_eq!(spans.len() as i32, (spec.height * s).ceil() as i32);
                    let w = spec.width * s;
                    for &(row, x0, x1) in &spans {
                        // Partial pixels are kept: the span covers the exact edge on both sides.
                        let y = (row as f64 + 0.5) / s;
                        assert!(x0 as f64 <= spec.left_at(y) * s, "left clipped at {s}/{width}/{row}");
                        assert!(x1 as f64 >= w - spec.left_at(y) * s, "right clipped at {s}/{width}/{row}");
                        assert!(x0 >= 0 && x1 as f64 <= w.ceil());
                        // Symmetric up to the fractional width.
                        assert!(((x0 + x1) as f64 - w).abs() <= 1.0);
                    }
                    // The edge row reaches the screen-edge ends; the bottom row is inset by the corner.
                    assert_eq!(spans[0].1, 0);
                    assert!(spans.last().unwrap().1 as f64 >= (spec.shoulder + spec.corner * 0.5) * s - 1.0);
                }
            }
        }
    }

    #[test]
    fn centred_shapes_land_on_whole_pixels_at_common_scales() {
        for s in SCALES {
            for monitor in [1366, 1920, 2560, 3840] {
                for width in [228.0, 374.0, 496.0, 517.5] {
                    let left = centred_left(monitor, width, s);
                    let offset = left * s;
                    assert!((offset - offset.round()).abs() < 1e-9, "{monitor}@{s}: {left}");
                    // Centred within one device pixel.
                    let right = monitor as f64 - offset - width * s;
                    assert!((offset - right).abs() <= 1.0, "{monitor}@{s} {width}: {offset} vs {right}");
                    // The region spans start inside the window.
                    let spans = NotchSpec::dock(width).region_spans(s, 0.0);
                    assert!(spans.iter().all(|&(_, x0, x1)| offset as i32 + x0 >= 0 && offset as i32 + x1 <= monitor));
                }
            }
            // Window height holds the body and the tooltip under it.
            assert!(phys(DOCK_WINDOW_HEIGHT, s) >= phys(DOCK_HEIGHT + 8.0 + 26.0 + 8.0, s));
        }
    }

    #[test]
    fn coverage_is_full_inside_and_empty_in_shoulder_gap() {
        for s in SCALES {
            assert_eq!(DOCK.coverage(s, phys(234.0, s), phys(32.0, s), 0.0, 0.0), 1.0);
            assert_eq!(DOCK.coverage(s, phys(2.0, s), phys(8.0, s), 0.0, 0.0), 0.0);
            // Floating island top corners are rounded out, center is opaque.
            assert_eq!(ISLAND.coverage(s, phys(234.0, s), phys(24.0, s), 0.0, 0.0), 1.0);
            assert_eq!(ISLAND.coverage(s, phys(1.0, s), phys(1.0, s), 0.0, 0.0), 0.0);
            // Flush tab top corners are square, bottom corners are rounded.
            assert_eq!(FLUSH.coverage(s, phys(1.0, s), phys(1.0, s), 0.0, 0.0), 1.0);
            assert_eq!(FLUSH.coverage(s, phys(1.0, s), phys(46.0, s), 0.0, 0.0), 0.0);
        }
    }

    #[test]
    fn micro_notch_sizes_are_integral() {
        for s in SCALES {
            for v in [MICRO.width, MICRO.height, DOCK_WINDOW_HEIGHT, DOCK_HEIGHT] {
                assert!(((v * s) - (v * s).round()).abs() < 1e-9, "{v} at {s}");
            }
        }
    }

    #[test]
    fn dock_height_follows_a_plausible_taskbar() {
        assert_eq!(dock_height(Some(48), 1.0), 48.0);
        assert_eq!(dock_height(Some(60), 1.25), 48.0);
        assert_eq!(dock_height(Some(72), 1.5), 48.0);
        // Small-taskbar tweaks and odd builds still match the real bar.
        assert_eq!(dock_height(Some(80), 2.0), 40.0);
        assert_eq!(dock_height(Some(1080), 1.0), DOCK_HEIGHT);
        assert_eq!(dock_height(None, 1.5), DOCK_HEIGHT);
    }

    #[test]
    fn parses_theme_colors() {
        assert_eq!(parse_hex_color("#F3F3F3"), Some([0xF3, 0xF3, 0xF3, 255]));
        assert_eq!(parse_hex_color("#00000029"), Some([0, 0, 0, 0x29]));
        assert_eq!(parse_hex_color("F3F3F3"), None);
        assert_eq!(parse_hex_color("#F3F"), None);
    }

    #[test]
    fn shadow_is_soft_centred_and_below_the_shape() {
        let shadow = Shadow { offset_y: 8.0, blur: 24.0, color: [0, 0, 0, 0x29] };
        for s in SCALES {
            let bmp = shadow_bitmap(&DOCK, s, &shadow, false);
            assert_eq!(bmp.left, -(3.0 * 12.0 * s).ceil() as i32);
            let alpha = |x: i32, y: i32| bmp.pixels[((y * bmp.width + x) * 4 + 3) as usize];
            let mid = bmp.width / 2;
            // Under the body the shadow reaches the theme alpha; it fades out towards the pad.
            assert!(alpha(mid, phys(40.0, s)) >= 0x27);
            assert_eq!(alpha(0, bmp.height - 1), 0);
            let below = phys(64.0 + 8.0, s);
            assert!(alpha(mid, below) > 0 && alpha(mid, below) < 0x29);
            // Symmetric left/right.
            for y in [phys(30.0, s), below] {
                for x in [5, bmp.width / 4] {
                    assert!((alpha(x, y) as i32 - alpha(bmp.width - 1 - x, y) as i32).abs() <= 2);
                }
            }
            // Left out under a see-through dock, the same around it.
            let hollow = shadow_bitmap(&DOCK, s, &shadow, true);
            let left = |x: i32, y: i32| hollow.pixels[((y * bmp.width + x) * 4 + 3) as usize];
            assert_eq!((left(mid, phys(40.0, s)), left(mid, below)), (0, alpha(mid, below)));
            // Premultiplied black: colour channels stay 0.
            assert!(bmp.pixels.chunks(4).all(|p| p[0] == 0 && p[1] == 0 && p[2] == 0));

            // E5 floating island shadow keeps top >= 0 and spans below top_gap + height.
            let island_bmp = shadow_bitmap(&ISLAND, s, &shadow, false);
            assert!(island_bmp.top >= 0);
            assert!(island_bmp.height >= phys(ISLAND.height + shadow.offset_y, s));
            let island_alpha = |x: i32, y: i32| island_bmp.pixels[((y * island_bmp.width + x) * 4 + 3) as usize];
            assert!(island_alpha(island_bmp.width / 2, phys(ISLAND.height + shadow.offset_y, s)) > 0);
        }
    }

    #[test]
    fn micro_notch_has_fill_and_hot_band() {
        let shadow = Shadow { offset_y: 1.0, blur: 3.0, color: [0, 0, 0, 0x1A] };
        for s in SCALES {
            let bmp = micro_notch_bitmap(s, 468.0, [0xF3, 0xF3, 0xF3, 0xCC], &shadow);
            assert_eq!(bmp.width, phys(468.0, s));
            let px = |x: i32, y: i32| &bmp.pixels[((y * bmp.width + x) * 4) as usize..][..4];
            // Centre of the notch: fill colour at 80 % (premultiplied), nearly opaque with shadow.
            let c = px(bmp.width / 2, phys(4.0, s));
            assert!(c[3] >= 0xCC && c[0] >= 0xC0);
            // Far left: invisible but hit-testable edge band, transparent below it.
            assert_eq!(px(0, 0)[3], 1);
            assert_eq!(px(0, bmp.height - 1)[3], 0);
        }
    }
}

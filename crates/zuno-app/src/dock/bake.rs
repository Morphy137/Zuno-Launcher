//! Effects GPUI cannot draw live (no radial gradients, no `filter`), baked once into small
//! images at device resolution: the ambient glow behind hovered controls, the drop shadows that
//! make app icons float. Each is computed once per input (theme, icon) and cached by the caller,
//! never per frame.

use std::sync::Arc;

use image::{Frame, RgbaImage};
use zuno_core::tokens::{Rgba, Shadow};
use zuno_shell::gpui::RenderImage;

/// Straight-alpha RGBA canvas in floats (0..1).
#[derive(Clone)]
struct Canvas {
    width: usize,
    height: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(width: usize, height: usize) -> Self {
        Self { width, height, px: vec![[0.0; 4]; width * height] }
    }

    /// Paints `src` over this canvas (source-over, straight alpha).
    fn over(&mut self, src: &Canvas) {
        for (d, s) in self.px.iter_mut().zip(&src.px) {
            let a = s[3] + d[3] * (1.0 - s[3]);
            if a <= 0.0 {
                continue;
            }
            for c in 0..3 {
                d[c] = (s[c] * s[3] + d[c] * d[3] * (1.0 - s[3])) / a;
            }
            d[3] = a;
        }
    }

    fn into_image(self) -> Arc<RenderImage> {
        let mut out = RgbaImage::new(self.width as u32, self.height as u32);
        for (p, [r, g, b, a]) in out.pixels_mut().zip(self.px) {
            // GPUI images are BGRA.
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            p.0 = [q(b), q(g), q(r), q(a)];
        }
        Arc::new(RenderImage::new([Frame::new(out)]))
    }
}

fn rgb(c: Rgba) -> [f32; 4] {
    c.to_f32()
}

/// `radial-gradient(circle, color 0%, transparent 72%)` clipped to an ellipse filling a
/// `width` × `height` px box (CSS `border-radius: 50%`).
pub fn radial_glow(color: Rgba, width: u32, height: u32) -> Arc<RenderImage> {
    let (w, h) = (width.max(1) as usize, height.max(1) as usize);
    let mut canvas = Canvas::new(w, h);
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    // `circle` sizes to the farthest corner; the colour is gone at 72 % of it.
    let reach = (cx * cx + cy * cy).sqrt() * 0.72;
    let [r, g, b, a] = rgb(color);
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let ellipse = (dx / cx).powi(2) + (dy / cy).powi(2);
            // One pixel of anti-aliasing at the ellipse edge.
            let edge = ((1.0 - ellipse.sqrt()) * cx.min(cy)).clamp(0.0, 1.0);
            let fade = (1.0 - (dx * dx + dy * dy).sqrt() / reach).max(0.0);
            canvas.px[y * w + x] = [r, g, b, a * fade * edge];
        }
    }
    canvas.into_image()
}

/// The coverage of a decoded image, scaled to `size` × `size` px (bilinear).
fn alpha_mask(image: &RgbaImage, size: usize) -> Vec<f32> {
    let resized = image::imageops::resize(image, size as u32, size as u32, image::imageops::FilterType::Triangle);
    resized.pixels().map(|p| f32::from(p.0[3]) / 255.0).collect()
}

/// Gaussian blur of a single channel (three box passes per axis).
fn blur(values: &mut [f32], width: usize, height: usize, sigma: f32) {
    if sigma < 0.3 {
        return;
    }
    // Box widths whose three passes approximate a Gaussian of `sigma`.
    let ideal = (12.0 * sigma * sigma / 3.0 + 1.0).sqrt();
    let mut lower = ideal.floor() as usize;
    if lower.is_multiple_of(2) {
        lower = lower.saturating_sub(1);
    }
    let upper = lower + 2;
    let m = ((12.0 * sigma * sigma - 3.0 * (lower * lower) as f32 - 12.0 * lower as f32 - 9.0)
        / (-4.0 * lower as f32 - 4.0))
        .round() as usize;
    let mut scratch = vec![0.0; values.len()];
    for i in 0..3 {
        let radius = (if i < m { lower } else { upper }) / 2;
        box_pass(values, &mut scratch, width, height, radius, true);
        box_pass(&scratch, values, width, height, radius, false);
    }
}

fn box_pass(src: &[f32], dst: &mut [f32], width: usize, height: usize, radius: usize, horizontal: bool) {
    let (lines, len) = if horizontal { (height, width) } else { (width, height) };
    let at = |line: usize, i: usize| if horizontal { line * width + i } else { i * width + line };
    let span = (2 * radius + 1) as f32;
    for line in 0..lines {
        let mut sum = 0.0;
        // Zero outside the canvas.
        for i in 0..=radius.min(len.saturating_sub(1)) {
            sum += src[at(line, i)];
        }
        for i in 0..len {
            dst[at(line, i)] = sum / span;
            if i + radius + 1 < len {
                sum += src[at(line, i + radius + 1)];
            }
            if i >= radius {
                sum -= src[at(line, i - radius)];
            }
        }
    }
}

/// The drop shadows of an icon drawn `size` px wide, as one image `margin` px larger on every
/// side (so it is placed `margin` px up and left of the icon). `scale` converts the shadows' CSS
/// px to image px.
pub fn icon_shadow(icon: &RgbaImage, size: u32, shadows: &[Shadow], scale: f32) -> (Arc<RenderImage>, u32) {
    let margin = shadows.iter().map(|s| (s.blur + s.y.abs() + s.x.abs()) * scale).fold(1.0, f32::max).ceil() as usize;
    let size = size.max(1) as usize;
    let side = size + 2 * margin;
    let mask = alpha_mask(icon, size);
    let mut canvas = Canvas::new(side, side);
    for shadow in shadows {
        let mut layer = vec![0.0; side * side];
        let (dx, dy) = ((shadow.x * scale).round() as isize, (shadow.y * scale).round() as isize);
        for y in 0..size {
            for x in 0..size {
                let (tx, ty) = (x as isize + margin as isize + dx, y as isize + margin as isize + dy);
                if (0..side as isize).contains(&tx) && (0..side as isize).contains(&ty) {
                    layer[ty as usize * side + tx as usize] = mask[y * size + x];
                }
            }
        }
        // CSS blur lengths are twice the Gaussian's standard deviation.
        blur(&mut layer, side, side, shadow.blur * scale / 2.0);
        let [r, g, b, a] = rgb(shadow.color);
        let mut tinted = Canvas::new(side, side);
        for (p, v) in tinted.px.iter_mut().zip(layer) {
            *p = [r, g, b, a * v];
        }
        // `drop-shadow` filters stack: a later one shadows the earlier result too, which only
        // deepens the soft layer under the contact one; painting both under the icon is close.
        let mut stacked = tinted;
        stacked.over(&canvas);
        canvas = stacked;
    }
    (canvas.into_image(), margin as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_keeps_the_total_and_spreads() {
        let (w, h) = (31, 31);
        let mut v = vec![0.0; w * h];
        v[15 * w + 15] = 1.0;
        blur(&mut v, w, h, 3.0);
        let total: f32 = v.iter().sum();
        assert!((total - 1.0).abs() < 0.01, "{total}");
        assert!(v[15 * w + 15] < 0.1 && v[15 * w + 18] > 0.0);
    }

    #[test]
    fn glow_fades_from_the_centre_and_clips_to_the_ellipse() {
        let img = radial_glow(Rgba::new(255, 0, 0, 255), 40, 40);
        let bytes = img.as_bytes(0).unwrap();
        let alpha = |x: usize, y: usize| bytes[(y * 40 + x) * 4 + 3];
        assert!(alpha(20, 20) > 200);
        assert_eq!(alpha(0, 0), 0);
        assert!(alpha(20, 2) < alpha(20, 12));
    }

    #[test]
    fn icon_shadow_sits_below_the_icon() {
        let icon = RgbaImage::from_pixel(8, 8, image::Rgba([255, 255, 255, 255]));
        let (img, margin) = icon_shadow(&icon, 8, &[Shadow::new(0.0, 4.0, 2.0, Rgba::new(0, 0, 0, 255))], 1.0);
        let side = 8 + 2 * margin as usize;
        let bytes = img.as_bytes(0).unwrap();
        let alpha = |x: usize, y: usize| bytes[(y * side + x) * 4 + 3];
        let mid = margin as usize + 4;
        assert!(alpha(mid, margin as usize + 9) > alpha(mid, margin as usize - 1));
    }
}

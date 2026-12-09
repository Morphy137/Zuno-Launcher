//! Effects GPUI cannot draw live (no radial gradients, no `filter`), baked once into small
//! images at device resolution: the ambient glow behind hovered controls, the drop shadows that
//! make app icons float, and the blurred artwork glow of the media well. Each is computed once
//! per input (theme, icon, track) and cached by the caller, never per frame.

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

/// The media well's artwork glow (`.glow`): the artwork covering an 84 × 66 ellipse at (-14, -16)
/// of the well, blurred 18 px, saturated 1.4 and at `opacity`, clipped to the well's left part
/// (`width` × `height` px with `radius` corners). Lengths are CSS px; `scale` turns them into
/// image px.
pub fn artwork_glow(
    art: &RgbaImage,
    opacity: f32,
    width: f32,
    height: f32,
    radius: f32,
    scale: f32,
) -> Arc<RenderImage> {
    let s = |v: f32| (v * scale).round() as isize;
    let (w, h) = (s(width).max(1) as usize, s(height).max(1) as usize);
    // The blur reaches about 3σ (σ = 9 px) beyond the ellipse; draw it with that room around.
    let pad = s(28.0).max(1);
    let (ex, ey, ew, eh) = (s(-14.0), s(-16.0), s(84.0).max(1), s(66.0).max(1));
    let (cw, ch) = ((ew + 2 * pad) as usize, (eh + 2 * pad) as usize);
    let cover = {
        let (iw, ih) = (art.width().max(1) as f32, art.height().max(1) as f32);
        let k = (ew as f32 / iw).max(eh as f32 / ih);
        let (rw, rh) = ((iw * k).ceil() as u32, (ih * k).ceil() as u32);
        image::imageops::resize(art, rw.max(1), rh.max(1), image::imageops::FilterType::Triangle)
    };
    let (ox, oy) = ((cover.width() as isize - ew) / 2, (cover.height() as isize - eh) / 2);
    let mut channels = [vec![0.0f32; cw * ch], vec![0.0; cw * ch], vec![0.0; cw * ch], vec![0.0; cw * ch]];
    let (rx, ry) = (ew as f32 / 2.0, eh as f32 / 2.0);
    for y in 0..eh {
        for x in 0..ew {
            let (dx, dy) = ((x as f32 + 0.5 - rx) / rx, (y as f32 + 0.5 - ry) / ry);
            if dx * dx + dy * dy > 1.0 {
                continue;
            }
            let p = cover.get_pixel((x + ox) as u32, (y + oy) as u32).0;
            let a = f32::from(p[3]) / 255.0;
            let i = (y + pad) as usize * cw + (x + pad) as usize;
            // Premultiplied, so the blur does not darken towards the transparent edge.
            for c in 0..3 {
                channels[c][i] = f32::from(p[c]) / 255.0 * a;
            }
            channels[3][i] = a;
        }
    }
    for channel in &mut channels {
        blur(channel, cw, ch, 18.0 * scale / 2.0);
    }
    let mut canvas = Canvas::new(w, h);
    let rr = radius * scale;
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = (x as isize - ex + pad, y as isize - ey + pad);
            if !(0..cw as isize).contains(&sx) || !(0..ch as isize).contains(&sy) {
                continue;
            }
            let i = sy as usize * cw + sx as usize;
            let a = channels[3][i];
            if a <= 1e-4 {
                continue;
            }
            let [r, g, b] = saturate([channels[0][i] / a, channels[1][i] / a, channels[2][i] / a], 1.4);
            let clip = rounded_left_coverage(x as f32 + 0.5, y as f32 + 0.5, h as f32, rr);
            canvas.px[y * w + x] = [r, g, b, a * opacity * clip];
        }
    }
    canvas.into_image()
}

/// CSS `saturate(amount)` (the filter's colour matrix).
fn saturate([r, g, b]: [f32; 3], amount: f32) -> [f32; 3] {
    let s = amount;
    [
        (0.213 + 0.787 * s) * r + (0.715 - 0.715 * s) * g + (0.072 - 0.072 * s) * b,
        (0.213 - 0.213 * s) * r + (0.715 + 0.285 * s) * g + (0.072 - 0.072 * s) * b,
        (0.213 - 0.213 * s) * r + (0.715 - 0.715 * s) * g + (0.072 + 0.928 * s) * b,
    ]
}

/// Coverage of a point inside a box `height` tall whose left corners are rounded by `radius`.
fn rounded_left_coverage(x: f32, y: f32, height: f32, radius: f32) -> f32 {
    if x >= radius {
        return 1.0;
    }
    let cy = if y < radius {
        radius
    } else if y > height - radius {
        height - radius
    } else {
        return 1.0;
    };
    let d = ((x - radius).powi(2) + (y - cy).powi(2)).sqrt();
    (radius - d + 0.5).clamp(0.0, 1.0)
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

    #[test]
    fn rounded_corner_coverage() {
        assert_eq!(rounded_left_coverage(10.0, 17.0, 34.0, 8.0), 1.0);
        assert_eq!(rounded_left_coverage(0.2, 0.2, 34.0, 8.0), 0.0);
        assert_eq!(rounded_left_coverage(4.0, 17.0, 34.0, 8.0), 1.0);
    }
}

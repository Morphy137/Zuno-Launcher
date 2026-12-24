//! The Music widget's pixels: the cover decoded once per track (with its dominant colour), the
//! spin angle, and the images GPUI cannot draw (rotated artwork, the vinyl disc, soft accent
//! glows). Each surface keeps its images in an [`Artwork`]; one is rebuilt only when its inputs
//! change, so a still widget costs nothing.

use std::{
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use image::{Frame, RgbaImage, imageops};
use zuno_core::{dock::media, tokens::Rgba, widgets::media::dominant_color};
use zuno_shell::gpui::{App, Global, RenderImage, Window};

/// Seconds of one turn of a spinning cover.
const TURN_SECS: f32 = 12.0;
/// Rotation steps of one turn; with [`TURN_SECS`] that is 20 frames a second.
const STEPS: u16 = 240;

/// The followed session's cover, decoded.
#[derive(Clone)]
pub struct Cover {
    pub generation: u32,
    pub image: Rc<RgbaImage>,
    pub dominant: Option<[u8; 3]>,
}

#[derive(Default)]
struct State {
    cover: Option<Cover>,
    /// The generation whose bytes could not be decoded, so they are not tried on every frame.
    broken: u32,
    /// Turns made so far and when the cover last advanced while playing.
    turn: f32,
    turned_at: Option<Instant>,
}

impl Global for State {}

/// The cover of artwork `generation` (0: the session has none).
pub fn cover(generation: u32, cx: &mut App) -> Option<Cover> {
    if generation == 0 {
        return None;
    }
    let state = cx.default_global::<State>();
    if let Some(cover) = state.cover.as_ref().filter(|c| c.generation == generation) {
        return Some(cover.clone());
    }
    if state.broken == generation {
        return None;
    }
    let bytes = media::artwork()?.bytes;
    let Ok(image) = image::load_from_memory(&bytes) else {
        state.broken = generation;
        return None;
    };
    let image = image.into_rgba8();
    let dominant = dominant_color(image.as_raw());
    let cover = Cover { generation, image: Rc::new(image), dominant };
    state.cover = Some(cover.clone());
    Some(cover)
}

/// The rotation step now. Every surface shows the same angle; a pause keeps it.
pub fn spin_step(playing: bool, cx: &mut App) -> u16 {
    let state = cx.default_global::<State>();
    let now = Instant::now();
    if let Some(at) = state.turned_at {
        // A long gap means nothing was drawn: do not jump.
        state.turn = (state.turn + now.duration_since(at).as_secs_f32().min(1.0) / TURN_SECS).fract();
    }
    state.turned_at = playing.then_some(now);
    (state.turn * f32::from(STEPS)) as u16 % STEPS
}

/// A soft ellipse behind content (a foreground-blurred shape of the design), in logical px.
#[derive(Clone, Copy, Debug)]
pub struct Blob {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub blur: f32,
    pub opacity: f32,
}

struct Kept {
    size: (u32, u32),
    stamp: u64,
    image: Arc<RenderImage>,
}

/// A cover cropped and scaled to its slot, before turning it.
struct Still {
    size: (u32, u32),
    stamp: u64,
    pixels: RgbaImage,
}

/// The images of one surface, one per named slot.
#[derive(Default)]
pub struct Artwork {
    images: HashMap<&'static str, Kept>,
    /// The unturned pixels of the slots that spin: scaling the cover again on every frame costs
    /// far more than turning it.
    stills: HashMap<&'static str, Still>,
    /// What each cover slot shows ([`Artwork::turning`]'s source).
    sources: HashMap<&'static str, u64>,
    /// Covers just replaced, fading out over the new ones.
    leaving: HashMap<&'static str, (Arc<RenderImage>, Instant)>,
}

impl Artwork {
    /// The image of `slot` (`width` × `height` device px). `stamp` names its inputs: the same one
    /// returns the kept image.
    pub fn image(
        &mut self,
        name: &'static str,
        (width, height): (u32, u32),
        stamp: u64,
        window: &mut Window,
        build: impl FnOnce(u32, u32) -> RgbaImage,
    ) -> Arc<RenderImage> {
        let size = (width.max(1), height.max(1));
        if let Some(kept) = self.images.get(name)
            && kept.size == size
            && kept.stamp == stamp
        {
            return kept.image.clone();
        }
        let mut pixels = build(size.0, size.1);
        for p in pixels.pixels_mut() {
            // GPUI images are BGRA.
            p.0.swap(0, 2);
        }
        let image = Arc::new(RenderImage::new([Frame::new(pixels)]));
        if let Some(old) = self.images.insert(name, Kept { size, stamp, image: image.clone() }) {
            let _ = window.drop_image(old.image);
        }
        image
    }

    /// The cover (or its stand-in) in slot `name`, turned `step` steps.
    pub fn turning(
        &mut self,
        name: &'static str,
        (width, height): (u32, u32),
        (cover, accent): (Option<&Cover>, Rgba),
        step: u16,
        window: &mut Window,
    ) -> Arc<RenderImage> {
        let size = (width.max(1), height.max(1));
        let source = stamp(&[
            u64::from(cover.map_or(0, |c| c.generation)),
            if cover.is_none() { color_stamp(accent) } else { 0 },
        ]);
        if self.sources.insert(name, source).is_some_and(|old| old != source)
            && let Some(old) = self.images.remove(name)
            && let Some((older, _)) = self.leaving.insert(name, (old.image, Instant::now()))
        {
            let _ = window.drop_image(older);
        }
        let mut used = self.stills.remove(name).filter(|s| s.size == size && s.stamp == source);
        let image = self.image(name, size, stamp(&[source, u64::from(step)]), window, |w, h| {
            let still =
                used.get_or_insert_with(|| Still { size, stamp: source, pixels: art_pixels(cover, accent, w, h) });
            if step == 0 {
                still.pixels.clone()
            } else {
                turned(&still.pixels, f32::from(step) / f32::from(STEPS) * std::f32::consts::TAU)
            }
        });
        // A cover that stands still needs no second copy.
        if let Some(still) = used.filter(|_| step != 0) {
            self.stills.insert(name, still);
        }
        image
    }

    /// The cover `name` showed before and its opacity, while it fades out over `fade`.
    pub fn leaving(
        &mut self,
        name: &'static str,
        fade: Duration,
        window: &mut Window,
    ) -> Option<(Arc<RenderImage>, f32)> {
        let (image, since) = self.leaving.get(name)?;
        let gone = since.elapsed().as_secs_f32() / fade.as_secs_f32().max(f32::EPSILON);
        if gone < 1.0 {
            window.request_animation_frame();
            return Some((image.clone(), 1.0 - gone));
        }
        if let Some((image, _)) = self.leaving.remove(name) {
            let _ = window.drop_image(image);
        }
        None
    }

    /// Drops the images, also from the window's texture atlas (the surface is hidden).
    pub fn clear(&mut self, window: &mut Window) {
        for (_, kept) in self.images.drain() {
            let _ = window.drop_image(kept.image);
        }
        for (_, (image, _)) in self.leaving.drain() {
            let _ = window.drop_image(image);
        }
        self.stills.clear();
        self.sources.clear();
    }
}

/// A stamp of an image's inputs.
pub fn stamp(parts: &[u64]) -> u64 {
    parts.iter().fold(0xcbf2_9ce4_8422_2325, |h, &p| (h ^ p).wrapping_mul(0x0100_0000_01b3))
}

pub fn color_stamp(c: Rgba) -> u64 {
    u64::from(u32::from_be_bytes([c.r, c.g, c.b, c.a]))
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8)
}

/// The cover cropped to `width` × `height`. Without a cover, a diagonal gradient of the accent
/// stands in.
fn art_pixels(cover: Option<&Cover>, accent: Rgba, width: u32, height: u32) -> RgbaImage {
    match cover {
        Some(cover) => {
            let (w, h) = (cover.image.width().max(1), cover.image.height().max(1));
            let k = (width as f32 / w as f32).max(height as f32 / h as f32);
            let (cw, ch) = (((width as f32 / k) as u32).clamp(1, w), ((height as f32 / k) as u32).clamp(1, h));
            let crop = imageops::crop_imm(cover.image.as_ref(), (w - cw) / 2, (h - ch) / 2, cw, ch);
            imageops::resize(&*crop, width, height, imageops::FilterType::CatmullRom)
        }
        None => {
            let accent = [accent.r, accent.g, accent.b];
            let (light, dark) = (mix(accent, [255; 3], 0.35), mix(accent, [0; 3], 0.3));
            let reach = (width + height).saturating_sub(2).max(1) as f32;
            RgbaImage::from_fn(width, height, |x, y| {
                let [r, g, b] = mix(light, dark, (x + y) as f32 / reach);
                image::Rgba([r, g, b, 255])
            })
        }
    }
}

/// `image` rotated clockwise about its centre (bilinear, edges repeated: callers clip to the
/// inscribed circle).
fn turned(image: &RgbaImage, angle: f32) -> RgbaImage {
    let (w, h) = image.dimensions();
    let (cx, cy) = ((w as f32 - 1.0) / 2.0, (h as f32 - 1.0) / 2.0);
    let (sin, cos) = angle.sin_cos();
    RgbaImage::from_fn(w, h, |x, y| {
        let (dx, dy) = (x as f32 - cx, y as f32 - cy);
        let sx = (cx + dx * cos + dy * sin).clamp(0.0, w as f32 - 1.0);
        let sy = (cy - dx * sin + dy * cos).clamp(0.0, h as f32 - 1.0);
        let (x0, y0) = (sx as u32, sy as u32);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
        let p = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| image.get_pixel(x, y).0);
        image::Rgba(std::array::from_fn(|i| {
            let top = f32::from(p[0][i]) * (1.0 - fx) + f32::from(p[1][i]) * fx;
            let bottom = f32::from(p[2][i]) * (1.0 - fx) + f32::from(p[3][i]) * fx;
            (top * (1.0 - fy) + bottom * fy).round() as u8
        }))
    })
}

/// The bare record: black with five grooves and two reflections. The label goes on top.
pub fn vinyl_pixels(side: u32) -> RgbaImage {
    let radius = side as f32 / 2.0;
    RgbaImage::from_fn(side, side, |x, y| {
        let (dx, dy) = (x as f32 + 0.5 - radius, y as f32 + 0.5 - radius);
        let distance = (dx * dx + dy * dy).sqrt();
        let edge = (radius - distance + 0.5).clamp(0.0, 1.0);
        let t = (distance / radius).min(1.0);
        let mut color = mix([0x2B, 0x2B, 0x2E], [0x0D, 0x0D, 0x0F], t);
        // Grooves at 92, 84, 76, 68 and 60 % of the radius.
        let line = (radius / 72.0).clamp(0.6, 1.2);
        for k in [0.92, 0.84, 0.76, 0.68, 0.60] {
            let cover = (1.0 - (distance - radius * k).abs() / line).max(0.0);
            color = mix(color, [255; 3], 0.07 * cover);
        }
        let degrees = dy.atan2(dx).to_degrees().rem_euclid(360.0);
        if (200.0..245.0).contains(&degrees) {
            color = mix(color, [255; 3], 0.10);
        } else if (20.0..65.0).contains(&degrees) {
            color = mix(color, [255; 3], 0.06);
        }
        image::Rgba([color[0], color[1], color[2], (edge * 255.0) as u8])
    })
}

fn erfc(x: f32) -> f32 {
    // Abramowitz and Stegun 7.1.26.
    let t = 1.0 / (1.0 + 0.3275911 * x.abs());
    let poly = t * (0.254_829_6 + t * (-0.284_496_72 + t * (1.421_413_8 + t * (-1.453_152 + t * 1.061_405_4))));
    let y = poly * (-x * x).exp();
    if x >= 0.0 { y } else { 2.0 - y }
}

/// Blurred ellipses of `accent` over a transparent `width` × `height` px box; `scale` turns the
/// blobs' logical px into image px.
pub fn glow_pixels(accent: Rgba, blobs: &[Blob], width: u32, height: u32, scale: f32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        let (px, py) = ((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
        let mut alpha = 0.0f32;
        for blob in blobs {
            let (rx, ry) = (blob.w / 2.0, blob.h / 2.0);
            let (dx, dy) = (px - blob.x - rx, py - blob.y - ry);
            // Distance to the ellipse edge along the ray from its centre.
            let r = ((dx / rx).powi(2) + (dy / ry).powi(2)).sqrt();
            let length = (dx * dx + dy * dy).sqrt();
            let outside = if r > 0.0 { length * (1.0 - 1.0 / r) } else { -rx.min(ry) };
            // A blur radius is twice the Gaussian's standard deviation.
            let a = blob.opacity * 0.5 * erfc(outside / (blob.blur / 2.0 * std::f32::consts::SQRT_2));
            alpha += a * (1.0 - alpha);
        }
        // A little noise-free rounding keeps wide gradients smooth enough.
        image::Rgba([accent.r, accent.g, accent.b, (alpha * 255.0).round() as u8])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quarter_turn_moves_the_left_edge_to_the_top() {
        let mut image = RgbaImage::from_pixel(5, 5, image::Rgba([0, 0, 0, 255]));
        image.put_pixel(0, 2, image::Rgba([255, 0, 0, 255]));
        let out = turned(&image, std::f32::consts::FRAC_PI_2);
        assert!(out.get_pixel(2, 0).0[0] > 250);
        assert!(out.get_pixel(0, 2).0[0] < 5);
    }

    #[test]
    fn glows_fade_out_of_their_ellipse() {
        let accent = Rgba { r: 200, g: 0, b: 0, a: 255 };
        let blob = Blob { x: 20.0, y: 20.0, w: 60.0, h: 40.0, blur: 10.0, opacity: 0.5 };
        let image = glow_pixels(accent, &[blob], 100, 100, 1.0);
        assert!(image.get_pixel(50, 40).0[3] > 120);
        assert!((image.get_pixel(80, 40).0[3] as i32 - 64).abs() < 12);
        assert_eq!(image.get_pixel(99, 99).0[3], 0);
    }
}

//! Pictures (service logos, game icons and banners, picked images) drawn at their exact device size.
//!
//! GPUI uploads an image at its own size and the D3D11 renderer samples it bilinearly from a
//! texture without mipmaps, so a picture shrunk more than about 2× skips source pixels and its
//! edges turn jagged (a 128 px game icon drawn at 18 px); an SVG given to `img` is rasterised at
//! twice its own size, whatever box and display scale it is drawn at. Here a picture is resampled
//! (an SVG rasterised) once per device size, off the main thread, so GPUI draws it 1:1.
//! Resampling runs on premultiplied colour, so transparent edges keep their colour instead of
//! fringing dark. Nothing runs per frame: a drawn size is a hash lookup.

use std::{collections::HashMap, path::Path, sync::Arc};

use image::{Frame, ImageBuffer, Rgba, RgbaImage, imageops};
use zuno_shell::gpui::{
    AnyWindowHandle, App, DevicePixels, Global, ImageCacheError, ImageSource, Pixels, RenderImage, SharedString, Size,
    SvgRenderer, SvgSize, Window, size,
};

/// Larger boxes are drawn from a picture of this many device px at most.
const MAX_SIDE: u32 = 4096;

/// How a picture fills its box, as the `img`'s `ObjectFit` it is given with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fit {
    /// The whole picture inside the box.
    Contain,
    /// The box covered; the overflow is cropped when drawn.
    Cover,
}

#[derive(Clone)]
enum Bytes {
    Embedded(&'static [u8]),
    File(Arc<Path>),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    id: SharedString,
    width: u32,
    height: u32,
    fit: Fit,
}

enum Entry {
    /// Being baked; the windows to repaint when it is ready.
    Pending(Vec<AnyWindowHandle>),
    Ready(Arc<RenderImage>),
    Failed,
}

#[derive(Default)]
struct Pictures {
    entries: HashMap<Key, Entry>,
}

impl Global for Pictures {}

/// A picture embedded in `zuno.exe` (`id` names it, such as its asset path), for a box of `size`
/// logical px.
pub fn embedded(id: impl Into<SharedString>, bytes: &'static [u8], size: Size<Pixels>, fit: Fit) -> ImageSource {
    source(id.into(), Bytes::Embedded(bytes), size, fit)
}

/// A picture file, for a box of `size` logical px.
pub fn file(path: &Path, size: Size<Pixels>, fit: Fit) -> ImageSource {
    source(path.to_string_lossy().into_owned().into(), Bytes::File(path.into()), size, fit)
}

fn source(id: SharedString, bytes: Bytes, size: Size<Pixels>, fit: Fit) -> ImageSource {
    ImageSource::Custom(Arc::new(move |window, cx| load(&id, &bytes, size, fit, window, cx)))
}

fn load(
    id: &SharedString,
    bytes: &Bytes,
    size: Size<Pixels>,
    fit: Fit,
    window: &mut Window,
    cx: &mut App,
) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
    let scale = window.scale_factor();
    let device = |v: Pixels| ((f32::from(v) * scale).round().max(1.0) as u32).min(MAX_SIDE);
    let key = Key { id: id.clone(), width: device(size.width), height: device(size.height), fit };
    let here = window.window_handle();
    let pictures = cx.default_global::<Pictures>();
    match pictures.entries.get_mut(&key) {
        Some(Entry::Ready(image)) => return Some(Ok(image.clone())),
        Some(Entry::Failed) => return Some(Err(ImageCacheError::Asset(id.clone()))),
        Some(Entry::Pending(waiting)) => {
            if !waiting.contains(&here) {
                waiting.push(here);
            }
            return None;
        }
        None => {}
    }
    pictures.entries.insert(key.clone(), Entry::Pending(vec![here]));

    let bytes = bytes.clone();
    let svg = cx.svg_renderer();
    let (width, height) = (key.width, key.height);
    let task = cx.background_executor().spawn(async move {
        let data = match &bytes {
            Bytes::Embedded(data) => std::borrow::Cow::Borrowed(*data),
            Bytes::File(path) => std::borrow::Cow::Owned(std::fs::read(path).ok()?),
        };
        bake(&data, (width, height), fit, &svg)
    });
    cx.spawn(async move |cx| {
        let baked = task.await;
        cx.update(|cx| {
            let entry = baked.map_or(Entry::Failed, Entry::Ready);
            let Some(Entry::Pending(waiting)) = cx.default_global::<Pictures>().entries.insert(key, entry) else {
                return;
            };
            for window in waiting {
                let _ = window.update(cx, |_, window, _| window.refresh());
            }
        });
    })
    .detach();
    None
}

/// The picture in `data` (any decodable image, else an SVG) for a `width` × `height` device px
/// box, in GPUI's BGRA.
fn bake(data: &[u8], (width, height): (u32, u32), fit: Fit, svg: &SvgRenderer) -> Option<Arc<RenderImage>> {
    if image::guess_format(data).is_err() {
        return rasterize(data, (width, height), fit, svg);
    }
    let source = image::load_from_memory(data).ok()?.into_rgba8();
    let target = fitted((source.width(), source.height()), (width, height), fit);
    let mut pixels = resample(&source, target);
    for p in pixels.pixels_mut() {
        p.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
}

/// Rasterises an SVG straight at its device size inside (or over) the box.
fn rasterize(data: &[u8], (width, height): (u32, u32), fit: Fit, svg: &SvgRenderer) -> Option<Arc<RenderImage>> {
    let tree = svg.parse_svg(data).ok()?;
    let px = |w: u32, h: u32| size(DevicePixels(w as i32), DevicePixels(h as i32));
    // A first pass at the box's width tells the drawing's aspect ratio.
    let first = svg.render_parsed(&tree, SvgSize::Size(px(width, height))).ok()?;
    let drawn = first.size(0);
    let own = (u32::try_from(drawn.width.0).ok()?, u32::try_from(drawn.height.0).ok()?);
    let target = fitted(own, (width, height), fit);
    if target == own {
        return Some(first);
    }
    svg.render_parsed(&tree, SvgSize::ExactSize(px(target.0, target.1))).ok()
}

/// The size a `source`-sized picture is drawn at in a `bounds` box.
fn fitted((sw, sh): (u32, u32), (bw, bh): (u32, u32), fit: Fit) -> (u32, u32) {
    let (sw, sh) = (sw.max(1) as f32, sh.max(1) as f32);
    let (sx, sy) = (bw as f32 / sw, bh as f32 / sh);
    let scale = match fit {
        Fit::Contain => sx.min(sy),
        Fit::Cover => sx.max(sy),
    };
    let side = |v: f32| ((v * scale).round() as u32).clamp(1, MAX_SIDE);
    (side(sw), side(sh))
}

/// Catmull-Rom resampling on premultiplied colour: a fully transparent pixel's colour never
/// bleeds into its visible neighbours.
fn resample(source: &RgbaImage, (width, height): (u32, u32)) -> RgbaImage {
    if source.dimensions() == (width, height) {
        return source.clone();
    }
    let premultiplied: ImageBuffer<Rgba<f32>, Vec<f32>> =
        ImageBuffer::from_fn(source.width(), source.height(), |x, y| {
            let [r, g, b, a] = source.get_pixel(x, y).0.map(|v| f32::from(v) / 255.0);
            Rgba([r * a, g * a, b * a, a])
        });
    let scaled = imageops::resize(&premultiplied, width, height, imageops::FilterType::CatmullRom);
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    RgbaImage::from_fn(width, height, |x, y| {
        let [r, g, b, a] = scaled.get_pixel(x, y).0;
        let a = a.clamp(0.0, 1.0);
        if a <= 0.0 {
            return Rgba([0, 0, 0, 0]);
        }
        Rgba([byte(r / a), byte(g / a), byte(b / a), byte(a)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_fit_inside_or_over_the_box() {
        assert_eq!(fitted((128, 128), (36, 36), Fit::Cover), (36, 36));
        assert_eq!(fitted((520, 224), (520, 224), Fit::Cover), (520, 224));
        // A banner in a 48 × 32 thumbnail: as tall as the box, cropped at the sides when drawn.
        assert_eq!(fitted((520, 224), (72, 48), Fit::Cover), (111, 48));
        assert_eq!(fitted((24, 12), (30, 30), Fit::Contain), (30, 15));
        assert_eq!(fitted((0, 0), (8, 8), Fit::Contain), (8, 8));
    }

    #[test]
    fn shrinking_keeps_every_source_pixel_and_no_dark_fringe() {
        // White on the left half, fully transparent black on the right.
        let source = RgbaImage::from_fn(128, 128, |x, _| if x < 64 { Rgba([255; 4]) } else { Rgba([0; 4]) });
        let small = resample(&source, (18, 18));
        assert_eq!(small.dimensions(), (18, 18));
        for x in 0..18 {
            let [r, g, b, a] = small.get_pixel(x, 9).0;
            if a > 0 {
                assert!(r > 250 && g > 250 && b > 250, "column {x} fringes: {r} {g} {b} {a}");
            }
        }
        // The edge is a soft ramp, not a hard step.
        let alphas: Vec<u8> = (0..18).map(|x| small.get_pixel(x, 9).0[3]).collect();
        assert!(alphas.iter().any(|&a| a > 0 && a < 255), "{alphas:?}");
    }

    #[test]
    fn an_svg_is_rasterised_at_the_box_size() {
        let svg = SvgRenderer::new(Arc::new(()));
        let mark =
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 12"><rect width="24" height="12"/></svg>"#;
        let image = bake(mark, (30, 30), Fit::Contain, &svg).unwrap();
        assert_eq!(image.size(0), size(DevicePixels(30), DevicePixels(15)));
        let image = bake(mark, (30, 30), Fit::Cover, &svg).unwrap();
        assert_eq!(image.size(0), size(DevicePixels(60), DevicePixels(30)));
    }

    #[test]
    fn a_raster_is_resampled_to_the_box_in_bgra() {
        let mut png = Vec::new();
        RgbaImage::from_pixel(128, 128, Rgba([255, 0, 0, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let svg = SvgRenderer::new(Arc::new(()));
        let image = bake(&png, (45, 45), Fit::Cover, &svg).unwrap();
        assert_eq!(image.size(0), size(DevicePixels(45), DevicePixels(45)));
        assert_eq!(&image.as_bytes(0).unwrap()[..4], &[0, 0, 255, 255]);
    }
}

//! Pictures (service logos, game icons and banners, picked images) drawn at their exact device size.
//!
//! GPUI uploads an image at its own size and the D3D11 renderer samples it bilinearly from a
//! texture without mipmaps, so a picture shrunk more than about 2× skips source pixels and its
//! edges turn jagged (a 128 px game icon drawn at 18 px); an SVG given to `img` is rasterised at
//! twice its own size, whatever box and display scale it is drawn at. Here a picture is resampled
//! (an SVG rasterised) once per device size, off the main thread, so GPUI draws it 1:1.
//! Resampling runs on premultiplied colour, so transparent edges keep their colour instead of
//! fringing dark. Nothing runs per frame: a drawn size is a hash lookup.
//!
//! A picture can also be cut to a circle or a rounded square with an antialiased edge ([`Dress`]):
//! app icons inside widgets take the shape their slot calls for, and a GPUI `rounded` box would
//! only clip them to a rectangle. An icon with its own shape keeps its transparency; only a bare
//! glyph gets an opaque plate.

use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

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

/// The edge a picture is cut to.
#[derive(Clone, Copy, Debug, PartialEq)]
// Each variant is drawn by some of the widgets' features.
#[cfg_attr(
    not(all(feature = "agent-usage", feature = "agents", feature = "discord", feature = "open-apps")),
    allow(dead_code)
)]
pub enum Shape {
    /// The picture's own edge.
    Plain,
    Circle,
    /// A rounded square with this corner radius, in logical px.
    Rounded(Pixels),
    /// Keeps a filled picture's own edge; cuts only the opaque plate of a bare glyph to a rounded
    /// square with this corner radius, in logical px.
    PlateRounded(Pixels),
}

/// A picture's shape, and the opaque colour (`0xRRGGBB`) under it when it is a bare glyph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dress {
    pub shape: Shape,
    pub plate: Option<u32>,
}

impl Dress {
    pub const PLAIN: Dress = Dress { shape: Shape::Plain, plate: None };
}

/// [`Shape`] in device px, hashable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Cut {
    Plain,
    Circle,
    Rounded(u32),
    PlateRounded(u32),
}

#[derive(Clone)]
pub enum Bytes {
    Embedded(&'static [u8]),
    /// The first of these files that can be read.
    Files(Arc<[std::path::PathBuf]>),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    id: SharedString,
    width: u32,
    height: u32,
    fit: Fit,
    cut: Cut,
    plate: Option<u32>,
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

/// How long an answer of [`is_file`] stands.
const CHECKED_FOR: Duration = Duration::from_secs(60);

/// Whether `path` is a file, asked to the disk at most once a minute: drawing asks on every frame.
pub fn is_file(path: &Path) -> bool {
    thread_local! {
        static SEEN: RefCell<HashMap<PathBuf, (bool, Instant)>> = RefCell::default();
    }
    SEEN.with_borrow_mut(|seen| {
        if let Some((found, _)) = seen.get(path).filter(|(_, at)| at.elapsed() < CHECKED_FOR) {
            return *found;
        }
        let found = path.is_file();
        seen.insert(path.to_path_buf(), (found, Instant::now()));
        found
    })
}

/// A picture embedded in `zuno.exe` (`id` names it, such as its asset path), for a box of `size`
/// logical px.
pub fn embedded(id: impl Into<SharedString>, bytes: &'static [u8], size: Size<Pixels>, fit: Fit) -> ImageSource {
    source(id.into(), Bytes::Embedded(bytes), size, fit)
}

/// A picture file, for a box of `size` logical px.
pub fn file(path: &Path, size: Size<Pixels>, fit: Fit) -> ImageSource {
    file_shaped(path, size, fit, Shape::Plain)
}

/// A picture file cut to `shape` (circle or rounded square), for a box of `size` logical px.
pub fn file_shaped(path: &Path, size: Size<Pixels>, fit: Fit, shape: Shape) -> ImageSource {
    file_dressed(path, size, fit, Dress { shape, plate: None })
}

/// A picture file dressed with `dress` (shape and optional bare-glyph plate), for a box of `size`
/// logical px.
pub fn file_dressed(path: &Path, size: Size<Pixels>, fit: Fit, dress: Dress) -> ImageSource {
    let id: SharedString = path.to_string_lossy().into_owned().into();
    let bytes = Bytes::Files(Arc::new([path.to_path_buf()]));
    ImageSource::Custom(Arc::new(move |window, cx| load(&id, &bytes, size, fit, dress, window, cx)))
}

/// A file with a caller-owned cache identity. The caller may evict all of its sizes together.
pub fn scoped_file(id: SharedString, path: &Path, size: Size<Pixels>, fit: Fit) -> ImageSource {
    source(id, Bytes::Files(Arc::new([path.to_path_buf()])), size, fit)
}

/// An installed app's icon by its catalog stem, in its version for `theme`'s background. A bare
/// glyph gets a rounded plate in the theme's solid card colour.
pub fn catalog(stem: &str, side: Pixels, theme: &zuno_ui::Theme) -> ImageSource {
    let dark = theme.is_dark();
    let stem = stem.to_string();
    let id: SharedString = format!("catalog:{stem}:{dark}").into();
    let dress = plated(side, theme);
    ImageSource::Custom(Arc::new(move |window, cx| {
        use zuno_core::catalog::cache::IconScheme::{Dark, Light};
        let cache = crate::state::Store::of(cx).cache();
        let order = if dark { [Dark, Light] } else { [Light, Dark] };
        let files: Arc<[std::path::PathBuf]> = Arc::new(order.map(|scheme| cache.icon_path(&stem, 64, scheme)));
        load(&id, &Bytes::Files(files), Size { width: side, height: side }, Fit::Contain, dress, window, cx)
    }))
}

/// How an app's icon is dressed: filled icons keep their own edge, bare glyphs get a plate.
pub fn plated(side: Pixels, theme: &zuno_ui::Theme) -> Dress {
    let c = theme.tokens().colors.card_solid;
    let plate = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
    let radius = theme.px(theme.corners((f32::from(side) / theme.tokens().ui_scale / 4.0).round()));
    Dress { shape: Shape::PlateRounded(radius), plate: Some(plate) }
}

pub fn evict(id: &SharedString, cx: &mut App) {
    if cx.has_global::<Pictures>() {
        cx.global_mut::<Pictures>().entries.retain(|key, _| &key.id != id);
    }
}

fn source(id: SharedString, bytes: Bytes, size: Size<Pixels>, fit: Fit) -> ImageSource {
    ImageSource::Custom(Arc::new(move |window, cx| load(&id, &bytes, size, fit, Dress::PLAIN, window, cx)))
}

/// The picture for an `ImageSource::Custom` loader: baked in the background on first use, then
/// served from the cache. `None` while it bakes; the waiting windows are refreshed when it is ready.
pub fn load(
    id: &SharedString,
    bytes: &Bytes,
    size: Size<Pixels>,
    fit: Fit,
    dress: Dress,
    window: &mut Window,
    cx: &mut App,
) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
    let scale = window.scale_factor();
    let device = |v: Pixels| ((f32::from(v) * scale).round().max(1.0) as u32).min(MAX_SIDE);
    let cut = match dress.shape {
        Shape::Plain => Cut::Plain,
        Shape::Circle => Cut::Circle,
        Shape::Rounded(radius) => Cut::Rounded((f32::from(radius) * scale).round().max(0.0) as u32),
        Shape::PlateRounded(radius) => Cut::PlateRounded((f32::from(radius) * scale).round().max(0.0) as u32),
    };
    let key =
        Key { id: id.clone(), width: device(size.width), height: device(size.height), fit, cut, plate: dress.plate };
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
    let (width, height, plate) = (key.width, key.height, key.plate);
    let task = cx.background_executor().spawn(async move {
        let data = match &bytes {
            Bytes::Embedded(data) => std::borrow::Cow::Borrowed(*data),
            Bytes::Files(paths) => std::borrow::Cow::Owned(paths.iter().find_map(|p| std::fs::read(p).ok())?),
        };
        let image = bake(&data, (width, height), fit, &svg)?;
        if cut == Cut::Plain && plate.is_none() { Some(image) } else { dressed(&image, (width, height), cut, plate) }
    });
    cx.spawn(async move |cx| {
        let baked = task.await;
        cx.update(|cx| {
            let entry = baked.map_or(Entry::Failed, Entry::Ready);
            let pictures = cx.default_global::<Pictures>();
            let Some(Entry::Pending(waiting)) = pictures.entries.get_mut(&key) else {
                return;
            };
            let waiting = std::mem::take(waiting);
            pictures.entries.insert(key, entry);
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

/// `image` (BGRA) centred in a `width` × `height` box and cut to `cut` with an antialiased edge
/// (each pixel keeps the share of it inside the shape). A picture with its own background or shape
/// (a filled square, a disc with transparent corners) keeps its transparency; a bare glyph is drawn
/// smaller over `plate`.
fn dressed(image: &RenderImage, (width, height): (u32, u32), cut: Cut, plate: Option<u32>) -> Option<Arc<RenderImage>> {
    let drawn = image.size(0);
    let (iw, ih) = (u32::try_from(drawn.width.0).ok()?, u32::try_from(drawn.height.0).ok()?);
    let mut source = RgbaImage::from_raw(iw, ih, image.as_bytes(0)?.to_vec())?;
    let glyph = filled(&source) < GLYPH_FILL;
    let plate = plate.filter(|_| glyph);
    if plate.is_some() {
        // A bare glyph would touch the cut: drawn smaller on the plate instead.
        let side = |v: u32| ((v as f32 * GLYPH_SCALE).round() as u32).max(1);
        source = resample(&source, (side(iw), side(ih)));
    }
    let (iw, ih) = source.dimensions();
    let (ox, oy) = ((i64::from(iw) - i64::from(width)) / 2, (i64::from(ih) - i64::from(height)) / 2);
    let radius = match cut {
        Cut::Plain => 0.0,
        Cut::Circle => width.min(height) as f32 / 2.0,
        Cut::Rounded(r) => (r as f32).min(width.min(height) as f32 / 2.0),
        Cut::PlateRounded(r) if plate.is_some() => (r as f32).min(width.min(height) as f32 / 2.0),
        Cut::PlateRounded(_) => 0.0,
    };
    if plate.is_none() && radius == 0.0 && (iw, ih) == (width, height) {
        return Some(Arc::new(RenderImage::new([Frame::new(source)])));
    }
    // BGRA, like the picture.
    let plate = plate.map(|c| [c & 0xFF, (c >> 8) & 0xFF, (c >> 16) & 0xFF].map(|v| v as f32));
    let pixels = RgbaImage::from_fn(width, height, |x, y| {
        let (sx, sy) = (i64::from(x) + ox, i64::from(y) + oy);
        let inside = (0..i64::from(iw)).contains(&sx) && (0..i64::from(ih)).contains(&sy);
        let mut p = if inside { source.get_pixel(sx as u32, sy as u32).0 } else { [0; 4] };
        if let Some(plate) = plate {
            let a = f32::from(p[3]) / 255.0;
            for i in 0..3 {
                p[i] = (f32::from(p[i]) * a + plate[i] * (1.0 - a)).round() as u8;
            }
            p[3] = 255;
        }
        let cover = coverage((x, y), (width, height), radius);
        p[3] = (f32::from(p[3]) * cover).round() as u8;
        Rgba(p)
    });
    Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
}

/// A dressed picture covering less of its box than this is a bare glyph (a disc covers 79 %)...
const GLYPH_FILL: f32 = 0.6;
/// ...drawn at this share of the box, like the bundled brand icons.
const GLYPH_SCALE: f32 = 0.62;

/// The share of `image` that is opaque.
fn filled(image: &RgbaImage) -> f32 {
    let alpha: u64 = image.pixels().map(|p| u64::from(p.0[3])).sum();
    alpha as f32 / (255.0 * (image.width() * image.height()).max(1) as f32)
}

/// How much of pixel (`x`, `y`) lies inside a `width` × `height` rounded rectangle of corner
/// `radius`, from its signed distance to the edge (a one-pixel ramp).
fn coverage((x, y): (u32, u32), (width, height): (u32, u32), radius: f32) -> f32 {
    let (hw, hh) = (width as f32 / 2.0, height as f32 / 2.0);
    let (px, py) = ((x as f32 + 0.5 - hw).abs(), (y as f32 + 0.5 - hh).abs());
    let (qx, qy) = (px - (hw - radius), py - (hh - radius));
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    let distance = outside + qx.max(qy).min(0.0) - radius;
    (0.5 - distance).clamp(0.0, 1.0)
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
    fn a_dressed_picture_is_cut_with_a_soft_edge_over_its_plate() {
        // A transparent 20 × 20 picture on a white plate, cut to a circle.
        let clear = RenderImage::new([Frame::new(RgbaImage::new(20, 20))]);
        let image = dressed(&clear, (20, 20), Cut::Circle, Some(0xFFFFFF)).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        let alpha = |x: usize, y: usize| bytes[(y * 20 + x) * 4 + 3];
        assert_eq!(alpha(10, 10), 255);
        assert_eq!(&bytes[(10 * 20 + 10) * 4..][..3], &[255, 255, 255]);
        assert_eq!(alpha(0, 0), 0, "corners are outside the circle");
        let edge: Vec<u8> = (0..20).map(|x| alpha(x, 3)).collect();
        assert!(edge.iter().any(|&a| a > 0 && a < 255), "{edge:?}");
        // A rounded square keeps its straight sides whole.
        let image = dressed(&clear, (20, 20), Cut::Rounded(4), Some(0)).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        assert_eq!(bytes[(10 * 20) * 4 + 3], 255);
        assert_eq!(bytes[3], 0);
    }

    #[test]
    fn a_bare_glyph_is_drawn_smaller_on_the_plate() {
        // A thin ring touching the box's edge covers little of it.
        let ring = RgbaImage::from_fn(40, 40, |x, y| {
            let d = ((x as f32 - 19.5).powi(2) + (y as f32 - 19.5).powi(2)).sqrt();
            if (17.0..20.0).contains(&d) { Rgba([0, 0, 0, 255]) } else { Rgba([0; 4]) }
        });
        let image = dressed(&RenderImage::new([Frame::new(ring)]), (40, 40), Cut::Circle, Some(0xFFFFFF)).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        // The ring's left edge moved in: the pixel it covered is the plate now.
        assert_eq!(&bytes[(20 * 40 + 1) * 4..][..3], &[255, 255, 255]);
    }

    #[test]
    fn an_icon_with_its_own_shape_keeps_its_transparency() {
        // A blue disc with transparent corners in a rounded-square slot: no plate behind it.
        let disc = RgbaImage::from_fn(40, 40, |x, y| {
            let d = ((x as f32 - 19.5).powi(2) + (y as f32 - 19.5).powi(2)).sqrt();
            if d < 20.0 { Rgba([255, 0, 0, 255]) } else { Rgba([0; 4]) }
        });
        let image = dressed(&RenderImage::new([Frame::new(disc)]), (40, 40), Cut::Rounded(8), Some(0xFFFFFF)).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        let pixel = |x: usize, y: usize| &bytes[(y * 40 + x) * 4..][..4];
        assert_eq!(pixel(3, 3)[3], 0, "the corner stays transparent");
        assert_eq!(pixel(20, 20), &[255, 0, 0, 255]);
    }

    #[test]
    fn plate_rounded_keeps_filled_icons_borderless_and_uncut() {
        // A filled square (like Windows Terminal) keeps its crisp corners with no plate.
        let square = RgbaImage::from_pixel(20, 20, Rgba([10, 20, 30, 255]));
        let image =
            dressed(&RenderImage::new([Frame::new(square)]), (20, 20), Cut::PlateRounded(5), Some(0xFFFFFF)).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        let pixel = |x: usize, y: usize| &bytes[(y * 20 + x) * 4..][..4];
        assert_eq!(pixel(0, 0), &[10, 20, 30, 255], "filled square corners stay intact");
        assert_eq!(pixel(19, 19), &[10, 20, 30, 255]);

        // A filled disc (~79 % fill) keeps its own transparency with no plate behind it.
        let disc = RgbaImage::from_fn(40, 40, |x, y| {
            let d = ((x as f32 - 19.5).powi(2) + (y as f32 - 19.5).powi(2)).sqrt();
            if d < 20.0 { Rgba([200, 100, 50, 255]) } else { Rgba([0; 4]) }
        });
        let image =
            dressed(&RenderImage::new([Frame::new(disc)]), (40, 40), Cut::PlateRounded(8), Some(0xFFFFFF)).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        let pixel = |x: usize, y: usize| &bytes[(y * 40 + x) * 4..][..4];
        assert_eq!(pixel(3, 3)[3], 0, "filled disc corners stay transparent");
        assert_eq!(pixel(20, 20), &[200, 100, 50, 255]);
    }

    #[test]
    fn plate_rounded_gives_sparse_silhouette_an_opaque_rounded_plate() {
        // A sparse silhouette (< 60 % fill): a thin vertical bar down the middle.
        let glyph =
            RgbaImage::from_fn(20, 20, |x, _| if (9..=10).contains(&x) { Rgba([0, 0, 0, 255]) } else { Rgba([0; 4]) });
        let image =
            dressed(&RenderImage::new([Frame::new(glyph)]), (20, 20), Cut::PlateRounded(5), Some(0x1A2B3C)).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        let pixel = |x: usize, y: usize| &bytes[(y * 20 + x) * 4..][..4];
        // Plate is opaque BGRA (0x3C, 0x2B, 0x1A, 255) on straight sides and background interior.
        assert_eq!(pixel(10, 0), &[0x3C, 0x2B, 0x1A, 255], "glyph scaled inside opaque plate");
        assert_eq!(pixel(4, 10), &[0x3C, 0x2B, 0x1A, 255]);
        // Rounded corners are cut out with a soft antialiased edge.
        assert_eq!(pixel(0, 0)[3], 0, "plate corner is rounded off");
        let corner_alphas: Vec<u8> = (0..6).map(|x| pixel(x, 1)[3]).collect();
        assert!(corner_alphas.iter().any(|&a| a > 0 && a < 255), "{corner_alphas:?}");
        // Center holds the glyph over the plate.
        assert!(pixel(10, 10)[0] < 0x3C && pixel(10, 10)[3] == 255);
    }

    #[test]
    fn a_larger_picture_is_cropped_to_the_middle_of_the_box() {
        let wide =
            RgbaImage::from_fn(30, 10, |x, _| if (10..20).contains(&x) { Rgba([1, 2, 3, 255]) } else { Rgba([0; 4]) });
        let image = dressed(&RenderImage::new([Frame::new(wide)]), (10, 10), Cut::Plain, None).unwrap();
        assert_eq!(&image.as_bytes(0).unwrap()[..4], &[1, 2, 3, 255]);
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

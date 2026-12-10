//! Caches of the baked images ([`super::bake`]), keyed by everything that changes their pixels
//! (colour, size, device scale, icon file, track). Filled on first use while rendering; cleared
//! when the theme, the scale, the catalog or the track changes.

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use image::RgbaImage;
use zuno_core::{
    catalog::CatalogCache,
    tokens::{Rgba, Scheme, Shadow},
};
use zuno_shell::gpui::RenderImage;

use super::{Artwork, bake};

/// A baked drop shadow and its margin in device px.
type BakedShadow = (Arc<RenderImage>, u32);

#[derive(Default)]
pub struct Images {
    glows: HashMap<([u8; 4], u32, u32), Arc<RenderImage>>,
    /// Per icon stem, device size and hover: the shadow image and its margin in device px.
    shadows: HashMap<(String, u32, bool), Option<BakedShadow>>,
    art: Option<((u32, u32), Arc<RenderImage>)>,
    art_glow: Option<((u32, u32, u32), Arc<RenderImage>)>,
}

impl Images {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Everything baked at a device scale.
    pub fn clear_scaled(&mut self) {
        self.clear();
    }

    pub fn clear_icons(&mut self) {
        self.shadows.clear();
    }

    pub fn clear_artwork(&mut self) {
        self.art = None;
        self.art_glow = None;
    }

    /// The ambient glow behind a hovered control, `width` × `height` device px.
    pub fn glow(&mut self, color: Rgba, width: u32, height: u32) -> Arc<RenderImage> {
        self.glows
            .entry(([color.r, color.g, color.b, color.a], width, height))
            .or_insert_with(|| bake::radial_glow(color, width, height))
            .clone()
    }

    /// Drop shadows of the catalog icon `stem` drawn `size` device px wide. `None` when the icon
    /// file cannot be read (the icon then floats without a shadow).
    pub fn icon_shadow(
        &mut self,
        stem: &str,
        scheme: Scheme,
        size: u32,
        hover: bool,
        shadows: &[Shadow],
        scale: f32,
    ) -> Option<(Arc<RenderImage>, u32)> {
        self.shadows
            .entry((stem.to_string(), size, hover))
            .or_insert_with(|| {
                let icon = load_icon(stem, scheme, size)?;
                Some(bake::icon_shadow(&icon, size, shadows, scale))
            })
            .clone()
    }

    /// The artwork as a `size` device px square (cover crop), sharp at its drawn size.
    pub fn artwork(&mut self, art: &Artwork, size: u32) -> Arc<RenderImage> {
        let key = (art.generation, size);
        if let Some((k, image)) = &self.art
            && *k == key
        {
            return image.clone();
        }
        let image = cover(&art.image, size);
        let mut bgra = image;
        for p in bgra.pixels_mut() {
            p.0.swap(0, 2);
        }
        let image = Arc::new(RenderImage::new([image::Frame::new(bgra)]));
        self.art = Some((key, image.clone()));
        image
    }

    /// The media well's blurred artwork glow, `width` × `height` CSS px at `scale`.
    pub fn artwork_glow(
        &mut self,
        art: &Artwork,
        opacity: f32,
        width: f32,
        height: f32,
        scale: f32,
    ) -> Arc<RenderImage> {
        let key = (art.generation, (width * scale).round() as u32, (opacity * 1000.0) as u32 ^ (scale * 100.0) as u32);
        if let Some((k, image)) = &self.art_glow
            && *k == key
        {
            return image.clone();
        }
        let image = bake::artwork_glow(&art.image, opacity, width, height, 8.0, scale);
        self.art_glow = Some((key, image.clone()));
        image
    }
}

fn icons_dir() -> Option<PathBuf> {
    CatalogCache::default_dir().map(|dir| CatalogCache::new(dir).icons_dir())
}

/// The cached icon file the dock draws (`-light` falls back to the plain file, as the asset
/// source does).
fn load_icon(stem: &str, scheme: Scheme, size: u32) -> Option<RgbaImage> {
    let dir = icons_dir()?;
    let px = if size > 32 { 64 } else { 32 };
    let file = scheme.app_icon_file(stem, px);
    let plain = format!("{stem}-{px}.png");
    [file, plain].iter().find_map(|f| image::open(dir.join(f)).ok()).map(|i| i.into_rgba8())
}

/// `size` × `size` cover crop of `image` (CSS `object-fit: cover`).
pub(crate) fn cover(image: &RgbaImage, size: u32) -> RgbaImage {
    let (w, h) = (image.width().max(1), image.height().max(1));
    let side = w.min(h);
    let cropped = image::imageops::crop_imm(image, (w - side) / 2, (h - side) / 2, side, side).to_image();
    image::imageops::resize(&cropped, size.max(1), size.max(1), image::imageops::FilterType::CatmullRom)
}

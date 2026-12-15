//! Icon extraction to 32/64 px PNG. Store apps use the package's own logo assets, picked the way
//! Start picks them: `altform-unplated` (light glyph) for dark backgrounds and, when the package
//! ships it, `altform-lightunplated` (dark glyph) for light ones, written as a `-light` sibling
//! file. Everything else comes from `IShellItemImageFactory`, exactly as Explorer renders it.
//! Shell bitmaps carry straight (non-premultiplied) alpha.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject,
            GetDIBits, GetObjectW, HBITMAP, HGDIOBJ,
        },
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY},
    },
    core::PCWSTR,
};

use super::{
    cache::{CatalogCache, ICON_SIZES, IconScheme, icon_stem},
    model::{AppKind, CatalogApp},
};

/// Worker cap: each worker is its own STA with shell state, and 4 already scales well.
const MAX_WORKERS: usize = 4;

pub(crate) struct Rgba {
    pub(crate) w: u32,
    pub(crate) h: u32,
    /// Straight RGBA.
    pub(crate) px: Vec<u8>,
}

/// Extracts icons for `apps[indexes]` and sets `icon` on each success.
pub fn extract_all(cache: &CatalogCache, apps: &mut [CatalogApp], indexes: &[usize]) {
    if indexes.is_empty() {
        return;
    }
    let _ = std::fs::create_dir_all(cache.icons_dir());
    let next = AtomicUsize::new(0);
    let results = std::sync::Mutex::new(Vec::<(usize, String)>::new());
    let shared: &[CatalogApp] = apps;
    std::thread::scope(|scope| {
        for _ in 0..MAX_WORKERS.min(indexes.len()) {
            scope.spawn(|| {
                // SAFETY: balanced with CoUninitialize at the end of this worker.
                let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
                loop {
                    let slot = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&index) = indexes.get(slot) else { break };
                    if let Some(stem) = extract_one(cache, &shared[index]) {
                        results.lock().unwrap_or_else(|e| e.into_inner()).push((index, stem));
                    }
                }
                if initialized {
                    unsafe { CoUninitialize() };
                }
            });
        }
    });
    for (index, stem) in results.into_inner().unwrap_or_default() {
        apps[index].icon = Some(stem);
    }
}

/// Writes both sizes; `None` unless both succeeded, so a cached stem always has a full pair.
/// The light-scheme variant is written only when the package ships one.
fn extract_one(cache: &CatalogCache, app: &CatalogApp) -> Option<String> {
    let stem = icon_stem(app);
    let assets = (app.kind == AppKind::Store).then(|| store_logo_assets(app)).flatten().unwrap_or_default();
    for size in ICON_SIZES {
        let from_package = best_asset(&assets, &[AssetVariant::Dark, AssetVariant::Plain], size)
            .and_then(|p| decode_png(&p))
            .map(|img| fit(img, size));
        let image = from_package.or_else(|| shell_icon(&app.shell_path, size))?;
        write_png(&cache.icon_path(&stem, size, IconScheme::Dark), &image).ok()?;
        let light = best_asset(&assets, &[AssetVariant::Light], size).and_then(|p| decode_png(&p));
        if let Some(light) = light {
            write_png(&cache.icon_path(&stem, size, IconScheme::Light), &fit(light, size)).ok()?;
        }
    }
    Some(stem)
}

pub(crate) fn shell_icon(shell_path: &str, size: u32) -> Option<Rgba> {
    let wide: Vec<u16> = shell_path.encode_utf16().chain(std::iter::once(0)).collect();
    let factory: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.ok()?;
    let bitmap = unsafe { factory.GetImage(SIZE { cx: size as i32, cy: size as i32 }, SIIGBF_ICONONLY) }.ok()?;
    let image = hbitmap_to_rgba(bitmap);
    unsafe {
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
    }
    image.map(|i| fit(i, size))
}

pub(crate) fn hbitmap_to_rgba(bitmap: HBITMAP) -> Option<Rgba> {
    unsafe {
        let mut info = BITMAP::default();
        if GetObjectW(HGDIOBJ(bitmap.0), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut _)) == 0 {
            return None;
        }
        let (w, h) = (info.bmWidth as u32, info.bmHeight as u32);
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(dc, bitmap, 0, h, Some(px.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        if lines == 0 {
            return None;
        }
        // Legacy icons without an alpha channel come back all-zero: treat them as opaque.
        let (pixels, _) = px.as_chunks_mut::<4>();
        let any_alpha = pixels.iter().any(|p| p[3] != 0);
        for p in pixels {
            p.swap(0, 2);
            if !any_alpha {
                p[3] = 255;
            }
        }
        Some(Rgba { w, h, px })
    }
}

pub(crate) fn fit(image: Rgba, size: u32) -> Rgba {
    if image.w == size && image.h == size { image } else { resize(&image, size, size) }
}

/// Separable triangle-filter resize in premultiplied space (area-averaging when shrinking).
pub(crate) fn resize(src: &Rgba, dw: u32, dh: u32) -> Rgba {
    fn weights(sn: u32, dn: u32) -> Vec<Vec<(usize, f32)>> {
        let scale = sn as f32 / dn as f32;
        let support = scale.max(1.0);
        (0..dn)
            .map(|i| {
                let center = (i as f32 + 0.5) * scale;
                let lo = (center - support).floor().max(0.0) as usize;
                let hi = ((center + support).ceil() as usize).min(sn as usize);
                let mut ws: Vec<(usize, f32)> = (lo..hi)
                    .map(|j| (j, (1.0 - ((j as f32 + 0.5 - center) / support).abs()).max(0.0)))
                    .filter(|&(_, w)| w > 0.0)
                    .collect();
                let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
                if sum > 0.0 {
                    ws.iter_mut().for_each(|(_, w)| *w /= sum);
                } else {
                    ws = vec![((center as usize).min(sn as usize - 1), 1.0)];
                }
                ws
            })
            .collect()
    }
    let (sw, sh, dw_u, dh_u) = (src.w as usize, src.h as usize, dw as usize, dh as usize);
    let mut premul = vec![0f32; sw * sh * 4];
    for (i, p) in src.px.as_chunks::<4>().0.iter().enumerate() {
        let a = f32::from(p[3]) / 255.0;
        premul[i * 4] = f32::from(p[0]) * a;
        premul[i * 4 + 1] = f32::from(p[1]) * a;
        premul[i * 4 + 2] = f32::from(p[2]) * a;
        premul[i * 4 + 3] = a * 255.0;
    }
    let (wx, wy) = (weights(src.w, dw), weights(src.h, dh));
    let mut horizontal = vec![0f32; dw_u * sh * 4];
    for y in 0..sh {
        for (x, ws) in wx.iter().enumerate() {
            for c in 0..4 {
                horizontal[(y * dw_u + x) * 4 + c] = ws.iter().map(|&(j, w)| premul[(y * sw + j) * 4 + c] * w).sum();
            }
        }
    }
    let mut px = vec![0u8; dw_u * dh_u * 4];
    for (y, ws) in wy.iter().enumerate() {
        for x in 0..dw_u {
            let mut v = [0f32; 4];
            for (c, slot) in v.iter_mut().enumerate() {
                *slot = ws.iter().map(|&(j, w)| horizontal[(j * dw_u + x) * 4 + c] * w).sum();
            }
            let a = v[3] / 255.0;
            let o = (y * dw_u + x) * 4;
            for c in 0..3 {
                px[o + c] = if a > 0.0 { (v[c] / a).round().clamp(0.0, 255.0) as u8 } else { 0 };
            }
            px[o + 3] = v[3].round().clamp(0.0, 255.0) as u8;
        }
    }
    Rgba { w: dw, h: dh, px }
}

fn decode_png(path: &Path) -> Option<Rgba> {
    let mut decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let data = &buf[..info.buffer_size()];
    let px = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data.as_chunks::<3>().0.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => {
            data.as_chunks::<2>().0.iter().flat_map(|c| [c[0], c[0], c[0], c[1]]).collect()
        }
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some(Rgba { w: info.width, h: info.height, px })
}

pub(crate) fn write_png(path: &Path, image: &Rgba) -> std::io::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, image.w, image.h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&image.px)?;
    Ok(())
}

/// What a logo asset is meant for, from its resource qualifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AssetVariant {
    /// `altform-unplated`: light glyph, drawn by Start on dark backgrounds.
    Dark,
    /// `altform-lightunplated` (or unplated with `theme-light`): dark glyph for light backgrounds.
    Light,
    /// No `altform`: the asset Start draws on the tile plate.
    Plain,
}

type LogoAsset = (AssetVariant, u32, PathBuf);

/// Every usable size of the app's `Square44x44Logo` (contrast assets are skipped).
fn store_logo_assets(app: &CatalogApp) -> Option<Vec<LogoAsset>> {
    let install = Path::new(app.install_location.as_deref()?);
    let app_id = app.target.aumid.as_deref()?.split_once('!')?.1;
    let manifest = std::fs::read_to_string(install.join("AppxManifest.xml")).ok()?;
    let logo = manifest_logo(&manifest, app_id)?.replace('/', "\\");
    let base = install.join(&logo);
    let dir = base.parent()?;
    let stem = base.file_stem()?.to_string_lossy().to_lowercase();
    let ext = base.extension()?.to_string_lossy().to_lowercase();
    let assets = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let lower = entry.file_name().to_string_lossy().to_lowercase();
            let qualifiers = lower.strip_prefix(&format!("{stem}."))?.strip_suffix(&format!(".{ext}"))?.to_owned();
            classify_asset(&qualifiers).map(|(variant, size)| (variant, size, entry.path()))
        })
        .collect();
    Some(assets)
}

/// The first variant in `order` that has any asset; of it, the smallest size >= `want`, else the
/// largest.
fn best_asset(assets: &[LogoAsset], order: &[AssetVariant], want: u32) -> Option<PathBuf> {
    order.iter().find_map(|&variant| {
        let mut sizes: Vec<&LogoAsset> = assets.iter().filter(|a| a.0 == variant).collect();
        sizes.sort_by_key(|a| a.1);
        sizes.iter().find(|a| a.1 >= want).or(sizes.last()).map(|a| a.2.clone())
    })
}

fn manifest_logo(manifest: &str, app_id: &str) -> Option<String> {
    let doc = roxmltree::Document::parse(manifest).ok()?;
    doc.descendants()
        .filter(|n| n.tag_name().name() == "Application" && n.attribute("Id") == Some(app_id))
        .flat_map(|n| n.descendants())
        .find_map(|n| (n.tag_name().name() == "VisualElements").then(|| n.attribute("Square44x44Logo")).flatten())
        .map(String::from)
}

/// Variant and pixel size of an asset qualifier set such as `targetsize-48_altform-unplated`.
/// `None` for high-contrast assets and for anything without a size.
fn classify_asset(qualifiers: &str) -> Option<(AssetVariant, u32)> {
    let tokens: Vec<&str> = qualifiers.split('_').collect();
    if tokens.iter().any(|t| t.starts_with("contrast-")) {
        return None;
    }
    let has = |token: &str| tokens.contains(&token);
    let variant = if has("altform-lightunplated") || (has("altform-unplated") && has("theme-light")) {
        AssetVariant::Light
    } else if has("altform-unplated") {
        AssetVariant::Dark
    } else if tokens.iter().any(|t| t.starts_with("altform-") || t.starts_with("theme-")) {
        return None;
    } else {
        AssetVariant::Plain
    };
    let number = |prefix: &str| tokens.iter().find_map(|t| t.strip_prefix(prefix)).and_then(|s| s.parse::<u32>().ok());
    let size = number("targetsize-").or_else(|| number("scale-").map(|s| 44 * s / 100))?;
    Some((variant, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_assets_like_start() {
        use AssetVariant::*;
        assert_eq!(classify_asset("targetsize-48_altform-unplated"), Some((Dark, 48)));
        assert_eq!(classify_asset("altform-unplated_targetsize-256"), Some((Dark, 256)));
        assert_eq!(classify_asset("scale-200_altform-unplated"), Some((Dark, 88)));
        assert_eq!(classify_asset("altform-unplated_theme-dark_targetsize-48"), Some((Dark, 48)));
        assert_eq!(classify_asset("targetsize-48_altform-lightunplated"), Some((Light, 48)));
        assert_eq!(classify_asset("altform-unplated_theme-light_targetsize-48"), Some((Light, 48)));
        assert_eq!(classify_asset("targetsize-48"), Some((Plain, 48)));
        assert_eq!(classify_asset("scale-100"), Some((Plain, 44)));
        assert_eq!(classify_asset("targetsize-48_altform-unplated_contrast-white"), None);
        assert_eq!(classify_asset("targetsize-48_theme-light"), None);
        assert_eq!(classify_asset("altform-unplated"), None);
    }

    #[test]
    fn prefers_the_scheme_variant_then_falls_back() {
        use AssetVariant::*;
        let assets: Vec<LogoAsset> = vec![
            (Plain, 32, "p32".into()),
            (Dark, 24, "d24".into()),
            (Dark, 48, "d48".into()),
            (Light, 256, "l256".into()),
        ];
        assert_eq!(best_asset(&assets, &[Dark, Plain], 32), Some("d48".into()));
        assert_eq!(best_asset(&assets, &[Dark, Plain], 64), Some("d48".into()));
        assert_eq!(best_asset(&assets, &[Light], 32), Some("l256".into()));
        let plain_only: Vec<LogoAsset> = vec![(Plain, 32, "p32".into())];
        assert_eq!(best_asset(&plain_only, &[Dark, Plain], 32), Some("p32".into()));
        assert_eq!(best_asset(&plain_only, &[Light], 32), None);
    }

    #[test]
    fn reads_the_logo_of_the_matching_application() {
        let manifest = r#"<Package xmlns:uap="u"><Applications>
            <Application Id="One"><uap:VisualElements Square44x44Logo="Assets\One.png"/></Application>
            <Application Id="App"><uap:VisualElements Square44x44Logo="Assets/App.png"/></Application>
        </Applications></Package>"#;
        assert_eq!(manifest_logo(manifest, "App").as_deref(), Some("Assets/App.png"));
        assert_eq!(manifest_logo(manifest, "Missing"), None);
    }

    #[test]
    fn resize_keeps_alpha_and_size() {
        let src = Rgba { w: 4, h: 4, px: [255, 0, 0, 255].repeat(16) };
        let out = resize(&src, 2, 2);
        assert_eq!((out.w, out.h, out.px.len()), (2, 2, 16));
        assert!(out.px.as_chunks::<4>().0.iter().all(|p| *p == [255, 0, 0, 255]));
    }
}

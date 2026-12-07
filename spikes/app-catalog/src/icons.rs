//! Icon extraction to PNG (32 and 64 px).
//!
//! Store apps: prefer the package's `altform-unplated` assets (transparent, no tile plate).
//! Everything else (and Store apps without unplated assets): `IShellItemImageFactory`, which
//! returns the icon exactly as Explorer renders it (including the tile plate for plated Store logos).
use crate::model::{App, Kind};
use crate::sys::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY};

pub const SIZES: [u32; 2] = [32, 64];

pub struct Rgba {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>, // straight (non-premultiplied) RGBA
}

#[derive(Default)]
pub struct IconStats {
    pub straight_evidence_px: AtomicUsize,
    pub semi_transparent_px: AtomicUsize,
    pub all_zero_alpha_images: AtomicUsize,
}
pub static STATS: IconStats = IconStats {
    straight_evidence_px: AtomicUsize::new(0),
    semi_transparent_px: AtomicUsize::new(0),
    all_zero_alpha_images: AtomicUsize::new(0),
};

/// Shell bitmaps are 32bpp BGRA. Set by experiment (see FINDINGS.md); overridable for testing.
fn shell_is_premultiplied() -> bool {
    std::env::var("SPIKE_PREMULT").map_or(false, |v| v == "1")
}

fn hbitmap_to_rgba(hbm: windows::Win32::Graphics::Gdi::HBITMAP) -> Option<Rgba> {
    unsafe {
        let mut bm = BITMAP::default();
        if GetObjectW(HGDIOBJ(hbm.0), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) == 0 {
            return None;
        }
        let (w, h) = (bm.bmWidth as u32, bm.bmHeight as u32);
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(dc, hbm, 0, h, Some(px.as_mut_ptr() as *mut _), &mut bmi, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        if lines == 0 {
            return None;
        }
        let premult = shell_is_premultiplied();
        let any_alpha = px.chunks_exact(4).any(|p| p[3] != 0);
        if !any_alpha {
            // Legacy icon without alpha channel: treat as opaque.
            STATS.all_zero_alpha_images.fetch_add(1, Ordering::Relaxed);
        }
        for p in px.chunks_exact_mut(4) {
            let (b, g, r, a) = (p[0], p[1], p[2], if any_alpha { p[3] } else { 255 });
            if a > 0 && a < 255 {
                STATS.semi_transparent_px.fetch_add(1, Ordering::Relaxed);
                if r > a || g > a || b > a {
                    STATS.straight_evidence_px.fetch_add(1, Ordering::Relaxed);
                }
            }
            let un = |c: u8| if premult && a > 0 && a < 255 { ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 } else { c };
            p[0] = un(r);
            p[1] = un(g);
            p[2] = un(b);
            p[3] = a;
        }
        Some(Rgba { w, h, px })
    }
}

fn shell_icon(shell_path: &str, size: u32) -> Option<Rgba> {
    let w = wide(shell_path);
    let factory: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(pcwstr(&w), None) }.ok()?;
    let hbm = unsafe { factory.GetImage(SIZE { cx: size as i32, cy: size as i32 }, SIIGBF_ICONONLY) }.ok()?;
    let img = hbitmap_to_rgba(hbm);
    unsafe { let _ = DeleteObject(HGDIOBJ(hbm.0)); }
    img.map(|i| fit(i, size))
}

/// Resample to exactly `size`x`size` when the shell returned another size.
fn fit(img: Rgba, size: u32) -> Rgba {
    if img.w == size && img.h == size { img } else { resize(&img, size, size) }
}

/// Separable triangle-filter resize on premultiplied floats (area-averaging when downscaling).
pub fn resize(src: &Rgba, dw: u32, dh: u32) -> Rgba {
    fn weights(sn: u32, dn: u32) -> Vec<Vec<(usize, f32)>> {
        let scale = sn as f32 / dn as f32;
        let support = scale.max(1.0);
        (0..dn)
            .map(|i| {
                let center = (i as f32 + 0.5) * scale;
                let lo = ((center - support).floor().max(0.0)) as usize;
                let hi = ((center + support).ceil() as usize).min(sn as usize);
                let mut ws: Vec<(usize, f32)> = (lo..hi)
                    .map(|j| (j, (1.0 - ((j as f32 + 0.5 - center) / support).abs()).max(0.0)))
                    .filter(|&(_, w)| w > 0.0)
                    .collect();
                let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
                if sum > 0.0 {
                    ws.iter_mut().for_each(|(_, w)| *w /= sum);
                } else {
                    ws = vec![(((center as usize).min(sn as usize - 1)), 1.0)];
                }
                ws
            })
            .collect()
    }
    let (sw, sh) = (src.w as usize, src.h as usize);
    let mut pm = vec![0f32; sw * sh * 4];
    for (i, p) in src.px.chunks_exact(4).enumerate() {
        let a = p[3] as f32 / 255.0;
        pm[i * 4] = p[0] as f32 * a;
        pm[i * 4 + 1] = p[1] as f32 * a;
        pm[i * 4 + 2] = p[2] as f32 * a;
        pm[i * 4 + 3] = a * 255.0;
    }
    let (wx, wy) = (weights(src.w, dw), weights(src.h, dh));
    let mut tmp = vec![0f32; dw as usize * sh * 4];
    for y in 0..sh {
        for (x, ws) in wx.iter().enumerate() {
            for c in 0..4 {
                tmp[(y * dw as usize + x) * 4 + c] = ws.iter().map(|&(j, w)| pm[(y * sw + j) * 4 + c] * w).sum();
            }
        }
    }
    let mut px = vec![0u8; (dw * dh * 4) as usize];
    for (y, ws) in wy.iter().enumerate() {
        for x in 0..dw as usize {
            let mut v = [0f32; 4];
            for c in 0..4 {
                v[c] = ws.iter().map(|&(j, w)| tmp[(j * dw as usize + x) * 4 + c] * w).sum();
            }
            let a = v[3] / 255.0;
            let o = (y * dw as usize + x) * 4;
            for c in 0..3 {
                px[o + c] = if a > 0.0 { (v[c] / a).round().clamp(0.0, 255.0) as u8 } else { 0 };
            }
            px[o + 3] = v[3].round().clamp(0.0, 255.0) as u8;
        }
    }
    Rgba { w: dw, h: dh, px }
}

fn decode_png(path: &Path) -> Option<Rgba> {
    let mut dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let px = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => buf[..info.buffer_size()].chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf[..info.buffer_size()].chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        png::ColorType::Grayscale => buf[..info.buffer_size()].iter().flat_map(|&g| [g, g, g, 255]).collect(),
        _ => return None,
    };
    Some(Rgba { w: info.width, h: info.height, px })
}

fn write_png(path: &Path, img: &Rgba) -> std::io::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut enc = png::Encoder::new(file, img.w, img.h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&img.px)?;
    Ok(())
}

/// Largest unplated PNG asset of the Store app's 44x44 logo, if the package ships one.
fn store_unplated_asset(app: &App, want: u32) -> Option<PathBuf> {
    let install = Path::new(app.install_location.as_deref()?);
    let aumid = app.target.aumid.as_deref()?;
    let app_id = aumid.split_once('!')?.1;
    let manifest = std::fs::read_to_string(install.join("AppxManifest.xml")).ok()?;
    let doc = roxmltree::Document::parse(&manifest).ok()?;
    let logo = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "Application" && n.attribute("Id") == Some(app_id))
        .flat_map(|n| n.descendants())
        .find_map(|n| (n.tag_name().name() == "VisualElements").then(|| n.attribute("Square44x44Logo")).flatten())?
        .replace('/', "\\");
    let base = install.join(&logo);
    let dir = base.parent()?;
    let stem = base.file_stem()?.to_string_lossy().into_owned();
    let ext = base.extension()?.to_string_lossy().to_lowercase();
    let mut best: Option<(u32, PathBuf)> = None;
    let mut cands: Vec<(u32, PathBuf)> = Vec::new();
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let lower = name.to_lowercase();
        let Some(rest) = lower.strip_prefix(&format!("{}.", stem.to_lowercase())) else { continue };
        let Some(quals) = rest.strip_suffix(&format!(".{ext}")) else { continue };
        let q: Vec<&str> = quals.split('_').collect();
        if !q.iter().any(|t| t.starts_with("altform-") && t.contains("unplated")) || q.iter().any(|t| t.starts_with("contrast-") || *t == "theme-dark") {
            continue;
        }
        // altform-lightunplated is the dark-glyph variant for light backgrounds; rank it below plain unplated.
        let light = q.iter().any(|t| t.contains("lightunplated"));
        let size = q.iter().find_map(|t| t.strip_prefix("targetsize-")).and_then(|s| s.parse::<u32>().ok());
        let size = size.or_else(|| q.iter().find_map(|t| t.strip_prefix("scale-")).and_then(|s| s.parse::<u32>().ok()).map(|s| 44 * s / 100));
        if let Some(sz) = size {
            if !light {
                cands.push((sz, e.path()));
            }
        }
    }
    cands.sort_by_key(|c| c.0);
    // Smallest asset >= wanted size, else the largest one below it.
    if let Some(c) = cands.iter().find(|c| c.0 >= want) {
        best = Some(c.clone());
    } else if let Some(c) = cands.last() {
        best = Some(c.clone());
    }
    best.map(|b| b.1)
}

fn slug(app: &App) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in app.id.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    let name: String = app.name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    format!("{}-{:08x}", name.trim_matches('-'), h as u32)
}

pub struct Extracted {
    pub icon32: Option<String>,
    pub icon64: Option<String>,
    pub source: &'static str,
}

pub fn extract_one(app: &App, out: &Path) -> Extracted {
    let slug = slug(app);
    let mut rels: [Option<String>; 2] = [None, None];
    let mut source = "none";
    for (i, &size) in SIZES.iter().enumerate() {
        let mut img = None;
        if app.kind == Kind::Store {
            if let Some(path) = store_unplated_asset(app, size) {
                if let Some(src) = decode_png(&path) {
                    img = Some(fit(src, size));
                    source = "store-unplated";
                }
            }
        }
        if img.is_none() {
            img = shell_icon(&app.shell_path, size);
            if img.is_some() {
                source = "shell";
            }
        }
        if let Some(img) = img {
            let rel = format!("icons/{slug}-{size}.png");
            if write_png(&out.join(&rel), &img).is_ok() {
                rels[i] = Some(rel);
            }
        }
    }
    let [icon32, icon64] = rels;
    Extracted { icon32, icon64, source }
}

/// Extracts icons for every app with `threads` workers; returns total wall time.
pub fn extract_all(apps: &mut [App], out: &Path, threads: usize) -> std::time::Duration {
    std::fs::create_dir_all(out.join("icons")).expect("create icons dir");
    let t0 = std::time::Instant::now();
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<Extracted>>> = Mutex::new((0..apps.len()).map(|_| None).collect());
    let shared: &[App] = apps;
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            s.spawn(|| {
                init_sta();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= shared.len() {
                        break;
                    }
                    let r = extract_one(&shared[i], out);
                    results.lock().unwrap()[i] = Some(r);
                }
            });
        }
    });
    let elapsed = t0.elapsed();
    for (app, r) in apps.iter_mut().zip(results.into_inner().unwrap()) {
        if let Some(r) = r {
            app.icon32 = r.icon32;
            app.icon64 = r.icon64;
            app.icon_source = Some(r.source);
        }
    }
    elapsed
}

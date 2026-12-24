//! Cached Task Manager-style process icon extraction for Open apps.
//!
//! Runs exclusively on a lazy STA worker thread (`COINIT_APARTMENTTHREADED`) so shell COM calls
//! never touch the UI thread or the MTA sampler thread, and parks on `mpsc::Receiver::recv` with
//! zero idle CPU when no uncached processes are queued.
//!
//! Extracted 64 px PNGs live in `%LOCALAPPDATA%\Zuno\process-icons` — separate from the catalog's
//! `icons/` folder so `CatalogCache::prune_icons` never deletes them.

use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::{Instant, UNIX_EPOCH},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
            DeleteObject, HDC, HGDIOBJ, SelectObject,
        },
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::{
            Shell::ExtractIconExW,
            WindowsAndMessaging::{
                DI_NORMAL, DestroyIcon, DrawIconEx, GCLP_HICON, GCLP_HICONSM, GetClassLongPtrW, HICON, ICON_BIG,
                ICON_SMALL, ICON_SMALL2, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_GETICON,
            },
        },
    },
    core::PCWSTR,
};

use crate::catalog::{
    cache::CatalogCache,
    icons::{Rgba, fit, shell_icon, write_png},
    model::SHELL_PREFIX,
};

const ICON_SIZE: u32 = 64;
const MAX_CACHE_FILES: usize = 250;
const WM_GETICON_TIMEOUT_MS: u32 = 50;
const BATCH_CAP: usize = 16;

#[derive(Clone, Debug)]
pub(crate) struct IconRequest {
    pub cache_key: String,
    pub exe_path: String,
    pub aumid: Option<String>,
    pub hwnd: Option<isize>,
}

/// Resolved process-icon paths shared across sampler restarts without keeping any worker alive.
#[derive(Clone, Default)]
pub struct SharedIconCache {
    resolved: Arc<Mutex<HashMap<String, Option<PathBuf>>>>,
}

impl SharedIconCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&self) {
        self.resolved.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    pub(crate) fn get(&self, cache_key: &str) -> Option<Option<PathBuf>> {
        self.resolved.lock().unwrap_or_else(|e| e.into_inner()).get(cache_key).cloned()
    }

    #[cfg(test)]
    pub(crate) fn insert(&self, cache_key: String, path: Option<PathBuf>) {
        self.resolved.lock().unwrap_or_else(|e| e.into_inner()).insert(cache_key, path);
    }
}

/// Process icon cache shared between the MTA sampler and a lazy STA worker thread.
pub(crate) struct IconCache {
    dir: Option<PathBuf>,
    shared: SharedIconCache,
    /// Keys currently queued on this sampler's worker; kept per-instance so dropping a sampler
    /// mid-extraction never leaves a key permanently stuck for the next sampler.
    pending: HashSet<String>,
    tx: Option<mpsc::Sender<IconRequest>>,
    on_ready: Arc<dyn Fn() + Send + Sync>,
}

impl IconCache {
    pub fn new(dir: Option<PathBuf>, shared: SharedIconCache, on_ready: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self { dir, shared, pending: HashSet::new(), tx: None, on_ready }
    }

    /// `%LOCALAPPDATA%\Zuno\process-icons`.
    pub fn default_dir() -> Option<PathBuf> {
        CatalogCache::default_dir().map(|dir| dir.join("process-icons"))
    }

    /// Returns the cached icon path if already resolved, or queues extraction once per key.
    pub fn resolve(&mut self, request: IconRequest) -> Option<PathBuf> {
        let dir = self.dir.as_ref()?;
        if request.cache_key.is_empty()
            || (request.exe_path.is_empty() && request.aumid.is_none() && request.hwnd.is_none())
        {
            return None;
        }
        if let Some(resolved) = self.shared.get(&request.cache_key) {
            self.pending.remove(&request.cache_key);
            return resolved;
        }
        if !self.pending.insert(request.cache_key.clone()) {
            return None;
        }
        let tx = self
            .tx
            .get_or_insert_with(|| spawn_worker(dir.clone(), self.shared.resolved.clone(), self.on_ready.clone()));
        let _ = tx.send(request);
        None
    }

    /// Non-blocking lookup of an already resolved entry (used when patching a cached snapshot).
    pub fn get(&self, cache_key: &str) -> Option<PathBuf> {
        self.shared.get(cache_key).flatten()
    }
}

fn spawn_worker(
    dir: PathBuf,
    resolved: Arc<Mutex<HashMap<String, Option<PathBuf>>>>,
    on_ready: Arc<dyn Fn() + Send + Sync>,
) -> mpsc::Sender<IconRequest> {
    let (tx, rx) = mpsc::channel::<IconRequest>();
    let thread = std::thread::Builder::new().name("zuno-process-icons".into()).spawn(move || {
        // SAFETY: paired with `CoUninitialize` before the worker exits.
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let _ = fs::create_dir_all(&dir);
        prune_cache(&dir, MAX_CACHE_FILES);

        while let Ok(first) = rx.recv() {
            let mut batch = Vec::with_capacity(BATCH_CAP);
            batch.push(first);
            while batch.len() < BATCH_CAP {
                match rx.try_recv() {
                    Ok(req) => batch.push(req),
                    Err(_) => break,
                }
            }
            let mut any_resolved = false;
            for req in batch {
                let result = extract_cached(&dir, &req);
                if result.is_some() {
                    any_resolved = true;
                }
                let mut map = resolved.lock().unwrap_or_else(|e| e.into_inner());
                map.insert(req.cache_key, result);
            }
            if any_resolved {
                on_ready();
            }
        }

        if com {
            unsafe { CoUninitialize() };
        }
    });
    if let Err(e) = thread {
        eprintln!("process icon worker not started: {e}");
    }
    tx
}

fn extract_cached(dir: &Path, req: &IconRequest) -> Option<PathBuf> {
    let meta = (!req.exe_path.is_empty()).then(|| file_meta(&req.exe_path)).flatten();
    let stem = cache_stem(&req.cache_key, meta);
    let target = dir.join(format!("{stem}.png"));
    if target.is_file() {
        return Some(target);
    }
    let image = extract_cascade(req)?;
    let image = fit(image, ICON_SIZE);
    write_png_atomic(&target, &image).ok()?;
    Some(target)
}

/// Resolution cascade:
/// 1. Packaged AUMID via `IShellItemImageFactory` on `shell:AppsFolder\<aumid>`.
/// 2. Executable embedded icon, guarded by `ExtractIconExW(..., -1, ...) > 0` so iconless
///    binaries (`svchost.exe`, `node.exe`, `conhost.exe`) never produce the generic `.exe` icon.
/// 3. Window runtime `HICON` fallback (`SendMessageTimeoutW` 50 ms / `GetClassLongPtrW`) for
///    windowed apps hosted by an iconless runtime (Java, Python, etc.).
fn extract_cascade(req: &IconRequest) -> Option<Rgba> {
    if let Some(aumid) = req.aumid.as_deref().filter(|a| !a.is_empty())
        && let Some(image) = shell_icon(&format!("{SHELL_PREFIX}{aumid}"), ICON_SIZE)
    {
        return Some(image);
    }
    if !req.exe_path.is_empty() && embedded_icon_count(&req.exe_path) > 0 {
        if let Some(image) = shell_icon(&req.exe_path, ICON_SIZE) {
            return Some(image);
        }
        if let Some(image) = extract_exe_hicon(&req.exe_path, ICON_SIZE) {
            return Some(image);
        }
    }
    if let Some(raw_hwnd) = req.hwnd
        && let Some(image) = extract_window_hicon(raw_hwnd, ICON_SIZE)
    {
        return Some(image);
    }
    None
}

fn embedded_icon_count(exe_path: &str) -> u32 {
    let wide = wide_nul(exe_path);
    unsafe { ExtractIconExW(PCWSTR(wide.as_ptr()), -1, None, None, 0) }
}

fn extract_exe_hicon(exe_path: &str, size: u32) -> Option<Rgba> {
    let wide = wide_nul(exe_path);
    let mut large = HICON::default();
    let mut small = HICON::default();
    let count = unsafe { ExtractIconExW(PCWSTR(wide.as_ptr()), 0, Some(&mut large), Some(&mut small), 1) };
    if count == 0 {
        return None;
    }
    let chosen = if !large.is_invalid() { large } else { small };
    let result = (!chosen.is_invalid()).then(|| hicon_to_rgba(chosen, size)).flatten();
    // Handles returned by `ExtractIconExW` are owned by the caller.
    unsafe {
        if !large.is_invalid() {
            let _ = DestroyIcon(large);
        }
        if !small.is_invalid() {
            let _ = DestroyIcon(small);
        }
    }
    result
}

fn extract_window_hicon(raw_hwnd: isize, size: u32) -> Option<Rgba> {
    let hwnd = HWND(raw_hwnd as *mut c_void);
    let icon = send_get_icon(hwnd, ICON_BIG)
        .or_else(|| send_get_icon(hwnd, ICON_SMALL2))
        .or_else(|| send_get_icon(hwnd, ICON_SMALL))
        .or_else(|| class_icon(hwnd, GCLP_HICON))
        .or_else(|| class_icon(hwnd, GCLP_HICONSM))?;
    // `WM_GETICON` and `GetClassLongPtrW` return handles owned by the target window/class:
    // never call `DestroyIcon` on them.
    hicon_to_rgba(icon, size)
}

fn send_get_icon(hwnd: HWND, kind: u32) -> Option<HICON> {
    let mut result: usize = 0;
    let ok = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_GETICON,
            WPARAM(kind as usize),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            WM_GETICON_TIMEOUT_MS,
            Some(&mut result),
        )
    };
    (ok.0 != 0 && result != 0).then_some(HICON(result as *mut c_void))
}

fn class_icon(hwnd: HWND, index: windows::Win32::UI::WindowsAndMessaging::GET_CLASS_LONG_INDEX) -> Option<HICON> {
    let raw = unsafe { GetClassLongPtrW(hwnd, index) };
    (raw != 0).then_some(HICON(raw as *mut c_void))
}

fn hicon_to_rgba(hicon: HICON, size: u32) -> Option<Rgba> {
    let dc = unsafe { CreateCompatibleDC(None) };
    if dc.is_invalid() {
        return None;
    }
    let result = (|| {
        let black = draw_icon_on_dib(dc, hicon, size, 0x00)?;
        if black.as_chunks::<4>().0.iter().any(|p| p[3] != 0) {
            let px = bgra_to_straight_rgba(&black)?;
            return Some(Rgba { w: size, h: size, px });
        }
        // Legacy masked icons leave the alpha byte at 0: recover exact alpha against white.
        let white = draw_icon_on_dib(dc, hicon, size, 0xFF)?;
        let px = recover_legacy_alpha(&black, &white)?;
        Some(Rgba { w: size, h: size, px })
    })();
    unsafe {
        let _ = DeleteDC(dc);
    }
    result
}

fn draw_icon_on_dib(dc: HDC, hicon: HICON, size: u32, fill: u8) -> Option<Vec<u8>> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let dib = unsafe { CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
    if bits.is_null() {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(dib.0));
        }
        return None;
    }
    let len = (size * size * 4) as usize;
    unsafe {
        let buf = std::slice::from_raw_parts_mut(bits.cast::<u8>(), len);
        buf.fill(fill);
        let old = SelectObject(dc, HGDIOBJ(dib.0));
        let ok = DrawIconEx(dc, 0, 0, hicon, size as i32, size as i32, 0, None, DI_NORMAL).is_ok();
        SelectObject(dc, old);
        let out = ok.then(|| buf.to_vec());
        let _ = DeleteObject(HGDIOBJ(dib.0));
        out
    }
}

/// Converts 32-bit BGRA drawn onto a black DIB into straight RGBA.
fn bgra_to_straight_rgba(bgra: &[u8]) -> Option<Vec<u8>> {
    let pixels = bgra.as_chunks::<4>().0;
    if !pixels.iter().any(|p| p[3] != 0) {
        return None;
    }
    let premul = pixels.iter().all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
    let mut out = Vec::with_capacity(bgra.len());
    for p in pixels {
        let a = p[3];
        if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else if premul && a < 255 {
            let unpremul = |c: u8| ((u16::from(c) * 255 + u16::from(a) / 2) / u16::from(a)).min(255) as u8;
            out.extend_from_slice(&[unpremul(p[2]), unpremul(p[1]), unpremul(p[0]), a]);
        } else {
            out.extend_from_slice(&[p[2], p[1], p[0], a]);
        }
    }
    Some(out)
}

/// Recovers straight RGBA from a legacy icon rendered onto black and white DIBs.
fn recover_legacy_alpha(black_bgra: &[u8], white_bgra: &[u8]) -> Option<Vec<u8>> {
    if black_bgra.len() != white_bgra.len() {
        return None;
    }
    let mut out = Vec::with_capacity(black_bgra.len());
    let mut any_visible = false;
    for (b, w) in black_bgra.as_chunks::<4>().0.iter().zip(white_bgra.as_chunks::<4>().0) {
        let diff = w[0].saturating_sub(b[0]).max(w[1].saturating_sub(b[1])).max(w[2].saturating_sub(b[2]));
        let a = 255u8.saturating_sub(diff);
        if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            any_visible = true;
            let unpremul = |c: u8| ((u16::from(c) * 255 + u16::from(a) / 2) / u16::from(a)).min(255) as u8;
            out.extend_from_slice(&[unpremul(b[2]), unpremul(b[1]), unpremul(b[0]), a]);
        }
    }
    any_visible.then_some(out)
}

fn write_png_atomic(path: &Path, image: &Rgba) -> std::io::Result<()> {
    let stamp = Instant::now().elapsed().as_nanos();
    let tmp = path.with_extension(format!("tmp.{}.{stamp}", std::process::id()));
    if let Err(e) = write_png(&tmp, image) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(path);
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
    }
    Ok(())
}

fn file_meta(path: &str) -> Option<(u64, u64)> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    Some((meta.len(), mtime))
}

fn wide_nul(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(crate) fn cache_stem(key: &str, meta: Option<(u64, u64)>) -> String {
    let normalized = key.to_ascii_lowercase();
    let input = match meta {
        Some((size, mtime)) => format!("{normalized}|{size}|{mtime}"),
        None => normalized,
    };
    format!("{:016x}", fnv1a_64(&input))
}

fn fnv1a_64(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

/// Keeps at most `max_files` `.png` files in `dir`, removing the oldest first.
pub(crate) fn prune_cache(dir: &Path, max_files: usize) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut files: Vec<(u64, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
                return None;
            }
            let mtime = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            Some((mtime, path))
        })
        .collect();
    if files.len() <= max_files {
        return;
    }
    files.sort_by_key(|(mtime, _)| *mtime);
    for (_, path) in files.iter().take(files.len() - max_files) {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::TempDir;

    #[test]
    fn cache_stem_normalizes_case_and_changes_with_file_metadata() {
        let a = cache_stem(r"exe:C:\Program Files\App\App.exe", Some((1000, 500)));
        let b = cache_stem(r"exe:c:\program files\app\app.exe", Some((1000, 500)));
        let updated_size = cache_stem(r"exe:c:\program files\app\app.exe", Some((1001, 500)));
        let updated_time = cache_stem(r"exe:c:\program files\app\app.exe", Some((1000, 501)));
        assert_eq!(a, b);
        assert_ne!(a, updated_size);
        assert_ne!(a, updated_time);
        assert_eq!(a.len(), 16);
    }

    #[test]
    fn prune_cache_deletes_oldest_pngs_above_limit() {
        let tmp = TempDir::new("process-icons-prune");
        for i in 0..5 {
            fs::write(tmp.0.join(format!("icon-{i}.png")), b"png").unwrap();
        }
        fs::write(tmp.0.join("keep.txt"), b"note").unwrap();
        prune_cache(&tmp.0, 3);
        let pngs: Vec<_> = fs::read_dir(&tmp.0)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "png"))
            .collect();
        assert_eq!(pngs.len(), 3);
        assert!(tmp.0.join("keep.txt").exists());
    }

    #[test]
    fn legacy_alpha_recovers_transparent_and_opaque_pixels() {
        // Pixel 0: fully transparent (0 on black, 255 on white).
        // Pixel 1: opaque red in BGRA (B=0, G=0, R=255 on both black and white).
        let black = [0, 0, 0, 0, 0, 0, 255, 0];
        let white = [255, 255, 255, 255, 0, 0, 255, 0];
        let rgba = recover_legacy_alpha(&black, &white).unwrap();
        assert_eq!(rgba, [0, 0, 0, 0, 255, 0, 0, 255]);
    }

    #[test]
    fn bgra_conversion_unpremultiplies_and_rejects_blank() {
        assert_eq!(bgra_to_straight_rgba(&[0, 0, 0, 0]), None);
        // Premultiplied 50% red in BGRA: B=0, G=0, R=128, A=128 -> RGBA [255, 0, 0, 128].
        let rgba = bgra_to_straight_rgba(&[0, 0, 128, 128]).unwrap();
        assert_eq!(rgba, [255, 0, 0, 128]);
    }

    #[test]
    fn shared_icon_cache_preserves_hits_across_restarts_and_clears() {
        let tmp = TempDir::new("process-icons-shared");
        let shared = SharedIconCache::new();
        let icon_path = tmp.0.join("app.png");
        shared.insert(r"exe:c:\app.exe".into(), Some(icon_path.clone()));
        shared.insert(r"exe:c:\noicon.exe".into(), None);

        let mut first = IconCache::new(Some(tmp.0.clone()), shared.clone(), Arc::new(|| {}));
        assert_eq!(
            first.resolve(IconRequest {
                cache_key: r"exe:c:\app.exe".into(),
                exe_path: r"c:\app.exe".into(),
                aumid: None,
                hwnd: None,
            }),
            Some(icon_path.clone())
        );
        assert_eq!(
            first.resolve(IconRequest {
                cache_key: r"exe:c:\noicon.exe".into(),
                exe_path: r"c:\noicon.exe".into(),
                aumid: None,
                hwnd: None,
            }),
            None
        );
        assert!(first.tx.is_none(), "cache hits must not spawn the STA worker");
        drop(first);

        let mut restarted = IconCache::new(Some(tmp.0.clone()), shared.clone(), Arc::new(|| {}));
        assert_eq!(restarted.get(r"exe:c:\app.exe"), Some(icon_path.clone()));
        assert_eq!(
            restarted.resolve(IconRequest {
                cache_key: r"exe:c:\app.exe".into(),
                exe_path: r"c:\app.exe".into(),
                aumid: None,
                hwnd: None,
            }),
            Some(icon_path)
        );
        assert!(restarted.tx.is_none(), "restarted cache hits must not spawn the STA worker");

        shared.clear();
        assert_eq!(restarted.get(r"exe:c:\app.exe"), None);
        assert_eq!(shared.get(r"exe:c:\noicon.exe"), None);
    }
}

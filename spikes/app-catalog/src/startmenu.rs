//! Strategy B: Start Menu `.lnk` files (ProgramData + AppData) resolved with IShellLink,
//! plus Store apps from `PackageManager`.
use crate::model::{parent_dir, App, Kind, Target};
use crate::sys::*;
use std::path::{Path, PathBuf};
use windows::core::{Interface, HSTRING};
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink, SLGP_RAWPATH};

pub struct LnkScan {
    pub apps: Vec<App>,
    pub lnk_files: usize,
    pub unresolved: Vec<String>,
}

fn start_menu_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for var in ["ProgramData", "APPDATA"] {
        if let Ok(base) = std::env::var(var) {
            roots.push(Path::new(&base).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
    }
    roots
}

fn collect_lnk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            collect_lnk(&p, out);
        } else if p.extension().map_or(false, |x| x.eq_ignore_ascii_case("lnk")) {
            out.push(p);
        }
    }
}

struct Resolved {
    exe: Option<String>,
    args: Option<String>,
}

fn resolve(link: &IShellLinkW, lnk: &Path) -> Option<Resolved> {
    let w = wide(&lnk.to_string_lossy());
    let pf: IPersistFile = link.cast().ok()?;
    unsafe { pf.Load(pcwstr(&w), STGM_READ) }.ok()?;
    // No UI, no tracking/search: keeps resolution fast and silent.
    const FLAGS: u32 = 0x1 | 0x2 | 0x4 | 0x8000; // NO_UI | NOUPDATE | NOSEARCH | NOTRACK
    let _ = unsafe { link.Resolve(HWND::default(), FLAGS) };
    let mut buf = [0u16; 1024];
    let mut fd = WIN32_FIND_DATAW::default();
    let ok = unsafe { link.GetPath(&mut buf, &mut fd, SLGP_RAWPATH.0 as u32) }.is_ok();
    let raw = if ok { from_wide_buf(&buf) } else { String::new() };
    let mut abuf = [0u16; 2048];
    let args = unsafe { link.GetArguments(&mut abuf) }.ok().map(|_| from_wide_buf(&abuf)).filter(|a| !a.is_empty());
    let exe = (!raw.is_empty()).then(|| expand_env(&raw));
    Some(Resolved { exe, args })
}

pub fn scan_lnk() -> windows::core::Result<LnkScan> {
    let mut files = Vec::new();
    for root in start_menu_roots() {
        collect_lnk(&root, &mut files);
    }
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
    let mut apps = Vec::new();
    let mut unresolved = Vec::new();
    for lnk in &files {
        let name = lnk.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        match resolve(&link, lnk) {
            Some(r) if r.exe.is_some() => {
                let target = Target::from_link(r.exe, r.args, None);
                let mut a = App::new(name, Kind::Win32, target, lnk.to_string_lossy().into_owned(), "startmenu-lnk");
                a.install_location = a.target.exe.as_deref().and_then(parent_dir);
                apps.push(a);
            }
            _ => unresolved.push(lnk.to_string_lossy().into_owned()),
        }
    }
    Ok(LnkScan { apps, lnk_files: files.len(), unresolved })
}

/// Store apps through `PackageManager` + `Package.GetAppListEntries` (what Start shows).
pub fn scan_store() -> windows::core::Result<Vec<App>> {
    use windows::Management::Deployment::PackageManager;
    let pm = PackageManager::new()?;
    let packages = pm.FindPackagesByUserSecurityId(&HSTRING::new())?;
    let mut apps = Vec::new();
    for pkg in packages {
        if pkg.IsFramework().unwrap_or(false) || pkg.IsResourcePackage().unwrap_or(false) {
            continue;
        }
        let Ok(op) = pkg.GetAppListEntriesAsync() else { continue };
        let Ok(entries) = op.join() else { continue };
        let install = pkg.InstalledPath().ok().map(|p| hs(&p));
        for entry in entries {
            let Ok(aumid) = entry.AppUserModelId() else { continue };
            let aumid = hs(&aumid);
            let name = entry.DisplayInfo().and_then(|d| d.DisplayName()).map(|n| hs(&n)).unwrap_or_default();
            let target = Target { aumid: Some(aumid.clone()), ..Default::default() };
            let mut a = App::new(name, Kind::Store, target, format!("shell:AppsFolder\\{aumid}"), "packagemanager");
            a.install_location = install.clone();
            apps.push(a);
        }
    }
    Ok(apps)
}

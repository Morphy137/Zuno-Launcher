//! `shell:AppsFolder` scan: exactly the list Start renders, Win32 and Store in one pass.
//! Runs on its own STA thread; shell COM objects must never be touched from the UI thread.

use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_Arguments, PKEY_Link_TargetParsingPath},
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::Shell::{
            BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, KF_FLAG_DEFAULT,
            SHGetKnownFolderItem, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
        },
    },
    core::{GUID, Interface, PWSTR},
};

use super::model::{AppKind, CatalogApp, LinkTarget, SHELL_PREFIX, clean, store_fingerprint, win32_fingerprint};

/// `System.AppUserModel.PackageInstallPath` / `PackageFullName` (not exported by windows-rs).
const FMTID_APPUSERMODEL: GUID = GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3);
const PKEY_PACKAGE_INSTALL_PATH: PROPERTYKEY = PROPERTYKEY { fmtid: FMTID_APPUSERMODEL, pid: 15 };
const PKEY_PACKAGE_FULL_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: FMTID_APPUSERMODEL, pid: 21 };

/// Scans, classifies, filters and dedupes. Icons are not extracted here.
pub fn scan_apps() -> Result<Vec<CatalogApp>, String> {
    std::thread::Builder::new()
        .name("zuno-catalog-scan".into())
        .spawn(|| {
            // SAFETY: balanced with CoUninitialize below, on the same thread.
            let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            let result = scan_on_current_thread().map_err(|e| e.to_string());
            if initialized {
                unsafe { CoUninitialize() };
            }
            result
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "catalog scan panicked".to_string())?
}

fn scan_on_current_thread() -> windows::core::Result<Vec<CatalogApp>> {
    let mut apps = Vec::new();
    for item in apps_folder_items()? {
        let name = take_pwstr(unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }?);
        let parsing = take_pwstr(unsafe { item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING) }?);
        let item2: IShellItem2 = item.cast()?;
        let aumid = get_string(&item2, &PKEY_AppUserModel_ID);
        let package = get_string(&item2, &PKEY_PACKAGE_FULL_NAME);
        let shell_path = format!("{SHELL_PREFIX}{parsing}");

        let is_store = package.is_some() || aumid.as_deref().is_some_and(|a| a.contains('!'));
        let app = if is_store {
            let target = LinkTarget { aumid, ..Default::default() };
            let mut app = CatalogApp::new(name, AppKind::Store, target, shell_path);
            app.install_location = get_string(&item2, &PKEY_PACKAGE_INSTALL_PATH);
            app.fingerprint = store_fingerprint(package.as_deref().unwrap_or(&app.id));
            app
        } else {
            let link_target = get_string(&item2, &PKEY_Link_TargetParsingPath);
            let link_args = get_string(&item2, &PKEY_Link_Arguments);
            let target = LinkTarget::from_link(link_target, link_args, aumid);
            let mut app = CatalogApp::new(name, AppKind::Win32, target, shell_path);
            app.install_location = app
                .target
                .exe
                .as_deref()
                .and_then(|e| std::path::Path::new(e).parent())
                .map(|p| p.to_string_lossy().into_owned());
            app.fingerprint = win32_app_fingerprint(&app);
            app
        };
        apps.push(app);
    }
    Ok(clean(apps))
}

fn win32_app_fingerprint(app: &CatalogApp) -> String {
    let Some(exe) = app.target.exe.as_deref() else { return format!("link:{}", app.id) };
    match std::fs::metadata(exe) {
        Ok(meta) => {
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            win32_fingerprint(exe, meta.len(), modified)
        }
        // Not a file on disk (shell object, protocol link): the id already identifies it.
        Err(_) => format!("link:{}", app.id),
    }
}

fn apps_folder_items() -> windows::core::Result<Vec<IShellItem>> {
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let enumerator: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut items = Vec::new();
        loop {
            let mut buf: [Option<IShellItem>; 1] = [None];
            let mut fetched = 0u32;
            let _ = enumerator.Next(&mut buf, Some(&mut fetched));
            match buf[0].take() {
                Some(item) if fetched > 0 => items.push(item),
                _ => break,
            }
        }
        Ok(items)
    }
}

fn get_string(item: &IShellItem2, key: &PROPERTYKEY) -> Option<String> {
    let text = take_pwstr(unsafe { item.GetString(key) }.ok()?);
    (!text.is_empty()).then_some(text)
}

/// Converts a COM-allocated wide string to `String` and frees it.
pub(super) fn take_pwstr(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let text = unsafe { p.to_string().unwrap_or_default() };
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    text
}

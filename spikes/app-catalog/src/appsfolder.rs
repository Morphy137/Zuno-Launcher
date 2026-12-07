//! Strategy A: walk `shell:AppsFolder` (what the Start menu "All apps" list is built from).
use crate::model::{App, Kind, Target};
use crate::model::parent_dir;
use crate::sys::*;
use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_Arguments, PKEY_Link_TargetParsingPath};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PSGetNameFromPropertyKey, GPS_DEFAULT};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, SHGetKnownFolderItem, KF_FLAG_DEFAULT,
    SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};

/// System.AppUserModel.PackageInstallPath / PackageFullName (not exported by windows-rs).
const FMTID_APPUSERMODEL: GUID = GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3);
const PKEY_PACKAGE_INSTALL_PATH: PROPERTYKEY = PROPERTYKEY { fmtid: FMTID_APPUSERMODEL, pid: 15 };
const PKEY_PACKAGE_FULL_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: FMTID_APPUSERMODEL, pid: 21 };

fn get_string(item: &IShellItem2, key: &PROPERTYKEY) -> Option<String> {
    let p = unsafe { item.GetString(key) }.ok()?;
    let s = take_pwstr(p);
    (!s.is_empty()).then_some(s)
}

fn apps_folder_items() -> windows::core::Result<Vec<IShellItem>> {
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let en: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut items = Vec::new();
        loop {
            let mut buf: [Option<IShellItem>; 1] = [None];
            let mut fetched = 0u32;
            let _ = en.Next(&mut buf, Some(&mut fetched));
            if fetched == 0 {
                break;
            }
            if let Some(i) = buf[0].take() {
                items.push(i);
            }
        }
        Ok(items)
    }
}

pub fn scan() -> windows::core::Result<Vec<App>> {
    let mut apps = Vec::new();
    for item in apps_folder_items()? {
        let name = take_pwstr(unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }?);
        let parsing = take_pwstr(unsafe { item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING) }?);
        let item2: IShellItem2 = item.cast()?;
        let aumid = get_string(&item2, &PKEY_AppUserModel_ID);
        let link_target = get_string(&item2, &PKEY_Link_TargetParsingPath);
        let link_args = get_string(&item2, &PKEY_Link_Arguments);
        let install = get_string(&item2, &PKEY_PACKAGE_INSTALL_PATH);
        let package = get_string(&item2, &PKEY_PACKAGE_FULL_NAME);

        let is_store = package.is_some() || aumid.as_deref().map_or(false, |a| a.contains('!'));
        let shell_path = format!("shell:AppsFolder\\{parsing}");
        let app = if is_store {
            let target = Target { aumid: aumid.clone(), ..Default::default() };
            let mut a = App::new(name, Kind::Store, target, shell_path, "appsfolder");
            a.install_location = install;
            a
        } else {
            let target = Target::from_link(link_target, link_args, aumid.clone());
            let mut a = App::new(name, Kind::Win32, target, shell_path, "appsfolder");
            a.install_location = a.target.exe.as_deref().and_then(parent_dir);
            a
        };
        apps.push(app);
    }
    Ok(apps)
}

/// Debug: dump every property of AppsFolder items whose name contains `needle`.
pub fn dump_props(needle: &str) -> windows::core::Result<()> {
    let needle = needle.to_lowercase();
    for item in apps_folder_items()? {
        let name = take_pwstr(unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }?);
        if !name.to_lowercase().contains(&needle) {
            continue;
        }
        let parsing = take_pwstr(unsafe { item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING) }?);
        println!("== {name}  [{parsing}]");
        let item2: IShellItem2 = item.cast()?;
        let store: IPropertyStore = unsafe { item2.GetPropertyStore(GPS_DEFAULT) }?;
        let n = unsafe { store.GetCount()? };
        for i in 0..n {
            let mut key = PROPERTYKEY::default();
            if unsafe { store.GetAt(i, &mut key) }.is_err() {
                continue;
            }
            let pname = unsafe { PSGetNameFromPropertyKey(&key) }.map(take_pwstr).unwrap_or_default();
            let val = unsafe { store.GetValue(&key) }
                .ok()
                .and_then(|v| unsafe { PropVariantToStringAlloc(&v as *const _) }.ok())
                .map(take_pwstr)
                .unwrap_or_else(|| "<unprintable>".into());
            println!("  {:?}/{} {pname} = {val}", key.fmtid, key.pid);
        }
    }
    let _ = PCWSTR::null();
    Ok(())
}

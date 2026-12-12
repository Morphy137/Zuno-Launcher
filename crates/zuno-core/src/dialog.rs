//! Native Open/Save dialogs (folders and scripts for sets, settings files for backup). Runs on a private STA thread;
//! the caller blocks until the user answers, so call it from an async command, not the UI thread.

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
        },
        UI::Controls::Dialogs::{CC_ANYCOLOR, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW},
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS,
            FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog, IShellItem,
            SIGDN_FILESYSPATH,
        },
    },
    core::{HSTRING, Interface, PCWSTR, w},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickKind {
    Folder,
    /// PowerShell scripts (`*.ps1`).
    Script,
    /// Exported Zuno settings (`*.json`).
    Settings,
    /// Pictures a widget can show.
    Image,
}

/// Localized label of the settings file type in the dialogs' type list.
pub struct SettingsFilter<'a> {
    pub label: &'a str,
}

/// Shows the dialog owned by `owner` (a raw `HWND`, 0 for none). `title` is already localized.
/// `None` when the user cancels or the dialog fails.
pub fn pick(kind: PickKind, owner: isize, title: &str) -> Option<String> {
    let title = title.to_string();
    on_sta(move || show_open(kind, owner, &title, None))
}

/// Open dialog for an exported settings file.
pub fn pick_settings(owner: isize, title: &str, filter: SettingsFilter<'_>) -> Option<String> {
    let (title, label) = (title.to_string(), filter.label.to_string());
    on_sta(move || show_open(PickKind::Settings, owner, &title, Some(&label)))
}

/// Open dialog for a PNG, JPEG or WebP picture; `label` names the file type.
pub fn pick_image(owner: isize, title: &str, label: &str) -> Option<String> {
    let (title, label) = (title.to_string(), label.to_string());
    on_sta(move || show_open(PickKind::Image, owner, &title, Some(&label)))
}

/// Save dialog for exporting settings; `file_name` is the suggested name. Asks before
/// overwriting an existing file.
pub fn save_settings(owner: isize, title: &str, file_name: &str, filter: SettingsFilter<'_>) -> Option<String> {
    let (title, name, label) = (title.to_string(), file_name.to_string(), filter.label.to_string());
    on_sta(move || show_save(owner, &title, &name, &label))
}

/// The system colour picker, opened on `initial` (`[r, g, b]`). `None` when the user cancels.
pub fn pick_color(owner: isize, initial: [u8; 3]) -> Option<[u8; 3]> {
    on_sta(move || show_color(owner, initial))
}

fn show_color(owner: isize, [r, g, b]: [u8; 3]) -> Option<[u8; 3]> {
    // The dialog's sixteen "custom colours" row, kept for the life of the process.
    static CUSTOM: std::sync::Mutex<[u32; 16]> = std::sync::Mutex::new([0x00FF_FFFF; 16]);
    let mut custom = *CUSTOM.lock().unwrap_or_else(|e| e.into_inner());
    let mut choice = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: HWND(owner as *mut _),
        rgbResult: COLORREF(u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)),
        lpCustColors: custom.as_mut_ptr().cast(),
        Flags: CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR,
        ..Default::default()
    };
    // SAFETY: `custom` (16 entries) and `choice` outlive the modal call.
    let picked = unsafe { ChooseColorW(&mut choice) }.as_bool();
    *CUSTOM.lock().unwrap_or_else(|e| e.into_inner()) = custom;
    picked.then(|| {
        let v = choice.rgbResult.0;
        [v as u8, (v >> 8) as u8, (v >> 16) as u8]
    })
}

fn on_sta<T: Send + 'static>(f: impl FnOnce() -> Option<T> + Send + 'static) -> Option<T> {
    std::thread::spawn(move || {
        // SAFETY: balanced with CoUninitialize below, on the same thread.
        let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let path = f();
        if initialized {
            unsafe { CoUninitialize() };
        }
        path
    })
    .join()
    .ok()
    .flatten()
}

fn set_json_filter(dialog: &IFileDialog, label: &str) -> Option<()> {
    let name = HSTRING::from(label);
    let filter = [COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: w!("*.json") }];
    unsafe {
        dialog.SetFileTypes(&filter).ok()?;
        dialog.SetDefaultExtension(w!("json")).ok()
    }
}

fn result_path(dialog: &IFileDialog) -> Option<String> {
    unsafe {
        let item: IShellItem = dialog.GetResult().ok()?;
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(name.0 as *const _));
        path
    }
}

fn show_open(kind: PickKind, owner: isize, title: &str, label: Option<&str>) -> Option<String> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let base = dialog.GetOptions().ok()?;
        let options = match kind {
            PickKind::Folder => base | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST,
            PickKind::Script | PickKind::Settings | PickKind::Image => base | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST,
        };
        dialog.SetOptions(options).ok()?;
        dialog.SetTitle(&HSTRING::from(title)).ok()?;
        match kind {
            PickKind::Script => {
                let filter = [COMDLG_FILTERSPEC { pszName: w!("PowerShell"), pszSpec: w!("*.ps1") }];
                dialog.SetFileTypes(&filter).ok()?;
            }
            PickKind::Settings => set_json_filter(&dialog.cast().ok()?, label.unwrap_or("JSON"))?,
            PickKind::Folder => {}
            PickKind::Image => {
                let name = HSTRING::from(label.unwrap_or("Image"));
                let spec = w!("*.png;*.jpg;*.jpeg;*.webp;*.svg");
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: spec }]).ok()?;
            }
        }
        dialog.Show(Some(HWND(owner as *mut _))).ok()?;
        result_path(&dialog.cast().ok()?)
    }
}

fn show_save(owner: isize, title: &str, file_name: &str, label: &str) -> Option<String> {
    unsafe {
        let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let base = dialog.GetOptions().ok()?;
        dialog.SetOptions(base | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT).ok()?;
        dialog.SetTitle(&HSTRING::from(title)).ok()?;
        set_json_filter(&dialog.cast().ok()?, label)?;
        dialog.SetFileName(&HSTRING::from(file_name)).ok()?;
        dialog.Show(Some(HWND(owner as *mut _))).ok()?;
        result_path(&dialog.cast().ok()?)
    }
}

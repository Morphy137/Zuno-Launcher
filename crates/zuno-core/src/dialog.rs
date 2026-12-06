//! Native Open dialogs for adding folders and scripts to a set. Runs on a private STA thread;
//! the caller blocks until the user answers, so call it from an async command, not the UI thread.

use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
        },
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog,
            IFileOpenDialog, IShellItem, SIGDN_FILESYSPATH,
        },
    },
    core::{HSTRING, w},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickKind {
    Folder,
    /// PowerShell scripts (`*.ps1`).
    Script,
}

/// Shows the dialog owned by `owner` (a raw `HWND`, 0 for none). `title` is already localized.
/// `None` when the user cancels or the dialog fails.
pub fn pick(kind: PickKind, owner: isize, title: &str) -> Option<String> {
    let title = title.to_string();
    std::thread::spawn(move || {
        // SAFETY: balanced with CoUninitialize below, on the same thread.
        let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let path = show(kind, owner, &title);
        if initialized {
            unsafe { CoUninitialize() };
        }
        path
    })
    .join()
    .ok()
    .flatten()
}

fn show(kind: PickKind, owner: isize, title: &str) -> Option<String> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let base = dialog.GetOptions().ok()?;
        let options = match kind {
            PickKind::Folder => base | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST,
            PickKind::Script => base | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST,
        };
        dialog.SetOptions(options).ok()?;
        dialog.SetTitle(&HSTRING::from(title)).ok()?;
        if kind == PickKind::Script {
            let filter = [COMDLG_FILTERSPEC { pszName: w!("PowerShell"), pszSpec: w!("*.ps1") }];
            dialog.SetFileTypes(&filter).ok()?;
        }
        dialog.Show(Some(HWND(owner as *mut _))).ok()?;
        let item: IShellItem = dialog.GetResult().ok()?;
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(name.0 as *const _));
        path
    }
}

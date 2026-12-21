//! Set layouts (M4, from the S1 spike): saving where each item's window is and bringing a set
//! back to it. Geometry is physical pixels, relative to the monitor work area, with the monitor's
//! DPI and stable id ([`layout`]); [`matching`] pairs items with open windows; [`session`] runs a
//! launch with event-driven window detection.

pub mod layout;
pub mod matching;

use std::collections::HashMap;

use crate::{
    catalog::lookup::Lookup,
    config::{Item, Set, Target},
    window::identity::AppIdentity,
};
use matching::{ItemProbe, OpenWindow};

/// What an item's windows look like: apps by identity, folders as Explorer windows, scripts
/// not at all (they are found through their console).
pub fn item_identity(item: &Item, lookup: &Lookup<'_>, windows_dir: &str) -> Option<AppIdentity> {
    match item.target {
        Target::Folder { .. } => Some(AppIdentity::explorer(windows_dir)),
        Target::Script { .. } => None,
        Target::StoreApp { .. } | Target::Win32App { .. } => AppIdentity::of(item, lookup),
    }
}

/// How to recognise an item's open window; `launched` is the window Zuno opened for it.
pub fn probe(item: &Item, lookup: &Lookup<'_>, windows_dir: &str, launched: Option<isize>) -> ItemProbe {
    ItemProbe {
        identity: item_identity(item, lookup, windows_dir),
        launched,
        title: matches!(item.target, Target::Folder { .. }).then(|| item.name.clone()),
    }
}

/// Probes for every item of `set`; `remembered` maps item ids to the windows Zuno opened for them.
pub fn set_probes(
    set: &Set,
    lookup: &Lookup<'_>,
    windows_dir: &str,
    remembered: &HashMap<String, isize>,
) -> Vec<ItemProbe> {
    set.items.iter().map(|item| probe(item, lookup, windows_dir, remembered.get(&item.id).copied())).collect()
}

/// Each item's open window, if any (a set is running while one of them is `Some`).
pub fn open_items(
    set: &Set,
    lookup: &Lookup<'_>,
    windows_dir: &str,
    remembered: &HashMap<String, isize>,
    windows: &[OpenWindow],
) -> Vec<Option<isize>> {
    matching::assign(&set_probes(set, lookup, windows_dir, remembered), windows)
}

/// `%WINDIR%`, where Explorer lives.
pub fn windows_dir() -> String {
    std::env::var("WINDIR").or_else(|_| std::env::var("SystemRoot")).unwrap_or_else(|_| r"C:\Windows".into())
}

#[cfg(windows)]
pub mod launcher;
#[cfg(windows)]
pub mod native;
#[cfg(windows)]
pub mod session;

#[cfg(windows)]
pub use capture::{capture, open_windows};

#[cfg(windows)]
mod capture {
    use super::{
        layout::{self, Display},
        matching::OpenWindow,
        native::{self, ShowState},
    };
    use crate::{config::WindowLayout, window::desktop};

    /// Open app windows in z-order with identity and title (~150 µs each).
    pub fn open_windows() -> Vec<OpenWindow> {
        desktop::app_windows()
            .into_iter()
            .map(|hwnd| OpenWindow { hwnd, identity: desktop::identify(hwnd), title: native::title(hwnd) })
            .collect()
    }

    /// Where `window` is now, as a layout entry. Minimized windows keep their restore position.
    pub fn capture(window: isize, displays: &[Display]) -> Option<WindowLayout> {
        if !desktop::is_window(window) {
            return None;
        }
        let state = native::show_state(window);
        let frame = native::restore_frame(window, displays);
        let display = match state {
            ShowState::Minimized => layout::display_for(frame, displays),
            _ => native::display_of(window, displays).or_else(|| layout::display_for(frame, displays)),
        }?;
        Some(layout::capture(frame, state == ShowState::Maximized, &displays[display]))
    }
}

//! Which open window belongs to which set item (pure): used to save a layout, to re-arrange a
//! running set and to tell whether a set is running.

use crate::window::identity::{AppIdentity, WindowIdentity};

/// What is known about a set item when looking for its window.
#[derive(Clone, Debug, Default)]
pub struct ItemProbe {
    /// App identity; folders use Explorer's, scripts have none.
    pub identity: Option<AppIdentity>,
    /// Window Zuno opened for this item in an earlier launch, if still open.
    pub launched: Option<isize>,
    /// Folders: Explorer titles its window after the folder.
    pub title: Option<String>,
}

/// An open top-level app window.
#[derive(Clone, Debug, Default)]
pub struct OpenWindow {
    pub hwnd: isize,
    pub identity: WindowIdentity,
    pub title: String,
}

/// Assigns at most one window per item and one item per window. Windows are in z-order
/// (topmost first), so an item gets the window the user saw last. Order of precedence: the
/// window Zuno launched for the item, then a title match (folders), then identity (apps).
pub fn assign(items: &[ItemProbe], windows: &[OpenWindow]) -> Vec<Option<isize>> {
    let mut taken = vec![false; windows.len()];
    let mut out = vec![None; items.len()];
    let mut claim = |out: &mut Vec<Option<isize>>, i: usize, pick: &dyn Fn(&OpenWindow) -> bool| {
        if out[i].is_some() {
            return;
        }
        if let Some(w) = windows.iter().enumerate().position(|(w, win)| !taken[w] && pick(win)) {
            taken[w] = true;
            out[i] = Some(windows[w].hwnd);
        }
    };
    for (i, item) in items.iter().enumerate() {
        if let Some(hwnd) = item.launched {
            claim(&mut out, i, &|w| w.hwnd == hwnd);
        }
    }
    for (i, item) in items.iter().enumerate() {
        if let (Some(title), Some(identity)) = (&item.title, &item.identity) {
            claim(&mut out, i, &|w| identity.matches(&w.identity) && title_matches(&w.title, title));
        }
    }
    for (i, item) in items.iter().enumerate() {
        if let (None, Some(identity)) = (&item.title, &item.identity) {
            claim(&mut out, i, &|w| identity.matches(&w.identity));
        }
    }
    out
}

/// `Docs` matches `Docs` and `Docs - File Explorer` (case-insensitive).
fn title_matches(window: &str, wanted: &str) -> bool {
    let window = window.trim().to_lowercase();
    let wanted = wanted.trim().to_lowercase();
    !wanted.is_empty() && (window == wanted || window.strip_prefix(&wanted).is_some_and(|rest| rest.starts_with(" - ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(hwnd: isize, exe: &str, title: &str) -> OpenWindow {
        OpenWindow { hwnd, identity: WindowIdentity { exe: Some(exe.into()), aumid: None }, title: title.into() }
    }

    fn app(exe: &str) -> ItemProbe {
        let mut identity = AppIdentity::default();
        identity.add_exe(exe);
        ItemProbe { identity: Some(identity), ..ItemProbe::default() }
    }

    fn folder(name: &str) -> ItemProbe {
        ItemProbe {
            identity: Some(AppIdentity::explorer(r"c:\windows")),
            title: Some(name.into()),
            ..ItemProbe::default()
        }
    }

    const CODE: &str = r"c:\code\code.exe";
    const EXPLORER: &str = r"c:\windows\explorer.exe";

    #[test]
    fn apps_take_the_topmost_matching_window() {
        let windows = [win(1, CODE, "a"), win(2, CODE, "b"), win(3, EXPLORER, "Downloads")];
        assert_eq!(assign(&[app(CODE)], &windows), [Some(1)]);
    }

    #[test]
    fn launched_windows_win_and_are_not_given_twice() {
        let windows = [win(1, CODE, "a"), win(2, CODE, "b")];
        let mut launched = app(CODE);
        launched.launched = Some(2);
        // A second item of the same app gets the remaining window.
        assert_eq!(assign(&[app(CODE), launched], &windows), [Some(1), Some(2)]);
        // A launched window that is gone is simply not found.
        let mut gone = app(CODE);
        gone.launched = Some(9);
        assert_eq!(assign(&[gone], &windows), [Some(1)]);
    }

    #[test]
    fn folders_need_their_title_and_never_take_other_explorer_windows() {
        let windows = [win(1, EXPLORER, "Downloads"), win(2, EXPLORER, "Docs - File Explorer")];
        assert_eq!(assign(&[folder("docs"), folder("Music")], &windows), [Some(2), None]);
    }

    #[test]
    fn scripts_are_only_found_through_the_launched_window() {
        let windows = [win(1, r"c:\wt\windowsterminal.exe", "PowerShell")];
        let script = ItemProbe::default();
        assert_eq!(assign(std::slice::from_ref(&script), &windows), [None]);
        let launched = ItemProbe { launched: Some(1), ..script };
        assert_eq!(assign(&[launched], &windows), [Some(1)]);
    }
}

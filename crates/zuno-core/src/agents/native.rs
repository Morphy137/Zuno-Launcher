//! Windows side of the widget: the request sound and the window a session runs in.

use windows::{
    Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT},
    core::w,
};

use crate::window::desktop;

/// Plays the Windows notification sound without waiting for it.
pub fn play_request_sound() {
    let played = unsafe { PlaySoundW(w!("SystemNotification"), None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT) };
    if !played.as_bool() {
        eprintln!("agents: request sound not played");
    }
}

/// The app window of the nearest process in `pids` (the agent's ancestors: its terminal or
/// editor), for "open the session".
pub fn window_of(pids: &[u32]) -> Option<isize> {
    let windows: Vec<(isize, u32)> =
        desktop::app_windows().into_iter().filter_map(|w| desktop::app_pid(w).map(|p| (w, p))).collect();
    pids.iter().find_map(|pid| windows.iter().find(|(_, p)| p == pid).map(|(w, _)| *w))
}

/// Brings the session's window to the front; false when none was found.
pub fn open_window(pids: &[u32]) -> bool {
    match window_of(pids) {
        Some(window) => {
            desktop::activate(window);
            true
        }
        None => false,
    }
}

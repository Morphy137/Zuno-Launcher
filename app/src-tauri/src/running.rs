//! Which app windows are open, with each window's identity cached for its lifetime. Rescanned
//! only when a surface that shows running state needs it (on reveal and on window WinEvents).

use std::collections::HashMap;

use zuno_core::{
    placement::{self, matching::OpenWindow},
    window::{
        desktop,
        identity::{AppIdentity, WindowIdentity},
    },
};

#[derive(Clone, Default)]
pub struct Tracker {
    /// App windows in z-order, topmost first.
    order: Vec<isize>,
    identities: HashMap<isize, WindowIdentity>,
}

impl Tracker {
    /// Re-enumerates windows; identifies only the ones not seen before.
    pub fn rescan(&mut self) {
        let order = desktop::app_windows();
        self.identities.retain(|hwnd, _| order.contains(hwnd));
        for &hwnd in &order {
            self.identities.entry(hwnd).or_insert_with(|| desktop::identify(hwnd));
        }
        self.order = order;
    }

    /// Topmost open window of the app.
    pub fn window_of(&self, app: &AppIdentity) -> Option<isize> {
        self.order.iter().copied().find(|h| self.identities.get(h).is_some_and(|w| app.matches(w)))
    }

    /// Every open window of the app, topmost first.
    pub fn windows_of(&self, app: &AppIdentity) -> Vec<isize> {
        self.order.iter().copied().filter(|h| self.identities.get(h).is_some_and(|w| app.matches(w))).collect()
    }

    /// The window is one of the tracked app windows.
    pub fn tracks(&self, hwnd: isize) -> bool {
        self.identities.contains_key(&hwnd)
    }

    pub fn identity(&self, hwnd: isize) -> Option<&WindowIdentity> {
        self.identities.get(&hwnd)
    }

    /// The open windows for item matching; titles are read fresh (Explorer retitles on navigation).
    pub fn windows(&self) -> Vec<OpenWindow> {
        self.order
            .iter()
            .map(|&hwnd| OpenWindow {
                hwnd,
                identity: self.identities.get(&hwnd).cloned().unwrap_or_default(),
                title: placement::native::title(hwnd),
            })
            .collect()
    }
}

//! Which app windows are open, rescanned only while the dock is visible (on reveal and on window
//! WinEvents), with each window's identity cached for its lifetime.

use std::collections::HashMap;

use zuno_core::window::{
    desktop,
    identity::{AppIdentity, WindowIdentity},
};

#[derive(Default)]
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

    pub fn identity(&self, hwnd: isize) -> Option<&WindowIdentity> {
        self.identities.get(&hwnd)
    }
}

//! What the dock page renders: `zuno_core::dock::view`, built from the app state.

use zuno_core::{
    dock::{
        media::MediaInfo,
        view::{self, Inputs},
    },
    widgets,
    window::tracker::Tracker,
};

use crate::state::AppState;

pub use zuno_core::dock::view::DockView;

pub fn build(
    state: &AppState,
    tracker: &Tracker,
    foreground: isize,
    media: Option<&MediaInfo>,
    animations: bool,
) -> DockView {
    let pinned_name = state.text("section.pinned");
    // Before the config lock below: matching reads it too.
    let config = state.lock().config.clone();
    let windows = tracker.windows();
    let open_in = |set: &zuno_core::config::Set| crate::sets::open_items(state, set, &windows).iter().flatten().count();
    let active_open = view::active_set(&config).map_or(0, open_in);
    let running = view::running_set(&config, open_in);
    let inner = state.lock();
    view::build(Inputs {
        config: &inner.config,
        apps: &inner.apps,
        pinned_name: &pinned_name,
        tracker,
        foreground,
        media,
        animations,
        active_open,
        running,
        today: widgets::today(),
    })
}

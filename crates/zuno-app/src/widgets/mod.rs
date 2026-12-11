//! Widgets wherever they show: the registry of widget kinds and their bodies, drawn the same in
//! the hub's panel and in a desktop widget window (phase 6). A new widget kind is one module in
//! `kinds/` (its [`Spec`] and body) plus its arm in [`spec`] and [`body`].

mod desktop;
pub mod kinds;
mod window;

use std::rc::Rc;

use zuno_core::{
    dock::media::MediaInfo,
    hub::{SubscriptionView, WidgetView},
    widgets::{WidgetKind, WidgetSize},
};
use zuno_shell::gpui::{AnyElement, App, Window};

pub use self::{desktop::Desktop, kinds::media::Artwork};

/// What every place needs to know about a kind.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    /// Stable key (element ids, drag keys).
    pub key: &'static str,
    /// i18n key of its name; `<label>.desc` describes it in the add-widget picker.
    pub label: &'static str,
    /// Glyph of the add-widget picker.
    pub glyph: &'static str,
}

/// Defined here so it exists when the kind's feature is off (the kind is then never listed).
pub const GAME_REMINDERS: Spec = Spec { key: "gameReminders", label: "widgets.gameReminders", glyph: "boltLine" };

/// Whether this build ships `kind`.
#[allow(clippy::match_like_matches_macro)] // One arm per kind behind a feature.
pub fn available(kind: WidgetKind) -> bool {
    match kind {
        WidgetKind::GameReminders => cfg!(feature = "game-reminders"),
        _ => true,
    }
}

/// Card width of a desktop widget in logical px; a kind with its own layout overrides the presets.
pub fn width(kind: WidgetKind, size: WidgetSize) -> f32 {
    match (kind, size) {
        // The designed board (header, spotlight, energy and agenda).
        (WidgetKind::GameReminders, WidgetSize::Large) => 500.0,
        _ => size.width(),
    }
}

pub fn spec(kind: WidgetKind) -> Spec {
    match kind {
        WidgetKind::Media => kinds::media::SPEC,
        WidgetKind::RunningSets => kinds::running_sets::SPEC,
        WidgetKind::Subscriptions => kinds::subscriptions::SPEC,
        WidgetKind::GameReminders => GAME_REMINDERS,
    }
}

type SetAction = Rc<dyn Fn(String, &mut Window, &mut App)>;
type SubscriptionAction = Rc<dyn Fn(Option<SubscriptionView>, &mut Window, &mut App)>;

/// What a body's controls do, given by the place that shows it (the hub acts in place, a desktop
/// widget asks the hub).
#[derive(Clone)]
pub struct Actions {
    /// Opens a set (a Running sets row).
    pub open_set: SetAction,
    /// Opens the subscription dialog to add (`None`) or edit an entry.
    pub edit_subscription: SubscriptionAction,
}

/// The live data bodies read besides their view.
pub struct Live<'a> {
    pub media: Option<&'a MediaInfo>,
    pub art: &'a mut Artwork,
    pub actions: &'a Actions,
    /// Which surface draws ("panel", "desktop"): keys per-surface state.
    #[cfg_attr(not(feature = "game-reminders"), allow(dead_code))]
    pub place: &'static str,
}

/// The inside of a widget card.
pub fn body(view: &WidgetView, size: WidgetSize, live: Live, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    match view {
        WidgetView::Media => kinds::media::body(live.media, size, live.art, window, cx),
        WidgetView::RunningSets { sets } => kinds::running_sets::body(sets, size, live.actions, window, cx),
        WidgetView::Subscriptions { entries } => kinds::subscriptions::body(entries, size, live.actions, window, cx),
        #[cfg(feature = "game-reminders")]
        WidgetView::GameReminders { data } => kinds::game_reminders::body(data, size, live.place, window, cx),
        #[cfg(not(feature = "game-reminders"))]
        WidgetView::GameReminders { .. } => Vec::new(),
    }
}

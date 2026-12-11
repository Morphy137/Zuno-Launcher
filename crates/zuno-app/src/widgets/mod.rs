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

pub fn spec(kind: WidgetKind) -> Spec {
    match kind {
        WidgetKind::Media => kinds::media::SPEC,
        WidgetKind::RunningSets => kinds::running_sets::SPEC,
        WidgetKind::Subscriptions => kinds::subscriptions::SPEC,
        #[cfg(feature = "focus")]
        WidgetKind::Focus => kinds::focus::SPEC,
        #[cfg(not(feature = "focus"))]
        WidgetKind::Focus => Spec { key: "focus", label: "widgets.kind.focus", glyph: "focusCup" },
    }
}

/// Whether this build has the kind; a missing one keeps its config entry but shows nowhere.
pub fn available(kind: WidgetKind) -> bool {
    kind != WidgetKind::Focus || cfg!(feature = "focus")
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
}

/// The inside of a widget card.
pub fn body(view: &WidgetView, size: WidgetSize, live: Live, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    match view {
        WidgetView::Media => kinds::media::body(live.media, size, live.art, window, cx),
        WidgetView::RunningSets { sets } => kinds::running_sets::body(sets, size, live.actions, window, cx),
        WidgetView::Subscriptions { entries } => kinds::subscriptions::body(entries, size, live.actions, window, cx),
        // Draws its own card (see the panel and the desktop window).
        WidgetView::Focus => Vec::new(),
    }
}

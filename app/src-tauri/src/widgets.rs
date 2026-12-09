//! Widgets panel of the hub: what each widget shows (part of `HubState`), the live Media widget
//! (its own event, pushed only while the hub is visible) and the commands that edit the panel.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};
use zuno_core::{
    catalog::CatalogApp,
    config::Config,
    dock::media::MediaInfo,
    widgets::{self, Date, Repeat, Subscription, WidgetKind},
    window::identity::app_for_source,
};

use crate::{hub, sets::RunningSetView, state::AppState, surfaces};

pub const EVENT_MEDIA: &str = "zuno://media";

pub use zuno_core::hub::WidgetView;

/// The Media widget's state; `art` is the artwork generation served at `zuno-icon/media-art/<art>`.
#[derive(Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaView {
    title: String,
    artist: String,
    icon: Option<String>,
    art: u32,
    playing: bool,
    can_previous: bool,
    can_next: bool,
}

/// Widget views in panel order, sorted subscriptions included. `running` comes from
/// [`crate::sets::running`], computed before the config lock is taken.
pub fn build(config: &Config, apps: &[CatalogApp], running: &[RunningSetView]) -> Vec<WidgetView> {
    zuno_core::hub::widget_views(config, apps, running, widgets::today())
}

fn media_view(state: &AppState, info: Option<&MediaInfo>) -> Option<MediaView> {
    let info = info?;
    let icon = app_for_source(&state.lock().apps, &info.source).and_then(|a| a.icon.clone());
    Some(MediaView {
        title: info.title.clone(),
        artist: info.artist.clone(),
        icon,
        art: info.art,
        playing: info.playing,
        can_previous: info.can_previous,
        can_next: info.can_next,
    })
}

/// A media session change (any thread): remembered, and pushed to a visible hub.
pub fn media_changed<R: Runtime>(app: &AppHandle<R>, info: Option<MediaInfo>) {
    let state = app.state::<AppState>();
    if state.set_media(info.clone()) && state.hub_visible() {
        let _ = app.emit_to(surfaces::MAIN, EVENT_MEDIA, media_view(&state, info.as_ref()));
    }
}

/// Fresh media state for a hub that was just shown (it missed changes while hidden).
pub fn push_media<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let _ = app.emit_to(surfaces::MAIN, EVENT_MEDIA, media_view(&state, state.media().as_ref()));
}

// ---- Commands --------------------------------------------------------------------------------

#[tauri::command]
pub fn hub_media(state: State<'_, AppState>) -> Option<MediaView> {
    media_view(&state, state.media().as_ref())
}

#[tauri::command]
pub fn add_widget(app: AppHandle, state: State<'_, AppState>, kind: WidgetKind) {
    state.edit_config(|c| c.add_widget(kind));
    hub::emit(&app);
}

#[tauri::command]
pub fn remove_widget(app: AppHandle, state: State<'_, AppState>, kind: WidgetKind) {
    state.edit_config(|c| c.remove_widget(kind));
    hub::emit(&app);
}

#[tauri::command]
pub fn move_widget(app: AppHandle, state: State<'_, AppState>, kind: WidgetKind, to: usize) {
    state.edit_config(|c| c.move_widget(kind, to));
    hub::emit(&app);
}

/// A subscription as the editor sends it: an empty `id` adds a new one.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionInput {
    id: String,
    name: String,
    app: Option<String>,
    date: String,
    repeat: Repeat,
}

/// Saves a subscription; returns its id.
#[tauri::command]
pub fn save_subscription(
    app: AppHandle,
    state: State<'_, AppState>,
    entry: SubscriptionInput,
) -> Result<String, String> {
    let date = Date::parse(&entry.date).ok_or("invalid date")?;
    let subscription = Subscription {
        id: entry.id,
        name: entry.name,
        app: entry.app.filter(|a| !a.is_empty()),
        date,
        repeat: entry.repeat,
    };
    let id = state.edit_config(|c| c.save_subscription(subscription)).ok_or("subscription not saved")?;
    hub::emit(&app);
    Ok(id)
}

#[tauri::command]
pub fn remove_subscription(app: AppHandle, state: State<'_, AppState>, id: String) {
    state.edit_config(|c| c.remove_subscription(&id));
    hub::emit(&app);
}

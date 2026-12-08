//! Main-window data and commands. The UI holds one `HubState` and replaces it whenever Rust
//! pushes `zuno://hub`; it never polls and keeps no copy of the config.

use std::{collections::HashSet, path::Path};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use zuno_core::{
    catalog::lookup::Lookup,
    config::{HubConfig, Item, Pinned, SectionPrefs, Target},
    dialog::{self, PickKind},
    placement::native,
    recent::RecentList,
};

use crate::{catalog, hotkey, sets, state::AppState, surfaces};

pub const EVENT_HUB: &str = "zuno://hub";

/// Mini icons shown on a set tile (2×2).
const SET_PREVIEW: usize = 4;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubState {
    pinned: Vec<PinnedView>,
    sets: Vec<SetView>,
    recent: Vec<RecentView>,
    apps: Vec<AppView>,
    widgets: Vec<crate::widgets::WidgetView>,
    /// Apps hidden from All apps and search (Settings › Apps).
    hidden: Vec<AppView>,
    hub: HubConfig,
    hotkey: String,
    dock_hotkey: String,
    catalog_ready: bool,
    settings: crate::settings::SettingsView,
}

/// A launched item and when (Unix seconds); the UI renders it as a relative time.
#[derive(Clone, Serialize)]
pub struct RecentView {
    #[serde(flatten)]
    item: ItemView,
    at: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    id: String,
    name: String,
    kind: &'static str,
    /// Icon file stem; the UI builds `zuno-icon` URLs from it.
    icon: Option<String>,
    /// The app is no longer installed, or the folder/script is gone.
    missing: bool,
    launch_count: u32,
    last_used_at: u64,
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PinnedView {
    Item {
        item: ItemView,
    },
    #[serde(rename_all = "camelCase")]
    Set {
        set_id: String,
        name: String,
        count: usize,
        preview: Vec<ItemView>,
    },
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetView {
    id: String,
    name: String,
    items: Vec<ItemView>,
    /// Saved positions, by item.
    layout: Vec<ItemLayoutView>,
    /// Distinct monitors the saved layout uses.
    layout_monitors: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemLayoutView {
    item_id: String,
    /// 1-based number of the saved monitor among the connected ones (primary first); `None`
    /// when it is not connected (the primary one is used).
    monitor: Option<usize>,
    width: i32,
    height: i32,
    maximized: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppView {
    id: String,
    name: String,
    icon: Option<String>,
    pinned: bool,
    launch_count: u32,
    last_used_at: u64,
}

pub fn build(state: &AppState) -> HubState {
    // Before taking the config lock: both read it.
    let running_sets = sets::running(state);
    let displays = native::displays();
    let (catalog_busy, scanned_at) = (state.reconciling(), state.last_reconcile_unix());
    let users = state.user_themes();
    let inner = state.lock();
    let lookup = Lookup::new(&inner.apps);
    let catalog_ready = !inner.apps.is_empty();
    let view = |item: &Item| item_view(item, &lookup, &inner.recent, catalog_ready);

    let sets: Vec<SetView> = inner
        .config
        .sets
        .iter()
        .map(|s| SetView {
            id: s.id.clone(),
            name: s.name.clone(),
            items: s.items.iter().map(view).collect(),
            layout: s
                .layout
                .iter()
                .map(|(item_id, l)| ItemLayoutView {
                    item_id: item_id.clone(),
                    monitor: displays.iter().position(|d| d.id.eq_ignore_ascii_case(&l.monitor)).map(|i| i + 1),
                    width: l.width,
                    height: l.height,
                    maximized: l.maximized,
                })
                .collect(),
            layout_monitors: s.layout.values().map(|l| l.monitor.to_lowercase()).collect::<HashSet<_>>().len(),
        })
        .collect();
    let app_view = |a: &zuno_core::catalog::CatalogApp| {
        let usage = inner.recent.usage_of(&a.id);
        AppView {
            id: a.id.clone(),
            name: a.name.clone(),
            icon: a.icon.clone(),
            pinned: inner.config.is_pinned(&a.id),
            launch_count: usage.count,
            last_used_at: usage.last_at,
        }
    };
    let pinned = inner
        .config
        .pinned
        .iter()
        .filter_map(|p| match p {
            Pinned::Item(item) => Some(PinnedView::Item { item: view(item) }),
            Pinned::Set { set_id } => {
                let set = sets.iter().find(|s| &s.id == set_id)?;
                Some(PinnedView::Set {
                    set_id: set.id.clone(),
                    name: set.name.clone(),
                    count: set.items.len(),
                    preview: inner.config.set(set_id)?.items.iter().take(SET_PREVIEW).map(view).collect(),
                })
            }
        })
        .collect();
    HubState {
        pinned,
        recent: inner.recent.entries().iter().map(|r| RecentView { item: view(&r.item), at: r.at }).collect(),
        apps: inner.apps.iter().filter(|a| !inner.config.is_hidden(&a.id)).map(app_view).collect(),
        hidden: inner
            .config
            .hidden_apps
            .iter()
            .map(|id| match inner.apps.iter().find(|a| &a.id == id) {
                Some(app) => app_view(app),
                // Uninstalled since it was hidden: still listed so it can be unhidden.
                None => AppView {
                    id: id.clone(),
                    name: id.rsplit(['\\', '!', ':']).next().unwrap_or(id).to_string(),
                    icon: None,
                    pinned: false,
                    launch_count: 0,
                    last_used_at: 0,
                },
            })
            .collect(),
        widgets: crate::widgets::build(&inner.config, &inner.apps, &running_sets),
        sets,
        hub: inner.config.hub.clone(),
        hotkey: inner.config.general.hotkey.clone(),
        dock_hotkey: inner.config.dock.hotkey.clone(),
        catalog_ready,
        settings: crate::settings::build(&inner.config, catalog_busy, scanned_at, &users),
    }
}

fn item_view(item: &Item, lookup: &Lookup<'_>, recent: &RecentList, catalog_ready: bool) -> ItemView {
    let (kind, icon, missing) = match &item.target {
        Target::StoreApp { .. } | Target::Win32App { .. } => {
            let app = lookup.find(item);
            ("app", app.and_then(|a| a.icon.clone()), catalog_ready && app.is_none())
        }
        Target::Folder { path } => ("folder", None, !Path::new(path).is_dir()),
        Target::Script { path } => ("script", None, !Path::new(path).is_file()),
    };
    let usage = recent.usage_of(&item.id);
    ItemView {
        id: item.id.clone(),
        name: item.name.clone(),
        kind,
        icon,
        missing,
        launch_count: usage.count,
        last_used_at: usage.last_at,
    }
}

/// Pushes the current state to every window.
pub fn emit<R: tauri::Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let _ = app.emit(EVENT_HUB, build(&state));
    // The dock shows sets and pinned items too.
    crate::dock::refresh();
}

#[tauri::command]
pub fn hub_state(state: State<'_, AppState>) -> HubState {
    build(&state)
}

/// Launches one item and records it for Recent.
#[tauri::command]
pub async fn launch_item(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    let item = state.find_item(&id).ok_or_else(|| format!("unknown item {id}"))?;
    zuno_core::launch::launch(&item)?;
    state.record_recent(&item);
    emit(&app);
    Ok(())
}

#[tauri::command]
pub fn pin_item(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    let item = state.find_item(&id).ok_or_else(|| format!("unknown item {id}"))?;
    state.edit_config(|c| c.pin(item));
    emit(&app);
    Ok(())
}

#[tauri::command]
pub fn unpin_item(app: AppHandle, state: State<'_, AppState>, id: String) {
    state.edit_config(|c| c.unpin(&id));
    emit(&app);
}

/// Drag or Move left/right in the Pinned grid: `key` is an item id or `set:<id>`.
#[tauri::command]
pub fn move_pinned(app: AppHandle, state: State<'_, AppState>, key: String, to: usize) {
    state.edit_config(|c| c.move_pinned(&key, to));
    emit(&app);
}

#[tauri::command]
pub fn hide_app(app: AppHandle, state: State<'_, AppState>, id: String) {
    state.edit_config(|c| c.hide_app(&id));
    emit(&app);
}

#[tauri::command]
pub fn unhide_app(app: AppHandle, state: State<'_, AppState>, id: String) {
    state.edit_config(|c| c.unhide_app(&id));
    emit(&app);
}

/// Creates an empty set, pinned as a folder tile; returns its id so the UI can open it.
#[tauri::command]
pub fn create_set(app: AppHandle, state: State<'_, AppState>) -> String {
    let name = state.text("set.new");
    let id = state.edit_config(|c| c.create_set(&name));
    emit(&app);
    id
}

#[tauri::command]
pub fn rename_set(app: AppHandle, state: State<'_, AppState>, set_id: String, name: String) {
    state.edit_config(|c| c.rename_set(&set_id, &name));
    emit(&app);
}

#[tauri::command]
pub fn delete_set(app: AppHandle, state: State<'_, AppState>, set_id: String) {
    state.edit_config(|c| c.delete_set(&set_id));
    emit(&app);
}

#[tauri::command]
pub fn add_to_set(app: AppHandle, state: State<'_, AppState>, set_id: String, item_id: String) -> Result<(), String> {
    let item = state.find_item(&item_id).ok_or_else(|| format!("unknown item {item_id}"))?;
    state.edit_config(|c| c.add_to_set(&set_id, item));
    emit(&app);
    Ok(())
}

#[tauri::command]
pub fn remove_from_set(app: AppHandle, state: State<'_, AppState>, set_id: String, item_id: String) {
    state.edit_config(|c| c.remove_from_set(&set_id, &item_id));
    emit(&app);
}

/// Where a picked folder or script goes.
#[derive(serde::Deserialize)]
#[serde(tag = "to", rename_all = "camelCase")]
pub enum Destination {
    Pinned,
    #[serde(rename_all = "camelCase")]
    Set {
        set_id: String,
    },
}

/// Asks for a folder or script with the native dialog and adds it. Returns false on cancel.
#[tauri::command]
pub async fn add_path(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    kind: String,
    destination: Destination,
) -> Result<bool, String> {
    let (pick_kind, title_key) = match kind.as_str() {
        "folder" => (PickKind::Folder, "dialog.pick.folder"),
        "script" => (PickKind::Script, "dialog.pick.script"),
        other => return Err(format!("unknown kind {other}")),
    };
    let owner = window.hwnd().map_or(0, |h| h.0 as isize);
    let Some(path) = dialog::pick(pick_kind, owner, &state.text(title_key)) else { return Ok(false) };
    let item = if pick_kind == PickKind::Folder { Item::folder(&path) } else { Item::script(&path) };
    state.edit_config(|c| match &destination {
        Destination::Pinned => c.pin(item),
        Destination::Set { set_id } => c.add_to_set(set_id, item),
    });
    emit(&app);
    Ok(true)
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Section {
    Recent,
    AllApps,
}

/// Changes one optional section's visibility and/or collapsed state.
#[tauri::command]
pub fn set_section(
    app: AppHandle,
    state: State<'_, AppState>,
    section: Section,
    visible: Option<bool>,
    collapsed: Option<bool>,
) {
    state.edit_config(|c| {
        let prefs: &mut SectionPrefs = match section {
            Section::Recent => &mut c.hub.recent,
            Section::AllApps => &mut c.hub.all_apps,
        };
        if let Some(v) = visible {
            prefs.visible = v;
        }
        if let Some(v) = collapsed {
            prefs.collapsed = v;
        }
    });
    emit(&app);
}

/// Expands the widgets panel or folds it into the icon rail. The window grows or shrinks by the
/// panel's width difference only, keeping its left edge and the size the user gave it.
/// Async so the hub state is rebuilt off the UI thread; the resize itself runs there.
#[tauri::command]
pub async fn set_widgets_collapsed(app: AppHandle, state: State<'_, AppState>, collapsed: bool) -> Result<(), ()> {
    let delta = state.edit_config(|c| {
        let before = c.hub.widgets.width();
        c.hub.widgets.collapsed = collapsed;
        (c.hub.widgets.width() - before) * c.appearance.zoom()
    });
    crate::surfaces::resize_main_by(&app, delta);
    emit(&app);
    Ok(())
}

/// Validates by registering first; the saved hotkey only changes if Windows accepted it.
#[tauri::command]
pub fn set_hotkey(app: AppHandle, state: State<'_, AppState>, accelerator: String) -> Result<(), String> {
    let previous = state.lock().config.general.hotkey.clone();
    if let Err(e) = hotkey::register(&app, &accelerator) {
        let _ = hotkey::register(&app, &previous);
        return Err(e);
    }
    state.edit_config(|c| c.general.hotkey = accelerator);
    emit(&app);
    Ok(())
}

/// Esc with nothing left to close hides Zuno, like the Start menu.
#[tauri::command]
pub fn hide_main(app: AppHandle) {
    surfaces::hide_all(&app);
}

#[tauri::command]
pub fn minimize_main(app: AppHandle) {
    surfaces::minimize_main(&app);
}

#[tauri::command]
pub fn toggle_maximize_main(app: AppHandle) -> bool {
    surfaces::toggle_maximize_main(&app)
}

#[tauri::command]
pub fn is_main_maximized(app: AppHandle) -> bool {
    surfaces::is_main_maximized(&app)
}

#[tauri::command]
pub fn refresh_catalog(app: AppHandle) {
    catalog::reconcile_in_background(&app, "requested by the UI");
}

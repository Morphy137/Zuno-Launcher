//! IPC surface used by the UI. Sync commands run on the main thread, where window and
//! WebView2 calls are valid.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use zuno_core::{
    geometry::{DOCK, DOCK_PAD},
    i18n::LanguagePref,
    theme::Material,
};

use crate::{
    state::{AppState, LocalePayload},
    surfaces, tray,
};

pub const EVENT_LOCALE: &str = "zuno://locale";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemePayload {
    id: String,
    scheme: String,
    material: Material,
    icon_mode: String,
    variables: Vec<(String, String)>,
}

#[derive(Serialize)]
pub struct NotchPayload {
    path: String,
    width: f64,
    height: f64,
    pad: f64,
}

#[derive(Serialize)]
pub struct Bootstrap {
    locale: LocalePayload,
    theme: ThemePayload,
    notch: Option<NotchPayload>,
}

#[tauri::command]
pub fn bootstrap(window: WebviewWindow, state: State<'_, AppState>) -> Bootstrap {
    let is_dock = window.label() == surfaces::DOCK_LABEL;
    let theme = &state.theme;
    Bootstrap {
        locale: state.locale(),
        theme: ThemePayload {
            id: theme.id.clone(),
            scheme: theme.scheme.clone(),
            material: if is_dock { theme.material.dock } else { theme.material.window },
            icon_mode: theme.icon_mode.clone(),
            variables: theme.css_variables(),
        },
        notch: is_dock.then(|| NotchPayload {
            path: DOCK.svg_path(),
            width: DOCK.width,
            height: DOCK.height,
            pad: DOCK_PAD,
        }),
    }
}

/// The page rendered: a window that is still hidden can be suspended now.
#[tauri::command]
pub fn ready(window: WebviewWindow) {
    if !window.is_visible().unwrap_or(true) {
        surfaces::suspend(&window);
    }
}

#[tauri::command]
pub fn set_language(app: AppHandle, state: State<'_, AppState>, pref: LanguagePref) -> Result<(), String> {
    let locale = state.set_language(pref).map_err(|e| e.to_string())?;
    tray::relabel(&app);
    if let Some(main) = app.get_webview_window(surfaces::MAIN) {
        let _ = main.set_title(&state.text("main.title"));
    }
    app.emit(EVENT_LOCALE, locale).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn report_paint(kind: String) {
    crate::perf::report(&kind);
}

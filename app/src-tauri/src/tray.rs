//! Tray icon with localized Show / Quit.

use tauri::{
    AppHandle, Manager, Runtime,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
};

use crate::{state::AppState, surfaces};

const SHOW: &str = "show";
const QUIT: &str = "quit";

/// Handles kept to relabel the tray when the language changes.
pub struct Tray<R: Runtime> {
    icon: TrayIcon<R>,
    show: MenuItem<R>,
    quit: MenuItem<R>,
}

pub fn create<R: Runtime>(app: &AppHandle<R>, state: &AppState) -> tauri::Result<Tray<R>> {
    let show = MenuItem::with_id(app, SHOW, state.text("tray.show"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT, state.text("tray.quit"), true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &PredefinedMenuItem::separator(app)?, &quit])?;
    let mut builder = TrayIconBuilder::with_id("zuno")
        .tooltip(state.text("tray.tooltip"))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            SHOW => surfaces::show_all(app),
            QUIT => {
                crate::surfaces::before_exit(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                surfaces::show_all(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let icon = builder.build(app)?;
    Ok(Tray { icon, show, quit })
}

impl<R: Runtime> Tray<R> {
    pub fn relabel(&self, state: &AppState) -> tauri::Result<()> {
        self.show.set_text(state.text("tray.show"))?;
        self.quit.set_text(state.text("tray.quit"))?;
        self.icon.set_tooltip(Some(state.text("tray.tooltip")))
    }
}

pub fn relabel<R: Runtime>(app: &AppHandle<R>) {
    if let (Some(tray), Some(state)) = (app.try_state::<Tray<R>>(), app.try_state::<AppState>()) {
        let _ = tray.relabel(&state);
    }
}

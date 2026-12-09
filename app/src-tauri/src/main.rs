#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod appearance;
mod catalog;
mod commands;
mod dock;
mod hotkey;
mod hub;
mod motion;
mod perf;
mod sets;
mod settings;
mod state;
mod surfaces;
mod tray;
mod webview;
mod widgets;

use tauri::{Manager, WindowEvent};

use state::AppState;

fn main() {
    perf::mark_start();
    // The catalog helper is this same executable: it scans, writes the cache and exits without
    // ever creating a window or a webview.
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = zuno_core::catalog::helper::run_if_requested(&args) {
        std::process::exit(code);
    }

    let open_settings = args.iter().any(|a| a == surfaces::ARG_SETTINGS);
    let mut builder = tauri::Builder::default();
    // `ZUNO_ISOLATED=1` (with its own APPDATA/LOCALAPPDATA) runs a second, independent instance
    // for automated checks next to the user's own Zuno.
    if std::env::var_os("ZUNO_ISOLATED").is_none() {
        // Must be the first plugin: a second launch only shows the running instance.
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == surfaces::ARG_SETTINGS) {
                surfaces::request_settings(app);
            }
            surfaces::show_all(app);
        }));
    }
    builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .register_uri_scheme_protocol(catalog::ICON_SCHEME, |ctx, request| {
            catalog::serve_icon(ctx.app_handle(), request.uri().path())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::ready,
            commands::set_language,
            hub::hub_state,
            hub::launch_item,
            sets::launch_set,
            sets::arrange_set,
            sets::save_layout,
            sets::clear_layout,
            hub::pin_item,
            hub::move_pinned,
            hub::hide_app,
            hub::unhide_app,
            widgets::hub_media,
            widgets::add_widget,
            widgets::remove_widget,
            widgets::move_widget,
            widgets::save_subscription,
            widgets::remove_subscription,
            hub::unpin_item,
            hub::create_set,
            hub::rename_set,
            hub::delete_set,
            hub::add_to_set,
            hub::remove_from_set,
            hub::add_path,
            hub::set_section,
            hub::set_widgets_collapsed,
            hub::set_hotkey,
            hub::hide_main,
            hub::minimize_main,
            hub::toggle_maximize_main,
            hub::is_main_maximized,
            hub::refresh_catalog,
            commands::report_paint,
            surfaces::main_painted,
            surfaces::take_settings_request,
            dock::dock_state,
            dock::dock_mode,
            dock::dock_shape,
            dock::dock_pointer,
            dock::dock_collapsed,
            dock::dock_switch,
            dock::dock_activate,
            dock::dock_open_main,
            dock::dock_media,
            dock::dock_windows,
            dock::dock_previews,
            dock::dock_focus_window,
            dock::dock_new_window,
            dock::dock_close_windows,
            dock::set_dock_hotkey,
            settings::set_start_with_windows,
            settings::set_dock_option,
            settings::set_dock_sections,
            settings::export_settings,
            settings::import_settings,
            settings::reset_settings,
            settings::open_config_folder,
            settings::open_project_page,
            appearance::set_theme,
            appearance::set_appearance,
            appearance::reset_personalization,
            appearance::save_theme,
            appearance::duplicate_theme,
            appearance::delete_theme,
            appearance::export_theme,
            appearance::import_theme,
            appearance::set_ui_scale,
        ])
        .on_window_event(|window, event| {
            // Closing the hub only hides Zuno; Quit lives in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.label() == surfaces::MAIN
            {
                api.prevent_close();
                surfaces::hide_all(window.app_handle());
            }
        })
        .setup(move |app| {
            // State is managed before any window exists: pages call `bootstrap` as soon as they load.
            app.manage(AppState::load());
            let handle = app.handle();
            let state = handle.state::<AppState>();
            surfaces::create_main(handle, &state.text("main.title"), &state.window_theme())?;
            dock::create(handle, &state.text("dock.label"))?;
            app.manage(tray::create(handle, &state)?);
            hotkey::register_saved(handle);
            catalog::start_watchers(handle);
            catalog::reconcile_in_background(handle, "startup");
            if open_settings {
                surfaces::request_settings(handle);
                surfaces::show_all(handle);
            }
            if state.is_first_run() {
                // Persist once so the welcome window only appears on the very first start.
                state.edit_config(|_| ());
                surfaces::show_all(handle);
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to run Zuno");
}

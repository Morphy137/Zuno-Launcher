//! Zuno Launcher: the dock, the hub with Settings and the desktop widgets on GPUI.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod catalog;
#[cfg(windows)]
mod dock;
#[cfg(windows)]
mod hotkeys;
#[cfg(windows)]
mod hub;
#[cfg(windows)]
mod perf;
#[cfg(windows)]
mod state;
#[cfg(windows)]
mod watch;
#[cfg(windows)]
mod widgets;

#[cfg(windows)]
fn main() {
    use zuno_shell::{Instance, ShellService, gpui::App, gpui_platform, instance};
    use zuno_ui::{Assets, Theme};

    const INSTANCE: &str = "Zuno";

    // Settings › Apps › Refresh runs the catalog scan in a copy of this executable.
    let full_args: Vec<String> = std::env::args().collect();
    if let Some(code) = zuno_core::catalog::helper::run_if_requested(&full_args) {
        std::process::exit(code);
    }
    perf::mark_start();
    zuno_shell::init_process();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let guard = match instance::acquire(INSTANCE) {
        Ok(Instance::Primary(guard)) => guard,
        Ok(Instance::Secondary) => {
            instance::activate_running(INSTANCE, &args);
            return;
        }
        Err(e) => {
            eprintln!("single instance check failed: {e:?}");
            return;
        }
    };
    let store = state::Store::load();
    let themes = store.themes();
    let language = store.language();

    gpui_platform::application().with_assets(Assets::with_default_catalog()).run(move |cx: &mut App| {
        zuno_ui::init(themes.window, language, cx);
        cx.set_global(dock::DockTheme(Theme::new(themes.dock, &cx.text_system().all_font_names())));
        cx.set_global(store);
        let (service, events) = match ShellService::start(Some(&guard), Some(app::tray_options(cx))) {
            Ok(started) => started,
            Err(e) => {
                eprintln!("shell service failed: {e:?}");
                cx.quit();
                return;
            }
        };
        app::run(cx, guard, service, events);
    });
}

#[cfg(not(windows))]
fn main() {}

//! Zuno Launcher: the dock, the hub with Settings and the desktop widgets on GPUI.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(all(windows, any(feature = "agent-usage", feature = "agents", feature = "discord", feature = "service-status")))]
mod brand;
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
mod picture;
#[cfg(windows)]
mod state;
#[cfg(windows)]
mod toast;
#[cfg(windows)]
mod watch;
#[cfg(windows)]
mod widgets;

#[cfg(windows)]
fn main() {
    use zuno_shell::{Instance, ShellService, gpui::App, gpui_platform, instance};
    use zuno_ui::{Assets, Theme};

    // Dev only: `ZUNO_ISOLATED=<tag>` runs a second Zuno next to the user's own (see README).
    let instance_name = instance::instance_name(std::env::var_os("ZUNO_ISOLATED").as_deref());
    let instance_name = instance_name.as_str();

    // Settings › Apps › Refresh runs the catalog scan in a copy of this executable.
    let full_args: Vec<String> = std::env::args().collect();
    if let Some(code) = zuno_core::catalog::helper::run_if_requested(&full_args) {
        std::process::exit(code);
    }
    // An agent's hook: hand the event to the running Zuno and leave (never starts the app).
    #[cfg(feature = "agents")]
    if let Some(code) = zuno_core::agents::helper::run_if_requested(&full_args) {
        std::process::exit(code);
    }
    perf::mark_start();
    zuno_shell::init_process();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let guard = match instance::acquire(instance_name) {
        // Nothing to quit.
        Ok(Instance::Primary(_)) if args.iter().any(|a| a == app::QUIT_ARG) => return,
        Ok(Instance::Primary(guard)) => guard,
        Ok(Instance::Secondary) => {
            if !instance::activate_running(instance_name, &args) {
                eprintln!("the running instance {instance_name} did not answer");
            }
            return;
        }
        Err(e) => {
            eprintln!("single instance check failed: {e:?}");
            return;
        }
    };
    // Only the primary: a later launch must not undo the running instance's focus session.
    zuno_core::focus::native::restore_leftover();
    let store = state::Store::load();
    let themes = store.themes();
    let language = store.language();

    gpui_platform::application().with_assets(Assets::with_default_catalog()).run(move |cx: &mut App| {
        zuno_ui::init(themes.window, language, cx);
        let percent = store.config.appearance.widget_scale;
        Theme::set_widget_scale(
            if zuno_core::config::UI_SCALES.contains(&percent) { percent as f32 / 100.0 } else { 1.0 },
            cx,
        );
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

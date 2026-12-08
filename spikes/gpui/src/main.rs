//! GPUI feasibility spike for Zuno (throwaway). See FINDINGS.md.
//!
//! `spike-gpui [--no-dock] [--hub] [--hub-hidden] [--widgets N] [--tick] [--no-progman]`
//! Hotkeys: Ctrl+Alt+G dock, Ctrl+Alt+H hub, Ctrl+Alt+Q quit.

mod catalog;
mod dock;
mod hub;
mod motion;
mod widgets;
mod win;

use gpui::*;

struct Args {
    dock: bool,
    hub: Option<bool>,
    widgets: usize,
    tick: bool,
    progman: bool,
}

fn args() -> Args {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| argv.iter().any(|a| a == flag);
    let widgets = argv.iter().position(|a| a == "--widgets").and_then(|i| argv.get(i + 1)).and_then(|n| n.parse().ok()).unwrap_or(0);
    Args {
        dock: !has("--no-dock"),
        hub: if has("--hub") { Some(true) } else if has("--hub-hidden") { Some(false) } else { None },
        widgets,
        tick: has("--tick"),
        progman: !has("--no-progman"),
    }
}

fn main() {
    let _ = win::since_process_start();
    let args = args();
    let (tx, rx) = async_channel::unbounded();
    win::spawn_hotkeys(tx);

    gpui_platform::application().run(move |cx: &mut App| {
        let apps = catalog::load();
        win::log(&format!("start apps={} catalog_ms={}", apps.len(), win::since_process_start().as_millis()));
        let dock_apps = catalog::dock_apps(&apps);
        let with_shadow = args.dock && std::env::var("SPIKE_SHADOW").as_deref() != Ok("none");
        let shadow_task = with_shadow.then(|| dock::DockShadow::open(cx, dock_apps.len()));
        let hub_task = args.hub.map(|show| hub::Hub::open(cx, apps.clone(), show));
        let widget_tasks: Vec<_> = (0..args.widgets).map(|i| widgets::open(cx, i, args.tick && i == 0, args.progman)).collect();

        cx.spawn(async move |cx| {
            // The shadow window opens first so the dock (also topmost) stacks above it.
            let shadow = match shadow_task {
                Some(t) => t.await.ok(),
                None => None,
            };
            let dock = if args.dock { cx.update(|cx| dock::Dock::open(cx, dock_apps)).await.ok() } else { None };
            if let (Some(dock), Some(shadow)) = (&dock, shadow) {
                let _ = cx.update(|cx| {
                    let entity = shadow.update(cx, |_, _, cx| cx.entity())?;
                    dock.update(cx, |d, _, _| d.shadow = Some(entity))
                });
            }
            let hub = match hub_task {
                Some(t) => t.await.ok(),
                None => None,
            };
            let mut widget_handles = Vec::new();
            for t in widget_tasks {
                widget_handles.push(t.await);
            }
            win::log(&format!("windows_open_ms={} widgets={}", win::since_process_start().as_millis(), widget_handles.iter().filter(|w| w.is_ok()).count()));

            while let Ok((key, pressed)) = rx.recv().await {
                cx.update(|cx| match key {
                    win::Hotkey::Dock => {
                        if let Some(dock) = &dock {
                            let _ = dock.update(cx, |dock, _, cx| dock.toggle(pressed, cx));
                        }
                    }
                    win::Hotkey::Hub => {
                        if let Some(hub) = &hub {
                            let _ = hub.update(cx, |hub, window, cx| hub.toggle(pressed, window, cx));
                        }
                    }
                    win::Hotkey::Quit => cx.quit(),
                });
            }
        })
        .detach();
    });
}

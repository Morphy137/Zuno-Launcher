//! Opens one surface of each kind with placeholder content to check the shell on screen:
//! the native micro notch (hover or click it to reveal the dock), the dock and its shadow, the hub
//! (hidden until its hotkey, the tray icon or a second launch) and desktop widgets.
//!
//! `cargo run -p zuno-shell --example shell_demo --release -- [--hub] [--widgets N] [--quit-after S]`
//! Hotkeys: Ctrl+Alt+G dock, Ctrl+Alt+H hub, Ctrl+Alt+Q quit (not Zuno's own, so it runs next to
//! an installed Zuno). Tray: click shows the hub; the menu has Show / Quit.

use std::time::Duration;

use zuno_core::{
    dock::notch::{Notch, NotchEvent},
    geometry::{self, NotchSpec, Shadow},
    i18n::{self, LanguagePref, Messages},
    platform,
};
use zuno_shell::{
    Accelerator, Instance, Region, Shape, ShellEvent, ShellService, Surface, SurfaceKind, SurfaceOptions, TrayIcon,
    TrayItem, TrayOptions,
    gpui::{prelude::FluentBuilder, *},
    gpui_platform, instance,
};

const INSTANCE: &str = "ShellDemo";
const DOCK_HEIGHT: f32 = 124.;
const BODY_WIDTH: f32 = 420.;
const WIDGET: Size<Pixels> = Size { width: px(220.), height: px(96.) };

const HOTKEY_DOCK: u32 = 1;
const HOTKEY_HUB: u32 = 2;
const HOTKEY_QUIT: u32 = 3;
const MENU_SHOW: u32 = 1;
const MENU_QUIT: u32 = 2;

struct Args {
    hub: bool,
    widgets: usize,
    quit_after: Option<u64>,
}

fn args() -> Args {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let value =
        |flag: &str| -> Option<u64> { argv.iter().position(|a| a == flag).and_then(|i| argv.get(i + 1)?.parse().ok()) };
    Args {
        hub: argv.iter().any(|a| a == "--hub"),
        widgets: value("--widgets").unwrap_or(2) as usize,
        quit_after: value("--quit-after"),
    }
}

fn hex(c: u32) -> Hsla {
    rgba(c).into()
}

fn spec() -> NotchSpec {
    NotchSpec::dock(f64::from(BODY_WIDTH))
}

struct Dock {
    surface: Surface,
    width: f32,
    expanded: bool,
}

impl Render for Dock {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let s = spec();
        div().size_full().when(self.expanded, |root| {
            root.child(
                div()
                    .absolute()
                    .left(px((self.width - BODY_WIDTH) / 2. + s.shoulder as f32))
                    .top_0()
                    .w(px(BODY_WIDTH - 2. * s.shoulder as f32))
                    .h(px(s.height as f32))
                    .rounded_b(px(s.corner as f32))
                    .bg(hex(0xF3F5F8F2))
                    .border_b_1()
                    .border_color(hex(0x1B263B1F))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(10.))
                    .children((0..6).map(|i| {
                        div().id(i).size(px(24.)).rounded(px(6.)).bg(hex(0x2F6BEB99)).hover(|s| s.bg(hex(0x2F6BEBFF)))
                    })),
            )
        })
    }
}

struct DockShadow {
    width: f32,
    visible: bool,
}

impl Render for DockShadow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let s = spec();
        div().size_full().when(self.visible, |root| {
            root.child(
                div()
                    .absolute()
                    .left(px((self.width - BODY_WIDTH) / 2. + s.shoulder as f32))
                    .top(px(-(s.corner as f32)))
                    .w(px(BODY_WIDTH - 2. * s.shoulder as f32))
                    .h(px((s.height + s.corner) as f32))
                    .rounded(px(s.corner as f32))
                    .shadow(vec![BoxShadow::new(px(0.), px(12.), hex(0x0F172A38)).blur_radius(px(32.))]),
            )
        })
    }
}

struct Hub {
    surface: Surface,
}

impl Render for Hub {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let control = |id: &'static str, area: WindowControlArea| {
            div().id(id).w(px(46.)).h_full().hover(|s| s.bg(hex(0x1B263B14))).window_control_area(area)
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(34.))
                    .w_full()
                    .flex()
                    .child(div().id("drag").flex_grow(1.).h_full().window_control_area(WindowControlArea::Drag))
                    .child(control("min", WindowControlArea::Min))
                    .child(control("max", WindowControlArea::Max))
                    .child(control("close", WindowControlArea::Close)),
            )
            .child(
                div()
                    .flex_grow(1.)
                    .p(px(24.))
                    .flex()
                    .flex_wrap()
                    .gap(px(12.))
                    .children((0..12).map(|i| div().id(i).w(px(96.)).h(px(72.)).rounded(px(8.)).bg(hex(0xFFFFFF99)))),
            )
    }
}

struct Widget;

impl Render for Widget {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().p(px(4.)).child(
            div()
                .id("card")
                .size_full()
                .rounded(px(8.))
                .bg(hex(0xFBFCFDF2))
                .border_1()
                .border_color(hex(0x1B263B1A))
                .shadow(vec![BoxShadow::new(px(0.), px(1.), hex(0x0F172A1F)).blur_radius(px(3.))])
                // Dragging anywhere on the card moves the window natively (HTCAPTION).
                .window_control_area(WindowControlArea::Drag),
        )
    }
}

fn main() {
    zuno_shell::init_process();
    let launch_args: Vec<String> = std::env::args().skip(1).collect();
    let guard = match instance::acquire(INSTANCE).expect("instance mutex") {
        Instance::Primary(guard) => guard,
        Instance::Secondary => {
            let delivered = instance::activate_running(INSTANCE, &launch_args);
            eprintln!("already running; activation delivered: {delivered}");
            return;
        }
    };
    let args = args();
    let messages = Messages::new(i18n::resolve(LanguagePref::System, &platform::user_ui_languages()));
    let tray = TrayOptions {
        tooltip: messages.get("tray.tooltip").to_string(),
        icon: TrayIcon::Application,
        menu: vec![
            TrayItem::Action { id: MENU_SHOW, label: messages.get("tray.show").to_string() },
            TrayItem::Separator,
            TrayItem::Action { id: MENU_QUIT, label: messages.get("tray.quit").to_string() },
        ],
    };
    let (service, events) = ShellService::start(Some(&guard), Some(tray)).expect("shell service");
    for (id, accelerator) in [(HOTKEY_DOCK, "ctrl+alt+g"), (HOTKEY_HUB, "ctrl+alt+h"), (HOTKEY_QUIT, "ctrl+alt+q")] {
        let accelerator: Accelerator = accelerator.parse().expect("valid accelerator");
        if let Err(e) = service.register_hotkey(id, accelerator) {
            eprintln!("hotkey {id}: {e}");
        }
    }
    let title = messages.get("tray.tooltip").to_string();

    gpui_platform::application().run(move |cx: &mut App| {
        let display = cx.primary_display().expect("primary display");
        let db = display.bounds();
        let width = f32::from(db.size.width);
        let strip = Bounds::new(db.origin, size(db.size.width, px(DOCK_HEIGHT)));

        // The native micro notch, as the Tauri dock draws it.
        let (notch_tx, notch_rx) = async_channel::unbounded();
        let notch = Notch::create(move |event| {
            let _ = notch_tx.try_send(event);
        })
        .expect("notch window");
        let monitor = platform::primary_monitor();
        let shadow = Shadow { offset_y: 1.0, blur: 3.0, color: [0, 0, 0, 0x1A] };
        let bitmap = geometry::micro_notch_bitmap(monitor.scale, 120.0, [0xF3, 0xF3, 0xF3, 0xCC], &shadow);
        let x = monitor.rect.left + (monitor.rect.width() - bitmap.width) / 2;
        if let Err(e) = notch.window().update(x, monitor.rect.top, &bitmap, 255) {
            eprintln!("notch paint failed: {e:?}");
        }
        notch.window().show(None);

        // The shadow opens first so the dock (also topmost) stacks above it.
        let shadow_task = Surface::open(
            cx,
            SurfaceOptions::new(SurfaceKind::DockShadow, strip).on_display(display.id()),
            move |_, _, _| DockShadow { width, visible: false },
        );
        let mut hub_options =
            SurfaceOptions::new(SurfaceKind::Hub, Bounds::centered(None, size(px(860.), px(600.)), cx))
                .title(title)
                .min_size(size(px(580.), px(400.)));
        if !args.hub {
            hub_options = hub_options.hidden();
        }
        let hub_task = Surface::open(cx, hub_options, |surface, window, cx| {
            // Closing hides: the hub lives as long as the app.
            let hider = surface.clone();
            window.on_window_should_close(cx, move |_, _| {
                hider.hide();
                false
            });
            Hub { surface }
        });
        let widget_tasks: Vec<_> = (0..args.widgets)
            .map(|i| {
                let origin = point(
                    db.origin.x + db.size.width - WIDGET.width - px(16.),
                    db.origin.y + px(160.) + (WIDGET.height + px(14.)) * i as f32,
                );
                Surface::open(cx, SurfaceOptions::new(SurfaceKind::Widget, Bounds::new(origin, WIDGET)), |_, _, _| {
                    Widget
                })
            })
            .collect();

        // One input stream for the UI: shell service events and notch events.
        let (input_tx, input) = async_channel::unbounded();
        let forward = input_tx.clone();
        cx.background_spawn(async move {
            while let Ok(event) = events.recv().await {
                if forward.send(Input::Shell(event)).await.is_err() {
                    break;
                }
            }
        })
        .detach();
        let forward = input_tx.clone();
        cx.background_spawn(async move {
            while let Ok(event) = notch_rx.recv().await {
                if forward.send(Input::Notch(event)).await.is_err() {
                    break;
                }
            }
        })
        .detach();
        if let Some(seconds) = args.quit_after {
            let quit = input_tx.clone();
            cx.background_spawn(async move {
                smol_timer(Duration::from_secs(seconds)).await;
                let _ = quit.send(Input::Quit).await;
            })
            .detach();
        }

        cx.spawn(async move |cx| {
            let shadow = shadow_task.await.expect("dock shadow");
            let dock = cx
                .update(|cx| {
                    let options = SurfaceOptions::new(SurfaceKind::Dock, strip).on_display(display.id());
                    Surface::open(cx, options, move |surface, _, _| Dock { surface, width, expanded: false })
                })
                .await
                .expect("dock");
            let hub = hub_task.await.expect("hub");
            for task in widget_tasks {
                task.await.expect("widget");
            }
            eprintln!("all surfaces open");

            let mut service = Some(service);
            while let Ok(input) = input.recv().await {
                let quit = cx.update(|cx| {
                    let set_dock = |expanded: Option<bool>, cx: &mut App| {
                        let _ = dock.update(cx, |dock, _, cx| {
                            dock.expanded = expanded.unwrap_or(!dock.expanded);
                            let region = if dock.expanded {
                                let x = (dock.width - BODY_WIDTH) / 2.;
                                Region::new([Shape::Notch { spec: spec(), x, margin: 1. }])
                            } else {
                                Region::default()
                            };
                            dock.surface.set_region(region);
                            if dock.expanded {
                                notch.window().hide()
                            } else {
                                notch.window().show(None)
                            }
                            let visible = dock.expanded;
                            let _ = shadow.update(cx, |s, _, cx| {
                                s.visible = visible;
                                cx.notify();
                            });
                            cx.notify();
                        });
                    };
                    let show_hub = |toggle: bool, cx: &mut App| {
                        let _ = hub.update(cx, |hub, window, _| {
                            if toggle && hub.surface.is_visible() {
                                hub.surface.hide()
                            } else {
                                hub.surface.show(window)
                            }
                        });
                    };
                    match input {
                        Input::Notch(NotchEvent::Hover | NotchEvent::Click) => set_dock(Some(true), cx),
                        Input::Notch(_) => {}
                        Input::Shell(ShellEvent::Hotkey(HOTKEY_DOCK)) => set_dock(None, cx),
                        Input::Shell(ShellEvent::Hotkey(HOTKEY_HUB)) => show_hub(true, cx),
                        Input::Shell(ShellEvent::TrayActivated | ShellEvent::TrayMenu(MENU_SHOW)) => {
                            show_hub(false, cx)
                        }
                        Input::Shell(ShellEvent::SecondInstance(args)) => {
                            eprintln!("second instance: {args:?}");
                            show_hub(false, cx);
                        }
                        Input::Shell(ShellEvent::Hotkey(HOTKEY_QUIT) | ShellEvent::TrayMenu(MENU_QUIT))
                        | Input::Quit => {
                            return true;
                        }
                        Input::Shell(_) => {}
                    }
                    false
                });
                if quit {
                    // Removes the tray icon and the hotkeys before the process ends.
                    service.take();
                    cx.update(|cx| cx.quit());
                    break;
                }
            }
            drop(guard);
        })
        .detach();
    });
}

enum Input {
    Shell(ShellEvent),
    Notch(NotchEvent),
    Quit,
}

async fn smol_timer(duration: Duration) {
    let (tx, rx) = async_channel::bounded::<()>(1);
    std::thread::spawn(move || {
        std::thread::sleep(duration);
        let _ = tx.send_blocking(());
    });
    let _ = rx.recv().await;
}

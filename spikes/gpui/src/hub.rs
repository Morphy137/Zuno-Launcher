//! Hub: Mica window with a custom titlebar, a search box and a 200-tile scrolling grid.

use std::time::Instant;

use gpui::*;
use windows::Win32::Foundation::HWND;

use crate::{catalog::AppEntry, win};

const COLS: usize = 6;
const TILE_W: f32 = 118.;
const TILE_H: f32 = 84.;

pub struct Hub {
    apps: Vec<AppEntry>,
    query: String,
    focus: FocusHandle,
    hwnd: Option<HWND>,
    first_frame_logged: bool,
    pending_show_log: Option<Instant>,
    shown_once: bool,
}

fn hex(c: u32) -> Hsla {
    rgba(c).into()
}

impl Hub {
    pub fn open(cx: &mut App, apps: Vec<AppEntry>, show: bool) -> Task<anyhow::Result<WindowHandle<Hub>>> {
        let bounds = Bounds::centered(None, size(px(860.), px(600.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: Some("Zuno (GPUI spike)".into()), appears_transparent: true, traffic_light_position: None }),
                focus: show,
                show,
                window_background: WindowBackgroundAppearance::MicaBackdrop,
                window_min_size: Some(size(px(580.), px(400.))),
                ..Default::default()
            },
            move |window, cx| {
                let hwnd = win::hwnd(window);
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    window.focus(&focus, cx);
                    Hub { apps, query: String::new(), focus, hwnd: Some(hwnd), first_frame_logged: false, pending_show_log: None, shown_once: show }
                })
            },
        )
    }

    pub fn toggle(&mut self, pressed: Instant, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hwnd) = self.hwnd else { return };
        if win::is_visible(hwnd) {
            win::hide(hwnd);
            win::log("hub_hidden");
        } else {
            self.pending_show_log = Some(pressed);
            if self.shown_once {
                win::show_activate(hwnd);
            } else {
                // A window opened hidden only gets its requested placement through GPUI's
                // activate (plain ShowWindow would show it at CW_USEDEFAULT size).
                window.activate_window();
            }
            self.shown_once = true;
            window.focus(&self.focus, cx);
            window.refresh();
        }
    }

    fn filtered(&self) -> Vec<usize> {
        let q = self.query.to_lowercase();
        // The catalog may hold fewer than 200 apps: repeat it to reach 200 tiles.
        (0..200).filter(|i| q.is_empty() || self.apps[i % self.apps.len().max(1)].name.to_lowercase().contains(&q)).collect()
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        match ks.key.as_str() {
            "backspace" => {
                self.query.pop();
            }
            "escape" => {
                if self.query.is_empty() {
                    self.toggle(Instant::now(), window, cx);
                    return;
                }
                self.query.clear();
            }
            _ => {
                if ks.modifiers.control || ks.modifiers.alt {
                    return;
                }
                match &ks.key_char {
                    Some(c) => self.query.push_str(c),
                    None => return,
                }
            }
        }
        cx.notify();
    }
}

impl Render for Hub {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.first_frame_logged {
            self.first_frame_logged = true;
            window.on_next_frame(|_, _| win::log(&format!("hub_first_frame_ms={}", win::since_process_start().as_millis())));
        }
        if let Some(pressed) = self.pending_show_log.take() {
            window.on_next_frame(move |_, _| win::log(&format!("hub_show_to_frame_ms={:.1}", pressed.elapsed().as_secs_f32() * 1000.)));
        }

        let items = self.filtered();
        let rows = items.len().div_ceil(COLS);
        let apps = self.apps.clone();
        let grid = uniform_list("grid", rows, move |range, _, _| {
            range
                .map(|row| {
                    let tiles = items[row * COLS..((row + 1) * COLS).min(items.len())].iter().map(|&i| {
                        let app = &apps[i % apps.len().max(1)];
                        let icon = match &app.icon {
                            Some(path) => img(path.clone()).size(px(32.)).into_any_element(),
                            None => div().size(px(32.)).rounded(px(6.)).bg(hex(0x2F6BEBFF)).into_any_element(),
                        };
                        div()
                            .id(("tile", i))
                            .w(px(TILE_W))
                            .h(px(TILE_H))
                            .rounded(px(6.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(6.))
                            .border_1()
                            .border_color(hex(0x00000000))
                            .hover(|s| s.bg(hex(0xFFFFFFB3)).border_color(hex(0x1B263B14)).shadow(vec![BoxShadow::new(px(0.), px(2.), hex(0x1B263B14)).blur_radius(px(6.))]))
                            .cursor_pointer()
                            .child(icon)
                            .child(div().w(px(TILE_W - 12.)).text_size(px(12.)).text_color(hex(0x1B263BFF)).text_center().truncate().child(app.name.clone()))
                    });
                    div().flex().gap(px(4.)).px(px(16.)).py(px(2.)).children(tiles)
                })
                .collect()
        })
        .flex_grow(1.);

        let search = div()
            .mx(px(16.))
            .my(px(10.))
            .h(px(34.))
            .px(px(12.))
            .rounded(px(4.))
            .bg(hex(0xFFFFFFD9))
            .border_1()
            .border_color(hex(0x1B263B1F))
            .border_b_2()
            .border_color(hex(0x2F6BEBFF))
            .flex()
            .items_center()
            .text_size(px(13.))
            .child(if self.query.is_empty() {
                div().text_color(hex(0x5B6475FF)).child("Type to search apps")
            } else {
                div().text_color(hex(0x1B263BFF)).child(format!("{}|", self.query))
            });

        let caption = |id: &'static str, glyph: &'static str, area: WindowControlArea| {
            div()
                .id(id)
                .w(px(46.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.))
                .text_color(hex(0x1B263BFF))
                .hover(|s| s.bg(if id == "close" { hex(0xC42B1CFF) } else { hex(0x0000000F) }))
                .window_control_area(area)
                .child(glyph)
        };
        let titlebar = div()
            .h(px(34.))
            .w_full()
            .flex()
            .items_center()
            .child(div().id("drag").flex_grow(1.).h_full().pl(px(14.)).flex().items_center().text_size(px(12.)).text_color(hex(0x1B263BFF)).window_control_area(WindowControlArea::Drag).child("Zuno"))
            .child(caption("min", "—", WindowControlArea::Min))
            .child(caption("max", "▢", WindowControlArea::Max))
            .child(
                div()
                    .id("close")
                    .w(px(46.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.))
                    .text_color(hex(0x1B263BFF))
                    .hover(|s| s.bg(hex(0xC42B1CFF)).text_color(hex(0xFFFFFFFF)))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle(Instant::now(), window, cx)))
                    .child("✕"),
            );

        div()
            .id("hub")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .flex()
            .flex_col()
            .font_family("Segoe UI")
            .bg(linear_gradient(180., linear_color_stop(hex(0xF6F7F980), 0.), linear_color_stop(hex(0xECEFF366), 1.)))
            .child(titlebar)
            .child(search)
            .child(grid)
    }
}

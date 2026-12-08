//! Desktop widgets: small clock cards, each its own window, pinned to the desktop (bottom of
//! the z-order, no taskbar/Alt+Tab entry, owned by Progman so Win+D leaves them) and draggable.

use std::time::Duration;

use gpui::*;
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::win;

const W: f32 = 220.;
const H: f32 = 96.;

pub struct ClockWidget {
    index: usize,
    ticking: bool,
}

fn hex(c: u32) -> Hsla {
    rgba(c).into()
}

pub fn open(cx: &mut App, index: usize, ticking: bool, owner_progman: bool) -> Task<anyhow::Result<WindowHandle<ClockWidget>>> {
    let display = cx.primary_display().expect("primary display");
    let db = display.bounds();
    // Columns of five from the right edge, above the taskbar.
    let col = index / 5;
    let row = index % 5;
    let origin = point(db.origin.x + db.size.width - px((W + 16.) * (col as f32 + 1.)), db.origin.y + px(140. + row as f32 * (H + 14.)));
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, size(px(W), px(H))))),
            titlebar: None,
            focus: false,
            show: true,
            kind: WindowKind::PopUp,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            inactive_frame_interval: None,
            ..Default::default()
        },
        move |window, cx| {
            let hwnd = win::hwnd(window);
            win::align_client(hwnd, (f32::from(origin.x) * window.scale_factor()) as i32, (f32::from(origin.y) * window.scale_factor()) as i32);
            win::pin_to_desktop(hwnd, owner_progman);
            cx.new(|cx| {
                if ticking {
                    cx.spawn(async move |this, cx| loop {
                        cx.background_executor().timer(Duration::from_secs(1)).await;
                        if this.update(cx, |_, cx| cx.notify()).is_err() {
                            break;
                        }
                    })
                    .detach();
                }
                ClockWidget { index, ticking }
            })
        },
    )
}

impl Render for ClockWidget {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = unsafe { GetLocalTime() };
        let time = if self.ticking {
            format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
        } else {
            format!("{:02}:{:02}", t.wHour, t.wMinute)
        };
        let progress = (t.wSecond as f32 / 59.).clamp(0., 1.);
        div()
            .id("widget")
            .size_full()
            .p(px(4.))
            .font_family("Segoe UI")
            .child(
                div()
                    .size_full()
                    .rounded(px(8.))
                    .bg(linear_gradient(180., linear_color_stop(hex(0xFBFCFDF2), 0.), linear_color_stop(hex(0xF4F6F9F2), 1.)))
                    .border_1()
                    .border_color(hex(0x1B263B1A))
                    .shadow(vec![BoxShadow::new(px(0.), px(1.), hex(0x0F172A1F)).blur_radius(px(3.))])
                    .px(px(14.))
                    .py(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    // Dragging anywhere on the card moves the window natively (HTCAPTION).
                    .window_control_area(WindowControlArea::Drag)
                    .child(div().text_size(px(11.)).text_color(hex(0x5B6475FF)).child(format!("Widget #{}", self.index + 1)))
                    .child(div().text_size(px(22.)).text_color(hex(0x1B263BFF)).child(time))
                    .child(
                        div().h(px(4.)).w_full().rounded_full().bg(hex(0x1B263B1A)).child(div().h_full().w(relative(progress)).rounded_full().bg(hex(0x2F6BEBFF))),
                    ),
            )
    }
}

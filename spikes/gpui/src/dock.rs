//! Top-edge dock: one transparent, topmost, non-activating tool window as wide as the
//! monitor, painting the notch shape (concave shoulders) itself and growing it out of a
//! micro notch. `SetWindowRgn` limits hit-testing to the drawn shape.

use std::time::{Duration, Instant};

use gpui::*;
use windows::Win32::Foundation::HWND;

use crate::{catalog::AppEntry, motion, win};

pub const WINDOW_HEIGHT: f32 = 124.;
const SLOT_W: f32 = 38.;
const SLOT_H: f32 = 40.;
const PAD: f32 = 10.;
const SEP_W: f32 = 9.;
const WELL_W: f32 = 132.;
const LABEL_H: f32 = 26.;
const REVEAL: Duration = Duration::from_millis(260);
const HIDE: Duration = Duration::from_millis(190);

#[derive(Clone, Copy, PartialEq)]
pub enum Phase {
    Collapsed,
    Opening(Instant),
    Open,
    Closing(Instant),
}

pub struct Dock {
    apps: Vec<AppEntry>,
    phase: Phase,
    hovered: Option<usize>,
    label_idx: Option<usize>,
    label_visible: bool,
    label_gen: u64,
    hwnd: Option<HWND>,
    width: f32,
    scale: f32,
    pending_reveal_log: Option<Instant>,
    pub shadow: Option<Entity<DockShadow>>,
    frame_times: Vec<Instant>,
    first_frame_logged: bool,
}

/// Reveal progress for a phase at `now`: (progress, still animating, settled phase).
fn eval(phase: Phase, now: Instant) -> (f32, bool, Phase) {
    match phase {
        Phase::Collapsed => (0., false, phase),
        Phase::Open => (1., false, phase),
        Phase::Opening(t) => {
            let t = now.duration_since(t).as_secs_f32() / REVEAL.as_secs_f32();
            if t >= 1. { (1., false, Phase::Open) } else { (motion::enter(t), true, phase) }
        }
        Phase::Closing(t) => {
            let t = now.duration_since(t).as_secs_f32() / HIDE.as_secs_f32();
            if t >= 1. { (0., false, Phase::Collapsed) } else { (1. - motion::exit(t), true, phase) }
        }
    }
}

/// Interpolated outline: body from `x0` to `x1`, `h` tall, concave shoulders `s`, corners `r`.
#[derive(Clone, Copy)]
struct Geo {
    x0: f32,
    x1: f32,
    h: f32,
    s: f32,
    r: f32,
}

fn body_width(apps: usize) -> f32 {
    PAD * 2. + SLOT_W * apps as f32 + SEP_W + WELL_W
}

impl Geo {
    fn at(p: f32, width: f32, full_w: f32) -> Self {
        let lerp = |a: f32, b: f32| a + (b - a) * p;
        let w = lerp(56., full_w);
        Geo { x0: (width - w) / 2., x1: (width + w) / 2., h: lerp(8., 48.), s: lerp(4., 24.), r: lerp(4., 12.) }
    }

    fn grown(self, by: f32) -> Self {
        Geo { x0: self.x0 - by, x1: self.x1 + by, h: self.h + by, ..self }
    }

    /// Closed outline as a polyline (arcs flattened to 12 segments each).
    fn outline(&self) -> Vec<(f32, f32)> {
        let mut pts = Vec::with_capacity(60);
        let arc = |pts: &mut Vec<(f32, f32)>, cx: f32, cy: f32, rad: f32, a0: f32, a1: f32| {
            for i in 0..=12 {
                let a = (a0 + (a1 - a0) * i as f32 / 12.).to_radians();
                pts.push((cx + rad * a.cos(), cy + rad * a.sin()));
            }
        };
        let Geo { x0, x1, h, s, r } = *self;
        arc(&mut pts, x0 - s, s, s, -90., 0.);
        arc(&mut pts, x0 + r, h - r, r, 180., 90.);
        arc(&mut pts, x1 - r, h - r, r, 90., 0.);
        arc(&mut pts, x1 + s, s, s, 180., 270.);
        pts
    }
}

fn hex(c: u32) -> Hsla {
    rgba(c).into()
}

impl Dock {
    pub fn new(apps: Vec<AppEntry>, width: f32) -> Self {
        Self {
            apps,
            phase: Phase::Collapsed,
            hovered: None,
            label_idx: None,
            label_visible: false,
            label_gen: 0,
            hwnd: None,
            width,
            scale: 1.,
            pending_reveal_log: None,
            shadow: None,
            frame_times: Vec::new(),
            first_frame_logged: false,
        }
    }

    pub fn open(cx: &mut App, apps: Vec<AppEntry>) -> Task<anyhow::Result<WindowHandle<Dock>>> {
        let display = cx.primary_display().expect("primary display");
        let db = display.bounds();
        let bounds = Bounds::new(db.origin, size(db.size.width, px(WINDOW_HEIGHT)));
        let width = f32::from(db.size.width);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                focus: false,
                show: true,
                kind: WindowKind::PopUp,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                display_id: Some(display.id()),
                window_background: WindowBackgroundAppearance::Transparent,
                // The dock never activates: without this GPUI caps it at ~30 fps.
                inactive_frame_interval: None,
                ..Default::default()
            },
            move |window, cx| {
                let hwnd = win::hwnd(window);
                win::make_tool_noactivate(hwnd);
                win::disable_dwm_frame(hwnd);
                win::align_client(hwnd, (f32::from(db.origin.x) * window.scale_factor()) as i32, (f32::from(db.origin.y) * window.scale_factor()) as i32);
                cx.new(|_| {
                    let mut dock = Dock::new(apps, width);
                    dock.hwnd = Some(hwnd);
                    dock.scale = window.scale_factor();
                    dock.update_region();
                    dock
                })
            },
        )
    }

    pub fn toggle(&mut self, pressed: Instant, cx: &mut Context<Self>) {
        let now = Instant::now();
        self.phase = match self.phase {
            Phase::Collapsed | Phase::Closing(_) => {
                self.pending_reveal_log = Some(pressed);
                Phase::Opening(now)
            }
            Phase::Open | Phase::Opening(_) => {
                self.hovered = None;
                self.label_visible = false;
                Phase::Closing(now)
            }
        };
        self.frame_times.clear();
        self.update_region();
        if let Some(shadow) = &self.shadow {
            let phase = self.phase;
            shadow.update(cx, |s, cx| {
                s.phase = phase;
                cx.notify();
            });
        }
        cx.notify();
    }

    fn progress(&mut self) -> (f32, bool) {
        let (p, animating, phase) = eval(self.phase, Instant::now());
        if phase != self.phase {
            self.phase = phase;
            self.update_region();
        }
        (p, animating)
    }

    fn update_region(&self) {
        let Some(hwnd) = self.hwnd else { return };
        let full = body_width(self.apps.len());
        let expanded = !matches!(self.phase, Phase::Collapsed);
        let geo = Geo::at(if expanded { 1. } else { 0. }, self.width, full).grown(2.);
        let mut pts = geo.outline();
        if expanded && self.label_idx.is_some() {
            // Splice the label area under the body into the polygon (bottom edge).
            let (lx0, lx1) = self.label_span(full);
            let bottom = geo.h;
            let at = pts.iter().position(|&(_, y)| (y - bottom).abs() < 0.01).unwrap_or(0) + 1;
            pts.splice(at..at, [(lx0, bottom), (lx0, bottom + LABEL_H + 2.), (lx1, bottom + LABEL_H + 2.), (lx1, bottom)]);
        }
        let s = self.scale;
        let phys: Vec<(i32, i32)> = pts.iter().map(|&(x, y)| ((x * s).round() as i32, (y * s).round() as i32)).collect();
        win::set_region(hwnd, &phys);
    }

    fn slot_center(&self, i: usize, full: f32) -> f32 {
        (self.width - full) / 2. + PAD + SLOT_W * (i as f32 + 0.5)
    }

    fn label_width(&self) -> f32 {
        let name = self.label_idx.map(|i| self.apps[i].name.len()).unwrap_or(8);
        (name as f32 * 6.6 + 24.).clamp(56., 200.)
    }

    fn label_span(&self, full: f32) -> (f32, f32) {
        let c = self.slot_center(self.label_idx.unwrap_or(0), full);
        let w = self.label_width();
        (c - w / 2. - 2., c + w / 2. + 2.)
    }

    fn set_hover(&mut self, idx: usize, hovered: bool, cx: &mut Context<Self>) {
        if !matches!(self.phase, Phase::Open) {
            return;
        }
        if hovered {
            self.hovered = Some(idx);
            self.label_idx = Some(idx);
            self.label_visible = true;
            self.label_gen += 1;
            self.update_region();
        } else if self.hovered == Some(idx) {
            self.hovered = None;
            // The label outlives its control for 140 ms so it can glide to the next one.
            let generation = self.label_gen;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(140)).await;
                let _ = this.update(cx, |dock, cx| {
                    if dock.label_gen == generation && dock.hovered.is_none() {
                        dock.label_visible = false;
                        cx.notify();
                    }
                });
                cx.background_executor().timer(Duration::from_millis(260)).await;
                let _ = this.update(cx, |dock, _| {
                    if dock.label_gen == generation && dock.hovered.is_none() {
                        dock.label_idx = None;
                        dock.update_region();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn log_frames(&mut self) {
        if self.frame_times.len() < 2 {
            return;
        }
        let deltas: Vec<f32> = self.frame_times.windows(2).map(|w| (w[1] - w[0]).as_secs_f32() * 1000.).collect();
        let max = deltas.iter().cloned().fold(0., f32::max);
        let avg = deltas.iter().sum::<f32>() / deltas.len() as f32;
        let dropped = deltas.iter().filter(|d| **d > 16.67 * 1.5).count();
        win::log(&format!("dock_anim frames={} avg_ms={avg:.2} max_ms={max:.2} dropped={dropped}", self.frame_times.len()));
        self.frame_times.clear();
    }
}

impl Render for Dock {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.first_frame_logged {
            self.first_frame_logged = true;
            window.on_next_frame(|_, _| win::log(&format!("dock_first_frame_ms={}", win::since_process_start().as_millis())));
        }
        let (p, animating) = self.progress();
        if animating {
            self.frame_times.push(Instant::now());
            window.request_animation_frame();
        } else {
            self.log_frames();
        }
        if let Some(pressed) = self.pending_reveal_log.take() {
            window.on_next_frame(move |_, _| {
                win::log(&format!("dock_reveal_hotkey_to_frame_ms={:.1}", pressed.elapsed().as_secs_f32() * 1000.))
            });
        }

        let full = body_width(self.apps.len());
        let geo = Geo::at(p, self.width, full);
        let content_alpha = ((p - 0.35) / 0.65).clamp(0., 1.);
        let open = matches!(self.phase, Phase::Open);

        // Slab: gradient fill + dark hairline + inner rim light, painted from one outline.
        let slab = canvas(
            move |_, _, _| geo,
            move |_, geo, window, _| {
                let outline = geo.outline();
                let mut fill = PathBuilder::fill();
                fill.add_polygon(&outline.iter().map(|&(x, y)| point(px(x), px(y))).collect::<Vec<_>>(), true);
                if let Ok(path) = fill.build() {
                    window.paint_path(
                        path,
                        linear_gradient(180., linear_color_stop(hex(0xECEFF3FF), 0.), linear_color_stop(hex(0xF6F7F9FF), 1.)),
                    );
                }
                let stroke = |g: Geo, color: Hsla, window: &mut Window| {
                    let pts: Vec<_> = g.outline().iter().map(|&(x, y)| point(px(x), px(y))).collect();
                    let mut b = PathBuilder::stroke(px(1.));
                    b.add_polygon(&pts, false);
                    if let Ok(path) = b.build() {
                        window.paint_path(path, color);
                    }
                };
                stroke(geo, hex(0x1B263B26), window);
                stroke(Geo { x0: geo.x0 + 1., x1: geo.x1 - 1., h: geo.h - 1., ..geo }, hex(0xFFFFFFCC), window);
            },
        )
        .absolute()
        .size_full();

        let body_w = geo.x1 - geo.x0;
        let content_left = (body_w - full) / 2.;
        let label_w = self.label_width();
        let label_x = self.label_idx.map(|i| self.slot_center(i, full) - label_w / 2.).unwrap_or(0.);

        let slots = self.apps.iter().enumerate().map(|(i, app)| {
            let hovered = self.hovered == Some(i);
            let icon = match &app.icon {
                Some(path) => img(path.clone()).size(px(24.)).into_any_element(),
                None => div().size(px(24.)).rounded(px(6.)).bg(hex(0x2F6BEBFF)).into_any_element(),
            };
            div()
                .id(("slot", i))
                .w(px(SLOT_W))
                .h(px(SLOT_H))
                .flex()
                .items_center()
                .justify_center()
                .relative()
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| this.set_hover(i, *hovered, cx)))
                .child(
                    div()
                        .absolute()
                        .size(px(34.))
                        .rounded(px(9.))
                        .bg(hex(0x2F6BEB1A))
                        .with_spring(("glow", i), SpringAnimation::new(motion::SPRING).to(if hovered { 1f32 } else { 0. }), |el, v| el.opacity(v)),
                )
                .child(
                    div()
                        .size(px(24.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon)
                        .with_spring(("icon", i), SpringAnimation::new(motion::SPRING).to(if hovered { 1.12f32 } else { 1. }), |el, v| el.size(px(24. * v))),
                )
        });

        let well = div()
            .w(px(WELL_W))
            .h(px(34.))
            .rounded(px(8.))
            .bg(hex(0xE0E5ECFF))
            .shadow(vec![BoxShadow::new(px(0.), px(2.), hex(0x1B263B2E)).blur_radius(px(4.)).inset()])
            .border_b_1()
            .border_color(hex(0xFFFFFFCC))
            .px(px(10.))
            .flex()
            .flex_col()
            .justify_center()
            .child(div().text_size(px(11.)).text_color(hex(0x1B263BFF)).child("Midnight City"))
            .child(div().text_size(px(10.)).text_color(hex(0x5B6475FF)).child("M83 · playing"));

        let separator = div().w(px(SEP_W)).h(px(24.)).flex().justify_center().child(div().w(px(1.)).h_full().bg(hex(0x1B263B1F)).border_r_1().border_color(hex(0xFFFFFFCC)));

        let content = div()
            .absolute()
            .left(px(geo.x0))
            .top(px(0.))
            .w(px(body_w))
            .h(px(geo.h))
            .overflow_hidden()
            .rounded_b(px(geo.r))
            .child(
                // Soft sheen on the lower half of the slab.
                div()
                    .absolute()
                    .left_0()
                    .bottom_0()
                    .w_full()
                    .h(px(geo.h / 2.))
                    .bg(linear_gradient(180., linear_color_stop(hex(0xFFFFFF00), 0.), linear_color_stop(hex(0xFFFFFF2E), 1.))),
            )
            .child(
                div()
                    .absolute()
                    .left(px(content_left))
                    .top(px(geo.h - 48.))
                    .w(px(full))
                    .h(px(48.))
                    .px(px(PAD))
                    .flex()
                    .items_center()
                    .opacity(content_alpha)
                    .children(slots)
                    .child(separator)
                    .child(well),
            );

        // Drip label: slides out from under the body and glides between slots.
        let label = self.label_idx.filter(|_| open).map(|i| {
            div()
                .absolute()
                .top(px(48.))
                .w(px(label_w))
                .h(px(LABEL_H + 8.))
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .w_full()
                        .h(px(LABEL_H))
                        .rounded_b(px(8.))
                        .bg(hex(0xF6F7F9FF))
                        .border_1()
                        .border_t_0()
                        .border_color(hex(0x1B263B26))
                        .shadow(vec![BoxShadow::new(px(0.), px(3.), hex(0x1B263B1F)).blur_radius(px(6.))])
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.))
                        .text_color(hex(0x1B263BFF))
                        .child(self.apps[i].name.clone())
                        .with_spring(
                            "label-y",
                            SpringAnimation::new(motion::SPRING).to(px(if self.label_visible { 0. } else { -LABEL_H - 2. })).from(px(-LABEL_H - 2.)),
                            |el, y| el.top(y),
                        ),
                )
                .with_spring("label-x", SpringAnimation::new(motion::SPRING).to(px(label_x)).from(px(label_x)), |el, x| el.left(x))
        });

        let notch_hit = div()
            .id("notch")
            .absolute()
            .left(px(geo.x0 - geo.s))
            .top_0()
            .w(px(body_w + geo.s * 2.))
            .h(px(geo.h))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if matches!(this.phase, Phase::Collapsed) {
                        this.toggle(Instant::now(), cx);
                    }
                }),
            );

        div()
            .size_full()
            .font_family("Segoe UI")
            .relative()
            .child(slab)
            .child(notch_hit)
            .child(content)
            .children(label)
    }
}

/// Soft outer shadow in its own click-through window under the dock, so the dock's
/// hit-test region never clips it (same split as the Tauri dock).
pub struct DockShadow {
    pub phase: Phase,
    width: f32,
    full: f32,
}

impl DockShadow {
    pub fn open(cx: &mut App, apps: usize) -> Task<anyhow::Result<WindowHandle<DockShadow>>> {
        let display = cx.primary_display().expect("primary display");
        let db = display.bounds();
        let width = f32::from(db.size.width);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(db.origin, size(db.size.width, px(WINDOW_HEIGHT))))),
                titlebar: None,
                focus: false,
                show: true,
                kind: WindowKind::PopUp,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                display_id: Some(display.id()),
                window_background: WindowBackgroundAppearance::Transparent,
                inactive_frame_interval: None,
                ..Default::default()
            },
            move |window, cx| {
                win::align_client(win::hwnd(window), (f32::from(db.origin.x) * window.scale_factor()) as i32, (f32::from(db.origin.y) * window.scale_factor()) as i32);
                match std::env::var("SPIKE_SHADOW").as_deref() {
                    Ok("plain") => win::make_tool_noactivate(win::hwnd(window)),
                    Ok("transparent") => win::make_click_through_no_layered(win::hwnd(window)),
                    _ => win::make_click_through(win::hwnd(window)),
                }
                cx.new(|_| DockShadow { phase: Phase::Collapsed, width, full: body_width(apps) })
            },
        )
    }
}

impl Render for DockShadow {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (p, animating, phase) = eval(self.phase, Instant::now());
        self.phase = phase;
        if animating {
            window.request_animation_frame();
        }
        let geo = Geo::at(p, self.width, self.full);
        // Fades in after the slab has mostly grown, out first on hide.
        let alpha = ((p - 0.5) / 0.5).clamp(0., 1.);
        div().size_full().child(
            div()
                .absolute()
                .left(px(geo.x0))
                .top(px(-geo.r))
                .w(px(geo.x1 - geo.x0))
                .h(px(geo.h + geo.r))
                .rounded(px(geo.r))
                .shadow(vec![
                    BoxShadow::new(px(0.), px(12.), hex(0x0F172A38)).blur_radius(px(32.)),
                    BoxShadow::new(px(0.), px(2.), hex(0x0F172A1F)).blur_radius(px(6.)),
                ])
                .opacity(alpha),
        )
    }
}

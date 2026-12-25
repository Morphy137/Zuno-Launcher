//! The dock side of the Open apps widget: its well (top apps, CPU, RAM) and the preview that
//! opens under it on hover. The dock samples only while it is expanded.

use std::time::Instant;

use zuno_core::{
    config::PreviewMode,
    open_apps::{Options, Snapshot, Usage, format_bytes, percent},
    tokens::sizes,
    widgets::WidgetKind,
};
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Context, Div, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px, size,
};
use zuno_ui::{
    Theme,
    i18n::t,
    motion::{self, Transition, animate},
    style::Numeric as _,
    theme::hsla,
};

use super::{
    Control, Dock, Mode,
    flyout::{self, Card, Kind},
};
use crate::{
    hub::ui::NavTargets,
    state::Store,
    widgets::{
        kinds::open_apps::{self, monitor::Monitor, parts},
        live,
    },
};

pub(super) const TIMER_PREVIEW: usize = 15;
/// Pointer travel time from the well into the preview.
const GRACE_MS: u32 = super::tokens::WIDE_LEAVE_GRACE_MS;
const WIDTH: f32 = sizes::preview::REGULAR;
const PAD: f32 = sizes::preview::PAD;
/// A preview row.
const ROW: f32 = 36.0;
/// The preview lists at most this many apps (a dock flyout, not a task manager).
const MAX_APPS: u32 = 7;
const PAD_LEFT: f32 = sizes::WELL_PAD_COMPACT;
const PAD_RIGHT: f32 = sizes::WELL_PAD_X;
const GAP: f32 = sizes::WELL_GAP;
const STACK_W: f32 = sizes::well_stack::WIDTH;
/// The CPU and RAM columns: label and value (`100%`, `1023 MB` in tabular digits).
const CPU_W: f32 = 54.0;
const RAM_W: f32 = 64.0;
const WELL_W: f32 = PAD_LEFT + STACK_W + GAP + CPU_W + GAP + RAM_W + PAD_RIGHT;

fn top_apps(cx: &App) -> Vec<Usage> {
    let options = options(cx);
    let Some(monitor) = Monitor::read(cx) else { return Vec::new() };
    let Some(snapshot) = Monitor::snapshot(cx) else { return Vec::new() };
    monitor.selection(&snapshot, &options).apps.iter().take(sizes::well_stack::MAX).map(|u| (*u).clone()).collect()
}

/// Where the icons of the stack that a click can bring forward are: index, left edge in the well
/// and side, page px.
pub(super) fn icon_hits(cx: &App) -> Vec<(usize, f32, f32)> {
    let top = top_apps(cx);
    let layout = sizes::well_stack::layout(top.len());
    let place = |i: usize| PAD_LEFT + layout.start_x + i as f32 * layout.step;
    top.iter().enumerate().filter(|(_, u)| u.window.is_some()).map(|(i, _)| (i, place(i), layout.icon)).collect()
}

#[derive(Default)]
pub struct Preview {
    opened: Option<Instant>,
    /// The pointer is on the preview.
    over: bool,
}

fn placed(cx: &App) -> bool {
    Store::of(cx).config.widget_in_dock(WidgetKind::OpenApps)
}

/// Preview options: the widget's, with the app count a dock flyout can hold.
fn options(cx: &App) -> Options {
    let mut options = Store::of(cx).config.open_apps();
    options.shown = MAX_APPS;
    options.sort = zuno_core::open_apps::Sort::Usage;
    options
}

/// Page-px width of the well, `None` when the widget is not added.
pub(super) fn well_width(cx: &App) -> Option<f32> {
    placed(cx).then_some(WELL_W)
}

fn preview_height(options: &Options) -> f32 {
    // The figures, the line and the names of the columns, with the gaps between them.
    let head = 2.0 * PAD + 21.0 + 1.0 + 14.0 + 3.0 * 8.0;
    head + options.shown.max(1) as f32 * ROW
}

impl Dock {
    /// Measuring costs more than reading a feed: only for the well of an expanded dock.
    pub(super) fn sync_open_apps(&self, cx: &mut Context<Self>) {
        let shown = self.mode == Mode::Expanded && placed(cx);
        live::set_shown(WidgetKind::OpenApps, live::Place::Dock, shown, cx);
    }

    /// A click on an app of the stack brings its window forward.
    pub(super) fn open_apps_click(&mut self, index: usize, cx: &App) {
        open_apps::open(top_apps(cx).get(index).and_then(|u| u.window));
    }

    pub(super) fn open_apps_preview(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_PREVIEW);
        if self.apps_preview.opened.is_none() {
            // A hover left on a preview that faded out must not hold this one open.
            self.apps_preview.over = false;
            self.apps_preview.opened = Some(Instant::now());
            cx.notify();
        }
    }

    pub(super) fn leave_apps_preview(&mut self, cx: &App) {
        if self.apps_preview.opened.is_some() && self.preview_mode(cx) != PreviewMode::Click {
            self.notch.set_timer(TIMER_PREVIEW, GRACE_MS);
        }
    }

    /// The grace after leaving the well or the preview ran out.
    pub(super) fn apps_timer(&mut self, cx: &mut Context<Self>) {
        if self.preview_mode(cx) != PreviewMode::Click
            && !self.apps_preview.over
            && !matches!(self.pointer_on, Some(Control::OpenApps | Control::OpenAppsIcon(_)))
        {
            self.close_apps_preview(cx);
        }
    }

    pub(super) fn apps_preview_open(&self) -> bool {
        self.apps_preview.opened.is_some()
    }

    pub(super) fn close_apps_preview(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_PREVIEW);
        self.apps_preview.over = false;
        if self.apps_preview.opened.take().is_some() {
            Monitor::get(cx).update(cx, |m, cx| m.hold(false, cx));
            cx.notify();
        }
    }

    /// The well's content: up to three heaviest apps in a fixed adaptive stack, CPU and RAM.
    pub(super) fn open_apps_well(
        &self,
        well: Stateful<Div>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let snapshot = Monitor::snapshot(cx);
        let top = top_apps(cx);
        let layout = sizes::well_stack::layout(top.len());
        let side = animate("well-apps:side", layout.icon, Transition::data(cx), window, cx);
        let step = animate("well-apps:step", layout.step, Transition::data(cx), window, cx);
        let start = animate("well-apps:start", layout.start_x, Transition::data(cx), window, cx);
        let hot = |i: usize| self.pointer_on == Some(Control::OpenAppsIcon(i));
        let hot = (0..top.len()).find(|i| hot(*i)).map(|i| top[i].key.clone());
        let items = top.into_iter().map(|u| (u.key.clone(), u)).collect();
        let mut icons: Vec<AnyElement> = Vec::new();
        // The heaviest sits on top, at the left; the ones leaving stay under the rest.
        let mut rows = motion::rows("well-apps:stack", items, window, cx);
        rows.sort_by(|a, b| b.leaving.cmp(&a.leaving).then(b.place.total_cmp(&a.place)));
        for row in rows {
            let grown = animate(
                SharedString::from(format!("well-apps:grown:{}", row.item.key)),
                f32::from(u8::from(hot.as_ref() == Some(&row.item.key))),
                Transition::hover(cx),
                window,
                cx,
            );
            icons.push(
                div()
                    .absolute()
                    .left(s(start + row.place * step - 0.05 * side * grown))
                    .top(s(-0.05 * side * grown))
                    .opacity(row.opacity)
                    .child(parts::dock_icon(theme, &row.item, side * (1.0 + 0.1 * grown)))
                    .into_any_element(),
            );
        }
        // Outlines of the icons until there is something to show.
        let unknown = snapshot.is_none();
        let ghost = animate("well-apps:ghosts", f32::from(u8::from(unknown)), Transition::enter(cx), window, cx);
        let ghosts = (ghost > 0.0).then(|| {
            let full = sizes::well_stack::layout(sizes::well_stack::MAX);
            let at = |i: usize| s(full.start_x + i as f32 * full.step);
            div().absolute().inset_0().opacity(ghost).children((0..sizes::well_stack::MAX).rev().map(|i| {
                div()
                    .absolute()
                    .left(at(i))
                    .top(s((side - full.icon) / 2.0))
                    .size(s(full.icon))
                    .rounded(s(6.0))
                    .bg(hsla(c.track))
            }))
        });
        let fresh = parts::freshness("well-apps", window, cx);
        let column = |label: SharedString, value: SharedString, fraction: f32, color, width: f32| {
            div()
                .flex_none()
                .w(s(width))
                .flex()
                .flex_col()
                .gap(s(3.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_baseline()
                        .justify_between()
                        .gap(s(4.0))
                        .overflow_hidden()
                        .child(parts::text(theme, label, 9.0, c.text_tertiary, FontWeight::SEMIBOLD))
                        .child(
                            parts::text(theme, value, 11.0, c.text_primary, FontWeight::BOLD)
                                .flex_shrink(1.0)
                                .min_w_0()
                                .truncate()
                                .numeric(),
                        ),
                )
                .child(parts::bar(theme, fraction, color))
        };
        let system = snapshot.as_ref().map(|s| &s.system);
        let cpu_pct = system.and_then(|s| s.cpu);
        // Always on screen and small: only a change worth seeing is worth its frames.
        let cpu_now = parts::eased("well-apps:cpu".into(), cpu_pct.unwrap_or(0.0), 10.0, window, cx);
        let used = parts::moving_bytes("well-apps:ram".into(), system.map_or(0, |s| s.memory_used), window, cx);
        let cpu = column(
            t(cx, "widgets.openApps.cpu"),
            if cpu_pct.is_some() { parts::whole_percent(cpu_now) } else { "—".into() },
            cpu_now / 100.0,
            c.accent,
            CPU_W,
        );
        let ram = column(
            t(cx, "widgets.openApps.ram"),
            if system.is_some() { format_bytes(used).into() } else { "—".into() },
            system.map_or(0.0, |s| percent(used, s.memory_total) / 100.0),
            c.chart_memory,
            RAM_W,
        );
        well.child(
            div()
                .absolute()
                .left(s(PAD_LEFT))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .gap(s(GAP))
                .opacity(fresh)
                .child(div().flex_none().relative().w(s(STACK_W)).h(s(side)).children(ghosts).children(icons))
                .child(cpu)
                .child(ram),
        )
    }

    /// The preview under the well and the region it needs; `None` while closed.
    pub(super) fn render_apps_preview(
        &mut self,
        anchor_x: f32,
        body_h: f32,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Card> {
        if !self.flyouts.shows(Kind::OpenApps) {
            return None;
        }
        let z = theme.tokens().ui_scale;
        let c = &theme.tokens().colors;
        let u = |v: f32| px(v * z);
        let options = options(cx);
        let snapshot = Monitor::snapshot(cx);
        // Rows register arrow-key targets for the hub; the dock takes no keys.
        let nav = cx.default_global::<NavTargets>().0.len();
        let content = preview(&snapshot.unwrap_or_default(), &options, theme, window, cx);
        let fresh = parts::freshness("dock-apps", window, cx);
        cx.default_global::<NavTargets>().0.truncate(nav);

        let at = flyout::slot(anchor_x, WIDTH * z, body_h, self.screen_width(window), z);
        let height = preview_height(&options);
        let element = div()
            .id("open-apps-preview")
            .role(Role::Dialog)
            .aria_label(t(cx, "widgets.kind.openApps"))
            .w(u(WIDTH))
            .p(u(PAD))
            .text_color(hsla(c.text_primary))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.apps_preview.over = *hovered;
                if *hovered {
                    this.notch.kill_timer(TIMER_PREVIEW);
                } else if this.preview_mode(cx) != PreviewMode::Click {
                    this.notch.set_timer(TIMER_PREVIEW, GRACE_MS);
                }
            }))
            .child(div().opacity(fresh).child(content));
        let bounds = Bounds::new(at, size(u(WIDTH), u(height)));
        Some(Card::new(element.into_any_element(), bounds, theme))
    }
}

fn preview(snapshot: &Snapshot, options: &Options, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let system = &snapshot.system;
    let mut head = div().flex().gap(s(12.0));
    if options.cpu {
        let cpu = parts::moving("dock-apps:system:cpu".into(), system.cpu.unwrap_or(0.0), window, cx);
        let value = if system.cpu.is_some() { parts::whole_percent(cpu) } else { "—".into() };
        head = head.child(parts::stat(theme, t(cx, "widgets.openApps.cpu"), value, cpu / 100.0, c.accent, 11.0));
    }
    if options.memory {
        let bytes = parts::moving_bytes("dock-apps:system:ram".into(), system.memory_used, window, cx);
        let used = format_bytes(bytes);
        let total = format!("{:.0} GB", system.memory_total as f64 / f64::from(1 << 30));
        let value = match system.memory_total {
            0 => "—".into(),
            _ => format!("{} / {total}", used.trim_end_matches(" GB")).into(),
        };
        let fraction = percent(bytes, system.memory_total) / 100.0;
        head = head.child(
            parts::stat(theme, t(cx, "widgets.openApps.ram"), value, fraction, c.chart_memory, 11.0).flex_grow(1.5),
        );
    }
    if options.gpu {
        let gpu = parts::moving("dock-apps:system:gpu".into(), system.gpu.unwrap_or(0.0), window, cx);
        let value = if system.gpu.is_some() { parts::whole_percent(gpu) } else { "—".into() };
        head = head.child(parts::stat(theme, t(cx, "widgets.openApps.gpu"), value, gpu / 100.0, c.chart_gpu, 11.0));
    }

    let rows = parts::Rows {
        surface: "dock-apps",
        height: ROW,
        icon: 22.0,
        font: 12.0,
        cpu: if options.cpu { 40.0 } else { 0.0 },
        memory: if options.memory { 48.0 } else { 0.0 },
        bar: true,
        detail: false,
    };
    let list = parts::List { snapshot, options, clicked: std::rc::Rc::new(|_| true) };
    let shown = Monitor::get(cx).read(cx).top_usage(snapshot, options, MAX_APPS as usize);
    let table = parts::list(&rows, &list, &shown, MAX_APPS as usize, theme, window, cx, |usage, window, cx| {
        parts::figures(&rows, &list, usage, theme, window, cx)
    });
    div()
        .flex()
        .flex_col()
        .gap(s(8.0))
        .child(head)
        .child(div().h(s(1.0)).bg(hsla(c.stroke)))
        .child(parts::column_heads(&rows, theme, cx))
        .child(table)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_width_is_constant_and_icon_size_adapts_by_count() {
        for count in [0, 1, 2, 3, 5] {
            let layout = sizes::well_stack::layout(count);
            let width = PAD_LEFT + STACK_W + GAP + CPU_W + GAP + RAM_W + PAD_RIGHT;
            assert_eq!(WELL_W, 189.0, "count={count}");
            assert_eq!(width, WELL_W, "count={count}");
            let shown = count.min(sizes::well_stack::MAX);
            if shown > 0 {
                let end = layout.start_x + (shown - 1) as f32 * layout.step + layout.icon;
                assert!(end <= STACK_W, "count={count} end={end}");
            }
        }
        let one = sizes::well_stack::layout(1);
        let two = sizes::well_stack::layout(2);
        let three = sizes::well_stack::layout(3);
        assert!(one.icon > two.icon && two.icon > three.icon);
        assert_eq!(sizes::well_stack::layout(0), one);
        assert_eq!(sizes::well_stack::layout(5), three);
    }
}

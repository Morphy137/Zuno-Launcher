//! The dock side of the Open apps widget: its well (top apps, CPU, RAM) and the preview that
//! opens under it on hover. The dock samples only while it is expanded.

use std::time::Instant;

use zuno_core::{
    open_apps::{Options, Snapshot, Usage, format_bytes},
    tokens::{Rgba, Shadow, sizes},
    widgets::{self, WidgetKind},
};
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Context, Div, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px, size,
};
use zuno_ui::{Theme, i18n::t, style::Numeric as _, theme::hsla};

use super::{
    Control, Dock, Mode,
    flyout::{self, Card, Kind},
};
use crate::{
    hub::ui::NavTargets,
    state::Store,
    widgets::kinds::open_apps::{self, monitor::Monitor, parts},
};

pub(super) const TIMER_PREVIEW: usize = 15;
/// Pointer travel time from the well into the preview.
const GRACE_MS: u32 = super::tokens::WIDE_LEAVE_GRACE_MS;
const WIDTH: f32 = sizes::preview::REGULAR;
const PAD: f32 = sizes::preview::PAD;
/// A preview row and the gap above it.
const ROW: f32 = 37.0;
/// The preview lists at most this many apps (a dock flyout, not a task manager).
const MAX_APPS: u32 = 8;
const PAD_LEFT: f32 = sizes::WELL_PAD_COMPACT;
const PAD_RIGHT: f32 = sizes::WELL_PAD_X;
const GAP: f32 = sizes::WELL_GAP;
const STACK_W: f32 = sizes::well_stack::WIDTH;
/// The CPU and RAM columns: label and value (`100%`, `1023 MB` in tabular digits).
const CPU_W: f32 = 48.0;
const RAM_W: f32 = 64.0;
const WELL_W: f32 = PAD_LEFT + STACK_W + GAP + CPU_W + GAP + RAM_W + PAD_RIGHT;

fn top_apps(cx: &App) -> Vec<Usage> {
    let options = options(cx);
    let Some(monitor) = Monitor::read(cx) else { return Vec::new() };
    let Some(snapshot) = Monitor::snapshot(cx) else { return Vec::new() };
    monitor.selection(&snapshot, &options).apps.iter().take(sizes::well_stack::MAX).map(|u| (*u).clone()).collect()
}

#[derive(Default)]
pub struct Preview {
    opened: Option<Instant>,
    /// The pointer is on the preview.
    over: bool,
}

fn placed(cx: &App) -> bool {
    widgets::shows(&Store::of(cx).config.widgets, WidgetKind::OpenApps)
}

/// Preview options: the widget's, with the app count a dock flyout can hold.
fn options(cx: &App) -> Options {
    let mut options = Store::of(cx).config.open_apps();
    options.shown = options.shown.min(MAX_APPS);
    options
}

/// Page-px width of the well, `None` when the widget is not added.
pub(super) fn well_width(cx: &App) -> Option<f32> {
    placed(cx).then_some(WELL_W)
}

fn preview_height(options: &Options) -> f32 {
    let background = if options.background { options.background_count.clamp(1, 3) } else { 0 };
    let head = 2.0 * PAD + 21.0 + 11.0;
    let apps = options.shown.max(1) as f32 * ROW;
    head + apps + if background > 0 { 24.0 + background as f32 * ROW } else { 0.0 }
}

impl Dock {
    /// New readings redraw the dock while it is expanded.
    pub(super) fn observe_open_apps(cx: &mut Context<Self>) {
        open_apps::observe(|dock: &Self| dock.mode == Mode::Expanded, cx);
    }

    pub(super) fn sync_open_apps(&self, cx: &mut Context<Self>) {
        let shown = self.mode == Mode::Expanded && placed(cx);
        open_apps::in_dock(shown, cx);
    }

    /// The pointer moved to another control (or none).
    pub(super) fn apps_hover(&mut self, hit: Option<Control>, cx: &mut Context<Self>) {
        match hit {
            Some(Control::OpenApps) => {
                self.notch.kill_timer(TIMER_PREVIEW);
                if self.apps_preview.opened.is_none() {
                    self.close_card(cx);
                    // A hover left on a preview that faded out must not hold this one open.
                    self.apps_preview.over = false;
                    self.apps_preview.opened = Some(Instant::now());
                    cx.notify();
                }
            }
            Some(_) => self.close_apps_preview(cx),
            None if self.apps_preview.opened.is_some() => self.notch.set_timer(TIMER_PREVIEW, GRACE_MS),
            None => {}
        }
    }

    /// The grace after leaving the well or the preview ran out.
    pub(super) fn apps_timer(&mut self, cx: &mut Context<Self>) {
        if !self.apps_preview.over && self.pointer_on != Some(Control::OpenApps) {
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
    pub(super) fn open_apps_well(&self, well: Stateful<Div>, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let snapshot = Monitor::snapshot(cx);
        let top = top_apps(cx);
        let layout = sizes::well_stack::layout(top.len());
        let stacked = top.len() >= 2;
        let ring = sizes::well_stack::RING;
        let well_bg = hsla(Rgba { a: 255, ..c.well });
        let tile_radius = (layout.icon / 4.0).round();
        // The heaviest sits on top, at the left.
        let icons = top.iter().enumerate().rev().map(|(i, usage)| {
            let x = layout.start_x + i as f32 * layout.step;
            let tile = parts::solid_tile(theme, usage, layout.icon);
            if stacked {
                div()
                    .absolute()
                    .left(s(x - ring))
                    .top(s(-ring))
                    .size(s(layout.icon + 2.0 * ring))
                    .rounded(s(tile_radius + ring))
                    .bg(well_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(tile)
            } else {
                div()
                    .absolute()
                    .left(s(x))
                    .top_0()
                    .rounded(s(tile_radius))
                    .shadow(vec![theme.shadow(&Shadow::new(0.0, 1.0, 2.0, c.shadow_popup))])
                    .child(tile)
            }
        });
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
        let cpu = column(
            t(cx, "widgets.openApps.cpu"),
            system.map_or_else(|| "—".into(), |s| parts::whole_percent(s.cpu)),
            system.map_or(0.0, |s| s.cpu / 100.0),
            c.accent,
            CPU_W,
        );
        let ram = column(
            t(cx, "widgets.openApps.ram"),
            system.map_or_else(|| "—".into(), |s| format_bytes(s.memory_used).into()),
            system.map_or(0.0, |s| s.memory_percent() / 100.0),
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
                .child(div().flex_none().relative().w(s(STACK_W)).h(s(layout.icon)).children(icons))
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
        let content = snapshot.map(|snapshot| preview(&snapshot, &options, theme, window, cx));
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
            .on_hover(cx.listener(|this, hovered: &bool, _, _| {
                this.apps_preview.over = *hovered;
                if *hovered {
                    this.notch.kill_timer(TIMER_PREVIEW);
                } else {
                    this.notch.set_timer(TIMER_PREVIEW, GRACE_MS);
                }
            }))
            .child(match content {
                Some(content) => content,
                None => {
                    parts::text(theme, t(cx, "widgets.openApps.measuring"), 10.0, c.text_tertiary, FontWeight::NORMAL)
                        .into_any_element()
                }
            });
        let bounds = Bounds::new(at, size(u(WIDTH), u(height)));
        Some(Card::new(element.into_any_element(), bounds, theme))
    }
}

fn preview(snapshot: &Snapshot, options: &Options, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let system = &snapshot.system;
    let selection = Monitor::get(cx).read(cx).selection(snapshot, options);

    let mut head = div().flex().gap(s(12.0));
    if options.cpu {
        let value = parts::whole_percent(system.cpu);
        head = head.child(parts::stat(theme, t(cx, "widgets.openApps.cpu"), value, system.cpu / 100.0, c.accent, 11.0));
    }
    if options.memory {
        let used = format_bytes(system.memory_used);
        let total = format!("{:.0} GB", system.memory_total as f64 / f64::from(1 << 30));
        let value = format!("{} / {total}", used.trim_end_matches(" GB")).into();
        let fraction = system.memory_percent() / 100.0;
        head = head.child(
            parts::stat(theme, t(cx, "widgets.openApps.ram"), value, fraction, c.chart_memory, 11.0).flex_grow(1.5),
        );
    }
    if options.gpu {
        let value = system.gpu.map_or_else(|| "—".into(), parts::whole_percent);
        let fraction = system.gpu.unwrap_or(0.0) / 100.0;
        head = head.child(parts::stat(theme, t(cx, "widgets.openApps.gpu"), value, fraction, c.chart_gpu, 11.0));
    }

    let shown = selection.apps.iter().chain(&selection.background);
    let peak = shown.map(|u| u.cpu).fold(20.0_f32, f32::max);
    let mut rows: Vec<AnyElement> =
        selection.apps.iter().map(|u| row(u, false, peak, snapshot, options, theme, window, cx)).collect();
    if !selection.background.is_empty() {
        let label = t(cx, "widgets.openApps.background");
        rows.push(
            div()
                .flex()
                .items_center()
                .gap(s(6.0))
                .child(parts::text(theme, label, 10.0, c.text_tertiary, FontWeight::BOLD))
                .child(div().flex_1().h(s(1.0)).bg(hsla(c.stroke)))
                .into_any_element(),
        );
        rows.extend(selection.background.iter().map(|u| row(u, true, peak, snapshot, options, theme, window, cx)));
    }
    let list = parts::holding("dock-apps:list".into(), cx).flex().flex_col().gap(s(10.0)).children(rows);
    div()
        .flex()
        .flex_col()
        .gap(s(10.0))
        .child(head)
        .child(div().h(s(1.0)).bg(hsla(c.stroke)))
        .child(list)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn row(
    usage: &Usage,
    background: bool,
    peak: f32,
    snapshot: &Snapshot,
    options: &Options,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let ink = if background { c.text_secondary } else { c.text_primary };
    let detail = parts::detail(usage, options, cx);
    let row =
        div().flex().items_center().gap(s(8.0)).h(s(27.0)).child(parts::tile(theme, usage, 20.0, background)).child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(parts::name(theme, usage.name.clone(), 11.0, ink))
                .children(detail.map(|d| parts::name(theme, d, 9.0, c.text_tertiary).font_weight(FontWeight::NORMAL))),
        );
    if let Some(pending) = parts::pending("dock-apps", theme, usage, window, cx) {
        return row.child(pending).into_any_element();
    }
    let mut row = row;
    if options.cpu {
        row = row.child(
            div()
                .flex_none()
                .w(s(44.0))
                .flex()
                .flex_col()
                .items_end()
                .gap(s(2.0))
                .child(parts::text(theme, parts::percent_text(usage.cpu), 10.0, c.text_primary, FontWeight::BOLD))
                .child(parts::bar(theme, usage.cpu / peak, c.accent)),
        );
    }
    if options.memory {
        let value = parts::memory_text(usage.memory, options, snapshot.system.memory_total);
        row = row.child(div().flex_none().w(s(48.0)).flex().justify_end().child(parts::text(
            theme,
            value,
            10.0,
            c.text_secondary,
            FontWeight::SEMIBOLD,
        )));
    }
    row.child(parts::end_icon("dock-apps", theme, usage, 14.0, window, cx)).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_width_is_constant_and_icon_size_adapts_by_count() {
        for count in [0, 1, 2, 3, 5] {
            let layout = sizes::well_stack::layout(count);
            let width = PAD_LEFT + STACK_W + GAP + CPU_W + GAP + RAM_W + PAD_RIGHT;
            assert_eq!(WELL_W, 183.0, "count={count}");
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

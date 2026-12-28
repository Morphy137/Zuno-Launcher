//! Pieces shared by the widget's surfaces (cards, rail, dock preview). They take the theme so the
//! dock can draw them with its own.

use std::rc::Rc;

use zuno_core::{
    open_apps::{MemoryAs, Options, Snapshot, Sort, Usage, format_bytes, percent},
    tokens::Rgba,
};
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Canvas, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, LineCap,
    ObjectFit, ParentElement as _, PathBuilder, PathStyle, Pixels, Point, SharedString,
    StatefulInteractiveElement as _, StrokeOptions, Styled as _, StyledImage as _, Window, canvas, div, fill, img,
    point, prelude::FluentBuilder as _, px, relative, size as gpui_size,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Glyph, ItemKind, Label, Tooltip},
    i18n::{plural, t, t_with},
    motion::{self, Transition, animate, animate_from},
    style::{Numeric as _, PRESSED_OPACITY, focus_ring, mix},
    theme::hsla,
};

use super::monitor::Monitor;
use crate::{
    hub::ui::{self, handler, interactive},
    picture::{self, Fit, Shape},
};

/// One line of text at `size` design px.
pub fn text(theme: &Theme, content: impl Into<SharedString>, size: f32, color: Rgba, weight: FontWeight) -> Div {
    div()
        .flex_none()
        .whitespace_nowrap()
        .text_size(theme.px(size))
        .line_height(theme.px((size * 1.35).round()))
        .font_weight(weight)
        .text_color(hsla(color))
        .child(content.into())
}

/// A thin straight bar filled to `fraction`.
pub fn bar(theme: &Theme, fraction: f32, color: Rgba) -> Div {
    div()
        .flex_none()
        .w_full()
        .h(theme.px(2.0))
        .bg(hsla(theme.tokens().colors.track))
        .child(div().h_full().w(relative(fraction.clamp(0.0, 1.0))).bg(hsla(color)))
}

/// "CPU 41%" over its bar.
pub fn stat(theme: &Theme, label: SharedString, value: SharedString, fraction: f32, color: Rgba, size: f32) -> Div {
    let c = &theme.tokens().colors;
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(theme.px(4.0))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(theme.px(4.0))
                .child(text(theme, label, 11.0, c.text_secondary, FontWeight::BOLD))
                .child(text(theme, value, size, c.text_primary, FontWeight::BOLD).numeric()),
        )
        .child(bar(theme, fraction, color))
}

/// A ring filled to `fraction` from the top, clockwise.
pub fn ring(theme: &Theme, size: f32, stroke: f32, fraction: f32, color: Rgba) -> Canvas<()> {
    let (track, scale) = (theme.tokens().colors.stroke_strong, theme.tokens().ui_scale);
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let (x, y) = (f32::from(center.x), f32::from(center.y));
            let radius = (size - stroke) / 2.0 * scale;
            let arc = |to: f32| -> Vec<Point<Pixels>> {
                (0..=72)
                    .map(|i| {
                        let a = (-90.0 + to * i as f32 / 72.0).to_radians();
                        point(px(x + radius * a.cos()), px(y + radius * a.sin()))
                    })
                    .collect()
            };
            for (degrees, color) in [(360.0, track), (360.0 * fraction.clamp(0.0, 1.0), color)] {
                let mut path = PathBuilder::fill().with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: stroke * scale,
                    line_cap: LineCap::Butt,
                    ..StrokeOptions::default()
                }));
                path.add_polygon(&arc(degrees), degrees >= 360.0);
                if degrees > 0.0
                    && let Ok(path) = path.build()
                {
                    window.paint_path(path, hsla(color));
                }
            }
        },
    )
    .size(theme.px(size))
}

/// Element ids of the hub panel start with it. There a frame redraws the whole hub and readings
/// never stop, so only changes nobody would miss are eased and the chart steps instead of sliding.
pub const PANEL: &str = "apps-p";

/// How a history is drawn.
#[derive(Clone, Copy)]
pub struct Spark {
    /// Readings across the chart.
    pub slots: usize,
    /// The value of a full bar.
    pub max: f32,
    pub height: f32,
    pub color: Rgba,
}

/// Bars of a history, oldest first. They move one place to the left when `reading` changes (at once
/// in the [`PANEL`]).
#[allow(clippy::too_many_arguments)]
pub fn spark(
    id: &str,
    values: &[f32],
    reading: u64,
    look: Spark,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    // Only slide when `reading` advances after mount; initial render starts settled at 0.0.
    let seen = window.use_keyed_state(SharedString::from(format!("{id}:seen-reading")), cx, |_, _| reading);
    let advanced = seen.update(cx, |last, _| {
        let changed = *last != reading;
        *last = reading;
        changed
    });
    let waiting = if id.starts_with(PANEL) || !advanced {
        animate(SharedString::from(format!("{id}:step-idle")), 0.0, Transition::INSTANT, window, cx)
    } else {
        let step = SharedString::from(format!("{id}:{reading}"));
        animate_from(step, 1.0, 0.0, Transition::enter(cx), window, cx)
    };
    let max = animate(SharedString::from(format!("{id}:max")), look.max.max(1.0), Transition::data(cx), window, cx);
    let (slots, scale) = (look.slots, theme.tokens().ui_scale);
    // One more than fits: the oldest one leaves while the newest comes in.
    let recent: Vec<f32> = values[values.len().saturating_sub(slots + 1)..].to_vec();
    let color = hsla(look.color);
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let slot = width / slots as f32;
            let bar = |x: f32, value: f32, alpha: f32, window: &mut Window| {
                let tall = (value / max * height).clamp(1.5 * scale, height);
                let left = (x * slot).max(0.0);
                let right = ((x + 1.0) * slot - scale).min(width);
                if right > left {
                    let at = point(bounds.origin.x + px(left), bounds.origin.y + px(height - tall));
                    window
                        .paint_quad(fill(Bounds::new(at, gpui_size(px(right - left), px(tall))), color.opacity(alpha)));
                }
            };
            let first = slots as f32 - recent.len() as f32 + waiting;
            for i in 0..slots {
                if (i as f32) < first {
                    bar(i as f32, 0.0, 0.25, window);
                }
            }
            for (i, value) in recent.iter().enumerate() {
                // The newest reading stands out.
                let newest = i + 1 == recent.len();
                bar(first + i as f32, *value, if newest { 1.0 } else { 0.75 }, window);
            }
        },
    )
    .w_full()
    .h(theme.px(look.height))
    .into_any_element()
}

/// A percentage of a reading, easing to its new one. `id` names it in its window.
pub fn moving(id: String, value: f32, window: &mut Window, cx: &mut App) -> f32 {
    eased(id, value, 4.0, window, cx)
}

/// Bytes, easing like [`moving`] (megabyte steps).
pub fn moving_bytes(id: String, bytes: u64, window: &mut Window, cx: &mut App) -> u64 {
    let mb = eased(id, (bytes >> 20) as f32, 96.0, window, cx);
    (f64::from(mb.max(0.0)) * f64::from(1 << 20)) as u64
}

/// `value`, eased when it moved `least` or more since the last time it was. Nobody sees a bar move
/// a pixel, and every reading changes every figure a little: those take their new value at once,
/// so a quiet PC draws one frame per reading. The [`PANEL`] takes three times as much to move.
pub fn eased(id: String, value: f32, least: f32, window: &mut Window, cx: &mut App) -> f32 {
    let least = if id.starts_with(PANEL) { 3.0 * least } else { least };
    let id = SharedString::from(id);
    let anchor = window.use_keyed_state(motion::child_id(&id.clone().into(), "anchor"), cx, |_, _| value);
    let target = anchor.update(cx, |anchor, _| {
        if (value - *anchor).abs() >= least {
            *anchor = value;
        }
        *anchor
    });
    animate(id, target, Transition::data(cx), window, cx) + value - target
}

pub fn percent_text(value: f32) -> SharedString {
    format!("{value:.1}%").into()
}

pub fn whole_percent(value: f32) -> SharedString {
    format!("{value:.0}%").into()
}

pub fn memory_text(bytes: u64, options: &Options, total: u64) -> SharedString {
    match options.memory_as {
        MemoryAs::Gigabytes => format_bytes(bytes).into(),
        MemoryAs::Percent => percent_text(percent(bytes, total)),
    }
}

/// The line under an app's name: process count and, when measured, disk.
pub fn detail(usage: &Usage, options: &Options, cx: &App) -> Option<SharedString> {
    let mut parts = Vec::new();
    if options.process_count {
        parts.push(plural(cx, "widgets.openApps.processes", usage.processes.len() as u64, &[]).to_string());
    }
    if options.disk {
        parts.push(format!("{:.1} MB/s", usage.disk / f64::from(1 << 20)));
    }
    (!parts.is_empty()).then(|| parts.join(" · ").into())
}

fn background_glyph(usage: &Usage) -> &'static str {
    let name = usage.name.to_ascii_lowercase();
    if name.starts_with("vmmem") {
        "server"
    } else if name == "windows search" {
        "search"
    } else if name.starts_with("antimalware") {
        "shield"
    } else {
        "cpu"
    }
}

fn fallback_glyph(usage: &Usage, size: f32, background: bool, theme: &Theme) -> AnyElement {
    let c = &theme.tokens().colors;
    if background {
        Glyph::new(background_glyph(usage)).size((size * 0.6).round()).color(hsla(c.text_secondary)).into_any_element()
    } else {
        AppIcon::new(ItemKind::App, None).size((size * 0.78).round()).into_any_element()
    }
}

fn tile_with(theme: &Theme, usage: &Usage, size: f32, background: bool, circular: bool) -> AnyElement {
    let c = &theme.tokens().colors;
    let base = div()
        .flex_none()
        .size(theme.px(size))
        .flex()
        .items_center()
        .justify_center()
        .map(|el| if circular { el.rounded_full() } else { el.rounded(theme.px((size / 4.0).round())) })
        .shadow(vec![theme.ring(c.stroke)]);
    let icon_size = (size * 0.78).round();
    let plate = hsla(if background { c.subtle } else { c.field_focus });
    if let Some(stem) = &usage.icon {
        return base
            .bg(plate)
            .child(AppIcon::new(ItemKind::App, Some(stem.clone().into())).size(icon_size).circular(circular))
            .into_any_element();
    }
    if let Some(path) = &usage.icon_path {
        let side = theme.px(icon_size);
        let shape = if circular { Shape::Circle } else { Shape::Plain };
        let source = picture::file_shaped(path, gpui_size(side, side), Fit::Contain, shape);
        let fallback_theme = theme.clone();
        let fallback_usage = usage.clone();
        return base
            .bg(plate)
            .child(
                img(source)
                    .size(side)
                    .object_fit(ObjectFit::Contain)
                    .when(circular, |el| el.rounded_full())
                    .with_fallback(move || fallback_glyph(&fallback_usage, size, background, &fallback_theme)),
            )
            .into_any_element();
    }
    base.bg(plate).child(fallback_glyph(usage, size, background, theme)).into_any_element()
}

/// An app's icon for the dock well: filled icons draw bare at full `size` keeping their own
/// edge, while sparse bare-glyph silhouettes get an opaque rounded `cardSolid` backing plate.
pub fn dock_icon(theme: &Theme, usage: &Usage, size: f32) -> AnyElement {
    let side = theme.px(size);
    let source = match (&usage.icon, &usage.icon_path) {
        (Some(stem), _) => Some(picture::catalog(stem, side, theme)),
        (None, Some(path)) => {
            let dress = picture::plated(side, theme);
            Some(picture::file_dressed(path, gpui_size(side, side), Fit::Contain, dress))
        }
        (None, None) => None,
    };
    let base = div().flex_none().size(side).flex().items_center().justify_center();
    let Some(source) = source else {
        return base.child(AppIcon::new(ItemKind::App, None).size(size)).into_any_element();
    };
    base.child(
        img(source)
            .size(side)
            .object_fit(ObjectFit::Contain)
            .with_fallback(move || AppIcon::new(ItemKind::App, None).size(size).into_any_element()),
    )
    .into_any_element()
}

/// A program's icon in a list: its own one bare, a glyph on a tile when it has none.
fn row_icon(theme: &Theme, usage: &Usage, size: f32) -> AnyElement {
    if usage.icon.is_some() || usage.icon_path.is_some() {
        dock_icon(theme, usage, size)
    } else {
        tile_with(theme, usage, size, usage.window.is_none(), false)
    }
}

/// The circular tile with an app's icon for the compact widget rail.
pub fn circular_tile(theme: &Theme, usage: &Usage, size: f32, background: bool) -> AnyElement {
    tile_with(theme, usage, size, background, true)
}

fn element_id(surface: &str, part: &str, key: &str) -> SharedString {
    format!("{surface}:{part}:{key}").into()
}

/// Side of the End task button, apart from the row it ends.
pub const END: f32 = 22.0;
/// Between a row and its End task button.
pub const END_GAP: f32 = 6.0;

/// A labeled close action; nothing for protected processes (their place is kept).
pub fn close_button(surface: &str, theme: &Theme, usage: &Usage, window: &mut Window, cx: &mut App) -> AnyElement {
    let slot = div().flex_none().size(theme.px(END));
    if usage.protected {
        return slot.into_any_element();
    }
    let id: zuno_shell::gpui::ElementId = element_id(surface, "end", &usage.key).into();
    let label = t_with(cx, "widgets.openApps.endNamed", &[("name", &usage.name)]);
    let tip = t(cx, "widgets.openApps.endTask");
    let key = usage.key.clone();
    let monitor = Monitor::get(cx);
    let (el, i) = interactive(
        id.clone(),
        label,
        Some(handler(move |_, cx| monitor.update(cx, |m, cx| m.request_end(&key, cx)))),
        window,
        cx,
    );
    let c = &theme.tokens().colors;
    let dock_preview = surface == "dock-apps";
    // Quiet until the pointer is on it: a list of red buttons would shout.
    let ink = mix(hsla(c.text_tertiary), hsla(c.danger), i.hover);
    let el = el
        .size_full()
        .relative()
        .rounded(theme.px(6.0))
        .bg(hsla(c.danger).opacity(0.14 * i.hover))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .active(|s| s.opacity(PRESSED_OPACITY))
        .when(!dock_preview, |el| el.tooltip(Tooltip::text(tip.clone())))
        .when(dock_preview && i.hover > 0.0, |el| {
            el.child(div().absolute().right(theme.px(END + 4.0)).child(Label::new(tip.clone())))
        })
        .child(Glyph::new("cancel").size(13.0).color(ink))
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 1.0)));
    slot.child(ui::measure(&id, el, window, cx).size_full()).into_any_element()
}

/// A text button of a row (confirm or cancel).
#[allow(clippy::too_many_arguments)]
pub fn text_button(
    id: SharedString,
    theme: &Theme,
    label: SharedString,
    color: Rgba,
    tinted: bool,
    glyph: Option<&'static str>,
    on: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id: zuno_shell::gpui::ElementId = id.into();
    let (el, i) = interactive(id.clone(), label.clone(), Some(handler(on)), window, cx);
    let el = el
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .h(theme.px(24.0))
        .gap(theme.px(4.0))
        .rounded(theme.px(6.0))
        .cursor_pointer()
        .active(|s| s.opacity(PRESSED_OPACITY))
        .map(|el| {
            if tinted {
                el.px(theme.px(8.0)).bg(hsla(color).opacity(0.06 + 0.06 * i.hover))
            } else {
                el.px(theme.px(3.0)).bg(hsla(color).opacity(0.08 * i.hover))
            }
        })
        .children(glyph.map(|g| Glyph::new(g).size(11.0).color(hsla(color))))
        .child(text(theme, label, 10.0, color, FontWeight::SEMIBOLD))
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 1.0)));
    ui::measure(&id, el, window, cx).into_any_element()
}

/// What replaces a row's numbers while End task is asking, working or has failed.
pub fn pending(surface: &str, theme: &Theme, usage: &Usage, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let state = Monitor::read(cx)?;
    let (confirming, ending, failed) =
        (state.confirming(&usage.key), state.ending(&usage.key), state.failed(&usage.key));
    let c = &theme.tokens().colors;
    let row = div().flex_none().flex().items_center().gap(theme.px(6.0));
    if ending {
        let label = t(cx, "widgets.openApps.ending");
        return Some(row.child(text(theme, label, 10.0, c.text_secondary, FontWeight::NORMAL)).into_any_element());
    }
    if failed {
        let label = t(cx, "widgets.openApps.failed");
        return Some(row.child(text(theme, label, 10.0, c.danger, FontWeight::SEMIBOLD)).into_any_element());
    }
    if !confirming {
        return None;
    }
    let (monitor, key) = (Monitor::get(cx), usage.key.clone());
    let end = t(cx, "widgets.openApps.endTask");
    let end = text_button(
        element_id(surface, "yes", &usage.key),
        theme,
        end,
        c.danger,
        true,
        Some("cancel"),
        move |_, cx| monitor.update(cx, |m, cx| m.end(&key, cx)),
        window,
        cx,
    );
    let monitor = Monitor::get(cx);
    let keep = t(cx, "widgets.openApps.cancel");
    let keep = text_button(
        element_id(surface, "no", &usage.key),
        theme,
        keep,
        c.text_secondary,
        false,
        None,
        move |_, cx| monitor.update(cx, |m, cx| m.cancel_end(cx)),
        window,
        cx,
    );
    Some(row.child(end).child(keep).into_any_element())
}

/// A list of rows that holds its order while the pointer is over it.
pub fn holding(id: SharedString, cx: &mut App) -> zuno_shell::gpui::Stateful<Div> {
    let monitor = Monitor::get(cx);
    div().id(zuno_shell::gpui::ElementId::from(id)).on_hover(move |over, _, cx| {
        let over = *over;
        monitor.update(cx, |m, cx| m.hold(over, cx));
    })
}

/// An app name that gives way to the numbers.
pub fn name(theme: &Theme, content: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    div()
        .w_full()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_size(theme.px(size))
        .line_height(theme.px((size * 1.35).round()))
        .font_weight(theme.semibold())
        .text_color(hsla(color))
        .child(content.into())
}

// ---- Rows --------------------------------------------------------------------------------------

/// Sizes of a list of programs, logical px. A column of 0 is not drawn.
#[derive(Clone, Copy)]
pub struct Rows {
    pub surface: &'static str,
    pub height: f32,
    pub icon: f32,
    pub font: f32,
    pub cpu: f32,
    pub memory: f32,
    /// Its share of the heaviest one's load, under the name.
    pub bar: bool,
    /// Process count (and disk) under the name.
    pub detail: bool,
}

/// What a list shows, and whether a click counts (not the one that ends a drag of the card).
pub struct List<'a> {
    pub snapshot: &'a Snapshot,
    pub options: &'a Options,
    pub clicked: Rc<dyn Fn(&mut App) -> bool>,
}

/// Inside padding of a row.
const ROW_PAD: f32 = 5.0;
const ROW_GAP: f32 = 6.0;

/// A figure in its column, against its right edge.
pub fn figure(theme: &Theme, value: SharedString, size: f32, width: f32, color: Rgba) -> Div {
    div()
        .flex_none()
        .w(theme.px(width))
        .flex()
        .justify_end()
        .child(text(theme, value, size, color, FontWeight::SEMIBOLD).numeric())
}

/// The names of the columns, over the figures of `rows`.
pub fn column_heads(rows: &Rows, theme: &Theme, cx: &App) -> Div {
    let color = theme.tokens().colors.text_tertiary;
    let head = |key: &str, width: f32| {
        (width > 0.0).then(|| {
            let label = text(theme, t(cx, key), 9.0, color, FontWeight::BOLD);
            div().flex_none().w(theme.px(width)).flex().justify_end().child(label)
        })
    };
    div()
        .flex_none()
        .w_full()
        .h(theme.px(14.0))
        .flex()
        .items_center()
        .gap(theme.px(ROW_GAP))
        .pl(theme.px(ROW_PAD))
        .pr(theme.px(ROW_PAD + END + END_GAP))
        .child(div().flex_1().child(text(theme, t(cx, "widgets.openApps.app"), 9.0, color, FontWeight::BOLD)))
        .children(head("widgets.openApps.cpu", rows.cpu))
        .children(head("widgets.openApps.ram", rows.memory))
}

/// What the list is ordered by, for the bar of each row.
fn load(usage: &Usage, sort: Sort) -> f32 {
    match sort {
        Sort::Usage => usage.score,
        Sort::Cpu => usage.cpu,
        Sort::Memory => (usage.memory >> 20) as f32,
        Sort::Gpu => usage.gpu,
    }
}

/// Rows grow up to this much when fewer programs than fit are listed, so a short list fills its box.
const STRETCH: f32 = 1.35;

/// The programs as rows that come, go and change place, in a box for `room` of them. `draw` gives
/// a row's content, from its icon to its figures. Before the first reading, their outlines.
#[allow(clippy::too_many_arguments)]
pub fn list(
    rows: &Rows,
    list: &List,
    usages: &[&Usage],
    room: usize,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    draw: impl Fn(&Usage, &mut Window, &mut App) -> Vec<AnyElement>,
) -> AnyElement {
    let s = |v: f32| theme.px(v);
    let sort = list.options.sort;
    let id = |part: &str| SharedString::from(format!("{}:{part}", rows.surface));
    let height = animate(id("height"), room as f32 * rows.height, Transition::data(cx), window, cx);
    let filled = (room * usize::from(!usages.is_empty())) as f32 / usages.len().max(1) as f32;
    let full = rows.height;
    let tall = full * filled.clamp(1.0, STRETCH);
    let rows = &Rows { height: animate(id("row"), tall, Transition::data(cx), window, cx), ..*rows };
    // The few that still leave room stand in the middle of it.
    let spare = if usages.is_empty() { 0.0 } else { (room as f32 * full - usages.len() as f32 * tall).max(0.0) / 2.0 };
    let spare = animate(id("spare"), spare, Transition::data(cx), window, cx);
    let unknown = list.snapshot.apps.is_empty() && list.snapshot.background.is_empty();
    let ghost = animate(id("ghosts"), f32::from(u8::from(unknown)), Transition::enter(cx), window, cx);

    let peak = usages.iter().map(|u| load(u, sort)).fold(0.0_f32, f32::max).max(1.0);
    let items = usages.iter().map(|u| (u.key.clone(), (*u).clone())).collect();
    let placed = motion::rows(id("rows"), items, window, cx);
    let mut out = Vec::new();
    for row in placed {
        let share = if row.leaving { 0.0 } else { load(&row.item, sort) / peak };
        let content = app_row(rows, list, &row.item, share, row.leaving, theme, window, cx, &draw);
        out.push(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(s(spare + row.place * rows.height))
                .h(s(rows.height))
                .opacity(row.opacity)
                .child(content),
        );
    }
    holding(id("list"), cx)
        .flex_none()
        .relative()
        .w_full()
        .h(s(height))
        .when(ghost > 0.0, |el| {
            el.child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(ghost)
                    .flex()
                    .flex_col()
                    .children((0..room).map(|i| ghost_row(rows, i, theme))),
            )
        })
        .children(out)
        .into_any_element()
}

/// The outline of a row nobody knows yet, each name of another length.
fn ghost_row(rows: &Rows, index: usize, theme: &Theme) -> Div {
    let color = hsla(theme.tokens().colors.track);
    let s = |v: f32| theme.px(v);
    let line = |width: f32| div().flex_none().w(s(width)).h(s(5.0)).rounded_full().bg(color);
    let name = [0.62, 0.44, 0.54, 0.36][index % 4];
    div()
        .flex_none()
        .h(s(rows.height))
        .flex()
        .items_center()
        .gap(s(ROW_GAP))
        .pl(s(ROW_PAD))
        .pr(s(ROW_PAD + END + END_GAP))
        .child(div().flex_none().size(s(rows.icon)).rounded(s((rows.icon / 4.0).round())).bg(color))
        .child(div().flex_1().child(div().w(relative(name)).h(s(5.0)).rounded_full().bg(color)))
        .children([rows.cpu, rows.memory].into_iter().filter(|w| *w > 0.0).map(|w| line(w * 0.7)))
}

/// Opacity of what a surface shows: dimmed while it is a reading from before and the first current
/// one is on its way.
pub fn freshness(surface: &str, window: &mut Window, cx: &mut App) -> f32 {
    let target = if Monitor::refreshing(cx) { 0.5 } else { 1.0 };
    animate(SharedString::from(format!("{surface}:fresh")), target, Transition::data(cx), window, cx)
}

/// One program: its icon, name and figures, and its share of the heaviest one's load. A click brings
/// its window forward; End task has its own place after the row.
#[allow(clippy::too_many_arguments)]
fn app_row(
    rows: &Rows,
    list: &List,
    usage: &Usage,
    share: f32,
    leaving: bool,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    draw: &impl Fn(&Usage, &mut Window, &mut App) -> Vec<AnyElement>,
) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let (surface, key) = (rows.surface, usage.key.as_str());
    let id: ElementId = element_id(surface, "row", key).into();
    let (target, clicked) = (usage.window.filter(|_| !leaving), list.clicked.clone());
    let on = target.map(|hwnd| {
        handler(move |_, cx| {
            cx.stop_propagation();
            if clicked(cx) {
                super::open(Some(hwnd));
            }
        })
    });
    let (el, i) = interactive(id.clone(), usage.name.clone(), on, window, cx);
    let share = eased(format!("{surface}:share:{key}"), share.clamp(0.0, 1.0), 0.04, window, cx).clamp(0.0, 1.0);
    let light = if list.options.sort == Sort::Memory { c.chart_memory } else { c.accent };
    let radius = s(theme.corners(6.0));
    let ink = if usage.window.is_some() { c.text_primary } else { c.text_secondary };
    let pending = if leaving { None } else { pending(surface, theme, usage, window, cx) };
    let detail = if rows.detail { detail(usage, list.options, cx) } else { None };
    let figures = if pending.is_some() { Vec::new() } else { draw(usage, window, cx) };
    let el = el
        .relative()
        .w_full()
        .h(s(rows.height - 2.0))
        .flex()
        .items_center()
        .gap(s(ROW_GAP))
        .px(s(ROW_PAD))
        .rounded(radius)
        .when(target.is_some(), |el| el.cursor_pointer().active(|s| s.opacity(PRESSED_OPACITY)))
        .child(div().absolute().inset_0().rounded(radius).bg(hsla(c.subtle_hover)).opacity(i.hover))
        .child(div().relative().child(row_icon(theme, usage, rows.icon)))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(name(theme, usage.name.clone(), rows.font, ink))
                .when(rows.bar, |el| {
                    el.gap(s(2.0)).child(
                        div()
                            .h(s(3.0))
                            .w_full()
                            .rounded_full()
                            .bg(hsla(c.track))
                            .child(div().h_full().w(relative(share)).min_w(s(3.0)).rounded_full().bg(hsla(light))),
                    )
                })
                .children(detail.map(|d| name(theme, d, 9.0, c.text_tertiary).font_weight(FontWeight::NORMAL))),
        )
        .children(figures)
        .when(i.ring, |el| el.child(focus_ring(theme, radius, 0.0)));
    let row = div()
        .size_full()
        .flex()
        .items_center()
        .gap(s(END_GAP))
        .child(ui::measure(&id, el, window, cx).flex_1().min_w_0());
    match pending {
        Some(pending) => row.child(pending),
        None if leaving => row.child(div().flex_none().w(s(END))),
        None => row.child(close_button(surface, theme, usage, window, cx)),
    }
    .into_any_element()
}

/// The CPU and memory figures of a row in the columns of `rows`.
pub fn figures(
    rows: &Rows,
    list: &List,
    usage: &Usage,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let color = theme.tokens().colors.text_primary;
    let (surface, key) = (rows.surface, &usage.key);
    let size = rows.font - 1.0;
    let mut out = Vec::new();
    if rows.cpu > 0.0 {
        let cpu = moving(format!("{surface}:cpu:{key}"), usage.cpu, window, cx);
        let value = if list.snapshot.system.cpu.is_some() { percent_text(cpu) } else { "—".into() };
        out.push(figure(theme, value, size, rows.cpu, color).into_any_element());
    }
    if rows.memory > 0.0 {
        let memory = moving_bytes(format!("{surface}:ram:{key}"), usage.memory, window, cx);
        let value = memory_text(memory, list.options, list.snapshot.system.memory_total);
        out.push(figure(theme, value, size, rows.memory, color).into_any_element());
    }
    out
}

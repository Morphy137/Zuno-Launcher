//! The widget's cards: the compact one (panel, desktop Small and Medium) and the large desktop
//! table.

use std::rc::Rc;

use zuno_core::{
    open_apps::{Options, Selection, Snapshot, Sort, Usage, end, format_bytes},
    tokens::Shadow,
    widgets::WidgetSize,
};
use zuno_shell::gpui::{
    AnyElement, App, BorrowAppContext as _, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _, relative,
};
use zuno_ui::{
    Theme,
    components::{Glyph, ScrollArea},
    i18n::{plural, t, t_with},
    style::Feedback as _,
    style::focus_ring,
    theme::hsla,
};

use super::{monitor::Monitor, parts};
use crate::{
    app::{Input, Inputs},
    hub::ui::{self, handler, interactive},
    state::Store,
    widgets::Host,
};

/// Widths of the large card's columns, design px.
const COL_CPU: f32 = 84.0;
const COL_RAM: f32 = 70.0;
const COL_GPU: f32 = 30.0;
const COL_END: f32 = 24.0;

struct Data {
    theme: Theme,
    options: Options,
    snapshot: Rc<Snapshot>,
    /// Tells the panel's and the desktop's element ids apart.
    surface: &'static str,
}

pub fn body(size: WidgetSize, host: Host, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let desktop = matches!(host, Host::Desktop(_));
    let theme = Theme::for_window(window, cx).clone();
    let options = Store::of(cx).config.open_apps();
    let Some(snapshot) = Monitor::snapshot(cx) else {
        let c = &theme.tokens().colors;
        let label = t(cx, "widgets.openApps.measuring");
        let text = parts::text(&theme, label, 12.0, c.text_secondary, FontWeight::NORMAL);
        if desktop {
            return vec![
                div()
                    .w_full()
                    .flex_1()
                    .h_full()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(text)
                    .into_any_element(),
            ];
        }
        return vec![text.into_any_element()];
    };
    let surface = match size {
        WidgetSize::Large => "apps-l",
        WidgetSize::Medium => "apps-m",
        WidgetSize::Small => "apps-s",
    };
    let data = Data { theme, options, snapshot, surface };
    let content = match size {
        WidgetSize::Large => large(&data, window, cx),
        _ => compact(&data, size, desktop, window, cx),
    };
    vec![content]
}

fn separator(theme: &Theme) -> AnyElement {
    div().flex_none().w_full().h(theme.px(1.0)).bg(hsla(theme.tokens().colors.stroke)).into_any_element()
}

// ---- Compact ----------------------------------------------------------------------------------

fn compact(data: &Data, size: WidgetSize, desktop: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let Data { theme, options, snapshot, surface } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let system = &snapshot.system;
    let rows = if size == WidgetSize::Small { 3 } else { 4 };
    let selection = Monitor::get(cx).read(cx).selection(snapshot, options);
    let hidden = snapshot.apps.len().saturating_sub(selection.apps.len().min(rows));

    let head = div()
        .flex_none()
        .flex()
        .gap(s(12.0))
        .when(options.cpu, |el| {
            let value = system.cpu.map_or_else(|| "—".into(), parts::whole_percent);
            let fraction = system.cpu.unwrap_or(0.0) / 100.0;
            el.child(parts::stat(theme, t(cx, "widgets.openApps.cpu"), value, fraction, c.accent, 14.0))
        })
        .when(options.memory, |el| {
            let value = match options.memory_as {
                zuno_core::open_apps::MemoryAs::Gigabytes => format_bytes(system.memory_used).into(),
                zuno_core::open_apps::MemoryAs::Percent => parts::whole_percent(system.memory_percent()),
            };
            let fraction = system.memory_percent() / 100.0;
            el.child(parts::stat(theme, t(cx, "widgets.openApps.ram"), value, fraction, c.chart_memory, 14.0))
        });

    let desktop_rows = Monitor::get(cx).read(cx).top_usage(snapshot, options, 7);
    let shown = if desktop { &desktop_rows } else { &selection.apps };
    let apps: Vec<AnyElement> = shown
        .iter()
        .take(if desktop { if size == WidgetSize::Small { 1 } else { 2 } } else { rows })
        .map(|usage| compact_row(data, usage, size, desktop, window, cx))
        .collect();
    let list = parts::holding(format!("{surface}:list").into(), cx)
        .when(desktop, |el| el.flex_1().min_h_0().overflow_hidden())
        .flex()
        .flex_col()
        .gap(s(if desktop { 3.0 } else { 9.0 }))
        .children(apps);

    let mut footer = Vec::new();
    if !desktop && hidden > 0 {
        footer.push(plural(cx, "widgets.openApps.moreApps", hidden as u64, &[]).to_string());
    }
    if !desktop && !selection.background.is_empty() {
        let count = selection.background.len();
        footer.push(t_with(cx, "widgets.openApps.backgroundCount", &[("count", &count)]).to_string());
    }
    let footer = (!footer.is_empty()).then(|| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(s(6.0))
            .child(Glyph::new("layers").size(11.0).color(hsla(c.text_tertiary)))
            .child(parts::name(theme, footer.join(" · "), 11.0, c.text_secondary))
    });

    div()
        .when(desktop, |el| el.w_full().flex_1().h_full().min_h_0())
        .flex()
        .flex_col()
        .gap(s(if desktop { 3.0 } else { 9.0 }))
        .child(head)
        .child(separator(theme))
        .when(desktop, |el| {
            el.child(
                div()
                    .flex()
                    .gap(s(4.0))
                    .child(div().flex_1().child(parts::text(
                        theme,
                        t(cx, "widgets.openApps.app"),
                        9.0,
                        c.text_tertiary,
                        FontWeight::BOLD,
                    )))
                    .when(options.cpu, |el| {
                        el.child(parts::text(
                            theme,
                            t(cx, "widgets.openApps.cpu"),
                            9.0,
                            c.text_tertiary,
                            FontWeight::BOLD,
                        ))
                    })
                    .when(options.memory && size != WidgetSize::Small, |el| {
                        el.child(parts::text(
                            theme,
                            t(cx, "widgets.openApps.ram"),
                            9.0,
                            c.text_tertiary,
                            FontWeight::BOLD,
                        ))
                    })
                    .child(div().w(s(24.0))),
            )
        })
        .child(list)
        .children(footer)
        .into_any_element()
}

fn compact_row(
    data: &Data,
    usage: &Usage,
    size: WidgetSize,
    desktop: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Data { theme, options, snapshot, surface } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let pending = parts::pending(surface, theme, usage, window, cx);
    let mut row = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(s(if desktop { 4.0 } else { 8.0 }))
        .min_h(s(if desktop { 24.0 } else { 34.0 }))
        .child(parts::tile(theme, usage, 18.0, false));
    let mut name = div().flex_1().min_w_0().child(parts::name(
        theme,
        usage.name.clone(),
        if desktop { 12.0 } else { 13.0 },
        c.text_primary,
    ));
    if let Some(pending) = pending {
        return row.child(name).child(pending).into_any_element();
    }
    let mut metrics = div().flex().items_center().gap(s(if desktop { 4.0 } else { 8.0 }));
    let font = if desktop { 11.0 } else { 12.0 };
    if options.cpu {
        let value = if snapshot.system.cpu.is_some() { parts::percent_text(usage.cpu) } else { "—".into() };
        metrics = metrics.child(parts::text(theme, value, font, c.text_primary, FontWeight::BOLD));
    }
    if options.memory && size != WidgetSize::Small {
        let value = parts::memory_text(usage.memory, options, snapshot.system.memory_total);
        metrics = metrics.child(parts::text(theme, value, font, c.text_primary, FontWeight::SEMIBOLD));
    }
    if desktop {
        row = row.child(name).child(metrics.flex_none());
    } else {
        name = name.child(metrics);
        row = row.child(name);
    }
    row.child(parts::close_button(surface, theme, usage, window, cx)).into_any_element()
}

// ---- Large ------------------------------------------------------------------------------------

fn large(data: &Data, window: &mut Window, cx: &mut App) -> AnyElement {
    let Data { theme, options, snapshot, surface } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let selection = Monitor::get(cx).read(cx).selection(snapshot, options);

    let header = large_header(data, &selection, window, cx);
    let tiles = system_tiles(data, &selection, cx);

    let head = |label: SharedString| parts::text(theme, label, 9.0, c.text_tertiary, FontWeight::BOLD);
    let table_head = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(s(8.0))
        .h(s(14.0))
        .child(div().flex_1().child(head(t(cx, "widgets.openApps.app"))))
        .when(options.cpu, |el| el.child(div().flex_none().w(s(COL_CPU)).child(head(t(cx, "widgets.openApps.cpu")))))
        .when(options.memory, |el| el.child(div().flex_none().w(s(COL_RAM)).child(head(t(cx, "widgets.openApps.ram")))))
        .when(options.gpu, |el| {
            el.child(div().flex_none().w(s(COL_GPU)).flex().justify_end().child(head(t(cx, "widgets.openApps.gpu"))))
        })
        .child(div().flex_none().w(s(COL_END)));

    let shown = Monitor::get(cx).read(cx).top_usage(snapshot, options, 6);
    let peak = shown.iter().flat_map(|u| u.history.iter().copied()).fold(10.0_f32, f32::max);
    let heaviest = shown.iter().map(|u| u.memory).max().unwrap_or(1).max(1);
    let apps: Vec<AnyElement> = shown.iter().map(|u| large_row(data, u, false, peak, heaviest, window, cx)).collect();
    let rows_scroll = ScrollArea::new("open-apps-desktop-scroll")
        .flex_1()
        .min_h_0()
        .mr(s(-14.0))
        .child(div().w_full().min_w_0().pr(s(14.0)).flex().flex_col().gap(s(4.0)).children(apps));
    let table = parts::holding(format!("{surface}:list").into(), cx)
        .w_full()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(s(4.0))
        .child(table_head)
        .child(separator(theme))
        .child(rows_scroll);

    let updates = t_with(cx, "widgets.openApps.updates", &[("seconds", &options.interval_seconds())]);
    let footer = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(s(6.0))
        .child(Glyph::new("reset").size(11.0).color(hsla(c.text_tertiary)))
        .child(parts::text(theme, updates, 10.0, c.text_tertiary, FontWeight::NORMAL))
        .child(div().flex_1())
        .child(task_manager_link(surface, theme, window, cx));

    // A faint accent light in the top right corner.
    let glow = div()
        .absolute()
        .top(s(8.0))
        .right(s(56.0))
        .size(s(32.0))
        .rounded_full()
        .shadow(vec![theme.shadow(&Shadow::new(0.0, 0.0, 64.0, c.accent_glow))]);
    div()
        .relative()
        .w_full()
        .flex_1()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(s(14.0))
        // The card pads 16; the design's large card pads 20.
        .p(s(4.0))
        .child(glow)
        .child(header)
        .child(tiles)
        .child(table)
        .child(footer)
        .into_any_element()
}

/// "Open Task Manager ↗".
pub fn task_manager_link(surface: &str, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &theme.tokens().colors;
    let id: zuno_shell::gpui::ElementId = SharedString::from(format!("{surface}:taskmgr")).into();
    let label = t(cx, "widgets.openApps.taskManager");
    let (el, i) = interactive(
        id.clone(),
        label.clone(),
        Some(handler(|_, cx| {
            cx.background_executor().spawn(async { end::open_task_manager() }).detach();
        })),
        window,
        cx,
    );
    let el = el
        .flex_none()
        .flex()
        .items_center()
        .gap(theme.px(4.0))
        .dimming()
        .child(parts::text(theme, label, 10.0, c.accent_glyph, FontWeight::SEMIBOLD))
        .child(Glyph::new("arrowUpRight").size(11.0).color(hsla(c.accent_glyph)))
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 2.0)));
    ui::measure(&id, el, window, cx).into_any_element()
}

fn large_header(data: &Data, _selection: &Selection, window: &mut Window, cx: &mut App) -> AnyElement {
    let Data { theme, options, snapshot, surface } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let mut summary = vec![plural(cx, "widgets.openApps.appCount", snapshot.apps.len() as u64, &[]).to_string()];
    let (sorted, sorts): (&str, &[(Sort, &str)]) = (
        match options.sort {
            Sort::Usage => "widgets.openApps.sortedBy.usage",
            Sort::Cpu => "widgets.openApps.sortedBy.cpu",
            Sort::Memory => "widgets.openApps.sortedBy.memory",
            Sort::Gpu => "widgets.openApps.sortedBy.gpu",
        },
        &[
            (Sort::Usage, "widgets.openApps.sort.usage"),
            (Sort::Cpu, "widgets.openApps.cpu"),
            (Sort::Memory, "widgets.openApps.ram"),
            (Sort::Gpu, "widgets.openApps.gpu"),
        ],
    );
    summary.push(t(cx, sorted).to_string());
    let mut segments = Vec::new();
    for &(sort, key) in sorts {
        let selected = options.sort == sort;
        let id: zuno_shell::gpui::ElementId = SharedString::from(format!("{surface}:sort:{key}")).into();
        let label = t(cx, key);
        let (el, i) =
            interactive(id.clone(), label.clone(), Some(handler(move |_, cx| set_sort(sort, cx))), window, cx);
        let el = el
            .flex_none()
            .h(s(20.0))
            .px(s(8.0))
            .flex()
            .items_center()
            .rounded(s(4.0))
            .map(|el| {
                if selected {
                    el.bg(hsla(c.field_focus)).shadow(theme.shadows(&theme.tokens().shadows.control))
                } else {
                    el.pressable(theme)
                }
            })
            .child(parts::text(
                theme,
                label,
                10.0,
                if selected { c.text_primary } else { c.text_tertiary },
                if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL },
            ))
            .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 0.0)));
        segments.push(ui::measure(&id, el, window, cx));
    }
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(s(10.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(parts::text(theme, t(cx, "widgets.kind.openApps"), 14.0, c.text_primary, FontWeight::BOLD))
                .child(parts::name(theme, summary.join(" · "), 10.0, c.text_tertiary).font_weight(FontWeight::NORMAL)),
        )
        .child(div().flex_none().flex().gap(s(2.0)).p(s(2.0)).rounded(s(6.0)).bg(hsla(c.subtle)).children(segments))
        .into_any_element()
}

fn set_sort(sort: Sort, cx: &mut App) {
    let (_, changes) = cx.update_global(|store: &mut Store, _| store.edit(|c| c.edit_open_apps(|o| o.sort = sort)));
    cx.global::<Inputs>().send(Input::StoreEdited(changes));
}

fn system_tiles(data: &Data, selection: &Selection, cx: &mut App) -> AnyElement {
    let Data { theme, options, snapshot, .. } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let system = &snapshot.system;
    let tile = |label: SharedString, value: SharedString, chart: AnyElement, note: SharedString| {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(s(6.0))
            .p(s(10.0))
            .rounded(s(8.0))
            .bg(hsla(c.subtle))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .child(parts::text(theme, label, 9.0, c.text_tertiary, FontWeight::BOLD))
                    .child(parts::text(theme, value, 15.0, c.text_primary, FontWeight::BOLD)),
            )
            .child(chart)
            .child(parts::name(theme, note, 9.0, c.text_tertiary).font_weight(FontWeight::NORMAL))
    };
    let history = zuno_core::open_apps::SYSTEM_HISTORY;
    let spark =
        |values: &[f32], color| parts::spark(theme, values, history, 100.0, color, 22.0).w_full().into_any_element();
    let mut tiles = Vec::new();
    if options.cpu {
        let ghz = format!("{:.1}", f64::from(system.base_mhz) / 1000.0);
        let note = plural(cx, "widgets.openApps.cores", u64::from(system.cores), &[("ghz", &ghz)]);
        let value = system.cpu.map_or_else(|| SharedString::from("—"), parts::whole_percent);
        let chart = spark(&system.cpu_history, c.accent);
        tiles.push(tile(t(cx, "widgets.openApps.cpu"), value, chart, note));
    }
    if options.memory {
        // The heaviest apps as segments of the memory in use, the rest of it in grey.
        let colors = [c.accent, c.icon_folder, c.chart_memory, c.chart_gpu, c.success];
        let total = system.memory_total.max(1) as f32;
        let mut taken = 0.0;
        let mut segments: Vec<AnyElement> = Vec::new();
        for (usage, color) in selection.apps.iter().zip(colors) {
            let share = (usage.memory as f32 / total).min(1.0 - taken);
            taken += share;
            segments.push(div().h_full().w(relative(share)).bg(hsla(color)).mr(s(1.0)).into_any_element());
        }
        let rest = (system.memory_used as f32 / total - taken).max(0.0);
        segments.push(div().h_full().w(relative(rest)).bg(hsla(c.text_tertiary)).into_any_element());
        let chart = div()
            .h(s(22.0))
            .flex()
            .items_center()
            .child(div().w_full().h(s(8.0)).flex().overflow_hidden().bg(hsla(c.track)).children(segments))
            .into_any_element();
        let note = t_with(
            cx,
            "widgets.openApps.ofMemory",
            &[("total", &format_bytes(system.memory_total)), ("percent", &format!("{:.0}", system.memory_percent()))],
        );
        tiles.push(tile(t(cx, "widgets.openApps.ram"), format_bytes(system.memory_used).into(), chart, note));
    }
    if options.gpu {
        let note: SharedString = match (&system.gpu_name, system.gpu_memory) {
            // An idle second adapter holds nothing: its name alone says enough.
            (Some(name), Some(memory)) if memory >= 1 << 20 => format!("{name} · {}", format_bytes(memory)).into(),
            (Some(name), _) => name.clone().into(),
            _ => t(cx, "widgets.openApps.noGpu"),
        };
        let value = system.gpu.map_or_else(|| SharedString::from("—"), parts::whole_percent);
        let chart = spark(&system.gpu_history, c.chart_gpu);
        tiles.push(tile(t(cx, "widgets.openApps.gpu"), value, chart, note));
    }
    div().flex_none().flex().gap(s(8.0)).children(tiles).into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn large_row(
    data: &Data,
    usage: &Usage,
    background: bool,
    peak: f32,
    heaviest: u64,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Data { theme, options, snapshot, surface } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let ink = if background { c.text_secondary } else { c.text_primary };
    let detail = parts::detail(usage, options, cx);
    let name = div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(s(9.0))
        .child(parts::tile(theme, usage, 24.0, background))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(parts::name(theme, usage.name.clone(), 13.0, ink))
                .children(detail.map(|d| parts::name(theme, d, 9.0, c.text_tertiary).font_weight(FontWeight::NORMAL))),
        );
    let row = div().flex().items_center().gap(s(8.0)).h(s(36.0)).child(name);
    if let Some(pending) = parts::pending(surface, theme, usage, window, cx) {
        return row.child(pending).into_any_element();
    }
    let muted = c.text_tertiary;
    let series = |color| if background { muted } else { color };
    let button = parts::close_button(surface, theme, usage, window, cx);
    row.when(options.cpu, |el| {
        let value = if snapshot.system.cpu.is_some() { parts::percent_text(usage.cpu) } else { "—".into() };
        el.child(
            div()
                .flex_none()
                .w(s(COL_CPU))
                .flex()
                .items_center()
                .gap(s(6.0))
                .child(parts::spark(theme, &usage.history, 15, peak, series(c.accent), 16.0).w(s(42.0)))
                .child(parts::text(theme, value, 12.0, c.text_primary, FontWeight::BOLD)),
        )
    })
    .when(options.memory, |el| {
        let value = parts::memory_text(usage.memory, options, snapshot.system.memory_total);
        el.child(
            div()
                .flex_none()
                .w(s(COL_RAM))
                .flex()
                .flex_col()
                .gap(s(3.0))
                .child(parts::text(theme, value, 12.0, c.text_primary, FontWeight::BOLD))
                .child(parts::bar(theme, usage.memory as f32 / heaviest as f32, series(c.chart_memory))),
        )
    })
    .when(options.gpu, |el| {
        let color = if usage.gpu < 0.5 { muted } else { c.text_secondary };
        let value = parts::whole_percent(usage.gpu);
        el.child(div().flex_none().w(s(COL_GPU)).flex().justify_end().child(parts::text(
            theme,
            value,
            10.0,
            color,
            FontWeight::NORMAL,
        )))
    })
    .child(div().flex_none().w(s(COL_END)).flex().justify_end().child(button))
    .into_any_element()
}

//! The widget's cards: the compact one (panel, desktop Small and Medium) and the large desktop
//! table.

use std::rc::Rc;

use zuno_core::{
    open_apps::{MemoryAs, Options, SYSTEM_HISTORY, Selection, Snapshot, Sort, Usage, end, format_bytes, percent},
    tokens::Shadow,
    widgets::{WidgetKind, WidgetSize},
};
use zuno_shell::gpui::{
    AnyElement, App, BorrowAppContext as _, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _, relative,
};
use zuno_ui::{
    Theme,
    components::{Glyph, ScrollArea},
    i18n::{plural, t, t_with},
    motion,
    style::{Feedback as _, Numeric as _, focus_ring},
    theme::hsla,
};

use super::{monitor::Monitor, parts};
use crate::{
    app::{Input, Inputs},
    hub::ui::{self, handler, interactive},
    state::Store,
    widgets::{Actions, Host},
};

/// Widths of the large card's columns, design px.
const COL_CPU: f32 = 124.0;
const COL_RAM: f32 = 70.0;
const COL_GPU: f32 = 32.0;
/// The figure beside the CPU chart.
const COL_VALUE: f32 = 44.0;
const LARGE_ROWS: usize = 6;

struct Data {
    theme: Theme,
    options: Options,
    snapshot: Rc<Snapshot>,
    /// Tells the panel's and the desktop's element ids apart.
    surface: &'static str,
    clicked: Rc<dyn Fn(&mut App) -> bool>,
}

impl Data {
    fn list(&self) -> parts::List<'_> {
        parts::List { snapshot: &self.snapshot, options: &self.options, clicked: self.clicked.clone() }
    }
}

pub fn body(size: WidgetSize, host: Host, actions: &Actions, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let desktop = matches!(host, Host::Desktop(_));
    let theme = Theme::for_window(window, cx).clone();
    let options = Store::of(cx).config.open_apps();
    let snapshot = Monitor::snapshot(cx);
    let shown = motion::swap("open-apps:ready", snapshot.is_some(), snapshot, window, cx);
    let content = match shown.value {
        Some(snapshot) => {
            // The way in may start on an older reading: draw the current one.
            let snapshot = Monitor::snapshot(cx).unwrap_or(snapshot);
            let surface = match (desktop, size) {
                (false, _) => parts::PANEL,
                (true, WidgetSize::Large) => "apps-l",
                (true, WidgetSize::Medium) => "apps-m",
                (true, WidgetSize::Small) => "apps-s",
            };
            let data = Data { theme: theme.clone(), options, snapshot, surface, clicked: actions.clicked.clone() };
            match size {
                WidgetSize::Large if desktop => large(&data, window, cx),
                _ => compact(&data, size, desktop, window, cx),
            }
        }
        None => {
            let label = t(cx, "widgets.openApps.measuring");
            let text = parts::text(&theme, label, 12.0, theme.tokens().colors.text_secondary, FontWeight::NORMAL);
            div()
                .when(desktop, |el| el.w_full().flex_1().min_h_0().flex().items_center().justify_center())
                .child(text)
                .into_any_element()
        }
    };
    vec![
        div()
            .w_full()
            .min_w_0()
            .when(desktop, |el| el.flex_1().min_h_0())
            .flex()
            .flex_col()
            .opacity(shown.opacity)
            .child(content)
            .into_any_element(),
    ]
}

fn separator(theme: &Theme) -> AnyElement {
    div().flex_none().w_full().h(theme.px(1.0)).bg(hsla(theme.tokens().colors.stroke)).into_any_element()
}

// ---- Compact ----------------------------------------------------------------------------------

fn compact(data: &Data, size: WidgetSize, desktop: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let Data { theme, options, snapshot, surface, .. } = data;
    let c = &theme.tokens().colors;
    let small = desktop && size == WidgetSize::Small;
    let gap = 6.0;
    let rows = if small {
        // One figure has room: what the list is ordered by, or the CPU.
        let memory = options.memory && (!options.cpu || options.sort == Sort::Memory);
        let (cpu, memory) = if memory { (0.0, 46.0) } else { (if options.cpu { 40.0 } else { 0.0 }, 0.0) };
        parts::Rows { surface, height: 26.0, icon: 17.0, font: 12.0, cpu, memory, bar: true, detail: false }
    } else {
        let cpu = if options.cpu { 36.0 } else { 0.0 };
        let memory = if options.memory { 46.0 } else { 0.0 };
        parts::Rows { surface, height: 26.0, icon: 18.0, font: 12.0, cpu, memory, bar: true, detail: false }
    };
    let measures = options.cpu || options.memory;
    let (head, head_h) = if small { (gauges(data, window, cx), GAUGE) } else { (meters(data, window, cx), METER) };
    let heads = (!small).then(|| parts::column_heads(&rows, theme, cx));

    let monitor = Monitor::get(cx);
    let selection = monitor.read(cx).selection(snapshot, options);
    let (usages, room) = if desktop {
        // As many as fit under what is above them.
        let pad = if small { 10.0 } else { 12.0 };
        let mut left = size.size_for(WidgetKind::OpenApps).1 - 2.0 * pad;
        if measures {
            left -= head_h + gap;
        }
        if heads.is_some() {
            left -= 14.0 + gap;
        }
        let room = (left / rows.height).floor().max(1.0) as usize;
        (monitor.read(cx).top_usage(snapshot, options, room), room)
    } else {
        let usages: Vec<&Usage> = selection.apps.iter().copied().take(PANEL_ROWS).collect();
        let room = usages.len();
        (usages, room)
    };
    let list = data.list();
    let list = parts::list(&rows, &list, &usages, room, theme, window, cx, |usage, window, cx| {
        parts::figures(&rows, &list, usage, theme, window, cx)
    });

    let mut footer = Vec::new();
    if !desktop {
        let hidden = snapshot.open(options).count().saturating_sub(usages.len());
        if hidden > 0 {
            footer.push(plural(cx, "widgets.openApps.moreApps", hidden as u64, &[]).to_string());
        }
        if !selection.background.is_empty() {
            let count = selection.background.len();
            footer.push(t_with(cx, "widgets.openApps.backgroundCount", &[("count", &count)]).to_string());
        }
    }
    let footer = (!footer.is_empty()).then(|| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(theme.px(6.0))
            .child(Glyph::new("layers").size(11.0).color(hsla(c.text_tertiary)))
            .child(parts::name(theme, footer.join(" · "), 11.0, c.text_secondary))
    });

    div()
        .w_full()
        .when(desktop, |el| el.flex_1().min_h_0())
        .flex()
        .flex_col()
        .gap(theme.px(gap))
        .when(measures, |el| el.child(head))
        .children(heads)
        .child(list)
        .children(footer)
        .into_any_element()
}

/// Rows of the panel's card.
const PANEL_ROWS: usize = 5;
/// Heights of the two headers.
const GAUGE: f32 = 38.0;
const METER: f32 = 52.0;

/// The machine's CPU and memory in use: their share of the whole and their figure, easing.
struct Machine {
    cpu: (f32, SharedString),
    memory: (f32, SharedString),
}

impl Machine {
    fn of(data: &Data, window: &mut Window, cx: &mut App) -> Self {
        let Data { options, snapshot, surface, .. } = data;
        let system = &snapshot.system;
        let cpu = parts::moving(format!("{surface}:system:cpu"), system.cpu.unwrap_or(0.0), window, cx);
        let used = parts::moving_bytes(format!("{surface}:system:ram"), system.memory_used, window, cx);
        let share = percent(used, system.memory_total);
        let memory = match options.memory_as {
            MemoryAs::Gigabytes => format_bytes(used).into(),
            MemoryAs::Percent => parts::whole_percent(share),
        };
        let value = if system.cpu.is_some() { parts::whole_percent(cpu) } else { "—".into() };
        Self { cpu: (cpu / 100.0, value), memory: (share / 100.0, memory) }
    }
}

/// Two rings side by side.
fn gauges(data: &Data, window: &mut Window, cx: &mut App) -> AnyElement {
    let Data { theme, options, .. } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let machine = Machine::of(data, window, cx);
    let gauge = |label: &str, (share, value): (f32, SharedString), color| {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(s(7.0))
            .child(
                div()
                    .flex_none()
                    .relative()
                    .size(s(GAUGE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(parts::ring(theme, GAUGE, 4.0, share, color).absolute().top_0().left_0())
                    .child(parts::text(theme, t(cx, label), 9.0, c.text_secondary, FontWeight::BOLD)),
            )
            .child(parts::text(theme, value, 13.0, c.text_primary, FontWeight::BOLD).numeric())
    };
    div()
        .flex_none()
        .flex()
        .gap(s(4.0))
        .when(options.cpu, |el| el.child(gauge("widgets.openApps.cpu", machine.cpu, c.accent)))
        .when(options.memory, |el| el.child(gauge("widgets.openApps.ram", machine.memory, c.chart_memory)))
        .into_any_element()
}

/// The CPU of the last readings as a chart and the memory in use as a bar.
fn meters(data: &Data, window: &mut Window, cx: &mut App) -> AnyElement {
    let Data { theme, options, snapshot, surface, .. } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let machine = Machine::of(data, window, cx);
    let meter = |label: SharedString, value: SharedString, chart: AnyElement| {
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .justify_between()
            .p(s(7.0))
            .rounded(s(theme.corners(7.0)))
            .bg(hsla(c.subtle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(parts::text(theme, label, 9.0, c.text_tertiary, FontWeight::BOLD))
                    .child(parts::text(theme, value, 12.0, c.text_primary, FontWeight::BOLD).numeric()),
            )
            .child(chart)
    };
    let mut out = Vec::new();
    if options.cpu {
        let look = parts::Spark { slots: SYSTEM_HISTORY, max: 100.0, height: 18.0, color: c.accent };
        let id = format!("{surface}:system:spark");
        let history = &snapshot.system.cpu_history;
        let chart = parts::spark(&id, history, snapshot.reading, look, theme, window, cx);
        out.push(meter(t(cx, "widgets.openApps.cpu"), machine.cpu.1, chart));
    }
    if options.memory {
        let bar = div()
            .h(s(18.0))
            .flex()
            .items_center()
            .child(div().w_full().h(s(7.0)).rounded_full().overflow_hidden().bg(hsla(c.track)).child(
                div().h_full().w(relative(machine.memory.0.clamp(0.0, 1.0))).rounded_full().bg(hsla(c.chart_memory)),
            ))
            .into_any_element();
        out.push(meter(t(cx, "widgets.openApps.ram"), machine.memory.1, bar));
    }
    div().flex_none().h(s(METER)).flex().gap(s(6.0)).children(out).into_any_element()
}

// ---- Large ------------------------------------------------------------------------------------

fn large(data: &Data, window: &mut Window, cx: &mut App) -> AnyElement {
    let Data { theme, options, snapshot, surface, .. } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let selection = Monitor::get(cx).read(cx).selection(snapshot, options);

    let header = large_header(data, window, cx);
    let tiles = system_tiles(data, &selection, window, cx);

    let rows = parts::Rows {
        surface,
        height: 40.0,
        icon: 26.0,
        font: 13.0,
        cpu: if options.cpu { COL_CPU } else { 0.0 },
        memory: if options.memory { COL_RAM } else { 0.0 },
        bar: false,
        detail: true,
    };
    let gpu = options.gpu.then(|| {
        let label = parts::text(theme, t(cx, "widgets.openApps.gpu"), 9.0, c.text_tertiary, FontWeight::BOLD);
        div().flex_none().w(s(COL_GPU)).flex().justify_end().child(label)
    });
    let shown = Monitor::get(cx).read(cx).top_usage(snapshot, options, LARGE_ROWS);
    let peak = shown.iter().flat_map(|u| u.history.iter().copied()).fold(10.0_f32, f32::max);
    let heaviest = shown.iter().map(|u| u.memory).max().unwrap_or(1).max(1);
    let list = data.list();
    let list = parts::list(&rows, &list, &shown, LARGE_ROWS, theme, window, cx, |usage, window, cx| {
        large_figures(data, usage, peak, heaviest, window, cx)
    });
    let rows_scroll = ScrollArea::new("open-apps-desktop-scroll")
        .flex_1()
        .min_h_0()
        .mr(s(-14.0))
        .child(div().w_full().min_w_0().pr(s(14.0)).child(list));
    let table = div()
        .w_full()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(s(4.0))
        .child(parts::column_heads(&rows, theme, cx).children(gpu))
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

fn large_header(data: &Data, window: &mut Window, cx: &mut App) -> AnyElement {
    let Data { theme, options, snapshot, surface, .. } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let mut summary = vec![plural(cx, "widgets.openApps.appCount", snapshot.open(options).count() as u64, &[]).to_string()];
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

fn system_tiles(data: &Data, selection: &Selection, window: &mut Window, cx: &mut App) -> AnyElement {
    let Data { theme, options, snapshot, surface, .. } = data;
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
                    .child(parts::text(theme, value, 15.0, c.text_primary, FontWeight::BOLD).numeric()),
            )
            .child(chart)
            .child(parts::name(theme, note, 9.0, c.text_tertiary).font_weight(FontWeight::NORMAL))
    };
    let machine = Machine::of(data, window, cx);
    let spark = |name: &str, values: &[f32], color, window: &mut Window, cx: &mut App| {
        let look = parts::Spark { slots: SYSTEM_HISTORY, max: 100.0, height: 22.0, color };
        parts::spark(&format!("{surface}:system:{name}"), values, snapshot.reading, look, theme, window, cx)
    };
    let mut tiles = Vec::new();
    if options.cpu {
        let ghz = format!("{:.1}", f64::from(system.base_mhz) / 1000.0);
        let note = plural(cx, "widgets.openApps.cores", u64::from(system.cores), &[("ghz", &ghz)]);
        let chart = spark("spark", &system.cpu_history, c.accent, window, cx);
        tiles.push(tile(t(cx, "widgets.openApps.cpu"), machine.cpu.1, chart, note));
    }
    if options.memory {
        // The heaviest apps as segments of the memory in use, the rest of it in grey.
        let colors = [c.accent, c.icon_folder, c.chart_memory, c.chart_gpu, c.success];
        let total = system.memory_total.max(1) as f32;
        let mut taken = 0.0;
        let mut segments: Vec<AnyElement> = Vec::new();
        for (usage, color) in selection.apps.iter().zip(colors) {
            let share = (usage.memory as f32 / total).min(1.0 - taken);
            let share = parts::eased(format!("{surface}:segment:{}", segments.len()), share, 0.04, window, cx);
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
        tiles.push(tile(t(cx, "widgets.openApps.ram"), machine.memory.1, chart, note));
    }
    if options.gpu {
        let note: SharedString = match (&system.gpu_name, system.gpu_memory) {
            // An idle second adapter holds nothing: its name alone says enough.
            (Some(name), Some(memory)) if memory >= 1 << 20 => format!("{name} · {}", format_bytes(memory)).into(),
            (Some(name), _) => name.clone().into(),
            _ => t(cx, "widgets.openApps.noGpu"),
        };
        let gpu = parts::moving(format!("{surface}:system:gpu"), system.gpu.unwrap_or(0.0), window, cx);
        let value = if system.gpu.is_some() { parts::whole_percent(gpu) } else { "—".into() };
        let chart = spark("gpu-spark", &system.gpu_history, c.chart_gpu, window, cx);
        tiles.push(tile(t(cx, "widgets.openApps.gpu"), value, chart, note));
    }
    div().flex_none().flex().gap(s(8.0)).children(tiles).into_any_element()
}

/// A row's figures in the large table: the CPU with its chart, memory with its bar, and the GPU.
fn large_figures(
    data: &Data,
    usage: &Usage,
    peak: f32,
    heaviest: u64,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let Data { theme, options, snapshot, surface, .. } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let key = &usage.key;
    let mut out = Vec::new();
    if options.cpu {
        let cpu = parts::moving(format!("{surface}:cpu:{key}"), usage.cpu, window, cx);
        let value = if snapshot.system.cpu.is_some() { parts::percent_text(cpu) } else { "—".into() };
        let look = parts::Spark { slots: options.history_len(), max: peak, height: 16.0, color: c.accent };
        let id = format!("{surface}:spark:{key}");
        let chart = parts::spark(&id, &usage.history, snapshot.reading, look, theme, window, cx);
        out.push(
            div()
                .flex_none()
                .w(s(COL_CPU))
                .flex()
                .items_center()
                .justify_between()
                .child(div().flex_none().w(s(COL_CPU - COL_VALUE)).child(chart))
                .child(parts::figure(theme, value, 12.0, COL_VALUE - 4.0, c.text_primary))
                .into_any_element(),
        );
    }
    if options.memory {
        let memory = parts::moving_bytes(format!("{surface}:ram:{key}"), usage.memory, window, cx);
        let value = parts::memory_text(memory, options, snapshot.system.memory_total);
        out.push(
            div()
                .flex_none()
                .w(s(COL_RAM))
                .flex()
                .flex_col()
                .gap(s(3.0))
                .child(parts::figure(theme, value, 12.0, COL_RAM, c.text_primary))
                .child(parts::bar(theme, memory as f32 / heaviest as f32, c.chart_memory))
                .into_any_element(),
        );
    }
    if options.gpu {
        let gpu = parts::moving(format!("{surface}:gpu:{key}"), usage.gpu, window, cx);
        let color = if usage.gpu < 0.5 { c.text_tertiary } else { c.text_secondary };
        out.push(parts::figure(theme, parts::whole_percent(gpu), 11.0, COL_GPU, color).into_any_element());
    }
    out
}

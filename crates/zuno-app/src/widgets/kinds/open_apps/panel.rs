//! The hub panel's cards, one drawing per height: rings and the heaviest icons (Small), the totals
//! over a short list (Medium), the charts over a longer one (Large).

use zuno_core::{
    open_apps::{SYSTEM_HISTORY, Sort, Usage},
    tokens::Rgba,
    widgets::WidgetSize,
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, Window,
    div, prelude::FluentBuilder as _, relative,
};
use zuno_ui::{
    i18n::t,
    motion::{self, Transition, animate},
    style::{Feedback as _, Numeric as _, focus_ring},
    theme::hsla,
};

use super::{
    card::{Data, Machine, memory_segments},
    monitor::Monitor,
    parts,
};
use crate::hub::ui::{self, handler, interactive};

pub fn body(data: &Data, size: WidgetSize, window: &mut Window, cx: &mut App) -> AnyElement {
    let box_ = div().w_full().flex_1().min_h_0().flex();
    match size {
        WidgetSize::Small => small(data, box_, window, cx),
        WidgetSize::Medium => medium(data, box_.flex_col().justify_between(), window, cx),
        WidgetSize::Large => large(data, box_.flex_col().justify_between(), window, cx),
    }
    .into_any_element()
}

// ---- Small -------------------------------------------------------------------------------------

const RING: f32 = 45.0;
/// Under a ring or an icon: what it is, or how much.
const CAPTION: f32 = 9.0;
/// An app of the small card and how many fit beside the rings.
const CELL: f32 = 38.0;
const CELLS: usize = 3;
const ICON: f32 = 28.0;

fn small(data: &Data, base: Div, window: &mut Window, cx: &mut App) -> Div {
    let Data { theme, options, snapshot, surface, .. } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let machine = Machine::of(data, window, cx);
    let known = snapshot.system.memory_total > 0;
    let ring = |label: &str, share: f32, value: SharedString, color: Rgba| {
        div()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(s(4.0))
            .child(
                div()
                    .relative()
                    .size(s(RING))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(parts::ring(theme, RING, 5.0, share, color).absolute().top_0().left_0())
                    .child(parts::text(theme, value, 12.0, c.text_primary, FontWeight::BOLD).numeric()),
            )
            .child(parts::text(theme, t(cx, label), CAPTION, c.text_secondary, FontWeight::BOLD))
    };
    let memory = if known { parts::whole_percent(machine.memory.0 * 100.0) } else { "—".into() };
    let mut rings = Vec::new();
    if options.cpu {
        rings.push(ring("widgets.openApps.cpu", machine.cpu.0, machine.cpu.1, c.accent));
    }
    if options.memory {
        rings.push(ring("widgets.openApps.ram", machine.memory.0, memory, c.chart_memory));
    }
    // Without the rings there is room for more apps.
    let room = CELLS + 2 - rings.len();
    base.items_center()
        .justify_between()
        .child(div().flex_none().flex().gap(s(9.0)).children(rings))
        .child(div().flex_none().w(s(1.0)).h(s(44.0)).bg(hsla(c.stroke)))
        .child(heaviest(data, surface, room, window, cx))
}

/// The heaviest programs side by side: icon, how it compares with the first, and its figure.
fn heaviest(data: &Data, surface: &str, room: usize, window: &mut Window, cx: &mut App) -> AnyElement {
    let Data { theme, options, snapshot, .. } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let id = |part: &str| SharedString::from(format!("{surface}:cells:{part}"));
    let usages = Monitor::get(cx).read(cx).top_usage(snapshot, options, room);
    // Memory says something on a quiet PC too; the CPU of most programs is 0 most of the time.
    let by_cpu = options.sort == Sort::Cpu || !options.memory;
    let load = |u: &Usage| if by_cpu { u.cpu } else { (u.memory >> 20) as f32 };
    let peak = usages.iter().map(|u| load(u)).fold(0.0, f32::max).max(1.0);
    let light = if by_cpu { c.accent } else { c.chart_memory };
    let ghost = animate(id("ghosts"), f32::from(u8::from(usages.is_empty())), Transition::enter(cx), window, cx);
    // Fewer than fit stand centred.
    let count = animate(id("count"), usages.len().max(1) as f32, Transition::data(cx), window, cx);
    let start = if usages.is_empty() { 0.0 } else { (room as f32 - count) / 2.0 * CELL };

    let items = usages.iter().map(|u| (u.key.clone(), (*u).clone())).collect();
    let mut cells = Vec::new();
    for row in motion::rows(id("rows"), items, window, cx) {
        let usage = &row.item;
        let key = &usage.key;
        let share = if row.leaving { 0.0 } else { load(usage) / peak };
        let share = parts::eased(format!("{surface}:cell-share:{key}"), share, 0.04, window, cx).clamp(0.0, 1.0);
        let figure = if by_cpu {
            match snapshot.system.cpu {
                Some(_) => parts::whole_percent(parts::moving(format!("{surface}:cell:{key}"), usage.cpu, window, cx)),
                None => "—".into(),
            }
        } else {
            let bytes = parts::moving_bytes(format!("{surface}:cell:{key}"), usage.memory, window, cx);
            parts::memory_text(bytes, options, snapshot.system.memory_total)
        };
        let id: ElementId = SharedString::from(format!("{surface}:cell:{key}")).into();
        let (target, clicked) = (usage.window.filter(|_| !row.leaving), data.clicked.clone());
        let on = target.map(|hwnd| {
            handler(move |_, cx| {
                cx.stop_propagation();
                if clicked(cx) {
                    super::open(Some(hwnd));
                }
            })
        });
        let (el, i) = interactive(id.clone(), usage.name.clone(), on, window, cx);
        let name = usage.name.clone();
        let el = el
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .when(target.is_some(), |el| el.cursor_pointer().dimming())
            .map(|el| {
                zuno_shell::gpui::StatefulInteractiveElement::tooltip(el, zuno_ui::components::Tooltip::text(name))
            })
            .child(
                div()
                    .h(s(RING))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(s(5.0))
                    .child(parts::dock_icon(theme, usage, ICON))
                    .child(
                        div()
                            .w(s(ICON))
                            .h(s(3.0))
                            .rounded_full()
                            .bg(hsla(c.track))
                            .child(div().h_full().w(relative(share)).min_w(s(3.0)).rounded_full().bg(hsla(light))),
                    ),
            )
            .child(parts::text(theme, figure, CAPTION, c.text_secondary, FontWeight::SEMIBOLD).numeric().mt(s(4.0)))
            .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 0.0)));
        cells.push(
            div()
                .absolute()
                .top_0()
                .left(s(start + row.place * CELL))
                .w(s(CELL))
                .opacity(row.opacity)
                .child(ui::measure(&id, el, window, cx)),
        );
    }
    let outline = hsla(c.track);
    div()
        .flex_none()
        .relative()
        .w(s(room as f32 * CELL))
        .h(s(RING + 4.0 + 12.0))
        .when(ghost > 0.0, |el| {
            el.child(div().absolute().inset_0().flex().opacity(ghost).children((0..room).map(|_| {
                div()
                    .w(s(CELL))
                    .h(s(RING))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(s(5.0))
                    .child(div().size(s(ICON)).rounded(s(7.0)).bg(outline))
                    .child(div().w(s(ICON)).h(s(3.0)).rounded_full().bg(outline))
            })))
        })
        .children(cells)
        .into_any_element()
}

// ---- Medium and Large --------------------------------------------------------------------------

/// Heights of the medium and large cards inside their padding, and of the list's rows: together
/// they fill `WidgetSize::panel_height`.
const MEDIUM_ROWS: usize = 4;
const MEDIUM_ROW: f32 = 30.0;
const MEDIUM_HEAD: f32 = 26.0;
const LARGE_ROWS: usize = 6;
const LARGE_ROW: f32 = 28.0;
const LARGE_HEAD: f32 = 62.0;
/// How far the large card's content reaches into the card's wider padding, to keep the names whole.
const REACH: f32 = 6.0;

/// The list of `room` programs, and of as many more as fit where the totals are switched off.
fn list(data: &Data, room: usize, height: f32, head: f32, reach: f32, window: &mut Window, cx: &mut App) -> AnyElement {
    let Data { theme, options, snapshot, surface, .. } = data;
    let room = if options.cpu || options.memory { room } else { room + (head / height) as usize };
    let rows = parts::Rows {
        surface,
        height,
        icon: 20.0,
        font: 12.0,
        cpu: if options.cpu { 38.0 } else { 0.0 },
        memory: if options.memory { 46.0 } else { 0.0 },
        bar: true,
        detail: false,
    };
    let usages = Monitor::get(cx).read(cx).top_usage(snapshot, options, room);
    let list = data.list();
    let list = parts::list(&rows, &list, &usages, room, theme, window, cx, |usage, window, cx| {
        parts::figures(&rows, &list, usage, theme, window, cx)
    });
    // The rows' own padding lines their icons up with what is above them.
    div().flex_none().mx(theme.px(-4.0 - reach)).child(list).into_any_element()
}

fn medium(data: &Data, base: Div, window: &mut Window, cx: &mut App) -> Div {
    let Data { theme, options, .. } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let machine = Machine::of(data, window, cx);
    let meter = |label: &str, (share, value): (f32, SharedString), color: Rgba| {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(parts::text(theme, t(cx, label), 10.0, c.text_secondary, FontWeight::BOLD))
                    .child(parts::text(theme, value, 13.0, c.text_primary, FontWeight::BOLD).numeric()),
            )
            .child(
                div()
                    .w_full()
                    .h(s(5.0))
                    .rounded_full()
                    .overflow_hidden()
                    .bg(hsla(c.track))
                    .child(div().h_full().w(relative(share.clamp(0.0, 1.0))).rounded_full().bg(hsla(color))),
            )
    };
    let head = div()
        .flex_none()
        .h(s(MEDIUM_HEAD))
        .flex()
        .gap(s(14.0))
        .when(options.cpu, |el| el.child(meter("widgets.openApps.cpu", machine.cpu, c.accent)))
        .when(options.memory, |el| el.child(meter("widgets.openApps.ram", machine.memory, c.chart_memory)));
    base.when(options.cpu || options.memory, |el| el.child(head)).child(list(
        data,
        MEDIUM_ROWS,
        MEDIUM_ROW,
        MEDIUM_HEAD,
        0.0,
        window,
        cx,
    ))
}

fn large(data: &Data, base: Div, window: &mut Window, cx: &mut App) -> Div {
    let Data { theme, options, snapshot, surface, .. } = data;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let machine = Machine::of(data, window, cx);
    let tile = |label: SharedString, value: SharedString, chart: AnyElement| {
        div()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .justify_between()
            .p(s(8.0))
            .rounded(s(theme.corners(8.0)))
            .bg(hsla(c.subtle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(parts::text(theme, label, 9.0, c.text_secondary, FontWeight::BOLD))
                    .child(parts::text(theme, value, 13.0, c.text_primary, FontWeight::BOLD).numeric()),
            )
            .child(chart)
    };
    let mut tiles = Vec::new();
    if options.cpu {
        let look = parts::Spark { slots: SYSTEM_HISTORY, max: 100.0, height: 24.0, color: c.accent };
        let (id, values) = (format!("{surface}:system:spark"), &snapshot.system.cpu_history);
        let chart = parts::spark(&id, values, snapshot.reading, look, theme, window, cx);
        tiles.push(tile(t(cx, "widgets.openApps.cpu"), machine.cpu.1, chart).flex_grow(1.0).flex_basis(relative(0.56)));
    }
    if options.memory {
        let usages = Monitor::get(cx).read(cx).selection(snapshot, options).apps;
        let bar = memory_segments(data, &usages, 10.0, window, cx);
        let chart = div().h(s(24.0)).flex().items_center().child(bar).into_any_element();
        tiles.push(
            tile(t(cx, "widgets.openApps.ram"), machine.memory.1, chart).flex_grow(1.0).flex_basis(relative(0.44)),
        );
    }
    let head = div().flex_none().mx(s(-REACH)).h(s(LARGE_HEAD)).flex().gap(s(8.0)).children(tiles);
    base.when(options.cpu || options.memory, |el| el.child(head))
        .child(list(data, LARGE_ROWS, LARGE_ROW, LARGE_HEAD, REACH, window, cx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cards_fill_their_height() {
        // What `WidgetCard` pads each size with.
        let inside = |size: WidgetSize, pad: f32| size.panel_height() - 2.0 * pad;
        assert!(RING + 4.0 + 12.0 <= inside(WidgetSize::Small, 10.0));
        for (size, pad, used) in [
            (WidgetSize::Medium, 12.0, MEDIUM_HEAD + MEDIUM_ROWS as f32 * MEDIUM_ROW),
            (WidgetSize::Large, 16.0, LARGE_HEAD + LARGE_ROWS as f32 * LARGE_ROW),
        ] {
            let gap = inside(size, pad) - used;
            assert!((6.0..14.0).contains(&gap), "{size:?} leaves {gap}");
        }
    }
}

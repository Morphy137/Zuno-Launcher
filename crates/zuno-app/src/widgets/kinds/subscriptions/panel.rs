//! The panel card. Small is the next charge in its cycle ring over the month as a thin bar. Medium
//! adds the next 30 days as a line with each charge's logo on its day, and the month's cost. Large
//! draws those days as weeks. The small desktop card lives here too: the next charge and a list.

use zuno_core::widgets::{
    PANEL_WIDTH, WidgetSize,
    subs::{Data, Row, report::RUNWAY_DAYS},
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    actions::{CONTEXT, ShowContextMenu},
    components::{Badge, Glyph, ScrollArea, Tooltip},
    i18n::{plural, t, t_with},
    motion::{Transition, animate, rows, swap},
    style::{Feedback as _, Numeric as _, focus_handle, focus_ring, focus_visible, mix},
    theme::hsla,
};

use super::{
    super::gauge::{self, Run},
    amber, counting, date_text, logo, month_bar, month_short, open_editor, price, renewal, rising, short_days, total,
};
use crate::{
    hub::ui::{self, handler, interactive},
    widgets::MenuAction as OnMenu,
};

/// Height of a listed row with the gap under it.
const ROW: f32 = 26.0;

/// The card chrome every Subscriptions card shares: focus ring, right-click and menu key open the
/// widget menu.
#[allow(clippy::too_many_arguments)]
pub fn frame(
    id: &'static str,
    content: Div,
    radius: f32,
    pad: f32,
    scale: f32,
    on_menu: OnMenu,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let focus = focus_handle(&ElementId::from(id), window, cx);
    let ring = focus_visible(&focus, window);
    let theme = Theme::for_window(window, cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v * scale);
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    let key = on_menu.clone();
    content
        .id(id)
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .when(ring, |el| el.child(focus_ring(&theme, s(theme.corners(radius)), 1.0)))
        .w_full()
        .min_w_0()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .p(s(pad))
        .rounded(s(theme.corners(radius)))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .text_color(hsla(c.text_primary))
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            on_menu(e.position, window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| key(window.mouse_position(), window, cx))
        .into_any_element()
}

/// A card with nothing to show: a click starts the first subscription.
#[allow(clippy::too_many_arguments)]
pub fn empty(
    id: &'static str,
    radius: f32,
    pad: f32,
    scale: f32,
    on_menu: OnMenu,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = Theme::for_window(window, cx).clone();
    let c = &theme.tokens().colors;
    let element: ElementId = SharedString::from(format!("{id}:add")).into();
    let (el, _) = interactive(
        element.clone(),
        t(cx, "widgets.subscriptions.add"),
        Some(handler(|_, cx| open_editor(cx, None))),
        window,
        cx,
    );
    let el = el
        .rounded(theme.px(6.0 * scale))
        .pressable(&theme)
        .p(theme.px(4.0 * scale))
        .text_size(theme.px(11.0 * scale))
        .text_color(hsla(c.text_secondary))
        .child(t(cx, "widgets.subscriptions.empty"));
    let body = div().flex().flex_col().items_center().justify_center().child(ui::measure(&element, el, window, cx));
    frame(id, body, radius, pad, scale, on_menu, window, cx)
}

/// One line of a list: logo, name, due and price in two left-aligned columns.
fn line(theme: &Theme, row: &Row, data: &Data, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let id: ElementId = SharedString::from(format!("subs-row:{}", row.id)).into();
    let target = row.id.clone();
    let (el, _) = interactive(
        id.clone(),
        t_with(cx, "widgets.subscriptions.edit", &[("name", &row.name)]),
        Some(handler(move |_, cx| open_editor(cx, Some(target.clone())))),
        window,
        cx,
    );
    let soon = data.soon(row.days);
    let el = el
        .h(s(ROW - 2.0))
        .flex()
        .items_center()
        .gap(s(8.0))
        .px(s(4.0))
        .rounded(theme.radius_control())
        .pressable(theme)
        .text_size(s(11.0))
        .child(logo(theme, row, 18.0))
        .child(ui::ellipsis(row.name.clone()).font_weight(theme.semibold()))
        .child(
            div()
                .flex_none()
                .w(s(30.0))
                .truncate()
                .numeric()
                .text_color(if soon { amber(theme) } else { hsla(c.text_tertiary) })
                .when(soon, |el| el.font_weight(theme.semibold()))
                .child(short_days(row.days, cx)),
        )
        .child(
            div()
                .flex_none()
                .w(s(46.0))
                .flex()
                .justify_end()
                .font_weight(FontWeight::BOLD)
                .child(div().min_w_0().truncate().numeric().child(SharedString::from(price(row)))),
        );
    ui::measure(&id, el, window, cx).into_any_element()
}

/// The next charge: its `mark` (`ring` px with a cycle ring, a bare logo without one), when and how much.
fn head(theme: &Theme, row: &Row, data: &Data, ring: Option<f32>, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let id: ElementId = SharedString::from(format!("subs-next:{}", row.id)).into();
    let target = row.id.clone();
    let (el, _) = interactive(
        id.clone(),
        t_with(cx, "widgets.subscriptions.edit", &[("name", &row.name)]),
        Some(handler(move |_, cx| open_editor(cx, Some(target.clone())))),
        window,
        cx,
    );
    let color = if data.soon(row.days) { amber(theme) } else { hsla(c.text_primary) };
    let (big, unit): (SharedString, Option<SharedString>) = if row.days <= 0 {
        (t(cx, "widgets.subscriptions.today"), None)
    } else {
        (row.days.to_string().into(), Some(plural(cx, "subs.unit", row.days as u64, &[])))
    };
    let size = if unit.is_some() { 20.0 } else { 13.0 };
    let mark = match ring {
        Some(side) => cycle(theme, row, data, side, window, cx),
        None => logo(theme, row, 40.0),
    };
    let mut runs = vec![Run { text: big, size, weight: FontWeight::BOLD, color }];
    runs.extend(unit.map(|text| Run { text, size: 10.0, weight: theme.semibold(), color }));
    let el = el
        .flex_none()
        .flex()
        .items_center()
        .gap(s(10.0))
        .mx(s(-4.0))
        .px(s(4.0))
        .rounded(theme.radius_control())
        .pressable(theme)
        .child(mark)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(ui::ellipsis(row.name.clone()).flex_none().text_size(s(12.0)).font_weight(theme.semibold()))
                .child(
                    ui::ellipsis(date_text(cx, row.next))
                        .flex_none()
                        .text_size(s(10.0))
                        .text_color(hsla(c.text_tertiary)),
                ),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .child(gauge::on_baseline(theme, 3.0, runs, window).numeric())
                .child(
                    div()
                        .text_size(s(11.0))
                        .line_height(s(14.0))
                        .font_weight(theme.semibold())
                        .text_color(hsla(c.text_secondary))
                        .numeric()
                        .child(SharedString::from(price(row))),
                ),
        );
    ui::measure(&id, el, window, cx).into_any_element()
}

/// The month as a bar of its charges, over what is paid and what is left.
fn month(theme: &Theme, data: &Data, window: &mut Window, cx: &mut App) -> Div {
    let paid = counting("subs-panel-paid", data.paid, |v| total(data, v), window, cx);
    let left = counting("subs-panel-left", data.left, |v| total(data, v), window, cx);
    let bar = month_bar(theme, "panel", data, (216.0, 16.0), 12.0, window, cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let figure = |amount: SharedString, color| {
        div().font_weight(FontWeight::BOLD).text_color(hsla(color)).numeric().child(amount)
    };
    let paid = data.options.show_paid.then(|| {
        div()
            .flex()
            .items_center()
            .gap(s(4.0))
            .child(Glyph::new("checkCircleFilled").size(12.0).color(hsla(c.success)))
            .child(figure(paid, c.text_secondary))
    });
    div().flex_none().flex().flex_col().gap(s(6.0)).child(bar).child(
        div()
            .h(s(14.0))
            .line_height(s(14.0))
            .flex()
            .items_center()
            .text_size(s(11.0))
            .child(div().flex_1().children(paid))
            .child(
                div()
                    .flex()
                    .gap(s(4.0))
                    .child(div().text_color(hsla(c.text_tertiary)).child(t(cx, "subs.left")))
                    .child(figure(left, c.accent)),
            ),
    )
}

/// A logo in the ring of its billing cycle, amber while the charge is near.
fn cycle(theme: &Theme, row: &Row, data: &Data, side: f32, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &theme.tokens().colors;
    let color = if data.soon(row.days) { amber(theme) } else { hsla(c.accent) };
    let elapsed = animate("subs-panel-cycle", row.progress.clamp(0.0, 1.0), Transition::data(cx), window, cx);
    div()
        .relative()
        .flex_none()
        .size(theme.px(side))
        .flex()
        .items_center()
        .justify_center()
        .child(gauge::ring(theme, side, 3.2, elapsed, color, hsla(c.track)))
        .child(logo(theme, row, side - 14.0))
        .into_any_element()
}

/// Room inside the card, logical px.
fn inside(size: WidgetSize) -> (f32, f32, f32) {
    let pad = match size {
        WidgetSize::Small => 10.0,
        WidgetSize::Medium => 12.0,
        WidgetSize::Large => 14.0,
    };
    (pad, PANEL_WIDTH - 2.0 * pad, size.panel_height() - 2.0 * pad)
}

/// The panel card; `on_menu` opens the widget menu.
pub fn panel_card(data: &Data, size: WidgetSize, on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = Theme::for_window(window, cx).clone();
    let (pad, width, _) = inside(size);
    let shown = swap("subs-panel-any", data.next().is_none(), data.next().cloned(), window, cx);
    let content = match &shown.value {
        None => blank(&theme, size, window, cx),
        Some(first) => {
            let next = swap("subs-panel-next", first.id.clone(), first.clone(), window, cx);
            let ring = if size == WidgetSize::Large { 48.0 } else { 44.0 };
            let first = head(&theme, &next.value, data, Some(ring), window, cx);
            let content = div().size_full().flex().flex_col().justify_between().child(rising(&next, &theme, first));
            match size {
                WidgetSize::Small => content.child(month_bar(&theme, "panel", data, (width, 6.0), 0.0, window, cx)),
                WidgetSize::Medium => {
                    content.child(line_ahead(&theme, data, width, window, cx)).child(cost(&theme, data, window, cx))
                }
                WidgetSize::Large => {
                    content.child(weeks_ahead(&theme, data, width, window, cx)).child(cost(&theme, data, window, cx))
                }
            }
        }
    };
    let content = div().child(content.opacity(shown.opacity));
    frame("subs-panel-card", content, theme.card_radius(), pad, 1.0, on_menu, window, cx)
}

/// What the month costs and what is left of it, over the month as a bar.
fn cost(theme: &Theme, data: &Data, window: &mut Window, cx: &mut App) -> Div {
    let monthly = counting("subs-panel-monthly", data.monthly, |v| total(data, v), window, cx);
    let left = counting("subs-panel-left", data.left, |v| total(data, v), window, cx);
    let bar = month_bar(theme, "panel", data, (PANEL_WIDTH - 24.0, 8.0), 0.0, window, cx);
    let c = &theme.tokens().colors;
    let run = |text: SharedString, size: f32, weight, color| Run { text, size, weight, color: hsla(color) };
    let monthly = vec![
        run(monthly, 13.0, FontWeight::BOLD, c.text_primary),
        run(t(cx, "subs.perMonthShort"), 10.0, FontWeight::NORMAL, c.text_tertiary),
    ];
    let left = vec![
        run(t(cx, "subs.left"), 10.0, FontWeight::NORMAL, c.text_tertiary),
        run(left, 13.0, FontWeight::BOLD, c.accent),
    ];
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(theme.px(4.0))
        .child(
            div()
                .flex()
                .justify_between()
                .child(gauge::on_baseline(theme, 4.0, monthly, window).numeric())
                .child(gauge::on_baseline(theme, 4.0, left, window).numeric()),
        )
        .child(bar)
}

// ---- The days ahead ----------------------------------------------------------------------------

/// The days the card looks ahead, the first being today.
const LAST: i64 = RUNWAY_DAYS - 1;
/// A logo on the line and the step up of the ones that would touch it.
const MARK: f32 = 22.0;
const STEP: f32 = 21.0;

/// The charges that share a place on the line.
#[derive(Clone, Debug, PartialEq)]
struct Mark {
    days: i64,
    /// Rows charged there.
    rows: Vec<usize>,
    raised: bool,
}

/// Puts charges on a line `width` px long: one that would cover its neighbour stands above it, and
/// one with no room there either joins the last mark.
fn marks(charges: impl Iterator<Item = (i64, usize)>, width: f32) -> Vec<Mark> {
    let apart = |a: i64, b: i64| (b - a) as f32 * (width - MARK) / LAST as f32;
    let mut marks: Vec<Mark> = Vec::new();
    for (days, row) in charges {
        let free = |raised: bool| {
            marks.iter().rev().find(|m| m.raised == raised).is_none_or(|m| apart(m.days, days) >= MARK + 1.0)
        };
        let raised = match (free(false), free(true)) {
            (true, _) => Some(false),
            (false, true) => Some(true),
            _ => None,
        };
        match raised {
            Some(raised) if marks.last().is_none_or(|m| m.days != days) => {
                marks.push(Mark { days, rows: vec![row], raised });
            }
            _ => marks.last_mut().expect("something is in the way").rows.push(row),
        }
    }
    marks
}

/// The tooltip of a day: who charges, how much and when.
fn note(data: &Data, rows: &[usize], days: i64, cx: &App) -> SharedString {
    let mut lines: Vec<String> =
        rows.iter().map(|&i| format!("{} · {}", data.rows[i].name, price(&data.rows[i]))).collect();
    let when = if days < 0 { t(cx, "subs.paid") } else { renewal(days, cx) };
    lines.push(format!("{} · {when}", date_text(cx, data.today.add_days(days))));
    lines.join("\n").into()
}

/// A logo that opens its subscription, with how many charges it stands for.
#[allow(clippy::too_many_arguments)]
fn mark(
    theme: &Theme,
    data: &Data,
    rows: &[usize],
    days: i64,
    side: f32,
    place: &str,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let row = &data.rows[rows[0]];
    let note = note(data, rows, days, cx);
    let id: ElementId = SharedString::from(format!("subs-{place}:{}:{}", row.id, data.today.ordinal() + days)).into();
    let target = row.id.clone();
    let open = handler(move |_, cx| open_editor(cx, Some(target.clone())));
    let (el, i) = interactive(id.clone(), note.clone(), Some(open), window, cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    // A charge that is near has its amber ring, one gone by is calm.
    let ring = (days >= 0 && data.soon(days))
        .then(|| div().absolute().inset(s(-1.5)).rounded_full().border(s(1.5)).border_color(amber(theme)));
    let more = (rows.len() > 1).then(|| {
        div().absolute().right(s(-5.0)).top(s(-4.0)).child(
            Badge::new(SharedString::from(rows.len().to_string())).fill(hsla(c.accent)).scale(0.8).text_size(9.0),
        )
    });
    let el = el
        .size(s(side))
        .cursor_pointer()
        .tooltip(Tooltip::text(note))
        .when(days < 0, |el| el.opacity(0.4))
        .child(div().size_full().flex().items_center().justify_center().child(logo(
            theme,
            row,
            (side - 2.0) * (1.0 + 0.1 * i.hover),
        )))
        .children(ring)
        .children(more)
        .when(i.ring, |el| el.child(focus_ring(theme, s(side / 2.0), 1.0)));
    ui::measure(&id, el, window, cx).into_any_element()
}

/// The next 30 days as a line, each charge's logo standing on its day.
fn line_ahead(theme: &Theme, data: &Data, width: f32, window: &mut Window, cx: &mut App) -> Div {
    let charges = data.runway.iter().map(|ch| (ch.date.ordinal() - data.today.ordinal(), ch.row));
    let items = marks(charges, width)
        .into_iter()
        // A charge keeps its mark as the days go by.
        .map(|m| ((data.rows[m.rows[0]].id.clone(), data.today.ordinal() + m.days), m))
        .collect();
    let moves = Transition::data(cx);
    let axis = STEP + MARK + 8.0;
    let mut stems = Vec::new();
    let mut logos = Vec::new();
    for shown in rows("subs-line", items, window, cx) {
        let m = &shown.item;
        // The data may have moved on from under one that is leaving.
        if m.rows.iter().any(|&i| i >= data.rows.len()) {
            continue;
        }
        let key = |what: &str| {
            let day = data.today.ordinal() + m.days;
            SharedString::from(format!("subs-line:{what}:{}:{day}", data.rows[m.rows[0]].id))
        };
        let x = animate(key("x"), m.days.clamp(0, LAST) as f32 / LAST as f32, moves, window, cx) * (width - MARK);
        let raise = animate(key("raise"), if m.raised { STEP } else { 0.0 }, moves, window, cx);
        let top = STEP - raise;
        let c = &theme.tokens().colors;
        let color = if data.soon(m.days) { amber(theme) } else { hsla(c.stroke_strong) };
        let s = |v: f32| theme.px(v);
        stems.push(
            div()
                .absolute()
                .left(s(x + MARK / 2.0 - 0.75))
                .top(s(top + MARK))
                .w(s(1.5))
                .h(s(axis - top - MARK))
                .opacity(shown.opacity)
                .bg(color),
        );
        let logo = mark(theme, data, &m.rows, m.days, MARK, "line", window, cx);
        logos.push(div().absolute().left(s(x)).top(s(top)).opacity(shown.opacity).child(logo));
    }
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let at = |days: i64| days as f32 / LAST as f32 * (width - MARK) + MARK / 2.0;
    let label = |days: i64| {
        let date = data.today.add_days(days);
        let text: SharedString = format!("{} {}", month_short(cx, date.month), date.day).into();
        div()
            .absolute()
            .top(s(axis + 6.0))
            .text_size(s(9.0))
            .line_height(s(12.0))
            .text_color(hsla(c.text_tertiary))
            .child(text)
    };
    let ticks = [7, 14, 21, LAST].map(|days| {
        div().absolute().left(s(at(days))).top(s(axis - 1.0)).w(s(1.0)).h(s(4.0)).bg(hsla(c.stroke_strong))
    });
    div()
        .relative()
        .flex_none()
        .w_full()
        .h(s(axis + 18.0))
        .child(div().absolute().left_0().right_0().top(s(axis)).h(s(2.0)).rounded_full().bg(hsla(c.track)))
        .children(ticks)
        .children(stems)
        .child(div().absolute().left(s(at(0) - 3.0)).top(s(axis - 2.0)).size(s(6.0)).rounded_full().bg(hsla(c.accent)))
        .children(logos)
        .child(label(0).left_0().text_color(hsla(c.accent)).font_weight(theme.semibold()))
        .child(label(14).left(s(at(14) - 20.0)).w(s(40.0)).text_center())
        .child(label(LAST).right_0())
}

/// Weeks the large card shows, this one first.
const WEEKS: i64 = 5;

/// The weeks from this one on, with a logo on the days that charge.
fn weeks_ahead(theme: &Theme, data: &Data, width: f32, window: &mut Window, cx: &mut App) -> Div {
    let (row_h, cell) = (26.0, 24.0);
    let column = width / 7.0;
    // Monday of this week, counted from today.
    let monday = -i64::from(data.today.weekday());
    let place = |days: i64| {
        let index = days - monday;
        ((index % 7) as f32 * column + (column - cell) / 2.0, (index / 7) as f32 * row_h)
    };
    // This week's paid charges, then what comes.
    let paid = data.month.iter().filter(|ch| ch.date < data.today && data.options.show_paid);
    let mut days: Vec<(i64, Vec<usize>)> = Vec::new();
    for charge in paid.chain(&data.runway) {
        let day = charge.date.ordinal() - data.today.ordinal();
        if !(monday..monday + 7 * WEEKS).contains(&day) {
            continue;
        }
        match days.last_mut() {
            Some((last, rows)) if *last == day => rows.push(charge.row),
            _ => days.push((day, vec![charge.row])),
        }
    }
    let charged: Vec<i64> = days.iter().map(|d| d.0).collect();
    let items = days
        .into_iter()
        .map(|(day, rows)| ((data.rows[rows[0]].id.clone(), data.today.ordinal() + day), (day, rows)))
        .collect();
    let mut logos = Vec::new();
    for shown in rows("subs-weeks", items, window, cx) {
        let (day, at) = &shown.item;
        if shown.leaving || at.iter().any(|&i| i >= data.rows.len()) {
            continue;
        }
        let (x, y) = place(*day);
        let logo = mark(theme, data, at, *day, cell, "week", window, cx);
        let (x, y) = (theme.px(x), theme.px(y));
        logos.push(div().absolute().left(x).top(y).opacity(shown.opacity).child(logo));
    }
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let numbers = (monday..monday + 7 * WEEKS).filter(|day| !charged.contains(day)).map(|day| {
        let date = data.today.add_days(day);
        let (x, y) = place(day);
        // The first of a month says which.
        let text: SharedString = if date.day == 1 { month_short(cx, date.month) } else { date.day.to_string().into() };
        let ink = match day {
            0 => hsla(c.text_on_accent),
            _ if date.day == 1 => hsla(c.accent),
            _ if day < 0 => hsla(c.text_tertiary).opacity(0.6),
            _ => hsla(c.text_secondary),
        };
        div()
            .absolute()
            .left(s(x))
            .top(s(y))
            .size(s(cell))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_size(s(10.5))
            .text_color(ink)
            .when(day == 0, |el| el.bg(hsla(c.accent)))
            .when(day == 0 || date.day == 1, |el| el.font_weight(FontWeight::BOLD))
            .child(text)
    });
    // Today keeps its mark also under a logo.
    let today = charged.contains(&0).then(|| {
        let (x, y) = place(0);
        div().absolute().left(s(x - 2.0)).top(s(y - 2.0)).size(s(cell + 4.0)).rounded_full().bg(hsla(c.accent))
    });
    let letters = t(cx, "subs.weekdays");
    let letters = div().flex().children(letters.split(' ').map(|letter| {
        div()
            .w(s(column))
            .h(s(16.0))
            .text_center()
            .text_size(s(9.0))
            .line_height(s(12.0))
            .font_weight(theme.semibold())
            .text_color(hsla(c.text_tertiary))
            .child(SharedString::from(letter.to_string()))
    }));
    div()
        .flex_none()
        .child(letters)
        .child(div().relative().w_full().h(s(row_h * WEEKS as f32)).children(today).children(numbers).children(logos))
}

/// Nothing to renew yet: the places of the charges to come, the first one asking to be filled.
fn blank(theme: &Theme, size: WidgetSize, window: &mut Window, cx: &mut App) -> Div {
    let id: ElementId = "subs-panel-add".into();
    let open = handler(|_, cx| open_editor(cx, None));
    let (el, i) = interactive(id.clone(), t(cx, "widgets.subscriptions.add"), Some(open), window, cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let small = size == WidgetSize::Small;
    let side = if small { 44.0 } else { 56.0 };
    let ghost =
        |side: f32, opacity: f32| div().flex_none().size(s(side)).rounded_full().bg(hsla(c.track)).opacity(opacity);
    let first = div()
        .flex_none()
        .size(s(side))
        .rounded_full()
        .border(s(1.5))
        .border_dashed()
        .border_color(mix(hsla(c.stroke_strong), hsla(c.accent), i.hover))
        .bg(hsla(c.accent).opacity(0.08 + 0.1 * i.hover))
        .flex()
        .items_center()
        .justify_center()
        .child(Glyph::new("plus").size(side * 0.36 * (1.0 + 0.1 * i.hover)).color(hsla(c.accent_glyph)));
    let text = div()
        .text_size(s(11.0))
        .line_height(s(15.0))
        .text_color(mix(hsla(c.text_secondary), hsla(c.text_primary), i.hover))
        .child(t(cx, "widgets.subscriptions.empty"));
    let el = el.size_full().cursor_pointer().rounded(theme.radius_control()).flex().items_center();
    let el = if small {
        el.gap(s(12.0)).child(first).child(text.flex_1().min_w_0())
    } else {
        let row = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(s(10.0))
            .child(ghost(22.0, 0.5))
            .child(ghost(34.0, 0.8))
            .child(first)
            .child(ghost(34.0, 0.8))
            .child(ghost(22.0, 0.5));
        // The weeks waiting for their first logo.
        let weeks = (size == WidgetSize::Large).then(|| {
            div().flex().flex_col().gap(s(10.0)).children((0..3).map(|week| {
                div()
                    .flex()
                    .justify_center()
                    .gap(s(20.0))
                    .children((0..7).map(|_| ghost(8.0, 0.9 - 0.25 * week as f32)))
            }))
        });
        el.flex_col().justify_center().gap(s(16.0)).child(row).child(text.text_center()).children(weeks)
    };
    let el = el.when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 1.0)));
    ui::measure(&id, el, window, cx).size_full()
}

/// The Small desktop card: the next charge, the ones after it as a list and the month.
pub fn desktop_small_card(data: &Data, on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = Theme::for_window(window, cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let id = "subs-card";
    let Some(next) = data.next() else {
        return empty(id, 8.0, 12.0, 1.0, on_menu, window, cx);
    };
    let rule = || div().flex_none().h(s(1.0)).w_full().bg(hsla(c.stroke));
    let items: Vec<(String, Row)> = data.rows.iter().skip(1).map(|row| (row.id.clone(), row.clone())).collect();
    let height = items.len() as f32 * ROW;
    let listed: Vec<AnyElement> = rows("subs-listed", items, window, cx)
        .into_iter()
        .map(|r| {
            div()
                .absolute()
                .left_0()
                .w_full()
                .top(s(r.place * ROW))
                .h(s(ROW))
                .opacity(r.opacity)
                .child(line(&theme, &r.item, data, window, cx))
                .into_any_element()
        })
        .collect();
    let next = swap("subs-panel-next", next.id.clone(), next.clone(), window, cx);
    let first = head(&theme, &next.value, data, None, window, cx);
    let mut content = div().flex().flex_col().gap(s(10.0)).child(rising(&next, &theme, first));
    if listed.is_empty() {
        content = content.child(div().flex_1());
    } else {
        let list = div().relative().w_full().h(s(height)).children(listed);
        content = content.child(rule()).child(
            ScrollArea::new("subscriptions-desktop-scroll")
                .flex_1()
                .min_h_0()
                .ml(s(-4.0))
                .mr(s(-10.0))
                .child(div().w_full().min_w_0().pr(s(12.0)).child(list)),
        );
    }
    content = content.child(rule()).child(month(&theme, data, window, cx));
    frame(id, content, 8.0, 12.0, 1.0, on_menu, window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_charges_stand_above_each_other_and_never_touch() {
        let width = inside(WidgetSize::Medium).1;
        let marks = marks([(0, 0), (1, 1), (2, 2), (2, 3), (9, 4), (12, 5), (29, 6)].into_iter(), width);
        let seen: Vec<_> = marks.iter().map(|m| (m.days, m.rows.len(), m.raised)).collect();
        assert_eq!(seen, [(0, 1, false), (1, 3, true), (9, 1, false), (12, 1, true), (29, 1, false)]);
        assert_eq!(marks.iter().map(|m| m.rows.len()).sum::<usize>(), 7, "every charge is somewhere");
    }
}

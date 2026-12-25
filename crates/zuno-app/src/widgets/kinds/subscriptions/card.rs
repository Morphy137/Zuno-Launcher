//! The desktop card: the month's cost, the next charge, a 30 day runway and what comes after. Small
//! shows the panel card instead; Large draws the designed card 20 % bigger.

use zuno_core::widgets::{
    WidgetSize,
    subs::{Data, Row, report::RUNWAY_DAYS},
};
use zuno_shell::gpui::{
    AnyElement, App, BoxShadow, Div, ElementId, FontWeight, Hsla, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, point, prelude::FluentBuilder as _, px, relative,
};
use zuno_ui::{
    Theme,
    components::{Glyph, ScrollArea},
    i18n::{plural, t, t_with},
    motion::{Transition, animate, rows, swap},
    style::{Feedback as _, Numeric as _},
    theme::hsla,
};

use super::{
    super::gauge::{self, Run},
    amber, counting, date_text, has_long_amounts, logo, month_bar, month_long, month_short, open_editor, panel, price,
    renewal, rising, total,
};
use crate::{
    hub::ui::{self, handler, interactive},
    widgets::MenuAction as OnMenu,
};

/// Large draws the designed card this much bigger.
const LARGE: f32 = 1.2;
/// Left edge of the Due and Price columns inside the card's 420 px of content.
const DUE_X: f32 = 282.0;
const PRICE_X: f32 = 364.0;
/// How far left both move for amounts such as `CL$12,990`.
const LONG_AMOUNTS: f32 = 24.0;

struct Look<'a> {
    theme: &'a Theme,
    scale: f32,
    /// Width of the Price column.
    price: f32,
}

impl Look<'_> {
    fn price_width(data: &Data) -> f32 {
        420.0 - PRICE_X + if has_long_amounts(data) { LONG_AMOUNTS } else { 0.0 }
    }

    fn s(&self, v: f32) -> zuno_shell::gpui::Pixels {
        self.theme.px(v * self.scale)
    }

    fn text(&self, content: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        div().text_size(self.s(size)).text_color(color).child(content.into())
    }
}

/// A row of three columns: a flexible one, then Due and Price left-aligned at the designed x.
fn columns(look: &Look, first: AnyElement, due: AnyElement, price: AnyElement) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .child(div().flex_1().min_w_0().child(first))
        .child(div().flex_none().w(look.s(PRICE_X - DUE_X)).child(due))
        .child(div().flex_none().w(look.s(look.price)).child(price))
}

const BOLD: FontWeight = FontWeight::BOLD;

fn header(look: &Look, data: &Data, window: &mut Window, cx: &mut App) -> Div {
    let monthly = counting("subs-monthly", data.monthly, |v| super::monthly(data, v), window, cx);
    let theme = look.theme;
    let c = &theme.tokens().colors;
    let month = month_long(cx, data.today.month);
    let sub =
        t_with(cx, "subs.activeIn", &[("count", &data.rows.len()), ("month", &month), ("year", &data.today.year)]);
    let per_month = if data.options.yearly_as_monthly { "subs.perMonth" } else { "subs.thisMonth" };
    let year = t_with(
        cx,
        "subs.aYear",
        &[("amount", &zuno_core::widgets::subs::money::format_whole(data.yearly, &data.options.currency))],
    );
    let left = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(look.text(t(cx, "widgets.subscriptions"), 14.0, hsla(c.text_primary)).font_weight(BOLD))
        .child(look.text(sub, 10.0, hsla(c.text_tertiary)));
    let right = div()
        .flex_none()
        .w(look.s(PRICE_X - DUE_X + look.price))
        .flex()
        .flex_col()
        .child(
            gauge::on_baseline(
                theme,
                4.0 * look.scale,
                vec![
                    Run { text: monthly, size: 20.0 * look.scale, weight: BOLD, color: hsla(c.text_primary) },
                    Run {
                        text: t(cx, per_month),
                        size: 10.0 * look.scale,
                        weight: FontWeight::NORMAL,
                        color: hsla(c.text_tertiary),
                    },
                ],
                window,
            )
            .numeric(),
        )
        .child(look.text(year, 10.0, hsla(c.text_tertiary)));
    div().flex_none().flex().items_start().child(left).child(right)
}

fn next_block(look: &Look, data: &Data, row: &Row, window: &mut Window, cx: &mut App) -> AnyElement {
    let next = swap("subs-next", row.id.clone(), row.clone(), window, cx);
    let content = next_charge(look, data, &next.value, window, cx);
    div().flex_none().child(rising(&next, look.theme, content)).into_any_element()
}

fn next_charge(look: &Look, data: &Data, row: &Row, window: &mut Window, cx: &mut App) -> AnyElement {
    let elapsed = SharedString::from(format!("subs-cycle:{}", row.id));
    let elapsed = animate(elapsed, row.progress.clamp(0.0, 1.0), Transition::data(cx), window, cx);
    let theme = look.theme;
    let c = &theme.tokens().colors;
    let soon = data.soon(row.days);
    let accent = if soon { amber(theme) } else { hsla(c.accent) };
    let id: ElementId = SharedString::from(format!("subs-next:{}", row.id)).into();
    let target = row.id.clone();
    let (el, _) = interactive(
        id.clone(),
        t_with(cx, "widgets.subscriptions.edit", &[("name", &row.name)]),
        Some(handler(move |_, cx| open_editor(cx, Some(target.clone())))),
        window,
        cx,
    );
    let (big, unit): (SharedString, Option<SharedString>) = if row.days <= 0 {
        (t(cx, "widgets.subscriptions.today"), None)
    } else {
        (row.days.to_string().into(), Some(plural(cx, "subs.unit", row.days as u64, &[])))
    };
    let plan = if row.plan.is_empty() { String::new() } else { format!("{} · ", row.plan) };
    let sub = format!("{plan}{}", date_text(cx, row.next));
    let eyebrow = t(cx, "subs.nextChargeCaps").to_uppercase();
    let text = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(look.text(eyebrow, 9.5, accent).font_weight(BOLD))
        .child(ui::ellipsis(row.name.clone()).flex_none().text_size(look.s(18.0)).font_weight(BOLD))
        .child(look.text(sub, 10.0, hsla(c.text_tertiary)));
    let size = if unit.is_some() { 26.0 } else { 16.0 };
    let mut runs = vec![Run { text: big, size: size * look.scale, weight: BOLD, color: accent }];
    runs.extend(unit.map(|text| Run { text, size: 11.0 * look.scale, weight: theme.semibold(), color: accent }));
    let when = div()
        .flex_none()
        .w(look.s(PRICE_X - DUE_X))
        .child(gauge::on_baseline(theme, 4.0 * look.scale, runs, window).numeric());
    let amount = div()
        .flex_none()
        .w(look.s(look.price))
        .text_size(look.s(14.0))
        .font_weight(BOLD)
        .child(SharedString::from(price(row)));
    let row_el = el
        .flex()
        .items_center()
        .gap(look.s(12.0))
        .py(look.s(4.0))
        .rounded(theme.radius_control())
        .pressable(theme)
        .child(logo(theme, row, 44.0 * look.scale))
        .child(text)
        .child(when)
        .child(amount);
    // Elapsed part of the cycle faded, what is left solid.
    let bar = div()
        .w_full()
        .h(look.s(2.0))
        .rounded_full()
        .overflow_hidden()
        .flex()
        .child(div().h_full().w(relative(elapsed)).bg(Hsla { a: 0.3, ..accent }))
        .child(div().h_full().flex_1().bg(accent));
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(look.s(8.0))
        .child(ui::measure(&id, row_el, window, cx))
        .child(bar)
        .into_any_element()
}

/// The charges of one day on the runway.
#[derive(Clone, Debug, PartialEq)]
struct Mark {
    days: i64,
    /// Rows charged that day.
    rows: Vec<usize>,
    /// Stands above its neighbour of the day before.
    raised: bool,
}

/// Days closer than a logo's width take turns between two heights, so each stands over its own day.
fn runway_marks(days: impl Iterator<Item = (i64, usize)>) -> Vec<Mark> {
    let mut marks: Vec<Mark> = Vec::new();
    for (days, row) in days {
        match marks.last_mut() {
            Some(last) if last.days == days => last.rows.push(row),
            last => {
                let raised = last.is_some_and(|last| !last.raised && days - last.days == 1);
                marks.push(Mark { days, rows: vec![row], raised });
            }
        }
    }
    marks
}

/// A logo on the runway, and how far a raised one stands above the rest.
const LOGO: f32 = 20.0;
const RAISE: f32 = 16.0;
/// Room over the raised logos.
const ABOVE: f32 = 6.0;

/// The next 30 days: each charge's logo above its day on a line.
fn runway(look: &Look, data: &Data, window: &mut Window, cx: &mut App) -> Div {
    let last = (RUNWAY_DAYS - 1) as f32;
    let frac = |days: i64| (days as f32 / last).clamp(0.0, 1.0);
    let line_y = ABOVE + RAISE + LOGO + 11.0;
    let marks = runway_marks(data.runway.iter().map(|ch| (ch.date.ordinal() - data.today.ordinal(), ch.row)));
    let marks = marks
        .into_iter()
        .map(|mark| {
            let rows: Vec<Row> = mark.rows.iter().map(|&row| data.rows[row].clone()).collect();
            // A charge keeps its mark as the days go by.
            let key = (rows[0].id.clone(), data.today.ordinal() + mark.days);
            (key.clone(), (mark, rows, key.1))
        })
        .collect();
    let moves = Transition::data(cx);
    let mut marks: Vec<_> = rows("subs-runway", marks, window, cx)
        .into_iter()
        .map(|r| {
            let (mark, rows, day) = r.item;
            let id = |what: &str| SharedString::from(format!("subs-runway:{what}:{}:{day}", rows[0].id));
            let x = animate(id("x"), frac(mark.days), moves, window, cx);
            let raise = animate(id("raise"), if mark.raised { RAISE } else { 0.0 }, moves, window, cx);
            (mark, rows, x, raise, r.opacity)
        })
        .collect();
    // The raised ones first: their stems pass behind the logos beside them.
    marks.sort_by(|a, b| b.3.total_cmp(&a.3));
    let theme = look.theme;
    let c = &theme.tokens().colors;
    let marks: Vec<Div> = marks
        .into_iter()
        .map(|(mark, rows, x, raise, opacity)| {
            let stem = if data.soon(mark.days) { amber(theme) } else { hsla(c.stroke_strong) };
            let top = ABOVE + RAISE - raise;
            let more = (rows.len() > 1).then(|| {
                div()
                    .absolute()
                    .right(look.s(-4.0))
                    // On the side away from its neighbours, which stand at the other height.
                    .map(|el| if mark.raised { el.top(look.s(-3.0)) } else { el.bottom(look.s(-3.0)) })
                    .h(look.s(11.0))
                    .min_w(look.s(11.0))
                    .px(look.s(2.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(hsla(c.accent))
                    .text_color(hsla(c.text_on_accent))
                    .text_size(look.s(8.0))
                    .line_height(look.s(11.0))
                    .font_weight(BOLD)
                    .child(rows.len().to_string())
            });
            div()
                .absolute()
                .left(relative(x))
                .top(look.s(top))
                .ml(look.s(-LOGO / 2.0))
                .w(look.s(LOGO))
                .opacity(opacity)
                .flex()
                .flex_col()
                .items_center()
                .child(div().relative().child(logo(theme, &rows[0], LOGO * look.scale)).children(more))
                .child(div().w(look.s(1.0)).h(look.s(line_y - top - LOGO)).bg(stem))
        })
        .collect();
    let axis = div().absolute().left_0().right_0().top(look.s(line_y)).h(look.s(2.0)).rounded_full().bg(hsla(c.track));
    let tick_days = [7i64, 14, 21, RUNWAY_DAYS - 1];
    let ticks = tick_days.iter().map(|&d| {
        div()
            .absolute()
            .left(relative(frac(d)))
            .top(look.s(line_y - 2.0))
            .w(look.s(1.0))
            .h(look.s(6.0))
            .bg(hsla(c.stroke_strong))
    });
    let dot = div().absolute().left_0().top(look.s(line_y - 2.0)).size(look.s(6.0)).rounded_full().bg(hsla(c.accent));
    let label_at = |days: i64, align: u8| {
        let date = data.today.add_days(days);
        let text: SharedString = format!("{} {}", month_short(cx, date.month), date.day).into();
        let base =
            div().absolute().top(look.s(line_y + 10.0)).text_size(look.s(10.0)).text_color(hsla(c.text_tertiary));
        match align {
            0 => base.left_0().text_color(hsla(c.accent)).child(t(cx, "subs.today")),
            2 => base.right_0().child(text),
            _ => base.left(relative(frac(days))).ml(look.s(-20.0)).w(look.s(40.0)).flex().justify_center().child(text),
        }
    };
    div()
        .relative()
        .w_full()
        .h(look.s(line_y + 26.0))
        .child(axis)
        .children(ticks)
        .child(dot)
        .children(marks)
        .child(label_at(0, 0))
        .child(label_at(7, 1))
        .child(label_at(14, 1))
        .child(label_at(21, 1))
        .child(label_at(RUNWAY_DAYS - 1, 2))
}

/// Height of a row of the list.
const ROW: f32 = 40.0;

fn upcoming(look: &Look, data: &Data, window: &mut Window, cx: &mut App) -> Div {
    let items: Vec<(String, Row)> = data.rows.iter().skip(1).map(|row| (row.id.clone(), row.clone())).collect();
    let height = items.len() as f32 * ROW;
    let rows: Vec<AnyElement> = rows("subs-upcoming", items, window, cx)
        .into_iter()
        .map(|r| {
            div()
                .absolute()
                .left_0()
                .w_full()
                .top(look.s(r.place * ROW))
                .h(look.s(ROW))
                .opacity(r.opacity)
                .child(upcoming_row(look, data, &r.item, window, cx))
                .into_any_element()
        })
        .collect();
    let list = div().relative().w_full().h(look.s(height)).children(rows);
    div().w_full().flex_1().min_h_0().flex().flex_col().child(
        ScrollArea::new("subscriptions-desktop-scroll")
            .flex_1()
            .min_h_0()
            .mr(look.s(-14.0))
            .child(div().w_full().min_w_0().pr(look.s(14.0)).child(list)),
    )
}

fn upcoming_row(look: &Look, data: &Data, row: &Row, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = look.theme;
    let c = &theme.tokens().colors;
    let id: ElementId = SharedString::from(format!("subs-up:{}", row.id)).into();
    let target = row.id.clone();
    let (el, _) = interactive(
        id.clone(),
        t_with(cx, "widgets.subscriptions.edit", &[("name", &row.name)]),
        Some(handler(move |_, cx| open_editor(cx, Some(target.clone())))),
        window,
        cx,
    );
    let soon = data.soon(row.days);
    let name = div()
        .flex()
        .items_center()
        .gap(look.s(10.0))
        .child(logo(theme, row, 30.0 * look.scale))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(ui::ellipsis(row.name.clone()).flex_none().text_size(look.s(13.0)).font_weight(theme.semibold()))
                .child(
                    ui::ellipsis(super::detail(cx, row))
                        .flex_none()
                        .text_size(look.s(10.0))
                        .text_color(hsla(c.text_tertiary)),
                ),
        )
        .into_any_element();
    let due = look
        .text(renewal(row.days, cx), 11.0, if soon { amber(theme) } else { hsla(c.text_secondary) })
        .when(soon, |el| el.font_weight(theme.semibold()))
        .into_any_element();
    let amount = look.text(price(row), 12.0, hsla(c.text_primary)).font_weight(BOLD).into_any_element();
    let line = el
        .h(look.s(ROW))
        .flex()
        .items_center()
        .rounded(theme.radius_control())
        .pressable(theme)
        .child(columns(look, name, due, amount));
    ui::measure(&id, line, window, cx).into_any_element()
}

/// The month as a bar of its charges, what is paid at its start and what is left at its end.
fn footer(look: &Look, data: &Data, window: &mut Window, cx: &mut App) -> Div {
    let paid = counting("subs-paid", data.paid, |v| total(data, v), window, cx);
    let left = counting("subs-left", data.left, |v| total(data, v), window, cx);
    let bar = (420.0 * look.scale, 22.0 * look.scale);
    let bar = month_bar(look.theme, "card", data, bar, 16.0 * look.scale, window, cx);
    let c = &look.theme.tokens().colors;
    let figure = |label: SharedString, amount: SharedString, size: f32, color: Hsla| {
        div()
            .flex()
            .items_center()
            .gap(look.s(5.0))
            .child(look.text(label, 11.0, hsla(c.text_tertiary)))
            .child(look.text(amount, size, color).font_weight(BOLD).numeric())
    };
    let paid = data.options.show_paid.then(|| {
        div()
            .flex()
            .items_center()
            .gap(look.s(5.0))
            .child(Glyph::new("checkCircleFilled").size(14.0 * look.scale).color(hsla(c.success)))
            .child(figure(t(cx, "subs.paid"), paid, 12.0, hsla(c.text_primary)))
    });
    let line = div().h(look.s(16.0)).flex().items_center().child(div().flex_1().children(paid)).child(figure(
        t(cx, "subs.left"),
        left,
        13.0,
        hsla(c.accent),
    ));
    div().flex_none().flex().flex_col().gap(look.s(6.0)).child(line).child(bar)
}

fn glow(theme: &Theme, look: &Look) -> Div {
    let warm = Hsla { a: 0.16, ..amber(theme) };
    div().absolute().top(look.s(-20.0)).right(look.s(-20.0)).size(look.s(40.0)).rounded_full().shadow(vec![BoxShadow {
        color: warm,
        offset: point(px(0.0), px(0.0)),
        blur_radius: look.s(70.0),
        spread_radius: look.s(30.0),
        inset: false,
    }])
}

pub fn desktop_card(data: &Data, size: WidgetSize, on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    if size == WidgetSize::Small {
        return panel::desktop_small_card(data, on_menu, window, cx);
    }
    let scale = if size == WidgetSize::Large { LARGE } else { 1.0 };
    let theme = Theme::for_window(window, cx).clone();
    let look = Look { theme: &theme, scale, price: Look::price_width(data) };
    let c = &theme.tokens().colors;
    let Some(next) = data.next() else {
        return panel::empty("subs-card", 14.0, 20.0, scale, on_menu, window, cx);
    };
    let upcoming_total = counting("subs-upcoming-total", data.upcoming, |v| total(data, v), window, cx);
    let content = div()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(look.s(14.0))
        .child(glow(&theme, &look))
        .child(header(&look, data, window, cx))
        .child(next_block(&look, data, next, window, cx))
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            look.text(t(cx, "subs.next30"), 10.5, hsla(c.text_tertiary)).font_weight(theme.semibold()),
                        )
                        .child(look.text(upcoming_total, 12.0, hsla(c.text_primary)).font_weight(BOLD).numeric()),
                )
                .child(runway(&look, data, window, cx)),
        )
        .child(upcoming(&look, data, window, cx))
        .child(footer(&look, data, window, cx));
    panel::frame("subs-card", content, 14.0, 20.0, scale, on_menu, window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charges_on_close_days_stand_at_two_heights() {
        let marks = runway_marks([(0, 0), (3, 1), (4, 2), (5, 3), (5, 4), (6, 5), (9, 6)].into_iter());
        let seen: Vec<_> = marks.iter().map(|m| (m.days, m.rows.len(), m.raised)).collect();
        assert_eq!(seen, [(0, 1, false), (3, 1, false), (4, 1, true), (5, 2, false), (6, 1, true), (9, 1, false)]);
        // Neither two of the same height nor two neighbours touch, at 420 px for 29 days.
        let at = |m: &Mark| (m.days as f32 * 420.0 / 29.0, if m.raised { RAISE } else { 0.0 });
        for (i, a) in marks.iter().enumerate() {
            for b in &marks[i + 1..] {
                let ((ax, ay), (bx, by)) = (at(a), at(b));
                assert!((ax - bx).hypot(ay - by) >= LOGO, "{a:?} {b:?}");
            }
        }
    }
}

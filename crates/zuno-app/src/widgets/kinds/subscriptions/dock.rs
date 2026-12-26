//! The dock well (the next charge in its ring and what is left this month) and the calendar that
//! opens under it. Every day answers the pointer; a charge day also shows its subscriptions.

use std::rc::Rc;

use zuno_core::tokens::sizes;
use zuno_core::widgets::{
    Date,
    subs::{Charge, Data, Row},
};
use zuno_shell::gpui::{
    AnyElement, App, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, deferred, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::{t, t_with},
    motion::swap,
    style::{Feedback as _, Numeric as _},
    theme::hsla,
};

use super::{
    super::gauge::{self, Run},
    amber, counting, date_text, has_long_amounts, logo, month_bar, month_long, month_short, price, renewal, rising,
    total,
};

const PAD_LEFT: f32 = sizes::WELL_PAD_COMPACT;
const PAD_RIGHT: f32 = sizes::WELL_PAD_X;
const LOGO: f32 = 24.0;
/// Left padding, logo and gap before the text.
const TEXT_X: f32 = PAD_LEFT + LOGO + sizes::WELL_GAP;
const RIGHT_GAP: f32 = sizes::WELL_GAP_TIGHT;
/// The name and "in 3 days · $15.49" column, and the month total column.
const TEXT: f32 = 88.0;
const TOTALS: f32 = 48.0;
/// The same two for amounts such as `CL$12,990`.
const LONG: (f32, f32) = (112.0, 72.0);

fn text_columns(data: &Data) -> (f32, f32) {
    if has_long_amounts(data) { LONG } else { (TEXT, TOTALS) }
}

/// The well's width: both columns, whatever the days say (they truncate).
pub fn width(data: &Data) -> f32 {
    let (text, totals) = text_columns(data);
    TEXT_X + text + RIGHT_GAP + 1.0 + RIGHT_GAP + totals + PAD_RIGHT
}
/// Preview width and inside padding of the preview card (set by the dock).
pub const PREVIEW_W: f32 = sizes::preview::REGULAR;
pub const PREVIEW_PAD: f32 = sizes::preview::PAD;
const CELL: f32 = 34.0;
const ROW: f32 = 40.0;
/// Height of the month bar under the calendar.
const BAR: f32 = 16.0;

/// What the well says on its second line: "in 3 days · $15.49", split to colour the first part.
fn when(row: &Row, cx: &App) -> (SharedString, String) {
    (renewal(row.days, cx), format!(" · {}", price(row)))
}

fn left_text(data: &Data, cx: &App) -> SharedString {
    t_with(cx, "subs.leftShort", &[("month", &month_short(cx, data.today.month))])
}

pub struct Well {
    pub content: AnyElement,
    pub label: SharedString,
}

/// What the well holds.
pub fn well(theme: &Theme, data: &Data, window: &mut Window, cx: &mut App) -> Well {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let (text, right) = text_columns(data);
    let Some(next) = data.next() else {
        let name = t(cx, "widgets.subscriptions.none");
        let content = div()
            .absolute()
            .left(s(PAD_LEFT))
            .top(s(3.0))
            .h(s(28.0))
            .flex()
            .items_center()
            .gap(s(sizes::WELL_GAP))
            .child(Glyph::new("calendar").size(18.0).color(hsla(c.glyph)))
            .child(
                div()
                    .w(s(width(data) - PAD_LEFT - 18.0 - sizes::WELL_GAP - PAD_RIGHT))
                    .text_size(s(11.0))
                    .font_weight(theme.semibold())
                    .truncate()
                    .child(name.clone()),
            )
            .into_any_element();
        return Well { content, label: name };
    };
    let left = counting("subs-well-left", data.left, |v| total(data, v), window, cx);
    let label = format!("{} · {}", next.name, renewal(next.days, cx)).into();
    let next = swap("subs-well-next", next.id.clone(), next.clone(), window, cx);
    let shown = &next.value;
    let (soon_text, rest) = when(shown, cx);
    let soon = data.soon(shown.days);
    let line = |size: f32, height: f32| div().h(s(height)).line_height(s(height)).text_size(s(size));
    let charge = div().child(div().absolute().left(s(PAD_LEFT)).top(s(5.0)).child(logo(theme, shown, LOGO))).child(
        div()
            .absolute()
            .left(s(TEXT_X))
            .top(s(4.0))
            .w(s(text))
            .flex()
            .flex_col()
            .child(
                line(11.0, 13.0).truncate().font_weight(theme.semibold()).child(SharedString::from(shown.name.clone())),
            )
            .child(
                line(10.0, 13.0)
                    .flex()
                    .overflow_hidden()
                    .text_color(hsla(c.text_secondary))
                    .child(
                        div()
                            .flex_none()
                            .numeric()
                            .when(soon, |el| el.text_color(amber(theme)).font_weight(FontWeight::BOLD))
                            .child(soon_text),
                    )
                    .child(div().min_w_0().truncate().numeric().child(rest)),
            ),
    );
    let content = div()
        .absolute()
        .left_0()
        .top_0()
        .size_full()
        .child(rising(&next, theme, charge.into_any_element()))
        .child(div().absolute().left(s(TEXT_X + text + RIGHT_GAP)).top(s(8.0)).w(s(1.0)).h(s(18.0)).bg(hsla(c.stroke)))
        .child(
            div()
                .absolute()
                .left(s(TEXT_X + text + RIGHT_GAP + 1.0 + RIGHT_GAP))
                .top(s(4.0))
                .w(s(right))
                .flex()
                .flex_col()
                .child(line(12.0, 13.0).truncate().numeric().font_weight(FontWeight::BOLD).child(left))
                .child(line(9.0, 13.0).truncate().text_color(hsla(c.text_tertiary)).child(left_text(data, cx))),
        )
        .into_any_element();
    Well { content, label }
}

/// The hover card of a charge day: every subscription charged on it.
fn details(theme: &Theme, data: &Data, date: Date, cx: &App, at: (bool, bool)) -> AnyElement {
    let (below, from_right) = at;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.popup_shadows(6.0, 16.0, c.shadow_popup));
    let days = date.ordinal() - data.today.ordinal();
    let lines = data.on(date).map(|charge| {
        let row = &data.rows[charge.row];
        let plan = if row.plan.is_empty() { String::new() } else { format!("{} · ", row.plan) };
        let when = if days < 0 { t(cx, "subs.paid") } else { renewal(days, cx) };
        div().flex().items_center().gap(s(8.0)).child(logo(theme, row, 28.0)).child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(s(11.0))
                        .font_weight(theme.semibold())
                        .child(SharedString::from(row.name.clone())),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(s(10.0))
                        .text_color(hsla(c.text_tertiary))
                        .child(SharedString::from(format!("{plan}{}", date_text(cx, date)))),
                )
                .child(
                    div()
                        .text_size(s(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if days >= 0 && data.soon(days) { amber(theme) } else { hsla(c.text_primary) })
                        .child(SharedString::from(format!("{} · {when}", price(row)))),
                ),
        )
    });
    let card = div()
        .absolute()
        .w(s(168.0))
        .when(below, |el| el.top(s(CELL + 6.0)))
        .when(!below, |el| el.bottom(s(CELL + 6.0)))
        .when(from_right, |el| el.right_0())
        .when(!from_right, |el| el.left_0())
        .flex()
        .flex_col()
        .gap(s(6.0))
        .p(s(8.0))
        .rounded(s(8.0))
        .bg(hsla(c.card_solid))
        .shadow(shadows)
        .text_color(hsla(c.text_primary))
        .children(lines);
    deferred(card).with_priority(1).into_any_element()
}

/// Told the day of month and whether the pointer is on it.
pub type DayHover = Rc<dyn Fn(u32, bool, &mut Window, &mut App)>;

fn day_cell(
    theme: &Theme,
    data: &Data,
    day: u32,
    at: (usize, usize),
    hover: (Option<u32>, &DayHover),
    cx: &App,
) -> AnyElement {
    let (column, row_index) = at;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let date = Date { day, ..data.today };
    let charge: Option<&Charge> = data.on(date).next();
    let today = date == data.today;
    let past = date < data.today;
    let slot = div().relative().flex_none().w(relative_cell()).h(s(ROW)).flex().items_center().justify_center();
    // The veil over each day; it is a wrapper so a faded past day does not brighten when pressed.
    let answers = |content: zuno_shell::gpui::Div, radius: f32| {
        div().id(("subs-cell", day as usize)).size(s(CELL)).child(content).veiled(
            format!("subs-cell:{day}"),
            s(radius),
            theme,
        )
    };
    let Some(charge) = charge else {
        let cell = div().size(s(CELL)).flex().items_center().justify_center().rounded(s(8.0)).text_size(s(12.0));
        return slot
            .child(answers(
                if today {
                    cell.bg(hsla(c.accent)).text_color(hsla(c.text_on_accent)).font_weight(FontWeight::BOLD)
                } else if past {
                    cell.text_color(hsla(c.text_tertiary).opacity(0.7))
                } else {
                    cell.text_color(hsla(c.text_secondary))
                }
                .child(SharedString::from(day.to_string())),
                8.0,
            ))
            .into_any_element();
    };
    let row = &data.rows[charge.row];
    let days = date.ordinal() - data.today.ordinal();
    let stroke = if today {
        Some(c.accent)
    } else if days >= 0 && data.soon(days) {
        Some(c.warning)
    } else {
        None
    };
    let (hovered, on_hover) = hover;
    let report = on_hover.clone();
    let tile = div()
        .size(s(CELL))
        .rounded_full()
        .when(past, |el| el.opacity(0.4))
        .when_some(stroke, |el, color| {
            el.shadow(vec![theme.shadow(&zuno_core::tokens::Shadow {
                spread: 2.0,
                ..zuno_core::tokens::Shadow::new(0.0, 0.0, 0.0, color)
            })])
        })
        .child(logo(theme, row, CELL));
    slot.id(("subs-day", day as usize))
        .on_hover(move |inside, window, cx| report(day, *inside, window, cx))
        .child(answers(tile, CELL / 2.0))
        .when(hovered == Some(day), |el| el.child(details(theme, data, date, cx, (row_index < 3, column >= 4))))
        .into_any_element()
}

fn relative_cell() -> zuno_shell::gpui::DefiniteLength {
    zuno_shell::gpui::relative(1.0 / 7.0)
}

/// The card under the well: the month as a calendar, then paid and left.
pub fn preview(
    theme: &Theme,
    data: &Data,
    hovered: Option<u32>,
    on_hover: &DayHover,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let bar = month_bar(theme, "dock", data, (PREVIEW_W - 2.0 * PREVIEW_PAD, BAR), 12.0, window, cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let month = month_long(cx, data.today.month);
    let pair = |big: SharedString, small: SharedString| {
        let runs = vec![
            Run { text: big, size: 15.0, weight: FontWeight::BOLD, color: hsla(c.text_primary) },
            Run { text: small, size: 11.0, weight: FontWeight::NORMAL, color: hsla(c.text_tertiary) },
        ];
        gauge::on_baseline(theme, 5.0, runs, window).numeric()
    };
    let head = div()
        .flex()
        .justify_between()
        .child(pair(month, data.today.year.to_string().into()))
        .child(pair(super::monthly(data, data.monthly).into(), t(cx, "subs.perMonthShort")));
    let letters = t(cx, "subs.weekdays");
    let weekdays = div().flex().children(letters.split(' ').map(|l| {
        div()
            .w(relative_cell())
            .flex()
            .justify_center()
            .h(s(20.0))
            .items_center()
            .text_size(s(10.0))
            .font_weight(theme.semibold())
            .text_color(hsla(c.text_tertiary))
            .child(SharedString::from(l.to_string()))
    }));
    let offset = data.month_offset();
    let rows = (offset + data.month_days() as usize).div_ceil(7);
    let grid = div().flex().flex_col().children((0..rows).map(|r| {
        div().flex().children((0..7).map(|col| {
            let index = r * 7 + col;
            match index.checked_sub(offset).map(|d| d as u32 + 1).filter(|d| *d <= data.month_days()) {
                Some(day) => day_cell(theme, data, day, (col, r), (hovered, on_hover), cx),
                None => div().w(relative_cell()).h(s(ROW)).into_any_element(),
            }
        }))
    }));
    let footer = div()
        .flex()
        .flex_col()
        .gap(s(6.0))
        .pt(s(8.0))
        .border_t_1()
        .border_color(hsla(c.stroke))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_size(s(11.0))
                .child(div().flex().items_center().gap(s(5.0)).when(data.options.show_paid, |el| {
                    el.child(Glyph::new("checkCircleFilled").size(13.0).color(hsla(c.success)))
                        .child(div().text_color(hsla(c.text_tertiary)).child(t(cx, "subs.paid")))
                        .child(div().font_weight(FontWeight::BOLD).child(SharedString::from(total(data, data.paid))))
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s(5.0))
                        .child(div().text_color(hsla(c.text_tertiary)).child(t(cx, "subs.left")))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(hsla(c.accent))
                                .child(SharedString::from(total(data, data.left))),
                        ),
                ),
        )
        .child(bar);
    div()
        .flex()
        .flex_col()
        .gap(s(6.0))
        .child(head)
        .child(div().child(weekdays).child(grid))
        .child(footer)
        .into_any_element()
}

/// Rows of the calendar this month needs (5 or 6), for the dock window's height.
pub fn preview_height(data: &Data) -> f32 {
    let rows = (data.month_offset() + data.month_days() as usize).div_ceil(7) as f32;
    2.0 * PREVIEW_PAD + 22.0 + 6.0 + 20.0 + rows * ROW + 6.0 + 8.0 + 15.0 + 6.0 + BAR
}

#[cfg(test)]
mod tests {
    use zuno_core::widgets::subs::{Options, Subscription};

    use super::*;

    #[test]
    fn the_well_is_compact_and_widens_only_for_long_amounts() {
        let today = Date::parse("2026-12-25").unwrap();
        let with = |price: f64, currency: &str| {
            let entry = Subscription { price, currency: currency.into(), ..Subscription::blank(today) };
            Data::build(&[entry], &Options { currency: currency.into(), ..Options::default() }, &[], today, None)
        };
        assert_eq!(TEXT_X, 38.0);
        assert_eq!(width(&with(15.49, "USD")), 195.0);
        assert_eq!(width(&with(12_990.0, "CLP")), 243.0);
    }
}

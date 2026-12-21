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
    style::Feedback as _,
    theme::hsla,
};

use super::{amber, date_text, logo, month_long, month_short, open_editor, panel, price, renewal, total};
use crate::{
    hub::ui::{self, handler, interactive},
    widgets::MenuAction as OnMenu,
};

/// Large draws the designed card this much bigger.
const LARGE: f32 = 1.2;
/// Left edge of the Due and Price columns inside the card's 420 px of content.
const DUE_X: f32 = 282.0;
const PRICE_X: f32 = 364.0;

struct Look<'a> {
    theme: &'a Theme,
    scale: f32,
}

impl Look<'_> {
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
        .child(div().flex_none().w(look.s(420.0 - PRICE_X)).child(price))
}

fn header(look: &Look, data: &Data, cx: &App) -> Div {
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
        .child(look.text(t(cx, "widgets.subscriptions"), 14.0, hsla(c.text_primary)).font_weight(FontWeight::BOLD))
        .child(look.text(sub, 10.0, hsla(c.text_tertiary)));
    let right = div()
        .flex_none()
        .w(look.s(420.0 - DUE_X))
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(look.s(4.0))
                .child(look.text(total(data, data.monthly), 20.0, hsla(c.text_primary)).font_weight(FontWeight::BOLD))
                .child(look.text(t(cx, per_month), 10.0, hsla(c.text_tertiary))),
        )
        .child(look.text(year, 10.0, hsla(c.text_tertiary)));
    div().flex_none().flex().items_start().child(left).child(right)
}

fn next_block(look: &Look, data: &Data, row: &Row, window: &mut Window, cx: &mut App) -> AnyElement {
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
        .child(look.text(eyebrow, 9.5, accent).font_weight(FontWeight::BOLD))
        .child(ui::ellipsis(row.name.clone()).flex_none().text_size(look.s(18.0)).font_weight(FontWeight::BOLD))
        .child(look.text(sub, 10.0, hsla(c.text_tertiary)));
    let when = div()
        .flex_none()
        .w(look.s(PRICE_X - DUE_X))
        .flex()
        .items_baseline()
        .gap(look.s(4.0))
        .text_color(accent)
        .child(
            div().text_size(look.s(if unit.is_some() { 26.0 } else { 16.0 })).font_weight(FontWeight::BOLD).child(big),
        )
        .children(unit.map(|u| div().text_size(look.s(11.0)).child(u)));
    let amount = div()
        .flex_none()
        .w(look.s(420.0 - PRICE_X))
        .text_size(look.s(14.0))
        .font_weight(FontWeight::BOLD)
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
        .flex()
        .child(div().h_full().w(relative(row.progress.clamp(0.0, 1.0))).bg(Hsla { a: 0.3, ..accent }))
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

/// The next 30 days: each charge's logo above its day on a line.
fn runway(look: &Look, data: &Data, cx: &App) -> Div {
    let theme = look.theme;
    let c = &theme.tokens().colors;
    let last = (RUNWAY_DAYS - 1) as f32;
    let frac = |days: i64| (days as f32 / last).clamp(0.0, 1.0);
    let marks = data.runway.iter().map(|charge| {
        let row = &data.rows[charge.row];
        let days = charge.date.ordinal() - data.today.ordinal();
        let soon = data.soon(days);
        let stem = if soon { amber(theme) } else { hsla(c.stroke_strong) };
        div()
            .absolute()
            .left(relative(frac(days)))
            .top_0()
            .ml(look.s(-10.0))
            .w(look.s(20.0))
            .flex()
            .flex_col()
            .items_center()
            .child(logo(theme, row, 20.0 * look.scale))
            .child(div().w(look.s(1.0)).h(look.s(10.0)).bg(stem))
    });
    let line_y = 32.0;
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

fn upcoming(look: &Look, data: &Data, window: &mut Window, cx: &mut App) -> Div {
    let theme = look.theme;
    let c = &theme.tokens().colors;
    let tertiary = hsla(c.text_tertiary);
    let heading = |text: SharedString| look.text(text, 10.5, tertiary).font_weight(theme.semibold()).into_any_element();
    let head = columns(look, heading(t(cx, "subs.upcoming")), heading(t(cx, "subs.due")), heading(t(cx, "subs.price")))
        .flex_none()
        .pb(look.s(6.0))
        .border_b_1()
        .border_color(hsla(c.stroke));
    let mut rows = Vec::new();
    for row in data.rows.iter().skip(1) {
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
                    .child(
                        ui::ellipsis(row.name.clone())
                            .flex_none()
                            .text_size(look.s(13.0))
                            .font_weight(theme.semibold()),
                    )
                    .child(
                        ui::ellipsis(super::detail(cx, row)).flex_none().text_size(look.s(10.0)).text_color(tertiary),
                    ),
            )
            .into_any_element();
        let due = look
            .text(renewal(row.days, cx), 11.0, if soon { amber(theme) } else { hsla(c.text_secondary) })
            .when(soon, |el| el.font_weight(theme.semibold()))
            .into_any_element();
        let amount = look.text(price(row), 12.0, hsla(c.text_primary)).font_weight(FontWeight::BOLD).into_any_element();
        let line =
            el.rounded(theme.radius_control()).pressable(theme).py(look.s(5.0)).child(columns(look, name, due, amount));
        rows.push(ui::measure(&id, line, window, cx).into_any_element());
    }
    div().w_full().flex_1().min_h_0().flex().flex_col().child(head).child(
        ScrollArea::new("subscriptions-desktop-scroll")
            .flex_1()
            .min_h_0()
            .mr(look.s(-14.0))
            .child(div().w_full().min_w_0().pr(look.s(14.0)).flex().flex_col().children(rows)),
    )
}

fn footer(look: &Look, data: &Data, cx: &App) -> Div {
    let theme = look.theme;
    let c = &theme.tokens().colors;
    let paid_logos = data
        .month
        .iter()
        .filter(|ch| ch.date < data.today)
        .take(3)
        .map(|ch| div().child(logo(theme, &data.rows[ch.row], 14.0 * look.scale)));
    let paid = div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(look.s(6.0))
        .child(Glyph::new("checkCircleFilled").size(14.0 * look.scale).color(hsla(c.success)))
        .child(look.text(t(cx, "subs.paidThisMonth"), 11.0, hsla(c.text_secondary)))
        .children(paid_logos)
        .child(look.text(total(data, data.paid), 11.0, hsla(c.text_primary)).font_weight(FontWeight::BOLD));
    let left_label = look.text(t(cx, "subs.left"), 11.0, hsla(c.text_tertiary)).into_any_element();
    let left_amount =
        look.text(total(data, data.left), 13.0, hsla(c.accent)).font_weight(FontWeight::BOLD).into_any_element();
    let line = if data.options.show_paid {
        columns(look, paid.into_any_element(), left_label, left_amount)
    } else {
        columns(look, div().into_any_element(), left_label, left_amount)
    };
    div().flex_none().flex().flex_col().gap(look.s(6.0)).child(line).child(super::paid_bar(
        theme,
        data,
        2.0 * look.scale,
    ))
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
    let look = Look { theme: &theme, scale };
    let c = &theme.tokens().colors;
    let Some(next) = data.next() else {
        return panel::empty("subs-card", 14.0, 20.0, scale, true, on_menu, window, cx);
    };
    let content = div()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(look.s(14.0))
        .child(glow(&theme, &look))
        .child(header(&look, data, cx))
        .child(next_block(&look, data, next, window, cx))
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(look.s(6.0))
                .child(columns(
                    &look,
                    look.text(t(cx, "subs.next30"), 10.5, hsla(c.text_tertiary))
                        .font_weight(theme.semibold())
                        .into_any_element(),
                    look.text(t(cx, "subs.due"), 10.5, hsla(c.text_tertiary)).into_any_element(),
                    look.text(total(data, data.upcoming), 12.0, hsla(c.text_primary))
                        .font_weight(FontWeight::BOLD)
                        .into_any_element(),
                ))
                .child(runway(&look, data, cx)),
        )
        .child(upcoming(&look, data, window, cx))
        .child(footer(&look, data, cx));
    panel::frame("subs-card", content, 14.0, 20.0, scale, true, on_menu, window, cx)
}

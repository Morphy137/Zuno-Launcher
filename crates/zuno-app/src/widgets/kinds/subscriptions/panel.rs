//! The panel card (also the small desktop card): the next charge, the next three after it and what
//! is left this month.

use zuno_core::widgets::subs::{Data, Row};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    actions::{CONTEXT, ShowContextMenu},
    components::{Glyph, ScrollArea},
    i18n::{plural, t, t_with},
    motion::{rows, swap},
    style::{Feedback as _, Numeric as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    super::gauge::{self, Run},
    amber, counting, date_text, logo, month_bar, open_editor, price, rising, short_days, total,
};
use crate::{
    hub::ui::{self, handler, interactive},
    widgets::MenuAction as OnMenu,
};

/// Rows listed after the next charge.
const LISTED: usize = 3;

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
    fill_height: bool,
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
        .when(fill_height, |el| el.h_full().min_h_0().overflow_hidden())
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
    fill_height: bool,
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
    let body = div()
        .when(fill_height, |el| el.flex().flex_col().items_center().justify_center())
        .child(ui::measure(&element, el, window, cx));
    frame(id, body, radius, pad, scale, fill_height, on_menu, window, cx)
}

/// One line of a list: logo, name, due and price in two left-aligned columns.
fn line(theme: &Theme, row: &Row, data: &Data, desktop: bool, window: &mut Window, cx: &mut App) -> AnyElement {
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
        .when(!desktop, |el| el.mx(s(-4.0)))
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

fn head(theme: &Theme, row: &Row, data: &Data, window: &mut Window, cx: &mut App) -> AnyElement {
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
        .child(logo(theme, row, 40.0))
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

/// The panel card; `on_menu` opens the widget menu.
pub fn panel_card(
    data: &Data,
    _size: zuno_core::widgets::WidgetSize,
    on_menu: OnMenu,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    card(data, false, on_menu, window, cx)
}

/// The Small desktop card: same compact design inside a fixed desktop height.
pub fn desktop_small_card(data: &Data, on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    card(data, true, on_menu, window, cx)
}

fn card(data: &Data, desktop: bool, on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = Theme::for_window(window, cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let id = if desktop { "subs-card" } else { "subs-panel-card" };
    let Some(next) = data.next() else {
        return empty(id, 8.0, 12.0, 1.0, desktop, on_menu, window, cx);
    };
    let rule = || div().flex_none().h(s(1.0)).w_full().bg(hsla(c.stroke));
    let count = if desktop { usize::MAX } else { LISTED };
    let items: Vec<(String, Row)> =
        data.rows.iter().skip(1).take(count).map(|row| (row.id.clone(), row.clone())).collect();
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
                .child(line(&theme, &r.item, data, desktop, window, cx))
                .into_any_element()
        })
        .collect();
    let next = swap("subs-panel-next", next.id.clone(), next.clone(), window, cx);
    let first = head(&theme, &next.value, data, window, cx);
    let mut content = div().flex().flex_col().gap(s(10.0)).child(rising(&next, &theme, first));
    if !listed.is_empty() {
        let list = div().relative().w_full().h(s(height)).children(listed);
        content = content.child(rule());
        if desktop {
            content = content.child(
                ScrollArea::new("subscriptions-desktop-scroll")
                    .flex_1()
                    .min_h_0()
                    .ml(s(-4.0))
                    .mr(s(-10.0))
                    .child(div().w_full().min_w_0().pr(s(12.0)).child(list)),
            );
        } else {
            content = content.child(list);
        }
    } else if desktop {
        content = content.child(div().flex_1());
    }
    content = content.child(rule()).child(month(&theme, data, window, cx));
    frame(id, content, 8.0, 12.0, 1.0, desktop, on_menu, window, cx)
}

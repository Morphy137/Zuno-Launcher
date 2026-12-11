//! The dock well (art, name, value or countdown with its complete button, rotation marks) and the
//! preview that opens under it.

use zuno_core::widgets::games::{GameReminders, engine};
use zuno_shell::gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::{t, t_with},
    theme::hsla,
};

use super::{Now, RowStyle, accent, bar, check, clock, fraction, game_icon, marks, row, time_text};

/// Left padding, icon and gap before the text.
const TEXT_X: f32 = 6.0 + 22.0 + 8.0;
const CHECK: f32 = 13.0;
const CHECK_GAP: f32 = 5.0;
const RIGHT: f32 = 12.0;
/// Preview width.
pub const PREVIEW_W: f32 = 300.0;
/// Longest name line of the well.
const NAME_MAX: f32 = 110.0;

/// Text widths measured by the dock: `(text, size, semibold) -> width`.
pub type Measure<'a> = dyn Fn(&str, f32, bool) -> f32 + 'a;

fn marks_width(count: usize) -> f32 {
    let n = count.min(super::MARKS) as f32;
    if n < 1.0 { 0.0 } else { 8.0 + (n - 1.0) * (4.0 + 2.0) }
}

/// Every text [`width`] and [`well`] measure.
pub fn measurements(data: &GameReminders, cx: &App) -> Vec<(String, f32, bool)> {
    let seen = std::cell::RefCell::new(Vec::new());
    let record = |text: &str, size: f32, semibold: bool| {
        seen.borrow_mut().push((text.to_string(), size, semibold));
        0.0
    };
    columns(data, &record, cx);
    let clock = clock();
    for entry in engine::entries(data, &clock) {
        let value = match entry.energy {
            Some(e) => format!("{}/{}", e.value, e.cap),
            None => time_text(cx, &entry).to_string(),
        };
        record(&value, 12.0, true);
    }
    seen.into_inner()
}

/// The widest name and value over the rotation, so the dock keeps its width while it rotates.
fn columns(data: &GameReminders, measure: &Measure<'_>, cx: &App) -> (f32, usize) {
    let clock = clock();
    let entries = engine::entries(data, &clock);
    let rotation = engine::rotation(data, &entries);
    let text = rotation
        .iter()
        .chain(entries.first())
        .map(|e| {
            let name = measure(&e.reminder.name, 9.0, true).min(NAME_MAX);
            let value = match e.energy {
                Some(energy) => measure(&format!("{}/{}", energy.cap, energy.cap), 12.0, true),
                // Countdowns change by the minute: reserve the widest form.
                None => measure("88h 88m", 12.0, true).max(measure(&t(cx, "games.done"), 12.0, true)),
            };
            name.max(value + CHECK_GAP + CHECK)
        })
        .fold(measure(&t(cx, "widgets.gameReminders"), 9.0, true), f32::max);
    (text.ceil(), rotation.len())
}

pub fn width(data: &GameReminders, measure: &Measure<'_>, cx: &App) -> f32 {
    let (text, count) = columns(data, measure, cx);
    let marks = if count > 1 { 8.0 + 1.0 + 8.0 + marks_width(count) } else { 0.0 };
    TEXT_X + text + marks + RIGHT
}

pub struct Well {
    pub content: AnyElement,
    /// The complete button inside the well: `(x, y, w, h)` in unscaled px.
    pub check: Option<(f32, f32, f32, f32)>,
    pub label: SharedString,
}

/// What the well holds. `hovered` holds the rotation while the pointer is on it or its preview.
pub fn well(
    theme: &Theme,
    data: &GameReminders,
    hovered: bool,
    check_hot: bool,
    measure: &Measure<'_>,
    cx: &mut App,
) -> Well {
    let (text, _) = columns(data, measure, cx);
    let now = Now::of(data, "dock", hovered, cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let line = |size: f32, height: f32| div().h(s(height)).line_height(s(height)).text_size(s(size));
    let name_line = |name: SharedString| {
        line(9.0, 12.0).truncate().font_weight(theme.semibold()).text_color(hsla(c.text_tertiary)).child(name)
    };
    let Some(entry) = now.current().copied() else {
        let name = t(cx, "widgets.gameReminders");
        let content = div()
            .absolute()
            .left(s(6.0))
            .top(s(3.0))
            .h(s(28.0))
            .flex()
            .items_center()
            .gap(s(8.0))
            .child(Glyph::new("boltLine").size(18.0).color(hsla(c.glyph)))
            .child(div().w(s(text)).child(name_line(name.clone())))
            .into_any_element();
        return Well { content, check: None, label: name };
    };
    let value: SharedString = match entry.energy {
        Some(e) => format!("{}/{}", e.value, e.cap).into(),
        None => time_text(cx, &entry),
    };
    let value_w = measure(&value, 12.0, true).ceil();
    let icon = game_icon(theme, entry.game, 22.0, 6.0, cx);
    let prominent = entry.energy.is_some() || entry.done;
    let color = if prominent || check_hot { c.success } else { c.text_tertiary };
    let glyph = if entry.done { "checkCircleFilled" } else { "checkCircleLine" };
    let count = now.rotation.len();
    let content = div()
        .absolute()
        .left_0()
        .top_0()
        .size_full()
        .child(div().absolute().left(s(6.0)).top(s(6.0)).child(icon))
        .child(
            div()
                .absolute()
                .left(s(TEXT_X))
                .top(s(3.0))
                .w(s(text))
                .flex()
                .flex_col()
                .child(name_line(entry.reminder.name.clone().into()))
                .child(
                    line(12.0, 16.0)
                        .flex()
                        .items_center()
                        .gap(s(CHECK_GAP))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .when(entry.done, |el| el.text_color(hsla(c.success)))
                                .child(value),
                        )
                        .child(Glyph::new(glyph).size(CHECK).color(hsla(color))),
                ),
        )
        .when(count > 1, |el| {
            el.child(div().absolute().left(s(TEXT_X + text + 8.0)).top(s(9.0)).w(s(1.0)).h(s(16.0)).bg(hsla(c.stroke)))
                .child(
                    div()
                        .absolute()
                        .left(s(TEXT_X + text + 17.0))
                        .top(s(16.0))
                        .child(marks(theme, count, now.index, 8.0, 4.0)),
                )
        })
        .into_any_element();
    let check = Some((TEXT_X + value_w + CHECK_GAP - 2.0, 16.0, CHECK + 4.0, 16.0));
    Well { content, check, label: format!("{} · {}", entry.game.name, entry.reminder.name).into() }
}

/// The card under the well: the current reminder large, then what comes next.
pub fn preview(theme: &Theme, data: &GameReminders, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    // The well's rotation is held, so the preview shows the same reminder.
    let now = Now::of(data, "dock", true, cx);
    let entry = now.current().copied()?;
    let done = check(theme, "dock-preview", &entry, 20.0, 20.0, entry.energy.is_some(), window, cx);
    let icon = game_icon(theme, entry.game, 34.0, 10.0, cx);
    let (value, sub): (SharedString, Option<SharedString>) = match entry.energy {
        Some(e) => (
            format!("{}/{}", e.value, e.cap).into(),
            Some(if e.stored > 0 {
                t_with(cx, "games.stored", &[("count", &e.stored)])
            } else if e.full() {
                t(cx, "games.full")
            } else {
                t_with(cx, "games.fullIn", &[("time", &super::duration(cx, entry.remaining))])
            }),
        ),
        None => (time_text(cx, &entry), super::detail(cx, &entry)),
    };
    let next = now.next(4);
    let style = RowStyle { icon: 18.0, glyph: 12.0, text: 11.0, gap: 7.0, check: 20.0, detail: true };
    let rows: Vec<AnyElement> = next.iter().map(|e| row(theme, "dock-preview", e, &style, window, cx)).collect();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let head = div()
        .w_full()
        .flex()
        .items_center()
        .gap(s(10.0))
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(s(10.0))
                        .font_weight(theme.semibold())
                        .text_color(hsla(c.text_tertiary))
                        .child(SharedString::from(entry.game.name.clone())),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(s(14.0))
                        .font_weight(FontWeight::BOLD)
                        .child(SharedString::from(entry.reminder.name.clone())),
                ),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .child(div().text_size(s(16.0)).font_weight(FontWeight::BOLD).child(value))
                .children(sub.map(|t| div().text_size(s(10.0)).text_color(hsla(c.text_tertiary)).child(t))),
        )
        .child(done);
    let body = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(s(10.0))
        .child(
            div().w_full().flex().flex_col().gap(s(8.0)).child(super::edits_on_right_click(head, &entry)).child(bar(
                theme,
                fraction(&entry),
                3.0,
                accent(entry.game, theme),
            )),
        )
        .when(!rows.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(s(10.0))
                            .font_weight(theme.semibold())
                            .text_color(hsla(c.text_tertiary))
                            .child(t(cx, "games.upNext")),
                    )
                    .child(marks(theme, now.rotation.len(), now.index, 8.0, 4.0)),
            )
            .children(rows)
        });
    Some(body.into_any_element())
}

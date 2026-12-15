//! The dock well (art, name, value or countdown with its complete button) and the preview that opens
//! under it.

use zuno_core::{tokens::sizes, widgets::games::GameReminders};
use zuno_shell::gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::{t, t_with},
    style::Numeric as _,
    theme::hsla,
};

use super::{Now, RowStyle, accent, all_done, bar, check, fraction, game_icon, marks, row, time_text};

const PAD_LEFT: f32 = sizes::WELL_PAD_COMPACT;
const ICON: f32 = 22.0;
const ICON_GAP: f32 = sizes::WELL_GAP_TIGHT;
/// Left padding, icon and gap before the text.
const TEXT_X: f32 = PAD_LEFT + ICON + ICON_GAP;
const CHECK: f32 = 13.0;
const CHECK_GAP: f32 = 5.0;
const RIGHT: f32 = sizes::WELL_PAD_X;
/// The value column (`88 h 88 m`, `160/160`, Done in tabular digits): the value starts under the
/// name, as in the other wells, and the complete button after the column never moves.
const VALUE_W: f32 = 54.0;
/// Text column: the value, its gap and the button.
const TEXT_W: f32 = VALUE_W + CHECK_GAP + CHECK;
/// The well's one width, whatever reminder it shows.
pub const WIDTH: f32 = TEXT_X + TEXT_W + RIGHT;
/// Preview width.
pub const PREVIEW_W: f32 = sizes::preview::REGULAR;

pub struct Well {
    pub content: AnyElement,
    /// The complete button inside the well: `(x, y, w, h)` in unscaled px.
    pub check: Option<(f32, f32, f32, f32)>,
    pub label: SharedString,
}

/// What the well holds. `hovered` holds the rotation while the pointer is on it or its preview.
pub fn well(theme: &Theme, data: &GameReminders, hovered: bool, check_hot: bool, cx: &mut App) -> Well {
    let now = Now::of(data, "dock", hovered, cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let line = |size: f32, height: f32| div().h(s(height)).line_height(s(height)).text_size(s(size));
    let name_line = |name: SharedString| {
        line(9.0, 12.0).truncate().font_weight(theme.semibold()).text_color(hsla(c.text_tertiary)).child(name)
    };
    let Some(entry) = now.current().copied() else {
        if let Some(game) = now.resting {
            let done = t(cx, "games.allDone");
            let content = div()
                .absolute()
                .left_0()
                .top_0()
                .size_full()
                .child(div().absolute().left(s(PAD_LEFT)).top(s(6.0)).child(game_icon(theme, game, ICON, 6.0, cx)))
                .child(
                    div()
                        .absolute()
                        .left(s(TEXT_X))
                        .top(s(3.0))
                        .w(s(TEXT_W))
                        .flex()
                        .flex_col()
                        .child(name_line(game.name.clone().into()))
                        .child(
                            line(12.0, 16.0)
                                .truncate()
                                .font_weight(FontWeight::BOLD)
                                .text_color(hsla(c.success))
                                .child(done.clone()),
                        ),
                )
                .into_any_element();
            return Well { content, check: None, label: format!("{} · {done}", game.name).into() };
        }
        let name = t(cx, "widgets.gameReminders");
        let content = div()
            .absolute()
            .left(s(PAD_LEFT))
            .top(s(3.0))
            .h(s(28.0))
            .flex()
            .items_center()
            .gap(s(ICON_GAP))
            .child(Glyph::new("boltLine").size(18.0).color(hsla(c.glyph)))
            .child(div().w(s(WIDTH - PAD_LEFT - 18.0 - ICON_GAP - RIGHT)).child(name_line(name.clone())))
            .into_any_element();
        return Well { content, check: None, label: name };
    };
    let value: SharedString = match entry.energy.filter(|_| !entry.done) {
        Some(e) => format!("{}/{}", e.value, e.cap).into(),
        None => time_text(cx, &entry),
    };
    let icon = game_icon(theme, entry.game, 22.0, 6.0, cx);
    let prominent = entry.energy.is_some() || entry.done;
    let color = if prominent || check_hot { c.success } else { c.text_tertiary };
    let glyph = if entry.done { "checkCircleFilled" } else { "checkCircleLine" };
    let content = div()
        .absolute()
        .left_0()
        .top_0()
        .size_full()
        .child(div().absolute().left(s(PAD_LEFT)).top(s(6.0)).child(icon))
        .child(
            div()
                .absolute()
                .left(s(TEXT_X))
                .top(s(3.0))
                .w(s(TEXT_W))
                .flex()
                .flex_col()
                .child(name_line(entry.reminder.name.clone().into()))
                .child(
                    line(12.0, 16.0)
                        .flex()
                        .items_center()
                        .gap(s(CHECK_GAP))
                        .child(
                            div().flex_none().w(s(VALUE_W)).flex().child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .numeric()
                                    .font_weight(FontWeight::BOLD)
                                    .when(entry.done, |el| el.text_color(hsla(c.success)))
                                    .child(value),
                            ),
                        )
                        .child(Glyph::new(glyph).size(CHECK).color(hsla(color))),
                ),
        )
        .into_any_element();
    let check = Some((TEXT_X + VALUE_W + CHECK_GAP - 2.0, 16.0, CHECK + 4.0, 16.0));
    Well { content, check, label: format!("{} · {}", entry.game.name, entry.reminder.name).into() }
}

/// The card under the well: the current reminder large, then what comes next.
pub fn preview(theme: &Theme, data: &GameReminders, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    // The well's rotation is held, so the preview shows the same reminder.
    let now = Now::of(data, "dock", true, cx);
    let Some(entry) = now.current().copied() else {
        return now.resting.map(|game| all_done(theme, game, 34.0, 16.0, cx));
    };
    let done = check(theme, "dock-preview", &entry, 20.0, 20.0, entry.energy.is_some(), window, cx);
    let icon = game_icon(theme, entry.game, 34.0, 10.0, cx);
    let (value, sub): (SharedString, Option<SharedString>) = match entry.energy.filter(|_| !entry.done) {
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
                .child(
                    div()
                        .text_size(s(16.0))
                        .font_weight(FontWeight::BOLD)
                        .numeric()
                        .when(entry.done, |el| el.text_color(hsla(c.success)))
                        .child(value),
                )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_well_width_and_check_hit_rect() {
        assert_eq!(TEXT_X, 35.0);
        assert_eq!(WIDTH, 115.0);
        let check_x = TEXT_X + VALUE_W + CHECK_GAP - 2.0;
        let check_w = CHECK + 4.0;
        assert_eq!(check_x, 92.0);
        assert!(check_x + check_w <= WIDTH);
    }
}

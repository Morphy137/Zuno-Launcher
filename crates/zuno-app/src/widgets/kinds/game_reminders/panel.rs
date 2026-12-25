//! The hub panel's cards, one drawing per height: the most urgent reminder with the next icons
//! (Small), what comes next as rows (Medium) and the whole day under a spotlight (Large).

use std::rc::Rc;

use zuno_core::widgets::{
    WidgetSize,
    games::{Entry, GameReminders},
};
use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, linear_color_stop, linear_gradient, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::t,
    motion::{rows, swap},
    style::{Feedback as _, Numeric as _, focus_ring},
    theme::hsla,
};

use super::{
    HERO, Held, Lead, Now, accent, all_done, check, figure, figure_line, hero, medal, menu_on_right_click, open_settings,
    queue, row_id, sliding,
};
use crate::{
    hub::ui::{self, handler, interactive},
    widgets::TargetMenuAction,
};

/// What `WidgetCard` pads each size with, which the wash reaches across.
fn pad(size: WidgetSize) -> f32 {
    match size {
        WidgetSize::Small => 10.0,
        WidgetSize::Medium => 12.0,
        WidgetSize::Large => 16.0,
    }
}

/// Rows under the current reminder and their height; with the gap they fill the card.
const MEDIUM_ROWS: (usize, f32) = (3, 29.0);
const LARGE_ROWS: (usize, f32) = (5, 31.0);
/// The spotlight of the large card.
const SPOTLIGHT: f32 = 74.0;

pub fn body(
    data: &GameReminders,
    size: WidgetSize,
    now: &Now<'_>,
    key: &str,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = Theme::for_window(window, cx).clone();
    let theme = &theme;
    let s = |v: f32| theme.px(v);
    let lead = Lead::of(now);
    let lead = swap(SharedString::from(format!("games-lead:{key}")), lead.key(), lead, window, cx);
    let c = &theme.tokens().colors;
    let color = match &lead.value {
        Lead::Reminder(held) => accent(&held.game, theme),
        Lead::Resting(_) => hsla(c.success),
        Lead::Empty => hsla(c.accent),
    };
    let content = match &lead.value {
        Lead::Empty => vacant(data, size, theme, window, cx),
        Lead::Reminder(held) if size == WidgetSize::Small => small(key, &held.entry(), now, on_menu, theme, window, cx),
        Lead::Reminder(held) => hero(theme, key, &held.entry(), on_menu, window, cx),
        Lead::Resting(game) => {
            let done = all_done(theme, game, HERO, 15.0, cx);
            div().h(s(HERO)).flex().items_center().child(done).into_any_element()
        }
    };
    let nothing = matches!(lead.value, Lead::Empty);
    let content = sliding(&lead, theme, content);
    let base = div().relative().w_full().flex_1().min_h_0().flex().flex_col();
    let wash = wash(size, color.opacity(lead.opacity), theme);
    if size == WidgetSize::Small || nothing {
        return base.justify_center().child(wash).child(content).into_any_element();
    }
    let (slots, height) = if size == WidgetSize::Large { LARGE_ROWS } else { MEDIUM_ROWS };
    let list = upcoming(now, slots);
    // One reminder alone stands in the middle of its card instead of over an empty list.
    let rows = (!list.is_empty()).then(|| queue(theme, key, &list, slots, height, on_menu, window, cx));
    let top = if size == WidgetSize::Large {
        div()
            .flex_none()
            .relative()
            .mx(s(-6.0))
            .h(s(SPOTLIGHT))
            .px(s(9.0))
            .flex()
            .items_center()
            .rounded(s(theme.corners(10.0)))
            .bg(linear_gradient(
                100.0,
                linear_color_stop(color.opacity(0.20 * lead.opacity), 0.0),
                linear_color_stop(color.opacity(0.05 * lead.opacity), 1.0),
            ))
            .child(content)
    } else {
        div().flex_none().relative().child(content)
    };
    base.map(|el| if rows.is_some() { el.justify_between() } else { el.justify_center() })
        .child(wash)
        .child(top)
        .children(rows)
        .into_any_element()
}

/// The reminders under the current one: the ones whose turn comes next, then the completed ones.
fn upcoming<'a>(now: &Now<'a>, slots: usize) -> Vec<Entry<'a>> {
    let mut list = now.next(slots);
    let known = |list: &[Entry<'_>], e: &Entry<'_>| {
        let same = |o: &Entry<'_>| o.game.id == e.game.id && o.reminder.id == e.reminder.id;
        list.iter().any(same) || now.current().is_some_and(same)
    };
    for entry in now.entries.iter().filter(|e| e.done) {
        if list.len() < slots && !known(&list, entry) {
            list.push(*entry);
        }
    }
    list
}

/// The soft light of the game's colour in the top left corner of the card.
fn wash(size: WidgetSize, color: Hsla, theme: &Theme) -> gpui::Div {
    let edge = theme.px(-pad(size));
    let side = theme.px(size.panel_height().min(178.0));
    div().absolute().top(edge).left(edge).size(side).rounded_tl(theme.px(theme.card_radius())).bg(linear_gradient(
        135.0,
        linear_color_stop(color.opacity(0.14 * color.a), 0.0),
        linear_color_stop(color.opacity(0.0), 0.5),
    ))
}

/// The ring of the current reminder, its figure, and the two that come next.
fn small(
    key: &str,
    entry: &Entry<'_>,
    now: &Now<'_>,
    on_menu: &TargetMenuAction,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    /// Their rings and the step from one to the next.
    const NEXT: f32 = 27.0;
    const STEP: f32 = 32.0;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let items = now.next(2).iter().map(Held::of).map(|held| (held.key(), Rc::new(held))).collect();
    let next = rows(SharedString::from(format!("games-next:{key}")), items, window, cx);
    let next: Vec<AnyElement> = next
        .into_iter()
        .map(|r| {
            let ring = medal(theme, &format!("{key}:next"), &r.item.entry(), NEXT, window, cx);
            div().absolute().left_0().top(s(r.place * STEP)).opacity(r.opacity).child(ring).into_any_element()
        })
        .collect();
    let shown = figure(theme, entry, cx);
    let shown = swap(row_id("games-figure", key, entry), entry.done, shown, window, cx);
    let ink = shown.value.color.unwrap_or(hsla(c.text_tertiary));
    let el = div()
        .id(row_id("games-hero", key, entry))
        .w_full()
        .flex()
        .items_center()
        .gap(s(9.0))
        .child(medal(theme, key, entry, 58.0, window, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(s(10.5))
                        .line_height(s(15.0))
                        .font_weight(theme.semibold())
                        .text_color(hsla(c.text_secondary))
                        .child(SharedString::from(entry.reminder.name.clone())),
                )
                .child(figure_line(theme, &shown.value, 18.0, window).numeric().opacity(shown.opacity))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s(4.0))
                        .text_size(s(10.0))
                        .line_height(s(14.0))
                        .text_color(ink)
                        .opacity(shown.opacity)
                        .child(Glyph::new(shown.value.glyph).size(11.0).color(ink))
                        .child(div().min_w_0().truncate().numeric().child(shown.value.note.clone())),
                ),
        )
        .child(check(theme, key, entry, 18.0, (24.0, 24.0), entry.energy.is_some(), window, cx))
        .when(!next.is_empty(), |el| {
            el.child(div().flex_none().relative().w(s(NEXT)).h(s(STEP + NEXT)).children(next))
        });
    menu_on_right_click(el, entry, on_menu).into_any_element()
}

/// No reminder yet: rings waiting for their games. A click opens the settings.
fn vacant(data: &GameReminders, size: WidgetSize, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let key = if data.games.is_empty() { "games.empty" } else { "games.nothingOn" };
    let id: ElementId = SharedString::from(format!("games-vacant:{size:?}")).into();
    let (el, i) = interactive(id.clone(), t(cx, key), Some(handler(|_, cx| open_settings(cx, None))), window, cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let track = hsla(c.track);
    let ring = |d: f32, glyph: &'static str, main: bool| {
        div()
            .flex_none()
            .size(s(d))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border(s((d * 0.075).max(2.0)))
            .border_color(if main { hsla(c.accent) } else { track })
            .child(Glyph::new(glyph).size((d * 0.4).round()).color(if main { hsla(c.accent) } else { hsla(c.glyph) }))
    };
    let label = div()
        .text_size(s(12.0))
        .font_weight(theme.semibold())
        .text_color(hsla(c.text_secondary))
        .child(t(cx, key));
    let flat = size == WidgetSize::Small;
    let rings = if flat {
        div().flex_none().child(ring(48.0, "plus", true))
    } else {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(s(12.0))
            .child(ring(38.0, "boltLine", false))
            .child(ring(58.0, "plus", true))
            .child(ring(38.0, "sunLine", false))
    };
    let el = el
        .w_full()
        .h(s(size.panel_height() - 2.0 * pad(size)))
        .flex()
        .items_center()
        .justify_center()
        .gap(s(12.0))
        .when(!flat, |el| el.flex_col())
        .rounded(theme.radius_control())
        .dimming()
        .child(rings)
        .child(label)
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 0.0)));
    ui::measure(&id, el, window, cx).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_fill_the_cards() {
        for (size, top, (slots, height)) in
            [(WidgetSize::Medium, HERO, MEDIUM_ROWS), (WidgetSize::Large, SPOTLIGHT, LARGE_ROWS)]
        {
            let gap = size.panel_height() - 2.0 * pad(size) - top - slots as f32 * height;
            assert!((8.0..14.0).contains(&gap), "{size:?} leaves {gap}");
        }
    }
}

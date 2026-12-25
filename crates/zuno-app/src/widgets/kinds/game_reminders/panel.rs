//! The hub panel's cards, one drawing per height: the most urgent reminder with the next icons
//! (Small), what comes next as rows (Medium) and the whole day under a spotlight (Large).

use std::rc::Rc;

use zuno_core::widgets::{
    WidgetSize,
    games::{Entry, Game, GameReminders},
};
use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Styled as _, Window, div, linear_color_stop, linear_gradient, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::t,
    motion::{Transition, animate, rows, swap},
    style::{Feedback as _, Numeric as _, focus_ring},
    theme::hsla,
};

use super::{
    HERO, Held, Lead, Now, accent, all_done, check, figure, figure_line, hero, medal, menu_on_right_click,
    open_settings, pips, queue, ringed, row_id, sliding,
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

/// Rows under the current reminder and their height, and what separates them from it.
const MEDIUM_ROWS: (usize, f32) = (3, 29.0);
const LARGE_ROWS: (usize, f32) = (5, 31.0);
const GAP: f32 = 10.0;
/// From this height on, the current reminder stands under its ring instead of beside it.
const UPRIGHT: f32 = 112.0;
/// How far the large card's content reaches into the card's wider padding.
const REACH: f32 = 6.0;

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
    let small_card = size == WidgetSize::Small;
    let (slots, height) = if size == WidgetSize::Large { LARGE_ROWS } else { MEDIUM_ROWS };
    let list = if small_card { Vec::new() } else { upcoming(now, slots) };
    // What the rows leave is the current reminder's, which stands upright once there is room.
    let room = |rows: f32| size.panel_height() - 2.0 * pad(size) - rows * height - if rows > 0.0 { GAP } else { 0.0 };
    let upright = !small_card && room(list.len() as f32) >= UPRIGHT;

    let lead = Lead::of(now);
    let turn = (lead.key(), upright);
    let lead = swap(SharedString::from(format!("games-lead:{key}")), turn, (lead, upright), window, cx);
    let (shown, upright) = (&lead.value.0, lead.value.1);
    let c = &theme.tokens().colors;
    let color = match shown {
        Lead::Reminder(held) => accent(&held.game, theme),
        Lead::Resting(_) => hsla(c.success),
        Lead::Empty => hsla(c.accent),
    };
    let wash = wash(size, color.opacity(lead.opacity), theme);
    let base = div().relative().w_full().flex_1().min_h_0().flex().flex_col().child(wash);
    let rows =
        animate(SharedString::from(format!("games-rows:{key}")), list.len() as f32, Transition::data(cx), window, cx);
    let room = room(rows);
    let content = match shown {
        Lead::Empty => vacant(data, size, theme, window, cx),
        Lead::Reminder(held) if small_card => small(key, &held.entry(), now, on_menu, theme, window, cx),
        Lead::Reminder(held) if upright => tall(key, &held.entry(), room, on_menu, theme, window, cx),
        Lead::Reminder(held) => hero(theme, key, &held.entry(), on_menu, window, cx),
        Lead::Resting(game) if upright => tall_done(game, room, theme, cx),
        Lead::Resting(game) => {
            let done = all_done(theme, game, HERO, 15.0, cx);
            div().w_full().h(s(HERO)).flex().items_center().child(done).into_any_element()
        }
    };
    let content = sliding(&lead, theme, content);
    if small_card || matches!(shown, Lead::Empty) {
        return base.justify_center().child(content).into_any_element();
    }
    let large = size == WidgetSize::Large;
    let top = div().flex_none().h(s(room)).relative().flex().items_center().when(large, |el| {
        el.mx(s(-REACH)).px(s(9.0)).rounded(s(theme.corners(10.0))).bg(linear_gradient(
            100.0,
            linear_color_stop(color.opacity(0.20 * lead.opacity), 0.0),
            linear_color_stop(color.opacity(0.05 * lead.opacity), 1.0),
        ))
    });
    let reach = if large { REACH + 2.0 } else { 0.0 };
    let rows = queue(theme, key, &list, slots, height, on_menu, window, cx);
    base.child(top.child(content)).child(div().flex_none().mt(s(GAP)).mx(s(-reach)).child(rows)).into_any_element()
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

/// What stands under the ring of an upright reminder, with its gap.
const TALL_TEXTS: f32 = 64.0;

fn tall_ring(room: f32) -> f32 {
    (room - TALL_TEXTS).clamp(50.0, 128.0)
}

/// The current reminder with few others to show: a large ring over its name and figure.
fn tall(
    key: &str,
    entry: &Entry<'_>,
    room: f32,
    on_menu: &TargetMenuAction,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let key = &format!("{key}:tall");
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let ring = tall_ring(room);
    let shown = figure(theme, entry, cx);
    let shown = swap(row_id("games-figure", key, entry), entry.done, shown, window, cx);
    let ink = shown.value.color.unwrap_or(hsla(c.text_tertiary));
    let note = pips(theme, key, entry, window, cx).unwrap_or_else(|| {
        div()
            .flex()
            .items_center()
            .gap(s(4.0))
            .text_size(s(10.0))
            .text_color(ink)
            .child(Glyph::new(shown.value.glyph).size(11.0).color(ink))
            .child(div().numeric().child(shown.value.note.clone()))
            .into_any_element()
    });
    let check = check(theme, key, entry, 20.0, (28.0, 28.0), entry.energy.is_some(), window, cx);
    let el = div()
        .id(row_id("games-hero", key, entry))
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .child(medal(theme, key, entry, ring, window, cx))
        .child(
            div()
                .mt(s(7.0))
                .max_w_full()
                .truncate()
                .text_size(s(11.0))
                .line_height(s(15.0))
                .font_weight(theme.semibold())
                .text_color(hsla(c.text_secondary))
                .child(SharedString::from(entry.reminder.name.clone())),
        )
        .child(figure_line(theme, &shown.value, 19.0, window).numeric().opacity(shown.opacity))
        .child(div().h(s(13.0)).flex().items_center().opacity(shown.opacity).child(note))
        .child(div().absolute().right_0().top(s(ring / 2.0 - 14.0)).child(check));
    menu_on_right_click(el, entry, on_menu).into_any_element()
}

/// Everything is completed and there are few to list: the game in a large closed ring.
fn tall_done(game: &Game, room: f32, theme: &Theme, cx: &App) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .child(ringed(theme, game, tall_ring(room), 1.0, hsla(c.success), cx))
        .child(
            div()
                .mt(s(9.0))
                .flex()
                .items_center()
                .gap(s(6.0))
                .text_size(s(16.0))
                .line_height(s(22.0))
                .font_weight(FontWeight::BOLD)
                .text_color(hsla(c.success))
                .child(Glyph::new("checkCircleFilled").size(18.0).color(hsla(c.success)))
                .child(t(cx, "games.allDone")),
        )
        .child(
            div()
                .max_w_full()
                .truncate()
                .text_size(s(10.0))
                .text_color(hsla(c.text_tertiary))
                .child(SharedString::from(game.name.clone())),
        )
        .into_any_element()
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
    let label =
        div().text_size(s(12.0)).font_weight(theme.semibold()).text_color(hsla(c.text_secondary)).child(t(cx, key));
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
    fn full_lists_leave_the_current_reminder_its_place() {
        for (size, (slots, height)) in [(WidgetSize::Medium, MEDIUM_ROWS), (WidgetSize::Large, LARGE_ROWS)] {
            let room = size.panel_height() - 2.0 * pad(size) - slots as f32 * height - GAP;
            assert!((HERO..UPRIGHT).contains(&room), "{size:?} leaves {room}");
        }
    }
}

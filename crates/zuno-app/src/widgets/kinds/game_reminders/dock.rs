//! The dock well (art, name, value or countdown with its complete button) and the preview that opens
//! under it.

use std::path::PathBuf;

use zuno_core::{
    tokens::sizes,
    widgets::games::{Game, GameReminders},
};
use zuno_shell::gpui::{
    self, AnyElement, App, Div, FontWeight, IntoElement, ObjectFit, ParentElement as _, SharedString, Styled as _,
    StyledImage as _, Window, div, img, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Glyph, ItemKind},
    i18n::{t, t_with},
    style::Numeric as _,
    theme::hsla,
};

use super::{
    Now, RowStyle, accent, all_done, bar, catalog_icon, check, fraction, game_icon, initials, marks, row, time_text,
};
use crate::picture::{self, Fit};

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

/// Identity of the item currently shown in the dock well, used to detect swaps for transitions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WellKey {
    Reminder(String, String),
    Resting(String),
    Empty,
}

/// Theme-independent icon source for rendering a captured dock well snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WellIcon {
    File(PathBuf),
    Catalog(String),
    Initials(String),
    EmptyGlyph,
}

/// Lightweight snapshot of the well's displayed item so an outgoing layer re-renders with live
/// theme tokens during a swap transition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WellSnapshot {
    pub icon: WellIcon,
    pub top: SharedString,
    pub bottom: SharedString,
    pub done: bool,
    pub energy: bool,
    pub has_check: bool,
}

/// Current dock well state before painting.
pub struct WellData {
    pub key: WellKey,
    pub snapshot: WellSnapshot,
    /// The complete button inside the well: `(x, y, w, h)` in unscaled px.
    pub check: Option<(f32, f32, f32, f32)>,
    pub label: SharedString,
}

fn resolve_icon(game: &Game, cx: &App) -> WellIcon {
    if let Some(path) = game.icon.as_ref().map(PathBuf::from).filter(|p| p.is_file()) {
        return WellIcon::File(path);
    }
    if let Some(stem) = catalog_icon(game, cx) {
        return WellIcon::Catalog(stem);
    }
    WellIcon::Initials(initials(&game.name))
}

/// Resolves what the dock well shows right now. `hovered` holds the rotation while the pointer is
/// on the well or its preview.
pub fn inspect(data: &GameReminders, hovered: bool, cx: &mut App) -> WellData {
    let now = Now::of(data, "dock", hovered, cx);
    let Some(entry) = now.current().copied() else {
        if let Some(game) = now.resting {
            let done = t(cx, "games.allDone");
            return WellData {
                key: WellKey::Resting(game.id.clone()),
                snapshot: WellSnapshot {
                    icon: resolve_icon(game, cx),
                    top: game.name.clone().into(),
                    bottom: done.clone(),
                    done: true,
                    energy: false,
                    has_check: false,
                },
                check: None,
                label: format!("{} · {done}", game.name).into(),
            };
        }
        let name = t(cx, "widgets.gameReminders");
        return WellData {
            key: WellKey::Empty,
            snapshot: WellSnapshot {
                icon: WellIcon::EmptyGlyph,
                top: name.clone(),
                bottom: SharedString::default(),
                done: false,
                energy: false,
                has_check: false,
            },
            check: None,
            label: name,
        };
    };
    let value: SharedString = match entry.energy.filter(|_| !entry.done) {
        Some(e) => format!("{}/{}", e.value, e.cap).into(),
        None => time_text(cx, &entry),
    };
    let check = Some((TEXT_X + VALUE_W + CHECK_GAP - 2.0, 16.0, CHECK + 4.0, 16.0));
    WellData {
        key: WellKey::Reminder(entry.game.id.clone(), entry.reminder.id.clone()),
        snapshot: WellSnapshot {
            icon: resolve_icon(entry.game, cx),
            top: entry.reminder.name.clone().into(),
            bottom: value,
            done: entry.done,
            energy: entry.energy.is_some(),
            has_check: true,
        },
        check,
        label: format!("{} · {}", entry.game.name, entry.reminder.name).into(),
    }
}

fn render_icon(theme: &Theme, icon: &WellIcon) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    match icon {
        WellIcon::File(path) => img(picture::file(path, gpui::size(s(ICON), s(ICON)), Fit::Cover))
            .flex_none()
            .aspect_square()
            .size(s(ICON))
            .rounded(s(6.0))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        WellIcon::Catalog(stem) => div()
            .flex_none()
            .size(s(ICON))
            .child(AppIcon::new(ItemKind::App, Some(stem.clone().into())).size(ICON))
            .into_any_element(),
        WellIcon::Initials(text) => div()
            .flex_none()
            .size(s(ICON))
            .flex()
            .items_center()
            .justify_center()
            .rounded(s(6.0))
            .bg(hsla(c.glyph_muted))
            .text_size(s(ICON * 0.4))
            .font_weight(theme.semibold())
            .text_color(hsla(c.card_solid))
            .child(text.clone())
            .into_any_element(),
        WellIcon::EmptyGlyph => Glyph::new("boltLine").size(18.0).color(hsla(c.glyph)).into_any_element(),
    }
}

fn render_layer(theme: &Theme, snap: &WellSnapshot, check_hot: bool) -> Div {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let line = |size: f32, height: f32| div().h(s(height)).line_height(s(height)).text_size(s(size));
    let name_line = |name: SharedString| {
        line(9.0, 12.0).truncate().font_weight(theme.semibold()).text_color(hsla(c.text_tertiary)).child(name)
    };
    if snap.icon == WellIcon::EmptyGlyph {
        return div().absolute().left_0().top_0().size_full().child(
            div()
                .absolute()
                .left(s(PAD_LEFT))
                .top(s(3.0))
                .h(s(28.0))
                .flex()
                .items_center()
                .gap(s(ICON_GAP))
                .child(Glyph::new("boltLine").size(18.0).color(hsla(c.glyph)))
                .child(div().w(s(WIDTH - PAD_LEFT - 18.0 - ICON_GAP - RIGHT)).child(name_line(snap.top.clone()))),
        );
    }
    if !snap.has_check {
        return div()
            .absolute()
            .left_0()
            .top_0()
            .size_full()
            .child(div().absolute().left(s(PAD_LEFT)).top(s(6.0)).child(render_icon(theme, &snap.icon)))
            .child(
                div()
                    .absolute()
                    .left(s(TEXT_X))
                    .top(s(3.0))
                    .w(s(TEXT_W))
                    .flex()
                    .flex_col()
                    .child(name_line(snap.top.clone()))
                    .child(
                        line(12.0, 16.0)
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hsla(c.success))
                            .child(snap.bottom.clone()),
                    ),
            );
    }
    let prominent = snap.energy || snap.done;
    let color = if prominent || check_hot { c.success } else { c.text_tertiary };
    let glyph = if snap.done { "checkCircleFilled" } else { "checkCircleLine" };
    div()
        .absolute()
        .left_0()
        .top_0()
        .size_full()
        .child(div().absolute().left(s(PAD_LEFT)).top(s(6.0)).child(render_icon(theme, &snap.icon)))
        .child(
            div()
                .absolute()
                .left(s(TEXT_X))
                .top(s(3.0))
                .w(s(TEXT_W))
                .flex()
                .flex_col()
                .child(name_line(snap.top.clone()))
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
                                    .when(snap.done, |el| el.text_color(hsla(c.success)))
                                    .child(snap.bottom.clone()),
                            ),
                        )
                        .child(Glyph::new(glyph).size(CHECK).color(hsla(color))),
                ),
        )
}

fn ease_out(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv
}

/// Renders the dock well content: a single layer at rest, or a clipped slide-from-top + crossfade
/// pair while `outgoing` is transitioning out at eased progress `p` in `0.0..=1.0`.
pub fn render_well(
    theme: &Theme,
    incoming: &WellSnapshot,
    outgoing: Option<(&WellSnapshot, f32)>,
    check_hot: bool,
) -> AnyElement {
    let Some((prev, p)) = outgoing else {
        return render_layer(theme, incoming, check_hot).into_any_element();
    };
    let s = |v: f32| theme.px(v);
    let p = p.clamp(0.0, 1.0);
    let out_alpha = (1.0 - (p / 0.55).min(1.0)).clamp(0.0, 1.0);
    let out_y = 10.0 * ease_out(p);
    let in_y = -12.0 * (1.0 - p);
    let in_alpha = ((p - 0.12) / 0.88).clamp(0.0, 1.0);
    div()
        .relative()
        .size_full()
        .overflow_hidden()
        .when(out_alpha > 0.001, |el| {
            el.child(
                div()
                    .absolute()
                    .left_0()
                    .top(s(out_y))
                    .size_full()
                    .opacity(out_alpha)
                    .child(render_layer(theme, prev, false)),
            )
        })
        .child(
            div()
                .absolute()
                .left_0()
                .top(s(in_y))
                .size_full()
                .opacity(in_alpha)
                .child(render_layer(theme, incoming, check_hot)),
        )
        .into_any_element()
}

/// The card under the well: the current reminder large, then what comes next.
pub fn preview(
    theme: &Theme,
    data: &GameReminders,
    on_menu: &crate::widgets::TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    // The well's rotation is held, so the preview shows the same reminder.
    let now = Now::of(data, "dock", true, cx);
    let Some(entry) = now.current().copied() else {
        return now.resting.map(|game| all_done(theme, game, 34.0, 16.0, cx));
    };
    let done = check(theme, "dock-preview", &entry, 20.0, (20.0, 20.0), entry.energy.is_some(), window, cx);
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
    let rows: Vec<AnyElement> =
        next.iter().map(|e| row(theme, "dock-preview", e, &style, on_menu, window, cx)).collect();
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
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(s(8.0))
                .child(super::menu_on_right_click(head, &entry, on_menu))
                .child(bar(theme, fraction(&entry), 3.0, accent(entry.game, theme))),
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

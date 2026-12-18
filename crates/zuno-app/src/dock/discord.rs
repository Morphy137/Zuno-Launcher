//! The dock side of the Discord widget: its well (the mark with the count, the people) and the
//! preview shown while the pointer is on the well or the preview. A click on the well opens Discord.

use zuno_core::tokens::sizes::WELL_HEIGHT;
use zuno_core::{discord::Place, tokens::sizes, widgets::WidgetKind};
use zuno_shell::gpui::{
    App, Bounds, Context, Div, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px, size,
};
use zuno_ui::{Theme, components::Glyph, i18n::t, theme::hsla};

use super::{
    Dock,
    flyout::{self, Card, Kind},
};
use crate::{
    picture::Shape,
    state::Store,
    widgets::kinds::discord::{
        feed::{self, Data},
        ui::{self, Paint},
    },
};

const PAD_LEFT: f32 = sizes::WELL_PAD_COMPACT;
const PAD_RIGHT: f32 = sizes::WELL_PAD_COMPACT;
const TILE: f32 = 24.0;
const GAP: f32 = sizes::WELL_PAD_X;
const AVATAR: f32 = 22.0;
const OVERLAP: f32 = 13.0;
const DOTS: f32 = 12.0;
const PEOPLE: usize = 3;

const PREVIEW_WIDTH: f32 = sizes::preview::NARROW;
const PREVIEW_PAD: f32 = sizes::preview::PAD;
/// Room for every person the well shows, however many wrote.
const PEOPLE_W: f32 = AVATAR + (PEOPLE - 1) as f32 * OVERLAP;
/// The well's one width, whoever wrote.
const WELL_W: f32 = PAD_LEFT + TILE + GAP + PEOPLE_W + GAP + DOTS + PAD_RIGHT;
/// Clickable header row that launches Discord directly from the preview.
const HEADER_H: f32 = 22.0;
const HEADER_GAP: f32 = 8.0;
/// A conversation of the preview: the name line, 4 px and a one-line bubble.
const ROW: f32 = 46.0;
const ROW_GAP: f32 = 10.0;

fn placed(cx: &App) -> bool {
    Store::of(cx).config.widget_in_dock(WidgetKind::Discord)
}

/// Page-px width of the well, `None` when the widget is not added.
pub(super) fn well_width(cx: &App) -> Option<f32> {
    placed(cx).then_some(WELL_W)
}

fn preview_height(data: &Data) -> f32 {
    let rows = data.count().min(PEOPLE);
    let body = if rows == 0 { 16.0 } else { rows as f32 * ROW + (rows - 1) as f32 * ROW_GAP };
    2.0 * PREVIEW_PAD + HEADER_H + HEADER_GAP + body
}

impl Dock {
    /// The inside of the well.
    pub(super) fn discord_well(&self, theme: &Theme, cx: &App) -> Div {
        let paint = Paint::new(theme.clone(), 1.0);
        let data = feed::data(cx);
        let c = &theme.tokens().colors;
        let well = hsla(c.well);
        let count = data.count();
        let tile = div()
            .relative()
            .flex_none()
            .size(paint.px(TILE))
            .child(paint.app_icon(TILE, Shape::Rounded(paint.corner(7.0))))
            .when(data.settings.badge && count > 0, |el| {
                el.child(
                    paint
                        .badge(sizes::badge_count(count), ui::red(), well, 15.0)
                        .absolute()
                        .top(paint.px(-5.0))
                        .right(paint.px(-6.0)),
                )
            });
        // Center fewer than 3 avatars inside the fixed stack slot; the first sits on top.
        let shown = data.threads.len().min(PEOPLE);
        let stack_w = if shown == 0 { 0.0 } else { AVATAR + (shown - 1) as f32 * OVERLAP };
        let start_x = (PEOPLE_W - stack_w) / 2.0;
        let people = data.threads.iter().take(PEOPLE).enumerate().rev().map(|(i, thread)| {
            paint
                .avatar(&thread.who, AVATAR)
                .border_2()
                .border_color(well)
                .absolute()
                .left(paint.px(start_x + i as f32 * OVERLAP))
                .top_0()
        });
        div()
            .absolute()
            .left_0()
            .top_0()
            .h(paint.px(WELL_HEIGHT))
            .flex()
            .items_center()
            .gap(paint.px(GAP))
            .pl(paint.px(PAD_LEFT))
            .child(tile)
            .child(div().relative().flex_none().w(paint.px(PEOPLE_W)).h(paint.px(AVATAR)).children(people))
            .child(paint.icon("dots", DOTS, paint.secondary()))
    }

    /// The newest messages under the well while its preview shows, with the room it takes.
    pub(super) fn discord_preview(
        &mut self,
        anchor: f32,
        body_h: f32,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Card> {
        if !self.flyouts.shows(Kind::Discord) {
            return None;
        }
        let data = feed::data(cx);
        let z = theme.tokens().ui_scale;
        let (width, height) = (PREVIEW_WIDTH * z, preview_height(&data) * z);
        let at = flyout::slot(anchor, width, body_h, self.screen_width(window), z);
        let bounds = Bounds::new(at, size(px(width), px(height)));
        self.discord.set_area(flyout::card_region(bounds, body_h, z));
        Some(Card::new(preview(&data, theme, cx).into_any_element(), bounds, theme))
    }
}

fn preview(data: &Data, theme: &Theme, cx: &mut Context<Dock>) -> Div {
    let paint = Paint::new(theme.clone(), 1.0);
    let c = &theme.tokens().colors;
    let header = div()
        .id("discord-preview-open")
        .role(Role::Button)
        .aria_label(t(cx, "widgets.discord.open"))
        .flex_none()
        .h(paint.px(HEADER_H))
        .px(paint.px(4.0))
        .mx(paint.px(-4.0))
        .rounded(theme.radius_control())
        .cursor_pointer()
        .hover(|s| s.bg(hsla(c.subtle_hover)))
        .flex()
        .items_center()
        .justify_between()
        .gap(paint.px(6.0))
        .on_click(cx.listener(|this, _, _, cx| {
            this.close_all_previews(cx);
            feed::open(cx);
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(paint.px(6.0))
                .min_w_0()
                .child(paint.app_icon(16.0, Shape::Rounded(paint.corner(4.0))))
                .child(paint.text(t(cx, "widgets.kind.discord"), 12.0, paint.primary()).font_weight(theme.semibold())),
        )
        .child(Glyph::new("arrowUpRight").size(12.0).color(paint.tertiary()));
    let card = div()
        .w(paint.px(PREVIEW_WIDTH))
        .h(paint.px(preview_height(data)))
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(paint.px(HEADER_GAP))
        .p(paint.px(PREVIEW_PAD))
        .child(header);
    if data.threads.is_empty() {
        let key = if data.status == feed::Status::Denied { "widgets.discord.denied" } else { "widgets.discord.empty" };
        return card.child(paint.line(t(cx, key), 11.0, paint.tertiary()));
    }
    // Text width: the card without its padding, the circle and the gap.
    let width = PREVIEW_WIDTH - 2.0 * PREVIEW_PAD - 28.0 - 10.0;
    let rows = div().flex().flex_col().gap(paint.px(ROW_GAP)).children(
        data.threads.iter().take(PEOPLE).enumerate().filter_map(|(i, thread)| {
            let message = thread.messages.last()?;
            let mut head = div()
                .flex()
                .items_center()
                .gap(paint.px(6.0))
                .h(paint.px(15.0))
                .child(paint.text(thread.who.clone(), 11.0, paint.primary()).font_weight(FontWeight::SEMIBOLD));
            head = match &thread.place {
                Place::Direct => head.child(paint.text(age(data.now - thread.latest, cx), 10.0, paint.tertiary())),
                place => head.children(paint.place(place, false)),
            };
            // An image is a quiet line, not a bubble.
            let line = ui::line_of(data, message, cx);
            let bubble = if message.image && !data.hidden {
                let row = div().flex().items_center().gap(paint.px(6.0)).h(paint.px(27.0)).opacity(0.6);
                row.child(paint.text(line, 11.0, paint.secondary()))
                    .child(paint.icon("gallery", 13.0, paint.secondary()))
                    .into_any_element()
            } else {
                paint.bubble(format!("discord-preview:{i}").into(), line, 11.0, width, 1, false)
            };
            Some(
                div()
                    .flex()
                    .items_start()
                    .gap(paint.px(10.0))
                    .h(paint.px(ROW))
                    .child(paint.avatar(&thread.who, 28.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(paint.px(4.0))
                            .child(head)
                            .child(bubble),
                    ),
            )
        }),
    );
    card.child(rows)
}

/// "now", "2 min", "3 h".
fn age(seconds: i64, cx: &App) -> String {
    let t = |key: &str, n: i64| zuno_ui::i18n::t_with(cx, key, &[("count", &n)]).to_string();
    match seconds.max(0) {
        0..60 => zuno_ui::i18n::t(cx, "widgets.discord.time.now").to_string(),
        s @ 60..3600 => t("widgets.discord.time.minutes", s / 60),
        s => t("widgets.discord.time.hours", s / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_well_width_and_avatar_slot() {
        assert_eq!(PEOPLE_W, 48.0);
        assert_eq!(WELL_W, 114.0);
    }
}

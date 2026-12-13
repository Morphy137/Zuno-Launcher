//! The dock side of the Discord widget: its well (the mark with the count, the people) and the
//! preview shown while the pointer is on the well or the preview. A click on the well opens Discord.

use zuno_core::{discord::Place, tokens::Shadow};
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Div, FontWeight, IntoElement as _, ParentElement as _, Pixels, Styled as _, Window, div,
    point, prelude::FluentBuilder as _, px, size,
};
use zuno_ui::{
    Theme,
    theme::{box_shadow, hsla},
};

use super::{Dock, Mode, flyout::Kind, layout};
use crate::{
    state::Store,
    widgets::kinds::discord::{
        feed::{self, Data},
        ui::{self, Paint, blurple, white},
    },
};

const PAD_LEFT: f32 = 6.0;
const PAD_RIGHT: f32 = 10.0;
const TILE: f32 = 24.0;
const GAP: f32 = 12.0;
const AVATAR: f32 = 22.0;
const OVERLAP: f32 = 16.0;
const DOTS: f32 = 14.0;
const PEOPLE: usize = 3;

const PREVIEW_WIDTH: f32 = 260.0;
const PREVIEW_GAP: f32 = 8.0;
const PREVIEW_PAD: f32 = 12.0;
/// A conversation of the preview: the name line, 4 px and a one-line bubble.
const ROW: f32 = 46.0;
const ROW_GAP: f32 = 10.0;

fn placed(cx: &App) -> bool {
    Store::of(cx).config.discord().is_some()
}

/// Page-px width of the well, `None` when the widget is not added.
pub(super) fn well_width(cx: &App) -> Option<f32> {
    placed(cx).then(|| {
        let people = feed::data(cx).count().min(PEOPLE);
        let avatars = if people == 0 { 0.0 } else { AVATAR + (people - 1) as f32 * OVERLAP + GAP };
        PAD_LEFT + TILE + GAP + avatars + DOTS + PAD_RIGHT
    })
}

fn preview_height(data: &Data) -> f32 {
    let rows = data.count().min(PEOPLE);
    if rows == 0 { 40.0 } else { 2.0 * PREVIEW_PAD + rows as f32 * ROW + (rows - 1) as f32 * ROW_GAP }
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
            .rounded(paint.px(7.0))
            .bg(blurple())
            .flex()
            .items_center()
            .justify_center()
            .child(paint.icon("discord", 16.0, white()))
            .when(data.settings.badge && count > 0, |el| {
                el.child(
                    paint
                        .badge(count.to_string(), ui::red(), well, 15.0)
                        .absolute()
                        .top(paint.px(-5.0))
                        .right(paint.px(-6.0)),
                )
            });
        // The first person sits on top of the next one.
        let people = data.threads.iter().take(PEOPLE).enumerate().rev().map(|(i, thread)| {
            paint
                .avatar(&thread.who, AVATAR)
                .border_2()
                .border_color(well)
                .absolute()
                .left(paint.px(i as f32 * OVERLAP))
                .top_0()
        });
        let shown = count.min(PEOPLE);
        div()
            .absolute()
            .left_0()
            .top_0()
            .h(paint.px(layout::WELL_H))
            .flex()
            .items_center()
            .gap(paint.px(GAP))
            .pl(paint.px(PAD_LEFT))
            .child(tile)
            .when(shown > 0, |el| {
                let width = AVATAR + (shown - 1) as f32 * OVERLAP;
                el.child(div().relative().flex_none().w(paint.px(width)).h(paint.px(AVATAR)).children(people))
            })
            .child(paint.icon("dots", DOTS, paint.secondary()))
    }

    /// The newest messages under the well while its preview shows, with the room it takes.
    pub(super) fn discord_preview(
        &mut self,
        content_left: f32,
        row: &layout::Row,
        body_h: f32,
        theme: &Theme,
        window: &Window,
        cx: &App,
    ) -> Option<(AnyElement, Bounds<Pixels>)> {
        if self.mode != Mode::Expanded || !self.flyouts.shows(Kind::Discord) {
            return None;
        }
        let part = row.part(layout::PartKind::Discord)?;
        let data = feed::data(cx);
        let z = theme.tokens().ui_scale;
        let (width, height) = (PREVIEW_WIDTH * z, preview_height(&data) * z);
        let anchor = content_left + (part.x + part.width / 2.0) * z;
        let room = (self.window_width(window) - width - 12.0 * z).max(12.0 * z);
        let left = (anchor - width / 2.0).clamp(12.0 * z, room).round();
        let top = body_h + PREVIEW_GAP * z;
        let element = div().absolute().left(px(left)).top(px(top)).child(preview(&data, theme, cx));
        // The room includes the card's shadow.
        let bounds = Bounds::new(
            point(px(left - 24.0 * z), px(body_h)),
            size(px(width + 48.0 * z), px(PREVIEW_GAP * z + height + 38.0 * z)),
        );
        self.discord.set_area(bounds);
        Some((element.into_any_element(), bounds))
    }
}

fn preview(data: &Data, theme: &Theme, cx: &App) -> Div {
    let paint = Paint::new(theme.clone(), 1.0);
    let c = &theme.tokens().colors;
    let shadow = Shadow::new(0.0, 10.0, 28.0, c.shadow_popup);
    let card = div()
        .w(paint.px(PREVIEW_WIDTH))
        .h(paint.px(preview_height(data)))
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(paint.px(ROW_GAP))
        .p(paint.px(PREVIEW_PAD))
        .rounded(paint.px(10.0))
        .bg(hsla(c.popup))
        .shadow(vec![theme.ring(c.card_stroke), box_shadow(&shadow, theme.tokens().ui_scale)]);
    if data.threads.is_empty() {
        let key = if data.status == feed::Status::Denied { "widgets.discord.denied" } else { "widgets.discord.empty" };
        return card.justify_center().child(paint.line(zuno_ui::i18n::t(cx, key), 11.0, paint.tertiary()));
    }
    // Text width: the card without its padding, the circle and the gap.
    let width = PREVIEW_WIDTH - 2.0 * PREVIEW_PAD - 28.0 - 10.0;
    card.children(data.threads.iter().take(PEOPLE).enumerate().filter_map(|(i, thread)| {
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
    }))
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

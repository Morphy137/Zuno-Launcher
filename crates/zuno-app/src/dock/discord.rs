//! The dock side of the Discord widget: its well (the mark with the count, the people) and the
//! preview shown while the pointer is on the well or the preview. A click on the well opens Discord.

use zuno_core::tokens::sizes::WELL_HEIGHT;
use zuno_core::{
    discord::{Mention, Thread},
    tokens::sizes,
    widgets::WidgetKind,
};
use zuno_shell::gpui::{
    self, AnyElement, App, Bounds, Context, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px, size,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::t,
    motion::{Row, Transition, animate, child_id, rows, swap},
    theme::hsla,
};

use super::{
    Dock,
    flyout::{self, Card, Kind},
};
use crate::{
    picture::Shape,
    state::Store,
    widgets::kinds::discord::{
        feed::{self, Data},
        pieces::{LiveBadge, People, SeenButton, hover_into, hovered, id_of, key_of},
        ui::{self, Paint},
    },
};

const PAD_LEFT: f32 = sizes::WELL_PAD_COMPACT;
const PAD_RIGHT: f32 = sizes::WELL_PAD_COMPACT;
const TILE: f32 = 24.0;
const GAP: f32 = sizes::WELL_PAD_X;
const AVATAR: f32 = 22.0;
const OVERLAP: f32 = 15.0;
const DOTS: f32 = 12.0;
const DOTS_GAP: f32 = GAP - 4.0;
const PEOPLE: usize = 3;

const PREVIEW_WIDTH: f32 = sizes::preview::NARROW;
const PREVIEW_PAD: f32 = sizes::preview::PAD;
/// Room for every person the well shows, however many wrote.
const PEOPLE_W: f32 = AVATAR + (PEOPLE - 1) as f32 * OVERLAP;
/// The well's one width, whoever wrote.
const WELL_W: f32 = PAD_LEFT + TILE + GAP + PEOPLE_W + DOTS_GAP + DOTS + PAD_RIGHT;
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
            .child(div().absolute().top(paint.px(-5.0)).right(paint.px(-6.0)).child(LiveBadge {
                id: "discord-well-count",
                paint: paint.clone(),
                label: (data.settings.badge && count > 0).then(|| sizes::badge_count(count).to_string()),
                ring: well,
                size: 15.0,
            }));
        let mut threads = data.threads;
        threads.truncate(PEOPLE);
        let people = People { paint: paint.clone(), threads, size: AVATAR, step: OVERLAP, width: PEOPLE_W, ring: well };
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
            .child(people)
            .child(div().ml(paint.px(DOTS_GAP - GAP)).child(paint.icon("dots", DOTS, paint.secondary())))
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
        .child(div().flex_1())
        .child(SeenButton::all("discord-preview-seen", &paint, 20.0, !data.threads.is_empty(), cx))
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
    card.child(Talks { paint, data: data.clone() })
}

/// The conversations of the preview, or why there are none.
#[derive(IntoElement)]
struct Talks {
    paint: Paint,
    data: Data,
}

impl RenderOnce for Talks {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { paint, data } = self;
        let items = data.threads.iter().take(PEOPLE).map(|t| (key_of(t), t.clone())).collect();
        let shown = rows("discord-preview-talks", items, window, cx);
        let empty = animate(
            "discord-preview-empty",
            f32::from(u8::from(data.threads.is_empty())),
            Transition::enter(cx),
            window,
            cx,
        );
        let talks: Vec<_> = shown.into_iter().map(|row| talk(&paint, &data, row, window, cx)).collect();
        let denied = data.status == feed::Status::Denied;
        let line = t(cx, if denied { "widgets.discord.denied" } else { "widgets.discord.empty" });
        let tick = (!denied).then(|| paint.check(13.0, hsla(paint.theme.tokens().colors.success)));
        div().relative().w_full().flex_1().children(talks).when(empty > 0.0, |el| {
            el.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .opacity(empty)
                    .flex()
                    .items_center()
                    .gap(paint.px(6.0))
                    .children(tick)
                    .child(paint.line(line, 11.0, paint.tertiary())),
            )
        })
    }
}

fn talk(paint: &Paint, data: &Data, row: Row<Thread>, window: &mut Window, cx: &mut App) -> AnyElement {
    let thread = row.item;
    let id = id_of("discord-preview", &thread);
    let hover = hovered(&id, window, cx);
    let on = *hover.read(cx) && !row.leaving;
    let away = animate(child_id(&id, "age"), f32::from(u8::from(on)), Transition::hover(cx), window, cx);
    let last = thread.messages.last().map(|m| (m.id, m.at));
    let line = swap(child_id(&id, "last"), last, thread.messages.last().cloned(), window, cx);
    let head = div()
        .flex()
        .items_center()
        .gap(paint.px(6.0))
        .h(paint.px(15.0))
        .w_full()
        .pr(paint.px(44.0))
        .child(paint.line(thread.who.clone(), 11.0, paint.primary()).font_weight(FontWeight::SEMIBOLD))
        .children(paint.place(&thread.place));
    // Text width: the card without its padding, the circle and the gap.
    let width = PREVIEW_WIDTH - 2.0 * PREVIEW_PAD - 28.0 - 10.0;
    let bubble = line.value.map(|message| {
        let text = ui::line_of(data, &message, cx);
        // An image is a quiet line, not a bubble.
        let drawn = if message.image && !data.hidden {
            let row = div().flex().items_center().gap(paint.px(6.0)).h(paint.px(27.0)).opacity(0.6);
            row.child(paint.icon("gallery", 13.0, paint.secondary())).child(paint.text(text, 11.0, paint.secondary()))
        } else {
            paint.bubble(text, 11.0, width, message.mention != Mention::None)
        };
        let shift = if line.leaving { 0.0 } else { (1.0 - line.opacity) * 6.0 };
        div().relative().top(paint.px(shift)).opacity(line.opacity).child(drawn)
    });
    let el = div()
        .id(id.clone())
        .absolute()
        .left_0()
        .right_0()
        .top(paint.px(row.place * (ROW + ROW_GAP)))
        .opacity(row.opacity)
        .flex()
        .items_start()
        .gap(paint.px(10.0))
        .h(paint.px(ROW))
        .child(paint.avatar(&thread.who, 28.0))
        .child(div().flex_1().min_w_0().flex().flex_col().items_start().gap(paint.px(4.0)).child(head).children(bubble))
        .child(
            paint
                .text(ui::age(data.now - thread.latest, cx), 10.0, paint.tertiary())
                .absolute()
                .right_0()
                .top(paint.px(1.0))
                .opacity(1.0 - away),
        )
        .child(div().absolute().right_0().top(paint.px(-2.0)).child(SeenButton::one(
            child_id(&id, "seen"),
            paint,
            &thread,
            18.0,
            on,
            cx,
        )));
    if row.leaving { el.into_any_element() } else { hover_into(el, &hover).into_any_element() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_well_width_and_avatar_slot() {
        assert_eq!(PEOPLE_W, 52.0);
        assert_eq!(WELL_W, 114.0);
    }
}

//! The panel card (also the small desktop card), the desktop card and the folded panel's icon.
//! A click opens Discord (or, without notification access, Windows' page that grants it).

use zuno_core::{
    discord::{Place, Thread, initial, server_color},
    launch,
    widgets::WidgetSize,
};
use zuno_shell::gpui::{
    AnyElement, App, AppContext as _, BoxShadow, Div, ElementId, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Pixels, Point, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, point, prelude::FluentBuilder as _, px, rgb,
};
use zuno_ui::{
    Theme,
    actions::{Activate, CONTEXT, ShowContextMenu},
    components::ScrollArea,
    i18n::{plural, t},
    style::{Feedback as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    feed::{self, Data, Status},
    ui::{self, Paint, blurple, white},
};
use crate::{
    picture::Shape,
    widgets::{CardPlace, MenuAction},
};

/// Large draws the designed card this much bigger.
const LARGE: f32 = 1.2;
/// Conversations of the panel card.
const PANEL_PEOPLE: usize = 4;
/// Newest messages a conversation shows on the desktop card.
const CARD_MESSAGES: usize = 2;
/// Server chips of the desktop header.
const CHIPS: usize = 3;
/// A press that moved farther than this was a drag, not a click.
const SLOP: f32 = 5.0;

pub fn own_card(place: CardPlace, on_menu: MenuAction, window: &mut Window, cx: &mut App) -> AnyElement {
    let data = feed::data(cx);
    match place {
        CardPlace::Panel => {
            let paint = Paint::new(Theme::for_window(window, cx).clone(), 1.0);
            let content = compact(&paint, &data, false, cx);
            shell("discord-panel-card", content, 8.0, false, &paint, &data, on_menu, window, cx)
        }
        CardPlace::Desktop(WidgetSize::Small) => {
            let paint = Paint::new(Theme::for_window(window, cx).clone(), 1.0);
            let content = compact(&paint, &data, true, cx);
            shell("discord-panel-card", content, 8.0, true, &paint, &data, on_menu, window, cx)
        }
        CardPlace::Desktop(size) => {
            let k = if size == WidgetSize::Large { LARGE } else { 1.0 };
            let paint = Paint::new(Theme::for_window(window, cx).clone(), k);
            let content = full(&paint, &data, size, cx);
            shell("discord-card", content, 14.0, true, &paint, &data, on_menu, window, cx)
        }
    }
}

/// The card's surface: click, keyboard and the widget menu.
#[allow(clippy::too_many_arguments)]
fn shell(
    id: &'static str,
    content: Div,
    radius: f32,
    fill_height: bool,
    paint: &Paint,
    data: &Data,
    on_menu: MenuAction,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let key = ElementId::from(id);
    let focus = focus_handle(&key, window, cx);
    let ring = focus_visible(&focus, window);
    let down = window
        .use_keyed_state(ElementId::from(SharedString::from(format!("{id}:down"))), cx, |_, _| None::<Point<Pixels>>);
    let theme = &paint.theme;
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    let denied = data.status == Status::Denied;
    let act = move |cx: &mut App| {
        if denied {
            cx.background_spawn(async {
                if let Err(e) = launch::open_notification_access() {
                    eprintln!("notification access page not opened: {e}");
                }
            })
            .detach();
        } else {
            feed::open(cx);
        }
    };
    let (menu, menu_key) = (on_menu.clone(), on_menu);
    let press = down.clone();
    content
        .id(id)
        .relative()
        .role(Role::Button)
        .aria_label(t(cx, if denied { "widgets.discord.allow" } else { "widgets.discord.open" }))
        .track_focus(&focus)
        .key_context(CONTEXT)
        .when(ring, |el| el.child(focus_ring(theme, theme.px(theme.corners(radius)), 1.0)))
        .w_full()
        .min_w_0()
        .when(fill_height, |el| el.h_full().min_h_0().overflow_hidden())
        .rounded(theme.px(theme.corners(radius)))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .text_color(hsla(c.text_primary))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |e, _, cx| press.update(cx, |p, _| *p = Some(e.position)))
        .on_click(move |_, window, cx| {
            let dragged = down.read(cx).is_some_and(|from| {
                let at = window.mouse_position();
                (at.x - from.x).abs() > px(SLOP) || (at.y - from.y).abs() > px(SLOP)
            });
            if !dragged {
                act(cx);
            }
        })
        .on_action(move |_: &Activate, _, cx| act(cx))
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            menu(e.position, window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| menu_key(window.mouse_position(), window, cx))
        .veiled(id, theme.px(radius), theme)
        .into_any_element()
}

/// The one line said when there is no conversation to draw.
fn status_line(data: &Data, cx: &App) -> SharedString {
    t(
        cx,
        match data.status {
            Status::Loading => "widgets.discord.loading",
            Status::Denied => "widgets.discord.denied",
            Status::Failed => "widgets.discord.failed",
            Status::Ready => "widgets.discord.empty",
        },
    )
}

fn mark(paint: &Paint) -> AnyElement {
    paint.app_icon(28.0, Shape::Rounded(paint.corner(8.0)))
}

fn compact(paint: &Paint, data: &Data, desktop: bool, cx: &App) -> Div {
    let mut row = div().flex().items_center().gap(paint.px(12.0));
    if desktop {
        row = row.h_full().min_h_0().overflow_hidden().px(paint.px(12.0)).py(paint.px(8.0));
    } else {
        row = row.p(paint.px(12.0)).min_h(paint.px(56.0));
    }
    if data.threads.is_empty() {
        let status = if desktop {
            paint.line(status_line(data, cx), 11.0, paint.tertiary()).flex_1()
        } else {
            paint.text(status_line(data, cx), 11.0, paint.tertiary()).whitespace_normal().min_w_0()
        };
        row = row.child(status);
        if !desktop {
            row = row.child(div().flex_1());
        }
    } else {
        for thread in data.threads.iter().take(PANEL_PEOPLE) {
            let badge = ui::thread_badge(paint, thread, paint.card(), 18.0);
            row = row.child(
                div()
                    .relative()
                    .flex_none()
                    .child(paint.avatar(&thread.who, 32.0))
                    .child(badge.absolute().right(paint.px(-6.0)).bottom(paint.px(-4.0))),
            );
        }
        row = row.child(div().flex_1());
    }
    row.child(mark(paint))
}

fn full(paint: &Paint, data: &Data, size: WidgetSize, cx: &App) -> Div {
    let body = if data.threads.is_empty() {
        div()
            .w_full()
            .flex_1()
            .min_h_0()
            .p(paint.px(16.0))
            .flex()
            .items_center()
            .justify_center()
            .child(paint.text(status_line(data, cx), 12.0, paint.tertiary()).whitespace_normal().text_center())
            .into_any_element()
    } else {
        // The bubble fits beside the 32 px circle inside the padding.
        let width = size.width_for(zuno_core::widgets::WidgetKind::Discord)
            / if size == WidgetSize::Large { LARGE } else { 1.0 }
            - 32.0
            - 42.0;
        let items = data.threads.iter().enumerate().map(|(i, thread)| conversation(paint, data, thread, i, width, cx));
        ScrollArea::new("discord-desktop-scroll")
            .flex_1()
            .min_h_0()
            .mr(paint.theme.px(2.0))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .pl(paint.px(16.0))
                    .pr(paint.px(14.0))
                    .py(paint.px(16.0))
                    .flex()
                    .flex_col()
                    .gap(paint.px(14.0))
                    .children(items),
            )
            .into_any_element()
    };
    div().h_full().min_h_0().overflow_hidden().flex().flex_col().child(header(paint, data)).child(body)
}

fn header(paint: &Paint, data: &Data) -> Div {
    let mut servers: Vec<(&str, bool)> = Vec::new();
    for thread in &data.threads {
        let Place::Channel { server, .. } = &thread.place else { continue };
        if server.is_empty() {
            continue;
        }
        match servers.iter_mut().find(|(name, _)| name == server) {
            Some(entry) => entry.1 |= thread.mentioned(),
            None => servers.push((server, thread.mentioned())),
        }
    }
    let ring: Hsla = rgb(0x6973F3).into();
    let chips = servers.into_iter().take(CHIPS).map(|(server, mentioned)| {
        div()
            .relative()
            .flex_none()
            .child(
                div()
                    .size(paint.px(30.0))
                    .rounded(paint.px(9.0))
                    .bg(rgb(server_color(server)))
                    .border_2()
                    .border_color(Hsla { a: 0.3, ..white() })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(paint.text(initial(server), 13.0, white()).font_weight(FontWeight::BOLD)),
            )
            .when(mentioned, |el| {
                el.child(paint.badge("@", ui::red(), ring, 17.0).absolute().top(paint.px(-6.0)).right(paint.px(-6.0)))
            })
    });
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(paint.px(6.0))
        .h(paint.px(64.0))
        .px(paint.px(16.0))
        .rounded_t(paint.theme.px(14.0))
        .bg(ui::blurple_gradient())
        .child(paint.icon("discord", 26.0, white()))
        .child(div().flex_1())
        .children(chips)
}

fn conversation(paint: &Paint, data: &Data, thread: &Thread, index: usize, width: f32, cx: &App) -> Div {
    let avatar = paint.avatar(&thread.who, 32.0);
    let name = paint.line(thread.who.clone(), 12.0, paint.primary()).font_weight(paint.theme.semibold());
    // A conversation that is only images is one quiet line.
    if thread.messages.iter().all(|m| m.image) && !data.hidden {
        return div()
            .flex()
            .items_center()
            .gap(paint.px(10.0))
            .opacity(0.55)
            .child(avatar)
            .child(name.flex_none())
            .child(paint.line(t(cx, "widgets.discord.sentImage"), 11.0, paint.secondary()).flex_1())
            .child(paint.icon("gallery", 14.0, paint.secondary()));
    }
    let skip = thread.messages.len().saturating_sub(CARD_MESSAGES);
    let bubbles = thread.messages.iter().skip(skip).enumerate().map(|(i, message)| {
        let id = SharedString::from(format!("discord-bubble:{index}:{i}"));
        paint.bubble(id, ui::line_of(data, message, cx), 12.0, width, 3, data.settings.blur_until_hover)
    });
    let head = div().flex().items_center().gap(paint.px(8.0)).child(name).children(paint.place(&thread.place, true));
    div().flex().items_start().gap(paint.px(10.0)).child(avatar).child(
        div().flex_1().min_w_0().flex().flex_col().items_start().gap(paint.px(4.0)).child(head).children(bubbles),
    )
}

/// The folded panel's icon: the Discord mark with the count of conversations.
pub fn rail(cx: &App) -> AnyElement {
    let paint = Paint::of(cx);
    let data = feed::data(cx);
    let c = &paint.theme.tokens().colors;
    let glow = BoxShadow {
        color: Hsla { a: 0.35, ..blurple() },
        offset: point(px(0.0), paint.px(3.0)),
        blur_radius: paint.px(8.0),
        spread_radius: px(0.0),
        inset: false,
    };
    let count = data.count();
    div()
        .relative()
        .flex_none()
        .size(paint.px(42.0))
        .rounded_full()
        .shadow(vec![glow])
        .child(paint.app_icon(42.0, Shape::Circle))
        .when(data.settings.badge && count > 0, |el| {
            el.child(
                paint
                    .badge(count.to_string(), ui::red(), hsla(c.panel), 18.0)
                    .absolute()
                    .top(paint.px(-4.0))
                    .right(paint.px(-4.0)),
            )
        })
        .into_any_element()
}

/// The rail's tooltip.
pub fn hint(cx: &App) -> SharedString {
    let data = feed::data(cx);
    match data.count() {
        0 => status_line(&data, cx),
        n => plural(cx, "widgets.discord.conversations", n as u64, &[]),
    }
}

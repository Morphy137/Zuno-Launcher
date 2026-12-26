//! The panel card at its three heights, the desktop cards and the folded panel's icon.
//! A click opens Discord (or, without notification access, Windows' page that grants it).

use zuno_core::{
    discord::{Place, Thread},
    launch,
    tokens::sizes,
    widgets::{WidgetKind, WidgetSize},
};
use zuno_shell::gpui::{
    AnyElement, App, AppContext as _, BoxShadow, Div, ElementId, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Pixels, Point, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, point, prelude::FluentBuilder as _, px, rgb,
};
use zuno_ui::{
    Theme,
    actions::{Activate, CONTEXT, ShowContextMenu},
    components::{ScrollArea, Tooltip, soft_end},
    i18n::{plural, t},
    motion::{Swap, Transition, animate, child_id, rows, swap},
    style::{Feedback as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    feed::{self, Data, Status},
    list,
    pieces::{LiveBadge, People, SeenButton, hover_into, hovered, id_of, key_of},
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
/// Server chips of the desktop header.
const CHIPS: usize = 3;
/// A press that moved farther than this was a drag, not a click.
const SLOP: f32 = 5.0;

pub fn own_card(place: CardPlace, on_menu: MenuAction, window: &mut Window, cx: &mut App) -> AnyElement {
    let data = feed::data(cx);
    match place {
        CardPlace::Panel(size) => {
            let paint = Paint::new(Theme::for_window(window, cx).clone(), 1.0);
            let content = match size {
                WidgetSize::Small => small(&paint, &data, window, cx),
                size => tall(&paint, &data, size, window, cx),
            };
            shell("discord-panel-card", content, 8.0, &paint, &data, on_menu, window, cx)
        }
        CardPlace::Desktop(WidgetSize::Small) => {
            let paint = Paint::new(Theme::for_window(window, cx).clone(), 1.0);
            let content = compact(&paint, &data, window, cx);
            shell("discord-small-card", content, 8.0, &paint, &data, on_menu, window, cx)
        }
        CardPlace::Desktop(size) => {
            let k = if size == WidgetSize::Large { LARGE } else { 1.0 };
            let paint = Paint::new(Theme::for_window(window, cx).clone(), k);
            let content = full(&paint, &data, size, window, cx);
            shell("discord-card", content, 14.0, &paint, &data, on_menu, window, cx)
        }
    }
}

/// The card's surface: click, keyboard and the widget menu.
#[allow(clippy::too_many_arguments)]
fn shell(
    id: &'static str,
    content: Div,
    radius: f32,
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
        .h_full()
        .min_h_0()
        .overflow_hidden()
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
fn status_line(status: Status, cx: &App) -> SharedString {
    t(
        cx,
        match status {
            Status::Loading => "widgets.discord.loading",
            Status::Denied => "widgets.discord.denied",
            Status::Failed => "widgets.discord.failed",
            Status::Ready => "widgets.discord.empty",
        },
    )
}

/// The conversations while there are some, else why there are none. Kept whole while one state
/// fades into the other.
type Body = Option<Vec<Thread>>;

fn body_of(data: &Data, window: &mut Window, cx: &mut App) -> Swap<(Body, Status)> {
    let body = (!data.threads.is_empty()).then(|| data.threads.clone());
    swap("discord-body", (body.is_some(), data.status), (body, data.status), window, cx)
}

/// The mark of a state without messages: a tick when all is read, a warning when nothing can be.
fn state_disc(paint: &Paint, status: Status, size: f32) -> Div {
    let (color, tick) = match status {
        Status::Ready => (hsla(paint.theme.tokens().colors.success), true),
        Status::Loading => (paint.tertiary(), false),
        Status::Denied | Status::Failed => (ui::amber(), false),
    };
    let badge = size * 0.36;
    let sign = if tick {
        paint.check(badge * 0.62, white())
    } else if status == Status::Loading {
        paint.icon("dots", badge * 0.6, white())
    } else {
        paint.text("!", badge * 0.62, white()).font_weight(FontWeight::BOLD).into_any_element()
    };
    div()
        .relative()
        .flex_none()
        .size(paint.px(size))
        .rounded_full()
        .bg(blurple())
        .flex()
        .items_center()
        .justify_center()
        .child(paint.icon("discord", size * 0.54, white()))
        .child(
            div()
                .absolute()
                .right(paint.px(size * -0.03))
                .bottom(paint.px(size * -0.03))
                .size(paint.px(badge))
                .rounded_full()
                .border(paint.px((size * 0.03).max(1.5)))
                .border_color(paint.card())
                .bg(color)
                .flex()
                .items_center()
                .justify_center()
                .child(sign),
        )
}

/// The Discord icon with the number of conversations on its corner.
fn mark(paint: &Paint, data: &Data, size: f32) -> Div {
    let count = data.count();
    let label = (data.settings.badge && count > 0).then(|| sizes::badge_count(count).to_string());
    div().relative().flex_none().child(paint.app_icon(size, Shape::Rounded(paint.corner(size * 0.28)))).child(
        div().absolute().top(paint.px(-6.0)).right(paint.px(-6.0)).child(LiveBadge {
            id: "discord-compact-count",
            paint: paint.clone(),
            label,
            ring: paint.card(),
            size: 17.0,
        }),
    )
}

/// The small desktop card: who wrote, side by side.
fn compact(paint: &Paint, data: &Data, window: &mut Window, cx: &mut App) -> Div {
    let hover = hovered(&"discord-compact".into(), window, cx);
    let on = *hover.read(cx);
    let body = body_of(data, window, cx);
    let content = match &body.value {
        (Some(threads), _) => people(paint, threads, 32.0, 40.0, false, window, cx).into_any_element(),
        (None, status) => {
            let line = status_line(*status, cx);
            let text = paint.text(line, 11.0, paint.secondary()).whitespace_normal().line_clamp(2).min_w_0();
            div()
                .flex()
                .items_center()
                .gap(paint.px(10.0))
                .child(state_disc(paint, *status, 32.0))
                .child(text)
                .into_any_element()
        }
    };
    let some = !data.threads.is_empty();
    let row = div()
        .id("discord-compact")
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .items_center()
        .gap(paint.px(6.0))
        .px(paint.px(12.0))
        .child(div().flex_1().min_w_0().opacity(body.opacity).child(content))
        .child(SeenButton::all("discord-compact-seen", paint, 24.0, on && some, cx))
        .child(mark(paint, data, 28.0).ml(paint.px(4.0)));
    div().child(hover_into(row, &hover))
}

/// Margin and content width of the panel card (design px).
const PAD: f32 = 12.0;
const INNER: f32 = 215.0;

/// The panel's Small card: the people who wrote, or what the only one said.
fn small(paint: &Paint, data: &Data, window: &mut Window, cx: &mut App) -> Div {
    const ICON: f32 = 34.0;
    const ROOM: f32 = INNER - ICON - 14.0;
    let hover = hovered(&"discord-small".into(), window, cx);
    let on = *hover.read(cx);
    let body = body_of(data, window, cx);
    let content = match &body.value {
        (None, status) => {
            return div().p(paint.px(PAD)).opacity(body.opacity).child(blank_row(paint, *status, cx));
        }
        (Some(threads), _) if threads.len() == 1 => {
            list::fitted(paint, data, threads, (ROOM, 60.0), window, cx).into_any_element()
        }
        (Some(threads), _) => {
            let step = (ROOM / threads.len().min(PANEL_PEOPLE) as f32).min(58.0);
            people(paint, threads, 40.0, step, true, window, cx).into_any_element()
        }
    };
    let several = data.count() > 1;
    let seen = SeenButton::all("discord-small-seen", paint, 20.0, on && several, cx);
    let row = div()
        .id("discord-small")
        .size_full()
        .flex()
        .items_center()
        .justify_between()
        .p(paint.px(PAD))
        .child(div().flex_none().w(paint.px(ROOM)).opacity(body.opacity).child(content))
        .child(
            mark(paint, data, ICON).child(div().absolute().right(paint.px(-6.0)).bottom(paint.px(-6.0)).child(seen)),
        );
    div().child(hover_into(row, &hover))
}

/// Why there is no conversation, beside its mark.
fn blank_row(paint: &Paint, status: Status, cx: &App) -> Div {
    let line = if status == Status::Denied { t(cx, "widgets.discord.deniedShort") } else { status_line(status, cx) };
    let text = paint.text(line, 11.0, paint.secondary()).whitespace_normal().line_clamp(2);
    div().size_full().flex().items_center().gap(paint.px(12.0)).child(state_disc(paint, status, 46.0)).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_start()
            .gap(paint.px(6.0))
            .child(text)
            .children(pill(paint, status, true, cx)),
    )
}

/// What a click on the card does, said on it when there is nothing else to read.
fn pill(paint: &Paint, status: Status, short: bool, cx: &App) -> Option<Div> {
    let (key, fill, ink) = match status {
        Status::Loading => return None,
        Status::Denied if short => ("widgets.discord.allowShort", blurple(), white()),
        Status::Denied => ("widgets.discord.allow", blurple(), white()),
        Status::Ready | Status::Failed => ("widgets.discord.open", paint.ink(0.07), paint.primary()),
    };
    Some(
        div()
            .flex_none()
            .px(paint.px(12.0))
            .py(paint.px(4.0))
            .rounded_full()
            .bg(fill)
            .child(paint.text(t(cx, key), 11.0, ink).font_weight(FontWeight::MEDIUM)),
    )
}

/// The panel's Medium and Large cards: Discord's band over the conversations that fit; the rest
/// wait in the band.
fn tall(paint: &Paint, data: &Data, size: WidgetSize, window: &mut Window, cx: &mut App) -> Div {
    let large = size == WidgetSize::Large;
    let body = body_of(data, window, cx);
    let threads = match &body.value {
        (Some(threads), _) => threads,
        (None, status) => {
            let disc = if large { 84.0 } else { 54.0 };
            return div().opacity(body.opacity).child(blank(paint, *status, disc, cx));
        }
    };
    let band = if large { 0.78 } else { 0.68 };
    let room = size.panel_height() - 60.0 * band - 2.0 * PAD;
    let shown = threads.len().min(list::fitting(room));
    let (listed, rest) = threads.split_at(shown);
    let content = if large && threads.len() == 1 {
        // A few words are drawn larger.
        let few = matches!(&threads[0].messages[..], [only] if only.text.chars().count() < 40);
        let k = animate("discord-panel-alone", if few { 1.2 } else { 1.0 }, Transition::data(cx), window, cx);
        let paint = Paint::new(paint.theme.clone(), k);
        list::alone(&paint, data, &threads[0], (INNER / k, room / k), window, cx)
    } else {
        // Few conversations are drawn larger, unless that would cut what they say.
        let k = [1.3, 1.15].into_iter().find(|k| list::roomy(room / k, shown)).unwrap_or(1.0);
        let k = animate("discord-panel-scale", k, Transition::data(cx), window, cx);
        let paint = Paint::new(paint.theme.clone(), k);
        list::fitted(&paint, data, listed, (INNER / k, room / k), window, cx).into_any_element()
    };
    let top = Paint::new(paint.theme.clone(), band);
    div()
        .flex()
        .flex_col()
        .opacity(body.opacity)
        .child(header(&top, data, rest, 8.0, window, cx))
        .child(div().flex_1().min_h_0().p(paint.px(PAD)).child(content))
}

/// Up to [`PANEL_PEOPLE`] circles that come, go and change place, `named` with their names under
/// them.
fn people(
    paint: &Paint,
    threads: &[Thread],
    size: f32,
    step: f32,
    named: bool,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let items = threads.iter().take(PANEL_PEOPLE).map(|t| (key_of(t), t.clone())).collect();
    let shown = rows("discord-compact-people", items, window, cx);
    let step = animate("discord-compact-step", step, Transition::data(cx), window, cx);
    let slot = if named { step } else { size };
    let height = if named { size + 19.0 } else { size };
    let people: Vec<AnyElement> = shown
        .into_iter()
        .map(|row| {
            let thread = row.item;
            let id = id_of("discord-person", &thread);
            let hover = hovered(&id, window, cx);
            let on = *hover.read(cx) && !row.leaving;
            let place = match &thread.place {
                Place::Direct => String::new(),
                Place::Group(name) => format!(" · {name}"),
                Place::Channel { channel, .. } => format!(" · #{channel}"),
            };
            let seen = SeenButton::one(child_id(&id, "seen"), paint, &thread, 17.0, on, cx);
            let circle = div()
                .relative()
                .flex_none()
                .size(paint.px(size))
                .child(paint.avatar(&thread.who, size))
                .child(
                    ui::thread_badge(paint, &thread, paint.card(), 17.0)
                        .absolute()
                        .right(paint.px(-5.0))
                        .bottom(paint.px(-4.0)),
                )
                .child(div().absolute().right(paint.px(-5.0)).top(paint.px(-5.0)).child(seen));
            let name = named.then(|| {
                let color = if thread.mentioned() { paint.primary() } else { paint.secondary() };
                paint.line(thread.who.clone(), 10.0, color).max_w(paint.px(step - 4.0)).mt(paint.px(5.0))
            });
            let el = div()
                .id(id)
                .absolute()
                .left(paint.px(row.place * step))
                .top(paint.px((1.0 - row.opacity) * 6.0))
                .opacity(row.opacity)
                .w(paint.px(slot))
                .h(paint.px(height))
                .flex()
                .flex_col()
                .items_center()
                .child(circle)
                .children(name)
                .tooltip(Tooltip::text(format!("{}{place}", thread.who)));
            if row.leaving { el.into_any_element() } else { hover_into(el, &hover).into_any_element() }
        })
        .collect();
    div().relative().h(paint.px(height)).children(people)
}

fn full(paint: &Paint, data: &Data, size: WidgetSize, window: &mut Window, cx: &mut App) -> Div {
    const PAD: f32 = 18.0;
    let body = body_of(data, window, cx);
    let content = match &body.value {
        (None, status) => blank(paint, *status, 88.0, cx).into_any_element(),
        (Some(threads), _) => {
            let k = if size == WidgetSize::Large { LARGE } else { 1.0 };
            let width = size.width_for(WidgetKind::Discord) / k - 2.0 * PAD;
            let list = list::draw(paint, data, threads, width, window, cx);
            ScrollArea::new("discord-desktop-scroll")
                .size_full()
                .child(div().w_full().px(paint.px(PAD)).pt(paint.px(16.0)).pb(paint.px(24.0)).child(list))
                .into_any_element()
        }
    };
    let body = div().relative().w_full().flex_1().min_h_0().opacity(body.opacity).child(content).when(
        body.value.0.is_some(),
        |el| {
            el.child(
                soft_end(&paint.theme, 24.0 * paint.scale(), 1.0).rounded_b(paint.theme.px(paint.theme.corners(14.0))),
            )
        },
    );
    div()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(header(paint, data, &[], 14.0, window, cx))
        .child(body)
}

/// Nothing to read, or no way to read it; the whole card is the button its pill names.
fn blank(paint: &Paint, status: Status, disc: f32, cx: &App) -> Div {
    let text = if disc > 80.0 { 13.0 } else { 12.0 };
    div()
        .size_full()
        .p(paint.px(disc * 0.27))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(paint.px(disc * 0.18))
        .child(state_disc(paint, status, disc))
        .child(paint.text(status_line(status, cx), text, paint.secondary()).whitespace_normal().text_center())
        .children(pill(paint, status, false, cx))
}

/// Discord's band: the count, the people of `rest` and the servers.
fn header(paint: &Paint, data: &Data, rest: &[Thread], radius: f32, window: &mut Window, cx: &mut App) -> Div {
    const FACE: (f32, f32) = (30.0, 21.0);
    const CHIP: f32 = 30.0;
    const STEP: f32 = 38.0;
    let mut servers: Vec<(String, bool)> = Vec::new();
    for thread in &data.threads {
        let Place::Channel { server, .. } = &thread.place else { continue };
        if server.is_empty() {
            continue;
        }
        match servers.iter_mut().find(|(name, _)| name == server) {
            Some(entry) => entry.1 |= thread.mentioned(),
            None => servers.push((server.clone(), thread.mentioned())),
        }
    }
    servers.truncate(CHIPS);
    let ring: Hsla = rgb(0x6973F3).into();
    let items = servers.into_iter().map(|s| (s.0.clone(), s)).collect();
    // Laid from the right, so the first server keeps its place when others come.
    let chips = rows("discord-servers", items, window, cx).into_iter().map(|row| {
        let (server, mentioned) = row.item;
        paint
            .server_tile(&server, CHIP, 9.0)
            .border_2()
            .border_color(white().opacity(0.3))
            .absolute()
            .top_0()
            .right(paint.px(row.place * STEP))
            .opacity(row.opacity)
            .when(mentioned, |el| {
                el.child(paint.badge("@", ui::red(), ring, 17.0).absolute().top(paint.px(-8.0)).right(paint.px(-8.0)))
            })
    });
    let rest: Vec<Thread> = rest.iter().take(3).cloned().collect();
    let rest = (!rest.is_empty()).then(|| People {
        paint: paint.clone(),
        size: FACE.0,
        step: FACE.1,
        width: FACE.0 + FACE.1 * (rest.len() - 1) as f32,
        ring,
        threads: rest,
    });
    let count = data.count();
    let some = count > 0;
    let mark = div().relative().flex_none().child(paint.icon("discord", 30.0, white())).child(
        div().absolute().top(paint.px(-7.0)).right(paint.px(-11.0)).child(LiveBadge {
            id: "discord-header-count",
            paint: paint.clone(),
            label: some.then(|| sizes::badge_count(count).to_string()),
            ring,
            size: 19.0,
        }),
    );
    div()
        .flex_none()
        .relative()
        .overflow_hidden()
        .flex()
        .items_center()
        .gap(paint.px(12.0))
        .h(paint.px(60.0))
        .px(paint.px(18.0))
        .rounded_t(paint.theme.px(paint.theme.corners(radius)))
        .bg(ui::blurple_gradient())
        // A large faint mark fills the band.
        .child(div().absolute().left(paint.px(66.0)).top(paint.px(-26.0)).child(paint.icon(
            "discord",
            120.0,
            white().opacity(0.09),
        )))
        .child(mark)
        .child(div().flex_1().min_w_0().pl(paint.px(8.0)).children(rest))
        .child(div().relative().flex_none().w(paint.px(CHIP + STEP * 2.0)).h(paint.px(CHIP)).children(chips))
        .child(SeenButton::all("discord-seen-all", paint, 28.0, some, cx).on_color())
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
    let badge = LiveBadge {
        id: "discord-rail-count",
        paint: paint.clone(),
        label: (data.settings.badge && count > 0).then(|| sizes::badge_count(count).to_string()),
        ring: hsla(c.panel),
        size: 18.0,
    };
    div()
        .relative()
        .flex_none()
        .size(paint.px(42.0))
        .rounded_full()
        .shadow(vec![glow])
        .child(paint.app_icon(42.0, Shape::Circle))
        .child(div().absolute().top(paint.px(-4.0)).right(paint.px(-4.0)).child(badge))
        .into_any_element()
}

/// The rail's tooltip.
pub fn hint(cx: &App) -> SharedString {
    let data = feed::data(cx);
    match data.count() {
        0 => status_line(data.status, cx),
        n => plural(cx, "widgets.discord.conversations", n as u64, &[]),
    }
}

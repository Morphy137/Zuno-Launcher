//! The conversations of the desktop card and of the panel's: each conversation is a circle with what its person wrote last. A new
//! message enters under the older ones, its conversation rises to the top, and what is seen or too
//! old fades out while the rest closes the gap. Every height is computed before drawing, so
//! nothing jumps.

use zuno_core::discord::{Mention, Message, Place, Thread};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, TextRun, Window, div, linear_color_stop, linear_gradient, prelude::FluentBuilder as _,
    rgb,
};
use zuno_ui::{
    components::Glyph,
    motion::{Row, Transition, animate, animate_from, child_id, rows},
    style::Numeric as _,
};

use super::{
    feed::Data,
    pieces::{SeenButton, hover_into, hovered, id_of, key_of},
    ui::{self, Paint, blurple, white},
};

/// Newest messages a conversation shows.
const MESSAGES: usize = 2;
const LINES: usize = 3;
const TEXT: f32 = 12.0;
const LINE: f32 = 17.0;

const AVATAR: f32 = 36.0;
/// Left of the names and bubbles.
const INDENT: f32 = AVATAR + 11.0;
const HEAD: f32 = 18.0;
const GAP: f32 = 4.0;
const BETWEEN: f32 = 16.0;
const PAD: (f32, f32) = (10.0, 6.0);
const PHOTO: (f32, f32) = (76.0, 44.0);
const SEEN: f32 = 20.0;

/// A message laid out.
#[derive(Clone)]
struct Bubble {
    text: SharedString,
    photo: bool,
    withheld: bool,
    mention: bool,
    width: f32,
    height: f32,
    lines: usize,
}

#[derive(Clone)]
struct Talk {
    thread: Thread,
    bubbles: Vec<((u32, i64), Bubble)>,
    height: f32,
}

/// `text` as it wraps in `width` px: its widest line and its lines.
fn measure(paint: &Paint, text: &SharedString, width: f32, most: usize, window: &Window) -> (f32, usize) {
    let run = TextRun {
        len: text.len(),
        font: paint.theme.numeric_font(FontWeight::NORMAL, true),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let scale = f32::from(paint.px(1.0));
    let shaped = window.text_system().shape_text(text.clone(), paint.px(TEXT), &[run], Some(paint.px(width)), None);
    let Ok(lines) = shaped else { return (width, most) };
    let count = lines.iter().map(|l| l.wrap_boundaries().len() + 1).sum::<usize>();
    let widest = lines.iter().map(|l| f32::from(l.width())).fold(0.0, f32::max) / scale;
    // Wrapped lines end before the edge; a hair more room keeps the last word where it was measured.
    (if count > lines.len() { width } else { (widest + 1.0).min(width) }, count.clamp(1, most))
}

fn bubble_of(
    paint: &Paint,
    data: &Data,
    message: &Message,
    width: f32,
    most: usize,
    window: &Window,
    cx: &App,
) -> Bubble {
    // A picture needs more than one line's height.
    let photo = message.image && !data.hidden && most > 1;
    let text = ui::line_of(data, message, cx);
    let mention = message.mention != Mention::None;
    let (width, height, lines) = if photo {
        (PHOTO.0, PHOTO.1, 1)
    } else {
        // The lock of a withheld message takes the first of its line.
        let lock = if data.hidden { 18.0 } else { 0.0 };
        let (w, lines) = measure(paint, &text, width - 2.0 * PAD.0 - lock, most, window);
        (w + lock + 2.0 * PAD.0, lines as f32 * LINE + 2.0 * PAD.1, lines)
    };
    Bubble { text, photo, withheld: data.hidden, mention, width, height, lines }
}

/// `thread` with its newest `messages`, each of `lines` lines at most, in `room` px.
#[allow(clippy::too_many_arguments)]
fn talk_of(
    paint: &Paint,
    data: &Data,
    thread: &Thread,
    room: f32,
    messages: usize,
    lines: usize,
    window: &Window,
    cx: &App,
) -> Talk {
    let skip = thread.messages.len().saturating_sub(messages);
    let bubbles: Vec<_> = thread.messages[skip..]
        .iter()
        .map(|m| ((m.id, m.at), bubble_of(paint, data, m, room, lines, window, cx)))
        .collect();
    let height = HEAD + bubbles.iter().map(|(_, b)| GAP + b.height).sum::<f32>();
    Talk { thread: thread.clone(), bubbles, height: height.max(AVATAR) }
}

/// Every conversation, for a card whose content is `width` wide; it grows as tall as they are.
pub fn draw(paint: &Paint, data: &Data, threads: &[Thread], width: f32, window: &mut Window, cx: &mut App) -> Div {
    let talks = threads
        .iter()
        .map(|thread| talk_of(paint, data, thread, width - INDENT, MESSAGES, LINES, window, cx))
        .collect();
    lay(paint, data, talks, BETWEEN, width, window, cx)
}

/// The least a conversation takes: its head over one line.
const LEAST: f32 = HEAD + GAP + LINE + 2.0 * PAD.1;

/// The least space between two of them on the panel.
const CLOSE: f32 = 10.0;

/// How many conversations fit in `room` px.
pub fn fitting(room: f32) -> usize {
    ((room + CLOSE) / (LEAST + CLOSE)).floor().max(1.0) as usize
}

/// Whether `count` conversations leave room for a longer message in `room` px.
pub fn roomy(room: f32, count: usize) -> bool {
    fitting(room - LINE) >= count
}

/// The conversations in exactly `room` px: a line each, then as many more lines and messages as
/// there is room for, the newest first, and what is left between them.
pub fn fitted(
    paint: &Paint,
    data: &Data,
    threads: &[Thread],
    (width, room): (f32, f32),
    window: &mut Window,
    cx: &mut App,
) -> Div {
    const RICHER: [(usize, usize); 4] = [(1, 2), (1, 3), (2, 2), (2, 3)];
    let inner = width - INDENT;
    let mut talks: Vec<_> =
        threads.iter().map(|thread| talk_of(paint, data, thread, inner, 1, 1, window, cx)).collect();
    let gaps = CLOSE * talks.len().saturating_sub(1) as f32;
    let mut left = room - gaps - talks.iter().map(|t| t.height).sum::<f32>();
    for (messages, lines) in RICHER {
        for (talk, thread) in talks.iter_mut().zip(threads) {
            let richer = talk_of(paint, data, thread, inner, messages, lines, window, cx);
            let more = richer.height - talk.height;
            if more > 0.0 && more <= left {
                left -= more;
                *talk = richer;
            }
        }
    }
    let count = talks.len() as f32;
    let between = CLOSE + (left / count).clamp(0.0, 2.0 * CLOSE);
    let used = room - left + (between - CLOSE) * (count - 1.0);
    let list = lay(paint, data, talks, between, width, window, cx);
    let top = animate("discord-talks-start", ((room - used) / 2.0).max(0.0), Transition::data(cx), window, cx);
    div().w(paint.px(width)).h(paint.px(room)).child(list.mt(paint.px(top)))
}

fn lay(
    paint: &Paint,
    data: &Data,
    talks: Vec<Talk>,
    between: f32,
    width: f32,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let talks: Vec<_> = talks.into_iter().map(|talk| (key_of(&talk.thread), talk)).collect();
    let mut tops = Vec::with_capacity(talks.len());
    let mut total = 0.0;
    for (key, talk) in &talks {
        if !tops.is_empty() {
            total += between;
        }
        tops.push((key.clone(), total));
        total += talk.height;
    }
    let mut placed: Vec<_> = rows("discord-talks", talks, window, cx)
        .into_iter()
        .map(|row| {
            let id = id_of("discord-talk", &row.item.thread);
            let key = key_of(&row.item.thread);
            // One that left stays where it was while it fades.
            let state = window.use_keyed_state(child_id(&id, "goal"), cx, |_, _| None::<f32>);
            let goal = match tops.iter().find(|(k, _)| *k == key) {
                Some((_, top)) => {
                    state.update(cx, |s, _| *s = Some(*top));
                    *top
                }
                None => state.read(cx).unwrap_or(0.0),
            };
            let entering = if row.opacity < 1.0 && !row.leaving { goal - 10.0 } else { goal };
            let top = animate_from(child_id(&id, "top"), entering, goal, Transition::data(cx), window, cx);
            (id, row, top, goal)
        })
        .collect();
    // What rises passes over what makes room for it.
    placed.sort_by(|a, b| (a.2 - a.3).total_cmp(&(b.2 - b.3)));
    let boxes: Vec<_> =
        placed.iter().filter(|p| !p.1.leaving).map(|(_, row, top, goal)| (*top, row.item.height, *goal)).collect();
    let height = animate("discord-talks-height", total, Transition::data(cx), window, cx);
    let items: Vec<_> = placed
        .into_iter()
        .map(|(id, row, top, goal)| {
            let bottom = top + row.item.height;
            let covers = !row.leaving && boxes.iter().any(|(t, h, g)| *g > goal && *t < bottom && t + h > top);
            talk(paint, data, id, row, top, covers, width, window, cx)
        })
        .collect();
    div().relative().w(paint.px(width)).h(paint.px(height)).children(items)
}

#[allow(clippy::too_many_arguments)]
fn talk(
    paint: &Paint,
    data: &Data,
    id: ElementId,
    row: Row<Talk>,
    top: f32,
    covers: bool,
    width: f32,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Talk { thread, bubbles, height } = row.item;
    let hover = hovered(&id, window, cx);
    let on = *hover.read(cx) && !row.leaving;
    let wash = animate(child_id(&id, "wash"), f32::from(u8::from(on)), Transition::hover(cx), window, cx);

    let mut goal = HEAD;
    let tops: Vec<_> = bubbles
        .iter()
        .map(|(key, bubble)| {
            let top = goal + GAP;
            goal = top + bubble.height;
            (*key, top)
        })
        .collect();
    let drawn: Vec<_> =
        rows(child_id(&id, "bubbles"), bubbles.into_iter().map(|(k, b)| (k, (k, b))).collect(), window, cx)
            .into_iter()
            .map(|b| {
                let (key, bubble) = b.item;
                let name = ElementId::from(SharedString::from(format!("{id}:{}:{}", key.0, key.1)));
                let goal = tops.iter().find(|(k, _)| *k == key).map_or(HEAD, |(_, top)| *top);
                let entering = if b.opacity < 1.0 && !b.leaving { goal + 14.0 } else { goal };
                let top = animate_from(child_id(&name, "top"), entering, goal, Transition::data(cx), window, cx);
                let covered = data.settings.blur_until_hover && !on;
                let cover =
                    animate(child_id(&name, "cover"), f32::from(u8::from(covered)), Transition::hover(cx), window, cx);
                message(paint, bubble, cover).absolute().left(paint.px(INDENT)).top(paint.px(top)).opacity(b.opacity)
            })
            .collect();

    // The age gives its corner to the button.
    let age = paint
        .text(ui::age(data.now - thread.latest, cx), 10.0, paint.tertiary())
        .numeric()
        .absolute()
        .right_0()
        .top(paint.px(2.0))
        .opacity(1.0 - wash);
    let seen = SeenButton::one(child_id(&id, "seen"), paint, &thread, SEEN, on, cx);
    let head = div()
        .absolute()
        .left(paint.px(INDENT))
        .right(paint.px(44.0))
        .top_0()
        .h(paint.px(HEAD))
        .flex()
        .items_center()
        .gap(paint.px(6.0))
        .child(paint.line(thread.who.clone(), 12.5, paint.primary()).font_weight(paint.theme.semibold()))
        .children(place(paint, &thread.place));
    let el = div()
        .id(id)
        .absolute()
        .left_0()
        .top(paint.px(top))
        .w(paint.px(width))
        .h(paint.px(height))
        .opacity(row.opacity)
        .child(
            div()
                .absolute()
                .left(paint.px(-8.0))
                .right(paint.px(-8.0))
                .top(paint.px(-6.0))
                .bottom(paint.px(-6.0))
                .rounded(paint.corner(10.0))
                // On its way up it hides what it passes.
                .when(covers, |el| el.bg(paint.card()))
                .child(div().size_full().rounded(paint.corner(10.0)).bg(paint.ink(0.04 * wash))),
        )
        .child(portrait(paint, &thread))
        .child(head)
        .child(age)
        .children(drawn)
        .child(div().absolute().right_0().top(paint.px(-1.0)).child(seen));
    if row.leaving { el.into_any_element() } else { hover_into(el, &hover).into_any_element() }
}

/// The person, with the server (or the mention mark) on the corners.
fn portrait(paint: &Paint, thread: &Thread) -> Div {
    let ring = paint.card();
    let server = match &thread.place {
        Place::Channel { server, .. } if !server.is_empty() => Some(server.clone()),
        _ => None,
    };
    div()
        .absolute()
        .left_0()
        .top_0()
        .size(paint.px(AVATAR))
        .child(paint.avatar(&thread.who, AVATAR))
        .children(server.map(|server| {
            div()
                .absolute()
                .right(paint.px(-5.0))
                .bottom(paint.px(-4.0))
                .p(paint.px(2.0))
                .rounded(paint.px(7.0))
                .bg(ring)
                .child(paint.server_tile(&server, 16.0, 5.0))
        }))
        .when(thread.mentioned(), |el| {
            el.child(paint.badge("@", ui::red(), ring, 17.0).absolute().top(paint.px(-5.0)).left(paint.px(-5.0)))
        })
}

/// Where it was written, next to the name: the channel or the group.
fn place(paint: &Paint, place: &Place) -> Option<Div> {
    let (glyph, name) = match place {
        Place::Direct => return None,
        Place::Group(name) => ("letter", name),
        Place::Channel { channel, .. } => ("hashtag", channel),
    };
    Some(
        div()
            .flex()
            .flex_shrink(2.0)
            .min_w_0()
            .items_center()
            .gap(paint.px(2.0))
            .child(paint.icon(glyph, 11.0, paint.tertiary()))
            .child(paint.line(name.clone(), 10.5, paint.secondary())),
    )
}

/// One person's words with the room of several: their circle over their name and what they wrote.
pub fn alone(
    paint: &Paint,
    data: &Data,
    thread: &Thread,
    (width, room): (f32, f32),
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    const CIRCLE: f32 = 56.0;
    const NAMES: f32 = CIRCLE + 8.0 + 20.0 + 16.0;
    let id = id_of("discord-alone", thread);
    let hover = hovered(&id, window, cx);
    let on = *hover.read(cx);
    let mut bubbles = Vec::new();
    let mut left = room - NAMES;
    for m in thread.messages.iter().rev().take(MESSAGES) {
        let lines = ((left - 8.0 - 2.0 * PAD.1) / LINE) as usize;
        if lines == 0 {
            break;
        }
        let bubble = bubble_of(paint, data, m, width, lines.min(LINES), window, cx);
        left -= bubble.height + 8.0;
        bubbles.push(((m.id, m.at), bubble));
    }
    let covered = f32::from(u8::from(data.settings.blur_until_hover && !on));
    let cover = animate(child_id(&id, "cover"), covered, Transition::hover(cx), window, cx);
    let bubbles: Vec<_> = bubbles
        .into_iter()
        .rev()
        .map(|(key, bubble)| {
            let shown = ElementId::from(SharedString::from(format!("{id}:{}:{}", key.0, key.1)));
            let shown = animate_from(shown, 0.0, 1.0, Transition::data(cx), window, cx);
            message(paint, bubble, cover).flex_none().opacity(shown)
        })
        .collect();
    let place = place(paint, &thread.place).map(|el| el.flex_none().child(paint.text("·", 10.5, paint.tertiary())));
    let sub = div()
        .h(paint.px(16.0))
        .max_w_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(paint.px(4.0))
        .children(place)
        .child(paint.text(ui::age(data.now - thread.latest, cx), 10.5, paint.tertiary()).numeric());
    let el = div()
        .id(id.clone())
        .relative()
        .w(paint.px(width))
        .h(paint.px(room))
        .flex()
        .flex_col()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex_none()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div().relative().size(paint.px(CIRCLE)).child(paint.avatar(&thread.who, CIRCLE)).child(
                        ui::thread_badge(paint, thread, paint.card(), 20.0)
                            .absolute()
                            .right(paint.px(-5.0))
                            .bottom(paint.px(-3.0)),
                    ),
                )
                .child(
                    paint
                        .line(thread.who.clone(), 14.0, paint.primary())
                        .mt(paint.px(8.0))
                        .max_w_full()
                        .font_weight(paint.theme.semibold()),
                )
                .child(sub),
        )
        .child(div().flex_1().flex().flex_col().items_center().justify_center().gap(paint.px(8.0)).children(bubbles))
        .child(div().absolute().right_0().top_0().child(SeenButton::one(
            child_id(&id, "seen"),
            paint,
            thread,
            SEEN,
            on,
            cx,
        )));
    hover_into(el, &hover).into_any_element()
}

/// `cover` hides the text behind bars (1) until the pointer is on the conversation (0).
fn message(paint: &Paint, bubble: Bubble, cover: f32) -> Div {
    let el = div().w(paint.px(bubble.width)).h(paint.px(bubble.height));
    if bubble.photo {
        return el
            .rounded(paint.px(11.0))
            .bg(linear_gradient(
                135.,
                linear_color_stop(blurple().opacity(0.55), 0.0),
                linear_color_stop(Hsla::from(rgb(0xEB459E)).opacity(0.45), 1.0),
            ))
            .flex()
            .items_center()
            .justify_center()
            .child(paint.icon("gallery", 20.0, white()));
    }
    let fill = if bubble.mention { ui::amber().opacity(ui::tint(paint, 0.16, 0.2)) } else { paint.bubble_fill() };
    el.relative()
        .rounded(paint.px(11.0))
        .bg(fill)
        // Discord's own look of a mention: an amber edge.
        .when(bubble.mention, |el| {
            el.child(
                div()
                    .absolute()
                    .left(paint.px(3.0))
                    .top(paint.px(6.0))
                    .bottom(paint.px(6.0))
                    .w(paint.px(3.0))
                    .rounded_full()
                    .bg(ui::amber()),
            )
        })
        .px(paint.px(PAD.0))
        .py(paint.px(PAD.1))
        .flex()
        .items_start()
        .when(bubble.withheld, |el| {
            let glyph = Glyph::new("eyeOff").size(12.0 * paint.scale()).color(paint.tertiary());
            el.child(div().flex_none().w(paint.px(18.0)).h(paint.px(LINE)).flex().items_center().child(glyph))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .line_clamp(bubble.lines)
                .text_ellipsis()
                .text_size(paint.px(TEXT))
                .line_height(paint.px(LINE))
                .text_color(if bubble.withheld { paint.tertiary() } else { paint.primary() })
                .opacity(1.0 - cover)
                .child(bubble.text),
        )
        .when(cover > 0.0, |el| {
            el.child(
                div()
                    .absolute()
                    .left(paint.px(PAD.0))
                    .right(paint.px(PAD.0))
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .opacity(cover)
                    .child(div().w_full().h(paint.px(8.0)).rounded_full().bg(paint.ink(0.16))),
            )
        })
}

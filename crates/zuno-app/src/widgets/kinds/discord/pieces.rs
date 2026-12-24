//! The pieces of the surfaces that move on their own: the counter on a corner, the "seen" button
//! that shows under the pointer and the row of people.

use std::rc::Rc;

use zuno_core::discord::{Place, Thread};
use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, Entity, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use zuno_ui::{
    actions::{Activate, CONTEXT},
    components::Tooltip,
    i18n::{t, t_with},
    motion::{Transition, animate, child_id, rows, swap},
    style::{focus_handle, focus_ring, focus_visible},
};

use super::{
    feed,
    ui::{self, Paint, white},
};

/// What tells conversations apart, also between two reads.
pub fn key_of(thread: &Thread) -> (String, Place) {
    (thread.who.to_lowercase(), thread.place.clone())
}

/// Element id of a piece of `thread`, stable while the conversation moves in the list.
pub fn id_of(surface: &str, thread: &Thread) -> ElementId {
    let place = match &thread.place {
        Place::Direct => String::new(),
        Place::Group(name) => format!("({name})"),
        Place::Channel { server, channel } => format!("#{channel}@{server}"),
    };
    SharedString::from(format!("{surface}:{}{place}", thread.who.to_lowercase())).into()
}

/// Whether the pointer is on the element `id`; give the state to [`hover_into`].
pub fn hovered(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<bool> {
    window.use_keyed_state(child_id(id, "hovered"), cx, |_, _| false)
}

pub fn hover_into<E: StatefulInteractiveElement>(el: E, state: &Entity<bool>) -> E {
    let state = state.clone();
    el.on_hover(move |on, _, cx| {
        let on = *on;
        state.update(cx, |s, cx| {
            if *s != on {
                *s = on;
                cx.notify();
            }
        });
    })
}

/// A counter or mark on the corner of an icon: it pops in, changes with a short fade and leaves
/// when there is nothing to say. Lay it in the corner of a relative parent.
#[derive(IntoElement)]
pub struct LiveBadge {
    pub id: &'static str,
    pub paint: Paint,
    pub label: Option<String>,
    pub ring: Hsla,
    pub size: f32,
}

impl RenderOnce for LiveBadge {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let drawn = swap(self.id, self.label.clone(), self.label, window, cx);
        let size = self.size * (0.6 + 0.4 * drawn.opacity);
        div().size(self.paint.px(self.size)).flex().items_center().justify_center().opacity(drawn.opacity).children(
            drawn.value.map(|label| self.paint.badge(label, ui::red(), self.ring, self.size).h(self.paint.px(size))),
        )
    }
}

type Act = Rc<dyn Fn(&mut App)>;

/// A round check: hides one conversation or all of them until something new arrives.
#[derive(IntoElement)]
pub struct SeenButton {
    id: ElementId,
    paint: Paint,
    label: SharedString,
    size: f32,
    shown: bool,
    fill: Hsla,
    ink: Hsla,
    act: Act,
}

impl SeenButton {
    /// Marks `thread` as seen; it shows while `shown` or while the keyboard is on it.
    pub fn one(id: ElementId, paint: &Paint, thread: &Thread, size: f32, shown: bool, cx: &App) -> Self {
        let (who, place) = (thread.who.clone(), thread.place.clone());
        Self {
            id,
            paint: paint.clone(),
            label: t_with(cx, "widgets.discord.seen", &[("name", &thread.who)]),
            size,
            shown,
            fill: ui::blurple(),
            ink: white(),
            act: Rc::new(move |cx| feed::mark_seen(&who, &place, cx)),
        }
    }

    /// Marks every conversation as seen.
    pub fn all(id: impl Into<ElementId>, paint: &Paint, size: f32, shown: bool, cx: &App) -> Self {
        Self {
            id: id.into(),
            paint: paint.clone(),
            label: t(cx, "widgets.discord.seenAll"),
            size,
            shown,
            fill: paint.ink(0.08),
            ink: paint.secondary(),
            act: Rc::new(feed::mark_all_seen),
        }
    }

    /// Over the blurple header.
    pub fn on_color(mut self) -> Self {
        self.fill = white().opacity(0.2);
        self.ink = white();
        self
    }
}

impl RenderOnce for SeenButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = focus_handle(&self.id, window, cx);
        let ring = focus_visible(&focus, window);
        let hover = hovered(&self.id, window, cx);
        let on = f32::from(u8::from(*hover.read(cx)));
        let on = animate(child_id(&self.id, "hot"), on, Transition::hover(cx), window, cx);
        let visible = f32::from(u8::from(self.shown || ring));
        let visible = animate(child_id(&self.id, "reveal"), visible, Transition::hover(cx), window, cx);
        let paint = self.paint;
        let half = paint.px(self.size / 2.0);
        let (click, key) = (self.act.clone(), self.act);
        let button = div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.label.clone())
            .relative()
            .flex_none()
            .size(paint.px(self.size))
            .rounded(half)
            .bg(self.fill)
            .opacity(visible)
            .flex()
            .items_center()
            .justify_center()
            .track_focus(&focus)
            .key_context(CONTEXT)
            .child(div().absolute().top_0().left_0().size_full().rounded(half).bg(self.ink.opacity(0.18 * on)))
            .child(paint.check(self.size * 0.62, self.ink))
            .when(ring, |el| el.child(focus_ring(&paint.theme, half, 0.0)))
            .on_action(move |_: &Activate, _, cx| key(cx));
        // Hidden, it neither takes the pointer nor explains itself.
        hover_into(button, &hover).when(self.shown, |el| {
            el.cursor_pointer()
                .active(|s| s.opacity(zuno_ui::style::PRESSED_OPACITY))
                .tooltip(Tooltip::text(self.label))
                // The card under it must not open Discord too.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    click(cx);
                })
        })
    }
}

/// The people of the dock well: overlapping circles, the first on top, centred in their slot.
/// They come, go and change place.
#[derive(IntoElement)]
pub struct People {
    pub paint: Paint,
    pub threads: Vec<Thread>,
    pub size: f32,
    pub step: f32,
    /// Width of the slot.
    pub width: f32,
    pub ring: Hsla,
}

impl RenderOnce for People {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let paint = self.paint;
        let count = self.threads.len();
        let stack = if count == 0 { self.size } else { self.size + (count - 1) as f32 * self.step };
        let start = animate("discord-people-start", (self.width - stack) / 2.0, Transition::data(cx), window, cx);
        let items = self.threads.into_iter().map(|t| (key_of(&t), t)).collect();
        let mut people = rows("discord-people", items, window, cx);
        people.sort_by(|a, b| b.place.total_cmp(&a.place));
        div().relative().flex_none().w(paint.px(self.width)).h(paint.px(self.size)).children(people.into_iter().map(
            |row| -> AnyElement {
                div()
                    .size(paint.px(self.size))
                    .p(paint.px(2.0))
                    .rounded_full()
                    .bg(self.ring)
                    .child(paint.avatar(&row.item.who, self.size - 4.0))
                    .absolute()
                    .left(paint.px(start + row.place * self.step))
                    .top(paint.px((1.0 - row.opacity) * 4.0))
                    .opacity(row.opacity)
                    .into_any_element()
            },
        ))
    }
}

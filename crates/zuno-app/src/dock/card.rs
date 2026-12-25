//! The rich app card (v12 T5, Settings › Dock › App card, off by default): resting on an app grows
//! a card under it with the name, window count and set, live window previews (DWM thumbnails
//! registered on the dock window only while the card is open), New window / Open and Close all.

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use zuno_core::{
    catalog::lookup::Lookup,
    dock::{thumbnails::Thumbnails, view::DockItem},
    geometry::Rect,
    placement::native,
    tokens::{
        Shadow,
        sizes::{self, Elevation},
    },
    window::{desktop, identity::AppIdentity},
};
use zuno_shell::gpui::{
    AnyElement, Bounds, Context, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, linear_color_stop,
    linear_gradient, point, px, size,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Glyph},
    i18n::{plural, t, t_with},
    theme::hsla,
};

use super::{
    Dock, Mode,
    motion::{Curve, MotionExt as _, Presence, Value},
    view,
};
use crate::state::Store;

const PREVIEWS: usize = 3;
const GAP: f32 = sizes::POPUP_GAP;
/// The card's drop shadow: offset and blur, CSS px.
const CARD_SHADOW: Elevation = Elevation::APP_CARD;
const PAD: f32 = 12.0;
const PREVIEW_W: f32 = 128.0;
const THUMB_H: f32 = 72.0;
/// Room for the three window previews.
const WIDTH: f32 = PREVIEWS as f32 * PREVIEW_W + (PREVIEWS - 1) as f32 * 12.0 + 2.0 * PAD;
pub(super) const TIMER_PREVIEWS: usize = 13;

pub struct Card {
    item: usize,
    app: DockItem,
    windows: Vec<(isize, SharedString)>,
    set: Option<SharedString>,
    /// Where the app's slot was last, window px.
    anchor: f32,
    presence: Presence,
    /// Left edge and height of the card, page px: it glides from one app to the next while the
    /// contents (0 → 1) change inside.
    frame: Option<(Value, Value)>,
    content: Value,
    /// Window bounds of each preview slot, logical px (DWM draws the thumbnails there).
    /// Filled while painting from the placeholders' laid-out bounds.
    slots: Slots,
    thumbnails: Thumbnails,
}

/// Each window's preview slot, shared with the paint callbacks.
type Slots = Rc<RefCell<Vec<(isize, Bounds<Pixels>)>>>;

impl Dock {
    pub(super) fn card_item(&self) -> Option<usize> {
        self.card.as_ref().map(|c| c.item)
    }

    pub(super) fn card_delay_elapsed(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.open_card(cx);
    }

    /// Opens (or swaps to) the card of the hovered app.
    pub(super) fn open_card(&mut self, cx: &mut Context<Self>) {
        let Some(super::Control::Item(index)) = self.hovered else { return };
        if self.mode != Mode::Expanded {
            return;
        }
        let Some(section) = self.view.section() else { return };
        let Some(item) = section.items.get(index) else { return };
        let app = item.clone();
        let set = section.is_set.then(|| SharedString::from(section.name.clone()));
        let store = Store::of(cx);
        let windows = if item.running {
            store
                .find_item(&item.id)
                .and_then(|item| AppIdentity::of(&item, &Lookup::new(&store.apps)))
                .map(|identity| {
                    self.tracker.rescan();
                    self.tracker.windows_of(&identity)
                })
                .unwrap_or_default()
                .into_iter()
                .map(|hwnd| (hwnd, SharedString::from(native::title(hwnd))))
                .collect()
        } else {
            Vec::new()
        };
        let m = self.theme(cx).tokens().motion.clone();
        let now = Instant::now();
        // Another app's card, open or on its way out, turns into this one.
        self.close_card(cx);
        let before = self.closing_card.take();
        let swapping = before.is_some();
        let (mut presence, frame) = before.map(|card| (card.presence, card.frame)).unwrap_or_default();
        presence.show(if swapping { m.duration_fast() } else { m.duration_normal() }, &m, now);
        let mut content = Value::new(if swapping { 0.0 } else { 1.0 });
        content.go(1.0, Curve::new(Duration::ZERO, m.duration_fast(), m.enter), now);
        self.card = Some(Card {
            item: index,
            app,
            windows,
            set,
            anchor: 0.0,
            presence,
            frame,
            content,
            slots: Rc::default(),
            thumbnails: Thumbnails::default(),
        });
        // Previews appear once the card has grown (DWM draws them at once, unanimated).
        let wait = if swapping { m.duration_fast() } else { m.duration_normal() };
        self.notch.set_timer(TIMER_PREVIEWS, super::ms(wait) + 20);
        cx.notify();
    }

    pub(super) fn show_previews(&mut self, window: &Window) {
        let scale = window.scale_factor();
        // DWM places thumbnails relative to the window rect, which starts before the client area.
        let (ox, oy) = match (self.client_rect(), zuno_core::platform::window_rect(self.hwnd)) {
            (Some(c), Some(w)) => (c.left - w.left, c.top - w.top),
            _ => (0, 0),
        };
        let Some(card) = &mut self.card else { return };
        let tracker = &self.tracker;
        let sources: Vec<(isize, Rect)> = card
            .slots
            .borrow()
            .iter()
            .filter(|(hwnd, _)| tracker.tracks(*hwnd))
            .map(|(hwnd, b)| {
                let r = |v: Pixels| (f32::from(v) * scale).round() as i32;
                (
                    *hwnd,
                    Rect {
                        left: r(b.origin.x) + ox,
                        top: r(b.origin.y) + oy,
                        right: r(b.right()) + ox,
                        bottom: r(b.bottom()) + oy,
                    },
                )
            })
            .collect();
        card.thumbnails.show(self.hwnd, &sources);
    }

    /// Closes the card, which fades out without its window previews.
    pub(super) fn close_card(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(super::TIMER_CARD);
        self.notch.kill_timer(TIMER_PREVIEWS);
        if let Some(mut card) = self.card.take() {
            card.thumbnails.clear();
            card.presence.hide(&self.theme(cx).tokens().motion, Instant::now());
            self.closing_card = Some(card);
            cx.notify();
        }
    }

    fn card_action(&mut self, cx: &mut Context<Self>, run: impl FnOnce(&Dock, &mut Context<Self>)) {
        // Not from a card on its way out.
        if self.card.is_none() {
            return;
        }
        run(self, cx);
        self.hovered = None;
        self.hide_tooltip(cx);
    }

    /// The card (`anchor_x`: its app's slot), or the closed one on its way out, and the region it
    /// needs (from the body down, so the pointer can travel into it).
    pub(super) fn render_card(
        &mut self,
        anchor_x: Option<f32>,
        body_h: f32,
        theme: &Theme,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, Bounds<Pixels>, bool)> {
        self.closing_card.take_if(|card| self.card.is_some() || !card.presence.running(now));
        let screen_w = self.screen_width(window);
        let card = self.card.as_mut().or(self.closing_card.as_mut())?;
        card.anchor = anchor_x.unwrap_or(card.anchor);
        let anchor_x = card.anchor;
        let item = card.app.clone();
        let z = theme.tokens().ui_scale;
        let c = &theme.tokens().colors;
        let u = |v: f32| px(v * z);
        let count = card.windows.len();
        let detail =
            if count > 0 { plural(cx, "dock.card.windows", count as u64, &[]) } else { t(cx, "dock.card.notRunning") };
        let detail: SharedString = match &card.set {
            Some(set) => format!("{detail} · {set}").into(),
            None => detail,
        };
        let shown = count.min(PREVIEWS);
        // One width whatever the app's name or window count: its texts truncate.
        let width = WIDTH;
        let more = count > PREVIEWS;
        let height = PAD
            + 24.0
            + if shown > 0 { 10.0 + THUMB_H + 4.0 + 13.0 } else { 0.0 }
            + if more { 10.0 + 13.0 } else { 0.0 }
            + 10.0
            + 11.0
            + 26.0
            + PAD;
        let window_w = screen_w / z;
        let left = (anchor_x / z - width / 2.0)
            .clamp(sizes::SCREEN_MARGIN, (window_w - width - sizes::SCREEN_MARGIN).max(sizes::SCREEN_MARGIN))
            .round();
        let top = body_h / z + GAP;
        let m = &theme.tokens().motion;
        let glide = Curve::new(Duration::ZERO, m.duration_fast(), m.enter);
        let (x, h) = card.frame.get_or_insert((Value::new(left), Value::new(height)));
        for (value, goal) in [(&mut *x, left), (&mut *h, height)] {
            if (value.target() - goal).abs() > 0.01 {
                value.go(goal, glide, now);
            }
        }
        let animating = card.presence.running(now) || card.content.running(now) || x.running(now) || h.running(now);
        let (left_now, height_now) = (x.at(now), h.at(now));
        let (p, rise, fresh) = (card.presence.at(now), card.presence.rise(now), card.content.at(now));
        card.slots.borrow_mut().clear();
        let slots = card.slots.clone();
        let previews = card.windows.iter().take(PREVIEWS).enumerate().map(|(i, (hwnd, title))| {
            let hwnd = *hwnd;
            let slots = slots.clone();
            div()
                .id(("preview", i))
                .role(Role::Button)
                .aria_label(title.clone())
                .w(u(PREVIEW_W))
                .flex()
                .flex_col()
                .gap(u(4.0))
                .child(
                    div()
                        .flex_none()
                        .h(u(THUMB_H))
                        .rounded(u(6.0))
                        .bg(hsla(c.well))
                        .shadow(vec![theme.ring(c.card_stroke)])
                        .child(
                            canvas(move |bounds, _, _| slots.borrow_mut().push((hwnd, bounds)), |_, _, _, _| {})
                                .size_full(),
                        ),
                )
                .child(
                    div()
                        .text_size(u(10.0))
                        .line_height(u(13.0))
                        .text_color(hsla(c.text_secondary))
                        .truncate()
                        .child(title.clone()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.card_action(cx, |dock, _| {
                        if dock.tracker.tracks(hwnd) && desktop::is_window(hwnd) {
                            desktop::activate(hwnd);
                        }
                    })
                }))
        });
        let previews: Vec<_> = previews.collect();
        let button = |id: &'static str, glyph: &'static str, key: &str| {
            div()
                .id(id)
                .role(Role::Button)
                .h(u(26.0))
                .px(u(9.0))
                .flex()
                .items_center()
                .gap(u(5.0))
                .text_size(u(11.0))
                .rounded(theme.radius_control())
                .bg(hsla(c.subtle_hover))
                .hover(|s| s.bg(hsla(c.subtle_pressed)))
                .child(Glyph::new(glyph).size(14.0).color(hsla(c.glyph)))
                .child(t(cx, key))
        };
        let id = item.id.clone();
        let new_window = button("card-new", "plus", if count > 0 { "dock.card.newWindow" } else { "dock.card.open" })
            .on_click(cx.listener(move |this, _, _, cx| {
                let id = id.clone();
                if count == 0
                    && let Some(index) = this.card_item()
                {
                    this.show_opening(index, cx);
                }
                this.card_action(cx, move |_, cx| {
                    let store = Store::of(cx);
                    if let Some(item) = store.find_item(&id) {
                        let recent = store.recent_path();
                        std::thread::spawn(move || match zuno_core::launch::launch(&item) {
                            Ok(()) => crate::state::record_recent(&recent, &item),
                            Err(e) => eprintln!("dock launch {} failed: {e}", item.name),
                        });
                    }
                })
            }));
        let close_all = (count > 0).then(|| {
            let windows: Vec<isize> = card.windows.iter().map(|w| w.0).collect();
            button("card-close", "close", "dock.card.closeAll").on_click(cx.listener(move |this, _, _, cx| {
                let windows = windows.clone();
                if let Some(card) = &mut this.card {
                    card.thumbnails.clear();
                }
                this.card_action(cx, move |_, _| windows.into_iter().for_each(desktop::close));
            }))
        });
        let more_text = more.then(|| t_with(cx, "dock.card.more", &[("count", &(count - PREVIEWS))]));
        let element = div()
            .id("card")
            .role(Role::Dialog)
            .aria_label(SharedString::from(item.name.clone()))
            .absolute()
            .left(u(left_now))
            .top(u(top - rise))
            .w(u(width))
            .h(u(height_now))
            .opacity(p)
            .rounded(u(12.0))
            .text_color(hsla(c.text_primary))
            .bg(linear_gradient(
                180.,
                linear_color_stop(hsla(c.surface_top), 0.0),
                linear_color_stop(hsla(c.surface_solid), 1.0),
            ))
            .shadow(vec![
                theme.ring(c.card_stroke),
                theme.shadow(&Shadow::inset(0.0, 1.0, 0.0, c.highlight)),
                theme.elevation(CARD_SHADOW, c.shadow),
            ])
            // Lower-half sheen, as on the slab.
            .child(div().absolute().left_0().top_0().size_full().rounded(u(12.0)).bg(linear_gradient(
                180.,
                linear_color_stop(hsla(c.sheen.with_opacity(0.0)), 0.6),
                linear_color_stop(hsla(c.sheen), 1.0),
            )))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if this.card.is_none() {
                    return;
                }
                if *hovered {
                    this.notch.kill_timer(super::TIMER_GRACE);
                } else {
                    this.notch.set_timer(super::TIMER_GRACE, super::tokens::LEAVE_GRACE_MS);
                }
                cx.notify();
            }))
            .child(
                div().size_full().overflow_hidden().child(
                    div()
                        .opacity(fresh)
                        .p(u(PAD))
                        .flex()
                        .flex_col()
                        .gap(u(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(u(8.0))
                                .child(
                                    AppIcon::new(view::item_kind(item.kind), item.icon.clone().map(Into::into))
                                        .size(24.0),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_size(u(13.0))
                                                .line_height(u(16.0))
                                                .font_weight(theme.semibold())
                                                .truncate()
                                                .child(item.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .text_size(u(10.0))
                                                .line_height(u(13.0))
                                                .text_color(hsla(c.text_secondary))
                                                .children((count > 0).then(|| view::live_dot(theme)))
                                                .child(div().min_w_0().truncate().child(detail)),
                                        ),
                                ),
                        )
                        .children((shown > 0).then(|| div().flex().gap(u(12.0)).children(previews)))
                        .children(
                            more_text.map(|s| div().text_size(u(10.0)).text_color(hsla(c.text_secondary)).child(s)),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(u(6.0))
                                .pt(u(10.0))
                                .border_t_1()
                                .border_color(hsla(c.card_stroke))
                                .child(new_window)
                                .children(close_all),
                        ),
                ),
            );
        let (side, below) = super::flyout::shadow_reach(CARD_SHADOW.y, CARD_SHADOW.blur);
        let extra = Bounds::new(
            point(u(left.min(left_now) - side), px(body_h - 2.0 * z)),
            size(u(width + (left - left_now).abs() + 2.0 * side), u(2.0 + GAP + height.max(height_now) + below)),
        );
        Some((element.into_any_element(), extra, animating))
    }
}

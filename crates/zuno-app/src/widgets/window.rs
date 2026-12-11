//! One desktop widget: a `Widget` surface (bottom of the z-order, owned by the desktop so Win+D
//! keeps it, never activated by a click) holding the same card as the hub's panel, on a soft
//! desktop shadow (v13 A). The window is the card plus room for its shadow, and grows while the
//! widget menu is open so the menu fits; the card never moves on screen when the window does.

use zuno_core::{
    dock::media::MediaInfo,
    hub::WidgetView,
    placement::{layout::Frame, native},
    platform,
    tokens::Shadow,
    widgets::{WidgetKind, WidgetSize, desktop},
};
use zuno_shell::{
    Surface,
    dpi::to_physical,
    gpui::{
        AnyElement, App, Bounds, Context, Entity, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
        MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render, SharedString, Styled as _, Task,
        Window, div, point, prelude::FluentBuilder as _, px,
    },
};
use zuno_ui::{
    Theme,
    components::{ContextMenu, MenuEntry, WidgetCard},
    i18n::t,
    style::{bounds_state, measured},
    theme::{TextSize, hsla},
};

#[cfg(feature = "focus")]
use zuno_shell::gpui::{Role, StatefulInteractiveElement as _};

use super::{Actions, Artwork, Live, body, desktop::Desktop, spec};
use crate::{
    hub::ui::{NavTargets, window_pointer},
    state::Store,
};

/// Room around the card for its shadow (`0 4 12`), logical px: left, top, right, bottom.
const MARGIN: Pad = Pad { left: 16.0, top: 12.0, right: 16.0, bottom: 24.0 };
/// Room the widget menu needs: its width (with its shadow) and, per row and separator, its height.
const MENU_WIDTH: f32 = 216.0;
const MENU_ROW: f32 = 28.0;
const MENU_SEPARATOR: f32 = 9.0;
const MENU_CHROME: f32 = 28.0;
/// Pointer travel before a press becomes a move, logical px.
const DRAG_THRESHOLD: f32 = 5.0;
/// Snapping reach and the gap kept to screen edges and other widgets, logical px.
const SNAP: f32 = 16.0;
const GAP: f32 = 12.0;
/// Card height until it is measured, logical px.
const FIRST_HEIGHT: f32 = 120.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pad {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Room around a `card` (w, h) so the shadow and an open menu (`x, y, w, h` from the card's
/// top-left) fit, all logical px.
pub fn pad(card: (f32, f32), menu: Option<(f32, f32, f32, f32)>, zoom: f32) -> Pad {
    let base = Pad {
        left: MARGIN.left * zoom,
        top: MARGIN.top * zoom,
        right: MARGIN.right * zoom,
        bottom: MARGIN.bottom * zoom,
    };
    let Some((x, y, w, h)) = menu else { return base };
    Pad {
        left: base.left.max(-x),
        top: base.top.max(-y),
        right: base.right.max(x + w - card.0),
        bottom: base.bottom.max(y + h - card.1),
    }
}

struct Menu {
    open: bool,
    /// Top-left from the card's top-left, logical px.
    at: (f32, f32),
    size: (f32, f32),
}

struct Move {
    cursor: (i32, i32),
    card: (i32, i32),
    active: bool,
    displays: Vec<zuno_core::placement::layout::Display>,
    others: Vec<Frame>,
}

pub struct WidgetWindow {
    surface: Surface,
    kind: WidgetKind,
    view: Option<WidgetView>,
    media: Option<MediaInfo>,
    art: Artwork,
    actions: Actions,
    /// The widget's place: the card's top-left on screen, physical px.
    card_at: (i32, i32),
    /// Card height as last measured, logical px.
    card_height: f32,
    /// Card inset inside the window as placed, logical px (physical offset / scale).
    inset: (f32, f32),
    /// Last `place` call (x, y, w, h) and the scale it used.
    placed: Option<((i32, i32, i32, i32), f32)>,
    card_bounds: Option<Entity<Option<Bounds<Pixels>>>>,
    card_hovered: bool,
    drag: Option<Move>,
    menu: Option<Menu>,
    menu_task: Option<Task<()>>,
    /// Still following a drag out of the hub (floating, not saved yet).
    pub ghost: bool,
}

impl WidgetWindow {
    pub fn new(
        surface: Surface,
        kind: WidgetKind,
        card_at: (i32, i32),
        ghost: bool,
        actions: Actions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.close_menu(cx);
            }
        })
        .detach();
        if ghost {
            surface.set_floating(true);
        }
        // Placed once GPUI has finished creating the window (it ignores a resize before that).
        cx.defer_in(window, |this, _, cx| this.relayout(cx));
        Self {
            surface,
            kind,
            view: None,
            media: None,
            art: Artwork::default(),
            actions,
            card_at,
            card_height: FIRST_HEIGHT * Theme::of(cx).tokens().ui_scale,
            inset: (MARGIN.left, MARGIN.top),
            placed: None,
            card_bounds: None,
            card_hovered: false,
            drag: None,
            menu: None,
            menu_task: None,
            ghost,
        }
    }

    pub fn set_view(&mut self, view: Option<WidgetView>, cx: &mut Context<Self>) {
        if self.view != view {
            self.view = view;
            cx.notify();
        }
    }

    pub fn set_media(&mut self, media: Option<MediaInfo>, cx: &mut Context<Self>) {
        if self.media != media {
            self.media = media;
            cx.notify();
        }
    }

    /// Moves the card to `at` (physical px).
    pub fn move_to(&mut self, at: (i32, i32), cx: &mut Context<Self>) {
        self.card_at = at;
        self.relayout(cx);
    }

    /// The card on screen, physical px.
    pub fn card_rect(&self, cx: &App) -> Frame {
        let scale = self.surface.scale();
        let (w, h) = (self.card_width(cx), self.card_height);
        Frame::new(self.card_at.0, self.card_at.1, to_physical(w, scale), to_physical(h, scale))
    }

    pub fn surface(&self) -> &Surface {
        &self.surface
    }

    /// The ghost was dropped: it becomes a widget at the bottom of the z-order.
    pub fn settle(&mut self, cx: &mut Context<Self>) {
        self.ghost = false;
        self.surface.set_floating(false);
        cx.notify();
    }

    fn size(&self, cx: &App) -> WidgetSize {
        Store::of(cx).config.desktop_widget(self.kind).map(|w| w.size).unwrap_or_default()
    }

    fn locked(&self, cx: &App) -> bool {
        Store::of(cx).config.desktop_widget(self.kind).is_some_and(|w| w.locked)
    }

    fn card_width(&self, cx: &App) -> f32 {
        self.size(cx).width() * Theme::of(cx).tokens().ui_scale
    }

    fn point_on_card(&self, pos: Point<Pixels>, cx: &App) -> bool {
        if let Some(bounds) = self.card_bounds.as_ref().and_then(|b| *b.read(cx)) {
            return bounds.contains(&pos);
        }
        in_card_rect(pos, self.inset, self.card_width(cx), self.card_height)
    }

    fn hover_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let hovered = window.is_window_hovered() && self.point_on_card(event.position, cx);
        if hovered != self.card_hovered {
            self.card_hovered = hovered;
            cx.notify();
        }
    }

    /// Places the window around the card (size, scale, menu and place changes).
    fn relayout(&mut self, cx: &mut Context<Self>) {
        let zoom = Theme::of(cx).tokens().ui_scale;
        let card = (self.card_width(cx), self.card_height);
        let menu = self.menu.as_ref().map(|m| (m.at.0, m.at.1, m.size.0, m.size.1));
        let pad = pad(card, menu, zoom);
        let scale = self.surface.scale();
        if self.drag.is_none() {
            // A bigger size or interface size never pushes the card off its display.
            let work = platform::work_area(self.surface.raw_handle());
            let rect =
                Frame::new(self.card_at.0, self.card_at.1, to_physical(card.0, scale), to_physical(card.1, scale));
            let area = Frame::new(work.left, work.top, work.width(), work.height());
            self.card_at = desktop::clamp_into(rect, area);
        }
        let (left, top) = (to_physical(pad.left, scale), to_physical(pad.top, scale));
        let rect = (
            self.card_at.0 - left,
            self.card_at.1 - top,
            left + to_physical(card.0 + pad.right, scale),
            top + to_physical(card.1 + pad.bottom, scale),
        );
        self.inset = (left as f32 / scale, top as f32 / scale);
        if self.placed != Some((rect, scale)) {
            self.placed = Some((rect, scale));
            // Outside this update, or GPUI misses the new size (see `Surface::place_exact`).
            let surface = self.surface.clone();
            cx.spawn(async move |_, _| surface.place_exact(rect.0, rect.1, rect.2, rect.3)).detach();
        }
        cx.notify();
    }

    /// Fits the window to the card as it was just measured.
    fn follow_card(&mut self, cx: &mut Context<Self>) {
        let measured = self.card_bounds.as_ref().and_then(|b| *b.read(cx)).map(|b| f32::from(b.size.height));
        if let Some(height) = measured.filter(|h| (h - self.card_height).abs() > 0.5) {
            self.card_height = height;
            self.relayout(cx);
        }
    }

    // ---- Menu -------------------------------------------------------------------------------------

    fn entries(&self, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let kind = self.kind;
        let desktop = move |f: fn(&mut Desktop, WidgetKind, &mut Context<Desktop>)| {
            move |_: &mut Window, cx: &mut App| {
                if let Some(desktop) = Desktop::get(cx) {
                    desktop.update(cx, |d, cx| f(d, kind, cx));
                }
            }
        };
        let mut entries = Vec::new();
        #[cfg(feature = "focus")]
        if kind == WidgetKind::Focus {
            let inputs = cx.global::<crate::app::Inputs>().clone();
            entries.push(MenuEntry::new(t(cx, "widgets.focus.settings"), move |_, _| {
                inputs.send(crate::app::Input::Hub(crate::app::HubRequest::WidgetSettings(kind)));
            }));
        }
        entries.push(MenuEntry::new(t(cx, "widgets.desktop.returnToPanel"), desktop(Desktop::return_to_panel)));
        let locked = self.locked(cx);
        entries.push(MenuEntry::new(
            t(cx, if locked { "widgets.desktop.unlock" } else { "widgets.desktop.lock" }),
            desktop(Desktop::toggle_lock),
        ));
        let current = self.size(cx);
        for (i, size) in WidgetSize::ALL.into_iter().filter(|s| *s != current).enumerate() {
            let key = match size {
                WidgetSize::Small => "widgets.desktop.size.small",
                WidgetSize::Medium => "widgets.desktop.size.medium",
                WidgetSize::Large => "widgets.desktop.size.large",
            };
            let entry = MenuEntry::new(t(cx, key), move |_, cx| {
                if let Some(desktop) = Desktop::get(cx) {
                    desktop.update(cx, |d, cx| d.set_size(kind, size, cx));
                }
            });
            entries.push(if i == 0 { entry.separated() } else { entry });
        }
        entries.push(MenuEntry::new(t(cx, "widgets.remove"), desktop(Desktop::remove)).danger().separated());
        entries
    }

    /// Opens the widget menu at `at` (window px): the window grows so the menu fits on the side of
    /// the card that has room on screen, and takes the foreground so keys and a click elsewhere
    /// reach the menu.
    fn open_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.ghost || self.drag.as_ref().is_some_and(|d| d.active) {
            return;
        }
        let zoom = Theme::of(cx).tokens().ui_scale;
        // Return, lock, the two other sizes and Remove, with two separators; Focus adds its
        // settings.
        let rows = if self.kind == WidgetKind::Focus { 6.0 } else { 5.0 };
        let size = (MENU_WIDTH * zoom, (MENU_CHROME + rows * MENU_ROW + 2.0 * MENU_SEPARATOR) * zoom);
        let mut x = f32::from(at.x) - self.inset.0;
        let mut y = f32::from(at.y) - self.inset.1;
        let scale = self.surface.scale();
        let work = platform::work_area(self.surface.raw_handle());
        let screen = |v: f32, origin: i32| origin + to_physical(v, scale);
        if screen(x + size.0, self.card_at.0) > work.right {
            x -= size.0;
        }
        if screen(y + size.1, self.card_at.1) > work.bottom {
            y -= size.1;
        }
        self.menu = Some(Menu { open: true, at: (x, y), size });
        self.menu_task = None;
        self.relayout(cx);
        self.surface.set_floating(true);
        self.surface.activate();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.as_mut().filter(|m| m.open) else { return };
        menu.open = false;
        cx.notify();
        // Shrink back once the menu's exit has played.
        let exit = Theme::of(cx).tokens().motion.fast;
        if exit.is_zero() {
            self.menu = None;
            self.menu_task = None;
            if !self.ghost {
                self.surface.set_floating(false);
            }
            self.relayout(cx);
            return;
        }
        self.menu_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(exit).await;
            let _ = this.update(cx, |this, cx| {
                if this.menu.as_ref().is_some_and(|m| !m.open) {
                    this.menu = None;
                    if !this.ghost {
                        this.surface.set_floating(false);
                    }
                    this.relayout(cx);
                }
            });
        }));
    }

    // ---- Moving -----------------------------------------------------------------------------------

    fn press(&mut self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.ghost || self.locked(cx) || self.menu.as_ref().is_some_and(|m| m.open) {
            return;
        }
        let Some(cursor) = platform::cursor_pos() else { return };
        let others = Desktop::get(cx).map(|d| d.read(cx).card_rects(self.kind, cx)).unwrap_or_default();
        self.drag = Some(Move { cursor, card: self.card_at, active: false, displays: native::displays(), others });
        cx.notify();
    }

    fn pointer_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let Some(cursor) = platform::cursor_pos() else { return };
        let scale = self.surface.scale();
        let rect = self.card_rect(cx);
        let Some(drag) = self.drag.as_mut() else { return };
        let (dx, dy) = (cursor.0 - drag.cursor.0, cursor.1 - drag.cursor.1);
        if !drag.active {
            let reach = DRAG_THRESHOLD * scale;
            if ((dx * dx + dy * dy) as f32) < reach * reach {
                return;
            }
            drag.active = true;
        }
        let moved = Frame::new(drag.card.0 + dx, drag.card.1 + dy, rect.width, rect.height);
        let work = drag
            .displays
            .iter()
            .find(|d| d.bounds.contains_point(cursor.0, cursor.1))
            .or(drag.displays.first())
            .map_or(moved, |d| d.work);
        let zoom = Theme::of(cx).tokens().ui_scale;
        let at =
            desktop::snap(moved, work, &drag.others, to_physical(SNAP * zoom, scale), to_physical(GAP * zoom, scale));
        self.move_to(at, cx);
    }

    /// Capture phase, so the click that ends a move never reaches a control of the card.
    fn release(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else { return };
        cx.notify();
        if drag.active {
            cx.stop_propagation();
            let (kind, rect) = (self.kind, self.card_rect(cx));
            if let Some(desktop) = Desktop::get(cx) {
                desktop.update(cx, |d, cx| d.save_place(kind, rect, cx));
            }
        }
    }
}

impl WidgetWindow {
    /// The widget's card and its corner radius. Focus fills the card with its sky and takes the
    /// menu from a right-click; the other kinds share [`WidgetCard`].
    fn card_element(
        &mut self,
        label: SharedString,
        size: WidgetSize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, f32) {
        let view = cx.entity().downgrade();
        #[cfg(feature = "focus")]
        if self.kind == WidgetKind::Focus {
            use crate::widgets::kinds::focus;

            let place = focus::Place::Widget(size);
            let snapshot = focus::snapshot(cx);
            let card = div()
                .id("desktop:focus")
                .w_full()
                .role(Role::Group)
                .aria_label(label)
                .on_mouse_down(MouseButton::Right, move |e, _, cx| {
                    let _ = view.update(cx, |this, cx| this.open_menu(e.position, cx));
                })
                .child(focus::card(&snapshot, place, "desktop", window, cx));
            return (card.into_any_element(), focus::card::radius(place));
        }
        let body: Vec<AnyElement> = match &self.view {
            Some(view) => {
                let live = Live { media: self.media.as_ref(), art: &mut self.art, actions: &self.actions };
                body(view, size, live, window, cx)
            }
            None => Vec::new(),
        };
        let mut card = WidgetCard::new(SharedString::from(format!("desktop:{}", spec(self.kind).key)), label)
            .size(size)
            .hovered(self.card_hovered || self.menu.as_ref().is_some_and(|m| m.open))
            .on_menu(move |at, _, cx| {
                let _ = view.update(cx, |this, cx| this.open_menu(at, cx));
            });
        for child in body {
            card = card.child(child);
        }
        (card.into_any_element(), 8.0)
    }
}

impl Render for WidgetWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Bodies register arrow-key targets for the hub; a widget window takes no keys there.
        let nav = cx.default_global::<NavTargets>().0.len();
        let theme = Theme::of(cx).clone();
        let c = &theme.tokens().colors;
        let zoom = theme.tokens().ui_scale;
        let card_width = self.card_width(cx);

        // Size, scale and content changes reach the window one frame later: the card is measured
        // while it paints.
        let card_bounds = bounds_state(&"desktop-card".into(), window, cx);
        self.card_bounds = Some(card_bounds.clone());
        cx.on_next_frame(window, |this, _, cx| this.follow_card(cx));
        let rescaled = self.placed.is_some_and(|(_, s)| (s - self.surface.scale()).abs() > f32::EPSILON);
        let resized = self.placed.is_some_and(|((_, _, w, _), s)| {
            let pad = pad((card_width, self.card_height), None, zoom);
            self.menu.is_none() && w != to_physical(card_width + pad.left + pad.right, s)
        });
        if rescaled || resized {
            cx.defer_in(window, |this, _, cx| this.relayout(cx));
        }

        self.card_hovered =
            if window.is_window_hovered() { self.point_on_card(window.mouse_position(), cx) } else { false };
        let label = t(cx, spec(self.kind).label);
        let widget_size = self.size(cx);
        let (card, radius) = self.card_element(label, widget_size, window, cx);
        let shadow = theme.shadow(&Shadow::new(0.0, 4.0, 12.0, c.shadow_popup));
        let card = div()
            .absolute()
            .left(px(self.inset.0))
            .top(px(self.inset.1))
            .w(px(card_width))
            .rounded(theme.px(radius))
            // Card tints of dark themes are see-through: the desktop must not show through.
            .bg(hsla(c.card_solid))
            .shadow(vec![shadow])
            .when(self.ghost, |el| el.opacity(0.9))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .child(measured(card, &card_bounds).id("desktop-card").w_full().min_w_0());

        let menu = self.menu.as_ref().map(|menu| {
            let at = point(px(self.inset.0 + menu.at.0), px(self.inset.1 + menu.at.1));
            let view = cx.entity().downgrade();
            let entries = self.entries(cx);
            ContextMenu::new("desktop-menu", menu.open, at, entries, move |_, cx| {
                let _ = view.update(cx, |this, cx| this.close_menu(cx));
            })
            .into_any_element()
        });
        cx.default_global::<NavTargets>().0.truncate(nav);

        div()
            .id("desktop-widget")
            .key_context(zuno_ui::actions::CONTEXT)
            .size_full()
            .relative()
            .font_family(theme.font_family())
            .text_size(theme.text_size(TextSize::Body))
            .text_color(hsla(c.text_primary))
            .on_mouse_move(cx.listener(Self::hover_move))
            .child(card)
            .children(menu)
            .when(self.drag.is_some(), |el| {
                el.child(window_pointer(cx.entity().downgrade(), Self::pointer_move, Some(Self::release)))
            })
    }
}

fn in_card_rect(pos: Point<Pixels>, inset: (f32, f32), width: f32, height: f32) -> bool {
    let (x, y) = (f32::from(pos.x), f32::from(pos.y));
    (inset.0..inset.0 + width).contains(&x) && (inset.1..inset.1 + height).contains(&y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_grows_around_the_card_for_the_menu() {
        let card = (240.0, 120.0);
        assert_eq!(pad(card, None, 1.0), MARGIN);
        assert_eq!(pad(card, None, 1.25).bottom, 30.0);
        // A menu opened right of the card's middle hangs past its right and bottom edges.
        let grown = pad(card, Some((200.0, 40.0, 216.0, 160.0)), 1.0);
        assert_eq!(grown, Pad { left: 16.0, top: 12.0, right: 176.0, bottom: 80.0 });
        // Flipped above and left of the card.
        let flipped = pad(card, Some((-100.0, -60.0, 216.0, 160.0)), 1.0);
        assert_eq!((flipped.left, flipped.top), (100.0, 60.0));
    }

    #[test]
    fn hover_rect_tracks_the_card_inside_shadow_margins() {
        let inset = (16.0, 12.0);
        let (w, h) = (240.0, 120.0);
        assert!(in_card_rect(point(px(16.0), px(12.0)), inset, w, h));
        assert!(in_card_rect(point(px(255.9), px(131.9)), inset, w, h));
        assert!(!in_card_rect(point(px(15.9), px(12.0)), inset, w, h));
        assert!(!in_card_rect(point(px(16.0), px(11.9)), inset, w, h));
        assert!(!in_card_rect(point(px(256.0), px(131.0)), inset, w, h));
        assert!(!in_card_rect(point(px(255.0), px(132.0)), inset, w, h));
    }
}

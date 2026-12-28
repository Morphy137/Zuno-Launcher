//! One desktop widget: a `Widget` surface (bottom of the z-order, owned by the desktop so Win+D
//! keeps it, never activated by a click) holding the same card as the hub's panel, on a soft
//! desktop shadow (v13 A). The window is the card plus room for its shadow, and grows while the
//! widget menu is open so the menu fits; the card never moves on screen when the window does.
//! It rises when the pointer is over it and while it is held, and lands when it is dropped
//! ([`super::afloat`]). A new size glides: the window takes the room of both sizes at once and only the card moves in it.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use zuno_core::{
    dock::media::MediaInfo,
    hub::WidgetView,
    placement::{layout::Frame, native},
    platform,
    tokens::{DurationToken, EasingToken, Motion, sizes::Elevation},
    widgets::{WidgetKind, WidgetSize, desktop},
};
use zuno_shell::{
    Surface,
    backdrop::Cut,
    dpi::to_physical,
    gpui::{
        AnyElement, App, Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
        MouseUpEvent, ParentElement as _, Pixels, Point, Render, SharedString, StatefulInteractiveElement as _,
        Styled as _, Task, Window, div, point, prelude::FluentBuilder as _, px,
    },
};
use zuno_ui::{
    Theme,
    components::{ContextMenu, Glyph, MenuEntry, WidgetCard},
    i18n::t,
    motion::{Transition, lerp},
    style::{Numeric as _, hollow_shadow},
    theme::{TextSize, hsla},
};

use super::{
    Actions, Artwork, CardPlace, Host, Live, MenuTarget, TargetMenuAction,
    afloat::{Afloat, Magnet},
    body,
    desktop::Desktop,
    kinds::{media, open_apps},
    live, own_card, spec,
};
use crate::{
    app::{HubRequest, Input, Inputs},
    behind::Behind,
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
/// The lock badge, logical px.
const LOCK: f32 = 40.0;
/// Between two steps of a card drawn into its place while the pointer rests.
const STEP: Duration = Duration::from_millis(8);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pad {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Physical width of the window around a card `card_width` wide. The one place that rounds it:
/// summing the logical pads first rounds differently (1 px off at 135 %), which would read as
/// a resize on every frame.
fn window_width(card_width: f32, pad: &Pad, scale: f32) -> i32 {
    to_physical(pad.left, scale) + to_physical(card_width + pad.right, scale)
}

/// Physical height of the window around a card `card_height` tall, rounded symmetrically with
/// [`window_width`].
fn window_height(card_height: f32, pad: &Pad, scale: f32) -> i32 {
    to_physical(pad.top, scale) + to_physical(card_height + pad.bottom, scale)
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
    target: Option<MenuTarget>,
}

/// A card on screen: its top-left in physical px and its size in logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shape {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Shape {
    fn towards(self, to: Shape, t: f32) -> Shape {
        Shape { x: lerp(self.x, to.x, t), y: lerp(self.y, to.y, t), w: lerp(self.w, to.w, t), h: lerp(self.h, to.h, t) }
    }

    /// The window around it (x, y, right, bottom), physical px.
    fn window(self, pad: &Pad, scale: f32) -> (i32, i32, i32, i32) {
        let (x, y) =
            (self.x.round() as i32 - to_physical(pad.left, scale), self.y.round() as i32 - to_physical(pad.top, scale));
        (x, y, x + window_width(self.w, pad, scale), y + window_height(self.h, pad, scale))
    }
}

/// The card as last laid out.
#[derive(Clone, Copy)]
struct Laid {
    size: WidgetSize,
    shape: Shape,
}

/// The card on its way to a new size.
#[derive(Clone, Copy)]
struct Resize {
    from: Laid,
    start: Instant,
    transition: Transition,
}

/// Share of a resize in which the old content leaves; the new one comes in during the rest.
const CONTENT_OUT: f32 = 0.35;

impl Resize {
    fn shape(&self, to: Shape, now: Instant) -> Shape {
        self.from.shape.towards(to, self.transition.progress(now.saturating_duration_since(self.start)))
    }

    /// Which size's content shows and its opacity: the layouts differ, so one leaves before the
    /// other comes in.
    fn content(&self, to: WidgetSize, now: Instant) -> (WidgetSize, f32) {
        if self.from.size == to {
            return (to, 1.0);
        }
        let elapsed = now.saturating_duration_since(self.start).as_secs_f32();
        let t = (elapsed / self.transition.duration.as_secs_f32().max(f32::EPSILON)).min(1.0);
        if t < CONTENT_OUT {
            (self.from.size, 1.0 - t / CONTENT_OUT)
        } else {
            (to, (t - CONTENT_OUT) / (1.0 - CONTENT_OUT))
        }
    }
}

struct Move {
    cursor: (i32, i32),
    card: (i32, i32),
    /// The card's size on screen when pressed, physical px: it moves frozen, so it keeps it.
    size: (i32, i32),
    /// The window's client origin from the card's top-left, physical px.
    offset: (i32, i32),
    scale: f32,
    active: bool,
    /// Draws the card into the place it snaps to.
    magnets: (Magnet, Magnet),
    /// Moves it there also while the pointer rests.
    task: Option<Task<()>>,
    displays: Vec<zuno_core::placement::layout::Display>,
    others: Vec<Frame>,
}

pub struct WidgetWindow {
    surface: Surface,
    /// What the card is made of.
    behind: Behind,
    kind: WidgetKind,
    view: Option<WidgetView>,
    media: Option<MediaInfo>,
    art: Artwork,
    actions: Actions,
    /// The widget's place: the card's top-left on screen, physical px.
    card_at: (i32, i32),
    /// Card inset inside the window as placed, logical px (physical offset / scale).
    inset: (f32, f32),
    /// Last `place` call (x, y, w, h) and the scale it used.
    placed: Option<((i32, i32, i32, i32), f32)>,
    laid: Option<Laid>,
    resize: Option<Resize>,
    resize_task: Option<Task<()>>,
    drag: Option<Move>,
    /// Where the card was let go: it glides from there into its place.
    dropped: Option<(i32, i32)>,
    afloat: Afloat,
    hovered: bool,
    /// Pressed while locked, at this screen point: a drag shows the lock.
    refused: Option<(i32, i32)>,
    was_locked: Option<bool>,
    lock_task: Option<Task<()>>,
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
        Theme::register_widget_window(window, cx);
        let widget_window_id = window.window_handle().window_id();
        cx.on_release(move |_, cx| Theme::unregister_widget_window(widget_window_id, cx)).detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.close_menu(cx);
            }
        })
        .detach();
        if ghost {
            surface.set_floating(true);
        }
        live::observe_if(kind, move |_: &Self, cx| kind != WidgetKind::OpenApps || open_apps::card_redraws(cx), cx);
        // Placed once GPUI has finished creating the window (it ignores a resize before that).
        cx.defer_in(window, |this, _, cx| this.relayout(cx));
        Self {
            behind: Behind::new(surface.clone()),
            surface,
            kind,
            view: None,
            media: None,
            art: Artwork::default(),
            actions,
            card_at,
            inset: (MARGIN.left, MARGIN.top),
            placed: None,
            laid: None,
            resize: None,
            resize_task: None,
            drag: None,
            dropped: None,
            afloat: Afloat::new(ghost),
            hovered: false,
            refused: None,
            was_locked: None,
            lock_task: None,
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
        self.resize = None;
        self.relayout(cx);
    }

    /// The card on screen, physical px.
    pub fn card_rect(&self, cx: &App) -> Frame {
        let scale = self.surface.scale();
        let (w, h) = (self.card_width(cx), self.card_height(cx));
        Frame::new(self.card_at.0, self.card_at.1, to_physical(w, scale), to_physical(h, scale))
    }

    /// Whether an app covers the whole card.
    pub fn set_covered(&mut self, covered: bool) {
        self.behind.rest(covered);
    }

    pub fn surface(&self) -> &Surface {
        &self.surface
    }

    /// The ghost was dropped: it becomes a widget at the bottom of the z-order.
    pub fn settle(&mut self, cx: &mut Context<Self>) {
        self.ghost = false;
        self.surface.set_floating(false);
        self.afloat.enter(false, &motion(cx), Instant::now());
        self.lift(cx);
        cx.notify();
    }

    /// The card goes away; returns how long until its window can close.
    pub fn leave(&mut self, cx: &mut Context<Self>) -> Duration {
        self.close_menu(cx);
        self.drag = None;
        cx.notify();
        let gone = self.afloat.leave(&motion(cx), Instant::now());
        if self.surface.is_visible() { gone } else { Duration::ZERO }
    }

    /// The card is as high as it is held.
    fn lift(&mut self, cx: &mut Context<Self>) {
        let hovered = self.hovered && !self.locked(cx) && !self.afloat.leaving;
        let held = self.ghost || self.moving();
        self.afloat.lift(held, hovered, &motion(cx), Instant::now());
        cx.notify();
    }

    fn show_lock(&mut self, cx: &mut Context<Self>) {
        let look = self.afloat.show_lock(&motion(cx), Instant::now());
        self.lock_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(look).await;
            let _ = this.update(cx, |this, cx| {
                this.afloat.drop_lock(&motion(cx), Instant::now());
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn size(&self, cx: &App) -> WidgetSize {
        // One that goes away is no longer in the config: it keeps its look.
        if let Some(laid) = self.laid.filter(|_| self.afloat.leaving) {
            return laid.size;
        }
        Store::of(cx).config.desktop_widget(self.kind).map(|w| w.size).unwrap_or_default()
    }

    fn locked(&self, cx: &App) -> bool {
        if self.afloat.leaving {
            return self.was_locked == Some(true);
        }
        Store::of(cx).config.desktop_widget(self.kind).is_some_and(|w| w.locked)
    }

    fn card_width(&self, cx: &App) -> f32 {
        self.size(cx).width_for(self.kind) * Theme::widget(cx).tokens().ui_scale
    }

    fn card_height(&self, cx: &App) -> f32 {
        self.size(cx).height_for(self.kind) * Theme::widget(cx).tokens().ui_scale
    }

    fn moving(&self) -> bool {
        self.drag.as_ref().is_some_and(|d| d.active)
    }

    /// Places the window around the card (size, scale, menu and place changes). Waits while the
    /// card is moved: the drop lays it out once.
    fn relayout(&mut self, cx: &mut Context<Self>) {
        if self.moving() {
            return;
        }
        let zoom = Theme::widget(cx).tokens().ui_scale;
        let card = (self.card_width(cx), self.card_height(cx));
        let menu = self.menu.as_ref().map(|m| (m.at.0, m.at.1, m.size.0, m.size.1));
        let pad = pad(card, menu, zoom);
        let scale = self.surface.scale();
        // A bigger size or interface size, or a drop past a screen edge, never leaves the card
        // off its display.
        let work = platform::work_area(self.surface.raw_handle());
        let rect = Frame::new(self.card_at.0, self.card_at.1, to_physical(card.0, scale), to_physical(card.1, scale));
        let area = Frame::new(work.left, work.top, work.width(), work.height());
        self.card_at = desktop::clamp_into(rect, area);
        let size = self.size(cx);
        let shape = Shape { x: self.card_at.0 as f32, y: self.card_at.1 as f32, w: card.0, h: card.1 };
        if let (Some((x, y)), Some(laid)) = (self.dropped.take(), &mut self.laid) {
            (laid.shape.x, laid.shape.y) = (x as f32, y as f32);
            self.glide(Laid { size, shape }, true, cx);
        } else {
            self.glide(Laid { size, shape }, false, cx);
        }
        self.afloat.enter(self.ghost, &motion(cx), Instant::now());
        let (mut x, mut y, mut right, mut bottom) = shape.window(&pad, scale);
        if let Some(resize) = &self.resize {
            // Room for the whole way at once: resizing the window on every frame would flicker.
            let from = resize.from.shape;
            let old = from.window(&self::pad((from.w, from.h), None, zoom), scale);
            (x, y, right, bottom) = (x.min(old.0), y.min(old.1), right.max(old.2), bottom.max(old.3));
        }
        let rect = (x, y, right - x, bottom - y);
        self.inset = ((self.card_at.0 - x) as f32 / scale, (self.card_at.1 - y) as f32 / scale);
        if self.placed != Some((rect, scale)) {
            self.placed = Some((rect, scale));
            // Outside this update, or GPUI misses the new size (see `Surface::place_exact`).
            let surface = self.surface.clone();
            cx.spawn(async move |_, _| surface.place_exact(rect.0, rect.1, rect.2, rect.3)).detach();
        }
        cx.notify();
    }

    /// Lays the card out at `to`: a new size, and a card just `dropped`, glide there from where the
    /// card is now. Anything else (a new place, interface size or DPI) applies at once.
    fn glide(&mut self, to: Laid, dropped: bool, cx: &mut Context<Self>) {
        let now = Instant::now();
        let before = self.laid.replace(to);
        let Some(before) = before.filter(|b| b.size != to.size || (dropped && b.shape != to.shape)) else { return };
        let shown = match &self.resize {
            Some(resize) => Laid { size: resize.content(before.size, now).0, shape: resize.shape(before.shape, now) },
            None => before,
        };
        let over = if before.size == to.size { DurationToken::Fast } else { DurationToken::Normal };
        let transition = Transition::of(&motion(cx), over, EasingToken::Enter);
        if transition.duration.is_zero() || self.ghost || !self.surface.is_visible() {
            self.resize = None;
            return;
        }
        self.resize = Some(Resize { from: shown, start: now, transition });
        self.resize_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(transition.duration).await;
            let _ = this.update(cx, |this, cx| this.end_resize(cx));
        }));
    }

    /// The card takes its new size now, and the window gives back the room it no longer needs.
    fn end_resize(&mut self, cx: &mut Context<Self>) {
        if self.resize.take().is_some() {
            self.resize_task = None;
            self.relayout(cx);
        }
    }

    /// Hides the window (a ghost that went back over the hub).
    pub fn hide(&self) {
        self.surface.hide();
    }

    /// Shows a hidden window again.
    pub fn show(&self, window: &mut Window) {
        self.surface.show(window);
    }

    // ---- Menu -------------------------------------------------------------------------------------

    fn entries(&self, target: Option<MenuTarget>, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let kind = self.kind;
        let desktop = move |f: fn(&mut Desktop, WidgetKind, &mut Context<Desktop>)| {
            move |_: &mut Window, cx: &mut App| {
                if let Some(desktop) = Desktop::get(cx) {
                    desktop.update(cx, |d, cx| f(d, kind, cx));
                }
            }
        };
        let mut entries = Vec::new();
        if let Some(target) = target {
            entries.push(MenuEntry::new(t(cx, target.label_key()), move |_, cx| target.clone().open(cx)));
        }
        if crate::hub::has_settings(kind) {
            let entry = MenuEntry::new(t(cx, "widgets.settings"), move |_, cx| {
                cx.global::<Inputs>().send(Input::Hub(HubRequest::WidgetSettings(kind)));
            });
            entries.push(if entries.is_empty() { entry } else { entry.separated() });
        }
        let locked = self.locked(cx);
        let lock_entry = MenuEntry::new(
            t(cx, if locked { "widgets.desktop.unlock" } else { "widgets.desktop.lock" }),
            desktop(Desktop::toggle_lock),
        );
        entries.push(if entries.is_empty() { lock_entry } else { lock_entry.separated() });
        let current = self.size(cx);
        for size in WidgetSize::ALL.into_iter().filter(|s| *s != current) {
            entries.push(MenuEntry::new(t(cx, super::size_label(size)), move |_, cx| {
                if let Some(desktop) = Desktop::get(cx) {
                    desktop.update(cx, |d, cx| d.set_size(kind, size, cx));
                }
            }));
        }
        entries.push(
            MenuEntry::new(t(cx, "widgets.desktop.returnToPanel"), move |_, cx| {
                crate::hub::edit(cx, |config| config.return_to_panel(kind));
            })
            .separated(),
        );
        entries.push(MenuEntry::new(t(cx, "widgets.menu.removeFromDesktop"), move |_, cx| {
            Desktop::remove_from_desktop(kind, cx);
        }));
        entries
    }

    /// Opens the widget menu at `at` (window px): the window grows so the menu fits on the side of
    /// the card that has room on screen, and takes the foreground so keys and a click elsewhere
    /// reach the menu.
    fn open_menu(&mut self, at: Point<Pixels>, target: Option<MenuTarget>, cx: &mut Context<Self>) {
        // The right click that closes the menu must not open it again.
        if zuno_ui::components::just_dismissed(&"desktop-menu".into(), cx) {
            return;
        }
        if self.ghost || self.afloat.leaving || self.moving() {
            return;
        }
        self.end_resize(cx);
        let zoom = Theme::widget(cx).tokens().ui_scale;
        let (rows, seps) = menu_counts(target.is_some(), crate::hub::has_settings(self.kind));
        let size = (MENU_WIDTH * zoom, (MENU_CHROME + rows as f32 * MENU_ROW + seps as f32 * MENU_SEPARATOR) * zoom);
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
        self.menu = Some(Menu { open: true, at: (x, y), size, target });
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
        let exit = motion(cx).duration(DurationToken::Faster);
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
        if self.ghost || self.afloat.leaving || self.menu.as_ref().is_some_and(|m| m.open) {
            return;
        }
        if self.locked(cx) {
            self.refused = platform::cursor_pos();
            cx.notify();
            return;
        }
        // A move whose release never arrived ends here.
        self.drop_card(cx);
        self.end_resize(cx);
        let Some(cursor) = platform::cursor_pos() else { return };
        let Some(((x, y, _, _), _)) = self.placed else { return };
        let others = Desktop::get(cx).map(|d| d.read(cx).card_rects(self.kind, cx)).unwrap_or_default();
        let rect = self.card_rect(cx);
        self.drag = Some(Move {
            cursor,
            card: self.card_at,
            size: (rect.width, rect.height),
            offset: (x - self.card_at.0, y - self.card_at.1),
            scale: self.surface.scale(),
            active: false,
            magnets: Default::default(),
            task: None,
            displays: native::displays(),
            others,
        });
        cx.notify();
    }

    /// While the card moves only the window does: once lifted it is frozen on its last frame (no
    /// relayout, no redraw, live content waits), and it floats over every window until it is
    /// dropped.
    fn pointer_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            // The release went elsewhere (focus or capture changed mid-move).
            self.drop_card(cx);
            return;
        }
        let Some(cursor) = platform::cursor_pos() else { return };
        let threshold = DRAG_THRESHOLD * self.surface.scale();
        let far = |from: (i32, i32)| (cursor.0 - from.0).abs().max((cursor.1 - from.1).abs()) as f32 >= threshold;
        if self.refused.take_if(|from| far(*from)).is_some() {
            self.show_lock(cx);
        }
        self.follow(cursor, cx);
    }

    /// Moves the held card with the pointer at `cursor` (screen px).
    fn follow(&mut self, cursor: (i32, i32), cx: &mut Context<Self>) {
        let theme = Theme::widget(cx);
        let (zoom, m) = (theme.tokens().ui_scale, theme.tokens().motion.clone());
        let Some(drag) = self.drag.as_mut() else { return };
        let (dx, dy) = (cursor.0 - drag.cursor.0, cursor.1 - drag.cursor.1);
        if !drag.active {
            let reach = DRAG_THRESHOLD * drag.scale;
            if ((dx * dx + dy * dy) as f32) < reach * reach {
                return;
            }
            drag.active = true;
            self.surface.set_floating(true);
            self.lift(cx);
            self.freeze_lifted(m.duration(DurationToken::Faster), cx);
        }
        let Some(drag) = self.drag.as_mut() else { return };
        let moved = Frame::new(drag.card.0 + dx, drag.card.1 + dy, drag.size.0, drag.size.1);
        let work = drag
            .displays
            .iter()
            .find(|d| d.bounds.contains_point(cursor.0, cursor.1))
            .or(drag.displays.first())
            .map_or(moved, |d| d.work);
        let (reach, gap) = (to_physical(SNAP * zoom, drag.scale), to_physical(GAP * zoom, drag.scale));
        let (x, y) = desktop::snap(moved, work, &drag.others, reach, gap);
        let now = Instant::now();
        let at = (drag.magnets.0.at(moved.x, x, &m, now), drag.magnets.1.at(moved.y, y, &m, now));
        self.card_at = (x, y);
        if self.dropped.replace(at) != Some(at) {
            self.surface.move_to(at.0 + drag.offset.0, at.1 + drag.offset.1);
        }
        if (drag.magnets.0.running(now) || drag.magnets.1.running(now)) && drag.task.is_none() {
            drag.task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(STEP).await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(drag) = &mut this.drag {
                        drag.task = None;
                        if let Some(cursor) = platform::cursor_pos() {
                            this.follow(cursor, cx);
                        }
                    }
                });
            }));
        }
    }

    /// Freezes the held card on its lifted look.
    fn freeze_lifted(&mut self, lifting: Duration, cx: &mut Context<Self>) {
        let pressed = self.drag.as_ref().map(|d| d.cursor);
        cx.spawn(async move |this, cx| {
            // A little longer, so the last step has been drawn.
            cx.background_executor().timer(lifting + 4 * STEP).await;
            let _ = this.update(cx, |this, _| {
                if this.moving() && this.drag.as_ref().map(|d| d.cursor) == pressed {
                    this.surface.freeze();
                }
            });
        })
        .detach();
    }

    /// Capture phase, so the click that ends a move never reaches a control of the card.
    fn release(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.moving() {
            cx.stop_propagation();
        }
        self.drop_card(cx);
    }

    /// Ends a press or a move. A moved card goes back to the bottom of the z-order, then (outside
    /// this update, as the thaw may resize the window for a new DPI) is laid out once, clamped
    /// into its display's work area and saved there, and draws its content again.
    fn drop_card(&mut self, cx: &mut Context<Self>) {
        if self.refused.take().is_some() {
            cx.notify();
        }
        let Some(drag) = self.drag.take() else { return };
        cx.notify();
        if !drag.active {
            return;
        }
        self.surface.set_floating(false);
        // The window is wherever the move left it: place it again even if the card ends where
        // it started.
        self.placed = None;
        let surface = self.surface.clone();
        cx.spawn(async move |this, cx| {
            surface.thaw();
            let _ = this.update(cx, |this, cx| {
                this.lift(cx);
                this.relayout(cx);
                let (kind, rect) = (this.kind, this.card_rect(cx));
                if let Some(desktop) = Desktop::get(cx) {
                    desktop.update(cx, |d, cx| d.save_place(kind, rect, cx));
                }
            });
        })
        .detach();
    }
}

impl Render for WidgetWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Bodies register arrow-key targets for the hub; a widget window takes no keys there.
        let nav = cx.default_global::<NavTargets>().0.len();
        let theme = Theme::widget(cx).clone();
        let c = &theme.tokens().colors;
        let zoom = theme.tokens().ui_scale;
        let target = (self.size(cx), self.card_width(cx), self.card_height(cx));

        let rescaled = self.placed.is_some_and(|(_, s)| (s - self.surface.scale()).abs() > f32::EPSILON);
        let resized = self.laid.is_some_and(|l| (l.size, l.shape.w, l.shape.h) != target);
        if rescaled || resized {
            cx.defer_in(window, |this, _, cx| this.relayout(cx));
        }
        // The card stays as laid out until the window has been placed for a new size.
        let (mut widget_size, mut card_width, mut card_height) =
            self.laid.map_or(target, |l| (l.size, l.shape.w, l.shape.h));
        let (mut left, mut top) = self.inset;
        let mut content = 1.0;
        if let (Some(resize), Some(laid)) = (&self.resize, self.laid) {
            let now = Instant::now();
            let shape = resize.shape(laid.shape, now);
            let scale = self.surface.scale();
            left += (shape.x - laid.shape.x) / scale;
            top += (shape.y - laid.shape.y) / scale;
            (card_width, card_height) = (shape.w, shape.h);
            // The Music cards scale as one piece.
            if self.kind != WidgetKind::Media {
                (widget_size, content) = resize.content(laid.size, now);
            }
            window.request_animation_frame();
        }

        let locked = self.locked(cx);
        if self.was_locked.replace(locked).is_some_and(|was| was != locked) {
            cx.defer_in(window, |this, _, cx| {
                this.show_lock(cx);
                this.lift(cx);
            });
        }
        let now = Instant::now();
        if self.afloat.running(now) {
            window.request_animation_frame();
        }
        top += self.afloat.offset(now) * zoom;

        let label = t(cx, spec(self.kind).label);
        let view = cx.entity().downgrade();
        let on_menu: TargetMenuAction = Rc::new(move |at, target, _, cx| {
            let _ = view.update(cx, |this, cx| this.open_menu(at, target, cx));
        });
        let own =
            self.view.as_ref().and_then(|v| own_card(v, CardPlace::Desktop(widget_size), on_menu.clone(), window, cx));
        let body: Vec<AnyElement> = match &self.view {
            Some(view) if own.is_none() => {
                let host = Host::Desktop(self.surface.raw_handle());
                let live = Live {
                    media: self.media.as_ref(),
                    art: &mut self.art,
                    host,
                    actions: &self.actions,
                    on_menu: &on_menu,
                    width: card_width / zoom,
                };
                body(view, widget_size, live, window, cx)
            }
            _ => Vec::new(),
        };
        let card = WidgetCard::new(SharedString::from(format!("desktop:{}", spec(self.kind).key)), label)
            .size(widget_size)
            .fill_height()
            .on_menu(move |at, window, cx| on_menu(at, None, window, cx));
        let radius = match self.kind {
            // A kind that draws its own card rounds it itself.
            _ if own.is_some() => theme.corners(super::own_radius(self.kind, widget_size)),
            WidgetKind::Media => {
                theme.corners(media::card_radius(Host::Desktop(self.surface.raw_handle()), self.media.as_ref(), cx))
            }
            // The designed board has its own radius.
            WidgetKind::GameReminders | WidgetKind::RunningSets if widget_size == WidgetSize::Large => {
                theme.corners(14.0)
            }
            _ => theme.card_radius(),
        };
        let mut card = super::dress(card, self.kind, radius);
        for child in body {
            card = card.child(child);
        }
        let card = own.unwrap_or_else(|| card.into_any_element());
        let backdrop = if content < 1.0 { super::backdrop(self.kind, &theme, cx) } else { c.card_solid };
        let shadow = theme.elevation(self.afloat.shadow(now), c.shadow_popup);
        let opacity = self.afloat.opacity(now);
        let corner = theme.px(radius);
        // The Focus scene paints all of its card.
        let glass = self.kind != WidgetKind::Focus && {
            let cut = Cut {
                bounds: [left, top, card_width, card_height],
                below: 0.0,
                radius: f32::from(corner),
                outlines: Vec::new(),
                shoulder: 0.0,
                opacity,
            };
            self.behind.show(theme.tokens(), [c.card_solid; 2], cut, window)
        };
        let cast = glass.then(|| {
            let at = div().absolute().left(px(left)).top(px(top)).w(px(card_width)).h(px(card_height));
            at.opacity(opacity).child(hollow_shadow(shadow.clone(), corner))
        });
        let card = div()
            .id("desktop-card")
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(card_width))
            .h(px(card_height))
            .overflow_hidden()
            .rounded(corner)
            // Card tints of dark themes are see-through: the desktop must not show through.
            .when(!glass, |el| el.bg(hsla(backdrop)).shadow(vec![shadow]))
            .opacity(opacity)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hovered = *hovered;
                this.lift(cx);
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_menu(e.position, None, cx);
                }),
            )
            .child(div().size_full().when(content < 1.0, |el| el.opacity(content)).child(card))
            .children((self.afloat.lock(now) > 0.0).then(|| {
                let shown = self.afloat.lock(now);
                let side = LOCK * zoom * (0.8 + 0.2 * shown);
                div()
                    .absolute()
                    .left(px((card_width - side) / 2.0))
                    .top(px((card_height - side) / 2.0))
                    .size(px(side))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(side / 2.0))
                    .bg(hsla(c.surface_solid))
                    .shadow(vec![theme.ring(c.card_stroke), theme.elevation(Elevation::DESKTOP, c.shadow_popup)])
                    .opacity(shown)
                    .child(Glyph::new("lock").size(18.0).color(hsla(c.text_primary)))
            }));

        let menu = self.menu.as_ref().map(|menu| {
            let at = point(px(self.inset.0 + menu.at.0), px(self.inset.1 + menu.at.1));
            let view = cx.entity().downgrade();
            let entries = self.entries(menu.target.clone(), cx);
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
            // Live numbers keep their width while they tick.
            .numeric()
            .text_size(theme.text_size(TextSize::Body))
            .text_color(hsla(c.text_primary))
            .children(cast)
            .child(card)
            .children(menu)
            .when(self.drag.is_some() || self.refused.is_some(), |el| {
                el.child(window_pointer(cx.entity().downgrade(), Self::pointer_move, Some(Self::release)))
            })
    }
}

fn motion(cx: &App) -> Motion {
    Theme::widget(cx).tokens().motion.clone()
}

/// Exact `(rows, separators)` produced by [`WidgetWindow::entries`] for sizing the popup window.
fn menu_counts(has_target: bool, has_settings: bool) -> (usize, usize) {
    // Lock/Unlock, 2 other sizes, Return to panel, Remove from desktop (+ target & Settings).
    let rows = 5 + usize::from(has_target) + usize::from(has_settings);
    // Separator before Return to panel (+ after target and after Settings when present).
    let seps = 1 + usize::from(has_target) + usize::from(has_settings);
    (rows, seps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_menu_counts_match_all_target_and_settings_combinations() {
        assert_eq!(menu_counts(false, false), (5, 1));
        assert_eq!(menu_counts(false, true), (6, 2));
        assert_eq!(menu_counts(true, false), (6, 2));
        assert_eq!(menu_counts(true, true), (7, 3));
    }

    #[test]
    fn the_window_width_and_height_are_rounded_the_same_way_wherever_asked() {
        let mut differs = false;
        for scale in [1.0, 1.25, 1.35, 1.5, 1.75, 2.0] {
            for zoom in [0.9, 1.0, 1.1, 1.25, 1.4] {
                for dim in (200..700).map(|d| d as f32 * zoom) {
                    let pad = pad((dim, dim), None, zoom);
                    let placed_w = window_width(dim, &pad, scale);
                    let placed_h = window_height(dim, &pad, scale);
                    assert_eq!(window_width(dim, &pad, scale), placed_w);
                    assert_eq!(window_height(dim, &pad, scale), placed_h);
                    differs |= placed_w != to_physical(dim + pad.left + pad.right, scale);
                }
            }
        }
        assert!(differs, "summing the pads before rounding really is off by a pixel somewhere");
    }

    #[test]
    fn a_resize_starts_and_ends_on_its_cards_and_swaps_the_content_once() {
        let small = Laid { size: WidgetSize::Small, shape: Shape { x: 100.0, y: 50.0, w: 208.0, h: 260.0 } };
        let large = Shape { x: 80.0, y: 50.0, w: 300.0, h: 374.0 };
        let transition = Transition {
            duration: std::time::Duration::from_millis(100),
            easing: zuno_core::tokens::CubicBezier::LINEAR,
        };
        let start = Instant::now();
        let resize = Resize { from: small, start, transition };
        let at = |ms| start + std::time::Duration::from_millis(ms);
        assert_eq!(resize.shape(large, at(0)), small.shape);
        assert_eq!(resize.shape(large, at(50)), Shape { x: 90.0, y: 50.0, w: 254.0, h: 317.0 });
        assert_eq!(resize.shape(large, at(100)), large);
        assert_eq!(resize.content(WidgetSize::Large, at(0)), (WidgetSize::Small, 1.0));
        assert_eq!(resize.content(WidgetSize::Large, at(35)).0, WidgetSize::Large);
        assert_eq!(resize.content(WidgetSize::Large, at(100)), (WidgetSize::Large, 1.0));
    }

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
}

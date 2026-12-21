//! What the dock draws each frame: the D2 slab (one outline: gradient, lower-half sheen, 1 px rim
//! light) morphing out of the notch, the content clipped to the live body, the row (Open Zuno,
//! section dots, app slots, wells) laid out by [`super::layout`], the hover label and the card.
//! Pointer hover is hit-tested against that same layout, so the pointer gate and the label
//! grace work exactly like the Tauri dock.

use std::time::{Duration, Instant};

use zuno_core::{
    dock::view::DockView,
    tokens::sizes::{WELL_HEIGHT, WELL_PAD_X},
    widgets::WidgetKind,
};
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Context, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, PathBuilder, Pixels, Point, Render, Role,
    ScrollEvent, SharedString, StatefulInteractiveElement as _, Styled as _, TextRun, Window, canvas, div, img,
    linear_color_stop, linear_gradient, point, prelude::FluentBuilder as _, px, size,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Glyph, ItemKind},
    i18n::{t, t_with},
    motion::{Transition, animate},
    style::{Numeric as _, mix, press_scale},
    theme::hsla,
};

use super::{
    Control, Dock, DockTheme, Gate, Mode,
    flyout::{self, Card, Kind},
    layout::{self, Content, PartKind},
    motion::MotionExt as _,
    netflyout::Which,
    shape::{self, Stops},
};
use crate::state::Store;

/// Parts that slide to their new place when the section changes (the apps fade in instead).
pub const FLIP_PARTS: [PartKind; 15] = [
    PartKind::Left,
    PartKind::Divider,
    PartKind::WellsDivider,
    PartKind::Renewal,
    PartKind::Running,
    PartKind::Focus,
    PartKind::Usage,
    PartKind::OpenApps,
    PartKind::Discord,
    PartKind::Games,
    PartKind::Agents,
    PartKind::Github,
    PartKind::Status,
    PartKind::Media,
    PartKind::Actions,
];

const DOT_ACTIVE_DIAMETER: f32 = 6.0;
const DOT_INACTIVE_DIAMETER: f32 = 4.5;
const DOT_GAP: f32 = 4.5;
/// With more than three sets the two outer dots always reach the adjacent sets.
fn visible_sections(count: usize, active: usize) -> Vec<usize> {
    if count <= 3 {
        return (0..count).collect();
    }
    vec![(active + count - 1) % count, active, (active + 1) % count]
}

/// Width of `text` in CSS px at `size` px, measured as it is drawn: at `weight`, with tabular
/// digits when `numeric` ([`zuno_ui::style::Numeric`]). The text system measures at the unscaled
/// size; the interface size scales every length alike.
pub fn text_width(text: &str, size: f32, weight: FontWeight, numeric: bool, window: &Window, cx: &App) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let font = DockTheme::of(cx).numeric_font(weight, numeric);
    let run = TextRun {
        len: text.len(),
        font,
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().layout_line(SharedString::from(text.to_string()), px(size), &[run], None);
    f32::from(line.width)
}

pub fn item_kind(kind: &str) -> ItemKind {
    match kind {
        "folder" => ItemKind::Folder,
        "script" => ItemKind::Script,
        _ => ItemKind::App,
    }
}

/// The green "live" dot of running things.
pub fn live_dot(theme: &Theme) -> Div {
    let c = &theme.tokens().colors;
    div()
        .flex_none()
        .size(theme.px(6.0))
        .mr(theme.px(4.0))
        .rounded(theme.px(3.0))
        .bg(hsla(c.success))
        .shadow(theme.shadows(&theme.tokens().shadows.success))
}

/// What the row holds. Every well has a fixed width: nothing here is measured.
pub fn content(view: &DockView, cx: &App) -> Content {
    Content {
        apps: view.section().map_or(0, |s| s.items.len()),
        #[cfg(feature = "game-reminders")]
        games: super::games::width(view),
        #[cfg(not(feature = "game-reminders"))]
        games: None,
        renewal: super::subs::width(view),
        running: view.running_set.is_some(),
        #[cfg(feature = "focus")]
        focus: view.focus.is_some(),
        #[cfg(not(feature = "focus"))]
        focus: false,
        usage: usage_width(cx),
        #[cfg(feature = "agents")]
        agents: super::agents::width(cx),
        #[cfg(not(feature = "agents"))]
        agents: None,
        github: super::netflyout::github_width(cx),
        status: super::netflyout::status_width(cx),
        open_apps: super::open_apps::well_width(cx),
        discord: super::discord::well_width(cx),
        media: super::media::measure(view.media.as_ref(), cx),
        actions: super::zuno_actions::count(view),
        well_order: Store::of(cx).config.dock.widget_order.clone(),
    }
}

#[cfg(feature = "agent-usage")]
fn usage_width(cx: &App) -> Option<f32> {
    crate::widgets::kinds::agent_usage::dock::width(cx)
}

#[cfg(not(feature = "agent-usage"))]
fn usage_width(_: &App) -> Option<f32> {
    None
}

fn gradient(stops: Stops, alpha: f32) -> zuno_shell::gpui::Background {
    linear_gradient(
        180.,
        linear_color_stop(hsla(stops.from.0.with_opacity(alpha)), stops.from.1),
        linear_color_stop(hsla(stops.to.0.with_opacity(alpha)), stops.to.1),
    )
}

/// `pts` drawn by a canvas whose top left is at `origin` in the window.
fn points(pts: &[(f32, f32)], origin: Point<Pixels>) -> Vec<Point<Pixels>> {
    pts.iter().map(|&(x, y)| point(origin.x + px(x), origin.y + px(y))).collect()
}

/// Bounds in logical px.
fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
}

fn contains(b: &Bounds<Pixels>, p: Point<Pixels>) -> bool {
    b.contains(&p)
}

/// Clips `b` horizontally to `[lo, hi]`, returning `None` if `<= 0.5` px remain visible.
pub(super) fn clip_rect_x(b: Bounds<Pixels>, lo: f32, hi: f32) -> Option<Bounds<Pixels>> {
    let x0 = f32::from(b.origin.x).max(lo);
    let x1 = f32::from(b.origin.x + b.size.width).min(hi);
    let w = x1 - x0;
    (w > 0.5).then(|| Bounds::new(point(px(x0), b.origin.y), size(px(w), b.size.height)))
}

/// Clips every scrollable control hit rectangle to `[lo, hi]` and drops controls completely
/// scrolled out of view. Pinned controls (`Open`, `Dot(_)`) remain untouched.
pub(super) fn clip_hits(hits: &mut Vec<(Control, Bounds<Pixels>)>, lo: f32, hi: f32) {
    hits.retain_mut(|(control, bounds)| {
        if control.is_pinned() {
            return true;
        }
        match clip_rect_x(*bounds, lo, hi) {
            Some(clipped) => {
                *bounds = clipped;
                true
            }
            None => false,
        }
    });
}

fn part_of_flyout(kind: Kind) -> PartKind {
    match kind {
        Kind::OpenApps => PartKind::OpenApps,
        Kind::Focus => PartKind::Focus,
        Kind::Media => PartKind::Media,
        Kind::Discord => PartKind::Discord,
        Kind::Usage => PartKind::Usage,
        Kind::Actions => PartKind::Actions,
        Kind::Games => PartKind::Games,
        Kind::Agents => PartKind::Agents,
        Kind::Subs => PartKind::Renewal,
        Kind::Net(Which::Github) => PartKind::Github,
        Kind::Net(Which::Status) => PartKind::Status,
    }
}

impl Dock {
    pub(super) fn hot(&self, control: Control) -> bool {
        self.pointer_on == Some(control) || self.hovered == Some(control)
    }

    pub(super) fn active(&self, control: Control) -> bool {
        self.pressed == Some(control) && self.pointer_on == Some(control)
    }

    pub(super) fn hit(&self, at: Point<Pixels>) -> Option<Control> {
        self.hits.iter().find(|(_, b)| contains(b, at)).map(|(c, _)| *c)
    }

    fn pointer_moved(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.well_drag_active() {
            return;
        }
        match self.gate {
            Gate::Closed => return,
            Gate::Armed(previous) => {
                self.gate = if previous.is_some_and(|p| p != at) { Gate::Open } else { Gate::Armed(Some(at)) };
                if self.gate != Gate::Open {
                    return;
                }
            }
            Gate::Open => {}
        }
        if self.mode != Mode::Expanded {
            return;
        }
        #[cfg(feature = "game-reminders")]
        self.games_pointer(at);
        #[cfg(feature = "agents")]
        self.agents_pointer(at);
        self.subs_pointer(at);
        self.net_pointer(at);
        self.holds_pointer(at);
        let hit = self.hit(at);
        self.actions_pointer(hit, at, cx);
        if hit == self.pointer_on {
            return;
        }
        let old = self.pointer_on.take();
        self.pointer_on = hit;
        let old_kind = old.and_then(Kind::of);
        let new_kind = hit.and_then(Kind::of);
        if old_kind != new_kind {
            self.cancel_preview_intent();
        }
        if let Some(old) = old {
            self.clear_tip(old, new_kind, cx);
        }
        if let Some(control) = hit {
            if let Some(kind) = new_kind {
                self.hover_preview_control(control, kind, cx);
            } else {
                let anchor =
                    self.hits.iter().find(|(c, _)| *c == control).map_or(0.0, |(_, b)| f32::from(b.center().x));
                self.show_tip(control, anchor, cx);
            }
        }
        cx.notify();
    }

    /// FLIP offset of a part during a section switch.
    fn flip(&self, kind: PartKind, theme: &Theme, now: Instant) -> f32 {
        let Some(switch) = &self.switch else { return 0.0 };
        let Some(&(_, dx)) = switch.offsets.iter().find(|(k, _)| *k == kind) else { return 0.0 };
        let m = &theme.tokens().motion;
        let fast = m.duration_fast();
        if fast.is_zero() {
            return 0.0;
        }
        let t = (now.saturating_duration_since(switch.at).as_secs_f32() / fast.as_secs_f32()).min(1.0);
        dx * (1.0 - m.enter.ease(t))
    }

    fn press_of(&self, control: Control, theme: &Theme, window: &mut Window) -> f32 {
        let normal = theme.tokens().motion.duration_normal();
        match self.presses.iter().find(|(c, _)| *c == control) {
            Some((_, at)) if at.elapsed() < normal => {
                window.request_animation_frame();
                press_scale(at.elapsed(), normal, theme)
            }
            _ => 1.0,
        }
    }
}

impl Dock {
    /// Today's usage under the well while its preview shows, with the room it takes.
    #[cfg(feature = "agent-usage")]
    fn usage_preview(&mut self, anchor: f32, body_h: f32, theme: &Theme, window: &Window, cx: &App) -> Option<Card> {
        use crate::widgets::kinds::agent_usage::dock as usage;
        if !self.flyouts.shows(Kind::Usage) {
            return None;
        }
        let z = theme.tokens().ui_scale;
        let (width, height) = (usage::PREVIEW_WIDTH * z, usage::PREVIEW_HEIGHT * z);
        let at = flyout::slot(anchor, width, body_h, self.screen_width(window), z);
        let bounds = Bounds::new(at, size(px(width), px(height)));
        self.usage.set_area(flyout::card_region(bounds, body_h, z));
        Some(Card::new(usage::preview(theme.clone(), cx).into_any_element(), bounds, theme))
    }

    #[cfg(not(feature = "agent-usage"))]
    fn usage_preview(&mut self, _: f32, _: f32, _: &Theme, _: &Window, _: &App) -> Option<Card> {
        None
    }

    fn close_flyout_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        match kind {
            Kind::OpenApps => self.close_apps_preview(cx),
            #[cfg(feature = "focus")]
            Kind::Focus => self.close_focus_preview(),
            #[cfg(not(feature = "focus"))]
            Kind::Focus => {}
            Kind::Media => self.close_preview(),
            Kind::Discord => {
                self.discord.close(&self.notch, super::TIMER_DISCORD);
            }
            Kind::Usage => {
                self.usage.close(&self.notch, super::TIMER_USAGE);
            }
            Kind::Actions => self.actions_close(cx),
            #[cfg(feature = "game-reminders")]
            Kind::Games => self.close_games(cx),
            #[cfg(not(feature = "game-reminders"))]
            Kind::Games => {}
            #[cfg(feature = "agents")]
            Kind::Agents => self.close_agents(cx),
            #[cfg(not(feature = "agents"))]
            Kind::Agents => {}
            Kind::Subs => self.close_subs(cx),
            Kind::Net(_) => self.close_net(cx),
        }
    }
}

impl Dock {
    /// The preview that should show now: the one of the well under the pointer when it is open,
    /// else the first open one. An open app card leaves room only for the Open apps and Focus ones.
    pub(super) fn wanted_flyout(&self) -> Option<Kind> {
        if self.well_menu.is_some() || self.well_drag_active() {
            return None;
        }
        let mut open = Vec::with_capacity(2);
        if self.apps_preview_open() {
            open.push(Kind::OpenApps);
        }
        if self.focus_preview.is_some() {
            open.push(Kind::Focus);
        }
        if self.card.is_none() {
            let held = [
                (self.preview_open(), Kind::Media),
                (self.discord.open, Kind::Discord),
                (self.usage.open, Kind::Usage),
                (self.actions_open(), Kind::Actions),
            ];
            open.extend(held.into_iter().filter(|(on, _)| *on).map(|(_, kind)| kind));
            #[cfg(feature = "game-reminders")]
            if self.games.open {
                open.push(Kind::Games);
            }
            #[cfg(feature = "agents")]
            if self.agents.open {
                open.push(Kind::Agents);
            }
            if self.subs.open {
                open.push(Kind::Subs);
            }
            open.extend(self.net.open.map(Kind::Net));
        }
        let pointed = self.pointer_on.and_then(Kind::of).filter(|kind| open.contains(kind));
        pointed.or_else(|| open.first().copied())
    }
}

impl Render for Dock {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_offset(window);
        let hovered = window.is_window_hovered();
        if hovered != self.window_hovered {
            self.window_hovered = hovered;
            self.pointer(hovered, window, cx);
        }
        let now = Instant::now();
        let theme = DockTheme::of(cx).clone();
        let tokens = theme.tokens();
        let (z, dpr) = (tokens.ui_scale, window.scale_factor());
        let screen_w = self.screen_width(window);
        let mut row_content = self.row_content(cx);
        let mut row = layout::row(&row_content);
        let full = self.full_outline(&row, window, cx);
        let max_scroll = self.max_scroll(&row, &full, z);
        self.clamp_scroll(max_scroll, now);
        let content_left = full.left + full.shoulder;
        let hit_lo = content_left + layout::PINNED_W * z;
        let hit_hi = content_left + (full.width - 2.0 * full.shoulder).max(0.0);
        let drag_auto_scrolling = self.step_drag_auto_scroll(hit_lo, hit_hi, max_scroll, z, now, window, cx);
        if drag_auto_scrolling {
            row_content = self.row_content(cx);
            row = layout::row(&row_content);
        }
        let scroll_x = self.scroll_x.at(now);
        let scroll_animating = self.scroll_x.running(now);
        self.prune_well_offsets(now);
        let wells_animating = self.well_offsets_running(now);
        let dragging_well = self.active_well_drag().map(|d| (d.kind, d.drag_x));
        let drag_kind = dragging_well.map(|(k, _)| k);
        let drag_active = drag_kind.is_some();
        let m = tokens.motion.clone();
        // Not while a show waits for its first frame: it starts from the capsule.
        if self.mode == Mode::Expanded && self.show.is_none() && self.morph.target() != full {
            // The content changed width (a widget appeared, a section switched): the surface follows.
            let curve = super::motion::Curve::new(Duration::ZERO, m.duration_fast(), m.enter);
            self.morph.retarget(full, curve, now);
        }
        let visible = self.mode == Mode::Expanded || self.leaving;
        if visible {
            self.arm_show(window, cx);
        }
        let outline = self.morph.at(now).clamp_to_screen(screen_w);
        let finite = self.show.is_some()
            || self.morph.running(now)
            || self.content.running(now)
            || self.surface_alpha.running(now)
            || self.switch.is_some();
        if self.gate == Gate::Closed && self.mode == Mode::Expanded && !finite {
            self.gate = Gate::Armed(None);
        }
        if !self.first_paint_logged {
            self.first_paint_logged = true;
            window.on_next_frame(|_, _| crate::perf::log("dock first frame presented"));
        }
        if visible && let Some(mark) = self.pending_frame_mark.take() {
            window.on_next_frame(move |_, _| {
                crate::perf::log(&format!("reveal → first dock frame {:.1} ms", mark.elapsed().as_secs_f64() * 1000.0))
            });
        }
        if !visible {
            self.hits.clear();
            self.music.well = None;
            self.sync_natives(&full, None, None, true, window, cx);
            return div().id("dock").size_full().into_any_element();
        }

        let c = &tokens.colors;
        let look = &tokens.dock;
        let body_h = full.height;
        let mut hits: Vec<(Control, Bounds<Pixels>)> = Vec::new();
        let mut children: Vec<AnyElement> = Vec::new();

        // ---- Slab ----
        let alpha = self.surface_alpha.at(now);
        let slab = shape::slab(c.surface_solid, c.surface_top, outline.height, full.height);
        let sheen = shape::sheen(c.sheen, outline.height, full.height);
        let rim = look.rim;
        let decoration_theme = theme.clone();
        children.push(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let pts = points(&outline.points(), bounds.origin);
                    let mut fill = PathBuilder::fill();
                    fill.add_polygon(&pts, true);
                    if let Ok(path) = fill.build() {
                        window.paint_path(path, gradient(slab, alpha));
                    }
                    if let Some(sheen) = sheen {
                        let mut fill = PathBuilder::fill();
                        fill.add_polygon(&pts, true);
                        if let Ok(path) = fill.build() {
                            window.paint_path(path, gradient(sheen, alpha));
                        }
                    }
                    if let Some(interior) = outline.decoration_bounds() {
                        let [left, top, width, height] = interior;
                        let mut artwork = rect(left, top, width, height);
                        artwork.origin += bounds.origin;
                        let opacity = (outline.height / full.height.max(1.0)).clamp(0.0, 1.0);
                        zuno_ui::surface::paint_dock(window, artwork, decoration_theme.tokens(), alpha * opacity);
                    }
                    let mut stroke = PathBuilder::stroke(px(1.0));
                    stroke.add_polygon(&points(&outline.rim(), bounds.origin), outline.rim_closed());
                    if let Ok(path) = stroke.build() {
                        window.paint_path(path, hsla(rim.with_opacity(alpha)));
                    }
                },
            )
            .absolute()
            .left_0()
            .top_0()
            .size_full()
            .into_any_element(),
        );

        // ---- Content, clipped to the live body ----
        let (b0, b1) = outline.body();
        let u = move |v: f32| v * z;
        let mut pinned_parts: Vec<AnyElement> = Vec::new();
        let mut parts: Vec<AnyElement> = Vec::new();
        let inline = self.inline_index();
        let hover = Transition::hover(cx);
        let enter_fast = Transition::enter(cx);
        let faster_enter =
            Transition::token(cx, zuno_core::tokens::DurationToken::Faster, zuno_core::tokens::EasingToken::Enter);
        let glow_color = c.accent_glow;
        let x_of = |kind: PartKind, this: &Self| -> Option<(f32, f32)> {
            let p = row.part(kind)?;
            if let Some((active_kind, drag_x)) = dragging_well
                && kind.widget_kind() == Some(active_kind)
            {
                return Some((drag_x - scroll_x, u(p.width)));
            }
            let well_dx = kind.widget_kind().map_or(0.0, |wk| this.well_offset(wk, now));
            let scroll_dx = if kind.is_pinned() { 0.0 } else { -scroll_x };
            Some((content_left + u(p.x) + scroll_dx + this.flip(kind, &theme, now) + well_dx, u(p.width)))
        };

        // Open Zuno + section dots (pinned on the left).
        if let Some((x0, _)) = x_of(PartKind::Left, self) {
            let hot = self.hot(Control::Open);
            let t_hover = animate("open-hover", f32::from(u8::from(hot)), hover, window, cx);
            let g_scale = animate("open-scale", if hot { 1.12 } else { 1.0 }, enter_fast, window, cx);
            let press = animate("open-press", if self.active(Control::Open) { 0.9 } else { 1.0 }, hover, window, cx);
            let (cx0, cy0) = (x0 + u(16.0), body_h / 2.0);
            let glow_size = u(36.0) * (1.0 + 0.08 * t_hover) * press;
            let glow = self.images.glow(glow_color, (u(36.0) * dpr).round() as u32, (u(36.0) * dpr).round() as u32);
            let side = u(32.0) * press;
            pinned_parts.push(
                div()
                    .id("open")
                    .role(Role::Button)
                    .aria_label(t(cx, "dock.openZuno"))
                    .absolute()
                    .left(px(cx0 - glow_size / 2.0))
                    .top(px(cy0 - glow_size / 2.0))
                    .size(px(glow_size))
                    .child(img(glow).absolute().left_0().top_0().size(px(glow_size)).opacity(0.32 * t_hover))
                    .child(
                        div()
                            .absolute()
                            .left(px((glow_size - side) / 2.0))
                            .top(px((glow_size - side) / 2.0))
                            .size(px(side))
                            .rounded(theme.radius_control())
                            .bg(hsla(
                                if self.active(Control::Open) { c.subtle_pressed } else { c.subtle_hover }
                                    .with_opacity(t_hover),
                            )),
                    )
                    .child(
                        div().absolute().size_full().flex().items_center().justify_center().child(
                            Glyph::new("apps")
                                .size(20.0 * g_scale * press)
                                .color(hsla(c.glyph))
                                .on(self.hovered == Some(Control::Open))
                                .animated("open-glyph"),
                        ),
                    )
                    .into_any_element(),
            );
            hits.push((Control::Open, rect(x0, body_h / 2.0 - u(16.0), u(32.0), u(32.0))));
            // Pagination dots: uniform circles centered horizontally in the 10 px column.
            let visible = visible_sections(self.view.sections.len(), self.view.active);
            let n = visible.len();
            let (active_d, inactive_d, gap) = (DOT_ACTIVE_DIAMETER, DOT_INACTIVE_DIAMETER, DOT_GAP);
            let diameters: Vec<f32> = visible
                .iter()
                .map(|&i| {
                    let target = if i == self.view.active { active_d } else { inactive_d };
                    animate(("dot-d", i), target, enter_fast, window, cx)
                })
                .collect();
            let total = diameters.iter().sum::<f32>() + gap * n.saturating_sub(1) as f32;
            let mut y = body_h / 2.0 - u(total) / 2.0;
            let dot_x = x0 + u(layout::DOTS_X + layout::DOTS_W / 2.0);
            let hit_pad = (gap / 2.0).min(2.25);
            for (&i, &d) in visible.iter().zip(&diameters) {
                let control = Control::Dot(i);
                let hot = self.hot(control);
                let active = i == self.view.active;
                let hs = animate(("dot-s", i), if hot { 1.20 } else { 1.0 }, enter_fast, window, cx);
                let ht = animate(("dot-c", i), f32::from(u8::from(hot)), enter_fast, window, cx);
                let color = if active { hsla(c.accent) } else { mix(hsla(c.section_dot), hsla(c.text_secondary), ht) };
                let side = u(d) * hs;
                let center_y = y + u(d) / 2.0;
                let name = self.view.sections[i].name.clone();
                pinned_parts.push(
                    div()
                        .id(("dot", i))
                        .role(Role::Button)
                        .aria_label(t_with(cx, "dock.section.switch", &[("name", &name)]))
                        .absolute()
                        .left(px(dot_x - side / 2.0))
                        .top(px(center_y - side / 2.0))
                        .w(px(side))
                        .h(px(side))
                        .rounded(px(side / 2.0))
                        .bg(color)
                        .when_active(active, |d| d.shadow(theme.shadows(&tokens.shadows.indicator)))
                        .into_any_element(),
                );
                // A bigger hit target than the dot, without changing the layout.
                hits.push((control, rect(dot_x - u(8.0), y - u(hit_pad), u(16.0), u(d + 2.0 * hit_pad))));
                y += u(d + gap);
            }
        }

        // Engraved dividers: the left divider stays pinned, the wells divider scrolls with the strip.
        for kind in [PartKind::Divider, PartKind::WellsDivider] {
            if let Some((x, _)) = x_of(kind, self) {
                let target = if kind.is_pinned() { &mut pinned_parts } else { &mut parts };
                target.push(
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(body_h / 2.0 - u(10.0)))
                        .w(px(u(2.0)))
                        .h(px(u(20.0)))
                        .flex()
                        .child(div().w(px(u(1.0))).h_full().bg(hsla(look.divider[0])))
                        .child(div().w(px(u(1.0))).h_full().bg(hsla(look.divider[1])))
                        .into_any_element(),
                );
            }
        }

        // App slots (or the `+` of an empty section).
        if let Some((ax, _)) = x_of(PartKind::Apps, self) {
            let (fade, dy) = match &self.switch {
                Some(s) if !m.duration_fast().is_zero() => {
                    let t =
                        (now.saturating_duration_since(s.at).as_secs_f32() / m.duration_fast().as_secs_f32()).min(1.0);
                    (t, u(5.0) * (1.0 - t))
                }
                _ => (1.0, 0.0),
            };
            let items = self.view.section().map(|s| s.items.clone()).unwrap_or_default();
            let scheme = tokens.scheme;
            for (i, item) in items.iter().enumerate() {
                let control = Control::Item(i);
                let rel = inline.map_or(0, |at| i as isize - at as isize);
                let push = match rel.unsigned_abs() {
                    _ if inline.is_none() => 0.0,
                    1 => 10.0 * rel.signum() as f32,
                    2 => 4.0 * rel.signum() as f32,
                    _ => 0.0,
                };
                let push = animate(("push", i), push, faster_enter, window, cx);
                let sx = ax + u(i as f32 * (layout::SLOT_W + layout::SLOT_GAP) + push);
                let sy = body_h / 2.0 - u(layout::SLOT_H / 2.0) + dy;
                let hot = self.hot(control);
                let labelled = inline == Some(i);
                let near = inline.is_some() && rel.unsigned_abs() == 1;
                let scale_target = if inline.is_some() {
                    if near { 0.88 } else { 1.0 }
                } else if hot {
                    1.12
                } else {
                    1.0
                };
                let hover_scale = animate(
                    ("slot-scale", i),
                    scale_target,
                    if inline.is_some() { faster_enter } else { enter_fast },
                    window,
                    cx,
                );
                let lift = animate(("slot-lift", i), if labelled { -4.0 } else { 0.0 }, faster_enter, window, cx);
                let dim = animate(("slot-dim", i), if near { 0.75 } else { 1.0 }, hover, window, cx);
                let glow_t = animate(("slot-glow", i), f32::from(u8::from(hot)), hover, window, cx);
                let glow_s = animate(("slot-glow-s", i), if hot { 1.1 } else { 1.0 }, enter_fast, window, cx);
                let k = hover_scale * self.press_of(control, &theme, window);
                let icon = u(24.0) * k;
                let (icx, icy) = (sx + u(19.0), sy + u(18.0) + u(lift));
                let mut slot = div()
                    .id(("slot", i))
                    .role(Role::Button)
                    .aria_label(if item.running {
                        t_with(cx, "dock.item.running", &[("name", &item.name)])
                    } else {
                        item.name.clone().into()
                    })
                    .absolute()
                    .left_0()
                    .top_0()
                    .size_full()
                    .opacity(fade);
                // Ambient glow behind a hovered icon.
                let (gw, gh) = (u(42.0) * glow_s, u(44.0) * glow_s);
                let glow = self.images.glow(glow_color, (u(42.0) * dpr).round() as u32, (u(44.0) * dpr).round() as u32);
                slot = slot.child(
                    img(glow)
                        .absolute()
                        .left(px(sx + u(19.0) - gw / 2.0))
                        .top(px(sy + u(20.0) - gh / 2.0))
                        .w(px(gw))
                        .h(px(gh))
                        .opacity(0.36 * glow_t),
                );
                if item.active {
                    slot = slot.child(
                        div()
                            .absolute()
                            .left(px(sx))
                            .top(px(sy))
                            .w(px(u(layout::SLOT_W)))
                            .h(px(u(layout::SLOT_H)))
                            .rounded(theme.radius_control())
                            .bg(hsla(c.subtle_hover)),
                    );
                }
                if let (Some(stem), "app") = (&item.icon, item.kind) {
                    let device = (u(24.0) * dpr).round() as u32;
                    let shadows = if hot { look.icon_shadow_hover } else { look.icon_shadow };
                    if let Some((image, margin)) = self.images.icon_shadow(stem, scheme, device, hot, &shadows, z * dpr)
                    {
                        let side = (device + 2 * margin) as f32 / dpr * (icon / u(24.0));
                        slot = slot.child(
                            img(image)
                                .absolute()
                                .left(px(icx - side / 2.0))
                                .top(px(icy - side / 2.0))
                                .size(px(side))
                                .opacity(dim),
                        );
                    }
                }
                slot = slot.child(
                    div()
                        .absolute()
                        .left(px(icx - icon / 2.0))
                        .top(px(icy - icon / 2.0))
                        .size(px(icon))
                        .opacity(dim)
                        .child(AppIcon::new(item_kind(item.kind), item.icon.clone().map(Into::into)).size(24.0 * k)),
                );
                let ind_w = animate(("ind", i), if item.active { 14.0 } else { 6.0 }, enter_fast, window, cx);
                let ind_alpha = animate(("ind-a", i), if labelled || near { 0.0 } else { 1.0 }, hover, window, cx);
                if item.running || item.active {
                    let color = if item.active { c.accent } else { c.text_tertiary };
                    slot = slot.child(
                        div()
                            .absolute()
                            .left(px(sx + u(19.0 - ind_w / 2.0)))
                            .top(px(sy + u(33.0)))
                            .w(px(u(ind_w)))
                            .h(px(u(3.0)))
                            .rounded(px(u(2.0)))
                            .bg(hsla(color))
                            .opacity(ind_alpha)
                            .when_active(item.active, |d| d.shadow(theme.shadows(&tokens.shadows.indicator))),
                    );
                }
                if inline.is_some() {
                    let t_label = animate(("inline", i), f32::from(u8::from(labelled)), faster_enter, window, cx);
                    if t_label > 0.001 {
                        slot = slot.child(
                            div()
                                .absolute()
                                .left(px(sx + u(19.0) - u(32.0)))
                                .w(px(u(64.0)))
                                .top(px(sy + u(27.0) + u(3.0) * (1.0 - t_label)))
                                .flex()
                                .justify_center()
                                .opacity(t_label)
                                .child(
                                    div()
                                        .max_w(px(u(64.0)))
                                        .truncate()
                                        .text_size(px(u(10.0)))
                                        .line_height(px(u(12.0)))
                                        .font_weight(theme.semibold())
                                        .text_color(hsla(c.text_primary))
                                        .child(item.name.clone()),
                                ),
                        );
                    }
                }
                parts.push(slot.into_any_element());
                hits.push((control, rect(sx - u(push), sy - dy, u(layout::SLOT_W), u(layout::SLOT_H))));
            }
            if items.is_empty() {
                let control = Control::Add;
                let hot = self.hot(control);
                let t_hover = animate("add-hover", f32::from(u8::from(hot)), hover, window, cx);
                let g_scale = animate("add-scale", if hot { 1.12 } else { 1.0 }, enter_fast, window, cx);
                let press = animate("add-press", if self.active(control) { 0.9 } else { 1.0 }, hover, window, cx);
                let sy = body_h / 2.0 - u(20.0);
                let glow = self.images.glow(glow_color, (u(42.0) * dpr).round() as u32, (u(44.0) * dpr).round() as u32);
                let (gw, gh) = (u(42.0) * (1.0 + 0.08 * t_hover), u(44.0) * (1.0 + 0.08 * t_hover));
                parts.push(
                    div()
                        .id("add")
                        .role(Role::Button)
                        .aria_label(t(cx, "dock.addApps"))
                        .absolute()
                        .left_0()
                        .top_0()
                        .size_full()
                        .opacity(fade)
                        .child(
                            img(glow)
                                .absolute()
                                .left(px(ax + u(19.0) - gw / 2.0))
                                .top(px(sy + u(20.0) - gh / 2.0))
                                .w(px(gw))
                                .h(px(gh))
                                .opacity(0.32 * t_hover),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(px(ax + u(19.0) * (1.0 - press)))
                                .top(px(sy + u(20.0) * (1.0 - press)))
                                .w(px(u(38.0) * press))
                                .h(px(u(40.0) * press))
                                .rounded(theme.radius_control())
                                .bg(hsla(
                                    if self.active(control) { c.subtle_pressed } else { c.subtle_hover }
                                        .with_opacity(t_hover),
                                ))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    Glyph::new("plus")
                                        .size(24.0 * g_scale * press)
                                        .color(hsla(c.glyph))
                                        .on(self.hovered == Some(control))
                                        .animated("add-glyph"),
                                ),
                        )
                        .into_any_element(),
                );
                hits.push((control, rect(ax, sy, u(38.0), u(40.0))));
            }
        }

        // Wells: carved into the slab (the actively dragged well paints last so it slides above siblings).
        let well_y = body_h / 2.0 - u(WELL_HEIGHT / 2.0);
        let well = |x: f32, w: f32, theme: &Theme| {
            div()
                .absolute()
                .left(px(x))
                .top(px(well_y))
                .w(px(w))
                .h(px(u(WELL_HEIGHT)))
                .rounded(px(u(look.well_radius)))
                .overflow_hidden()
                .bg(hsla(look.well))
                .text_color(hsla(theme.tokens().colors.text_primary))
        };
        // Above the artwork glow: soft shadow along the top, a light lip along the bottom.
        let carve = || {
            div()
                .absolute()
                .left_0()
                .top_0()
                .size_full()
                .rounded(px(u(look.well_radius)))
                .shadow(theme.shadows(&look.well_shadows))
        };
        let mut dragged_el: Option<AnyElement> = None;
        let lines = |title: SharedString, sub: Div, width: f32| {
            div()
                .absolute()
                .top(px(u(4.0)))
                .w(px(u(width)))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(u(13.0)))
                        .text_size(px(u(11.0)))
                        .line_height(px(u(13.0)))
                        .font_weight(theme.semibold())
                        .truncate()
                        .child(title),
                )
                .child(
                    sub.h(px(u(13.0)))
                        .text_size(px(u(10.0)))
                        .line_height(px(u(13.0)))
                        .text_color(hsla(c.text_secondary)),
                )
        };
        let mut subs_anchor = 0.0;
        if let Some((x, w)) = x_of(PartKind::Renewal, self)
            && let Some(inner) = self.subs_well(&theme, cx)
        {
            subs_anchor = x + w / 2.0;
            push_well(
                &mut parts,
                &mut dragged_el,
                drag_kind,
                WidgetKind::Subscriptions,
                well(x, w, &theme)
                    .id("renewal")
                    .role(Role::Group)
                    .aria_label(inner.label)
                    .child(inner.content)
                    .child(carve())
                    .into_any_element(),
            );
            hits.push((Control::Renewal, rect(x, well_y, w, u(WELL_HEIGHT))));
        }
        if let (Some(r), Some((x, w))) = (self.view.running_set.clone(), x_of(PartKind::Running, self)) {
            let text_w = layout::RUNNING_TEXT;
            let detail = t_with(cx, "widgets.running.detail", &[("open", &r.open), ("total", &r.total)]);
            let minis = r.items.iter().enumerate().map(|(i, g)| {
                let (col, row_i) = ((i % 2) as f32, (i / 2) as f32);
                div()
                    .absolute()
                    .left(px(u(3.0 + col * 11.0)))
                    .top(px(u(3.0 + row_i * 11.0)))
                    .child(AppIcon::new(item_kind(g.kind), g.icon.clone().map(Into::into)).size(9.0))
            });
            push_well(
                &mut parts,
                &mut dragged_el,
                drag_kind,
                WidgetKind::RunningSets,
                well(x, w, &theme)
                    .id("running")
                    .role(Role::Group)
                    .aria_label(SharedString::from(r.name.clone()))
                    .child(
                        div()
                            .absolute()
                            .left(px(u(WELL_PAD_X)))
                            .top(px(u(6.0)))
                            .size(px(u(22.0)))
                            .rounded(px(u(6.0)))
                            .bg(theme.gradient(&tokens.gradients.card))
                            .shadow(vec![theme.ring(c.card_stroke)])
                            .children(minis),
                    )
                    .child(
                        lines(
                            r.name.clone().into(),
                            div().flex().items_center().child(live_dot(&theme)).child(div().truncate().child(detail)),
                            text_w,
                        )
                        .left(px(u(layout::RUNNING_TEXT_X))),
                    )
                    .child(carve())
                    .into_any_element(),
            );
            hits.push((Control::Running, rect(x, well_y, w, u(WELL_HEIGHT))));
        }
        self.music.well = None;
        #[cfg(feature = "focus")]
        if let (Some(data), Some((x, w))) = (self.view.focus.clone(), x_of(PartKind::Focus, self)) {
            let el = well(x, w, &theme).id("focus").role(Role::Group);
            let (el, targets) = self.focus_well(el, &data, &theme, window, cx);
            for (control, bx, by, bw, bh) in targets {
                hits.push((control, rect(x + bx, well_y + by, bw, bh)));
            }
            push_well(&mut parts, &mut dragged_el, drag_kind, WidgetKind::Focus, el.child(carve()).into_any_element());
        }
        #[cfg(feature = "game-reminders")]
        let mut games_anchor = 0.0;
        #[cfg(feature = "game-reminders")]
        let mut games_animating = false;
        #[cfg(not(feature = "game-reminders"))]
        let games_animating = false;
        #[cfg(feature = "game-reminders")]
        if let Some((x, w)) = x_of(PartKind::Games, self)
            && let Some(inner) = self.games_well(&theme, now, cx)
        {
            games_anchor = x + w / 2.0;
            games_animating = self.games.transition_running(now);
            push_well(
                &mut parts,
                &mut dragged_el,
                drag_kind,
                WidgetKind::GameReminders,
                well(x, w, &theme)
                    .id("games")
                    .role(Role::Group)
                    .aria_label(inner.label)
                    .child(inner.content)
                    .child(carve())
                    .into_any_element(),
            );
            // The button first: the first hit wins.
            if let Some((cx_, cy_, cw, ch)) = inner.check {
                hits.push((Control::GamesDone, rect(x + u(cx_), well_y + u(cy_), u(cw), u(ch))));
            }
            hits.push((Control::Games, rect(x, well_y, w, u(WELL_HEIGHT))));
        } else {
            self.games.reset_transition();
        }
        #[cfg(feature = "agent-usage")]
        if let Some((x, w)) = x_of(PartKind::Usage, self) {
            let inside = crate::widgets::kinds::agent_usage::dock::well(theme.clone(), WELL_HEIGHT, cx);
            push_well(
                &mut parts,
                &mut dragged_el,
                drag_kind,
                WidgetKind::AgentUsage,
                well(x, w, &theme)
                    .id("usage")
                    .role(Role::Group)
                    .aria_label(t(cx, "widgets.kind.agentUsage"))
                    .child(inside)
                    .child(carve())
                    .into_any_element(),
            );
            hits.push((Control::Usage, rect(x, well_y, w, u(WELL_HEIGHT))));
        }
        #[cfg(feature = "agents")]
        let mut agents_anchor = 0.0;
        #[cfg(feature = "agents")]
        if let Some((x, w)) = x_of(PartKind::Agents, self)
            && let Some((inside, label, buttons)) = self.agents_well(&theme, WELL_HEIGHT, cx)
        {
            agents_anchor = x + w / 2.0;
            push_well(
                &mut parts,
                &mut dragged_el,
                drag_kind,
                WidgetKind::Agents,
                well(x, w, &theme)
                    .id("agents")
                    .role(Role::Group)
                    .aria_label(label)
                    .child(inside)
                    .child(carve())
                    .into_any_element(),
            );
            // The buttons first: the first hit wins.
            if let Some((allow, deny)) = buttons {
                let side = crate::widgets::kinds::agents::dock::BUTTON_SIZE + 4.0;
                let y = well_y + u((WELL_HEIGHT - side) / 2.0);
                hits.push((Control::AgentsAllow, rect(x + u(allow - 2.0), y, u(side), u(side))));
                hits.push((Control::AgentsDeny, rect(x + u(deny - 2.0), y, u(side), u(side))));
            }
            hits.push((Control::Agents, rect(x, well_y, w, u(WELL_HEIGHT))));
        }
        if let Some((x, w)) = x_of(PartKind::OpenApps, self) {
            let el = well(x, w, &theme).id("open-apps").role(Role::Group).aria_label(t(cx, "widgets.kind.openApps"));
            push_well(
                &mut parts,
                &mut dragged_el,
                drag_kind,
                WidgetKind::OpenApps,
                self.open_apps_well(el, &theme, cx).child(carve()).into_any_element(),
            );
            hits.push((Control::OpenApps, rect(x, well_y, w, u(WELL_HEIGHT))));
        }
        if let Some((x, w)) = x_of(PartKind::Discord, self) {
            push_well(
                &mut parts,
                &mut dragged_el,
                drag_kind,
                WidgetKind::Discord,
                well(x, w, &theme)
                    .id("discord")
                    .role(Role::Group)
                    .aria_label(t(cx, "widgets.kind.discord"))
                    .child(self.discord_well(&theme, cx))
                    .child(carve())
                    .into_any_element(),
            );
            hits.push((Control::Discord, rect(x, well_y, w, u(WELL_HEIGHT))));
        }
        let mut net_anchors = [0.0f32; 2];
        for (i, which, kind, widget_kind, control) in [
            (0, Which::Github, PartKind::Github, WidgetKind::Github, Control::Github),
            (1, Which::Status, PartKind::Status, WidgetKind::ServiceStatus, Control::Status),
        ] {
            if let Some((x, w)) = x_of(kind, self)
                && let Some(inner) = self.net_well(which, &theme, window, cx)
            {
                net_anchors[i] = x + w / 2.0;
                push_well(
                    &mut parts,
                    &mut dragged_el,
                    drag_kind,
                    widget_kind,
                    well(x, w, &theme)
                        .id(("net-well", i))
                        .role(Role::Group)
                        .aria_label(inner.label)
                        .child(inner.content)
                        .child(carve())
                        .into_any_element(),
                );
                // The button first: the first hit wins.
                if let Some((bx, by, bw, bh)) = inner.button {
                    hits.push((Control::GithubRerun, rect(x + u(bx), well_y + u(by), u(bw), u(bh))));
                }
                hits.push((control, rect(x, well_y, w, u(WELL_HEIGHT))));
            }
        }
        if let (Some(media), Some((x, w))) = (self.view.media.clone(), x_of(PartKind::Media, self))
            && let Some(content_media) = row_content.media
        {
            let el =
                well(x, w, &theme).id("media").role(Role::Group).aria_label(SharedString::from(media.title.clone()));
            let el = self.media_well(el, &content_media, (x, well_y, w), &theme, &mut hits, window, cx);
            push_well(&mut parts, &mut dragged_el, drag_kind, WidgetKind::Media, el.child(carve()).into_any_element());
        }
        if !drag_active {
            parts.extend(self.well_feedback(&hits, &theme, look.well, look.well_radius * z));
        }
        if let Some((x, w)) = x_of(PartKind::Actions, self)
            && let Some(el) =
                self.actions_well(well(x, w, &theme), carve(), x, well_y, w, &theme, &mut hits, window, cx)
        {
            push_well(&mut parts, &mut dragged_el, drag_kind, WidgetKind::ZunoActions, el);
        }
        if let Some(el) = dragged_el {
            parts.push(el);
        }

        let content_alpha = self.content.at(now);
        // The clip is a rectangle: while the shape is narrower than the dock it keeps clear of the
        // round ends, so nothing ever shows outside the capsule. Scrollable parts clip inside the
        // region to the right of the pinned left divider.
        let inset = outline.corner.min((full.width - outline.width).max(0.0) / 2.0);
        let (b0, b1) = (b0 + inset, (b1 - inset).max(b0 + inset));
        let scroll_clip_l = x_of(PartKind::Divider, self).map_or(hit_lo, |(x, w)| x + w);
        let viewport_l = scroll_clip_l.clamp(b0, b1);
        let viewport_r = b1;
        children.push(
            div()
                .absolute()
                .left(px(b0))
                .top(px(outline.top))
                .w(px(b1 - b0))
                .h(px(outline.height))
                .overflow_hidden()
                .opacity(content_alpha)
                .child(div().absolute().left(px(-b0)).top_0().w(px(screen_w)).h(px(body_h)).children(pinned_parts))
                .child(
                    div()
                        .absolute()
                        .left(px(viewport_l - b0))
                        .top_0()
                        .w(px((viewport_r - viewport_l).max(0.0)))
                        .h(px(body_h))
                        .overflow_hidden()
                        .child(
                            div()
                                .absolute()
                                .left(px(-viewport_l))
                                .top_0()
                                .w(px(screen_w))
                                .h(px(body_h))
                                .children(parts),
                        ),
                )
                .into_any_element(),
        );

        // Clip scrollable control hits and Music wheel rect to the visible scroll viewport so
        // scrolled-out controls never steal hover, clicks or volume wheel events.
        clip_hits(&mut hits, hit_lo, hit_hi);
        self.music.well = self.music.well.and_then(|b| clip_rect_x(b, hit_lo, hit_hi));

        // ---- Previews under the wells, card or label ----
        let is_visible_part = |kind: PartKind, this: &Self| -> bool {
            let Some((x, w)) = x_of(kind, this) else { return false };
            (x + w).min(hit_hi) - x.max(hit_lo) > 0.5
        };
        if let Some(kind) = self.well_menu.as_ref().map(|m| m.kind)
            && !is_visible_part(PartKind::from_widget_kind(kind), self)
        {
            self.well_menu = None;
        }
        let mut extra = None;
        // Where the overlays are heading: the window must hold it before they get there.
        let mut reach = None;
        let mut overlay_animating = false;
        if self.mode == Mode::Expanded {
            let mut wanted = self.wanted_flyout();
            if let Some(kind) = wanted
                && !is_visible_part(part_of_flyout(kind), self)
            {
                self.close_flyout_kind(kind, cx);
                wanted = None;
            }
            self.flyouts.want(wanted, &m, now);
        } else if self.leaving {
            // The dock collapses: the card finishes its own fade out meanwhile (it is shorter
            // than the collapse), instead of vanishing with the first frame.
            self.flyouts.want(None, &m, now);
        } else {
            self.flyouts.clear();
        }
        let anchor_of = |kind: PartKind| x_of(kind, self).map(|(x, w)| x + w / 2.0);
        let (apps_anchor, actions_anchor) = (anchor_of(PartKind::OpenApps), anchor_of(PartKind::Actions));
        let (discord_anchor, usage_anchor) = (anchor_of(PartKind::Discord), anchor_of(PartKind::Usage));
        #[cfg(feature = "focus")]
        let focus_anchor = anchor_of(PartKind::Focus);
        let bottom = full.bottom();
        let mut contents = Vec::new();
        // Newest first: the wanted preview's card is where the shared card heads.
        for kind in self.flyouts.kinds() {
            let drawn = match kind {
                Kind::OpenApps => apps_anchor.and_then(|x| self.render_apps_preview(x, bottom, &theme, window, cx)),
                #[cfg(feature = "focus")]
                Kind::Focus => focus_anchor.and_then(|x| self.render_focus_preview(x, bottom, &theme, window, cx)),
                Kind::Media => self.render_preview(bottom, &theme, window, cx),
                Kind::Discord => discord_anchor.and_then(|x| self.discord_preview(x, bottom, &theme, window, cx)),
                Kind::Usage => usage_anchor.and_then(|x| self.usage_preview(x, bottom, &theme, window, cx)),
                Kind::Actions => {
                    actions_anchor.and_then(|x| self.render_actions_preview(x, bottom, &theme, window, cx))
                }
                #[cfg(feature = "game-reminders")]
                Kind::Games => self.render_games(games_anchor, bottom, &theme, window, cx),
                #[cfg(feature = "agents")]
                Kind::Agents => self.render_agents(agents_anchor, bottom, &theme, window, cx),
                Kind::Subs => self.render_subs(subs_anchor, bottom, &theme, window, cx),
                Kind::Net(which) => {
                    let anchor = net_anchors[usize::from(which == Which::Status)];
                    self.render_net(which, anchor, bottom, &theme, window, cx)
                }
                #[allow(unreachable_patterns)]
                _ => None,
            };
            if let Some(card) = drawn {
                if self.flyouts.wanted() == Some(kind) {
                    let well = well_of(kind, &hits, self.pointer_on, &card.bounds, full.top);
                    self.flyouts.aim(card.bounds, card.radius, well, z, &m, now);
                }
                contents.push((card, self.flyouts.alpha(kind, now)));
            }
        }
        if let Some(target) = self.flyouts.target() {
            reach = Some(flyout::card_region(target, bottom, z));
        }
        if let Some(frame) = self.flyouts.frame(now).filter(|_| !contents.is_empty()) {
            contents.reverse();
            children.push(flyout::draw(frame, contents, &theme));
            let region = self.flyouts.region(flyout::card_region(frame.bounds, bottom, z));
            extra = Some(flyout::union(extra, region));
        }
        overlay_animating |= self.flyouts.running(now);
        self.flyouts.prune(now);
        let suppress_overlays = self.well_menu.is_some() || drag_active;
        if let Some((el, bounds)) = self.render_well_menu(bottom, &theme, window, cx) {
            children.push(el);
            extra = Some(flyout::union(extra, bounds));
            reach = Some(flyout::union(reach, bounds));
        }
        // A wanted preview takes over from the label, which slides away under it instead of
        // vanishing; the app card only shows without a preview.
        let preview = self.flyouts.wanted().is_some();
        if !suppress_overlays && !preview && self.mode == Mode::Expanded && self.card.is_some() {
            let card_visible = self.card_item().is_none_or(|i| {
                let sx = content_left + u(row.slot_center(i) - layout::SLOT_W / 2.0) - scroll_x;
                (sx + u(layout::SLOT_W)).min(hit_hi) - sx.max(hit_lo) > 0.5
            });
            if !card_visible {
                self.close_card(cx);
            } else {
                let anchor = match self.card_item() {
                    Some(i) => content_left + u(row.slot_center(i)) - scroll_x,
                    None => content_left,
                };
                if let Some((el, bounds, animating)) = self.render_card(anchor, bottom, &theme, window, cx) {
                    children.push(el);
                    extra = Some(flyout::union(extra, bounds));
                    overlay_animating |= animating;
                }
            }
        } else if !suppress_overlays
            && let Some((el, bounds, animating)) = self.render_tip(&full, &theme, !preview, now, window, cx)
        {
            children.push(el);
            // Also while the dock collapses, so the label's own exit is not cut by the region.
            if visible {
                extra = Some(flyout::union(extra, bounds));
            }
            overlay_animating |= animating;
        }

        if self.mode == Mode::Expanded {
            for (_, bounds) in &mut hits {
                bounds.origin.y += px(full.top);
            }
            if let Some(well) = &mut self.music.well {
                well.origin.y += px(full.top);
            }
            self.hits = hits;
            if self.gate == Gate::Open && !drag_active && self.window_hovered {
                let at = super::platform::cursor_pos().map_or_else(
                    || self.on_screen(window.mouse_position()),
                    |(x, y)| {
                        let scale = window.scale_factor();
                        point(
                            px((x - self.monitor.rect.left) as f32 / scale),
                            px((y - self.monitor.rect.top) as f32 / scale),
                        )
                    },
                );
                if self.hit(at) != self.pointer_on {
                    self.hide_tooltip(cx);
                    self.pointer_moved(at, cx);
                }
            }
            if (scroll_x - self.last_scroll_x).abs() > 0.01 {
                self.last_scroll_x = scroll_x;
            }
        } else {
            self.hits = Vec::new();
            self.music.well = None;
        }
        self.body = Some(rect(full.left, full.top, full.width, body_h));
        let reach = match (reach, extra) {
            (Some(reach), Some(extra)) => Some(reach.union(&extra)),
            (reach, extra) => reach.or(extra),
        };
        self.sync_natives(&full, extra, reach, !(finite || overlay_animating || wells_animating), window, cx);
        // After `sync_natives`, which asks the window to grow for a card that just opened.
        self.flyouts.room(self.window_fits(window), &m, now);
        if finite || overlay_animating || games_animating || wells_animating || scroll_animating || drag_auto_scrolling
        {
            window.request_animation_frame();
        }

        let hand = !drag_active && self.pointer_on.is_some_and(|control| self.clickable(control, cx));
        div()
            .id("dock")
            .role(Role::Group)
            .aria_label(t(cx, "dock.label"))
            .size_full()
            .relative()
            .when_active(drag_active, |el| el.cursor_grabbing())
            .when_active(hand, |el| el.cursor_pointer())
            .font_family(theme.font_family())
            // Live numbers in the wells and previews keep their width while they tick.
            .numeric()
            .on_mouse_move(
                cx.listener(|this, e: &MouseMoveEvent, _, cx| this.pointer_moved(this.on_screen(e.position), cx)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    this.cancel_preview_intent();
                    this.close_well_menu(cx);
                    if this.gate == Gate::Open {
                        let at = this.on_screen(e.position);
                        let hit = this.hit(at);
                        this.pressed = hit;
                        if hit.is_none()
                            && this.body.is_some_and(|b| b.contains(&at))
                            && this.preview_mode(cx) == zuno_core::config::PreviewMode::Click
                        {
                            this.close_all_previews(cx);
                        }
                        if let Some(kind) = hit.and_then(super::menu::widget_of) {
                            this.arm_well_drag(kind, at, window, cx);
                        }
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, e: &MouseUpEvent, window, cx| {
                    if this.well_drag.is_some() {
                        let was_active = this.well_drag_active();
                        this.finish_well_drag(window, cx);
                        if was_active {
                            this.pressed = None;
                            return;
                        }
                    }
                    let pressed = this.pressed.take();
                    if pressed.is_some() && pressed == this.hit(this.on_screen(e.position)) {
                        this.click(pressed.unwrap_or(Control::Open), window, cx);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    this.cancel_preview_intent();
                    if this.well_drag_active() {
                        this.cancel_well_drag(window, cx);
                        return;
                    }
                    if this.gate != Gate::Closed {
                        this.well_right_click(this.on_screen(e.position), cx);
                    }
                }),
            )
            .on_scroll(cx.listener(|this, e: &ScrollEvent, window, cx| this.handle_scroll(e, window, cx)))
            .child(self.on_window(window).children(children))
            .when(self.well_drag.is_some(), |el| {
                el.child(crate::hub::ui::window_pointer(
                    cx.entity().downgrade(),
                    Self::well_drag_move,
                    Some(Self::well_drag_up),
                ))
            })
            .into_any_element()
    }
}

/// Places a well element into `parts`, or reserves it in `dragged` so it paints last (on top).
fn push_well(
    parts: &mut Vec<AnyElement>,
    dragged: &mut Option<AnyElement>,
    dragging: Option<WidgetKind>,
    kind: WidgetKind,
    el: AnyElement,
) {
    if dragging == Some(kind) {
        *dragged = Some(el);
    } else {
        parts.push(el);
    }
}

/// The well a `kind` preview opens from: the centre and the bottom (window px) of the control
/// under the pointer when it opens that preview, else of its first control; without one, the
/// card's own centre at the dock's bottom. `hits` are relative to the dock's top at `top`.
fn well_of(
    kind: Kind,
    hits: &[(Control, Bounds<Pixels>)],
    pointer: Option<Control>,
    card: &Bounds<Pixels>,
    top: f32,
) -> (f32, f32) {
    let of = |control: Control| Kind::of(control) == Some(kind);
    let hit = pointer
        .filter(|&c| of(c))
        .and_then(|c| hits.iter().find(|(h, _)| *h == c))
        .or_else(|| hits.iter().find(|(c, _)| of(*c)));
    match hit {
        Some((_, b)) => (f32::from(b.center().x), f32::from(b.bottom()) + top),
        None => (f32::from(card.center().x), f32::from(card.origin.y)),
    }
}

/// `when` that reads better next to style chains.
trait WhenActive: Sized {
    fn when_active(self, on: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if on { f(self) } else { self }
    }
}

impl<T: zuno_shell::gpui::Styled> WhenActive for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagination_dots_wrap_and_reach_every_section() {
        for n in 0..=3 {
            assert_eq!(visible_sections(n, 0), (0..n).collect::<Vec<_>>());
        }
        for n in [4, 9, 1000] {
            let mut index = 0;
            for expected in 0..n {
                let visible = visible_sections(n, index);
                assert_eq!(visible, [(expected + n - 1) % n, expected, (expected + 1) % n]);
                index = visible[2];
            }
            assert_eq!(index, 0);
        }
    }

    #[test]
    fn clip_hits_preserves_pinned_and_clips_or_drops_scrollable_controls() {
        let (lo, hi) = (100.0, 500.0);
        let mut hits = vec![
            (Control::Open, rect(20.0, 8.0, 32.0, 32.0)),
            (Control::Dot(0), rect(60.0, 12.0, 16.0, 12.0)),
            // Scrolled completely behind the pinned left cluster: dropped.
            (Control::Item(0), rect(40.0, 4.0, 38.0, 40.0)),
            // Partially behind the left edge: clipped to [100, 118].
            (Control::Item(1), rect(80.0, 4.0, 38.0, 40.0)),
            // Fully inside: unchanged.
            (Control::Item(2), rect(200.0, 4.0, 38.0, 40.0)),
            // Partially past the right edge: clipped to [470, 500].
            (Control::Media, rect(470.0, 7.0, 120.0, 34.0)),
            // Completely past the right edge: dropped.
            (Control::Discord, rect(500.0, 7.0, 114.0, 34.0)),
            // Barely touching (0.3 px): dropped.
            (Control::Running, rect(499.7, 7.0, 135.0, 34.0)),
        ];
        clip_hits(&mut hits, lo, hi);
        let controls: Vec<Control> = hits.iter().map(|(c, _)| *c).collect();
        assert_eq!(controls, vec![Control::Open, Control::Dot(0), Control::Item(1), Control::Item(2), Control::Media]);
        // Pinned controls keep original bounds outside [lo, hi].
        assert_eq!(hits[0].1, rect(20.0, 8.0, 32.0, 32.0));
        assert_eq!(hits[1].1, rect(60.0, 12.0, 16.0, 12.0));
        // Scrollable controls are strictly clipped to [lo, hi].
        assert_eq!(hits[2].1, rect(100.0, 4.0, 18.0, 40.0));
        assert_eq!(hits[3].1, rect(200.0, 4.0, 38.0, 40.0));
        assert_eq!(hits[4].1, rect(470.0, 7.0, 30.0, 34.0));
    }
}

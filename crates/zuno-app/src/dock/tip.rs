//! Hover labels (v12): one label under the dock for the control under the pointer, in the style
//! picked in Settings › Dock — T1 drip (default: the slab flows down into a tab that slides out
//! from under the body), T3 capsule (a glass capsule that pops in) or T4 inline (apps show their
//! name inside the slot, other controls use the capsule). Moving to another control never hides
//! the label: it outlives its control for a short grace and glides to the next one.

use std::time::{Duration, Instant};

use zuno_core::{config::TooltipStyle, tokens::Shadow};
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Context, FontWeight, IntoElement as _, ParentElement as _, PathBuilder, SharedString,
    Styled as _, Window, canvas, div, linear_color_stop, linear_gradient, point, px, size,
};
use zuno_ui::{
    Theme,
    i18n::t,
    i18n::t_with,
    theme::{box_shadow, hsla},
};

use super::{
    Control, Dock, Mode, TIMER_CARD, TIMER_GRACE, TIMER_TIP,
    motion::{Curve, MotionExt as _, Value},
    shape::Outline,
    view,
};

/// A label waits this long before it first appears.
const TOOLTIP_DELAY_MS: u32 = 100;
/// A label outlives its control this long, so moving to the next one glides it.
const TIP_GRACE_MS: u32 = 140;
/// Time to travel between a slot and the card, or across the gaps between inline slots.
const LEAVE_GRACE_MS: u32 = 250;
/// Resting this long on an app opens the rich card.
const CARD_DELAY_MS: u32 = 900;
/// Concave fillet where the drip meets the dock body, and its rounded lower corners.
const DRIP_FILLET: f32 = 10.0;
const DRIP_ROUND: f32 = 13.0;
const TIP_HEIGHT: f32 = 30.0;
const TIP_MARGIN: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tip {
    pub control: Control,
    /// Centre of the control, logical px of the window.
    pub anchor_x: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Drip,
    Capsule,
}

#[derive(Default)]
pub struct TipState {
    /// The control the pointer is on (or was on, during the grace).
    pub tip: Option<Tip>,
    pub visible: bool,
    /// What is drawn; kept while the label retracts after the pointer left.
    shown: Option<Tip>,
    presence: Value,
    left: Value,
    width: Value,
}

impl Default for Value {
    fn default() -> Self {
        Value::new(0.0)
    }
}

/// What a label says: the name, and for controls other than apps a detail.
pub fn text(dock: &Dock, control: Control, cx: &App) -> (SharedString, Option<SharedString>) {
    let view = &dock.view;
    match control {
        Control::Open => (t(cx, "dock.openZuno"), None),
        Control::Add => (t(cx, "dock.addApps"), None),
        Control::Dot(i) => {
            let name = view.sections.get(i).map(|s| s.name.clone()).unwrap_or_default();
            let count = view.sections.len();
            let sub = t_with(cx, "dock.section.position", &[("index", &(i + 1)), ("count", &count)]);
            (name.into(), Some(sub))
        }
        Control::Item(i) => {
            (view.section().and_then(|s| s.items.get(i)).map(|i| i.name.clone()).unwrap_or_default().into(), None)
        }
        Control::Renewal => match &view.renewal {
            Some(r) => (r.name.clone().into(), Some(view::renewal_label(r.days, cx))),
            None => (SharedString::default(), None),
        },
        Control::Running => match &view.running_set {
            Some(r) => (
                r.name.clone().into(),
                Some(t_with(cx, "widgets.running.detail", &[("open", &r.open), ("total", &r.total)])),
            ),
            None => (SharedString::default(), None),
        },
        Control::Track => match &view.media {
            Some(m) => (m.title.clone().into(), (!m.artist.is_empty()).then(|| m.artist.clone().into())),
            None => (SharedString::default(), None),
        },
        Control::Previous => (t(cx, "dock.media.previous"), None),
        Control::Next => (t(cx, "dock.media.next"), None),
        Control::PlayPause => {
            let playing = view.media.as_ref().is_some_and(|m| m.playing);
            (t(cx, if playing { "dock.media.pause" } else { "dock.media.play" }), None)
        }
    }
}

impl Dock {
    fn tip_style(&self) -> TooltipStyle {
        self.view.tooltip
    }

    pub(super) fn tip_kind(&self) -> Kind {
        if self.tip_style() == TooltipStyle::Drip { Kind::Drip } else { Kind::Capsule }
    }

    /// The inline label (T4) of the hovered app shows inside its slot.
    pub(super) fn inline_index(&self) -> Option<usize> {
        if self.tip_style() != TooltipStyle::Inline || !self.tip.visible || self.card_open() {
            return None;
        }
        match self.tip.tip?.control {
            Control::Item(i) => Some(i),
            _ => None,
        }
    }

    fn floating(&self) -> bool {
        let Some(tip) = self.tip.tip else { return false };
        let inline_item = self.tip_style() == TooltipStyle::Inline && matches!(tip.control, Control::Item(_));
        self.tip.visible && !self.card_open() && !inline_item
    }

    /// The pointer reached `control`.
    pub(super) fn show_tip(&mut self, control: Control, anchor_x: f32, cx: &mut Context<Self>) {
        if self.mode != Mode::Expanded || self.gate != super::Gate::Open {
            return;
        }
        self.notch.kill_timer(TIMER_GRACE);
        self.hovered = Some(control);
        let was_visible = self.tip.visible;
        self.tip.tip = Some(Tip { control, anchor_x });
        self.notch.kill_timer(TIMER_TIP);
        self.notch.kill_timer(TIMER_CARD);
        let item = matches!(control, Control::Item(_));
        if self.view.rich_card && item {
            // An open card follows the pointer to the next app at once; otherwise it waits.
            if self.card_open() {
                self.open_card(cx);
            } else {
                self.notch.set_timer(TIMER_CARD, CARD_DELAY_MS);
            }
        } else if self.card_open() {
            self.close_card(cx);
        }
        if !was_visible {
            self.notch.set_timer(TIMER_TIP, TOOLTIP_DELAY_MS);
        }
        cx.notify();
    }

    pub(super) fn tip_delay_elapsed(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Expanded && self.tip.tip.is_some() {
            self.tip.visible = true;
            cx.notify();
        }
    }

    /// The pointer left `control`: keep the label for a moment, it may only be crossing a gap.
    pub(super) fn clear_tip(&mut self, control: Control, cx: &mut Context<Self>) {
        if self.hovered != Some(control) {
            return;
        }
        self.notch.kill_timer(TIMER_CARD);
        let inline_item = self.tip_style() == TooltipStyle::Inline && matches!(control, Control::Item(_));
        self.start_grace(if self.card_open() || inline_item { LEAVE_GRACE_MS } else { TIP_GRACE_MS });
        cx.notify();
    }

    fn start_grace(&mut self, ms: u32) {
        self.notch.set_timer(TIMER_GRACE, ms);
    }

    pub(super) fn hide_tooltip(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_TIP);
        self.notch.kill_timer(TIMER_CARD);
        self.notch.kill_timer(TIMER_GRACE);
        self.tip.visible = false;
        self.tip.tip = None;
        self.close_card(cx);
        cx.notify();
    }

    pub(super) fn reset_hover(&mut self, cx: &mut Context<Self>) {
        if self.card_open() && self.mode == Mode::Expanded {
            // The pointer may be on its way into the card.
            self.start_grace(LEAVE_GRACE_MS);
            return;
        }
        self.hovered = None;
        self.hide_tooltip(cx);
    }

    /// The floating label (drip or capsule) and the window region it needs, or nothing.
    pub(super) fn render_tip(
        &mut self,
        full: &Outline,
        theme: &Theme,
        now: Instant,
        window: &mut Window,
        cx: &App,
    ) -> Option<(AnyElement, Bounds<zuno_shell::gpui::Pixels>, bool)> {
        let kind = self.tip_kind();
        let m = &theme.tokens().motion;
        let floating = self.floating();
        let was_shown = self.tip.shown.is_some() && self.tip.presence.at(now) > 0.001;
        if floating {
            self.tip.shown = self.tip.tip;
        }
        let curve = match (floating, kind) {
            (true, Kind::Drip) => Curve::new(Duration::ZERO, m.duration_fast(), m.enter),
            (true, Kind::Capsule) => Curve::new(Duration::ZERO, m.duration_fast(), m.spring),
            (false, _) => Curve::new(Duration::ZERO, m.duration_fast(), m.exit),
        };
        self.tip.presence.go(if floating { 1.0 } else { 0.0 }, curve, now);
        let p = self.tip.presence.at(now);
        if !floating && (p <= 0.001 || !m.enabled) {
            self.tip.shown = None;
            return None;
        }
        let shown = self.tip.shown?;
        let z = theme.tokens().ui_scale;
        let c = &theme.tokens().colors;
        let (label, sub) = text(self, shown.control, cx);
        let item = matches!(shown.control, Control::Item(_));
        let sub = sub.filter(|_| !item);
        let pad = if kind == Kind::Drip { DRIP_FILLET + 12.0 } else { 14.0 };
        let text_w = view::text_width(&label, 12.0, true, window, cx)
            + sub.as_ref().map_or(0.0, |s| 6.0 + view::text_width(s, 12.0, false, window, cx));
        let width_target = (text_w.ceil() + 2.0 * pad) * z;
        let left_target = match kind {
            Kind::Drip => {
                // The drip hangs from the straight bottom edge of the body, never from its corners.
                let lo = full.left + full.shoulder + full.corner;
                let hi = full.right() - full.shoulder - full.corner;
                let ideal = shown.anchor_x - width_target / 2.0;
                if hi - lo < width_target { ideal.round() } else { ideal.clamp(lo, hi - width_target).round() }
            }
            Kind::Capsule => {
                let window_w = f32::from(window.viewport_size().width);
                let max = (window_w - width_target - TIP_MARGIN * z).max(TIP_MARGIN * z);
                (shown.anchor_x - width_target / 2.0).clamp(TIP_MARGIN * z, max).round()
            }
        };
        let glide = Curve::new(Duration::ZERO, m.duration_fast(), m.enter);
        if was_shown && floating {
            self.tip.left.go(left_target, glide, now);
            self.tip.width.go(width_target, glide, now);
        } else if floating {
            self.tip.left.set(left_target);
            self.tip.width.set(width_target);
        }
        let (left, width) = (self.tip.left.at(now), self.tip.width.at(now));
        let animating = self.tip.presence.running(now) || self.tip.left.running(now) || self.tip.width.running(now);
        let body_h = full.height;
        let h = TIP_HEIGHT * z;
        let text = div()
            .absolute()
            .left_0()
            .top_0()
            .w(px(width))
            .h(px(h))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0 * z))
            .whitespace_nowrap()
            .text_size(px(12.0 * z))
            .text_color(hsla(c.text_primary))
            .child(div().font_weight(theme.semibold()).child(label))
            .children(sub.map(|s| div().font_weight(FontWeight::NORMAL).text_color(hsla(c.text_secondary)).child(s)));
        let (element, top) = match kind {
            Kind::Drip => {
                let top = body_h - z;
                let look = &theme.tokens().dock;
                let (joint, surface_top, rim) = (look.drip_joint, c.surface_top, look.rim);
                let blend = (look.drip_blend / TIP_HEIGHT).clamp(0.0, 1.0);
                let outline =
                    Outline { left: 0.0, width, height: h, shoulder: DRIP_FILLET * z, corner: DRIP_ROUND * z };
                let shadow = box_shadow(&Shadow { ..look.drip_shadow }, z);
                let body = div()
                    .absolute()
                    .left(px(40.0 * z))
                    .top(px(-(1.0 - p) * h))
                    .w(px(width))
                    .h(px(h))
                    // Offset by more than its blur: no shadow reaches above the joint.
                    .child(
                        div()
                            .absolute()
                            .left(px(outline.shoulder))
                            .top_0()
                            .w(px((width - 2.0 * outline.shoulder).max(0.0)))
                            .h(px(h))
                            .rounded_b(px(outline.corner))
                            .shadow(vec![shadow]),
                    )
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                let o = Outline { left: f32::from(bounds.origin.x), ..outline };
                                let y0 = f32::from(bounds.origin.y);
                                let pts: Vec<_> = o.points().iter().map(|&(x, y)| point(px(x), px(y + y0))).collect();
                                let mut fill = PathBuilder::fill();
                                fill.add_polygon(&pts, true);
                                if let Ok(path) = fill.build() {
                                    window.paint_path(
                                        path,
                                        linear_gradient(
                                            180.,
                                            linear_color_stop(hsla(joint), 0.0),
                                            linear_color_stop(hsla(surface_top), blend),
                                        ),
                                    );
                                }
                                let rim_pts: Vec<_> = o.rim().iter().map(|&(x, y)| point(px(x), px(y + y0))).collect();
                                let mut stroke = PathBuilder::stroke(px(1.0));
                                stroke.add_polygon(&rim_pts, false);
                                if let Ok(path) = stroke.build() {
                                    window.paint_path(path, hsla(rim));
                                }
                            },
                        )
                        .absolute()
                        .left_0()
                        .top_0()
                        .w(px(width))
                        .h(px(h)),
                    )
                    .child(text);
                let frame = div()
                    .absolute()
                    .left(px(left - 40.0 * z))
                    .top(px(top))
                    .w(px(width + 80.0 * z))
                    .h(px(h + 40.0 * z))
                    .overflow_hidden()
                    .child(body);
                (frame.into_any_element(), top)
            }
            Kind::Capsule => {
                let top = body_h + 10.0 * z;
                let entering = self.tip.presence.target() > 0.5;
                let (scale, dy) = if entering { (0.6 + 0.4 * p, 0.0) } else { (0.9 + 0.1 * p, -(1.0 - p) * 6.0 * z) };
                let (w, hh) = (width * scale, h * scale);
                let gradients = &theme.tokens().gradients;
                let body = div()
                    .absolute()
                    .left(px(left + (width - w) / 2.0))
                    .top(px(top + dy))
                    .w(px(w))
                    .h(px(hh))
                    .opacity(p.clamp(0.0, 1.0))
                    .rounded(px(15.0 * z * scale))
                    .bg(theme.gradient(&gradients.window_solid))
                    .shadow(vec![
                        theme.ring(c.card_stroke),
                        theme.shadow(&Shadow::inset(0.0, 1.0, 0.0, c.highlight)),
                        theme.shadow(&Shadow::new(0.0, 6.0, 16.0, c.shadow)),
                    ])
                    .child(
                        div()
                            .absolute()
                            .size_full()
                            .rounded(px(15.0 * z * scale))
                            .bg(theme.gradient(&theme.tokens().dock.sheen)),
                    )
                    .child(text.left(px((w - width) / 2.0)).top(px((hh - h) / 2.0)));
                (body.into_any_element(), top)
            }
        };
        if animating {
            window.request_animation_frame();
        }
        let extra = Bounds::new(
            point(px(left - 24.0 * z), px(top - 6.0 * z)),
            size(px(width + 48.0 * z), px(top - body_h + h + 22.0 * z)),
        );
        Some((element, extra, animating))
    }

    // ---- Rich hover card (v12 T5) ---------------------------------------------------------------

    pub(super) fn card_open(&self) -> bool {
        self.card.is_some()
    }
}

//! Hover labels (v12): one label under the dock for the control under the pointer, in the style
//! picked in Settings › Dock — T1 drip (default: the slab flows down into a tab that slides out
//! from under the body), T3 capsule (a glass capsule that pops in) or T4 inline (apps show their
//! name inside the slot, other controls use the capsule). Moving to another control never hides
//! the label: it outlives its control for a short grace and glides to the next one.

use std::time::{Duration, Instant};

use zuno_core::{
    config::{PreviewMode, TooltipStyle},
    tokens::Shadow,
};
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Context, FontWeight, IntoElement as _, ParentElement as _, PathBuilder, SharedString,
    Styled as _, Window, canvas, div, point, prelude::FluentBuilder as _, px, size,
};
use zuno_ui::{
    Theme,
    i18n::t,
    i18n::t_with,
    style::hollow_shadow,
    theme::{box_shadow, hsla},
};

use super::{
    Control, Dock, Mode, TIMER_CARD, TIMER_GRACE, TIMER_TIP,
    motion::{Curve, MotionExt as _, Value},
    shape::Outline,
    view,
};

/// A label waits this long before it first appears.
const TOOLTIP_DELAY_MS: u32 = super::tokens::TOOLTIP_OPEN_MS;
/// A label outlives its control this long, so moving to the next one glides it.
const TIP_GRACE_MS: u32 = super::tokens::TIP_GRACE_MS;
/// Time to travel between a slot and the card, or across the gaps between inline slots.
const LEAVE_GRACE_MS: u32 = super::tokens::LEAVE_GRACE_MS;
/// Resting this long on an app opens the rich card.
const CARD_DELAY_MS: u32 = super::tokens::APP_CARD_OPEN_MS;
/// Concave fillet where the drip meets the dock body, and its rounded lower corners.
const DRIP_FILLET: f32 = 10.0;
const DRIP_ROUND: f32 = 13.0;
const DRIP_INNER_PAD: f32 = 12.0;
const DRIP_INNER_PAD_MIN: f32 = 5.0;
const DRIP_PAD: f32 = DRIP_FILLET + DRIP_INNER_PAD;
const DRIP_PAD_MIN: f32 = DRIP_FILLET + DRIP_INNER_PAD_MIN;
const CAPSULE_PAD: f32 = 14.0;
const TIP_GAP: f32 = 6.0;
pub(super) const TIP_HEIGHT: f32 = 30.0;
const TIP_MARGIN: f32 = zuno_core::tokens::sizes::SCREEN_MARGIN;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tip {
    pub control: Control,
    /// Centre of the control, logical px of the window.
    pub anchor_x: f32,
}

/// A drip label hanging from a see-through dock: its outline on the canvas, and the part of the
/// dock's lower edge it flows out of.
pub(super) struct Hanging {
    pub outline: Vec<(f32, f32)>,
    pub gap: (f32, f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Drip,
    Capsule,
}

/// Resolved target geometry and effective kind for a tooltip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TipLayout {
    pub kind: Kind,
    pub left_target: f32,
    pub width_target: f32,
    pub pad: f32,
    pub show_sub: bool,
    pub truncated: bool,
    /// Horizontal bounds `(min_x, max_x)` enforced for animated `(left, width)`.
    pub bounds: (f32, f32),
}

pub(super) struct TipMotion {
    pub enter_fast: Curve,
    pub exit: Curve,
    pub capsule_enter: Curve,
    pub animations_enabled: bool,
}

pub(super) struct TipFrame {
    pub layout: TipLayout,
    pub presence: f32,
    pub left: f32,
    pub width: f32,
    pub animating: bool,
}

#[derive(Default)]
pub struct TipState {
    /// The control the pointer is on (or was on, during the grace).
    pub tip: Option<Tip>,
    pub visible: bool,
    /// What is drawn; kept while the label retracts after the pointer left.
    shown: Option<Tip>,
    shown_kind: Option<Kind>,
    presence: Value,
    left: Value,
    width: Value,
    /// The words in it now, and the ones they take the place of while it glides to another
    /// control (0 → 1).
    says: SharedString,
    said: SharedString,
    turn: Value,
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
        // Its preview takes the label's place.
        Control::OpenApps | Control::OpenAppsIcon(_) => (t(cx, "widgets.kind.openApps"), None),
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
        // The calendar says it all.
        Control::Renewal => (SharedString::default(), None),
        Control::Running => match &view.running_set {
            Some(r) => (r.name.clone().into(), Some(r.open_names(3).into())),
            None => (SharedString::default(), None),
        },
        // The usage well shows its preview instead of a label.
        Control::Usage => (t(cx, "widgets.kind.agentUsage"), None),
        Control::Discord => (t(cx, "widgets.kind.discord"), None),
        Control::Media => (SharedString::default(), None),
        Control::Track => match &view.media {
            Some(m) => (m.title.clone().into(), (!m.artist.is_empty()).then(|| m.artist.clone().into())),
            None => (SharedString::default(), None),
        },
        // The preview says it all.
        Control::Games | Control::GamesDone => (SharedString::default(), None),
        Control::Agents | Control::AgentsAllow(_) | Control::AgentsDeny(_) => (SharedString::default(), None),
        Control::Github | Control::GithubRerun => (SharedString::default(), None),
        Control::Previous => (t(cx, "dock.media.previous"), None),
        // Never shown: the actions well has its preview.
        Control::Actions | Control::Action(_) => (SharedString::default(), None),
        Control::Next => (t(cx, "dock.media.next"), None),
        // Media controls show the preview instead of a label.
        Control::Shuffle | Control::Repeat => (SharedString::default(), None),
        Control::PlayPause => {
            let playing = view.media.as_ref().is_some_and(|m| m.playing);
            (t(cx, if playing { "dock.media.pause" } else { "dock.media.play" }), None)
        }
        // These open the preview card instead of a label.
        Control::Focus | Control::FocusToggle | Control::FocusStop => (SharedString::default(), None),
    }
}

/// Resolves tooltip geometry: `Kind::Drip` always remains an attached drip tab clamped inside
/// `full`'s straight bottom edge `[lo, hi]` (dropping secondary detail, tightening padding, and
/// truncating only as needed); `Kind::Capsule` stays clamped within the dock window.
pub(super) fn resolve_tip_layout(
    configured: Kind,
    full: &Outline,
    window_w: f32,
    anchor_x: f32,
    label_w: f32,
    sub_w: Option<f32>,
    z: f32,
) -> TipLayout {
    let z = if z.is_finite() && z > 0.0 { z } else { 1.0 };
    let window_w = if window_w.is_finite() && window_w > 0.0 { window_w } else { 0.0 };
    let label_w = if label_w.is_finite() && label_w > 0.0 { label_w } else { 0.0 };
    let sub_w = sub_w.filter(|w| w.is_finite() && *w > 0.0);
    let anchor_x = if anchor_x.is_finite() { anchor_x } else { window_w * 0.5 };

    if configured == Kind::Drip {
        let body_lo = full.left + full.shoulder + full.corner;
        let body_hi = full.right() - full.shoulder - full.corner;
        let lo = if body_lo.is_finite() { body_lo.max(0.0) } else { 0.0 };
        let hi = if body_hi.is_finite() { body_hi.min(window_w) } else { window_w };
        let flat_w = (hi - lo).max(0.0);

        let (show_sub, used_text_w) = match sub_w {
            Some(sw) => {
                let full_w = label_w + TIP_GAP + sw;
                let min_full_w = (full_w.ceil() + 2.0 * DRIP_PAD_MIN) * z;
                if min_full_w <= flat_w { (true, full_w) } else { (false, label_w) }
            }
            None => (false, label_w),
        };

        let min_drip_w = (2.0 * (DRIP_FILLET + DRIP_ROUND) * z).min(flat_w);
        let ideal_w = ((used_text_w.ceil() + 2.0 * DRIP_PAD) * z).max(min_drip_w);
        let tight_w = ((used_text_w.ceil() + 2.0 * DRIP_PAD_MIN) * z).max(min_drip_w);
        let (width_target, pad, truncated) = if ideal_w <= flat_w {
            (ideal_w, DRIP_PAD, false)
        } else if tight_w <= flat_w {
            let computed_pad = ((flat_w / z - used_text_w.ceil()) / 2.0).clamp(DRIP_PAD_MIN, DRIP_PAD);
            (flat_w, computed_pad, false)
        } else {
            (flat_w, DRIP_PAD_MIN, true)
        };
        let max_left = (hi - width_target).max(lo);
        let left_target = (anchor_x - width_target / 2.0).round().clamp(lo, max_left);
        TipLayout { kind: Kind::Drip, left_target, width_target, pad, show_sub, truncated, bounds: (lo, hi) }
    } else {
        let margin = TIP_MARGIN * z;
        let (win_lo, win_hi) = if window_w >= 2.0 * margin { (margin, window_w - margin) } else { (0.0, window_w) };
        let max_capsule_w = (win_hi - win_lo).max(0.0);
        let full_w = label_w + sub_w.map_or(0.0, |sw| TIP_GAP + sw);
        let raw_w = (full_w.ceil() + 2.0 * CAPSULE_PAD) * z;
        let width_target = raw_w.min(max_capsule_w);
        let truncated = raw_w > max_capsule_w;
        let max_left = (win_hi - width_target).max(win_lo);
        let left_target = (anchor_x - width_target / 2.0).round().clamp(win_lo, max_left);
        TipLayout {
            kind: Kind::Capsule,
            left_target,
            width_target,
            pad: CAPSULE_PAD,
            show_sub: sub_w.is_some(),
            truncated,
            bounds: (win_lo, win_hi),
        }
    }
}

/// Builds a Drip outline whose concave shoulders and lower corners scale down cleanly on narrow
/// widths so `2 * (shoulder + corner) <= width` and the path never self-intersects.
pub(super) fn drip_outline(width: f32, height: f32, z: f32) -> Outline {
    let width = if width.is_finite() && width > 0.0 { width } else { 0.0 };
    let height = if height.is_finite() && height > 0.0 { height } else { 0.0 };
    let z = if z.is_finite() && z > 0.0 { z } else { 1.0 };
    let raw_shoulder = DRIP_FILLET * z;
    let raw_corner = DRIP_ROUND * z;
    let min_span = 2.0 * (raw_shoulder + raw_corner);
    let k = if min_span > 0.0 && width < min_span { (width / min_span).clamp(0.0, 1.0) } else { 1.0 };
    Outline { left: 0.0, width, height, shoulder: raw_shoulder * k, corner: raw_corner * k, top: 0.0, top_corner: 0.0 }
}

/// Clamps animated `(left, width)` to `layout.bounds` so mid-glide frames never overhang.
pub(super) fn clamp_animated(left: f32, width: f32, layout: &TipLayout) -> (f32, f32) {
    let (lo, hi) = layout.bounds;
    let span = (hi - lo).max(0.0);
    let w = if width.is_finite() { width } else { layout.width_target }.clamp(0.0, span);
    let max_left = (hi - w).max(lo);
    let l = if left.is_finite() { left } else { layout.left_target }.clamp(lo, max_left);
    (l, w)
}

impl TipState {
    pub(super) fn advance(
        &mut self,
        floating: bool,
        tip: Option<Tip>,
        layout: Option<TipLayout>,
        motion: &TipMotion,
        now: Instant,
    ) -> Option<TipFrame> {
        if !floating {
            self.shown?;
            self.presence.go(0.0, motion.exit, now);
            let p = self.presence.at(now);
            if p <= 0.001 || !motion.animations_enabled {
                self.shown = None;
                self.shown_kind = None;
                return None;
            }
            let layout = layout?;
            let (left, width) = clamp_animated(self.left.at(now), self.width.at(now), &layout);
            let animating = self.presence.running(now) || self.left.running(now) || self.width.running(now);
            return Some(TipFrame { layout, presence: p, left, width, animating });
        }

        let tip = tip?;
        let layout = layout?;
        let was_shown = self.shown.is_some() && self.presence.at(now) > 0.001;
        let kind_changed = self.shown_kind.is_some_and(|k| k != layout.kind);
        let enter_curve = match layout.kind {
            Kind::Drip => motion.enter_fast,
            Kind::Capsule => motion.capsule_enter,
        };
        if kind_changed {
            // Reset presence when switching between Drip and Capsule so the new shape enters cleanly.
            self.presence.set(0.0);
        }
        self.presence.go(1.0, enter_curve, now);
        if was_shown && !kind_changed {
            self.left.go(layout.left_target, motion.enter_fast, now);
            self.width.go(layout.width_target, motion.enter_fast, now);
        } else {
            self.left.set(layout.left_target);
            self.width.set(layout.width_target);
        }
        self.shown = Some(tip);
        self.shown_kind = Some(layout.kind);
        let p = self.presence.at(now);
        let (left, width) = clamp_animated(self.left.at(now), self.width.at(now), &layout);
        let animating = self.presence.running(now) || self.left.running(now) || self.width.running(now);
        Some(TipFrame { layout, presence: p, left, width, animating })
    }
}

impl TipState {
    /// Opacity of the words now and of the ones they replace: these are gone before the new ones
    /// can be read. `gliding` is false for a label that just appeared.
    fn reword(&mut self, label: &SharedString, gliding: bool, over: Curve, now: Instant) -> (f32, f32) {
        if self.says != *label {
            self.said = std::mem::replace(&mut self.says, label.clone());
            self.turn.set(if gliding { 0.0 } else { 1.0 });
            self.turn.go(1.0, over, now);
        }
        let t = self.turn.at(now);
        (((t - 0.35) / 0.65).clamp(0.0, 1.0), (1.0 - t / 0.5).clamp(0.0, 1.0))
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
        let games = matches!(
            tip.control,
            Control::Games
                | Control::GamesDone
                | Control::Renewal
                | Control::Agents
                | Control::AgentsAllow(_)
                | Control::AgentsDeny(_)
                | Control::Discord
                | Control::Usage
        );
        let net = matches!(tip.control, Control::Github | Control::GithubRerun);
        self.tip.visible && !self.card_open() && !inline_item && !games && !net
    }

    /// The pointer reached a non-preview `control` (Open, Add, Dot, Item, Running).
    pub(super) fn show_tip(&mut self, control: Control, anchor_x: f32, cx: &mut Context<Self>) {
        if self.mode != Mode::Expanded || self.gate != super::Gate::Open {
            return;
        }
        self.notch.kill_timer(TIMER_GRACE);
        self.hovered = Some(control);
        if self.preview_mode(cx) != PreviewMode::Click {
            self.close_all_previews(cx);
        } else if self.wanted_flyout().is_some() {
            // Keep click-opened previews undisturbed without starting hidden tooltip/card timers.
            self.notch.kill_timer(TIMER_TIP);
            self.notch.kill_timer(TIMER_CARD);
            self.tip.visible = false;
            self.tip.tip = None;
            cx.notify();
            return;
        }
        if !matches!(control, Control::Item(_)) {
            self.hide_tooltip(cx);
            return;
        }
        let was_visible = self.tip.visible;
        self.tip.tip = Some(Tip { control, anchor_x });
        self.notch.kill_timer(TIMER_TIP);
        self.notch.kill_timer(TIMER_CARD);
        let item = matches!(control, Control::Item(_));
        if self.view.rich_card && item {
            // An open card follows the pointer to the next app at once; otherwise it waits.
            if self.card.is_some() {
                self.open_card(cx);
            } else {
                self.notch.set_timer(TIMER_CARD, CARD_DELAY_MS);
            }
        } else if self.card.is_some() {
            self.close_card(cx);
        }
        if !was_visible {
            self.notch.set_timer(TIMER_TIP, TOOLTIP_DELAY_MS);
        }
        cx.notify();
    }

    /// The pointer reached a preview-enabled widget well control.
    pub(super) fn hover_preview_control(
        &mut self,
        control: Control,
        kind: super::flyout::Kind,
        cx: &mut Context<Self>,
    ) {
        if self.mode != Mode::Expanded || self.gate != super::Gate::Open {
            return;
        }
        self.hovered = Some(control);
        self.notch.kill_timer(TIMER_TIP);
        self.notch.kill_timer(TIMER_CARD);
        if self.preview_mode(cx) == PreviewMode::Click || (!self.preview_open() && self.focus_preview.is_none()) {
            self.notch.kill_timer(TIMER_GRACE);
        }
        if self.card.is_some() {
            self.close_card(cx);
        }
        self.tip.visible = false;
        self.tip.tip = None;
        self.request_preview(kind, cx);
        cx.notify();
    }

    pub(super) fn tip_delay_elapsed(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Expanded && self.tip.tip.is_some() {
            self.tip.visible = true;
            cx.notify();
        }
    }

    /// The pointer left `control`: keep the label or preview for a short grace while travelling.
    pub(super) fn clear_tip(
        &mut self,
        control: Control,
        next_kind: Option<super::flyout::Kind>,
        cx: &mut Context<Self>,
    ) {
        self.notch.kill_timer(TIMER_CARD);
        if let Some(old_kind) = super::flyout::Kind::of(control) {
            if next_kind == Some(old_kind) {
                return;
            }
            self.notch.kill_timer(TIMER_TIP);
            if self.hovered == Some(control) {
                self.hovered = None;
            }
            self.tip.visible = false;
            self.tip.tip = None;
            if self.preview_mode(cx) != PreviewMode::Click {
                self.leave_flyout_kind(old_kind, cx);
            }
            cx.notify();
            return;
        }
        if self.hovered != Some(control) {
            return;
        }
        let inline_item = self.tip_style() == TooltipStyle::Inline && matches!(control, Control::Item(_));
        self.start_grace(if self.card.is_some() || inline_item { LEAVE_GRACE_MS } else { TIP_GRACE_MS });
        cx.notify();
    }

    pub(super) fn start_grace(&mut self, ms: u32) {
        self.notch.set_timer(TIMER_GRACE, ms);
    }

    pub(super) fn dismiss_tooltip(&mut self) {
        self.notch.kill_timer(TIMER_TIP);
        self.notch.kill_timer(TIMER_GRACE);
        self.tip.visible = false;
        self.tip.tip = None;
    }

    pub(super) fn hide_tooltip(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_TIP);
        self.notch.kill_timer(TIMER_CARD);
        self.notch.kill_timer(TIMER_GRACE);
        self.tip.visible = false;
        self.tip.tip = None;
        self.close_card(cx);
        if self.preview_mode(cx) != PreviewMode::Click {
            self.close_all_previews(cx);
        }
        cx.notify();
    }

    pub(super) fn reset_hover(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Expanded && self.preview_mode(cx) == PreviewMode::Click {
            if self.card.is_some() {
                self.start_grace(LEAVE_GRACE_MS);
                return;
            }
            self.hovered = None;
            self.dismiss_tooltip();
            self.notch.kill_timer(TIMER_CARD);
            cx.notify();
            return;
        }
        if self.subs.open && self.mode == Mode::Expanded {
            // Same grace as the app card.
            self.leave_subs();
            return;
        }
        #[cfg(feature = "game-reminders")]
        if self.games.open && self.mode == Mode::Expanded {
            // Same grace as the app card.
            self.leave_games();
            return;
        }
        #[cfg(feature = "agents")]
        if self.agents.open && self.mode == Mode::Expanded {
            self.leave_agents();
            return;
        }
        if self.github.open && self.mode == Mode::Expanded {
            self.leave_github();
            return;
        }
        if self.apps_preview_open() && self.mode == Mode::Expanded {
            self.leave_apps_preview(cx);
            return;
        }
        if self.actions_open() && self.mode == Mode::Expanded {
            self.actions_leave(cx);
            return;
        }
        if self.mode == Mode::Expanded && self.reset_holds() {
            return;
        }
        if self.card_open() && self.mode == Mode::Expanded {
            // The pointer may be on its way into the card.
            self.start_grace(LEAVE_GRACE_MS);
            return;
        }
        self.hovered = None;
        self.hide_tooltip(cx);
    }

    /// The floating label (drip or capsule) and the window region it needs, or nothing. Without
    /// `allowed` (a preview took over) a shown label plays its exit.
    pub(super) fn render_tip(
        &mut self,
        full: &Outline,
        theme: &Theme,
        allowed: bool,
        now: Instant,
        window: &mut Window,
        cx: &App,
    ) -> Option<(AnyElement, Bounds<zuno_shell::gpui::Pixels>, bool)> {
        self.hanging = None;
        let configured = self.tip_kind();
        let m = &theme.tokens().motion;
        let floating = allowed && self.floating();
        let active_tip = if floating { self.tip.tip } else { self.tip.shown };
        let z = theme.tokens().ui_scale;
        let window_w = self.screen_width(window);

        let (label, sub, layout) = if let Some(target_tip) = active_tip {
            let (label, sub) = text(self, target_tip.control, cx);
            let item = matches!(target_tip.control, Control::Item(_));
            let sub = sub.filter(|_| !item);
            let label_w = view::text_width(&label, 12.0, theme.semibold(), true, window, cx);
            let sub_w = sub.as_ref().map(|s| view::text_width(s, 12.0, theme.regular(), true, window, cx));
            let layout = resolve_tip_layout(configured, full, window_w, target_tip.anchor_x, label_w, sub_w, z);
            (label, sub, Some(layout))
        } else {
            (SharedString::default(), None, None)
        };

        let motion = TipMotion {
            enter_fast: Curve::new(Duration::ZERO, m.duration_fast(), m.enter),
            exit: Curve::new(Duration::ZERO, m.duration_faster(), m.exit),
            capsule_enter: Curve::new(Duration::ZERO, m.duration_faster(), m.enter),
            animations_enabled: m.enabled,
        };
        let gliding = self.tip.shown.is_some();
        let frame = self.tip.advance(floating, self.tip.tip, layout, &motion, now)?;
        let (p, left, width) = (frame.presence, frame.left, frame.width);
        let (fresh, stale) = self.tip.reword(&label, gliding, motion.enter_fast, now);
        let animating = frame.animating || self.tip.turn.running(now);
        let sub = if frame.layout.show_sub { sub } else { None };
        let c = &theme.tokens().colors;
        let body_bottom = full.bottom();
        let h = TIP_HEIGHT * z;
        let pad_px = (frame.layout.pad * z).min(width * 0.5);
        let inner_w = (width - 2.0 * pad_px).max(0.0);

        let mut label_el = div().font_weight(theme.semibold()).opacity(fresh).child(label);
        let said = (stale > 0.0).then(|| self.tip.said.clone());
        if frame.layout.truncated {
            label_el = label_el.min_w_0().max_w(px(inner_w)).truncate();
        }
        let sub_el = sub.map(|s| {
            let mut el = div().font_weight(FontWeight::NORMAL).text_color(hsla(c.text_secondary)).child(s);
            if frame.layout.truncated {
                el = el.min_w_0().truncate();
            }
            el
        });

        let text = div()
            .absolute()
            .left_0()
            .top_0()
            .w(px(width))
            .h(px(h))
            .px(px(pad_px))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(TIP_GAP * z))
            .whitespace_nowrap()
            .text_size(px(12.0 * z))
            .text_color(hsla(c.text_primary))
            .children(said.map(|said| {
                let el = div().absolute().left_0().top_0().size_full().flex().items_center().justify_center();
                el.font_weight(theme.semibold()).opacity(stale).child(said)
            }))
            .child(label_el)
            .children(sub_el);
        let (element, top) = match frame.layout.kind {
            Kind::Drip => {
                let top = body_bottom - z;
                let look = &theme.tokens().dock;
                // The dock's own lower edge and rim: the tab reads as the slab flowing down.
                let (edge, rim) = (look.edge, look.rim);
                let outline = drip_outline(width, h, z);
                let shadow = box_shadow(&Shadow { ..look.drip_shadow }, z);
                // On a see-through dock the slab's own material goes on into the tab.
                let glass = self.behind.composed();
                let rise = (1.0 - p) * h;
                let tucked = outline.shoulder * (rise / outline.shoulder.max(1.0)).clamp(0.0, 1.0).sqrt();
                self.hanging = glass.then(|| Hanging {
                    outline: Outline { left, top: top - rise, ..outline }.points(),
                    gap: (left + tucked, left + width - tucked),
                });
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
                            .when(!glass, |el| el.shadow(vec![shadow.clone()]))
                            .when(glass, |el| el.child(hollow_shadow(shadow, px(outline.corner)))),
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
                                if !glass && let Ok(path) = fill.build() {
                                    window.paint_path(path, hsla(edge));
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
                let top = body_bottom + zuno_core::tokens::sizes::POPUP_GAP * z;
                let entering = self.tip.presence.target() > 0.5;
                let (scale, dy) = if entering { (0.85 + 0.15 * p, 0.0) } else { (0.9 + 0.1 * p, -(1.0 - p) * 6.0 * z) };
                let (w, hh) = (width * scale, h * scale);
                let look = &theme.tokens().dock;
                let body = div()
                    .absolute()
                    .left(px(left + (width - w) / 2.0))
                    .top(px(top + dy))
                    .w(px(w))
                    .h(px(hh))
                    .overflow_hidden()
                    .opacity(p.clamp(0.0, 1.0))
                    .rounded(px(15.0 * z * scale))
                    // A small piece of the dock: its slab, sheen and rim.
                    .bg(theme.gradient(&look.slab))
                    .shadow(vec![theme.elevation(zuno_core::tokens::sizes::Elevation::CAPSULE, c.shadow)])
                    .child(
                        div()
                            .absolute()
                            .size_full()
                            .rounded(px(15.0 * z * scale))
                            .bg(theme.gradient(&look.sheen))
                            .shadow(vec![theme.ring(look.rim)]),
                    )
                    .child(text.left(px((w - width) / 2.0)).top(px((hh - h) / 2.0)));
                (body.into_any_element(), top)
            }
        };
        if animating {
            window.request_animation_frame();
        }
        let extra_left = (left - 24.0 * z).max(0.0);
        let extra_right = (left + width + 24.0 * z).min(window_w);
        let extra = Bounds::new(
            point(px(extra_left), px(top - 6.0 * z)),
            size(px((extra_right - extra_left).max(0.0)), px(top - body_bottom + h + 28.0 * z)),
        );
        Some((element, extra, animating))
    }

    // ---- Rich hover card (v12 T5) ---------------------------------------------------------------

    /// A hover card (an app's, the media or the Focus preview) the pointer may travel into.
    pub(super) fn card_open(&self) -> bool {
        self.card.is_some() || self.preview_open() || self.focus_preview.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zuno_core::tokens::CubicBezier;

    fn motion() -> TipMotion {
        let fast = Duration::from_millis(190);
        let faster = Duration::from_millis(120);
        TipMotion {
            enter_fast: Curve::new(Duration::ZERO, fast, CubicBezier::new(0.22, 0.9, 0.32, 1.0)),
            exit: Curve::new(Duration::ZERO, faster, CubicBezier::new(0.55, 0.0, 0.8, 0.4)),
            capsule_enter: Curve::new(Duration::ZERO, faster, CubicBezier::new(0.22, 0.9, 0.32, 1.0)),
            animations_enabled: true,
        }
    }

    fn narrow_one_app_outline(window_w: f32) -> Outline {
        // Straight bottom edge [lo, hi] is 90 px wide (total outline 162 px with 24 px shoulder, 12 px corner).
        let width = 162.0;
        Outline {
            left: (window_w - width) / 2.0,
            width,
            height: 48.0,
            shoulder: 24.0,
            corner: 12.0,
            top: 0.0,
            top_corner: 0.0,
        }
    }

    fn wide_outline(window_w: f32) -> Outline {
        let width = 420.0;
        Outline {
            left: (window_w - width) / 2.0,
            width,
            height: 48.0,
            shoulder: 24.0,
            corner: 12.0,
            top: 0.0,
            top_corner: 0.0,
        }
    }

    #[test]
    fn words_cross_only_while_the_label_glides() {
        let (m, t0) = (motion(), Instant::now());
        let mut tip = TipState::default();
        assert_eq!(tip.reword(&"Paint".into(), false, m.enter_fast, t0), (1.0, 0.0), "a new label is legible at once");
        assert_eq!(tip.reword(&"Clock".into(), true, m.enter_fast, t0), (0.0, 1.0));
        let mid = t0 + Duration::from_millis(60);
        let (fresh, stale) = tip.reword(&"Clock".into(), true, m.enter_fast, mid);
        assert!(fresh < 1.0 && stale < 1.0 && fresh.min(stale) < 0.3, "{fresh} {stale}");
        assert_eq!(tip.reword(&"Clock".into(), true, m.enter_fast, t0 + Duration::from_millis(200)), (1.0, 0.0));
    }

    #[test]
    fn narrow_dock_keeps_drip_clamped_and_drops_detail_before_truncating() {
        let window_w = 1920.0;
        let full = narrow_one_app_outline(window_w);
        let (lo, hi) = (full.left + full.shoulder + full.corner, full.right() - full.shoulder - full.corner);
        assert_eq!(hi - lo, 90.0);

        // "AgentSync" (60 px) needs 104 px with standard pad, but tightens pad to fit 90 px without truncating.
        let agent_sync = resolve_tip_layout(Kind::Drip, &full, window_w, window_w / 2.0, 60.0, None, 1.0);
        assert_eq!(agent_sync.kind, Kind::Drip);
        assert!(!agent_sync.truncated);
        assert!(!agent_sync.show_sub);
        assert_eq!(agent_sync.width_target, 90.0);
        assert_eq!(agent_sync.pad, 15.0);
        assert!(agent_sync.left_target >= lo && agent_sync.left_target + agent_sync.width_target <= hi);

        // "New set" + "1 of 2 · scroll to switch" drops secondary detail first so "New set" fits untruncated.
        let section_dot = resolve_tip_layout(Kind::Drip, &full, window_w, full.left + 40.0, 46.0, Some(150.0), 1.0);
        assert_eq!(section_dot.kind, Kind::Drip);
        assert!(!section_dot.show_sub);
        assert!(!section_dot.truncated);
        assert!(section_dot.width_target <= 90.0);
        assert!(section_dot.left_target >= lo && section_dot.left_target + section_dot.width_target <= hi);

        // Ultra-long label stays Drip, clamped to [lo, hi], with minimum inner pad and truncation enabled.
        let very_long = resolve_tip_layout(Kind::Drip, &full, window_w, full.left + 40.0, 160.0, None, 1.0);
        assert_eq!(very_long.kind, Kind::Drip);
        assert!(very_long.truncated);
        assert!(!very_long.show_sub);
        assert_eq!(very_long.width_target, 90.0);
        assert_eq!(very_long.pad, DRIP_PAD_MIN);
        assert_eq!(very_long.left_target, lo);
    }

    #[test]
    fn capsule_setting_caps_width_and_marks_truncated_when_window_is_narrower_than_label() {
        let window_w = 180.0;
        let full = narrow_one_app_outline(window_w);
        let layout = resolve_tip_layout(Kind::Capsule, &full, window_w, 90.0, 46.0, Some(150.0), 1.0);
        assert_eq!(layout.kind, Kind::Capsule);
        assert!(layout.show_sub);
        assert!(layout.truncated);
        assert_eq!(layout.width_target, window_w - 2.0 * TIP_MARGIN);
        assert_eq!(layout.left_target, TIP_MARGIN);
        assert!(layout.left_target + layout.width_target <= window_w - TIP_MARGIN);
    }

    #[test]
    fn wide_dock_keeps_drip_with_detail_and_clamps_mid_glide() {
        let window_w = 1920.0;
        let full = wide_outline(window_w);
        let (lo, hi) = (full.left + full.shoulder + full.corner, full.right() - full.shoulder - full.corner);

        // Near the right corner with detail: keeps show_sub and clamps strictly inside [lo, hi].
        let short_left = resolve_tip_layout(Kind::Drip, &full, window_w, lo + 5.0, 40.0, None, 1.0);
        let detail_right = resolve_tip_layout(Kind::Drip, &full, window_w, hi - 5.0, 50.0, Some(100.0), 1.0);
        assert_eq!(short_left.kind, Kind::Drip);
        assert_eq!(detail_right.kind, Kind::Drip);
        assert!(detail_right.show_sub);
        assert!(!detail_right.truncated);
        assert!(short_left.left_target >= lo);
        assert!(detail_right.left_target + detail_right.width_target <= hi);

        let mut state = TipState::default();
        let m = motion();
        let t0 = Instant::now();
        let tip_a = Tip { control: Control::Item(0), anchor_x: lo + 5.0 };
        let tip_b = Tip { control: Control::Dot(0), anchor_x: hi - 5.0 };

        let f0 = state.advance(true, Some(tip_a), Some(short_left), &m, t0).unwrap();
        assert!(f0.left >= lo && f0.left + f0.width <= hi);

        // Retarget mid-glide and sample every 15 ms across the transition.
        let t1 = t0 + Duration::from_millis(30);
        let _ = state.advance(true, Some(tip_b), Some(detail_right), &m, t1).unwrap();
        let tip_c = Tip { control: Control::Running, anchor_x: hi - 15.0 };
        let wide_mid = resolve_tip_layout(Kind::Drip, &full, window_w, hi - 15.0, 80.0, Some(110.0), 1.0);
        assert!(wide_mid.show_sub);
        let t2 = t1 + Duration::from_millis(45);
        for ms in (0..=220).step_by(15) {
            let f = state.advance(true, Some(tip_c), Some(wide_mid), &m, t2 + Duration::from_millis(ms)).unwrap();
            assert_eq!(f.layout.kind, Kind::Drip);
            assert!(f.left.is_finite() && f.width.is_finite());
            assert!(f.left >= lo - 1e-4, "left {} < lo {}", f.left, lo);
            assert!(f.left + f.width <= hi + 1e-4, "right {} > hi {}", f.left + f.width, hi);
        }
    }

    #[test]
    fn style_switch_drip_to_capsule_and_retract_stay_finite() {
        let window_w = 1920.0;
        let full = Outline {
            left: (window_w - 206.0) / 2.0,
            width: 206.0,
            height: 48.0,
            shoulder: 24.0,
            corner: 12.0,
            top: 0.0,
            top_corner: 0.0,
        };
        let (lo, hi) = (full.left + full.shoulder + full.corner, full.right() - full.shoulder - full.corner);

        let drip_layout = resolve_tip_layout(Kind::Drip, &full, window_w, full.left + 120.0, 28.0, None, 1.0);
        let capsule_layout =
            resolve_tip_layout(Kind::Capsule, &full, window_w, full.left + 40.0, 46.0, Some(150.0), 1.0);
        assert_eq!(drip_layout.kind, Kind::Drip);
        assert_eq!(capsule_layout.kind, Kind::Capsule);

        let mut state = TipState::default();
        let m = motion();
        let t0 = Instant::now();
        let f_drip = state
            .advance(
                true,
                Some(Tip { control: Control::Item(0), anchor_x: full.left + 120.0 }),
                Some(drip_layout),
                &m,
                t0,
            )
            .unwrap();
        assert_eq!(f_drip.layout.kind, Kind::Drip);
        assert!(f_drip.left >= lo && f_drip.left + f_drip.width <= hi);

        // Live style switch Drip -> Capsule: enters cleanly at Capsule geometry.
        let t1 = t0 + Duration::from_millis(80);
        let f_cap = state
            .advance(
                true,
                Some(Tip { control: Control::Dot(0), anchor_x: full.left + 40.0 }),
                Some(capsule_layout),
                &m,
                t1,
            )
            .unwrap();
        assert_eq!(f_cap.layout.kind, Kind::Capsule);
        assert!(f_cap.left.is_finite() && f_cap.width.is_finite());
        assert_eq!(f_cap.width, capsule_layout.width_target);
        assert_eq!(f_cap.left, capsule_layout.left_target);
        assert!(f_cap.presence <= 0.01);

        // Live style switch Capsule -> Drip: enters cleanly inside [lo, hi].
        let t2 = t1 + Duration::from_millis(80);
        let f_back = state
            .advance(
                true,
                Some(Tip { control: Control::Item(0), anchor_x: full.left + 120.0 }),
                Some(drip_layout),
                &m,
                t2,
            )
            .unwrap();
        assert_eq!(f_back.layout.kind, Kind::Drip);
        assert!(f_back.left >= lo && f_back.left + f_back.width <= hi);
        assert!(f_back.presence <= 0.01);

        // Retract after leaving: finishes cleanly and returns None.
        let t3 = t2 + Duration::from_millis(100);
        let _ = state.advance(false, None, Some(drip_layout), &m, t3);
        let end = state.advance(false, None, Some(drip_layout), &m, t3 + Duration::from_millis(250));
        assert!(end.is_none());
    }

    #[test]
    fn drip_outline_never_self_intersects_on_narrow_widths() {
        for width in [10.0, 30.0, 46.0, 90.0] {
            let o = drip_outline(width, TIP_HEIGHT, 1.0);
            assert_eq!(o.width, width);
            assert!(2.0 * (o.shoulder + o.corner) <= o.width + 1e-4, "width={width}");
        }
    }

    #[test]
    fn drip_layout_respects_e1_e5_e6_flat_bottom_edges() {
        let window_w = 1920.0;
        let shapes = [
            // E1: 10 px shoulder, 10 px bottom corner -> [left + 20, right - 20].
            Outline {
                left: 760.0,
                width: 400.0,
                height: 48.0,
                shoulder: 10.0,
                corner: 10.0,
                top: 0.0,
                top_corner: 0.0,
            },
            // E5: 0 px shoulder, 16 px corners, 6 px top gap -> [left + 16, right - 16].
            Outline {
                left: 760.0,
                width: 400.0,
                height: 48.0,
                shoulder: 0.0,
                corner: 16.0,
                top: 6.0,
                top_corner: 16.0,
            },
            // E6: 0 px shoulder, 16 px bottom corners -> [left + 16, right - 16].
            Outline { left: 760.0, width: 400.0, height: 48.0, shoulder: 0.0, corner: 16.0, top: 0.0, top_corner: 0.0 },
        ];
        for full in shapes {
            let lo = full.left + full.shoulder + full.corner;
            let hi = full.right() - full.shoulder - full.corner;
            let layout = resolve_tip_layout(Kind::Drip, &full, window_w, hi, 80.0, None, 1.0);
            assert_eq!(layout.kind, Kind::Drip);
            assert_eq!(layout.bounds, (lo, hi));
            assert!(layout.left_target >= lo && layout.left_target + layout.width_target <= hi);
        }
    }

    #[test]
    fn non_finite_inputs_never_produce_nans() {
        let full = Outline {
            left: 100.0,
            width: 162.0,
            height: 48.0,
            shoulder: 24.0,
            corner: 12.0,
            top: 0.0,
            top_corner: 0.0,
        };
        let layout = resolve_tip_layout(Kind::Drip, &full, f32::NAN, f32::INFINITY, f32::NAN, Some(f32::NAN), f32::NAN);
        assert!(layout.left_target.is_finite() && layout.width_target.is_finite());
        let (l, w) = clamp_animated(f32::NAN, f32::NEG_INFINITY, &layout);
        assert!(l.is_finite() && w.is_finite());
    }
}

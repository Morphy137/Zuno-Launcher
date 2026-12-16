//! One card for every preview under a dock well. Opening drops a dot from the well that bounces
//! on the card's top and grows into the card, whose content fades in last; closing shrinks the
//! card back into the dot, which rises into the well as it fades out. Moving to another well
//! never closes and reopens: the same card glides to the new well and takes the new preview's
//! size while the old content fades out inside it and the new content fades in, so only one card
//! is ever on screen. Each kind still decides when it is open (its hover intent and leave grace) and lays out its content;
//! this draws the card around it: background, corners, stroke and the drop shadow. Values move
//! while a transition runs and the view requests frames for exactly that long; with motion off
//! (or Windows animations off) every duration is zero and the card simply appears, switches and
//! disappears.

use std::time::{Duration, Instant};

use zuno_core::{
    dock::notch::Notch,
    tokens::{
        Motion, Shadow,
        sizes::{self, Elevation},
    },
};
use zuno_shell::gpui::{
    AnyElement, Background, Bounds, Context, IntoElement as _, ParentElement as _, Pixels, Point, Styled as _, Window,
    div, point, px, size,
};
use zuno_ui::{Theme, theme::hsla};

use super::{
    Control, Dock, TIMER_DISCORD, TIMER_USAGE,
    motion::{Curve, MotionExt as _, Value},
    netflyout::{self, Which},
    tokens::preview as tok,
};

/// Gap between the dock and every preview, page px.
pub(super) const GAP: f32 = sizes::POPUP_GAP;
/// Previews keep this far from the screen edges, page px.
const MARGIN: f32 = sizes::SCREEN_MARGIN;
/// Corner radius of a preview card, page px.
pub(super) const RADIUS: f32 = sizes::preview::RADIUS;
/// The card's longest wait for the window to grow.
const ROOM_WAIT: Duration = super::tokens::PREVIEW_ROOM_WAIT;
/// The card's drop shadow: offset and blur, CSS px.
const SHADOW: Elevation = Elevation::PREVIEW;
/// The pointer's time to travel from a Discord or Agent usage well into its preview.
const HOLD_GRACE_MS: u32 = super::tokens::LEAVE_GRACE_MS;
/// Contents kept at once: the shown one and the ones still fading out under it.
const MAX_LAYERS: usize = 3;

/// A preview under a well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(all(feature = "focus", feature = "game-reminders", feature = "agents")), allow(dead_code))]
pub(super) enum Kind {
    OpenApps,
    Focus,
    Media,
    Discord,
    Usage,
    Actions,
    Games,
    Agents,
    Subs,
    Net(Which),
}

impl Kind {
    /// The preview `control` opens, if any.
    pub(super) fn of(control: Control) -> Option<Self> {
        if control.is_media() {
            return Some(Self::Media);
        }
        Some(match control {
            Control::OpenApps => Self::OpenApps,
            Control::Focus | Control::FocusToggle | Control::FocusStop => Self::Focus,
            Control::Discord => Self::Discord,
            Control::Usage => Self::Usage,
            Control::Actions | Control::Action(_) => Self::Actions,
            Control::Games | Control::GamesDone => Self::Games,
            Control::Agents | Control::AgentsAllow | Control::AgentsDeny => Self::Agents,
            Control::Renewal => Self::Subs,
            _ => return netflyout::owner(control).map(Self::Net),
        })
    }
}

/// What a preview kind shows and where its card sits (window px). The content brings no card
/// chrome of its own: the shared card draws `fill`, the corners, the stroke and the shadow.
pub(super) struct Card {
    pub content: AnyElement,
    pub bounds: Bounds<Pixels>,
    pub fill: Option<Background>,
    pub radius: Pixels,
}

impl Card {
    /// A card on the shared preview surface (`gradients.preview`).
    pub(super) fn new(content: AnyElement, bounds: Bounds<Pixels>, theme: &Theme) -> Self {
        let fill = theme.gradient(&theme.tokens().gradients.preview);
        Self { content, bounds, fill: Some(fill), radius: theme.px(RADIUS) }
    }
}

/// Where a card `width` wide (window px) sits under the well centred on `anchor`: one gap below
/// the dock's `bottom`, centred on the well and kept on the `screen` (its width).
pub(super) fn slot(anchor: f32, width: f32, bottom: f32, screen: f32, z: f32) -> Point<Pixels> {
    let margin = MARGIN * z;
    let left = (anchor - width / 2.0).clamp(margin, (screen - width - margin).max(margin));
    point(px(left.round()), px(bottom + GAP * z))
}

/// How far a drop shadow `y` down with `blur` (CSS px) reaches past its box: (sides, below).
/// GPUI's blur is the gaussian's sigma and CSS blur is twice it; 2.5 sigma out less than 1 % of
/// the shadow is left, below a step the eye sees, so a window region this far out never cuts it.
pub(super) fn shadow_reach(y: f32, blur: f32) -> (f32, f32) {
    let r = 1.25 * blur;
    (r, r + y)
}

/// The window region a card at `card` needs: its shadow, and the way up to the dock's `bottom` so
/// the pointer can travel from the well into it.
pub(super) fn card_region(card: Bounds<Pixels>, bottom: f32, z: f32) -> Bounds<Pixels> {
    let (side, below) = shadow_reach(SHADOW.y, SHADOW.blur);
    let (side, below) = (px(side * z), px(below * z));
    let top = px(bottom).min(card.origin.y);
    Bounds::new(point(card.origin.x - side, top), size(card.size.width + side * 2.0, card.bottom() + below - top))
}

struct Layer {
    kind: Kind,
    /// Opacity of its content in the card: 0 hidden → 1 shown.
    presence: Value,
}

/// The card's left, top, width, height and corner radius (window px), each moving on its own.
const X: usize = 0;
const Y: usize = 1;
const W: usize = 2;
const H: usize = 3;
const R: usize = 4;

/// The card this frame: where it is, its corner radius, its opacity, the opacity of the content
/// in it, and how much of its drop shadow shows (none while it is still a dot).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    pub bounds: Bounds<Pixels>,
    pub radius: f32,
    pub alpha: f32,
    pub content: f32,
    pub shadow: f32,
}

/// The preview card on screen and the contents in it, oldest first.
#[derive(Default)]
pub(super) struct Flyouts {
    layers: Vec<Layer>,
    wanted: Option<Kind>,
    /// 0 closed → 1 open: the card's opacity.
    open: Option<Value>,
    /// 0 → 1: the opacity of the content in the card, whose surface shows before it.
    content: Option<Value>,
    /// 0 dot → 1 card: rounds the corners fully while it is small and grows its shadow in.
    grown: Option<Value>,
    /// A card just wanted waits (shown at 0) until the window has room for it, so its motion
    /// starts on the first frame it can be seen: since when.
    waiting: Option<Instant>,
    /// The card's region on the last frame: the region holds it and the new one while the card
    /// moves, since the old frame stays on screen until the new one is presented.
    drawn: Option<Bounds<Pixels>>,
    /// The card's geometry (see [`X`]), heading for `goal`.
    rect: Option<[Value; 5]>,
    /// Where the wanted preview's card sits: left, top, width, height and corner radius.
    goal: [f32; 5],
    /// The well the card opens from and closes into: its centre and its bottom (window px).
    well: Option<(f32, f32)>,
    zoom: f32,
    /// The next card given is taken as is instead of glided to (a preview that just opened).
    snap: bool,
}

impl Flyouts {
    /// Whether `kind` draws this frame (shown or still fading out).
    pub(super) fn shows(&self, kind: Kind) -> bool {
        self.layers.iter().any(|l| l.kind == kind)
    }

    /// Any preview is on screen: the next well opens its preview at once, without its intent delay.
    #[cfg_attr(not(any(feature = "media", feature = "focus", feature = "zuno-actions")), allow(dead_code))]
    pub(super) fn visible(&self) -> bool {
        !self.layers.is_empty()
    }

    /// The wanted preview, if any.
    pub(super) fn wanted(&self) -> Option<Kind> {
        self.wanted
    }

    /// Contents to lay out, newest first.
    pub(super) fn kinds(&self) -> Vec<Kind> {
        self.layers.iter().rev().map(|l| l.kind).collect()
    }

    /// Drops everything at once (the dock collapses with its own motion).
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Follows the preview that should show now.
    pub(super) fn want(&mut self, wanted: Option<Kind>, motion: &Motion, now: Instant) {
        if self.wanted == wanted {
            return;
        }
        self.wanted = wanted;
        let Some(kind) = wanted else {
            self.waiting = None;
            self.close(motion, now);
            return;
        };
        let shown = self.open.is_some_and(|o| o.at(now) > 0.01) && !self.layers.is_empty();
        if !shown {
            // Also with motion off: a card drawn before the window grows shows cut for a frame.
            self.open = Some(Value::new(0.0));
            self.content = Some(Value::new(0.0));
            self.grown = Some(Value::new(0.0));
            self.waiting = Some(now);
            self.layers = vec![Layer { kind, presence: Value::new(1.0) }];
            self.snap = true;
            return;
        }
        // Back from closing (or on to another well): the card heads for the new card from where
        // it is, with no new dot.
        let back = Curve::new(Duration::ZERO, motion.duration_fast() / 2, motion.enter);
        for value in [&mut self.open, &mut self.content, &mut self.grown].into_iter().flatten() {
            value.go(1.0, back, now);
        }
        // The old content leaves quickly and the new one comes in a beat later, so the two are
        // never both legible.
        let enter = Curve::new(Duration::ZERO, motion.duration_fast(), motion.enter);
        let out = Curve::new(Duration::ZERO, motion.duration_faster(), motion.enter);
        let fade_in = Curve::new(motion.duration_faster() / 2, motion.duration_fast(), motion.enter);
        for layer in &mut self.layers {
            if layer.kind != kind {
                layer.presence.go(0.0, out, now);
            }
        }
        let layer = match self.layers.iter().position(|l| l.kind == kind) {
            // Back to a content still fading out: it heads back from where it is.
            Some(i) => {
                let mut layer = self.layers.remove(i);
                layer.presence.go(1.0, enter, now);
                layer
            }
            None => {
                let mut presence = Value::new(0.0);
                presence.go(1.0, fade_in, now);
                Layer { kind, presence }
            }
        };
        self.layers.push(layer);
        if self.layers.len() > MAX_LAYERS {
            self.layers.drain(..self.layers.len() - MAX_LAYERS);
        }
    }

    /// The wanted preview's card is at `bounds` with corners `radius` (window px), under the well
    /// centred on `anchor` whose bottom is `well_bottom`: the card heads there.
    pub(super) fn aim(
        &mut self,
        bounds: Bounds<Pixels>,
        radius: Pixels,
        (anchor, well_bottom): (f32, f32),
        zoom: f32,
        motion: &Motion,
        now: Instant,
    ) {
        let (o, s) = (bounds.origin, bounds.size);
        self.goal = [o.x, o.y, s.width, s.height, radius].map(f32::from);
        self.well = Some((anchor, well_bottom));
        self.zoom = zoom;
        let glide = Curve::new(Duration::ZERO, motion.duration_fast(), motion.enter);
        let dot = self.dot();
        match &mut self.rect {
            Some(rect) if !self.snap && self.waiting.is_none() => {
                for (value, to) in rect.iter_mut().zip(self.goal) {
                    if (value.target() - to).abs() > 0.01 {
                        value.go(to, glide, now);
                    }
                }
            }
            // Opening, or waiting to: the card starts as the dot under the well.
            rect => *rect = Some(dot.map(Value::new)),
        }
        self.snap = false;
    }

    /// The dot the card opens from and closes into: just below its well, on the well's axis (kept
    /// inside the card's span when the card is pushed off it by the screen edge).
    fn dot(&self) -> [f32; 5] {
        let d = tok::DOT * self.zoom;
        let [x, y, w, _, _] = self.goal;
        let (anchor, top) = self.well.unwrap_or((x + w / 2.0, y));
        let centre = anchor.clamp(x + d / 2.0, (x + w - d / 2.0).max(x + d / 2.0));
        [centre - d / 2.0, top, d, d, d / 2.0]
    }

    /// Whether the window now holds where the card is heading: a waiting card starts opening
    /// (or after `ROOM_WAIT`, whatever the window does).
    pub(super) fn room(&mut self, fits: bool, motion: &Motion, now: Instant) {
        let Some(since) = self.waiting else { return };
        if fits || now.saturating_duration_since(since) >= ROOM_WAIT {
            self.waiting = None;
            self.open_from_dot(motion, now);
        }
    }

    /// The dot shows under the well, drops to the card's top with a small bounce and, on the way
    /// back, grows into the card; the content fades in at the end.
    fn open_from_dot(&mut self, motion: &Motion, now: Instant) {
        let (Some(open), Some(content), Some(grown), Some(rect)) =
            (&mut self.open, &mut self.content, &mut self.grown, &mut self.rect)
        else {
            return;
        };
        let beats = |b: f32| motion.duration_fast().mul_f32(b);
        let (drop, expand) = (beats(tok::DROP_BEATS), beats(tok::EXPAND_BEATS));
        let at = drop.mul_f32(tok::EXPAND_AT);
        let total = at + expand;
        open.go(1.0, Curve::new(Duration::ZERO, beats(tok::DOT_FADE_BEATS), motion.enter), now);
        rect[Y].go(self.goal[Y], Curve::new(Duration::ZERO, drop, motion.spring(tok::DROP_SPRING)), now);
        let grow = Curve::new(at, expand, motion.spring(tok::EXPAND_SPRING));
        for i in [X, W, H, R] {
            rect[i].go(self.goal[i], grow, now);
        }
        grown.go(1.0, grow, now);
        let from = total.mul_f32(tok::CONTENT_FROM);
        content.go(1.0, Curve::new(from, total.saturating_sub(from), motion.standard), now);
    }

    /// The card shrinks back into the dot, which rises into its well while it fades out.
    fn close(&mut self, motion: &Motion, now: Instant) {
        let dot = self.dot();
        let (Some(open), Some(content), Some(grown), Some(rect)) =
            (&mut self.open, &mut self.content, &mut self.grown, &mut self.rect)
        else {
            if let Some(open) = &mut self.open {
                open.go(0.0, Curve::new(Duration::ZERO, motion.duration_fast(), motion.standard), now);
            }
            return;
        };
        let len = motion.duration_fast().mul_f32(tok::CLOSE_BEATS);
        let at = |f: f32| if f >= 1.0 { len } else { len.mul_f32(f) };
        let part = |from: f32, to: f32, easing| Curve::new(at(from), at(to).saturating_sub(at(from)), easing);
        content.go(0.0, part(0.0, tok::CLOSE_CONTENT, motion.standard), now);
        let shrink = part(0.0, tok::CLOSE_SHRINK, motion.standard);
        for i in [X, W, H, R] {
            rect[i].go(dot[i], shrink, now);
        }
        grown.go(0.0, shrink, now);
        rect[Y].go(dot[Y], part(tok::CLOSE_RISE_FROM, 1.0, motion.exit), now);
        open.go(0.0, part(tok::CLOSE_FADE_FROM, 1.0, motion.standard), now);
    }

    /// The region the card needs this frame, given where it is drawn now (window px): this and
    /// the last frame's, so the region never cuts the frame still on screen while it moves.
    pub(super) fn region(&mut self, now: Bounds<Pixels>) -> Bounds<Pixels> {
        union(self.drawn.replace(now), now)
    }

    /// Opacity of `kind`'s content in the card.
    pub(super) fn alpha(&self, kind: Kind, now: Instant) -> f32 {
        self.layers.iter().find(|l| l.kind == kind).map_or(0.0, |l| l.presence.at(now).clamp(0.0, 1.0))
    }

    /// The card now, once it has been aimed.
    pub(super) fn frame(&self, now: Instant) -> Option<Frame> {
        let (rect, open) = (self.rect?, self.open?);
        let [x, y, w, h, r] = rect.map(|v| v.at(now));
        let (w, h) = (w.max(0.0), h.max(0.0));
        let grown = self.grown.map_or(1.0, |g| g.at(now).clamp(0.0, 1.0));
        let round = w.min(h) / 2.0;
        Some(Frame {
            bounds: Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
            radius: (round + (r - round) * grown).clamp(0.0, round),
            alpha: open.at(now).clamp(0.0, 1.0),
            content: self.content.map_or(1.0, |c| c.at(now).clamp(0.0, 1.0)),
            shadow: grown,
        })
    }

    /// Where the card may reach on its way to where it is heading (window px): the card, and
    /// what its size spring passes it by.
    pub(super) fn target(&self) -> Option<Bounds<Pixels>> {
        self.rect?;
        let [x, y, w, h, _] = self.goal;
        let over = tok::EXPAND_SPRING.overshoot;
        let (dx, dy) = (w * over, h * over);
        Some(Bounds::new(point(px(x - dx), px(y)), size(px(w + 2.0 * dx), px(h + dy))))
    }

    /// Forgets contents that finished fading out, and the card once it has closed.
    pub(super) fn prune(&mut self, now: Instant) {
        if self.waiting.is_none() && self.open.is_some_and(|o| o.target() < 0.5 && !o.running(now)) {
            self.clear();
            return;
        }
        self.layers.retain(|l| l.presence.target() > 0.5 || l.presence.running(now));
    }

    pub(super) fn running(&self, now: Instant) -> bool {
        self.waiting.is_some()
            || [self.open, self.content, self.grown].iter().flatten().any(|v| v.running(now))
            || self.rect.is_some_and(|r| r.iter().any(|v| v.running(now)))
            || self.layers.iter().any(|l| l.presence.running(now))
    }
}

/// The card at `frame` with the contents in it (newest last, each with its opacity); every
/// content is centred horizontally and clipped to the card while the card takes its size.
pub(super) fn draw(frame: Frame, contents: Vec<(Card, f32)>, theme: &Theme) -> AnyElement {
    let c = &theme.tokens().colors;
    let radius = px(frame.radius);
    let width = frame.bounds.size.width;
    let layers = contents.into_iter().map(|(card, alpha)| {
        let left = (width - card.bounds.size.width) / 2.0;
        let mut layer = div().absolute().size_full().rounded(radius).opacity(alpha);
        if let Some(fill) = card.fill {
            layer = layer.bg(fill);
        }
        layer
            .child(
                div()
                    .absolute()
                    .left(left)
                    .top_0()
                    .w(card.bounds.size.width)
                    .opacity(frame.content)
                    .child(card.content),
            )
            .into_any_element()
    });
    let shadow = Elevation { y: SHADOW.y * frame.shadow, blur: SHADOW.blur * frame.shadow };
    div()
        .absolute()
        .left(frame.bounds.origin.x)
        .top(frame.bounds.origin.y)
        .w(width)
        .h(frame.bounds.size.height)
        .opacity(frame.alpha)
        .rounded(radius)
        // Under the crossfade, so two half-faded contents never show the shadow through.
        .bg(hsla(c.card_solid))
        .shadow(vec![theme.elevation(shadow, c.shadow_popup.with_opacity(frame.shadow))])
        .overflow_hidden()
        .children(layers)
        .child(
            div()
                .absolute()
                .size_full()
                .rounded(radius)
                .shadow(vec![theme.ring(c.card_stroke), theme.shadow(&Shadow::inset(0.0, 1.0, 0.0, c.highlight))]),
        )
        .into_any_element()
}

/// Smallest bounds holding both.
pub(super) fn union(a: Option<Bounds<Pixels>>, b: Bounds<Pixels>) -> Bounds<Pixels> {
    match a {
        Some(a) => a.union(&b),
        None => b,
    }
}

/// A preview that opens on its well at once and outlives it for a grace while the pointer may
/// be travelling into it (Discord, Agent usage).
#[derive(Default)]
pub(super) struct Hold {
    pub open: bool,
    /// The preview and the way to it, window px.
    area: Option<Bounds<Pixels>>,
}

impl Hold {
    /// Whether it opened now.
    pub(super) fn open(&mut self, notch: &Notch, timer: usize) -> bool {
        notch.kill_timer(timer);
        !std::mem::replace(&mut self.open, true)
    }

    /// The pointer left the well: the preview waits a moment for it.
    pub(super) fn leave(&self, notch: &Notch, timer: usize) {
        if self.open {
            notch.set_timer(timer, HOLD_GRACE_MS);
        }
    }

    /// Whether it was open.
    pub(super) fn close(&mut self, notch: &Notch, timer: usize) -> bool {
        notch.kill_timer(timer);
        std::mem::take(self).open
    }

    pub(super) fn pointer(&self, at: Point<Pixels>, notch: &Notch, timer: usize) {
        if self.area.is_some_and(|area| area.contains(&at)) {
            notch.kill_timer(timer);
        }
    }

    /// The grace ran out: whether it closed (it waits again while the pointer is on the preview).
    pub(super) fn expired(&mut self, at: Point<Pixels>, hovered: bool, notch: &Notch, timer: usize) -> bool {
        if hovered && self.area.is_some_and(|area| area.contains(&at)) {
            notch.set_timer(timer, HOLD_GRACE_MS);
            false
        } else {
            self.close(notch, timer)
        }
    }

    #[cfg_attr(not(any(feature = "discord", feature = "agent-usage")), allow(dead_code))]
    pub(super) fn set_area(&mut self, area: Bounds<Pixels>) {
        self.area = Some(area);
    }
}

impl Dock {
    /// The Discord or Agent usage preview with the timer `timer`, and the notch that runs it.
    fn hold(&mut self, timer: usize) -> (&mut Hold, &Notch) {
        if timer == TIMER_DISCORD { (&mut self.discord, &self.notch) } else { (&mut self.usage, &self.notch) }
    }

    /// The pointer reached `control`: Discord and Agent usage open their preview at once, the
    /// other wells close theirs.
    pub(super) fn sync_holds(&mut self, control: Control, cx: &mut Context<Self>) {
        for (owner, timer) in [(Control::Discord, TIMER_DISCORD), (Control::Usage, TIMER_USAGE)] {
            let (hold, notch) = self.hold(timer);
            let changed = if control == owner { hold.open(notch, timer) } else { hold.close(notch, timer) };
            if changed {
                cx.notify();
            }
        }
    }

    /// The pointer left `control`: whether it owns a held preview, which now waits for it.
    pub(super) fn leave_hold(&mut self, control: Control) -> bool {
        let timer = match control {
            Control::Discord => TIMER_DISCORD,
            Control::Usage => TIMER_USAGE,
            _ => return false,
        };
        let (hold, notch) = self.hold(timer);
        hold.leave(notch, timer);
        true
    }

    /// The pointer left the dock row: an open held preview waits for it. Whether one was open.
    pub(super) fn reset_holds(&mut self) -> bool {
        let mut open = false;
        for timer in [TIMER_DISCORD, TIMER_USAGE] {
            let (hold, notch) = self.hold(timer);
            hold.leave(notch, timer);
            open |= hold.open;
        }
        open
    }

    pub(super) fn close_holds(&mut self, cx: &mut Context<Self>) {
        for timer in [TIMER_DISCORD, TIMER_USAGE] {
            let (hold, notch) = self.hold(timer);
            if hold.close(notch, timer) {
                cx.notify();
            }
        }
    }

    pub(super) fn holds_pointer(&mut self, at: Point<Pixels>) {
        for timer in [TIMER_DISCORD, TIMER_USAGE] {
            let (hold, notch) = self.hold(timer);
            hold.pointer(at, notch, timer);
        }
    }

    pub(super) fn hold_timer(&mut self, timer: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (at, hovered) = (self.on_screen(window.mouse_position()), window.is_window_hovered());
        let (hold, notch) = self.hold(timer);
        if hold.expired(at, hovered, notch, timer) {
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use zuno_core::{
        config::{Appearance, MotionPref},
        theme::Theme as Palette,
        tokens::ResolvedTheme,
    };

    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn motion(pref: MotionPref) -> Motion {
        let prefs = Appearance { motion: pref, ..Appearance::default() };
        ResolvedTheme::resolve(&Palette::resolve("frost"), &prefs, true).motion
    }

    fn card(x: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(56.0)), size(px(w), px(h)))
    }

    #[test]
    fn every_preview_sits_one_gap_below_the_dock_and_on_screen() {
        for z in [1.0_f32, 1.25] {
            let left = (500.0 - 150.0 * z).round();
            assert_eq!(slot(500.0, 300.0 * z, 48.0 * z, 1920.0, z), point(px(left), px((48.0 + GAP) * z)));
        }
        assert_eq!(slot(20.0, 300.0, 48.0, 1920.0, 1.0).x, px(MARGIN));
        assert_eq!(slot(1910.0, 300.0, 48.0, 1920.0, 1.0).x, px(1920.0 - 300.0 - MARGIN));
    }

    #[test]
    fn the_region_holds_the_whole_shadow_and_the_way_up() {
        let region = card_region(card(100.0, 300.0, 200.0), 48.0, 1.0);
        let (side, below) = shadow_reach(SHADOW.y, SHADOW.blur);
        assert_eq!(region.origin, point(px(100.0 - side), px(48.0)));
        assert_eq!(region.right(), px(400.0 + side));
        assert_eq!(region.bottom(), px(256.0 + below));
    }

    /// Under a well centred at x 250 whose bottom is at y 41.
    const WELL: (f32, f32) = (250.0, 41.0);

    fn aim(f: &mut Flyouts, bounds: Bounds<Pixels>, m: &Motion, now: Instant) {
        f.aim(bounds, px(RADIUS), WELL, 1.0, m, now);
    }

    fn rests_as(frame: Frame, bounds: Bounds<Pixels>) {
        assert_eq!(
            (frame.bounds, frame.radius, frame.alpha, frame.content, frame.shadow),
            (bounds, RADIUS, 1.0, 1.0, 1.0)
        );
    }

    fn beats(m: &Motion, b: f32) -> Duration {
        m.duration_fast().mul_f32(b)
    }

    #[test]
    fn opens_from_a_dot_that_drops_bounces_and_grows_into_the_card() {
        let m = motion(MotionPref::Full);
        let now = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Games), &m, now);
        aim(&mut f, card(100.0, 300.0, 200.0), &m, now);
        // Held clear while the window grows to hold it: the motion starts on a frame that is seen.
        let t0 = now + MS(30);
        f.room(false, &m, t0);
        aim(&mut f, card(100.0, 300.0, 200.0), &m, t0);
        f.prune(t0);
        assert_eq!(f.kinds(), vec![Kind::Games], "a waiting card is kept");
        assert_eq!(f.frame(t0).unwrap().alpha, 0.0);
        assert!(f.running(t0));
        f.room(true, &m, t0);
        // A dot on the well's axis, just below it.
        let dot = f.frame(t0).unwrap();
        assert_eq!(dot.bounds, Bounds::new(point(px(250.0 - 4.5), px(41.0)), size(px(9.0), px(9.0))));
        assert_eq!((dot.radius, dot.alpha, dot.content, dot.shadow), (4.5, 0.0, 0.0, 0.0));
        // It drops past the card's top and comes back while still a dot.
        let drop = beats(&m, tok::DROP_BEATS);
        let bounce = f.frame(t0 + drop.mul_f32(tok::DROP_SPRING.peak)).unwrap();
        assert!(bounce.bounds.origin.y > px(57.0), "{:?}", bounce.bounds.origin.y);
        assert_eq!(bounce.bounds.size, size(px(9.0), px(9.0)));
        assert_eq!(bounce.alpha, 1.0);
        // On the rebound it grows into the card, centred on the well, the content still clear.
        let at = drop.mul_f32(tok::EXPAND_AT);
        let total = at + beats(&m, tok::EXPAND_BEATS);
        let mid = f.frame(t0 + at + (total - at) / 3).unwrap();
        assert!(mid.bounds.size.width > px(9.0) && mid.bounds.size.width < px(320.0));
        assert!((f32::from(mid.bounds.center().x) - 250.0).abs() < 1.0);
        assert!(mid.radius > RADIUS * 1.5 && mid.content == 0.0, "{mid:?}");
        assert!(f.frame(t0 + total.mul_f32(tok::CONTENT_FROM) - MS(1)).unwrap().content == 0.0);
        assert!(f.frame(t0 + total - MS(16)).unwrap().content > 0.8);
        // Then it rests as the card: about 0.21 s in all.
        assert!(total >= MS(190) && total <= MS(230), "{total:?}");
        rests_as(f.frame(t0 + total).unwrap(), card(100.0, 300.0, 200.0));
        assert!(!f.running(t0 + total));
        assert_eq!(f.alpha(Kind::Games, t0), 1.0);
    }

    #[test]
    fn the_window_holds_the_cards_overshoot() {
        let m = motion(MotionPref::Full);
        let now = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Games), &m, now);
        aim(&mut f, card(100.0, 300.0, 200.0), &m, now);
        f.room(true, &m, now);
        let reach = f.target().unwrap();
        let end = now + beats(&m, tok::DROP_BEATS * tok::EXPAND_AT + tok::EXPAND_BEATS);
        for i in 0..=60 {
            let b = f.frame(now + (end - now) * i / 60).unwrap().bounds;
            assert!(b.left() >= reach.left() && b.right() <= reach.right() && b.bottom() <= reach.bottom(), "{b:?}");
        }
    }

    #[test]
    fn another_well_moves_and_resizes_the_one_card_while_contents_crossfade() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Games), &m, t0);
        aim(&mut f, card(100.0, 300.0, 200.0), &m, t0);
        f.room(true, &m, t0);
        let t1 = t0 + MS(400);
        f.want(Some(Kind::Subs), &m, t1);
        assert_eq!(f.kinds(), vec![Kind::Subs, Kind::Games]);
        aim(&mut f, card(500.0, 260.0, 320.0), &m, t1);
        // Still where the old card was, fully shown, with the new content still clear.
        rests_as(f.frame(t1).unwrap(), card(100.0, 300.0, 200.0));
        assert_eq!((f.alpha(Kind::Subs, t1), f.alpha(Kind::Games, t1)), (0.0, 1.0));
        let mid = f.frame(t1 + MS(60)).unwrap();
        assert!(mid.bounds.origin.x > px(100.0) && mid.bounds.origin.x < px(500.0));
        assert!(mid.bounds.size.height > px(200.0) && mid.bounds.size.height < px(320.0));
        assert_eq!((mid.bounds.origin.y, mid.radius, mid.alpha, mid.content), (px(56.0), RADIUS, 1.0, 1.0), "no dot");
        let end = t1 + m.duration_faster() / 2 + m.duration_fast();
        f.prune(end);
        assert_eq!(f.kinds(), vec![Kind::Subs]);
        rests_as(f.frame(end).unwrap(), card(500.0, 260.0, 320.0));
        assert_eq!(f.alpha(Kind::Subs, end), 1.0);
    }

    #[test]
    fn closing_shrinks_the_card_into_the_dot_which_rises_and_fades() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Media), &m, t0);
        aim(&mut f, card(10.0, 260.0, 120.0), &m, t0);
        f.room(true, &m, t0);
        let t1 = t0 + MS(400);
        f.want(None, &m, t1);
        assert!(f.shows(Kind::Media) && f.wanted().is_none());
        let len = beats(&m, tok::CLOSE_BEATS);
        assert!(len >= MS(130) && len <= MS(160), "{len:?}");
        let early = f.frame(t1 + len / 4).unwrap();
        assert!(early.content < 1.0 && early.alpha == 1.0 && early.bounds.size.width < px(260.0));
        let shrunk = f.frame(t1 + len.mul_f32(tok::CLOSE_SHRINK)).unwrap();
        assert_eq!(shrunk.bounds.size, size(px(9.0), px(9.0)));
        assert_eq!(shrunk.content, 0.0);
        let rising = f.frame(t1 + len.mul_f32(0.85)).unwrap();
        assert!(rising.bounds.origin.y < px(56.0) && rising.alpha < 0.5, "{rising:?}");
        // No cliff: the last frames before it is gone are already faint.
        assert!(f.frame(t1 + len - MS(16)).unwrap().alpha < 0.1);
        f.prune(t1 + len);
        assert!(!f.visible() && f.frame(t1 + len).is_none());
    }

    #[test]
    fn coming_back_reverses_the_close_without_a_new_dot() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Discord), &m, t0);
        aim(&mut f, card(0.0, 260.0, 100.0), &m, t0);
        f.room(true, &m, t0);
        let t1 = t0 + MS(400);
        f.want(None, &m, t1);
        let t2 = t1 + MS(90);
        let before = f.frame(t2).unwrap();
        f.want(Some(Kind::Discord), &m, t2);
        aim(&mut f, card(0.0, 260.0, 100.0), &m, t2);
        assert_eq!(f.kinds(), vec![Kind::Discord]);
        assert!((f.frame(t2).unwrap().alpha - before.alpha).abs() < 1e-3);
        assert_eq!(f.frame(t2).unwrap().bounds, before.bounds);
        rests_as(f.frame(t2 + m.duration_fast()).unwrap(), card(0.0, 260.0, 100.0));
    }

    #[test]
    fn a_card_opens_anyway_if_the_window_never_grows() {
        let m = motion(MotionPref::Full);
        let now = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Games), &m, now);
        aim(&mut f, card(100.0, 300.0, 200.0), &m, now);
        f.room(false, &m, now + ROOM_WAIT);
        assert!(f.frame(now + ROOM_WAIT + MS(100)).unwrap().alpha > 0.0);
    }

    #[test]
    fn reduced_motion_opens_without_bounce() {
        let m = motion(MotionPref::Reduced);
        let now = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Games), &m, now);
        aim(&mut f, card(100.0, 300.0, 200.0), &m, now);
        f.room(true, &m, now);
        let end = now + beats(&m, tok::DROP_BEATS * tok::EXPAND_AT + tok::EXPAND_BEATS);
        for i in 0..=40 {
            let b = f.frame(now + (end - now) * i / 40).unwrap().bounds;
            assert!(b.top() <= px(56.0) && b.size.width <= px(300.0) && b.size.height <= px(200.0), "{b:?}");
        }
        rests_as(f.frame(end).unwrap(), card(100.0, 300.0, 200.0));
    }

    #[test]
    fn the_region_holds_the_last_frame_and_this_one() {
        let mut f = Flyouts::default();
        assert_eq!(f.region(card(100.0, 300.0, 200.0)), card(100.0, 300.0, 200.0));
        assert_eq!(f.region(card(140.0, 300.0, 240.0)), card(100.0, 340.0, 240.0));
        assert_eq!(f.region(card(140.0, 300.0, 240.0)), card(140.0, 300.0, 240.0));
    }

    #[test]
    fn motion_off_is_instant() {
        let m = motion(MotionPref::Off);
        let now = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Games), &m, now);
        aim(&mut f, card(10.0, 300.0, 200.0), &m, now);
        assert_eq!(f.frame(now).unwrap().alpha, 0.0, "not before the window holds it");
        f.room(true, &m, now);
        rests_as(f.frame(now).unwrap(), card(10.0, 300.0, 200.0));
        f.want(Some(Kind::Agents), &m, now);
        aim(&mut f, card(90.0, 300.0, 150.0), &m, now);
        assert_eq!(f.frame(now).unwrap().bounds, card(90.0, 300.0, 150.0));
        f.prune(now);
        assert_eq!(f.kinds(), vec![Kind::Agents]);
        f.want(None, &m, now);
        f.prune(now);
        assert!(!f.visible() && !f.running(now));
    }
}

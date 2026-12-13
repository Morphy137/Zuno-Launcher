//! One card for every preview under a dock well. Opening fades it in and lets it rise a few px,
//! closing fades it out and lets it sink; moving to another well never closes and reopens: the
//! same card glides to the new well and takes the new preview's size while the old content
//! fades out inside it and the new content fades in, so only one card is ever on screen. Each
//! kind still decides when it is open (its hover intent and leave grace) and lays out its content;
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
};

/// Gap between the dock and every preview, page px.
pub(super) const GAP: f32 = sizes::POPUP_GAP;
/// Previews keep this far from the screen edges, page px.
const MARGIN: f32 = sizes::SCREEN_MARGIN;
/// Corner radius of a preview card, page px.
pub(super) const RADIUS: f32 = sizes::preview::RADIUS;
/// How far a preview rises into place on open and sinks on close, page px.
const RISE: f32 = 6.0;
/// The card's open takes this many `fast` beats: a little longer than its close, so the fade is
/// seen from its first frames instead of landing almost opaque.
const OPEN_BEATS: f32 = 1.2;
/// A card waits at most this long for the window to grow before it opens anyway.
const ROOM_WAIT: Duration = Duration::from_millis(100);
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
            Control::Action(_) => Self::Actions,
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

/// The card this frame: where it is and its opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    pub bounds: Bounds<Pixels>,
    pub alpha: f32,
}

/// The preview card on screen and the contents in it, oldest first.
#[derive(Default)]
pub(super) struct Flyouts {
    layers: Vec<Layer>,
    wanted: Option<Kind>,
    /// 0 closed → 1 open: the card's opacity, and how far it has risen into place.
    open: Option<Value>,
    /// A card just wanted waits (shown at 0) until the window has room for it, so its fade starts
    /// on the first frame it can be seen: when it began waiting and the open it will run.
    waiting: Option<(Instant, Curve)>,
    /// The card's region on the last frame: the region holds it and the new one while the card
    /// moves, since the old frame stays on screen until the new one is presented.
    drawn: Option<Bounds<Pixels>>,
    /// Left, width and height of the card, window px, gliding to the wanted preview's own.
    rect: Option<[Value; 3]>,
    /// Top of the card (the dock's bottom plus the gap) and the zoom it was placed at.
    top: f32,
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
        // Opacity follows the standard ease-in-out both ways: the first frames are nearly clear
        // and the last ones nearly gone, so neither end reads as a cut.
        let close = Curve::new(Duration::ZERO, motion.duration_fast(), motion.standard);
        let open = Curve::new(Duration::ZERO, motion.duration_fast().mul_f32(OPEN_BEATS), motion.standard);
        let enter = Curve::new(Duration::ZERO, motion.duration_fast(), motion.enter);
        let Some(kind) = wanted else {
            // The card fades out with its content as it is.
            self.waiting = None;
            if let Some(value) = &mut self.open {
                value.go(0.0, close, now);
            }
            return;
        };
        let shown = self.open.is_some_and(|o| o.at(now) > 0.01) && !self.layers.is_empty();
        if !shown {
            // Also with motion off: a card drawn before the window grows shows cut for a frame.
            self.open = Some(Value::new(0.0));
            self.waiting = Some((now, open));
            self.layers = vec![Layer { kind, presence: Value::new(1.0) }];
            self.snap = true;
            return;
        }
        if let Some(value) = &mut self.open {
            value.go(1.0, open, now);
        }
        // The old content leaves quickly and the new one comes in a beat later, so the two are
        // never both legible.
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

    /// The wanted preview's card is at `bounds` (window px): the card heads there.
    pub(super) fn aim(&mut self, bounds: Bounds<Pixels>, zoom: f32, motion: &Motion, now: Instant) {
        let target = [f32::from(bounds.origin.x), f32::from(bounds.size.width), f32::from(bounds.size.height)];
        self.top = f32::from(bounds.origin.y);
        self.zoom = zoom;
        let glide = Curve::new(Duration::ZERO, motion.duration_fast(), motion.enter);
        match &mut self.rect {
            Some(rect) if !self.snap => {
                for (value, to) in rect.iter_mut().zip(target) {
                    if (value.target() - to).abs() > 0.01 {
                        value.go(to, glide, now);
                    }
                }
            }
            rect => *rect = Some(target.map(Value::new)),
        }
        self.snap = false;
    }

    /// Whether the window now holds where the card is heading: a waiting card starts opening
    /// (or after `ROOM_WAIT`, whatever the window does).
    pub(super) fn room(&mut self, fits: bool, now: Instant) {
        let Some((since, curve)) = self.waiting else { return };
        if fits || now.saturating_duration_since(since) >= ROOM_WAIT {
            self.waiting = None;
            if let Some(value) = &mut self.open {
                value.go(1.0, curve, now);
            }
        }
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
        let ([x, w, h], open) = (self.rect?, self.open?);
        let alpha = open.at(now).clamp(0.0, 1.0);
        let y = self.top + (1.0 - alpha) * RISE * self.zoom;
        Some(Frame { bounds: Bounds::new(point(px(x.at(now)), px(y)), size(px(w.at(now)), px(h.at(now)))), alpha })
    }

    /// Where the card is heading (window px).
    pub(super) fn target(&self) -> Option<Bounds<Pixels>> {
        let [x, w, h] = self.rect?;
        Some(Bounds::new(point(px(x.target()), px(self.top)), size(px(w.target()), px(h.target()))))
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
            || self.open.is_some_and(|o| o.running(now))
            || self.rect.is_some_and(|r| r.iter().any(|v| v.running(now)))
            || self.layers.iter().any(|l| l.presence.running(now))
    }
}

/// The card at `frame` with the contents in it (newest last, each with its opacity); every
/// content is centred horizontally and clipped to the card while the card takes its size.
pub(super) fn draw(frame: Frame, contents: Vec<(Card, f32)>, theme: &Theme) -> AnyElement {
    let c = &theme.tokens().colors;
    let radius = contents.last().map_or(theme.px(RADIUS), |(card, _)| card.radius);
    let width = frame.bounds.size.width;
    let layers = contents.into_iter().map(|(card, alpha)| {
        let left = (width - card.bounds.size.width) / 2.0;
        let mut layer = div().absolute().size_full().rounded(radius).opacity(alpha);
        if let Some(fill) = card.fill {
            layer = layer.bg(fill);
        }
        layer
            .child(div().absolute().left(left).top_0().w(card.bounds.size.width).child(card.content))
            .into_any_element()
    });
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
        .shadow(vec![theme.elevation(SHADOW, c.shadow_popup)])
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

    #[test]
    fn opens_with_a_fade_and_a_rise_then_rests() {
        let m = motion(MotionPref::Full);
        let now = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Games), &m, now);
        f.aim(card(100.0, 300.0, 200.0), 1.0, &m, now);
        // Held clear while the window grows to hold it: the fade starts on a frame that is seen.
        let later = now + MS(30);
        f.room(false, later);
        f.prune(later);
        assert_eq!(f.kinds(), vec![Kind::Games], "a waiting card is kept");
        assert_eq!(f.frame(later).unwrap().alpha, 0.0);
        assert!(f.running(later));
        f.room(true, later);
        let start = f.frame(later).unwrap();
        assert_eq!(start.alpha, 0.0);
        assert_eq!(start.bounds.origin, point(px(100.0), px(56.0 + RISE)));
        assert_eq!(f.alpha(Kind::Games, later), 1.0);
        // One frame in, the card is still mostly clear and has barely risen.
        let first = f.frame(later + MS(16)).unwrap();
        assert!(first.alpha > 0.0 && first.alpha < 0.1, "{}", first.alpha);
        let end = later + m.duration_fast().mul_f32(OPEN_BEATS);
        assert_eq!(f.frame(end).unwrap(), Frame { bounds: card(100.0, 300.0, 200.0), alpha: 1.0 });
        assert!(!f.running(end));
    }

    #[test]
    fn another_well_moves_and_resizes_the_one_card_while_contents_crossfade() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Games), &m, t0);
        f.aim(card(100.0, 300.0, 200.0), 1.0, &m, t0);
        f.room(true, t0);
        let t1 = t0 + MS(400);
        f.want(Some(Kind::Subs), &m, t1);
        assert_eq!(f.kinds(), vec![Kind::Subs, Kind::Games]);
        f.aim(card(500.0, 260.0, 320.0), 1.0, &m, t1);
        // Still where the old card was, fully shown, with the new content still clear.
        let start = f.frame(t1).unwrap();
        assert_eq!((start.bounds, start.alpha), (card(100.0, 300.0, 200.0), 1.0));
        assert_eq!((f.alpha(Kind::Subs, t1), f.alpha(Kind::Games, t1)), (0.0, 1.0));
        let mid = f.frame(t1 + MS(60)).unwrap();
        assert!(mid.bounds.origin.x > px(100.0) && mid.bounds.origin.x < px(500.0));
        assert!(mid.bounds.size.height > px(200.0) && mid.bounds.size.height < px(320.0));
        assert_eq!(mid.bounds.origin.y, px(56.0), "no rise while switching");
        let end = t1 + m.duration_faster() / 2 + m.duration_fast();
        f.prune(end);
        assert_eq!(f.kinds(), vec![Kind::Subs]);
        assert_eq!(f.frame(end).unwrap(), Frame { bounds: card(500.0, 260.0, 320.0), alpha: 1.0 });
        assert_eq!(f.alpha(Kind::Subs, end), 1.0);
    }

    #[test]
    fn closing_fades_the_card_out_and_sinks_then_is_gone() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Media), &m, t0);
        f.aim(card(10.0, 250.0, 120.0), 1.0, &m, t0);
        f.room(true, t0);
        let t1 = t0 + MS(400);
        f.want(None, &m, t1);
        assert!(f.shows(Kind::Media) && f.wanted().is_none());
        let mid = f.frame(t1 + MS(40)).unwrap();
        assert!(mid.alpha < 1.0 && mid.bounds.origin.y > px(56.0));
        assert_eq!(f.alpha(Kind::Media, t1 + MS(40)), 1.0, "the content goes with the card");
        // No cliff: the last frames before it is gone are already faint.
        let late = f.frame(t1 + m.duration_fast() - MS(16)).unwrap();
        assert!(late.alpha < 0.05, "{}", late.alpha);
        f.prune(t1 + m.duration_fast());
        assert!(!f.visible() && f.frame(t1 + m.duration_fast()).is_none());
    }

    #[test]
    fn coming_back_reverses_the_fade_out() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Discord), &m, t0);
        f.aim(card(0.0, 260.0, 100.0), 1.0, &m, t0);
        f.room(true, t0);
        let t1 = t0 + MS(400);
        f.want(None, &m, t1);
        let t2 = t1 + MS(40);
        let before = f.frame(t2).unwrap().alpha;
        f.want(Some(Kind::Discord), &m, t2);
        assert_eq!(f.kinds(), vec![Kind::Discord]);
        assert!((f.frame(t2).unwrap().alpha - before).abs() < 1e-3);
    }

    #[test]
    fn a_card_opens_anyway_if_the_window_never_grows() {
        let m = motion(MotionPref::Full);
        let now = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Games), &m, now);
        f.aim(card(100.0, 300.0, 200.0), 1.0, &m, now);
        f.room(false, now + ROOM_WAIT);
        assert!(f.frame(now + ROOM_WAIT + MS(100)).unwrap().alpha > 0.0);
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
        f.aim(card(10.0, 300.0, 200.0), 1.0, &m, now);
        assert_eq!(f.frame(now).unwrap().alpha, 0.0, "not before the window holds it");
        f.room(true, now);
        assert_eq!(f.frame(now).unwrap(), Frame { bounds: card(10.0, 300.0, 200.0), alpha: 1.0 });
        f.want(Some(Kind::Agents), &m, now);
        f.aim(card(90.0, 300.0, 150.0), 1.0, &m, now);
        assert_eq!(f.frame(now).unwrap().bounds, card(90.0, 300.0, 150.0));
        f.prune(now);
        assert_eq!(f.kinds(), vec![Kind::Agents]);
        f.want(None, &m, now);
        f.prune(now);
        assert!(!f.visible() && !f.running(now));
    }
}

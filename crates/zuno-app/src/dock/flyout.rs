//! One lifecycle for every preview under a dock well. A preview fades in and rises a few px
//! when it opens, fades out and sinks when it closes, and moving to another well never closes
//! and reopens: the open card glides to the new well while the old content fades out and the
//! new one fades in on top of it. Each kind still decides when it is open (its hover intent and
//! leave grace); this only draws the change. Values move while a transition runs and the view
//! requests frames for exactly that long; with motion off (or Windows animations off) every
//! duration is zero and the preview simply appears and disappears.

use std::time::{Duration, Instant};

use zuno_core::{dock::notch::Notch, tokens::Motion};
use zuno_shell::gpui::{
    AnyElement, Bounds, Context, IntoElement as _, ParentElement as _, Pixels, Point, Styled as _, Window, div, px,
};

use super::{
    Control, Dock, TIMER_DISCORD, TIMER_USAGE,
    motion::{Curve, MotionExt as _, Value},
    netflyout::{self, Which},
};

/// How far a preview rises into place on open and sinks on close, page px.
const RISE: f32 = 6.0;
/// The pointer's time to travel from a Discord or Agent usage well into its preview.
const HOLD_GRACE_MS: u32 = 250;
/// Layers kept at once: the shown preview and the ones still fading out under it.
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

struct Layer {
    kind: Kind,
    /// 0 hidden → 1 shown.
    presence: Value,
    /// Rises in on open and sinks on close; a preview that took over from another slides
    /// sideways instead.
    rises: bool,
    /// The shared position jumps to this layer's own the first time it is placed.
    snap: bool,
}

/// What a layer draws this frame: horizontal and vertical offset from where its kind placed it,
/// and its opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Placement {
    pub dx: f32,
    pub dy: f32,
    pub alpha: f32,
}

/// The previews on screen, oldest first; the last one is the wanted one while any is wanted.
#[derive(Default)]
pub(super) struct Flyouts {
    layers: Vec<Layer>,
    /// Horizontal centre every layer is drawn at, window px: the wanted preview's own centre,
    /// eased there when the wanted preview changes.
    x: Option<Value>,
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
        self.layers.last().filter(|l| l.presence.target() > 0.5).map(|l| l.kind)
    }

    /// Layers to draw, newest first (the newest places the shared position for the others).
    pub(super) fn kinds(&self) -> Vec<Kind> {
        self.layers.iter().rev().map(|l| l.kind).collect()
    }

    /// Drops every layer at once (the dock collapses with its own motion).
    pub(super) fn clear(&mut self) {
        self.layers.clear();
        self.x = None;
    }

    /// Follows the preview that should show now.
    pub(super) fn want(&mut self, wanted: Option<Kind>, motion: &Motion, now: Instant) {
        if self.wanted() == wanted {
            return;
        }
        let visible = self.layers.iter().any(|l| l.presence.at(now) > 0.01);
        let exit = Curve::new(Duration::ZERO, motion.duration_faster(), motion.exit);
        for layer in &mut self.layers {
            if layer.presence.target() > 0.5 {
                // Closing with nothing after it sinks; giving way to another glides with it.
                layer.rises = layer.rises || wanted.is_none();
                layer.presence.go(0.0, exit, now);
            }
        }
        let Some(kind) = wanted else { return };
        let enter = Curve::new(Duration::ZERO, motion.duration_fast(), motion.enter);
        let layer = match self.layers.iter().position(|l| l.kind == kind) {
            // Back to a preview still fading out: it heads back from where it is.
            Some(i) => {
                let mut layer = self.layers.remove(i);
                layer.presence.go(1.0, enter, now);
                layer
            }
            None => {
                let mut presence = Value::new(0.0);
                presence.go(1.0, enter, now);
                Layer { kind, presence, rises: !visible, snap: !visible }
            }
        };
        self.layers.push(layer);
        if self.layers.len() > MAX_LAYERS {
            self.layers.drain(..self.layers.len() - MAX_LAYERS);
        }
    }

    /// Where `kind`, which its owner placed centred on `center` (window px), draws now.
    /// Call it newest layer first.
    pub(super) fn place(&mut self, kind: Kind, center: f32, zoom: f32, motion: &Motion, now: Instant) -> Placement {
        let wanted = self.wanted() == Some(kind);
        let Some(layer) = self.layers.iter_mut().find(|l| l.kind == kind) else {
            return Placement { dx: 0.0, dy: 0.0, alpha: 1.0 };
        };
        if wanted {
            let glide = Curve::new(Duration::ZERO, motion.duration_fast(), motion.enter);
            match &mut self.x {
                Some(x) if !layer.snap => x.go(center, glide, now),
                x => *x = Some(Value::new(center)),
            }
            layer.snap = false;
        }
        let alpha = layer.presence.at(now).clamp(0.0, 1.0);
        let dx = self.x.map_or(0.0, |x| x.at(now) - center);
        let dy = if layer.rises { (1.0 - alpha) * RISE * zoom } else { 0.0 };
        Placement { dx, dy, alpha }
    }

    /// Forgets layers that finished fading out.
    pub(super) fn prune(&mut self, now: Instant) {
        self.layers.retain(|l| l.presence.target() > 0.5 || l.presence.running(now));
        if self.layers.is_empty() {
            self.x = None;
        }
    }

    pub(super) fn running(&self, now: Instant) -> bool {
        self.layers.iter().any(|l| l.presence.running(now)) || self.x.is_some_and(|x| x.running(now))
    }
}

/// `element` drawn at `placement`, and the window region it needs there.
pub(super) fn wrap(element: AnyElement, region: Bounds<Pixels>, placement: Placement) -> (AnyElement, Bounds<Pixels>) {
    let Placement { dx, dy, alpha } = placement;
    let element =
        div().absolute().left(px(dx)).top(px(dy)).size_full().opacity(alpha).child(element).into_any_element();
    let mut region = region;
    region.origin.x += px(dx);
    region.origin.y += px(dy.min(0.0));
    region.size.height += px(dy.abs());
    (element, region)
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
        let (at, hovered) = (window.mouse_position(), window.is_window_hovered());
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

    #[test]
    fn opens_with_a_fade_and_a_rise_then_rests() {
        let m = motion(MotionPref::Full);
        let now = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Games), &m, now);
        let start = f.place(Kind::Games, 100.0, 1.0, &m, now);
        assert_eq!((start.alpha, start.dx), (0.0, 0.0));
        assert!((start.dy - RISE).abs() < 1e-3);
        assert!(f.running(now));
        let end = now + m.duration_fast();
        let rest = f.place(Kind::Games, 100.0, 1.0, &m, end);
        assert_eq!(rest, Placement { dx: 0.0, dy: 0.0, alpha: 1.0 });
        assert!(!f.running(end));
    }

    #[test]
    fn another_well_glides_and_crossfades_instead_of_reopening() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Games), &m, t0);
        let t1 = t0 + MS(400);
        f.place(Kind::Games, 100.0, 1.0, &m, t1);
        f.want(Some(Kind::Subs), &m, t1);
        assert_eq!(f.kinds(), vec![Kind::Subs, Kind::Games]);
        let new = f.place(Kind::Subs, 300.0, 1.0, &m, t1);
        let old = f.place(Kind::Games, 100.0, 1.0, &m, t1);
        // Both start where the old preview was, with no rise.
        assert_eq!((new.dx, new.dy, new.alpha), (-200.0, 0.0, 0.0));
        assert_eq!((old.dx, old.dy, old.alpha), (0.0, 0.0, 1.0));
        let mid = t1 + MS(60);
        let (new, old) = (f.place(Kind::Subs, 300.0, 1.0, &m, mid), f.place(Kind::Games, 100.0, 1.0, &m, mid));
        assert!(new.dx > -200.0 && new.dx < 0.0 && (old.dx - new.dx - 200.0).abs() < 1e-3);
        assert!(new.alpha > 0.0 && old.alpha < 1.0);
        let end = t1 + m.duration_fast();
        f.prune(end);
        assert_eq!(f.kinds(), vec![Kind::Subs]);
        assert_eq!(f.place(Kind::Subs, 300.0, 1.0, &m, end), Placement { dx: 0.0, dy: 0.0, alpha: 1.0 });
    }

    #[test]
    fn closing_fades_out_and_sinks_then_is_gone() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Media), &m, t0);
        let t1 = t0 + MS(400);
        f.place(Kind::Media, 50.0, 1.0, &m, t1);
        f.want(None, &m, t1);
        assert!(f.shows(Kind::Media) && f.wanted().is_none());
        let mid = f.place(Kind::Media, 50.0, 1.0, &m, t1 + MS(40));
        assert!(mid.alpha < 1.0 && mid.dy > 0.0);
        let end = t1 + m.duration_faster();
        f.prune(end);
        assert!(!f.visible());
    }

    #[test]
    fn coming_back_reverses_the_fade_out() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Discord), &m, t0);
        let t1 = t0 + MS(400);
        f.want(None, &m, t1);
        let t2 = t1 + MS(40);
        let before = f.place(Kind::Discord, 0.0, 1.0, &m, t2).alpha;
        f.want(Some(Kind::Discord), &m, t2);
        assert_eq!(f.kinds(), vec![Kind::Discord]);
        assert!((f.place(Kind::Discord, 0.0, 1.0, &m, t2).alpha - before).abs() < 1e-3);
    }

    #[test]
    fn motion_off_is_instant() {
        let m = motion(MotionPref::Off);
        let now = Instant::now();
        let mut f = Flyouts::default();
        f.want(Some(Kind::Games), &m, now);
        assert_eq!(f.place(Kind::Games, 10.0, 1.0, &m, now), Placement { dx: 0.0, dy: 0.0, alpha: 1.0 });
        f.want(Some(Kind::Agents), &m, now);
        assert_eq!(f.place(Kind::Agents, 90.0, 1.0, &m, now), Placement { dx: 0.0, dy: 0.0, alpha: 1.0 });
        f.prune(now);
        assert_eq!(f.kinds(), vec![Kind::Agents]);
        f.want(None, &m, now);
        f.prune(now);
        assert!(!f.visible() && !f.running(now));
    }
}

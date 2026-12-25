//! How a desktop card moves as an object: it comes in and goes away, rises when it can be picked
//! up and while it is held, lands when it is let go, is drawn into the place it snaps to, and
//! shows its lock. Every value rests by itself, so nothing is drawn while nothing changes.

use std::time::{Duration, Instant};

use zuno_core::tokens::{Motion, sizes::Elevation};

use crate::dock::motion::{Curve, MotionExt as _, Spring, Value};

/// How high the pointer over a card lifts it, as a share of a held one.
const HOVER: f32 = 0.35;
/// The shadow of a held card (its reach stays within the window's margin), and its rise, page px.
const HELD: Elevation = Elevation { y: 8.0, blur: 14.0 };
const RISE: f32 = 2.0;
/// Where a card comes in from, page px below its place.
const ENTER: f32 = 10.0;
/// Opacity while it follows a drag out of the hub.
const GHOST: f32 = 0.9;
/// A card let go falls a hair past its height and rests.
const LAND: Spring = Spring::new(0.14, 0.45);
/// How long the lock stays up.
const LOCK_FOR: Duration = Duration::from_millis(900);

pub(super) struct Afloat {
    /// 0 gone → 1 here.
    shown: Value,
    /// How far below its place it still is, page px: it is legible before it stops.
    below: Value,
    /// 0 on the desktop → 1 held.
    height: Value,
    lock: Value,
    /// Drops the lock badge again.
    lock_until: Option<Instant>,
    /// It goes away: it takes no input any more.
    pub leaving: bool,
}

impl Afloat {
    /// A card about to come in; a ghost already hangs from the pointer.
    pub(super) fn new(ghost: bool) -> Self {
        Self {
            shown: Value::new(0.0),
            below: Value::new(if ghost { 0.0 } else { ENTER }),
            height: Value::new(if ghost { 1.0 } else { 0.0 }),
            lock: Value::new(0.0),
            lock_until: None,
            leaving: false,
        }
    }

    pub(super) fn enter(&mut self, ghost: bool, m: &Motion, now: Instant) {
        if !self.leaving {
            let fade = Curve::new(Duration::ZERO, m.duration_faster(), m.enter);
            aim(&mut self.shown, if ghost { GHOST } else { 1.0 }, fade, now);
            aim(&mut self.below, 0.0, Curve::new(Duration::ZERO, m.duration_normal(), m.enter), now);
        }
    }

    /// Fades it out; returns how long that takes.
    pub(super) fn leave(&mut self, m: &Motion, now: Instant) -> Duration {
        self.leaving = true;
        self.shown.go(0.0, Curve::new(Duration::ZERO, m.duration_faster(), m.exit), now);
        m.duration_faster()
    }

    /// The card is held or let go, or the pointer is over it.
    pub(super) fn lift(&mut self, held: bool, hovered: bool, m: &Motion, now: Instant) {
        let (to, from) = (if held { 1.0 } else { HOVER * f32::from(u8::from(hovered)) }, self.height.target());
        let over = match (held, from == 1.0) {
            (true, _) => Curve::new(Duration::ZERO, m.duration_faster(), m.enter),
            (false, true) => Curve::new(Duration::ZERO, m.duration_normal(), m.spring(LAND)),
            (false, false) => Curve::new(Duration::ZERO, m.duration_fast(), m.enter),
        };
        aim(&mut self.height, to, over, now);
    }

    /// Shows the lock for a moment; returns when to look again.
    pub(super) fn show_lock(&mut self, m: &Motion, now: Instant) -> Duration {
        aim(&mut self.lock, 1.0, Curve::new(Duration::ZERO, m.duration_fast(), m.enter), now);
        self.lock_until = Some(now + LOCK_FOR);
        LOCK_FOR
    }

    /// Drops the lock when its time is over.
    pub(super) fn drop_lock(&mut self, m: &Motion, now: Instant) {
        if self.lock_until.is_some_and(|until| now >= until) {
            self.lock_until = None;
            self.lock.go(0.0, Curve::new(Duration::ZERO, m.duration_fast(), m.exit), now);
        }
    }

    pub(super) fn opacity(&self, now: Instant) -> f32 {
        self.shown.at(now).clamp(0.0, 1.0)
    }

    pub(super) fn lock(&self, now: Instant) -> f32 {
        self.lock.at(now).clamp(0.0, 1.0)
    }

    /// Offset from its place, page px (down is positive).
    pub(super) fn offset(&self, now: Instant) -> f32 {
        self.below.at(now) - RISE * self.height.at(now)
    }

    pub(super) fn shadow(&self, now: Instant) -> Elevation {
        let (rest, t) = (Elevation::DESKTOP, self.height.at(now).max(0.0));
        Elevation { y: rest.y + (HELD.y - rest.y) * t, blur: rest.blur + (HELD.blur - rest.blur) * t }
    }

    pub(super) fn running(&self, now: Instant) -> bool {
        [&self.shown, &self.below, &self.height, &self.lock].iter().any(|value| value.running(now))
    }
}

fn aim(value: &mut Value, to: f32, over: Curve, now: Instant) {
    if value.target() != to {
        value.go(to, over, now);
    }
}

/// Draws a held card into the place it snaps to, one axis, and lets it go again: the card is never
/// further than the snapping reach from the pointer, and never jumps.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Magnet {
    /// From where the pointer holds the card to where it snaps, physical px.
    pull: f32,
    place: Option<i32>,
    share: Value,
}

impl Magnet {
    /// Where the card is drawn when the pointer holds it at `held` and it snaps to `snapped`
    /// (the same when nothing is near).
    pub(super) fn at(&mut self, held: i32, snapped: i32, m: &Motion, now: Instant) -> i32 {
        let place = (held != snapped).then_some(snapped).or(self.place.filter(|p| *p == held));
        if place != self.place {
            let shown = self.pull * self.share.at(now);
            let over = Curve::new(Duration::ZERO, m.duration_faster(), m.enter);
            if place.is_some() {
                self.pull = (snapped - held) as f32;
                let from = if self.pull == 0.0 { 1.0 } else { (shown / self.pull).clamp(-1.0, 1.0) };
                self.share.set(from);
                self.share.go(1.0, over, now);
            } else {
                self.share.go(0.0, over, now);
            }
            self.place = place;
        } else if place.is_some() {
            self.pull = (snapped - held) as f32;
        }
        held + (self.pull * self.share.at(now)).round() as i32
    }

    pub(super) fn running(&self, now: Instant) -> bool {
        self.share.running(now)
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
    fn a_card_comes_in_and_rests_on_the_desktop() {
        let (m, t0) = (motion(MotionPref::Full), Instant::now());
        let mut card = Afloat::new(false);
        card.enter(false, &m, t0);
        assert_eq!((card.opacity(t0), card.offset(t0)), (0.0, ENTER));
        let end = t0 + MS(400);
        assert_eq!((card.opacity(end), card.offset(end), card.shadow(end)), (1.0, 0.0, Elevation::DESKTOP));
        assert!(!card.running(end));
        assert_eq!(card.leave(&m, end), m.duration_faster());
        assert_eq!(card.opacity(end + MS(200)), 0.0);
        card.enter(false, &m, end + MS(200));
        assert_eq!(card.opacity(end + MS(900)), 0.0, "one that leaves does not come back");
    }

    #[test]
    fn a_held_card_is_high_and_lands_softly_within_its_window() {
        let (m, t0) = (motion(MotionPref::Full), Instant::now());
        let mut card = Afloat::new(false);
        card.enter(false, &m, t0);
        card.lift(true, true, &m, t0 + MS(400));
        let held = t0 + MS(600);
        assert_eq!(card.shadow(held), HELD);
        card.lift(false, false, &m, held);
        let lowest = (0..300).map(|ms| card.offset(held + MS(ms))).fold(f32::MIN, f32::max);
        assert!(lowest > 0.0 && lowest < 1.0, "{lowest}");
        assert_eq!(card.offset(held + MS(400)), 0.0);
        assert!(!card.running(held + MS(400)));
    }

    #[test]
    fn the_lock_shows_for_a_moment() {
        let (m, t0) = (motion(MotionPref::Full), Instant::now());
        let mut card = Afloat::new(false);
        let look = card.show_lock(&m, t0);
        card.drop_lock(&m, t0 + MS(500));
        assert_eq!(card.lock(t0 + MS(500)), 1.0);
        card.drop_lock(&m, t0 + look);
        assert_eq!(card.lock(t0 + look + MS(300)), 0.0);
        assert!(!card.running(t0 + look + MS(300)));
    }

    #[test]
    fn a_magnet_draws_the_card_in_and_lets_it_go_without_jumps() {
        let (m, t0) = (motion(MotionPref::Full), Instant::now());
        let mut magnet = Magnet::default();
        assert_eq!(magnet.at(40, 40, &m, t0), 40);
        assert_eq!(magnet.at(26, 12, &m, t0), 26, "nothing jumps when it gets near");
        let caught = t0 + MS(200);
        assert_eq!(magnet.at(26, 12, &m, caught), 12);
        assert_eq!(magnet.at(20, 12, &m, caught), 12, "it holds still while the pointer moves near");
        assert_eq!(magnet.at(12, 12, &m, caught), 12);
        assert_eq!(magnet.at(27, 12, &m, caught), 12);
        let out = magnet.at(30, 30, &m, caught);
        assert!((out - 15).abs() <= 1, "{out}");
        assert_eq!(magnet.at(30, 30, &m, caught + MS(200)), 30);
        assert!(!magnet.running(caught + MS(200)));
    }

    #[test]
    fn motion_off_is_instant() {
        let (m, t0) = (motion(MotionPref::Off), Instant::now());
        let mut card = Afloat::new(false);
        card.enter(false, &m, t0);
        assert_eq!((card.opacity(t0), card.offset(t0)), (1.0, 0.0));
        assert!(card.leave(&m, t0).is_zero());
        assert_eq!(Magnet::default().at(26, 12, &m, t0), 12);
    }
}

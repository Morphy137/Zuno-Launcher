//! Motion from the theme's tokens: durations and cubic-bezier easings (enter, exit, standard,
//! spring, bounce). With motion off every duration is zero, so values jump to their target.
//!
//! [`animate`] is the one primitive components use: a value per element id that eases towards
//! its target and requests frames only while it moves, so idle windows stay at zero CPU.

use std::time::{Duration, Instant};

use zuno_core::tokens::{CubicBezier, DurationToken, EasingToken, Motion};
use zuno_shell::gpui::{App, ElementId, Window};

use crate::theme::Theme;

/// A duration and an easing curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    pub duration: Duration,
    pub easing: CubicBezier,
}

impl Transition {
    pub const INSTANT: Self = Self { duration: Duration::ZERO, easing: CubicBezier::LINEAR };

    /// Zero-length when motion is off.
    pub fn of(motion: &Motion, duration: DurationToken, easing: EasingToken) -> Self {
        Self { duration: motion.duration(duration), easing: motion.easing(easing) }
    }

    /// The theme's `duration` with `easing`.
    pub fn token(cx: &App, duration: DurationToken, easing: EasingToken) -> Self {
        Self::of(&Theme::of(cx).tokens().motion, duration, easing)
    }

    /// Something appearing: fast, enter curve.
    pub fn enter(cx: &App) -> Self {
        Self::token(cx, DurationToken::Fast, EasingToken::Enter)
    }

    /// Something leaving: faster, exit curve.
    pub fn exit(cx: &App) -> Self {
        Self::token(cx, DurationToken::Faster, EasingToken::Exit)
    }

    /// Hover and colour changes: faster, standard curve.
    pub fn hover(cx: &App) -> Self {
        Self::token(cx, DurationToken::Faster, EasingToken::Standard)
    }

    /// Movement that may overshoot a little (knobs, chevrons): fast, spring curve.
    pub fn spring(cx: &App) -> Self {
        Self::token(cx, DurationToken::Fast, EasingToken::Spring)
    }

    /// Expanding panels (sections): normal, bounce curve.
    pub fn bounce(cx: &App) -> Self {
        Self::token(cx, DurationToken::Normal, EasingToken::Bounce)
    }

    /// Eased progress after `elapsed` (overshoot curves go past 1 before settling at 1).
    pub fn progress(&self, elapsed: Duration) -> f32 {
        if self.duration.is_zero() || elapsed >= self.duration {
            return 1.0;
        }
        self.easing.ease(elapsed.as_secs_f32() / self.duration.as_secs_f32())
    }
}

/// A value moving from `from` to `to` over `transition`, started at `start`.
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    pub from: f32,
    pub to: f32,
    pub start: Instant,
    pub transition: Transition,
}

impl Tween {
    /// At rest at `value`.
    pub fn settled(value: f32) -> Self {
        Self { from: value, to: value, start: Instant::now(), transition: Transition::INSTANT }
    }

    pub fn value_at(&self, now: Instant) -> f32 {
        let t = self.transition.progress(now.saturating_duration_since(self.start));
        lerp(self.from, self.to, t)
    }

    pub fn is_running(&self, now: Instant) -> bool {
        self.from != self.to && now.saturating_duration_since(self.start) < self.transition.duration
    }

    /// Heads for `target` from wherever it is now, so an interrupted move never jumps.
    pub fn retarget(&mut self, target: f32, transition: Transition, now: Instant) {
        if target == self.to && (!transition.duration.is_zero() || self.transition.duration.is_zero()) {
            return;
        }
        self.from = self.value_at(now);
        self.to = target;
        self.start = now;
        self.transition = transition;
    }
}

pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// The current value of an eased number keyed by `id`, heading for `target`. A change of target
/// starts a transition from the current value; a frame is requested only while it runs. The first
/// render starts at `initial` (pass `target` to start at rest).
pub fn animate_from(
    id: impl Into<ElementId>,
    initial: f32,
    target: f32,
    transition: Transition,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let state = window.use_keyed_state(id.into(), cx, |_, _| Tween::settled(initial));
    let now = Instant::now();
    let (value, running) = state.update(cx, |tween, _| {
        tween.retarget(target, transition, now);
        (tween.value_at(now), tween.is_running(now))
    });
    if running {
        window.request_animation_frame();
    }
    value
}

/// [`animate_from`] starting at rest on `target`.
pub fn animate(
    id: impl Into<ElementId>,
    target: f32,
    transition: Transition,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    animate_from(id, target, target, transition, window, cx)
}

/// Child id `name` under `id`, for the several pieces of state one component keeps.
pub fn child_id(id: &ElementId, name: &'static str) -> ElementId {
    ElementId::NamedChild(std::sync::Arc::new(id.clone()), name.into())
}

#[cfg(test)]
mod tests {
    use zuno_core::{
        config::{Appearance, MotionPref},
        theme::Theme as Palette,
        tokens::ResolvedTheme,
    };

    use super::*;

    fn motion(pref: MotionPref) -> Motion {
        let prefs = Appearance { motion: pref, ..Appearance::default() };
        ResolvedTheme::resolve(&Palette::resolve("frost"), &prefs, true).motion
    }

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn progress_follows_the_curve_and_ends_at_one() {
        let t = Transition::of(&motion(MotionPref::Full), DurationToken::Fast, EasingToken::Enter);
        assert_eq!(t.duration, MS(190));
        assert_eq!(t.progress(Duration::ZERO), 0.0);
        // The enter curve is front-loaded: well past half way at a quarter of the time.
        assert!(t.progress(MS(48)) > 0.5);
        assert_eq!(t.progress(MS(190)), 1.0);
        assert_eq!(t.progress(MS(5000)), 1.0);
        let mut last = 0.0;
        for ms in (0..=190).step_by(10) {
            let p = t.progress(MS(ms));
            assert!(p >= last, "monotonic at {ms} ms");
            last = p;
        }
    }

    #[test]
    fn spring_overshoots_then_settles() {
        let t = Transition::of(&motion(MotionPref::Full), DurationToken::Fast, EasingToken::Spring);
        let peak = (0..190).map(|ms| t.progress(MS(ms))).fold(0.0f32, f32::max);
        assert!(peak > 1.0, "spring overshoots ({peak})");
        assert_eq!(t.progress(t.duration), 1.0);
    }

    #[test]
    fn motion_off_is_instant() {
        let m = motion(MotionPref::Off);
        for token in [DurationToken::Faster, DurationToken::Fast, DurationToken::Normal, DurationToken::Slow] {
            let t = Transition::of(&m, token, EasingToken::Enter);
            assert_eq!(t.duration, Duration::ZERO);
            assert_eq!(t.progress(Duration::ZERO), 1.0);
        }
        let mut tween = Tween::settled(0.0);
        let now = Instant::now();
        tween.retarget(1.0, Transition::of(&m, DurationToken::Slow, EasingToken::Enter), now);
        assert_eq!(tween.value_at(now), 1.0);
        assert!(!tween.is_running(now));
    }

    #[test]
    fn disabling_motion_settles_an_active_tween_with_the_same_target() {
        let start = Instant::now();
        let mut tween = Tween::settled(0.0);
        let full = Transition::of(&motion(MotionPref::Full), DurationToken::Slow, EasingToken::Enter);
        tween.retarget(1.0, full, start);
        let now = start + MS(20);
        assert!(tween.is_running(now));

        let off = Transition::of(&motion(MotionPref::Off), DurationToken::Slow, EasingToken::Enter);
        tween.retarget(1.0, off, now);
        assert_eq!(tween.value_at(now), 1.0);
        assert!(!tween.is_running(now));
    }

    #[test]
    fn reduced_motion_shortens_and_drops_overshoot() {
        let full = Transition::of(&motion(MotionPref::Full), DurationToken::Normal, EasingToken::Spring);
        let reduced = Transition::of(&motion(MotionPref::Reduced), DurationToken::Normal, EasingToken::Spring);
        assert!(reduced.duration < full.duration);
        let peak = (0..300).map(|ms| reduced.progress(MS(ms))).fold(0.0f32, f32::max);
        assert!(peak <= 1.0 + 1e-4);
    }

    #[test]
    fn retarget_continues_from_the_current_value() {
        let t = Transition { duration: MS(100), easing: CubicBezier::LINEAR };
        let start = Instant::now();
        let mut tween = Tween::settled(0.0);
        tween.retarget(1.0, t, start);
        assert!(tween.is_running(start + MS(50)));
        assert!((tween.value_at(start + MS(50)) - 0.5).abs() < 1e-3);
        // Reversed half way: it heads back from 0.5, not from 1.
        tween.retarget(0.0, t, start + MS(50));
        assert!((tween.value_at(start + MS(50)) - 0.5).abs() < 1e-3);
        assert!((tween.value_at(start + MS(100)) - 0.25).abs() < 1e-3);
        assert_eq!(tween.value_at(start + MS(150)), 0.0);
        assert!(!tween.is_running(start + MS(150)));
        // Same target: nothing restarts.
        let before = tween.start;
        tween.retarget(0.0, t, start + MS(400));
        assert_eq!(tween.start, before);
    }

    #[test]
    fn lerp_and_child_ids() {
        assert_eq!(lerp(10.0, 20.0, 0.25), 12.5);
        assert_eq!(lerp(0.0, 1.0, 1.2), 1.2);
        let id: ElementId = "tile".into();
        assert_ne!(child_id(&id, "hover"), child_id(&id, "press"));
        assert_eq!(child_id(&id, "hover"), child_id(&id, "hover"));
    }
}

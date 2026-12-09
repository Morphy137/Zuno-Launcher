//! The dock's motion: eased values with a start delay (the CSS transitions of the Tauri dock),
//! and the morph of the outline between the notch and the expanded dock. Values only move while
//! a transition runs; the view requests frames for exactly that long.

use std::time::{Duration, Instant};

use zuno_core::tokens::{CubicBezier, DurationToken, Motion};

use super::shape::Outline;

/// Token durations (zero when motion is off).
pub trait MotionExt {
    fn duration_faster(&self) -> Duration;
    fn duration_fast(&self) -> Duration;
    fn duration_normal(&self) -> Duration;
}

impl MotionExt for Motion {
    fn duration_faster(&self) -> Duration {
        self.duration(DurationToken::Faster)
    }

    fn duration_fast(&self) -> Duration {
        self.duration(DurationToken::Fast)
    }

    fn duration_normal(&self) -> Duration {
        self.duration(DurationToken::Normal)
    }
}

/// When a transition starts (after `delay`), how long it runs and its curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    pub delay: Duration,
    pub duration: Duration,
    pub easing: CubicBezier,
}

impl Curve {
    pub const INSTANT: Self = Self { delay: Duration::ZERO, duration: Duration::ZERO, easing: CubicBezier::LINEAR };

    pub fn new(delay: Duration, duration: Duration, easing: CubicBezier) -> Self {
        Self { delay, duration, easing }
    }

    /// Eased progress `elapsed` after the transition was started (0 during the delay).
    pub fn progress(&self, elapsed: Duration) -> f32 {
        let Some(t) = elapsed.checked_sub(self.delay) else { return 0.0 };
        if self.duration.is_zero() || t >= self.duration {
            return 1.0;
        }
        self.easing.ease(t.as_secs_f32() / self.duration.as_secs_f32())
    }

    pub fn running(&self, elapsed: Duration) -> bool {
        elapsed < self.delay + self.duration
    }
}

/// One number moving towards a target.
#[derive(Clone, Copy, Debug)]
pub struct Value {
    from: f32,
    to: f32,
    start: Instant,
    curve: Curve,
}

impl Value {
    pub fn new(value: f32) -> Self {
        Self { from: value, to: value, start: Instant::now(), curve: Curve::INSTANT }
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    /// Jumps to `value`.
    pub fn set(&mut self, value: f32) {
        *self = Self::new(value);
    }

    /// Heads for `target` from wherever it is now (an interrupted move never jumps).
    pub fn go(&mut self, target: f32, curve: Curve, now: Instant) {
        if target == self.to && self.running(now) {
            return;
        }
        self.from = self.at(now);
        self.to = target;
        self.start = now;
        self.curve = curve;
    }

    pub fn at(&self, now: Instant) -> f32 {
        let t = self.curve.progress(now.saturating_duration_since(self.start));
        self.from + (self.to - self.from) * t
    }

    pub fn running(&self, now: Instant) -> bool {
        self.from != self.to && self.curve.running(now.saturating_duration_since(self.start))
    }
}

/// The surface outline between two shapes.
#[derive(Clone, Copy, Debug)]
pub struct Morph {
    from: Outline,
    to: Outline,
    start: Instant,
    curve: Curve,
}

impl Default for Morph {
    fn default() -> Self {
        Self { from: Outline::default(), to: Outline::default(), start: Instant::now(), curve: Curve::INSTANT }
    }
}

impl Morph {
    /// From `from` (or from where it is, if it is already moving) to `to`.
    pub fn start(&mut self, from: Outline, to: Outline, curve: Curve, now: Instant) {
        let from = if self.running(now) { self.at(now) } else { from };
        *self = Self { from, to, start: now, curve };
    }

    pub fn retarget(&mut self, to: Outline, curve: Curve, now: Instant) {
        if to == self.to {
            return;
        }
        let from = self.at(now);
        *self = Self { from, to, start: now, curve };
    }

    pub fn settle_at(&mut self, at: Outline) {
        *self = Self { from: at, to: at, start: Instant::now(), curve: Curve::INSTANT };
    }

    pub fn target(&self) -> Outline {
        self.to
    }

    pub fn at(&self, now: Instant) -> Outline {
        let t = self.curve.progress(now.saturating_duration_since(self.start));
        Outline::lerp(&self.from, &self.to, t)
    }

    pub fn running(&self, now: Instant) -> bool {
        self.from != self.to && self.curve.running(now.saturating_duration_since(self.start))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn delay_holds_then_eases() {
        let c = Curve::new(MS(100), MS(100), CubicBezier::LINEAR);
        assert_eq!(c.progress(MS(50)), 0.0);
        assert!((c.progress(MS(150)) - 0.5).abs() < 0.01);
        assert_eq!(c.progress(MS(300)), 1.0);
        assert!(c.running(MS(150)) && !c.running(MS(200)));
    }

    #[test]
    fn value_retargets_from_where_it_is() {
        let now = Instant::now();
        let mut v = Value::new(0.0);
        v.go(1.0, Curve::new(Duration::ZERO, MS(100), CubicBezier::LINEAR), now);
        let mid = now + MS(50);
        v.go(0.0, Curve::new(Duration::ZERO, MS(100), CubicBezier::LINEAR), mid);
        assert!((v.at(mid) - 0.5).abs() < 0.01);
        assert_eq!(v.at(mid + MS(100)), 0.0);
    }
}

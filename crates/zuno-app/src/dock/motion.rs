//! The dock's motion: eased values with a start delay (the CSS transitions of the Tauri dock),
//! springs that overshoot once and settle, and the morph of the outline between the notch and
//! the expanded dock. Values only move while a transition runs; the view requests frames for
//! exactly that long.

use std::{
    f32::consts::PI,
    time::{Duration, Instant},
};

use zuno_core::tokens::{CubicBezier, DurationToken, Motion};

use super::shape::Outline;

/// Token durations (zero when motion is off).
pub trait MotionExt {
    fn duration_faster(&self) -> Duration;
    fn duration_fast(&self) -> Duration;
    fn duration_normal(&self) -> Duration;
    /// Whether overshoot curves keep their bounce (reduced motion turns them into the enter curve).
    fn overshoots(&self) -> bool;
    /// `spring`, or the enter curve when the motion settings take the bounce away.
    fn spring(&self, spring: Spring) -> Ease;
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

    fn overshoots(&self) -> bool {
        self.bounce.y1 > 1.0 || self.bounce.y2 > 1.0
    }

    fn spring(&self, spring: Spring) -> Ease {
        if self.overshoots() { Ease::Spring(spring) } else { Ease::Bezier(self.enter) }
    }
}

/// A damped spring's step response fitted into a transition's length: it passes the target by
/// `overshoot` (a fraction of the distance travelled) at `peak` (a fraction of the length), comes
/// back and rests exactly on the target at the end. Under-damped while `overshoot` > 0; with none
/// it is critically damped (no bounce).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub overshoot: f32,
    pub peak: f32,
}

impl Spring {
    pub const fn new(overshoot: f32, peak: f32) -> Self {
        Self { overshoot, peak }
    }

    /// Progress at linear time `s` in 0..=1; past 1 while it overshoots.
    pub fn ease(&self, s: f32) -> f32 {
        if s <= 0.0 || s >= 1.0 {
            return s.clamp(0.0, 1.0);
        }
        let peak = self.peak.clamp(0.05, 0.95);
        let residual = if self.overshoot > 1e-4 {
            // Damping ratio from the overshoot, frequency from when it peaks (all per length).
            let ln = self.overshoot.min(0.9).ln();
            let zeta = -ln / (PI * PI + ln * ln).sqrt();
            let wd = PI / peak;
            let decay = zeta * wd / (1.0 - zeta * zeta).sqrt();
            (-decay * s).exp() * ((wd * s).cos() + decay / wd * (wd * s).sin())
        } else {
            // Within 2 % of the target at `peak`.
            let w = 5.8 / peak;
            (-w * s).exp() * (1.0 + w * s)
        };
        // The tail is let out over the last frames, so the end lands on the target without a step.
        1.0 - residual * (1.0 - s.powi(8))
    }
}

/// How a transition moves from start to end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    Bezier(CubicBezier),
    Spring(Spring),
}

impl Ease {
    pub fn ease(&self, s: f32) -> f32 {
        match self {
            Self::Bezier(curve) => curve.ease(s),
            Self::Spring(spring) => spring.ease(s),
        }
    }
}

impl From<CubicBezier> for Ease {
    fn from(curve: CubicBezier) -> Self {
        Self::Bezier(curve)
    }
}

/// When a transition starts (after `delay`), how long it runs and its curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    pub delay: Duration,
    pub duration: Duration,
    pub easing: Ease,
}

impl Curve {
    pub const INSTANT: Self =
        Self { delay: Duration::ZERO, duration: Duration::ZERO, easing: Ease::Bezier(CubicBezier::LINEAR) };

    pub fn new(delay: Duration, duration: Duration, easing: impl Into<Ease>) -> Self {
        Self { delay, duration, easing: easing.into() }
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

    pub fn fixed(value: f32) -> Self {
        Self::new(value)
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    /// Jumps to `value`.
    pub fn set(&mut self, value: f32) {
        *self = Self::new(value);
    }

    /// Clamps both the live position and target into `min..=max`, settling immediately if no
    /// travel remains.
    pub fn clamp(&mut self, min: f32, max: f32, now: Instant) {
        let cur = self.at(now).clamp(min, max);
        let target = self.to.clamp(min, max);
        if !self.running(now) || (cur - target).abs() <= 0.01 {
            self.set(target);
            return;
        }
        if self.from < min || self.from > max || self.to < min || self.to > max {
            self.from = self.from.clamp(min, max);
            self.to = target;
        }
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

/// A menu or card under the dock: 0 gone → 1 here. It comes down out of the slab and goes back
/// up, faster; turning round half way never jumps.
#[derive(Clone, Copy, Debug, Default)]
pub struct Presence(Value);

impl Presence {
    /// Travel while it comes and goes, page px.
    const RISE: f32 = 8.0;

    pub fn show(&mut self, over: Duration, m: &Motion, now: Instant) {
        if self.0.target() != 1.0 {
            self.0.go(1.0, Curve::new(Duration::ZERO, over, m.enter), now);
        }
    }

    pub fn hide(&mut self, m: &Motion, now: Instant) {
        if self.0.target() != 0.0 {
            self.0.go(0.0, Curve::new(Duration::ZERO, m.duration_faster(), m.exit), now);
        }
    }

    pub fn at(&self, now: Instant) -> f32 {
        self.0.at(now).clamp(0.0, 1.0)
    }

    /// How far above its place it is, page px.
    pub fn rise(&self, now: Instant) -> f32 {
        (1.0 - self.at(now)) * Self::RISE
    }

    pub fn running(&self, now: Instant) -> bool {
        self.0.running(now)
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

    /// The widest the outline gets from `now` on, overshoot included.
    pub fn widest(&self, now: Instant) -> f32 {
        if !self.running(now) {
            return self.to.width;
        }
        const SAMPLES: usize = 32;
        let peak = (0..=SAMPLES).map(|i| self.curve.easing.ease(i as f32 / SAMPLES as f32)).fold(1.0_f32, f32::max);
        let (a, b) = (self.from.width, self.to.width);
        a.max(b).max(a + (b - a) * peak).max(self.at(now).width)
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

    #[test]
    fn a_spring_overshoots_once_at_its_peak_and_rests_on_the_target() {
        let spring = Spring::new(0.05, 0.55);
        let samples: Vec<f32> = (0..=200).map(|i| spring.ease(i as f32 / 200.0)).collect();
        let (top, at) = samples.iter().enumerate().fold((0.0_f32, 0), |m, (i, &v)| if v > m.0 { (v, i) } else { m });
        assert!((top - 1.05).abs() < 0.006, "peak {top}");
        assert!((at as f32 / 200.0 - 0.55).abs() < 0.03, "peaks at {at}");
        // One rebound: after the peak it only comes back towards the target, never far below it.
        assert!(samples[at..].iter().all(|&v| v > 0.995), "{:?}", &samples[at..]);
        assert_eq!(spring.ease(1.0), 1.0);
        assert!((spring.ease(0.999) - 1.0).abs() < 1e-3, "no step at the end");
        assert!(samples.windows(2).take(at).all(|w| w[1] >= w[0]), "heads straight for it");
    }

    #[test]
    fn a_spring_without_overshoot_never_passes_the_target() {
        let spring = Spring::new(0.0, 0.55);
        assert!((0..=100).map(|i| spring.ease(i as f32 / 100.0)).all(|v| v <= 1.0));
        assert!(spring.ease(0.55) > 0.97);
    }

    #[test]
    fn value_clamp_bounds_running_and_settled_values() {
        let now = Instant::now();
        let mut v = Value::fixed(250.0);
        v.clamp(0.0, 120.0, now);
        assert_eq!(v.at(now), 120.0);
        assert!(!v.running(now));

        let mut easing = Value::fixed(100.0);
        easing.go(300.0, Curve::new(Duration::ZERO, MS(100), CubicBezier::LINEAR), now);
        easing.clamp(0.0, 150.0, now + MS(50));
        assert_eq!(easing.target(), 150.0);
        assert!(easing.at(now + MS(50)) <= 150.0);
        assert_eq!(easing.at(now + MS(100)), 150.0);

        let mut beyond = Value::fixed(200.0);
        beyond.go(300.0, Curve::new(Duration::ZERO, MS(100), CubicBezier::LINEAR), now);
        beyond.clamp(0.0, 150.0, now + MS(20));
        assert_eq!(beyond.at(now + MS(20)), 150.0);
        assert!(!beyond.running(now + MS(20)));
    }
}
